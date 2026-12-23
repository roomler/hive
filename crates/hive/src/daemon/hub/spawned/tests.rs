//! The job of a hook and the enforcement of the router (the module doc of `spawned.rs`): a session
//! that Hive launched posts the hooks of its calls to a hub whose list holds the rule of the router,
//! and what the harness reads and what the log holds are compared with what the desk decided.

use std::cell::Cell;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use hive_claude::adapter::HARNESS;
use hive_core::actor::Actor;
use hive_core::clock::SimulatedClock;
use hive_core::cost::Money;
use hive_core::event::ReadEvent;
use hive_core::event::placement::Level;
use hive_core::event::rule::Done;
use hive_core::event::tool::ToolOutcome;
use hive_core::id::{AgentId, ExternalId, ProjectId};
use hive_core::needs::NeedsYouKind;
use hive_core::place::{Folder, Spelling};
use hive_core::time::Duration;
use hive_registry::file::Disk;
use hive_registry::kinds::project::ProjectKind;
use hive_registry::registry::{Origin, Registry};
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
    Since, Viewed, Writes, first_world, read_own,
};
use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::placing::files::{self, Not, Stands, Worktrees};
use crate::daemon::placing::laid::{Ahead, Call, Reading, SoFar};
use crate::daemon::placing::types::{self, Types};
use crate::daemon::placing::world::{self, World as Homely, model, project_id};
use crate::daemon::ruled::{AskedBefore, late};
use crate::daemon::spool::Note;
use crate::daemon::stamp::{STAMP, Stamp};
use crate::enforce::{Becomes, Spawn, Spawns};
use crate::rules::making::{Definitions, NoProfiles};
use crate::rules::order::Settings;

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
        let stands = files::stands(&self.registry, &Disk, not, none, &mut || {});
        Stands { mains, ..stands }
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&Disk, place, config, &[])
    }
}

/// The files of a place as the daemon reads them (`files::stands`): it starts with those of the home, and
/// reads a checkout once a place in it is asked.
struct Checkouts {
    registry: Mutex<Registry>,
    home: std::path::PathBuf,
    known: Worktrees,
}

impl Checkouts {
    /// A daemon over `home` that has asked no place yet.
    fn of(home: &Homely) -> Self {
        Self {
            registry: Mutex::new(home.registry()),
            home: home.home.folder().to_owned(),
            known: Worktrees::default(),
        }
    }
}

impl Grounds for Checkouts {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let not = Not {
            home: &self.home,
            person: None,
        };
        files::stands(&self.registry, &Disk, not, (place, &self.known), &mut || {})
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&Disk, place, config, &[])
    }
}

/// The folder `/work/shop`, as the system of the node spells it, declares the project 2 of the home,
/// which stands below the project 1, each folder of the name `till` the project 3, and each of the name
/// `api` the project 4.
struct Shop;

impl Declarations for Shop {
    fn declared(&self, _: NodeId, folder: &Spelling) -> Option<ProjectId> {
        let shop = Folder::new("/work/shop".to_owned()).expect("a folder");
        let shop = Spelling::of(folder.system(), &shop);
        let named = [("till", 3), ("api", 4)].into_iter();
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
    asked: Arc<AtomicUsize>,
    appends_fail: Arc<AtomicUsize>,
    home: Homely,
    version: &'static str,
    /// What the hub said.
    said: crate::daemon::diagnostics::Queue,
    /// What was read of the disk for the hooks that come, where the test read it.
    laid: Option<Arc<Laid>>,
    /// How many milliseconds ago the request of a hook came, as the job takes it.
    behind: i64,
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
        asked,
        appends_fail,
        home,
        version,
        said,
        laid: None,
        behind: 0,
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
        let kept = self.handed((n, AskedBefore::default()), states, input);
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
        let laid = self.laid.clone().or_else(reads);
        self.laid = None;
        let hub = &mut self.hubbed.hub;
        let came = hub.clock.now().unix_millis() - self.behind;
        let since = Since {
            at: Timestamp::from_unix_millis(came).expect("a time"),
            most: hub.asks_within,
        };
        let served = match self.note.take() {
            Some(note) => hub.serve_spooled(&request, &note, laid.as_ref()),
            None => {
                let served =
                    hub.serve_laid(&request, since, (laid.as_ref(), asks), Ready::default());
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
        hub.reads_ahead(harness, call, since)
    }

    /// Posts the next hook of the session, and gives what the harness reads.
    fn posts(&mut self, input: Value) -> Value {
        self.next += 1;
        let (status, body) = self.posted(self.next, true, input);
        assert_eq!(status, 200, "{body}");
        body
    }

    /// Sends the command that gives the budget of `place` the cap `cap` under the id `n`, and gives its
    /// status and its answer.
    fn sets(&mut self, n: u8, place: &Value, cap: Option<u64>) -> (u16, Value) {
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
        self.requested_of(worker, model("opus").as_str());
    }

    /// [`Self::requested`], of the model `ran`.
    fn requested_of(&mut self, worker: &str, ran: &str) {
        let seed = GoldenLog::read(&hive_testkit::mock_api::seed::folder());
        let seed = seed.unwrap_or_else(|why| panic!("{why}"));
        let read = |text: &String| -> Value { serde_json::from_str(text).expect("a line of JSON") };
        let texts = self.hubbed.texts();
        let of_kind = |texts: &[String], kind: &str| {
            let one = texts.iter().map(read).rfind(|event| event["kind"] == kind);
            one.unwrap_or_else(|| panic!("an event {kind}"))
        };
        let called = of_kind(&texts, "tool.called");
        let mut request = of_kind(&seed.texts, "model_request.completed");
        for field in ["at", "node", "run", "session", "turn"] {
            request[field] = called[field].clone();
        }
        let session: SessionId = serde_json::from_value(called["session"].clone()).expect("an id");
        let worker = ExternalId::from_reported(worker).expect("an id");
        request["agent"] = json!(AgentId::worker(session, &worker));
        request["id"] = json!("01a24aff-0000-700e-80ff-000000000001");
        request["data"]["harness_id"] = Value::Null;
        request["data"]["model"] = json!(ran);
        request["data"]["tokens"]["output"] = json!(10_000_000);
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
/// some: nothing is said of the routes, nothing is held, and the call is not rewritten. The log has no kind
/// for the refusal of a worker that has no tier.
#[test]
fn a_reached_budget_alone_refuses_a_worker_whose_routes_nobody_knows() {
    for level in [Level::Advise, Level::Enforce] {
        for tool in ["Agent", "Task", "Workflow"] {
            let case = format!("{level:?}, {tool}: {RULES}");
            let home = for_one("hub-unread");
            home.defines("reviewer", "model: opus\n");
            home.writes("projects/shop/router.toml", "this is no file of routes");
            let mut played = played(home, Some(level));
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
            assert_eq!(played.enforced(), Vec::<&str>::new(), "{case}");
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

/// Of the two hooks of one firing the first states no version, so it is asked nothing (`twins.rs`).
/// The second is asked, and what came of the worker is written with it, once, and the item of the budget
/// that it reached is raised with it.
#[test]
fn the_second_hook_of_one_firing_writes_what_the_first_could_not() {
    let mut played = played_in(VERSION, for_one("hub-twins"), Some(Level::Enforce), true);
    let ran = model("opus");
    let hooks = [
        (reviewer("toolu_1"), "a call"),
        (result("toolu_1", "a1", ran.as_str()), "a result"),
        (reviewer("toolu_2"), "a refused call"),
    ];
    let mut n = played.next;
    for (hook, what) in hooks {
        if what == "a refused call" {
            played.requested("a1");
        }
        n += 1;
        let (status, told) = played.posted(n, false, hook.clone());
        assert_eq!((status, told), (200, Value::Null), "{what} is not asked");
        n += 1;
        let (status, _) = played.posted(n, true, hook.clone());
        assert_eq!(status, 200, "{what}");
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
        assert!(reading.learns(), "{RULES}");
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
    assert!(known.files().is_some_and(|files| !files.all), "{RULES}");
    played.laid = Some(Arc::new(known));
    let told = played.spawns("toolu_1");
    if level == Level::Advise {
        let says = told["additionalContext"].as_str().unwrap_or_default();
        assert!(says.contains(lacks), "{RULES}: {told}");
    } else {
        assert_eq!(told["updatedInput"]["model"], "opus", "{RULES}: {told}");
    }

    let second = reading(&played, "toolu_2").read(&SoFar::default());
    assert!(second.files().is_some_and(|files| !files.all), "{RULES}");
    assert!(begins.try_recv().is_err(), "one reading of it: {RULES}");
    played.laid = Some(Arc::new(second));
    let told = played.spawns("toolu_2");
    if level == Level::Enforce {
        assert_eq!(told["permissionDecision"], "deny", "{RULES}: {told}");
    }

    go.send(()).expect("the reading waits");
    let whole = learner.join().expect("the reading ends");
    assert!(whole.files().is_some_and(|files| files.all), "{RULES}");
    assert!(played.hubbed.hub.learns_ahead().is_none(), "{RULES}");
    let third = reading(&played, "toolu_3").read(&SoFar::default());
    assert!(third.files().is_some_and(|files| files.all), "{RULES}");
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
            let checkouts = Checkouts::of(&played.home);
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
            assert!(reading.learns(), "{case}");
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

/// Two checkouts of the project 3 disagree about what stands above it, so the tree has no place for it and
/// the sessions there run in no project of a file. The one that says that nothing does takes no cap off, nor
/// does one that the home lists for another project and that says that this one does: the work in each of the
/// two is held by the day of the project 1, and the coordinator reads which file it is.
#[test]
fn work_in_checkouts_that_disagree_is_held_by_what_each_of_them_says() {
    let both = [("one", "two"), ("two", "one")].into_iter();
    let both = both.flat_map(|of| [(of, false), (of, true)]);
    for ((asks, other), starts_again, of_two) in
        both.flat_map(|(of, again)| ["", "parent = \"play\"\n"].map(|of_two| (of, again, of_two)))
    {
        let case = format!("{asks}, {starts_again}, {of_two:?}: {RULES}");
        let home = for_one("hub-disagree");
        home.defines("reviewer", "model: opus\n");
        let listed = home.home.folder().join("two");
        let of_play = format!("[[workspace]]\npath = '{}'\n", listed.display());
        home.writes("projects/play/project.toml", &world::declares(4, &of_play));
        for (checkout, above) in [("one", "parent = \"shop\"\n"), ("two", of_two)] {
            let text = world::declares(3, &format!("name = \"till\"\n{above}"));
            home.writes(&format!("{checkout}/.hive/project.toml"), &text);
        }
        let mut played = played(home, Some(Level::Enforce));
        let begins = |played: &mut Played| {
            let checkouts = Checkouts::of(&played.home);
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
        let told = played.spawns("toolu_1");
        assert_ne!(told["permissionDecision"], "deny", "{case}: {told}");
        let says = told["additionalContext"].as_str().unwrap_or_default();
        let is_left_out = says.contains("project.toml is left out of the tree of the projects");
        assert!(is_left_out, "{case}: {told}");
        let told = played.spawns("toolu_2");
        assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
        let why = told["permissionDecisionReason"]
            .as_str()
            .unwrap_or_default();
        assert!(why.contains("project"), "{case}: {why}");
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
    let checkouts = Checkouts::of(&played.home);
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

/// A branch brings a project below the one of the main checkout. The first session in its worktree is filed
/// nowhere, and the cap of that project holds it.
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
    let checkouts = Checkouts::of(&played.home);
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

    played.laid = Some(Arc::new(
        Reading::new(grounds, None, None, None).read(&SoFar::default()),
    ));
    let told = played.spawns("toolu_2");
    let why = told["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    assert!(why.contains("were not read in time"), "{RULES}: {told}");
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
/// it: what a hook waited for the hub before is gone from its second.
#[test]
fn the_files_of_a_call_are_read_within_what_is_left_of_its_second() {
    let mut played = played(for_one("hub-ahead-left"), Some(Level::Enforce));
    let call = Call::of(played.input(reviewer("toolu_1")).to_string().as_bytes());
    let call = call.expect("the call of a worker");
    let mut within = |behind: i64| {
        played.behind = behind;
        let ahead = played.ahead(HARNESS, call.clone());
        ahead.expect("the router is asked").within
    };
    let at_once = within(0);
    let half_of_what_went_by = core::time::Duration::from_millis(250);
    assert_eq!(within(500), at_once - half_of_what_went_by, "{RULES}");
    assert_eq!(within(1_000), core::time::Duration::ZERO, "{RULES}");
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
                assert_eq!(kept.again(), None, "{case}");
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
        assert_eq!(kept.again(), None, "{level:?}: {RULES}");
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
/// that Hive did not launch: a later one there may find another repository, and the router may be on by then.
#[test]
fn the_place_of_a_session_is_told_as_it_starts() {
    let mut played = played(for_one("hub-met"), None);
    let told = Arc::new(Heard::default());
    let hub = &mut played.hubbed.hub;
    hub.place_workers(
        Arc::clone(&played.desk),
        Arc::clone(&told) as Arc<dyn Grounds>,
    );
    let before = lock(&told.0).len();
    assert_eq!(before, 0, "what started before is told by nobody: {RULES}");
    for (session, folder) in [("s8", "/work/shop/till"), ("s9", "/work/shop/api")] {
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
/// it goes on and says so.
#[test]
fn a_worker_of_which_the_log_knows_no_session_is_judged_at_the_next_try() {
    for (level, says) in [
        (Level::Enforce, "permissionDecisionReason"),
        (Level::Advise, "additionalContext"),
    ] {
        let mut played = played(for_one("hub-no-facts"), Some(level));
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
        assert_eq!(played.desk.stands(), (0, 0), "{level:?}: {RULES}");
        // The log holds it from then on, and the router is asked.
        let told = played.spawns("toolu_2");
        assert_ne!(
            told["permissionDecision"], "deny",
            "{level:?}: {RULES}: {told}"
        );
        assert!(
            !told.to_string().contains("not asked"),
            "{level:?}: {RULES}: {told}"
        );
        assert_eq!(played.desk.stands().0, 1, "the second is asked: {RULES}");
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

/// Only the person sets a budget, whatever the setting steer says. A session that the budget holds and
/// whose process nobody knows may be the one that sends the command.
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
        let (shop, till) = (sets(&of_project(1), None), sets(&of_project(3), None));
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
        let ends = json!({ "hook_event_name": "SessionEnd", "reason": "other" });
        played.posts(ends);
        let after = refused(&played, &shop, Whose::NoSession);
        assert_eq!(after, None, "no session runs: {RULES}");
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
