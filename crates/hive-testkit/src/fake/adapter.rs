//! The adapter of the native dialect.
//!
//! It is the adapter that the kit holds to the conformance suite, and the one that turns what a
//! fake session says into events where no adapter of a real harness is in play: in a golden log
//! and on the bench of the runner. It reads a [`Line`] and writes the events of its step, under
//! the rules that the contract of an adapter states. It stands in for a harness of any name, since
//! a golden log shows runs on more than one harness.
//!
//! # What each source writes
//!
//! Each line is one step of one session, and a source writes of it what that source is the one to
//! write:
//!
//! - A kind keyed by its occurrence is written by every source that states the step, under the id
//!   that its key derives, so that two sources of one step give one event: the start of a session,
//!   the start of a turn, a tool call and its end, a model request, and a permission asked for
//!   and its decision, both keyed by the harness's id of the call. The native harness numbers
//!   its lines and names no turn and no request, so the harness's id of a turn is `t` and the
//!   count of the prompt that began it, and of a model request `r` and the count of its step.
//!   The start of a session that Hive launched is the one exception: the hook writes it alone,
//!   under a made id, as the declaration names. A session starts once: no source writes a start
//!   of a session whose start Hive holds ([`hive_adapter::Known::started`]), and a source still
//!   reports on the start that Hive holds, where its id is the one that the key derives.
//! - The start of a worker is keyed by its occurrence as well, by the harness's id of the worker,
//!   and the hook alone writes it: a step that the hook says again gives the same event, and the
//!   log of the bench one text of it.
//! - The end of a session is keyed as the core keys it, through [`session::Ended::reported`], and
//!   the hook alone writes it: by the harness's id of the turn that the session ended in, which is
//!   that of the prompt that began it, and under a made id where it ended in no turn, as the
//!   declaration names. The harness's id of the session keys no end.
//! - A report is written by each source that has one, under the id that its source derives: the
//!   start of a session by each source that states it, the status by the status line, and the
//!   time of a tool call and of a model request by telemetry.
//! - A kind with no key is written by the one source that the declaration names, and by no other:
//!   the hook writes a compaction and the end of a turn, and the status line a limit of the
//!   account.
//!
//! A line that does not read, a line of another version of the dialect or of another harness, and
//! a step that needs an id that the harness gave and that is no external id, are skipped, each
//! with why. A question of the agent is skipped as well: its text is a body, which only the store
//! keeps, and an adapter makes no reference to one.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use hive_adapter::suite::{Controls, Recording, Take};
use hive_adapter::{
    Adapter, AdapterLevel, Capability, CarryOver, Control, ControlError, Cx, Declaration,
    HarnessVersion, IdScope, Input, Launch, Launched, ObserveError, Observed, Reach, Resume, Sink,
    Skipped, Steer, Tested, Tree, Untested, VersionRange, Warning,
};
use hive_core::account::{Limit, LimitWindow, ProviderName, Share};
use hive_core::clock::draw;
use hive_core::cost::{Billing, CacheLifetime, CacheWrite, Count, TokenCountFields, TokenCounts};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent,
    model_request, permission, session, tool, turn,
};
use hive_core::id::{AccountFingerprint, AgentId, ExternalId, ReportedName, TurnId, WorkspaceId};
use hive_core::name::{AgentName, HarnessName};
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{AgentRole, EndCause, Hosting, TurnEndCause};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{Answer, Ask, Can, Go, Point, Subject, Through, Typed};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

use super::carry::{Carry, Direct};
use super::dialect::{Moment, Started};
use super::engine::{Came, Emitted, Engine, Next, Surface, Surfaces};
use super::install::{Install, Memory, Reached};
use super::native::{self, LINE, Line, Native, Reply};
use super::script::{Awaited, Decision, SCRIPT, Script, Step, Timed, ToolEnd, Usage};

/// The first and the last version of the native harness that the adapter was tested against. A
/// session that reports a version between them is steered, and a session that reports any other
/// version, or none, is observed alone.
pub const TESTED: [&str; 2] = ["1.0", "1.9"];

/// How long a write to the cache lives, in milliseconds: the native dialect names no lifetime, and
/// the adapter takes five minutes.
const CACHE_MS: u64 = 300_000;

/// Why a line that does not read as a line of the native dialect is skipped.
pub const NOT_NATIVE: Skipped = Skipped::Unreadable {
    what: "a line that does not read as a line of the native dialect",
};

/// Why a line of another version of the native dialect is skipped: its version is read before
/// anything else of it, so that a later form is skipped for its version and never for a field.
pub const OTHER_VERSION: Skipped = Skipped::Unreadable {
    what: "a line of another version of the native dialect",
};

/// Why a line of a harness of another name is skipped.
pub const OTHER_HARNESS: Skipped = Skipped::Unreadable {
    what: "a line of another harness than the adapter's",
};

/// Why a question of the agent is skipped, by the hook.
pub const QUESTION: Skipped = Skipped::Unreadable {
    what: "a question of the agent, whose text is a body that only the store can keep",
};

/// Why a line at a time that no event can have is skipped.
const NO_TIME: Skipped = Skipped::Unreadable {
    what: "a step at a time that no event can have",
};

/// Why a step of a turn said outside a turn is skipped.
const OUTSIDE_A_TURN: Skipped = Skipped::Unreadable {
    what: "a step of a turn, said outside a turn",
};

/// Why a model request whose model reads as none is skipped.
const NO_MODEL: Skipped = Skipped::Unreadable {
    what: "a model request whose model is no setting of a dial",
};

/// Why a model request whose tokens do not count is skipped.
const NO_TOKENS: Skipped = Skipped::Unreadable {
    what: "a model request whose tokens are more than a count holds",
};

/// Why a wait that the native dialect says by nothing is skipped, where a line holds one.
const SILENT_WAIT: Skipped = Skipped::Unreadable {
    what: "a wait, which the native dialect says by nothing",
};

/// Why the status of a session that Hive launched is skipped: its report is about the start that
/// the hook wrote under a made id, which no other source knows.
const LAUNCHED_STATUS: Skipped = Skipped::Unreadable {
    what: "the status of a session that Hive launched, whose start has a made id",
};

/// Why an event that breaks a rule of its kind is skipped.
const BROKEN: Skipped = Skipped::Unreadable {
    what: "a step whose event breaks a rule of its kind",
};

/// The name of the harness that the kit's own fake harness reports, [`native::HARNESS`].
pub fn kit_harness() -> HarnessName {
    native::HARNESS
        .parse()
        .unwrap_or_else(|error| panic!("{} is a name of a harness: {error:?}", native::HARNESS))
}

/// What the adapter declares of a harness of this name that speaks the native dialect.
///
/// It reaches the harness on one level, a process per session with its stream, its hooks and its
/// standard input. Its hooks wait for their answer, and the answer to a tool call about to run can
/// refuse it, hold it, rewrite its input or add context. A prompt that nobody typed passes a point
/// before it begins its turn, where an answer can refuse it, hold it or add context: the harness
/// asks no hook before a prompt that the person typed. A permission asked for passes a point that
/// lets an answer do nothing: the native harness reads no answer to one at its hook. It decides a
/// permission by its script, which it says as a step of its own, or, where its script waits for
/// the answer, by the answer that comes on its standard input, so it declares the answer to a
/// permission. It answers no question on its standard input, so it declares no answer to one.
pub fn declaration(harness: HarnessName) -> Declaration {
    let exec = || BTreeSet::from([AdapterLevel::Exec]);
    let mut declaration = Declaration::new(harness, exec(), IdScope::Node);
    let [first, last] = TESTED.map(|text| {
        HarnessVersion::from_reported(text)
            .unwrap_or_else(|error| panic!("{text} is a version: {error}"))
    });
    declaration.tested = vec![
        VersionRange::new(first, last)
            .unwrap_or_else(|| panic!("the tested versions {TESTED:?} run backwards")),
    ];
    declaration.capabilities = [
        Capability::EventStream,
        Capability::FollowUp,
        Capability::Interrupt,
        Capability::AnswerPermission,
        Capability::BlockingHooks,
        Capability::ReportsLimits,
        Capability::Resume,
        Capability::Fork,
        Capability::TakesSessionId,
    ]
    .into_iter()
    .map(|capability| (capability, exec()))
    .collect();
    declaration.points = BTreeMap::from([
        (Point::PromptSubmitted, Can::new(true, true, false, true)),
        (Point::ToolAboutToRun, Can::new(true, true, true, true)),
        (Point::PermissionRequested, Can::default()),
    ]);
    declaration.writers.unkeyed = BTreeMap::from([
        (KindName::of::<session::Compacted>(), Source::Hook),
        (KindName::of::<turn::Ended>(), Source::Hook),
        (KindName::of::<Limit>(), Source::StatusLine),
    ]);
    declaration.writers.unidentified = BTreeMap::from([
        (KindName::of::<session::Started>(), Source::Hook),
        (KindName::of::<session::Ended>(), Source::Hook),
    ]);
    declaration
}

/// The adapter of the native dialect, for a harness of one name.
pub struct NativeAdapter {
    declaration: Declaration,
    control: Option<NativeControl>,
}

/// The control of the native dialect over one installed fake harness.
pub struct NativeControl {
    declaration: Declaration,
    install: Arc<dyn Install>,
}

impl NativeAdapter {
    /// An adapter that observes a harness of this name and controls none.
    pub fn observing(harness: HarnessName) -> Self {
        Self {
            declaration: declaration(harness),
            control: None,
        }
    }

    /// An adapter that observes a harness of this name and controls this installed one.
    pub fn controlling(harness: HarnessName, install: Arc<dyn Install>) -> Self {
        let declaration = declaration(harness);
        Self {
            control: Some(NativeControl {
                declaration: declaration.clone(),
                install,
            }),
            declaration,
        }
    }

    /// Whether the declaration names this source as the one that writes a kind with no key.
    fn writes<K: Kind>(&self, source: &Source) -> bool {
        self.declaration.writers.unkeyed.get(&KindName::of::<K>()) == Some(source)
    }

    /// One line of an input, read: its version first, then the rest, and then its harness.
    fn read(&self, bytes: &[u8]) -> Result<Line, Skipped> {
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| NOT_NATIVE)?;
        match value.get("fake").and_then(serde_json::Value::as_u64) {
            Some(version) if version == u64::from(LINE) => {}
            Some(_) => return Err(OTHER_VERSION),
            None => return Err(NOT_NATIVE),
        }
        let line: Line = serde_json::from_value(value).map_err(|_| NOT_NATIVE)?;
        if line.harness != self.declaration.harness.as_str() {
            return Err(OTHER_HARNESS);
        }
        Ok(line)
    }

    /// The token of an input, and its warnings: the token only where every line of the input
    /// reported one version and the adapter was tested against it, and a warning for each version
    /// of its lines that was not tested, or for its lines that reported none.
    fn tested(&self, lines: &[&Line], observed: &mut Observed) -> Option<Tested> {
        let versions: BTreeSet<Option<&str>> =
            lines.iter().map(|line| line.version.as_deref()).collect();
        let mut tokens = Vec::new();
        for version in &versions {
            let warning = match version.and_then(|text| HarnessVersion::from_reported(text).ok()) {
                None => Some(Warning::NoVersion),
                Some(version) => match self.declaration.tested(&version) {
                    Ok(token) => {
                        tokens.push(token);
                        None
                    }
                    Err(_) => Some(Warning::Untested(version)),
                },
            };
            if let Some(warning) = warning
                && !observed.warnings.contains(&warning)
            {
                observed.warnings.push(warning);
            }
        }
        match (versions.len(), tokens.pop()) {
            (1, Some(token)) => Some(token),
            _ => None,
        }
    }

    /// The tree of the session of a line, and whether Hive launched it: the tree that Hive gave a
    /// session it launched, a worker's in the run of the session that started it, and otherwise the
    /// tree of a session by hand.
    fn tree(
        &self,
        line: &Line,
        session: &ExternalId,
        cx: &Cx<'_>,
        observed: &mut Observed,
    ) -> Option<(Tree, bool)> {
        if let Some(tree) = cx.known.session(session) {
            return Some((tree, true));
        }
        let by_hand = |id: &ExternalId| {
            Tree::by_hand(
                &self.declaration.harness,
                self.declaration.session_ids,
                cx.node,
                id,
            )
        };
        let Some(parent) = &line.parent else {
            return Some((by_hand(session), false));
        };
        let Ok(parent) = ExternalId::from_reported(parent) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of the session that started a worker",
            });
            return None;
        };
        let started_by = cx
            .known
            .session(&parent)
            .unwrap_or_else(|| by_hand(&parent));
        let tree = Tree::new(
            started_by.run,
            AgentId::worker(started_by.session, session),
            by_hand(session).session,
        );
        Some((tree, false))
    }

    /// The events of one line.
    fn line(
        &self,
        line: &Line,
        source: &Source,
        tested: Option<&Tested>,
        cx: &Cx<'_>,
        observed: &mut Observed,
    ) {
        let Ok(at) = Timestamp::from_unix_millis(line.at_ms) else {
            observed.skipped.push(NO_TIME);
            return;
        };
        if let Step::Limit {
            window,
            used_percent,
            resets_at_ms,
        } = &line.step
        {
            self.limit(
                window,
                *used_percent,
                *resets_at_ms,
                at,
                source,
                cx,
                observed,
            );
            return;
        }
        let Ok(session) = ExternalId::from_reported(&line.session) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of the session",
            });
            return;
        };
        let Some((tree, launched)) = self.tree(line, &session, cx, observed) else {
            return;
        };
        let turn = line.turn.map(|count| {
            let harness_id = counted("t", count);
            let turn = TurnId::derived(tree.session, &harness_id);
            (harness_id, turn)
        });
        let place = Place {
            cx,
            source,
            at,
            tree,
            launched,
            turn,
        };
        match &line.step {
            Step::Start { resumed_from } => {
                self.start(line, &session, resumed_from.as_deref(), &place, observed);
            }
            Step::Prompt { text, .. } if line.moment == Moment::Before => {
                if *source == Source::Hook {
                    self.ask_prompt(text, tested, &place, observed);
                }
            }
            Step::Prompt { .. } => Self::prompt(&place, observed),
            Step::Spawn { session, role } => {
                self.spawn(session, role.as_deref(), &place, observed);
            }
            Step::Request(usage) => Self::request(line, usage, &place, observed),
            Step::Tool {
                id,
                name,
                input,
                takes_ms,
                ends,
            } => {
                let call = Call {
                    id,
                    name,
                    input,
                    takes_ms: *takes_ms,
                    ends,
                };
                self.tool(line, &call, tested, &place, observed);
            }
            Step::Permission { id, tool, input } => {
                self.permission(id, tool, input, tested, &place, observed);
            }
            Step::Decided { id, tool, verdict } => {
                Self::decided(id, tool, *verdict, &place, observed)
            }
            Step::Question { .. } => {
                if *source == Source::Hook {
                    observed.skipped.push(QUESTION);
                }
            }
            Step::Compact => self.compacted(&place, observed),
            Step::Status => Self::status(line, &session, &place, observed),
            Step::Await(Awaited::Interrupt) => {
                self.turn_ended(TurnEndCause::Interrupted {}, &place, observed);
            }
            Step::Stop => self.turn_ended(TurnEndCause::Finished {}, &place, observed),
            Step::End { exit } => self.ended(*exit, &session, &place, observed),
            Step::Await(_) => observed.skipped.push(SILENT_WAIT),
            Step::Limit { .. }
            | Step::Orphan { .. }
            | Step::Hook { .. }
            | Step::Over { .. }
            | Step::State(_) => {}
        }
    }

    /// The start of a session, and the source's report on it: the model, and the session it was
    /// forked from, where it was. Where Hive holds a start of the session, the source writes no
    /// second start and reports on the one that Hive holds, except for a session that Hive
    /// launched, whose start has a made id that the source cannot name.
    fn start(
        &self,
        line: &Line,
        session: &ExternalId,
        resumed_from: Option<&str>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let held = place.cx.known.started(place.tree.session);
        let started = session::Started {
            harness: self.declaration.harness.clone(),
            workspace: WorkspaceId::derived(place.cx.node, &line.workspace),
            harness_id: (!place.launched).then(|| session.clone()),
        };
        let id = if place.launched {
            let made = KindName::of::<session::Started>();
            if held || self.declaration.writers.unidentified.get(&made) != Some(place.source) {
                return;
            }
            let Some(id) = place.made("the start of a session that Hive launched", observed) else {
                return;
            };
            id
        } else {
            place.keyed::<session::Started>(session)
        };
        let about = if held {
            id
        } else {
            let Some(about) = write(observed, place.fields(id, None, started.into())) else {
                return;
            };
            about
        };
        // A session taken up again under its own id is the same session, and one under a new id
        // of its own was forked from the session it names.
        let derived_from = match resumed_from {
            None => Some(Vec::new()),
            Some(from) if from == line.session => Some(Vec::new()),
            Some(from) => ExternalId::from_reported(from).ok().map(|from| {
                vec![session::Derivation {
                    how: session::DerivedHow::Forked,
                    session: from,
                }]
            }),
        };
        let reported = session::Reported {
            about,
            on: session::ReportOn::Started {
                model: DialSetting::from_reported(&line.model).ok(),
                effort: None,
                account: None,
                derived_from,
            },
        };
        let id = place.report::<session::Reported>(about);
        write(observed, place.fields(id, None, reported.into()));
    }

    /// A prompt, which begins a turn.
    fn prompt(place: &Place<'_>, observed: &mut Observed) {
        let Some((harness_id, turn)) = &place.turn else {
            observed.skipped.push(OUTSIDE_A_TURN);
            return;
        };
        let started = turn::Started {
            harness_id: Some(harness_id.clone()),
        };
        let id = place.keyed::<turn::Started>(harness_id);
        write(observed, place.fields(id, Some(*turn), started.into()));
    }

    /// A worker that the session started, the harness's own way, where Hive did not launch it,
    /// which the hook alone writes, keyed by the harness's id of the worker.
    fn spawn(&self, worker: &str, role: Option<&str>, place: &Place<'_>, observed: &mut Observed) {
        if *place.source != Source::Hook {
            return;
        }
        let Ok(worker) = ExternalId::from_reported(worker) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a worker",
            });
            return;
        };
        if place.cx.known.session(&worker).is_some() {
            return;
        }
        let id = place.keyed::<agent::Started>(&worker);
        // The name is a label: the worker's id where it reads as a name, its role where that does,
        // and `worker` otherwise.
        let name = [
            Some(worker.reported().into_owned()),
            role.map(str::to_owned),
        ]
        .into_iter()
        .flatten()
        .find_map(|text| text.parse::<AgentName>().ok())
        .or_else(|| "worker".parse().ok());
        let Some(name) = name else {
            observed.skipped.push(BROKEN);
            return;
        };
        let started = agent::Started {
            parent: Some(place.tree.agent),
            step: None,
            template: None,
            name,
            role: role
                .and_then(ReportedName::from_reported)
                .map(|name| AgentRole::Reported { name }),
            hosting: Hosting::InSession,
            brief: None,
            worker: Some(agent::Worker {
                session: place.tree.session,
                harness_id: worker.clone(),
            }),
        };
        let fields = EventFields {
            run: Some(place.tree.run),
            agent: Some(AgentId::worker(place.tree.session, &worker)),
            session: None,
            ..place.fields(id, None, started.into())
        };
        write(observed, fields);
    }

    /// A model request that completed, and telemetry's report of how long it took, both at its
    /// end: its line is said at its start, and it ends what it takes later, as a tool call does.
    fn request(line: &Line, usage: &Usage, place: &Place<'_>, observed: &mut Observed) {
        let model = usage.model.as_deref().unwrap_or(&line.model);
        let Ok(model) = DialSetting::from_reported(model) else {
            observed.skipped.push(NO_MODEL);
            return;
        };
        let Some(tokens) = tokens_of(usage) else {
            observed.skipped.push(NO_TOKENS);
            return;
        };
        let completed_at = i64::try_from(usage.takes_ms)
            .ok()
            .and_then(|takes| line.at_ms.checked_add(takes))
            .and_then(|ended| Timestamp::from_unix_millis(ended).ok());
        let Some(completed_at) = completed_at else {
            observed.skipped.push(NO_TIME);
            return;
        };
        let harness_id = counted("r", line.count);
        let completed = model_request::Completed {
            harness_id: Some(harness_id.clone()),
            model,
            tokens,
            billing: Billing::NONE,
        };
        let turn = place.turn.as_ref().map(|(_, turn)| *turn);
        let id = place.keyed::<model_request::Completed>(&harness_id);
        let fields = EventFields {
            at: completed_at,
            ..place.fields(id, turn, completed.into())
        };
        let Some(about) = write(observed, fields) else {
            return;
        };
        if *place.source == Source::Telemetry {
            let reported = model_request::Reported {
                about,
                on: model_request::ReportOn::Completed {
                    asked: None,
                    effort: None,
                    first_token: None,
                    duration: Duration::from_millis(usage.takes_ms).ok(),
                    thinking: None,
                    harness_cost: None,
                },
            };
            let id = place.report::<model_request::Reported>(about);
            let fields = EventFields {
                at: completed_at,
                ..place.fields(id, turn, reported.into())
            };
            write(observed, fields);
        }
    }

    /// A tool call: its call, said before it runs and after it ended, and its end after it ended,
    /// with telemetry's report of its result and how long it took. The hook that says it before it
    /// runs asks the rules whether it may.
    fn tool(
        &self,
        line: &Line,
        call: &Call<'_>,
        tested: Option<&Tested>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let Some((_, turn)) = &place.turn else {
            observed.skipped.push(OUTSIDE_A_TURN);
            return;
        };
        let Ok(harness_id) = ExternalId::from_reported(call.id) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a tool call",
            });
            return;
        };
        let Ok(tool) = ExternalId::from_reported(call.name) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a tool",
            });
            return;
        };
        let called = tool::Called {
            harness_id: Some(harness_id.clone()),
            tool: tool.clone(),
            class: None,
        };
        let id = place.keyed::<tool::Called>(&harness_id);
        write(observed, place.fields(id, Some(*turn), called.into()));
        if line.moment == Moment::Before {
            if *place.source == Source::Hook {
                self.ask(
                    Point::ToolAboutToRun,
                    tool,
                    call.input,
                    tested,
                    place,
                    observed,
                );
            }
            return;
        }
        let ended = i64::try_from(call.takes_ms)
            .ok()
            .and_then(|takes| line.at_ms.checked_add(takes))
            .and_then(|ended| Timestamp::from_unix_millis(ended).ok());
        let Some(ended) = ended else {
            observed.skipped.push(NO_TIME);
            return;
        };
        let (outcome, result) = match call.ends {
            ToolEnd::Result { text } => (tool::ToolOutcome::Ok, Some(text)),
            ToolEnd::Failure { text } => (tool::ToolOutcome::Failed, Some(text)),
            ToolEnd::Refused { .. } => (tool::ToolOutcome::Refused, None),
        };
        let finished = tool::Finished {
            harness_id: Some(harness_id.clone()),
            tool,
            outcome,
        };
        let id = place.keyed::<tool::Finished>(&harness_id);
        let fields = EventFields {
            at: ended,
            ..place.fields(id, Some(*turn), finished.into())
        };
        let Some(about) = write(observed, fields) else {
            return;
        };
        if *place.source == Source::Telemetry {
            let reported = tool::Reported {
                about,
                on: tool::ReportOn::Finished {
                    result_size: result
                        .and_then(|text| u64::try_from(text.len()).ok())
                        .and_then(|size| Count::new(size).ok()),
                    duration: Duration::from_millis(call.takes_ms).ok(),
                },
            };
            let id = place.report::<tool::Reported>(about);
            let fields = EventFields {
                at: ended,
                ..place.fields(id, Some(*turn), reported.into())
            };
            write(observed, fields);
        }
    }

    /// A permission that the session asked for. The hook that says it asks the rules.
    fn permission(
        &self,
        request: &str,
        tool: &str,
        input: &str,
        tested: Option<&Tested>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let Some((_, turn)) = &place.turn else {
            observed.skipped.push(OUTSIDE_A_TURN);
            return;
        };
        let Ok(harness_id) = ExternalId::from_reported(request) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a permission asked for",
            });
            return;
        };
        let Ok(tool) = ExternalId::from_reported(tool) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a tool",
            });
            return;
        };
        let requested = permission::Requested {
            harness_id: Some(harness_id.clone()),
            tool: tool.clone(),
            class: None,
        };
        let id = place.keyed::<permission::Requested>(&harness_id);
        write(observed, place.fields(id, Some(*turn), requested.into()));
        if *place.source == Source::Hook {
            self.ask(
                Point::PermissionRequested,
                tool,
                input,
                tested,
                place,
                observed,
            );
        }
    }

    /// What the harness decided of a permission that it asked for, keyed by the id of its ask as
    /// the request is: so every source that states the decision gives one event.
    fn decided(
        request: &str,
        tool: &str,
        verdict: Decision,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let Some((_, turn)) = &place.turn else {
            observed.skipped.push(OUTSIDE_A_TURN);
            return;
        };
        let Ok(harness_id) = ExternalId::from_reported(request) else {
            observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a permission asked for",
            });
            return;
        };
        let Ok(tool) = ExternalId::from_reported(tool) else {
            observed.skipped.push(Skipped::BadId {
                what: "the name of a tool",
            });
            return;
        };
        let decided = permission::Decided {
            harness_id: Some(harness_id.clone()),
            tool,
            verdict: match verdict {
                Decision::Allow => permission::PermissionVerdict::Allow,
                Decision::Deny => permission::PermissionVerdict::Deny,
            },
        };
        let id = place.keyed::<permission::Decided>(&harness_id);
        write(observed, place.fields(id, Some(*turn), decided.into()));
    }

    /// The ask of the hook before a prompt that nobody typed, under a tested version. It is asked
    /// before the prompt begins its turn, so it names the turn that is open then, where one is.
    fn ask_prompt(
        &self,
        text: &str,
        tested: Option<&Tested>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let subject = Subject::Prompt {
            text: text.to_owned(),
            typed: Typed::Nobody,
        };
        self.asked(Point::PromptSubmitted, subject, tested, place, observed);
    }

    /// The ask of a hook that waits, at a point that the declaration names, under a tested version:
    /// a tool call with its input as the harness gave it.
    fn ask(
        &self,
        point: Point,
        tool: ExternalId,
        input: &str,
        tested: Option<&Tested>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let Ok(input) = to_raw_value(input) else {
            return;
        };
        let subject = Subject::ToolCall {
            tool,
            class: None,
            input,
        };
        self.asked(point, subject, tested, place, observed);
    }

    /// The ask of a hook that waits about a subject, at a point that the declaration names, under
    /// a tested version.
    fn asked(
        &self,
        point: Point,
        subject: Subject,
        tested: Option<&Tested>,
        place: &Place<'_>,
        observed: &mut Observed,
    ) {
        let (Some(_), Some(can)) = (tested, self.declaration.points.get(&point)) else {
            return;
        };
        let mut ask = Ask::new(point, Through::Hook, place.at, place.cx.node, subject);
        ask.harness = Some(self.declaration.harness.clone());
        ask.run = Some(place.tree.run);
        ask.agent = Some(place.tree.agent);
        ask.session = Some(place.tree.session);
        ask.turn = place.turn.as_ref().map(|(_, turn)| *turn);
        ask.can = *can;
        observed.ask.get_or_insert(ask);
    }

    /// A limit of the account, which the status line writes.
    #[expect(
        clippy::too_many_arguments,
        reason = "a limit is read before the session of its line, so it takes the parts of a place one by one"
    )]
    fn limit(
        &self,
        window: &str,
        used_percent: u32,
        resets_at_ms: u64,
        at: Timestamp,
        source: &Source,
        cx: &Cx<'_>,
        observed: &mut Observed,
    ) {
        if !self.writes::<Limit>(source) {
            return;
        }
        let window = match window {
            "five_hour" => LimitWindow::FiveHour {},
            "weekly" => LimitWindow::Weekly {},
            other => {
                let Ok(name) = ExternalId::from_reported(other) else {
                    observed.skipped.push(Skipped::BadId {
                        what: "the name of a window of a limit",
                    });
                    return;
                };
                LimitWindow::Reported { name }
            }
        };
        let Some(account) = self.account() else {
            observed.skipped.push(BROKEN);
            return;
        };
        let used = Share::per_million(used_percent.saturating_mul(10_000).min(1_000_000))
            .unwrap_or(Share::WHOLE);
        let resets_at = i64::try_from(resets_at_ms)
            .ok()
            .and_then(|millis| Timestamp::from_unix_millis(millis).ok());
        let limit = Limit {
            account,
            window,
            used,
            resets_at,
        };
        let Ok(drawn) = draw(cx.clock, cx.entropy) else {
            observed.skipped.push(Skipped::NoId {
                what: "a limit of the account",
            });
            return;
        };
        let fields = EventFields {
            id: drawn.id(EventId::new),
            at,
            node: cx.node,
            source: source.clone(),
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: limit.into(),
        };
        write(observed, fields);
    }

    /// The account of the harness: a fake harness has one, the account of the provider
    /// `hive-fake` whose organisation is the harness's name.
    fn account(&self) -> Option<AccountRef> {
        let provider: ProviderName = native::HARNESS.parse().ok()?;
        let organisation = ExternalId::from_reported(self.declaration.harness.as_str()).ok()?;
        Some(AccountRef::Fingerprint {
            fingerprint: AccountFingerprint::derive(&provider, &organisation),
        })
    }

    /// A compaction of the context, which the hook writes.
    fn compacted(&self, place: &Place<'_>, observed: &mut Observed) {
        if !self.writes::<session::Compacted>(place.source) {
            return;
        }
        let Some(id) = place.made("a compaction", observed) else {
            return;
        };
        let compacted = session::Compacted {
            context_before: None,
            context_after: None,
        };
        let turn = place.turn.as_ref().map(|(_, turn)| *turn);
        write(observed, place.fields(id, turn, compacted.into()));
    }

    /// The status, which the status line reports on the start of the session: its model.
    fn status(line: &Line, session: &ExternalId, place: &Place<'_>, observed: &mut Observed) {
        if place.launched {
            observed.skipped.push(LAUNCHED_STATUS);
            return;
        }
        let about = place.keyed::<session::Started>(session);
        let reported = session::Reported {
            about,
            on: session::ReportOn::Started {
                model: DialSetting::from_reported(&line.model).ok(),
                effort: None,
                account: None,
                derived_from: None,
            },
        };
        let id = place.report::<session::Reported>(about);
        write(observed, place.fields(id, None, reported.into()));
    }

    /// The end of a turn, which the hook writes.
    fn turn_ended(&self, cause: TurnEndCause, place: &Place<'_>, observed: &mut Observed) {
        if !self.writes::<turn::Ended>(place.source) {
            return;
        }
        let Some((_, turn)) = &place.turn else {
            observed.skipped.push(OUTSIDE_A_TURN);
            return;
        };
        let Some(id) = place.made("the end of a turn", observed) else {
            return;
        };
        write(
            observed,
            place.fields(id, Some(*turn), turn::Ended::of(cause).into()),
        );
    }

    /// The end of the process, which the hook writes as the end of the session, and of the turn it
    /// ends with it, where Hive did not end the session. Hive wrote that end, as what it meant. The
    /// end of the session is keyed as the core keys it ([`session::Ended::reported`]): by the
    /// harness's id of the turn that it ended in, and under a made id where it ended in no turn.
    fn ended(&self, exit: i32, session: &ExternalId, place: &Place<'_>, observed: &mut Observed) {
        if *place.source != Source::Hook || place.cx.known.ended(place.tree.session).is_some() {
            return;
        }
        if let Some((_, turn)) = &place.turn
            && self.writes::<turn::Ended>(place.source)
            && let Some(id) = place.made("the end of a turn", observed)
        {
            let ended = turn::Ended::of(TurnEndCause::SessionEnded {});
            write(observed, place.fields(id, Some(*turn), ended.into()));
        }
        let cause = if exit == 0 {
            EndCause::Closed {}
        } else {
            EndCause::Crashed {}
        };
        let prompt = place.turn.as_ref().map(|(prompt, _)| prompt);
        let ended = session::Ended::reported(cause, session, prompt);
        let id = match &ended.harness_id {
            Some(prompt) => place.keyed::<session::Ended>(prompt),
            None => {
                let Some(id) = place.made("the end of a session at no prompt", observed) else {
                    return;
                };
                id
            }
        };
        write(observed, place.fields(id, None, ended.into()));
    }
}

/// One tool call of a line.
struct Call<'a> {
    id: &'a str,
    name: &'a str,
    input: &'a str,
    takes_ms: u64,
    ends: &'a ToolEnd,
}

/// One line in its place: what the events of the line share.
struct Place<'a> {
    cx: &'a Cx<'a>,
    source: &'a Source,
    at: Timestamp,
    tree: Tree,
    /// Whether Hive launched the session.
    launched: bool,
    /// The turn of the line, as the harness's id of it and its id, where the line is in one.
    turn: Option<(ExternalId, TurnId)>,
}

impl Place<'_> {
    /// The envelope of an event of the session of the line, in a turn or in none.
    fn fields(&self, id: EventId, turn: Option<TurnId>, data: Data) -> EventFields {
        EventFields {
            id,
            at: self.at,
            node: self.cx.node,
            source: self.source.clone(),
            run: Some(self.tree.run),
            agent: Some(self.tree.agent),
            session: Some(self.tree.session),
            turn,
            actor: None,
            data,
        }
    }

    /// The id of an event of a kind keyed by its occurrence, from the harness's id of it.
    fn keyed<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// The id of this source's report of a kind on an event.
    fn report<K: Kind>(&self, about: EventId) -> EventId {
        EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<K>(),
            source: self.source.clone(),
        })
    }

    /// A made id, from the clock and the source of randomness of the context, or none, with the
    /// reading skipped.
    fn made(&self, what: &'static str, observed: &mut Observed) -> Option<EventId> {
        match draw(self.cx.clock, self.cx.entropy) {
            Ok(drawn) => Some(drawn.id(EventId::new)),
            Err(_) => {
                observed.skipped.push(Skipped::NoId { what });
                None
            }
        }
    }
}

/// Makes an event and keeps it, or skips the step where it breaks a rule of its kind. It gives the
/// event's id where it kept it.
fn write(observed: &mut Observed, fields: EventFields) -> Option<EventId> {
    let id = fields.id;
    match Event::new(fields) {
        Ok(event) => {
            observed.events.push(event);
            Some(id)
        }
        Err(_) => {
            observed.skipped.push(BROKEN);
            None
        }
    }
}

/// The harness's id of what a step of this count is: a letter of what it is and the count. It is
/// a few ASCII letters and digits, so it is always an external id.
fn counted(what: &str, count: u64) -> ExternalId {
    ExternalId::from_reported(&format!("{what}{count}"))
        .unwrap_or_else(|error| panic!("{what}{count} is an external id: {error:?}"))
}

/// The tokens of a model request, or none where a count does not hold one of them.
fn tokens_of(usage: &Usage) -> Option<TokenCounts> {
    let cache_write = if usage.cache_write == 0 {
        Vec::new()
    } else {
        let lifetime = CacheLifetime::new(Duration::from_millis(CACHE_MS).ok()?).ok()?;
        vec![CacheWrite {
            lifetime,
            tokens: Count::new(usage.cache_write).ok()?,
        }]
    };
    TokenCounts::new(TokenCountFields {
        input: Count::new(usage.input).ok()?,
        output: Count::new(usage.output).ok()?,
        cache_read: Count::new(usage.cache_read).ok()?,
        cache_write,
    })
    .ok()
}

/// The lines of an input: each line without its line feed and a carriage return before it, and
/// no line that is blank.
fn lines_of(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.trim_ascii().is_empty())
}

/// The prefix of a resume of the native adapter, before the count of the lines read.
const LINES: &str = "lines=";

/// The input of a tool as a rewrite gives it: the text of a JSON string, and otherwise its JSON.
fn rewritten_input(rewritten: &RawValue) -> String {
    serde_json::from_str::<String>(rewritten.get()).unwrap_or_else(|_| rewritten.get().to_owned())
}

impl Adapter for NativeAdapter {
    fn declaration(&self) -> &Declaration {
        &self.declaration
    }

    /// Every line of an input in its order, from the hook, the status line, the stream, a
    /// transcript or telemetry. A part of a transcript gives a resume that counts the lines read
    /// so far, which is all that the adapter keeps: each line says all that its events need.
    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        if !matches!(
            input.source,
            Source::Hook
                | Source::StatusLine
                | Source::LaunchStream
                | Source::TranscriptImport
                | Source::Telemetry
        ) {
            return Err(ObserveError::NotMySource);
        }
        let mut observed = Observed::default();
        let read: Vec<Result<Line, Skipped>> = lines_of(input.bytes)
            .map(|bytes| self.read(bytes))
            .collect();
        let lines: Vec<&Line> = read.iter().filter_map(|line| line.as_ref().ok()).collect();
        let tested = self.tested(&lines, &mut observed);
        for line in &read {
            match line {
                Ok(line) => self.line(line, input.source, tested.as_ref(), cx, &mut observed),
                Err(skipped) => observed.skipped.push(skipped.clone()),
            }
        }
        observed.tested = tested;
        if *input.source == Source::TranscriptImport {
            let before = input
                .resume
                .and_then(|resume| resume.as_str().strip_prefix(LINES)?.parse::<u64>().ok())
                .unwrap_or(0);
            let read = u64::try_from(read.len()).unwrap_or(u64::MAX);
            observed.resume = Resume::new(format!("{LINES}{}", before.saturating_add(read)));
        }
        Ok(observed)
    }

    /// A [`Reply`] of the native dialect: the first of a refusal with its reason, a hold with its
    /// reason, the input of a tool call rewritten, and the context added, that the point can take;
    /// and otherwise the reply that goes on.
    fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
        let steered = tested.is_some_and(|tested| self.declaration.gives(tested));
        let can = if steered {
            self.declaration
                .points
                .get(&point)
                .copied()
                .unwrap_or_default()
                .and(point.most())
        } else {
            Can::default()
        };
        let reply = match &answer.go {
            Go::Refused { reason, .. } if can.refuse => Reply::Refused {
                why: reason.clone(),
            },
            Go::Held { reason, .. } if can.hold => Reply::Held {
                why: reason.clone(),
            },
            _ => match answer.rewritten.as_deref().filter(|_| can.rewrite) {
                Some(rewritten) => Reply::Rewritten {
                    input: rewritten_input(rewritten),
                },
                None if can.add_context && !answer.context.is_empty() => Reply::Context {
                    texts: answer.context.clone(),
                },
                None => Reply::GoOn,
            },
        };
        reply.bytes()
    }

    fn control(&self) -> Option<&dyn Control> {
        self.control.as_ref().map(|control| control as &dyn Control)
    }
}

/// What the reach of a session holds: the harness's id of it, and the version that its process
/// started with, which is the version of the token it was started under. It names no process:
/// the installed harness keeps its processes by session.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reaches {
    session: String,
    version: String,
}

/// An error of the harness, with its words.
fn harness_error(error: impl std::error::Error + Send + Sync + 'static) -> ControlError {
    ControlError::Harness(Box::new(error))
}

impl NativeControl {
    /// A token that the declaration gives, or `Untested` naming the token's own version.
    fn given(&self, tested: &Tested) -> Result<(), ControlError> {
        if self.declaration.gives(tested) {
            Ok(())
        } else {
            Err(ControlError::Untested(Untested {
                harness: tested.harness().clone(),
                version: tested.version().clone(),
            }))
        }
    }

    /// A call whose capability the declaration names, or `Cannot`.
    fn able(&self, needs: Option<Capability>) -> Result<(), ControlError> {
        if needs.is_none_or(|needs| self.declaration.can(needs)) {
            Ok(())
        } else {
            Err(ControlError::Cannot)
        }
    }

    /// The version that the installed harness reports, as `--version` asks it, or an error of the
    /// harness where it reports none or none that reads as a version.
    fn reported(&self) -> Result<HarnessVersion, ControlError> {
        let Some(reported) = self.install.version().map_err(harness_error)? else {
            return Err(harness_error(std::io::Error::other(
                "the installed harness reports no version",
            )));
        };
        HarnessVersion::from_reported(&reported).map_err(harness_error)
    }

    /// That the installed harness reports the token's version, asked just before a session
    /// starts, or `Untested` naming the version that it reports. A launch or a carry-over of
    /// another version is so refused before any process starts, whatever else would refuse it.
    fn installed_as(&self, tested: &Tested) -> Result<(), ControlError> {
        let version = self.reported()?;
        if version == *tested.version() {
            Ok(())
        } else {
            Err(ControlError::Untested(Untested {
                harness: self.declaration.harness.clone(),
                version,
            }))
        }
    }

    /// The session of a reach, whose harness reported the token's version, or `Gone` where the
    /// reach does not read and `Untested` naming the session's version where it is another.
    fn reached(&self, reach: &Reach, tested: &Tested) -> Result<String, ControlError> {
        let reaches: Reaches =
            serde_json::from_str(reach.as_str()).map_err(|_| ControlError::Gone)?;
        let version =
            HarnessVersion::from_reported(&reaches.version).map_err(|_| ControlError::Gone)?;
        if version == *tested.version() {
            Ok(reaches.session)
        } else {
            Err(ControlError::Untested(Untested {
                harness: self.declaration.harness.clone(),
                version,
            }))
        }
    }

    /// Starts a session with these flags of the native dialect, where the version that its process
    /// started with is the token's. The version that the harness reported when it was asked can
    /// change before the process starts, as a harness that updates itself does, and the process
    /// keeps the version it started with. So a process that started with another version, with
    /// none, or under an id that is no external id is ended, and the start is refused: a session
    /// of a version other than the token's is never reached under the token.
    fn start(&self, started: &Started, tested: &Tested) -> Result<Launched, ControlError> {
        let reached = self
            .install
            .start(&native::flags(started))
            .map_err(harness_error)?;
        let harness_id = match self.started_as(&reached, tested) {
            Ok(harness_id) => harness_id,
            Err(refused) => {
                let _ = self.install.end(&reached.session);
                return Err(refused);
            }
        };
        let reach = serde_json::to_string(&Reaches {
            session: reached.session,
            version: tested.version().as_str().to_owned(),
        })
        .map_err(harness_error)?;
        Ok(Launched::new(harness_id, Reach::new(reach)))
    }

    /// The harness's id of a session whose process started with the token's version, or why the
    /// start is refused: `Untested` naming the version that the process started with, or an error
    /// of the harness where it started with none, or none that reads as one, or where the id of
    /// the session is no external id.
    fn started_as(&self, reached: &Reached, tested: &Tested) -> Result<ExternalId, ControlError> {
        let version = match reached
            .version
            .as_deref()
            .map(HarnessVersion::from_reported)
        {
            Some(Ok(version)) => version,
            Some(Err(error)) => return Err(harness_error(error)),
            None => {
                return Err(harness_error(std::io::Error::other(
                    "the process of the session started with no version",
                )));
            }
        };
        if version != *tested.version() {
            return Err(ControlError::Untested(Untested {
                harness: self.declaration.harness.clone(),
                version,
            }));
        }
        ExternalId::from_reported(&reached.session).map_err(|_| {
            harness_error(std::io::Error::other(format!(
                "the harness started a session whose id is no external id: {:?}",
                reached.session
            )))
        })
    }
}

/// The harness's id of the session of a launch: the one that Hive gave it, and otherwise Hive's
/// own id of the session, which the native harness takes as its own.
fn id_of(launch: &Launch) -> String {
    launch.harness_id.as_ref().map_or_else(
        || launch.session.to_string(),
        |id| id.reported().into_owned(),
    )
}

/// Refuses a launch that names a cap, since the native harness holds a session to none, and one that is to
/// start alone, since it has no such mode.
fn as_it_can(launch: &Launch) -> Result<(), ControlError> {
    if launch.cap.is_some() || launch.alone.is_some() {
        return Err(ControlError::Cannot);
    }
    Ok(())
}

/// The model of a placement, where it names one.
fn model_of(placement: &Placement) -> Option<String> {
    match &**placement {
        PlacementFields::Chosen { model, .. } => Some(model.reported().into_owned()),
        PlacementFields::Observed { model, .. } => {
            model.as_ref().map(|model| model.reported().into_owned())
        }
    }
}

impl Control for NativeControl {
    fn installed(&self) -> Result<Tested, ControlError> {
        let version = self.reported()?;
        self.declaration
            .tested(&version)
            .map_err(ControlError::Untested)
    }

    /// Starts the session with its id, its model and its brief as the first prompt, where the
    /// installed harness reports the token's version and the process starts with it. The sink is
    /// given nothing: the control has no context to observe what the session emits in, and
    /// whoever reads the stream of the session observes it, as the toy adapter of the suite does.
    fn launch(
        &self,
        launch: Launch,
        tested: &Tested,
        _sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        as_it_can(&launch)?;
        self.installed_as(tested)?;
        let started = Started {
            session: Some(id_of(&launch)),
            model: model_of(&launch.placement),
            prompt: Some(launch.brief),
            ..Started::default()
        };
        self.start(&started, tested)
    }

    /// A follow-up or an interrupt, as one line on the session's standard input.
    fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let session = self.reached(reach, tested)?;
        self.able(Some(steer.needs()))?;
        let came = match steer {
            Steer::FollowUp(text) => Came::FollowUp(text),
            Steer::Interrupt => Came::Interrupt,
            Steer::AnswerPermission { request, verdict } => Came::Answered {
                id: request.reported().into_owned(),
                verdict: match verdict {
                    permission::PermissionVerdict::Allow => Decision::Allow,
                    permission::PermissionVerdict::Deny => Decision::Deny,
                },
            },
            _ => return Err(ControlError::Cannot),
        };
        if !self.install.runs(&session) {
            return Err(ControlError::Gone);
        }
        self.install
            .send(&session, &native::input_of(&came))
            .map_err(|_| ControlError::Gone)
    }

    /// A resume under the same id, a fork under the id of the new session, or a fresh session
    /// with its brief as the first prompt, each as a launch is started. The sink is given nothing,
    /// as for a launch.
    fn carry(
        &self,
        carry: CarryOver,
        tested: &Tested,
        _sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        self.able(carry.needs())?;
        if let CarryOver::Resume { launch, .. } | CarryOver::Fresh { launch, .. } = &carry {
            as_it_can(launch)?;
        }
        self.installed_as(tested)?;
        let started = match carry {
            CarryOver::Resume { launch, from, fork } => Started {
                session: fork.then(|| id_of(&launch)),
                resume: Some(from.reported().into_owned()),
                fork,
                model: model_of(&launch.placement),
                prompt: Some(launch.brief),
                ..Started::default()
            },
            CarryOver::Fresh { launch, .. } => Started {
                session: Some(id_of(&launch)),
                model: model_of(&launch.placement),
                prompt: Some(launch.brief),
                ..Started::default()
            },
            _ => return Err(ControlError::Cannot),
        };
        self.start(&started, tested)
    }

    fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let session = self.reached(reach, tested)?;
        self.install.end(&session).map_err(harness_error)
    }

    /// Takes the session up from its reach, where it runs, and changes nothing of it. The sink is
    /// given nothing, as for a launch.
    fn reattach(&self, reach: &Reach, _sink: Arc<dyn Sink>) -> Result<(), ControlError> {
        let reaches: Reaches =
            serde_json::from_str(reach.as_str()).map_err(|_| ControlError::Gone)?;
        if self.install.runs(&reaches.session) {
            Ok(())
        } else {
            Err(ControlError::Gone)
        }
    }
}

/// The fixture of the conformance suite for the native dialect: a new adapter of the harness
/// `hive-fake`, which controls an installed harness in memory of its own.
pub fn make() -> NativeAdapter {
    NativeAdapter::controlling(kit_harness(), Arc::new(Memory::waiting()))
}

/// The places of a machine that the script of the suite names: a folder, a host and a user.
const PLACES: [&str; 3] = ["/srv/work/project-a", "node-a.example.org", "person-a"];

/// The surfaces of a recording of the suite: one hook, the status line, the stream, the
/// transcript and telemetry.
const RECORDED: [Surface; 5] = [
    Surface::HookHttp,
    Surface::StatusLine,
    Surface::Stream,
    Surface::Transcript,
    Surface::Telemetry,
];

/// The fixture of the conformance suite: the script of the suite ([`suite_script`]) played by the
/// engine through the native dialect and carried by [`Direct`], with each hook let go on and each
/// wait given what it waits for, as the inputs of each source in their order and the bytes of the
/// transcript, with the places of a machine that the script names.
pub fn recording(take: &Take) -> Recording {
    let mut inputs = Vec::new();
    let mut transcript = Vec::new();
    let mut direct = Direct(|one: &Emitted| {
        if one.surface == Surface::Transcript {
            transcript.extend_from_slice(&one.bytes);
        } else {
            inputs.push((one.surface.source(), one.bytes.clone()));
        }
        one.answered.then(|| Reply::GoOn.bytes())
    });
    played_out(suite_script(take), &RECORDED, &mut direct)
        .unwrap_or_else(|error| panic!("a play carried in this process failed: {error}"));
    Recording::new(inputs, Some(transcript))
        .with_places(PLACES.iter().map(|place| (*place).to_owned()).collect())
}

/// What a step that waits is given as it waits, in a play of the kit's own: a follow-up of a few
/// words, an interrupt, the end of the workers, or a stop. A play of the kit's own answers no
/// permission, so a wait for an answer is given nothing.
fn came_for(awaited: Awaited) -> Option<Came> {
    match awaited {
        Awaited::FollowUp => Some(Came::FollowUp("Go on.".into())),
        Awaited::Interrupt => Some(Came::Interrupt),
        Awaited::Workers => Some(Came::WorkersEnded),
        Awaited::Stop => Some(Came::Stop),
        Awaited::Answer => None,
    }
}

/// Plays a script through the native dialect on these surfaces to its end, and gives its exit
/// code. Each thing that it says is carried in its order and the answer of each answered one goes
/// back to the engine before the next is carried, as [`super::carry::play`] does, and each step
/// that waits is given what it waits for as it waits, since a stop given before the step that
/// waits for it would end the session there.
fn played_out(script: Script, surfaces: &[Surface], carry: &mut dyn Carry) -> io::Result<i32> {
    let mut engine = Engine::new(script, Box::new(Native), Surfaces(surfaces.to_vec()));
    loop {
        match engine.step() {
            Next::Say(emitted) => {
                for one in &emitted {
                    if let Some(answer) = carry.carry(one)?
                        && one.answered
                    {
                        engine.answered(one.surface, &answer);
                    }
                }
            }
            Next::Wait(awaited) => match came_for(awaited) {
                Some(came) => engine.came(came),
                None => {
                    return Err(io::Error::other(format!(
                        "the session waits for {awaited:?}, which a play of the kit's own gives no session"
                    )));
                }
            },
            Next::Done(exit) => return Ok(exit),
        }
    }
}

/// The fixture of the conformance suite: an adapter that controls an installed fake harness kept
/// in memory, and that harness.
pub fn controls() -> Controls<NativeAdapter> {
    let memory = Arc::new(Memory::waiting());
    Controls::Yes {
        adapter: NativeAdapter::controlling(kit_harness(), memory.clone()),
        harness: memory,
    }
}

/// The script that a recording of the suite plays: every step that a script can hold, once, and
/// every end of a tool call, with a brief that nobody typed and a follow-up that the person typed, in a session of the take's version and id with one worker. It works
/// in a folder, runs a command on a host and reads a file of a user: the places of a machine that
/// [`recording`] names.
pub fn suite_script(take: &Take) -> Script {
    let usage = |model: Option<&str>| Usage {
        input: 1200,
        cache_read: 48_000,
        cache_write: 3000,
        output: 900,
        takes_ms: 4000,
        model: model.map(str::to_owned),
    };
    let tool = |id: &str, name: &str, input: &str, takes_ms: u64, ends: ToolEnd| Step::Tool {
        id: id.into(),
        name: name.into(),
        input: input.into(),
        takes_ms,
        ends,
    };
    let steps = vec![
        (0, Step::Start { resumed_from: None }),
        (
            0,
            Step::Prompt {
                text: "Deliver the ticket.".into(),
                nobody: true,
            },
        ),
        (
            1000,
            Step::Spawn {
                session: "developer".into(),
                role: Some("developer".into()),
            },
        ),
        (2000, Step::Request(usage(None))),
        (
            6000,
            tool(
                "call-1",
                "Bash",
                "ssh node-a.example.org cargo test",
                40_000,
                ToolEnd::Result { text: "ok".into() },
            ),
        ),
        (
            46_000,
            tool(
                "call-2",
                "Read",
                "/home/person-a/notes.md",
                100,
                ToolEnd::Failure {
                    text: "no such file".into(),
                },
            ),
        ),
        (
            46_100,
            tool(
                "call-3",
                "Bash",
                "rm -r target",
                0,
                ToolEnd::Refused {
                    text: "not in this workspace".into(),
                },
            ),
        ),
        (
            46_200,
            Step::Permission {
                id: "ask-1".into(),
                tool: "Bash".into(),
                input: "git push".into(),
            },
        ),
        (
            47_000,
            Step::Question {
                id: "question-1".into(),
                text: "Which branch?".into(),
            },
        ),
        (
            48_000,
            Step::Limit {
                window: "five_hour".into(),
                used_percent: 40,
                resets_at_ms: 18_000_000,
            },
        ),
        (49_000, Step::Compact),
        (50_000, Step::Status),
        (60_000, Step::Await(Awaited::Workers)),
        (61_000, Step::Stop),
        (120_000, Step::Await(Awaited::FollowUp)),
        (121_000, Step::Request(usage(Some("model-b")))),
        (130_000, Step::Await(Awaited::Interrupt)),
        (140_000, Step::Await(Awaited::Stop)),
        (140_000, Step::End { exit: 0 }),
    ];
    Script {
        script: SCRIPT,
        harness: native::HARNESS.into(),
        version: take
            .version
            .as_ref()
            .map(|version| version.as_str().to_owned()),
        session: take.session.clone(),
        parent: None,
        model: "model-a".into(),
        workspace: PLACES[0].into(),
        start_ms: 1_894_003_200_000,
        steps: steps
            .into_iter()
            .zip(1..)
            .map(|((at_ms, step), turn_of)| Timed {
                at_ms,
                turn_of,
                step,
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use hive_adapter::Alone;
    use hive_adapter::suite::StandIn;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::cost::Money;
    use hive_core::event::Keying;
    use hive_core::id::{NodeId, SessionId};

    use super::*;
    use crate::fake::args::live;
    use crate::fake::install::{Folder, running_line, waiting_script, what_of};
    use crate::fake::script::example;

    hive_adapter::adapter_suite!(make, recording, controls);

    /// What Hive knows in a test of the kit: nothing launched, nothing ended and no start held.
    struct Nothing;

    impl hive_adapter::Known for Nothing {
        fn session(&self, _: &ExternalId) -> Option<Tree> {
            None
        }

        fn ended(&self, _: hive_core::id::SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, _: hive_core::id::SessionId) -> bool {
            false
        }
    }

    /// The node of the tests.
    fn node() -> NodeId {
        NodeId::new(
            Timestamp::from_unix_millis(example::START_MS)
                .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}")),
            [7; hive_core::id::RANDOM_BYTES],
        )
    }

    /// One line said on one surface, with the line it holds.
    struct Said {
        surface: Surface,
        bytes: Vec<u8>,
        line: Line,
    }

    /// Plays a script through these surfaces to its end, as the recording of the suite is played,
    /// each hook let go on and each wait given what it waits for, and gives each line said, in
    /// order.
    fn said(script: Script, surfaces: &[Surface]) -> Vec<Said> {
        let mut said = Vec::new();
        let mut direct = Direct(|one: &Emitted| {
            let line = serde_json::from_slice(&one.bytes)
                .unwrap_or_else(|error| panic!("the native dialect said no line: {error}"));
            said.push(Said {
                surface: one.surface,
                bytes: one.bytes.clone(),
                line,
            });
            one.answered.then(|| Reply::GoOn.bytes())
        });
        played_out(script, surfaces, &mut direct)
            .unwrap_or_else(|error| panic!("a play carried in this process failed: {error}"));
        said
    }

    /// Observes each line said as an input of its own, with one context, and gives what each
    /// gave.
    fn observed(adapter: &NativeAdapter, said: &[Said]) -> Vec<Observed> {
        let clock = SimulatedClock::new(
            Timestamp::from_unix_millis(example::START_MS)
                .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}")),
        );
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node(), &clock, &entropy, &Nothing);
        said.iter()
            .map(|one| {
                let source = one.surface.source();
                adapter
                    .observe(Input::new(&source, &one.bytes), &cx)
                    .unwrap_or_else(|error| {
                        panic!("the adapter refused a line of its own dialect: {error}")
                    })
            })
            .collect()
    }

    /// The kinds that one line of a step gives from its source, in their order: the table of the
    /// module's doc, step by step.
    fn kinds(line: &Line, source: &Source) -> Vec<&'static str> {
        let hook = *source == Source::Hook;
        let telemetry = *source == Source::Telemetry;
        match &line.step {
            Step::Start { .. } => vec!["session.started", "session.reported"],
            Step::Prompt { .. } if line.moment == Moment::Before => vec![],
            Step::Prompt { .. } => vec!["turn.started"],
            Step::Spawn { .. } if hook => vec!["agent.started"],
            Step::Request(_) if telemetry => {
                vec!["model_request.completed", "model_request.reported"]
            }
            Step::Request(_) => vec!["model_request.completed"],
            Step::Tool { .. } if line.moment == Moment::Before => vec!["tool.called"],
            Step::Tool { .. } if telemetry => vec!["tool.called", "tool.finished", "tool.reported"],
            Step::Tool { .. } => vec!["tool.called", "tool.finished"],
            Step::Permission { .. } => vec!["permission.requested"],
            Step::Decided { .. } => vec!["permission.decided"],
            Step::Limit { .. } if *source == Source::StatusLine => vec!["account.limit_observed"],
            Step::Compact if hook => vec!["session.compacted"],
            Step::Status => vec!["session.reported"],
            Step::Await(Awaited::Interrupt) | Step::Stop if hook => vec!["turn.ended"],
            Step::End { .. } if hook && line.turn.is_some() => vec!["turn.ended", "session.ended"],
            Step::End { .. } if hook => vec!["session.ended"],
            _ => Vec::new(),
        }
    }

    /// The surfaces of the tests of this module: every surface with one hook.
    const SURFACES: [Surface; 5] = [
        Surface::HookHttp,
        Surface::StatusLine,
        Surface::Stream,
        Surface::Transcript,
        Surface::Telemetry,
    ];

    /// Every step of a script, said on every surface, gives from each source the events of its
    /// kind that the module's table names, and nothing else; every step that the dialect says
    /// gives an event from some source; and nothing is skipped but the question, by the hook.
    #[test]
    fn every_step_gives_the_event_of_its_kind() {
        let adapter = NativeAdapter::observing(kit_harness());
        let said = said(example::every_step(), &SURFACES);
        let observed = observed(&adapter, &said);
        let mut steps: BTreeMap<u64, (String, usize)> = BTreeMap::new();
        for (one, observed) in said.iter().zip(&observed) {
            let source = one.surface.source();
            let gave: Vec<&str> = observed
                .events
                .iter()
                .map(|event| event.data.name())
                .collect();
            assert_eq!(
                gave,
                kinds(&one.line, &source),
                "the step {:?} said {:?} on {:?} gave other events than its kind: look at NativeAdapter::line in crates/hive-testkit/src/fake/adapter.rs",
                one.line.step,
                one.line.moment,
                one.surface
            );
            let question = matches!(one.line.step, Step::Question { .. }) && source == Source::Hook;
            let skipped: &[Skipped] = if question { &[QUESTION] } else { &[] };
            assert_eq!(
                observed.skipped, skipped,
                "the step {:?} said on {:?} was skipped: look at NativeAdapter::line in crates/hive-testkit/src/fake/adapter.rs",
                one.line.step, one.surface
            );
            let point = match &one.line.step {
                Step::Tool { .. } if one.line.moment == Moment::Before => {
                    Some(Point::ToolAboutToRun)
                }
                Step::Prompt { .. } if one.line.moment == Moment::Before => {
                    Some(Point::PromptSubmitted)
                }
                Step::Permission { .. } if source == Source::Hook => {
                    Some(Point::PermissionRequested)
                }
                _ => None,
            };
            assert_eq!(
                observed.ask.as_ref().map(|ask| ask.point),
                point,
                "the step {:?} said on {:?} gave another ask than its point: look at NativeAdapter::ask in crates/hive-testkit/src/fake/adapter.rs",
                one.line.step,
                one.surface
            );
            let entry = steps
                .entry(one.line.count)
                .or_insert_with(|| (format!("{:?}", one.line.step), 0));
            entry.1 += gave.len();
        }
        for (count, (step, events)) in &steps {
            let question = step.starts_with("Question");
            assert!(
                question || *events > 0,
                "the step {count}, {step}, gave no event from any source: look at NativeAdapter::line in crates/hive-testkit/src/fake/adapter.rs"
            );
        }
        let every = example::every_step();
        let said_by_nothing = every
            .steps
            .iter()
            .filter(|timed| matches!(timed.step, Step::Await(Awaited::Workers | Awaited::Stop)))
            .count();
        assert_eq!(
            steps.len() + said_by_nothing,
            every.steps.len(),
            "a step of the script was said by no line"
        );
    }

    /// The end of a session is keyed as the core keys it ([`session::Ended::reported`]): an end in a
    /// turn by the harness's id of that turn, which is that of its prompt, under the id that this
    /// key derives, and an end in no turn, as of a session that took no prompt, by no id of the
    /// harness and under a made id. The harness's id of the session keys neither.
    #[test]
    fn an_end_is_keyed_as_the_core_keys_it() {
        let adapter = NativeAdapter::observing(kit_harness());
        let start = (0, Step::Start { resumed_from: None });
        let prompt = (
            0,
            Step::Prompt {
                text: "Deliver the ticket.".into(),
                nobody: false,
            },
        );
        let end = (1000, Step::End { exit: 0 });
        let session = ExternalId::from_reported("coordinator")
            .unwrap_or_else(|error| panic!("coordinator is an external id: {error:?}"));
        for (steps, in_turn) in [
            (vec![start.clone(), prompt, end.clone()], true),
            (vec![start, end], false),
        ] {
            let said = said(example::script(steps), &SURFACES);
            let observed = observed(&adapter, &said);
            let ends: Vec<(&Line, &Event)> = said
                .iter()
                .zip(&observed)
                .flat_map(|(one, observed)| observed.events.iter().map(|event| (&one.line, event)))
                .filter(|(_, event)| event.data.name() == "session.ended")
                .collect();
            let [(line, event)] = ends.as_slice() else {
                panic!(
                    "the script gave the ends {ends:?}, and not one: look at NativeAdapter::ended in crates/hive-testkit/src/fake/adapter.rs"
                );
            };
            let Data::SessionEnded(ended) = &event.data else {
                panic!("an end of a session: {event:?}");
            };
            let prompt = line.turn.map(|count| counted("t", count));
            assert_eq!(prompt.is_some(), in_turn, "the end is in a turn: {line:?}");
            assert_eq!(
                *ended,
                session::Ended::reported(EndCause::Closed {}, &session, prompt.as_ref()),
                "look at NativeAdapter::ended in crates/hive-testkit/src/fake/adapter.rs"
            );
            match &prompt {
                Some(prompt) => {
                    let key = EventKey {
                        session: event
                            .session
                            .unwrap_or_else(|| panic!("an end names its session")),
                        kind: KindName::of::<session::Ended>(),
                        harness_id: prompt.clone(),
                    };
                    assert_eq!(event.id, EventId::derived(&key), "an end in a turn");
                }
                None => assert!(!event.id.is_derived(), "an end in no turn has a made id"),
            }
        }
    }

    /// A step that two sources state gives one event of each kind keyed by its occurrence, under
    /// one id: each source derives it from the same key, and the hook's line before a tool call
    /// runs and its line after it ended give one call.
    #[test]
    fn the_same_step_from_two_sources_gives_one_id() {
        let adapter = NativeAdapter::observing(kit_harness());
        let said = said(example::every_step(), &SURFACES);
        let observed = observed(&adapter, &said);
        /// For each kind of each step, by its count: the ids it was given, and the surfaces and
        /// moments that gave it.
        type Given = BTreeMap<(u64, &'static str), (BTreeSet<EventId>, BTreeSet<String>)>;
        let mut ids = Given::new();
        for (one, observed) in said.iter().zip(&observed) {
            for event in &observed.events {
                if event.data.keying() != Keying::Occurrence {
                    continue;
                }
                let entry = ids.entry((one.line.count, event.data.name())).or_default();
                entry.0.insert(event.id);
                entry
                    .1
                    .insert(format!("{:?} {:?}", one.surface, one.line.moment));
            }
        }
        assert!(
            ids.values().any(|(_, sources)| sources.len() >= 3),
            "no step was stated by three sources, so the test proves nothing: look at the surfaces of the test"
        );
        for ((count, kind), (ids, sources)) in &ids {
            assert_eq!(
                ids.len(),
                1,
                "the step {count} gave {kind} under {} ids from {sources:?}: look at Place::keyed and `counted` in crates/hive-testkit/src/fake/adapter.rs",
                ids.len()
            );
        }
    }

    /// A line of another version of the native dialect is skipped for its version, before any
    /// field of it is read, so that a later form with fields this build does not know is skipped
    /// as a line of a later version. A line of this version with such a field does not read, and a
    /// line of another harness is skipped for its harness.
    #[test]
    fn a_line_of_another_version_is_skipped_and_named() {
        let adapter = NativeAdapter::observing(kit_harness());
        let said = said(example::every_step(), &[Surface::HookHttp]);
        let start = said
            .first()
            .unwrap_or_else(|| panic!("the script said nothing on the hook"));
        let text = String::from_utf8(start.bytes.clone())
            .unwrap_or_else(|error| panic!("a line is UTF-8: {error}"));
        let marked = format!("\"fake\":{LINE}");
        assert!(
            text.starts_with(&format!("{{{marked},")),
            "a line does not begin with its version: look at Line in crates/hive-testkit/src/fake/native.rs: {text}"
        );
        let other = |by: &str| text.replacen(&marked, by, 1);
        let clock = SimulatedClock::new(
            Timestamp::from_unix_millis(example::START_MS)
                .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}")),
        );
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node(), &clock, &entropy, &Nothing);
        let another_harness =
            text.replacen("\"harness\":\"hive-fake\"", "\"harness\":\"other\"", 1);
        for (given, skipped) in [
            (other("\"fake\":2,\"later\":true"), OTHER_VERSION),
            (other("\"fake\":0"), OTHER_VERSION),
            (other("\"fake\":1,\"later\":true"), NOT_NATIVE),
            (other("\"fake\":\"1\""), NOT_NATIVE),
            (text.replacen(&format!("{marked},"), "", 1), NOT_NATIVE),
            (another_harness, OTHER_HARNESS),
        ] {
            let observed = adapter
                .observe(Input::new(&Source::Hook, given.as_bytes()), &cx)
                .unwrap_or_else(|error| panic!("the adapter refused the hook: {error}"));
            assert_eq!(
                (observed.events.len(), observed.skipped.as_slice()),
                (0, [skipped.clone()].as_slice()),
                "the line was not skipped for its reason: look at NativeAdapter::read in crates/hive-testkit/src/fake/adapter.rs: {given}"
            );
        }
        let observed = adapter
            .observe(Input::new(&Source::Hook, text.as_bytes()), &cx)
            .unwrap_or_else(|error| panic!("the adapter refused the hook: {error}"));
        assert!(
            observed.skipped.is_empty() && !observed.events.is_empty(),
            "the line of this version as it was said did not read: {observed:?}"
        );
    }

    /// The version of this text, which is one.
    fn version_of(text: &str) -> HarnessVersion {
        HarnessVersion::from_reported(text)
            .unwrap_or_else(|error| panic!("{text} is a version: {error}"))
    }

    /// The launch of a session with the brief `Deliver the ticket.`, under the harness's id that
    /// Hive gives it. The random part of Hive's own id of the session tells two launches apart.
    fn launch_as(harness_id: &str, random: u8) -> Launch {
        let mut launch = Launch::new(
            SessionId::new(
                Timestamp::from_unix_millis(example::START_MS)
                    .unwrap_or_else(|error| panic!("{error:?}")),
                [random; hive_core::id::RANDOM_BYTES],
            ),
            placement(),
            PathBuf::from("workspace"),
            PathBuf::from("profile"),
            "Deliver the ticket.".into(),
        );
        launch.harness_id =
            Some(ExternalId::from_reported(harness_id).unwrap_or_else(|error| panic!("{error:?}")));
        launch
    }

    /// The launch of the session `coordinator` with the brief `Deliver the ticket.`, under the
    /// harness's id that Hive gives it.
    fn launch_of_coordinator() -> Launch {
        launch_as("coordinator", 3)
    }

    /// A script that waits for a follow-up, an interrupt and a stop, in this order, after its
    /// first prompt.
    fn waits_three_times() -> Script {
        example::script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (1000, Step::Await(Awaited::FollowUp)),
            (2000, Step::Await(Awaited::Interrupt)),
            (3000, Step::Await(Awaited::Stop)),
            (3000, Step::End { exit: 0 }),
        ])
    }

    /// A script that asks for a permission, waits for its answer, makes the call, and waits for a
    /// stop.
    fn waits_for_an_answer() -> Script {
        example::script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (
                1000,
                Step::Permission {
                    id: "ask-1".into(),
                    tool: "Bash".into(),
                    input: "git push".into(),
                },
            ),
            (2000, Step::Await(Awaited::Answer)),
            (3000, example::tool("ask-1", "git push")),
            (4000, Step::Await(Awaited::Stop)),
            (4000, Step::End { exit: 0 }),
        ])
    }

    /// The answer to a permission as a steer of control.
    fn answer_of(request: &str, verdict: permission::PermissionVerdict) -> Steer {
        Steer::AnswerPermission {
            request: ExternalId::from_reported(request)
                .unwrap_or_else(|error| panic!("{request} is an id: {error:?}")),
            verdict,
        }
    }

    /// A launched session whose script waits for the answer to its permission stays at its wait
    /// until the answer to that permission comes through control, and then goes on to its next
    /// wait. The answer reaches the harness as one line of the session, in memory and in a process
    /// of the program alike.
    #[test]
    fn a_launched_session_goes_on_with_the_answer_to_its_permission() {
        let memory = Arc::new(Memory::default());
        let scratch = live::Scratch::new();
        let folder = Arc::new(
            Folder::new(scratch.path().join("installed"), live::the_program())
                .unwrap_or_else(|error| panic!("the folder of the harness was not made: {error}")),
        );
        let installs: [(&str, Arc<dyn Install>); 2] = [
            ("memory", Arc::clone(&memory) as Arc<dyn Install>),
            ("folder", Arc::clone(&folder) as Arc<dyn Install>),
        ];
        let installed = folder.installed();
        for (kind, install) in installs {
            let said = |count: u64| {
                let at = || match kind {
                    "memory" => memory.said("coordinator"),
                    _ => installed.said("coordinator"),
                };
                crate::runner::process::until(
                    core::time::Duration::from_secs(60),
                    core::time::Duration::from_millis(5),
                    || (at() == count).then_some(()),
                )
                .is_some()
            };
            install.install(Some(version_of("1.0.0")));
            install.script(waits_for_an_answer());
            let adapter = NativeAdapter::controlling(kit_harness(), Arc::clone(&install));
            let control = adapter
                .control()
                .unwrap_or_else(|| panic!("the adapter of {kind} controls none"));
            let token = control
                .installed()
                .unwrap_or_else(|error| panic!("the harness in {kind} gave no token: {error}"));
            let launched = control
                .launch(launch_of_coordinator(), &token, Arc::new(Nowhere))
                .unwrap_or_else(|error| panic!("the launch in {kind} failed: {error}"));
            assert!(
                said(3),
                "the session in {kind} did not come to its wait for the answer"
            );
            if kind == "memory" {
                assert!(
                    said(3),
                    "the session in memory went past its wait before the answer to its permission came: look at Engine::take"
                );
            }
            control
                .steer(
                    &launched.reach,
                    answer_of("ask-1", permission::PermissionVerdict::Deny),
                    &token,
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "the answer to a permission was refused in {kind}: {error}. Next: declare Capability::AnswerPermission and send it in NativeControl::steer"
                    )
                });
            assert!(
                said(5),
                "the session in {kind} did not go on to its wait for the stop after the answer to its permission"
            );
            control
                .stop(&launched.reach, &token)
                .unwrap_or_else(|error| panic!("the stop in {kind} failed: {error}"));
            let answers: Vec<String> = install
                .reached()
                .into_iter()
                .filter(|line| line.contains("answer"))
                .collect();
            let reached = |id: &str, verdict| {
                Reached {
                    session: "coordinator".into(),
                    version: Some("1.0.0".into()),
                    what: native::input_of(&Came::Answered {
                        id: id.into(),
                        verdict,
                    }),
                }
                .text()
            };
            assert_eq!(
                answers,
                vec![reached("ask-1", Decision::Deny)],
                "the answer did not reach the harness in {kind} as a line of the session"
            );
        }
    }

    /// A play of the kit's own gives no answer to a permission, so a script that waits for one is
    /// refused with the reason, and not played on.
    #[test]
    fn a_play_of_the_kit_refuses_a_wait_for_an_answer_with_its_reason() {
        let mut direct = Direct(|one: &Emitted| one.answered.then(|| Reply::GoOn.bytes()));
        let error = played_out(waits_for_an_answer(), &[], &mut direct)
            .err()
            .unwrap_or_else(|| panic!("a play of the kit played a wait for an answer"));
        assert!(
            error
                .to_string()
                .contains("which a play of the kit's own gives no session"),
            "the refusal does not say why: {error}. Look at played_out"
        );
    }

    /// The installed harness in a folder keeps what each process of a session writes on its
    /// standard output, by session: the whole stream once the process ended, and after it what a
    /// process that takes the session up again writes. A session that it has no process of has an
    /// empty stream.
    #[test]
    fn a_folder_keeps_the_stream_of_each_session_whole_and_apart() {
        let scratch = live::Scratch::new();
        let folder = Folder::new(scratch.path().join("installed"), live::the_program())
            .unwrap_or_else(|error| panic!("the folder of the harness was not made: {error}"));
        folder.install(Some(version_of("1.0.0")));
        folder.script(example::script(vec![
            (0, Step::Start { resumed_from: None }),
            (1000, Step::Await(Awaited::Interrupt)),
            (
                2000,
                Step::Prompt {
                    text: "Go on.".into(),
                    nobody: false,
                },
            ),
            (3000, Step::Await(Awaited::Stop)),
            (4000, Step::End { exit: 0 }),
        ]));
        let lines = |session: &str| {
            let stream = folder.installed().stream(session);
            assert!(
                stream.is_empty() || stream.ends_with(b"\n"),
                "the last line of the stream of {session} is not whole, though its process ended"
            );
            String::from_utf8_lossy(&stream)
                .lines()
                .map(|line| {
                    serde_json::from_str::<serde_json::Value>(line)
                        .unwrap_or_else(|error| panic!("a line of the stream is no JSON: {error}"))
                })
                .collect::<Vec<_>>()
        };
        // A stop that comes before a session is granted its first place ends it with nothing
        // written, so each process is stopped only once it went past the steps of this count.
        let play = |started: Started, sent: Option<&Came>, count: u64| {
            folder
                .start(&native::flags(&started))
                .unwrap_or_else(|error| panic!("the session did not start: {error}"));
            if let Some(came) = sent {
                folder
                    .send("coordinator", &native::input_of(came))
                    .unwrap_or_else(|error| panic!("the session took no line: {error}"));
            }
            crate::runner::process::until(
                core::time::Duration::from_secs(60),
                core::time::Duration::from_millis(5),
                || (folder.installed().said("coordinator") == count).then_some(()),
            )
            .unwrap_or_else(|| panic!("the session did not go on at the count {count}"));
            folder
                .end("coordinator")
                .unwrap_or_else(|error| panic!("the session did not end: {error}"));
        };
        play(
            Started {
                session: Some("coordinator".into()),
                ..Started::default()
            },
            None,
            1,
        );
        let first = lines("coordinator");
        assert!(
            !first.is_empty(),
            "the stream of the session is not kept: look at connected in crates/hive-testkit/src/fake/install.rs"
        );
        play(
            Started {
                resume: Some("coordinator".into()),
                ..Started::default()
            },
            Some(&Came::Interrupt),
            3,
        );
        let both = lines("coordinator");
        assert!(
            both.len() > first.len() && both.starts_with(&first),
            "the stream of the process that took the session up again does not follow the one before: {both:?}"
        );
        assert!(
            lines("another").is_empty(),
            "a session that ran no process has a stream"
        );
    }

    /// The same calls of control give the same journal and the same processes, kept in memory and
    /// kept in a folder by the program: `--version` once for the token and once as the session
    /// starts, the start with its flags, each line sent, and the stop; one process while the
    /// session runs and none after its stop.
    ///
    /// It holds what reaches the harness, and not the steps that the session plays: the harness in
    /// memory plays each line as it is sent, and a process of the program takes each line where it
    /// waits, so the steps that each has played at one moment differ. That a stop sent just after
    /// a steer plays after it in a process of the program is held by
    /// `fake::args::tests::a_steer_followed_at_once_by_a_stop_plays_the_steer_first`.
    #[test]
    fn the_memory_harness_and_the_folder_harness_keep_the_same_journal() {
        let script = waits_three_times();
        let scratch = live::Scratch::new();
        let folder = Folder::new(scratch.path().join("installed"), live::the_program())
            .unwrap_or_else(|error| panic!("the folder of the harness was not made: {error}"));
        let installs: [(&str, Arc<dyn Install>); 2] = [
            ("memory", Arc::new(Memory::default())),
            ("folder", Arc::new(folder)),
        ];
        let mut kept = Vec::new();
        for (kind, install) in installs {
            install.install(Some(version_of("1.0.0")));
            install.script(script.clone());
            let adapter = NativeAdapter::controlling(kit_harness(), Arc::clone(&install));
            let control = adapter
                .control()
                .unwrap_or_else(|| panic!("the adapter of {kind} controls none"));
            let token = control
                .installed()
                .unwrap_or_else(|error| panic!("the harness in {kind} gave no token: {error}"));
            let launch = launch_of_coordinator();
            let calls = |control: &dyn Control| -> Result<Vec<String>, ControlError> {
                let launched = control.launch(launch.clone(), &token, Arc::new(Nowhere))?;
                let running = install.running();
                control.steer(&launched.reach, Steer::FollowUp("Go on.".into()), &token)?;
                control.steer(&launched.reach, Steer::Interrupt, &token)?;
                control.stop(&launched.reach, &token)?;
                Ok(running)
            };
            let running = calls(control)
                .unwrap_or_else(|error| panic!("a call of control on {kind} failed: {error}"));
            kept.push((kind, install.reached(), running, install.running()));
        }
        let [
            (_, memory, memory_running, memory_after),
            (_, folder, folder_running, folder_after),
        ] = <[_; 2]>::try_from(kept)
            .unwrap_or_else(|_| panic!("two installed harnesses were not kept"));
        let version = Some("1.0.0".to_owned());
        let reached = |session: &str, what: &str| {
            Reached {
                session: session.to_owned(),
                version: version.clone(),
                what: what.to_owned(),
            }
            .text()
        };
        let flags = native::flags(&Started {
            session: Some("coordinator".into()),
            model: Some("model-a".into()),
            prompt: Some("Deliver the ticket.".into()),
            ..Started::default()
        });
        let expected = vec![
            reached("", "--version"),
            reached("", "--version"),
            reached("coordinator", &what_of(&flags)),
            reached(
                "coordinator",
                &native::input_of(&Came::FollowUp("Go on.".into())),
            ),
            reached("coordinator", &native::input_of(&Came::Interrupt)),
            reached("coordinator", &native::input_of(&Came::Stop)),
        ];
        assert_eq!(
            memory, expected,
            "the harness in memory kept another journal than the calls: look at Memory in crates/hive-testkit/src/fake/install.rs"
        );
        assert_eq!(
            folder, memory,
            "the harness in a folder and the harness in memory kept two journals of the same calls: look at Memory in crates/hive-testkit/src/fake/install.rs and at the program"
        );
        assert_eq!(
            (&memory_running, &folder_running),
            (
                &vec![running_line("coordinator", Some("1.0.0"), &[])],
                &vec![running_line("coordinator", Some("1.0.0"), &[])]
            ),
            "the process of the session as it runs is not the same in memory and in a folder"
        );
        assert!(
            memory_after.is_empty() && folder_after.is_empty(),
            "a process was left after the stop: {memory_after:?} in memory and {folder_after:?} in a folder"
        );
    }

    /// A resume through the control starts the session again under its own id, with the flags of
    /// a resume, and the process that takes it up goes on at the step where the stop left it. The
    /// session is stopped as it waits for an interrupt; the resumed process takes the interrupt
    /// and the stop and plays the script to its end, so that its count is past the last step. A
    /// process that went on at the start would wait for the follow-up again, and end at the stop
    /// with a count before it.
    #[test]
    fn a_resume_goes_on_where_the_stop_left_the_session() {
        let script = waits_three_times();
        let memory = Arc::new(Memory::default());
        memory.install(Some(version_of("1.0.0")));
        memory.script(script.clone());
        let adapter = NativeAdapter::controlling(kit_harness(), memory.clone());
        let control = adapter
            .control()
            .unwrap_or_else(|| panic!("the adapter controls none"));
        let token = control
            .installed()
            .unwrap_or_else(|error| panic!("the harness gave no token: {error}"));
        let launch = launch_of_coordinator();
        let calls = || -> Result<[u64; 3], ControlError> {
            let launched = control.launch(launch.clone(), &token, Arc::new(Nowhere))?;
            control.steer(&launched.reach, Steer::FollowUp("Go on.".into()), &token)?;
            control.stop(&launched.reach, &token)?;
            let stopped_at = memory.said("coordinator");
            let resume = CarryOver::Resume {
                launch: launch.clone(),
                from: launched.harness_id.clone(),
                fork: false,
            };
            let resumed = control.carry(resume, &token, Arc::new(Nowhere))?;
            assert_eq!(
                (&resumed.harness_id, memory.running()),
                (
                    &launched.harness_id,
                    vec![running_line("coordinator", Some("1.0.0"), &[])]
                ),
                "the resume did not start the session again under its own id"
            );
            let resumed_at = memory.said("coordinator");
            control.steer(&resumed.reach, Steer::Interrupt, &token)?;
            control.stop(&resumed.reach, &token)?;
            Ok([stopped_at, resumed_at, memory.said("coordinator")])
        };
        let counts = calls().unwrap_or_else(|error| panic!("a call of control failed: {error}"));
        let interrupt = script
            .steps
            .iter()
            .position(|timed| timed.step == Step::Await(Awaited::Interrupt))
            .and_then(|at| u64::try_from(at).ok())
            .unwrap_or_else(|| panic!("the script waits for no interrupt"));
        let past_the_end = u64::try_from(script.steps.len()).unwrap_or(u64::MAX);
        assert_eq!(
            counts,
            [interrupt, interrupt, past_the_end],
            "the session was not stopped at the wait for the interrupt, or the resume did not go on there and play to the end: look at Memory::start in crates/hive-testkit/src/fake/install.rs"
        );
        let reached = |session: &str, what: &str| {
            Reached {
                session: session.to_owned(),
                version: Some("1.0.0".to_owned()),
                what: what.to_owned(),
            }
            .text()
        };
        let flags = |started: Started| {
            what_of(&native::flags(&Started {
                model: Some("model-a".into()),
                prompt: Some("Deliver the ticket.".into()),
                ..started
            }))
        };
        let launched = flags(Started {
            session: Some("coordinator".into()),
            ..Started::default()
        });
        let resumed = flags(Started {
            resume: Some("coordinator".into()),
            ..Started::default()
        });
        let stop = native::input_of(&Came::Stop);
        assert_eq!(
            memory.reached(),
            vec![
                reached("", "--version"),
                reached("", "--version"),
                reached("coordinator", &launched),
                reached(
                    "coordinator",
                    &native::input_of(&Came::FollowUp("Go on.".into()))
                ),
                reached("coordinator", &stop),
                reached("", "--version"),
                reached("coordinator", &resumed),
                reached("coordinator", &native::input_of(&Came::Interrupt)),
                reached("coordinator", &stop),
            ],
            "the resume did not reach the harness as a start with the flags of a resume: look at NativeControl::carry in crates/hive-testkit/src/fake/adapter.rs"
        );
        assert!(
            memory.running().is_empty(),
            "a process was left after the stop of the resumed session: {:?}",
            memory.running()
        );
    }

    /// The native harness holds a session to no cap and has no mode in which one starts alone, so a launch and
    /// a carry-over that ask for either are refused and start nothing: a session that a budget holds never
    /// starts as one that nothing holds, and one that judges never starts with what a session wrote loaded.
    #[test]
    fn no_session_that_has_a_cap_or_starts_alone_starts() {
        let memory = Arc::new(Memory::waiting());
        memory.install(Some(version_of("1.0.0")));
        memory.script(waits_three_times());
        let adapter = NativeAdapter::controlling(kit_harness(), memory.clone());
        let control = adapter
            .control()
            .unwrap_or_else(|| panic!("the adapter controls none"));
        let token = control
            .installed()
            .unwrap_or_else(|error| panic!("the harness gave no token: {error}"));
        let capped = |launch: &mut Launch| {
            launch.cap = Some(Money::from_micros(2_000_000).unwrap_or(Money::ZERO));
        };
        let with_no_tool = |launch: &mut Launch| launch.alone = Some(Alone::with_no_tool());
        let reading = |launch: &mut Launch| launch.alone = Some(Alone::reading("work".into()));
        let asks: [&dyn Fn(&mut Launch); 3] = [&capped, &with_no_tool, &reading];
        let from = ExternalId::from_reported("coordinator")
            .unwrap_or_else(|error| panic!("the id of a session: {error:?}"));
        for (at, ask) in asks.into_iter().enumerate() {
            let asking = || {
                let mut launch = launch_as("coordinator-that-asks", 4);
                ask(&mut launch);
                launch
            };
            let resumes = |fork| CarryOver::Resume {
                launch: asking(),
                from: from.clone(),
                fork,
            };
            let fresh = CarryOver::Fresh {
                launch: asking(),
                how: session::CarryHow::Handoff,
            };
            let mut started = vec![control.launch(asking(), &token, Arc::new(Nowhere))];
            for carry in [resumes(false), resumes(true), fresh] {
                started.push(control.carry(carry, &token, Arc::new(Nowhere)));
            }
            for start in started {
                assert!(
                    matches!(start, Err(ControlError::Cannot)),
                    "what the launch {at} asks for was passed over: look at as_it_can in crates/hive-testkit/src/fake/adapter.rs"
                );
            }
        }
        assert_eq!(memory.running(), Vec::<String>::new(), "nothing started");
    }

    /// A fork and a fresh session that the control carries a session over into each start as a
    /// session of their own, under the harness's id that Hive gave the new launch: the fork with
    /// the flags of a fork of the session that it carries over, and the fresh session with the
    /// flags of a launch and its brief. The session carried over runs on beside them, and a stop
    /// of each leaves no process. The suite makes no carry-over that goes through, so this test
    /// and the test of a resume are what hold one.
    #[test]
    fn a_fork_and_a_fresh_session_start_under_their_own_ids() {
        let memory = Arc::new(Memory::waiting());
        memory.install(Some(version_of("1.0.0")));
        memory.script(waits_three_times());
        let adapter = NativeAdapter::controlling(kit_harness(), memory.clone());
        let control = adapter
            .control()
            .unwrap_or_else(|| panic!("the adapter controls none"));
        let token = control
            .installed()
            .unwrap_or_else(|error| panic!("the harness gave no token: {error}"));
        let launched = control
            .launch(launch_of_coordinator(), &token, Arc::new(Nowhere))
            .unwrap_or_else(|error| panic!("the launch failed: {error}"));
        let carries = [
            CarryOver::Resume {
                launch: launch_as("coordinator-fork", 4),
                from: launched.harness_id.clone(),
                fork: true,
            },
            CarryOver::Fresh {
                launch: launch_as("coordinator-fresh", 5),
                how: session::CarryHow::Handoff,
            },
        ];
        let mut reaches = vec![launched.reach];
        let mut ids = Vec::new();
        for carry in carries {
            let carried = control
                .carry(carry, &token, Arc::new(Nowhere))
                .unwrap_or_else(|error| panic!("a carry-over failed: {error}"));
            ids.push(carried.harness_id.reported().into_owned());
            reaches.push(carried.reach);
        }
        assert_eq!(
            ids,
            ["coordinator-fork", "coordinator-fresh"],
            "a carry-over did not start its session under the id that Hive gave its launch: look at NativeControl::carry in crates/hive-testkit/src/fake/adapter.rs"
        );
        let running = |session: &str| running_line(session, Some("1.0.0"), &[]);
        assert_eq!(
            memory.running(),
            vec![
                running("coordinator"),
                running("coordinator-fork"),
                running("coordinator-fresh"),
            ],
            "the session carried over and the two carried into do not run side by side"
        );
        for reach in &reaches {
            control
                .stop(reach, &token)
                .unwrap_or_else(|error| panic!("a stop failed: {error}"));
        }
        let reached = |session: &str, what: &str| {
            Reached {
                session: session.to_owned(),
                version: Some("1.0.0".to_owned()),
                what: what.to_owned(),
            }
            .text()
        };
        let flags = |started: Started| {
            what_of(&native::flags(&Started {
                model: Some("model-a".into()),
                prompt: Some("Deliver the ticket.".into()),
                ..started
            }))
        };
        let started = |session: &str| {
            flags(Started {
                session: Some(session.into()),
                ..Started::default()
            })
        };
        let forked = flags(Started {
            session: Some("coordinator-fork".into()),
            resume: Some("coordinator".into()),
            fork: true,
            ..Started::default()
        });
        let stop = native::input_of(&Came::Stop);
        assert_eq!(
            memory.reached(),
            vec![
                reached("", "--version"),
                reached("", "--version"),
                reached("coordinator", &started("coordinator")),
                reached("", "--version"),
                reached("coordinator-fork", &forked),
                reached("", "--version"),
                reached("coordinator-fresh", &started("coordinator-fresh")),
                reached("coordinator", &stop),
                reached("coordinator-fork", &stop),
                reached("coordinator-fresh", &stop),
            ],
            "a fork or a fresh session did not reach the harness as a start with its own flags: look at NativeControl::carry in crates/hive-testkit/src/fake/adapter.rs"
        );
        assert!(
            memory.running().is_empty(),
            "a process was left after the stops: {:?}",
            memory.running()
        );
    }

    /// A harness that updates itself after it gave the token starts each later process of a
    /// session with the new version, which the process keeps, in memory and in a folder alike.
    /// A launch under the token asks the version first, finds the new one, and starts nothing.
    /// Where the update comes between that ask and the start, the start that follows the ask ends
    /// the process and refuses with `Untested` naming the version that the process started with,
    /// even where an earlier process of the session started with the token's: no session runs
    /// under a token of another version, and no process is left.
    #[test]
    fn a_process_that_starts_with_another_version_than_the_token_is_ended() {
        let scratch = live::Scratch::new();
        let folder = Folder::new(scratch.path().join("installed"), live::the_program())
            .unwrap_or_else(|error| panic!("the folder of the harness was not made: {error}"));
        let installs: [(&str, Arc<dyn Install>); 2] = [
            ("memory", Arc::new(Memory::default())),
            ("folder", Arc::new(folder)),
        ];
        let updated = version_of("1.9.0");
        let refused = |kind: &str, call: &str, given: Result<Launched, ControlError>| match given {
            Err(ControlError::Untested(untested)) if untested.version == updated => {}
            other => panic!(
                "the {call} in {kind}, under a token of 1.0.0 where the harness is {updated}, gave {other:?}: look at NativeControl::start in crates/hive-testkit/src/fake/adapter.rs"
            ),
        };
        let mut journals = Vec::new();
        for (kind, install) in installs {
            install.install(Some(version_of("1.0.0")));
            install.script(waiting_script("coordinator", None));
            let adapter = NativeAdapter::controlling(kit_harness(), Arc::clone(&install));
            let Some(control) = adapter.control.as_ref() else {
                panic!("the adapter of {kind} controls none")
            };
            let token = control
                .installed()
                .unwrap_or_else(|error| panic!("the harness in {kind} gave no token: {error}"));
            let started = Started {
                session: Some("coordinator".into()),
                ..Started::default()
            };
            let first = control.start(&started, &token).unwrap_or_else(|error| {
                panic!("a process in {kind} of the token's version did not start: {error}")
            });
            control.stop(&first.reach, &token).unwrap_or_else(|error| {
                panic!("the first process in {kind} did not stop: {error}")
            });
            install.install(Some(updated.clone()));
            refused(
                kind,
                "launch",
                control.launch(launch_of_coordinator(), &token, Arc::new(Nowhere)),
            );
            refused(kind, "start", control.start(&started, &token));
            assert!(
                install.running().is_empty(),
                "a process in {kind} that started with another version than the token was left: {:?}",
                install.running()
            );
            journals.push(install.reached());
        }
        let reached = |session: &str, version: &str, what: &str| {
            Reached {
                session: session.to_owned(),
                version: Some(version.to_owned()),
                what: what.to_owned(),
            }
            .text()
        };
        let stop = native::input_of(&Came::Stop);
        let expected = vec![
            reached("", "1.0.0", "--version"),
            reached("coordinator", "1.0.0", "--session-id coordinator"),
            reached("coordinator", "1.0.0", &stop),
            reached("", "1.9.0", "--version"),
            reached("coordinator", "1.9.0", "--session-id coordinator"),
            reached("coordinator", "1.9.0", &stop),
        ];
        assert_eq!(
            journals,
            vec![expected.clone(), expected],
            "the journals in memory and in a folder are not the calls: a first process and its stop, the ask of the launch alone, and the start and the stop of the process of the new version: look at NativeControl::launch in crates/hive-testkit/src/fake/adapter.rs and at Install::start in crates/hive-testkit/src/fake/install.rs"
        );
    }

    /// The recording of the suite asks, under each tested version, at every point that the
    /// declaration names, once for each step that passes it: before each tool call runs and as
    /// the permission is asked for, by the hook, with what the declaration lets the point take,
    /// the harness, the node, the session by hand and the turn of the step, and the tool and its
    /// input as the harness gave them. Under a version that is not tested, and under none, the
    /// same recording asks nothing. So the tests of the suite on asks hold the adapter to asks
    /// that it makes, and none of them passes for want of one.
    #[test]
    fn the_recording_of_the_suite_asks_at_every_point_the_declaration_names() {
        let adapter = make();
        let declaration = adapter.declaration();
        let clock = SimulatedClock::new(
            Timestamp::from_unix_millis(example::START_MS)
                .unwrap_or_else(|error| panic!("the start of the tests is a time: {error:?}")),
        );
        let entropy = SeededEntropy::new(7);
        let cx = Cx::new(node(), &clock, &entropy, &Nothing);
        let asks = |version: Option<HarnessVersion>| -> Vec<Ask> {
            let take = Take::new(version, "coordinator".into());
            recording(&take)
                .inputs
                .iter()
                .filter_map(|(source, bytes)| {
                    adapter
                        .observe(Input::new(source, bytes), &cx)
                        .unwrap_or_else(|error| {
                            panic!("the adapter refused its own recording: {error}")
                        })
                        .ask
                })
                .collect()
        };
        let tree = Tree::by_hand(
            &declaration.harness,
            declaration.session_ids,
            node(),
            &ExternalId::from_reported("coordinator").unwrap_or_else(|error| panic!("{error:?}")),
        );
        let expected = [
            (
                Point::ToolAboutToRun,
                "Bash",
                "ssh node-a.example.org cargo test",
            ),
            (Point::ToolAboutToRun, "Read", "/home/person-a/notes.md"),
            (Point::ToolAboutToRun, "Bash", "rm -r target"),
            (Point::PermissionRequested, "Bash", "git push"),
        ]
        .map(|(point, tool, input)| {
            let input = serde_json::to_string(input)
                .unwrap_or_else(|error| panic!("a text is JSON: {error}"));
            (point, tool.to_owned(), input)
        });
        for version in TESTED.map(version_of) {
            let asks = asks(Some(version.clone()));
            let points: BTreeSet<Point> = asks.iter().map(|ask| ask.point).collect();
            assert_eq!(
                points,
                declaration.points.keys().copied().collect(),
                "under {version} the recording of the suite did not ask at every point that the declaration names: look at NativeAdapter::ask in crates/hive-testkit/src/fake/adapter.rs"
            );
            let prompt = asks
                .first()
                .unwrap_or_else(|| panic!("under {version} nothing was asked"));
            assert_eq!(
                (prompt.point, &prompt.subject, prompt.turn),
                (
                    Point::PromptSubmitted,
                    &Subject::Prompt {
                        text: "Deliver the ticket.".to_owned(),
                        typed: Typed::Nobody,
                    },
                    None
                ),
                "under {version} the first ask is not of the brief that nobody typed, before its turn"
            );
            let asks = &asks[1..];
            let subjects: Vec<(Point, String, String)> = asks
                .iter()
                .map(|ask| match &ask.subject {
                    Subject::ToolCall { tool, input, .. } => (
                        ask.point,
                        tool.reported().into_owned(),
                        input.get().to_owned(),
                    ),
                    other => {
                        panic!("an ask under {version} is of {other:?}, which is no tool call")
                    }
                })
                .collect();
            assert_eq!(
                subjects, expected,
                "under {version} the recording of the suite asked about other tool calls than its script makes"
            );
            let turn = asks.first().and_then(|ask| ask.turn);
            for ask in asks.iter().chain([prompt]) {
                let named = (
                    ask.through,
                    Some(ask.can),
                    ask.harness.as_ref(),
                    ask.node,
                    (ask.run, ask.agent, ask.session),
                    ask.turn,
                );
                assert_eq!(
                    named,
                    (
                        Through::Hook,
                        declaration.points.get(&ask.point).copied(),
                        Some(&declaration.harness),
                        node(),
                        (Some(tree.run), Some(tree.agent), Some(tree.session)),
                        if ask.point == Point::PromptSubmitted {
                            None
                        } else {
                            turn
                        },
                    ),
                    "under {version} the ask at {:?} names another asker, Can, harness, node, tree or turn than the one of its step",
                    ask.point
                );
            }
            assert!(
                turn.is_some(),
                "under {version} the asks of the tool calls name no turn, though each is of a step of the first turn"
            );
        }
        for version in [Some(version_of("2.0.0")), Some(version_of("0.9")), None] {
            assert!(
                asks(version.clone()).is_empty(),
                "under {version:?}, which is not tested, the recording of the suite asked: look at NativeAdapter::ask in crates/hive-testkit/src/fake/adapter.rs"
            );
        }
    }

    /// A sink that keeps nothing.
    struct Nowhere;

    impl Sink for Nowhere {
        fn take(&self, _: Observed) {}
    }

    /// A placement of the model `model-a`, as one observed.
    fn placement() -> Placement {
        let node = node();
        let workspace = WorkspaceId::derived(node, "shop-backend");
        Placement::new(PlacementFields::Observed {
            harness: kit_harness(),
            node,
            workspace,
            model: Some(
                DialSetting::from_reported("model-a").unwrap_or_else(|error| panic!("{error}")),
            ),
            effort: None,
            account: None,
        })
        .unwrap_or_else(|error| panic!("an observed placement is a placement: {error:?}"))
    }

    /// The model time of each agent of every sample is what its requests take, summed, whether
    /// telemetry reports how long each took or not. A request is stamped where it ends, at its
    /// start and what it takes, as the end of a tool call is: the standing counts a request that
    /// no telemetry reports from the event of its session before it, and a request stamped at its
    /// start would be counted the span of the step before it.
    #[test]
    fn the_model_time_of_each_agent_is_what_its_requests_take() {
        use crate::golden::samples::Sample;
        use crate::runner::bench;
        use crate::scenario::expand::expand;
        use crate::scenario::read::read_file;

        for sample in Sample::ALL {
            let name = sample.name();
            let scenario = read_file(&format!("{name}.yaml")).unwrap_or_else(|why| panic!("{why}"));
            let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
            let log = bench::play(&plan)
                .unwrap_or_else(|why| panic!("the sample {name} plays on the bench: {why}"));
            let Some(end) = log
                .views
                .checkpoints
                .iter()
                .max_by_key(|checkpoint| checkpoint.after)
            else {
                panic!("the log of the sample {name} has no checkpoint");
            };
            let mut takes: BTreeMap<&str, u64> = BTreeMap::new();
            for (script, planned) in plan.scripts.iter().zip(&plan.sessions) {
                let requests: u64 = script
                    .steps
                    .iter()
                    .filter_map(|timed| match &timed.step {
                        Step::Request(usage) => Some(usage.takes_ms),
                        _ => None,
                    })
                    .sum();
                *takes.entry(planned.entry.as_str()).or_default() += requests;
            }
            let model = |agent: &str| {
                end.views
                    .agents
                    .iter()
                    .find(|view| view.agent.name.as_str() == agent)
                    .map(|view| view.time.model)
            };
            let wrong: Vec<String> = takes
                .iter()
                .filter_map(|(agent, takes)| {
                    let takes = Duration::from_millis(*takes).ok();
                    let model = model(agent);
                    (model != takes).then(|| {
                        format!("{agent}: model time {model:?}, its requests take {takes:?}")
                    })
                })
                .collect();
            assert!(
                wrong.is_empty(),
                "in the sample {name}, the model time of an agent is not what its requests take: {wrong:#?}. Look at NativeAdapter::request in crates/hive-testkit/src/fake/adapter.rs, which stamps a request where it ends"
            );
        }
    }
}
