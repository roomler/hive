//! A title given wrongly is put right, and so is a tick.

use hive_core::task::{Check, CheckFields, Checker, Task, TaskStatus};

use super::moved;
use super::world::{self, World, body, line, line_id, now, passed, person_tick};
use crate::tasks::*;

/// The head of the run gives a task another title, a worker does not, and over a title of the person
/// only the person gives one.
#[test]
fn a_title_is_changed_by_whoever_gives_the_work() {
    let world = World::new();
    let mut held = world.task(Some(&world.developer), Vec::new());
    let coordinator = Asker::Agent(&world.coordinator);
    let person = Asker::Person(world.person);
    assert_eq!(
        retitle(&held, &Asker::Agent(&world.developer), body(2), now()),
        Err(Refusal::TitleOfLead)
    );
    assert_eq!(retitle(&held, &coordinator, body(1), now()), Ok(None));
    world::retitled(&mut held, &coordinator, body(2), now()).unwrap();
    world::retitled(&mut held, &person, body(3), now()).unwrap();
    assert_eq!(
        retitle(&held, &coordinator, body(2), now()),
        Err(Refusal::TitleOfPerson)
    );
    assert_eq!(held.task.title, Some(body(3)));
}

/// The person takes back any tick, whoever gave it, and nobody else takes back one. The line is open
/// again and is ticked as before. A closed task is taken up again first.
#[test]
fn the_person_alone_takes_a_tick_back() {
    let world = World::new();
    let lines = vec![
        line(1, Checker::Script { command: body(9) }),
        line(3, Checker::Person {}),
    ];
    let mut held = world.task(Some(&world.developer), lines);
    let person = Asker::Person(world.person);
    assert_eq!(
        untick(&held, &person, line_id(1), now()),
        Err(Refusal::NotChecked)
    );
    world::ended(&mut held, 1, passed(9)).unwrap();
    world::ticked(&mut held, &person, 3, person_tick()).unwrap();
    for agent in world.agents() {
        assert_eq!(
            untick(&held, &Asker::Agent(agent), line_id(1), now()),
            Err(Refusal::UntickOfPerson)
        );
    }
    world::unticked(&mut held, &person, 1, now()).unwrap();
    assert_eq!(held.task.progress(), (1, 2));
    assert!(super::change(&held, &person, &moved(TaskStatus::Done)).is_err());
    world::ended(&mut held, 1, passed(9)).unwrap();
    for closed in [TaskStatus::Done, TaskStatus::Dropped] {
        let mut held = held.clone();
        world::changed(&mut held, &person, &moved(closed)).unwrap();
        assert_eq!(
            untick(&held, &person, line_id(3), now()),
            Err(Refusal::Closed),
            "{closed:?}"
        );
    }
}

/// A line that holds a tick of another kind than it names is open, so there is no tick to take back.
#[test]
fn a_tick_that_does_not_count_is_not_taken_back() {
    let world = World::new();
    let mut held = world.task(Some(&world.developer), vec![line(1, Checker::Agent {})]);
    let person = Asker::Person(world.person);
    let mut fields = held.task.clone().into_fields();
    let check = CheckFields {
        at: now(),
        by: Some(person.actor()),
        evidence: person_tick(),
    };
    fields.checklist[0].check = Some(Check::new(check).unwrap());
    held.task = Task::new(fields).unwrap();
    held.ticks.insert(line_id(1), world::event_id(now()));
    assert_eq!(held.open().count(), 1);
    assert_eq!(
        untick(&held, &person, line_id(1), now()),
        Err(Refusal::NotChecked)
    );
}

/// A verifier and a script that judged the work before the person took a tick back do not tick the line
/// again with that judgement, and one that judged it since does. A line beside it is not touched by that.
#[test]
fn a_judgement_of_before_a_tick_was_taken_back_ticks_nothing() {
    let world = World::new();
    let lines = vec![
        line(1, world::verifier()),
        line(2, Checker::Script { command: body(9) }),
        line(3, world::verifier()),
    ];
    let mut held = world.task(Some(&world.developer), lines);
    let judged = held.written_at;
    let person = Asker::Person(world.person);
    let (one, other) = (
        Asker::Agent(&world.reviewer),
        Asker::Agent(&world.second_reviewer),
    );
    let review = world::review();
    world::ticked(&mut held, &one, 1, review.clone()).unwrap();
    world::ended(&mut held, 2, passed(9)).unwrap();
    world::unticked(&mut held, &person, 1, now()).unwrap();
    world::unticked(&mut held, &person, 2, now()).unwrap();
    for asker in [&one, &other] {
        let late = world::ticked_at(&mut held, asker, (1, review.clone(), judged), now());
        assert_eq!(late, Err(Refusal::JudgedBefore));
    }
    for ran in [passed(9), world::failed(9)] {
        let late = world::ended_at(&mut held, 2, Ran { judged, ..ran }, now());
        assert_eq!(late, Err(Refusal::JudgedBefore));
    }
    world::ticked_at(&mut held, &one, (3, review.clone(), judged), now()).unwrap();
    world::ticked(&mut held, &other, 1, review).unwrap();
    world::ended(&mut held, 2, passed(9)).unwrap();
    assert_eq!(held.task.progress(), (3, 3));
}
