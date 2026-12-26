//! The list of the daemon against the suite of the contract, and what it adds.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::name::RuleName;
use hive_core::placement::DialSetting;
use hive_core::strategy::{self as generate, config};
use hive_core::time::Timestamp;
use proptest::prelude::*;
use proptest::sample::{Index, select, subsequence};
use serde_json::value::RawValue;

use super::defined::{Act, Defined, Definition, When};
use super::record::{Outcome, decisions};
use super::{Ordered, Origin, Unreachables, unreached_reason};
use crate::contract::{
    Action, Answer, Answered, Ask, Can, Done, Go, ListError, Point, Rule, RuleList, Runner, SaidBy,
    SanitizerRules, StartsOn, Subject, Through, Unreachable, Verdict,
};
use crate::sanitizer::denied::Judged;
use crate::sanitizer::rules::{CALL, FILES, Guards, Look, PROMPT, RESULT, Seen, UNREAD};

crate::rules_suite!(Ordered);
crate::rules_starting_suite!(Ordered);

/// A rule of code that gives one verdict, or none, at every ask of its points.
#[derive(Clone, Debug)]
pub(super) struct Fixed {
    name: RuleName,
    points: Vec<Point>,
    unreachable: Unreachable,
    answered: Answered,
    verdict: Option<Verdict>,
}

impl Rule for Fixed {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &self.points
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        self.unreachable
    }
    fn answered(&self) -> Answered {
        self.answered
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        self.verdict.clone()
    }
}

fn named(text: &str) -> RuleName {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
}

fn arc(rule: Fixed) -> Arc<dyn Rule> {
    Arc::new(rule)
}

/// Guards that say of each text that nothing was found in it.
struct Clean;

impl Guards for Clean {
    fn look(&self, _: &Ask) -> Look {
        Look {
            seen: Arc::new(Seen::clean()),
            open: true,
            shows: Judged::Passes,
        }
    }
}

/// The rule of the sanitizer that asks the person stands behind every other, also behind the last one that is
/// built into Hive, so that no refusal is turned into a question. The rest of them stand at the head.
#[test]
fn the_question_of_the_sanitizer_is_asked_last() {
    let guards: Arc<dyn Guards> = Arc::new(Clean);
    let one = |name: &str| context(name, Answered::Node);
    let list = Ordered::ending(
        SanitizerRules::asking(&guards),
        vec![one("built-in")],
        vec![one("of-the-file")],
        Some(one("ends")),
    );
    let list = list.unwrap_or_else(|error| panic!("a list: {error}"));
    let named: Vec<(&str, &Origin)> = list
        .rules()
        .map(|(rule, from)| (rule.name().as_str(), from))
        .collect();
    let head = [PROMPT, CALL, FILES, RESULT].map(|name| (name, &Origin::Sanitizer));
    assert_eq!(named[..4], head);
    let rest = [
        ("built-in", &Origin::BuiltIn),
        ("of-the-file", &Origin::File),
        ("ends", &Origin::BuiltIn),
        (UNREAD, &Origin::Sanitizer),
    ];
    assert_eq!(named[4..], rest);
    // It closes the point of a call as the others of the sanitizer do, and no other list is refused for it.
    assert_eq!(
        list.closed_beside_the_sanitizer(Point::ToolAboutToRun),
        None
    );
}

/// A text is searched by a rule of the sanitizer alone. Another rule that stays open at the same point judges none, so
/// where the list is late nothing is held back for it.
#[test]
fn no_rule_of_another_origin_searches_a_text() {
    let guards: Arc<dyn Guards> = Arc::new(Clean);
    let one = |name: &str| context(name, Answered::Node);
    for (of_the_sanitizer, searches) in [
        (SanitizerRules::asking(&guards), Some(PROMPT)),
        (sanitizer(Vec::new()), None),
    ] {
        let (built_in, file) = (vec![one("built-in")], vec![one("of-the-file")]);
        let list = Ordered::ending(of_the_sanitizer, built_in, file, Some(one("ends")));
        let list = list.unwrap_or_else(|error| panic!("a list: {error}"));
        let named = list.searched_at(Point::PromptSubmitted);
        assert_eq!(named.map(RuleName::as_str), searches);
    }
}

fn sanitizer(rules: Vec<Arc<dyn Rule>>) -> SanitizerRules {
    SanitizerRules::new(rules).unwrap_or_else(|error| panic!("the sanitizer's rules: {error}"))
}

fn context(name: &str, answered: Answered) -> Arc<dyn Rule> {
    arc(Fixed {
        name: named(name),
        points: vec![Point::PromptSubmitted],
        unreachable: Unreachable::Open,
        answered,
        verdict: Some(Verdict::Act(Action::AddContext {
            text: name.to_owned(),
        })),
    })
}

fn ask_at(point: Point, can: Can) -> Ask {
    let at =
        Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|error| panic!("{error:?}"));
    let mut ask = Ask::new(
        point,
        Through::Hook,
        at,
        NodeId::new(at, [3; RANDOM_BYTES]),
        Subject::Lifecycle,
    );
    ask.can = can;
    ask
}

/// Rewrites a call that spawns a worker into one that names no model, and says what the worker starts
/// on then where `says` does.
struct TakesTheModel {
    name: RuleName,
    says: Option<StartsOn>,
}

impl Rule for TakesTheModel {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Home
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        let with = RawValue::from_string("{}".to_owned())
            .unwrap_or_else(|error| panic!("an object is JSON: {error}"));
        Some(Verdict::Act(Action::Rewrite { with }))
    }
    fn starts_on(&self, _: &Ask) -> Option<StartsOn> {
        self.says.clone()
    }
}

/// A rule of the file on a model reads what the rule before it left: the worker whose model that one
/// took out of the call, since the definition names it, is refused all the same.
#[test]
fn a_rule_of_the_file_reads_the_model_that_a_rewrite_left() {
    let on = |model: &str| StartsOn::Model {
        model: DialSetting::from_reported(model).unwrap_or_else(|error| panic!("{error:?}")),
        by: SaidBy::Definition,
    };
    let denies = |model: &str| {
        let definition = Definition {
            name: named("no-such-model"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                input: vec![model.to_owned()],
                ..When::default()
            },
            act: Act::Deny {
                reason: "not here".to_owned(),
            },
            unreachable: Unreachable::Open,
            reports: false,
        };
        Defined::new(definition).unwrap_or_else(|error| panic!("a rule of the test: {error:?}"))
    };
    let input = RawValue::from_string(r#"{"model":"model-a"}"#.to_owned())
        .unwrap_or_else(|error| panic!("the input is JSON: {error}"));
    // By the call the worker starts on the model-a, and by the rewrite on the model-b or as before.
    for (says, denied, refused) in [
        (Some(on("model-b")), "model-b", true),
        (Some(on("model-b")), "model-a", false),
        (None, "model-a", true),
        (Some(StartsOn::NotKnown), "model-a", false),
    ] {
        for can_rewrite in [true, false] {
            let list = Ordered::of(
                sanitizer(Vec::new()),
                vec![Arc::new(TakesTheModel {
                    name: named("takes"),
                    says: says.clone(),
                })],
                vec![Arc::new(denies(denied))],
            )
            .unwrap_or_else(|error| panic!("the list is made: {error}"));
            let mut ask = ask_at(
                Point::ToolAboutToRun,
                Can::new(true, true, can_rewrite, true),
            );
            ask.subject = Subject::ToolCall {
                tool: ExternalId::from_reported("Agent").unwrap_or_else(|_| panic!("a tool")),
                class: None,
                input: input.clone(),
            };
            ask.starts_on = Some(on("model-a"));
            let is_refused = matches!(list.answer(&ask).go, Go::Refused { .. });
            // Where nothing may be rewritten the worker starts as the call asked for it.
            let wanted = if can_rewrite {
                refused
            } else {
                denied == "model-a"
            };
            assert_eq!(is_refused, wanted, "{says:?}, {denied}, {can_rewrite}");
        }
    }
}

#[test]
fn built_in_rules_come_after_the_sanitizer_and_before_the_file() {
    let list = Ordered::of(
        sanitizer(vec![context("cleans", Answered::Node)]),
        vec![
            context("built-in-one", Answered::Node),
            context("built-in-two", Answered::Home),
        ],
        vec![
            context("from-the-file-one", Answered::Home),
            context("from-the-file-two", Answered::Home),
        ],
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let in_order = [
        ("cleans", Origin::Sanitizer),
        ("built-in-one", Origin::BuiltIn),
        ("built-in-two", Origin::BuiltIn),
        ("from-the-file-one", Origin::File),
        ("from-the-file-two", Origin::File),
    ];
    let rules: Vec<(String, Origin)> = list
        .rules()
        .map(|(rule, from)| (rule.name().to_string(), from.clone()))
        .collect();
    let expected: Vec<(String, Origin)> = in_order
        .iter()
        .map(|(name, from)| ((*name).to_owned(), from.clone()))
        .collect();
    assert_eq!(rules, expected);
    let answer = list.answer(&ask_at(
        Point::PromptSubmitted,
        Can::new(false, false, false, true),
    ));
    let names: Vec<&str> = in_order.iter().map(|(name, _)| *name).collect();
    assert_eq!(answer.context, names, "the rules are asked in that order");

    // A rule of the file takes no name that a rule built in holds.
    let shadow = Ordered::of(
        SanitizerRules::of_this_build(),
        vec![context("guard", Answered::Node)],
        vec![context("guard", Answered::Home)],
    );
    assert_eq!(
        shadow.err(),
        Some(ListError::SameName(named("guard"))),
        "a rule of the file with the name of one built in is refused"
    );

    // The list of the contract counts every rule it is given as built in.
    let given = <Ordered as RuleList>::new(
        SanitizerRules::of_this_build(),
        vec![context("given", Answered::Home)],
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let from: Vec<Origin> = given.rules().map(|(_, from)| from.clone()).collect();
    assert_eq!(from, [Origin::BuiltIn]);
}

/// A rule that names one point twice is asked once at it.
#[test]
fn a_rule_that_names_a_point_twice_is_asked_once() {
    let twice = arc(Fixed {
        name: named("twice"),
        points: vec![Point::PromptSubmitted, Point::PromptSubmitted],
        unreachable: Unreachable::Open,
        answered: Answered::Home,
        verdict: Some(Verdict::Act(Action::AddContext {
            text: "once".to_owned(),
        })),
    });
    let list = Ordered::of(SanitizerRules::of_this_build(), vec![], vec![twice])
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let answer = list.answer(&ask_at(
        Point::PromptSubmitted,
        Can::new(false, false, false, true),
    ));
    assert_eq!(answer.context, ["once"]);
}

/// A template is recorded as one that starts where whoever asks can start it, with what its rule
/// says for a use that cannot begin, and the decision for the record is `applied`. Where a later
/// rule refuses none starts, and where one holds none has started, so the decision is `unable`, as it
/// is where nobody can start one.
#[test]
fn a_template_that_starts_is_applied_unless_a_later_rule_refuses() {
    let of = |name: &str, unreachable, verdict| {
        arc(Fixed {
            name: named(name),
            points: vec![Point::AgentSaysDone],
            unreachable,
            answered: Answered::Home,
            verdict: Some(verdict),
        })
    };
    let review = |unreachable| {
        let verdict = Verdict::Run {
            template: "review".parse().unwrap_or_else(|_| panic!("a template")),
            limit: hive_core::time::Duration::from_millis(1_000)
                .unwrap_or_else(|error| panic!("{error:?}")),
        };
        of("review-when-done", unreachable, verdict)
    };
    let reason = || "not yet".to_owned();
    let refuses = Action::Deny { reason: reason() };
    let holds = Action::Hold { reason: reason() };
    let refuses = || Some(refuses.clone());
    let holds = || Some(holds.clone());
    let hook = Can::new(true, true, true, true);
    let (open, closed) = (Unreachable::Open, Unreachable::Closed);
    let starts = |or| Done::Starts { or };
    let (applied, unable) = (Outcome::Applied, Outcome::Unable);
    for (or, can, later, done, outcome, goes_on) in [
        (open, hook.starting(), None, starts(open), applied, true),
        (closed, hook.starting(), None, starts(closed), applied, true),
        (
            closed,
            hook.starting(),
            refuses(),
            starts(closed),
            unable,
            false,
        ),
        (
            closed,
            hook.starting(),
            holds(),
            starts(closed),
            unable,
            false,
        ),
        (open, hook, None, Done::Unable, unable, true),
        (closed, hook, None, Done::Unable, unable, false),
    ] {
        let case = format!("{or:?}, {can:?}, then {later:?}");
        let mut rules = vec![review(or)];
        let ends = later.is_some();
        rules.extend(later.map(|later| of("later", open, Verdict::Act(later))));
        let list = Ordered::of(SanitizerRules::of_this_build(), vec![], rules)
            .unwrap_or_else(|error| panic!("the list is made: {error}"));
        let answer = list.answer(&ask_at(Point::AgentSaysDone, can));
        assert_eq!(answer.go == Go::On, goes_on, "{case}: {answer:?}");
        assert_eq!(answer.matched[0].done, done, "{case}");
        let decisions = decisions(Point::AgentSaysDone, &answer);
        assert_eq!(decisions[0].outcome, outcome, "{case}");
        assert_eq!(decisions.len(), 1 + usize::from(ends), "{case}");
    }
}

/// Any verdict of a rule of code: every action that a definition can give, and a template.
fn verdict() -> BoxedStrategy<Verdict> {
    let text = generate::reported_text;
    prop_oneof![
        Just(Verdict::Act(Action::Allow)),
        text().prop_map(|reason| Verdict::Act(Action::Deny { reason })),
        text().prop_map(|reason| Verdict::Act(Action::Hold { reason })),
        text().prop_map(|text| Verdict::Act(Action::AddContext { text })),
        generate::name().prop_map(|template| Verdict::Run {
            template,
            limit: hive_core::time::Duration::from_millis(1_000)
                .unwrap_or_else(|error| panic!("{error:?}")),
        }),
    ]
    .boxed()
}

/// Any rule of code of this name: on some points, failing either way, answered at either place,
/// with a verdict or none.
fn fixed(name: RuleName) -> BoxedStrategy<Fixed> {
    (
        subsequence(Point::ALL.to_vec(), 1..=Point::ALL.len()),
        select(vec![Unreachable::Open, Unreachable::Closed]),
        select(vec![Answered::Node, Answered::Home]),
        proptest::option::of(verdict()),
    )
        .prop_map(move |(points, unreachable, answered, verdict)| Fixed {
            name: name.clone(),
            points,
            unreachable,
            answered,
            verdict,
        })
        .boxed()
}

/// Any rules of distinct names, in an order.
fn rules_of(names: BTreeSet<RuleName>) -> impl Strategy<Value = Vec<Fixed>> {
    names
        .into_iter()
        .map(fixed)
        .collect::<Vec<_>>()
        .prop_shuffle()
}

pub(super) fn rules() -> impl Strategy<Value = Vec<Fixed>> {
    proptest::collection::btree_set(generate::name::<RuleName>(), 0..8).prop_flat_map(rules_of)
}

/// Any ask of a point with nothing to say, and anything that the harness lets an answer do.
pub(super) fn ask() -> impl Strategy<Value = Ask> {
    (select(Point::ALL.to_vec()), any::<[bool; 5]>()).prop_map(
        |(point, [refuse, hold, rewrite, add_context, start])| {
            let mut can = Can::new(refuse, hold, rewrite, add_context);
            can.start = start;
            ask_at(point, can)
        },
    )
}

pub(super) fn list_of(rules: &[Fixed]) -> Ordered {
    Ordered::of(
        SanitizerRules::of_this_build(),
        rules.iter().cloned().map(arc).collect(),
        Vec::new(),
    )
    .unwrap_or_else(|error| panic!("rules of code with distinct names make a list: {error}"))
}

/// The first rule of `rules` that fails closed on the point where `lost` is lost.
fn first_closed(rules: &[Fixed], point: Point, lost: Answered) -> Option<RuleName> {
    rules
        .iter()
        .find(|rule| {
            rule.unreachable == Unreachable::Closed
                && rule.points.contains(&point)
                && (lost == Answered::Node || rule.answered == Answered::Home)
        })
        .map(|rule| rule.name.clone())
}

#[test]
fn the_table_of_unreachables_names_the_first_rule_that_fails_closed() {
    let closed = |name: &str, answered| Fixed {
        name: named(name),
        points: vec![Point::ToolAboutToRun, Point::Idle],
        unreachable: Unreachable::Closed,
        answered,
        verdict: None,
    };
    let open = Fixed {
        unreachable: Unreachable::Open,
        answered: Answered::Home,
        ..closed("open-first", Answered::Home)
    };
    let example = [
        open,
        closed("on-the-node", Answered::Node),
        closed("at-the-home", Answered::Home),
    ];
    let table = list_of(&example).unreachables().clone();
    assert_eq!(
        table.closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&named("on-the-node"))
    );
    assert_eq!(
        table.closed_by(Point::ToolAboutToRun, Answered::Home),
        Some(&named("at-the-home")),
        "a rule answered on the node is still asked when only the home is lost"
    );
    assert_eq!(
        table.closed_by(Point::PromptSubmitted, Answered::Node),
        None
    );

    proptest!(config(), |(rules in rules())| {
        let list = list_of(&rules);
        prop_assert_eq!(list.unreachables(), &Unreachables::of(&list.rules().map(|(rule, _)| Arc::clone(rule)).collect::<Vec<_>>()));
        for &point in Point::ALL {
            for lost in [Answered::Node, Answered::Home] {
                let first = first_closed(&rules, point, lost);
                let table = list.unreachables();
                prop_assert_eq!(table.closed_by(point, lost), first.as_ref());
                let declared = if first.is_some() { Unreachable::Closed } else { Unreachable::Open };
                prop_assert_eq!(list.unreachable(point, lost), declared);
                let refused = table.answer(point, lost, true);
                match &first {
                    Some(rule) => prop_assert_eq!(
                        refused.go,
                        Go::Refused { by: rule.clone(), reason: unreached_reason(rule) }
                    ),
                    None => prop_assert_eq!(refused, Answer::go_on()),
                }
                prop_assert_eq!(table.answer(point, lost, false), Answer::go_on());
            }
        }
    });
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_rule_that_never_matches_changes_no_answer(
        (rules, extra) in proptest::collection::btree_set(generate::name::<RuleName>(), 1..8)
            .prop_flat_map(|mut names| {
                let extra = names.pop_last().unwrap_or_else(|| unreachable!("one name at least"));
                (rules_of(names), fixed(extra))
            }),
        at in any::<Index>(),
        ask in ask(),
    ) {
        let silent = Fixed { verdict: None, ..extra };
        let mut with = rules.clone();
        with.insert(at.index(rules.len() + 1), silent);
        prop_assert_eq!(list_of(&with).answer(&ask), list_of(&rules).answer(&ask));
    }

    #[test]
    fn the_answer_depends_only_on_the_ask_and_the_list(
        rules in rules(),
        asks in proptest::collection::vec(ask(), 1..8),
    ) {
        let first = list_of(&rules);
        let second = list_of(&rules);
        let in_order: Vec<Answer> = asks.iter().map(|ask| first.answer(ask)).collect();
        let mut backwards: Vec<Answer> = asks.iter().rev().map(|ask| second.answer(ask)).collect();
        backwards.reverse();
        prop_assert_eq!(&in_order, &backwards);
        let threads: Vec<Vec<Answer>> = std::thread::scope(|scope| {
            let asking: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| asks.iter().map(|ask| second.answer(ask)).collect()))
                .collect();
            asking
                .into_iter()
                .map(|thread| thread.join().unwrap_or_else(|_| panic!("an ask panicked")))
                .collect()
        });
        for answers in threads {
            prop_assert_eq!(&answers, &in_order);
        }
    }
}
