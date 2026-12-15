//! Findings kept for trends: how often a detector found something in the runs of a project that
//! the analyser ran on, by workflow, step and role, so that "in four of the last ten runs" can be
//! said, and a proposal weighted by it (blocks B37 and B49).
//!
//! It reads the findings by their envelopes and their records, the markers of the analyser, and
//! the starts of runs for their projects. It keeps no numbers: a trend counts runs. What it holds
//! does not depend on the order in which its events come: a finding may come before the start of
//! its run, and counts once the start is there.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::event::{Data, ReadEvent};
use hive_core::id::{ProjectId, RunId};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

use super::analysed::marks;

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &["run.started", "template.ran", "analysis.finding_recorded"];

/// The last runs that a trend counts.
pub const LAST_RUNS: usize = 10;

/// A role as a trend keeps it: a role of Hive, or what a harness reported, by its name.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Role {
    /// A role of Hive.
    Role(String),
    /// What a harness reported for a worker it started.
    Reported(String),
}

impl From<&AgentRole> for Role {
    fn from(role: &AgentRole) -> Self {
        match role {
            AgentRole::Role { role } => Self::Role(role.as_str().to_owned()),
            AgentRole::Reported { name } => Self::Reported(name.as_str().to_owned()),
        }
    }
}

/// What a trend is of: a detector, in a project, at a step and a role where the finding names
/// them, by their names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct TrendKey {
    /// The detector, by the name of its rule.
    pub detector: String,
    /// The project of the runs.
    pub project: ProjectId,
    /// The workflow and its step, `None` where the finding names none.
    pub step: Option<(String, String)>,
    /// The role, `None` where the finding names none.
    pub role: Option<Role>,
}

/// A trend: of the last [`LAST_RUNS`] runs of a project that the analyser ran on, the ones in which
/// a detector found something at a step and a role.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Trend {
    /// The runs counted, at most [`LAST_RUNS`].
    pub of: u32,
    /// The runs among them with a finding.
    pub found_in: u32,
}

/// A trend's key without its project, which the start of the run gives.
type Found = (String, Option<(String, String)>, Option<Role>);

/// The projection of findings kept for trends.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Kept {
    /// The project of each run.
    projects: BTreeMap<RunId, ProjectId>,
    /// The runs that the analyser ran on, with the time of the marker.
    analysed: BTreeMap<RunId, Timestamp>,
    /// The runs in which each detector, at a step and a role, had a finding.
    found: BTreeMap<Found, BTreeSet<RunId>>,
}

impl Kept {
    /// The trend of a key, `None` where the project has no run that the analyser ran on.
    ///
    /// The last runs are those whose markers are latest, and of two at one time the one with the
    /// larger id. A finding counts in a run that the analyser ran on, whatever the order of its
    /// events.
    pub fn trend(&self, key: &TrendKey) -> Option<Trend> {
        let mut runs: Vec<(Timestamp, RunId)> = self
            .analysed
            .iter()
            .filter(|(run, _)| self.projects.get(run) == Some(&key.project))
            .map(|(run, at)| (*at, *run))
            .collect();
        if runs.is_empty() {
            return None;
        }
        runs.sort_unstable_by(|a, b| b.cmp(a));
        runs.truncate(LAST_RUNS);
        let of_key = (key.detector.clone(), key.step.clone(), key.role.clone());
        let found_in = self.found.get(&of_key).map_or(0, |found| {
            runs.iter().filter(|(_, run)| found.contains(run)).count()
        });
        Some(Trend {
            of: u32::try_from(runs.len()).unwrap_or(u32::MAX),
            found_in: u32::try_from(found_in).unwrap_or(u32::MAX),
        })
    }
}

impl Projection for Kept {
    fn name(&self) -> &'static str {
        "findings-kept"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// The start of a run gives its project, a marker of the analyser the run and its time, and a
    /// finding of a detector, which is a rule and the actor, the run of its envelope under the
    /// detector, the step and the role. A finding of the diagnosis, which names no rule, is not a
    /// detector's and is left out.
    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let Some(run) = event.run else {
            return;
        };
        match &event.data {
            Data::RunStarted(started) => {
                self.projects.insert(run, started.project);
            }
            data if marks(data) => {
                self.analysed.insert(run, event.at);
            }
            Data::AnalysisFindingRecorded(finding) => {
                if let Some(Actor::Rule { rule, .. }) = &event.actor {
                    let step = finding.step.as_ref().map(|step| {
                        (
                            step.workflow.as_str().to_owned(),
                            step.step.as_str().to_owned(),
                        )
                    });
                    let key = (
                        rule.as_str().to_owned(),
                        step,
                        finding.role.as_ref().map(Role::from),
                    );
                    self.found.entry(key).or_default().insert(run);
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::id::{AgentId, NodeId, PersonId};
    use hive_store::contract::{
        MemoryStore, Reader as _, Store as _, StoreId, Writer as _, rebuild,
    };

    use super::*;
    use crate::findings::write::marker;

    fn time(second: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_900_000_000_000 + second * 1_000).expect("a time")
    }

    fn draw(n: u16) -> Draw {
        let [high, low] = n.to_be_bytes();
        Draw::given(time(i64::from(n)), [high, low, 1, 2, 3, 4, 5, 6, 7, 8])
    }

    /// The world of the test: one node and one person, and the ids it draws.
    struct World {
        node: NodeId,
        person: PersonId,
        next: u16,
    }

    impl World {
        fn new() -> Self {
            Self {
                node: draw(1).id(NodeId::new),
                person: draw(2).id(PersonId::new),
                next: 100,
            }
        }

        fn draw(&mut self) -> Draw {
            self.next += 1;
            draw(self.next)
        }

        fn id(&mut self) -> String {
            self.draw().uuid().to_string()
        }

        /// The start of a run of a project, at second 0.
        fn started(&mut self, run: RunId, project: ProjectId, n: u32) -> String {
            let (id, node, person) = (self.id(), self.node, self.person);
            format!(
                r#"{{"id":"{id}","at":"{}","node":"{node}","source":"hive","run":"{run}","agent":null,"session":null,"turn":null,"actor":{{"kind":"person","person":"{person}"}},"kind":"run.started","version":1,"data":{{"project":"{project}","name":"run-{n}","trigger":"person","parent":null,"step":null,"loop":null,"shape":{{"kind":"one_agent"}},"ticket":null,"owner":"{person}"}}}}"#,
                time(0)
            )
        }

        /// A finding of the first version of the kind in a run: of the detector `rule`, or of the
        /// diagnosis, whose agent is the envelope's, where `rule` is `None`.
        fn finding(&mut self, run: RunId, rule: Option<&str>) -> String {
            let (id, finding, node) = (self.id(), self.id(), self.node);
            let (agent, actor) = match rule {
                Some(rule) => (
                    "null".to_owned(),
                    format!(r#"{{"kind":"rule","rule":"{rule}","project":null}}"#),
                ),
                None => (
                    format!("\"{}\"", self.draw().id(AgentId::new)),
                    "null".to_owned(),
                ),
            };
            let body = |digit: char| format!("sha256:{}", digit.to_string().repeat(64));
            format!(
                r#"{{"id":"{id}","at":"{}","node":"{node}","source":"hive","run":"{run}","agent":{agent},"session":null,"turn":null,"actor":{actor},"kind":"analysis.finding_recorded","version":1,"data":{{"id":"{finding}","about":"reliability","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"{}","evidence":"{}"}}}}"#,
                time(1),
                body('a'),
                body('b')
            )
        }

        /// The marker of the analyser in a run, at a second.
        fn marker(&mut self, run: RunId, second: i64) -> String {
            let made = self.draw();
            let event = marker(
                run,
                time(second),
                self.node,
                made,
                hive_core::time::Duration::ZERO,
            )
            .expect("the marker is an event");
            serde_json::to_string(&event).expect("an event is written as JSON")
        }
    }

    /// The projection over the texts, appended in their order.
    fn kept(texts: &[String]) -> Kept {
        let mut store = MemoryStore::new(StoreId::new(draw(3)));
        let appended = store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        assert_eq!(appended.len(), texts.len());
        let counts = store.reader().counts().expect("the store in memory counts");
        assert_eq!(counts.unread, 0, "every text of the test is read");
        let mut kept = Kept::default();
        rebuild(&mut kept, &store.reader()).expect("the store in memory reads");
        kept
    }

    #[test]
    fn a_trend_counts_the_last_ten_runs_of_a_project_that_the_analyser_ran_on() {
        let mut world = World::new();
        let (here, there) = (draw(4).id(ProjectId::new), draw(5).id(ProjectId::new));
        let runs: Vec<RunId> = (10..23).map(|n| draw(n).id(RunId::new)).collect();
        let mut texts = Vec::new();
        for (n, run) in runs.iter().enumerate() {
            let project = if n == 12 { there } else { here };
            texts.push(world.started(*run, project, u32::try_from(n).expect("a few runs")));
        }
        // The analyser ran on the first eleven runs of the project, the first first, and not on
        // the twelfth or on the run of the other project.
        for (n, run) in runs.iter().take(11).enumerate() {
            texts.push(world.marker(*run, 10 + i64::try_from(n).expect("a few runs")));
        }
        // Retries in the runs 0, 4 and 10, of which the first is past the last ten, and in the
        // twelfth, which the analyser did not run on. A finding of the diagnosis in run 5, which
        // is no detector's.
        for n in [0, 4, 10, 11] {
            texts.push(world.finding(runs[n], Some("retries")));
        }
        texts.push(world.finding(runs[5], None));

        let key = |detector: &str, project| TrendKey {
            detector: detector.to_owned(),
            project,
            step: None,
            role: None,
        };
        let forward = kept(&texts);
        assert_eq!(
            forward.trend(&key("retries", here)),
            Some(Trend {
                of: 10,
                found_in: 2
            })
        );
        assert_eq!(
            forward.trend(&key("tool-failures", here)),
            Some(Trend {
                of: 10,
                found_in: 0
            })
        );
        assert_eq!(forward.trend(&key("retries", there)), None);

        let mut backward = texts.clone();
        backward.reverse();
        assert_eq!(kept(&backward), forward, "the order of the events");
    }
}
