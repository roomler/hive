//! The rule list of the daemon: one ordered list, asked at every point.
//!
//! [`Ordered`] is the list of the contract ([`RuleList`]). It holds the rules in the order in
//! which they are asked: the sanitizer's first, then the rules that it is given, in their order, and at the
//! end the one of the sanitizer that asks the person, so that a refusal stands.
//! The daemon gives it the rules built into Hive first and then the rules of the installation's
//! file, in the order of the file (`crates/hive/src/rules/order.rs`), and may end the list with one
//! more of its own ([`Ordered::ending`]). Each rule is checked once,
//! when the list is made ([`crate::points::stands`] and the names), and a list that refuses one
//! rule is no list: the caller keeps the list it had.
//!
//! An answer asks only the rules that stand on the asked point, in their order, through an index
//! made with the list. A rule's verdict is applied by what the harness lets the answer do at the
//! point and the most that the point lets an answer do (`ask.can.and(point.most())`). A verdict
//! that cannot be applied is recorded as `Done::Unable`, and a rule that fails closed then
//! refuses, where the point can refuse. A template is recorded as `Done::Starts` where whoever asks
//! can start a use of it. A refusal or a hold ends the answer. The list reads no clock and catches no
//! panic: who asks it bounds the time and catches the panic ([`asker`]). It runs no template either:
//! whoever holds the state of the run starts the uses.
//!
//! What a point does when the list cannot be asked is made once with the list, as an
//! [`Unreachables`]: for each point, the first rule that fails closed when the node is lost and
//! when the home is lost. The daemon publishes it beside the list (`crates/hive/src/rules/table.rs`)
//! for the shim, which reads it where the daemon does not answer.

pub mod asker;
pub mod defined;
pub mod record;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_core::name::RuleName;

use self::defined::Defined;
use crate::contract::{
    Action, Answer, Answered, Ask, Done, Go, ListError, Matched, Point, Rule, RuleList,
    SanitizerRules, StartsOn, Subject, Unreachable, Verdict,
};

/// Where a rule of the list comes from, as `hive rules` prints it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Origin {
    /// The sanitizer's rules of this build (block B30).
    Sanitizer,
    /// A rule built into Hive.
    BuiltIn,
    /// A rule defined in the installation's file of rules, `rules.toml`.
    File,
}

/// The rule list of the daemon.
pub struct Ordered {
    /// Every rule, in the order in which it is asked.
    rules: Vec<Arc<dyn Rule>>,
    /// Where each rule of `rules` comes from, at the same place.
    from: Vec<Origin>,
    /// For each point, the places in `rules` of the rules that stand on it, in order.
    on: BTreeMap<Point, Vec<usize>>,
    /// What each point does when the list cannot be asked.
    unreachables: Unreachables,
    /// The rules of the file that read what a worker starts on, by their names.
    read_starts_on: BTreeMap<RuleName, Arc<Defined>>,
}

impl Ordered {
    /// The list of the sanitizer's rules, then the rules built into Hive, then the rules of the
    /// file: the list in force. `RuleList::new` is this with every rule given counted as built in.
    pub fn of(
        sanitizer: SanitizerRules,
        built_in: Vec<Arc<dyn Rule>>,
        file: Vec<Arc<dyn Rule>>,
    ) -> Result<Self, ListError> {
        Self::ending(sanitizer, built_in, file, None)
    }

    /// The list of [`Ordered::of`] with one more rule built into Hive, `last`, which is asked where
    /// every other rule let the ask go on.
    pub fn ending(
        sanitizer: SanitizerRules,
        built_in: Vec<Arc<dyn Rule>>,
        file: Vec<Arc<dyn Rule>>,
        last: Option<Arc<dyn Rule>>,
    ) -> Result<Self, ListError> {
        let mut rules = sanitizer.rules().to_vec();
        let mut from = vec![Origin::Sanitizer; rules.len()];
        from.extend(std::iter::repeat_n(Origin::BuiltIn, built_in.len()));
        rules.extend(built_in);
        from.extend(std::iter::repeat_n(Origin::File, file.len()));
        rules.extend(file);
        from.extend(last.iter().map(|_| Origin::BuiltIn));
        rules.extend(last);
        from.extend(sanitizer.last().map(|_| Origin::Sanitizer));
        rules.extend(sanitizer.last().cloned());
        let mut names = BTreeSet::new();
        let mut on: BTreeMap<Point, Vec<usize>> = BTreeMap::new();
        for (at, rule) in rules.iter().enumerate() {
            if !names.insert(rule.name().clone()) {
                return Err(ListError::SameName(rule.name().clone()));
            }
            crate::points::stands(rule.as_ref())?;
            for &point in rule.points() {
                let places = on.entry(point).or_default();
                if places.last() != Some(&at) {
                    places.push(at);
                }
            }
        }
        let unreachables = Unreachables::of(&rules);
        Ok(Self {
            rules,
            from,
            on,
            unreachables,
            read_starts_on: BTreeMap::new(),
        })
    }

    /// This list, of which these rules read what a worker starts on
    /// ([`Defined::reads_starts_on`]).
    #[must_use]
    pub fn reading_starts_on(mut self, rules: impl IntoIterator<Item = Arc<Defined>>) -> Self {
        let named = rules.into_iter().map(|rule| (rule.name().clone(), rule));
        self.read_starts_on.extend(named);
        self
    }

    /// The names of the rules on `point` that read what a worker starts on, in the order in which they
    /// are asked. Whoever makes the ask looks for the model only where there is one, since it may
    /// stand in files, and names these rules where nobody knows it: none of them matched by it, and
    /// nothing else tells.
    pub fn read_starts_on(&self, point: Point) -> impl Iterator<Item = &RuleName> {
        self.reading(point).map(|rule| rule.name())
    }

    /// The names of [`Ordered::read_starts_on`] whose rules can match `ask`: every part of their conditions
    /// but the texts of the input holds for it. A rule for the calls of another tool reads nothing of a
    /// worker, so nobody looks for the model for it, and it is not named where nobody knows the model.
    pub fn read_starts_on_of(&self, ask: &Ask) -> impl Iterator<Item = &RuleName> {
        let rules = self.reading(ask.point);
        let rules = rules.filter(|rule| rule.holds_but_for_the_input(ask));
        rules.map(|rule| rule.name())
    }

    /// Whether [`Ordered::read_starts_on_of`] may name a rule for a call of `tool` in `harness` at `point`:
    /// for whoever reads files ahead, before there is an ask. It never says no where that names one.
    pub fn may_read_starts_on(&self, point: Point, harness: &str, tool: &str) -> bool {
        let mut rules = self.reading(point);
        rules.any(|rule| rule.may_hold_for_a_call(harness, tool))
    }

    /// The rules on `point` that read what a worker starts on, in the order in which they are asked.
    fn reading(&self, point: Point) -> impl Iterator<Item = &Defined> {
        let places = self.on.get(&point).map_or(&[][..], Vec::as_slice);
        let names = places.iter().map(|&at| self.rules[at].name());
        names.filter_map(|name| self.read_starts_on.get(name).map(Arc::as_ref))
    }

    /// Every rule with where it comes from, in the order in which it is asked.
    pub fn rules(&self) -> impl Iterator<Item = (&Arc<dyn Rule>, &Origin)> {
        self.rules.iter().zip(&self.from)
    }

    /// What each point does when the list cannot be asked.
    pub fn unreachables(&self) -> &Unreachables {
        &self.unreachables
    }

    /// The first rule beside the sanitizer's that makes `point` fail closed when the node is lost.
    ///
    /// The sanitizer's close the point of a call in a session that Hive launched, whose hooks are
    /// commands of its own. In any other session no rule refuses a call, so whether the hooks of its
    /// profile could be closed says nothing about them.
    pub fn closed_beside_the_sanitizer(&self, point: Point) -> Option<&RuleName> {
        self.rules()
            .filter(|(rule, from)| {
                **from != Origin::Sanitizer
                    && rule.unreachable() == Unreachable::Closed
                    && rule.points().contains(&point)
            })
            .map(|(rule, _)| rule.name())
            .next()
    }

    /// The rule of the sanitizer that searches what passes at `point` and does not close it, if any: a prompt or
    /// a result. Where the list gives no answer in time, nobody knows what stands in it.
    pub fn searched_at(&self, point: Point) -> Option<&RuleName> {
        self.rules()
            .filter(|(rule, from)| {
                **from == Origin::Sanitizer
                    && rule.unreachable() == Unreachable::Open
                    && rule.points().contains(&point)
            })
            .map(|(rule, _)| rule.name())
            .next()
    }

    /// The answer to `ask`, as [`RuleList::answer`] gives it, which tells `asks` the name of each
    /// rule before it asks it.
    pub fn answer_telling(&self, ask: &Ask, mut asks: impl FnMut(&RuleName)) -> Answer {
        let mut ask = Cow::Borrowed(ask);
        let mut answer = Answer::go_on();
        let point = ask.point;
        let places = self.on.get(&point).map_or(&[][..], Vec::as_slice);
        for &at in places {
            let rule = &self.rules[at];
            asks(rule.name());
            let Some(verdict) = rule.evaluate(&ask) else {
                continue;
            };
            let (done, end) = match apply(rule.as_ref(), &verdict, &mut ask, &mut answer) {
                Ok(applied) => applied,
                Err(()) => {
                    let closed = rule.unreachable() == Unreachable::Closed
                        && ask.can.and(point.most()).refuse;
                    let end = closed.then(|| Go::closed(rule.name().clone()));
                    (Done::Unable, end)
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
}

impl RuleList for Ordered {
    fn new(sanitizer: SanitizerRules, rules: Vec<Arc<dyn Rule>>) -> Result<Self, ListError> {
        Self::of(sanitizer, rules, Vec::new())
    }

    fn answer(&self, ask: &Ask) -> Answer {
        self.answer_telling(ask, |_| {})
    }

    fn unreachable(&self, point: Point, lost: Answered) -> Unreachable {
        if self.unreachables.closed_by(point, lost).is_some() {
            Unreachable::Closed
        } else {
            Unreachable::Open
        }
    }
}

/// `ask` about another `subject`. The one that it is about now can be a result of many megabytes, so it is not copied
/// with the rest.
fn of_another(ask: &Ask, subject: Subject, starts_on: Option<StartsOn>) -> Ask {
    Ask {
        point: ask.point,
        through: ask.through,
        at: ask.at,
        node: ask.node,
        harness: ask.harness.clone(),
        run: ask.run,
        agent: ask.agent,
        session: ask.session,
        turn: ask.turn,
        subject,
        can: ask.can,
        starts_on,
    }
}

/// Applies a verdict: `Ok` with what became of it and the end of the answer where it ends it, and
/// `Err` where the point, whoever asks or the rule cannot take it.
fn apply(
    rule: &dyn Rule,
    verdict: &Verdict,
    ask: &mut Cow<'_, Ask>,
    answer: &mut Answer,
) -> Result<(Done, Option<Go>), ()> {
    if rule.reports_only() && *verdict != Verdict::Act(Action::Allow) {
        return Err(());
    }
    let can = ask.can.and(ask.point.most());
    let action = match verdict {
        Verdict::Act(action) => action,
        Verdict::Run { .. } if can.start => {
            let or = rule.unreachable();
            return Ok((Done::Starts { or }, None));
        }
        Verdict::Run { .. } => return Err(()),
    };
    let by = rule.name().clone();
    let end = match action {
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
            let starts_on = rule.starts_on(ask);
            let subject = ask.subject.rewritten(with).ok_or(())?;
            let starts_on = starts_on.or_else(|| ask.starts_on.clone());
            *ask = Cow::Owned(of_another(ask, subject, starts_on));
            answer.rewritten = Some(with.clone());
            Ok(None)
        }
        Action::AddContext { text } if can.add_context => {
            answer.context.push(text.clone());
            Ok(None)
        }
        _ => Err(()),
    };
    end.map(|end| (Done::Applied, end))
}

/// What each point does when the list cannot be asked: for each point, the first rule on it that
/// fails closed, when the node is lost and when the home is lost. A point with none fails open.
///
/// When the node is lost, every rule on the point is lost with it. When only the home is lost,
/// the rules answered on the node are still asked, and only those answered at the home count.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Unreachables {
    /// For each point that fails closed when the node is lost, the first rule that makes it.
    pub node: BTreeMap<Point, RuleName>,
    /// For each point that fails closed when the home is lost, the first rule that makes it.
    pub home: BTreeMap<Point, RuleName>,
}

impl Unreachables {
    /// The table of a list's rules, in their order.
    pub fn of(rules: &[Arc<dyn Rule>]) -> Self {
        let mut table = Self::default();
        for rule in rules {
            if rule.unreachable() != Unreachable::Closed {
                continue;
            }
            for &point in rule.points() {
                table
                    .node
                    .entry(point)
                    .or_insert_with(|| rule.name().clone());
                if rule.answered() == Answered::Home {
                    table
                        .home
                        .entry(point)
                        .or_insert_with(|| rule.name().clone());
                }
            }
        }
        table
    }

    /// The rule that makes the point fail closed where `lost` cannot be reached, if any.
    pub fn closed_by(&self, point: Point, lost: Answered) -> Option<&RuleName> {
        match lost {
            Answered::Node => self.node.get(&point),
            Answered::Home => self.home.get(&point),
        }
    }

    /// The answer at a point where the list could not be asked: a refusal by the first rule that
    /// fails closed, where the point can refuse, and otherwise the answer that goes on. Its
    /// reason says that the rule could not be asked.
    pub fn answer(&self, point: Point, lost: Answered, can_refuse: bool) -> Answer {
        match self.closed_by(point, lost) {
            Some(rule) if can_refuse => Answer {
                go: Go::Refused {
                    by: rule.clone(),
                    reason: unreached_reason(rule),
                },
                ..Answer::go_on()
            },
            _ => Answer::go_on(),
        }
    }
}

/// The reason of a refusal by a rule that fails closed and could not be asked.
pub fn unreached_reason(rule: &RuleName) -> String {
    format!(
        "Hive could not ask the rule {rule} in time, and it fails closed, so what passes is refused"
    )
}

#[cfg(test)]
mod tests;
