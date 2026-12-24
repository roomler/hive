//! A stop and a pause that a daemon takes, from the words of the command line to the log: the
//! client of the command line ([`Client`]) sends each over a socket, and the hub of the daemon
//! answers it, with the setting steer on, which no daemon of this build turns on yet. The hub is
//! the daemon's own: its door, its ledger of the commands, which reads the header `Hive-Command`,
//! and its writer. What stands in are the socket, which hands each request to the hub as it came
//! and adds the proof of its nonce, and the part `launched`: a part that holds a session holds a
//! process of a harness (`tests/launched/part.rs` drives that one), so [`Sessions`] records a
//! command as the part's commands do, and acts on nothing.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_api::contract::MAJOR;
use hive_api::contract::command::{COMMAND, command_id};
use hive_api::contract::door::{ApiFile, Reached, Token};
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::path_value;
use hive_api::server::{Answer, Asking, refuse};
use hive_core::event::session::{Ended, Interrupted};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, RANDOM_BYTES, RunId, SessionId};
use hive_core::spine::EndCause;
use hive_testkit::runner::home::Home;
use serde_json::Value;

use super::{SESSION, ran};
use crate::cli::client::Client;
use crate::cli::code::Code;
use crate::daemon::home::write_api_file;
use crate::daemon::hub::Hub;
use crate::daemon::hub::testing::{Hubbed, hub_with};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Reply, Serving};

/// The bound of each step of a socket of the test.
const WAIT: Duration = Duration::from_secs(30);

/// The commands of a session that a daemon holds: each is recorded by the event that the part
/// `launched` records it with (`daemon/launched/commands.rs`).
struct Sessions;

impl Serve for Sessions {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Sessions]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let Reached::Credential { route, params, .. } = asking.passed.reach() else {
            panic!("a command of a session takes a credential");
        };
        let session = path_value::<SessionId>(&params, "session").expect("the id of a session");
        let data = match route.id {
            "sessions.stop" => Data::SessionEnded(Ended {
                cause: EndCause::Stopped {},
                harness_id: None,
            }),
            "sessions.interrupt" => Data::SessionInterrupted(Interrupted {}),
            other => panic!("hive steer asks no {other}"),
        };
        let at = serving.state.at;
        // One event for each route, by an invented draw.
        let id = EventId::new(at, [route.id.len() as u8; RANDOM_BYTES]);
        let event = Event::new(EventFields {
            id,
            at,
            node: serving.state.installation.node,
            source: Source::Hive,
            run: Some(RunId::new(at, [1; RANDOM_BYTES])),
            agent: Some(AgentId::new(at, [2; RANDOM_BYTES])),
            session: Some(session),
            turn: None,
            actor: serving.actor.cloned(),
            data,
        })
        .expect("the record of a command");
        let text = serde_json::to_string(&event).expect("an event writes");
        Reply::Command(Command::new(
            move |writing| {
                writing.writer().append(vec![text])?;
                // The writer's own view holds what it wrote, at its position.
                let mut read = None;
                writing.view(&mut |reader| {
                    read = Some(reader.get(uuid::Uuid::from_bytes(*id.as_bytes())))
                });
                let stored = read.expect("the view is read")?;
                let at = stored.expect("the event is in the log").position;
                Ok(Decided::Recorded { event: id, at })
            },
            refuse(hive_api::contract::error::ErrorCode::CommandConflict),
        ))
    }
}

/// One request that the hub was handed: its method, its path, and its header `Hive-Command`.
struct Heard {
    method: String,
    path: String,
    command: Option<String>,
}

/// The hub of a daemon whose setting steer is `steer`, which holds the sessions of [`Sessions`].
fn hubbed(steer: bool) -> Hubbed {
    let mut hubbed = hub_with(7, move |mut parts, _| {
        parts.door.steer = steer;
        Hub::new(parts)
    });
    hubbed
        .hub
        .serving_in_place_of_the_server(Box::new(Sessions));
    hubbed
}

/// The proof key of the daemon of a test.
fn proof() -> ProofKey {
    ProofKey::from_bytes([8; 32])
}

/// What `api.json` says of a daemon of a test at `port`, with the token of the hub of a test
/// (`hub_with`).
pub(super) fn api_file(port: u16) -> ApiFile {
    ApiFile {
        api: MAJOR,
        port,
        token: Token::from_bytes([7; 32]),
        proof: proof(),
    }
}

/// A request that a client sent on a connection.
pub(super) struct Taken {
    pub(super) method: String,
    /// The path with its query.
    pub(super) target: String,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
    /// The proof of its nonce.
    pub(super) proven: String,
}

impl Taken {
    /// The value of the header `name`.
    fn field(&self, name: &str) -> Option<&str> {
        field(&self.headers, name)
    }
}

fn field<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(field, _)| field.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// The request that comes on `stream`, or `None` where the client only looked whether something
/// listens, and left.
pub(super) fn take(stream: &mut TcpStream) -> Option<Taken> {
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).expect("a head whole") == 0 {
            assert!(head.is_empty(), "a head whole");
            return None;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).expect("a head in ASCII");
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (
        first.next().expect("a method").to_owned(),
        first.next().expect("a target").to_owned(),
    );
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    let length = field(&headers, "Content-Length").map_or(0, |n| n.parse().expect("a length"));
    let mut body = vec![0; length];
    stream.read_exact(&mut body).expect("a body whole");
    let proven = field(&headers, NONCE)
        .and_then(Nonce::read)
        .map(|nonce| proof().prove(&nonce))
        .expect("the client sends a nonce");
    Some(Taken {
        method,
        target,
        headers,
        body,
        proven,
    })
}

/// Writes `answer` to `stream` with the proof `proven`, and ends the connection.
pub(super) fn write(stream: &mut TcpStream, answer: Answer, proven: &str) {
    let Answer {
        status,
        headers,
        body,
    } = answer;
    let mut head = format!(
        "HTTP/1.1 {status} X\r\n{PROOF}: {proven}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).expect("the head goes");
    stream.write_all(&body).expect("the body goes");
}

/// Serves `requests` requests of the client of `home` from the hub `hubbed`, one connection each,
/// and gives the hub back with what it was handed.
fn serve(home: &Home, mut hubbed: Hubbed, requests: usize) -> JoinHandle<(Hubbed, Vec<Heard>)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the loopback");
    let port = listener.local_addr().expect("an address").port();
    write_api_file(home.folder(), &api_file(port)).expect("api.json is written");
    thread::spawn(move || {
        let mut heard = Vec::new();
        for _ in 0..requests {
            let (mut stream, _) = listener.accept().expect("the client connects");
            let taken = take(&mut stream).expect("the client asks");
            // `ask` names the host of the hub of a test and the bearer: the rest goes as it came.
            let more: Vec<(&str, &str)> = taken
                .headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .filter(|(name, _)| {
                    !name.eq_ignore_ascii_case("Host")
                        && !name.eq_ignore_ascii_case("Authorization")
                })
                .collect();
            let bearer = taken.field("Authorization").unwrap_or_default();
            let answer = hubbed.ask(&taken.method, &taken.target, bearer, &more, &taken.body);
            write(&mut stream, answer, &taken.proven);
            heard.push(Heard {
                command: taken.field(COMMAND).map(str::to_owned),
                method: taken.method,
                path: taken.target,
            });
        }
        (hubbed, heard)
    })
}

#[test]
fn the_hub_takes_a_stop_and_a_pause_each_under_an_id_of_its_own_and_records_them_by_the_person() {
    let home = Home::new("steer-hub").expect("a home");
    // A look at the installation and a command for each of the two.
    let served = serve(&home, hubbed(true), 4);
    let client = Client::find(home.folder()).expect("the daemon of the test");
    let pause = ran(&client, &["steer", "pause", SESSION], b"");
    let stop = ran(&client, &["steer", "stop", SESSION], b"yes\n");
    let (hubbed, heard) = served.join().expect("the daemon of the test ends");

    let events: Vec<Value> = hubbed
        .texts()
        .iter()
        .map(|text| serde_json::from_str(text).expect("an event reads"))
        .collect();
    assert_eq!(events.len(), 2, "each command is recorded once: {events:?}");
    for (ran, event, kind) in [
        (&pause, &events[0], "session.interrupted"),
        (&stop, &events[1], "session.ended"),
    ] {
        assert_eq!(ran.code, Code::Done, "{kind}: {}", ran.errors);
        assert_eq!(event["kind"], kind);
        assert_eq!(event["session"], SESSION);
        assert_eq!(event["actor"]["kind"], "person", "{event}");
        let id = event["id"].as_str().expect("the id of an event");
        assert!(
            ran.output.contains(&format!("recorded as the event {id},")),
            "the command names the event that the log holds: {}",
            ran.output
        );
    }

    let commands: Vec<&Heard> = heard
        .iter()
        .filter(|heard| heard.method == "POST")
        .collect();
    let paths: Vec<&str> = commands.iter().map(|heard| heard.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            format!("/v1/sessions/{SESSION}/interrupt"),
            format!("/v1/sessions/{SESSION}/stop")
        ]
    );
    let ids: Vec<_> = commands
        .iter()
        .map(|heard| {
            let id = heard.command.as_deref().expect("a command carries its id");
            command_id(id).unwrap_or_else(|| panic!("{id:?} is no id of a command"))
        })
        .collect();
    assert_ne!(ids[0], ids[1], "two commands share an id");
}

#[test]
fn the_hub_refuses_both_at_its_door_while_the_setting_steer_is_off_and_records_nothing() {
    let home = Home::new("steer-hub-off").expect("a home");
    let served = serve(&home, hubbed(false), 4);
    let client = Client::find(home.folder()).expect("the daemon of the test");
    for words in [
        &["steer", "pause", SESSION][..],
        &["steer", "stop", SESSION, "--yes"],
    ] {
        let ran = ran(&client, words, b"");
        assert_eq!(ran.code, Code::Failed);
        assert!(ran.errors.contains("422 command_refused"), "{}", ran.errors);
    }
    let (hubbed, _) = served.join().expect("the daemon of the test ends");
    assert!(
        hubbed.texts().is_empty(),
        "a refused command wrote an event"
    );
}
