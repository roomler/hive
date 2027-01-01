//! A launch and the order of the person's accounts (the module doc of `placing/launch.rs`, The accounts): whole
//! launches over the route of the API, with two subscriptions of one provider in the list.

use hive_core::account::{Account, AccountFields, AccountKind, Limit, LimitWindow, Share};
use hive_core::event::account::SkipSet;
use hive_core::id::AccountId;
use hive_core::needs::NeedsYouId;
use hive_core::placement::AccountSource;
use hive_registry::kinds::accounts::{BetweenSubscriptions, Strategy, Using};

use super::*;
use crate::accounts::launch::OfFile;

/// How long after a reading the window of a test resets.
const RESETS_IN: u64 = 3_600_000;

/// The accounts file of the test, whose profiles `studio` and `second` name.
fn file(second: &str) -> String {
    let one = |n: u8, name: &str, folder: &str| {
        format!(
            "[[account]]\nid = \"{}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"{folder}\"\n\n",
            account_id(n)
        )
    };
    one(11, "studio", "~/.claude-studio") + &one(12, "second", second)
}

/// What the daemon reads of an accounts file with this `text`.
fn read(text: &str) -> OfFile {
    let home = hive_testkit::runner::home::Home::new("accounts-read").expect("a home of the test");
    std::fs::write(home.folder().join("accounts.toml"), text).expect("the file");
    let root = hive_registry::file::Root::Home(home.folder().to_owned());
    let snapshot = hive_registry::registry::load(&hive_registry::kinds::every(), &[root], &Disk);
    let harness = hive_claude::adapter::harness();
    let person = Some(Path::new("/home/someone"));
    OfFile::read(&snapshot, &harness, person, &|_| None)
}

/// What looks before a launch and finds a folder in the place of the accounts file.
struct FolderInstead;

/// What it says of it.
const INSTEAD: &str = "a folder stands in the place of the accounts file";

impl Looks for FolderInstead {
    fn looks(&self, workspace: WorkspaceId, _: Option<Tier>, _: Option<OtherFiles>) -> Looked {
        Looked {
            instead: Some(INSTEAD.to_owned()),
            ..Looked::nothing_in(workspace)
        }
    }

    fn is_of_now(&self, _: &Looked) -> bool {
        true
    }
}

/// What looks before a launch and finds that no session can start on the first account.
struct FirstCannot;

/// Why it cannot, behind the name of the account.
const CANNOT: &str = "has a profile that Hive did not set up";

impl Looks for FirstCannot {
    fn looks(&self, workspace: WorkspaceId, _: Option<Tier>, _: Option<OtherFiles>) -> Looked {
        Looked {
            cannot: std::collections::BTreeMap::from([(account_id(11), CANNOT.to_owned())]),
            ..Looked::nothing_in(workspace)
        }
    }

    fn is_of_now(&self, _: &Looked) -> bool {
        true
    }
}

impl Hive {
    /// A hub whose person lists two subscriptions, the second in the folder `second`, with this rule between them.
    fn ordered(name: &str, level: Level, second: &str, between: BetweenSubscriptions) -> Self {
        let using = Using {
            between,
            ..Using::default()
        };
        Self::used_by(name, level, second, using)
    }

    /// The same, with these rules for using them.
    fn used_by(name: &str, level: Level, second: &str, using: Using) -> Self {
        Self::in_home(Homely::new(name), level, second, using)
    }

    /// The same, over this home.
    fn in_home(home: Homely, level: Level, second: &str, using: Using) -> Self {
        let mut hive = Self::over(home, Some(level));
        let listed = |n: u8, name: &str| {
            let account = Account::new(AccountFields {
                id: account_id(n),
                name: name.parse().expect("a name"),
                provider: "anthropic".parse().expect("a provider"),
                kind: AccountKind::Subscription,
                fingerprint: None,
                tags: Vec::new(),
            });
            account.expect("an account of a test")
        };
        let world = World {
            accounts: vec![listed(11, "studio"), listed(12, "second")],
            ..(*hive.played.hubbed.hub.world).clone()
        };
        let of_accounts = read(&file(second));
        assert_eq!(of_accounts.does_not_load(), None);
        let prices = hive.played.home.prices();
        let hub = &mut hive.played.hubbed.hub;
        hub.define(world, Some(prices));
        hub.define_using(using);
        hub.define_accounts(of_accounts);
        hive
    }

    /// The harness reads the five hours of the first account: `percent` of them used.
    fn uses(&mut self, n: u8, percent: u32) {
        self.resets_in(n, percent, RESETS_IN);
    }

    /// The same, where the window resets `millis` after now. It gives the event of the reading.
    fn resets_in(&mut self, n: u8, percent: u32, millis: u64) -> EventId {
        self.played
            .clock
            .advance(Duration::from_millis(1).expect("a moment"));
        let now = self.played.clock.now();
        let resets = Duration::from_millis(millis).expect("an hour");
        let limit = Limit {
            account: AccountRef::Listed {
                account: account_id(11),
            },
            window: LimitWindow::FiveHour {},
            used: Share::per_million(percent * 10_000).expect("a share"),
            resets_at: now.checked_add(resets),
        };
        let data = Data::AccountLimitObserved(limit);
        self.log_has(n, Source::StatusLine, None, data)
    }

    /// The person skips the account `account` until they take it back.
    fn skips(&mut self, n: u8, account: u8) -> EventId {
        self.played
            .clock
            .advance(Duration::from_millis(1).expect("a moment"));
        let person = self.played.hubbed.hub.installation.person;
        let data = Data::AccountSkipSet(SkipSet {
            account: account_id(account),
            skipped: true,
            until: None,
        });
        self.log_has(n, Source::Hive, Some(Actor::Person { person }), data)
    }

    /// The log gets an event of the installation at this time.
    fn log_has(&mut self, n: u8, source: Source, actor: Option<Actor>, data: Data) -> EventId {
        let now = self.played.clock.now();
        let event = Event::new(EventFields {
            id: EventId::new(now, [n; RANDOM_BYTES]),
            at: now,
            node: self.played.hubbed.hub.installation.node,
            source,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor,
            data,
        });
        let event = event.expect("an event of the installation");
        let text = serde_json::to_string(&event).expect("its text");
        let grown = self.played.hubbed.hub.grow(vec![text]);
        assert!(grown.is_ok(), "the store takes the event");
        event.id
    }

    /// The tick of the daemon, with the write that it asks for.
    fn ticks(&mut self) {
        let hub = &mut self.played.hubbed.hub;
        if let Some(waiting) = hub.fall_due() {
            let kept = waiting.kept_now();
            hub.fell_due(kept);
        }
    }

    /// The items that were withdrawn, each with its cause.
    fn gone(&self) -> Vec<(NeedsYouId, EventId)> {
        let events = self.played.events();
        let of = |event: &Event| match &event.data {
            Data::NeedsYouWithdrawn(gone) => Some((gone.item, gone.cause)),
            _ => None,
        };
        events.iter().filter_map(of).collect()
    }

    /// The person gives the first account a budget of `micros` a day.
    fn caps_the_first(&mut self, n: u8, micros: u64) {
        let data = Data::BudgetSet(budget::Set {
            budget: BudgetPlace::Account {
                account: AccountRef::Listed {
                    account: account_id(11),
                },
            },
            cap: Some(hive_core::cost::Money::from_micros(micros).expect("money")),
            unit: BudgetUnit::Money,
        });
        let person = self.played.hubbed.hub.installation.person;
        self.log_has(n, Source::Hive, Some(Actor::Person { person }), data);
    }

    /// The account of each launch that was placed.
    fn placed_on(&self) -> Vec<Option<AccountId>> {
        let of = |on: &Option<AccountRef>| match on {
            Some(AccountRef::Listed { account }) => Some(*account),
            _ => None,
        };
        lock(&self.on).iter().map(of).collect()
    }

    /// The items that the order raised.
    fn asked(&self) -> Vec<NeedsYouId> {
        let events = self.played.events();
        let of = |event: &Event| match &event.data {
            Data::NeedsYouRaised(item) if matches!(item.kind, NeedsYouKind::Limit { .. }) => {
                Some(item.id)
            }
            _ => None,
        };
        events.iter().filter_map(of).collect()
    }

    /// The event that raised the first item of the order.
    fn raised(&self) -> EventId {
        let events = self.played.events();
        let of = |event: &&Event| matches!(event.data, Data::NeedsYouRaised(_));
        events.iter().find(of).expect("an item was raised").id
    }

    /// The person answers `item` by its option at `choice`.
    fn answers(&mut self, item: NeedsYouId, choice: u32) {
        let token = self.played.hubbed.token.clone();
        let path = format!("/v1/inbox/{item}/answer");
        let id = EventId::new(at(0), [0x60; RANDOM_BYTES]).to_string();
        let headers = [("Hive-Command", id.as_str())];
        let body = json!({ "choice": choice }).to_string();
        let answer = (self.played.hubbed).ask("POST", &path, &token, &headers, body.as_bytes());
        assert_eq!(answer.status, 202, "{answer:?}");
    }
}

/// No launch leaves a subscription that is used up for another one of its provider without the answer of the
/// person: each is refused before it, by the command alone and by a second one behind it, the log holds one
/// question and no decision for the second account, and nothing is launched. The yes lets the next one go there,
/// and the answer to wait none. After the reset the first account takes them again.
#[test]
fn a_launch_leaves_no_subscription_for_another_one_without_the_answer_of_the_person() {
    let (first, second) = (Some(account_id(11)), Some(account_id(12)));
    for (level, choice) in [
        (Level::Shadow, 0),
        (Level::Advise, 0),
        (Level::Enforce, 0),
        (Level::Shadow, 1),
        (Level::Enforce, 1),
    ] {
        let case = format!("{level:?}, the option {choice}");
        let ask = BetweenSubscriptions::Ask;
        let mut hive = Hive::ordered("launch-order", level, "~/.claude-second", ask);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        assert_eq!(hive.placed_on(), [first], "{case}");

        hive.uses(0x51, 98);
        for _ in 0..2 {
            let (status, text) = hive.launches(None);
            assert_eq!(status, 422, "{case}: {text}");
            for says in [
                "the account studio is used up until",
                "without your yes",
                "hive inbox",
                "accounts.toml",
            ] {
                assert!(text.contains(says), "{case}: {says}: {text}");
            }
            assert_eq!(hive.placed_on(), [first], "{case}");
            assert_eq!(hive.launched().len(), 1, "{case}");
            assert_eq!(hive.asked().len(), 1, "one question, {case}");
        }

        let item = hive.asked()[0];
        hive.answers(item, choice);
        let (status, text) = hive.launches(None);
        let goes = if choice == 0 {
            assert_eq!(status, 202, "{case}: {text}");
            vec![first, second]
        } else {
            assert_eq!(status, 422, "{case}: {text}");
            vec![first]
        };
        assert_eq!(hive.placed_on(), goes, "{case}");

        let past = Duration::from_millis(RESETS_IN + 60_000).expect("a duration");
        hive.played.clock.advance(past);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{case}: {text}");
        assert_eq!(hive.placed_on().last(), Some(&first), "{case}");
        assert_eq!(hive.asked().len(), 1, "{case}");
    }
}

/// What takes the reason of a question of the order away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    /// The person skips the account that it would move to.
    Skip,
    /// The window began anew before its reset.
    Reading,
    /// The person wrote `auto` into the accounts file.
    File,
}

/// A question of the order goes once it asks nothing any more: the tick closes it, by the skip of the account that it
/// would move to, by a reading that says that the window began anew, and by the rule that the person wrote into their
/// file, of which no event says anything. The next step is asked about again where the rule is to ask, and no answer to
/// the one that went moves any work.
#[test]
fn a_question_of_the_order_that_asks_nothing_any_more_goes() {
    for by in [Goes::Skip, Goes::Reading, Goes::File] {
        let case = format!("{by:?}");
        let ask = BetweenSubscriptions::Ask;
        let mut hive = Hive::ordered("launch-over", Level::Enforce, "~/.claude", ask);
        hive.uses(0x51, 98);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{case}: {text}");
        let item = hive.asked()[0];
        hive.ticks();
        assert_eq!(hive.gone(), [], "{case}: it still asks");

        // A reading ends no question in its first five minutes.
        let later = Duration::from_millis(360_000).expect("six minutes");
        hive.played.clock.advance(later);
        let cause = match by {
            Goes::Skip => hive.skips(0x52, 12),
            Goes::Reading => hive.resets_in(0x52, 98, 7 * RESETS_IN),
            Goes::File => {
                let between = BetweenSubscriptions::Auto;
                hive.played.hubbed.hub.define_using(Using {
                    between,
                    ..Using::default()
                });
                hive.raised()
            }
        };
        for _ in 0..2 {
            hive.ticks();
            assert_eq!(hive.gone(), [(item, cause)], "{case}: once, by its cause");
        }
        let (status, text) = hive.launches(None);
        let (goes, again) = match by {
            Goes::Skip => (422, 0),
            Goes::Reading => (422, 1),
            Goes::File => (202, 0),
        };
        assert_eq!(status, goes, "{case}: {text}");
        assert_eq!(hive.asked().len(), 1 + again, "{case}: {text}");
    }
}

/// Under `auto` the person gave the yes in the file, and under `never` no launch goes to the other subscription.
/// A list that names the default profile has no word of it in a refusal.
#[test]
fn a_launch_goes_by_the_rule_between_two_subscriptions_that_the_person_wrote() {
    let second = Some(account_id(12));
    let (auto, never) = (BetweenSubscriptions::Auto, BetweenSubscriptions::Never);
    let mut hive = Hive::ordered("launch-auto", Level::Enforce, "~/.claude", auto);
    hive.uses(0x51, 98);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{text}");
    assert_eq!(hive.placed_on(), [second]);
    assert_eq!(hive.asked(), []);

    let mut hive = Hive::ordered("launch-never", Level::Enforce, "~/.claude", never);
    hive.uses(0x51, 98);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 422, "{text}");
    assert!(text.contains("between_subscriptions is never"), "{text}");
    assert!(!text.contains("default profile"), "{text}");
    assert_eq!(hive.placed_on(), []);
}

/// The decision in the log says what chose the account: the order of the person, or under `most-headroom` the account
/// with the most left, which may stand anywhere in the order.
#[test]
fn the_decision_of_a_launch_says_which_strategy_chose_its_account() {
    let (first, second) = (Some(account_id(11)), Some(account_id(12)));
    for (strategy, on, source) in [
        (Strategy::Priority, first, AccountSource::Priority {}),
        (
            Strategy::MostHeadroom,
            second,
            AccountSource::MostHeadroom {},
        ),
    ] {
        let using = Using {
            strategy,
            ..Using::default()
        };
        let mut hive = Hive::used_by("launch-source", Level::Enforce, "~/.claude", using);
        hive.uses(0x51, 40);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{strategy:?}: {text}");
        assert_eq!(hive.placed_on(), [on], "{strategy:?}");
        let events = hive.played.events();
        let said = events.iter().rev().find_map(|event| match &event.data {
            Data::PlacementDecided(decided) => decided.placement.reason.account.clone(),
            _ => None,
        });
        assert_eq!(said, Some(source), "{strategy:?}");
    }
}

/// A budget is no yes to the other subscription. Where the budget of the first account leaves it out, a launch goes to
/// the second one of the provider with the yes of the person alone, in the file or to the one question that it raises,
/// and its answer says why it runs there. Without that yes it is refused in the words of the budget.
#[test]
fn a_budget_moves_no_launch_to_another_subscription_without_the_yes_of_the_person() {
    let second = Some(account_id(12));
    let (ask, auto) = (BetweenSubscriptions::Ask, BetweenSubscriptions::Auto);
    let never = BetweenSubscriptions::Never;
    for (level, between) in [
        (Level::Enforce, ask),
        (Level::Enforce, never),
        (Level::Enforce, auto),
        (Level::Advise, ask),
        (Level::Advise, never),
    ] {
        let case = format!("{level:?}, {between:?}");
        let mut hive = Hive::ordered("launch-budget", level, "~/.claude", between);
        hive.uses(0x51, 10);
        hive.caps_the_first(0x53, 0);
        if between == auto {
            let (status, text) = hive.launches(None);
            assert_eq!(status, 202, "{case}: {text}");
            assert_eq!(hive.placed_on(), [second], "{case}");
            assert_eq!(hive.asked(), [], "{case}");
            let (said, _) = hive.read();
            let why = "on the account second: the account studio is left out by its budget";
            assert!(said.contains(why), "{case}: {said}");
            continue;
        }
        for _ in 0..2 {
            let (status, text) = hive.launches(None);
            assert_eq!(status, 422, "{case}: {text}");
            let says = match between {
                BetweenSubscriptions::Never => "between_subscriptions is never",
                _ => "which its budget leaves out, without your yes",
            };
            for says in ["budget", says] {
                assert!(text.contains(says), "{case}: {says}: {text}");
            }
            let of_the_order = "no account of your list takes this session";
            assert!(!text.contains(of_the_order), "{case}: {text}");
            assert_eq!(hive.placed_on(), [], "{case}");
            let asked = usize::from(between == ask);
            assert_eq!(hive.asked().len(), asked, "one question at most, {case}");
        }
        if between == ask {
            let item = hive.asked()[0];
            hive.answers(item, 0);
            let (status, text) = hive.launches(None);
            assert_eq!(status, 202, "{case}: {text}");
            assert_eq!(hive.placed_on(), [second], "{case}");
            assert_eq!(hive.asked().len(), 1, "{case}");
        }
    }
}

/// In shadow no budget is asked, so nothing would keep a session to the budget of its account. A launch that the order puts
/// there is refused, as one under a budget of a project is, and nobody is asked about another account.
#[test]
fn in_shadow_no_launch_goes_on_an_account_with_a_budget() {
    let auto = BetweenSubscriptions::Auto;
    let mut hive = Hive::ordered("launch-budget-shadow", Level::Shadow, "~/.claude", auto);
    hive.caps_the_first(0x53, 1_000_000_000);
    let (status, text) = hive.launches(None);
    assert_eq!(status, 422, "{text}");
    assert!(text.contains("works in shadow"), "{text}");
    assert_eq!(hive.asked(), []);
    assert_eq!(hive.placed_on(), []);
}

/// The word of the person about a budget holds for its day, and the question is put once, also where a window of the account
/// fills meanwhile: no second item asks about the same step, and no launch goes past the answer to wait.
#[test]
fn a_question_about_a_budget_and_its_answer_hold_where_the_window_fills_too() {
    for level in [Level::Advise, Level::Enforce] {
        for waits in [false, true] {
            let case = format!("{level:?}, {waits}");
            let ask = BetweenSubscriptions::Ask;
            let mut hive = Hive::ordered("launch-budget-window", level, "~/.claude", ask);
            hive.uses(0x51, 10);
            hive.caps_the_first(0x53, 0);
            assert_eq!(hive.launches(None).0, 422, "{case}");
            let asked = hive.asked();
            assert_eq!(asked.len(), 1, "{case}");
            if waits {
                hive.answers(asked[0], 1);
            }
            hive.uses(0x55, 98);
            let (status, text) = hive.launches(None);
            assert_eq!(status, 422, "{case}: {text}");
            assert_eq!(hive.asked(), asked, "{case}");
            assert_eq!(hive.placed_on(), [], "{case}");
        }
    }
}

/// At `advise` a budget that leaves too little and is not reached lets the work go on there where no other account takes
/// it, so nobody is asked about leaving the account. At `enforce` the launch is refused, and the question is put.
#[test]
fn a_budget_that_is_not_reached_asks_nobody_at_advise() {
    for (level, status, on, asks) in [
        (Level::Advise, 202, Some(Some(account_id(11))), 0),
        (Level::Enforce, 422, None, 1),
    ] {
        let ask = BetweenSubscriptions::Ask;
        let mut hive = Hive::ordered("launch-budget-short", level, "~/.claude", ask);
        hive.caps_the_first(0x53, 1);
        let (got, text) = hive.launches(None);
        assert_eq!(got, status, "{level:?}: {text}");
        assert_eq!(hive.placed_on(), Vec::from_iter(on), "{level:?}");
        assert_eq!(hive.asked().len(), asks, "{level:?}");
    }
}

/// An account on which no session can start here is skipped, whatever the rule between two subscriptions says: nothing
/// is used up there, so nothing is asked. The answer of the launch names the account and says why.
#[test]
fn a_launch_skips_an_account_on_which_no_session_can_start_and_says_so() {
    for between in [BetweenSubscriptions::Ask, BetweenSubscriptions::Never] {
        let mut hive = Hive::ordered("launch-cannot", Level::Enforce, "~/.claude", between);
        hive.played.hubbed.hub.looked_at_by(Arc::new(FirstCannot));
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{between:?}: {text}");
        assert_eq!(hive.placed_on(), [Some(account_id(12))], "{between:?}");
        assert_eq!(hive.asked(), [], "{between:?}");
        let (said, _) = hive.read();
        let why = format!("the account studio {CANNOT}");
        assert!(said.contains(&why), "{between:?}: {said}");
    }
}

/// A file that does not load is not one that lists no account: no launch starts on the default profile for it, and the
/// refusal names the file and the command that says what is wrong with it. Once the file loads a launch goes.
#[test]
fn no_launch_starts_while_the_accounts_file_does_not_load() {
    let ask = BetweenSubscriptions::Ask;
    for level in [Level::Shadow, Level::Advise, Level::Enforce] {
        let mut hive = Hive::ordered("launch-unread", level, "~/.claude", ask);
        let broken = read(&format!("{}\nnonsense = = 1\n", file("~/.claude")));
        hive.played.hubbed.hub.define_accounts(broken);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{level:?}: {text}");
        for says in ["accounts.toml does not load", "hive check"] {
            assert!(text.contains(says), "{level:?}: {says}: {text}");
        }
        assert_eq!(hive.placed_on(), [], "{level:?}");
        let mended = read(&file("~/.claude"));
        hive.played.hubbed.hub.define_accounts(mended);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{level:?}: {text}");
        // So it is where a folder stands in its place, of which the registry says nothing.
        let mut hive = Hive::ordered("launch-instead", level, "~/.claude", ask);
        hive.played.hubbed.hub.define_accounts(OfFile::default());
        hive.played.hubbed.hub.looked_at_by(Arc::new(FolderInstead));
        let (status, text) = hive.launches(None);
        assert_eq!(status, 422, "{level:?}: {text}");
        assert!(text.contains(INSTEAD), "{level:?}: {text}");
        assert_eq!(hive.placed_on(), [], "{level:?}");
    }
    assert_eq!(read("").does_not_load(), None, "an empty list loads");
}

/// The order asks about no account that the project may not use, and nothing at all where the budget of the project
/// refuses the launch, whatever the one of the account says beside it, or its file does not read: no yes would let such
/// a launch go. Where the project keeps an account from the launch, the refusal names the file that does.
#[test]
fn a_launch_that_no_yes_would_let_go_raises_no_question() {
    let enforce = Level::Enforce;
    let unread = "[limits]\nbudget_per_day_usd = = 1\n";
    let of_project = "[limits]\nbudget_per_day_usd = 0.000001\n";
    for (level, limits, caps, says) in [
        (
            enforce,
            "[limits]\naccounts = [\"studio\"]\n",
            false,
            "the account second is none that the project may use",
        ),
        (
            enforce,
            "[limits]\naccounts = [\"tag:nobody\"]\n",
            false,
            "the account studio is none that the project may use",
        ),
        (enforce, of_project, false, "the budget of the day"),
        (enforce, of_project, true, "the budget of the day"),
        (enforce, unread, false, "project.toml"),
        (Level::Advise, unread, false, "project.toml"),
        (Level::Shadow, unread, false, "project.toml"),
    ] {
        let home = Homely::new("launch-no-question");
        home.limits(limits);
        let mut hive = Hive::in_home(home, level, "~/.claude", Using::default());
        if caps {
            hive.caps_the_first(0x53, 0);
        } else {
            hive.uses(0x51, 98);
        }
        let (status, text) = hive.launches(None);
        let case = format!("{level:?}, {limits}, {caps}");
        assert_eq!(status, 422, "{case}: {text}");
        assert!(text.contains(says), "{case}: {text}");
        let file = "The accounts of the project stand in ";
        let named = text.split_once(file).map(|(_, file)| file);
        let named = named.is_some_and(|file| file.contains("project.toml"));
        assert_eq!(named, limits.contains("accounts"), "{case}: {text}");
        assert_eq!(hive.asked(), [], "{case}");
        assert_eq!(hive.placed_on(), [], "{case}");
    }
}
