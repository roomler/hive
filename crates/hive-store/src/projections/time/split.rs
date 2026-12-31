//! The durations of the cards: an agent's time split into model, tools and waiting, a run's
//! duration and its agent time, kept apart, and a session's duration.
//!
//! An agent's total runs from its start to its end, as the tree counts them: the start of its
//! first session, or for an agent hosted in the session of another, its own start. An agent with
//! no end counts to the end of its run at the latest, where the run's duration stops, and to the
//! reading while its run goes on, so the time of a run that ended stops moving. An agent without a
//! start has no time yet: its total and its parts are nothing. Its model time and tool time are
//! those of the requests and the calls that count under it, in every session, with each call that
//! has not ended counted up to the end of its session, or where its session has none, to the end
//! of the run or the reading, whichever is earlier. Its waiting is what is left of the total, and
//! nothing where the parts pass it, as they do at a checkpoint after an end written early (the note
//! of B06). A run's duration runs from its start to its end or the reading; its agent time is the
//! sum of its agents' totals, which may be longer than its duration and is never added to it.
//!
//! The tool time of an agent is not known where the agent called tools and no call that counts under
//! it took a time ([`Split::tools_unknown`]). Then its tool time reads as nothing. The time of its tools
//! is in its model time or in what is left of the total, and nothing tells how much of it is in either,
//! so what is left is neither tools nor waiting. Where some of its calls have a time and others do not,
//! as in a session that was imported and then gone on with, the tool time is that of the calls that
//! have one, and counts as known.

use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::spine::Run;
use hive_core::time::{Duration, Timestamp};

use super::{Time, between, duration, visited};
use crate::projections::cost::spine::Spine;

/// An agent's time (`AgentTime` of the API).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Split {
    /// From its start to its end, or to the end of its run or the reading where it has none.
    pub total: Duration,
    /// The time its requests took.
    pub model: Duration,
    /// The time its tool calls took, nothing where that is not known.
    pub tools: Duration,
    /// Whether the tool time is not known. That is so where none of its calls that ran has a time that
    /// counts, and either its record of a session begins with work that the import of a transcript
    /// read, which writes no call ([`super::Eye`]), or an end of a call stands without its call, or a
    /// report of a call without its end. The tool time of an agent that a source watched and that called
    /// no tool, or whose calls were all refused, is known to be nothing, and so is that of an agent that
    /// has no start yet.
    pub tools_unknown: bool,
    /// The rest: the total less the model time and the tool time, nothing where they pass it. Where
    /// the tool time is not known, some of it may be in the rest and some in the model time.
    pub waiting: Duration,
}

/// A run's time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RunTime {
    /// From its start to its end or the reading.
    pub duration: Duration,
    /// The sum of its agents' totals.
    pub agent_time: Duration,
}

/// The waiting of a total, nothing where the parts pass it. This is a pure core of the nightly
/// mutation lane (B23).
pub fn waiting(total: Duration, model: Duration, tools: Duration) -> Duration {
    let parts = u128::from(model.as_millis()) + u128::from(tools.as_millis());
    duration(u128::from(total.as_millis()).saturating_sub(parts))
}

impl Time {
    /// The time of an agent at `at`, where its run started. It reads the sessions in which an
    /// event may count under the agent (`Time::counting`) and no other, and where its run stops
    /// (`Spine::quiet_since`): for a run that Hive opened around a session started by hand, that
    /// walks the agents and the sessions of that run, and for a run that Hive launched nothing. So
    /// the time of each agent of a list costs what its own sessions and its own run hold, and no
    /// other run.
    pub fn agent(&self, spine: &Spine<'_>, agent: AgentId, at: Timestamp) -> Option<Split> {
        let (_, run) = spine.agent(agent)?;
        let ran = until(spine, run, at).min(at);
        let Some(total) = total(spine, agent, ran) else {
            return Some(Split {
                total: Duration::ZERO,
                model: Duration::ZERO,
                tools: Duration::ZERO,
                tools_unknown: false,
                waiting: Duration::ZERO,
            });
        };
        let (mut model, mut tools) = (0_u128, 0_u128);
        let (mut timed, mut unpaired) = (false, false);
        let counting = self.counting(spine, agent);
        for (session, track) in &counting {
            visited();
            let Some(counted) = spine.session(**session) else {
                continue;
            };
            for (envelope, spent) in &track.spent {
                if spine.counts_under(*envelope, **session) == Some(agent) {
                    model += spent.model;
                    tools += spent.tools;
                    timed |= spent.timed > 0;
                    unpaired |= spent.unpaired > 0;
                }
            }
            let until = counted
                .session
                .end
                .as_ref()
                .map_or(ran, |end| end.at.min(at));
            for (point, call) in track.open_calls() {
                if spine.counts_under(call.agent, **session) == Some(agent) {
                    tools += u128::from(between(point.0, until).as_millis());
                    timed = true;
                }
            }
        }
        let unseen = || {
            (counting.iter()).any(|(session, track)| {
                let counts = |envelope| spine.counts_under(envelope, **session) == Some(agent);
                track.unseen(counts) || track.reports_alone(counts)
            })
        };
        let tools_unknown = !timed && (unpaired || unseen());
        let (model, tools) = (duration(model), duration(tools));
        Some(Split {
            total,
            model,
            tools,
            tools_unknown,
            waiting: waiting(total, model, tools),
        })
    }

    /// The time of a run at `at`, where it started. Its duration reads to its outcome, or to `at`:
    /// the outcome of a run that Hive opened around a session started by hand is the last end of
    /// its sessions (`Spine::quiet_since`), so its duration stops there once each of its sessions
    /// has ended, whether the close an hour later has been written or not. Its agent time is the
    /// sum of the totals of its agents, each to its own end, and one with no end to where the
    /// duration stops, so the agent time of a run that ended stops moving too.
    ///
    /// The run is looked up by its id (`Spine::run`), so the time of each run of a list costs
    /// what that run holds, whatever the number of runs.
    pub fn run(&self, spine: &Spine<'_>, run: RunId, at: Timestamp) -> Option<RunTime> {
        let run = spine.run(run)?;
        let stops = until(spine, run, at);
        let ran = stops.min(at);
        let agent_time = spine
            .agents_of(run.id)
            .iter()
            .filter_map(|agent| total(spine, agent.id, ran))
            .map(|total| u128::from(total.as_millis()))
            .sum();
        Some(RunTime {
            duration: between(run.started_at, stops),
            agent_time: duration(agent_time),
        })
    }

    /// The duration of a session at `at`: from its start to its end or the reading.
    pub fn session(
        &self,
        spine: &Spine<'_>,
        session: SessionId,
        at: Timestamp,
    ) -> Option<Duration> {
        let counted = spine.session(session)?;
        let until = counted.session.end.as_ref().map_or(at, |end| end.at);
        Some(between(counted.session.started_at, until))
    }
}

/// Where the time of a run stops at `at`: where it went quiet (`Spine::quiet_since`), else its
/// end, else the reading.
pub(super) fn until(spine: &Spine<'_>, run: &Run, at: Timestamp) -> Timestamp {
    spine
        .quiet_since(run.id)
        .unwrap_or_else(|| run.end.as_ref().map_or(at, |end| end.at))
}

/// The total of an agent: from its start to its end, or where it has none to `ran`, the end of
/// its run or the reading, whichever is earlier. `None` while it has no start.
fn total(spine: &Spine<'_>, agent: AgentId, ran: Timestamp) -> Option<Duration> {
    let started = spine.started_at(agent)?;
    let until = spine.end(agent).map_or(ran, |end| end.at);
    Some(between(started, until))
}

#[cfg(test)]
mod tests {
    use hive_core::event::Source;
    use hive_core::event::tool::{ToolClass, ToolOutcome};
    use hive_core::id::RANDOM_BYTES;
    use hive_core::spine::{Hosting, RunOutcome};

    use super::*;
    use crate::projections::cost::spine::runs_read;
    use crate::projections::time::tests::{
        Log, Place, agent_id, rebuilt, run_id, seconds, session_id, time,
    };
    use crate::projections::time::tracks_visited;

    #[test]
    fn waiting_is_nothing_where_the_parts_pass_the_total() {
        assert_eq!(
            waiting(seconds(10), seconds(3), seconds(4)),
            seconds(3),
            "waiting is the total less the model time and the tool time"
        );
        assert_eq!(
            waiting(seconds(10), seconds(6), seconds(5)),
            Duration::ZERO,
            "waiting is nothing where the parts pass the total: time::split::waiting in crates/hive-store/src/projections/time/split.rs"
        );
        // On a card: a request and a call that their sources timed longer than the agent took.
        let mut log = Log::new();
        let (run, agent) = (run_id(1), agent_id(1));
        let place = Place {
            run,
            agent,
            session: session_id(1),
        };
        log.run(0, run);
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        log.session(0, place);
        let request = log.request(4, place);
        log.request_took((5, Source::Telemetry), place, request, 8);
        log.called(5, place, (None, "Bash"), Some(ToolClass::Execute));
        let end = log.call_ended(9, place, (None, "Bash"), ToolOutcome::Ok);
        log.call_took(9, place, end, 6);
        log.finished(10, (run, agent));
        let (projection, tree) = rebuilt(&log.texts);
        assert_eq!(
            projection.agent(&Spine::of(&tree), agent, time(20)),
            Some(Split {
                total: seconds(10),
                model: seconds(8),
                tools: seconds(6),
                tools_unknown: false,
                waiting: Duration::ZERO,
            }),
            "an agent whose parts pass its total waited for nothing"
        );
    }

    /// What the projection says of the tools of an agent at second 100: their time, and whether it is
    /// known. The rest of the total is waiting, whether it is or not.
    fn tools(log: &Log, agent: AgentId) -> (Duration, bool) {
        let (projection, tree) = rebuilt(&log.texts);
        let split = projection
            .agent(&Spine::of(&tree), agent, time(100))
            .expect("the run of the agent started");
        assert_eq!(
            split.waiting,
            waiting(split.total, split.model, split.tools),
            "the parts add up to the total, whether the tool time is known or not"
        );
        (split.tools, !split.tools_unknown)
    }

    /// The run, the agent and the session of a test, begun at second 0 by Hive, which sees no call.
    fn begun() -> (Log, Place) {
        let mut log = Log::new();
        let place = Place {
            run: run_id(1),
            agent: agent_id(1),
            session: session_id(1),
        };
        log.run(0, place.run);
        log.agent(
            0,
            (place.run, place.agent),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        log.session(0, place);
        (log, place)
    }

    const NOT_KNOWN: (Duration, bool) = (Duration::ZERO, false);
    const KNOWN_NOTHING: (Duration, bool) = (Duration::ZERO, true);

    #[test]
    fn the_tool_time_of_a_run_that_was_only_imported_is_not_known() {
        let (mut log, place) = begun();
        log.request_by((4, Source::TranscriptImport), place);
        let worker = log.worker((6, Source::TranscriptImport), place, "one");
        log.request_by((9, Source::TranscriptImport), worker);
        log.worker_ended((12, Source::TranscriptImport), worker, "one");
        // A worker whose file is gone: the result of its call alone says that it ran.
        let gone = log.worker((13, Source::TranscriptImport), place, "two");
        log.worker_ended((19, Source::TranscriptImport), gone, "two");
        log.request_by((20, Source::TranscriptImport), place);
        for (agent, which) in [
            (place.agent, "the agent of the session"),
            (worker.agent, "a worker"),
            (gone.agent, "a worker of which no request was read"),
        ] {
            assert_eq!(
                tools(&log, agent),
                NOT_KNOWN,
                "the import writes no call, so the tool time of {which} is not known: Track::unseen in crates/hive-store/src/projections/time/mod.rs"
            );
        }
    }

    #[test]
    fn an_agent_that_a_source_watched_and_that_called_no_tool_has_a_known_tool_time_of_nothing() {
        // The hook of the prompt stands before the request that the import read, as in every session
        // that Hive watches.
        let (mut log, place) = begun();
        log.turn(1, place);
        log.request_by((4, Source::TranscriptImport), place);
        let worker = log.worker((6, Source::Hook), place, "one");
        log.request_by((9, Source::TranscriptImport), worker);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
        assert_eq!(
            tools(&log, worker.agent),
            KNOWN_NOTHING,
            "the hook of its start watched the worker"
        );
        // An agent of which the log holds nothing but its start, and one that has no start.
        let (mut log, place) = begun();
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
        let planned = agent_id(7);
        log.agent(1, (place.run, planned), None, "next", Hosting::OwnSession);
        assert_eq!(tools(&log, planned), KNOWN_NOTHING);
    }

    #[test]
    fn a_source_watches_the_calls_of_an_agent_where_it_sees_them() {
        for (source, known) in [
            (Source::Hook, true),
            (Source::Telemetry, true),
            (
                "a_new_surface".to_owned().try_into().expect("a source"),
                true,
            ),
            // The stream of a launch leaves the calls to the hooks, and these may not have arrived.
            (Source::LaunchStream, false),
            (Source::StatusLine, false),
            (Source::Hive, false),
            (Source::TranscriptImport, false),
        ] {
            let (mut log, place) = begun();
            let first = log.request_by((4, Source::TranscriptImport), place);
            // At the very time of the first request, where the source that watches stands.
            log.request_took((4, source.clone()), place, first, 1);
            log.request_by((9, Source::TranscriptImport), place);
            assert_eq!(
                tools(&log, place.agent),
                (Duration::ZERO, known),
                "{source:?}: Eye::of in crates/hive-store/src/projections/time/mod.rs"
            );
        }
    }

    #[test]
    fn an_end_without_its_call_is_a_call_whose_time_is_not_known() {
        // As telemetry writes the end of a call that no hook saw.
        let (mut log, place) = begun();
        log.turn(1, place);
        let end = log.call_ended(5, place, (Some("a"), "Read"), ToolOutcome::Ok);
        log.call_took(5, place, end, 3);
        assert_eq!(
            tools(&log, place.agent),
            NOT_KNOWN,
            "a call ran, and no time of it counts: Track::count_unpaired in crates/hive-store/src/projections/time/mod.rs"
        );
        // Its call comes late, and gives the time.
        log.called(2, place, (Some("a"), "Read"), Some(ToolClass::Read));
        assert_eq!(tools(&log, place.agent), (seconds(3), true));

        // A call that was refused never ran: with its call or without it, that is no time of tools.
        let (mut log, place) = begun();
        log.turn(1, place);
        log.call_ended(5, place, (Some("a"), "Read"), ToolOutcome::Refused);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
        log.called(2, place, (Some("a"), "Read"), Some(ToolClass::Read));
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);

        // The end counts under the agent of its envelope, and says nothing of another.
        let (mut log, place) = begun();
        log.turn(1, place);
        let worker = log.worker((2, Source::Hook), place, "one");
        log.call_ended(5, worker, (Some("a"), "Read"), ToolOutcome::Ok);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
        assert_eq!(tools(&log, worker.agent), NOT_KNOWN);
        // Its call comes late, under the other one: the time counts there, and no end is left without
        // its call.
        log.called(4, place, (Some("a"), "Read"), Some(ToolClass::Read));
        assert_eq!(tools(&log, place.agent), (seconds(1), true));
        assert_eq!(
            tools(&log, worker.agent),
            KNOWN_NOTHING,
            "a paired end is none without its call: Track::count_pair in crates/hive-store/src/projections/time/mod.rs"
        );
    }

    #[test]
    fn a_report_without_the_end_of_its_call_is_a_call_whose_time_is_not_known() {
        // Telemetry writes no end of a call that failed, and reports how long it took.
        let (mut log, place) = begun();
        log.turn(1, place);
        let worker = log.worker((2, Source::Hook), place, "one");
        let at = log.texts.len();
        let end = log.call_ended(5, worker, (Some("a"), "Read"), ToolOutcome::Failed);
        log.call_took(5, worker, end, 3);
        let end = log.texts.remove(at);
        assert_eq!(
            tools(&log, worker.agent),
            NOT_KNOWN,
            "a call ran, and no time of it counts: Track::reports_alone in crates/hive-store/src/projections/time/mod.rs"
        );
        assert_eq!(
            tools(&log, place.agent),
            KNOWN_NOTHING,
            "the report counts under the agent of its envelope"
        );
        // A hook that comes late gives the call and its end, and the report the time.
        log.texts.push(end);
        assert_eq!(tools(&log, worker.agent), NOT_KNOWN);
        log.called(4, worker, (Some("a"), "Read"), Some(ToolClass::Read));
        assert_eq!(tools(&log, worker.agent), (seconds(3), true));

        // A report that says the size of the result and no duration tells of a call as well.
        let (mut log, place) = begun();
        log.turn(1, place);
        let at = log.texts.len();
        let end = log.call_ended(5, place, (Some("a"), "Read"), ToolOutcome::Failed);
        log.call_gave(5, place, end);
        log.texts.remove(at);
        assert_eq!(tools(&log, place.agent), NOT_KNOWN);

        // A report about the end of a call that was refused says of no call that it ran.
        let (mut log, place) = begun();
        log.turn(1, place);
        let end = log.call_ended(5, place, (Some("a"), "Read"), ToolOutcome::Refused);
        log.call_took(5, place, end, 3);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
    }

    #[test]
    fn where_some_calls_have_a_time_the_tool_time_is_theirs_and_known() {
        // A session that was imported, and gone on with under the hooks.
        let (mut log, place) = begun();
        log.request_by((4, Source::TranscriptImport), place);
        log.turn(50, place);
        log.request_by((55, Source::TranscriptImport), place);
        assert_eq!(
            tools(&log, place.agent),
            NOT_KNOWN,
            "nobody saw the calls of the part that was imported, and no call after it has a time"
        );
        // A call that was refused has no time either.
        log.called(56, place, (Some("a"), "Bash"), Some(ToolClass::Execute));
        log.call_ended(57, place, (Some("a"), "Bash"), ToolOutcome::Refused);
        assert_eq!(tools(&log, place.agent), NOT_KNOWN);
        // One that took less than a millisecond has: it is known to be nothing.
        let mut short = log.texts.clone();
        core::mem::swap(&mut short, &mut log.texts);
        log.called(58, place, (Some("b"), "Read"), Some(ToolClass::Read));
        log.call_ended(58, place, (Some("b"), "Read"), ToolOutcome::Ok);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
        // And one that has not ended counts to the reading.
        core::mem::swap(&mut short, &mut log.texts);
        log.called(90, place, (Some("c"), "Read"), Some(ToolClass::Read));
        assert_eq!(
            tools(&log, place.agent),
            (seconds(10), true),
            "a call that has not ended has a time: Time::agent in crates/hive-store/src/projections/time/split.rs"
        );
    }

    #[test]
    fn a_session_that_was_imported_counts_beside_one_that_was_watched() {
        let (mut log, place) = begun();
        log.turn(1, place);
        let later = Place {
            session: session_id(2),
            ..place
        };
        log.session(20, later);
        log.request_by((24, Source::TranscriptImport), later);
        assert_eq!(
            tools(&log, place.agent),
            NOT_KNOWN,
            "no call has a time, and nobody saw those of the second session"
        );
        log.called(5, place, (Some("a"), "Read"), Some(ToolClass::Read));
        log.call_ended(9, place, (Some("a"), "Read"), ToolOutcome::Ok);
        assert_eq!(tools(&log, place.agent), (seconds(4), true));
    }

    /// The envelope of an event may name an agent whose run never started. It counts under the agent
    /// of its session, and so does what it says of whether the calls were seen.
    #[test]
    fn what_was_seen_counts_under_the_agent_that_its_event_counts_under() {
        let (mut log, place) = begun();
        let unstarted = Place {
            agent: agent_id(9),
            ..place
        };
        log.request_by((4, Source::TranscriptImport), unstarted);
        assert_eq!(tools(&log, place.agent), NOT_KNOWN);
        log.turn(1, place);
        assert_eq!(tools(&log, place.agent), KNOWN_NOTHING);
    }

    #[test]
    fn a_hosted_agent_counts_from_its_own_start() {
        let mut log = Log::new();
        let run = run_id(1);
        let (parent, worker) = (agent_id(1), agent_id(2));
        let of_parent = Place {
            run,
            agent: parent,
            session: session_id(1),
        };
        let of_worker = Place {
            agent: worker,
            ..of_parent
        };
        log.run(0, run);
        log.agent(0, (run, parent), None, "coordinator", Hosting::OwnSession);
        log.session(0, of_parent);
        log.turn(1, of_parent);
        // The worker starts in its parent's session at second 5, and what it does there counts
        // under it.
        log.agent(
            5,
            (run, worker),
            Some(parent),
            "explore",
            Hosting::InSession,
        );
        log.turn(6, of_worker);
        log.request(8, of_worker);
        log.called(9, of_worker, (None, "Read"), Some(ToolClass::Read));
        log.call_ended(11, of_worker, (None, "Read"), ToolOutcome::Ok);
        log.request(12, of_parent);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        assert_eq!(
            projection.agent(&spine, worker, time(20)),
            Some(Split {
                total: seconds(15),
                model: seconds(2),
                tools: seconds(2),
                tools_unknown: false,
                waiting: seconds(11),
            }),
            "the worker counts from its own start at second 5, not from the start of the session it is hosted in"
        );
        assert_eq!(
            projection.agent(&spine, parent, time(20)),
            Some(Split {
                total: seconds(20),
                model: seconds(11),
                tools: Duration::ZERO,
                tools_unknown: false,
                waiting: seconds(9),
            }),
            "the parent counts its own request, from its own turn at second 1 and not from the last event of its worker, and none of what its worker did in its session"
        );
    }

    #[test]
    fn a_runs_agent_time_is_kept_apart_from_its_duration() {
        // Two workers that ran side by side for an hour, beside their coordinator: the run took
        // an hour, and three hours of agent time.
        let mut log = Log::new();
        let (run, coordinator) = (run_id(1), agent_id(1));
        log.run(0, run);
        log.agent(
            0,
            (run, coordinator),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        let of_coordinator = Place {
            run,
            agent: coordinator,
            session: session_id(1),
        };
        log.session(0, of_coordinator);
        for (number, name) in [(2, "developer-1"), (3, "developer-2")] {
            let worker = agent_id(number);
            log.agent(
                0,
                (run, worker),
                Some(coordinator),
                name,
                Hosting::OwnSession,
            );
            let place = Place {
                run,
                agent: worker,
                session: session_id(number),
            };
            log.session(0, place);
            log.ended(3600, place);
            log.finished(3600, (run, worker));
        }
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        assert_eq!(
            projection.run(&spine, run, time(3600)),
            Some(RunTime {
                duration: seconds(3600),
                agent_time: seconds(3 * 3600),
            }),
            "a run's agent time is the sum of its agents' totals, and is not its duration"
        );
        assert_eq!(
            [session_id(2), session_id(1)].map(|session| projection.session(
                &spine,
                session,
                time(7200)
            )),
            [Some(seconds(3600)), Some(seconds(7200))],
            "a session that ended counts to its end, and one that goes on to the reading"
        );
    }

    /// The duration of a run that Hive opened around a session started by hand stops at the last
    /// end of its sessions, before the close an hour later and after it, while a run that Hive
    /// launched runs to its outcome. The agent time is the sum of the totals of its agents, and
    /// the root agent, which has no end before the close, counts to where the duration stops, the
    /// last end, before the close and after it.
    #[test]
    fn a_quiet_runs_duration_stops_at_the_last_end_of_its_sessions() {
        let hour = 3600;
        let mut log = Log::new();
        let session = session_id(1);
        let (opened, root) = (RunId::derived(session), agent_id(1));
        let of_root = Place {
            run: opened,
            agent: root,
            session,
        };
        log.run(0, opened);
        log.agent(0, (opened, root), None, "session-one", Hosting::OwnSession);
        log.session(0, of_root);
        log.request(5, of_root);
        let (launched, coordinator) = (run_id(2), agent_id(2));
        let of_coordinator = Place {
            run: launched,
            agent: coordinator,
            session: session_id(2),
        };
        log.run(0, launched);
        log.agent(
            0,
            (launched, coordinator),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        log.session(0, of_coordinator);
        let times = |texts: &[String], second: u64| {
            let (projection, tree) = rebuilt(texts);
            let spine = Spine::of(&tree);
            [opened, launched].map(|run| projection.run(&spine, run, time(second)))
        };
        let run_time = |duration: u64, agent_time: u64| {
            Some(RunTime {
                duration: seconds(duration),
                agent_time: seconds(agent_time),
            })
        };
        assert_eq!(
            times(&log.texts, 50),
            [run_time(50, 50), run_time(50, 50)],
            "a run whose session goes on runs to the reading"
        );
        log.ended(100, of_root);
        log.ended(100, of_coordinator);
        assert_eq!(
            times(&log.texts, 200),
            [run_time(100, 100), run_time(200, 200)],
            "a quiet run's duration stops at the last end before the close: time::split::Time::run in crates/hive-store/src/projections/time/split.rs"
        );
        log.run_ended(100 + hour, opened, RunOutcome::Closed);
        assert_eq!(
            times(&log.texts, 2 * hour),
            [run_time(100, 100), run_time(2 * hour, 2 * hour)],
            "and after it, where the root agent ends at that end as well"
        );
    }

    /// An agent with no `agent.finished` counts its time to the end of its run at the latest,
    /// where the run's duration stops, so the answer of a run that ended reads the same at its end
    /// and an hour later, a call that never ended in a session that never ended included, in its
    /// time and in what it used, and a reading before that end counts to the reading. An agent
    /// that finished before the end of its run keeps its own end, and an agent of a run that goes
    /// on counts to the reading.
    #[test]
    fn an_agent_with_no_finish_counts_to_the_end_of_its_run_at_the_latest() {
        let hour = 3600;
        let mut log = Log::new();
        let (ended, coordinator, worker) = (run_id(1), agent_id(1), agent_id(2));
        let of_coordinator = Place {
            run: ended,
            agent: coordinator,
            session: session_id(1),
        };
        let of_worker = Place {
            run: ended,
            agent: worker,
            session: session_id(2),
        };
        log.run(0, ended);
        log.agent(
            0,
            (ended, coordinator),
            None,
            "coordinator",
            Hosting::OwnSession,
        );
        log.session(0, of_coordinator);
        log.agent(
            10,
            (ended, worker),
            Some(coordinator),
            "developer-1",
            Hosting::OwnSession,
        );
        log.session(10, of_worker);
        log.called(20, of_coordinator, (None, "Bash"), Some(ToolClass::Execute));
        log.ended(40, of_worker);
        log.finished(40, (ended, worker));
        log.run_ended(100, ended, RunOutcome::Met);
        let (going, root) = (run_id(3), agent_id(3));
        log.run(0, going);
        log.agent(0, (going, root), None, "coordinator", Hosting::OwnSession);
        log.session(
            0,
            Place {
                run: going,
                agent: root,
                session: session_id(3),
            },
        );
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let read = |second: u64| {
            (
                projection.run(&spine, ended, time(second)),
                [coordinator, worker].map(|agent| projection.agent(&spine, agent, time(second))),
            )
        };
        assert_eq!(
            read(100 + hour),
            read(100),
            "the answer of a run that ended stops moving: total and Time::agent in crates/hive-store/src/projections/time/split.rs"
        );
        assert_eq!(
            read(100 + hour),
            (
                Some(RunTime {
                    duration: seconds(100),
                    agent_time: seconds(130),
                }),
                [
                    Some(Split {
                        total: seconds(100),
                        model: Duration::ZERO,
                        tools: seconds(80),
                        tools_unknown: false,
                        waiting: seconds(20),
                    }),
                    Some(Split {
                        total: seconds(30),
                        model: Duration::ZERO,
                        tools: Duration::ZERO,
                        tools_unknown: false,
                        waiting: seconds(30),
                    }),
                ],
            ),
            "the coordinator and its open call count to the end of the run, the worker to its own finish"
        );
        let used = |second: u64| {
            projection
                .uses(&spine, coordinator, time(second))
                .iter()
                .map(|used| (used.tool.as_str().to_owned(), used.time))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            [used(100), used(100 + hour)],
            [
                vec![("Bash".to_owned(), seconds(80))],
                vec![("Bash".to_owned(), seconds(80))],
            ],
            "what the coordinator used counts its open call to the end of the run as its time does: Time::uses in crates/hive-store/src/projections/time/uses.rs"
        );
        // A reading before the end of the run counts to the reading, not to the end it has not
        // reached.
        assert_eq!(
            (
                projection
                    .run(&spine, ended, time(50))
                    .map(|run| run.agent_time),
                projection
                    .agent(&spine, coordinator, time(50))
                    .map(|split| (split.total, split.tools)),
                used(50),
            ),
            (
                Some(seconds(80)),
                Some((seconds(50), seconds(30))),
                vec![("Bash".to_owned(), seconds(30))],
            ),
            "a reading before the end of the run counts to the reading: the min of ran in Time::agent, Time::run and Time::uses"
        );
        let growing = |second: u64| {
            (
                projection
                    .run(&spine, going, time(second))
                    .map(|run| run.agent_time),
                projection
                    .agent(&spine, root, time(second))
                    .map(|split| split.total),
            )
        };
        assert_eq!(
            [growing(100), growing(100 + hour)],
            [
                (Some(seconds(100)), Some(seconds(100))),
                (Some(seconds(100 + hour)), Some(seconds(100 + hour))),
            ],
            "an agent of a run that goes on counts to the reading"
        );
    }

    /// A run that Hive opened and that holds an end of another outcome than the close, as a stop,
    /// is not quiet by the tree: no close of the hour comes to it, and its duration reads to that
    /// end.
    #[test]
    fn an_opened_run_that_ended_otherwise_reads_to_its_end() {
        let mut log = Log::new();
        let session = session_id(1);
        let (opened, root) = (RunId::derived(session), agent_id(1));
        let of_root = Place {
            run: opened,
            agent: root,
            session,
        };
        log.run(0, opened);
        log.agent(0, (opened, root), None, "session-one", Hosting::OwnSession);
        log.session(0, of_root);
        log.ended(100, of_root);
        log.run_ended(300, opened, RunOutcome::Stopped);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        assert_eq!(
            (tree.quiet(opened), spine.quiet_since(opened)),
            (None, None),
            "the run is not quiet by the tree, and Spine::quiet_since reads the tree: Tree::quiet in crates/hive-store/src/projections/tree/mod.rs"
        );
        assert_eq!(
            projection
                .run(&spine, opened, time(400))
                .map(|run| run.duration),
            Some(seconds(300)),
            "its duration reads to the stop"
        );
    }

    /// The runs of the log of the test of what a list costs: enough that a reading of every run
    /// that read every other run for each would cost a hundred times what the bound allows.
    const LISTED: u16 = 300;

    /// Ten bytes for an id of the list: its kind, and its number in bytes that neither the version
    /// nor the variant of the id takes, so that every number of the list makes an id of its own.
    fn listed(of: u8, number: u16) -> [u8; RANDOM_BYTES] {
        let mut random = [0; RANDOM_BYTES];
        random[0] = of;
        random[3..5].copy_from_slice(&number.to_be_bytes());
        random
    }

    /// The cost of a list of runs, as the view of each run reads it: the time of each run of a large
    /// log, of each of its agents and what each used, reads that run, the sessions in which the
    /// agent's events count, and nothing of the other runs and sessions. The work is counted, the
    /// records of runs that the spine gives out and the tracks of sessions visited, so the bound
    /// holds on every machine. A reading that collected and sorted every run for each run, as the
    /// soak of the night found when a list of a hundred runs held the daemon for minutes, or that
    /// walked every session for each agent, reads the square of the runs.
    #[test]
    fn the_time_of_each_run_of_a_list_reads_that_run_and_no_other() {
        let mut log = Log::new();
        for number in 0..LISTED {
            let second = u64::from(number) * 10;
            let run = RunId::new(time(0), listed(1, number));
            let (coordinator, worker) = (
                AgentId::new(time(0), listed(2, 2 * number)),
                AgentId::new(time(0), listed(2, 2 * number + 1)),
            );
            let of_coordinator = Place {
                run,
                agent: coordinator,
                session: SessionId::new(time(0), listed(3, number)),
            };
            let of_worker = Place {
                agent: worker,
                ..of_coordinator
            };
            log.run(second, run);
            log.agent(
                second,
                (run, coordinator),
                None,
                "coordinator",
                Hosting::OwnSession,
            );
            log.session(second, of_coordinator);
            log.request(second + 1, of_coordinator);
            log.agent(
                second + 2,
                (run, worker),
                Some(coordinator),
                "explore",
                Hosting::InSession,
            );
            log.turn(second + 2, of_worker);
            log.request(second + 3, of_worker);
            log.called(second + 4, of_worker, (None, "Read"), Some(ToolClass::Read));
            log.call_ended(second + 6, of_worker, (None, "Read"), ToolOutcome::Ok);
            log.ended(second + 8, of_coordinator);
            log.finished(second + 8, (run, coordinator));
            log.run_ended(second + 8, run, RunOutcome::Met);
        }
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let at = time(u64::from(LISTED) * 10);
        let runs = spine.runs();
        assert_eq!(runs.len(), usize::from(LISTED), "every run is listed");
        runs_read();
        tracks_visited();
        for run in &runs {
            assert_eq!(
                projection.run(&spine, run.id, at),
                Some(RunTime {
                    duration: seconds(8),
                    agent_time: seconds(14),
                }),
                "each run took eight seconds, its coordinator eight and its worker six"
            );
            for agent in spine.agents_of(run.id) {
                let split = projection.agent(&spine, agent.id, at).expect("a time");
                let used = projection.uses(&spine, agent.id, at);
                assert_eq!(
                    (split.model, split.tools, used.len()),
                    if agent.parent.is_none() {
                        (seconds(1), Duration::ZERO, 0)
                    } else {
                        (seconds(1), seconds(2), 1)
                    },
                    "each agent counts its own request and call, in its own session or in its host's"
                );
            }
        }
        let listed = u64::from(LISTED);
        assert_eq!(
            (runs_read(), tracks_visited()),
            (listed, 4 * listed),
            "the time of each run reads that run alone, and the time of each agent and what it used visit the one session that its events count in: Time::run in crates/hive-store/src/projections/time/split.rs, Spine::run in crates/hive-store/src/projections/cost/spine.rs, Time::counting in crates/hive-store/src/projections/time/mod.rs"
        );
    }

    /// A request and a call whose envelope names an agent whose run never started count under
    /// the agent that the record of their session names: the time of that agent and what it used
    /// read the sessions that its record names, beside those whose events name it.
    #[test]
    fn an_event_whose_envelope_names_no_started_agent_counts_under_the_agent_of_its_session() {
        let mut log = Log::new();
        let (run, agent) = (run_id(1), agent_id(1));
        let place = Place {
            run,
            agent,
            session: session_id(1),
        };
        let unstarted = Place {
            agent: agent_id(9),
            ..place
        };
        log.run(0, run);
        log.agent(0, (run, agent), None, "coordinator", Hosting::OwnSession);
        log.session(0, place);
        log.turn(1, unstarted);
        log.request(3, unstarted);
        log.called(4, unstarted, (None, "Read"), Some(ToolClass::Read));
        log.call_ended(6, unstarted, (None, "Read"), ToolOutcome::Ok);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let split = projection.agent(&spine, agent, time(10)).expect("a time");
        let used = projection.uses(&spine, agent, time(10));
        assert_eq!(
            (split.model, split.tools, used.len()),
            (seconds(2), seconds(2), 1),
            "the request and the call count under the agent of their session: Time::counting and Spine::sessions_named in crates/hive-store/src/projections/cost/spine.rs"
        );
    }

    /// A call that is the only event of a hosted agent in the session of its host counts under
    /// that agent: the record of the session names the host, so the call alone brings the session
    /// to the time of the agent and to what it used.
    #[test]
    fn a_call_that_is_the_only_event_of_an_agent_in_a_session_counts_under_it() {
        let mut log = Log::new();
        let run = run_id(1);
        let (host, worker) = (agent_id(1), agent_id(2));
        let of_host = Place {
            run,
            agent: host,
            session: session_id(1),
        };
        let of_worker = Place {
            agent: worker,
            ..of_host
        };
        log.run(0, run);
        log.agent(0, (run, host), None, "coordinator", Hosting::OwnSession);
        log.session(0, of_host);
        log.agent(2, (run, worker), Some(host), "explore", Hosting::InSession);
        log.called(4, of_worker, (None, "Read"), Some(ToolClass::Read));
        log.call_ended(7, of_worker, (None, "Read"), ToolOutcome::Ok);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let split = projection.agent(&spine, worker, time(10)).expect("a time");
        let used = projection.uses(&spine, worker, time(10));
        assert_eq!(
            (split.model, split.tools, used.len()),
            (Duration::ZERO, seconds(3), 1),
            "the call counts under the worker that its envelope names: the index of Time::counting in crates/hive-store/src/projections/time/mod.rs"
        );
        let of_host = projection.agent(&spine, host, time(10)).expect("a time");
        assert_eq!(
            of_host.tools,
            Duration::ZERO,
            "the call of the worker counts under the worker alone"
        );
    }

    /// A run that another absorbed has no time of its own: the session that Hive opened it around
    /// resumed an earlier session, so the run stands in the run of that session, and the list of
    /// runs leaves it out. Its id gives `None`, and not the run that absorbed it.
    #[test]
    fn a_run_that_another_absorbed_has_no_time_of_its_own() {
        let mut log = Log::new();
        let (first, _) = log.by_hand(0, "first");
        let (second, start) = log.by_hand(10, "second");
        log.resumes(11, second, start, "first");
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let listed: Vec<RunId> = spine.runs().iter().map(|run| run.id).collect();
        assert_eq!(listed, [first.run], "the absorbed run is not listed");
        assert!(
            spine.run(second.run).is_none(),
            "an absorbed id gives no run: Spine::run in crates/hive-store/src/projections/cost/spine.rs"
        );
        assert_eq!(
            projection.run(&spine, second.run, time(20)),
            None,
            "an absorbed run has no time of its own"
        );
        assert_eq!(
            projection.run(&spine, first.run, time(20)),
            Some(RunTime {
                duration: seconds(20),
                agent_time: seconds(20),
            }),
            "the run that absorbed it reads from its own start"
        );
    }
}
