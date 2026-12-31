//! Whose a request is of a session that Hive launched, whatever the log says of that session: before its first hook, and
//! while it counts as ended and runs on. What only the person does is refused to it as to any session, and it stands in
//! the way of nothing that the person does.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use hive_adapter::HarnessVersion;
use hive_api::contract::door::Asked;
use hive_api::contract::routes::ROUTES;

use super::*;
use crate::daemon::holder::Whose;
use crate::daemon::launched::part::Begins;
use crate::daemon::paths::{STEER_OFF, STEER_ON};
use crate::daemon::ruled::Launches;
use crate::daemon::watch::{record_under, write_reach, write_record};

/// The harness of the session, its keeper, and one whose program the daemon does not know.
const HARNESS: u32 = 41;
const KEEPER: u32 = 77;
const BY_NODE: u32 = 42;

/// The processes of a session that Hive launched, all made at the time 1.
struct UnderAKeeper;

impl Processes for UnderAKeeper {
    fn process(&self, id: u32) -> Seen {
        Seen::Runs(Process { id, made: 1 })
    }

    fn role(&self, process: Process) -> Role {
        if process.id == HARNESS {
            Role::Harness
        } else {
            Role::Other
        }
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }

    fn can_keep(&self, process: Process, _: Process) -> bool {
        process.id == KEEPER
    }
}

/// The sessions that the part of the launches holds, as the test says them, or `None` where it does not say, and those whose
/// launch is under way.
pub(super) struct Holds(
    Mutex<Option<BTreeSet<SessionId>>>,
    Mutex<BTreeMap<SessionId, Begins>>,
);

impl Launches for Holds {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        self.0.lock().expect("the launches of the test").clone()
    }

    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        self.1.lock().expect("the launches of the test").clone()
    }
}

/// A hub over `home` that serves with steer on, with what the part of its launches says.
pub(super) fn over(home: &Home) -> (Hubbed, Arc<Holds>) {
    let (mut hubbed, _) = hubbed(true, None);
    hubbed.hub.home = Some(home.folder().to_path_buf());
    hubbed.hub.watch_with(Arc::new(UnderAKeeper));
    let holds = Arc::new(Holds(Mutex::new(None), Mutex::default()));
    hubbed
        .hub
        .launched_by(Arc::clone(&holds) as Arc<dyn Launches>);
    (hubbed, holds)
}

/// The part of the launches holds `session`, whose keeper wrote down its processes in `home`: the ids of them.
pub(super) fn held(home: &Home, holds: &Holds, session: SessionId) -> [u32; 2] {
    let record = record_under(Some(1), HARNESS, Some(1));
    write_record(home.folder(), session, &record);
    write_reach(home.folder(), session, KEEPER);
    *holds.0.lock().expect("the launches of the test") = Some(BTreeSet::from([session]));
    [HARNESS, KEEPER]
}

/// A session that Hive launched, that its part holds no more and of which the log holds no end, as where the log lost that:
/// it is in the way as any other. Nobody can say of it that it is over, so the refusal says what ends it, and names no command
/// that does not take it. It says that first, since the words on every session do not hold for this one. Of one that the part holds
/// or just starts, or whose process is known, and while the part does not say what it holds, nothing of that is said.
#[test]
fn a_launched_session_that_is_let_go_is_said_with_what_ends_it() {
    let home = Home::new("launched-let-go").expect("a home");
    let (mut hubbed, holds) = over(&home);
    asks(&mut hubbed);
    let started = of_kind(&hubbed, "session.started")[0].clone();
    let session: SessionId = serde_json::from_value(started["session"].clone()).expect("it");
    let words = |hubbed: &Hubbed| {
        let words = refused(hubbed, "POST", "/v1/sessions", Whose::NoSession);
        let words = words.expect("the premise: it is in the way");
        assert!(words.contains(&session.to_string()), "{words}");
        words
    };
    let over = format!("with hive steer over {session}.");
    let ends = format!(
        "The session {session} is in the way. Hive launched it and holds it no more: it does not go by itself, whatever is said of others below, and nobody can say of it that it is over. Where it is open nowhere, take it up once more and end it, so that its harness says the end. The daemon does not know which process runs the session {session}, "
    );
    let before = words(&hubbed);
    assert!(
        before.contains(&over) && !before.contains(&ends),
        "one of the person: {before}"
    );
    let launch = super::launch_of(&started, hubbed.hub.clock.now());
    hubbed.hub.grow(vec![launch]).expect("the log grows");
    for (holds_now, is_said) in [
        (None, false),
        (Some(BTreeSet::from([session])), false),
        (Some(BTreeSet::new()), true),
    ] {
        *holds.0.lock().expect("the launches of the test") = holds_now;
        let after = words(&hubbed);
        assert_eq!(
            after.contains(&format!("\"message\":\"{ends}")),
            is_said,
            "{after}"
        );
        assert_eq!(after.contains("Hive launched it"), is_said, "{after}");
        assert!(!after.contains(&over), "{after}");
    }
    let begins = |now: &[SessionId]| {
        let now = now.iter().map(|one| (*one, Begins::NotYet)).collect();
        *holds.1.lock().expect("the launches of the test") = now;
    };
    begins(&[session]);
    let after = words(&hubbed);
    assert!(
        !after.contains("Hive launched it"),
        "it just starts: {after}"
    );
    begins(&[]);
    assert_eq!(hubbed.hub.launched_and_let_go(&[session]), [session]);
    let call = r#","tool_name":"Read","tool_use_id":"toolu_02","tool_input":{}"#;
    post_by(&mut hubbed, 40, 5, "PreToolUse", call, Some("41"));
    assert_eq!(
        hubbed.hub.launched_and_let_go(&[session]),
        [],
        "its process is known"
    );
}

/// The requests that the hub asks about with the token of `api.json`, by the method and the path of each.
fn asked_about(hubbed: &Hubbed) -> Vec<(&'static str, String)> {
    let own = [STEER_ON, STEER_OFF].map(|path| ("POST", path.to_owned()));
    let all = ROUTES
        .iter()
        .map(|route| (route.method.name(), route.example_path()));
    all.chain(own)
        .filter(|(method, path)| against(hubbed, method, path).is_some())
        .collect()
}

/// The processes against which the system is asked whose the request is.
fn against(hubbed: &Hubbed, method: &str, path: &str) -> Option<Vec<(SessionId, Held)>> {
    sent(hubbed, method, path, |asked| {
        hubbed.hub.asks_whose(asked, b"")
    })
}

/// The refusal of the request where it is `whose`.
fn refused(hubbed: &Hubbed, method: &str, path: &str, whose: Whose) -> Option<String> {
    let answer = sent(hubbed, method, path, |asked| {
        hubbed.hub.not_the_persons(asked, b"", whose)
    })?;
    assert!([403, 422].contains(&answer.status), "{method} {path}");
    Some(String::from_utf8_lossy(&answer.body).into_owned())
}

fn sent<T>(hubbed: &Hubbed, method: &str, path: &str, asks: impl FnOnce(&Asked<'_>) -> T) -> T {
    let host = format!("127.0.0.1:{PORT}");
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.token.as_str()),
    ];
    asks(&Asked {
        method,
        path,
        headers: &headers,
    })
}

/// The process `id` of `session`.
fn runs(session: SessionId, id: u32) -> (SessionId, Held) {
    (session, Held::Under(Process { id, made: 1 }))
}

/// A session that Hive launched and that sent no hook yet is in no log. What its keeper wrote down says which processes
/// are its own all the same, so each request that only the person may make is asked about against them and refused to
/// them: a launch, a turn of steer, a budget, an answer, a prompt, a stop and every other. The same request of the
/// person goes. Where the part of the launches does not say what it holds, as before it runs, it is so as well, and
/// once it holds the session no more nothing is left of that.
#[test]
fn a_launched_session_that_sent_no_hook_yet_does_nothing_that_only_the_person_does() {
    let home = Home::new("launched-unheard").expect("a home");
    let (hubbed, holds) = over(&home);
    let session = SessionId::new(at(0), [3; RANDOM_BYTES]);
    let asked = asked_about(&hubbed);
    let paths: Vec<&str> = asked.iter().map(|(_, path)| path.as_str()).collect();
    for named in ["/v1/sessions", "/v1/budgets", "/v1/codes", STEER_ON] {
        assert!(paths.contains(&named), "the premise: {paths:?}");
    }
    let says = |held: Option<&[SessionId]>| {
        *holds.0.lock().expect("the launches of the test") =
            held.map(|held| held.iter().copied().collect());
    };
    says(Some(&[session]));
    let every = |ids: &[u32], case: &str| {
        let processes: Vec<_> = ids.iter().map(|id| runs(session, *id)).collect();
        for (method, path) in &asked {
            let case = format!("{method} {path}, {case}");
            assert_eq!(
                against(&hubbed, method, path).as_ref(),
                Some(&processes),
                "{case}"
            );
            for id in ids {
                let whose = Whose::Session(session, *id);
                let words = refused(&hubbed, method, path, whose).expect(&case);
                assert!(words.contains(&session.to_string()), "{case}: {words}");
            }
            assert_eq!(
                refused(&hubbed, method, path, Whose::NoSession),
                None,
                "the person's, {case}"
            );
        }
    };
    every(&[], "before its keeper recorded anything");
    write_record(
        home.folder(),
        session,
        &record_under(Some(1), BY_NODE, Some(1)),
    );
    write_reach(home.folder(), session, KEEPER);
    every(&[KEEPER], "with a harness that the daemon does not know");
    let record = record_under(Some(1), HARNESS, Some(1));
    write_record(home.folder(), session, &record);
    says(None);
    every(&[HARNESS, KEEPER], "where the part does not say");
    says(Some(&[session]));
    every(&[HARNESS, KEEPER], "where the part holds it");
    let (hubbed, holds) = over(&home);
    *holds.0.lock().expect("the launches of the test") = Some(BTreeSet::new());
    let nobody = against(&hubbed, "POST", "/v1/sessions");
    assert_eq!(nobody, Some(Vec::new()), "the part holds it no more");
}

/// A session that the log holds as ended, as one whose stop is recorded and not carried out, is asked about for as long
/// as something of it may run, also where no hook named its harness since this daemon started.
#[test]
fn a_launched_session_that_the_log_holds_as_ended_is_asked_about_while_it_runs() {
    let home = Home::new("launched-ended").expect("a home");
    let (mut hubbed, holds) = over(&home);
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
    let session: SessionId = serde_json::from_value(session).expect("the session");
    post(&mut hubbed, 10, 2, "SessionEnd", r#","reason":"other""#);
    assert_eq!(of_kind(&hubbed, "session.ended").len(), 1, "the premise");
    let record = record_under(Some(1), HARNESS, Some(1));
    write_record(home.folder(), session, &record);
    write_reach(home.folder(), session, KEEPER);
    *holds.0.lock().expect("the launches of the test") = Some(BTreeSet::from([session]));
    let asked = against(&hubbed, "POST", "/v1/sessions").expect("it is asked");
    assert_eq!(asked, [HARNESS, KEEPER].map(|id| runs(session, id)));
    let launch = |whose| refused(&hubbed, "POST", "/v1/sessions", whose);
    assert!(launch(Whose::Session(session, HARNESS)).is_some());
    assert_eq!(launch(Whose::NoSession), None, "the person's");
}
