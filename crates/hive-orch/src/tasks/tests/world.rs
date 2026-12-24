//! A run with its agents, and a task that takes the events that the rules give, as the projection
//! will.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::task::{Created, ItemChecked, Updated};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, PersonId, RANDOM_BYTES, RunId};
use hive_core::spine::{Agent, AgentEnd, AgentFields, AgentOutcome, AgentRole, Hosting};
use hive_core::task::{
    Check, CheckFields, Checker, ChecklistItem, ChecklistItemId, ChecklistItemSpec, Evidence,
    ExitStatus, Task, TaskFields, TaskId, TaskStatus,
};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::tasks::Tasks;

use crate::tasks::*;

/// An event that a decision gave, with its time and who asked for it.
pub type Wrote = (Timestamp, Option<Actor>, Data);

/// The time of the clock in a test that says no other: it stands still, so every order comes from the
/// rules.
pub fn now() -> Timestamp {
    "2026-12-07T10:00:00.000Z".parse().unwrap()
}

fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    (random[0], random[1]) = (of, number);
    random
}

pub fn body(digit: u8) -> BodyRef {
    BodyRef::try_from(format!("sha256:{}", digit.to_string().repeat(64))).unwrap()
}

pub fn line_id(number: u8) -> ChecklistItemId {
    ChecklistItemId::new(now(), random(5, number))
}

pub fn line(number: u8, by: Checker) -> ChecklistItemSpec {
    ChecklistItemSpec {
        id: line_id(number),
        text: body(7),
        by,
    }
}

pub fn verifier() -> Checker {
    Checker::Verifier {
        role: "reviewer".parse().unwrap(),
    }
}

pub fn review() -> Evidence {
    Evidence::Verifier { review: body(6) }
}

pub fn person_tick() -> Evidence {
    Evidence::Person {}
}

/// One evidence of each kind.
pub fn evidence() -> [Evidence; 4] {
    let agent = Evidence::Agent {
        commit: None,
        workspace: None,
    };
    let script = Evidence::Script {
        exit: ExitStatus::Code { code: 0 },
        took: Duration::from_millis(1_200).unwrap(),
        output: None,
    };
    [agent, script, review(), person_tick()]
}

fn ran(command: u8, code: u32) -> Ran {
    Ran {
        judged: now(),
        command: body(command),
        exit: ExitStatus::Code { code },
        took: Duration::from_millis(1_200).unwrap(),
        output: Some(body(5)),
    }
}

/// The script of this command passed.
pub fn passed(command: u8) -> Ran {
    ran(command, 0)
}

/// The script of this command failed.
pub fn failed(command: u8) -> Ran {
    ran(command, 1)
}

pub struct World {
    pub run: RunId,
    pub person: PersonId,
    pub coordinator: Agent,
    pub developer: Agent,
    pub other: Agent,
    pub reviewer: Agent,
    pub second_reviewer: Agent,
    /// A worker that the harness started and calls `reviewer`.
    pub native: Agent,
    /// A worker that has ended.
    pub ended: Agent,
    /// The coordinator of another run.
    pub stranger: Agent,
}

impl World {
    pub fn new() -> Self {
        let run = RunId::new(now(), random(1, 1));
        let head = AgentId::new(now(), random(2, 1));
        let agent = |number: u8, name: &str, role: Option<AgentRole>| AgentFields {
            id: AgentId::new(now(), random(2, number)),
            run,
            parent: (number > 1).then_some(head),
            step: None,
            template: None,
            name: name.parse().unwrap(),
            role,
            hosting: Hosting::OwnSession,
            end: None,
        };
        let role = |name: &str| {
            Some(AgentRole::Role {
                role: name.parse().unwrap(),
            })
        };
        let reported = AgentRole::Reported {
            name: hive_core::id::ReportedName::from_reported("reviewer").unwrap(),
        };
        let made = |fields: AgentFields| Agent::new(fields).unwrap();
        Self {
            run,
            person: PersonId::new(now(), random(3, 1)),
            coordinator: made(agent(1, "coordinator", None)),
            developer: made(agent(2, "developer-1", role("developer"))),
            other: made(agent(3, "developer-2", role("developer"))),
            reviewer: made(agent(4, "reviewer-1", role("reviewer"))),
            second_reviewer: made(agent(5, "reviewer-2", role("reviewer"))),
            native: made(AgentFields {
                hosting: Hosting::InSession,
                ..agent(6, "reviewer-3", Some(reported))
            }),
            ended: made(AgentFields {
                end: Some(AgentEnd {
                    at: now(),
                    outcome: AgentOutcome::Done,
                }),
                ..agent(7, "developer-3", role("developer"))
            }),
            stranger: made(AgentFields {
                id: AgentId::new(now(), random(2, 9)),
                run: RunId::new(now(), random(1, 2)),
                ..agent(1, "coordinator", None)
            }),
        }
    }

    pub fn task_id(&self) -> TaskId {
        TaskId::new(now(), random(4, 1))
    }

    /// An agent of the run that no other agent started, but a template.
    pub fn of_template(&self) -> Agent {
        let fields = AgentFields {
            id: AgentId::new(now(), random(2, 8)),
            run: self.run,
            parent: None,
            step: None,
            template: Some("nightly".parse().unwrap()),
            name: "nightly-1".parse().unwrap(),
            role: None,
            hosting: Hosting::OwnSession,
            end: None,
        };
        Agent::new(fields).unwrap()
    }

    /// The agents of the run that go on.
    pub fn agents(&self) -> [&Agent; 6] {
        [
            &self.coordinator,
            &self.developer,
            &self.other,
            &self.reviewer,
            &self.second_reviewer,
            &self.native,
        ]
    }

    /// A task that the coordinator made.
    pub fn task(&self, owner: Option<&Agent>, checklist: Vec<ChecklistItemSpec>) -> Held {
        held(
            self.run,
            &Asker::Agent(&self.coordinator),
            self.made(owner, checklist),
        )
    }

    /// The creation of that task.
    pub fn made(&self, owner: Option<&Agent>, checklist: Vec<ChecklistItemSpec>) -> Created {
        let new = New {
            title: body(1),
            description: None,
            owner,
            checklist,
            ticket: None,
        };
        let coordinator = Asker::Agent(&self.coordinator);
        create(&coordinator, self.run, self.task_id(), new).unwrap()
    }

    /// The task as the projection of tasks holds it after these events, each under its [`event_id`].
    pub fn projected(&self, wrote: Vec<Wrote>) -> Option<Held> {
        let text = |(at, actor, data): Wrote| {
            let event = Event::new(EventFields {
                id: event_id(at),
                at,
                node: NodeId::new(now(), self::random(6, 1)),
                source: Source::Hive,
                run: Some(self.run),
                agent: None,
                session: None,
                turn: None,
                actor,
                data,
            });
            serde_json::to_string(&event.unwrap()).unwrap()
        };
        let mut store = MemoryStore::new(StoreId::new(
            draw(&SimulatedClock::new(now()), &SeededEntropy::new(1)).unwrap(),
        ));
        let texts = wrote.into_iter().map(text).collect();
        store.append(texts).unwrap();
        let mut tasks = Tasks::default();
        rebuild(&mut tasks, &store.reader()).unwrap();
        Held::of(&tasks.kept(self.task_id())?)
    }
}

/// The id of the event of a task that is written at a time: no two are written at one, and of two
/// events the later one has the lesser random part, so that only their times say their order.
pub fn event_id(at: Timestamp) -> EventId {
    let after = u32::try_from(at.unix_millis() - now().unix_millis()).unwrap();
    let mut random = random(7, 0);
    random[1..5].copy_from_slice(&(u32::MAX - after).to_be_bytes());
    EventId::new(at, random)
}

/// The task as its creation leaves it.
pub fn held(run: RunId, by: &Asker<'_>, made: Created) -> Held {
    let lines = made
        .checklist
        .iter()
        .map(|line| (line.id, Some(by.actor())))
        .collect::<BTreeMap<_, _>>();
    Held {
        owners: made.owner.into_iter().collect::<BTreeSet<_>>(),
        lines,
        titled_by: Some(by.actor()),
        ticks: BTreeMap::new(),
        taken: BTreeMap::new(),
        written_at: now(),
        reopened_at: None,
        task: Task::new(TaskFields {
            id: made.id,
            run,
            title: made.title,
            description: made.description,
            owner: made.owner,
            status: TaskStatus::Todo,
            checklist: (made.checklist.into_iter())
                .map(|line| ChecklistItem::new(line, None))
                .collect(),
            ticket: made.ticket,
            harness_id: made.harness_id,
        })
        .unwrap(),
    }
}

/// What the rules give for a change, without the time at which it is written.
pub fn change(
    held: &Held,
    asker: &Asker<'_>,
    asked: &Change<'_>,
) -> Result<Option<Updated>, Refusal> {
    let changed = crate::tasks::change(held, asker, asked, now())?;
    Ok(changed.map(|(_, updated)| updated))
}

/// Changes the task by what the rules give, as the log then holds it: the checks of the lines
/// that stay stand by the ids of the lines. Gives the event, where there is one.
pub fn changed(
    held: &mut Held,
    asker: &Asker<'_>,
    asked: &Change<'_>,
) -> Result<Option<Wrote>, Refusal> {
    changed_at(held, asker, asked, now())
}

/// The same where the clock says another time.
pub fn changed_at(
    held: &mut Held,
    asker: &Asker<'_>,
    asked: &Change<'_>,
    clock: Timestamp,
) -> Result<Option<Wrote>, Refusal> {
    let updated = crate::tasks::change(held, asker, asked, clock)?;
    let wrote = (updated.clone()).map(|(at, updated)| (at, Some(asker.actor()), updated.into()));
    if let Some((at, updated)) = updated {
        assert!(
            at > held.written_at,
            "a change comes after the one before it"
        );
        held.written_at = at;
        let Updated {
            status,
            owner,
            checklist,
            ..
        } = updated;
        let mut fields = held.task.clone().into_fields();
        if fields.status == TaskStatus::Done && status != TaskStatus::Done {
            for line in &mut fields.checklist {
                line.check = None;
            }
            held.reopened_at = Some(at);
            held.ticks.clear();
        }
        if let Some(checklist) = checklist {
            for line in &checklist {
                held.lines.entry(line.id).or_insert(Some(asker.actor()));
            }
            let before = fields.checklist;
            let check = |id| {
                let line = before.iter().find(|line| line.id == id);
                line.and_then(|line| line.check.clone())
            };
            fields.checklist = (checklist.into_iter())
                .map(|line| {
                    let check = check(line.id);
                    ChecklistItem::new(line, check)
                })
                .collect();
        }
        held.owners.extend(owner);
        let stays = |id: &ChecklistItemId| fields.checklist.iter().any(|line| line.id == *id);
        held.ticks.retain(|id, _| stays(id));
        held.task = Task::new(TaskFields {
            status,
            owner,
            ..fields
        })
        .unwrap();
    }
    Ok(wrote)
}

fn fill(held: &mut Held, at: Timestamp, checked: ItemChecked, asker: Option<&Asker<'_>>) {
    let mut fields = held.task.clone().into_fields();
    let check = Check::new(CheckFields {
        at,
        by: asker.map(Asker::actor),
        evidence: checked.evidence,
    })
    .unwrap();
    let mut lines = fields.checklist.iter_mut();
    lines.find(|line| line.id == checked.item).unwrap().check = Some(check);
    held.ticks.insert(checked.item, event_id(at));
    held.task = Task::new(fields).unwrap();
}

/// What the rules give for a tick by one who read the task as it stands.
pub fn tick(
    held: &Held,
    asker: &Asker<'_>,
    line: ChecklistItemId,
    evidence: Evidence,
    clock: Timestamp,
) -> Result<(Timestamp, ItemChecked), Refusal> {
    let judged = held.written_at;
    let asked = Tick {
        line,
        evidence,
        judged,
    };
    crate::tasks::tick(held, asker, asked, clock)
}

/// Ticks a line by what the rules give, by one who read the task as it stands.
pub fn ticked(
    held: &mut Held,
    asker: &Asker<'_>,
    number: u8,
    evidence: Evidence,
) -> Result<Option<Wrote>, Refusal> {
    let judged = held.written_at;
    ticked_at(held, asker, (number, evidence, judged), now())
}

/// The same by one who read the task as it stood at another time, where the clock says another time.
pub fn ticked_at(
    held: &mut Held,
    asker: &Asker<'_>,
    (number, evidence, judged): (u8, Evidence, Timestamp),
    clock: Timestamp,
) -> Result<Option<Wrote>, Refusal> {
    let asked = Tick {
        line: line_id(number),
        evidence,
        judged,
    };
    let (at, checked) = crate::tasks::tick(held, asker, asked, clock)?;
    assert!(at > held.written_at, "a tick comes after what the task has");
    fill(held, at, checked.clone(), Some(asker));
    held.written_at = at;
    Ok(Some((at, Some(asker.actor()), checked.into())))
}

/// Takes the end of a script of a line that started on the task as it stands, by what the rules give.
pub fn ended(held: &mut Held, number: u8, ran: Ran) -> Result<Option<Wrote>, Refusal> {
    let judged = held.written_at;
    ended_at(held, number, Ran { judged, ..ran }, now())
}

/// The same for one that started when it says, where the clock says another time.
pub fn ended_at(
    held: &mut Held,
    number: u8,
    ran: Ran,
    clock: Timestamp,
) -> Result<Option<Wrote>, Refusal> {
    let (at, end) = script_ended(held, line_id(number), ran, clock)?;
    assert!(at > held.written_at, "an end comes after what the task has");
    held.written_at = at;
    let data = match end {
        ScriptEnd::Checked(checked) => {
            fill(held, at, checked.clone(), None);
            checked.into()
        }
        ScriptEnd::Failed(failed) => failed.into(),
    };
    Ok(Some((at, None, data)))
}

/// Gives the task another title by what the rules give, where they give one.
pub fn retitled(
    held: &mut Held,
    asker: &Asker<'_>,
    title: BodyRef,
    clock: Timestamp,
) -> Result<Option<Wrote>, Refusal> {
    let Some((at, retitled)) = retitle(held, asker, title.clone(), clock)? else {
        return Ok(None);
    };
    assert!(
        at > held.written_at,
        "a title comes after what the task has"
    );
    held.written_at = at;
    held.titled_by = Some(asker.actor());
    held.task = Task::new(TaskFields {
        title: Some(title),
        ..held.task.clone().into_fields()
    })
    .unwrap();
    Ok(Some((at, Some(asker.actor()), retitled.into())))
}

/// Takes the tick of a line back by what the rules give.
pub fn unticked(
    held: &mut Held,
    asker: &Asker<'_>,
    number: u8,
    clock: Timestamp,
) -> Result<Option<Wrote>, Refusal> {
    let (at, unchecked) = untick(held, asker, line_id(number), clock)?;
    assert!(at > held.written_at, "it comes after what the task has");
    held.written_at = at;
    assert_eq!(held.ticks.remove(&unchecked.item), Some(unchecked.tick));
    held.taken.insert(unchecked.item, at);
    let mut fields = held.task.clone().into_fields();
    let mut lines = fields.checklist.iter_mut();
    lines.find(|line| line.id == unchecked.item).unwrap().check = None;
    held.task = Task::new(fields).unwrap();
    Ok(Some((at, Some(asker.actor()), unchecked.into())))
}
