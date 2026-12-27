//! What a `GET` reads of the log under the lock of the hub: no event, however long the log is, but
//! the one that it asks for by its id. The hub answers from its projections and from the rows of the
//! folded groups, and what has to read the log, such as a page of the events, does so beside the
//! lock (the module doc of `hub.rs`). A request that reads the log under it holds every hook for as
//! long as the disk takes: the first list of the secrets after a start did so for 24 s over a store
//! of 1.9 million events.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_api::contract::routes::{Method, ROUTES};
use hive_core::body::BodyRef;
use hive_core::event::KindName;
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Appended, BlobError, Blobs, Claim, Counts, Difference, Earlier, MemoryReader, MemoryStore,
    Page, Passed, Position, ReadError, Reader, Scope, Store, StoreError, StoreId, Stored, Writer,
};
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::home::Home as TestHome;
use uuid::Uuid;

use super::testing::{PORT, hub_over};
use super::{Given, Hub, Request};
use crate::vault::serve::{Held, Opened};

/// The routes whose first call after a start reads the log under the lock all the same, each with why.
const READ_IT: &[(&str, &str)] = &[(
    "/v1/secrets",
    "the view of the vault follows the log at the first call that asks it",
)];

/// The route that asks for one event by its id, and so reads that one at each call.
const ONE_BY_ID: &str = "/v1/events/{event}";

/// A store in memory whose readers count the events that they give.
pub(super) struct Counted {
    pub(super) store: MemoryStore,
    pub(super) gave: Arc<AtomicUsize>,
}

/// A reader of a [`Counted`] store.
pub(super) struct CountedReader {
    reader: MemoryReader,
    gave: Arc<AtomicUsize>,
}

impl CountedReader {
    /// `read`, once the events that `count` finds in it are counted.
    fn counted<T, E>(&self, read: Result<T, E>, count: impl FnOnce(&T) -> usize) -> Result<T, E> {
        if let Ok(read) = &read {
            self.gave.fetch_add(count(read), Ordering::SeqCst);
        }
        read
    }
}

impl Reader for CountedReader {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let read = self.reader.read(scope, after, limit);
        self.counted(read, |page| page.entries.len())
    }

    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        let read = self.reader.ids_of(scope, until, page);
        self.counted(read, Vec::len)
    }

    fn of_kind(
        &self,
        kind: &KindName,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let read = self.reader.of_kind(kind, after, limit);
        self.counted(read, |page| page.entries.len())
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        let read = self.reader.earlier(id, before);
        self.counted(read, Vec::len)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        let read = self.reader.get(id);
        self.counted(read, |event| usize::from(event.is_some()))
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        let read = self.reader.difference(id);
        self.counted(read, |other| usize::from(other.is_some()))
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

impl Writer for Counted {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.store.append(batch)
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.store.claim(project, name, run)
    }
}

impl Blobs for Counted {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.store.put(body)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        self.store.get(body)
    }
}

impl Store for Counted {
    type Reader = CountedReader;

    fn reader(&self) -> CountedReader {
        CountedReader {
            reader: self.store.reader(),
            gave: Arc::clone(&self.gave),
        }
    }
}

/// The first and the last value of each of the parameters of a path that the events `texts` name,
/// as the paths of the routes write them.
fn named_by(texts: &[String]) -> BTreeMap<&'static str, Vec<String>> {
    let mut named = BTreeMap::<_, Vec<String>>::new();
    for text in texts {
        let event: serde_json::Value = serde_json::from_str(text).expect("an event");
        let data = &event["data"];
        for (param, value) in [
            ("event", &event["id"]),
            ("run", &event["run"]),
            ("agent", &event["agent"]),
            ("session", &event["session"]),
            ("item", &data["item"]),
            ("handle", &data["handle"]),
        ] {
            let Some(value) = value.as_str() else {
                continue;
            };
            let values = named.entry(param).or_default();
            let value = value.replace(':', "%3A").replace('/', "%2F");
            if values.last() != Some(&value) {
                values.truncate(1);
                values.push(value);
            }
        }
    }
    named
}

/// No `GET` reads an event of the log under the lock of the hub but the one that it names, neither at
/// its first call after a start nor at the next. It is asked over each golden log of the kit, for the
/// first and the last thing of each kind that the log names. The routes of [`READ_IT`] read the log
/// at their first call, and one that no longer does goes from that list.
#[test]
fn no_get_reads_an_event_under_the_lock_of_the_hub() {
    let mut logs = vec![hive_testkit::mock_api::seed::folder()];
    let folders = std::fs::read_dir(hive_testkit::golden::logs()).expect("the logs of the kit");
    for folder in folders {
        logs.push(folder.expect("a log of the kit").path());
    }
    let home = TestHome::new("reads-of-the-hub").expect("a home of the test");
    let (mut read_it, mut under) = (BTreeSet::new(), Vec::new());
    for folder in logs {
        let texts = (GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"))).texts;
        let (named, events) = (named_by(&texts), texts.len());
        let gave = Arc::new(AtomicUsize::new(0));
        let mut hubbed = hub_over(
            7,
            |mut store| {
                store.append(texts).expect("the store takes the log");
                Counted {
                    store,
                    gave: Arc::clone(&gave),
                }
            },
            |mut parts, token| {
                // With the setting that the routes of the inbox answer under.
                parts.door.steer = true;
                let given = Given {
                    token: Some(token),
                    ..Given::default()
                };
                Hub::with(parts, given)
            },
        );
        // The routes of the secrets answer over the vault that the part of the daemon holds.
        let vault = Arc::new(Opened::of(home.folder()));
        let _held = Held::hold(hubbed.hub.installation.node, vault);
        assert!(
            gave.load(Ordering::SeqCst) > 0,
            "the start reads the log through the readers that count"
        );
        let host = format!("127.0.0.1:{PORT}");
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", hubbed.token.as_str()),
        ];
        for route in ROUTES.iter().filter(|route| route.method == Method::Get) {
            let mut paths = vec![route.path.to_owned()];
            for param in route.path_params {
                let example = [param.example.to_owned()];
                let values = named.get(param.name).map_or(&example[..], Vec::as_slice);
                let hole = format!("{{{}}}", param.name);
                paths = (paths.iter())
                    .flat_map(|path| values.iter().map(|value| path.replace(&hole, value)))
                    .collect();
            }
            for path in paths {
                for call in ["first", "second"] {
                    let before = gave.load(Ordering::SeqCst);
                    let request = Request {
                        method: "GET",
                        path: &path,
                        query: "",
                        headers: &headers,
                        body: &[],
                    };
                    // What the hub gives here is served beside the lock, where it is no whole answer.
                    let _ = hubbed.hub.serve(&request);
                    let read = gave.load(Ordering::SeqCst) - before;
                    if call == "first"
                        && read > 0
                        && READ_IT.iter().any(|(of, _)| *of == route.path)
                    {
                        read_it.insert(route.path);
                        continue;
                    }
                    let may = usize::from(route.path == ONE_BY_ID);
                    if read > may {
                        under.push(format!(
                            "the {call} GET {path} read {read} events of {events}"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        under.is_empty(),
        "events of the log were read under the lock of the hub: {under:#?}"
    );
    assert_eq!(
        read_it,
        READ_IT.iter().map(|(route, _)| *route).collect(),
        "the routes that read the log at their first call are those of the list"
    );
}
