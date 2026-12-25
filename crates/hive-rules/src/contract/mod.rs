//! The interface of the interceptor's rules: the points on an agent's path, what may stand on
//! each, what a rule asks, the answer, and what a rule does when it cannot be asked.
//!
//! One hook handler per harness, and the tool gateway, ask one ordered list of rules
//! ([`RuleList`]). The handler holds no state and decides nothing: its adapter turns what the
//! harness gave it into an [`Ask`], and renders the [`Answer`] back into the harness's own reply.
//! What is asked at a point and what is answered are types of this crate, and the adapter's
//! interface names them. A rule is a function of the ask: it reads no clock (the ask carries the
//! time) and does no I/O. A rule that needs what the daemon knows, such as a cache clock or a
//! budget, is built by the daemon with a handle on the projection it reads.
//!
//! - [`point`]: the points, how long each can wait, and what may run on it.
//! - [`ask`]: what passes a point, and what the harness lets the answer do there.
//! - [`rule`]: what a rule states, and what it asks for.
//! - [`list`]: the ordered list, its answer and the record of each rule that matched.
//! - `suite`: the tests every list passes, under the feature `suite`, which a crate names under
//!   its `[dev-dependencies]` alone.

pub mod ask;
pub mod list;
pub mod point;
pub mod rule;
#[cfg(any(test, feature = "suite"))]
pub mod suite;

pub use ask::{Ask, Can, SaidBy, StartsOn, Subject, Through, Typed};
pub use list::{Answer, Done, Go, ListError, Matched, RuleList, SanitizerRules};
pub use point::{Point, Runner, Wait};
pub use rule::{Action, Answered, Rule, Unreachable, Verdict};

#[cfg(test)]
mod tests {
    //! A toy rule, which exists for this test only: it compiles against the interface and answers.

    use std::sync::Arc;

    use hive_core::event::tool::ToolClass;
    use hive_core::id::{ExternalId, NodeId};
    use hive_core::name::RuleName;
    use hive_core::placement::DialSetting;
    use hive_core::time::Timestamp;
    use serde_json::value::{RawValue, to_raw_value};

    use super::suite::toy::ToyList;
    use super::*;
    use crate::sanitizer::rules::{CALL, FILES, Guards, Look, PROMPT, RESULT, UNREAD};

    /// Denies a call of a tool of the class `execute` whose input names `rm -rf`.
    struct NoRemoveAll(RuleName);

    impl Rule for NoRemoveAll {
        fn name(&self) -> &RuleName {
            &self.0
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
            Unreachable::Closed
        }

        fn answered(&self) -> Answered {
            Answered::Home
        }

        fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
            let Subject::ToolCall {
                class: Some(ToolClass::Execute),
                input,
                ..
            } = &ask.subject
            else {
                return None;
            };
            input.get().contains("rm -rf").then(|| {
                Verdict::Act(Action::Deny {
                    reason: String::from("removing a tree whole is not allowed"),
                })
            })
        }
    }

    /// A call of a tool of this class with this command, at a point that can refuse.
    fn call(class: ToolClass, command: &str) -> Ask {
        let input: Box<RawValue> = to_raw_value(&serde_json::json!({ "command": command }))
            .unwrap_or_else(|error| panic!("a command is JSON: {error}"));
        let tool = ExternalId::from_reported("Bash").unwrap_or_else(|error| panic!("{error:?}"));
        let subject = Subject::ToolCall {
            tool,
            class: Some(class),
            input,
        };
        let node = NodeId::new(Timestamp::MIN, [7; hive_core::id::RANDOM_BYTES]);
        let mut ask = Ask::new(
            Point::ToolAboutToRun,
            Through::Hook,
            Timestamp::MIN,
            node,
            subject,
        );
        ask.can = Can::new(true, false, false, false);
        ask
    }

    /// Guards that nobody may ask.
    struct NotAsked;

    impl Guards for NotAsked {
        fn look(&self, ask: &Ask) -> Look {
            panic!("asked what the texts of {ask:?} are searched by")
        }
    }

    /// A program without a home gets a value without a rule. One that has a home gets the rules of the
    /// sanitizer in their order and the one that is asked last, and what they ask is not asked before a hook is.
    #[test]
    fn the_rules_of_the_sanitizer_are_those_that_have_somebody_to_ask() {
        let guards: Arc<dyn Guards> = Arc::new(NotAsked);
        let names = |value: &SanitizerRules| -> Vec<String> {
            let rules = value.rules().iter().chain(value.last());
            rules.map(|rule| rule.name().to_string()).collect()
        };
        assert_eq!(names(&SanitizerRules::of_this_build()), [""; 0]);
        assert_eq!(
            names(&SanitizerRules::asking(&guards)),
            [PROMPT, CALL, FILES, RESULT, UNREAD]
        );
    }

    /// The toy rule denies a call of a tool of the class `execute` whose input names `rm -rf`,
    /// fails closed, and is answered at the home; it answers a call of another class with nothing.
    #[test]
    fn a_toy_rule_compiles_and_answers() {
        let name: RuleName = "no-remove-all"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let list = ToyList::new(
            SanitizerRules::of_this_build(),
            vec![Arc::new(NoRemoveAll(name.clone()))],
        )
        .unwrap_or_else(|error| panic!("the list of the toy rule is refused: {error}"));

        let refused = list.answer(&call(ToolClass::Execute, "rm -rf /"));
        assert_eq!(
            refused.go,
            Go::Refused {
                by: name.clone(),
                reason: String::from("removing a tree whole is not allowed"),
            },
            "the toy rule did not refuse the call"
        );
        assert_eq!(refused.matched.len(), 1, "{refused:?}");
        assert_eq!(refused.matched[0].rule, name);
        assert_eq!(refused.matched[0].done, Done::Applied);

        let read = list.answer(&call(ToolClass::Read, "rm -rf /"));
        assert_eq!(read, Answer::go_on(), "a call of another class is answered");

        for lost in [Answered::Home, Answered::Node] {
            assert_eq!(
                list.unreachable(Point::ToolAboutToRun, lost),
                Unreachable::Closed
            );
            assert_eq!(
                list.unreachable(Point::ToolResultBack, lost),
                Unreachable::Open
            );
        }
    }

    /// Rewrites the call that spawns a worker, and says what the worker starts on then where `says` does.
    struct Rewrites {
        name: RuleName,
        says: Option<StartsOn>,
    }

    impl Rule for Rewrites {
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
                .unwrap_or_else(|error| panic!("no input is JSON: {error}"));
            Some(Verdict::Act(Action::Rewrite { with }))
        }

        fn starts_on(&self, _: &Ask) -> Option<StartsOn> {
            self.says.clone()
        }
    }

    /// Refuses a worker, with what the ask says that it starts on.
    struct Says(RuleName);

    impl Rule for Says {
        fn name(&self) -> &RuleName {
            &self.0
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

        fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
            let reason = match &ask.starts_on {
                None => "nobody looked".to_owned(),
                Some(on) => match on.model() {
                    None => "not known".to_owned(),
                    Some(model) => model.as_str().to_owned(),
                },
            };
            Some(Verdict::Act(Action::Deny { reason }))
        }
    }

    /// A later rule is given what the worker starts on after a rewrite: what the rule that rewrote the
    /// call says of it, and what the ask said before where that rule says nothing, also where the point
    /// takes no rewrite.
    #[test]
    fn a_later_rule_is_given_what_a_worker_starts_on_after_a_rewrite() {
        let on = |model: &str, by: SaidBy| StartsOn::Model {
            model: DialSetting::from_reported(model).unwrap_or_else(|error| panic!("{error:?}")),
            by,
        };
        let named = |name: &str| -> RuleName { name.parse().unwrap_or_else(|_| panic!("{name}")) };
        let asked = || Some(on("model-a", SaidBy::Call));
        let defined = || Some(on("model-b", SaidBy::Definition));
        for (before, says, rewrites, wanted) in [
            (asked(), defined(), true, "model-b"),
            (asked(), None, true, "model-a"),
            (asked(), Some(StartsOn::NotKnown), true, "not known"),
            (Some(StartsOn::NotKnown), defined(), true, "model-b"),
            (None, None, true, "nobody looked"),
            (asked(), defined(), false, "model-a"),
        ] {
            let list = ToyList::new(
                SanitizerRules::of_this_build(),
                vec![
                    Arc::new(Rewrites {
                        name: named("rewrites"),
                        says,
                    }),
                    Arc::new(Says(named("says"))),
                ],
            )
            .unwrap_or_else(|error| panic!("the list of the toy rules is refused: {error}"));
            let mut ask = call(ToolClass::Execute, "x");
            ask.can = Can::new(true, false, rewrites, false);
            ask.starts_on = before;
            let refused = Go::Refused {
                by: named("says"),
                reason: wanted.to_owned(),
            };
            assert_eq!(list.answer(&ask).go, refused, "{ask:?}");
        }
    }

    /// The most that an answer may do at a point leaves out a rewrite at the point of a permission,
    /// a template to start at every point but the three of minutes, and nothing else, and what both
    /// of two lets an answer do is within each.
    #[test]
    fn the_point_of_a_permission_lets_an_answer_rewrite_nothing() {
        let all = Can::new(true, true, true, true).starting();
        let minutes = [
            Point::AgentSaysDone,
            Point::RunAboutToStart,
            Point::RunEnded,
        ];
        for &point in Point::ALL {
            let mut expected = all;
            expected.rewrite = point != Point::PermissionRequested;
            expected.start = minutes.contains(&point);
            assert_eq!(
                point.most(),
                expected,
                "{point:?} lets an answer do another most. Next: mend Point::most in crates/hive-rules/src/contract/point.rs: a rewrite at the point of a permission is a yes, a template starts at the points of minutes alone, and nothing else is left out"
            );
        }
        for bits in 0_u8..32 {
            let mut one = Can::new(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
            assert!(
                !one.start,
                "an ask starts a template where its asker says so"
            );
            one.start = bits & 16 != 0;
            for other in [Can::default(), all, Point::PermissionRequested.most()] {
                let both = one.and(other);
                assert!(
                    both.within(one) && both.within(other),
                    "{one:?} and {other:?}"
                );
                assert_eq!(one.within(other), both == one, "{one:?} within {other:?}");
            }
        }
    }

    /// The words of the page of the interceptor for a point, in its table of what may stand on a
    /// point. A new point does not compile here until it has its words.
    const fn words_of(point: Point) -> &'static str {
        match point {
            Point::PromptSubmitted => "a prompt is submitted",
            Point::ToolAboutToRun => "a tool is about to be called",
            Point::ToolResultBack => "a tool result comes back",
            Point::PermissionRequested => "a permission is requested",
            Point::WorkerAboutToStart => "a worker is about to start",
            Point::WorkerStopped => "a worker stopped",
            Point::Idle => "the session waits for the person",
            Point::Compacting => "the session is about to be compacted",
            Point::SessionAboutToRotate => "a session is about to be rotated",
            Point::SessionAboutToClose => "a session is about to be closed",
            Point::AgentSaysDone => "an agent says it is done",
            Point::RunAboutToStart => "a run is about to start",
            Point::RunEnded => "a run has ended",
        }
    }

    /// The words of the page for how long a point can wait, the first of its column.
    const fn words_of_wait(wait: Wait) -> &'static str {
        match wait {
            Wait::Milliseconds => "milliseconds",
            Wait::Seconds => "seconds",
            Wait::Minutes => "minutes",
        }
    }

    /// The words of the page for what runs, in its column of what may run.
    const fn words_of_runner(runner: Runner) -> &'static str {
        match runner {
            Runner::Code => "code",
            Runner::Script => "a script",
            Runner::Agent => "an agent",
        }
    }

    /// The rows of the table of `docs/concepts/interceptor.md` under "What may stand on a point":
    /// the words of each point, how long the row waits, and what may run on it, by the words of
    /// the page.
    fn rows_of_the_page() -> Vec<(Vec<String>, String, Vec<String>)> {
        let page = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/concepts/interceptor.md");
        let page = std::fs::read_to_string(&page)
            .unwrap_or_else(|error| panic!("{}: {error}", page.display()));
        let page = page.replace("\r\n", "\n");
        let section = page
            .split("\n## What may stand on a point\n")
            .nth(1)
            .unwrap_or_else(|| {
                panic!("the page of the interceptor has no section \"What may stand on a point\"")
            });
        let section = section.split("\n## ").next().unwrap_or_default();
        let table = section
            .split("\n\n")
            .find(|block| block.starts_with('|'))
            .unwrap_or_else(|| panic!("the section \"What may stand on a point\" has no table"));
        table
            .lines()
            .skip(2)
            .map(|row| {
                let cells: Vec<&str> = row.split('|').map(str::trim).collect();
                let cell = |at: usize| cells.get(at).copied().unwrap_or_default();
                let points = cell(1).split(" · ").map(str::to_owned).collect();
                let wait = cell(2)
                    .split(['.', ' '])
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                let runs = cell(3)
                    .trim_end_matches(" only")
                    .split(", ")
                    .map(str::to_owned)
                    .collect();
                (points, wait, runs)
            })
            .collect()
    }

    /// The table of `docs/concepts/interceptor.md` under "What may stand on a point" names every
    /// point of [`Point::ALL`] once and no other, each in the row of how long [`Point::wait`] says
    /// it waits, and each row says what [`Wait::may_run`] lets run there: code everywhere, a script
    /// from seconds on, an agent only on a point of minutes. The check names every breach.
    #[test]
    fn the_points_and_their_waits_are_those_of_the_page() {
        let rows = rows_of_the_page();
        let mut breaches = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (words, wait, runs) in &rows {
            for words in words {
                if !seen.insert(words.as_str()) {
                    breaches.push(format!("\"{words}\": named twice on the page"));
                }
                let Some(&point) = Point::ALL.iter().find(|point| words_of(**point) == words)
                else {
                    breaches.push(format!(
                        "\"{words}\": on the page and no point of Point::ALL"
                    ));
                    continue;
                };
                if words_of_wait(point.wait()) != wait {
                    breaches.push(format!(
                        "{point:?} waits {:?} by Point::wait, and the page puts it in a row of {wait}",
                        point.wait()
                    ));
                }
            }
            let Some(&row_wait) = [Wait::Milliseconds, Wait::Seconds, Wait::Minutes]
                .iter()
                .find(|known| words_of_wait(**known) == wait)
            else {
                breaches.push(format!(
                    "\"{wait}\": a wait of the page that Wait does not have"
                ));
                continue;
            };
            for runner in [Runner::Code, Runner::Script, Runner::Agent] {
                let on_the_page = runs.iter().any(|run| run == words_of_runner(runner));
                if row_wait.may_run(runner) != on_the_page {
                    breaches.push(format!(
                        "a point of {row_wait:?} {} run {runner:?} by Wait::may_run, and the page says {runs:?}",
                        if on_the_page { "may not" } else { "may" }
                    ));
                }
            }
            for run in runs {
                let known = [Runner::Code, Runner::Script, Runner::Agent]
                    .iter()
                    .any(|runner| words_of_runner(*runner) == run);
                if !known {
                    breaches.push(format!(
                        "\"{run}\": a runner of the page that Runner does not have"
                    ));
                }
            }
        }
        for &point in Point::ALL {
            if !seen.contains(words_of(point)) {
                breaches.push(format!(
                    "{point:?}: in Point::ALL and not on the page as \"{}\"",
                    words_of(point)
                ));
            }
        }
        assert!(
            breaches.is_empty(),
            "The points of crates/hive-rules/src/contract/point.rs and the table of docs/concepts/interceptor.md under \"What may stand on a point\" differ. Next: mend Point::wait or Wait::may_run, or the page, so that the two say one thing:\n{breaches:#?}"
        );
    }
}
