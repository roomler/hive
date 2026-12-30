//! The wait of a request of the binary (D15, D16): a server at the port of `api.json` that
//! dribbles its answer, or that takes the request and answers nothing, holds a look no longer than
//! the one wait of its request, `client::WAIT`, and the look ends with 1 and a sentence of the
//! command line's own.
//!
//! Each server is a thread of the test on a port that the system hands out. Its pauses are waits on
//! a channel that nothing sends on, the bound of a socket by another name, and the test waits for
//! the binary within a bound far past its wait, after which it ends it.
//!
//! A look that waits for a daemon that starts says so on its standard error while it waits: the daemon is the
//! word of the test's own process, and the test takes it back once it read that line.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive::cli::client::WAIT;
use hive::daemon::home::write_api_file;
use hive::daemon::sources::process;
use hive::daemon::starting::{STARTING_FILE, Step, Word, write_word};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::proof::ProofKey;
use hive_testkit::runner::home::Home;

use super::hive;

/// How long a test waits for the binary: its one wait, the retry of a look whose connection closed
/// before its answer, and far more.
const BOUND: Duration = Duration::from_secs(25);

/// Writes an `api.json` that names `port` into `home`.
fn api_file(home: &Path, port: u16) {
    write_api_file(
        home,
        &ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        },
    )
    .expect("api.json is written");
}

#[test]
fn a_look_says_on_the_standard_error_that_it_waits_for_a_start() {
    let home = Home::new("cli-client").expect("a home of the test");
    let process = process(std::process::id()).expect("this process");
    let step = Step::Reads { read: 40, of: 1800 };
    write_word(home.folder(), &Word { process, step }).expect("the word is written");
    let mut child = hive()
        .arg("status")
        .env("HIVE_HOME", home.folder())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let errors = child.stderr.take().expect("the standard error is a pipe");
    let (says, heard) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(errors).lines() {
            let _ = says.send(line.expect("a line is text"));
        }
    });
    let waits = heard
        .recv_timeout(BOUND)
        .expect("the look says that it waits");
    assert_eq!(
        waits,
        "hive: Hive starts: it has read 40 of its 1800 events. The command waits for it, 10 s at most."
    );
    std::fs::remove_file(home.folder().join(STARTING_FILE)).expect("the word goes");
    let ends = heard.recv_timeout(BOUND).expect("the look ends");
    assert!(
        ends.starts_with("hive status: No daemon runs in the home "),
        "{ends}"
    );
    reader.join().expect("the errors end");
    assert_eq!(child.wait().expect("the binary ends").code(), Some(3));
}

/// What `child` ended with within `within`: its code and its standard error, or `None` where it
/// still runs, in which case it is ended.
fn ended_within(mut child: Child, within: Duration) -> Option<(Option<i32>, String)> {
    let mut errors = child.stderr.take().expect("the standard error is a pipe");
    let (says, heard) = mpsc::channel();
    let id = child.id();
    let waiter = thread::spawn(move || {
        let mut said = String::new();
        let _ = errors.read_to_string(&mut said);
        let status = child.wait();
        let _ = says.send((status.ok().and_then(|status| status.code()), said));
    });
    match heard.recv_timeout(within) {
        Ok(ended) => {
            let _ = waiter.join();
            Some(ended)
        }
        Err(_) => {
            // The waiter holds the child, so it is ended by its id.
            #[cfg(windows)]
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/PID", &id.to_string()])
                .output();
            #[cfg(not(windows))]
            let _ = std::process::Command::new("kill")
                .args(["-9", &id.to_string()])
                .output();
            None
        }
    }
}

/// A pause of a server thread: a wait on a channel that nothing sends on.
fn pause(wait: Duration) {
    let (_keep, never) = mpsc::channel::<()>();
    let _ = never.recv_timeout(wait);
}

/// `hive runs` in `home`, its standard error in a pipe.
fn runs(home: &Path) -> Child {
    hive()
        .arg("runs")
        .env("HIVE_HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts")
}

/// The sentence of a look whose request ran out of its wait, at `port`.
fn silent(port: u16) -> String {
    format!(
        "hive runs: The daemon at 127.0.0.1:{port} did not answer within {} s.\n",
        WAIT.as_secs()
    )
}

#[test]
fn a_server_that_dribbles_its_answer_holds_a_look_no_longer_than_its_wait() {
    let home = Home::new("cli-dribble").expect("a home of the test");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("a port").port();
    api_file(home.folder(), port);
    thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            thread::spawn(move || {
                let mut head = [0; 1024];
                let _ = stream.read(&mut head);
                // A byte every half second, for a minute: no read alone waits long.
                for _ in 0..120 {
                    if stream.write_all(b"a").is_err() {
                        return;
                    }
                    pause(Duration::from_millis(500));
                }
            });
        }
    });
    let ended = ended_within(runs(home.folder()), BOUND).unwrap_or_else(|| {
        panic!(
            "hive runs still waits after {BOUND:?} on a server that dribbles a byte every half second: one deadline of {WAIT:?} bounds a request"
        )
    });
    assert_eq!(ended, (Some(1), silent(port)));
}

#[test]
fn a_server_that_takes_the_request_and_never_answers_ends_a_look_with_1() {
    let home = Home::new("cli-silent").expect("a home of the test");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("a port").port();
    api_file(home.folder(), port);
    thread::spawn(move || {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept() {
            held.push(stream);
        }
    });
    let ended = ended_within(runs(home.folder()), BOUND)
        .unwrap_or_else(|| panic!("hive runs still waits after {BOUND:?}"));
    assert_eq!(
        ended,
        (Some(1), silent(port)),
        "the daemon took the request and did not answer within its wait: code 1, said in the command line's own words"
    );
}
