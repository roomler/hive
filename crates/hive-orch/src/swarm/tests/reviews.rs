//! The review of a worker: the place that it works in, and how often work may come back.

use super::*;

fn asks(team: &Team, worker: u8, asked_by: AskedBy) -> Result<Review, NoReview> {
    let by = role("reviewer");
    review(team, Phase::Goes, agent(worker), &by, asked_by)
}

/// How a review ends: with findings, without any, or with no result.
fn ends(n: u8, findings: Option<bool>) -> Vec<Fact> {
    let result = findings.map(|findings| Fact::ReviewFinished {
        reviewer: agent(n),
        findings,
    });
    result.into_iter().chain([Fact::Ended(agent(n))]).collect()
}

#[test]
fn a_reviewer_works_in_the_place_of_the_worker() {
    let mut team = team(&[
        started(1, Some(0), "developer-1"),
        started(2, Some(0), "developer-2"),
        started(3, Some(0), "developer-3"),
        started(4, Some(0), "tester-1"),
        started(5, Some(1), "tester-2"),
    ]);
    assert_eq!(asks(&team, 1, AskedBy::Swarm), Err(NoReview::NotDone));
    team.hears(&Fact::SaysDone(agent(1)));
    // Every place is taken, and the review starts all the same.
    assert_eq!(team.at_once(), 5);
    assert_eq!(
        asks(&team, 1, AskedBy::Swarm),
        Ok(Review {
            by: role("reviewer"),
            name: name("reviewer-1"),
            parent: Some(agent(0)),
        })
    );
    let [begins, starts] = reviewer(6, 1, "reviewer-1");
    // Between the two the review goes on, and the place is still that of the worker.
    team.hears(&begins);
    assert_eq!(team.at_once(), 5);
    let already = Err(NoReview::GoesOn(agent(6)));
    assert_eq!(asks(&team, 1, AskedBy::Person), already);
    team.hears(&starts);
    assert_eq!((team.at_once(), team.ever()), (5, 5));
    assert_eq!(of_role(&team, "developer"), (3, 0));
    assert_eq!(asks(&team, 1, AskedBy::Swarm), already);
    // It found something: the worker goes on in the same place, which both hold until the reviewer is gone.
    team.hears(&ends(6, Some(true))[0]);
    assert_eq!(team.at_once(), 6);
    team.hears(&Fact::Ended(agent(6)));
    assert_eq!(team.at_once(), 5);
    assert_eq!(asks(&team, 1, AskedBy::Swarm), Err(NoReview::NotDone));
    // Without findings the worker waits for what comes next, and holds its place.
    team.hears(&Fact::SaysDone(agent(1)));
    tell(&mut team, &reviewer(7, 1, "reviewer-2"));
    tell(&mut team, &ends(7, Some(false)));
    assert_eq!(team.member(agent(1)).unwrap().stands, Stands::Waits);
    assert_eq!(team.at_once(), 5);
    // A worker that goes on beside its reviewer counts beside it, and needs a place for that.
    tell(&mut team, &reviewer(8, 1, "reviewer-3"));
    let refusal = goes_on(&bounds(), &team, Phase::Goes, agent(1)).unwrap_err();
    assert!(matches!(refusal, Refusal::Concurrent { .. }));
    team.hears(&Fact::GoesOn(agent(1)));
    assert_eq!(team.at_once(), 6);
    // A reviewer whose worker ended holds the place alone.
    team.hears(&Fact::Ended(agent(1)));
    assert_eq!(team.at_once(), 5);
}

#[test]
fn a_reviewer_that_names_no_parent_holds_the_place_all_the_same() {
    let mut team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    let [begins, _] = reviewer(2, 1, "reviewer-1");
    // A template starts it.
    tell(&mut team, &[begins, start_of(2, "reviewer-1", Part::Apart)]);
    assert_eq!((team.at_once(), team.ever()), (1, 1));
    assert_eq!(
        asked(&team, 2, "researcher", Way::Native),
        Err(Refusal::AskerReviews)
    );
    // Work of an agent of a template is reviewed as well, for nobody above it.
    tell(
        &mut team,
        &[
            start_of(3, "developer-2", Part::Apart),
            Fact::SaysDone(agent(3)),
        ],
    );
    let parent = asks(&team, 3, AskedBy::Swarm).map(|review| review.parent);
    assert_eq!(parent, Ok(None));
    // The coordinator ends its run by itself, and no role of the swarm checks it.
    team.hears(&Fact::SaysDone(agent(0)));
    assert_eq!(asks(&team, 0, AskedBy::Swarm), Err(NoReview::NotDone));
}

#[test]
fn a_reviewer_takes_no_place_of_its_role() {
    let bounds = bounds_with(|fields| {
        fields
            .roles
            .push(bound("reviewer", 1, Hosting::OwnSession, false));
    });
    let mut facts = vec![started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))];
    facts.extend(reviewer(2, 1, "reviewer-1"));
    // Nobody asked for the one that reviews, so the coordinator still gets the one that it may have.
    let granted = asked_in(&bounds, &team(&facts), 0, "reviewer", Way::Tool);
    assert_eq!(
        granted.map(|granted| granted.name),
        Ok(Some(name("reviewer-2")))
    );
    facts.push(started(3, Some(0), "reviewer-2"));
    assert!(asked_in(&bounds, &team(&facts), 0, "reviewer", Way::Tool).is_err());
}

#[test]
fn work_that_ended_is_not_reviewed() {
    let mut facts = vec![started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))];
    assert!(asks(&team(&facts), 1, AskedBy::Swarm).is_ok());
    facts.push(Fact::Ended(agent(1)));
    assert_eq!(
        asks(&team(&facts), 1, AskedBy::Person),
        Err(NoReview::NotDone)
    );
    assert_eq!(
        asks(&team(&facts), 9, AskedBy::Person),
        Err(NoReview::NotDone)
    );
}

#[test]
fn work_comes_back_a_set_number_of_times_and_then_the_person_decides() {
    let mut team = team(&[started(1, Some(0), "developer-1")]);
    let mut next = 2;
    let mut again = |team: &mut Team, person: bool, findings: Option<bool>| {
        team.hears(&Fact::SaysDone(agent(1)));
        let asked_by = if person {
            AskedBy::Person
        } else {
            AskedBy::Swarm
        };
        let review = asks(team, 1, asked_by)?;
        let begins = Fact::ReviewStarted {
            worker: agent(1),
            reviewer: agent(next),
            by: review.by,
            person,
        };
        tell(
            team,
            &[begins, started(next, Some(0), review.name.as_str())],
        );
        tell(team, &ends(next, findings));
        next += 1;
        Ok(())
    };
    // Nor is one whose reviewer was lost or stopped.
    assert_eq!(again(&mut team, false, None), Ok(()));
    for _ in 0..REVIEWS_MOST {
        // A review that found nothing is none that came back. The person has something more for the worker.
        assert_eq!(again(&mut team, false, Some(false)), Ok(()));
        team.hears(&Fact::GoesOn(agent(1)));
        assert_eq!(again(&mut team, false, Some(true)), Ok(()));
    }
    assert_eq!(
        again(&mut team, false, None),
        Err(NoReview::TooOften(role("reviewer")))
    );
    let refusal = asks(&team, 1, AskedBy::Swarm).unwrap_err();
    assert_eq!(
        refusal.to_string(),
        "The work came back with findings from `reviewer` 3 times, which is as often as it may. The person decides what becomes of it, and may ask for one more review."
    );
    // Another role has its own count.
    let auditor = role("auditor");
    assert!(review(&team, Phase::Goes, agent(1), &auditor, AskedBy::Swarm).is_ok());
    // The word of the person is the way out, and the count begins anew.
    assert_eq!(again(&mut team, true, Some(true)), Ok(()));
    for _ in 1..REVIEWS_MOST {
        assert_eq!(again(&mut team, false, Some(true)), Ok(()));
    }
    assert!(again(&mut team, false, None).is_err());
}

#[test]
fn reviewers_that_end_without_a_result_are_not_started_for_ever() {
    let mut team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    for n in 0..REVIEWS_MOST {
        assert!(asks(&team, 1, AskedBy::Swarm).is_ok());
        let n = u8::try_from(n).expect("a few") + 2;
        tell(&mut team, &reviewer(n, 1, "reviewer-1"));
        tell(&mut team, &ends(n, None));
    }
    let reviews = team.reviews_of(agent(1), &role("reviewer"));
    assert_eq!((reviews.findings, reviews.without), (0, REVIEWS_MOST));
    let refusal = asks(&team, 1, AskedBy::Swarm).unwrap_err();
    assert_eq!(refusal, NoReview::NoResult(role("reviewer")));
    assert_eq!(
        refusal.to_string(),
        "3 reviewers of the role `reviewer` ended without a result, so no other one starts by itself. The person decides what becomes of the work, and may ask for one more review."
    );
    assert!(asks(&team, 1, AskedBy::Person).is_ok());
}

#[test]
fn no_review_starts_in_a_run_that_does_not_go_on() {
    let team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    let by = role("reviewer");
    for (phase, text) in [
        (
            Phase::Paused,
            "The run is paused, so no review starts until the person resumes it.",
        ),
        (
            Phase::Stopping,
            "The run was told to stop, so no review starts any more.",
        ),
        (
            Phase::Ended,
            "The run has ended, so no review starts in it.",
        ),
    ] {
        let answer = review(&team, phase, agent(1), &by, AskedBy::Person);
        let refusal = answer.unwrap_err();
        assert_eq!(refusal, NoReview::Phase(phase));
        assert_eq!(refusal.to_string(), text);
    }
    assert_eq!(
        NoReview::NotDone.to_string(),
        "No agent of the run that said it is done waits for this review."
    );
    assert_eq!(
        NoReview::GoesOn(agent(2)).to_string(),
        "The work is being reviewed already."
    );
}

#[test]
fn a_review_that_held_is_not_made_again() {
    let mut team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    tell(&mut team, &reviewer(2, 1, "reviewer-1"));
    tell(&mut team, &ends(2, Some(false)));
    // The daemon was ended before it ended the worker.
    let refusal = asks(&team, 1, AskedBy::Swarm).unwrap_err();
    assert_eq!(refusal, NoReview::Held(role("reviewer")));
    assert_eq!(
        refusal.to_string(),
        "`reviewer` looked at the work and found nothing, so no other review of it by that role starts by itself."
    );
    // Another role did not look yet, and the person may ask for one more.
    let auditor = role("auditor");
    assert!(review(&team, Phase::Goes, agent(1), &auditor, AskedBy::Swarm).is_ok());
    assert!(asks(&team, 1, AskedBy::Person).is_ok());
    // What the worker does after that is other work.
    tell(
        &mut team,
        &[Fact::GoesOn(agent(1)), Fact::SaysDone(agent(1))],
    );
    assert_eq!(team.reviews_of(agent(1), &role("reviewer")).held, 0);
    assert!(asks(&team, 1, AskedBy::Swarm).is_ok());
}

#[test]
fn the_word_of_a_reviewer_that_was_given_up_wakes_nobody() {
    let finds = |n: u8| Fact::ReviewFinished {
        reviewer: agent(n),
        findings: true,
    };
    let mut team = team(&[started(1, Some(0), "developer-1"), Fact::SaysDone(agent(1))]);
    tell(&mut team, &reviewer(2, 1, "reviewer-1"));
    team.hears(&Fact::Ended(agent(2)));
    let mut alone = team.clone();
    tell(&mut team, &reviewer(3, 1, "reviewer-2"));
    // Its word counts, and the second one says what becomes of the work.
    team.hears(&finds(2));
    assert_eq!(team.member(agent(1)).unwrap().stands, Stands::Waits);
    assert_eq!(team.at_once(), 1);
    assert_eq!(team.reviews_of(agent(1), &role("reviewer")).findings, 1);
    team.hears(&finds(3));
    assert_eq!(team.member(agent(1)).unwrap().stands, Stands::Works);
    // Where nobody else looks at it, the late word of the last one stands.
    alone.hears(&finds(2));
    assert_eq!(alone.member(agent(1)).unwrap().stands, Stands::Works);
}

#[test]
fn whoever_waits_for_a_place_is_told_that_the_person_is_waited_for() {
    let one = bounds_with(|fields| (fields.concurrent, fields.roles[1].most) = (1, 1));
    let mut team = team(&[started(1, Some(0), "developer-1")]);
    let refused = |team: &Team, of: &str| {
        let refusal = asked_in(&one, team, 0, of, Way::Tool).unwrap_err();
        refusal.to_string()
    };
    for n in 2..=4 {
        team.hears(&Fact::SaysDone(agent(1)));
        assert_eq!(
            refused(&team, "tester"),
            "1 of at most 1 worker is at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
        );
        tell(&mut team, &reviewer(n, 1, "reviewer-1"));
        tell(&mut team, &ends(n, Some(true)));
    }
    team.hears(&Fact::SaysDone(agent(1)));
    let person = "1 of them is done, and waits for the person to decide what becomes of its work. Wait until one is done. One of your session that was cut off counts until your turn ends.";
    assert_eq!(
        refused(&team, "tester"),
        format!("1 of at most 1 worker is at work. {person}")
    );
    assert_eq!(
        refused(&team, "developer"),
        format!("1 of at most 1 worker of the role `developer` is at work. {person}")
    );
    // The reviewer that the person asks for works in its place, and is waited for as any other.
    tell(&mut team, &reviewer(5, 1, "reviewer-4"));
    assert_eq!(
        refused(&team, "tester"),
        "1 of at most 1 worker is at work. Wait until one is done. One of your session that was cut off counts until your turn ends."
    );
}
