//! Which reads of the API a process of a session is answered (`hub.rs`, `TOLD_TO_A_SESSION`): over each route
//! of the contract, so that a route that joins it is judged by somebody.

use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Method, ROUTES, Route};
use hive_api::server::Asking;

use super::aside::{child_that_connects, is_served, read, with_a_session};
use super::*;
use crate::daemon::holder::{Untold, Whose};
use crate::daemon::hub::TOLD_TO_A_SESSION;
use crate::daemon::hub::testing::code;
use crate::daemon::parts::Serve;
use crate::daemon::served::{Reply, Serving};
use crate::daemon::sources::Shown;

/// The reads that are the person's alone, each with what it gives.
const THE_PERSONS: &[(&str, &str)] = &[
    (
        "caps.list",
        "which command set a cap and when, and the files that hold one",
    ),
    ("events.get", "an event as it came"),
    ("events.list", "the events as they came"),
    ("events.live", "the events as they come"),
    ("inbox.get", "the words of an item"),
    ("inbox.list", "the words of the items"),
    ("inbox.words", "the words of an item whole"),
    ("proposals.get", "a proposal with its diff"),
    (
        "proposals.list",
        "the proposals and the files that they change",
    ),
    ("proposals.sets", "what each role was given and never used"),
    ("titles.list", "the titles of the sessions"),
    ("transcripts.get", "the conversation of a session"),
    ("transcripts.live", "the conversation of a session"),
];

/// The reads that ask who sent the request and judge it themselves once a daemon serves them, by the word of
/// the contract: an agent reads the words of a task of its own run.
const JUDGED_BY_THEMSELVES: &[&str] = &["kept-tasks.words"];

/// The reads that are judged and that the contract does not hold yet: the caps that stand, which join it with a
/// change of their own. The change after that one takes the name out again. Each test that looks a name of
/// [`TOLD_TO_A_SESSION`] or of [`THE_PERSONS`] up among the routes lets these through and no other.
pub(super) const TO_COME: &[&str] = &["caps.list"];

/// A served resource of a test: that of the tasks that Hive keeps where it `asks` or not who sent a request,
/// or none at all.
struct Keeps(Option<bool>);

impl Serve for Keeps {
    fn resources(&self) -> &'static [Resource] {
        match self.0 {
            Some(_) => &[Resource::KeptTasks],
            None => &[],
        }
    }

    fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
        Reply::Whole(server::json(200, &"read"))
    }

    fn asks_sender(&self, _: &str) -> bool {
        self.0 == Some(true)
    }
}

/// The reads of the contract.
fn reads() -> impl Iterator<Item = &'static Route> {
    ROUTES.iter().filter(|route| route.method == Method::Get)
}

fn is_the_persons(route: &Route) -> bool {
    THE_PERSONS.iter().any(|(id, _)| *id == route.id)
}

/// Each read of the contract is judged once: a session is answered it, it is the person's, or it judges its
/// sender itself. One that joins the contract is refused to a session until it stands in one of the three.
#[test]
fn every_read_of_the_contract_was_judged() {
    for route in reads() {
        let told = TOLD_TO_A_SESSION.contains(&route.id);
        let itself = JUDGED_BY_THEMSELVES.contains(&route.id);
        let judged = [told, itself, is_the_persons(route)];
        assert_eq!(
            judged.iter().filter(|is| **is).count(),
            1,
            "{}: say of it whether it gives what was said in a session. Where it gives no such text, it stands in TOLD_TO_A_SESSION of crates/hive/src/daemon/hub.rs, and else in THE_PERSONS here",
            route.id
        );
    }
    let persons = THE_PERSONS.iter().map(|(id, _)| id);
    for id in persons.chain(TOLD_TO_A_SESSION).chain(JUDGED_BY_THEMSELVES) {
        let is_read = reads().any(|route| route.id == *id);
        assert!(is_read || TO_COME.contains(id), "{id} is no read");
    }
}

/// Over real connections, with the setting steer and without it: the process that runs a session and one below
/// it are refused each read of the person and no other. The person is refused none, neither by the credential
/// of a page nor with the token from a process of no session.
#[test]
fn a_process_of_a_session_reads_nothing_that_was_said_in_a_session() {
    let mine = std::process::id();
    // The hubs are made ahead of the runtime, as the hub blocks where it writes.
    let cases = [(false, mine), (true, mine), (false, 41), (true, 41)].map(|(steer, process)| {
        let (hubbed, session) = with_a_session(steer, process, Shown::Open, Box::new(Keeps(None)));
        (steer, process == mine, hubbed, session)
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let (mut child, mut wrong) = (None, Vec::new());
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
        let mut listening = Listening {
            listener: Some(listener.expect("a port that the system gives")),
            next: None,
            bounds: Bounds::DAEMON,
            connections: Arc::default(),
        };
        let address = listening.local_addr().expect("the address of the listener");
        let ((own, _), client) =
            tokio::join!(listening.accept(), tokio::net::TcpStream::connect(address));
        let client = client.expect("a connection of the test");
        child = Some(child_that_connects(address.port(), None));
        let (below, _) = listening.accept().await;
        for (steer, of_mine, hubbed, session) in cases {
            let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
            let hub = Arc::new(Mutex::new(hubbed.hub));
            for (bearer, taken, from) in [
                (&token, &own, "the harness"),
                (&token, &below, "a process below it"),
                (&page, &own, "the page"),
            ] {
                for route in reads() {
                    let mut request = axum::http::Request::builder()
                        .uri(route.example_path())
                        .header("Host", format!("127.0.0.1:{PORT}"))
                        .header("Authorization", bearer)
                        .body(Body::empty())
                        .expect("a request");
                    let ends = ConnectInfo(taken.pace.clone());
                    request.extensions_mut().insert(ends);
                    let proof = ProofKey::from_bytes([3; 32]);
                    let served =
                        answer(&hub, &proof, &Stop::default(), &None, ruling(), request).await;
                    let status = served.status().as_u16();
                    let case = format!("{}, {from}, steer {steer}, a session: {of_mine}", route.id);
                    let is_a_sessions = of_mine && bearer == &token;
                    let refused = is_the_persons(route) && is_served(route, steer) && is_a_sessions;
                    if refused != (status == 403) {
                        wrong.push(format!("{case}: {status}"));
                    }
                    // A stream goes on, so the body of one is not read.
                    if !refused || status != 403 {
                        continue;
                    }
                    let words = axum::body::to_bytes(served.into_body(), usize::MAX).await;
                    let words = words.expect("the body of the answer");
                    let words = String::from_utf8_lossy(&words).into_owned();
                    let runs = format!("the process {mine}, which runs the session {session}");
                    assert!(words.contains(&runs), "{case}: {words}");
                }
            }
        }
        drop((client, own, below));
    });
    let mut child = child.expect("the child started");
    let ended = comes(|| !matches!(child.try_wait(), Ok(None)));
    if !ended {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(ended, "the child ends once its connection closed");
    assert!(
        wrong.is_empty(),
        "refused or answered against the lists: {wrong:#?}"
    );
}

/// A read of the person is refused as well where the program that asked ended, since a child of it may read the
/// answer, and where the question failed, and is answered to a terminal whose starter ended.
#[test]
fn what_was_said_in_a_session_is_read_by_a_terminal_and_not_by_what_ended() {
    let (hubbed, known) = with_a_session(true, 41, Shown::Open, Box::new(Keeps(None)));
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
    for route in reads().filter(|route| is_the_persons(route) && is_served(route, true)) {
        let path = route.example_path();
        let asked = read(&path, &headers);
        let of = |whose| hubbed.hub.not_the_persons(&asked, b"", whose);
        for whose in [
            Whose::Session(known, 41),
            Whose::Untold(Untold::Gone),
            Whose::Untold(Untold::Ended),
            Whose::Untold(Untold::Unanswered),
            Whose::Untold(Untold::HiddenBelow(known, 41)),
        ] {
            let refused = of(whose).unwrap_or_else(|| panic!("{}: {whose:?}", route.id));
            assert_eq!(refused.status, 403, "{}, {whose:?}", route.id);
            assert_eq!(code(&refused), Some(ErrorCode::OriginRefused));
        }
        for whose in [Whose::NoSession, Whose::Untold(Untold::AnotherUsers)] {
            assert!(of(whose).is_none(), "{}, {whose:?}", route.id);
        }
    }
}

/// A read that a `Serve` answers and that nobody judged is refused to a session, though its `Serve` says
/// nothing of it. One that asks who sent the request is not: it is told that and judges it itself.
#[test]
fn a_read_that_nobody_judged_is_the_persons() {
    let host = format!("127.0.0.1:{PORT}");
    for asks in [false, true] {
        let serve = Box::new(Keeps(Some(asks)));
        let (hubbed, session) = with_a_session(true, 41, Shown::Open, serve);
        let headers = [("Host", host.as_str()), ("Authorization", &*hubbed.token)];
        let route = reads().find(|route| route.id == "kept-tasks.words");
        let path = route.expect("a route of the contract").example_path();
        let asked = read(&path, &headers);
        let refused = (hubbed.hub).not_the_persons(&asked, b"", Whose::Session(session, 41));
        assert_eq!(refused.is_none(), asks, "asks: {asks}");
    }
}
