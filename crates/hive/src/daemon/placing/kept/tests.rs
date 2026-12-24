//! The keeper against the lines of cost: over a drawn log both say the same of each place after each
//! batch, and the keeper never says less than it could.

use std::cell::Cell;
use std::num::NonZeroUsize;
use std::sync::LazyLock;

use hive_api::server::read::{Rows, Unfollowed, Unmade, World as Seen};
use hive_api::server::rows::{self, Named};
use hive_core::account::Account;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::cost::{Billing, Count, Money, PriceTable, TokenCountFields, TokenCounts};
use hive_core::event::{
    Event, EventFields, EventId, EventKey, Kind as _, KindName, ReportKey, Source, agent,
    model_request, placement, run, session,
};
use hive_core::id::{ExternalId, NodeId, PersonId, RANDOM_BYTES, WorkspaceId};
use hive_core::placement::{AccountSource, DialSetting, Reason, Tier, TierSource};
use hive_core::spine::{AgentOutcome, EndCause, Hosting, RunOutcome, Trigger};
use hive_core::time::Duration;
use hive_router::budget::Spending as _;
use hive_store::contract::StoreError;
use hive_store::contract::{
    Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId, Writer as _,
};
use hive_store::log::fold::{
    Folded, FoldedAt, FoldedRead, FoldedWrite as _, Folding, Group as OfFold, Mark, MemoryFolds,
    Narrow, Order, Place as At, Row,
};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::{CLOSE_AFTER_MS, Tree};
use proptest::prelude::*;

use super::super::budgets::Told;
use super::super::spent::{Holds, Weighed};
use super::super::world::{self, World, account_id, at, model, project_id, tree_of_projects};
use super::*;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/placing/kept.rs";

/// The shipped prices.
static PRICES: LazyLock<PriceTable> = LazyLock::new(|| World::new("keeper-prices").prices());

/// Prices that are twice as high.
static DEARER: LazyLock<PriceTable> = LazyLock::new(|| {
    let mut prices = PRICES.clone().into_fields();
    for row in &mut prices.tokens {
        let twice = Money::from_micros(row.per_million.micros() * 2);
        row.per_million = twice.expect("a price of a test");
    }
    PriceTable::new(prices).expect("the prices of a test")
});

const HOUR: i64 = 60;

/// What comes next in a drawn log. The sessions are numbered from 0 to 7. Each of the first six has an agent
/// of its own, and 6 and 7 are later ones of the agents 0 and 1. The agents 0 and 3 are of one run, 1 and 4
/// of another, and 2 and 5 of the third, which the first one started.
#[derive(Clone, Debug)]
enum Next {
    /// A session starts, and before it its agent and its run where nothing of theirs came.
    Starts(u8),
    /// Something other than a start says that a session is there, as telemetry does, with its agent and its
    /// run as at its start.
    Meets(u8),
    /// Hive launches a session, with its agent and its run as at its start, which comes later.
    Launches(u8),
    /// A worker starts in the run of a session, and has no session of its own. The workers are numbered from
    /// 6 to 8, and the sessions from 0 to 2 report them.
    Hires(u8, u8),
    /// A request of a session, under the agent of another one or a worker where it names one, of a model
    /// with a price or of one with none.
    Works(u8, Option<u8>, bool, u16),
    /// The harness's own figure of the cost of a session.
    Reads(u8, u16),
    /// The report of a start: the account, and the session that it continues.
    Reports(u8, bool, Option<u8>),
    /// A session is resumed, or a placement is decided in it, for its agent or for a worker of it.
    GoesOn(u8, Option<Option<u8>>),
    Ends(u8),
    /// A run is over, with every other one that an agent of it links to it: each session ends, and each run
    /// closes as the daemon closes one that went quiet.
    /// A day goes by, and then it folds with all that is in it, or it does not yet.
    Rests(u8, bool),
    /// An event comes again: a request with other tokens, and it or the start of a session under the agent
    /// of another one where it names one, or the start of a worker in the run of that one. The number counts
    /// the events that were written, from 0, and starts over at the end.
    Again(u16, u16, Option<u8>),
    Waits(i64),
    /// The clock is set back by so many hours.
    SetsBack(i64),
    /// What ended a day ago folds.
    Folds,
    /// What ended a day ago folds once the projections took the next batch, before the keeper is brought up
    /// to it. No draw gives it, since the hub lets no fold come there.
    FoldsBetween,
    /// A start of a run comes that is so many hours older than now, under another run or under none.
    Under(u8, Option<u8>, i64),
    /// The prices of the asks change.
    Prices,
    /// The daemon starts again.
    StartsAgain,
    /// The projections are rebuilt beside the keeper, as for other prices.
    Rebuilds,
    /// The list of the accounts changed.
    Lists,
}

fn next() -> impl Strategy<Value = Next> {
    let one = 0_u8..8;
    prop_oneof![
        4 => one.clone().prop_map(Next::Starts),
        1 => one.clone().prop_map(Next::Launches),
        1 => one.clone().prop_map(Next::Meets),
        3 => (one.clone(), 6_u8..9).prop_map(|(of, worker)| Next::Hires(of, worker)),
        9 => (one.clone(), prop::option::weighted(0.4, 0_u8..9), prop::bool::weighted(0.8), any::<u16>())
            .prop_map(|(of, by, priced, tokens)| Next::Works(of, by, priced, tokens)),
        1 => (one.clone(), any::<u16>()).prop_map(|(of, cents)| Next::Reads(of, cents)),
        3 => (one.clone(), any::<bool>(), prop::option::of(one.clone()))
            .prop_map(|(of, listed, after)| Next::Reports(of, listed, after)),
        2 => (one.clone(), prop::option::weighted(0.7, prop::option::of(6_u8..9)))
            .prop_map(|(of, placed)| Next::GoesOn(of, placed)),
        3 => one.prop_map(Next::Ends),
        3 => (0_u8..3, prop::bool::weighted(0.7)).prop_map(|(run, folds)| Next::Rests(run, folds)),
        3 => (any::<u16>(), any::<u16>(), prop::option::of(0_u8..6))
            .prop_map(|(of, tokens, by)| Next::Again(of, tokens, by)),
        3 => prop::sample::select(vec![1, 9, 26, 50]).prop_map(Next::Waits),
        1 => prop::sample::select(vec![1, 26, 50]).prop_map(Next::SetsBack),
        3 => Just(Next::Folds),
        1 => (0_u8..3, prop::option::of(0_u8..3), prop::sample::select(vec![0, 30, 200]))
            .prop_map(|(run, over, hours)| Next::Under(run, over.filter(|over| *over != run), hours)),
        1 => Just(Next::Prices),
        1 => Just(Next::StartsAgain),
        1 => Just(Next::Rebuilds),
        1 => Just(Next::Lists),
    ]
}

/// A daemon over a log, as far as the keeper reads it.
struct Played {
    store: MemoryStore,
    followers: Followers,
    folds: MemoryFolds,
    folding: Folding,
    clock: SimulatedClock,
    held: Lines,
    seen: Seen,
    keeper: Keeper,
    /// Whether something came by which the keeper is behind, though the log says nothing new.
    is_behind: bool,
    /// The events that were written, and those that wait, each with the batches that it is late by.
    written: Vec<EventFields>,
    /// How many groups folded.
    folded: usize,
    /// Whether what ended folds before the keeper is brought up to the next batch.
    folds_between: bool,
    /// Whether a run that another one had taken in stands by itself since the last batch, by a fold.
    is_parted: bool,
    /// How often the keeper read the rows of all that folded.
    read_all: usize,
    /// Whether the prices of the asks are the higher ones.
    is_dearer: bool,
    waits: Vec<(u8, EventFields)>,
    /// How often the keeper answered.
    answered: usize,
}

fn followed() -> Followers {
    let mut followers = Followers::new();
    let named = "each projection has a name of its own";
    followers.add_parted(Tree::default()).expect(named);
    let cost = Cost::new(PRICES.clone(), Zone::utc());
    followers.add_parted(cost).expect(named);
    followers.add(Told::default()).expect(named);
    followers.add(Moved::default()).expect(named);
    followers
}

/// The projections as the views read them, with the rows of what folded.
fn projected<'a>(
    followers: &'a Followers,
    none: &'a Unfollowed,
    seen: &'a Seen,
    now: Timestamp,
    rows: Option<Rows<'a>>,
) -> Projected<'a> {
    let known = "the projection was added";
    Projected {
        tree: followers.get::<Tree>().expect(known),
        activity: &none.activity,
        decisions: &none.decisions,
        cost: followers.get::<Cost>().expect(known),
        time: &none.time,
        limits: &none.limits,
        tasks: &none.tasks,
        projects: &[],
        world: seen,
        made: &Unmade,
        here: None,
        at: now,
        rows,
    }
}

/// The id that the harness gives a session, from which the one of Hive is derived.
fn named(of: u8) -> ExternalId {
    ExternalId::from_reported(&format!("harness-{of}")).expect("an id")
}

fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).expect("a duration")
}

fn session_of(of: u8) -> SessionId {
    let harness = "claude-code".parse().expect("a harness");
    SessionId::derived(&harness, None, &named(of))
}

/// The run that Hive opened around a session. Where that session continues another one, the run of that one
/// takes it in.
fn run_id(of: u8) -> RunId {
    RunId::derived(session_of(of))
}

/// The id of the harness of a worker.
fn named_worker(worker: u8) -> ExternalId {
    ExternalId::from_reported(&format!("worker-{worker}")).expect("the id of a worker")
}

/// The agent of a session, or, from 6 on, a worker, whose id is derived from the session that reported it.
fn agent_id(of: u8) -> AgentId {
    match of.checked_sub(6) {
        Some(host) => AgentId::worker(session_of(host), &named_worker(of)),
        None => world::agent_id(of),
    }
}

/// The number of the agent of a session.
const fn agent_of(of: u8) -> u8 {
    of % 6
}

const fn mark() -> [u8; 32] {
    [0; 32]
}

impl Played {
    fn new(accounts: Vec<Account>) -> Self {
        let mut held = Lines::default();
        held.knows(&[tree_of_projects()]);
        // The work of the second run is held by the project 1 as well, though its own is no other's.
        held.beside(run_id(1), project_id(1));
        Self {
            store: MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_u128(7))),
            followers: followed(),
            folds: MemoryFolds::default(),
            folding: Folding::new(millis(86_400_000), millis(3_600_000)),
            clock: SimulatedClock::new(at(0)),
            held,
            seen: Seen {
                projects: vec![(None, tree_of_projects())],
                accounts,
                profiles: Vec::new(),
                nodes: Vec::new(),
                online_after: millis(60_000),
                windows: Vec::new(),
            },
            keeper: Keeper::default(),
            is_behind: false,
            written: Vec::new(),
            folded: 0,
            folds_between: false,
            is_parted: false,
            read_all: 0,
            is_dearer: false,
            waits: Vec::new(),
            answered: 0,
        }
    }

    fn mark(&self) -> Mark {
        Mark::of("test", "prices", "UTC", &self.followers.versions(), &mark())
    }

    /// An event of a session, or of its agent or its run alone.
    fn event(&self, of: u8, depth: u8, data: Data) -> EventFields {
        let now = self.clock.now();
        let n = u8::try_from(self.written.len() + self.waits.len()).unwrap_or(u8::MAX);
        let mut random = [n; RANDOM_BYTES];
        random[0] = depth;
        EventFields {
            id: EventId::new(now, random),
            at: now,
            node: NodeId::new(at(0), [5; RANDOM_BYTES]),
            source: if depth == 3 {
                Source::Hook
            } else {
                Source::Hive
            },
            run: Some(run_id(of % 3)),
            agent: (depth > 1).then(|| agent_id(agent_of(of))),
            session: (depth > 2).then(|| session_of(of)),
            turn: None,
            actor: None,
            data,
        }
    }

    fn start_of(of: u8) -> (ExternalId, EventId) {
        let harness_id = named(of);
        let key = EventKey {
            session: session_of(of),
            kind: KindName::of::<session::Started>(),
            harness_id: harness_id.clone(),
        };
        (harness_id, EventId::derived(&key))
    }

    /// The start of the run of a session, under another one or under none.
    fn run_started(&self, of: u8, parent: Option<RunId>) -> EventFields {
        let person = PersonId::new(at(0), [9; RANDOM_BYTES]);
        let start = run::Started {
            project: project_id(of % 3 % 2 + 1),
            name: format!("run-{}", of % 3).parse().expect("a name of a run"),
            trigger: if parent.is_some() {
                Trigger::Run
            } else {
                Trigger::Person
            },
            parent,
            step: None,
            r#loop: None,
            shape: None,
            ticket: None,
            owner: person,
        };
        let mut event = self.event(of, 1, start.into());
        event.actor = Some(match parent {
            Some(_) => Actor::Agent { agent: agent_id(0) },
            None => Actor::Person { person },
        });
        event
    }

    /// The start of the run of a session and the one of its agent, each where none came.
    fn opened(&self, of: u8) -> Vec<EventFields> {
        let parent = (of % 3 == 2).then(|| run_id(0));
        let is_known = |event: &EventFields, id: Option<AgentId>| match event.data {
            Data::RunStarted(_) => id.is_none() && event.run == Some(run_id(of % 3)),
            Data::AgentStarted(_) => id.is_some() && event.agent == id,
            _ => false,
        };
        let known = |id: Option<AgentId>| {
            let waits = self.waits.iter().map(|(_, event)| event);
            self.written
                .iter()
                .chain(waits)
                .any(|event| is_known(event, id))
        };
        let mut events = Vec::new();
        if !known(None) {
            events.push(self.run_started(of, parent));
        }
        let agent = agent_of(of);
        if !known(Some(agent_id(agent))) {
            let start = agent::Started {
                parent: (agent > 2).then(|| agent_id((agent + 1) % 3)),
                step: None,
                template: None,
                name: format!("agent-{agent}")
                    .parse()
                    .expect("a name of an agent"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            };
            events.push(self.event(of, 2, start.into()));
        }
        events
    }

    fn started(&self, of: u8) -> Vec<EventFields> {
        let mut events = self.opened(of);
        let (harness_id, id) = Self::start_of(of);
        let start = session::Started {
            harness: "claude-code".parse().expect("a harness"),
            workspace: WorkspaceId::new(at(0), [7; RANDOM_BYTES]),
            harness_id: Some(harness_id),
        };
        let mut event = self.event(of, 3, start.into());
        event.id = id;
        events.push(event);
        events
    }

    /// The events of one step, or what it does to the daemon.
    fn plays(&mut self, next: &Next) -> Vec<EventFields> {
        match next {
            Next::Starts(of) => self.started(*of),
            Next::Meets(of) => {
                let mut events = self.opened(*of);
                let met = session::Met {
                    harness: "claude-code".parse().expect("a harness"),
                    harness_id: named(*of),
                };
                events.push(self.event(*of, 3, met.into()));
                events
            }
            Next::Launches(of) => {
                let mut events = self.opened(*of);
                let launch = session::Launched {
                    rotation: None,
                    carry: None,
                    continues: None,
                };
                let mut event = self.event(*of, 3, launch.into());
                event.source = Source::Hive;
                events.push(event);
                events
            }
            Next::Hires(of, worker) => {
                let start = agent::Started {
                    parent: Some(agent_id(agent_of(*of))),
                    step: None,
                    template: None,
                    name: format!("worker-{worker}")
                        .parse()
                        .expect("a name of an agent"),
                    role: None,
                    hosting: Hosting::InSession,
                    brief: None,
                    worker: Some(agent::Worker {
                        session: session_of(worker - 6),
                        harness_id: named_worker(*worker),
                    }),
                };
                let mut event = self.event(*of, 2, start.into());
                event.agent = Some(agent_id(*worker));
                event.id = EventId::derived(&EventKey {
                    session: session_of(worker - 6),
                    kind: KindName::of::<agent::Started>(),
                    harness_id: named_worker(*worker),
                });
                vec![event]
            }
            Next::Works(of, by, priced, tokens) => {
                // Half of them have an id of the harness, from which their own is derived.
                let count = self.written.len() + self.waits.len();
                let named = ExternalId::from_reported(&format!("request-{count}"));
                let named = named.ok().filter(|_| tokens % 2 == 0);
                let used = TokenCountFields {
                    output: Count::new(u64::from(*tokens)).expect("a count"),
                    ..TokenCountFields::default()
                };
                let request = model_request::Completed {
                    harness_id: named.clone(),
                    model: if *priced {
                        model("opus")
                    } else {
                        DialSetting::from_reported("claude-unheard-9").expect("a model")
                    },
                    tokens: TokenCounts::new(used).expect("tokens"),
                    billing: Billing::NONE,
                };
                let mut event = self.event(*of, 3, request.into());
                if let Some(harness_id) = named {
                    event.id = EventId::derived(&EventKey {
                        session: session_of(*of),
                        kind: KindName::of::<model_request::Completed>(),
                        harness_id,
                    });
                }
                if let Some(by) = by {
                    event.agent = Some(agent_id(*by));
                    event.run = Some(run_id(by % 3));
                }
                vec![event]
            }
            Next::Reads(of, cents) => {
                let read = session::StatusRead {
                    harness_version: None,
                    model: Some(model("opus")),
                    effort: None,
                    harness_cost: Money::from_micros(u64::from(*cents) * 10_000).ok(),
                    context: None,
                    context_window: None,
                    limits: Vec::new(),
                    cache: None,
                    profile: None,
                };
                vec![self.event(*of, 3, read.into())]
            }
            Next::Reports(of, listed, after) => {
                let about = Self::start_of(*of).1;
                let derived = after
                    .filter(|after| after != of)
                    .map(|after| session::Derivation {
                        how: session::DerivedHow::Resumed,
                        session: Self::start_of(after).0,
                    });
                let report = session::Reported {
                    about,
                    on: session::ReportOn::Started {
                        model: Some(model("opus")),
                        effort: None,
                        account: listed.then(|| AccountRef::Listed {
                            account: account_id(1),
                        }),
                        derived_from: Some(derived.into_iter().collect()),
                    },
                };
                let mut event = self.event(*of, 3, report.into());
                event.id = EventId::reported(&ReportKey {
                    about,
                    kind: KindName::try_from(session::Reported::NAME.to_owned()).expect("a kind"),
                    source: Source::Hook,
                });
                vec![event]
            }
            Next::GoesOn(of, None) => {
                let resumed = session::Resumed {
                    rotation: None,
                    placement: None,
                };
                vec![self.event(*of, 3, resumed.into())]
            }
            Next::GoesOn(of, Some(worker)) => {
                let chosen = placement::Chosen {
                    harness: "claude-code".parse().expect("a harness"),
                    node: NodeId::new(at(0), [5; RANDOM_BYTES]),
                    workspace: WorkspaceId::new(at(0), [7; RANDOM_BYTES]),
                    tier: Tier::Deep,
                    model: model("opus"),
                    effort: None,
                    account: Some(AccountRef::Listed {
                        account: account_id(1),
                    }),
                    reason: Reason {
                        harness: None,
                        tier: TierSource::Default {},
                        downgraded_from: None,
                        account: Some(AccountSource::Priority {}),
                        node: None,
                        workspace: None,
                    },
                };
                let decided = placement::Decided::by_the_router(chosen, placement::Level::Enforce);
                let mut event = self.event(*of, 3, decided.into());
                event.source = Source::Hive;
                event.agent = worker.map(agent_id).or(event.agent);
                vec![event]
            }
            Next::Ends(of) => {
                let end = session::Ended {
                    cause: EndCause::Closed {},
                    harness_id: None,
                };
                vec![self.event(*of, 3, end.into())]
            }
            Next::Rests(run, _) => {
                let tree = self.followers.get::<Tree>().expect("the tree");
                let group = tree.group(run_id(*run));
                let is_known = |of: &u8| {
                    let group = group.as_ref();
                    group.is_some_and(|group| group.sessions.contains(&session_of(*of)))
                };
                let known: Vec<u8> = (0..8).filter(is_known).collect();
                let mut events = Vec::new();
                for of in known {
                    events.extend(self.plays(&Next::Ends(of)));
                }
                self.with_ids(events)
            }
            Next::Again(of, tokens, by) => {
                let of = usize::from(*of).checked_rem(self.written.len());
                let Some(mut event) = of.map(|of| self.written[of].clone()) else {
                    return Vec::new();
                };
                if let Data::ModelRequestCompleted(request) = &mut event.data {
                    let used = TokenCountFields {
                        output: Count::new(u64::from(*tokens)).expect("a count"),
                        ..TokenCountFields::default()
                    };
                    request.tokens = TokenCounts::new(used).expect("tokens");
                }
                let is_of_session = matches!(
                    event.data,
                    Data::ModelRequestCompleted(_) | Data::SessionStarted(_)
                );
                if let Some(by) = by.filter(|_| is_of_session) {
                    event.agent = Some(agent_id(by));
                    event.run = Some(run_id(by % 3));
                }
                let is_of_worker = matches!(
                    &event.data,
                    Data::AgentStarted(start) if start.worker.is_some()
                );
                if let Some(by) = by.filter(|_| is_of_worker) {
                    event.run = Some(run_id(by % 3));
                }
                // The earlier of two texts of one id stands.
                let earlier = i64::from(tokens % 3) * 13 * HOUR * 60_000;
                let earlier = Timestamp::from_unix_millis(event.at.unix_millis() - earlier);
                event.at = earlier.expect("a time of a test");
                vec![event]
            }
            Next::Waits(hours) => {
                let millis = u64::try_from(hours * HOUR * 60_000).expect("a time to wait");
                self.clock
                    .advance(Duration::from_millis(millis).expect("a duration"));
                Vec::new()
            }
            Next::SetsBack(hours) => {
                let back = self.clock.now().unix_millis() - hours * HOUR * 60_000;
                let back = Timestamp::from_unix_millis(back);
                self.clock.set(back.expect("a time of a test"));
                Vec::new()
            }
            Next::Folds => {
                self.folds();
                Vec::new()
            }
            Next::FoldsBetween => {
                self.folds_between = true;
                Vec::new()
            }
            Next::Under(run, over, hours) => {
                let mut start = self.run_started(*run, over.map(run_id));
                let earlier = start.at.unix_millis() - hours * HOUR * 60_000;
                start.at = Timestamp::from_unix_millis(earlier).expect("a time of a test");
                vec![start]
            }
            Next::Prices => {
                self.is_dearer = !self.is_dearer;
                Vec::new()
            }
            Next::StartsAgain => {
                self.followers = followed();
                self.keeper = Keeper::default();
                Vec::new()
            }
            Next::Rebuilds => {
                self.followers = followed();
                self.is_behind = true;
                Vec::new()
            }
            Next::Lists => {
                let accounts = &mut self.seen.accounts;
                *accounts = if accounts.is_empty() {
                    World::accounts()
                } else {
                    Vec::new()
                };
                self.is_behind = true;
                Vec::new()
            }
        }
    }

    /// Gives each event of one step an id of its own, where the count of the events gives one for them all.
    fn with_ids(&self, mut events: Vec<EventFields>) -> Vec<EventFields> {
        let count = u8::try_from(self.written.len() + self.waits.len()).unwrap_or(u8::MAX);
        for (n, event) in (0_u8..).zip(&mut events) {
            let mut random = [count; RANDOM_BYTES];
            (random[0], random[1]) = (4, n);
            event.id = EventId::new(event.at, random);
        }
        events
    }

    /// What comes of a step beside its events. After the last end of a run the daemon closes it, an hour
    /// after that end as the ingest does, and what is over folds after a day.
    fn takes(&mut self, next: &Next) {
        if !matches!(next, Next::Folds | Next::FoldsBetween) {
            self.batch();
        }
        if let Next::Rests(_, folds) = next {
            self.clock.advance(millis(CLOSE_AFTER_MS));
            let tree = self.followers.get::<Tree>().expect("the tree");
            let closes = tree.to_close(self.clock.now()).into_iter();
            let closed = closes.map(|(run, at)| {
                let outcome = RunOutcome::Closed;
                let mut event = self.event(0, 1, run::Ended { outcome }.into());
                (event.run, event.at) = (Some(run), at);
                event
            });
            let closed = self.with_ids(closed.collect());
            self.waits
                .extend(closed.into_iter().map(|event| (0, event)));
            self.batch();
            self.clock.advance(millis(25 * 3_600_000));
            if *folds {
                self.folds();
            }
        }
    }

    /// The run that each run counts as.
    fn counted(&self) -> [RunId; 3] {
        let tree = self.followers.get().expect("the tree");
        let told = self.followers.get().expect("the budgets");
        let runs = Runs { tree, told };
        [0, 1, 2].map(|run| runs.counts_as(run_id(run)))
    }

    fn folds(&mut self) {
        let before = self.counted();
        let (none, mark) = (Unfollowed::default(), self.mark());
        let (seen, now) = (&self.seen, self.clock.now());
        let mut folds = std::mem::take(&mut self.folds);
        let reader = self.store.reader();
        let folded = self.followers.fold(
            &self.clock,
            &mut self.folding,
            &mark,
            &reader,
            &mut folds,
            |followers, group| rows::of_group(&projected(followers, &none, seen, now, None), group),
        );
        self.folds = folds;
        let folded = folded.expect("the fold of a test passes");
        assert!(folded.failed.is_empty(), "{:?}", folded.failed);
        self.folded += folded.folded.len();
        self.is_parted |= self.counted() != before;
    }

    /// Writes what is due as one batch, and brings the projections and then the keeper up to it.
    fn batch(&mut self) {
        let waits = std::mem::take(&mut self.waits);
        let (due, later): (Vec<_>, Vec<_>) = waits.into_iter().partition(|(late, _)| *late == 0);
        self.waits = later
            .into_iter()
            .map(|(late, event)| (late - 1, event))
            .collect();
        let due: Vec<EventFields> = due.into_iter().map(|(_, event)| event).collect();
        let texts: Vec<String> = (due.iter().cloned())
            .map(|fields| Event::new(fields).expect("an event of a test keeps its rules"))
            .map(|event| serde_json::to_string(&event).expect("an event is JSON"))
            .collect();
        if !texts.is_empty() {
            self.store.append(texts).expect("the store takes a batch");
        }
        self.written.extend(due);
        let reader = self.store.reader();
        let caught = self.followers.catch_up_folded(&reader, &self.folds);
        let caught = caught.expect("the projections catch up");
        let reached = self.followers.at();
        let moved = self.followers.get::<Moved>().expect("the marks");
        let is_behind = self.is_behind || self.keeper.at != reached.copied();
        let answers = self.keeper.at(reached, moved, &self.seen.accounts);
        assert_eq!(
            answers.is_none(),
            is_behind || reached.is_none(),
            "one that is behind answers nothing: {RULES}"
        );
        self.folds.unfold(&caught.back).expect("the rows go");
        if !caught.back.is_empty() {
            moved.came_back();
        }
        if std::mem::take(&mut self.folds_between) {
            self.folds();
        }
        self.brings_up().expect("the keeper is brought up");
        (self.is_behind, self.is_parted) = (false, false);
    }

    /// Brings the keeper up to the projections.
    fn brings_up(&mut self) -> Result<(), Problem> {
        let reader = self.store.reader();
        let mark = self.mark();
        let named = Named::seed(&self.folds, &mark).expect("the names of the rows");
        let none = Unfollowed::default();
        let watched = Watched {
            folds: &self.folds,
            read_all: Cell::new(0),
        };
        let moved = self.followers.get::<Moved>().expect("the marks");
        let reached = self.followers.at();
        let rows = Rows {
            folds: &watched,
            mark,
            log: &reader,
            named: &named,
        };
        let state = projected(
            &self.followers,
            &none,
            &self.seen,
            self.clock.now(),
            Some(rows),
        );
        let runs = Runs {
            tree: state.tree,
            told: self.followers.get().expect("the budgets"),
        };
        let brought = self.keeper.bring_up(moved, reached, &state, runs);
        self.read_all += watched.read_all.get();
        brought
    }

    /// The lines of cost as the views give them, with the rows that stand now.
    fn lines(&self) -> OfViews {
        let mark = self.mark();
        let named = Named::seed(&self.folds, &mark).expect("the names of the rows");
        let (none, reader) = (Unfollowed::default(), self.store.reader());
        let rows = Rows {
            folds: &self.folds,
            mark,
            log: &reader,
            named: &named,
        };
        let now = self.clock.now();
        let state = projected(&self.followers, &none, &self.seen, now, Some(rows));
        let mut all = state.cost_lines(None, None).expect("the lines read");
        all.sort_by_key(|line| line.session);
        let sessions = [0, 6].map(session_of).into_iter();
        let of_folded = sessions.map(|session| {
            let lines = rows::cost_lines_of_session(&state, session);
            lines.expect("the rows read").len()
        });
        OfViews {
            all,
            of_folded: of_folded.sum(),
        }
    }

    /// Both sums of each place that a spawn in each run would ask for.
    fn checks(&mut self, case: &str) -> Result<(), TestCaseError> {
        let mark = self.mark();
        let named = Named::seed(&self.folds, &mark).expect("the names of the rows");
        let (none, reader) = (Unfollowed::default(), self.store.reader());
        let rows = Rows {
            folds: &self.folds,
            mark,
            log: &reader,
            named: &named,
        };
        let now = self.clock.now();
        let state = projected(&self.followers, &none, &self.seen, now, Some(rows));
        let runs = Runs {
            tree: state.tree,
            told: self.followers.get().expect("the budgets"),
        };
        let mut lines = state.cost_lines(None, None).expect("the lines read");
        for line in &mut lines {
            line.run = runs.counts_as(line.run);
        }
        let prices = Prices {
            table: Some(if self.is_dearer { &DEARER } else { &PRICES }),
            at: now,
        };
        let above = |run: RunId| runs.above(run);
        let plain = Spends::of(&lines, &above, &self.held, &Zone::utc(), prices);
        let Some(reached) = self.followers.at() else {
            return Ok(());
        };
        let moved = self.followers.get::<Moved>().expect("the marks");
        let accounts = &self.seen.accounts;
        let Some(keeper) = self.keeper.at(Some(reached), moved, accounts) else {
            return Err(TestCaseError::fail(format!(
                "{case}: it is behind: {RULES}"
            )));
        };
        // An ask of just before midnight may come after the sums of the new day.
        let before = Timestamp::from_unix_millis(now.unix_millis() - 24 * HOUR * 60_000);
        let days = [now, before.expect("the day before")].map(|at| Zone::utc().day(at));
        let standing = (0..3).map(run_id);
        let standing = standing.filter(|run| state.tree.run(*run).is_some());
        for (run, day) in standing.flat_map(|run| days.map(|day| (run, day))) {
            let line = runs.line(run);
            let Some(project) = runs.started(run).map(|run| run.project) else {
                continue;
            };
            let projects = self.held.of(runs.counts_as(run), project);
            let asked = Asked {
                day,
                runs: &line,
                projects: &projects,
                held: &self.held,
            };
            let Some(kept) = keeper.spends(asked, runs, prices) else {
                let is_known = line.iter().all(|run| runs.started(*run).is_some());
                let may_lack = !is_known || self.is_parted;
                prop_assert!(may_lack, "{case}: it lacks {run} of {line:?}: {RULES}");
                continue;
            };
            self.answered += 1;
            let holds = Holds::default();
            let of = |spends| Weighed {
                spends,
                holds: &holds,
            };
            let (plain, kept) = (of(&plain), of(&kept));
            for run in &line {
                prop_assert_eq!(
                    kept.run(*run),
                    plain.run(*run),
                    "{}: {}: {}",
                    case,
                    run,
                    RULES
                );
            }
            for one in &projects {
                let (kept, plain) = (kept.project(*one, day), plain.project(*one, day));
                prop_assert_eq!(kept, plain, "{}: {} on {}: {}", case, one, day, RULES);
            }
            let places = (line.iter().map(|run| (Place::Run(*run), None)))
                .chain(projects.iter().map(|one| (Place::Project(*one), Some(day))))
                .chain([(Place::Account(account_id(1)), Some(day))]);
            for (place, day) in places {
                let (kept, plain) = (kept.unpriced(place, day), plain.unpriced(place, day));
                prop_assert_eq!(kept, plain, "{}: {:?}: {}", case, place, RULES);
            }
            let account = account_id(1);
            let (kept, plain) = (kept.account(account, day), plain.account(account, day));
            prop_assert_eq!(kept, plain, "{}: the account on {}: {}", case, day, RULES);
        }
        Ok(())
    }
}

/// What the views say of cost ([`Played::lines`]).
#[derive(Debug, PartialEq)]
struct OfViews {
    all: Vec<CostLine>,
    /// How many lines the rows of the sessions 0 and 6 give, each asked for alone.
    of_folded: usize,
}

/// The rows of what folded, with a count of how often those of every session are read.
struct Watched<'a> {
    folds: &'a MemoryFolds,
    read_all: Cell<usize>,
}

impl FoldedRead for Watched<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<At>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        if narrow.run.is_none() && narrow.session.is_none() {
            self.read_all.set(self.read_all.get() + 1);
        }
        self.folds.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.folds.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.folds.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<OfFold>, StoreError> {
        self.folds.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<OfFold>, StoreError> {
        self.folds.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.folds.folded()
    }
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// The measure of the keeper: events that come late, come again, and are read anew after a start and
    /// after a fold.
    #[test]
    fn the_sums_that_are_kept_are_those_of_the_lines_after_each_batch(
        drawn in prop::collection::vec((next(), late()), 1..40),
    ) {
        holds(&drawn)?;
    }

    /// The same where each session starts at first, so that most runs that end do fold.
    #[test]
    fn the_sums_that_are_kept_are_those_of_the_lines_where_runs_fold(
        starts in Just((0_u8..6).collect::<Vec<u8>>()).prop_shuffle(),
        drawn in prop::collection::vec((prop_oneof![3 => next(), 1 => rests()], late()), 1..30),
    ) {
        let starts = starts.into_iter().map(|of| (Next::Starts(of), 0));
        holds(&starts.chain(drawn).collect::<Vec<_>>())?;
    }
}

/// By how many batches the first event of a step is late.
fn late() -> impl Strategy<Value = u8> {
    prop::sample::select(vec![0_u8, 0, 0, 1, 3])
}

/// A run that ends with all that goes with it, and folds.
fn rests() -> impl Strategy<Value = Next> {
    (0_u8..3).prop_map(|run| Next::Rests(run, true))
}

/// Whether both sums say the same after each step of a drawn log.
fn holds(drawn: &[(Next, u8)]) -> Result<(), TestCaseError> {
    let mut played = Played::new(World::accounts());
    for (n, (next, late)) in drawn.iter().enumerate() {
        let events = played.plays(next);
        // The later of the events of one step may come before the first.
        let events = events.into_iter().enumerate();
        let late = events.map(|(n, event)| (if n == 0 { *late } else { 0 }, event));
        played.waits.extend(late);
        played.takes(next);
        played.checks(&format!("{n}: {next:?}"))?;
    }
    Ok(())
}

/// Plays steps by hand, each with no delay, and gives how often the keeper answered.
fn plays(steps: &[Next]) -> usize {
    played(&none_late(steps)).answered
}

/// Steps with no delay.
fn none_late(steps: &[Next]) -> Vec<(Next, u8)> {
    steps.iter().map(|next| (next.clone(), 0)).collect()
}

/// [`plays`], where so many groups of runs fold.
fn plays_folding(folded: usize, steps: &[Next]) -> usize {
    let played = played(&none_late(steps));
    assert_eq!(played.folded, folded, "what folds: {steps:?}");
    played.answered
}

/// [`plays`], where the first event of a step comes so many batches late.
fn plays_late(steps: &[(Next, u8)]) -> usize {
    played(steps).answered
}

/// What stands once these steps were played, with the keeper asked after each.
fn played(steps: &[(Next, u8)]) -> Played {
    let mut played = Played::new(World::accounts());
    for (n, (next, late)) in steps.iter().enumerate() {
        let events = played.plays(next).into_iter().enumerate();
        let events = events.map(|(n, event)| (if n == 0 { *late } else { 0 }, event));
        played.waits.extend(events);
        played.takes(next);
        if let Err(error) = played.checks(&format!("{n}: {next:?}")) {
            panic!("{error}");
        }
    }
    played
}

/// Requests of sessions that ended a day ago come late, and these fold before the keeper is brought up to
/// the batch that holds the requests: one that gave something before, and one that did not.
#[test]
fn a_fold_between_the_log_and_the_keeper_loses_nothing() {
    use Next::{FoldsBetween, Rests, Starts, Waits, Works};
    let steps = [
        (Starts(0), 0),
        (Works(0, None, true, 900), 0),
        (Waits(1), 0),
        (Starts(6), 0),
        (Works(0, None, true, 700), 6),
        (Works(6, None, true, 500), 5),
        (Starts(1), 0),
        (Rests(0, false), 0),
        (Works(1, None, true, 4), 0),
        (FoldsBetween, 0),
        (Starts(2), 0),
        (Works(2, None, true, 5), 0),
    ];
    let played = played(&steps);
    assert_eq!(played.folded, 1, "{RULES}");
    assert_eq!(played.waits, [], "{RULES}");
    assert!(played.answered >= 14, "{RULES}");
}

/// The start of a run comes a day late, with its end and that of its session. What the session spent counts
/// from then on, and all of it folds before the keeper is brought up to that start.
#[test]
fn a_run_whose_start_comes_with_its_fold_loses_nothing() {
    use Next::{Ends, Starts, Works};
    let mut played = played(&[
        (Starts(0), 0),
        (Works(2, None, false, 1), 0),
        (Starts(2), 1),
    ]);
    let mut events = played.plays(&Ends(2));
    let outcome = RunOutcome::Closed;
    let mut closed = played.event(2, 1, run::Ended { outcome }.into());
    let at = closed.at.unix_millis() + i64::try_from(CLOSE_AFTER_MS).expect("an hour");
    closed.at = Timestamp::from_unix_millis(at).expect("a time of a test");
    events.push(closed);
    let events = played.with_ids(events).into_iter();
    played.waits.extend(events.map(|event| (0, event)));
    played.clock.advance(millis(26 * 3_600_000));
    played.folds_between = true;
    played.batch();
    let checked = played.checks("a start of a run");
    checked.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((played.folded, played.waits.len()), (1, 0), "{RULES}");
    assert!(played.answered > 0, "{RULES}");
}

/// A run that folded goes on, and stands in memory again while its rows are still there, as until the daemon
/// wrote that they go. What it spent counts once: a row counts nothing while memory holds its session.
#[test]
fn a_run_that_comes_back_while_its_rows_stay_counts_once() {
    use Next::{Rests, Starts, Waits, Works};
    let steps = [
        Starts(0),
        Works(0, None, true, 900),
        Waits(1),
        Starts(6),
        Works(6, None, false, 700),
        Rests(0, true),
    ];
    let mut played = played(&none_late(&steps));
    assert_eq!(played.folded, 1, "{RULES}");
    let of_rows = played.lines();
    assert_eq!((of_rows.all.len(), of_rows.of_folded), (2, 2), "{RULES}");
    let rows = played.folds.clone();
    let goes_on = played.plays(&Works(0, None, true, 6)).into_iter();
    played.waits.extend(goes_on.map(|event| (0, event)));
    played.batch();
    let whole = played.lines();
    assert_ne!(played.folds, rows, "the rows went: {RULES}");
    let counts = "the two lines of before and one of today";
    assert_eq!(
        (whole.all.len(), whole.of_folded),
        (3, 0),
        "{counts}: {RULES}"
    );
    played.folds = rows;
    assert_eq!(played.lines(), whole, "{RULES}");
}

/// The clock was set back past the first day that the keeper holds: it answers for the days of then.
#[test]
fn a_clock_that_was_set_back_is_answered() {
    use Next::{SetsBack, Starts, Waits, Works};
    let steps = [
        Starts(0),
        Works(0, None, true, 900),
        Waits(50),
        Works(0, None, true, 4),
        SetsBack(50),
        Works(0, None, true, 5),
        Waits(50),
        Works(0, None, true, 6),
    ];
    let played = played(&none_late(&steps));
    assert!(played.answered >= 14, "{RULES}");
    // Right after the clock was set back an ask comes before the next batch.
    let now = played.clock.now();
    let runs = Runs {
        tree: played.followers.get().expect("the tree"),
        told: played.followers.get().expect("the budgets"),
    };
    let spent = |hours: i64| {
        let at = Timestamp::from_unix_millis(now.unix_millis() - hours * HOUR * 60_000);
        let at = at.expect("a time");
        let asked = Asked {
            day: Zone::utc().day(at),
            runs: &[run_id(0)],
            projects: &[],
            held: &played.held,
        };
        let table = Some(&*PRICES);
        (played.keeper.as_it_is()).spends(asked, runs, Prices { table, at })
    };
    assert!(spent(24).is_some(), "{RULES}");
    assert!(spent(72).is_none(), "{RULES}");
}

/// The first session of an agent comes after a later one of it, and another agent continues that first one:
/// this agent is taken in then, and so is what a third session did under it.
#[test]
fn an_agent_that_is_known_by_a_later_session_takes_another_one_in_once_its_first_one_comes() {
    use Next::{Meets, Reports, Starts, Works};
    let steps = [
        Reports(3, false, Some(0)),
        Meets(7),
        Starts(6),
        Starts(3),
        Works(7, Some(3), true, 900),
        Meets(0),
        Works(7, Some(3), true, 4),
    ];
    assert!(plays(&steps) >= 7, "{RULES}");
}

/// Telemetry met a session that a later one of another agent continues. Its own start says more of it, and
/// moves what the other one did.
#[test]
fn a_start_of_a_session_that_was_met_before_moves_the_one_that_continues_it() {
    use Next::{Meets, Reports, Rests, Starts, Works};
    let steps = [
        Reports(6, false, Some(4)),
        Meets(4),
        Rests(0, false),
        Works(6, None, true, 900),
        Starts(6),
        Starts(0),
        Starts(4),
        Works(6, None, true, 4),
    ];
    assert!(plays(&steps) >= 8, "{RULES}");
}

/// The earliest start of a run says which one it is under: the other one holds its work no longer.
#[test]
fn a_run_that_starts_again_under_another_one_counts_there_alone() {
    use Next::{Starts, Under, Works};
    let steps = [
        Starts(0),
        Starts(1),
        Starts(2),
        Works(2, None, true, 900),
        Under(2, Some(1), 30),
        Works(1, None, true, 4),
        Under(2, None, 200),
        Works(1, None, true, 5),
    ];
    assert!(plays(&steps) >= 12, "{RULES}");
}

/// What a request of unknown cost is taken to cost follows the prices of the ask.
#[test]
fn other_prices_weigh_what_has_none_anew() {
    use Next::{Again, Prices, Starts, Works};
    let steps = [
        Starts(0),
        Works(0, None, false, 60_000),
        Works(0, None, false, 50_000),
        Prices,
        Works(0, None, false, 40_000),
        Again(4, 30_000, None),
        Prices,
    ];
    assert!(plays(&steps) >= 10, "{RULES}");
}

/// A row that does not read would have all that folded read anew with each batch.
#[test]
fn a_row_that_does_not_read_is_tried_again_after_ten_minutes() {
    use Next::{Rests, Starts, Works};
    let steps = [
        Starts(0),
        Works(0, None, true, 900),
        Rests(0, true),
        Starts(1),
    ];
    let mut played = played(&none_late(&steps));
    let run = RunId::new(at(0), [99; RANDOM_BYTES]);
    let mut row = Row::new(
        rows::COSTS,
        "broken".to_owned(),
        At {
            at: Some(at(0)),
            id: uuid::Uuid::nil(),
        },
    );
    row.data = Some("no line of cost".to_owned());
    let broken = Folded {
        group: OfFold::of(run),
        mark: played.mark(),
        at: *played.followers.at().expect("the log has a position"),
        rows: vec![row],
    };
    played.folds.fold(&[broken]).expect("the row is written");
    played.keeper.forget();
    let tries = |played: &mut Played| {
        let before = played.read_all;
        let is_read = played.brings_up().is_ok();
        let moved = played.followers.get::<Moved>().expect("the marks");
        let answers = (played.keeper).at(played.followers.at(), moved, &played.seen.accounts);
        (is_read, answers.is_some(), played.read_all - before)
    };
    assert_eq!(tries(&mut played), (false, false, 1), "{RULES}");
    played.clock.advance(millis(TRY_AGAIN_MS - 1));
    assert_eq!(tries(&mut played), (true, false, 0), "{RULES}");
    played.clock.advance(millis(1));
    assert_eq!(tries(&mut played), (false, false, 1), "{RULES}");
    played.folds.unfold(&[run]).expect("the row goes");
    played.clock.advance(millis(TRY_AGAIN_MS));
    assert_eq!(tries(&mut played), (true, true, 1), "{RULES}");
    played.checks("mended").expect("both sums say the same");
}

/// What the keeper holds and what the marks remember does not grow with the log.
#[test]
fn what_folded_and_is_needed_no_more_is_let_go_of() {
    use Next::{Rests, Starts, Waits, Works};
    let steps = [
        Starts(0),
        Works(0, None, true, 900),
        Waits(1),
        Starts(6),
        Works(6, Some(6), false, 700),
        Rests(0, true),
        Starts(1),
        Waits(50),
        Works(1, None, true, 4),
    ];
    let played = played(&none_late(&steps));
    assert_eq!(played.folded, 1, "{RULES}");
    let stands = BTreeSet::from([session_of(1)]);
    let keeper = &played.keeper;
    let sessions = |of: &mut dyn Iterator<Item = &SessionId>| of.copied().collect::<BTreeSet<_>>();
    assert_eq!(sessions(&mut keeper.of.keys()), stands, "{RULES}");
    assert_eq!(sessions(&mut keeper.rests.keys()), stands, "{RULES}");
    let runs: Vec<RunId> = keeper.runs.keys().copied().collect();
    assert_eq!(runs, [run_id(1)], "{RULES}");
    assert!(
        keeper.named_in.is_empty() && keeper.days.len() == 1,
        "{RULES}"
    );
    let moved = played.followers.get::<Moved>().expect("the marks");
    let starts = moved.starts.borrow();
    assert_eq!(sessions(&mut starts.of.keys()), stands, "{RULES}");
    let agents: Vec<AgentId> = starts.by.keys().copied().collect();
    assert_eq!(agents, [agent_id(1)], "{RULES}");
}

/// Marks that start over with the projections say nothing of the log before.
#[test]
fn the_marks_start_over_as_ones_that_read_nothing() {
    let mut played = Played::new(World::accounts());
    let steps = [Next::Starts(0), Next::Reads(0, 5)];
    for step in &steps {
        let events = played.plays(step).into_iter().map(|event| (0, event));
        played.waits.extend(events);
        played.batch();
    }
    let marks = played.followers.get::<Moved>().expect("the marks");
    let mut marks = marks.clone();
    assert_ne!(marks, Moved::default(), "{RULES}");
    marks.reset();
    assert_eq!(marks, Moved::default(), "{RULES}");
}

/// A hook and the transcript both report a worker, so its start and its end come again all day long, and all
/// would be read anew with each.
#[test]
fn what_comes_again_of_a_worker_reads_nothing_else_anew() {
    let mut played = Played::new(World::accounts());
    for step in [Next::Starts(0), Next::Hires(0, 6)] {
        let events = played.plays(&step).into_iter().map(|event| (0, event));
        played.waits.extend(events);
        played.batch();
    }
    let again = |event: &EventFields| {
        let event = Event::new(event.clone()).expect("an event of a test keeps its rules");
        let mut store = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_u128(8)));
        let text = serde_json::to_string(&event).expect("an event is JSON");
        store.append(vec![text]).expect("the store takes an event");
        let one = core::num::NonZeroUsize::MIN;
        let page = store.reader().read(&Scope::All, None, one);
        let mut entries = page.expect("a page").entries;
        let Some(Entry::Event(stored)) = entries.pop() else {
            panic!("the page holds the event");
        };
        let marks = played.followers.get::<Moved>().expect("the marks");
        let mut marks = marks.clone();
        assert!(marks.is_settled(), "{RULES}");
        assert!(marks.replace(&stored), "{RULES}");
        marks.marks.into_inner()
    };
    let started = &played.written[3];
    assert_eq!(started.agent, Some(agent_id(6)));
    let marks = again(started);
    assert_eq!(marks.agents, BTreeSet::from([agent_id(6)]), "{RULES}");
    assert!(!marks.whole && !marks.places, "{RULES}");
    let Data::AgentStarted(start) = &started.data else {
        panic!("a worker starts");
    };
    let worker = start.worker.clone();
    let end = agent::Finished {
        outcome: AgentOutcome::Done,
        worker,
    };
    let mut ended = started.clone();
    ended.id = EventId::derived(&EventKey {
        session: session_of(0),
        kind: KindName::of::<agent::Finished>(),
        harness_id: named_worker(6),
    });
    ended.data = end.into();
    assert_eq!(again(&ended), Marks::none(), "it changes no line: {RULES}");
    // The id of the start of a run says nothing of the text that stood there before.
    assert!(again(&played.written[0]).whole, "{RULES}");
}

/// The cases that a drawn log meets seldom, each with the keeper asked after each step.
#[test]
fn what_folded_and_what_comes_back_counts_as_in_the_lines() {
    use Next::{Again, Ends, Folds, Hires, Lists, Reads, Rebuilds, Reports, Starts};
    use Next::{Launches, Meets, Rests, StartsAgain, Under, Waits, Works};
    let of_two = |more: &[Next]| {
        let mut steps = vec![
            Starts(0),
            Works(0, None, true, 900),
            Starts(3),
            Works(3, None, false, 700),
        ];
        steps.extend(more.iter().cloned());
        plays(&steps)
    };
    // A worker's session ended a day ago while its run stands: what it gave the run counts on, also once all
    // is read anew, and once the session goes on.
    let part = [
        Ends(3),
        Waits(26),
        Works(0, None, true, 1),
        Folds,
        Works(0, None, true, 2),
    ];
    assert!(of_two(&part) >= 6, "{RULES}");
    let mut anew = part.to_vec();
    anew.extend([
        Lists,
        Works(3, None, true, 5),
        StartsAgain,
        Works(0, None, true, 3),
        Lists,
        Rebuilds,
        Works(0, None, true, 3),
    ]);
    assert!(of_two(&anew) >= 11, "{RULES}");
    // The whole run folds and is let go of, and a session of it goes on two days later.
    let whole = [
        Starts(0),
        Works(0, None, true, 900),
        Waits(1),
        Starts(6),
        Works(6, None, false, 700),
        Rests(0, true),
        Starts(1),
        Waits(50),
        Works(1, None, true, 4),
    ];
    let mut back = whole.to_vec();
    back.extend([Works(0, None, true, 6), Works(6, None, false, 8)]);
    assert!(plays_folding(1, &back) >= 8, "{RULES}");
    // Of all that folded it reads the rows of that run alone, but for the first time.
    assert_eq!(played(&none_late(&back)).read_all, 1, "{RULES}");
    // Or a run starts below it, whose work its budget holds as well.
    let mut under = whole.to_vec();
    under.extend([Starts(2), Works(2, None, true, 7)]);
    assert!(plays_folding(1, &under) >= 8, "{RULES}");
    // Or a worker of it starts, and no event names a session of it.
    let mut hired_again = whole.to_vec();
    hired_again.extend([Hires(0, 6), Works(1, None, true, 7)]);
    assert!(plays_folding(1, &hired_again) >= 8, "{RULES}");
    // Or a run starts below it whose only event names it, and an ask for that one needs what it spent.
    let below = [
        Starts(0),
        Works(0, None, true, 900),
        Rests(0, true),
        Starts(1),
        Waits(50),
        Works(1, None, true, 4),
        Under(2, Some(0), 0),
        Starts(2),
        Works(2, None, true, 7),
    ];
    assert!(plays_folding(1, &below) >= 7, "{RULES}");
    // A run below one that stands folds, and one of its two sessions goes on after a day. Then the agent
    // starts that the other one named, or the session that it continues.
    let named = [Waits(1), Starts(7), Works(7, Some(4), true, 700)];
    let continues = [
        Waits(1),
        Reports(7, false, Some(4)),
        Starts(7),
        Works(7, None, true, 700),
    ];
    for other in [&named[..], &continues[..]] {
        for (between, read_all) in [(Waits(26), 1), (Lists, 2)] {
            let mut steps = vec![Starts(0), Under(1, Some(0), 0), Starts(1)];
            steps.extend(other.iter().cloned());
            steps.extend([
                Rests(1, true),
                between,
                Works(0, None, true, 4),
                Works(1, None, true, 5),
                Starts(4),
                Works(0, None, true, 6),
            ]);
            let played = played(&none_late(&steps));
            assert_eq!((played.folded, played.read_all), (1, read_all), "{RULES}");
        }
    }
    // A run folds and is let go of before the start of the one above it comes.
    let late = [
        Starts(2),
        Works(2, None, true, 300),
        Rests(2, true),
        Starts(1),
        Waits(50),
        Works(1, None, true, 4),
        Starts(0),
        Works(0, None, true, 5),
    ];
    assert!(plays_folding(1, &late) >= 6, "{RULES}");
    // A request is older than the start of its run, and all is read anew after that.
    let before = [
        Works(2, None, false, 900),
        Waits(50),
        Starts(2),
        StartsAgain,
        Works(2, None, true, 5),
    ];
    assert!(plays(&before) >= 2, "{RULES}");
    // A session joins the run of another, whose own run stood above a third, and a request of an agent
    // counts there once the agent starts.
    let joins = [
        Works(0, Some(2), true, 40),
        Starts(2),
        Works(2, None, true, 50),
        Starts(1),
        Works(1, None, true, 60),
        Reports(1, true, Some(0)),
        Reports(0, true, None),
        Works(1, None, true, 70),
    ];
    assert!(of_two(&joins) >= 12, "{RULES}");
    // The start of an agent comes before the one of its run, and a session named the agent before both.
    let parted = [
        (Starts(1), 0),
        (Works(1, Some(2), true, 40), 0),
        (Starts(0), 0),
        (Starts(2), 2),
        (Works(1, None, true, 60), 0),
        (Works(0, None, true, 70), 0),
        (Works(0, None, true, 80), 0),
    ];
    assert!(plays_late(&parted) >= 7, "{RULES}");
    // An agent that a session of another names joins the one of that session, and then it does not.
    let parts = [
        Works(0, Some(5), false, 40),
        Starts(0),
        Starts(5),
        Reports(5, false, Some(0)),
        Reports(5, false, None),
        Works(1, None, true, 60),
    ];
    assert!(plays(&parts) >= 5, "{RULES}");
    // A session continues one whose own start comes before the one of its agent, so it counts nowhere until
    // that came.
    let unstarted = [
        (Reports(5, false, Some(4)), 0),
        (Starts(1), 0),
        (Starts(5), 0),
        (Works(5, None, false, 900), 0),
        (Starts(4), 1),
        (Works(1, None, true, 60), 0),
    ];
    assert!(plays_late(&unstarted) >= 5, "{RULES}");
    // A new day comes before the start of the run above the one that stands.
    let above = [
        Starts(2),
        Works(2, None, false, 900),
        Waits(26),
        Works(2, None, true, 5),
        Starts(0),
        Works(0, None, true, 6),
    ];
    assert!(plays(&above) >= 5, "{RULES}");
    // The run above another one joins a third, and then it does not.
    let over = [
        Starts(0),
        Starts(1),
        Starts(2),
        Works(2, None, true, 40),
        Reports(0, false, Some(1)),
        Works(1, None, true, 50),
        Reports(0, false, None),
        Works(1, None, true, 60),
    ];
    assert!(plays(&over) >= 8, "{RULES}");
    // An agent that a session of another run names joins one of its own run, so that what it did there is the
    // work of that session, and then it does not.
    let within = [
        Starts(1),
        Starts(4),
        Starts(0),
        Starts(2),
        Works(2, Some(1), false, 1),
        Reports(1, false, Some(4)),
        Reports(1, false, None),
    ];
    assert!(plays(&within) >= 6, "{RULES}");
    // After a start of the daemon, a session with the harness's figure alone counts elsewhere by an event of
    // another one: the one that it continues is of an agent that did not start,
    let nowhere = [
        Starts(1),
        Reports(1, false, Some(3)),
        Starts(3),
        Reads(1, 1),
        StartsAgain,
        Again(6, 1, Some(5)),
    ];
    assert!(plays(&nowhere) >= 5, "{RULES}");
    // or its agent had an earlier session, by which it joined no other one.
    let earlier = [
        Reports(2, false, Some(4)),
        Starts(2),
        Starts(0),
        Reads(2, 1),
        Starts(4),
        StartsAgain,
        Again(6, 1, Some(2)),
    ];
    assert!(plays(&earlier) >= 5, "{RULES}");
    // A worker's session ended while its run stands, two days pass, and the session that it continues starts.
    let folded = [
        Reports(3, false, Some(4)),
        Ends(3),
        Waits(26),
        Works(0, None, true, 1),
        Folds,
        Waits(26),
        Works(0, None, true, 2),
        Starts(4),
        Works(0, None, true, 3),
    ];
    assert!(of_two(&folded) >= 11, "{RULES}");
    // A request alone speaks of a session that ended while others of its run stand.
    let back = [
        (Starts(3), 0),
        (Ends(5), 0),
        (Waits(26), 0),
        (Reports(5, false, Some(3)), 0),
        (Starts(5), 0),
        (Reports(2, false, Some(3)), 0),
        (Starts(2), 0),
        (StartsAgain, 0),
        (Works(2, None, false, 900), 1),
        (Folds, 0),
        (Works(0, None, true, 5), 0),
    ];
    assert!(plays_late(&back) >= 9, "{RULES}");
    // Two sessions name a worker of another run before it starts there.
    let hired = [
        Starts(0),
        Starts(1),
        Starts(4),
        Works(1, Some(6), true, 40),
        Works(4, Some(6), false, 50),
        Hires(0, 6),
        Works(1, Some(6), true, 60),
    ];
    assert!(plays(&hired) >= 7, "{RULES}");
    // A run that folded is read from its rows, since one starts below it. Then a session of it goes on and
    // brings the other one back, which joins one of another run.
    let rows = [
        Reports(3, false, Some(4)),
        Starts(0),
        Works(0, None, true, 900),
        Starts(3),
        Works(3, None, false, 700),
        Rests(0, true),
        Waits(50),
        Starts(2),
        Works(2, None, true, 7),
        Works(0, None, true, 6),
        Starts(4),
        Works(4, None, true, 5),
    ];
    assert!(plays_folding(1, &rows) >= 9, "{RULES}");
    // The start of a run that stands between two others comes last.
    let between = [
        Starts(3),
        Works(4, None, false, 10),
        Under(1, Some(2), 0),
        Meets(4),
        Under(2, Some(0), 0),
    ];
    assert!(plays(&between) >= 5, "{RULES}");
    // A run took another one in that had taken in a third.
    let chain = [
        Starts(0),
        Starts(1),
        Starts(2),
        Works(2, None, true, 40),
        Reports(2, false, Some(1)),
        Works(1, None, true, 50),
        Reports(1, false, Some(0)),
        Works(0, None, true, 60),
    ];
    assert!(plays(&chain) >= 8, "{RULES}");
    // A session that continued another one folds with it, and no run was opened around that one.
    let alone = [
        Starts(0),
        Starts(7),
        Works(7, None, true, 40),
        Reports(3, false, Some(0)),
        Starts(3),
        Works(3, None, true, 50),
        Rests(0, true),
    ];
    assert!(plays(&alone) >= 6, "{RULES}");
    // A run was started by one that another run took in. Those two fold, and with them that join, which no
    // event says. So the run stands below the one that started it again, at once and after the next batch.
    let forgets = [
        Under(0, Some(2), 0),
        Starts(2),
        Works(2, None, true, 40),
        Starts(1),
        Works(1, None, true, 50),
        Reports(2, false, Some(1)),
        Starts(0),
        Works(0, None, true, 60),
        Rests(1, true),
        Works(0, None, true, 70),
    ];
    assert!(plays_folding(1, &forgets) >= 8, "{RULES}");
    let mut anew = forgets.to_vec();
    anew.insert(6, StartsAgain);
    assert!(plays_folding(1, &anew) >= 8, "{RULES}");
    // The batch after such a fold holds nothing that moves a session, and the join is missed all the same.
    let silent = [
        Under(0, Some(2), 0),
        Reports(7, false, None),
        Starts(2),
        Starts(1),
        Works(7, Some(2), false, 10),
        Rests(1, false),
        Reports(2, false, Some(1)),
        StartsAgain,
        Folds,
        Waits(1),
    ];
    assert!(plays_folding(1, &silent) >= 1, "{RULES}");
    // An agent joined another one by its first session, and a later one that started at the same time comes
    // before that by its id. So the agent and its run stand by themselves again.
    let first = [
        Starts(2),
        Waits(1),
        Starts(3),
        Reads(2, 1),
        Starts(0),
        Reports(0, false, Some(2)),
        Starts(6),
    ];
    assert!(plays(&first) >= 7, "{RULES}");
    // Two sessions of agents that had none start at once, and the second continues the first. So the run that
    // Hive opened around it is taken into the other one, with the work of a third session there.
    let at_once = [
        (Starts(4), 0),
        (Launches(1), 0),
        (Starts(3), 0),
        (Works(3, None, true, 40), 0),
        (Launches(0), 0),
        (Starts(1), 3),
        (Waits(1), 0),
        (Reports(0, false, Some(1)), 1),
        (Starts(0), 0),
        (Works(4, None, true, 60), 0),
    ];
    assert!(plays_late(&at_once) >= 9, "{RULES}");
    // A later session of an agent starts, and one of another agent waited for it, since that one continues it.
    let later = [
        (Starts(0), 0),
        (Waits(1), 0),
        (Starts(6), 5),
        (Waits(1), 0),
        (Reports(4, false, Some(6)), 0),
        (Starts(4), 0),
        (Works(4, None, true, 40), 0),
        (Works(1, None, true, 60), 0),
    ];
    assert!(plays_late(&later) >= 8, "{RULES}");
    // The first session of an agent, by which that one joined another, comes again under a third. A later
    // session of the first agent stands by itself then.
    let moved = [
        Starts(4),
        Starts(2),
        Waits(26),
        Reports(0, false, Some(4)),
        Starts(0),
        Waits(1),
        Starts(6),
        Works(6, None, true, 40),
        Again(9, 1, Some(2)),
        Works(1, None, true, 60),
    ];
    assert!(plays(&moved) >= 10, "{RULES}");
    // A run was started by one that was taken into another, and that one stands by itself again: the first
    // session of its agent comes again under another agent.
    let again = [
        Starts(4),
        Waits(26),
        Reports(0, false, Some(4)),
        Starts(0),
        Waits(1),
        Starts(6),
        Starts(2),
        Works(2, None, true, 40),
        Works(6, None, true, 50),
        Again(6, 1, Some(4)),
        Works(4, None, true, 60),
    ];
    assert!(plays(&again) >= 10, "{RULES}");
    // A session was met before it started, and the start stands. So another one that started between the two
    // is the first one of the agent, which joins no other then, nor does the run with a worker in it.
    let met = [
        (Starts(4), 0),
        (Starts(1), 0),
        (Launches(0), 0),
        (Waits(1), 0),
        (Meets(0), 7),
        (Waits(1), 0),
        (Starts(6), 6),
        (Waits(1), 0),
        (Reports(0, false, Some(4)), 0),
        (Starts(0), 0),
        (Hires(0, 6), 0),
        (Works(1, Some(6), true, 40), 0),
        (Works(4, None, true, 60), 0),
    ];
    assert!(plays_late(&met) >= 13, "{RULES}");
}
