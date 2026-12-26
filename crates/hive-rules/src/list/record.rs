//! What an answer gives the record: one decision for each rule that matched, and one for a rule
//! that failed closed where the list could not be asked.
//!
//! The daemon writes each decision as an event of the kind `rule.decided` (a contract change of
//! block B03, which this block asks for), in the batch of the hook that asked, so that a decision
//! and what it decided about are kept together or not at all. The event names the rule, the
//! point, the call by the harness's id and the tool where the point is about one, what the rule
//! asked for, what was done of it, and how long the whole ask took by the clock of whoever asked.
//! It holds no reason and no text of what passed: a reason can quote what it refused.

use hive_core::handle::SecretRef;
use hive_core::name::RuleName;

use crate::contract::{Action, Answer, Done, Go, Point, Verdict};

/// What a rule asked for, without its text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Asked {
    /// To let it pass.
    Allow,
    /// To refuse it.
    Deny,
    /// To hold it.
    Hold,
    /// To rewrite it.
    Rewrite,
    /// To raise a needs-you item.
    Raise,
    /// To add context.
    AddContext,
    /// To run a template.
    Template,
}

/// What was done of what a rule asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Outcome {
    /// It was applied: the answer holds it, or the use of the template that it asked for began.
    Applied,
    /// The point, whoever asked or the rule's own kind could not take it, or no use of the template
    /// that it asked for began.
    Unable,
    /// The list could not be asked, and the rule failed closed.
    Unreached,
}

/// One decision for the record.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decision {
    /// The rule.
    pub rule: RuleName,
    /// The point.
    pub point: Point,
    /// What it asked for.
    pub asked: Asked,
    /// What was done of it.
    pub outcome: Outcome,
    /// The secrets that a rule of the sanitizer found and acted on, by their handles and patterns. Whoever
    /// asked the list writes them in, since an answer names a rule and no secret.
    pub found: Vec<SecretRef>,
}

/// What a verdict asked for.
pub fn asked(verdict: &Verdict) -> Asked {
    match verdict {
        Verdict::Act(Action::Allow) => Asked::Allow,
        Verdict::Act(Action::Deny { .. }) => Asked::Deny,
        Verdict::Act(Action::Hold { .. }) => Asked::Hold,
        Verdict::Act(Action::Rewrite { .. }) => Asked::Rewrite,
        Verdict::Act(Action::Raise { .. }) => Asked::Raise,
        Verdict::Act(Action::AddContext { .. }) => Asked::AddContext,
        Verdict::Run { .. } => Asked::Template,
    }
}

/// The decisions of an answer at a point, one for each rule that matched, in order.
///
/// A template that whoever asked starts ([`Done::Starts`]) is applied where the answer goes on.
/// Where a rule refused what passes no use starts, so it is unable there. Where one held it, no use has
/// begun yet, so it is unable until the hold is released and its use begins. Whoever starts the uses
/// keeps the decisions once it knows which of them began. It makes the outcome of each that did not
/// begin [`Outcome::Unable`], and of each that began after a hold [`Outcome::Applied`].
pub fn decisions(point: Point, answer: &Answer) -> Vec<Decision> {
    answer
        .matched
        .iter()
        .map(|matched| Decision {
            rule: matched.rule.clone(),
            point,
            asked: asked(&matched.verdict),
            outcome: match matched.done {
                Done::Applied => Outcome::Applied,
                Done::Starts { .. } if answer.go == Go::On => Outcome::Applied,
                Done::Starts { .. } | Done::Unable => Outcome::Unable,
            },
            found: Vec::new(),
        })
        .collect()
}

/// The decision of a rule that failed closed where the list could not be asked.
pub fn unreached(point: Point, rule: RuleName) -> Decision {
    Decision {
        rule,
        point,
        asked: Asked::Deny,
        outcome: Outcome::Unreached,
        found: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::contract::RuleList;
    use crate::list::tests::{ask, list_of, rules};

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn every_rule_that_matched_gives_one_decision_in_order(rules in rules(), ask in ask()) {
            let list = list_of(&rules);
            let answer = list.answer(&ask);
            let decisions = decisions(ask.point, &answer);
            prop_assert_eq!(decisions.len(), answer.matched.len());
            let order: Vec<&RuleName> = list.rules().map(|(rule, _)| rule.name()).collect();
            let mut last = None;
            for (decision, matched) in decisions.iter().zip(&answer.matched) {
                prop_assert_eq!(&decision.rule, &matched.rule);
                prop_assert_eq!(decision.point, ask.point);
                let asked_for = match &matched.verdict {
                    Verdict::Act(Action::Allow) => Asked::Allow,
                    Verdict::Act(Action::Deny { .. }) => Asked::Deny,
                    Verdict::Act(Action::Hold { .. }) => Asked::Hold,
                    Verdict::Act(Action::Rewrite { .. }) => Asked::Rewrite,
                    Verdict::Act(Action::Raise { .. }) => Asked::Raise,
                    Verdict::Act(Action::AddContext { .. }) => Asked::AddContext,
                    Verdict::Run { .. } => Asked::Template,
                };
                prop_assert_eq!(decision.asked, asked_for);
                let outcome = match matched.done {
                    Done::Applied => Outcome::Applied,
                    Done::Starts { .. } if answer.go == Go::On => Outcome::Applied,
                    Done::Starts { .. } | Done::Unable => Outcome::Unable,
                };
                prop_assert_eq!(decision.outcome, outcome);
                let at = order.iter().position(|name| **name == decision.rule);
                prop_assert!(at.is_some(), "a decision names a rule of the list");
                prop_assert!(last < at, "the decisions follow the order of the list");
                last = at;
            }
        }
    }

    #[test]
    fn a_rule_that_failed_closed_unreached_is_one_refusal_unreached() {
        let rule: RuleName = "closes".parse().unwrap_or_else(|error| panic!("{error:?}"));
        assert_eq!(
            unreached(Point::ToolAboutToRun, rule.clone()),
            Decision {
                rule,
                point: Point::ToolAboutToRun,
                asked: Asked::Deny,
                outcome: Outcome::Unreached,
                found: Vec::new(),
            }
        );
    }
}
