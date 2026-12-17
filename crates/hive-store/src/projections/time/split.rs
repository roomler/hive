//! The durations of the cards: an agent's time split into model, tools and waiting, a run's
//! duration and its agent time, kept apart, and a session's duration.
//!
//! An agent's total runs from its start to its end, or to the time of the reading, as the tree
//! counts them: the start of its first session, or for an agent hosted in the session of another,
//! its own start. An agent without a start has no time yet: its total and its parts are nothing.
//! Its model time and tool time are those of the requests and the calls that count under it, in
//! every session, with each call that has not ended counted up to the end of its session or the
//! reading, whichever is earlier. Its waiting is what is left of the total, and nothing where the
//! parts pass it, as they do at a checkpoint after an end written early (the note of B06). A run's
//! duration runs from its start to its end or the reading; its agent time is the sum of its
//! agents' totals, which may be longer than its duration and is never added to it.

use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::{Duration, Timestamp};

use super::{Time, between, duration};
use crate::projections::cost::spine::Spine;

/// An agent's time (`AgentTime` of the API).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Split {
    /// From its start to its end or the reading.
    pub total: Duration,
    /// The time its requests took.
    pub model: Duration,
    /// The time its tool calls took.
    pub tools: Duration,
    /// The rest: the total less the model time and the tool time, nothing where they pass it.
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
    /// The time of an agent at `at`, where its run started.
    pub fn agent(&self, spine: &Spine<'_>, agent: AgentId, at: Timestamp) -> Option<Split> {
        spine.agent(agent)?;
        let Some(total) = total(spine, agent, at) else {
            return Some(Split {
                total: Duration::ZERO,
                model: Duration::ZERO,
                tools: Duration::ZERO,
                waiting: Duration::ZERO,
            });
        };
        let (mut model, mut tools) = (0_u128, 0_u128);
        for (session, track) in &self.sessions {
            let Some(counted) = spine.session(*session) else {
                continue;
            };
            for (envelope, spent) in &track.spent {
                if spine.counts_under(*envelope, *session) == Some(agent) {
                    model += spent.model;
                    tools += spent.tools;
                }
            }
            let until = counted
                .session
                .end
                .as_ref()
                .map_or(at, |end| end.at.min(at));
            for (point, call) in track.open_calls() {
                if spine.counts_under(call.agent, *session) == Some(agent) {
                    tools += u128::from(between(point.0, until).as_millis());
                }
            }
        }
        let (model, tools) = (duration(model), duration(tools));
        Some(Split {
            total,
            model,
            tools,
            waiting: waiting(total, model, tools),
        })
    }

    /// The time of a run at `at`, where it started. Its duration reads to its outcome, or to `at`:
    /// the outcome of a run that Hive opened around a session started by hand is the last end of
    /// its sessions (`Spine::quiet_since`), so its duration stops there once each of its sessions
    /// has ended, whether the close an hour later has been written or not. Its agent time is the
    /// sum of the totals of its agents, each to its own end.
    pub fn run(&self, spine: &Spine<'_>, run: RunId, at: Timestamp) -> Option<RunTime> {
        let run = spine.runs().into_iter().find(|known| known.id == run)?;
        let until = spine
            .quiet_since(run.id)
            .unwrap_or_else(|| run.end.as_ref().map_or(at, |end| end.at));
        let agent_time = spine
            .agents_of(run.id)
            .iter()
            .filter_map(|agent| total(spine, agent.id, at))
            .map(|total| u128::from(total.as_millis()))
            .sum();
        Some(RunTime {
            duration: between(run.started_at, until),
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

/// The total of an agent at `at`: from its start to its end or the reading, `None` while it
/// has no start.
fn total(spine: &Spine<'_>, agent: AgentId, at: Timestamp) -> Option<Duration> {
    let started = spine.started_at(agent)?;
    let until = spine.end(agent).map_or(at, |end| end.at);
    Some(between(started, until))
}

#[cfg(test)]
mod tests {
    use hive_core::event::Source;
    use hive_core::event::tool::{ToolClass, ToolOutcome};
    use hive_core::spine::{Hosting, RunOutcome};

    use super::*;
    use crate::projections::time::tests::{
        Log, Place, agent_id, rebuilt, run_id, seconds, session_id, time,
    };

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
                waiting: Duration::ZERO,
            }),
            "an agent whose parts pass its total waited for nothing"
        );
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
                waiting: seconds(11),
            }),
            "the worker counts from its own start at second 5, not from the start of the session it is hosted in"
        );
        assert_eq!(
            projection.agent(&spine, parent, time(20)),
            Some(Split {
                total: seconds(20),
                model: seconds(1),
                tools: Duration::ZERO,
                waiting: seconds(19),
            }),
            "the parent counts its own request, and none of what its worker did in its session"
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
    /// launched runs to its outcome. The agent time is the sum of the totals of its agents as
    /// before: the root agent runs on until the close, and then ends at that last end.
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
            [run_time(100, 200), run_time(200, 200)],
            "a quiet run's duration stops at the last end before the close: time::split::Time::run in crates/hive-store/src/projections/time/split.rs"
        );
        log.run_ended(100 + hour, opened, RunOutcome::Closed);
        assert_eq!(
            times(&log.texts, 2 * hour),
            [run_time(100, 100), run_time(2 * hour, 2 * hour)],
            "and after it, where the root agent ends at that end as well"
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
}
