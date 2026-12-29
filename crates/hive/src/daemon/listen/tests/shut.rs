//! What a whole daemon says of a sanitizer that is closed, over a home whose vault keeps its values in its encrypted
//! file (`through.rs`, `Doors::asks`). The vault goes away as a folder does whose file with the id is gone.

use hive_api::contract::views::{Installation, SanitizerClosed};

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

    /// What the daemon says of its sanitizer to one who asks over the socket.
    fn told(&self, started: &Started) -> Option<SanitizerClosed> {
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
        said.sanitizer.map(|state| {
            assert_eq!(state.rotate, None);
            state.closed.expect("nothing else is said yet")
        })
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
