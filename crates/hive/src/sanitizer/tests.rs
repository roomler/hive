//! The sanitizer of a home over a vault of the test's own, whose values are invented: once over a
//! matcher that the test makes, opens and closes, and once over the vault of a home, whose values
//! go into its encrypted file, so that no test touches the store of the person.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::clock::SimulatedClock;
use hive_core::event::secret::{self, Delivery, Door as At};
use hive_core::handle::Handle;
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_core::strategy::examples;
use hive_core::time::{Duration, Timestamp};
use hive_rules::sanitizer::{MaskedEvent, event};
use hive_store::contract::{Checked, NoSanitizer, NotPassed, Passed, Sanitizer};
use hive_testkit::runner::home::Home;
use hive_vault::backends::Secret;
use hive_vault::folder::Files as _;
use hive_vault::matcher::{Known, MatchKey, Matcher};
use hive_vault::vault::Add;

use super::{
    AGAIN_MS, Closed, FAULT, Guarded, HomeSanitizer, LOST, MAKES, Mark, OVERTAKEN, READING,
    Reading, SILENT, Searched, SentIn, Values, VaultOf, WITHIN, lock, seen,
};
use crate::vault::{self, By};

mod fields;

pub(crate) const HANDLE: &str = "vault:acme/reports-db";
/// The handle as it stands inside a path.
const IN_A_PATH: &str = "[vault:acme/reports-db]";
pub(crate) const VALUE: &str = "planted \"value\" 01";

/// How long these tests wait for another thread, at the most.
const MOST: std::time::Duration = std::time::Duration::from_secs(30);

/// What `does` gives on a thread of its own. Where it waits for good, the test fails and says `what`.
fn within<T: Send + 'static>(what: &str, does: impl FnOnce() -> T + Send + 'static) -> T {
    let (gives, given) = std::sync::mpsc::channel();
    std::thread::spawn(move || gives.send(does()));
    given
        .recv_timeout(MOST)
        .unwrap_or_else(|why| panic!("{what}: {why}"))
}

fn handle(text: &str) -> Handle {
    Handle::try_from(text.to_owned()).expect("a handle")
}

fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).expect("a time")
}

/// A vault that the test changes: the values it guards, or why its matcher is closed.
#[derive(Default)]
pub(crate) struct Told {
    values: Mutex<Vec<(&'static str, &'static str)>>,
    closed: Mutex<Option<&'static str>>,
    /// Held by a test whose store of the system does not answer. A vault without a value asks none.
    answers: Mutex<()>,
    /// The same for a vault of two values.
    of_two: Mutex<()>,
    mark: AtomicUsize,
    made: AtomicUsize,
    /// Whether each reading finds the vault changed when it ends.
    restless: AtomicBool,
}

impl Told {
    pub(crate) fn guards(&self, values: &[(&'static str, &'static str)]) {
        *self.values.lock().unwrap_or_else(PoisonError::into_inner) = values.to_vec();
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn closes(&self, why: Option<&'static str>) {
        *self.closed.lock().unwrap_or_else(PoisonError::into_inner) = why;
    }

    fn made(&self) -> usize {
        self.made.load(Ordering::Relaxed)
    }

    /// Returns once the matcher is made more often than `made` times, or fails the test.
    fn is_read_after(self: &Arc<Self>, made: usize) {
        let told = Arc::clone(self);
        within("nobody reads the vault that changed", move || {
            while told.made() == made {
                std::thread::yield_now();
            }
        });
    }
}

impl Guarded for Arc<Told> {
    fn mark(&self) -> Mark {
        let mark = self.mark.load(Ordering::Relaxed) as u64;
        Mark(vec![Some((mark, None, 0))])
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let values = lock(&self.values).clone();
        self.made.fetch_add(1, Ordering::Relaxed);
        if self.restless.load(Ordering::Relaxed) {
            self.mark.fetch_add(1, Ordering::Relaxed);
        }
        match values.len() {
            0 => {}
            2 => drop(lock(&self.of_two)),
            _ => drop(lock(&self.answers)),
        }
        if let Some(why) = *lock(&self.closed) {
            assert_ne!(why, FAULT, "a fault of the test");
            return Err(Closed(why.to_owned()));
        }
        let key = MatchKey::from_bytes([7; 32]);
        let mut known = Known::under(key.id());
        for (name, value) in values {
            let handle = handle(name);
            let prints = Known::prints_of(&key, &handle, value.as_bytes()).expect("a long value");
            known.put(&handle, prints);
        }
        Ok(Matcher::of(key, known))
    }
}

/// A sanitizer over a vault that guards [`VALUE`], with its vault and its clock.
pub(crate) fn guarding() -> (HomeSanitizer, Arc<Told>, SimulatedClock) {
    let told = Arc::new(Told::default());
    told.guards(&[(HANDLE, VALUE)]);
    let clock = SimulatedClock::new(at(0));
    let sanitizer = over(&told, &clock, 2 * MOST);
    (sanitizer, told, clock)
}

/// A sanitizer over `told`, for which one waits as long as `limit`.
fn over(told: &Arc<Told>, clock: &SimulatedClock, limit: std::time::Duration) -> HomeSanitizer {
    HomeSanitizer::waiting(Box::new(Arc::clone(told)), Arc::new(clock.clone()), limit)
}

/// The sanitizer of a home, which counts the bytes of the bodies that it searches.
pub(crate) struct Counted {
    sanitizer: HomeSanitizer,
    bytes: AtomicUsize,
}

impl Counted {
    pub(crate) fn over(sanitizer: &HomeSanitizer) -> Self {
        Self {
            sanitizer: sanitizer.clone(),
            bytes: AtomicUsize::new(0),
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Relaxed)
    }
}

impl Sanitizer for Counted {
    fn check(&self, door: secret::Door, body: &[u8]) -> Checked {
        self.bytes.fetch_add(body.len(), Ordering::Relaxed);
        self.sanitizer.check(door, body)
    }
}

/// Returns once `many` read the vault, or fails the test.
fn read_by(sanitizer: &HomeSanitizer, many: usize) {
    let sanitizer = sanitizer.clone();
    within("the vault is read by more", move || {
        while lock(&sanitizer.0.making).runs > many {
            std::thread::yield_now();
        }
    });
}

/// Whether a job has values, and why they are not those that the vault guards now.
fn known(sanitizer: &HomeSanitizer) -> (bool, Option<String>) {
    match sanitizer.known() {
        super::Known::Now(_) => (true, None),
        super::Known::Before { values, why } => {
            let values = values.expect("the patterns at the least");
            (values.guards(), Some(why.0))
        }
    }
}

/// Gives `home` the ids that a daemon writes at its first start.
pub(crate) fn write_the_ids(home: &std::path::Path) {
    let ids = hive_store::ingest::Home {
        node: NodeId::new(at(7), [2; 10]),
        person: PersonId::new(at(7), [3; 10]),
        unfiled: ProjectId::new(at(7), [4; 10]),
    };
    crate::daemon::ids::write_ids(home, &ids).expect("the ids of the home");
}

/// Has the vault of `home`, whose ids stand, guard [`VALUE`] as [`HANDLE`]. Its values go into its
/// encrypted file, and nothing into a store of the system.
pub(crate) fn guards_the_value(home: &std::path::Path) {
    std::fs::write(home.join(vault::SETTINGS), "system = \"none\"\n").expect("vault.toml");
    let person = vault::open(home, By::Person).expect("the vault of the person opens");
    let add = Add {
        handle: handle(HANDLE),
        scope: crate::vault::tests::everywhere(),
        delivery: Some(Delivery::Helper),
        backend: None,
    };
    person
        .add(add, Secret::new(VALUE.as_bytes().to_vec()))
        .map(|_| ())
        .expect("the value is stored");
}

/// What the store takes of `body` once the matcher stands.
fn passes(sanitizer: &HomeSanitizer, body: &str) -> Result<String, NotPassed> {
    sanitizer.ready();
    Passed::through(sanitizer, body.as_bytes().to_vec())
        .map(|passed| String::from_utf8(passed.into_body()).expect("text"))
}

/// `text` as an event that a job with these values writes.
fn masked(values: &Values, text: String) -> String {
    match event(&text, values) {
        MaskedEvent::Clean => text,
        MaskedEvent::Masked(event) => event.text,
        MaskedEvent::Stays(_, stays) => panic!("a value stays: {stays:?}"),
    }
}

/// The text that the log takes of an event whose folder holds `word`.
fn stored(sanitizer: &HomeSanitizer, word: &str) -> String {
    let text = folder_event(word);
    match sanitizer.known() {
        super::Known::Now(values)
        | super::Known::Before {
            values: Some(values),
            ..
        } => masked(&values, text),
        super::Known::Before { values: None, .. } => text,
    }
}

/// Why the sanitizer is closed once the vault was read.
fn closed(sanitizer: &HomeSanitizer) -> Option<Closed> {
    sanitizer.ready();
    sanitizer.closed()
}

/// The text of an event whose folder holds `word`.
fn folder_event(word: &str) -> String {
    let event = examples()
        .into_iter()
        .find(|event| event.data.name() == "workspace.recorded")
        .expect("an example of every kind");
    let mut event = serde_json::to_value(&event).expect("an event is JSON");
    event["data"]["folder"] = format!("/srv/{word}").into();
    event.to_string()
}

#[test]
fn a_body_passes_as_it_came_or_with_the_handle_in_it() {
    let (sanitizer, _, _) = guarding();
    let clean = r#"{"command":"ls \"planted value\""}"#;
    assert_eq!(passes(&sanitizer, clean), Ok(clean.to_owned()));
    let body = serde_json::json!({ "command": format!("login {VALUE}") }).to_string();
    assert_eq!(
        passes(&sanitizer, &body),
        Ok(format!(r#"{{"command":"login {HANDLE}"}}"#))
    );
    let deep = format!("\\{}", "x5c".repeat(40));
    assert_eq!(passes(&sanitizer, &deep), Err(NotPassed::Held));
}

#[test]
fn an_event_takes_the_handle_and_one_without_a_value_stays_as_it_came() {
    let (sanitizer, _, _) = guarding();
    sanitizer.ready();
    assert_eq!(stored(&sanitizer, VALUE), folder_event(IN_A_PATH));
    assert_eq!(stored(&sanitizer, "src"), folder_event("src"));
}

/// What a harness gave comes back whole, with words where it cannot be searched to its end, and does
/// not come back at all while the sanitizer is closed.
#[test]
fn what_a_harness_gave_comes_back_only_once_it_was_searched() {
    let (sanitizer, told, _) = guarding();
    let input = |given: &str| {
        let searched = sanitizer.input(given.as_bytes())?;
        Some(String::from_utf8(searched).expect("text"))
    };
    assert_eq!(input("a line"), None, "nothing was read yet");
    sanitizer.ready();
    let line = |word: &str| serde_json::json!({ "cwd": "/srv", "said": word }).to_string();
    assert_eq!(input(&line("nothing")), Some(line("nothing")));
    assert_eq!(input(&line(VALUE)), Some(line(HANDLE)));
    let deep = format!("{VALUE} \\{}", "x5c".repeat(40));
    let withheld = input(&line(&deep)).expect("it was searched");
    assert!(withheld.contains("[withheld") && withheld.contains(r#""cwd":"/srv""#));
    assert!(!withheld.contains("x5c"), "{withheld}");
    told.closes(Some("locked"));
    told.guards(&[]);
    assert!(closed(&sanitizer).is_some());
    assert_eq!(input("a line"), None);
}

/// A part of a text that was searched as a whole passes without another search, and one in which something
/// was masked is held without one. Where the reading does not say it, the body is searched.
#[test]
fn a_part_of_a_text_that_was_searched_is_not_searched_again() {
    let (sanitizer, _, _) = guarding();
    sanitizer.ready();
    let said = |word: &str| serde_json::json!({ "said": word }).to_string();
    let came = format!("[{},{}]", said("a word"), said(VALUE));
    let read = format!("[{},{}]", said("a word"), said(HANDLE));
    let reading = |whole| Reading {
        came: came.as_bytes(),
        read: read.as_bytes(),
        whole,
    };
    let now = Checked::Rewritten(said(HANDLE).into_bytes());
    let cases = [
        (Some(true), said("a word"), Checked::Clean, false),
        (Some(true), said(VALUE), Checked::Held, false),
        (Some(false), said("a word"), Checked::Clean, true),
        (Some(false), said(VALUE), Checked::Held, false),
        (Some(true), said("other words"), Checked::Clean, true),
        (None, said("a word"), Checked::Clean, true),
        (None, said(VALUE), now, true),
    ];
    for (whole, body, checked, searched) in cases {
        let counted = Counted::over(&sanitizer);
        let passes = Searched {
            reading: whole.map(reading),
            sanitizer: &counted,
        };
        assert_eq!(passes.check(At::Stored {}, body.as_bytes()), checked);
        let bytes = if searched { body.len() } else { 0 };
        assert_eq!(counted.bytes(), bytes, "whole {whole:?}: {body}");
    }
    // A home without a sanitizer passes nothing of which no reading speaks.
    let passes = Searched {
        reading: None,
        sanitizer: &NoSanitizer,
    };
    assert_eq!(passes.check(At::Stored {}, b"a word"), Checked::Unchecked);
}

/// What stands between two values ends the first one for none of the searches.
#[test]
fn two_values_side_by_side_are_both_found() {
    let (sanitizer, told, _) = guarding();
    let (one, other) = ("planted0value0one", "planted1value1two");
    told.guards(&[("vault:acme/one", one), ("vault:acme/two", other)]);
    sanitizer.ready();
    for between in ["", "=", "==", "-", ".", "/", "+", "=Bearer ", "==Bearer "] {
        for text in [
            format!("Bearer {one}{between}{other} and more"),
            format!("Bearer {other}{between}{one} and more"),
        ] {
            let body = serde_json::json!({ "said": text }).to_string();
            let now = passes(&sanitizer, &body).expect("an open vault");
            assert!(!now.contains(one) && !now.contains(other), "{between:?}");
            for named in ["vault:acme/one", "vault:acme/two"] {
                assert!(now.contains(named), "{named} with {between:?}: {now}");
            }
        }
    }
}

/// Whoever looks twice tells by the values themselves whether the vault changed between the two.
#[test]
fn the_values_are_the_same_ones_until_the_vault_changes() {
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    let look = || sanitizer.values().expect("an open vault");
    let first = look();
    assert!(Arc::ptr_eq(&first, &look()));
    told.guards(&[(HANDLE, VALUE), ("vault:acme/api", "planted-second-value")]);
    sanitizer.ready();
    let second = look();
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(Arc::ptr_eq(&second, &look()));
    // Those of the vault before it are kept by nobody else.
    assert_eq!(Arc::strong_count(&first), 1);
    // So are those of a vault that was never read.
    let (sanitizer, told, _) = guarding();
    told.closes(Some("locked"));
    sanitizer.ready();
    let look = || match sanitizer.known() {
        super::Known::Before { values, .. } => values.expect("the patterns at the least"),
        super::Known::Now(_) => panic!("a locked vault is read"),
    };
    assert!(Arc::ptr_eq(&look(), &look()));
}

/// A job of thousands of events looks at the vault once: a change of it is seen by the next job.
#[test]
fn a_job_keeps_the_values_of_the_time_at_which_it_took_them() {
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    let job = sanitizer.values().expect("the values of the vault");
    told.guards(&[]);
    sanitizer.ready();
    assert_eq!(masked(&job, folder_event(VALUE)), folder_event(IN_A_PATH));
    assert_eq!(stored(&sanitizer, VALUE), folder_event(VALUE));
}

#[test]
fn the_matcher_is_made_once_and_again_where_the_vault_changed() {
    let (sanitizer, told, clock) = guarding();
    assert_eq!(told.made(), 0);
    for _ in 0..3 {
        clock.advance(Duration::from_millis(AGAIN_MS as u64).expect("a duration"));
        assert_eq!(passes(&sanitizer, VALUE), Ok(HANDLE.to_owned()));
    }
    assert_eq!(told.made(), 1);
    told.guards(&[(HANDLE, "another planted one")]);
    assert_eq!(
        passes(&sanitizer, "another planted one"),
        Ok(HANDLE.to_owned())
    );
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
    assert_eq!(told.made(), 2);
}

#[test]
fn a_closed_sanitizer_stores_no_body_and_says_why() {
    let (sanitizer, told, clock) = guarding();
    told.closes(Some("the key is out of reach"));
    assert_eq!(passes(&sanitizer, "a line"), Err(NotPassed::Unchecked));
    assert_eq!(
        sanitizer.check(At::Stored {}, VALUE.as_bytes()),
        Checked::Unchecked
    );
    assert_eq!(
        closed(&sanitizer),
        Some(Closed("the key is out of reach".to_owned()))
    );
    assert_eq!(stored(&sanitizer, "src"), folder_event("src"));
    // It asks no more until the time is over, and then once more.
    told.closes(None);
    clock.advance(Duration::from_millis(AGAIN_MS as u64 - 1).expect("a duration"));
    assert!(closed(&sanitizer).is_some());
    assert_eq!(told.made(), 1);
    clock.advance(Duration::from_millis(1).expect("a duration"));
    assert_eq!(closed(&sanitizer), None);
    assert_eq!(told.made(), 2);
    assert_eq!(passes(&sanitizer, VALUE), Ok(HANDLE.to_owned()));
}

/// The store of the system does not answer. No job waits for it: a body is unchecked, an event is
/// checked against the values from before, and the matcher is made once however many ask.
#[test]
fn a_job_does_not_wait_for_a_vault_that_does_not_answer() {
    let (sanitizer, told, _) = guarding();
    let unread = Some(Closed(READING.to_owned()));
    {
        let _silent = told.answers.lock();
        let job = sanitizer.clone();
        let asked = move || (job.closed(), stored(&job, VALUE));
        let (closed, text) = within("a job waits for the vault", asked);
        assert_eq!(closed, unread);
        assert_eq!(text, folder_event(VALUE));
    }
    assert_eq!(passes(&sanitizer, VALUE), Ok(HANDLE.to_owned()));
    let made = told.made();
    let silent = told.answers.lock();
    told.guards(&[(HANDLE, "another planted one")]);
    // One that waits for the matcher stands on a thread of its own, as a request does.
    let waits = std::thread::spawn({
        let sanitizer = sanitizer.clone();
        move || sanitizer.ready()
    });
    told.is_read_after(made);
    for _ in 0..3 {
        let job = sanitizer.clone();
        let asked = move || {
            let body = job.check(At::Stored {}, b"a line");
            (job.closed(), body, stored(&job, VALUE))
        };
        let (closed, body, text) = within("a job waits for the vault", asked);
        assert_eq!((closed, body), (unread.clone(), Checked::Unchecked));
        assert_eq!(text, folder_event(IN_A_PATH));
    }
    // While one makes the matcher, no look begins a thread that would wait beside it.
    let job = sanitizer.clone();
    let looks = move || (0..200).filter_map(|_| job.closed()).count();
    assert_eq!(within("a job waits for the vault", looks), 200);
    assert_eq!(lock(&sanitizer.0.making).runs, 1);
    drop(silent);
    waits.join().expect("the vault answered");
    assert_eq!(told.made(), made + 1);
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
}

/// Where nobody waits for the matcher, the look of a job alone has a vault that changed read.
#[test]
fn a_job_that_finds_the_vault_changed_has_it_read() {
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    let made = told.made();
    told.guards(&[]);
    assert_eq!(sanitizer.closed(), Some(Closed(READING.to_owned())));
    told.is_read_after(made);
    // This one waits for the thread that makes it, and makes none itself.
    sanitizer.ready();
    assert_eq!((sanitizer.closed(), told.made()), (None, made + 1));
}

/// A closed one that is tried again says why it is closed until the vault answers, and not that the
/// vault changed.
#[test]
fn a_closed_sanitizer_says_why_while_it_is_tried_again() {
    let (sanitizer, told, clock) = guarding();
    told.closes(Some("the key is out of reach"));
    let why = closed(&sanitizer);
    assert_eq!(why, Some(Closed("the key is out of reach".to_owned())));
    let silent = told.answers.lock();
    clock.advance(Duration::from_millis(AGAIN_MS as u64).expect("a duration"));
    let job = sanitizer.clone();
    assert_eq!(
        within("a job waits for the vault", move || job.closed()),
        why
    );
    drop(silent);
}

/// Whoever takes a text in waits for a store that hangs no longer than the limit, and nobody waits again
/// for the vault as it was then. The person is told that the store does not answer.
#[test]
fn a_store_that_does_not_answer_is_waited_for_once() {
    let (sanitizer, told, clock) = guarding();
    let silent = told.answers.lock();
    let hasty = over(&told, &clock, std::time::Duration::ZERO);
    assert_eq!(hasty.closed(), Some(Closed(READING.to_owned())));
    hasty.ready();
    assert_eq!(hasty.closed(), Some(Closed(SILENT.to_owned())));
    assert_eq!(lock(&hasty.0.making).late, Some(told.mark()));

    // One that would wait for long does not where another waited in vain.
    lock(&sanitizer.0.making).late = Some(told.mark());
    let next = sanitizer.clone();
    let after = within("one waits once more", move || closed(&next));
    assert_eq!(after, Some(Closed(SILENT.to_owned())));
    told.guards(&[(HANDLE, "another planted one")]);
    assert_eq!(sanitizer.closed(), Some(Closed(READING.to_owned())));
    drop(silent);
    assert_eq!(closed(&sanitizer), None);
}

/// A person who changes the vault while a store hangs is heard, and the answer that comes late, of
/// the vault as it was, changes nothing.
#[test]
fn a_change_is_read_while_an_earlier_reading_hangs() {
    let (sanitizer, told, _) = guarding();
    let silent = told.answers.lock();
    let hangs = std::thread::spawn({
        let sanitizer = sanitizer.clone();
        move || sanitizer.ready()
    });
    told.is_read_after(0);
    told.guards(&[]);
    let next = sanitizer.clone();
    let after = within("the change waits for the store", move || closed(&next));
    assert_eq!(after, None);
    drop(silent);
    hangs.join().expect("the store answered");
    read_by(&sanitizer, 0);
    assert_eq!((sanitizer.closed(), told.made()), (None, 2));
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
}

/// One that ends says nothing of the next one, which still reads: no job begins a third.
#[test]
fn an_earlier_reading_that_ends_leaves_the_later_one_be() {
    let (sanitizer, told, _) = guarding();
    let reads = |made| {
        let sanitizer = sanitizer.clone();
        let reads = std::thread::spawn(move || sanitizer.ready());
        told.is_read_after(made);
        reads
    };
    let (first, second) = (lock(&told.answers), lock(&told.of_two));
    let earlier = reads(0);
    told.guards(&[(HANDLE, "another planted one"), ("vault:b/c", VALUE)]);
    let later = reads(1);
    drop(first);
    read_by(&sanitizer, 1);
    assert_eq!(sanitizer.closed(), Some(Closed(READING.to_owned())));
    let making = lock(&sanitizer.0.making);
    assert_eq!((making.runs, making.reads.is_some()), (1, true));
    drop((making, second));
    for reads in [earlier, later] {
        reads.join().expect("the store answered");
    }
    assert_eq!((sanitizer.closed(), told.made()), (None, 2));
}

/// A change that comes while the vault is read is read as well, whatever the first reading found.
#[test]
fn a_change_during_the_reading_has_it_read_again() {
    let (sanitizer, told, _) = guarding();
    let silent = told.answers.lock();
    let reads = std::thread::spawn({
        let sanitizer = sanitizer.clone();
        move || sanitizer.ready()
    });
    told.is_read_after(0);
    told.guards(&[(HANDLE, "another planted one")]);
    drop(silent);
    reads.join().expect("the store answered");
    assert_eq!((sanitizer.closed(), told.made()), (None, 2));
    assert_eq!(
        passes(&sanitizer, "another planted one"),
        Ok(HANDLE.to_owned())
    );
}

/// A vault that changes under each reading holds nobody up for good: a body is then withheld, and passes
/// once the vault rests.
#[test]
fn a_vault_that_never_rests_is_not_waited_for_without_end() {
    let (sanitizer, told, _) = guarding();
    told.restless.store(true, Ordering::Relaxed);
    let waits = sanitizer.clone();
    within("the wait has no end", move || waits.ready());
    assert_eq!(told.made() as u64, OVERTAKEN);
    assert_eq!(sanitizer.closed(), Some(Closed(READING.to_owned())));
    read_by(&sanitizer, 0);
    told.restless.store(false, Ordering::Relaxed);
    assert_eq!(passes(&sanitizer, VALUE), Ok(HANDLE.to_owned()));
}

/// Each change of a vault whose store hangs keeps one thread more, up to a few.
#[test]
fn no_more_than_a_few_read_a_vault_that_does_not_answer() {
    let (sanitizer, told, _) = guarding();
    let silent = told.answers.lock();
    let reads: Vec<_> = (0..MAKES)
        .map(|made| {
            told.guards(&[(HANDLE, VALUE)]);
            let sanitizer = sanitizer.clone();
            let reads = std::thread::spawn(move || sanitizer.ready());
            told.is_read_after(made);
            reads
        })
        .collect();
    told.guards(&[(HANDLE, "another planted one")]);
    let next = sanitizer.clone();
    let after = within("a job waits for the vault", move || next.closed());
    assert_eq!(after, Some(Closed(READING.to_owned())));
    assert_eq!(
        (told.made(), lock(&sanitizer.0.making).runs),
        (MAKES, MAKES)
    );
    drop(silent);
    for read in reads {
        read.join().expect("the store answered");
    }
    assert_eq!(
        passes(&sanitizer, "another planted one"),
        Ok(HANDLE.to_owned())
    );
}

/// A making that stops on a fault closes the sanitizer as any reason does, and is not run into again
/// by the next look.
#[test]
fn a_fault_of_the_making_closes_it_until_it_is_tried_again() {
    let (sanitizer, told, clock) = guarding();
    assert_eq!(closed(&sanitizer), None);
    told.closes(Some(FAULT));
    told.guards(&[(HANDLE, VALUE)]);
    for _ in 0..3 {
        assert_eq!(closed(&sanitizer), Some(Closed(FAULT.to_owned())));
    }
    assert_eq!(told.made(), 2);
    assert_eq!(stored(&sanitizer, VALUE), folder_event(IN_A_PATH));
    told.closes(None);
    clock.advance(Duration::from_millis(AGAIN_MS as u64).expect("a duration"));
    assert_eq!(closed(&sanitizer), None);
}

/// A store that says no only after a long time is asked again once the time is over since its answer.
#[test]
fn a_closed_sanitizer_waits_from_the_answer_on() {
    let (sanitizer, told, clock) = guarding();
    told.closes(Some("locked"));
    let silent = told.answers.lock();
    let asks = std::thread::spawn({
        let sanitizer = sanitizer.clone();
        move || sanitizer.ready()
    });
    told.is_read_after(0);
    clock.advance(Duration::from_millis(3 * AGAIN_MS as u64).expect("a duration"));
    drop(silent);
    asks.join().expect("the store answered");
    assert_eq!(closed(&sanitizer), Some(Closed("locked".to_owned())));
    assert_eq!(told.made(), 1);
}

#[test]
fn a_clock_that_was_set_back_does_not_keep_it_closed() {
    let (sanitizer, told, clock) = guarding();
    clock.set(at(1_000_000));
    told.closes(Some("locked"));
    assert!(closed(&sanitizer).is_some());
    told.closes(None);
    clock.set(at(1));
    assert_eq!(closed(&sanitizer), None);
}

#[test]
fn a_closed_sanitizer_still_masks_an_event_by_the_values_it_had() {
    let (sanitizer, told, _) = guarding();
    assert_eq!(closed(&sanitizer), None);
    told.closes(Some("locked"));
    told.guards(&[]);
    assert!(closed(&sanitizer).is_some());
    assert_eq!(stored(&sanitizer, VALUE), folder_event(IN_A_PATH));
    assert_eq!(passes(&sanitizer, "a line"), Err(NotPassed::Unchecked));
}

/// A job learns with its values why they are not those that the vault guards now, so that what passed
/// against the older ones can be said.
#[test]
fn a_job_is_told_that_its_values_are_older_than_the_vault() {
    let (sanitizer, told, _) = guarding();
    let reading = Some(READING.to_owned());
    let silent = told.answers.lock();
    assert_eq!(known(&sanitizer), (false, reading.clone()));
    drop(silent);
    sanitizer.ready();
    assert_eq!(known(&sanitizer), (true, None));
    let silent = told.answers.lock();
    told.guards(&[(HANDLE, "another planted one")]);
    assert_eq!(known(&sanitizer), (true, reading));
    drop(silent);
    sanitizer.ready();
    told.closes(Some("locked"));
    told.guards(&[]);
    sanitizer.ready();
    assert_eq!(known(&sanitizer), (true, Some("locked".to_owned())));
}

/// The matcher of a home without a vault finds nothing. Once a vault stands there that does not open, a
/// job has no values, and not a matcher that calls every text clean.
#[test]
fn a_first_vault_that_does_not_open_leaves_a_job_without_values() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[]);
    sanitizer.ready();
    assert_eq!(known(&sanitizer), (true, None));
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    assert_eq!(known(&sanitizer), (false, Some("locked".to_owned())));
}

/// A secret that no vault holds is found by its form at the doors of the bodies and of the events, and at
/// that of the events also while the vault is closed.
#[test]
fn a_secret_that_no_vault_holds_is_found_by_its_form() {
    // Put together here, so that no search of this repository takes it for a key.
    let token = format!("ghp_{}", "aB3dE6".repeat(6));
    let (sanitizer, told, _) = guarding();
    assert_eq!(
        passes(&sanitizer, &format!("a {token} and {VALUE}")),
        Ok(format!("a [masked: looks like github-token] and {HANDLE}"))
    );
    let written = stored(&sanitizer, &token);
    assert!(!written.contains(&token), "{written}");
    assert!(written.contains("/srv/"), "{written}");
    // The first vault of a home that does not open leaves the patterns, and no body.
    told.guards(&[]);
    sanitizer.ready();
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    assert_eq!(stored(&sanitizer, &token), written);
    assert!(stored(&sanitizer, "plain").contains("/srv/plain"));
    assert_eq!(passes(&sanitizer, "a body"), Err(NotPassed::Unchecked));
}

/// A result that nobody searched keeps the words that are too short to be a value, so the two copies of the
/// least length are one.
#[test]
fn a_word_that_stays_unread_is_shorter_than_any_value() {
    assert_eq!(
        hive_rules::sanitizer::VALUE_LEAST,
        hive_vault::matcher::MIN_LEN
    );
}

/// What Hive sends into a session is said to be clean only where the vault was read now and all of the
/// text was searched.
#[test]
fn a_text_that_hive_sends_is_clean_only_where_all_of_it_was_searched() {
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    let sent = |text: &str| sanitizer.sent_in(None, text);
    assert_eq!(sent("a prompt"), SentIn::Clean);
    assert_eq!(
        sent(&format!("one\nand {VALUE}")),
        SentIn::Found(format!(
            "the value of `{HANDLE}` in line 2 from character 5 on"
        ))
    );
    let deep = format!("{}u0041", "\\".repeat(1 << 18));
    assert!(matches!(sent(&deep), SentIn::CannotLook(why) if why.contains("too many layers")));
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
    sanitizer.ready();
    assert_eq!(sent("a prompt"), SentIn::CannotLook("locked".to_owned()));
    // What is known is told all the same.
    assert!(matches!(sent(VALUE), SentIn::Found(_)));
}

/// The person is told once that it closed, once why it stays closed for another reason, and once that it
/// opened. A vault that is read is news only once somebody waited for it in vain.
#[test]
fn the_person_is_told_once_for_each_change() {
    let (sanitizer, told, clock) = guarding();
    let news = || sanitizer.news(&sanitizer.known());
    let silent = told.answers.lock();
    assert_eq!(news(), None, "it is read");
    lock(&sanitizer.0.making).late = Some(told.mark());
    let long = news().expect("somebody waited in vain");
    assert!(
        long.contains(SILENT) && long.contains("by the patterns alone"),
        "{long}"
    );
    assert_eq!(news(), None);
    drop(silent);
    read_by(&sanitizer, 0);
    assert_eq!(news().as_deref(), Some("the sanitizer is open again"));
    assert_eq!(news(), None);
    for why in ["locked", "the key is out of reach"] {
        told.closes(Some(why));
        told.guards(&[]);
        sanitizer.ready();
        let said = news().expect("it closed");
        assert!(
            said.contains(why) && said.ends_with("checked against the values that were known last"),
            "{said}"
        );
        clock.advance(Duration::from_millis(AGAIN_MS as u64).expect("a duration"));
        sanitizer.ready();
        assert_eq!(news(), None);
    }
    told.closes(None);
    let silent = told.answers.lock();
    told.guards(&[(HANDLE, VALUE)]);
    let _ = sanitizer.known();
    assert_eq!(news(), None, "it is read once more");
    drop(silent);
    sanitizer.ready();
    assert_eq!(news().as_deref(), Some("the sanitizer is open again"));
    assert_eq!(news(), None);
}

/// Where jobs alone ask, nobody waits, and that a store hangs is told by the clock, once. A clock that
/// was set back tells nothing by itself. Nobody waits for longer than a closed one does before it asks
/// again.
#[test]
fn a_reading_that_takes_long_is_told_where_nobody_waits() {
    let wait = i64::try_from(WITHIN.as_millis()).expect("a wait");
    assert!(wait < AGAIN_MS);
    let (told, clock) = (
        Arc::new(Told::default()),
        SimulatedClock::new(at(1_000_000)),
    );
    told.guards(&[(HANDLE, VALUE)]);
    let sanitizer = HomeSanitizer::over(Box::new(Arc::clone(&told)), Arc::new(clock.clone()));
    let silent = told.answers.lock();
    let says = |why: &str| {
        assert_eq!(known(&sanitizer), (false, Some(why.to_owned())));
        sanitizer.news(&sanitizer.known())
    };
    assert_eq!(says(READING), None);
    clock.set(at(1_000_000 + wait));
    assert_eq!(says(READING), None);
    clock.set(at(1));
    assert_eq!(says(READING), None);
    clock.set(at(1 + wait));
    assert_eq!(says(READING), None);
    clock.set(at(2 + wait));
    let long = says(SILENT).expect("it takes long");
    assert!(long.contains(SILENT), "{long}");
    assert_eq!(says(SILENT), None);
    // One that begins now has its own time, and one that finds no place has that of the last.
    for change in 1..=MAKES {
        told.guards(&[(HANDLE, VALUE)]);
        let why = if change < MAKES { READING } else { SILENT };
        if change == MAKES {
            clock.set(at(3 + 2 * wait));
        }
        says(why);
    }
    drop(silent);
    read_by(&sanitizer, 0);
    assert_eq!(closed(&sanitizer), None);
}

/// A closed one waits before it tries again, but not where the vault changed.
#[test]
fn a_change_of_a_closed_vault_is_read_at_once() {
    let (sanitizer, told, _) = guarding();
    told.closes(Some("locked"));
    assert!(closed(&sanitizer).is_some());
    told.closes(None);
    assert!(closed(&sanitizer).is_some(), "the time is not over");
    told.guards(&[(HANDLE, VALUE)]);
    assert_eq!(closed(&sanitizer), None);
}

/// Each file that the matcher is made of is looked at, and the settings that say where its key is, and
/// whether the folders of the vault are there. The vault is opened for the matcher, for which no store
/// of the system asks the person.
#[test]
fn each_file_of_the_vault_is_looked_at_and_nobody_is_asked() {
    let home = Home::new("sanitizer-files").expect("a home of the test");
    let vault_of = VaultOf(home.folder().to_owned());
    let folder = vault::folder(home.folder());
    std::fs::create_dir_all(&folder).expect("the folder of the vault");
    let settings = home.folder().join(vault::SETTINGS);
    // By name, so that none leaves the list of the code unseen.
    let named = [
        "vault.json",
        "handles.json",
        "known.json",
        "key.json",
        "key.txt",
    ];
    let files = named.iter().map(|name| folder.join(name)).chain([settings]);
    let mut marks = vec![vault_of.mark()];
    for file in files {
        std::fs::write(&file, "one").expect("the file is written");
        let mark = vault_of.mark();
        assert!(!marks.contains(&mark), "{}", file.display());
        marks.push(mark);
    }
    for name in ["files", "grants"] {
        std::fs::create_dir(folder.join(name)).expect("a folder of the vault");
        let mark = vault_of.mark();
        assert!(!marks.contains(&mark), "{name}");
        marks.push(mark);
        // What comes in one changes its time, and is no change of the vault. The clock of a disk can be
        // too slow to tell the two apart here, and Windows opens no folder to set its time.
        std::fs::write(folder.join(name).join("one"), "one").expect("a file in it");
        if cfg!(unix) {
            std::fs::File::open(folder.join(name))
                .and_then(|inside| inside.set_modified(std::time::UNIX_EPOCH))
                .expect("the time of the folder is set");
        }
    }
    assert_eq!(marks.last(), Some(&vault_of.mark()));
    let mut asked = None;
    let made = vault_of.matcher_of(|_, by| {
        asked = Some(by);
        Ok(None)
    });
    assert_eq!((made.is_err(), asked), (true, Some(By::Matcher)));
}

/// Whatever a vault writes after its id says that one stood in the folder, whichever of it is left. The
/// lock is taken before the id is written, and says nothing.
#[test]
fn what_is_left_of_a_vault_is_no_home_without_one() {
    let home = Home::new("sanitizer-left").expect("a home of the test");
    write_the_ids(home.folder());
    let folder = vault::folder(home.folder());
    crate::vault::files::HomeFiles
        .folder(&folder)
        .expect("the folder of the vault");
    let sanitizer = HomeSanitizer::of(home.folder(), Arc::new(SimulatedClock::new(at(0))));
    std::fs::write(folder.join("vault.lock"), "").expect("the lock");
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
    let files = ["handles.json", "known.json", "key.json", "key.txt"];
    for name in files.iter().chain(&["files", "grants"]) {
        let left = folder.join(name);
        if files.contains(name) {
            std::fs::write(&left, "").expect("a file of the vault");
        } else {
            crate::vault::files::HomeFiles
                .folder(&left)
                .expect("a folder of the vault");
        }
        assert_eq!(closed(&sanitizer), Some(Closed(LOST.to_owned())), "{name}");
        let body = passes(&sanitizer, VALUE);
        assert_eq!(body, Err(NotPassed::Unchecked), "{name}");
        if files.contains(name) {
            std::fs::remove_file(&left).expect("the file goes");
        } else {
            std::fs::remove_dir(&left).expect("the folder goes");
        }
        assert_eq!(closed(&sanitizer), None, "{name}");
    }
}

/// A file of the vault is another where its length, its time or its id is, and one that is not there
/// is none. One that the system does not let anybody look at is neither.
#[test]
fn a_file_that_changed_in_any_way_is_another() {
    let home = Home::new("sanitizer-seen").expect("a home of the test");
    let (file, other) = (home.folder().join("known.json"), home.folder().join("new"));
    let since = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let written = |file: &std::path::Path, text: &str, later: u64| {
        std::fs::write(file, text).expect("the file is written");
        std::fs::File::options()
            .write(true)
            .open(file)
            .and_then(|file| file.set_modified(since + std::time::Duration::from_secs(later)))
            .expect("the time of the file is set");
    };
    assert_eq!(seen(&file), None);
    let no_name = std::path::Path::new("no\0name");
    assert!(seen(no_name).is_some() && seen(no_name) == seen(no_name));
    written(&file, "one", 0);
    let first = seen(&file);
    assert!(first.is_some());
    assert_eq!(seen(&file), first);
    written(&file, "two", 1);
    assert_ne!(seen(&file), first, "of the same length, and written later");
    written(&file, "three", 0);
    assert_ne!(seen(&file), first, "of another length");
    written(&file, "one", 0);
    assert_eq!(seen(&file), first);
    written(&other, "two", 0);
    std::fs::rename(&other, &file).expect("the other takes its name");
    // Windows can give a file that takes a name the time at which the one before it was made.
    if cfg!(unix) {
        assert_ne!(seen(&file), first, "of the same length and time");
    }
}

/// Over the vault of a home: none yet, then one with a value, then one whose value was taken out,
/// each seen by the next text.
#[test]
fn it_follows_the_vault_of_its_home() {
    let home = Home::new("sanitizer").expect("a home of the test");
    let folder = home.folder();
    write_the_ids(folder);
    let sanitizer = HomeSanitizer::of(folder, Arc::new(SimulatedClock::new(at(0))));
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
    assert!(!vault::folder(folder).exists(), "a text makes no vault");

    guards_the_value(folder);
    assert_eq!(closed(&sanitizer), None);
    assert_eq!(passes(&sanitizer, VALUE), Ok(HANDLE.to_owned()));

    // Its id gone, no vault stands, and that is not a home without one.
    let (id, away) = (
        vault::folder(folder).join("vault.json"),
        folder.join("away"),
    );
    std::fs::rename(&id, &away).expect("the id goes");
    assert_eq!(closed(&sanitizer), Some(Closed(LOST.to_owned())));
    assert_eq!(stored(&sanitizer, VALUE), folder_event(IN_A_PATH));
    std::fs::rename(&away, &id).expect("the id is back");
    assert_eq!(closed(&sanitizer), None);

    // Settings that do not read say nothing of where the key is.
    let settings = folder.join(vault::SETTINGS);
    std::fs::write(&settings, "system = 7\n").expect("vault.toml");
    assert!(closed(&sanitizer).is_some());
    assert_eq!(stored(&sanitizer, VALUE), folder_event(IN_A_PATH));
    std::fs::write(&settings, "system = \"none\"\n").expect("vault.toml");
    assert_eq!(closed(&sanitizer), None);

    // The prints gone, the vault stands and has no matcher.
    std::fs::remove_file(vault::folder(folder).join("known.json")).expect("the prints go");
    assert!(closed(&sanitizer).is_some_and(|why| why.0 != LOST));
    assert_eq!(passes(&sanitizer, "a line"), Err(NotPassed::Unchecked));

    // A person who takes the whole vault away has none.
    std::fs::remove_dir_all(vault::folder(folder)).expect("the vault goes");
    assert_eq!(passes(&sanitizer, VALUE), Ok(VALUE.to_owned()));
}

/// A folder that the system does not let the daemon look at is not a home without a vault.
#[cfg(unix)]
#[test]
fn a_vault_that_cannot_be_looked_at_is_closed() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = Home::new("sanitizer-shut").expect("a home of the test");
    let within = vault::folder(home.folder());
    std::fs::create_dir_all(&within).expect("the folder of the vault");
    let mode = |bits| {
        let mode = std::fs::Permissions::from_mode(bits);
        std::fs::set_permissions(home.folder(), mode).expect("the mode of the home");
    };
    mode(0o000);
    // The system lets the user root look at everything.
    let shut = std::fs::metadata(&within).is_err();
    let sanitizer = HomeSanitizer::of(home.folder(), Arc::new(SimulatedClock::new(at(0))));
    let why = closed(&sanitizer);
    mode(0o700);
    assert_eq!(why.is_some(), shut, "{why:?}");
}
