//! The order of the accounts from the person's file to the event that asks them (block B31): three
//! invented accounts of a home of the test, the readings of their windows in a store, the questions
//! and the answers as events, and a simulated week. Nothing here calls a model or reads a login: a
//! reading is an event, as the status line of a harness gives it.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use hive::accounts::command::{Asks, Job, Work, set, skip};
use hive::accounts::file::{self, Unwritten};
use hive::accounts::known::{Known, Look, ReadsOfLook, over};
use hive::accounts::last::Lasts;
use hive::accounts::launch::{OfFile, OfOrder, UNLISTED, Unread};
use hive::accounts::raise::{closed, raised};
use hive::accounts::skips::Skips;
use hive::daemon::inbox::Around;
use hive::daemon::placing::launch::Listed as _;
use hive::daemon::served::{Decided as Done, OverStore};
use hive::enforce::launch::ByBudget;
use hive::setup::claude::files::{Files, Held, NotHeld, OsFiles, Rights};
use hive_api::contract::account_order::{OrderBody, SkipBody};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::views::AccountState;
use hive_api::server::problem;
use hive_core::account::{Account, Limit, LimitReading, LimitWindow, Share};
use hive_core::actor::Actor;
use hive_core::clock::{Clock as _, Draw, SeededEntropy, SimulatedClock};
use hive_core::event::account::{Reordered, SkipSet};
use hive_core::event::needs::{Answered, Expired};
use hive_core::event::placement::{Decided, Level};
use hive_core::event::session::StatusRead;
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProfileKey, ProjectId, RunId, SessionId,
};
use hive_core::name::{HarnessName, RunName};
use hive_core::needs::NeedsYouKind;
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, AccountSource};
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::due::{Due, due};
use hive_orch::inbox::item::State;
use hive_orch::inbox::record::Inbox;
use hive_registry::file::{Disk, Root};
use hive_registry::kinds::accounts::NotReordered;
use hive_registry::kinds::{accounts, every};
use hive_registry::registry::{Snapshot, load};
use hive_router::accounts::{Choice, Moving, choose, moving};
use hive_store::blobs::clean::Clean;
use hive_store::contract::suite::check_order_of_arrival;
use hive_store::contract::{
    Appended, Blobs as _, Claim, MemoryStore, Projection, Reads, Store as _, StoreError, StoreId,
    Stored, Writer, rebuild,
};
use hive_store::projections::limits::{self, Limits};
use hive_testkit::runner::home::Home;

const FIRST: &str = "019af463-8f9b-7001-8203-040506070801";
const SECOND: &str = "019af463-8f9b-7001-8203-040506070802";
const THIRD: &str = "019af463-8f9b-7001-8203-040506070804";
const PAID: &str = "019af463-8f9b-7001-8203-040506070803";
const NODE: &str = "019af463-8f9b-7005-8203-040506070809";
const PERSON: &str = "019af463-8f9b-7006-8203-040506070809";

/// A Monday, 08:00 UTC.
const MONDAY: i64 = 1_894_003_200_000;

fn account(id: &str) -> AccountId {
    id.parse().unwrap_or_else(|_| panic!("an account"))
}

/// The time `minutes` after the Monday of the tests.
fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix_millis(MONDAY + minutes * 60_000).unwrap_or_else(|_| panic!("a time"))
}

/// The time of an hour of a day of the week, the Monday being the day 0.
fn on(day: i64, hour: i64) -> i64 {
    day * 24 * 60 + (hour - 8) * 60
}

/// A home with the three accounts, a store, and a clock that the test moves by hand.
struct World {
    home: Home,
    snapshot: Snapshot,
    /// The account of each profile whose key a status may name.
    profiles: Vec<(ProfileKey, AccountRef)>,
    store: MemoryStore,
    clock: SimulatedClock,
    entropy: SeededEntropy,
    last: Option<EventId>,
    /// The texts of the events that the test wrote.
    log: Vec<String>,
}

/// The order for a launch on the node of the test, of an accounts file that loads.
fn ordered(known: Known, file: OfFile) -> OfOrder {
    OfOrder::new(known, file, node(), harness()).unwrap_or_else(|Unread(words)| panic!("{words}"))
}

/// An account that its own budget leaves out, until a minute of the test.
fn by_budget(id: &str, until: Option<i64>, reached: bool) -> ByBudget {
    ByBudget {
        account: account(id),
        until: until.map(at),
        reached,
    }
}

impl World {
    /// The accounts in the order of the person, with `rules` under `[use]`.
    fn new(word: &str, rules: &str) -> Self {
        let home = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let one = |id: &str, name: &str, kind: &str| {
            format!(
                "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"{kind}\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.{name}\"\n\n"
            )
        };
        let text = format!(
            "order = [\"first-max\", \"second-max\", \"metered\"]\n\n[use]\n{rules}\n\n{}{}{}",
            one(PAID, "metered", "api"),
            one(SECOND, "second-max", "subscription"),
            one(FIRST, "first-max", "subscription"),
        );
        std::fs::write(home.folder().join("accounts.toml"), text)
            .unwrap_or_else(|error| panic!("{error}"));
        let snapshot = load(&every(), &[Root::Home(home.folder().to_owned())], &Disk);
        assert_eq!(snapshot.problems(), []);
        Self {
            home,
            snapshot,
            profiles: Vec::new(),
            store: MemoryStore::new(StoreId::new(Draw::given(at(0), [5; 10]))),
            clock: SimulatedClock::new(at(0)),
            entropy: SeededEntropy::new(31),
            last: None,
            log: Vec::new(),
        }
    }

    /// A third subscription stands in the order, of this provider, before the account that is paid for or behind it.
    fn joins(&mut self, provider: &str, behind: bool) {
        let entry = self.entry("second-max");
        let of = |from: &str, to: &str, entry: String| {
            assert!(entry.contains(from), "{from}");
            entry.replace(from, to)
        };
        let entry = of(SECOND, THIRD, entry);
        let entry = of("second-max", "third-max", entry);
        let entry = of("\"anthropic\"", &format!("\"{provider}\""), entry);
        let order = if behind {
            "\"metered\", \"third-max\"]"
        } else {
            "\"third-max\", \"metered\"]"
        };
        let first = format!("[[account]]\nid = \"{PAID}\"");
        let with = format!("[[account]]{entry}{first}");
        self.edits(&[("\"metered\"]", order), (&first, &with)]);
    }

    /// Another account stands in the file in the place of the one with this id and name.
    fn replaces(&mut self, id: &str, name: &str) {
        self.edits(&[(id, THIRD), (name, "third-max")]);
    }

    /// The entry of an account in the file.
    fn entry(&self, name: &str) -> String {
        let file = self.home.folder().join("accounts.toml");
        let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
        let mut entries = text.split("[[account]]").skip(1);
        let entry = entries.find(|entry| entry.contains(&format!("name = \"{name}\"")));
        entry.unwrap_or_else(|| panic!("{name}")).to_owned()
    }

    /// The person takes an account out of the file.
    fn drops(&mut self, name: &str) {
        let entry = format!("[[account]]{}", self.entry(name));
        self.edits(&[(&entry, ""), (&format!("\"{name}\", "), "")]);
    }

    /// The person writes other words into the entry of an account.
    fn turns(&mut self, name: &str, from: &str, to: &str) {
        let entry = self.entry(name);
        assert!(entry.contains(from), "{from}");
        self.edits(&[(&entry, &entry.replace(from, to))]);
    }

    /// The person writes other words into the file, each in every place of the ones before.
    fn edits(&mut self, changes: &[(&str, &str)]) {
        self.rewrites(&|text| {
            changes.iter().fold(text.to_owned(), |text, (from, to)| {
                assert!(text.contains(from), "{from}");
                text.replace(from, to)
            })
        });
    }

    /// The person writes the accounts file anew, and it is read again.
    fn rewrites(&mut self, change: &dyn Fn(&str) -> String) {
        let file = self.home.folder().join("accounts.toml");
        let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
        let text = change(&text);
        std::fs::write(&file, text).unwrap_or_else(|error| panic!("{error}"));
        let root = Root::Home(self.home.folder().to_owned());
        self.snapshot = load(&every(), &[root], &Disk);
        assert_eq!(self.snapshot.problems(), []);
    }

    /// Moves the clock to a time.
    fn now(&mut self, minutes: i64) -> &mut Self {
        self.clock = SimulatedClock::new(at(minutes));
        self
    }

    /// Writes an event at the time of the clock.
    fn writes(&mut self, source: Source, actor: Option<Actor>, data: Data) {
        let draw = hive_core::clock::draw(&self.clock, &self.entropy);
        let event = Event::new(EventFields {
            id: draw.unwrap_or_else(|_| panic!("entropy")).id(EventId::new),
            at: self.clock.now(),
            node: node(),
            source,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor,
            data,
        });
        self.keeps(&event.unwrap_or_else(|error| panic!("{error}")));
    }

    fn keeps(&mut self, event: &Event) {
        let text = serde_json::to_string(event).unwrap_or_else(|error| panic!("{error}"));
        self.log.push(text.clone());
        let taken = self.store.append(vec![text]);
        let taken = taken.unwrap_or_else(|error| panic!("{error}"));
        assert!(matches!(taken[..], [Appended::New { .. }]), "{taken:?}");
        self.last = Some(event.id);
    }

    /// A harness reads a window of an account: `percent` of it used, and its reset.
    fn reads(&mut self, of: &str, window: LimitWindow, percent: u32, resets: i64) {
        self.says(of, window, percent, Some(resets));
    }

    /// The same, where the harness may name no reset.
    fn says(&mut self, of: &str, window: LimitWindow, percent: u32, resets: Option<i64>) {
        self.observes(Source::StatusLine, of, window, percent, resets);
    }

    /// The same, from another source.
    fn observes(
        &mut self,
        source: Source,
        of: &str,
        window: LimitWindow,
        percent: u32,
        resets: Option<i64>,
    ) {
        let limit = Limit {
            account: AccountRef::Listed {
                account: account(of),
            },
            window,
            used: Share::per_million(percent * 10_000).unwrap_or_else(|_| panic!("a share")),
            resets_at: resets.map(at),
        };
        self.writes(source, None, Data::AccountLimitObserved(limit));
    }

    /// The status of a session on the first account says how much of the five hours is used, and its reset
    /// where it names one.
    fn status(&mut self, session: u32, percent: u32, resets: Option<i64>) {
        let harness: HarnessName = "claude-code"
            .parse()
            .unwrap_or_else(|_| panic!("a harness"));
        let folder = Folder::new("/kept").unwrap_or_else(|_| panic!("a folder"));
        let key = ProfileKey::derive(node(), &harness, &folder);
        let of = AccountRef::Listed {
            account: account(FIRST),
        };
        self.profiles = vec![(key.clone(), of)];
        let id = |part: u32| format!("019af463-8f9b-7{part:03x}-8203-040506070809");
        let session: SessionId =
            (id(0x100 + session).parse()).unwrap_or_else(|_| panic!("a session"));
        let run: RunId = id(9).parse().unwrap_or_else(|_| panic!("a run"));
        let agent: AgentId = id(10).parse().unwrap_or_else(|_| panic!("an agent"));
        let read = LimitReading {
            window: FIVE,
            used: Share::per_million(percent * 10_000).unwrap_or_else(|_| panic!("a share")),
            resets_at: resets.map(at),
        };
        let draw = hive_core::clock::draw(&self.clock, &self.entropy);
        let event = Event::new(EventFields {
            id: draw.unwrap_or_else(|_| panic!("entropy")).id(EventId::new),
            at: self.clock.now(),
            node: node(),
            source: Source::StatusLine,
            run: Some(run),
            agent: Some(agent),
            session: Some(session),
            turn: None,
            actor: None,
            data: Data::SessionStatusRead(StatusRead {
                harness_version: None,
                model: None,
                effort: None,
                harness_cost: None,
                context: None,
                context_window: None,
                limits: vec![read],
                cache: None,
                profile: Some(key),
            }),
        });
        self.keeps(&event.unwrap_or_else(|error| panic!("{error}")));
    }

    /// The items whose deadline came expire, as the daemon has them do.
    fn expires(&mut self) -> usize {
        let gone = due(&self.inbox(), self.clock.now());
        for one in &gone {
            if let Due::Expire { item } = one {
                let expired = Expired { item: *item };
                self.writes(Source::Hive, None, Data::NeedsYouExpired(expired));
            }
        }
        gone.len()
    }

    /// The minute of the deadline of an item.
    fn expires_at(&self, item: usize) -> i64 {
        let deadline = self.inbox().entries()[item].raised.deadline;
        let deadline = deadline.unwrap_or_else(|| panic!("a deadline"));
        (deadline.unix_millis() - MONDAY) / 60_000
    }

    /// The id of the event that was written last.
    fn last(&self) -> EventId {
        self.last.unwrap_or_else(|| panic!("an event"))
    }

    /// What one look finds at the time of the clock.
    fn looks<T>(&self, find: impl FnOnce(&Look<'_>, &Inbox) -> T) -> T {
        let read = self.projected::<Limits>();
        let file = accounts::of(&self.snapshot).unwrap_or_else(|| panic!("the file"));
        let list = accounts::accounts(&self.snapshot);
        let listed = limits::Known {
            accounts: &list,
            profiles: &self.profiles,
        };
        let skips = self.projected::<Skips>();
        let look = Look::new(self.clock.now(), &file.using, listed, &read, &skips);
        find(&look, &self.inbox())
    }

    fn inbox(&self) -> Inbox {
        let mut inbox = Inbox::new();
        rebuild(&mut inbox, &self.store.reader()).unwrap_or_else(|error| panic!("{error}"));
        inbox
    }

    /// A projection of the log.
    fn projected<P: Projection + Default>(&self) -> P {
        let mut projection = P::default();
        rebuild(&mut projection, &self.store.reader()).unwrap_or_else(|error| panic!("{error}"));
        projection
    }

    /// The person leaves an account out until a time, or takes that back.
    fn skips(&mut self, of: &str, skipped: bool, until: Option<i64>) {
        let set = SkipSet {
            account: account(of),
            skipped,
            until: until.map(at),
        };
        self.writes(Source::Hive, Some(person()), Data::AccountSkipSet(set));
    }

    /// The router places a session on an account.
    fn decides(&mut self, of: &str, minutes: i64, session: SessionId) {
        self.now(minutes);
        let text = DECIDED.replace("ACCOUNT", of).replace("ID", NODE);
        let data: Decided = serde_json::from_str(&text).unwrap_or_else(|why| panic!("{why}"));
        let draw = hive_core::clock::draw(&self.clock, &self.entropy);
        let event = Event::new(EventFields {
            id: draw.unwrap_or_else(|_| panic!("entropy")).id(EventId::new),
            at: self.clock.now(),
            node: node(),
            source: Source::Hive,
            run: Some(NODE.parse().unwrap_or_else(|_| panic!("a run"))),
            agent: Some(NODE.parse().unwrap_or_else(|_| panic!("an agent"))),
            session: Some(session),
            turn: None,
            actor: None,
            data: Data::PlacementDecided(data),
        });
        self.keeps(&event.unwrap_or_else(|error| panic!("{error}")));
    }

    /// What the list of the accounts says of each now, where a session runs on those of `live`.
    fn states(&self, live: &[&str]) -> Vec<AccountState> {
        let runs = |id| live.iter().any(|one| account(one) == id);
        let states = self.known().states(&runs, self.clock.now());
        let listed: Vec<AccountId> = states.iter().map(|(id, _)| *id).collect();
        assert_eq!(listed, [account(FIRST), account(SECOND), account(PAID)]);
        states.into_iter().map(|(_, state)| state).collect()
    }

    /// What is known now, and what the order says of it.
    fn asks<T>(&self, ask: impl FnOnce(&hive_router::accounts::Order<'_>, Timestamp) -> T) -> T {
        self.asked_by(&|_| true, ask)
    }

    /// The same for work of which the accounts that `profiled` names have a profile.
    fn asked_by<T>(
        &self,
        profiled: &dyn Fn(AccountId) -> bool,
        ask: impl FnOnce(&hive_router::accounts::Order<'_>, Timestamp) -> T,
    ) -> T {
        let now = self.clock.now();
        self.known()
            .order(profiled, &|_| true, |order| ask(order, now))
    }

    /// The order for a launch on the node of the test.
    fn of_launch(&self) -> OfOrder {
        let file = accounts::of(&self.snapshot).unwrap_or_else(|| panic!("the file"));
        let person = Path::new(PERSONS);
        let file = OfFile::of(file, &harness(), Some(person), &|_| None);
        ordered(self.known(), file)
    }

    /// The accounts on which a launch may start now, in the order in which the router takes them, where the
    /// project may use those of `allowed`.
    fn may_start_on(&self, allowed: &[&str]) -> Vec<AccountId> {
        let now = self.clock.now();
        let may = |one: &Account| allowed.iter().any(|id| account(id) == one.id);
        let states = self.of_launch().states(now, &may);
        assert_eq!(
            states.len(),
            3,
            "each account of the order stands there once"
        );
        (states.iter())
            .filter(|state| state.headroom.left_at(now) && !state.profiles.is_empty())
            .map(|state| state.account)
            .collect()
    }

    fn known(&self) -> Known {
        self.looks(Known::at)
    }

    /// Starts a session, as the daemon does: the question is raised where the order asks one, and the
    /// answer is the account on which the session starts, where one does.
    fn starts(&mut self) -> Option<AccountId> {
        match self.asks(choose) {
            Choice::Use(chosen) => Some(chosen.account),
            Choice::Ask {
                question,
                raise,
                meanwhile,
                ..
            } => {
                if raise {
                    self.raises(&question);
                }
                let on = meanwhile.map(|chosen| chosen.account);
                assert_ne!(
                    on,
                    Some(account(PAID)),
                    "paid for while the person is asked"
                );
                on
            }
            Choice::Hold { .. } | Choice::Stop { .. } | Choice::Nowhere { .. } => None,
        }
    }

    /// Closes the items that ask nothing any more, and says how many there were.
    fn withdraws(&mut self) -> usize {
        let gone = self.looks(over);
        for over in &gone {
            let around = Around {
                node: node(),
                clock: &self.clock,
                entropy: &self.entropy,
                sanitizer: &Clean,
            };
            let event = closed(*over, &around);
            self.keeps(&event.unwrap_or_else(|error| panic!("{error}")));
        }
        gone.len()
    }

    fn raises(&mut self, question: &hive_router::accounts::Question) {
        let list = accounts::accounts(&self.snapshot);
        let item = question.item(&|id| {
            let of = list.iter().find(|account| account.id == id);
            of.map_or_else(String::new, |account| account.name.to_string())
        });
        let around = Around {
            node: node(),
            clock: &self.clock,
            entropy: &self.entropy,
            sanitizer: &Clean,
        };
        let event = raised(item, &mut self.store, &around);
        self.keeps(&event.unwrap_or_else(|error| panic!("{error}")));
    }

    /// The person answers the one item that waits, by its option at this place or in their own words.
    fn answers(&mut self, choice: Option<u32>) {
        let waiting = self.inbox().waiting();
        let [item] = &waiting[..] else {
            panic!("one item waits: {waiting:?}");
        };
        let words = choice.is_none().then(|| item.raised.question.clone());
        let answered = Answered::new(item.raised.id, choice, words);
        let answered = Data::NeedsYouAnswered(answered);
        self.writes(Source::Hive, Some(person()), answered);
    }

    /// A standing rule of the installation answers the one item that waits, by its option at this place.
    fn rules(&mut self, choice: Option<u32>) {
        let waiting = self.inbox().waiting();
        let [item] = &waiting[..] else {
            panic!("one item waits: {waiting:?}");
        };
        let rule = Actor::Rule {
            rule: "takes-it".parse().unwrap_or_else(|_| panic!("a rule")),
            project: None,
        };
        let answered = Answered::new(item.raised.id, choice, None);
        self.writes(Source::Hive, Some(rule), Data::NeedsYouAnswered(answered));
    }

    /// The event that took the cause of a withdrawn item away.
    fn cause(&self, item: usize) -> EventId {
        match self.inbox().entries()[item].state() {
            State::Withdrawn { cause, .. } => cause,
            state => panic!("{state:?}"),
        }
    }

    fn items(&self) -> usize {
        self.inbox().entries().len()
    }
}

fn person() -> Actor {
    let person: PersonId = PERSON.parse().unwrap_or_else(|_| panic!("a person"));
    Actor::Person { person }
}

fn node() -> NodeId {
    NODE.parse().unwrap_or_else(|_| panic!("a node"))
}

/// The folder of the person of a launch.
const PERSONS: &str = "/home/someone";

fn harness() -> HarnessName {
    ("claude-code".parse()).unwrap_or_else(|_| panic!("a harness"))
}

const FIVE: LimitWindow = LimitWindow::FiveHour {};
const WEEK: LimitWindow = LimitWindow::Weekly {};
/// A window that the harness named, whose length Hive does not know.
fn reported() -> LimitWindow {
    let name = ExternalId::from_reported("model-week");
    LimitWindow::Reported {
        name: name.unwrap_or_else(|_| panic!("a name")),
    }
}

const CONTINUE: Option<u32> = Some(0);
const WAIT: Option<u32> = Some(1);

/// The second line of the ticket: under `ask` a move raises one item and waits for its answer, under
/// `auto` it happens, and under `never` the other subscription is skipped.
#[test]
fn a_move_between_two_subscriptions_is_asked_done_or_skipped_as_the_person_set() {
    let used_up = |rules: &str| {
        let mut world = World::new("orders-rule", rules);
        world.reads(FIRST, FIVE, 97, 240);
        world.now(1);
        world
    };

    let mut asks = used_up("between_subscriptions = \"ask\"");
    assert_eq!(asks.starts(), None, "nothing moves before the answer");
    assert_eq!(asks.starts(), None);
    assert_eq!(asks.items(), 1, "the question is raised once");
    let entries = asks.inbox().entries();
    let listed = |id: &str| {
        Some(AccountRef::Listed {
            account: account(id),
        })
    };
    assert_eq!(
        entries[0].raised.kind,
        NeedsYouKind::Limit {
            used_up: listed(FIRST),
            move_to: listed(SECOND),
            window: Some(FIVE),
        }
    );
    assert_eq!(
        entries[0].raised.recommended, WAIT,
        "Hive recommends no move"
    );
    assert_eq!(entries[0].raised.deadline, Some(at(240)));
    let words = asks.store.get(&entries[0].raised.question);
    let words = String::from_utf8(words.unwrap_or_else(|error| panic!("{error}")));
    assert!(words.is_ok_and(|words| words.contains("Continue on second-max, or wait?")));
    let said = |body| {
        let words = asks
            .store
            .get(body)
            .unwrap_or_else(|error| panic!("{error}"));
        String::from_utf8(words).unwrap_or_else(|error| panic!("{error}"))
    };
    let options = &entries[0].raised.options;
    let options: Vec<_> = (options.iter())
        .map(|option| (said(&option.text), said(&option.then)))
        .collect();
    let [(goes, then), (waits, rests)] = &options[..] else {
        panic!("two options: {options:?}");
    };
    assert_eq!(goes, "continue on second-max");
    assert!(
        then.starts_with("New sessions start on second-max"),
        "{then}"
    );
    assert_eq!(waits, "wait");
    assert!(rests.starts_with("The work waits until"), "{rests}");
    asks.answers(CONTINUE);
    assert_eq!(asks.starts(), Some(account(SECOND)));

    let mut auto = used_up("between_subscriptions = \"auto\"");
    assert_eq!(auto.starts(), Some(account(SECOND)));
    assert_eq!(auto.items(), 0);

    let mut never = used_up("between_subscriptions = \"never\"");
    assert_eq!(
        never.starts(),
        Some(account(PAID)),
        "the next that is no such move"
    );
    assert_eq!(never.items(), 0);
}

/// A week of one person: each window asks anew, an answer holds for its own window alone, and the
/// longer window of the week outlives the resets of the shorter one.
#[test]
fn a_simulated_week_asks_once_for_each_window_and_returns_to_the_first_account() {
    let mut world = World::new("orders-week", "");
    // Monday: the first account fills. It takes new sessions while the question is open.
    world.reads(FIRST, FIVE, 60, on(0, 13));
    assert_eq!(world.starts(), Some(account(FIRST)));
    world.now(on(0, 11)).reads(FIRST, FIVE, 92, on(0, 13));
    assert_eq!(
        world.starts(),
        Some(account(FIRST)),
        "it is below rotate_at"
    );
    assert_eq!(world.items(), 1);
    world.now(on(0, 12)).answers(CONTINUE);
    assert_eq!(world.starts(), Some(account(SECOND)));
    // An agent moves on the same answer once its account is over rotate_at, and not before.
    let agent = |world: &World| world.asks(|order, now| moving(order, account(FIRST), now));
    assert_eq!(agent(&world), Moving::Stay);
    world.now(on(0, 12) + 5).reads(FIRST, FIVE, 97, on(0, 13));
    assert!(matches!(agent(&world), Moving::Go { to, .. } if to.account == account(SECOND)));
    // The window resets, and the work returns by itself.
    world.now(on(0, 13));
    assert_eq!(world.starts(), Some(account(FIRST)));
    assert_eq!(agent(&world), Moving::Stay);

    // Tuesday: the yes of Monday is no yes any more. This time the person waits.
    world.now(on(1, 9)).reads(FIRST, FIVE, 97, on(1, 12));
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 2);
    world.answers(WAIT);
    let held = world.asks(choose);
    assert!(
        matches!(held, Choice::Hold { until, .. } if until == Some(at(on(1, 12)))),
        "{held:?}"
    );
    assert!(matches!(agent(&world), Moving::Hold { until, .. } if until == Some(at(on(1, 12)))));
    world.now(on(1, 12));
    assert_eq!(world.starts(), Some(account(FIRST)));

    // Wednesday: the window of the week is used up, until Sunday.
    world.now(on(2, 9)).reads(FIRST, WEEK, 98, on(6, 8));
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 3);
    world.answers(CONTINUE);
    world.reads(FIRST, FIVE, 5, on(2, 14));
    for day in 2..6 {
        world.now(on(day, 20));
        assert_eq!(world.starts(), Some(account(SECOND)), "day {day}");
    }
    assert_eq!(world.items(), 3, "one yes holds for the whole window");
    // Friday: the second one fills as well. The step to the account that is paid for asks nothing,
    // since the person agreed to leave the first and the second leaves no subscription for another.
    world.now(on(4, 21)).reads(SECOND, FIVE, 95, on(4, 23));
    assert_eq!(world.starts(), Some(account(PAID)));
    world.now(on(4, 23));
    assert_eq!(world.starts(), Some(account(SECOND)));
    // Sunday: the week begins anew.
    world.now(on(6, 8));
    assert_eq!(world.starts(), Some(account(FIRST)));
    assert_eq!(world.items(), 3);
}

/// Words with none of the options move nothing: they are read as the answer to wait.
#[test]
fn an_answer_in_the_person_s_own_words_moves_nothing() {
    let mut world = World::new("orders-words", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(None);
    assert!(matches!(
        world.inbox().entries()[0].state(),
        State::Answered(_)
    ));
    assert!(matches!(world.asks(choose), Choice::Hold { until, .. } if until == Some(at(240))));
}

/// A window whose reset nobody named began anew once a reading found it low, or once its length has
/// passed: the yes of the period before holds no more, and the person is asked again.
#[test]
fn an_answer_about_a_window_with_no_known_reset_does_not_hold_in_the_next_one() {
    // A reading that names a reset further away than the window is long is of the next one too.
    let mut world = World::new("orders-further", "");
    world.says(FIRST, FIVE, 97, None);
    assert_eq!(world.starts(), None);
    world.answers(CONTINUE);
    world.now(200).says(FIRST, FIVE, 97, Some(300));
    assert_eq!(world.starts(), Some(account(SECOND)), "it ends by then");
    world.now(210).says(FIRST, FIVE, 97, Some(480));
    assert_eq!(world.starts(), None);

    for low in [true, false] {
        let mut world = World::new("orders-unnamed", "");
        world.says(FIRST, FIVE, 97, None);
        assert_eq!(world.starts(), None);
        world.answers(CONTINUE);
        assert_eq!(world.starts(), Some(account(SECOND)));
        let mut later = 299;
        if low {
            world.now(60).says(FIRST, FIVE, 3, None);
            later = 120;
        } else {
            world.now(later).says(FIRST, FIVE, 97, None);
            assert_eq!(world.starts(), Some(account(SECOND)), "the same window");
            later = 300;
        }
        world.now(later).says(FIRST, FIVE, 97, None);
        assert_eq!(world.starts(), None, "low {low}");
        assert_eq!(world.items(), 2, "low {low}");
    }
}

/// An item that waits goes with the reading that made it pointless: that of the whole order once a
/// subscription has headroom again, and that of a step only where nobody named the reset, so that no
/// window is asked about twice.
#[test]
fn an_item_is_withdrawn_by_the_reading_that_made_it_pointless() {
    let rules = "between_subscriptions = \"auto\"\nwhen_all_used = \"ask\"";
    let mut world = World::new("orders-whole", rules);
    world.reads(FIRST, FIVE, 97, 240);
    world.reads(SECOND, FIVE, 97, 120);
    let unpaid = |world: &World| world.asked_by(&|id| id != account(PAID), choose);
    let asks = unpaid(&world);
    let Choice::Ask {
        question,
        raise: true,
        ..
    } = &asks
    else {
        panic!("{asks:?}");
    };
    assert_eq!(
        (question.used_up, question.move_to),
        (account(SECOND), None)
    );
    world.raises(question);
    assert!(matches!(unpaid(&world), Choice::Ask { raise: false, .. }));
    world.now(10).reads(FIRST, FIVE, 96, 240);
    assert_eq!(world.withdraws(), 0, "it is used up still");
    world.now(15).reads(FIRST, WEEK, 98, 9_000);
    world.now(20).reads(FIRST, FIVE, 3, 320);
    let low = world.last();
    assert_eq!(world.withdraws(), 0, "its week is used up");
    world.now(22).reads(FIRST, WEEK, 92, 9_000);
    assert_eq!(
        world.withdraws(),
        0,
        "a session that runs may stay there, and no new one starts"
    );
    world.now(25).reads(FIRST, WEEK, 40, 9_000);
    assert_eq!(world.withdraws(), 1);
    // The reading of the five hours, which was the window that was over as the item was raised.
    assert_eq!(world.cause(0), low);
    assert!(world.inbox().waiting().is_empty());
    assert!(matches!(unpaid(&world), Choice::Use(chosen) if chosen.account == account(FIRST)));

    // It is used up once more: the item that was withdrawn is no question any more, so it asks again.
    world.now(30).reads(FIRST, WEEK, 98, 9_000);
    assert!(matches!(unpaid(&world), Choice::Ask { raise: true, .. }));

    for (resets, withdrawn) in [(None, 1), (Some(240), 0)] {
        let mut world = World::new("orders-step", "");
        world.says(FIRST, FIVE, 3, resets);
        world.now(5).says(FIRST, FIVE, 97, resets);
        assert_eq!(world.starts(), None);
        world.now(10).says(FIRST, FIVE, 96, resets);
        assert_eq!(world.withdraws(), 0);
        assert_eq!(world.starts(), None);
        assert_eq!(
            world.items(),
            1,
            "a low reading before the question ends nothing"
        );
        world.now(20).says(FIRST, FIVE, 3, resets);
        let low = world.last();
        assert_eq!(world.withdraws(), withdrawn, "{resets:?}");
        if withdrawn == 1 {
            assert_eq!(world.cause(0), low);
        }
        assert_eq!(world.starts(), Some(account(FIRST)));
    }
}

/// A reset is the one of the source that read the window last: another source may count another period.
#[test]
fn the_reset_of_a_window_is_that_of_its_latest_source() {
    let mut world = World::new("orders-source", "");
    world.says(FIRST, FIVE, 97, Some(240));
    let until = |world: &World| match world.asks(choose) {
        Choice::Ask { question, .. } => question.until,
        choice => panic!("{choice:?}"),
    };
    assert_eq!(until(&world), Some(at(240)));
    world.now(5);
    world.observes(Source::LaunchStream, FIRST, FIVE, 97, None);
    assert_eq!(until(&world), None);
}

/// A reset is carried to a reading of its period that names none, and an answer goes by the reset as a
/// later reading moves it.
#[test]
fn an_answer_holds_until_the_reset_as_its_period_names_it() {
    let mut world = World::new("orders-carried", "");
    world.says(FIRST, FIVE, 60, Some(240));
    world.now(5).says(FIRST, FIVE, 97, None);
    let asks = world.asks(choose);
    assert!(
        matches!(&asks, Choice::Ask { question, .. } if question.until == Some(at(240))),
        "{asks:?}"
    );
    assert_eq!(world.starts(), None);
    world.answers(CONTINUE);
    world.now(100).says(FIRST, FIVE, 98, Some(270));
    for minute in [100, 239, 240, 269] {
        world.now(minute);
        assert_eq!(world.starts(), Some(account(SECOND)), "minute {minute}");
    }
    world.now(270).says(FIRST, FIVE, 97, Some(560));
    assert_eq!(world.starts(), None, "a new window is asked about anew");
    assert_eq!(world.items(), 2);

    // A window that the harness named has no length that Hive knows: its answer ends with the reset.
    let mut world = World::new("orders-reported", "");
    world.reads(FIRST, reported(), 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(CONTINUE);
    world.now(239);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(250).reads(FIRST, reported(), 97, 600);
    assert_eq!(world.starts(), None, "it is the next one");

    // The answer ends with the reset that its item named, also where another source read the window since and
    // names none.
    let mut world = World::new("orders-named", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(CONTINUE);
    world.now(5);
    world.observes(Source::LaunchStream, FIRST, FIVE, 97, None);
    world.now(239);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(241);
    assert_eq!(world.starts(), None, "the item named the reset");
}

/// The answer that a standing rule took is an answer, and the item waits for the person until its window ends.
#[test]
fn an_answer_of_a_rule_holds_as_the_person_s_does() {
    let mut world = World::new("orders-ruled", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.rules(WAIT);
    let state = world.inbox().entries()[0].state();
    assert!(matches!(state, State::Taken(_)), "{state:?}");
    assert!(matches!(world.asks(choose), Choice::Hold { until, .. } if until == Some(at(240))));
}

/// The inbox keeps an item that a rule answered past its deadline, and an item of the order asks nothing once the
/// period of its window is over. So the order closes it, and no period leaves one behind.
#[test]
fn an_item_that_a_rule_answered_goes_with_its_window() {
    for (window, choice) in [
        (FIVE, WAIT),
        (WEEK, WAIT),
        (reported(), WAIT),
        (WEEK, CONTINUE),
    ] {
        let case = format!("{window:?}, {choice:?}");
        let mut world = World::new("orders-ruled-on", "");
        for day in 0..3 {
            let reset = on(day, 12);
            world.now(on(day, 9));
            world.reads(FIRST, window.clone(), 97, reset);
            assert_eq!(world.starts(), None, "{case}, day {day}");
            world.rules(choice);
            world.now(reset + 4);
            assert_eq!(world.expires() + world.withdraws(), 0, "{case}, day {day}");
            assert_eq!(world.inbox().waiting().len(), 1, "{case}, day {day}");
            world.now(reset + 5);
            assert_eq!(world.expires(), 0, "{case}, day {day}");
            assert_eq!(world.withdraws(), 1, "{case}, day {day}");
            let state = world.inbox().entries()[world.items() - 1].state();
            assert!(matches!(state, State::Expired { .. }), "{case}: {state:?}");
            assert_eq!(world.inbox().waiting(), [], "{case}, day {day}");
        }
        assert_eq!(world.items(), 3, "{case}");
    }
    // The answer holds until a reset that a later reading moved further, and the item stays as long.
    let mut world = World::new("orders-ruled-further", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.rules(CONTINUE);
    world.now(100).reads(FIRST, FIVE, 98, 250);
    world.now(249);
    assert_eq!(world.withdraws(), 0);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(250);
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.starts(), Some(account(FIRST)));
    assert_eq!(world.items(), 1);
}

/// An item about the whole order is for work that may use a part of it. An account that had headroom all the
/// time takes nothing of that away, however often it is read, and the one that had none does once it has.
#[test]
fn an_item_of_the_whole_order_stays_where_an_account_with_headroom_is_read() {
    for read in [true, false] {
        let mut world = World::new("orders-part", "when_all_used = \"ask\"");
        // The second one was used up in a window that is over since, and was read after that or not yet.
        world.now(-400).reads(SECOND, FIVE, 97, -200);
        world.now(0).reads(FIRST, FIVE, 97, 240);
        if read {
            world.reads(SECOND, FIVE, 10, 290);
        }
        let only = |world: &World| world.asked_by(&|id| id == account(FIRST), choose);
        let Choice::Ask {
            question,
            raise: true,
            ..
        } = only(&world)
        else {
            panic!("the work has no account");
        };
        world.raises(&question);
        for (minute, percent) in [(5, 11), (10, 12), (15, 13)] {
            world.now(minute).reads(SECOND, FIVE, percent, 290);
            assert_eq!(world.withdraws(), 0, "minute {minute}");
            let asks = only(&world);
            assert!(matches!(asks, Choice::Ask { raise: false, .. }), "{asks:?}");
        }
        world.now(20).reads(FIRST, FIVE, 3, 240);
        let low = world.last();
        assert_eq!(world.withdraws(), 1);
        assert_eq!(world.cause(0), low);
    }
}

/// The provider begins a window anew before the reset that it named: the answer was for the window that
/// ended, and an item that waits goes.
#[test]
fn an_early_reset_ends_the_question_and_its_answer() {
    let cases = [WEEK, reported()]
        .map(|window| [None, Some(CONTINUE), Some(WAIT)].map(|answer| (window.clone(), answer)));
    for (window, answer) in cases.into_iter().flatten() {
        let case = format!("{window:?}, {answer:?}");
        let mut world = World::new("orders-early", "");
        world.reads(FIRST, window.clone(), 97, on(6, 8));
        world.now(1);
        assert_eq!(world.starts(), None);
        if let Some(choice) = answer {
            world.answers(choice);
        }
        // Wednesday: a fresh window, which ends on the next Wednesday.
        world
            .now(on(2, 9))
            .reads(FIRST, window.clone(), 1, on(9, 9));
        let fresh = world.last();
        assert_eq!(world.withdraws(), usize::from(answer.is_none()), "{case}");
        if answer.is_none() {
            assert_eq!(world.cause(0), fresh);
        }
        assert_eq!(world.starts(), Some(account(FIRST)), "{case}");
        // Saturday, before the reset that the item named: it is used up again.
        world
            .now(on(5, 9))
            .reads(FIRST, window.clone(), 97, on(9, 9));
        assert_eq!(world.starts(), None, "{case}");
        assert_eq!(world.items(), 2, "{case}");
    }
}

/// An item with no known reset goes once the length of its window has passed, so that no second one stands
/// beside it. No event took its cause away, so it expires.
#[test]
fn an_item_with_no_known_reset_goes_with_the_length_of_its_window() {
    let mut world = World::new("orders-length", "");
    world.says(FIRST, FIVE, 97, None);
    assert_eq!(world.starts(), None);
    world.now(299).says(FIRST, FIVE, 97, None);
    assert_eq!(world.withdraws(), 0);
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 1);
    world.now(300);
    assert_eq!(world.withdraws(), 1);
    let state = world.inbox().entries()[0].state();
    assert!(matches!(state, State::Expired { .. }), "{state:?}");
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 2);
    assert_eq!(world.inbox().waiting().len(), 1);
}

/// The clock of a provider may stand a little ahead, so that a reset is named for later than the length of the
/// window from now. The period is the one of that reset, for an item that waits and for an answer.
#[test]
fn a_reset_named_for_past_the_length_of_the_window_is_of_its_period() {
    for answer in [None, Some(CONTINUE)] {
        let mut world = World::new("orders-ahead", "");
        world.reads(FIRST, FIVE, 97, 310);
        assert_eq!(world.starts(), None);
        if let Some(choice) = answer {
            world.answers(choice);
        }
        world.now(200).reads(FIRST, FIVE, 98, 310);
        world.now(309);
        assert_eq!(world.withdraws(), 0, "{answer:?}");
        assert_eq!(world.starts(), answer.map(|_| account(SECOND)));
        assert_eq!(world.items(), 1, "{answer:?}");
    }
}

/// A harness may move a reset by a moment. An item that nobody answered and that expired asks no second time
/// for that moment, and an answer holds through it.
#[test]
fn a_reset_that_moves_by_a_moment_is_not_asked_about_again() {
    // The reading that moves it comes before the reset that the item named, or after it. The length of the five
    // hours lasts until after both resets, and a window that the harness named has none.
    let cases = [FIVE, reported()].map(|window| [100, 241].map(|read| (window.clone(), read)));
    for (window, read) in cases.into_iter().flatten() {
        let case = format!("{window:?} read at {read}");
        let mut world = World::new("orders-moment", "");
        world.reads(FIRST, window.clone(), 97, 240);
        world.now(1);
        assert_eq!(world.starts(), None);
        world.answers(CONTINUE);
        world.now(read.min(240));
        if read < 240 {
            world.reads(FIRST, window.clone(), 98, 243);
        }
        world.now(240);
        assert_eq!(world.expires(), 0, "{case}");
        if read > 240 {
            world.now(read).reads(FIRST, window.clone(), 98, 243);
        }
        world.now(242);
        assert_eq!(world.starts(), Some(account(SECOND)), "{case}");
        assert_eq!(world.items(), 1, "{case}");
        world.now(243);
        assert_eq!(world.starts(), Some(account(FIRST)), "{case}");
        // The next window is asked about.
        world.now(244).reads(FIRST, window, 97, 540);
        assert_eq!(world.starts(), None, "{case}");
        assert_eq!(world.items(), 2, "{case}");
    }
}

/// A step that nobody answered for is asked about anew while the window runs: an item that expired is no answer to
/// wait. So it is for a reset that a reading moved on, and for a clock that is set back.
#[test]
fn a_step_that_nobody_answered_for_is_asked_about_until_the_reset_that_holds() {
    for (moved, minute) in [(Some(243), 241), (Some(290), 246), (None, 239)] {
        let mut world = World::new("orders-asked-anew", "");
        world.reads(FIRST, FIVE, 97, 240);
        assert_eq!(world.starts(), None);
        if let Some(moved) = moved {
            world.now(100).reads(FIRST, FIVE, 98, moved);
        }
        world.now(240);
        assert_eq!(world.expires(), 1);
        world.now(minute);
        for _ in 0..2 {
            assert_eq!((world.starts(), world.items()), (None, 2), "{moved:?}");
        }
        // The list names the one that the person can answer, and not the one that expired.
        let [again] = &world.inbox().waiting()[..] else {
            panic!("one item waits");
        };
        let item = Some(again.raised.id);
        let asking = AccountState::Asking { item };
        assert_eq!(world.states(&[])[1], asking, "{moved:?}");
        let reset = moved.unwrap_or(240);
        assert_eq!(world.expires_at(1), reset, "{moved:?}");
        world.now(reset);
        assert_eq!(world.starts(), Some(account(FIRST)), "{moved:?}");
    }
}

/// A clock that was ahead and is set right has the person asked at the time that holds: an item that expired by the
/// wrong time is no word of theirs, and one that names no reset would stand until that time came.
#[test]
fn a_clock_that_was_ahead_keeps_no_question_from_the_person() {
    let mut world = World::new("orders-clock-ahead", "");
    world.reads(FIRST, WEEK, 97, on(6, 8));
    assert_eq!(world.starts(), None);
    world.now(on(9, 8));
    assert_eq!(world.expires(), 1);
    world.now(5);
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 2);
    assert_eq!(world.inbox().waiting().len(), 1);

    for answer in [None, Some(CONTINUE)] {
        let mut world = World::new("orders-raised-ahead", "");
        world.now(on(9, 8)).says(FIRST, WEEK, 97, None);
        assert_eq!(world.starts(), None);
        if let Some(choice) = answer {
            world.answers(choice);
        }
        world.now(0);
        let open = usize::from(answer.is_none());
        assert_eq!(world.withdraws(), open, "{answer:?}");
        assert!(world.inbox().waiting().is_empty(), "{answer:?}");
        world.says(FIRST, WEEK, 97, None);
        assert_eq!((world.starts(), world.items()), (None, 2), "{answer:?}");
    }

    // The answer to wait holds where the clock is set right, and nothing is paid for. The person's own words are one.
    // While the next account is used up as well nothing can be asked anew, so an open item stays too.
    let answers = [(WAIT, false), (None, false), (WAIT, true)].map(Some);
    for given in answers.into_iter().chain([None]) {
        let mut world = World::new("orders-waits-ahead", "");
        world.now(on(9, 8)).says(FIRST, WEEK, 97, None);
        assert_eq!(world.starts(), None);
        match given {
            Some((answer, true)) => world.rules(answer),
            Some((answer, false)) => world.answers(answer),
            None => {}
        }
        world.now(0).says(FIRST, WEEK, 97, None);
        world.says(SECOND, WEEK, 97, None);
        assert_eq!((world.withdraws(), world.starts()), (0, None), "{given:?}");
        assert_eq!(world.items(), 1, "{given:?}");
    }

    // A clock that is set back by five minutes says a time of the same item.
    let mut world = World::new("orders-raised-a-little-ahead", "");
    world.now(5).says(FIRST, WEEK, 97, None);
    assert_eq!(world.starts(), None);
    world.now(0);
    assert_eq!((world.withdraws(), world.starts()), (0, None));
    assert_eq!(world.items(), 1);
}

/// An item with no reset goes a moment after the one that a later reading names, also where the length of its
/// window is known.
#[test]
fn an_item_with_no_reset_goes_with_the_one_that_a_reading_names() {
    let mut world = World::new("orders-named-later", "");
    world.says(FIRST, WEEK, 97, None);
    assert_eq!(world.starts(), None);
    world.now(on(1, 8)).reads(FIRST, WEEK, 97, on(2, 8));
    world.now(on(2, 8) + 4);
    assert_eq!(world.withdraws(), 0);
    world.now(on(2, 8) + 5);
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.starts(), Some(account(FIRST)));
}

/// Two sources that say shares on both sides of the threshold in turn, and a window whose reset slides on with each
/// reading, have the person asked once in five minutes at most.
#[test]
fn no_readings_have_the_person_asked_more_than_once_in_five_minutes() {
    for slides in [false, true] {
        let mut world = World::new("orders-in-turn", "");
        for minute in 0..60 {
            world.now(minute);
            if slides {
                world.reads(FIRST, reported(), 97, 600 + minute * 10);
            } else if minute % 2 == 0 {
                world.observes(Source::LaunchStream, FIRST, WEEK, 97, None);
            } else {
                world.observes(Source::StatusLine, FIRST, WEEK, 50, None);
            }
            world.withdraws();
            world.starts();
        }
        let entries = world.inbox().entries();
        let raised: Vec<Timestamp> = entries.iter().map(|entry| entry.raised_at).collect();
        assert!(raised.len() > 2, "{slides}");
        for two in raised.windows(2) {
            let apart = two[1].since(two[0]).map(|apart| apart.as_millis());
            assert!(apart > Some(300_000), "{slides}: {raised:?}");
        }
    }
}

/// An item of which no reading is known stays: nothing says that its account had room.
#[test]
fn an_item_without_a_reading_is_not_over() {
    let mut read = World::new("orders-read", "");
    read.reads(FIRST, reported(), 97, 240);
    let Choice::Ask { question, .. } = read.asks(choose) else {
        panic!("the account is used up");
    };
    let mut world = World::new("orders-unread", "");
    world.raises(&question);
    world.now(1);
    assert_eq!(world.withdraws(), 0);
}

/// A reading of before the item that reaches the log after it, from a source that saw room, ends no item. The order
/// goes by it, and puts no second question once the other source reads the window again.
#[test]
fn a_reading_of_before_the_item_that_comes_late_does_not_end_it() {
    let mut world = World::new("orders-late", "");
    world.observes(Source::LaunchStream, FIRST, WEEK, 97, None);
    world.now(10);
    assert_eq!(world.starts(), None);
    world
        .now(5)
        .observes(Source::StatusLine, FIRST, WEEK, 50, None);
    world.now(11);
    assert_eq!(
        (world.withdraws(), world.starts()),
        (0, Some(account(FIRST)))
    );
    world
        .now(12)
        .observes(Source::LaunchStream, FIRST, WEEK, 97, None);
    assert_eq!((world.withdraws(), world.starts()), (0, None));
    assert_eq!(world.items(), 1);
}

/// Nobody answered an item that expired, and a reading had moved the reset on. While the next account is used up as
/// well, nothing is paid for until the new reset. Once it has room, the step is asked about anew.
#[test]
fn an_item_that_expired_before_its_window_lets_nothing_be_paid_for() {
    let mut world = World::new("orders-expired-early", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.now(100).reads(FIRST, FIVE, 98, 290);
    world.reads(SECOND, FIVE, 97, 300);
    world.now(240);
    assert_eq!(world.expires(), 1);
    for minute in [240, 242, 246, 280] {
        world.now(minute);
        assert_eq!((world.starts(), world.items()), (None, 1), "{minute}");
    }
    world.reads(SECOND, FIVE, 10, 300);
    assert_eq!((world.starts(), world.items()), (None, 2));
    world.now(290);
    assert_eq!(world.starts(), Some(account(FIRST)));
}

/// An item that nobody answered holds back the work that would be paid for, and nothing else. With a third
/// subscription in the order, before the account that is paid for or behind it, the work goes there where that needs
/// no word of the person, and the step is asked about where it does. So it is where the clock is set back too.
#[test]
fn an_item_that_expired_holds_back_what_is_paid_for_alone() {
    for (provider, behind) in ["anthropic", "openai"]
        .into_iter()
        .flat_map(|one| [(one, false), (one, true)])
    {
        for minutes in [[240, 242, 246, 280], [240, 200, 150, 101]] {
            let case = format!("{provider}, behind: {behind}, {minutes:?}");
            let mut world = World::new("orders-third", "");
            world.joins(provider, behind);
            world.reads(FIRST, FIVE, 97, 240);
            let free = (provider == "openai").then(|| account(THIRD));
            assert_eq!(world.starts(), free, "{case}");
            world.now(100).reads(FIRST, FIVE, 98, 290);
            world.reads(SECOND, FIVE, 97, 300);
            world.now(240);
            assert_eq!(world.expires(), 1, "{case}");
            for minute in minutes {
                world.now(minute);
                assert_eq!(world.starts(), free, "{case}: {minute}");
                let agent = world.asks(|order, now| moving(order, account(FIRST), now));
                let (goes, items) = match agent {
                    Moving::Go { to, .. } => (Some(to.account), 1),
                    Moving::Ask { question, .. } => {
                        assert_eq!(question.move_to, Some(account(THIRD)), "{case}");
                        (None, 2)
                    }
                    other => panic!("{case}: {other:?}"),
                };
                assert_eq!((goes, world.items()), (free, items), "{case}: {minute}");
            }
        }
    }
}

/// The same for an item that named no reset and expired with the length of its window, where the clock is set back.
#[test]
fn an_item_without_a_reset_that_expired_lets_nothing_be_paid_for_either() {
    let mut world = World::new("orders-expired-endless", "");
    world.says(FIRST, FIVE, 97, None);
    assert_eq!(world.starts(), None);
    world.now(10).reads(SECOND, FIVE, 97, 290);
    world.now(300);
    assert_eq!(world.withdraws(), 1);
    world.now(200);
    assert_eq!((world.starts(), world.items()), (None, 1));
}

/// The answer of a standing rule ends with its item, since the person can no longer overturn it: the step is asked
/// about anew, and until it is answered nothing is paid for. The person's file is the later word there too.
#[test]
fn the_answer_of_a_rule_ends_with_its_item() {
    for choice in [CONTINUE, WAIT] {
        for (rule, used_up, goes, items) in [
            ("ask", false, None, 2),
            ("ask", true, None, 1),
            ("never", false, Some(PAID), 1),
            ("never", true, Some(PAID), 1),
        ] {
            let case = format!("{choice:?}, {rule}, {used_up}");
            let mut world = World::new("orders-rule-closed", FILE);
            world.reads(FIRST, WEEK, 97, 5_000);
            assert_eq!(world.starts(), None, "{case}");
            world.rules(choice);
            let first = world.entry("first-max");
            world.now(5).drops("first-max");
            assert_eq!(world.withdraws(), 1, "{case}");
            let order = "order = [";
            let back = format!("{order}\"first-max\", ");
            let entry = format!("[[account]]{first}[[account]]\nid = \"{PAID}\"");
            let paid = format!("[[account]]\nid = \"{PAID}\"");
            world.edits(&[(order, &back), (&paid, &entry)]);
            if used_up {
                world.now(6).reads(SECOND, FIVE, 97, 290);
            }
            world.edits(&[("= \"ask\"", &format!("= \"{rule}\""))]);
            world.now(7);
            assert_eq!(world.starts(), goes.map(account), "{case}");
            assert_eq!(world.items(), items, "{case}");
        }
    }
}

/// An item that expired keeps the work from the account that is paid for until the reset as a reading moved it, and
/// no longer than the person's file asks about the step.
#[test]
fn an_item_that_expired_holds_no_work_that_the_file_answers() {
    let mut world = World::new("orders-expired-never", FILE);
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.now(100).reads(FIRST, FIVE, 98, 243);
    world.reads(SECOND, FIVE, 97, 300);
    world.now(240);
    assert_eq!(world.expires(), 1);
    world.now(241);
    assert_eq!((world.starts(), world.items()), (None, 1));
    world.edits(&[("\"ask\"", "\"never\"")]);
    assert_eq!(world.starts(), Some(account(PAID)));
}

/// Nothing says when the period of a window ends that the harness named and whose reset nobody names. An answer
/// about it holds for a week at most, or until the reset that a later reading names, and an item that waits goes
/// with it.
#[test]
fn an_answer_about_a_window_that_names_no_end_holds_for_a_week_at_most() {
    for answer in [None, Some(CONTINUE)] {
        for (named, last) in [(None, on(7, 8)), (Some(on(3, 8)), on(3, 8) + 5)] {
            let case = format!("{answer:?}, {named:?}");
            let mut world = World::new("orders-endless", "");
            world.says(FIRST, reported(), 97, None);
            assert_eq!(world.starts(), None, "{case}");
            if let Some(choice) = answer {
                world.answers(choice);
            }
            world.now(on(1, 8)).says(FIRST, reported(), 98, named);
            assert_eq!(world.starts(), answer.map(|_| account(SECOND)), "{case}");
            world.now(last - 1);
            assert_eq!(world.withdraws(), 0, "{case}");
            assert_eq!(world.items(), 1, "{case}");
            world.now(last);
            assert_eq!(world.withdraws(), usize::from(answer.is_none()), "{case}");
            // It is used up still, or in the next period.
            world.says(FIRST, reported(), 98, named.map(|_| on(9, 8)));
            assert_eq!(world.starts(), None, "{case}");
            assert_eq!(world.items(), 2, "{case}");
        }
    }
}

/// An item that waits goes once an account that it names left the person's file, and the order asks about the
/// account that is next now. An answer to wait was about the account that is left, and holds.
#[test]
fn an_item_about_an_account_that_left_the_file_goes() {
    let mut world = World::new("orders-left", "");
    world.says(FIRST, FIVE, 97, None);
    assert_eq!(world.starts(), None);
    world.replaces(SECOND, "second-max");
    let raised_by = world.inbox().entries()[0].raised_by;
    let asks = world.asks(choose);
    assert!(matches!(asks, Choice::Ask { raise: true, .. }), "{asks:?}");
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.cause(0), raised_by);
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 2);

    // The account that is used up left it: nothing is left to ask, and the order has no step to hold.
    let mut world = World::new("orders-left-used-up", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.replaces(FIRST, "first-max");
    let raised_by = world.inbox().entries()[0].raised_by;
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.cause(0), raised_by);
    assert_eq!(world.starts(), Some(account(THIRD)));

    let mut world = World::new("orders-left-answered", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(WAIT);
    world.replaces(SECOND, "second-max");
    assert_eq!(world.withdraws(), 0);
    assert!(matches!(world.asks(choose), Choice::Hold { .. }));
}

/// The rules of the tests of the file, with the two shares that a higher limit changes.
const FILE: &str =
    "between_subscriptions = \"ask\"\nnew_sessions_until = \"90%\"\nrotate_at = \"90%\"";

/// What changes while an item or its answer stands.
type Change = fn(&mut World);

/// A change, whether it ends an item that nobody answered, and where a new session starts after it: with that
/// item, after the answer to continue and after the answer to wait.
type Row = (&'static str, Change, bool, [Option<&'static str>; 3]);

/// What each setting and each fact that changes does to an item about a step, to the two answers to it, and to
/// the work (`docs/concepts/account.md`, Between subscriptions). The first account is used up, and the item asks
/// about the second. The third in the order is paid for.
const ROWS: &[Row] = &[
    // "Hive continues on the next account without asking." After the answer to wait nothing is paid for.
    (
        "auto",
        |world| world.edits(&[("\"ask\"", "\"auto\"")]),
        true,
        [Some(SECOND), Some(SECOND), Some(SECOND)],
    ),
    // "The work waits for the reset, or goes to an API account further down the order."
    (
        "never",
        |world| world.edits(&[("\"ask\"", "\"never\"")]),
        true,
        [Some(PAID), Some(PAID), None],
    ),
    // "The setting can differ per provider."
    (
        "auto for the provider",
        |world| {
            let own = "\n[use.provider.anthropic]\nbetween_subscriptions = \"auto\"";
            world.edits(&[(FILE, &format!("{FILE}{own}"))]);
        },
        true,
        [Some(SECOND), Some(SECOND), Some(SECOND)],
    ),
    // The account is not used up by the share that holds now.
    (
        "a higher limit",
        |world| world.edits(&[("\"90%\"", "\"98%\"")]),
        true,
        [Some(FIRST), Some(FIRST), Some(FIRST)],
    ),
    (
        "a lower limit",
        |world| world.edits(&[("\"90%\"", "\"80%\"")]),
        false,
        [None, Some(SECOND), None],
    ),
    // "Two steps are never held by it: a move to an API account." The answer to wait holds every step.
    (
        "the next one is paid for now",
        |world| world.turns("second-max", "kind = \"subscription\"", "kind = \"api\""),
        true,
        [Some(SECOND), Some(SECOND), None],
    ),
    // The step is none to "another subscription account of the same provider", and the answer to wait holds it
    // "also to an account of another provider".
    (
        "the next one has another provider",
        |world| world.turns("second-max", "\"anthropic\"", "\"openai\""),
        true,
        [Some(SECOND), Some(SECOND), None],
    ),
    // No subscription is left by a step.
    (
        "the used up one is paid for now",
        |world| world.turns("first-max", "kind = \"subscription\"", "kind = \"api\""),
        true,
        [Some(SECOND), Some(SECOND), Some(SECOND)],
    ),
    // The order holds no account that is used up.
    (
        "the used up one is gone",
        |world| world.drops("first-max"),
        true,
        [Some(SECOND), Some(SECOND), Some(SECOND)],
    ),
    // "The answer to continue holds for exactly the two accounts that the item named." The API account that
    // follows takes the work without a question.
    (
        "the next one is gone",
        |world| world.drops("second-max"),
        true,
        [Some(PAID), Some(PAID), None],
    ),
    // "The work does not go to an API account in silence either, while the question is open or after the answer
    // to wait."
    (
        "the next one is used up",
        |world| world.reads(SECOND, FIVE, 97, 120),
        false,
        [None, Some(PAID), None],
    ),
    (
        "the paid one comes before the next one",
        |world| {
            world.edits(&[("\"second-max\", \"metered\"", "\"metered\", \"second-max\"")]);
        },
        false,
        [None, Some(PAID), None],
    ),
    // New sessions start on the first of the order with room, and an agent leaves the used up one by this step.
    (
        "the next one comes first",
        |world| {
            world.edits(&[(
                "[\"first-max\", \"second-max\"",
                "[\"second-max\", \"first-max\"",
            )]);
        },
        false,
        [Some(SECOND), Some(SECOND), Some(SECOND)],
    ),
    (
        "most headroom",
        |world| world.edits(&[(FILE, &format!("{FILE}\nstrategy = \"most-headroom\""))]),
        false,
        [None, Some(SECOND), None],
    ),
    // Only an item about the whole order goes by this rule.
    (
        "the whole order is asked about",
        |world| world.edits(&[(FILE, &format!("{FILE}\nwhen_all_used = \"ask\""))]),
        false,
        [None, Some(SECOND), None],
    ),
    // "The answer holds until the first account's window resets."
    (
        "the window resets",
        |world| {
            let inbox = world.now(240).inbox();
            let entries = inbox.entries().into_iter();
            let open = entries.filter(|entry| entry.state() == State::Open).count();
            assert_eq!(world.expires(), open);
        },
        false,
        [Some(FIRST), Some(FIRST), Some(FIRST)],
    ),
];

#[test]
fn each_change_does_to_an_item_and_its_answers_what_the_page_says() {
    for (case, change, ends, starts) in ROWS {
        // A standing rule gives the answer in advance, and it holds as the person's does.
        let each = [
            (None, false, starts[0]),
            (Some(CONTINUE), false, starts[1]),
            (Some(CONTINUE), true, starts[1]),
            (Some(WAIT), false, starts[2]),
            (Some(WAIT), true, starts[2]),
        ];
        for (answer, by_rule, starts) in each {
            let case = format!("{case}, {answer:?}, by a rule: {by_rule}");
            let mut world = World::new("orders-rows", FILE);
            world.reads(FIRST, FIVE, 97, 240);
            assert_eq!(world.starts(), None, "{case}");
            match answer {
                Some(choice) if by_rule => world.rules(choice),
                Some(choice) => world.answers(choice),
                None => {}
            }
            change(world.now(5));
            // The order goes by it at once, also before the item is closed.
            assert_eq!(world.starts(), starts.map(account), "{case}");
            assert_eq!(world.items(), 1, "{case}");
            let raised_by = world.inbox().entries()[0].raised_by;
            // The item of a rule waits for the person's word, and goes where nothing is left to ask.
            let moot = by_rule && case.starts_with("the used up one is gone");
            let goes = (*ends && answer.is_none()) || moot;
            assert_eq!(world.withdraws(), usize::from(goes), "{case}");
            if goes {
                assert_eq!(world.cause(0), raised_by, "{case}");
            }
            assert_eq!(world.starts(), starts.map(account), "{case}");
        }
    }
}

/// After the answer to wait, `auto` is the later word: the work goes to the next subscription. Nothing is paid for
/// all the same until the reset.
#[test]
fn auto_after_the_answer_to_wait_takes_the_step() {
    let mut world = World::new("orders-wait-auto", FILE);
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(WAIT);
    assert_eq!(world.starts(), None);
    world.now(5).edits(&[("\"ask\"", "\"auto\"")]);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.reads(SECOND, FIVE, 97, 120);
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 1);
}

/// After the answer to wait, `auto` and `never` are the later word on a step to another provider too, which neither
/// of them holds.
#[test]
fn a_setting_after_the_answer_to_wait_lets_work_go_to_another_provider() {
    for (rule, goes) in [("ask", None), ("auto", Some(THIRD)), ("never", Some(THIRD))] {
        let mut world = World::new("orders-wait-provider", FILE);
        world.edits(&[(PAID, THIRD)]);
        world.turns("metered", "kind = \"api\"", "kind = \"subscription\"");
        world.turns("metered", "\"anthropic\"", "\"openai\"");
        world.reads(FIRST, FIVE, 97, 240);
        // While the question is open, new sessions start where no such step leads.
        assert_eq!(world.starts(), Some(account(THIRD)), "{rule}");
        world.answers(WAIT);
        world.now(5).reads(SECOND, FIVE, 97, 240);
        world.edits(&[("= \"ask\"", &format!("= \"{rule}\""))]);
        assert_eq!(world.starts(), goes.map(account), "{rule}");
    }
}

/// After the answer to continue, `never` is the later word: no work goes to the account that the answer named. It
/// waits for the reset where the order has no API account.
#[test]
fn never_after_the_answer_to_continue_ends_the_yes() {
    let mut world = World::new("orders-yes-never", FILE);
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.answers(CONTINUE);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(5).edits(&[("\"ask\"", "\"never\"")]);
    let unpaid = world.asked_by(&|id| id != account(PAID), choose);
    assert!(
        matches!(unpaid, Choice::Hold { until, .. } if until == Some(at(240))),
        "{unpaid:?}"
    );
    assert_eq!(world.starts(), Some(account(PAID)));
    let agent = world.asks(|order, now| moving(order, account(FIRST), now));
    assert!(
        matches!(&agent, Moving::Go { to, .. } if to.account == account(PAID)),
        "{agent:?}"
    );
    assert_eq!(world.items(), 1);
}

/// Where the person takes a change of the file back, an item that it ended is raised anew, once. A higher limit
/// ends none of an account that a reading found used up by that one as well.
#[test]
fn an_item_that_the_file_ended_is_asked_again_where_the_change_is_taken_back() {
    for (from, to) in [
        ("\"ask\"", "\"auto\""),
        ("\"ask\"", "\"never\""),
        ("\"90%\"", "\"98%\""),
    ] {
        let mut world = World::new("orders-taken-back", FILE);
        world.reads(FIRST, FIVE, 97, 240);
        assert_eq!(world.starts(), None, "{to}");
        world.now(5).edits(&[(from, to)]);
        assert_eq!(world.withdraws(), 1, "{to}");
        world.now(10).edits(&[(to, from)]);
        assert_eq!(world.starts(), None, "{to}");
        assert_eq!(world.starts(), None, "{to}");
        assert_eq!((world.items(), world.withdraws()), (2, 0), "{to}");
    }
    let mut world = World::new("orders-higher", FILE);
    world.reads(FIRST, FIVE, 92, 240);
    assert_eq!(world.starts(), None);
    world.now(5).reads(FIRST, FIVE, 98, 240);
    world.edits(&[("\"90%\"", "\"98%\"")]);
    assert_eq!(world.withdraws(), 0);
    assert_eq!((world.starts(), world.items()), (None, 1));
}

/// A rule that answers for the person says what they wrote: its answer to wait holds as theirs does where another
/// setting changes, and where the next account leaves the file. Its item, which they may still overturn, goes once
/// the account that is used up left it.
#[test]
fn an_answer_to_wait_by_a_rule_outlasts_a_change_of_the_setting() {
    let mut world = World::new("orders-rule-waits", FILE);
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.rules(WAIT);
    world.now(5).edits(&[("\"ask\"", "\"never\"")]);
    assert_eq!(world.withdraws(), 0);
    assert!(matches!(world.asks(choose), Choice::Hold { .. }));
    world.drops("second-max");
    assert_eq!(world.withdraws(), 0);
    assert!(matches!(world.asks(choose), Choice::Hold { .. }));
    world.drops("first-max");
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.starts(), Some(account(PAID)));
}

/// The same for an item about the whole order, by the rule for that and by a higher limit.
#[test]
fn an_item_of_the_whole_order_goes_where_the_file_answers_it() {
    let rules = "when_all_used = \"ask\"\nnew_sessions_until = \"90%\"\nrotate_at = \"90%\"";
    for (from, to) in [
        ("when_all_used = \"ask\"", "when_all_used = \"wait\""),
        ("\"90%\"", "\"95%\""),
    ] {
        let mut world = World::new("orders-settled-whole", rules);
        world.reads(FIRST, FIVE, 92, 240);
        let Choice::Ask { question, .. } = world.asked_by(&|id| id == account(FIRST), choose)
        else {
            panic!("the work has no account");
        };
        assert_eq!(question.move_to, None);
        world.raises(&question);
        assert_eq!(world.withdraws(), 0, "{to}");
        world.now(5).edits(&[(from, to)]);
        let raised_by = world.inbox().entries()[0].raised_by;
        assert_eq!(world.withdraws(), 1, "{to}");
        assert_eq!(world.cause(0), raised_by, "{to}");
    }
}

/// An item stays where the person gives the accounts another order: new sessions start on the one that is first
/// now, and an agent that runs on the account that is used up still leaves it by the step that the item names.
#[test]
fn an_item_stays_where_the_order_changes() {
    let mut world = World::new("orders-settled-order", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.now(5).edits(&[(
        "[\"first-max\", \"second-max\"",
        "[\"second-max\", \"first-max\"",
    )]);
    assert_eq!(world.withdraws(), 0);
    assert_eq!(world.starts(), Some(account(SECOND)));
    let agent = world.asks(|order, now| moving(order, account(FIRST), now));
    assert!(
        matches!(agent, Moving::Ask { raise: false, .. }),
        "{agent:?}"
    );
}

/// A world that changes in any order, and beside it what the page of the accounts says of paying: work goes to an
/// account that is paid for only where the person, a standing rule or a setting of theirs allows it.
struct Drawn {
    world: World,
    /// The minute of the clock. No two writes come in one.
    now: i64,
    written: std::collections::BTreeSet<i64>,
    /// The accounts file as it stands with the setting `ask` and with every account.
    file: String,
    between: &'static str,
    /// Whether the file lists the first account and the next one.
    listed: [bool; 2],
    /// The skip of the next account that stands, with its end where it has one.
    skip: Option<Option<i64>>,
    /// The window of the first account, and its length where Hive knows one.
    window: LimitWindow,
    length: Option<i64>,
    /// The third subscription, where the order has one.
    third: Option<Third>,
    /// The readings of the first account, of the next one and of the third: the minute, the share and the reset.
    reads: [Vec<(i64, u32, Option<i64>)>; 3],
    /// Whether the newest item asks about the step to the third account, when it was raised, and the reset that it
    /// named.
    to_third: bool,
    asked: i64,
    named: Option<i64>,
    /// The answer to it in force, and whether a rule gave it.
    answer: Option<u32>,
    by_rule: bool,
    /// Whether an answer to wait was given and not overturned.
    waited: bool,
}

/// A third subscription of the order: its provider, and whether it stands behind the account that is paid for.
type Third = (&'static str, bool);

const THIRDS: [Option<Third>; 5] = [
    None,
    Some(("anthropic", false)),
    Some(("anthropic", true)),
    Some(("openai", false)),
    Some(("openai", true)),
];

/// What may change: a name, and the change, which says whether there was anything to change.
type Step = (&'static str, fn(&mut Drawn) -> bool);

const STEPS: &[Step] = &[
    ("the next account leaves", |drawn| drawn.lists(1, false)),
    ("the next account comes back", |drawn| drawn.lists(1, true)),
    ("the first account leaves", |drawn| drawn.lists(0, false)),
    ("the first account comes back", |drawn| drawn.lists(0, true)),
    ("the next account is skipped", |drawn| drawn.skips(None)),
    ("the next account is skipped for half an hour", |drawn| {
        drawn.skips(Some(30))
    }),
    ("the next account is skipped no more", |drawn| {
        drawn.takes_back()
    }),
    ("the next account is used up", |drawn| {
        drawn.reads(1, 97, Some(drawn.now + 290))
    }),
    ("the next account has room", |drawn| {
        drawn.reads(1, 10, Some(drawn.now + 290))
    }),
    ("the third account is used up", |drawn| {
        drawn.third.is_some() && drawn.reads(2, 97, Some(drawn.now + 290))
    }),
    ("the third account has room", |drawn| {
        drawn.third.is_some() && drawn.reads(2, 10, Some(drawn.now + 290))
    }),
    ("auto", |drawn| drawn.sets("auto")),
    ("never", |drawn| drawn.sets("never")),
    ("ask", |drawn| drawn.sets("ask")),
    ("the reset that the item named comes", |drawn| {
        drawn.passes(0)
    }),
    ("seven minutes after that", |drawn| drawn.passes(7)),
    ("an hour passes", |drawn| drawn.turns_to(drawn.now + 60)),
    ("the reset moves on by a moment", |drawn| drawn.moves(3)),
    ("the reset slides on", |drawn| drawn.moves(40)),
    ("the reset jumps back", |drawn| drawn.moves(-30)),
    ("the window begins anew", |drawn| drawn.begins_anew()),
    ("the clock is set back by a moment", |drawn| {
        drawn.turns_to(drawn.now - 3)
    }),
    ("the clock is set back by an hour", |drawn| {
        drawn.turns_to(drawn.now - 60)
    }),
    ("the person overturns the rule", |drawn| drawn.overturns()),
];

/// The changes that matter most to an item and its answer: every second drawn world takes its own from these.
const TELLING: &[&str] = &[
    "the next account is used up",
    "the reset slides on",
    "the reset that the item named comes",
    "seven minutes after that",
    "the clock is set back by an hour",
    "the first account leaves",
    "the first account comes back",
    "the next account leaves",
];

/// The orders of changes that had work paid for without a word of the person, before the daemon held them.
const FOUND: &[&[&str]] = &[
    &["the next account leaves"],
    &["the next account is skipped"],
    &["the next account is skipped for half an hour"],
    &[
        "the next account is used up",
        "the clock is set back by an hour",
    ],
    &[
        "the reset slides on",
        "the next account is used up",
        "the reset that the item named comes",
    ],
    &[
        "the reset slides on",
        "the next account is used up",
        "seven minutes after that",
    ],
    &[
        "the next account is used up",
        "seven minutes after that",
        "the clock is set back by an hour",
    ],
    &[
        "the next account is used up",
        "the first account leaves",
        "the first account comes back",
    ],
];

impl Drawn {
    /// The first account is used up, its window has this reset, and the person is asked: nobody answers, or the
    /// person does or a rule of theirs, by this option.
    fn new(
        window: &LimitWindow,
        named: Option<i64>,
        answer: Option<(u32, bool)>,
        third: Option<Third>,
    ) -> Self {
        let mut world = World::new("orders-paid", FILE);
        if let Some((provider, behind)) = third {
            world.joins(provider, behind);
        }
        world.says(FIRST, window.clone(), 97, named);
        let free = third.filter(|(provider, _)| *provider == "openai");
        assert_eq!(world.starts(), free.map(|_| account(THIRD)));
        match answer {
            Some((choice, true)) => world.rules(Some(choice)),
            Some((choice, false)) => world.answers(Some(choice)),
            None => {}
        }
        let file = world.home.folder().join("accounts.toml");
        let length = limits::length(window).map(|length| {
            i64::try_from(length.as_millis() / 60_000).unwrap_or_else(|_| panic!("a length"))
        });
        Self {
            file: std::fs::read_to_string(file).unwrap_or_else(|error| panic!("{error}")),
            world,
            now: 0,
            written: [0].into(),
            between: "ask",
            listed: [true; 2],
            skip: None,
            window: window.clone(),
            length,
            third,
            reads: [vec![(0, 97, named)], Vec::new(), Vec::new()],
            to_third: false,
            asked: 0,
            named,
            answer: answer.map(|(choice, _)| choice),
            by_rule: answer.is_some_and(|(_, by_rule)| by_rule),
            waited: answer.is_some_and(|(choice, _)| Some(choice) == WAIT),
        }
    }

    /// The clock stands at a minute.
    fn turns_to(&mut self, minute: i64) -> bool {
        self.now = minute;
        self.world.now(minute);
        true
    }

    /// A time for a word of the person, which comes after everything that was written, as the daemon writes it.
    fn says(&mut self) {
        self.now = self.now.max(self.written.last().copied().unwrap_or(0));
        self.writes();
    }

    /// The next minute in which nothing was written.
    fn writes(&mut self) {
        while !self.written.insert(self.now) {
            self.now += 1;
        }
        self.world.now(self.now);
    }

    fn reads(&mut self, of: usize, percent: u32, resets: Option<i64>) -> bool {
        self.writes();
        let window = [&self.window, &FIVE, &FIVE][of].clone();
        self.world
            .says([FIRST, SECOND, THIRD][of], window, percent, resets);
        self.reads[of].push((self.now, percent, resets));
        true
    }

    /// The harness names another reset of the window, by so many minutes from the one in force.
    fn moves(&mut self, by: i64) -> bool {
        let resets = self.latest(0).and_then(|(_, _, resets)| resets);
        let Some(to) = resets.filter(|resets| *resets > self.now) else {
            return false;
        };
        to + by > self.now + 9 && self.reads(0, 97, Some(to + by))
    }

    /// Once the reset came, the harness reads the next window as used up too.
    fn begins_anew(&mut self) -> bool {
        let resets = self.latest(0).and_then(|(_, _, resets)| resets);
        let to = resets.map(|resets| resets + self.length.unwrap_or(24 * 60));
        let came = resets.is_some_and(|resets| resets <= self.now);
        came && to.is_some_and(|to| to > self.now + 9) && self.reads(0, 97, to)
    }

    /// The clock goes on to so many minutes after the reset that the item named.
    fn passes(&mut self, more: i64) -> bool {
        let to = self.named.map(|named| named + more);
        to.is_some_and(|to| to > self.now && self.turns_to(to))
    }

    fn sets(&mut self, between: &'static str) -> bool {
        std::mem::replace(&mut self.between, between) != between && self.files()
    }

    fn lists(&mut self, of: usize, listed: bool) -> bool {
        std::mem::replace(&mut self.listed[of], listed) != listed && self.files()
    }

    /// The person skips the next account, for good or for so many minutes.
    fn skips(&mut self, minutes: Option<i64>) -> bool {
        self.says();
        let until = minutes.map(|minutes| self.now + minutes);
        self.world.skips(SECOND, true, until);
        self.skip = Some(until);
        true
    }

    fn takes_back(&mut self) -> bool {
        if self.skip.take().is_none() {
            return false;
        }
        self.says();
        self.world.skips(SECOND, false, None);
        true
    }

    /// The person writes their file as it is to stand.
    fn files(&mut self) -> bool {
        let file = self.world.home.folder().join("accounts.toml");
        let was = std::fs::read_to_string(file).unwrap_or_else(|error| panic!("{error}"));
        let between = format!("\"{}\"", self.between);
        let to = self.file.replace("\"ask\"", &between);
        self.world.edits(&[(&was, &to)]);
        for (listed, name) in self.listed.into_iter().zip(["first-max", "second-max"]) {
            if !listed {
                self.world.drops(name);
            }
        }
        true
    }

    /// The person answers an item that a rule answered by the option to wait.
    fn overturns(&mut self) -> bool {
        let waits = self.world.inbox().waiting().len() == 1;
        if !(waits && self.by_rule && self.answer == WAIT) {
            return false;
        }
        self.says();
        self.world.answers(CONTINUE);
        (self.answer, self.by_rule, self.waited) = (CONTINUE, false, false);
        true
    }

    /// The daemon closes what is over and starts a session, which may raise an item.
    fn ticks(&mut self) {
        self.writes();
        if self.by_rule && self.closes() {
            // The answer of a rule ends with its item.
            (self.answer, self.by_rule, self.waited) = (None, false, false);
        }
        self.world.withdraws();
        self.world.expires();
        let before = self.world.inbox().entries();
        self.world.starts();
        let all = self.world.inbox().entries();
        let is_new = |id| before.iter().all(|entry| entry.raised.id != id);
        if let Some(new) = all.iter().find(|entry| is_new(entry.raised.id)) {
            self.asked = self.now;
            let minute = |named: Timestamp| named.unix_millis() - MONDAY;
            let to_third = format!("{:?}", new.raised.kind).contains(THIRD);
            self.to_third = to_third;
            self.named = new.raised.deadline.map(|named| minute(named) / 60_000);
            (self.answer, self.by_rule) = (None, false);
        }
    }

    fn latest(&self, of: usize) -> Option<(i64, u32, Option<i64>)> {
        (self.reads[of].iter().copied()).max_by_key(|(minute, ..)| *minute)
    }

    /// Whether an account is used up, by its latest reading.
    fn full(&self, of: usize) -> bool {
        let length = [self.length, Some(300), Some(300)][of];
        self.latest(of).is_some_and(|(minute, percent, resets)| {
            let ends = resets.or(length.map(|length| minute + length));
            percent >= 90 && ends.is_none_or(|ends| self.now < ends)
        })
    }

    /// Whether the work could go to the next account at all, by what the person set.
    fn usable(&self) -> bool {
        let skips = |until: Option<i64>| until.is_none_or(|until| self.now < until);
        self.listed[1] && !self.skip.is_some_and(skips)
    }

    /// When the period of the window ends that the newest item asked about: with the reset in force, or with the
    /// length of the window. `None` where it is over already: its length has passed, or a reading of more than five
    /// minutes after the item names a reset of the next one.
    fn period(&self) -> Option<i64> {
        let mut readings = self.reads[0].clone();
        readings.sort_unstable();
        let by_length = self.length.map(|length| self.asked + length);
        let end = by_length.max(self.named.map(|named| named + 5));
        if end.is_some_and(|end| end <= self.now) {
            return None;
        }
        let mut until = self.named;
        for (minute, _, resets) in readings {
            if minute <= self.asked {
                continue;
            }
            if until.is_some_and(|until| until <= minute) {
                break;
            }
            let next = end.zip(resets).is_some_and(|(end, resets)| resets > end);
            if next && minute > self.asked + 5 {
                return None;
            }
            until = resets.or(until);
        }
        Some(until.unwrap_or(self.asked + self.length.unwrap_or(7 * 24 * 60)))
    }

    /// Whether that period runs.
    fn runs(&self) -> bool {
        self.period().is_some_and(|until| self.now < until)
    }

    /// Whether the daemon closes the newest item now, where a rule answered it: the account that is used up left the
    /// file, its period is over for five minutes, or a clock that was ahead is set right after a yes.
    fn closes(&self) -> bool {
        let over = self.period().is_none_or(|until| {
            let last = self.named.unwrap_or(until) + 5;
            until <= self.now && last <= self.now
        });
        let ahead = self.named.is_none() && self.answer == CONTINUE && self.asked > self.now + 5;
        !self.listed[0] || over || ahead
    }

    /// Whether the page lets work go to the account that is paid for, where the first account is used up.
    fn may_pay(&self) -> bool {
        let runs = self.runs();
        if runs && self.answer == WAIT {
            return false;
        }
        if self.between == "never" || !(self.to_third || self.usable()) {
            return true;
        }
        if self.usable() && self.has_room(1) {
            return false;
        }
        // After a yes the account that is paid for takes the work once the next one is used up. Where nobody answered
        // it waits for the reset, whatever became of the item.
        self.between == "auto" || self.answer == CONTINUE || !runs
    }

    /// Whether an account has room for sure. After the clock was set back, a reading of a time to come leaves that
    /// open.
    fn has_room(&self, of: usize) -> bool {
        let known = self.reads[of]
            .iter()
            .all(|(minute, ..)| *minute <= self.now);
        known && !self.full(of)
    }

    /// Whether the page lets the work stand still with no question to the person: after an answer to wait, and where
    /// nobody answered and everything that is left would be paid for.
    fn may_stand(&self) -> bool {
        let room =
            (self.usable() && self.has_room(1)) || (self.third.is_some() && self.has_room(2));
        self.waited || (self.between == "ask" && self.answer.is_none() && !room)
    }

    /// Where a new session goes, and an agent that runs on the first account.
    fn goes(&self) -> [Goes; 2] {
        let asked = |raise: bool| {
            let entries = self.world.inbox().entries();
            raise || entries.iter().any(|entry| entry.state() == State::Open)
        };
        let new = match self.world.asks(choose) {
            Choice::Use(chosen) => Goes::To(chosen.account),
            Choice::Ask {
                meanwhile: Some(chosen),
                ..
            } => Goes::To(chosen.account),
            Choice::Ask { raise, .. } if asked(raise) => Goes::Asks,
            _ => Goes::Nowhere,
        };
        let agent = match self
            .world
            .asks(|order, now| moving(order, account(FIRST), now))
        {
            Moving::Go { to, .. } => Goes::To(to.account),
            Moving::Stay => Goes::To(account(FIRST)),
            Moving::Ask { raise, .. } if asked(raise) => Goes::Asks,
            Moving::Ask { .. } | Moving::Hold { .. } => Goes::Nowhere,
        };
        [new, agent]
    }

    /// Changes the world, and says whether nothing is paid for that the page does not allow, at once and after the
    /// daemon looked, or `None` where there was nothing to change.
    fn after(
        &mut self,
        change: fn(&mut Self) -> bool,
        looks: bool,
        paid: &mut usize,
    ) -> Option<bool> {
        if !change(self) {
            return None;
        }
        if !self.holds(paid) {
            return Some(false);
        }
        if looks {
            self.ticks();
        }
        Some(self.holds(paid))
    }

    /// Whether the page allows where the work goes: to the account that is paid for, and nowhere with nobody asked.
    fn holds(&self, paid: &mut usize) -> bool {
        if !(self.listed[0] && self.full(0)) {
            return true;
        }
        let goes = self.goes();
        if goes.contains(&Goes::Nowhere) && !self.may_stand() {
            return false;
        }
        if !goes.contains(&Goes::To(account(PAID))) {
            return true;
        }
        *paid += 1;
        self.may_pay()
    }
}

/// Where work goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    To(AccountId),
    /// It waits, and the person is asked.
    Asks,
    /// It waits, and nobody is asked.
    Nowhere,
}

/// The answers that a drawn world begins with: none, and each option by the person or by a rule.
const ANSWERS: [Option<(u32, bool)>; 5] = [
    None,
    Some((0, false)),
    Some((0, true)),
    Some((1, false)),
    Some((1, true)),
];

/// Work goes to an account that is paid for only where a word of the person, a standing rule or a setting allows it,
/// and nothing that is free to go stands still while nobody is asked. Each of these orders of changes once broke the
/// first of the two, and each is held with a third subscription in the order too.
#[test]
fn nothing_is_paid_for_after_a_change_that_once_had_it_so() {
    let mut paid = 0;
    for window in [FIVE, WEEK, reported()] {
        for (named, answer, third) in [Some(240), None]
            .into_iter()
            .flat_map(|named| ANSWERS.map(|one| (named, one)))
            .flat_map(|(named, answer)| {
                [THIRDS[0], THIRDS[1], THIRDS[4]].map(|third| (named, answer, third))
            })
        {
            for names in FOUND {
                let mut drawn = Drawn::new(&window, named, answer, third);
                for name in *names {
                    let step = STEPS.iter().find(|(one, _)| one == name);
                    let (_, change) = step.unwrap_or_else(|| panic!("{name}"));
                    assert_ne!(
                        drawn.after(*change, true, &mut paid),
                        Some(false),
                        "{window:?}, the reset {named:?}, the answer {answer:?}, {third:?}: {name} of {names:?}"
                    );
                }
            }
        }
    }
    assert!(paid > 0, "nothing was paid for");
}

/// The same, over orders of up to three changes that are drawn.
#[test]
fn nothing_is_paid_for_without_a_word_and_nothing_that_is_free_to_go_stands_still() {
    let mut paid = 0;
    let mut wrong: Vec<String> = Vec::new();
    for seed in 0..600_u64 {
        let mut state = seed + 1;
        let mut draws = |of: usize| {
            // The generator of Lehmer, which needs no crate.
            state = state * 48_271 % 2_147_483_647;
            usize::try_from(state).unwrap_or(0) % of
        };
        draws(1);
        let window = [FIVE, WEEK, reported()][draws(3)].clone();
        let named = [Some(240), Some(30), None][draws(3)];
        let answer = ANSWERS[draws(ANSWERS.len())];
        let third = THIRDS[draws(THIRDS.len())];
        let mut drawn = Drawn::new(&window, named, answer, third);
        let mut case =
            format!("{seed}: {window:?}, the reset {named:?}, the answer {answer:?}, {third:?}");
        let mut left = 3;
        for _ in 0..30 {
            let telling = TELLING[draws(TELLING.len())];
            let (name, change) = match STEPS.iter().find(|(one, _)| *one == telling) {
                Some(step) if seed % 2 == 0 => *step,
                _ => STEPS[draws(STEPS.len())],
            };
            let looks = draws(4) > 0;
            let held = if left > 0 {
                drawn.after(change, looks, &mut paid)
            } else {
                None
            };
            let Some(held) = held else {
                continue;
            };
            left -= 1;
            case = format!("{case}, {name} (looks: {looks})");
            if !held {
                wrong.push(format!("{case}, at {}", drawn.now));
                break;
            }
        }
    }
    wrong.sort_by_key(String::len);
    wrong.truncate(12);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(paid > 100, "{paid}");
}

/// An item that the order raises asks something at that moment: whatever was read before, from which source, and
/// wherever the clock was set, it is not closed by the same look. One that were would be raised again with each
/// launch.
#[test]
fn an_item_is_not_over_as_it_is_raised() {
    let mut raised = 0;
    for seed in 0..400_u64 {
        let mut state = seed + 1;
        let mut draws = |of: u64| {
            // The generator of Lehmer, which needs no crate.
            state = state * 48_271 % 2_147_483_647;
            state % of
        };
        let rules = [
            "when_all_used = \"ask\"",
            "when_all_used = \"ask\"\nstrategy = \"most-headroom\"",
            "when_all_used = \"ask\"\nbetween_subscriptions = \"never\"",
        ][usize::try_from(draws(3)).unwrap_or(0)];
        let mut world = World::new("orders-drawn", rules);
        let mut minute = 0_i64;
        for _ in 0..12 {
            let some = |of: u64| i64::try_from(of).unwrap_or(0);
            minute += some(draws(100)) - 25;
            world.now(minute);
            let percent = [3, 50, 89, 90, 93, 96, 99][usize::try_from(draws(7)).unwrap_or(0)];
            let resets = (draws(3) > 0).then(|| minute + 1 + some(draws(290)));
            let window = [FIVE, WEEK, reported()][usize::try_from(draws(3)).unwrap_or(0)].clone();
            let of = if draws(3) == 0 { SECOND } else { FIRST };
            if of == FIRST && window == FIVE && draws(2) == 0 {
                let session = u32::try_from(draws(2)).unwrap_or(0) + 1;
                world.status(session, percent, resets);
            } else {
                let source = if draws(4) == 0 {
                    Source::LaunchStream
                } else {
                    Source::StatusLine
                };
                world.observes(source, of, window, percent, resets);
            }
            world.withdraws();
            world.expires();
            let paid = draws(2) == 0;
            let asks = world.asked_by(&|id| paid || id != account(PAID), choose);
            if let Choice::Ask {
                question,
                raise: true,
                ..
            } = asks
            {
                world.raises(&question);
                raised += 1;
                assert_eq!(
                    world.withdraws(),
                    0,
                    "seed {seed}, minute {minute}: {question:?}"
                );
            }
        }
    }
    assert!(raised > 200, "{raised}");
}

/// A session that waits says an old share at a new time. It ends no question, as it changes nothing of what
/// the list of the accounts shows.
#[test]
fn an_old_share_of_a_session_that_waits_ends_no_question() {
    let mut world = World::new("orders-old-share", "");
    world.status(1, 50, None);
    world.now(1).status(2, 97, None);
    assert_eq!(world.starts(), None);
    for minute in [10, 20, 30] {
        world.now(minute).status(1, 50, None);
        assert_eq!(world.withdraws(), 0, "minute {minute}");
        assert_eq!(world.starts(), None);
        assert_eq!(world.items(), 1, "minute {minute}");
    }
    // The largest share is one of its own reset: a low one that names a reset is of the next window.
    world.now(40).status(1, 3, Some(290));
    let low = world.last();
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.cause(0), low);
}

/// A look has the statuses of all sessions walked once, and asks the projection once for the windows of an
/// account and once for the readings of a window, however many items the inbox holds.
#[test]
fn a_look_reads_each_window_once_whatever_the_inbox_holds() {
    let mut world = World::new("orders-reads", "");
    let reads = |world: &World| {
        world.looks(|look, inbox| {
            let _ = Known::at(look, inbox);
            let _ = over(look, inbox);
            look.reads()
        })
    };
    world.reads(FIRST, FIVE, 97, 240);
    let question = match world.asks(choose) {
        Choice::Ask { question, .. } => question,
        choice => panic!("{choice:?}"),
    };
    // The three accounts, and the one window that was read.
    let once = ReadsOfLook { walks: 1, asks: 4 };
    assert_eq!(reads(&world), once);
    // Items about the step, and items about the whole order.
    let mut whole = question.clone();
    whole.move_to = None;
    for minute in 0..20 {
        world.now(minute).raises(&question);
        world.raises(&whole);
    }
    assert_eq!(world.items(), 40);
    assert_eq!(reads(&world), once);
    // Once their window is over no reading is asked for their sake.
    world.now(400);
    let of_items = world.looks(|look, inbox| {
        assert_eq!(over(look, inbox).len(), 0, "they go with their deadline");
        look.reads()
    });
    assert_eq!(of_items, ReadsOfLook::default());
}

/// The person leaves an account out until a time, or until they take it back, and no reading changes that.
/// The last word holds.
#[test]
fn a_skipped_account_takes_no_work_until_its_end_or_until_it_is_taken_back() {
    let mut world = World::new("orders-skip", "");
    world.skips(FIRST, true, Some(60));
    assert_eq!(world.starts(), Some(account(SECOND)));
    assert_eq!(world.items(), 0, "the person's own word asks nothing");
    let [first, second, _] = &world.states(&[])[..] else {
        panic!("three accounts");
    };
    assert_eq!(
        (first, second),
        (
            &AccountState::Skipped {
                until: Some(at(60))
            },
            &AccountState::InUse {}
        )
    );
    world.now(59);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(60);
    assert_eq!(world.starts(), Some(account(FIRST)));

    world.skips(FIRST, true, None);
    world.now(40_000);
    assert_eq!(world.starts(), Some(account(SECOND)));
    world.now(40_001).skips(FIRST, false, None);
    assert_eq!(world.starts(), Some(account(FIRST)));

    // The last word is the one of the latest time, wherever it stands in the log.
    world.now(40_003).skips(FIRST, true, None);
    world.now(40_002).skips(FIRST, false, None);
    world.now(40_004);
    assert_eq!(world.starts(), Some(account(SECOND)));
}

/// An item that waits goes once the person skips the account that the work would move to, and the order asks
/// about the one that is next now. One about the whole order goes once a skip that left no account ends, by the
/// person's word or by its own time.
#[test]
fn an_item_goes_with_a_skip_and_with_the_end_of_one() {
    let mut world = World::new("orders-skip-next", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.now(5).skips(PAID, true, None);
    assert_eq!(world.withdraws(), 0, "the item names another account");
    world.now(10).skips(SECOND, true, Some(20));
    let skipped = world.last();
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.cause(0), skipped);
    // Once the skip is over, the same step is asked about anew, and an ended skip closes nothing.
    world.now(20);
    assert_eq!(world.starts(), None);
    assert_eq!(world.items(), 2);
    assert_eq!(world.withdraws(), 0);
    // An answer is no item that waits. The one to wait is about the account that is left, so it holds the work
    // back from the account that would pay as well.
    world.answers(WAIT);
    world.now(25).skips(SECOND, true, None);
    world.skips(PAID, false, None);
    assert_eq!(world.withdraws(), 0);
    let asks = world.asks(choose);
    assert!(matches!(asks, Choice::Hold { .. }), "{asks:?}");

    // One that expired before its window holds the work no longer either.
    let mut world = World::new("orders-skip-expired", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.now(100).reads(FIRST, FIVE, 98, 290);
    world.reads(SECOND, FIVE, 97, 300);
    world.now(240);
    assert_eq!(world.expires(), 1);
    world.now(250);
    assert_eq!(world.starts(), None);
    world.skips(SECOND, true, None);
    assert_eq!(world.starts(), Some(account(PAID)));

    // The answer to wait that a standing rule gave holds as well, and its item goes with the window.
    let mut world = World::new("orders-skip-rule", "");
    world.reads(FIRST, FIVE, 97, 240);
    assert_eq!(world.starts(), None);
    world.rules(WAIT);
    world.now(5).skips(SECOND, true, None);
    assert_eq!(world.withdraws(), 0);
    assert_eq!((world.starts(), world.items()), (None, 1));
    world.now(246);
    assert_eq!(world.withdraws(), 1);
    assert_eq!(world.starts(), Some(account(FIRST)));

    for until in [None, Some(30)] {
        let mut world = World::new("orders-skip-whole", "when_all_used = \"ask\"");
        world.now(-10).skips(SECOND, true, until);
        world.now(0).reads(FIRST, FIVE, 97, 240);
        let unpaid = |world: &World| world.asked_by(&|id| id != account(PAID), choose);
        let asks = unpaid(&world);
        let Choice::Ask {
            question,
            raise: true,
            ..
        } = &asks
        else {
            panic!("{asks:?}");
        };
        assert_eq!(question.move_to, None);
        world.raises(question);
        world.now(29);
        assert_eq!(world.withdraws(), 0, "{until:?}");
        world.now(30);
        if until.is_none() {
            // The same word once more changes nothing.
            world.skips(SECOND, true, None);
            assert_eq!(world.withdraws(), 0);
            world.now(31).skips(SECOND, false, None);
        }
        let word = world.last();
        assert_eq!(world.withdraws(), 1, "{until:?}");
        if until.is_none() {
            assert_eq!(world.cause(0), word);
        } else {
            let state = world.inbox().entries()[0].state();
            assert!(matches!(state, State::Expired { .. }), "{state:?}");
        }
        // The step to that account is asked about now, by the one item that waits.
        assert_eq!(world.starts(), None);
        assert_eq!(world.inbox().waiting().len(), 1);
    }
}

/// A subscription that was skipped and used up as the item about the whole order was raised is back once both are over,
/// and the withdrawal names what came later: the reading, or the word that took the skip back.
#[test]
fn an_item_of_the_whole_order_names_what_gave_the_account_back_at_last() {
    for skip_ends_last in [true, false] {
        let mut world = World::new("orders-skip-and-used", "when_all_used = \"ask\"");
        world.now(-10).skips(SECOND, true, None);
        world.reads(SECOND, FIVE, 97, 240);
        world.now(0).reads(FIRST, FIVE, 97, 240);
        let Choice::Ask { question, .. } = world.asked_by(&|id| id != account(PAID), choose) else {
            panic!("the work has no account");
        };
        assert_eq!(question.move_to, None);
        world.raises(&question);
        for (minute, is_skip) in [(10, !skip_ends_last), (20, skip_ends_last)] {
            assert_eq!(
                world.withdraws(),
                0,
                "{skip_ends_last}: one of the two still holds"
            );
            world.now(minute);
            if is_skip {
                world.skips(SECOND, false, None);
            } else {
                world.reads(SECOND, FIVE, 10, 300);
            }
        }
        let later = world.last();
        assert_eq!(world.withdraws(), 1, "{skip_ends_last}");
        assert_eq!(world.cause(0), later, "{skip_ends_last}");
    }
}

/// A word on a skip that was given before the clock was set back has a later time than an item that came after it.
/// The item about the whole order goes all the same with the end of that skip. An account that was skipped only
/// after the item brings nothing back.
#[test]
fn an_item_goes_with_the_end_of_a_skip_of_before_the_clock_was_set_back() {
    let me = person();
    for (skipped, until) in [(60, None), (60, Some(20)), (2, None)] {
        let case = format!("skipped at {skipped}, until {until:?}");
        let mut world = World::new("orders-skip-set-back", "when_all_used = \"ask\"");
        let was_before = skipped == 60;
        if was_before {
            world.now(skipped).skips(SECOND, true, until);
        }
        world.now(1).reads(FIRST, FIVE, 97, 240);
        let profiled = |id| id == account(FIRST) || (was_before && id == account(SECOND));
        let Choice::Ask { question, .. } = world.asked_by(&profiled, choose) else {
            panic!("the work has no account");
        };
        assert_eq!(question.move_to, None, "{case}");
        world.raises(&question);
        if !was_before {
            world.now(skipped).skips(SECOND, true, until);
        }
        world.now(10);
        assert_eq!(world.withdraws(), 0, "{case}");
        world.now(20);
        if until.is_none() {
            let body = SkipBody {
                account: account(SECOND),
                skipped: false,
                until: None,
            };
            let job = world.asks_to_skip(body, Some(&me));
            assert_eq!(world.runs(job), Ok(()));
        }
        assert_eq!(world.withdraws(), usize::from(was_before), "{case}");
    }
}

/// Only an account that was skipped as the item was raised comes back by the end of a skip: one whose skip was
/// taken back before that had headroom all the time, and the work could not use it.
#[test]
fn an_item_stays_where_a_skip_had_ended_before_it() {
    let mut world = World::new("orders-skip-before", "when_all_used = \"ask\"");
    world.now(-10).skips(SECOND, true, None);
    world.now(-5).skips(SECOND, false, None);
    world.now(0).reads(FIRST, FIVE, 97, 240);
    let Choice::Ask { question, .. } = world.asked_by(&|id| id == account(FIRST), choose) else {
        panic!("the work has no account");
    };
    assert_eq!(question.move_to, None);
    world.raises(&question);
    world.now(5);
    assert_eq!(world.withdraws(), 0);
}

/// The text of an event with another value in one of its fields: the event that comes again under its id.
fn again(text: &str, change: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut event = serde_json::from_str(text).unwrap_or_else(|error| panic!("{error}"));
    change(&mut event);
    event.to_string()
}

/// What the two projections say depends on the events alone, in whatever order they come and also where one
/// comes again with another text.
#[test]
fn the_skips_and_the_newest_decisions_depend_on_no_order_of_arrival() {
    let store = || MemoryStore::new(StoreId::new(Draw::given(at(0), [5; 10])));
    let mut world = World::new("orders-arrival-skips", "");
    world.skips(FIRST, true, None);
    world.now(1).skips(FIRST, false, None);
    world.now(1).skips(SECOND, true, Some(60));
    let mut log = world.log.clone();
    log.push(again(&log[1], |event| {
        event["data"]["skipped"] = true.into()
    }));
    let says = |skips: &Skips| [FIRST, SECOND].map(|of| (skips.of(account(of)), skips.clone()));
    check_order_of_arrival(store, Skips::default, says, &log);
    // A word counts by its own time, and not by its place or by when its id was made.
    let earlier = again(&log[1], |event| event["at"] = serde_json::json!(at(-5)));
    let mut kept = store();
    let taken = kept.append(vec![log[0].clone(), earlier]);
    assert!(taken.is_ok_and(|taken| taken.len() == 2));
    let mut skips = Skips::default();
    rebuild(&mut skips, &kept.reader()).unwrap_or_else(|error| panic!("{error}"));
    let skip = skips.of(account(FIRST));
    assert!(
        skip.is_some(),
        "the word that took it back is the earlier one"
    );

    let mut world = World::new("orders-arrival-last", "");
    world.decides(FIRST, 20, session('1'));
    world.decides(FIRST, 10, session('2'));
    world.decides(SECOND, 30, session('3'));
    let earlier = serde_json::json!(at(5));
    for change in ["account", "time"] {
        let mut log = world.log.clone();
        log.push(again(&log[0], |event| {
            if change == "time" {
                event["at"] = earlier.clone();
            } else {
                let placement = &mut event["data"]["placement"];
                placement["account"]["account"] = SECOND.into();
            }
        }));
        check_order_of_arrival(store, Lasts::default, Lasts::clone, &log);
    }
}

/// What the list says of each account while its window fills: the question before and after it has its
/// item, the sessions that end on the account, the account that is used up once none runs there, and those
/// that are held.
#[test]
fn the_list_says_what_each_account_is_used_for() {
    let mut world = World::new("orders-states", "");
    assert_eq!(
        world.states(&[]),
        [
            AccountState::InUse {},
            AccountState::Fallback {},
            AccountState::Fallback {}
        ]
    );
    world.reads(FIRST, FIVE, 97, 240);
    // The step is asked about before anybody raised its question. What stands behind it is held.
    assert_eq!(
        world.states(&[])[1..],
        [AccountState::Asking { item: None }, AccountState::Held {}]
    );
    assert_eq!(world.starts(), None);
    let [item] = &world.inbox().waiting()[..] else {
        panic!("one item waits");
    };
    let item = Some(item.raised.id);
    let (window, resets_at) = (FIVE, Some(at(240)));
    assert_eq!(
        world.states(&[FIRST])[..2],
        [
            AccountState::Draining {
                window: window.clone(),
                resets_at
            },
            AccountState::Asking { item }
        ]
    );
    world.now(5).answers(CONTINUE);
    assert_eq!(
        world.states(&[SECOND])[..2],
        [
            AccountState::UsedUp { window, resets_at },
            AccountState::InUse {}
        ]
    );

    // The next period asks about the same step anew: the account names that item, not the answered one.
    world.now(300).reads(FIRST, FIVE, 97, 540);
    assert_eq!(world.starts(), None);
    let [again] = &world.inbox().waiting()[..] else {
        panic!("one item waits");
    };
    let again = Some(again.raised.id);
    assert_ne!(again, item);
    assert_eq!(world.states(&[])[1], AccountState::Asking { item: again });
    // The person waits: nobody is asked any more, and no other account takes the work.
    world.now(305).answers(WAIT);
    let held = [AccountState::Held {}, AccountState::Held {}];
    assert_eq!(world.states(&[])[1..], held);

    // The account that the item asks about is used up as well while it waits. The step to the one behind it is
    // asked about by an item of its own, and not by the one about the step before.
    let mut behind = World::new("orders-states-behind", "");
    behind.rewrites(&|text| text.replace("kind = \"api\"", "kind = \"subscription\""));
    behind.reads(FIRST, FIVE, 97, 240);
    assert_eq!(behind.starts(), None);
    behind.now(5).reads(SECOND, FIVE, 97, 240);
    assert_eq!(behind.inbox().waiting().len(), 1);
    assert_eq!(behind.states(&[])[2], AccountState::Asking { item: None });

    let mut never = World::new("orders-states-never", "between_subscriptions = \"never\"");
    never.reads(FIRST, FIVE, 97, 240);
    assert_eq!(
        never.states(&[])[1..],
        [AccountState::Held {}, AccountState::InUse {}]
    );
}

/// The newest decision on an account, by its time and not by its place in the log, and none for an account
/// that the router never chose.
#[test]
fn the_newest_decision_on_an_account_is_kept_with_its_reason() {
    let mut world = World::new("orders-last", "");
    world.decides(FIRST, 20, session('1'));
    world.decides(FIRST, 10, session('2'));
    world.decides(SECOND, 30, session('3'));
    let lasts: Lasts = world.projected();
    let last = |of: &str| lasts.of(account(of)).map(|last| (last.at, last.session));
    assert_eq!(last(FIRST), Some((at(20), session('1'))));
    assert_eq!(last(SECOND), Some((at(30), session('3'))));
    assert_eq!(last(PAID), None);
    let of = lasts.of(account(FIRST)).map(|last| &last.decided.placement);
    let named = of.and_then(|placement| placement.account.clone());
    let listed = AccountRef::Listed {
        account: account(FIRST),
    };
    assert_eq!(named, Some(listed));

    // The list of the accounts says both, each at its own account.
    let ordered = world.known().ordered(&lasts, &|_| false, world.clock.now());
    let said: Vec<_> = ordered
        .into_iter()
        .map(|one| (one.account, one.state, one.last.map(|last| last.session)))
        .collect();
    let fallback = || Some(AccountState::Fallback {});
    assert_eq!(
        said,
        [
            (
                account(FIRST),
                Some(AccountState::InUse {}),
                Some(session('1'))
            ),
            (account(SECOND), fallback(), Some(session('3'))),
            (account(PAID), fallback(), None)
        ]
    );
}

fn session(last: char) -> SessionId {
    let id = format!("019af463-8f9b-7007-8203-04050607080{last}");
    id.parse().unwrap_or_else(|_| panic!("a session"))
}

const DECIDED: &str = r#"{"placement":{"harness":"claude-code","node":"ID","workspace":"ID","tier":"deep","model":"model-a","effort":null,"account":{"kind":"listed","account":"ACCOUNT"},"reason":{"harness":{"kind":"rule","rule":"every","project":null},"tier":{"kind":"rule","rule":"every","project":null},"downgraded_from":null,"account":{"kind":"person","person":"ID"},"node":{"kind":"person","person":"ID"},"workspace":{"kind":"kept"}}},"level":"enforce"}"#;

/// The files of the system, but for a hand that changes the accounts file right after Hive wrote its new
/// text beside it.
enum Odd {
    Meddled,
    /// The disk is full, which leaves half a file.
    Full,
}

/// Writes a new order into the file of a home by a command that is taken.
fn written(
    files: &dyn Files,
    home: &Path,
    order: &[AccountId],
    seen: &[AccountId],
) -> Result<Vec<AccountId>, Unwritten> {
    file::write(files, home, order, seen, &|| true)
}

impl Files for Odd {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        OsFiles.read(path)
    }
    fn link(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        OsFiles.link(path)
    }
    fn create(&self, _: &Path, _: &[u8], _: Option<&Path>) -> io::Result<()> {
        panic!("the new file is its owner's alone at first")
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        OsFiles.rename(from, to)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        OsFiles.remove(path)
    }
    fn folder(&self, _: &Path) -> io::Result<()> {
        panic!("no folder is made")
    }
    fn remove_folder(&self, _: &Path) -> io::Result<()> {
        panic!("no folder is removed")
    }
    fn resolve(&self, _: &Path) -> Option<PathBuf> {
        panic!("no folder is resolved")
    }
    fn is_file(&self, _: &Path) -> bool {
        panic!("no other file is looked for")
    }
    fn rights(&self, path: &Path) -> io::Result<Option<Rights>> {
        OsFiles.rights(path)
    }
    fn create_own(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if matches!(self, Self::Full) {
            OsFiles.create_own(path, &bytes[..bytes.len() / 2])?;
            return Err(io::ErrorKind::StorageFull.into());
        }
        OsFiles.create_own(path, bytes)?;
        let file = path.with_file_name("accounts.toml");
        let mut text = std::fs::read(&file)?;
        text.extend_from_slice(b"# the person's\n");
        std::fs::write(&file, text)
    }
    fn put_rights(&self, path: &Path, rights: &Rights) -> io::Result<()> {
        OsFiles.put_rights(path, rights)
    }
    fn folders(&self, _: &Path) -> io::Result<Vec<String>> {
        panic!("no folder is listed")
    }
    fn hold(&self, _: &Path) -> Result<Box<dyn Held + '_>, NotHeld> {
        panic!("no lock is taken")
    }
}

/// A new order holds for the next session and changes the one key of the file. A file that is a link, that
/// does not read, that somebody changed or that is not there stays as it is.
#[test]
fn a_new_order_is_written_into_the_file_of_the_person_and_nothing_else_is() {
    let mut world = World::new("orders-file", "rotate_at = \"96%\" # mine");
    let home = world.home.folder().to_owned();
    let path = home.join("accounts.toml");
    let text = || std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    let was = text();
    let [first, second, paid] = [FIRST, SECOND, PAID].map(account);
    let seen = [first, second, paid];
    let new = [second, paid, first];

    let left = |why: Result<Vec<AccountId>, Unwritten>, expect| {
        assert_eq!(why, Err(expect));
        assert_eq!(text(), was, "{expect:?}");
        let beside = path.with_file_name("accounts.toml.hive-new");
        assert!(!beside.exists(), "{expect:?}");
    };
    left(
        written(&OsFiles, &home, &new, &new),
        Unwritten::Order(NotReordered::Changed),
    );
    left(
        written(&OsFiles, &home, &seen, &seen),
        Unwritten::Order(NotReordered::Same),
    );
    left(written(&Odd::Full, &home, &new, &seen), Unwritten::System);
    left(
        file::write(&OsFiles, &home, &new, &seen, &|| false),
        Unwritten::Refused,
    );
    assert_eq!(
        written(&Odd::Meddled, &home, &new, &seen),
        Err(Unwritten::Changed)
    );
    assert_eq!(text(), format!("{was}# the person's\n"));
    std::fs::write(&path, &was).unwrap_or_else(|error| panic!("{error}"));

    assert_eq!(written(&OsFiles, &home, &new, &seen), Ok(seen.to_vec()));
    let old = "order = [\"first-max\", \"second-max\", \"metered\"]";
    let line = "order = [\"second-max\", \"metered\", \"first-max\"]";
    assert_eq!(text(), was.replace(old, line));
    world.snapshot = load(&every(), &[Root::Home(home.clone())], &Disk);
    assert_eq!(world.snapshot.problems(), []);
    assert_eq!(world.starts(), Some(second));
    // Of two new orders that saw the same one the second is refused.
    assert_eq!(
        written(&OsFiles, &home, &[paid, first, second], &seen),
        Err(Unwritten::Order(NotReordered::Changed))
    );

    // A file that parses and that the registry refuses keeps its last good order in a daemon, so a new one
    // written into it would not hold.
    for mistake in ["rotate_at = \"120%\"", "[use.provider.nobody]"] {
        let wrong = text().replace("rotate_at = \"96%\"", mistake);
        assert_ne!(wrong, text());
        let good = text();
        std::fs::write(&path, &wrong).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            written(&OsFiles, &home, &seen, &new),
            Err(Unwritten::Order(NotReordered::Unread)),
            "{mistake}"
        );
        assert_eq!(text(), wrong);
        std::fs::write(&path, good).unwrap_or_else(|error| panic!("{error}"));
    }

    std::fs::remove_file(&path).unwrap_or_else(|error| panic!("{error}"));
    // Every account is gone then, so what was seen is no longer the list.
    assert_eq!(
        written(&OsFiles, &home, &new, &seen),
        Err(Unwritten::Order(NotReordered::Changed))
    );
    assert_eq!(written(&OsFiles, &home, &[], &[]), Err(Unwritten::None));
    #[cfg(unix)]
    {
        let own = home.join("own.toml");
        std::fs::write(&own, &was).unwrap_or_else(|error| panic!("{error}"));
        std::os::unix::fs::symlink(&own, &path).unwrap_or_else(|error| panic!("{error}"));
        left(written(&OsFiles, &home, &new, &seen), Unwritten::Link);
    }
}

/// The daemon that is asked whose the command is takes a moment, and the person may write the file in it: it is
/// read after that, so what they saved stays. What a daemon that was killed left beside the file goes with the
/// next new order.
#[test]
fn a_new_order_keeps_what_the_person_does_while_the_daemon_judges() {
    let world = World::new("orders-while-judged", "");
    let home = world.home.folder();
    let path = home.join("accounts.toml");
    let beside = path.with_file_name("accounts.toml.hive-new");
    let text = || std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    let puts = |path: &Path, text: &str| {
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
    };
    let was = text();
    let seen = [FIRST, SECOND, PAID].map(account);
    let new = [SECOND, PAID, FIRST].map(account);

    puts(&beside, "half a fi");
    assert_eq!(written(&OsFiles, home, &new, &seen), Ok(seen.to_vec()));
    assert_ne!(text(), was);
    assert!(!beside.exists());
    puts(&path, &was);

    let saved = format!("{was}# saved meanwhile\n");
    let saves = || {
        assert_ne!(text(), saved, "it is asked once");
        puts(&path, &saved);
        true
    };
    let refused = file::write(&OsFiles, home, &new, &seen, &saves);
    assert_eq!(refused, Err(Unwritten::Changed));
    assert_eq!(text(), saved);
    assert!(!beside.exists());

    #[cfg(unix)]
    {
        // The text is the same, so only the look at the link tells it.
        let own = home.join("own.toml");
        let links = || {
            std::fs::rename(&path, &own).unwrap_or_else(|error| panic!("{error}"));
            std::os::unix::fs::symlink(&own, &path).unwrap_or_else(|error| panic!("{error}"));
            true
        };
        let refused = file::write(&OsFiles, home, &new, &seen, &links);
        assert_eq!(refused, Err(Unwritten::Link));
        assert!(path.is_symlink());
        assert_eq!(text(), saved);
        assert!(!beside.exists());
    }
}

/// The file has the rights after a new order that it had before, also where its folder or the process would give a
/// new file others.
#[test]
fn a_new_order_leaves_the_rights_of_the_file_as_they_are() {
    let world = World::new("orders-rights", "");
    let home = world.home.folder();
    let path = home.join("accounts.toml");
    let was = std::fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
    let seen = [FIRST, SECOND, PAID].map(account);
    let new = [SECOND, PAID, FIRST].map(account);
    // Windows may note of a list whose entries came from the folder that it follows the folder, which gives nobody
    // anything.
    let rights = || match OsFiles.rights(&path) {
        Ok(Some(Rights::Descriptor(text))) => {
            Some(Rights::Descriptor(text.replacen("AI(", "(", 1)))
        }
        Ok(rights) => rights,
        Err(why) => panic!("{why}"),
    };
    let holds = |case: &str| {
        let before = rights();
        assert!(before.is_some(), "{case}");
        assert_eq!(written(&OsFiles, home, &new, &seen), Ok(seen.to_vec()));
        assert_eq!(rights(), before, "{case}");
        assert_eq!(written(&OsFiles, home, &seen, &new), Ok(new.to_vec()));
        assert_eq!(rights(), before, "{case}, again");
    };
    holds("as its folder gives them");
    std::fs::remove_file(&path).unwrap_or_else(|error| panic!("{error}"));
    OsFiles
        .create_own(&path, &was)
        .unwrap_or_else(|error| panic!("{error}"));
    holds("its owner's alone");
    #[cfg(unix)]
    for mode in [0o664, 0o400] {
        OsFiles
            .put_rights(&path, &Rights::Mode(mode))
            .unwrap_or_else(|error| panic!("{error}"));
        holds(&format!("{mode:o}"));
    }
}

impl World {
    /// Asks for a skip as an actor.
    fn asks_to_skip(&self, body: SkipBody, actor: Option<&Actor>) -> Result<Job, Problem> {
        let listed = accounts::accounts(&self.snapshot);
        let listed: Vec<AccountId> = listed.iter().map(|one| one.id).collect();
        skip(body, &listed, self.by(actor))
    }

    /// Asks for a new order as an actor.
    fn asks_to_set(
        &self,
        order: &[AccountId],
        seen: &[AccountId],
        actor: Option<&Actor>,
    ) -> Result<Work, Problem> {
        let body = OrderBody {
            order: order.to_vec(),
            seen: seen.to_vec(),
        };
        let home = self.home.folder().to_owned();
        set(body, home, OsFiles, self.by(actor))
    }

    fn by<'a>(&'a self, actor: Option<&'a Actor>) -> Asks<'a> {
        Asks {
            actor,
            node: node(),
            clock: &self.clock,
            entropy: &self.entropy,
        }
    }

    /// Runs the job of a command on the store: whether it was recorded, or the status of its refusal.
    fn runs(&mut self, job: Result<Job, Problem>) -> Result<(), u16> {
        let job = job.unwrap_or_else(|why| panic!("{why:?}"));
        let reader = self.store.reader();
        match job(&mut OverStore::new(&mut self.store, reader)) {
            Ok(Done::Recorded { .. }) => Ok(()),
            Ok(Done::Refused(answer)) => Err(answer.status),
            Err(error) => panic!("{error}"),
        }
    }

    /// Does the work of a new order and runs its job, as [`World::runs`] does.
    fn works(&mut self, work: Result<Work, Problem>) -> Result<(), u16> {
        let work = work.unwrap_or_else(|why| panic!("{why:?}"));
        match work(&|| Ok(())) {
            Ok(job) => self.runs(Ok(job)),
            Err(answer) => Err(answer.status),
        }
    }

    /// What the commands wrote, each with who asked for it.
    fn events(&self) -> Vec<(Option<Actor>, Data)> {
        self.projected::<Commands>().0
    }
}

/// The events of the two kinds of the commands.
#[derive(Default)]
struct Commands(Vec<(Option<Actor>, Data)>);

impl Projection for Commands {
    fn name(&self) -> &'static str {
        "commands"
    }
    fn version(&self) -> u32 {
        1
    }
    fn reads(&self) -> Reads {
        Reads::Kinds(&["account.skip_set", "account.reordered"])
    }
    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            panic!("an event of this build");
        };
        self.0.push((event.actor.clone(), event.data.clone()));
    }
    fn reset(&mut self) {
        self.0.clear();
    }
}

/// A skip is recorded as the person's, and each that the contract refuses writes nothing.
#[test]
fn the_person_skips_an_account_by_a_command_and_no_one_else_does() {
    let mut world = World::new("orders-command-skip", "");
    let me = person();
    let body = |of: &str, skipped, until: Option<i64>| SkipBody {
        account: account(of),
        skipped,
        until: until.map(at),
    };
    let refused = |job: Result<Job, Problem>| job.err().map(|why| why.error);
    let no = Some(ErrorCode::CommandRefused);
    world.now(10);
    for (body, by, why) in [
        (body(FIRST, true, None), None, no),
        (body(FIRST, true, Some(10)), Some(&me), no),
        (body(FIRST, false, Some(20)), Some(&me), no),
        (body(NODE, true, None), Some(&me), Some(ErrorCode::NotFound)),
    ] {
        assert_eq!(refused(world.asks_to_skip(body, by)), why, "{body:?}");
    }
    let agent = Actor::Agent {
        agent: NODE.parse().unwrap_or_else(|_| panic!("an agent")),
    };
    let by_agent = world.asks_to_skip(body(FIRST, true, None), Some(&agent));
    assert_eq!(refused(by_agent), no);
    assert_eq!(world.events(), []);

    let job = world.asks_to_skip(body(FIRST, true, Some(11)), Some(&me));
    assert_eq!(world.runs(job), Ok(()));
    assert_eq!(world.starts(), Some(account(SECOND)));
    world
        .now(10)
        .clock
        .advance(Duration::from_millis(1).unwrap_or(Duration::ZERO));
    let job = world.asks_to_skip(body(FIRST, false, None), Some(&me));
    assert_eq!(world.runs(job), Ok(()));
    assert_eq!(world.starts(), Some(account(FIRST)));
    let said = |skipped, until: Option<i64>| {
        let set = SkipSet {
            account: account(FIRST),
            skipped,
            until: until.map(at),
        };
        (Some(person()), Data::AccountSkipSet(set))
    };
    assert_eq!(
        world.events(),
        [said(true, Some(11)), said(false, None)],
        "each as the person gave it"
    );
}

/// The last word on a skip holds, whatever the clock says: a word that is given once a clock that ran an hour
/// ahead was put right, and one in the very millisecond of the word before it. A word on one account moves the
/// time of no other.
#[test]
fn the_last_word_on_a_skip_holds_where_the_clock_is_not_later() {
    let me = person();
    let body = |of: &str, skipped| SkipBody {
        account: account(of),
        skipped,
        until: None,
    };
    let mut world = World::new("orders-clock-back", "");
    for (minute, skipped) in [(60, true), (61, false), (5, true)] {
        world.now(minute);
        let job = world.asks_to_skip(body(PAID, skipped), Some(&me));
        assert_eq!(world.runs(job), Ok(()));
    }
    world.now(6);
    let job = world.asks_to_skip(body(THIRD, true), Some(&me));
    assert!(job.is_err(), "no account of the list");
    let job = world.asks_to_skip(body(FIRST, true), Some(&me));
    assert_eq!(world.runs(job), Ok(()));
    let skips = world.projected::<Skips>();
    let given = |of: &str| skips.last(account(of)).map(|word| (word.at, word.skip));
    let skip = Some(hive_router::accounts::Skip { until: None });
    let next = at(61).checked_add(Duration::from_millis(1).unwrap_or(Duration::ZERO));
    assert_eq!(given(PAID), next.map(|at| (at, skip)));
    assert_eq!(given(FIRST), Some((at(6), skip)));

    // The last word is found behind more words than one page of the store holds.
    let mut world = World::new("orders-many-words", "");
    for minute in 0..=256 {
        world.now(minute).skips(PAID, minute % 2 == 0, None);
    }
    world.now(5);
    let job = world.asks_to_skip(body(PAID, false), Some(&me));
    assert_eq!(world.runs(job), Ok(()));
    let last = world.projected::<Skips>().last(account(PAID));
    let next = at(256).checked_add(Duration::from_millis(1).unwrap_or(Duration::ZERO));
    assert_eq!(
        last.map(|word| (word.at, word.skip)),
        next.map(|at| (at, None))
    );

    // Of two words in one millisecond the ids decide nothing.
    let mut world = World::new("orders-one-millisecond", "");
    for minute in 0..20 {
        world.now(minute);
        for skipped in [true, false] {
            let job = world.asks_to_skip(body(FIRST, skipped), Some(&me));
            assert_eq!(world.runs(job), Ok(()));
        }
        let skip = world.projected::<Skips>().of(account(FIRST));
        assert_eq!(skip, None, "minute {minute}");
    }
}

/// Of two new orders that saw the same one the first is written and recorded, and the second is refused
/// `409`, since the order that it saw holds no more. A command that is refused writes no event.
#[test]
fn of_two_new_orders_at_once_the_second_is_a_conflict() {
    let mut world = World::new("orders-command-set", "");
    let me = person();
    let [first, second, paid] = [FIRST, SECOND, PAID].map(account);
    let seen = [first, second, paid];
    let refused = |work: Result<Work, Problem>| work.err().map(|why| why.error);
    let no = Some(ErrorCode::CommandRefused);
    assert_eq!(
        refused(world.asks_to_set(&[paid, first, second], &seen, None)),
        no
    );
    let unfit = [&seen[..], &[first, second], &[first, second, second]];
    for order in unfit {
        let work = world.asks_to_set(order, &seen, Some(&me));
        assert_eq!(world.works(work), Err(422), "{order:?}");
    }
    let one = world.asks_to_set(&[second, first, paid], &seen, Some(&me));
    let other = world.asks_to_set(&[paid, first, second], &seen, Some(&me));
    assert_eq!(world.works(one), Ok(()));
    let path = world.home.folder().join("accounts.toml");
    let text = || std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    let after = text();
    assert_eq!(world.works(other), Err(409));
    // What was seen is judged first: whatever such a command holds, it is a conflict.
    for order in unfit {
        let work = world.asks_to_set(order, &seen, Some(&me));
        assert_eq!(world.works(work), Err(409), "{order:?}");
    }
    assert_eq!(text(), after);
    let recorded = Reordered {
        order: vec![second, first, paid],
        before: seen.to_vec(),
    };
    assert_eq!(
        world.events(),
        [(Some(person()), Data::AccountReordered(recorded))]
    );

    // The file holds the order before the job of its event, which asks no disk. A store that takes no event leaves
    // that order, and the person is told that the command failed.
    let now = [second, first, paid];
    let work = world.asks_to_set(&[paid, first, second], &now, Some(&me));
    let work = work.unwrap_or_else(|why| panic!("{why:?}"));
    let job = work(&|| Ok(())).unwrap_or_else(|why| panic!("{why:?}"));
    let written = text();
    assert!(
        written.contains("order = [\"metered\", \"first-max\", \"second-max\"]"),
        "{written}"
    );
    let reader = world.store.reader();
    let taken = job(&mut OverStore::new(&mut Full, reader));
    assert!(taken.is_err());
    assert_eq!(text(), written);
    assert_eq!(world.events().len(), 1);
}

/// The daemon judges a new order once more right before it is in the file. One that it refuses then writes nothing,
/// and the one who sent it hears that refusal.
#[test]
fn a_new_order_that_the_daemon_takes_no_more_is_not_written() {
    let mut world = World::new("orders-command-late", "");
    let me = person();
    let home = world.home.folder().to_owned();
    let path = home.join("accounts.toml");
    let text = || std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    let was = text();
    let seen = [FIRST, SECOND, PAID].map(account);
    let new = [PAID, FIRST, SECOND].map(account);
    let work = world.asks_to_set(&new, &seen, Some(&me));
    let work = work.unwrap_or_else(|why| panic!("{why:?}"));
    let beside = home.join("accounts.toml.hive-new");
    let gave = work(&|| {
        // All but the rename is done by then.
        assert!(beside.exists());
        assert_eq!(text(), was);
        Err(problem(
            &Problem::new(ErrorCode::OriginRefused, "a session"),
            &[],
        ))
    });
    assert_eq!(gave.err().map(|answer| answer.status), Some(403));
    assert_eq!(text(), was);
    assert!(!beside.exists());
    // The same order is a new one still.
    let work = world.asks_to_set(&new, &seen, Some(&me));
    assert_eq!(world.works(work), Ok(()));
    assert_eq!(world.events().len(), 1);
}

/// Where an account came or went since the person saw the list, a new order is a conflict, whether it holds
/// the accounts that were seen or those of the list now, and nothing is written.
#[test]
fn a_new_order_of_a_list_that_an_account_joined_or_left_is_a_conflict() {
    let mut world = World::new("orders-command-list", "");
    let me = person();
    let [first, second, paid] = [FIRST, SECOND, PAID].map(account);
    let path = world.home.folder().join("accounts.toml");
    let was = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    for (seen, new, now) in [
        // The third is new.
        (
            vec![first, second],
            vec![second, first],
            vec![second, first, paid],
        ),
        // A fourth is gone, whose id is that of nothing here.
        (
            vec![first, second, paid, account(NODE)],
            vec![account(NODE), second, first, paid],
            vec![second, first, paid],
        ),
    ] {
        for order in [&new, &now, &seen] {
            let work = world.asks_to_set(order, &seen, Some(&me));
            assert_eq!(world.works(work), Err(409), "{order:?} over {seen:?}");
        }
    }
    let after = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(after, was);
    assert_eq!(world.events(), []);
}

/// A writer that takes nothing.
struct Full;

impl Writer for Full {
    fn store(&self) -> StoreId {
        StoreId::new(Draw::given(at(0), [5; 10]))
    }
    fn append(&mut self, _: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        Err(StoreError::new("the disk is full"))
    }

    fn claim(&mut self, _: ProjectId, _: &RunName, _: RunId) -> Result<Claim, StoreError> {
        panic!("a command on the accounts names no run")
    }
}

/// A launch starts on the first account with room, and asks once before it leaves a subscription that is used
/// up for another one. It starts on that one after the yes alone, and on the first again after the reset.
#[test]
fn a_launch_takes_the_order_as_the_person_set_it() {
    let all = [FIRST, SECOND, PAID];
    let mut world = World::new("orders-launch", "between_subscriptions = \"ask\"");
    assert_eq!(world.may_start_on(&all)[0], account(FIRST));
    let launch = world.of_launch();
    assert_eq!(launch.asks(at(0), &|_| true), None);

    // Past the share for new sessions and below the one from which on an agent leaves.
    world.now(10).reads(FIRST, FIVE, 92, 200);
    let question = (world.of_launch().asks(at(10), &|_| true))
        .unwrap_or_else(|| panic!("the step to the second is asked about"));
    assert_eq!(question.used_up, account(FIRST));
    assert_eq!(question.move_to, Some(account(SECOND)));
    world.raises(&question);
    assert_eq!(
        world.of_launch().asks(at(10), &|_| true),
        None,
        "it is asked once"
    );
    assert_eq!(world.may_start_on(&all), [account(FIRST)]);

    // Used up whole, and nobody has answered: no launch starts anywhere.
    world.now(20).reads(FIRST, FIVE, 98, 200);
    assert_eq!(world.may_start_on(&all), []);
    let refused = (world.of_launch().refuses(at(20), &|_| true))
        .unwrap_or_else(|| panic!("no account takes it"));
    for says in [
        format!("takes this session now: the account first-max is used up until {}", at(200)),
        "the account second-max takes no work of the account first-max, which is used up, without your yes".to_owned(),
        "which hive inbox shows".to_owned(),
    ] {
        assert!(refused.contains(&says), "{says}: {refused}");
    }
    world.answers(CONTINUE);
    assert_eq!(world.of_launch().refuses(at(20), &|_| true), None);
    assert_eq!(world.may_start_on(&all)[0], account(SECOND));
    world.now(201);
    assert_eq!(world.may_start_on(&all)[0], account(FIRST));
}

/// A launch asks nothing about an account that its project may not use, and a skipped account takes none.
#[test]
fn a_launch_goes_by_the_project_and_by_the_skips() {
    let mut world = World::new("orders-launch-allowed", "between_subscriptions = \"ask\"");
    world.reads(FIRST, FIVE, 98, 200);
    let paid_alone = |one: &Account| one.id == account(PAID);
    assert_eq!(world.of_launch().asks(at(0), &paid_alone), None);
    world.skips(SECOND, true, None);
    let question = world.of_launch().asks(at(0), &|_| true);
    assert_eq!(
        question, None,
        "the step leads past the skipped one to the paid one"
    );
    assert!(
        !world
            .may_start_on(&[FIRST, SECOND, PAID])
            .contains(&account(SECOND))
    );
}

/// An account without a profile of the harness on this node takes no launch, and is none of the person's here.
#[test]
fn a_launch_starts_on_no_account_without_a_profile_here() {
    let mut world = World::new("orders-launch-profile", "between_subscriptions = \"auto\"");
    let of = |id: &str| AccountRef::Listed {
        account: account(id),
    };
    assert!(world.of_launch().is_own(&of(FIRST)));
    world.rewrites(&|text| {
        text.replace(
            "  harness = \"claude-code\"\n  config_dir = \"~/.first-max\"",
            "  harness = \"another\"\n  config_dir = \"~/.first-max\"",
        )
    });
    let launch = world.of_launch();
    assert_eq!(launch.source(), AccountSource::Priority {});
    assert!(!launch.is_own(&of(FIRST)) && launch.is_own(&of(SECOND)));
    let states = launch.states(at(0), &|_| true);
    let first = states.iter().find(|state| state.account == account(FIRST));
    assert!(first.is_some_and(|state| state.profiles.is_empty()));
    assert_eq!(
        world.may_start_on(&[FIRST, SECOND, PAID])[0],
        account(SECOND)
    );
}

/// Once accounts are listed the list decides, so a refusal says where none of them names the default profile, with
/// the lines that bring it in, which the file takes as they are. Without a list nothing is refused.
#[test]
fn a_refused_launch_says_how_the_default_profile_comes_into_the_list() {
    let mut world = World::new("orders-launch-default", "between_subscriptions = \"ask\"");
    let nobody = |_: &Account| false;
    let refused = world.of_launch().refuses(at(0), &nobody);
    let refused = refused.unwrap_or_else(|| panic!("the project may use none"));
    assert!(
        refused.contains("accounts.toml") && refused.ends_with(UNLISTED),
        "{refused}"
    );
    assert!(
        refused.contains("the account first-max is none that the project may use"),
        "{refused}"
    );

    let (_, lines) = UNLISTED
        .split_once("\n\n")
        .unwrap_or_else(|| panic!("the lines"));
    world.rewrites(&|text| format!("{text}\n{lines}"));
    let refused = world.of_launch().refuses(at(0), &nobody);
    let refused = refused.unwrap_or_else(|| panic!("the project may use none"));
    assert!(!refused.contains("default profile"), "{refused}");

    let none = OfFile::of(
        &accounts::Accounts::default(),
        &harness(),
        Some(Path::new(PERSONS)),
        &|_| None,
    );
    assert!(!none.lacks_the_default());
    let launch = ordered(world.known(), none);
    assert_eq!(launch.refuses(at(0), &nobody), None);
    assert!(launch.states(at(0), &|_| true).is_empty());
}

/// A list may name the default profile through a link or in another case: the folders to which the two paths lead say
/// whether it does, and the text of the paths only where one leads to none.
#[test]
fn a_list_names_the_default_profile_by_the_folder_to_which_its_path_leads() {
    let mut world = World::new("orders-launch-linked", "between_subscriptions = \"ask\"");
    let (_, lines) = UNLISTED
        .split_once("\n\n")
        .unwrap_or_else(|| panic!("the lines"));
    world.rewrites(&|text| format!("{text}\n{}", lines.replace("~/.claude", "~/linked")));
    let lacks = |leads: &dyn Fn(&Folder) -> Option<Folder>| {
        let file = accounts::of(&world.snapshot).unwrap_or_else(|| panic!("the file"));
        let person = Some(Path::new(PERSONS));
        OfFile::of(file, &harness(), person, leads).lacks_the_default()
    };
    let to = |text: &str| Folder::new(text.to_owned()).ok();
    let linked = |folder: &Folder| match folder.as_str() {
        text if text.ends_with("linked") || text.ends_with(".claude") => to("/real/profile"),
        text => to(text),
    };
    assert!(!lacks(&linked), "both lead to one folder");
    assert!(lacks(&|folder| to(folder.as_str())), "they lead to two");
    assert!(lacks(&|_| None), "neither leads anywhere");
}

/// A file that never loaded is not one that lists no account, and an account without a profile of the harness here is
/// named, for the command that shows the order.
#[test]
fn an_accounts_file_that_does_not_load_is_not_one_that_lists_nobody() {
    let world = World::new("orders-launch-unread", "between_subscriptions = \"ask\"");
    let file = world.home.folder().join("accounts.toml");
    let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{error}"));
    let read = |text: &str| {
        std::fs::write(&file, text).unwrap_or_else(|error| panic!("{error}"));
        let root = Root::Home(world.home.folder().to_owned());
        let snapshot = load(&every(), &[root], &Disk);
        let person = Some(Path::new(PERSONS));
        OfFile::read(&snapshot, &harness(), person, &|_| None)
    };
    assert_eq!(read(&text).does_not_load(), None);
    assert!(read(&text).without_a_profile().is_empty());
    let broken = read(&format!("{text}\nnonsense = = 1\n"));
    let says = broken.does_not_load();
    let says = says.unwrap_or_else(|| panic!("nobody knows which accounts it lists"));
    assert!(says.contains("accounts.toml does not load"), "{says}");
    assert!(!broken.lacks_the_default(), "nobody knows that");
    // So no launch gets an order from it, and none takes an empty list for the default profile.
    let order = OfOrder::new(world.known(), broken.clone(), node(), harness());
    assert!(matches!(order, Err(Unread(words)) if words == says));
    // Another file of the same name is not it: of the landscapes, and one that a repository may not have.
    let folder = world.home.folder().join("landscapes");
    std::fs::create_dir_all(&folder).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(folder.join("accounts.toml"), "nonsense = = 1\n")
        .unwrap_or_else(|error| panic!("{error}"));
    std::fs::remove_file(&file).unwrap_or_else(|error| panic!("{error}"));
    let checkout = world.home.folder().join("acme");
    std::fs::create_dir_all(checkout.join(".hive")).unwrap_or_else(|error| panic!("{error}"));
    std::fs::write(checkout.join(".hive").join("accounts.toml"), &text)
        .unwrap_or_else(|error| panic!("{error}"));
    let home = Root::Home(world.home.folder().to_owned());
    let snapshot = load(&every(), &[home, Root::Repository(checkout)], &Disk);
    let refused = |name: &str| {
        let mut all = snapshot.problems().iter();
        all.any(|one| one.file.contains(name) && one.file.contains("accounts.toml"))
    };
    assert!(
        refused("landscapes") && refused(".hive"),
        "{:?}",
        snapshot.problems()
    );
    let person = Some(Path::new(PERSONS));
    let none = OfFile::read(&snapshot, &harness(), person, &|_| None);
    assert_eq!(none.does_not_load(), None);
    assert_eq!(read("").does_not_load(), None);
    let of_another = read(&text.replacen("claude-code", "codex", 1));
    assert_eq!(of_another.without_a_profile(), ["metered"]);
}

/// A budget of an account is no yes to the other subscription: a launch that it keeps from the first one is asked about
/// as one that a limit keeps from it, the answer holds for the day of the budget, and the setting is the later word.
#[test]
fn a_launch_that_a_budget_keeps_from_an_account_asks_before_another_subscription() {
    let all = |_: &Account| true;
    let spent = [by_budget(FIRST, Some(900), true)];
    // Enforcement leaves the first one out, which keeps its headroom in the list.
    let goes = |world: &World| -> Option<AccountId> {
        let now = world.clock.now();
        let order = world.of_launch().beside(Level::Enforce, &spent);
        let states = order.states(now, &all);
        let mut open = states
            .iter()
            .filter(|one| one.headroom.left_at(now))
            .map(|one| one.account);
        assert_eq!(open.next(), Some(account(FIRST)));
        open.next()
    };
    let over = |world: &World| world.of_launch().beside(Level::Enforce, &spent);
    for answer in [None, Some(WAIT), Some(CONTINUE)] {
        let mut world = World::new("orders-budget", FILE);
        world.reads(FIRST, FIVE, 10, 240);
        assert_eq!(goes(&world), None, "{answer:?}");
        let (order, now) = (over(&world), world.clock.now());
        let question = order.asks(now, &all).unwrap_or_else(|| panic!("asked"));
        world.raises(&question);
        assert_eq!(over(&world).asks(now, &all), None, "once");
        let words = over(&world).held_by_a_budget(now, &all);
        let words = words.unwrap_or_else(|| panic!("words"));
        assert!(words.contains("which its budget leaves out"), "{answer:?}");
        if let Some(choice) = answer {
            world.answers(choice);
        }
        let yes = (answer == Some(CONTINUE)).then(|| account(SECOND));
        world.now(899);
        assert_eq!((world.withdraws(), goes(&world)), (0, yes), "{answer:?}");
        // An account that no budget leaves out takes the launch whatever was answered.
        assert_eq!(world.starts(), Some(account(FIRST)), "{answer:?}");
        world.edits(&[("\"ask\"", "\"never\"")]);
        assert_eq!(goes(&world), (answer != Some(WAIT)).then(|| account(PAID)));
        world.edits(&[("\"never\"", "\"ask\"")]);
        // The next day is asked about anew.
        world.now(900);
        assert_eq!(world.expires(), usize::from(answer.is_none()));
        let next = by_budget(FIRST, Some(2_340), true);
        let order = world.of_launch().beside(Level::Enforce, &[next]);
        let asks = order.asks(world.clock.now(), &all);
        assert_eq!(asks.and_then(|one| one.until), Some(at(2_340)));
    }
}

/// What a launch passed over is said with it: an account on which no session can start, one without a profile here, and
/// one that its budget leaves out, and none that is used up, which the order shows. The decision names the strategy.
#[test]
fn a_launch_says_which_accounts_it_passed_over_and_by_which_strategy() {
    let all = |_: &Account| true;
    let mut world = World::new("orders-launch-passed", "between_subscriptions = \"auto\"");
    let why = "starts no session, since its folder is not there";
    let cannot = BTreeMap::from([(account(FIRST), why.to_owned())]);
    let order = world.of_launch().without(cannot.clone());
    let says = |order: &OfOrder, on| order.passes_over(account(on), at(0), &all);
    let first =
        "In your order the session starts on the account second-max: the account first-max ";
    assert_eq!(says(&order, SECOND), Some(format!("{first}{why}.")));
    assert_eq!(
        says(&order, PAID),
        None,
        "the order would have it on the second"
    );
    let states = order.states(at(0), &all);
    assert!(states[0].profiles.is_empty() && !states[1].profiles.is_empty());
    let none = |one: &Account| one.id == account(FIRST);
    let refused = order
        .refuses(at(0), &none)
        .unwrap_or_else(|| panic!("no account takes it"));
    assert!(
        refused.contains(&format!("the account first-max {why}")),
        "{refused}"
    );

    let spent = [by_budget(FIRST, Some(900), true)];
    let order = world.of_launch().beside(Level::Enforce, &spent);
    assert_eq!(
        says(&order, SECOND),
        Some(format!("{first}is left out by its budget."))
    );
    world.reads(FIRST, FIVE, 98, 200);
    assert_eq!(says(&world.of_launch(), SECOND), None);
    world.rewrites(&|text| {
        text.replace(
            "  harness = \"claude-code\"\n  config_dir = \"~/.first-max\"",
            "  harness = \"another\"\n  config_dir = \"~/.first-max\"",
        )
    });
    let why = "has no profile of Claude Code on this node.";
    assert_eq!(
        says(&world.of_launch(), SECOND),
        Some(format!("{first}{why}"))
    );

    assert_eq!(world.of_launch().source(), AccountSource::Priority {});
    world.edits(&[("[use]", "[use]\nstrategy = \"most-headroom\"")]);
    assert_eq!(world.of_launch().source(), AccountSource::MostHeadroom {});
}

/// The words beside the refusal of a budget speak of that budget alone: a step that is held since another account is used
/// up is none of its doing. Where the next day is not what helps nobody is asked, and the words do not say so.
#[test]
fn the_words_beside_the_refusal_of_a_budget_name_the_steps_that_it_holds() {
    let all = |_: &Account| true;
    let without_the_paid = |one: &Account| one.id != account(PAID);
    let held = |between: &str, used_up: bool, until| {
        let rules = format!("between_subscriptions = \"{between}\"");
        let mut world = World::new("orders-launch-beside", &rules);
        if used_up {
            world.reads(FIRST, FIVE, 98, 200);
        }
        let of = if used_up { PAID } else { FIRST };
        let order = (world.of_launch()).beside(Level::Enforce, &[by_budget(of, until, true)]);
        let allowed: &dyn Fn(&Account) -> bool = if used_up { &all } else { &without_the_paid };
        order.held_by_a_budget(at(0), allowed)
    };
    let day = Some(900);
    for between in ["never", "ask"] {
        assert_eq!(
            held(between, true, day),
            None,
            "{between}: the limit holds it"
        );
        let says = held(between, false, day).unwrap_or_else(|| panic!("{between}"));
        assert!(
            says.contains("the account second-max takes no work"),
            "{between}"
        );
        assert_eq!(
            says.contains("Hive asks you"),
            between == "ask",
            "{between}"
        );
        let says = held(between, false, None).unwrap_or_else(|| panic!("{between}"));
        assert!(!says.contains("Hive asks you"), "{between}");
    }
    assert_eq!(held("auto", false, day), None);
    let mut world = World::new("orders-launch-waits", "between_subscriptions = \"ask\"");
    // Nobody is asked about a budget that ends at no known time, and the refusal promises no question.
    let order = (world.of_launch()).beside(Level::Enforce, &[by_budget(FIRST, None, true)]);
    let says = order.refuses(at(0), &without_the_paid);
    let says = says.unwrap_or_else(|| panic!("no account takes it"));
    assert!(!says.contains("Hive asks you"), "{says}");
    // The question is promised until the person answered it. An answer to wait is said as one that holds.
    for waits in [false, true] {
        let order = (world.of_launch()).beside(Level::Enforce, &[by_budget(FIRST, day, true)]);
        let says = order.held_by_a_budget(at(0), &without_the_paid);
        let says = says.unwrap_or_else(|| panic!("the step is held"));
        assert_eq!(says.contains("Hive asks you"), !waits, "{waits}");
        let until = format!(
            "so it stays held. You can launch this again from {} on.",
            at(900)
        );
        assert_eq!(says.ends_with(&until), waits, "{waits}");
        if let Some(question) = order.asks(at(0), &without_the_paid) {
            world.raises(&question);
            world.answers(WAIT);
        }
    }
}

/// Two accounts whose profiles lead to one folder have one login. It counts for the first of them, as the key of the
/// profile does, so no launch is placed on the second, and the refusal names the first.
#[test]
fn of_two_accounts_with_one_folder_the_first_alone_takes_a_launch() {
    let all = |_: &Account| true;
    let mut world = World::new("orders-launch-shared", "between_subscriptions = \"auto\"");
    world.reads(FIRST, FIVE, 98, 200);
    let to = |text: &str| Folder::new(text.to_owned()).ok();
    let linked = |folder: &Folder| match folder.as_str() {
        text if text.ends_with("-max") => to("/real/one-login"),
        text => to(text),
    };
    let order = |leads: &dyn Fn(&Folder) -> Option<Folder>| {
        let file = accounts::of(&world.snapshot).unwrap_or_else(|| panic!("the file"));
        let file = OfFile::of(file, &harness(), Some(Path::new(PERSONS)), leads);
        ordered(world.known(), file)
    };
    let takes = |order: &OfOrder| -> Vec<AccountId> {
        let states = order.states(at(0), &all);
        let open = states.iter().filter(|one| one.headroom.left_at(at(0)));
        let open = open.filter(|one| !one.profiles.is_empty());
        open.map(|one| one.account).collect()
    };
    let of = |id: &str| AccountRef::Listed {
        account: account(id),
    };
    let shared = order(&linked);
    assert_eq!(takes(&shared), [account(PAID)]);
    assert!(shared.is_own(&of(FIRST)) && !shared.is_own(&of(SECOND)));
    // Whoever lists the accounts says it in the words of the refusal, and of the second alone.
    let file = accounts::of(&world.snapshot).unwrap_or_else(|| panic!("the file"));
    let file = OfFile::of(file, &harness(), Some(Path::new(PERSONS)), &linked);
    let why = "has the folder of the account first-max as its profile, and the login there counts for that one";
    assert_eq!(file.shares(account(SECOND)).as_deref(), Some(why));
    assert_eq!(file.shares(account(FIRST)), None);
    assert_eq!(file.unread(), None);
    let person = Some(Path::new(PERSONS));
    let keys = accounts::keys(&world.snapshot, node(), person, &linked);
    let keys: Vec<AccountRef> = keys.into_iter().map(|(_, of)| of).collect();
    assert_eq!(keys, [of(FIRST), of(PAID)], "the keys say the same");
    let refused = shared.refuses(at(0), &|one| one.id != account(PAID));
    let refused = refused.unwrap_or_else(|| panic!("no account takes it"));
    let says = "the account second-max has the folder of the account first-max as its profile";
    assert!(refused.contains(says), "{refused}");
    // Folders that lead to two places, or to none that anybody knows, are two.
    for leads in [&|folder: &Folder| to(folder.as_str()), &|_: &Folder| None]
        as [&dyn Fn(&Folder) -> Option<Folder>; 2]
    {
        assert_eq!(takes(&order(leads)), [SECOND, PAID].map(account));
    }
    // So it is for a folder that the first account has as a further profile.
    world.rewrites(&|text| {
        let own = "  config_dir = \"~/.first-max\"\n";
        let more =
            "\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.further\"\n";
        text.replace(own, &format!("{own}{more}"))
    });
    let further = |folder: &Folder| match folder.as_str() {
        text if text.ends_with("second-max") || text.ends_with("further") => to("/real/one-login"),
        text => to(text),
    };
    let file = accounts::of(&world.snapshot).unwrap_or_else(|| panic!("the file"));
    let file = OfFile::of(file, &harness(), Some(Path::new(PERSONS)), &further);
    assert_eq!(takes(&ordered(world.known(), file)), [account(PAID)]);
}

/// At `advise` a budget that leaves too little and is not reached lets the work go on where no other account takes it. So
/// nobody is asked about leaving its account before it is reached, and no launch goes past it without a word either.
#[test]
fn at_advise_a_budget_that_is_not_reached_asks_nobody_and_opens_no_other_subscription() {
    let all = |_: &Account| true;
    let (short, reached) = (
        |id| by_budget(id, Some(900), false),
        |id| by_budget(id, Some(900), true),
    );
    // The rule, the budgets, the accounts with headroom in the list, and the step that the person is asked about.
    type Row<'a> = (
        &'a str,
        Vec<ByBudget>,
        &'a [&'a str],
        Option<(&'a str, &'a str)>,
    );
    let rows: [Row<'_>; 7] = [
        ("ask", vec![short(FIRST)], &[FIRST], None),
        ("never", vec![short(FIRST)], &[FIRST], None),
        ("auto", vec![short(FIRST)], &[FIRST, SECOND], None),
        ("ask", vec![short(FIRST), short(SECOND)], &[FIRST], None),
        ("ask", vec![reached(FIRST)], &[FIRST], Some((FIRST, SECOND))),
        (
            "ask",
            vec![reached(FIRST), short(SECOND)],
            &[FIRST],
            Some((FIRST, SECOND)),
        ),
        (
            "auto",
            vec![reached(FIRST), short(SECOND)],
            &[FIRST, SECOND],
            None,
        ),
    ];
    for (between, spent, open, asks) in rows {
        let rules = format!("between_subscriptions = \"{between}\"");
        let world = World::new("orders-launch-advise", &rules);
        let without_the_paid = |one: &Account| one.id != account(PAID);
        let order = world.of_launch().beside(Level::Advise, &spent);
        let states = order.states(at(0), &without_the_paid);
        let has = states.iter().filter(|one| one.headroom.left_at(at(0)));
        let has: Vec<AccountId> = has.map(|one| one.account).collect();
        let has: Vec<AccountId> = has
            .into_iter()
            .filter(|one| *one != account(PAID))
            .collect();
        let open: Vec<AccountId> = open.iter().map(|one| account(one)).collect();
        assert_eq!(has, open, "{between} {spent:?}");
        let question = order.asks(at(0), &without_the_paid);
        let question = question.map(|one| (one.used_up, one.move_to));
        let asks = asks.map(|(left, to)| (account(left), Some(account(to))));
        assert_eq!(question, asks, "{between} {spent:?}");
    }
    // The account behind is another provider's or paid for: the work goes there, and nobody is asked before it is reached.
    let mut world = World::new(
        "orders-launch-advise-rival",
        "between_subscriptions = \"ask\"",
    );
    world.joins("rival", false);
    for (budget, is_asked) in [(short(FIRST), false), (reached(FIRST), true)] {
        let order = world.of_launch().beside(Level::Advise, &[budget]);
        let says = order.passes_over(account(THIRD), at(0), &all);
        assert!(says.is_some(), "the third one takes it");
        assert_eq!(order.asks(at(0), &all).is_some(), is_asked);
    }
}

/// Drawn launches through the real enforcement, by the order and the budgets together, against the rules of the page walked
/// by a model that takes nothing of the code.
mod budgets {
    use std::collections::BTreeSet;

    use hive::enforce::launch::{Known as Asked, Launch, NoLaunch, outcome};
    use hive_adapter::{AdapterLevel, Declaration, IdScope};
    use hive_core::cost::Money;
    use hive_core::id::{RANDOM_BYTES, WorkspaceId};
    use hive_core::placement::{DialSetting, PlacementFields, Tier};
    use hive_registry::kinds::project::AccountSelector;
    use hive_router::budget::{
        Budget, Held as HeldMoney, Place, Spending, Spent, Unpriced, Work as Counts,
    };
    use hive_router::contract::{
        Dial, For, NodeState, Policy, Request, Router as _, State as RouterState,
    };
    use hive_router::enforce::Limits as Enforced;
    use hive_router::enforce::accounts::Line;
    use hive_router::enforce::files::{Limited, OfFile as Given, steps};
    use hive_router::rules::Rules;
    use hive_store::projections::cost::day::{Day, Zone};

    use super::*;

    /// The cap of each budget, in micro-dollars, and the price of the cheapest tier.
    const CAP: u64 = 100_000_000;
    const CHEAPEST: u64 = 1_000_000;
    /// The minute at which the day of the first budgets ends.
    const MIDNIGHT: i64 = 960;

    /// An account of a drawn week.
    #[derive(Clone, Debug)]
    struct One {
        id: &'static str,
        name: &'static str,
        is_paid: bool,
        provider: &'static str,
        /// Whether a session can start on it here, and whether the project may use it.
        starts: bool,
        allowed: bool,
        used: u32,
        resets: i64,
        skipped: bool,
        has_cap: bool,
        spent: u64,
        held: u64,
    }

    impl One {
        fn used(&self, now: i64) -> u32 {
            if now < self.resets { self.used } else { 0 }
        }

        /// What its budget has left for work, with what is held or without it.
        fn left(&self, with_the_held: bool) -> u64 {
            let held = if with_the_held { self.held } else { 0 };
            CAP.saturating_sub(self.spent + held)
        }

        /// Whether its budget leaves it out: one that leaves too little, or one that is reached alone.
        fn is_spent(&self, reached_alone: bool) -> bool {
            let is_out = if reached_alone {
                self.left(false) == 0
            } else {
                self.left(true) < CHEAPEST
            };
            self.has_cap && is_out
        }

        fn is_out(&self, now: i64, reached_alone: bool) -> bool {
            self.used(now) >= 90 || self.is_spent(reached_alone)
        }
    }

    /// A question that was put, and the answer: to continue, or to wait.
    #[derive(Clone, Debug)]
    struct Put {
        left: &'static str,
        to: &'static str,
        of_budget: bool,
        until: i64,
        goes_on: Option<bool>,
        /// Whether its item went with no answer, as with a skip of the account to which it leads.
        went: bool,
    }

    /// What the page says of a launch: the account on which it starts, and the step that the person is asked about.
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    struct Says {
        on: Option<&'static str>,
        asks: Option<(&'static str, &'static str)>,
    }

    /// The order of a week with its rule, as a launch finds it.
    struct Page<'a> {
        all: &'a [One],
        put: &'a [Put],
        rule: &'a str,
        now: i64,
        reached_alone: bool,
    }

    impl Page<'_> {
        fn can(one: &One) -> bool {
            one.starts && one.allowed && !one.skipped
        }

        /// The subscriptions that a step to the account at `to` leaves.
        fn leaves(&self, to: usize) -> impl Iterator<Item = &One> {
            self.all[..to].iter().filter(|one| {
                let is_out = one.is_out(self.now, self.reached_alone);
                !one.is_paid && one.starts && one.allowed && is_out
            })
        }

        /// The questions that stand about leaving an account: of a window while it is used up, and of a budget for its
        /// day, whatever else keeps work from the account. One that nobody answered asks nothing while the person skips
        /// the next one.
        fn about<'s>(&'s self, left: &'s One) -> impl Iterator<Item = &'s Put> {
            self.put.iter().filter(move |put| {
                let stands = put.of_budget || left.used(self.now) >= 90;
                let to = self.all.iter().find(|one| one.id == put.to);
                let gone = put.goes_on.is_none() && to.is_some_and(|one| one.skipped);
                put.left == left.id && self.now < put.until && stands && !gone
            })
        }

        fn waits(&self, to: usize) -> bool {
            let mut left = self.leaves(to);
            (self.rule == "ask" || self.all[to].is_paid)
                && left.any(|left| self.about(left).any(|put| put.goes_on == Some(false)))
        }

        /// The account that the step to a subscription leaves without the yes of the person.
        fn lacks_a_yes(&self, to: usize) -> Option<&One> {
            let next = &self.all[to];
            let agreed = |left: &One| {
                let mut about = self.about(left);
                about.any(|put| put.to == next.id && put.goes_on == Some(true))
            };
            let of_it = |left: &&One| left.provider == next.provider;
            let mut left = self.leaves(to).filter(of_it);
            match self.rule {
                "auto" => None,
                "never" => left.next(),
                _ => left.find(|left| !agreed(left)),
            }
        }

        fn says(&self) -> Says {
            let is_open = |left: &One| {
                let mut about = self.about(left);
                about.any(|put| put.goes_on.is_none() && !put.went)
            };
            let went = |left: &One| self.about(left).last().is_some_and(|put| put.went);
            let (mut held, mut says) = (None, Says::default());
            for (to, one) in self.all.iter().enumerate() {
                if !Self::can(one) || one.is_out(self.now, self.reached_alone) {
                    continue;
                }
                if self.waits(to) {
                    held = Some((to, true));
                    break;
                }
                let lacks = if one.is_paid {
                    self.leaves(to).find(|left| is_open(left))
                } else {
                    self.lacks_a_yes(to)
                };
                let Some(left) = lacks else {
                    // What is paid for is held until somebody answers, and the accounts behind it are not.
                    if one.is_paid && self.leaves(to).any(went) {
                        held.get_or_insert((to, false));
                        continue;
                    }
                    says.on = Some(one.id);
                    return says;
                };
                if !one.is_paid && self.rule == "never" {
                    continue;
                }
                held = Some((to, false));
                let of_it = |left: &&One| left.provider == one.provider;
                // What is held for other work is free again in a while, so nobody is asked about it.
                let ends = left.used(self.now) >= 90 || left.left(false) < CHEAPEST;
                if !one.is_paid && ends && !self.leaves(to).filter(of_it).any(is_open) {
                    says.asks = Some((left.id, one.id));
                }
                break;
            }
            // While a step is held a session starts where no step is: on one with room, or before that step on one that
            // has not come to the share at which an agent leaves.
            let meanwhile = |(to, waits): (usize, bool)| {
                let all = self.all.iter().enumerate();
                all.filter(|(_, one)| !one.is_paid && Self::can(one))
                    .filter(|(_, one)| !one.is_spent(self.reached_alone))
                    .filter(|(at, one)| match one.used(self.now) {
                        ..90 => !waits,
                        used => *at < to && used < 95,
                    })
                    .find(|(at, _)| !self.waits(*at) && self.lacks_a_yes(*at).is_none())
                    .map(|(_, one)| one.id)
            };
            says.on = held.and_then(meanwhile);
            says
        }
    }

    struct Of<'a>(&'a [One]);

    fn micros(amount: u64) -> Money {
        Money::from_micros(amount).unwrap_or_else(|_| panic!("money"))
    }

    impl Of<'_> {
        fn of(&self, of: AccountId) -> &One {
            let found = self.0.iter().find(|one| account(one.id) == of);
            found.unwrap_or_else(|| panic!("an account of the week"))
        }
    }

    impl Spending for Of<'_> {
        fn run(&self, _: RunId) -> Spent {
            Spent::NONE
        }

        fn project(&self, _: ProjectId, _: Day) -> Spent {
            Spent::NONE
        }

        fn account(&self, account: AccountId, _: Day) -> Spent {
            Spent {
                money: micros(self.of(account).spent),
                ..Spent::NONE
            }
        }

        fn held(&self, place: Place, since: Timestamp) -> Option<HeldMoney> {
            let Place::Account(account) = place else {
                return None;
            };
            let held = self.of(account).held;
            (held > 0).then(|| HeldMoney {
                money: micros(held),
                since,
            })
        }

        fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
            Vec::new()
        }
    }

    /// What becomes of a launch by the order, as the daemon asks it.
    fn launches(
        (now, level): (Timestamp, Level),
        order: &OfOrder,
        list: &[Account],
        all: &[One],
    ) -> Result<Launch, NoLaunch> {
        let price = |model: &DialSetting| match model.as_str() {
            "claude-sonnet-5-5" => 3 * CHEAPEST,
            _ => CHEAPEST,
        };
        let setting = |text: &str| {
            DialSetting::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text}"))
        };
        let dials = [
            (Tier::Standard, "claude-sonnet-5-5"),
            (Tier::Fast, "claude-haiku-5-5"),
        ];
        let dials = dials.map(|(tier, model)| {
            let model = setting(model);
            let cost = price(&model);
            Dial::new(harness(), tier, model, None, cost)
        });
        let mut policy = Policy::new(Tier::Standard, dials.to_vec());
        policy.harness = Some(harness());
        let workspace = WorkspaceId::new(at(0), [4; RANDOM_BYTES]);
        let project = ProjectId::new(at(0), [1; RANDOM_BYTES]);
        let run = RunId::new(at(0), [5; RANDOM_BYTES]);
        let mut here = NodeState::new(node());
        here.harnesses = vec![harness()];
        here.workspaces = vec![workspace];
        let mut request = Request::new(For::Launch, project);
        request.run = Some(run);
        request.workspaces = vec![workspace];
        let of = Of(all);
        let may = |one: &Account| of.of(one.id).allowed;
        let names = list.iter().filter(|one| may(one));
        let files = [Limited {
            project,
            files: vec![Given {
                file: "acme/.hive/project.toml".to_owned(),
                sealed: false,
                accounts: Some(
                    names
                        .map(|one| AccountSelector::Name(one.name.clone()))
                        .collect(),
                ),
                per_run: None,
                per_day: None,
            }],
            lists: true,
        }];
        let budgets: Vec<Budget> = (all.iter().filter(|one| one.has_cap))
            .map(|one| Budget {
                place: Place::Account(account(one.id)),
                cap: micros(CAP),
            })
            .collect();
        let levels = BTreeSet::from([AdapterLevel::Exec]);
        outcome(&Asked {
            level,
            request: &request,
            opens: true,
            gives: None,
            named: None,
            router: Ok(&Rules::new(policy)),
            state: &RouterState::new(
                now,
                &[Declaration::new(harness(), levels, IdScope::Node)],
                &order.states(now, &may),
                &[here],
            ),
            work: &Counts {
                runs: &[run],
                runs_whole: true,
                projects: &[project],
                accounts: &[],
                at: now,
            },
            limits: &Enforced {
                pins: &[],
                line: Line::Read(&steps(&files)),
                accounts: list,
                budgets: &budgets,
                zone: &Zone::utc(),
                spending: &of,
                price: &price,
            },
            files: &files,
            uncapped: &[],
            own: &|one| order.is_own(one),
            price_by: &|_| None,
        })
    }

    /// Numbers that a seed gives, the same on each machine.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % n
        }

        fn one_in(&mut self, n: u64) -> bool {
            self.below(n) == 0
        }

        fn of<T: Copy, const N: usize>(&mut self, all: [T; N]) -> T {
            let at = self.below(N as u64);
            all[usize::try_from(at).unwrap_or(0)]
        }
    }

    fn drawn(dice: &mut Dice) -> Vec<One> {
        let all = [
            (FIRST, "first-max"),
            (SECOND, "second-max"),
            (THIRD, "third-max"),
            (PAID, "metered"),
        ];
        let mut all: Vec<One> = (all.into_iter())
            .map(|(id, name)| One {
                id,
                name,
                is_paid: id == PAID,
                provider: if id == THIRD && dice.one_in(2) {
                    "rival"
                } else {
                    "anthropic"
                },
                starts: !dice.one_in(6),
                allowed: !dice.one_in(8),
                used: 0,
                resets: -300,
                skipped: false,
                has_cap: dice.one_in(2),
                spent: 0,
                held: 0,
            })
            .collect();
        for at in (1..all.len()).rev() {
            all.swap(at, dice.of([0, 1, 2, 3]).min(at));
        }
        all
    }

    /// The accounts file of a week.
    fn written(all: &[One], rule: &str) -> String {
        let order: Vec<String> = all.iter().map(|one| format!("\"{}\"", one.name)).collect();
        let head = format!(
            "order = [{}]\n\n[use]\nbetween_subscriptions = \"{rule}\"\n\n",
            order.join(", ")
        );
        let entry = |one: &One| {
            let kind = if one.is_paid { "api" } else { "subscription" };
            format!(
                "[[account]]\nid = \"{}\"\nname = \"{name}\"\nprovider = \"{}\"\nkind = \"{kind}\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.{name}\"\n\n",
                one.id,
                one.provider,
                name = one.name
            )
        };
        head + &all.iter().map(entry).collect::<String>()
    }

    /// What changed of an account since the time before.
    fn changes(one: &mut One, world: &mut World, dice: &mut Dice, now: i64) {
        if now == MIDNIGHT + 5 {
            one.spent = 0;
        }
        let is_new = now >= one.resets;
        if !one.is_paid && dice.one_in(if is_new { 2 } else { 3 }) {
            let used = dice.of([10, 92, 97]);
            if is_new {
                // The next five hours begin after the last ones.
                one.resets = (one.resets + 300).max(now + dice.of([60, 120, 180, 240]));
                one.used = used;
            }
            one.used = one.used.max(used);
            world.reads(one.id, FIVE, one.used, one.resets);
        }
        if dice.one_in(8) {
            one.skipped = !one.skipped;
            world.skips(one.id, one.skipped, None);
        }
        if dice.one_in(3) {
            one.spent = one
                .spent
                .max(dice.of([10_000_000, CAP - CHEAPEST / 2, CAP]));
        }
        one.held = if dice.one_in(4) {
            dice.of([CAP, 89_500_000])
        } else {
            0
        };
    }

    /// The person answers the one question that waits.
    fn answers(world: &mut World, dice: &mut Dice, put: &mut [Put]) {
        let waiting = world.inbox().waiting();
        let [item] = &waiting[..] else { return };
        let NeedsYouKind::Limit {
            used_up: Some(AccountRef::Listed { account: left }),
            move_to: Some(AccountRef::Listed { account: to }),
            window,
        } = &item.raised.kind
        else {
            panic!("a question of the order: {item:?}");
        };
        let of_it = |put: &&mut Put| {
            let step = (account(put.left), account(put.to), put.of_budget);
            step == (*left, *to, window.is_none()) && put.goes_on.is_none() && !put.went
        };
        let asked = put.iter_mut().rev().find(of_it);
        let goes_on = dice.one_in(2);
        asked.unwrap_or_else(|| panic!("the question")).goes_on = Some(goes_on);
        world.answers(if goes_on { CONTINUE } else { WAIT });
    }

    /// Each launch of a drawn week starts where the page says, or nowhere, and asks what the page asks: after the answer to
    /// wait, and while a question is open, nothing is paid for, whatever fills or is skipped meanwhile.
    #[test]
    fn drawn_launches_go_by_the_page_where_accounts_have_budgets() {
        let (mut started, mut paid, mut asked) = (0, 0, 0);
        for seed in 1_u64..=600 {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let rule = dice.of(["ask", "ask", "ask", "auto", "never"]);
            let level = dice.of([Level::Advise, Level::Enforce]);
            let mut all = drawn(&mut dice);
            let mut world = World::new("orders-drawn-budgets", "between_subscriptions = \"ask\"");
            world.rewrites(&|_| written(&all, rule));
            let mut put: Vec<Put> = Vec::new();
            for now in [5, 40, 130, 200, 260, 420, MIDNIGHT + 5, MIDNIGHT + 40] {
                world.now(now);
                world.expires();
                for one in &mut all {
                    changes(one, &mut world, &mut dice, now);
                }
                world.withdraws();
                for put in put.iter_mut().filter(|put| put.goes_on.is_none()) {
                    put.went |= all.iter().any(|one| one.id == put.to && one.skipped);
                }
                if dice.one_in(2) {
                    answers(&mut world, &mut dice, &mut put);
                }
                let cannot = all.iter().filter(|one| !one.starts);
                let cannot = cannot.map(|one| (account(one.id), "starts none".to_owned()));
                let order = world.of_launch().without(cannot.collect());
                let list = accounts::accounts(&world.snapshot);
                let times = (at(now), level);
                let by_budget = match launches(times, &order, &list, &all) {
                    Ok(launch) => launch.by_budget,
                    Err(no) => no.by_budget,
                };
                let order = order.beside(level, &by_budget);
                let became = launches(times, &order, &list, &all);

                let page = |reached_alone| Page {
                    all: &all,
                    put: &put,
                    rule,
                    now,
                    reached_alone,
                };
                let mut says = page(false).says();
                let eases = level == Level::Advise;
                if eases && says.on.is_none() {
                    says = page(true).says();
                }
                let of = Of(&all);
                let of = |id: &str| of.of(account(id));
                // Nobody is asked about a budget before it is reached where the work may go on under it.
                says.asks = says.asks.filter(|(left, _)| {
                    !eases || of(left).used(now) >= 90 || of(left).is_spent(true)
                });
                // What is all held for other work starts nothing for a while.
                says.on = says
                    .on
                    .filter(|on| !of(on).has_cap || of(on).left(true) > 0);

                let on = became.as_ref().ok().map(|launch| {
                    let PlacementFields::Chosen {
                        account: Some(AccountRef::Listed { account: on }),
                        ..
                    } = &*launch.placement
                    else {
                        panic!("no account: {:?}", launch.placement);
                    };
                    Of(&all).of(*on).id
                });
                let question = order.asks(at(now), &|one| Of(&all).of(one.id).allowed);
                let asks = question.as_ref().map(|question| {
                    let to = question.move_to.unwrap_or_else(|| panic!("a step"));
                    (Of(&all).of(question.used_up).id, Of(&all).of(to).id)
                });
                let words = became.as_ref().err().map(|no| &no.words);
                let shown = format!(
                    "seed {seed} at {now}: {rule} {level:?}\n{put:#?}\n{all:#?}\n{words:?}"
                );
                assert_eq!(Says { on, asks }, says, "{shown}");
                started += usize::from(on.is_some());
                paid += usize::from(on == Some(PAID));
                if let (Some(question), Some((left, to))) = (&question, asks) {
                    asked += 1;
                    let of_budget = question.window.is_none();
                    let day = if now < MIDNIGHT { MIDNIGHT } else { 2_400 };
                    let until = if of_budget { day } else { of(left).resets };
                    assert_eq!(question.until, Some(at(until)), "{shown}");
                    put.push(Put {
                        left,
                        to,
                        of_budget,
                        until,
                        goes_on: None,
                        went: false,
                    });
                    world.raises(question);
                }
            }
        }
        // The weeks hold some of each.
        assert!(
            started > 500 && paid > 50 && asked > 100,
            "{started} {paid} {asked}"
        );
    }
}
