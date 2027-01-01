//! The routes of the proposals (`hive_api::contract::proposals`): the list, one proposal as a person judges it,
//! and the person's decision.
//!
//! Each answer reads the log, the bodies and the files of the machine, so it is work beside the lock of the hub
//! (`daemon/served.rs`), over the [`Desk`] that the part of the daemon holds for its node. What accepting does,
//! and the order of its steps, stands there.
//!
//! What each role was given and never used is counted beside the answers (`proposals/sets.rs`).
//!
//! The three reads are the person's ([`Serve::the_persons`]): a request that a process of a session sent is refused
//! before it comes here. So is a decision (`inbox/sender.rs`).
//!
//! The list leaves out a proposal that waits and can be accepted no more, as `Proposals::shown` says, and counts
//! it. Its page is still read by its id, and says why.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_analyse::optimizer::git::Git;
use hive_analyse::proposals::diff::Diff;
use hive_analyse::proposals::kept::{KINDS, Kept};
use hive_api::contract::cursor::Cursor;
use hive_api::contract::door::{Reached, no_body, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::inbox::Words;
use hive_api::contract::proposals::{
    Accepting, AfterChange, Blocked, DecideRequest, Decides, DecisionView, Maker, ProposalFinding,
    ProposalPage, ProposalView, ProposalWhole,
};
use hive_api::contract::query::{BadParameter, NoQuery, Paging, ProjectsQuery, ProposalsQuery};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Route, path_value};
use hive_api::contract::views::One;
use hive_api::server::lists::expanded;
use hive_api::server::{Answer, Asking, json, problem};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::cost::Count;
use hive_core::decider::PersonDecider;
use hive_core::finding::ProposalId;
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_core::name::RuleName;
use hive_registry::file::Root;
use hive_registry::kinds::prices;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::registry::Origin;
use uuid::Uuid;

use super::after::rose;
use super::desk::{
    At, Desk, Machine, Place, STANDING, Sent, Sight, Stop, Tools, not_found, readable,
};
use super::instructed::{AGAIN, Following};
use super::sets::told;
use crate::daemon::defined::OfFiles;
use crate::daemon::inbox::serve::read;
use crate::daemon::parts::{Part, Serve, With};
use crate::daemon::proposals::{key_of, listed_by_the_home};
use crate::daemon::served::{Aside, Beside, Decided, Reply, Serving, Working};
use crate::daemon::sources::{Deadline, SystemEntropy};
use crate::sanitizer::HomeSanitizer;

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// The daemons of this process that hold a desk, by their node: one, but in a test that runs several.
static DESKS: Mutex<Vec<(NodeId, Arc<Desk>)>> = Mutex::new(Vec::new());

fn desks() -> MutexGuard<'static, Vec<(NodeId, Arc<Desk>)>> {
    DESKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Holds `desk` as that of the daemon of `node`.
pub(super) fn hold(node: NodeId, desk: Arc<Desk>) {
    let mut held = desks();
    held.retain(|(of, _)| *of != node);
    held.push((node, desk));
}

/// Lets go of the desk of the daemon of `node`. What runs on it holds it to its end, and a count ends here.
pub(super) fn let_go(node: NodeId) {
    let desk = desk_of(node);
    desks().retain(|(of, _)| *of != node);
    if let Some(desk) = desk {
        desk.counts.end();
    }
}

/// The desk of the daemon of `node`.
pub fn desk_of(node: NodeId) -> Option<Arc<Desk>> {
    let held = desks();
    let mut held = held.iter();
    held.find(|(of, _)| *of == node)
        .map(|(_, desk)| Arc::clone(desk))
}

/// The routes of the proposals.
#[derive(Default)]
pub struct ProposalsServe;

impl Serve for ProposalsServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Proposals]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let (query, body) = (asking.query, asking.body);
        let (route, params) = match asking.passed.reach() {
            Reached::Credential { route, params, .. } | Reached::Code { route, params } => {
                (route, params)
            }
            Reached::Refused {
                problem: refused,
                allow,
            } => return Reply::Whole(problem(&refused, &allow)),
        };
        answered(route, &params, query, body, serving)
            .unwrap_or_else(|refused| Reply::Whole(problem(&refused, &[])))
    }

    fn the_persons(&self, route: &str) -> bool {
        route != "proposals.decide"
    }
}

/// The answer of a route: its path, its query and its body, and then the work.
fn answered(
    route: &'static Route,
    params: &[(&'static str, &str)],
    query: &str,
    body: &[u8],
    serving: &Serving<'_>,
) -> Result<Reply, Problem> {
    let state = serving.state;
    let proposal = || path_value::<ProposalId>(params, "proposal").map_err(|bad| bad.problem());
    let desk = || {
        desk_of(state.installation.node).ok_or_else(|| {
            Problem::new(
                ErrorCode::Internal,
                "This daemon could not open its desk for the proposals. What it said at its start tells why.",
            )
        })
    };
    let beside = |work: Box<dyn FnOnce() -> Result<Answer, Problem> + Send>| {
        Reply::Aside(Aside::new(move || {
            Beside::Whole(work().unwrap_or_else(|refused| problem(&refused, &[])))
        }))
    };
    let cursor = state.cursor.clone();
    match route.id {
        "proposals.list" => {
            let query: ProposalsQuery = read(route, query)?;
            no_body(body)?;
            let asked = Listing {
                set: expanded(query.project.as_ref(), state.views.projects())?,
                decided: query.decided,
                after: after(&query.paging)?,
                most: usize::try_from(query.paging.limit).unwrap_or(usize::MAX),
            };
            let desk = desk()?;
            Ok(beside(Box::new(move || listed(&desk, asked, cursor))))
        }
        "proposals.sets" => {
            let query: ProjectsQuery = read(route, query)?;
            no_body(body)?;
            let set = expanded(query.project.as_ref(), state.views.projects())?;
            let desk = desk()?;
            Ok(beside(Box::new(move || Ok(told(&desk, set, cursor)))))
        }
        "proposals.get" => {
            let proposal = proposal()?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let desk = desk()?;
            Ok(beside(Box::new(move || whole(&desk, proposal, cursor))))
        }
        "proposals.decide" => {
            let proposal = proposal()?;
            read::<NoQuery>(route, query)?;
            let DecideRequest { verdict, diff } = read_body(body)?;
            let sent = Sent {
                proposal,
                diff,
                person: the_person(serving.actor)?,
            };
            Ok(decided(desk()?, verdict, sent))
        }
        _ => Err(Problem::new(
            ErrorCode::NotFound,
            "No route of the proposals is at this path.",
        )),
    }
}

/// The person who sends the command, by the credential that passed the door: nobody else decides.
fn the_person(actor: Option<&Actor>) -> Result<PersonId, Problem> {
    match actor {
        Some(Actor::Person { person }) => Ok(*person),
        _ => Err(Problem::new(
            ErrorCode::CommandRefused,
            "A proposal is decided by the person: the processes of a session decide none.",
        )),
    }
}

/// `POST /v1/proposals/{proposal}/decide`. Git is asked before the job of the writer: accepting makes the commit
/// there, and a rejection looks that none stands.
fn decided(desk: Arc<Desk>, verdict: Decides, sent: Sent) -> Reply {
    let conflict = problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[]);
    let said = |came: Result<Decided, Problem>| {
        came.unwrap_or_else(|refused| Decided::Refused(problem(&refused, &[])))
    };
    Reply::Working(Working::new(
        move || {
            let job = desk.decides(verdict, sent);
            let job = job.map_err(|refused| problem(&refused, &[]))?;
            Ok(Box::new(move |writing| job(writing).map(said)))
        },
        conflict,
    ))
}

/// What a request for the list asks.
struct Listing {
    /// The projects, or `None` for all, with what is of none.
    set: Option<BTreeSet<ProjectId>>,
    decided: Option<bool>,
    after: Option<Spot>,
    most: usize,
}

impl Listing {
    fn takes(&self, one: &Kept<'_>) -> bool {
        let of = one.proposed.project;
        self.set
            .as_ref()
            .is_none_or(|set| of.is_some_and(|project| set.contains(&project)))
            && self
                .decided
                .is_none_or(|decided| one.decision.is_some() == decided)
            && self.after.is_none_or(|after| Spot::of(one) > after)
    }
}

/// A place in the order of the list, which is that of `Proposals::all`: those that wait by their saving, the
/// greatest first and one without a saving last, then by their time and their id, and behind them those that are
/// decided, the latest decision first. A page token names it as `p.<sort>.<key>.<made>.<id>`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Spot {
    /// 0 for one that waits, 1 for one that is decided.
    sort: u8,
    /// The saving, or the time of the decision, below nothing, so that the largest comes first.
    key: i64,
    made: i64,
    id: Uuid,
}

impl Spot {
    fn of(one: &Kept<'_>) -> Self {
        let (sort, key, made) = match one.decision {
            Some(decision) => (1, -decision.at.unix_millis(), 0),
            None => {
                let saving = one.proposed.saving_per_day.map(|money| money.micros());
                // None is less than any saving, and one that saves nothing is before it.
                let key = saving.map_or(1, |saving| {
                    i64::try_from(saving).map_or(i64::MIN, |key| -key)
                });
                (0, key, one.at.unix_millis())
            }
        };
        Self {
            sort,
            key,
            made,
            id: Uuid::from_bytes(*one.proposed.id.as_bytes()),
        }
    }

    /// The text of its token.
    fn text(self) -> String {
        let Self {
            sort,
            key,
            made,
            id,
        } = self;
        format!("p.{sort}.{key}.{made}.{id}")
    }

    /// The place that a token names, or `None` for a text that no page of the proposals made.
    fn named(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("p.")?.split('.');
        let spot = Self {
            sort: parts.next()?.parse().ok()?,
            key: parts.next()?.parse().ok()?,
            made: parts.next()?.parse().ok()?,
            id: parts.next()?.parse().ok()?,
        };
        (parts.next().is_none() && spot.text() == text).then_some(spot)
    }
}

/// The place after which the page of `paging` starts.
fn after(paging: &Paging) -> Result<Option<Spot>, Problem> {
    let named = |token: &hive_api::contract::cursor::PageToken| {
        Spot::named(token.as_str()).ok_or_else(|| {
            BadParameter::new(
                "next",
                "the token names no place of the proposals: hand back the next of a page as it came, or start from the first page",
            )
            .problem()
        })
    };
    paging.next.as_ref().map(named).transpose()
}

/// `GET /v1/proposals`.
fn listed(desk: &Desk, asked: Listing, cursor: Cursor) -> Result<Answer, Problem> {
    let kept = desk.kept(STANDING)?;
    let waits = kept.all().into_iter();
    let waits = waits.filter(|one| one.decision.is_none() && asked.takes(one));
    let waits: Vec<Kept<'_>> = waits.collect();
    let mut bodies = desk.bodies(waits.iter().map(|one| one.proposed.diff.clone()))?;
    let sight = Sight::of(desk);
    let mut page: Vec<Kept<'_>> = {
        // One that this page does not show has no diff here, so git is asked nothing of it.
        let read = |body: &BodyRef| bodies.get(body).cloned();
        let now = |project: Option<ProjectId>, path: &str| sight.stands(project, path);
        let shown = kept.shown(&read, &now).into_iter().map(|one| one.kept);
        shown.filter(|one| asked.takes(one)).collect()
    };
    let listed: BTreeSet<ProposalId> = page.iter().map(|one| one.proposed.id).collect();
    let more = page.len() > asked.most;
    page.truncate(asked.most);
    // Those that stand behind the last of the page are counted by the pages after it.
    let end = page.last().filter(|_| more).map(Spot::of);
    let is_here = |one: &Kept<'_>| end.is_none_or(|end| Spot::of(one) <= end);
    let left_out = waits.iter().filter(|one| is_here(one));
    let left_out = left_out.filter(|one| !listed.contains(&one.proposed.id));
    let left_out = u64::try_from(left_out.count()).ok();
    let decided = page.iter().filter(|one| one.decision.is_some());
    bodies.extend(desk.bodies(decided.map(|one| one.proposed.diff.clone()))?);
    let next = end.map(|end| end.text().try_into()).transpose();
    let next = next.map_err(|_| Problem::new(ErrorCode::Internal, "A page token was not made."))?;
    let items = page.iter();
    let items = items.map(|one| view(one, &bodies, desk.after(one).as_ref()));
    let items = items.collect();
    Ok(json(
        200,
        &ProposalPage {
            cursor,
            at: desk.tools.clock.now(),
            narrowed: asked.set.map(|set| set.into_iter().collect()),
            items,
            next,
            left_out: left_out
                .and_then(|n| Count::new(n).ok())
                .unwrap_or_default(),
        },
    ))
}

/// Who made something, by the rule that its event names.
fn maker(rule: Option<&RuleName>) -> Maker {
    rule.map_or(Maker::Diagnosis, |_| Maker::Rule)
}

/// A proposal as the list shows it.
fn view(
    one: &Kept<'_>,
    bodies: &BTreeMap<BodyRef, String>,
    after: Option<&AfterChange>,
) -> ProposalView {
    let proposed = one.proposed;
    let diff = bodies.get(&proposed.diff);
    ProposalView {
        proposal: proposed.id,
        made_at: one.at,
        project: proposed.project,
        file: diff.and_then(|text| Some(Diff::parse(text)?.path)),
        maker: maker(one.rule),
        rule: one.rule.cloned(),
        saving_per_day: proposed.saving_per_day,
        reverts: proposed.reverts,
        diff: proposed.diff.clone(),
        decision: one.decision.map(|decision| DecisionView {
            by: {
                let PersonDecider::Person { person } = decision.by;
                person
            },
            at: decision.at,
            verdict: decision.verdict,
            commit: decision.commit.clone(),
            workspace: decision.workspace,
        }),
        rose: rose(after),
    }
}

/// `GET /v1/proposals/{proposal}`.
fn whole(desk: &Desk, id: ProposalId, cursor: Cursor) -> Result<Answer, Problem> {
    let kept = desk.kept(KINDS)?;
    let one = kept.one(id).ok_or_else(not_found)?;
    let proposed = one.proposed;
    let found = proposed.findings.iter();
    let found: Vec<_> = found.map(|id| (*id, kept.finding(*id))).collect();
    let said = found
        .iter()
        .filter_map(|(_, found)| (*found)?.statement.clone());
    let wanted = [proposed.diff.clone(), proposed.effect.clone()];
    let bodies = desk.bodies(wanted.into_iter().chain(said))?;
    let words = |body: &BodyRef| bodies.get(body).map(|text| Words::whole(text));
    let findings = found.iter().map(|(finding, found)| ProposalFinding {
        finding: *finding,
        maker: found.map_or(Maker::Unknown, |found| maker(found.rule.as_ref())),
        rule: found.and_then(|found| found.rule.clone()),
        statement: found.and_then(|found| words(found.statement.as_ref()?)),
    });
    let findings = findings.collect();
    let (accepting, stop) = if one.decision.is_some() {
        (None, None)
    } else {
        accepting(desk, &one, bodies.get(&proposed.diff).cloned())
    };
    let after = desk.after(&one);
    let item = ProposalWhole {
        proposal: view(&one, &bodies, after.as_ref()),
        diff: words(&proposed.diff),
        effect: words(&proposed.effect),
        findings,
        accepting,
        blocked: stop.map(|stop| Blocked {
            reason: stop.reason(),
            why: stop.sentence(),
        }),
        after,
    };
    let at = desk.tools.clock.now();
    Ok(json(200, &One { cursor, at, item }))
}

/// What accepting a proposal does, and what stands in the way of it now.
fn accepting(
    desk: &Desk,
    one: &Kept<'_>,
    text: Option<String>,
) -> (Option<Accepting>, Option<Stop>) {
    let offered = match readable(text) {
        Ok((_, Ok(offered))) => offered,
        Ok((_, Err(stop))) | Err(stop) => return (None, Some(stop)),
    };
    let sight = Sight::of(desk);
    let (at, way) = match sight.place(one.proposed, &offered) {
        Ok(found) => found,
        Err(stop) => return (None, Some(stop)),
    };
    let diff = offered.diff();
    let does = match at {
        At::Own(folder) => Accepting::File {
            file: folder.join(&diff.path).display().to_string(),
        },
        At::Checkout(place) => {
            let branch = diff.branch().unwrap_or_default();
            Accepting::Commit {
                workspace: place.workspace,
                repository: place.folder.display().to_string(),
                branch: branch
                    .strip_prefix("refs/heads/")
                    .unwrap_or(branch)
                    .to_owned(),
                files: vec![diff.path.clone()],
            }
        }
    };
    (Some(does), way.err())
}

/// The part of the daemon that holds the desk.
#[derive(Default)]
pub struct ProposalsPart {
    guard: Option<HomeSanitizer>,
    files: Option<OfFiles>,
    node: Option<NodeId>,
    following: Option<Following>,
}

impl Part for ProposalsPart {
    fn name(&self) -> &'static str {
        "proposals"
    }

    fn masks_by(&mut self, guard: &HomeSanitizer) {
        self.guard = Some(guard.clone());
    }

    fn reads_files(&mut self, files: &OfFiles) {
        self.files = Some(files.clone());
    }

    /// Without a sanitizer or an id of the node it holds no desk, and says so: the daemon serves without it.
    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        let node = match crate::vault::node(with.home) {
            Ok(node) => node,
            Err(error) => {
                with.diagnostics
                    .say(format!("The daemon shows no proposals: {error}."));
                return Ok(());
            }
        };
        let Some(guard) = self.guard.take() else {
            with.diagnostics
                .say("The daemon shows no proposals: it was given no sanitizer.".to_owned());
            return Ok(());
        };
        let files = self.files.take();
        let person = files.as_ref().and_then(|files| files.person());
        let priced = files.clone();
        let machine = Machine {
            home: with.home.to_owned(),
            harness: person.map(|person| person.join(".claude")),
            sanitizer: Arc::new(guard),
            git: Box::new(|folder| Git::new(folder)),
            checkouts: Box::new(move || files.as_ref().map(checkouts).unwrap_or_default()),
            prices: Box::new(move || Some(prices::of(&priced.as_ref()?.snapshot())?.table)),
        };
        let diagnostics = with.diagnostics.clone();
        let tools = Tools {
            writer: Arc::clone(with.writer),
            clock: Arc::clone(with.clock),
            entropy: Arc::new(SystemEntropy),
            node,
            says: Box::new(move |line| diagnostics.say(line)),
        };
        let desk = Arc::new(Desk::new(machine, tools));
        hold(node, Arc::clone(&desk));
        self.node = Some(node);
        self.following = Some(Following::start(
            desk,
            with.log.watch(),
            with.grace,
            || Deadline::after(AGAIN),
        )?);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(following) = self.following.take() {
            following.stop();
        }
        if let Some(node) = self.node.take() {
            let_go(node);
        }
    }
}

/// The checkouts that are looked through now, each with its workspace: those that hold their project file, and those
/// that a project file of the home lists. A folder that both name is of the project that the home says, as a run there
/// is filed.
fn checkouts(files: &OfFiles) -> Vec<Place> {
    let snapshot = files.snapshot();
    let all = snapshot.all::<ProjectKind>().into_iter();
    // A repository that is away for now stays, so that no proposal for it is taken for gone.
    let mut roots: BTreeMap<String, Place> = all
        .filter_map(|file| {
            let Origin::Root(Root::Repository(root)) = &file.origin else {
                return None;
            };
            let place = Place {
                project: file.definition.id,
                folder: root.clone(),
                workspace: None,
            };
            Some((key_of(root)?, place))
        })
        .collect();
    let of_the_home: BTreeSet<_> = listed_by_the_home(files)
        .iter()
        .map(|one| one.workspace)
        .collect();
    let mut found = Vec::new();
    for one in files.folders(&snapshot) {
        let folder = PathBuf::from(one.folder.as_str());
        let root = key_of(&folder).and_then(|key| roots.remove(&key));
        if root.is_some() || of_the_home.contains(&one.workspace) {
            found.push(Place {
                project: one.project,
                folder,
                workspace: Some(one.workspace),
            });
        }
    }
    found.extend(roots.into_values());
    found
}

#[cfg(test)]
mod tests;
