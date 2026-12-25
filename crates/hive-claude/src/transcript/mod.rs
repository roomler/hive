//! The transcripts of Claude Code, read into Hive's events (block B13).
//!
//! The harness keeps a transcript of each session as lines of JSON, one file for the session and
//! one for each worker that it starts ([`file`](mod@file)). Its format is internal to the
//! harness, so the reading is versioned: each line is read by its shape ([`line`](mod@line)), and
//! a shape that the probe of the line's version does not know is skipped and counted, never
//! guessed at ([`probe`]).
//!
//! A transcript reaches the adapter in parts, each a run of whole lines, as the follower of the
//! daemon reads them from a file that the harness appends to, with the resume of the part before
//! ([`resume`]). The reading is one walk over the lines whose whole state is the position of the
//! resume, so a transcript read in parts gives the events of one pass, whatever the cuts.
//!
//! "Derived" below means an id derived from the session, the kind and the harness's id named, as
//! every source of a keyed kind writes it, and "the report on it" the id of the report of this
//! source on that event.
//!
//! | Line | What it gives | Id |
//! |---|---|---|
//! | the first line of the session's own file that names its `sessionId` and its `cwd` | `session.started`: the harness, the workspace derived from the folder, and the harness's id of the session, as the hook writes it, at the time of the first line of the session's own file that states one, which for a fork is its own first line and never a line that it copied; nothing where Hive holds a start of the session | derived from `sessionId` |
//! | the first `assistant` line of a request, of the session's own request | `model_request.completed`: the model, the tokens by class with each lifetime of a cache write, and the billing as the harness wrote it ([`request`]); `model_request.reported` on it with `asked` from `requestedModel`, `effort` and `thinking` from `thinkingDurationMs`, where the line names one of them. A usage of no token gives neither | derived from `requestId`; the report on it |
//! | a later `assistant` line of a request | nothing; [`OTHER_USAGE`] where its usage differs from that of the first | |
//! | a line whose `requestSessionId` names another session than its `sessionId`: a copy that a fork made of the history of the session it came from | nothing, and the result of a call of a copied `assistant` line nothing either | |
//! | `user` with the `tool_result` of a call of `Agent` whose `toolUseResult` names the worker that it started by `agentId`, of a call that an `assistant` line of the same file named | `agent.started` of that worker, as the hook `SubagentStart` writes it: a worker of the session's agent, hosted in its session, named by its type, the `agentType` of the result or else the `subagent_type` of the call, at the time of the line of the call; and `agent.finished` of the worker as `done`, at the time of the result, where its `status` is `completed`, as `SubagentStop` writes it. A worker that runs on in the background, `async_launched`, is started and not ended. A fork's copy of the call and of its result writes neither. A result that names a worker, of a call that the reading does not hold as a call of `Agent`, writes neither: [`NO_LAUNCH`] | each derived from `agentId`, as the hook derives it |
//! | the first `assistant` line of a request in the file of a worker, which names the worker by `agentId`, that names the type of the worker as `attributionAgent` | `agent.started` of that worker, as the hook `SubagentStart` writes it: a worker of the session's agent, hosted in its session, named by its type, at the time of the first line of the worker's file that states one. A line that names no type, or the empty one, as the harness names an agent of its own, starts none, and a later line that names another type starts none again | derived from `agentId`, as the hook derives it |
//! | `user` with a `tool_result` that holds a `permissionDecision` of `accept` | `permission.decided` as `allow`, of the tool that the `tool_use` of the call named, in the turn of the line's `promptId`. A denial gives nothing: the hooks and telemetry write it. The result of a call that a rule or a hook denied holds a decision of `reject`, and that of a call that the person denied holds none | derived from `tool_use_id` |
//! | `user` of a prompt of the session's own file that starts its turn, naming its `promptId` as `turnPromptId` and holding no `tool_result`, the first of its `promptId` | `turn.started`; and `turn.reported` with the person as its actor where its `origin.kind` is `human` and it is no `isMeta`, where the context names the person and Hive did not launch the session: into one that it launched Hive hands each prompt, and says in kinds of its own who asked. A command of the harness, as `/plan` or `/clear`, names no `turnPromptId` and starts no turn, as neither the hooks nor telemetry start one; a fork's copy of a prompt names the prompt of the session it came from and starts none | derived from `promptId`; the report on the start |
//! | `derived-from` of the session's own file that names an earlier session by `via` `fork` or `clear` | `session.reported` on the start of the session, by the first such session: for a fork, `derived_from` names it as `forked`; a clear starts the session afresh, so `derived_from` is empty, as the hooks report it. It is written where another source wrote the start as well, since the transcript alone names the session that a fork came from. `compact` names the session itself and gives nothing | the report on the start |
//! | `permission-mode`, and the `permissionMode` of a `user` line, of the session's own file, where it differs from the mode that stands | `permission.mode_set`, of which the transcript is the one writer, never before the session's start: a mode that a fork's copy of a line names is written at the fork's start; a mode that a later line takes back before any line states a time is not written | made |
//!
//! Every other shape that the probe knows is passed over. An event of a line has the time that the
//! line states, and the clock's where it states none; the mode of a `permission-mode` line and the
//! lineage of a `derived-from` line, which state none, take the time of the next line of the
//! session's own file that states one. A line of a worker's file names
//! the worker as its agent, as the hooks do; a worker's turn is that of its session, which the
//! session's own file starts, and the mode of permissions is the session's, which its own file
//! names.
//!
//! Two files start a worker: the file whose call started it, and the worker's own. Its own file
//! alone starts one that no call of the session names, as a worker that an earlier session started
//! and that this one takes up again with `SendMessage`, for which the harness writes a file of this
//! session and runs the hook `SubagentStart`. A worker's file is a read of its own and does not
//! know whether a call names the worker, so it writes the start always. The end of a worker comes
//! from the file of its call alone. Each start and end has the id that the hooks give it, so a
//! worker is one start and one end in the store, whatever wrote it and whichever comes first: the
//! rule of the held event keeps the hook's, and of the two of the import the earlier, which is the
//! call's, as the harness writes a call before the file of the worker that it starts. An import
//! that fills the gap of a missed hook gives the tree that the hook gives. A worker that two
//! sessions held is an agent of each, as its id is drawn from the session and the harness's id, so
//! what it used counts in the session that it used it in. A request sits in the session
//! and in no turn: an `assistant` line names no `promptId`. No text is read into the log: no prompt, no answer, no result of a tool
//! and no title; facts alone, the tokens, the times, the tools and the ids. The folder of the
//! session, `cwd`, reaches the ingest as what the input was seen in ([`Observed::seen`]), and never
//! as the text of an event.
//!
//! The requests that the transcript writes are those of the main thread, of a headless session and
//! of a worker: a request that the harness makes beside them, as for the title of a session, a
//! suggested prompt, a web search or a compaction, writes no `assistant` line, and telemetry
//! writes it under the id that follows from its request id. A resume of a session under its own
//! id writes no lineage.
//!
//! The transcript gives no ask and no token: it is read after the fact, and no fact of it steers.
//! A version of the harness that the adapter was not tested against is said once for each part
//! ([`Warning::Untested`]), and a part none of whose lines names a version says so
//! ([`Warning::NoVersion`]).
//!
//! The importer is never the only source of a number shown as certain: every request that it
//! writes is one that the launch stream writes as well for a session that Hive launched, and for a
//! session started by hand the status line and telemetry report the harness's own figures beside
//! it.

pub mod file;
pub mod line;
pub mod probe;
pub mod request;
pub mod resume;

use std::collections::BTreeMap;

use hive_adapter::{
    Cx, Declaration, HarnessVersion, Observed, Resume, Seen, Skipped, Tree, Warning,
};
use hive_core::actor::Actor;
use hive_core::clock::draw;
use hive_core::event::workspace::Folder;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent,
    model_request, permission, session, turn,
};
use hive_core::id::{AgentId, ExternalId, ReportedName, TurnId, WorkspaceId};
use hive_core::name::AgentName;
use hive_core::placement::DialSetting;
use hive_core::spine::{AgentOutcome, AgentRole, Hosting};
use hive_core::time::{Duration, Timestamp};

use self::line::{Assistant, Envelope, Line, Usage, User};
use self::probe::Known;
use self::resume::Position;

/// A line that is no JSON object, or that has no shape.
pub const NOT_A_LINE: Skipped = Skipped::Unreadable {
    what: "a line of a transcript",
};

/// A line of a shape that the probe of its version does not know.
pub const UNKNOWN_SHAPE: Skipped = Skipped::Unreadable {
    what: "a line of a transcript of a shape that the importer does not know",
};

/// A later line of a request already written that reports other usage than its first line.
pub const OTHER_USAGE: Skipped = Skipped::Unreadable {
    what: "usage of a request that differs between its lines",
};

/// A resume that this adapter did not give, or gave in a form that it no longer reads. The part is
/// read as a part read again ([`resume::Position::again`]): its keyed events, and no event with a
/// made id.
pub const NOT_MY_RESUME: Skipped = Skipped::Unreadable {
    what: "the resume of an import",
};

/// A decision on a permission in a word that the importer does not know.
pub const UNKNOWN_DECISION: Skipped = Skipped::Unreadable {
    what: "a decision on a permission of a transcript in a word that the importer does not know",
};

/// A decision on the result of a call whose `tool_use` the transcript did not name before it.
pub const NO_TOOL: Skipped = Skipped::Unreadable {
    what: "a decision on a call whose tool the transcript did not name",
};

/// A result that names the worker that its call started, by `agentId`, of a call that the
/// reading holds as no call of `Agent`: a call of `Agent` that the resume let go of
/// ([`resume::Position::bound`]), whose line came before the part read, or a call of another tool,
/// as `Task`, of which the import starts no worker. The worker is started by its own file alone,
/// and not ended by the import.
pub const NO_LAUNCH: Skipped = Skipped::Unreadable {
    what: "a worker named by the result of a call that the transcript did not name as a call of Agent",
};

/// The tool that a resume remembers for a call of a line that a fork copied: its result writes
/// nothing. No tool of the harness has this name.
const COPIED: &str = "-";

/// The tool of the harness that starts a worker.
const AGENT: &str = "Agent";

/// The `status` of the result of a call of `Agent` whose worker ran to its end.
const COMPLETED: &str = "completed";

/// How a session came from the earlier one that a `derived-from` line names, in the resume: a
/// fork of it.
const FORKED: &str = "forked";

/// How a session came from the earlier one that a `derived-from` line names, in the resume: a
/// clear, which starts the session afresh and so derives it from none.
const CLEARED: &str = "cleared";

/// A line of the mode of permissions that names no mode.
pub const NO_MODE: Skipped = Skipped::Unreadable {
    what: "a line of the mode of permissions that names no mode",
};

/// Reads one part of a transcript, whole lines that each end in `\n`, from where `resume` left
/// the part before, as the table of the module doc says. A part with no resume is the start of the
/// transcript. A line that does not end in `\n` is left for the next part, and the resume counts
/// the whole lines alone.
pub fn observe(
    declaration: &Declaration,
    bytes: &[u8],
    resume: Option<&Resume>,
    cx: &Cx<'_>,
) -> Observed {
    let lines: Vec<&[u8]> = bytes
        .split_inclusive(|byte| *byte == b'\n')
        .take_while(|line| line.ends_with(b"\n"))
        .collect();
    let mut reading = Reading {
        declaration,
        cx,
        observed: Observed::default(),
        seen: Vec::new(),
        versions: Vec::new(),
    };
    let mut position = match resume.map(Position::of) {
        None => Position::default(),
        Some(Some(position)) => position,
        Some(None) => {
            reading.observed.skipped.push(NOT_MY_RESUME);
            Position {
                quiet_until: u64::try_from(lines.len()).unwrap_or(u64::MAX),
                ..Position::default()
            }
        }
    };
    for line in lines {
        position.lines = position.lines.saturating_add(1);
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if !line.is_empty() {
            reading.line(&mut position, line);
        }
        position.bound();
    }
    reading.finish(&position)
}

/// The reading of one part: what it made so far, and what it saw.
struct Reading<'a> {
    declaration: &'a Declaration,
    cx: &'a Cx<'a>,
    observed: Observed,
    /// The sessions that the part named, each once, with the first folder that it named.
    seen: Vec<Seen>,
    /// The versions that the lines of the part were probed as, each once; `None` for a line probed
    /// as no version.
    versions: Vec<Option<HarnessVersion>>,
}

/// Where a line stands in the tree: its session, its agent, and the harness's id of the session.
struct Place {
    tree: Tree,
    agent: AgentId,
    session: ExternalId,
    worker: bool,
}

impl Reading<'_> {
    fn line(&mut self, position: &mut Position, bytes: &[u8]) {
        let quiet = position.lines <= position.quiet_until;
        let Ok(line) = line::read(bytes) else {
            self.observed.skipped.push(NOT_A_LINE);
            return;
        };
        let envelope = line.envelope();
        let named = envelope
            .version
            .as_deref()
            .and_then(|text| HarnessVersion::from_reported(text).ok());
        let version = named.or_else(|| {
            position
                .version
                .as_deref()
                .and_then(|text| HarnessVersion::from_reported(text).ok())
        });
        if let Some(text) = &envelope.version {
            position.set_version(text);
        }
        if probe::known(&line.shape(), version.as_ref()) == Known::Unknown {
            self.observed.skipped.push(UNKNOWN_SHAPE);
            return;
        }
        if !self.versions.contains(&version) {
            self.versions.push(version);
        }
        let place = self.place(envelope);
        let stated = envelope
            .timestamp
            .as_deref()
            .and_then(|text| text.parse::<Timestamp>().ok());
        let at = stated.unwrap_or_else(|| self.cx.clock.now());
        let copied = envelope
            .request_session
            .as_ref()
            .is_some_and(|request| envelope.session.as_ref() != Some(request));
        if let Ok(place) = &place {
            self.seen(place, envelope);
            if let (Some(time), false, false) = (stated, place.worker, copied) {
                position.set_begun(time);
            }
            if let (Some(time), Some(_), false) = (stated, &envelope.worker, copied) {
                position.set_worker_begun(time);
            }
            self.start(position, place, envelope, copied, at);
            if let (Some(_), false) = (stated, place.worker) {
                if let Some(mode) = position.waiting.clone() {
                    position.set_mode(&mode);
                    self.mode_set(position, place, &mode, at);
                }
                if let Some((origin, how)) = position.lineage.take() {
                    self.lineage(place, &origin, &how, at);
                }
            }
        }
        let place = match (&line, place) {
            (Line::Other { .. }, _) => return,
            (_, Ok(place)) => place,
            (_, Err(skipped)) => {
                self.observed.skipped.push(skipped);
                return;
            }
        };
        match &line {
            Line::Assistant(assistant) if copied => {
                // A fork's copy of a request of the session it came from: that session's own file
                // writes it. Its calls are remembered as copies, whose results write nothing.
                for call in &assistant.calls {
                    position.add_call(&call.id, COPIED);
                }
            }
            _ if copied => {}
            Line::Assistant(assistant) => self.assistant(position, &place, assistant, at),
            Line::User(user) => self.user(position, &place, user, stated, quiet),
            Line::PermissionMode { mode, .. } => match mode {
                Some(mode) => self.mode(position, &place, mode, stated, quiet),
                None => self.observed.skipped.push(NO_MODE),
            },
            Line::DerivedFrom { origins, .. } => {
                self.derived(position, &place, origins, stated);
            }
            Line::Other { .. } => {}
        }
    }

    /// Where the lines of a session stand in the tree, from the harness's ids that the line names.
    fn place(&self, envelope: &Envelope) -> Result<Place, Skipped> {
        let session = envelope
            .session
            .as_deref()
            .and_then(|id| ExternalId::from_reported(id).ok())
            .ok_or(Skipped::BadId {
                what: "the harness's id of the session",
            })?;
        let tree = self.cx.known.session(&session).unwrap_or_else(|| {
            Tree::by_hand(
                &self.declaration.harness,
                self.declaration.session_ids,
                self.cx.node,
                &session,
            )
        });
        let agent = match envelope.worker.as_deref() {
            None => tree.agent,
            Some(worker) => {
                let worker = ExternalId::from_reported(worker).map_err(|_| Skipped::BadId {
                    what: "the harness's id of a sub-agent",
                })?;
                AgentId::worker(tree.session, &worker)
            }
        };
        Ok(Place {
            tree,
            agent,
            session,
            worker: envelope.worker.is_some() || envelope.sidechain,
        })
    }

    /// Names the session of a line in what the part was seen in, once, with its first folder.
    fn seen(&mut self, place: &Place, envelope: &Envelope) {
        if self
            .seen
            .iter()
            .any(|seen| seen.session == place.tree.session)
        {
            return;
        }
        let Some(folder) = envelope
            .cwd
            .as_deref()
            .and_then(|cwd| Folder::new(cwd).ok())
        else {
            return;
        };
        let workspace = folder.workspace(self.cx.node);
        self.seen.push(Seen::new(
            place.tree.session,
            place.session.clone(),
            Some((folder, workspace)),
        ));
    }

    /// The start of the session, at the first line of its own file that names its folder, written
    /// at the time of the first line of its own file that stated one, or at this line's where none
    /// did. A line that a fork copied from the session it came from names the folder at that
    /// session's time: it starts nothing before a line of the fork's own stated a time.
    fn start(
        &mut self,
        position: &mut Position,
        place: &Place,
        envelope: &Envelope,
        copied: bool,
        at: Timestamp,
    ) {
        let folder = envelope.cwd.as_deref().filter(|cwd| !cwd.is_empty());
        let (false, false, Some(folder)) = (position.started, place.worker, folder) else {
            return;
        };
        if copied && position.begun.is_none() {
            return;
        }
        position.started = true;
        if self.cx.known.started(place.tree.session) {
            return;
        }
        let started = session::Started {
            harness: self.declaration.harness.clone(),
            workspace: WorkspaceId::derived(self.cx.node, folder),
            harness_id: Some(place.session.clone()),
        };
        let id = keyed::<session::Started>(place, &place.session);
        let at = position.begun.unwrap_or(at);
        self.write(fields(self.cx, place, id, at, started.into()));
    }

    fn assistant(
        &mut self,
        position: &mut Position,
        place: &Place,
        assistant: &Assistant,
        at: Timestamp,
    ) {
        for call in &assistant.calls {
            // A call of `Agent` is remembered once, as a launch, whose tool is `Agent`.
            if call.tool == AGENT {
                position.add_launch(&call.id, at, call.kind.as_deref());
            } else {
                position.add_call(&call.id, &call.tool);
            }
        }
        let Some(request) = assistant.request.as_deref() else {
            return;
        };
        self.worker_met(position, place, assistant, at);
        let digest = digest(assistant.usage.as_ref());
        if let Some(first) = position.request(request) {
            if first != digest {
                self.observed.skipped.push(OTHER_USAGE);
            }
            return;
        }
        position.add_request(request, &digest);
        let Ok(request) = ExternalId::from_reported(request) else {
            self.observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a request",
            });
            return;
        };
        let Some(usage) = &assistant.usage else {
            self.observed.skipped.push(request::NO_USAGE);
            return;
        };
        if request::is_empty(usage) {
            return;
        }
        let completed = assistant
            .model
            .as_deref()
            .ok_or(request::NO_USAGE)
            .and_then(|model| request::completed(&request, model, usage));
        let completed = match completed {
            Ok(completed) => completed,
            Err(skipped) => {
                self.observed.skipped.push(skipped);
                return;
            }
        };
        let about = keyed::<model_request::Completed>(place, &request);
        self.write(fields(self.cx, place, about, at, completed.into()));
        let setting =
            |text: Option<&str>| text.and_then(|text| DialSetting::from_reported(text).ok());
        let asked = setting(assistant.asked.as_deref());
        let effort = setting(assistant.effort.as_deref());
        let thinking = assistant
            .thinking_ms
            .and_then(|ms| Duration::from_millis(ms).ok());
        if asked.is_none() && effort.is_none() && thinking.is_none() {
            return;
        }
        let on = model_request::ReportOn::Completed {
            asked,
            effort,
            first_token: None,
            duration: None,
            thinking,
            harness_cost: None,
        };
        let id = reported::<model_request::Reported>(about);
        let report = model_request::Reported { about, on };
        self.write(fields(self.cx, place, id, at, report.into()));
    }

    fn user(
        &mut self,
        position: &mut Position,
        place: &Place,
        user: &User,
        stated: Option<Timestamp>,
        quiet: bool,
    ) {
        let at = stated.unwrap_or_else(|| self.cx.clock.now());
        if let Some(mode) = &user.mode {
            self.mode(position, place, mode, stated, quiet);
        }
        if !user.results.is_empty() {
            for result in &user.results {
                let Some(call) = result.call.as_deref() else {
                    self.observed.skipped.push(Skipped::BadId {
                        what: "the harness's id of a call",
                    });
                    continue;
                };
                let launch = position.end_launch(call);
                let tool = match position.end_call(call) {
                    // A fork's copy of a call: the session it came from writes its result.
                    Some(tool) if tool == COPIED => continue,
                    Some(tool) => Some(tool),
                    None => launch.as_ref().map(|_| AGENT.to_owned()),
                };
                self.decided(place, user, call, result, tool, at);
                self.launched(place, result, launch, at);
            }
            return;
        }
        let Some(prompt) = user.envelope.prompt.as_deref() else {
            return;
        };
        if place.worker {
            // A worker's turn is that of its session, which the session's own file starts.
            return;
        }
        if user.turn_prompt.as_deref() != Some(prompt) {
            // No line that starts a turn: a companion of the prompt, a command of the harness, or
            // a fork's copy of a prompt of the session it came from.
            return;
        }
        let Ok(prompt_id) = ExternalId::from_reported(prompt) else {
            self.observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a prompt",
            });
            return;
        };
        let turn = TurnId::derived(place.tree.session, &prompt_id);
        let started_id = keyed::<turn::Started>(place, &prompt_id);
        if position.prompt.as_deref() != Some(prompt) {
            position.set_prompt(prompt);
            let started = turn::Started {
                harness_id: Some(prompt_id.clone()),
            };
            self.write(EventFields {
                turn: Some(turn),
                ..fields(self.cx, place, started_id, at, started.into())
            });
        }
        if position.prompted || user.meta || user.origin.as_deref() != Some("human") {
            return;
        }
        position.prompted = true;
        // Hive hands a session that it launched its prompts, and says itself who asked for each.
        let launched = self.cx.known.session(&place.session).is_some();
        let Some(person) = self.cx.person.filter(|_| !launched) else {
            return;
        };
        let report = turn::Reported {
            about: started_id,
            on: turn::ReportOn::Started {},
        };
        let id = reported::<turn::Reported>(started_id);
        self.write(EventFields {
            turn: Some(turn),
            actor: Some(Actor::Person { person }),
            ..fields(self.cx, place, id, at, report.into())
        });
    }

    /// A `derived-from` line of the session's own file: the first earlier session that it names by
    /// a fork or a clear, whose report is written at once where the line states a time, and else
    /// waits for the next line that states one. The line of a clear names the session before it,
    /// which the clear left: no derivation, so its report says that the session started afresh.
    fn derived(
        &mut self,
        position: &mut Position,
        place: &Place,
        origins: &[line::Origin],
        stated: Option<Timestamp>,
    ) {
        if place.worker {
            return;
        }
        let origin = origins.iter().find_map(|origin| {
            let how = match origin.via.as_str() {
                "fork" => FORKED,
                "clear" => CLEARED,
                _ => return None,
            };
            (origin.session.as_str() != place.session.as_str()).then_some((origin, how))
        });
        let Some((origin, how)) = origin else {
            return;
        };
        match stated {
            Some(at) => self.lineage(place, &origin.session, how, at),
            None => position.set_lineage(&origin.session, how),
        }
    }

    /// `session.reported` on the start of the session, with the earlier session that it came from:
    /// the session that a fork came from, and none after a clear, where the harness started the
    /// session afresh, as the hooks report it. A word of how that the reading does not write, as
    /// in a resume of another reading, writes nothing. It is written whoever wrote the start: the
    /// report has an id of this source's own, and the transcript alone names a fork's origin.
    fn lineage(&mut self, place: &Place, origin: &str, how: &str, at: Timestamp) {
        let derived_from = match how {
            CLEARED => Vec::new(),
            FORKED => {
                let Ok(origin) = ExternalId::from_reported(origin) else {
                    self.observed.skipped.push(Skipped::BadId {
                        what: "the harness's id of an earlier session",
                    });
                    return;
                };
                vec![session::Derivation {
                    how: session::DerivedHow::Forked,
                    session: origin,
                }]
            }
            _ => return,
        };
        let about = keyed::<session::Started>(place, &place.session);
        let report = session::Reported {
            about,
            on: session::ReportOn::Started {
                model: None,
                effort: None,
                account: None,
                derived_from: Some(derived_from),
            },
        };
        let id = reported::<session::Reported>(about);
        self.write(fields(self.cx, place, id, at, report.into()));
    }

    /// The decision on the result of the call `call`, of the tool `tool` that the reading holds for
    /// the call, where it holds one.
    fn decided(
        &mut self,
        place: &Place,
        user: &User,
        call: &str,
        result: &line::CallResult,
        tool: Option<String>,
        at: Timestamp,
    ) {
        let Some(decision) = result.decision.as_deref() else {
            return;
        };
        let verdict = match decision {
            "accept" => permission::PermissionVerdict::Allow,
            // A denial is the hooks' and telemetry's to write.
            "reject" => return,
            _ => {
                self.observed.skipped.push(UNKNOWN_DECISION);
                return;
            }
        };
        let (Ok(call), Some(prompt)) = (
            ExternalId::from_reported(call),
            user.envelope
                .prompt
                .as_deref()
                .and_then(|prompt| ExternalId::from_reported(prompt).ok()),
        ) else {
            self.observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a call or of its prompt",
            });
            return;
        };
        let Some(tool) = tool.and_then(|tool| ExternalId::from_reported(&tool).ok()) else {
            self.observed.skipped.push(NO_TOOL);
            return;
        };
        let decided = permission::Decided {
            harness_id: Some(call.clone()),
            tool,
            verdict,
        };
        let id = keyed::<permission::Decided>(place, &call);
        self.write(EventFields {
            turn: Some(TurnId::derived(place.tree.session, &prompt)),
            ..fields(self.cx, place, id, at, decided.into())
        });
    }

    /// The start of the worker that the result of a call of `Agent` names, at the time of the
    /// call, and its end at `at` where the result says that it completed: each as the hooks write
    /// it, under the id that the hooks derive. A result that names a worker, of a call that the
    /// reading holds as no call of `Agent`, writes nothing and is skipped as [`NO_LAUNCH`]; the
    /// result of a fork's copy of a call never comes here. The worker's own file starts it as well
    /// ([`Reading::worker_met`]).
    fn launched(
        &mut self,
        place: &Place,
        result: &line::CallResult,
        launch: Option<resume::Launch>,
        at: Timestamp,
    ) {
        let Some(launched) = &result.launched else {
            return;
        };
        let Some(launch) = launch else {
            self.observed.skipped.push(NO_LAUNCH);
            return;
        };
        let Ok(harness_id) = ExternalId::from_reported(&launched.worker) else {
            self.observed.skipped.push(Skipped::BadId {
                what: "the harness's id of a sub-agent",
            });
            return;
        };
        let kind = launched.kind.as_deref().or(launch.kind.as_deref());
        self.worker_started(place, &harness_id, kind, launch.at);
        if launched.status.as_deref() != Some(COMPLETED) {
            return;
        }
        let session = place.tree.session;
        let id = keyed::<agent::Finished>(place, &harness_id);
        let agent = AgentId::worker(session, &harness_id);
        let worker = agent::Worker {
            session,
            harness_id,
        };
        let finished = agent::Finished::of(AgentOutcome::Done, Some(worker));
        self.write(EventFields {
            agent: Some(agent),
            session: None,
            ..fields(self.cx, place, id, at, finished.into())
        });
    }

    /// The start of the worker of a worker's own file, at the first line of a request in it whose
    /// `attributionAgent` names the type of the worker: at the time of the first line of the file
    /// that stated one, or at this line's where none did. It is written before the request, so the
    /// worker of the request has started, whether a call of the session names it or not. A worker
    /// whose lines name no type is started by its call alone, which may know the type, and never
    /// under the name of none. The reading goes forward and takes nothing back, so where a later
    /// line names another type the start keeps the first, as a hook's keeps the type it was given.
    fn worker_met(
        &mut self,
        position: &mut Position,
        place: &Place,
        assistant: &Assistant,
        at: Timestamp,
    ) {
        // The harness names an agent of its own, and a skill that runs forked, by the empty type,
        // and neither starts as a worker (the stop of a sub-agent in `hooks`).
        let kind = assistant.kind.as_deref().filter(|kind| !kind.is_empty());
        let (Some(worker), Some(kind), false) = (
            assistant.envelope.worker.as_deref(),
            kind,
            position.worker_started,
        ) else {
            return;
        };
        // The place of the line read the same id already, so it reads here.
        let Ok(harness_id) = ExternalId::from_reported(worker) else {
            return;
        };
        position.worker_started = true;
        let at = position.worker_begun.unwrap_or(at);
        self.worker_started(place, &harness_id, Some(kind), at);
    }

    /// The start of the worker `harness_id` of the session of the place, of the type `kind`, as the
    /// hook `SubagentStart` writes it and under the id that the hook derives.
    fn worker_started(
        &mut self,
        place: &Place,
        harness_id: &ExternalId,
        kind: Option<&str>,
        at: Timestamp,
    ) {
        let session = place.tree.session;
        let Some(name) = kind
            .map(str::to_ascii_lowercase)
            .and_then(|text| text.parse::<AgentName>().ok())
            .or_else(|| "worker".parse().ok())
        else {
            return;
        };
        let started = agent::Started {
            parent: Some(place.tree.agent),
            step: None,
            template: None,
            name,
            role: kind
                .and_then(ReportedName::from_reported)
                .map(|name| AgentRole::Reported { name }),
            hosting: Hosting::InSession,
            brief: None,
            worker: Some(agent::Worker {
                session,
                harness_id: harness_id.clone(),
            }),
        };
        let id = keyed::<agent::Started>(place, harness_id);
        self.write(EventFields {
            agent: Some(AgentId::worker(session, harness_id)),
            session: None,
            ..fields(self.cx, place, id, at, started.into())
        });
    }

    /// A mode of permissions that a line of the session's own file names: its event where it
    /// differs from the mode that stands, at the line's time, or at the time of the next line that
    /// states one. A mode that a line names and a later one takes back before any line states a
    /// time stood no time, and is not written. The mode is the session's, so a worker's line names
    /// none.
    fn mode(
        &mut self,
        position: &mut Position,
        place: &Place,
        mode: &str,
        stated: Option<Timestamp>,
        quiet: bool,
    ) {
        if place.worker || position.standing() == Some(mode) {
            return;
        }
        match (quiet, stated) {
            (true, _) => position.set_mode(mode),
            (false, Some(at)) => {
                position.set_mode(mode);
                self.mode_set(position, place, mode, at);
            }
            (false, None) => position.set_waiting(mode),
        }
    }

    /// The event of a mode, at `at` and never before the session's start: a fork's copy of a line
    /// of the session it came from names a mode at that session's time.
    fn mode_set(&mut self, position: &Position, place: &Place, mode: &str, at: Timestamp) {
        let at = position.begun.map_or(at, |begun| at.max(begun));
        let Ok(mode) = ExternalId::from_reported(mode) else {
            self.observed.skipped.push(Skipped::BadId {
                what: "the mode of permissions",
            });
            return;
        };
        let Ok(made) = draw(self.cx.clock, self.cx.entropy) else {
            self.observed.skipped.push(Skipped::NoId {
                what: "the mode of permissions of a session",
            });
            return;
        };
        let set = permission::ModeSet { mode };
        self.write(fields(
            self.cx,
            place,
            made.id(EventId::new),
            at,
            set.into(),
        ));
    }

    fn write(&mut self, fields: EventFields) {
        match Event::new(fields) {
            Ok(event) => self.observed.events.push(event),
            Err(_) => self.observed.skipped.push(Skipped::Unreadable {
                what: "a line of a transcript whose event breaks a rule of its kind",
            }),
        }
    }

    fn finish(mut self, position: &Position) -> Observed {
        let mut warnings = Vec::new();
        for version in self.versions.iter().flatten() {
            if self.declaration.tested(version).is_err() {
                warnings.push(Warning::Untested(version.clone()));
            }
        }
        if !self.versions.is_empty() && self.versions.iter().all(Option::is_none) {
            warnings.push(Warning::NoVersion);
        }
        self.observed.warnings = warnings;
        self.observed.resume = position.resume();
        self.observed.with_seen(self.seen)
    }
}

/// The fields of an event of a line, in the session of its place and with the agent of the line.
fn fields(cx: &Cx<'_>, place: &Place, id: EventId, at: Timestamp, data: Data) -> EventFields {
    EventFields {
        id,
        at,
        node: cx.node,
        source: Source::TranscriptImport,
        run: Some(place.tree.run),
        agent: Some(place.agent),
        session: Some(place.tree.session),
        turn: None,
        actor: None,
        data,
    }
}

/// The id of an event of a kind keyed by its occurrence, from the harness's own id of it, under
/// the session of the place.
fn keyed<K: Kind>(place: &Place, harness_id: &ExternalId) -> EventId {
    EventId::derived(&EventKey {
        session: place.tree.session,
        kind: KindName::of::<K>(),
        harness_id: harness_id.clone(),
    })
}

/// The id of this source's report of a kind on an event.
fn reported<K: Kind>(about: EventId) -> EventId {
    EventId::reported(&ReportKey {
        about,
        kind: KindName::of::<K>(),
        source: Source::TranscriptImport,
    })
}

/// A short digest of a usage, which tells two usages of one request apart in a resume. It is
/// FNV-1a of 32 bits over the usage as read, and holds no text of a line.
fn digest(usage: Option<&Usage>) -> String {
    let text = usage.map_or_else(|| String::from("none"), |usage| format!("{usage:?}"));
    let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    format!("{hash:08x}")
}

/// What a reading of a whole transcript found, line by line, with no event made: what the check of
/// a corpus prints (`hive import check`), and what the canary of block B24 compares night by night.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Census {
    /// The lines read, every line that is not empty.
    pub lines: u64,
    /// The lines of a shape that the importer reads.
    pub read: u64,
    /// The lines of a shape that the probe knows and passes over.
    pub passed: u64,
    /// The lines that are no line ([`NOT_A_LINE`]).
    pub unreadable: u64,
    /// The lines of a shape that the probe knows, by shape and by the version that the line was
    /// probed as, each with what the importer does with the shape.
    pub known: BTreeMap<(line::Shape, Option<HarnessVersion>), (Known, u64)>,
    /// The lines of a shape that the probe does not know, by shape and by the version that the line
    /// was probed as: the version that it names, or the last that a line before it named.
    pub unknown: BTreeMap<(line::Shape, Option<HarnessVersion>), u64>,
}

impl Census {
    /// The share of the lines that were skipped, unreadable and unknown together, in millionths.
    pub fn skipped_millionths(&self) -> u64 {
        let skipped = self.unreadable + self.unknown.values().sum::<u64>();
        (skipped * 1_000_000).checked_div(self.lines).unwrap_or(0)
    }

    /// The census of two transcripts together.
    pub fn add(&mut self, other: &Self) {
        self.lines += other.lines;
        self.read += other.read;
        self.passed += other.passed;
        self.unreadable += other.unreadable;
        for (key, (known, count)) in &other.known {
            self.known.entry(key.clone()).or_insert((*known, 0)).1 += count;
        }
        for (key, count) in &other.unknown {
            *self.unknown.entry(key.clone()).or_default() += count;
        }
    }
}

/// Counts the lines of a transcript by what the importer makes of each, reading no event. Every
/// line counts, the last one too where it ends with no `\n`, and a line that is empty does not.
pub fn census(bytes: &[u8]) -> Census {
    let mut counting = Counting::default();
    for line in bytes.split(|byte| *byte == b'\n') {
        counting.line(line);
    }
    counting.census
}

/// The census of one transcript taken line by line, as `hive import check` reads a file in parts
/// and never whole: what [`census`] gives of the same lines.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Counting {
    /// The census of the lines counted so far.
    pub census: Census,
    /// The version that the last line that named one named.
    last: Option<HarnessVersion>,
}

impl Counting {
    /// Counts one line, without its `\n`. A line that is empty does not count.
    pub fn line(&mut self, line: &[u8]) {
        let census = &mut self.census;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            return;
        }
        census.lines += 1;
        let Ok(line) = line::read(line) else {
            census.unreadable += 1;
            return;
        };
        let named = line
            .envelope()
            .version
            .as_deref()
            .and_then(|text| HarnessVersion::from_reported(text).ok());
        if named.is_some() {
            self.last.clone_from(&named);
        }
        let shape = line.shape();
        let known = probe::known(&shape, self.last.as_ref());
        match known {
            Known::Read => census.read += 1,
            Known::Passed => census.passed += 1,
            Known::Unknown => {
                *census
                    .unknown
                    .entry((shape, self.last.clone()))
                    .or_default() += 1;
                return;
            }
        }
        census
            .known
            .entry((shape, self.last.clone()))
            .or_insert((known, 0))
            .1 += 1;
    }

    /// Counts a line too long to be read as a line that is no line ([`NOT_A_LINE`]): the
    /// follower passes it over and counts it so.
    pub fn too_long(&mut self) {
        self.census.lines += 1;
        self.census.unreadable += 1;
    }
}

#[cfg(test)]
mod tests;
