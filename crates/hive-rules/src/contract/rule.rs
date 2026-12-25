//! What a rule states, and what it asks for.

use hive_core::name::{RuleName, TemplateName};
use hive_core::needs::NeedsYouKind;
use hive_core::time::Duration;
use serde_json::value::RawValue;

use super::ask::{Ask, StartsOn};
use super::point::{Point, Runner};

/// One rule of the list. It states its points, its condition and its action (in
/// [`Rule::evaluate`]), what it runs, and what happens when it cannot be asked.
///
/// A rule is a function of what is asked. It reads the ask and what it was built with, and
/// nothing else: no clock, since the ask carries the time, and no file, store or network. A rule
/// that needs what the daemon knows, such as a cache clock, a limit or a budget, is built by the
/// daemon with a handle on the projection it reads, so what is asked stays its one argument. So
/// one ask asked twice of one rule, with what it reads unchanged, gives one verdict.
///
/// A rule's code returns, and soon: it does not panic, and it takes no longer than a point of
/// milliseconds can wait. The list neither catches a panic nor bounds a rule, because it reads no
/// clock ([`super::RuleList`]), so a rule that breaks this leaves the whole ask unanswered.
///
/// A rule is named, and its name, never its place in the list, is what an answer records and what
/// a placement that a rule caused names.
///
/// A rule says nothing of being the sanitizer's. Only its place says so: a rule of the sanitizer
/// comes to a list in the value of the sanitizer's rules, which only this crate makes
/// ([`super::SanitizerRules`]), and every other rule comes after them, whatever it wraps.
pub trait Rule: Send + Sync {
    /// Its name, unique in the list.
    fn name(&self) -> &RuleName;

    /// The points it stands on, at least one. It is asked at these and at no other.
    fn points(&self) -> &[Point];

    /// What its action runs. It must be one that each of its points may run
    /// ([`super::Wait::may_run`]).
    fn runs(&self) -> Runner;

    /// Whether it only reports. A rule that only reports fails open, and a hook may send it
    /// without waiting for its answer, so no verdict of it but [`Action::Allow`] changes an
    /// answer.
    fn reports_only(&self) -> bool;

    /// What happens at its points when it cannot be asked, because the place that answers it or
    /// the node agent that every ask passes cannot be reached ([`super::RuleList::unreachable`]),
    /// in place of what it asked for where its point cannot take that, and where the use of the
    /// template that it asked for could not begin ([`Unreachable`]).
    fn unreachable(&self) -> Unreachable;

    /// Where it is answered: on the node, with what that machine knows, or at the home. The
    /// sanitizer's rules are answered on the node, where the values are.
    fn answered(&self) -> Answered;

    /// Its condition and its action: `None` where it does not match the ask, and otherwise what it
    /// asks for. It reads nothing but the ask and what it was built with.
    fn evaluate(&self, ask: &Ask) -> Option<Verdict>;

    /// What a worker starts on once this rule's rewrite of the call that spawns it was applied
    /// ([`Action::Rewrite`]), where the rule was given `ask`. `None` says that the rewrite changed
    /// nothing of it, which is the default.
    ///
    /// A rule whose rewrite changes the model of a worker has to say it here, since a later rule
    /// cannot always read it from the call: a rewrite that takes the model out of the call leaves it
    /// to the definition of the worker's type. The list gives every later rule the ask with it
    /// ([`Ask::starts_on`]).
    fn starts_on(&self, ask: &Ask) -> Option<StartsOn> {
        let _ = ask;
        None
    }
}

/// What a rule asks for when it matches.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Verdict {
    /// An action, decided by the rule's code.
    Act(Action),
    /// Run a template, whose result is the action. The list runs nothing itself: where whoever asks
    /// can start a use, the answer says that one starts ([`Done::Starts`](super::Done::Starts)), and
    /// elsewhere the rule's [`Unreachable`] applies.
    ///
    /// A use that began and failed, also one that this limit ended, does what its template says for
    /// that point (`on_fail`), and not what the rule says in [`Unreachable`]. One that its budget ended
    /// failed as well.
    ///
    /// A use that was stopped before it answered, as by a daemon that stops, by the person or by the end
    /// of its run, did not fail, and neither of the two applies. It lets nothing pass by itself: what
    /// waits stays where it is, and is asked again or ends with the run.
    Run {
        /// The template.
        template: TemplateName,
        /// Its time limit.
        limit: Duration,
    },
}

/// An action of a rule.
///
/// Two actions are equal where their texts are equal byte for byte.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Action {
    /// Let it pass: this rule has no objection, and the next rule is asked. It grants nothing, so
    /// at the point of a permission it is no yes ([`Point::PermissionRequested`]).
    Allow,
    /// Refuse it, with a reason the agent or the coordinator can read. It ends the answer.
    Deny {
        /// The reason.
        reason: String,
    },
    /// Hold it until an answer comes, with a reason the person is shown. It ends the answer.
    Hold {
        /// The reason.
        reason: String,
    },
    /// Rewrite it, where the harness lets a hook rewrite: the new input, spawn or result, in the
    /// harness's own form. Every later rule sees what it was rewritten to.
    Rewrite {
        /// What it becomes.
        with: Box<RawValue>,
    },
    /// Raise a needs-you item, and hold what passes until the item is answered. It ends the
    /// answer, and the point has to be able to hold.
    Raise {
        /// The item's kind.
        item: NeedsYouKind,
        /// The reason the person is shown.
        reason: String,
    },
    /// Let it pass, with context added for the agent.
    AddContext {
        /// The context.
        text: String,
    },
}

impl PartialEq for Action {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Allow, Self::Allow) => true,
            (Self::Deny { reason }, Self::Deny { reason: other })
            | (Self::Hold { reason }, Self::Hold { reason: other }) => reason == other,
            (Self::Rewrite { with }, Self::Rewrite { with: other }) => with.get() == other.get(),
            (
                Self::Raise { item, reason },
                Self::Raise {
                    item: other_item,
                    reason: other_reason,
                },
            ) => item == other_item && reason == other_reason,
            (Self::AddContext { text }, Self::AddContext { text: other }) => text == other,
            _ => false,
        }
    }
}

impl Eq for Action {}

/// What happens at a point when a rule on it cannot be asked, or when what it asked for could not
/// begin.
///
/// For a rule that asks for a template it applies where no use of the template began: the list or
/// the place that answers the rule is not reached, the point or whoever asks cannot take what the
/// rule asked for, or the template of the name does not load, does not fit the point or waits for
/// the yes of the person. Once a use began, what its template says decides ([`Verdict::Run`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Unreachable {
    /// Work goes on, and what the rule would have seen is recovered later.
    Open,
    /// What passes is refused.
    Closed,
}

/// Where a rule is answered, and so which place's loss leaves it unasked
/// ([`super::RuleList::unreachable`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Answered {
    /// On the node, by its node agent, with what that machine knows. Every ask of a hook passes
    /// the node agent, so where it is lost no rule can be asked.
    Node,
    /// At the home daemon. Where it is lost, the rules answered on the node are still asked.
    Home,
}
