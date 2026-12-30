//! What `hive events --follow` says of a stream that the daemon refuses.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::sync::mpsc;

use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
use hive_testkit::runner::home::Home;
use hive_tui::live::PATH;

use super::follow::{Ended, Follower, Step, follow, why};
use super::testing::mock;
use crate::cli::code::Code;
use crate::cli::look;
use crate::cli::out::text::printable;
use crate::cli::out::{Out, Style};
use crate::daemon::home::write_api_file;

/// A daemon at the port of the `api.json` of `home` that says what it is and refuses every other request
/// with the status and the body that `says` gives for its target, until its process ends. It gives what it was
/// asked.
fn refusing(
    home: &Path,
    says: impl Fn(&str) -> (u16, String) + Send + 'static,
) -> mpsc::Receiver<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = [8; 32];
    let file = ApiFile {
        api: hive_api::contract::MAJOR,
        port: listener.local_addr().expect("an address").port(),
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes(key),
    };
    write_api_file(home, &file).expect("api.json is written");
    let (asks, asked) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let (mut head, mut byte) = (Vec::new(), [0; 1]);
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            let Some(target) = head.split(' ').nth(1) else {
                continue;
            };
            let nonce = head.lines().filter_map(|line| line.split_once(": "));
            let nonce = nonce
                .filter(|(name, _)| name.eq_ignore_ascii_case(NONCE))
                .find_map(|(_, nonce)| Nonce::read(nonce));
            let proof = ProofKey::from_bytes(key).prove(&nonce.expect("a nonce"));
            let (status, body) = if target == "/v1/installation" {
                (200, look::fake::installation("UTC").to_string())
            } else {
                let _ = asks.send(target.to_owned());
                says(target)
            };
            let _ = stream.write_all(
                format!(
                    "HTTP/1.1 {status} X\r\n{PROOF}: {proof}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .as_bytes(),
            );
        }
    });
    asked
}

/// What `hive events --follow` of the stream at `target` ends with and says.
fn followed(home: &Path, target: &str) -> (Code, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut out = Out::new(&mut output, Style::PLAIN);
    let code = follow(
        home,
        target,
        Follower::new(None, false),
        &mut out,
        &mut errors,
        &|_| panic!("a refusal at the start is not waited out"),
    );
    assert_eq!(output, b"");
    (code, String::from_utf8(errors).expect("a text"))
}

/// The reader of the stream gives the status alone, so the words are those of a page of the log, which is
/// asked for once and narrowed as the stream was. The code stays that of the status.
#[test]
fn a_stream_that_is_refused_ends_with_the_words_of_the_daemon() {
    const WHY: &str = "Only the person reads the events.\u{1b}[2J Read them elsewhere.";
    for (target, page) in [
        (PATH, "/v1/events?limit=1"),
        (
            "/v1/events/live?kind=run.started",
            "/v1/events?kind=run.started&limit=1",
        ),
    ] {
        let home = Home::new("cli").expect("a home of the test");
        let asked = refusing(home.folder(), |_| {
            let problem = Problem::new(ErrorCode::OriginRefused, WHY);
            (403, serde_json::to_string(&problem).expect("it is JSON"))
        });
        let (code, said) = followed(home.folder(), target);
        assert_eq!(code, Code::Failed, "{said}");
        assert_eq!(
            said,
            format!(
                "hive events: The daemon refused with 403 origin_refused: {}\n",
                printable(WHY)
            )
        );
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), [target, page]);
    }
}

/// An answer that holds no problem is said with its number, and so is a refusal of the stream alone, whose
/// problem nobody has: the page is answered, or refused with another number and so for another reason.
#[test]
fn a_refusal_without_a_problem_that_reads_is_said_with_its_number() {
    let home = Home::new("cli").expect("a home of the test");
    let _asked = refusing(home.folder(), |_| (403, "no problem".to_owned()));
    let number = |status| format!("hive events: The daemon refused the stream with {status}.\n");
    assert_eq!(followed(home.folder(), PATH), (Code::Failed, number(403)));
    let home = Home::new("cli").expect("a home of the test");
    let _asked = refusing(home.folder(), |target| {
        let problem = Problem::new(ErrorCode::Internal, "The log does not read.");
        let status = if target == PATH { 403 } else { 500 };
        (status, serde_json::to_string(&problem).expect("it is JSON"))
    });
    assert_eq!(followed(home.folder(), PATH), (Code::Failed, number(403)));
    let home = Home::new("cli").expect("a home of the test");
    let _api = mock("seed", home.folder());
    for status in [403, 404] {
        let step = why(home.folder(), PATH, Ended::Refused(status));
        assert!(
            matches!(&step, Step::Ended(Ended::Refused(same)) if *same == status),
            "the page is answered: {step:?}"
        );
    }
}

/// Before the mock server, which reads no such run: a refusal of another number than 403, with its own code.
#[test]
fn a_stream_of_words_that_do_not_read_says_so_and_ends_with_2() {
    let home = Home::new("cli").expect("a home of the test");
    let _api = mock("seed", home.folder());
    let (code, said) = followed(home.folder(), &format!("{PATH}?run=no-id"));
    assert_eq!(code, Code::Words, "{said}");
    assert!(
        said.starts_with("hive events: The daemon refused with 400 bad_parameter: "),
        "{said}"
    );
}
