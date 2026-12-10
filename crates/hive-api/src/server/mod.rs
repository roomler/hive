//! The server of the API: what a request that passed the door is answered with.
//!
//! This module holds no socket. It takes what passed the door ([`Passed`]) with the query and the
//! body of the request and the state of the daemon at that moment ([`State`]), and gives the
//! status, the headers and the body of the answer ([`Answer`]). The daemon carries the bytes
//! (`hive::daemon`), so a test asks the server without a port, and the way the bytes travel can
//! change without a change here.
//!
//! A route is answered in the order of the contract (`contract/routes.rs`): the values of its
//! path, its query, its body, and then the route itself. The first step that refuses decides the
//! answer.
//!
//! The walking skeleton serves the resources of [`SERVES`], and `GET /v1/installation` names them
//! from that list and from nothing else. A route of a resource that this build does not serve is
//! answered `501 not_built` as soon as the door has found it, before its values, its query and its
//! body, as a path under a reserved resource is. Block B14 serves the rest, the live stream among
//! it.

pub mod views;

use std::collections::BTreeSet;

use hive_core::id::{NodeId, PersonId, ProjectId, RunId};
use hive_core::spine::Project;
use hive_core::time::Timestamp;
use hive_store::projections::tree::Tree;
use serde::Serialize;

use crate::contract::cursor::{Cursor, PageToken};
use crate::contract::door::{Passed, Reached, headers, no_body, refusal, refused};
use crate::contract::error::{ErrorCode, Problem};
use crate::contract::query::{
    self, BadParameter, FromPairs, NoQuery, Paging, ProjectSet, RunsQuery,
};
use crate::contract::resource::Resource;
use crate::contract::routes::{Method, Route, path_value};
use crate::contract::views::{ApiVersion, Installation, One, Page};
use crate::contract::{MAJOR, REVISION};

/// The resources that this build serves.
pub const SERVES: &[Resource] = &[Resource::Installation, Resource::Runs];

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

/// What the daemon says of its installation, which no event and no constant of this build says:
/// its node, its person and the zone of its days. The rest of what `GET /v1/installation` gives is
/// the server's own: the version of the API and of the build that answers, and the resources that
/// it names, those of [`SERVES`] and those that are reserved.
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
#[derive(Clone, Copy, Debug)]
pub struct State<'a> {
    /// What the daemon says of its installation.
    pub installation: &'a InstallationFacts,
    /// The tree, as the projection holds it.
    pub tree: &'a Tree,
    /// The project tree: the projects that the home knows.
    pub projects: &'a [Project],
    /// The cursor of the last event that the tree reflects.
    pub cursor: &'a Cursor,
    /// The time of the answer.
    pub at: Timestamp,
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

/// The answer to a request that passed the door, with the query of the request without its `?`,
/// and its body.
pub fn answer(passed: Passed<'_>, query: &str, body: &[u8], state: &State<'_>) -> Answer {
    let (route, params) = match passed.reach() {
        Reached::Credential { route, params, .. } | Reached::Code { route, params } => {
            (route, params)
        }
        Reached::Refused {
            problem: refusal,
            allow,
        } => return problem(&refusal, &allow),
    };
    if !SERVES.contains(&route.resource) {
        return problem(&not_built(route), &[]);
    }
    match served(route, &params, query, body, state) {
        Ok(answer) => answer,
        Err(refusal) => problem(&refusal, &[]),
    }
}

/// The steps of a route of a resource that this build serves, after the door.
fn served(
    route: &'static Route,
    params: &[(&'static str, &str)],
    query: &str,
    body: &[u8],
    state: &State<'_>,
) -> Result<Answer, Problem> {
    match route.id {
        "installation.get" => {
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            Ok(ok(&installation(state.installation)))
        }
        "runs.list" => {
            let query: RunsQuery = read(route, query)?;
            no_body(body)?;
            let set = query
                .project
                .as_ref()
                .map(|set| {
                    set.expand(state.projects)
                        .map_err(|unknown| ProjectSet::unknown(unknown).problem())
                })
                .transpose()?;
            let items = views::runs(state)
                .into_iter()
                .filter(|view| {
                    within(set.as_ref(), view.run.project)
                        && query
                            .ended
                            .is_none_or(|ended| view.run.end.is_some() == ended)
                        && query
                            .name
                            .as_ref()
                            .is_none_or(|name| *name == view.run.name)
                })
                .collect();
            let (items, next) = page(items, &query.paging, |view| {
                (view.run.started_at, view.run.id)
            })?;
            Ok(ok(&Page {
                cursor: state.cursor.clone(),
                at: state.at,
                narrowed: set.map(|set| set.into_iter().collect()),
                items,
                next,
            }))
        }
        "runs.get" => {
            let run: RunId = path_value(params, "run").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let view = views::run(state, run).ok_or_else(no_run)?;
            Ok(ok(&one(state, view)))
        }
        "runs.tree" => {
            let run: RunId = path_value(params, "run").map_err(|why| why.problem())?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let tree = views::run_tree(state, run).ok_or_else(no_run)?;
            Ok(ok(&one(state, tree)))
        }
        // A route of a resource of SERVES that this build does not answer. A test holds every
        // route of such a resource to an answer.
        _ => Err(not_built(route)),
    }
}

/// What `GET /v1/installation` gives: what the daemon says of its installation, and what is the
/// server's own ([`InstallationFacts`]).
fn installation(facts: &InstallationFacts) -> Installation {
    Installation {
        api: ApiVersion {
            major: MAJOR,
            revision: REVISION,
        },
        build: env!("CARGO_PKG_VERSION").to_owned(),
        node: facts.node,
        person: facts.person,
        zone: facts.zone.clone(),
        serves: SERVES.to_vec(),
        reserved: Resource::ALL
            .into_iter()
            .filter(|resource| resource.reserved())
            .collect(),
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

fn no_run() -> Problem {
    Problem::new(ErrorCode::NotFound, "No run has this id.")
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

/// Whether a project is in the expanded set, or the request named none.
fn within(set: Option<&BTreeSet<ProjectId>>, project: ProjectId) -> bool {
    set.is_none_or(|set| set.contains(&project))
}

/// One page of a list that runs newest first, by a time and then by an id, both descending: the
/// items after the place that the token of the paging names, at most its limit, with the token of
/// the place of the last one where more follow. A token names a place in the order of the list,
/// `p.<milliseconds>.<id>`, and never a row, so the next page starts after that place whether the
/// row that stood there is still there or not (`contract/cursor.rs`).
fn page<T>(
    items: Vec<T>,
    paging: &Paging,
    place: impl Fn(&T) -> (Timestamp, RunId),
) -> Result<(Vec<T>, Option<PageToken>), Problem> {
    let mut items: Vec<T> = match &paging.next {
        None => items,
        Some(token) => {
            let named = named_place(token).ok_or_else(|| {
                BadParameter::new(
                    "next",
                    "the token names no place of the list: hand back the next of a page as it came, or start from the first page",
                )
                .problem()
            })?;
            items
                .into_iter()
                .filter(|item| place(item) < named)
                .collect()
        }
    };
    let limit = usize::try_from(paging.limit).unwrap_or(usize::MAX);
    let more = items.len() > limit;
    items.truncate(limit);
    let next = match items.last() {
        Some(last) if more => Some(
            PageToken::try_from(token_of(place(last)))
                .map_err(|_| Problem::new(ErrorCode::Internal, "A page token was not made."))?,
        ),
        _ => None,
    };
    Ok((items, next))
}

fn token_of((at, id): (Timestamp, RunId)) -> String {
    format!("p.{}.{id}", at.unix_millis())
}

/// The place that a token of this server names, or `None` for a text that no page of it made.
fn named_place(token: &PageToken) -> Option<(Timestamp, RunId)> {
    let (millis, id) = token.as_str().strip_prefix("p.")?.split_once('.')?;
    let place = (
        Timestamp::from_unix_millis(millis.parse().ok()?).ok()?,
        id.parse().ok()?,
    );
    (token_of(place) == token.as_str()).then_some(place)
}

fn one<T>(state: &State<'_>, item: T) -> One<T> {
    One {
        cursor: state.cursor.clone(),
        at: state.at,
        item,
    }
}

fn ok<T: Serialize>(body: &T) -> Answer {
    with_body(200, headers(200, &[]), body)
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
