//! What a whole daemon says of a sanitizer that is closed, over a home whose vault keeps its values in its encrypted
//! file (`through.rs`, `Doors::asks`). The vault goes away as a folder does whose file with the id is gone.

use hive_api::contract::views::{Installation, SanitizerClosed, SanitizerState, SecretToRotate};
use hive_core::event::secret::Guard;
use hive_core::event::{EventId, ReadEvent};
use hive_store::contract::{Entry, Scope};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::*;
use crate::daemon::through::seen;
use crate::daemon::through::tests::Stuck;
use crate::sanitizer::tests::{HANDLE, VALUE, guards_the_value};
use crate::vault;

/// The start of the clock of a daemon of a test.
fn begins() -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
}

/// The time so many minutes after [`begins`].
fn after(minutes: i64) -> Timestamp {
    Timestamp::from_unix_millis(begins().unix_millis() + minutes * 60_000).expect("a time")
}

/// A home whose vault guards a value, and the clock of its daemons.
struct Shop {
    home: TestHome,
    clock: Arc<SimulatedClock>,
    runtime: tokio::runtime::Runtime,
}

impl Shop {
    fn new(name: &str) -> Self {
        let home = TestHome::new(name).expect("a home of the test");
        // The first start draws the ids without which no vault opens.
        stop(started(&home)).expect("the daemon stops");
        guards_the_value(home.folder());
        Self {
            home,
            clock: Arc::new(SimulatedClock::new(begins())),
            runtime: runtime_of_the_test(),
        }
    }

    fn starts(&self) -> Started {
        let (diagnostics, clock) = (Diagnostics::new().0, Arc::clone(&self.clock));
        started_at(&self.home, diagnostics, 9, clock)
    }

    /// Takes the vault away, or brings it back.
    fn turns(&self, is_there: bool) {
        let id = vault::folder(self.home.folder()).join("vault.json");
        let away = self.home.folder().join("vault.json.away");
        let (from, to) = if is_there { (away, id) } else { (id, away) };
        std::fs::rename(from, to).expect("the file moves");
    }

    /// Since when the daemon says that its sanitizer is closed, and why. It says nothing else of it.
    fn told(&self, started: &Started) -> Option<SanitizerClosed> {
        self.state(started).map(|state| {
            assert_eq!(state.rotate, None);
            state.closed.expect("nothing else is said")
        })
    }

    /// What the daemon says of its sanitizer to one who asks over the socket.
    fn state(&self, started: &Started) -> Option<SanitizerState> {
        let request = axum::extract::Request::builder()
            .uri("/v1/installation")
            .header("Host", format!("127.0.0.1:{}", started.port))
            .header(
                "Authorization",
                format!("Bearer {}", started.token.as_str()),
            )
            .body(Body::empty())
            .expect("a request of the test");
        let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let ruled = Ruling {
            doors: hub.doors(),
            ..ruling()
        };
        drop(hub);
        let (status, body) = ruled_answer(&self.runtime, started, &None, ruled, request)
            .recv_timeout(WAIT)
            .expect("the daemon answers");
        assert_eq!(status, StatusCode::OK, "{body}");
        let said: Installation = serde_json::from_str(&body).expect("the installation");
        let is_said = body.contains("\"sanitizer\"");
        assert_eq!(is_said, said.sanitizer.is_some(), "it is left out: {body}");
        said.sanitizer
    }

    /// The store of the home, whose daemon stopped.
    fn store(&self, at: Timestamp) -> SqliteStore {
        let opened = SqliteStore::open(
            self.home.folder(),
            draw(&SimulatedClock::new(at), &SeededEntropy::new(9)).expect("a draw"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        );
        opened.expect("the store of the home opens").store
    }

    /// The events of one kind in the log of the home, whose daemon stopped.
    fn kinds(&self, kind: &str) -> Vec<Value> {
        let store = self.store(begins());
        let most = std::num::NonZeroUsize::new(1_000).expect("a page");
        let page = store.reader().read(&Scope::All, None, most);
        let page = page.expect("the store reads");
        assert!(!page.more, "the log is longer than a page");
        let texts = page.entries.iter().filter_map(Entry::event);
        let events: Vec<Value> = texts
            .map(|stored| serde_json::from_str(stored.text.get()).expect("JSON"))
            .filter(|event: &Value| event["kind"] == kind)
            .collect();
        store.close().expect("the store closes");
        events
    }

    /// Writes an event of the kind `secret.<what>` into the log of the home, whose daemon stopped, and gives its id.
    fn logs(&self, n: u8, what: &str, data: &Value) -> EventId {
        let ids = ids::read_ids(self.home.folder())
            .expect("the ids of the home read")
            .expect("the first start keeps them");
        let at = after(i64::from(n));
        let mut store = self.store(at);
        let id = EventId::new(at, [n; hive_core::id::RANDOM_BYTES]);
        let actor = (what != "passed").then(|| json!({ "kind": "person", "person": ids.person }));
        let event = json!({
            "id": id, "at": at, "node": ids.node, "source": "hive", "run": null,
            "agent": null, "session": null, "turn": null, "actor": actor,
            "kind": format!("secret.{what}"), "version": 1, "data": data,
        });
        let text = event.to_string();
        let raw = RawValue::from_string(text.clone()).expect("JSON");
        let read = ReadEvent::from_text(raw).expect("an event");
        assert!(matches!(read, ReadEvent::Read(_)), "{text}");
        store.append(vec![text]).expect("the store takes it");
        store.close().expect("the store closes");
        id
    }

    fn passes(&self, minutes: u64) {
        let step = hive_core::time::Duration::from_millis(minutes * 60_000).expect("a duration");
        self.clock.advance(step);
    }
}

/// The first answer after a change of the vault says what is so then: that the vault went away, and that it is back. The time
/// is that at which the daemon found it, and stays while the vault does. Nothing is said of a vault that answers.
#[test]
fn the_installation_says_since_when_the_sanitizer_is_closed_and_why() {
    let shop = Shop::new("shut-told");
    let daemon = shop.starts();
    assert_eq!(shop.told(&daemon), None);
    shop.passes(5);
    shop.turns(false);
    let closed = shop.told(&daemon).expect("the vault is away");
    assert_eq!(closed.since, after(5));
    assert!(closed.why.contains("vault.json"), "{}", closed.why);
    assert!(!closed.why.contains("being read"), "{}", closed.why);
    shop.passes(120);
    assert_eq!(shop.told(&daemon), Some(closed));
    shop.turns(true);
    assert_eq!(shop.told(&daemon), None);
    shop.turns(false);
    shop.passes(1);
    let again = shop.told(&daemon).expect("the vault is away once more");
    assert_eq!(again.since, after(126));
    stop(daemon).expect("the daemon stops");
}

/// Where no hook comes and nobody asks, a tick finds that the vault went away. The person who asks hours later is told since when.
#[test]
fn a_tick_finds_that_the_sanitizer_closed() {
    let shop = Shop::new("shut-tick");
    let daemon = shop.starts();
    shop.turns(false);
    shop.passes(1);
    shop.runtime.block_on(tick_of_the_ends(&daemon.hub));
    shop.passes(180);
    let closed = shop.told(&daemon).expect("the vault is away");
    assert_eq!(closed.since, after(1));
    stop(daemon).expect("the daemon stops");
}

/// A daemon that starts while the vault is away says so from its start on.
#[test]
fn a_start_finds_that_the_sanitizer_is_closed() {
    let shop = Shop::new("shut-start");
    shop.turns(false);
    shop.passes(10);
    let daemon = shop.starts();
    shop.passes(30);
    let closed = shop.told(&daemon).expect("the vault is away");
    assert_eq!(closed.since, after(10));
    stop(daemon).expect("the daemon stops");
}

/// A file `sanitizer.toml` that does not read closes the sanitizer as well, and the reason names the file.
#[test]
fn a_file_that_does_not_read_is_told_as_the_reason() {
    let shop = Shop::new("shut-file");
    std::fs::write(
        shop.home.folder().join("sanitizer.toml"),
        "[[pattern]]\nname = 7\n",
    )
    .expect("the file is written");
    let daemon = shop.starts();
    let closed = shop.told(&daemon).expect("the file does not read");
    assert_eq!(closed.since, begins());
    assert!(closed.why.contains("sanitizer.toml"), "{}", closed.why);
    stop(daemon).expect("the daemon stops");
}

/// The reason names the file of the ids that does not read, and not where the home lies, since every process of a session
/// may ask for it and the path can hold the name of the person.
#[test]
fn the_reason_names_no_path_of_the_home() {
    let shop = Shop::new("shut-ids");
    shop.turns(false);
    let daemon = shop.starts();
    std::fs::write(shop.home.folder().join(ids::IDS_FILE), "{}").expect("the file is written");
    shop.turns(true);
    let closed = shop.told(&daemon).expect("no id opens the vault");
    let why = &closed.why;
    assert!(why.contains(ids::IDS_FILE), "{why}");
    let name = shop.home.folder().file_name().expect("the home has a name");
    assert!(!why.contains(&*name.to_string_lossy()), "{why}");
    stop(daemon).expect("the daemon stops");
}

/// The commands ask by the question for the installation whether a daemon runs, and give it a few seconds. So the daemon
/// answers them in its own time where the store of the system hangs, and says that the sanitizer is closed. Otherwise
/// `hive doctor` says that none runs, and a start tries a second one.
#[test]
fn a_store_that_hangs_hides_no_daemon_from_the_commands() {
    let asked = seen::asked(false);
    for most in [command::ASK_WAIT, crate::doctor::checks::daemon::ASK_WAIT] {
        assert!(2 * asked < most, "{most:?}");
    }
    let home = TestHome::new("shut-hangs").expect("a home of the test");
    let started = started(&home);
    let vault = Stuck::default();
    vault.told.guards(&[(HANDLE, VALUE)]);
    let clock = SimulatedClock::new(begins());
    let sanitizer = HomeSanitizer::over(Box::new(vault.clone()), Arc::new(clock));
    let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.guarded_by(sanitizer, guards);
    hub.doors().asks_for(SHORT);
    drop(hub);
    let hangs = vault.store.lock();
    let (stop, served) = serving(started);
    let client = Client::find(home.folder()).expect("the client finds the daemon");
    let closed = || {
        let answered = client.ask("GET", "/v1/installation", b"", WAIT);
        let answered = answered.expect("the daemon answers");
        let said: Installation = serde_json::from_slice(&answered.body).expect("the installation");
        said.sanitizer.and_then(|state| state.closed).is_some()
    };
    // Where the vault rests, nobody waits for a store twice. So it changes once more before the question.
    vault.told.guards(&[(HANDLE, VALUE)]);
    // A command waits a second longer than this.
    let most = command::ASK_WAIT - asked;
    let answered = client.ask("GET", "/v1/installation", b"", most);
    assert!(answered.is_ok(), "no daemon is found: {:?}", answered.err());
    assert!(closed(), "nobody can ask for the values");
    drop(hangs);
    assert!(comes(|| !closed()), "the store answers again");
    stop_serving(stop, &served);
}

/// A secret that was found in what had passed is named by each daemon that starts, until the log says that it was rotated. It
/// stands beside what is said of a closed sanitizer, and alone where that is open.
#[test]
fn a_secret_to_rotate_is_named_after_each_start_until_it_is_rotated() {
    const HANDLE: &str = "vault:acme/till";
    let shop = Shop::new("shut-rotate");
    let holds = EventId::new(begins(), [3; hive_core::id::RANDOM_BYTES]);
    let secret = json!({ "kind": "handle", "handle": HANDLE });
    let passed = json!({ "door": { "kind": "stored" }, "secret": secret, "event": holds });
    shop.logs(1, "passed", &passed);
    shop.passes(10);
    for _ in 0..2 {
        let daemon = shop.starts();
        let state = shop.state(&daemon).expect("a secret waits");
        assert_eq!(state.closed, None);
        let rotate = state.rotate.expect("a secret waits");
        let first = SecretToRotate {
            handle: HANDLE.to_owned().try_into().expect("a handle"),
            event: Some(holds),
        };
        assert_eq!((rotate.count, rotate.first), (1, vec![first]));
        shop.turns(false);
        let both = shop.state(&daemon).expect("the vault is away, too");
        assert!(both.closed.is_some() && both.rotate.is_some(), "{both:?}");
        shop.turns(true);
        stop(daemon).expect("the daemon stops");
    }
    shop.logs(
        20,
        "rotated",
        &json!({ "handle": HANDLE, "guard": Guard::Guarded }),
    );
    let daemon = shop.starts();
    assert_eq!(shop.state(&daemon), None);
    stop(daemon).expect("the daemon stops");
}

/// The value of a secret that was removed is still found, and no command rotates it. A daemon that starts does not name it
/// either, until the vault holds the secret again.
#[test]
fn a_secret_that_was_removed_is_named_after_no_start_until_it_is_stored_again() {
    let shop = Shop::new("shut-removed");
    let secret = json!({ "kind": "handle", "handle": HANDLE });
    let passed = json!({ "door": { "kind": "stored" }, "secret": secret, "event": null });
    let named = || {
        let daemon = shop.starts();
        let state = shop.state(&daemon);
        stop(daemon).expect("the daemon stops");
        state
            .and_then(|state| state.rotate)
            .map(|rotate| rotate.count)
    };
    shop.logs(1, "passed", &passed);
    assert_eq!(named(), Some(1), "the premise");
    shop.logs(2, "removed", &json!({ "handle": HANDLE }));
    shop.logs(3, "passed", &passed);
    assert_eq!(named(), None);
    let every = json!({ "kind": "every" });
    let stored = json!({
        "handle": HANDLE, "backend": "system", "delivery": "helper", "guard": Guard::Guarded,
        "scope": { "projects": every, "roles": every, "nodes": every },
    });
    shop.logs(4, "stored", &stored);
    assert_eq!(
        named(),
        None,
        "what was found before was the value from before"
    );
    shop.logs(5, "passed", &passed);
    assert_eq!(named(), Some(1));
}

/// What a whole daemon wrote while its vault was away is searched once that is back, without a question of anybody, also
/// by a daemon that started meanwhile. The installation names the secret then, and the log holds the end of the search. A
/// later start searches nothing again.
#[test]
fn what_was_written_while_the_vault_was_away_is_searched_once_it_is_back() {
    let shop = Shop::new("shut-searched");
    let bounds = Bounds {
        search: TICK,
        ..Bounds::DAEMON
    };
    let folder = shop.home.folder().join("shop");
    std::fs::create_dir(&folder).expect("the folder of the sessions");
    let hook = |session: &str, model: &str| {
        let hook = json!({
            "hook_event_name": "SessionStart", "session_id": session, "source": "startup",
            "cwd": folder, "model": model,
        });
        hook.to_string()
    };
    let serves = || {
        // Each draws its ids by the time, as the random part of all is the same here.
        shop.passes(1);
        let started = shop.starts();
        let hub = Arc::clone(&started.hub);
        let (stop, served) = serving_within(started, bounds);
        let client = Client::find(shop.home.folder()).expect("the client finds the daemon");
        (hub, client, stop, served)
    };
    let told = |client: &Client| {
        let answered = client.ask("GET", "/v1/installation", b"", WAIT);
        let answered = answered.expect("the daemon answers");
        let said: Installation = serde_json::from_slice(&answered.body).expect("the installation");
        said.sanitizer
    };
    shop.turns(false);
    let model = format!("m-{VALUE}");
    for (session, model) in [("s1", model.as_str()), ("s2", "m-1")] {
        let (hub, client, stop, served) = serves();
        let hook = hook(session, model);
        let answered = client.ask("POST", "/hooks/claude-code", hook.as_bytes(), WAIT);
        assert_eq!(answered.expect("the daemon answers").status, 200);
        let state = told(&client).expect("the vault is away");
        assert!(
            state.closed.is_some() && state.rotate.is_none(),
            "{state:?}"
        );
        drop(hub);
        stop_serving(stop, &served);
    }
    assert_eq!(shop.kinds("secret.passed").len(), 2, "each daemon says it");

    let (hub, client, stop, served) = serves();
    shop.turns(true);
    let is_named = comes(|| told(&client).is_some_and(|state| state.rotate.is_some()));
    assert!(is_named, "the search found nothing");
    let state = told(&client).expect("a secret waits");
    assert_eq!(state.closed, None);
    let rotate = state.rotate.expect("a secret waits");
    assert_eq!((rotate.count, rotate.first[0].handle.as_str()), (1, HANDLE));
    let is_open = || {
        let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub.search().is_some()
    };
    assert!(!is_open(), "it is searched");
    drop(hub);
    stop_serving(stop, &served);

    let holds = shop.kinds("run.started").len() + shop.kinds("session.started").len();
    assert!(holds >= 2, "both sessions are in the log");
    let written = |kind: &str| {
        let events = shop.kinds(kind);
        events
            .into_iter()
            .map(|event| event["data"].clone())
            .collect::<Vec<_>>()
    };
    let passed = written("secret.passed");
    assert_eq!(passed.len(), 3, "{passed:?}");
    assert_eq!(passed[2]["event"], json!(rotate.first[0].event));
    let ended = written("secret.searched");
    assert_eq!(ended.len(), 2, "{ended:?}");
    assert_eq!(
        [&ended[0]["found"], &ended[1]["found"]],
        [1, 0],
        "{ended:?}"
    );

    let (hub, client, stop, served) = serves();
    assert!(told(&client).is_some_and(|state| state.rotate.is_some()));
    assert!(
        hub.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .search()
            .is_none()
    );
    drop(hub);
    stop_serving(stop, &served);
    assert_eq!(written("secret.passed"), passed);
    assert_eq!(written("secret.searched"), ended);
}
