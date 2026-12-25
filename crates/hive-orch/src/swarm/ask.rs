//! Whether an agent may start a worker, whether one that ended may go on, and whether the work of one may be
//! reviewed now.

use core::fmt;
use std::collections::BTreeSet;

use hive_core::id::AgentId;
use hive_core::name::{AgentName, MAX_LEN, RoleName};
use hive_core::spine::Hosting;
use hive_core::time::Timestamp;

use super::bounds::{Bounds, REVIEWS_MOST, RoleBound};
use super::team::{Call, Fact, Member, Part, Stands, Team};

/// How the run stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// It goes on.
    Goes,
    /// It is paused: nothing new starts until it is resumed.
    Paused,
    /// It was told to stop: nothing of it starts any more.
    Stopping,
    /// It ended.
    Ended,
}

/// How a worker is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Through Hive's own tool, which starts a session of its own.
    Tool,
    /// By the native spawn of the harness, which runs the worker in the session of the agent that asks.
    Native,
}

/// A worker that an agent asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ask<'a> {
    /// The agent that asks. The daemon knows it by the session and never by what the request says.
    pub by: AgentId,
    /// The role that it asks for, or `None` where the request names none that is a name of Hive.
    pub role: Option<&'a RoleName>,
    /// How it asks.
    pub way: Way,
    /// The call by which it asks, where the way is native. Where the answer was lost, the harness's hook asks
    /// again for the same call. No place has to be free for a call that holds one already, but a run that was
    /// paused or stopped since, or whose time is over, refuses it.
    pub call: Option<&'a Call>,
}

/// A worker that may start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Granted {
    /// Its role.
    pub role: RoleName,
    /// Its name within the run, `<role>-<n>`, which no agent of the run had before. `None` for a native
    /// spawn, whose worker the harness names, and names as it likes.
    pub name: Option<AgentName>,
    /// How deep it stands: 1 below the coordinator, and the most that it may be where that is not sure.
    pub depth: u32,
    /// How it is hosted.
    pub hosting: Hosting,
    /// Whether it gets a worktree of its own.
    pub worktree: bool,
}

/// A bound of a number that is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Full {
    /// The most that it allows.
    pub most: u32,
    /// How many there are now. For the depth, how deep the worker would stand.
    pub now: u32,
    /// By how much `now` might be lower, since the log does not tell: workers whose role is not known, or
    /// the levels between the deepest that the agent may stand and the least deep.
    pub unknown: u32,
    /// How many of them said that they are done and wait for the person, since the swarm may not have their work
    /// reviewed any more ([`NoReview::TooOften`], [`NoReview::NoResult`]).
    pub for_person: u32,
}

/// What helps an agent that finds every place taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    /// To wait for one of the workers, as the coordinator does.
    Wait,
    /// To go on with its own work, and to ask again later: it is a worker itself and holds a place.
    GoOn,
    /// To do the work by itself: it and the agents above it hold every place, so none gets free while it
    /// waits.
    ByItself,
}

/// Why no worker starts. Shown, it says in one to three sentences which bound it is and what helps.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The run is paused.
    Paused,
    /// The run was told to stop.
    Stopping,
    /// The run ended.
    Ended,
    /// The time of the run for new workers is over.
    Until(Timestamp),
    /// The agent is not one that the run has.
    NotOfTheRun,
    /// The agent has ended.
    AskerEnded,
    /// The agent that asks reviews the work of another, and starts nobody.
    AskerReviews,
    /// The agent that asks said that it is done. It starts nobody unless its review finds something.
    AskerWaits,
    /// The swarm names no such role.
    NotNamed {
        /// The role that was asked for, where the request named one.
        role: Option<RoleName>,
        /// The roles that the swarm names.
        named: Vec<RoleName>,
    },
    /// The role is hosted otherwise than it was asked for.
    Hosting {
        /// The role.
        role: RoleName,
        /// How it is hosted.
        hosting: Hosting,
    },
    /// It would stand too deep.
    Depth(Full),
    /// The run started as many workers as it may over its whole life.
    Workers {
        /// The bound.
        full: Full,
        /// The spawns among them whose worker did not show, which may still come to nothing.
        unseen: u32,
    },
    /// As many workers of the role are at work as may be.
    Role {
        /// The role.
        role: RoleName,
        /// The bound.
        full: Full,
        /// What helps.
        then: Then,
    },
    /// As many workers are at work as may be.
    Concurrent {
        /// The bound.
        full: Full,
        /// What helps.
        then: Then,
    },
}

impl Refusal {
    /// Whether it does not help to ask again: the same request is refused for as long as the run goes on, or
    /// until the agent did the work by itself.
    pub fn lasts(&self) -> bool {
        match self {
            Self::Paused | Self::AskerWaits => false,
            Self::Workers { full, unseen } => full.now.saturating_sub(*unseen) >= full.most,
            Self::Role { then, .. } | Self::Concurrent { then, .. } => *then == Then::ByItself,
            Self::Stopping
            | Self::Ended
            | Self::Until(_)
            | Self::NotOfTheRun
            | Self::AskerEnded
            | Self::AskerReviews
            | Self::NotNamed { .. }
            | Self::Hosting { .. }
            | Self::Depth(_) => true,
        }
    }
}

/// `worker` or `workers`, as the number wants it.
fn workers(of: u32) -> &'static str {
    if of == 1 { "worker" } else { "workers" }
}

/// `is` or `are`, as the number wants it.
fn are(of: u32) -> &'static str {
    if of == 1 { "is" } else { "are" }
}

/// What is said of the workers that wait for the person, before what helps.
struct ForPerson(u32);

impl fmt::Display for ForPerson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            0 => Ok(()),
            1 => f.write_str(
                "1 of them is done, and waits for the person to decide what becomes of its work. ",
            ),
            more => write!(
                f,
                "{more} of them are done, and wait for the person to decide what becomes of their work. "
            ),
        }
    }
}

impl fmt::Display for Then {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Wait => "Wait until one is done. One of your session that was cut off counts until your turn ends.",
            Self::GoOn => "Go on with your own work and ask again later, or do it by yourself.",
            Self::ByItself => {
                "You and the agents above you hold every place, so none gets free while you wait. Do the work by yourself."
            }
        })
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Paused => f.write_str(
                "The run is paused, so no worker starts until the person resumes it.",
            ),
            Self::Stopping => f.write_str("The run was told to stop, so no worker starts any more."),
            Self::Ended => f.write_str("The run has ended, so no worker starts in it."),
            Self::Until(until) => write!(
                f,
                "The run started its workers until {until}. The workers that are there may finish. Do the rest by yourself."
            ),
            Self::NotOfTheRun => f.write_str("The run does not have the agent that asks."),
            Self::AskerEnded => f.write_str("The agent has ended, so nothing starts for it."),
            Self::AskerReviews => f.write_str(
                "An agent that reviews the work of another starts no worker. Do the review by yourself.",
            ),
            Self::AskerWaits => f.write_str(
                "You said that you are done, so you start no worker. You may ask again where the review of your work finds something.",
            ),
            Self::NotNamed { role, named } => {
                match role {
                    Some(role) => write!(f, "The swarm of this run names no role `{role}`.")?,
                    None => f.write_str("The request names no role of the swarm of this run.")?,
                }
                f.write_str(" It names ")?;
                for (at, name) in named.iter().enumerate() {
                    let before = if at == 0 { "" } else { ", " };
                    write!(f, "{before}`{name}`")?;
                }
                f.write_str(".")
            }
            Self::Hosting { role, hosting } => match hosting {
                Hosting::InSession => write!(
                    f,
                    "A worker of the role `{role}` runs in your own session. Start it with the harness's own tool for that."
                ),
                Hosting::OwnSession => write!(
                    f,
                    "A worker of the role `{role}` has a session of its own. Start it with Hive's tool `agent_start`."
                ),
            },
            Self::Depth(full) => {
                write!(
                    f,
                    "The worker would stand {} deep, and this run goes {} deep. ",
                    full.now, full.most
                )?;
                if full.unknown > 0 {
                    f.write_str("It is not sure how deep you stand, so the most that it may be counts. ")?;
                }
                f.write_str(
                    "Do the work by yourself, or give it back to the agent that started you.",
                )
            }
            Self::Workers { full, unseen } => {
                write!(
                    f,
                    "This run has started {} {} of the {} that it may start in all. ",
                    full.now,
                    workers(full.now),
                    full.most
                )?;
                if self.lasts() {
                    f.write_str("Give the work to one that is there, or do it by yourself.")
                } else {
                    write!(
                        f,
                        "{unseen} of them did not show yet. Ask again later: one that fails leaves its place."
                    )
                }
            }
            Self::Role { role, full, then } => {
                write!(
                    f,
                    "{} of at most {} {} of the role `{role}` {} at work. ",
                    full.now,
                    full.most,
                    workers(full.most),
                    are(full.now)
                )?;
                if full.unknown > 0 {
                    write!(
                        f,
                        "The role of {} of them is not known, so it counts for each role that it may be. ",
                        full.unknown
                    )?;
                }
                write!(f, "{}{then}", ForPerson(full.for_person))
            }
            Self::Concurrent { full, then } => write!(
                f,
                "{} of at most {} {} {} at work. {}{then}",
                full.now,
                full.most,
                workers(full.most),
                are(full.now),
                ForPerson(full.for_person)
            ),
        }
    }
}

impl core::error::Error for Refusal {}

/// Whether a worker may start at `now`, in a run that stands in `phase`.
///
/// A reason that lasts is said before one that passes, so that no agent waits for a place that it could not
/// take. The router and the budgets are asked after this, and only for a worker that is granted.
///
/// # Errors
///
/// The first bound that refuses it.
pub fn admit(
    bounds: &Bounds,
    team: &Team,
    phase: Phase,
    ask: &Ask<'_>,
    now: Timestamp,
) -> Result<Granted, Refusal> {
    match phase {
        Phase::Goes | Phase::Paused => {}
        Phase::Stopping => return Err(Refusal::Stopping),
        Phase::Ended => return Err(Refusal::Ended),
    }
    let of = bounds.fields();
    if now >= of.until {
        return Err(Refusal::Until(of.until));
    }
    let asker = team.member(ask.by).ok_or(Refusal::NotOfTheRun)?;
    if asker.stands == Stands::Ended {
        return Err(Refusal::AskerEnded);
    }
    if team.reviews(ask.by).is_some() {
        return Err(Refusal::AskerReviews);
    }
    let bound = ask
        .role
        .and_then(|role| bounds.role(role))
        .ok_or_else(|| Refusal::NotNamed {
            role: ask.role.cloned(),
            named: of.roles.iter().map(|bound| bound.role.clone()).collect(),
        })?;
    let hosting = match ask.way {
        Way::Tool => Hosting::OwnSession,
        Way::Native => Hosting::InSession,
    };
    if bound.hosting != hosting {
        return Err(Refusal::Hosting {
            role: bound.role.clone(),
            hosting: bound.hosting,
        });
    }
    // Where nothing says how deep the agent stands, it may stand on the last level, or be the coordinator.
    let (least, most) = asker.depth.map_or((0, of.depth), |at| (at.least, at.most));
    let depth = most.saturating_add(1);
    if depth > of.depth {
        return Err(Refusal::Depth(Full {
            most: of.depth,
            now: depth,
            unknown: most.saturating_sub(least),
            for_person: 0,
        }));
    }
    // The place that this very call holds already is its own.
    let again = ask.way == Way::Native
        && (ask.call).is_some_and(|call| team.holds_call(call, ask.by, &bound.role));
    let full = if again {
        [None, None, None]
    } else {
        [
            workers_full(bounds, team),
            role_full(bounds, team, bound, ask.by),
            concurrent_full(bounds, team, ask.by),
        ]
    };
    if let Some(lasts) = full.iter().flatten().find(|refusal| refusal.lasts()) {
        return Err(lasts.clone());
    }
    if phase == Phase::Paused {
        return Err(Refusal::Paused);
    }
    if asker.stands == Stands::Waits {
        return Err(Refusal::AskerWaits);
    }
    if let Some(passes) = full.into_iter().flatten().next() {
        return Err(passes);
    }
    Ok(Granted {
        role: bound.role.clone(),
        name: (ask.way == Way::Tool).then(|| name_of(&bound.role, team)),
        depth,
        hosting,
        worktree: bound.worktree,
    })
}

/// The refusal where the run started as many workers as it may.
fn workers_full(bounds: &Bounds, team: &Team) -> Option<Refusal> {
    let (most, now) = (bounds.fields().workers, team.ever());
    (now >= most).then(|| Refusal::Workers {
        full: Full {
            most,
            now,
            unknown: 0,
            for_person: 0,
        },
        unseen: team.unseen(),
    })
}

/// The refusal where no place of a role is free for `by`.
fn role_full(bounds: &Bounds, team: &Team, bound: &RoleBound, by: AgentId) -> Option<Refusal> {
    let of = team.of_role(bound);
    (of.now >= bound.most).then(|| Refusal::Role {
        role: bound.role.clone(),
        full: Full {
            most: bound.most,
            now: of.now,
            unknown: of.unknown,
            for_person: for_person(bounds, team, Some(bound)),
        },
        then: then(team, by, team.all_of_role_held_by(by, bound)),
    })
}

/// The refusal where no place is free for `by`.
fn concurrent_full(bounds: &Bounds, team: &Team, by: AgentId) -> Option<Refusal> {
    let (most, now) = (bounds.fields().concurrent, team.at_once());
    (now >= most).then(|| Refusal::Concurrent {
        full: Full {
            most,
            now,
            unknown: 0,
            for_person: for_person(bounds, team, None),
        },
        then: then(team, by, team.all_held_by(by)),
    })
}

/// How many workers hold a place, of a role or of all, and wait for the person.
fn for_person(bounds: &Bounds, team: &Team, bound: Option<&RoleBound>) -> u32 {
    let waits = |agent: AgentId, member: &Member| {
        let mut by = member.role.iter().flat_map(|role| bounds.reviewers(role));
        by.any(|by| {
            let answer = review(team, Phase::Goes, agent, by, AskedBy::Swarm);
            matches!(answer, Err(NoReview::TooOften(_) | NoReview::NoResult(_)))
        })
    };
    team.that_wait(bound, waits)
}

/// What helps an agent that finds every place taken, where `alone` is whether it and those above it hold
/// them all.
fn then(team: &Team, by: AgentId, alone: bool) -> Then {
    match team.member(by).map(|one| one.part) {
        None | Some(Part::Coordinator) => Then::Wait,
        Some(_) if alone => Then::ByItself,
        Some(_) => Then::GoOn,
    }
}

/// Whether an agent that ended, or that said it is done, may work again, in a run that stands in `phase`.
///
/// The daemon asks it before it sends a prompt to such an agent. One that holds its place has it. One that
/// ended gave it back, and needs a free one, as a worker that starts does. It is no new worker, so neither
/// the time for new ones holds it nor the number of the workers in all.
///
/// A native worker goes on where an agent of its session sends it a message, so the daemon asks this before it
/// lets that through. The message that is let through takes the place at once ([`Fact::GoesOn`]).
///
/// # Errors
///
/// The first bound that refuses it.
pub fn goes_on(bounds: &Bounds, team: &Team, phase: Phase, agent: AgentId) -> Result<(), Refusal> {
    match phase {
        Phase::Goes => {}
        Phase::Paused => return Err(Refusal::Paused),
        Phase::Stopping => return Err(Refusal::Stopping),
        Phase::Ended => return Err(Refusal::Ended),
    }
    let member = team.member(agent).ok_or(Refusal::NotOfTheRun)?;
    if let Part::Native { session, .. } = member.part
        && team.is_over(session)
    {
        // It has no session of its own to go on in.
        return Err(Refusal::AskerEnded);
    }
    let mut then = team.clone();
    then.apply(&Fact::GoesOn(agent), Timestamp::MAX);
    let of = bounds.fields();
    for bound in &of.roles {
        let (now, then) = (team.of_role(bound), then.of_role(bound));
        if then.now > bound.most && then.now > now.now {
            return Err(Refusal::Role {
                role: bound.role.clone(),
                full: Full {
                    most: bound.most,
                    now: now.now,
                    unknown: now.unknown,
                    for_person: for_person(bounds, team, Some(bound)),
                },
                then: Then::Wait,
            });
        }
    }
    let (now, then) = (team.at_once(), then.at_once());
    if then > now && then > of.concurrent {
        return Err(Refusal::Concurrent {
            full: Full {
                most: of.concurrent,
                now,
                unknown: 0,
                for_person: for_person(bounds, team, None),
            },
            then: Then::Wait,
        });
    }
    Ok(())
}

/// Who asks for a review.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AskedBy {
    /// The swarm, which names who checks whom.
    Swarm,
    /// The person, who asks for one more after the swarm may not. The count begins anew with it.
    Person,
}

/// A review that may start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Review {
    /// The role that reviews.
    pub by: RoleName,
    /// The name of the reviewer within the run.
    pub name: AgentName,
    /// The parent of the reviewer: that of the worker, who reads what it found. `None` where a step or a
    /// template started the worker.
    pub parent: Option<AgentId>,
}

/// Why no review of a worker starts. Shown, it says in one or two sentences why, and what helps.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NoReview {
    /// The run is paused, stops or has ended.
    Phase(Phase),
    /// The worker is none of the run, or it did not say that it is done.
    NotDone,
    /// Its work is reviewed already.
    GoesOn(AgentId),
    /// The role looked at the work that it last said is done, and found nothing. The review holds.
    Held(RoleName),
    /// The work came back with findings as often as it may. The person decides, and may ask for one more.
    TooOften(RoleName),
    /// As many reviewers in all ended without a result as may. The person decides, and may ask for one more.
    NoResult(RoleName),
}

impl fmt::Display for NoReview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // A phase that goes on refuses no review.
            Self::Phase(Phase::Goes | Phase::Paused) => {
                f.write_str("The run is paused, so no review starts until the person resumes it.")
            }
            Self::Phase(Phase::Stopping) => {
                f.write_str("The run was told to stop, so no review starts any more.")
            }
            Self::Phase(Phase::Ended) => {
                f.write_str("The run has ended, so no review starts in it.")
            }
            Self::NotDone => {
                f.write_str("No agent of the run that said it is done waits for this review.")
            }
            Self::GoesOn(_) => f.write_str("The work is being reviewed already."),
            Self::Held(by) => write!(
                f,
                "`{by}` looked at the work and found nothing, so no other review of it by that role starts by itself."
            ),
            Self::TooOften(by) => write!(
                f,
                "The work came back with findings from `{by}` {REVIEWS_MOST} times, which is as often as it may. The person decides what becomes of it, and may ask for one more review."
            ),
            Self::NoResult(by) => write!(
                f,
                "{REVIEWS_MOST} reviewers of the role `{by}` ended without a result, so no other one starts by itself. The person decides what becomes of the work, and may ask for one more review."
            ),
        }
    }
}

impl core::error::Error for NoReview {}

/// The reviewer of a worker that said it is done, for the check by the role `by`. It works in the place of
/// the worker, so no place has to be free, and the time for new workers does not hold it: what began may be
/// brought to its end.
///
/// Work that comes back with findings as often as it may stays with the person, and so does work whose
/// reviewers end without a result. The daemon raises that with the person, whose word is the way out
/// ([`AskedBy::Person`]).
///
/// Work in which a role found nothing is not looked at by that role again. So a daemon that was ended between
/// the end of a review and that of the worker finds which of the checks held.
///
/// # Errors
///
/// The reason why no review starts.
pub fn review(
    team: &Team,
    phase: Phase,
    worker: AgentId,
    by: &RoleName,
    asked_by: AskedBy,
) -> Result<Review, NoReview> {
    if phase != Phase::Goes {
        return Err(NoReview::Phase(phase));
    }
    let reviewed = team.member(worker).ok_or(NoReview::NotDone)?;
    if reviewed.stands != Stands::Waits || reviewed.part == Part::Coordinator {
        return Err(NoReview::NotDone);
    }
    if let Some(reviewer) = team.reviewer_of(worker) {
        return Err(NoReview::GoesOn(reviewer));
    }
    if asked_by == AskedBy::Swarm {
        let reviews = team.reviews_of(worker, by);
        if reviews.held > 0 {
            return Err(NoReview::Held(by.clone()));
        }
        if reviews.findings >= REVIEWS_MOST {
            return Err(NoReview::TooOften(by.clone()));
        }
        if reviews.without >= REVIEWS_MOST {
            return Err(NoReview::NoResult(by.clone()));
        }
    }
    let parent = match reviewed.part {
        Part::Own { parent } | Part::Native { parent, .. } => Some(parent),
        Part::Coordinator | Part::Apart => None,
    };
    Ok(Review {
        by: by.clone(),
        name: name_of(by, team),
        parent,
    })
}

/// The name of the next agent of a role: the role, cut where the whole would be too long, and the number
/// behind the highest that the run gave under it. A name is never given twice, also after its agent ended.
/// A harness names its native workers as it likes and may give one name twice, and the number here is above
/// those as well.
fn name_of(role: &RoleName, team: &Team) -> AgentName {
    // A role is ASCII, so it is cut between two characters. Ten digits hold every number.
    let stem = &role.as_str()[..role.as_str().len().min(MAX_LEN - "-4294967295".len())];
    let taken: BTreeSet<u32> = team
        .members()
        .filter_map(|(_, member)| {
            let number = member.name.as_str().strip_prefix(stem)?.strip_prefix('-')?;
            number.parse().ok()
        })
        .collect();
    let next = match taken.last() {
        None => Some(1),
        Some(last) => last.checked_add(1),
    };
    // A harness may name a worker with the highest number there is. Then the first free one is taken.
    let next = next.or_else(|| (1..u32::MAX).find(|number| !taken.contains(number)));
    let name = format!("{stem}-{}", next.unwrap_or(u32::MAX));
    name.parse()
        .expect("a role, a hyphen and a number are a name")
}
