//! The connections of the loads of the terminal UI, over the program `hive daemon` of this build
//! ([`crate::served::daemon`]): several loads go over one connection, a daemon that stopped and
//! started again between two loads is found with no word, and an answer without the proof ends a
//! load and its connection.
//!
//! A relay of the test stands between the two where connections are counted. It has a home of its
//! own whose `api.json` names its port with the token and the proof key of the daemon, opens one
//! connection to the daemon for each that it takes, and hands on what comes, with the port of the
//! daemon in the `Host` of each request, which the door asks for.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration as Wait;

use hive::cli::tui::api::Asker;
use hive::daemon::home::{read_api_file, write_api_file};
use hive::daemon::kept::KEPT_FILE;
use hive::daemon::sources::pause;
use hive_api::contract::door::ApiFile;
use hive_api::contract::proof::PROOF;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::process::{Ended, Group};
use hive_testkit::runner::server::Server as _;
use hive_tui::load::{self, Asked, Loaded, Stale};

use crate::served;

/// The most that a test waits for the daemon to serve or to end: a bound for a debug build on a
/// loaded machine, which only a failure reaches.
const WAIT: Wait = Wait::from_secs(90);

/// The pause between two looks whether the daemon that started again wrote its `api.json`, and how
/// many there are at most: 90 s of pauses.
const TICK: Wait = Wait::from_millis(20);
const LOOKS: u32 = 4_500;

/// How many loads are counted.
const LOADS: usize = 6;

/// What the relay counted, and what it does to the answers.
#[derive(Default)]
struct Counted {
    /// The connections that it took.
    connections: AtomicUsize,
    /// The requests that it handed on.
    requests: AtomicUsize,
    /// Whether it takes the proof out of each answer.
    forges: AtomicBool,
}

/// A relay to the daemon of an `api.json`, with a home of its own (the module doc).
struct Relay {
    home: Home,
    port: u16,
    counted: Arc<Counted>,
}

impl Relay {
    /// The relay to the daemon that `to` names.
    fn to(to: &ApiFile) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the relay has a port");
        let port = listener.local_addr().expect("a bound port").port();
        let home = Home::new("relay").expect("a home of the relay");
        let named = ApiFile { port, ..to.clone() };
        write_api_file(home.folder(), &named).expect("the api.json of the relay is written");
        let (counted, daemon) = (Arc::<Counted>::default(), to.port);
        let counts = Arc::clone(&counted);
        thread::spawn(move || {
            while let Ok((client, _)) = listener.accept() {
                counts.connections.fetch_add(1, Ordering::SeqCst);
                let Ok(served) = TcpStream::connect((Ipv4Addr::LOCALHOST, daemon)) else {
                    return;
                };
                let (client, served) = (Arc::new(client), Arc::new(served));
                let (answers, answered) = (Arc::clone(&served), Arc::clone(&client));
                let (asks, says) = (Arc::clone(&counts), Arc::clone(&counts));
                thread::spawn(move || requests(&client, &served, (port, daemon), &asks));
                thread::spawn(move || back(&answers, &answered, &says));
            }
        });
        Self {
            home,
            port,
            counted,
        }
    }

    fn connections(&self) -> usize {
        self.counted.connections.load(Ordering::SeqCst)
    }

    fn requests(&self) -> usize {
        self.counted.requests.load(Ordering::SeqCst)
    }
}

/// Hands the requests of `client` on to the daemon until the client closes. Each is a head with no
/// body, as a look is.
fn requests(
    mut client: &TcpStream,
    mut daemon: &TcpStream,
    (port, to): (u16, u16),
    counted: &Counted,
) {
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while client.read(&mut byte).is_ok_and(|read| read == 1) {
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            counted.requests.fetch_add(1, Ordering::SeqCst);
            let said = String::from_utf8_lossy(&head).replacen(
                &format!("Host: 127.0.0.1:{port}\r\n"),
                &format!("Host: 127.0.0.1:{to}\r\n"),
                1,
            );
            if daemon.write_all(said.as_bytes()).is_err() {
                break;
            }
            head.clear();
        }
    }
    let _ = daemon.shutdown(Shutdown::Write);
}

/// Hands the answers of the daemon back until it closes, without their proofs while the relay
/// forges. The daemon sends the head of an answer in one write, so it comes in one read.
fn back(mut daemon: &TcpStream, mut client: &TcpStream, counted: &Counted) {
    let mut chunk = vec![0; 64 * 1024];
    while let Ok(read @ 1..) = daemon.read(&mut chunk) {
        let said = &mut chunk[..read];
        if counted.forges.load(Ordering::SeqCst)
            && let Some(at) = said
                .windows(PROOF.len())
                .position(|name| name.eq_ignore_ascii_case(PROOF.as_bytes()))
        {
            said[at] = b'x';
        }
        if client.write_all(said).is_err() {
            break;
        }
    }
    let _ = client.shutdown(Shutdown::Write);
}

/// One load of everything, with the inbox, as the loader's thread asks it.
fn loads(asker: &mut Asker) -> Result<Loaded, Asked> {
    let stale = Stale::all();
    let loaded = load::load(asker, &Default::default(), &stale, None)?;
    match load::inbox(asker, &Default::default(), &stale, &loaded) {
        Some(load::Inbox::Unread(why)) => Err(why),
        _ => Ok(loaded),
    }
}

/// `hive daemon` on the home `home`, where another one ran, once it serves.
fn again(group: &mut Group, home: &Path) -> (usize, ApiFile) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    command
        .args(["daemon", "--until-stdin-ends"])
        .env(HOME_VAR, home);
    let place = group
        .start_with("the daemon again", command, Stdio::null(), Stdio::null())
        .expect("the daemon starts again");
    for _ in 0..LOOKS {
        if let Ok(file) = read_api_file(home) {
            return (place, file);
        }
        pause(TICK);
    }
    panic!("the daemon that started again wrote no api.json in {LOOKS} looks");
}

#[test]
fn several_loads_of_the_terminal_ui_go_over_one_connection() {
    let server = served::daemon(&Sample::Export214.folder(), WAIT);
    let relay = Relay::to(&read_api_file(server.home()).expect("the api.json of the daemon"));
    let mut asker = Asker::new(relay.home.folder());
    for load in 1..=LOADS {
        loads(&mut asker).unwrap_or_else(|why| panic!("load {load} is answered: {why:?}"));
    }
    let (connections, requests) = (relay.connections(), relay.requests());
    assert!(
        requests >= 9 * LOADS,
        "each load asks the lists: {requests} requests in {LOADS} loads"
    );
    assert_eq!(
        connections, 1,
        "{connections} connections for the {requests} requests of {LOADS} loads"
    );
}

#[test]
fn a_daemon_that_stopped_and_started_again_between_two_loads_is_found_with_no_word() {
    let mut server = served::daemon(&Sample::Export214.folder(), WAIT);
    let home = server.home().to_owned();
    let first = read_api_file(&home).expect("the api.json of the daemon");
    let mut asker = Asker::new(&home);
    loads(&mut asker).expect("the daemon answers");
    let stopped = server.stop(WAIT).expect("the daemon stops");
    assert_eq!(stopped.ended, Ended::Exit(0), "{stopped:?}");

    let mut group = Group::new();
    let (place, second) = again(&mut group, &home);
    assert_ne!(first, second, "each start draws a token and a key");
    for _ in 0..2 {
        loads(&mut asker).expect("the daemon that started again answers the next load");
    }
    let ended = group.end(place, WAIT).expect("the daemon stops again");
    assert_eq!(ended, Ended::Exit(0));

    // Without the file that keeps its port, the daemon takes one that the system picks.
    std::fs::remove_file(home.join(KEPT_FILE)).expect("the port is forgotten");
    let (place, third) = again(&mut group, &home);
    assert_ne!(second.port, third.port, "the daemon serves at another port");
    loads(&mut asker).expect("the daemon that started again at another port answers");
    group
        .end(place, WAIT)
        .expect("the daemon stops a last time");
    assert_eq!(
        loads(&mut asker).err(),
        Some(Asked::NoDaemon),
        "a kept connection does not hide that no daemon runs"
    );
}

#[test]
fn an_answer_without_the_proof_ends_a_load_and_its_connection() {
    let server = served::daemon(&Sample::Export214.folder(), WAIT);
    let relay = Relay::to(&read_api_file(server.home()).expect("the api.json of the daemon"));
    let mut asker = Asker::new(relay.home.folder());
    loads(&mut asker).expect("the daemon answers through the relay");
    let before = relay.requests();
    relay.counted.forges.store(true, Ordering::SeqCst);
    assert_eq!(
        loads(&mut asker).err(),
        Some(Asked::NotTheDaemon { port: relay.port }),
        "an answer without the proof is not taken, though those before it on the connection proved"
    );
    assert_eq!(
        relay.requests(),
        before + 1,
        "and nothing is asked after it"
    );
    relay.counted.forges.store(false, Ordering::SeqCst);
    loads(&mut asker).expect("the daemon answers again");
    assert_eq!(
        relay.connections(),
        2,
        "the connection of that answer carries no other look"
    );
}
