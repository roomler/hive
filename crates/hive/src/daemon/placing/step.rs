//! What the job of a hook does for the enforcement of the router beside the desk (`super::desk`): when
//! it lays the facts of a spawn ready, what became of the call, and what the log and the daemon say.
//!
//! - **The facts are laid** only where the list in force holds the rule of the router, which it does
//!   at the levels advise and enforce, and where the ask is of a call that spawns a worker or runs a
//!   script that does ([`is_asked`]). So a call of any other tool, and every call in shadow mode, costs nothing here.
//! - **A refusal** of a budget is `budget.refused` in the envelope of the ask, and before it
//!   `budget.reached` where the budget is reached and no event says so yet ([`of_refusal`]). The log
//!   as the writer sees it is asked, in the job that writes, so one is written for a budget and a day,
//!   or for a run, until its cap changes. A refusal of work of which nobody knows the tier has the first of
//!   the two alone ([`of_reached`]), since the second names the tier.
//! - **A worker whose call has its result** ([`ran`]) is decided by `placement.decided` in its own
//!   envelope, in the batch of that result and at the time of the call ([`of_worker`]). Shadow mode may
//!   have decided the worker at its start, before the result came, and of two decisions the first by its
//!   time stands: the one of the call.
//! - **A worker that ran on another model** than the one that its call was given at `enforce`, from its
//!   start or after a change during its run, is said on the standard error of the daemon, once for each
//!   pair of models and minute ([`Unplaced::moved`]).
//!   The requests of the worker name the model that answers, and every sum of cost counts those.
//! - **A worker that is weighed at the price of another model**, since its own has none, and the
//!   definitions of types that do not read are said on the standard error as well, each once a minute
//!   ([`Unplaced::weighed`], [`Unplaced::unread`]). The log has no field for either.
//! - **A launch** asks the router at the level of the same rule ([`level_of_launch`]), and its events are made
//!   here as those of a worker are (`super::launch::events`).
//! - **A session in a version of its harness that Hive was not tested with** is asked nothing, so no rule
//!   and no budget holds a worker there, also one that is reached. The daemon says so of each session that
//!   Hive launched, at its first hook that finds the rule in the list ([`Untested`]), until a hook of it states
//!   a version that Hive was tested with.
//! - **A call to which the list gave no answer** ([`unanswered`]) is closed by the router at `enforce`, as a
//!   rule that fails closed closes its point, and is refused with words that ask for it again. The rule itself
//!   fails open, since it stands on the point of every tool and closes the calls of these alone. At `advise`
//!   the worker starts, held to nothing, and the answer to its call says so.
//! - **A worker that the router places nowhere** starts as it was asked for, and the log has no kind
//!   for it. The daemon says the cause on its standard error, one line for each cause and minute
//!   ([`Unplaced`]). So does it where it has no facts of a spawn, whose call is refused at `enforce`: the line
//!   says whether the worker started.

use std::collections::BTreeMap;
use std::path::Path;

use hive_adapter::HarnessVersion;
use hive_claude::sessions::profile_of;
use hive_claude::versions::worker;
use hive_core::account::Account;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::budget::{BudgetPlace, Reached};
use hive_core::event::placement::{Decided, Level};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_core::name::RuleName;
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::time::Timestamp;
use hive_router::budget::{Budget, HELD_FOR, Place};
use hive_rules::contract::{Action, Ask, Go, Matched, Point, Subject, Through, Verdict};
use hive_rules::list::asker::{Asked, Unreached};
use hive_rules::list::{Ordered, Origin};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use serde_json::value::RawValue;

use super::desk::{Desk, Went, stopped, unheld};
use super::launch::ToPlace;
use super::runs::Runs;
use super::worker::NoFacts;
use crate::cli::hook::starts_workers;
use crate::daemon::ruled::{NotReached, SAID_EVERY_MS, late};
use crate::enforce::record::{ReachedBudget, Refusal};
use crate::enforce::worker::{Outcome, Record};
use crate::enforce::{Becomes, NAME, NOTE, SCRIPT, SPAWNS};
use crate::rules::hook::{Decided as Asking, NotRecorded, decisions};
use crate::rules::start::HELD;

/// The tools at whose call the router is asked: those that spawn a worker, and the one that runs a script
/// that does.
pub const ASKED: [&str; 3] = [SPAWNS[0], SPAWNS[1], SCRIPT];

/// Whether `list` asks the router at `ask`: it holds the rule of the router, and the ask is of a call
/// that spawns a worker or runs a script that does.
pub fn is_asked(ask: &Ask, list: &Ordered) -> bool {
    is_of_workers(ask) && holds(list)
}

/// Whether `ask` is of a call that starts workers.
pub fn is_of_workers(ask: &Ask) -> bool {
    matches!(&ask.subject, Subject::ToolCall { tool, .. } if starts_workers(tool.as_str()))
}

/// Whether `list` holds the rule of the router, as it does at the levels advise and enforce.
pub fn holds(list: &Ordered) -> bool {
    list.rules().any(|(rule, _)| rule.name().as_str() == NAME)
}

/// The level at which the router in `list` asks `desk` about `ask`, or `None` where it does not.
pub fn level_of(ask: &Ask, list: &Ordered, desk: &Desk) -> Option<Level> {
    let mut rules = list.rules();
    let (rule, _) = rules.find(|(rule, _)| rule.name().as_str() == NAME)?;
    desk.level_of(rule.as_ref(), ask)
}

/// The level at which the router in `list` holds the launch `asked` at `now`: the one that its rule says to
/// `desk` of any call that spawns a worker, since the list does not say it. Without the rule it is `Shadow`.
/// `None` where the list stands in for a file of rules that is refused (`crate::rules::start`): that file may
/// set a level, and nobody knows which.
pub fn level_of_launch(
    asked: &ToPlace,
    now: Timestamp,
    list: &Ordered,
    desk: &Desk,
) -> Option<Level> {
    let mut rules = list.rules();
    if rules.any(|(rule, origin)| matches!(origin, Origin::BuiltIn) && rule.name().as_str() == HELD)
    {
        return None;
    }
    if !holds(list) {
        return Some(Level::Shadow);
    }
    let call = ExternalId::from_reported(SPAWNS[0])
        .ok()
        .zip(RawValue::from_string("{}".to_owned()).ok());
    let said = call.and_then(|(tool, input)| {
        let class = None;
        let subject = Subject::ToolCall { tool, class, input };
        let point = Point::ToolAboutToRun;
        let mut ask = Ask::new(point, Through::Hook, now, asked.node, subject);
        ask.session = Some(asked.session);
        level_of(&ask, list, desk)
    });
    // A rule that says no level holds as much as it can.
    Some(said.unwrap_or(Level::Enforce))
}

/// Whether what is held for a worker whose call was fired at `fired` still counts at `now`: a hold ends by
/// its time ([`HELD_FOR`]), and by then the worker has spent or is over.
pub fn holds_from(fired: Timestamp, now: Timestamp) -> bool {
    now.unix_millis().abs_diff(fired.unix_millis()) < HELD_FOR
}

/// Whether a rule of `list` may read what a worker starts on that a call of `tool` in `harness` starts. A
/// rule for the calls of another tool reads nothing of a worker.
pub fn reads_the_start(list: &Ordered, harness: &str, tool: &str) -> bool {
    list.may_read_starts_on(Point::ToolAboutToRun, harness, tool)
}

/// What became of a call that spawns a worker, by what the whole list said, or `None` where the shim gave
/// up before that. Of a list that did not answer in time, `not_reached` says whether a rule refused the call
/// all the same.
pub fn went(asked: Option<&Asked>, not_reached: Option<&NotReached>) -> Went {
    match asked {
        Some(Asked::Answered(answer)) => match answer.go {
            Go::Refused { .. } => Went::Refused,
            _ => Went::On,
        },
        _ if not_reached.is_some_and(|not| not.went() == late::Went::Refused) => Went::Closed,
        _ => Went::Unanswered,
    }
}

/// The rule that closes a call to which the list gives no answer, where the router asks about it at `level`
/// (the module doc).
pub fn closed_at(level: Option<Level>) -> Option<RuleName> {
    (level == Some(Level::Enforce)).then(|| {
        NAME.parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"))
    })
}

/// What becomes of the call of `decided`, about which the router is asked at `level`, where the list gave no
/// answer and no rule of it closes the point (the module doc).
pub fn unanswered(decided: &mut Asking, level: Option<Level>) {
    let ask = &decided.ask;
    let can = ask.can.and(ask.point.most());
    let Asked::Unreached { why, answer } = &mut decided.asked else {
        return;
    };
    if answer.go != Go::On {
        return;
    }
    let why = why_unreached(*why);
    match closed_at(level).filter(|_| can.refuse) {
        Some(by) => {
            let reason = stopped(why);
            answer.go = Go::Refused { by, reason };
            decided.decisions = decisions(ask.point, &decided.asked);
        }
        None if can.add_context => {
            let is_script =
                matches!(&ask.subject, Subject::ToolCall { tool, .. } if tool.as_str() == SCRIPT);
            answer.context.push(unheld(is_script, why));
        }
        None => {}
    }
}

/// Whether the list of `asked` gave no answer in time, and may give one when it is asked again.
pub fn is_missed(asked: &Asked) -> bool {
    use Unreached::{Busy, TooLong};
    matches!(
        asked,
        Asked::Unreached {
            why: TooLong | Busy,
            ..
        }
    )
}

/// The call that an input is of, as the harness names it. `observed` are the events of the input.
pub fn called(observed: &[Event]) -> Option<ExternalId> {
    observed.iter().find_map(|event| match &event.data {
        Data::ToolCalled(called) => called.harness_id.clone(),
        _ => None,
    })
}

/// The configuration folder that a session runs with, by the path of its transcript, which each input of
/// a hook names, or `None` where the path is of another form.
pub fn config_of(transcript: &Path) -> Option<&Path> {
    profile_of(transcript.parent()?.parent()?)
}

/// The model that answered `agent` in `session` last, as the projection of cost has it.
pub fn answered(cost: &Cost, session: SessionId, agent: AgentId) -> Option<DialSetting> {
    let requests = cost.chain(session)?.requests.values().rev();
    requests
        .filter(|request| request.agent == Some(agent))
        .find_map(|request| request.model.clone())
}

/// Whether a request of `agent`, hosted in `session`, is counted, by the projection of cost.
pub fn is_counted(cost: &Cost, session: SessionId, agent: AgentId) -> bool {
    let chain = cost.chain(session);
    chain.is_some_and(|chain| chain.parts.keys().any(|(of, _, _)| *of == Some(agent)))
}

/// Where an event of the enforcement stands: the envelope of the ask or of a worker.
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    /// The node.
    pub node: NodeId,
    /// The run.
    pub run: Option<RunId>,
    /// The agent.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: Option<SessionId>,
    /// The turn.
    pub turn: Option<TurnId>,
}

/// The event of `data` where `stood`, made by Hive, at `at`.
///
/// # Errors
///
/// As [`of_refusal`].
pub fn event(
    stood: Stood,
    at: Timestamp,
    data: Data,
    (clock, entropy): (&dyn Clock, &dyn Entropy),
) -> Result<Event, NotRecorded> {
    let id = draw(clock, entropy).map_err(NotRecorded::Entropy)?;
    Event::new(EventFields {
        id: id.id(EventId::new),
        at,
        node: stood.node,
        source: Source::Hive,
        run: stood.run,
        agent: stood.agent,
        session: stood.session,
        turn: stood.turn,
        actor: None,
        data,
    })
    .map_err(NotRecorded::Event)
}

/// The events of a worker that a budget refused, where the ask `stood`: `budget.reached` where the
/// budget is reached and the log of `runs` holds none that stands, and `budget.refused` that names it.
///
/// # Errors
///
/// Where `entropy` gives no bytes, or an event does not hold together.
pub fn of_refusal(
    refusal: &Refusal,
    stood: Stood,
    (runs, zone, accounts): (Runs<'_>, &Zone, &[Account]),
    made: (&dyn Clock, &dyn Entropy),
) -> Result<Vec<Event>, NotRecorded> {
    let around = (runs, zone, accounts);
    let (reached, first) = match &refusal.reached {
        Some(reached) => said((reached, refusal.run), stood.node, around, made)?,
        None => (None, None),
    };
    let refused = Data::BudgetRefused(refusal.refused(reached));
    let refused = event(stood, made.0.now(), refused, made)?;
    Ok(first.into_iter().chain([refused]).collect())
}

/// The event of the budget that `alone` refused work of which nobody knows the tier, on `node`, or `None`
/// where the log holds one that stands. The log has no kind for that refusal.
///
/// # Errors
///
/// As [`of_refusal`].
pub fn of_reached(
    alone: &ReachedBudget,
    node: NodeId,
    around: (Runs<'_>, &Zone, &[Account]),
    made: (&dyn Clock, &dyn Entropy),
) -> Result<Option<Event>, NotRecorded> {
    Ok(said((&alone.reached, alone.run), node, around, made)?.1)
}

/// The id of the event that says that a budget is `reached`, which stands in `run` where it is one of a run,
/// and the event itself where the log holds none that stands.
fn said(
    (reached, run): (&Reached, Option<RunId>),
    node: NodeId,
    (runs, zone, accounts): (Runs<'_>, &Zone, &[Account]),
    made: (&dyn Clock, &dyn Entropy),
) -> Result<(Option<EventId>, Option<Event>), NotRecorded> {
    let Some(budget) = stands(reached, run) else {
        return Ok((None, None));
    };
    let day = reached.day.map(|day| zone.day(day.from));
    if let Some(said) = runs.reached(&budget, day, (zone, accounts)) {
        return Ok((Some(said), None));
    }
    let stood = Stood {
        node,
        run,
        agent: None,
        session: None,
        turn: None,
    };
    let at = runs.after(made.0.now(), budget.place, accounts);
    let event = event(stood, at, Data::BudgetReached(reached.clone()), made)?;
    Ok((Some(event.id), Some(event)))
}

/// The budget that is `reached`, at its place, where the event of it names one.
pub(super) fn stands(reached: &Reached, run: Option<RunId>) -> Option<Budget> {
    let place = match &reached.budget {
        BudgetPlace::Run {} => Place::Run(run?),
        BudgetPlace::Project { project } => Place::Project(*project),
        BudgetPlace::Account {
            account: AccountRef::Listed { account },
        } => Place::Account(*account),
        BudgetPlace::Account { .. } => return None,
    };
    Some(Budget {
        place,
        cap: reached.cap,
    })
}

/// The decision of the worker `agent`, made at its call at `at`, which has the result `finished`.
///
/// # Errors
///
/// Where `entropy` gives no bytes, or the event does not hold together.
pub fn of_worker(
    (at, decided): (Timestamp, Decided),
    agent: AgentId,
    finished: &Event,
    made: (&dyn Clock, &dyn Entropy),
) -> Result<Event, NotRecorded> {
    let stood = Stood {
        node: finished.node,
        run: finished.run,
        agent: Some(agent),
        session: finished.session,
        turn: None,
    };
    event(stood, at, Data::PlacementDecided(decided), made)
}

/// A worker that a call started, as the result of the call names it.
#[derive(Clone, PartialEq, Debug)]
pub struct Ran<'a> {
    /// The session of the call, which hosts the worker.
    pub session: SessionId,
    /// The call.
    pub call: &'a ExternalId,
    /// The worker.
    pub agent: AgentId,
    /// The models that it ran on until the result, in order. Empty where the result says none.
    pub models: Vec<DialSetting>,
}

/// The worker of a call, where `ask` is of the result of a call that spawns one. `observed` are the
/// events of the same input, of which one ends the call.
pub fn ran<'a>(ask: &Ask, observed: &'a [Event]) -> Option<Ran<'a>> {
    let Subject::ToolResult { tool, output, .. } = &ask.subject else {
        return None;
    };
    if !SPAWNS.contains(&tool.as_str()) {
        return None;
    }
    let of = worker::ran(output)?;
    let session = ask.session?;
    let call = observed.iter().find_map(|event| match &event.data {
        Data::ToolFinished(finished) => finished.harness_id.as_ref(),
        _ => None,
    });
    Some(Ran {
        session,
        call: call?,
        agent: AgentId::worker(session, &of.worker),
        models: of.models,
    })
}

/// The call of a session that ended with no worker, as one that was refused, failed or cut off.
pub fn failed(event: &Event) -> Option<(SessionId, &ExternalId)> {
    use hive_core::event::tool::ToolOutcome;
    let Data::ToolFinished(finished) = &event.data else {
        return None;
    };
    if finished.outcome == ToolOutcome::Ok {
        return None;
    }
    Some((event.session?, finished.harness_id.as_ref()?))
}

/// What the input was that ended a call with no worker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EndedBy {
    /// The result that the harness gave of the call.
    Result,
    /// The end of the turn. The harness says nothing of a call that it leaves open, so the adapter closes it, and a
    /// result may still come.
    Turn,
    /// The call itself, which came after the end of its turn and is closed as that end closes one.
    Call,
}

/// What the input of the events `observed` was, where a call in it [`failed`].
pub fn ended_by(observed: &[Event]) -> EndedBy {
    let says = observed.iter().find_map(|event| match event.data {
        Data::ToolCalled(_) => Some(EndedBy::Call),
        Data::TurnEnded(_) => Some(EndedBy::Turn),
        _ => None,
    });
    says.unwrap_or(EndedBy::Result)
}

/// The sessions that Hive launched in a version of their harness that it was not tested with, with that
/// version, as the last hook of each states it while the router holds workers.
#[derive(Clone, Default, Debug)]
pub struct Untested(BTreeMap<SessionId, HarnessVersion>);

impl Untested {
    /// A hook of `session` stated `version` of `harness`, which Hive was not tested with: the line that
    /// says that nothing holds its workers, or `None` where it was said before.
    pub fn met(
        &mut self,
        session: SessionId,
        harness: &str,
        version: &HarnessVersion,
    ) -> Option<String> {
        if self.0.get(&session) == Some(version) {
            return None;
        }
        self.0.insert(session, version.clone());
        Some(format!(
            "hive daemon: the session {session} runs in the version {} of {harness}, which Hive was not tested with: no rule and no budget of the router holds a worker there",
            version.as_str(),
        ))
    }

    /// The session ended, or goes on in a version that Hive was tested with.
    pub fn gone(&mut self, session: SessionId) {
        self.0.remove(&session);
    }

    /// The sessions, in the order of their ids.
    pub fn sessions(&self) -> impl Iterator<Item = SessionId> + '_ {
        self.0.keys().copied()
    }
}

/// Why nobody knows what a budget has spent.
const NO_SPEND: &str = "what its budgets have spent does not read";

/// Why the rules gave no answer about a call, in words.
const fn why_unreached(why: Unreached) -> &'static str {
    match why {
        Unreached::TooLong | Unreached::Busy => "the rules gave no answer in time",
        Unreached::Panicked => "a rule failed",
        Unreached::Gone => "nothing asks the rules any more",
    }
}

/// Whether the rule `name` is one of the router, whose words name what the daemon knows of a call.
pub fn is_of_router(name: &RuleName) -> bool {
    [NAME, NOTE].contains(&name.as_str())
}

/// Whether `words`, which stand beside a call, are those of a rule that is none of the router, by what the rules that
/// `matched` asked for.
pub fn is_of_another(matched: &[Matched], words: &str) -> bool {
    matched.iter().any(|one| {
        let adds =
            matches!(&one.verdict, Verdict::Act(Action::AddContext { text }) if text == words);
        adds && !is_of_router(&one.rule)
    })
}

/// Whether `words` are those of a call that nobody could judge ([`stopped`], [`unheld`]). They are the same for each
/// call and name nothing of it, so they need no look for the values of the vault.
pub fn names_nothing(words: &str) -> bool {
    use Unreached::{Busy, Gone, Panicked, TooLong};
    let of_facts = [
        NoFacts::Unknown,
        NoFacts::Late,
        NoFacts::Moved,
        NoFacts::NoPlace,
        NoFacts::Masked,
        NoFacts::NoCaller,
        NoFacts::Gone,
    ];
    let of_rules = [TooLong, Busy, Panicked, Gone].map(why_unreached);
    let mut whys = (of_facts.iter().map(why_none))
        .chain(of_rules)
        .chain([NO_SPEND]);
    whys.any(|why| {
        words == stopped(why)
            || [true, false]
                .iter()
                .any(|&script| words == unheld(script, why))
    })
}

/// Why the daemon has no facts of a spawn, in the words that the person reads.
pub fn why_none(why: &NoFacts) -> &'static str {
    match why {
        NoFacts::Unknown => "the log does not hold its session, its run or its placement",
        NoFacts::NoSpend(_) => NO_SPEND,
        NoFacts::Late => "the files that say what holds it were not read in time",
        NoFacts::Moved => {
            "its session came to its folder a moment ago, whose files were not read by then"
        }
        NoFacts::NoPlace => "the log does not hold the folder that its session works in",
        NoFacts::Masked => {
            "the folder that its session works in has a value of the vault in its path, which the log leaves out, and nothing says which folder that is: no hook has named it since the daemon started, or the vault does not hold that value any more (a new session in that folder helps, since the log takes its folder anew)"
        }
        NoFacts::NoCaller => {
            "the id of the agent that makes the call cannot be read, so nobody knows which agent of its session it is"
        }
        NoFacts::Gone => {
            "the folder that its session works in is gone, or is behind a link that Hive does not follow, and nothing says which files held it"
        }
    }
}

/// When the daemon last said each cause for which a worker was placed nowhere, or ran on another model than
/// the one that its call was given.
#[derive(Clone, Default, Debug)]
pub struct Unplaced(BTreeMap<String, Timestamp>);

impl Unplaced {
    /// The line that says at `now` of a spawn that the router placed nowhere why, and what became of its
    /// call. `None` where the router placed it, and where a line said the same less than a minute before. The
    /// log has no kind for the refusal of such a worker, so the line says what its coordinator reads.
    pub fn of_outcome(&mut self, outcome: &Outcome, went: Went, now: Timestamp) -> Option<String> {
        let cause = match outcome.record.as_ref()? {
            Record::NotPlaced(why) => why.to_string(),
            Record::NoRoutes => "nobody knows the routes of its project".to_owned(),
            Record::Decided(_) | Record::Refused(_) => return None,
        };
        if let Becomes::Refused(words) = &outcome.becomes {
            return self.line(format!("hive daemon: a worker was refused: {words}"), now);
        }
        self.nowhere(&cause, went, now)
    }

    /// The line that says at `now` that a worker ran on another of `models` than the one that its call
    /// was given, which is the one of `decided` at the level enforce. `None` where it was given none or
    /// ran on no other, and where the result of the call names no model.
    pub fn moved(
        &mut self,
        decided: &Decided,
        models: &[DialSetting],
        now: Timestamp,
    ) -> Option<String> {
        let given = &decided.placement.model;
        let model = models.iter().find(|model| *model != given)?;
        if decided.level != Level::Enforce {
            return None;
        }
        let line = format!(
            "hive daemon: a worker was given the model {} and ran on {}: the harness chose another",
            given.as_str(),
            model.as_str(),
        );
        self.line(line, now)
    }

    /// The line that says at `now` that a worker on `model` was weighed at the price of `by`.
    pub fn weighed(
        &mut self,
        model: &DialSetting,
        by: &DialSetting,
        now: Timestamp,
    ) -> Option<String> {
        let line = format!(
            "hive daemon: a worker on {} was weighed at the price of {}: the price table has none for its model",
            model.as_str(),
            by.as_str(),
        );
        self.line(line, now)
    }

    /// The line that says at `now` how many files and places of the types of workers were not read or not
    /// understood, or `None` where each was.
    pub fn unread(&mut self, many: usize, now: Timestamp) -> Option<String> {
        let files = match many {
            0 => return None,
            1 => "1 file or place of the types of workers is not read or not understood".to_owned(),
            many => {
                format!(
                    "{many} files or places of the types of workers are not read or not understood"
                )
            }
        };
        let line = format!(
            "hive daemon: {files}, so nobody knows the model of a worker whose type may be defined there"
        );
        self.line(line, now)
    }

    /// The line that says at `now` that each of `projects`, by its name, holds a piece of `work`, a worker or a
    /// launch, by a limit, though no file names it above the project of that work any more. `None` where there is
    /// none.
    pub fn of_left(&mut self, work: &str, projects: &[String], now: Timestamp) -> Option<String> {
        if projects.is_empty() {
            return None;
        }
        let line = format!(
            "hive daemon: the limits of {} hold a {work} whose project stood below and is named elsewhere now: they hold it until the daemon starts again, and after that while the move waits for the word of the person",
            projects.join(", "),
        );
        self.line(line, now)
    }

    /// The line that says at `now` that a worker was held to no budget of a run above it whose start the log
    /// does not hold.
    pub fn of_unknown_run(&mut self, now: Timestamp) -> Option<String> {
        let line = "hive daemon: the log does not hold the start of a run above a worker, so the worker was not held to a budget that this run may have";
        self.line(line.to_owned(), now)
    }

    /// The line that says at `now` that nobody knew what a worker starts on, whose call went on, so that
    /// each of `rules`, which read that, read its call alone. `None` where there is no such rule.
    pub fn of_no_model(&mut self, rules: &[RuleName], now: Timestamp) -> Option<String> {
        if rules.is_empty() {
            return None;
        }
        let names: Vec<&str> = rules.iter().map(RuleName::as_str).collect();
        let line = format!(
            "hive daemon: nobody knows the model that a worker starts on, so these rules of the file read its call alone: {}",
            names.join(", "),
        );
        self.line(line, now)
    }

    /// The line that says at `now` what a launch that goes on is not held to, in the words `unasked` for whoever
    /// launches.
    pub fn of_launch(&mut self, unasked: &str, now: Timestamp) -> Option<String> {
        let line = format!("hive daemon: a session is launched. {unasked}");
        self.line(line, now)
    }

    /// The line that says at `now` that the sums of what was spent did not come up to the log.
    pub fn of_no_sums(&mut self, now: Timestamp) -> Option<String> {
        let line = "hive daemon: what the sessions have spent does not read, so the sums of it are not kept, and each call of a worker reads it anew";
        self.line(line.to_owned(), now)
    }

    /// The line that says at `now` that the router placed a worker nowhere by this `cause`, and that the
    /// worker started or that its call was refused.
    pub fn nowhere(&mut self, cause: &str, went: Went, now: Timestamp) -> Option<String> {
        let became = match went {
            Went::On | Went::Unanswered => "so it started as it was asked for",
            Went::Refused | Went::Closed => "and its call was refused",
        };
        let line = format!("hive daemon: the router placed a worker nowhere, {became}: {cause}");
        self.line(line, now)
    }

    /// The line, where it was not said less than a minute before.
    fn line(&mut self, line: String, now: Timestamp) -> Option<String> {
        let soon = |last: &Timestamp| {
            now.since(*last)
                .is_some_and(|since| since.as_millis() < SAID_EVERY_MS)
        };
        if self.0.get(&line).is_some_and(soon) {
            return None;
        }
        // One that is no longer said is forgotten, so that this grows with no log.
        self.0.retain(|_, last| soon(last));
        self.0.insert(line.clone(), now);
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_core::clock::{Entropy, NoEntropy};
    use hive_core::event::budget::BudgetPlace;
    use hive_core::id::RANDOM_BYTES;
    use hive_rules::contract::{
        Answer, Answered, Point, Rule, Runner, SanitizerRules, Through, Unreachable, Verdict,
    };
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
    use hive_store::projections::tree::Tree;

    use serde_json::value::RawValue;

    use super::super::budgets::Told;
    use super::super::world::{World, agent_id, at, project_id, run_id, session_id, spawn};
    use super::*;
    use crate::daemon::placing::spent::Holds;
    use crate::daemon::stamp::StampClock;
    use crate::enforce::{NoSpawns, Spawn, SpawnRule};

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/step.rs";

    /// A rule under the name of the router that says no level.
    struct Silent(RuleName);

    impl Rule for Silent {
        fn name(&self) -> &RuleName {
            &self.0
        }
        fn points(&self) -> &[Point] {
            &[Point::ToolAboutToRun]
        }
        fn runs(&self) -> Runner {
            Runner::Code
        }
        fn reports_only(&self) -> bool {
            false
        }
        fn unreachable(&self) -> Unreachable {
            Unreachable::Open
        }
        fn answered(&self) -> Answered {
            Answered::Home
        }
        fn evaluate(&self, _: &Ask) -> Option<Verdict> {
            None
        }
    }

    #[test]
    fn a_rule_of_the_router_that_says_no_level_holds_a_launch_as_enforce_does() {
        let asked = ToPlace {
            project: project_id(2),
            role: None,
            tier: None,
            node: super::super::world::node(),
            run: run_id(101),
            opens: true,
            cap: None,
            knows: None,
            agent: agent_id(101),
            session: session_id(101),
        };
        let level = |rules: Vec<Arc<dyn Rule>>| {
            let list = Ordered::of(SanitizerRules::of_this_build(), rules, Vec::new());
            let list = list.expect("the list of a test");
            level_of_launch(&asked, at(10), &list, &Desk::default())
        };
        assert_eq!(level(Vec::new()), Some(Level::Shadow), "{RULES}");
        let silent = Silent(NAME.parse().expect("a name of a rule"));
        assert_eq!(
            level(vec![Arc::new(silent)]),
            Some(Level::Enforce),
            "{RULES}"
        );
    }

    /// Randomness that counts, so that each id is another.
    #[derive(Default)]
    struct Counts(std::sync::atomic::AtomicU8);

    impl Entropy for Counts {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok([n; RANDOM_BYTES])
        }
    }

    /// The refusal of a reviewer in a world whose budget of `place` is spent.
    fn refused(name: &str, place: BudgetPlace, run: Option<RunId>, cap: u64) -> (World, Refusal) {
        let mut world = World::new(name);
        world.set = vec![(place, run, cap)];
        world.spent = vec![(12, at(6), cap)];
        let facts = world.facts(at(10)).expect("the facts of a test");
        let outcome = facts.outcome(&spawn(at(10), Some("reviewer"), None), &Holds::default());
        match outcome.and_then(|outcome| outcome.record) {
            Some(Record::Refused(refusal)) => (world, *refusal),
            other => panic!("a spent budget refuses: {other:?}"),
        }
    }

    fn stood() -> Stood {
        Stood {
            node: super::super::world::node(),
            run: Some(run_id(12)),
            agent: Some(agent_id(21)),
            session: Some(session_id(31)),
            turn: None,
        }
    }

    /// What the log tells of the budgets once it holds `events`.
    fn told(events: &[Event]) -> Told {
        let mut store = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_u128(1)));
        let texts = events
            .iter()
            .map(|event| serde_json::to_string(event).expect("an event is written as JSON"));
        store
            .append(texts.collect())
            .expect("the store of a test takes the texts");
        let mut told = Told::default();
        rebuild(&mut told, &store.reader()).expect("the store in memory reads");
        told
    }

    #[test]
    fn a_refusal_names_the_reached_budget_which_is_written_once_for_a_day() {
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let (_world, refusal) = refused("step-day", project, None, 1_000_000);
        let (clock, ids) = (StampClock(at(10)), Counts::default());
        let (zone, accounts) = (Zone::utc(), World::accounts());
        let tree = Tree::default();
        let write = |told: &Told| {
            let runs = Runs { tree: &tree, told };
            let around = (runs, &zone, accounts.as_slice());
            of_refusal(&refusal, stood(), around, (&clock, &ids)).expect("events of a test")
        };
        let first = write(&Told::default());
        let [reached, work] = first.as_slice() else {
            panic!("{first:?}");
        };
        assert!(matches!(reached.data, Data::BudgetReached(_)), "{RULES}");
        assert_eq!((reached.run, reached.session), (None, None), "{RULES}");
        let names = |event: &Event| match &event.data {
            Data::BudgetRefused(refused) => refused.reached,
            other => panic!("{other:?}"),
        };
        assert_eq!(names(work), Some(reached.id), "{RULES}");
        assert_eq!(work.session, Some(session_id(31)), "{RULES}");
        // The next refusal of the day names the event that stands.
        let next = write(&told(&first));
        let [work] = next.as_slice() else {
            panic!("{next:?}");
        };
        assert_eq!(names(work), Some(reached.id), "{RULES}");
    }

    #[test]
    fn a_reached_budget_is_written_once_also_where_no_refusal_stands_beside_it() {
        let project = BudgetPlace::Project {
            project: project_id(1),
        };
        let (_world, refusal) = refused("step-alone", project, None, 1_000_000);
        let alone = ReachedBudget {
            reached: refusal.reached.clone().expect("a reached budget"),
            run: refusal.run,
        };
        let (clock, ids) = (StampClock(at(10)), Counts::default());
        let (zone, accounts) = (Zone::utc(), World::accounts());
        let tree = Tree::default();
        let write = |told: &Told| {
            let runs = Runs { tree: &tree, told };
            let around = (runs, &zone, accounts.as_slice());
            let node = super::super::world::node();
            of_reached(&alone, node, around, (&clock, &ids)).expect("an event of a test")
        };
        let first = write(&Told::default()).expect("the first is written");
        assert!(matches!(first.data, Data::BudgetReached(_)), "{RULES}");
        assert_eq!((first.run, first.session), (None, None), "{RULES}");
        let told = told(std::slice::from_ref(&first));
        assert_eq!(write(&told), None, "one of the day stands: {RULES}");
        // A refusal beside it names that one.
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let around = (runs, &zone, accounts.as_slice());
        let next = of_refusal(&refusal, stood(), around, (&clock, &ids));
        let next = next.expect("events of a test");
        let names: Vec<_> = (next.iter())
            .map(|event| match &event.data {
                Data::BudgetRefused(refused) => refused.reached,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(names, [Some(first.id)], "{RULES}");
    }

    #[test]
    fn the_budget_of_a_run_above_is_reached_in_that_run() {
        let above = Some(run_id(11));
        let (_world, refusal) = refused("step-run", BudgetPlace::Run {}, above, 1_000_000);
        let (clock, ids) = (StampClock(at(10)), Counts::default());
        let (none, zone) = (Told::default(), Zone::utc());
        let runs = Runs {
            tree: &Tree::default(),
            told: &none,
        };
        let events = of_refusal(&refusal, stood(), (runs, &zone, &[]), (&clock, &ids));
        let runs: Vec<_> = events
            .expect("events of a test")
            .iter()
            .map(|event| event.run)
            .collect();
        assert_eq!(runs, [above, Some(run_id(12))], "{RULES}");
    }

    #[test]
    fn only_a_list_with_the_rule_of_the_router_is_given_facts_and_only_for_a_spawn() {
        let ask = |tool: &str| {
            let subject = Subject::ToolCall {
                tool: ExternalId::from_reported(tool).expect("the name of a tool"),
                class: None,
                input: RawValue::from_string("{}".to_owned()).expect("a call"),
            };
            let node = NodeId::new(at(0), [5; RANDOM_BYTES]);
            Ask::new(Point::ToolAboutToRun, Through::Hook, at(10), node, subject)
        };
        let list = |rules: Vec<Arc<dyn hive_rules::contract::Rule>>| {
            Ordered::of(SanitizerRules::of_this_build(), rules, Vec::new())
                .expect("a list of a test")
        };
        let rule = SpawnRule::new(Level::Advise, Arc::new(NoSpawns));
        let with = list(vec![Arc::new(rule)]);
        let tools = ["Agent", "Task", "Workflow", "Bash"];
        for (tool, asked) in tools.into_iter().zip([true, true, true, false]) {
            assert_eq!(is_asked(&ask(tool), &with), asked, "{tool}: {RULES}");
            assert!(!is_asked(&ask(tool), &list(Vec::new())), "{tool}: {RULES}");
        }
    }

    #[test]
    fn a_call_goes_on_where_the_list_answered_in_time_and_refused_nothing() {
        let answer = |go: Go| {
            Asked::Answered(Answer {
                go,
                ..Answer::go_on()
            })
        };
        let by = || NAME.parse().expect("the name of a rule");
        let reason = || "No.".to_owned();
        let refused = Go::Refused {
            by: by(),
            reason: reason(),
        };
        let held = Go::Held {
            by: by(),
            reason: reason(),
            item: None,
        };
        assert_eq!(went(Some(&answer(Go::On)), None), Went::On, "{RULES}");
        assert_eq!(went(Some(&answer(held)), None), Went::On, "{RULES}");
        assert_eq!(went(Some(&answer(refused)), None), Went::Refused, "{RULES}");
        // Nobody heard the list: a rule that refuses then has the last word, whoever says it.
        let unreached = Asked::Unreached {
            why: hive_rules::list::asker::Unreached::TooLong,
            answer: Answer::go_on(),
        };
        for asked in [None, Some(&unreached)] {
            assert_eq!(went(asked, None), Went::Unanswered, "{RULES}");
            for (closed, is_let_go, then) in [
                (None, false, Went::Unanswered),
                (Some(by()), false, Went::Closed),
                (Some(by()), true, Went::Unanswered),
            ] {
                let not_reached = NotReached::too_late(Point::ToolAboutToRun, closed, is_let_go);
                assert_eq!(went(asked, Some(&not_reached)), then, "{RULES}");
            }
        }
    }

    /// The end of the call `call` of the session 31.
    fn finished(call: &str) -> Event {
        let id = |text: &str| ExternalId::from_reported(text).expect("a name of a test");
        let data = Data::ToolFinished(hive_core::event::tool::Finished {
            harness_id: Some(id(call)),
            tool: id("Agent"),
            outcome: hive_core::event::tool::ToolOutcome::Ok,
        });
        let stood = stood();
        let mut fields = EventFields {
            id: EventId::new(at(12), [42; RANDOM_BYTES]),
            at: at(12),
            node: stood.node,
            source: Source::Hook,
            run: stood.run,
            agent: stood.agent,
            session: stood.session,
            turn: Some(TurnId::new(at(11), [41; RANDOM_BYTES])),
            actor: None,
            data,
        };
        // The id of an occurrence that the harness names is derived from that name.
        let key = fields.key().expect("the end of a call has a key");
        fields.id = EventId::derived(&key);
        Event::new(fields).expect("an event of a test")
    }

    /// The ask of the result of a call of `tool`.
    fn result(tool: &str, output: &str) -> Ask {
        let subject = Subject::ToolResult {
            tool: ExternalId::from_reported(tool).expect("the name of a tool"),
            class: None,
            output: RawValue::from_string(output.to_owned()).expect("a result"),
        };
        let node = super::super::world::node();
        let mut ask = Ask::new(Point::ToolResultBack, Through::Hook, at(12), node, subject);
        ask.session = Some(session_id(31));
        ask
    }

    #[test]
    fn the_result_of_a_call_names_its_worker_and_the_models_that_ran() {
        let observed = [finished("call-1")];
        let output = r#"{"status":"completed","agentId":"a1","resolvedModel":"claude-opus-5-5"}"#;
        let ask = result("Agent", output);
        let worker = ran(&ask, &observed).expect("a worker");
        let id = ExternalId::from_reported("a1").expect("the id of a worker");
        assert_eq!(worker.session, session_id(31), "{RULES}");
        assert_eq!(worker.call.as_str(), "call-1", "{RULES}");
        assert_eq!(
            worker.agent,
            AgentId::worker(session_id(31), &id),
            "{RULES}"
        );
        let models: Vec<&str> = worker.models.iter().map(DialSetting::as_str).collect();
        assert_eq!(models, ["claude-opus-5-5"], "{RULES}");
        for (tool, output) in [("Bash", output), ("Agent", "null"), ("Workflow", output)] {
            assert_eq!(
                ran(&result(tool, output), &observed),
                None,
                "{tool}: {RULES}"
            );
        }
        assert_eq!(ran(&ask, &[]), None, "no call ends: {RULES}");
    }

    /// The decision of a reviewer, whom the route puts on the Opus of the newest version.
    fn decided(name: &str) -> Decided {
        let facts = World::new(name).facts(at(10));
        let facts = facts.expect("the facts of a test");
        let outcome = facts.outcome(&spawn(at(10), Some("reviewer"), None), &Holds::default());
        match outcome.and_then(|outcome| outcome.record) {
            Some(Record::Decided(decided)) => *decided,
            other => panic!("the router places it: {other:?}"),
        }
    }

    #[test]
    fn the_decision_of_a_worker_stands_at_the_time_of_its_call_in_the_run_of_its_session() {
        let made = (
            &StampClock(at(12)) as &dyn Clock,
            &Counts::default() as &dyn Entropy,
        );
        let decided = decided("step-decided");
        let of = (at(10), decided.clone());
        let event = of_worker(of, agent_id(41), &finished("call-1"), made).expect("an event");
        assert_eq!(event.at, at(10), "{RULES}");
        assert_eq!(event.agent, Some(agent_id(41)), "{RULES}");
        assert_eq!(
            (event.run, event.session),
            (Some(run_id(12)), Some(session_id(31)))
        );
        assert_eq!(event.data, Data::PlacementDecided(decided), "{RULES}");
    }

    #[test]
    fn a_worker_that_ran_on_another_model_than_it_was_given_is_said_once_in_a_minute() {
        let mut said = Unplaced::default();
        let mut decided = decided("step-moved");
        let given = decided.placement.model.clone();
        let other = DialSetting::from_reported("claude-opus-5-5").expect("a model");
        assert_ne!(given, other);
        let (alone, moved) = ([given.clone()], [other.clone()]);
        assert_eq!(said.moved(&decided, &alone, at(10)), None, "{RULES}");
        assert_eq!(said.moved(&decided, &[], at(10)), None, "{RULES}");
        let line = said.moved(&decided, &moved, at(10)).expect("it is said");
        for model in [&given, &other] {
            assert!(line.contains(model.as_str()), "{line}");
        }
        assert_eq!(said.moved(&decided, &moved, at(10)), None, "{RULES}");
        assert!(said.moved(&decided, &moved, at(11)).is_some(), "{RULES}");
        // The harness changed the model during the run.
        let changed = [given.clone(), other.clone(), given.clone()];
        assert!(said.moved(&decided, &changed, at(13)).is_some(), "{RULES}");
        // An advice gave it no model.
        decided.level = Level::Advise;
        assert_eq!(said.moved(&decided, &moved, at(20)), None, "{RULES}");
    }

    #[test]
    fn whose_price_was_taken_and_how_many_definitions_do_not_read_is_said_once_in_a_minute() {
        let mut said = Unplaced::default();
        let model = |text: &str| DialSetting::from_reported(text).expect("a model of a test");
        let (new, old) = (model("claude-opus-99"), model("claude-opus-5-5"));
        let line = said.weighed(&new, &old, at(10));
        assert_eq!(
            line.as_deref(),
            Some(
                "hive daemon: a worker on claude-opus-99 was weighed at the price of claude-opus-5-5: the price table has none for its model"
            )
        );
        assert_eq!(said.weighed(&new, &old, at(10)), None, "{RULES}");
        assert!(said.weighed(&new, &old, at(11)).is_some(), "{RULES}");
        assert_eq!(said.unread(0, at(10)), None, "{RULES}");
        for (many, wanted) in [
            (
                1,
                "hive daemon: 1 file or place of the types of workers is not read or not understood, so nobody knows the model of a worker whose type may be defined there",
            ),
            (
                3,
                "hive daemon: 3 files or places of the types of workers are not read or not understood, so nobody knows the model of a worker whose type may be defined there",
            ),
        ] {
            let mut said = Unplaced::default();
            assert_eq!(said.unread(many, at(10)).as_deref(), Some(wanted));
            assert_eq!(said.unread(many, at(10)), None, "{RULES}");
        }
    }

    #[test]
    fn the_configuration_folder_of_a_session_is_known_by_the_path_of_its_transcript() {
        let of = |path: &str| config_of(Path::new(path)).map(Path::to_path_buf);
        let folder = |path: &str| Some(std::path::PathBuf::from(path));
        for (path, wanted) in [
            (
                "/work/user/.claude/projects/-work-shop/0f6c1a52.jsonl",
                folder("/work/user/.claude"),
            ),
            (
                "/srv/second/projects/-work-shop/0f6c1a52.jsonl",
                folder("/srv/second"),
            ),
            ("/srv/second/other/-work-shop/0f6c1a52.jsonl", None),
            ("0f6c1a52.jsonl", None),
            ("", None),
        ] {
            assert_eq!(of(path), wanted, "{path}: {RULES}");
        }
    }

    /// The words of a call that nobody could judge are known as such, and no others are.
    #[test]
    fn the_words_of_a_call_that_nobody_could_judge_name_nothing_of_it() {
        let spend = Problem::new(ErrorCode::Internal, "/srv/shop does not read");
        for why in [
            NoFacts::Unknown,
            NoFacts::NoSpend(spend),
            NoFacts::Late,
            NoFacts::Moved,
            NoFacts::NoPlace,
            NoFacts::Masked,
            NoFacts::NoCaller,
            NoFacts::Gone,
        ] {
            let why = why_none(&why);
            for words in [stopped(why), unheld(true, why), unheld(false, why)] {
                assert!(names_nothing(&words), "{words}");
                assert!(
                    !names_nothing(&format!("{words} See /srv/shop.")),
                    "{words}"
                );
            }
        }
        assert!(!names_nothing(&stopped("the file /srv/shop does not read")));
    }

    #[test]
    fn a_cause_is_said_once_in_a_minute() {
        let world = World::new("placing-said");
        world.writes("projects/shop/router.toml", "this is no file of routes");
        let of = |world: &World, level: Level| {
            let facts = world.facts(at(10)).expect("the facts of a test");
            let one = Spawn {
                level,
                ..spawn(at(10), Some("reviewer"), None)
            };
            let outcome = facts.outcome(&one, &Holds::default());
            outcome.expect("something becomes of the spawn")
        };
        let mut said = Unplaced::default();
        let starts = of(&world, Level::Advise);
        let line = said.of_outcome(&starts, Went::On, at(10));
        let line = line.expect("the first is said");
        assert!(line.contains("nobody knows the routes"), "{line}");
        assert!(line.contains("so it started"), "{line}");
        assert_eq!(said.of_outcome(&starts, Went::On, at(10)), None, "{RULES}");
        // Another rule refused the call.
        let refused = said.of_outcome(&starts, Went::Refused, at(10));
        let refused = refused.expect("another call was refused");
        assert!(refused.contains("its call was refused"), "{refused}");
        let other = said.nowhere(why_none(&NoFacts::Unknown), Went::On, at(10));
        assert!(other.is_some(), "another cause: {RULES}");
        // One that waits did not start, and the line names the file.
        let waits = said.of_outcome(&of(&world, Level::Enforce), Went::Refused, at(10));
        let waits = waits.expect("another line");
        assert!(waits.contains("router.toml never loaded"), "{waits}");
        assert!(!waits.contains("so it started"), "{waits}");
        world.writes("projects/shop/router.toml", "");
        let placed = of(&world, Level::Enforce);
        assert_eq!(said.of_outcome(&placed, Went::On, at(11)), None, "{RULES}");
        let again = said.of_outcome(&starts, Went::On, at(11));
        assert!(again.is_some(), "{RULES}");
    }
}
