//! What the cockpit asks the API, and what it keeps of the answers.
//!
//! The cockpit reads the same API as every other surface, and only through it. The first screen
//! takes these answers, in this order. Each route that takes `project` but `projects.list` is
//! narrowed to the chosen projects with `project=<id>,<id>` where the person chose any, as its last
//! parameter; `installation.get`, `runs.tree` and `agents.uses` take no parameter. None of them
//! asks for a parameter that the contract does not have:
//!
//! | Figures | Route |
//! |---|---|
//! | the zone, the node, what the sanitizer cannot do, and how many events are not known | `installation.get`, with the lists |
//! | the head | `nodes.list`, and `projects.list` asked whole, since the picker names every project |
//! | needs you | `sessions.list?needs_you=true`, and `inbox.list` where it is served ([`inbox`]) |
//! | the live runs | `runs.list?ended=false&empty=false` |
//! | the runs that ended today | `runs.list?ended=true&ended_since=<the start of today>&limit=50&empty=false` |
//! | each run's tree | `runs.tree`, for every run of the screen that is live or open |
//! | limits | `accounts.list` |
//! | today | `cost.get?from=<today>&to=<today>&by=tier` |
//! | a card's details | `agents.uses`, while the card is open |
//!
//! A load asks only what is stale ([`Stale`]): the live stream marks what an event changed, and a
//! load asks the lists again and the trees of the runs that the events named. How far an answer came on its
//! way to its session changes with no event, so the cockpit asks the inbox alone again while that may change
//! ([`Inbox::reads_again_in`]). The loader keeps the
//! last answers and merges the new ones into them, so every load gives a whole [`Loaded`].
//!
//! A list is read from its first page, which holds a hundred items: the cockpit shows no more live
//! runs, needs-you items, accounts or nodes than that, and says where a list has more ([`More`]).
//! Of the runs that ended, it reads those that ended from the start of today in the zone of the
//! installation on (`ended_since`), one page of the [`ENDED_MOST`] newest by their trigger, so
//! that the page holds every run that ended today; where more than that ended today, the page was
//! cut, the runs that ended today behind it are not read, and the page says that more ended today
//! than it shows.
//!
//! Both lists of runs leave out the empty runs, in which nothing was asked, and the page says how many
//! they left out ([`More::empty`]). A daemon of a revision before the parameter is not asked it, and
//! gives them all.
//!
//! Each answer keeps its own cursor and time ([`Stamp`]): the lists, with the accounts and today
//! that come with them, those of their first answer, and each tree and the uses of a card their
//! own, since a tree or the uses can be asked alone, hours after the lists. A figure that runs to
//! now goes on from the time of the answer that gave it ([`crate::page`]), so a load of one tree
//! never moves a figure that another answer gave. The live stream starts after the cursor of the
//! oldest answer that the page holds ([`Loaded::cursor`]), so that an event between two answers is
//! seen again, and none is missed.

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::cost::CostTable;
use hive_api::contract::cursor::Cursor;
use hive_api::contract::inbox::{InboxItemView, ItemState, Went};
use hive_api::contract::live::EventItem;
use hive_api::contract::query::{Day, EMPTY_FROM, ProjectSet};
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{
    AccountPage, AccountView, Installation, NodePage, NodeView, One, ProjectPage, ProjectView,
    RunTree, RunView, SessionPage, SessionView, SiftedRuns, Uses,
};
use hive_core::event::ReadEvent;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use crate::page::zone::Zone;

/// The most runs that ended today that a load asks for.
pub const ENDED_MOST: u32 = 50;

/// Which lists of the API were not all read: the page that the cockpit read named a next one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct More {
    /// `nodes.list`.
    pub nodes: bool,
    /// `projects.list`.
    pub projects: bool,
    /// `sessions.list?needs_you=true`.
    pub needs_you: bool,
    /// `runs.list?ended=false`.
    pub live: bool,
    /// `runs.list?ended=true&ended_since=<the start of today>`: more runs ended today than the
    /// page that was read holds.
    pub ended: bool,
    /// `accounts.list`.
    pub accounts: bool,
    /// How many empty runs the two lists of runs left out of what was read, as they say it.
    pub empty: u64,
}

/// A way to ask the API for a whole answer. The binary asks the daemon through its client, and a
/// test asks the mock server through the same client, or answers from a table.
pub trait Api {
    /// The body of the `200` answer to `GET <target>`, where `target` is a path of the API with
    /// its query, or why there is none.
    fn get(&mut self, target: &str) -> Result<Vec<u8>, Asked>;
}

/// Why the API gave no answer that the cockpit can take. The cockpit keeps its last page and says
/// this in its head until an answer comes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    /// No daemon runs in this home: there is no `api.json`, or nothing listens at its port.
    NoDaemon,
    /// The `api.json` of the home is not this user's own, for this reason.
    NotOwn(String),
    /// The server at the port of `api.json` is not the daemon of this home: its answer does not
    /// carry the proof of `api.json`.
    NotTheDaemon {
        /// The port.
        port: u16,
    },
    /// The daemon refused, with this status and the title of its problem.
    Refused {
        /// The status.
        status: u16,
        /// The title of the problem of the answer.
        title: String,
    },
    /// The answer does not read as the contract says, or the connection broke.
    Broken(String),
}

/// What is stale, and so what the next load asks again.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Stale {
    /// Everything: at the start, after a `reset`, and after the narrowing changed.
    pub all: bool,
    /// The installation and the lists: nodes, projects, needs you, runs, accounts and today.
    pub lists: bool,
    /// The inbox, which is asked with the lists too.
    pub inbox: bool,
    /// The trees of these runs.
    pub runs: BTreeSet<RunId>,
    /// The uses of this agent, whose card is open.
    pub uses: Option<AgentId>,
}

impl Stale {
    /// Everything.
    pub fn all() -> Self {
        Self {
            all: true,
            ..Self::default()
        }
    }

    /// Whether nothing is stale.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the inbox is stale and nothing else.
    pub fn is_inbox_alone(&self) -> bool {
        let inbox = Self {
            inbox: true,
            ..Self::default()
        };
        *self == inbox
    }

    /// Marks what an item of the live stream changed: the lists, and the tree of the run that the
    /// event names. A `left` and an unread event mark the lists alone.
    pub fn mark(&mut self, item: &EventItem) {
        self.lists = true;
        if let EventItem::Read { event, .. } = item
            && let Ok(ReadEvent::Read(event)) = event.read()
            && let Some(run) = event.run
        {
            self.runs.insert(run);
        }
    }

    /// What is stale, which is then fresh.
    pub fn take(&mut self) -> Self {
        core::mem::take(self)
    }
}

/// The cursor and the time of an answer: the last event of the log that it reflects, and when the
/// daemon made it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stamp {
    /// The cursor.
    pub cursor: Cursor,
    /// The time.
    pub at: Timestamp,
}

/// What the API answered, as the page is made from it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Loaded {
    /// The cursor of the oldest answer that the page holds, of [`Loaded::lists`], a tree or the
    /// uses: the live stream starts after it.
    pub cursor: Cursor,
    /// The time of the newest answer that the page holds, as the daemon gave it: the answers of
    /// the last load, from which the cockpit counts the time since they came.
    pub at: Timestamp,
    /// The cursor and the time of the lists, with the accounts and today that come with them: of
    /// their first answer. A figure of the lists that runs to now goes on from this time.
    pub lists: Stamp,
    /// The installation: its node, its person and its zone.
    pub installation: Installation,
    /// Today, in the zone of the installation, at the time of the lists: the day of the page.
    pub day: Day,
    /// The nodes.
    pub nodes: Vec<NodeView>,
    /// The projects, with their paths.
    pub projects: Vec<ProjectView>,
    /// The chosen projects with their subtrees, as the answers name them, or `None` for all.
    pub narrowed: Option<Vec<ProjectId>>,
    /// The sessions that need the person, newest first.
    pub needs_you: Vec<SessionView>,
    /// The live runs.
    pub live: Vec<RunView>,
    /// The runs that ended today.
    pub ended_today: Vec<RunView>,
    /// The trees of the runs of the screen that are live or open, each as `runs.tree` answered it,
    /// with its own cursor and time.
    pub trees: BTreeMap<RunId, One<RunTree>>,
    /// The accounts, in their order.
    pub accounts: Vec<AccountView>,
    /// Today's cost by tier.
    pub today: CostTable,
    /// The uses of the agent whose card is open, as `agents.uses` answered them.
    pub uses: Option<(AgentId, One<Uses>)>,
    /// Which lists were not all read.
    pub more: More,
}

/// The target of a route with its parameters and the narrowing, as `/v1/runs?ended=false&project=<id>`.
/// The parameters come in the order given, and the narrowing last.
pub fn target(path: &str, params: &[(&str, &str)], narrowing: &ProjectSet) -> String {
    let mut target = path.to_owned();
    let mut pairs: Vec<String> = params
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if let Some(projects) = crate::narrow::query(narrowing) {
        pairs.push(format!("project={projects}"));
    }
    if !pairs.is_empty() {
        target.push('?');
        target.push_str(&pairs.join("&"));
    }
    target
}

/// Reads the answer to `GET <target>` as a type of the contract, or says that it does not read.
macro_rules! read {
    ($api:expr, $type:ty, $target:expr) => {{
        let target: &str = &$target;
        let body = $api.get(target)?;
        serde_json::from_slice::<$type>(&body).map_err(|why| {
            Asked::Broken(format!("the answer to GET {target} does not read: {why}"))
        })?
    }};
}

/// The lists of a load: what `nodes.list`, `projects.list`, `sessions.list` and `runs.list` give.
struct Lists {
    stamp: Stamp,
    day: Day,
    nodes: Vec<NodeView>,
    projects: Vec<ProjectView>,
    narrowed: Option<Vec<ProjectId>>,
    needs_you: Vec<SessionView>,
    live: Vec<RunView>,
    ended_today: Vec<RunView>,
    more: More,
}

/// Asks the lists, in the order of the table of the module.
fn lists(
    api: &mut dyn Api,
    narrowing: &ProjectSet,
    zone: &Zone,
    sifts: bool,
) -> Result<Lists, Asked> {
    // A daemon of a revision before the parameter refuses it, so it is asked for the whole list.
    let runs = |params: &[(&str, &str)]| {
        let mut params = params.to_vec();
        if sifts {
            params.push(("empty", "false"));
        }
        target("/v1/runs", &params, narrowing)
    };
    let nodes = read!(api, NodePage, target("/v1/nodes", &[], narrowing));
    let stamp = Stamp {
        cursor: nodes.cursor.clone(),
        at: nodes.at,
    };
    // The picker of projects and the head name every project, so the tree is asked whole.
    let projects = read!(
        api,
        ProjectPage,
        target("/v1/projects", &[], &ProjectSet::default())
    );
    let needs = read!(
        api,
        SessionPage,
        target("/v1/sessions", &[("needs_you", "true")], narrowing)
    );
    let live = read!(api, SiftedRuns, runs(&[("ended", "false")]));
    // Today is the day of the lists in the zone of the installation, and the runs that ended
    // today are those that ended from its start on: the API gives exactly them, and no run that
    // ended before, however late it started.
    let day = zone.day(stamp.at);
    let since = zone.start_of_day(stamp.at).to_string();
    let most = ENDED_MOST.to_string();
    let ended = read!(
        api,
        SiftedRuns,
        runs(&[("ended", "true"), ("ended_since", &since), ("limit", &most)])
    );
    let left_out = [live.left_out, ended.left_out];
    let ended_today = ended.items;
    let more = More {
        nodes: nodes.next.is_some(),
        projects: projects.next.is_some(),
        needs_you: needs.next.is_some(),
        live: live.next.is_some(),
        ended: ended.next.is_some(),
        accounts: false,
        empty: left_out
            .into_iter()
            .flatten()
            .map(|count| count.get())
            .sum(),
    };
    Ok(Lists {
        stamp,
        day,
        more,
        nodes: nodes.items,
        projects: projects.items,
        narrowed: live.narrowed,
        needs_you: needs.items,
        live: live.items,
        ended_today,
    })
}

/// What the cockpit read of the inbox.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Inbox {
    /// The installation does not serve it, so it was not asked.
    #[default]
    NotServed,
    /// It was asked, and gave no answer that reads, for this reason.
    Unread(Asked),
    /// Its page.
    Read {
        /// The items, in the order of the inbox.
        items: Vec<Listed>,
        /// Whether the inbox has more than the page.
        more: bool,
    },
}

impl Inbox {
    /// In how many milliseconds after `now`, the time of the page, the inbox is read again by itself: the
    /// shortest wait of an answered item of it. `None` where no word of one may change, or it was not read.
    pub fn reads_again_in(&self, now: Timestamp) -> Option<u64> {
        let Self::Read { items, .. } = self else {
            return None;
        };
        items
            .iter()
            .filter_map(|item| item.reads_again_in(now))
            .min()
    }
}

/// The page of `inbox.list`, each item of it by itself.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct ListedPage {
    /// When it was read.
    pub at: Timestamp,
    /// The items, in the order of the inbox.
    pub items: Vec<Listed>,
    /// Where the next page begins, where the inbox has more.
    pub next: Option<Cursor>,
}

/// An item of the inbox, as far as this build reads it.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(untagged)]
pub enum Listed {
    /// The item.
    Item(Box<InboxItemView>),
    /// An item that a newer daemon gave and that this build does not read, as one of a kind that it
    /// does not know. It takes no other item from the list.
    Unread(UnreadItem),
}

/// How long after an answer its item is read again every [`SOON_MS`], in milliseconds, as the contract of
/// `Went` says.
const FRESH_MS: u64 = 30_000;

/// The wait between two reads of an item whose answer is no older than [`FRESH_MS`], in milliseconds.
const SOON_MS: u64 = 2_000;

/// The wait between two reads after that, for as long as the list gives the item, in milliseconds.
const LATER_MS: u64 = 10_000;

impl Listed {
    /// In how many milliseconds an answered item is read again, while the word for how far its answer came may
    /// change. Of one that this build does not read, neither that word nor the time of the answer is known.
    fn reads_again_in(&self, now: Timestamp) -> Option<u64> {
        let answer = match self {
            Self::Item(item) if item.state == ItemState::Answered => item.answer.as_ref()?,
            Self::Unread(item) if item.state == ItemState::Answered => return Some(LATER_MS),
            Self::Item(_) | Self::Unread(_) => return None,
        };
        let may_change = answer.went.as_ref().is_some_and(Went::may_change);
        let age = now.since(answer.at).map_or(0, |age| age.as_millis());
        may_change.then_some(if age < FRESH_MS { SOON_MS } else { LATER_MS })
    }
}

/// What every item says of itself, whatever its kind.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct UnreadItem {
    /// The item.
    pub item: NeedsYouId,
    /// Its number.
    pub number: u32,
    /// Its kind, as it came.
    #[serde(default)]
    pub kind: Value,
    /// When it was raised.
    pub raised_at: Timestamp,
    /// Its project, where it has one.
    pub project: Option<ProjectId>,
    /// Its run, where it has one.
    pub run: Option<RunId>,
    /// The agent that raised it, where one did.
    pub agent: Option<AgentId>,
    /// The session that raised it, where one did.
    pub session: Option<SessionId>,
    /// Where it stands.
    pub state: ItemState,
    /// Until when it is put aside, where it is.
    pub aside_until: Option<Timestamp>,
}

impl UnreadItem {
    /// The word for its kind, where it gives one.
    pub fn kind(&self) -> Option<&str> {
        self.kind.get("kind")?.as_str()
    }
}

/// Asks the inbox, narrowed as the load that gave `loaded`, where that load asked the lists, as the
/// items change with them, or where the inbox itself is stale. `None` where neither is so, so that the
/// inbox read before stands. It is asked after the lists, and an answer that does not come fails no load:
/// the cockpit shows the rest, says so, and asks again.
pub fn inbox(
    api: &mut dyn Api,
    narrowing: &ProjectSet,
    stale: &Stale,
    loaded: &Loaded,
) -> Option<Inbox> {
    if !stale.all && !stale.lists && !stale.inbox {
        return None;
    }
    if !loaded.installation.serves.contains(&Resource::Inbox) {
        return Some(Inbox::NotServed);
    }
    let mut read = || -> Result<ListedPage, Asked> {
        Ok(read!(api, ListedPage, target("/v1/inbox", &[], narrowing)))
    };
    Some(match read() {
        Ok(page) => Inbox::Read {
            more: page.next.is_some(),
            items: page.items,
        },
        Err(asked) => Inbox::Unread(asked),
    })
}

/// Asks what is stale, and merges the answers into `before`, or makes the whole of it where there
/// is none or everything is stale. The order is fixed, as the table of the module gives it: the
/// installation, the lists, the trees, the accounts and today, then the uses, so a test of the
/// loader holds the targets in order.
///
/// The lists are asked where they are stale, and the installation with them, since it says what the
/// sanitizer cannot do now and how many events of the log are not known. The trees asked are those of the stale runs that the
/// page holds and of the live runs whose tree is not kept; where everything is stale, those of
/// every live run and of every run that ended today whose tree was kept, as a run that the person
/// opened. A tree of a run that left the page is dropped. The uses are kept where they are not
/// asked, but for a load of everything.
pub fn load(
    api: &mut dyn Api,
    narrowing: &ProjectSet,
    stale: &Stale,
    before: Option<&Loaded>,
) -> Result<Loaded, Asked> {
    let kept = before.filter(|_| !stale.all);
    let installation = match kept {
        Some(kept) if !stale.lists => kept.installation.clone(),
        _ => read!(api, Installation, "/v1/installation"),
    };
    let zone = Zone::or_utc(&installation.zone);
    let lists = match kept {
        Some(kept) if !stale.lists => Lists {
            stamp: kept.lists.clone(),
            day: kept.day.clone(),
            nodes: kept.nodes.clone(),
            projects: kept.projects.clone(),
            narrowed: kept.narrowed.clone(),
            needs_you: kept.needs_you.clone(),
            live: kept.live.clone(),
            ended_today: kept.ended_today.clone(),
            more: kept.more,
        },
        _ => {
            let sifts = installation.api.revision >= EMPTY_FROM;
            lists(api, narrowing, &zone, sifts)?
        }
    };
    let mut more = lists.more;

    let mut trees: BTreeMap<RunId, One<RunTree>> = BTreeMap::new();
    let kept_trees = kept.map(|kept| &kept.trees);
    let was_kept = |run: &RunId| kept_trees.is_some_and(|trees| trees.contains_key(run));
    let before_trees = before.map(|before| &before.trees);
    let on_page = lists
        .live
        .iter()
        .map(|view| (view.run.id, true))
        .chain(lists.ended_today.iter().map(|view| (view.run.id, false)));
    for (run, live) in on_page {
        let ask = if kept.is_some() {
            stale.runs.contains(&run) || (live && !was_kept(&run))
        } else {
            live || stale.runs.contains(&run)
                || before_trees.is_some_and(|trees| trees.contains_key(&run))
        };
        if ask {
            let one = read!(api, One<RunTree>, format!("/v1/runs/{run}/tree"));
            trees.insert(run, one);
        } else if let Some(tree) = kept_trees.and_then(|trees| trees.get(&run)) {
            trees.insert(run, tree.clone());
        }
    }

    let (accounts, today) = match kept {
        Some(kept) if !stale.lists => (kept.accounts.clone(), kept.today.clone()),
        _ => {
            let accounts = read!(api, AccountPage, target("/v1/accounts", &[], narrowing));
            let day = lists.day.as_str();
            let today = read!(
                api,
                CostTable,
                target(
                    "/v1/cost",
                    &[("from", day), ("to", day), ("by", "tier")],
                    narrowing
                )
            );
            more.accounts = accounts.next.is_some();
            (accounts.items, today)
        }
    };

    let uses = match stale.uses {
        Some(agent) => Some((
            agent,
            read!(api, One<Uses>, format!("/v1/agents/{agent}/uses")),
        )),
        None => kept.and_then(|kept| kept.uses.clone()),
    };

    // The oldest answer that the page holds, the first of them where two are as old, and the
    // newest.
    let held = core::iter::once((&lists.stamp.cursor, lists.stamp.at))
        .chain(trees.values().map(|one| (&one.cursor, one.at)))
        .chain(uses.iter().map(|(_, one)| (&one.cursor, one.at)));
    let cursor = held
        .clone()
        .min_by_key(|(_, at)| *at)
        .map_or_else(|| lists.stamp.cursor.clone(), |(cursor, _)| cursor.clone());
    let at = held.map(|(_, at)| at).max().unwrap_or(lists.stamp.at);
    Ok(Loaded {
        cursor,
        at,
        lists: lists.stamp,
        installation,
        day: lists.day,
        nodes: lists.nodes,
        projects: lists.projects,
        narrowed: lists.narrowed,
        needs_you: lists.needs_you,
        live: lists.live,
        ended_today: lists.ended_today,
        trees,
        accounts,
        today,
        uses,
        more,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::sample::{LISTS, Table, id, id_of};

    /// The routes of a first load of the sample, in order.
    fn first_routes(project: &str) -> Vec<String> {
        let narrowed = |path: &str, params: &str| {
            let mut target = path.to_owned();
            let mut pairs: Vec<String> = Vec::new();
            if !params.is_empty() {
                pairs.push(params.to_owned());
            }
            if !project.is_empty() {
                pairs.push(format!("project={project}"));
            }
            if !pairs.is_empty() {
                target.push('?');
                target.push_str(&pairs.join("&"));
            }
            target
        };
        vec![
            "/v1/installation".to_owned(),
            narrowed("/v1/nodes", ""),
            "/v1/projects".to_owned(),
            narrowed("/v1/sessions", "needs_you=true"),
            narrowed("/v1/runs", "ended=false&empty=false"),
            narrowed(
                "/v1/runs",
                "ended=true&ended_since=2030-01-04T00:00:00.000Z&limit=50&empty=false",
            ),
            format!("/v1/runs/{}/tree", id(930)),
            format!("/v1/runs/{}/tree", id(931)),
            narrowed("/v1/accounts", ""),
            narrowed("/v1/cost", "from=2030-01-04&to=2030-01-04&by=tier"),
        ]
    }

    #[test]
    fn the_first_load_asks_the_routes_of_the_table_in_order() {
        let mut table = Table::new();
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        assert_eq!(table.asked, first_routes(""));
        assert_eq!(
            loaded.cursor.as_str(),
            "m1.ab.7",
            "the cursor of the first answer"
        );
        assert_eq!(loaded.lists.cursor.as_str(), "m1.ab.7");
        assert_eq!(loaded.day.as_str(), "2030-01-04");
        let ended: Vec<RunId> = loaded.ended_today.iter().map(|view| view.run.id).collect();
        assert_eq!(
            ended,
            [id_of::<RunId>(932)],
            "the run of yesterday is not kept"
        );
        assert_eq!(
            loaded.trees.keys().copied().collect::<Vec<_>>(),
            [id_of::<RunId>(930), id_of(931)],
            "the trees of the live runs, and not of the closed run that ended"
        );
    }

    #[test]
    fn a_run_that_started_before_the_day_and_ended_in_it_is_read_beside_many_that_ended_before() {
        // Sixty runs that started yesterday and ended before midnight, and one that started the
        // day before and ended today: newest first by their trigger, the run of today stands
        // behind the first fifty, and a page of the list of every ended run holds none of today.
        let mut table = Table::new();
        let ended = table
            .answers
            .get_mut("/v1/runs?ended=true")
            .expect("the runs that ended");
        let like = ended["items"][1].clone();
        let made = |number: u16, name: &str, started: &str, end: &str| {
            let mut item = like.clone();
            item["run"]["id"] = serde_json::json!(id(number));
            item["run"]["name"] = serde_json::json!(name);
            item["run"]["started_at"] = serde_json::json!(started);
            item["run"]["end"]["at"] = serde_json::json!(end);
            item
        };
        let mut items: Vec<serde_json::Value> = (0..60u16)
            .rev()
            .map(|n| {
                let started = format!("2030-01-03T{:02}:{:02}:00.000Z", 12 + n / 10, n % 10);
                made(
                    2000 + n,
                    &format!("evening-{n}"),
                    &started,
                    "2030-01-03T23:59:59.999Z",
                )
            })
            .collect();
        items.push(made(
            1999,
            "long",
            "2030-01-02T08:00:00.000Z",
            "2030-01-04T00:00:00.000Z",
        ));
        ended["items"] = serde_json::Value::Array(items);
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        assert!(
            table.asked.iter().any(|target| target
                == "/v1/runs?ended=true&ended_since=2030-01-04T00:00:00.000Z&limit=50&empty=false"),
            "the list asks for the runs that ended since midnight: {:?}",
            table.asked
        );
        let ended: Vec<RunId> = loaded.ended_today.iter().map(|view| view.run.id).collect();
        assert_eq!(
            ended,
            [id_of::<RunId>(1999)],
            "the run that started two days before and ended at midnight is read, and no other"
        );
        assert!(!loaded.more.ended, "the list of today was read whole");
    }

    /// Both lists of runs leave out the empty runs, and the load holds how many. A daemon of a
    /// revision before the parameter is asked for the whole lists.
    #[test]
    fn a_load_leaves_out_the_empty_runs_and_keeps_how_many() {
        let runs = |table: &Table| -> Vec<bool> {
            let asked = table
                .asked
                .iter()
                .filter(|target| target.starts_with("/v1/runs?"));
            asked
                .map(|target| target.contains("&empty=false"))
                .collect()
        };
        let mut table = Table::new();
        for (list, left_out) in [("/v1/runs?ended=false", 12), ("/v1/runs?ended=true", 269)] {
            table.answers.get_mut(list).expect("a list of the sample")["left_out"] =
                serde_json::json!(left_out);
        }
        let load_of = |table: &mut Table| {
            load(table, &ProjectSet::default(), &Stale::all(), None).expect("the sample loads")
        };
        let loaded = load_of(&mut table);
        assert_eq!(loaded.more.empty, 281);
        assert_eq!(runs(&table), [true, true], "{:?}", table.asked);
        let mut older = Table::new();
        let installation = older
            .answers
            .get_mut("/v1/installation")
            .expect("the installation");
        installation["api"]["revision"] = serde_json::json!(EMPTY_FROM - 1);
        assert_eq!(load_of(&mut older).more.empty, 0);
        assert_eq!(runs(&older), [false, false], "{:?}", older.asked);
    }

    #[test]
    fn a_narrowed_load_adds_project_to_every_route_and_no_other_parameter() {
        let mut table = Table::new();
        let narrowing = ProjectSet([id_of::<ProjectId>(911), id_of(912)].into());
        load(&mut table, &narrowing, &Stale::all(), None).expect("the sample loads");
        let project = format!("{},{}", id(911), id(912));
        assert_eq!(table.asked, first_routes(&project));
        // Every route that takes a narrowing has it last, and no route has a parameter beyond
        // those of its query in the contract.
        let takes: &[(&str, &[&str])] = &[
            ("/v1/nodes", &["project"]),
            ("/v1/sessions", &["needs_you", "project"]),
            (
                "/v1/runs",
                &["ended", "ended_since", "limit", "empty", "project"],
            ),
            ("/v1/accounts", &["project"]),
            ("/v1/cost", &["from", "to", "by", "project"]),
        ];
        for target in &table.asked {
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let names: Vec<&str> = query
                .split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| pair.split('=').next().unwrap_or(pair))
                .collect();
            match takes.iter().find(|(route, _)| *route == path) {
                Some((_, allowed)) => {
                    assert_eq!(names.last(), Some(&"project"), "{target} ends with project");
                    assert!(
                        names.iter().all(|name| allowed.contains(name)),
                        "{target} asks only what its route takes"
                    );
                }
                None => assert!(names.is_empty(), "{target} takes no parameter"),
            }
        }
    }

    #[test]
    fn a_load_of_one_stale_run_asks_the_lists_and_that_tree_only() {
        let mut table = Table::new();
        table
            .answers
            .get_mut("/v1/runs?ended=false")
            .expect("the live runs")["left_out"] = serde_json::json!(12);
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        table.asked.clear();
        let stale = Stale {
            lists: true,
            runs: [id_of(930)].into(),
            ..Stale::default()
        };
        let again = load(&mut table, &ProjectSet::default(), &stale, Some(&first))
            .expect("the sample loads again");
        let mut want = first_routes("");
        want.retain(|target| !target.ends_with(&format!("{}/tree", id(931))));
        assert_eq!(
            table.asked, want,
            "the installation, the lists and the tree of export, and nothing else"
        );
        assert_eq!(again.trees, first.trees, "the tree of ep-9 is kept");

        // Opening the run that ended asks its tree alone, and keeps the rest.
        table.asked.clear();
        let opened = Stale {
            runs: [id_of(932)].into(),
            ..Stale::default()
        };
        let open = load(&mut table, &ProjectSet::default(), &opened, Some(&again))
            .expect("the tree of nightly loads");
        assert_eq!(table.asked, [format!("/v1/runs/{}/tree", id(932))]);
        assert_eq!(open.trees.len(), 3);
        assert_eq!(open.live, again.live);
        assert_eq!(open.more.empty, 12, "how many empty runs were left out");

        // The uses of an open card are asked after everything else.
        table.asked.clear();
        let uses = Stale {
            lists: true,
            uses: Some(id_of(944)),
            ..Stale::default()
        };
        let used =
            load(&mut table, &ProjectSet::default(), &uses, Some(&open)).expect("the uses load");
        assert_eq!(
            table.asked.last(),
            Some(&format!("/v1/agents/{}/uses", id(944)))
        );
        assert_eq!(
            used.trees.len(),
            3,
            "the opened tree is kept with the lists asked again"
        );
        assert_eq!(
            used.uses
                .as_ref()
                .map(|(agent, uses)| (*agent, uses.item.tools.len())),
            Some((id_of(944), 2))
        );
    }

    /// The sanitizer closes and opens while the cockpit is open, and the page says it with the next load of
    /// the lists. A load of a tree alone keeps what was said.
    #[test]
    fn what_the_sanitizer_cannot_do_is_asked_with_the_lists() {
        let mut table = Table::new();
        let said = |loaded: &Loaded| {
            let closed = loaded.installation.sanitizer.as_ref()?.closed.as_ref()?;
            Some(closed.why.clone())
        };
        let shuts = |table: &mut Table, state: serde_json::Value| {
            let answer = table.answers.get_mut("/v1/installation");
            answer.expect("the installation")["sanitizer"] = state;
        };
        let lists = Stale {
            lists: true,
            ..Stale::default()
        };
        let tree = Stale {
            runs: [id_of(932)].into(),
            ..Stale::default()
        };
        let again = |table: &mut Table, stale: &Stale, before: Option<&Loaded>| {
            load(table, &ProjectSet::default(), stale, before).expect("the sample loads")
        };
        let open = again(&mut table, &Stale::all(), None);
        assert_eq!(said(&open), None);
        let why = "the key is out of reach";
        let state =
            serde_json::json!({"closed": {"since": "2030-01-04T09:48:00.000Z", "why": why}});
        shuts(&mut table, state);
        assert_eq!(said(&again(&mut table, &tree, Some(&open))), None);
        let shut = again(&mut table, &lists, Some(&open));
        assert_eq!(said(&shut).as_deref(), Some(why));
        shuts(&mut table, serde_json::Value::Null);
        assert_eq!(said(&again(&mut table, &lists, Some(&shut))), None);
    }

    /// So is how many events of the log are not known: a page that stays open says it once some are, and says nothing
    /// more once each is known.
    #[test]
    fn how_many_events_are_not_known_is_asked_with_the_lists() {
        let mut table = Table::new();
        let lists = Stale {
            lists: true,
            ..Stale::default()
        };
        let mut before = None;
        for unknown in [None, Some(3), Some(1), None] {
            let answer = table.answers.get_mut("/v1/installation");
            let installation = answer.expect("the installation").as_object_mut();
            let installation = installation.expect("a view is an object");
            match unknown {
                Some(events) => installation.insert("unknown_events".to_owned(), events.into()),
                None => installation.remove("unknown_events"),
            };
            let stale = before.as_ref().map_or_else(Stale::all, |_| lists.clone());
            let loaded = load(&mut table, &ProjectSet::default(), &stale, before.as_ref())
                .expect("the sample loads");
            let said = crate::page::Page::of(&loaded, loaded.at, &Zone::or_utc("UTC")).lost;
            assert_eq!(
                said,
                (unknown.and_then(std::num::NonZeroU32::new)).map(crate::page::words::lost)
            );
            before = Some(loaded);
        }
    }

    #[test]
    fn each_answer_keeps_its_time_and_the_stream_starts_after_the_oldest() {
        let mut table = Table::new();
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        let ten: Timestamp = "2030-01-04T10:00:00.000Z".parse().expect("a time");
        assert_eq!((first.cursor.as_str(), first.at), ("m1.ab.7", ten));

        // An hour on, the person opens the run that ended today: its tree alone is asked.
        let nightly = format!("/v1/runs/{}/tree", id(932));
        table.answered_at(&[&nightly], "2030-01-04T11:00:00.000Z", "m1.ab.9");
        let opened = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            },
            Some(&first),
        )
        .expect("the tree loads");
        let eleven: Timestamp = "2030-01-04T11:00:00.000Z".parse().expect("a time");
        assert_eq!(opened.lists, first.lists, "the lists keep their time");
        assert_eq!(
            opened.day, first.day,
            "the day of the page is the day of the lists"
        );
        let times: Vec<Timestamp> = opened.trees.values().map(|one| one.at).collect();
        assert_eq!(times, [ten, ten, eleven], "each tree keeps its own time");
        assert_eq!(opened.at, eleven, "the newest answer");
        assert_eq!(
            opened.cursor.as_str(),
            "m1.ab.7",
            "the stream starts after the oldest answer, so that no event since the lists is passed over"
        );

        // The uses of a card, an hour later still.
        let uses = format!("/v1/agents/{}/uses", id(944));
        table.answered_at(&[&uses], "2030-01-04T12:00:00.000Z", "m1.ab.11");
        let used = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                uses: Some(id_of(944)),
                ..Stale::default()
            },
            Some(&opened),
        )
        .expect("the uses load");
        assert_eq!(
            used.uses.as_ref().map(|(_, one)| one.cursor.as_str()),
            Some("m1.ab.11")
        );
        assert_eq!(used.trees, opened.trees);
        assert_eq!(used.cursor.as_str(), "m1.ab.7");
        assert_eq!(used.at.to_string(), "2030-01-04T12:00:00.000Z");

        // The lists again, at 12:30: the trees of the live runs and of nightly are kept, and the
        // oldest of them is the oldest answer.
        table.answered_at(&LISTS, "2030-01-04T12:30:00.000Z", "m1.ab.12");
        let again = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                lists: true,
                ..Stale::default()
            },
            Some(&used),
        )
        .expect("the lists load");
        assert_eq!(again.lists.cursor.as_str(), "m1.ab.12");
        assert_eq!(again.trees, used.trees);
        assert_eq!(
            again.cursor.as_str(),
            "m1.ab.7",
            "the trees of 10:00 are the oldest"
        );

        // A load of everything holds no answer of before.
        let trees: Vec<String> = [930, 931, 932]
            .into_iter()
            .map(|run| format!("/v1/runs/{}/tree", id(run)))
            .collect();
        let trees: Vec<&str> = trees.iter().map(String::as_str).collect();
        table.answered_at(&trees, "2030-01-04T12:30:00.000Z", "m1.ab.12");
        let all = load(
            &mut table,
            &ProjectSet::default(),
            &Stale::all(),
            Some(&again),
        )
        .expect("everything loads");
        assert_eq!(
            all.uses, None,
            "the uses are asked again where a card is open"
        );
        assert_eq!(all.cursor.as_str(), "m1.ab.12");
    }

    #[test]
    fn a_list_whose_page_names_a_next_one_is_marked_as_not_all_read() {
        let first = load(
            &mut Table::new(),
            &ProjectSet::default(),
            &Stale::all(),
            None,
        )
        .expect("the sample loads");
        assert_eq!(
            first.more,
            More::default(),
            "the sample reads every list whole"
        );
        /// Whether a list is marked as having more.
        type Marked = fn(&More) -> bool;
        let marks: [(&str, Marked); 6] = [
            ("/v1/nodes", |more| more.nodes),
            ("/v1/projects", |more| more.projects),
            ("/v1/sessions?needs_you=true", |more| more.needs_you),
            ("/v1/runs?ended=false", |more| more.live),
            ("/v1/runs?ended=true", |more| more.ended),
            ("/v1/accounts", |more| more.accounts),
        ];
        for (list, marked) in marks {
            let mut table = Table::new();
            table.answers.get_mut(list).expect("a list of the sample")["next"] =
                serde_json::json!("p2");
            let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
                .expect("the sample loads");
            assert!(marked(&loaded.more), "{list} has more: {:?}", loaded.more);
            let others = marks
                .iter()
                .filter(|(other, _)| *other != list)
                .filter(|(_, mark)| mark(&loaded.more))
                .count();
            assert_eq!(others, 0, "{list} alone has more: {:?}", loaded.more);
            // A load of one tree keeps what the lists said.
            let opened = Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            };
            let open = load(&mut table, &ProjectSet::default(), &opened, Some(&loaded))
                .expect("the tree of nightly loads");
            assert_eq!(
                open.more, loaded.more,
                "{list}: a load of a tree keeps the marks"
            );
            // A load of the lists reads them again.
            table.answers.get_mut(list).expect("a list of the sample")["next"] =
                serde_json::Value::Null;
            let lists = Stale {
                lists: true,
                ..Stale::default()
            };
            let again = load(&mut table, &ProjectSet::default(), &lists, Some(&open))
                .expect("the lists load");
            assert_eq!(again.more, More::default(), "{list} is read whole again");
        }
    }

    #[test]
    fn a_load_that_gets_no_answer_says_why() {
        let mut table = Table::new();
        table.answers.remove("/v1/accounts");
        let failed = load(&mut table, &ProjectSet::default(), &Stale::all(), None);
        assert!(
            matches!(failed, Err(Asked::Refused { status: 404, .. })),
            "{failed:?}"
        );
        let mut table = Table::new();
        table
            .answers
            .insert("/v1/nodes".to_owned(), serde_json::json!({"items": "none"}));
        let broken = load(&mut table, &ProjectSet::default(), &Stale::all(), None);
        assert!(
            matches!(&broken, Err(Asked::Broken(why)) if why.contains("/v1/nodes")),
            "{broken:?}"
        );
    }
}
