//! The checks of the lines of a task, as the kit reads them from a log: the ticks of its lines and
//! the changes of its status, each by the time and the id of its event.

use hive_core::event::{Data, Event};
use hive_core::task::{Check, Checker, ChecklistItemId, ChecklistItemSpec, Evidence, TaskStatus};

use super::TaskOrder;

/// The ticks of one task, and the statuses that its changes gave it, in the order of the log.
#[derive(Default)]
pub(super) struct Ticks {
    ticks: Vec<(TaskOrder, ChecklistItemId, Check)>,
    statuses: Vec<(TaskOrder, TaskStatus)>,
}

impl Ticks {
    /// Takes a tick of the task or a change of it, and leaves out any other event.
    pub(super) fn take(&mut self, event: &Event) {
        let order = (event.at, event.id);
        match &event.data {
            Data::TaskItemChecked(checked) => {
                if let Ok(check) = checked.check_of(event) {
                    self.ticks.push((order, checked.item, check));
                }
            }
            Data::TaskUpdated(updated) => self.statuses.push((order, updated.status)),
            _ => {}
        }
    }

    /// The check of a line: its earliest tick of the kind that the line names, or else its earliest
    /// one, of those that came after the latest change that took the task out of `done`.
    pub(super) fn check(&self, line: &ChecklistItemSpec) -> Option<Check> {
        let mut statuses = self.statuses.clone();
        statuses.sort_by_key(|(order, _)| *order);
        let back = statuses
            .windows(2)
            .filter(|pair| pair[0].1 == TaskStatus::Done && pair[1].1 != TaskStatus::Done)
            .map(|pair| pair[1].0)
            .next_back();
        let ticks = self.ticks.iter();
        ticks
            .filter(|(order, item, _)| *item == line.id && Some(*order) > back)
            .min_by_key(|(order, _, check)| (!fits(&line.by, &check.evidence), *order))
            .map(|(_, _, check)| check.clone())
    }
}

/// Whether the evidence is of the kind that the line names.
fn fits(by: &Checker, evidence: &Evidence) -> bool {
    match evidence {
        Evidence::Agent { .. } => matches!(by, Checker::Agent {}),
        Evidence::Script { .. } => matches!(by, Checker::Script { .. }),
        Evidence::Verifier { .. } => matches!(by, Checker::Verifier { .. }),
        Evidence::Person {} => matches!(by, Checker::Person {}),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::event::{EventFields, EventId, Source, task};
    use hive_core::id::{NodeId, PersonId, RANDOM_BYTES, RunId};
    use hive_core::task::{ExitStatus, TaskId};
    use hive_core::time::{Duration, Timestamp};

    use super::*;

    fn start() -> Timestamp {
        "2026-12-07T10:00:00.000Z".parse().expect("a time")
    }

    fn time(second: u8) -> Timestamp {
        let after = Duration::from_millis(u64::from(second) * 1_000).expect("a duration");
        start().checked_add(after).expect("a time")
    }

    fn random(of: u8) -> [u8; RANDOM_BYTES] {
        [of; RANDOM_BYTES]
    }

    fn event(second: u8, actor: Option<Actor>, data: Data) -> Event {
        Event::new(EventFields {
            id: EventId::new(time(second), random(1)),
            at: time(second),
            node: NodeId::new(start(), random(2)),
            source: Source::Hive,
            run: Some(RunId::new(start(), random(3))),
            agent: None,
            session: None,
            turn: None,
            actor,
            data,
        })
        .expect("an event of a task")
    }

    fn moved(second: u8, status: TaskStatus) -> Event {
        let updated = task::Updated {
            task: TaskId::new(start(), random(4)),
            status,
            owner: None,
            checklist: None,
        };
        event(second, None, updated.into())
    }

    fn line() -> ChecklistItemSpec {
        ChecklistItemSpec {
            id: ChecklistItemId::new(start(), random(5)),
            text: BodyRef::try_from(format!("sha256:{}", "a".repeat(64))).expect("a body"),
            by: Checker::Person {},
        }
    }

    /// A tick of the line at a second: the person's, or the end of a script, which it does not name.
    fn ticked(second: u8, by_person: bool) -> Event {
        let person = PersonId::new(start(), random(6));
        let (actor, evidence) = if by_person {
            (Some(Actor::Person { person }), Evidence::Person {})
        } else {
            let script = Evidence::Script {
                exit: ExitStatus::Code { code: 0 },
                took: Duration::from_millis(1).expect("a duration"),
                output: None,
            };
            (None, script)
        };
        let checked = task::ItemChecked {
            task: TaskId::new(start(), random(4)),
            item: line().id,
            evidence,
        };
        event(second, actor, checked.into())
    }

    /// The first fitting tick stands, whatever the order of the lines of the log, a tick of another
    /// kind only where there is no better one, and none from before a way back from `done`.
    #[test]
    fn a_line_holds_the_tick_that_counts_now() {
        let holds = |events: &[Event]| {
            let mut ticks = Ticks::default();
            events.iter().for_each(|event| ticks.take(event));
            ticks.check(&line()).map(|check| check.at)
        };
        let (wrong, second, first) = (ticked(1, false), ticked(3, true), ticked(2, true));
        assert_eq!(holds(&[]), None);
        assert_eq!(holds(std::slice::from_ref(&wrong)), Some(time(1)));
        let mut log = vec![wrong, second, first];
        assert_eq!(holds(&log), Some(time(2)));
        log.push(moved(5, TaskStatus::Doing));
        log.push(moved(4, TaskStatus::InReview));
        assert_eq!(holds(&log), Some(time(2)), "a way back from review");
        log.push(moved(6, TaskStatus::Done));
        assert_eq!(holds(&log), Some(time(2)));
        log.insert(0, moved(7, TaskStatus::Doing));
        assert_eq!(
            holds(&log),
            None,
            "a way back from `done`, which the log holds first"
        );
        log.push(ticked(8, true));
        assert_eq!(holds(&log), Some(time(8)));
    }
}
