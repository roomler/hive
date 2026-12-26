//! What needs the person, as rows: the items of the inbox where the installation serves it, and
//! the sessions that wait.
//!
//! Where the inbox was read, the rows are the items of `inbox.list`, in its order, by what waiting
//! costs: the open ones, those that a standing rule took and the person may still overturn, those
//! whose answer may not have reached its session, and those put aside. After them stands each session
//! that waits on no item of the list, with no number, as one that cannot be answered here, so that no
//! wait is lost and none stands twice.
//! Where the inbox has more than the page that was read, an item behind it may name the session,
//! so nothing is said of its answer.
//!
//! Where the installation does not serve the inbox, the rows are the sessions that wait, newest
//! first, numbered by their places. Where it serves the inbox and the read of it failed, they are
//! the same sessions with no number, since a number is then that of an item that the page does not
//! hold, and the page says that the inbox was not read ([`super::Page::inbox_unread`]).
//!
//! An answered item whose session may wait still says how far its answer came ([`went`]). It is an alarm as
//! an open one is where it asks something of the person again: the answer was not given, the session may
//! have it and may not, or it has not arrived for a minute. It is never open, so the conversation does
//! not ask for an answer to it.
//!
//! An item that this build does not read, as one of a kind that a newer daemon knows, is one row that
//! says so, and takes no other from the list. Where it was answered it is an alarm, as how far its answer
//! came is not known.
//!
//! The words of an item are words of an agent, and an answer to them may grant a permission. They are
//! written as text alone: a control character, a mark of direction and what a terminal does not
//! show stand as their escapes ([`plain`]). Every line of them stands behind [`MARK`], and a row that
//! goes on with the line above it behind [`ON`], with every blank as it was written, so that two
//! commands never read as one. Only Hive writes the two marks, and what Hive says of the words, the number of an option, the recommended one and the answer in force, stands before the
//! mark or on a line without one, so no words can pass for it ([`said`]). Where words are missing, or
//! not all of a text is shown, since the API cut it or it takes too many lines, the row says so
//! before them all ([`NeedsRow::parts`]), where no long text pushes it off the screen: nobody allows a
//! command whose end they were not shown.

use core::fmt;
use core::ops::ControlFlow;

use hive_api::contract::inbox::{
    AnswerInForce, InboxItemView, ItemState, WORDS_MOST, WayView, Went, Words,
};
use hive_api::contract::views::{CostSum, SessionState, SessionView};
use hive_core::decider::Decider;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::needs::NeedsYouKind;
use hive_core::time::Timestamp;

use super::zone::Zone;
use super::{Names, node_of, words};
use crate::draw::layout::{self, first_of, graphemes, most_start_of, width_of};
use crate::load::{Inbox, Listed, UnreadItem};

/// What a row says that is answered in its terminal alone.
pub const ELSEWHERE: &str = "cannot be answered here";

/// The kind of an item that this build does not read.
pub const NOT_KNOWN: &str = "not known";

/// What NEEDS YOU says where the read of the inbox failed.
pub const UNREAD: &str = "The inbox was not read, and is asked again.";

/// How long an answer may have not reached its session before the row of its item is an alarm, in
/// milliseconds.
const LATE_AFTER_MS: i64 = 60_000;

/// What a row says of an answered item whose answer asks something of the person again.
const LOOK: &str = "answered, look";

/// What is said of an answered item that this build does not read.
const ANSWERED_UNREAD: &str =
    "answered, and how far that came is not known to this build, so look at the session";

/// The most lines that one text of an item takes under its row.
pub const LINES_MOST: usize = 40;

/// What stands before each line of an agent's words.
pub const MARK: &str = "| ";

/// What stands before a row that goes on with the line of the row above it.
pub const ON: &str = ": ";

/// What a row says of an item whose way back this build does not know.
pub const NO_WAY: &str = "how an answer goes back to it, this build does not know";

/// What stands before the words of an item where not all of the question or of an option is
/// shown: the API gives at most the first 2048 bytes of a text
/// ([`WORDS_MOST`](hive_api::contract::inbox::WORDS_MOST)), and a row at most [`LINES_MOST`] lines.
pub const PARTIAL: &str =
    "Only the start of a text of this item is shown here, at most 2048 bytes and 40 lines.";

/// What stands there where every line that the API gives is shown ([`NeedsRow::whole`]).
pub const CUT_BY_THE_API: &str =
    "Only the start of a text of this item is shown here, at most 2048 bytes.";

/// What stands there where the server does not hold words of an item.
pub const MISSING: &str = "Words of this item are missing here.";

/// What follows either for an item that a session asked: where the whole is read.
pub const READ_IN_SESSION: &str =
    "Read the whole where it was asked, in the session itself, before you answer.";

/// What follows either for an item that no session asked.
pub const READ_FIRST: &str = "Do not answer before you have read the whole.";

/// What stands in the place of a question that is missing.
pub const NO_QUESTION: &str = "what it asks is missing";

/// What stands in the place of the words of an option that are missing.
pub const NO_TEXT: &str = "the words of this option are missing";

/// What stands in the place of what the agent does on an option, where that is missing.
pub const NO_THEN: &str = "what the agent then does is missing";

/// What stands in the place of the node of a session that no loaded answer holds, where the
/// installation has more than one.
pub const NODE_UNKNOWN: &str = "not known to this page";

/// What a row stands for: an item of the inbox, or a session that waits and that no item names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Need {
    /// The item.
    Item(NeedsYouId),
    /// The session.
    Session(SessionId),
}

/// The number of a row, or none, which reads `-`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Number(pub Option<u32>);

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(number) => write!(f, "{number}"),
            None => f.write_str("-"),
        }
    }
}

/// A row of what needs the person.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NeedsRow {
    /// What it stands for.
    pub need: Need,
    /// The item as the inbox gave it, with its number, its options, its state and its words, for
    /// a key that answers it. `None` for a session that no item names.
    pub item: Option<Box<InboxItemView>>,
    /// The number that the inbox gave the item, which stays. The place in the list, from 1, for a
    /// session where the installation does not serve the inbox, else none.
    pub number: Number,
    /// The session that waits, where one does. None for an item whose session ended, as a failure:
    /// no key acts on what no longer lives.
    pub session: Option<SessionId>,
    /// Its run, where it has one.
    pub run: Option<RunId>,
    /// The agent, where the tree of its run names it.
    pub agent: Option<AgentId>,
    /// The agent's name, or the session's id where the tree does not name it. `Hive` for an item
    /// that no agent raised.
    pub who: String,
    /// `<project path>/<run name>`, or as much of it as the row has.
    pub run_path: String,
    /// The node of the session, by its name or its id, or [`NODE_UNKNOWN`], where the installation
    /// has more than one.
    pub on: Option<String>,
    /// The kind of the item, or `waiting` or `idle for you` for a session.
    pub what: &'static str,
    /// How long it has waited.
    pub since: String,
    /// The countdown of the cache that goes cold first, while it is warm.
    pub cold_in: Option<String>,
    /// What the row says beside its wait of where it stands, in a word or two.
    pub mark: Option<&'static str>,
    /// Whether it waits for an answer of the person now, as far as this build knows: it is neither put
    /// aside nor answered.
    pub open: bool,
    /// Whether it asks something of the person: it is open, or it was answered and the person is to look
    /// again (the module).
    pub alarm: bool,
    /// Where it stands in whole: put aside, taken by a rule, its deadline, what waits on it.
    pub notes: Vec<String>,
}

impl NeedsRow {
    /// The lines under the row in `room` columns: the words of the item, where it stands, and how to
    /// reach the terminal that alone answers it.
    pub fn lines(&self, room: u16) -> Vec<String> {
        let (mut unseen, lines) = self.within(room, LINES_MOST);
        unseen.extend(lines);
        unseen
    }

    /// The same lines with every row of the words, for a panel that moves them, in two parts: what
    /// of the words is not shown, which is then what the API cut alone, and the rest.
    pub fn whole(&self, room: u16) -> (Vec<String>, Vec<String>) {
        self.within(room, usize::MAX)
    }

    /// The two parts, with at most `most` rows of each text.
    fn within(&self, room: u16, most: usize) -> (Vec<String>, Vec<String>) {
        let (unseen, mut lines) = self
            .item
            .as_ref()
            .map(|item| said_in_parts(item, room, most))
            .unwrap_or_default();
        lines.extend(noted(&self.notes, room));
        lines.extend(self.item.iter().flat_map(|item| attach(item, room)));
        (unseen, lines)
    }
}

/// The rows of what needs the person at `now`: of `inbox`, and of `waiting`, the sessions that wait
/// in the order of the API.
pub(super) fn rows(
    inbox: &Inbox,
    waiting: &[SessionView],
    names: &Names<'_>,
    now: Timestamp,
    zone: &Zone,
) -> Vec<NeedsRow> {
    let (items, more) = match inbox {
        Inbox::NotServed => {
            return waiting
                .iter()
                .enumerate()
                .map(|(at, session)| {
                    let place = u32::try_from(at + 1).unwrap_or(u32::MAX);
                    of_session(session, Number(Some(place)), names, now)
                })
                .collect();
        }
        Inbox::Unread(_) => {
            return waiting
                .iter()
                .map(|session| of_session(session, Number(None), names, now))
                .collect();
        }
        Inbox::Read { items, more } => (items, *more),
    };
    // An item that a rule took stands until the person may no longer overturn it, and its session
    // may wait again meanwhile, so it names none. An answered one is in the list only while its session
    // may wait on it still.
    let named = |item: &Listed| match item {
        Listed::Item(item) => (item.state, item.session),
        Listed::Unread(item) => (item.state, item.session),
    };
    let unnamed = waiting.iter().filter(|session| {
        !items.iter().map(named).any(|(state, of)| {
            matches!(state, ItemState::Open | ItemState::Answered) && of == Some(session.session.id)
        })
    });
    items
        .iter()
        .map(|item| match item {
            Listed::Item(item) => of_item(item, names, now, zone),
            Listed::Unread(item) => of_unread(item, names, now, zone),
        })
        .chain(unnamed.map(|session| {
            let mut row = of_session(session, Number(None), names, now);
            if !more {
                row.mark = Some("not here");
                row.notes.push(ELSEWHERE.to_owned());
            }
            row
        }))
        .collect()
}

/// The row of a session that waits.
fn of_session(
    session: &SessionView,
    number: Number,
    names: &Names<'_>,
    now: Timestamp,
) -> NeedsRow {
    let agent = names.agent(session.run, session.session.agent);
    let run_path = names.run(session.run).map_or_else(
        || format!("{}/{}", names.project(session.project), session.run),
        |run| format!("{}/{}", run.project_path, run.run.name.as_str()),
    );
    NeedsRow {
        need: Need::Session(session.session.id),
        item: None,
        number,
        session: Some(session.session.id),
        run: Some(session.run),
        agent: agent.map(|view| view.agent.id),
        who: agent.map_or_else(
            || session.session.id.to_string(),
            |view| view.agent.name.as_str().to_owned(),
        ),
        run_path,
        on: names.on(node_of(&session.session.placement)),
        what: if session.state == SessionState::Waiting {
            "waiting"
        } else {
            "idle for you"
        },
        since: words::since(session.since, now),
        cold_in: session
            .cache
            .as_ref()
            .filter(|cache| cache.warm)
            .and_then(|cache| words::countdown(now, cache.cold_at)),
        mark: None,
        open: true,
        alarm: true,
        notes: Vec::new(),
    }
}

/// Who raised an item, and where.
struct Raised {
    project: Option<ProjectId>,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    at: Timestamp,
}

/// The row of an item with this number, with nothing yet of what it asks and where it stands.
fn raised(need: Need, number: u32, by: &Raised, names: &Names<'_>, now: Timestamp) -> NeedsRow {
    let agent = by
        .run
        .zip(by.agent)
        .and_then(|(run, agent)| names.agent(run, agent));
    let run_path = match (by.run.and_then(|run| names.run(run)), by.project) {
        (Some(run), _) => format!("{}/{}", run.project_path, run.run.name.as_str()),
        (None, project) => [
            project.map(|project| names.project(project)),
            by.run.map(|run| run.to_string()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("/"),
    };
    let who = match (agent, by.session, by.agent) {
        (Some(view), _, _) => view.agent.name.as_str().to_owned(),
        (None, Some(session), _) => session.to_string(),
        (None, None, Some(agent)) => agent.to_string(),
        (None, None, None) => "Hive".to_owned(),
    };
    let session = by.session.map(|id| (id, names.session(id)));
    NeedsRow {
        need,
        item: None,
        number: Number(Some(number)),
        session: session
            .filter(|(_, view)| view.is_none_or(|view| view.state != SessionState::Ended))
            .map(|(id, _)| id),
        run: by.run,
        agent: agent.map(|view| view.agent.id),
        who,
        run_path,
        on: session.and_then(|(_, view)| match view {
            Some(view) => names.on(node_of(&view.session.placement)),
            None => (names.loaded.nodes.len() > 1).then(|| NODE_UNKNOWN.to_owned()),
        }),
        what: NOT_KNOWN,
        since: words::since(by.at, now),
        cold_in: None,
        mark: None,
        open: true,
        alarm: true,
        notes: Vec::new(),
    }
}

/// Where an item stands, as its row shows it.
struct Standing {
    /// [`NeedsRow::mark`].
    mark: Option<&'static str>,
    /// [`NeedsRow::open`].
    open: bool,
    /// [`NeedsRow::alarm`].
    alarm: bool,
}

/// Where an item in this state stands, but for an answered one of the list ([`answered_standing`]). An item
/// that was put aside until a time that has passed waits again, and one in a state that this build does not
/// know may.
fn standing(state: ItemState, aside_until: Option<Timestamp>, now: Timestamp) -> Standing {
    let is_aside = over(state).is_none() && aside_until.is_some_and(|until| until > now);
    let (mark, open) = match state {
        _ if is_aside => (Some("aside"), false),
        ItemState::Open => (None, true),
        ItemState::Taken => (Some("by a rule"), false),
        ItemState::Other => (Some("state not known"), true),
        ItemState::Answered | ItemState::Expired | ItemState::Withdrawn => (over(state), false),
    };
    Standing {
        mark,
        open,
        alarm: open,
    }
}

/// Where an answered item stands that the list gives, whose answer asks something of the person again where
/// `calls` says so.
fn answered_standing(aside_until: Option<Timestamp>, calls: bool, now: Timestamp) -> Standing {
    let is_aside = aside_until.is_some_and(|until| until > now);
    let mark = match calls {
        _ if is_aside => "aside",
        true => LOOK,
        false => "answered",
    };
    Standing {
        mark: Some(mark),
        open: false,
        alarm: calls && !is_aside,
    }
}

/// Where an item stands that this build reads: of the answered ones the list gives those alone whose answer
/// may not have reached its session.
fn item_standing(item: &InboxItemView, now: Timestamp) -> Standing {
    if item.state != ItemState::Answered || ended(item).is_some() {
        return standing(item.state, item.aside_until, now);
    }
    let calls = (item.answer.as_ref()).is_some_and(|answer| calls(answer, now));
    answered_standing(item.aside_until, calls, now)
}

/// Whether `answer` asks something of the person again: it does not go in, nobody knows whether it did, or
/// it has not for a minute. A word that this build does not know may ask something, so it counts.
fn calls(answer: &AnswerInForce, now: Timestamp) -> bool {
    match answer.went {
        Some(
            Went::NeedsWords | Went::AnotherCall | Went::RuleOver | Went::Unknown | Went::Other,
        ) => true,
        Some(Went::NotReached) => {
            now.unix_millis().saturating_sub(answer.at.unix_millis()) >= LATE_AFTER_MS
        }
        _ => false,
    }
}

/// How far `answer` came on its way to the session that asked, or `None` where the server says nothing
/// of it.
pub fn went(answer: &AnswerInForce) -> Option<&'static str> {
    Some(match answer.went.as_ref()? {
        Went::OnItsWay => "on its way to the session",
        Went::Reached => "the session was given it",
        Went::Earlier { .. } => "the session was given an earlier answer, and that one stands",
        Went::Gone => "the request waits no longer, and Hive gave the session no answer",
        Went::NotReached => "not in the session yet, and given again by itself",
        Went::NeedsWords => "not given, as the call asks a question, which a yes does not answer",
        Went::AnotherCall => {
            "not given, as the call that waits is not the one that this item shows"
        }
        Went::RuleOver => "not given, as the rule stands no more as you confirmed it: you answer",
        Went::Unknown => "the session may have it and may not, so look at the session",
        Went::Other => "how far it came is not known to this build, so look at the session",
    })
}

/// What became of `item`, which waits for the person no more, or `None` where it waits, may wait, may
/// still be overturned, or was answered and its session may wait still.
fn ended(item: &InboxItemView) -> Option<&'static str> {
    over(item.state).filter(|_| !item.listed())
}

/// What became of an item in this state, which waits for the person no more, or `None` where it waits,
/// may wait, or may still be overturned. Of an answered one [`ended`] knows more.
fn over(state: ItemState) -> Option<&'static str> {
    match state {
        ItemState::Answered => Some("answered"),
        ItemState::Expired => Some("expired"),
        ItemState::Withdrawn => Some("withdrawn"),
        ItemState::Open | ItemState::Taken | ItemState::Other => None,
    }
}

/// The row of an item.
fn of_item(item: &InboxItemView, names: &Names<'_>, now: Timestamp, zone: &Zone) -> NeedsRow {
    let by = Raised {
        project: item.project,
        run: item.run,
        agent: item.agent,
        session: item.session,
        at: item.raised_at,
    };
    let standing = item_standing(item, now);
    let not_here = matches!(item.way, WayView::Attach { .. }).then_some("not here");
    NeedsRow {
        item: Some(Box::new(item.clone())),
        what: kind(&item.kind),
        cold_in: item.cold_at.and_then(|cold| words::countdown(now, cold)),
        mark: standing.mark.or(not_here),
        open: standing.open,
        alarm: standing.alarm,
        notes: notes(item, zone, now),
        ..raised(Need::Item(item.item), item.number, &by, names, now)
    }
}

/// The row of an item that this build does not read: that it is there, and nothing of what it asks.
fn of_unread(item: &UnreadItem, names: &Names<'_>, now: Timestamp, zone: &Zone) -> NeedsRow {
    let by = Raised {
        project: item.project,
        run: item.run,
        agent: item.agent,
        session: item.session,
        at: item.raised_at,
    };
    let standing = if item.state == ItemState::Answered {
        answered_standing(item.aside_until, true, now)
    } else {
        standing(item.state, item.aside_until, now)
    };
    NeedsRow {
        mark: standing.mark,
        open: standing.open,
        alarm: standing.alarm,
        notes: unread_notes(item, zone, now),
        ..raised(Need::Item(item.item), item.number, &by, names, now)
    }
}

/// What is said of an item that this build does not read. The word for its kind stands in it as it
/// came, and [`noted`] writes it as text alone.
pub fn unread_notes(item: &UnreadItem, zone: &Zone, now: Timestamp) -> Vec<String> {
    let kind = item
        .kind()
        .map_or_else(String::new, |kind| format!(" of the kind {kind}"));
    let mut notes = vec![format!(
        "this build does not read an item{kind}, so nothing of what it asks is shown here: \
         a newer hive shows it"
    )];
    match over(item.state).filter(|_| item.state != ItemState::Answered) {
        Some(over) => notes.push(over.to_owned()),
        None => {
            // The list gives an answered one only while its session may wait on it still.
            let answered = item.state == ItemState::Answered;
            notes.extend(answered.then(|| ANSWERED_UNREAD.to_owned()));
            notes.extend(stands(item.state, item.aside_until, zone, now));
        }
    }
    notes
}

/// Where an item in this state stands that may wait: until when it is put aside, or that this build does
/// not know the state.
fn stands(
    state: ItemState,
    aside_until: Option<Timestamp>,
    zone: &Zone,
    now: Timestamp,
) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(until) = aside_until.filter(|until| *until > now) {
        // The day stands before the time where it is another one.
        let until = if zone.day(until) == zone.day(now) {
            zone.clock(until)
        } else {
            zone.head(until)
        };
        notes.push(format!("put aside until {until}"));
    }
    if state == ItemState::Other {
        notes.push("in a state that this build does not know".to_owned());
    }
    notes
}

/// The kind of an item in words, as the page of the inbox names it (`docs/concepts/needs-you.md`).
pub fn kind(kind: &NeedsYouKind) -> &'static str {
    match kind {
        NeedsYouKind::Permission { .. } => "permission",
        NeedsYouKind::Question {} => "question",
        NeedsYouKind::Plan {} => "plan",
        NeedsYouKind::Gate { .. } => "gate",
        NeedsYouKind::Done {} => "done, awaiting you",
        NeedsYouKind::Limit { .. } => "limit",
        NeedsYouKind::Budget { .. } => "budget",
        NeedsYouKind::Failure { .. } => "failure",
        NeedsYouKind::Review { .. } => "review",
        NeedsYouKind::Secret { .. } => "secret",
        NeedsYouKind::Firing { .. } => "firing",
        NeedsYouKind::Handle { .. } => "handle",
    }
}

/// That `answer` was given: with which option, and by which rule where it was one.
fn answered(answer: &AnswerInForce) -> String {
    let with = answer
        .choice
        .map(|choice| format!(" with option {}", u64::from(choice) + 1));
    let by = match &answer.by {
        Decider::Rule { rule, .. } => format!(" by the rule {rule}"),
        Decider::Person { .. } => String::new(),
    };
    format!("answered{}{by}", with.unwrap_or_default())
}

/// Where an item stands at `now`: answered and how far that came, put aside, taken by a rule, about to be
/// taken, its deadline, what waits on it, what a late answer costs, and whether only its terminal answers
/// it. Of an item that waits no more it is what became of it alone.
pub fn notes(item: &InboxItemView, zone: &Zone, now: Timestamp) -> Vec<String> {
    if let Some(ended) = ended(item) {
        return vec![ended.to_owned()];
    }
    let mut notes = Vec::new();
    let given = item.state == ItemState::Answered;
    if let Some(answer) = item.answer.as_ref().filter(|_| given) {
        notes.push(answered(answer));
        notes.extend(went(answer).map(str::to_owned));
    }
    notes.extend(stands(item.state, item.aside_until, zone, now));
    if item.state == ItemState::Taken
        && let Some(answer) = &item.answer
        && let Decider::Rule { .. } = &answer.by
    {
        notes.push(format!("{} and open to be overturned", answered(answer)));
    }
    if let Some(takes) = &item.rule_takes {
        let when = words::countdown(now, takes.at)
            .map_or_else(|| "now".to_owned(), |left| format!("in {left}"));
        notes.push(format!(
            "the rule {} takes the recommendation {when}",
            takes.rule
        ));
    }
    // What was answered expires no more.
    if let Some(deadline) = item.deadline.filter(|_| !given) {
        notes.push(words::countdown(now, deadline).map_or_else(
            || "past its deadline".to_owned(),
            |left| format!("expires in {left}"),
        ));
    }
    if item.blocked > 0 {
        notes.push(format!("{} blocked", item.blocked));
    }
    if let Some(late) = item.late_costs {
        let least = if item.unpriced { "at least " } else { "" };
        let sum = words::money(&CostSum {
            money: late,
            ..CostSum::default()
        });
        notes.push(format!("a late answer costs {least}{sum}"));
    }
    match item.way {
        WayView::Attach { .. } => notes.push(ELSEWHERE.to_owned()),
        WayView::Other => notes.push(NO_WAY.to_owned()),
        WayView::Session | WayView::Hook | WayView::Hive => {}
    }
    notes
}

/// The command that attaches to the terminal that alone answers `item`, where it is known, as lines
/// of `room` columns. It stands whole and behind [`MARK`], as it comes from the harness. An item that
/// waits no more takes no answer there either, so it has none.
pub fn attach(item: &InboxItemView, room: u16) -> Vec<String> {
    if ended(item).is_some() {
        return Vec::new();
    }
    let WayView::Attach {
        command: Some(command),
        ..
    } = &item.way
    else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    wrap(&mut lines, "", "", "to attach to it:", room);
    set_in(&mut lines, "", command, room, usize::MAX);
    lines
}

/// The notes one after the other, as lines of `room` columns.
pub fn noted(notes: &[String], room: u16) -> Vec<String> {
    let mut lines = Vec::new();
    if !notes.is_empty() {
        wrap(&mut lines, "", "", &notes.join(", "), room);
    }
    lines
}

/// The words of an item as lines of `room` columns: the question, the options from 1 with what
/// the agent then does, and the answer in force. A line of the words stands behind [`MARK`] or, where
/// it goes on, [`ON`], and every other is Hive's own. An option keeps its number where its words are
/// missing. What of them is not shown is said before them all.
pub fn said(item: &InboxItemView, room: u16) -> Vec<String> {
    let (mut unseen, lines) = said_in_parts(item, room, LINES_MOST);
    unseen.extend(lines);
    unseen
}

/// What [`Unseen`] says of the words of an item, and the words, at most `most` rows of each text. It
/// says what to read before an answer, so it says nothing of an item that waits no more.
fn said_in_parts(item: &InboxItemView, room: u16, most: usize) -> (Vec<String>, Vec<String>) {
    let mut lines = Vec::new();
    let mut unseen = Unseen::of(most);
    let said = item.said.as_ref();
    let question = said.and_then(|said| said.question.as_ref());
    let what = Said {
        lead: "",
        of: "the question",
        none: NO_QUESTION,
    };
    unseen.words(&mut lines, &what, question, room);
    for place in 0..item.options.len() {
        let option = said.and_then(|said| said.options.get(place));
        let number = format!("{}. ", place + 1);
        let blanks = " ".repeat(number.len());
        let recommended = item
            .recommended
            .is_some_and(|choice| usize::try_from(choice) == Ok(place));
        let lead = if recommended {
            wrap(&mut lines, &number, &blanks, "recommended", room);
            &blanks
        } else {
            &number
        };
        let text = option.and_then(|option| option.text.as_ref());
        let what = Said {
            lead,
            of: &format!("option {}", place + 1),
            none: NO_TEXT,
        };
        unseen.words(&mut lines, &what, text, room);
        let then = option.and_then(|option| option.then.as_ref());
        let what = Said {
            lead: &format!("{blanks}then "),
            of: &format!("what follows option {}", place + 1),
            none: NO_THEN,
        };
        unseen.words(&mut lines, &what, then, room);
    }
    let mut note = Vec::new();
    let notes = unseen.notes(item.session.is_some());
    if !notes.is_empty() && ended(item).is_none() {
        wrap(&mut note, "", "", &notes.join(" "), room);
    }
    if let Some(answer) = said.and_then(|said| said.answer.as_ref()) {
        // The answer in force allows nothing any more, so a cut of it is no reason to wait.
        let what = Said {
            lead: "answered ",
            of: "the answer in force",
            none: "",
        };
        Unseen::of(most).words(&mut lines, &what, Some(answer), room);
    }
    (note, lines)
}

/// What Hive writes around one text of an item.
struct Said<'s> {
    /// What stands before its first line.
    lead: &'s str,
    /// What it is, as `option 1`.
    of: &'s str,
    /// What stands in its place where it is missing.
    none: &'s str,
}

/// What of the words of an item is not shown.
struct Unseen {
    /// The most rows that a text takes.
    most: usize,
    /// The server does not hold a text.
    missing: bool,
    /// The API cut a text, or it takes more than `most` rows.
    cut: bool,
}

impl Unseen {
    /// Nothing yet, of texts of at most `most` rows.
    fn of(most: usize) -> Self {
        Self {
            most,
            missing: false,
            cut: false,
        }
    }

    /// Adds `words` to `lines`, each line behind the lead, or blanks as wide, and [`MARK`]. Where
    /// there are none, that is said behind the lead with no mark, and so is a cut under them.
    fn words(
        &mut self,
        lines: &mut Vec<String>,
        said: &Said<'_>,
        words: Option<&Words>,
        room: u16,
    ) {
        let blanks = " ".repeat(said.lead.len());
        let Some(words) = words else {
            self.missing = true;
            wrap(lines, said.lead, &blanks, said.none, room);
            return;
        };
        let long = set_in(lines, said.lead, &words.text, room, self.most);
        self.cut |= words.cut || long;
        let after = if long {
            format!("{} lines", self.most)
        } else if words.cut {
            format!("its first {WORDS_MOST} bytes")
        } else {
            return;
        };
        let cut = format!("cut here: {} goes on after {after}", said.of);
        wrap(lines, &blanks, &blanks, &cut, room);
    }

    /// What is said of it before the way to answer, and where the whole is read.
    fn notes(&self, in_session: bool) -> Vec<&'static str> {
        let mut notes = Vec::new();
        if self.missing {
            notes.push(MISSING);
        }
        if self.cut {
            notes.push(if self.most == LINES_MOST {
                PARTIAL
            } else {
                CUT_BY_THE_API
            });
        }
        if !notes.is_empty() {
            notes.push(if in_session {
                READ_IN_SESSION
            } else {
                READ_FIRST
            });
        }
        notes
    }
}

/// Adds a text of Hive's own to `lines` in `room` columns, `lead` before its first line and `follow`,
/// which is as wide, before the others. It breaks at blanks, which go.
fn wrap(lines: &mut Vec<String>, lead: &str, follow: &str, text: &str, room: u16) {
    let within = room.saturating_sub(width_of(lead)).max(1);
    let made = layout::wrap(&plain(text), within);
    lines.extend(made.into_iter().enumerate().map(|(at, line)| {
        let before = if at == 0 { lead } else { follow };
        format!("{before}{line}")
    }));
}

/// Adds the words of an agent to `lines` in `room` columns, each line of them behind `lead`, or
/// blanks as wide after the first, and [`MARK`], and each row that goes on with a line behind [`ON`].
/// The rows after the first `most` are left out. Gives whether some were.
pub(crate) fn set_in(
    lines: &mut Vec<String>,
    lead: &str,
    words: &str,
    room: u16,
    most: usize,
) -> bool {
    let blanks = " ".repeat(lead.len());
    let within = room.saturating_sub(width_of(lead) + width_of(MARK)).max(1);
    let (mut before, mut made) = (lead, 0);
    for line in words.split('\n') {
        let line = plain(line);
        let (mut rest, mut mark) = (line.as_str(), MARK);
        loop {
            if made == most {
                return true;
            }
            let (row, left) = rest.split_at(row_end(rest, within));
            lines.push(format!("{before}{mark}{row}"));
            made += 1;
            (before, mark, rest) = (&blanks, ON, left);
            if rest.is_empty() {
                break;
            }
        }
    }
    false
}

/// Where the first row of `line` ends in `room` columns, whatever terminal draws it: a row whose end
/// one pushed out of sight would count as read ([`most_start_of`]). It breaks before the blanks between two
/// words, which then lead the next row, where each of them is seen. So a row that ends before its
/// last column never hides one. A word that is wider than the room breaks inside itself.
fn row_end(line: &str, room: u16) -> usize {
    let fits = most_start_of(line, room);
    let next = &line[fits.len()..];
    if next.is_empty() || (next.starts_with(' ') && !fits.ends_with(' ')) {
        return fits.len();
    }
    // A grapheme wider than the room stands alone, and the pen cuts it.
    if fits.is_empty() {
        return first_of(line).len();
    }
    let words = fits
        .trim_end_matches(|letter| letter != ' ')
        .trim_end_matches(' ');
    if words.is_empty() {
        fits.len()
    } else {
        words.len()
    }
}

/// `text` as text alone, with what would move a terminal, hide text or not be seen written as its
/// escape, as `\u{1b}`: every character that [`hides`], every one that takes no column of its own
/// and joins no letter, and what follows the first character of a grapheme that terminals draw in
/// different widths, as a skin tone. So each terminal draws what stays in the columns that it was
/// counted in.
pub fn plain(text: &str) -> String {
    let mut seen = String::with_capacity(text.len());
    for character in text.chars() {
        if hides(character) {
            escape(&mut seen, character);
        } else {
            seen.push(character);
        }
    }
    if seen.is_ascii() {
        return seen;
    }
    let mut out = String::with_capacity(seen.len());
    graphemes(&seen, |_, letters, wide| {
        // A terminal that knows no graphemes draws each character by itself.
        let apart: u16 = letters
            .chars()
            .map(|character| width_of(character.encode_utf8(&mut [0; 4])))
            .sum();
        let stays = if wide == 0 {
            0
        } else if apart == wide {
            letters.len()
        } else {
            1
        };
        for (at, character) in letters.char_indices() {
            if at < stays {
                out.push(character);
            } else {
                escape(&mut out, character);
            }
        }
        ControlFlow::Continue(())
    });
    out
}

/// Adds the escape of `character` to `out`.
fn escape(out: &mut String, character: char) {
    out.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
}

/// Whether a terminal does not show `character`, or moves by it: the control characters, those of
/// format, among them the marks of direction, those that Unicode lets a program leave out of sight,
/// as the selectors of a variant, the fillers that are drawn as a blank, and the separators of lines
/// and paragraphs.
fn hides(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{00ad}'
                | '\u{034f}'
                | '\u{0600}'..='\u{0605}'
                | '\u{061c}'
                | '\u{06dd}'
                | '\u{070f}'
                | '\u{0890}'..='\u{0891}'
                | '\u{08e2}'
                | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

#[cfg(test)]
mod tests;
