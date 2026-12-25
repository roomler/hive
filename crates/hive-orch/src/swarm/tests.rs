use std::path::Path;

use hive_core::event::tool::ToolOutcome;
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, ReportedName, SessionId};
use hive_core::name::{AgentName, RoleName};
use hive_core::spine::Hosting;
use hive_core::time::Timestamp;
use hive_registry::file::{Memory, Root};
use hive_registry::kind::Kinds;
use hive_registry::kinds::role::RoleKind;
use hive_registry::kinds::swarm::{CONCURRENT_MOST, DEPTH_MOST, SwarmKind, WORKERS_MOST, role_of};
use hive_registry::registry::load;

use super::bounds::REVIEWS_MOST;
use super::*;

mod drawn;
mod reviews;
mod spawns;

/// The instant `millis` after the start of every run here.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_766_000_000_000 + millis).expect("an instant of Hive")
}

/// When the runs here start no further worker.
const UNTIL: i64 = 1_000;

/// The agent of the number `n`. The coordinator is 0.
fn agent(n: u8) -> AgentId {
    AgentId::new(at(0), [n; RANDOM_BYTES])
}

/// The session of the number `n`. That of the coordinator is 0.
fn session(n: u8) -> SessionId {
    SessionId::new(at(0), [n; RANDOM_BYTES])
}

fn role(name: &str) -> RoleName {
    name.parse().expect("a role")
}

fn name(text: &str) -> AgentName {
    text.parse().expect("the name of an agent")
}

/// The call of the number `n` in a session.
fn call_in(of: u8, n: u8) -> Call {
    Call {
        session: session(of),
        harness_id: ExternalId::try_from(format!("call-{n}")).expect("an id of a call"),
    }
}

/// The call of the number `n` in the session of the coordinator.
fn call(n: u8) -> Call {
    call_in(0, n)
}

fn bound(name: &str, most: u32, hosting: Hosting, worktree: bool) -> RoleBound {
    RoleBound {
        role: role(name),
        most,
        hosting,
        worktree,
    }
}

/// The swarm of the page: three researchers in the session, three developers in worktrees, whose work a
/// reviewer checks, and a tester, five at once and two deep.
fn fields() -> BoundsFields {
    BoundsFields {
        depth: 2,
        concurrent: 5,
        workers: 9,
        until: at(UNTIL),
        roles: vec![
            bound("researcher", 3, Hosting::InSession, false),
            bound("developer", 3, Hosting::OwnSession, true),
            bound("tester", 1, Hosting::OwnSession, false),
        ],
        verify: vec![Verify {
            on: role("developer"),
            by: role("reviewer"),
        }],
    }
}

fn bounds() -> Bounds {
    Bounds::new(fields()).expect("the bounds of the page")
}

/// The bounds of the page after a change.
fn bounds_with(change: impl FnOnce(&mut BoundsFields)) -> Bounds {
    let mut fields = fields();
    change(&mut fields);
    Bounds::new(fields).expect("bounds")
}

/// The start of the agent `n` with a session of its own, by its name, whose role is the part before the
/// number. Without a parent it is the coordinator.
fn started(n: u8, parent: Option<u8>, text: &str) -> Fact {
    let part = parent.map_or(Part::Coordinator, |parent| Part::Own {
        parent: agent(parent),
    });
    start_of(n, text, part)
}

/// The start of the agent `n`, by its name, whose role is the part before the number.
fn start_of(n: u8, text: &str, part: Part) -> Fact {
    let of = text.rsplit_once('-').map_or(text, |(role, _)| role);
    Fact::Started {
        agent: agent(n),
        name: name(text),
        role: Some(role(of)),
        part,
    }
}

/// The start of the native worker `n` in a session, as the harness reports it: with the agent of the session
/// as its parent, named by its type, and with the role that the word for its type names, if it names one.
fn native_in(of: u8, n: u8, parent: u8, kind: Option<&str>) -> Fact {
    Fact::Started {
        agent: agent(n),
        name: name(kind.unwrap_or("worker")),
        role: kind.map(role),
        part: Part::Native {
            session: session(of),
            parent: agent(parent),
        },
    }
}

/// The start of the native worker `n` in the session of the coordinator.
fn native(n: u8, kind: Option<&str>) -> Fact {
    native_in(0, n, 0, kind)
}

/// A native spawn of `by` in a session, which was let through.
fn let_in(of: u8, n: u8, by: u8, as_role: &str) -> Fact {
    Fact::SpawnLet {
        call: call_in(of, n),
        by: agent(by),
        role: role(as_role),
    }
}

/// A native spawn of the coordinator that was let through.
fn let_through(n: u8, of: &str) -> Fact {
    let_in(0, n, 0, of)
}

/// The end of a call of the coordinator.
fn over(n: u8, outcome: ToolOutcome) -> Fact {
    Fact::SpawnOver {
        call: call(n),
        outcome,
    }
}

/// The start of the reviewer `n` of the worker `of`, which the swarm asks for.
fn reviewer(n: u8, of: u8, text: &str) -> [Fact; 2] {
    let begins = Fact::ReviewStarted {
        worker: agent(of),
        reviewer: agent(n),
        by: role("reviewer"),
        person: false,
    };
    [begins, started(n, Some(0), text)]
}

impl Team {
    /// Takes in a fact of the first instant. Of two facts of one instant the one that is told first was first.
    fn hears(&mut self, fact: &Fact) {
        self.apply(fact, at(0));
    }
}

/// The team of a coordinator and of these facts.
fn team(facts: &[Fact]) -> Team {
    let mut team = Team::default();
    team.hears(&started(0, None, "coordinator"));
    tell(&mut team, facts);
    team
}

/// Tells a team these facts.
fn tell(team: &mut Team, facts: &[Fact]) {
    facts.iter().for_each(|fact| team.hears(fact));
}

/// What `by` is answered that asks for a worker of the role `of` within `bounds`.
fn asked_in(bounds: &Bounds, team: &Team, by: u8, of: &str, way: Way) -> Result<Granted, Refusal> {
    let role = role(of);
    let ask = Ask {
        by: agent(by),
        role: Some(&role),
        way,
        call: None,
    };
    admit(bounds, team, Phase::Goes, &ask, at(0))
}

/// The same within the bounds of the page.
fn asked(team: &Team, by: u8, of: &str, way: Way) -> Result<Granted, Refusal> {
    asked_in(&bounds(), team, by, of, way)
}

/// How many workers count for a role of the page, and how many of them may be of another.
fn of_role(team: &Team, of: &str) -> (u32, u32) {
    let bounds = bounds();
    let count = team.of_role(bounds.role(&role(of)).expect("a role of the page"));
    (count.now, count.unknown)
}

/// A bound that is reached, with nothing unknown.
fn full(most: u32, now: u32) -> Full {
    Full {
        most,
        now,
        unknown: 0,
        for_person: 0,
    }
}

#[test]
fn a_worker_is_granted_with_its_name_and_its_worktree() {
    let granted = asked(&team(&[]), 0, "developer", Way::Tool).expect("a place");
    assert_eq!(
        granted,
        Granted {
            role: role("developer"),
            name: Some(name("developer-1")),
            depth: 1,
            hosting: Hosting::OwnSession,
            worktree: true,
        }
    );
    let native = asked(&team(&[]), 0, "researcher", Way::Native).expect("a place");
    assert_eq!(native.hosting, Hosting::InSession);
    assert!(!native.worktree);
    // The harness names its own workers.
    assert_eq!(native.name, None);
}

#[test]
fn a_run_that_does_not_go_on_starts_nobody() {
    let role = role("developer");
    let ask = Ask {
        by: agent(0),
        role: Some(&role),
        way: Way::Tool,
        call: None,
    };
    let team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    for (phase, refusal, lasts, text) in [
        (
            Phase::Paused,
            Refusal::Paused,
            false,
            "The run is paused, so no worker starts until the person resumes it.",
        ),
        (
            Phase::Stopping,
            Refusal::Stopping,
            true,
            "The run was told to stop, so no worker starts any more.",
        ),
        (
            Phase::Ended,
            Refusal::Ended,
            true,
            "The run has ended, so no worker starts in it.",
        ),
    ] {
        let answer = admit(&bounds(), &team, phase, &ask, at(0));
        assert_eq!(answer, Err(refusal.clone()));
        assert_eq!(goes_on(&bounds(), &team, phase, agent(1)), answer.map(drop));
        assert_eq!(
            (refusal.lasts(), refusal.to_string().as_str()),
            (lasts, text)
        );
    }
    let late = |millis| admit(&bounds(), &team, Phase::Goes, &ask, at(millis));
    assert!(late(UNTIL - 1).is_ok());
    let refusal = late(UNTIL).unwrap_err();
    assert_eq!(refusal, Refusal::Until(at(UNTIL)));
    assert!(refusal.lasts());
    let text = format!(
        "The run started its workers until {}. The workers that are there may finish. Do the rest by yourself.",
        at(UNTIL)
    );
    assert_eq!(refusal.to_string(), text);
}

#[test]
fn a_reason_that_lasts_is_said_before_a_pause() {
    let paused = |team: &Team, by: u8, of: &str, way, now| {
        let role = role(of);
        let ask = Ask {
            by: agent(by),
            role: Some(&role),
            way,
            call: None,
        };
        admit(&bounds(), team, Phase::Paused, &ask, at(now)).unwrap_err()
    };
    let mut facts = vec![
        started(1, Some(0), "developer-1"),
        started(2, Some(1), "tester-1"),
    ];
    let team_of = team(&facts);
    assert_eq!(
        paused(&team_of, 0, "tester", Way::Tool, UNTIL),
        Refusal::Until(at(UNTIL))
    );
    assert_eq!(
        paused(&team_of, 9, "tester", Way::Tool, 0),
        Refusal::NotOfTheRun
    );
    assert!(matches!(
        paused(&team_of, 0, "gardener", Way::Tool, 0),
        Refusal::NotNamed { .. }
    ));
    assert!(matches!(
        paused(&team_of, 0, "tester", Way::Native, 0),
        Refusal::Hosting { .. }
    ));
    assert_eq!(
        paused(&team_of, 2, "researcher", Way::Native, 0),
        Refusal::Depth(full(2, 3))
    );
    // A place of a role passes, and so does the pause, which is said first.
    assert_eq!(paused(&team_of, 0, "tester", Way::Tool, 0), Refusal::Paused);
    for n in 3..=9 {
        facts.extend([started(n, Some(0), "developer-9"), Fact::Ended(agent(n))]);
    }
    assert!(matches!(
        paused(&team(&facts), 0, "tester", Way::Tool, 0),
        Refusal::Workers { .. }
    ));
}

#[test]
fn only_an_agent_of_the_run_that_goes_on_asks() {
    let mut facts = vec![
        started(1, Some(0), "developer-1"),
        started(3, Some(0), "tester-1"),
        Fact::Ended(agent(3)),
        started(4, Some(0), "developer-2"),
        Fact::SaysDone(agent(4)),
    ];
    facts.extend(reviewer(2, 4, "reviewer-1"));
    let mut team = team(&facts);
    let answer = |team: &Team, by| asked(team, by, "researcher", Way::Native);
    assert_eq!(answer(&team, 0).map(|granted| granted.depth), Ok(1));
    assert_eq!(answer(&team, 1).map(|granted| granted.depth), Ok(2));
    for (by, refusal, lasts, text) in [
        (
            2,
            Refusal::AskerReviews,
            true,
            "An agent that reviews the work of another starts no worker. Do the review by yourself.",
        ),
        (
            3,
            Refusal::AskerEnded,
            true,
            "The agent has ended, so nothing starts for it.",
        ),
        (
            4,
            Refusal::AskerWaits,
            false,
            "You said that you are done, so you start no worker. You may ask again where the review of your work finds something.",
        ),
        (
            5,
            Refusal::NotOfTheRun,
            true,
            "The run does not have the agent that asks.",
        ),
    ] {
        assert_eq!(answer(&team, by), Err(refusal.clone()));
        assert_eq!(
            (refusal.lasts(), refusal.to_string().as_str()),
            (lasts, text)
        );
    }
    // The review found something, so the worker goes on and may ask again.
    team.hears(&Fact::ReviewFinished {
        reviewer: agent(2),
        findings: true,
    });
    assert!(answer(&team, 4).is_ok());
}

#[test]
fn a_role_is_asked_for_by_its_name_and_in_its_way() {
    let team = team(&[]);
    let refusal = asked(&team, 0, "gardener", Way::Tool).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "The swarm of this run names no role `gardener`. It names `researcher`, `developer`, `tester`."
    );
    let ask = Ask {
        by: agent(0),
        role: None,
        way: Way::Native,
        call: None,
    };
    let refusal = admit(&bounds(), &team, Phase::Goes, &ask, at(0)).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "The request names no role of the swarm of this run. It names `researcher`, `developer`, `tester`."
    );
    for (of, way, hosting, text) in [
        (
            "developer",
            Way::Native,
            Hosting::OwnSession,
            "A worker of the role `developer` has a session of its own. Start it with Hive's tool `agent_start`.",
        ),
        (
            "researcher",
            Way::Tool,
            Hosting::InSession,
            "A worker of the role `researcher` runs in your own session. Start it with the harness's own tool for that.",
        ),
    ] {
        let refusal = asked(&team, 0, of, way).unwrap_err();
        let role = role(of);
        assert_eq!(refusal, Refusal::Hosting { role, hosting });
        assert_eq!(
            (refusal.lasts(), refusal.to_string().as_str()),
            (true, text)
        );
    }
}

#[test]
fn a_worker_too_deep_is_refused() {
    let deep = team(&[
        started(1, Some(0), "developer-1"),
        started(2, Some(1), "tester-1"),
    ]);
    let granted = asked(&deep, 1, "researcher", Way::Native);
    assert_eq!(granted.map(|granted| granted.depth), Ok(2));
    let refusal = asked(&deep, 2, "researcher", Way::Native).unwrap_err();
    assert_eq!(refusal, Refusal::Depth(full(2, 3)));
    assert!(refusal.lasts());
    assert_eq!(
        refusal.to_string(),
        "The worker would stand 3 deep, and this run goes 2 deep. Do the work by yourself, or give it back to the agent that started you."
    );
}

#[test]
fn an_agent_that_no_agent_started_holds_a_place_and_counts_as_the_deepest() {
    // One of a template, one of a parent that the run does not have, and one below the first.
    let team = team(&[
        start_of(1, "developer-1", Part::Apart),
        started(2, Some(9), "developer-2"),
        started(3, Some(1), "tester-1"),
    ]);
    assert_eq!((team.at_once(), team.ever()), (3, 3));
    assert_eq!(of_role(&team, "developer"), (2, 0));
    for by in 1..=3 {
        assert_eq!(team.member(agent(by)).expect("a member").depth, None);
        let refusal = asked(&team, by, "researcher", Way::Native).unwrap_err();
        let not_known = Full {
            most: 2,
            now: 3,
            unknown: 2,
            for_person: 0,
        };
        assert_eq!(refusal, Refusal::Depth(not_known));
        assert_eq!(
            refusal.to_string(),
            "The worker would stand 3 deep, and this run goes 2 deep. It is not sure how deep you stand, so the most that it may be counts. Do the work by yourself, or give it back to the agent that started you."
        );
    }
}

#[test]
fn a_reason_that_lasts_is_said_before_one_that_passes() {
    // Three developers, a tester and a researcher: the role, the places and the depth all refuse.
    let all = team(&[
        started(1, Some(0), "developer-1"),
        started(2, Some(1), "tester-1"),
        started(3, Some(0), "developer-2"),
        started(4, Some(0), "developer-3"),
        let_through(1, "researcher"),
        native(5, Some("researcher")),
    ]);
    let refusal = asked(&all, 2, "developer", Way::Tool).unwrap_err();
    assert_eq!(refusal, Refusal::Depth(full(2, 3)));
    let refusal = asked(&all, 0, "developer", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Role {
            role: role("developer"),
            full: full(3, 3),
            then: Then::Wait,
        }
    );
    assert!(!refusal.lasts());
    let refusal = asked(&all, 0, "researcher", Way::Native).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Concurrent {
            full: full(5, 5),
            then: Then::Wait,
        }
    );
    assert!(!refusal.lasts());
    // The run started two of two, and the one that asks would start a third two deep, where one may be.
    let small = bounds_with(|fields| (fields.depth, fields.workers) = (1, 2));
    let two = team(&[
        started(1, Some(0), "developer-1"),
        started(2, Some(0), "tester-1"),
    ]);
    let refusal = asked_in(&small, &two, 1, "tester", Way::Tool).unwrap_err();
    assert_eq!(refusal, Refusal::Depth(full(1, 2)));
}

#[test]
fn a_bound_that_is_reached_is_said_with_its_two_numbers() {
    let more = |facts: &[Fact], change: fn(&mut BoundsFields), of: &str, way| {
        let refusal = asked_in(&bounds_with(change), &team(facts), 0, of, way);
        refusal.unwrap_err().to_string()
    };
    // More are at work than may be, whoever started them.
    let four: Vec<_> = (1..=4)
        .map(|n| started(n, Some(0), "developer-1"))
        .collect();
    assert_eq!(
        more(&four, |_| {}, "developer", Way::Tool),
        "4 of at most 3 workers of the role `developer` are at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
    assert_eq!(
        more(&four, |fields| fields.concurrent = 3, "tester", Way::Tool),
        "4 of at most 3 workers are at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
    assert_eq!(
        more(&four, |fields| fields.workers = 3, "tester", Way::Tool),
        "This run has started 4 workers of the 3 that it may start in all. Give the work to one that is there, or do it by yourself."
    );
    // One of one, in the words for one.
    let one = [started(1, Some(0), "tester-1")];
    assert_eq!(
        more(&one, |_| {}, "tester", Way::Tool),
        "1 of at most 1 worker of the role `tester` is at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
    assert_eq!(
        more(&one, |fields| fields.concurrent = 1, "developer", Way::Tool),
        "1 of at most 1 worker is at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
    assert_eq!(
        more(&one, |fields| fields.workers = 1, "developer", Way::Tool),
        "This run has started 1 worker of the 1 that it may start in all. Give the work to one that is there, or do it by yourself."
    );
}

#[test]
fn no_agent_is_told_to_wait_for_itself() {
    let one = bounds_with(|fields| fields.concurrent = 1);
    let alone = team(&[started(1, Some(0), "developer-1")]);
    for (of, way) in [("developer", Way::Tool), ("researcher", Way::Native)] {
        let refusal = asked_in(&one, &alone, 1, of, way).unwrap_err();
        assert!(refusal.lasts());
        assert_eq!(
            refusal.to_string(),
            "1 of at most 1 worker is at work. You and the agents above you hold every place, so none gets free while you wait. Do the work by yourself."
        );
    }
    // The coordinator waits for the same worker, which is not itself.
    let refusal = asked_in(&one, &alone, 0, "developer", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Concurrent {
            full: full(1, 1),
            then: Then::Wait
        }
    );
    // Two below one another hold both places, or both of a role.
    let two = team(&[
        started(1, Some(0), "developer-1"),
        started(2, Some(1), "developer-2"),
    ]);
    let deep = |change: fn(&mut BoundsFields)| {
        bounds_with(|fields| {
            fields.depth = 3;
            change(fields);
        })
    };
    let of_two = deep(|fields| fields.concurrent = 2);
    let refusal = asked_in(&of_two, &two, 2, "tester", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Concurrent {
            full: full(2, 2),
            then: Then::ByItself
        }
    );
    let of_role = deep(|fields| fields.roles[1].most = 2);
    let refusal = asked_in(&of_role, &two, 2, "developer", Way::Tool).unwrap_err();
    let by_role = |then| Refusal::Role {
        role: role("developer"),
        full: full(2, 2),
        then,
    };
    assert_eq!(refusal, by_role(Then::ByItself));
    // The one above does not hold the place of the one below, which gets free.
    let refusal = asked_in(&of_role, &two, 1, "developer", Way::Tool).unwrap_err();
    assert_eq!(refusal, by_role(Then::GoOn));
    assert!(!refusal.lasts());
    assert_eq!(
        refusal.to_string(),
        "2 of at most 2 workers of the role `developer` are at work. Go on with your own work and ask again later, or do it by yourself."
    );
    // A spawn that only waits is another one as well, and its place gets free.
    let waits = team(&[
        started(1, Some(0), "developer-1"),
        let_through(1, "researcher"),
    ]);
    let refusal = asked_in(&of_two, &waits, 1, "tester", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Concurrent {
            full: full(2, 2),
            then: Then::GoOn
        }
    );
}

#[test]
fn a_run_starts_no_more_workers_than_it_may_over_its_life() {
    let mut facts = Vec::new();
    for n in 1..=9 {
        facts.push(started(n, Some(0), &format!("tester-{n}")));
        facts.push(Fact::Ended(agent(n)));
    }
    let all = team(&facts);
    assert_eq!(all.at_once(), 0);
    let refusal = asked(&all, 0, "tester", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Workers {
            full: full(9, 9),
            unseen: 0
        }
    );
    assert!(refusal.lasts());
    facts.truncate(16);
    let granted = asked(&team(&facts), 0, "tester", Way::Tool);
    assert_eq!(
        granted.map(|granted| granted.name),
        Ok(Some(name("tester-9")))
    );
    // A spawn that has not shown its worker fills the bound, and may still leave its place.
    facts.push(let_through(1, "researcher"));
    let refusal = asked(&team(&facts), 0, "tester", Way::Tool).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Workers {
            full: full(9, 9),
            unseen: 1
        }
    );
    assert!(!refusal.lasts());
    assert_eq!(
        refusal.to_string(),
        "This run has started 9 workers of the 9 that it may start in all. 1 of them did not show yet. Ask again later: one that fails leaves its place."
    );
    facts.push(over(1, ToolOutcome::Failed));
    assert!(asked(&team(&facts), 0, "tester", Way::Tool).is_ok());
}

#[test]
fn an_agent_that_ended_goes_on_only_where_a_place_is_free() {
    let one = bounds_with(|fields| fields.concurrent = 1);
    let mut team = team(&[
        started(1, Some(0), "developer-1"),
        Fact::Ended(agent(1)),
        started(2, Some(0), "tester-1"),
    ]);
    let refusal = goes_on(&one, &team, Phase::Goes, agent(1)).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Concurrent {
            full: full(1, 1),
            then: Then::Wait
        }
    );
    // The question alone changes nothing, and one that holds its place has it.
    assert_eq!(team.at_once(), 1);
    assert_eq!(goes_on(&one, &team, Phase::Goes, agent(2)), Ok(()));
    assert_eq!(goes_on(&one, &team, Phase::Goes, agent(0)), Ok(()));
    team.hears(&Fact::Ended(agent(2)));
    assert_eq!(goes_on(&one, &team, Phase::Goes, agent(1)), Ok(()));
    team.hears(&Fact::GoesOn(agent(1)));
    assert_eq!(team.at_once(), 1);
    // The place of its role has to be free as well.
    tell(
        &mut team,
        &[started(3, Some(0), "tester-2"), Fact::Ended(agent(1))],
    );
    assert_eq!(
        goes_on(&bounds(), &team, Phase::Goes, agent(2)),
        Err(Refusal::Role {
            role: role("tester"),
            full: full(1, 1),
            then: Then::Wait
        })
    );
    // An agent that is not of the run.
    assert_eq!(
        goes_on(&bounds(), &team, Phase::Goes, agent(9)),
        Err(Refusal::NotOfTheRun)
    );
}

#[test]
fn a_name_is_given_once() {
    let next = |facts: &[Fact], of: &str| {
        let granted = asked(&team(facts), 0, of, Way::Tool).expect("a place");
        granted.name.expect("a name").as_str().to_owned()
    };
    let ended = [
        started(1, Some(0), "developer-1"),
        started(2, Some(0), "developer-4"),
        Fact::Ended(agent(1)),
        Fact::Ended(agent(2)),
    ];
    assert_eq!(next(&ended, "developer"), "developer-5");
    assert_eq!(next(&ended, "tester"), "tester-1");
    let highest = [
        started(1, Some(0), "developer-1"),
        started(2, Some(0), "developer-4294967295"),
    ];
    assert_eq!(next(&highest, "developer"), "developer-2");
    // Two long roles that are alike up to the cut still give two names.
    let (long, other) = ("a".repeat(64), format!("{}b", "a".repeat(63)));
    let bounds = bounds_with(|fields| {
        fields.roles = vec![
            bound(&long, 3, Hosting::OwnSession, false),
            bound(&other, 3, Hosting::OwnSession, false),
        ];
        fields.verify = Vec::new();
    });
    let mut team = team(&[]);
    let mut names = Vec::new();
    for (n, of) in [(1, &long), (2, &other)] {
        let granted = asked_in(&bounds, &team, 0, of, Way::Tool).expect("a place");
        let name = granted.name.expect("a name");
        team.hears(&Fact::Started {
            agent: agent(n),
            name: name.clone(),
            role: Some(granted.role),
            part: Part::Own { parent: agent(0) },
        });
        names.push(name);
    }
    assert_eq!(names[0].as_str().len(), 55);
    assert_ne!(names[0], names[1]);
}

#[test]
fn a_fact_that_comes_twice_or_late_changes_nothing() {
    let mut story = vec![
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        native(1, Some("researcher")),
        over(2, ToolOutcome::Failed),
        started(2, Some(0), "developer-1"),
        Fact::SaysDone(agent(2)),
    ];
    story.extend(reviewer(3, 2, "reviewer-1"));
    story.extend([
        Fact::ReviewFinished {
            reviewer: agent(3),
            findings: true,
        },
        Fact::Ended(agent(3)),
        Fact::Ended(agent(2)),
        Fact::SessionOver(session(0)),
    ]);
    let twice: Vec<_> = story
        .iter()
        .flat_map(|fact| [fact.clone(), fact.clone()])
        .collect();
    assert_eq!(team(&twice), team(&story));
    // The end of an agent that comes before its start.
    let late = team(&[Fact::Ended(agent(1)), started(1, Some(0), "tester-1")]);
    assert_eq!((late.at_once(), late.ever()), (0, 1));
    // One that went on before its start came.
    let on = [
        Fact::Ended(agent(1)),
        Fact::GoesOn(agent(1)),
        started(1, Some(0), "tester-1"),
    ];
    assert_eq!(team(&on).at_once(), 1);
    // What an agent says that ended takes no place.
    let said = team(&[
        started(1, Some(0), "tester-1"),
        Fact::Ended(agent(1)),
        Fact::SaysDone(agent(1)),
    ]);
    assert_eq!(said.at_once(), 0);
    // An end that did not stand.
    let again = team(&[
        started(1, Some(0), "tester-1"),
        Fact::Ended(agent(1)),
        Fact::GoesOn(agent(1)),
    ]);
    assert_eq!(again.at_once(), 1);
}

#[test]
fn the_word_of_a_harness_names_a_role_letter_for_letter() {
    let bounds = bounds();
    let named = |text: &str| {
        let reported = ReportedName::from_reported(text).expect("a word");
        bounds.named(&reported).map(|role| role.as_str())
    };
    assert_eq!(named("researcher"), Some("researcher"));
    for other in ["Researcher", "researchers", "Explore", "tool:researcher"] {
        assert_eq!(named(other), None);
    }
}

#[test]
fn a_definition_gives_no_run_without_a_bound() {
    let refused = |change: &dyn Fn(&mut BoundsFields)| {
        let mut fields = fields();
        change(&mut fields);
        Bounds::new(fields).expect_err("no bounds")
    };
    let number = |name, most| BoundsError::Number { name, most };
    for wrong in [0, u32::MAX] {
        assert_eq!(
            refused(&|fields| fields.depth = wrong),
            number("depth", DEPTH_MOST)
        );
        assert_eq!(
            refused(&|fields| fields.concurrent = wrong),
            number("concurrent", CONCURRENT_MOST)
        );
        assert_eq!(
            refused(&|fields| fields.workers = wrong),
            number("workers", WORKERS_MOST)
        );
        assert_eq!(
            refused(&|fields| fields.roles[1].most = wrong),
            number("max", CONCURRENT_MOST)
        );
    }
    assert_eq!(refused(&|fields| fields.roles.clear()), BoundsError::NoRole);
    assert_eq!(
        refused(&|fields| fields.roles[2].role = role("developer")),
        BoundsError::Twice(role("developer"))
    );
    assert_eq!(
        refused(&|fields| fields.roles[0].worktree = true),
        BoundsError::WorktreeInSession(role("researcher"))
    );
    for on in ["researcher", "gardener"] {
        assert_eq!(
            refused(&|fields| fields.verify[0].on = role(on)),
            BoundsError::VerifyOn(role(on))
        );
    }
    assert_eq!(
        refused(&|fields| fields.verify[0].by = role("developer")),
        BoundsError::VerifyBy(role("developer"))
    );
    assert_eq!(
        refused(&|fields| {
            let again = fields.verify[0].clone();
            fields.verify.push(again);
        }),
        BoundsError::VerifyBy(role("reviewer"))
    );
    let bounds = bounds();
    let by: Vec<_> = bounds.reviewers(&role("developer")).collect();
    assert_eq!(by, [&role("reviewer")]);
    assert_eq!(bounds.reviewers(&role("tester")).count(), 0);
}

/// Every way to write the hosting, the isolation and the check of a role, with every way that its role file
/// says the hosting: what the registry loads gives bounds, and what it refuses would have given none.
#[test]
fn a_swarm_that_loads_gives_the_bounds_of_a_run() {
    let mut loaded = 0;
    for hosting in ["", ", hosting: in-session", ", hosting: own-session"] {
        for isolation in ["", ", isolation: worktree"] {
            for verify in ["", "verify: [{ role: reviewer, on: developer.done }]\n"] {
                for role in ["", "hosting: in-session\n", "hosting: own-session\n"] {
                    let swarm = format!(
                        "coordinator: {{ role: lead }}\nworkers: [{{ role: developer, max: 2{hosting}{isolation} }}]\n{verify}limits: {{ wall_clock: 1s }}\n"
                    );
                    let home = Path::new("home");
                    let memory = Memory::new();
                    memory.write(&home.join("swarms").join("small.yaml"), swarm.as_bytes());
                    memory.write(
                        &home.join("roles").join("developer.md"),
                        format!("---\n{role}tools: [read]\n---\n").as_bytes(),
                    );
                    let kinds = Kinds::new().with(RoleKind).with(SwarmKind);
                    let snapshot = load(&kinds, &[Root::Home(home.to_owned())], &memory);
                    let swarms = snapshot.all::<SwarmKind>();
                    let Some(one) = swarms.first() else {
                        assert!(hosting.ends_with("in-session"), "{swarm}");
                        continue;
                    };
                    loaded += 1;
                    let of = |name: &RoleName| role_of(&snapshot, &one.origin, name);
                    let bounds = Bounds::of(&one.definition, of, at(0)).expect("bounds");
                    let fields = bounds.fields();
                    assert_eq!(
                        (fields.depth, fields.concurrent, fields.workers),
                        (2, 3, 40)
                    );
                    assert_eq!(fields.until, at(1_000));
                    assert_eq!(fields.roles.len(), 1);
                    assert_eq!(fields.roles[0].most, 2);
                    assert_eq!(fields.roles[0].worktree, !isolation.is_empty());
                    let by: Vec<_> = bounds.reviewers(&fields.roles[0].role).collect();
                    assert_eq!(by.len(), usize::from(!verify.is_empty()));
                }
            }
        }
    }
    // In a session of the parent there is neither a worktree nor a check.
    assert_eq!(loaded, 3 * 2 * 2 * 3 - 3 * 3);
}
