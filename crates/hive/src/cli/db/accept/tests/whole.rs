//! `hive db accept` against a daemon that this process serves, over a store of a disk whose rows are damaged in the
//! file while no daemon runs: what waits and what was accepted, before and after the word of the person, over
//! starts, and where more is lost since.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, Writer as _};
use hive_store::sqlite::backup::{self, Depth};
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::{FILE, SqliteStore, anew};
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use uuid::Uuid;

use super::*;
use crate::cli::client::Client;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::kept;
use crate::daemon::listen::{Config, serve, start};

/// The bound of an answer and of the stop of the daemon, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(60);

/// The bytes of a page of the store.
const PAGE: usize = 4_096;

/// A home whose log holds the events of a sample.
struct Lost {
    home: Home,
    texts: Vec<String>,
    /// How often it was served: each daemon draws other ids.
    served: Cell<u64>,
}

/// A daemon that serves it, until it is dropped.
struct Served {
    client: Client,
    /// What its start said.
    said: String,
    /// What it says from then on.
    queue: Queue,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    end: mpsc::Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Lost {
    /// The first events of the sample, and then the end of their one session where it `ended`.
    fn new(name: &str, ended: bool) -> Self {
        Self::of(name, 64, ended)
    }

    /// The same of so many `events`.
    fn of(name: &str, events: usize, ended: bool) -> Self {
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(events);
        if ended {
            // The last event of each session that has no end.
            let mut last = BTreeMap::new();
            for event in texts.iter().map(|text| read(text)) {
                match event["session"].as_str() {
                    Some(session) if event["kind"] == "session.ended" => {
                        last.remove(session);
                    }
                    Some(session) => {
                        last.insert(session.to_owned(), event);
                    }
                    None => {}
                }
            }
            for (number, mut end) in (1..).zip(last.into_values()) {
                end["id"] = json!(format!("01b8fbe5-0000-7000-8000-{number:012}"));
                end["kind"] = json!("session.ended");
                end["turn"] = json!(null);
                end["data"] = json!({ "cause": { "kind": "closed" }, "harness_id": null });
                texts.push(end.to_string());
            }
        }
        let home = Home::new(name).expect("a home of the kit");
        kept::keep_a_port_of_the_system(home.folder(), at()).expect("a port of its own");
        let lost = Self {
            home,
            texts,
            served: Cell::new(10),
        };
        let mut store = lost.store();
        (store.append(lost.texts.clone())).expect("the texts are taken");
        store.close().expect("the store closes");
        lost
    }

    /// The store, while no daemon runs.
    fn store(&self) -> SqliteStore {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
        let made = made.expect("a seeded source never fails");
        let folder = self.home.folder();
        let opened = SqliteStore::open(folder, made, &Roots::default(), Pause::none());
        opened.expect("the store opens").store
    }

    /// The program ended without closing the store, as where the power went.
    fn stops_at_once(&self) {
        drop(self.store());
    }

    /// One lowest page of `index` holds nothing but zeros, and it is one on which no entry of a new event has its place.
    fn loses_a_page_of(&self, index: &str) {
        let of = |field: &str| -> BTreeSet<Vec<u8>> {
            let values = self.texts.iter().map(|text| read(text)[field].take());
            let values = values.filter_map(|value| value.as_str().map(str::to_owned));
            let bytes = values.map(|value| match field {
                "kind" => value.into_bytes(),
                _ => value.parse::<Uuid>().expect("an id").into_bytes().to_vec(),
            });
            bytes.collect()
        };
        let names = of(match index {
            "kinds" => "kind",
            "ids" => "id",
            "runs" => "run",
            _ => "session",
        });
        self.changes_the_file(|bytes| {
            let two =
                |page: &[u8], at: usize| usize::from(page[at]) << 8 | usize::from(page[at + 1]);
            // The name and the change of each of its entries, where it is a page of that index: each cell begins with
            // its length and its header, which begins with its own length and ends with the type of the change.
            let entries = |page: &[u8]| -> Option<Vec<(Vec<u8>, u64)>> {
                let cells = (page[0] == 10)
                    .then(|| two(page, 3))
                    .filter(|cells| *cells > 1)?;
                let of = |cell: usize| {
                    let at = two(page, 8 + 2 * cell) + 1;
                    let header = &page[at..at + usize::from(page[at])];
                    let rest = &page[at + header.len()..];
                    let is_it = |name: &&Vec<u8>| rest.starts_with(name);
                    let name = names.iter().filter(is_it).max_by_key(|name| name.len())?;
                    // SQLite says the number 1 by its type alone.
                    let wide = match header.last()? {
                        9 => return Some((name.clone(), 1)),
                        wide => usize::from(*wide),
                    };
                    let change = rest.get(name.len()..name.len() + wide)?;
                    let change = change
                        .iter()
                        .fold(0, |change, byte| change << 8 | u64::from(*byte));
                    Some((name.clone(), change))
                };
                (0..cells).map(of).collect()
            };
            let pages = bytes.chunks(PAGE).enumerate();
            let pages = pages.filter_map(|(at, page)| Some((at, entries(page)?)));
            let is_free = |of: &[(Vec<u8>, u64)]| match index {
                // No daemon of these tests writes one of these, and none that stands before them in the order.
                "kinds" => of.iter().all(|(kind, _)| kind == b"tool.finished"),
                // The ids of now are later ones than those of the sample.
                "ids" => of.iter().all(|(id, _)| id[0] > 0x10),
                // So are its runs and its sessions.
                _ => true,
            };
            let mut free: Vec<_> = pages.filter(|(_, of)| is_free(of)).collect();
            free.sort_by(|(_, one), (_, other)| one.cmp(other));
            // Where a page is full SQLite parts its entries among those beside it, so it is the one in the middle.
            let page = free.get(free.len() / 2);
            let (at, _) = page.unwrap_or_else(|| panic!("a page of the index of the {index}"));
            bytes[at * PAGE..][..PAGE].fill(0);
        });
    }

    /// The changes of the events of `kind`.
    fn changes(&self, kind: &str) -> Vec<usize> {
        let of = format!("\"kind\":\"{kind}\"");
        let named = (1..).zip(&self.texts);
        let named = named.filter(|(_, text)| text.contains(&of));
        named.map(|(change, _)| change).collect()
    }

    /// Fills the second half of `text` with zeros wherever the file of the store holds it.
    fn damages(&self, text: &str) {
        let file = self.home.folder().join(FILE);
        let mut bytes = std::fs::read(&file).expect("the file of the store reads");
        let text = text.as_bytes();
        let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
            .filter(|(_, window)| *window == text)
            .map(|(at, _)| at)
            .collect();
        assert!(!places.is_empty(), "the text is in the file");
        for at in places {
            bytes[at + text.len() / 2..at + text.len()].fill(0);
        }
        std::fs::write(&file, &bytes).expect("the file of the store is written");
    }

    /// Changes the bytes of the file of the store while no daemon runs.
    fn changes_the_file(&self, change: impl FnOnce(&mut Vec<u8>)) {
        let file = self.home.folder().join(FILE);
        let mut bytes = std::fs::read(&file).expect("the file of the store reads");
        change(&mut bytes);
        std::fs::write(&file, &bytes).expect("the file of the store is written");
    }

    /// Writes `new` in the place of `old`, which is as long, in the text of the change `change`.
    fn alters(&self, change: usize, old: &str, new: &str) {
        let text = &self.texts[change - 1];
        let within = text.find(old).expect("the text holds it");
        assert_eq!(old.len(), new.len());
        self.changes_the_file(|bytes| {
            let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
                .filter(|(_, window)| *window == text.as_bytes())
                .map(|(at, _)| at + within)
                .collect();
            assert!(!places.is_empty(), "the text is in the file");
            for at in places {
                bytes[at..at + new.len()].copy_from_slice(new.as_bytes());
            }
        });
    }

    /// Fills the text of the change `change` with zeros, and what stands before it in its row from its kind on, `kind`.
    fn loses_its_kind(&self, change: usize, kind: &str) {
        let text = self.texts[change - 1].as_bytes();
        self.changes_the_file(|bytes| {
            let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
                .filter(|(_, window)| *window == text)
                .map(|(at, _)| at)
                .collect();
            assert!(!places.is_empty(), "the text is in the file");
            for at in places {
                let mut before = bytes[at - 120..at].windows(kind.len());
                let from = before.rposition(|part| part == kind.as_bytes());
                let from = at - 120 + from.expect("the row names its kind");
                bytes[from..at + text.len()].fill(0);
            }
        });
    }

    /// The index of the kinds loses the first entry of `kind` in its lowest page that holds one, as SQLite takes one out: the
    /// place of the entry is a free block of the page.
    fn hides_one_of(&self, kind: &str) {
        self.hides(kind.as_bytes());
    }

    /// The row of the change `change` loses its head and with it its key, and its text.
    fn loses_its_head(&self, change: usize) {
        let text = self.texts[change - 1].as_bytes();
        self.changes_the_file(|bytes| {
            let places: Vec<usize> = (bytes.windows(text.len()).enumerate())
                .filter(|(_, window)| *window == text)
                .map(|(at, _)| at)
                .collect();
            assert!(!places.is_empty(), "the text is in the file");
            for at in places {
                bytes[at - 90..at + text.len()].fill(0);
            }
        });
    }

    /// The row of the change `change` goes out of the table as SQLite takes one out, its place a free block of the page, and each
    /// index still names it.
    fn loses_its_row(&self, change: usize) {
        let text = self.texts[change - 1].as_bytes();
        self.changes_the_file(|bytes| {
            let has = |part: &[u8]| part.windows(text.len()).any(|part| part == text);
            let mut pages = bytes.chunks_mut(PAGE);
            let page = pages.find(|page| page[0] == 13 && has(page));
            // Its length and its key stand before it, each in as many bytes as have the highest bit, and one more.
            let length = |cell: &[u8]| {
                let wide = |from: usize| {
                    1 + cell[from..]
                        .iter()
                        .take_while(|byte| **byte >= 0x80)
                        .count()
                };
                let header = wide(0);
                let payload = (cell[..header].iter())
                    .fold(0, |all, byte| all << 7 | usize::from(byte & 0x7f));
                header + wide(header) + payload
            };
            loses_a_cell(page.expect("the page of the row"), text, length);
        });
    }

    /// A page of the log in its middle holds nothing but zeros, written in its place, since a daemon has the file open.
    fn loses_a_page_of_the_log_beside_a_daemon(&self) {
        let file = self.home.folder().join(FILE);
        let pages = leaves(&std::fs::read(&file).expect("the file of the store reads"));
        let at = u64::try_from(pages[pages.len() / 2] * PAGE).expect("a place in the file");
        let open = std::fs::OpenOptions::new().write(true).open(&file);
        let mut open = open.expect("the file opens");
        open.seek(SeekFrom::Start(at)).expect("the place is there");
        open.write_all(&[0; PAGE]).expect("the page is written");
    }

    /// The index of the ids lost the event of the change `change`, so an import wrote it a second time, and the log holds it twice.
    fn holds_twice(&self, change: usize) {
        self.hides_the_id_of(change);
        let mut store = self.store();
        let made = store.append(vec![self.texts[change - 1].clone()]);
        let made = made.expect("it is taken");
        assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
        store.close().expect("the store closes");
    }

    /// Three events came again with another text. The index of these lost the entry of the second, and the table holds the
    /// key of the first a second time in the place of the third, so that no index can be made of it.
    fn holds_a_difference_twice(&self) {
        let mut store = self.store();
        for text in self.texts.iter().take(3) {
            let other = text.replacen(r#""data":{"#, r#""data":{"zz":1,"#, 1);
            store.append(vec![other]).expect("it is judged");
        }
        store.close().expect("the store closes");
        let ids: Vec<Uuid> = (self.texts.iter().take(3))
            .map(|text| serde_json::from_value(read(text)["id"].take()).expect("an id"))
            .collect();
        self.changes_the_file(|bytes| {
            let is_of = |page: &[u8], kind: u8| {
                page[0] == kind
                    && page[3..5] == [0, 3]
                    && (ids.iter()).all(|id| page.windows(16).any(|part| part == id.as_bytes()))
            };
            let page = bytes.chunks_mut(PAGE).find(|page| is_of(page, 13));
            let page = page.expect("the page of the table");
            let at = page.windows(16).position(|part| part == ids[2].as_bytes());
            page[at.expect("it is there")..][..16].copy_from_slice(ids[0].as_bytes());
            let page = bytes.chunks_mut(PAGE).find(|page| is_of(page, 10));
            loses_an_entry(page.expect("the page of the index"), ids[1].as_bytes());
        });
    }

    /// The index of the ids loses the entry of an event.
    fn hides_the_id_of(&self, change: usize) {
        let id = read(&self.texts[change - 1])["id"].take();
        let id: uuid::Uuid = serde_json::from_value(id).expect("an id");
        self.hides(id.as_bytes());
    }

    fn hides(&self, name: &[u8]) {
        self.changes_the_file(|bytes| {
            let has = |part: &[u8]| part.windows(name.len()).any(|part| part == name);
            let mut pages = bytes.chunks_mut(PAGE);
            let page = pages.find(|page| page[0] == 10 && has(page));
            loses_an_entry(page.expect("a page of an index names it"), name);
        });
    }

    fn serves(&self) -> Served {
        self.served.set(self.served.get() + 1);
        let (diagnostics, queue) = Diagnostics::new();
        let started = start(
            &Config {
                home: self.home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at())),
            Arc::new(SeededEntropy::new(self.served.get())),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
        let said = queue.taken();
        let (stop, stops) = tokio::sync::oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        let thread = thread::spawn(move || {
            serve(started, async move {
                let _ = stops.await;
            })
            .expect("the daemon ends well");
            let _ = ended.send(());
        });
        let client = Client::find(self.home.folder()).expect("api.json reads");
        Served {
            client,
            said,
            queue,
            stop: Some(stop),
            end,
            thread: Some(thread),
        }
    }
}

impl Served {
    fn asked(&self, path: &str) -> Value {
        let answered = self.client.ask("GET", path, b"", WAIT);
        let answered = answered.unwrap_or_else(|why| panic!("the daemon answers {path}: {why}"));
        assert_eq!(answered.status, 200, "{path}");
        serde_json::from_slice(&answered.body).expect("an answer of JSON")
    }

    /// How many lost events wait, how many were accepted, and the changes of those that wait. The installation gives the
    /// first of these numbers, which a launch carries back, and leaves it out where none waits.
    fn stands(&self) -> (u64, u64, Vec<u64>) {
        let item = self.asked(LIST)["item"].take();
        let number = |of: &Value| of.as_u64().expect("a number");
        let installation = self.asked("/v1/installation");
        let waits = installation.get("unknown_events").map_or(0, number);
        assert_eq!(waits, number(&item["held"]), "{installation}");
        let rows = item["rows"].as_array().expect("rows");
        let rows = rows.iter().map(|row| number(&row["change"])).collect();
        (number(&item["held"]), number(&item["accepted"]), rows)
    }

    /// What a person and a program read of the log: the list of the lost events, every event, and the sessions and the runs.
    fn reads(&self) -> Vec<Value> {
        let lists = [
            LIST,
            "/v1/events?limit=1000",
            "/v1/sessions?limit=100",
            "/v1/runs?limit=100",
        ];
        let items = lists.map(|list| {
            let mut answer = self.asked(list);
            match answer.get("items") {
                Some(items) => items.clone(),
                None => answer["item"].take(),
            }
        });
        items.to_vec()
    }

    /// How many events the log holds, by the read of all of it.
    fn events(&self) -> usize {
        let mut events = 0;
        let mut target = "/v1/events?limit=1000".to_owned();
        loop {
            let page = self.asked(&target);
            events += page["items"].as_array().expect("events").len();
            match page["next"].as_str() {
                Some(next) => {
                    target = format!("/v1/events?limit=1000&after={next}");
                }
                _ => return events,
            }
        }
    }

    /// The person accepts what the list names.
    fn accepts(&self, home: &Path) -> String {
        let (code, output, errors) = Person::new(&[DIGITS]).runs(home, &self.client);
        assert_eq!(code, Code::Done, "{errors}");
        output + &errors
    }

    fn stops(mut self) {
        let _ = self.stop.take().map(|stop| stop.send(()));
        let ended = self.end.recv_timeout(WAIT);
        ended.expect("the daemon ends");
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the thread of the daemon ends");
        }
    }
}

/// Takes the first entry of an index that holds `name` out of its page, whose length stands in its first byte.
fn loses_an_entry(page: &mut [u8], name: &[u8]) {
    loses_a_cell(page, name, |cell| 1 + usize::from(cell[0]));
}

/// Takes the first cell that holds `name` out of its page, as SQLite does: its place is a free block. Each cell is as long as `length`
/// says of the bytes from it on.
fn loses_a_cell(page: &mut [u8], name: &[u8], length: impl Fn(&[u8]) -> usize) {
    let has = |part: &[u8]| part.windows(name.len()).any(|part| part == name);
    let two = |at: usize| usize::from(page[at]) << 8 | usize::from(page[at + 1]);
    assert_eq!(two(1), 0, "the page has no free block yet");
    let cells = two(3);
    let length = |cell: usize| length(&page[cell..]);
    let entry = (0..cells).map(|at| (at, two(8 + 2 * at)));
    let mut entry = entry.filter(|(_, cell)| has(&page[*cell..][..length(*cell)]));
    let (at, cell) = entry.next().expect("the index names it");
    let length = length(cell);
    page.copy_within(10 + 2 * at..8 + 2 * cells, 8 + 2 * at);
    for (at, of) in [(3, cells - 1), (1, cell), (cell, 0), (cell + 2, length)] {
        let of = u16::try_from(of).expect("a place in the page");
        page[at..at + 2].copy_from_slice(&of.to_be_bytes());
    }
}

/// The text of an event as JSON.
fn read(text: &str) -> Value {
    serde_json::from_str(text).expect("a text is JSON")
}

/// Some days after the sample.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_894_233_600_000).expect("a time")
}

/// The word covers the rows that the person read, over a start too. A row that is lost after it waits anew, and only that
/// one is asked about. Where the event of the word is itself lost, what it covered waits again, and so does its row.
#[test]
fn the_word_ends_what_waits_for_the_rows_that_were_read_and_for_no_other() {
    let lost = Lost::new("db-accept", true);
    let home = lost.home.folder();
    // One that says what an agent did counts for nothing.
    let work = lost.changes("tool.called")[0];
    let counts = lost.changes("task.created");
    let [first, second, ..] = counts[..] else {
        panic!("the sample makes two tasks: {counts:?}");
    };
    let number = |change: usize| u64::try_from(change).expect("a change");
    let text = |change: usize| lost.texts[change - 1].as_str();
    lost.damages(text(work));
    lost.damages(text(first));

    let served = lost.serves();
    assert_eq!(served.stands(), (1, 0, vec![number(first)]));
    let said = served.accepts(home);
    assert!(said.contains(&format!("Change {first}\n")), "{said}");
    assert!(!said.contains(&format!("Change {work}\n")), "{said}");
    assert_eq!(served.stands(), (0, 1, vec![]));
    let events = served.asked("/v1/events?limit=1000");
    let events = events["items"].as_array().expect("events").clone();
    let words: Vec<_> = (events.iter())
        .map(|item| &item["event"])
        .filter(|event| event["kind"] == "log.loss_accepted")
        .collect();
    let [word] = words[..] else {
        panic!("one word: {words:?}");
    };
    assert_eq!(word["actor"]["kind"], "person", "{word}");
    assert_eq!(word["data"]["rows"][0]["change"], first, "{word}");
    served.stops();

    // A start after it, over a second damaged row.
    lost.damages(text(second));
    let served = lost.serves();
    assert_eq!(served.stands(), (1, 1, vec![number(second)]));
    let said = served.accepts(home);
    assert!(!said.contains(&format!("Change {first}\n")), "{said}");
    assert_eq!(served.stands(), (0, 2, vec![]));
    served.stops();

    // The first word is lost: its row and the row that it covered wait.
    lost.damages(&format!(
        "\"id\":\"{}\"",
        word["id"].as_str().expect("an id")
    ));
    let served = lost.serves();
    let (held, accepted, rows) = served.stands();
    assert_eq!((held, accepted), (2, 1), "{rows:?}");
    assert!(
        rows.contains(&number(first)) && !rows.contains(&number(second)),
        "{rows:?}"
    );
    served.accepts(home);
    assert_eq!(served.stands(), (0, 3, vec![]));
    served.stops();
}

/// What `hive db check` says in `home` behind the rows that are wrong, and its exit code, which the daemon changes nothing of.
fn check(home: &Path) -> String {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut streams = Streams {
        input: &mut std::io::empty(),
        output: &mut output,
        errors: &mut errors,
    };
    let code = crate::cli::db::run(home, &["check"], &mut streams);
    let text = |bytes| String::from_utf8(bytes).expect("a text");
    let (output, errors) = (text(output), text(errors));
    assert_eq!((code, errors.as_str()), (ExitCode::FAILURE, ""), "{output}");
    let wrong = output.rfind("\nwrong: ").expect("something is wrong") + 1;
    let (_, behind) = output[wrong..].split_once('\n').expect("a line");
    behind.to_owned()
}

/// The check beside a daemon says of two damaged rows which one waits for the person, and that the other told what an agent
/// did. After the word it says that they accepted it. With no daemon it says who knows.
#[test]
fn the_check_says_what_waits_and_after_the_word_that_the_person_accepted_it() {
    let lost = Lost::new("db-check-next", true);
    let home = lost.home.folder();
    lost.damages(&lost.texts[lost.changes("tool.called")[0] - 1]);
    lost.damages(&lost.texts[lost.changes("task.created")[0] - 1]);
    let alone = "no daemon of this home says what of this waits for your word: once it runs, hive db accept shows that\n";
    let work = "1 of these rows told only what an agent did, so nothing waits for it\n";
    assert_eq!(check(home), alone);
    let served = lost.serves();
    let waits = "1 lost event waits for your word: run hive db accept, which shows it and asks\n";
    assert_eq!(check(home), format!("{waits}{work}"));
    served.accepts(home);
    let accepted = "you accepted 1 lost event, so nothing waits for it any more\n";
    assert_eq!(check(home), format!("{accepted}{work}"));
    served.stops();
    let served = lost.serves();
    assert_eq!(check(home), format!("{accepted}{work}"), "after a start");
    served.stops();
}

/// The pages of the table of the events in the file of a store, the first events on the first.
fn leaves(bytes: &[u8]) -> Vec<usize> {
    let holds = |page: &[u8]| page[0] == 13 && page.windows(8).any(|part| part == br#""kind":""#);
    let pages = bytes.chunks(PAGE).enumerate().skip(1);
    let pages = pages.filter(|(_, page)| holds(page));
    pages.map(|(at, _)| at).collect()
}

/// A page of the table of the events is lost on the disk while the daemon runs, which knows nothing of it and lists what it met at
/// its start. The command says what the next start does, as `hive db check` does, and nothing is accepted. After that start one
/// word covers the row that was lost before and each event of the page, and each later start says so too.
#[test]
fn a_page_that_is_lost_beside_a_daemon_is_seen_before_a_word_is_asked() {
    let lost = Lost::of("db-accept-file", 1_500, true);
    let home = lost.home.folder();
    let change = lost.changes("task.created")[0];
    lost.damages(&lost.texts[change - 1]);
    let served = lost.serves();
    let list = served.asked(LIST);
    assert_eq!(served.stands().0, 1, "{list}");
    let events = served.events();
    lost.loses_a_page_of_the_log_beside_a_daemon();

    let (code, output, errors) = Person::new(&[DIGITS]).runs(home, &served.client);
    assert_eq!(code, Code::Failed, "{output}{errors}");
    assert!(flat(&errors).ends_with(AFTER_THE_START), "{errors}");
    let says = "SQLite finds this database damaged, so the next start of the daemon tries to make a new one of what still reads";
    assert!(flat(&output).contains(says), "{output}");
    assert!(check(home).starts_with(says), "{}", check(home));
    assert_eq!(served.asked(LIST), list, "nothing was accepted");
    served.stops();

    let served = lost.serves();
    let kept = anew::kept(home).expect("the home lists");
    let (held, accepted, _) = served.stands();
    assert!(held > 1 && accepted == 0, "{held}");
    // Those that told only what an agent did are lost too, and nothing waits for them.
    let found = backup::check(&home.join(FILE), Depth::Full).expect("the new one is checked");
    let rows = u64::try_from(found.damaged.len()).expect("a number");
    assert!(rows >= held && kept.len() == 1, "{kept:?}");
    assert_eq!(kept[0].lost, rows);
    assert_eq!(served.events(), events, "each event has a row");
    served.accepts(home);
    assert_eq!(served.stands(), (0, held, vec![]));
    served.stops();
    let served = lost.serves();
    assert_eq!(served.stands(), (0, held, vec![]));
    assert_eq!(anew::kept(home).expect("the home lists"), kept);
    served.stops();
}

/// No start makes a new database, since one index alone names a later change, and it goes on with the damaged one. The command says so,
/// shows the list and asks, and the word holds over the next start too.
#[test]
fn a_word_is_taken_and_holds_where_the_start_goes_on_with_a_damaged_database() {
    let lost = Lost::new("db-accept-goes-on", true);
    let home = lost.home.folder();
    lost.damages(&lost.texts[lost.changes("task.created")[0] - 1]);
    let (of, later) = (7_u8, u8::try_from(lost.texts.len() + 9).expect("a byte"));
    let id = read(&lost.texts[usize::from(of) - 1])["id"].take();
    let id: uuid::Uuid = serde_json::from_value(id).expect("an id");
    let entry = [&id.as_bytes()[..], &[of]].concat();
    lost.changes_the_file(|bytes| {
        // SQLite finds a number of loose bytes on a page of the log that is not right, which hurts nothing.
        let leaf = leaves(bytes)[1] * PAGE;
        bytes[leaf + 7] ^= 1;
        let mut pages = bytes.chunks_mut(PAGE).filter(|page| page[0] == 10);
        let named = pages.find_map(|page| {
            let at = page.windows(entry.len()).position(|part| part == entry)?;
            Some(&mut page[at + entry.len() - 1])
        });
        *named.expect("the index names the event") = later;
    });
    let says = check(home);
    assert!(says.contains("no new one is made of it: "), "{says}");
    let served = lost.serves();
    assert_eq!(anew::kept(home).expect("the home lists"), []);
    let (held, accepted, _) = served.stands();
    assert!(held > 0 && accepted == 0, "{held} {accepted}");

    let (code, output, errors) = Person::new(&[DIGITS]).runs(home, &served.client);
    assert_eq!(code, Code::Done, "{output}{errors}");
    let says =
        "goes on with it as it is, and ends where it needs a page that does not read. A backup";
    assert!(flat(&errors).contains(says), "{errors}");
    assert!(check(home).contains("hive db accept shows what waits for your word"));
    let (held, accepted, _) = served.stands();
    assert!(held == 0 && accepted > 0, "{held} {accepted}");
    served.stops();
    let served = lost.serves();
    assert_eq!(served.stands(), (0, accepted, vec![]));
    served.stops();
}

/// What `says` holds behind the reason why no new database is made, where the next start tries again. That start stands before a backup.
fn tries_again(says: &str) -> (String, String) {
    let (_, why) = (says.split_once("no new one is made of it: ")).expect("it says why");
    let (why, then) = (why.split_once(". The next start of the daemon tries again. "))
        .unwrap_or_else(|| panic!("the next start tries again: {says}"));
    let restart = then.find("Do what the reason names, and then run hive daemon restart. ");
    let backup = then.find("a backup from before the damage");
    assert!(restart.is_some() && restart < backup, "{says}");
    (why.to_owned(), then.to_owned())
}

/// Something lies in the way of the new file, which is a reason of the moment: the start goes on with the damaged database. Beside that
/// daemon the check and the command say that the next start tries again and name it before a backup, and the command asks as ever. Once
/// the way is free, the next start makes the new database. After a crash the check says the same of a start that refuses the database.
#[test]
fn of_a_reason_of_the_moment_the_next_start_is_named_before_a_backup() {
    let lost = Lost::new("db-accept-moment", true);
    let home = lost.home.folder();
    lost.damages(&lost.texts[lost.changes("task.created")[0] - 1]);
    // SQLite finds a number of loose bytes on a page of the log that is not right, which hurts nothing.
    let hurts = |lost: &Lost| {
        lost.changes_the_file(|bytes| {
            let leaf = leaves(bytes)[1] * PAGE;
            bytes[leaf + 7] ^= 1;
        });
    };
    hurts(&lost);
    let in_the_way = home.join(anew::PART);
    std::fs::create_dir(&in_the_way).expect("a folder");
    let served = lost.serves();
    assert_eq!(anew::kept(home).expect("the home lists"), []);

    let says = check(home);
    let (code, output, errors) = Person::new(&[DIGITS]).runs(home, &served.client);
    assert_eq!(code, Code::Done, "{output}{errors}");
    for says in [says, flat(&errors)] {
        let (why, then) = tries_again(&says);
        assert!(why.contains("is not removed"), "{says}");
        assert!(then.contains("goes on with this database"), "{says}");
    }
    served.stops();

    std::fs::remove_dir(&in_the_way).expect("it goes");
    assert!(check(home).contains("tries to make a new one"));
    let served = lost.serves();
    assert_eq!(anew::kept(home).expect("the home lists").len(), 1);
    served.stops();

    let lost = Lost::new("db-check-moment", true);
    let home = lost.home.folder();
    lost.stops_at_once();
    hurts(&lost);
    for day in [7, 8] {
        let name = format!("{}2026-05-0{day}T03-02-01Z-lost-2", anew::KEPT);
        std::fs::write(home.join(name), "an old one").expect("a file");
    }
    let says = check(home);
    let (why, then) = tries_again(&says);
    assert!(why.contains(anew::KEPT), "{says}");
    assert!(then.contains("that start refuses this database"), "{says}");
}

/// After a crash nothing keeps a reason of the moment that only the making meets, so the check says before and after the refused start
/// that the next one tries. It says what to do where that start makes none, with the backup last. The refusal sends the person to the
/// check and to no backup. Once the reason is gone, the next start gives every event.
#[test]
fn after_a_crash_a_reason_that_only_the_start_meets_is_named_before_a_backup() {
    let lost = Lost::new("db-check-crash", true);
    let home = lost.home.folder();
    lost.stops_at_once();
    lost.changes_the_file(|bytes| {
        let leaf = leaves(bytes)[1] * PAGE;
        bytes[leaf + 7] ^= 1;
    });
    let in_the_way = home.join(anew::PART);
    std::fs::create_dir(&in_the_way).expect("a folder");
    let opens = || {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
        let made = made.expect("a seeded source never fails");
        SqliteStore::open(home, made, &Roots::default(), Pause::none())
    };
    let says = check(home);
    for _ in 0..2 {
        let (_, then) = says.split_once("That start may make none").expect(&says);
        let places = [
            "one of the moment, as a full disk",
            "do what it names and run hive daemon restart once more. ",
            "Else a backup from before the damage is the way back",
        ];
        let places = places.map(|part| then.find(part).unwrap_or_else(|| panic!("{says}")));
        assert!(places.is_sorted(), "{says}");
        let refused = opens().map(drop).expect_err("something is in the way");
        let refused = refused.to_string();
        assert!(refused.contains("is not removed"), "{refused}");
        assert!(refused.ends_with(". `hive db check` says what to do"));
        assert!(!refused.contains("backup"), "{refused}");
        assert_eq!(check(home), says);
    }

    std::fs::remove_dir(&in_the_way).expect("it goes");
    let store = opens().expect("the store opens").store;
    store.close().expect("the store closes");
    assert_eq!(anew::kept(home).expect("the home lists").len(), 1);
    let whole = backup::check(&home.join(FILE), Depth::Full).expect("it is looked at");
    assert!(whole.problems.is_empty(), "{whole:?}");
    assert_eq!(whole.counts.held, lost.texts.len() as u64);
}

/// A word that was given before a start makes a new database holds there for the rows that it named, which the new one keeps as
/// they are. So it is for one that came before the damage and for one that came after it. An event whose row is gone and which the
/// indexes alone still name gets a row of its own in the new database, so it waits once more, although the word named it. That is why
/// the command asks for the word after that start.
#[test]
fn a_word_holds_in_the_new_database_for_the_rows_that_it_named() {
    let number = |change: usize| u64::try_from(change).expect("a change");
    let accepts = |served: &Served| {
        let shown = served.asked(LIST)["item"]["shown"].take();
        let body = json!({ "shown": shown }).to_string();
        let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
        let answered = answered.expect("the daemon answers");
        assert!(matches!(answered, Commanded::Accepted(_)), "{answered:?}");
    };
    let lost = Lost::of("db-accept-anew", 1_500, true);
    let [first, second, ..] = lost.changes("task.created")[..] else {
        panic!("the sample makes two tasks");
    };
    lost.damages(&lost.texts[first - 1]);
    let served = lost.serves();
    accepts(&served);
    served.stops();
    lost.loses_its_head(second);
    let served = lost.serves();
    assert_eq!(served.stands(), (1, 1, vec![number(second)]));
    assert_eq!(anew::kept(lost.home.folder()).expect("it lists").len(), 1);
    served.stops();

    let lost = Lost::of("db-accept-named", 1_500, true);
    lost.damages(&lost.texts[first - 1]);
    lost.loses_its_row(second);
    let served = lost.serves();
    assert_eq!(served.stands(), (2, 0, vec![number(first), number(second)]));
    lost.loses_a_page_of_the_log_beside_a_daemon();
    accepts(&served);
    // The next command stands behind the making in the queue of the writer.
    let body = json!({ "shown": mark(1) }).to_string();
    let _ = served.client.command(ACCEPT, body.as_bytes(), WAIT);
    assert_eq!(served.stands(), (0, 2, vec![]));
    served.stops();
    let served = lost.serves();
    let (_, accepted, rows) = served.stands();
    assert_eq!((accepted, rows[0]), (1, number(second)), "{rows:?}");
    served.stops();
}

/// A yes to a list that is another one by now writes nothing.
#[test]
fn a_yes_to_another_list_is_a_conflict_and_nothing_is_written() {
    let lost = Lost::new("db-accept-conflict", true);
    let first = lost.changes("task.created")[0];
    lost.damages(&lost.texts[first - 1]);
    let served = lost.serves();
    let before = served.asked("/v1/events?limit=1000")["items"].clone();
    let body = json!({ "shown": mark(1) }).to_string();
    let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
    let answered = answered.expect("the daemon answers");
    assert!(matches!(answered, Commanded::Conflict(_)), "{answered:?}");
    assert_eq!(served.stands().0, 1);
    assert_eq!(served.asked("/v1/events?limit=1000")["items"], before);
    served.stops();
}

/// The person read a list of two rows, and a third is damaged by the time their yes comes. The hash is that of the whole
/// list and not of a part of it, so the yes to the two is a conflict, and it covers none of the three.
#[test]
fn a_yes_to_two_rows_is_none_to_a_list_of_three() {
    let lost = Lost::new("db-accept-third", true);
    let [first, second, third, ..] = lost.changes("task.created")[..] else {
        panic!("the sample makes three tasks");
    };
    let number = |change: usize| u64::try_from(change).expect("a change");
    lost.damages(&lost.texts[first - 1]);
    lost.damages(&lost.texts[second - 1]);
    let served = lost.serves();
    let read = served.asked(LIST)["item"]["shown"].take();
    assert_eq!(served.stands(), (2, 0, vec![number(first), number(second)]));
    served.stops();
    lost.damages(&lost.texts[third - 1]);
    let served = lost.serves();
    let three = (3, 0, vec![number(first), number(second), number(third)]);
    assert_eq!(served.stands(), three);
    let body = json!({ "shown": read }).to_string();
    let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
    let answered = answered.expect("the daemon answers");
    assert!(matches!(answered, Commanded::Conflict(_)), "{answered:?}");
    assert_eq!(served.stands(), three);
    served.accepts(lost.home.folder());
    assert_eq!(served.stands(), (0, 3, vec![]));
    served.stops();
}

/// One digit of a session is another one in the text of a row. The row reads as an event, and it is not the one that came.
/// So it is lost and stands in the list, and nothing says of it that it is whole or only hidden. The person accepts it,
/// and it holds nothing up after a start.
#[test]
fn a_row_with_another_digit_stands_in_the_list_and_is_not_called_hidden() {
    for field in ["session", "run"] {
        let lost = Lost::new("db-accept-digit", true);
        let change = lost.changes("model_request.completed")[0];
        let text = read(&lost.texts[change - 1]);
        let value = text[field].as_str().expect("it is of a session and a run");
        let digit = if value.ends_with('1') { "2" } else { "1" };
        let of = |value: &str| format!("\"{field}\":\"{value}\"");
        let other = format!("{}{digit}", &value[..value.len() - 1]);
        lost.alters(change, &of(value), &of(&other));
        let number = u64::try_from(change).expect("a change");
        for start in 0..2 {
            let served = lost.serves();
            assert_eq!(
                served.stands(),
                (1, 0, vec![number]),
                "{field}, start {start}"
            );
            let item = served.asked(LIST)["item"].take();
            assert_eq!((&item["unlisted"], &item["hidden"]), (&json!(0), &json!(0)));
            assert_eq!(item["rows"][0]["kind"], "model_request.completed", "{item}");
            if start == 1 {
                let said = served.accepts(lost.home.folder());
                assert!(said.contains(&format!("Change {change}\n")), "{said}");
                assert!(!said.contains("hidden"), "{said}");
            }
            served.stops();
        }
        let served = lost.serves();
        assert_eq!(served.stands(), (0, 1, vec![]), "{field}");
        served.stops();
    }
}

/// The index of the kinds lacks an entry, and beside it lies a lost row, which says its own kind or lost it, so that the
/// index alone still names it. No start makes the index anew, since it may be all that names that row. The event of the
/// entry is whole in the log: it is told as hidden, in the list, at the terminal and in the status, and never as one that
/// the person could accept. Their word for the lost row lets the daemon make the index anew at once, and nothing is asked
/// from then on, although the index says the kind of the row no more.
#[test]
fn what_an_index_hides_beside_a_lost_row_is_counted_apart_until_the_word_for_the_row() {
    for says_its_kind in [true, false] {
        let lost = Lost::new("db-accept-hidden", true);
        let home = lost.home.folder();
        let change = lost.changes("task.created")[0];
        assert_eq!(lost.changes("session.started").len(), 1);
        match says_its_kind {
            true => lost.damages(&lost.texts[change - 1]),
            false => lost.loses_its_kind(change, "task.created"),
        }
        lost.hides_one_of("session.started");
        let number = u64::try_from(change).expect("a change");
        let served = lost.serves();
        let stays = "not made anew: the index of the kinds. ";
        assert!(served.said.contains(stays), "{}", served.said);
        assert_eq!(served.stands(), (2, 0, vec![number]));
        let item = served.asked(LIST)["item"].take();
        assert_eq!((&item["unlisted"], &item["hidden"]), (&json!(1), &json!(1)));
        assert_eq!(item["rows"][0]["kind"], "task.created", "{item}");
        let said = flat(&served.accepts(home));
        for says in [
            "The log lost 1 event and a damaged index hides 1 event that may have been a stop",
            "1 event is only hidden by a damaged index. Nothing of that is lost",
            "After your yes Hive makes it anew.",
            "The daemon takes up nothing until that is done.",
            "Hive makes the index anew now",
        ] {
            assert!(said.contains(says), "{says}: {said}");
        }
        for not in ["THE WAY BACK TO A BACKUP", "still held:"] {
            assert!(!said.contains(not), "{not}: {said}");
        }
        // The next command stands behind the making in the queue of the writer.
        let body = json!({ "shown": mark(1) }).to_string();
        let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
        let answered = answered.expect("the daemon answers");
        assert!(matches!(answered, Commanded::Conflict(_)), "{answered:?}");
        assert_eq!(served.stands(), (0, 1, vec![]));
        let later = served.queue.taken();
        assert!(
            later.contains("made anew: the index of the kinds\n"),
            "{later}"
        );
        served.stops();
        for _ in 0..2 {
            let served = lost.serves();
            assert!(
                !served.said.contains("the index of the kinds"),
                "{}",
                served.said
            );
            assert_eq!(served.stands(), (0, 1, vec![]));
            served.stops();
        }
    }
}

/// Two indexes lack an entry each beside a lost row, as after a last write of which a part did not reach the disk. One word
/// makes both anew, and no start says anything of either from then on.
#[test]
fn one_word_makes_two_indexes_anew_beside_a_lost_row() {
    for stops_at_once in [false, true] {
        let lost = Lost::new("db-accept-two", true);
        let [first, second, ..] = lost.changes("task.created")[..] else {
            panic!("the sample makes two tasks");
        };
        lost.damages(&lost.texts[first - 1]);
        if stops_at_once {
            lost.stops_at_once();
        }
        lost.hides_one_of("session.started");
        lost.hides_the_id_of(second);
        let both = "the index of the kinds and the index of the ids";
        for _ in 0..2 {
            let served = lost.serves();
            let stays = format!("not made anew: {both}. ");
            assert!(served.said.contains(&stays), "{}", served.said);
            served.stops();
        }
        let served = lost.serves();
        served.accepts(lost.home.folder());
        // The next command stands behind the making in the queue of the writer.
        let body = json!({ "shown": mark(1) }).to_string();
        let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
        answered.expect("the daemon answers");
        let later = served.queue.taken();
        assert!(later.contains(&format!(" made anew: {both}\n")), "{later}");
        assert_eq!(served.stands(), (0, 1, vec![]));
        served.stops();
        for _ in 0..2 {
            let served = lost.serves();
            assert!(!served.said.contains("the index of the"), "{}", served.said);
            assert_eq!(served.stands(), (0, 1, vec![]));
            served.stops();
        }
    }
}

/// The daemon ended before it made the index anew that the word let go, and the next start does it.
#[test]
fn a_start_makes_the_index_anew_that_the_word_let_go() {
    let lost = Lost::new("db-accept-later", true);
    let change = lost.changes("task.created")[0];
    lost.damages(&lost.texts[change - 1]);
    let served = lost.serves();
    served.accepts(lost.home.folder());
    served.stops();
    lost.hides_one_of("session.started");
    let served = lost.serves();
    assert!(
        served.said.contains("made anew: the index of the kinds\n"),
        "{}",
        served.said
    );
    assert_eq!(served.stands(), (0, 1, vec![]));
    served.stops();
    let served = lost.serves();
    assert!(
        !served.said.contains("the index of the kinds"),
        "{}",
        served.said
    );
    served.stops();
}

/// Whatever counts keeps an index from being made anew: the text of a row that is lost, one that is another event by now, and
/// an index that differs since a stop that was not clean. Each start says the same of
/// it, with the same number and the same answers, until the person gives their word. After that nothing is asked again,
/// at no start, and every event is given.
#[test]
fn each_start_says_the_same_until_the_word_and_none_asks_after_it() {
    /// What is damaged, over how many events, how, and how many events and indexes wait then.
    type Case<'a> = (&'a str, usize, &'a dyn Fn(&Lost), (u64, usize));
    let rows = |lost: &Lost| lost.changes("task.created")[0];
    let cases: [Case<'_>; 4] = [
        (
            "a lost row",
            64,
            &|lost| {
                lost.damages(&lost.texts[rows(lost) - 1]);
                lost.hides_one_of("session.started");
            },
            (2, 0),
        ),
        (
            "another text",
            64,
            &|lost| {
                lost.alters(rows(lost), "\"title\":\"sha256:0", "\"title\":\"sha256:1");
                lost.hides_one_of("session.started");
            },
            (2, 0),
        ),
        (
            "a stop at once",
            64,
            &|lost| {
                lost.stops_at_once();
                lost.hides_one_of("session.started");
            },
            (1, 1),
        ),
        (
            "a lost row and a stop at once",
            64,
            &|lost| {
                lost.damages(&lost.texts[rows(lost) - 1]);
                lost.stops_at_once();
                lost.hides_one_of("session.started");
            },
            (2, 1),
        ),
    ];
    for (what, events, damages, (held, indexes)) in cases {
        let lost = Lost::of("db-accept-each", events, true);
        damages(&lost);
        let home = lost.home.folder();
        let mut first = None;
        for start in 0..3 {
            let served = lost.serves();
            let stays = "not made anew: the index of the kinds. ";
            assert!(served.said.contains(stays), "{what}: {}", served.said);
            assert!(
                !served
                    .said
                    .contains(" made anew: the index of the kinds. No"),
                "{what}"
            );
            let now = (served.stands(), served.reads());
            assert_eq!(now.0.0, held, "{what}");
            let list = now.1[0]["indexes"].as_array().map_or(0, Vec::len);
            assert_eq!(list, indexes, "{what}");
            assert_eq!(served.events(), lost.texts.len(), "{what}");
            let first = first.get_or_insert_with(|| now.clone());
            assert_eq!(*first, now, "{what}, start {start}");
            served.stops();
        }
        let served = lost.serves();
        let said = flat(&served.accepts(home));
        assert_eq!(
            said.contains("index of the kinds"),
            indexes > 0,
            "{what}: {said}"
        );
        served.stops();
        for start in 0..2 {
            let served = lost.serves();
            let (held, _, rows) = served.stands();
            assert_eq!(
                (held, rows),
                (0, vec![]),
                "{what}, start {start}: {}",
                served.said
            );
            // The event of the word came to them.
            assert_eq!(
                served.events(),
                lost.texts.len() + 1,
                "{what}, start {start}"
            );
            served.stops();
        }
    }
}

/// The old files that the starts of a home kept, each with the number of the events that its new file lacks.
fn kept(lost: &Lost) -> Vec<u64> {
    let kept = hive_store::sqlite::anew::kept(lost.home.folder()).expect("the home reads");
    kept.iter().map(|old| old.lost).collect()
}

/// SQLite refuses a page of an index, so nothing can make that index anew in its file. The next start makes a new file of the
/// store: nobody is asked for a word, every event is given by each way to read it, and a new one is taken. The
/// start after it makes no other. So it is with each of the indexes.
#[test]
fn a_store_in_which_sqlite_refuses_a_page_of_an_index_is_made_anew_without_a_word() {
    for index in ["kinds", "ids", "runs", "sessions"] {
        let lost = Lost::of("db-accept-refused", 1_500, true);
        let served = lost.serves();
        let before = served.reads();
        served.stops();
        lost.loses_a_page_of(index);
        let run = read(&lost.texts[0])["run"]
            .as_str()
            .expect("a run")
            .to_owned();
        let mut taken = lost.texts.len();
        for start in 0..2 {
            let served = lost.serves();
            let what = format!("{index}, start {start}: {}", served.said);
            assert_eq!(served.stands(), (0, 0, vec![]), "{what}");
            assert_eq!(kept(&lost), [0], "{what}");
            assert!(!served.said.contains("made anew"), "{what}");
            assert_eq!(served.events(), taken, "{what}");
            // By its id, its kind, its run and its session, whichever index was damaged.
            for text in lost.texts.iter().step_by(97).map(|text| read(text)) {
                let id = text["id"].as_str().expect("an id");
                let event = served.asked(&format!("/v1/events/{id}"));
                assert!(event.to_string().contains(id), "{what}: {id}");
            }
            for (field, value) in [("kind", "tool.finished"), ("run", run.as_str())] {
                let given = served.asked(&format!("/v1/events?{field}={value}&limit=1000"));
                let given = given["items"].as_array().expect("events").len();
                let held = lost.texts.iter().filter(|text| read(text)[field] == value);
                assert_eq!(given, held.count().min(1_000), "{what}: {field}");
            }
            if start == 0 {
                assert_eq!(served.reads(), before, "{what}");
            }
            let hook = json!({
                "hook_event_name": "SessionStart", "session_id": format!("s{start}"), "cwd": "/work/shop", "source": "startup",
            });
            let hook = hook.to_string();
            let answered = served
                .client
                .ask("POST", "/hooks/claude-code", hook.as_bytes(), WAIT);
            assert_eq!(answered.expect("the daemon answers").status, 200, "{what}");
            let now = served.events();
            assert!(now > taken, "{what}: the hook is taken");
            served.stops();
            let served = lost.serves();
            taken = served.events();
            served.stops();
        }
    }
}

/// The row of an event lost its head and its key, so SQLite calls the file damaged, and the start makes a new one. The event
/// keeps its place as a lost one, with what the indexes say of it. It waits for the word as any other, and no start
/// after that asks for it or makes one more file.
#[test]
fn an_event_that_a_new_file_lost_waits_for_the_word_and_for_no_second_one() {
    let lost = Lost::new("db-accept-headless", true);
    let change = lost.changes("task.created")[0];
    lost.loses_its_head(change);
    lost.hides_one_of("session.started");
    for start in 0..2 {
        let served = lost.serves();
        let what = format!("start {start}: {}", served.said);
        assert_eq!(kept(&lost), [1], "{what}");
        assert_eq!(served.stands(), (1, 0, vec![change as u64]), "{what}");
        served.stops();
    }
    let served = lost.serves();
    served.accepts(lost.home.folder());
    served.stops();
    for start in 0..2 {
        let served = lost.serves();
        let what = format!("start {start} after the word: {}", served.said);
        assert_eq!(served.stands(), (0, 1, vec![]), "{what}");
        assert_eq!(kept(&lost), [1], "{what}");
        assert!(served.events() >= lost.texts.len(), "{what}");
        served.stops();
    }
}

/// Another table holds a key twice, which SQLite calls damage: the new file of the start holds each key once. The lost row and
/// the entry that an index lacks wait for the word as in any other store, and it ends both.
#[test]
fn a_new_file_holds_a_key_once_that_another_table_held_twice() {
    let lost = Lost::new("db-accept-keys", true);
    let change = lost.changes("task.created")[0];
    lost.damages(&lost.texts[change - 1]);
    lost.holds_a_difference_twice();
    lost.hides_one_of("session.started");
    let served = lost.serves();
    let what = served.said.clone();
    assert_eq!(kept(&lost).len(), 1, "{what}");
    assert_eq!(served.stands(), (1, 0, vec![change as u64]), "{what}");
    served.accepts(lost.home.folder());
    served.stops();
    let served = lost.serves();
    let what = served.said.clone();
    assert_eq!(served.stands(), (0, 1, vec![]), "{what}");
    assert_eq!(kept(&lost).len(), 1, "{what}");
    for says in ["holds a key twice", "not made anew"] {
        assert!(!what.contains(says), "{says}: {what}");
    }
    assert!(served.events() >= lost.texts.len(), "{what}");
    served.stops();
}

/// No index can be made anew, for the one reason that lies in the file and is no damage to SQLite: the log holds an event
/// twice. Beside it a row is lost, and an index lacks the entry of a whole event. One word ends every question all the
/// same, over two starts and a new event between them. Every event is served, and each start says what stays and why.
#[test]
fn one_word_ends_every_question_where_no_index_can_be_made_anew() {
    let lost = Lost::new("db-accept-stays", true);
    let change = lost.changes("task.created")[0];
    lost.holds_twice(change - 1);
    lost.damages(&lost.texts[change - 1]);
    let reason = "holds a key twice";
    lost.hides_one_of("session.started");
    let served = lost.serves();
    let (held, _, rows) = served.stands();
    assert!(held > 1 && !rows.is_empty(), "{rows:?}: {}", served.said);
    served.accepts(lost.home.folder());
    // The next command stands behind the making in the queue of the writer.
    let body = json!({ "shown": mark(1) }).to_string();
    let answered = served.client.command(ACCEPT, body.as_bytes(), WAIT);
    let answered = answered.expect("the daemon answers");
    assert!(matches!(answered, Commanded::Conflict(_)), "{answered:?}");
    let said = served.queue.taken();
    assert!(said.contains(reason), "{said}");
    assert_eq!(served.stands().0, 0, "{said}");
    served.stops();
    for start in 0..3 {
        let served = lost.serves();
        let what = format!("start {start}: {}", served.said);
        let (held, _, rows) = served.stands();
        assert_eq!((held, rows), (0, vec![]), "{what}");
        assert!(served.events() >= lost.texts.len(), "{what}");
        assert!(served.said.contains(reason), "{what}");
        let hook = json!({
            "hook_event_name": "SessionStart", "session_id": format!("s{start}"), "cwd": "/work/shop", "source": "startup",
        });
        let hook = hook.to_string();
        let answered = (served.client).ask("POST", "/hooks/claude-code", hook.as_bytes(), WAIT);
        assert_eq!(answered.expect("the daemon answers").status, 200, "{what}");
        served.stops();
    }
}

/// The row of what an agent did lost its kind, and the index of the kinds alone still says it. Nothing waits for it while that
/// index stays. While an index is to be made anew it is listed, since nobody could say later what it was. The one word for all
/// of it covers the row from then on, though nothing says its kind any more.
#[test]
fn a_row_whose_kind_an_index_alone_says_waits_while_an_index_is_to_be_made_anew() {
    for at_once in [false, true] {
        let lost = Lost::new("db-accept-kind", true);
        let change = lost.changes("tool.called")[0];
        lost.loses_its_kind(change, "tool.called");
        let served = lost.serves();
        assert_eq!(served.stands(), (0, 0, vec![]), "{}", served.said);
        served.stops();
        if at_once {
            lost.stops_at_once();
        }
        lost.hides_one_of("session.started");
        for start in 0..2 {
            let served = lost.serves();
            let (held, accepted, rows) = served.stands();
            assert_eq!(
                (held, accepted, rows),
                (2, 0, vec![change as u64]),
                "{at_once}, {start}"
            );
            served.stops();
        }
        let served = lost.serves();
        served.accepts(lost.home.folder());
        served.stops();
        for start in 0..3 {
            let served = lost.serves();
            assert_eq!(
                served.stands(),
                (0, 1, vec![]),
                "{at_once}, {start}: {}",
                served.said
            );
            assert!(
                !served.said.contains("made anew") || start == 0,
                "{at_once}, {start}"
            );
            served.stops();
        }
    }
}

/// While a session runs of which Hive knows no process, the word may come from there. The command says which session it
/// is and ends, and nothing is recorded.
#[test]
fn while_a_session_runs_of_no_known_process_the_word_is_refused_and_the_session_named() {
    let lost = Lost::new("db-accept-session", false);
    let first = lost.changes("task.created")[0];
    lost.damages(&lost.texts[first - 1]);
    let last = read(lost.texts.last().expect("an event"));
    let session = last["session"].as_str().expect("the id of the session");
    let served = lost.serves();
    let person = Person::new(&[DIGITS, DIGITS]);
    let (code, _, errors) = person.runs(lost.home.folder(), &served.client);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(flat(&errors).contains(REFUSED), "{errors}");
    assert!(flat(&errors).ends_with(AGAIN), "{errors}");
    assert_eq!(errors.matches("Type 4827").count(), 1, "{errors}");
    assert!(errors.contains(session), "{errors}");
    assert_eq!(served.stands().0, 1);
    served.stops();
}
