//! A daemon over a store in whose file the texts of some rows of the log were overwritten, as a disk
//! or another program would do it, and the head of one (`hive_store::sqlite::damaged`). SQLite
//! calls the file damaged for that head, so the daemon makes a new one of what reads
//! (`hive_store::sqlite::anew`), and serves the whole log: each such row is an unread event at its
//! place in it, with what the row says of its envelope, and every other event is the one that was
//! appended. `hive db check` names the rows, and
//! `hive db backup` beside the daemon makes a copy that opens, and says how many do not read.
//!
//! The test writes the store before it starts the daemon in the home, and changes the bytes of its
//! closed file, so it needs no word of SQLite.

use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive_api::contract::live::{EventItem, EventPage};
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::contract::{Reader as _, Writer as _};
use hive_store::sqlite::anew;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::{FILE, SqliteStore};
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::cli::client::Client;
use crate::cli::words::Streams;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::kept;
use crate::daemon::listen::{Config, serve, start};

/// The bound of an answer and of the stop of the daemon, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(60);

/// The events of the log.
const EVENTS: usize = 64;

/// The changes whose texts are overwritten, each with the bytes that its second half then holds.
const DAMAGED: [(usize, u8); 3] = [(7, 0), (30, b' '), (51, 0xFF)];

/// The change of which the start of the row is overwritten with zeros, up to its text: the places of its
/// columns and its change go with it.
const HEADLESS: usize = 40;

/// The store of a home.
fn store_in(home: &Path) -> SqliteStore {
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9))
        .expect("a seeded source never fails");
    SqliteStore::open(home, made, &Roots::default(), Pause::none())
        .unwrap_or_else(|error| panic!("the store opens: {error}"))
        .store
}

/// Writes a store that holds `texts` into `home`, closes it, and overwrites the second half of the
/// text of each change of [`DAMAGED`] in its file, and the start of the row of [`HEADLESS`].
fn damaged_store(home: &Path, texts: &[String]) {
    let mut store = store_in(home);
    store.append(texts.to_vec()).expect("the texts are taken");
    store.close().expect("the store closes");
    let file = home.join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file of the store reads");
    for (change, fill) in DAMAGED {
        let text = texts[change - 1].as_bytes();
        // A page that was split may hold a text that it held before as well.
        let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
            .filter(|(_, window)| *window == text)
            .map(|(at, _)| at)
            .collect();
        assert!(!places.is_empty(), "the text of {change} is in the file");
        for at in places {
            bytes[at + text.len() / 2..at + text.len()].fill(fill);
        }
    }
    let text = texts[HEADLESS - 1].as_bytes();
    let id = field(&texts[HEADLESS - 1], "id");
    let id: Uuid = serde_json::from_value(id).expect("an id");
    let starts: Vec<usize> = (bytes.windows(text.len()).enumerate())
        .filter(|(_, window)| *window == text)
        .map(|(at, _)| at)
        .collect();
    for at in starts {
        let before = &bytes[at - 300..at];
        let id = before
            .windows(16)
            .rposition(|window| window == id.as_bytes());
        // The length of the row, its change, and a head of 16 bytes stand before the first column.
        let start = at - 300 + id.expect("the id stands before the text") - 19;
        assert_eq!(usize::from(bytes[start + 2]), HEADLESS);
        bytes[start..at].fill(0);
    }
    std::fs::write(&file, &bytes).expect("the file of the store is written");
}

fn field(text: &str, name: &str) -> Value {
    serde_json::from_str::<Value>(text).expect("a text is JSON")[name].clone()
}

#[test]
fn a_daemon_over_damaged_rows_starts_and_serves_every_event_of_the_log() {
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(EVENTS);
    let home = Home::new("db-damaged").expect("a home of the kit");
    damaged_store(home.folder(), &texts);
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    kept::keep_a_port_of_the_system(home.folder(), at).expect("a port of its own");
    let started = start(
        &Config {
            home: home.folder().to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        },
        Arc::new(SimulatedClock::new(at)),
        Arc::new(SeededEntropy::new(7)),
        Diagnostics::new().0,
    )
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let (stop, stops) = tokio::sync::oneshot::channel::<()>();
    let (ended, end) = mpsc::channel();
    let serving = thread::spawn(move || {
        let served = serve(started, async move {
            let _ = stops.await;
        });
        let _ = ended.send(served);
    });
    let client = Client::find(home.folder()).unwrap_or_else(|why| panic!("api.json reads: {why}"));
    let asked = |path: &str| -> String {
        let answered = client
            .ask("GET", path, b"", WAIT)
            .unwrap_or_else(|why| panic!("the daemon answers {path}: {why}"));
        let body = String::from_utf8_lossy(&answered.body).into_owned();
        assert_eq!(answered.status, 200, "{path}: {body}");
        body
    };
    let body = asked("/v1/events?limit=1000");
    let page: EventPage = serde_json::from_str(&body).expect("a page of events");
    assert!(page.items.len() >= texts.len(), "no event is lost: {body}");
    for (item, (change, text)) in page.items.iter().zip((1..).zip(&texts)) {
        let damaged = change == HEADLESS || DAMAGED.iter().any(|(damaged, _)| *damaged == change);
        match item {
            EventItem::Unread { unread, .. } if damaged => {
                assert_eq!(json!(unread.id), field(text, "id"), "{change}");
                assert_eq!(json!(unread.session), field(text, "session"), "{change}");
                assert_eq!(json!(unread.kind), field(text, "kind"), "{change}");
                assert_eq!(field(&unread.text, "row_damaged")["change"], change);
            }
            EventItem::Read { event, .. } if !damaged => {
                assert_eq!(field(event.as_str(), "id"), field(text, "id"), "{change}");
            }
            // The sample holds events of a later build, which are given as they came.
            EventItem::Unread { unread, .. } if !damaged => {
                assert_eq!(&unread.text, text, "{change}");
            }
            other => panic!("the change {change} is given as {other:?}"),
        }
    }
    // The event by its id, and the views that rest on the log.
    for change in DAMAGED
        .map(|(change, _)| change)
        .into_iter()
        .chain([HEADLESS])
    {
        let id = field(&texts[change - 1], "id");
        let id = id.as_str().expect("an id");
        assert!(asked(&format!("/v1/events/{id}")).contains("row_damaged"));
    }
    for view in ["sessions", "runs", "agents", "tasks", "cost"] {
        asked(&format!("/v1/{view}"));
    }
    // A copy made beside the daemon opens in another home as the store that it was, damaged as it is.
    let other = Home::new("db-damaged-copy").expect("a home of the kit");
    let into = other.folder().join(FILE);
    let (mut said, mut errors) = (Vec::new(), Vec::new());
    let words = ["backup", into.to_str().expect("the name is UTF-8")];
    let code = super::run(
        home.folder(),
        &words,
        &mut Streams {
            input: &mut std::io::empty(),
            output: &mut said,
            errors: &mut errors,
        },
    );
    let errors = String::from_utf8(errors).expect("the errors are UTF-8");
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(
        errors,
        "hive db backup: at least 4 rows of the log do not read, in the copy as in the database (`hive db check` names them). Keep the backup that you made before: it may hold them whole\n"
    );
    let copy = store_in(other.folder());
    let counts = copy.counts().expect("the copy says its counts");
    assert!(counts.held >= EVENTS as u64, "{counts:?}");
    copy.close().expect("the copy closes");
    let _ = stop.send(());
    let served = end.recv_timeout(WAIT);
    assert!(matches!(served, Ok(Ok(()))), "it ends well: {served:?}");
    serving.join().expect("the thread of the daemon ends");
    // The events that the start wrote came after the damage, and what was left of the rows is as it was. The one without its
    // head has a row with what the indexes say of it.
    let (mut said, mut errors) = (Vec::new(), Vec::new());
    let code = super::run(
        home.folder(),
        &["check"],
        &mut Streams {
            input: &mut std::io::empty(),
            output: &mut said,
            errors: &mut errors,
        },
    );
    let said = String::from_utf8(said).expect("the output is UTF-8");
    assert_eq!(code, ExitCode::FAILURE, "{said}");
    assert!(said.contains("\n4 rows of the log do not read: "), "{said}");
    assert_eq!(said.matches(" does not read: ").count(), 4, "{said}");
    let row = |change: usize, why: &str| {
        let id = field(&texts[change - 1], "id");
        let id = id.as_str().expect("an id");
        let row = format!("wrong: the row of the change {change}, {id}, does not read: {why}");
        assert!(said.contains(&row), "{said}");
    };
    for (change, _) in DAMAGED {
        row(change, "its text is no ");
    }
    row(HEADLESS, "its text is no JSON");
    let kept = anew::kept(home.folder()).expect("the home reads");
    assert_eq!(kept.iter().map(|kept| kept.lost).collect::<Vec<_>>(), [4]);
}
