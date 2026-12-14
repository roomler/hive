//! Limits against the golden logs, and the share of a window that each request used.

use hive_api::contract::views::LimitView;
use hive_core::account::{Account, AccountFields, AccountKind, Limit, LimitWindow, Share};
use hive_core::actor::Actor;
use hive_core::cost::{Billing, TokenCounts};
use hive_core::event::{
    Data, Event, EventFields, EventId, KindName, ReportKey, Source, agent, model_request, run,
    session,
};
use hive_core::id::{
    AccountFingerprint, AccountId, AgentId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId,
    SessionId, WorkspaceId,
};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::{Hosting, Shape, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::limits::share::Shares;
use hive_store::projections::limits::{LimitState, Limits};
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::GoldenLog;
use hive_testkit::runner::bench;
use uuid::Uuid;

use super::world::{self, World};

/// Where a difference between the limits and the views is mended.
const LIMITS: &str = "crates/hive-store/src/projections/limits/mod.rs";

/// A window of an account as the API gives it.
fn view(state: LimitState) -> LimitView {
    LimitView {
        limit: state.limit,
        read_at: state.read_at,
        used_now: state.used_now,
        burn_per_hour: state.burn_per_hour,
        used_up_at: state.used_up_at,
    }
}

/// The replay layer: at every checkpoint, each account's windows, the latest reading and the share
/// used now, are those of the views. The kit reads the share used now from the reset that the
/// latest reading names itself, and Hive from the reset in force at it, which a reading that names
/// none takes from the reading before it (the decision D23): the two agree wherever every reading
/// names its reset, as in every golden log, so the share used now is held to the views. The reading
/// of the kit states no burn rate and no time at which a window is used up: `standing.rs` of the
/// kit writes both as null and leaves open which readings are recent, so those two are not held to
/// the views. They are held to the rules of the burn rate instead: no golden log has readings that
/// give a rate, and a window is used up exactly where its latest reading reads the whole, from a
/// reading of it. Where the kit's views and the rules differ, at the checkpoints of `export-214` at
/// which a window is whole, the test below states the time that the rules give.
#[test]
fn every_golden_log_gives_its_limits_at_every_checkpoint() {
    let folders = world::folders();
    assert!(
        folders.len() > 1,
        "the kit holds golden logs: {}",
        hive_testkit::golden::logs().display()
    );
    let mut windows = 0;
    for folder in &folders {
        let log = GoldenLog::read(folder).unwrap_or_else(|why| panic!("{why}"));
        let name = folder.display();
        for checkpoint in &log.views.checkpoints {
            let world = World::of(&log, checkpoint);
            let limits = world::rebuilt(Limits::default(), &world::store(&log, checkpoint.after));
            for account in &checkpoint.views.accounts {
                let states = limits.of(&account.reference, &world.accounts, checkpoint.at);
                for state in &states {
                    assert_eq!(
                        state.burn_per_hour, None,
                        "no golden log has readings that give a rate: {name} after {}",
                        checkpoint.after
                    );
                    assert_eq!(
                        state.used_up_at.is_some(),
                        state.used_now == Share::WHOLE,
                        "a window is used up where its latest reading reads the whole: {name} after {}",
                        checkpoint.after
                    );
                    assert!(
                        state
                            .used_up_at
                            .is_none_or(|used_up| used_up <= state.read_at)
                    );
                }
                let read: Vec<LimitView> = states
                    .into_iter()
                    .map(|state| LimitView {
                        burn_per_hour: None,
                        used_up_at: None,
                        ..view(state)
                    })
                    .collect();
                assert_eq!(
                    read, account.limits,
                    "the windows of the account {:?} of {name} after {} events: {LIMITS}",
                    account.reference, checkpoint.after
                );
                windows += read.len();
            }
            let shown: Vec<AccountRef> = checkpoint
                .views
                .accounts
                .iter()
                .filter(|account| !account.limits.is_empty())
                .map(|account| account.reference.clone())
                .collect();
            assert_eq!(
                limits.accounts(&world.accounts),
                shown,
                "the accounts with a reading of {name} after {} events: {LIMITS}",
                checkpoint.after
            );
        }
    }
    assert!(windows > 0, "a golden log reads a limit");
}

/// The checkpoints of `export-214` at which a window is read whole: the kit's views give no time
/// at which it was used up, as they give none for any window, and the rules of the burn rate give
/// the time of the first of the readings of its period that read it whole without a break up to
/// the latest (the decision D16). The difference from the kit is stated here, and not hidden.
#[test]
fn a_window_read_whole_in_a_golden_log_is_used_up_at_its_first_whole_reading() {
    let folder = world::folders()
        .into_iter()
        .find(|folder| folder.ends_with("export-214"))
        .expect("the kit holds the golden log export-214");
    let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
    let mut whole = Vec::new();
    for checkpoint in &log.views.checkpoints {
        let world = World::of(&log, checkpoint);
        let limits = world::rebuilt(Limits::default(), &world::store(&log, checkpoint.after));
        for account in &checkpoint.views.accounts {
            for (state, kit) in limits
                .of(&account.reference, &world.accounts, checkpoint.at)
                .into_iter()
                .zip(&account.limits)
                .filter(|(state, _)| state.used_now == Share::WHOLE)
            {
                whole.push((checkpoint.after, kit.used_up_at, state.used_up_at));
            }
        }
    }
    let at = |text: &str| text.parse::<Timestamp>().expect("a time");
    // The window of five hours of one account is read whole at 21:13 and stays so: the kit's
    // views give no time at three checkpoints, and the rules give 21:13 at each.
    let used_up = Some(at("2030-01-04T21:13:00.000Z"));
    assert_eq!(
        whole,
        [
            (3442, None, used_up),
            (3820, None, used_up),
            (4332, None, used_up)
        ],
        "a window read whole is used up at its first whole reading: {LIMITS}"
    );
}

/// A time a number of minutes after the start of the log.
fn time(minutes: u64) -> Timestamp {
    let start: Timestamp = "2030-01-07T08:00:00.000Z".parse().expect("a time");
    start
        .checked_add(Duration::from_millis(minutes * 60_000).expect("a duration"))
        .expect("a time")
}

/// Ten bytes for a made id: a byte for the type, and the number of the thing.
fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// The listed account of the log, which the list knows by its fingerprint.
fn listed() -> Account {
    Account::new(AccountFields {
        id: AccountId::new(time(0), random(1, 1)),
        name: "first".parse().expect("a name"),
        provider: "provider".parse().expect("a name"),
        kind: AccountKind::Subscription,
        fingerprint: Some(print('a')),
        tags: Vec::new(),
    })
    .expect("an account")
}

fn print(digit: char) -> AccountFingerprint {
    AccountFingerprint::try_from(digit.to_string().repeat(16)).expect("a fingerprint")
}

/// The texts of one run, its agent, its sessions, their requests and the readings of the five-hour
/// window of an account, as `hive-core` writes them.
struct Log {
    node: NodeId,
    person: PersonId,
    run: RunId,
    agent: AgentId,
    made: u8,
    texts: Vec<String>,
}

impl Log {
    fn new() -> Self {
        let mut log = Self {
            node: NodeId::new(time(0), random(2, 1)),
            person: PersonId::new(time(0), random(3, 1)),
            run: RunId::new(time(0), random(4, 1)),
            agent: AgentId::new(time(0), random(5, 1)),
            made: 0,
            texts: Vec::new(),
        };
        let started = run::Started {
            project: ProjectId::new(time(0), random(6, 1)),
            name: "limits".parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: log.person,
        };
        let person = Actor::Person { person: log.person };
        let fields = log.fields(0, None, Source::Hive, Some(person), false, started.into());
        log.write(fields);
        let agent = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "coordinator".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let fields = log.fields(0, None, Source::Hive, None, true, agent.into());
        log.write(fields);
        log
    }

    /// The fields of an event at a number of minutes after the start, with a made id: of the run
    /// but for a reading of a limit, of its agent where `of_agent` says so or a session is given,
    /// and of that session.
    fn fields(
        &mut self,
        minutes: u64,
        session: Option<SessionId>,
        source: Source,
        actor: Option<Actor>,
        of_agent: bool,
        data: Data,
    ) -> EventFields {
        self.made += 1;
        let at = time(minutes);
        let run = (!matches!(data, Data::AccountLimitObserved(_))).then_some(self.run);
        EventFields {
            id: EventId::new(at, random(7, self.made)),
            at,
            node: self.node,
            source,
            run,
            agent: (of_agent || session.is_some()).then_some(self.agent),
            session,
            turn: None,
            actor,
            data,
        }
    }

    /// Writes an event, and gives its id.
    fn write(&mut self, fields: EventFields) -> EventId {
        let event = Event::new(fields).expect("the event keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
        event.id
    }

    /// The start of a session of the agent, and where an account is given, a report of the
    /// account that the session runs on.
    fn session(&mut self, minutes: u64, number: u8, account: Option<AccountRef>) -> SessionId {
        let session = SessionId::new(time(0), random(8, number));
        let started = session::Started {
            harness: "claude-code".parse().expect("a name"),
            workspace: WorkspaceId::new(time(0), random(9, 1)),
            harness_id: None,
        };
        let fields = self.fields(
            minutes,
            Some(session),
            Source::Hive,
            None,
            true,
            started.into(),
        );
        let start = self.write(fields);
        if account.is_some() {
            let reported = session::Reported {
                about: start,
                on: session::ReportOn::Started {
                    model: None,
                    effort: None,
                    account,
                    derived_from: None,
                },
            };
            let mut fields = self.fields(
                minutes,
                Some(session),
                Source::Hook,
                None,
                true,
                reported.into(),
            );
            fields.id = EventId::reported(&ReportKey {
                about: start,
                kind: KindName::of::<session::Reported>(),
                source: Source::Hook,
            });
            self.write(fields);
        }
        session
    }

    /// A request of a session, of a model, with its input and output tokens.
    fn request(
        &mut self,
        minutes: u64,
        session: SessionId,
        model: &str,
        (input, output): (u64, u64),
    ) -> Uuid {
        let completed = model_request::Completed {
            harness_id: None,
            model: DialSetting::from_reported(model).expect("a model"),
            tokens: serde_json::from_str::<TokenCounts>(&format!(
                r#"{{"input":{input},"output":{output},"cache_read":0,"cache_write":[]}}"#
            ))
            .expect("tokens"),
            billing: serde_json::from_str::<Billing>(r#"{"conditions":[],"uses":[]}"#)
                .expect("a billing"),
        };
        let fields = self.fields(
            minutes,
            Some(session),
            Source::Hook,
            None,
            true,
            completed.into(),
        );
        Uuid::from_bytes(*self.write(fields).as_bytes())
    }

    /// A reading of the five-hour window of the listed account by the status line.
    fn reading(&mut self, minutes: u64, used: u32, reset: u64) {
        let limit = Limit {
            account: AccountRef::Listed {
                account: listed().id,
            },
            window: LimitWindow::FiveHour {},
            used: Share::per_million(used).expect("a share"),
            resets_at: Some(time(reset)),
        };
        let fields = self.fields(
            minutes,
            None,
            Source::StatusLine,
            None,
            false,
            Data::AccountLimitObserved(limit),
        );
        self.write(fields);
    }
}

/// The projections of a log: the tree, cost at the bench's prices, and limits.
fn projections(log: &Log) -> (Tree, Cost, Limits) {
    let store = world::stored(&log.texts);
    (
        world::rebuilt(Tree::default(), &store),
        world::rebuilt(
            Cost::new(bench::prices(Timestamp::MIN), Zone::utc()),
            &store,
        ),
        world::rebuilt(Limits::default(), &store),
    )
}

/// The requests of the log of the two tests below, by their ids: one before the first reading, two
/// priced and one of a model of no price between the readings, and one after the second; and one
/// of a session on another account, between the readings.
struct Requests {
    before: Uuid,
    small: Uuid,
    large: Uuid,
    unpriced: Uuid,
    after: Uuid,
    other: Uuid,
}

/// A run whose session runs on the listed account, as a report names it by its fingerprint, or on
/// no account that a source reported where `reported` is false. The status line reads the
/// five-hour window at 10:00 and at 10:12; the window resets at 13:00.
fn log_of(reported: bool) -> (Log, Requests) {
    let mut log = Log::new();
    let account = reported.then(|| AccountRef::Fingerprint {
        fingerprint: print('a'),
    });
    let session = log.session(1, 1, account);
    let other = log.session(
        2,
        2,
        reported.then(|| AccountRef::Fingerprint {
            fingerprint: print('b'),
        }),
    );
    // 30,000 micro-dollars at the bench's prices of sonnet-5.5: three dollars a million of input and
    // fifteen a million of output.
    let before = log.request(60, session, "sonnet-5.5", (10_000, 0));
    log.reading(120, 600_000, 300);
    let small = log.request(123, session, "sonnet-5.5", (1_000, 0));
    let unpriced = log.request(125, session, "a-model-of-no-price", (1_000, 0));
    let other = log.request(126, other, "sonnet-5.5", (1_000, 0));
    let large = log.request(127, session, "sonnet-5.5", (1_000, 400));
    log.reading(132, 720_000, 300);
    let after = log.request(140, session, "sonnet-5.5", (1_000, 0));
    let requests = Requests {
        before,
        small,
        large,
        unpriced,
        after,
        other,
    };
    (log, requests)
}

/// The parts of the requests of a log, in the order of [`Requests`], `None` for one that no rise
/// covered.
fn parts(shares: &Shares, requests: &Requests) -> [Option<u32>; 6] {
    [
        requests.before,
        requests.small,
        requests.large,
        requests.unpriced,
        requests.after,
        requests.other,
    ]
    .map(|id| shares.by_request.get(&id).copied())
}

/// Readings of a five-hour window twelve minutes apart give a rate, a time it is used up, and the
/// share of each request between them, which add up to the rise.
///
/// The share of a request reads the account of its session's placement, which the tree of B07
/// leaves out: it holds the placement that a session started with, of no account. The join with
/// B09 (`b10-tree`) reads the account of the session's report into the record, and takes this mark
/// away.
#[test]
#[ignore = "the tree of B07 holds no account of a session; the join with B09, b10-tree, takes this mark away"]
fn readings_in_turn_give_a_rate_and_the_share_of_each_request() {
    let (log, requests) = log_of(true);
    let (tree, cost, limits) = projections(&log);
    let accounts = [listed()];
    let account = AccountRef::Listed {
        account: listed().id,
    };
    let five = LimitWindow::FiveHour {};
    // Twelve hundredths in twelve minutes are six tenths an hour, and the 28 hundredths left last
    // 28 minutes at that rate.
    let states = limits.of(&account, &accounts, time(133));
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].used_now.parts(), 720_000);
    assert_eq!(states[0].burn_per_hour.map(Share::parts), Some(600_000));
    assert_eq!(states[0].used_up_at, Some(time(160)));
    let shares = limits.shares(&account, &five, &cost, &Spine::of(&tree), &accounts);
    // The first reading covers the window from 08:00, five hours before its reset, and one
    // request of the account was in it. The rise of twelve hundredths between the readings is
    // split by money: 3,000 and 9,000 micro-dollars, and nothing for the request of no price. The
    // request after the second reading is in no rise yet, and the request of another account in
    // none of this account.
    assert_eq!(
        parts(&shares, &requests),
        [
            Some(600_000),
            Some(30_000),
            Some(90_000),
            Some(0),
            None,
            None
        ]
    );
    let taken: u64 = shares
        .by_request
        .values()
        .map(|part| u64::from(*part))
        .sum();
    assert_eq!(taken, 720_000);
    assert_eq!(shares.unattributed, 0);
    // The fingerprint of the listed account names the same window.
    let by_print = AccountRef::Fingerprint {
        fingerprint: print('a'),
    };
    assert_eq!(
        limits.shares(&by_print, &five, &cost, &Spine::of(&tree), &accounts),
        shares
    );
}

/// A request whose session runs on no account that a source reported is on no account, and takes
/// no share of a window: the rises of the readings are not attributed. This holds on the tree of
/// B07 and after the join with B09 alike.
#[test]
fn a_request_on_no_account_takes_no_share_of_a_window() {
    let (log, requests) = log_of(false);
    let (tree, cost, limits) = projections(&log);
    let accounts = [listed()];
    let account = AccountRef::Listed {
        account: listed().id,
    };
    let five = LimitWindow::FiveHour {};
    let spine = Spine::of(&tree);
    assert!(
        spine
            .session(SessionId::new(time(0), random(8, 1)))
            .is_some(),
        "the session counts"
    );
    assert_eq!(
        cost.chains()
            .map(|(_, chain)| chain.requests.len())
            .sum::<usize>(),
        6
    );
    let shares = limits.shares(&account, &five, &cost, &spine, &accounts);
    assert_eq!(parts(&shares, &requests), [None; 6]);
    assert_eq!(shares.unattributed, 720_000);
    // The rate and the time it is used up read the readings alone.
    let states = limits.of(&account, &accounts, time(133));
    assert_eq!(states[0].burn_per_hour.map(Share::parts), Some(600_000));
    assert_eq!(states[0].used_up_at, Some(time(160)));
}
