//! The team of a run: the agents that the log knows in it, and the places that they hold.
//!
//! A [`Team`] is made of [`Fact`]s in the order of the log, each with the time of its event, and of nothing
//! else, so a daemon that starts again has the same one. A fact is never refused: what a harness reports has
//! happened, whether a bound let it or not, and it holds a place from then on. A fact that comes twice changes
//! nothing.
//!
//! A harness reports each worker in its session by a process of its own, so one report may overtake another.
//! What is told late of such a worker is known by its time: a start from before the last moment at which
//! nothing ran in the session is that of a worker that is over. Of an agent with a session of its own Hive
//! writes the facts itself, and their order in the log is the one that counts.
//!
//! What the log does not tell counts against the bound. A worker of a role that is not known counts for
//! every role that it could have, and an agent of which it is not sure how deep it stands counts as deep as
//! it may be.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::tool::ToolOutcome;
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::name::{AgentName, RoleName};
use hive_core::spine::Hosting;
use hive_core::time::Timestamp;

use super::bounds::RoleBound;
use super::native::{Origin, Spawns};

/// The call by which an agent spawns a worker natively: the session of the harness and its id of the call.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Call {
    /// The session in which the call was made.
    pub session: SessionId,
    /// The harness's own id of the call.
    pub harness_id: ExternalId,
}

/// What an agent is in its run, by what its start says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// The coordinator, which holds no place: neither an agent, nor a step, nor a template started it.
    Coordinator,
    /// A worker with a session of its own.
    Own {
        /// The agent that started it, or for a reviewer the parent of the worker that it reviews.
        parent: AgentId,
    },
    /// A worker that a harness started inside a session.
    Native {
        /// The session.
        session: SessionId,
        /// The parent that the harness names: the agent of the session, also where a worker in it asked.
        parent: AgentId,
    },
    /// An agent that a step or a template started. It names no parent, so nobody knows how deep it stands.
    Apart,
}

impl Member {
    /// It stands otherwise from `at` on.
    fn turns(&mut self, stands: Stands, at: Timestamp) {
        (self.stands, self.since) = (stands, at);
    }
}

impl Part {
    /// How it is hosted.
    pub fn hosting(self) -> Hosting {
        match self {
            Self::Native { .. } => Hosting::InSession,
            Self::Coordinator | Self::Own { .. } | Self::Apart => Hosting::OwnSession,
        }
    }
}

/// Something that the log says of a run, as the bounds read it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fact {
    /// A native spawn was let through. It holds a place from now on.
    SpawnLet {
        /// The call.
        call: Call,
        /// The agent that made it.
        by: AgentId,
        /// The role that was let through.
        role: RoleName,
    },
    /// The call of a native spawn is over. One that went well gives nothing back: its worker works, or shows
    /// later where it runs in the background. The end of any other gives its place back, once it is sure
    /// which one that is.
    SpawnOver {
        /// The call.
        call: Call,
        /// How it ended.
        outcome: ToolOutcome,
    },
    /// An agent started.
    Started {
        /// The agent.
        agent: AgentId,
        /// Its name.
        name: AgentName,
        /// Its role, where it has one of Hive. For a native worker, the role that the harness's word for its
        /// type names ([`Bounds::named`](super::Bounds::named)): it finds the spawn of the worker, which
        /// alone says its role.
        role: Option<RoleName>,
        /// What it is in the run.
        part: Part,
    },
    /// The review of a worker began.
    ReviewStarted {
        /// The worker.
        worker: AgentId,
        /// The agent that reviews, which started in the same step.
        reviewer: AgentId,
        /// The role that reviews.
        by: RoleName,
        /// Whether the person asked for one more. The count of reviews begins anew with it.
        person: bool,
    },
    /// A reviewer came to its end with a result. With findings the worker works again, unless another reviewer
    /// began after this one: that one says what becomes of the work.
    ReviewFinished {
        /// The agent that reviewed.
        reviewer: AgentId,
        /// Whether it found something.
        findings: bool,
    },
    /// An agent said that it is done, and its work waits for a review.
    SaysDone(AgentId),
    /// An agent works again, after an end that did not stand.
    ///
    /// To a native worker that ended an agent may send a message. Then it comes with the message that was let
    /// through ([`goes_on`](super::goes_on)), so that two messages in one turn never take one place. A rule may
    /// also refuse its stop, of which nobody asks. Then it is the first act of the worker after its end: until that
    /// act its place is free, and another may have taken it. The log keeps the first stop of a worker and no second
    /// one, so the place that it then holds is given back with [`Fact::NothingRuns`] or with its session. An act
    /// from before its end is known by its time and changes nothing.
    GoesOn(AgentId),
    /// An agent ended. The end of a native worker from before it went on is known by its time and changes nothing.
    Ended(AgentId),
    /// A turn of the session's own agent ended, and the harness says that no worker runs on in the session. With
    /// it ends every native worker that worked before, and every spawn whose worker did not show, whatever became
    /// of its call. The session goes on.
    ///
    /// It comes only where the harness says so. A turn that was cut off says nothing, and neither does one whose
    /// end names a worker, or work of a kind that may be one.
    NothingRuns(SessionId),
    /// A session is over, or was given as lost, and with it every worker inside it and every call of it.
    SessionOver(SessionId),
    /// A session that was over goes on. The workers that were inside it do not come back by themselves.
    SessionGoesOn(SessionId),
}

/// How an agent stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    /// It works, or it may at any time.
    Works,
    /// It said that it is done, and its work is reviewed.
    Waits,
    /// It ended.
    Ended,
}

/// How deep an agent stands: 0 for the coordinator, 1 for a worker that it started.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Depth {
    /// The least that it may be.
    pub least: u32,
    /// The most that it may be, which counts.
    pub most: u32,
}

/// An agent of the team.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Member {
    /// What it is in the run.
    pub part: Part,
    /// Its name.
    pub name: AgentName,
    /// Its role, where the log tells it.
    pub role: Option<RoleName>,
    /// How deep it stands, or `None` where the log does not tell at all.
    pub depth: Option<Depth>,
    /// How it stands.
    pub stands: Stands,
    /// The agents of which one started it.
    above: Vec<AgentId>,
    /// Since when it stands so.
    since: Timestamp,
    /// How many reviews the run had when it last said that it is done. Those that came later look at this work.
    done_at: usize,
}

/// A review of a worker.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Reviewed {
    worker: AgentId,
    reviewer: AgentId,
    by: RoleName,
    person: bool,
    /// Whether it found something, once it came to its end with a result.
    findings: Option<bool>,
}

/// How the reviews of a worker by one role ended, since the person last asked for one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reviews {
    /// Those that came back with findings.
    pub findings: u32,
    /// Those whose reviewer ended without a result.
    pub without: u32,
    /// Those that found nothing in the work that the worker last said is done.
    pub held: u32,
}

/// How many workers count for a role.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OfRole {
    /// All that count.
    pub now: u32,
    /// Those of them that may be of another role, which the log does not tell.
    pub unknown: u32,
}

/// The team of a run (the module doc).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Team {
    members: BTreeMap<AgentId, Member>,
    /// The native spawns, by their session.
    spawns: BTreeMap<SessionId, Spawns>,
    /// The calls that were told, so that one that is told again holds no place.
    calls: BTreeSet<Call>,
    /// The reviews, in their order.
    reviews: Vec<Reviewed>,
    /// The agents whose end came before their start, and when they ended.
    ended: BTreeMap<AgentId, Timestamp>,
    /// The sessions that are over.
    over: BTreeSet<SessionId>,
    /// When nothing ran in a session for the last time that is known, as its end or its harness says.
    quiet: BTreeMap<SessionId, Timestamp>,
    /// The spawns that were over before their worker showed. Each may have started one, which counts among all
    /// that the run ever started.
    lost: BTreeMap<SessionId, u32>,
}

impl Team {
    /// Takes a fact in, which happened at `at` by the clock of its source.
    ///
    /// The log may replace an event by a better word on the same thing: a call that was closed as refused, since
    /// its own end was not told yet, gets that end later. What was told of the first then never was. So whoever
    /// feeds a team makes it anew from the log where an event takes the place of another, and has the same one
    /// as a daemon that starts then.
    pub fn apply(&mut self, fact: &Fact, at: Timestamp) {
        match fact {
            Fact::SpawnLet { call, by, role } => {
                if self.calls.insert(call.clone()) {
                    self.over.remove(&call.session);
                    let spawns = self.spawns.entry(call.session).or_default();
                    spawns.let_through(call.harness_id.clone(), *by, role.clone(), at);
                }
            }
            Fact::SpawnOver { call, outcome } => {
                let ran = match outcome {
                    // Its worker holds the place, whether it showed already or not.
                    ToolOutcome::Ok => return,
                    ToolOutcome::Refused => false,
                    ToolOutcome::Failed | ToolOutcome::Interrupted => true,
                };
                self.calls.insert(call.clone());
                self.in_session(call.session, |spawns| {
                    spawns.gave_up(&call.harness_id, ran, at);
                });
            }
            Fact::Started {
                agent,
                name,
                role,
                part,
            } => self.started(*agent, name, role.as_ref(), *part, at),
            Fact::ReviewStarted {
                worker,
                reviewer,
                by,
                person,
            } => {
                if self.review_by(*reviewer).is_none() {
                    self.reviews.push(Reviewed {
                        worker: *worker,
                        reviewer: *reviewer,
                        by: by.clone(),
                        person: *person,
                        findings: None,
                    });
                }
            }
            Fact::ReviewFinished { reviewer, findings } => {
                let mut reviews = self.reviews.iter_mut();
                let of = reviews.find(|one| one.reviewer == *reviewer && one.findings.is_none());
                let Some(review) = of else {
                    return;
                };
                review.findings = Some(*findings);
                let worker = review.worker;
                // Where another reviewer looks at the work by now, that one says what becomes of it.
                let mut of_worker = self.reviews.iter().filter(|one| one.worker == worker);
                let last = of_worker.next_back();
                if *findings
                    && last.is_some_and(|last| last.reviewer == *reviewer)
                    && let Some(worker) = self.members.get_mut(&worker)
                    && worker.stands == Stands::Waits
                {
                    worker.turns(Stands::Works, at);
                }
            }
            Fact::SaysDone(agent) => {
                if let Some(member) = self.members.get_mut(agent)
                    && member.stands == Stands::Works
                {
                    member.turns(Stands::Waits, at);
                    member.done_at = self.reviews.len();
                }
            }
            Fact::GoesOn(agent) => self.goes_on(*agent, at),
            Fact::Ended(agent) => {
                let Some(member) = self.members.get_mut(agent) else {
                    self.ended.entry(*agent).or_insert(at);
                    return;
                };
                if member.stands == Stands::Ended {
                    return;
                }
                // The word of the first end of a native worker, though it went on since.
                if matches!(member.part, Part::Native { .. }) && at < member.since {
                    return;
                }
                member.turns(Stands::Ended, at);
            }
            Fact::NothingRuns(session) => {
                let mut unseen = 0;
                self.in_session(*session, |spawns| unseen = spawns.rest(at));
                self.rests(*session, unseen, false, at);
            }
            Fact::SessionOver(session) => {
                self.over.insert(*session);
                let spawns = self.spawns.remove(session);
                let unseen = spawns.map_or(0, |spawns| spawns.unseen());
                self.rests(*session, unseen, true, at);
            }
            Fact::SessionGoesOn(session) => {
                self.over.remove(session);
            }
        }
    }

    /// Ends the native workers of a session that worked at `at` or before, or all of them where it is `over`, and
    /// counts the spawns that were given up without a worker.
    fn rests(&mut self, session: SessionId, unseen: usize, over: bool, at: Timestamp) {
        if unseen > 0 {
            *self.lost.entry(session).or_default() += count(unseen);
        }
        for member in self.members.values_mut() {
            let within = matches!(member.part, Part::Native { session: of, .. } if of == session);
            if within && member.stands != Stands::Ended && (over || member.since <= at) {
                member.turns(Stands::Ended, at);
            }
        }
        let quiet = self.quiet.entry(session).or_insert(at);
        *quiet = at.max(*quiet);
    }

    /// Takes in that an agent works again.
    fn goes_on(&mut self, agent: AgentId, at: Timestamp) {
        let Some(member) = self.members.get_mut(&agent) else {
            if self.ended.get(&agent).is_some_and(|ended| *ended <= at) {
                self.ended.remove(&agent);
            }
            return;
        };
        if let Part::Native { session, .. } = member.part {
            let quiet = self.quiet.get(&session).is_some_and(|quiet| at <= *quiet);
            if quiet || at < member.since || self.over.contains(&session) {
                return;
            }
        }
        member.turns(Stands::Works, at);
    }

    /// Takes the start of an agent in.
    fn started(
        &mut self,
        agent: AgentId,
        name: &AgentName,
        role: Option<&RoleName>,
        part: Part,
        at: Timestamp,
    ) {
        if self.members.contains_key(&agent) {
            return;
        }
        let ended = self.ended.remove(&agent);
        let mut origin = Origin::default();
        let over = match part {
            Part::Native { session, .. } => {
                self.in_session(session, |spawns| {
                    origin = spawns.showed(role, at);
                });
                let quiet = self.quiet.get(&session).is_some_and(|quiet| at <= *quiet);
                // The late word of a worker that is over. It came of none of the spawns that wait.
                let late = origin.by.is_empty() && (quiet || self.over.contains(&session));
                if late && let Some(lost) = self.lost.get_mut(&session) {
                    *lost = lost.saturating_sub(1);
                }
                late
            }
            _ => false,
        };
        let stands = if ended.is_some() || over {
            Stands::Ended
        } else {
            Stands::Works
        };
        let mut role = role.cloned();
        let above = match part {
            Part::Coordinator | Part::Apart => Vec::new(),
            Part::Own { parent } => vec![parent],
            Part::Native { session, parent } => {
                role = origin.role;
                if origin.by.is_empty() {
                    // Hive let no such spawn through, so any agent of the session may have asked for it.
                    let beside = self.members().filter(|(_, one)| {
                        matches!(one.part, Part::Native { session: of, .. } if of == session)
                    });
                    let mut any: Vec<_> = beside.map(|(agent, _)| agent).collect();
                    any.push(parent);
                    any
                } else {
                    origin.by.sort_unstable();
                    origin.by.dedup();
                    origin.by
                }
            }
        };
        let depth = match part {
            Part::Coordinator => Some(Depth { least: 0, most: 0 }),
            _ => self.below(&above),
        };
        let member = Member {
            part,
            name: name.clone(),
            role,
            depth,
            stands,
            above,
            since: ended.unwrap_or(at),
            done_at: 0,
        };
        self.members.insert(agent, member);
    }

    /// Changes what is held of the spawns of a session, and forgets it once nothing is left to be told.
    fn in_session(&mut self, session: SessionId, change: impl FnOnce(&mut Spawns)) {
        if let Some(spawns) = self.spawns.get_mut(&session) {
            change(spawns);
            if spawns.is_settled() {
                self.spawns.remove(&session);
            }
        }
    }

    /// How deep an agent stands that one of these started. `None` where nobody is known, or where it is not
    /// known how deep one of them stands.
    fn below(&self, above: &[AgentId]) -> Option<Depth> {
        let depths: Option<Vec<_>> = above.iter().map(|one| self.member(*one)?.depth).collect();
        let depths = depths?;
        Some(Depth {
            least: depths.iter().map(|one| one.least).min()?.saturating_add(1),
            most: depths.iter().map(|one| one.most).max()?.saturating_add(1),
        })
    }

    /// The agent, where the team has it.
    pub fn member(&self, agent: AgentId) -> Option<&Member> {
        self.members.get(&agent)
    }

    /// Every agent of the team, those that ended among them.
    pub fn members(&self) -> impl Iterator<Item = (AgentId, &Member)> {
        self.members.iter().map(|(agent, member)| (*agent, member))
    }

    /// Whether an agent is known and did not end.
    fn lives(&self, agent: AgentId) -> bool {
        self.member(agent)
            .is_some_and(|one| one.stands != Stands::Ended)
    }

    /// The review that an agent makes.
    fn review_by(&self, reviewer: AgentId) -> Option<&Reviewed> {
        self.reviews.iter().find(|one| one.reviewer == reviewer)
    }

    /// The worker whose work an agent reviews.
    pub fn reviews(&self, reviewer: AgentId) -> Option<AgentId> {
        self.review_by(reviewer).map(|one| one.worker)
    }

    /// The reviewer that looks at the work of `worker` now: one that did not end, whether its start is known
    /// already or not.
    pub fn reviewer_of(&self, worker: AgentId) -> Option<AgentId> {
        let of = self.reviews.iter().filter(|one| one.worker == worker);
        of.map(|one| one.reviewer).find(|one| {
            self.lives(*one) || !(self.members.contains_key(one) || self.ended.contains_key(one))
        })
    }

    /// How the reviews of `worker` by a role ended, since the person last asked for one.
    pub fn reviews_of(&self, worker: AgentId, by: &RoleName) -> Reviews {
        let mut reviews = Reviews::default();
        let done_at = self.member(worker).map_or(0, |one| one.done_at);
        let all = self.reviews.iter().enumerate();
        let of = all.filter(|(_, one)| one.worker == worker && one.by == *by);
        for (nth, review) in of {
            if review.person {
                reviews = Reviews::default();
            }
            match review.findings {
                Some(true) => reviews.findings += 1,
                Some(false) if nth >= done_at => reviews.held += 1,
                Some(false) => {}
                None if self.reviewer_of(worker) == Some(review.reviewer) => {}
                None => reviews.without += 1,
            }
        }
        reviews
    }

    /// The agents that are surely above an agent: whoever started it, and so on up. It ends where it is not
    /// known which of several it was.
    fn line(&self, agent: AgentId) -> BTreeSet<AgentId> {
        let mut line = BTreeSet::from([agent]);
        let mut at = agent;
        while let Some([above]) = self.member(at).map(|one| one.above.as_slice())
            && line.insert(*above)
        {
            at = *above;
        }
        line
    }

    /// Whether an agent holds a place of its own. Whoever is not the coordinator does until it ended, but for
    /// a worker whose reviewer is at work in its place.
    fn holds(&self, agent: AgentId, member: &Member) -> bool {
        member.part != Part::Coordinator
            && match member.stands {
                Stands::Works => true,
                Stands::Waits => {
                    let mut of = self.reviews.iter().filter(|one| one.worker == agent);
                    !of.any(|one| self.lives(one.reviewer))
                }
                Stands::Ended => false,
            }
    }

    /// Whether a call of `by` for a role was let through and holds a place still.
    pub(super) fn holds_call(&self, call: &Call, by: AgentId, role: &RoleName) -> bool {
        let spawns = self.spawns.get(&call.session);
        spawns.is_some_and(|spawns| spawns.holds(&call.harness_id, by, role))
    }

    /// Whether a session is over.
    pub(super) fn is_over(&self, session: SessionId) -> bool {
        self.over.contains(&session)
    }

    /// How many `waits` holds of, of all or of those that count for a role.
    pub(super) fn that_wait(
        &self,
        bound: Option<&RoleBound>,
        waits: impl Fn(AgentId, &Member) -> bool,
    ) -> u32 {
        let of = self.members().filter(|(agent, one)| {
            let counts = bound.is_none_or(|bound| self.counts_for(*agent, one, bound));
            counts && waits(*agent, one)
        });
        count(of.count())
    }

    /// Whether an agent is a worker that counts for a role: one that did not end, and whose role it is or may
    /// be. A reviewer that Hive started for a worker is none, since nobody asked for it.
    fn counts_for(&self, agent: AgentId, member: &Member, bound: &RoleBound) -> bool {
        member.part != Part::Coordinator
            && member.stands != Stands::Ended
            && self.reviews(agent).is_none()
            && match &member.role {
                Some(role) => *role == bound.role,
                None => member.part.hosting() == bound.hosting,
            }
    }

    /// The spawns that were let through and whose worker did not show.
    pub fn unseen(&self) -> u32 {
        count(self.spawns.values().map(Spawns::unseen).sum())
    }

    /// The places that are taken: the workers at once, and the spawns whose worker did not show.
    pub fn at_once(&self) -> u32 {
        let workers = self.members().filter(|(id, one)| self.holds(*id, one));
        count(workers.count()).saturating_add(self.unseen())
    }

    /// The workers of a role that did not end, and the spawns of it whose worker did not show.
    pub fn of_role(&self, bound: &RoleBound) -> OfRole {
        let workers = self.members();
        let workers = workers.filter(|(agent, one)| self.counts_for(*agent, one, bound));
        let unknown: Vec<_> = workers.map(|(_, one)| one.role.is_none()).collect();
        let waiting = self.spawns.values().map(|one| one.waiting(&bound.role));
        OfRole {
            now: count(unknown.len() + waiting.sum::<usize>()),
            unknown: count(unknown.iter().filter(|unknown| **unknown).count()),
        }
    }

    /// The workers that the run ever started, and the spawns whose worker did not show, also of a session that
    /// is over. The reviewers have a bound of their own, by the worker.
    ///
    /// A spawn whose call failed with no worker told of counts no more. Where its worker is told of after that,
    /// the worker counts from then on.
    pub fn ever(&self) -> u32 {
        let workers = self
            .members()
            .filter(|(agent, one)| one.part != Part::Coordinator && self.reviews(*agent).is_none());
        let lost = self.lost.values().sum::<u32>();
        count(workers.count())
            .saturating_add(self.unseen())
            .saturating_add(lost)
    }

    /// Whether every place is held by an agent and by those above it, so that none gets free while it waits.
    pub(super) fn all_held_by(&self, agent: AgentId) -> bool {
        let line = self.line(agent);
        let mut workers = self.members().filter(|(id, one)| self.holds(*id, one));
        self.unseen() == 0 && workers.all(|(id, _)| line.contains(&id))
    }

    /// The same of the places of a role.
    pub(super) fn all_of_role_held_by(&self, agent: AgentId, bound: &RoleBound) -> bool {
        let line = self.line(agent);
        let workers = self
            .members()
            .filter(|(id, one)| self.counts_for(*id, one, bound) && line.contains(id));
        count(workers.count()) == self.of_role(bound).now
    }
}

/// How many there are, as the number of a bound.
fn count(of: usize) -> u32 {
    u32::try_from(of).unwrap_or(u32::MAX)
}
