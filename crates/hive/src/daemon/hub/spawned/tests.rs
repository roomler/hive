//! The job of a hook and the enforcement of the router (the module doc of `spawned.rs`): a session
//! that Hive launched posts the hooks of its calls to a hub whose list holds the rule of the router,
//! and what the harness reads and what the log holds are compared with what the desk decided.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use hive_adapter::{HarnessVersion, Tree as SessionTree};
use hive_claude::adapter::{HARNESS, declaration};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::SimulatedClock;
use hive_core::cost::Money;
use hive_core::event::placement::Level;
use hive_core::event::rule::Done;
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{EventId, ReadEvent};
use hive_core::id::{AgentId, ExternalId, ProjectId, RANDOM_BYTES, RunId};
use hive_core::needs::NeedsYouKind;
use hive_core::place::{Folder, Spelling};
use hive_core::time::Duration;
use hive_registry::file::Disk;
use hive_registry::kinds::project::{ProjectKind, ProjectPath};
use hive_registry::registry::{Origin, Registry, Snapshot};
use hive_router::rules::stood::Now;
use hive_router::rules::ways::Why;
use hive_rules::contract::{Point, StartsOn, Unreachable};
use hive_rules::list::defined::{Act, Definition, When};
use hive_rules::points;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{Appended, Blobs, MemoryStore, Writer};
use hive_store::ingest::attribute::Declarations;
use hive_store::projections::tree::places::Place;
use hive_testkit::mock_api::golden::GoldenLog;
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::super::asked::{Launched, WITHIN};
use super::super::testing::{Hubbed, PORT, ReadsFail, hub_over};
use super::super::{
    Given, Hub, Kept, Parts, PriceTable, PriceTableFields, Ready, Request, Served, SessionId,
    Since, UNASKED, Viewed, Writes, first_world, read_own,
};
use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::ends::Ends;
use crate::daemon::placing::door::testing::{by_the_files, by_the_places, waiting};
use crate::daemon::placing::files::{self, Not, Stands, Worktrees};
use crate::daemon::placing::laid::{Ahead, Call, Reading, SoFar};
use crate::daemon::placing::lost::Lost;
use crate::daemon::placing::types::{self, Types};
use crate::daemon::placing::world::{self, World as Homely, model, project_id};
use crate::daemon::ruled::stated_in;
use crate::daemon::ruled::{AskedBefore, Launches, late};
use crate::daemon::spool::Note;
use crate::daemon::stamp::{STAMP, Stamp};
use crate::daemon::through::Says;
use crate::enforce::{Becomes, Spawn, Spawns};
use crate::rules::making::{Definitions, NoProfiles};
use crate::rules::order::Settings;

mod capped;
mod launches;
mod lost;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/hub/spawned.rs";

thread_local! {
    /// How often the lines of cost were summed for an ask on this thread, on which the hub of a test runs
    /// the jobs of its writer.
    pub(super) static SUMMED: Cell<usize> = const { Cell::new(0) };
}

/// The version of the harness of the session, one that Hive was tested with.
const VERSION: &str = "2.1.354";

/// The files of the home of a test, for every place, and how often they were asked for.
struct Ground {
    registry: Mutex<Registry>,
    home: std::path::PathBuf,
    asked: Arc<AtomicUsize>,
    /// A folder that is in a worktree, whose main checkout is this one.
    worktree: Option<(&'static str, Origin)>,
}

impl Grounds for Ground {
    fn stands(&self, place: Option<&Place>) -> Stands {
        // For no place the disk is not asked.
        self.asked
            .fetch_add(usize::from(place.is_some()), Ordering::SeqCst);
        // The system of the node may spell the folder in its own way.
        let is_of = |folder: &str| {
            let spelt = place.map(|place| place.folder.as_str().replace('\\', "/"));
            spelt.is_some_and(|spelt| spelt.ends_with(folder))
        };
        let mains = self.worktree.iter().filter(|(folder, _)| is_of(folder));
        let mains = mains.map(|(_, main)| main.clone()).collect();
        let not = Not {
            home: &self.home,
            person: None,
        };
        let none = (None, &Worktrees::default());
        let stands = files::stands(&self.registry, &Disk, not, none, &mut || {}, &by_the_files);
        Stands { mains, ..stands }
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&Disk, place, config, &[])
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        of_shop(project, here)
    }
}

/// The folder that [`Shop`] declares for the project 2, and none for any other.
fn of_shop(project: ProjectId, here: NodeId) -> Vec<Place> {
    let folder = Folder::new("/work/shop".to_owned()).expect("a folder");
    let place = Place {
        node: here,
        key: folder.as_str().to_owned(),
        workspace: hive_core::id::WorkspaceId::derived(here, folder.as_str()),
        folder,
        resolved: true,
        checkout: None,
        repository: None,
    };
    Vec::from_iter((project == project_id(2)).then_some(place))
}

/// The files of a place as the daemon reads them (`files::stands`): it starts with those of the home, and
/// reads a checkout once a place in it is asked.
struct Checkouts {
    registry: Mutex<Registry>,
    home: std::path::PathBuf,
    known: Worktrees,
    /// The project that the home keeps for the work of a folder which no project declares.
    unfiled: ProjectId,
    /// Since when each checkout is one, or `None` for since ever.
    since: Option<Timestamp>,
}

impl Checkouts {
    /// A daemon over the home of `played` that has asked no place yet.
    fn of(played: &Played) -> Self {
        let home = &played.home;
        Self {
            unfiled: played.hubbed.hub.ingest.home().unfiled,
            registry: Mutex::new(home.registry()),
            home: home.home.folder().to_owned(),
            known: Worktrees::default(),
            since: None,
        }
    }
}

impl Grounds for Checkouts {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let not = Not {
            home: &self.home,
            person: None,
        };
        let of = (place, &self.known);
        let door =
            |snapshot: &Arc<Snapshot>| by_the_places(snapshot, self.unfiled, BTreeMap::new());
        let mut stands = files::stands(&self.registry, &Disk, not, of, &mut || {}, &door);
        // The folder of the session `s1` is on no disk. It is taken for one that stands and holds no file.
        let is_of_s1 = |place: &Place| {
            place
                .folder
                .as_str()
                .replace('\\', "/")
                .ends_with("/work/shop")
        };
        stands.is_nowhere &= !place.is_some_and(is_of_s1);
        for near in &mut stands.roots {
            near.since = self.since;
        }
        stands
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&Disk, place, config, &[])
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        of_shop(project, here)
    }
}

/// The folder `/work/shop`, as the system of the node spells it, declares the project 2 of the home,
/// which stands below the project 1, each folder of the name `till` the project 3, each of the name `api` the
/// project 4, and each of the name `site` the project 5.
struct Shop;

impl Declarations for Shop {
    fn declared(&self, _: NodeId, folder: &Spelling) -> Option<ProjectId> {
        let shop = Folder::new("/work/shop".to_owned()).expect("a folder");
        let shop = Spelling::of(folder.system(), &shop);
        let named = [("till", 3), ("api", 4), ("site", 5)].into_iter();
        let mut named = named.filter(|(name, _)| folder.key().ends_with(name));
        let is_shop = folder.key() == shop.key();
        let of_name = named.next().map(|(_, n)| project_id(n));
        of_name.or_else(|| is_shop.then(|| project_id(2)))
    }
}

/// A hub that enforces the routes and the budgets of a home, and the session `s1` that Hive launched.
struct Played {
    hubbed: Hubbed<ReadsFail>,
    desk: Arc<Desk>,
    /// The clock of the hub.
    clock: Arc<SimulatedClock>,
    asked: Arc<AtomicUsize>,
    appends_fail: Arc<AtomicUsize>,
    home: Homely,
    version: &'static str,
    /// What the hub said.
    said: crate::daemon::diagnostics::Queue,
    /// What was read of the disk for the hooks that come, where the test read it.
    laid: Option<Arc<Laid>>,
    /// Whether nothing is read for the hooks that come, as where the list held no router then.
    unread: bool,
    /// How many milliseconds ago the request of a hook came, as the job takes it.
    behind: i64,
    /// How long its shim says that it waits, where it says so.
    waits: Option<core::time::Duration>,
    /// What the frame of the next hook says, where it comes from the spool.
    note: Option<Note>,
    /// The session that posts, as the harness names it.
    session: &'static str,
    /// The seed of the stamp of the next hook.
    next: u8,
    /// The time that the stamps count from, in milliseconds.
    stamped: i64,
}

/// A hub over the home `home` whose file of rules sets the router to `level`, with the start of the
/// session taken.
fn played(home: Homely, level: Option<Level>) -> Played {
    played_in(VERSION, home, level, false)
}

/// [`played`], with a session in the version `version` of its harness.
/// Where `steer` says so, the setting of the inbox is on, and words pass.
fn played_in(version: &'static str, home: Homely, level: Option<Level>, steer: bool) -> Played {
    played_beside(version, home, level, steer, Vec::new())
}

/// [`played_in`], with these rules of the person in the file.
fn played_beside(
    version: &'static str,
    home: Homely,
    level: Option<Level>,
    steer: bool,
    rules: Vec<Definition>,
) -> Played {
    let itself = |desk: &Arc<Desk>, _: &Arc<SimulatedClock>| Arc::clone(desk) as Arc<dyn Spawns>;
    played_asking(version, home, (level, steer, rules), itself)
}

/// [`played_beside`], where the rule of the router asks what `asks` makes of the desk and of the clock of
/// the hub.
fn played_asking(
    version: &'static str,
    home: Homely,
    (level, steer, rules): (Option<Level>, bool, Vec<Definition>),
    asks: impl FnOnce(&Arc<Desk>, &Arc<SimulatedClock>) -> Arc<dyn Spawns>,
) -> Played {
    played_over(version, home, (level, steer, rules), asks, &[])
}

/// [`played_asking`] in a daemon that starts over a log which holds the events `kept`.
fn played_over(
    version: &'static str,
    home: Homely,
    (level, steer, rules): (Option<Level>, bool, Vec<Definition>),
    asks: impl FnOnce(&Arc<Desk>, &Arc<SimulatedClock>) -> Arc<dyn Spawns>,
    kept: &[Value],
) -> Played {
    let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    let appends_fail = Arc::new(AtomicUsize::new(0));
    let fails = Arc::clone(&appends_fail);
    let over = |mut store: MemoryStore| {
        for event in kept {
            let kept = store.append(vec![event.to_string()]);
            let kept = kept.expect("the store writes");
            assert!(
                !matches!(kept.as_slice(), [Appended::Refused(_)]),
                "{kept:?}"
            );
        }
        ReadsFail {
            store,
            fails: Arc::default(),
            appends_fail: fails,
            rows: hive_store::log::fold::MemoryFolds::default(),
        }
    };
    let mut hubbed = hub_over(7, over, |mut parts, token| {
        parts.door.steer = steer;
        let given = Given {
            token: Some(token),
            sanitizer: Some(Arc::new(Clean)),
            ..Given::default()
        };
        let clock = Arc::clone(&clock) as Arc<dyn Clock>;
        Hub::with(Parts { clock, ..parts }, given)
    });
    let desk = Arc::new(Desk::default());
    let settings = Settings {
        router: level,
        ..Settings::default()
    };
    let definitions = Definitions { settings, rules };
    let rules = list_of(&home, definitions, asks(&desk, &clock));
    let asked = Arc::new(AtomicUsize::new(0));
    let hub = &mut hubbed.hub;
    hub.ruled_by(rules, WITHIN);
    hub.launched_by(Launched::with("s1", version));
    hub.declare(Arc::new(Shop));
    let world = World {
        projects: vec![(None, world::tree_of_projects())],
        accounts: Homely::accounts(),
        ..first_world()
    };
    hub.define(world, Some(home.prices()));
    let ground = Ground {
        registry: Mutex::new(home.registry()),
        home: home.home.folder().to_owned(),
        asked: Arc::clone(&asked),
        worktree: None,
    };
    hub.place_workers(Arc::clone(&desk), Arc::new(ground));
    let said = hub.own_queue();
    let mut played = Played {
        hubbed,
        desk,
        clock,
        asked,
        appends_fail,
        home,
        version,
        said,
        laid: None,
        unread: false,
        behind: 0,
        waits: None,
        note: None,
        session: "s1",
        next: 0,
        stamped: 1_893_488_400_000,
    };
    let start = json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/shop",
        "source": "startup",
        "model": model("opus").as_str(),
    });
    assert_eq!(played.posts(start), Value::Null);
    played
}

/// The list of the rules of `definitions` in the home `home`, whose rule of the router asks `spawns`.
fn list_of(home: &Homely, definitions: Definitions, spawns: Arc<dyn Spawns>) -> Arc<Rules> {
    let (rules, said) = Rules::start_with(
        home.home.folder(),
        Ok(definitions),
        Arc::new(NoProfiles),
        false,
        spawns,
    )
    .expect("the asker of the test starts");
    assert_eq!(said, Vec::<String>::new());
    Arc::new(rules)
}

impl Played {
    /// The person's file sets the router to `level` from now on, and holds no rule.
    fn lists(&mut self, level: Option<Level>) {
        let settings = Settings {
            router: level,
            ..Settings::default()
        };
        let definitions = Definitions {
            settings,
            rules: Vec::new(),
        };
        let spawns = Arc::clone(&self.desk) as Arc<dyn Spawns>;
        let rules = list_of(&self.home, definitions, spawns);
        self.hubbed.hub.ruled_by(rules, WITHIN);
    }

    /// The hook `input` as the session posts it.
    fn input(&self, mut input: Value) -> Value {
        let config = self.home.config();
        let transcript = config.join("projects").join("shop").join("s1.jsonl");
        input["session_id"] = json!(self.session);
        input["transcript_path"] = json!(transcript);
        input
    }

    /// Posts the hook `input` of the session under the stamp of `n`, with the version of its harness
    /// where `states` says so, and gives the status and what the harness reads.
    fn posted(&mut self, n: u8, states: bool, input: Value) -> (u16, Value) {
        let (laid, note) = (self.laid.clone(), self.note.clone());
        let asks = AskedBefore::default();
        let mut kept = self.handed((n, asks), states, input.clone());
        // Whoever hands a call of a worker in does so again where the rules gave no answer in time, as on a loaded
        // machine, on which their thread may start late. A rule that never answers ends that as well.
        for _ in 0..100 {
            if kept.again().is_none() {
                break;
            }
            (self.laid, self.note) = (laid.clone(), note.clone());
            kept = self.handed((n, asks), states, input.clone());
        }
        let answer = self.hubbed.hub.answer_kept(kept);
        let body = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        (answer.status, body)
    }

    /// The hub waits `within` at the most for the answer of the list from now on.
    fn waits(&mut self, within: core::time::Duration) {
        self.hubbed.hub.asks_within = within;
    }

    /// What became of the job of the hook [`Self::posted`] by the stamp of `n`, of which the list was asked
    /// `asks` times before.
    fn handed(&mut self, (n, asks): (u8, AskedBefore), states: bool, input: Value) -> Kept {
        let input = self.input(input);
        let at = self.stamped + i64::from(n) * 1_000;
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(at).expect("a time"),
            seed: [n; 16],
        }
        .text();
        let mut headers = vec![(STAMP, stamp.as_str())];
        if states {
            headers.push((HARNESS_VERSION, self.version));
        }
        let token = self.hubbed.token.clone();
        let path = format!("/hooks/{HARNESS}");
        let body = input.to_string();
        let host = format!("127.0.0.1:{PORT}");
        headers.extend([("Host", host.as_str()), ("Authorization", token.as_str())]);
        let request = Request {
            method: "POST",
            path: &path,
            query: "",
            headers: &headers,
            body: body.as_bytes(),
        };
        // What the listener and the drain do before they hand a hook over.
        let reads = || {
            Some(Arc::new(
                self.reads(HARNESS, Call::of(request.body)?)?
                    .read(&SoFar::default()),
            ))
        };
        let reads = || (!self.unread).then(reads).flatten();
        let laid = self.laid.clone().or_else(reads);
        self.laid = None;
        let hub = &mut self.hubbed.hub;
        let came = hub.clock.now().unix_millis() - self.behind;
        let since = Since {
            at: Timestamp::from_unix_millis(came).expect("a time"),
            most: hub.asks_within,
        };
        let served = match self.note.take() {
            Some(note) => hub.serve_spooled(&request, &note, None, laid.as_ref()),
            None => {
                let before = (laid.as_ref(), asks);
                let ready = (Ready::default(), &UNASKED);
                let served = hub.serve_laid(&request, since, None, before, ready);
                served.unwrap_or_else(|_| panic!("a hook wants no rows"))
            }
        };
        let Served::Waits(waiting) = served else {
            panic!("the hub hands a job over for a hook");
        };
        waiting.kept_now()
    }

    /// What the harness reads of the hook `input` with the stamp of `n`, whose list was asked `asks` times before
    /// and answers now. The answer to an ask before may still be on its way back.
    fn answered(&mut self, (n, asks): (u8, AskedBefore), input: Value) -> Value {
        let kept = loop {
            let kept = self.handed((n, asks), true, input.clone());
            if kept.again().is_none() {
                break kept;
            }
            std::thread::yield_now();
        };
        let answer = self.hubbed.hub.answer_kept(kept);
        serde_json::from_slice(&answer.body).expect("an answer")
    }

    /// What the listener reads ahead for `call` in a session of `harness`.
    fn reads(&self, harness: &str, call: Call) -> Option<Reading> {
        let ahead = self.ahead(harness, call)?;
        Some(ahead.reading.expect("few readings are under way"))
    }

    /// The reading ahead for `call` in a session of `harness`, whose request came as long ago as
    /// [`Self::behind`] says.
    fn ahead(&self, harness: &str, call: Call) -> Option<Ahead> {
        let hub = &self.hubbed.hub;
        let came = hub.clock.now().unix_millis() - self.behind;
        let since = Since {
            at: Timestamp::from_unix_millis(came).expect("a time"),
            most: WITHIN,
        };
        let framed = self.note.as_ref().map(stated_in);
        hub.reads_ahead(harness, call, (since, self.waits), framed.as_ref())
    }

    /// Posts the next hook of the session, and gives what the harness reads.
    fn posts(&mut self, input: Value) -> Value {
        self.next += 1;
        let (status, body) = self.posted(self.next, true, input);
        assert_eq!(status, 200, "{body}");
        body
    }

    /// Sends the command that gives the budget of `place` the cap `cap` under the id `n`, and gives its
    /// status and its answer. The daemon asked before it which projects hold the runs, as it does before each scan.
    fn sets(&mut self, n: u8, place: &Value, cap: Option<u64>) -> (u16, Value) {
        let reading = self.hubbed.hub.learns_ahead();
        let _ = reading.map(|reading| reading.learns());
        self.sets_at_once(n, place, cap)
    }

    /// [`Self::sets`], whatever the daemon has yet to ask.
    fn sets_at_once(&mut self, n: u8, place: &Value, cap: Option<u64>) -> (u16, Value) {
        let body = sets(place, cap);
        let id = format!("019af463-8f9b-7000-8000-0000000000{n:02x}");
        let token = self.hubbed.token.clone();
        let host = format!("127.0.0.1:{PORT}");
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            ("Hive-Command", id.as_str()),
        ];
        let request = Request {
            method: "POST",
            path: "/v1/budgets",
            query: "",
            headers: &headers,
            body: body.as_bytes(),
        };
        let hub = &mut self.hubbed.hub;
        let answer = match hub.serve(&request) {
            Served::Waits(waiting) => hub.answer_kept(waiting.kept_now()),
            Served::Whole(answer) => answer,
            _ => panic!("a command is answered whole"),
        };
        let body = serde_json::from_slice(&answer.body).expect("an answer is JSON");
        (answer.status, body)
    }

    /// The session calls a reviewer by the call `call`: what the harness is told to do with it.
    fn spawns(&mut self, call: &str) -> Value {
        self.posts(reviewer(call))["hookSpecificOutput"].take()
    }

    /// Puts a request of the worker `worker` into the log, in the session that called a tool last, with ten
    /// million tokens of output of a deep model, as its transcript would tell it. The projections of the hub
    /// take it with the next hook.
    fn requested(&mut self, worker: &str) {
        self.requested_as(worker, None, 1, model("opus").as_str());
    }

    /// [`Self::requested`], as the request `n`, in the session that made the call `call` where one is named.
    fn requested_by(&mut self, worker: &str, call: Option<&str>, n: u8) {
        self.requested_as(worker, call, n, model("opus").as_str());
    }

    /// [`Self::requested`], of the model `ran`.
    fn requested_of(&mut self, worker: &str, ran: &str) {
        self.requested_as(worker, None, 1, ran);
    }

    /// [`Self::requested_by`], of the model `ran`.
    fn requested_as(&mut self, worker: &str, call: Option<&str>, n: u8, ran: &str) {
        self.requested_but(Some(worker), (call, n), |request| {
            request["model"] = json!(ran)
        });
    }

    /// [`Self::requested_by`], with what `changes` makes of the data of the request. Where no worker is named,
    /// it is a request of the agent that made the call.
    fn requested_but(
        &mut self,
        worker: Option<&str>,
        (call, n): (Option<&str>, u8),
        changes: impl FnOnce(&mut Value),
    ) {
        let seed = GoldenLog::read(&hive_testkit::mock_api::seed::folder());
        let seed = seed.unwrap_or_else(|why| panic!("{why}"));
        let read = |text: &String| -> Value { serde_json::from_str(text).expect("a line of JSON") };
        let texts = self.hubbed.texts();
        let of_kind = |texts: &[String], kind: &str, id: Option<&str>| {
            let one = texts.iter().map(read).rfind(|event| {
                event["kind"] == kind && id.is_none_or(|id| event["data"]["harness_id"] == id)
            });
            one.unwrap_or_else(|| panic!("an event {kind}"))
        };
        let called = of_kind(&texts, "tool.called", call);
        let mut request = of_kind(&seed.texts, "model_request.completed", None);
        for field in ["at", "node", "run", "session", "turn", "agent"] {
            request[field] = called[field].clone();
        }
        let session: SessionId = serde_json::from_value(called["session"].clone()).expect("an id");
        if let Some(worker) = worker {
            let worker = ExternalId::from_reported(worker).expect("an id");
            request["agent"] = json!(AgentId::worker(session, &worker));
        }
        request["id"] = json!(format!("01a24aff-0000-700e-80ff-{n:012x}"));
        request["data"]["harness_id"] = Value::Null;
        request["data"]["model"] = json!(model("opus"));
        request["data"]["tokens"]["output"] = json!(10_000_000);
        changes(&mut request["data"]);
        self.keeps(&request);
    }

    /// Puts `event` into the log. The projections of the hub take it with the next hook.
    fn keeps(&mut self, event: &Value) {
        let Writes::Own(store) = &mut self.hubbed.hub.writes else {
            panic!("the hub of the test writes its store itself");
        };
        let kept = store
            .append(vec![event.to_string()])
            .expect("the store writes");
        assert!(
            !matches!(kept.as_slice(), [Appended::Refused(_)]),
            "{kept:?}"
        );
    }

    /// The events of the log.
    fn events(&self) -> Vec<Event> {
        let read = |text: &String| {
            let raw = RawValue::from_string(text.clone()).expect("a text of the log is JSON");
            match ReadEvent::from_text(raw) {
                Ok(ReadEvent::Read(event)) => *event,
                other => panic!("an event of the log reads: {other:?}"),
            }
        };
        self.hubbed.texts().iter().map(read).collect()
    }

    /// The items of the inbox that a reached budget raised, in the order of the log, each by the event that it
    /// names and its words.
    fn items(&self) -> Vec<(EventId, String)> {
        let Writes::Own(store) = &self.hubbed.hub.writes else {
            panic!("the hub of the test writes its store itself");
        };
        let words = |question: &BodyRef| {
            let words = store.get(question).expect("the words of the item");
            String::from_utf8(words).expect("the words are text")
        };
        let of_budget = |event: &Event| match &event.data {
            Data::NeedsYouRaised(item) => match &item.kind {
                NeedsYouKind::Budget { reached } => Some((*reached, words(&item.question))),
                _ => None,
            },
            _ => None,
        };
        self.events().iter().filter_map(of_budget).collect()
    }

    /// The names of the events of the enforcement in the log, in its order.
    fn enforced(&self) -> Vec<&'static str> {
        let name = |event: &Event| match &event.data {
            Data::BudgetReached(_) => Some("reached"),
            Data::BudgetRefused(_) => Some("refused"),
            Data::PlacementDecided(decided) if decided.level != Level::Shadow => Some("decided"),
            _ => None,
        };
        self.events().iter().filter_map(name).collect()
    }
}

/// A short name gives the model of its family that the calling agent runs on, and that is the one that answered it
/// last, whatever the session started on. The name `opus` gives an older one then than the tier has, so the router
/// does not write it into the call.
#[test]
fn the_router_reads_a_call_by_the_model_that_answered_its_agent_last() {
    let mut played = played(Homely::new("hub-answered"), Some(Level::Enforce));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    played.requested_but(None, (None, 1), |request| {
        request["model"] = json!("claude-opus-4-7");
    });
    // The hub reads what was answered with the next hook.
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    let told = played.spawns("toolu_2");
    assert_eq!(told["updatedInput"], Value::Null, "{RULES}: {told}");
}

/// The body of the command that gives the budget of `place` the cap `cap`.
fn sets(place: &Value, cap: Option<u64>) -> String {
    json!({ "place": place, "cap": cap, "unit": "money" }).to_string()
}

/// The place of a budget of the project `n`.
fn of_project(n: u8) -> Value {
    json!({ "kind": "project", "project": project_id(n) })
}

/// The hook before the call `call` of a reviewer.
fn reviewer(call: &str) -> Value {
    json!({
        "hook_event_name": "PreToolUse",
        "prompt_id": "p1",
        "tool_name": "Agent",
        "tool_use_id": call,
        "tool_input": { "subagent_type": "reviewer", "description": "a review", "prompt": "read it" },
    })
}

/// The hook of the result of the call `call`, which started the worker `worker` on the model `model`.
fn result(call: &str, worker: &str, model: &str) -> Value {
    let mut hook = reviewer(call);
    hook["hook_event_name"] = json!("PostToolUse");
    hook["tool_response"] = json!({
        "status": "completed",
        "agentId": worker,
        "resolvedModel": model,
    });
    hook
}

/// A home whose budget of a day leaves the price of one deep worker.
fn for_one(name: &str) -> Homely {
    let home = Homely::new(name);
    let cap = home.price("opus") + 1;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    home.limits(&format!(
        "[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n"
    ));
    home
}

#[test]
fn a_worker_runs_on_the_model_of_its_tier_and_the_log_says_so_once_its_result_names_it() {
    let mut played = played(Homely::new("hub-placed"), Some(Level::Enforce));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    assert_eq!(told["updatedInput"]["prompt"], "read it", "{RULES}: {told}");
    assert_eq!(
        played.enforced(),
        Vec::<&str>::new(),
        "nobody knows it yet: {RULES}"
    );
    let holds = "the shipped cap of a day holds it";
    assert_eq!(played.desk.stands(), (1, 1), "{holds}: {RULES}");

    let ran = model("opus");
    played.posts(result("toolu_1", "a1", ran.as_str()));
    assert_eq!(played.enforced(), ["decided"], "{RULES}");
    assert_eq!(played.desk.stands(), (0, 1), "it spent nothing: {RULES}");
    let events = played.events();
    let called = events
        .iter()
        .find(|event| matches!(event.data, Data::ToolCalled(_)));
    let called = called.expect("the log holds the call");
    let session = called.session.expect("a call names its session");
    let worker = ExternalId::from_reported("a1").expect("an id");
    let of_worker = events.iter().find_map(|event| match &event.data {
        Data::PlacementDecided(decided) if decided.level == Level::Enforce => {
            Some((event, decided))
        }
        _ => None,
    });
    let (event, decided) = of_worker.expect("the log holds the decision");
    assert_eq!(
        event.agent,
        Some(AgentId::worker(session, &worker)),
        "{RULES}"
    );
    assert_eq!((event.session, event.run), (called.session, called.run));
    assert_eq!(event.at, called.at, "the time of the call: {RULES}");
    assert_eq!(decided.placement.model, ran, "{RULES}");
}

#[test]
fn a_spawn_over_a_budget_is_refused_and_the_log_names_the_budget_once() {
    let mut played = played(for_one("hub-refused"), Some(Level::Enforce));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (1, 1), "{RULES}");
    // The first worker spent nothing yet. What is held for it leaves no room for the next, and reaches no
    // budget.
    let told = played.spawns("toolu_2");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    assert_eq!(
        played.desk.stands(),
        (1, 1),
        "a refusal holds nothing: {RULES}"
    );
    assert_eq!(played.enforced(), Vec::<&str>::new(), "{RULES}");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    for call in ["toolu_3", "toolu_4"] {
        let told = played.spawns(call);
        assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    }
    let written = ["decided", "reached", "refused", "refused"];
    assert_eq!(played.enforced(), written, "a day is reached once: {RULES}");
    let events = played.events();
    let reached = events.iter().find_map(|event| match &event.data {
        Data::BudgetReached(_) => Some(event.id),
        _ => None,
    });
    let named: Vec<_> = (events.iter())
        .filter_map(|event| match &event.data {
            Data::BudgetRefused(refused) => Some(refused.reached),
            _ => None,
        })
        .collect();
    assert_eq!(named, [reached, reached], "both name it: {RULES}");
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
    // The hook comes again, and the hub knows its answer no more: the list is asked, and what the first
    // take wrote is not written again.
    played.hubbed.hub.ruled = Arc::default();
    let (_, told) = played.posted(played.next, true, reviewer("toolu_4"));
    let decision = &told["hookSpecificOutput"]["permissionDecision"];
    assert_eq!(decision, "deny", "{RULES}: {told}");
    assert_eq!(played.enforced(), written, "{RULES}");
}

/// Nobody knows the routes of the project, since its file of them never loaded, and its day is reached. The
/// budget alone refuses the call, once and in its own words, whether the call starts a worker or a script of
/// some: nothing is said of the routes, nothing is held, and the call is not rewritten. The log says once that
/// the budget is reached. It has no kind for the refusal of a worker that has no tier.
#[test]
fn a_reached_budget_alone_refuses_a_worker_whose_routes_nobody_knows() {
    for level in [Level::Advise, Level::Enforce] {
        for tool in ["Agent", "Task", "Workflow"] {
            let case = format!("{level:?}, {tool}: {RULES}");
            let home = for_one("hub-unread");
            home.defines("reviewer", "model: opus\n");
            home.writes("projects/shop/router.toml", "this is no file of routes");
            // The setting of the inbox is on in a part of the cases.
            let steers = tool != "Task";
            let mut played = played_in(VERSION, home, Some(level), steers);
            let looks = |call: &str| {
                json!({
                    "hook_event_name": "PreToolUse",
                    "prompt_id": "p1",
                    "tool_name": "Bash",
                    "tool_use_id": call,
                    "tool_input": { "command": "ls" },
                })
            };
            played.posts(looks("toolu_8"));
            played.requested("a1");
            // The projections take the request with this one.
            played.posts(looks("toolu_9"));
            for call in ["toolu_1", "toolu_2"] {
                let mut call = reviewer(call);
                call["tool_name"] = json!(tool);
                let answer = played.posts(call);
                let told = &answer["hookSpecificOutput"];
                assert_eq!(told["permissionDecision"], "deny", "{case}: {answer}");
                let why = told["permissionDecisionReason"].as_str();
                let why = why.unwrap_or_default();
                assert!(why.contains("the budget of the day"), "{case}: {why}");
                for of_routes in ["routes", "router", "which rule"] {
                    assert!(!why.contains(of_routes), "{case}: {why}");
                }
                for beside in ["updatedInput", "additionalContext"] {
                    assert!(told[beside].is_null(), "{case}: {answer}");
                }
                assert_eq!(played.desk.stands(), (0, 0), "{case}");
            }
            assert_eq!(played.enforced(), ["reached"], "of both calls, {case}");
            let raised = |event: &&Event| matches!(event.data, Data::NeedsYouRaised(_));
            let items = played.events().iter().filter(raised).count();
            assert_eq!(items, usize::from(steers), "one item of both, {case}");
        }
    }
}

/// What a worker spent counts from the projections that every view of cost answers by, in the place of
/// what was held for it.
#[test]
fn what_a_worker_spent_reaches_the_budget_and_ends_its_hold() {
    let home = Homely::new("hub-spent");
    let cap = home.price("opus") * 3;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    home.limits(&format!(
        "[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n"
    ));
    let mut played = played(home, Some(Level::Enforce));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    assert_eq!(
        played.desk.stands(),
        (0, 1),
        "it holds until the next spawn: {RULES}"
    );
    let told = played.spawns("toolu_2");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (0, 0), "it is counted: {RULES}");
    assert_eq!(
        played.enforced(),
        ["decided", "reached", "refused"],
        "{RULES}"
    );
    // A call whose hook names a time of the day before is weighed by today all the same.
    played.stamped -= 86_400_000;
    let told = played.spawns("toolu_3");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
}

/// A home that launched every session that posts.
struct Every;

impl Launches for Every {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        HarnessVersion::from_reported(VERSION).ok()
    }
}

/// Two runs share the budget of a day, and each calls a worker that spends. The log may hold the hooks of
/// different runs in another order than that in which they came, since those of a run that comes back wait
/// while the others go on (`fold/line.rs`). So whichever run comes first, the same is held for the two, a
/// third worker is refused with the same words while nothing is spent, and the log names the budget reached
/// once and by the same sum.
#[test]
fn the_sum_of_a_budget_that_two_runs_share_is_the_same_whichever_comes_first() {
    let told = [["s1", "s2"], ["s2", "s1"]].map(|order| {
        let case = format!("{order:?}: {RULES}");
        let home = Homely::new("hub-shared");
        let cap = home.price("opus") * 2 + 1;
        let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
        home.limits(&format!(
            "[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n"
        ));
        let mut played = played(home, Some(Level::Enforce));
        played.hubbed.hub.launched_by(Arc::new(Every));
        played.session = "s2";
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": "/work/shop",
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let of = |session: &str| match session {
            "s1" => ("toolu_1", "a1", 1),
            _ => ("toolu_2", "a2", 2),
        };
        for session in order {
            played.session = session;
            let told = played.spawns(of(session).0);
            assert_eq!(told["updatedInput"]["model"], "opus", "{case}: {told}");
        }
        let held = played.desk.stands();
        assert_eq!(held, (2, 2), "{case}");
        played.session = "s1";
        let refused = played.spawns("toolu_3");
        assert_eq!(refused["permissionDecision"], "deny", "{case}: {refused}");
        for session in order {
            let (call, worker, n) = of(session);
            played.requested_by(worker, Some(call), n);
        }
        for session in order {
            let (call, worker, _) = of(session);
            played.session = session;
            played.posts(result(call, worker, model("opus").as_str()));
        }
        played.session = "s1";
        let over = played.spawns("toolu_4");
        assert_eq!(over["permissionDecision"], "deny", "{case}: {over}");
        assert_eq!(played.desk.stands(), (0, 0), "both are counted: {case}");
        let events = played.events();
        let runs: BTreeSet<_> = events.iter().filter_map(|event| event.run).collect();
        assert_eq!(runs.len(), 2, "two runs: {case}");
        let reached: Vec<_> = (events.iter())
            .filter_map(|event| match &event.data {
                Data::BudgetReached(reached) => Some(reached.clone()),
                _ => None,
            })
            .collect();
        let bounds: Vec<_> = (events.iter())
            .filter_map(|event| match &event.data {
                Data::BudgetRefused(refused) => Some(refused.bound.clone()),
                _ => None,
            })
            .collect();
        assert_eq!((reached.len(), bounds.len()), (1, 1), "{case}");
        // The words name the project by its folder, which lies in the home of each case.
        let home = format!("{}", played.home.home.folder().display());
        let words = [refused, over].map(|told| {
            let why = told["permissionDecisionReason"]
                .as_str()
                .unwrap_or_default();
            assert!(why.contains("the budget of the day"), "{case}: {why}");
            why.replace(&home, "")
        });
        (words, reached, bounds)
    });
    let [first, second] = &told;
    assert_eq!(first, second, "{RULES}");
}

/// A rule of the person is asked after the router. It reads the model of the tier where the router gave
/// the call one, and else the one that the worker starts on by its definition, by the id of the model.
/// A worker that it refuses never starts: nothing is held for it, and the log holds no decision. Where
/// nobody knows the model the rule reads the call alone, and the daemon says so of a call that goes on.
#[test]
fn a_rule_of_the_person_reads_the_model_that_the_worker_starts_on_with_the_router_and_without() {
    let [opus, haiku] = ["opus", "haiku"].map(|family| model(family).as_str().to_owned());
    let denies = |name: &str, when: When| Definition {
        name: name.parse().expect("a name"),
        at: vec![Point::ToolAboutToRun],
        when,
        act: Act::Deny {
            reason: "not on that model".to_owned(),
        },
        unreachable: Unreachable::Open,
        reports: false,
    };
    let of_the_model = |denied: &String| When {
        input: vec![denied.clone()],
        ..When::default()
    };
    let line = "so these rules of the file read its call alone: no-such-model";
    for (level, definition, denied, refuses, unknown) in [
        (Some(Level::Enforce), "opus", &opus, true, false),
        (Some(Level::Enforce), "haiku", &opus, true, false),
        (Some(Level::Enforce), "haiku", &haiku, false, false),
        (Some(Level::Advise), "haiku", &haiku, true, false),
        (Some(Level::Advise), "haiku", &opus, false, false),
        (None, "opus", &opus, true, false),
        (None, "haiku", &haiku, true, false),
        (None, "haiku", &opus, false, false),
        // A definition whose model does not read: the router gives the call one all the same.
        (Some(Level::Enforce), "[opus]", &haiku, false, false),
        (Some(Level::Enforce), "[opus]", &opus, true, false),
        (Some(Level::Advise), "[opus]", &opus, false, true),
        (None, "[opus]", &opus, false, true),
    ] {
        let case = format!("{level:?}, {definition}, {denied}: {RULES}");
        let home = Homely::new("hub-denied");
        home.defines("reviewer", &format!("model: {definition}\n"));
        let rules = vec![denies("no-such-model", of_the_model(denied))];
        let mut played = played_beside(VERSION, home, level, false, rules);
        let told = played.spawns("toolu_1");
        assert_eq!(
            told["permissionDecision"] == "deny",
            refuses,
            "{case}: {told}"
        );
        if refuses {
            assert_eq!(played.desk.stands(), (0, 0), "{case}");
        }
        assert_eq!(played.enforced(), Vec::<&str>::new(), "{case}");
        let said = played.said.taken();
        assert_eq!(said.contains(line), unknown, "{case}: {said}");
    }
    // Another rule refuses the call, so no worker starts on a model that nobody knows.
    let home = Homely::new("hub-denied");
    home.defines("reviewer", "model: [opus]\n");
    let rules = vec![
        denies("no-such-model", of_the_model(&opus)),
        denies("no-worker", When::default()),
    ];
    let mut played = played_beside(VERSION, home, None, false, rules);
    let told = played.spawns("toolu_1");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let said = played.said.taken();
    assert!(!said.contains(line), "{RULES}: {said}");
}

/// A desk that answers the rule of the router, and after which nobody hears the list: its thread panics, or
/// the shim of the hook gave up meanwhile.
struct Unheard {
    desk: Arc<Desk>,
    clock: Arc<SimulatedClock>,
    panics: bool,
}

impl Spawns for Unheard {
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
        let becomes = self.desk.becomes(spawn);
        assert!(!self.panics, "a rule panics in this test");
        let hour = Duration::from_millis(3_600_000).expect("a duration");
        self.clock.advance(hour);
        becomes
    }

    fn starts_on(&self, spawn: &Spawn) -> StartsOn {
        self.desk.starts_on(spawn)
    }
}

/// Where nobody hears the list, a rule that refuses then refuses the call, as the router does at enforce: its
/// worker never starts, so nothing is held for it. Without such a rule the worker starts at advise as it was asked
/// for, and its price is held. Where a budget would have refused it, the log does not say that one did.
#[test]
fn a_call_that_a_rule_refused_since_nobody_heard_the_list_holds_nothing() {
    for (panics, is_reached) in [(true, false), (false, false), (false, true)] {
        for (level, unreachable, held) in [
            (Level::Enforce, Unreachable::Closed, 0),
            (Level::Enforce, Unreachable::Open, 0),
            (Level::Advise, Unreachable::Closed, 0),
            (Level::Advise, Unreachable::Open, 1),
        ] {
            let case = format!("{panics}, {is_reached}, {level:?}, {unreachable:?}: {RULES}");
            let home = for_one("hub-unheard");
            if is_reached {
                home.limits("[limits]\nbudget_per_day_usd = 0\n");
            }
            home.defines("reviewer", "model: opus\n");
            let rule = Definition {
                name: "has-to-be-asked".parse().expect("a name"),
                at: vec![Point::ToolAboutToRun],
                when: When {
                    input: vec!["what no call holds".to_owned()],
                    ..When::default()
                },
                act: Act::Deny {
                    reason: "no".to_owned(),
                },
                unreachable,
                reports: false,
            };
            let asks = |desk: &Arc<Desk>, clock: &Arc<SimulatedClock>| {
                let (desk, clock) = (Arc::clone(desk), Arc::clone(clock));
                Arc::new(Unheard {
                    desk,
                    clock,
                    panics,
                }) as Arc<dyn Spawns>
            };
            let list = (Some(level), false, vec![rule]);
            let mut played = played_asking(VERSION, home, list, asks);
            let (_, told) = played.posted(9, true, reviewer("toolu_1"));
            assert_eq!(played.desk.stands(), (held, held), "{case}: {told}");
            assert_eq!(played.enforced(), Vec::<&str>::new(), "{case}");
        }
    }
}

#[test]
fn a_worker_whose_host_is_done_keeps_what_is_held_for_its_own_calls() {
    let mut played = played(Homely::new("hub-nested"), Some(Level::Enforce));
    let of_worker = |mut hook: Value| {
        hook["agent_id"] = json!("a1");
        hook["agent_type"] = json!("reviewer");
        hook
    };
    played.posts(of_worker(json!({ "hook_event_name": "SubagentStart" })));
    // Nobody knows the model of the worker yet, so its call has to name one.
    let mut call = of_worker(reviewer("toolu_1"));
    call["tool_input"]["model"] = json!("opus");
    let told = played.posts(call)["hookSpecificOutput"].take();
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (1, 1), "{RULES}");
    played
        .posts(json!({ "hook_event_name": "Stop", "prompt_id": "p1", "stop_hook_active": false }));
    assert_eq!(played.desk.stands(), (1, 1), "the worker goes on: {RULES}");
    played.posts(of_worker(json!({ "hook_event_name": "SubagentStop" })));
    assert_eq!(played.desk.stands(), (0, 0), "the worker is done: {RULES}");
}

/// The item of a reached budget is raised once, in the job that writes that it was reached, and only
/// where the setting of the inbox is on. Its words say what of the spend is an estimate, where a worker
/// ran on a model that has no price.
#[test]
fn a_reached_budget_raises_one_item_that_goes_with_its_day() {
    let opus = model("opus");
    let new = "claude-opus-99";
    for (steer, ran) in [(false, opus.as_str()), (true, opus.as_str()), (true, new)] {
        let home = for_one("hub-item");
        let mut played = played_in(VERSION, home, Some(Level::Enforce), steer);
        played.spawns("toolu_1");
        played.requested_of("a1", ran);
        played.posts(result("toolu_1", "a1", model("opus").as_str()));
        for call in ["toolu_2", "toolu_3"] {
            played.spawns(call);
        }
        let written = ["decided", "reached", "refused", "refused"];
        assert_eq!(played.enforced(), written, "{RULES}");
        let events = played.events();
        let mut reached = events.iter().filter_map(|event| match &event.data {
            Data::BudgetReached(reached) => Some((event.id, reached.day.as_ref()?.until)),
            _ => None,
        });
        let (reached, until) = reached.next().expect("the budget of a day is reached");
        let raised: Vec<_> = (events.iter())
            .filter_map(|event| match &event.data {
                Data::NeedsYouRaised(item) => Some(item),
                _ => None,
            })
            .collect();
        assert_eq!(raised.len(), usize::from(steer), "{RULES}");
        for item in raised {
            assert_eq!(item.kind, NeedsYouKind::Budget { reached }, "{RULES}");
            assert_eq!(item.deadline, Some(until), "it goes with its day: {RULES}");
            assert_eq!(item.options, Vec::new(), "{RULES}");
            let Writes::Own(store) = &played.hubbed.hub.writes else {
                panic!("the hub of the test writes its store itself");
            };
            let words = store.get(&item.question).expect("the words of the item");
            let words = String::from_utf8(words).expect("the words are text");
            let price = format!("{new} has a price that takes the place of the estimate");
            assert_eq!(
                words.contains(" spent, and an estimated $"),
                ran == new,
                "{words}"
            );
            assert_eq!(words.contains(&price), ran == new, "{words}");
        }
    }
}

/// The item names the sessions whose workers nothing holds as long as they go on. No hook says the end of one that is
/// lost, or that was stopped from outside.
#[test]
fn the_item_of_a_reached_budget_names_no_session_that_is_over() {
    struct Two;
    impl crate::daemon::ruled::Launches for Two {
        fn version(&self, _: &str, session: &str) -> Option<HarnessVersion> {
            let version = if session == "s1" { "9.9.9" } else { VERSION };
            Some(HarnessVersion::from_reported(version).expect("a version"))
        }
    }
    for is_lost in [false, true] {
        let mut played = played_in(
            "9.9.9",
            for_one("hub-item-lost"),
            Some(Level::Enforce),
            true,
        );
        played.hubbed.hub.launched_by(Arc::new(Two));
        played.spawns("toolu_1");
        let texts = played.hubbed.texts();
        let mut events = (texts.iter())
            .map(|text| -> Value { serde_json::from_str(text).expect("a line of JSON") });
        let mut end = events
            .find(|event| event["kind"] == "session.started")
            .expect("the start of the first session");
        let first = end["session"].as_str().expect("an id").to_owned();
        if is_lost {
            let after = Timestamp::from_unix_millis(played.stamped + 100_000);
            end["id"] = json!("01a24aff-0000-700e-80ff-000000000002");
            end["at"] = json!(after.expect("a time"));
            end["kind"] = json!("session.ended");
            end["source"] = json!("hive");
            end["data"] = json!({ "cause": { "kind": "lost" }, "harness_id": null });
            played.keeps(&end);
        }
        played.session = "s2";
        played.version = VERSION;
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": "/work/shop",
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        played.spawns("toolu_2");
        played.requested("a1");
        played.posts(result("toolu_2", "a1", model("opus").as_str()));
        played.spawns("toolu_3");
        let events = played.events();
        let item = events.iter().find_map(|event| match &event.data {
            Data::NeedsYouRaised(item) => Some(&item.question),
            _ => None,
        });
        let Writes::Own(store) = &played.hubbed.hub.writes else {
            panic!("the hub of the test writes its store itself");
        };
        let words = store.get(item.expect("the budget raises an item"));
        let words = String::from_utf8(words.expect("the words of the item")).expect("text");
        assert_eq!(words.contains(&first), !is_lost, "{RULES}: {words}");
    }
}

/// A session that Hive was not tested with may end without a hook that says so, and go on in a version that Hive
/// was tested with. Its workers are held from then on, so the item does not name it.
#[test]
fn the_item_of_a_reached_budget_names_no_session_that_goes_on_in_a_tested_version() {
    for goes_on_in in ["9.9.9", VERSION] {
        let home = for_one("hub-item-tested");
        let mut played = played_in("9.9.9", home, Some(Level::Enforce), true);
        played.spawns("toolu_1");
        let start = |source: &str| {
            json!({
                "hook_event_name": "SessionStart",
                "cwd": "/work/shop",
                "source": source,
                "model": model("opus").as_str(),
            })
        };
        // Another session, which Hive was tested with, reaches the budget.
        let versions = [("s1", goes_on_in), ("s2", VERSION)];
        played.hubbed.hub.launched_by(Arc::new(In(versions)));
        played.version = goes_on_in;
        played.posts(start("resume"));
        let first = played.events().iter().find_map(|event| event.session);
        let first = first.expect("the first session").to_string();
        (played.session, played.version) = ("s2", VERSION);
        played.posts(start("startup"));
        played.spawns("toolu_2");
        played.requested("a1");
        played.posts(result("toolu_2", "a1", model("opus").as_str()));
        played.spawns("toolu_3");
        let items = played.items();
        let [(_, words)] = &items[..] else {
            panic!("the budget raises one item: {items:?}");
        };
        let is_named = words.contains(&first);
        assert_eq!(is_named, goes_on_in != VERSION, "{RULES}: {words}");
    }
}

/// The sessions of a test, each in the version in which Hive launched it.
struct In([(&'static str, &'static str); 2]);

impl crate::daemon::ruled::Launches for In {
    fn version(&self, _: &str, session: &str) -> Option<HarnessVersion> {
        let (_, version) = self.0.iter().find(|(of, _)| *of == session)?;
        Some(HarnessVersion::from_reported(version).expect("a version"))
    }
}

/// The daemon may have forgotten what it answered to a hook that comes again under its stamp, as after a
/// restart, and asks the list anew. It writes nothing of that, so no item names an event that is not in the log.
#[test]
fn a_hook_that_comes_again_raises_no_item_of_a_budget_that_is_not_written_as_reached() {
    let home = for_one("hub-item-again");
    let mut played = played_in(VERSION, home, Some(Level::Enforce), true);
    played.spawns("toolu_1");
    let n = played.next;
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    *lock(&played.hubbed.hub.ruled) = Default::default();
    let (_, told) = played.posted(n, true, reviewer("toolu_1"));
    let told = &told["hookSpecificOutput"];
    assert_eq!(told["permissionDecision"], "deny", "it is asked: {told}");
    assert_eq!(played.items(), [], "nothing is written: {RULES}");
    played.spawns("toolu_2");
    let events = played.events();
    let mut reached = (events.iter())
        .filter(|event| matches!(event.data, Data::BudgetReached(_)))
        .map(|event| event.id);
    let items = played.items();
    let named: Vec<EventId> = items.iter().map(|(of, _)| *of).collect();
    assert_eq!(named, [reached.next().expect("it is reached")], "{RULES}");
    assert_eq!(reached.next(), None, "{RULES}");
}

#[test]
fn a_call_that_failed_and_one_that_its_turn_left_give_back_what_was_held() {
    let mut played = played(for_one("hub-gives-back"), Some(Level::Enforce));
    let spawned = |played: &mut Played, call: &str| {
        let told = played.spawns(call);
        assert_eq!(
            told["updatedInput"]["model"], "opus",
            "{call}: {RULES}: {told}"
        );
        assert_eq!(played.desk.stands(), (1, 1), "{call}: {RULES}");
    };
    spawned(&mut played, "toolu_1");
    let mut failed = reviewer("toolu_1");
    failed["hook_event_name"] = json!("PostToolUseFailure");
    failed["error"] = json!("no such worker");
    played.posts(failed);
    assert_eq!(played.desk.stands(), (0, 0), "it failed: {RULES}");
    let outcomes = |played: &Played| {
        let ended = |event: &Event| match &event.data {
            Data::ToolFinished(finished) => Some(finished.outcome),
            _ => None,
        };
        played.events().iter().filter_map(ended).collect::<Vec<_>>()
    };
    assert_ne!(outcomes(&played), [ToolOutcome::Ok]);

    spawned(&mut played, "toolu_2");
    played
        .posts(json!({ "hook_event_name": "Stop", "prompt_id": "p1", "stop_hook_active": false }));
    assert_eq!(played.desk.stands(), (0, 0), "its turn ended: {RULES}");

    // The hook of the end of its turn was lost, and the next turn of the agent ends.
    spawned(&mut played, "toolu_4");
    let next =
        json!({ "hook_event_name": "UserPromptSubmit", "prompt_id": "p2", "prompt": "go on" });
    played.posts(next);
    assert_eq!(played.desk.stands(), (1, 1), "no turn ended: {RULES}");
    played
        .posts(json!({ "hook_event_name": "Stop", "prompt_id": "p2", "stop_hook_active": false }));
    assert_eq!(played.desk.stands(), (0, 0), "a later turn ended: {RULES}");

    spawned(&mut played, "toolu_3");
    played.posts(json!({ "hook_event_name": "SessionEnd", "reason": "other" }));
    assert_eq!(played.desk.stands(), (0, 0), "its session ended: {RULES}");
    assert_eq!(
        played.enforced(),
        Vec::<&str>::new(),
        "no worker, no decision: {RULES}"
    );
}

#[test]
fn a_hook_whose_batch_is_not_written_leaves_the_desk_as_it_stood() {
    let mut played = played(for_one("hub-not-kept"), Some(Level::Enforce));
    let stamp = played.next + 1;
    played.appends_fail.store(1, Ordering::SeqCst);
    let (status, _) = played.posted(stamp, true, reviewer("toolu_1"));
    assert_ne!(status, 200, "the store fails the batch");
    assert_eq!(played.desk.stands(), (0, 0), "a call: {RULES}");
    // Its hook comes again, and the budget has room for it as before.
    let (status, told) = played.posted(stamp, true, reviewer("toolu_1"));
    let model_of = &told["hookSpecificOutput"]["updatedInput"]["model"];
    assert_eq!((status, model_of), (200, &json!("opus")), "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (1, 1), "{RULES}");

    let ran = model("opus");
    played.appends_fail.store(1, Ordering::SeqCst);
    let (status, _) = played.posted(stamp + 1, true, result("toolu_1", "a1", ran.as_str()));
    assert_ne!(status, 200, "the store fails the batch");
    assert_eq!(played.desk.stands(), (1, 1), "a result: {RULES}");
    let again = played.posted(stamp + 1, true, result("toolu_1", "a1", ran.as_str()));
    assert_eq!(again.0, 200);
    assert_eq!(played.enforced(), ["decided"], "{RULES}");
}

/// What the log holds of a worker and of its refusal goes through the door of its job, as what the hook brings does.
/// These events hold ids, tiers and money, and beside them names out of the files of the home. So a value of the
/// vault that is such a name, here that of a model, stands in none of them, and changes nothing of what is decided. What
/// the daemon says of the worker goes through that door as well.
#[test]
fn a_value_in_what_is_decided_of_a_worker_stands_in_no_event_and_changes_no_answer() {
    let value: &str = model("opus").as_str().to_owned().leak();
    let ran = |guarded: bool| {
        let mut played = played(for_one("hub-planted"), Some(Level::Enforce));
        if guarded {
            let (sanitizer, told, _) = crate::sanitizer::tests::guarding();
            told.guards(&[("vault:acme/model", value)]);
            sanitizer.ready();
            played.hubbed.hub.guard = Some(sanitizer);
        }
        let started = played.spawns("toolu_1");
        played.requested("a1");
        played.posts(result("toolu_1", "a1", model("sonnet").as_str()));
        let refused = played.spawns("toolu_2");
        let said = played.said.taken();
        assert!(
            said.contains("the harness chose another"),
            "{RULES}: {said}"
        );
        assert_eq!(said.contains(value), !guarded, "{RULES}: {said}");
        let texts = played.hubbed.texts();
        let decided = (texts.iter()).find(|text| text.contains("\"placement.decided\""));
        let decided = decided.expect("the log holds what was decided").to_owned();
        let kinds = [
            refused["permissionDecision"].clone(),
            started["updatedInput"].clone(),
        ];
        (kinds, played.enforced(), decided)
    };
    let ((open, events, plain), (guarded, masked, decided)) = (ran(false), ran(true));
    assert_eq!(open[0], "deny", "{RULES}");
    assert_eq!((guarded, &masked), (open, &events), "{RULES}");
    assert_eq!(masked, ["decided", "reached", "refused"], "{RULES}");
    assert!(plain.contains(value), "the case plants it: {plain}");
    let is_masked = decided.contains("vault:acme/model") && !decided.contains(value);
    assert!(is_masked, "{RULES}: {decided}");
}

/// Nobody can say whether a value stands in the words about a call while the vault cannot be asked. So the harness
/// reads that they are left out, and what is decided stays. The words of a call that nobody could judge are the same
/// for each call, so they go out as they are, and so does every word in a home without a vault.
#[test]
fn the_words_about_a_call_name_nothing_of_it_while_the_vault_cannot_be_asked() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    // Whether the vault is open, each time that it is asked. It is asked anew where its values changed.
    let ran = |level: Level, opens: &[bool]| {
        let home = for_one("hub-closed");
        home.defines("reviewer", "model: opus\n");
        let mut played = played(home, Some(level));
        if !opens.is_empty() {
            let (sanitizer, told, _) = guarding();
            for is_open in opens {
                told.closes((!is_open).then_some("locked"));
                told.guards(&[(HANDLE, "planted-value-03")]);
                sanitizer.ready();
            }
            played.hubbed.hub.guard = Some(sanitizer);
        }
        // What this one holds leaves too little for the next. A budget that is reached refuses at advise as well.
        played.spawns("toolu_1");
        let home = json!(played.home.home.folder()).to_string();
        let home = home.trim_matches('"').to_owned();
        let of_budget = played.spawns("toolu_2").to_string();
        let of_budget = serde_json::from_str::<Value>(&of_budget.replace(&home, "home"));
        // The log does not hold this session.
        played.hubbed.hub.launched_by(Launched::with("s2", VERSION));
        played.session = "s2";
        let of_nobody = played.spawns("toolu_3");
        (of_budget.expect("an answer"), of_nobody, played.enforced())
    };
    for (level, key, left_out, unknown) in [
        (
            Level::Enforce,
            "permissionDecisionReason",
            "The reason is left out",
            "So it refused the call, and nothing was started",
        ),
        (
            Level::Advise,
            "additionalContext",
            "Hive has words about this call that are left out",
            "It starts as its call asks for it",
        ),
    ] {
        let says = |told: &Value| told[key].as_str().unwrap_or_default().to_owned();
        let (plain, of_nobody, events) = ran(level, &[]);
        let words = says(&plain);
        assert!(words.contains("shop"), "it names the project: {plain}");
        assert_eq!(
            ran(level, &[true]),
            (plain.clone(), of_nobody.clone(), events.clone())
        );
        // It is closed from the first on, or its values were known before.
        for opens in [&[false][..], &[true, false]] {
            let (closed, of_nobody_closed, events_closed) = ran(level, opens);
            let words = says(&closed);
            assert!(words.contains(left_out), "{RULES}: {words}");
            let names = ["shop", "reviewer", "opus", "sonnet", "tier"];
            assert!(
                !names.iter().any(|name| words.contains(name)),
                "{RULES}: {words}"
            );
            assert_eq!(
                closed["permissionDecision"], plain["permissionDecision"],
                "{RULES}"
            );
            assert_eq!(events_closed, events, "{RULES}");
            assert!(says(&of_nobody).contains(unknown), "{RULES}: {of_nobody}");
            assert_eq!(of_nobody_closed, of_nobody, "{RULES}");
        }
    }
}

/// What a rule of the person says of a call of a worker goes out while the vault is closed, as it does at every other
/// tool. What the router says beside it is left out all the same.
#[test]
fn the_words_of_a_rule_of_the_person_go_out_while_the_vault_cannot_be_asked() {
    let words = "ask the person for a review";
    let left_out = "that are left out";
    let acts = [
        (
            Act::Deny {
                reason: words.to_owned(),
            },
            "permissionDecisionReason",
            false,
        ),
        (
            Act::AddContext {
                text: words.to_owned(),
            },
            "additionalContext",
            true,
        ),
    ];
    for (act, key, has_more) in acts {
        let says = Definition {
            name: "of-the-person".parse().expect("a name"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                input: vec!["reviewer".to_owned()],
                ..When::default()
            },
            act,
            unreachable: Unreachable::Open,
            reports: false,
        };
        let mut played = played_beside(
            VERSION,
            Homely::new("hub-of-the-person"),
            Some(Level::Advise),
            false,
            vec![says],
        );
        let (sanitizer, told, _) = crate::sanitizer::tests::guarding();
        told.closes(Some("locked"));
        sanitizer.ready();
        played.hubbed.hub.guard = Some(sanitizer);
        let told = played.spawns("toolu_1");
        let read = told[key].as_str().unwrap_or_default();
        assert!(read.contains(words), "{key}: {told}");
        assert_eq!(read.contains(left_out), has_more, "{key}: {told}");
    }
}

/// Of the two hooks of one firing the first may come before the hub knows of the launch of their session, so it
/// is asked nothing (`twins.rs`). The second is asked, and what came of the worker is written with it, once, and
/// the item of the budget that it reached is raised with it. Where both are asked they get one answer, for one
/// worker.
#[test]
fn the_two_hooks_of_one_firing_hold_and_write_one_worker() {
    for first_is_asked in [false, true] {
        twins(first_is_asked);
    }
}

fn twins(first_is_asked: bool) {
    let mut played = played_in(VERSION, for_one("hub-twins"), Some(Level::Enforce), true);
    let ran = model("opus");
    let hooks = [
        (reviewer("toolu_1"), "a call"),
        (result("toolu_1", "a1", ran.as_str()), "a result"),
        (reviewer("toolu_2"), "a refused call"),
    ];
    let mut n = played.next;
    for (hook, what) in hooks {
        // The projections take it with this hook, so the next call finds the budget spent.
        if what == "a result" {
            played.requested("a1");
        }
        let what = format!("{what}, the first is asked: {first_is_asked}");
        let knows = if first_is_asked { "s1" } else { "another" };
        played
            .hubbed
            .hub
            .launched_by(Launched::with(knows, VERSION));
        n += 1;
        let (status, first) = played.posted(n, false, hook.clone());
        assert_eq!(status, 200, "{what}");
        played.hubbed.hub.launched_by(Launched::with("s1", VERSION));
        n += 1;
        let (status, second) = played.posted(n, true, hook.clone());
        assert_eq!(status, 200, "{what}");
        let expected = if first_is_asked { second } else { Value::Null };
        assert_eq!(first, expected, "{what}");
        let (enforced, stands) = (played.enforced(), played.desk.stands());
        // The hook comes again under its stamp.
        let (status, _) = played.posted(n, true, hook);
        assert_eq!(status, 200, "{what}");
        assert_eq!(played.enforced(), enforced, "{what}, once: {RULES}");
        assert_eq!(played.desk.stands(), stands, "{what}, once: {RULES}");
    }
    assert_eq!(
        played.enforced(),
        ["decided", "reached", "refused"],
        "{RULES}"
    );
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
    let events = played.events();
    let raised = (events.iter()).filter(|event| matches!(event.data, Data::NeedsYouRaised(_)));
    assert_eq!(raised.count(), 1, "one item of the budget: {RULES}");
}

#[test]
fn a_list_without_the_router_asks_for_no_facts() {
    for (level, asks) in [
        (None, false),
        (Some(Level::Shadow), false),
        (Some(Level::Advise), true),
        (Some(Level::Enforce), true),
    ] {
        let mut played = played(for_one("hub-no-router"), level);
        played.spawns("toolu_1");
        let mut call = reviewer("toolu_2");
        call["tool_name"] = json!("Bash");
        call["tool_input"] = json!({ "command": "just test" });
        played.posts(call);
        let asked = played.asked.load(Ordering::SeqCst);
        assert_eq!(asked, usize::from(asks), "{level:?}: {RULES}");
    }
}

/// The folder of another session, in a worktree whose main checkout declares the project 1.
const OTHER: &str = "/work/other";

/// The other session spends what the day of the project 1 has, and asks for no worker. The daemon learns
/// that the project holds its run before it weighs the worker of the first one, also where it started
/// after all of that, and where it had asked every place before the other one started, with a list that asks
/// the router since then or with one that does not.
#[test]
fn what_a_run_that_asks_for_no_worker_spent_counts_in_the_project_of_its_main_checkout() {
    let enforce = Some(Level::Enforce);
    for (is_known, starts_again, since, is_read_ahead) in [
        (false, false, None, false),
        (true, false, None, false),
        (true, false, None, true),
        (true, true, None, false),
        (true, true, None, true),
        (true, false, Some(enforce), false),
        (true, false, Some(enforce), true),
        (true, false, Some(None), false),
        (true, false, Some(None), true),
    ] {
        let case = format!("{is_known}, {starts_again}, {since:?}, {is_read_ahead}: {RULES}");
        let mut played = played(for_one("hub-beside"), enforce);
        let places = |played: &mut Played| {
            let registry = played.home.registry();
            let files = registry.current();
            let mut projects = files.all::<ProjectKind>().into_iter();
            let main = projects.find(|one| one.definition.id == project_id(1));
            let main = main.expect("the file of the project 1").origin.clone();
            let ground = Ground {
                registry: Mutex::new(registry),
                home: played.home.home.folder().to_owned(),
                asked: Arc::clone(&played.asked),
                worktree: is_known.then_some((OTHER, main)),
            };
            let desk = Arc::clone(&played.desk);
            played.hubbed.hub.place_workers(desk, Arc::new(ground));
        };
        places(&mut played);
        let looks = json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "tool_name": "Bash",
            "tool_use_id": "toolu_0",
            "tool_input": { "command": "ls" },
        });
        if let Some(level) = since {
            let reading = played.hubbed.hub.learns_ahead();
            let _ = reading.map(|reading| reading.learns());
            played.lists(level);
            played.posts(looks.clone());
        }
        played.session = "s2";
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": OTHER,
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        played.posts(looks);
        played.requested("w1");
        played.posts(json!({
            "hook_event_name": "Stop",
            "prompt_id": "p1",
            "stop_hook_active": false,
        }));
        if starts_again {
            places(&mut played);
        }
        if since.is_some() {
            played.lists(enforce);
        }
        played.session = "s1";
        if is_read_ahead {
            let call = played.input(reviewer("toolu_1")).to_string();
            let call = Call::of(call.as_bytes()).expect("the call of a worker");
            let reading = played.reads(HARNESS, call).expect("the router is asked");
            played.laid = Some(Arc::new(reading.read(&SoFar::default())));
            let left = played.hubbed.hub.learns_ahead();
            assert!(left.is_none(), "each was asked once: {case}");
        }
        let before = played.asked.load(Ordering::SeqCst);
        let told = played.spawns("toolu_1");
        assert_eq!(
            told["permissionDecision"] == "deny",
            is_known,
            "{case}: {told}"
        );
        let read = played.asked.load(Ordering::SeqCst) - before;
        assert_eq!(read == 0, is_read_ahead, "{read} in the job: {case}");
        assert!(played.hubbed.hub.learns_ahead().is_none(), "{case}");
    }
}

/// The main checkout of the session's worktree names another project than it did when the daemon asked the
/// place of the run. The next call of a worker there counts in that project as well, whose day is over.
#[test]
fn a_call_reads_again_which_projects_hold_its_own_run() {
    let home = Homely::new("hub-main-changed");
    let limits = "name = \"till\"\n[limits]\nbudget_per_day_usd = 0.000001\n";
    home.writes("projects/till/project.toml", &world::declares(3, limits));
    let mut played = played(home, Some(Level::Enforce));
    for (call, is_held) in [("toolu_1", false), ("toolu_2", true)] {
        if is_held {
            let registry = played.home.registry();
            let files = registry.current();
            let mut projects = files.all::<ProjectKind>().into_iter();
            let main = projects.find(|one| one.definition.id == project_id(3));
            let main = main.expect("the file of the project 3").origin.clone();
            let placing = played.hubbed.hub.placing.as_mut();
            placing.expect("the hub places workers").grounds = Arc::new(Ground {
                registry: Mutex::new(registry),
                home: played.home.home.folder().to_owned(),
                asked: Arc::clone(&played.asked),
                worktree: Some(("/work/shop", main)),
            });
        }
        let told = played.spawns(call);
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(is_refused, is_held, "{call}: {RULES}: {told}");
        let left = played.hubbed.hub.learns_ahead();
        assert!(left.is_none(), "{call}: its place was asked: {RULES}");
    }
}

/// Two readings that were begun for the same places ask each of them once.
#[test]
fn a_place_that_two_readings_name_is_asked_once() {
    let played = played(Homely::new("hub-asked-once"), Some(Level::Enforce));
    let reading = || played.hubbed.hub.learns_ahead();
    let readings = [reading(), reading()];
    for reading in readings {
        let reading = reading.expect("the place of the session is to be asked");
        assert_eq!(reading.learns(), Some(true), "{RULES}");
    }
    assert_eq!(played.asked.load(Ordering::SeqCst), 1, "{RULES}");
}

/// A cap that the person set by a command holds the first worker after a start of the daemon. What the log said
/// before of a budget that was reached is known as well, so it is not said twice.
#[test]
fn a_cap_that_the_person_set_holds_the_first_worker_after_a_start() {
    let place = json!({ "kind": "project", "project": project_id(2) });
    let kept = |n: u8, kind: &str, data: Value| {
        let by_hand = json!({ "kind": "person", "person": "01a24aff-0000-700e-80ff-0000000000ff" });
        json!({
            "id": format!("01a24aff-0000-700e-80ff-0000000001{n:02x}"),
            "at": format!("2030-01-01T07:{n:02}:00.000Z"),
            "node": "01a24aff-0000-700e-80ff-0000000000fe",
            "source": "hive",
            "run": null, "agent": null, "session": null, "turn": null,
            "actor": if kind == "budget.set" { by_hand } else { Value::Null },
            "kind": kind,
            "version": 1,
            "data": data,
        })
    };
    let set = json!({ "budget": place, "cap": 0, "unit": "money" });
    let day = json!({ "from": "2030-01-01T00:00:00.000Z", "until": "2030-01-02T00:00:00.000Z" });
    let reached = json!({
        "budget": place, "day": day, "cap": 0, "unit": "money", "spent": 0, "unpriced": 0,
    });
    let kept = [
        kept(1, "budget.set", set),
        kept(2, "budget.reached", reached),
    ];
    for (kept, written) in [
        (&kept[..0], &[][..]),
        (&kept[..1], &["reached", "refused"][..]),
        (&kept[..], &["reached", "refused"][..]),
    ] {
        let home = Homely::new("hub-cap-kept");
        let list = (Some(Level::Enforce), false, Vec::new());
        let itself =
            |desk: &Arc<Desk>, _: &Arc<SimulatedClock>| Arc::clone(desk) as Arc<dyn Spawns>;
        let mut played = played_over(VERSION, home, list, itself, kept);
        let told = played.spawns("toolu_1");
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(is_refused, !kept.is_empty(), "{RULES}: {told}");
        assert_eq!(played.enforced(), written, "{RULES}");
    }
}

/// The view of the writer is taken again from copies of the projections, as after a group came back. What
/// the log said of budgets before and since these were copied is in it, so no budget is said to be reached twice.
#[test]
fn the_view_of_the_writer_that_is_taken_again_knows_which_budgets_were_reached() {
    let mut played = played(for_one("hub-view-again"), Some(Level::Enforce));
    let looks = |call: &str| {
        json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "tool_name": "Bash",
            "tool_use_id": call,
            "tool_input": { "command": "ls" },
        })
    };
    played.spawns("toolu_1");
    played.requested("a1");
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    let before = Viewed::taken(&played.hubbed.hub.projections());
    played.spawns("toolu_2");
    let reached = |played: &Played| {
        let enforced = played.enforced().into_iter();
        enforced.filter(|event| *event == "reached").count()
    };
    assert_eq!(reached(&played), 1, "{RULES}");
    // The projections take the refusal with this one.
    played.posts(looks("toolu_9"));

    let hub = &played.hubbed.hub;
    let Writes::Own(store) = &hub.writes else {
        panic!("the hub of the test writes its store itself");
    };
    let followers = hub.projections();
    let told = one_of::<Told>(&followers);
    assert!(*told != Told::default(), "a budget was reached");
    for copies in [before, Viewed::taken(&followers)] {
        let mut viewed = Viewed::default();
        let taken = viewed.again(copies, store, read_own::<ReadsFail>);
        taken.expect("the store of the test reads");
        assert!(viewed.told == *told, "{RULES}");
    }
}

/// [`Ground`], where the place [`OTHER`] is read once the test lets it go.
struct Halts {
    ground: Ground,
    began: Mutex<mpsc::Sender<()>>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Grounds for Halts {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let folder = place.map(|place| place.folder.as_str().replace('\\', "/"));
        if folder.is_some_and(|folder| folder.ends_with(OTHER)) {
            lock(&self.began).send(()).expect("the test hears of it");
            let gone = lock(&self.goes).recv_timeout(WITHIN);
            gone.expect("the test lets the read go");
        }
        self.ground.stands(place)
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        self.ground.types(place, config)
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        self.ground.folders(project, here)
    }
}

/// While the place of another run is read, the router judges a worker by what is known, and its call says
/// what the budgets may lack. The next call does not begin to read that place again, and does not wait for
/// it. Once it was read the budgets hold what was spent there, and no call says so any more.
#[test]
fn a_worker_is_judged_by_what_is_known_while_the_place_of_another_run_is_read() {
    is_judged_while_another_place_is_read("hub-one-learner-advises", Level::Advise);
    is_judged_while_another_place_is_read("hub-one-learner-enforces", Level::Enforce);
}

/// The case above at `level`, in the home `name`. An advice holds what the budgets may lack, and beside a call that was
/// rewritten a rule of its own says it, which is no part of this case.
fn is_judged_while_another_place_is_read(name: &str, level: Level) {
    let mut played = played(for_one(name), Some(level));
    let registry = played.home.registry();
    let files = registry.current();
    let mut projects = files.all::<ProjectKind>().into_iter();
    let main = projects.find(|one| one.definition.id == project_id(1));
    let main = main.expect("the file of the project 1").origin.clone();
    let (began, begins) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let halts = Halts {
        ground: Ground {
            registry: Mutex::new(registry),
            home: played.home.home.folder().to_owned(),
            asked: Arc::clone(&played.asked),
            worktree: Some((OTHER, main)),
        },
        began: Mutex::new(began),
        goes: Mutex::new(goes),
    };
    let desk = Arc::clone(&played.desk);
    played.hubbed.hub.place_workers(desk, Arc::new(halts));
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": OTHER,
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    played.session = "s1";
    let reading = |played: &Played, call: &str| {
        let input = played.input(reviewer(call)).to_string();
        let call = Call::of(input.as_bytes()).expect("the call of a worker");
        played.reads(HARNESS, call).expect("the router is asked")
    };
    let lacks = "has not read yet where each run works";

    let so_far = SoFar::default();
    let (first, told) = (reading(&played, "toolu_1"), so_far.clone());
    let learner = std::thread::spawn(move || first.read(&told));
    begins
        .recv_timeout(WITHIN)
        .expect("the place of s2 is read");
    let known = so_far.taken();
    assert!(
        known.files().is_ok_and(|files| !files.all && files.late),
        "{RULES}"
    );
    played.laid = Some(Arc::new(known));
    let told = played.spawns("toolu_1");
    if level == Level::Advise {
        let says = told["additionalContext"].as_str().unwrap_or_default();
        assert!(says.contains(lacks), "{RULES}: {told}");
    } else {
        assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    }

    let second = reading(&played, "toolu_2").read(&SoFar::default());
    assert!(
        second.files().is_ok_and(|files| !files.all && files.late),
        "{RULES}"
    );
    assert!(begins.try_recv().is_err(), "one reading of it: {RULES}");
    played.laid = Some(Arc::new(second));
    let told = played.spawns("toolu_2");
    if level == Level::Enforce {
        assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    }

    go.send(()).expect("the reading waits");
    let whole = learner.join().expect("the reading ends");
    assert!(
        whole.files().is_ok_and(|files| files.all && !files.late),
        "{RULES}"
    );
    assert!(played.hubbed.hub.learns_ahead().is_none(), "{RULES}");
    let third = reading(&played, "toolu_3").read(&SoFar::default());
    assert!(
        third.files().is_ok_and(|files| files.all && !files.late),
        "{RULES}"
    );
    assert!(begins.try_recv().is_err(), "it is asked once: {RULES}");
}

/// The project 3 stands in a repository of its own, whose file alone says that it is below the project 1.
/// It spent the day of that one before the daemon started again, and then a session of the project 2, which
/// is below the project 1 as well, asks for a worker before any session of the project 3 does.
#[test]
fn what_was_spent_in_a_checkout_that_a_new_daemon_has_not_read_counts_in_the_project_above() {
    for (starts_again, is_read_ahead) in [(false, false), (true, false), (true, true)] {
        let case = format!("{starts_again}, {is_read_ahead}: {RULES}");
        let mut played = played(for_one("hub-anew"), Some(Level::Enforce));
        let of_till = "name = \"till\"\nparent = \"shop\"\n";
        played
            .home
            .writes("till/.hive/project.toml", &world::declares(3, of_till));
        let begins = |played: &mut Played| {
            let checkouts = Checkouts::of(played);
            let desk = Arc::clone(&played.desk);
            played.hubbed.hub.place_workers(desk, Arc::new(checkouts));
        };
        begins(&mut played);
        played.session = "s2";
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": played.home.home.folder().join("till"),
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        played.posts(json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "tool_name": "Bash",
            "tool_use_id": "toolu_0",
            "tool_input": { "command": "ls" },
        }));
        played.requested("w1");
        played.posts(json!({
            "hook_event_name": "Stop",
            "prompt_id": "p1",
            "stop_hook_active": false,
        }));
        if starts_again {
            begins(&mut played);
        }
        played.session = "s1";
        if is_read_ahead {
            let reading = played.hubbed.hub.learns_ahead();
            let reading = reading.expect("the places of the log are to be asked");
            assert_eq!(reading.learns(), Some(true), "{case}");
            assert!(played.hubbed.hub.learns_ahead().is_none(), "{case}");
        }
        let told = played.spawns("toolu_1");
        assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
        let why = told["permissionDecisionReason"]
            .as_str()
            .unwrap_or_default();
        assert!(why.contains("project"), "{case}: {why}");
    }
}

/// As above, where the folder of the project 3 holds a value of the vault. The log does not say where it is, so the
/// budgets may lack what was spent there, which the answer knows, until a hook of anybody names it: as the log has it,
/// or by a link above it.
#[test]
fn what_was_spent_in_a_folder_that_holds_a_value_counts_once_a_hook_names_it() {
    for by_link in [false, true] {
        counts_once_a_hook_names_it(by_link);
    }
}

fn counts_once_a_hook_names_it(by_link: bool) {
    use crate::daemon::placing::world::links;
    use crate::sanitizer::tests::{HANDLE, guarding};
    let mut played = played(for_one("hub-anew-value"), Some(Level::Enforce));
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, "planted-value-02")]);
    sanitizer.ready();
    played.hubbed.hub.guard = Some(sanitizer);
    let of_till = "name = \"till\"\nparent = \"shop\"\n";
    let text = world::declares(3, of_till);
    (played.home).writes("planted-value-02/till/.hive/project.toml", &text);
    let linked = hive_testkit::runner::home::Home::new("hub-anew-linked");
    let linked = linked.expect("a folder of the test");
    let way = linked.folder().join("way");
    links(played.home.home.folder(), &way);
    let above = if by_link {
        &*way
    } else {
        played.home.home.folder()
    };
    let folder = above.join("planted-value-02");
    // A hook names a folder that stands.
    std::fs::create_dir_all(folder.join("other")).expect("a folder beside it");
    let begins = |played: &mut Played| {
        let checkouts = Checkouts::of(played);
        let desk = Arc::clone(&played.desk);
        played.hubbed.hub.place_workers(desk, Arc::new(checkouts));
    };
    let commands = |played: &mut Played, call: &str, cwd: &Path| {
        played.session = "s2";
        played.posts(json!({
            "hook_event_name": "PreToolUse",
            "prompt_id": "p1",
            "cwd": cwd,
            "tool_name": "Bash",
            "tool_use_id": call,
            "tool_input": { "command": "ls" },
        }));
    };
    begins(&mut played);
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": folder.join("till"),
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    commands(&mut played, "toolu_0", &folder.join("till"));
    played.requested("w1");
    // A daemon that starts again knows no folder as it came.
    let hub = &mut played.hubbed.hub;
    let node = hub.installation.node;
    hub.says = Says::new(&hub.diagnostics, node, &hub.clock, &hub.entropy);
    begins(&mut played);
    let knows = |played: &mut Played| {
        played.session = "s1";
        let input = played.input(reviewer("toolu_9")).to_string();
        let call = Call::of(input.as_bytes()).expect("the call of a worker");
        let reading = played.reads(HARNESS, call).expect("the router is asked");
        let laid = reading.read(&SoFar::default());
        laid.files().expect("its own place is known").all
    };
    assert!(!knows(&mut played), "nobody named the folder: {RULES}");
    let told = played.spawns("toolu_1");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let mut failed = reviewer("toolu_1");
    failed["hook_event_name"] = json!("PostToolUseFailure");
    failed["error"] = json!("it was stopped");
    played.posts(failed);
    assert_eq!(played.desk.stands(), (0, 0), "nothing is held: {RULES}");

    // A hook that names a folder beside it tells where it is as well.
    commands(&mut played, "toolu_2", &folder.join("other"));
    assert!(knows(&mut played), "{RULES}");
    let told = played.spawns("toolu_3");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
}

/// The daemon rewrote the call, and its hook program had given up by then and refused it. The rewrite never came to
/// be, so the log takes it back, though the same rule asked for both.
#[test]
fn a_rewrite_of_a_call_that_its_hook_program_refused_is_taken_back() {
    let mut played = played(for_one("hub-taken-back"), Some(Level::Enforce));
    let (_, told) = played.posted(9, true, reviewer("toolu_1"));
    let told = &told["hookSpecificOutput"];
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    played.note = Some(Note {
        stated: Some(VERSION.to_owned()),
        closed: Some("router".to_owned()),
        ..Note::default()
    });
    played.posted(9, true, reviewer("toolu_1"));
    let decided = |event: &Event| match &event.data {
        Data::RuleDecided(decided) => Some(decided.done),
        _ => None,
    };
    let done: Vec<Done> = played.events().iter().filter_map(decided).collect();
    let taken_back = [Done::Applied, Done::Unable, Done::Unreached];
    assert_eq!(done, taken_back, "the rewrite, and the refusal: {RULES}");
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
}

/// A call of a sub-agent whose id was withheld is one of its session, and nobody knows of which agent. Its price is
/// held where it goes on, and what is decided is recorded where the log knows the call to be, at its run.
#[test]
fn a_call_of_an_agent_that_nobody_knows_is_not_judged_and_holds_what_it_may_spend() {
    use crate::sanitizer::tests::guarding;
    let deep = format!("\\{}", "x5c".repeat(40));
    for level in [Level::Enforce, Level::Advise] {
        for (agent, is_known) in [("a1", true), (&*deep, false), ("", false)] {
            let case = format!("{level:?}, {agent:?}: {RULES}");
            let mut played = played(for_one("hub-no-caller"), Some(level));
            let (sanitizer, ..) = guarding();
            sanitizer.ready();
            played.hubbed.hub.guard = Some(sanitizer);
            let mut call = reviewer("toolu_1");
            call["tool_input"]["model"] = json!("opus");
            call["agent_id"] = json!(agent);
            call["agent_type"] = json!("Explore");
            let told = played.posts(call);
            let told = &told["hookSpecificOutput"];
            let why = "nobody knows which agent of its session it is";
            assert_eq!(told.to_string().contains(why), !is_known, "{case}: {told}");
            let is_refused = told["permissionDecision"] == "deny";
            assert_eq!(
                is_refused,
                !is_known && level == Level::Enforce,
                "{case}: {told}"
            );
            let holds = usize::from(!is_refused);
            assert_eq!(played.desk.stands(), (holds, holds), "{case}");
            for text in played.hubbed.texts() {
                let event: Value = serde_json::from_str(&text).expect("an event is JSON");
                if event["kind"] == "rule.decided" {
                    assert!(event["run"].is_string(), "{case}: {text}");
                    assert_eq!(event["session"].is_string(), is_known, "{case}: {text}");
                }
            }
        }
    }
}

/// Two checkouts of the project 3 disagree about what stands above it, so the tree has no place for it and
/// the sessions there run in no project of a file. The one that says that nothing does takes no cap off, nor
/// does one that the home lists for another project and that says that this one does: the work in each of the
/// two is held by the day of the project 1, and the coordinator reads which file it is. At `enforce` a worker there
/// waits for the files, as a launch does, and a day that is spent is said before that.
#[test]
fn work_in_checkouts_that_disagree_is_held_by_what_each_of_them_says() {
    let both = [("one", "two"), ("two", "one")].into_iter();
    let both = both.flat_map(|of| [(of, false), (of, true)]);
    let both =
        both.flat_map(|(of, again)| ["", "parent = \"play\"\n"].map(|of_two| (of, again, of_two)));
    for (((asks, other), starts_again, of_two), level) in
        both.flat_map(|of| [Level::Advise, Level::Enforce].map(|level| (of, level)))
    {
        let case = format!("{asks}, {starts_again}, {of_two:?}, {level:?}: {RULES}");
        let home = for_one("hub-disagree");
        home.defines("reviewer", "model: opus\n");
        let listed = home.home.folder().join("two");
        let of_play = format!("[[workspace]]\npath = '{}'\n", listed.display());
        home.writes("projects/play/project.toml", &world::declares(4, &of_play));
        for (checkout, above) in [("one", "parent = \"shop\"\n"), ("two", of_two)] {
            let text = world::declares(3, &format!("name = \"till\"\n{above}"));
            home.writes(&format!("{checkout}/.hive/project.toml"), &text);
        }
        let mut played = played(home, Some(level));
        let begins = |played: &mut Played| {
            let checkouts = Checkouts::of(played);
            let desk = Arc::clone(&played.desk);
            played.hubbed.hub.place_workers(desk, Arc::new(checkouts));
        };
        begins(&mut played);
        let hub = &mut played.hubbed.hub;
        hub.launched_by(Launched::with("s3", VERSION));
        for (session, checkout) in [("s2", other), ("s3", asks)] {
            played.session = session;
            played.posts(json!({
                "hook_event_name": "SessionStart",
                "cwd": played.home.home.folder().join(checkout),
                "source": "startup",
                "model": model("opus").as_str(),
            }));
        }
        if starts_again {
            begins(&mut played);
        }
        // A worker of the session spends the day, which each project file that reads caps.
        let spends = |played: &mut Played, session: &'static str, call: &str| {
            played.session = session;
            let told = played.spawns(call);
            assert_ne!(told["permissionDecision"], "deny", "{case}: {told}");
            played.requested("a1");
            played.posts(result(call, "a1", model("opus").as_str()));
            told
        };
        let refused = |played: &mut Played, call: &str| {
            played.session = "s3";
            let told = played.spawns(call);
            assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
            let why = told["permissionDecisionReason"].as_str();
            why.unwrap_or_default().replace('\\', "/")
        };
        const OF_THE_FILES: &str = "so nobody knows which rule holds this work";
        if level == Level::Advise {
            let told = spends(&mut played, "s3", "toolu_1");
            let says = told["additionalContext"].as_str().unwrap_or_default();
            let is_left_out = says.contains("project.toml is left out of the tree of the projects");
            assert!(is_left_out, "{case}: {told}");
        } else {
            let why = refused(&mut played, "toolu_1");
            let is_of_its_file = why.contains(&format!("{asks}/.hive/project.toml"));
            assert!(
                is_of_its_file && why.contains(OF_THE_FILES),
                "{case}: {why}"
            );
            spends(&mut played, "s1", "toolu_2");
        }
        let why = refused(&mut played, "toolu_3");
        let is_of_the_day = why.contains("the budget of the day of the project of")
            && why.contains("projects/shop/project.toml");
        assert!(
            is_of_the_day && !why.contains(OF_THE_FILES),
            "{case}: {why}"
        );
    }
}

/// A pin of the project above gives a reviewer the tier fast. The session takes the only project file of its checkout
/// away, in place of breaking it, so nobody knows that pin any more. At `enforce` the worker waits, and at `advise` the
/// coordinator reads why it would. The worker of a run that is filed under no project waits before that as well.
#[test]
fn a_worker_waits_where_its_session_took_the_project_file_of_its_checkout_away() {
    for (folder, level) in [
        ("till", Level::Enforce),
        ("elsewhere", Level::Enforce),
        ("till", Level::Advise),
    ] {
        let home = Homely::new("hub-lost");
        let cheap = "[[rule]]\nname = \"cheap\"\npin = true\nmatch = { kind = \"reviewer\" }\ntier = \"fast\"\n";
        home.writes("projects/shop/router.toml", cheap);
        home.writes(&format!("{folder}/.git/HEAD"), "ref: refs/heads/main\n");
        let of_shop = world::declares(3, "name = \"till\"\nparent = \"shop\"\n");
        home.writes(&format!("{folder}/.hive/project.toml"), &of_shop);
        home.defines("reviewer", "model: opus\n");
        let mut played = played(home, Some(level));
        let checkouts = Arc::new(Checkouts::of(&played));
        let desk = Arc::clone(&played.desk);
        let hub = &mut played.hubbed.hub;
        hub.place_workers(desk, Arc::clone(&checkouts) as Arc<dyn Grounds>);
        hub.launched_by(Launched::with("s3", VERSION));
        played.session = "s3";
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": played.home.home.folder().join(folder),
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let case = format!("{folder}, {level:?}: {RULES}");
        let told = played.spawns("toolu_1");
        match (folder, level) {
            ("till", Level::Enforce) => {
                assert_eq!(told["updatedInput"]["model"], "haiku", "{case}: {told}");
            }
            (_, Level::Enforce) => assert_eq!(told["permissionDecision"], "deny", "{case}: {told}"),
            _ => assert_ne!(told["permissionDecision"], "deny", "{case}: {told}"),
        }
        let file = played
            .home
            .home
            .folder()
            .join(folder)
            .join(".hive/project.toml");
        std::fs::remove_file(file).expect("the file goes");
        let scanned = checkouts
            .registry
            .lock()
            .expect("the registry of a test")
            .scan(&Disk, world::at(20));
        assert!(scanned.is_some(), "the scan finds that it is gone: {case}");
        let told = played.spawns("toolu_2");
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(is_refused, level == Level::Enforce, "{case}: {told}");
        let says = if is_refused {
            "permissionDecisionReason"
        } else {
            "additionalContext"
        };
        let words = told[says].as_str().unwrap_or_default().replace('\\', "/");
        let file = format!("{folder}/.hive/project.toml");
        assert!(words.contains(&file), "{case}: {told}");
    }
}

/// The files of a home that has all work wait for this reason.
struct Waits {
    of: Arc<dyn Grounds>,
    why: Why,
}

impl Grounds for Waits {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let door = waiting(self.why.clone());
        Stands {
            door,
            ..self.of.stands(place)
        }
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        self.of.types(place, config)
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        self.of.folders(project, here)
    }
}

/// The project moved, its checkout is away, or the file of the checkouts cannot be read. A session that the person
/// started by themselves is held up by none of it, at no level: not its start, no prompt and no worker of it. In one
/// that Hive launched a worker is refused at `enforce` alone, and that shows that the work waits.
#[test]
fn a_session_of_the_person_is_refused_nothing_where_a_launch_would_wait() {
    let file = "/far/file".to_owned();
    let waits = [
        Why::Moved {
            project: ProjectPath::new("shop/web").expect("a path"),
            now: Now::Gone,
        },
        Why::Unknown { file: file.clone() },
        Why::Forgotten { file },
    ];
    for why in waits {
        for level in [Level::Shadow, Level::Advise, Level::Enforce] {
            let home = Homely::new("hub-by-hand");
            home.defines("reviewer", "model: opus\n");
            let mut played = played(home, Some(level));
            let (desk, hub) = (Arc::clone(&played.desk), &mut played.hubbed.hub);
            let placing = hub.placing.as_ref().expect("the hub places workers");
            let of = Arc::clone(&placing.grounds);
            let why = why.clone();
            let case = format!("{why}, {level:?}: {RULES}");
            hub.place_workers(desk, Arc::new(Waits { of, why }));
            for (session, by_hive) in [("by-hand", false), ("s1", true)] {
                played.session = session;
                if !by_hive {
                    let start = json!({
                        "hook_event_name": "SessionStart",
                        "cwd": "/work/shop",
                        "source": "startup",
                        "model": model("opus").as_str(),
                    });
                    let prompt = json!({
                        "hook_event_name": "UserPromptSubmit",
                        "prompt_id": "p1",
                        "prompt": "go on",
                    });
                    for hook in [start, prompt] {
                        let told = played.posts(hook);
                        assert_ne!(told["decision"], "block", "{case}: {told}");
                        assert_ne!(told["continue"], false, "{case}: {told}");
                    }
                }
                let told = played.spawns(&format!("toolu_{session}"));
                let is_refused = told["permissionDecision"] == "deny";
                let is_held = by_hive && level == Level::Enforce;
                assert_eq!(is_refused, is_held, "{session}: {case}: {told}");
                let says = told.to_string().contains("no worker here yet");
                let is_told = by_hive && level != Level::Shadow;
                assert_eq!(says, is_told, "{session}: {case}: {told}");
            }
        }
    }
}

/// The home of a daemon whose pin gives a reviewer below the shop the tier fast, and a session `s3` that starts in the
/// folder `at` of it, which `files` wrote. No folder of these names is one that the declarations of the test know.
fn started_below_a_pin(
    name: &str,
    files: &[(&str, &str)],
    since: Option<Timestamp>,
) -> (Played, Arc<Checkouts>) {
    let home = Homely::new(name);
    let cheap = "[[rule]]\nname = \"cheap\"\npin = true\nmatch = { kind = \"reviewer\" }\ntier = \"fast\"\n";
    home.writes("projects/shop/router.toml", cheap);
    let admin = home.home.folder().join("store/.git/worktrees/branch");
    home.writes("store/.git/worktrees/branch/commondir", "../..\n");
    let of_git = format!("gitdir: {}\n", admin.display());
    home.writes("branch/.git", &of_git);
    for (file, text) in files {
        home.writes(file, text);
    }
    home.defines("reviewer", "model: opus\n");
    let mut played = played(home, Some(Level::Enforce));
    let mut checkouts = Checkouts::of(&played);
    checkouts.since = since;
    let checkouts = Arc::new(checkouts);
    let desk = Arc::clone(&played.desk);
    let hub = &mut played.hubbed.hub;
    hub.place_workers(desk, Arc::clone(&checkouts) as Arc<dyn Grounds>);
    hub.launched_by(Launched::with("s3", VERSION));
    played.session = "s3";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": played.home.home.folder().join("branch"),
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    (played, checkouts)
}

/// The project file of a worktree was broken as its session began, so the run is filed under no project. The session
/// writes another project into it, and then into the file of the main checkout as well: its worker waits for good.
#[test]
fn a_session_that_writes_the_file_of_the_main_checkout_gets_no_worker_past_the_pin() {
    const OWN: &str = "branch/.hive/project.toml";
    const MAIN: &str = "store/.hive/project.toml";
    let of_shop = world::declares(3, "name = \"till\"\nparent = \"shop\"\n");
    let files = [(MAIN, &*of_shop), (OWN, "id = ")];
    let (mut played, checkouts) = started_below_a_pin("hub-main-written", &files, None);
    let another = world::declares(6, "name = \"another\"\n");
    for (minute, written) in (20..).zip([None, Some(OWN), Some(MAIN)]) {
        if let Some(file) = written {
            played.home.writes(file, &another);
            let scanned = (checkouts.registry.lock())
                .expect("the registry of a test")
                .scan(&Disk, world::at(minute));
            assert!(scanned.is_some(), "the scan finds {file}: {RULES}");
        }
        let told = played.spawns(&format!("toolu_{minute}"));
        assert_eq!(
            told["permissionDecision"], "deny",
            "{written:?}: {RULES}: {told}"
        );
    }
}

/// The run of a session is filed under no project, and its folder is a checkout. The hub knows such a run as one: its
/// worker waits where the folder was a checkout before the session, and goes on by the installation's rules where it
/// became one later.
#[test]
fn a_run_that_is_filed_nowhere_is_known_as_one_at_the_hub() {
    let of_shop = world::declares(3, "name = \"till\"\nparent = \"shop\"\n");
    let files = [("branch/.hive/project.toml", &*of_shop)];
    for (since, waits) in [(None, true), (Some(Timestamp::MAX), false)] {
        let (mut played, _) = started_below_a_pin("hub-filed-nowhere", &files, since);
        let told = played.spawns("toolu_1");
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(is_refused, waits, "{since:?}: {RULES}: {told}");
        assert_ne!(
            told["updatedInput"]["model"], "haiku",
            "{since:?}: {RULES}: {told}"
        );
    }
}

/// The checkout declares the project 3, whose day has room for one worker, and a folder in it the project 4,
/// which stands below that one. The only session runs in the lower one, so nobody else has the upper one read.
#[test]
fn work_in_a_folder_of_a_checkout_is_held_by_the_project_of_the_checkout_above_it() {
    let home = Homely::new("hub-nested");
    let cap = home.price("opus") + 1;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    let limits = format!("name = \"till\"\n[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n");
    home.writes("till/.git/HEAD", "ref: refs/heads/main\n");
    home.writes("till/.hive/project.toml", &world::declares(3, &limits));
    let below = world::declares(4, "name = \"api\"\nparent = \"till\"\n");
    home.writes("till/api/.hive/project.toml", &below);
    home.defines("reviewer", "model: opus\n");
    let mut played = played(home, Some(Level::Enforce));
    let checkouts = Checkouts::of(&played);
    let desk = Arc::clone(&played.desk);
    let hub = &mut played.hubbed.hub;
    hub.place_workers(desk, Arc::new(checkouts));
    hub.launched_by(Launched::with("s3", VERSION));
    played.session = "s3";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": played.home.home.folder().join("till").join("api"),
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let told = played.spawns("toolu_1");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let told = played.spawns("toolu_2");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let why = told["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    assert!(why.contains("project"), "{RULES}: {why}");
}

/// A branch brings a project below the one of the main checkout. The first session in its worktree is filed under
/// it, and the cap of that project holds it.
#[test]
fn work_in_a_project_that_a_worktree_alone_has_is_held_by_its_cap() {
    let home = Homely::new("hub-of-a-branch");
    let cap = home.price("opus") + 1;
    let (whole, micros) = (cap / 1_000_000, cap % 1_000_000);
    let limits = format!(
        "name = \"site\"\nparent = \"till\"\n[limits]\nbudget_per_day_usd = {whole}.{micros:06}\n"
    );
    let admin = home.home.folder().join("till/.git/worktrees/branch");
    home.writes("till/.git/worktrees/branch/commondir", "../..\n");
    let of_git = format!("gitdir: {}\n", admin.display());
    home.writes("branch/.git", &of_git);
    let top = world::declares(3, "name = \"till\"\n");
    for checkout in ["till", "branch"] {
        home.writes(&format!("{checkout}/.hive/project.toml"), &top);
    }
    let site = world::declares(5, &limits);
    home.writes("branch/site/.hive/project.toml", &site);
    home.defines("reviewer", "model: opus\n");
    let mut played = played(home, Some(Level::Enforce));
    let checkouts = Checkouts::of(&played);
    let desk = Arc::clone(&played.desk);
    let hub = &mut played.hubbed.hub;
    hub.place_workers(desk, Arc::new(checkouts));
    hub.launched_by(Launched::with("s3", VERSION));
    played.session = "s3";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": played.home.home.folder().join("branch").join("site"),
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let told = played.spawns("toolu_1");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let told = played.spawns("toolu_2");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let why = told["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    assert!(why.contains("project"), "{RULES}: {why}");
}

/// The sums of what was spent stand at the log whenever a call comes, so no ask sums the lines of cost: not
/// after a batch, and not after the accounts or the prices changed, by which the sums are made. Where the
/// list does not hold the rule of the router nobody keeps them.
#[test]
fn the_sums_of_what_was_spent_are_kept_up_with_the_log() {
    let stands = |played: &Played| {
        let hub = &played.hubbed.hub;
        let placing = hub.placing.as_ref().expect("the hub places workers");
        let followers = hub.projections();
        let sums = lock(&placing.sums);
        let moved = one_of::<Moved>(&followers);
        sums.at(followers.at(), moved, &hub.world.accounts)
            .is_some()
    };
    for (level, keeps) in [
        (None, false),
        (Some(Level::Shadow), false),
        (Some(Level::Advise), true),
        (Some(Level::Enforce), true),
    ] {
        SUMMED.set(0);
        let mut played = played(for_one("hub-sums"), level);
        assert_eq!(stands(&played), keeps, "{level:?}, at the start: {RULES}");
        played.spawns("toolu_1");
        played.requested("a1");
        played.posts(result("toolu_1", "a1", model("opus").as_str()));
        assert_eq!(
            stands(&played),
            keeps,
            "{level:?}, after a request: {RULES}"
        );
        if level != Some(Level::Enforce) {
            continue;
        }
        let refused =
            |played: &mut Played, call: &str| played.spawns(call)["permissionDecision"] == "deny";
        assert!(refused(&mut played, "toolu_2"), "it is spent: {RULES}");
        let define = |played: &mut Played, accounts: Vec<Account>, prices: PriceTable| {
            let world = World {
                projects: vec![(None, world::tree_of_projects())],
                accounts,
                ..first_world()
            };
            played.hubbed.hub.define(world, Some(prices));
        };
        let prices = played.home.prices();
        define(&mut played, Vec::new(), prices.clone());
        assert!(stands(&played), "other accounts: {RULES}");
        // By a table in which nothing costs anything, nothing is spent.
        let fields = serde_json::to_value(&prices).expect("a table is JSON");
        let mut fields: PriceTableFields = serde_json::from_value(fields).expect("its fields");
        for row in &mut fields.tokens {
            row.per_million = Money::from_micros(0).expect("an amount");
        }
        let free = PriceTable::new(fields).expect("a table");
        define(&mut played, Homely::accounts(), free);
        assert!(stands(&played), "other prices: {RULES}");
        assert!(!refused(&mut played, "toolu_3"), "other prices: {RULES}");
        assert_eq!(SUMMED.get(), 0, "no ask summed the lines: {RULES}");
    }
}

/// The job takes what was read for the place of its session and reads nothing by itself. What was read for
/// another place is not taken, since the session may have moved, and the call says that nothing holds it.
/// No list is asked about a call in a session that the person started, or in one of a version that Hive was not
/// tested with. So no file is read for it, and its answer waits for no disk.
#[test]
fn no_file_is_read_for_a_session_about_which_no_list_is_asked() {
    for (version, session, is_asked) in [
        (VERSION, "s1", true),
        (VERSION, "s2", false),
        ("9.9.9", "s1", false),
    ] {
        let case = format!("{version}, {session}: {RULES}");
        let home = Homely::new("hub-no-list");
        let mut played = played_in(version, home, Some(Level::Enforce), false);
        if session != played.session {
            played.session = session;
            played.posts(json!({
                "hook_event_name": "SessionStart",
                "cwd": "/work/shop",
                "source": "startup",
                "model": model("opus").as_str(),
            }));
        }
        let before = played.asked.load(Ordering::SeqCst);
        let call = Call::of(played.input(reviewer("toolu_1")).to_string().as_bytes());
        let reading = played.reads(HARNESS, call.expect("the call of a worker"));
        assert_eq!(reading.is_some(), is_asked, "{case}");
        let told = played.spawns("toolu_1");
        assert_eq!(told["updatedInput"].is_object(), is_asked, "{case}: {told}");
        let asked = played.asked.load(Ordering::SeqCst) > before;
        assert_eq!(asked, is_asked, "{case}");
    }
}

/// A rule for the calls of another tool reads nothing of a worker, whatever texts it looks for. So without the
/// router no file is read for the call of a worker, and nobody says of such a rule that it reads the call alone.
/// One for the tool of the call reads the worker, by its other name as well, and so does one for the harness.
#[test]
fn a_rule_for_another_tool_has_no_file_read_for_a_worker() {
    for (tool, harness, called, reads) in [
        ("Agent", None, "Agent", true),
        ("Ag*", None, "Agent", true),
        ("Bash", None, "Agent", false),
        ("Task", None, "Task", true),
        ("*", Some(HARNESS), "Agent", true),
    ] {
        let home = Homely::new("hub-another-tool");
        home.defines("reviewer", "model: [opus]\n");
        let rule = Definition {
            name: "no-such-text".parse().expect("a name"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                harness: harness.map(|name| name.parse().expect("a harness")),
                tool: vec![tool.to_owned()],
                input: vec!["a text that no call holds".to_owned()],
                ..When::default()
            },
            act: Act::Deny {
                reason: "not with that text".to_owned(),
            },
            unreachable: Unreachable::Open,
            reports: false,
        };
        let mut played = played_beside(VERSION, home, None, false, vec![rule]);
        let before = played.asked.load(Ordering::SeqCst);
        let mut hook = reviewer("toolu_1");
        hook["tool_name"] = json!(called);
        let call = Call::of(played.input(hook.clone()).to_string().as_bytes());
        let reading = played.reads(HARNESS, call.expect("the call of a worker"));
        assert_eq!(reading.is_some(), reads, "{tool}: {RULES}");
        let told = played.posts(hook)["hookSpecificOutput"].take();
        assert_ne!(told["permissionDecision"], "deny", "{tool}: {told}");
        let asked = played.asked.load(Ordering::SeqCst) > before;
        assert_eq!(asked, reads, "{tool}: {RULES}");
        let said = played.said.taken();
        let line = "so these rules of the file read its call alone: no-such-text";
        assert_eq!(said.contains(line), reads, "{tool}: {said}");
    }
}

#[test]
fn the_job_of_a_call_takes_what_was_read_for_the_place_of_its_session() {
    let mut played = played(for_one("hub-ahead"), Some(Level::Enforce));
    let grounds = {
        let placing = played.hubbed.hub.placing.as_ref();
        Arc::clone(&placing.expect("the hub places workers").grounds)
    };
    let count = |played: &Played| played.asked.load(Ordering::SeqCst);
    let call = Call::of(played.input(reviewer("toolu_1")).to_string().as_bytes());
    let call = call.expect("the call of a worker");
    assert!(played.reads("another", call.clone()).is_none(), "{RULES}");
    let reading = played.reads(HARNESS, call).expect("the router is asked");
    let read = Arc::new(reading.read(&SoFar::default()));
    assert_eq!(count(&played), 1);
    played.laid = Some(read);
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    assert_eq!(count(&played), 1, "the job read nothing: {RULES}");

    // The place that it was read for is not the one of the session any more.
    let call = Call::of(played.input(reviewer("toolu_2")).to_string().as_bytes());
    let call = call.expect("the call of a worker");
    let through = played.hubbed.hub.through();
    let elsewhere = Reading::new((grounds, through), None, None, call);
    played.laid = Some(Arc::new(elsewhere.read(&SoFar::default())));
    let told = played.spawns("toolu_2");
    let why = told["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    let is_said = why.contains("came to its folder a moment ago") && why.contains("call again");
    assert!(is_said, "{RULES}: {told}");
    assert_eq!(count(&played), 1, "the job read nothing: {RULES}");

    // Nothing was read at all, as where the list held no router when the hook came: nobody says that it moved.
    played.unread = true;
    let told = played.spawns("toolu_4");
    played.unread = false;
    let why = told["permissionDecisionReason"].as_str();
    let is_late = why.is_some_and(|why| why.contains("were not read in time"));
    assert!(is_late, "{RULES}: {told}");
    assert_eq!(count(&played), 1, "the job read nothing: {RULES}");

    // The call of a script that starts workers is asked about as well, so its job reads nothing either.
    let mut script = reviewer("toolu_3");
    script["tool_name"] = json!("Workflow");
    script["tool_input"] = json!({ "script": "await agent('read it')" });
    let call = Call::of(played.input(script.clone()).to_string().as_bytes());
    let call = call.unwrap_or_else(|| panic!("the call of a script: {RULES}"));
    let reading = played.reads(HARNESS, call);
    played.laid = Some(Arc::new(
        reading
            .expect("the router is asked")
            .read(&SoFar::default()),
    ));
    assert_eq!(count(&played), 2);
    played.posts(script);
    assert_eq!(count(&played), 2, "the job read nothing: {RULES}");
}

/// The time that the files are read in counts from the request of the hook, and not from when the hub came to
/// it: what a hook waited for the hub before is gone from its second. A shim that says that it waits for less gets
/// half of what is left of that, so that the rules have the other half.
#[test]
fn the_files_of_a_call_are_read_within_what_is_left_of_its_second() {
    let mut played = played(for_one("hub-ahead-left"), Some(Level::Enforce));
    let call = Call::of(played.input(reviewer("toolu_1")).to_string().as_bytes());
    let call = call.expect("the call of a worker");
    let ms = core::time::Duration::from_millis;
    let mut within = |behind: i64, waits: Option<u64>| {
        (played.behind, played.waits) = (behind, waits.map(ms));
        let ahead = played.ahead(HARNESS, call.clone());
        ahead.expect("the router is asked").within
    };
    let at_once = within(0, None);
    assert_eq!(within(500, None), at_once - ms(250), "{RULES}");
    assert_eq!(within(1_000, None), ms(0), "{RULES}");
    assert_eq!(within(0, Some(60_000)), at_once, "{RULES}");
    assert_eq!(within(0, Some(300)), ms(100), "{RULES}");
    assert_eq!(within(100, Some(300)), ms(50), "{RULES}");
    assert_eq!(within(200, Some(300)), ms(0), "{RULES}");
}

/// The budget has room for one worker. A call that no rule was asked about in time starts none at enforce and
/// one at advise, and what its shim did stands in the end: the hook that it leaves in the spool says whether the
/// call went on, also where the daemon took that hook before and answered something else. The next call finds
/// the room taken by a worker that started, and by no other. What a call of long ago would hold is over.
#[test]
fn what_the_shim_did_of_a_call_decides_whether_its_worker_holds_its_price() {
    let spooled = |closed: Option<&str>| {
        Some(Note {
            stated: Some(VERSION.to_owned()),
            closed: closed.map(str::to_owned),
            ..Note::default()
        })
    };
    let ten_minutes = i64::try_from(hive_router::budget::HELD_FOR).expect("a time");
    let (went_on, refused) = (|| spooled(None), || spooled(Some("router")));
    for level in [Level::Enforce, Level::Advise] {
        let advised = level == Level::Advise;
        // How late the hub has the hook, what its shim says of it in the spool, how long ago it was fired, the
        // status of the answer, whether the worker holds its price then, and whether it does once the shim says
        // that the call went on.
        for (case, behind, note, ago, status, holds, holds_then) in [
            ("in time", 0, None, 0, 200, true, true),
            ("just in time", 600, None, 0, 200, true, true),
            ("late", 700, None, 0, 200, advised, true),
            ("after its shim gave up", 1_200, None, 0, 503, advised, true),
            ("spooled", 0, went_on(), 0, 200, true, true),
            (
                "spooled a while ago",
                0,
                went_on(),
                ten_minutes - 1,
                200,
                true,
                true,
            ),
            (
                "spooled long ago",
                0,
                went_on(),
                ten_minutes,
                200,
                false,
                false,
            ),
            ("refused by its shim", 0, refused(), 0, 200, false, true),
        ] {
            for (then, holds_then) in [(went_on(), holds_then), (refused(), false)] {
                let case = format!("{level:?}, {case}, then {then:?}: {RULES}");
                let mut played = played(for_one("hub-unasked"), Some(level));
                let now = played.hubbed.hub.clock.now().unix_millis();
                // The stamp of the call counts a second for its number.
                let number = 9;
                played.stamped = now - i64::from(number) * 1_000 - ago;
                (played.behind, played.note) = (behind, note.clone());
                let (answered, told) = played.posted(number, true, reviewer("toolu_1"));
                assert_eq!(answered, status, "{case}: {told}");
                let told = &told["hookSpecificOutput"];
                let is_late = behind == 700;
                let says = told["additionalContext"].as_str().unwrap_or_default();
                let is_told = says.contains("holds it: the rules gave no answer in time");
                assert_eq!(is_told, is_late && advised, "{case}: {told}");
                let why = told["permissionDecisionReason"]
                    .as_str()
                    .unwrap_or_default();
                let is_stopped = why.contains("the rules gave no answer in time");
                assert_eq!(is_stopped, is_late && !advised, "{case}: {told}");
                let held = usize::from(holds);
                assert_eq!(played.desk.stands(), (held, held), "{case}");

                // The same hook again, as where its answer was lost and its shim kept it.
                (played.behind, played.note) = (0, then);
                played.posted(number, true, reviewer("toolu_1"));
                let held = usize::from(holds_then);
                assert_eq!(played.desk.stands(), (held, held), "again, {case}");
                if !advised {
                    let told = played.spawns("toolu_2");
                    let is_refused = told["permissionDecision"] == "deny";
                    assert_eq!(is_refused, holds_then, "{case}: {told}");
                }
            }
        }
    }
}

/// A desk whose rule waits for the test before it asks, until the test lets every one go.
struct Awaited {
    desk: Arc<Desk>,
    goes: Mutex<mpsc::Receiver<()>>,
}

impl Spawns for Awaited {
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
        let _ = lock(&self.goes).recv();
        self.desk.becomes(spawn)
    }

    fn unasked(&self, spawn: &Spawn) -> Option<String> {
        self.desk.unasked(spawn)
    }

    fn starts_on(&self, spawn: &Spawn) -> StartsOn {
        self.desk.starts_on(spawn)
    }
}

/// A hub of [`played`] at `level` over `home`, whose rule of the router waits until what is given beside it is
/// dropped, while the list is waited for a millisecond at the most.
fn awaited(home: Homely, level: Level) -> (Played, mpsc::Sender<()>) {
    let (go, goes) = mpsc::channel();
    let asks = |desk: &Arc<Desk>, _: &Arc<SimulatedClock>| {
        let (desk, goes) = (Arc::clone(desk), Mutex::new(goes));
        Arc::new(Awaited { desk, goes }) as Arc<dyn Spawns>
    };
    let mut played = played_asking(VERSION, home, (Some(level), false, Vec::new()), asks);
    played.waits(core::time::Duration::from_millis(1));
    (played, go)
}

/// The rules give no answer in time to the call of a worker. Its hook writes nothing and holds nothing then,
/// another one is taken meanwhile, and once the rules answer it is judged by what is held by then, and once.
#[test]
fn a_call_to_which_the_rules_gave_no_answer_in_time_is_asked_about_again() {
    let (mut played, go) = awaited(for_one("hub-again"), Level::Enforce);
    let before = played.hubbed.texts().len();
    let asks = AskedBefore::default();
    for (n, call) in [(11, "toolu_1"), (12, "toolu_2")] {
        // What the daemon does not know at the first ask it may know at the next one.
        played.laid = (n == 12).then(|| Arc::new(Laid::Late));
        let kept = played.handed((n, asks), true, reviewer(call));
        assert!(kept.again().is_some(), "{call}: it is asked again: {RULES}");
    }
    assert_eq!(played.hubbed.texts().len(), before, "{RULES}");
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
    let command = json!({
        "hook_event_name": "PreToolUse",
        "prompt_id": "p1",
        "tool_name": "Bash",
        "tool_use_id": "toolu_9",
        "tool_input": { "command": "ls" },
    });
    assert_eq!(played.posts(command), Value::Null, "{RULES}");

    drop(go);
    played.waits(WITHIN);
    for (n, call, is_refused) in [(12, "toolu_2", false), (11, "toolu_1", true)] {
        let told = played.answered((n, asks.next()), reviewer(call));
        let told = &told["hookSpecificOutput"];
        let refused = told["permissionDecision"] == "deny";
        assert_eq!(refused, is_refused, "{call}: {RULES}: {told}");
        assert_eq!(told.get("additionalContext"), None, "{call}: {told}");
    }
    assert_eq!(played.desk.stands(), (1, 1), "one worker started: {RULES}");
    let called = |event: &Event| match &event.data {
        Data::ToolCalled(called) => called.harness_id.clone(),
        _ => None,
    };
    let calls: Vec<_> = played.events().iter().filter_map(called).collect();
    let calls: Vec<_> = calls.iter().map(ExternalId::as_str).collect();
    assert_eq!(
        calls,
        ["toolu_9", "toolu_2", "toolu_1"],
        "each once: {RULES}"
    );
}

/// The rules never answer. Once no time is left for another ask, the call of each tool that starts workers is
/// refused at enforce, with words that ask for it again, and goes on at advise, with words that say that nothing
/// holds what it starts. Both go out up to the end of the wait of its shim, and are counted. The next call is
/// judged once the rules answer. The end of a turn, whose shim waits as long, is asked about once.
#[test]
fn a_call_that_no_rule_answered_in_the_end_is_refused_at_enforce_and_says_so_at_advise() {
    for (level, passed, refused) in [(Level::Enforce, 0, 9), (Level::Advise, 9, 0)] {
        let (mut played, go) = awaited(for_one("hub-never"), level);
        let mut n = 20;
        for (behind, status, is_said) in [(640, 200, true), (700, 200, true), (1_000, 503, false)] {
            for tool in ["Agent", "Task", "Workflow"] {
                let case = format!("{level:?}, {tool} after {behind} ms: {RULES}");
                n += 1;
                let mut call = reviewer(&format!("toolu_{n}"));
                call["tool_name"] = json!(tool);
                played.behind = behind;
                let kept = played.handed((n, AskedBefore::default()), true, call);
                assert!(kept.again().is_none(), "{case}");
                let answer = played.hubbed.hub.answer_kept(kept);
                assert_eq!(answer.status, status, "{case}");
                let told: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
                let told = &told["hookSpecificOutput"];
                let is_refused = told["permissionDecision"] == "deny";
                let is_enforced = level == Level::Enforce;
                assert_eq!(is_refused, is_said && is_enforced, "{case}: {told}");
                let (says, of) = match (is_enforced, tool) {
                    (true, _) => ("permissionDecisionReason", "nothing was started"),
                    (false, "Workflow") => ("additionalContext", "holds them"),
                    (false, _) => ("additionalContext", "holds it"),
                };
                let says = told[says].as_str().unwrap_or_default();
                for words in [of, "the rules gave no answer in time"] {
                    assert_eq!(says.contains(words), is_said, "{case}: {told}");
                }
            }
        }
        let held = if level == Level::Enforce {
            (0, 0)
        } else {
            (9, 6)
        };
        assert_eq!(played.desk.stands(), held, "{level:?}: {RULES}");
        let unreached = |event: &&Event| match &event.data {
            Data::RuleDecided(decided) => decided.done == Done::Unreached,
            _ => false,
        };
        let decided = played.events().iter().filter(unreached).count();
        assert_eq!(
            decided,
            if refused == 0 { 0 } else { 6 },
            "{level:?}: {RULES}"
        );
        assert_eq!(played.enforced(), Vec::<&str>::new(), "{level:?}: {RULES}");
        let home = played.home.home.folder();
        let hub = &played.hubbed.hub;
        hub.late.write(home, hub.clock.now());
        let counted = late::read(home).expect("the count reads");
        let of_day = counted.values().next().expect("the count of the day");
        let of_point = of_day.get(points::name(Point::ToolAboutToRun));
        let of_point = of_point.expect("the count of the point");
        assert_eq!(
            (of_point.passed, of_point.refused),
            (passed, refused),
            "{level:?}: {RULES}"
        );

        played.behind = 0;
        let stop =
            json!({ "hook_event_name": "Stop", "prompt_id": "p1", "stop_hook_active": false });
        let kept = played.handed((40, AskedBefore::default()), true, stop);
        assert!(kept.again().is_none(), "{level:?}: {RULES}");
        drop(go);
        played.waits(WITHIN);
        let told = played.answered((41, AskedBefore::default()), reviewer("toolu_41"));
        let given = told["hookSpecificOutput"]["updatedInput"]["model"].as_str();
        assert_eq!(
            given.is_some(),
            level == Level::Enforce,
            "{level:?}: {told}"
        );
    }
}

/// Where the files were not read in time the job reads none of them, and the router decides nothing by them. At
/// enforce it refuses the call, with words that ask for it again, before the rules of the person are asked. At
/// advise these answer all the same, and a call that they let go says that nothing holds the worker.
#[test]
fn a_call_whose_files_are_read_too_late_is_answered_by_the_rules_of_the_person() {
    let opus = model("opus").as_str().to_owned();
    for (level, input, denied) in [
        (Some(Level::Enforce), "Agent", true),
        (Some(Level::Advise), "Agent", true),
        (Some(Level::Enforce), "Workflow", true),
        (Some(Level::Enforce), "Agent", false),
        (Some(Level::Advise), "Agent", false),
        (Some(Level::Enforce), "Workflow", false),
        (Some(Level::Advise), "Workflow", false),
    ] {
        let case = format!("{level:?}, {input}, {denied}: {RULES}");
        // The one looks for a word of the call, the other for a model that nobody could read.
        let words = if denied { "read it" } else { opus.as_str() };
        let denies = Definition {
            name: "not-that".parse().expect("a name"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                input: vec![words.to_owned()],
                ..When::default()
            },
            act: Act::Deny {
                reason: "not that".to_owned(),
            },
            unreachable: Unreachable::Open,
            reports: false,
        };
        let home = for_one("hub-late");
        home.defines("reviewer", "model: opus\n");
        let mut played = played_beside(VERSION, home, level, false, vec![denies]);
        let mut call = reviewer("toolu_1");
        call["tool_name"] = json!(input);
        call["tool_input"] = json!({ "subagent_type": "reviewer", "prompt": "read it" });
        played.laid = Some(Arc::new(Laid::Late));
        let told = played.posts(call)["hookSpecificOutput"].take();
        let goes_on = !denied && level == Some(Level::Advise);
        assert_eq!(
            told["permissionDecision"] != "deny",
            goes_on,
            "{case}: {told}"
        );
        let says = told["additionalContext"].as_str().unwrap_or_default();
        let is_said = says.contains("were not read in time") && says.contains("Tell the person");
        assert_eq!(is_said, goes_on, "{case}: {told}");
        let why = told["permissionDecisionReason"]
            .as_str()
            .unwrap_or_default();
        let is_stopped = why.contains("were not read in time") && why.contains("call again");
        let enforces = level == Some(Level::Enforce);
        assert_eq!(is_stopped, enforces, "{case}: {told}");
        assert_eq!(told.get("updatedInput"), None, "{case}: {told}");
        assert_eq!(played.asked.load(Ordering::SeqCst), 0, "{case}: no read");
        // A worker that starts holds its price. What a script starts nobody counts.
        let started = usize::from(goes_on);
        let held = usize::from(goes_on && input == "Agent");
        assert_eq!(played.desk.stands(), (started, held), "{case}");
        assert_eq!(played.enforced(), Vec::<&str>::new(), "{case}");
        let said = played.said.taken();
        assert!(said.contains("were not read in time"), "{case}: {said}");
        let started = said.contains("so it started as it was asked for");
        let refused = said.contains("and its call was refused");
        assert_eq!((started, refused), (goes_on, !goes_on), "{case}: {said}");
        // The router is asked of the next call, whose files are read.
        if !denied {
            let mut next = reviewer("toolu_2");
            next["tool_name"] = json!(input);
            next["tool_input"]["model"] = json!("haiku");
            let told = played.posts(next)["hookSpecificOutput"].take();
            // At enforce the router gives the worker the model that the rule of the person reads.
            let is_denied = told["permissionDecision"] == "deny";
            assert_eq!(is_denied, enforces && input == "Agent", "{case}: {told}");
            assert!(!told.to_string().contains("in time"), "{case}: {told}");
            assert_eq!(played.asked.load(Ordering::SeqCst), 1, "{case}");
        }
    }
}

/// The files of a test that say what they were told of the places of sessions, and that nobody reads.
#[derive(Default)]
struct Heard(Mutex<Vec<Place>>);

impl Grounds for Heard {
    fn stands(&self, _: Option<&Place>) -> Stands {
        unreachable!("no worker is called: {RULES}")
    }

    fn types(&self, _: Option<&Place>, _: Option<&Path>) -> Types {
        unreachable!("no worker is called: {RULES}")
    }

    fn met(&self, place: &Place) {
        lock(&self.0).push(place.clone());
    }
}

/// The place of each session is told as the log takes its start, with the router off as well and for a session
/// that Hive did not launch: a later one there may find another repository, and the router may be on by then. It
/// is told by the folder as it came, also where the log shows it without a value of the vault.
#[test]
fn the_place_of_a_session_is_told_as_it_starts() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    let mut played = played(for_one("hub-met"), None);
    let (sanitizer, guard, _) = guarding();
    guard.guards(&[(HANDLE, "planted-value-02")]);
    sanitizer.ready();
    played.hubbed.hub.guard = Some(sanitizer);
    let told = Arc::new(Heard::default());
    let hub = &mut played.hubbed.hub;
    hub.place_workers(
        Arc::clone(&played.desk),
        Arc::clone(&told) as Arc<dyn Grounds>,
    );
    let before = lock(&told.0).len();
    assert_eq!(before, 0, "what started before is told by nobody: {RULES}");
    for (session, folder) in [
        ("s8", "/work/shop/till"),
        ("s9", "/work/shop/api"),
        ("s10", "/work/planted-value-02/till"),
    ] {
        played.session = session;
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": folder,
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let told = std::mem::take(&mut *lock(&told.0));
        let folders: Vec<_> = (told.iter())
            .map(|place| place.folder.as_str().replace('\\', "/"))
            .collect();
        assert_eq!(folders.len(), 1, "{session}: {RULES}: {folders:?}");
        assert!(
            folders[0].ends_with(folder),
            "{session}: {RULES}: {folders:?}"
        );
    }
}

/// Where the list asks no router, nothing is read for the call of a worker.
#[test]
fn a_list_without_the_router_has_nothing_read_ahead() {
    for (level, reads) in [(None, false), (Some(Level::Advise), true)] {
        let played = played(for_one("hub-ahead-off"), level);
        let call = Call::of(played.input(reviewer("toolu_1")).to_string().as_bytes());
        let call = call.expect("the call of a worker");
        let reading = played.reads(HARNESS, call);
        assert_eq!(reading.is_some(), reads, "{level:?}: {RULES}");
    }
}

/// The first hook of a session that the log does not hold is the call of a worker, as where the one of its start
/// still waits in the spool. Nobody can say what holds that worker: at enforce the call is refused, and at advise
/// it goes on and says so. So it is until the start came, since that one alone tells where the session works.
#[test]
fn a_worker_of_which_the_log_knows_no_session_is_judged_at_the_next_try() {
    for (level, says) in [
        (Level::Enforce, "permissionDecisionReason"),
        (Level::Advise, "additionalContext"),
    ] {
        let mut played = played(for_one("hub-no-facts"), Some(level));
        let desk = Arc::clone(&played.desk);
        let hub = &mut played.hubbed.hub;
        hub.launched_by(Launched::with("s2", VERSION));
        played.session = "s2";
        let told = played.spawns("toolu_1");
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(
            is_refused,
            level == Level::Enforce,
            "{level:?}: {RULES}: {told}"
        );
        let says = told[says].as_str().unwrap_or_default();
        assert!(says.contains("the log does not hold its session"), "{told}");
        assert!(says.to_lowercase().contains("tell the person"), "{told}");
        assert_eq!(desk.stands(), (0, 0), "{level:?}: {RULES}");
        let told = played.spawns("toolu_2").to_string();
        let why = "the log does not hold the folder that its session works in";
        assert!(told.contains(why), "{level:?}: {RULES}: {told}");
        let goes_on = usize::from(level == Level::Advise);
        assert_eq!(desk.stands().0, goes_on, "{level:?}: {RULES}");
        // Its start comes, and the router is asked.
        played.posts(json!({
            "hook_event_name": "SessionStart",
            "cwd": "/work/shop",
            "source": "startup",
            "model": model("opus").as_str(),
        }));
        let told = played.spawns("toolu_3");
        assert_ne!(
            told["permissionDecision"], "deny",
            "{level:?}: {RULES}: {told}"
        );
        assert!(
            !told.to_string().contains("not asked"),
            "{level:?}: {RULES}: {told}"
        );
        assert_eq!(desk.stands().0, goes_on + 1, "it is asked: {RULES}");
    }
}

/// Hive steers nothing in a version whose hooks nobody has read, so it says where nothing holds a worker.
#[test]
fn a_session_in_a_version_that_hive_was_not_tested_with_is_said_once_and_held_by_nothing() {
    for (level, said_of) in [
        (None, 0),
        (Some(Level::Advise), 1),
        (Some(Level::Enforce), 1),
    ] {
        let mut played = played_in("9.9.9", for_one("hub-untested"), level, false);
        for call in ["toolu_1", "toolu_2", "toolu_3"] {
            assert_eq!(played.spawns(call), Value::Null, "it goes on: {RULES}");
        }
        assert_eq!(played.enforced(), Vec::<&str>::new(), "{RULES}");
        assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
        let said = played.said.taken();
        let lines = said
            .lines()
            .filter(|line| line.contains("9.9.9 of claude-code"));
        assert_eq!(lines.count(), said_of, "{level:?}: {RULES}: {said}");
    }
}

#[test]
fn at_advise_the_call_goes_on_as_it_was_and_the_log_holds_the_advice() {
    let mut played = played(Homely::new("hub-advised"), Some(Level::Advise));
    let told = played.spawns("toolu_1");
    assert_eq!(told.get("updatedInput"), None, "{RULES}: {told}");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
    played.posts(result("toolu_1", "a1", model("sonnet").as_str()));
    let events = played.events();
    let of_worker = events.iter().find_map(|event| match &event.data {
        Data::PlacementDecided(decided) => Some(decided),
        _ => None,
    });
    let decided = of_worker.expect("the log holds the advice");
    assert_eq!(decided.level, Level::Advise, "{RULES}");
    assert_eq!(decided.placement.model, model("opus"), "{RULES}");
}

/// Which holds count goes by the clock of the daemon: a hook that names a time twenty minutes away, or
/// another day, lets no hold go.
#[test]
fn the_time_that_a_hook_names_lets_no_hold_go() {
    for off in [20 * 60_000, -20 * 60_000, 86_400_000, -86_400_000] {
        let mut played = played(for_one("hub-stamp"), Some(Level::Enforce));
        played.spawns("toolu_1");
        played.stamped += off;
        let told = played.spawns("toolu_2");
        assert_eq!(told["permissionDecision"], "deny", "off by {off}: {told}");
    }
}

/// The harness says that a worker ended, and no request of it was ever counted: nothing is held for it.
#[test]
fn a_worker_that_ended_with_no_request_counted_holds_nothing() {
    let mut played = played(for_one("hub-ended"), Some(Level::Enforce));
    let of = |event: &str| json!({ "hook_event_name": event, "agent_id": "a1", "agent_type": "reviewer" });
    played.spawns("toolu_1");
    played.posts(of("SubagentStart"));
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    let told = played.spawns("toolu_2");
    assert_eq!(
        told["permissionDecision"], "deny",
        "the first holds the budget: {told}"
    );
    played.posts(of("SubagentStop"));
    let told = played.spawns("toolu_3");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
}

/// A session that Hive launched stands under the run and the agent of its launch and not under those of a
/// session by hand. The files of its place are read ahead all the same, and its worker is judged and held in
/// that run.
#[test]
fn a_worker_of_a_launched_session_is_judged_in_the_run_of_its_launch() {
    let mut played = played(for_one("hub-launched"), Some(Level::Enforce));
    let at = played.hubbed.hub.clock.now();
    let node = played.hubbed.hub.installation.node;
    let (of, id) = (
        declaration(),
        ExternalId::from_reported("s2").expect("an id"),
    );
    let by_hand = SessionTree::by_hand(&of.harness, of.session_ids, node, &id);
    let tree = SessionTree::new(
        RunId::new(at, [5; RANDOM_BYTES]),
        AgentId::new(at, [6; RANDOM_BYTES]),
        by_hand.session,
    );
    let read = |text: &String| -> Value { serde_json::from_str(text).expect("JSON") };
    let texts = played.hubbed.texts();
    for (n, kind) in [(3, "run.started"), (4, "agent.started")] {
        let mut start = (texts.iter().map(read))
            .find(|event| event["kind"] == kind)
            .expect("the start of the first session");
        start["id"] = json!(format!("01a24aff-0000-700e-80ff-00000000000{n}"));
        start["run"] = json!(tree.run);
        if kind == "agent.started" {
            start["agent"] = json!(tree.agent);
        }
        played.keeps(&start);
    }
    let hub = &mut played.hubbed.hub;
    hub.launched_by(Launched::within("s2", VERSION, tree));
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/shop",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (1, 1), "{RULES}");
    let told = played.spawns("toolu_2");
    let why = told["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    assert!(
        why.contains("the budget of the"),
        "the first holds it: {told}"
    );
    played.posts(result("toolu_1", "a1", model("opus").as_str()));
    let events = played.events();
    let mut decided = (events.iter()).filter(
        |event| matches!(&event.data, Data::PlacementDecided(of) if of.level == Level::Enforce),
    );
    let decided = decided.next().expect("the log holds the decision");
    assert_eq!(
        (decided.run, decided.session),
        (Some(tree.run), Some(tree.session)),
        "{RULES}"
    );
}

/// The files are read ahead for the hooks about which the job asks the router, and for no other: a hook that is
/// posted is of a session that goes on, and one of the spool may be of a session that ended since. The frame
/// of the second states the version of the launch, or it was not the hook whose answer the harness waited for.
#[test]
fn files_are_read_ahead_for_a_hook_of_the_spool_of_a_session_that_ended() {
    struct Ended;
    impl crate::daemon::ruled::Launches for Ended {
        fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            None
        }

        fn launched_once(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            HarnessVersion::from_reported(VERSION).ok()
        }
    }
    let mut played = played(for_one("hub-ended-since"), Some(Level::Enforce));
    let input = played.input(reviewer("toolu_1")).to_string();
    let call = || Call::of(input.as_bytes()).expect("the call of a worker");
    let framed = |stated: Option<&str>| {
        Some(Note {
            stated: stated.map(str::to_owned),
            ..Note::default()
        })
    };
    let frames = [
        (None, true, false),
        (framed(Some(VERSION)), true, true),
        (framed(Some("2.1.0")), false, false),
        (framed(None), false, false),
    ];
    for has_ended in [false, true] {
        if has_ended {
            played.hubbed.hub.launched_by(Arc::new(Ended));
        }
        for (note, before, after) in frames.clone() {
            let expected = if has_ended { after } else { before };
            played.note = note;
            let reads = played.ahead(HARNESS, call()).is_some();
            assert_eq!(reads, expected, "ended: {has_ended}, {:?}", played.note);
        }
    }
}

/// The hook that a shim leaves in the spool of a call that went on may come after the result of that call,
/// whether the daemon took the call before or not. A worker in the background has its result as it starts, so
/// its price is held until it ends: a second worker does not go past the budget meanwhile. A call that failed
/// started none, and holds nothing.
#[test]
fn a_call_of_the_spool_that_comes_after_its_result_holds_for_the_worker_that_runs() {
    for (was_taken, outcome, holds) in [
        (false, "PostToolUse", 1),
        (true, "PostToolUse", 1),
        (false, "PostToolUseFailure", 0),
        (true, "PostToolUseFailure", 0),
    ] {
        let case = format!("taken before: {was_taken}, {outcome}: {RULES}");
        let mut played = played(for_one("hub-after-result"), Some(Level::Enforce));
        // The hooks were fired just now, so a hold may still stand for them.
        played.stamped = played.hubbed.hub.clock.now().unix_millis() - 60_000;
        played.next += 1;
        let of_the_call = played.next;
        if was_taken {
            let (status, _) = played.posted(of_the_call, true, reviewer("toolu_1"));
            assert_eq!((status, played.desk.stands()), (200, (1, 1)), "{case}");
        }
        let mut result = result("toolu_1", "a1", model("opus").as_str());
        result["tool_response"]["status"] = json!("async_launched");
        if outcome == "PostToolUseFailure" {
            result = reviewer("toolu_1");
            result["hook_event_name"] = json!(outcome);
            result["error"] = json!("no");
        }
        played.posts(result);
        played.note = Some(Note {
            stated: Some(VERSION.to_owned()),
            ..Note::default()
        });
        let (status, _) = played.posted(of_the_call, true, reviewer("toolu_1"));
        assert_eq!((status, played.desk.stands()), (200, (0, holds)), "{case}");
        let told = played.spawns("toolu_2");
        let is_refused = told["permissionDecision"] == "deny";
        assert_eq!(is_refused, holds == 1, "{case}: {told}");
        if is_refused {
            for event in ["SubagentStart", "SubagentStop"] {
                played.posts(json!({
                    "hook_event_name": event,
                    "agent_id": "a1",
                    "agent_type": "reviewer",
                }));
            }
            let told = played.spawns("toolu_3");
            assert_ne!(told["permissionDecision"], "deny", "{case}: {told}");
        }
    }
}

/// The end of a turn, of a worker that a message woke again, or of the life of a session before it was resumed, may lie in
/// the spool while a worker is called after it. It ends nothing of that call, whether the end of its own turn laid it
/// aside or not.
#[test]
fn an_end_that_comes_late_takes_nothing_of_a_call_that_was_made_after_it() {
    let of_worker = |mut hook: Value| {
        hook["agent_id"] = json!("w1");
        hook["agent_type"] = json!("reviewer");
        hook
    };
    let end = |of: &str, turn: &str| match of {
        "Stop" => json!({ "hook_event_name": of, "prompt_id": turn }),
        "SubagentStop" => of_worker(json!({ "hook_event_name": of })),
        _ => json!({ "hook_event_name": of, "reason": "other" }),
    };
    for (of, is_aside) in [
        ("Stop", false),
        ("Stop", true),
        ("SessionEnd", false),
        ("SessionEnd", true),
        ("SubagentStop", false),
        ("SubagentStop", true),
    ] {
        let case = format!("{of}, laid aside: {is_aside}: {RULES}");
        let is_worker = of == "SubagentStop";
        let of_turn_two = |mut hook: Value| {
            hook["prompt_id"] = json!("p2");
            // Nobody knows the model of the worker yet, so its call has to name one.
            if is_worker {
                hook["tool_input"]["model"] = json!("opus");
                hook = of_worker(hook);
            }
            hook
        };
        let mut played = played(for_one("hub-late-end"), Some(Level::Enforce));
        played.stamped = played.hubbed.hub.clock.now().unix_millis() - 60_000;
        let prompt = |turn: &str| {
            json!({
                "hook_event_name": "UserPromptSubmit",
                "prompt_id": turn,
                "prompt": "go on",
            })
        };
        played.posts(prompt("p1"));
        if is_worker {
            played.posts(of_worker(json!({ "hook_event_name": "SubagentStart" })));
        }
        played.next += 1;
        let of_the_end = played.next;
        if of == "SessionEnd" {
            played.posts(json!({
                "hook_event_name": "SessionStart",
                "cwd": "/work/shop",
                "source": "resume",
                "model": model("opus").as_str(),
            }));
        }
        played.posts(prompt("p2"));
        played.posts(of_turn_two(reviewer("toolu_1")));
        assert_eq!(played.desk.stands(), (1, 1), "{case}");
        if is_aside {
            played.posts(end(if is_worker { of } else { "Stop" }, "p2"));
            assert_eq!(played.desk.stands(), (0, 0), "{case}");
        }
        let before = played.desk.stands();
        played.note = Some(Note {
            stated: Some(VERSION.to_owned()),
            ..Note::default()
        });
        let (status, _) = played.posted(of_the_end, true, end(of, "p1"));
        assert_eq!((status, played.desk.stands()), (200, before), "{case}");
        let mut result = result("toolu_1", "a1", model("opus").as_str());
        result["tool_response"]["status"] = json!("async_launched");
        played.posts(of_turn_two(result));
        assert_eq!(played.desk.stands(), (0, 1), "{case}");
        let told = played.posts(of_turn_two(reviewer("toolu_2")));
        let told = &told["hookSpecificOutput"];
        assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
    }
}

/// The end of a turn closes each call that it leaves open, of which the harness said nothing: the hook of the call and
/// its result may lie in the spool. So what is held for it goes with the turn and is taken again as its hook comes,
/// whether the daemon took the call before or not, and a second worker does not go past the budget. Where the daemon
/// lost the input of the end (`ends.rs`), the adapter closes a call that comes after it at the hook of the call itself.
#[test]
fn a_call_that_the_end_of_its_turn_closed_holds_again_as_its_hook_comes() {
    for (was_taken, is_lost) in [(false, false), (true, false), (false, true)] {
        let case = format!("taken before: {was_taken}, the end is lost: {is_lost}: {RULES}");
        let mut played = played(for_one("hub-closed-call"), Some(Level::Enforce));
        // The hooks were fired just now, so a hold may still stand for them.
        played.stamped = played.hubbed.hub.clock.now().unix_millis() - 60_000;
        played.next += 1;
        let of_the_call = played.next;
        if was_taken {
            let (status, _) = played.posted(of_the_call, true, reviewer("toolu_1"));
            assert_eq!((status, played.desk.stands()), (200, (1, 1)), "{case}");
        }
        played.posts(json!({ "hook_event_name": "Stop", "prompt_id": "p1" }));
        assert_eq!(played.desk.stands(), (0, 0), "{case}");
        if is_lost {
            played.hubbed.hub.record_ends(Ends::in_memory());
        }
        played.note = Some(Note {
            stated: Some(VERSION.to_owned()),
            ..Note::default()
        });
        let (status, _) = played.posted(of_the_call, true, reviewer("toolu_1"));
        assert_eq!((status, played.desk.stands()), (200, (1, 1)), "{case}");
        let mut result = result("toolu_1", "a1", model("opus").as_str());
        result["tool_response"]["status"] = json!("async_launched");
        played.posts(result);
        assert_eq!(played.desk.stands(), (0, 1), "{case}");
        let told = played.spawns("toolu_2");
        assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
    }
}

/// The end of a turn whose batch is not written did not come: the call that it closed waits again with what is held for
/// it, and is closed as the end comes again.
#[test]
fn a_call_waits_again_where_the_end_of_its_turn_is_not_written() {
    let mut played = played(for_one("hub-end-not-kept"), Some(Level::Enforce));
    let of_the_call = played.next + 1;
    let (status, _) = played.posted(of_the_call, true, reviewer("toolu_1"));
    assert_eq!((status, played.desk.stands()), (200, (1, 1)), "{RULES}");
    let end = json!({ "hook_event_name": "Stop", "prompt_id": "p1" });
    played.appends_fail.store(1, Ordering::SeqCst);
    let (status, _) = played.posted(of_the_call + 1, true, end.clone());
    assert_ne!(status, 200, "the store fails the batch");
    assert_eq!(played.desk.stands(), (1, 1), "{RULES}");
    let (status, _) = played.posted(of_the_call + 1, true, end);
    assert_eq!((status, played.desk.stands()), (200, (0, 0)), "{RULES}");
}

/// The daemon took the call, the turn ended, and the result of the call comes alone after that, as where the daemon was
/// away for a moment and its hook lay in the spool. The result names a worker, so that one runs: what the end of the
/// turn gave back is held for it again, until it has ended, and the log holds the decision of its call.
#[test]
fn a_result_that_comes_after_the_end_of_its_turn_takes_the_hold_of_its_call_again() {
    let mut played = played(for_one("hub-late-result"), Some(Level::Enforce));
    let told = played.spawns("toolu_1");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    played.posts(json!({ "hook_event_name": "Stop", "prompt_id": "p1" }));
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
    let mut result = result("toolu_1", "a1", model("opus").as_str());
    result["tool_response"]["status"] = json!("async_launched");
    played.posts(result);
    let (stands, events) = (played.desk.stands(), played.enforced());
    let told = played.spawns("toolu_2");
    let second = told["permissionDecision"].as_str();
    assert_eq!(
        (stands, events, second),
        ((0, 1), vec!["decided"], Some("deny")),
        "{RULES}: {told}"
    );
    for event in ["SubagentStart", "SubagentStop"] {
        played.posts(json!({
            "hook_event_name": event,
            "agent_id": "a1",
            "agent_type": "reviewer",
        }));
    }
    let told = played.spawns("toolu_3");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
}

/// The rule says its level of the call of another session as well, as where it answers that one too late. A call
/// at enforce that nobody could judge is refused all the same, whichever of the two is said last.
#[test]
fn a_call_that_nobody_could_judge_goes_by_its_own_level_and_not_by_that_of_another() {
    struct Between(Arc<Desk>);
    impl Spawns for Between {
        fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
            self.0.becomes(spawn)
        }

        fn starts_on(&self, spawn: &Spawn) -> StartsOn {
            let later = spawn.at.unix_millis() + 1;
            let of_another_time = Spawn {
                at: Timestamp::from_unix_millis(later).expect("a time"),
                level: Level::Advise,
                ..spawn.clone()
            };
            let of_another_session = Spawn {
                session: crate::daemon::placing::world::session_id(99),
                level: Level::Advise,
                ..spawn.clone()
            };
            let others = [of_another_time, of_another_session];
            others.iter().for_each(|other| {
                self.0.starts_on(other);
            });
            let said = self.0.starts_on(spawn);
            others.iter().for_each(|other| {
                self.0.starts_on(other);
            });
            said
        }
    }
    let asks = |desk: &Arc<Desk>, _: &Arc<SimulatedClock>| {
        Arc::new(Between(Arc::clone(desk))) as Arc<dyn Spawns>
    };
    let home = for_one("hub-between");
    let mut played = played_asking(
        VERSION,
        home,
        (Some(Level::Enforce), false, Vec::new()),
        asks,
    );
    played.behind = 700;
    let told = played.spawns("toolu_1");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    assert_eq!(played.desk.stands(), (0, 0), "{RULES}");
}

/// No hook says that a session is lost. What its workers hold goes all the same, with the next ask of
/// another session.
#[test]
fn a_session_that_is_lost_holds_nothing_for_the_workers_of_another() {
    struct Each;
    impl crate::daemon::ruled::Launches for Each {
        fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
            Some(HarnessVersion::from_reported(VERSION).expect("a version"))
        }
    }
    let mut played = played(for_one("hub-lost"), Some(Level::Enforce));
    played.hubbed.hub.launched_by(Arc::new(Each));
    played.spawns("toolu_1");
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/shop",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let told = played.spawns("toolu_2");
    assert_eq!(
        told["permissionDecision"], "deny",
        "the first holds the budget: {told}"
    );
    let texts = played.hubbed.texts();
    let mut starts = texts
        .iter()
        .map(|text| -> Value { serde_json::from_str(text).expect("JSON") });
    let mut end = starts
        .find(|event| event["kind"] == "session.started")
        .expect("the start of the first session");
    let after = played.stamped + 3_600_000;
    end["id"] = json!("01a24aff-0000-700e-80ff-000000000002");
    end["at"] = json!(Timestamp::from_unix_millis(after).expect("a time"));
    end["kind"] = json!("session.ended");
    end["version"] = json!(1);
    end["source"] = json!("hive");
    end["turn"] = Value::Null;
    end["data"] = json!({ "cause": { "kind": "lost" }, "harness_id": null });
    played.keeps(&end);
    let told = played.spawns("toolu_3");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
}

/// What nobody knows of the runs above a worker is said and holds nothing, so no session may bring its own
/// run into that state. Whatever a session does, the start of its run stays known.
#[test]
fn no_act_of_a_session_makes_a_run_above_a_worker_unknown() {
    let mut played = played(for_one("hub-runs-known"), Some(Level::Enforce));
    let start = |source: &str| {
        json!({
            "hook_event_name": "SessionStart",
            "cwd": "/work/shop",
            "source": source,
            "model": model("opus").as_str(),
        })
    };
    let acts = [
        json!({ "hook_event_name": "Stop", "prompt_id": "p1", "stop_hook_active": false }),
        json!({ "hook_event_name": "SubagentStop", "agent_id": "w1", "agent_type": "reviewer" }),
        json!({ "hook_event_name": "PreCompact", "trigger": "manual" }),
        start("compact"),
        start("clear"),
        json!({ "hook_event_name": "SessionEnd", "reason": "other" }),
        start("resume"),
    ];
    for (n, act) in acts.into_iter().enumerate() {
        let case = format!("{act}: {RULES}");
        played.posts(act);
        played.spawns(&format!("toolu_{n}"));
        let said = played.said.taken();
        assert!(!said.contains("the start of a run above"), "{case}: {said}");
        assert!(
            !said.contains("does not hold its session"),
            "{case}: {said}"
        );
        // Each run that an event of the log names has its start there.
        let events = played.events();
        let starts = |run| {
            let of = |event: &&Event| matches!(event.data, Data::RunStarted(_));
            events.iter().filter(of).any(|event| event.run == Some(run))
        };
        assert!(
            events.iter().filter_map(|event| event.run).all(starts),
            "{case}"
        );
    }
}

/// The person sets a budget by a command, for which the setting steer is not needed, and the next worker is
/// held by it. A cap that is raised frees nothing that another one still holds, and the answer names that
/// one.
#[test]
fn a_budget_that_the_person_sets_holds_the_next_worker_until_no_cap_does() {
    let home = Homely::new("hub-set");
    let price = home.price("opus");
    let mut played = played(home, Some(Level::Enforce));
    let (shop, web) = (of_project(1), of_project(2));
    let (status, answer) = played.sets(1, &shop, Some(1));
    assert_eq!(status, 202, "{RULES}: {answer}");
    assert_eq!(answer["binds"], json!([]), "{RULES}");
    assert_eq!(answer["unweighed"], json!([]), "{RULES}");
    let told = played.spawns("toolu_1");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let (status, answer) = played.sets(2, &web, Some(price + 1));
    assert_eq!(status, 202, "{RULES}: {answer}");
    let above = json!([{
        "place": shop,
        "cap": 1,
        "unit": "money",
        "per": "day",
        "stands": { "kind": "command" },
    }]);
    assert_eq!(answer["binds"], above, "{RULES}");
    let told = played.spawns("toolu_2");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let taken = played.sets(3, &shop, None);
    assert_eq!(taken.0, 202, "{RULES}: {}", taken.1);
    assert_eq!(played.sets(3, &shop, None), taken, "the same id: {RULES}");
    let told = played.spawns("toolu_3");
    assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    assert_eq!(played.sets(3, &shop, Some(1)).0, 409, "{RULES}");
    assert_eq!(played.sets(4, &of_project(9), Some(1)).0, 404, "{RULES}");
    let events = played.events();
    let set: Vec<_> = (events.iter())
        .filter_map(|event| match &event.data {
            Data::BudgetSet(set) => Some((set.cap.map(Money::micros), event.actor.as_ref()?)),
            _ => None,
        })
        .collect();
    let caps: Vec<_> = set.iter().map(|(cap, _)| *cap).collect();
    assert_eq!(caps, [Some(1), Some(price + 1), None], "{RULES}");
    let is_a_person = |actor: &Actor| matches!(actor, Actor::Person { .. });
    assert!(set.iter().all(|(_, by)| is_a_person(by)), "{RULES}");
}

/// The budget of a place is the last one by the time of its event. The clock may be set back between two commands, and
/// two may come within one millisecond.
#[test]
fn the_last_command_that_set_a_budget_holds_whatever_the_clock_says() {
    for back in [0, 2_000] {
        let given: Arc<Mutex<Option<Arc<SimulatedClock>>>> = Arc::default();
        let kept = Arc::clone(&given);
        let asks = move |desk: &Arc<Desk>, clock: &Arc<SimulatedClock>| {
            *lock(&kept) = Some(Arc::clone(clock));
            Arc::clone(desk) as Arc<dyn Spawns>
        };
        let home = Homely::new("hub-set-back");
        let mut played = played_asking(
            VERSION,
            home,
            (Some(Level::Enforce), false, Vec::new()),
            asks,
        );
        let clock = lock(&given).clone().expect("the clock of the hub");
        for (n, cap) in [(1, 900_000_000_000), (2, 800_000_000_000), (3, 0)] {
            assert_eq!(played.sets(n, &of_project(1), Some(cap)).0, 202, "{RULES}");
            let before = clock.now().unix_millis() - back;
            clock.set(Timestamp::from_unix_millis(before).expect("a time"));
        }
        let told = played.spawns("toolu_1");
        assert_eq!(
            told["permissionDecision"], "deny",
            "back {back}: {RULES}: {told}"
        );
    }
}

/// Only the person sets a budget, whatever the setting steer says. A session that the budget holds and
/// whose process nobody knows may be the one that sends the command, with the credential of a page as well.
#[test]
fn a_command_that_sets_a_budget_is_taken_from_the_person_alone() {
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    for steer in [false, true] {
        let home = Homely::new("hub-set-whose");
        let mut played = played_in(VERSION, home, Some(Level::Enforce), steer);
        // The daemon learns by the ask what stands above the project of the session.
        played.spawns("toolu_1");
        let events = played.events();
        let session = events.iter().find_map(|event| match &event.data {
            Data::SessionStarted(_) => event.session,
            _ => None,
        });
        let session = session.expect("the session of the test started");
        let host = format!("127.0.0.1:{PORT}");
        let token = played.hubbed.token.clone();
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ];
        let asked = Asked {
            method: "POST",
            path: "/v1/budgets",
            headers: &headers,
        };
        let mut projects = world::tree_of_projects();
        projects.push(world::project_of_tree(3, "till", None));
        let with_till = World {
            projects: vec![(None, projects)],
            accounts: Homely::accounts(),
            ..first_world()
        };
        let prices = Some(played.home.prices());
        played.hubbed.hub.define(with_till, prices);
        let (shop, till) = (sets(&of_project(1), None), sets(&of_project(3), None));
        let nowhere = sets(&of_project(9), None);
        let refused = |played: &Played, body: &str, whose| {
            let hub = &played.hubbed.hub;
            assert!(hub.asks_whose(&asked, body.as_bytes()).is_some(), "{RULES}");
            let answer = hub.not_the_persons(&asked, body.as_bytes(), whose)?;
            let words = String::from_utf8_lossy(&answer.body).into_owned();
            Some((answer.status, words))
        };
        let unheld = format!("does not know which process runs the session {session}, whose work");
        for (body, whose, says) in [
            (
                &shop,
                Whose::Session(session, 41),
                "comes from a process of a session",
            ),
            (
                &till,
                Whose::Session(session, 41),
                "comes from a process of a session",
            ),
            (
                &nowhere,
                Whose::Session(session, 41),
                "comes from a process of a session",
            ),
            (
                &shop,
                Whose::Untold(Untold::Gone),
                "names no process that sent",
            ),
            (&shop, Whose::NoSession, unheld.as_str()),
        ] {
            let answer = refused(&played, body, whose);
            let (status, words) = answer.unwrap_or_else(|| panic!("{whose:?}: {RULES}"));
            assert_eq!(status, 422, "{whose:?}: {words}");
            assert!(words.contains(says), "{whose:?}: {words}");
        }
        // The project 3 holds no work of the session, and a body that does not read is refused by its
        // route.
        for body in [till.as_str(), "{}"] {
            assert_eq!(refused(&played, body, Whose::NoSession), None, "{RULES}");
        }
        let page = played.hubbed.page.clone();
        let mut of_the_page = headers;
        of_the_page[1].1 = page.as_str();
        let by_page = Asked {
            headers: &of_the_page,
            ..asked
        };
        let hub = &played.hubbed.hub;
        assert!(
            hub.asks_whose(&by_page, shop.as_bytes()).is_some(),
            "{RULES}"
        );
        for body in [shop.as_str(), till.as_str(), nowhere.as_str(), "{}"] {
            let whose = [
                Whose::Session(session, 41),
                Whose::Untold(Untold::Gone),
                Whose::NoSession,
            ];
            for whose in whose {
                let judged = |by| hub.not_the_persons(by, body.as_bytes(), whose);
                let judged = |by| judged(by).map(|answer| (answer.status, answer.body));
                let (with_a_page, as_typed) = (judged(&by_page), judged(&asked));
                assert_eq!(
                    with_a_page, as_typed,
                    "by a page, {whose:?}, {body}: {RULES}"
                );
            }
        }
        let ends = json!({ "hook_event_name": "SessionEnd", "reason": "other" });
        played.posts(ends);
        let after = refused(&played, &shop, Whose::NoSession);
        assert_eq!(after, None, "no session runs: {RULES}");
    }
}

/// A place that nothing names holds no work of any session, so its budget is about none. The look at whose the
/// command is says itself that there is no such place, and the route says it as well. An id that came before with
/// another body is the conflict that it is anywhere else. One that is known is refused with every session whose
/// process nobody knows.
#[test]
fn a_budget_is_about_the_sessions_of_its_place_and_about_none_where_there_is_no_such_place() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    // No worker was judged yet, so the daemon knows of no session which projects hold its work.
    let home = Homely::new("hub-set-nowhere");
    let mut played = played(home, Some(Level::Enforce));
    played.session = "s2";
    played.posts(json!({
        "hook_event_name": "SessionStart",
        "cwd": "/work/shop",
        "source": "startup",
        "model": model("opus").as_str(),
    }));
    let events = played.events();
    let started = events.iter().filter_map(|event| match &event.data {
        Data::SessionStarted(_) => Some(event.session?.to_string()),
        _ => None,
    });
    let sessions: Vec<String> = started.collect();
    assert_eq!(sessions.len(), 2, "two sessions run");
    let host = format!("127.0.0.1:{PORT}");
    let token = played.hubbed.token.clone();
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let asked = Asked {
        method: "POST",
        path: "/v1/budgets",
        headers: &headers,
    };
    let known = [
        of_project(1),
        json!({ "kind": "account", "account": world::account_id(1) }),
    ];
    let unknown = [
        of_project(9),
        json!({ "kind": "run", "run": world::run_id(9) }),
        json!({ "kind": "account", "account": world::account_id(9) }),
    ];
    let of = |place: &Value, played: &Played| {
        let body = sets(place, Some(1));
        let hub = &played.hubbed.hub;
        let answer = hub.not_the_persons(&asked, body.as_bytes(), Whose::NoSession)?;
        let words = String::from_utf8_lossy(&answer.body).into_owned();
        Some((answer.status, words))
    };
    for place in &known {
        let (status, words) = of(place, &played).unwrap_or_else(|| panic!("{place}: {RULES}"));
        assert_eq!(status, 422, "{place}: {words}");
        for session in &sessions {
            assert!(words.contains(session), "{place}, {session}: {words}");
        }
    }
    let looked = |place: &Value, played: &Played| of(place, played).map(|(status, _)| status);
    for (n, place) in (1..).zip(&unknown) {
        assert_eq!(looked(place, &played), Some(404), "{place}: {RULES}");
        assert_eq!(played.sets(n, place, Some(1)).0, 404, "{place}: {RULES}");
    }
    assert_eq!(played.sets(0xa1, &known[0], Some(5)).0, 202, "{RULES}");
    for place in &unknown {
        assert_eq!(looked(place, &played), Some(409), "{place}: {RULES}");
        assert_eq!(played.sets(0xa1, place, Some(1)).0, 409, "{place}: {RULES}");
    }
}

/// A project that the tree leaves out goes on being held to its budget, and so may an account that left the list.
/// The person changes both all the same, and a session whose process nobody knows changes neither. The project of a
/// run gets its first budget then as well.
#[test]
fn the_person_changes_the_budget_of_a_place_that_the_files_name_no_longer() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let mut played = played(Homely::new("hub-set-left-out"), Some(Level::Enforce));
    let prices = Some(played.home.prices());
    let with = |projects: Vec<Project>, accounts: Vec<Account>| World {
        projects: vec![(None, projects)],
        accounts,
        ..first_world()
    };
    let (shop, web) = (of_project(1), of_project(2));
    let listed = json!({ "kind": "account", "account": world::account_id(1) });
    let hub = &mut played.hubbed.hub;
    hub.define(with(Vec::new(), Vec::new()), prices.clone());
    // The session works in the project 2, which its run names.
    for (n, place, status) in [(1, &shop, 404), (2, &listed, 404), (3, &web, 202)] {
        assert_eq!(played.sets(n, place, Some(1)).0, status, "{place}: {RULES}");
    }
    let whole = with(world::tree_of_projects(), Homely::accounts());
    played.hubbed.hub.define(whole, prices.clone());
    for (n, place) in [(4, &shop), (5, &listed)] {
        assert_eq!(played.sets(n, place, Some(1)).0, 202, "{place}: {RULES}");
    }
    let told = played.spawns("toolu_1");
    assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    let hub = &mut played.hubbed.hub;
    hub.define(with(Vec::new(), Vec::new()), prices.clone());
    let (host, token) = (format!("127.0.0.1:{PORT}"), played.hubbed.token.clone());
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let asked = Asked {
        method: "POST",
        path: "/v1/budgets",
        headers: &headers,
    };
    for place in [&shop, &listed] {
        let body = sets(place, None);
        let hub = &played.hubbed.hub;
        let answer = hub.not_the_persons(&asked, body.as_bytes(), Whose::NoSession);
        let status = answer.map(|answer| answer.status);
        assert_eq!(status, Some(422), "{place}: {RULES}");
    }
    for (n, place) in [(6, &shop), (7, &web), (8, &listed)] {
        assert_eq!(played.sets(n, place, None).0, 202, "{place}: {RULES}");
    }
    let whole = with(world::tree_of_projects(), Homely::accounts());
    played.hubbed.hub.define(whole, prices);
    let told = played.spawns("toolu_2");
    assert_ne!(told["permissionDecision"], "deny", "{RULES}: {told}");
}

/// A budget is said to be reached once for each cap that the person gave it, and its item waits then, whatever the
/// clock did between the commands and the calls.
#[test]
fn a_budget_is_said_to_be_reached_once_for_each_cap_whatever_the_clock_says() {
    // How far the clock goes back once the budget is reached, and once the last command set it.
    for (after_reached, after_set) in [(0, 0), (5_000, 0), (0, 600_000), (5_000, 600_000)] {
        let given: Arc<Mutex<Option<Arc<SimulatedClock>>>> = Arc::default();
        let kept = Arc::clone(&given);
        let asks = move |desk: &Arc<Desk>, clock: &Arc<SimulatedClock>| {
            *lock(&kept) = Some(Arc::clone(clock));
            Arc::clone(desk) as Arc<dyn Spawns>
        };
        let list = (Some(Level::Enforce), true, Vec::new());
        let home = Homely::new("hub-said-once");
        let mut played = played_asking(VERSION, home, list, asks);
        let clock = lock(&given).clone().expect("the clock of the hub");
        let goes = |by: i64| {
            let at = clock.now().unix_millis() + by;
            clock.set(Timestamp::from_unix_millis(at).expect("a time"));
        };
        // Each hook is stamped with the time of the clock.
        let posts = |played: &mut Played, input: Value| {
            goes(1_000);
            played.stamped = clock.now().unix_millis() - i64::from(played.next + 1) * 1_000;
            played.posts(input)
        };
        let case = format!("back {after_reached} and {after_set}: {RULES}");
        // The stamp of the first hook lies an hour after the clock of the rig.
        goes(7_200_000);
        let shop = of_project(1);
        let cap = played.home.price("opus") + 1;
        assert_eq!(played.sets(1, &shop, Some(cap)).0, 202, "{case}");
        posts(&mut played, reviewer("toolu_1"));
        played.requested("a1");
        posts(&mut played, result("toolu_1", "a1", model("opus").as_str()));
        posts(&mut played, reviewer("toolu_2"));
        assert_eq!(played.items().len(), 1, "{case}");
        goes(1_000 - after_reached);
        assert_eq!(played.sets(2, &shop, Some(cap * 100)).0, 202, "{case}");
        goes(1_000);
        assert_eq!(played.sets(3, &shop, Some(cap)).0, 202, "{case}");
        goes(-after_set);
        for call in ["toolu_3", "toolu_4", "toolu_5"] {
            let told = posts(&mut played, reviewer(call));
            let told = &told["hookSpecificOutput"];
            assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
        }
        let items = played.items();
        assert_eq!(items.len(), 2, "one item of each time: {case}: {items:?}");
        let of = |is: fn(&Data) -> bool| {
            let events = played.events();
            events.iter().filter(|event| is(&event.data)).count()
        };
        let reached = of(|data| matches!(data, Data::BudgetReached(_)));
        let withdrawn = of(|data| matches!(data, Data::NeedsYouWithdrawn(_)));
        assert_eq!((reached, withdrawn), (2, 1), "{case}");
    }
}

/// What the item of a reached budget says is no longer so once the person gives that budget another cap.
/// A cap of a project file goes on, and so does its item.
#[test]
fn the_item_of_a_reached_budget_goes_with_the_command_that_gives_it_another_cap() {
    for by_command in [true, false] {
        let home = if by_command {
            Homely::new("hub-item-goes")
        } else {
            for_one("hub-item-stays")
        };
        let cap = home.price("opus") + 1;
        let mut played = played_in(VERSION, home, Some(Level::Enforce), true);
        let (shop, web) = (of_project(1), of_project(2));
        if by_command {
            assert_eq!(played.sets(1, &shop, Some(cap)).0, 202, "{RULES}");
        }
        played.spawns("toolu_1");
        played.requested("a1");
        played.posts(result("toolu_1", "a1", model("opus").as_str()));
        played.spawns("toolu_2");
        let raised = |played: &Played| {
            let events = played.events();
            let raised = events.iter().find_map(|event| match &event.data {
                Data::NeedsYouRaised(item) => Some(item.id),
                _ => None,
            });
            let withdrawn: Vec<_> = (events.iter())
                .filter_map(|event| match &event.data {
                    Data::NeedsYouWithdrawn(one) => Some((one.item, json!(one.cause))),
                    _ => None,
                })
                .collect();
            (raised, withdrawn)
        };
        let (item, _) = raised(&played);
        let item = item.unwrap_or_else(|| panic!("the budget raises an item: {RULES}"));
        // A cap of another place, and the same cap again, change nothing of it.
        assert_eq!(played.sets(2, &web, Some(cap * 100)).0, 202, "{RULES}");
        if by_command {
            assert_eq!(played.sets(3, &shop, Some(cap)).0, 202, "{RULES}");
        }
        assert_eq!(raised(&played).1, Vec::new(), "{RULES}");
        let (status, answer) = played.sets(4, &shop, Some(cap * 100));
        assert_eq!(status, 202, "{RULES}: {answer}");
        let goes = Vec::from_iter(by_command.then(|| (item, answer["event"].clone())));
        assert_eq!(
            raised(&played).1,
            goes,
            "by a command: {by_command}: {RULES}"
        );
    }
}
