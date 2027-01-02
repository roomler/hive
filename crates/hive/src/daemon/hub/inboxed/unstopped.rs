//! A stop of the person that was not carried out, in the hub (`inbox/unstopped.rs`): the session goes on for all that
//! reads the log, the person has one item about it at the run, both go with the end, and a session that the log calls
//! ended is held by its rules and asks the person all the while.

use hive_core::event::session::Ended;
use hive_core::id::PersonId;
use hive_core::spine::EndCause;
use serde_json::json;

use super::served::{get, send};
use super::*;
use crate::daemon::inbox::unstopped::{Harness as Found, NotStopped};

/// A hub over a launched session that ran a turn and that the person stopped a second ago.
struct Case {
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    /// The launch of the session, whose envelope names its place.
    launch: Value,
    /// The ends so far.
    ends: u16,
    /// The brief of the launch, where the part names it.
    brief: Option<BodyRef>,
}

impl Case {
    /// The case with the setting steer as `on`.
    fn new(on: bool) -> Self {
        let mut case = Self::not_stopped(on);
        case.ends(true, 0);
        case
    }

    /// The same before the person stops the session.
    fn not_stopped(on: bool) -> Self {
        Self::guarded(on, Arc::new(Clean))
    }

    /// The same, where `sanitizer` says what the store may hold.
    fn guarded(on: bool, sanitizer: Arc<dyn Sanitizer>) -> Self {
        let adapter = Arc::new(ClaudeCode::observing());
        let (mut hubbed, clock) = hubbed_of(adapter, on, Some(sanitizer));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
        let started = of_kind(&hubbed, "session.started").remove(0);
        let launch = launch_of(&started, clock.now());
        hubbed
            .hub
            .grow(vec![launch.clone()])
            .expect("the log grows");
        clock.advance(ms(1_000));
        let launch = serde_json::from_str(&launch).expect("an event");
        Self {
            hubbed,
            clock,
            launch,
            ends: 0,
            brief: None,
        }
    }

    /// The event of an end of the session, `ahead` of the clock: a stop of the person, or the end that Hive writes for
    /// a process that it lost.
    fn ends(&mut self, by_a_stop: bool, ahead: u64) -> EventId {
        let (id, text) = self.end_of(by_a_stop, ahead);
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
        id
    }

    /// The text of that event, with its id.
    fn end_of(&mut self, by_a_stop: bool, ahead: u64) -> (EventId, String) {
        self.ends += 1;
        let at = self.clock.now().checked_add(ms(ahead)).expect("a time");
        let mut random = [100; RANDOM_BYTES];
        random[RANDOM_BYTES - 2..].copy_from_slice(&self.ends.to_be_bytes());
        let id = EventId::new(at, random);
        let person = PersonId::new(at, [90; RANDOM_BYTES]);
        let end = Event::new(EventFields {
            id,
            at,
            node: self.hubbed.hub.installation.node,
            source: Source::Hive,
            run: self.place("run"),
            agent: self.place("agent"),
            session: self.place("session"),
            turn: None,
            actor: by_a_stop.then_some(Actor::Person { person }),
            data: Data::SessionEnded(Ended {
                cause: if by_a_stop {
                    EndCause::Stopped {}
                } else {
                    EndCause::Lost {}
                },
                harness_id: None,
            }),
        });
        let text = serde_json::to_string(&end.expect("an event")).expect("a text");
        (id, text)
    }

    /// The end of the session for the next one of its agent, which the person asked for or a rule did.
    fn rotated(&mut self, by_a_person: bool) -> EventId {
        let (id, text) = self.end_of(by_a_person, 0);
        let mut end: Value = serde_json::from_str(&text).expect("an event");
        end["data"]["cause"] = json!({"kind": "rotated"});
        if !by_a_person {
            let rule = Actor::Rule {
                rule: "rotation".parse().expect("the name of a rule"),
                project: None,
            };
            end["actor"] = serde_json::to_value(rule).expect("an actor");
        }
        self.hubbed
            .hub
            .grow(vec![end.to_string()])
            .expect("the log grows");
        id
    }

    /// What the envelope of the launch names as `what`.
    fn place<T: serde::de::DeserializeOwned>(&self, what: &str) -> T {
        serde_json::from_value(self.launch[what].clone()).expect("a place")
    }

    /// The last stop.
    fn stop(&self) -> EventId {
        let ends = of_kind(&self.hubbed, "session.ended");
        let mut stops = ends
            .iter()
            .filter(|end| end["data"]["cause"]["kind"] == "stopped");
        let stop = stops.next_back().expect("a stop");
        serde_json::from_value(stop["id"].clone()).expect("an id")
    }

    /// The part says that `stop` was not carried out, and what it `found`, which holds in the job as `still`.
    fn told_of(&mut self, stop: EventId, found: Found, still: bool) {
        let told = NotStopped {
            session: self.place("session"),
            run: self.place("run"),
            agent: self.place("agent"),
            stop,
            harness: found,
        };
        let waiting = self.hubbed.hub.not_stopped(told, Box::new(move || still));
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }

    /// The same of the last stop, and of something that holds.
    fn told(&mut self, found: Found) {
        self.told_of(self.stop(), found, true);
    }

    /// The part says that what `cause` recorded settled each stop of the session.
    fn over(&mut self, cause: EventId) {
        let of = (self.place("session"), self.place("agent"));
        let waiting = self.hubbed.hub.stop_over(of, cause);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }

    /// The daemon starts again a minute later, over the log as it is.
    fn restarts(&mut self) {
        use hive_store::contract::Writer as _;
        self.clock.advance(ms(60_000));
        let (moved, texts) = (Arc::clone(&self.clock), self.hubbed.texts());
        let node = self.hubbed.hub.installation.node;
        self.hubbed = hub_with(11, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = moved;
            parts.installation.node = node;
            parts.store.append(texts).expect("the store takes the log");
            parts.door.steer = true;
            let given = Given {
                token: Some(token),
                sanitizer: Some(Arc::new(Clean)),
                ..Given::default()
            };
            Hub::with(parts, given)
        });
    }

    /// The state of the session and its end, as the API gives them.
    fn state(&mut self) -> (Value, Value) {
        let session: SessionId = self.place("session");
        let (status, body) = get(&mut self.hubbed, &format!("/v1/sessions/{session}"));
        assert_eq!(status, 200, "{body}");
        (
            body["item"]["state"].clone(),
            body["item"]["session"]["end"].clone(),
        )
    }

    /// How many events of `kind` the log holds.
    fn count(&self, kind: &str) -> usize {
        of_kind(&self.hubbed, kind).len()
    }

    /// The items that wait, as the API lists them.
    fn items(&mut self) -> Vec<Value> {
        let (status, body) = get(&mut self.hubbed, "/v1/inbox");
        assert_eq!(status, 200, "{body}");
        body["items"].as_array().expect("items").clone()
    }

    /// The words of the one item that waits.
    fn words(&mut self) -> String {
        let items = self.items();
        assert_eq!(items.len(), 1, "{items:?}");
        asked_of(&items[0])
    }

    /// How many resumes, items and withdrawals the log holds.
    fn written(&self) -> [usize; 3] {
        ["session.resumed", "needs_you.raised", "needs_you.withdrawn"].map(|kind| self.count(kind))
    }
}

/// The command of this system that ends `process`.
fn by_hand(process: u32) -> String {
    if cfg!(windows) {
        format!("taskkill -F -T -PID {process}")
    } else {
        format!("kill -s KILL -- -{process}")
    }
}

/// The words of the question of `item`.
fn asked_of(item: &Value) -> String {
    item["said"]["question"]["text"]
        .as_str()
        .expect("a question")
        .to_owned()
}

/// A session whose harness runs after its stop is no ended one: the end is taken back by an event that names nobody, and
/// the person has one item, however often the part says it and the daemon starts again. The session waits for nobody.
#[test]
fn a_session_that_a_stop_did_not_end_goes_on_and_the_person_has_one_item_about_it() {
    let mut case = Case::new(true);
    assert_eq!(case.state().0, "ended");
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    let resumed = of_kind(&case.hubbed, "session.resumed");
    assert_eq!(resumed.len(), 1, "{resumed:?}");
    assert_eq!(
        (
            &resumed[0]["source"],
            &resumed[0]["actor"],
            &resumed[0]["turn"]
        ),
        (&json!("hive"), &Value::Null, &Value::Null)
    );
    assert_eq!(case.state(), (json!("idle"), Value::Null));
    let words = case.words();
    let session: SessionId = case.place("session");
    for part in ["still runs, as the process 4321", &session.to_string()] {
        assert!(words.contains(part), "{part}: {words}");
    }
    let raised = of_kind(&case.hubbed, "needs_you.raised").remove(0);
    assert_eq!(
        (&raised["run"], &raised["agent"], &raised["session"]),
        (&case.launch["run"], &Value::Null, &Value::Null)
    );
    assert_eq!(raised["data"]["kind"], json!({"kind": "question"}));
    assert_eq!(raised["data"]["recommended"], Value::Null);
    for again in ["at once", "after a start"] {
        if again == "after a start" {
            case.restarts();
            assert_eq!(case.state(), (json!("idle"), Value::Null));
        }
        case.told(Found::Runs(4321));
        assert_eq!(case.written(), [1, 1, 0], "{again}");
    }
    assert!(
        case.hubbed.hub.fall_due().is_none(),
        "nothing takes it away"
    );
}

/// The session before the next one of its agent is ended by a command of Hive as well. Where that was not carried out, the
/// end is taken back and the person has one item, which says who had the agent rotated, and no other word of a stop.
#[test]
fn a_session_that_a_rotation_did_not_end_goes_on_and_the_person_has_one_item_about_it() {
    for (by_a_person, who) in [
        (true, "You had the session"),
        (false, "A rule had the session"),
    ] {
        let mut case = Case::not_stopped(true);
        let end = case.rotated(by_a_person);
        assert_eq!(case.state().0, "ended");
        case.clock.advance(ms(20_000));
        for _ in 0..2 {
            case.told_of(end, Found::Runs(4321), true);
            assert_eq!(case.state(), (json!("idle"), Value::Null), "{who}");
            assert_eq!(case.written(), [1, 1, 0], "{who}");
        }
        let words = case.words();
        for part in [who, "as the process 4321", "No new session begins."] {
            assert!(words.contains(part), "{part}: {words}");
        }
        case.restarts();
        case.told_of(end, Found::Unknown(None), true);
        assert!(case.words().starts_with(who), "{}", case.words());
        case.over(end);
        assert_eq!(case.items(), Vec::<Value>::new());
    }
}

/// A rotation that was given up and that ended its session all the same is told once, in place of the item that said that
/// the session goes on. The end that stands stays: it is that of the rotation, and no stop of the person.
#[test]
fn a_rotation_that_came_too_late_is_told_once() {
    for (by_a_person, who) in [
        (true, "You had the session"),
        (false, "A rule had the session"),
    ] {
        for is_told in [true, false] {
            let mut case = Case::not_stopped(true);
            let given_up = case.rotated(by_a_person);
            case.clock.advance(ms(20_000));
            if is_told {
                case.told_of(given_up, Found::Runs(4321), true);
                // Nobody writes that it came late while the session goes on.
                case.told_of(given_up, Found::EndedLate, true);
                assert_eq!(case.written(), [1, 1, 0], "{who}");
                case.clock.advance(ms(5_000));
                case.rotated(by_a_person);
            }
            for restarts in [false, true] {
                if restarts {
                    case.restarts();
                }
                case.told_of(given_up, Found::EndedLate, true);
                let told = usize::from(is_told);
                assert_eq!(case.written(), [told, 1 + told, told], "{who}, {restarts}");
                let end = &case.state().1;
                assert_eq!(end["cause"], json!({"kind": "rotated"}), "{who}");
                let end = of_kind(&case.hubbed, "session.ended").pop();
                for taken in of_kind(&case.hubbed, "needs_you.withdrawn") {
                    let end = end.as_ref().expect("the end");
                    assert_eq!(taken["data"]["cause"], end["id"], "what the end took away");
                }
                if restarts {
                    // The words are in the store of the daemon before.
                    assert_eq!(case.items().len(), 1, "{who}");
                    continue;
                }
                let words = case.words();
                for part in [who, "ended after that all the same", "No new session began"] {
                    assert!(words.contains(part), "{part}: {words}");
                }
            }
        }
    }
}

/// A stop of the person after a rotation is theirs: nothing is written of the rotation from then on, so the end of that
/// stop is not taken back for it.
#[test]
fn nothing_is_told_of_a_rotation_once_the_person_stopped_the_session() {
    let mut case = Case::not_stopped(true);
    let given_up = case.rotated(true);
    case.clock.advance(ms(20_000));
    case.told_of(given_up, Found::Runs(4321), true);
    case.clock.advance(ms(5_000));
    case.ends(true, 0);
    for found in [
        Found::Runs(4321),
        Found::Unknown(Some(4321)),
        Found::EndedLate,
    ] {
        case.told_of(given_up, found, true);
        assert_eq!(case.written(), [1, 1, 0], "{found:?}");
        let end = &case.state().1;
        assert_eq!(end["cause"], json!({"kind": "stopped"}), "{found:?}");
    }
    case.told(Found::Runs(4321));
    assert_eq!(case.written(), [2, 2, 1]);
    assert!(case.words().starts_with("You stopped the session"));
}

/// The command that ends the harness is one whole row wherever a terminal of 80 columns shows the item, so that it can
/// be copied.
#[test]
fn the_command_stands_on_a_row_of_its_own() {
    use hive_api::contract::inbox::InboxItemView;
    use hive_tui::page::needs;
    for found in [Found::Runs(4_194_303), Found::Unknown(Some(4_194_303))] {
        let mut case = Case::new(true);
        case.told(found);
        let command = by_hand(4_194_303);
        assert_eq!(case.words().lines().last(), Some(command.as_str()));
        let item: InboxItemView =
            serde_json::from_value(case.items().remove(0)).expect("an item of the API");
        // The list of `hive inbox` and the terminal UI draw by this, and take some columns for themselves.
        for room in [60, 80] {
            let rows = needs::said(&item, room);
            let row = format!("{}{command}", needs::MARK);
            assert!(rows.contains(&row), "{room}: {rows:#?}");
        }
    }
}

/// The person who has seen the item changes nothing in the session by it, is not asked again about that stop, and is
/// about the next one.
#[test]
fn an_item_that_was_seen_does_not_come_again_until_the_next_stop() {
    let mut case = Case::new(true);
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    let item = case.items().remove(0);
    assert_eq!(item["way"]["kind"], "hive", "{item}");
    case.clock.advance(ms(1_000));
    let path = format!("/v1/inbox/{}/answer", item["item"].as_str().expect("an id"));
    let (status, body) = send(&mut case.hubbed, 1, &path, &json!({"choice": 0}));
    assert_eq!(status, 202, "{body}");
    case.told(Found::Runs(4321));
    assert_eq!(case.items(), Vec::<Value>::new());
    assert_eq!(case.state(), (json!("idle"), Value::Null));
    case.clock.advance(ms(1_000));
    case.ends(true, 0);
    assert_eq!(case.state().0, "ended");
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    assert_eq!([case.count("session.resumed"), case.items().len()], [2, 1]);
}

/// A session has one item about its stops at a time, and what was found last stands in it: of a later stop, and of the
/// same one as Hive knows more or less of it than before. Each goes for the event that the next one follows from.
#[test]
fn a_session_has_one_item_and_the_newest_words_stand() {
    let mut case = Case::new(true);
    let (runs, unknown) = ("still runs, as the process", "Hive does not know whether");
    case.told(Found::Runs(4321));
    let first = case.stop();
    for (found, words) in [
        (Found::Unknown(Some(4321)), unknown),
        (Found::Runs(4321), runs),
        (Found::Unknown(None), unknown),
    ] {
        case.clock.advance(ms(20_000));
        case.told(found);
        case.told(found);
        assert!(case.words().contains(words), "{found:?}");
        let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
        let last = withdrawn.last().expect("a withdrawal");
        assert_eq!(last["data"]["cause"], json!(first.to_string()));
    }
    assert_eq!(case.written(), [1, 4, 3]);
    case.clock.advance(ms(1_000));
    let second = case.ends(true, 0);
    case.told(Found::Unknown(None));
    assert!(case.words().contains(unknown));
    let resumed = case.count("session.resumed");
    case.told(Found::Runs(4321));
    assert!(case.words().contains(runs));
    assert_eq!(case.written(), [resumed + 1, 6, 5]);
    let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
    let resume = of_kind(&case.hubbed, "session.resumed").remove(resumed);
    assert_eq!(
        [
            &withdrawn[3]["data"]["cause"],
            &withdrawn[4]["data"]["cause"]
        ],
        [&json!(second.to_string()), &resume["id"]]
    );
    // An earlier stop that the part says anew stands in the place of the later one too, and one end takes all away.
    case.told_of(first, Found::Runs(4321), true);
    assert_eq!(case.items().len(), 1);
    case.over(second);
    assert_eq!(case.items(), Vec::<Value>::new());
}

/// Once the end stands again the part says that it is over, and the item goes. No replay of the log brings the session
/// back.
#[test]
fn the_item_goes_with_the_end_and_the_end_stands_in_each_replay() {
    let mut case = Case::new(true);
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    case.clock.advance(ms(5_000));
    let end = case.ends(true, 0);
    assert!(
        case.hubbed.hub.fall_due().is_none(),
        "the tick leaves it to the part"
    );
    case.over(end);
    let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["cause"], json!(end.to_string()));
    assert_eq!(case.items(), Vec::<Value>::new());
    for _ in 0..2 {
        let (state, stands) = case.state();
        assert_eq!(
            (&state, &stands["cause"]["kind"]),
            (&json!("ended"), &json!("stopped"))
        );
        case.restarts();
    }
    assert_eq!(case.count("session.resumed"), 1);
}

/// The hub writes nothing of a stop that the log does not hold, and nothing of a session that Hive did not launch.
#[test]
fn nothing_is_written_of_a_stop_or_a_launch_that_the_log_does_not_hold() {
    let mut case = Case::new(true);
    let before = case.hubbed.texts().len();
    let another = EventId::new(case.clock.now(), [99; RANDOM_BYTES]);
    let launch: EventId = serde_json::from_value(case.launch["id"].clone()).expect("an id");
    for stop in [another, launch] {
        for found in [Found::Runs(4321), Found::Unknown(Some(4321))] {
            case.told_of(stop, found, true);
            assert_eq!(case.hubbed.texts().len(), before, "{found:?}");
        }
    }
    // An end that nobody asked for is no stop.
    let lost = case.ends(false, 0);
    case.told_of(lost, Found::Runs(4321), true);
    assert_eq!(case.written(), [0; 3]);

    let adapter = Arc::new(ClaudeCode::observing());
    let (mut hubbed, clock) = hubbed_of(adapter, true, Some(Arc::new(Clean)));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let launch = of_kind(&hubbed, "session.started").remove(0);
    let mut case = Case {
        brief: None,
        hubbed,
        clock,
        launch,
        ends: 0,
    };
    case.ends(true, 0);
    case.told(Found::Runs(4321));
    assert_eq!(case.written(), [0; 3], "a session that Hive did not launch");
}

/// A session of the person with which Hive goes on at their word is stopped as one that Hive launched: where the stop
/// was not carried out its end is taken back, and the person has the item about it.
#[test]
fn a_stop_that_failed_is_said_of_a_session_with_which_hive_goes_on() {
    use hive_core::event::session::Resumed;

    for goes_on in [false, true] {
        let adapter = Arc::new(ClaudeCode::observing());
        let (mut hubbed, clock) = hubbed_of(adapter, true, Some(Arc::new(Clean)));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        let launch = of_kind(&hubbed, "session.started").remove(0);
        let (brief, ends) = (None, 0);
        let mut case = Case {
            brief,
            hubbed,
            clock,
            launch,
            ends,
        };
        case.clock.advance(ms(1_000));
        let at = case.clock.now();
        let person = PersonId::new(at, [90; RANDOM_BYTES]);
        let returned = Event::new(EventFields {
            id: EventId::new(at, [91; RANDOM_BYTES]),
            at,
            node: case.hubbed.hub.installation.node,
            source: Source::Hive,
            run: case.place("run"),
            agent: case.place("agent"),
            session: case.place("session"),
            turn: None,
            actor: goes_on.then_some(Actor::Person { person }),
            data: Data::SessionResumed(Resumed {
                rotation: None,
                placement: None,
            }),
        });
        let returned = serde_json::to_string(&returned.expect("an event")).expect("a text");
        (case.hubbed.hub.grow(vec![returned])).expect("the log grows");
        case.clock.advance(ms(1_000));
        case.ends(true, 0);
        case.told(Found::Runs(4321));
        let said = (
            case.count("session.resumed"),
            case.count("needs_you.raised"),
        );
        let expected = if goes_on { (2, 1) } else { (1, 0) };
        assert_eq!(
            said, expected,
            "look at Ends in crates/hive/src/daemon/inbox/unstopped.rs"
        );
    }
}

/// No item names a command that would end more than the session: a process that can be no harness is none that Hive
/// knows, and the end stands.
#[test]
fn a_process_that_can_be_no_harness_is_named_in_no_command() {
    for process in [0, 1, std::process::id(), 1 << 31, u32::MAX] {
        for found in [Found::Runs(process), Found::Unknown(Some(process))] {
            let mut case = Case::new(true);
            case.told(found);
            let words = case.words();
            assert!(
                words.contains("has no process to name"),
                "{found:?}: {words}"
            );
            for command in ["kill", "taskkill"] {
                assert!(!words.contains(command), "{found:?}: {words}");
            }
            assert_eq!(case.count("session.resumed"), 0, "{found:?}");
            assert_eq!(case.state().0, "ended", "{found:?}");
        }
    }
}

/// The stop is found behind more events than one read of the log gives.
#[test]
fn a_stop_is_found_behind_a_long_log() {
    let mut case = Case::not_stopped(true);
    let texts = (0..1_200).map(|_| case.end_of(false, 0).1).collect();
    case.hubbed.hub.grow(texts).expect("the log grows");
    case.clock.advance(ms(1_000));
    case.ends(true, 0);
    case.told(Found::Runs(4321));
    assert_eq!(case.written(), [1, 1, 0]);
    assert_eq!(case.state().1, Value::Null);
}

/// A session in which a turn began after the stop has no end that stands, so none is taken back.
#[test]
fn an_end_that_a_later_turn_took_back_is_not_taken_back_again() {
    let mut case = Case::new(true);
    let input = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt_id":"p2","cwd":"/work/shop","prompt":"More."}"#;
    let (token, stamp) = (
        case.hubbed.token.clone(),
        format!("{}.{}", T0 + 5_000, "07".repeat(16)),
    );
    let headers = [(STAMP, stamp.as_str())];
    let path = "/hooks/claude-code";
    let answer = (case.hubbed).ask("POST", path, &token, &headers, input.as_bytes());
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(case.state().1, Value::Null, "the turn took the end back");
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    assert_eq!(case.written(), [0, 1, 0]);
}

/// What the part found may hold no more as its job runs: the process ended meanwhile, or the part let the session go.
#[test]
fn nothing_is_written_of_a_harness_that_is_gone_as_the_job_runs() {
    let mut case = Case::new(true);
    let before = case.hubbed.texts().len();
    case.told_of(case.stop(), Found::Runs(4321), false);
    case.told_of(case.stop(), Found::Unknown(Some(4321)), false);
    assert_eq!(case.hubbed.texts().len(), before);
    assert_eq!(case.state().0, "ended");
}

/// With the setting steer off nobody is asked, and a session that runs is shown as one all the same.
#[test]
fn with_the_setting_off_the_end_is_taken_back_and_nobody_is_asked() {
    let mut case = Case::new(false);
    case.told(Found::Runs(4321));
    assert_eq!(
        [
            case.count("session.resumed"),
            case.count("needs_you.raised")
        ],
        [1, 0]
    );
    assert_eq!(case.state().1, Value::Null);
}

/// Where the system does not say whether the harness runs, the end stands, and the item says that Hive does not know. It
/// goes once Hive knows, and the one that says that the session runs comes in its place.
#[test]
fn a_harness_that_nobody_knows_of_takes_no_end_back() {
    for (process, words) in [
        (
            Some(4321),
            "whether the process 4321 of this node is its harness",
        ),
        (None, "has no process to name"),
    ] {
        let mut case = Case::new(true);
        case.clock.advance(ms(20_000));
        case.told(Found::Unknown(process));
        case.told(Found::Unknown(process));
        assert_eq!(case.written(), [0, 1, 0]);
        assert_eq!(case.state().0, "ended");
        let said = case.words();
        let session: SessionId = case.place("session");
        for part in [
            "Hive does not know whether it still runs",
            words,
            &session.to_string(),
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(
            case.hubbed.hub.fall_due().is_none(),
            "the end does not take it away"
        );
        case.told(Found::Runs(4321));
        assert!(case.words().contains("still runs, as the process 4321"));
        assert_eq!(case.written(), [1, 2, 1]);
    }
}

/// The part takes the item away where the person took the stop back, or where it learnt that the harness is gone. The
/// cause is the event that the part names, and nothing is written twice.
#[test]
fn an_item_about_a_stop_goes_as_the_part_says_that_it_is_over() {
    for found in [Found::Runs(4321), Found::Unknown(None)] {
        let mut case = Case::new(true);
        case.told(found);
        assert_eq!(case.items().len(), 1);
        let cause = case.stop();
        for _ in 0..2 {
            case.over(cause);
        }
        assert_eq!(case.items(), Vec::<Value>::new(), "{found:?}");
        let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
        assert_eq!(withdrawn.len(), 1, "{found:?}");
        assert_eq!(withdrawn[0]["data"]["cause"], json!(cause.to_string()));
    }
}

/// A call of a tool after the stop takes the end back for the tree and not for the inbox, which would take the item away
/// at once: the resume is written all the same.
#[test]
fn an_item_waits_also_where_the_session_went_on_by_itself() {
    let mut case = Case::new(true);
    let call = r#","tool_name":"Read","tool_use_id":"toolu_07","tool_input":{}"#;
    post(&mut case.hubbed, 1_500, 7, "PreToolUse", call);
    assert_eq!(case.state().1, Value::Null, "the call took the end back");
    case.clock.advance(ms(20_000));
    case.told(Found::Runs(4321));
    assert_eq!(case.count("session.resumed"), 1);
    assert!(case.hubbed.hub.fall_due().is_none());
    assert_eq!(case.items().len(), 1);
}

/// A clock that was set back, or an end at the very time of the resume, leaves no end that stands, and the end is taken
/// back once.
#[test]
fn an_end_ahead_of_the_clock_is_taken_back_too() {
    for ahead in [0, 60_000] {
        let mut case = Case::new(true);
        case.ends(true, ahead);
        for _ in 0..2 {
            case.told(Found::Runs(4321));
            assert_eq!(case.state().1, Value::Null, "{ahead}");
            assert!(case.hubbed.hub.fall_due().is_none(), "{ahead}");
            assert_eq!(case.written(), [1, 1, 0], "{ahead}");
        }
    }
}

/// A session whose stop is recorded and not carried out is held as a launched one the whole time: before the end is taken
/// back, after it, and after a start of the daemon in between, its rule refuses its calls, and what it asks on its stream
/// reaches the person.
#[test]
fn a_session_whose_stop_failed_is_held_by_its_rules_and_asks_the_person_all_the_while() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let home = Home::new("unstopped-doors").expect("a home of the test");
    let mut case = Case::new(true);
    let mut n = 20;
    for (when, starts, tells) in [
        ("between the end and the resume", false, false),
        ("after a start before the resume", true, false),
        ("after the resume", false, true),
        ("after a start after the resume", true, false),
    ] {
        if starts {
            case.restarts();
        }
        if tells {
            case.told(Found::Runs(4321));
        }
        let deny = Act::Deny {
            reason: WHY.to_owned(),
        };
        let rules = one_rule(&home, "no-bash", Point::ToolAboutToRun, Some("Bash"), deny);
        case.hubbed.hub.ruled_by(rules, WITHIN);
        case.hubbed.hub.launched_by(Launched::with("s1", tested));
        case.clock.advance(ms(1_000));
        let mut posts = |tool: &str| {
            n += 1;
            let at = case.clock.now().unix_millis();
            let stamp = format!("{at}.{}", format!("{n:02x}").repeat(16));
            let input = format!(
                r#"{{"hook_event_name":"PreToolUse","session_id":"s1","prompt_id":"p1","cwd":"/work/shop","tool_name":"{tool}","tool_use_id":"toolu_{n}","tool_input":{{}}}}"#
            );
            let token = case.hubbed.token.clone();
            let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
            let path = "/hooks/claude-code";
            let answer = case
                .hubbed
                .ask("POST", path, &token, &headers, input.as_bytes());
            assert_eq!(answer.status, 200, "{when}: {answer:?}");
            String::from_utf8_lossy(&answer.body).into_owned()
        };
        assert!(
            posts("Bash").contains(WHY),
            "{when}: the rule refuses the call"
        );
        let _ = posts("Read");
        let asked = case.count("tool.called") - 1;
        let before = case.count("needs_you.raised");
        asked_on_the_stream(&mut case.hubbed, asked, None);
        post(&mut case.hubbed, 500_000, n + 50, "Notification", "");
        let raised = of_kind(&case.hubbed, "needs_you.raised");
        assert_eq!(raised.len(), before + 1, "{when}");
        let kind = &raised[before]["data"]["kind"]["kind"];
        assert_eq!(kind, "permission", "{when}");
        assert!(
            case.items()
                .iter()
                .any(|item| item["kind"]["kind"] == "permission"),
            "{when}: the person is asked"
        );
    }
}

mod unbriefed;
mod uninterrupted;
mod unresumed;
mod unrotated;
