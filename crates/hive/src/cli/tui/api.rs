//! The cockpit's way to ask the API: the client of the command line (`crate::cli::client`), which
//! finds the daemon through `api.json` and takes an answer only where it proves the nonce.
//!
//! The client is found again after an answer of `401`, after a connection that was refused, and
//! after an answer that was not proven: a daemon that restarted listens with a new token, and
//! perhaps at a new port.
//!
//! Only a connection that is not made says that no daemon runs. A read or a write that runs out
//! of its wait says that the daemon does not answer (`not_answered`).
//!
//! Every action of the cockpit is a command of the API, so a call of an extension whose method is
//! `POST` goes as one ([`Client::command`]): under an id of its own in the header
//! `Hive-Command`, and sent once more under the same id where the connection broke before an
//! answer.
//!
//! A call that acts ([`Asker::call`]) is said not to be sent only where that is sure: where no
//! client was found, or where nothing took a connection before the call and no daemon held the lock
//! of the home. From then on the daemon may have read the call, also where a later connection finds
//! no daemon any more, as one that read it and ended: each such end is [`Asked::Broken`], which the
//! cockpit says as not known. So is an answer of `5xx`: a daemon that failed may have taken the call
//! before. A refusal is an answer of `4xx` alone. The client sends a command once more by itself
//! after a first send that broke, and does not say so yet, so a refusal of that second send still
//! reads as a refusal here.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_api::contract::error::Problem;
use hive_tui::cockpit::why;
use hive_tui::extend::Ask;
use hive_tui::load::{Api, Asked};

use crate::cli::client::{Answered, CONNECT_MOST, Client, Commanded, NotTheDaemon};
use crate::daemon::home::{NotOwn, read_api_file};
use crate::daemon::lock::HomeLock;

/// How long a request waits for its answer.
pub const WAIT: Duration = Duration::from_secs(10);

/// The client of the home, found when it is first needed.
pub struct Asker {
    home: PathBuf,
    client: Option<Client>,
    /// How long a request waits for its answer: [`WAIT`].
    wait: Duration,
}

impl Asker {
    /// The asker of the home.
    pub fn new(home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            client: None,
            wait: WAIT,
        }
    }

    /// Makes a call that an extension asked for: a `POST` as a command, and a call of another
    /// method as a plain request. A failure of another kind than [`Asked::Refused`] and
    /// [`Asked::Broken`] says that nothing of it was sent (the module doc).
    pub fn call(&mut self, ask: &Ask) -> Result<(), Asked> {
        if self.client.is_none() {
            self.client = Some(Client::find(&self.home).map_err(|error| not_found(&error))?);
        }
        // The lock is looked at only where nothing listens, since the look takes it for a moment.
        if !listens(&self.home) && !HomeLock::probe(&self.home).unwrap_or(false) {
            self.client = None;
            return Err(Asked::NoDaemon);
        }
        let answered = if ask.method == "POST" {
            self.command(&ask.target, &ask.body)
        } else {
            self.ask(ask.method, &ask.target, &ask.body).map(|_| ())
        };
        answered.map_err(|asked| match asked {
            Asked::Broken(_) => asked,
            // A daemon that started again after it read the call refuses the token of before, and one
            // that failed may have taken the call before it did.
            Asked::Refused { status, .. } if status != 401 && status < 500 => asked,
            Asked::Refused { status, title } if status >= 500 => {
                Asked::Broken(format!("the daemon answered {status}: {title}"))
            }
            asked => Asked::Broken(why(&asked)),
        })
    }

    /// Sends the command `body` to `target`, which is done where the daemon took it (`202`). A
    /// conflict, a refusal and every other answer read as those of a request.
    fn command(&mut self, target: &str, body: &[u8]) -> Result<(), Asked> {
        self.with_client(|client, wait| match client.command(target, body, wait)? {
            Commanded::Accepted(_) => Ok(Ok(())),
            Commanded::Conflict(problem) => Ok(Err(refusal(409, problem))),
            Commanded::Refused(problem) => Ok(Err(refusal(422, problem))),
            Commanded::Other(Answered { status, .. }) if (200..300).contains(&status) => Ok(Err(
                Asked::Broken(format!("its answer of {status} to a command does not read")),
            )),
            Commanded::Other(Answered { status, body }) => Ok(Err(refused(status, &body))),
        })
    }

    /// Asks one request of the daemon, and gives the body of an answer of `2xx`.
    fn ask(&mut self, method: &str, target: &str, body: &[u8]) -> Result<Vec<u8>, Asked> {
        self.with_client(|client, wait| {
            let Answered { status, body } = client.ask(method, target, body, wait)?;
            Ok(if (200..300).contains(&status) {
                Ok(body)
            } else {
                Err(refused(status, &body))
            })
        })
    }

    /// Asks through the client of the home. The client is found where there is none, and dropped
    /// after every failure but a refusal of another status than `401`, so the next request reads
    /// `api.json` again.
    fn with_client<T>(
        &mut self,
        asks: impl FnOnce(&Client, Duration) -> io::Result<Result<T, Asked>>,
    ) -> Result<T, Asked> {
        let client = match self.client.take() {
            Some(client) => client,
            None => Client::find(&self.home).map_err(|error| not_found(&error))?,
        };
        let answered = asks(&client, self.wait)
            .unwrap_or_else(|error| Err(not_answered(&error, &self.home, self.wait)));
        let keeps = match &answered {
            Ok(_) => true,
            Err(Asked::Refused { status, .. }) => *status != 401,
            Err(_) => false,
        };
        if keeps {
            self.client = Some(client);
        }
        answered
    }
}

impl Api for Asker {
    fn get(&mut self, target: &str) -> Result<Vec<u8>, Asked> {
        self.ask("GET", target, b"")
    }
}

/// Why the client was not found: `api.json` that is not the user's own, or no daemon.
pub fn not_found(error: &io::Error) -> Asked {
    match NotOwn::of(error) {
        Some(why) => Asked::NotOwn(why.to_string()),
        None => Asked::NoDaemon,
    }
}

/// Why a connection was not made: nothing listens at the port. Windows says that a connect timed
/// out where nothing listens at a port of the loopback address, so such a timeout reads as no
/// daemon as well.
pub fn not_connected(error: &io::Error) -> Asked {
    match error.kind() {
        io::ErrorKind::ConnectionRefused | io::ErrorKind::TimedOut => Asked::NoDaemon,
        _ => Asked::Broken(error.to_string()),
    }
}

/// Why a request of the home got no answer within `wait`: a server that is not the daemon, a
/// connection that was not made, which says that no daemon runs, a read or a write that ran out of
/// its wait, which says that the daemon does not answer, or a connection that broke.
///
/// A read that runs out of its wait is `WouldBlock` on Linux and macOS, and `TimedOut` on Windows,
/// as a connect that runs out is there. So a `TimedOut` is told apart by a connection made again
/// to the port that `api.json` names: where it is made, something listens, and the request ran out
/// of its wait after its connection; where it is not, no daemon runs.
fn not_answered(error: &io::Error, home: &Path, wait: Duration) -> Asked {
    if let Some(NotTheDaemon { port }) = NotTheDaemon::of(error) {
        return Asked::NotTheDaemon { port };
    }
    match error.kind() {
        io::ErrorKind::WouldBlock => does_not_answer(wait),
        io::ErrorKind::TimedOut if listens(home) => does_not_answer(wait),
        _ => not_connected(error),
    }
}

/// Whether something takes a connection at the port that `api.json` of the home names now.
fn listens(home: &Path) -> bool {
    read_api_file(home).is_ok_and(|file| {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, file.port));
        TcpStream::connect_timeout(&address, CONNECT_MOST).is_ok()
    })
}

/// That the daemon took the request and gave no answer within `wait`.
fn does_not_answer(wait: Duration) -> Asked {
    let within = if wait.subsec_millis() == 0 {
        format!("{} s", wait.as_secs())
    } else {
        format!("{} ms", wait.as_millis())
    };
    Asked::Broken(format!("nothing came within {within}"))
}

/// The refusal of an answer of this status, with the message of its problem where it has one.
fn refused(status: u16, body: &[u8]) -> Asked {
    match serde_json::from_slice::<Problem>(body) {
        Ok(problem) => refusal(status, problem),
        Err(_) => Asked::Refused {
            status,
            title: format!("an answer of {status}"),
        },
    }
}

/// The refusal of this status with the message of its problem.
fn refusal(status: u16, problem: Problem) -> Asked {
    Asked::Refused {
        status,
        title: problem.message,
    }
}

/// The sentence for a failure, as `hive tree` writes it.
pub fn sentence(asked: &Asked, home: &Path) -> String {
    match asked {
        Asked::NoDaemon => "No daemon runs in this home.".to_owned(),
        Asked::NotOwn(why) => format!(
            "The api.json of {} is not this user's own: {why}.",
            home.display()
        ),
        Asked::NotTheDaemon { port } => format!(
            "The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json."
        ),
        Asked::Refused { status, title } => format!("The daemon refused with {status}: {title}."),
        Asked::Broken(why) => format!("The daemon did not answer: {why}."),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::mpsc;

    use hive_api::contract::command::{COMMAND, command_id};
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::write_api_file;

    /// Writes an `api.json` of invented keys that names `port`.
    fn names(home: &Path, port: u16) {
        let file = ApiFile {
            api: 1,
            port,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        };
        write_api_file(home, &file).expect("api.json is written");
    }

    /// A daemon of a test on a port of its own, which the `api.json` of `home` names: it reads one
    /// request whole for each of `answers`, sends its first line, its header [`COMMAND`] and its
    /// body, and answers it with that status and body and the proof of its nonce. `{command}` in a
    /// body stands for the id of the command that it read. A connection that sends nothing is no
    /// request, as the look before a call makes one.
    fn answers(
        home: &Path,
        answers: Vec<(u16, &'static str)>,
    ) -> mpsc::Receiver<(String, Option<String>, String)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        names(home, listener.local_addr().expect("an address").port());
        let (heard, hears) = mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let Some((mut stream, head)) = request(&listener) else {
                    break;
                };
                let field = |name: &str| {
                    head.split("\r\n")
                        .filter_map(|line| line.split_once(": "))
                        .find(|(field, _)| field.eq_ignore_ascii_case(name))
                        .map(|(_, value)| value.to_owned())
                };
                let length = field("Content-Length")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
                let mut sent = vec![0; length];
                let _ = stream.read_exact(&mut sent);
                let command = field(COMMAND);
                let body = body.replace("{command}", command.as_deref().unwrap_or_default());
                let proof = field(NONCE)
                    .and_then(|nonce| Nonce::read(&nonce))
                    .map(|nonce| ProofKey::from_bytes([8; 32]).prove(&nonce))
                    .unwrap_or_default();
                let _ = heard.send((
                    head.lines().next().unwrap_or_default().to_owned(),
                    command,
                    String::from_utf8_lossy(&sent).into_owned(),
                ));
                let answer = format!(
                    "HTTP/1.1 {status} X\r\n{PROOF}: {proof}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        hears
    }

    /// The next connection that sends the head of a request, and that head.
    fn request(listener: &TcpListener) -> Option<(TcpStream, String)> {
        loop {
            let (mut stream, _) = listener.accept().ok()?;
            let _ = stream.set_read_timeout(Some(WAIT));
            let mut head = Vec::new();
            let mut byte = [0; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            if !head.is_empty() {
                return Some((stream, String::from_utf8_lossy(&head).into_owned()));
            }
        }
    }

    /// The body of a `202` of [`answers`].
    const TAKEN: &str = r#"{"command":"{command}","event":"019af463-8f9b-7007-8203-040506070809","cursor":"m1.ab.9"}"#;

    /// The body of a refusal of [`answers`].
    const NO: &str = r#"{"error":"command_refused","message":"No","parameter":null,"cursor":null}"#;

    /// A call of an extension.
    fn an_ask(method: &'static str) -> Ask {
        Ask {
            what: "stop of reviewer".to_owned(),
            method,
            target: "/v1/invented/one/stop".to_owned(),
            body: b"{}".to_vec(),
        }
    }

    #[test]
    fn a_post_of_an_extension_goes_as_a_command_under_an_id_of_its_own() {
        let home = Home::new("tui-api-command").expect("a home");
        let hears = answers(home.folder(), vec![(202, TAKEN), (202, TAKEN)]);
        let mut asker = Asker::new(home.folder());
        let mut ids = Vec::new();
        for _ in 0..2 {
            assert_eq!(asker.call(&an_ask("POST")), Ok(()));
            let (line, command, body) = hears.recv_timeout(WAIT).expect("the daemon heard it");
            assert_eq!(line, "POST /v1/invented/one/stop HTTP/1.1");
            assert_eq!(body, "{}");
            let id = command.expect("a command carries its id");
            assert!(command_id(&id).is_some(), "{id:?} is no id of a command");
            ids.push(id);
        }
        assert_ne!(ids[0], ids[1], "two commands share an id");
    }

    #[test]
    fn a_command_that_the_daemon_did_not_take_reads_as_its_refusal() {
        let home = Home::new("tui-api-refused").expect("a home");
        let _hears = answers(
            home.folder(),
            vec![
                (409, NO),
                (422, NO),
                (404, "none"),
                (501, NO),
                (500, "none"),
                (202, "none"),
            ],
        );
        let mut asker = Asker::new(home.folder());
        for (status, title) in [(409, "No"), (422, "No"), (404, "an answer of 404")] {
            assert_eq!(
                asker.call(&an_ask("POST")),
                Err(Asked::Refused {
                    status,
                    title: title.to_owned()
                })
            );
            assert!(asker.client.is_some(), "{status} keeps the client");
        }
        // A daemon that failed may have taken the call before it did.
        for said in ["501: No", "500: an answer of 500"] {
            assert_eq!(
                asker.call(&an_ask("POST")),
                Err(Asked::Broken(format!("the daemon answered {said}")))
            );
        }
        let unread = asker
            .call(&an_ask("POST"))
            .expect_err("a 202 of no command");
        assert_eq!(
            sentence(&unread, home.folder()),
            "The daemon did not answer: its answer of 202 to a command does not read."
        );
    }

    #[test]
    fn a_call_that_the_daemon_may_have_read_is_not_known_and_never_said_not_to_be_sent() {
        for method in ["POST", "PUT"] {
            let home = Home::new("tui-api-read-and-died").expect("a home");
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
            names(
                home.folder(),
                listener.local_addr().expect("an address").port(),
            );
            // A daemon that reads the call and ends before it answers.
            let (heard, hears) = mpsc::channel();
            std::thread::spawn(move || {
                let read = request(&listener);
                drop(listener);
                let _ = heard.send(read.is_some());
            });
            let mut asker = Asker::new(home.folder());
            let answer = asker.call(&an_ask(method));
            assert_eq!(hears.recv_timeout(WAIT), Ok(true), "the daemon read it");
            assert!(
                matches!(answer, Err(Asked::Broken(_))),
                "{method}: {answer:?}"
            );
            // The next call finds nothing that listens, and none of it goes out.
            assert_eq!(asker.call(&an_ask(method)), Err(Asked::NoDaemon));
        }
        // A daemon that holds the lock of the home and does not listen yet may read the call later.
        let home = Home::new("tui-api-starts").expect("a home");
        let port = {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
            listener.local_addr().expect("an address").port()
        };
        names(home.folder(), port);
        let lock = HomeLock::take(home.folder()).expect("the lock of the home");
        let mut asker = Asker::new(home.folder());
        asker.wait = Duration::from_millis(300);
        let answer = asker.call(&an_ask("POST"));
        assert!(matches!(answer, Err(Asked::Broken(_))), "{answer:?}");
        drop(lock);
        // No `api.json` at all: nothing was sent either.
        let home = Home::new("tui-api-no-file").expect("a home");
        let answer = Asker::new(home.folder()).call(&an_ask("POST"));
        assert_eq!(answer, Err(Asked::NoDaemon));
    }

    #[test]
    fn a_call_that_a_server_of_no_proof_took_or_a_token_of_before_is_not_known() {
        let home = Home::new("tui-api-other").expect("a home");
        let _hears = answers(home.folder(), vec![(401, NO)]);
        let answer = Asker::new(home.folder()).call(&an_ask("POST"));
        assert!(
            matches!(&answer, Err(Asked::Broken(why)) if why.contains("401")),
            "{answer:?}"
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        names(
            home.folder(),
            listener.local_addr().expect("an address").port(),
        );
        std::thread::spawn(move || {
            while let Some((mut stream, _)) = request(&listener) {
                let _ = stream.write_all(b"HTTP/1.1 202 X\r\nContent-Length: 0\r\n\r\n");
            }
        });
        let answer = Asker::new(home.folder()).call(&an_ask("POST"));
        assert!(
            matches!(&answer, Err(Asked::Broken(why)) if why.contains("not the daemon")),
            "{answer:?}"
        );
    }

    #[test]
    fn a_call_of_another_method_goes_as_a_plain_request() {
        let home = Home::new("tui-api-plain").expect("a home");
        let hears = answers(home.folder(), vec![(204, ""), (200, "{}")]);
        let mut asker = Asker::new(home.folder());
        for method in ["PUT", "DELETE"] {
            assert_eq!(asker.call(&an_ask(method)), Ok(()));
            let (line, command, _) = hears.recv_timeout(WAIT).expect("the daemon heard it");
            assert_eq!(line, format!("{method} /v1/invented/one/stop HTTP/1.1"));
            assert_eq!(command, None, "{method} carries no id of a command");
        }
    }

    #[test]
    fn a_daemon_that_takes_the_request_and_never_answers_does_not_answer() {
        let home = Home::new("tui-api-hung").expect("a home");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("an address").port();
        names(home.folder(), port);
        // The server takes every connection, holds it, and answers none.
        let (held, holds) = mpsc::channel();
        std::thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                if held.send(connection).is_err() {
                    break;
                }
            }
        });
        let mut asker = Asker::new(home.folder());
        asker.wait = Duration::from_millis(300);
        let asked = asker.get("/v1/installation");
        assert_eq!(
            asked,
            Err(Asked::Broken("nothing came within 300 ms".to_owned())),
            "a read that runs out of its wait"
        );
        assert_eq!(
            sentence(&asked.expect_err("refused"), home.folder()),
            "The daemon did not answer: nothing came within 300 ms."
        );
        drop(holds);
        assert_eq!(
            does_not_answer(WAIT),
            Asked::Broken("nothing came within 10 s".to_owned())
        );
    }

    #[test]
    fn only_a_connection_that_is_not_made_says_that_no_daemon_runs() {
        let home = Home::new("tui-api-none").expect("a home");
        let port = {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
            listener.local_addr().expect("an address").port()
        };
        names(home.folder(), port);
        let mut asker = Asker::new(home.folder());
        asker.wait = Duration::from_millis(300);
        assert_eq!(asker.get("/v1/installation"), Err(Asked::NoDaemon));
        for kind in [io::ErrorKind::ConnectionRefused, io::ErrorKind::TimedOut] {
            assert_eq!(
                not_answered(&io::Error::from(kind), home.folder(), WAIT),
                Asked::NoDaemon,
                "{kind:?} where nothing listens"
            );
        }
        assert_eq!(
            not_answered(
                &io::Error::from(io::ErrorKind::WouldBlock),
                home.folder(),
                WAIT
            ),
            Asked::Broken("nothing came within 10 s".to_owned()),
            "a read that runs out of its wait on Linux and macOS"
        );
    }
}
