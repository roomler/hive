use core::num::NonZeroU32;
use std::sync::atomic::{AtomicUsize, Ordering};

use hive_api::contract::cursor::Cursor;
use hive_api::contract::door::{self, Door, Token, admit};
use hive_api::server::{InstallationFacts, State};
use hive_core::clock::{Draw, Entropy, SeededEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_core::placement::Tier;
use hive_core::spine::RotationCause;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, NoSanitizer, Reader as _, Sanitizer, Store as _, StoreId};
use hive_store::projections::tasks::Tasks;
use serde_json::{Value, json};

use super::super::carry::tests::{Rig, plan};
use super::super::plan::by_policy;
use super::super::shown::tests::{Log, One};
use super::*;
use crate::cli::look::fake;
use crate::daemon::inbox::Standing;
use crate::daemon::inbox::confirmed::Confirming;
use crate::daemon::inbox::sender::Sender;
use crate::daemon::inbox::serve::Shown as Around;
use crate::daemon::placing::accepted::{AcceptedLosses, Losses};
use crate::daemon::placing::budgets::Told;
use crate::daemon::placing::setting;
use crate::daemon::served::Judges;

/// The other commands of the sessions, which count what reaches them.
#[derive(Clone, Default)]
struct Others(Arc<AtomicUsize>);

impl Serve for Others {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    /// The return to a session has work that acts, so it asks for the judgement of the door first.
    fn answer(&self, asking: Asking<'_>, _: &Serving<'_>) -> Reply {
        let sent = Arc::clone(&self.0);
        let sends = move |_: &mut dyn Deciding| {
            sent.fetch_add(1, Ordering::SeqCst);
            Ok(Decided::Refused(refused("It was sent.")))
        };
        let Reached::Credential { route, .. } = asking.passed.reach() else {
            panic!("a command names its sender");
        };
        if route.id == CONTINUE {
            let works = |judges: Judges<'_>| {
                judges()?;
                Ok(Box::new(sends) as Job)
            };
            return Reply::Working(Working::acting(works, conflict()));
        }
        Reply::Command(Command::deciding(sends, conflict()))
    }
}

/// Commands that say something else of each route, and stand where `.0`.
struct Says(bool);

impl Serve for Says {
    fn resources(&self) -> &'static [Resource] {
        &[]
    }

    fn stands(&self, _: bool) -> bool {
        self.0
    }

    fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
        panic!("nothing is asked of it")
    }

    fn the_persons(&self, route: &str) -> bool {
        route == "of the person"
    }

    fn asks_sender(&self, route: &str) -> bool {
        route == "by its sender"
    }
}

/// What the commands of the sessions say of a route is handed on, each of it, and nothing rotates without steer.
#[test]
fn what_the_commands_of_the_sessions_say_of_a_route_is_handed_on() {
    for (stands, steer) in [(true, true), (true, false), (false, true), (false, false)] {
        let rig = Rig::new("rotation-door-says");
        let carrying = Arc::new(rig.starts());
        let steered = Steered::new(Box::new(Says(stands)), carrying, Settings::default());
        assert_eq!(steered.stands(steer), stands && steer);
        for (route, the_persons, asks_sender) in [
            ("of the person", true, false),
            ("by its sender", false, true),
            (ROTATE, false, false),
        ] {
            let says = (steered.the_persons(route), steered.asks_sender(route));
            assert_eq!(says, (the_persons, asks_sender), "{route}");
        }
    }
}

/// What became of a request.
#[derive(PartialEq, Eq, Debug)]
enum Went {
    /// The commands of the sessions had it.
    Sent,
    /// The next session starts, or the agent is asked for its handoff.
    On,
    /// It was refused, so.
    Refused(u16, String),
    /// It was a read, which gave this.
    Read(Value),
}

/// The session of the tests as the daemon shows it: it stands idle, with a large context that went cold.
fn one() -> One {
    let mut one = One::new();
    one.session["session"]["id"] = json!(plan().session);
    one.agent["current"] = json!(plan().session);
    one.is_of(plan().agent);
    one.session["cache"]["warm"] = json!(false);
    one
}

/// The same session, which ended so.
fn ended(cause: &str) -> One {
    one_ended(one(), cause)
}

/// The session `one`, which ended so.
fn one_ended(mut one: One, cause: &str) -> One {
    one.session["state"] = json!("ended");
    one.session["idle_for"] = Value::Null;
    one.session["session"]["end"] = json!({"at": fake::after(3), "cause": {"kind": cause}});
    one
}

fn prompt() -> String {
    format!("/v1/sessions/{}/prompt", plan().session)
}

/// What becomes of `body`, which `actor` sends to `path`, with policy `on` or off.
fn sends(rig: &Rig, one: &One, on: bool, actor: &Actor, path: &str, body: &str) -> Went {
    let others = Others::default();
    let settings = Settings {
        on,
        large: 1_000,
        ..Settings::default()
    };
    let steered = Steered::new(Box::new(others.clone()), Arc::new(rig.starts()), settings);

    let token = Token::from_bytes([3; 32]);
    let bearer = format!("Bearer {}", token.as_str());
    let mut door = Door::new(4_000, token, actor.clone(), Vec::new());
    door.steer = true;
    let headers = [
        ("host", "127.0.0.1:4000"),
        ("authorization", bearer.as_str()),
    ];
    let asked = door::Asked {
        method: if path.starts_with("/v1/rotations/") {
            "GET"
        } else {
            "POST"
        },
        path,
        headers: &headers,
    };
    let passed = admit(&door, &asked).expect("the door lets it in");

    let log = Log::at_rest(one);
    let draw = Draw::given(Timestamp::MIN, [9; RANDOM_BYTES]);
    let reader = MemoryStore::new(StoreId::new(draw)).reader();
    let plan = plan();
    let Actor::Person { person } = plan.actor else {
        panic!("a person rotates");
    };
    let installation = InstallationFacts {
        node: plan.node,
        person,
        zone: "UTC".to_owned(),
    };
    let state = State {
        installation: &installation,
        views: one,
        reader: &reader,
        store: reader.store(),
        cursor: &Cursor::of("orchard", "1").expect("a cursor"),
        at: Timestamp::MIN,
    };
    let sanitizer: Arc<dyn Sanitizer> = Arc::new(NoSanitizer);
    let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(9));
    let confirming = Confirming::new(Arc::default(), Arc::clone(&sanitizer));
    let asking = Asking {
        passed,
        query: "",
        headers: &[],
        body: body.as_bytes(),
    };
    let (told, tasks) = (Told::default(), Tasks::default());
    let serving = Serving {
        state: &state,
        actor: Some(actor),
        sender: &Sender::Person,
        tasks: &tasks,
        moves: None,
        inbox: Around {
            inbox: log.inbox(),
            facts: log.facts(),
            standing: &Standing::new(Arc::default(), AcceptedLosses::default(), Timestamp::MIN),
            confirming: &confirming,
            sanitizer: &sanitizer,
            entropy: &entropy,
            sends: None,
            falls: None,
        },
        budgets: setting::Shown {
            told: &told,
            placed: None,
        },
        losses: &Losses::default(),
    };
    let refused = |answer: Answer| {
        let words = String::from_utf8(answer.body).expect("words");
        if answer.status == 200 {
            return Went::Read(serde_json::from_str(&words).expect("JSON"));
        }
        Went::Refused(answer.status, words)
    };
    let command = match steered.answer(asking, &serving) {
        Reply::Whole(answer) => return refused(answer),
        Reply::Command(command) => command,
        Reply::Aside(aside) => match aside.work() {
            Beside::Whole(answer) => return refused(answer),
            Beside::Stream(_) => panic!("a rotation streams nothing"),
        },
        Reply::Working(working) => {
            working.judged.by(|| Ok(()));
            Command::worked((working.work)(), working.conflict)
        }
        Reply::Reading(_) => panic!("a rotation reads no body"),
    };
    let decided = rig.decides(command.job).expect("the store takes it");
    match (decided, others.0.load(Ordering::SeqCst)) {
        (_, 1..) => Went::Sent,
        (Decided::Recorded { .. }, 0) => Went::On,
        (Decided::Refused(answer), 0) => refused(answer),
    }
}

/// A session of Hive's, which the daemon holds.
fn of_hive(name: &str) -> Rig {
    let rig = Rig::new(name);
    rig.launches();
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig
}

const COUNT: &str = r#"{"text":"Count them."}"#;

/// Policy ended the session while it rested, and the next one waits for a word: whoever says it, and whether
/// policy is still on, the agent gets it in its next session. A session that ended otherwise and an older
/// generation refuse a prompt, as the commands of the sessions say it. So does one that the daemon still holds, or it takes
/// the prompt: it may run on, and no second session of its agent begins beside it.
#[test]
fn a_prompt_to_an_agent_whose_session_rested_starts_the_next_one() {
    for actor in [plan().actor, by_policy()] {
        for on in [true, false] {
            let rig = of_hive("rotation-door-word");
            let went = sends(&rig, &ended("rotated"), on, &actor, &prompt(), COUNT);
            assert_eq!(went, Went::Sent);
            assert!(rig.rotated().is_empty());
            rig.sessions.holds.store(false, Ordering::SeqCst);
            let went = sends(&rig, &ended("rotated"), on, &actor, &prompt(), COUNT);
            assert_eq!(went, Went::On);
            let rotated = rig.sessions.rotated.lock().expect("one thread");
            assert_eq!(rotated[0].words.as_deref(), Some("Count them."));
            assert_eq!(rotated[0].actor, actor);
            drop(rotated);

            let closed = ended("closed");
            let mut older = ended("rotated");
            older.agent["current"] = One::new().session["session"]["id"].clone();
            for other in [closed, older] {
                let went = sends(&rig, &other, on, &actor, &prompt(), COUNT);
                assert_eq!(went, Went::Sent);
            }
            assert_eq!(rig.rotated().len(), 1);
        }
    }
}

/// A prompt that nobody typed leaves a session that would write a large context again for it. What stands in
/// the way of that keeps no prompt from its session, and a prompt of the person goes where they send it.
#[test]
fn a_prompt_that_nobody_typed_goes_to_the_next_session_where_this_one_is_dear() {
    let rig = of_hive("rotation-door-replay");
    let went = sends(&rig, &one(), true, &by_policy(), &prompt(), COUNT);
    assert_eq!(went, Went::On);
    let words = rig.sessions.rotated.lock().expect("one thread")[0]
        .words
        .clone();
    assert_eq!(words.as_deref(), Some("Count them."));

    let mut warm = one();
    warm.session["cache"]["warm"] = json!(true);
    for (one, on, actor, body) in [
        (one(), false, by_policy(), COUNT),
        (one(), true, plan().actor, COUNT),
        (one(), true, by_policy(), r#"{"text":""}"#),
        (warm, true, by_policy(), COUNT),
    ] {
        let rig = of_hive("rotation-door-replay");
        let went = sends(&rig, &one, on, &actor, &prompt(), body);
        assert_eq!(went, Went::Sent, "{on} {actor:?} {body}");
        assert!(rig.rotated().is_empty());
    }
    let rig = of_hive("rotation-door-replay");
    rig.sessions.refuses.store(true, Ordering::SeqCst);
    let went = sends(&rig, &one(), true, &by_policy(), &prompt(), COUNT);
    assert_eq!(went, Went::Sent);

    // The session went on between the decision and the job of the writer.
    let sent = Arc::new(AtomicUsize::new(0));
    let counts = Arc::clone(&sent);
    let sends: Job = Box::new(move |_| {
        counts.fetch_add(1, Ordering::SeqCst);
        Ok(Decided::Refused(refused("It was sent.")))
    });
    let went_on: Job = Box::new(|_| Ok(Decided::Refused(refused("It went on."))));
    let _ = rig.decides(onward_or(went_on, sends));
    assert_eq!(sent.load(Ordering::SeqCst), 1);
}

/// Both commands of rotation are carried out with what their bodies say, and refused in the words of what the
/// person can do.
#[test]
fn the_person_rotates_an_agent_and_goes_on_with_a_session() {
    let person = plan().actor;
    let agent = |one: &One| {
        let id = one.agent["agent"]["id"].as_str().expect("an id");
        format!("/v1/agents/{id}/rotate")
    };
    let continues = format!("/v1/sessions/{}/continue", plan().session);

    for (one, path, body, words) in [
        (one(), agent(&one()), "{}", None),
        (
            one(),
            agent(&one()),
            r#"{"way":"pack","text":"Count."}"#,
            Some("Count."),
        ),
        (ended("closed"), continues.clone(), "{}", None),
        (
            ended("rotated"),
            continues.clone(),
            COUNT,
            Some("Count them."),
        ),
    ] {
        let rig = of_hive("rotation-door-person");
        let went = sends(&rig, &one, false, &person, &path, body);
        assert_eq!(went, Went::On, "{path} {body}");
        let rotated = rig.sessions.rotated.lock().expect("one thread");
        assert_eq!(rotated[0].words.as_deref(), words, "{path} {body}");
        let launch = rotated[0].launch();
        assert_eq!((launch.tier, launch.unknown_events), (None, None), "{body}");
    }
    // What the person asks of the launch reaches it, and the cause is that the tier changes.
    let events = NonZeroU32::new(3);
    for (one, path, body, tier) in [
        (
            one(),
            agent(&one()),
            r#"{"tier":"deep","unknown_events":3}"#,
            Some(Tier::Deep),
        ),
        (
            ended("closed"),
            continues.clone(),
            r#"{"unknown_events":3}"#,
            None,
        ),
    ] {
        let rig = of_hive("rotation-door-asks");
        assert_eq!(sends(&rig, &one, false, &person, &path, body), Went::On);
        let rotated = rig.sessions.rotated.lock().expect("one thread");
        let launch = rotated[0].launch();
        assert_eq!((launch.tier, launch.unknown_events), (tier, events));
        assert_eq!(launch.workspace, Some(rotated[0].ran.workspace()));
        assert_eq!(rotated[0].returns, tier.is_none());
        if tier.is_some() {
            assert_eq!(rotated[0].from.cause, RotationCause::Tier);
        }
    }

    // What nobody can prove the person says with the return, and the answer names the field for it.
    let rig = Rig::new("rotation-door-elsewhere");
    *rig.sessions.open.lock().expect("one thread") =
        Some(("It is open.", Some("closed_elsewhere")));
    let closed = ended("closed");
    let went = sends(&rig, &closed, false, &person, &continues, "{}");
    let Went::Refused(422, words) = &went else {
        panic!("it may be open: {went:?}");
    };
    assert!(
        words.contains(r#""parameter":"closed_elsewhere""#),
        "{words}"
    );
    let word = r#"{"closed_elsewhere":true}"#;
    assert_eq!(
        sends(&rig, &closed, false, &person, &continues, word),
        Went::On
    );

    let nobody = format!("/v1/agents/{}/rotate", fake::id::<AgentId>(77));
    let mut nameless = one();
    nameless.session["session"]["harness_id"] = Value::Null;
    for (one, path, body, status, says) in [
        (
            one(),
            agent(&one()),
            r#"{"account":"019af463-8f9b-7001-8203-040506070809"}"#,
            422,
            "Leave it out",
        ),
        (
            one(),
            agent(&one()),
            r#"{"way":"latest"}"#,
            422,
            "does not rotate that way",
        ),
        (one(), agent(&one()), r#"{"way":"best"}"#, 400, ""),
        (one(), nobody, "{}", 404, "There is no agent"),
        (one(), continues.clone(), "{}", 422, "has not ended"),
        (nameless.clone(), agent(&nameless), "{}", 422, "gave no id"),
    ] {
        let rig = of_hive("rotation-door-person");
        let went = sends(&rig, &one, false, &person, &path, body);
        let Went::Refused(is, words) = &went else {
            panic!("{path} {body} is refused: {went:?}");
        };
        assert!(
            *is == status && words.contains(says),
            "{path} {body}: {went:?}"
        );
    }
}

/// A session of the person that ended goes on in its place where its next request costs little, and that is the command of
/// the sessions, with what it answers. What holds the work of a session holds that as well, and it is not sent then. One
/// that Hive launched goes on in the next session.
#[test]
fn a_return_that_costs_little_is_the_command_of_the_sessions() {
    let person = plan().actor;
    let continues = format!("/v1/sessions/{}/continue", plan().session);
    let mut small = ended("closed");
    small.session["context"]["tokens"] = json!(10);
    let rig = of_hive("rotation-door-next");
    rig.sessions.holds.store(false, Ordering::SeqCst);
    let went = sends(&rig, &small, false, &person, &continues, COUNT);
    assert_eq!(went, Went::On);
    let rig = Rig::new("rotation-door-place");
    let went = sends(&rig, &small, false, &person, &continues, COUNT);
    assert_eq!(went, Went::Sent);
    assert!(rig.rotated().is_empty());
    *rig.unknown.lock().expect("one thread") = NonZeroU32::new(2);
    let went = sends(&rig, &small, false, &person, &continues, COUNT);
    let Went::Refused(422, words) = &went else {
        panic!("it needs a yes: {went:?}");
    };
    assert!(words.contains(r#""parameter":"unknown_events""#), "{words}");
    let yes = r#"{"unknown_events":2}"#;
    assert_eq!(
        sends(&rig, &small, false, &person, &continues, yes),
        Went::Sent
    );
}

/// A return to an earlier session of the agent is refused while the agent goes on in a later one, and nothing is sent.
#[test]
fn a_return_to_an_earlier_session_waits_for_the_later_one_to_end() {
    let person = plan().actor;
    let continues = format!("/v1/sessions/{}/continue", plan().session);
    for has_ended in [false, true] {
        let rig = of_hive("rotation-door-earlier");
        rig.sessions.holds.store(false, Ordering::SeqCst);
        let mut earlier = one();
        let later = earlier.goes_on(has_ended).to_string();
        let earlier = one_ended(earlier, "closed");
        let went = sends(&rig, &earlier, false, &person, &continues, "{}");
        if has_ended {
            assert_eq!(went, Went::On);
            continue;
        }
        let Went::Refused(422, words) = &went else {
            panic!("the agent goes on: {went:?}");
        };
        assert!(
            words.contains(&later) && words.contains(r#""parameter":null"#),
            "{words}"
        );
    }
}

/// A rotation is of the session that the person was shown. Where the agent has another one by then nothing is done, and
/// one that names none is of whatever session the agent has.
#[test]
fn a_rotation_of_a_session_that_the_agent_has_no_more_is_a_conflict() {
    let person = plan().actor;
    let one = one();
    let path = {
        let id = one.agent["agent"]["id"].as_str().expect("an id");
        format!("/v1/agents/{id}/rotate")
    };
    let now = plan().session.to_string();
    let other = One::new().session["session"]["id"].clone();
    for (session, conflicts) in [(json!(now), false), (Value::Null, false), (other, true)] {
        let rig = of_hive("rotation-door-conflict");
        let body = json!({"way": "pack", "session": session}).to_string();
        let went = sends(&rig, &one, false, &person, &path, &body);
        if conflicts {
            let Went::Refused(409, words) = &went else {
                panic!("it is another session: {went:?}");
            };
            assert!(
                words.contains("command_conflict") && words.contains(&now),
                "{words}"
            );
            assert!(rig.rotated().is_empty());
        } else {
            assert_eq!(went, Went::On, "{body}");
        }
    }
}

/// What a rotation would do is read and not done. Of an agent with no session, and of one whose session the
/// harness gave no id, it says that there is nothing to carry on.
#[test]
fn what_a_rotation_would_do_is_read_and_nothing_is_done() {
    let person = plan().actor;
    let path = |one: &One| {
        let id = one.agent["agent"]["id"].as_str().expect("an id");
        format!("/v1/rotations/{id}")
    };
    let mut fresh = one();
    fresh.agent["current"] = Value::Null;
    let mut nameless = one();
    nameless.session["session"]["harness_id"] = Value::Null;
    let session = json!(plan().session);
    for (one, way, session) in [
        (one(), json!("pack"), session.clone()),
        (fresh, Value::Null, Value::Null),
        (nameless, Value::Null, session),
    ] {
        let rig = of_hive("rotation-door-view");
        let went = sends(&rig, &one, false, &person, &path(&one), "");
        let Went::Read(read) = went else {
            panic!("it is read: {went:?}");
        };
        let item = &read["item"];
        let said = (&item["on_rotate"]["way"], &item["session"]);
        assert_eq!(said, (&way, &session));
        assert_eq!(
            item["on_continue"],
            Value::Null,
            "Hive runs it, or there is none"
        );
        assert_eq!(item["agent"], one.agent["agent"]["id"]);
        assert!(rig.rotated().is_empty());
    }
    let rig = of_hive("rotation-door-view");
    let nobody = format!("/v1/rotations/{}", fake::id::<AgentId>(77));
    let went = sends(&rig, &one(), false, &person, &nobody, "");
    assert!(matches!(went, Went::Refused(404, _)), "{went:?}");
}

/// Any other command of a session is none of this part's.
#[test]
fn the_other_commands_go_to_the_sessions() {
    let rig = of_hive("rotation-door-others");
    let path = format!("/v1/sessions/{}/interrupt", plan().session);
    let went = sends(&rig, &ended("rotated"), true, &by_policy(), &path, "{}");
    assert_eq!(went, Went::Sent);
}
