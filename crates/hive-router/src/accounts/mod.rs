//! The person's order of accounts (`docs/concepts/account.md`, The order): on which account a new
//! session starts ([`choose`]), and when an agent that runs leaves its account ([`moving`]).
//!
//! Hive chooses among the profiles that the person signed in, and does nothing else with a login.
//! Nothing here reads one, a file or a clock: the time is an argument, and what is known of each
//! account is handed in ([`Order`]).
//!
//! # Headroom
//!
//! An account has headroom where each of its windows is used less than `new_sessions_until`, or less
//! than `rotate_at` where that is the lesser: on a fuller account a session would have to leave at
//! once. An account that is not below that share is used up. A window whose reset has come counts as
//! fresh, with nothing used. An account of which no window is known has headroom: an API account has
//! none, and a subscription that nobody has read yet has not shown that it is used up. The budget of
//! an account is no part of this ([`crate::budget`]).
//!
//! # Between subscriptions
//!
//! One step is not taken silently: from a subscription that is used up to another one of the same
//! provider. A step to an account leaves each subscription that is used up and that it passes by:
//! those before it in the person's order, that the project may use and that have a profile where the
//! work runs, and for an agent that moves the one that it runs on. An account that the person skips
//! by hand is still left where it is used up.
//!
//! Under `ask` such a step is taken only where the person has agreed to it for each account that it
//! leaves: an answer to continue holds for exactly the two accounts that its question named, until
//! the window resets. The first account that nobody has agreed to leave is the one asked about. The
//! caller raises the [`Question`] where [`Choice::Ask`] and [`Moving::Ask`] say `raise`, and hands it
//! back in [`Order::asked`] from then on, with its answer once there is one. No two questions about
//! one step are open at once. The answer to wait holds every step that leaves the account, whoever
//! takes it and wherever it leads.
//!
//! No work goes to an API account in silence while a question about an account that the step leaves is
//! open, or after the answer to wait: that would be paying where the person was asked, or said to
//! wait. That answer holds a step to a subscription of another provider as well, which an open question
//! does not. An item that nobody answered before it expired ([`Answer::Expired`]) holds back that one
//! thing, the work that would be paid for, until the person answers a later question or the window resets.
//! It is no answer to wait: work that needs no word goes on, also to an account behind the API account,
//! and a step that needs one is asked about anew. A return to an account that has reset is not held where the
//! step leaves none.
//!
//! While a question is open a new session still starts on the first subscription of the order to
//! which no such step leads, or only ones that were agreed to. After the answer to wait it starts
//! only on an account that has room: one that is used up and still below `rotate_at`, before the
//! account that the step would lead to. With none it waits.
//!
//! This is a pure core of the nightly mutation lane (B23).

use hive_core::account::{Account, AccountKind, LimitReading, LimitWindow, Share};
use hive_core::id::AccountId;
use hive_core::placement::AccountSource;
use hive_core::time::Timestamp;
use hive_registry::kinds::accounts::{BetweenSubscriptions, Strategy, Using, WhenAllUsed};

mod asking;
mod states;
mod uses;

pub use asking::{Item, asked, resets};
pub use states::states;
pub use uses::{Use, uses};

/// What a choice of an account is made from.
#[derive(Clone, Copy)]
pub struct Order<'a> {
    /// The person's rules for using their accounts.
    pub using: &'a Using,
    /// The accounts, in the person's order.
    pub accounts: &'a [Candidate<'a>],
    /// Whether the project of the work may use an account ([`crate::enforce::accounts::through`]).
    pub allowed: &'a dyn Fn(&Account) -> bool,
    /// The questions that were put to the person, open, answered and expired, in the order in which they were
    /// raised. The caller drops one for good once its reset has come, and once its window was read below the
    /// threshold: nothing here sees that a window with no known reset began anew, so an old answer would hold
    /// in the next one. A question about the whole order goes once an account of it can take work again.
    pub asked: &'a [Asked],
}

/// An account of the order, with what is known of it.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// The account.
    pub account: &'a Account,
    /// The latest reading of each of its windows, with the reset in force at it.
    pub windows: &'a [LimitReading],
    /// Whether it has a profile for the harness of the work on a node where the work can run.
    pub profiled: bool,
    /// The person's word to skip it, where there is one.
    pub skip: Option<Skip>,
    /// Its own budget, where that leaves it out. Such an account takes no work, and a step away from it is one that the
    /// rule between two subscriptions holds, as a step away from one that is used up: a budget is no yes to the other
    /// subscription. The caller asks the budget of each account and gives it here whatever else speaks against the
    /// account, since a question about a budget and its answer stand by it.
    pub spent: Option<Spent>,
}

/// A budget of an account that leaves it out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spent {
    /// Until when: the end of the day of the budget. `None` where that day is not what ends it, as where the rest is held
    /// for other work for a while. The step away from the account is held then, and nobody is asked about it.
    pub until: Option<Timestamp>,
}

/// The person's word to skip an account for new work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Skip {
    /// Until when, or `None` until the person takes the word back.
    pub until: Option<Timestamp>,
}

/// A question to the person: an account is used up, and the next step is theirs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question {
    /// The account that is used up, or that its budget leaves out.
    pub used_up: AccountId,
    /// The window of it that is used up. Of several it is the one that resets last. `None` where its budget leaves
    /// it out ([`Candidate::spent`]).
    pub window: Option<LimitWindow>,
    /// When that window resets or the day of that budget ends, or `None` where no reset is known. The caller keeps it at the reset
    /// that the latest reading of the same period names.
    pub until: Option<Timestamp>,
    /// The account that the work would move to, or `None` where the order has nothing left.
    pub move_to: Option<AccountId>,
}

/// A question that was put to the person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asked {
    /// The question.
    pub question: Question,
    /// The answer, or `None` while the item is open.
    pub answer: Option<Answer>,
}

/// The person's answer to a question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Continue on the account that the question named.
    Continue,
    /// Wait for the reset.
    Wait,
    /// End the work that no account can take. It is an answer to the question about a used up order alone.
    Stop,
    /// Nobody answered, and the item expired. It is no word of the person, so it holds back one thing, the work
    /// that would be paid for. Any other work goes on as if there were no item, and a step that needs a word is
    /// asked about anew.
    Expired,
}

/// An account that was passed over, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed {
    /// The account.
    pub account: AccountId,
    /// Why.
    pub why: Why,
}

/// Why an account was passed over.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Why {
    /// The person has not signed it in where the work can run.
    NoProfile,
    /// The project may not use it.
    NotAllowed,
    /// The person skips it.
    Skipped,
    /// A window of it is past the threshold.
    UsedUp(UsedUp),
    /// It is another subscription of the provider of this account, which is used up, and the person
    /// set `never`.
    Never {
        /// The account that is used up.
        left: AccountId,
    },
    /// The person is asked about leaving this account, answered to wait, or answered nothing where the rest
    /// would be paid for, and that holds the step to the account that was passed over.
    Asked {
        /// The account that is used up.
        left: AccountId,
    },
}

/// A window that is past a threshold, or a budget that leaves the account out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UsedUp {
    /// The window. Of several it is the one that resets last. `None` where its budget leaves the account out.
    pub window: Option<LimitWindow>,
    /// The share of it that is used.
    pub used: Share,
    /// When it resets, or `None` where no reset is known.
    pub resets: Option<Timestamp>,
}

/// An account that was chosen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chosen {
    /// The account.
    pub account: AccountId,
    /// The strategy that chose it, as the reason of the placement names it.
    pub source: AccountSource,
    /// The accounts that were passed over for it, in the order in which they were asked.
    pub passed: Vec<Passed>,
}

/// On which account a new session starts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Choice {
    /// On this one.
    Use(Chosen),
    /// The person is asked first.
    Ask {
        /// The question.
        question: Question,
        /// Whether to raise it: no question about the step is open yet, and the person can answer it ([`Spent::until`]).
        raise: bool,
        /// The account on which the session starts all the same, or `None` where it waits for the
        /// answer.
        meanwhile: Option<Chosen>,
        /// Why each account was passed over, up to the one that the step leads to.
        passed: Vec<Passed>,
    },
    /// On none: the work is held.
    Hold {
        /// The first time at which the answer is another one, as far as the resets are known, or
        /// `None` where no known reset changes it.
        until: Option<Timestamp>,
        /// Why each account was passed over.
        passed: Vec<Passed>,
    },
    /// On none, and the work is ended: the order is used up, and the person answered to stop. The answer
    /// holds until the reset for other work that has no account either. It ends no work whose own question
    /// is open or was answered with wait, since an end is never taken back.
    ///
    /// The caller ends the work that waits, and does so by the answer in the log, also where the daemon was
    /// down until the reset: from then on the question no longer stands, and this order would start the work.
    /// Work that is asked for after the reset starts as any other.
    Stop {
        /// Why each account was passed over.
        passed: Vec<Passed>,
    },
    /// On none, and no time changes it: no account of the order has a profile there that the project
    /// may use and that the person does not skip for good.
    Nowhere {
        /// Why each account was passed over.
        passed: Vec<Passed>,
    },
}

/// Whether an agent that runs leaves its account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moving {
    /// It stays: its account is below `rotate_at`, or is not one of the person's list.
    Stay,
    /// It is rotated to another account, cause `account`. Whether the wait for the reset is cheaper
    /// than the move is the rotation's to weigh.
    Go {
        /// The account to go to.
        to: Chosen,
        /// When the window of its own account that is past `rotate_at` resets, the last of several,
        /// or `None` where no reset is known.
        resets_at: Option<Timestamp>,
    },
    /// It stays until the person has answered.
    Ask {
        /// The question.
        question: Question,
        /// Whether to raise it: no question about the step is open yet.
        raise: bool,
        /// Why each account was passed over, up to the one that the step leads to.
        passed: Vec<Passed>,
    },
    /// It stays: there is no account to move to, or the person answered to wait. After the answer to
    /// stop it stays too, since that ends work that has no account, and this one still has its own.
    Hold {
        /// The first time at which the answer is another one, as far as the resets are known, or
        /// `None` where no known reset changes it.
        until: Option<Timestamp>,
        /// Why each account was passed over.
        passed: Vec<Passed>,
    },
}

/// The account on which a new session starts at a time.
pub fn choose(order: &Order<'_>, now: Timestamp) -> Choice {
    let starts = |at| {
        !matches!(
            order.start(at),
            Choice::Hold { .. } | Choice::Nowhere { .. }
        )
    };
    match order.start(now) {
        Choice::Hold { passed, .. } if order.stopped(now) => Choice::Stop { passed },
        Choice::Hold { passed, .. } => Choice::Hold {
            until: order.until(now, starts),
            passed,
        },
        Choice::Nowhere { passed } => match order.until(now, starts) {
            None => Choice::Nowhere { passed },
            until => Choice::Hold { until, passed },
        },
        choice => choice,
    }
}

/// Whether an agent whose session runs on the account `on` leaves it at a time. The accounts are
/// those for its project and its node.
pub fn moving(order: &Order<'_>, on: AccountId, now: Timestamp) -> Moving {
    let Some(on) = order.accounts.iter().position(|one| one.account.id == on) else {
        return Moving::Stay;
    };
    // By its windows alone: a budget that leaves the account out of a launch takes no running agent off it.
    let full = |now| past(order.accounts[on].windows, order.using.rotate_at, now);
    let Some(own) = full(now) else {
        return Moving::Stay;
    };
    match order.walk(Some(on), now) {
        Walk::Use(to) => Moving::Go {
            to,
            resets_at: own.resets,
        },
        Walk::Ask {
            question,
            raise,
            passed,
            ..
        } => Moving::Ask {
            question,
            raise,
            passed,
        },
        Walk::Wait { passed, .. } | Walk::Held { passed } | Walk::Nowhere { passed } => {
            Moving::Hold {
                until: order.until(now, |at| {
                    full(at).is_none() || !order.walk(Some(on), at).holds()
                }),
                passed,
            }
        }
    }
}

/// What the rule between two subscriptions says of a step to an account. A place is one in
/// [`Order::accounts`], and `left` that of the account that is left.
enum Step {
    /// It leaves none, or the person agreed to it.
    Free,
    /// The person set `never`.
    Never { left: usize },
    /// The person is asked first.
    Asks {
        left: usize,
        question: Question,
        raise: bool,
    },
    /// The person answered to wait.
    Waits { left: usize },
    /// It would be paid for, and nobody answered the newest question about the account that is left.
    Unanswered { left: usize },
}

/// What the rules say of one account of the order.
enum Judged {
    /// It takes the work.
    Takes,
    /// It is passed over.
    Passed(Why),
    /// The step to it is held for a question.
    Asks {
        left: usize,
        question: Question,
        raise: bool,
    },
    /// The step to it is held by the answer to wait.
    Waits { left: usize },
    /// It is paid for, and is held until the person answered a question. The accounts behind it are not.
    Unanswered { left: usize },
}

/// A step that the rule between two subscriptions holds.
#[derive(Clone, Copy)]
struct Held {
    /// The place of the account that it leads to.
    to: usize,
    /// The place of the account that it leaves.
    left: usize,
    /// Whether the person answered to wait.
    waits: bool,
}

/// What a walk along the order comes to.
enum Walk {
    /// An account.
    Use(Chosen),
    /// The person is asked, before a step or, with none, since the order is used up.
    Ask {
        question: Question,
        raise: bool,
        held: Option<Held>,
        passed: Vec<Passed>,
    },
    /// The person answered to wait, before a step, or nobody answered and the rest would be paid for.
    Wait { held: Held, passed: Vec<Passed> },
    /// The order is used up.
    Held { passed: Vec<Passed> },
    /// No account of the order can take the work, used up or not.
    Nowhere { passed: Vec<Passed> },
}

impl Walk {
    /// Whether the work goes nowhere and nobody is asked.
    fn holds(&self) -> bool {
        matches!(
            self,
            Self::Wait { .. } | Self::Held { .. } | Self::Nowhere { .. }
        )
    }
}

impl Order<'_> {
    /// The share from which on an account is used up.
    fn threshold(&self) -> Share {
        self.using.new_sessions_until.min(self.using.rotate_at)
    }

    /// The id of the account at a place.
    fn id(&self, at: usize) -> AccountId {
        self.accounts[at].account.id
    }

    /// Why an account can take no work at a time, used up or not.
    fn closed(&self, at: usize, now: Timestamp) -> Option<Why> {
        let one = &self.accounts[at];
        if !one.profiled {
            Some(Why::NoProfile)
        } else if !(self.allowed)(one.account) {
            Some(Why::NotAllowed)
        } else if one.skipped(now) {
            Some(Why::Skipped)
        } else {
            None
        }
    }

    /// What the rules say at a time of the account at a place, for a new session, or for an agent that
    /// leaves the account at `leaving`.
    fn judge(&self, at: usize, leaving: Option<usize>, now: Timestamp) -> Judged {
        let used_up = || {
            self.accounts[at]
                .past(self.threshold(), now)
                .map(Why::UsedUp)
        };
        if let Some(why) = self.closed(at, now).or_else(used_up) {
            return Judged::Passed(why);
        }
        match self.step(at, leaving, now) {
            Step::Free => Judged::Takes,
            Step::Never { left } => Judged::Passed(Why::Never {
                left: self.id(left),
            }),
            Step::Asks {
                left,
                question,
                raise,
            } => Judged::Asks {
                left,
                question,
                raise,
            },
            Step::Waits { left } => Judged::Waits { left },
            Step::Unanswered { left } => Judged::Unanswered { left },
        }
    }

    /// Walks the order at a time for a new session, or for an agent that leaves the account at
    /// `leaving`.
    fn walk(&self, leaving: Option<usize>, now: Timestamp) -> Walk {
        let mut passed = Vec::new();
        let mut used_up: Vec<(usize, UsedUp)> = Vec::new();
        let mut unpaid = None;
        for at in self.ranked(now) {
            let account = self.id(at);
            let held = |left, waits| Held {
                to: at,
                left,
                waits,
            };
            let asked = |left| Passed {
                account,
                why: Why::Asked {
                    left: self.id(left),
                },
            };
            match self.judge(at, leaving, now) {
                Judged::Takes => return Walk::Use(self.chosen(at, passed)),
                Judged::Waits { left } => {
                    passed.push(asked(left));
                    return Walk::Wait {
                        held: held(left, true),
                        passed,
                    };
                }
                Judged::Unanswered { left } => {
                    passed.push(asked(left));
                    unpaid.get_or_insert(held(left, false));
                }
                Judged::Asks {
                    left,
                    question,
                    raise,
                } => {
                    passed.push(asked(left));
                    return Walk::Ask {
                        question,
                        raise,
                        held: Some(held(left, false)),
                        passed,
                    };
                }
                Judged::Passed(why) => {
                    // The budget is the person's own word, and no item asks about it alone.
                    if let Why::UsedUp(past) = &why
                        && past.window.is_some()
                    {
                        used_up.push((at, past.clone()));
                    }
                    passed.push(Passed { account, why });
                }
            }
        }
        if let Some(held) = unpaid {
            return Walk::Wait { held, passed };
        }
        // A question about the whole order is one of this work where it names an account of it.
        let of_all = |asked: &&Asked| {
            let question = &asked.question;
            let here = |(at, _): &(usize, UsedUp)| self.id(*at) == question.used_up;
            question.move_to.is_none() && used_up.iter().any(here) && self.stands(asked, now)
        };
        let answers: Vec<Option<Answer>> = self
            .asked
            .iter()
            .filter(of_all)
            .map(|asked| asked.answer)
            .filter(|answer| *answer != Some(Answer::Expired))
            .collect();
        // The one that comes back first, and of two the first in the order.
        let first = used_up
            .into_iter()
            .min_by_key(|(at, past)| (past.resets.is_none(), past.resets, *at));
        let Some((at, past)) = first else {
            // An account behind `never` is held by one that is used up, though the person skips that.
            let held = |one: &Passed| matches!(one.why, Why::Never { .. });
            return if passed.iter().any(held) {
                Walk::Held { passed }
            } else {
                Walk::Nowhere { passed }
            };
        };
        if self.using.when_all_used == WhenAllUsed::Wait || answers.iter().any(Option::is_some) {
            return Walk::Held { passed };
        }
        Walk::Ask {
            raise: answers.is_empty(),
            question: Question {
                used_up: self.id(at),
                window: past.window,
                until: past.resets,
                move_to: None,
            },
            held: None,
            passed,
        }
    }

    /// The account on which a new session starts at a time, where the work is held with no time until
    /// when.
    fn start(&self, now: Timestamp) -> Choice {
        match self.walk(None, now) {
            Walk::Use(chosen) => Choice::Use(chosen),
            Walk::Ask {
                question,
                raise,
                held,
                passed,
            } => Choice::Ask {
                question,
                raise,
                meanwhile: held.and_then(|held| self.meanwhile(held, now)),
                passed,
            },
            Walk::Wait { held, passed } => match self.meanwhile(held, now) {
                Some(chosen) => Choice::Use(chosen),
                None => Choice::Hold {
                    until: None,
                    passed,
                },
            },
            Walk::Held { passed } => Choice::Hold {
                until: None,
                passed,
            },
            Walk::Nowhere { passed } => Choice::Nowhere { passed },
        }
    }

    /// The places of the accounts in the order in which they are asked. Under `most-headroom` the
    /// emptiest comes first, by its fullest window, and of two the first in the person's order. An
    /// API account has no window and would always be the emptiest, so those come last.
    fn ranked(&self, now: Timestamp) -> Vec<usize> {
        let mut places: Vec<usize> = (0..self.accounts.len()).collect();
        if self.using.strategy == Strategy::MostHeadroom {
            places.sort_by_key(|at| {
                let one = &self.accounts[*at];
                let used = one.windows.iter().map(|window| used_at(window, now)).max();
                (
                    one.account.kind == AccountKind::Api,
                    used.unwrap_or(Share::ZERO),
                )
            });
        }
        places
    }

    /// The accounts that a step to the one at `to` passes by: those before it in the person's order,
    /// and under `most-headroom`, which ignores the order, every other one.
    fn passes(&self, to: usize) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let all = self.using.strategy == Strategy::MostHeadroom;
        (0..self.accounts.len()).filter(move |at| *at < to || (all && *at != to))
    }

    /// The subscriptions that are used up and that a step to the account at `to` leaves, in the
    /// person's order.
    fn left(&self, to: usize, leaving: Option<usize>, now: Timestamp) -> Vec<(usize, UsedUp)> {
        let passes: Vec<usize> = self.passes(to).collect();
        (0..self.accounts.len())
            .filter(|at| {
                let one = &self.accounts[*at];
                let passed = passes.contains(at) && one.profiled && (self.allowed)(one.account);
                *at != to
                    && one.account.kind == AccountKind::Subscription
                    && (passed || leaving == Some(*at))
            })
            .filter_map(|at| {
                self.accounts[at]
                    .past(self.threshold(), now)
                    .map(|past| (at, past))
            })
            .collect()
    }

    /// What the rule between two subscriptions says of a step to the account at `to`.
    fn step(&self, to: usize, leaving: Option<usize>, now: Timestamp) -> Step {
        let next = self.accounts[to].account;
        let mut left = self.left(to, leaving, now);
        if next.kind != AccountKind::Subscription {
            return self.paid(&left, now);
        }
        let provider = |at: usize| &self.accounts[at].account.provider;
        let answers = |at: usize| {
            self.asked.iter().filter(move |asked| {
                asked.question.used_up == self.id(at)
                    && asked.question.move_to.is_some()
                    && self.stands(asked, now)
            })
        };
        // Who said to wait said it about the account that is left, wherever the step leads.
        let waits = |at| {
            self.using.between(provider(at)) == BetweenSubscriptions::Ask
                && answers(at).any(|asked| asked.answer == Some(Answer::Wait))
        };
        if let Some((at, _)) = left.iter().find(|(at, _)| waits(*at)) {
            return Step::Waits { left: *at };
        }
        left.retain(|(at, _)| *provider(*at) == next.provider);
        let Some((first, _)) = left.first() else {
            return Step::Free;
        };
        match self.using.between(&next.provider) {
            BetweenSubscriptions::Auto => return Step::Free,
            BetweenSubscriptions::Never => return Step::Never { left: *first },
            BetweenSubscriptions::Ask => {}
        }
        let agreed = |at| {
            answers(at).any(|asked| {
                asked.answer == Some(Answer::Continue) && asked.question.move_to == Some(next.id)
            })
        };
        let open = left
            .iter()
            .any(|(at, _)| answers(*at).any(|asked| asked.answer.is_none()));
        match left.iter().find(|(at, _)| !agreed(*at)) {
            None => Step::Free,
            Some((at, past)) => Step::Asks {
                left: *at,
                question: Question {
                    used_up: self.id(*at),
                    window: past.window.clone(),
                    until: past.resets,
                    move_to: Some(next.id),
                },
                raise: !open && (past.window.is_some() || past.resets.is_some()),
            },
        }
    }

    /// What holds a step to an API account that leaves these accounts: the answer to wait to a question
    /// about a step away from one of them, an open one, and the newest one where nobody answered it. A question
    /// about a whole order holds nothing here: it was put for work that has no account, and this work has the
    /// API account.
    fn paid(&self, left: &[(usize, UsedUp)], now: Timestamp) -> Step {
        let find = |answer: Option<Answer>| {
            left.iter().find_map(|(at, _)| {
                self.asked
                    .iter()
                    .filter(|asked| {
                        let question = &asked.question;
                        question.used_up == self.id(*at) && question.move_to.is_some()
                    })
                    .find(|asked| asked.answer == answer && self.stands(asked, now))
                    .map(|asked| (*at, &asked.question))
            })
        };
        if let Some((left, _)) = find(Some(Answer::Wait)) {
            return Step::Waits { left };
        }
        match find(None) {
            Some((left, question)) => Step::Asks {
                left,
                question: question.clone(),
                raise: false,
            },
            None => match left.iter().find(|(at, _)| self.unanswered(*at, now)) {
                Some((left, _)) => Step::Unanswered { left: *left },
                None => Step::Free,
            },
        }
    }

    /// Whether nobody answered the newest question that stands about a step away from an account.
    fn unanswered(&self, at: usize, now: Timestamp) -> bool {
        let mut newest = self.asked.iter().rev().filter(|asked| {
            let question = &asked.question;
            question.used_up == self.id(at) && question.move_to.is_some() && self.stands(asked, now)
        });
        newest
            .next()
            .is_some_and(|asked| asked.answer == Some(Answer::Expired))
    }

    /// Whether a question still stands at a time: its window has not reset, and it is still past
    /// the threshold. One about a budget stands for the day of that budget: the word of the person holds also where a
    /// window of the account fills beside it. Whoever asks about a step asks only of an account that it leaves, so it
    /// holds nothing while the account has room.
    fn stands(&self, asked: &Asked, now: Timestamp) -> bool {
        let question = &asked.question;
        let threshold = self.threshold();
        question.until.is_none_or(|until| now < until)
            && self
                .accounts
                .iter()
                .filter(|one| one.account.id == question.used_up)
                .any(|one| match &question.window {
                    Some(of) => (one.windows.iter())
                        .any(|window| window.window == *of && used_at(window, now) >= threshold),
                    None => true,
                })
    }

    /// Whether the person answered to stop, about an account that this work may use, and no question about
    /// one is open or was answered with wait.
    fn stopped(&self, now: Timestamp) -> bool {
        let of_this_work = |asked: &&Asked| {
            let here = |one: &Candidate<'_>| {
                let id = one.account.id;
                id == asked.question.used_up && one.profiled && (self.allowed)(one.account)
            };
            self.accounts.iter().any(here) && self.stands(asked, now)
        };
        let mut stop = false;
        for asked in self.asked.iter().filter(of_this_work) {
            match asked.answer {
                None | Some(Answer::Wait) => return false,
                Some(Answer::Stop) => stop = true,
                Some(Answer::Continue | Answer::Expired) => {}
            }
        }
        stop
    }

    /// Whether a new session may start on the account at a place while a step is held: on a
    /// subscription to which no step is held. While a question is open it is one with headroom, or one
    /// before the account that the step leads to that still has room below `rotate_at`. After the
    /// answer to wait it is one of the latter alone.
    fn rooms(&self, at: usize, held: Held, now: Timestamp) -> bool {
        // `most-headroom` has no before: there it is the account that the step leaves.
        let before = match self.using.strategy {
            Strategy::Priority => at < held.to,
            Strategy::MostHeadroom => at == held.left,
        };
        let one = &self.accounts[at];
        let open = if one.past(self.threshold(), now).is_none() {
            !held.waits
        } else {
            before && one.past(self.using.rotate_at, now).is_none()
        };
        open && one.account.kind == AccountKind::Subscription
            && self.closed(at, now).is_none()
            && matches!(self.step(at, None, now), Step::Free)
    }

    /// The subscription on which a new session starts while a step is held: the first in the order
    /// that may take it ([`Order::rooms`]).
    fn meanwhile(&self, held: Held, now: Timestamp) -> Option<Chosen> {
        let mut passed = Vec::new();
        for at in self.ranked(now) {
            if self.rooms(at, held, now) {
                return Some(self.chosen(at, passed));
            }
            let why = match self.judge(at, None, now) {
                Judged::Passed(why) => why,
                Judged::Asks { left, .. }
                | Judged::Waits { left }
                | Judged::Unanswered { left } => Why::Asked {
                    left: self.id(left),
                },
                Judged::Takes => Why::Asked {
                    left: self.id(held.left),
                },
            };
            passed.push(Passed {
                account: self.id(at),
                why,
            });
        }
        None
    }

    /// The first known time after `now` at which `other` says that the answer is another one.
    fn until(&self, now: Timestamp, other: impl Fn(Timestamp) -> bool) -> Option<Timestamp> {
        let resets = self
            .accounts
            .iter()
            .flat_map(|one| one.windows.iter().map(|window| window.resets_at));
        let skips = self
            .accounts
            .iter()
            .filter_map(|one| one.skip.map(|skip| skip.until));
        let asked = self.asked.iter().map(|asked| asked.question.until);
        let mut times: Vec<Timestamp> = resets
            .chain(
                self.accounts
                    .iter()
                    .map(|one| one.spent.and_then(|spent| spent.until)),
            )
            .chain(skips)
            .chain(asked)
            .flatten()
            .filter(|at| *at > now)
            .collect();
        times.sort();
        times.dedup();
        times.into_iter().find(|at| other(*at))
    }

    /// The account at a place, chosen by the strategy.
    fn chosen(&self, at: usize, passed: Vec<Passed>) -> Chosen {
        Chosen {
            account: self.accounts[at].account.id,
            source: match self.using.strategy {
                Strategy::Priority => AccountSource::Priority {},
                Strategy::MostHeadroom => AccountSource::MostHeadroom {},
            },
            passed,
        }
    }
}

impl Candidate<'_> {
    /// Its budget, where that leaves it out at a time.
    fn over_budget(&self, now: Timestamp) -> Option<Spent> {
        (self.spent).filter(|spent| spent.until.is_none_or(|until| now < until))
    }

    /// What keeps work from it at a time, used to a share or more ([`past`]), or its budget. A window comes first: its
    /// reset is the later word on when the subscription has room, and the question about it names what is used up.
    fn past(&self, until: Share, now: Timestamp) -> Option<UsedUp> {
        past(self.windows, until, now).or_else(|| {
            self.over_budget(now).map(|spent| UsedUp {
                window: None,
                used: Share::WHOLE,
                resets: spent.until,
            })
        })
    }

    /// Whether the person skips it at a time.
    fn skipped(&self, now: Timestamp) -> bool {
        self.skip
            .is_some_and(|skip| skip.until.is_none_or(|until| now < until))
    }
}

/// The share of a window that is used at a time: nothing once its reset has come.
fn used_at(window: &LimitReading, now: Timestamp) -> Share {
    match window.resets_at {
        Some(reset) if reset <= now => Share::ZERO,
        _ => window.used,
    }
}

/// The window of an account that is used to a share or more at a time, or `None` where each is used
/// less. Of several it is the one that resets last, one with no known reset the last of all, since
/// the account has headroom again once that one has reset.
fn past(windows: &[LimitReading], until: Share, now: Timestamp) -> Option<UsedUp> {
    windows
        .iter()
        .map(|window| (window, used_at(window, now)))
        .filter(|(_, used)| *used >= until)
        .max_by_key(|(window, _)| (window.resets_at.is_none(), window.resets_at, &window.window))
        .map(|(window, used)| UsedUp {
            window: Some(window.window.clone()),
            used,
            resets: window.resets_at,
        })
}
