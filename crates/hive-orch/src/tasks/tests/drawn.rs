//! What holds after any row of commands, whoever sends them. The oracle reads the fields of the
//! record alone, and none of the helpers of the module. Each command comes at a time of its own, often
//! the same as the one before it or an earlier one, and the order is that of the row all the same.

use hive_core::actor::Actor;
use hive_core::strategy::config;
use hive_core::task::{Check, Checker, ChecklistItem, Evidence, TaskStatus};
use hive_core::time::Timestamp;
use proptest::prelude::*;
use proptest::strategy::ValueTree;

use super::world::{self, World, Wrote, line, line_id};
use crate::tasks::*;

/// A command, by the numbers of what it names.
#[derive(Clone, Debug)]
enum Command {
    Change {
        asker: usize,
        status: Option<TaskStatus>,
        /// 0 leaves the owner, 1 takes it away, and the rest name an agent.
        owner: usize,
        /// The lines taken out, one bit each, and the lines put in.
        lines: Option<(u8, Vec<(u8, usize)>)>,
    },
    Tick {
        asker: usize,
        line: u8,
        evidence: usize,
        late: bool,
    },
    Script {
        line: u8,
        command: u8,
        passes: bool,
        late: bool,
    },
    Retitle {
        asker: usize,
        title: u8,
    },
    Untick {
        asker: usize,
        line: u8,
    },
}

const LINES: u8 = 6;

fn status() -> impl Strategy<Value = TaskStatus> {
    prop_oneof![
        1 => Just(TaskStatus::Todo),
        1 => Just(TaskStatus::Doing),
        1 => Just(TaskStatus::Blocked),
        2 => Just(TaskStatus::InReview),
        4 => Just(TaskStatus::Done),
        1 => Just(TaskStatus::Dropped),
    ]
}

fn command() -> impl Strategy<Value = Command> {
    let added = proptest::collection::vec((1..=LINES, 0..5_usize), 0..3);
    // Most lists take nothing out, so that lines live long enough to be ticked.
    let taken = prop_oneof![3 => Just(0_u8), 1 => any::<u8>()];
    let lines = proptest::option::weighted(0.15, (taken, added));
    // Half of the ticks come from anybody with any evidence. The other half fit a kind of line: the
    // person, the owner or a verifier, each with evidence of their own, so that lines are ticked.
    let by = prop_oneof![
        5 => (0..9_usize, 0..4_usize),
        3 => Just((0, 3)),
        1 => Just((2, 0)),
        1 => Just((4, 2)),
    ];
    let ticked = prop_oneof![1..=LINES, 1..=2_u8];
    // Some judged the task as it was made, and tick now.
    let late = proptest::bool::weighted(0.2);
    // The person, the six agents of the run, one of another run, and one that ended. Half of the
    // changes are of the two who lead, so that tasks are closed and taken up again.
    let changer = prop_oneof![0..9_usize, 0..2_usize];
    prop_oneof![
        3 => (changer, proptest::option::of(status()), 0..12_usize, lines).prop_map(
            |(asker, status, owner, lines)| Command::Change { asker, status, owner, lines }
        ),
        5 => (by, ticked, late).prop_map(
            |((asker, evidence), line, late)| Command::Tick { asker, line, evidence, late }
        ),
        2 => (1..=LINES, 8..=9_u8, any::<bool>(), late).prop_map(
            |(line, command, passes, late)| Command::Script { line, command, passes, late }
        ),
        1 => (0..9_usize, 1..4_u8).prop_map(|(asker, title)| Command::Retitle { asker, title }),
        1 => (0..3_usize, 1..=2_u8).prop_map(|(asker, line)| Command::Untick { asker, line }),
    ]
}

fn checker(kind: usize) -> Checker {
    match kind {
        0 => Checker::Agent {},
        1 => world::verifier(),
        2 | 3 => Checker::Person {},
        _ => Checker::Script {
            command: world::body(9),
        },
    }
}

fn asker(world: &World, number: usize) -> Asker<'_> {
    match number {
        0 => Asker::Person(world.person),
        7 => Asker::Agent(&world.stranger),
        8 => Asker::Agent(&world.ended),
        _ => Asker::Agent(world.agents()[number - 1]),
    }
}

/// A time of a clock that goes on, stands still or is set back, by a few milliseconds.
fn clock(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(world::now().unix_millis() + millis).unwrap()
}

/// Sends a command to the task, and gives who sent it, `None` for the end of a script, and the
/// event that was written, where one was.
fn send<'a>(
    world: &'a World,
    held: &mut Held,
    command: &Command,
    clock: Timestamp,
) -> (Option<Asker<'a>>, Option<Wrote>) {
    match command {
        Command::Change {
            asker: number,
            status,
            owner,
            lines,
        } => {
            let asker = asker(world, *number);
            let checklist = lines.as_ref().map(|(taken, added)| {
                let stays = held.task.checklist.iter().enumerate();
                let stays = stays
                    .filter(|(place, _)| taken & (1 << place) == 0)
                    .map(|(_, line)| Line::Stays(line.id));
                let added = (added.iter()).map(|(id, by)| Line::New(line(*id, checker(*by))));
                stays.chain(added).collect()
            });
            let owner = match owner {
                1 => Give::Nobody,
                2..=7 => Give::To(world.agents()[owner - 2]),
                _ => Give::Stays,
            };
            let asked = Change {
                status: *status,
                owner,
                checklist,
            };
            let wrote = world::changed_at(held, &asker, &asked, clock);
            (Some(asker), wrote.ok().flatten())
        }
        Command::Tick {
            asker: number,
            line,
            evidence,
            late,
        } => {
            let asker = asker(world, *number);
            let evidence = world::evidence()[*evidence].clone();
            let judged = if *late { world::now() } else { held.written_at };
            let wrote = world::ticked_at(held, &asker, (*line, evidence, judged), clock);
            (Some(asker), wrote.ok().flatten())
        }
        Command::Retitle {
            asker: number,
            title,
        } => {
            let asker = asker(world, *number);
            let wrote = world::retitled(held, &asker, world::body(*title), clock);
            (Some(asker), wrote.ok().flatten())
        }
        Command::Untick {
            asker: number,
            line,
        } => {
            let asker = asker(world, *number);
            let wrote = world::unticked(held, &asker, *line, clock);
            (Some(asker), wrote.ok().flatten())
        }
        Command::Script {
            line,
            command,
            passes,
            late,
        } => {
            let judged = if *late { world::now() } else { held.written_at };
            let ran = if *passes {
                world::passed(*command)
            } else {
                world::failed(*command)
            };
            let ran = Ran { judged, ..ran };
            (
                None,
                world::ended_at(held, *line, ran, clock).ok().flatten(),
            )
        }
    }
}

/// Whether a check is by the one that the line names, read from the check alone.
fn fits(world: &World, line: &ChecklistItem, check: &Check) -> bool {
    match (&line.by, &check.evidence, &check.by) {
        (Checker::Agent {}, Evidence::Agent { .. }, Some(Actor::Agent { .. }))
        | (Checker::Script { .. }, Evidence::Script { .. }, None)
        | (Checker::Person {}, Evidence::Person {}, Some(Actor::Person { .. })) => true,
        (Checker::Verifier { .. }, Evidence::Verifier { .. }, Some(Actor::Agent { agent })) => {
            [world.reviewer.id, world.second_reviewer.id].contains(agent)
        }
        _ => false,
    }
}

/// The lines of the person: theirs to tick, or written by them.
fn of_person(held: &Held) -> Vec<&ChecklistItem> {
    let wrote =
        |line: &ChecklistItem| matches!(held.lines.get(&line.id), Some(Some(Actor::Person { .. })));
    let lines = held.task.checklist.iter();
    lines
        .filter(|line| line.by == Checker::Person {} || wrote(line))
        .collect()
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_row_of_commands_gets_round_who_ticks_a_line(
        first in proptest::collection::vec(0..5_usize, 0..4),
        commands in proptest::collection::vec((command(), -3..9_i64), 1..40),
    ) {
        let world = World::new();
        let checklist: Vec<_> = (1..)
            .zip(first)
            .map(|(id, by)| line(id, checker(by)))
            .collect();
        let mut held = world.task(Some(&world.developer), checklist.clone());
        let made = world.made(Some(&world.developer), checklist);
        let coordinator = Asker::Agent(&world.coordinator).actor();
        let mut log: Vec<Wrote> = vec![(world::now(), Some(coordinator), made.into())];
        for (command, millis) in &commands {
            let before = held.clone();
            let (asker, wrote) = send(&world, &mut held, command, clock(*millis));
            if wrote.is_none() {
                prop_assert_eq!(&before, &held, "what is refused changes nothing");
            }
            let late = matches!(command, Command::Tick { late, .. } | Command::Script { late, .. } if *late);
            prop_assert!(
                !late || wrote.is_none() || before.reopened_at.is_none(),
                "what was judged before the way back from done ticks nothing"
            );
            let of_taken = match command {
                Command::Tick { line, .. } | Command::Script { line, .. } => {
                    before.taken.contains_key(&line_id(*line))
                }
                _ => false,
            };
            prop_assert!(
                !late || wrote.is_none() || !of_taken,
                "what was judged before the person took a tick back does not tick the line again"
            );
            let (wrote, event) = (wrote.is_some(), wrote);
            log.extend(event);
            let by_person = matches!(asker, Some(Asker::Person(_)));
            prop_assert!(
                by_person
                    || held.task.title == before.task.title
                    || !matches!(before.titled_by, Some(Actor::Person { .. })),
                "a title of the person is changed by the person alone"
            );

            prop_assert_eq!(held.task.contradictions(), []);
            let reopened = before.task.status == TaskStatus::Done
                && held.task.status != TaskStatus::Done;
            for line in &held.task.checklist {
                if let Some(check) = &line.check {
                    prop_assert!(fits(&world, line, check), "{:?} by {:?}", line, asker);
                }
                let earlier = before.task.checklist.iter().find(|old| old.id == line.id);
                if let Some(earlier) = earlier {
                    prop_assert_eq!(earlier.spec(), line.spec(), "a line keeps its words");
                    let taken_back = by_person
                        && matches!(command, Command::Untick { line: of, .. } if line_id(*of) == line.id);
                    prop_assert!(
                        if reopened || (taken_back && wrote) {
                            line.check.is_none()
                        } else {
                            earlier.check.is_none() || earlier.check == line.check
                        },
                        "a tick stays until the person takes it back or a done task is taken up again"
                    );
                } else {
                    prop_assert!(!before.lines.contains_key(&line.id), "an id is used once");
                    prop_assert!(line.check.is_none(), "a new line is open");
                }
            }
            if !by_person {
                let after = of_person(&held);
                for line in of_person(&before) {
                    let stays = after.iter().any(|now| {
                        now.id == line.id
                            && (reopened || now.check == line.check || line.check.is_none())
                    });
                    prop_assert!(stays, "{:?} moved {:?}", asker, line);
                }
                let closes = [TaskStatus::Done, TaskStatus::Dropped].contains(&held.task.status)
                    && held.task.status != before.task.status;
                // A task that was done had no line open, so its ticks of before are asked.
                let asked = if reopened { of_person(&before) } else { after };
                prop_assert!(
                    !closes || asked.iter().all(|line| line.check.is_some()),
                    "{:?} closed the task with a line of the person open",
                    asker
                );
            }
            let outside = |agent: &hive_core::spine::Agent| agent.run != world.run || agent.end.is_some();
            if matches!(asker, Some(Asker::Agent(agent)) if outside(agent)) {
                prop_assert_eq!(&before, &held, "an agent of another run, or one that ended, changes nothing");
            }
            let open = held.open().count();
            prop_assert_eq!(held.task.progress().0 + open, held.task.checklist.len());
        }
        prop_assert_eq!(world.projected(log), Some(held), "the log gives the same task");
    }
}

/// The rows that the property draws reach what it is about: a task done with a line of the person
/// that the person ticked, a dropped one, and one that was done, was taken up again and had a line
/// ticked anew. So the property does not pass by refusing all.
#[test]
fn the_rows_drawn_reach_a_closed_task() {
    let world = World::new();
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let rows = proptest::collection::vec(command(), 1..40);
    let (mut done, mut dropped, mut ticked, mut anew) = (0, 0, 0, 0);
    for _ in 0..400 {
        let commands = rows.new_tree(&mut runner).unwrap().current();
        let person = line(1, Checker::Person {});
        let mut held = world.task(Some(&world.developer), vec![person]);
        let mut reopened = false;
        for command in &commands {
            let was = held.task.status;
            send(&world, &mut held, command, world::now());
            reopened |= was == TaskStatus::Done && held.task.status != was;
        }
        anew += usize::from(reopened && held.task.progress().0 > 0);
        let first = held
            .task
            .checklist
            .iter()
            .find(|line| line.id == line_id(1));
        ticked += usize::from(first.is_some_and(|line| line.check.is_some()));
        done += usize::from(held.task.status == TaskStatus::Done && first.is_some());
        dropped += usize::from(held.task.status == TaskStatus::Dropped);
    }
    assert!(
        done > 5 && dropped > 5 && ticked > 20 && anew > 5,
        "of 400 rows {done} end done with the person's line, {dropped} dropped, {ticked} ticked, {anew} taken up again and ticked anew"
    );
}
