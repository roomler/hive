//! A daemon of a unit test that starts while a command looks for it, for the commands that find their
//! daemon through [`started`](super::started).
//!
//! The daemon is one of the loopback address, and its word and its `api.json` stand in a home of the test.
//! It answers what the [`Fake`] given answers, once it serves. The waits for it pass by hand
//! ([`by_hand`]), so nobody waits for real, and at each pause the start goes one step on.

use std::cell::Cell;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;

use super::fake::Fake;
use crate::cli::client::WAIT;
use crate::cli::client::testing::{by_hand, said};
use crate::cli::code::Code;
use crate::daemon::home::write_api_file;
use crate::daemon::lock::HomeLock;
use crate::daemon::sources::{Process, process};
use crate::daemon::starting::{STARTING_FILE, Step, Word, write_word};

/// The most that the daemon waits for the rest of a request: far past what it takes.
const REQUEST_WITHIN: Duration = Duration::from_secs(30);

/// What a command told whose wait lasted: one line, at the first look after a second.
fn told_once() -> Vec<(u64, String)> {
    vec![(1000, WAITS.to_owned())]
}

/// The whole wait of a look for a daemon that starts, in milliseconds.
fn whole_wait() -> u64 {
    WAIT.as_secs() * 1000
}

/// What a command says of its wait once it lasted a second.
const WAITS: &str =
    "hive: Hive starts: it has read 40 of its 1800 events. The command waits for it, 10 s at most.";

/// How far the start of a test is, in the words of a command.
pub const HOW_FAR: &str =
    "Hive starts: it has read 40 of its 1800 events. Ask again in a moment.\n";

/// What becomes of a start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goes {
    /// It opens its port at the first pause, and serves at the second.
    Serves,
    /// It opens no port for as long as the command waits.
    OpensNoPort,
    /// It opens its port at the first pause, and answers that it starts for as long as the command waits.
    NeverServes,
    /// Its process ends before it opened a port.
    Dies,
}

/// What a command line did against a daemon that starts.
#[derive(Debug)]
pub struct Ran {
    /// Its code.
    pub code: ExitCode,
    /// What it wrote on its standard output.
    pub output: String,
    /// What it wrote on its standard error.
    pub errors: String,
    /// The requests that the daemon answered while it started, each as `GET /v1/installation`.
    pub before: Vec<String>,
    /// Those that it answered once it served.
    pub asked: Vec<String>,
    /// How long it waited for the daemon, in milliseconds.
    pub waited: u64,
    /// What it told the person of that wait while it lasted, and after how many milliseconds.
    pub told: Vec<(u64, String)>,
}

/// Runs `hive <words>` in a home whose daemon starts, and answers as `daemon` does once it serves.
pub fn ran(goes: Goes, daemon: Fake, words: &[&str]) -> Ran {
    let start = start(goes, daemon, |home| {
        crate::cli::tests::ran(words, Some(home))
    });
    let (code, output, errors) = start.gave;
    Ran {
        code,
        output,
        errors,
        before: start.before,
        asked: start.asked,
        waited: start.waited,
        told: start.told,
    }
}

/// Holds that `hive <words>` waits for a daemon that starts before it sends anything, and says how far the
/// start is where the wait ends first, and that no daemon runs where the start failed. It ends with
/// `no_daemon` where the daemon opened no port, and with 1 where that daemon answered. A wait of more than a
/// second is said in one line while it lasts, but with `--json`. It gives what the
/// command did against a daemon that served in time.
pub fn waits(daemon: impl Fn() -> Fake, words: &[&str], no_daemon: Code) -> Ran {
    let installation = "GET /v1/installation";
    for (goes, code, waited) in [
        (Goes::OpensNoPort, no_daemon, whole_wait()),
        (Goes::NeverServes, Code::Failed, whole_wait()),
        (Goes::Dies, no_daemon, 200),
    ] {
        let ran = ran(goes, daemon(), words);
        assert_eq!(ran.code, code.into(), "{goes:?}: {ran:?}");
        assert_eq!(
            (ran.output.as_str(), ran.waited),
            ("", waited),
            "{goes:?}: {ran:?}"
        );
        let tells = waited == whole_wait() && !words.contains(&"--json");
        let told = if tells { told_once() } else { Vec::new() };
        assert_eq!(ran.told, told, "{goes:?}");
        let says = ran.errors.split_once(": ").map(|(_, says)| says);
        let says = says.unwrap_or_else(|| panic!("{goes:?}: {ran:?}"));
        if goes == Goes::Dies {
            assert!(says.starts_with("No daemon runs in "), "{ran:?}");
        } else {
            assert!(says.starts_with(HOW_FAR), "{goes:?}: {ran:?}");
        }
        let only_looked = ran.before.iter().all(|line| line == installation);
        assert!(only_looked && ran.asked.is_empty(), "{goes:?}: {ran:?}");
        assert_eq!(ran.before.is_empty(), goes != Goes::NeverServes, "{ran:?}");
    }
    let ran = ran(Goes::Serves, daemon(), words);
    assert_eq!(ran.before, [installation], "{ran:?}");
    assert_eq!(
        ran.waited, 400,
        "it waits no longer than the start: {ran:?}"
    );
    assert!(!ran.errors.contains("Hive starts"), "{ran:?}");
    assert!(ran.told.is_empty(), "{ran:?}");
    ran
}

/// What `run` gave in the home of a daemon that starts, and what that daemon heard.
struct Start<T> {
    gave: T,
    before: Vec<String>,
    asked: Vec<String>,
    waited: u64,
    told: Vec<(u64, String)>,
}

/// Does `run` in a home whose daemon starts.
fn start<T>(goes: Goes, daemon: Fake, run: impl FnOnce(&Path) -> T) -> Start<T> {
    let home = Home::new("starts").expect("a home of the test");
    let folder = home.folder().to_owned();
    let lock = HomeLock::take(&folder).expect("the test holds the lock of the home");
    let this = process(std::process::id()).expect("this process");
    let step = Step::Reads { read: 40, of: 1800 };
    write_word(
        &folder,
        &Word {
            process: this,
            step,
        },
    )
    .expect("the word is written");

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
    let port = listener.local_addr().expect("a bound port").port();
    let serves = Arc::new(AtomicBool::new(false));
    let ends = Arc::new(AtomicBool::new(false));
    let (says, heard) = mpsc::channel();
    let serving = {
        let (serves, ends) = (Arc::clone(&serves), Arc::clone(&ends));
        thread::spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                if ends.load(Ordering::SeqCst) {
                    return;
                }
                let now = serves.load(Ordering::SeqCst);
                if let Some(line) = answer(stream, now.then_some(&daemon)) {
                    let _ = says.send((now, line));
                }
            }
        })
    };

    let clock =
        SimulatedClock::new(Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"));
    let began = clock.now();
    let pauses = Cell::new(0_u32);
    let at_a_pause = move || {
        pauses.set(pauses.get() + 1);
        match (goes, pauses.get()) {
            (Goes::Serves | Goes::NeverServes, 1) => write_api_file(
                &folder,
                &ApiFile {
                    api: MAJOR,
                    port,
                    token: Token::from_bytes([7; 32]),
                    proof: key(),
                },
            )
            .expect("api.json is written"),
            (Goes::Serves, 2) => {
                serves.store(true, Ordering::SeqCst);
                std::fs::remove_file(folder.join(STARTING_FILE)).expect("the word goes");
            }
            (Goes::Dies, 1) => {
                // The system made the process of this id at another time, so the one of the word is gone.
                let process = Process {
                    made: this.made + 1,
                    ..this
                };
                write_word(&folder, &Word { process, step }).expect("the word is written");
            }
            _ => {}
        }
    };
    let (gave, told) = by_hand(clock.clone(), at_a_pause, || (run(home.folder()), said()));
    let waited = clock.now().since(began).map_or(0, u64::from);
    ends.store(true, Ordering::SeqCst);
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    serving.join().expect("the daemon of the test ends");
    drop(lock);
    let (asked, before): (Vec<_>, Vec<_>) = heard.iter().partition(|(served, _)| *served);
    let lines = |heard: Vec<(bool, String)>| heard.into_iter().map(|(_, line)| line).collect();
    Start {
        gave,
        before: lines(before),
        asked: lines(asked),
        waited,
        told,
    }
}

/// The proof key of the daemon.
fn key() -> ProofKey {
    ProofKey::from_bytes([8; 32])
}

/// Answers the request of `stream` as `daemon` does, or that the daemon starts where there is none, and gives
/// its method and target. A connection that ends before a byte of a request came asks nothing.
fn answer(mut stream: TcpStream, daemon: Option<&Fake>) -> Option<String> {
    let _ = stream.set_read_timeout(Some(REQUEST_WITHIN));
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|read| read == 1) {
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let line = head.lines().next()?.strip_suffix(" HTTP/1.1")?.to_owned();
    let field = |name: &str| {
        let mut fields = head.lines().filter_map(|line| line.split_once(": "));
        fields.find_map(|(field, value)| field.eq_ignore_ascii_case(name).then_some(value))
    };
    let length = field("Content-Length").and_then(|length| length.parse().ok());
    let _ = stream.read_exact(&mut vec![0; length.unwrap_or(0)]);
    let target = line.split(' ').nth(1).unwrap_or_default();
    let (status, body) = match daemon {
        Some(daemon) => daemon.answer(target).unwrap_or_else(|| {
            let problem =
                r#"{"error":"not_found","message":"None of that.","parameter":null,"cursor":null}"#;
            (404, problem.as_bytes().to_vec())
        }),
        None => {
            let problem = serde_json::json!({
                "error": "busy", "message": HOW_FAR.trim_end(), "parameter": null, "cursor": null,
            });
            (503, problem.to_string().into_bytes())
        }
    };
    let nonce = Nonce::read(field(NONCE)?)?;
    let head = format!(
        "HTTP/1.1 {status} X\r\n{PROOF}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        key().prove(&nonce),
        body.len()
    );
    let _ = stream.write_all(&[head.into_bytes(), body].concat());
    Some(line)
}

mod tests {
    use super::super::{Fault, of_a_start, started};
    use super::*;
    use crate::cli::client::Api as _;

    /// The door waits for a daemon that starts and says how far it is, and one that ended is none.
    #[test]
    fn the_door_waits_for_a_daemon_that_starts_and_no_longer_than_a_look() {
        let door = |goes| start(goes, Fake::new(), |home| started(home).map(|_| ()));
        let served = door(Goes::Serves);
        assert!(served.gave.is_ok(), "{:?}", served.gave);
        assert_eq!(served.waited, 400);
        assert_eq!(served.before, ["GET /v1/installation"]);
        assert_eq!(served.asked, ["GET /v1/installation"]);

        let shut = door(Goes::OpensNoPort);
        let step = Step::Reads { read: 40, of: 1800 };
        assert!(
            matches!(&shut.gave, Err(Fault::Starts { step: at }) if *at == step),
            "{:?}",
            shut.gave
        );
        assert_eq!(shut.waited, whole_wait());

        let busy = door(Goes::NeverServes);
        let Err(fault) = &busy.gave else {
            panic!("the daemon never served");
        };
        assert_eq!(
            (fault.code(), fault.sentence() + "\n"),
            (Code::Failed, HOW_FAR.to_owned())
        );
        assert_eq!(busy.waited, whole_wait(), "one wait in all");

        let gone = door(Goes::Dies);
        assert!(
            matches!(gone.gave, Err(Fault::NoDaemon { .. })),
            "{:?}",
            gone.gave
        );
        assert_eq!((gone.waited, gone.before.len()), (200, 0));
    }

    /// Behind the door nothing waits for a start: where the daemon starts again while the person reads the question,
    /// a request is answered at once that it does. A word that stands beside a daemon that serves, as one that could
    /// not be removed, shuts no door.
    #[test]
    fn behind_the_door_nothing_waits_for_a_start() {
        let daemon = Fake::new().refusing("/v1/runs", 503, "busy");
        let start = start(Goes::Serves, daemon, |home| {
            let client = started(home).expect("the daemon serves");
            let process = process(std::process::id()).expect("this process");
            let step = Step::Opens;
            write_word(home, &Word { process, step }).expect("the word is written");
            let answered = client.get("/v1/runs").expect("the daemon answers");
            assert_eq!(answered.status, 503);
            assert!(started(home).is_ok(), "the daemon serves all the same");
        });
        assert_eq!(start.waited, 400, "the door alone waited");
        assert_eq!(
            start.asked,
            [
                "GET /v1/installation",
                "GET /v1/runs",
                "GET /v1/installation",
            ]
        );
    }

    /// A daemon that starts after a crash holds no port yet that its old `api.json` names, and is said to start.
    #[test]
    fn a_start_beside_an_old_api_json_is_said_as_one() {
        let home = Home::new("starts").expect("a home of the test");
        let no_port = || Fault::NoPort { wait: WAIT };
        let none = of_a_start(no_port(), home.folder());
        assert!(matches!(none, Fault::NoPort { .. }), "{none:?}");
        let process = process(std::process::id()).expect("this process");
        let step = Step::Migrates;
        write_word(home.folder(), &Word { process, step }).expect("the word is written");
        let said = of_a_start(no_port(), home.folder());
        assert!(
            matches!(
                said,
                Fault::Starts {
                    step: Step::Migrates
                }
            ),
            "{said:?}"
        );
        let other = of_a_start(Fault::NotTheDaemon { port: 1 }, home.folder());
        assert!(matches!(other, Fault::NotTheDaemon { .. }), "{other:?}");
    }

    /// The door gives the client of the daemon that serves, also where the `api.json` that it read first was that
    /// of the daemon before, at another port.
    #[test]
    fn the_door_gives_the_client_of_the_file_that_the_daemon_wrote() {
        let home = Home::new("starts").expect("a home of the test");
        let folder = home.folder().to_owned();
        let process = process(std::process::id()).expect("this process");
        let step = Step::Opens;
        write_word(&folder, &Word { process, step }).expect("the word is written");
        let bind = || TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = |of: &TcpListener| of.local_addr().expect("a bound port").port();
        let (before, now) = (bind(), bind());
        let served_at = port(&now);
        let file = |port, proof| ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes([7; 32]),
            proof,
        };
        let old = ProofKey::from_bytes([9; 32]);
        write_api_file(&folder, &file(port(&before), old)).expect("api.json is written");
        let serving = thread::spawn(move || {
            // Another program holds the port of the daemon before, and the daemon writes its own file meanwhile.
            let (stream, _) = before.accept().expect("a connection");
            write_api_file(&folder, &file(served_at, key())).expect("api.json is written");
            let fake = Fake::new();
            answer(stream, Some(&fake));
            let (stream, _) = now.accept().expect("a connection");
            answer(stream, Some(&fake));
        });
        let client = started(home.folder()).expect("the daemon serves");
        serving.join().expect("the daemon of the test ends");
        assert_eq!(client.port(), served_at);
    }

    /// A look says that it waits as a command behind the door does: once in all, also where it waits for the
    /// `api.json` and then for the daemon, and never with `--json`.
    #[test]
    fn a_look_says_once_that_it_waits_and_not_with_json() {
        for goes in [Goes::OpensNoPort, Goes::NeverServes] {
            assert_eq!(
                ran(goes, Fake::new(), &["status"]).told,
                told_once(),
                "{goes:?}"
            );
            let json = ran(goes, Fake::new(), &["status", "--json"]);
            assert_eq!(
                (json.told.len(), json.waited),
                (0, whole_wait()),
                "{goes:?}"
            );
        }
        for goes in [Goes::Serves, Goes::Dies] {
            let ran = ran(goes, Fake::new(), &["status"]);
            assert!(ran.told.is_empty(), "{goes:?}: {ran:?}");
        }
    }
}
