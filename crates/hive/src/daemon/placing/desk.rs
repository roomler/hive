//! The desk that the rule of the router asks what becomes of a spawn ([`Desk`],
//! `crate::enforce::Spawns`), and that keeps what is decided and held for each worker until it is known.
//!
//! The jobs of the writer run one at a time, and so do the asks of the rules. The job of a hook that
//! may spawn a worker takes these steps, each within that one job:
//!
//! 1. It lays the facts of the spawn on the desk ([`Desk::open`]), with its call. The holds whose workers
//!    are counted or ended are let go first, by the same projections that the spend of the facts was
//!    read from.
//! 2. The list asks the rule, on a thread of its own, and the rule asks the desk. The desk answers for
//!    the session and the time of the facts alone, so an answer that comes late, after the next ask,
//!    reads no facts of another ask.
//! 3. It closes the ask ([`Desk::close`]) with what became of the call. A spawn that a rule refused
//!    holds nothing. One that goes on as the router answered holds the price of its tier. One that goes
//!    on as it was asked for, since no answer came in time or the router was not asked, starts a worker
//!    as well: it holds the price of the model that the worker starts on, and of the dearest one where
//!    nobody knows that. The router decided nothing of it.
//!
//! The rule that says what nobody could hold the worker to asks right after it, in the same ask
//! ([`Spawns::unasked`]), and the desk answers from what it gave the first one. So it does where a rule
//! of the file reads what the worker starts on after the rewrite ([`Spawns::starts_on`]).
//!
//! What is held is taken before the next job asks, so of two workers that are spawned at once at the
//! last of a budget the second reads what is held for the first.
//!
//! **An ask that comes again** for a call that waits gets the answer that the call has, since the second
//! of two hooks of one firing, or one whose answer was lost, is no second worker: it would find a budget
//! taken by its own hold. Where a rule refuses it now, the call starts no worker, and what is held for it
//! is given back.
//!
//! **The worker of a call** is known by the result of that call, which names the call, the worker and the
//! model that ran ([`Desk::ran`]). The start of a worker names its session and its type alone, and a
//! worker that a message woke or that a skill started names those as well, so no start is taken for the
//! one of a call. A worker that its caller waits for has its result at its end: its decision is written
//! then, at the time of the call. A call that the harness does not name holds as another does. No result
//! names it, so its hold ends with the agent that called it or by its time.
//!
//! **A result may come before its call**, where the hook of the call lay in the spool of its shim. A worker in the
//! background has its result as it starts, so that says nothing of its end. The desk keeps what a result said of
//! its call ([`Desk::ran`], [`Desk::failed`]), and a call that comes later holds its price for that worker, until
//! that one has spent or ended as every other. After one that failed it holds nothing. After a restart nobody
//! knows what the result said: the call waits then as one whose result is still to come.
//!
//! What closes a call at the end of its turn is no result ([`Desk::closed`]). The harness said nothing of that call. It
//! may have refused it, so no budget waits for it any longer. Or its hook and its result lie in the spool, so what was
//! held is laid aside and not lost ([`Aside`]). A hook of the call that comes later takes its price again, until the
//! result comes, the next turn ends or its time is over. Where the result comes alone and names a worker, that one
//! runs: what was laid aside is held for it again, and it has the decision of its call.
//!
//! **An end** of an agent, or of a turn of it, lays aside what its own calls left, and no more ([`Ends`]): a
//! worker that goes on while the agent that hosts it is done still waits for the results of its calls, and a
//! call of an agent that nobody knows ends with no other one. Every call of a session ends with that session,
//! as well where the daemon gives it as lost, and so does what is held for a worker of it that is known. An end
//! may come late, out of the spool: a call that was made after it, in a later turn or once the session was
//! resumed, stands. Both times are those that the hooks name. So where the clock of the node was set back between a
//! call and the end of its turn, that end is the older one and closes nothing: what is held goes by its time then. A
//! call waits for a day at the most, and where
//! [`MOST_WAITING`] of them wait the oldest is dropped: its worker has no decision of the call then, and shadow
//! mode decides it. What goes by its time goes by the clock of the daemon, and never by the time that a hook
//! names: an old one would let every hold go, or be weighed by none.
//!
//! **Where the list gives no answer in time** and is asked again, nothing became of the call yet: the desk
//! drops what was laid ([`Desk::leaves`]), and the job of the next ask lays the facts of then.
//!
//! **Where the daemon has no facts of a spawn** nobody can say what holds it. The desk is told why
//! ([`Desk::knows_nothing`]). At `enforce` the rule refuses the call then, with words that ask for it again
//! ([`stopped`]): a budget that nobody could ask stops. The hook of the first try is in the log by the next one,
//! and files that were slow are read by then. At `advise` the worker starts as its call asks for it, and the rule
//! says with the call that nothing holds it ([`unheld`]), for the person. So it is where the files of its place were
//! not read in time, but its facts are laid as well, by the files that were read before: the router decides
//! nothing by them, and a worker that starts holds its price.
//!
//! **While events of the log are lost** the desk answers as ever, and the job asks the person after the whole list.
//! The desk keeps for it how many are lost and about which calls the person was asked (`super::lost`). A call that
//! waits for them holds its price meanwhile, as every call does that may start a worker.
//!
//! **The level** of the router is that of the rule in the list. The list does not say it, and a call to which
//! nothing answered asked no rule. So the job has the rule say it before it asks the list
//! ([`Desk::level_of`]).
//!
//! **What a job writes may be rolled back**, and its hook then comes again. So each step gives what
//! takes it back ([`Back`]), which the job keeps until its batch is written ([`Desk::take_back`]). The jobs of
//! one group are taken back in the order in which they ran, so a step may go before the one that came after it, and
//! the desk keeps how the call stood until that one goes as well ([`Stood`]). One case is not held: where the first hook
//! of a call, the end of its turn and that hook again lie in one group, the call waits on with its hold, until its hooks
//! come again or its time is over. What an
//! ask let go of by its time, by the end of its session or for want of room stays away: the first two would
//! go again with the next ask, and the oldest call of a full desk has shadow mode as above.
//!
//! **A launch** ([`Desk::launch`]) is placed and its price held in one step of its own job, so it stands in the
//! one line with the workers: neither takes money that is held for the other. Nothing waits for a call of it,
//! since its session and its agent are known from the start.
//!
//! **What the desk keeps is in memory.** After a restart no worker waits and nothing is held: a worker
//! that was called before has no decision here, and shadow mode decides it.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::event::placement::{Decided, Level};
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_router::enforce::account_of;
use hive_rules::contract::{Ask, Rule, SaidBy, StartsOn};

use super::item::Estimated;
use super::launch;
use super::lost::{Lost, Questions, Waits};
use super::runs::Runs;
use super::spent::{Holder, Holds};
use super::worker::Facts;
use crate::accounts::launch::OfOrder;
use crate::enforce::launch::{Launch, NoLaunch};
use crate::enforce::worker::{Outcome, Record};
use crate::enforce::{Becomes, Spawn, Spawns};

/// The most calls that wait at one time.
pub const MOST_WAITING: usize = 4_096;

/// Of how many calls the desk keeps what their results said, for a call that comes after its result.
const MOST_RESULTS: usize = 4_096;

/// The most milliseconds for which a call waits for its result: a day.
const WAITS_FOR: u64 = 86_400_000;

/// The desk of the router (the module doc).
#[derive(Default, Debug)]
pub struct Desk(Mutex<State>);

#[derive(Default, Debug)]
struct State {
    /// The workers that were called and are not known yet, by the session and the id of the call.
    waiting: BTreeMap<(SessionId, ExternalId), Called>,
    /// What is held for those, and for the ones that are known and have not spent yet.
    holds: Holds,
    /// The calls that the end of their turn closed, of which a result may still come.
    aside: BTreeMap<(SessionId, ExternalId), Aside>,
    /// The ask that is open.
    open: Option<Open>,
    /// The spawn of an ask that is open and of which the daemon has no facts, and why it has none.
    unknown: Option<(Spawn, String)>,
    /// How many events of the log are lost.
    lost: Lost,
    /// The calls about which the person was asked since.
    questions: Questions,
    /// The spawn whose level a job asks for just now, by its session and its time, with the level once the rule
    /// said it. The rule says the level of other calls too, as of one that it answers too late.
    level: Option<((SessionId, Timestamp), Option<Level>)>,
    /// How many calls came that the harness did not name.
    unnamed: u64,
    /// The calls of which a step was taken back while the next one, of a later job of the same group, was not, with
    /// how each stood before.
    undone: BTreeMap<(SessionId, ExternalId), Stood>,
    /// What the last results said of their calls: the worker that runs, or `None` where the call failed.
    results: VecDeque<((SessionId, ExternalId), Option<AgentId>)>,
}

impl State {
    /// An id for a call that the harness did not name. No harness gives it, since it begins with a blank.
    fn unnamed(&mut self, at: Timestamp) -> ExternalId {
        self.unnamed += 1;
        let text = format!(" {} {}", at.unix_millis(), self.unnamed);
        ExternalId::from_reported(&text)
            .unwrap_or_else(|error| unreachable!("two numbers are an id: {error:?}"))
    }

    /// Keeps what a result said of its call. The hook of the call may come later, or come again.
    fn said(&mut self, call: (SessionId, ExternalId), worker: Option<AgentId>) {
        self.results.retain(|(of, _)| *of != call);
        if self.results.len() >= MOST_RESULTS {
            self.results.pop_front();
        }
        self.results.push_back((call, worker));
    }

    /// What the result of a call said is taken back: its hook comes again.
    fn forgets(&mut self, session: SessionId, call: &ExternalId) {
        self.results
            .retain(|((of, name), _)| *of != session || name != call);
    }

    /// What the result of a call said that is known already.
    fn result_of(&self, call: &(SessionId, ExternalId)) -> Option<Option<AgentId>> {
        let mut results = self.results.iter().rev();
        results
            .find(|(of, _)| of == call)
            .map(|(_, worker)| *worker)
    }

    /// The call `call` of `session` starts no worker, or none that is known: it waits no more, and what is
    /// held for it is given back, for good.
    fn ends(&mut self, session: SessionId, call: &ExternalId) -> Option<Back> {
        let of = (session, call.clone());
        self.aside.remove(&of);
        let called = self.waiting.remove(&of)?;
        self.holds.given_back(session, call);
        Some(Back::Ended(session, call.clone(), called))
    }

    /// The end of its turn closes the call `call` of `session`: it waits no more, and what is held for it holds
    /// no more, until its hook or its result comes.
    fn closes(&mut self, session: SessionId, call: &ExternalId) -> Option<Back> {
        let of = (session, call.clone());
        let called = self.waiting.remove(&of)?;
        let held = self.holds.let_go(session, call);
        if self.aside.len() >= MOST_WAITING
            && let Some(oldest) = oldest(&self.aside, |aside| aside.called.since)
        {
            self.aside.remove(&oldest);
        }
        self.aside.insert(of, Aside { called, held });
        Some(Back::Closed(session, call.clone()))
    }

    /// What became of a call is taken back: it waits again, unless the call itself was taken back before, and then it
    /// stands as before that. It gives whether it waits.
    fn waits_again(&mut self, call: (SessionId, ExternalId), called: Called) -> bool {
        match self.undone.remove(&call) {
            Some(Stood::Nowhere) => return false,
            Some(Stood::Aside(aside)) => {
                self.aside.insert(call, *aside);
                return false;
            }
            Some(Stood::Waits) | None => {}
        }
        self.waiting.insert(call, called);
        true
    }

    /// The calls that wait of which `of` says so.
    fn calls(&self, of: impl Fn(SessionId, &Called) -> bool) -> Vec<(SessionId, ExternalId)> {
        let waiting = self.waiting.iter();
        let of = waiting.filter(|((session, _), called)| of(*session, called));
        of.map(|(call, _)| call.clone()).collect()
    }
}

/// The one of `calls` that the daemon took first, by `since`.
fn oldest<T>(
    calls: &BTreeMap<(SessionId, ExternalId), T>,
    since: impl Fn(&T) -> Timestamp,
) -> Option<(SessionId, ExternalId)> {
    let oldest = calls.iter().min_by_key(|(_, one)| since(one));
    oldest.map(|(call, _)| call.clone())
}

/// A call that the end of its turn closed, with what was held for it. It weighs on no budget.
#[derive(Clone, PartialEq, Debug)]
pub struct Aside {
    called: Called,
    held: Option<Holder>,
}

/// How a call stood before a step that was taken back.
#[derive(Debug)]
enum Stood {
    /// The desk knew nothing of it.
    Nowhere,
    /// It was laid aside.
    Aside(Box<Aside>),
    /// It waited for its result.
    Waits,
}

/// A worker that was called.
#[derive(Clone, PartialEq, Debug)]
pub struct Called {
    /// The time of the call, as its hook names it.
    pub at: Timestamp,
    /// When the daemon took it.
    since: Timestamp,
    /// The agent that called it, as far as it is known.
    pub agent: Option<AgentId>,
    /// The decision, or `None` where the router placed the worker nowhere, or where the call goes on as it
    /// was asked for.
    pub decided: Option<Decided>,
    /// What the desk answered, which an ask that comes again gets as well.
    outcome: Option<Outcome>,
}

/// An ask of the rules that may spawn a worker.
#[derive(Debug)]
struct Open {
    facts: Facts,
    /// When the daemon took it.
    since: Timestamp,
    /// The spawn as its call asks for it.
    spawn: Spawn,
    /// The call, where the harness names it.
    call: Option<ExternalId>,
    /// What the desk answered, once the rule asked.
    answered: Option<(Spawn, Outcome)>,
}

/// What became of the call that spawns a worker, by the answer of the whole list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    /// It goes on, or waits for the person's yes: a worker may start by it.
    On,
    /// A rule refused it, the one of the router or another.
    Refused,
    /// The list did not answer in time, so the call goes on as it was, whatever the router would have
    /// answered.
    Unanswered,
    /// The list did not answer in time, and a rule of it that refuses then refused the call.
    Closed,
}

/// What the coordinator reads of a worker that nothing holds, or of the workers of a script where `script` says
/// so, and `why`.
pub fn unheld(script: bool, why: &str) -> String {
    if script {
        format!(
            "Hive's router was not asked about the workers of this script, and no budget and no other limit holds them: {why}. They start as the script asks for them. Tell the person."
        )
    } else {
        format!(
            "Hive's router was not asked about this worker, and no budget and no other limit holds it: {why}. It starts as its call asks for it. Tell the person."
        )
    }
}

/// What the coordinator reads of a call that starts workers and that is refused at `enforce`, since nobody could
/// ask what holds them, and `why`.
pub fn stopped(why: &str) -> String {
    format!(
        "Hive could not ask which budgets and limits hold this work: {why}. So it refused the call, and nothing was started. Make the same call again in some seconds. If it is refused like this again and again, tell the person."
    )
}

/// What ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ends {
    /// The whole session.
    Session,
    /// The agent, or a turn of it. `None` where nobody knows which agent it was.
    Agent(Option<AgentId>),
}

/// What takes a step of a job back, where its batch is not written.
#[derive(Clone, PartialEq, Debug)]
pub enum Back {
    /// A worker was called: its call waits no more, and what is held for it is given back. Where the call was laid
    /// aside before, it is so again.
    Called(SessionId, ExternalId, Option<Box<Aside>>),
    /// The worker of a call is known: the call waits again, and what is held is held for a call.
    Ran(SessionId, ExternalId, Called),
    /// A call that waited starts no worker: it waits again. What was held for it is not taken again,
    /// since the hook that ended it comes again.
    Ended(SessionId, ExternalId, Called),
    /// A session was to be launched: what is held for it, by an id of the desk's own, is given back.
    Launched(SessionId, ExternalId),
    /// The end of its turn closed a call that waited: it waits again, and what was laid aside holds again.
    Closed(SessionId, ExternalId),
}

impl Desk {
    /// The state, its lock taken. A step that panicked leaves what it did not reach as it stood.
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Has the workers and the launches ask `lost` how many events of the log are lost.
    pub fn counts_lost(&self, lost: Lost) {
        self.state().lost = lost;
    }

    /// How many events of the log are lost.
    pub fn lost(&self) -> Lost {
        self.state().lost.clone()
    }

    /// The person is asked about the call `call` of `session`, since events of the log are lost, as `waits` says.
    pub fn asked(&self, session: SessionId, call: ExternalId, waits: Waits) {
        self.state().questions.asked(session, call, waits);
    }

    /// The harness got no answer to the hook of the call `call` of `session`, so the person was not asked about it.
    pub fn not_asked(&self, session: SessionId, call: &ExternalId) {
        self.state().questions.not_asked(session, call);
    }

    /// The calls of `session` about which the person was asked and whose answer counts for what `waits` says
    /// ([`Questions::of`]).
    pub fn asked_of(&self, session: SessionId, waits: Waits) -> Vec<ExternalId> {
        self.state().questions.of(session, waits)
    }

    /// Has what is held stand in the budgets of the runs that its work counts in by `runs`, before the next work is
    /// weighed (`super::spent`).
    pub fn follow(&self, runs: Runs<'_>) {
        self.state().holds.follow(|run| runs.line(run));
    }

    /// Lays the facts of `spawn` ready for the rule (the module doc), and `call` as the harness names it.
    /// `done` says of the session that called a worker and of its agent whether a request of it is counted
    /// or it ended, and `is_over` of a session whether it ended or is lost, by the projections that the
    /// facts were read from.
    pub fn open(
        &self,
        facts: Facts,
        (spawn, call): (Spawn, Option<ExternalId>),
        done: impl Fn(SessionId, AgentId) -> bool,
        is_over: impl Fn(SessionId) -> bool,
    ) {
        let now = facts.at();
        let mut state = self.state();
        let too_long =
            |called: &Called| now.unix_millis().abs_diff(called.since.unix_millis()) >= WAITS_FOR;
        for (session, call) in state.calls(|session, called| too_long(called) || is_over(session)) {
            state.ends(session, &call);
        }
        let stays = |session, called: &Called| !too_long(called) && !is_over(session);
        state.questions.keep(|session| !is_over(session));
        (state.aside).retain(|(session, _), aside| stays(*session, &aside.called));
        state.holds.settle(now, |session, agent| {
            is_over(session) || done(session, agent)
        });
        state.open = Some(Open {
            facts,
            since: now,
            spawn,
            call,
            answered: None,
        });
    }

    /// Places the launch of `facts` at `level` and takes what is held for it, in one step, with what takes that
    /// back. The holds that are over are let go first. `order` is the one of the person's accounts, and knows
    /// afterwards which of them their own budget left out. `done` and `is_over` are those of [`Self::open`].
    ///
    /// # Errors
    ///
    /// Why it is refused. Nothing is held for it then.
    pub fn launch(
        &self,
        (facts, level): (&launch::Facts, Level),
        order: &mut OfOrder,
        done: impl Fn(SessionId, AgentId) -> bool,
        is_over: impl Fn(SessionId) -> bool,
    ) -> Result<(Launch, Option<Back>), NoLaunch> {
        let now = facts.at();
        let mut state = self.state();
        state.holds.settle(now, |session, agent| {
            is_over(session) || done(session, agent)
        });
        let launch = facts.by_the_order(level, order, &state.holds)?;
        let back = launch.hold.map(|price| {
            let (session, agent) = (facts.asked().session, facts.asked().agent);
            let call = state.unnamed(now);
            let places = facts.places(account_of(&launch.placement));
            state.holds.take((session, &call), price, places, now);
            state.holds.ran(session, &call, Some(agent));
            Back::Launched(session, call)
        });
        Ok((launch, back))
    }

    /// Says of the spawn of an ask that the router is not asked of it, and why (the module doc).
    pub fn knows_nothing(&self, spawn: Spawn, why: &str) {
        self.state().unknown = Some((spawn, why.to_owned()));
    }

    /// The level at which `rule`, the one of the router in the list in force, asks this desk about `ask`, or
    /// `None` where `ask` is of no call that starts workers. The rule names it with each spawn, and asks here
    /// about none that it judges.
    pub fn level_of(&self, rule: &dyn Rule, ask: &Ask) -> Option<Level> {
        let of = (ask.session?, ask.at);
        self.state().level = Some((of, None));
        rule.starts_on(ask)?;
        let (_, level) = self.state().level.take()?;
        level
    }

    /// The list is asked again of the spawn that is laid: nothing became of it yet (the module doc).
    pub fn leaves(&self) {
        let mut state = self.state();
        (state.open, state.unknown) = (None, None);
    }

    /// Of the open ask: the model of the tier that the call was given and the model by whose price that
    /// one was weighed, where it has none of its own, and how many definitions of types do not read.
    pub fn weighed(&self) -> (Option<(DialSetting, DialSetting)>, usize) {
        let state = self.state();
        let Some(Open {
            facts, answered, ..
        }) = &state.open
        else {
            return (None, 0);
        };
        let given = match answered.as_ref().map(|(_, outcome)| outcome) {
            Some(Outcome {
                becomes: Becomes::Dial { .. } | Becomes::Defined,
                record: Some(Record::Decided(decided)),
                ..
            }) => Some(&decided.placement.model),
            _ => None,
        };
        let by = given.and_then(|model| Some((model.clone(), facts.price_by(model)?)));
        (by, facts.unread_types())
    }

    /// Of the open ask: what of the reached budget that refused the spawn is an estimate, where any of it is.
    pub fn estimated(&self) -> Option<Estimated> {
        let state = self.state();
        let Open {
            facts, answered, ..
        } = state.open.as_ref()?;
        let (_, outcome) = answered.as_ref()?;
        let reached = match (&outcome.record, &outcome.reached) {
            (Some(Record::Refused(refusal)), _) => (refusal.reached.as_ref()?, refusal.run),
            (_, Some(alone)) => (&alone.reached, alone.run),
            _ => return None,
        };
        facts.estimated(reached, &outcome.holding)
    }

    /// Closes the open ask with what became of the call. It gives what the router answered, or `None`
    /// where the rule did not ask, nothing became of the spawn or the answer came too late, and what takes
    /// the step back.
    pub fn close(&self, went: Went) -> (Option<Outcome>, Option<Back>) {
        let mut state = self.state();
        state.unknown = None;
        let Some(open) = state.open.take() else {
            return (None, None);
        };
        let Open {
            facts,
            since,
            spawn,
            call,
            ..
        } = open;
        let outcome = (open.answered)
            .map(|(_, outcome)| outcome)
            .filter(|_| !matches!(went, Went::Unanswered | Went::Closed));
        let session = spawn.session;
        // The rule of the router refused it, whatever the list says.
        let is_refused = matches!(went, Went::Refused | Went::Closed)
            || matches!(&outcome, Some(outcome) if matches!(outcome.becomes, Becomes::Refused(_)));
        if is_refused {
            let back = call.and_then(|call| state.ends(session, &call));
            return (outcome, back);
        }
        let call = call.unwrap_or_else(|| state.unnamed(spawn.at));
        // A hook that comes again after its answer was lost: what its call waits for and holds stands.
        if state.waiting.contains_key(&(session, call.clone())) || state.holds.has(session, &call) {
            return (outcome, None);
        }
        let result = state.result_of(&(session, call.clone()));
        if result == Some(None) {
            return (outcome, None);
        }
        let called = Called {
            at: spawn.at,
            since,
            agent: spawn.agent,
            decided: match outcome.as_ref().map(|outcome| &outcome.record) {
                Some(Some(Record::Decided(decided))) => Some((**decided).clone()),
                _ => None,
            },
            outcome: outcome.clone(),
        };
        let price = match &outcome {
            Some(outcome) => outcome.hold.or_else(|| facts.price_as_asked(&spawn)),
            None => facts.price_as_asked(&spawn),
        };
        if let Some(price) = price {
            let places = facts.places();
            let of = (session, &call);
            state.holds.take(of, price, places, since);
        }
        state.undone.remove(&(session, call.clone()));
        let aside = state.aside.remove(&(session, call.clone())).map(Box::new);
        if let Some(worker) = result {
            state.holds.ran(session, &call, worker);
            return (outcome, Some(Back::Called(session, call, aside)));
        }
        if state.waiting.len() >= MOST_WAITING
            && let Some(oldest) = oldest(&state.waiting, |called| called.since)
        {
            state.waiting.remove(&oldest);
        }
        state.waiting.insert((session, call.clone()), called);
        (outcome, Some(Back::Called(session, call, aside)))
    }

    /// The call `call` of `session` started the worker `agent`, as its result says: what was decided at
    /// the call, or `None` where the call does not wait, with what takes the step back. Where the end of its turn
    /// closed the call, what was laid aside is held for that worker.
    pub fn ran(
        &self,
        session: SessionId,
        call: &ExternalId,
        agent: AgentId,
    ) -> Option<(Called, Back)> {
        let mut state = self.state();
        let of = (session, call.clone());
        state.said(of.clone(), Some(agent));
        let called = match state.waiting.remove(&of) {
            Some(called) => called,
            None => {
                let Aside { called, held } = state.aside.remove(&of)?;
                held.into_iter().for_each(|held| state.holds.again(held));
                called
            }
        };
        state.holds.ran(session, call, Some(agent));
        let back = Back::Ran(session, call.clone(), called.clone());
        Some((called, back))
    }

    /// The call `call` of `session` started no worker, as its shim says, which refused it: what is held for it is
    /// given back. That is no result of the call. Where another hook of it says that it went on, it holds again.
    pub fn refused(&self, session: SessionId, call: &ExternalId) -> Option<Back> {
        self.state().ends(session, call)
    }

    /// The call `call` of `session` ended with no worker, as its result says, since it was refused or failed: what
    /// is held for it is given back, and a hook of it that comes later holds nothing.
    pub fn failed(&self, session: SessionId, call: &ExternalId) -> Option<Back> {
        let mut state = self.state();
        state.said((session, call.clone()), None);
        state.ends(session, call)
    }

    /// The end of its turn closed the call `call` of `session`, of which the harness said nothing: what is held for it
    /// is laid aside (the module doc).
    pub fn closed(&self, session: SessionId, call: &ExternalId) -> Option<Back> {
        self.state().closes(session, call)
    }

    /// Something of `session` ended at `at`: what its calls until then left waits no longer. The end of an agent or
    /// of its turn lays it aside, as [`Self::closed`] does, and the end of the session gives it back for good.
    /// Another agent of the session goes on with its own calls, and so does a call that was made after that end.
    pub fn ended(&self, session: SessionId, ends: Ends, at: Timestamp) -> Vec<Back> {
        let mut state = self.state();
        let calls = state.calls(|of, called| {
            of == session
                && called.at <= at
                && match ends {
                    Ends::Session => true,
                    Ends::Agent(agent) => called.agent == agent,
                }
        });
        if ends == Ends::Session {
            (state.aside).retain(|(of, _), aside| *of != session || aside.called.at > at);
        }
        let ended = calls.iter().filter_map(|(_, call)| match ends {
            Ends::Session => state.ends(session, call),
            Ends::Agent(_) => state.closes(session, call),
        });
        ended.collect()
    }

    /// Takes the steps of a job back, the last first, whose batch was not written.
    pub fn take_back(&self, steps: Vec<Back>) {
        let mut state = self.state();
        for step in steps.into_iter().rev() {
            match step {
                Back::Called(session, call, aside) => {
                    state.holds.given_back(session, &call);
                    let of = (session, call);
                    let waited = state.waiting.remove(&of).is_some();
                    match (aside, state.undone.remove(&of)) {
                        // The end that laid it aside was taken back before.
                        (Some(aside), Some(Stood::Waits)) => {
                            let Aside { called, held } = *aside;
                            state.waiting.insert(of, called);
                            held.into_iter().for_each(|held| state.holds.again(held));
                        }
                        (Some(aside), _) if waited => {
                            state.aside.insert(of, *aside);
                        }
                        (None, _) if waited => {}
                        (Some(aside), _) => {
                            state.undone.insert(of, Stood::Aside(aside));
                        }
                        (None, _) => {
                            state.undone.insert(of, Stood::Nowhere);
                        }
                    }
                }
                Back::Ran(session, call, called) => {
                    state.forgets(session, &call);
                    state.holds.ran(session, &call, None);
                    state.waits_again((session, call), called);
                }
                Back::Ended(session, call, called) => {
                    state.forgets(session, &call);
                    state.waits_again((session, call), called);
                }
                Back::Launched(session, call) => state.holds.given_back(session, &call),
                Back::Closed(session, call) => {
                    let of = (session, call);
                    let Some(Aside { called, held }) = state.aside.remove(&of) else {
                        // A later step took it from there, and is taken back after this one. Where the call itself was
                        // taken back before, it stood as that says.
                        state.undone.entry(of).or_insert(Stood::Waits);
                        continue;
                    };
                    if state.waits_again(of, called) {
                        held.into_iter().for_each(|held| state.holds.again(held));
                    }
                }
            }
        }
    }

    /// How many workers wait, and how many holds stand.
    pub fn stands(&self) -> (usize, usize) {
        let state = self.state();
        (state.waiting.len(), state.holds.len())
    }
}

impl Spawns for Desk {
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
        let mut state = self.state();
        let State {
            holds,
            open,
            waiting,
            unknown,
            ..
        } = &mut *state;
        let is_of = |of: &Spawn| (of.session, of.at) == (spawn.session, spawn.at);
        if let Some((_, why)) = unknown.as_ref().filter(|(of, _)| is_of(of)) {
            return Some(match spawn.level {
                Level::Enforce => Becomes::Refused(stopped(why)),
                _ => Becomes::Advised(unheld(spawn.script, why)),
            });
        }
        let open = open
            .as_mut()
            .filter(|open| open.facts.are_of(spawn) && open.spawn.at == spawn.at)?;
        let call = open.call.clone().map(|call| (spawn.session, call));
        let before = call.as_ref().and_then(|call| waiting.get(call));
        let outcome = match before.and_then(|called| called.outcome.clone()) {
            Some(outcome) => outcome,
            None => {
                let others = call.map(|(session, call)| holds.without(session, &call));
                let holds = others.as_ref().unwrap_or(holds);
                open.facts.outcome(spawn, holds)?
            }
        };
        let becomes = outcome.becomes.clone();
        // Two calls of one message carry one time, so an answer that comes late for the first may be taken
        // for one to the second. It never stands in the place of the answer to the call at hand.
        let is_own = |of: &Spawn| {
            let of = Spawn {
                level: open.spawn.level,
                ..of.clone()
            };
            of == open.spawn
        };
        if is_own(spawn) || !open.answered.as_ref().is_some_and(|(of, _)| is_own(of)) {
            open.answered = Some((spawn.clone(), outcome));
        }
        Some(becomes)
    }

    /// The second rule asks with the call as the list left it, so the desk says it of the call that
    /// starts the worker as it was placed, and of no other: not of one that nothing rewrote, and not
    /// of one that a rule rewrote again.
    fn unasked(&self, spawn: &Spawn) -> Option<String> {
        let state = self.state();
        let (asked, outcome) = state.open.as_ref()?.answered.as_ref()?;
        let (model, effort) = match &outcome.becomes {
            Becomes::Dial { model, effort } => (Some(model.clone()), effort.clone()),
            Becomes::Defined => (None, None),
            Becomes::Advised(_) | Becomes::Refused(_) => return None,
        };
        let placed = Spawn {
            model,
            effort,
            ..asked.clone()
        };
        outcome.unasked.clone().filter(|_| placed == *spawn)
    }

    /// The model of the tier that the desk answered for this spawn, by its id. Of any other spawn, and of
    /// one whose call it left as it was, the desk rewrote nothing and knows nothing. The level of the spawn is
    /// kept for [`Desk::level_of`].
    fn starts_on(&self, spawn: &Spawn) -> StartsOn {
        let mut state = self.state();
        if let Some((of, level)) = &mut state.level
            && *of == (spawn.session, spawn.at)
        {
            *level = Some(spawn.level);
        }
        let answered = state.open.as_ref().and_then(|open| open.answered.as_ref());
        let Some((_, outcome)) = answered.filter(|(asked, _)| asked == spawn) else {
            return StartsOn::NotKnown;
        };
        let by = match &outcome.becomes {
            Becomes::Dial { .. } => SaidBy::Call,
            Becomes::Defined => SaidBy::Definition,
            Becomes::Advised(_) | Becomes::Refused(_) => return StartsOn::NotKnown,
        };
        match &outcome.record {
            Some(Record::Decided(decided)) => StartsOn::Model {
                model: decided.placement.model.clone(),
                by,
            },
            _ => StartsOn::NotKnown,
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::budget::BudgetPlace;
    use hive_core::event::placement::Level;
    use hive_core::placement::{AccountRef, Tier};
    use hive_router::budget::{Place, Spending};

    use super::super::prices::Prices;
    use super::super::spent::{Spends, Weighed};
    use super::super::world::{
        World, account_id, agent_id, at, fingerprint, id_of, model as model_of, project_id, run_id,
        session_id, spawn,
    };
    use super::*;
    use crate::enforce::WorkerType;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/desk.rs";

    /// Nobody can say what holds such a worker. So its call is refused at enforce, and at advise the person learns
    /// of it, by the call that it is of and by no other.
    #[test]
    fn a_worker_of_which_the_daemon_knows_nothing_starts_at_advise_alone_and_its_call_says_so() {
        let desk = Desk::default();
        let says = |spawn: &Spawn| match (spawn.level, desk.becomes(spawn)) {
            (Level::Enforce, Some(Becomes::Refused(text))) if text.contains("call again") => text,
            (Level::Advise, Some(Becomes::Advised(text))) if text.contains("Tell the") => text,
            (_, other) => panic!("{spawn:?}: {other:?}: {RULES}"),
        };
        for level in [Level::Advise, Level::Enforce] {
            let asked = Spawn {
                level,
                ..spawn(at(0), None, None)
            };
            desk.knows_nothing(asked.clone(), "its log is gone");
            let text = says(&asked);
            assert!(text.contains("its log is gone"), "{text}");
            let others = [
                Spawn {
                    session: session_id(9),
                    ..asked.clone()
                },
                Spawn {
                    at: at(1_000),
                    ..asked.clone()
                },
            ];
            for other in others {
                assert_eq!(desk.becomes(&other), None, "{other:?}: {RULES}");
            }
            assert_eq!(desk.close(Went::On), (None, None), "{RULES}");
            assert_eq!(desk.becomes(&asked), None, "its ask is closed: {RULES}");
            let script = Spawn {
                script: true,
                ..asked
            };
            desk.knows_nothing(script.clone(), "its log is gone");
            let text = says(&script);
            let of_script = text.contains("the workers of this script");
            assert_eq!(of_script, level == Level::Advise, "{text}");
            desk.leaves();
            assert_eq!(desk.becomes(&script), None, "it is asked again: {RULES}");
            assert_eq!(desk.stands(), (0, 0), "{RULES}");
        }
    }

    /// A world where a budget of the run leaves the price of a deep worker and of a standard one.
    fn world(name: &str) -> World {
        let mut world = World::new(name);
        let cap = world.price("opus") + world.price("sonnet");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), cap)];
        world
    }

    fn call(name: &str) -> ExternalId {
        ExternalId::from_reported(name).expect("the id of a call")
    }

    /// The desk with the facts of a reviewer at `minutes` laid ready, by the call `name`, no worker counted
    /// and no session over.
    fn opened(desk: &Desk, world: &World, minutes: i64, name: Option<&str>) {
        let facts = world.facts(at(minutes)).expect("the facts of a test");
        let spawn = spawn(at(minutes), Some("reviewer"), None);
        let of = (spawn, name.map(call));
        desk.open(facts, of, |_, _| false, |_| false);
    }

    /// A step of a call on the desk, with what takes it back.
    type Step<'a> = &'a dyn Fn(&Desk) -> Vec<Back>;

    /// The ask of the rule for a reviewer, and then the end of the ask.
    fn asks(desk: &Desk, minutes: i64, went: Went) -> (Option<Tier>, Vec<Back>) {
        let becomes = desk.becomes(&spawn(at(minutes), Some("reviewer"), None));
        assert!(becomes.is_some(), "the desk answers");
        let (outcome, back) = desk.close(went);
        let tier = match outcome.and_then(|outcome| outcome.record) {
            Some(Record::Decided(decided)) => Some(decided.placement.tier),
            _ => None,
        };
        (tier, back.into_iter().collect())
    }

    /// A reviewer that is called by `name` and goes on.
    fn called(desk: &Desk, world: &World, minutes: i64, name: &str) -> (Option<Tier>, Vec<Back>) {
        opened(desk, world, minutes, Some(name));
        asks(desk, minutes, Went::On)
    }

    /// What is held of the budget of the run, in the price of one worker of each family.
    fn holds(desk: &Desk, world: &World) -> Vec<&'static str> {
        let state = desk.state();
        let nothing = Spends::default();
        let weighed = Weighed {
            spends: &nothing,
            holds: &state.holds,
        };
        let held = weighed.held(Place::Run(run_id(12)), at(12));
        let mut left = held.map_or(0, |held| held.money.micros());
        let mut of = Vec::new();
        for family in ["opus", "sonnet", "haiku"] {
            while left >= world.price(family) {
                left -= world.price(family);
                of.push(family);
            }
        }
        assert_eq!(left, 0, "what is held is the price of whole workers");
        of
    }

    #[test]
    fn of_workers_spawned_at_once_at_the_last_of_a_budget_the_next_reads_what_is_held() {
        let world = world("desk-at-once");
        let desk = Desk::default();
        let tiers = ["a", "b", "c"].map(|name| called(&desk, &world, 10, name).0);
        assert_eq!(
            tiers,
            [Some(Tier::Deep), Some(Tier::Standard), None],
            "{RULES}"
        );
        assert_eq!(desk.stands(), (2, 2), "the refused one holds nothing");
    }

    /// The budget has room for one worker, whichever place of the work it is of.
    #[test]
    fn what_is_held_for_a_worker_holds_the_next_by_the_budget_of_each_place() {
        let account = AccountRef::Listed {
            account: account_id(1),
        };
        let project = |n: u8| BudgetPlace::Project {
            project: project_id(n),
        };
        let of_account = BudgetPlace::Account {
            account: account.clone(),
        };
        // The session may name its account by the fingerprint that the harness reported.
        let print = AccountRef::Fingerprint {
            fingerprint: fingerprint(),
        };
        for (n, (place, run, account)) in [
            (BudgetPlace::Run {}, Some(run_id(12)), &account),
            (BudgetPlace::Run {}, Some(run_id(11)), &account),
            (project(2), None, &account),
            (project(1), None, &account),
            (of_account.clone(), None, &account),
            (of_account, None, &print),
        ]
        .into_iter()
        .enumerate()
        {
            let mut world = World::new(&format!("desk-each-place-{n}"));
            world.account = Some(account.clone());
            world.set = vec![(place, run, world.price("opus"))];
            let desk = Desk::default();
            let tiers = ["a", "b"].map(|name| called(&desk, &world, 10, name).0);
            assert_eq!(tiers, [Some(Tier::Deep), None], "{:?}: {RULES}", world.set);
        }
    }

    /// In a version that nobody tested the call stays as it is, and its worker spends as any other.
    #[test]
    fn a_worker_that_is_only_advised_holds_the_price_of_the_model_it_starts_on() {
        let mut world = world("desk-advised");
        world.version = None;
        world.defines("reviewer", &format!("model: {}\n", id_of("sonnet")));
        let desk = Desk::default();
        opened(&desk, &world, 10, Some("a"));
        let becomes = desk.becomes(&spawn(at(10), Some("reviewer"), None));
        assert!(matches!(becomes, Some(Becomes::Advised(_))), "{becomes:?}");
        desk.close(Went::On);
        assert_eq!(holds(&desk, &world), ["sonnet"], "{RULES}");
    }

    #[test]
    fn a_call_that_another_rule_refused_holds_nothing() {
        let world = world("desk-not-in-force");
        let desk = Desk::default();
        opened(&desk, &world, 10, Some("a"));
        let refused = asks(&desk, 10, Went::Refused);
        assert_eq!(refused, (Some(Tier::Deep), Vec::new()), "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        // So does one that a rule refused since the list answered too late, and nothing is said of it.
        opened(&desk, &world, 11, Some("b"));
        let closed = asks(&desk, 11, Went::Closed);
        assert_eq!(closed, (None, Vec::new()), "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
    }

    /// The worker starts as it was asked for, on the model of its agent, and spends as any other. So its
    /// price is held, and nothing is decided of it.
    #[test]
    fn a_worker_that_goes_on_as_it_was_asked_for_holds_the_price_of_the_model_it_starts_on() {
        let mut world = world("desk-as-asked");
        world.defines("reviewer", "model: sonnet\n");
        for asked in [true, false] {
            let desk = Desk::default();
            opened(&desk, &world, 10, Some("a"));
            if asked {
                // The rule was asked, and the list answered too late.
                let late = asks(&desk, 10, Went::Unanswered);
                assert_eq!((late.0, late.1.len()), (None, 1), "{RULES}");
            } else {
                let (outcome, back) = desk.close(Went::On);
                assert_eq!((outcome, back.is_some()), (None, true), "{RULES}");
            }
            assert_eq!(holds(&desk, &world), ["sonnet"], "{RULES}");
            let ran = desk.ran(session_id(31), &call("a"), agent_id(41));
            let (called, _) = ran.expect("the call waits");
            assert_eq!(called.decided, None, "{RULES}");
        }
        // Where no budget holds the work nothing is held.
        world.set.clear();
        let desk = Desk::default();
        opened(&desk, &world, 10, Some("a"));
        asks(&desk, 10, Went::Unanswered);
        assert_eq!(desk.stands(), (1, 0), "{RULES}");
    }

    #[test]
    fn the_desk_answers_for_the_open_ask_alone() {
        let world = world("desk-one-ask");
        let desk = Desk::default();
        let asked = |minutes: i64| desk.becomes(&spawn(at(minutes), Some("reviewer"), None));
        assert_eq!(asked(10), None, "none is open: {RULES}");
        opened(&desk, &world, 11, None);
        // The answer to an ask of before, on the thread of the rules, comes after the next is open.
        assert_eq!(asked(10), None, "{RULES}");
        let mut other = spawn(at(11), Some("reviewer"), None);
        other.session = session_id(32);
        assert_eq!(desk.becomes(&other), None, "{RULES}");
        assert_eq!(desk.close(Went::On).0, None, "the rule did not ask");
        opened(&desk, &world, 11, None);
        assert!(asked(11).is_some(), "{RULES}");
        assert!(desk.close(Went::On).0.is_some(), "{RULES}");
        assert_eq!(asked(11), None, "it is closed: {RULES}");
        assert_eq!(desk.close(Went::On), (None, None), "{RULES}");
    }

    /// The account of the session is not known, so its budget holds nothing, and the coordinator reads
    /// it beside the call that was rewritten.
    #[test]
    fn what_nobody_could_ask_is_said_of_the_call_as_the_worker_was_placed_alone() {
        let mut world = world("desk-unasked");
        let account = AccountRef::Listed {
            account: account_id(1),
        };
        world.set.push((BudgetPlace::Account { account }, None, 1));
        let desk = Desk::default();
        opened(&desk, &world, 10, None);
        let call = spawn(at(10), Some("reviewer"), None);
        assert_eq!(desk.unasked(&call), None, "nothing is placed yet: {RULES}");
        assert_eq!(desk.starts_on(&call), StartsOn::NotKnown, "{RULES}");
        let becomes = desk.becomes(&call).expect("the desk answers");
        let Becomes::Dial { model, effort } = becomes else {
            panic!("the worker is placed: {becomes:?}");
        };
        let placed = Spawn {
            model: Some(model),
            effort,
            ..call.clone()
        };
        // The rules after the one of the router are told the model by its id, for the call as it was asked.
        let tier = StartsOn::Model {
            model: model_of("opus"),
            by: SaidBy::Call,
        };
        assert_eq!(desk.starts_on(&call), tier, "{RULES}");
        assert_eq!(desk.starts_on(&placed), StartsOn::NotKnown, "{RULES}");
        let said = desk.unasked(&placed).expect("the account is not known");
        assert!(
            said.contains("not held to the budgets of the accounts"),
            "{said}"
        );
        for (what, other) in [
            ("the call that nothing rewrote", call.clone()),
            (
                "another effort",
                Spawn {
                    effort: Some("max".to_owned()),
                    ..placed.clone()
                },
            ),
            (
                "another model",
                Spawn {
                    model: Some("haiku".to_owned()),
                    ..placed.clone()
                },
            ),
            (
                "another session",
                Spawn {
                    session: session_id(32),
                    ..placed.clone()
                },
            ),
            (
                "another time",
                Spawn {
                    at: at(11),
                    ..placed.clone()
                },
            ),
            (
                "another type",
                Spawn {
                    of: WorkerType::Plain,
                    ..placed.clone()
                },
            ),
        ] {
            assert_eq!(desk.unasked(&other), None, "{what}: {RULES}");
        }
        assert!(desk.close(Went::On).0.is_some(), "{RULES}");
        assert_eq!(desk.unasked(&placed), None, "the ask is closed: {RULES}");

        // Where each budget was asked, nothing is said.
        world.set.pop();
        opened(&desk, &world, 10, None);
        assert!(desk.becomes(&call).is_some(), "{RULES}");
        assert_eq!(desk.unasked(&placed), None, "{RULES}");
    }

    #[test]
    fn a_worker_takes_the_decision_of_its_own_call_and_holds_until_it_is_counted() {
        let world = world("desk-ran");
        let desk = Desk::default();
        let session = session_id(31);
        called(&desk, &world, 10, "a");
        called(&desk, &world, 11, "b");
        // Both are reviewers, and the second one is known first.
        let ran = |name: &str, agent: u8| {
            let (called, _) = desk.ran(session, &call(name), agent_id(agent))?;
            Some((called.at, called.decided?.placement.tier))
        };
        assert_eq!(ran("b", 42), Some((at(11), Tier::Standard)), "{RULES}");
        assert_eq!(ran("b", 42), None, "it is known: {RULES}");
        assert_eq!(ran("other", 43), None, "{RULES}");
        assert_eq!(desk.ran(session_id(32), &call("a"), agent_id(41)), None);
        assert_eq!(ran("a", 41), Some((at(10), Tier::Deep)), "{RULES}");
        assert_eq!(desk.stands(), (0, 2), "both hold on: {RULES}");
        // Each holds until a request of its own is counted.
        let next = |counted: u8| {
            let facts = world.facts(at(12)).expect("the facts of a test");
            let spawn = spawn(at(12), Some("reviewer"), None);
            let done = |of, agent| (of, agent) == (session, agent_id(counted));
            desk.open(facts, (spawn, None), done, |_| false);
        };
        next(41);
        assert_eq!(desk.stands(), (0, 1), "{RULES}");
        next(42);
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
    }

    /// The first hook of a firing took the last of the budget for its worker. The second is of the same
    /// one, and reads no other tier for it.
    #[test]
    fn an_ask_that_comes_again_for_a_call_gets_the_answer_that_the_call_has() {
        let mut world = world("desk-same-answer");
        let desk = Desk::default();
        assert_eq!(called(&desk, &world, 10, "a").0, Some(Tier::Deep));
        assert_eq!(called(&desk, &world, 11, "b").0, Some(Tier::Standard));
        assert_eq!(
            called(&desk, &world, 11, "b").0,
            Some(Tier::Standard),
            "{RULES}"
        );
        assert_eq!(
            called(&desk, &world, 11, "a").0,
            Some(Tier::Deep),
            "{RULES}"
        );
        assert_eq!(holds(&desk, &world), ["opus", "sonnet"], "{RULES}");
        // What was spent since changes nothing of it.
        world.spent = vec![(12, at(11), world.price("opus"))];
        assert_eq!(called(&desk, &world, 11, "c").0, None, "{RULES}");
        assert_eq!(
            called(&desk, &world, 11, "a").0,
            Some(Tier::Deep),
            "{RULES}"
        );
        world.spent.clear();
        // One whose worker is known, and whose answer is kept no more, does not read its own hold.
        let ran = desk.ran(session_id(31), &call("a"), agent_id(41));
        assert!(ran.is_some(), "{RULES}");
        assert_eq!(
            called(&desk, &world, 11, "a").0,
            Some(Tier::Deep),
            "{RULES}"
        );
        // Where a rule refuses the second, the call starts no worker.
        opened(&desk, &world, 11, Some("b"));
        let (_, back) = asks(&desk, 11, Went::Refused);
        assert_eq!(back.len(), 1, "{RULES}");
        assert_eq!(holds(&desk, &world), ["opus"], "{RULES}");
    }

    /// The shim stamps a hook, and may keep it: the time of one says nothing of how long the others stand.
    #[test]
    fn an_ask_that_names_another_time_lets_no_hold_and_no_call_go() {
        let world = world("desk-other-time");
        let desk = Desk::default();
        let days = 2 * 24 * 60;
        for (n, named) in [10 - days, 10 + days].into_iter().enumerate() {
            called(&desk, &world, 10, "a");
            let facts = world.facts(at(11)).expect("the facts of a test");
            let of = spawn(at(named), Some("reviewer"), None);
            desk.open(facts, (of, None), |_, _| false, |_| false);
            assert_eq!(desk.stands(), (1, 1), "{named}: {RULES}");
            let other = spawn(at(11), Some("reviewer"), None);
            assert_eq!(
                desk.becomes(&other),
                None,
                "an ask of another time: {RULES}"
            );
            // It is weighed by what is held, and what it takes itself goes by the time of the daemon as well.
            let (tier, back) = asks(&desk, named, Went::On);
            assert_eq!(tier, Some(Tier::Standard), "{named}: {RULES}");
            assert_eq!(desk.stands(), (2, 2), "{named}: {RULES}");
            opened(&desk, &world, 12, None);
            assert_eq!(desk.stands(), (2, 2), "{named}, {n}: {RULES}");
            desk.take_back(back);
        }
    }

    /// Two calls of one message carry one time.
    #[test]
    fn an_answer_that_comes_late_stands_for_no_other_call_of_the_same_time() {
        let world = world("desk-late");
        let desk = Desk::default();
        let late = spawn(at(10), Some("explorer"), Some("haiku"));
        for is_first in [false, true] {
            opened(&desk, &world, 10, Some("b"));
            if is_first {
                assert!(desk.becomes(&late).is_some(), "{RULES}");
            }
            let own = desk.becomes(&spawn(at(10), Some("reviewer"), None));
            assert!(own.is_some(), "{RULES}");
            if !is_first {
                assert!(desk.becomes(&late).is_some(), "{RULES}");
            }
            let (outcome, back) = desk.close(Went::On);
            assert_eq!(outcome.map(|outcome| outcome.becomes), own, "{RULES}");
            assert_eq!(holds(&desk, &world), ["opus"], "{is_first}: {RULES}");
            desk.take_back(back.into_iter().collect());
        }
    }

    /// The type is defined where nobody can read it, so nobody knows the model of the worker. The list gave
    /// no answer in time, or it advised the coordinator and the worker starts as it was asked for.
    #[test]
    fn a_worker_of_which_nobody_knows_the_model_holds_the_price_of_the_dearest() {
        for is_advised in [false, true] {
            holds_the_dearest(is_advised);
        }
    }

    fn holds_the_dearest(is_advised: bool) {
        let mut world = world("desk-unknown-model");
        world.set = vec![(BudgetPlace::Run {}, Some(run_id(12)), 1 << 50)];
        world.agent = None;
        world.answered = None;
        let desk = Desk::default();
        let mut of = spawn(at(10), Some("reviewer"), None);
        of.agent = None;
        if is_advised {
            of.level = Level::Advise;
        }
        let facts = world.facts(at(10)).expect("the facts of a test");
        assert_eq!(facts.asked(&of), None, "nobody knows it: {RULES}");
        desk.open(
            facts,
            (of.clone(), Some(call("a"))),
            |_, _| false,
            |_| false,
        );
        if is_advised {
            let becomes = desk.becomes(&of);
            assert!(matches!(becomes, Some(Becomes::Advised(_))), "{becomes:?}");
            desk.close(Went::On);
        } else {
            desk.close(Went::Unanswered);
        }
        let table = world.prices();
        let prices = Prices {
            table: Some(&table),
            at: at(10),
        };
        let dearest = prices.dearest().expect("the shipped table has prices");
        assert!(dearest >= world.price("opus"), "{RULES}");
        let state = desk.state();
        let nothing = Spends::default();
        let weighed = Weighed {
            spends: &nothing,
            holds: &state.holds,
        };
        let held = weighed.held(Place::Run(run_id(12)), at(12));
        let held = held.map(|held| held.money.micros());
        assert_eq!(held, Some(dearest), "{RULES}");
    }

    #[test]
    fn a_call_waits_for_a_day_and_until_its_session_is_over_and_so_many_at_the_most() {
        let world = world("desk-waits");
        let desk = Desk::default();
        let open = |minutes: i64, over: bool| {
            let facts = world.facts(at(minutes)).expect("the facts of a test");
            let spawn = spawn(at(minutes), Some("reviewer"), None);
            desk.open(facts, (spawn, None), |_, _| false, |_| over);
        };
        let day = 24 * 60;
        called(&desk, &world, 10, "a");
        open(9 + day, false);
        assert_eq!(desk.stands(), (1, 0), "the hold has gone: {RULES}");
        open(10 + day, false);
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        called(&desk, &world, 10, "a");
        open(10, true);
        assert_eq!(desk.stands(), (0, 0), "it is over: {RULES}");
        // A session that is lost says no end of its workers.
        called(&desk, &world, 10, "a");
        let ran = desk.ran(session_id(31), &call("a"), agent_id(41));
        assert!(ran.is_some(), "{RULES}");
        open(10, false);
        assert_eq!(desk.stands(), (0, 1), "its worker goes on: {RULES}");
        open(10, true);
        assert_eq!(desk.stands(), (0, 0), "it is over: {RULES}");
        // The ask of one session lets the calls of another go that is over.
        let mut of = spawn(at(10), Some("reviewer"), None);
        of.session = session_id(32);
        let facts = world.facts(at(10)).expect("the facts of a test");
        desk.open(facts, (of, Some(call("b"))), |_, _| false, |_| false);
        desk.close(Went::Unanswered);
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        let facts = world.facts(at(11)).expect("the facts of a test");
        let of = spawn(at(11), Some("reviewer"), None);
        let is_over = |session| session == session_id(32);
        desk.open(facts, (of, None), |_, _| false, is_over);
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        // The oldest goes first.
        called(&desk, &world, 10, "c");
        let (called_first, _) = desk
            .ran(session_id(31), &call("c"), agent_id(41))
            .expect("the call waits");
        {
            let mut state = desk.state();
            for n in 0..MOST_WAITING {
                let one = Called {
                    since: at(if n == 7 { 8 } else { 9 }),
                    ..called_first.clone()
                };
                let of = (session_id(32), call(&format!("other-{n}")));
                state.waiting.insert(of, one);
            }
        }
        called(&desk, &world, 10, "b");
        assert_eq!(desk.stands().0, MOST_WAITING, "{RULES}");
        let stands = |session: u8, name: &str| {
            let of = (session_id(session), call(name));
            desk.state().waiting.contains_key(&of)
        };
        assert!(!stands(32, "other-7"), "{RULES}");
        assert!(stands(31, "b") && stands(32, "other-6"), "{RULES}");
        // As many are laid aside, and the oldest of those goes first as well.
        {
            let mut state = desk.state();
            let State { waiting, aside, .. } = &mut *state;
            while let Some((of, called)) = waiting.pop_first() {
                aside.insert(of, Aside { called, held: None });
            }
            let oldest = aside.get_mut(&(session_id(32), call("other-9")));
            oldest.expect("it is laid aside").called.since = at(7);
            assert_eq!(aside.len(), MOST_WAITING, "{RULES}");
        }
        // The time of what the others hold is over by then, so this one is placed.
        called(&desk, &world, 21, "d");
        let closed = desk.closed(session_id(31), &call("d"));
        assert!(closed.is_some(), "{RULES}");
        let state = desk.state();
        assert_eq!(state.aside.len(), MOST_WAITING, "{RULES}");
        let is_aside = |session: u8, name: &str| {
            let of = (session_id(session), call(name));
            state.aside.contains_key(&of)
        };
        assert!(!is_aside(32, "other-9"), "{RULES}");
        assert!(is_aside(31, "d") && is_aside(32, "other-6"), "{RULES}");
    }

    #[test]
    fn a_call_that_starts_no_worker_gives_back_what_is_held() {
        let world = world("desk-gives-back");
        let desk = Desk::default();
        let session = session_id(31);
        called(&desk, &world, 10, "a");
        assert_eq!(desk.refused(session, &call("other")), None, "{RULES}");
        assert!(desk.refused(session, &call("a")).is_some(), "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        called(&desk, &world, 11, "b");
        called(&desk, &world, 11, "c");
        let other = desk.ended(session_id(32), Ends::Session, at(11));
        assert_eq!(other, Vec::new(), "{RULES}");
        // An end that comes late says nothing of a call that was made after it.
        for ends in [Ends::Session, Ends::Agent(Some(agent_id(21)))] {
            let late = desk.ended(session, ends, at(10));
            assert_eq!(late, Vec::new(), "{ends:?}: {RULES}");
        }
        // A worker of the session goes on while a turn of the agent that hosts it ends.
        for other in [Some(agent_id(22)), None] {
            let other = desk.ended(session, Ends::Agent(other), at(11));
            assert_eq!(other, Vec::new(), "{RULES}");
        }
        assert_eq!(desk.stands(), (2, 2), "{RULES}");
        let own = desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
        assert_eq!(own.len(), 2, "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        called(&desk, &world, 12, "d");
        let own = desk.ended(session, Ends::Session, at(12));
        assert_eq!(own.len(), 1, "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
    }

    /// The harness says nothing of a call that the end of its turn closes. So what was held is laid aside, and it is
    /// held again for the worker that a result names after that. What says that none runs lets it go for good.
    #[test]
    fn what_the_end_of_a_turn_laid_aside_is_held_for_the_worker_that_a_result_names() {
        let world = world("desk-aside");
        let session = session_id(31);
        let day = 24 * 60;
        let closed = || {
            let desk = Desk::default();
            called(&desk, &world, 10, "a");
            let back = desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
            assert_eq!((back.len(), desk.stands()), (1, (0, 0)), "{RULES}");
            (desk, back)
        };
        let opens = |desk: &Desk, minutes: i64, (is_done, is_over): (bool, bool)| {
            let facts = world.facts(at(minutes)).expect("the facts of a test");
            let next = spawn(at(minutes), Some("reviewer"), None);
            desk.open(facts, (next, None), |_, _| is_done, |_| is_over);
            desk.leaves();
        };
        let runs = |desk: &Desk| {
            let ran = desk.ran(session, &call("a"), agent_id(41));
            (ran.is_some(), desk.stands())
        };

        let (desk, _) = closed();
        opens(&desk, 11, (false, false));
        assert_eq!(runs(&desk), (true, (0, 1)), "{RULES}");
        assert_eq!(runs(&desk), (false, (0, 1)), "the result again: {RULES}");
        opens(&desk, 11, (true, false));
        assert_eq!(desk.stands(), (0, 0), "its worker is done: {RULES}");

        type Act<'a> = &'a dyn Fn(&Desk);
        let ends: [(&str, Act<'_>); 6] = [
            ("its shim refused it", &|desk| {
                desk.refused(session, &call("a"));
            }),
            ("it failed", &|desk| {
                desk.failed(session, &call("a"));
            }),
            ("its session ended", &|desk| {
                desk.ended(session, Ends::Session, at(11));
            }),
            ("its session ended at the time of the call", &|desk| {
                desk.ended(session, Ends::Session, at(10));
            }),
            ("its session is lost", &|desk| {
                opens(desk, 11, (false, true));
            }),
            ("a day is over", &|desk| {
                opens(desk, 10 + day, (false, false));
            }),
        ];
        for (case, end) in ends {
            let (desk, _) = closed();
            end(&desk);
            assert_eq!(runs(&desk), (false, (0, 0)), "{case}: {RULES}");
        }

        // Another session ends, or the end of the life of this one before it was resumed comes late.
        let (desk, _) = closed();
        desk.ended(session_id(32), Ends::Session, at(11));
        desk.ended(session, Ends::Session, at(9));
        assert_eq!(runs(&desk), (true, (0, 1)), "it is no end of it: {RULES}");

        // The time of the hold is that of the call, however late the result comes.
        let (desk, _) = closed();
        assert_eq!(runs(&desk), (true, (0, 1)), "{RULES}");
        opens(&desk, 20, (false, false));
        assert_eq!(desk.stands(), (0, 0), "{RULES}");

        // The hook of the call comes again before the result: it holds once.
        let (desk, _) = closed();
        called(&desk, &world, 10, "a");
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        assert_eq!(runs(&desk), (true, (0, 1)), "{RULES}");
        assert_eq!(runs(&desk), (false, (0, 1)), "{RULES}");

        // The end of the turn is taken back alone, or with the call, which then goes first.
        let (desk, back) = closed();
        desk.take_back(back);
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        let desk = Desk::default();
        let (_, of_call) = called(&desk, &world, 10, "a");
        let of_end = desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
        desk.take_back(of_call);
        desk.take_back(of_end);
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        called(&desk, &world, 10, "a");
        assert_eq!(desk.stands(), (1, 1), "the hook comes again: {RULES}");

        // The call alone is taken back, and its hook comes again before the rest: the desk keeps nothing of how the call
        // stood before, so an end that is taken back then leaves it waiting.
        let desk = Desk::default();
        let ends = || desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
        let (_, of_call) = called(&desk, &world, 10, "a");
        ends();
        desk.take_back(of_call);
        called(&desk, &world, 10, "a");
        desk.take_back(ends());
        assert_eq!(desk.stands(), (1, 1), "its hook came again: {RULES}");
    }

    /// Each two steps of one call that two jobs of one group brought, from each way in which it may stand.
    #[test]
    fn two_steps_that_are_taken_back_leave_a_call_as_it_stood() {
        let world = world("desk-two-steps");
        let session = session_id(31);
        let steps: [(&str, Step<'_>); 3] = [
            ("its hook", &|desk| called(desk, &world, 12, "a").1),
            ("the end of its turn", &|desk| {
                desk.ended(session, Ends::Agent(Some(agent_id(21))), at(13))
            }),
            ("its result", &|desk| {
                let ran = desk.ran(session, &call("a"), agent_id(41));
                ran.map(|(_, back)| back).into_iter().collect()
            }),
        ];
        let stood = |before: usize| {
            let desk = Desk::default();
            if before > 0 {
                called(&desk, &world, 10, "a");
            }
            if before > 1 {
                desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
            }
            desk
        };
        let looks = |desk: &Desk| {
            let state = desk.state();
            let holds = state.holds.clone();
            (state.waiting.clone(), state.aside.clone(), holds)
        };
        for (before, of) in ["not known", "waits", "laid aside"].iter().enumerate() {
            for (first, step) in &steps {
                for (second, next) in &steps {
                    let case = format!("{of}: {first}, then {second}: {RULES}");
                    let desk = stood(before);
                    let (step, next) = (step(&desk), next(&desk));
                    desk.take_back(step);
                    desk.take_back(next);
                    // A result alone finds what was laid aside, and once it is taken back the call waits for it.
                    let is_found = *first == "its result"
                        || (*first, *second) == ("the end of its turn", "its result");
                    let as_before = if before == 2 && is_found { 1 } else { before };
                    assert_eq!(looks(&desk), looks(&stood(as_before)), "{case}");
                }
            }
        }
    }

    /// A group that is not kept brought the hook of a call, the end of its turn and its result. The call stands as before
    /// the first of them then, and the worker is held once they came again, also where the end comes last.
    #[test]
    fn three_steps_that_are_taken_back_leave_a_call_as_it_stood_and_hold_its_worker_again() {
        let world = world("desk-three-steps");
        let session = session_id(31);
        let hook: Step<'_> = &|desk| called(desk, &world, 12, "a").1;
        let end: Step<'_> = &|desk| desk.ended(session, Ends::Agent(Some(agent_id(21))), at(13));
        let result: Step<'_> = &|desk| {
            let ran = desk.ran(session, &call("a"), agent_id(41));
            ran.map(|(_, back)| back).into_iter().collect()
        };
        for (before, of) in [(0, "not known"), (1, "waits"), (2, "laid aside")] {
            for (again, order) in [
                ("the end", [hook, end, result]),
                ("the result", [hook, result, end]),
            ] {
                let case = format!("{of}, and {again} comes second: {RULES}");
                let desk = Desk::default();
                if before > 0 {
                    called(&desk, &world, 10, "a");
                }
                if before > 1 {
                    desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
                }
                let looks = || {
                    let state = desk.state();
                    let holds = state.holds.clone();
                    (state.waiting.clone(), state.aside.clone(), holds)
                };
                let stood = looks();
                let steps = [hook, end, result].map(|step| step(&desk));
                assert_eq!(desk.stands(), (0, 1), "{case}");
                steps.into_iter().for_each(|step| desk.take_back(step));
                assert_eq!(looks(), stood, "{case}");
                for step in order {
                    step(&desk);
                }
                assert_eq!(desk.stands(), (0, 1), "{case}");
            }
        }
    }

    /// The daemon took the call ten minutes after its hook was fired. An end closes it by the time that the hook names, as
    /// it lets go of what is laid aside.
    #[test]
    fn a_call_that_the_daemon_took_late_ends_by_the_time_that_its_hook_names() {
        let world = world("desk-taken-late");
        let desk = Desk::default();
        let session = session_id(31);
        let facts = world.facts(at(20)).expect("the facts of a test");
        let of = spawn(at(10), Some("reviewer"), None);
        desk.open(facts, (of, Some(call("a"))), |_, _| false, |_| false);
        asks(&desk, 10, Went::On);
        let turn = Ends::Agent(Some(agent_id(21)));
        assert_eq!(desk.ended(session, turn, at(9)), Vec::new(), "{RULES}");
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        assert_eq!(desk.ended(session, turn, at(11)).len(), 1, "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        desk.ended(session, Ends::Session, at(11));
        let ran = desk.ran(session, &call("a"), agent_id(41));
        assert!(ran.is_none(), "nothing of it is laid aside: {RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
    }

    #[test]
    fn a_call_of_an_agent_that_nobody_knows_ends_with_no_other() {
        let mut world = world("desk-unknown-agent");
        world.agent = None;
        // Nobody knows the model of the agent, so the definition of the type gives the one of the worker.
        world.defines("reviewer", &format!("model: {}\n", id_of("sonnet")));
        let desk = Desk::default();
        let session = session_id(31);
        let facts = world.facts(at(10)).expect("the facts of a test");
        let mut of = spawn(at(10), Some("reviewer"), None);
        of.agent = None;
        desk.open(
            facts,
            (of.clone(), Some(call("a"))),
            |_, _| false,
            |_| false,
        );
        assert!(desk.becomes(&of).is_some(), "{RULES}");
        assert!(desk.close(Went::On).1.is_some(), "{RULES}");
        let known = desk.ended(session, Ends::Agent(Some(agent_id(21))), at(11));
        assert_eq!(known, Vec::new(), "{RULES}");
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        let own = desk.ended(session, Ends::Agent(None), at(11));
        assert_eq!(own.len(), 1, "{RULES}");
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
    }

    #[test]
    fn a_hook_that_comes_again_holds_once() {
        let world = world("desk-again");
        let desk = Desk::default();
        let session = session_id(31);
        called(&desk, &world, 10, "a");
        let (_, back) = called(&desk, &world, 10, "a");
        assert_eq!(back, Vec::new(), "nothing is to be taken back: {RULES}");
        assert_eq!(desk.stands(), (1, 1), "it waits: {RULES}");
        desk.ran(session, &call("a"), agent_id(41))
            .expect("the call waits");
        let (_, back) = called(&desk, &world, 10, "a");
        assert_eq!(back, Vec::new(), "{RULES}");
        assert_eq!(desk.stands(), (0, 1), "its worker is known: {RULES}");
    }

    /// A worker in the background has its result as it starts, so a call that comes after its result may be the one
    /// of a worker that has spent nothing yet.
    #[test]
    fn a_call_that_comes_after_its_result_holds_for_the_worker_that_the_result_named() {
        let world = world("desk-after-result");
        let desk = Desk::default();
        let session = session_id(31);
        let is_done = |worker: AgentId| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let next = spawn(at(10), Some("reviewer"), None);
            desk.open(facts, (next, None), |_, agent| agent == worker, |_| false);
            desk.leaves();
        };
        let ran = desk.ran(session, &call("a"), agent_id(41));
        assert_eq!(ran, None, "no call waits: {RULES}");
        let (_, back) = called(&desk, &world, 10, "a");
        assert_eq!(desk.stands(), (0, 1), "its worker is known: {RULES}");
        desk.take_back(back);
        assert_eq!(desk.stands(), (0, 0), "{RULES}");
        called(&desk, &world, 10, "a");
        assert_eq!(desk.stands(), (0, 1), "the hook comes again: {RULES}");
        is_done(agent_id(42));
        assert_eq!(desk.stands(), (0, 1), "another worker is done: {RULES}");
        is_done(agent_id(41));
        assert_eq!(desk.stands(), (0, 0), "its own worker is done: {RULES}");

        // One that failed started no worker.
        assert_eq!(desk.failed(session, &call("b")), None, "{RULES}");
        let (_, back) = called(&desk, &world, 10, "b");
        assert_eq!((back, desk.stands()), (Vec::new(), (0, 0)), "{RULES}");

        // What its shim said is no result: the next hook of the call may say that it went on.
        assert_eq!(desk.refused(session, &call("c")), None, "{RULES}");
        called(&desk, &world, 10, "c");
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
    }

    /// The oldest result goes where there are too many. Its call waits then as one whose result is to come.
    #[test]
    fn the_desk_keeps_what_the_last_results_said_and_no_more() {
        let world = world("desk-most-results");
        let desk = Desk::default();
        let session = session_id(31);
        for n in 0..=MOST_RESULTS {
            desk.failed(session, &call(&format!("call-{n}")));
        }
        assert_eq!(desk.state().results.len(), MOST_RESULTS, "{RULES}");
        called(&desk, &world, 10, "call-1");
        assert_eq!(desk.stands(), (0, 0), "its result is kept: {RULES}");
        called(&desk, &world, 10, "call-0");
        assert_eq!(desk.stands(), (1, 1), "the oldest is gone: {RULES}");
    }

    #[test]
    fn a_step_whose_batch_was_not_written_is_taken_back() {
        let world = world("desk-taken-back");
        let desk = Desk::default();
        let session = session_id(31);
        let (_, back) = called(&desk, &world, 10, "a");
        desk.take_back(back);
        assert_eq!(desk.stands(), (0, 0), "a call: {RULES}");

        // The hook comes again, and reads the budget as it did before.
        assert_eq!(called(&desk, &world, 10, "a").0, Some(Tier::Deep));
        let ran = desk.ran(session, &call("a"), agent_id(41));
        let (first, back) = ran.expect("the call waits");
        desk.take_back(vec![back]);
        assert_eq!(desk.stands(), (1, 1), "a result: {RULES}");
        // Nobody knows the worker of the call, so none that is counted ends what it holds.
        let facts = world.facts(at(10)).expect("the facts of a test");
        let next = spawn(at(10), Some("reviewer"), None);
        desk.open(facts, (next, None), |_, _| true, |_| false);
        assert_eq!(desk.stands(), (1, 1), "{RULES}");
        let again = desk.ran(session, &call("a"), agent_id(41));
        assert_eq!(again.map(|(called, _)| called), Some(first), "{RULES}");

        // A call that came and ended in one batch is none, and neither is its worker.
        let of_one = Desk::default();
        let (_, mut back) = called(&of_one, &world, 10, "c");
        back.extend(of_one.refused(session, &call("c")));
        of_one.take_back(back);
        assert_eq!(of_one.stands(), (0, 0), "the last is taken first: {RULES}");

        // The same where two jobs of one group brought them, of which the first is taken back first. The call
        // comes again after that, and holds its price again.
        let of_two = Desk::default();
        for ran in [true, false] {
            let (_, of_call) = called(&of_two, &world, 10, "d");
            let later = if ran {
                let ran = of_two.ran(session, &call("d"), agent_id(43));
                ran.map(|(_, back)| back)
            } else {
                of_two.failed(session, &call("d"))
            };
            of_two.take_back(of_call);
            of_two.take_back(later.into_iter().collect());
            assert_eq!(of_two.stands(), (0, 0), "{ran}: {RULES}");
        }
        assert_eq!(called(&of_two, &world, 10, "d").0, Some(Tier::Deep));
        assert_eq!(of_two.stands(), (1, 1), "it comes again: {RULES}");

        // An end holds nothing again, since the hook that ended the call comes again.
        called(&desk, &world, 11, "b");
        let ended = desk.ended(session, Ends::Session, at(12));
        desk.take_back(ended);
        assert_eq!(desk.stands(), (1, 1), "the hold of the known one: {RULES}");
        let again = desk.ran(session, &call("b"), agent_id(42));
        assert!(again.is_some(), "it waits again: {RULES}");
    }

    #[test]
    fn a_call_that_the_harness_does_not_name_holds_until_its_agent_is_done_or_its_time_is_over() {
        let world = world("desk-unnamed");
        let desk = Desk::default();
        let mut tiers = Vec::new();
        for _ in 0..3 {
            opened(&desk, &world, 12, None);
            tiers.push(asks(&desk, 12, Went::On).0);
        }
        // Each is a worker of its own.
        assert_eq!(
            tiers,
            [Some(Tier::Deep), Some(Tier::Standard), None],
            "{RULES}"
        );
        assert_eq!(desk.stands(), (2, 2), "{RULES}");
        opened(&desk, &world, 22, None);
        assert_eq!(desk.stands(), (2, 0), "{RULES}");
        let ended = desk.ended(session_id(31), Ends::Agent(Some(agent_id(21))), at(22));
        assert_eq!(ended.len(), 2, "{RULES}");
    }
}
