//! The one ordered list of rules, its answer, and the record of each rule that matched.

use core::fmt;
use std::sync::Arc;

use hive_core::name::RuleName;
use hive_core::needs::NeedsYouKind;
use serde_json::value::RawValue;

use super::ask::Ask;
use super::point::{Point, Runner};
use super::rule::{Answered, Rule, Unreachable, Verdict};
use crate::sanitizer::rules::{Guards, last, rules};

/// The sanitizer's rules, in their order: the rules that a list asks before every other rule, so
/// that what a later rule reads, records or sends on has already been checked, and one that it asks
/// after every other ([`SanitizerRules::last`]), so that its question stands in the way of no refusal.
///
/// Only this crate makes the value, where the sanitizer's rules live (`src/sanitizer/`, block
/// B30). Outside it there are two ways to a value: [`SanitizerRules::asking`], which holds the rules
/// and is given what they ask, and [`SanitizerRules::of_this_build`], which holds none. The suite of the
/// feature `suite` makes its own from its toy rules, and a release cannot turn that feature on. So no
/// rule of another crate is asked before the sanitizer's rules or as one of them, whatever it wraps: a
/// rule is the sanitizer's by its place in this value and by nothing that it says of itself.
///
/// The value refuses a rule that is answered at the home ([`ListError::SanitizerAtHome`]) as it is
/// made: the sanitizer's matching stays on the node, where the values are ([`Answered::Node`]).
///
/// A list in another crate reads the rules of the value to ask them ([`SanitizerRules::rules`] and
/// [`SanitizerRules::last`]),
/// and makes no value from rules of its own. This makes a list:
///
/// ```
/// use std::sync::Arc;
///
/// use hive_rules::contract::{ListError, Rule, RuleList, SanitizerRules};
///
/// fn mine_first<L: RuleList>(mine: Vec<Arc<dyn Rule>>, others: Vec<Arc<dyn Rule>>) -> Result<L, ListError> {
///     let sanitizer = SanitizerRules::of_this_build();
///     L::new(sanitizer, others)
/// }
/// ```
///
/// and the same with rules of its own in place of the sanitizer's does not compile (E0451, a
/// private field):
///
/// ```compile_fail
/// use std::sync::Arc;
///
/// use hive_rules::contract::{ListError, Rule, RuleList, SanitizerRules};
///
/// fn mine_first<L: RuleList>(mine: Vec<Arc<dyn Rule>>, others: Vec<Arc<dyn Rule>>) -> Result<L, ListError> {
///     let sanitizer = SanitizerRules { rules: mine, last: None };
///     L::new(sanitizer, others)
/// }
/// ```
#[derive(Clone)]
pub struct SanitizerRules {
    rules: Vec<Arc<dyn Rule>>,
    last: Option<Arc<dyn Rule>>,
}

impl SanitizerRules {
    /// The value of a program that has no home to ask, as one that only reads a file of rules: it holds
    /// no rule, since none of them could look for a value.
    pub fn of_this_build() -> Self {
        Self {
            rules: Vec::new(),
            last: None,
        }
    }

    /// The sanitizer's rules, which ask `guards` for the values and the patterns that they look for and
    /// for the files and the commands that no call may read or run.
    pub fn asking(guards: &Arc<dyn Guards>) -> Self {
        Self::new(rules(guards))
            .and_then(|sanitizer| sanitizer.ending(last(guards)))
            .unwrap_or_else(|error| unreachable!("each is answered on the node: {error:?}"))
    }

    /// The value of these rules of the sanitizer, in this order, or the error of the first that
    /// is answered at the home. It is for the sanitizer's rules of this crate and for the toy rules
    /// of the suite, and for no other crate.
    pub(crate) fn new(mine: Vec<Arc<dyn Rule>>) -> Result<Self, ListError> {
        if let Some(home) = mine.iter().find(|rule| rule.answered() == Answered::Home) {
            return Err(ListError::SanitizerAtHome(home.name().clone()));
        }
        // The line that the doc of SanitizerRules shows refused outside this crate: keep the two
        // alike.
        let sanitizer = SanitizerRules {
            rules: mine,
            last: None,
        };
        Ok(sanitizer)
    }

    /// The same value with `last` as the rule that a list asks after every other, or the error where that one is
    /// answered at the home. It is for whom [`SanitizerRules::new`] is.
    pub(crate) fn ending(mut self, last: Arc<dyn Rule>) -> Result<Self, ListError> {
        if last.answered() == Answered::Home {
            return Err(ListError::SanitizerAtHome(last.name().clone()));
        }
        self.last = Some(last);
        Ok(self)
    }

    /// The rules that a list asks before every other, in their order.
    pub fn rules(&self) -> &[Arc<dyn Rule>] {
        &self.rules
    }

    /// The rule that a list asks after every other, where there is one. It asks the person about what the
    /// others let go.
    pub fn last(&self) -> Option<&Arc<dyn Rule>> {
        self.last.as_ref()
    }
}

impl fmt::Debug for SanitizerRules {
    /// The names of the rules, in their order.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.rules.iter().chain(&self.last).map(|rule| rule.name()))
            .finish()
    }
}

/// The one ordered list of rules that every hook handler and the tool gateway ask.
///
/// A list is made from the sanitizer's rules and the other rules ([`RuleList::new`]), and refuses
/// a list that breaks a rule of lists ([`ListError`]). Its order is the sanitizer's rules first, in
/// their order, then the others in the order given, and at the end the last rule of the sanitizer,
/// where it has one ([`SanitizerRules::last`]).
///
/// To answer, it asks each rule that stands on the asked point, in its order, and no other rule.
/// Each rule is given the ask as the rewrites before it left it. What the point can take is what
/// the ask says the harness lets the answer do ([`super::Ask::can`]) and the most that the point
/// lets an answer do ([`Point::most`]), both ([`super::Can::and`]): so no rewrite is applied at
/// the point of a permission, whatever the ask says. Of what a rule asks for:
///
/// - [`Allow`](super::Action::Allow) is applied, and the next rule is asked: it says that this rule
///   has no objection, and it grants nothing, so an answer with it is the answer without it but
///   for the record of what matched;
/// - [`Deny`](super::Action::Deny) refuses where the point can refuse, and
///   [`Hold`](super::Action::Hold) and [`Raise`](super::Action::Raise) hold where it can hold.
///   The first refusal, hold or raise ends the answer: no rule after it is asked;
/// - [`Rewrite`](super::Action::Rewrite) replaces what passes ([`super::Subject::rewritten`])
///   where the point can rewrite and the subject has a part to rewrite. Every later rule sees what
///   it was rewritten to, and the answer holds the last rewrite. With it every later rule sees what a
///   worker starts on by then ([`super::Ask::starts_on`]): what the rule says of it after its rewrite
///   ([`Rule::starts_on`]), or what the ask said before where the rule says nothing;
/// - [`AddContext`](super::Action::AddContext) adds its text where the point can add context, in
///   the order asked;
/// - a template ([`Verdict::Run`]) is recorded as [`Done::Starts`] where the point waits for minutes
///   and whoever asks can start a use ([`super::Can::start`]), and the next rule is asked. The list
///   runs nothing itself;
/// - what the point cannot take ([`super::Can`]), a template that nobody can start there, a verdict
///   that the list does not know, and every verdict but `Allow` of a rule that only reports, is
///   recorded as [`Done::Unable`], and the rule's [`Unreachable`] decides in its place: closed
///   refuses where the point can refuse, with [`Go::closed`], which ends the answer, and lets it
///   pass otherwise; open lets it pass.
///
/// Whoever asked starts the uses that the answer names once the answer is whole, in the order of the
/// rules and one after the other: the next begins once the one before has ended and let what passes go
/// on. After one that refuses none begins, and after one that holds the later ones wait with it.
///
/// Where the answer refuses what passes, none starts, also none of a rule that was asked before the one
/// that refused. Where it holds, every use that it names waits with the hold and starts once that is
/// released, before anything goes on. One that cannot begin then does what its `or` says
/// ([`Done::Starts`]). So who releases the hold of one rule never releases what another rule asked for.
///
/// No rule is asked again after a use. What a use rewrote or added is for what goes on, and the rules
/// after it saw what the rewrites of rules had left.
///
/// So an answer never holds more than its point can take. The rewrites and the context made
/// before the end stay in an answer that refuses or holds: a hold that is released later lets go
/// on what a rewrite of the sanitizer left, never what came in.
///
/// Every rule that matched is recorded by its name, in the order asked, with what it asked for
/// and what became of it. A rule that did not match is not recorded. The answer depends only on
/// the ask and the list, so one ask gives one answer.
///
/// A rule's code returns, and soon ([`Rule`]). The list neither catches a panic nor bounds a rule,
/// since it reads no clock: a rule that panics leaves [`RuleList::answer`] with no answer, and the
/// panic goes on to whoever asked. Whoever asks the list catches a panic and bounds the time of an
/// ask, and treats an ask whose answer did not come as one whose daemon cannot be reached
/// ([`RuleList::unreachable`]), for the whole ask and not for the one rule. No answer is made up in
/// place of a rule that did not return, since a made-up answer would let pass what a rule that
/// fails closed refuses.
pub trait RuleList: Send + Sync + Sized {
    /// The list of the sanitizer's rules and of the other rules, or the rule of lists that they
    /// break. It asks the rules of `sanitizer` first, in their order, then `rules` in the order
    /// given, and the last one of `sanitizer` after all of them, and it holds every rule of lists over
    /// all: no two of them share a name. A rule among `rules` is never the sanitizer's, whatever it wraps.
    fn new(sanitizer: SanitizerRules, rules: Vec<Arc<dyn Rule>>) -> Result<Self, ListError>;

    /// The answer to an ask.
    fn answer(&self, ask: &Ask) -> Answer;

    /// What a hook does at a point when a place that answers rules cannot be reached: closed where
    /// any rule that stands on the point, fails closed, and cannot be asked fails closed, and open
    /// otherwise.
    ///
    /// `lost` is the place that cannot be reached, named as [`Answered`] names where a rule is
    /// answered:
    ///
    /// - [`Answered::Home`]: the home daemon. The rules answered at the home cannot be asked, and
    ///   those of them that fail closed count. The rules answered on the node are asked there.
    /// - [`Answered::Node`]: the node agent that the hook asks, which in phase 1 is the one daemon.
    ///   No rule can be asked, since every ask passes the node agent, and every rule on the point
    ///   that fails closed counts, the sanitizer's among them.
    ///
    /// So a point that fails closed with the home lost fails closed with the node agent lost.
    fn unreachable(&self, point: Point, lost: Answered) -> Unreachable;
}

/// The answer to an ask: what the hook gives back, and the record of each rule that matched.
///
/// Two answers are equal where their texts are equal byte for byte.
#[derive(Clone, Debug)]
pub struct Answer {
    /// Whether what passed goes on.
    pub go: Go,
    /// What it was rewritten to, where a rule rewrote it: the last rewrite.
    pub rewritten: Option<Box<RawValue>>,
    /// The context added, in order.
    pub context: Vec<String>,
    /// Every rule that matched, in the order asked.
    pub matched: Vec<Matched>,
}

impl Answer {
    /// The answer where no rule matched: it goes on, unchanged.
    pub fn go_on() -> Self {
        Self {
            go: Go::On,
            rewritten: None,
            context: Vec::new(),
            matched: Vec::new(),
        }
    }
}

impl PartialEq for Answer {
    fn eq(&self, other: &Self) -> bool {
        self.go == other.go
            && self.rewritten.as_deref().map(RawValue::get)
                == other.rewritten.as_deref().map(RawValue::get)
            && self.context == other.context
            && self.matched == other.matched
    }
}

impl Eq for Answer {}

/// Whether what passed goes on.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Go {
    /// It goes on: no rule refused it or held it.
    ///
    /// It grants nothing. At [`Point::PermissionRequested`] it says that the list did not decide,
    /// and the harness asks as it would without Hive: the rule list never grants a permission. A
    /// rule's [`Allow`](super::Action::Allow) says that this rule has no objection, and the next
    /// rule is asked. A yes comes as the answer to the needs-you item that a rule raised
    /// ([`Go::Held`] with its item), given by the person or by a standing rule
    /// (`docs/concepts/needs-you.md`, the path of an item), and goes back through the adapter's
    /// command that answers a permission. A refusal of the list ([`Go::Refused`]) is a no.
    On,
    /// It is refused.
    Refused {
        /// The rule that refused it.
        by: RuleName,
        /// Its reason.
        reason: String,
    },
    /// It is held until an answer comes.
    Held {
        /// The rule that held it.
        by: RuleName,
        /// Its reason.
        reason: String,
        /// The needs-you item it waits for, where the rule raised one.
        item: Option<NeedsYouKind>,
    },
}

impl Go {
    /// The refusal of a rule that fails closed where it could not be applied
    /// ([`Done::Unable`]): its reason is the same in every list, so that one ask gives one answer
    /// whichever list gave it. Whoever starts the uses gives it too, for a closed rule of which no use
    /// could begin ([`Done::Starts`]).
    pub fn closed(by: RuleName) -> Self {
        let reason = format!(
            "the rule {by} asked for what could not be done here, and it fails closed, so what passes is refused"
        );
        Self::Refused { by, reason }
    }
}

/// The record of one rule that matched.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Matched {
    /// The rule.
    pub rule: RuleName,
    /// What it asked for.
    pub verdict: Verdict,
    /// What became of it.
    pub done: Done,
}

/// What became of what a rule asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Done {
    /// It was applied.
    Applied,
    /// It could not be applied, so the rule's behaviour when unreachable applied: the point
    /// cannot take it, it is a template that nobody can start there, or the rule only reports.
    Unable,
    /// It is a template, and whoever asked starts a use of it: where the answer goes on, and where it
    /// holds once the hold is released. Where the answer refuses, none starts ([`RuleList`]).
    Starts {
        /// What applies where no use could begin: the behaviour of the rule when unreachable. It
        /// stands here since only the start of the use shows whether one can begin.
        or: Unreachable,
    },
}

/// A rule of lists that a list's rules break.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum ListError {
    /// Two rules have one name.
    SameName(RuleName),
    /// A rule stands on a point that may not run what it runs.
    MayNotRun {
        /// The rule.
        rule: RuleName,
        /// The point.
        point: Point,
        /// What it runs.
        runs: Runner,
    },
    /// A rule that only reports fails closed.
    ReportsClosed(RuleName),
    /// A rule stands on no point.
    NoPoint(RuleName),
    /// A rule of the sanitizer is answered at the home. Its matching stays on the node, where the
    /// values are ([`super::Answered::Node`]). The value of the sanitizer's rules refuses it as it
    /// is made ([`SanitizerRules`]), so no list is given one.
    SanitizerAtHome(RuleName),
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SameName(rule) => write!(f, "two rules are named {rule}"),
            Self::MayNotRun { rule, point, runs } => {
                write!(
                    f,
                    "the rule {rule} runs {runs:?}, which {point:?} may not run"
                )
            }
            Self::ReportsClosed(rule) => {
                write!(
                    f,
                    "the rule {rule} only reports, and a rule that only reports fails open"
                )
            }
            Self::NoPoint(rule) => write!(f, "the rule {rule} stands on no point"),
            Self::SanitizerAtHome(rule) => write!(
                f,
                "the rule {rule} is the sanitizer's and is answered at the home, and the sanitizer's rules are answered on the node, where the values are"
            ),
        }
    }
}

impl std::error::Error for ListError {}
