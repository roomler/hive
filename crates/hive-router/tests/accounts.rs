//! The person's order of accounts on the simulated clock: each row of the table of the account page
//! ([`ROWS`]), the rule between two subscriptions, and the properties of the choice.

use std::collections::BTreeSet;
use std::path::Path;

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_core::account::{
    Account, AccountFields, AccountKind, LimitReading, LimitWindow, ProviderName, Share,
};
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{AccountId, NodeId, ProjectId, WorkspaceId};
use hive_core::name::HarnessName;
use hive_core::needs::NeedsYouKind;
use hive_core::placement::{AccountRef, AccountSource, DialSetting, Tier};
use hive_core::time::{Duration, Timestamp};
use hive_registry::kinds::accounts::{BetweenSubscriptions, Strategy, Using, WhenAllUsed};
use hive_router::accounts::{
    Answer, Asked, Candidate, Choice, Moving, Order, Question, Skip, Spent, Use, Why, asked,
    choose, moving, resets, states, uses,
};
use hive_router::contract::{
    AccountState, Dial, For, Headroom, NoPlacement, NodeState, Policy, Request, Router as _, State,
};
use hive_router::rules::Rules;
use proptest::prelude::{
    Just, TestCaseError, any, prop_assert, prop_assert_eq, prop_oneof, proptest,
};
use proptest::strategy::Strategy as _;
use proptest::test_runner::Config;

const HOUR: u64 = 3_600_000;

/// The accounts of the page: two subscriptions of one provider, then an API account.
const FIRST: u8 = 1;
const SECOND: u8 = 2;
const PAID: u8 = 3;
/// A third subscription of the provider.
const THIRD: u8 = 4;

fn start() -> Timestamp {
    "2030-01-07T08:00:00.000Z".parse().expect("a time")
}

/// The time so many hours after the start.
fn hour(hours: u64) -> Timestamp {
    let by = Duration::from_millis(hours * HOUR).expect("a duration");
    start().checked_add(by).expect("a time")
}

fn node() -> NodeId {
    NodeId::new(start(), [9; 10])
}

fn harness() -> HarnessName {
    "claude-code".parse().expect("a harness")
}

fn id(seed: u8) -> AccountId {
    AccountId::new(start(), [seed; 10])
}

fn percent(of: u32) -> Share {
    Share::per_million(of * 10_000).expect("a share")
}

fn five_hours(used: u32, resets: Option<Timestamp>) -> LimitReading {
    LimitReading {
        window: LimitWindow::FiveHour {},
        used: percent(used),
        resets_at: resets,
    }
}

fn week(used: u32, resets: Option<Timestamp>) -> LimitReading {
    LimitReading {
        window: LimitWindow::Weekly {},
        ..five_hours(used, resets)
    }
}

/// An account of a world, with what is known of it.
#[derive(Clone, Debug)]
struct One {
    account: Account,
    windows: Vec<LimitReading>,
    profiled: bool,
    allowed: bool,
    skip: Option<Skip>,
    /// Its budget, where that leaves it out.
    spent: Option<Spent>,
}

fn one(seed: u8, provider: &str, kind: AccountKind) -> One {
    let account = Account::new(AccountFields {
        id: id(seed),
        name: format!("account-{seed}").parse().expect("a name"),
        provider: provider.parse().expect("a name"),
        kind,
        fingerprint: None,
        tags: Vec::new(),
    });
    One {
        account: account.expect("an account"),
        windows: Vec::new(),
        profiled: true,
        allowed: true,
        skip: None,
        spent: None,
    }
}

/// A world of accounts on the simulated clock, with the questions that were raised.
#[derive(Clone, Debug)]
struct World {
    using: Using,
    accounts: Vec<One>,
    asked: Vec<Asked>,
    clock: SimulatedClock,
}

impl World {
    /// Two subscriptions of one provider and an API account, nothing used, by these rules.
    fn new(between: BetweenSubscriptions) -> Self {
        let using = Using {
            between,
            ..Using::default()
        };
        Self {
            using,
            accounts: vec![
                one(FIRST, "maker", AccountKind::Subscription),
                one(SECOND, "maker", AccountKind::Subscription),
                one(PAID, "maker", AccountKind::Api),
            ],
            asked: Vec::new(),
            clock: SimulatedClock::new(start()),
        }
    }

    /// The same without the API account.
    fn unpaid(between: BetweenSubscriptions) -> Self {
        let mut world = Self::new(between);
        world.accounts.pop();
        world
    }

    fn of(&mut self, seed: u8) -> &mut One {
        let found = self
            .accounts
            .iter_mut()
            .find(|one| one.account.id == id(seed));
        found.expect("an account of the world")
    }

    fn reads(&mut self, seed: u8, windows: &[LimitReading]) {
        self.of(seed).windows = windows.to_vec();
    }

    fn asks<T>(&self, ask: impl FnOnce(&Order<'_>, Timestamp) -> T) -> T {
        let accounts: Vec<Candidate<'_>> = self
            .accounts
            .iter()
            .map(|one| Candidate {
                account: &one.account,
                windows: &one.windows,
                profiled: one.profiled,
                skip: one.skip,
                spent: one.spent,
            })
            .collect();
        let allowed = |account: &Account| {
            self.accounts
                .iter()
                .any(|one| one.account.id == account.id && one.allowed)
        };
        let order = Order {
            using: &self.using,
            accounts: &accounts,
            allowed: &allowed,
            asked: &self.asked,
        };
        ask(&order, self.clock.now())
    }

    fn choose(&self) -> Choice {
        self.asks(choose)
    }

    fn moving(&self, on: u8) -> Moving {
        self.asks(|order, now| moving(order, id(on), now))
    }

    /// The account that a new session starts on now.
    fn starts_on(&self) -> Option<AccountId> {
        match self.choose() {
            Choice::Use(chosen) => Some(chosen.account),
            Choice::Ask { meanwhile, .. } => meanwhile.map(|chosen| chosen.account),
            Choice::Hold { .. } | Choice::Stop { .. } | Choice::Nowhere { .. } => None,
        }
    }

    /// The list that the router gets, with the profile of each account that has one.
    fn list(&self) -> Vec<AccountState> {
        let profiles = |of: AccountId| {
            let one = self.accounts.iter().find(|one| one.account.id == of);
            if one.expect("an account of the world").profiled {
                vec![(node(), harness())]
            } else {
                Vec::new()
            }
        };
        self.asks(|order, now| states(order, &profiles, now))
    }

    /// The accounts of the list with headroom now, in its order.
    fn open_in_list(&self) -> Vec<AccountId> {
        let now = self.clock.now();
        let list = self.list().into_iter();
        list.filter(|state| state.headroom.left_at(now))
            .map(|state| state.account)
            .collect()
    }

    /// What the router of the rules says of a launch on a list: the account that it names, or why it
    /// places nothing. A launch that it places on no account runs on whatever login the harness has.
    fn routes(&self, list: &[AccountState]) -> Result<Option<AccountId>, NoPlacement> {
        let model = DialSetting::try_from("model-1".to_owned()).expect("a model");
        let dial = Dial::new(harness(), Tier::Standard, model, None, 1);
        let mut policy = Policy::new(Tier::Standard, vec![dial]);
        policy.harness = Some(harness());
        let levels = BTreeSet::from([AdapterLevel::Exec]);
        let harnesses = [Declaration::new(harness(), levels, IdScope::Node)];
        let space = WorkspaceId::new(start(), [4; 10]);
        let mut on = NodeState::new(node());
        on.harnesses.push(harness());
        on.workspaces.push(space);
        let nodes = [on];
        let state = State::new(self.clock.now(), &harnesses, list, &nodes);
        let mut request = Request::new(For::Launch, ProjectId::new(start(), [1; 10]));
        request.workspaces.push(space);
        let decision = Rules::new(policy).route(&request, &state)?;
        Ok(match decision.chosen().account {
            Some(AccountRef::Listed { account }) => Some(account),
            _ => None,
        })
    }

    /// The account that an agent on the account `on` is rotated to now.
    fn goes_to(&self, on: u8) -> Option<AccountId> {
        match self.moving(on) {
            Moving::Go { to, .. } => Some(to.account),
            _ => None,
        }
    }

    /// Until when an agent on the account `on` is held, or `None` where it is not.
    fn held(&self, on: u8) -> Option<Option<Timestamp>> {
        match self.moving(on) {
            Moving::Hold { until, .. } => Some(until),
            _ => None,
        }
    }

    /// Three subscriptions of one provider, under `ask`.
    fn three() -> Self {
        let mut world = Self::unpaid(BetweenSubscriptions::Ask);
        world
            .accounts
            .push(one(THIRD, "maker", AccountKind::Subscription));
        world
    }

    /// Raises the question of the choice, as the caller does, and gives it.
    fn raise(&mut self) -> Question {
        let Choice::Ask {
            question,
            raise: true,
            ..
        } = self.choose()
        else {
            panic!("no question to raise: {:?}", self.choose());
        };
        self.asked.push(Asked {
            question: question.clone(),
            answer: None,
        });
        question
    }

    fn answer(&mut self, answer: Answer) {
        self.asked.last_mut().expect("a question").answer = Some(answer);
    }
}

/// A row of the table under The order of `docs/concepts/account.md`: when, what Hive does, and the
/// check that the one leads to the other.
type Row = (&'static str, &'static str, fn());

const ROWS: &[Row] = &[
    (
        "an account passes `new_sessions_until`",
        "starts new sessions on the next account",
        new_sessions_go_to_the_next_account,
    ),
    (
        "",
        "leaves running sessions where they are",
        running_sessions_stay_below_rotate_at,
    ),
    (
        "an account passes `rotate_at`",
        "[rotates](rotation.md) the agents still running on it to the next account, cause `account`",
        running_agents_move_from_rotate_at_on,
    ),
    (
        "a window of an earlier account resets",
        "sends new sessions back to it",
        a_reset_sends_new_sessions_back,
    ),
    (
        "",
        "leaves sessions on later accounts alone. They return at their next rotation",
        a_reset_moves_no_running_session,
    ),
    (
        "an account's weekly window is used up",
        "skips it until that window resets",
        a_used_up_week_skips_the_account_until_its_reset,
    ),
    (
        "the whole order is used up",
        "waits for the earliest reset, or asks",
        a_used_up_order_waits_for_the_earliest_reset_or_asks,
    ),
];

#[test]
fn each_row_of_the_page_leads_from_its_when_to_what_hive_does() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/concepts/account.md");
    let page = std::fs::read_to_string(page).expect("the account page");
    let written: Vec<(&str, &str)> = page
        .lines()
        .skip_while(|line| *line != "| When | Hive | Because |")
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let mut cells = line.split('|').skip(1).map(str::trim);
            (cells.next().unwrap_or(""), cells.next().unwrap_or(""))
        })
        .collect();
    let held: Vec<(&str, &str)> = ROWS.iter().map(|(when, hive, _)| (*when, *hive)).collect();
    assert_eq!(
        written, held,
        "the table under The order of docs/concepts/account.md and ROWS differ. Next: bring both to one text, and the check of the row to what it says"
    );
    for (when, hive, check) in ROWS {
        println!("{when}: {hive}");
        check();
    }
}

fn new_sessions_go_to_the_next_account() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(FIRST, &[five_hours(89, Some(hour(5))), week(61, None)]);
    assert_eq!(world.starts_on(), Some(id(FIRST)), "below 90 %");
    for (five, weekly) in [(90, 61), (12, 90)] {
        world.reads(
            FIRST,
            &[five_hours(five, Some(hour(5))), week(weekly, None)],
        );
        assert_eq!(world.starts_on(), Some(id(SECOND)), "any window at 90 %");
    }
}

fn running_sessions_stay_below_rotate_at() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    for used in [90, 95] {
        world.reads(FIRST, &[five_hours(used, Some(hour(5)))]);
        assert_eq!(world.starts_on(), Some(id(SECOND)));
        assert_eq!(world.moving(FIRST), Moving::Stay, "at {used} %");
    }
}

fn running_agents_move_from_rotate_at_on() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(
        FIRST,
        &[five_hours(96, Some(hour(5))), week(95, Some(hour(90)))],
    );
    assert_eq!(world.goes_to(FIRST), Some(id(SECOND)));
    // The rotation weighs the wait for the window that is past `rotate_at`. The week is not.
    let Moving::Go { resets_at, .. } = world.moving(FIRST) else {
        panic!("it stays");
    };
    assert_eq!(resets_at, Some(hour(5)));
    // The next account is one with headroom, and not one that only has not come to `rotate_at`.
    world.reads(SECOND, &[five_hours(90, Some(hour(5)))]);
    assert_eq!(world.goes_to(FIRST), Some(id(PAID)));
    assert_eq!(world.moving(SECOND), Moving::Stay);
}

fn a_reset_sends_new_sessions_back() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(FIRST, &[five_hours(100, Some(hour(2)))]);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
    let almost = Duration::from_millis(2 * HOUR - 1).expect("a duration");
    world.clock.advance(almost);
    assert_eq!(world.starts_on(), Some(id(SECOND)), "before the reset");
    world
        .clock
        .advance(Duration::from_millis(1).expect("a duration"));
    assert_eq!(world.starts_on(), Some(id(FIRST)), "at the reset");
}

fn a_reset_moves_no_running_session() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(FIRST, &[five_hours(100, Some(hour(2)))]);
    world.reads(SECOND, &[five_hours(95, Some(hour(4)))]);
    world.clock.set(hour(2));
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    assert_eq!(world.moving(SECOND), Moving::Stay);
    assert_eq!(world.moving(PAID), Moving::Stay);
}

fn a_used_up_week_skips_the_account_until_its_reset() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(
        FIRST,
        &[five_hours(100, Some(hour(3))), week(100, Some(hour(50)))],
    );
    // The five-hour window resets first, and the week still holds the account.
    for (now, on) in [(0, SECOND), (3, SECOND), (49, SECOND), (50, FIRST)] {
        world.clock.set(hour(now));
        assert_eq!(world.starts_on(), Some(id(on)), "at hour {now}");
    }
}

fn a_used_up_order_waits_for_the_earliest_reset_or_asks() {
    let mut world = World::unpaid(BetweenSubscriptions::Auto);
    world.reads(FIRST, &[five_hours(97, Some(hour(4)))]);
    world.reads(SECOND, &[five_hours(97, Some(hour(3)))]);
    let held = |choice| match choice {
        Choice::Hold { until, .. } => until,
        other => panic!("not held: {other:?}"),
    };
    assert_eq!(held(world.choose()), Some(hour(3)));
    let until = Some(hour(3));
    assert_eq!(world.held(FIRST), Some(until));

    world.using.when_all_used = WhenAllUsed::Ask;
    let question = world.raise();
    let expected = Question {
        used_up: id(SECOND),
        window: Some(LimitWindow::FiveHour {}),
        until,
        move_to: None,
    };
    assert_eq!(question, expected);
    // It is raised once, and nothing starts before the answer nor after the one to wait.
    let Choice::Ask {
        question,
        raise: false,
        meanwhile: None,
        passed,
    } = world.choose()
    else {
        panic!("{:?}", world.choose());
    };
    assert_eq!(question, expected);
    let passed: Vec<AccountId> = passed.iter().map(|one| one.account).collect();
    assert_eq!(passed, [id(FIRST), id(SECOND)]);
    world.answer(Answer::Wait);
    assert_eq!(held(world.choose()), until);

    // The answer to stop ends the work that asks, and what runs goes on where it is.
    let mut stopped = world.clone();
    stopped.answer(Answer::Stop);
    let Choice::Stop { passed } = stopped.choose() else {
        panic!("{:?}", stopped.choose());
    };
    assert_eq!(passed.len(), 2);
    assert_eq!(stopped.held(FIRST), Some(until));
    // A project that may not use the account of the question was not asked to stop.
    let mut other = stopped.clone();
    other.of(SECOND).allowed = false;
    assert_eq!(other.raise().used_up, id(FIRST));
    other.asked.pop();
    other.using.when_all_used = WhenAllUsed::Wait;
    assert_eq!(held(other.choose()), Some(hour(4)));
    // Nor was the work of a node where that account is not signed in.
    let mut elsewhere = stopped.clone();
    elsewhere.of(SECOND).profiled = false;
    elsewhere.using.when_all_used = WhenAllUsed::Wait;
    assert_eq!(held(elsewhere.choose()), Some(hour(4)));

    // Either answer is over at the reset.
    for mut world in [world, stopped] {
        world.clock.set(hour(3));
        assert_eq!(world.starts_on(), Some(id(SECOND)));
        // It says nothing of the next window, though that is used up at once.
        world.reads(SECOND, &[five_hours(97, Some(hour(8)))]);
        world.using.when_all_used = WhenAllUsed::Wait;
        assert_eq!(held(world.choose()), Some(hour(4)));
    }
}

#[test]
fn under_ask_a_move_between_two_subscriptions_raises_one_item_per_window() {
    let mut world = World::new(BetweenSubscriptions::default());
    world.reads(FIRST, &[five_hours(92, Some(hour(5)))]);
    let question = world.raise();
    let expected = Question {
        used_up: id(FIRST),
        window: Some(LimitWindow::FiveHour {}),
        until: Some(hour(5)),
        move_to: Some(id(SECOND)),
    };
    assert_eq!(question, expected);
    // New sessions go on where they are while the first account is below `rotate_at`, then wait.
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    world.reads(FIRST, &[five_hours(96, Some(hour(5)))]);
    assert_eq!(world.starts_on(), None);
    // Every agent that has to move gets the same question, and none raises it again.
    let Moving::Ask {
        question,
        raise: false,
        passed,
    } = world.moving(FIRST)
    else {
        panic!("{:?}", world.moving(FIRST));
    };
    assert_eq!(question, expected);
    let left = Why::Asked { left: id(FIRST) };
    assert_eq!(passed.last().map(|one| &one.why), Some(&left));
    assert!(matches!(world.choose(), Choice::Ask { raise: false, .. }));

    // The answer holds for new sessions and for agents until the window resets.
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
    assert_eq!(world.goes_to(FIRST), Some(id(SECOND)));
    world.clock.set(hour(5));
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    // The next window is another question.
    world.reads(FIRST, &[five_hours(96, Some(hour(10)))]);
    assert_eq!(world.raise().until, Some(hour(10)));
}

#[test]
fn the_answer_to_wait_holds_every_step_until_the_window_resets() {
    let mut world = World::new(BetweenSubscriptions::Ask);
    world.reads(FIRST, &[five_hours(93, Some(hour(5)))]);
    world.raise();
    world.answer(Answer::Wait);
    assert_eq!(world.starts_on(), Some(id(FIRST)), "it still has room");
    assert_eq!(world.moving(FIRST), Moving::Stay);
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    let until = Some(hour(5));
    assert!(matches!(world.choose(), Choice::Hold { until: at, .. } if at == until));
    assert_eq!(world.held(FIRST), Some(until));
    // Who sets `auto` after the answer has chosen anew.
    let mut anew = world.clone();
    anew.using.between = BetweenSubscriptions::Auto;
    assert_eq!(anew.starts_on(), Some(id(SECOND)));
    // Another subscription of the provider is no way around the answer.
    world.of(SECOND).profiled = false;
    let third = one(THIRD, "maker", AccountKind::Subscription);
    world.accounts.insert(2, third);
    assert_eq!(world.starts_on(), None);
}

#[test]
fn the_answer_to_continue_holds_for_the_account_that_the_question_named() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world
        .accounts
        .push(one(THIRD, "maker", AccountKind::Subscription));
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    world.raise();
    // On a node without the second account the next one is another: it waits for the open question.
    let mut elsewhere = world.clone();
    elsewhere.of(SECOND).profiled = false;
    assert!(matches!(
        elsewhere.choose(),
        Choice::Ask { raise: false, .. }
    ));
    elsewhere.answer(Answer::Continue);
    assert_eq!(elsewhere.raise().move_to, Some(id(THIRD)));
    // Where the second is used up in its turn, the yes to it is none to the third.
    world.answer(Answer::Continue);
    world.reads(SECOND, &[five_hours(99, Some(hour(4)))]);
    let question = world.raise();
    assert_eq!(question.used_up, id(FIRST));
    assert_eq!(question.move_to, Some(id(THIRD)));
}

#[test]
fn under_auto_the_move_happens_and_under_never_the_subscription_is_skipped() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.reads(FIRST, &[five_hours(97, Some(hour(5)))]);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
    assert_eq!(world.goes_to(FIRST), Some(id(SECOND)));

    world.using.between = BetweenSubscriptions::Never;
    assert_eq!(world.goes_to(FIRST), Some(id(PAID)), "the API account");
    let Choice::Use(chosen) = world.choose() else {
        panic!("no account");
    };
    assert_eq!(chosen.account, id(PAID));
    assert_eq!(chosen.passed[1].account, id(SECOND));
    assert_eq!(chosen.passed[1].why, Why::Never { left: id(FIRST) });

    // With no API account the work waits for the reset, though the second has headroom.
    world.accounts.pop();
    let until = Some(hour(5));
    assert!(matches!(world.choose(), Choice::Hold { until: at, .. } if at == until));

    // The work is held as well where the person skips the account that keeps the second from it.
    let mut skipped = world.clone();
    skipped.of(FIRST).skip = Some(Skip { until: None });
    skipped.reads(FIRST, &[five_hours(97, None)]);
    assert!(matches!(skipped.choose(), Choice::Hold { until: None, .. }));

    // A provider that the person names has its own setting.
    let maker: ProviderName = "maker".parse().expect("a name");
    let auto = BetweenSubscriptions::Auto;
    world.using.between_at.insert(maker, auto);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
}

/// The steps that the rule never holds: none of them leaves a used up subscription for another one
/// of its provider.
#[test]
fn a_step_that_leaves_no_used_up_subscription_is_not_asked_about() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    let asks = |world: &World| matches!(world.choose(), Choice::Ask { .. });
    assert!(asks(&world));

    let mut other = world.clone();
    other.accounts[1] = one(SECOND, "rival", AccountKind::Subscription);
    assert_eq!(other.starts_on(), Some(id(SECOND)), "another provider");
    other.accounts[1] = one(SECOND, "maker", AccountKind::Api);
    assert_eq!(other.starts_on(), Some(id(SECOND)), "an API account");

    // A project that may not use the first account leaves nothing, and neither does a node on which
    // the person has not signed it in.
    let mut narrowed = world.clone();
    narrowed.of(FIRST).allowed = false;
    assert_eq!(narrowed.starts_on(), Some(id(SECOND)));
    let mut unsigned = world.clone();
    unsigned.of(FIRST).profiled = false;
    assert_eq!(unsigned.starts_on(), Some(id(SECOND)));

    // The person's word to skip an account is no way around the question.
    world.of(FIRST).skip = Some(Skip { until: None });
    assert!(asks(&world));
    world.reads(FIRST, &[five_hours(20, Some(hour(5)))]);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
}

/// An agent on the second account leaves a used up subscription also where it goes back to the first.
#[test]
fn an_agent_that_leaves_a_used_up_subscription_for_an_earlier_one_is_asked_about() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(SECOND, &[five_hours(96, Some(hour(5)))]);
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    let Moving::Ask {
        question, raise, ..
    } = world.moving(SECOND)
    else {
        panic!("not asked: {:?}", world.moving(SECOND));
    };
    assert!(raise);
    assert_eq!(question.used_up, id(SECOND));
    assert_eq!(question.move_to, Some(id(FIRST)));
}

#[test]
fn most_headroom_takes_the_emptiest_subscription_and_an_api_account_last() {
    let mut world = World::new(BetweenSubscriptions::Ask);
    world.using.strategy = Strategy::MostHeadroom;
    world.reads(FIRST, &[five_hours(10, None), week(60, None)]);
    world.reads(SECOND, &[five_hours(50, Some(hour(2))), week(20, None)]);
    let Choice::Use(chosen) = world.choose() else {
        panic!("no account");
    };
    assert_eq!(chosen.account, id(SECOND), "by the fullest window");
    assert_eq!(chosen.source, AccountSource::MostHeadroom {});
    // The rule between subscriptions holds here as well, whichever of the two is used up.
    world.reads(FIRST, &[week(91, Some(hour(9)))]);
    assert_eq!(world.raise().used_up, id(FIRST));
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    // With both used up only the API account is left, and it is not taken before the answer.
    world.reads(SECOND, &[week(91, Some(hour(9)))]);
    assert_eq!(world.starts_on(), None);
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), Some(id(PAID)));
}

#[test]
fn an_account_that_cannot_take_the_work_is_named_with_the_reason() {
    let mut world = World::new(BetweenSubscriptions::Auto);
    world.of(FIRST).profiled = false;
    world.of(SECOND).allowed = false;
    let until = Some(hour(1));
    world.of(PAID).skip = Some(Skip { until });
    let whys = |passed: &[hive_router::accounts::Passed]| -> Vec<Why> {
        passed.iter().map(|one| one.why.clone()).collect()
    };
    match world.choose() {
        Choice::Hold { until: at, passed } => {
            assert_eq!(at, until, "the end of the skip");
            let why = [Why::NoProfile, Why::NotAllowed, Why::Skipped];
            assert_eq!(whys(&passed), why);
        }
        other => panic!("{other:?}"),
    }
    let mut never = world.clone();
    never.of(PAID).skip = Some(Skip { until: None });
    assert!(matches!(never.choose(), Choice::Nowhere { .. }));
    world.clock.set(hour(1));
    assert_eq!(world.starts_on(), Some(id(PAID)), "the skip has ended");
    assert_eq!(world.moving(9), Moving::Stay, "an account of no list");
}

/// The item that a question raises is read back as that question, with the answer that its option gives.
#[test]
fn an_item_of_the_inbox_is_the_question_that_raised_it() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(FIRST, &[five_hours(96, Some(hour(5)))]);
    let name = |of: AccountId| if of == id(FIRST) { "first" } else { "second" }.to_owned();
    let question = world.raise();
    let item = question.item(&name);
    assert_eq!(
        item.question,
        "The five-hour window of first is used up. Continue on second, or wait?"
    );
    let words: Vec<&str> = item
        .options
        .iter()
        .map(|(words, _)| words.as_str())
        .collect();
    assert_eq!(words, ["continue on second", "wait"]);
    assert_eq!(item.recommended, Some(1), "no move is recommended");
    let follows: Vec<&str> = item.options.iter().map(|(_, then)| then.as_str()).collect();
    assert_eq!(
        follows,
        [
            "New sessions start on second, and the agents that have to leave first move there, until that window resets.",
            "The work waits until the five-hour window of first resets."
        ]
    );
    assert_eq!(item.deadline, Some(hour(5)));
    for (option, answer) in [
        (None, None),
        (Some(0), Some(Answer::Continue)),
        (Some(1), Some(Answer::Wait)),
        (Some(2), None),
    ] {
        let read = Asked {
            question: question.clone(),
            answer,
        };
        assert_eq!(asked(&item.kind, option, item.deadline), Some(read));
    }

    // Where the order has nothing left there is nothing to continue on.
    world.using.between = BetweenSubscriptions::Auto;
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(SECOND, &[week(97, Some(hour(4)))]);
    let question = world.raise();
    let item = question.item(&name);
    assert_eq!(
        item.question,
        "No account that this work may use can take it. The weekly window of second resets first. Wait for it, or stop? An API account placed last in the order, with a budget, turns waiting into paying."
    );
    let option = |words: &str, then: &str| (words.to_owned(), then.to_owned());
    let stops = option(
        "stop",
        "The work that has no account ends, and does not start again at the reset. New work that has none ends the same way until then. A session that runs goes on.",
    );
    assert_eq!(
        item.options,
        [
            option(
                "wait",
                "The work waits until the weekly window of second resets at the latest."
            ),
            stops.clone()
        ]
    );
    assert_eq!(item.recommended, Some(0), "nothing ends by a rule");
    for (option, answer) in [
        (None, None),
        (Some(0), Some(Answer::Wait)),
        (Some(1), Some(Answer::Stop)),
        (Some(2), None),
    ] {
        let read = Asked {
            question: question.clone(),
            answer,
        };
        assert_eq!(asked(&item.kind, option, item.deadline), Some(read));
    }

    // With no reset known none is said to come, and a window that a source reports has its name.
    let reported = LimitWindow::Reported {
        name: "monthly".to_owned().try_into().expect("a name"),
    };
    let unknown = Question {
        window: Some(reported),
        until: None,
        ..question
    };
    let item = unknown.item(&name);
    assert_eq!(
        item.question,
        "No account that this work may use can take it. The window monthly of second is used up, and no reset is known. Wait for it, or stop? An API account placed last in the order, with a budget, turns waiting into paying."
    );
    let waits =
        "The work waits until the window monthly of second is read with room again at the latest.";
    assert_eq!(item.options, [option("wait", waits), stops]);
    assert_eq!(item.deadline, None);

    // An item of another kind is no question of the order, and neither is one that leads to an account
    // that the person does not list.
    assert_eq!(asked(&NeedsYouKind::Done {}, Some(0), None), None);
    let mut unlisted = item.kind;
    if let NeedsYouKind::Limit { move_to, .. } = &mut unlisted {
        *move_to = Some(AccountRef::Fingerprint {
            fingerprint: "0123456789abcdef"
                .to_owned()
                .try_into()
                .expect("a fingerprint"),
        });
    }
    assert_eq!(asked(&unlisted, Some(0), None), None);
}

/// An answer holds until the window resets, as the readings of that period name the reset.
#[test]
fn a_period_ends_at_the_reset_that_its_last_reading_names() {
    let readings = [
        (hour(0), Some(hour(5))),
        (hour(2), None),
        (hour(4), Some(hour(6))),
        (hour(7), Some(hour(12))),
    ];
    for (at, end) in [(1, 6), (3, 6), (7, 12), (8, 12)] {
        assert_eq!(resets(hour(at), readings), Some(hour(end)), "at {at}");
    }
    // A question that was raised where no reset was known gets the first one that is named.
    let unnamed = [(hour(0), None), (hour(3), Some(hour(9)))];
    assert_eq!(resets(hour(1), unnamed), Some(hour(9)));
    assert_eq!(resets(hour(1), [(hour(0), None)]), None);
    // A later reading that names none moves nothing.
    let silent = [(hour(0), Some(hour(5))), (hour(2), None)];
    assert_eq!(resets(hour(1), silent), Some(hour(5)));
    // A reading just at the reset is of the next period, and so is a question that is put after it.
    let next = [(hour(0), Some(hour(5))), (hour(5), Some(hour(10)))];
    assert_eq!(resets(hour(1), next), Some(hour(5)));
    assert_eq!(resets(hour(6), next), Some(hour(10)));
    // The next period names no reset, so none is known of it.
    let unread = [(hour(0), Some(hour(5))), (hour(6), None)];
    assert_eq!(resets(hour(7), unread), None);
}

/// A question that is recorded at the reset of its window, or a moment after it, does not stand in the
/// next one: a yes to it moves nothing there.
#[test]
fn a_question_that_is_recorded_after_the_reset_answers_nothing_in_the_next_window() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    let item = world.raise().item(&|_| "an account".to_owned());
    for late in [5, 6] {
        let until = resets(hour(late), [(hour(0), Some(hour(5)))]);
        assert_eq!(until, Some(hour(5)), "at {late}");
        let mut world = world.clone();
        world.asked = vec![asked(&item.kind, Some(0), until).expect("a question")];
        world.clock.set(hour(9));
        world.reads(FIRST, &[five_hours(99, Some(hour(10)))]);
        assert_eq!(world.starts_on(), None);
        assert_eq!(world.raise().until, Some(hour(10)));
    }
}

/// Whether the budget of an account leaves it out at a time.
fn is_spent(one: &One, now: Timestamp) -> bool {
    one.spent
        .is_some_and(|spent| spent.until.is_none_or(|until| now < until))
}

/// Whether an account can take work at a time and each of its windows is below a share, by a
/// reading of its own.
fn has_room(one: &One, below: Share, now: Timestamp) -> bool {
    let skipped = one
        .skip
        .is_some_and(|skip| skip.until.is_none_or(|until| until > now));
    let full = one.windows.iter().any(|window| {
        let reset = window.resets_at.is_some_and(|reset| reset <= now);
        !reset && window.used >= below
    });
    one.profiled && one.allowed && !skipped && !full && !is_spent(one, now)
}

fn some_windows() -> impl proptest::strategy::Strategy<Value = Vec<LimitReading>> {
    let used = || prop_oneof![0_u32..=100, 88_u32..=98];
    let resets = || proptest::option::weighted(0.9, (0_u64..40).prop_map(hour));
    (
        proptest::option::of((used(), resets())),
        proptest::option::of((used(), resets())),
    )
        .prop_map(|(five, weekly)| {
            let five = five.map(|(used, resets)| five_hours(used, resets));
            let weekly = weekly.map(|(used, resets)| week(used, resets));
            five.into_iter().chain(weekly).collect()
        })
}

fn some_accounts() -> impl proptest::strategy::Strategy<Value = Vec<One>> {
    let some = (
        any::<bool>(),
        proptest::bool::weighted(0.75),
        proptest::bool::weighted(0.85),
        proptest::bool::weighted(0.85),
        proptest::option::weighted(0.15, proptest::option::of((0_u64..40).prop_map(hour))),
        proptest::option::weighted(
            0.25,
            proptest::option::weighted(0.8, (1_u64..40).prop_map(hour)),
        ),
    );
    proptest::collection::vec(some, 1..5).prop_map(|all| {
        let mut accounts = Vec::new();
        for (seed, (maker, subscription, profiled, allowed, skip, spent)) in (1_u8..).zip(all) {
            let provider = if maker { "maker" } else { "rival" };
            let kind = if subscription {
                AccountKind::Subscription
            } else {
                AccountKind::Api
            };
            accounts.push(One {
                profiled,
                allowed,
                skip: skip.map(|until| Skip { until }),
                spent: spent.map(|until| Spent { until }),
                ..one(seed, provider, kind)
            });
        }
        accounts
    })
}

fn some_using() -> impl proptest::strategy::Strategy<Value = Using> {
    let between = || {
        prop_oneof![
            3 => Just(BetweenSubscriptions::Ask),
            1 => Just(BetweenSubscriptions::Auto),
            1 => Just(BetweenSubscriptions::Never),
        ]
    };
    (
        prop_oneof![Just(Strategy::Priority), Just(Strategy::MostHeadroom)],
        prop_oneof![Just(WhenAllUsed::Wait), Just(WhenAllUsed::Ask)],
        between(),
        proptest::option::of(between()),
        prop_oneof![3 => Just((90, 96)), 1 => Just((96, 90))],
    )
        .prop_map(
            |(strategy, when_all_used, between, rival, (new, rotate))| Using {
                strategy,
                new_sessions_until: percent(new),
                rotate_at: percent(rotate),
                between,
                between_at: rival
                    .map(|rival| ("rival".parse().expect("a name"), rival))
                    .into_iter()
                    .collect(),
                when_all_used,
            },
        )
}

/// A step of a week of limits: the hours that pass, the account that is read, its windows, what the
/// person answers to a question that is open then, and an account that the project of the session that
/// asks may not use.
type Step = (u64, usize, Vec<LimitReading>, Option<Answer>, Option<usize>);

fn some_steps() -> impl proptest::strategy::Strategy<Value = Vec<Step>> {
    let answer = proptest::option::of(prop_oneof![
        2 => Just(Answer::Continue),
        2 => Just(Answer::Wait),
        1 => Just(Answer::Stop),
        2 => Just(Answer::Expired),
    ]);
    let narrow = proptest::option::weighted(0.3, 0_usize..4);
    proptest::collection::vec(
        (0_u64..4, 0_usize..4, some_windows(), answer, narrow),
        1..12,
    )
}

/// An answer is about one window. Where that has room again, by a reading that names no reset, and
/// another window of the account is full, the person is asked about that one.
#[test]
fn an_answer_about_one_window_answers_nothing_about_another() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(FIRST, &[five_hours(95, None)]);
    world.raise();
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
    world.reads(FIRST, &[five_hours(10, None), week(95, Some(hour(90)))]);
    let question = world.raise();
    assert_eq!(question.window, Some(LimitWindow::Weekly {}));
}

/// Of several full windows the one that resets last keeps the account, so the question is about that.
#[test]
fn a_question_names_the_window_that_resets_last() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.reads(
        FIRST,
        &[five_hours(97, Some(hour(5))), week(91, Some(hour(90)))],
    );
    let question = world.raise();
    assert_eq!(question.window, Some(LimitWindow::Weekly {}));
    assert_eq!(question.until, Some(hour(90)));
    // One with no known reset keeps it longest.
    let mut unknown = World::unpaid(BetweenSubscriptions::Ask);
    unknown.reads(FIRST, &[five_hours(97, None), week(91, Some(hour(90)))]);
    let question = unknown.raise();
    assert_eq!(question.window, Some(LimitWindow::FiveHour {}));
    assert_eq!(question.until, None);
}

/// While a question is open a session starts on the account that has room, and names those before it
/// alone as passed over. An account that the person skips takes none.
#[test]
fn while_a_question_is_open_the_account_with_room_is_named_with_what_comes_before_it() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world
        .accounts
        .insert(0, one(PAID, "rival", AccountKind::Api));
    world.of(PAID).profiled = false;
    world.reads(FIRST, &[five_hours(92, Some(hour(5)))]);
    let Choice::Ask {
        meanwhile: Some(chosen),
        ..
    } = world.choose()
    else {
        panic!("no account with room: {:?}", world.choose());
    };
    assert_eq!(chosen.account, id(FIRST));
    let passed: Vec<AccountId> = chosen.passed.iter().map(|one| one.account).collect();
    assert_eq!(passed, [id(PAID)]);

    world.of(FIRST).skip = Some(Skip { until: None });
    let Choice::Ask { meanwhile, .. } = world.choose() else {
        panic!("a skip is no way around the question");
    };
    assert_eq!(meanwhile, None);
}

/// Of two accounts that are used up, each is asked about before the work goes on to a third: a yes
/// about one is none about the other, in this window and in the next.
#[test]
fn each_used_up_subscription_that_a_step_passes_by_is_asked_about() {
    let mut world = World::three();
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    world.reads(SECOND, &[week(92, Some(hour(40)))]);
    let step = |question: Question| (question.used_up, question.move_to);
    assert_eq!(step(world.raise()), (id(FIRST), Some(id(THIRD))));
    // The second has room, and a start there would leave the first unasked.
    assert_eq!(world.starts_on(), None);
    // An agent asks the same, and nothing beside it.
    let raise = |world: &World, on| match world.moving(on) {
        Moving::Ask { raise, .. } => raise,
        other => panic!("{other:?}"),
    };
    assert!(!raise(&world, FIRST));
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), None, "nobody agreed to leave the second");
    assert_eq!(step(world.raise()), (id(SECOND), Some(id(THIRD))));
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), Some(id(THIRD)));

    // The first comes back and runs out again: that is a window that nobody was asked about.
    world.clock.set(hour(5));
    assert_eq!(world.starts_on(), Some(id(FIRST)));
    world.reads(FIRST, &[five_hours(99, Some(hour(10)))]);
    assert_eq!(world.starts_on(), None);
    // To wait about either holds agents and new sessions.
    world.raise();
    world.answer(Answer::Wait);
    let until = Some(hour(10));
    assert!(matches!(world.choose(), Choice::Hold { until: at, .. } if at == until));
    assert_eq!(world.held(FIRST), Some(until));
}

/// The work ran on the third account, the second comes back, and the step to it is a question: until
/// it is answered new sessions go on where the person agreed to.
#[test]
fn an_open_question_leaves_the_work_where_it_was_agreed_to() {
    let mut world = World::three();
    world.reads(FIRST, &[week(99, Some(hour(40)))]);
    world.reads(SECOND, &[five_hours(99, Some(hour(3)))]);
    for _ in 0..2 {
        world.raise();
        world.answer(Answer::Continue);
    }
    assert_eq!(world.starts_on(), Some(id(THIRD)));
    world.clock.set(hour(3));
    let Choice::Ask {
        question,
        raise: true,
        meanwhile: Some(chosen),
        ..
    } = world.choose()
    else {
        panic!("{:?}", world.choose());
    };
    assert_eq!(question.move_to, Some(id(SECOND)));
    assert_eq!(chosen.account, id(THIRD));
    let left = id(FIRST);
    assert!(matches!(chosen.passed[0].why, Why::UsedUp(_)));
    assert_eq!(chosen.passed[1].why, Why::Asked { left });
    // The answer to wait about the first beats the older one to continue.
    world.raise();
    world.answer(Answer::Wait);
    assert_eq!(world.starts_on(), None);
}

/// While the question is open the work may go on with another provider. After the answer to wait it
/// waits.
#[test]
fn the_answer_to_wait_holds_the_work_from_what_comes_after_the_step() {
    for strategy in [Strategy::Priority, Strategy::MostHeadroom] {
        let mut world = World::unpaid(BetweenSubscriptions::Ask);
        world.using.strategy = strategy;
        let rival = one(THIRD, "rival", AccountKind::Subscription);
        world.accounts.push(rival);
        world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
        world.raise();
        assert_eq!(world.starts_on(), Some(id(THIRD)), "{strategy:?}");
        // One that is used up is no way on, though it has room still.
        let mut full = world.clone();
        full.reads(THIRD, &[five_hours(92, Some(hour(5)))]);
        assert_eq!(full.starts_on(), None, "{strategy:?}");
        full.answer(Answer::Wait);
        assert_eq!(full.starts_on(), None, "{strategy:?}");
        world.answer(Answer::Wait);
        assert_eq!(world.starts_on(), None, "{strategy:?}");
        // It holds agents too, and whatever the account reads that the question named.
        let until = Some(hour(5));
        for windows in [vec![], vec![five_hours(92, Some(hour(4)))]] {
            world.reads(SECOND, &windows);
            assert!(
                matches!(world.choose(), Choice::Hold { until: at, .. } if at == until),
                "{strategy:?}: {:?}",
                world.choose()
            );
            assert_eq!(world.held(FIRST), Some(until), "{strategy:?}");
        }
        // The account that the answer holds is named with that reason.
        let Choice::Hold { passed, .. } = world.choose() else {
            panic!("{:?}", world.choose());
        };
        let last = passed.last().expect("the account that is held");
        assert_eq!(last.account, id(THIRD));
        assert_eq!(last.why, Why::Asked { left: id(FIRST) });
    }
}

#[test]
fn the_answer_to_wait_beats_every_answer_to_continue() {
    let mut world = World::three();
    world.reads(FIRST, &[week(99, Some(hour(40)))]);
    world.raise();
    world.answer(Answer::Continue);
    assert_eq!(world.starts_on(), Some(id(SECOND)));
    world.reads(SECOND, &[five_hours(99, Some(hour(3)))]);
    assert_eq!(world.raise().used_up, id(FIRST));
    world.answer(Answer::Wait);
    world.clock.set(hour(3));
    assert_eq!(
        world.starts_on(),
        None,
        "the second is back, and wait holds"
    );
}

/// Nothing is paid for in silence while the person is asked, or after they said to wait.
#[test]
fn no_api_account_is_taken_while_a_question_stands_or_after_the_answer_to_wait() {
    for strategy in [Strategy::Priority, Strategy::MostHeadroom] {
        let mut world = World::new(BetweenSubscriptions::Ask);
        world.using.strategy = strategy;
        world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
        assert_eq!(world.starts_on(), None, "before it is raised");
        world.raise();
        // The second runs out in its turn, so that only the API account is left.
        let full = [five_hours(97, Some(hour(4)))];
        for answer in [None, Some(Answer::Wait)] {
            world.asked[0].answer = answer;
            world.reads(SECOND, &[]);
            assert_eq!(world.starts_on(), None, "{strategy:?} {answer:?}");
            world.reads(SECOND, &full);
            assert_eq!(world.starts_on(), None, "{strategy:?} {answer:?}");
            assert_eq!(world.goes_to(FIRST), None, "{strategy:?} {answer:?}");
        }
        // Who agreed to go on is not asked about paying: the order says that.
        world.answer(Answer::Continue);
        assert_eq!(world.starts_on(), Some(id(PAID)));
    }
}

/// A budget of an account is no yes to the other subscription of its provider: the step is held by the setting, for a
/// new session, as one away from an account that is used up. The question names no window and holds for the day of the
/// budget. An agent that runs on the account stays: a launch is what the budget leaves it out of.
#[test]
fn a_step_that_a_budget_makes_is_held_as_one_that_a_limit_makes() {
    let world = |between| {
        let mut world = World::unpaid(between);
        world.reads(FIRST, &[five_hours(10, Some(hour(5)))]);
        world.of(FIRST).spent = Some(Spent {
            until: Some(hour(9)),
        });
        world
    };
    let auto = world(BetweenSubscriptions::Auto);
    assert_eq!(auto.starts_on(), Some(id(SECOND)));
    assert_eq!(auto.moving(FIRST), Moving::Stay);
    let never = world(BetweenSubscriptions::Never);
    assert_eq!(never.starts_on(), None);
    assert!(matches!(never.choose(), Choice::Hold { until, .. } if until == Some(hour(9))));

    let mut ask = world(BetweenSubscriptions::Ask);
    assert_eq!(ask.starts_on(), None);
    let question = ask.raise();
    assert_eq!(
        (question.window.clone(), question.until),
        (None, Some(hour(9)))
    );
    let item = question.item(&|one| format!("{}", u8::from(one == id(FIRST))));
    assert_eq!(
        item.question,
        "The budget of 1 leaves too little for this work. Continue on 0, or wait?"
    );
    assert_eq!(item.deadline, Some(hour(9)));
    let read = asked(&item.kind, Some(0), item.deadline).expect("a question of the order");
    assert_eq!(
        (read.question, read.answer),
        (question, Some(Answer::Continue))
    );
    ask.answer(Answer::Wait);
    assert_eq!(ask.starts_on(), None);
    ask.answer(Answer::Continue);
    assert_eq!(ask.starts_on(), Some(id(SECOND)));
    // The yes ends with the day, and while the account has room again. Within that day it holds for another cause too.
    let mut next = ask.clone();
    next.clock = SimulatedClock::new(hour(9));
    assert_eq!(next.starts_on(), Some(id(FIRST)));
    ask.of(FIRST).spent = None;
    assert_eq!(ask.starts_on(), Some(id(FIRST)));
    ask.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    assert_eq!(ask.starts_on(), Some(id(SECOND)));

    // A budget is the person's own word, so nobody is asked about an order that it alone uses up.
    let mut alone = world(BetweenSubscriptions::Ask);
    alone.using.when_all_used = WhenAllUsed::Ask;
    alone.accounts.truncate(1);
    assert!(matches!(alone.choose(), Choice::Hold { until, .. } if until == Some(hour(9))));
    // The router keeps it in the list with its headroom, so that enforcement leaves it out and says so.
    assert_eq!(alone.open_in_list(), [id(FIRST)]);
}

/// The word of the person about a budget stands for the day of it, whatever else keeps work from the account meanwhile: a
/// window that fills beside the budget, or a skip. So nothing is paid for after the answer to wait, and no second item
/// asks about the same step.
#[test]
fn an_answer_about_a_budget_stands_for_its_day_where_a_window_fills_as_well() {
    let world = |answer: Option<Answer>| {
        let mut world = World::new(BetweenSubscriptions::Ask);
        world.reads(FIRST, &[five_hours(10, Some(hour(5)))]);
        world.of(FIRST).spent = Some(Spent {
            until: Some(hour(9)),
        });
        world.raise();
        if let Some(answer) = answer {
            world.answer(answer);
        }
        world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
        world
    };
    for (answer, goes) in [
        (None, None),
        (Some(Answer::Wait), None),
        (Some(Answer::Continue), Some(id(SECOND))),
    ] {
        let mut world = world(answer);
        assert_eq!(world.starts_on(), goes, "{answer:?}");
        let raises = matches!(world.choose(), Choice::Ask { raise: true, .. });
        assert!(!raises, "{answer:?}: a second item about one step");
        world.of(FIRST).skip = Some(Skip { until: None });
        assert_eq!(world.starts_on(), goes, "{answer:?}, skipped");
        // The second one takes nothing any more, and the word holds the one that is paid for.
        world.of(FIRST).skip = None;
        world.reads(SECOND, &[five_hours(99, Some(hour(5)))]);
        let paid = (answer == Some(Answer::Continue)).then(|| id(PAID));
        assert_eq!(
            world.starts_on(),
            paid,
            "{answer:?}, and the second is used up"
        );
    }
}

/// A budget whose day is not what ends it holds the step away from its account, and nobody is asked: no answer would hold
/// until a time that the person knows.
#[test]
fn a_budget_that_ends_at_no_known_time_holds_the_step_and_asks_nobody() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.of(FIRST).spent = Some(Spent { until: None });
    let Choice::Ask {
        question,
        raise,
        meanwhile,
        ..
    } = world.choose()
    else {
        panic!("the step is held");
    };
    assert_eq!((question.window, question.until), (None, None));
    assert!(!raise && meanwhile.is_none());
    assert_eq!(world.open_in_list(), [id(FIRST)]);
}

/// Of two accounts whose budgets leave them out the second has nothing left in the list while the step to it waits for the
/// person: at `advise` a budget that is not reached would let the work go on there.
#[test]
fn an_account_over_its_budget_behind_a_held_step_is_not_open_in_the_list() {
    for (between, open) in [
        (BetweenSubscriptions::Ask, &[FIRST][..]),
        (BetweenSubscriptions::Never, &[FIRST][..]),
        (BetweenSubscriptions::Auto, &[FIRST, SECOND][..]),
    ] {
        let mut world = World::unpaid(between);
        for seed in [FIRST, SECOND] {
            world.of(seed).spent = Some(Spent {
                until: Some(hour(9)),
            });
        }
        let open: Vec<AccountId> = open.iter().map(|one| id(*one)).collect();
        assert_eq!(world.open_in_list(), open, "{between:?}");
    }
}

/// An item that nobody answered holds back the work that would be paid for, and nothing else: another subscription
/// takes the work or is asked about, before the API account in the order and behind it.
#[test]
fn a_question_that_nobody_answered_holds_back_what_is_paid_for_alone() {
    let full = [five_hours(99, Some(hour(5)))];
    for behind in [false, true] {
        for provider in ["maker", "rival"] {
            let mut world = World::new(BetweenSubscriptions::Ask);
            world.reads(FIRST, &full);
            world.raise();
            world.answer(Answer::Expired);
            // The step that it asked about is asked about anew.
            assert_eq!(world.raise().move_to, Some(id(SECOND)));
            world.answer(Answer::Expired);
            world.reads(SECOND, &full);
            assert_eq!(world.starts_on(), None, "paid for");
            assert_eq!(world.held(FIRST), Some(Some(hour(5))));
            let at = world.accounts.len() - usize::from(!behind);
            let third = one(THIRD, provider, AccountKind::Subscription);
            world.accounts.insert(at, third);
            if provider == "rival" {
                assert_eq!(world.starts_on(), Some(id(THIRD)), "{behind}");
                assert_eq!(world.goes_to(FIRST), Some(id(THIRD)), "{behind}");
                continue;
            }
            assert_eq!(world.raise().move_to, Some(id(THIRD)), "{behind}");
            world.answer(Answer::Expired);
            assert_eq!(world.raise().move_to, Some(id(THIRD)), "{behind}");
        }
    }
    // A yes after it is the word of the person, and one before it is none about the newer question.
    let mut world = World::new(BetweenSubscriptions::Ask);
    world.reads(FIRST, &full);
    world.raise();
    world.answer(Answer::Expired);
    world.raise();
    world.answer(Answer::Continue);
    world.reads(SECOND, &full);
    assert_eq!(world.starts_on(), Some(id(PAID)));
    world.asked.reverse();
    assert_eq!(world.starts_on(), None);
}

/// An item about the whole order that nobody answered is no answer either: the work is asked about anew, and does not
/// wait for the reset as after the answer to wait.
#[test]
fn a_question_about_the_whole_order_that_nobody_answered_is_asked_anew() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    world.reads(SECOND, &[week(99, Some(hour(40)))]);
    let question = world.raise();
    assert_eq!(question.move_to, None);
    world.answer(Answer::Expired);
    assert_eq!(world.raise(), question);
    world.answer(Answer::Wait);
    assert!(matches!(world.choose(), Choice::Hold { .. }));
}

/// A question about a step that nobody answered keeps no work from the answer to stop, which the person gave about the
/// whole order after it.
#[test]
fn a_step_that_nobody_answered_for_holds_up_no_answer_to_stop() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    assert_eq!(world.raise().move_to, Some(id(SECOND)));
    world.answer(Answer::Expired);
    world.reads(SECOND, &[week(99, Some(hour(40)))]);
    assert_eq!(world.raise().move_to, None);
    world.answer(Answer::Stop);
    assert!(matches!(world.choose(), Choice::Stop { .. }));
}

/// The answer about an order that is used up is about that order, and not about a step in it.
#[test]
fn an_answer_about_the_whole_order_is_none_about_a_step_nor_about_another_project() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    world.reads(SECOND, &[week(99, Some(hour(40)))]);
    let question = world.raise();
    assert_eq!((question.used_up, question.move_to), (id(FIRST), None));
    world.answer(Answer::Wait);
    // A project that may use the second alone was asked nothing.
    let mut other = world.clone();
    other.of(FIRST).allowed = false;
    assert_eq!(other.raise().used_up, id(SECOND));
    // The second has room again, and the step to it was never asked about.
    world.reads(SECOND, &[week(10, None)]);
    assert_eq!(world.raise().move_to, Some(id(SECOND)));
}

/// A question about a whole order was put for work that has no account. Open or answered, it holds none that
/// has one: a project that may use an API account beside the used up one starts there, and so does the work
/// itself once the person places such an account last, which is the way that the words of the item name.
#[test]
fn an_answer_about_a_whole_order_holds_no_work_that_has_an_account() {
    for between in [BetweenSubscriptions::Ask, BetweenSubscriptions::Auto] {
        for answer in [None, Some(Answer::Wait), Some(Answer::Stop)] {
            let mut narrow = World::unpaid(between);
            narrow.accounts.pop();
            narrow.using.when_all_used = WhenAllUsed::Ask;
            narrow.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
            assert_eq!(narrow.raise().move_to, None);
            narrow.asked[0].answer = answer;
            assert_eq!(narrow.starts_on(), None, "{between:?} {answer:?}");
            let mut world = narrow.clone();
            world.accounts.push(one(PAID, "maker", AccountKind::Api));
            assert_eq!(world.starts_on(), Some(id(PAID)), "{between:?} {answer:?}");
            assert_eq!(
                world.goes_to(FIRST),
                Some(id(PAID)),
                "{between:?} {answer:?}"
            );
        }
    }
}

/// The answer to wait about a step holds what comes after it too, though the person rules out that step
/// later: a paid account, and what comes after that.
#[test]
fn the_answer_to_wait_about_a_step_holds_every_later_account() {
    let mut world = World::new(BetweenSubscriptions::Ask);
    world
        .accounts
        .push(one(THIRD, "rival", AccountKind::Subscription));
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    assert_eq!(world.raise().move_to, Some(id(SECOND)));
    world.answer(Answer::Wait);
    world.using.between = BetweenSubscriptions::Never;
    assert_eq!(world.starts_on(), None);
    assert_eq!(world.open_in_list(), []);
    world.asked.clear();
    assert_eq!(world.starts_on(), Some(id(PAID)));
}

/// An end is never taken back, so the answer to stop of one project ends no work of another whose own
/// question is open or was answered with wait.
#[test]
fn a_stop_ends_no_work_that_waits_by_its_own_question() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(FIRST, &[five_hours(99, Some(hour(5)))]);
    // A project of the first account alone is asked about its whole order, and stops.
    let stop = |world: &mut World| {
        let mut narrow = world.clone();
        narrow.of(SECOND).allowed = false;
        let question = narrow.raise();
        assert_eq!((question.used_up, question.move_to), (id(FIRST), None));
        let answer = Some(Answer::Stop);
        world.asked.push(Asked { question, answer });
    };
    // The step to the second was asked about by the one that may use both.
    let mut step = world.clone();
    step.raise();
    step.answer(Answer::Wait);
    stop(&mut step);
    assert!(matches!(step.choose(), Choice::Hold { .. }));

    // The whole order of that one is used up as well, and its question names the second.
    world.reads(SECOND, &[five_hours(99, Some(hour(3)))]);
    assert_eq!(world.raise().used_up, id(SECOND));
    stop(&mut world);
    assert!(matches!(world.choose(), Choice::Hold { .. }));
    world.asked[0].answer = Some(Answer::Wait);
    assert!(matches!(world.choose(), Choice::Hold { .. }));
    world.asked[0].answer = Some(Answer::Stop);
    assert!(matches!(world.choose(), Choice::Stop { .. }));
}

/// The account that comes back first is one with a known reset.
#[test]
fn a_used_up_order_names_the_account_whose_reset_is_known() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world.using.when_all_used = WhenAllUsed::Ask;
    world.reads(FIRST, &[five_hours(99, None)]);
    world.reads(SECOND, &[five_hours(99, Some(hour(5)))]);
    assert_eq!(world.raise().used_up, id(SECOND));
}

/// With the two shares the wrong way round the lesser holds for both, or two agents would change
/// places without end.
#[test]
fn an_account_past_rotate_at_takes_no_work_whatever_the_other_share_says() {
    let mut world = World::unpaid(BetweenSubscriptions::Auto);
    world.using.new_sessions_until = percent(96);
    world.using.rotate_at = percent(90);
    world.reads(FIRST, &[five_hours(93, Some(hour(5)))]);
    world.reads(SECOND, &[five_hours(93, Some(hour(6)))]);
    assert_eq!(world.starts_on(), None);
    for on in [FIRST, SECOND] {
        assert_eq!(world.held(on), Some(Some(hour(5))));
    }
    world.reads(SECOND, &[five_hours(80, Some(hour(6)))]);
    assert_eq!(world.goes_to(FIRST), Some(id(SECOND)));
}

/// While a question about one provider is open, no work goes to an account that has headroom and that
/// the rule for another provider keeps it from.
#[test]
fn an_open_question_opens_no_account_that_the_person_ruled_out() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    let maker = "maker".parse().expect("a name");
    world.using.between_at = [(maker, BetweenSubscriptions::Never)].into();
    for seed in [PAID, PAID + 1] {
        world
            .accounts
            .push(one(seed, "rival", AccountKind::Subscription));
    }
    let full = [five_hours(97, Some(hour(5)))];
    world.reads(FIRST, &full);
    world.reads(PAID, &full);
    let Choice::Ask {
        question,
        meanwhile,
        ..
    } = world.choose()
    else {
        panic!("no question: {:?}", world.choose());
    };
    assert_eq!(question.move_to, Some(id(PAID + 1)));
    assert_eq!(meanwhile, None);
    // Below `rotate_at` the first account has room, and it is no step to stay on it.
    world.reads(FIRST, &[five_hours(92, Some(hour(5)))]);
    assert_eq!(world.starts_on(), Some(id(FIRST)));
}

/// An account that takes the work without a question comes before the one that only has room left while
/// a later step waits for the person.
#[test]
fn the_router_gets_room_that_is_left_after_an_account_that_takes_the_work() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    world
        .accounts
        .insert(1, one(PAID, "rival", AccountKind::Api));
    world.reads(FIRST, &[five_hours(90, Some(hour(5)))]);
    assert_eq!(world.starts_on(), Some(id(PAID)));
    assert_eq!(world.open_in_list(), [id(PAID), id(FIRST)]);

    // One that the project may not use keeps its headroom, for enforcement to leave out and to name.
    world.of(PAID).allowed = false;
    assert_eq!(world.open_in_list(), [id(PAID), id(FIRST)]);
}

/// Where the order starts the work nowhere, the router places nothing. A list without an account would
/// say that no order is known, and the work would run on whatever login the harness has.
#[test]
fn an_order_that_holds_the_work_is_never_an_order_that_nobody_knows() {
    let full = [five_hours(99, Some(hour(5)))];
    let asked = |strategy| {
        let mut world = World::unpaid(BetweenSubscriptions::Ask);
        world.using.strategy = strategy;
        world.reads(FIRST, &full);
        world.raise();
        world
    };
    let waits = |mut world: World| {
        world.answer(Answer::Wait);
        world
    };
    let skips = |mut world: World| {
        world.of(FIRST).skip = Some(Skip { until: None });
        world
    };
    let mut skipped = skips(World::unpaid(BetweenSubscriptions::Ask));
    skipped.of(SECOND).skip = Some(Skip {
        until: Some(hour(5)),
    });
    let mut signed_out = World::unpaid(BetweenSubscriptions::Ask);
    for one in &mut signed_out.accounts {
        one.profiled = false;
    }
    for (what, world) in [
        ("each one is skipped", skipped),
        ("none is signed in", signed_out),
        ("a skip, then a question", skips(asked(Strategy::Priority))),
        (
            "a skip, then a wait",
            skips(waits(asked(Strategy::Priority))),
        ),
        ("a question by headroom", asked(Strategy::MostHeadroom)),
        ("a wait by headroom", waits(asked(Strategy::MostHeadroom))),
    ] {
        assert_eq!(world.starts_on(), None, "{what}");
        let list = world.list();
        assert_eq!(list.len(), 2, "{what}");
        let placed = world.routes(&list);
        assert!(placed.is_err(), "{what}: {placed:?}");
    }
    // An order of no account is one that nobody knows.
    let mut none = World::unpaid(BetweenSubscriptions::Ask);
    none.accounts.clear();
    assert_eq!(none.list(), []);
    assert_eq!(none.routes(&[]), Ok(None));
}

/// Each account in the list says what is left of its fullest window, or when that resets, and has its
/// own profiles.
#[test]
fn the_list_says_what_is_left_of_each_account() {
    let mut world = World::unpaid(BetweenSubscriptions::Auto);
    for (seed, provider) in [(PAID, "rival"), (THIRD, "third"), (THIRD + 1, "fourth")] {
        world
            .accounts
            .push(one(seed, provider, AccountKind::Subscription));
    }
    let parts = |parts| LimitReading {
        used: Share::per_million(parts).expect("a share"),
        ..five_hours(0, Some(hour(5)))
    };
    world.reads(FIRST, &[parts(300_001), week(10, None)]);
    world.reads(
        SECOND,
        &[five_hours(97, Some(hour(3))), week(95, Some(hour(90)))],
    );
    world.reads(PAID, &[five_hours(97, None)]);
    world.using.new_sessions_until = percent(100);
    world.using.rotate_at = percent(100);
    world.reads(THIRD, &[parts(999_999)]);
    world.of(THIRD + 1).profiled = false;
    let left = |list: &[AccountState]| -> Vec<Option<u8>> {
        let share = |state: &AccountState| match state.headroom {
            Headroom::Left(share) => Some(share.percent()),
            Headroom::UsedUp { .. } => None,
        };
        list.iter().map(share).collect()
    };
    let list = world.list();
    let named: Vec<AccountId> = list.iter().map(|state| state.account).collect();
    let all = [FIRST, SECOND, PAID, THIRD, THIRD + 1];
    assert_eq!(named, all.map(id));
    // Less than a percent left is still something, and one without a profile has nothing for a session.
    assert_eq!(left(&list), [Some(69), Some(3), Some(3), Some(1), Some(0)]);
    let profiles: Vec<usize> = list.iter().map(|state| state.profiles.len()).collect();
    assert_eq!(profiles, [1, 1, 1, 1, 0]);

    // Past the threshold it is the reset that counts, of several the last, and nothing where none is known.
    world.using = Using {
        between: BetweenSubscriptions::Auto,
        ..Using::default()
    };
    let list = world.list();
    assert_eq!(left(&list), [Some(69), None, Some(0), None, Some(0)]);
    let until = |hours| Headroom::UsedUp { until: hour(hours) };
    assert_eq!(list[1].headroom, until(90));
    assert_eq!(list[3].headroom, until(5));
}

/// Where a budget leaves out the first account of the list, the next one with headroom is that on which
/// the order starts the work without it, also while the step to a later one waits for the person.
#[test]
fn the_list_goes_on_to_the_room_that_is_left() {
    let mut world = World::unpaid(BetweenSubscriptions::Ask);
    let rival = one(PAID, "rival", AccountKind::Subscription);
    world.accounts.insert(0, rival);
    world.reads(FIRST, &[five_hours(92, Some(hour(5)))]);
    assert_eq!(world.open_in_list(), [id(PAID), id(FIRST)]);
    world.of(PAID).allowed = false;
    assert_eq!(world.starts_on(), Some(id(FIRST)));
}

/// Holds the list that the router gets to the choice, by the answer of the router itself: it places the
/// work on the account on which a new session starts, and places none where that starts nowhere. An
/// account that the project may not use stands in the list all the same, since enforcement leaves it
/// out, and the next account with headroom is that of the order without the first.
fn the_router_gets_the_choice(world: &World) -> Result<(), TestCaseError> {
    let now = world.clock.now();
    let list = world.list();
    let named: BTreeSet<AccountId> = list.iter().map(|state| state.account).collect();
    prop_assert_eq!(list.len(), world.accounts.len(), "each account once");
    prop_assert_eq!(named.len(), list.len(), "each account once");
    let mut used = list.clone();
    // Enforcement leaves out what the project may not use, and what its budget leaves out.
    used.retain(|state| {
        let one = &world.accounts[world.place(state.account)];
        one.allowed && !is_spent(one, now)
    });
    let on = world.starts_on();
    if used.is_empty() {
        prop_assert_eq!(on, None);
    } else {
        match (world.routes(&used), on) {
            (Ok(placed), Some(on)) => prop_assert_eq!(placed, Some(on)),
            (Err(_), None) => {}
            (placed, on) => prop_assert!(false, "{placed:?} and not {on:?}: {list:?}"),
        }
    }
    for state in &list {
        let at = world.place(state.account);
        match state.headroom {
            Headroom::UsedUp { until } => {
                prop_assert!(until > now, "a reset that has come is no reset to wait for");
                let last = world.last(at).map(|(_, reset)| reset);
                prop_assert_eq!(last, Some(Some(until)));
            }
            Headroom::Left(share) if share.percent() > 0 => {
                let windows = world.accounts[at].windows.iter();
                let counts = windows.filter(|one| one.resets_at.is_none_or(|reset| reset > now));
                let most = counts.map(|one| one.used.parts()).max().unwrap_or(0);
                let left = u32::from(share.percent()) * 10_000;
                let rest = 1_000_000 - most;
                prop_assert!(left <= rest.max(10_000) && rest < left + 10_000);
            }
            Headroom::Left(_) => {}
        }
    }
    // One that is used up itself is no measure: without it the question about it goes too.
    let mut open = used.iter().filter(|state| state.headroom.left_at(now));
    if let Some(first) = open.next().map(|state| world.place(state.account))
        && world.open(first)
    {
        let next = open.next().map(|state| state.account);
        let mut without = world.clone();
        without.accounts[first].allowed = false;
        prop_assert_eq!(next, without.starts_on(), "{:?}", list);
    }
    Ok(())
}

/// The rules of the page as a model of their own, in the words of the page and with nothing taken
/// from the code: each account is looked at alone, and no walk is made.
impl World {
    /// The share from which on an account is used up: the lesser of the two.
    fn full(&self) -> Share {
        self.using.new_sessions_until.min(self.using.rotate_at)
    }

    /// The window that keeps an account used up the longest, with its reset.
    fn last(&self, at: usize) -> Option<(Option<LimitWindow>, Option<Timestamp>)> {
        let now = self.clock.now();
        let one = &self.accounts[at];
        let spent = one.spent.filter(|_| is_spent(one, now));
        let by_budget = spent.map(|spent| (None, spent.until));
        let of_window = self.last_window(at);
        (of_window.map(|(window, until)| (Some(window), until))).or(by_budget)
    }

    /// The window that is used up and resets last.
    fn last_window(&self, at: usize) -> Option<(LimitWindow, Option<Timestamp>)> {
        let now = self.clock.now();
        let mut last: Option<(LimitWindow, Option<Timestamp>)> = None;
        for window in &self.accounts[at].windows {
            let over = window.resets_at.is_some_and(|reset| reset <= now);
            if over || window.used < self.full() {
                continue;
            }
            let longer = match &last {
                None => true,
                Some((kept, None)) => window.resets_at.is_none() && window.window > *kept,
                Some((kept, Some(until))) => window.resets_at.is_none_or(|reset| {
                    reset > *until || (reset == *until && window.window > *kept)
                }),
            };
            if longer {
                last = Some((window.window.clone(), window.resets_at));
            }
        }
        last
    }

    /// The standing questions about an account.
    fn about(&self, at: usize) -> Vec<&Asked> {
        let now = self.clock.now();
        let one = &self.accounts[at];
        self.asked
            .iter()
            .filter(|asked| asked.question.used_up == one.account.id)
            .filter(|asked| asked.question.until.is_none_or(|until| until > now))
            .filter(|asked| {
                if asked.question.window.is_none() {
                    return true;
                }
                one.windows.iter().any(|window| {
                    Some(&window.window) == asked.question.window.as_ref()
                        && window.used >= self.full()
                        && window.resets_at.is_none_or(|reset| reset > now)
                })
            })
            .collect()
    }

    /// The used up subscriptions that a step to an account leaves, of any provider.
    fn leaves(&self, to: usize, leaving: Option<usize>) -> Vec<usize> {
        let all = self.using.strategy == Strategy::MostHeadroom;
        (0..self.accounts.len())
            .filter(|at| {
                let one = &self.accounts[*at];
                let passed = (all || *at < to) && one.profiled && one.allowed;
                *at != to
                    && one.account.kind == AccountKind::Subscription
                    && (passed || leaving == Some(*at))
                    && self.last(*at).is_some()
            })
            .collect()
    }

    /// The rule for the provider of an account.
    fn rule(&self, at: usize) -> BetweenSubscriptions {
        self.using.between(&self.accounts[at].account.provider)
    }

    /// Whether a step to an account may be taken: only on a standing yes to exactly each pair of one
    /// provider, to an API account not past a question, and nowhere past an answer to wait.
    fn may(&self, to: usize, leaving: Option<usize>) -> bool {
        let next = &self.accounts[to].account;
        !self.waits(to, leaving)
            && self.leaves(to, leaving).into_iter().all(|from| {
                let about = self.about(from);
                if next.kind == AccountKind::Api {
                    let mut steps = about
                        .iter()
                        .filter(|asked| asked.question.move_to.is_some());
                    let newest = steps.clone().next_back().and_then(|asked| asked.answer);
                    return newest != Some(Answer::Expired)
                        && steps.all(|asked| asked.answer.is_some());
                }
                if self.accounts[from].account.provider != next.provider {
                    return true;
                }
                match self.rule(from) {
                    BetweenSubscriptions::Auto => true,
                    BetweenSubscriptions::Never => false,
                    BetweenSubscriptions::Ask => about.iter().any(|asked| {
                        asked.answer == Some(Answer::Continue)
                            && asked.question.move_to == Some(next.id)
                    }),
                }
            })
    }

    /// Whether the answer to wait holds a step to an account: one about a step away from an account that
    /// is left holds each while the rule is to ask, and those that are paid for under any rule. One about
    /// the whole order holds none.
    fn waits(&self, to: usize, leaving: Option<usize>) -> bool {
        let paid = self.accounts[to].account.kind == AccountKind::Api;
        self.leaves(to, leaving).into_iter().any(|from| {
            let asks = self.rule(from) == BetweenSubscriptions::Ask;
            self.about(from)
                .into_iter()
                .filter(|asked| asked.answer == Some(Answer::Wait))
                .any(|asked| asked.question.move_to.is_some() && (paid || asks))
        })
    }

    /// Whether an account has headroom and can take the work.
    fn open(&self, at: usize) -> bool {
        has_room(&self.accounts[at], self.full(), self.clock.now())
    }

    fn place(&self, id: AccountId) -> usize {
        let found = self.accounts.iter().position(|one| one.account.id == id);
        found.expect("an account of the world")
    }
}

/// Holds a question to the page: it is about an account that is used up and names the window that
/// keeps it so the longest, and one that is raised was neither asked nor answered before.
fn asks_as_the_page_says(
    world: &World,
    question: &Question,
    raise: bool,
    leaving: Option<usize>,
) -> Result<(), TestCaseError> {
    let from = world.place(question.used_up);
    if !raise {
        let open = world.asked.iter().any(|asked| asked.answer.is_none());
        let has_no_end = question.window.is_none() && question.until.is_none();
        prop_assert!(
            open || has_no_end,
            "{question:?} is not raised, and none is open"
        );
        return Ok(());
    }
    let window = Some((question.window.clone(), question.until));
    prop_assert_eq!(world.last(from), window);
    let stood = |asked: &&Asked| asked.answer != Some(Answer::Expired);
    let mut stood = world.asked.iter().filter(stood);
    prop_assert!(stood.all(|asked| asked.question != *question));
    match question.move_to {
        Some(to) => {
            let to = world.place(to);
            prop_assert!(world.open(to) && !world.may(to, leaving) && !world.waits(to, leaving));
            let leaves = world.leaves(to, leaving);
            prop_assert!(leaves.contains(&from));
            let provider = |at: usize| &world.accounts[at].account.provider;
            for from in leaves
                .into_iter()
                .filter(|at| provider(*at) == provider(to))
            {
                let steps = world.about(from).into_iter();
                let open = steps
                    .filter(|asked| asked.question.move_to.is_some())
                    .any(|asked| asked.answer.is_none());
                prop_assert!(!open, "two questions about one step");
            }
        }
        // No account of the order comes back before the one that it names.
        None => {
            for at in 0..world.accounts.len() {
                let whole = Share::per_million(1_000_000).expect("a share");
                let mut empty = world.accounts[at].clone();
                empty.windows.clear();
                if !has_room(&empty, whole, world.clock.now()) {
                    continue;
                }
                let Some((_, reset)) = world.last_window(at) else {
                    continue;
                };
                let sooner = match (reset, question.until) {
                    (Some(reset), Some(until)) => reset < until,
                    (reset, None) => reset.is_some(),
                    (None, Some(_)) => false,
                };
                prop_assert!(!sooner, "{at} comes back before {question:?}");
            }
        }
    }
    Ok(())
}

/// What the list of the accounts says of each: where a session starts, what waits for an answer, what is
/// used up and until when, and what the person leaves out, whatever its windows say.
#[test]
fn each_account_is_shown_with_what_the_order_makes_of_it() {
    let shown = |world: &World| -> Vec<Use> {
        let all = world.asks(uses);
        let listed: Vec<AccountId> = all.iter().map(|(id, _)| *id).collect();
        assert_eq!(listed, [id(FIRST), id(SECOND), id(PAID)]);
        all.into_iter().map(|(_, of)| of).collect()
    };
    let used_up = |of: &Use| match of {
        Use::UsedUp(past) => (past.window.clone(), past.resets),
        other => panic!("not used up: {other:?}"),
    };
    let mut world = World::new(BetweenSubscriptions::Ask);
    assert_eq!(shown(&world), [Use::Takes, Use::Behind, Use::Behind]);

    // The first one is used up, and the step to the second waits for the person.
    world.reads(
        FIRST,
        &[five_hours(97, Some(hour(3))), week(95, Some(hour(90)))],
    );
    let question = world.raise();
    let now = shown(&world);
    assert_eq!(
        used_up(&now[0]),
        (Some(LimitWindow::Weekly {}), Some(hour(90)))
    );
    assert_eq!(now[1..], [Use::Asked(question), Use::Held]);
    world.answer(Answer::Continue);
    assert_eq!(shown(&world)[1..], [Use::Takes, Use::Behind]);

    // Below rotate_at the first one still takes the sessions while the person is asked.
    let mut open = World::new(BetweenSubscriptions::Ask);
    open.reads(FIRST, &[five_hours(92, Some(hour(3)))]);
    let question = open.raise();
    assert_eq!(
        shown(&open),
        [Use::Takes, Use::Asked(question), Use::Behind]
    );
    // The answer to wait asks nothing any more and holds the others, also while the first one goes on
    // until it is full.
    open.answer(Answer::Wait);
    assert_eq!(shown(&open), [Use::Takes, Use::Held, Use::Held]);
    open.reads(FIRST, &[five_hours(97, Some(hour(3)))]);
    assert_eq!(shown(&open)[1..], [Use::Held, Use::Held]);

    // Under `never` the second is held once the first is used up, and stands behind it before.
    let mut never = World::new(BetweenSubscriptions::Never);
    assert_eq!(shown(&never), [Use::Takes, Use::Behind, Use::Behind]);
    never.reads(FIRST, &[five_hours(97, Some(hour(3)))]);
    assert_eq!(shown(&never)[1..], [Use::Held, Use::Takes]);

    // A skip is told before the windows, and is over at its end.
    world.of(FIRST).skip = Some(Skip {
        until: Some(hour(1)),
    });
    assert_eq!(
        shown(&world)[0],
        Use::Skipped {
            until: Some(hour(1))
        }
    );
    world.clock = SimulatedClock::new(hour(1));
    assert_eq!(used_up(&shown(&world)[0]).1, Some(hour(90)));
    world.of(SECOND).skip = Some(Skip { until: None });
    assert_eq!(shown(&world)[1], Use::Skipped { until: None });
}

/// Holds one choice of a world to the model.
fn held_to_the_page(world: &World) -> Result<(), TestCaseError> {
    let now = world.clock.now();
    let all = 0..world.accounts.len();
    let priority = world.using.strategy == Strategy::Priority;
    let choice = world.choose();
    // The list of the accounts shows the one on which a session starts, and no other, as taking it.
    let shown = world.asks(uses);
    let takes: Vec<AccountId> = shown
        .iter()
        .filter_map(|(id, of)| (*of == Use::Takes).then_some(*id))
        .collect();
    prop_assert_eq!(&takes, &world.starts_on().into_iter().collect::<Vec<_>>());
    let paid = |at: usize| world.accounts[at].account.kind == AccountKind::Api;
    // One with headroom is held by `never`, by the answer to wait or by a question that nobody answered,
    // and stands behind another only where that one takes the sessions.
    for at in all.clone().filter(|at| world.open(*at)) {
        let provider = |at: usize| &world.accounts[at].account.provider;
        let mut left = world.leaves(at, None).into_iter();
        let never = !paid(at)
            && world.rule(at) == BetweenSubscriptions::Never
            && left.any(|from| provider(from) == provider(at));
        // What is paid for is held as well by a question that nobody answered, where none is open that the
        // person can still answer.
        let newest = |from: usize| {
            let mut steps = world.about(from).into_iter();
            let newest = steps.rfind(|asked| asked.question.move_to.is_some());
            newest.map(|asked| asked.answer)
        };
        let is_open = |from: usize| {
            let mut steps = world.about(from).into_iter();
            steps.any(|asked| asked.question.move_to.is_some() && asked.answer.is_none())
        };
        let from = world.leaves(at, None);
        let unanswered = paid(at)
            && !from.iter().any(|from| is_open(*from))
            && from
                .iter()
                .any(|from| newest(*from) == Some(Some(Answer::Expired)));
        let held = never || unanswered || world.waits(at, None);
        let (id, of) = &shown[at];
        prop_assert_eq!(*id, world.accounts[at].account.id);
        let fits = match of {
            Use::Takes => true,
            Use::Asked(question) => !held && question.move_to == Some(*id),
            Use::Behind => !held && !takes.is_empty(),
            Use::Held => held || takes.is_empty(),
            Use::Skipped { .. } | Use::UsedUp(_) => false,
        };
        prop_assert!(
            fits,
            "{at} is shown as {of:?}, held: {held}, takes: {takes:?}"
        );
    }
    let chosen = match &choice {
        Choice::Use(chosen) => Some(chosen),
        Choice::Ask { meanwhile, .. } => meanwhile.as_ref(),
        Choice::Hold { .. } | Choice::Stop { .. } | Choice::Nowhere { .. } => None,
    };
    if let Some(chosen) = chosen {
        let on = world.place(chosen.account);
        let one = &world.accounts[on];
        prop_assert!(has_room(one, world.using.rotate_at, now), "no room on {on}");
        prop_assert!(world.may(on, None), "nobody agreed to a start on {on}");
        // The property of the ticket: no earlier account has headroom and may be used. An API account
        // may not while the person is asked, though the question is only about to be raised.
        let asks = matches!(choice, Choice::Ask { .. });
        for earlier in all.clone().filter(|at| priority && *at < on) {
            let may = world.may(earlier, None) && !(asks && paid(earlier));
            prop_assert!(!(world.open(earlier) && may));
        }
        // One that only has room is taken before the first with headroom, and never after it, but for
        // those that `never` rules out.
        for earlier in all
            .clone()
            .filter(|at| priority && *at < on && !world.open(on))
        {
            let provider = &world.accounts[earlier].account.provider;
            let never = world.using.between(provider) == BetweenSubscriptions::Never;
            prop_assert!(!world.open(earlier) || never);
        }
        // And none before it waits by the person's word.
        if let Choice::Use(_) = choice {
            for earlier in all.clone().filter(|at| priority && *at < on) {
                prop_assert!(!(world.open(earlier) && world.waits(earlier, None)));
            }
        }
        // Each account that was passed over is named, and by priority those are all before it.
        let passed: Vec<usize> = chosen
            .passed
            .iter()
            .map(|one| world.place(one.account))
            .collect();
        prop_assert!(!passed.contains(&on));
        if priority {
            prop_assert_eq!(passed, (0..on).collect::<Vec<_>>());
        }
    }
    match &choice {
        Choice::Use(_) => {}
        Choice::Ask {
            question,
            raise,
            meanwhile,
            ..
        } => {
            asks_as_the_page_says(world, question, *raise, None)?;
            if let Some(chosen) = meanwhile {
                prop_assert!(!paid(world.place(chosen.account)), "paid while asked");
            } else {
                let free = all
                    .clone()
                    .find(|at| !paid(*at) && world.open(*at) && world.may(*at, None));
                prop_assert_eq!(free, None);
            }
        }
        Choice::Stop { .. } => {
            // Only on a standing word to stop about an account of this work, and past none that it waits by.
            let said = |answer: Option<Answer>| {
                all.clone().any(|at| {
                    let one = &world.accounts[at];
                    let about = world.about(at);
                    one.profiled && one.allowed && about.iter().any(|asked| asked.answer == answer)
                })
            };
            prop_assert!(said(Some(Answer::Stop)), "nobody said to stop");
            prop_assert!(!said(None), "its own question is open");
            prop_assert!(!said(Some(Answer::Wait)), "the person said to wait");
            // And it has no account that only the answers about a whole order would keep from it.
            let mut without = world.clone();
            without
                .asked
                .retain(|asked| asked.question.move_to.is_some());
            prop_assert_eq!(without.starts_on(), None);
        }
        Choice::Hold { until, .. } => {
            // Held for want of an account, or by the answer to wait.
            let waits = all
                .clone()
                .any(|at| world.open(at) && world.waits(at, None));
            let free = all
                .clone()
                .find(|at| world.open(*at) && world.may(*at, None));
            prop_assert!(waits || free.is_none(), "{free:?} is free");
            prop_assert!(until.is_none_or(|until| until > now));
            // Where nobody answered, that holds nothing but what is paid for: without it the work is paid for, or
            // stands still as well.
            let mut without = world.clone();
            let word = |asked: &Asked| asked.answer != Some(Answer::Expired);
            without.asked.retain(word);
            match without.choose() {
                Choice::Use(chosen) => prop_assert!(paid(world.place(chosen.account))),
                Choice::Ask { question, .. } => prop_assert_eq!(question.move_to, None),
                _ => {}
            }
        }
        Choice::Nowhere { .. } => {
            prop_assert!(!all.clone().any(|at| world.open(at)));
        }
    }
    let until = match choice {
        Choice::Hold { until, .. } => until,
        Choice::Nowhere { .. } => None,
        // Who said to stop waits for nothing, so the answer names no end.
        _ => return Ok(()),
    };
    let mut later = world.clone();
    for hours in 0..=48 {
        later.clock = SimulatedClock::new(hour(hours));
        if hour(hours) <= now {
            continue;
        }
        let holds = matches!(
            later.choose(),
            Choice::Hold { .. } | Choice::Stop { .. } | Choice::Nowhere { .. }
        );
        let before = until.is_none_or(|until| hour(hours) < until);
        prop_assert!(
            !before || holds,
            "it ends at hour {hours}, before {until:?}"
        );
        prop_assert!(until != Some(hour(hours)) || !holds, "it holds on");
    }
    Ok(())
}

/// Holds one answer about a running agent to the model.
fn moves_as_the_page_says(world: &World, on: usize) -> Result<(), TestCaseError> {
    let now = world.clock.now();
    let id = world.accounts[on].account.id;
    let own = &world.accounts[on].windows;
    let full = own.iter().any(|window| {
        window.resets_at.is_none_or(|reset| reset > now) && window.used >= world.using.rotate_at
    });
    let moves = world.asks(|order, now| moving(order, id, now));
    prop_assert_eq!(moves == Moving::Stay, !full, "{:?}", moves);
    match moves {
        Moving::Stay => {}
        Moving::Go { to, resets_at } => {
            let to = world.place(to.account);
            prop_assert!(to != on && world.open(to));
            prop_assert!(world.may(to, Some(on)), "nobody agreed to {on} to {to}");
            // The reset that it names is one of a window of its own account, and has not come.
            prop_assert!(own.iter().any(|window| window.resets_at == resets_at));
            prop_assert!(resets_at.is_none_or(|reset| reset > now));
        }
        Moving::Ask {
            question, raise, ..
        } => asks_as_the_page_says(world, &question, raise, Some(on))?,
        Moving::Hold { until, .. } => {
            let mut later = world.clone();
            for hours in (0..=48).filter(|hours| hour(*hours) > now) {
                later.clock = SimulatedClock::new(hour(hours));
                let moves = later.asks(|order, now| moving(order, id, now));
                let holds = matches!(moves, Moving::Hold { .. });
                let before = until.is_none_or(|until| hour(hours) < until);
                prop_assert!(
                    !before || holds,
                    "it ends at hour {hours}, before {until:?}"
                );
                prop_assert!(until != Some(hour(hours)) || !holds, "it holds on");
            }
            let others = || (0..world.accounts.len()).filter(|at| *at != on && world.open(*at));
            let waits = others().any(|at| world.waits(at, Some(on)));
            let free = others().find(|at| world.may(*at, Some(on)));
            prop_assert!(waits || free.is_none(), "{free:?} is free");
        }
    }
    Ok(())
}

proptest! {
    // A fault here needs several accounts, readings and answers at once, so it runs more cases than
    // most.
    #![proptest_config(Config { cases: 4096, ..hive_core::strategy::config() })]

    /// For any order and any sequence of observed limits and answers.
    #[test]
    fn no_choice_leaves_the_rules_of_the_page(
        accounts in some_accounts(),
        using in some_using(),
        steps in some_steps(),
    ) {
        let mut world = World { using, accounts, asked: Vec::new(), clock: SimulatedClock::new(start()) };
        for (hours, read, windows, answer, narrow) in steps {
            world.clock.advance(Duration::from_millis(hours * HOUR).expect("a duration"));
            let read = read % world.accounts.len();
            world.accounts[read].windows = windows;
            held_to_the_page(&world)?;
            the_router_gets_the_choice(&world)?;
            // A new session asks, now and then one of a project that may use an account less, and then
            // an agent on each account.
            let mut asking = world.clone();
            if let Some(one) = narrow.and_then(|at| asking.accounts.get_mut(at)) {
                one.allowed = false;
            }
            if let Choice::Ask { question, raise: true, .. } = asking.choose() {
                world.asked.push(Asked { question, answer: None });
                held_to_the_page(&world)?;
            }
            for on in 0..world.accounts.len() {
                moves_as_the_page_says(&world, on)?;
                let id = world.accounts[on].account.id;
                let moves = world.asks(|order, now| moving(order, id, now));
                if let Moving::Ask { question, raise: true, .. } = moves {
                    world.asked.push(Asked { question, answer: None });
                }
            }
            if let Some(open) = world.asked.iter_mut().find(|asked| asked.answer.is_none()) {
                // Each question takes its own two answers.
                open.answer = match (answer, open.question.move_to) {
                    (Some(Answer::Continue), None) => Some(Answer::Stop),
                    (Some(Answer::Stop), Some(_)) => Some(Answer::Wait),
                    (answer, _) => answer,
                };
            }
            held_to_the_page(&world)?;
            the_router_gets_the_choice(&world)?;
            for on in 0..world.accounts.len() {
                moves_as_the_page_says(&world, on)?;
            }
        }
    }
}
