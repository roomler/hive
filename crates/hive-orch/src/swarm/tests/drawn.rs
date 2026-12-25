//! Drawn runs: whatever is asked for, in whatever order the harness reports it, and wherever the daemon was
//! ended in between, the workers at once never exceed a bound of the run.
//!
//! The model here is the harness and the person. It knows what really runs, which call each worker came of
//! and how deep it stands, and tells the log no more of that than a harness does: the agent of the session as
//! the parent of every worker in it, a word for the type of a worker or none, and each report late, with the
//! time at which it happened.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::strategy::config;
use proptest::collection::vec;
use proptest::prelude::*;

use super::*;

/// The roles of a drawn swarm, each with how it is hosted.
const ROLES: [(&str, Hosting); 4] = [
    ("researcher", Hosting::InSession),
    ("developer", Hosting::OwnSession),
    ("tester", Hosting::OwnSession),
    ("scout", Hosting::InSession),
];

/// A request for a worker, and how the worker of a native spawn is reported.
#[derive(Clone, Copy, Debug)]
struct Asks {
    by: u8,
    /// Which of the roles, as their place in [`ROLES`].
    role: usize,
    /// Whether it runs in the background, so that its call is over at its launch.
    behind: bool,
    /// Whether the harness has a word for its type that names the role.
    named: bool,
    /// How long after the answer it begins, so that one that was let through later may begin before it.
    slow: u8,
}

/// One thing that happens. The numbers choose among those that are there at that time.
#[derive(Clone, Copy, Debug)]
enum Happens {
    /// An agent asks for a worker.
    Asks(Asks),
    /// The daemon is ended after it answered and before the log held anything of it.
    AsksAndIsLost(Asks),
    /// The next report of one of the workers arrives.
    Tells(u8),
    /// A native spawn fails, or is refused, and no worker of it ever ran.
    FailsAtOnce { call: u8, refused: bool },
    /// A native worker is cut off. The harness may leave out its end, and does so for one that nobody waits for.
    /// The end of the call of one that is waited for may be told before its start.
    IsCutOff {
        worker: u8,
        silent: bool,
        overtakes: bool,
    },
    /// The turn of an agent with a session of its own ends well. The harness says whether a worker runs on.
    TurnEnds(u8),
    /// An agent says that it is done.
    SaysDone(u8),
    /// The daemon starts the review of an agent, on the word of the swarm or of the person. A template may be
    /// what starts the reviewer.
    Reviews {
        worker: u8,
        person: bool,
        by_template: bool,
    },
    /// A reviewer ends, with findings, without any, or with no result.
    Reviewed {
        reviewer: u8,
        findings: Option<bool>,
    },
    /// An agent says that it is done, and its review finds something, all at once.
    ComesBack(u8),
    /// An agent ends.
    Ends(u8),
    /// The person sends a prompt to an agent that ended or waits, or an agent a message to a native worker that
    /// ended.
    Wakes(u8),
    /// An agent gets a new session, and what ran in the old one ends with it.
    Rotates(u8),
    /// The run is paused, or resumed.
    Pauses(bool),
    /// Time goes by.
    Later,
    /// A fact comes again that stands in the log once.
    Again(u8),
    /// The daemon starts again, and reads the log.
    Restarts,
}

fn asks() -> impl Strategy<Value = Asks> {
    // A native worker is twice as likely, since what a harness reports of those is what is hard to tell.
    let role = prop_oneof![Just(0), Just(3), Just(0), Just(3), Just(1), Just(2)];
    (any::<u8>(), role, any::<bool>(), any::<u8>()).prop_map(|(by, role, behind, named)| Asks {
        by,
        role,
        behind,
        named: named % 3 != 0,
        slow: [0, 0, 1, 2, 4][usize::from(named / 3) % 5],
    })
}

fn happens() -> impl Strategy<Value = Happens> {
    let which = any::<u8>;
    let is = any::<bool>;
    prop_oneof![
        16 => asks().prop_map(Happens::Asks),
        1 => asks().prop_map(Happens::AsksAndIsLost),
        14 => which().prop_map(Happens::Tells),
        2 => (which(), is()).prop_map(|(call, refused)| Happens::FailsAtOnce { call, refused }),
        2 => (which(), is(), is()).prop_map(|(worker, silent, overtakes)| Happens::IsCutOff {
            worker,
            silent,
            overtakes,
        }),
        2 => which().prop_map(Happens::TurnEnds),
        3 => which().prop_map(Happens::SaysDone),
        4 => (which(), which(), is()).prop_map(|(worker, person, by_template)| Happens::Reviews {
            worker,
            person: person % 4 == 0,
            by_template,
        }),
        4 => (which(), which()).prop_map(|(reviewer, how)| Happens::Reviewed {
            reviewer,
            findings: [Some(true), Some(true), Some(false), None][usize::from(how % 4)],
        }),
        6 => which().prop_map(Happens::ComesBack),
        4 => which().prop_map(Happens::Ends),
        3 => which().prop_map(Happens::Wakes),
        1 => which().prop_map(Happens::Rotates),
        1 => is().prop_map(Happens::Pauses),
        2 => Just(Happens::Later),
        1 => which().prop_map(Happens::Again),
        1 => Just(Happens::Restarts),
    ]
}

/// Bounds small enough that a story reaches each of them.
fn drawn_bounds() -> impl Strategy<Value = Bounds> {
    let numbers = (1..=3_u32, 1..=5_u32, 1..=14_u32);
    (numbers, vec(1..=3_u32, ROLES.len())).prop_map(|((depth, concurrent, workers), most)| {
        let roles = ROLES.iter().zip(most);
        Bounds::new(BoundsFields {
            depth,
            concurrent,
            workers,
            until: at(UNTIL),
            roles: roles
                .map(|((role, hosting), most)| bound(role, most, *hosting, false))
                .collect(),
            verify: vec![Verify {
                on: role("developer"),
                by: role("reviewer"),
            }],
        })
        .expect("bounds")
    })
}

/// How an agent of the model stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Is {
    Works,
    Waits,
    Gone,
}

/// The call of a native worker, as the harness knows it.
#[derive(Clone, Debug)]
struct Called {
    call: Call,
    behind: bool,
    /// The session's agent, which the harness names as the parent.
    host: u8,
}

/// An agent as it really is.
#[derive(Clone, Debug)]
struct One {
    n: u8,
    is: Is,
    role: &'static str,
    depth: u32,
    /// The number of its session, or of the one that it runs in.
    session: u8,
    called: Option<Called>,
    reviews: Option<u8>,
    /// Whether it gave the result of its review, which it does once.
    gave: bool,
    /// Whether it went on after its end. No event tells its second one.
    again: bool,
    /// Whether its call was over before anybody was told that it began.
    overtaken: bool,
    /// When it began.
    began: i64,
}

/// A run: what really happens, the log, and the daemon's team over it.
struct Run {
    bounds: Bounds,
    log: Vec<(i64, Fact)>,
    team: Team,
    all: Vec<One>,
    /// The reports that did not arrive yet, each with its agent and with when it happened. Those of one worker
    /// keep their order, but for the end of a call in the background, which runs beside the start of its worker.
    late: Vec<(u8, i64, Fact)>,
    /// The time of what happens.
    clock: i64,
    names: BTreeSet<AgentName>,
    calls: u8,
    sessions: u8,
    phase: Phase,
    now: i64,
    /// The sessions in which something happened of which no event tells enough, and when. The team may then hold
    /// a place more than are taken, until nothing runs in the session.
    vague: BTreeMap<u8, i64>,
    /// Requests that were refused for as long as the run goes on.
    refused: Vec<(u8, &'static str)>,
    reached: BTreeSet<&'static str>,
}

impl Run {
    fn new(bounds: Bounds) -> Self {
        let coordinator = One {
            n: 0,
            is: Is::Works,
            role: "coordinator",
            depth: 0,
            session: 0,
            called: None,
            reviews: None,
            gave: false,
            again: false,
            overtaken: false,
            began: 0,
        };
        let mut run = Self {
            bounds,
            log: Vec::new(),
            team: Team::default(),
            all: vec![coordinator],
            late: Vec::new(),
            clock: 0,
            names: BTreeSet::new(),
            calls: 0,
            sessions: 1,
            phase: Phase::Goes,
            now: 0,
            vague: BTreeMap::new(),
            refused: Vec::new(),
            reached: BTreeSet::new(),
        };
        run.write(started(0, None, "coordinator"));
        run
    }

    /// Writes a fact that happens now into the log, from which the team follows.
    fn write(&mut self, fact: Fact) {
        self.write_at(self.clock, fact);
    }

    /// Writes one that happened then.
    fn write_at(&mut self, clock: i64, fact: Fact) {
        self.team.apply(&fact, at(clock));
        self.log.push((clock, fact));
    }

    /// A fact of an agent that happens now, and is told later.
    fn write_later(&mut self, of: u8, fact: Fact) {
        self.late.push((of, self.clock, fact));
    }

    /// The agents that `is` holds of, and the one of them that the number chooses.
    fn chosen(&self, number: u8, is: impl Fn(&One) -> bool) -> Option<One> {
        let of: Vec<_> = self.all.iter().filter(|one| is(one)).collect();
        (!of.is_empty()).then(|| of[usize::from(number) % of.len()].clone())
    }

    fn one(&mut self, n: u8) -> &mut One {
        &mut self.all[usize::from(n)]
    }

    /// Whether the log has the start of an agent.
    fn knows(&self, n: u8) -> bool {
        self.team.member(agent(n)).is_some()
    }

    /// What the team answers to a request, and whether that is right by what really runs.
    fn answers(&mut self, asks: Asks) -> Option<(One, &'static str, Granted)> {
        // A worker that is at work asks through a hook or a tool, which comes after its start.
        let by = self.chosen(asks.by, |one| one.is != Is::Gone && self.knows(one.n))?;
        let (of, hosting) = ROLES[asks.role];
        let way = match hosting {
            Hosting::InSession => Way::Native,
            Hosting::OwnSession => Way::Tool,
        };
        let role = role(of);
        let ask = Ask {
            by: agent(by.n),
            role: Some(&role),
            way,
            call: None,
        };
        let answer = admit(&self.bounds, &self.team, self.phase, &ask, at(self.now));
        let refusal = match answer {
            Ok(granted) => {
                assert_eq!((&granted.role, granted.hosting), (&role, hosting));
                assert!(granted.depth > by.depth, "{granted:?} of {by:?}");
                assert_eq!(granted.name.is_some(), way == Way::Tool);
                self.reached.insert("granted");
                return Some((by, of, granted));
            }
            Err(refusal) => refusal,
        };
        self.reached.insert(match &refusal {
            Refusal::Paused => "paused",
            Refusal::Until(_) => "until",
            Refusal::AskerReviews => "reviews",
            Refusal::AskerWaits => "waits",
            Refusal::Depth(full) if full.unknown > 0 => "depth, not sure",
            Refusal::Depth(_) => "depth",
            Refusal::Workers { .. } if refusal.lasts() => "workers",
            Refusal::Workers { .. } => "workers, not shown",
            Refusal::Role { full, .. } if full.unknown > 0 => "role, not known",
            Refusal::Role { then, .. } => match then {
                Then::ByItself => "role, by itself",
                Then::Wait | Then::GoOn => "role",
            },
            Refusal::Concurrent { then, .. } => match then {
                Then::ByItself => "at once, by itself",
                Then::Wait | Then::GoOn => "at once",
            },
            Refusal::Stopping
            | Refusal::Ended
            | Refusal::NotOfTheRun
            | Refusal::AskerEnded
            | Refusal::NotNamed { .. }
            | Refusal::Hosting { .. } => unreachable!("not drawn: {refusal}"),
        });
        match &refusal {
            Refusal::Role { then, .. } | Refusal::Concurrent { then, .. } => {
                // Whoever is told to wait has another one to wait for, and nobody below the coordinator is.
                assert_eq!(*then == Then::Wait, by.n == 0);
            }
            _ if refusal.lasts() => self.refused.push((by.n, of)),
            _ => {}
        }
        None
    }

    fn start(&mut self, one: One, fact: Fact) {
        if let Fact::Started { name, .. } = &fact {
            assert!(self.names.insert(name.clone()), "a name given twice");
        }
        self.all.push(one);
        self.write(fact);
    }

    /// The number of the next agent.
    fn next(&self) -> u8 {
        u8::try_from(self.all.len()).expect("a few agents")
    }

    fn new_session(&mut self) -> u8 {
        self.sessions += 1;
        self.sessions - 1
    }

    fn grants(&mut self, asks: Asks, by: &One, of: &'static str, granted: Granted) {
        let n = self.next();
        let mut one = One {
            n,
            is: Is::Works,
            role: of,
            depth: by.depth + 1,
            session: by.session,
            called: None,
            reviews: None,
            gave: false,
            again: false,
            overtaken: false,
            began: self.clock,
        };
        let Some(name) = granted.name else {
            // The harness starts the worker as soon as it has its answer.
            let call = call_in(by.session, self.calls);
            self.calls += 1;
            let role = granted.role;
            self.write(Fact::SpawnLet {
                call: call.clone(),
                by: agent(by.n),
                role: role.clone(),
            });
            // Where the answer was lost the hook asks once more, and gets the same one.
            let ask = Ask {
                by: agent(by.n),
                role: Some(&role),
                way: Way::Native,
                call: Some(&call),
            };
            let again = admit(&self.bounds, &self.team, self.phase, &ask, at(self.now));
            assert_eq!(again.map(|again| again.depth), Ok(granted.depth));
            let host = by.called.as_ref().map_or(by.n, |called| called.host);
            let start = native_in(by.session, n, host, asks.named.then_some(of));
            if asks.behind {
                let outcome = ToolOutcome::Ok;
                let over = Fact::SpawnOver {
                    call: call.clone(),
                    outcome,
                };
                self.write_later(n, over);
            }
            one.began += i64::from(asks.slow);
            if !asks.named {
                // Beside a spawn of another role it takes no place of one, and its own stays held.
                self.is_vague(by.session);
            }
            self.late.push((n, one.began, start));
            one.called = Some(Called {
                call,
                behind: asks.behind,
                host,
            });
            self.all.push(one);
            return;
        };
        one.session = self.new_session();
        let part = Part::Own {
            parent: agent(by.n),
        };
        let role = Some(granted.role);
        let agent = agent(n);
        self.start(
            one,
            Fact::Started {
                agent,
                name,
                role,
                part,
            },
        );
    }

    /// The end of the call of a worker that its agent waits for.
    fn call_ends(&mut self, one: &One, outcome: ToolOutcome) {
        if let Some(called) = &one.called
            && !called.behind
            && !one.again
        {
            let call = called.call.clone();
            self.write_later(one.n, Fact::SpawnOver { call, outcome });
        }
    }

    /// From now on nobody can tell everything of a session.
    fn is_vague(&mut self, session: u8) {
        self.vague.insert(session, self.clock);
    }

    /// The call of a worker is known to have failed, and nobody can tell whose worker another one is that
    /// showed in the same session.
    fn is_vague_beside(&mut self, n: u8) {
        let session = self.all[usize::from(n)].session;
        let beside = |other: &One| other.called.is_some() && other.session == session;
        if self.all.iter().any(|other| beside(other) && other.n != n) {
            self.is_vague(session);
        }
    }

    /// What runs in a session ends with it.
    fn session_ends(&mut self, session: u8) {
        for one in &mut self.all {
            if one.session == session && one.called.is_some() {
                self.clock = self.clock.max(one.began);
                one.is = Is::Gone;
            }
        }
        self.write(Fact::SessionOver(self::session(session)));
        self.vague.remove(&session);
    }

    /// The turn of an agent ends. Where no worker runs on in its session, the harness says so.
    fn turn_ends(&mut self, of: &One) {
        let mut all = self.all.iter();
        let runs = |one: &One| one.called.is_some() && one.session == of.session;
        if !all.any(|one| runs(one) && one.is != Is::Gone) {
            self.write_later(of.n, Fact::NothingRuns(session(of.session)));
        }
    }

    fn step(&mut self, happens: Happens) {
        self.clock += 1;
        match happens {
            Happens::Asks(asks) => {
                if let Some((by, of, granted)) = self.answers(asks) {
                    self.grants(asks, &by, of, granted);
                }
            }
            Happens::AsksAndIsLost(asks) => {
                let before = self.team.clone();
                self.answers(asks);
                assert_eq!(self.team, before, "an answer alone took a place");
            }
            Happens::Tells(number) => self.tells(number),
            Happens::FailsAtOnce { call, refused } => {
                let waits = |one: &One| {
                    one.is != Is::Gone
                        && !self.knows(one.n)
                        && one.called.as_ref().is_some_and(|called| !called.behind)
                };
                if let Some(one) = self.chosen(call, waits) {
                    self.one(one.n).is = Is::Gone;
                    self.late.retain(|(n, _, _)| *n != one.n);
                    self.call_ends(
                        &one,
                        if refused {
                            ToolOutcome::Refused
                        } else {
                            ToolOutcome::Failed
                        },
                    );
                }
            }
            Happens::IsCutOff {
                worker,
                silent,
                overtakes,
            } => {
                let native = |one: &One| {
                    one.is != Is::Gone && one.called.is_some() && (overtakes || self.knows(one.n))
                };
                if let Some(one) = self.chosen(worker, native) {
                    self.clock = self.clock.max(one.began);
                    let waited_for = |called: &Called| !called.behind && !one.again;
                    let waited_for = one.called.as_ref().is_some_and(waited_for);
                    self.one(one.n).is = Is::Gone;
                    if silent || !waited_for {
                        // Its place stays held until nothing runs in its session.
                        self.is_vague(one.session);
                        self.reached.insert(if waited_for {
                            "a worker that nobody heard of again"
                        } else {
                            "a worker behind its agent that nobody heard of again"
                        });
                    } else {
                        self.write_later(one.n, Fact::Ended(agent(one.n)));
                    }
                    if !waited_for {
                        // Its call is over since it began.
                    } else if !overtakes {
                        self.call_ends(&one, ToolOutcome::Interrupted);
                    } else if let Some(called) = one.called {
                        if !self.knows(one.n) {
                            self.one(one.n).overtaken = true;
                            self.reached.insert("a start after its call was cut off");
                        }
                        self.is_vague_beside(one.n);
                        self.write(Fact::SpawnOver {
                            call: called.call,
                            outcome: ToolOutcome::Interrupted,
                        });
                    }
                }
            }
            Happens::TurnEnds(number) => {
                let own = |one: &One| one.called.is_none() && one.is != Is::Gone;
                if let Some(one) = self.chosen(number, own) {
                    self.turn_ends(&one);
                }
            }
            Happens::SaysDone(number) => {
                self.says_done(number);
            }
            Happens::Reviews {
                worker,
                person,
                by_template,
            } => {
                if let Some(worker) = self.chosen(worker, |one| one.is == Is::Waits) {
                    self.starts_review(&worker, person, by_template);
                }
            }
            Happens::Reviewed { reviewer, findings } => {
                let reviews = |one: &One| one.reviews.is_some() && one.is != Is::Gone;
                if let Some(one) = self.chosen(reviewer, reviews) {
                    self.reviewed(&one, findings);
                }
            }
            Happens::ComesBack(number) => {
                if let Some(worker) = self.says_done(number)
                    && let Some(reviewer) = self.starts_review(&worker, false, false)
                {
                    self.reviewed(&reviewer, Some(true));
                }
            }
            Happens::Ends(number) => {
                let lives = |one: &One| one.n > 0 && one.is != Is::Gone && self.knows(one.n);
                if let Some(one) = self.chosen(number, lives) {
                    self.ends(one.n);
                }
            }
            Happens::Wakes(number) => self.wakes(number),
            Happens::Rotates(number) => {
                let own = |one: &One| one.called.is_none() && one.is != Is::Gone;
                if let Some(one) = self.chosen(number, own) {
                    self.session_ends(one.session);
                    let session = self.new_session();
                    self.one(one.n).session = session;
                    self.reached.insert("a second session");
                }
            }
            Happens::Pauses(paused) => {
                self.phase = if paused { Phase::Paused } else { Phase::Goes };
            }
            Happens::Later => self.now += UNTIL / 3,
            Happens::Again(number) => {
                let once = self.log.iter().filter(|(_, fact)| {
                    matches!(
                        fact,
                        Fact::SpawnLet { .. }
                            | Fact::NothingRuns(_)
                            | Fact::SpawnOver { .. }
                            | Fact::Started { .. }
                            | Fact::ReviewStarted { .. }
                            | Fact::ReviewFinished { .. }
                    )
                });
                let once: Vec<_> = once.cloned().collect();
                let (clock, again) = once[usize::from(number) % once.len()].clone();
                let before = self.team.clone();
                // A spawn that is told again says nothing new of its session either.
                self.write_at(clock, again);
                assert_eq!(self.team, before, "a fact that came again changed the team");
            }
            Happens::Restarts => {
                let mut team = Team::default();
                let log = self.log.iter();
                log.for_each(|(clock, fact)| team.apply(fact, at(*clock)));
                assert_eq!(team, self.team, "the log gives another team");
                self.team = team;
            }
        }
    }

    /// The next report of one of the workers arrives.
    fn tells(&mut self, number: u8) {
        if self.late.is_empty() {
            return;
        }
        let at = usize::from(number) % self.late.len();
        let of = self.late[at].0;
        let is_start = matches!(self.late[at].2, Fact::Started { .. });
        let first = self.late.iter().position(|(n, _, _)| *n == of);
        let first = first.expect("the one that was chosen");
        // The end of a call in the background and the start of its worker arrive in either order.
        let beside = matches!(
            self.late[first].2,
            Fact::SpawnOver {
                outcome: ToolOutcome::Ok,
                ..
            }
        );
        let at = if is_start && beside { at } else { first };
        let (_, clock, fact) = self.late.remove(at);
        self.clock = self.clock.max(clock);
        if is_start
            && at == first
            && self.all[usize::from(of)]
                .called
                .as_ref()
                .is_some_and(|one| one.behind)
        {
            self.reached.insert("a start after its call was over");
        }
        if let Fact::SpawnOver { outcome, .. } = &fact
            && matches!(outcome, ToolOutcome::Failed | ToolOutcome::Interrupted)
        {
            self.is_vague_beside(of);
        }
        if let Fact::NothingRuns(_) = fact {
            let session = self.all[usize::from(of)].session;
            if self
                .vague
                .get(&session)
                .is_some_and(|since| *since <= clock)
            {
                self.vague.remove(&session);
                self.reached.insert("a place that a turn gave back");
            }
        }
        self.write_at(clock, fact);
        if self.all[usize::from(of)].role == "researcher"
            && self
                .team
                .member(agent(of))
                .is_some_and(|one| one.role.is_none())
        {
            self.reached.insert("a worker of no known role");
        }
    }

    /// An agent says that it is done, and is given back.
    fn says_done(&mut self, number: u8) -> Option<One> {
        let of = |one: &One| one.is == Is::Works && one.role == "developer";
        let one = self.chosen(number, of)?;
        self.one(one.n).is = Is::Waits;
        self.write(Fact::SaysDone(agent(one.n)));
        Some(one)
    }

    /// A reviewer ends. With findings its worker goes on, and without any it ends as well.
    fn reviewed(&mut self, reviewer: &One, findings: Option<bool>) {
        let findings = findings.filter(|_| !reviewer.gave);
        let one = self.one(reviewer.n);
        (one.is, one.gave) = (Is::Gone, true);
        if let Some(findings) = findings {
            self.write(Fact::ReviewFinished {
                reviewer: agent(reviewer.n),
                findings,
            });
        }
        self.write(Fact::Ended(agent(reviewer.n)));
        self.session_ends(reviewer.session);
        let worker = reviewer.reviews.expect("a reviewer reviews");
        // The last one that began says what becomes of the work.
        let later = |one: &One| one.reviews == Some(worker) && one.n > reviewer.n;
        if self.one(worker).is == Is::Waits && !self.all.iter().any(later) {
            match findings {
                Some(true) => self.one(worker).is = Is::Works,
                Some(false) => self.ends(worker),
                None => {}
            }
        }
    }

    /// The daemon starts a review, and the reviewer is given back.
    fn starts_review(&mut self, worker: &One, person: bool, by_template: bool) -> Option<One> {
        let by = role("reviewer");
        let asked_by = if person {
            AskedBy::Person
        } else {
            AskedBy::Swarm
        };
        let granted = match review(&self.team, self.phase, agent(worker.n), &by, asked_by) {
            Ok(granted) => granted,
            Err(NoReview::TooOften(_)) => {
                self.reached.insert("a review too often");
                return None;
            }
            Err(_) => return None,
        };
        let n = self.next();
        self.write(Fact::ReviewStarted {
            worker: agent(worker.n),
            reviewer: agent(n),
            by: by.clone(),
            person,
        });
        let parent = granted.parent.filter(|_| !by_template);
        let part = parent.map_or(Part::Apart, |parent| Part::Own { parent });
        let session = self.new_session();
        let one = One {
            n,
            is: Is::Works,
            role: "reviewer",
            depth: worker.depth,
            session,
            called: None,
            reviews: Some(worker.n),
            gave: false,
            again: false,
            overtaken: false,
            began: self.clock,
        };
        let name = granted.name;
        let agent = agent(n);
        self.start(
            one.clone(),
            Fact::Started {
                agent,
                name,
                role: Some(by),
                part,
            },
        );
        Some(one)
    }

    /// The person sends a prompt to an agent that is not at work, or an agent a message to such a worker.
    fn wakes(&mut self, number: u8) {
        let told = |one: &One| {
            let member = self.team.member(agent(one.n));
            member.is_some_and(|member| member.stands == Stands::Ended)
        };
        let host = |one: &One| {
            let mut all = self.all.iter();
            all.any(|of| of.called.is_none() && of.is != Is::Gone && of.session == one.session)
        };
        let rests =
            |one: &One| one.is != Is::Works && (one.called.is_none() || (told(one) && host(one)));
        let Some(one) = self.chosen(number, rests) else {
            return;
        };
        if goes_on(&self.bounds, &self.team, self.phase, agent(one.n)).is_ok() {
            self.one(one.n).is = Is::Works;
            if one.called.is_some() {
                self.one(one.n).again = true;
                self.reached.insert("a native worker that goes on");
            } else {
                self.write(Fact::SessionGoesOn(session(one.session)));
            }
            self.write(Fact::GoesOn(agent(one.n)));
            self.reached.insert("an agent that goes on");
        } else {
            self.reached.insert("an agent that may not go on");
        }
    }

    /// An agent ends, and with it the call that started it or its own session.
    fn ends(&mut self, n: u8) {
        let one = self.one(n).clone();
        self.clock = self.clock.max(one.began);
        self.one(n).is = Is::Gone;
        if one.again {
            self.is_vague(one.session);
        } else if one.called.is_some() {
            self.write_later(n, Fact::Ended(agent(n)));
            self.call_ends(&one, ToolOutcome::Ok);
        } else {
            self.write(Fact::Ended(agent(n)));
            self.session_ends(one.session);
        }
    }

    /// Everything comes to its end: each worker, the turn of the coordinator, and every report of them.
    fn comes_to_its_end(&mut self) {
        self.clock += 1;
        while let Some(one) = self.chosen(0, |one| one.n > 0 && one.is != Is::Gone) {
            self.ends(one.n);
        }
        let coordinator = self.all[0].clone();
        self.turn_ends(&coordinator);
        while !self.late.is_empty() {
            self.tells(0);
        }
    }

    /// The bounds, counted from what really runs and not by the team.
    fn holds(&mut self) {
        let of = self.bounds.fields();
        let live: Vec<_> = self
            .all
            .iter()
            .filter(|one| one.n > 0 && one.is != Is::Gone)
            .collect();
        let at_work = live.iter().filter(|one| {
            let reviewed = live.iter().any(|other| other.reviews == Some(one.n));
            one.is == Is::Works || !reviewed
        });
        let at_work = at_work.count();
        assert!(at_work <= number(of.concurrent), "{at_work} at once");
        assert!(at_work <= number(self.team.at_once()));
        // Where every report arrived and no call failed unclearly, no place is held for nothing.
        if self.late.is_empty() && self.vague.is_empty() {
            assert_eq!(at_work, number(self.team.at_once()));
            self.reached.insert("every place is one that is taken");
        }
        // Beside those at work there is one session at rest for each review at the most.
        assert!(live.len() <= 2 * number(of.concurrent));
        for bound in &of.roles {
            let of_role = live.iter().filter(|one| one.role == bound.role.as_str());
            let of_role = of_role.count();
            let counted = self.team.of_role(bound);
            assert!(of_role <= number(bound.most), "{of_role} of {}", bound.role);
            assert!(
                of_role <= number(counted.now),
                "{of_role} of {}",
                bound.role
            );
            assert!(counted.unknown <= counted.now);
            if self.late.is_empty() && self.vague.is_empty() {
                assert!(of_role >= number(counted.now - counted.unknown));
            }
        }
        let ever = self.all.iter().filter(|one| {
            let known = one.called.is_none() || one.is != Is::Gone || self.knows(one.n);
            // One that is told of after the end of its call counts from then on alone.
            one.n > 0 && one.reviews.is_none() && known && !one.overtaken
        });
        assert!(ever.count() <= number(of.workers));
        for one in &live {
            assert!(one.depth <= of.depth, "{one:?}");
            let member = self.team.member(agent(one.n));
            // An agent of a template names nobody above it.
            if let Some(depth) = member.and_then(|member| member.depth) {
                assert!((depth.least..=depth.most).contains(&one.depth), "{one:?}");
            }
        }
        // Whoever was refused for good is refused as long as it is at work.
        for (by, of) in &self.refused {
            let one = &self.all[usize::from(*by)];
            let native = matches!(*of, "researcher" | "scout");
            let role = role(of);
            let ask = Ask {
                by: agent(*by),
                role: Some(&role),
                way: if native { Way::Native } else { Way::Tool },
                call: None,
            };
            if one.is != Is::Gone {
                let answer = admit(&self.bounds, &self.team, self.phase, &ask, at(self.now));
                assert!(answer.is_err_and(|refusal| refusal.lasts()), "{ask:?}");
            }
        }
        if self.late.len() > 1 {
            self.reached.insert("reports that wait");
        }
    }
}

/// The number of a bound, as a count of things.
fn number(of: u32) -> usize {
    usize::try_from(of).expect("a small number")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4_000, ..config() })]

    #[test]
    fn no_order_of_reports_takes_more_than_the_bounds_give(
        bounds in drawn_bounds(),
        story in vec(happens(), 1..80),
    ) {
        let mut run = Run::new(bounds);
        for happens in story {
            run.step(happens);
            run.holds();
        }
        run.comes_to_its_end();
        run.holds();
        // Nobody works, and no place is held for nobody, though the coordinator's session goes on.
        assert_eq!(run.team.at_once(), 0);
        for (role, hosting) in ROLES {
            assert_eq!(run.team.of_role(&bound(role, 1, hosting, false)).now, 0);
        }
    }
}

/// What this test draws reaches every bound and every order that is hard to tell, or the property above would
/// say nothing of them.
#[test]
fn the_drawn_runs_reach_every_bound() {
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let drawn = (drawn_bounds(), vec(happens(), 1..80));
    let hoped = [
        "granted",
        "paused",
        "until",
        "reviews",
        "waits",
        "depth",
        "depth, not sure",
        "workers",
        "workers, not shown",
        "role",
        "role, not known",
        "role, by itself",
        "at once",
        "at once, by itself",
        "a start after its call was over",
        "a worker of no known role",
        "a worker that nobody heard of again",
        "a worker behind its agent that nobody heard of again",
        "a start after its call was cut off",
        "a place that a turn gave back",
        "a native worker that goes on",
        "a second session",
        "a review too often",
        "an agent that goes on",
        "an agent that may not go on",
        "reports that wait",
        "every place is one that is taken",
    ];
    let mut seen = [0_u32; 27];
    for _ in 0..6_000 {
        let (bounds, story) = drawn.new_tree(&mut runner).expect("a run").current();
        let mut run = Run::new(bounds);
        for happens in story {
            run.step(happens);
            run.holds();
        }
        for (at, hoped) in hoped.iter().enumerate() {
            seen[at] += u32::from(run.reached.contains(hoped));
        }
    }
    let seen: Vec<_> = hoped.iter().zip(seen).collect();
    assert!(seen.iter().all(|(_, runs)| *runs >= 5), "{seen:?}");
}
