//! The stand-in log, `logs/seed/`, until the test kit (B06) provides its golden logs: built here
//! from events made through the constructors of `hive-core`, and from the views that its builder
//! intends beside them.
//!
//! It holds what every route needs to show something, on 2026-12-06 in the zone `UTC`:
//!
//! - the project `media` with its child `clips`, and the project `books` beside them;
//! - four runs: `ep-7` of `media`, which goes on, with the coordinator `coordinator` and its
//!   worker `editor-1`; and three of `clips`, which end: `trailer-2`, with the agent
//!   `cutter`, which ran and ended; `teaser-1`, which the person started before `trailer-2` and
//!   stopped after `trailer-2` ended, before any agent of it started; and `promo-3`, which the
//!   person started after `cutter` finished and which ended last, with an agent named
//!   `coordinator` as well, since a name is one in each run, whose two sessions ran on the laptop
//!   one after the other. So three runs have ended, and neither the order of their ends, newest
//!   first or oldest first, is the order of their starts. And the lists of runs, of agents and of
//!   sessions, narrowed by most of their parameters, hold items on a later page that are not the
//!   tail of the whole list, which the module doc of `check/narrowing.rs` names;
//! - five sessions in several states: one idle and waiting for the person, one waiting for a
//!   permission, and three ended, two of which are the two generations of the agent of `promo-3`,
//!   the second continuing the first under an id of its own, which no rotation started; each with
//!   a `session.reported` of the source of its start right after the start, which states the
//!   model and the account that its views show;
//! - four needs-you items, raised after every other event: the permission that `editor-1` waits
//!   for, which waits in the inbox; a used-up account of no run, which the person answered;
//!   `coordinator` of `ep-7`, done and awaiting the person, who put it aside until after the last
//!   checkpoint; and a question that `editor-1` asks with its choices beside its permission, which
//!   Hive raises as the permission of the tool that asks it, and which the person answers in words;
//! - two placements that the router decided: one at the level `shadow`, for `editor-1`, held to
//!   nothing beside the router, and one at the level `advise`, for the second session of `promo-3`,
//!   with its limits: a budget lowered its tier, and an account that is used up was left out;
//! - two readings of the limits of an account;
//! - model requests priced and one that no price covers, and one request that a second source
//!   reported again under the same id, later in the log, which a store keeps out, since the
//!   source of the first text comes first;
//! - one event of a kind that no build knows, and one event with a field in its envelope that no
//!   build knows, both written here as text, since `hive-core` makes neither;
//! - three ids whose later texts, each of a later version of its kind, take the place of earlier
//!   ones in a store and leave a narrowed read: by run, by project, by agent and by session, by
//!   kind, and to the installation; one of them comes back with a third text, and one changes
//!   again after it left (`leaving`).
//!
//! Its views are written at three checkpoints: before the first event, after the first seventeen,
//! and after the whole log. Its tree is the same at all three, so it shows no project that moves
//! under another parent; the module doc of [`super::check`] says what that leaves unheld.
//!
//! The two files are checked in, and a test holds them to what this module builds, byte for byte.
//! They are written anew on purpose, as [`WRITE`] says, after a change to `hive-core` or to this
//! module, and the diff is what a review reads. The module doc of [`super`] names the commands that
//! make everything again that follows from `hive-core`.

use std::fmt::Write as _;
use std::path::PathBuf;

use hive_api::contract::cost::{CostAmounts, CostLine};
use hive_api::contract::views::{
    AccountView, AgentTime, AgentView, CacheView, ContextView, CostSum, HarnessSeen, IdleFor,
    LimitView, NodeState, NodeView, PlacementView, ProjectView, RunView, SessionState, SessionView,
    ToolUse, Uses,
};
use hive_core::account::{Account, AccountFields, AccountKind, Limit, LimitWindow, Share};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::cost::{
    Billing, CacheLifetime, CacheWrite, Count, Money, TokenCountFields, TokenCounts,
};
use hive_core::event::budget::{
    BoundPlace, BudgetBound, BudgetCure, BudgetDay, BudgetUnit, LeftOut, LeftOutWhy,
};
use hive_core::event::placement::{Chosen, Decided, DecidedLimits, Level, ListsAsked};
use hive_core::event::tool::{ToolClass, ToolOutcome};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent,
    model_request, needs, permission, run, session, tool, turn,
};
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId,
    TurnId, WorkspaceId,
};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, HarnessSource, NodeSource, Placement, PlacementFields,
    Reason, Tier, TierSource, WorkspaceSource,
};
use hive_core::spine::{
    Agent, AgentEnd, AgentFields, AgentOutcome, AgentRole, EndCause, Generation, Hosting, Project,
    ProjectFields, Run, RunEnd, RunFields, RunOutcome, Session, SessionEnd, SessionFields, Shape,
    Trigger, TurnEndCause,
};
use hive_core::time::{Duration, Timestamp};
use sha2::{Digest as _, Sha256};

use super::golden::{AgentUses, Checkpoint, FORMAT, GoldenViews, InstallationFacts, Views};

/// The command that writes the two files of the seed log anew. It runs under `cargo test`, and
/// refuses to run under nextest, which runs every test in a process of its own.
pub const WRITE: &str = "HIVE_SEED=write cargo test -p hive-testkit --lib mock_api::seed";

/// The name of the seed log, as an example names the log it is made from.
pub const NAME: &str = "seed";

/// The folder of the seed log.
pub fn folder() -> PathBuf {
    super::logs().join(NAME)
}

/// 2026-12-06T09:00:00.000Z, the time of the first event of the seed log.
const BASE: i64 = 1_796_547_600_000;

/// How many events the second checkpoint reflects: the run `ep-7` with its two sessions, the report
/// of each, and the readings of the limits.
pub const MIDDLE: u32 = 17;

/// The number of the router's advice in the order in which the ids of the events are drawn: the last.
const ADVICE: u8 = 42;

/// The time `minutes` after the first event.
fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix_millis(BASE + minutes * 60_000).expect("a time of 2026")
}

/// The random bytes of a made id: a byte for the kind of thing and one for its number, so that no
/// two ids of the seed log are alike.
fn random(kind: u8, n: u8) -> [u8; RANDOM_BYTES] {
    [0, kind, 0, n, 0, 0, 0, 0, 0, 0]
}

/// The ids of what the seed log names, made a month before its first event, or, for an event's
/// own things, at the time that they begin.
struct Ids {
    person: PersonId,
    laptop: NodeId,
    spare: NodeId,
    media: ProjectId,
    clips: ProjectId,
    books: ProjectId,
    account_a: AccountId,
    account_b: AccountId,
    w1: WorkspaceId,
    w2: WorkspaceId,
    w3: WorkspaceId,
    w4: WorkspaceId,
    ep7: RunId,
    trailer2: RunId,
    teaser1: RunId,
    promo3: RunId,
    coordinator: AgentId,
    editor: AgentId,
    cutter: AgentId,
    lead: AgentId,
    s1: SessionId,
    s2: SessionId,
    s3: SessionId,
    s4: SessionId,
    s5: SessionId,
    t1: TurnId,
    t2: TurnId,
    t3: TurnId,
}

impl Ids {
    fn new() -> Self {
        let before = Timestamp::from_unix_millis(BASE - 30 * 86_400_000).expect("a time of 2026");
        Self {
            person: PersonId::new(before, random(1, 1)),
            laptop: NodeId::new(before, random(2, 1)),
            spare: NodeId::new(before, random(2, 2)),
            media: ProjectId::new(before, random(3, 1)),
            clips: ProjectId::new(before, random(3, 2)),
            books: ProjectId::new(before, random(3, 3)),
            account_a: AccountId::new(before, random(4, 1)),
            account_b: AccountId::new(before, random(4, 2)),
            w1: WorkspaceId::new(before, random(5, 1)),
            w2: WorkspaceId::new(before, random(5, 2)),
            w3: WorkspaceId::new(before, random(5, 3)),
            w4: WorkspaceId::new(before, random(5, 4)),
            ep7: RunId::new(at(0), random(6, 1)),
            trailer2: RunId::new(at(30), random(6, 2)),
            teaser1: RunId::new(at(26), random(6, 3)),
            promo3: RunId::new(at(42), random(6, 4)),
            coordinator: AgentId::new(at(1), random(7, 1)),
            editor: AgentId::new(at(10), random(7, 2)),
            cutter: AgentId::new(at(31), random(7, 3)),
            lead: AgentId::new(at(43), random(7, 4)),
            s1: SessionId::new(at(2), random(8, 1)),
            s2: SessionId::new(at(12), random(8, 2)),
            s3: SessionId::new(at(32), random(8, 3)),
            s4: SessionId::new(at(44), random(8, 4)),
            s5: SessionId::new(at(47), random(8, 5)),
            t1: TurnId::new(at(3), random(9, 1)),
            t2: TurnId::new(at(13), random(9, 2)),
            t3: TurnId::new(at(33), random(9, 3)),
        }
    }
}

fn name<T: core::str::FromStr>(text: &str) -> T
where
    T::Err: core::fmt::Debug,
{
    text.parse()
        .unwrap_or_else(|why| panic!("{text:?} is a name: {why:?}"))
}

fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text).expect("an id of a harness")
}

fn model(text: &str) -> DialSetting {
    DialSetting::from_reported(text).expect("a model as a harness reports it")
}

fn count(n: u64) -> Count {
    Count::new(n).expect("a count of the seed log")
}

fn millis(n: u64) -> Duration {
    Duration::from_millis(n).expect("a duration of the seed log")
}

fn minutes(n: u64) -> Duration {
    millis(n * 60_000)
}

fn priced(micros: u64) -> CostSum {
    CostSum {
        money: Money::from_micros(micros).expect("money of the seed log"),
        unpriced: Count::ZERO,
    }
}

fn unpriced(n: u64) -> CostSum {
    CostSum {
        money: Money::ZERO,
        unpriced: count(n),
    }
}

fn share(per_million: u32) -> Share {
    Share::per_million(per_million).expect("a share")
}

fn one_hour() -> CacheLifetime {
    CacheLifetime::new(minutes(60)).expect("a lifetime of a cache")
}

/// The tokens of a request: what it read and wrote, and its prompt written to the cache of an
/// hour.
fn tokens(input: u64, output: u64, written: u64) -> TokenCounts {
    TokenCounts::new(TokenCountFields {
        input: count(input),
        output: count(output),
        cache_read: Count::ZERO,
        cache_write: vec![CacheWrite {
            lifetime: one_hour(),
            tokens: Count::new(written).expect("tokens written"),
        }],
    })
    .expect("tokens of a request")
}

/// The three requests of the seed log: of `coordinator`, priced; of `editor-1`, priced and
/// reported twice; and of `cutter`, on a model that no price covers.
fn q1() -> TokenCounts {
    tokens(1_200, 800, 11_000)
}

fn q2() -> TokenCounts {
    tokens(900, 400, 6_000)
}

fn q3() -> TokenCounts {
    TokenCounts::new(TokenCountFields {
        input: count(3_200),
        output: count(200),
        ..TokenCountFields::default()
    })
    .expect("tokens of a request")
}

const OPUS: &str = "claude-opus-4-5";
const SONNET: &str = "claude-sonnet-4-5";
const LOCAL: &str = "local-draft-1";
const HARNESS: &str = "claude-code";

/// Where an event happened, in the tree, and who caused it.
#[derive(Clone)]
struct Place {
    node: NodeId,
    source: Source,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    turn: Option<TurnId>,
    actor: Option<Actor>,
}

impl Place {
    fn installation(node: NodeId, source: Source) -> Self {
        Self {
            node,
            source,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
        }
    }

    fn run(self, run: RunId) -> Self {
        Self {
            run: Some(run),
            ..self
        }
    }

    fn agent(self, agent: AgentId) -> Self {
        Self {
            agent: Some(agent),
            ..self
        }
    }

    fn session(self, session: SessionId) -> Self {
        Self {
            session: Some(session),
            ..self
        }
    }

    fn turn(self, turn: TurnId) -> Self {
        Self {
            turn: Some(turn),
            ..self
        }
    }

    fn by(self, actor: Actor) -> Self {
        Self {
            actor: Some(actor),
            ..self
        }
    }
}

/// An event made by [`Event::new`], which holds every rule of `hive-core`, with the id given.
fn made(id: EventId, minute: i64, place: Place, data: impl Into<Data>) -> Event {
    let data = data.into();
    let kind = data.name();
    Event::new(EventFields {
        id,
        at: at(minute),
        node: place.node,
        source: place.source,
        run: place.run,
        agent: place.agent,
        session: place.session,
        turn: place.turn,
        actor: place.actor,
        data,
    })
    .unwrap_or_else(|why| {
        panic!(
            "the event {kind} at minute {minute} of the seed log breaks a rule of hive-core: {why}"
        )
    })
}

/// A body of the seed log, named by a hexadecimal digit: its reference, which no store resolves.
fn body(letter: char) -> BodyRef {
    BodyRef::try_from(format!("sha256:{}", letter.to_string().repeat(64))).expect("a body")
}

/// The words of the question of `editor-1`, as the daemon of Hive raises such a call of Claude Code: a
/// sentence, and in the last line the call as it was asked, with each question and its choices.
pub(super) const ASKED: &str = concat!(
    "A session asks the person a question with the tool AskUserQuestion, for this call:\n",
    r#"{"questions":[{"question":"Which voice reads the closing words?","header":"Voice","#,
    r#""options":[{"label":"The narrator","description":"The voice of the rest of the film."},"#,
    r#"{"label":"The guest","description":"A second voice, which needs a new recording."}],"#,
    r#""multiSelect":false}]}"#,
);

/// The options of that question, each with what choosing it does. The first takes the words of the person,
/// and a client knows a question by its one word.
pub(super) const ASKED_OPTIONS: [(&str, &str); 2] = [
    (
        "answer",
        "The words of the person go to the session as the answer to its question.",
    ),
    (
        "deny",
        "The question goes unanswered, and the session is told so.",
    ),
];

/// The body whose bytes are `words`, by their hash, as a store names it.
pub(super) fn words_body(words: &str) -> BodyRef {
    let mut name = String::from("sha256:");
    for byte in Sha256::digest(words) {
        let _ = write!(name, "{byte:02x}");
    }
    BodyRef::try_from(name).expect("a hash names a body")
}

/// The model and the account that each session of the seed runs with, by the session: what a
/// report of the source of its start states right after the start ([`report_of`]), and what the
/// placement in its views shows ([`sessions`]).
fn runs_with(ids: &Ids, session: SessionId) -> (&'static str, AccountId) {
    if session == ids.s1 || session == ids.s4 || session == ids.s5 {
        (OPUS, ids.account_a)
    } else if session == ids.s2 {
        (SONNET, ids.account_a)
    } else {
        (LOCAL, ids.account_b)
    }
}

/// The report that follows the start of a session, `start`: the source of the start reports, at
/// the time of the start, the model and the account that the session runs with ([`runs_with`]),
/// and no effort and no lineage. Its id is derived from what it is about, as the id of every
/// report is.
fn report_of(ids: &Ids, start: &Event) -> Event {
    let session = start
        .session
        .expect("the start of a session names its session");
    let (model_name, account) = runs_with(ids, session);
    let kind =
        KindName::try_from(session::Reported::NAME.to_owned()).expect("the stored name of a kind");
    Event::new(EventFields {
        id: EventId::reported(&ReportKey {
            about: start.id,
            kind,
            source: start.source.clone(),
        }),
        at: start.at,
        node: start.node,
        source: start.source.clone(),
        run: start.run,
        agent: start.agent,
        session: start.session,
        turn: None,
        actor: None,
        data: session::Reported {
            about: start.id,
            on: session::ReportOn::Started {
                model: Some(model(model_name)),
                effort: None,
                account: Some(AccountRef::Listed { account }),
                derived_from: None,
            },
        }
        .into(),
    })
    .unwrap_or_else(|why| {
        panic!("the report of the session {session} breaks a rule of hive-core: {why}")
    })
}

/// The written text of an event, as the build writes it.
fn text(event: &Event) -> String {
    serde_json::to_string(event).expect("an event is written as JSON")
}

/// The texts of the seed log, one for each event, in their order.
pub fn events() -> Vec<String> {
    let ids = Ids::new();
    let mut n = 0_u8;
    let mut next = |minute: i64| {
        n += 1;
        EventId::new(at(minute), random(0x0e, n))
    };
    let person = Actor::Person { person: ids.person };
    let hive = Place::installation(ids.laptop, Source::Hive);
    let at_laptop = |source: Source| Place::installation(ids.laptop, source);
    let at_spare = |source: Source| Place::installation(ids.spare, source);
    let s1 = at_laptop(Source::LaunchStream)
        .run(ids.ep7)
        .agent(ids.coordinator)
        .session(ids.s1);
    let s2 = at_laptop(Source::Hook)
        .run(ids.ep7)
        .agent(ids.editor)
        .session(ids.s2);
    let s3 = at_spare(Source::LaunchStream)
        .run(ids.trailer2)
        .agent(ids.cutter)
        .session(ids.s3);
    let request = |harness_id: Option<&str>, model_name: &str, tokens: TokenCounts| {
        model_request::Completed {
            harness_id: harness_id.map(external),
            model: model(model_name),
            tokens,
            billing: Billing::NONE,
        }
    };
    let reported =
        KindName::try_from(<model_request::Completed as hive_core::event::Kind>::NAME.to_owned())
            .expect("the stored name of a kind");
    let req2 = EventId::derived(&EventKey {
        session: ids.s2,
        kind: reported,
        harness_id: external("req-2"),
    });
    let events = vec![
        made(
            next(0),
            0,
            hive.clone().run(ids.ep7).by(person.clone()),
            run::Started {
                project: ids.media,
                name: name("ep-7"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: ids.person,
            },
        ),
        made(
            next(1),
            1,
            hive.clone()
                .run(ids.ep7)
                .agent(ids.coordinator)
                .by(person.clone()),
            agent::Started {
                parent: None,
                step: None,
                name: name("coordinator"),
                role: Some(AgentRole::Role {
                    role: name("coordinator"),
                }),
                hosting: Hosting::OwnSession,
                template: None,
                brief: None,
                worker: None,
            },
        ),
        made(
            next(2),
            2,
            s1.clone(),
            session::Started {
                harness: name(HARNESS),
                workspace: ids.w1,
                harness_id: None,
            },
        ),
        made(
            next(3),
            3,
            s1.clone().turn(ids.t1),
            turn::Started { harness_id: None },
        ),
        made(
            next(5),
            5,
            Place {
                source: Source::Telemetry,
                ..s1.clone().turn(ids.t1)
            },
            request(None, OPUS, q1()),
        ),
        made(
            next(6),
            6,
            s1.clone().turn(ids.t1),
            tool::Called {
                harness_id: None,
                tool: external("Bash"),
                class: Some(ToolClass::Execute),
            },
        ),
        made(
            next(7),
            7,
            s1.clone().turn(ids.t1),
            tool::Finished {
                harness_id: None,
                tool: external("Bash"),
                outcome: ToolOutcome::Ok,
            },
        ),
        made(
            next(10),
            10,
            hive.clone()
                .run(ids.ep7)
                .agent(ids.editor)
                .by(Actor::Agent {
                    agent: ids.coordinator,
                }),
            agent::Started {
                parent: Some(ids.coordinator),
                step: None,
                name: name("editor-1"),
                role: Some(AgentRole::Role {
                    role: name("editor"),
                }),
                hosting: Hosting::OwnSession,
                template: None,
                brief: None,
                worker: None,
            },
        ),
        made(
            next(11),
            11,
            hive.clone().run(ids.ep7).agent(ids.editor).session(ids.s2),
            decided(&ids),
        ),
        made(
            next(12),
            12,
            s2.clone(),
            session::Started {
                harness: name(HARNESS),
                workspace: ids.w2,
                harness_id: None,
            },
        ),
        made(
            next(13),
            13,
            s2.clone().turn(ids.t2),
            turn::Started { harness_id: None },
        ),
        made(
            req2,
            15,
            Place {
                source: Source::Telemetry,
                ..s2.clone().turn(ids.t2)
            },
            request(Some("req-2"), SONNET, q2()),
        ),
        made(
            next(20),
            20,
            s2.clone().turn(ids.t2),
            permission::Requested {
                harness_id: None,
                tool: external("Write"),
                class: Some(ToolClass::Write),
            },
        ),
        made(
            next(21),
            21,
            at_laptop(Source::StatusLine),
            five_hours(&ids),
        ),
        made(next(22), 22, at_laptop(Source::StatusLine), weekly(&ids)),
        made(
            next(30),
            30,
            hive.clone().run(ids.trailer2).by(person.clone()),
            run::Started {
                project: ids.clips,
                name: name("trailer-2"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: ids.person,
            },
        ),
        made(
            next(31),
            31,
            hive.clone()
                .run(ids.trailer2)
                .agent(ids.cutter)
                .by(person.clone()),
            agent::Started {
                parent: None,
                step: None,
                name: name("cutter"),
                role: Some(AgentRole::Role {
                    role: name("cutter"),
                }),
                hosting: Hosting::OwnSession,
                template: None,
                brief: None,
                worker: None,
            },
        ),
        made(
            next(32),
            32,
            s3.clone(),
            session::Started {
                harness: name(HARNESS),
                workspace: ids.w3,
                harness_id: None,
            },
        ),
        made(
            next(33),
            33,
            s3.clone().turn(ids.t3),
            turn::Started { harness_id: None },
        ),
        made(
            next(35),
            35,
            Place {
                source: Source::Telemetry,
                ..s3.clone().turn(ids.t3)
            },
            request(None, LOCAL, q3()),
        ),
        made(
            next(40),
            40,
            s3.clone().turn(ids.t3),
            turn::Ended::of(TurnEndCause::Finished {}),
        ),
        made(
            next(41),
            41,
            s3.clone(),
            session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            },
        ),
        made(
            next(42),
            42,
            Place {
                session: None,
                ..s3.clone()
            },
            agent::Finished::of(AgentOutcome::Done, None),
        ),
        made(
            next(43),
            43,
            hive.clone().run(ids.trailer2),
            run::Ended {
                outcome: RunOutcome::Met,
            },
        ),
        made(
            next(45),
            45,
            s1.clone().turn(ids.t1),
            turn::Ended::of(TurnEndCause::Finished {}),
        ),
        made(
            req2,
            50,
            Place {
                source: Source::TranscriptImport,
                ..s2.clone().turn(ids.t2)
            },
            request(Some("req-2"), SONNET, q2()),
        ),
    ];
    let events: Vec<Event> = events
        .into_iter()
        .flat_map(|event| {
            let report =
                matches!(event.data, Data::SessionStarted(_)).then(|| report_of(&ids, &event));
            std::iter::once(event).chain(report)
        })
        .collect();
    let permission_asked = events
        .iter()
        .find(|event| matches!(event.data, Data::PermissionRequested(_)))
        .map(|event| event.id);
    let mut events: Vec<(Timestamp, String)> =
        events.iter().map(|event| (event.at, text(event))).collect();
    events.push((
        at(52),
        later(
            next(52),
            52,
            &at_laptop(Source::Hook).run(ids.ep7),
            "later.signal",
            1,
            r#"{"strength":3}"#,
        ),
    ));
    let compacted = made(
        next(55),
        55,
        s1.clone(),
        session::Compacted {
            context_before: Some(count(12_200)),
            context_after: Some(count(2_500)),
        },
    );
    events.push((at(55), with_unknown_field(&text(&compacted))));
    events.extend(leaving(&ids));
    // The run teaser-1 of clips, which the person started before trailer-2 and stopped after
    // trailer-2 ended, before any agent of it started. Its ids are drawn after every other, so
    // that no id of another event moves.
    let teaser = hive.clone().run(ids.teaser1).by(person.clone());
    for event in [
        made(
            next(26),
            26,
            teaser.clone(),
            run::Started {
                project: ids.clips,
                name: name("teaser-1"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: ids.person,
            },
        ),
        made(
            next(44),
            44,
            teaser,
            run::Ended {
                outcome: RunOutcome::Stopped,
            },
        ),
    ] {
        events.push((event.at, text(&event)));
    }
    // The run promo-3 of clips, which the person started after cutter finished and which met its
    // goal last: its agent, named coordinator as well, ran two sessions on the laptop one after
    // the other, the second continuing the first under an id of its own, which no rotation
    // started. Its ids are drawn after every other, so that no id of another event moves, and
    // each of its events comes after every other of its minute and none before the end of cutter,
    // so that every position up to that end stays.
    let promo = hive.clone().run(ids.promo3);
    let lead = at_laptop(Source::LaunchStream)
        .run(ids.promo3)
        .agent(ids.lead);
    let mut promo_events = vec![
        made(
            next(42),
            42,
            promo.clone().by(person.clone()),
            run::Started {
                project: ids.clips,
                name: name("promo-3"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: ids.person,
            },
        ),
        made(
            next(43),
            43,
            promo.clone().agent(ids.lead).by(person.clone()),
            agent::Started {
                parent: None,
                step: None,
                name: name("coordinator"),
                role: Some(AgentRole::Role {
                    role: name("coordinator"),
                }),
                hosting: Hosting::OwnSession,
                template: None,
                brief: None,
                worker: None,
            },
        ),
    ];
    for (session, start, end) in [(ids.s4, 44, 46), (ids.s5, 47, 49)] {
        let started = made(
            next(start),
            start,
            lead.clone().session(session),
            session::Started {
                harness: name(HARNESS),
                workspace: ids.w4,
                harness_id: None,
            },
        );
        let report = report_of(&ids, &started);
        promo_events.extend([
            started,
            report,
            made(
                next(end),
                end,
                lead.clone().session(session),
                session::Ended {
                    cause: EndCause::Closed {},
                    harness_id: None,
                },
            ),
        ]);
    }
    promo_events.extend([
        made(
            next(50),
            50,
            lead,
            agent::Finished::of(AgentOutcome::Done, None),
        ),
        made(
            next(54),
            54,
            promo,
            run::Ended {
                outcome: RunOutcome::Met,
            },
        ),
    ]);
    for event in promo_events {
        events.push((event.at, text(&event)));
    }
    // The needs-you items of the inbox, raised after everything else and drawn after every other
    // id, so that every position before them stays: editor-1 asks for its permission to write,
    // which waits; an account of the installation is used up, outside any run, and the person
    // answers it; and coordinator of ep-7 is done and awaits the person, who puts it aside until
    // after the last checkpoint. Then editor-1 asks a question with its choices, in a call beside the one
    // that waits for its permission: a harness asks it as the permission of a tool, so its item is one, and
    // no session waits on an item of the kind question.
    let asked = permission_asked.expect("the seed log asks for a permission");
    let ep7_place = |agent: AgentId, session: SessionId| {
        hive.clone().run(ids.ep7).agent(agent).session(session)
    };
    let option = |text: char, then: char| NeedsYouOption {
        text: body(text),
        then: body(then),
    };
    let permission_item = NeedsYouId::new(at(56), random(10, 1));
    let limit_item = NeedsYouId::new(at(57), random(10, 2));
    let done_item = NeedsYouId::new(at(58), random(10, 3));
    let question_item = NeedsYouId::new(at(59), random(10, 4));
    let raised = |id: NeedsYouId,
                  kind: NeedsYouKind,
                  question: BodyRef,
                  options: Vec<NeedsYouOption>,
                  recommended: Option<u32>| {
        RaisedItem::new(RaisedItemFields {
            id,
            kind,
            question,
            options,
            recommended,
            deadline: None,
        })
        .expect("an item of the seed log")
    };
    for event in [
        made(
            next(56),
            56,
            ep7_place(ids.editor, ids.s2).turn(ids.t2),
            raised(
                permission_item,
                NeedsYouKind::Permission { request: asked },
                body('a'),
                vec![option('b', 'c'), option('d', 'e')],
                Some(0),
            ),
        ),
        made(
            next(57),
            57,
            hive.clone(),
            raised(
                limit_item,
                NeedsYouKind::Limit {
                    used_up: Some(AccountRef::Listed {
                        account: ids.account_a,
                    }),
                    move_to: Some(AccountRef::Listed {
                        account: ids.account_b,
                    }),
                    window: Some(LimitWindow::FiveHour {}),
                },
                body('f'),
                vec![option('b', '1')],
                Some(0),
            ),
        ),
        made(
            next(58),
            58,
            hive.clone().by(person.clone()),
            needs::Answered::new(limit_item, Some(0), None),
        ),
        made(
            next(58),
            58,
            ep7_place(ids.coordinator, ids.s1),
            raised(
                done_item,
                NeedsYouKind::Done {},
                body('2'),
                Vec::new(),
                None,
            ),
        ),
        made(
            next(59),
            59,
            hive.clone().run(ids.ep7).by(person.clone()),
            needs::Deferred {
                item: done_item,
                until: at(75),
            },
        ),
    ] {
        events.push((event.at, text(&event)));
    }
    // The router's advice for the second session of promo-3, which was held to the budgets and the
    // lists. Its id is drawn after every other, so that no id of another event moves, and it comes
    // after the end of the session before it, the last event of its minute.
    let advice = made(
        next(46),
        46,
        hive.clone().run(ids.promo3).agent(ids.lead).session(ids.s5),
        advised(&ids),
    );
    events.push((advice.at, text(&advice)));
    // The question of editor-1, drawn after every other id and the last of the log.
    let asks = made(
        next(59),
        59,
        at_laptop(Source::LaunchStream)
            .run(ids.ep7)
            .agent(ids.editor)
            .session(ids.s2)
            .turn(ids.t2),
        permission::Requested {
            harness_id: None,
            tool: external("AskUserQuestion"),
            class: None,
        },
    );
    let question = made(
        next(59),
        59,
        ep7_place(ids.editor, ids.s2).turn(ids.t2),
        raised(
            question_item,
            NeedsYouKind::Permission { request: asks.id },
            words_body(ASKED),
            ASKED_OPTIONS
                .map(|(text, then)| NeedsYouOption {
                    text: words_body(text),
                    then: words_body(then),
                })
                .to_vec(),
            None,
        ),
    );
    for event in [asks, question] {
        events.push((event.at, text(&event)));
    }
    events.sort_by_key(|(at, _)| *at);
    events.into_iter().map(|(_, text)| text).collect()
}

/// The text of an event of a kind that no build knows, such as `later.signal`, in `version` of that
/// kind, at `minute`, where `place` says, with `data` as its data. `hive-core` makes no event of an
/// unknown kind, so its text is written here from the values of its envelope.
fn later(id: EventId, minute: i64, place: &Place, kind: &str, version: u32, data: &str) -> String {
    format!(
        r#"{{"id":{},"at":{},"node":{},"source":{},"run":{},"agent":{},"session":{},"turn":{},"actor":null,"kind":"{kind}","version":{version},"data":{data}}}"#,
        json(&id),
        json(&at(minute)),
        json(&place.node),
        json(&place.source),
        json(&place.run),
        json(&place.agent),
        json(&place.session),
        json(&place.turn),
    )
}

/// The texts of the ids that leave a narrowed read, each a later text under an id that takes the
/// place of an earlier one and says otherwise: a breach of "two events with one id say the same",
/// which a store records and still decides by its one order. Each later text states a later version
/// of its kind than the text before it, so that a store holds it in that text's place, as it holds
/// the text of a later build (`held_first` of `hive_store::contract`): the source and the time of
/// each stay those of its step. Their kinds are of a later build, so that a build keeps them unread
/// and no view of the seed changes with them.
///
/// - **Moved:** of `trailer-2`, `cutter` and its session, then of `ep-7`, `editor-1` and its
///   session: it leaves a read narrowed to `clips`, to `trailer-2`, to `cutter` or to its session.
/// - **Back:** the same move, and then a third text back in `trailer-2`: it leaves those reads and
///   comes back to them.
/// - **Twice:** the same move, and then a third text of no run and of another kind: it leaves the
///   reads of `trailer-2` and then changes again, and it leaves a read narrowed to the kind of its
///   first two texts, and to `media` without the installation.
fn leaving(ids: &Ids) -> Vec<(Timestamp, String)> {
    let id = |n: u8, minute: i64| EventId::new(at(minute), random(0x0f, n));
    let trailer = Place::installation(ids.spare, Source::Hook)
        .run(ids.trailer2)
        .agent(ids.cutter)
        .session(ids.s3);
    let episode = Place::installation(ids.laptop, Source::Hook)
        .run(ids.ep7)
        .agent(ids.editor)
        .session(ids.s2);
    let installation = Place::installation(ids.laptop, Source::Hook);
    let (moved, back, twice) = (id(1, 34), id(2, 36), id(3, 37));
    let mark = "later.mark";
    [
        (34, moved, &trailer, mark, 1, r#"{"step":1}"#),
        (46, moved, &episode, mark, 2, r#"{"step":2}"#),
        (36, back, &trailer, mark, 1, r#"{"step":1}"#),
        (47, back, &episode, mark, 2, r#"{"step":2}"#),
        (51, back, &trailer, mark, 3, r#"{"step":3}"#),
        (37, twice, &trailer, mark, 1, r#"{"step":1}"#),
        (48, twice, &episode, mark, 2, r#"{"step":2}"#),
        (53, twice, &installation, "later.note", 3, r#"{"step":3}"#),
    ]
    .into_iter()
    .map(|(minute, id, place, kind, version, data)| {
        (at(minute), later(id, minute, place, kind, version, data))
    })
    .collect()
}

/// The text of an event with one field more in its envelope, `region`, which a later build wrote
/// and this build keeps as it came, after the fields that it knows.
fn with_unknown_field(text: &str) -> String {
    let body = text.strip_suffix('}').expect("an event is a JSON object");
    format!(r#"{body},"region":"south"}}"#)
}

/// A value of an envelope, written as JSON.
fn json(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("a value is written as JSON")
}

/// The placement that the router decided for the session of `editor-1`, in shadow: reported, and
/// not applied.
fn decided(ids: &Ids) -> Decided {
    let placement = Chosen {
        harness: name(HARNESS),
        node: ids.laptop,
        workspace: ids.w2,
        tier: Tier::Standard,
        model: model(SONNET),
        effort: None,
        account: Some(AccountRef::Listed {
            account: ids.account_a,
        }),
        reason: Reason {
            harness: Some(HarnessSource::Default {}),
            tier: TierSource::Role {
                role: name("editor"),
            },
            downgraded_from: None,
            account: Some(AccountSource::Priority {}),
            node: Some(NodeSource::Fit {}),
            workspace: Some(WorkspaceSource::Made {}),
        },
    };
    Decided::by_the_router(placement, Level::Shadow)
}

/// The placement that the router advised for the second session of `promo-3`, with its limits: the
/// budget of the day of the project above lowered the tier of the role, with what the log spent there
/// by then, and the account that comes before the chosen one in the person's order was left out, used
/// up until the end of its window.
fn advised(ids: &Ids) -> Decided {
    let listed = |account: AccountId| AccountRef::Listed { account };
    let placement = Chosen {
        harness: name(HARNESS),
        node: ids.laptop,
        workspace: ids.w4,
        tier: Tier::Standard,
        model: model(SONNET),
        effort: None,
        account: Some(listed(ids.account_b)),
        reason: Reason {
            harness: Some(HarnessSource::Default {}),
            tier: TierSource::Role {
                role: name("coordinator"),
            },
            downgraded_from: Some(Tier::Deep),
            account: Some(AccountSource::Priority {}),
            node: Some(NodeSource::Fit {}),
            workspace: Some(WorkspaceSource::Made {}),
        },
    };
    let money = |micros: u64| Money::from_micros(micros).expect("an amount of the seed");
    let bound = BudgetBound {
        place: BoundPlace::Project { project: ids.media },
        // The day of the seed in its zone, from midnight to midnight.
        day: Some(BudgetDay {
            from: at(-9 * 60),
            until: at(15 * 60),
        }),
        cap: money(1_000_000),
        unit: BudgetUnit::Money,
        spent: money(510_000),
        unpriced: count(1),
        held: Money::ZERO,
        pin: None,
        cure: BudgetCure::Cap,
    };
    Decided::by_the_router(placement, Level::Advise).within(DecidedLimits {
        lowered: vec![bound],
        left_out: vec![LeftOut {
            account: Some(listed(ids.account_a)),
            why: LeftOutWhy::UsedUp {
                resets: Some(at(4 * 60)),
            },
        }],
        lost: None,
        accounts: ListsAsked::Asked,
        unweighed: Vec::new(),
    })
}

fn five_hours(ids: &Ids) -> Limit {
    Limit {
        account: AccountRef::Listed {
            account: ids.account_a,
        },
        window: LimitWindow::FiveHour {},
        used: share(460_000),
        resets_at: Some(at(4 * 60)),
    }
}

fn weekly(ids: &Ids) -> Limit {
    Limit {
        account: AccountRef::Listed {
            account: ids.account_a,
        },
        window: LimitWindow::Weekly {},
        used: share(700_000),
        resets_at: Some(at(3 * 24 * 60)),
    }
}

/// The text of the file [`EVENTS`](super::golden::EVENTS) of the seed log: each event on a line of its own.
pub fn events_text() -> String {
    events().iter().map(|text| format!("{text}\n")).collect()
}

/// The text of the file [`VIEWS`](super::golden::VIEWS) of the seed log: the views, two spaces of indent, a line feed at
/// the end.
pub fn views_text() -> String {
    let mut text = serde_json::to_string_pretty(&views()).expect("the views are written as JSON");
    text.push('\n');
    text
}

/// The stage of the seed log that a checkpoint reflects.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// No event.
    Empty,
    /// The first [`MIDDLE`] events: `ep-7` runs, `coordinator` in a turn, `editor-1` waiting.
    Middle,
    /// The whole log: `trailer-2` ended, `teaser-1` stopped, `promo-3` ended after two
    /// sessions, `coordinator` of `ep-7` idle for the person after a compaction.
    End,
}

/// The views of the seed log, as its builder intends them.
pub fn views() -> GoldenViews {
    let ids = Ids::new();
    GoldenViews {
        format: FORMAT,
        installation: InstallationFacts {
            node: ids.laptop,
            person: ids.person,
            zone: "UTC".to_owned(),
        },
        checkpoints: vec![
            checkpoint(&ids, Stage::Empty, 0, at(0)),
            checkpoint(&ids, Stage::Middle, MIDDLE, at(25)),
            checkpoint(
                &ids,
                Stage::End,
                u32::try_from(events().len()).expect("a short log"),
                at(60),
            ),
        ],
    }
}

fn checkpoint(ids: &Ids, stage: Stage, after: u32, now: Timestamp) -> Checkpoint {
    Checkpoint {
        after,
        at: now,
        today: "2026-12-06".parse().expect("a day"),
        views: Views {
            projects: projects(ids),
            runs: runs(ids, stage),
            agents: agents(ids, stage),
            sessions: sessions(ids, stage),
            placements: placements(ids, stage),
            accounts: accounts(ids, stage),
            nodes: nodes(ids, stage),
            cost_lines: cost_lines(ids, stage),
            uses: uses(ids, stage),
        },
    }
}

fn projects(ids: &Ids) -> Vec<ProjectView> {
    let project = |id, text: &str, parent, path: &str| ProjectView {
        project: Project::new(ProjectFields {
            id,
            name: name(text),
            parent,
            sealed: false,
        })
        .expect("a project"),
        path: path.to_owned(),
    };
    vec![
        project(ids.books, "books", None, "books"),
        project(ids.media, "media", None, "media"),
        project(ids.clips, "clips", Some(ids.media), "media/clips"),
    ]
}

fn ep7(ids: &Ids) -> Run {
    Run::new(RunFields {
        id: ids.ep7,
        project: ids.media,
        name: name("ep-7"),
        trigger: Trigger::Person,
        parent: None,
        started_by: Actor::Person { person: ids.person },
        owner: ids.person,
        step: None,
        r#loop: None,
        shape: Some(Shape::OneAgent {}),
        ticket: None,
        started_at: at(0),
        end: None,
    })
    .expect("the run ep-7")
}

fn trailer2(ids: &Ids) -> Run {
    Run::new(RunFields {
        id: ids.trailer2,
        project: ids.clips,
        name: name("trailer-2"),
        trigger: Trigger::Person,
        parent: None,
        started_by: Actor::Person { person: ids.person },
        owner: ids.person,
        step: None,
        r#loop: None,
        shape: Some(Shape::OneAgent {}),
        ticket: None,
        started_at: at(30),
        end: Some(RunEnd {
            at: at(43),
            outcome: RunOutcome::Met,
        }),
    })
    .expect("the run trailer-2")
}

/// The run that the person started before `trailer-2` and stopped after it ended, before any agent
/// of it started.
fn teaser1(ids: &Ids) -> Run {
    Run::new(RunFields {
        id: ids.teaser1,
        project: ids.clips,
        name: name("teaser-1"),
        trigger: Trigger::Person,
        parent: None,
        started_by: Actor::Person { person: ids.person },
        owner: ids.person,
        step: None,
        r#loop: None,
        shape: Some(Shape::OneAgent {}),
        ticket: None,
        started_at: at(26),
        end: Some(RunEnd {
            at: at(44),
            outcome: RunOutcome::Stopped,
        }),
    })
    .expect("the run teaser-1")
}

/// The run that the person started after `cutter` finished, and that met its goal after every
/// other run of the seed ended.
fn promo3(ids: &Ids) -> Run {
    Run::new(RunFields {
        id: ids.promo3,
        project: ids.clips,
        name: name("promo-3"),
        trigger: Trigger::Person,
        parent: None,
        started_by: Actor::Person { person: ids.person },
        owner: ids.person,
        step: None,
        r#loop: None,
        shape: Some(Shape::OneAgent {}),
        ticket: None,
        started_at: at(42),
        end: Some(RunEnd {
            at: at(54),
            outcome: RunOutcome::Met,
        }),
    })
    .expect("the run promo-3")
}

fn runs(ids: &Ids, stage: Stage) -> Vec<RunView> {
    let ep7 = |duration, agent_time, needs_you| RunView {
        run: ep7(ids),
        project_path: "media".to_owned(),
        duration: minutes(duration),
        agent_time: minutes(agent_time),
        cost: priced(510_000),
        requests: count(2),
        agents: 2,
        needs_you,
        tasks: None,
        quiet_since: None,
        closes_at: None,
    };
    match stage {
        Stage::Empty => Vec::new(),
        Stage::Middle => vec![ep7(25, 23 + 13, 1)],
        Stage::End => vec![
            RunView {
                run: promo3(ids),
                project_path: "media/clips".to_owned(),
                duration: minutes(12),
                agent_time: minutes(6),
                cost: priced(0),
                requests: Count::ZERO,
                agents: 1,
                needs_you: 0,
                tasks: None,
                quiet_since: None,
                closes_at: None,
            },
            RunView {
                run: trailer2(ids),
                project_path: "media/clips".to_owned(),
                duration: minutes(13),
                agent_time: minutes(10),
                cost: unpriced(1),
                requests: count(1),
                agents: 1,
                needs_you: 0,
                tasks: None,
                quiet_since: None,
                closes_at: None,
            },
            RunView {
                run: teaser1(ids),
                project_path: "media/clips".to_owned(),
                duration: minutes(18),
                agent_time: Duration::ZERO,
                cost: priced(0),
                requests: Count::ZERO,
                agents: 0,
                needs_you: 0,
                tasks: None,
                quiet_since: None,
                closes_at: None,
            },
            ep7(60, 58 + 48, 2),
        ],
    }
}

fn agent_record(
    ids: &Ids,
    id: AgentId,
    parent: Option<AgentId>,
    text: &str,
    role: &str,
    end: Option<AgentEnd>,
) -> Agent {
    let run = if id == ids.cutter {
        ids.trailer2
    } else if id == ids.lead {
        ids.promo3
    } else {
        ids.ep7
    };
    Agent::new(AgentFields {
        id,
        run,
        parent,
        step: None,
        name: name(text),
        role: Some(AgentRole::Role { role: name(role) }),
        hosting: Hosting::OwnSession,
        template: None,
        end,
    })
    .expect("an agent")
}

/// The time of an agent, from the minutes of its whole and of its requests and its tools.
fn agent_time(total: u64, model: u64, tools: u64) -> AgentTime {
    AgentTime {
        total: minutes(total),
        model: minutes(model),
        tools: minutes(tools),
        tools_unknown: false,
        waiting: minutes(total - model - tools),
    }
}

fn agents(ids: &Ids, stage: Stage) -> Vec<AgentView> {
    if stage == Stage::Empty {
        return Vec::new();
    }
    let total = |middle, end| if stage == Stage::Middle { middle } else { end };
    let mut agents = vec![
        AgentView {
            agent: agent_record(
                ids,
                ids.coordinator,
                None,
                "coordinator",
                "coordinator",
                None,
            ),
            project: ids.media,
            started_at: Some(at(2)),
            current: Some(ids.s1),
            generations: 1,
            time: agent_time(total(23, 58), 2, 1),
            cost: priced(420_000),
            requests: count(1),
            tokens: q1(),
            tasks: None,
        },
        AgentView {
            agent: agent_record(
                ids,
                ids.editor,
                Some(ids.coordinator),
                "editor-1",
                "editor",
                None,
            ),
            project: ids.media,
            started_at: Some(at(12)),
            current: Some(ids.s2),
            generations: 1,
            time: agent_time(total(13, 48), 2, 0),
            cost: priced(90_000),
            requests: count(1),
            tokens: q2(),
            tasks: None,
        },
    ];
    if stage == Stage::End {
        agents.push(AgentView {
            agent: agent_record(
                ids,
                ids.cutter,
                None,
                "cutter",
                "cutter",
                Some(AgentEnd {
                    at: at(42),
                    outcome: AgentOutcome::Done,
                }),
            ),
            project: ids.clips,
            started_at: Some(at(32)),
            current: Some(ids.s3),
            generations: 1,
            time: agent_time(10, 2, 0),
            cost: unpriced(1),
            requests: count(1),
            tokens: q3(),
            tasks: None,
        });
        agents.push(AgentView {
            agent: agent_record(
                ids,
                ids.lead,
                None,
                "coordinator",
                "coordinator",
                Some(AgentEnd {
                    at: at(50),
                    outcome: AgentOutcome::Done,
                }),
            ),
            project: ids.clips,
            started_at: Some(at(44)),
            current: Some(ids.s5),
            generations: 2,
            time: agent_time(6, 0, 0),
            cost: priced(0),
            requests: Count::ZERO,
            tokens: TokenCounts::ZERO,
            tasks: None,
        });
    }
    agents
}

/// The placement that a session runs with: observed, as every session in shadow.
fn observed(
    node: NodeId,
    workspace: WorkspaceId,
    model_name: &str,
    account: AccountId,
) -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: name(HARNESS),
        node,
        workspace,
        model: Some(model(model_name)),
        effort: None,
        account: Some(AccountRef::Listed { account }),
    })
    .expect("a placement")
}

fn session_record(
    id: SessionId,
    agent: AgentId,
    placement: Placement,
    started_at: Timestamp,
    end: Option<SessionEnd>,
) -> Session {
    generation_record(id, agent, Generation::FIRST, placement, started_at, end)
}

/// The record of a session of `generation`, which no rotation started.
fn generation_record(
    id: SessionId,
    agent: AgentId,
    generation: Generation,
    placement: Placement,
    started_at: Timestamp,
    end: Option<SessionEnd>,
) -> Session {
    Session::new(SessionFields {
        id,
        agent,
        generation,
        rotation: None,
        placement,
        harness_id: None,
        started_at,
        end,
    })
    .expect("a session")
}

fn context(tokens: u64, window: bool) -> ContextView {
    let per_million = u32::try_from(tokens * 1_000_000 / 200_000).expect("a share");
    ContextView {
        tokens: count(tokens),
        window: window.then(|| count(200_000)),
        share: window.then(|| share(per_million)),
    }
}

fn sessions(ids: &Ids, stage: Stage) -> Vec<SessionView> {
    if stage == Stage::Empty {
        return Vec::new();
    }
    let s1 = SessionView {
        session: session_record(
            ids.s1,
            ids.coordinator,
            {
                let (model_name, account) = runs_with(ids, ids.s1);
                observed(ids.laptop, ids.w1, model_name, account)
            },
            at(2),
            None,
        ),
        run: ids.ep7,
        project: ids.media,
        state: SessionState::Running,
        since: at(3),
        idle_for: None,
        cache: Some(CacheView {
            warm: true,
            lifetime: minutes(60),
            cold_at: at(65),
            cold_start: priced(300_000),
        }),
        context: Some(context(12_200, true)),
        compactions: Count::ZERO,
        cost: priced(420_000),
        requests: count(1),
        tokens: q1(),
        run_by_hive: false,
        taken_since: None,
        goes_on_in_hive: true,
    };
    let s1 = if stage == Stage::End {
        // The compaction leaves 2,500 tokens of context, and the cold start is that context
        // written again, at the price per token of the prompt before it: 300,000 micro-dollars
        // for 12,200 tokens is 61,475 for 2,500, rounded once to a micro-dollar.
        SessionView {
            state: SessionState::Idle,
            since: at(55),
            idle_for: Some(IdleFor::Person),
            cache: s1.cache.map(|cache| CacheView {
                cold_start: priced(61_475),
                ..cache
            }),
            context: Some(context(2_500, true)),
            compactions: count(1),
            ..s1
        }
    } else {
        s1
    };
    let s2 = SessionView {
        session: session_record(
            ids.s2,
            ids.editor,
            {
                let (model_name, account) = runs_with(ids, ids.s2);
                observed(ids.laptop, ids.w2, model_name, account)
            },
            at(12),
            None,
        ),
        run: ids.ep7,
        project: ids.media,
        state: SessionState::Waiting,
        // The question that it asks at the end of the log waits as its permission does.
        since: at(if stage == Stage::End { 59 } else { 20 }),
        idle_for: None,
        cache: Some(CacheView {
            warm: true,
            lifetime: minutes(60),
            cold_at: at(75),
            cold_start: priced(60_000),
        }),
        context: Some(context(6_900, true)),
        compactions: Count::ZERO,
        cost: priced(90_000),
        requests: count(1),
        tokens: q2(),
        run_by_hive: false,
        taken_since: None,
        goes_on_in_hive: true,
    };
    if stage == Stage::Middle {
        return vec![s2, s1];
    }
    let s3 = SessionView {
        session: session_record(
            ids.s3,
            ids.cutter,
            {
                let (model_name, account) = runs_with(ids, ids.s3);
                observed(ids.spare, ids.w3, model_name, account)
            },
            at(32),
            Some(SessionEnd {
                at: at(41),
                cause: EndCause::Closed {},
            }),
        ),
        run: ids.trailer2,
        project: ids.clips,
        state: SessionState::Ended,
        since: at(41),
        idle_for: None,
        cache: None,
        context: Some(context(3_200, false)),
        compactions: Count::ZERO,
        cost: unpriced(1),
        requests: count(1),
        tokens: q3(),
        run_by_hive: false,
        taken_since: None,
        goes_on_in_hive: true,
    };
    // The two generations of the agent of promo-3, one after the other on the laptop, each closed
    // with no request.
    let lead = |id, generation, start, end| SessionView {
        session: generation_record(
            id,
            ids.lead,
            Generation::new(generation).expect("a generation"),
            {
                let (model_name, account) = runs_with(ids, id);
                observed(ids.laptop, ids.w4, model_name, account)
            },
            at(start),
            Some(SessionEnd {
                at: at(end),
                cause: EndCause::Closed {},
            }),
        ),
        run: ids.promo3,
        project: ids.clips,
        state: SessionState::Ended,
        since: at(end),
        idle_for: None,
        cache: None,
        context: None,
        compactions: Count::ZERO,
        cost: priced(0),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
        run_by_hive: false,
        taken_since: None,
        goes_on_in_hive: true,
    };
    vec![lead(ids.s5, 2, 47, 49), lead(ids.s4, 1, 44, 46), s3, s2, s1]
}

fn placements(ids: &Ids, stage: Stage) -> Vec<PlacementView> {
    if stage == Stage::Empty {
        return Vec::new();
    }
    let runs_with = |session: SessionId, workspace: WorkspaceId| {
        let (model_name, account) = runs_with(ids, session);
        Some(observed(ids.laptop, workspace, model_name, account))
    };
    let shadow = PlacementView {
        event: EventId::new(at(11), random(0x0e, 9)),
        at: at(11),
        session: ids.s2,
        agent: ids.editor,
        run: ids.ep7,
        project: ids.media,
        decided: decided(ids),
        runs_with: runs_with(ids.s2, ids.w2),
    };
    if stage == Stage::Middle {
        return vec![shadow];
    }
    let advice = PlacementView {
        event: EventId::new(at(46), random(0x0e, ADVICE)),
        at: at(46),
        session: ids.s5,
        agent: ids.lead,
        run: ids.promo3,
        project: ids.clips,
        decided: advised(ids),
        runs_with: runs_with(ids.s5, ids.w4),
    };
    vec![advice, shadow]
}

fn account(id: AccountId, text: &str) -> Account {
    Account::new(AccountFields {
        id,
        name: name(text),
        provider: name("anthropic"),
        kind: AccountKind::Subscription,
        fingerprint: None,
        tags: Vec::new(),
    })
    .expect("an account")
}

fn limit_view(limit: Limit, read_at: Timestamp) -> LimitView {
    LimitView {
        used_now: limit.used,
        limit,
        read_at,
        burn_per_hour: None,
        used_up_at: None,
    }
}

fn accounts(ids: &Ids, stage: Stage) -> Vec<AccountView> {
    let read = stage >= Stage::Middle;
    vec![
        AccountView {
            reference: AccountRef::Listed {
                account: ids.account_a,
            },
            account: Some(account(ids.account_a, "a")),
            order: Some(1),
            limits: if read {
                vec![
                    limit_view(five_hours(ids), at(21)),
                    limit_view(weekly(ids), at(22)),
                ]
            } else {
                Vec::new()
            },
            live_sessions: if read { 2 } else { 0 },
            today: if read { priced(510_000) } else { priced(0) },
            narrowed_today: None,
            state: None,
            last: None,
        },
        AccountView {
            reference: AccountRef::Listed {
                account: ids.account_b,
            },
            account: Some(account(ids.account_b, "b")),
            order: Some(2),
            limits: Vec::new(),
            live_sessions: 0,
            today: if stage == Stage::End {
                unpriced(1)
            } else {
                priced(0)
            },
            narrowed_today: None,
            state: None,
            last: None,
        },
    ]
}

fn nodes(ids: &Ids, stage: Stage) -> Vec<NodeView> {
    let seen = |seen: Option<Timestamp>, live, harness: bool| {
        (
            if seen.is_some() {
                NodeState::Online
            } else {
                NodeState::Offline
            },
            seen,
            live,
            if harness {
                vec![HarnessSeen {
                    harness: name(HARNESS),
                    version: None,
                }]
            } else {
                Vec::new()
            },
        )
    };
    let (laptop, spare) = match stage {
        Stage::Empty => (seen(None, 0, false), seen(None, 0, false)),
        Stage::Middle => (seen(Some(at(22)), 2, true), seen(None, 0, false)),
        Stage::End => (seen(Some(at(59)), 2, true), seen(Some(at(41)), 0, true)),
    };
    let node = |node, text: &str, home, (state, seen_at, live_sessions, harnesses)| NodeView {
        node,
        name: Some(name(text)),
        home,
        state,
        seen_at,
        live_sessions,
        narrowed_sessions: None,
        harnesses,
    };
    vec![
        node(ids.laptop, "laptop", true, laptop),
        node(ids.spare, "spare", false, spare),
    ]
}

fn cost_lines(ids: &Ids, stage: Stage) -> Vec<CostLine> {
    if stage == Stage::Empty {
        return Vec::new();
    }
    let line = |project,
                run,
                agent,
                session,
                role: &str,
                account,
                node,
                model_name: &str,
                last_at,
                cost: CostSum,
                tokens: TokenCounts| {
        let cold = !tokens.cache_write.is_empty();
        CostLine {
            project,
            run,
            agent,
            session,
            tier: None,
            role: Some(name(role)),
            account: Some(AccountRef::Listed { account }),
            node,
            harness: name(HARNESS),
            model: Some(model(model_name)),
            day: "2026-12-06".parse().expect("a day"),
            last_at,
            amounts: CostAmounts {
                cost,
                requests: count(1),
                tokens,
                cold_starts: count(u64::from(cold)),
                cold_start_cost: if cold { cost } else { priced(0) },
            },
        }
    };
    let mut lines = vec![
        line(
            ids.media,
            ids.ep7,
            ids.coordinator,
            ids.s1,
            "coordinator",
            ids.account_a,
            ids.laptop,
            OPUS,
            at(5),
            priced(420_000),
            q1(),
        ),
        line(
            ids.media,
            ids.ep7,
            ids.editor,
            ids.s2,
            "editor",
            ids.account_a,
            ids.laptop,
            SONNET,
            at(15),
            priced(90_000),
            q2(),
        ),
    ];
    if stage == Stage::End {
        lines.push(line(
            ids.clips,
            ids.trailer2,
            ids.cutter,
            ids.s3,
            "cutter",
            ids.account_b,
            ids.spare,
            LOCAL,
            at(35),
            unpriced(1),
            q3(),
        ));
    }
    lines
}

fn uses(ids: &Ids, stage: Stage) -> Vec<AgentUses> {
    if stage == Stage::Empty {
        return Vec::new();
    }
    vec![AgentUses {
        agent: ids.coordinator,
        uses: Uses {
            tools: vec![ToolUse {
                tool: external("Bash"),
                class: Some(ToolClass::Execute),
                calls: count(1),
                failures: Count::ZERO,
                time: minutes(1),
            }],
        },
    }]
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsString;

    use hive_core::event::{ReadEvent, Why};

    use super::super::golden::{EVENTS, GoldenLog, VIEWS};
    use super::*;

    /// The two files of the seed log on disk. Cargo test runs the tests of one process on threads,
    /// so under `HIVE_SEED=write` one test writes the files while another reads them, and the
    /// reader can meet a file cut short. Each test that writes or reads the files holds this lock
    /// for as long as it touches them. Writing runs under cargo test only, so a lock of the
    /// process is enough.
    static FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The lock of the two files, also after a test that held it failed.
    fn files() -> std::sync::MutexGuard<'static, ()> {
        FILES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Whether the test writes the two files, by the value of `HIVE_SEED` and of `NEXTEST`, or why
    /// it must not run: under nextest every test is a process of its own.
    fn may_write(seed: Option<OsString>, nextest: Option<OsString>) -> Result<bool, String> {
        let writing = seed.is_some_and(|value| value == "write");
        if writing && nextest.is_some() {
            return Err(format!(
                "HIVE_SEED=write runs under cargo test and not under nextest, which runs every test in a process of its own. Nothing was written. Run {WRITE}"
            ));
        }
        Ok(writing)
    }

    #[test]
    fn writing_runs_under_cargo_test_and_never_under_nextest() {
        let set = |value: &str| Some(OsString::from(value));
        assert_eq!(may_write(None, None), Ok(false));
        assert_eq!(may_write(set("1"), None), Ok(false));
        assert_eq!(may_write(None, set("1")), Ok(false));
        assert_eq!(may_write(set("write"), None), Ok(true));
        let refusal =
            may_write(set("write"), set("1")).expect_err("writing under nextest is refused");
        assert!(refusal.contains(WRITE), "{refusal}");
    }

    #[test]
    fn the_seed_files_are_what_the_builder_makes_byte_for_byte() {
        let writing = may_write(std::env::var_os("HIVE_SEED"), std::env::var_os("NEXTEST"))
            .unwrap_or_else(|refusal| panic!("{refusal}"));
        let files = [(EVENTS, events_text()), (VIEWS, views_text())];
        let _files = self::files();
        if writing {
            std::fs::create_dir_all(folder()).expect("the folder of the seed log");
            for (file, text) in &files {
                std::fs::write(folder().join(file), text).expect("a file of the seed log");
            }
        }
        for (file, made) in &files {
            let held = std::fs::read(folder().join(file)).unwrap_or_default();
            let at = held
                .iter()
                .zip(made.as_bytes())
                .position(|(held, made)| held != made)
                .unwrap_or(held.len().min(made.len()));
            assert!(
                held == made.as_bytes(),
                "logs/seed/{file} is not what seed.rs builds: it differs from byte {at} on ({} bytes held, {} made). The file is made by code and never by hand: run {WRITE} to write it anew, and read the diff",
                held.len(),
                made.len()
            );
        }
    }

    #[test]
    fn the_seed_log_reads_as_a_golden_log() {
        let log = {
            let _files = files();
            GoldenLog::read(&folder()).unwrap_or_else(|why| panic!("{why}"))
        };
        let made = events();
        let differs = log
            .texts
            .iter()
            .zip(&made)
            .position(|(read, made)| read != made)
            .map_or_else(
                || format!("{} lines read, {} made", log.texts.len(), made.len()),
                |at| format!("line {} first differs", at + 1),
            );
        assert!(
            log.texts == made,
            "the events of logs/seed/ as GoldenLog reads them are not those that seed.rs builds: {differs}. The file is made by code and never by hand: run {WRITE} to write it anew, and read the diff"
        );
        assert!(
            log.views == views(),
            "the views of logs/seed/ as GoldenLog reads them are not those that seed.rs builds: run {WRITE} to write them anew, and read the diff"
        );
        assert_eq!(
            at(0).to_string(),
            "2026-12-06T09:00:00.000Z",
            "BASE in seed.rs is not the morning that the module doc names"
        );
    }

    /// What the reader of hive-core makes of each line of the seed log.
    fn read() -> Vec<ReadEvent> {
        events()
            .iter()
            .map(|text| text.parse::<ReadEvent>().expect("a line of the seed log"))
            .collect()
    }

    #[test]
    fn the_seed_holds_what_a_reader_must_meet() {
        let texts = events();
        let read = read();
        assert!(
            (25..=60).contains(&texts.len()),
            "the seed log holds {} events, where the design asks for about 30, and the ids that leave a narrowed read, the reports of the sessions, the runs that end after the first and the items of the inbox add some",
            texts.len()
        );
        let unread: Vec<(usize, Why, Option<String>)> = read
            .iter()
            .enumerate()
            .filter_map(|(at, event)| match event {
                ReadEvent::Unread(unread) => Some((
                    at,
                    unread.why(),
                    unread
                        .stated()
                        .kind
                        .as_ref()
                        .map(|kind| kind.as_str().to_owned()),
                )),
                ReadEvent::Read(_) => None,
            })
            .collect();
        assert!(
            !unread.is_empty()
                && unread.iter().all(|(_, why, kind)| {
                    *why == Why::Kind
                        && kind
                            .as_deref()
                            .is_some_and(|kind| kind.starts_with("later."))
                }),
            "the seed log keeps {unread:?} unread, where it keeps unread only the events of the family later, which no build knows: seed.rs writes every other event through Event::new"
        );
        let mut extra = 0;
        for (text, event) in texts.iter().zip(&read) {
            let ReadEvent::Read(event) = event else {
                continue;
            };
            extra += event.unknown_fields().count();
            assert_eq!(
                serde_json::to_string(event).expect("an event is written"),
                *text,
                "a line of the seed log is not what this build writes of it: the seed is written by the build, so that a read item travels as it is stored"
            );
        }
        assert_eq!(
            extra, 1,
            "the seed log holds {extra} fields of an envelope that no build knows, where it holds one"
        );
        let mut places: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (at, event) in read.iter().enumerate() {
            places.entry(event.id().to_string()).or_default().push(at);
        }
        let again: Vec<&Vec<usize>> = places.values().filter(|at| at.len() > 1).collect();
        let thrice = again.iter().filter(|at| at.len() == 3).count();
        assert_eq!(
            (again.len(), thrice),
            (4, 2),
            "the seed log holds {} ids at more than one place, {thrice} of them at three, where it holds four: the request that a second source reported again, and the three ids of leaving() in seed.rs, two of which have a third text",
            again.len()
        );
        let kinds: Vec<String> = read
            .iter()
            .filter_map(|event| match event {
                ReadEvent::Read(event) => Some(event.data.name().to_owned()),
                ReadEvent::Unread(_) => None,
            })
            .collect();
        for kind in [
            "run.started",
            "run.ended",
            "agent.started",
            "session.started",
            "session.ended",
            "placement.decided",
            "model_request.completed",
            "account.limit_observed",
            "permission.requested",
            "tool.called",
        ] {
            assert!(
                kinds.iter().any(|k| k == kind),
                "the seed log has no {kind}"
            );
        }
    }

    /// A store that takes the seed log in its order holds the later text of each id of `leaving`,
    /// since each states a later version of its kind than the text before it, from the same source
    /// and later: three ids that come again by five texts. It keeps out one text: the request that
    /// a second source reported again, whose first text came from a source that comes first. Every
    /// other line is new. A text of a later version reads as the one before it does, unread for its
    /// kind, so that the views of the seed do not change with it.
    #[test]
    fn a_store_takes_the_later_versions_and_keeps_out_the_report_of_a_later_source() {
        use hive_core::clock::Draw;
        use hive_core::event::Stated;
        use hive_store::contract::{Appended, MemoryStore, StoreId, Writer};
        use serde_json::value::RawValue;

        let texts = events();
        let stated: Vec<Stated> = texts
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a line of the seed log");
                Stated::of(&raw).expect("a line of the seed log states its event")
            })
            .collect();
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), [4; RANDOM_BYTES])));
        let appended = store.append(texts.clone()).expect("the store appends");
        let (mut replaced, mut kept) = (Vec::new(), Vec::new());
        for (at, appended) in appended.iter().enumerate() {
            match appended {
                Appended::New(_) => {}
                Appended::Replaced { .. } => replaced.push(at),
                Appended::Kept { .. } => kept.push(at),
                Appended::Refused(why) => panic!("line {} is refused: {why:?}", at + 1),
            }
        }
        let before = |at: usize| {
            (0..at)
                .rev()
                .find(|earlier| stated[*earlier].id == stated[at].id)
                .unwrap_or_else(|| panic!("line {} comes again under an earlier id", at + 1))
        };
        let ids: BTreeSet<_> = replaced.iter().map(|at| stated[*at].id).collect();
        assert_eq!(
            (replaced.len(), ids.len()),
            (5, 3),
            "a store takes {} lines of the seed log in the place of an earlier text, of {} ids, where it takes five, of the three ids of leaving() in seed.rs: each later text of those ids states a later version of its kind",
            replaced.len(),
            ids.len()
        );
        for at in replaced {
            let (line, earlier) = (&stated[at], &stated[before(at)]);
            assert!(
                line.version > earlier.version
                    && line.source == earlier.source
                    && line.at > earlier.at,
                "line {} of the seed log takes the place of an earlier text otherwise than by a later version of its kind, from the same source and later",
                at + 1
            );
            assert!(
                matches!(
                    texts[at].parse::<ReadEvent>(),
                    Ok(ReadEvent::Unread(unread)) if unread.why() == Why::Kind
                ),
                "line {} of the seed log, of a later version of its kind, is not kept unread for its kind, as an event of a kind that no build knows is in every version",
                at + 1
            );
        }
        let [at] = kept[..] else {
            panic!(
                "a store keeps out the lines {kept:?} of the seed log, from 0, where it keeps out one: the request that a second source reported again"
            );
        };
        let (line, earlier) = (&stated[at], &stated[before(at)]);
        assert!(
            line.kind.as_ref().map(|kind| kind.as_str()) == Some("model_request.completed")
                && line.version == earlier.version
                && earlier.source == Some(Source::Telemetry)
                && line.source == Some(Source::TranscriptImport),
            "the line of the seed log that a store keeps out is not the request that the import reported again after the telemetry"
        );
    }

    #[test]
    fn the_checkpoints_fall_where_the_builder_means() {
        let read = read();
        let kind = |at: u32| match &read[at as usize - 1] {
            ReadEvent::Read(event) => event.data.name(),
            ReadEvent::Unread(_) => "unread",
        };
        assert_eq!(kind(MIDDLE), "account.limit_observed");
        assert_eq!(kind(MIDDLE + 1), "run.started");
        let views = views();
        assert_eq!(
            views
                .checkpoints
                .last()
                .map(|checkpoint| checkpoint.after as usize),
            Some(read.len())
        );
    }

    /// Each checkpoint names what the log has said by its position, and nothing more: a run of
    /// the views has its start in the log at or before the checkpoint, and every start of the log
    /// up to it has its thing in the views. So the views and the log of the seed tell one story.
    #[test]
    fn the_views_name_what_the_log_has_said_by_their_checkpoint() {
        let read = read();
        for checkpoint in &views().checkpoints {
            let said: Vec<&Event> = read[..checkpoint.after as usize]
                .iter()
                .filter_map(|event| match event {
                    ReadEvent::Read(event) => Some(event.as_ref()),
                    ReadEvent::Unread(_) => None,
                })
                .collect();
            let started = |kind: &str| -> Vec<String> {
                let mut ids: Vec<String> = said
                    .iter()
                    .filter(|event| event.data.name() == kind)
                    .map(|event| match kind {
                        "run.started" => event.run.map(|id| id.to_string()),
                        "agent.started" => event.agent.map(|id| id.to_string()),
                        "session.started" => event.session.map(|id| id.to_string()),
                        _ => Some(event.id.to_string()),
                    })
                    .map(|id| id.expect("the id of what an event starts"))
                    .collect();
                ids.sort();
                ids
            };
            let listed = |mut ids: Vec<String>| {
                ids.sort();
                ids
            };
            let views = &checkpoint.views;
            let after = checkpoint.after;
            assert_eq!(
                listed(views.runs.iter().map(|v| v.run.id.to_string()).collect()),
                started("run.started"),
                "the runs of the checkpoint after {after} are not those that the log started by then: seed.rs writes the views from the facts of the log"
            );
            assert_eq!(
                listed(
                    views
                        .agents
                        .iter()
                        .map(|v| v.agent.id.to_string())
                        .collect()
                ),
                started("agent.started"),
                "the agents of the checkpoint after {after}"
            );
            assert_eq!(
                listed(
                    views
                        .sessions
                        .iter()
                        .map(|v| v.session.id.to_string())
                        .collect()
                ),
                started("session.started"),
                "the sessions of the checkpoint after {after}"
            );
            assert_eq!(
                listed(
                    views
                        .placements
                        .iter()
                        .map(|v| v.event.to_string())
                        .collect()
                ),
                started("placement.decided"),
                "the placements of the checkpoint after {after}"
            );
        }
    }
}
