//! The first screen as figures, before it is laid out: the head, what needs the person, the runs
//! as trees, the limits and today's cost.
//!
//! A page is made from what the API answered ([`Loaded`]) and the time it stands for, by pure
//! code, as the module doc of `hive_api::contract::views` maps each figure to its source. Two pages
//! made from the same answers at the same time are equal, so the cockpit draws only where the page
//! changed. The time of the page is the time of the newest answer and the time since it came
//! (`crate::cockpit`). A figure that runs to now (the duration of a live run or agent, the wait
//! of a session, a countdown of the cache, the time of the head) is made at that time, and a figure
//! that the API gave as a span goes on from the time of the answer that gave it: the duration and
//! the agent time of a run from the time of the lists, those of a card from the time of its tree.
//! So a page drawn right after a load shows the figures of the answers, as a snapshot does, and a
//! load of one tree or of the uses of a card never moves a figure that another answer gave.
//!
//! What needs the person are the items of the inbox where the installation serves it, and the
//! sessions that wait ([`needs`]).
//!
//! What phase 1 cannot show, and so the page leaves out: budgets (B36), the plan's row (B45), task progress (`RunView::tasks` is
//! null), the name of a workspace (B43), and the tier of an observed placement, for which the page
//! shows the model.

pub mod needs;
#[cfg(test)]
pub(crate) mod sample;
pub mod tree;
pub mod words;
pub mod zone;

use hive_api::contract::cost::{CostKey, CostTable};
use hive_api::contract::query::ProjectSet;
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{
    AccountView, AgentTime, AgentView, NodeState, One, RunTree, RunView, SecretsToRotate,
    SessionState, SessionView,
};
use hive_core::account::Share;
use hive_core::cost::TokenClass;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::placement::{AccountRef, PlacementFields, Tier};
use hive_core::spine::{AgentOutcome, AgentRole, Hosting, RunOutcome};
use hive_core::time::{Duration, Timestamp};

use crate::draw::layout::Kept;
use crate::load::{Inbox, Loaded, More};
use crate::narrow;
use crate::transcript::pages::Whose;
use crate::view::Selected;
pub use needs::{Need, NeedsRow, Number};
use tree::Branch;
use zone::Zone;

/// The first screen as figures.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    /// The time that the figures stand for.
    pub now: Timestamp,
    /// The line at the top.
    pub head: Head,
    /// What needs the person: the items of the inbox in its order, and the sessions that wait and
    /// that no item names ([`needs`]).
    pub needs_you: Vec<NeedsRow>,
    /// Whether the read of the inbox failed, so that an item may need the person that the page
    /// does not show.
    pub inbox_unread: bool,
    /// What the sanitizer cannot do now ([`words::sanitizer`]), a text for each thing, which stands above
    /// the items. It is empty while the sanitizer does all that it is for.
    pub sanitizer: Vec<String>,
    /// The secrets that the person has to rotate ([`words::rotate`]), which stand between the two, or `None`
    /// where there is none.
    pub rotate: Option<SecretsToRotate>,
    /// What is said of the events of the log that are not known ([`words::lost`]), which stands below the two, or
    /// `None` where each is known.
    pub lost: Option<String>,
    /// The runs: the live ones first, newest first, the quiet ones among them after those that
    /// run, then those that ended today.
    pub runs: Vec<RunBlock>,
    /// How many runs are live and not quiet.
    pub live: u32,
    /// How many runs are quiet: started by hand, every session of them ended, not yet closed.
    pub quiet: u32,
    /// Whether the installation gives the conversations of its sessions. Where it does not, no key
    /// opens one and none is named.
    pub conversations: bool,
    /// The accounts in their order, each with its windows.
    pub limits: Vec<LimitRow>,
    /// Today's cost.
    pub today: TodayRow,
    /// What the agent whose card is open used, a line for each tool, where it was loaded.
    pub uses: Option<(AgentId, Vec<String>)>,
    /// Which lists of the API were not all read, so that the page says there are more.
    pub more: More,
    /// The cuts of its columns of names, as the drawing made them for their widths, kept for the
    /// frames that follow. They are no figure of the page, and a page made from new answers takes
    /// those of the page before it ([`Kept`]).
    pub cuts: Kept,
}

/// The head: `HIVE  laptop, 2 nodes online, projects: all          Sun 6 Dec  10:00`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Head {
    /// The name of the node where `home` is true, or its id where it has no name.
    pub node: String,
    /// How many nodes are online.
    pub online: u32,
    /// `all`, or the paths of the projects that the person chose, as chosen and not expanded.
    pub projects: String,
    /// The time in the zone of the installation.
    pub time: String,
    /// The zone that the installation names, where it is no zone of the database and the times
    /// are written in UTC.
    pub zone: Option<String>,
}

/// The session that a key on a row acts on ([`Page::session_of`]), with the names that the page
/// gives it, by which a question tells it from another of the same name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Held {
    /// The session.
    pub session: SessionId,
    /// The name of its agent, or its id where the tree of its run does not name one.
    pub who: String,
    /// The path of its project and the name of its run: `<project path>/<run name>`.
    pub run_path: String,
    /// Its node, by its name or its id, where the installation has more than one.
    pub node: Option<String>,
}

/// A run and its tree.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunBlock {
    /// The run.
    pub run: RunId,
    /// Its row.
    pub row: RunRow,
    /// Its cards in the order of the tree. Empty for a run whose tree is not loaded.
    pub cards: Vec<CardRow>,
}

/// The row of a run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RunRow {
    /// Its name.
    pub name: String,
    /// The path of its project.
    pub project: String,
    /// From its trigger to its end, or to now.
    pub duration: String,
    /// The sum of its agents' durations.
    pub agent_time: String,
    /// Its cost, summed over the tree.
    pub cost: String,
    /// Its tasks, as `4/6`, where it has any.
    pub tasks: Option<String>,
    /// Where it stands.
    pub state: RunState,
    /// Where it stands, in words, with its times in the zone of the page ([`words::run_state_in`]).
    pub words: String,
}

/// Where a run stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunState {
    /// It runs and needs nobody.
    Running,
    /// This many of its sessions need the person.
    NeedsYou(u32),
    /// It was started by hand, and every session of it ended: quiet since the last of those ends,
    /// and it closes at `closes_at` unless a session goes on (`RunView::quiet_since` and
    /// `RunView::closes_at`).
    Quiet {
        /// The last end of its sessions.
        since: Timestamp,
        /// When it closes.
        closes_at: Timestamp,
    },
    /// It was started by hand and closed at this time, after it was quiet.
    Closed(Timestamp),
    /// It ended so.
    Ended(RunOutcome),
}

impl RunState {
    /// Where the run of `view` stands: how it ended, a run started by hand that closed with the
    /// time of its close; else how many of its sessions need the person; else quiet, where the
    /// view says when it went quiet and when it closes; else running.
    pub fn of(view: &RunView) -> Self {
        let quiet = view.quiet_since.zip(view.closes_at);
        match (&view.run.end, view.needs_you, quiet) {
            (Some(end), _, Some(_)) if end.outcome == RunOutcome::Closed => Self::Closed(end.at),
            (Some(end), _, _) => Self::Ended(end.outcome),
            (None, 0, Some((since, closes_at))) => Self::Quiet { since, closes_at },
            (None, 0, None) => Self::Running,
            (None, n, _) => Self::NeedsYou(n),
        }
    }

    /// Whether the run has ended, closed among them.
    pub fn ended(self) -> bool {
        matches!(self, Self::Ended(_) | Self::Closed(_))
    }
}

/// The row of a card: an agent of a run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CardRow {
    /// Where it stands in the tree.
    pub branch: Branch,
    /// Its current session where that has not ended, for a key that acts on it. `None` for an
    /// agent in its parent's session, before its first session, and where none is live.
    pub session: Option<SessionId>,
    /// Whose conversation is its own: its current session's, ended or not, or for an agent in its
    /// parent's session its own part of that session's. `None` before its first session.
    pub conversation: Option<Whose>,
    /// Its name.
    pub name: String,
    /// Its role.
    pub role: String,
    /// The tier of its current session, or the model where the placement was observed.
    pub tier: String,
    /// The name of the account of its current session.
    pub account: String,
    /// The node of its current session.
    pub node: String,
    /// The same node, by its name or its id, where the installation has more than one.
    pub on: Option<String>,
    /// `in-session` for a worker inside its parent's session, else the harness.
    pub harness: String,
    /// `g2`: how many sessions it had. Empty for an agent in its parent's session.
    pub generation: String,
    /// From its first session to its end, or to now.
    pub duration: String,
    /// `warm 38m` or `cold`, where its session has a clock of a cache; empty where it has none,
    /// or no session of its own. No clock says that no request of the session wrote a cache, not
    /// that none was read, so the cell says nothing of a cache rather than `no cache`.
    pub cache: String,
    /// `ctx 41%`, or empty where the window is not known.
    pub context: String,
    /// How many requests it made.
    pub requests: String,
    /// Its cost.
    pub cost: String,
    /// Its time in its three parts, for its details: `model 30m  tools 10m  waiting 18m`. Where the
    /// time of its tools is not known, `model 30m  tools not known  other 28m`: what is left is then
    /// neither tools nor waiting.
    pub split: String,
    /// Whether the time of its tools is not known, and so which tools it called neither, where none is
    /// listed.
    pub tools_unknown: bool,
    /// Its tokens by class, for its details: `input 1200  output 300  cache read 5000`.
    pub tokens: String,
    /// Where it stands.
    pub state: CardState,
}

/// Where an agent stands: its end, else the state of its current session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CardState {
    /// Its session starts.
    Starting,
    /// It works.
    Running,
    /// It is idle, for its workers or for nobody.
    Idle,
    /// It waits for the person, since this long: `WAITING 12m`.
    Waiting(String),
    /// Its context is being compacted.
    Compacting,
    /// Its session was lost.
    Lost,
    /// It has not ended, and its current session has: it waits for a session.
    /// [`words::NO_SESSION`].
    NoSession,
    /// It ended so.
    Ended(AgentOutcome),
    /// A state of a later revision of the API.
    Other,
}

impl CardState {
    /// Where the agent of `view` stands at `now`, in the tree of its run: how it ended; else
    /// `Waiting` where its current session needs the person, whatever the state of that session;
    /// else the state of that session, an ended one read as [`CardState::NoSession`]; and
    /// `Running` where it has no current session in the tree.
    pub fn of(view: &AgentView, tree: &RunTree, now: Timestamp) -> Self {
        let session = tree
            .sessions
            .iter()
            .find(|session| Some(session.session.id) == view.current);
        match (&view.agent.end, session) {
            (Some(end), _) => Self::Ended(end.outcome),
            (None, None) => Self::Running,
            (None, Some(session)) if session.needs_you() => {
                Self::Waiting(words::since(session.since, now))
            }
            (None, Some(session)) => match session.state {
                SessionState::Starting => Self::Starting,
                SessionState::Running => Self::Running,
                SessionState::Idle => Self::Idle,
                SessionState::Waiting => Self::Waiting(words::since(session.since, now)),
                SessionState::Compacting => Self::Compacting,
                SessionState::Lost => Self::Lost,
                SessionState::Ended => Self::NoSession,
                SessionState::Other => Self::Other,
            },
        }
    }
}

/// An account and its windows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LimitRow {
    /// The account's name, or its fingerprint where it is not listed.
    pub account: String,
    /// Each window of a limit, in the order of the API.
    pub windows: Vec<WindowCell>,
    /// Today's cost of the chosen projects on this account, where the page is narrowed: the
    /// limits stay whole, and the share of those projects is marked.
    pub narrowed_today: Option<String>,
}

/// One window of a limit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WindowCell {
    /// `5h`, `wk`, or the label that the harness reported.
    pub label: String,
    /// How much of it is used now.
    pub used: Share,
    /// [`words::FULL`] where the window is used up, or `out in 2h10m` where the rate of recent
    /// readings uses it up before its reset ([`words::runs_out`]). Empty where no rate is known,
    /// and where it reset.
    pub runs_out: Option<String>,
    /// `reset at 12:00` ([`words::reset_at`]), in the zone of the installation, where its reset
    /// time has passed by the time of the page. Its share is then none, as the contract says of
    /// `used_now`, with no rate and no time when it is used up, until a reading after the reset
    /// says more.
    pub reset: Option<String>,
}

/// Today's cost.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TodayRow {
    /// The total.
    pub money: String,
    /// Each tier with its share of the total in whole percents, largest first, the shares adding
    /// up to 100 where any money was spent. An observed placement has no tier, and its requests
    /// stand as `no tier`.
    pub tiers: Vec<(String, u32)>,
    /// Cache reads against every class of input, where any input was read.
    pub cache_hit: Option<String>,
    /// How many times a cache was written again after it went cold.
    pub cold_starts: u64,
    /// What the cold starts cost.
    pub cold_start_cost: String,
}

impl Page {
    /// The page of what the API answered, at `now`, with times in `zone`.
    ///
    /// A span that runs to now is the span of the answer that gave it advanced by the time from
    /// the time of that answer to `now`: the duration and the agent time of a live run from the
    /// time of the lists, the times of its live agents from the time of its tree.
    ///
    /// The inbox is taken as not served: what needs the person are the sessions that wait.
    pub fn of(loaded: &Loaded, now: Timestamp, zone: &Zone) -> Self {
        Self::with_inbox(loaded, &Inbox::NotServed, now, zone)
    }

    /// [`Page::of`], with what was read of the inbox.
    pub fn with_inbox(loaded: &Loaded, inbox: &Inbox, now: Timestamp, zone: &Zone) -> Self {
        let elapsed = now.since(loaded.lists.at).unwrap_or(Duration::ZERO);
        let names = Names { loaded };
        let block = |view: &RunView| {
            run_block(
                view,
                loaded.trees.get(&view.run.id),
                &names,
                now,
                elapsed,
                zone,
            )
        };
        let quiet = |view: &&RunView| matches!(RunState::of(view), RunState::Quiet { .. });
        let (quiet_runs, running): (Vec<&RunView>, Vec<&RunView>) =
            loaded.live.iter().partition(quiet);
        let runs: Vec<RunBlock> = running
            .iter()
            .chain(&quiet_runs)
            .copied()
            .chain(&loaded.ended_today)
            .map(block)
            .collect();
        let needs_you = needs::rows(inbox, &loaded.needs_you, &names, now, zone);
        let mut more = loaded.more;
        more.needs_you |= matches!(inbox, Inbox::Read { more: true, .. });
        Self {
            now,
            head: head(loaded, now, zone),
            needs_you,
            inbox_unread: matches!(inbox, Inbox::Unread(_)),
            sanitizer: (loaded.installation.sanitizer.as_ref())
                .map(|state| words::sanitizer(state, now))
                .unwrap_or_default(),
            rotate: (loaded.installation.sanitizer.as_ref()).and_then(|state| state.rotate.clone()),
            lost: loaded.installation.unknown_events.map(words::lost),
            runs,
            live: u32::try_from(running.len()).unwrap_or(u32::MAX),
            quiet: u32::try_from(quiet_runs.len()).unwrap_or(u32::MAX),
            conversations: loaded.installation.serves.contains(&Resource::Transcripts),
            limits: loaded
                .accounts
                .iter()
                .map(|view| limit_row(view, now, zone))
                .collect(),
            today: today_row(&loaded.today),
            more,
            cuts: Kept::default(),
            uses: loaded.uses.as_ref().map(|(agent, uses)| {
                let lines = uses
                    .item
                    .tools
                    .iter()
                    .map(|tool| {
                        format!(
                            "{}  {} calls  {} failed  {}",
                            tool.tool.as_str(),
                            tool.calls.get(),
                            tool.failures.get(),
                            words::span(tool.time)
                        )
                    })
                    .collect();
                (*agent, lines)
            }),
        }
    }

    /// The conversation that a key on the row `selected` opens, and the name of whose it is: that of a
    /// card, that of the first agent of a run, or that of the agent or the session of an item of NEEDS
    /// YOU. `None` for a row that has none, and for one that the page does not hold.
    pub fn conversation_of(&self, selected: &Selected) -> Option<(Whose, String)> {
        let of_card = |block: &RunBlock, card: &CardRow| {
            let run = format!("{}/{}", block.row.project, block.row.name);
            Some((card.conversation?, format!("{} of {run}", card.name)))
        };
        let block_of = |run: RunId| self.runs.iter().find(|block| block.run == run);
        let card_of = |run: RunId, agent: AgentId| {
            let block = block_of(run)?;
            let mut cards = block.cards.iter();
            of_card(block, cards.find(|card| card.branch.agent == agent)?)
        };
        match selected {
            Selected::Card(run, agent) => card_of(*run, *agent),
            Selected::Run(run) => {
                let block = block_of(*run)?;
                of_card(block, block.cards.first()?)
            }
            Selected::NeedsYou(need) => {
                let row = self.needs_you.iter().find(|row| row.need == *need)?;
                let of_agent =
                    (row.run.zip(row.agent)).and_then(|(run, agent)| card_of(run, agent));
                of_agent.or_else(|| {
                    let whose = Whose {
                        session: row.session?,
                        agent: None,
                    };
                    Some((whose, format!("{} of {}", row.who, row.run_path)))
                })
            }
        }
    }

    /// The session that a key on the row `selected` acts on, with the names that the page gives
    /// it: that of an item of NEEDS YOU, or the live one of a card. `None` for the row of a run,
    /// for an item and a card with no session, and for a row that the page does not hold.
    pub fn session_of(&self, selected: &Selected) -> Option<Held> {
        match selected {
            Selected::NeedsYou(need) => {
                let row = self.needs_you.iter().find(|row| row.need == *need)?;
                Some(Held {
                    session: row.session?,
                    who: row.who.clone(),
                    run_path: row.run_path.clone(),
                    node: row.on.clone(),
                })
            }
            Selected::Card(run, agent) => {
                let block = self.runs.iter().find(|block| block.run == *run)?;
                let card = block
                    .cards
                    .iter()
                    .find(|card| card.branch.agent == *agent)?;
                Some(Held {
                    session: card.session?,
                    who: card.name.clone(),
                    run_path: format!("{}/{}", block.row.project, block.row.name),
                    node: card.on.clone(),
                })
            }
            Selected::Run(_) => None,
        }
    }
}

/// The first eight characters of a fingerprint, which name an account that nobody listed.
fn short(fingerprint: &str) -> String {
    fingerprint.chars().take(8).collect()
}

/// The names that the answers give to ids.
struct Names<'a> {
    loaded: &'a Loaded,
}

impl Names<'_> {
    /// The name of an account, its fingerprint where it is known by that alone, or its id.
    fn account(&self, reference: &AccountRef) -> String {
        let listed = self
            .loaded
            .accounts
            .iter()
            .find(|view| &view.reference == reference)
            .and_then(|view| view.account.as_ref());
        match (listed, reference) {
            (Some(account), _) => account.name.as_str().to_owned(),
            (None, AccountRef::Fingerprint { fingerprint }) => short(fingerprint.as_str()),
            (None, AccountRef::Listed { account }) => account.to_string(),
        }
    }

    /// The name of a node, or nothing where no landscape named it.
    fn node(&self, node: NodeId) -> String {
        self.loaded
            .nodes
            .iter()
            .find(|view| view.node == node)
            .and_then(|view| view.name.as_ref())
            .map(|name| name.as_str().to_owned())
            .unwrap_or_default()
    }

    /// The node `node` by its name, or its id where it has none, and nothing where the installation
    /// has no other.
    fn on(&self, node: NodeId) -> Option<String> {
        let name = self.node(node);
        (self.loaded.nodes.len() > 1).then(|| {
            if name.is_empty() {
                node.to_string()
            } else {
                name
            }
        })
    }

    /// The path of a project, or its id where the list does not hold it.
    fn project(&self, project: ProjectId) -> String {
        self.loaded
            .projects
            .iter()
            .find(|view| view.project.id == project)
            .map_or_else(|| project.to_string(), |view| view.path.clone())
    }

    /// The run of the page with this id.
    fn run(&self, run: RunId) -> Option<&RunView> {
        self.loaded
            .live
            .iter()
            .chain(&self.loaded.ended_today)
            .find(|view| view.run.id == run)
    }

    /// A session that a loaded answer holds: one that waits, or one of a loaded tree.
    fn session(&self, session: SessionId) -> Option<&SessionView> {
        let trees = self.loaded.trees.values();
        self.loaded
            .needs_you
            .iter()
            .chain(trees.flat_map(|tree| &tree.item.sessions))
            .find(|view| view.session.id == session)
    }

    /// The agent of a loaded tree with this id.
    fn agent(&self, run: RunId, agent: AgentId) -> Option<&AgentView> {
        self.loaded
            .trees
            .get(&run)?
            .item
            .agents
            .iter()
            .find(|view| view.agent.id == agent)
    }
}

/// The head of the page.
fn head(loaded: &Loaded, now: Timestamp, zone: &Zone) -> Head {
    let home = loaded.nodes.iter().find(|view| view.home);
    let node = home
        .and_then(|view| view.name.as_ref())
        .map(|name| name.as_str().to_owned())
        .unwrap_or_else(|| loaded.installation.node.to_string());
    let online = loaded
        .nodes
        .iter()
        .filter(|view| view.state == NodeState::Online)
        .count();
    Head {
        node,
        online: u32::try_from(online).unwrap_or(u32::MAX),
        projects: chosen(loaded),
        time: zone.head(now),
        zone: (zone.name() != loaded.installation.zone).then(|| loaded.installation.zone.clone()),
    }
}

/// The projects as the person chose them, from the set that the answers name with every subtree
/// expanded: a project whose parent is in the set came with its parent, and is not named.
fn chosen(loaded: &Loaded) -> String {
    let Some(narrowed) = &loaded.narrowed else {
        return "all".to_owned();
    };
    let parent_of = |id: &ProjectId| {
        loaded
            .projects
            .iter()
            .find(|view| view.project.id == *id)
            .and_then(|view| view.project.parent)
    };
    let roots = narrowed
        .iter()
        .filter(|id| parent_of(id).is_none_or(|parent| !narrowed.contains(&parent)))
        .copied()
        .collect();
    let names = narrow::names(&ProjectSet(roots), &loaded.projects);
    if names == "all" {
        // The set names no project that the list holds.
        "none".to_owned()
    } else {
        names
    }
}

/// The node that a session was placed on.
fn node_of(placement: &PlacementFields) -> NodeId {
    match placement {
        PlacementFields::Chosen { node, .. } | PlacementFields::Observed { node, .. } => *node,
    }
}

/// A duration of the answers, advanced by `elapsed` where it runs to now.
fn advanced(duration: Duration, elapsed: Duration, live: bool) -> Duration {
    if live {
        duration.checked_add(elapsed).unwrap_or(duration)
    } else {
        duration
    }
}

/// Whether an agent's time runs to now: it started, and it has not ended.
fn running(view: &AgentView) -> bool {
    view.agent.end.is_none() && view.started_at.is_some()
}

/// A run with its tree. `elapsed` is the time from the lists to `now`, and a tree's own time
/// from the time of its answer. The duration of a quiet run stands at the last end of its
/// sessions, as the view gives it, and does not run on.
fn run_block(
    view: &RunView,
    tree: Option<&One<RunTree>>,
    names: &Names<'_>,
    now: Timestamp,
    elapsed: Duration,
    zone: &Zone,
) -> RunBlock {
    let live = view.run.end.is_none();
    let agents = tree.map_or(&[][..], |tree| tree.item.agents.as_slice());
    let mut agent_time = view.agent_time;
    if live {
        for _ in agents.iter().filter(|agent| running(agent)) {
            agent_time = agent_time.checked_add(elapsed).unwrap_or(agent_time);
        }
    }
    let state = RunState::of(view);
    let cards = tree.map_or_else(Vec::new, |one| {
        let own = if live {
            now.since(one.at).unwrap_or(Duration::ZERO)
        } else {
            Duration::ZERO
        };
        let tree = &one.item;
        tree::branches(&tree.agents)
            .into_iter()
            .zip(&tree.agents)
            .map(|(branch, agent)| card_row(branch, agent, tree, names, (now, own)))
            .collect()
    });
    RunBlock {
        run: view.run.id,
        row: RunRow {
            name: view.run.name.as_str().to_owned(),
            project: view.project_path.clone(),
            duration: words::span(advanced(
                view.duration,
                elapsed,
                live && !matches!(state, RunState::Quiet { .. }),
            )),
            agent_time: words::span(agent_time),
            cost: words::money(&view.cost),
            tasks: view
                .tasks
                .map(|tasks| format!("{}/{}", tasks.done, tasks.of)),
            state,
            words: words::run_state_in(zone, state),
        },
        cards,
    }
}

/// The name of a tier.
fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// The card of an agent. `now` is the time of the page, and `elapsed` the time from the answers
/// to it.
fn card_row(
    branch: Branch,
    view: &AgentView,
    tree: &RunTree,
    names: &Names<'_>,
    (now, elapsed): (Timestamp, Duration),
) -> CardRow {
    let session = tree
        .sessions
        .iter()
        .find(|session| Some(session.session.id) == view.current);
    let own = view.agent.hosting == Hosting::OwnSession;
    let placement = session.map(|session| &*session.session.placement);
    let (tier, account, node, harness) = match placement {
        Some(PlacementFields::Chosen {
            tier,
            account,
            node,
            harness,
            ..
        }) => (
            tier_name(*tier).to_owned(),
            account.as_ref(),
            Some(*node),
            harness.as_str(),
        ),
        Some(PlacementFields::Observed {
            model,
            account,
            node,
            harness,
            ..
        }) => (
            model
                .as_ref()
                .map(|model| model.as_str().to_owned())
                .unwrap_or_default(),
            account.as_ref(),
            Some(*node),
            harness.as_str(),
        ),
        None => (String::new(), None, None, ""),
    };
    let cache = match (own, session.map(|session| session.cache.as_ref())) {
        (false, _) | (true, None | Some(None)) => String::new(),
        (true, Some(Some(cache))) if cache.warm => words::countdown(now, cache.cold_at)
            .map_or_else(|| "cold".to_owned(), |left| format!("warm {left}")),
        (true, Some(Some(_))) => "cold".to_owned(),
    };
    let context = session
        .filter(|_| own)
        .and_then(|session| session.context.as_ref())
        .and_then(|context| context.share)
        .map(|share| format!("ctx {}", words::percent(share)))
        .unwrap_or_default();
    let state = CardState::of(view, tree, now);
    let time = &view.time;
    let mut tokens: Vec<String> = view
        .tokens
        .by_class()
        .map(|(class, count)| {
            let name = match class {
                TokenClass::Input {} => "input".to_owned(),
                TokenClass::Output {} => "output".to_owned(),
                TokenClass::CacheRead {} => "cache read".to_owned(),
                TokenClass::CacheWrite { lifetime } => {
                    format!("cache write {}", words::span(lifetime.duration()))
                }
            };
            format!("{name} {count}")
        })
        .collect();
    tokens.retain(|text| !text.ends_with(" 0"));
    CardRow {
        branch,
        session: session
            .filter(|session| own && session.state != SessionState::Ended)
            .map(|session| session.session.id),
        conversation: conversation(view, tree),
        name: view.agent.name.as_str().to_owned(),
        role: match &view.agent.role {
            Some(AgentRole::Role { role }) => role.as_str().to_owned(),
            Some(AgentRole::Reported { name }) => name.as_str().to_owned(),
            None => String::new(),
        },
        tier,
        account: account
            .map(|account| names.account(account))
            .unwrap_or_default(),
        node: node.map(|node| names.node(node)).unwrap_or_default(),
        on: node.and_then(|node| names.on(node)),
        harness: if own {
            harness.to_owned()
        } else {
            "in-session".to_owned()
        },
        generation: if own && view.generations > 0 {
            format!("g{}", view.generations)
        } else {
            String::new()
        },
        duration: words::span(advanced(time.total, elapsed, running(view))),
        cache,
        context,
        requests: format!("{} req", view.requests.get()),
        cost: words::money(&view.cost),
        split: split(time, advanced(time.waiting, elapsed, running(view))),
        tools_unknown: time.tools_unknown,
        tokens: tokens.join("  "),
        state,
    }
}

/// The parts of the time of an agent, with `left` as what neither its requests nor its calls took
/// ([`CardRow::split`]).
fn split(time: &AgentTime, left: Duration) -> String {
    let (model, left) = (words::span(time.model), words::span(left));
    if time.tools_unknown {
        format!("model {model}  tools not known  other {left}")
    } else {
        let tools = words::span(time.tools);
        format!("model {model}  tools {tools}  waiting {left}")
    }
}

/// Whose conversation is the one of an agent ([`CardRow::conversation`]).
fn conversation(view: &AgentView, tree: &RunTree) -> Option<Whose> {
    let mut host = view;
    while host.agent.hosting != Hosting::OwnSession {
        let parent = host.agent.parent?;
        host = tree.agents.iter().find(|view| view.agent.id == parent)?;
    }
    Some(Whose {
        session: host.current?,
        agent: (host.agent.id != view.agent.id).then_some(view.agent.id),
    })
}

/// The limits of an account at `now`. A window whose reset time has passed by then reads as the
/// contract says of `used_now` once the reset time has passed, also between two loads: none.
fn limit_row(view: &AccountView, now: Timestamp, zone: &Zone) -> LimitRow {
    let account = match (&view.account, &view.reference) {
        (Some(account), _) => account.name.as_str().to_owned(),
        (None, AccountRef::Fingerprint { fingerprint }) => short(fingerprint.as_str()),
        (None, AccountRef::Listed { account }) => account.to_string(),
    };
    let windows = view
        .limits
        .iter()
        .map(|limit| {
            let label = words::window(&limit.limit.window);
            if let Some(reset) = limit.limit.resets_at.filter(|reset| *reset <= now) {
                return WindowCell {
                    label,
                    used: Share::ZERO,
                    runs_out: None,
                    reset: Some(words::reset_at(zone, reset)),
                };
            }
            WindowCell {
                label,
                used: limit.used_now,
                runs_out: words::runs_out(limit.used_now, limit.used_up_at, now),
                reset: None,
            }
        })
        .collect();
    LimitRow {
        account,
        windows,
        narrowed_today: view.narrowed_today.as_ref().map(words::money),
    }
}

/// Shares of a whole that add up to 100% where the whole is not nothing: each the whole percent
/// of its part, cut, and the percents that the cuts left given one each to the parts with the
/// largest remainders, the larger part first where two are equal.
pub fn shares(parts: &[u64]) -> Vec<u32> {
    let whole: u128 = parts.iter().map(|part| u128::from(*part)).sum();
    if whole == 0 {
        return vec![0; parts.len()];
    }
    let mut cut: Vec<(u32, u128)> = parts
        .iter()
        .map(|part| {
            let scaled = u128::from(*part) * 100;
            (u32::try_from(scaled / whole).unwrap_or(100), scaled % whole)
        })
        .collect();
    let given: u32 = cut.iter().map(|(percent, _)| percent).sum();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| {
        cut[*b]
            .1
            .cmp(&cut[*a].1)
            .then(parts[*b].cmp(&parts[*a]))
            .then(a.cmp(b))
    });
    for at in order
        .into_iter()
        .take(usize::try_from(100 - given.min(100)).unwrap_or(0))
    {
        cut[at].0 += 1;
    }
    cut.into_iter().map(|(percent, _)| percent).collect()
}

/// Today's cost, from `cost.get` by tier.
fn today_row(table: &CostTable) -> TodayRow {
    let total = &table.total;
    let mut tiers: Vec<(String, u64)> = table
        .rows
        .iter()
        .map(|row| {
            let name = match row.key.first() {
                Some(CostKey::Tier { tier: Some(tier) }) => tier_name(*tier).to_owned(),
                Some(CostKey::Tier { tier: None }) => "no tier".to_owned(),
                _ => "other".to_owned(),
            };
            (name, row.amounts.cost.money.micros())
        })
        .collect();
    tiers.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let parts: Vec<u64> = tiers.iter().map(|(_, money)| *money).collect();
    let tiers = if parts.iter().any(|part| *part > 0) {
        tiers
            .into_iter()
            .zip(shares(&parts))
            .map(|((name, _), share)| (name, share))
            .collect()
    } else {
        Vec::new()
    };
    let prompt = total.tokens.prompt();
    TodayRow {
        money: words::money(&total.cost),
        tiers,
        cache_hit: (prompt > 0).then(|| {
            let read = u128::from(total.tokens.cache_read.get());
            format!("{}%", read * 100 / prompt)
        }),
        cold_starts: total.cold_starts.get(),
        cold_start_cost: words::money(&total.cold_start_cost),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Shown, run_rows, text};
    use crate::load::{Stale, load};
    use crate::view::View;
    use sample::{Table, id, id_of};

    fn page_at(loaded: &Loaded, minutes: i64) -> Page {
        let now = Timestamp::from_unix_millis(loaded.at.unix_millis() + minutes * 60_000)
            .expect("a time of the test");
        Page::of(loaded, now, &Zone::utc())
    }

    fn drawn(page: &Page, width: u16) -> String {
        let view = View::new();
        text(
            &Shown {
                page: Some(page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            },
            width,
            40,
        )
    }

    /// The lines of the runs panel, after its title.
    fn run_lines(drawn: &str) -> Vec<&str> {
        drawn
            .lines()
            .skip_while(|line| !line.starts_with("+- RUNS"))
            .skip(1)
            .take_while(|line| !line.starts_with("+- LIMITS"))
            .collect()
    }

    #[test]
    fn every_card_and_every_run_row_carries_its_duration() {
        let loaded = sample::loaded();
        let page = page_at(&loaded, 0);
        let mut view = View::new();
        // Open the run that ended today, so that its cards stand too.
        view.folds
            .insert(crate::view::Selected::Run(id_of(932)), true);
        let loaded = load(
            &mut Table::new(),
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            },
            Some(&loaded),
        )
        .expect("the tree of an ended run loads");
        let page_open = Page::of(&loaded, loaded.at, &Zone::utc());
        for page in [&page, &page_open] {
            for block in &page.runs {
                assert!(!block.row.duration.is_empty(), "{block:?}");
                for card in &block.cards {
                    assert!(!card.duration.is_empty(), "{card:?}");
                }
            }
        }
        for width in [80, 120, 200] {
            let drawn = text(
                &Shown {
                    page: Some(&page_open),
                    view: &view,
                    trouble: None,
                    outcome: None,
                    extensions: &[],
                },
                width,
                40,
            );
            let rows = run_rows(&page_open, &view);
            let lines = run_lines(&drawn);
            assert_eq!(rows.len(), 11, "every run and card of the sample:\n{drawn}");
            for (row, line) in rows.iter().zip(&lines) {
                let duration = match row {
                    crate::view::Selected::Run(run) => page_open
                        .runs
                        .iter()
                        .find(|block| block.run == *run)
                        .map(|block| &block.row.duration),
                    crate::view::Selected::Card(run, agent) => page_open
                        .runs
                        .iter()
                        .filter(|block| block.run == *run)
                        .flat_map(|block| &block.cards)
                        .find(|card| card.branch.agent == *agent)
                        .map(|card| &card.duration),
                    crate::view::Selected::NeedsYou(_) => None,
                }
                .expect("a row of the panel is on the page");
                assert!(
                    line.contains(&format!("  {duration}  ")),
                    "{width} columns: {line:?} carries {duration}"
                );
            }
        }
    }

    #[test]
    fn a_run_shows_its_time_and_its_agent_time_apart() {
        let loaded = sample::loaded();
        let page = page_at(&loaded, 0);
        let export = &page.runs[0].row;
        assert_eq!(
            (export.duration.as_str(), export.agent_time.as_str()),
            ("3h00m", "7h00m")
        );
        let text = drawn(&page, 120);
        let line = run_lines(&text)[0];
        assert!(
            line.contains("3h00m") && line.contains("agents 7h00m"),
            "the run shows both: {line:?}"
        );
        // Ten minutes on, the run has run ten minutes more, and its four live agents forty.
        let later = page_at(&loaded, 10);
        let export = &later.runs[0].row;
        assert_eq!(
            (export.duration.as_str(), export.agent_time.as_str()),
            ("3h10m", "7h40m")
        );
        let nightly = &later.runs[2].row;
        assert_eq!(nightly.duration, "4m", "an ended run's time stands still");
        let reviewer = later.runs[0]
            .cards
            .iter()
            .find(|card| card.name == "reviewer")
            .expect("the reviewer is a card of export");
        assert_eq!(reviewer.state, CardState::Waiting("22m".to_owned()));
        let done = later.runs[0]
            .cards
            .iter()
            .find(|card| card.name == "developer-1")
            .expect("developer-1 is a card of export");
        assert_eq!(done.duration, "47m", "an agent that ended stands still");
    }

    /// The time `minutes` after `at`.
    fn after(at: Timestamp, minutes: i64) -> Timestamp {
        Timestamp::from_unix_millis(at.unix_millis() + minutes * 60_000)
            .expect("a time of the test")
    }

    #[test]
    fn a_span_runs_to_now_from_the_time_of_the_answer_that_gave_it() {
        let mut table = Table::new();
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        // The tree of export answered at 11:00, an hour after the lists: the daemon counts an hour
        // more for each agent that has not ended.
        let tree = format!("/v1/runs/{}/tree", id(930));
        table.answered_at(&[&tree], "2030-01-04T11:00:00.000Z", "m1.ab.9");
        for agent in table.answers.get_mut(&tree).expect("the tree of export")["item"]["agents"]
            .as_array_mut()
            .expect("agents")
        {
            if agent["agent"]["end"].is_null() {
                let total = agent["time"]["total"].as_u64().expect("a span") + 3_600_000;
                agent["time"]["total"] = serde_json::json!(total);
            }
        }
        let opened = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(930)].into(),
                ..Stale::default()
            },
            Some(&first),
        )
        .expect("the tree of export loads");
        for (minutes, run, agents, coordinator) in [
            (60, "4h00m", "11h00m", "4h00m"),
            (90, "4h30m", "13h00m", "4h30m"),
        ] {
            let page = Page::of(&opened, after(first.at, minutes), &Zone::utc());
            let export = &page.runs[0];
            assert_eq!(
                (export.row.duration.as_str(), export.row.agent_time.as_str()),
                (run, agents),
                "{minutes} minutes after the lists: the run goes on from the time of the lists, and its four live agents with it"
            );
            assert_eq!(
                export.cards[0].duration, coordinator,
                "{minutes} minutes after the lists: a card goes on from the time of its tree"
            );
        }
    }

    /// The news of one frame of the stream, on the connection numbered `n`.
    fn news_on(n: u64, frame: hive_api::contract::live::Frame) -> crate::cockpit::Input {
        let mut news = crate::live::News::default();
        news.take(frame);
        crate::cockpit::Input::Stream(crate::cockpit::Connection(n), news)
    }

    /// The duration of the run `export` on the page of a cockpit.
    fn export_duration(cockpit: &crate::cockpit::Cockpit) -> String {
        cockpit.page().expect("a page").runs[0].row.duration.clone()
    }

    #[test]
    fn a_load_of_one_tree_or_of_the_uses_of_a_card_moves_no_figure_of_the_lists() {
        use crate::cockpit::{Cockpit, Input};
        let mut table = Table::new();
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        let ten = first.at;
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Loaded(Box::new(Ok(first.clone()))), ten);
        let tick_to = |cockpit: &mut Cockpit, minutes: i64| {
            while let Some(due) = cockpit.next_due().filter(|due| *due <= after(ten, minutes)) {
                cockpit.due(due);
            }
        };
        tick_to(&mut cockpit, 60);
        assert_eq!(
            export_duration(&cockpit),
            "4h00m",
            "an hour on, by the ticks"
        );
        // The person opens the run that ended today: the daemon answers its tree at 11:00.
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
        .expect("the tree of nightly loads");
        cockpit.on(Input::Loaded(Box::new(Ok(opened.clone()))), after(ten, 60));
        assert_eq!(
            export_duration(&cockpit),
            "4h00m",
            "the tree of another run moves nothing"
        );
        tick_to(&mut cockpit, 120);
        // Enter on a card two hours on: its uses, answered at 12:00.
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
        cockpit.on(Input::Loaded(Box::new(Ok(used))), after(ten, 120));
        assert_eq!(
            export_duration(&cockpit),
            "5h00m",
            "the uses of a card move nothing"
        );
    }

    #[test]
    fn the_stream_connects_again_after_the_oldest_answer_of_the_page() {
        use crate::cockpit::{Cockpit, Connection, Effect, Ended, Input};
        use hive_api::contract::live::Frame;
        let afters = |effects: &[Effect]| -> Vec<String> {
            effects
                .iter()
                .filter_map(|effect| match effect {
                    Effect::Stream { after, last, .. } => {
                        assert_eq!(*last, None, "no frame that moves the position was taken");
                        Some(after.as_str().to_owned())
                    }
                    _ => None,
                })
                .collect()
        };
        let mut table = Table::new();
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        let ten = first.at;
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(first.clone()))), ten);
        assert_eq!(afters(&effects), ["m1.ab.7"]);
        cockpit.on(news_on(1, Frame::Retry), ten);
        let nightly = format!("/v1/runs/{}/tree", id(932));
        table.answered_at(&[&nightly], "2030-01-04T10:20:00.000Z", "m1.ab.9");
        let opened = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            },
            Some(&first),
        )
        .expect("the tree of nightly loads");
        cockpit.on(Input::Loaded(Box::new(Ok(opened))), after(ten, 20));
        let end = crate::live::News {
            ended: Some(Ended::Closed),
            ..crate::live::News::default()
        };
        cockpit.on(Input::Stream(Connection(1), end), after(ten, 21));
        let effects = cockpit.due(crate::cockpit::retry_after(after(ten, 21)));
        assert_eq!(
            afters(&effects),
            ["m1.ab.7"],
            "after the cursor of the lists, so that no event between them and the tree is passed over"
        );
    }

    #[test]
    fn a_load_of_one_tree_after_midnight_loads_today_again() {
        use crate::cockpit::{Cockpit, Effect, Input};
        use hive_api::contract::live::Frame;
        let mut table = Table::new();
        let mut targets: Vec<&str> = sample::LISTS.to_vec();
        let ep9 = format!("/v1/runs/{}/tree", id(931));
        let export = format!("/v1/runs/{}/tree", id(930));
        targets.push(&ep9);
        targets.push(&export);
        table.answered_at(&targets, "2030-01-04T23:59:30.000Z", "m1.ab.7");
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        assert_eq!(first.day.as_str(), "2030-01-04");
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Loaded(Box::new(Ok(first.clone()))), first.at);
        cockpit.on(news_on(1, Frame::Retry), first.at);
        // Ten seconds after midnight the person opens nightly: its tree is of the new day.
        let nightly = format!("/v1/runs/{}/tree", id(932));
        table.answered_at(&[&nightly], "2030-01-05T00:00:10.000Z", "m1.ab.9");
        let opened = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            },
            Some(&first),
        )
        .expect("the tree of nightly loads");
        assert_eq!(
            opened.day, first.day,
            "the day of the page is the day of the lists"
        );
        let came: Timestamp = "2030-01-05T00:00:10.000Z".parse().expect("a time");
        cockpit.on(Input::Loaded(Box::new(Ok(opened))), came);
        let tick = cockpit.next_due().expect("the minute");
        let effects = cockpit.due(tick);
        let loads: Vec<&Effect> = effects
            .iter()
            .filter(|effect| matches!(effect, Effect::Load { stale, .. } if stale.lists))
            .collect();
        assert_eq!(
            loads.len(),
            1,
            "the lists, and today's cost with them, are of yesterday: {effects:?}"
        );
    }

    #[test]
    fn the_head_and_every_figure_run_by_the_time_of_the_answers_and_the_time_since_they_came() {
        use crate::cockpit::{Cockpit, Input};
        let seconds_after = |at: Timestamp, seconds: i64| {
            Timestamp::from_unix_millis(at.unix_millis() + seconds * 1_000).expect("a time")
        };
        // A daemon whose clock stands half a minute behind the node's: its answers of 10:00:00
        // come at 10:00:30 by the clock of the node. And a daemon on the node, whose answers of
        // 10:00:30 come at 10:00:30.
        for (answered, came) in [(0, 30), (30, 30)] {
            let mut table = Table::new();
            let mut targets: Vec<String> = sample::LISTS.iter().map(|t| (*t).to_owned()).collect();
            targets.extend([930, 931].map(|run| format!("/v1/runs/{}/tree", id(run))));
            let targets: Vec<&str> = targets.iter().map(String::as_str).collect();
            let ten: Timestamp = sample::AT.parse().expect("a time");
            let answered_at = seconds_after(ten, answered);
            table.answered_at(&targets, &answered_at.to_string(), "m1.ab.7");
            let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
                .expect("the sample loads");
            let came = seconds_after(ten, came);
            let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
            cockpit.on(Input::Loaded(Box::new(Ok(loaded))), came);
            for minute in 1..=3_i64 {
                let tick = cockpit.next_due().expect("the minute");
                let stands_for = seconds_after(ten, 60 * minute);
                assert_eq!(
                    tick,
                    seconds_after(came, 60 * minute - answered),
                    "the tick falls at the whole minute of the daemon's time"
                );
                cockpit.due(tick);
                let page = cockpit.page().expect("a page");
                assert_eq!(
                    page.now, stands_for,
                    "answers of {answered_at} that came at {came}"
                );
                assert_eq!(
                    page.head.time,
                    format!("Fri 4 Jan  10:0{minute}"),
                    "the head names the minute that has just begun"
                );
                assert_eq!(
                    page.runs[0].row.duration,
                    format!("3h0{}m", minute - 1 + i64::from(answered == 0)),
                    "a run of three hours at {answered_at}"
                );
            }
        }
    }

    #[test]
    fn needs_you_keeps_the_order_of_the_api() {
        let page = page_at(&sample::loaded(), 0);
        let order: Vec<(u32, &str, &str)> = page
            .needs_you
            .iter()
            .map(|row| (row.number.0.unwrap_or(0), row.who.as_str(), row.what))
            .collect();
        assert_eq!(
            order,
            [
                (1, "reviewer", "waiting"),
                (2, "coordinator", "idle for you")
            ]
        );
        let mut table = Table::new();
        let target = "/v1/sessions?needs_you=true".to_owned();
        let mut answer = table.answers[&target].clone();
        if let Some(items) = answer["items"].as_array_mut() {
            items.reverse();
        }
        table.answers.insert(target, answer);
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        let page = page_at(&loaded, 0);
        let order: Vec<(u32, &str)> = page
            .needs_you
            .iter()
            .map(|row| (row.number.0.unwrap_or(0), row.who.as_str()))
            .collect();
        assert_eq!(
            order,
            [(1, "coordinator"), (2, "reviewer")],
            "the page keeps the API's order"
        );
        let drawn = drawn(&page, 80);
        let coordinator = drawn
            .find("1  coordinator")
            .expect("the first item is drawn first");
        let reviewer = drawn
            .find("2  reviewer")
            .expect("the second item is drawn second");
        assert!(coordinator < reviewer, "{drawn}");
    }

    #[test]
    fn a_run_that_ended_before_today_is_not_on_the_page() {
        let names = |page: &Page| -> Vec<String> {
            page.runs
                .iter()
                .map(|block| block.row.name.clone())
                .collect()
        };
        let page = page_at(&sample::loaded(), 0);
        assert_eq!(names(&page), ["export", "ep-9", "nightly"]);
        let text = drawn(&page, 120);
        assert!(
            !run_lines(&text)
                .iter()
                .any(|line| line.starts_with("|   old ")),
            "the run of yesterday is not drawn:\n{text}"
        );
        // In a zone thirteen hours ahead of UTC, the run that ended at 22:00 UTC the day before
        // ended at 11:00 today.
        let mut table = Table::new();
        table.answers.insert(
            "/v1/installation".to_owned(),
            serde_json::json!({
                "api": {"major": 1, "revision": 0}, "build": "0.0.0", "node": id(901),
                "person": id(900), "zone": "Pacific/Auckland", "serves": [], "reserved": [],
            }),
        );
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        assert_eq!(loaded.day.as_str(), "2030-01-04");
        let zone = Zone::named("Pacific/Auckland").expect("a zone of the database");
        let page = Page::of(&loaded, loaded.at, &zone);
        assert_eq!(names(&page), ["export", "ep-9", "nightly", "old"]);
        assert_eq!(page.head.time, "Fri 4 Jan  23:00");
    }

    /// A run started by hand whose sessions all ended reads quiet, with when it went quiet and
    /// when it closes in the zone of the page, after the live runs that run, and its duration
    /// stands still; the title of RUNS counts it apart; and one that closed today reads closed at
    /// its close.
    #[test]
    fn a_quiet_run_reads_when_it_went_quiet_and_when_it_closes_after_the_runs_that_run() {
        let table = Table::new();
        let mut live = table.answers["/v1/runs?ended=false"].clone();
        let mut ended = table.answers["/v1/runs?ended=true"].clone();
        let by_hand = |number: u16, name: &str, (started, since, closes): (&str, &str, &str)| {
            let mut view = live["items"][1].clone();
            view["run"]["id"] = serde_json::json!(id(number));
            view["run"]["name"] = serde_json::json!(name);
            view["run"]["started_at"] = serde_json::json!(started);
            view["duration"] = serde_json::json!(32 * 60_000);
            view["needs_you"] = serde_json::json!(0);
            view["quiet_since"] = serde_json::json!(since);
            view["closes_at"] = serde_json::json!(closes);
            view
        };
        let quiet = by_hand(
            933,
            "session-a",
            (
                "2030-01-04T09:40:00.000Z",
                "2030-01-04T09:42:00.000Z",
                "2030-01-04T10:42:00.000Z",
            ),
        );
        let mut closed = by_hand(
            934,
            "session-b",
            (
                "2030-01-04T07:00:00.000Z",
                "2030-01-04T07:32:00.000Z",
                "2030-01-04T08:32:00.000Z",
            ),
        );
        closed["run"]["end"] =
            serde_json::json!({"at": "2030-01-04T08:32:00.000Z", "outcome": "closed"});
        let items = live["items"].as_array_mut().expect("a list of runs");
        items.insert(0, quiet);
        ended["items"]
            .as_array_mut()
            .expect("a list of runs")
            .push(closed);
        // Each tree is that of ep-9, which the rows of the runs do not read.
        let tree = table.answers[&format!("/v1/runs/{}/tree", id(931))].clone();
        let trees =
            [933, 934].map(|number| (format!("/v1/runs/{}/tree", id(number)), tree.clone()));
        let mut put: Vec<(&str, serde_json::Value)> = vec![
            ("/v1/runs?ended=false", live),
            ("/v1/runs?ended=true", ended),
        ];
        put.extend(
            trees
                .iter()
                .map(|(target, tree)| (target.as_str(), tree.clone())),
        );
        let loaded = loaded_with(&put);
        let page = page_at(&loaded, 0);
        let rows: Vec<(&str, &str)> = page
            .runs
            .iter()
            .map(|block| (block.row.name.as_str(), block.row.words.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("export", "needs you (2)"),
                ("ep-9", "running"),
                ("session-a", "quiet since 09:42, closes 10:42"),
                ("nightly", "met"),
                ("session-b", "closed 08:32"),
            ],
            "the quiet run after those that run, and the closed one at its close"
        );
        assert_eq!((page.live, page.quiet), (2, 1));
        let text = drawn(&page, 120);
        assert!(
            text.contains("RUNS (2 active, 1 quiet)"),
            "the title counts the quiet run apart:\n{text}"
        );
        assert!(
            run_lines(&text)
                .iter()
                .any(|line| line.contains("session-a")
                    && line.contains("quiet since 09:42, closes 10:42")),
            "the quiet run is drawn with its times:\n{text}"
        );
        let later = page_at(&loaded, 10);
        let durations: Vec<&str> = later
            .runs
            .iter()
            .map(|block| block.row.duration.as_str())
            .collect();
        assert_eq!(
            durations[1..3],
            ["40m", "32m"],
            "ten minutes on, a run that runs has run ten minutes more, and the quiet one stands still"
        );
        let kolkata = Zone::named("Asia/Kolkata").expect("a zone of the database");
        assert_eq!(
            Page::of(&loaded, loaded.at, &kolkata).runs[2].row.words,
            "quiet since 15:12, closes 16:12",
            "its times in the zone of the page"
        );
    }

    /// The sample with these answers put in place of its own.
    fn loaded_with(put: &[(&str, serde_json::Value)]) -> Loaded {
        let mut table = Table::new();
        for (target, body) in put {
            table.answers.insert((*target).to_owned(), body.clone());
        }
        load(&mut table, &ProjectSet::default(), &Stale::all(), None).expect("the sample loads")
    }

    #[test]
    fn a_narrowed_page_keeps_every_limit_whole_and_marks_the_share_of_its_projects() {
        let whole = page_at(&sample::loaded(), 0);
        let mut accounts = Table::new().answers["/v1/accounts"].clone();
        let shares = [Some(1_230_000), Some(0), None];
        if let Some(items) = accounts["items"].as_array_mut() {
            for (item, share) in items.iter_mut().zip(shares) {
                item["narrowed_today"] = share.map_or(
                    serde_json::Value::Null,
                    |money: u64| serde_json::json!({"money": money, "unpriced": 0}),
                );
            }
        }
        let mut live = Table::new().answers["/v1/runs?ended=false"].clone();
        live["narrowed"] = serde_json::json!([id(910), id(911)]);
        let narrowed = page_at(
            &loaded_with(&[("/v1/accounts", accounts), ("/v1/runs?ended=false", live)]),
            0,
        );
        assert_eq!(
            narrowed.head.projects, "shop",
            "a parent stands for its subtree, as chosen"
        );
        assert_eq!(
            narrowed.limits.len(),
            whole.limits.len(),
            "every account stays"
        );
        for (narrow, all) in narrowed.limits.iter().zip(&whole.limits) {
            assert_eq!(narrow.account, all.account);
            assert_eq!(narrow.windows, all.windows, "the limits stay whole");
        }
        let marked: Vec<Option<&str>> = narrowed
            .limits
            .iter()
            .map(|row| row.narrowed_today.as_deref())
            .collect();
        assert_eq!(marked, [Some("$1.23"), Some("$0.00"), None]);
        assert!(whole.limits.iter().all(|row| row.narrowed_today.is_none()));
        let text = drawn(&narrowed, 200);
        assert!(
            text.contains("projects: shop "),
            "the head names the choice:\n{text}"
        );
        assert!(
            text.contains("chosen $1.23"),
            "the share is marked beside the account:\n{text}"
        );
    }

    #[test]
    fn a_tool_time_that_is_not_known_is_never_shown_as_nothing() {
        let target = format!("/v1/runs/{}/tree", id(930));
        let split_at = |unknown: Option<bool>, minutes: i64| {
            let mut tree = Table::new().answers[&target].clone();
            // The coordinator, which goes on.
            tree["item"]["agents"][0]["time"] = serde_json::json!({
                "total": 7_200_000, "model": 1_800_000, "tools": 0, "waiting": 5_400_000,
            });
            if let Some(unknown) = unknown {
                tree["item"]["agents"][0]["time"]["tools_unknown"] = unknown.into();
            }
            let page = page_at(&loaded_with(&[(target.as_str(), tree)]), minutes);
            let card = &page.runs[0].cards[0];
            assert_eq!(
                card.tools_unknown,
                unknown == Some(true),
                "the card holds what the answer says, for the tools of its details: CardRow::tools_unknown in crates/hive-tui/src/page/mod.rs"
            );
            card.split.clone()
        };
        assert_eq!(
            split_at(Some(true), 0),
            "model 30m  tools not known  other 1h30m",
            "what is left is neither tools nor waiting: split in crates/hive-tui/src/page/mod.rs"
        );
        assert_eq!(
            split_at(Some(true), 10),
            "model 30m  tools not known  other 1h40m",
            "it goes on with the agent"
        );
        for known in [None, Some(false)] {
            assert_eq!(
                split_at(known, 0),
                "model 30m  tools <1m  waiting 1h30m",
                "where the answer leaves the field out, the time is known"
            );
        }
    }

    #[test]
    fn an_unknown_cost_is_never_shown_as_nothing() {
        let page = page_at(&sample::loaded(), 0);
        assert_eq!(page.today.money, "$18.92 +1 unpriced");
        assert_eq!(page.runs[1].row.cost, "$0.51 +1 unpriced");
        let mut cost = Table::new().answers["/v1/cost"].clone();
        cost["rows"] = serde_json::json!([{
            "key": [{"by": "tier", "tier": null}],
            "amounts": {
                "cost": {"money": 0, "unpriced": 4}, "requests": 4,
                "tokens": {"input": 0, "output": 0, "cache_read": 0, "cache_write": []},
                "cold_starts": 0, "cold_start_cost": {"money": 0, "unpriced": 0},
            },
        }]);
        cost["total"] = cost["rows"][0]["amounts"].clone();
        let page = page_at(&loaded_with(&[("/v1/cost", cost)]), 0);
        assert_eq!(
            page.today.money, "$0.00 +4 unpriced",
            "requests of unknown cost are named"
        );
        assert!(page.today.tiers.is_empty(), "no share of no money");
        assert_eq!(
            page.today.cache_hit, None,
            "no cache hit where no input was read"
        );
        let text = drawn(&page, 80);
        assert!(text.contains("$0.00 +4 unpriced"), "{text}");
    }

    #[test]
    fn a_window_says_when_it_is_used_up_only_where_a_rate_says_so() {
        let page = page_at(&sample::loaded(), 0);
        let out: Vec<Vec<Option<&str>>> = page
            .limits
            .iter()
            .map(|row| {
                row.windows
                    .iter()
                    .map(|window| window.runs_out.as_deref())
                    .collect()
            })
            .collect();
        assert_eq!(
            out,
            [
                vec![None, None],
                vec![Some("out in 24m"), Some("out in 22h00m")],
                vec![]
            ],
            "no rate says nothing of the end"
        );
        // Half an hour on, the time at which the five-hour window of b is used up has passed: it
        // is full, and is never shown as a time gone by.
        let later = page_at(&sample::loaded(), 30);
        assert_eq!(later.limits[1].windows[0].runs_out.as_deref(), Some("full"));
        let text = drawn(&later, 200);
        assert!(text.contains("96% full"), "{text}");
    }

    #[test]
    fn a_window_past_its_reset_reads_none_with_the_time_of_its_reset() {
        let loaded = sample::loaded();
        // The five-hour window of b resets at 12:00: 96% used, and used up at 10:24 at its rate.
        let window = |page: &Page| {
            let window = &page.limits[1].windows[0];
            (
                window.used.parts(),
                window.runs_out.clone(),
                window.reset.clone(),
            )
        };
        assert_eq!(
            window(&page_at(&loaded, 119)),
            (960_000, Some("full".to_owned()), None)
        );
        for minutes in [120, 150, 600] {
            let page = page_at(&loaded, minutes);
            assert_eq!(
                window(&page),
                (0, None, Some("reset at 12:00".to_owned())),
                "{minutes} minutes on: none, with no rate and no end, as the contract says of used_now"
            );
            assert_eq!(
                page.limits[1].windows[1].used.parts(),
                780_000,
                "the weekly window resets later, and keeps its share"
            );
            for width in [80, 120, 200] {
                let text = drawn(&page, width);
                let b = text
                    .lines()
                    .find(|line| line.starts_with("| b "))
                    .expect("b has a row of LIMITS");
                assert!(
                    b.contains("5h 0% reset at 12:00")
                        || b.contains("5h [--------] 0% reset at 12:00"),
                    "{width} columns: {b:?}"
                );
                assert!(!b.contains("96%"), "{width} columns: {b:?}");
            }
        }
        // The time of the reset is that of the zone of the installation.
        let later = Timestamp::from_unix_millis(loaded.at.unix_millis() + 150 * 60_000)
            .expect("a time of the test");
        let kolkata = Zone::named("Asia/Kolkata").expect("a zone of the database");
        let page = Page::of(&loaded, later, &kolkata);
        assert_eq!(
            page.limits[1].windows[0].reset.as_deref(),
            Some("reset at 17:30")
        );
    }

    #[test]
    fn a_cockpit_that_loads_nothing_shows_a_window_reset_at_the_minute_of_its_reset() {
        use crate::cockpit::{Cockpit, Input};
        let loaded = sample::loaded();
        let start = loaded.at;
        let noon = Timestamp::from_unix_millis(start.unix_millis() + 120 * 60_000)
            .expect("a time of the test");
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Loaded(Box::new(Ok(loaded))), start);
        let mut seen = Vec::new();
        while let Some(due) = cockpit.next_due().filter(|due| *due <= noon) {
            let effects = cockpit.due(due);
            assert!(
                !effects
                    .iter()
                    .any(|effect| matches!(effect, crate::cockpit::Effect::Load { .. })),
                "nothing is loaded: {effects:?}"
            );
            let page = cockpit.page().expect("a page");
            let window = &page.limits[1].windows[0];
            seen.push((
                page.head.time.clone(),
                window.used.parts(),
                window.reset.clone(),
            ));
        }
        let (last, before) = seen.split_last().expect("the minutes ticked");
        assert_eq!(
            last,
            &(
                "Fri 4 Jan  12:00".to_owned(),
                0,
                Some("reset at 12:00".to_owned())
            ),
            "the tick of 12:00 shows the window reset"
        );
        assert_eq!(before.len(), 119, "a tick each minute");
        assert!(
            before
                .iter()
                .all(|(_, used, reset)| *used == 960_000 && reset.is_none()),
            "before its reset the window keeps its share: {before:?}"
        );
    }

    #[test]
    fn a_session_with_no_clock_of_a_cache_says_nothing_of_a_cache() {
        let page = page_at(&sample::loaded(), 0);
        let cache = |name: &str| {
            page.runs[0]
                .cards
                .iter()
                .find(|card| card.name == name)
                .map(|card| card.cache.clone())
                .expect("a card of export")
        };
        assert_eq!(
            cache("developer-2"),
            "",
            "its session's cache is null: no request wrote one, which does not say that none read one"
        );
        assert_eq!(cache("coordinator"), "warm 38m");
        assert_eq!(cache("developer-1"), "cold");
        assert_eq!(
            cache("reader"),
            "",
            "a worker in its parent's session has no session of its own"
        );
        for width in [80, 120, 200] {
            let text = drawn(&page, width);
            assert!(!text.contains("no cache"), "{width} columns:\n{text}");
        }
    }

    #[test]
    fn a_card_holds_its_live_session_and_none_where_it_has_no_session_of_its_own() {
        /// The session of the card `name` of `export`.
        fn held(page: &Page, name: &str) -> Option<String> {
            page.runs[0]
                .cards
                .iter()
                .find(|card| card.name == name)
                .unwrap_or_else(|| panic!("{name} is a card of export"))
                .session
                .map(|session| session.to_string())
        }
        let page = page_at(&sample::loaded(), 0);
        assert_eq!(held(&page, "coordinator"), Some(id(950)));
        assert_eq!(held(&page, "developer-2"), Some(id(952)), "a running card");
        assert_eq!(held(&page, "reviewer"), Some(id(953)));
        assert_eq!(held(&page, "developer-1"), None, "its session ended");
        assert_eq!(held(&page, "reader"), None, "it is in its parent's session");
        assert_eq!(held(&developer_2_in("ended"), "developer-2"), None);
        assert_eq!(held(&developer_2_in("lost"), "developer-2"), Some(id(952)));

        // An agent in its parent's session has none of its own, whatever the tree names for it.
        let mut table = Table::new();
        let tree = format!("/v1/runs/{}/tree", id(930));
        let reader =
            &mut table.answers.get_mut(&tree).expect("the tree of export")["item"]["agents"][3];
        assert_eq!(reader["agent"]["name"], serde_json::json!("reader"));
        reader["current"] = serde_json::json!(id(952));
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        assert_eq!(held(&page_at(&loaded, 0), "reader"), None);
    }

    #[test]
    fn a_row_has_the_session_of_its_item_or_of_its_card() {
        let page = page_at(&sample::loaded(), 0);
        let run = page.runs[0].run;
        let card = |name: &str| {
            let cards = &page.runs[0].cards;
            let card = cards.iter().find(|card| card.name == name);
            Selected::Card(run, card.expect("a card of export").branch.agent)
        };
        let of = |selected: Selected| {
            page.session_of(&selected)
                .map(|held| (held.session.to_string(), held.who, held.run_path))
        };
        let row = &page.runs[0].row;
        let run_path = format!("{}/{}", row.project, row.name);
        let held = |n: u16, who: &str| Some((id(n), who.to_owned(), run_path.clone()));
        let waits = |n: u16| Selected::NeedsYou(Need::Session(id_of(n)));
        assert_eq!(of(waits(953)), held(953, "reviewer"));
        assert_eq!(of(card("developer-2")), held(952, "developer-2"));
        assert_eq!(of(card("developer-1")), None, "its session ended");
        assert_eq!(of(Selected::Run(run)), None);
        assert_eq!(of(waits(999)), None, "it left the page");
        assert_eq!(of(Selected::Card(run, id_of(999))), None);
    }

    #[test]
    fn a_session_is_held_with_its_node_where_the_installation_has_more_than_one() {
        let on = |loaded: &Loaded| {
            let page = page_at(loaded, 0);
            let of = |selected| page.session_of(&selected).expect("a live session").node;
            let block = &page.runs[0];
            let card = block.cards.iter().find(|card| card.name == "reviewer");
            let card = card.expect("the reviewer").branch.agent;
            let row = of(Selected::NeedsYou(Need::Session(id_of(953))));
            assert_eq!(of(Selected::Card(block.run, card)), row, "one session");
            row
        };
        let mut loaded = sample::loaded();
        let node = node_of(&loaded.needs_you[0].session.placement);
        let at = loaded.nodes.iter().position(|view| view.node == node);
        let at = at.expect("the node of the session");
        loaded.nodes[at].name = None;
        assert_eq!(on(&loaded), Some(node.to_string()), "it has no name");
        loaded.nodes[at].name = Some("w9".parse().expect("a name"));
        assert_eq!(on(&loaded), Some("w9".to_owned()));
        loaded.nodes.retain(|view| view.node == node);
        assert_eq!(on(&loaded), None, "there is no other");
    }

    /// The sample with the session of `developer-2` of `export` in this state, which has not
    /// ended.
    fn developer_2_in(state: &str) -> Page {
        let mut table = Table::new();
        let tree = format!("/v1/runs/{}/tree", id(930));
        let session =
            &mut table.answers.get_mut(&tree).expect("the tree of export")["item"]["sessions"][2];
        assert_eq!(session["session"]["id"], serde_json::json!(id(952)));
        session["state"] = serde_json::json!(state);
        if state == "ended" {
            session["session"]["end"] =
                serde_json::json!({"at": "2030-01-04T09:30:00.000Z", "cause": {"kind": "closed"}});
        }
        let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .expect("the sample loads");
        page_at(&loaded, 0)
    }

    #[test]
    fn an_agent_whose_session_ended_before_it_did_reads_no_session_and_a_later_state_other() {
        use crate::draw::colour::Depth;
        use ratatui::style::Color;
        for (state, want, word) in [
            ("ended", CardState::NoSession, words::NO_SESSION),
            ("paused", CardState::Other, "other"),
        ] {
            let page = developer_2_in(state);
            let card = page.runs[0]
                .cards
                .iter()
                .find(|card| card.name == "developer-2")
                .expect("developer-2 is a card of export");
            assert_eq!(card.state, want, "a session {state}");
            let view = View::new();
            let shown = Shown {
                page: Some(&page),
                view: &view,
                trouble: None,
                outcome: None,
                extensions: &[],
            };
            for width in [80, 120, 200] {
                let text = text(&shown, width, 40);
                let (y, line) = text
                    .lines()
                    .enumerate()
                    .find(|(_, line)| line.contains(&format!("  {word}  ")))
                    .unwrap_or_else(|| panic!("{width} columns: a card reads {word}:\n{text}"));
                assert!(
                    line.contains("-2  "),
                    "{width} columns: the card of developer-2, whose name keeps its end, reads {word}: {line:?}"
                );
                let x = line
                    .find(&format!("  {word}  "))
                    .unwrap_or_else(|| panic!("{width} columns: {line:?} reads {word}"))
                    + 2;
                let mut buffer =
                    ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, width, 40));
                crate::draw::cells(&mut buffer, &shown, Depth::Sixteen);
                let at = (
                    u16::try_from(x).expect("a column"),
                    u16::try_from(y).expect("a row"),
                );
                assert_eq!(
                    buffer[at].fg,
                    Color::DarkGray,
                    "{word} stands in the dim ink"
                );
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn today_shares_add_up_to_the_total_by_tier(
            moneys in proptest::collection::vec(0u64..2_000_000_000, 1..6),
        ) {
            const TIERS: [Option<&str>; 6] = [Some("deep"), Some("standard"), Some("fast"), Some("bulk"), Some("max"), None];
            let amounts = |money: u64| serde_json::json!({
                "cost": {"money": money, "unpriced": 0}, "requests": 1,
                "tokens": {"input": 0, "output": 0, "cache_read": 0, "cache_write": []},
                "cold_starts": 0, "cold_start_cost": {"money": 0, "unpriced": 0},
            });
            let rows: Vec<serde_json::Value> = moneys
                .iter()
                .zip(TIERS)
                .map(|(money, tier)| serde_json::json!({"key": [{"by": "tier", "tier": tier}], "amounts": amounts(*money)}))
                .collect();
            let total: u64 = moneys.iter().sum();
            let table: CostTable = serde_json::from_value(serde_json::json!({
                "cursor": "m1.ab.7", "at": "2030-01-04T10:00:00.000Z", "narrowed": null,
                "zone": "UTC", "by": ["tier"], "rows": rows, "total": amounts(total),
            })).expect("the table reads");
            let today = today_row(&table);
            if total == 0 {
                proptest::prop_assert!(today.tiers.is_empty(), "no shares of nothing");
            } else {
                let percents: Vec<u64> = today
                    .tiers
                    .iter()
                    .map(|(_, share)| u64::from(*share))
                    .collect();
                proptest::prop_assert_eq!(percents.iter().sum::<u64>(), 100, "{:?}", today.tiers);
                proptest::prop_assert_eq!(percents.len(), moneys.len());
                let mut sorted = moneys.clone();
                sorted.sort_unstable_by(|a, b| b.cmp(a));
                for (percent, money) in percents.iter().zip(&sorted) {
                    // Each share is its exact share cut, or one more.
                    let exact = u128::from(*money) * 100;
                    let cut = exact / u128::from(total);
                    proptest::prop_assert!(
                        u128::from(*percent) == cut || u128::from(*percent) == cut + 1,
                        "{percent}% of {money} in {total}"
                    );
                }
                proptest::prop_assert!(percents.windows(2).all(|pair| pair[0] >= pair[1]), "largest first: {percents:?}");
            }
        }
    }

    /// D38.1: a stream that gives nothing counts from the time of the lists. A tree that loads
    /// later, when the person opens a run, does not make the page read as new.
    #[test]
    fn a_stream_that_gives_nothing_counts_from_the_lists_and_not_from_a_tree_that_loads_later() {
        use crate::cockpit::{Cockpit, Effect, Ended, Input, SILENT};
        use crate::live::News;
        let end = |connection| {
            Input::Stream(
                connection,
                News {
                    ended: Some(Ended::Closed),
                    ..News::default()
                },
            )
        };
        let mut table = Table::new();
        let first = load(&mut table, &ProjectSet::default(), &Stale::all(), None)
            .unwrap_or_else(|why| panic!("the sample loads: {why:?}"));
        let ten = first.at;
        let (mut cockpit, effects) = Cockpit::new(ProjectSet::default());
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Load { .. }))
        );
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(first.clone()))), ten);
        // Every connection of the stream ends without one frame, for an hour.
        let mut ends: Vec<_> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Stream { connection, .. } => Some(*connection),
                _ => None,
            })
            .collect();
        assert_eq!(ends.len(), 1, "the stream connects after the first load");
        let mut now = ten;
        loop {
            for connection in ends.drain(..) {
                let _ = cockpit.on(end(connection), now);
            }
            let Some(due) = cockpit.next_due().filter(|due| *due <= after(ten, 60)) else {
                break;
            };
            now = due;
            ends = cockpit
                .due(due)
                .iter()
                .filter_map(|effect| match effect {
                    Effect::Stream { connection, .. } => Some(*connection),
                    _ => None,
                })
                .collect();
        }
        let hour = format!("{SILENT}: the page was loaded 1h00m ago");
        assert_eq!(cockpit.shown(&[]).trouble, Some(hour.as_str()));
        // The person opens the run that ended today: its tree is answered at 11:00.
        let nightly = format!("/v1/runs/{}/tree", id(932));
        table.answered_at(&[&nightly], &after(ten, 60).to_string(), "m1.ab.9");
        let opened = load(
            &mut table,
            &ProjectSet::default(),
            &Stale {
                runs: [id_of(932)].into(),
                ..Stale::default()
            },
            Some(&first),
        )
        .unwrap_or_else(|why| panic!("the tree of nightly loads: {why:?}"));
        assert_eq!(opened.lists.at, ten, "the lists are those of 10:00");
        assert_eq!(opened.at, after(ten, 60), "the tree is of 11:00");
        let _ = cockpit.on(Input::Loaded(Box::new(Ok(opened))), after(ten, 60));
        let shown = cockpit.shown(&[]);
        assert_eq!(
            shown.trouble,
            Some(hour.as_str()),
            "the lists of the page are still an hour old"
        );
        let screen = text(&shown, 120, 40);
        assert!(
            screen
                .lines()
                .next()
                .is_some_and(|head| head.contains(&hour)),
            "{screen}"
        );
    }
}
