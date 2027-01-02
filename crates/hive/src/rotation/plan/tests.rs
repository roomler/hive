use super::super::shown::tests::one_plan;
use super::*;

/// A tier, a yes to events that are not known, a session closed elsewhere and the return to one are words of a person, and
/// so is the end of a session that lives and did not answer. What policy or the scheduler decides has none of them.
#[test]
fn what_only_a_person_can_say_goes_with_a_person_alone() {
    let person = Actor::Person {
        person: "01b9061d-e500-7465-943b-49216a17f0aa"
            .parse()
            .expect("an id"),
    };
    let nothing = Asks::default();
    let words = [
        Asks {
            tier: Some(Tier::Deep),
            ..nothing
        },
        Asks {
            unknown_events: NonZeroU32::new(3),
            ..nothing
        },
        Asks {
            closed_elsewhere: true,
            ..nothing
        },
        Asks {
            returns: true,
            ..nothing
        },
    ];
    let ended = Some(EndCause::Closed {});
    for (end, by_hand) in [(None, false), (ended, true)] {
        let plan = Plan { end, ..one_plan() };
        for actor in [by_policy(), by_the_job()] {
            let plan = Plan {
                actor,
                ..plan.clone()
            };
            assert!(plan.is_of_its_actor(For::Policy) && plan.is_of_its_actor(For::Later));
            assert_eq!(plan.is_of_its_actor(For::Person), by_hand, "{end:?}");
            for asks in words {
                let plan = Plan {
                    asks,
                    ..plan.clone()
                };
                assert!(!plan.is_of_its_actor(For::Policy), "{asks:?}");
                assert!(!plan.is_of_its_actor(For::Person), "{asks:?}");
            }
        }
        for asks in words.into_iter().chain([nothing]) {
            let plan = Plan {
                asks,
                actor: person.clone(),
                ..plan.clone()
            };
            assert!(plan.is_of_its_actor(For::Person), "{asks:?}");
            assert!(!plan.is_of_its_actor(For::Policy) && !plan.is_of_its_actor(For::Later));
        }
    }
}

/// A session that was lost meanwhile rotates for that, and any other end leaves the cause as it was decided.
#[test]
fn a_session_that_was_lost_meanwhile_is_the_cause() {
    for (end, cause) in [
        (EndCause::Crashed {}, RotationCause::Loss),
        (EndCause::Killed {}, RotationCause::Loss),
        (EndCause::Lost {}, RotationCause::Loss),
        (EndCause::Closed {}, RotationCause::Cache),
        (EndCause::Stopped {}, RotationCause::Cache),
    ] {
        let plan = Plan {
            cause: RotationCause::Cache,
            ..one_plan()
        };
        let plan = plan.ended(end);
        assert_eq!((plan.end, plan.cause), (Some(end), cause));
    }
}
