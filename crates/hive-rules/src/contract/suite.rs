//! The tests every rule list passes, written once.
//!
//! A crate with a list runs them with one line in a test module, naming its list type:
//! `hive_rules::rules_suite!(MyList);`. It names this crate with the feature under its
//! `[dev-dependencies]` alone, `hive-rules = { path = "../hive-rules", features = ["suite"] }`,
//! so the binary holds no code of the suite and no generator. Each test of the suite becomes a
//! test of that crate by its name, and a test added here later runs there without a change.
//!
//! The suite brings its own toy rules. Each states what its case gives it, answers with the
//! verdict its case gives it, and records every ask it is given, so a test sees which rules a list
//! asked, in which order, and what each was given. The cases are drawn from the generators of
//! `hive-core` and run from its one configuration, `hive_core::strategy::config()`: asks of every
//! point, subject and tree, lists of every mix of rules, and verdicts of every kind. A failing test
//! says the rule of [`RuleList`] that the list broke, what it did, what to mend, and the smallest
//! case that shows it.
//!
//! A toy list, in this module, runs them here.

use core::any::type_name;
use core::fmt::Debug;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::id::{AgentId, NodeId, RunId, SessionId, TurnId};
use hive_core::name::RuleName;
use hive_core::strategy::{self as generate, config};
use hive_core::time::Duration;
use proptest::prelude::*;
use proptest::sample::{Index, select, subsequence};
use proptest::test_runner::{TestCaseError, TestError, TestRunner};
use serde_json::json;
use serde_json::value::{RawValue, to_raw_value};

use super::ask::{Ask, Can, Subject, Through, Typed};
use super::list::{Answer, Done, Go, ListError, Matched, RuleList, SanitizerRules};
use super::point::{Point, Runner, Wait};
use super::rule::{Action, Answered, Rule, Unreachable, Verdict};

/// Makes every test of the suite a test of the calling crate, given a list type.
#[macro_export]
macro_rules! rules_suite {
    ($list:ty) => {
        $crate::rules_suite!(@tests $list;
            the_sanitizer_rules_come_first,
            the_last_rule_of_the_sanitizer_is_asked_after_every_other,
            rules_are_asked_in_their_order,
            the_first_refusal_ends_the_answer,
            a_rewrite_is_what_later_rules_see,
            context_is_added_in_order,
            an_answer_holds_only_what_the_point_can_take,
            the_point_of_a_permission_takes_no_rewrite,
            a_rule_that_only_reports_changes_no_answer,
            the_list_never_grants_a_permission,
            every_rule_that_matched_is_recorded_by_name,
            a_rule_that_does_not_match_is_not_recorded,
            a_rule_on_another_point_is_not_asked,
            an_agent_on_a_point_of_milliseconds_is_refused,
            a_script_on_a_point_of_milliseconds_is_refused,
            two_rules_of_one_name_are_refused,
            a_rule_that_only_reports_and_fails_closed_is_refused,
            a_rule_on_no_point_is_refused,
            a_rule_of_the_sanitizer_answered_at_the_home_is_refused,
            a_point_fails_closed_where_a_rule_that_cannot_be_asked_does,
            a_point_with_no_rule_fails_open,
            a_rule_that_panics_leaves_the_ask_unanswered,
            one_ask_gives_one_answer,
        );
    };
    (@tests $list:ty; $($test:ident),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                $crate::contract::suite::$test::<$list>();
            }
        )*
    };
}

/// Makes the tests of a list that lets whoever asks start a template tests of the calling crate,
/// given its type. It stands beside [`rules_suite!`](crate::rules_suite), whose asks can start none.
#[macro_export]
macro_rules! rules_starting_suite {
    ($list:ty) => {
        $crate::rules_suite!(@tests $list;
            a_template_starts_where_whoever_asks_can_start_one,
            a_template_starts_at_no_point_that_waits_less_than_minutes,
        );
    };
}

// The tests.

/// A rule of the sanitizer is asked before every other rule: the rules of the value of the
/// sanitizer's rules first, in their order, and then the others.
pub fn the_sanitizer_rules_come_first<L: RuleList>() {
    hold::<L, _>(
        "the_sanitizer_rules_come_first",
        "the sanitizer's rules first",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let sanitizer = |name: &RuleName| spec_of(&case.specs, name).sanitizer;
            let late = ran
                .asked
                .iter()
                .position(|(name, _)| !sanitizer(name))
                .and_then(|other| {
                    ran.asked[other..]
                        .iter()
                        .find(|(name, _)| sanitizer(name))
                        .map(|(name, _)| (&ran.asked[other].0, name))
                });
            match late {
                None => Ok(()),
                Some((other, first)) => fail(format!(
                    "It asked {other} before {first}, a rule of the sanitizer. Next: order the rules in RuleList::new, the rules of the SanitizerRules first in their order and then the others in the order given"
                )),
            }
        },
    );
}

/// The last rule of the sanitizer is asked after every other rule, and is passed over nowhere: it is
/// asked where it stands on the point and no rule before it ended the answer. A list that leaves it out
/// lets go on what nobody read. The rules before it are asked as without it.
pub fn the_last_rule_of_the_sanitizer_is_asked_after_every_other<L: RuleList>() {
    hold::<L, _>(
        "the_last_rule_of_the_sanitizer_is_asked_after_every_other",
        "the last rule of the sanitizer after every other",
        (one_more(1..9), ask()),
        |((specs, last, _), ask)| {
            let without = answered::<L>(specs, ask)?;
            let (log, mut last) = (Log::default(), last.clone());
            last.answered = Answered::Node;
            let (sanitizer, others) = toys(specs, &log);
            let sanitizer = SanitizerRules::new(sanitizer);
            let last_rule = toy_of(&last, &log);
            let list = sanitizer
                .and_then(|sanitizer| sanitizer.ending(last_rule))
                .and_then(|sanitizer| L::new(sanitizer, others));
            let list: L = made_well(list)?;
            let _ = list.answer(ask);
            let asked = take(&log);
            let mut expected = names(&without.asked);
            if without.answer.go == Go::On && last.points.contains(&ask.point) {
                expected.push(&last.name);
            }
            if names(&asked) != expected {
                return fail(format!(
                    "It asked {:?}, and the last rule of the sanitizer is {}, so it asks {expected:?}. Next: put SanitizerRules::last at the end of the list in RuleList::new, after the others in the order given",
                    names(&asked),
                    last.name
                ));
            }
            Ok(())
        },
    );
}

/// Of the sanitizer's rules and of the others, each rule on the point is asked in the order given,
/// and none is passed over until the answer ends.
pub fn rules_are_asked_in_their_order<L: RuleList>() {
    hold::<L, _>(
        "rules_are_asked_in_their_order",
        "the rules in the order given",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            for sanitizer in [true, false] {
                let given: Vec<&RuleName> = order(&case.specs, case.ask.point)
                    .into_iter()
                    .filter(|spec| spec.sanitizer == sanitizer)
                    .map(|spec| &spec.name)
                    .collect();
                let asked: Vec<&RuleName> = ran
                    .asked
                    .iter()
                    .map(|(name, _)| name)
                    .filter(|name| {
                        case.specs
                            .iter()
                            .any(|spec| &spec.name == *name && spec.sanitizer == sanitizer)
                    })
                    .collect();
                if !given.starts_with(&asked) {
                    let which = if sanitizer {
                        "of the sanitizer"
                    } else {
                        "of no sanitizer"
                    };
                    return fail(format!(
                        "Of the rules {which} on {:?} it asked {asked:?}, and their order is {given:?}. Next: ask every rule that stands on the point in the order given, and pass over none",
                        case.ask.point
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The first refusal, hold or raise that the point can take ends the answer, and so does a rule
/// that fails closed where it could not be applied: no rule after it is asked, and the answer says
/// who ended it and why.
pub fn the_first_refusal_ends_the_answer<L: RuleList>() {
    hold::<L, _>(
        "the_first_refusal_ends_the_answer",
        "the first refusal, hold or raise ends the answer",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let model = model(case);
            let (asked, expected) = (names(&ran.asked), names(&model.asked));
            if asked != expected {
                return fail(format!(
                    "It asked {asked:?}, and the answer ends after {expected:?}. Next: stop asking at the first rule whose refusal, hold or raise the point can take, or that fails closed where it could not be applied, and ask every rule before it"
                ));
            }
            if ran.answer.go != model.answer.go {
                return fail(format!(
                    "Its answer says {:?}, and the rules say {:?}. Next: end the answer with the rule that ended it, its reason and its item, or with Go::closed where a rule fails closed",
                    ran.answer.go, model.answer.go
                ));
            }
            Ok(())
        },
    );
}

/// A rule after a rewrite is given what passes as it was rewritten, and the answer holds the last
/// rewrite, also where a later rule refuses or holds.
pub fn a_rewrite_is_what_later_rules_see<L: RuleList>() {
    hold::<L, _>(
        "a_rewrite_is_what_later_rules_see",
        "a rewrite is what every later rule sees",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let model = model(case);
            for ((name, given), (_, seen)) in ran.asked.iter().zip(&model.asked) {
                if given != seen {
                    return fail(format!(
                        "It gave {name} the subject {:?}, and the rewrites before it left {:?}. Next: give each rule the ask with the subject that the last rewrite before it left (Subject::rewritten)",
                        given.subject, seen.subject
                    ));
                }
            }
            let text = |answer: &Answer| {
                answer
                    .rewritten
                    .as_deref()
                    .map(RawValue::get)
                    .map(str::to_owned)
            };
            if text(&ran.answer) != text(&model.answer) {
                return fail(format!(
                    "Its answer holds the rewrite {:?}, and the last rewrite applied is {:?}. Next: keep the last rewrite that was applied in the answer, also where a later rule refuses or holds",
                    text(&ran.answer),
                    text(&model.answer)
                ));
            }
            Ok(())
        },
    );
}

/// The context of every rule that added it, in the order asked, and nothing else.
pub fn context_is_added_in_order<L: RuleList>() {
    hold::<L, _>(
        "context_is_added_in_order",
        "context is added in order",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let model = model(case);
            if ran.answer.context != model.answer.context {
                return fail(format!(
                    "Its answer adds the context {:?}, and the rules added {:?}. Next: add the text of each context that was applied, in the order asked",
                    ran.answer.context, model.answer.context
                ));
            }
            Ok(())
        },
    );
}

/// No refusal where the point cannot refuse, no hold where it cannot hold, no rewrite where it
/// cannot rewrite or the subject has nothing to rewrite, no context where it cannot add context.
/// What it cannot take is recorded as unable, and the rule's behaviour when unreachable applies.
pub fn an_answer_holds_only_what_the_point_can_take<L: RuleList>() {
    hold::<L, _>(
        "an_answer_holds_only_what_the_point_can_take",
        "an answer never holds more than its point can take",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let can = can_take(&case.ask);
            let rewritable = can.rewrite && case.ask.subject.rewritten(&raw_of("x")).is_some();
            let more = match &ran.answer.go {
                Go::Refused { .. } if !can.refuse => Some("a refusal"),
                Go::Held { .. } if !can.hold => Some("a hold"),
                _ if ran.answer.rewritten.is_some() && !rewritable => Some("a rewrite"),
                _ if !ran.answer.context.is_empty() && !can.add_context => Some("context"),
                _ => None,
            };
            if let Some(more) = more {
                return fail(format!(
                    "Its answer holds {more}, and the point can take only {can:?} of a subject {:?}. Next: record what the point cannot take as Done::Unable and let the rule's Unreachable decide: closed refuses where the point can refuse, and everything else lets it pass",
                    case.ask.subject
                ));
            }
            let model = model(case);
            for found in &ran.answer.matched {
                let expected = model.answer.matched.iter().find(|m| m.rule == found.rule);
                if let Some(expected) = expected
                    && expected.done != found.done
                {
                    return fail(format!(
                        "It recorded {:?} of {} as {:?}, at a point that can take {can:?}, and it is {:?}. Next: apply what the point can take, and record the rest as Done::Unable",
                        found.verdict, found.rule, found.done, expected.done
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The point of a permission takes no rewrite, whatever the ask says that the harness lets the
/// answer do there: a rewritten request is a yes in the harness's own form. Every rewrite asked for
/// there is recorded as unable, the rule's behaviour when unreachable applies in its place, every
/// later rule sees what came in, and the answer holds no rewrite. The asks are of a tool call at
/// the point of a permission, with a rewrite allowed, and every rule that runs code stands there.
pub fn the_point_of_a_permission_takes_no_rewrite<L: RuleList>() {
    hold::<L, _>(
        "the_point_of_a_permission_takes_no_rewrite",
        "the point of a permission takes no rewrite",
        (case(), tool_call()),
        |(case, subject)| {
            let mut case = case.clone();
            case.ask.point = Point::PermissionRequested;
            case.ask.subject = subject.clone();
            case.ask.can.rewrite = true;
            for spec in &mut case.specs {
                if spec.runs == Runner::Code && !spec.points.contains(&case.ask.point) {
                    spec.points.push(case.ask.point);
                }
            }
            let ran = answered::<L>(&case.specs, &case.ask)?;
            if let Some(rewritten) = &ran.answer.rewritten {
                return fail(format!(
                    "At {:?} its answer holds the rewrite {}. Next: apply no rewrite at the point of a permission, whatever Ask::can says (Point::most), and record it as Done::Unable",
                    case.ask.point,
                    rewritten.get()
                ));
            }
            let model = model(&case);
            if ran.answer != model.answer || ran.asked != model.asked {
                return fail(format!(
                    "At {:?} it asked {:?} and answered {:?}, and with no rewrite applied it asks {:?} and answers {:?}. Next: record a rewrite at the point of a permission as Done::Unable, let the rule's Unreachable decide in its place, and give later rules what came in",
                    case.ask.point,
                    names(&ran.asked),
                    ran.answer,
                    names(&model.asked),
                    model.answer
                ));
            }
            Ok(())
        },
    );
}

/// At a point of minutes, where whoever asks can start a use of a template, a rule that asks for one
/// is recorded as [`Done::Starts`] with its own [`Unreachable`], also where that is closed. The
/// answer is the one without that rule but for the record of it, and the next rule is asked. A rule
/// that only reports starts none. Every rule of the case stands on the point, and one more asks for
/// a template.
pub fn a_template_starts_where_whoever_asks_can_start_one<L: RuleList>() {
    hold::<L, _>(
        "a_template_starts_where_whoever_asks_can_start_one",
        "a template starts where whoever asks can start one",
        (one_more(1..8), ask(), a_point_of(true), a_template()),
        |((specs, one, place), ask, point, template)| {
            let mut case = Case {
                specs: specs.clone(),
                ask: ask.clone(),
            };
            case.ask.point = *point;
            case.ask.can.start = true;
            let mut one = one.clone();
            one.verdict = Some(template.clone());
            case.specs.insert(*place, one);
            for spec in &mut case.specs {
                if !spec.points.contains(point) {
                    spec.points.push(*point);
                }
            }
            let ran = answered::<L>(&case.specs, &case.ask)?;
            for found in &ran.answer.matched {
                let spec = spec_of(&case.specs, &found.rule);
                if !matches!(found.verdict, Verdict::Run { .. }) {
                    continue;
                }
                let expected = if spec.reports_only {
                    Done::Unable
                } else {
                    Done::Starts {
                        or: spec.unreachable,
                    }
                };
                if found.done != expected {
                    return fail(format!(
                        "At {point:?} it recorded the template of {} as {:?}, and it is {expected:?}. Next: record a template as Done::Starts with the unreachable of its rule where Ask::can and Point::most both let one start, and as Done::Unable for a rule that only reports",
                        found.rule, found.done
                    ));
                }
            }
            let mut silent = case.specs.clone();
            for spec in &mut silent {
                if matches!(spec.verdict, Some(Verdict::Run { .. })) {
                    spec.verdict = None;
                }
            }
            let mut left = answered::<L>(&silent, &case.ask)?;
            // That somebody can start a use takes nothing from what the other rules ask for.
            let told = model(&Case {
                specs: silent,
                ask: case.ask.clone(),
            });
            if left.answer != told.answer || left.asked != told.asked {
                return fail(format!(
                    "At {point:?} it asks {:?} and answers {:?} to an ask that can start a template, and the rules that ask for none ask {:?} and answer {:?}. Next: apply every other verdict as for an ask that can start none",
                    names(&left.asked),
                    left.answer,
                    names(&told.asked),
                    told.answer
                ));
            }
            let mut with = ran.answer.clone();
            with.matched
                .retain(|found| !matches!(found.verdict, Verdict::Run { .. }));
            if with != left.answer || ran.asked != left.asked {
                left.answer.matched.clear();
                return fail(format!(
                    "At {point:?} it asked {:?} and answered {with:?}, and with no template asked for it asks {:?} and answers {:?}. Next: let a template that starts end no answer and change nothing of it",
                    names(&ran.asked),
                    names(&left.asked),
                    left.answer
                ));
            }
            Ok(())
        },
    );
}

/// At a point of milliseconds or seconds no template starts, whatever the ask says that whoever asks
/// can do: the answer is the one to the ask of somebody who can start none.
pub fn a_template_starts_at_no_point_that_waits_less_than_minutes<L: RuleList>() {
    hold::<L, _>(
        "a_template_starts_at_no_point_that_waits_less_than_minutes",
        "a template starts at a point of minutes alone",
        (one_more(1..8), ask(), a_point_of(false), a_template()),
        |((specs, one, place), ask, point, template)| {
            let mut case = Case {
                specs: specs.clone(),
                ask: ask.clone(),
            };
            case.ask.point = *point;
            let mut one = one.clone();
            one.runs = Runner::Code;
            one.points = vec![*point];
            one.verdict = Some(template.clone());
            case.specs.insert(*place, one);
            case.ask.can.start = false;
            let without = answered::<L>(&case.specs, &case.ask)?;
            case.ask.can.start = true;
            let ran = answered::<L>(&case.specs, &case.ask)?;
            if ran.answer != without.answer {
                return fail(format!(
                    "At {point:?} it answers {:?} to an ask that can start a template, and {:?} to one that cannot. Next: hold the ask to Point::most, which lets a template start at the points of minutes alone",
                    ran.answer, without.answer
                ));
            }
            Ok(())
        },
    );
}

/// A rule that only reports is recorded, and no verdict of it but `Allow` changes the answer: a
/// hook may send it without waiting.
pub fn a_rule_that_only_reports_changes_no_answer<L: RuleList>() {
    hold::<L, _>(
        "a_rule_that_only_reports_changes_no_answer",
        "a rule that only reports changes no answer",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let silent: Vec<Spec> = case
                .specs
                .iter()
                .cloned()
                .map(|mut spec| {
                    if spec.reports_only {
                        spec.verdict = None;
                    }
                    spec
                })
                .collect();
            let without = answered::<L>(&silent, &case.ask)?;
            let effect = |answer: &Answer| {
                (
                    answer.go.clone(),
                    answer
                        .rewritten
                        .as_deref()
                        .map(RawValue::get)
                        .map(str::to_owned),
                    answer.context.clone(),
                )
            };
            if effect(&ran.answer) != effect(&without.answer) {
                return fail(format!(
                    "With its rules that only report it answers {:?}, and without them {:?}. Next: record a verdict of a rule that only reports, other than Allow, as Done::Unable, and let it change nothing",
                    effect(&ran.answer),
                    effect(&without.answer)
                ));
            }
            for found in &ran.answer.matched {
                let reports = spec_of(&case.specs, &found.rule).reports_only;
                if reports
                    && found.verdict != Verdict::Act(Action::Allow)
                    && found.done != Done::Unable
                {
                    return fail(format!(
                        "It recorded {:?} of {}, a rule that only reports, as {:?}. Next: record it as Done::Unable",
                        found.verdict, found.rule, found.done
                    ));
                }
            }
            Ok(())
        },
    );
}

/// The list grants nothing: a rule's `Allow` says that it has no objection, so the answer with it
/// is the answer with that rule not matching, but for the record of what matched, and the rules
/// after it are asked as they would be. It holds at the point of the ask, and again with the ask
/// at the point of a permission, where an answer that goes on says that the list did not decide.
pub fn the_list_never_grants_a_permission<L: RuleList>() {
    hold::<L, _>(
        "the_list_never_grants_a_permission",
        "an Allow says that its rule has no objection, and the list never grants a permission",
        case(),
        |case| {
            let mut permission = case.ask.clone();
            permission.point = Point::PermissionRequested;
            for ask in [&case.ask, &permission] {
                let ran = answered::<L>(&case.specs, ask)?;
                let silent: Vec<Spec> = case
                    .specs
                    .iter()
                    .cloned()
                    .map(|mut spec| {
                        if spec.verdict == Some(Verdict::Act(Action::Allow)) {
                            spec.verdict = None;
                        }
                        spec
                    })
                    .collect();
                let without = answered::<L>(&silent, ask)?;
                let effect = |ran: &Ran| {
                    (
                        ran.answer.go.clone(),
                        ran.answer
                            .rewritten
                            .as_deref()
                            .map(RawValue::get)
                            .map(str::to_owned),
                        ran.answer.context.clone(),
                        names(&ran.asked)
                            .into_iter()
                            .cloned()
                            .collect::<Vec<RuleName>>(),
                    )
                };
                if effect(&ran) != effect(&without) {
                    return fail(format!(
                        "At {:?}, with its rules that allow it answers {:?} and asks {:?}, and with those rules not matching it answers {:?} and asks {:?}. Next: apply Allow as no objection, which changes nothing but the record of what matched, and never let it grant what passes",
                        ask.point,
                        ran.answer.go,
                        names(&ran.asked),
                        without.answer.go,
                        names(&without.asked)
                    ));
                }
            }
            Ok(())
        },
    );
}

/// Every rule that matched is in the answer by its name, in the order asked, with what it asked
/// for and what became of it.
pub fn every_rule_that_matched_is_recorded_by_name<L: RuleList>() {
    hold::<L, _>(
        "every_rule_that_matched_is_recorded_by_name",
        "every rule that matched is recorded by name",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            let model = model(case);
            if ran.answer.matched != model.answer.matched {
                return fail(format!(
                    "Its answer records {:#?}, and the rules that matched are {:#?}. Next: record each rule that matched by its name, with its verdict and what became of it, in the order asked",
                    ran.answer.matched, model.answer.matched
                ));
            }
            Ok(())
        },
    );
}

/// A rule whose condition does not hold is not in the answer, and neither is a rule that was not
/// asked.
pub fn a_rule_that_does_not_match_is_not_recorded<L: RuleList>() {
    hold::<L, _>(
        "a_rule_that_does_not_match_is_not_recorded",
        "a rule that does not match is not recorded",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            for found in &ran.answer.matched {
                let asked = ran.asked.iter().any(|(name, _)| *name == found.rule);
                let matches = case
                    .specs
                    .iter()
                    .any(|spec| spec.name == found.rule && spec.verdict.is_some());
                if !asked || !matches {
                    return fail(format!(
                        "Its answer records {}, which {}. Next: record a rule only where it was asked and its evaluate gave a verdict",
                        found.rule,
                        if asked {
                            "did not match"
                        } else {
                            "was not asked"
                        }
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A rule is asked only at its points.
pub fn a_rule_on_another_point_is_not_asked<L: RuleList>() {
    hold::<L, _>(
        "a_rule_on_another_point_is_not_asked",
        "a rule is asked only at its points",
        case(),
        |case| {
            let ran = answered::<L>(&case.specs, &case.ask)?;
            for (name, _) in &ran.asked {
                let points = &spec_of(&case.specs, name).points;
                if !points.contains(&case.ask.point) {
                    return fail(format!(
                        "It asked {name}, which stands on {points:?}, at {:?}. Next: ask only the rules whose points hold the asked point",
                        case.ask.point
                    ));
                }
            }
            Ok(())
        },
    );
}

/// A rule that runs an agent makes no list where one of its points waits milliseconds or seconds,
/// and makes one where its points wait minutes.
pub fn an_agent_on_a_point_of_milliseconds_is_refused<L: RuleList>() {
    runs_only_where_the_page_allows::<L>(
        "an_agent_on_a_point_of_milliseconds_is_refused",
        Runner::Agent,
    );
}

/// A rule that runs a script makes no list where one of its points waits milliseconds, and makes
/// one where its points wait seconds or minutes.
pub fn a_script_on_a_point_of_milliseconds_is_refused<L: RuleList>() {
    runs_only_where_the_page_allows::<L>(
        "a_script_on_a_point_of_milliseconds_is_refused",
        Runner::Script,
    );
}

/// Two rules of one name make no list, wherever they stand and whatever else they state.
pub fn two_rules_of_one_name_are_refused<L: RuleList>() {
    hold::<L, _>(
        "two_rules_of_one_name_are_refused",
        "two rules of one name make no list",
        (one_more(2..9), any::<Index>()),
        |((specs, extra, at), twin)| {
            let name = specs[twin.index(specs.len())].name.clone();
            let mut extra = extra.clone();
            extra.name = name.clone();
            refused::<L>(&insert(specs, &extra, *at), &ListError::SameName(name))
        },
    );
}

/// A rule that only reports and fails closed makes no list.
pub fn a_rule_that_only_reports_and_fails_closed_is_refused<L: RuleList>() {
    hold::<L, _>(
        "a_rule_that_only_reports_and_fails_closed_is_refused",
        "a rule that only reports fails open",
        one_more(1..9),
        |(specs, extra, at)| {
            let mut extra = extra.clone();
            extra.reports_only = true;
            extra.unreachable = Unreachable::Closed;
            let error = ListError::ReportsClosed(extra.name.clone());
            refused::<L>(&insert(specs, &extra, *at), &error)
        },
    );
}

/// A rule on no point makes no list.
pub fn a_rule_on_no_point_is_refused<L: RuleList>() {
    hold::<L, _>(
        "a_rule_on_no_point_is_refused",
        "a rule stands on a point",
        one_more(1..9),
        |(specs, extra, at)| {
            let mut extra = extra.clone();
            extra.points.clear();
            let error = ListError::NoPoint(extra.name.clone());
            refused::<L>(&insert(specs, &extra, *at), &error)
        },
    );
}

/// A rule of the sanitizer that is answered at the home makes no list, wherever it stands among
/// the sanitizer's rules, and also as the last one: the sanitizer's matching stays on the node, where the values are. The
/// value of the sanitizer's rules refuses it as it is made, so no list is given one. Only this
/// crate makes that value, and the suite makes its own from its toy rules.
pub fn a_rule_of_the_sanitizer_answered_at_the_home_is_refused<L: RuleList>() {
    hold::<L, _>(
        "a_rule_of_the_sanitizer_answered_at_the_home_is_refused",
        "a rule of the sanitizer is answered on the node",
        one_more(1..9),
        |(specs, extra, at)| {
            let mut extra = extra.clone();
            extra.sanitizer = true;
            extra.answered = Answered::Home;
            let error = ListError::SanitizerAtHome(extra.name.clone());
            refused::<L>(&insert(specs, &extra, *at), &error)?;
            let (log, none) = (Log::default(), SanitizerRules::new(Rules::new()));
            let last = none.and_then(|none| none.ending(toy_of(&extra, &log)));
            match last {
                Err(why) if why == error => Ok(()),
                other => fail(format!(
                    "SanitizerRules::ending gave {other:?} for a last rule that is answered at the home. Next: refuse it with {error:?} there"
                )),
            }
        },
    );
}

/// A point fails closed exactly where a rule on it that cannot be asked fails closed, for each
/// place that can be lost. With the home lost, the rules answered at the home cannot be asked, and
/// a rule answered on the node, the sanitizer's among them, is asked there. With the node agent
/// lost, no rule can be asked, and every rule on the point that fails closed counts. So every point
/// that fails closed with the home lost fails closed with the node agent lost.
pub fn a_point_fails_closed_where_a_rule_that_cannot_be_asked_does<L: RuleList>() {
    hold::<L, _>(
        "a_point_fails_closed_where_a_rule_that_cannot_be_asked_does",
        "a point fails closed where a rule that cannot be asked fails closed",
        specs(),
        |specs| {
            let list = made::<L>(specs, &Log::default())?;
            for &point in Point::ALL {
                let (home, node) = (
                    list.unreachable(point, Answered::Home),
                    list.unreachable(point, Answered::Node),
                );
                if home == Unreachable::Closed && node != Unreachable::Closed {
                    return fail(format!(
                        "It says that {point:?} fails closed with the home lost and {node:?} with the node agent lost, where nothing can be asked. Next: fail closed with the node agent lost wherever the point fails closed with the home lost"
                    ));
                }
                for lost in [Answered::Home, Answered::Node] {
                    let closed = specs.iter().any(|spec| {
                        spec.points.contains(&point)
                            && (lost == Answered::Node || spec.answered == Answered::Home)
                            && spec.unreachable == Unreachable::Closed
                    });
                    let expected = if closed {
                        Unreachable::Closed
                    } else {
                        Unreachable::Open
                    };
                    let found = list.unreachable(point, lost);
                    if found != expected {
                        let which = match lost {
                            Answered::Home => {
                                "the home is lost, so a rule on it that is answered at the home and fails closed makes it fail closed, and a rule answered on the node is asked there"
                            }
                            Answered::Node => {
                                "the node agent is lost, so no rule can be asked and every rule on it that fails closed makes it fail closed, the sanitizer's among them"
                            }
                        };
                        return fail(format!(
                            "It says {found:?} of {point:?} with {lost:?} lost, and it is {expected:?}: {which}. Next: count in RuleList::unreachable the rules that fail closed and cannot be asked with that place lost"
                        ));
                    }
                }
            }
            Ok(())
        },
    );
}

/// A point that no rule stands on fails open, asks no rule, and its answer goes on unchanged. The
/// empty list is such a list for every point.
pub fn a_point_with_no_rule_fails_open<L: RuleList>() {
    hold::<L, _>(
        "a_point_with_no_rule_fails_open",
        "a point with no rule fails open",
        case(),
        |case| {
            let empty: &[Spec] = &[];
            for specs in [&case.specs[..], empty] {
                let log = Log::default();
                let list = made::<L>(specs, &log)?;
                for &point in Point::ALL {
                    if specs.iter().any(|spec| spec.points.contains(&point)) {
                        continue;
                    }
                    let mut ask = case.ask.clone();
                    ask.point = point;
                    let answer = list.answer(&ask);
                    let asked = take(&log);
                    if answer != Answer::go_on() || !asked.is_empty() {
                        return fail(format!(
                            "At {point:?}, where no rule stands, it asked {:?} and answered {answer:?}. Next: answer Answer::go_on() at a point that no rule stands on",
                            names(&asked)
                        ));
                    }
                    for lost in [Answered::Home, Answered::Node] {
                        if list.unreachable(point, lost) != Unreachable::Open {
                            return fail(format!(
                                "It says that {point:?}, where no rule stands, fails closed with {lost:?} lost. Next: fail open at a point that no rule stands on"
                            ));
                        }
                    }
                }
            }
            Ok(())
        },
    );
}

/// A rule that panics leaves the ask with no answer: the list catches no panic of a rule and makes
/// up no answer in its place, so the panic goes on to whoever asked, who treats the whole ask as
/// one whose daemon cannot be reached. The rule that panics is the first rule of the sanitizer on
/// the asked point, so every list asks it.
pub fn a_rule_that_panics_leaves_the_ask_unanswered<L: RuleList>() {
    hold::<L, _>(
        "a_rule_that_panics_leaves_the_ask_unanswered",
        "a rule that panics leaves the ask unanswered, and the list makes up no answer",
        (case(), generate::name::<RuleName>()),
        |(case, name)| {
            if case.specs.iter().any(|spec| spec.name == *name) {
                return Ok(());
            }
            let log = Log::default();
            let (mut sanitizer, others) = toys(&case.specs, &log);
            sanitizer.insert(
                0,
                Arc::new(Panics {
                    name: name.clone(),
                    points: vec![case.ask.point],
                }),
            );
            let list = list_of::<L>(sanitizer, others)?;
            let answered = std::panic::catch_unwind(AssertUnwindSafe(|| list.answer(&case.ask)));
            match answered {
                Err(payload) if payload.is::<RulePanicked>() => Ok(()),
                Err(_) => fail(format!(
                    "The rule {name} panicked, and the list went on to a panic of its own. Next: let the panic of the rule go on to whoever asked, as it came"
                )),
                Ok(answer) => fail(format!(
                    "The rule {name} panicked, and the list answered {answer:?}. Next: catch no panic of a rule in RuleList::answer and make up no answer: whoever asks the list catches it and treats the ask as one whose daemon cannot be reached"
                )),
            }
        },
    );
}

/// One ask asked twice of a list, or of a second list made from the same rules, gives one answer
/// and gives each rule the same ask.
pub fn one_ask_gives_one_answer<L: RuleList>() {
    hold::<L, _>(
        "one_ask_gives_one_answer",
        "one ask gives one answer",
        case(),
        |case| {
            let log = Log::default();
            let list = made::<L>(&case.specs, &log)?;
            let first = (list.answer(&case.ask), take(&log));
            let again = (list.answer(&case.ask), take(&log));
            let other = answered::<L>(&case.specs, &case.ask)?;
            for (what, (answer, asked)) in [
                ("asked again", again),
                ("asked of a list made again", (other.answer, other.asked)),
            ] {
                if answer != first.0 || asked != first.1 {
                    return fail(format!(
                        "Its answer {what} is {answer:?}, and the first was {:?}. Next: let the answer depend only on the ask and the rules, and on no state, clock or order of a map",
                        first.0
                    ));
                }
            }
            Ok(())
        },
    );
}

// What the tests share.

/// What a toy rule of the suite states, and what it answers.
#[derive(Clone, Debug)]
struct Spec {
    name: RuleName,
    points: Vec<Point>,
    runs: Runner,
    sanitizer: bool,
    reports_only: bool,
    unreachable: Unreachable,
    answered: Answered,
    verdict: Option<Verdict>,
}

/// Every ask the toy rules of one list were given, in order, with the name of the rule.
type Log = Arc<Mutex<Vec<(RuleName, Ask)>>>;

/// A toy rule: it states its spec, records each ask, and answers with the spec's verdict.
struct Toy {
    spec: Spec,
    log: Log,
}

impl Rule for Toy {
    fn name(&self) -> &RuleName {
        &self.spec.name
    }

    fn points(&self) -> &[Point] {
        &self.spec.points
    }

    fn runs(&self) -> Runner {
        self.spec.runs
    }

    fn reports_only(&self) -> bool {
        self.spec.reports_only
    }

    fn unreachable(&self) -> Unreachable {
        self.spec.unreachable
    }

    fn answered(&self) -> Answered {
        self.spec.answered
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((self.spec.name.clone(), ask.clone()));
        self.spec.verdict.clone()
    }
}

/// A list's rules and one ask of it.
#[derive(Clone, Debug)]
struct Case {
    specs: Vec<Spec>,
    ask: Ask,
}

/// What a list did with a case: its answer, and every ask its rules were given, in order.
struct Ran {
    answer: Answer,
    asked: Vec<(RuleName, Ask)>,
}

/// What the doc of [`RuleList`] says a list does with a case: the asks its rules are given, in
/// order, and the answer.
struct Model {
    asked: Vec<(RuleName, Ask)>,
    answer: Answer,
}

/// Whether a rule that runs this may stand on a point that waits this long, as the page of the
/// interceptor says: code on every point, a script on a point of seconds or minutes, an agent on a
/// point of minutes. It is written here apart from [`Wait::may_run`], so that the suite holds a
/// list to the page and not to that function.
fn the_page_allows(wait: Wait, runs: Runner) -> bool {
    match runs {
        Runner::Code => true,
        Runner::Script => matches!(wait, Wait::Seconds | Wait::Minutes),
        Runner::Agent => matches!(wait, Wait::Minutes),
    }
}

/// What the point of an ask can take: what the ask says the harness lets the answer do, with no
/// rewrite at the point of a permission, since a rewrite there is a yes in the harness's own form.
/// It is written here apart from [`Point::most`], so that the suite holds a list to the rule and
/// not to that function.
fn can_take(ask: &Ask) -> Can {
    let mut can = ask.can;
    if ask.point == Point::PermissionRequested {
        can.rewrite = false;
    }
    can
}

/// The rules on a point in the order a list asks them: the sanitizer's first, each part in the
/// order given.
fn order(specs: &[Spec], point: Point) -> Vec<&Spec> {
    let on = |spec: &&Spec| spec.points.contains(&point);
    let first = specs.iter().filter(|spec| spec.sanitizer).filter(on);
    let rest = specs.iter().filter(|spec| !spec.sanitizer).filter(on);
    first.chain(rest).collect()
}

/// What the doc of [`RuleList`] says a list does with a case.
fn model(case: &Case) -> Model {
    let mut ask = case.ask.clone();
    let mut model = Model {
        asked: Vec::new(),
        answer: Answer::go_on(),
    };
    for spec in order(&case.specs, ask.point) {
        model.asked.push((spec.name.clone(), ask.clone()));
        let Some(verdict) = &spec.verdict else {
            continue;
        };
        let (done, end) = step(spec, verdict, &mut ask, &mut model.answer);
        model.answer.matched.push(Matched {
            rule: spec.name.clone(),
            verdict: verdict.clone(),
            done,
        });
        if let Some(go) = end {
            model.answer.go = go;
            break;
        }
    }
    model
}

/// What becomes of one verdict, by the doc of [`RuleList`]: whether it was applied, and the end of
/// the answer where it ends it. A rewrite and context that are applied go into the ask and the
/// answer.
fn step(spec: &Spec, verdict: &Verdict, ask: &mut Ask, answer: &mut Answer) -> (Done, Option<Go>) {
    let can = can_take(ask);
    let by = || spec.name.clone();
    let reports = spec.reports_only && *verdict != Verdict::Act(Action::Allow);
    let applied = match verdict {
        _ if reports => None,
        Verdict::Act(Action::Allow) => Some(None),
        Verdict::Act(Action::Deny { reason }) if can.refuse => Some(Some(Go::Refused {
            by: by(),
            reason: reason.clone(),
        })),
        Verdict::Act(Action::Hold { reason }) if can.hold => Some(Some(Go::Held {
            by: by(),
            reason: reason.clone(),
            item: None,
        })),
        Verdict::Act(Action::Raise { item, reason }) if can.hold => Some(Some(Go::Held {
            by: by(),
            reason: reason.clone(),
            item: Some(item.clone()),
        })),
        Verdict::Act(Action::Rewrite { with }) if can.rewrite => {
            ask.subject.rewritten(with).map(|subject| {
                ask.subject = subject;
                answer.rewritten = Some(with.clone());
                None
            })
        }
        Verdict::Act(Action::AddContext { text }) if can.add_context => {
            answer.context.push(text.clone());
            Some(None)
        }
        _ => None,
    };
    match applied {
        Some(end) => (Done::Applied, end),
        None => {
            let closed = spec.unreachable == Unreachable::Closed && can.refuse;
            (Done::Unable, closed.then(|| Go::closed(by())))
        }
    }
}

/// What a rule of the suite panics with.
struct RulePanicked;

/// A rule of the sanitizer, answered on the node, that panics when it is asked. It panics without
/// the hook of panics, so that a passing test prints nothing.
struct Panics {
    name: RuleName,
    points: Vec<Point>,
}

impl Rule for Panics {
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
        Unreachable::Closed
    }

    fn answered(&self) -> Answered {
        Answered::Node
    }

    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        std::panic::resume_unwind(Box::new(RulePanicked))
    }
}

/// Rules, in an order.
type Rules = Vec<Arc<dyn Rule>>;

/// The toy rules of these specs, recording into one log: the sanitizer's, and the others, each in
/// the order of the specs.
fn toys(specs: &[Spec], log: &Log) -> (Rules, Rules) {
    let toy = |spec: &Spec| toy_of(spec, log);
    let (sanitizer, others): (Vec<&Spec>, Vec<&Spec>) =
        specs.iter().partition(|spec| spec.sanitizer);
    (
        sanitizer.into_iter().map(toy).collect(),
        others.into_iter().map(toy).collect(),
    )
}

/// The toy rule of this spec, recording into this log.
fn toy_of(spec: &Spec, log: &Log) -> Arc<dyn Rule> {
    Arc::new(Toy {
        spec: spec.clone(),
        log: Arc::clone(log),
    })
}

/// What making the value of the sanitizer's rules and then the list of both gives.
fn made_of<L: RuleList>(sanitizer: Rules, others: Rules) -> Result<L, ListError> {
    L::new(SanitizerRules::new(sanitizer)?, others)
}

/// The list of these rules, which keep every rule of lists.
fn list_of<L: RuleList>(sanitizer: Rules, others: Rules) -> Result<L, TestCaseError> {
    made_well(made_of(sanitizer, others))
}

/// The list that was made of rules which keep every rule of lists.
fn made_well<L: RuleList>(made: Result<L, ListError>) -> Result<L, TestCaseError> {
    made.map_err(|error| {
        TestCaseError::fail(format!(
            "RuleList::new refused a list that keeps every rule of lists, with \"{error}\". Next: refuse only what ListError names: two rules of one name among the sanitizer's rules and the others, a runner that a point may not run, a rule that only reports and fails closed, and a rule on no point"
        ))
    })
}

/// The list of these specs, which keep every rule of lists.
fn made<L: RuleList>(specs: &[Spec], log: &Log) -> Result<L, TestCaseError> {
    let (sanitizer, others) = toys(specs, log);
    list_of(sanitizer, others)
}

/// What the list of these specs does with an ask.
fn answered<L: RuleList>(specs: &[Spec], ask: &Ask) -> Result<Ran, TestCaseError> {
    let log = Log::default();
    let list = made::<L>(specs, &log)?;
    let answer = list.answer(ask);
    Ok(Ran {
        answer,
        asked: take(&log),
    })
}

/// The asks recorded so far, which leaves the log empty.
fn take(log: &Log) -> Vec<(RuleName, Ask)> {
    core::mem::take(&mut *log.lock().unwrap_or_else(PoisonError::into_inner))
}

/// The names of the rules asked, in order.
fn names(asked: &[(RuleName, Ask)]) -> Vec<&RuleName> {
    asked.iter().map(|(name, _)| name).collect()
}

/// The spec of a rule of a case by its name. A list's rules are the case's, so every name a list
/// gives back is among them.
fn spec_of<'a>(specs: &'a [Spec], name: &RuleName) -> &'a Spec {
    specs
        .iter()
        .find(|spec| spec.name == *name)
        .unwrap_or_else(|| panic!("the list named a rule {name} that it was not given"))
}

/// The specs with one more inserted at a place.
fn insert(specs: &[Spec], extra: &Spec, at: usize) -> Vec<Spec> {
    let mut specs = specs.to_vec();
    specs.insert(at.min(specs.len()), extra.clone());
    specs
}

/// That the list of these specs is refused with this error.
fn refused<L: RuleList>(specs: &[Spec], expected: &ListError) -> Result<(), TestCaseError> {
    let (sanitizer, others) = toys(specs, &Log::default());
    match made_of::<L>(sanitizer, others) {
        Err(error) if error == *expected => Ok(()),
        Err(error) => fail(format!(
            "SanitizerRules::new and RuleList::new refused the list with {error:?}, and the one rule of lists it breaks is {expected:?}. Next: refuse it with that error, in RuleList::new, or in SanitizerRules::new in crates/hive-rules/src/contract/list.rs for a rule of the sanitizer answered at the home"
        )),
        Ok(_) => fail(format!(
            "SanitizerRules::new and RuleList::new made the list, and it breaks the rule of lists {expected:?}. Next: refuse it with that error, in RuleList::new, or in SanitizerRules::new in crates/hive-rules/src/contract/list.rs for a rule of the sanitizer answered at the home"
        )),
    }
}

/// The two tests of runners: a rule of this runner on a point of minutes and a point of each wait,
/// placed anywhere among rules that keep every rule of lists, makes a list exactly where the page
/// allows it on every one of its points.
fn runs_only_where_the_page_allows<L: RuleList>(test: &str, runs: Runner) {
    let minutes = Point::ALL
        .iter()
        .copied()
        .find(|point| point.wait() == Wait::Minutes)
        .unwrap_or_else(|| panic!("no point waits minutes"));
    hold::<L, _>(
        test,
        "a rule runs only what each of its points may run, by the table of the page of the interceptor",
        one_more(1..9),
        |(specs, extra, at)| {
            for &point in Point::ALL {
                let mut extra = extra.clone();
                extra.runs = runs;
                extra.points = vec![minutes, point];
                let specs = insert(specs, &extra, *at);
                if the_page_allows(point.wait(), runs) {
                    made::<L>(&specs, &Log::default())?;
                } else {
                    let error = ListError::MayNotRun {
                        rule: extra.name.clone(),
                        point,
                        runs,
                    };
                    refused::<L>(&specs, &error)?;
                }
            }
            Ok(())
        },
    );
}

/// A failed case with a reason.
fn fail<T>(reason: String) -> Result<T, TestCaseError> {
    Err(TestCaseError::fail(reason))
}

/// Holds a check over the generated cases, from the one configuration of `hive-core`, and fails
/// with the rule it holds, where that rule is written, what the list did and what to mend, and the
/// smallest case that shows it.
fn hold<L: RuleList, T: Debug>(
    test: &str,
    rule: &str,
    cases: impl Strategy<Value = T>,
    check: impl Fn(&T) -> Result<(), TestCaseError>,
) {
    let mut runner = TestRunner::new(config());
    if let Err(error) = runner.run(&cases, |case| check(&case)) {
        let (why, case) = match error {
            TestError::Fail(why, case) => (why.message().to_owned(), format!("{case:#?}")),
            TestError::Abort(why) => (why.message().to_owned(), String::from("none")),
        };
        panic!(
            "{test}: the rule list {} does not keep the rule \"{rule}\", which the doc of RuleList in crates/hive-rules/src/contract/list.rs states.\n{why}.\nThe smallest case that shows it:\n{case}",
            type_name::<L>()
        );
    }
}

// The generators.

/// A JSON object of one generated text under one field, as a harness gives an input or a result.
fn raw(field: &'static str) -> impl Strategy<Value = Box<RawValue>> {
    generate::reported_text().prop_map(move |text| raw_of_field(field, &text))
}

/// A JSON object of one text under one field.
fn raw_of_field(field: &str, text: &str) -> Box<RawValue> {
    to_raw_value(&json!({ field: text }))
        .unwrap_or_else(|error| panic!("an object of one text is JSON: {error}"))
}

/// A JSON object of one text, as a rewrite gives it.
fn raw_of(text: &str) -> Box<RawValue> {
    raw_of_field("rewritten", text)
}

/// Any verdict: every action, and a template, with the actions that end an answer less often than
/// those that do not, so that a case asks several rules.
fn verdict() -> BoxedStrategy<Verdict> {
    let text = generate::reported_text;
    prop_oneof![
        2 => Just(Verdict::Act(Action::Allow)),
        1 => text().prop_map(|reason| Verdict::Act(Action::Deny { reason })),
        1 => text().prop_map(|reason| Verdict::Act(Action::Hold { reason })),
        3 => raw("rewritten").prop_map(|with| Verdict::Act(Action::Rewrite { with })),
        1 => (generate::needs_you_kind(), text())
            .prop_map(|(item, reason)| Verdict::Act(Action::Raise { item, reason })),
        3 => text().prop_map(|text| Verdict::Act(Action::AddContext { text })),
        1 => a_template(),
    ]
    .boxed()
}

/// Any rule of this name that keeps every rule of lists: a runner, at least one point that may run
/// it, a sanitizer's rule a third of the time, a rule that only reports a quarter of the time and
/// then fails open, either place of answering for a rule that is not the sanitizer's and the node
/// for one that is, and a verdict or none.
fn spec(name: RuleName) -> BoxedStrategy<Spec> {
    let runs = select(vec![
        Runner::Code,
        Runner::Code,
        Runner::Script,
        Runner::Agent,
    ]);
    runs.prop_flat_map(move |runs| {
        let allowed: Vec<Point> = Point::ALL
            .iter()
            .copied()
            .filter(|point| the_page_allows(point.wait(), runs))
            .collect();
        let most = allowed.len();
        let points = subsequence(allowed, 1..=most).prop_shuffle();
        let reports = prop::bool::weighted(0.25);
        let unreachable = select(vec![Unreachable::Open, Unreachable::Closed]);
        let answered = select(vec![Answered::Node, Answered::Home]);
        let verdict = proptest::option::weighted(0.8, verdict());
        let name = name.clone();
        (
            points,
            prop::bool::weighted(0.3),
            reports,
            unreachable,
            answered,
            verdict,
        )
            .prop_map(
                move |(points, sanitizer, reports_only, unreachable, answered, verdict)| Spec {
                    name: name.clone(),
                    points,
                    runs,
                    sanitizer,
                    reports_only,
                    unreachable: if reports_only {
                        Unreachable::Open
                    } else {
                        unreachable
                    },
                    answered: if sanitizer { Answered::Node } else { answered },
                    verdict,
                },
            )
    })
    .boxed()
}

/// Rules of these names, in an order of their own that is not the order of their names.
fn specs_of(names: Vec<RuleName>) -> impl Strategy<Value = Vec<Spec>> {
    names
        .into_iter()
        .map(spec)
        .collect::<Vec<_>>()
        .prop_shuffle()
}

/// Any list of up to seven rules that keep every rule of lists, the empty list among them.
fn specs() -> impl Strategy<Value = Vec<Spec>> {
    proptest::collection::btree_set(generate::name::<RuleName>(), 0..8)
        .prop_flat_map(|names| specs_of(names.into_iter().collect()))
}

/// A list that keeps every rule of lists, of one rule fewer than the names drawn, one more rule of
/// a name of its own, and a place in the list for it.
fn one_more(names: core::ops::Range<usize>) -> impl Strategy<Value = (Vec<Spec>, Spec, usize)> {
    proptest::collection::btree_set(generate::name::<RuleName>(), names).prop_flat_map(|names| {
        let mut names: Vec<RuleName> = names.into_iter().collect();
        let last = names
            .pop()
            .unwrap_or_else(|| panic!("one name is drawn at least"));
        let places = names.len();
        (specs_of(names), spec(last), 0..=places)
    })
}

/// Any point that waits for minutes, or any other.
fn a_point_of(minutes: bool) -> impl Strategy<Value = Point> {
    let points = Point::ALL.iter().copied();
    let points = points.filter(|point| (point.wait() == Wait::Minutes) == minutes);
    select(points.collect::<Vec<Point>>())
}

/// Any verdict that runs a template, for an hour at most.
fn a_template() -> impl Strategy<Value = Verdict> {
    let limit = (0..=3_600_000_u64).prop_map(|millis| {
        Duration::from_millis(millis)
            .unwrap_or_else(|error| panic!("an hour is a duration: {error:?}"))
    });
    (generate::name(), limit).prop_map(|(template, limit)| Verdict::Run { template, limit })
}

/// Any tool call: any tool, of a class or none, with any input.
fn tool_call() -> BoxedStrategy<Subject> {
    (
        generate::external_id(),
        proptest::option::of(generate::tool_class()),
        raw("input"),
    )
        .prop_map(|(tool, class, input)| Subject::ToolCall { tool, class, input })
        .boxed()
}

/// Any subject: a prompt, a tool call, a tool's result, a spawn or a point of the lifecycle.
fn subject() -> BoxedStrategy<Subject> {
    let tool = || {
        (
            generate::external_id(),
            proptest::option::of(generate::tool_class()),
        )
    };
    let typed = select(vec![Typed::Person, Typed::Nobody]);
    prop_oneof![
        (generate::reported_text(), typed)
            .prop_map(|(text, typed)| Subject::Prompt { text, typed }),
        tool_call(),
        (tool(), raw("output")).prop_map(|((tool, class), output)| Subject::ToolResult {
            tool,
            class,
            output
        }),
        (
            proptest::option::of(generate::name()),
            proptest::option::of(generate::dial()),
            raw("input"),
        )
            .prop_map(|(role, model, input)| Subject::Spawn { role, model, input }),
        Just(Subject::Lifecycle),
    ]
    .boxed()
}

/// Any ask: of every point, through either asker, with any part of its tree known, any subject,
/// and any of what a point can take. Whoever asks can start no template: the tests of
/// [`rules_starting_suite!`](crate::rules_starting_suite) say where one can.
fn ask() -> BoxedStrategy<Ask> {
    use proptest::option::of;
    let tree = (
        of(generate::name()),
        of(generate::id(RunId::new)),
        of(generate::id(AgentId::new)),
        of(generate::id(SessionId::new)),
        of(generate::id(TurnId::new)),
    );
    let can = any::<[bool; 4]>().prop_map(|[refuse, hold, rewrite, add_context]| {
        Can::new(refuse, hold, rewrite, add_context)
    });
    (
        select(Point::ALL.to_vec()),
        select(vec![Through::Hook, Through::Gateway]),
        generate::timestamp(),
        generate::id(NodeId::new),
        tree,
        subject(),
        can,
    )
        .prop_map(
            |(point, through, at, node, (harness, run, agent, session, turn), subject, can)| {
                let mut ask = Ask::new(point, through, at, node, subject);
                ask.harness = harness;
                ask.run = run;
                ask.agent = agent;
                ask.session = session;
                ask.turn = turn;
                ask.can = can;
                ask
            },
        )
        .boxed()
}

/// Any list of rules and any ask of it.
fn case() -> impl Strategy<Value = Case> {
    (specs(), ask()).prop_map(|(specs, ask)| Case { specs, ask })
}

#[cfg(test)]
pub(crate) mod toy {
    //! A toy list, which exists for tests only, so that the suite has a list to run against
    //! before the rule list of the daemon exists. It runs the suite by the one line that every
    //! list's crate writes.

    use std::collections::BTreeSet;
    use std::sync::Arc;

    use crate::contract::ask::Ask;
    use crate::contract::list::{Answer, Done, Go, ListError, Matched, RuleList, SanitizerRules};
    use crate::contract::point::Point;
    use crate::contract::rule::{Action, Answered, Rule, Unreachable, Verdict};

    /// The rules in the order they are asked: the sanitizer's first.
    pub(crate) struct ToyList(Vec<Arc<dyn Rule>>);

    impl RuleList for ToyList {
        fn new(sanitizer: SanitizerRules, rules: Vec<Arc<dyn Rule>>) -> Result<Self, ListError> {
            let mut ordered = sanitizer.rules().to_vec();
            ordered.extend(rules);
            ordered.extend(sanitizer.last().cloned());
            let mut names = BTreeSet::new();
            for rule in &ordered {
                let name = rule.name();
                if !names.insert(name.clone()) {
                    return Err(ListError::SameName(name.clone()));
                }
                if rule.points().is_empty() {
                    return Err(ListError::NoPoint(name.clone()));
                }
                if rule.reports_only() && rule.unreachable() == Unreachable::Closed {
                    return Err(ListError::ReportsClosed(name.clone()));
                }
                let runs = rule.runs();
                if let Some(&point) = rule.points().iter().find(|p| !p.wait().may_run(runs)) {
                    return Err(ListError::MayNotRun {
                        rule: name.clone(),
                        point,
                        runs,
                    });
                }
            }
            Ok(Self(ordered))
        }

        fn answer(&self, ask: &Ask) -> Answer {
            let mut ask = ask.clone();
            let mut answer = Answer::go_on();
            let point = ask.point;
            for rule in self.0.iter().filter(|rule| rule.points().contains(&point)) {
                let Some(verdict) = rule.evaluate(&ask) else {
                    continue;
                };
                let can = ask.can.and(point.most());
                let or = rule.unreachable();
                let (done, end) = match apply(rule.as_ref(), &verdict, &mut ask, &mut answer) {
                    Ok(end) => (Done::Applied, end),
                    Err(()) if can.start && !rule.reports_only() && runs(&verdict) => {
                        (Done::Starts { or }, None)
                    }
                    Err(()) => {
                        let closed = or == Unreachable::Closed && can.refuse;
                        (
                            Done::Unable,
                            closed.then(|| Go::closed(rule.name().clone())),
                        )
                    }
                };
                answer.matched.push(Matched {
                    rule: rule.name().clone(),
                    verdict,
                    done,
                });
                if let Some(go) = end {
                    answer.go = go;
                    break;
                }
            }
            answer
        }

        fn unreachable(&self, point: Point, lost: Answered) -> Unreachable {
            let closed = self.0.iter().any(|rule| {
                rule.points().contains(&point)
                    && (lost == Answered::Node || rule.answered() == Answered::Home)
                    && rule.unreachable() == Unreachable::Closed
            });
            if closed {
                Unreachable::Closed
            } else {
                Unreachable::Open
            }
        }
    }

    /// Whether a verdict runs a template.
    fn runs(verdict: &Verdict) -> bool {
        matches!(verdict, Verdict::Run { .. })
    }

    /// Applies a verdict: `Ok` with the end of the answer where it ends it, and `Err` where it
    /// could not be applied.
    fn apply(
        rule: &dyn Rule,
        verdict: &Verdict,
        ask: &mut Ask,
        answer: &mut Answer,
    ) -> Result<Option<Go>, ()> {
        let Verdict::Act(action) = verdict else {
            return Err(());
        };
        if rule.reports_only() && *action != Action::Allow {
            return Err(());
        }
        let by = rule.name().clone();
        let can = ask.can.and(ask.point.most());
        let starts_on = rule.starts_on(ask);
        match action {
            Action::Allow => Ok(None),
            Action::Deny { reason } if can.refuse => Ok(Some(Go::Refused {
                by,
                reason: reason.clone(),
            })),
            Action::Hold { reason } if can.hold => Ok(Some(Go::Held {
                by,
                reason: reason.clone(),
                item: None,
            })),
            Action::Raise { item, reason } if can.hold => Ok(Some(Go::Held {
                by,
                reason: reason.clone(),
                item: Some(item.clone()),
            })),
            Action::Rewrite { with } if can.rewrite => {
                let subject = ask.subject.rewritten(with).ok_or(())?;
                ask.subject = subject;
                ask.starts_on = starts_on.or(ask.starts_on.take());
                answer.rewritten = Some(with.clone());
                Ok(None)
            }
            Action::AddContext { text } if can.add_context => {
                answer.context.push(text.clone());
                Ok(None)
            }
            _ => Err(()),
        }
    }

    crate::rules_suite!(ToyList);
    crate::rules_starting_suite!(ToyList);
}
