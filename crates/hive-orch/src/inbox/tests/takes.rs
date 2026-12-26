//! The takes of a standing rule that takes the recommendation of an item after a wait, and the way
//! back of an item that decides whether a rule may answer it.

use hive_core::event::tool::ToolClass;
use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::time::Duration;

use super::super::due::{Projects, Take, next_take, takes};
use super::super::rules::{Consequence, Form, Scope, StandingRule};
use super::super::way::{Way, way};
use super::streamed::by_stream;
use super::*;

/// The name of the rule of these tests.
const RULE: &str = "take-recommendation";

/// No project for any run: a rule of the installation that holds everywhere still holds.
struct NoProjects;

impl Projects for NoProjects {
    fn of(&self, _run: RunId) -> Option<Vec<ProjectId>> {
        Some(Vec::new())
    }
}

/// No run whose project is known.
struct Unknown;

impl Projects for Unknown {
    fn of(&self, _run: RunId) -> Option<Vec<ProjectId>> {
        None
    }
}

/// The project `project` for every run.
struct In(ProjectId);

impl Projects for In {
    fn of(&self, _run: RunId) -> Option<Vec<ProjectId>> {
        Some(vec![self.0])
    }
}

fn project(n: u8) -> ProjectId {
    ProjectId::new(at(0), random(9, n))
}

/// The rule that takes the recommendation of a question after `minutes`, in `scope`.
fn after(minutes: u64, scope: Scope) -> StandingRule {
    StandingRule {
        name: RULE.parse::<RuleName>().expect("a name"),
        project: None,
        scope,
        form: Form::Recommended {
            kinds: vec!["question".to_owned()],
            after: Duration::from_millis(minutes * 60_000).expect("a wait"),
        },
    }
}

/// The take of the item `n` by the rule of these tests: its recommendation, the first option.
fn take(n: u8) -> Take {
    Take {
        item: item(n),
        rule: RULE.parse().expect("a name"),
        project: None,
        choice: 0,
    }
}

/// The person's answer to the item 1 at `minute`, with the option `choice`.
fn by_the_person(minute: i64, choice: u32) -> String {
    text(
        event_id(minute, 201),
        minute,
        At::Installation,
        person(),
        "needs_you.answered",
        json!({"item": item(1), "choice": choice, "text": null}),
    )
}

/// A question raised at the start by the launched session 1, which a steer reaches.
fn asked_in_a_launched_session(deadline: Option<i64>) -> Vec<String> {
    vec![
        launched(0, 1),
        raised(0, 1, At::Session(1), question(), deadline),
    ]
}

/// The line of the ticket: a rule that takes the recommendation after thirty simulated minutes
/// answers, and the item stays open until the person overturns or closes it.
#[test]
fn a_rule_takes_the_recommendation_after_thirty_minutes_and_the_item_stays_open() {
    let rules = [after(30, Scope::Everywhere)];
    let mut log = asked_in_a_launched_session(None);
    let inbox = inbox_of(&log);
    assert_eq!(way(&inbox, &inbox.entry(item(1)).unwrap()), Way::Session);
    assert!(takes(&inbox, &rules, &NoProjects, at(29)).is_empty());
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(29)), Some(at(30)));
    assert_eq!(
        next_take(&inbox, &rules, &NoProjects, at(0)),
        Some(at(30)),
        "the timer is set from the raise"
    );
    assert_eq!(
        takes(&inbox, &rules, &NoProjects, at(30)),
        vec![take(1)],
        "the rule takes the recommendation at thirty minutes"
    );
    assert_eq!(takes(&inbox, &rules, &NoProjects, at(45)), vec![take(1)]);

    // The daemon writes the take as an answer by the rule: the item is taken and still waits.
    log.push(answered(30, 1, rule(), 0));
    let inbox = inbox_of(&log);
    assert!(matches!(state(&inbox, 1), State::Taken(given) if given.answer.by.is_rule()));
    assert!(state(&inbox, 1).waits(), "the taken item stays open");
    assert_eq!(inbox.waiting().len(), 1);
    assert!(
        takes(&inbox, &rules, &NoProjects, at(60)).is_empty(),
        "a taken item is not taken again"
    );
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(60)), None);
    assert!(due(&inbox, at(60)).is_empty(), "nothing else falls due");

    // The person overturns it: their answer is in force and closes it.
    let mut overturned = log.clone();
    overturned.push(by_the_person(50, 1));
    let inbox = inbox_of(&overturned);
    assert!(
        matches!(state(&inbox, 1), State::Answered(given) if !given.answer.by.is_rule()
            && given.answer.choice == Some(1)),
        "the person's other option overturns the rule's: {:?}",
        state(&inbox, 1)
    );
    assert!(inbox.waiting().is_empty());

    // Or the person closes it with the option that the rule took.
    log.push(by_the_person(50, 0));
    let inbox = inbox_of(&log);
    assert!(matches!(state(&inbox, 1), State::Answered(given) if !given.answer.by.is_rule()));
    assert!(inbox.waiting().is_empty());
}

/// A rule answers an item only where an answer reaches whoever asked: a session that Hive
/// launched, or Hive's own part. A session started by hand is attached to, and no rule answers it.
#[test]
fn a_rule_takes_nothing_that_no_way_but_attaching_reaches() {
    let rules = [after(30, Scope::Everywhere)];
    let by_hand = inbox_of(&[raised(0, 1, At::Session(1), question(), None)]);
    assert_eq!(way(&by_hand, &by_hand.entry(item(1)).unwrap()), Way::Attach);
    assert!(takes(&by_hand, &rules, &NoProjects, at(90)).is_empty());
    assert_eq!(next_take(&by_hand, &rules, &NoProjects, at(0)), None);

    let of_hive = inbox_of(&[raised(0, 1, At::Installation, question(), None)]);
    assert_eq!(way(&of_hive, &of_hive.entry(item(1)).unwrap()), Way::Hive);
    assert_eq!(takes(&of_hive, &rules, &NoProjects, at(30)), vec![take(1)]);
}

/// An item expires at its deadline: a take at or after it takes nothing, one before it takes.
#[test]
fn a_deadline_before_the_take_leaves_the_item_to_expire() {
    let rules = [after(30, Scope::Everywhere)];
    let early = inbox_of(&asked_in_a_launched_session(Some(30)));
    assert!(takes(&early, &rules, &NoProjects, at(40)).is_empty());
    assert_eq!(next_take(&early, &rules, &NoProjects, at(0)), None);
    assert_eq!(due(&early, at(40)), vec![Due::Expire { item: item(1) }]);

    let late = inbox_of(&asked_in_a_launched_session(Some(31)));
    assert_eq!(takes(&late, &rules, &NoProjects, at(30)), vec![take(1)]);
}

/// Nothing is taken of an item that is over by the time of the tick, though the daemon has not
/// written it yet: its deadline passed after the time of the take, or its session ended.
#[test]
fn an_item_that_falls_due_at_the_tick_is_not_taken() {
    let rules = [after(30, Scope::Everywhere)];
    let slept = inbox_of(&asked_in_a_launched_session(Some(45)));
    assert_eq!(takes(&slept, &rules, &NoProjects, at(44)), vec![take(1)]);
    assert_eq!(due(&slept, at(50)), vec![Due::Expire { item: item(1) }]);
    assert!(takes(&slept, &rules, &NoProjects, at(50)).is_empty());

    let mut log = asked_in_a_launched_session(None);
    log.push(session_ended(20, 1));
    let ended = inbox_of(&log);
    assert!(matches!(due(&ended, at(30))[..], [Due::Withdraw { .. }]));
    assert!(takes(&ended, &rules, &NoProjects, at(30)).is_empty());
    assert_eq!(next_take(&ended, &rules, &NoProjects, at(25)), None);
}

/// An item the person put aside is not taken while it stands aside.
#[test]
fn an_item_put_aside_is_not_taken_until_its_time() {
    let rules = [after(30, Scope::Everywhere)];
    let mut log = asked_in_a_launched_session(None);
    log.push(deferred(10, 1, 60, 1));
    let inbox = inbox_of(&log);
    assert!(takes(&inbox, &rules, &NoProjects, at(30)).is_empty());
    assert!(takes(&inbox, &rules, &NoProjects, at(59)).is_empty());
    assert_eq!(takes(&inbox, &rules, &NoProjects, at(60)), vec![take(1)]);
    assert_eq!(
        next_take(&inbox, &rules, &NoProjects, at(10)),
        Some(at(60)),
        "the timer is set to the end of the deferral while it stands aside"
    );

    // A deferral that ends before the wait of the rule leaves the take at that wait.
    let mut log = asked_in_a_launched_session(None);
    log.push(deferred(10, 1, 20, 1));
    let inbox = inbox_of(&log);
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(10)), Some(at(30)));
    assert!(takes(&inbox, &rules, &NoProjects, at(29)).is_empty());
    assert_eq!(takes(&inbox, &rules, &NoProjects, at(30)), vec![take(1)]);

    // The deadline is held against the time that the deferral moved the take to.
    let mut log = asked_in_a_launched_session(Some(50));
    log.push(deferred(10, 1, 60, 1));
    let inbox = inbox_of(&log);
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(10)), None);
    assert!(takes(&inbox, &rules, &NoProjects, at(49)).is_empty());
}

/// The timer is set to the first take after now: of two items the earlier, and never a take that
/// falls at now, which `takes` gives.
#[test]
fn the_timer_is_set_to_the_first_take_after_now() {
    let rules = [after(30, Scope::Everywhere)];
    let mut log = asked_in_a_launched_session(None);
    log.push(raised(5, 2, At::Session(1), question(), None));
    let inbox = inbox_of(&log);
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(10)), Some(at(30)));
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(30)), Some(at(35)));
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(35)), None);
    assert_eq!(
        takes(&inbox, &rules, &NoProjects, at(35)),
        vec![take(1), take(2)]
    );
}

/// The person's answer wins: an item that the person answered is not taken, and a rule's answer
/// written after the person's all the same leaves the person's in force.
#[test]
fn no_answer_of_a_rule_takes_the_place_of_the_persons() {
    let rules = [after(30, Scope::Everywhere)];
    let mut log = asked_in_a_launched_session(None);
    log.push(by_the_person(29, 1));
    let inbox = inbox_of(&log);
    assert!(takes(&inbox, &rules, &NoProjects, at(30)).is_empty());
    assert_eq!(next_take(&inbox, &rules, &NoProjects, at(29)), None);

    log.push(answered(30, 1, rule(), 0));
    let inbox = inbox_of(&log);
    let entry = inbox.entry(item(1)).expect("the item is raised");
    assert_eq!(entry.answers.len(), 2);
    let in_force = entry.answer().expect("it is answered");
    assert!(!in_force.answer.by.is_rule());
    assert_eq!(in_force.answer.choice, Some(1));
    assert!(matches!(
        state(&inbox, 1),
        State::Answered(given) if given.event == event_id(29, 201)
    ));
}

/// A rule holds where its scope names the project of the item's run, and a rule taken out of the
/// file takes nothing.
#[test]
fn a_rule_takes_only_in_its_projects_and_only_while_it_is_in_force() {
    let inbox = inbox_of(&asked_in_a_launched_session(None));
    let there = [after(30, Scope::Projects(vec![project(1)]))];
    assert!(takes(&inbox, &there, &In(project(2)), at(30)).is_empty());
    assert!(takes(&inbox, &there, &NoProjects, at(30)).is_empty());
    assert_eq!(
        takes(&inbox, &there, &In(project(1)), at(30)),
        vec![take(1)]
    );
    assert!(
        takes(&inbox, &[], &NoProjects, at(30)).is_empty(),
        "a rule out of the file takes nothing"
    );
    assert_eq!(next_take(&inbox, &[], &NoProjects, at(0)), None);
}

/// Of an item whose run is of no known project nothing is taken, by a rule that holds everywhere
/// either: a rule of its project might ask about it. An item of no run is of no project.
#[test]
fn nothing_is_taken_of_a_run_whose_project_is_not_known() {
    let rules = [after(30, Scope::Everywhere)];
    let inbox = inbox_of(&asked_in_a_launched_session(None));
    assert!(inbox.entry(item(1)).expect("the item").run.is_some());
    assert!(takes(&inbox, &rules, &Unknown, at(30)).is_empty());
    assert_eq!(next_take(&inbox, &rules, &Unknown, at(0)), None);
    let of_hive = inbox_of(&[raised(0, 1, At::Installation, question(), None)]);
    assert_eq!(takes(&of_hive, &rules, &Unknown, at(30)), vec![take(1)]);
}

/// A permission is never taken by the tick, as the rules answer none whose call they are not given:
/// a rule's yes answers it from the words of its call. So neither a rule that takes the
/// recommendation of a permission at once does, nor one that says yes to every class with every
/// consequence, whether a session asked or none did, so that an answer has a way. A request of a launched
/// session that names no call has none, and is taken as little as one that names its call.
#[test]
fn the_tick_never_takes_a_permission() {
    let recommended = Form::Recommended {
        kinds: vec!["permission".to_owned(), "question".to_owned()],
        after: Duration::from_millis(0).expect("a wait"),
    };
    let yes = Form::Yes {
        classes: vec![ToolClass::Read, ToolClass::Write, ToolClass::Execute],
        patterns: Vec::new(),
        also: vec![
            Consequence::Publishes,
            Consequence::Merges,
            Consequence::Deletes,
        ],
    };
    let request = event_id(0, 77);
    let kind = json!({"kind": "permission", "request": request});
    for form in [recommended, yes] {
        let rule = StandingRule {
            form,
            ..after(0, Scope::Everywhere)
        };
        let asks = |call| {
            let request = json!({"kind": "permission", "request": request_id(0, 1, 1, call)});
            vec![
                launched(0, 1),
                by_stream(&requested(0, 1, (1, 1), call, "Bash")),
                raised(0, 1, At::Session(1), request, None),
            ]
        };
        let logs = [
            vec![
                launched(0, 1),
                raised(0, 1, At::Session(1), kind.clone(), None),
            ],
            vec![
                launched(0, 1),
                raised(0, 1, At::Installation, kind.clone(), None),
            ],
            asks(Some("call-1")),
            asks(None),
        ];
        for log in logs {
            let inbox = inbox_of(&log);
            assert_eq!(inbox.waiting().len(), 1, "the item waits open");
            let rules = std::slice::from_ref(&rule);
            assert!(
                takes(&inbox, rules, &NoProjects, at(30)).is_empty(),
                "{rule:?}"
            );
            assert_eq!(
                next_take(&inbox, rules, &NoProjects, at(0)),
                None,
                "{rule:?}"
            );
        }
    }
}
