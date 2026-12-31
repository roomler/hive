//! The part of the check that narrows every list by every parameter of its route: the project to
//! a parent, to a leaf and to a project with no run, each other parameter by the values that the
//! seed log holds, alone and beside a project. Each answer is held to what the check makes of the
//! seed log by itself: the items in their order, and `narrowed`. The end of a run, `ended_since`,
//! is asked at a time before the runs of the seed, inside each run that ended, at its end and just
//! after it, and after the runs, each also beside `ended=true`.
//!
//! Each case of a list that pages is walked as well, one item a page, with its narrowing given
//! again with every page, as the sentence of `next` asks of a client, and the walk is held to the
//! same items in the same order, and each page to its limit. So a server that orders a narrowed
//! list otherwise fails where a case holds two items or more. The seed log ends three runs, and
//! neither the order of their ends, newest first or oldest first, is the order of their starts, so
//! a server that orders a list narrowed by `ended_since` by the end of its runs fails, either way.
//!
//! A server that narrows only the first page of a case gives on its later pages the whole list
//! after the first item, so it fails only where the items of the case after its first are not the
//! whole list after it. The seed holds such a case for these narrowings, and a server that drops
//! one of them on a page asked with `next` fails:
//!
//! - `runs.list` by `project` (`clips`), `ended` and `ended_since`;
//! - `agents.list` by `run` (`ep-7`) and `name` (`coordinator`, an agent of `ep-7` and one of
//!   `promo-3`);
//! - `sessions.list` by `project` (`clips`), `run` and `agent` (those of `promo-3`), `node`
//!   (the laptop), `state` (`ended`) and `needs_you` (`false`);
//! - `router.sessions` by `project` and `run`, as `sessions.list`.
//!
//! It holds none for these, and a server that drops one of them on a page asked with `next` passes:
//! `runs.list`, `agents.list` and `sessions.list` by `empty`, since the seed holds no run that Hive
//! opened around a session started by hand, so that `true` leaves none and `false` leaves all;
//! `runs.list` by `name`, since no two runs of the seed share a name; `agents.list` by `project`,
//! since `media` holds every agent and the agents of `clips` are the last of the list;
//! `placements.list` by every parameter, since its two placements share the project `media` alone,
//! which holds the whole list; and `findings.list` and `tasks.list` by every parameter, since the
//! seed holds no finding and no task. The findings and the tasks that a list gives are those that
//! the seed log holds at its last checkpoint, read from its texts as the mock reads them (`findings`
//! and `tasks` in `serve.rs`), since the views hold neither.
//!
//! One table, [`NARROWS`], keyed by route and parameter, says which rows each parameter leaves, and
//! the check makes what a narrowing gives of the seed log by it alone. A test of the test kit holds
//! that every parameter of every route has a rule there, so a parameter that a route comes to take
//! fails that test until the table says what it leaves. A parameter that a walk of the check asks
//! ([`Rule::Walked`]) is asked there, and a parameter that the seed log cannot show stands in
//! [`SEED_CANNOT_SHOW`] with its reason. A test of the check holds that every parameter of every
//! route is asked or named there.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use hive_api::contract::cost::{self, CostBy};
use hive_api::contract::live::Frame;
use hive_api::contract::query::{CostQuery, ProjectSet};
use hive_api::contract::routes::ROUTES;
use hive_core::id::{ProjectId, RunId};
use hive_core::placement::PlacementFields;
use hive_core::spine::Project;
use hive_core::time::{Duration, Timestamp};

use super::super::golden::Views;
use super::{Check, Whole, stated};

/// The parameters that the seed log cannot show, by route and name, each with the reason. Every
/// other parameter of every route is asked by a case of the check.
pub const SEED_CANNOT_SHOW: &[(&str, &str, &str)] = &[
    ("transcripts.get", "agent", NO_CONVERSATION),
    ("transcripts.get", "before", NO_CONVERSATION),
    ("transcripts.get", "limit", NO_CONVERSATION),
    ("transcripts.live", "agent", NO_CONVERSATION),
    ("transcripts.live", "after", NO_CONVERSATION),
    ("titles.list", "session", NO_CONVERSATION),
    ("proposals.list", "project", NO_PROPOSAL),
    ("proposals.list", "decided", NO_PROPOSAL),
    ("proposals.list", "limit", NO_PROPOSAL),
    ("proposals.list", "next", NO_PROPOSAL),
    ("proposals.sets", "project", NO_PROPOSAL),
];

/// Why the seed log shows none of what the parameters of a conversation give.
const NO_CONVERSATION: &str = "the text of a conversation enters no event, so no log holds one: the refusals ask each value that does not read, and the tests of each server hold what it gives";

/// Why the seed log shows none of what the parameters of the proposals leave.
const NO_PROPOSAL: &str = "the seed log holds no proposal: the refusals ask each value that does not read, and the tests of each server hold what it gives";

/// The routes that the narrowing asks, with their paths.
const LISTS: &[(&str, &str)] = &[
    ("projects.list", "/v1/projects"),
    ("runs.list", "/v1/runs"),
    ("agents.list", "/v1/agents"),
    ("sessions.list", "/v1/sessions"),
    ("placements.list", "/v1/placements"),
    ("router.sessions", "/v1/router/sessions"),
    ("findings.list", "/v1/findings"),
    ("tasks.list", "/v1/tasks"),
    ("inbox.list", "/v1/inbox"),
    ("inbox.rules", "/v1/inbox/rules"),
    ("events.list", "/v1/events"),
    ("events.live", "/v1/events/live"),
    ("accounts.list", "/v1/accounts"),
    ("nodes.list", "/v1/nodes"),
    ("cost.get", "/v1/cost"),
];

/// What a parameter leaves of a list or of a read of events, by its rule in [`NARROWS`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Rule {
    /// It leaves the rows outside the projects named, each with its subtree: by the tree as it
    /// stands when the server answers, and for an event by the tree and the project of its run as
    /// they stood at the event. An event of no run, or of a run that the server does not know yet,
    /// stays where `installation` says.
    Projects,
    /// It leaves no row by itself: it says whether a read narrowed to projects keeps the events of
    /// no project, which [`Rule::Projects`] reads.
    Installation,
    /// It leaves no row: it marks the share of the projects named, and the list stays whole.
    Marks,
    /// It leaves the rows whose field of the parameter's name is not the value given.
    Is,
    /// It leaves the rows whose field of the parameter's name is none of the values given.
    OneOf,
    /// It leaves the rows whose time in the field of the parameter's name is before the time given,
    /// and the rows with no such time: a run that has not ended has no end.
    Since,
    /// It leaves the events whose kind is none of the kinds given and of no family given.
    Kinds,
    /// It leaves no row of a list: the rows of the table of cost are summed by `cost::table` of the
    /// contract, which the check calls with what the request names.
    Cost,
    /// A walk of the check asks it, and the narrowing does not: it pages a list, or starts a read
    /// of events after a cursor.
    Walked,
    /// It reads a conversation or leaves some of the proposals, and the seed log holds none of either:
    /// the check asks its refusals, and the tests of each server hold what it gives.
    NotInSeed,
}

/// The one table of what each parameter of each route leaves, by route and parameter. Every
/// parameter of every route has its rule here, and a test of the test kit holds it so.
pub(super) const NARROWS: &[(&str, &str, Rule)] = &[
    ("projects.list", "project", Rule::Projects),
    ("runs.list", "project", Rule::Projects),
    ("runs.list", "ended", Rule::Is),
    ("runs.list", "ended_since", Rule::Since),
    ("runs.list", "name", Rule::Is),
    ("runs.list", "empty", Rule::Is),
    ("runs.list", "limit", Rule::Walked),
    ("runs.list", "next", Rule::Walked),
    ("agents.list", "project", Rule::Projects),
    ("agents.list", "run", Rule::Is),
    ("agents.list", "name", Rule::Is),
    ("agents.list", "empty", Rule::Is),
    ("agents.list", "limit", Rule::Walked),
    ("agents.list", "next", Rule::Walked),
    ("sessions.list", "project", Rule::Projects),
    ("sessions.list", "run", Rule::Is),
    ("sessions.list", "agent", Rule::Is),
    ("sessions.list", "node", Rule::Is),
    ("sessions.list", "state", Rule::OneOf),
    ("sessions.list", "needs_you", Rule::Is),
    ("sessions.list", "empty", Rule::Is),
    ("sessions.list", "limit", Rule::Walked),
    ("sessions.list", "next", Rule::Walked),
    ("placements.list", "project", Rule::Projects),
    ("placements.list", "run", Rule::Is),
    ("placements.list", "session", Rule::Is),
    ("placements.list", "limit", Rule::Walked),
    ("placements.list", "next", Rule::Walked),
    ("router.sessions", "project", Rule::Projects),
    ("router.sessions", "run", Rule::Is),
    ("router.sessions", "limit", Rule::Walked),
    ("router.sessions", "next", Rule::Walked),
    ("findings.list", "project", Rule::Projects),
    ("findings.list", "run", Rule::Is),
    ("findings.list", "limit", Rule::Walked),
    ("findings.list", "next", Rule::Walked),
    ("tasks.list", "project", Rule::Projects),
    ("tasks.list", "run", Rule::Is),
    ("tasks.list", "agent", Rule::Is),
    ("tasks.list", "session", Rule::Is),
    ("tasks.list", "limit", Rule::Walked),
    ("tasks.list", "next", Rule::Walked),
    ("inbox.list", "project", Rule::Projects),
    ("inbox.list", "run", Rule::Is),
    ("inbox.list", "limit", Rule::Walked),
    ("inbox.list", "next", Rule::Walked),
    ("inbox.rules", "project", Rule::Projects),
    ("events.list", "project", Rule::Projects),
    ("events.list", "installation", Rule::Installation),
    ("events.list", "run", Rule::Is),
    ("events.list", "agent", Rule::Is),
    ("events.list", "session", Rule::Is),
    ("events.list", "kind", Rule::Kinds),
    ("events.list", "after", Rule::Walked),
    ("events.list", "limit", Rule::Walked),
    ("events.live", "project", Rule::Projects),
    ("events.live", "installation", Rule::Installation),
    ("events.live", "run", Rule::Is),
    ("events.live", "agent", Rule::Is),
    ("events.live", "session", Rule::Is),
    ("events.live", "kind", Rule::Kinds),
    ("events.live", "after", Rule::Walked),
    ("accounts.list", "project", Rule::Marks),
    ("nodes.list", "project", Rule::Marks),
    ("cost.get", "project", Rule::Cost),
    ("cost.get", "run", Rule::Cost),
    ("cost.get", "by", Rule::Cost),
    ("cost.get", "from", Rule::Cost),
    ("cost.get", "to", Rule::Cost),
    ("transcripts.get", "agent", Rule::NotInSeed),
    ("transcripts.get", "before", Rule::NotInSeed),
    ("transcripts.get", "limit", Rule::NotInSeed),
    ("transcripts.live", "agent", Rule::NotInSeed),
    ("transcripts.live", "after", Rule::NotInSeed),
    ("titles.list", "session", Rule::NotInSeed),
    ("proposals.list", "project", Rule::NotInSeed),
    ("proposals.list", "decided", Rule::NotInSeed),
    ("proposals.list", "limit", Rule::NotInSeed),
    ("proposals.list", "next", Rule::NotInSeed),
    ("proposals.sets", "project", Rule::NotInSeed),
];

/// The rule of a parameter of a route in [`NARROWS`], or `None` where the table has none.
pub(super) fn rule_of(route: &str, param: &str) -> Option<Rule> {
    NARROWS
        .iter()
        .find(|(of, name, _)| *of == route && *name == param)
        .map(|(_, _, rule)| *rule)
}

/// What a row of a list, or an event of the log, has for the rules of [`NARROWS`]: its project
/// with the tree that it stands in, and the value of each field that a parameter names, as a
/// query writes it.
struct Row<'a> {
    project: Option<ProjectId>,
    tree: &'a [Project],
    fields: Vec<(&'static str, String)>,
}

impl Row<'_> {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(field, _)| *field == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Whether a row stays in a narrowing: every parameter that the request names keeps it, by its
/// rule in [`NARROWS`].
fn kept(asked: &Asked, row: &Row<'_>) -> bool {
    asked
        .values
        .iter()
        .all(|(param, given)| match rule_of(asked.route, param) {
            Some(Rule::Projects) => asked.named.as_ref().is_none_or(|set| match row.project {
                Some(project) => ProjectSet(set.clone()).covers(project, row.tree),
                None => asked.installation,
            }),
            Some(Rule::Is) => row.field(param) == Some(given.as_str()),
            Some(Rule::OneOf) => row
                .field(param)
                .is_some_and(|has| given.split(',').any(|want| want == has)),
            Some(Rule::Since) => row.field(param).is_some_and(|has| {
                match (has.parse::<Timestamp>(), given.parse::<Timestamp>()) {
                    (Ok(has), Ok(given)) => has >= given,
                    _ => false,
                }
            }),
            Some(Rule::Kinds) => row.field(param).is_some_and(|kind| {
                given.split(',').any(|filter| {
                    kind == filter
                        || kind
                            .strip_prefix(filter)
                            .is_some_and(|rest| rest.starts_with('.'))
                })
            }),
            Some(
                Rule::Installation | Rule::Marks | Rule::Cost | Rule::Walked | Rule::NotInSeed,
            )
            | None => true,
        })
}

/// The text of a value as a query writes it, from its JSON.
fn text(value: &impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text,
        Ok(other) => other.to_string(),
        Err(_) => String::new(),
    }
}

/// What a query of a case narrows by, as the check reads it.
#[derive(Default, Debug)]
pub(super) struct Asked {
    /// The route that the query is of, whose rules in [`NARROWS`] it is read by.
    route: &'static str,
    /// The value of each parameter named, as the query writes it.
    values: BTreeMap<&'static str, String>,
    /// The projects named, each with its subtree.
    projects: Option<BTreeSet<ProjectId>>,
    /// The projects named, as the request names them.
    named: Option<BTreeSet<ProjectId>>,
    installation: bool,
    by: Vec<CostBy>,
    from: Option<hive_api::contract::query::Day>,
    to: Option<hive_api::contract::query::Day>,
}

/// The pairs of the query of a case.
pub(super) type Pairs = Vec<(&'static str, String)>;

/// One case of the narrowing: a route, its path, the parameter that the case is for, and the
/// pairs of its query.
pub(super) struct Case {
    pub(super) route: &'static str,
    pub(super) path: &'static str,
    pub(super) param: &'static str,
    pub(super) pairs: Pairs,
}

/// The views of the last checkpoint of the seed log and its project tree, which the cases read.
pub(super) fn last_views(whole: &Whole) -> Result<(&Views, Vec<Project>), &'static str> {
    let last = whole
        .seed
        .views
        .checkpoints
        .last()
        .ok_or("the seed log has no checkpoint")?;
    let views = &last.views;
    let tree = views
        .projects
        .iter()
        .map(|view| view.project.clone())
        .collect();
    Ok((views, tree))
}

/// Every case of the narrowing: every list by every parameter of its route, the project to a
/// parent, to a leaf and to a project with no run, and each other parameter by the values that the
/// seed log holds, alone and beside a project.
pub(super) fn cases(whole: &Whole) -> Result<Vec<Case>, &'static str> {
    let (views, tree) = last_views(whole)?;
    let Some(last) = whole.seed.views.checkpoints.last() else {
        return Err("the seed log has no checkpoint");
    };
    let has_run = |id: ProjectId| views.runs.iter().any(|view| view.run.project == id);
    let has_child = |id: ProjectId| tree.iter().any(|project| project.parent == Some(id));
    let parent = tree.iter().find(|project| has_child(project.id));
    let leaf = tree
        .iter()
        .find(|project| !has_child(project.id) && has_run(project.id));
    let empty = tree
        .iter()
        .find(|project| !has_child(project.id) && !has_run(project.id));
    let (Some(parent), Some(leaf), Some(empty)) = (parent, leaf, empty) else {
        return Err(
            "the seed log has no project with a child, no leaf with a run, or no project with no run: the seed of mock_api/seed.rs holds each",
        );
    };
    let projects = [parent.id, leaf.id, empty.id].map(|id| id.to_string());
    let mut states: Vec<String> = Vec::new();
    for view in &views.sessions {
        let state = text(&view.state);
        if !states.contains(&state) {
            states.push(state);
        }
    }
    if states.len() > 1 {
        states.push(format!("{},{}", states[0], states[1]));
    }
    let names = |of: Vec<String>| {
        let mut seen = Vec::new();
        for name in of {
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
        seen
    };
    let kinds = names(
        whole
            .seed
            .texts
            .iter()
            .filter_map(|text| stated(text)?.kind.map(|kind| kind.as_str().to_owned()))
            .take(1)
            .flat_map(|kind| {
                let family = kind.split('.').next().unwrap_or_default().to_owned();
                [kind, family, "nothing.none".to_owned()]
            })
            .chain(left_kinds(whole))
            .collect(),
    );
    let run_names = names(views.runs.iter().map(|view| text(&view.run.name)).collect());
    let agent_names = names(
        views
            .agents
            .iter()
            .map(|view| text(&view.agent.name))
            .collect(),
    );
    let flags = || vec!["true".to_owned(), "false".to_owned()];
    let ended_since = ended_since(views, last.at);
    let all_by: Vec<String> = CostBy::ALL.iter().map(text).collect();
    let values = |route: &str, name: &str| -> Vec<String> {
        match name {
            "project" => projects.to_vec(),
            "installation" | "ended" | "needs_you" | "empty" => flags(),
            "run" => views
                .runs
                .iter()
                .map(|view| view.run.id.to_string())
                .collect(),
            "agent" => views
                .agents
                .iter()
                .map(|view| view.agent.id.to_string())
                .collect(),
            "session" => views
                .sessions
                .iter()
                .map(|view| view.session.id.to_string())
                .collect(),
            "node" => views
                .nodes
                .iter()
                .map(|view| view.node.to_string())
                .collect(),
            "name" if route == "runs.list" => run_names.clone(),
            "name" => agent_names.clone(),
            "state" => states.clone(),
            "kind" => kinds.clone(),
            "by" => {
                let mut by = all_by.clone();
                by.push(all_by.join(","));
                by
            }
            "from" | "to" => vec![text(&last.today)],
            "ended_since" => ended_since.clone(),
            _ => Vec::new(),
        }
    };
    let mut cases = Vec::new();
    for (route_id, path) in LISTS {
        let Some(route) = ROUTES.iter().find(|route| route.id == *route_id) else {
            continue;
        };
        for param in route.query.params {
            if rule_of(route.id, param.name) == Some(Rule::Walked) {
                continue;
            }
            for value in values(route_id, param.name) {
                let alone = vec![(param.name, value.clone())];
                let mut pairs: Vec<Pairs> = Vec::new();
                match param.name {
                    "project" => pairs.push(alone),
                    "installation" => {
                        pairs.push(vec![("project", projects[0].clone()), (param.name, value)]);
                    }
                    // A time of the end is given beside ended=true as well, which it may be:
                    // the two narrow together. Beside ended=false it is refused, which the
                    // refusals ask.
                    "ended_since" => {
                        pairs.push(alone.clone());
                        pairs.push(vec![
                            ("project", projects[0].clone()),
                            (param.name, value.clone()),
                        ]);
                        pairs.push(vec![("ended", "true".to_owned()), (param.name, value)]);
                    }
                    _ => {
                        let mut beside = vec![("project", projects[0].clone())];
                        beside.extend(alone.iter().cloned());
                        pairs.push(alone);
                        if route.query.params.iter().any(|p| p.name == "project") {
                            pairs.push(beside);
                        }
                    }
                }
                cases.extend(pairs.into_iter().map(|pairs| Case {
                    route: route.id,
                    path,
                    param: param.name,
                    pairs,
                }));
            }
        }
    }
    Ok(cases)
}

/// The times that the narrowing asks `ended_since` at, by the runs of the seed: one before every
/// start, and for each run that ended a time inside it, its end and a millisecond after its end,
/// and `at`, the time of the views, after every end. Each is written as a query writes a time, and
/// each comes once.
fn ended_since(views: &Views, at: Timestamp) -> Vec<String> {
    let milli = Duration::from_millis(1).unwrap_or(Duration::ZERO);
    let mut times: Vec<Timestamp> = Vec::new();
    let first = views.runs.iter().map(|view| view.run.started_at).min();
    if let Some(before) = first
        .and_then(|first| first.unix_millis().checked_sub(1))
        .and_then(|millis| Timestamp::from_unix_millis(millis).ok())
    {
        times.push(before);
    }
    for view in &views.runs {
        let Some(end) = &view.run.end else {
            continue;
        };
        let inside = end
            .at
            .since(view.run.started_at)
            .and_then(|lasted| Duration::from_millis(lasted.as_millis() / 2).ok())
            .and_then(|half| view.run.started_at.checked_add(half));
        times.extend(inside);
        times.push(end.at);
        times.extend(end.at.checked_add(milli));
    }
    times.push(at);
    let mut written: Vec<String> = Vec::new();
    for time in times {
        let time = text(&time);
        if !written.contains(&time) {
            written.push(time);
        }
    }
    written
}

/// The kinds that an id of the seed log left: each kind that a text that a store takes states
/// where a later such text under its id states another, so that a case narrowed by it sees the id
/// leave.
fn left_kinds(whole: &Whole) -> Vec<String> {
    let said: Vec<(String, Option<String>)> = super::stated_taken(&whole.seed.texts)
        .into_iter()
        .filter_map(|stated| {
            let stated = stated?;
            Some((
                stated.id.to_string(),
                stated.kind.map(|kind| kind.as_str().to_owned()),
            ))
        })
        .collect();
    said.iter()
        .enumerate()
        .filter(|(at, (id, kind))| {
            said[at + 1..]
                .iter()
                .any(|(later, other)| later == id && other != kind)
        })
        .filter_map(|(_, (_, kind))| kind.clone())
        .collect()
}

impl Check {
    /// Every list narrowed by every parameter of its route, each answer held to the seed log.
    pub(super) fn narrowing(&mut self, whole: &Whole) {
        let (cases, (views, tree)) =
            match cases(whole).and_then(|cases| Ok((cases, last_views(whole)?))) {
                Ok(read) => read,
                Err(why) => {
                    self.fail("the narrowing", why);
                    return;
                }
            };
        for case in cases {
            // A route of a resource that the server does not serve is held to `501 not_built` by
            // the refusals, and has no list to narrow.
            if !self.serves(case.route) {
                continue;
            }
            self.narrowed_by.insert((case.route, case.param));
            self.narrow(whole, views, &tree, case.route, case.path, &case.pairs);
        }
    }

    /// Asks one case of the narrowing and holds its answer to the seed log.
    fn narrow(
        &mut self,
        whole: &Whole,
        views: &Views,
        tree: &[Project],
        route: &'static str,
        path: &str,
        pairs: &Pairs,
    ) {
        let query: Vec<String> = pairs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let query = query.join("&");
        let marked = matches!(route, "accounts.list" | "nodes.list");
        let asked = read(route, pairs, tree);
        let place = format!("{route}, narrowed by {query}");
        if route == "events.live" {
            self.narrow_live(whole, &place, path, &query, &asked);
            return;
        }
        let target = if route == "events.list" {
            format!("{path}?limit=1000&{query}")
        } else {
            format!("{path}?{query}")
        };
        let Some((answer, _)) = self.get::<Value>(&place, &target) else {
            return;
        };
        let narrowed: Option<BTreeSet<String>> = answer["narrowed"].as_array().map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect()
        });
        let want_narrowed = asked
            .projects
            .as_ref()
            .map(|set| set.iter().map(ToString::to_string).collect::<BTreeSet<_>>());
        if narrowed != want_narrowed {
            self.fail(
                &place,
                format!(
                    "narrowed is {narrowed:?}, where it is the projects named with their subtrees, {want_narrowed:?}, or null where the request names none"
                ),
            );
        }
        if route == "cost.get" {
            self.narrow_cost(views, &place, &answer, &asked);
            return;
        }
        let (got, want) = if route == "events.list" {
            let got = ids(&answer, "/cursor");
            self.rising(&place, whole, 0, got.iter().map(String::as_str));
            (got, events(whole, &asked))
        } else {
            (
                ids(&answer, pointer(route)),
                listed(route, whole, views, &asked, tree),
            )
        };
        if got != want {
            self.fail(
                &place,
                format!(
                    "the list gives {} items, {got:?}, where the seed log gives {} for this narrowing, {want:?}: each parameter narrows as its sentence in the document says",
                    got.len(),
                    want.len()
                ),
            );
        }
        if marked && asked.projects.is_some() {
            self.marked(views, &place, route, &answer, &asked);
        }
        if rule_of(route, "next") == Some(Rule::Walked) {
            self.walk_narrowed(&place, path, &query, pointer(route), &want);
        }
    }

    /// Walks a narrowed list one item a page, with the narrowing given again with every page, and
    /// holds each page to its limit, one item, and the walk to `want`, what the seed log gives for
    /// the narrowing: each item once, in the order of the list. The walk ends at a page that holds
    /// more than its limit, where a `next` names a place that it read before, and after as many
    /// pages as the list has items, as the walk of a list that is not narrowed does.
    fn walk_narrowed(
        &mut self,
        place: &str,
        path: &str,
        query: &str,
        pointer: &str,
        want: &[String],
    ) {
        let place = format!("{place}, walked one item a page");
        let mut walked: Vec<String> = Vec::new();
        let mut next: Option<String> = None;
        let mut asked = BTreeSet::new();
        for _ in 0..=want.len() + 1 {
            let target = match &next {
                None => format!("{path}?{query}&limit=1"),
                Some(token) => format!("{path}?{query}&limit=1&next={token}"),
            };
            let Some((page, _)) = self.get::<Value>(&place, &target) else {
                return;
            };
            let items = ids(&page, pointer);
            if items.len() > 1 {
                self.fail(
                    &place,
                    format!(
                        "a page asked with limit=1 holds {} items, {items:?}, where a page holds at most as many items as its limit",
                        items.len()
                    ),
                );
                return;
            }
            walked.extend(items);
            match page["next"].as_str() {
                Some(token) if !asked.insert(token.to_owned()) => {
                    self.fail(
                        &place,
                        format!(
                            "the pages come back to the token {token}, which the walk asked already: a page token names where the next page starts, after the page that gave it"
                        ),
                    );
                    return;
                }
                Some(token) => next = Some(token.to_owned()),
                None => break,
            }
        }
        if walked != want {
            self.fail(
                &place,
                format!(
                    "a walk of one item a page, with the narrowing given again with every page, gives {walked:?}, where the seed log gives {want:?} for this narrowing, each once and in the order of the list: a page asked with next is narrowed by the parameters given with it, and its token names where it starts in the order of the list"
                ),
            );
        }
    }

    /// A narrowed stream: its backlog after the first item is the narrowed list after it, and its
    /// `caught_up` names the set.
    fn narrow_live(&mut self, whole: &Whole, place: &str, path: &str, query: &str, asked: &Asked) {
        let Some(first) = whole.cursor(1) else {
            return;
        };
        let target = format!("{path}?after={first}&{query}");
        let Some(mut stream) = self.open(place, &target, &[]) else {
            return;
        };
        let frames = match stream.backlog(whole.items.len()) {
            Ok(frames) => frames,
            Err(why) => {
                self.fail(place, why);
                return;
            }
        };
        let got: Vec<String> = frames
            .iter()
            .filter_map(|(frame, _)| match frame {
                Frame::Event(item) => Some(item.cursor().as_str().to_owned()),
                _ => None,
            })
            .collect();
        let from = whole.position_of(&first).unwrap_or(0);
        self.rising(place, whole, from, got.iter().map(String::as_str));
        let want: Vec<String> = events(whole, asked)
            .into_iter()
            .filter(|cursor| *cursor != first)
            .collect();
        if got != want {
            self.fail(
                place,
                format!(
                    "the narrowed backlog gives {got:?}, where the seed log gives {want:?}: the stream admits each event as the list does"
                ),
            );
        }
        let narrowed = frames.iter().find_map(|(frame, _)| match frame {
            Frame::CaughtUp(caught_up) => Some(
                caught_up
                    .narrowed
                    .as_ref()
                    .map(|set| set.iter().map(ToString::to_string).collect::<BTreeSet<_>>()),
            ),
            _ => None,
        });
        let want = asked
            .projects
            .as_ref()
            .map(|set| set.iter().map(ToString::to_string).collect::<BTreeSet<_>>());
        if narrowed != Some(want.clone()) {
            self.fail(
                place,
                format!(
                    "caught_up names the set {narrowed:?}, where it names {want:?}, the projects of the request with their subtrees at its cursor"
                ),
            );
        }
        self.listen(place, &mut stream);
    }

    /// The marks of a list that a project marks: each node counts its live sessions of the set,
    /// and each account has its share of the day.
    fn marked(&mut self, views: &Views, place: &str, route: &str, answer: &Value, asked: &Asked) {
        let Some(set) = &asked.projects else {
            return;
        };
        let items = answer["items"].as_array().cloned().unwrap_or_default();
        for (item, at) in items.iter().zip(0..) {
            if route == "accounts.list" {
                if item["narrowed_today"].is_null() {
                    self.fail(
                        place,
                        format!("the account {at} has no narrowed_today, where a request that names projects marks the share of each"),
                    );
                }
                continue;
            }
            let node = item["node"].as_str().unwrap_or_default();
            let live = views
                .sessions
                .iter()
                .filter(|view| {
                    view.session.end.is_none()
                        && node_of(view) == node
                        && set.contains(&view.project)
                })
                .count();
            if item["narrowed_sessions"].as_u64() != u64::try_from(live).ok() {
                self.fail(
                    place,
                    format!(
                        "the node {node} has narrowed_sessions {}, where it has {live} live sessions of the projects named",
                        item["narrowed_sessions"]
                    ),
                );
            }
        }
    }

    /// A narrowed table of cost: the rows and the total that `cost::table` makes of the seed's
    /// cost lines, which is the sum of the contract.
    fn narrow_cost(&mut self, views: &Views, place: &str, answer: &Value, asked: &Asked) {
        let query = CostQuery {
            project: None,
            run: asked.values.get("run").and_then(|run| run.parse().ok()),
            by: asked.by.clone(),
            from: asked.from.clone(),
            to: asked.to.clone(),
        };
        let projects: Option<Vec<ProjectId>> = asked
            .projects
            .as_ref()
            .map(|set| set.iter().copied().collect());
        let Ok((rows, total)) = cost::table(&views.cost_lines, &query, projects.as_deref()) else {
            self.fail(place, "the seed's cost lines do not sum");
            return;
        };
        let want_rows = serde_json::to_value(&rows).unwrap_or_default();
        let want_total = serde_json::to_value(&total).unwrap_or_default();
        if answer["rows"] != want_rows || answer["total"] != want_total {
            self.fail(
                place,
                format!(
                    "the table is {} with the total {}, where the cost lines of the seed sum to {want_rows} with {want_total}: a server sums by cost::table",
                    answer["rows"], answer["total"]
                ),
            );
        }
    }
}

/// Where the id of an item of a list of `route` stands in the item, as a pointer of JSON.
fn pointer(route: &str) -> &'static str {
    match route {
        "projects.list" => "/project/id",
        "runs.list" => "/run/id",
        "agents.list" => "/agent/id",
        "sessions.list" => "/session/id",
        "placements.list" => "/event",
        "router.sessions" => "/session",
        "findings.list" => "/event",
        "tasks.list" => "/task/id",
        "inbox.list" => "/item",
        "inbox.rules" => "/rule",
        "accounts.list" => "/reference",
        _ => "/node",
    }
}

/// What the pairs of a case of `route` narrow by, read with the tree of the seed.
pub(super) fn read(route: &'static str, pairs: &Pairs, tree: &[Project]) -> Asked {
    let mut asked = Asked {
        route,
        installation: true,
        ..Asked::default()
    };
    for (name, value) in pairs {
        asked.values.insert(name, value.clone());
        let value = value.clone();
        match *name {
            "project" => {
                let named: BTreeSet<ProjectId> =
                    value.split(',').filter_map(|id| id.parse().ok()).collect();
                asked.projects = ProjectSet(named.clone()).expand(tree).ok();
                asked.named = Some(named);
            }
            "installation" => asked.installation = value == "true",
            "by" => {
                asked.by = value
                    .split(',')
                    .filter_map(|key| serde_json::from_value(Value::String(key.to_owned())).ok())
                    .collect();
            }
            "from" => asked.from = serde_json::from_value(Value::String(value)).ok(),
            "to" => asked.to = serde_json::from_value(Value::String(value)).ok(),
            _ => {}
        }
    }
    asked
}

/// The ids at `pointer` of each item of a page.
fn ids(answer: &Value, pointer: &str) -> Vec<String> {
    answer["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| match item.pointer(pointer) {
                    Some(Value::String(id)) => id.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The node of a session, by its placement.
fn node_of(view: &hive_api::contract::views::SessionView) -> String {
    match &*view.session.placement {
        PlacementFields::Observed { node, .. } | PlacementFields::Chosen { node, .. } => {
            node.to_string()
        }
    }
}

/// The rows of a list of the views, or of the findings of the seed log, each with its id, in the
/// order of the list.
fn rows<'a>(
    route: &str,
    whole: &Whole,
    views: &'a Views,
    tree: &'a [Project],
) -> Vec<(String, Row<'a>)> {
    let row = |project: Option<ProjectId>, fields: Vec<(&'static str, String)>| Row {
        project,
        tree,
        fields,
    };
    let last = whole.seed.views.checkpoints.last();
    let empty = super::super::serve::empty::empty_runs(
        &whole.seed.texts,
        &super::super::golden::taken(&whole.seed.texts),
        last.map_or(0, |last| last.after),
        views,
    );
    let empty = |run: &RunId| ("empty", empty.contains(run).to_string());
    match route {
        "projects.list" => views
            .projects
            .iter()
            .map(|view| {
                let id = view.project.id;
                (id.to_string(), row(Some(id), Vec::new()))
            })
            .collect(),
        "runs.list" => views
            .runs
            .iter()
            .map(|view| {
                let mut fields = vec![
                    ("ended", view.run.end.is_some().to_string()),
                    ("name", text(&view.run.name)),
                    empty(&view.run.id),
                ];
                if let Some(end) = &view.run.end {
                    fields.push(("ended_since", text(&end.at)));
                }
                (view.run.id.to_string(), row(Some(view.run.project), fields))
            })
            .collect(),
        "agents.list" => views
            .agents
            .iter()
            .map(|view| {
                let fields = vec![
                    ("run", view.agent.run.to_string()),
                    ("name", text(&view.agent.name)),
                    empty(&view.agent.run),
                ];
                (view.agent.id.to_string(), row(Some(view.project), fields))
            })
            .collect(),
        "sessions.list" => views
            .sessions
            .iter()
            .map(|view| {
                let fields = vec![
                    ("run", view.run.to_string()),
                    ("agent", view.session.agent.to_string()),
                    ("node", node_of(view)),
                    ("state", text(&view.state)),
                    ("needs_you", view.needs_you().to_string()),
                    empty(&view.run),
                ];
                (view.session.id.to_string(), row(Some(view.project), fields))
            })
            .collect(),
        "placements.list" => views
            .placements
            .iter()
            .map(|view| {
                let fields = vec![
                    ("run", view.run.to_string()),
                    ("session", view.session.to_string()),
                ];
                (view.event.to_string(), row(Some(view.project), fields))
            })
            .collect(),
        "router.sessions" => views
            .sessions
            .iter()
            .map(|view| {
                let fields = vec![("run", view.run.to_string())];
                (view.session.id.to_string(), row(Some(view.project), fields))
            })
            .collect(),
        "findings.list" => {
            let after = whole
                .seed
                .views
                .checkpoints
                .last()
                .map_or(0, |last| last.after);
            let taken = super::super::golden::taken(&whole.seed.texts);
            super::super::serve::findings(&whole.seed.texts, &taken, after, views)
                .into_iter()
                .map(|view| {
                    let fields = vec![("run", view.run.to_string())];
                    (view.event.to_string(), row(Some(view.project), fields))
                })
                .collect()
        }
        "tasks.list" => {
            let after = whole
                .seed
                .views
                .checkpoints
                .last()
                .map_or(0, |last| last.after);
            let taken = super::super::golden::taken(&whole.seed.texts);
            super::super::serve::tasks(&whole.seed.texts, &taken, after, views)
                .into_iter()
                .map(|(project, view)| {
                    let mut fields = vec![("run", view.task.run.to_string())];
                    fields.extend(view.task.owner.map(|agent| ("agent", agent.to_string())));
                    fields.extend(view.session.map(|session| ("session", session.to_string())));
                    (view.task.id.to_string(), row(Some(project), fields))
                })
                .collect()
        }
        "inbox.list" => super::super::serve::inbox::listed(super::seed_items(&whole.seed))
            .into_iter()
            .map(|view| {
                let fields = view
                    .run
                    .map(|run| ("run", run.to_string()))
                    .into_iter()
                    .collect();
                (view.item.to_string(), row(view.project, fields))
            })
            .collect(),
        // The mock holds no standing rule, and the seed log declares none.
        "inbox.rules" => Vec::new(),
        "accounts.list" => views
            .accounts
            .iter()
            .map(|view| (text(&view.reference), row(None, Vec::new())))
            .collect(),
        _ => views
            .nodes
            .iter()
            .map(|view| (view.node.to_string(), row(None, Vec::new())))
            .collect(),
    }
}

/// The ids of a list of the views that a narrowing gives, in the order of the list, each row kept
/// by the rules of [`NARROWS`].
fn listed(
    route: &str,
    whole: &Whole,
    views: &Views,
    asked: &Asked,
    tree: &[Project],
) -> Vec<String> {
    rows(route, whole, views, tree)
        .into_iter()
        .filter(|(_, row)| kept(asked, row))
        .map(|(id, _)| id)
        .collect()
}

/// The cursors of the items of the whole log that a narrowing admits, each event by the tree and
/// the projects of the runs as they stand at its own position.
fn events(whole: &Whole, asked: &Asked) -> Vec<String> {
    whole
        .items
        .iter()
        .zip(&whole.positions)
        .filter(|(_, position)| admitted(whole, asked, **position))
        .map(|(item, _)| item.cursor().as_str().to_owned())
        .collect()
}

/// Whether the narrowing of a case admits the text at `position` of the seed log, from 1, as the
/// check reads the seed by itself: by what the text states, and by the tree and the projects of
/// the runs as they stand at that position. It judges every text that an id held, the earlier ones
/// for a `left`.
pub(super) fn admitted(whole: &Whole, asked: &Asked, position: usize) -> bool {
    let Some(stated) = whole
        .seed
        .texts
        .get(position.wrapping_sub(1))
        .and_then(|text| stated(text))
    else {
        return false;
    };
    let at = u32::try_from(position).unwrap_or(u32::MAX);
    let standing = &whole.seed.standing(at).views;
    let tree: Vec<Project> = standing
        .projects
        .iter()
        .map(|view| view.project.clone())
        .collect();
    let project = stated.run.and_then(|run| {
        standing
            .runs
            .iter()
            .find(|view| view.run.id == run)
            .map(|view| view.run.project)
    });
    let fields = [
        ("run", stated.run.map(|id| id.to_string())),
        ("agent", stated.agent.map(|id| id.to_string())),
        ("session", stated.session.map(|id| id.to_string())),
        (
            "kind",
            stated.kind.as_ref().map(|kind| kind.as_str().to_owned()),
        ),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value?)))
    .collect();
    kept(
        asked,
        &Row {
            project,
            tree: &tree,
            fields,
        },
    )
}

#[cfg(test)]
mod tests {
    use hive_api::contract::routes::ROUTES;

    use super::{NARROWS, rule_of};

    #[test]
    fn every_parameter_of_every_route_has_a_rule_in_the_table_and_the_table_no_other() {
        for route in ROUTES {
            for param in route.query.params {
                assert!(
                    rule_of(route.id, param.name).is_some(),
                    "{} takes the parameter {}, which has no rule in NARROWS of check/narrowing.rs: the table says which rows each parameter of each route leaves, and the check makes what a narrowing gives of the seed log by it alone",
                    route.id,
                    param.name
                );
            }
        }
        for (route, param, rule) in NARROWS {
            assert!(
                ROUTES.iter().any(|of| of.id == *route
                    && of.query.params.iter().any(|taken| taken.name == *param)),
                "NARROWS of check/narrowing.rs has the rule {rule:?} for {route} and {param}, which no route of ROUTES takes"
            );
            assert_eq!(
                NARROWS
                    .iter()
                    .filter(|(of, name, _)| of == route && name == param)
                    .count(),
                1,
                "NARROWS of check/narrowing.rs has more than one rule for {route} and {param}"
            );
        }
    }
}
