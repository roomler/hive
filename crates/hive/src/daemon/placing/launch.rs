//! What the daemon knows of a launch before there is a session ([`Facts`]), and what becomes of it
//! (`crate::enforce::launch`).
//!
//! The job of the launch asks on the thread of the writer, before it writes anything, as the job of a hook
//! asks for a worker: over the tree and the budgets as the writer sees them, and by the same functions
//! (`super::worker::weighing`, `super::desk`).
//!
//! - **The folder** of the session is one that a project file declares on this node ([`folder`]). It is
//!   resolved, and its files are read, before the job, as those of a worker are (`super::laid`). One that
//!   does not resolve is none to launch in, and no other is taken in its place.
//! - **The work** is of the run that the launch opens, or of the one that it joins and each above it, and
//!   of each project that holds it (`super::line`). A run that the launch opens has spent nothing, and the
//!   cap for each run of its project's files holds it from the start. So does the cap that the launch itself
//!   gives that run ([`ToPlace::cap`]).
//! - **The routes** are those of the project with the files of the folder
//!   (`hive_router::rules::files::ways_from`). Where these make a launch wait, it is refused until they are
//!   mended. So it is where they do not give the project the place that the home keeps of it
//!   (`super::files::Grounds::stood`). No route is guessed.
//! - **In shadow** nothing that was spent is read, since no budget is asked there: whether one holds the launch
//!   is all that it needs.
//! - **The accounts** are those of the person's order that have a profile ([`Listed`]). While nobody lists
//!   one ([`NoneListed`]), the session starts on the person's own profile, and the decision names no
//!   account.
//! - **The hold** is taken in the step that places the launch (`super::desk::Desk::launch`), in the name of
//!   its session and its agent. It ends with the first request of them that is counted, with their end, with a
//!   launch that did not begin, or by its time. It is in memory, so a daemon that starts holds nothing.
//! - **What nobody can judge** is refused with what helps: while the places of the other runs are still being
//!   read and a budget holds the launch ([`unread_yet`]), and while the file of rules is refused
//!   ([`without_rules`]). A budget that nobody could weigh, as one of an account while none is listed, refuses
//!   the launch at `enforce`. At `advise` it does not, and what was spent in a place whose folder nobody knows,
//!   which no wait mends, does at no level. The words for whoever launches say it then ([`Became::unasked`]).
//! - **A run above the launch** may have a cap that only a file in its own folder says. Where no file of its
//!   project was read, the launch is refused at `enforce`, with the folder and what helps ([`Uncapped`]). At any
//!   other level it goes and says so.
//! - **What the log gets** ([`events`]) is `placement.decided` in the envelope of the session, and of a
//!   refusal by a budget what a worker's has (`super::step`). Where the launch would have opened its run, no
//!   event names that run.

use hive_adapter::Declaration;
use hive_api::contract::cost::CostLine;
use hive_api::contract::error::Problem;
use hive_core::account::Account;
use hive_core::clock::{Clock, Entropy};
use hive_core::cost::{Money, PriceTable};
use hive_core::event::placement::Level;
use hive_core::event::{Data, Event};
use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::name::RoleName;
use hive_core::place::Folder as Path;
use hive_core::placement::{AccountRef, DialSetting, Placement, Tier};
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;
use hive_router::budget::{Budget, Place, Work, line};
use hive_router::contract::{AccountState, For, NodeState, Request, Router, State};
use hive_router::enforce::accounts::{Line, through};
use hive_router::enforce::files::steps;
use hive_router::enforce::{Limits, pins};
use hive_router::rules::Rules;
use hive_router::rules::files::ways_from;
use hive_router::rules::stood::Stood;
use hive_router::rules::ways::{Answer, Ways};
use hive_router::shadow::kind;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::places::Place as Folder;

use super::budgets::Told;
use super::came::is_masked;
use super::learning::places_of;
use super::prices::Prices;
use super::runs::Runs;
use super::spent::{Holds, Weighed};
use super::step;
use super::worker::{Around, NoFacts, Weighing, places, weighing, without_a_place};
use crate::enforce::launch::{Known, Launch, Left, NoLaunch, Uncapped, outcome};
use crate::enforce::record::ReachedBudget;
use crate::rules::hook::NotRecorded;

/// The person's accounts, as a launch may take one.
pub trait Listed: Send + Sync {
    /// Those of the person's order that have a profile, in that order, each with its headroom at `at`.
    /// `allowed` says whether the project may use one. One that it may not use stays in the list, so that
    /// a refusal names it.
    fn states(&self, at: Timestamp, allowed: &dyn Fn(&Account) -> bool) -> Vec<AccountState>;

    /// Whether the person's own profile on this node holds the account, as far as anybody knows.
    fn is_own(&self, account: &AccountRef) -> bool;
}

/// No account is listed: a session starts on the person's own profile.
#[derive(Clone, Copy, Debug)]
pub struct NoneListed;

impl Listed for NoneListed {
    fn states(&self, _: Timestamp, _: &dyn Fn(&Account) -> bool) -> Vec<AccountState> {
        Vec::new()
    }

    fn is_own(&self, _: &AccountRef) -> bool {
        false
    }
}

/// A launch as it is to be placed.
#[derive(Clone, Debug)]
pub struct ToPlace {
    /// The project in which the session works.
    pub project: ProjectId,
    /// The role of its agent.
    pub role: Option<RoleName>,
    /// The tier that the person named, who that is beside it. It stands above every route.
    pub tier: Option<(Tier, PersonId)>,
    /// The node.
    pub node: NodeId,
    /// The run.
    pub run: RunId,
    /// Whether the launch opens this run. The log holds nothing of it then.
    pub opens: bool,
    /// The cap that the launch gives its run, for all of its time. The job of the launch writes it (`budget.set`)
    /// beside the start of the run, so the log does not hold it yet. It holds the launch as if it did, beside the
    /// cap for each run of the project's files.
    pub cap: Option<Money>,
    /// The agent.
    pub agent: AgentId,
    /// Hive's id of the session.
    pub session: SessionId,
}

/// The folder in which a launch runs, of those that the files of its project declare on this node. `named`
/// is the one that the person named, where they named one. One that is not there now counts as declared, so
/// that no launch goes to another folder for it.
///
/// # Errors
///
/// Why there is none, in words for the person.
pub fn folder(declared: Vec<Folder>, named: Option<WorkspaceId>) -> Result<Folder, NoLaunch> {
    let no = |why: &str| NoLaunch::saying(format!("Hive launches nothing here: {why}"));
    let there = |one: Folder| {
        if one.resolved {
            return Ok(one);
        }
        Err(no(&format!(
            "the folder {}, which the files of its project declare, is not there now, or is on another machine. Once it is there you can launch this again.",
            one.folder.as_str()
        )))
    };
    let each: Vec<&str> = declared.iter().map(|one| one.folder.as_str()).collect();
    let each = each.join(" and ");
    if each.is_empty() {
        return Err(no(
            "no project file that Hive has read declares a folder of this project on this node. A file .hive/project.toml in the folder declares it.",
        ));
    }
    let mut declared = declared.into_iter();
    if let Some(named) = named {
        let named = declared.find(|one| one.workspace == named);
        return named
            .ok_or_else(|| {
                no(&format!(
                    "no project file declares the folder of this launch for its project on this node. You can name one that a file declares: {each}."
                ))
            })
            .and_then(there);
    }
    match (declared.next(), declared.next()) {
        (Some(one), None) => there(one),
        _ => Err(no(&format!(
            "the files of this project declare more than one folder on this node: {each}. You can name the one that the session is to run in."
        ))),
    }
}

/// The router's request for a launch into `project` in the role `role`, which runs in `folder`: `For::Launch`,
/// with the kind that shadow mode gives a session of that role once it started, which today is none. Whoever shows the person the tier
/// of a launch before it is asked for asks with this one, so that both read the same routes.
pub fn request(project: ProjectId, role: Option<&RoleName>, folder: WorkspaceId) -> Request {
    let mut request = Request::new(For::Launch, project);
    request.role = role.cloned();
    let role = role.cloned().map(|role| AgentRole::Role { role });
    request.kind = kind::of(role.as_ref());
    request.workspaces = vec![folder];
    request
}

/// What the daemon knows of a launch at one time (the module doc).
#[derive(Clone, Debug)]
pub struct Facts {
    asked: ToPlace,
    /// The time of the daemon, by which the budgets, the holds and the prices go.
    at: Timestamp,
    folder: WorkspaceId,
    runs: Vec<RunId>,
    runs_whole: bool,
    /// The budget that the launch gives its run.
    gives: Option<Budget>,
    of: Weighing,
    ways: Ways,
    accounts: Vec<Account>,
    zone: Zone,
    prices: Option<PriceTable>,
    harnesses: Vec<Declaration>,
    /// Whether the place of each run that may count in a budget was asked, which in shadow is none.
    all: bool,
    /// The projects of the runs above the launch of which no file was read.
    uncapped: Vec<Uncapped>,
}

/// The facts of the launch `asked` in the folder `folder`, whose files `around` holds. `had` is the place that its
/// project had, where the home keeps one. `at` is the time of the daemon, and `level` the one of the router.
///
/// # Errors
///
/// Where the log holds no start of the run that the launch joins, or one in another project, and where what was
/// spent does not read.
pub fn facts(
    asked: &ToPlace,
    (folder, had): (&Folder, Option<&Stood>),
    (at, level): (Timestamp, Level),
    around: &Around<'_>,
) -> Result<Facts, NoFacts> {
    let unread = Around {
        answered: None,
        kept: None,
        lines: &no_lines,
        ..*around
    };
    let around = if level == Level::Shadow {
        &unread
    } else {
        around
    };
    let known = Runs {
        tree: around.tree,
        told: around.told,
    };
    let run = known.counts_as(asked.run);
    let place = Place::Run(run);
    let gives = asked.cap.map(|cap| Budget { place, cap });
    let around = &Around {
        answered: None,
        gives,
        ..*around
    };
    let (runs, runs_whole) = if asked.opens {
        (vec![run], true)
    } else {
        let of = known.started(run).filter(|of| of.project == asked.project);
        of.ok_or(NoFacts::Unknown)?;
        line(run, &|run| known.above(run))
    };
    let of = weighing((run, asked.project), (&runs, runs_whole), at, around)?;
    let all = around.all || level == Level::Shadow;
    let of_run = |run: &RunId| Some((*run, known.started(*run)?.project));
    let above: Vec<_> = runs.iter().skip(1).filter_map(of_run).collect();
    let looked = |project: &ProjectId| {
        let runs = above.iter().filter(|(_, of)| of == project);
        let places = runs.flat_map(|(run, _)| places_of(around.tree, *run));
        looked_for(*project, places, (asked.node, all))
    };
    let uncapped = of.uncapped.iter().map(looked).collect();
    let stands = around.stands;
    Ok(Facts {
        asked: asked.clone(),
        at,
        folder: folder.workspace,
        runs,
        runs_whole,
        gives,
        of,
        ways: ways_from(&stands.snapshot, asked.project, stands.own.as_ref(), had),
        accounts: around.accounts.to_vec(),
        zone: around.zone.clone(),
        prices: around.prices.cloned(),
        harnesses: around.harnesses.to_vec(),
        all,
        uncapped,
    })
}

/// Where Hive looked for a file of `project`, of which runs above a launch on the node `here` work in `places`.
/// `all` says whether the daemon knew the folder of each place.
fn looked_for(
    project: ProjectId,
    places: impl Iterator<Item = Folder>,
    (here, all): (NodeId, bool),
) -> Uncapped {
    let mut one = Uncapped::of(project);
    for place in places {
        let folder = place.folder.as_str().to_owned();
        if place.node != here {
            one.elsewhere = true;
        } else if !all && is_masked(&folder) {
            one.hidden = true;
        } else {
            one.looked.insert(folder);
        }
    }
    one
}

/// The lines of cost where nobody asks what was spent.
fn no_lines(_: Option<Timestamp>) -> Result<Vec<CostLine>, Problem> {
    Ok(Vec::new())
}

impl Facts {
    /// The launch that they are of.
    pub fn asked(&self) -> &ToPlace {
        &self.asked
    }

    /// The time of the daemon that they are of.
    pub fn at(&self) -> Timestamp {
        self.at
    }

    /// The projects that hold the work by a limit and that no file names there now, as `Facts::left` of a
    /// worker.
    pub fn left(&self) -> &[ProjectId] {
        &self.of.left
    }

    /// What nobody could hold the launch to since a project has no place yet, in words.
    fn without_a_place(&self) -> Option<String> {
        // One waits for the places that are still to be read, so what is left are those that no reading finds
        // (`super::came`).
        let unasked = if self.all {
            None
        } else if self.has_budgets() {
            Some(
                "A run works in a folder whose path holds a value of the vault, so Hive does not know where that is, and the budgets of this launch may lack what was spent there. It knows once a session works in that folder again, and work in a folder without a value in its path is always counted.",
            )
        } else if self.uncapped.iter().any(|one| one.hidden) {
            Some(
                "A run above this one works in a folder whose path holds a value of the vault, so Hive does not know where that is. It knows once a session works in that folder again.",
            )
        } else {
            None
        };
        without_a_place("launch", unasked, (&self.of.unplaced, &self.of.uncapped))
    }

    /// Whether a budget holds the launch.
    pub fn has_budgets(&self) -> bool {
        !self.of.budgets.is_empty()
    }

    /// The places whose budgets hold the session on `account`.
    pub fn places(&self, account: Option<&AccountRef>) -> Vec<Place> {
        places((&self.runs, &self.of.projects), account, &self.accounts)
    }

    /// What becomes of the launch at `level`, with the accounts that `listed` gives and what is held for
    /// other work.
    ///
    /// # Errors
    ///
    /// Why it is refused.
    pub fn outcome(
        &self,
        level: Level,
        listed: &dyn Listed,
        holds: &Holds,
    ) -> Result<Launch, NoLaunch> {
        let asked = &self.asked;
        let mut request = request(asked.project, asked.role.as_ref(), self.folder);
        request.run = self.runs.first().copied();
        let prices = Prices {
            table: self.prices.as_ref(),
            at: self.at,
        };
        let price = |model: &DialSetting| prices.of(model, None);
        let answer = self.ways.of(&request, &price);
        let (router, pins) = match &answer {
            Answer::By { levels, policy } => (Ok(Rules::new(policy.clone())), pins(levels)),
            Answer::Waits(why) => (Err(why), Vec::new()),
        };
        let steps = steps(&self.of.files);
        let line = match &self.of.unread {
            None => Line::Read(&steps),
            Some(problems) => Line::Unread {
                steps: &steps,
                problems,
            },
        };
        let allowed =
            |account: &Account| self.of.unread.is_none() && through(Some(account), &steps);
        let accounts = listed.states(self.at, &allowed);
        let mut node = NodeState::new(self.asked.node);
        node.harnesses = (self.harnesses.iter())
            .map(|one| one.harness.clone())
            .collect();
        node.workspaces = vec![self.folder];
        let nodes = [node];
        let launch = outcome(&Known {
            level,
            request: &request,
            opens: self.asked.opens,
            gives: self.gives,
            named: self.asked.tier,
            router: router.as_ref().map_err(|why| *why),
            state: &State::new(self.at, &self.harnesses, &accounts, &nodes),
            work: &Work {
                runs: &self.runs,
                runs_whole: self.runs_whole,
                projects: &self.of.projects,
                accounts: &[],
                at: self.at,
            },
            limits: &Limits {
                pins: &pins,
                line,
                accounts: &self.accounts,
                budgets: &self.of.budgets,
                zone: &self.zone,
                spending: &Weighed {
                    spends: &self.of.spends,
                    holds,
                },
                price: &price,
            },
            files: &self.of.files,
            uncapped: &self.uncapped,
            own: &|account| listed.is_own(account),
            price_by: &|model| prices.by(model, None),
        })?;
        let lacks = self.without_a_place();
        let said: Vec<String> = lacks.into_iter().chain(launch.unasked).collect();
        Ok(Launch {
            unasked: (!said.is_empty()).then(|| said.join(" ")),
            ..launch
        })
    }
}

/// What became of a launch in its job.
#[derive(Clone, PartialEq, Debug)]
pub struct Became {
    /// What the session starts with, or why nothing is launched.
    pub placed: Result<Placement, NoLaunch>,
    /// What the log gets of it ([`events`]). The job writes it in its own append: before
    /// `session.launched` where the launch goes on, and alone where it is refused.
    pub events: Vec<Event>,
    /// What the session is not held to, in whole sentences for whoever launches ([`Launch::unasked`]). They name
    /// projects by their ids, and the file of a project above the one of the launch.
    pub unasked: Option<String>,
    /// What the budgets leave the session to spend, and `Unheld` where nothing is launched.
    pub left: Left,
}

impl Became {
    /// Nothing is launched, and the log gets nothing of it.
    pub fn refused(no: NoLaunch) -> Self {
        Self {
            placed: Err(no),
            events: Vec::new(),
            unasked: None,
            left: Left::Unheld,
        }
    }
}

/// Why nothing is launched that nobody could judge, and what helps.
pub fn unjudged(why: &NoFacts) -> NoLaunch {
    let (since, helps) = match why {
        NoFacts::Unknown => (
            "the log does not hold the run that it is to join as one of its project",
            "You can launch it into another run, or into one of its own.",
        ),
        NoFacts::NoSpend(_) => (
            "what its budgets have spent does not read",
            "Where that goes on, hive doctor looks at the store.",
        ),
        NoFacts::Gone => (
            "its folder is gone",
            "Once the folder is there again you can launch this again.",
        ),
        // The others are of a worker, and of no launch.
        NoFacts::Late | NoFacts::Moved | NoFacts::NoPlace | NoFacts::Masked | NoFacts::NoCaller => {
            (
                step::why_none(&NoFacts::Late),
                "You can ask again in some seconds.",
            )
        }
    };
    NoLaunch::saying(format!(
        "Hive launched nothing, since it could not ask which budgets and limits hold the session: {since}. {helps}"
    ))
}

/// Why nothing is launched while the places of the other runs are still being read (`super::learning`): what was
/// spent there may count in a budget of this one, and a file there may cap a run above it. `at` is the folder that
/// is being read, where one is: a disk that does not answer holds up each launch there, and the person has to know
/// which one it is.
pub fn unread_yet(at: Option<&Path>) -> NoLaunch {
    let helps = at.map_or_else(
        || "You can ask again in some seconds.".to_owned(),
        |at| {
            format!(
                "It reads the folder {} now. You can ask again in some seconds. Where it still reads that one then, the disk of that folder may not answer.",
                at.as_str()
            )
        },
    );
    NoLaunch::saying(format!(
        "Hive launched nothing yet, since it still reads where each run works, so nobody knows which budgets hold this session and what they have spent. {helps}"
    ))
}

/// Why nothing is launched while the list in force stands in for a file of rules that is refused
/// (`crate::rules::start`): that file says the level of the router, so nobody knows it.
pub fn without_rules() -> NoLaunch {
    NoLaunch::saying(
        "Hive launches nothing here yet: Hive's file of rules is refused, so nobody knows whether a budget holds this session. The command hive rules says why. Once the file is mended you can launch this again."
            .to_owned(),
    )
}

/// The events of what became of the launch `asked`, at `at`: of one that is placed, the reached budgets of
/// the accounts that were passed over and then `placement.decided`, and of one that is refused what the log
/// keeps of a budget that refused it. None names a run, an agent or a session that a refusal leaves unmade.
///
/// # Errors
///
/// Where `entropy` gives no bytes, or an event does not hold together.
pub fn events(
    asked: &ToPlace,
    at: Timestamp,
    placed: Result<&Launch, &NoLaunch>,
    around: (&Told, &Zone, &[Account]),
    made: (&dyn Clock, &dyn Entropy),
) -> Result<Vec<Event>, NotRecorded> {
    let stood = |of: Option<(RunId, Option<(AgentId, SessionId)>)>| step::Stood {
        node: asked.node,
        run: of.map(|(run, _)| run),
        agent: of.and_then(|(_, of)| Some(of?.0)),
        session: of.and_then(|(_, of)| Some(of?.1)),
        turn: None,
    };
    let launch = match placed {
        Ok(launch) => launch,
        Err(no) => {
            let Some(refusal) = &no.record else {
                return Ok(Vec::new());
            };
            let of_run = (!asked.opens).then_some((asked.run, None));
            return step::of_refusal(refusal, stood(of_run), around, made);
        }
    };
    let mut events = Vec::new();
    for reached in &launch.reached {
        // That of an account, which is of no run.
        let alone = ReachedBudget {
            reached: reached.clone(),
            run: None,
        };
        events.extend(step::of_reached(&alone, asked.node, around, made)?);
    }
    if let Some(decided) = &launch.decided {
        let of_session = Some((asked.run, Some((asked.agent, asked.session))));
        let data = Data::PlacementDecided(decided.clone());
        events.push(step::event(stood(of_session), at, data, made)?);
    }
    Ok(events)
}

#[cfg(test)]
mod tests;
