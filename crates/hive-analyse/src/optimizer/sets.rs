//! What the sessions of each role were given and never used: its servers of tools, its skills and its
//! tools, with how often they were sent.
//!
//! What a session is given comes with every request of it. Which servers, skills and tools a role is
//! given is the person's to set, where the base prompt is not, so a thing that no session of a role
//! uses is told with what it costs. Nothing is proposed: which role needs what is not in the log.
//!
//! The memory of the daemon holds the runs of about a day, and a role is judged over more. So [`Sets`] is
//! no projection that the daemon keeps: a pass makes one, folds the log into it and drops it.
//!
//! # A thing that was used is never told as unused
//!
//! A person may take it away on the word of this module, so each doubt counts as a use. What was called and
//! loaded is laid to what the sessions of the project were given ([`laid`]), and a use that names none of that
//! counts as a use of everything that it may have been.
//!
//! - **A worker hosted in the session of another** has what that one was given, so its calls and its
//!   loads are uses of the agent whose session it is. They are never uses of its own role, since no
//!   event says what it was given.
//! - **A use counts for the agent** and so for each of its sessions, whenever it came, and for each agent
//!   that had the session. Where the log holds neither, it counts for every agent of the run, and
//!   where it states no run, for all.
//! - **An event of a use that this build cannot read** is a use of everything that its agent was given.
//! - **The name of a server** is written in one way where it is given and in another in the names of its
//!   tools, where each sign but a letter or a digit of ASCII, a hyphen and an underscore is an underscore. So
//!   only the letters and digits of the two are compared. One without any is told never.
//! - **A server is used** by a call of a tool of it, by a load of a skill of it, which the harness names
//!   `<server>:<skill>`, and by a call that reads the resources of servers, which names none and so counts
//!   for each.
//! - **The tool that starts a worker** has two names, one in the list and one in the calls.
//! - **The name of a skill** may come with what the harness puts before it, or without. A call for a skill
//!   that no load follows wanted some skill, and nobody can say which.
//!
//! # What counts as given
//!
//! A session counts where it says what it was given and made a request. Today a session that Hive launched says
//! it, and one that the person started by hand does not. A server that brought no tool to a session that
//! lists its tools did not connect there, so that session does not count for it.
//!
//! The harness may say it before its servers are there. Such a session names none of them or none of their
//! tools, so it counts for none, and what it used of them later is a use all the same.
//!
//! # What is not seen
//!
//! A session that the person resumed by hand under a new id is another agent in the log, and a prompt of a server
//! that the person named is in no event. No step of a turn is rolled up yet (`docs/concepts/storage.md`): the
//! block that brings the summary of one has to have it read here as well, or the calls that it stands for
//! would be missed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_core::event::session::GivenOn;
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, EventId, ReadEvent, Stated};
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId};
use hive_core::spine::{AgentRole, Hosting};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

use super::unused::{Carried, SESSIONS_AT_LEAST};
use crate::detectors::facts::Gift;

/// The kinds that are read.
pub const KINDS: &[&str] = &[
    "run.started",
    "agent.started",
    "session.started",
    "session.given",
    "tool.called",
    "skill.loaded",
    "model_request.completed",
];

/// An agent, as its start says it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Worker {
    run: RunId,
    parent: Option<AgentId>,
    hosting: Hosting,
    role: Option<AgentRole>,
}

/// The names of the tool that starts a worker: the harness lists it by one and may call it by the other.
const SPAWNS: [&str; 2] = ["Agent", "Task"];

/// The tool that loads a skill.
const LOADS: &str = "Skill";

/// Where an event of a use stands: its run, its agent and its session, as far as it says them.
type Place = (Option<RunId>, Option<AgentId>, Option<SessionId>);

/// Whose tool was called, as the class of the call says it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Of {
    /// The harness's own.
    Harness,
    /// One of this server.
    Server(String),
    /// The call says it of nobody.
    Nobody,
}

/// What was called and loaded at one place.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Used {
    /// The tools that were called, each with whose it is.
    tools: BTreeSet<(String, Of)>,
    /// The skills that were loaded.
    skills: BTreeSet<String>,
    /// The calls for a skill, by the harness's id of the call where it gave one.
    wanted: BTreeSet<Option<ExternalId>>,
    /// The calls that loaded one.
    loaded: BTreeSet<ExternalId>,
    /// Whether an event of a use here is one that this build cannot read.
    is_unread: bool,
}

/// What a report says that a session was given.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Report {
    /// The start that it is about.
    about: EventId,
    gifts: BTreeSet<Arc<Gift>>,
    /// Whether it lists the tools.
    has_tools: bool,
}

/// What the sessions that started since a time were given and used, folded from a log.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sets {
    since: Timestamp,
    runs: BTreeMap<RunId, ProjectId>,
    agents: BTreeMap<AgentId, Worker>,
    /// The session of each start, its agent and its time.
    starts: BTreeMap<EventId, (SessionId, AgentId, Timestamp)>,
    /// Each thing once, since most sessions are given the same.
    gifts: BTreeSet<Arc<Gift>>,
    reports: BTreeMap<EventId, Report>,
    used: BTreeMap<Place, Used>,
    /// The requests, by the agent of the envelope and the session.
    requests: BTreeMap<(Option<AgentId>, SessionId), u64>,
}

/// What a role in a project was given and none of its sessions used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoleSet {
    /// The project.
    pub project: ProjectId,
    /// The role, `None` for the agents that nothing gave one.
    pub role: Option<AgentRole>,
    /// The sessions that say what they were given and made a request.
    pub sessions: u64,
    /// What none of those that were given it used, the servers before the skills before the tools.
    pub unused: Vec<Needless>,
}

/// One thing that a role was given and never used.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Needless {
    /// The thing. A tool of a server that is here too is not here by itself.
    pub gift: Gift,
    /// The sessions of the role that were given it and made a request.
    pub sessions: u64,
    /// The requests of those sessions, each of which carried it.
    pub requests: u64,
    /// The most tools that a session was given of it, where it is a server.
    pub tools: u64,
    /// Whether a session of another role of the project used it, or may have.
    pub elsewhere: bool,
}

/// A session that says what it was given.
struct Told<'a> {
    project: ProjectId,
    /// The role as a text by which two are told apart.
    of: String,
    role: Option<&'a AgentRole>,
    /// What came with its requests, a server with the number of its tools.
    gifts: BTreeMap<&'a Gift, u64>,
    /// The tools that it was given of servers that the sessions of the project were given.
    of_servers: BTreeSet<&'a Gift>,
    /// What it used, or may have, of what the sessions of the project were given.
    used: BTreeSet<&'a Gift>,
    requests: u64,
}

/// Who answers for each use.
#[derive(Default)]
struct Borne<'a> {
    /// Those of an agent.
    agents: BTreeMap<AgentId, Vec<&'a Used>>,
    /// Those of a run whose agent nobody can say.
    runs: BTreeMap<RunId, Vec<&'a Used>>,
    /// Those of nobody.
    all: Vec<&'a Used>,
}

/// What the sessions of a project were given.
#[derive(Default)]
struct Things<'a> {
    all: BTreeSet<&'a Gift>,
    /// The servers, by the letters of their names.
    servers: BTreeMap<String, BTreeSet<&'a Gift>>,
}

impl<'a> Things<'a> {
    fn add(&mut self, gifts: &BTreeSet<&'a Gift>) {
        for gift in gifts {
            if self.all.insert(gift)
                && let Gift::Server(name) = gift
            {
                self.servers.entry(letters(name)).or_default().insert(gift);
            }
        }
    }

    /// The servers with one of these names.
    fn servers(&self, names: &[String]) -> BTreeSet<&'a Gift> {
        let named = names.iter().filter_map(|name| self.servers.get(name));
        named.flatten().copied().collect()
    }

    /// The tool that bears this name, or the other one of the tool that starts a worker.
    fn tools(&self, name: &str) -> Vec<&'a Gift> {
        let own = [name];
        let names = if SPAWNS.contains(&name) {
            &SPAWNS[..]
        } else {
            &own
        };
        let named = names.iter().map(|name| Gift::Tool((*name).to_owned()));
        named
            .filter_map(|tool| self.all.get(&tool).copied())
            .collect()
    }
}

impl Sets {
    /// Before the first event, for the sessions that started at `since` or later.
    #[must_use]
    pub fn since(since: Timestamp) -> Self {
        Self {
            since,
            runs: BTreeMap::new(),
            agents: BTreeMap::new(),
            starts: BTreeMap::new(),
            gifts: BTreeSet::new(),
            reports: BTreeMap::new(),
            used: BTreeMap::new(),
            requests: BTreeMap::new(),
        }
    }

    /// The agent under whose set an agent works: itself, or the one whose session hosts it. `None` where
    /// the start of one on the way is not in the log.
    fn under(&self, agent: AgentId) -> Option<AgentId> {
        let mut at = agent;
        // A ring of agents that name each other as parents ends after as many steps as there are agents.
        for _ in 0..=self.agents.len() {
            let worker = self.agents.get(&at)?;
            if worker.hosting == Hosting::OwnSession {
                return Some(at);
            }
            at = worker.parent?;
        }
        None
    }

    /// Who answers for each use.
    fn borne(&self) -> Borne<'_> {
        let mut hosts: BTreeMap<SessionId, BTreeSet<AgentId>> = BTreeMap::new();
        for (session, agent, _) in self.starts.values() {
            hosts.entry(*session).or_default().insert(*agent);
        }
        let mut borne = Borne::default();
        for ((run, envelope, session), one) in &self.used {
            // Of a worker whose start is missing, the session says whose set it had.
            let hosts = session.and_then(|session| hosts.get(&session));
            let agents = envelope.iter().chain(hosts.into_iter().flatten());
            let under: BTreeSet<AgentId> = agents.filter_map(|agent| self.under(*agent)).collect();
            match run {
                _ if !under.is_empty() => {
                    for agent in under {
                        borne.agents.entry(agent).or_default().push(one);
                    }
                }
                Some(run) => borne.runs.entry(*run).or_default().push(one),
                None => borne.all.push(one),
            }
        }
        borne
    }

    /// The sessions that say what they were given.
    fn told(&self) -> Vec<Told<'_>> {
        let borne = self.borne();
        // What each session was given, and whether that says which tools.
        let mut given: BTreeMap<SessionId, (AgentId, BTreeSet<&Gift>, bool)> = BTreeMap::new();
        for report in self.reports.values() {
            let Some((session, agent, at)) = self.starts.get(&report.about) else {
                continue;
            };
            if *at >= self.since {
                let entry = given.entry(*session);
                let entry = entry.or_insert((*agent, BTreeSet::new(), false));
                entry.1.extend(report.gifts.iter().map(|gift| &**gift));
                entry.2 |= report.has_tools;
            }
        }
        let of_project = |agent: &AgentId| {
            let worker = self.agents.get(agent)?;
            Some((worker, *self.runs.get(&worker.run)?))
        };
        let mut things: BTreeMap<ProjectId, Things<'_>> = BTreeMap::new();
        for (agent, given, _) in given.values() {
            if let Some((_, project)) = of_project(agent) {
                things.entry(project).or_default().add(given);
            }
        }
        let told = given
            .into_iter()
            .filter_map(|(session, (agent, given, has_tools))| {
                let (worker, project) = of_project(&agent)?;
                let things = things.get(&project)?;
                let by = [Some(agent), None].map(|agent| self.requests.get(&(agent, session)));
                let uses = borne.agents.get(&agent).into_iter().flatten();
                let uses = uses.chain(borne.runs.get(&worker.run).into_iter().flatten());
                let mut gifts: BTreeMap<&Gift, u64> = given.iter().map(|gift| (*gift, 0)).collect();
                let mut of_servers = BTreeSet::new();
                for gift in &given {
                    let Gift::Tool(name) = gift else {
                        continue;
                    };
                    for server in things.servers(&servers_of(name)) {
                        of_servers.insert(*gift);
                        if let Some(tools) = gifts.get_mut(server) {
                            *tools += 1;
                        }
                    }
                }
                gifts.retain(|gift, tools| {
                    !(has_tools && *tools == 0 && matches!(gift, Gift::Server(_)))
                });
                Some(Told {
                    project,
                    of: match &worker.role {
                        Some(AgentRole::Role { role }) => format!("role {role}"),
                        Some(AgentRole::Reported { name }) => format!("told {name}"),
                        None => String::new(),
                    },
                    role: worker.role.as_ref(),
                    gifts,
                    of_servers,
                    used: laid(uses.chain(&borne.all).copied(), things),
                    requests: by.into_iter().flatten().sum(),
                })
            });
        told.collect()
    }

    /// What the sessions of each project were given and used of each thing, for the finder of what
    /// nobody uses ([`super::unused`]).
    pub fn carried(&self) -> Vec<Carried> {
        let mut counts: BTreeMap<(ProjectId, &Gift), (u64, u64)> = BTreeMap::new();
        let told = self.told();
        for one in &told {
            // One that made no request says nothing but by what it used.
            let given = one.gifts.keys().filter(|_| one.requests > 0);
            let given: BTreeSet<&Gift> = given.chain(&one.used).copied().collect();
            for gift in given {
                let count = counts.entry((one.project, gift)).or_default();
                count.0 += 1;
                count.1 += u64::from(one.used.contains(gift));
            }
        }
        let carried = counts.into_iter();
        carried
            .map(|((project, gift), (given, used))| Carried {
                project,
                gift: gift.clone(),
                given,
                used,
            })
            .collect()
    }

    /// What each role was given and never used, where enough of its sessions were given it. A role with
    /// nothing of it is left out.
    pub fn of_roles(&self) -> Vec<RoleSet> {
        let told = self.told();
        let mut roles: BTreeMap<(ProjectId, &str), Vec<&Told<'_>>> = BTreeMap::new();
        for one in &told {
            roles.entry((one.project, &one.of)).or_default().push(one);
        }
        let sets = roles.iter().filter_map(|((project, of), sessions)| {
            let gifts: BTreeSet<&Gift> = (sessions.iter())
                .flat_map(|one| one.gifts.keys())
                .copied()
                .collect();
            let unused = gifts.into_iter().filter_map(|gift| {
                let is_told = sessions
                    .iter()
                    .any(|one| one.of_servers.contains(gift) || one.used.contains(gift));
                if is_told {
                    return None;
                }
                let asked = sessions.iter().filter(|one| one.requests > 0);
                let with = asked.filter_map(|one| Some((one.requests, *one.gifts.get(gift)?)));
                let with: Vec<(u64, u64)> = with.collect();
                let others = roles
                    .iter()
                    .filter(|(role, _)| role.0 == *project && role.1 != *of);
                let mut others = others.flat_map(|(_, sessions)| sessions);
                (with.len() as u64 >= SESSIONS_AT_LEAST).then(|| Needless {
                    gift: gift.clone(),
                    sessions: with.len() as u64,
                    requests: with.iter().map(|(requests, _)| requests).sum(),
                    tools: with.iter().map(|(_, tools)| *tools).max().unwrap_or(0),
                    elsewhere: others.any(|one| one.used.contains(gift)),
                })
            });
            let mut unused: Vec<Needless> = unused.collect();
            unused.sort_by_key(|one| match one.gift {
                Gift::Server(_) => 0,
                Gift::Skill(_) => 1,
                Gift::Tool(_) => 2,
            });
            (!unused.is_empty()).then(|| RoleSet {
                project: *project,
                role: sessions.first().and_then(|one| one.role.cloned()),
                sessions: sessions.iter().filter(|one| one.requests > 0).count() as u64,
                unused,
            })
        });
        sets.collect()
    }
}

/// What a session used of what the sessions of its project were given, since its own list may come before its
/// servers are there. A use that names none of it counts as a use of everything that it may have been: a tool
/// may be one of a server or bear another name in the list, and a skill may be one of a server.
fn laid<'a>(uses: impl Iterator<Item = &'a Used>, things: &Things<'a>) -> BTreeSet<&'a Gift> {
    let uses: Vec<&Used> = uses.collect();
    if uses.iter().any(|one| one.is_unread) {
        return things.all.clone();
    }
    let mut used = BTreeSet::new();
    // What may have been used of each sort, the tools of servers apart from those of the harness.
    let (mut all_tools, mut all_servers, mut all_theirs, mut all_skills) =
        (false, false, false, false);
    let calls: BTreeSet<_> = uses.iter().flat_map(|one| &one.tools).collect();
    for (tool, of) in calls {
        let mut keys = servers_of(tool);
        if let Of::Server(name) = of {
            keys.push(letters(name));
        }
        let (servers, tools) = (things.servers(&keys), things.tools(tool));
        let (no_server, no_tool) = (servers.is_empty(), tools.is_empty());
        used.extend(servers.into_iter().chain(tools));
        // The harness names the tools of servers so, and has the word in the names of those that read
        // what servers hold.
        let is_of_one = matches!(of, Of::Server(_)) || tool.starts_with("mcp__");
        let is_of_some = is_of_one || tool.to_ascii_lowercase().contains("mcp");
        all_tools |= no_server && no_tool && !is_of_one;
        all_servers |= no_server && (is_of_some || no_tool && *of == Of::Nobody);
        // One that the list names is no other, also where the list names no server.
        all_theirs |= no_server && is_of_some && (no_tool || !is_of_one);
    }
    for skill in uses.iter().flat_map(|one| &one.skills) {
        let before = skill.match_indices(':').map(|(at, _)| at);
        let before: Vec<String> = before.map(|at| letters(&skill[..at])).collect();
        let mut named = things.servers(&before);
        let skills = things
            .all
            .iter()
            .filter(|gift| matches!(gift, Gift::Skill(name) if is_same_skill(name, skill)));
        named.extend(skills.copied());
        let is_any = named.is_empty();
        let is_theirs = is_any && !before.is_empty();
        all_skills |= is_any;
        (all_servers, all_theirs) = (all_servers || is_theirs, all_theirs || is_theirs);
        used.extend(named);
    }
    let loaded: BTreeSet<&ExternalId> = uses.iter().flat_map(|one| &one.loaded).collect();
    let mut wanted = uses.iter().flat_map(|one| &one.wanted);
    if wanted.any(|call| call.as_ref().is_none_or(|call| !loaded.contains(call))) {
        (all_skills, all_servers, all_theirs) = (true, true, true);
    }
    let may_be = things.all.iter().filter(|gift| match gift {
        Gift::Tool(name) => all_tools || all_theirs && !servers_of(name).is_empty(),
        Gift::Server(name) => all_servers || letters(name).is_empty(),
        Gift::Skill(_) => all_skills,
    });
    used.extend(may_be.copied());
    used
}

/// Whether two names are of one skill, where one of them may lack what the harness puts before it.
fn is_same_skill(one: &str, other: &str) -> bool {
    let last = |name: &str| name.rsplit(':').next().map(str::to_owned);
    one == other || last(one).as_deref() == Some(other) || last(other).as_deref() == Some(one)
}

/// The servers that a tool may be of, by the letters of their names: what stands between the first double
/// underscore of its name and a later one, since the name of a server may hold one itself.
fn servers_of(tool: &str) -> Vec<String> {
    let rest = tool.split_once("__").map_or("", |(_, rest)| rest);
    let ends = rest.match_indices("__").map(|(at, _)| at);
    ends.map(|at| letters(&rest[..at])).collect()
}

/// The letters and digits of ASCII in a name, in one case.
fn letters(name: &str) -> String {
    let kept = name.chars().filter(char::is_ascii_alphanumeric);
    kept.map(|sign| sign.to_ascii_lowercase()).collect()
}

/// The things of a list of a report, each by the name that the harness reported.
fn named(list: &Option<Vec<ExternalId>>, gift: fn(String) -> Gift) -> impl Iterator<Item = Gift> {
    let names = list.iter().flatten();
    names.map(move |name| gift(name.reported().into_owned()))
}

impl Sets {
    /// Takes in what an event that this build cannot read states: a request is one all the same, and a use is a
    /// use of something.
    fn unread(&mut self, stated: &Stated) {
        match stated.kind.as_ref().map(|kind| kind.as_str()) {
            Some("tool.called" | "skill.loaded") => {
                let place = (stated.run, stated.agent, stated.session);
                self.used.entry(place).or_default().is_unread = true;
            }
            Some("model_request.completed") => {
                if let Some(session) = stated.session {
                    *self.requests.entry((stated.agent, session)).or_default() += 1;
                }
            }
            _ => {}
        }
    }

    /// The things of a report, each held once.
    fn held(&mut self, gifts: impl Iterator<Item = Gift>) -> BTreeSet<Arc<Gift>> {
        let held = gifts.map(|gift| {
            if let Some(held) = self.gifts.get(&gift) {
                return Arc::clone(held);
            }
            let held = Arc::new(gift);
            self.gifts.insert(Arc::clone(&held));
            held
        });
        held.collect()
    }
}

impl Projection for Sets {
    fn name(&self) -> &'static str {
        "sets"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// Of an event that this build cannot read, a use counts as one of everything that may have been used, and a
    /// request as a request. One of another kind says nothing, so its run, its agent or its session is not known.
    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            self.unread(&stored.stated);
            return;
        };
        let place = (event.run, event.agent, event.session);
        match (&event.data, event.run, event.agent, event.session) {
            (Data::RunStarted(run), Some(id), ..) => {
                self.runs.insert(id, run.project);
            }
            (Data::AgentStarted(agent), Some(run), Some(id), _) => {
                let worker = Worker {
                    run,
                    parent: agent.parent,
                    hosting: agent.hosting,
                    role: agent.role.clone(),
                };
                self.agents.insert(id, worker);
            }
            (Data::SessionStarted(_), _, Some(agent), Some(session)) => {
                self.starts.insert(event.id, (session, agent, event.at));
            }
            (Data::SessionGiven(report), ..) => {
                let GivenOn::Started {
                    tools,
                    servers,
                    skills,
                    ..
                } = &report.on;
                // A report without a list says nothing, and one with an empty list says that nothing
                // was given.
                if tools.is_some() || servers.is_some() || skills.is_some() {
                    let gifts = named(tools, Gift::Tool)
                        .chain(named(servers, Gift::Server))
                        .chain(named(skills, Gift::Skill));
                    let report = Report {
                        about: report.about,
                        gifts: self.held(gifts),
                        has_tools: tools.is_some(),
                    };
                    self.reports.insert(event.id, report);
                }
            }
            (Data::ToolCalled(call), ..) => {
                let used = self.used.entry(place).or_default();
                if call.tool.as_str() == LOADS {
                    used.wanted.insert(call.harness_id.clone());
                }
                let of = match &call.class {
                    Some(ToolClass::Connector(name)) => Of::Server(name.to_string()),
                    Some(_) => Of::Harness,
                    None => Of::Nobody,
                };
                used.tools.insert((call.tool.reported().into_owned(), of));
            }
            (Data::SkillLoaded(skill), ..) => {
                let used = self.used.entry(place).or_default();
                used.skills.insert(skill.skill.reported().into_owned());
                used.loaded.extend(skill.harness_id.clone());
            }
            (Data::ModelRequestCompleted(_), _, agent, Some(session)) => {
                *self.requests.entry((agent, session)).or_default() += 1;
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::since(self.since);
    }
}

#[cfg(test)]
mod tests;
