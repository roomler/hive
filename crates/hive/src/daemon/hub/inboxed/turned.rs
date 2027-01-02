//! Whose a turn of the setting steer is (`steered.rs`, How it is turned), as the hub judges it of what
//! the system says of the connection.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::AtomicU8;

use hive_adapter::HarnessVersion;
use hive_api::contract::door::Asked;
use hive_api::contract::error::ErrorCode;
use hive_api::contract::resource::Resource;
use hive_api::server::{Answer, Asking};
use hive_core::clock::Draw;
use hive_core::event::session::{Ended, Resumed};
use hive_core::spine::EndCause;
use hive_store::contract::{MemoryStore, Reader, Store as _, StoreId};
use hive_store::log::follow::Followers;
use serde_json::json;

use super::super::Waiting;
use super::super::testing::{Cutting, DROPPED, NOT_COMMITTED};
use super::served::get;
use super::*;
use crate::daemon::harness::Around;
use crate::daemon::holder::{Untold, Whose};
use crate::daemon::keep::{Busy, Keeper};
use crate::daemon::parts::Serve;
use crate::daemon::paths::{STEER, STEER_OFF, STEER_ON};
use crate::daemon::ruled::Launches;
use crate::daemon::served::{Command, Decided, Deciding, Reply, Serving};
use crate::daemon::steered::Withdrawn;

/// The refusal of `POST path` from a sender that is `whose`.
fn refused(hubbed: &Hubbed, path: &str, whose: Whose) -> Option<(u16, String)> {
    let host = format!("127.0.0.1:{}", super::super::testing::PORT);
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.token.as_str()),
    ];
    let asked = Asked {
        method: "POST",
        path,
        headers: &headers,
    };
    let answer = hubbed.hub.not_the_persons(&asked, b"", whose)?;
    let words = String::from_utf8_lossy(&answer.body).into_owned();
    Some((answer.status, words))
}

/// The hub asks whose a turn is before anything else, with the setting on and off, and for the token
/// alone. To ask how it stands is anybody's who holds the token.
#[test]
fn the_hub_asks_whose_a_turn_is_with_the_setting_on_and_off() {
    for on in [false, true] {
        let (hubbed, _) = hubbed(on, None);
        let host = format!("127.0.0.1:{}", super::super::testing::PORT);
        for (path, method, token, asks) in [
            (STEER_ON, "POST", &hubbed.token, true),
            (STEER_OFF, "POST", &hubbed.token, true),
            (STEER_ON, "POST", &hubbed.page, false),
            (STEER, "GET", &hubbed.token, false),
        ] {
            let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
            let asked = Asked {
                method,
                path,
                headers: &headers,
            };
            let asked = hubbed.hub.asks_whose(&asked, b"").is_some();
            assert_eq!(asked, asks, "{method} {path}, steer {on}");
        }
    }
}

/// Neither on nor off is taken from a process of a session, or from a sender that the system does not
/// name, whatever the setting says now.
#[test]
fn no_process_of_a_session_turns_steer() {
    for on in [false, true] {
        let (mut hubbed, _) = hubbed(on, None);
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        hubbed.hub.watch_with(harness as Arc<dyn Processes>);
        let start = r#","source":"startup""#;
        post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, Some("41"));
        let started = of_kind(&hubbed, "session.started");
        let session = started[0]["session"].as_str().expect("the session");
        let session: SessionId = session.parse().expect("an id");
        for path in [STEER_ON, STEER_OFF] {
            let of_it = refused(&hubbed, path, Whose::Session(session, 41));
            let (status, words) = of_it.expect("a session is refused");
            assert_eq!(status, 422, "{path}, steer {on}: {words}");
            let named = format!("the process 41, which runs the session {session}");
            assert!(words.contains(&named), "{path}, steer {on}: {words}");
            let no_process = "names no process";
            for (why, says) in [
                (Untold::Gone, no_process),
                (Untold::Ended, no_process),
                (Untold::Refused, no_process),
                (Untold::Unanswered, no_process),
                (Untold::Bare, "sent the turn of steer says what started it"),
            ] {
                let (status, words) =
                    refused(&hubbed, path, Whose::Untold(why)).expect("nobody is refused");
                assert_eq!(status, 422, "{path}, {why:?}: {words}");
                assert!(words.contains(says), "{path}, {why:?}: {words}");
            }
            assert_eq!(refused(&hubbed, path, Whose::NoSession), None, "{path}");
        }
    }
}

/// Any live session may be the one that asks, so steer is not turned on while the process of one is
/// not known. It is turned off all the same: that takes a right away.
#[test]
fn steer_is_turned_off_and_not_on_while_the_process_of_a_live_session_is_not_known() {
    let (mut hubbed, _) = hubbed(false, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, Some("41"));
    assert_eq!(refused(&hubbed, STEER_ON, Whose::NoSession), None);

    post_of("s2", &mut hubbed, 30, 4, "SessionStart", start, None);
    let started = of_kind(&hubbed, "session.started");
    let second = &started[1]["session"];
    let second = second.as_str().expect("the second session");
    let (status, words) = refused(&hubbed, STEER_ON, Whose::NoSession).expect("a refusal");
    assert_eq!(status, 422, "{words}");
    let named = format!("does not know which process runs the session {second}");
    assert!(words.contains(&named), "{words}");
    assert_eq!(refused(&hubbed, STEER_OFF, Whose::NoSession), None, "off");

    post_of("s3", &mut hubbed, 35, 6, "SessionStart", start, None);
    let started = of_kind(&hubbed, "session.started");
    let third = started[2]["session"].as_str().expect("the third session");
    let (_, words) = refused(&hubbed, STEER_ON, Whose::NoSession).expect("a refusal");
    for named in [
        second,
        third,
        "2 sessions, ",
        "by its next hook: use it once",
        "and then turn steer on again",
        "within about two minutes",
    ] {
        assert!(words.contains(named), "{named}: {words}");
    }
    let first = started[0]["session"].as_str().expect("the first session");
    assert!(!words.contains(first), "its process is known: {words}");
    post_of(
        "s3",
        &mut hubbed,
        38,
        7,
        "SessionEnd",
        r#","reason":"other""#,
        None,
    );

    let end = r#","reason":"other""#;
    post_of("s2", &mut hubbed, 40, 5, "SessionEnd", end, None);
    assert_eq!(
        refused(&hubbed, STEER_ON, Whose::NoSession),
        None,
        "it ended"
    );
}

/// To ask whether steer could be turned on is judged as the turn itself, in the same words, and turns nothing. So the person
/// reads what is in the way before they are asked for a yes.
#[test]
fn whether_steer_could_be_turned_on_is_said_without_a_turn() {
    let (mut hubbed, _) = hubbed(false, None);
    let home = Home::new("steer-look").expect("a home of the test");
    hubbed.hub.home = Some(home.folder().to_owned());
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let looks = |hubbed: &Hubbed, whose| {
        let host = format!("127.0.0.1:{}", super::super::testing::PORT);
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", hubbed.token.as_str()),
        ];
        let asked = Asked {
            method: "GET",
            path: STEER_ON,
            headers: &headers,
        };
        assert!(hubbed.hub.asks_whose(&asked, b"").is_some());
        let answer = hubbed.hub.not_the_persons(&asked, b"", whose)?;
        let words = String::from_utf8_lossy(&answer.body).into_owned();
        Some((answer.status, words))
    };
    assert_eq!(
        looks(&hubbed, Whose::NoSession),
        None,
        "nothing is in the way"
    );
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, None);
    for whose in [Whose::NoSession, Whose::Untold(Untold::Gone)] {
        let said = looks(&hubbed, whose).expect("a refusal");
        assert_eq!(Some(said), refused(&hubbed, STEER_ON, whose), "{whose:?}");
    }
    let token = hubbed.token.clone();
    let answer = hubbed.ask("GET", STEER_ON, &token, &[], b"");
    let said: Value = serde_json::from_slice(&answer.body).expect("how steer stands");
    assert_eq!((answer.status, &said["next"]), (200, &json!(false)));
    assert!(of_kind(&hubbed, "steer.switched").is_empty());
    for (method, path) in [("GET", STEER_OFF), ("PUT", STEER_ON), ("POST", STEER)] {
        let answer = hubbed.ask(method, path, &token, &[], b"");
        assert_eq!(answer.status, 405, "{method} {path}");
    }
}

/// A sender that shows nothing of what started it may be that of a session with more rights.
#[test]
fn a_turn_that_may_come_from_a_session_with_more_rights_is_refused() {
    let (mut hubbed, _) = hubbed(false, None);
    let harness = Arc::new(WithMoreRights(Harness(AtomicBool::new(false))));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, Some("41"));
    for path in [STEER_ON, STEER_OFF] {
        let unread = Whose::Unplaced(Untold::Gone, Around::Unread);
        let (status, words) = refused(&hubbed, path, unread).expect("a refusal");
        assert_eq!(status, 422, "{path}: {words}");
        assert!(
            words.contains("the process 41 with more rights"),
            "{path}: {words}"
        );
        let silent = Whose::Unplaced(Untold::Gone, Around::Silent);
        assert_eq!(refused(&hubbed, path, silent), None, "{path}");
    }
}

/// Launches that hold these sessions, or do not say which, and whether the folder is there that keeps them.
struct Holds(Option<BTreeSet<SessionId>>, bool);

impl Launches for Holds {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        self.0.clone()
    }

    fn are_kept(&self) -> bool {
        self.1
    }
}

/// The sessions that the answer about steer names.
fn named(hubbed: &mut Hubbed) -> Value {
    let (status, said) = get(hubbed, STEER);
    assert_eq!(status, 200, "{said}");
    said["launched"].clone()
}

/// Has the hub know launches that hold `held`.
fn holding(hubbed: &mut Hubbed, held: Option<&[&Value]>) {
    let held = held.map(|held| {
        (held.iter())
            .map(|id| serde_json::from_value((*id).clone()).expect("a session"))
            .collect()
    });
    hubbed.hub.launched_by(Arc::new(Holds(held, true)));
}

/// Has the hub know launches that hold nothing and whose folder is away, and gives whether it says that it knows them.
fn known_without_a_folder(hubbed: &mut Hubbed) -> Value {
    let none = Holds(Some(BTreeSet::new()), false);
    hubbed.hub.launched_by(Arc::new(none));
    get(hubbed, STEER).1["launched_known"].clone()
}

/// The text of an event of Hive that says `data` where `place`, another event, stands.
fn said_of(place: &Value, at: Timestamp, seed: u8, data: Data) -> String {
    let of = |id: &str| place[id].clone();
    let event = Event::new(EventFields {
        id: EventId::new(at, [seed; RANDOM_BYTES]),
        at,
        node: serde_json::from_value(of("node")).expect("a node"),
        source: Source::Hive,
        run: serde_json::from_value(of("run")).expect("a run"),
        agent: serde_json::from_value(of("agent")).expect("an agent"),
        session: serde_json::from_value(of("session")).expect("a session"),
        turn: None,
        actor: None,
        data,
    });
    serde_json::to_string(&event.expect("an event")).expect("a text")
}

/// A session is named from the record of its launch on, though no harness said that it started: one that hangs as it
/// starts never says so. An end takes it out, as the one of a launch that did not begin.
#[test]
fn how_steer_stands_names_a_launched_session_that_did_not_start_yet() {
    let (mut hubbed, clock) = hubbed(false, None);
    let home = Home::new("steer-starting").expect("a home");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    post_of(
        "s1",
        &mut hubbed,
        0,
        1,
        "SessionStart",
        r#","source":"startup""#,
        None,
    );
    let mut place = of_kind(&hubbed, "session.started").remove(0);
    let starting = SessionId::new(clock.now(), [7; RANDOM_BYTES]);
    place["session"] = json!(starting);
    let launched = launch_of(&place, clock.now());
    let known = known_without_a_folder(&mut hubbed);
    assert_eq!(
        known,
        json!(true),
        "a home that launched nothing has no folder"
    );
    hubbed.hub.grow(vec![launched]).expect("the log grows");
    let known = known_without_a_folder(&mut hubbed);
    assert_eq!(
        known,
        json!(true),
        "the folder comes after the first launch"
    );
    let starting = json!(starting);
    // Whether the daemon holds it already, does not hold it yet, or does not say.
    for held in [Some(vec![&starting]), Some(Vec::new()), None] {
        holding(&mut hubbed, held.as_deref());
        assert_eq!(named(&mut hubbed), json!([starting]), "{held:?}");
    }
    let happens = |hubbed: &mut Hubbed, session: &Value, seed, data: Data| {
        let mut place = place.clone();
        place["session"] = session.clone();
        hubbed
            .hub
            .grow(vec![said_of(&place, clock.now(), seed, data)])
            .expect("the log grows");
    };
    // One of which the log holds no start either, and that Hive did not launch.
    let resumed = Resumed {
        rotation: None,
        placement: None,
    };
    let another = json!(SessionId::new(clock.now(), [6; RANDOM_BYTES]));
    happens(&mut hubbed, &another, 8, Data::SessionResumed(resumed));
    assert_eq!(
        named(&mut hubbed),
        json!([starting]),
        "the other is none of Hive's"
    );
    let lost = Ended {
        cause: EndCause::Lost {},
        harness_id: None,
    };
    happens(&mut hubbed, &starting, 10, Data::SessionEnded(lost));
    for held in [Some(&[][..]), None] {
        holding(&mut hubbed, held);
        assert_eq!(named(&mut hubbed), json!([]), "it did not begin");
    }
}

/// What the daemon holds is named, also with a stop that is recorded and not done yet. What it does not hold is named
/// as long as the log holds no end of it, since nobody saw it end. One that ended and goes on again was taken up by
/// hand, and is not named: no command reaches that one.
#[test]
fn how_steer_stands_names_what_the_daemon_holds() {
    let (mut hubbed, clock) = hubbed(false, None);
    let home = Home::new("steer-held").expect("a home");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, None);
    let started = of_kind(&hubbed, "session.started").remove(0);
    let launched = launch_of(&started, clock.now());
    hubbed.hub.grow(vec![launched]).expect("the log grows");
    let session = started["session"].clone();
    let (none, all) = (json!([]), json!([session]));
    let stands = |hubbed: &mut Hubbed, held: Option<&[&Value]>, names: &Value, what: &str| {
        holding(hubbed, held);
        assert_eq!(named(hubbed), *names, "{what}");
        let (_, said) = get(hubbed, STEER);
        assert_eq!(said["launched_known"], json!(held.is_some()), "{what}");
    };
    stands(&mut hubbed, Some(&[&session]), &all, "it runs");
    stands(&mut hubbed, Some(&[]), &all, "nobody saw it end");
    let end = r#","reason":"other""#;
    post_of("s1", &mut hubbed, 40, 2, "SessionEnd", end, None);
    stands(
        &mut hubbed,
        Some(&[&session]),
        &all,
        "its stop is under way",
    );
    stands(&mut hubbed, Some(&[]), &none, "it ended");
    // Whether its stop was carried out stood in the folder that is away.
    let known = known_without_a_folder(&mut hubbed);
    assert_eq!(known, json!(false), "one started, so there was a folder");
    let again = r#","source":"resume""#;
    post_of("s1", &mut hubbed, 50, 3, "SessionStart", again, None);
    stands(&mut hubbed, Some(&[]), &none, "taken up by hand");
    stands(&mut hubbed, None, &all, "nobody says what is held");
}

/// Launches that hold nothing, and that let the log go on to its end as they are asked, as it does where a session is
/// stopped between the two looks: from then on it holds no session.
struct GoesOn(Arc<Mutex<Followers>>);

impl Launches for GoesOn {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        let mut followers = self.0.try_lock().expect("nobody holds the projections");
        let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
        let empty = MemoryStore::new(StoreId::new(Draw::given(at, [7; RANDOM_BYTES])));
        (followers.rebuild(&empty.reader())).expect("an empty log reads");
        Some(BTreeSet::new())
    }
}

/// The log is read before the daemon is asked what it holds, so a launch that goes on between the two is in one of
/// them, and the daemon is asked while nobody holds the projections, for which every other answer waits.
#[test]
fn the_log_is_read_before_the_daemon_is_asked_what_it_holds() {
    let (mut hubbed, clock) = hubbed(false, None);
    let home = Home::new("steer-order").expect("a home");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    post_of(
        "s1",
        &mut hubbed,
        0,
        1,
        "SessionStart",
        r#","source":"startup""#,
        None,
    );
    let started = of_kind(&hubbed, "session.started").remove(0);
    let launched = launch_of(&started, clock.now());
    hubbed.hub.grow(vec![launched]).expect("the log grows");
    let followers = Arc::clone(&hubbed.hub.followers);
    hubbed.hub.launched_by(Arc::new(GoesOn(followers)));
    assert_eq!(named(&mut hubbed), json!([started["session"]]));
}

/// Where the daemon does not say what it holds, how steer stands names the sessions that Hive launched and that have
/// no end, and no other: while it is off nothing that is said through Hive reaches those.
#[test]
fn how_steer_stands_names_the_launched_sessions_that_have_no_end() {
    let (mut hubbed, clock) = hubbed(false, None);
    let home = Home::new("steer-launched").expect("a home");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, None);
    post_of("s2", &mut hubbed, 30, 2, "SessionStart", start, None);
    let started = of_kind(&hubbed, "session.started");
    let launched = launch_of(&started[1], clock.now());
    hubbed.hub.grow(vec![launched]).expect("the log grows");
    assert_eq!(named(&mut hubbed), json!([started[1]["session"]]));
    let end = r#","reason":"other""#;
    post_of("s2", &mut hubbed, 40, 3, "SessionEnd", end, None);
    assert_eq!(named(&mut hubbed), json!([]), "it ended");
}

/// Off holds in the daemon that takes the turn: a standing rule whose wait ends after it answers
/// nothing.
#[test]
fn after_the_turn_off_no_standing_rule_answers() {
    let (mut hubbed, clock) = hubbed(true, None);
    let home = Home::new("steer-off").expect("a home of the test");
    hubbed.hub.home = Some(home.folder().to_owned());
    let mut rule = after_half_an_hour(Scope::Everywhere);
    rule.project = Some(ProjectId::new(clock.now(), [8; RANDOM_BYTES]));
    hubbed.hub.put_in_force(Arc::new(in_force(vec![rule], &[])));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
    let turn = of_kind(&hubbed, "turn.started").pop().expect("a turn");
    let (text, _) = recommending(&hubbed, &clock, None, None);
    let mut asked: Value = serde_json::from_str(&text).expect("an event reads");
    for id in ["run", "agent", "session", "turn"] {
        asked[id] = turn[id].clone();
    }
    let launch = launch_of(&turn, clock.now());
    (hubbed.hub.grow(vec![launch, asked.to_string()])).expect("the log grows");
    let token = hubbed.token.clone();
    let answer = hubbed.ask("POST", STEER_OFF, &token, &[], b"");
    assert_eq!(answer.status, 200);
    clock.advance(ms(31 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "a rule falls due");
    assert!(of_kind(&hubbed, "needs_you.answered").is_empty());
}

/// The jobs of a [`Queue`].
type Jobs = Vec<Box<dyn FnOnce(&mut MemoryStore) + Send>>;

/// A keeper of a test that holds its jobs until the test runs them, and that takes none while it is full.
/// Once it holds none any more ([`Queue::holds_no_more`]), it runs each as it comes.
#[derive(Clone)]
pub(super) struct Queue {
    store: Arc<Mutex<MemoryStore>>,
    waits: Arc<Mutex<Jobs>>,
    full: Arc<AtomicBool>,
    open: Arc<AtomicBool>,
}

thread_local! {
    /// What the person turns off as a job of the test looks at the log next, so as it runs and before it writes.
    static TURNS: RefCell<Option<Withdrawn>> = const { RefCell::new(None) };
}

impl Queue {
    /// The queue as the keeper of the store of `hubbed`.
    pub(super) fn under(hubbed: &mut Hubbed) -> Self {
        let taken = hubbed.hub.hand_over(|store| {
            let queue = Self {
                store: Arc::new(Mutex::new(store)),
                waits: Arc::default(),
                full: Arc::default(),
                open: Arc::default(),
            };
            Ok((queue.clone(), queue))
        });
        taken.expect("the keeper of the test takes the store")
    }

    /// Runs what waits, in its order.
    pub(super) fn run(&self) {
        let jobs = std::mem::take(&mut *self.waits.lock().expect("the queue"));
        let mut store = self.store.lock().expect("the store");
        for job in jobs {
            job(&mut store);
        }
    }

    /// Runs what waits, and from now on each job as it comes, so that a request which waits for its job in
    /// the thread of the test ends.
    pub(super) fn holds_no_more(&self) {
        self.run();
        self.open.store(true, Ordering::SeqCst);
    }
}

impl Keeper for Queue {
    type Writer = MemoryStore;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        if self.full.load(Ordering::SeqCst) {
            return Err(Busy::Full);
        }
        if self.open.load(Ordering::SeqCst) {
            let result = job(&mut self.store.lock().expect("the store"));
            done(result);
            return Ok(());
        }
        let mut waits = self.waits.lock().expect("the queue");
        waits.push(Box::new(move |store: &mut MemoryStore| done(job(store))));
        Ok(())
    }

    fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
        if let Some(steer) = TURNS.take() {
            steer.says();
        }
        read(&writer.reader());
    }
}

/// A `POST` of the person to `path`, as the command `n` where it is one: its wait, or the answer at once.
pub(super) fn posts(hubbed: &mut Hubbed, path: &str, n: u8) -> Result<Waiting, Answer> {
    posts_what(hubbed, path, n, br#"{"choice":1}"#)
}

/// [`posts`], of the command `what`.
pub(super) fn posts_what(
    hubbed: &mut Hubbed,
    path: &str,
    n: u8,
    what: &[u8],
) -> Result<Waiting, Answer> {
    let host = format!("127.0.0.1:{PORT}");
    let id = format!("019af463-8f9b-7000-8000-0000000000{n:02}");
    let token = hubbed.token.clone();
    let mut headers = vec![("Host", host.as_str()), ("Authorization", token.as_str())];
    let mut body: &[u8] = b"";
    if path.starts_with("/v1/") {
        headers.push(("Hive-Command", id.as_str()));
        body = what;
    }
    let served = hubbed.hub.serve(&Request {
        method: "POST",
        path,
        query: "",
        headers: &headers,
        body,
    });
    match served {
        Served::Waits(waiting) => Ok(waiting),
        Served::Whole(answer) => Err(answer),
        _ => panic!("neither a wait nor an answer at once: {path}"),
    }
}

/// A hub that holds steer on, by a turn in its log, and a [`Queue`] under it, with the path by which an item
/// that waits is answered, and its home.
fn turned_on(name: &str) -> (Hubbed, Queue, String, Home) {
    let (mut hubbed, clock) = hubbed(true, None);
    let home = Home::new(name).expect("a home of the test");
    hubbed.hub.home = Some(home.folder().to_owned());
    let token = hubbed.token.clone();
    assert_eq!(hubbed.ask("POST", STEER_ON, &token, &[], b"").status, 200);
    let (raised, item) = recommending(&hubbed, &clock, None, None);
    (hubbed.hub.grow(launched(raised))).expect("the log grows");
    let queue = Queue::under(&mut hubbed);
    (hubbed, queue, format!("/v1/inbox/{item}/answer"), home)
}

/// A turn off holds before its job runs, and a turn on after it gives nothing back in this daemon: an
/// answer that waited before both is refused.
#[test]
fn a_turn_off_holds_before_its_job_and_past_a_turn_on() {
    let (mut hubbed, queue, answer, _home) = turned_on("steer-off-on");
    let waited = posts(&mut hubbed, &answer, 1).expect("it waits");
    let mut turns = Vec::new();
    for path in [STEER_OFF, STEER_OFF, STEER_ON] {
        turns.push(posts(&mut hubbed, path, 0).expect("a turn waits"));
        assert!(!hubbed.hub.door().steer, "{path}: the door is off at once");
        let late = posts(&mut hubbed, &answer, 2).expect_err("the door refuses it");
        assert_ne!(late.status, 202, "{path}");
    }
    queue.run();
    let said = hubbed.hub.answer_kept(waited.kept_now());
    let words = String::from_utf8_lossy(&said.body).into_owned();
    assert_eq!(said.status, 422, "{words}");
    assert!(words.contains("Steer was turned off"), "{words}");
    for turn in turns {
        assert_eq!(hubbed.hub.answer_kept(turn.kept_now()).status, 200);
    }
    assert!(of_kind(&hubbed, "needs_you.answered").is_empty());
    let turned = of_kind(&hubbed, "steer.switched");
    let turned: Vec<_> = turned.iter().map(|turn| &turn["data"]["on"]).collect();
    assert_eq!(turned, [&json!(true), &json!(false), &json!(true)]);
    assert!(!hubbed.hub.door().steer);
}

/// A turn off for which the queue has no room shuts the door all the same, however often it is asked.
#[test]
fn a_turn_off_that_finds_a_full_queue_shuts_the_door() {
    let (mut hubbed, queue, answer, _home) = turned_on("steer-off-full");
    queue.full.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        let off = posts(&mut hubbed, STEER_OFF, 0).expect_err("it is answered at once");
        assert_eq!(off.status, 503);
        assert!(!hubbed.hub.door().steer);
    }
    queue.full.store(false, Ordering::SeqCst);
    assert!(posts(&mut hubbed, &answer, 1).is_err(), "no answer waits");
    assert_eq!(of_kind(&hubbed, "steer.switched").len(), 1, "the turn on");
}

/// The socket waits for a job apart from the hub. Where the writer drops that of a turn off, as when it
/// stops, the answer over the socket says that the log does not hold the turn.
#[test]
fn a_turn_off_whose_job_is_dropped_says_so_over_the_socket_as_well() {
    let (mut hubbed, queue, _, _home) = turned_on("steer-off-dropped");
    let off = posts(&mut hubbed, STEER_OFF, 0).expect("it waits");
    queue.waits.lock().expect("the queue").clear();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
    let said = hubbed.hub.answer_kept(runtime.block_on(off.kept()));
    let words = String::from_utf8_lossy(&said.body).into_owned();
    assert!(words.contains("the log does not hold the turn"), "{words}");
    assert!(!hubbed.hub.door().steer);
}

/// When the person turns steer off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Turns {
    Never,
    /// While the job waits for the writer.
    Before,
    /// While the job runs, before it writes.
    Within,
}

/// An answer whose job waits for the writer as the person turns steer off is not written, by a standing
/// rule that was read as due and by the person, also where the queue takes no job for the turn. Neither is one
/// whose job runs then and has not written yet, and nothing stays of that job under the id of its command.
#[test]
fn after_a_turn_off_no_job_that_waits_answers_anything() {
    let cases = [Turns::Never, Turns::Before, Turns::Within];
    for (by_a_rule, turns) in cases.iter().flat_map(|one| [(true, *one), (false, *one)]) {
        let (case, off) = (
            format!("by a rule: {by_a_rule}, off: {turns:?}"),
            turns != Turns::Never,
        );
        let (mut hubbed, clock) = hubbed(true, None);
        let home = Home::new("steer-off-waits").expect("a home of the test");
        hubbed.hub.home = Some(home.folder().to_owned());
        let rule = after_half_an_hour(Scope::Everywhere);
        (hubbed.hub).put_in_force(Arc::new(in_force(vec![rule], &[])));
        let (raised, item) = recommending(&hubbed, &clock, None, None);
        (hubbed.hub.grow(launched(raised))).expect("the log grows");
        let queue = Queue::under(&mut hubbed);
        let waiting = if by_a_rule {
            clock.advance(ms(31 * 60_000));
            hubbed.hub.fall_due().expect("the rule is due")
        } else {
            let path = format!("/v1/inbox/{item}/answer");
            posts(&mut hubbed, &path, 1).expect("a command is a job of the writer")
        };
        if turns == Turns::Within {
            TURNS.set(Some(hubbed.hub.withdrawn.clone()));
        }
        if turns == Turns::Before {
            queue.full.store(true, Ordering::SeqCst);
            let token = hubbed.token.clone();
            let answer = hubbed.ask("POST", STEER_OFF, &token, &[], b"");
            let words = String::from_utf8_lossy(&answer.body).into_owned();
            assert_eq!(answer.status, 503, "{case}: {words}");
            let says = "Steer is off in this daemon, and the log does not hold the turn";
            assert!(words.contains(says), "{case}: {words}");
            queue.full.store(false, Ordering::SeqCst);
        }
        queue.run();
        let answered = of_kind(&hubbed, "needs_you.answered").len();
        assert_eq!(answered, usize::from(!off), "{case}");
        assert!(TURNS.take().is_none(), "{case}: the job looked at the log");
        if !by_a_rule {
            let answer = hubbed.hub.answer_kept(waiting.kept_now());
            let words = String::from_utf8_lossy(&answer.body).into_owned();
            assert_eq!(
                answer.status,
                if off { 422 } else { 202 },
                "{case}: {words}"
            );
            assert_eq!(
                words.contains("Steer was turned off"),
                off,
                "{case}: {words}"
            );
        }
    }
}

/// The job of a part that decides is undone by a turn off as that of a command is. One that waits runs nothing, and
/// one that runs is not let to the log, whatever it makes of that.
#[test]
fn a_turn_off_undoes_the_job_of_a_part_that_did_not_act() {
    for turns in [Turns::Never, Turns::Before, Turns::Within] {
        let (mut hubbed, queue, _, _home) = turned_on("steer-off-part");
        let (ran, steer) = (
            Arc::new(AtomicBool::new(false)),
            hubbed.hub.withdrawn.clone(),
        );
        let runs = Arc::clone(&ran);
        let mut another = of_kind(&hubbed, "needs_you.raised").pop().expect("an item");
        another["id"] = json!(EventId::new(Timestamp::MIN, [0x55; RANDOM_BYTES]));
        another["data"]["id"] = json!(NeedsYouId::new(Timestamp::MIN, [0x55; RANDOM_BYTES]));
        let job = move |deciding: &mut dyn Deciding| {
            runs.store(true, Ordering::SeqCst);
            if turns == Turns::Within {
                steer.says();
            }
            let _ = deciding.writer().append(vec![another.to_string()]);
            Ok(Decided::Refused(hive_api::server::json(422, &json!({}))))
        };
        let waiting = hubbed.hub.decide(Box::new(job));
        let waiting = waiting.unwrap_or_else(|_| panic!("the writer takes the job"));
        if turns == Turns::Before {
            posts(&mut hubbed, STEER_OFF, 0).expect("a turn waits");
        }
        queue.run();
        let decided = hubbed.hub.decided(waiting.kept_now());
        let decided = decided.unwrap_or_else(|_| panic!("{turns:?}: the part is answered"));
        let Decided::Refused(answer) = decided else {
            panic!("the job refuses");
        };
        let words = String::from_utf8_lossy(&answer.body).into_owned();
        let is_off = words.contains("Steer was turned off");
        assert_eq!(is_off, turns != Turns::Never, "{turns:?}: {words}");
        let raised = of_kind(&hubbed, "needs_you.raised").len();
        assert_eq!(raised, if is_off { 1 } else { 2 }, "{turns:?}");
        assert_eq!(
            ran.load(Ordering::SeqCst),
            turns != Turns::Before,
            "{turns:?}"
        );
    }
}

/// A turn off that the log does not take holds in the daemon all the same. The answer says that the next
/// start is on again, and so does how steer stands.
#[test]
fn a_turn_off_that_the_log_does_not_take_holds_and_says_so() {
    for cut in [NOT_COMMITTED, DROPPED] {
        let (mut hubbed, _) = hubbed(true, None);
        let home = Home::new("steer-off-cut").expect("a home of the test");
        hubbed.hub.home = Some(home.folder().to_owned());
        let token = hubbed.token.clone();
        let mut asks = |method: &str, path: &str| {
            let answer = hubbed.ask(method, path, &token, &[], b"");
            let said: Value = serde_json::from_slice(&answer.body).expect("a body");
            (answer.status, said)
        };
        assert_eq!(asks("POST", STEER_ON).0, 200);
        hubbed
            .hub
            .hand_over(|store| {
                let store = Arc::new(Mutex::new(store));
                let cut = Arc::new(AtomicU8::new(cut));
                Ok((Cutting { store, cut }, ()))
            })
            .expect("the keeper of the test takes the store");
        let mut asks = |method: &str, path: &str| {
            let answer = hubbed.ask(method, path, &token, &[], b"");
            let said: Value = serde_json::from_slice(&answer.body).expect("a body");
            (answer.status, said)
        };
        let (status, said) = asks("POST", STEER_OFF);
        assert_eq!((status, &said["error"]), (500, &json!("internal")));
        let says = "after a restart of the daemon steer is on again";
        let words = said["message"].as_str().expect("its words");
        assert!(words.contains(says), "{words}");
        let (_, stands) = asks("GET", STEER);
        assert_eq!(
            (&stands["holds"], &stands["next"]),
            (&json!(false), &json!(true))
        );
        let (status, stands) = asks("POST", STEER_OFF);
        assert_eq!(
            (status, &stands["next"], &stands["why"]),
            (200, &json!(false), &json!("off"))
        );
        assert!(!hubbed.hub.door().steer);
    }
}

/// What stands in for the commands of the sessions that Hive launched, and says whether the job of one ran.
struct Prompts(Arc<AtomicBool>);

impl Serve for Prompts {
    fn resources(&self) -> &'static [Resource] {
        &[]
    }

    fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
        let ran = Arc::clone(&self.0);
        let conflict = hive_api::server::refuse(ErrorCode::CommandConflict);
        Reply::Command(Command::new(
            move |_| {
                ran.store(true, Ordering::SeqCst);
                Err(StoreError::new("the command of the test writes nothing"))
            },
            conflict,
        ))
    }
}

/// A prompt whose job waits for the writer as the person turns steer off goes into no session.
#[test]
fn after_a_turn_off_no_prompt_that_waits_goes_into_a_session() {
    for off in [false, true] {
        let (mut hubbed, _) = hubbed(true, None);
        let ran = Arc::new(AtomicBool::new(false));
        (hubbed.hub).steered_by(Box::new(Prompts(Arc::clone(&ran))));
        let queue = hubbed
            .hub
            .hand_over(|store| {
                let queue = Queue {
                    store: Arc::new(Mutex::new(store)),
                    waits: Arc::default(),
                    full: Arc::default(),
                    open: Arc::default(),
                };
                Ok((queue.clone(), queue))
            })
            .expect("the keeper of the test takes the store");
        let session = SessionId::new(Timestamp::MIN, [0x79; RANDOM_BYTES]);
        let served = hubbed.hub.serve(&Request {
            method: "POST",
            path: &format!("/v1/sessions/{session}/prompt"),
            query: "",
            headers: &[
                ("Host", &format!("127.0.0.1:{PORT}")),
                ("Authorization", &hubbed.token),
                ("Hive-Command", "019af463-8f9b-7000-8000-000000000001"),
            ],
            body: br#"{"text":"Go on."}"#,
        });
        let Served::Waits(waiting) = served else {
            panic!("a prompt is a job of the writer");
        };
        if off {
            queue.full.store(true, Ordering::SeqCst);
            let token = hubbed.token.clone();
            let answer = hubbed.ask("POST", STEER_OFF, &token, &[], b"");
            assert!(
                [500, 503].contains(&answer.status),
                "it is off all the same"
            );
        }
        queue.run();
        assert_eq!(ran.load(Ordering::SeqCst), !off, "off: {off}");
        let answer = hubbed.hub.answer_kept(waiting.kept_now());
        assert_eq!(answer.status, if off { 422 } else { 500 }, "off: {off}");
    }
}
