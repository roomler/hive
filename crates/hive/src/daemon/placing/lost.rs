//! How many events of the log are lost, for whatever would go on past one of them, and what the person said to that.
//!
//! The store gives a row that does not read as an unread event, and counts it (`docs/concepts/storage.md`).
//! What such an event said may have been a stop or a limit of the person: the cap of a budget, a tool that
//! was taken back, a steering that was switched off. So while the log holds one, Hive starts nothing and
//! spends nothing on its own:
//!
//! - the person is asked before a session that Hive launched starts a worker, once for a session
//!   (`crate::enforce::lost`);
//! - a launch is refused that does not carry the person's yes to the number of them, as the installation gives it
//!   ([`Lost::shown`], `crate::enforce::launch::not_known`). A yes to another number is none, and neither is one that
//!   an agent sends;
//! - no standing rule takes a recommendation (`crate::daemon::inbox`). An item that was raised by then waits for the
//!   person alone from there on, also once they accepted what is lost: their answer to it may be what the log lost;
//! - the setting steer is read once more when the start has read the whole log
//!   (`crate::daemon::steered`), since a row of which nothing says the kind is known from then on.
//!
//! **Which ones count.** Most events say that an agent called a tool, or that a turn of it began. Nobody decided
//! those, and none is a stop, a limit or money, so nothing waits for one of them ([`is_of_the_work`]). Every other
//! counts: one of another kind, also of one that this build does not know, one whose kind nothing says any more, and
//! one that the list of the store does not name. So a kind that comes to Hive counts until somebody writes it into
//! that function. A row of which only the check or a column is damaged reads as its event, so nothing is lost with it.
//! And one that the person accepted, who looked at what is left of it, counts no more (`super::accepted`). The start
//! and `hive db check` tell of every damaged row.
//!
//! The number is that of the store: the start reads the whole log before anything is served, and a row that is
//! damaged later is counted as soon as a read meets it. It is made anew where one more is damaged or accepted.
//!
//! **One yes holds for a session**, and for the number that the person was shown: where one more is lost, the session
//! is asked again. It holds no longer than until the person accepts lost events ([`Waits`]): the number falls by these, and
//! another event that is lost after that is none that the yes was about. The daemon keeps about which calls it asked
//! ([`Questions`]) and takes the yes from the log: the
//! harness asked for the permission of such a call, and the call was allowed. An answer that never came to the harness
//! let its call go on unasked, and that is no yes. The calls are in memory alone, so each session is asked anew after a
//! restart of the daemon.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::unknown_events::UnknownEvents;
use hive_core::event::permission::{self, PermissionVerdict};
use hive_core::event::{Data, EventId, EventKey, KindName, ReadEvent, skill, tool, turn};
use hive_core::id::{ExternalId, SessionId};
use hive_store::contract::Reader;
use uuid::Uuid;

use super::accepted::{Listed, Losses};

/// What waits for the word of the person, as the words that tell of it need it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    /// How many wait in all.
    all: NonZeroU64,
    /// How many of these are no event, but an index of the store that does not agree with the log ([`Listed::indexes`]).
    indexes: u64,
    /// How many of these `hive db accept` cannot name ([`Listed::nameless`]).
    nameless: u64,
}

impl Told {
    pub fn new(all: NonZeroU64, indexes: u64) -> Self {
        Self {
            all,
            indexes,
            nameless: 0,
        }
    }

    /// The same, where `hive db accept` cannot name `nameless` of them.
    pub fn lacking(self, nameless: u64) -> Self {
        Self { nameless, ..self }
    }

    /// How many are told as lost events, those among them that a damaged index only hides.
    pub fn events(self) -> u64 {
        self.all.get().saturating_sub(self.indexes)
    }

    /// How many are indexes.
    pub fn indexes(self) -> u64 {
        self.indexes.min(self.all.get())
    }

    /// How many of [`Self::events`] nobody can accept, since `hive db accept` cannot name them. No word and no start ends the
    /// waiting for one of these, and a backup from before the damage does.
    pub fn nameless(self) -> u64 {
        self.nameless.min(self.events())
    }
}

impl From<Told> for NonZeroU64 {
    fn from(told: Told) -> Self {
        told.all
    }
}

/// The lost events that wait for the word of the person, as they stand at one moment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waits {
    /// How many they are.
    pub events: NonZeroU64,
    /// How many of these a damaged index only hides ([`Listed::hidden`]).
    hidden: u64,
    /// How many of these are indexes ([`Told`]).
    indexes: u64,
    /// How many of these `hive db accept` cannot name ([`Told::nameless`]).
    nameless: u64,
    /// How many the person had accepted by then, which only grows. What they said while it was less was said of others.
    accepted: u64,
}

impl Waits {
    /// Those that wait by the list of the API, or `None` where none does.
    pub fn of(list: &UnknownEvents) -> Option<Self> {
        let hidden = list.hidden.get();
        Some(Self {
            events: NonZeroU64::new(list.held.get())?,
            hidden,
            indexes: list.indexes.len().try_into().unwrap_or(u64::MAX),
            nameless: list.unlisted.get().saturating_sub(hidden),
            accepted: list.accepted.get(),
        })
    }

    /// What is said after the words on [`Waits::events`] of those that are not lost, where there are some
    /// ([`only_hidden`]).
    pub fn apart(&self) -> Option<String> {
        only_hidden(self.told(), self.hidden)
    }

    /// What waits, for the words that tell of it.
    pub fn told(&self) -> Told {
        Told::new(self.events, self.indexes).lacking(self.nameless)
    }
}

/// What is said of `hidden` of the events that are `told` as lost: a damaged index hides them, and nothing of them is. A
/// start makes that index anew where nothing else waits. Where something does, Hive does it after the word of the person, and
/// where nobody can accept one of these no index is made anew, so the backup is the way back for them too.
pub fn only_hidden(told: Told, hidden: u64) -> Option<String> {
    let is_all = told.indexes() == 0 && hidden >= told.events();
    let (which, them) = match (told.events(), hidden) {
        (_, 0) => return None,
        (1, _) => ("It is".to_owned(), "it"),
        (events, hidden) if hidden >= events => ("All of these are".to_owned(), "them"),
        (_, 1) => ("1 of these is".to_owned(), "it"),
        (_, hidden) => (format!("{hidden} of these are"), "them"),
    };
    let ends = if told.nameless() > 0 {
        format!(
            "no start makes that index anew while events are lost that nobody can accept, so the backup brings {them} back too"
        )
    } else if is_all {
        "`hive daemon restart` makes that index anew where it can".to_owned()
    } else {
        "Hive makes that index anew where it can, once the rest is accepted".to_owned()
    };
    Some(format!(
        "{which} only hidden by a damaged index: nothing of {them} is lost, and {ends}."
    ))
}

/// Whether an event of the kind `kind` says what an agent does and nothing else: nobody is named who caused it, it stops
/// and sets nothing, and no sum of what was spent is made of it. A kind belongs here only where that is so of each of
/// its events: a message from one agent to another is none, since it may say that the other one is to stop.
pub fn is_of_the_work(kind: &KindName) -> bool {
    [
        KindName::of::<tool::Called>(),
        KindName::of::<tool::Finished>(),
        KindName::of::<tool::Reported>(),
        KindName::of::<turn::Started>(),
        KindName::of::<skill::Loaded>(),
    ]
    .contains(kind)
}

/// How many events of the log are lost that may have been a stop, a limit or money (the module doc). Every clone says the
/// same number.
#[derive(Clone)]
pub struct Lost(Arc<dyn Fn() -> Option<Waits> + Send + Sync>);

impl Lost {
    /// Those of a store that nobody accepted, by the count that its readers keep and by the log.
    pub fn of(losses: Losses) -> Self {
        let counts = losses.clone();
        Self::made_anew(
            move || counts.counted(),
            move |[_, _, _, accepted, _]| {
                let listed = losses.listed();
                Some(Waits {
                    events: NonZeroU64::new(listed.held)?,
                    hidden: listed.hidden(),
                    indexes: listed.indexes().len().try_into().unwrap_or(u64::MAX),
                    nameless: listed.nameless(),
                    accepted,
                })
            },
        )
    }

    /// What `make` gives, made anew where `counted` says others than the last time: the list of the rows is
    /// looked through once for each of them.
    fn made_anew(
        counted: impl Fn() -> [u64; 5] + Send + Sync + 'static,
        make: impl Fn([u64; 5]) -> Option<Waits> + Send + Sync + 'static,
    ) -> Self {
        let known = Mutex::new(([0; 5], None));
        Self(Arc::new(move || {
            let counted = counted();
            let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
            if known.0 != counted {
                *known = (counted, make(counted));
            }
            known.1
        }))
    }

    /// As many as `count` says each time, of which a damaged index hides none. Where it says none after some, the person
    /// accepted these.
    #[cfg(test)]
    pub fn counted(count: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        let before = Mutex::new((0_u64, 0_u64));
        Self(Arc::new(move || {
            let events = count();
            let mut before = before.lock().unwrap_or_else(PoisonError::into_inner);
            let accepted = if events == 0 { before.0 } else { 0 };
            *before = (events, before.1 + accepted);
            Some(Waits {
                events: NonZeroU64::new(events)?,
                hidden: 0,
                indexes: 0,
                nameless: 0,
                accepted: before.1,
            })
        }))
    }

    /// `events` of them, of which a damaged index hides `hidden`, and of which so many are `indexes`.
    #[cfg(test)]
    pub fn hiding(events: u64, hidden: u64, indexes: u64) -> Self {
        Self::lacking(events, hidden, indexes, 0)
    }

    /// The same, of which `hive db accept` cannot name `nameless`.
    #[cfg(test)]
    pub fn lacking(events: u64, hidden: u64, indexes: u64, nameless: u64) -> Self {
        let waits = NonZeroU64::new(events).map(|events| Waits {
            events,
            hidden,
            indexes,
            nameless,
            accepted: 0,
        });
        Self(Arc::new(move || waits))
    }

    /// Those that wait now, or `None` where nothing is lost that anything would wait for.
    pub fn waits(&self) -> Option<Waits> {
        (self.0)()
    }

    /// How many there are now, or `None` where nothing is lost that anything would wait for.
    pub fn events(&self) -> Option<NonZeroU64> {
        self.waits().map(|waits| waits.events)
    }

    /// The same as the API carries it, to the person and back with their yes.
    pub fn shown(&self) -> Option<NonZeroU32> {
        self.events()
            .map(|events| NonZeroU32::try_from(events).unwrap_or(NonZeroU32::MAX))
    }
}

impl Default for Lost {
    /// None, as of a log in memory.
    fn default() -> Self {
        Self(Arc::new(|| None))
    }
}

impl fmt::Debug for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Lost").field(&self.events()).finish()
    }
}

/// Whether the harness asked about the call `call` of `session` and the call was allowed then, by `log`. An event that is
/// not there or does not read says neither.
pub fn allowed(log: &dyn Reader, session: SessionId, call: &ExternalId) -> bool {
    let of = |kind: KindName| {
        let harness_id = call.clone();
        let id = EventId::derived(&EventKey {
            session,
            kind,
            harness_id,
        });
        match log.get(Uuid::from_bytes(*id.as_bytes())).ok()??.event {
            ReadEvent::Read(event) => Some(event.into_fields().data),
            ReadEvent::Unread(_) => None,
        }
    };
    let asked = of(KindName::of::<permission::Requested>());
    let decided = of(KindName::of::<permission::Decided>());
    matches!(asked, Some(Data::PermissionRequested(_)))
        && matches!(decided, Some(Data::PermissionDecided(decided)) if decided.verdict == PermissionVerdict::Allow)
}

/// The most calls of one session that are kept. A session that was asked so often without a yes is asked on.
const MOST_ASKED: usize = 32;

/// The calls about which the person was asked since events of the log are lost, each with what waited for them then.
#[derive(Default, Debug)]
pub struct Questions(BTreeMap<SessionId, VecDeque<(ExternalId, Waits)>>);

impl Questions {
    /// The person is asked about the call `call` of `session` while `waits` stands. Where a hook of the call
    /// comes again after one more was lost, the first number stays: nobody knows which of the two they read.
    pub fn asked(&mut self, session: SessionId, call: ExternalId, waits: Waits) {
        let asked = self.0.entry(session).or_default();
        if asked.iter().any(|(of, _)| *of == call) {
            return;
        }
        if asked.len() >= MOST_ASKED {
            asked.pop_front();
        }
        asked.push_back((call, waits));
    }

    /// The person was not asked about the call `call` of `session` after all.
    pub fn not_asked(&mut self, session: SessionId, call: &ExternalId) {
        if let Some(asked) = self.0.get_mut(&session) {
            asked.retain(|(of, _)| of != call);
        }
    }

    /// The calls of `session` about which the person was asked while at least as many events were lost as `waits` says,
    /// and since they accepted the last one, the last call first.
    pub fn of(&self, session: SessionId, waits: Waits) -> Vec<ExternalId> {
        let asked = self.0.get(&session).into_iter().flatten().rev();
        let of_these = asked
            .filter(|(_, then)| then.accepted == waits.accepted && then.events >= waits.events);
        of_these.map(|(call, _)| call.clone()).collect()
    }

    /// Forgets each session of which `stays` does not say that it goes on.
    pub fn keep(&mut self, stays: impl Fn(SessionId) -> bool) {
        self.0.retain(|session, _| stays(*session));
    }
}

/// What a start says of the damaged rows of its store in the log of the daemon, once: nothing where there is
/// none.
pub fn said(losses: &Losses) -> Option<String> {
    line_of(losses.known(), &losses.listed())
}

/// What helps for the events that a damaged index hides, which count only while something else waits.
const HIDDEN: &str = "hive daemon restart makes the index anew that hides some, once nothing else waits, and each of these events is served meanwhile";

/// The same of the lost events that are `listed`, beside `known` damaged rows that are read as the events that came.
fn line_of(known: u64, listed: &Listed) -> Option<String> {
    let indexes = listed.indexes();
    let hidden = listed.hidden();
    let apart = hidden.saturating_add(indexes.len().try_into().unwrap_or(u64::MAX));
    let counts = listed.held.saturating_sub(apart);
    let of = |many: u64| match many {
        1 => "1 event".to_owned(),
        many => format!("{many} events"),
    };
    let gone = (counts > 0).then(|| {
        format!(
            "what {} of the log said is lost, and a stop or a limit of the person may be among them",
            of(counts)
        )
    });
    let hides = (hidden > 0).then(|| {
        format!(
            "a damaged index hides {} from a read, and nothing of that is lost",
            of(hidden)
        )
    });
    let asks = (listed.held > 0).then(|| {
        "so where the router holds workers Hive asks before a session starts one, once for a session, and it launches nothing without a yes to that and lets no standing rule answer".to_owned()
    });
    let accepted = (listed.accepted > 0).then(|| {
        format!(
            "what {} of the log said is lost, and the person accepted that, so nothing waits for it",
            of(listed.accepted)
        )
    });
    let of_the_work = (listed.of_the_work > 0).then(|| {
        format!(
            "what {} of the log said of the work of an agent is lost, for which nothing waits",
            of(listed.of_the_work)
        )
    });
    let unlike = (!indexes.is_empty()).then(|| {
        let do_not = if indexes.len() == 1 { "does not" } else { "do not" };
        format!(
            "{} {do_not} agree with the log: no event is known to be missing with that, Hive cannot rule it out, and each event that the log holds is served",
            indexes.join(" and ")
        )
    });
    let checks = (known > 0).then(|| {
        format!(
            "the check or a column of {} of the log is damaged, and nothing of that is lost",
            of(known)
        )
    });
    let said: Vec<String> = [gone, unlike, hides, asks, accepted, of_the_work, checks]
        .into_iter()
        .flatten()
        .collect();
    let nameless = listed.nameless();
    // An event of which the number alone is left is named by nothing, so no command is given for it that names none.
    let others =
        known + listed.accepted + listed.of_the_work + listed.held.saturating_sub(nameless);
    let names = (others > 0).then(|| {
        let which = match nameless {
            0 => "them",
            _ => "those of which the log still says the place",
        };
        let takes = match counts > nameless || !indexes.is_empty() {
            true => ", and hive db accept takes the word of the person that they know of those that something waits for",
            false => "",
        };
        format!("hive db check names {which}{takes}")
    });
    let gone = (nameless > 0).then(|| {
        format!(
            "hive db accept cannot name {} of these, so nobody can accept {}, and Hive goes on asking: a backup from before the damage is the way back",
            of(nameless),
            if nameless == 1 { "it" } else { "them" }
        )
    });
    let hides = (hidden > 0).then(|| HIDDEN.to_owned());
    let ways: Vec<String> = [names, gone, hides].into_iter().flatten().collect();
    (!said.is_empty()).then(|| format!("hive daemon: {}. {}", said.join("; "), ways.join(". ")))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::Stated;
    use hive_core::event::log::{LossMark, UnlikeIndex};
    use hive_core::time::Timestamp;
    use hive_store::contract::Writer as _;
    use hive_store::sqlite::damaged::{DamagedRow, Lacks, NotRead, Unknown};
    use hive_store::sqlite::indexes::{Disagrees, Index};
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::moving::Pause;
    use hive_store::sqlite::{FILE, SqliteStore};
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;
    use serde_json::value::RawValue;
    use serde_json::{Value, json};

    use super::super::accepted::{AcceptedLosses, Found, Named, lets_go, waits_for_more};
    use super::super::world::session_id;
    use super::*;

    fn number(events: u64) -> NonZeroU64 {
        NonZeroU64::new(events).expect("a number")
    }

    fn call(name: &str) -> ExternalId {
        ExternalId::from_reported(name).expect("an id")
    }

    /// `events` that wait, once the person accepted `accepted` others.
    fn waits(events: u64, accepted: u64) -> Waits {
        Waits {
            events: number(events),
            hidden: 0,
            indexes: 0,
            nameless: 0,
            accepted,
        }
    }

    #[test]
    fn a_log_in_memory_lost_nothing_and_a_count_is_asked_each_time() {
        assert_eq!(Lost::default().events(), None);
        assert_eq!(Lost::of(Losses::default()).events(), None);
        let count = Arc::new(AtomicU64::new(0));
        let lost = {
            let count = Arc::clone(&count);
            Lost::counted(move || count.load(Ordering::SeqCst))
        };
        let beside = lost.clone();
        assert_eq!(beside.events(), None);
        count.store(3, Ordering::SeqCst);
        assert_eq!(beside.events().map(NonZeroU64::get), Some(3));
        assert_eq!(beside.shown().map(NonZeroU32::get), Some(3));
        count.store(u64::MAX, Ordering::SeqCst);
        assert_eq!(beside.shown(), Some(NonZeroU32::MAX));
        assert_eq!(said(&Losses::default()), None);
    }

    #[test]
    fn the_number_is_made_anew_where_one_more_row_is_damaged_and_no_more_often() {
        let (rows, made) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let lost = {
            let (rows, made) = (Arc::clone(&rows), Arc::clone(&made));
            let of = move |_| Some(waits(made.fetch_add(1, Ordering::SeqCst) + 1, 0));
            Lost::made_anew(move || [rows.load(Ordering::SeqCst), 0, 0, 0, 0], of)
        };
        for (damaged, number) in [(0, None), (2, Some(1)), (2, Some(1)), (3, Some(2))] {
            rows.store(damaged, Ordering::SeqCst);
            assert_eq!(lost.events().map(NonZeroU64::get), number, "{damaged}");
        }
        assert_eq!(made.load(Ordering::SeqCst), 2);
    }

    /// An index that stays as it is after its making failed counts for nothing, where the row of each event that it lacks was
    /// held whole. One that nobody looked at so counts on. A row of the work of an agent counts and is listed where the making
    /// takes away what says its kind, and lets no index go until the person accepted it.
    #[test]
    fn what_stays_counts_for_nothing_and_what_goes_with_the_making_counts() {
        let found = |are_whole, stays| Found {
            unknown: Unknown {
                lacks: BTreeMap::from([(
                    Index::Kinds,
                    Lacks {
                        events: 3,
                        are_whole,
                        stays,
                    },
                )]),
                ..Unknown::default()
            },
            ..Found::default()
        };
        for (are_whole, stays, held) in [
            (true, false, 3),
            (true, true, 0),
            (false, false, 3),
            (false, true, 3),
        ] {
            let listed = Listed::of(found(are_whole, stays), &Named::new());
            assert_eq!(listed.held, held, "{are_whole}, {stays}");
        }
        let work = row(7, Some("tool.called"));
        let mut found = found(true, false);
        found.unknown.rows = 1;
        found.lost = vec![work.clone()];
        let nobody = Named::new();
        let listed = Listed::of(found.clone(), &nobody);
        assert_eq!((listed.held, listed.of_the_work), (3, 1));
        assert!(lets_go(found.clone(), &nobody).is_some());
        found.kinds_that_go = BTreeSet::from([number(7)]);
        let listed = Listed::of(found.clone(), &nobody);
        assert_eq!((listed.held, listed.of_the_work), (4, 0));
        assert_eq!(listed.named().count(), 1);
        assert_eq!(lets_go(found.clone(), &nobody), None);
        let named = Named::from([work.1]);
        let listed = Listed::of(found.clone(), &named);
        assert_eq!((listed.held, listed.accepted), (3, 1));
        assert!(lets_go(found, &named).is_some());
    }

    /// The names of the keys at any depth of `value`.
    fn keys(value: &Value, into: &mut Vec<String>) {
        match value {
            Value::Object(members) => {
                for (name, value) in members {
                    into.push(name.clone());
                    keys(value, into);
                }
            }
            Value::Array(values) => values.iter().for_each(|value| keys(value, into)),
            _ => {}
        }
    }

    /// Every line of the ledger of kinds is looked at. Those that do not count are named here once more, so that one
    /// more is a decision of whoever writes it. Of them the golden file says that nobody is named who caused such an
    /// event, and that it carries no money and no limit.
    #[test]
    fn every_kind_of_the_ledger_counts_but_those_that_say_what_an_agent_does() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hive-core/golden");
        let ledger = std::fs::read_to_string(golden.join("ledger.txt")).expect("the ledger");
        let lines = ledger.lines().filter(|line| !line.starts_with('#'));
        let mut out = Vec::new();
        for line in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [_, name, version, ..] = words[..] else {
                panic!("a line of the ledger: {line}");
            };
            let kind = KindName::try_from(name.to_owned()).expect("a kind");
            if !is_of_the_work(&kind) {
                continue;
            }
            out.push(name.to_owned());
            let file = golden.join(name).join(format!("v{version}.jsonl"));
            let events = std::fs::read_to_string(&file).expect("the golden file");
            for event in events.lines() {
                let event: Value = serde_json::from_str(event).expect("an event");
                assert_eq!(event["actor"], Value::Null, "{name}: somebody caused it");
                let mut names = Vec::new();
                keys(&event["data"], &mut names);
                for of in ["cost", "money", "usd", "token", "cap", "limit", "budget"] {
                    let has = names.iter().find(|name| name.contains(of));
                    assert_eq!(has, None, "{name}: the {of} of something");
                }
            }
        }
        out.sort_unstable();
        let expected = [
            "skill.loaded",
            "tool.called",
            "tool.finished",
            "tool.reported",
            "turn.started",
        ];
        assert_eq!(out, expected);
        // One of a later build counts, and so does a name with one letter changed.
        for name in ["tool.stopped", "tool.callee"] {
            assert!(!Data::KINDS.contains(&name), "{name}");
            let kind = KindName::try_from(name.to_owned()).expect("a kind");
            assert!(!is_of_the_work(&kind), "{name}");
        }
    }

    /// A lost row of the change `change`, with the mark of what is left of it.
    fn row(change: u64, kind: Option<&str>) -> (DamagedRow, LossMark) {
        row_of("01b8dcb4-2238-7a58-92da-b52002710287", change, kind)
    }

    /// [`row`], of the event `id`.
    fn row_of(id: &str, change: u64, kind: Option<&str>) -> (DamagedRow, LossMark) {
        let text = json!({ "id": id, "kind": kind }).to_string();
        let text = RawValue::from_string(text).expect("a text");
        let row = DamagedRow {
            change: number(change),
            why: NotRead::NoJson,
            stated: Stated::of(&text).expect("an envelope"),
        };
        (row, LossMark::of(&change.to_be_bytes()))
    }

    /// What `unknown` lost events come to, of which the store lists `lost` and the person `accepted` some.
    fn listed(unknown: u64, lost: Vec<(DamagedRow, LossMark)>, accepted: &Named) -> Listed {
        let found = Found {
            unknown: Unknown {
                rows: unknown,
                ..Unknown::default()
            },
            lost,
            unlike: Vec::new(),
            kinds_that_go: BTreeSet::new(),
        };
        Listed::of(found, accepted)
    }

    /// The yes to `rows`, as the log names them.
    fn yes(rows: &[(DamagedRow, LossMark)]) -> Named {
        let listed = listed(1_000, rows.to_vec(), &Named::new());
        listed.named().map(|row| row.shown.clone()).collect()
    }

    /// The start says every damaged row in the part where it belongs, and what waits for the person is told of the first
    /// part alone.
    #[test]
    fn a_row_counts_unless_its_kind_is_one_of_the_work_or_the_person_accepted_it() {
        let work = row(1, Some("tool.called"));
        let word = row(2, Some("budget.set"));
        let of_a_later_build = row(3, Some("budget.halved"));
        let of_no_kind = row(4, None);
        let less = (word.0.clone(), LossMark::of(b"less of it"));
        let of_no_id = row_of(
            "01b8dcb4-2238-7a58-92da-b52002710288",
            2,
            Some("budget.set"),
        );
        assert_eq!(of_no_id.1, word.1);
        let nobody = BTreeSet::new();
        for (lost, unknown, accepted, held) in [
            (vec![work.clone()], 1, &nobody, 0),
            (vec![word.clone()], 1, &nobody, 1),
            (vec![of_a_later_build.clone()], 1, &nobody, 1),
            (vec![of_no_kind.clone()], 1, &nobody, 1),
            // The list of the store ends before the count does.
            (vec![work.clone()], 3, &nobody, 2),
            (vec![word.clone()], 1, &yes(std::slice::from_ref(&word)), 0),
            // An index said the id of a row that lost its own, and it says it no more.
            (vec![of_no_id], 1, &yes(std::slice::from_ref(&word)), 0),
            (
                vec![of_no_kind.clone()],
                1,
                &yes(std::slice::from_ref(&of_no_kind)),
                0,
            ),
            // One that lost more since the yes.
            (vec![less], 1, &yes(std::slice::from_ref(&word)), 1),
            // Two of which one was accepted, and one beyond the list.
            (
                vec![word.clone(), of_no_kind.clone()],
                3,
                &yes(std::slice::from_ref(&word)),
                2,
            ),
        ] {
            assert_eq!(
                listed(unknown, lost.clone(), accepted).held,
                held,
                "{lost:?}"
            );
        }

        let lost = vec![work.clone(), word.clone(), of_no_kind];
        let line = line_of(2, &listed(3, lost, &yes(std::slice::from_ref(&word)))).expect("a line");
        for says in [
            "hive daemon: what 1 event of the log said is lost, and a stop or a limit of the person may be among them; so where the router holds workers Hive asks",
            "; what 1 event of the log said is lost, and the person accepted that, so nothing waits for it; ",
            "; what 1 event of the log said of the work of an agent is lost, for which nothing waits; ",
            "the check or a column of 2 events of the log is damaged, and nothing of that is lost. hive db check names them, and hive db accept takes",
        ] {
            assert!(line.contains(says), "{says}: {line}");
        }
        assert!(!line.contains("nobody can accept"), "{line}");
        // What tells of it beside the list says the indexes apart, and no start mends one of them.
        let told = |waits: Lost| waits.waits().map(|waits| (waits.told(), waits.apart()));
        let (all, apart) = told(Lost::hiding(3, 2, 1)).expect("some wait");
        assert_eq!((all.events(), all.indexes()), (2, 1));
        let apart = apart.expect("some are hidden");
        assert!(
            apart.starts_with("All of these are only hidden "),
            "{apart}"
        );
        assert!(apart.ends_with(" once the rest is accepted."), "{apart}");
        // Beside one that nobody can accept, neither a start nor a yes brings the hidden ones back.
        let told = |all: u64| Told::new(NonZeroU64::new(all).expect("a number"), 0).lacking(1);
        for (all, hidden, says) in [
            (
                2,
                1,
                "1 of these is only hidden by a damaged index: nothing of it is lost, and no start makes that index anew while events are lost that nobody can accept, so the backup brings it back too.",
            ),
            (
                4,
                2,
                "2 of these are only hidden by a damaged index: nothing of them is lost, and no start makes that index anew while events are lost that nobody can accept, so the backup brings them back too.",
            ),
        ] {
            assert_eq!(only_hidden(told(all), hidden).as_deref(), Some(says));
        }
        let line = line_of(0, &listed(3, vec![word.clone()], &nobody)).expect("a line");
        assert!(
            line.ends_with(
                ". hive db check names those of which the log still says the place, and hive db accept takes the word of the person that they know of those that something waits for. hive db accept cannot name 2 events of these, so nobody can accept them, and Hive goes on asking: a backup from before the damage is the way back"
            ),
            "{line}"
        );
        // Of one of which the number alone is left no command is said to name it.
        let bare = Found {
            unknown: Unknown {
                missing: 1,
                ..Unknown::default()
            },
            ..Found::default()
        };
        let bare = Listed::of(bare, &Named::new());
        assert_eq!((bare.held, bare.nameless(), bare.hidden()), (1, 1, 0));
        let line = line_of(0, &bare).expect("a line");
        assert!(
            line.ends_with(
                " lets no standing rule answer. hive db accept cannot name 1 event of these, so nobody can accept it, and Hive goes on asking: a backup from before the damage is the way back"
            ),
            "{line}"
        );
        assert!(
            !line.contains("hive db check") && !line.contains("restart"),
            "{line}"
        );
        // What the API lists of it says the same.
        for listed in [&bare, &listed(3, vec![word.clone()], &nobody)] {
            let waits = Waits::of(&listed.view()).expect("some wait");
            assert_eq!(waits.events.get(), listed.held);
            let told = waits.told();
            assert_eq!((told.nameless(), told.indexes()), (listed.nameless(), 0));
        }
        assert_eq!(
            Waits::of(&Listed::of(Found::default(), &nobody).view()),
            None
        );
        for (rows, missed, begins, says) in [
            (
                vec![word.clone()],
                1,
                "hive daemon: what 2 events of the log said is lost, ",
                "; a damaged index hides 1 event from a read, and nothing of that is lost; so where",
            ),
            (
                Vec::new(),
                2,
                "hive daemon: a damaged index hides 2 events from a read, and nothing of that is lost; so where",
                "hive db check names them. hive daemon restart makes the index anew",
            ),
        ] {
            // One of two that nothing names is missing, or both are hidden.
            let unknown = Unknown {
                rows: rows.len() as u64,
                missing: 2 - missed,
                lacks: BTreeMap::from([(Index::Kinds, lacks(missed, true))]),
            };
            let found = Found {
                unknown,
                lost: rows,
                unlike: Vec::new(),
                kinds_that_go: BTreeSet::new(),
            };
            let listed = Listed::of(found, &Named::new());
            let view = listed.view();
            assert_eq!((view.unlisted.get(), view.hidden.get()), (2, missed));
            let line = line_of(0, &listed).expect("a line");
            assert!(line.starts_with(begins) && line.contains(says), "{line}");
            let gone = ". hive db accept cannot name 1 event of these, so nobody can accept it, and Hive goes on asking: a backup from before the damage is the way back. ";
            assert_eq!(line.contains(gone), missed == 1, "{line}");
            let ends = "once nothing else waits, and each of these events is served meanwhile";
            assert!(line.ends_with(ends), "{line}");
        }
        let line = line_of(0, &listed(1, vec![word.clone()], &yes(&[word]))).expect("a line");
        assert!(
            !line.contains("a stop or a limit") && !line.contains("hive db accept"),
            "{line}"
        );
        let line = line_of(0, &listed(1, vec![work], &nobody)).expect("a line");
        assert!(
            !line.contains("a stop or a limit") && !line.contains("hive db accept"),
            "{line}"
        );
        assert_eq!(line_of(0, &listed(0, Vec::new(), &nobody)), None);
    }

    fn lacks(events: u64, are_whole: bool) -> Lacks {
        Lacks {
            events,
            are_whole,
            stays: false,
        }
    }

    /// An index that does not agree with the log counts as one until the person accepts it, whatever it lacks beside that,
    /// and as none from then on. What another one lacks counts as before. The hash of the list says each index, and the
    /// start calls none a lost event.
    #[test]
    fn an_index_that_does_not_agree_waits_as_one_until_it_is_accepted() {
        let unlike = |index: Index, entries: i64| {
            let differs = Disagrees::More {
                index,
                entries,
                sum: 7,
            };
            let named = UnlikeIndex {
                index: index.named(),
                shown: LossMark::of(
                    &[index.named().as_str().as_bytes(), &entries.to_le_bytes()].concat(),
                ),
            };
            (differs, named)
        };
        let (kinds, runs) = (unlike(Index::Kinds, 1), unlike(Index::Runs, 2));
        let found = |unlike: Vec<_>, others: u64| Found {
            unknown: Unknown {
                lacks: BTreeMap::from([
                    (Index::Kinds, lacks(3, true)),
                    (Index::Runs, lacks(1, false)),
                    (Index::Sessions, lacks(others, true)),
                ]),
                ..Unknown::default()
            },
            unlike,
            ..Found::default()
        };
        let named = |indexes: &[&(Disagrees, UnlikeIndex)]| -> Named {
            let named = indexes.iter();
            named.map(|(_, named)| named.shown.clone()).collect()
        };
        let both = || vec![kinds.clone(), runs.clone()];
        let changed = unlike(Index::Kinds, 2);
        let mut hashes = BTreeSet::new();
        for (what, unlike, others, accepted, held, hidden, names) in [
            ("both", both(), 0, named(&[]), 2, 0, 2),
            ("one is accepted", both(), 0, named(&[&kinds]), 1, 0, 1),
            (
                "another lacks some",
                both(),
                2,
                named(&[&kinds, &runs]),
                2,
                2,
                0,
            ),
            (
                "both are accepted",
                both(),
                0,
                named(&[&kinds, &runs]),
                0,
                0,
                0,
            ),
            (
                "one differs in another way",
                vec![changed, runs.clone()],
                0,
                named(&[&kinds]),
                2,
                0,
                2,
            ),
        ] {
            let found = found(unlike, others);
            let listed = Listed::of(found.clone(), &accepted);
            let view = listed.view();
            let of = (view.held.get(), view.hidden.get(), view.unlisted.get());
            assert_eq!(of, (held, hidden, hidden), "{what}");
            assert_eq!(view.indexes.len(), names, "{what}");
            // The job of the writer makes none anew while one waits.
            let let_go = lets_go(found.clone(), &accepted);
            assert_eq!(let_go.is_some(), names == 0, "{what}");
            let let_go = let_go.map_or(0, |accepted| accepted.indexes.len());
            assert_eq!(let_go, if names == 0 { 2 } else { 0 }, "{what}");
            // The one that is accepted says which it waits for.
            let says = waits_for_more(found.clone(), &accepted);
            assert_eq!(says.is_some(), what == "one is accepted", "{what}");
            if let Some(says) = says {
                assert!(
                    says.contains(
                        "not made anew: the index of the kinds, which the person accepted. "
                    ),
                    "{says}"
                );
                assert!(says.ends_with("their word is still to come for the index of the runs. hive db accept takes it, and Hive makes them anew together then"), "{says}");
            }
            assert_eq!(view.shown.is_some(), names > 0, "{what}");
            assert!(
                names == 0 || hashes.insert(view.shown),
                "{what}: its own hash"
            );
            let line = line_of(0, &listed).unwrap_or_default();
            assert_eq!(
                line.contains("agree with the log"),
                names > 0,
                "{what}: {line}"
            );
            assert_eq!(
                line.contains("a damaged index hides 2 events"),
                hidden > 0,
                "{what}: {line}"
            );
        }
    }

    /// An index that the person accepted is not made anew while a row or an event waits. It says which, and names the command
    /// where that can help, and a backup where it cannot.
    #[test]
    fn an_accepted_index_says_what_it_waits_for() {
        let shown = LossMark::of(b"kinds");
        let differs = Disagrees::Unread {
            index: Index::Kinds,
        };
        let found = |rows: &[u64], more: u64, missing: u64| Found {
            unknown: Unknown {
                rows: u64::try_from(rows.len()).expect("a number") + more,
                missing,
                ..Unknown::default()
            },
            lost: rows.iter().map(|at| row(*at, Some("budget.set"))).collect(),
            unlike: vec![(
                differs,
                UnlikeIndex {
                    index: Index::Kinds.named(),
                    shown: shown.clone(),
                },
            )],
            kinds_that_go: BTreeSet::new(),
        };
        let named = Named::from([shown.clone()]);
        let accept = "hive db accept takes it";
        for (found, says) in [
            (
                found(&[2], 0, 0),
                Some(["still to come for 1 lost event. ", accept]),
            ),
            (
                found(&[2, 3], 0, 0),
                Some(["still to come for 2 lost events. ", accept]),
            ),
            (
                found(&[], 1, 0),
                Some([
                    "The log lacks an event that no list names",
                    "a backup is the way back",
                ]),
            ),
            (
                found(&[2], 0, 1),
                Some([
                    "The log lacks an event that no list names",
                    "a backup is the way back",
                ]),
            ),
            (found(&[], 0, 0), None),
        ] {
            assert_eq!(waits_for_more(found.clone(), &Named::new()), None);
            let line = waits_for_more(found, &named);
            assert_eq!(line.is_some(), says.is_some(), "{line:?}");
            for (line, says) in line.iter().zip(says) {
                assert!(says.iter().all(|says| line.contains(says)), "{line}");
                assert_eq!(line.contains("backup"), !line.contains(accept), "{line}");
            }
        }
    }

    /// The job of the writer may pass over what the person accepted and over the work of an agent, and over nothing else.
    #[test]
    fn what_the_person_accepted_and_what_nothing_waits_for_holds_no_index_back() {
        let (work, word, other) = (
            row(1, Some("tool.called")),
            row(2, Some("budget.set")),
            row(3, Some("steer.switched")),
        );
        let named = yes(std::slice::from_ref(&word));
        let nobody = Named::new();
        let found = |rows: &[&(DamagedRow, LossMark)], missing| Found {
            unknown: Unknown {
                rows: rows.len().try_into().expect("a number"),
                missing,
                ..Unknown::default()
            },
            lost: rows
                .iter()
                .map(|(row, mark)| (row.clone(), mark.clone()))
                .collect(),
            ..Found::default()
        };
        let events = |found: Found, named: &Named| {
            lets_go(found, named).map(|accepted| accepted.events.into_iter().collect::<Vec<_>>())
        };
        let both = found(&[&work, &word], 0);
        assert_eq!(
            events(both.clone(), &named),
            Some(vec![number(1), number(2)])
        );
        assert_eq!(events(found(&[&work], 0), &nobody), Some(vec![number(1)]));
        // Something else waits: another row, one of which only the number is known, and one that no row says.
        assert_eq!(events(both.clone(), &nobody), None);
        assert_eq!(events(found(&[&work, &word, &other], 0), &named), None);
        let more = Unknown {
            rows: 3,
            ..Unknown::default()
        };
        let more = Found {
            unknown: more,
            ..both
        };
        assert_eq!(events(more, &named), None);
        assert_eq!(events(found(&[&work, &word], 1), &named), None);
        // Nothing held an index back.
        assert_eq!(events(found(&[], 0), &named), None);
    }

    /// A store counts a damaged row once a read meets it, so the number grows while the daemon runs. The texts are
    /// overwritten in the closed file, as a disk would do it.
    #[test]
    fn a_row_that_a_read_meets_later_counts_from_then_on() {
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(256);
        let field = |text: &str, name: &str| -> Value {
            serde_json::from_str::<Value>(text).expect("a text is JSON")[name].clone()
        };
        let of = |kind: &str, nth: usize| -> String {
            let mut texts = texts.iter().filter(|text| field(text, "kind") == kind);
            texts.nth(nth).expect("the sample has it").clone()
        };
        let damaged = [
            of("tool.called", 0),
            of("model_request.completed", 0),
            of("model_request.completed", 1),
        ];
        let home = Home::new("lost-later").expect("a home of the kit");
        let store = || {
            let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
            let made = made.expect("a seeded source never fails");
            let opened = SqliteStore::open(home.folder(), made, &Roots::default(), Pause::none());
            opened.expect("the store opens").store
        };
        let mut whole = store();
        whole.append(texts.clone()).expect("the texts are taken");
        whole.close().expect("the store closes");
        let file = home.folder().join(FILE);
        let mut bytes = std::fs::read(&file).expect("the file of the store");
        for text in &damaged {
            let text = text.as_bytes();
            let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
                .filter(|(_, window)| *window == text)
                .map(|(at, _)| at)
                .collect();
            assert!(!places.is_empty(), "the text is in the file");
            for at in places {
                bytes[at + text.len() / 2..at + text.len()].fill(0);
            }
        }
        std::fs::write(&file, &bytes).expect("the file of the store is written");

        let store = store();
        let lost = Lost::of(Losses::new(store.damaged_rows(), AcceptedLosses::default()));
        assert_eq!(lost.events(), None, "nothing was read yet");
        for (text, number) in damaged.iter().zip([None, Some(1), Some(2)]) {
            let id: Uuid = serde_json::from_value(field(text, "id")).expect("an id");
            let read = store.get(id).expect("a read").expect("the row is there");
            assert!(matches!(read.event, ReadEvent::Unread(_)), "{text}");
            assert_eq!(lost.events().map(NonZeroU64::get), number, "{text}");
        }
    }

    #[test]
    fn a_session_keeps_the_calls_that_were_asked_about_with_the_number_of_then() {
        let (one, other) = (session_id(1), session_id(2));
        let mut questions = Questions::default();
        questions.asked(one, call("a"), waits(1, 0));
        questions.asked(one, call("b"), waits(2, 0));
        questions.asked(other, call("c"), waits(2, 0));
        assert_eq!(questions.of(one, waits(1, 0)), [call("b"), call("a")]);
        assert_eq!(questions.of(one, waits(2, 0)), [call("b")]);
        assert_eq!(questions.of(one, waits(3, 0)), []);
        // A hook that comes again after one more was lost gives the call no greater number.
        questions.asked(one, call("a"), waits(2, 0));
        assert_eq!(questions.of(one, waits(2, 0)), [call("b")]);
        questions.not_asked(one, &call("b"));
        questions.not_asked(session_id(3), &call("b"));
        assert_eq!(questions.of(one, waits(1, 0)), [call("a")]);
        // What they said before they accepted lost events is said of nothing that is lost after that.
        assert_eq!(questions.of(one, waits(1, 1)), []);
        questions.asked(one, call("e"), waits(1, 1));
        assert_eq!(questions.of(one, waits(1, 1)), [call("e")]);
        assert_eq!(questions.of(one, waits(1, 2)), []);
        questions.keep(|session| session == other);
        assert_eq!(questions.of(one, waits(1, 0)), []);
        for n in 0..=MOST_ASKED {
            questions.asked(other, call(&format!("d{n}")), waits(2, 0));
        }
        let kept = questions.of(other, waits(1, 0));
        assert_eq!(kept.len(), MOST_ASKED);
        assert_eq!(kept.first(), Some(&call(&format!("d{MOST_ASKED}"))));
        assert!(!kept.contains(&call("c")), "the oldest goes first");
    }
}
