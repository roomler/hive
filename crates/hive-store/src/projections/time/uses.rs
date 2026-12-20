//! What an agent used: the calls of each tool by its class, the failures among them, and their
//! time (`agents.uses` of the API, K10).
//!
//! A call counts under the agent of its envelope where that agent's run started, and under the
//! agent of its session otherwise, as a request does. A failure is a call that ended `failed`; a
//! call that was refused or interrupted is no failure. A call that was refused takes no time,
//! since it never ran. A call that has not ended adds its time up to the end of its session, or
//! where its session has none, to the end of the agent's run or the reading, whichever is earlier,
//! as the tool time of the agent counts it (`split`), so what an agent of a run that ended used
//! stops moving. The tools are given by their class, a tool of no class last, and then by the
//! tool.

use std::collections::BTreeMap;

use hive_core::event::tool::ToolClass;
use hive_core::id::AgentId;
use hive_core::id::ExternalId;
use hive_core::time::{Duration, Timestamp};

use super::split::until;
use super::{Time, Used, between, duration, visited};
use crate::projections::cost::spine::Spine;

/// What an agent used of one tool of one class (`ToolUse` of the API).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ToolUsed {
    /// The tool.
    pub tool: ExternalId,
    /// Its class.
    pub class: Option<ToolClass>,
    /// The calls.
    pub calls: u64,
    /// The calls that failed.
    pub failures: u64,
    /// Their time.
    pub time: Duration,
}

impl Time {
    /// What an agent used, at `at`: nothing for an agent that called no tool. It reads the sessions
    /// in which an event may count under the agent (`Time::counting`) and no other, and where its
    /// run stops, as `Time::agent` does.
    pub fn uses(&self, spine: &Spine<'_>, agent: AgentId, at: Timestamp) -> Vec<ToolUsed> {
        let ran = spine
            .agent(agent)
            .map_or(at, |(_, run)| until(spine, run, at).min(at));
        let mut tools: BTreeMap<(ExternalId, Option<ToolClass>), Used> = BTreeMap::new();
        for (session, track) in self.counting(spine, agent) {
            visited();
            let Some(counted) = spine.session(*session) else {
                continue;
            };
            for ((envelope, tool, class), used) in &track.used {
                if spine.counts_under(*envelope, *session) == Some(agent) {
                    let sum = tools.entry((tool.clone(), class.clone())).or_default();
                    sum.calls += used.calls;
                    sum.failures += used.failures;
                    sum.time += used.time;
                }
            }
            let until = counted
                .session
                .end
                .as_ref()
                .map_or(ran, |end| end.at.min(at));
            for (point, call) in track.open_calls() {
                if spine.counts_under(call.agent, *session) == Some(agent) {
                    let sum = tools
                        .entry((call.tool.clone(), call.class.clone()))
                        .or_default();
                    sum.time += u128::from(between(point.0, until).as_millis());
                }
            }
        }
        let mut uses: Vec<ToolUsed> = tools
            .into_iter()
            .map(|((tool, class), used)| ToolUsed {
                tool,
                class,
                calls: used.calls,
                failures: used.failures,
                time: duration(used.time),
            })
            .collect();
        uses.sort_by(|one, other| {
            (one.class.is_none(), &one.class, one.tool.as_str()).cmp(&(
                other.class.is_none(),
                &other.class,
                other.tool.as_str(),
            ))
        });
        uses
    }

    /// The tool calls that count under an agent.
    pub fn calls(&self, spine: &Spine<'_>, agent: AgentId) -> u64 {
        self.sessions
            .iter()
            .filter(|(session, _)| spine.session(**session).is_some())
            .flat_map(|(session, track)| {
                track
                    .used
                    .iter()
                    .filter(move |((envelope, _, _), _)| {
                        spine.counts_under(*envelope, *session) == Some(agent)
                    })
                    .map(|(_, used)| used.calls)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::tool::ToolOutcome;
    use hive_core::spine::Hosting;

    use super::*;
    use crate::projections::time::tests::{
        Log, Place, agent_id, external, rebuilt, run_id, seconds, session_id, time,
    };

    /// A log of a run of one agent in one session, and the agent and its place.
    fn one_agent() -> (Log, AgentId, Place) {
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
        (log, agent, place)
    }

    #[test]
    fn the_tools_are_given_by_class_and_a_tool_of_no_class_last() {
        let (mut log, agent, place) = one_agent();
        let tracker = ToolClass::Connector("tracker".parse().expect("a name"));
        // Called in an order that is not the order of the card.
        let calls = [
            ("Mystery", None),
            ("tracker_search", Some(tracker.clone())),
            ("Write", Some(ToolClass::Write)),
            ("Read", Some(ToolClass::Read)),
            ("Edit", Some(ToolClass::Write)),
        ];
        for (second, (tool, class)) in (1..).zip(calls) {
            log.called(second, place, (None, tool), class);
        }
        let (projection, tree) = rebuilt(&log.texts);
        let given: Vec<(String, Option<ToolClass>)> = projection
            .uses(&Spine::of(&tree), agent, time(10))
            .into_iter()
            .map(|used| (used.tool.as_str().to_owned(), used.class))
            .collect();
        let expected = [
            ("Read", Some(ToolClass::Read)),
            ("Edit", Some(ToolClass::Write)),
            ("Write", Some(ToolClass::Write)),
            ("tracker_search", Some(tracker)),
            ("Mystery", None),
        ]
        .map(|(tool, class)| (tool.to_owned(), class));
        assert_eq!(
            given, expected,
            "the tools stand by their class, read, write, then a connector, a tool of no class last, and then by name: Time::uses in crates/hive-store/src/projections/time/uses.rs"
        );
    }

    #[test]
    fn a_call_that_has_not_ended_runs_to_the_end_of_its_session_or_the_reading() {
        let (mut log, agent, place) = one_agent();
        let (read, execute) = (Some(ToolClass::Read), Some(ToolClass::Execute));
        log.called(1, place, (None, "Read"), read.clone());
        log.call_ended(3, place, (None, "Read"), ToolOutcome::Ok);
        log.called(4, place, (None, "Bash"), execute.clone());
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        let used = |projection: &Time, spine: &Spine<'_>, at: u64| {
            projection
                .uses(spine, agent, time(at))
                .into_iter()
                .map(|used| (used.tool.as_str().to_owned(), used.calls, used.time))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            used(&projection, &spine, 10),
            [
                ("Read".to_owned(), 1, seconds(2)),
                ("Bash".to_owned(), 1, seconds(6)),
            ],
            "the call that has not ended runs to the reading: Time::uses in crates/hive-store/src/projections/time/uses.rs"
        );
        assert_eq!(
            projection
                .agent(&spine, agent, time(10))
                .map(|split| split.tools),
            Some(seconds(8)),
            "the agent's tool time counts the call that has not ended to the reading: Time::agent in crates/hive-store/src/projections/time/split.rs"
        );
        // The session ends at second 7: the open call runs to its end, whenever the reading.
        log.ended(7, place);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        assert_eq!(
            used(&projection, &spine, 20),
            [
                ("Read".to_owned(), 1, seconds(2)),
                ("Bash".to_owned(), 1, seconds(3)),
            ],
            "the call that has not ended runs to the end of its session"
        );
        assert_eq!(
            projection
                .agent(&spine, agent, time(20))
                .map(|split| split.tools),
            Some(seconds(5)),
            "the agent's tool time counts the call that has not ended to the end of its session"
        );
    }

    /// A refused call is no failure and takes no time: it never ran, and its end, which a harness
    /// writes at the end of the turn, comes after a wait that is no time of the call, even where a
    /// source reports a duration of that end. An interrupted call is no failure and keeps the time
    /// to its end, since it ran until it was cut off.
    #[test]
    fn a_refused_or_interrupted_call_is_no_failure() {
        let (mut log, agent, place) = one_agent();
        log.called(1, place, (None, "Bash"), Some(ToolClass::Execute));
        log.call_ended(2, place, (None, "Bash"), ToolOutcome::Ok);
        log.called(3, place, (None, "Bash"), Some(ToolClass::Execute));
        log.call_ended(4, place, (None, "Bash"), ToolOutcome::Failed);
        log.called(5, place, (None, "Bash"), Some(ToolClass::Execute));
        let refused = log.call_ended(9, place, (None, "Bash"), ToolOutcome::Refused);
        log.call_took(9, place, refused, 2);
        log.called(10, place, (None, "Bash"), Some(ToolClass::Execute));
        log.call_ended(11, place, (None, "Bash"), ToolOutcome::Interrupted);
        let (projection, tree) = rebuilt(&log.texts);
        let spine = Spine::of(&tree);
        assert_eq!(
            projection.uses(&spine, agent, time(12)),
            [ToolUsed {
                tool: external("Bash"),
                class: Some(ToolClass::Execute),
                calls: 4,
                failures: 1,
                time: seconds(3),
            }],
            "only the call that ended failed is a failure, and the refused call takes none of the four seconds that it waited nor the two that a source reported: Track::count_pair and Track::call_time in crates/hive-store/src/projections/time/mod.rs"
        );
        assert_eq!(
            projection.calls(&spine, agent),
            4,
            "the agent made four calls"
        );
    }
}
