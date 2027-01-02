//! The tests of the rules of a task: each cell of the table of the module, and what holds after
//! any row of commands.

mod correct;
mod drawn;
mod world;

use hive_core::id::ExternalId;
use hive_core::task::{Checker, Evidence, TaskError, TaskFields, TaskStatus};

use super::*;
use world::{World, body, change, line, line_id, passed, person_tick, review, tick};

/// The task of the page: a script's line, a verifier's and the person's, owned by a developer.
fn sketch(world: &World) -> Held {
    let checklist = vec![
        line(1, Checker::Script { command: body(9) }),
        line(2, world::verifier()),
        line(3, Checker::Person {}),
    ];
    world.task(Some(&world.developer), checklist)
}

fn moved(status: TaskStatus) -> Change<'static> {
    Change {
        status: Some(status),
        ..Change::default()
    }
}

/// The sketch of the page: the script ticks its line with how long it took, the verifier ticks
/// its own, the person's stays open, and the task stays in review whoever closes it. The person's
/// tick lets the coordinator close it.
#[test]
fn the_sketch_of_the_page_stays_in_review_until_the_person_ticks() {
    let world = World::new();
    let mut held = sketch(&world);
    assert_eq!(held.task.status, TaskStatus::Todo, "a task made is `todo`");
    assert_eq!(
        waits(&held),
        Waits::default(),
        "a task to do waits for nothing"
    );
    let developer = Asker::Agent(&world.developer);
    let coordinator = Asker::Agent(&world.coordinator);
    let person = Asker::Person(world.person);
    world::changed(&mut held, &developer, &moved(TaskStatus::Doing)).unwrap();
    world::changed(&mut held, &developer, &moved(TaskStatus::InReview)).unwrap();
    let asked = waits(&held);
    assert_eq!(asked.scripts, [(line_id(1), body(9))]);
    assert_eq!(asked.verifiers.len(), 1);
    assert_eq!(asked.person, [], "the person is asked last");

    world::ended(&mut held, 1, passed(9)).unwrap();
    world::ticked(&mut held, &Asker::Agent(&world.reviewer), 2, review()).unwrap();
    assert_eq!(held.task.progress(), (2, 3));
    let script = held.task.checklist[0].check.clone().unwrap();
    assert_eq!(script.by, None, "a script's tick names no actor");
    assert!(
        matches!(&script.evidence, Evidence::Script { took, output: Some(_), .. } if took.as_millis() == 1_200),
        "a script's tick says how long it took and what it printed: {script:?}"
    );
    assert_eq!(waits(&held).person, [line_id(3)]);

    for asker in [&developer, &coordinator, &person] {
        assert_eq!(
            change(&held, asker, &moved(TaskStatus::Done)),
            Err(Refusal::WaitsForPerson(vec![line_id(3)])),
            "a task with an open line of the person is not done, whoever asks"
        );
    }
    assert_eq!(held.task.status, TaskStatus::InReview);
    world::ticked(&mut held, &person, 3, person_tick()).unwrap();
    assert_eq!(waits(&held), Waits::default());
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Done)).unwrap();
    assert_eq!(held.task.contradictions(), []);
}

/// Every way round the person's line that an agent has is refused: a tick of any evidence, the
/// line taken out, the line written anew under its id, and the task dropped.
#[test]
fn no_agent_gets_round_a_line_of_the_person() {
    let world = World::new();
    let held = sketch(&world);
    for agent in world.agents() {
        let asker = Asker::Agent(agent);
        for evidence in world::evidence() {
            assert_eq!(
                tick(&held, &asker, line_id(3), evidence, world::now()),
                Err(Refusal::OfPerson)
            );
        }
        let without = Change {
            checklist: Some(vec![Line::Stays(line_id(1)), Line::Stays(line_id(2))]),
            ..Change::default()
        };
        let rewritten = Change {
            checklist: Some(vec![
                Line::Stays(line_id(1)),
                Line::Stays(line_id(2)),
                Line::New(line(3, Checker::Agent {})),
            ]),
            ..Change::default()
        };
        assert!(change(&held, &asker, &without).is_err());
        assert!(change(&held, &asker, &rewritten).is_err());
        assert!(change(&held, &asker, &moved(TaskStatus::Dropped)).is_err());
    }
    let coordinator = Asker::Agent(&world.coordinator);
    let without = Change {
        checklist: Some(vec![Line::Stays(line_id(1))]),
        ..Change::default()
    };
    // The verifier's line may go, and the person's is the one that is named.
    assert_eq!(
        change(&held, &coordinator, &without),
        Err(Refusal::TakesOutOfPerson(line_id(3)))
    );
    assert_eq!(
        change(&held, &coordinator, &moved(TaskStatus::Dropped)),
        Err(Refusal::DropsOverPerson(vec![line_id(3)]))
    );
    let person = Asker::Person(world.person);
    assert!(change(&held, &person, &without).is_ok());
    assert!(change(&held, &person, &moved(TaskStatus::Dropped)).is_ok());
}

/// A line that the person ticked is not taken out by an agent either: the record of what the
/// person decided stays.
#[test]
fn a_ticked_line_of_the_person_stays() {
    let world = World::new();
    let mut held = world.task(None, vec![line(3, Checker::Person {})]);
    world::ticked(&mut held, &Asker::Person(world.person), 3, person_tick()).unwrap();
    let empty = Change {
        checklist: Some(Vec::new()),
        ..Change::default()
    };
    assert_eq!(
        change(&held, &Asker::Agent(&world.coordinator), &empty),
        Err(Refusal::TakesOutOfPerson(line_id(3)))
    );
}

/// A line that the person wrote for a script is theirs as well: the head neither takes it out nor
/// drops the task over it, nor takes up a task that the person dropped over it.
#[test]
fn a_line_that_the_person_wrote_is_theirs() {
    let world = World::new();
    let coordinator = Asker::Agent(&world.coordinator);
    let person = Asker::Person(world.person);
    let mut held = world.task(None, vec![line(1, Checker::Agent {})]);
    let lines = |checklist| Change {
        checklist: Some(checklist),
        ..Change::default()
    };
    let more = lines(vec![
        Line::Stays(line_id(1)),
        Line::New(line(2, Checker::Script { command: body(9) })),
    ]);
    world::changed(&mut held, &person, &more).unwrap();
    assert_eq!(
        change(&held, &coordinator, &lines(Vec::new())),
        Err(Refusal::TakesOutOfPerson(line_id(2)))
    );
    let own = lines(vec![Line::Stays(line_id(2))]);
    assert!(
        change(&held, &coordinator, &own).is_ok(),
        "its own line goes"
    );
    let over = Err(Refusal::DropsOverPerson(vec![line_id(2)]));
    let dropped = moved(TaskStatus::Dropped);
    assert_eq!(change(&held, &coordinator, &dropped), over);
    world::changed(&mut held, &person, &dropped).unwrap();
    assert_eq!(change(&held, &coordinator, &moved(TaskStatus::Todo)), over);
    assert!(change(&held, &person, &moved(TaskStatus::Todo)).is_ok());
}

/// A worker takes up its own task again neither once it is done nor once it was dropped. The head
/// does.
#[test]
fn a_worker_leaves_a_closed_task() {
    let world = World::new();
    let mut held = world.task(Some(&world.developer), Vec::new());
    let developer = Asker::Agent(&world.developer);
    for status in [TaskStatus::Doing, TaskStatus::InReview, TaskStatus::Done] {
        world::changed(&mut held, &developer, &moved(status)).unwrap();
    }
    let coordinator = Asker::Agent(&world.coordinator);
    let again = moved(TaskStatus::Doing);
    assert_eq!(change(&held, &developer, &again), Err(Refusal::Closes));
    assert!(change(&held, &coordinator, &again).is_ok());
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Dropped)).unwrap();
    assert_eq!(change(&held, &developer, &again), Err(Refusal::Closes));
    assert!(change(&held, &coordinator, &again).is_ok());
}

/// A task that was done and is taken up again needs each tick anew, whoever gave it: those from
/// before judged the work as it stood then. A way back from review leaves them.
#[test]
fn a_task_taken_up_again_is_ticked_anew() {
    let world = World::new();
    let mut held = sketch(&world);
    let coordinator = Asker::Agent(&world.coordinator);
    let person = Asker::Person(world.person);
    let reviewer = Asker::Agent(&world.reviewer);
    let round = |held: &mut Held| {
        world::changed(held, &coordinator, &moved(TaskStatus::InReview)).unwrap();
        world::ended(held, 1, passed(9)).unwrap();
        world::ticked(held, &reviewer, 2, review()).unwrap();
        world::changed(held, &coordinator, &moved(TaskStatus::Doing)).unwrap();
        assert_eq!(held.task.progress(), (2, 3), "the work goes on");
        world::changed(held, &coordinator, &moved(TaskStatus::InReview)).unwrap();
        world::ticked(held, &person, 3, person_tick()).unwrap();
        world::changed(held, &coordinator, &moved(TaskStatus::Done)).unwrap();
    };
    round(&mut held);
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Doing)).unwrap();
    assert_eq!(held.task.progress(), (0, 3));
    assert_eq!(
        change(&held, &person, &moved(TaskStatus::Done)),
        Err(Refusal::WaitsForPerson(vec![line_id(3)]))
    );
    round(&mut held);
    assert_eq!(held.task.progress(), (3, 3));
}

/// What was judged before a task was taken back from done ticks nothing after it: a review that was
/// read before, a script that started before, and a yes of the person to the work as it was. A way
/// back from review is none, so a review of before it still ticks.
#[test]
fn what_was_judged_before_the_way_back_from_done_ticks_nothing() {
    let world = World::new();
    let coordinator = Asker::Agent(&world.coordinator);
    let mut held = sketch(&world);
    world::changed(&mut held, &coordinator, &moved(TaskStatus::InReview)).unwrap();
    let judged = held.written_at;
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Doing)).unwrap();
    let reviewer = Asker::Agent(&world.reviewer);
    let person = Asker::Person(world.person);
    let give = |held: &mut Held, judged| {
        let ran = Ran {
            judged,
            ..passed(9)
        };
        [
            world::ended_at(held, 1, ran, world::now()),
            world::ticked_at(held, &reviewer, (2, review(), judged), world::now()),
            world::ticked_at(held, &person, (3, person_tick(), judged), world::now()),
        ]
        .map(|wrote| wrote.err())
    };
    assert_eq!(give(&mut held, judged), [None, None, None]);
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Done)).unwrap();
    let judged = held.written_at;
    world::changed(&mut held, &coordinator, &moved(TaskStatus::Doing)).unwrap();
    let before = held.clone();
    let refused = || Some(Refusal::JudgedBefore);
    assert_eq!(give(&mut held, judged), [refused(), refused(), refused()]);
    assert_eq!(held, before);
    let failed = Ran {
        judged,
        ..world::failed(9)
    };
    assert_eq!(
        world::ended_at(&mut held, 1, failed, world::now()),
        Err(Refusal::JudgedBefore),
        "nor is its failure one of the work as it stands"
    );
    let reopened = held.written_at;
    assert_eq!(give(&mut held, reopened), [None, None, None]);
}

/// The head of a run is started by no agent and by no template: an agent that a template started
/// leads nothing.
#[test]
fn an_agent_of_a_template_leads_no_run() {
    let world = World::new();
    let held = world.task(None, Vec::new());
    let doing = moved(TaskStatus::Doing);
    let head = &world.coordinator;
    assert!(change(&held, &Asker::Agent(head), &moved(TaskStatus::Dropped)).is_ok());
    let of_template = world.of_template();
    for asked in [&doing, &moved(TaskStatus::Dropped)] {
        assert_eq!(
            change(&held, &Asker::Agent(&of_template), asked),
            Err(Refusal::NotYours)
        );
    }
}

/// The change that is judged last is the latest of the log: a change is written later than the one
/// before it, also where the clock stands still or was set back.
#[test]
fn a_change_is_written_after_the_one_before_it() {
    let world = World::new();
    let mut held = world.task(Some(&world.developer), Vec::new());
    let developer = Asker::Agent(&world.developer);
    let doing = moved(TaskStatus::Doing);
    let at = |held: &Held, clock: &str| {
        let clock = clock.parse().unwrap();
        let changed = crate::tasks::change(held, &developer, &doing, clock).unwrap();
        changed.unwrap().0.to_string()
    };
    assert_eq!(
        at(&held, "2026-12-07T10:00:00.000Z"),
        "2026-12-07T10:00:00.001Z"
    );
    assert_eq!(
        at(&held, "2026-12-07T09:00:00.000Z"),
        "2026-12-07T10:00:00.001Z"
    );
    assert_eq!(
        at(&held, "2026-12-07T10:00:07.000Z"),
        "2026-12-07T10:00:07.000Z"
    );
    world::changed(&mut held, &developer, &doing).unwrap();
    assert_eq!(held.written_at.to_string(), "2026-12-07T10:00:00.001Z");
}

/// An agent that ended does nothing more, and a checklist has a bound.
#[test]
fn an_ended_agent_and_a_long_checklist_are_refused() {
    let world = World::new();
    let ended = Asker::Agent(&world.ended);
    let new = |lines: u8| New {
        title: body(1),
        description: None,
        owner: None,
        checklist: (1..=lines).map(|n| line(n, Checker::Agent {})).collect(),
        ticket: None,
    };
    let id = world.task_id();
    assert_eq!(create(&ended, world.run, id, new(0)), Err(Refusal::Ended));
    let mut held = world.task(None, vec![line(2, world::verifier())]);
    held.task = Task::new(TaskFields {
        owner: Some(world.ended.id),
        ..held.task.into_fields()
    })
    .unwrap();
    assert_eq!(
        change(&held, &ended, &moved(TaskStatus::Doing)),
        Err(Refusal::Ended)
    );
    let ticked = tick(&held, &ended, line_id(2), review(), world::now());
    assert_eq!(ticked, Err(Refusal::Ended));

    let person = Asker::Person(world.person);
    let most = u8::try_from(LINES_MOST).unwrap();
    assert!(create(&person, world.run, id, new(most)).is_ok());
    assert_eq!(
        create(&person, world.run, id, new(most + 1)),
        Err(Refusal::TooManyLines)
    );
    let many = Change {
        checklist: Some(
            (3..=most + 3)
                .map(|n| Line::New(line(n, Checker::Agent {})))
                .collect(),
        ),
        ..Change::default()
    };
    assert_eq!(change(&held, &person, &many), Err(Refusal::TooManyLines));
}

/// A worker makes tasks for itself, moves its own and adds to it. All else is the head's.
#[test]
fn a_worker_keeps_to_its_own_task() {
    let world = World::new();
    let developer = Asker::Agent(&world.developer);
    let new = |owner| New {
        title: body(1),
        description: None,
        owner,
        checklist: vec![line(1, Checker::Agent {})],
        ticket: None,
    };
    let id = world.task_id();
    for (owner, made) in [
        (Some(&world.developer), true),
        (Some(&world.other), false),
        (None, false),
    ] {
        assert_eq!(
            create(&developer, world.run, id, new(owner)).is_ok(),
            made,
            "a worker makes a task for itself alone"
        );
        for lead in [
            Asker::Agent(&world.coordinator),
            Asker::Person(world.person),
        ] {
            assert!(create(&lead, world.run, id, new(owner)).is_ok());
        }
    }
    let held = world.task(Some(&world.developer), vec![line(1, Checker::Agent {})]);
    let other = Asker::Agent(&world.other);
    assert_eq!(
        change(&held, &other, &moved(TaskStatus::Doing)),
        Err(Refusal::NotYours)
    );
    let give = |owner| Change {
        owner,
        ..Change::default()
    };
    for owner in [Give::Nobody, Give::To(&world.other)] {
        assert_eq!(
            change(&held, &developer, &give(owner)),
            Err(Refusal::ForOthers)
        );
        assert!(change(&held, &Asker::Agent(&world.coordinator), &give(owner)).is_ok());
    }
    assert_eq!(
        change(&held, &developer, &give(Give::To(&world.developer))),
        Ok(None)
    );
    assert_eq!(
        change(&held, &developer, &moved(TaskStatus::Dropped)),
        Err(Refusal::Closes)
    );
    let lines = |checklist| Change {
        checklist: Some(checklist),
        ..Change::default()
    };
    let more = lines(vec![
        Line::Stays(line_id(1)),
        Line::New(line(2, Checker::Person {})),
    ]);
    assert!(change(&held, &developer, &more).is_ok());
    assert_eq!(
        change(&held, &developer, &lines(Vec::new())),
        Err(Refusal::TakesOut(line_id(1)))
    );
}

/// A line that went leaves its id behind, so its tick never comes back for other words.
#[test]
fn an_id_of_a_line_is_used_once() {
    let world = World::new();
    let coordinator = Asker::Agent(&world.coordinator);
    let mut held = world.task(None, vec![line(1, Checker::Script { command: body(9) })]);
    world::ended(&mut held, 1, passed(9)).unwrap();
    let lines = |checklist| Change {
        checklist: Some(checklist),
        ..Change::default()
    };
    world::changed(&mut held, &coordinator, &lines(Vec::new())).unwrap();
    for other in [Checker::Script { command: body(8) }, Checker::Person {}] {
        assert_eq!(
            change(&held, &coordinator, &lines(vec![Line::New(line(1, other))])),
            Err(Refusal::UsedLine(line_id(1)))
        );
    }
    assert_eq!(
        change(&held, &coordinator, &lines(vec![Line::Stays(line_id(1))])),
        Err(Refusal::NoLine(line_id(1)))
    );
    let twice = lines(vec![
        Line::New(line(2, Checker::Agent {})),
        Line::New(line(2, Checker::Agent {})),
    ]);
    assert_eq!(
        change(&held, &coordinator, &twice),
        Err(Refusal::Rule(TaskError::DuplicateItem))
    );
}

/// A verifier has the role as Hive gave it and never owned the task. The name of a role that a
/// harness reported for its own worker is none.
#[test]
fn a_verifier_has_the_role_and_did_not_do_the_work() {
    let world = World::new();
    let mut held = world.task(Some(&world.reviewer), vec![line(2, world::verifier())]);
    let by = |held: &Held, agent| {
        tick(
            held,
            &Asker::Agent(agent),
            line_id(2),
            review(),
            world::now(),
        )
    };
    let role = || Err(Refusal::OfRole("reviewer".parse().unwrap()));
    assert_eq!(by(&held, &world.reviewer), Err(Refusal::DidTheWork));
    let give = Change {
        owner: Give::To(&world.developer),
        ..Change::default()
    };
    world::changed(&mut held, &Asker::Agent(&world.coordinator), &give).unwrap();
    assert_eq!(
        by(&held, &world.reviewer),
        Err(Refusal::DidTheWork),
        "an owner that gave the task away is no verifier of it"
    );
    assert_eq!(by(&held, &world.native), role());
    assert_eq!(by(&held, &world.developer), role());
    assert!(by(&held, &world.second_reviewer).is_ok());
    assert_eq!(
        tick(
            &held,
            &Asker::Person(world.person),
            line_id(2),
            review(),
            world::now()
        ),
        role(),
        "nor does the person tick a line of another"
    );
}

/// A script's line is ticked by the end of the script that it names, and a script that failed ticks
/// nothing.
#[test]
fn a_script_ticks_by_its_end_alone() {
    let world = World::new();
    let mut held = world.task(
        Some(&world.developer),
        vec![line(1, Checker::Script { command: body(9) })],
    );
    for asker in [Asker::Agent(&world.developer), Asker::Person(world.person)] {
        for evidence in world::evidence() {
            assert_eq!(
                tick(&held, &asker, line_id(1), evidence, world::now()),
                Err(Refusal::OfScript)
            );
        }
    }
    assert_eq!(
        script_ended(&held, line_id(1), passed(8), world::now()),
        Err(Refusal::OtherScript)
    );
    let failed = script_ended(&held, line_id(1), world::failed(9), world::now()).unwrap();
    assert!(matches!(failed, (_, ScriptEnd::Failed(_))));
    let mut dropped = held.clone();
    let person = Asker::Person(world.person);
    world::changed(&mut dropped, &person, &moved(TaskStatus::Dropped)).unwrap();
    for ran in [passed(9), world::failed(9)] {
        assert_eq!(
            script_ended(&dropped, line_id(1), ran, world::now()),
            Err(Refusal::Dropped),
            "the end of a script says nothing of a dropped task"
        );
    }
    world::ended(&mut held, 1, passed(9)).unwrap();
    assert_eq!(
        script_ended(&held, line_id(1), passed(9), world::now()),
        Err(Refusal::Checked)
    );
}

/// A task of a harness's own list and a task of another run are left alone.
#[test]
fn a_mirror_and_a_task_of_another_run_are_left_alone() {
    let world = World::new();
    let lines = vec![line(1, Checker::Agent {})];
    let held = world.task(Some(&world.developer), lines);
    let mut fields = held.task.clone().into_fields();
    fields.harness_id = Some(ExternalId::from_reported("3").unwrap());
    let mirror = Held {
        task: Task::new(fields).unwrap(),
        ..held.clone()
    };
    let own = Evidence::Agent {
        commit: None,
        workspace: None,
    };
    for asker in [Asker::Agent(&world.developer), Asker::Person(world.person)] {
        assert_eq!(
            change(&mirror, &asker, &moved(TaskStatus::Done)),
            Err(Refusal::Mirror)
        );
        assert_eq!(
            tick(&mirror, &asker, line_id(1), own.clone(), world::now()),
            Err(Refusal::Mirror)
        );
        assert_eq!(
            untick(&mirror, &asker, line_id(1), world::now()),
            Err(Refusal::Mirror)
        );
    }
    let stranger = Asker::Agent(&world.stranger);
    assert_eq!(
        change(&held, &stranger, &moved(TaskStatus::Doing)),
        Err(Refusal::OtherRun),
        "the coordinator of another run has no say in this one"
    );
    let give = |owner| Change {
        owner: Give::To(owner),
        ..Change::default()
    };
    let coordinator = Asker::Agent(&world.coordinator);
    assert_eq!(
        change(&held, &coordinator, &give(&world.stranger)),
        Err(Refusal::OwnerOfOtherRun)
    );
    assert_eq!(
        change(&held, &coordinator, &give(&world.ended)),
        Err(Refusal::OwnerEnded)
    );
}

/// Each refusal is one or two sentences without a dash of any kind but in an id.
#[test]
fn a_refusal_is_a_sentence() {
    let lines = vec![line_id(1), line_id(2)];
    for refusal in [
        Refusal::Mirror,
        Refusal::Closes,
        Refusal::Ended,
        Refusal::TooManyLines,
        Refusal::DropsOverPerson(vec![line_id(1)]),
        Refusal::TakesOut(line_id(1)),
        Refusal::WaitsForPerson(lines.clone()),
        Refusal::Open(lines),
        Refusal::Open(vec![line_id(1)]),
        Refusal::OfRole("reviewer".parse().unwrap()),
        Refusal::JudgedBefore,
        Refusal::TitleOfLead,
        Refusal::TitleOfPerson,
        Refusal::UntickOfPerson,
        Refusal::Closed,
        Refusal::NotChecked,
        Refusal::Rule(TaskError::Workspace),
    ] {
        let text = refusal.to_string();
        assert!(
            text.ends_with('.') && !text.contains(['\u{2013}', '\u{2014}']),
            "{text}"
        );
    }
}
