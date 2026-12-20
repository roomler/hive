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

use super::{Time, between, duration, visited};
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
    /// The time of an agent at `at`, where its run started. It reads the sessions in which an
    /// event may count under the agent (`Time::counting`) and no other, so the time of each
    /// agent of a list costs what its own sessions hold.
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
        for (session, track) in self.counting(spine, agent) {
            visited();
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
    ///
    /// The run is looked up by its id (`Spine::run`), so the time of each run of a list costs
    /// what that run holds, whatever the number of runs.
    pub fn run(&self, spine: &Spine<'_>, run: RunId, at: Timestamp) -> Option<RunTime> {
        let run = spine.run(run)?;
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
                        (seconds(2), seconds(2), 1)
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
        log.request(3, unstarted);
        log.called(4, unstarted, (None, "Read"), Some(ToolClass::Read));
        log.call_ended(6, unstarted, (None, "Read"), ToolOutcome::Ok);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let split = projection.agent(&spine, agent, time(10)).expect("a time");
        let used = projection.uses(&spine, agent, time(10));
        assert_eq!(
            (split.model, split.tools, used.len()),
            (seconds(3), seconds(2), 1),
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
