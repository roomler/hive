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
//! - no standing rule takes a recommendation (`crate::daemon::inbox`);
//! - the setting steer is read once more when the start has read the whole log
//!   (`crate::daemon::steered`), since a row of which nothing says the kind is known from then on.
//!
//! **Which ones count.** Most events say that an agent called a tool, or that a turn of it began. Nobody decided
//! those, and none is a stop, a limit or money, so nothing waits for one of them ([`is_of_the_work`]). Every other
//! counts: one of another kind, also of one that this build does not know, one whose kind nothing says any more, and
//! one that the list of the store does not name. So a kind that comes to Hive counts until somebody writes it into
//! that function. A row that lost its check alone reads as its event, so nothing is lost with it. The start and
//! `hive db check` tell of every damaged row.
//!
//! The number is that of the store: the start reads the whole log before anything is served, and a row that is
//! damaged later is counted as soon as a read meets it.
//!
//! **One yes holds for a session**, and for the number that the person was shown: where one more is lost, the session
//! is asked again. The daemon keeps about which calls it asked ([`Questions`]) and takes the yes from the log: the
//! harness asked for the permission of such a call, and the call was allowed. An answer that never came to the harness
//! let its call go on unasked, and that is no yes. The calls are in memory alone, so each session is asked anew after a
//! restart of the daemon.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::event::permission::{self, PermissionVerdict};
use hive_core::event::{Data, EventId, EventKey, KindName, ReadEvent, skill, tool, turn};
use hive_core::id::{ExternalId, SessionId};
use hive_store::contract::Reader;
use hive_store::sqlite::damaged::{DamagedRow, DamagedRows, NotRead};
use uuid::Uuid;

/// What waits for the word of the person, as the words that tell of it need it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    /// How many wait in all.
    all: NonZeroU64,
    /// How many of these are no event, but an index of the store that does not agree with the log.
    indexes: u64,
}

impl Told {
    pub fn new(all: NonZeroU64, indexes: u64) -> Self {
        Self { all, indexes }
    }

    /// How many are told as lost events, those among them that a damaged index only hides.
    pub fn events(self) -> u64 {
        self.all.get().saturating_sub(self.indexes)
    }

    /// How many are indexes.
    pub fn indexes(self) -> u64 {
        self.indexes.min(self.all.get())
    }
}

impl From<Told> for NonZeroU64 {
    fn from(told: Told) -> Self {
        told.all
    }
}

/// What is said of `hidden` of the events that are `told` as lost: a damaged index hides them, and nothing of them is. A
/// start makes that index anew where nothing else waits. Where something does, Hive does it after the word of the person.
pub fn only_hidden(told: Told, hidden: u64) -> Option<String> {
    let is_all = told.indexes() == 0 && hidden >= told.events();
    let (which, them) = match (told.events(), hidden) {
        (_, 0) => return None,
        (1, _) => ("It is".to_owned(), "it"),
        (events, hidden) if hidden >= events => ("All of these are".to_owned(), "them"),
        (_, 1) => ("1 of these is".to_owned(), "it"),
        (_, hidden) => (format!("{hidden} of these are"), "them"),
    };
    let ends = match is_all {
        true => "`hive daemon restart` makes that index anew where it can",
        false => "Hive makes that index anew where it can, once the rest is accepted",
    };
    Some(format!(
        "{which} only hidden by a damaged index: nothing of {them} is lost, and {ends}."
    ))
}

/// Whether an event of the kind `kind` says what an agent does and nothing else: nobody is named who caused it, it stops
/// and sets nothing, and no sum of what was spent is made of it. A kind belongs here only where that is so of each of
/// its events: a message from one agent to another is none, since it may say that the other one is to stop.
fn is_of_the_work(kind: &KindName) -> bool {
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
pub struct Lost(Arc<dyn Fn() -> u64 + Send + Sync>);

impl Lost {
    /// Those of a store, by the count that its readers keep.
    pub fn of(rows: DamagedRows) -> Self {
        let counts = rows.clone();
        Self::made_anew(
            move || (counts.count(), counts.unknown()),
            move || {
                // The list first, so that a row that comes between the two counts.
                let named = rows.rows();
                that_count(rows.unknown(), &named)
            },
        )
    }

    /// The number that `make` gives, made anew where `counted` says another than the last time: the list of the rows is
    /// looked through once for each count.
    fn made_anew(
        counted: impl Fn() -> (u64, u64) + Send + Sync + 'static,
        make: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Self {
        let known = Mutex::new(((0, 0), 0));
        Self(Arc::new(move || {
            let counted = counted();
            let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
            if known.0 != counted {
                *known = (counted, make());
            }
            known.1
        }))
    }

    /// As many as `count` says each time.
    #[cfg(test)]
    pub fn counted(count: impl Fn() -> u64 + Send + Sync + 'static) -> Self {
        Self(Arc::new(count))
    }

    /// How many there are now, or `None` where nothing is lost that anything would wait for.
    pub fn events(&self) -> Option<NonZeroU64> {
        NonZeroU64::new((self.0)())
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
        Self(Arc::new(|| 0))
    }
}

impl fmt::Debug for Lost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Lost").field(&self.events()).finish()
    }
}

/// How many of `unknown` lost events count. Those are left out that `named`, the list of the store, names with a kind of
/// [`is_of_the_work`], and never one that it does not name.
fn that_count(unknown: u64, named: &[DamagedRow]) -> u64 {
    let out = named.iter().filter(|row| is_out(row)).count();
    let out = u64::try_from(out).unwrap_or(u64::MAX);
    unknown.saturating_sub(out)
}

/// Whether the event of `row` is lost and does not count. One that lost its check alone is not lost.
fn is_out(row: &DamagedRow) -> bool {
    row.why != NotRead::NoCheck && row.stated.kind.as_ref().is_some_and(is_of_the_work)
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

/// The calls about which the person was asked since events of the log are lost, each with how many were lost then.
#[derive(Default, Debug)]
pub struct Questions(BTreeMap<SessionId, VecDeque<(ExternalId, NonZeroU64)>>);

impl Questions {
    /// The person is asked about the call `call` of `session` while `events` events are lost. Where a hook of the call
    /// comes again after one more was lost, the first number stays: nobody knows which of the two they read.
    pub fn asked(&mut self, session: SessionId, call: ExternalId, events: NonZeroU64) {
        let asked = self.0.entry(session).or_default();
        if asked.iter().any(|(of, _)| *of == call) {
            return;
        }
        if asked.len() >= MOST_ASKED {
            asked.pop_front();
        }
        asked.push_back((call, events));
    }

    /// The person was not asked about the call `call` of `session` after all.
    pub fn not_asked(&mut self, session: SessionId, call: &ExternalId) {
        if let Some(asked) = self.0.get_mut(&session) {
            asked.retain(|(of, _)| of != call);
        }
    }

    /// The calls of `session` about which the person was asked while at least `events` were lost, the last first.
    pub fn of(&self, session: SessionId, events: NonZeroU64) -> Vec<ExternalId> {
        let asked = self.0.get(&session).into_iter().flatten().rev();
        let of_these = asked.filter(|(_, lost)| *lost >= events);
        of_these.map(|(call, _)| call.clone()).collect()
    }

    /// Forgets each session of which `stays` does not say that it goes on.
    pub fn keep(&mut self, stays: impl Fn(SessionId) -> bool) {
        self.0.retain(|session, _| stays(*session));
    }
}

/// What a start says of the damaged rows of its store in the log of the daemon, once: nothing where there is
/// none.
pub fn said(rows: &DamagedRows) -> Option<String> {
    let named = rows.rows();
    line_of(rows.count(), rows.unknown(), rows.by_an_index(), &named)
}

/// The same of `all` damaged rows, of which `unknown` lost their event and the list of the store names `named`. Of the unknown
/// ones `by_an_index` count for an index of the log alone, and no event is known to be lost with those.
fn line_of(all: u64, unknown: u64, by_an_index: u64, named: &[DamagedRow]) -> Option<String> {
    let lost = unknown.saturating_sub(by_an_index);
    let counts = that_count(lost, named);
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
    let disagrees = (by_an_index > 0).then(|| {
        "an index of the log does not agree with it: no event is known to be missing with that, Hive cannot rule it out, and each event that the log holds is served".to_owned()
    });
    let asks = (counts > 0 || by_an_index > 0).then(|| {
        "so where the router holds workers Hive asks before a session starts one, once for a session, and it launches nothing without a yes to that and lets no standing rule answer".to_owned()
    });
    let of_the_work = lost.saturating_sub(counts);
    let of_the_work = (of_the_work > 0).then(|| {
        format!(
            "what {} of the log said of the work of an agent is lost, for which nothing waits",
            of(of_the_work)
        )
    });
    let without_check = all.saturating_sub(unknown);
    let checks = (without_check > 0).then(|| {
        format!(
            "the log holds no check of {}, which read all the same",
            of(without_check)
        )
    });
    let said = [gone, disagrees, asks, of_the_work, checks];
    let said: Vec<String> = said.into_iter().flatten().collect();
    (!said.is_empty())
        .then(|| format!("hive daemon: {}. hive db check names them", said.join("; ")))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::Stated;
    use hive_core::time::Timestamp;
    use hive_store::contract::Writer as _;
    use hive_store::sqlite::local::Roots;
    use hive_store::sqlite::moving::Pause;
    use hive_store::sqlite::{FILE, SqliteStore};
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;
    use serde_json::value::RawValue;
    use serde_json::{Value, json};

    use super::super::world::session_id;
    use super::*;

    fn number(events: u64) -> NonZeroU64 {
        NonZeroU64::new(events).expect("a number")
    }

    fn call(name: &str) -> ExternalId {
        ExternalId::from_reported(name).expect("an id")
    }

    #[test]
    fn a_log_in_memory_lost_nothing_and_a_count_is_asked_each_time() {
        assert_eq!(Lost::default().events(), None);
        assert_eq!(Lost::of(DamagedRows::default()).events(), None);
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
        count.store(u64::MAX, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(beside.shown(), Some(NonZeroU32::MAX));
        assert_eq!(said(&DamagedRows::default()), None);
    }

    #[test]
    fn the_number_is_made_anew_where_one_more_row_is_damaged_and_no_more_often() {
        let (rows, made) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
        let lost = {
            let (rows, made) = (Arc::clone(&rows), Arc::clone(&made));
            Lost::made_anew(
                move || (rows.load(Ordering::SeqCst), 0),
                move || made.fetch_add(1, Ordering::SeqCst) + 1,
            )
        };
        for (damaged, number) in [(0, None), (2, Some(1)), (2, Some(1)), (3, Some(2))] {
            rows.store(damaged, Ordering::SeqCst);
            assert_eq!(lost.events().map(NonZeroU64::get), number, "{damaged}");
        }
        assert_eq!(made.load(Ordering::SeqCst), 2);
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

    fn row(change: u64, why: NotRead, kind: Option<&str>) -> DamagedRow {
        let id = "01b8dcb4-2238-7a58-92da-b52002710287";
        let text = json!({ "id": id, "kind": kind }).to_string();
        let text = RawValue::from_string(text).expect("a text");
        DamagedRow {
            change: number(change),
            why,
            stated: Stated::of(&text).expect("an envelope"),
        }
    }

    /// The start says every damaged row in the part where it belongs, and what waits for the person is told of the first
    /// part alone.
    #[test]
    fn a_row_counts_unless_its_kind_is_one_of_the_work_and_one_that_reads_is_no_lost_event() {
        let work = row(1, NotRead::NoJson, Some("tool.called"));
        let word = row(2, NotRead::ReadBefore, Some("budget.set"));
        let of_a_later_build = row(3, NotRead::NoJson, Some("budget.halved"));
        let of_no_kind = row(4, NotRead::Lost, None);
        let reads = row(5, NotRead::NoCheck, Some("budget.set"));
        let reads_too = row(6, NotRead::NoCheck, Some("tool.called"));
        for (named, unknown, counts) in [
            (vec![work.clone()], 1, 0),
            (vec![word.clone()], 1, 1),
            (vec![of_a_later_build], 1, 1),
            (vec![of_no_kind], 1, 1),
            (vec![reads.clone()], 0, 0),
            (vec![reads_too.clone(), word.clone()], 1, 1),
            // The list of the store ends before the count does.
            (vec![work.clone()], 3, 2),
        ] {
            assert_eq!(that_count(unknown, &named), counts, "{named:?}");
        }

        let named = [work.clone(), word, reads, reads_too];
        let line = line_of(4, 2, 0, &named).expect("a line");
        assert!(!line.contains("does not agree"), "{line}");
        for says in [
            "hive daemon: what 1 event of the log said is lost, and a stop or a limit of the person may be among them; so where the router holds workers Hive asks",
            "; what 1 event of the log said of the work of an agent is lost, for which nothing waits; ",
            "the log holds no check of 2 events, which read all the same. hive db check names them",
        ] {
            assert!(line.contains(says), "{says}: {line}");
        }
        let line = line_of(1, 1, 0, &[work]).expect("a line");
        assert!(
            !line.contains("a stop or a limit") && !line.contains("Hive asks"),
            "{line}"
        );
        // An index counts for more events than are known to be lost, and nothing says that one of those is.
        let line = line_of(5, 3, 3, &[]).expect("a line");
        let says = "hive daemon: an index of the log does not agree with it: no event is known to be missing with that, Hive cannot rule it out, and each event that the log holds is served; so where the router holds workers Hive asks";
        assert!(
            line.starts_with(says) && !line.contains("is lost"),
            "{line}"
        );
        assert_eq!(line_of(0, 0, 0, &[]), None);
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
        let lost = Lost::of(store.damaged_rows());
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
        questions.asked(one, call("a"), number(1));
        questions.asked(one, call("b"), number(2));
        questions.asked(other, call("c"), number(2));
        assert_eq!(questions.of(one, number(1)), [call("b"), call("a")]);
        assert_eq!(questions.of(one, number(2)), [call("b")]);
        assert_eq!(questions.of(one, number(3)), []);
        // A hook that comes again after one more was lost gives the call no greater number.
        questions.asked(one, call("a"), number(2));
        assert_eq!(questions.of(one, number(2)), [call("b")]);
        questions.not_asked(one, &call("b"));
        questions.not_asked(session_id(3), &call("b"));
        assert_eq!(questions.of(one, number(1)), [call("a")]);
        questions.keep(|session| session == other);
        assert_eq!(questions.of(one, number(1)), []);
        for n in 0..=MOST_ASKED {
            questions.asked(other, call(&format!("d{n}")), number(2));
        }
        let kept = questions.of(other, number(1));
        assert_eq!(kept.len(), MOST_ASKED);
        assert_eq!(kept.first(), Some(&call(&format!("d{MOST_ASKED}"))));
        assert!(!kept.contains(&call("c")), "the oldest goes first");
    }
}
