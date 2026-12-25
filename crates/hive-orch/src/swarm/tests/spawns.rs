//! Native spawns: what the harness reports of them, in the orders in which it does.

use super::*;

/// A second role in the session of the agent that asks.
fn two_roles() -> Bounds {
    bounds_with(|fields| {
        fields
            .roles
            .push(bound("scout", 1, Hosting::InSession, false));
    })
}

/// How many count for a role within `bounds`, and how many of them may be of another.
fn of_role_in(bounds: &Bounds, team: &Team, of: &str) -> (u32, u32) {
    let count = team.of_role(bounds.role(&role(of)).expect("a role"));
    (count.now, count.unknown)
}

#[test]
fn a_spawn_holds_its_place_until_its_worker_shows_or_its_call_fails() {
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        let_through(3, "researcher"),
    ]);
    let none = Err(Refusal::Role {
        role: role("researcher"),
        full: full(3, 3),
        then: Then::Wait,
    });
    assert_eq!(asked(&team, 0, "researcher", Way::Native), none);
    // The worker of one shows: the place is the same one, and the role is that of the spawn.
    team.hears(&native(1, Some("researcher")));
    assert_eq!((team.at_once(), team.ever(), team.unseen()), (3, 3, 2));
    assert_eq!(
        team.member(agent(1)).unwrap().role,
        Some(role("researcher"))
    );
    assert_eq!(asked(&team, 0, "researcher", Way::Native), none);
    // The call of another failed. Nobody says which of the calls the worker came of, so the places of two are
    // still held beside it.
    team.hears(&over(3, ToolOutcome::Failed));
    assert_eq!((team.at_once(), team.ever()), (3, 3));
    // What is told again takes no place again, for a call that is over as for one that waits.
    for n in 1..=3 {
        team.hears(&let_through(n, "researcher"));
    }
    assert_eq!((team.at_once(), team.ever()), (3, 3));
    team.hears(&Fact::Ended(agent(1)));
    assert_eq!((team.at_once(), team.ever()), (2, 3));
    // No worker showed since, so these two give back a place each.
    team.hears(&over(1, ToolOutcome::Failed));
    assert_eq!((team.at_once(), team.ever()), (1, 2));
    team.hears(&over(2, ToolOutcome::Interrupted));
    assert_eq!((team.at_once(), team.ever()), (0, 1));
}

#[test]
fn a_call_that_went_well_gives_no_place_back() {
    // In the background the call is over at the launch, and the worker may show after that.
    let one = bounds_with(|fields| fields.concurrent = 1);
    let mut team = team(&[let_through(1, "researcher"), over(1, ToolOutcome::Ok)]);
    assert_eq!((team.at_once(), team.unseen()), (1, 1));
    assert!(asked_in(&one, &team, 0, "developer", Way::Tool).is_err());
    team.hears(&native(1, Some("researcher")));
    assert_eq!((team.at_once(), team.unseen()), (1, 0));
    team.hears(&Fact::Ended(agent(1)));
    assert_eq!((team.at_once(), team.ever()), (0, 1));
    // The late start of one takes no place of another that still waits.
    let two = self::team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        over(1, ToolOutcome::Ok),
        native(1, Some("researcher")),
    ]);
    assert_eq!((two.at_once(), two.unseen()), (2, 1));
}

#[test]
fn a_call_that_never_ran_gives_back_its_own_place() {
    let two = |outcome| {
        let team = team(&[
            let_through(1, "researcher"),
            let_through(2, "researcher"),
            native(1, Some("researcher")),
            over(2, outcome),
        ]);
        (team.at_once(), team.ever())
    };
    // It was refused, so the worker is that of the other call.
    assert_eq!(two(ToolOutcome::Refused), (1, 1));
    // It ran, so the worker may have been its own.
    assert_eq!(two(ToolOutcome::Failed), (2, 2));
    assert_eq!(two(ToolOutcome::Interrupted), (2, 2));
}

#[test]
fn a_call_that_failed_has_no_worker_that_showed_before_it() {
    // The worker showed before the second call was made, so it is that of the first.
    let team = team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        native(1, Some("researcher")),
        let_through(3, "researcher"),
        over(3, ToolOutcome::Failed),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    // The first that showed since is taken for a call that failed, so the later one is left for a later call.
    let team = self::team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        native(1, Some("researcher")),
        let_through(3, "researcher"),
        native(2, Some("researcher")),
        over(2, ToolOutcome::Failed),
        over(3, ToolOutcome::Failed),
    ]);
    assert_eq!(team.unseen(), 1);
    assert_eq!(team.at_once(), 3);
}

#[test]
fn a_call_that_fails_beside_workers_that_all_showed_holds_nothing() {
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        native(1, Some("researcher")),
        native(2, Some("researcher")),
        Fact::Ended(agent(1)),
        over(1, ToolOutcome::Failed),
    ]);
    assert_eq!((team.at_once(), team.ever()), (1, 2));
    // Nor does one that is tried again.
    let again = [
        let_through(3, "researcher"),
        over(3, ToolOutcome::Failed),
        let_through(4, "researcher"),
        native(3, Some("researcher")),
        over(4, ToolOutcome::Ok),
    ];
    let mut one_moment = team.clone();
    for (when, fact) in (1..).zip(&again) {
        team.apply(fact, at(when));
    }
    assert_eq!((team.at_once(), team.ever(), team.unseen()), (2, 3, 0));
    // Where all of it was at one moment the worker may be that of either call.
    tell(&mut one_moment, &again);
    assert_eq!((one_moment.at_once(), one_moment.unseen()), (3, 1));
}

#[test]
fn a_word_that_names_no_role_takes_the_place_of_a_spawn_that_waits() {
    let mut team = team(&[let_through(1, "researcher"), native(1, None)]);
    // One role waited, so the role is sure.
    assert_eq!((team.at_once(), team.ever()), (1, 1));
    assert_eq!(of_role(&team, "researcher"), (1, 0));
    assert_eq!(
        team.member(agent(1)).unwrap().role,
        Some(role("researcher"))
    );
    team.hears(&Fact::Ended(agent(1)));
    assert_eq!(team.at_once(), 0);
    assert_eq!(of_role(&team, "researcher"), (0, 0));
}

#[test]
fn a_worker_of_one_of_several_roles_counts_for_each_and_leaves_their_spawns() {
    let bounds = two_roles();
    let of = |team: &Team| ["researcher", "scout"].map(|role| of_role_in(&bounds, team, role));
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(1, None),
    ]);
    // It may be either, so both spawns wait on.
    assert_eq!((team.at_once(), team.ever(), team.unseen()), (3, 3, 2));
    assert_eq!(team.member(agent(1)).unwrap().role, None);
    assert_eq!(of(&team), [(2, 1), (2, 1)]);
    assert_eq!(of_role_in(&bounds, &team, "developer"), (0, 0));
    let refusal = asked_in(&bounds, &team, 0, "scout", Way::Native).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "2 of at most 1 worker of the role `scout` are at work. The role of 1 of them is not known, so it counts for each role that it may be. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
    team.hears(&Fact::Ended(agent(1)));
    assert_eq!((team.at_once(), of(&team)), (2, [(1, 0), (1, 0)]));
    // The other shows by its name. The place of the first stays held until nothing runs.
    team.hears(&native(2, Some("researcher")));
    assert_eq!((team.at_once(), of(&team)), (2, [(1, 0), (1, 0)]));
    assert_eq!(after_the_turn(&team), (0, 3));
}

#[test]
fn a_call_that_failed_may_have_had_a_worker_without_a_role() {
    let bounds = two_roles();
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(1, None),
        over(2, ToolOutcome::Failed),
    ]);
    // The worker may be that of the failed call: then the other is still to come.
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    // It counts for each role now, beside the spawn that waits.
    assert_eq!(of_role_in(&bounds, &team, "researcher"), (2, 1));
    assert_eq!(of_role_in(&bounds, &team, "scout"), (1, 1));
    team.hears(&Fact::SessionOver(session(0)));
    assert_eq!((team.at_once(), team.unseen()), (0, 0));
    // One that never ran had none, and the place of the other stays held.
    let refused = self::team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(1, None),
        over(2, ToolOutcome::Refused),
    ]);
    assert_eq!((refused.at_once(), refused.unseen()), (2, 1));
}

#[test]
fn a_worker_of_no_spawn_counts_for_each_role_in_a_session() {
    let bounds = two_roles();
    // Nobody asked Hive for it, whatever its type is called.
    for kind in [None, Some("researcher")] {
        let team = team(&[native(1, kind)]);
        assert_eq!((team.at_once(), team.ever()), (1, 1));
        assert_eq!(team.member(agent(1)).unwrap().role, None);
        for of in ["researcher", "scout"] {
            assert_eq!(of_role_in(&bounds, &team, of), (1, 1));
        }
        assert_eq!(of_role_in(&bounds, &team, "tester"), (0, 0));
    }
    // One with a session of its own and no role counts for the roles that have one.
    let own = Fact::Started {
        agent: agent(1),
        name: name("helper"),
        role: None,
        part: Part::Own { parent: agent(0) },
    };
    let team = team(&[own]);
    assert_eq!(of_role_in(&bounds, &team, "tester"), (1, 1));
    assert_eq!(of_role_in(&bounds, &team, "scout"), (0, 0));
}

#[test]
fn a_worker_within_a_worker_stands_below_the_one_that_asked() {
    let bounds = bounds_with(|fields| fields.workers = 99);
    let depth = |team: &Team, by| asked_in(&bounds, team, by, "researcher", Way::Native);
    // The harness names the coordinator as the parent of the second as well.
    let mut team = team(&[
        let_through(1, "researcher"),
        native(1, Some("researcher")),
        let_in(0, 2, 1, "researcher"),
        native(2, Some("researcher")),
    ]);
    let sure = |least, most| Some(Depth { least, most });
    assert_eq!(team.member(agent(1)).unwrap().depth, sure(1, 1));
    assert_eq!(team.member(agent(2)).unwrap().depth, sure(2, 2));
    assert_eq!(depth(&team, 2), Err(Refusal::Depth(full(2, 3))));
    assert_eq!(team.at_once(), 2);
    // The coordinator and the first worker both asked, and one worker shows: it may be two deep.
    team.hears(&Fact::Ended(agent(2)));
    tell(
        &mut team,
        &[
            let_through(3, "researcher"),
            let_in(0, 4, 1, "researcher"),
            native(3, Some("researcher")),
        ],
    );
    assert_eq!(team.member(agent(3)).unwrap().depth, sure(1, 2));
    let refusal = depth(&team, 3).unwrap_err();
    assert_eq!(
        refusal,
        Refusal::Depth(Full {
            most: 2,
            now: 3,
            unknown: 1,
            for_person: 0,
        })
    );
    // One that came of no spawn may be below any agent of its session, and of no other one.
    let wild = self::team(&[
        started(9, Some(0), "developer-1"),
        native_in(9, 8, 9, None),
        native(1, None),
        native(2, None),
    ]);
    assert_eq!(wild.member(agent(1)).unwrap().depth, sure(1, 1));
    assert_eq!(wild.member(agent(2)).unwrap().depth, sure(1, 2));
}

#[test]
fn what_runs_in_a_session_ends_with_it() {
    let mut team = team(&[
        started(1, Some(0), "developer-1"),
        let_in(1, 1, 1, "researcher"),
        let_in(1, 2, 1, "researcher"),
        native_in(1, 2, 1, Some("researcher")),
        let_through(1, "researcher"),
        native(3, Some("researcher")),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (4, 1));
    assert_eq!(team.ever(), 4);
    team.hears(&Fact::SessionOver(session(1)));
    // The one that did not show may have started, so it counts among all that ever did.
    assert_eq!(team.ever(), 4);
    // The worker itself goes on in its next session, and so does what runs in another one.
    assert_eq!((team.at_once(), team.unseen()), (2, 0));
    assert_eq!(team.member(agent(1)).unwrap().stands, Stands::Works);
    assert_eq!(team.member(agent(2)).unwrap().stands, Stands::Ended);
    // The start of a worker that comes after the end of its session.
    team.hears(&native_in(1, 4, 1, Some("researcher")));
    assert_eq!(team.member(agent(4)).unwrap().stands, Stands::Ended);
    assert_eq!((team.at_once(), team.ever()), (2, 4));
    team.hears(&native_in(1, 7, 1, None));
    assert_eq!((team.at_once(), team.ever()), (2, 5));
    // The session goes on. Its workers do not come back, and a new one holds a place.
    team.apply(&Fact::SessionGoesOn(session(1)), at(2));
    assert_eq!(team.at_once(), 2);
    team.apply(&native_in(1, 5, 1, Some("researcher")), at(3));
    assert_eq!(team.at_once(), 3);
    // One of the session as it was before is known by its time.
    team.hears(&native_in(1, 8, 1, Some("researcher")));
    assert_eq!(team.at_once(), 3);
    // A spawn that was let through says as well that the session goes on.
    team.apply(&Fact::SessionOver(session(1)), at(4));
    team.apply(&let_in(1, 6, 1, "researcher"), at(5));
    team.apply(&native_in(1, 6, 1, Some("researcher")), at(6));
    assert_eq!((team.at_once(), team.unseen()), (3, 0));
}

#[test]
fn a_worker_that_ended_before_it_showed_leaves_the_place_of_its_spawn() {
    let bounds = two_roles();
    let team = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        Fact::Ended(agent(1)),
        native(1, Some("researcher")),
    ]);
    assert_eq!((team.at_once(), team.ever(), team.unseen()), (1, 2, 1));
    assert_eq!(of_role_in(&bounds, &team, "scout"), (1, 0));
}

/// What a team says once a turn of the coordinator ended at an instant after everything else, with no worker
/// running on: the places that are taken, and all that ever started.
fn after_the_turn(team: &Team) -> (u32, u32) {
    let mut team = team.clone();
    team.apply(&Fact::NothingRuns(session(0)), at(9));
    assert_eq!(team.unseen(), 0);
    (team.at_once(), team.ever())
}

#[test]
fn a_turn_that_ends_with_no_worker_frees_what_nobody_can_tell() {
    let bounds = bounds_with(|fields| (fields.depth, fields.concurrent) = (3, 2));
    let researcher = Some("researcher");
    // A turn was cut off while its workers worked. In a session that was started by hand nothing tells of them
    // again.
    let cut_off = team(&[
        let_through(1, "researcher"),
        native(1, researcher),
        let_through(2, "researcher"),
        native(2, researcher),
        over(1, ToolOutcome::Interrupted),
        over(2, ToolOutcome::Interrupted),
    ]);
    // The start of one is told after the end of its call.
    let late = team(&[
        let_through(1, "researcher"),
        over(1, ToolOutcome::Interrupted),
        native(1, researcher),
    ]);
    // Of two calls one failed, and it is not known whose worker the other one is.
    let one_of_two = team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        native(1, researcher),
        over(2, ToolOutcome::Failed),
        Fact::Ended(agent(1)),
    ]);
    // A worker asked for one, and the harness refused that without a word.
    let within = team(&[
        let_through(1, "researcher"),
        native(1, researcher),
        let_in(0, 2, 1, "researcher"),
        Fact::Ended(agent(1)),
    ]);
    for (team, held) in [(cut_off, 2), (late, 1), (one_of_two, 1), (within, 1)] {
        let ever = team.ever();
        assert_eq!(team.at_once(), held);
        // A spawn whose worker never showed may have had one, so it counts among all that ever started.
        assert_eq!(after_the_turn(&team), (0, ever));
        if held == 2 {
            assert!(asked_in(&bounds, &team, 0, "tester", Way::Tool).is_err());
        }
    }
}

#[test]
fn a_turn_that_ends_leaves_what_began_after_it_and_beside_it() {
    let researcher = Some("researcher");
    let mut team = team(&[
        started(1, Some(0), "developer-1"),
        native_in(1, 5, 1, researcher),
        let_through(1, "researcher"),
        native(2, researcher),
        let_through(2, "researcher"),
    ]);
    // The word of the turn is told only after another worker began and a spawn was let through.
    team.apply(&let_through(3, "researcher"), at(5));
    team.apply(&native(3, researcher), at(6));
    team.apply(&let_through(4, "researcher"), at(7));
    assert_eq!((team.at_once(), team.unseen()), (6, 2));
    team.apply(&Fact::NothingRuns(session(0)), at(4));
    // Those before it are over. The developer and the worker in its session go on, and so does what is new.
    assert_eq!((team.at_once(), team.unseen(), team.ever()), (4, 1, 6));
    assert_eq!(team.member(agent(2)).unwrap().stands, Stands::Ended);
    assert_eq!(team.member(agent(3)).unwrap().stands, Stands::Works);
    assert_eq!(team.member(agent(5)).unwrap().stands, Stands::Works);
    // It is told again, and changes nothing.
    let before = team.clone();
    team.apply(&Fact::NothingRuns(session(0)), at(4));
    assert_eq!(team, before);
    // The start of the one before it comes at last: it takes no place, and was counted already.
    team.apply(&native(4, researcher), at(3));
    assert_eq!((team.at_once(), team.unseen(), team.ever()), (4, 1, 6));
    team.apply(&native(6, researcher), at(8));
    assert_eq!((team.at_once(), team.unseen(), team.ever()), (4, 0, 6));
}

#[test]
fn a_start_that_is_told_late_takes_no_place_of_another_spawn() {
    let researcher = Some("researcher");
    let told = |facts: &[(i64, Fact)]| {
        let mut team = team(&[]);
        facts
            .iter()
            .for_each(|(when, fact)| team.apply(fact, at(*when)));
        team
    };
    // The call of the first failed. The second was let through after that.
    let mut team = told(&[
        (1, let_through(1, "researcher")),
        (3, over(1, ToolOutcome::Failed)),
        (4, let_through(2, "researcher")),
        (2, native(1, researcher)),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    assert_eq!(
        team.member(agent(1)).unwrap().role,
        Some(role("researcher"))
    );
    team.apply(&Fact::Ended(agent(1)), at(3));
    assert_eq!((team.at_once(), team.unseen()), (1, 1));
    // The second was let through before the first failed, and is still to come.
    let mut team = told(&[
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (3, over(1, ToolOutcome::Interrupted)),
        (2, native(1, researcher)),
        (3, Fact::Ended(agent(1))),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (1, 1));
    // One that began after the end of that call is the one of the second.
    team.apply(&native(2, researcher), at(4));
    assert_eq!((team.at_once(), team.unseen()), (1, 0));
    // Nobody let the first through, and it is told after a spawn that came later.
    let team = told(&[
        (5, let_through(1, "researcher")),
        (4, native(1, researcher)),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    // Where two spawns wait and two workers began before the second, one of them came of neither.
    let team = told(&[
        (1, let_through(1, "researcher")),
        (5, let_through(2, "researcher")),
        (2, native(1, researcher)),
        (3, native(2, researcher)),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (3, 1));
}

#[test]
fn a_worker_whose_role_is_not_known_takes_no_spawn_that_came_after_it() {
    let bounds = two_roles();
    let mut team = team(&[]);
    for (when, fact) in [
        (1, let_through(1, "researcher")),
        (5, let_through(2, "scout")),
        (2, native(1, None)),
    ] {
        team.apply(&fact, at(when));
    }
    // The scout was let through after it began, so it is the researcher.
    assert_eq!(of_role_in(&bounds, &team, "researcher"), (1, 0));
    assert_eq!(of_role_in(&bounds, &team, "scout"), (1, 0));
    // The first call failed and two may have been its worker: a start is told late, of a type with no name.
    let mut team = self::team(&[]);
    for (when, fact) in [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "scout")),
        (4, over(1, ToolOutcome::Failed)),
        (3, native(1, None)),
    ] {
        team.apply(&fact, at(when));
    }
    assert_eq!(team.member(agent(1)).unwrap().role, None);
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    assert_eq!(of_role_in(&bounds, &team, "researcher"), (1, 1));
    assert_eq!(of_role_in(&bounds, &team, "scout"), (2, 1));
}

#[test]
fn a_native_worker_goes_on_after_its_stop_in_a_place_of_its_own() {
    let one = bounds_with(|fields| fields.roles[0].most = 1);
    let mut team = team(&[
        let_through(1, "researcher"),
        native(1, Some("researcher")),
        Fact::Ended(agent(1)),
    ]);
    let may = |team: &Team| goes_on(&one, team, Phase::Goes, agent(1));
    assert_eq!(may(&team), Ok(()));
    // Another has the place of its role.
    let mut taken = team.clone();
    taken.hears(&let_through(2, "researcher"));
    let refusal = may(&taken).unwrap_err();
    assert!(matches!(refusal, Refusal::Role { .. }), "{refusal}");
    // It works again, and holds the place until a turn ends with no worker running on.
    team.apply(&Fact::GoesOn(agent(1)), at(2));
    assert_eq!(team.at_once(), 1);
    assert_eq!(of_role(&team, "researcher"), (1, 0));
    assert!(asked_in(&one, &team, 0, "researcher", Way::Native).is_err());
    assert_eq!(after_the_turn(&team), (0, 1));
    // Its first end may be told only after that, where the end of a turn said it before.
    let mut late = self::team(&[let_through(1, "researcher"), native(1, None)]);
    late.apply(&Fact::NothingRuns(session(0)), at(3));
    late.apply(&Fact::GoesOn(agent(1)), at(4));
    late.apply(&Fact::Ended(agent(1)), at(2));
    assert_eq!(late.at_once(), 1);
    late.apply(&Fact::Ended(agent(1)), at(5));
    assert_eq!(late.at_once(), 0);
    // An act from before its end is told late.
    let mut ended = self::team(&[let_through(1, "researcher"), native(1, None)]);
    ended.apply(&Fact::Ended(agent(1)), at(3));
    ended.apply(&Fact::GoesOn(agent(1)), at(2));
    assert_eq!(ended.at_once(), 0);
    // So is one from before the moment at which nothing ran.
    ended.apply(&Fact::NothingRuns(session(0)), at(6));
    ended.apply(&Fact::GoesOn(agent(1)), at(5));
    assert_eq!(ended.at_once(), 0);
    // With its session it has nothing to go on in, until the session goes on.
    ended.apply(&Fact::SessionOver(session(0)), at(7));
    assert_eq!(may(&ended), Err(Refusal::AskerEnded));
    ended.apply(&Fact::GoesOn(agent(1)), at(8));
    assert_eq!(ended.at_once(), 0);
    ended.apply(&Fact::SessionGoesOn(session(0)), at(8));
    assert_eq!(may(&ended), Ok(()));
}

#[test]
fn a_worker_of_no_known_role_counts_for_each_again_once_it_goes_on() {
    let bounds = two_roles();
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(1, None),
        Fact::Ended(agent(1)),
    ]);
    assert_eq!(of_role_in(&bounds, &team, "scout"), (1, 0));
    team.hears(&Fact::GoesOn(agent(1)));
    assert_eq!((team.at_once(), team.unseen()), (3, 2));
    // It is one of the two, and both spawns are held.
    assert_eq!(of_role_in(&bounds, &team, "scout"), (2, 1));
    assert_eq!(of_role_in(&bounds, &team, "researcher"), (2, 1));
}

#[test]
fn a_call_that_is_asked_for_again_gets_the_same_answer() {
    let one = bounds_with(|fields| {
        fields.concurrent = 1;
        let scout = bound("scout", 1, Hosting::InSession, false);
        fields.roles.push(scout);
    });
    let team = team(&[
        let_through(1, "researcher"),
        started(9, Some(0), "developer-1"),
        Fact::SaysDone(agent(9)),
        Fact::GoesOn(agent(9)),
    ]);
    let asks = |by: u8, of: &str, number: u8, phase| {
        let (of, call) = (role(of), call(number));
        let ask = Ask {
            by: agent(by),
            role: Some(&of),
            way: Way::Native,
            call: Some(&call),
        };
        admit(&one, &team, phase, &ask, at(0)).map(|granted| granted.depth)
    };
    assert_eq!(asks(0, "researcher", 1, Phase::Goes), Ok(1));
    // Another call has no place, nor has another role or another agent by the same, and a run that stops starts
    // nobody.
    for (by, of, number) in [(0, "researcher", 2), (0, "scout", 1), (9, "researcher", 1)] {
        let refusal = asks(by, of, number, Phase::Goes).unwrap_err();
        assert!(matches!(refusal, Refusal::Concurrent { .. }), "{refusal}");
    }
    for (phase, refusal) in [
        (Phase::Paused, Refusal::Paused),
        (Phase::Stopping, Refusal::Stopping),
    ] {
        assert_eq!(asks(0, "researcher", 1, phase), Err(refusal));
    }
    // Once it is over it holds none any more.
    let mut team = team.clone();
    team.hears(&over(1, ToolOutcome::Refused));
    let (of, call) = (role("researcher"), call(1));
    let ask = Ask {
        by: agent(0),
        role: Some(&of),
        way: Way::Native,
        call: Some(&call),
    };
    assert!(admit(&one, &team, Phase::Goes, &ask, at(0)).is_err());
}

#[test]
fn a_worker_that_may_be_of_a_failed_call_is_sure_of_no_role() {
    let bounds = two_roles();
    let told = |facts: &[(i64, Fact)]| {
        let mut team = team(&[]);
        facts
            .iter()
            .for_each(|(when, fact)| team.apply(fact, at(*when)));
        team
    };
    let of = |team: &Team| ["researcher", "scout"].map(|role| of_role_in(&bounds, team, role));
    let let_both = [
        (1, let_through(1, "researcher")),
        (2, let_through(2, "scout")),
    ];
    // Both calls were cut off, and nobody heard of a worker until then.
    let mut team = told(&let_both);
    for call in [1, 2] {
        team.apply(&over(call, ToolOutcome::Interrupted), at(6));
    }
    assert_eq!(team.at_once(), 0);
    team.apply(&native(2, None), at(4));
    team.apply(&native(1, None), at(5));
    assert_eq!((team.at_once(), of(&team)), (2, [(2, 2), (2, 2)]));
    assert_eq!(team.member(agent(1)).unwrap().role, None);
    // One call was cut off. The worker that showed first may be its own or the scout.
    let mut team = told(&let_both);
    team.apply(&over(1, ToolOutcome::Interrupted), at(6));
    team.apply(&native(2, None), at(3));
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
    // The next may be either as well, so the place of the scout stays held.
    team.apply(&native(1, None), at(4));
    assert_eq!((team.at_once(), team.unseen()), (3, 1));
    assert_eq!(of(&team), [(2, 2), (3, 2)]);
    // One that began after the end of the call is the scout.
    let mut team = told(&let_both);
    team.apply(&over(1, ToolOutcome::Interrupted), at(3));
    team.apply(&native(2, None), at(4));
    assert_eq!((team.at_once(), of(&team)), (1, [(0, 0), (1, 0)]));
    // At the same moment it may be either.
    let mut team = told(&let_both);
    team.apply(&over(1, ToolOutcome::Interrupted), at(4));
    team.apply(&native(2, None), at(4));
    assert_eq!((team.at_once(), of(&team)), (2, [(1, 1), (2, 1)]));
}

#[test]
fn a_worker_of_no_known_role_goes_on_only_where_each_role_has_a_place_for_it() {
    let bounds = two_roles();
    let mut team = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(2, None),
        native(1, Some("researcher")),
        Fact::Ended(agent(2)),
    ]);
    let may = |team: &Team| goes_on(&bounds, team, Phase::Goes, agent(2));
    // The place of a scout is held still.
    assert!(matches!(may(&team), Err(Refusal::Role { role, .. }) if role == self::role("scout")));
    team.apply(&Fact::NothingRuns(session(0)), at(5));
    assert_eq!(may(&team), Ok(()));
    team.apply(&let_through(3, "scout"), at(6));
    assert!(matches!(may(&team), Err(Refusal::Role { role, .. }) if role == self::role("scout")));
}

#[test]
fn a_call_that_was_over_before_it_was_let_through_takes_no_place() {
    let mut team = team(&[over(1, ToolOutcome::Refused), let_through(1, "researcher")]);
    assert_eq!((team.at_once(), team.ever()), (0, 0));
    // One of the same role and a later number is another call.
    team.hears(&let_through(2, "researcher"));
    assert_eq!(team.at_once(), 1);
}

#[test]
fn a_spawn_that_is_let_through_says_that_its_session_goes_on() {
    let mut team = team(&[]);
    for (when, fact) in [
        (1, Fact::SessionOver(session(0))),
        (2, let_through(1, "researcher")),
        (3, native(1, Some("researcher"))),
        (4, Fact::Ended(agent(1))),
    ] {
        team.apply(&fact, at(when));
    }
    assert_eq!(goes_on(&bounds(), &team, Phase::Goes, agent(1)), Ok(()));
}

/// The places that are taken, and the spawns whose worker did not show, once these facts were told in this order.
fn places(facts: &[(i64, Fact)]) -> (u32, u32) {
    let mut team = team(&[]);
    for (when, fact) in facts {
        team.apply(fact, at(*when));
    }
    (team.at_once(), team.unseen())
}

#[test]
fn a_failed_call_takes_only_a_worker_that_can_have_been_its_own() {
    let failed = |call: u8| over(call, ToolOutcome::Failed);
    // One of another role.
    let of_another = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "scout")),
        (1, let_through(3, "scout")),
        (2, native(1, Some("scout"))),
        (3, failed(1)),
    ];
    assert_eq!(places(&of_another), (2, 1));
    // One that began after the end of the call, which is told late.
    let after = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (6, native(1, Some("researcher"))),
        (4, failed(1)),
    ];
    assert_eq!(places(&after), (1, 0));
    // One that showed before the call was let through.
    let before = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (2, native(1, Some("researcher"))),
        (3, let_through(3, "researcher")),
        (5, failed(3)),
    ];
    assert_eq!(places(&before), (2, 1));
    // Of two calls that failed the one that was over first is taken, so the other is left for a later worker.
    for (one, two) in [(1, 2), (2, 1)] {
        let calls = [
            (1, let_through(1, "researcher")),
            (1, let_through(2, "researcher")),
            (1, let_through(3, "researcher")),
            (3, failed(one)),
            (6, failed(two)),
            (2, native(1, Some("researcher"))),
            (5, native(2, Some("researcher"))),
        ];
        assert_eq!(places(&calls), (3, 1));
    }
    // The first that began since is taken, so the later one is left for the later call.
    let first = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (2, native(1, Some("researcher"))),
        (3, let_through(3, "researcher")),
        (4, native(2, Some("researcher"))),
        (6, failed(1)),
        (7, failed(3)),
    ];
    assert_eq!(places(&first), (3, 1));
}

#[test]
fn no_more_workers_take_a_place_than_were_let_through_before_them() {
    let facts = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (2, native(1, Some("researcher"))),
        (2, native(2, Some("researcher"))),
        (5, let_through(3, "researcher")),
        // It came of none of the three, since each of the first two has a worker.
        (3, native(3, Some("researcher"))),
    ];
    assert_eq!(places(&facts), (4, 1));
}

#[test]
fn a_worker_with_a_session_of_its_own_takes_no_place_of_a_spawn() {
    let team = team(&[
        let_through(1, "researcher"),
        started(1, Some(0), "developer-1"),
    ]);
    assert_eq!((team.at_once(), team.unseen()), (2, 1));
}

#[test]
fn a_worker_whose_type_is_known_leaves_no_doubt_about_the_others() {
    let bounds = two_roles();
    let of = |team: &Team| ["researcher", "scout"].map(|role| of_role_in(&bounds, team, role));
    // The only one that is left is the scout.
    let mut one = team(&[
        let_through(1, "researcher"),
        let_through(2, "scout"),
        native(1, Some("researcher")),
    ]);
    one.hears(&native(2, None));
    assert_eq!(one.member(agent(2)).unwrap().role, Some(role("scout")));
    // One that passes for the worker of a failed call is a researcher all the same.
    let failed = team(&[
        let_through(1, "researcher"),
        let_through(2, "researcher"),
        let_through(3, "scout"),
        native(1, Some("researcher")),
        over(1, ToolOutcome::Failed),
    ]);
    assert_eq!((failed.at_once(), of(&failed)), (3, [(2, 0), (1, 0)]));
}

#[test]
fn a_doubt_ends_with_the_turn_that_leaves_no_worker() {
    let bounds = two_roles();
    let of = |team: &Team| ["researcher", "scout"].map(|role| of_role_in(&bounds, team, role));
    let mut team = team(&[]);
    for (when, fact) in [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "scout")),
        (3, over(1, ToolOutcome::Interrupted)),
        (2, native(2, None)),
        (5, let_through(3, "researcher")),
        (5, let_through(4, "scout")),
    ] {
        team.apply(&fact, at(when));
    }
    assert_eq!((team.at_once(), of(&team)), (4, [(2, 1), (3, 1)]));
    team.apply(&Fact::NothingRuns(session(0)), at(4));
    assert_eq!((team.at_once(), of(&team)), (2, [(1, 0), (1, 0)]));
}

#[test]
fn the_ends_of_calls_give_no_place_away_in_whatever_order_they_are_told() {
    // Three calls for one role, side by side. The first two failed after their workers had begun, and the worker
    // of the second began after the first had failed. The third is at work, and nobody was told of it yet.
    let told = [
        (1, let_through(1, "researcher")),
        (1, let_through(2, "researcher")),
        (1, let_through(3, "researcher")),
        (2, native(1, Some("researcher"))),
        (5, Fact::Ended(agent(1))),
        (6, native(2, Some("researcher"))),
        (7, Fact::Ended(agent(2))),
    ];
    let ends = [
        (5, over(1, ToolOutcome::Failed)),
        (7, over(2, ToolOutcome::Failed)),
    ];
    let [first, second] = &ends;
    for ends in [[first, second], [second, first]] {
        let facts: Vec<_> = told.iter().chain(ends).cloned().collect();
        assert_eq!(places(&facts), (1, 1));
    }
}

#[test]
fn two_messages_in_one_turn_never_take_one_place() {
    let one = bounds_with(|fields| fields.roles[0].most = 1);
    let mut team = team(&[]);
    for n in 1..=2 {
        tell(
            &mut team,
            &[
                let_through(n, "researcher"),
                native(n, Some("researcher")),
                Fact::Ended(agent(n)),
            ],
        );
    }
    let may = |team: &Team, n| goes_on(&one, team, Phase::Goes, agent(n));
    assert_eq!(may(&team, 1), Ok(()));
    // The message to the first is let through, and takes the place before the worker did anything.
    team.apply(&Fact::GoesOn(agent(1)), at(2));
    assert!(matches!(may(&team, 2), Err(Refusal::Role { .. })));
    // The same worker may get a second one.
    assert_eq!(may(&team, 1), Ok(()));
}

#[test]
fn an_act_from_before_an_end_that_was_told_before_the_start_changes_nothing() {
    let start = (2, native(1, Some("researcher")));
    let act = (3, Fact::GoesOn(agent(1)));
    for [one, other] in [[&start, &act], [&act, &start]] {
        let facts = [
            (1, let_through(1, "researcher")),
            (5, Fact::Ended(agent(1))),
            one.clone(),
            other.clone(),
        ];
        assert_eq!(places(&facts), (0, 0));
    }
}

#[test]
fn the_end_of_a_worker_with_a_session_of_its_own_counts_whenever_it_was() {
    // It ends once, so its end is never that of a time before it went on.
    let facts = [
        (1, started(1, Some(0), "researcher-1")),
        (5, Fact::SaysDone(agent(1))),
        (4, Fact::Ended(agent(1))),
    ];
    assert_eq!(places(&facts), (0, 0));
}

#[test]
fn a_call_is_granted_again_only_as_it_was() {
    let one = bounds_with(|fields| {
        fields.concurrent = 1;
        let scout = bound("scout", 1, Hosting::InSession, false);
        fields.roles.push(scout);
    });
    let asks = |team: &Team, of: &str| {
        let (of, call) = (role(of), call(1));
        let ask = Ask {
            by: agent(0),
            role: Some(&of),
            way: Way::Native,
            call: Some(&call),
        };
        admit(&one, team, Phase::Goes, &ask, at(0)).is_ok()
    };
    let mut team = team(&[let_through(1, "researcher")]);
    assert!(asks(&team, "researcher"));
    assert!(!asks(&team, "scout"));
    // Its call failed, and another one has the place.
    tell(
        &mut team,
        &[over(1, ToolOutcome::Failed), let_through(2, "researcher")],
    );
    assert!(!asks(&team, "researcher"));
}

#[test]
fn the_spawns_that_each_turn_gave_up_count_among_all() {
    let mut team = team(&[]);
    for (when, n) in [(1, 1), (3, 2)] {
        team.apply(&let_through(n, "researcher"), at(when));
        team.apply(&Fact::NothingRuns(session(0)), at(when + 1));
    }
    assert_eq!((team.at_once(), team.ever()), (0, 2));
}

#[test]
fn a_worker_that_one_of_two_started_is_not_told_that_it_holds_every_place() {
    let bounds = bounds_with(|fields| (fields.depth, fields.concurrent) = (3, 2));
    let researcher = Some("researcher");
    // Two workers each asked for one, and nobody knows which of the last two came of which.
    let team = team(&[
        let_through(1, "researcher"),
        native(1, researcher),
        let_through(2, "researcher"),
        native(2, researcher),
        let_in(0, 3, 1, "researcher"),
        let_in(0, 4, 2, "researcher"),
        native(3, researcher),
        native(4, researcher),
        Fact::Ended(agent(2)),
        Fact::Ended(agent(3)),
    ]);
    // The first and the last work. The first may be nobody above the last, and may end while that one waits.
    let refusal = asked_in(&bounds, &team, 4, "tester", Way::Tool).unwrap_err();
    assert!(
        matches!(
            refusal,
            Refusal::Concurrent {
                then: Then::GoOn,
                ..
            }
        ),
        "{refusal}"
    );
}
