//! What the job of a hook reads for the rules (block B28, `crate::rules`), beside the input: the
//! version of the harness of a launched session, and the cache of the session that asks. And what it
//! keeps of their answers: the answer to each input of late, and when a rule was last said not to
//! be reached.
//!
//! # The version of a launched session
//!
//! The body of a hook of some harnesses names no version of its harness, and an adapter gives an
//! ask, and a reply that says more than go on, only under a version that it was tested against
//! (`hive_adapter::Input::stated`). The daemon knows the version with which its home launched a
//! session ([`Launches`]), and gives the adapter that one beside each hook of the session
//! ([`known`]). A session that this home did not launch has none: its hooks are observed, and no
//! rule steers them.
//!
//! What a hook states of its version, by the header `HARNESS_VERSION` of the shim (`cli/hook`), is
//! the word of whoever posts it, and decides nothing here. A session that was not launched gains
//! nothing by naming a version, and one that was launched cannot take itself out of the rules by
//! naming none or another one. It gains no yes either: the list refuses and holds, and never
//! grants (`hive_rules::contract::Go`).
//!
//! The frame of a hook of the spool is asked of no rule. Its version says there which hook it was:
//! the one of the launch, whose answer the harness waits for, states the version of the launch
//! (`spool.rs`, [`Note::stated`]). The answer of any other did nothing, so no decision is recorded
//! of it.
//!
//! # The cache that the guard reads
//!
//! The cache guard (`hive_rules::guard`) stands on a prompt that nobody typed, and reads whether
//! the cache of the session is warm and how large its context is. Both are of the projection of
//! cost that the hub follows, which holds what every answered hook and every part of the
//! telemetry wrote: the job reads it on the thread of the keeper, under the lock of the
//! projections, and only for such a prompt. A read of the API that holds that lock then holds up
//! the job, and with it the hooks queued behind it. No other job of a hook takes the lock. A
//! session of which the projection knows no cache gives none, and the guard then holds nothing.
//!
//! # The time of an answer
//!
//! The shim gives up after its wait, and the harness then goes on as though no rule stood
//! ([`shim_waits`]). At a point that a rule closes it waits longer, and then it refuses. So one
//! bound holds all that the daemon does for an answer, from the moment at which the request came
//! ([`Since`], [`Due`]): the queue of the hub and of the writer, the ask, the commit, and the wait
//! for the sync. The ask gets what the queue left of the bound, and
//! [`ASK_MOST`](hive_rules::list::asker::ASK_MOST) of it at the most.
//!
//! - Where the bound has passed before the ask, no rule is asked. The answer is the one of a list
//!   that cannot be reached ([`unasked`]), and what passes goes on. So it is only at a point that no rule closes
//!   and at which the sanitizer searches nothing. At every other the bound ends with the line below, however short
//!   the wait of the shim is, so nothing goes on there that nobody judged ([`Due::next`]).
//! - Where only the last third of the shim's wait is left, which the commit and the way back to
//!   the shim need, no rule is asked either, and nothing is answered but `503 busy`. The log holds
//!   no decision, and the shim, or the frame that it left in the spool, stands. The same holds
//!   where the shim's wait passed while the list was asked. So the log never says of an answer that
//!   it was applied where the daemon knew it to be too late.
//!
//! The start of the shim's process counts in the budget that the harness gives a hook. Where it took so long that the
//! shim cannot wait as long as it would, the shim says in a header of the request how long it does
//! ([`waited_by_the_shim`]), and all lines follow that. A shorter wait moves the lines of a point and makes it no
//! other point: which of them end the bound there stays as it is.
//!
//! At a point that a rule closes, both lines follow the longer wait of the shim: a queue that is
//! longer than the wait at an open point refuses no call there that the rules let go. The ask gets
//! no more time than at any other point, since the writer stands still while the list is asked, and
//! every hook behind it waits. A rule that needs longer is not reached, and the point is refused.
//!
//! A call that is refused so was judged by nobody, and in a launched session the rules of the sanitizer close
//! every call. So before it is refused the list is asked about it again, as about a call that starts workers
//! (below), as often as the longer wait of the shim allows. The other points are asked about once.
//!
//! # A prompt and a result that the sanitizer searches
//!
//! Where the list holds the rules of the sanitizer, a prompt and a result are searched for secrets as they come,
//! before the hub takes the hook, and a long one takes longer than the shim waits at most points. So the shim of a
//! launch waits up to a second there, and both lines follow it. Those rules close no point, so what passes would go
//! on where the list gives no answer, and a value with it. So the list is asked again there as about a call that a
//! rule closes. Where it gives none to the end, the rules of the sanitizer are heard by themselves, by what was seen
//! before the ask ([`heard`]): a prompt in which something was found is held, and a
//! result goes on masked. What comes too late for the shim is answered `503`. The shim then holds the prompt, or
//! puts words in the place of the result, and its frame in the spool says so (`cli/hook`).
//!
//! An input of a launch that does not read is judged by nobody either, so it is answered `400`.
//!
//! # A session that no launch has
//!
//! After a `/clear` the harness goes on in the same process under another id, with the hooks of the launch, and a
//! person can take up an older session within it. The hub knows a launch by the id that it gave to the session, so
//! it knows no session of the new one, and no rule is asked about a session that this home did not launch. But the
//! hook says of itself that it is of a launch: it states the version of its harness, which no other hook does
//! ([`is_of_a_launch`]). So where such a hook names a session that no launch has, at a point that the sanitizer
//! searches or that a rule closes ([`of_no_launch`]), it is answered `503` as where nobody judged it. In a release that
//! Hive was tested with its shim holds the prompt, refuses the call, puts words in the place of the result, and says
//! that another session is needed. In another release it lets them go on ([`holds_alone`]).
//!
//! # A session in which nobody is asked
//!
//! A rule that holds a call has the harness ask the person. In the permission mode `dontAsk` the harness refuses
//! what would be asked, and of `bypassPermissions` no page says what it does with such an answer. So in a mode of
//! which it is not known that it asks ([`ASKS`]) the answer of a hold is a refusal, by the same rule, and the log
//! says a refusal ([`refuses_what_nobody_is_asked`]).
//!
//! # A call that starts workers
//!
//! Before one the shim of a launch waits longer as well, and both lines follow it.
//! The files by which the router judges the worker are read in that time, before the hub takes the hook and
//! with nothing held (`placing/laid.rs`). They get half of what is left ([`Due::reads_within`]), so that the
//! rules after them have the other half.
//!
//! On a busy machine the thread of the rules may not run for longer than an ask has, and a worker that starts
//! with no budget asked may spend for hours. So where the list asks the router of such a call and gives no
//! answer in time, the list is asked again ([`AskedBefore`]). The job of the hook writes nothing then, holds nothing,
//! and is over. Whoever waits for its answer hands the hook in again after a pause, in which the writer has the
//! hooks of others, and as often as the time of the hook allows ([`Due::asks_again`]). Each ask is one like any
//! other, with the same bound, and it takes what is known and held by then.
//!
//! What the last ask leaves without an answer goes by the level of the router (`placing/step.rs`): at `enforce` it
//! is refused, with words that ask for the same call again, and at `advise` it goes on, and the answer to the
//! harness says that nothing holds the worker. While an event of the log is lost the person is asked about it as about
//! every other (`placing/lost.rs`). It counts as below. So it is where no time was left to ask at all,
//! up to the end of the shim's wait: such a call gets no `503`, which would say nothing.
//!
//! Of an ask that no rule answered the log says nothing where what passed went on, but where it is
//! an end that is let go (below). So the hub counts
//! every such ask by the day, those after which it went on and those after which it was refused each
//! by itself, and the daemon writes the count into a file of the home ([`late`]).
//!
//! # The end that is let go
//!
//! A rule that fails closed at the end of a turn or of a sub-agent refuses it once where the list
//! gives no answer. Where the harness says that an end was refused before, the daemon lets this one
//! go, as the shim does with no daemon (`cli/hook`): otherwise an agent would work on, and spend,
//! for as long as the rule hangs. The decision is recorded as one that the answer went on without,
//! the daemon says so, and the ask counts among those after which it went on. The harness does not
//! say who refused the end before, so an end is let go too where the rule itself did and gives no
//! answer now. A refusal that a rule gives of this end is another matter, and stands ([`let_go`]).
//!
//! # An answer that nobody read
//!
//! An answer that the daemon sent in time and that nobody read is not known here: the shim may
//! have given up while the answer was on its way, or its harness may have ended it. Only the frame
//! that such a shim leaves in the spool says so.
//!
//! # The answer to an input taken before
//!
//! An input that the hub took before gets the answer that the list gave it then, which the log may
//! hold a decision of, whatever list is in force now ([`Answers`]). The record is in memory and
//! holds the last [`MOST`] inputs that were asked. An input that comes again after a restart of the
//! daemon, or after more of them, is asked of the list in force then, and its answer writes
//! nothing: a decision is an event, which holds neither the reason nor the text that the harness
//! was given.
//!
//! # A list that was not reached
//!
//! Where a rule panicked or took too long, the ask is answered as each rule declared
//! (`hive_rules::list::asker`), and a rule that fails closed leaves its decision in the log. A rule
//! that fails open leaves none, so the daemon says it on its standard error, a line for each rule,
//! each thing that became of the ask, and minute at the most ([`Unasked`]). A posted hook that the full queue of the writer refuses is
//! read by nobody, so its point is not known and it is in no count: the daemon says it as well, once
//! a minute at the most.

use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, PoisonError, RwLock};

use hive_adapter::{Adapter, HarnessVersion, Tree};
use hive_claude::adapter::HARNESS;
use hive_core::clock::draw;
use hive_core::event::rule::{self, Done};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::handle::SecretRef;
use hive_core::id::SessionId;
use hive_core::name::RuleName;
use hive_core::time::{self, Timestamp};
use hive_rules::contract::{Answer, Answered, Ask, Can, Done as Did, Go, Point, Subject, Typed};
use hive_rules::guard::CacheNow;
use hive_rules::list::asker::{Asked, Asker, Unreached};
use hive_rules::list::record::{self, Outcome};
use hive_rules::points;
use hive_rules::sanitizer::rules::{RESULT, Unsearched};
use hive_store::contract::{Position, Reader, StoreError, Stored};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use serde::Deserialize;

use super::launched::keeper::Record;
use super::launched::part::Begins;
use super::sources::Deadline;
use super::spool::Note;
use super::stamp::{Stamp, StampClock};
use crate::cli::hook::{ANSWER_WAIT, HARNESS_VERSION, WAITED_ANSWER_WAIT, WAITS};
use crate::enforce::NAME;
use crate::rules::fallback::CLOSED_WAIT;
use crate::rules::hook::{self as way_back, Decided, decisions};
use crate::rules::ids::RuleEntropy;
use crate::sanitizer::guards::unsearched;
use crate::sanitizer::noticed::Became;

pub mod heard;
pub mod late;

use late::Went;

/// The most inputs whose answers the hub knows again: far more than the harnesses of a node have
/// under way at once. The oldest goes first.
pub const MOST: usize = 1024;

/// The least milliseconds between two lines that say that one rule was not reached.
pub const SAID_EVERY_MS: u64 = 60_000;

/// When a request came, on the clock of the hub, and the most that an answer of the rules to it may
/// take from then on (the module doc, The time of an answer).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Since {
    /// When the request came.
    pub at: Timestamp,
    /// The most for the queue, the ask, the commit and the wait for the sync together.
    pub most: Duration,
}

/// How long the shim of a hook of `harness` waits for the daemon where the hook asks the rules at
/// `point` (`cli/hook`): a second at the end of a turn or of a session, for which Claude Code waits
/// in any case, as long where `longer` says that the ask is about a call that starts workers or about a text that
/// the sanitizer searches ([`searched_by`]), and milliseconds at every other point. The hook of a launch alone
/// waits so there, and no other hook asks the rules. Where a rule closes the point ([`closes`]) it waits
/// [`CLOSED_WAIT`] at the least.
pub fn shim_waits(harness: &str, (point, longer): (Point, bool), is_closed: bool) -> Duration {
    let wait = match point {
        Point::AgentSaysDone | Point::SessionAboutToClose if harness == HARNESS => {
            WAITED_ANSWER_WAIT
        }
        _ if harness == HARNESS && longer => WAITED_ANSWER_WAIT,
        _ => ANSWER_WAIT,
    };
    if is_closed {
        wait.max(CLOSED_WAIT)
    } else {
        wait
    }
}

/// Whether a rule of the list of `asker` closes `point` while no daemon is reached, where the
/// harness, which lets an answer there do what `can` says, takes a refusal: its shim then waits
/// longer, and refuses without an answer.
pub fn closes(asker: &Asker, point: Point, can: Can) -> bool {
    closed_by(asker, point, can).is_some()
}

/// The rule that closes `point` so ([`closes`]), if any.
pub fn closed_by(asker: &Asker, point: Point, can: Can) -> Option<RuleName> {
    let list = asker.in_force();
    let closed = list.unreachables().closed_by(point, Answered::Node);
    closed.filter(|_| can.and(point.most()).refuse).cloned()
}

/// Whether a posted hook with these headers says of itself that it is of a session that a home launched: it states the
/// version of the harness of its launch, which the shim of a launch alone does (`cli/hook`).
pub fn is_of_a_launch(headers: &[(&str, &str)]) -> bool {
    (headers.iter()).any(|(name, _)| name.eq_ignore_ascii_case(HARNESS_VERSION))
}

/// How long the shim of a posted hook waits for the answer at the most, where it says so in these headers. The shim of
/// an earlier build says nothing, and neither does a hook of setup.
pub fn waited_by_the_shim(headers: &[(&str, &str)]) -> Option<Duration> {
    let of = |(name, _): &&(&str, &str)| name.eq_ignore_ascii_case(WAITS);
    let (_, waits) = headers.iter().find(of)?;
    waits.parse().ok().map(Duration::from_millis)
}

/// The version of the harness that the shim of a posted hook states in these headers, by which it says itself what it
/// does without an answer. It says nothing of the launch, which the daemon knows ([`Launches::version`]).
pub fn stated_by_the_shim(headers: &[(&str, &str)]) -> Option<HarnessVersion> {
    let of = |(name, _): &&(&str, &str)| name.eq_ignore_ascii_case(HARNESS_VERSION);
    let (_, version) = headers.iter().find(of)?;
    HarnessVersion::from_reported(version).ok()
}

/// The rule for which the shim of a launch holds, refuses or puts words in the place of what passes at `point` in a
/// session that no launch has (the module doc), or `None` where it goes on. Nobody can say what the harness would
/// take there, so it counts for nothing.
pub fn of_no_launch(asker: &Asker, point: Point) -> Option<RuleName> {
    let list = asker.in_force();
    let closed = || list.unreachables().closed_by(point, Answered::Node);
    list.searched_at(point).or_else(closed).cloned()
}

/// The rule of the sanitizer that searches what passes at `point`, where the harness lets an answer there do
/// what `can` says and so takes a hold or a rewrite, if any (the module doc, A prompt and a result that the
/// sanitizer searches).
pub fn searched_by(asker: &Asker, point: Point, can: Can) -> Option<RuleName> {
    let searched = asker.in_force().searched_at(point).cloned();
    searched.filter(|_| can.hold || can.rewrite)
}

/// Whether the shim of a launch holds back the text of `input` by itself: a hook that nobody judged, since it does not read
/// or no launch has its session. This asks what the shim asks then (`cli/hook`). It holds what it reads at a point, in the
/// release `stated` by it, where Hive was tested with that one and a rule closes the point, or the sanitizer searches it and
/// there is a text to hold. Every other such text goes on, and of an input that was refused no frame of the spool says so.
pub fn holds_alone(
    asker: &Asker,
    adapter: &dyn Adapter,
    input: &[u8],
    stated: Option<&HarnessVersion>,
) -> bool {
    let Some((point, Some(_))) = adapter.hooked(input, stated) else {
        return false;
    };
    let can = adapter.declaration().points.get(&point);
    let is_searched = || {
        asker.in_force().searched_at(point).is_some()
            && unsearched(input, Unsearched::Nobody).is_some()
    };
    can.is_some_and(|can| closes(asker, point, *can)) || is_searched()
}

/// The permission modes of Claude Code in which it asks the person where a hook says so, by its public pages.
pub const ASKS: [&str; 4] = ["default", "plan", "acceptEdits", "auto"];

/// Makes a refusal of a call that `decided` holds for the person, where `input`, a hook of `harness`, names no
/// permission mode of [`ASKS`] (the module doc, A session in which nobody is asked).
pub fn refuses_what_nobody_is_asked(decided: &mut Decided, harness: &str, input: &[u8]) {
    #[derive(Deserialize)]
    struct Session {
        #[serde(default)]
        permission_mode: Option<String>,
    }
    let (Asked::Answered(answer) | Asked::Unreached { answer, .. }) = &mut decided.asked;
    let Go::Held { by, reason, .. } = &answer.go else {
        return;
    };
    let asks = || {
        let session = serde_json::from_slice::<Session>(input).ok()?;
        Some(ASKS.contains(&session.permission_mode?.as_str()))
    };
    if decided.ask.point != Point::ToolAboutToRun || harness != HARNESS || asks() == Some(true) {
        return;
    }
    for decision in &mut decided.decisions {
        // What the same rule made of the call or said of it stands beside that.
        let is_beside = matches!(
            decision.asked,
            record::Asked::Rewrite | record::Asked::AddContext
        );
        if decision.rule == *by && !is_beside {
            decision.asked = record::Asked::Deny;
        }
    }
    answer.go = Go::Refused {
        by: by.clone(),
        reason: format!(
            "{}. The person would be asked about it, and nobody is asked in this session, so Hive refuses it",
            reason.trim_end_matches('.')
        ),
    };
}

/// How often the list was asked of one call that starts workers or that a rule closes, or of one text that the
/// sanitizer searches, and gave no answer (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct AskedBefore(u32);

impl AskedBefore {
    /// One more.
    #[must_use]
    pub fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// The pause before the list is asked again for the first time. Each further one is twice as long.
const AGAIN_AFTER: Duration = Duration::from_millis(20);

/// The pause after which a hook is handed in again whose call the list left without an answer.
#[derive(Clone)]
pub struct Pause {
    /// How long it is ([`Due::asks_again`]).
    pub lasts: Duration,
    /// What ends it in a test in the place of the time.
    #[cfg(test)]
    pub by: Option<Pauses>,
}

/// What a test is told of each pause, and what ends it.
#[cfg(test)]
pub type Pauses = std::sync::Arc<dyn Fn(Duration) -> Deadline + Send + Sync>;

impl Pause {
    /// Its end, from now on.
    pub fn end(&self) -> Deadline {
        #[cfg(test)]
        if let Some(by) = &self.by {
            return by(self.lasts);
        }
        Deadline::after(self.lasts)
    }
}

/// When the answer of the rules to one ask is due (the module doc, The time of an answer).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Due {
    since: Since,
    shim: Duration,
    /// Whether the shim waits longer at this point than at most others, so that its line ends the bound. It is a
    /// thing of the point: a shim that says that it waits for less changes nothing of it.
    is_longer: bool,
}

/// What there is time for at an ask ([`Due::next`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    /// The list is asked.
    Asks,
    /// Nobody is asked, and the answer is what each rule declared for that ([`unasked`]).
    Declared,
    /// Nobody is asked, and nothing is decided or answered.
    Late,
}

impl Due {
    /// When the answer at `point`, which a rule closes where `is_closed`, to a hook of `harness` is
    /// due whose request came at `since`, for which the shim waits `longer` ([`shim_waits`]).
    pub fn of(
        since: Since,
        harness: &str,
        (point, longer): (Point, bool),
        is_closed: bool,
    ) -> Self {
        let shim = shim_waits(harness, (point, longer), is_closed);
        Self {
            since,
            shim,
            is_longer: shim > ANSWER_WAIT,
        }
    }

    /// The same for a shim that waits `most` at the most ([`waited_by_the_shim`]). A longer one changes nothing: each
    /// point has its own wait.
    pub fn within(self, most: Option<Duration>) -> Self {
        let shim = most.map_or(self.shim, |most| most.min(self.shim));
        Self { shim, ..self }
    }

    /// How long ago the request came at `now`, and nothing where the clock went back.
    pub fn gone(&self, now: Timestamp) -> Duration {
        now.since(self.since.at).map_or(Duration::ZERO, |gone| {
            Duration::from_millis(gone.as_millis())
        })
    }

    /// Where in its wait the shim must have an answer on its way: at two thirds of it. The last
    /// third is for the commit and the way back.
    fn line(&self) -> Duration {
        self.shim - self.shim / 3
    }

    /// What is left at `now` for the ask, and after it for the wait for the sync: of the bound of
    /// the request, or up to the line of a shim that waits longer than at most points.
    pub fn left(&self, now: Timestamp) -> Duration {
        let most = if self.is_longer {
            self.line()
        } else {
            self.since.most
        };
        most.saturating_sub(self.gone(now))
    }

    /// How long the list is waited for that is asked at `now`: for what is left, and `most` at the
    /// most. The writer stands still meanwhile, so no point gets more, however long its shim waits.
    ///
    /// The list is waited for in real time, also where a test moves the clock by hand. So a test gives a longer
    /// `most` than the daemon does, and has it whole up to the line of a shim that waits longer: that line ends
    /// the ask within a fraction of a second, and a busy machine may run the list later than that.
    pub fn asks_within(&self, now: Timestamp, most: Duration) -> Duration {
        let left = self.left(now);
        #[cfg(test)]
        if self.is_longer && !left.is_zero() && most > hive_rules::list::asker::ASK_MOST {
            return most;
        }
        left.min(most)
    }

    /// How long at `now` the files are read for that the router judges a worker by: for half of what is
    /// left, so that a disk that hangs takes the answer of no other rule away.
    pub fn reads_within(&self, now: Timestamp) -> Duration {
        self.left(now) / 2
    }

    /// The pause after which the list is asked again that gave no answer at `now`, as it gave none at `asks`
    /// asks before: half of what is left at the most, and `None` where that is too short for a pause.
    pub fn asks_again(&self, now: Timestamp, asks: AskedBefore) -> Option<Duration> {
        let half = self.left(now) / 2;
        let times = 1_u32.checked_shl(asks.0).unwrap_or(u32::MAX);
        (half >= AGAIN_AFTER).then(|| AGAIN_AFTER.saturating_mul(times).min(half))
    }

    /// Whether at `now` too little is left for the commit and the way back, so that no rule is
    /// asked and nothing is decided.
    pub fn is_late(&self, now: Timestamp) -> bool {
        self.gone(now) >= self.line()
    }

    /// Whether at `now` the shim has given up.
    pub fn is_over(&self, now: Timestamp) -> bool {
        self.gone(now) >= self.shim
    }

    /// What there is time for at `now`. `is_held` says that nothing goes on at the point which nobody judged,
    /// since a rule closes it or the sanitizer searches what passes: it is never answered there by what a rule
    /// declared for a list that is not reached, whatever the two lines say.
    pub fn next(&self, now: Timestamp, is_held: bool) -> Next {
        let nothing_left = self.left(now).is_zero();
        if self.is_late(now) || nothing_left && is_held {
            Next::Late
        } else if nothing_left {
            Next::Declared
        } else {
            Next::Asks
        }
    }
}

/// What is decided of `ask` where no time was left to ask the list of `asker`, at `now`: what each
/// rule at its point declared for a list that cannot be reached (the module doc, The time of an
/// answer).
pub fn unasked(asker: &Asker, ask: Ask, now: Timestamp) -> Decided {
    let can_refuse = ask.can.and(ask.point.most()).refuse;
    let asked = Asked::Unreached {
        why: Unreached::TooLong,
        answer: asker
            .unreachables()
            .answer(ask.point, Answered::Node, can_refuse),
    };
    Decided {
        decisions: decisions(ask.point, &asked),
        asked,
        ask,
        started: now,
        ended: now,
        by: None,
    }
}

/// Lets go the end of a turn or of a sub-agent that `decided` refuses since the list gave no answer,
/// where `input`, a hook of `harness`, says that an end was refused before (the module doc, The end
/// that is let go).
pub fn let_go(decided: &mut Decided, harness: &str, input: &[u8]) {
    let point = decided.ask.point;
    let Asked::Unreached { answer, .. } = &mut decided.asked else {
        return;
    };
    if !matches!(answer.go, Go::Refused { .. }) || !is_let_go(point, harness, input) {
        return;
    }
    *answer = Answer::go_on();
    for decision in &mut decided.decisions {
        decision.outcome = Outcome::Unable;
    }
}

/// Whether `input`, a hook of `harness` at `point`, is the end of a turn or of a sub-agent and says
/// that the agent works on since a hook refused an end before. Neither the daemon nor the shim then
/// refuses it for a rule that gave no answer.
pub fn is_let_go(point: Point, harness: &str, input: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct End {
        #[serde(default)]
        stop_hook_active: bool,
    }
    matches!(point, Point::AgentSaysDone | Point::WorkerStopped)
        && harness == HARNESS
        && serde_json::from_slice::<End>(input).is_ok_and(|end| end.stop_hook_active)
}

/// What the list in force answered to an input.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ruled {
    /// The answer, or the one of a list where no rule matches.
    pub answer: Answer,
    /// Whether the log holds a decision of a rule on the input.
    pub decides: bool,
}

impl Ruled {
    /// Whether the answer holds back what passes: a rule refused it, or holds it for the person.
    pub fn holds_back(&self) -> bool {
        !matches!(self.answer.go, Go::On)
    }

    /// Whether the answer waits for the sync of its decision (the module doc of `hub.rs`, The
    /// rules): a rule decided, and what passes goes on.
    pub fn waits_for_the_sync(&self) -> bool {
        self.decides && !self.holds_back()
    }
}

/// The answers of the list to the inputs that the hub took of late, by their stamps (the module
/// doc).
#[derive(Default, Debug)]
pub struct Answers(VecDeque<(Stamp, Ruled)>);

impl Answers {
    /// The answer to the input of `stamp`, or `None` where the record holds none.
    pub fn of(&self, stamp: &Stamp) -> Option<Ruled> {
        self.0
            .iter()
            .rev()
            .find(|(of, _)| of == stamp)
            .map(|(_, ruled)| ruled.clone())
    }

    /// The input of `stamp` was answered with `ruled`.
    pub fn keep(&mut self, stamp: Stamp, ruled: Ruled) {
        if self.0.len() >= MOST {
            self.0.pop_front();
        }
        self.0.push_back((stamp, ruled));
    }

    /// The input of `stamp` was not kept, so it was answered with nothing.
    pub fn not_kept(&mut self, stamp: &Stamp) {
        self.0.retain(|(of, _)| of != stamp);
    }
}

/// An ask that the list did not answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotReached {
    /// The rule that was asked last, which held the ask up, or `None` where none was asked.
    rule: Option<RuleName>,
    why: Unreached,
    point: Point,
    then: Then,
    /// How long before the last ask gave no answer the request came, and how often the list was asked by then, where
    /// that is known.
    after: Option<(Duration, AskedBefore)>,
}

/// What became of what passed a point at which no rule answered.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Then {
    /// No rule closes the point, so it went on.
    WentOn,
    /// The daemon refused it for this rule, which fails closed.
    Refused(RuleName),
    /// The daemon answered nothing, so the shim refuses it for this rule, which fails closed.
    LeftToTheShim(RuleName),
    /// The daemon answered nothing, so the shim gives nothing on of the text that this rule searches.
    HeldBackByTheShim(RuleName),
    /// This rule of the sanitizer said by itself what it knew of the text before the ask.
    HeardAfterAll(RuleName),
    /// The session is of no launch, so the shim does what it does for this rule without a daemon.
    OfNoLaunch(RuleName),
    /// This rule fails closed, and an end was refused before this one, so it is let go ([`let_go`]).
    LetGo(RuleName),
    /// The person is asked about the call, since events of the log are lost (`placing/lost.rs`).
    AskedAbout,
    /// So they would be, and the harness asks nobody, so the daemon refused it.
    NobodyToAsk,
}

impl NotReached {
    /// What `decided` says of the ask, whose last rule was `rule`, or `None` where the list
    /// answered.
    pub fn of(decided: &Decided, rule: Option<RuleName>) -> Option<Self> {
        let Asked::Unreached { why, answer } = &decided.asked else {
            return None;
        };
        let did = |outcome: Outcome| {
            let mut said = decided.decisions.iter();
            let did = said.find(|decision| decision.outcome == outcome)?;
            Some(did.rule.clone())
        };
        let is_the_question = |by: &RuleName| {
            let mut said = decided.decisions.iter();
            by.as_str() == NAME
                && said.any(|said| said.rule == *by && said.outcome == Outcome::Applied)
        };
        Some(Self {
            rule,
            why: *why,
            point: decided.ask.point,
            then: match &answer.go {
                // The step after the list asks in the name of the router, which no list without an answer does.
                Go::Held { by, .. } if is_the_question(by) => Then::AskedAbout,
                Go::Refused { by, .. } if is_the_question(by) => Then::NobodyToAsk,
                Go::Refused { by, .. } => Then::Refused(by.clone()),
                // Of a list that gave no answer, only a rule whose end is let go has such a decision, and only one of
                // the sanitizer was applied.
                _ => (did(Outcome::Unable).map(Then::LetGo))
                    .or_else(|| did(Outcome::Applied).map(Then::HeardAfterAll))
                    .unwrap_or(Then::WentOn),
            },
            after: None,
        })
    }

    /// Has the line say that the request came `gone` before, and that the list was asked `asks` times.
    pub fn after(&mut self, gone: Duration, asks: AskedBefore) {
        self.after = Some((gone, asks));
    }

    /// An ask at `point` that came too late for the list, and to which nothing was answered. The
    /// rule that closes the point is `closed`, and `is_let_go` says whether the shim lets the end
    /// go all the same ([`is_let_go`]).
    pub fn too_late(point: Point, closed: Option<RuleName>, is_let_go: bool) -> Self {
        Self {
            rule: None,
            why: Unreached::TooLong,
            point,
            then: match closed {
                None => Then::WentOn,
                Some(rule) if is_let_go => Then::LetGo(rule),
                Some(rule) => Then::LeftToTheShim(rule),
            },
            after: None,
        }
    }

    /// The same of a text that the rule `searches` would have searched (the module doc, A prompt and a result
    /// that the sanitizer searches).
    pub fn unsearched(point: Point, searches: RuleName) -> Self {
        Self {
            then: Then::HeldBackByTheShim(searches),
            ..Self::too_late(point, None, false)
        }
    }

    /// An ask at `point` of a session that no launch has, about which its shim does what it does for `rule` without a
    /// daemon (the module doc, A session that no launch has).
    pub fn of_no_launch(point: Point, rule: RuleName) -> Self {
        Self {
            then: Then::OfNoLaunch(rule),
            ..Self::too_late(point, None, false)
        }
    }

    /// The point of the ask.
    pub fn point(&self) -> Point {
        self.point
    }

    /// What became of what passed the point.
    pub fn went(&self) -> Went {
        match self.then {
            Then::WentOn | Then::LetGo(_) | Then::AskedAbout => Went::On,
            Then::Refused(_)
            | Then::LeftToTheShim(_)
            | Then::HeldBackByTheShim(_)
            | Then::HeardAfterAll(_)
            | Then::OfNoLaunch(_)
            | Then::NobodyToAsk => Went::Refused,
        }
    }

    /// Whether nobody judged it, since no launch has its session: the rule that it names is the one of a release that
    /// Hive was tested with, and the shim knows its own ([`holds_alone`]).
    fn is_of_no_launch(&self) -> bool {
        matches!(self.then, Then::OfNoLaunch(_))
    }

    /// The line that says it.
    fn line(&self) -> String {
        let point = points::name(self.point);
        let who = self.rule.as_ref().map_or_else(
            || "the list of rules".to_owned(),
            |rule| format!("the rule {rule}"),
        );
        let what = match self.why {
            Unreached::Panicked => "panicked",
            Unreached::TooLong => "gave no answer in time",
            Unreached::Busy => "has not come back from an ask before this one",
            Unreached::Gone => "has no thread that asks it",
        };
        let then = match &self.then {
            Then::WentOn => "what passed went on, asked of no rule".to_owned(),
            Then::Refused(rule) => {
                format!("the rule {rule}, which fails closed, refused the point")
            }
            Then::LeftToTheShim(rule) => {
                format!("its hook refuses the point for the rule {rule}, which fails closed")
            }
            Then::HeldBackByTheShim(rule) => {
                format!("its hook gives nothing on of the text that the rule {rule} searches")
            }
            Then::HeardAfterAll(rule) => {
                format!("the rule {rule} alone said what it knew of the text before")
            }
            Then::OfNoLaunch(rule) => {
                return format!(
                    "hive daemon: a hook of a launch names a session at {point} that no launch of this home has, as \
                     after a `/clear`, so it holds back what passes, for the rule {rule}, until the person starts \
                     another session"
                );
            }
            Then::LetGo(rule) => format!(
                "the end is let go without the rule {rule}, which fails closed, since an end was refused before"
            ),
            Then::AskedAbout => {
                "the person is asked about the worker, since events of the log are lost".to_owned()
            }
            Then::NobodyToAsk => {
                "the worker is refused, since events of the log are lost and nobody is asked in its session".to_owned()
            }
        };
        // Whether the time went by in the queue or in the asks tells a busy machine from a rule that hangs.
        let after = self.after.map_or_else(String::new, |(gone, asks)| {
            let gone = gone.as_millis();
            format!(
                " (ms since its hook came: {gone}, asks of the list: {})",
                asks.0
            )
        });
        format!("hive daemon: {who} {what} at {point}, so {then}{after}")
    }
}

/// When each rule was last said not to be reached (the module doc).
#[derive(Default, Debug)]
pub struct Unasked {
    /// By the rule, or `None` for the list, and by what became of the ask: an end that is let go
    /// often comes soon after the one that was refused.
    rules: BTreeMap<(Option<RuleName>, Then), Timestamp>,
    /// When a hook was last said to be refused by a full queue.
    refused: Option<Timestamp>,
}

/// Whether `last` is less than [`SAID_EVERY_MS`] before `now`.
fn is_soon(last: Timestamp, now: Timestamp) -> bool {
    now.since(last)
        .is_some_and(|since| since.as_millis() < SAID_EVERY_MS)
}

impl Unasked {
    /// The line that says `not` at `now`, or `None` where one said the same of the same rule less
    /// than [`SAID_EVERY_MS`] before.
    pub fn line(&mut self, not: &NotReached, now: Timestamp) -> Option<String> {
        let said = (not.rule.clone(), not.then.clone());
        if (self.rules.get(&said)).is_some_and(|last| is_soon(*last, now)) {
            return None;
        }
        self.rules.insert(said, now);
        Some(not.line())
    }

    /// The line that says at `now` that the full queue of the writer refused a posted hook, or
    /// `None` where one said it less than [`SAID_EVERY_MS`] before.
    pub fn refused(&mut self, now: Timestamp) -> Option<String> {
        if self.refused.is_some_and(|last| is_soon(last, now)) {
            return None;
        }
        self.refused = Some(now);
        Some(
            "hive daemon: the writer of the log has too many jobs waiting, so hooks are refused and no rule is asked of them: what passes goes on, but where a rule closes its point, and there the hook refuses it"
                .to_owned(),
        )
    }
}

/// The version that the frame of a hook of the spool keeps, or `None` where it keeps none that
/// reads.
pub fn stated_in(note: &Note) -> Option<HarnessVersion> {
    HarnessVersion::from_reported(note.stated.as_deref()?).ok()
}

/// What the daemon knows of the sessions that this home launched.
pub trait Launches: Send + Sync {
    /// Whether this home may hold a session that it launched, for which [`Launches::version`] is asked: false
    /// only where it holds none. It is asked at each hook that is posted, so it takes no lock.
    fn any(&self) -> bool {
        true
    }

    /// The version of the harness with which this home launched the session that the harness
    /// `harness` names `session` now, or `None` where it launched no such session. It is asked before the
    /// hub is, and on the thread of the keeper, so it answers from memory. The word of a session is no source of
    /// it.
    fn version(&self, harness: &str, session: &str) -> Option<HarnessVersion>;

    /// The same of a session that may have ended since, as far as the daemon still knows it: a hook
    /// of the spool may come long after its session. A hook that is posted is of a session that
    /// goes on, and one that ended and goes on again was taken up by hand, so it is not asked for
    /// this.
    fn launched_once(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        self.version(harness, session)
    }

    /// The run, the agent and the session of the session that the harness `harness` names
    /// `session`, where this home launched it and the daemon still knows that beside the log. It is
    /// asked as [`Launches::version`] is, and a session is the same whoever goes on with it, so it
    /// is told of a session of the spool too. `None` where the daemon knows it by the log alone.
    fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        let _ = (harness, session);
        None
    }

    /// Hive's ids of the sessions that this home launched, that the daemon holds now and of which something may run:
    /// each from before its harness starts until its keeper found that nothing of it runs any more. So one whose stop
    /// is recorded and not done yet is among them, and so is one whose keeper alone is gone. `None` where that is not
    /// known, and the log alone says which have no end.
    fn held(&self) -> Option<BTreeSet<SessionId>> {
        None
    }

    /// Those that the daemon holds, with each that ended by itself and that it did not let go yet: it does so at its next
    /// start. It is answered from memory, whatever the files of the home say, and is `None` where [`Launches::held`] is.
    fn holds(&self) -> Option<BTreeSet<SessionId>> {
        self.held()
    }

    /// The sessions of this home whose launch is under way, each with how far it is: until its keeper wrote which
    /// process its harness is, or the log holds that it did not begin (`Launched::beginning`). None where that is not
    /// known.
    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        BTreeMap::new()
    }

    /// Those of `sessions` that the part holds and whose harness runs, each with the process that it is
    /// ([`Versions::runs`](super::launched::part::Versions::runs)). It asks the system, so the hub is asked for
    /// nothing meanwhile.
    fn runs(&self, sessions: &BTreeSet<SessionId>) -> BTreeMap<SessionId, Record> {
        let _ = sessions;
        BTreeMap::new()
    }

    /// Whether the folder is there in which the home keeps them. A home that launched nothing has none, and where
    /// one is away that was there, [`Launches::held`] lacks what stood in it.
    fn are_kept(&self) -> bool {
        true
    }

    /// Those of `sessions` whose folder is there and keeps nothing of them any more: not the record, no reach of a keeper
    /// and no record of a tree. The part takes these away as it lets go of a session that ended, and it leaves the
    /// folder. So nobody knows it of a session whose folder is away, or where nobody looks. The folder in which the home
    /// keeps them is listed once for all of `sessions`.
    fn nothing_kept_of(&self, sessions: &BTreeSet<SessionId>) -> BTreeSet<SessionId> {
        let _ = sessions;
        BTreeSet::new()
    }
}

/// The sessions that this home launched, as the daemon knows them now: the hub, and who reads the input of a hook
/// before the hub is asked (`through.rs`), ask the same one, also where the part that holds the sessions came to run
/// since.
#[derive(Clone, Default)]
pub struct LaunchesNow(Arc<RwLock<Option<Arc<dyn Launches>>>>);

impl LaunchesNow {
    /// Those that `launches` knows, or none where nobody was asked for any.
    pub fn of(launches: Option<Arc<dyn Launches>>) -> Self {
        Self(Arc::new(RwLock::new(launches)))
    }

    /// Knows those of `launches` from now on.
    pub fn becomes(&self, launches: Arc<dyn Launches>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Some(launches);
    }

    /// What is known now.
    pub fn now(&self) -> Option<Arc<dyn Launches>> {
        let known = self.0.read();
        known.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The session that the input of a hook names.
#[derive(Deserialize)]
struct Named {
    session_id: String,
}

/// The version with which this home launched the session that `body` names, an input of a hook of
/// `harness`, as `launches` knows it (the module doc). `None` for any other session, and where the
/// hub knows no launches. Of a hook of the spool, whose frame states `framed`, it is `None` too
/// unless the frame states that version.
pub fn known(
    harness: &str,
    body: &[u8],
    framed: Option<&Option<HarnessVersion>>,
    launches: Option<&dyn Launches>,
) -> Option<HarnessVersion> {
    let launches = launches?;
    // The input is not read once more for a home that holds no session that it launched.
    if framed.is_none() && !launches.any() {
        return None;
    }
    let named: Named = serde_json::from_slice(body).ok()?;
    launched_with(harness, &named.session_id, framed, launches)
}

/// [`known`], of the session that the harness names `session`.
pub fn launched_with(
    harness: &str,
    session: &str,
    framed: Option<&Option<HarnessVersion>>,
    launches: &dyn Launches,
) -> Option<HarnessVersion> {
    match framed {
        None => launches.version(harness, session),
        Some(framed) => launches
            .launched_once(harness, session)
            .filter(|launched| framed.as_ref() == Some(launched)),
    }
}

/// What the shim did of a hook of the spool, which no daemon answered in time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shim {
    /// The rule by which it refused what passes, as the frame names it. `None` where no rule closed
    /// the point, and where the name is no name of a rule, which no table of the rules holds: the
    /// harness went on.
    pub closed: Option<RuleName>,
    /// The rule that closed the point where the shim let the end of a turn go all the same, since
    /// the harness had been refused it before.
    pub let_go: Option<RuleName>,
    /// How long it waited for the daemon, or no time where the frame says none, as one of an older
    /// shim.
    pub waited: time::Duration,
}

impl Shim {
    /// What the frame `note` says.
    pub fn of(note: &Note) -> Self {
        let named = |rule: &Option<String>| rule.as_deref().and_then(|rule| rule.parse().ok());
        Self {
            closed: named(&note.closed),
            let_go: named(&note.let_go),
            waited: note.waited.unwrap_or(time::Duration::ZERO),
        }
    }
}

/// What the job of a hook of the spool records of its shim.
#[derive(Default, Debug)]
pub struct ByTheShim {
    /// The decisions, in the order of the log: those of a late daemon that are taken back, and then
    /// the refusal of the shim. A read that finds one taken back finds the refusal behind it.
    pub events: Vec<Event>,
    /// The refusal of the shim, by its time and id, where it refused what passed.
    pub refusal: Option<(Timestamp, EventId)>,
    /// The secrets that a daemon caught in the input by a decision which the log holds.
    pub caught: Vec<SecretRef>,
}

/// What became of the text of a hook, a prompt or a result: the one place that says it, for whoever records what stood
/// in it.
///
/// The shim says it of a hook that it kept, since the harness got no answer of a daemon to one: it names the rule by
/// which it `closed` a point only where it refused or held what passed there, whoever's rule that is, and whether this
/// home still knows the session or not. Of every other the answer does that goes out: a prompt that is refused or held
/// is not sent, and in the place of a result goes on what the rule of the sanitizer wrote. Where no rule answered,
/// `not_reached` says what the shim does then. Of a hook that nobody judged `is_held` says it ([`holds_alone`]).
pub fn became(
    (answer, not_reached, is_held): (&Answer, Option<&NotReached>, bool),
    shim: Option<&Shim>,
) -> Became {
    let is_kept_back = match shim {
        Some(shim) => shim.closed.is_some(),
        None => {
            let is_written_over = answer.rewritten.is_some()
                && (answer.matched.iter())
                    .any(|matched| matched.rule.as_str() == RESULT && matched.done == Did::Applied);
            is_held
                || is_written_over
                || matches!(answer.go, Go::Refused { .. } | Go::Held { .. })
                || not_reached
                    .is_some_and(|not| not.went() == Went::Refused && !not.is_of_no_launch())
        }
    };
    if is_kept_back {
        Became::KeptBack
    } else {
        Became::WentOn
    }
}

/// What is recorded of the input `ask` with `stamp`, which `shim` answered: the refusal of the rule
/// that closed the point, and each decision of a daemon on that input that did not come about, as
/// one that the answer went on without. So is the refusal of the rule that closed the end of a turn
/// which the shim let go. The shim keeps a hook in the spool only where it handed no
/// answer of a daemon to the harness.
///
/// The ids of the decisions of a daemon derive from the stamp, so each is looked up by its id in
/// the log that `reader` reads, whichever daemon made it and whenever. A second hook of the same
/// firing has a stamp of its own. Where both hooks were asked of the rules, and the answer to the
/// second reached the harness while the first went into the spool, the decision on the first is
/// taken back, though what it asked for came about through the second. No launch of Hive gives a
/// harness two such hooks.
///
/// # Errors
///
/// Where a read of the log fails, or a decision makes no event.
pub fn by_the_shim(
    ask: Ask,
    shim: Shim,
    stamp: Stamp,
    observed: &[Event],
    reader: &dyn Reader,
) -> Result<ByTheShim, StoreError> {
    let waited = shim.waited;
    let mut refusal = None;
    let mut own = Vec::new();
    let is_let_go = shim.closed.is_none();
    if let Some(rule) = shim.closed.or(shim.let_go) {
        let mut decided = way_back::by_the_shim(ask, rule, waited);
        if is_let_go {
            for decision in &mut decided.decisions {
                decision.outcome = Outcome::Unable;
            }
        }
        let ids = RuleEntropy::of_the_shim(stamp.seed);
        own = way_back::events(&decided, observed, &StampClock(stamp.at), &ids)
            .map_err(StoreError::new)?;
        if !is_let_go && matches!(decided.asked.answer().go, Go::Refused { .. }) {
            refusal = own.first().map(|event| (event.at, event.id));
        }
    }
    let (mut events, mut caught) = (Vec::new(), Vec::new());
    let ids = RuleEntropy::of(stamp.seed);
    while let Some(made) = drawn(stamp.at, &ids, reader)? {
        let ReadEvent::Read(made) = &made.event else {
            continue;
        };
        let decision = match &made.data {
            Data::RuleDecided(decision) => decision,
            Data::SecretCaught(one) => {
                caught.push(one.secret.clone());
                continue;
            }
            _ => continue,
        };
        // The same rule may have asked for something else, as the router for a rewrite of a call that its shim
        // then refused.
        let stands = own.iter().any(|event| match &event.data {
            Data::RuleDecided(own) => (&own.rule, &own.asked) == (&decision.rule, &decision.asked),
            _ => false,
        });
        if decision.done != Done::Unable && !stands {
            events.push(taken_back(made, decision, waited)?);
        }
    }
    events.extend(own);
    Ok(ByTheShim {
        events,
        refusal,
        caught,
    })
}

/// The event that takes back `decision`, which the event `made` holds: the same decision as one of
/// the shim, which `waited` so long, that the answer went on without.
fn taken_back(
    made: &Event,
    decision: &rule::Decided,
    waited: time::Duration,
) -> Result<Event, StoreError> {
    let id = draw(&StampClock(made.at), &taking_back(made.id)).map_err(StoreError::new)?;
    let decided = rule::Decided {
        done: Done::Unable,
        took: waited,
        ..decision.clone()
    };
    Event::new(EventFields {
        id: id.id(EventId::new),
        at: made.at,
        node: made.node,
        source: Source::Hive,
        run: made.run,
        agent: made.agent,
        session: made.session,
        turn: made.turn,
        actor: None,
        data: Data::RuleDecided(decided.made_by_the_shim()),
    })
    .map_err(StoreError::new)
}

/// Where the log that `reader` reads takes the decision of the event `made` back, or `None` where it
/// stands as it was written: one look by the id, which derives from the id of the decision.
///
/// # Errors
///
/// Where the read fails.
pub fn taken_back_at(made: &Event, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
    let held = drawn(made.at, &taking_back(made.id), reader)?;
    Ok(held.map(|held| held.position))
}

/// The source of the id of the event that takes the decision `made` back.
fn taking_back(made: EventId) -> RuleEntropy {
    RuleEntropy::of_the_shim(*made.as_bytes())
}

/// The event of the log that `reader` reads whose id is the next draw of `ids` at the time `at`.
fn drawn(
    at: Timestamp,
    ids: &RuleEntropy,
    reader: &dyn Reader,
) -> Result<Option<Stored>, StoreError> {
    let id = draw(&StampClock(at), ids).map_err(StoreError::new)?;
    reader.get(id.uuid())
}

/// Whether the cache guard may read the cache of the session of `ask` (the module doc).
pub fn reads_the_cache(ask: &Ask) -> bool {
    matches!(
        ask.subject,
        Subject::Prompt {
            typed: Typed::Nobody,
            ..
        }
    )
}

/// The cache of the session of `ask` at its time as `followers` hold it, or `None` where they know
/// nothing of it (the module doc).
pub fn cache_now(followers: &Followers, ask: &Ask) -> Option<CacheNow> {
    let session = ask.session?;
    let cost = followers.get::<Cost>()?;
    let cache = cost.cache(session, ask.at)?;
    let context = cost.context(session, &|_| None)?;
    Some(CacheNow {
        warm: cache.warm,
        context: context.tokens.get(),
    })
}

#[cfg(test)]
mod tests {
    use hive_rules::contract::{Action, Matched, Verdict};
    use hive_rules::list::record::Decision;
    use hive_rules::sanitizer::rules::PROMPT;

    use super::*;

    fn stamp(n: u8) -> Stamp {
        Stamp {
            at: at(0),
            seed: [n; 16],
        }
    }

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000 + ms).expect("a time")
    }

    fn name(text: &str) -> RuleName {
        text.parse().expect("a name of a rule")
    }

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Launches of one session, which count how often they are asked for its version.
    struct Counted {
        any: bool,
        times: std::sync::atomic::AtomicUsize,
    }

    impl Launches for Counted {
        fn any(&self) -> bool {
            self.any
        }

        fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            self.times.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            HarnessVersion::from_reported("2.1.4").ok()
        }
    }

    /// What became of a text is what the answer says that goes out, and of a hook that its shim kept what the shim did,
    /// whatever a daemon would have said.
    #[test]
    fn what_became_of_a_text_is_said_by_the_answer_or_by_the_shim() {
        let text = || serde_json::value::to_raw_value("words").expect("JSON");
        let stopped = |go: Go| Answer {
            go,
            ..Answer::go_on()
        };
        let (by, reason) = (name("a-rule"), String::new());
        let refused = stopped(Go::Refused {
            by: by.clone(),
            reason: reason.clone(),
        });
        let held = stopped(Go::Held {
            by,
            reason,
            item: None,
        });
        let written_by = |rule: &str, done: Did| Answer {
            rewritten: Some(text()),
            matched: vec![Matched {
                rule: name(rule),
                verdict: Verdict::Act(Action::Rewrite { with: text() }),
                done,
            }],
            ..Answer::go_on()
        };
        let (on, kept) = (Became::WentOn, Became::KeptBack);
        for (answer, is) in [
            (Answer::go_on(), on),
            (refused, kept),
            (held, kept),
            (written_by(RESULT, Did::Applied), kept),
            // Another rule than that of the sanitizer writes for its own reasons, and may leave a value.
            (written_by("a-rule", Did::Applied), on),
            (written_by(RESULT, Did::Unable), on),
        ] {
            assert_eq!(became((&answer, None, false), None), is, "{answer:?}");
            let let_go = Shim::of(&Note::default());
            assert_eq!(became((&answer, None, false), Some(&let_go)), on);
        }
        let (go_on, point) = (Answer::go_on(), Point::PromptSubmitted);
        for (not_reached, is) in [
            (NotReached::too_late(point, None, false), on),
            (NotReached::too_late(point, Some(name("closes")), true), on),
            (
                NotReached::too_late(point, Some(name("closes")), false),
                kept,
            ),
            (NotReached::unsearched(point, name(PROMPT)), kept),
            (NotReached::of_no_launch(point, name(PROMPT)), on),
        ] {
            let answered = (&go_on, Some(&not_reached), false);
            assert_eq!(became(answered, None), is, "{not_reached:?}");
        }
        // What nobody judged is held where its shim holds it by itself, and by nothing else.
        let of_no_launch = NotReached::of_no_launch(point, name(PROMPT));
        for not_reached in [None, Some(&of_no_launch)] {
            assert_eq!(became((&go_on, not_reached, true), None), kept);
            assert_eq!(became((&go_on, not_reached, false), None), on);
        }
        for (closed, is) in [
            (None, on),
            (Some(PROMPT), kept),
            (Some(RESULT), kept),
            // A rule of the person that closes the point, which the shim names where it refused by it.
            (Some("closes"), kept),
        ] {
            let shim = Shim {
                closed: closed.map(name),
                ..Shim::of(&Note::default())
            };
            let answered = (&go_on, None, false);
            assert_eq!(became(answered, Some(&shim)), is, "{closed:?}");
        }
    }

    /// A posted hook of a home that holds no session that it launched is known for none without a look
    /// at its input. One of the spool may be of a session that ended since, so it is looked at.
    #[test]
    fn a_home_that_holds_no_launched_session_is_not_asked_for_one() {
        let version = HarnessVersion::from_reported("2.1.4").ok();
        let body = br#"{"session_id":"one"}"#;
        for (any, framed, asked) in [
            (true, None, 1),
            (false, None, 0),
            (false, Some(&version), 1),
        ] {
            let launches = Counted {
                any,
                times: std::sync::atomic::AtomicUsize::new(0),
            };
            let known = known("claude-code", body, framed, Some(&launches));
            assert_eq!(known, version.clone().filter(|_| asked == 1));
            assert_eq!(launches.times.into_inner(), asked);
        }
    }

    /// Launches of one session that the part let go since.
    struct LetGo;

    impl Launches for LetGo {
        fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            None
        }

        fn launched_once(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            HarnessVersion::from_reported("2.1.4").ok()
        }
    }

    /// A session that Hive launched and let go, and that goes on, was taken up by the person by hand: a
    /// hook that it posts is not known for one of a launched session, so no rule acts in it as in one. A
    /// hook of it in the spool may be of the time before, and is known where its frame says so.
    #[test]
    fn a_session_taken_up_by_hand_is_not_known_for_a_launched_one() {
        let version = HarnessVersion::from_reported("2.1.4").ok();
        let of = |framed| {
            known(
                "claude-code",
                br#"{"session_id":"one"}"#,
                framed,
                Some(&LetGo),
            )
        };
        assert_eq!(of(None), None, "a posted hook");
        assert_eq!(of(Some(&version)), version, "a hook of the spool");
        assert_eq!(
            of(Some(&None)),
            None,
            "a hook whose frame states no version"
        );
    }

    /// The shim waits at each point for which its hook asks the rules as long as is said here.
    #[test]
    fn the_wait_of_the_shim_is_the_one_of_its_point() {
        use hive_claude::hooks::point::HookPoint;

        let shim = crate::cli::hook::Around::here(HARNESS, &[]);
        let clock = hive_core::clock::SimulatedClock::new(at(0));
        let mut asked = 0;
        for named in HookPoint::READ {
            let Some(point) = named.rule_point() else {
                continue;
            };
            asked += 1;
            let shim = crate::cli::hook::Around {
                made: None,
                ..shim.clone()
            };
            let input = format!(r#"{{"hook_event_name":"{}"}}"#, named.name());
            for harness in [HARNESS, "another"] {
                let wait = shim.wait_for(harness, input.as_bytes(), &clock);
                assert_eq!(
                    shim_waits(harness, (point, false), false),
                    wait,
                    "{harness} at {}",
                    named.name()
                );
                assert_eq!(
                    shim_waits(harness, (point, false), true),
                    wait.max(CLOSED_WAIT),
                    "{harness} at {}, closed",
                    named.name()
                );
            }
        }
        assert!(asked > 2, "points that ask: {asked}");
        // The hook of a launch waits longer before a call that starts workers, and before no other call.
        let launch = crate::cli::hook::Around {
            made: None,
            stated: HarnessVersion::from_reported("2.1.0").ok(),
            ..shim.clone()
        };
        for (tool, of_workers) in [("Agent", true), ("Workflow", true), ("Bash", false)] {
            let input = format!(r#"{{"hook_event_name":"PreToolUse","tool_name":"{tool}"}}"#);
            for harness in [HARNESS, "another"] {
                let wait = launch.wait_for(harness, input.as_bytes(), &clock);
                let of = (Point::ToolAboutToRun, of_workers);
                assert_eq!(shim_waits(harness, of, false), wait, "{harness}: {tool}");
            }
        }
        // And at a prompt and a result that a rule of the sanitizer searches.
        for point in [Point::PromptSubmitted, Point::ToolResultBack] {
            for harness in [HARNESS, "another"] {
                let wait = launch.searched_for(harness, &clock);
                assert_eq!(shim_waits(harness, (point, true), false), wait, "{harness}");
            }
        }
    }

    #[test]
    fn an_answer_is_due_by_the_moment_at_which_its_request_came() {
        let since = Since {
            at: at(0),
            most: ms(10),
        };
        let call = Due::of(since, HARNESS, (Point::ToolAboutToRun, false), false);
        let closed = Due::of(since, HARNESS, (Point::ToolAboutToRun, false), true);
        let workers = Due::of(since, HARNESS, (Point::ToolAboutToRun, true), false);
        let end = Due::of(since, HARNESS, (Point::AgentSaysDone, false), false);
        let started_late = workers.within(Some(ms(90)));
        // The least that a shim says, and one that waits for nothing.
        let least = workers.within(Some(ANSWER_WAIT));
        let hardly = workers.within(Some(Duration::ZERO));
        assert_eq!(workers.within(Some(ms(60_000))), workers);
        assert_eq!(workers.within(None), workers);
        let shim = CLOSED_WAIT.as_millis();
        // The last whole millisecond before two thirds of the wait are gone.
        let line = shim * 2 / 3;
        let after = |ms: u128| i64::try_from(ms).expect("a time");
        for (due, now, left, late, over) in [
            (call, -5, 10, false, false),
            (call, 0, 10, false, false),
            (call, 4, 6, false, false),
            (call, 10, 0, false, false),
            (call, 19, 0, false, false),
            (call, 20, 0, true, false),
            (call, 29, 0, true, false),
            (call, 30, 0, true, true),
            (closed, 0, line, false, false),
            (closed, 30, line - 30, false, false),
            (closed, after(line), 0, false, false),
            (closed, after(line + 1), 0, true, false),
            (closed, after(shim), 0, true, true),
            (workers, 30, 636, false, false),
            (workers, 667, 0, true, false),
            (started_late, 30, 30, false, false),
            (started_late, 61, 0, true, false),
            (started_late, 90, 0, true, true),
            (least, 0, 20, false, false),
            (least, 10, 10, false, false),
            (least, 19, 1, false, false),
            (least, 20, 0, true, false),
            (least, 30, 0, true, true),
            (hardly, 0, 0, true, true),
            (end, 30, 636, false, false),
            (end, 667, 0, true, false),
            (end, 1_000, 0, true, true),
        ] {
            let now = at(now);
            assert_eq!(due.left(now).as_millis(), left, "{due:?} at {now:?}");
            assert_eq!(due.is_late(now), late, "{due:?} at {now:?}");
            assert_eq!(due.is_over(now), over, "{due:?} at {now:?}");
        }
        // The files are read for half of what is left, and the rules have the rest.
        assert_eq!(workers.reads_within(at(30)).as_millis(), 318);
        assert_eq!(workers.reads_within(at(667)), Duration::ZERO);
        assert_eq!(call.reads_within(at(4)), ms(3));
        assert_eq!(started_late.reads_within(at(30)), ms(15));
    }

    /// Whatever a shim says of its wait, and however old its request is: at a point that a rule closes, and where
    /// the sanitizer searches what passes, nobody is answered by what the rules declared for a list that is not
    /// reached. There the list is asked, or it is too late. Where the shim waits longer, its line ends the bound
    /// to the millisecond, so nothing lies between the two.
    #[test]
    fn nothing_goes_on_unasked_where_it_is_held_whatever_the_shim_says() {
        let since = Since {
            at: at(0),
            most: ms(10),
        };
        let most = WAITED_ANSWER_WAIT.max(CLOSED_WAIT).as_millis() + 5;
        let most = u64::try_from(most).expect("a wait");
        let held = [
            (Point::ToolAboutToRun, false, true),
            (Point::ToolAboutToRun, true, true),
            (Point::PromptSubmitted, true, false),
            (Point::ToolResultBack, true, false),
            (Point::AgentSaysDone, false, true),
        ];
        for says in 0..=most {
            for (point, longer, is_closed) in held {
                let due = Due::of(since, HARNESS, (point, longer), is_closed);
                let due = due.within(Some(ms(says)));
                for gone in 0..=most {
                    let now = at(i64::try_from(gone).expect("a time"));
                    let said = (point, says, gone);
                    let is_late = due.is_late(now);
                    assert_eq!(due.left(now).is_zero(), is_late, "{said:?}");
                    let next = if is_late { Next::Late } else { Next::Asks };
                    assert_eq!(due.next(now, true), next, "{said:?}");
                }
            }
        }
        // At any other point what is left ends first, and the rules declared what becomes of it.
        let open = Due::of(since, HARNESS, (Point::ToolAboutToRun, false), false);
        for (gone, next, held) in [
            (9, Next::Asks, Next::Asks),
            (10, Next::Declared, Next::Late),
            (19, Next::Declared, Next::Late),
            (20, Next::Late, Next::Late),
        ] {
            let both = (open.next(at(gone), false), open.next(at(gone), true));
            assert_eq!(both, (next, held), "{gone}");
        }
    }

    /// The list is asked again as long as the time of the hook has room for a pause, which grows, and each time
    /// some of the time is left after it.
    #[test]
    fn the_list_is_asked_again_after_pauses_that_leave_time_for_the_last_ask() {
        let since = Since {
            at: at(0),
            most: ms(10),
        };
        let workers = Due::of(since, HARNESS, (Point::ToolAboutToRun, true), false);
        let (mut now, mut before, mut pauses) = (0, AskedBefore::default(), Vec::new());
        while let Some(pause) = workers.asks_again(at(now), before) {
            pauses.push(pause.as_millis());
            now += i64::try_from(pause.as_millis()).expect("a pause");
            before = before.next();
        }
        assert_eq!(pauses, [20, 40, 80, 160, 183, 91, 46, 23]);
        assert_eq!(workers.left(at(now)).as_millis(), 23, "for the last ask");
        for before in [
            AskedBefore(31),
            AskedBefore(u32::MAX),
            AskedBefore(u32::MAX).next(),
        ] {
            let pause = workers.asks_again(at(0), before);
            assert_eq!(pause, Some(workers.left(at(0)) / 2), "{before:?}");
        }
        assert_eq!(workers.asks_again(at(640), AskedBefore::default()), None);
    }

    /// The list is waited for the bound of an ask at every point, however long its shim waits, and
    /// for less where less is left.
    #[test]
    fn the_list_is_waited_for_no_longer_at_a_point_whose_shim_waits_longer() {
        let since = Since {
            at: at(0),
            most: ms(20),
        };
        let (call, end) = (
            (Point::ToolAboutToRun, false),
            (Point::AgentSaysDone, false),
        );
        let workers = (Point::ToolAboutToRun, true);
        let line = CLOSED_WAIT - CLOSED_WAIT / 3;
        let line_ms = u64::try_from(line.as_millis()).expect("a wait");
        let before = |ms: u64| i64::try_from(line_ms - ms).expect("a time");
        let of_workers = WAITED_ANSWER_WAIT - WAITED_ANSWER_WAIT / 3;
        for (point, is_closed, now, within) in [
            (call, false, 0, ms(10)),
            (call, false, 15, ms(5)),
            (call, true, 0, ms(10)),
            (call, true, before(60), ms(10)),
            (call, true, before(6), line - ms(line_ms - 6)),
            (workers, false, 0, ms(10)),
            (workers, false, 660, of_workers - ms(660)),
            (end, false, 0, ms(10)),
            (end, true, 0, ms(10)),
        ] {
            let due = Due::of(since, HARNESS, point, is_closed);
            assert_eq!(due.asks_within(at(now), ms(10)), within, "{due:?} at {now}");
        }
        // The bound of a test holds up to the line, and nothing is waited for past it.
        let closed = Due::of(since, HARNESS, call, true);
        let test = Duration::from_secs(30);
        assert_eq!(closed.asks_within(at(before(6)), test), test);
        assert_eq!(closed.asks_within(at(before(0) + 1), test), Duration::ZERO);
        let open = Due::of(since, HARNESS, call, false);
        assert_eq!(
            open.asks_within(at(15), test),
            ms(5),
            "the bound of the request"
        );
    }

    #[test]
    fn the_record_of_the_answers_gives_each_until_it_is_full_and_forgets_one_not_kept() {
        let of = |decides| Ruled {
            answer: Answer::go_on(),
            decides,
        };
        let mut answers = Answers::default();
        answers.keep(stamp(1), of(true));
        answers.keep(stamp(2), of(false));
        assert_eq!(answers.of(&stamp(1)), Some(of(true)));
        assert_eq!(answers.of(&stamp(2)), Some(of(false)));
        assert_eq!(answers.of(&stamp(3)), None);
        answers.not_kept(&stamp(1));
        assert_eq!(answers.of(&stamp(1)), None, "it was not kept");
        for _ in 0..MOST {
            answers.keep(stamp(4), of(true));
        }
        assert_eq!(answers.0.len(), MOST);
        assert_eq!(answers.of(&stamp(2)), None, "the oldest went");
    }

    #[test]
    fn an_answer_waits_for_the_sync_only_where_a_rule_let_what_passes_go_on() {
        let of = |go, decides| Ruled {
            answer: Answer {
                go,
                ..Answer::go_on()
            },
            decides,
        };
        let refused = Go::Refused {
            by: name("a"),
            reason: "no".to_owned(),
        };
        let held = Go::Held {
            by: name("a"),
            reason: "wait".to_owned(),
            item: None,
        };
        for (ruled, waits, holds_back) in [
            (of(Go::On, true), true, false),
            (of(Go::On, false), false, false),
            (of(refused, true), false, true),
            (of(held, true), false, true),
        ] {
            assert_eq!(ruled.waits_for_the_sync(), waits, "{ruled:?}");
            assert_eq!(ruled.holds_back(), holds_back, "{ruled:?}");
        }
    }

    #[test]
    fn a_rule_that_is_not_reached_is_said_once_a_minute_and_each_rule_apart() {
        let not = |rule: Option<&str>, why| NotReached {
            rule: rule.map(name),
            why,
            point: Point::ToolAboutToRun,
            then: Then::WentOn,
            after: None,
        };
        let slow = not(Some("slow"), Unreached::TooLong);
        let mut unasked = Unasked::default();
        let line = unasked.line(&slow, at(0)).expect("the first is said");
        assert!(
            line.contains("the rule slow gave no answer in time"),
            "{line}"
        );
        assert!(line.contains(points::name(Point::ToolAboutToRun)), "{line}");
        assert!(!line.contains('\n'), "one line: {line}");
        let busy = not(Some("slow"), Unreached::Busy);
        assert_eq!(unasked.line(&busy, at(59_999)), None);
        let other = not(Some("other"), Unreached::Panicked);
        assert!(unasked.line(&other, at(59_999)).is_some(), "another rule");
        assert!(
            unasked
                .line(&not(None, Unreached::Gone), at(59_999))
                .is_some()
        );
        assert!(unasked.line(&busy, at(60_000)).is_some(), "a minute later");
    }

    /// The line says how long the hook waited and how often the list was asked, and is no other line for that: it is
    /// said once a minute all the same.
    #[test]
    fn a_line_says_how_long_the_hook_waited_and_how_often_the_list_was_asked() {
        let mut not = NotReached::too_late(Point::ToolAboutToRun, Some(name("slow")), false);
        let without = not.line();
        assert!(!without.contains("asks of the list"), "{without}");
        not.after(ms(187), AskedBefore::default().next().next());
        let mut unasked = Unasked::default();
        let line = unasked.line(&not, at(0)).expect("the first is said");
        let more = line.strip_prefix(&without).expect("what it said before");
        assert_eq!(more, " (ms since its hook came: 187, asks of the list: 2)");
        not.after(ms(190), AskedBefore::default());
        assert_eq!(unasked.line(&not, at(59_999)), None);
    }

    /// The line says of a point that a rule closes that it is refused, by whom, and never that what
    /// passed went on, also where the daemon answered nothing.
    #[test]
    fn a_line_of_an_ask_at_a_closed_point_says_that_it_is_refused() {
        let point = Point::ToolAboutToRun;
        let late = NotReached::too_late(point, Some(name("slow")), false);
        let answered = NotReached {
            then: Then::Refused(name("slow")),
            ..late.clone()
        };
        for (not, says) in [
            (&late, "its hook refuses the point for the rule slow"),
            (&answered, "the rule slow, which fails closed, refused"),
        ] {
            let line = not.line();
            assert!(line.contains(says) && !line.contains("went on"), "{line}");
            assert_eq!(not.went(), Went::Refused);
        }
        for (closed, is_let_go, says) in [
            (None, false, "went on"),
            (None, true, "went on"),
            (Some(name("slow")), true, "the end is let go"),
        ] {
            let not = NotReached::too_late(point, closed, is_let_go);
            assert!(not.line().contains(says), "{}", not.line());
            assert_eq!((not.point(), not.went()), (point, Went::On));
        }
    }

    /// An end that comes after a refused one is let go where the list gave no answer. What a rule
    /// refused itself stands, and so do every other point, the first end, and an input of another
    /// harness, which has no such word.
    #[test]
    fn only_a_second_end_that_no_rule_answered_is_let_go() {
        const AGAIN: &[u8] = br#"{"stop_hook_active":true}"#;
        let node = hive_core::id::NodeId::new(at(0), [7; hive_core::id::RANDOM_BYTES]);
        let decided = |point: Point, is_answered: bool| {
            let mut ask = Ask::new(
                point,
                hive_rules::contract::Through::Hook,
                at(0),
                node,
                Subject::Lifecycle,
            );
            ask.can = Can::new(true, true, true, true);
            let mut decided = way_back::by_the_shim(ask, name("slow"), time::Duration::ZERO);
            if is_answered {
                decided.asked = Asked::Answered(decided.asked.answer().clone());
                for decision in &mut decided.decisions {
                    decision.outcome = Outcome::Applied;
                }
            }
            decided
        };
        let ends = [Point::AgentSaysDone, Point::WorkerStopped];
        for &point in Point::ALL {
            for (is_answered, harness, input, may_go) in [
                (false, HARNESS, AGAIN, true),
                (true, HARNESS, AGAIN, false),
                (false, "another", AGAIN, false),
                (false, HARNESS, br#"{"stop_hook_active":false}"#, false),
                (false, HARNESS, b"{}", false),
                (false, HARNESS, b"no input", false),
            ] {
                let before = decided(point, is_answered);
                let mut after = before.clone();
                let_go(&mut after, harness, input);
                let input = String::from_utf8_lossy(input);
                if may_go && ends.contains(&point) {
                    assert_eq!(after.asked.answer(), &Answer::go_on(), "{point:?}");
                    assert_eq!(after.decisions[0].outcome, Outcome::Unable, "{point:?}");
                    let not = NotReached::of(&after, None).expect("the list gave no answer");
                    assert_eq!(not.then, Then::LetGo(name("slow")));
                    assert_eq!(not.went(), Went::On, "it counts as passed over");
                } else {
                    assert_eq!(after, before, "{point:?}, {harness}: {input}");
                }
            }
        }
    }

    /// A hold before a call is a refusal by the same rule where the hook does not name a mode in which the person is
    /// asked. A hold at every other point stands, and so does all that another harness asks and what is no hold.
    #[test]
    fn a_call_is_held_only_where_the_harness_is_known_to_ask() {
        const HELD: &str = "Look at it first.";
        let node = hive_core::id::NodeId::new(at(0), [7; hive_core::id::RANDOM_BYTES]);
        let decided = |point: Point, go: Go| {
            let ask = Ask::new(
                point,
                hive_rules::contract::Through::Hook,
                at(0),
                node,
                Subject::Lifecycle,
            );
            let mut decided = way_back::by_the_shim(ask, name("holds"), time::Duration::ZERO);
            let mut answer = Answer::go_on();
            answer.go = go;
            decided.asked = Asked::Answered(answer);
            decided.decisions = ["adds", "holds"]
                .map(|rule| Decision {
                    asked: record::Asked::Hold,
                    outcome: Outcome::Applied,
                    ..record::unreached(point, name(rule))
                })
                .to_vec();
            decided
        };
        let held = || Go::Held {
            by: name("holds"),
            reason: HELD.to_owned(),
            item: None,
        };
        let refuses = |point: Point, harness: &str, input: &str, go: Go| {
            let before = decided(point, go);
            let mut after = before.clone();
            refuses_what_nobody_is_asked(&mut after, harness, input.as_bytes());
            if after == before {
                return false;
            }
            let Go::Refused { by, reason } = &after.asked.answer().go else {
                panic!("a refusal: {after:?}");
            };
            assert_eq!(*by, name("holds"));
            assert!(reason.starts_with("Look at it first. ") && reason.contains("nobody is asked"));
            let asked: Vec<_> = after.decisions.iter().map(|of| of.asked).collect();
            assert_eq!(asked, [record::Asked::Hold, record::Asked::Deny]);
            true
        };
        let call = Point::ToolAboutToRun;
        for mode in ASKS {
            let input = format!(r#"{{"permission_mode":"{mode}"}}"#);
            assert!(!refuses(call, HARNESS, &input, held()), "{mode}");
        }
        for input in [
            r#"{"permission_mode":"dontAsk"}"#,
            r#"{"permission_mode":"bypassPermissions"}"#,
            r#"{"permission_mode":"Default"}"#,
            r#"{"permission_mode":7}"#,
            "{}",
            "no input",
        ] {
            assert!(refuses(call, HARNESS, input, held()), "{input}");
            assert!(!refuses(call, "another", input, held()), "{input}");
            assert!(!refuses(call, HARNESS, input, Go::On), "{input}");
            for &point in Point::ALL.iter().filter(|point| **point != call) {
                assert!(!refuses(point, HARNESS, input, held()), "{point:?}");
            }
        }
    }

    /// What the frame of a hook of the spool says that its shim did.
    #[test]
    fn a_frame_names_the_rule_that_closed_its_point_and_the_wait_of_the_shim() {
        let wait = time::Duration::from_millis(250).expect("a wait");
        let none = time::Duration::ZERO;
        let named = Some("no-bash".parse::<RuleName>().expect("a name"));
        for (closed, waited, rule, time) in [
            (Some("no-bash"), Some(wait), named.clone(), wait),
            (Some("no-bash"), None, named, none),
            (None, Some(wait), None, wait),
            (Some("No Bash"), Some(wait), None, wait),
        ] {
            let note = Note {
                closed: closed.map(str::to_owned),
                waited,
                ..Note::default()
            };
            let said = Shim {
                closed: rule.clone(),
                let_go: None,
                waited: time,
            };
            assert_eq!(Shim::of(&note), said, "{note:?}");
            let let_go = Note {
                closed: None,
                let_go: note.closed.clone(),
                ..note
            };
            let said = Shim {
                closed: None,
                let_go: rule,
                ..said
            };
            assert_eq!(Shim::of(&let_go), said, "{let_go:?}");
        }
    }

    #[test]
    fn a_frame_states_the_version_that_it_keeps() {
        let note = |stated: Option<&str>| Note {
            stated: stated.map(str::to_owned),
            ..Note::default()
        };
        assert_eq!(
            stated_in(&note(Some("2.1.4"))).map(|version| version.as_str().to_owned()),
            Some("2.1.4".to_owned())
        );
        assert_eq!(stated_in(&note(None)), None);
        assert_eq!(stated_in(&note(Some("no version"))), None);
    }
}
