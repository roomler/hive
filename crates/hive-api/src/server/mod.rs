//! The server of the API: what a request that passed the door is answered with.
//!
//! This module holds no socket. It takes what passed the door ([`Passed`]) with the query, the
//! headers and the body of the request and the state of the daemon at that moment ([`State`]), and
//! gives the status, the headers and the body of the answer ([`Answer`]), or, for the live stream,
//! the stream that the daemon drives on the connection ([`Answered::Stream`]), and for the list of
//! the events, the list whose page the daemon reads with no lock held ([`Answered::List`]). The
//! daemon carries the bytes (`hive::daemon`), so a test asks the server without a port, and the
//! way the bytes travel can change without a change here.
//!
//! A route is answered in the order of the contract (`contract/routes.rs`): the values of its
//! path, its query, its body, and then the route itself. The first step that refuses decides the
//! answer.
//!
//! Every resource of phase 1 is served ([`SERVES`]). `GET /v1/installation` names the resources
//! of that list, and beside them those that the daemon serves through the crates of a later phase
//! ([`installation_beside`]). The views come from [`read::Views`]: each list a
//! page at a time, after the place of its cursor and kept to the filters and the projects of the
//! request, and each run, agent and session by its id, so that a request builds the views that it
//! answers and no other (`lists.rs`), from the projections and from the answer rows of the groups
//! that folded (`rows.rs`). The list of the router, which the daemon makes from the ledger of
//! shadow mode of block B19 ([`read::Made`]), is read a page at a time in the same way, across
//! what the daemon makes and the rows. The list of the findings, which the daemon makes from the
//! findings that the analyser of block B20 recorded, comes whole, and the server pages it itself. The events
//! come from the store's reader (`events.rs`), the stream from `stream.rs`, and the two routes
//! that change the door from `codes.rs`. A route of a
//! resource that a build does not serve, such as one that a contract change adds before the daemon
//! serves it, is answered `501 not_built` as soon as the door has found it, before its values, its
//! query and its body, as a path under a reserved resource is.
//!
//! The routes of a later phase reach the server through the one list of the daemon
//! (`hive::daemon::parts`): a crate that serves a resource gives a function that answers its
//! routes, and the daemon names it there.

pub mod codes;
pub mod events;
pub mod lists;
pub mod read;
pub mod rows;
pub mod stream;
pub mod views;

use core::num::NonZeroU32;
use std::collections::BTreeSet;

use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{Reader, StoreId};
use serde::Serialize;

use crate::contract::cost::{self, CostBy, CostKey, CostTable};
use crate::contract::cursor::{AnyUuid, Cursor, PageToken};
use crate::contract::door::{Door, Passed, Reached, headers, no_body, refusal, refused};
use crate::contract::error::{ErrorCode, Problem};
use crate::contract::query::{
    self, AgentsQuery, CostQuery, FindingsQuery, FromPairs, LiveQuery, MarkedQuery, NoQuery,
    Paging, PlacementsQuery, ProjectsQuery, RouterSessionsQuery, RunsQuery, SessionsQuery,
    TasksQuery,
};
use crate::contract::resource::Resource;
use crate::contract::routes::{Method, Route, path_value};
use crate::contract::views::{
    ActorView, ApiVersion, Installation, One, Page, SanitizerState, SessionsThatWait, SiftedPage,
    Uses,
};
use crate::contract::{MAJOR, REVISION};

use lists::{Order, Place, within};
use read::{Keep, Sifted, Views};

/// The resources that this build serves, which are every resource of phase 1.
pub const SERVES: &[Resource] = &[
    Resource::Installation,
    Resource::Actor,
    Resource::Projects,
    Resource::Runs,
    Resource::Agents,
    Resource::Sessions,
    Resource::Events,
    Resource::Placements,
    Resource::Accounts,
    Resource::Nodes,
    Resource::Cost,
    Resource::Codes,
    Resource::Open,
    Resource::Router,
    Resource::Findings,
    Resource::Tasks,
];

/// The content type of every body of the API.
pub const JSON: &str = "application/json";

/// One answer: its status, its headers beside the framing, and its body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Answer {
    /// The status.
    pub status: u16,
    /// The headers of the contract, and `Content-Type` where the answer has a body.
    pub headers: Vec<(&'static str, String)>,
    /// The body.
    pub body: Vec<u8>,
}

/// What a request is answered with: an answer whole, the live stream, or the list of the events.
#[derive(Debug)]
pub enum Answered {
    /// An answer whole.
    Whole(Answer),
    /// `GET /v1/events/live`: the stream, which the daemon answers `200` with the headers of every
    /// answer and the content type of the stream, or `503 busy` where it serves
    /// `STREAMS_MOST` streams already.
    Stream(stream::Stream),
    /// `GET /v1/events` with its query checked: the daemon reads its page on a reader of its own,
    /// with the views lent for each judgement alone, and answers what
    /// [`events::Listing::answer`] gives, so that no read of the log holds its views.
    List(events::Listing),
}

/// What the daemon says of its installation, which no event and no constant of this build says:
/// its node, its person and the zone of its days. The rest of what `GET /v1/installation` gives is
/// the server's own: the version of the API and of the build that answers, and the resources that
/// it names, those of [`SERVES`], those that the daemon serves beside them
/// ([`installation_beside`]), and those that are reserved.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InstallationFacts {
    /// The node of the home: the node the daemon runs on.
    pub node: NodeId,
    /// The person of the installation, the actor of its own token.
    pub person: PersonId,
    /// The time zone in which a day of the cost is counted: an IANA name such as `Europe/Vienna`,
    /// or `UTC`.
    pub zone: String,
}

/// What the daemon knows when it answers.
#[derive(Clone, Copy)]
pub struct State<'a> {
    /// What the daemon says of its installation.
    pub installation: &'a InstallationFacts,
    /// Every view, as of `cursor`.
    pub views: &'a dyn read::Views,
    /// The reader of the store, for the events.
    pub reader: &'a dyn Reader,
    /// The store, whose id a cursor of an empty log names.
    pub store: StoreId,
    /// The cursor of the last event that the views reflect.
    pub cursor: &'a Cursor,
    /// The time of the answer.
    pub at: Timestamp,
}

/// One request that passed the door, as the server takes it.
#[derive(Debug)]
pub struct Asking<'a> {
    /// What passed the door.
    pub passed: Passed<'a>,
    /// The query, without its `?`.
    pub query: &'a str,
    /// The headers, for the start of a stream.
    pub headers: &'a [(&'a str, &'a str)],
    /// The body.
    pub body: &'a [u8],
}

/// The answer to a request that the door refused.
pub fn refuse(code: ErrorCode) -> Answer {
    with_body(code.status(), refused(code), &refusal(code))
}

/// The answer that refuses with `problem`, with the methods that the path takes in the `Allow` of a
/// `405`.
pub fn problem(problem: &Problem, allow: &[Method]) -> Answer {
    let status = problem.error.status();
    with_body(status, headers(status, allow), problem)
}

/// The answer to a request that passed the door. The two routes that change the door are
/// answered with `door`, and with 32 bytes of the system's randomness that `draw` gives where one
/// of them asks.
pub fn answer(
    asking: Asking<'_>,
    state: &State<'_>,
    door: &mut Door,
    draw: &mut dyn FnMut() -> Option<[u8; 32]>,
) -> Answered {
    let Asking {
        passed,
        query,
        headers,
        body,
    } = asking;
    let (route, params, actor) = match passed.reach() {
        Reached::Credential {
            route,
            params,
            actor,
        } => (route, params, Some(actor)),
        Reached::Code { route, params } => (route, params, None),
        Reached::Refused {
            problem: refusal,
            allow,
        } => return Answered::Whole(problem(&refusal, &allow)),
    };
    if !SERVES.contains(&route.resource) {
        return Answered::Whole(problem(&not_built(route), &[]));
    }
    let served = match route.id {
        "events.live" => match live(route, query, headers, body, state) {
            Ok(stream) => return Answered::Stream(stream),
            Err(refusal) => Err(refusal),
        },
        "events.list" => match listing(route, query, body, state) {
            Ok(listing) => return Answered::List(listing),
            Err(refusal) => Err(refusal),
        },
        "codes.make" | "open.redeem" => read::<NoQuery>(route, query).and_then(|NoQuery| {
            let bytes = draw().ok_or_else(|| {
                Problem::new(ErrorCode::Internal, "The system gave no random bytes.")
            })?;
            match &actor {
                Some(actor) => codes::make(actor, body, door, bytes, state.at),
                None => codes::redeem(body, door, bytes, state.at),
            }
        }),
        _ => served(route, &params, actor.as_ref(), query, body, state),
    };
    Answered::Whole(served.unwrap_or_else(|refusal| problem(&refusal, &[])))
}

/// `GET /v1/events/live`: its query, its body, and the stream after the cursor where it starts.
fn live(
    route: &Route,
    query: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    state: &State<'_>,
) -> Result<stream::Stream, Problem> {
    let live: LiveQuery = read(route, query)?;
    no_body(body)?;
    lists::expanded(live.project.as_ref(), state.views.projects())?;
    // The newest event of the log is the one that the views reflect: the hub catches its
    // projections up before it answers.
    let newest = events::position_of(state.cursor, state.store)
        .ok()
        .flatten();
    stream::Stream::open(headers, &live, state.store, newest.as_ref())
}

/// `GET /v1/events`: its query and its body, and the list that they ask for, checked by the
/// views (`events::Listing::of`).
fn listing(
    route: &Route,
    query: &str,
    body: &[u8],
    state: &State<'_>,
) -> Result<events::Listing, Problem> {
    let query = read(route, query)?;
    no_body(body)?;
    events::Listing::of(&query, state)
}

/// The steps of a route of a resource that this build serves, after the door, but the stream, the
/// list of the events and the routes of the door.
fn served(
    route: &'static Route,
    params: &[(&'static str, &str)],
    actor: Option<&hive_core::actor::Actor>,
    query: &str,
    body: &[u8],
    state: &State<'_>,
) -> Result<Answer, Problem> {
    let views = state.views;
    match route.id {
        "installation.get" => {
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            Ok(ok(&installation(state.installation, &[])))
        }
        "actor.get" => {
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let actor = actor.ok_or_else(|| refusal(ErrorCode::TokenMissing))?;
            Ok(ok(&ActorView {
                actor: actor.clone(),
            }))
        }
        "projects.list" => {
            let query: ProjectsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let items = views
                .project_views()
                .into_iter()
                .filter(|view| within(set.as_ref(), view.project.id))
                .collect();
            Ok(ok(&whole(state, set, items)))
        }
        "runs.list" => {
            let query: RunsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                ended: query.ended,
                ended_since: query.ended_since,
                name: query.name.as_ref().map(|name| name.as_str().to_owned()),
                empty: query.empty,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.runs(&keep, after, most),
                lists::run_place,
            )?;
            let page = Page {
                next,
                ..whole(state, set, items)
            };
            Ok(ok(&sifted(
                views,
                Sifted::Runs,
                &keep,
                &query.paging,
                page,
            )?))
        }
        "runs.get" => {
            let run: RunId = path_value(params, "run").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let view = views.run(run)?.ok_or_else(|| not_found("run"))?;
            Ok(ok(&one(state, view)))
        }
        "runs.tree" => {
            let run: RunId = path_value(params, "run").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let tree = views.run_tree(run)?.ok_or_else(|| not_found("run"))?;
            Ok(ok(&one(state, tree)))
        }
        "agents.list" => {
            let query: AgentsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                run: query.run,
                name: query.name.as_ref().map(|name| name.as_str().to_owned()),
                empty: query.empty,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.agents(&keep, after, most),
                lists::agent_place,
            )?;
            let page = Page {
                next,
                ..whole(state, set, items)
            };
            Ok(ok(&sifted(
                views,
                Sifted::Agents,
                &keep,
                &query.paging,
                page,
            )?))
        }
        "agents.get" | "agents.uses" => {
            let agent: AgentId = path_value(params, "agent").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let view = views.agent(agent)?.ok_or_else(|| not_found("agent"))?;
            if route.id == "agents.get" {
                return Ok(ok(&one(state, view)));
            }
            let uses = views.uses(agent)?.unwrap_or(Uses { tools: Vec::new() });
            Ok(ok(&one(state, uses)))
        }
        "sessions.list" => {
            let query: SessionsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                run: query.run,
                agent: query.agent,
                node: query.node,
                states: query.state.clone(),
                needs_you: query.needs_you,
                empty: query.empty,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.sessions(&keep, after, most),
                lists::session_place,
            )?;
            let page = Page {
                next,
                ..whole(state, set, items)
            };
            Ok(ok(&sifted(
                views,
                Sifted::Sessions,
                &keep,
                &query.paging,
                page,
            )?))
        }
        "sessions.get" => {
            let session: SessionId = path_value(params, "session").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let view = views
                .session(session)?
                .ok_or_else(|| not_found("session"))?;
            Ok(ok(&one(state, view)))
        }
        "placements.list" => {
            let query: PlacementsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                run: query.run,
                session: query.session,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.placements(&keep, after, most),
                lists::placement_place,
            )?;
            Ok(ok(&Page {
                next,
                ..whole(state, set, items)
            }))
        }
        "router.sessions" => {
            let query: RouterSessionsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                run: query.run,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.router_sessions(&keep, after, most),
                lists::router_place,
            )?;
            Ok(ok(&Page {
                next,
                ..whole(state, set, items)
            }))
        }
        "findings.list" => {
            let query: FindingsQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let items = views
                .findings()?
                .into_iter()
                .filter(|view| {
                    query.run.is_none_or(|run| run == view.run)
                        && within(set.as_ref(), view.project)
                })
                .collect();
            let (items, next) = lists::page(items, &query.paging, Order::NewestFirst, |view| {
                Place::of(Some(view.at), view.event.as_bytes())
            })?;
            Ok(ok(&Page {
                next,
                ..whole(state, set, items)
            }))
        }
        "tasks.list" => {
            let query: TasksQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let keep = Keep {
                projects: set.clone(),
                run: query.run,
                agent: query.agent,
                session: query.session,
                ..Keep::default()
            };
            let (items, next) = lists::paged(
                &query.paging,
                |after, most| views.tasks(&keep, after, most),
                lists::task_place,
            )?;
            Ok(ok(&Page {
                next,
                ..whole(state, set, items)
            }))
        }
        "accounts.list" => {
            let query: MarkedQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let mut items = views.accounts()?;
            if let Some(set) = &set {
                let today = CostQuery {
                    by: vec![CostBy::Account],
                    from: Some(views.today()),
                    to: Some(views.today()),
                    ..CostQuery::default()
                };
                let projects: Vec<ProjectId> = set.iter().copied().collect();
                let lines = views.cost_lines(today.from.as_ref(), today.to.as_ref())?;
                let (rows, _) = cost::table(&lines, &today, Some(&projects))
                    .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
                for item in &mut items {
                    let account = [CostKey::Account {
                        account: Some(item.reference.clone()),
                    }];
                    let row = rows.iter().find(|row| row.key == account);
                    item.narrowed_today = Some(row.map(|row| row.amounts.cost).unwrap_or_default());
                }
            }
            Ok(ok(&whole(state, set, items)))
        }
        "nodes.list" => {
            let query: MarkedQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let items = views.nodes(set.as_ref())?;
            Ok(ok(&whole(state, set, items)))
        }
        "cost.get" => {
            let query: CostQuery = read(route, query)?;
            no_body(body)?;
            let set = lists::expanded(query.project.as_ref(), views.projects())?;
            let projects: Option<Vec<ProjectId>> =
                set.as_ref().map(|set| set.iter().copied().collect());
            let lines = views.cost_lines(query.from.as_ref(), query.to.as_ref())?;
            let (rows, total) = cost::table(&lines, &query, projects.as_deref())
                .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
            Ok(ok(&CostTable {
                cursor: state.cursor.clone(),
                at: state.at,
                narrowed: projects,
                zone: state.installation.zone.clone(),
                by: query.by,
                rows,
                total,
            }))
        }
        "events.get" => {
            let id: AnyUuid = path_value(params, "event").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            Ok(ok(&events::one(id, state)?))
        }
        // Every route of a resource of SERVES is answered above: a test holds each to an answer.
        _ => Err(not_built(route)),
    }
}

/// `GET /v1/installation` as the daemon answers it, where it serves the resources `beside` through
/// the crates beside the server (`hive::daemon::parts`): the answer of the server, whose `serves`
/// names after the resources of [`SERVES`] each resource of `beside` that it does not name yet,
/// once and in the order of [`Resource::ALL`]. It says what a person has to know of the sanitizer, where
/// that is anything, which sessions wait for their folder, where any does, and how many events of the log are not
/// known, where any is not: the daemon alone holds the first, keeps what comes of the second and counts the third.
/// With nothing of the four it is the answer of the server.
pub fn installation_beside(
    facts: &InstallationFacts,
    beside: &[Resource],
    sanitizer: Option<SanitizerState>,
    waits: Option<SessionsThatWait>,
    unknown_events: Option<NonZeroU32>,
) -> Answer {
    ok(&Installation {
        sanitizer,
        waits,
        unknown_events,
        ..installation(facts, beside)
    })
}

/// What `GET /v1/installation` gives: what the daemon says of its installation, and what is the
/// server's own ([`InstallationFacts`]), with the resources `beside` ([`installation_beside`]).
fn installation(facts: &InstallationFacts, beside: &[Resource]) -> Installation {
    let mut serves = SERVES.to_vec();
    serves.extend(
        Resource::ALL
            .into_iter()
            .filter(|resource| beside.contains(resource) && !SERVES.contains(resource)),
    );
    Installation {
        api: ApiVersion {
            major: MAJOR,
            revision: REVISION,
        },
        build: env!("CARGO_PKG_VERSION").to_owned(),
        node: facts.node,
        person: facts.person,
        zone: facts.zone.clone(),
        serves,
        reserved: Resource::ALL
            .into_iter()
            .filter(|resource| resource.reserved())
            .collect(),
        sanitizer: None,
        waits: None,
        unknown_events: None,
    }
}

/// The refusal of a route that this build does not serve.
fn not_built(route: &Route) -> Problem {
    Problem::new(
        ErrorCode::NotBuilt,
        format!(
            "This build does not serve the resource {} yet: GET /v1/installation names those that it serves.",
            route.resource.name()
        ),
    )
}

/// The refusal of an id that names no `what`, in the words of both servers.
fn not_found(what: &str) -> Problem {
    Problem::new(ErrorCode::NotFound, format!("No {what} has this id."))
}

/// The query of a route, read by the reader of the route in the table and then as `Q`.
fn read<Q: FromPairs>(route: &Route, query: &str) -> Result<Q, Problem> {
    let pairs = query::split(query).map_err(|why| why.problem())?;
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    (route.query.read)(&pairs).map_err(|why| why.problem())?;
    Q::from_pairs(&pairs).map_err(|why| why.problem())
}

/// A whole list, with no page after it, narrowed by `set`.
fn whole<T>(state: &State<'_>, set: Option<BTreeSet<ProjectId>>, items: Vec<T>) -> Page<T> {
    Page {
        cursor: state.cursor.clone(),
        at: state.at,
        narrowed: set.map(|set| set.into_iter().collect()),
        items,
        next: None,
    }
}

/// A page of `list`, with how many items it passed over because they belong to an empty run, where
/// `keep` leaves them out: those between the place where the page starts and the one where the next
/// page does.
fn sifted<T>(
    views: &dyn Views,
    list: Sifted,
    keep: &Keep,
    paging: &Paging,
    page: Page<T>,
) -> Result<SiftedPage<T>, Problem> {
    let place = |token: &Option<PageToken>| token.as_ref().and_then(lists::named_place);
    let left_out = (keep.empty == Some(false))
        .then(|| views.left_out(list, keep, place(&paging.next), place(&page.next)))
        .transpose()?
        .map(views::count);
    Ok(SiftedPage::of(page, left_out))
}

fn one<T>(state: &State<'_>, item: T) -> One<T> {
    One {
        cursor: state.cursor.clone(),
        at: state.at,
        item,
    }
}

fn ok<T: Serialize>(body: &T) -> Answer {
    json(200, body)
}

/// The answer of `status` with `body` and the headers of every answer.
pub fn json<T: Serialize>(status: u16, body: &T) -> Answer {
    with_body(status, headers(status, &[]), body)
}

fn with_body<T: Serialize>(
    status: u16,
    mut headers: Vec<(&'static str, String)>,
    body: &T,
) -> Answer {
    headers.push(("Content-Type", JSON.to_owned()));
    Answer {
        status,
        headers,
        body: serde_json::to_vec(body).unwrap_or_default(),
    }
}
