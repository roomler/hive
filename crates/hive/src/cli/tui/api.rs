//! The cockpit's way to ask the API: the client of the command line (`crate::cli::client`), which
//! finds the daemon through `api.json` and takes an answer only where it proves the nonce.
//!
//! The client is found again after an answer of `401`, after a connection that was refused, and
//! after an answer that was not proven: a daemon that restarted listens with a new token, and
//! perhaps at a new port.
//!
//! Only a connection that is not made says that no daemon runs. A read or a write that runs out
//! of its wait says that the daemon does not answer (`not_answered`).

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_api::contract::error::Problem;
use hive_tui::extend::Ask;
use hive_tui::load::{Api, Asked};

use crate::cli::client::{Answered, CONNECT_MOST, Client, NotTheDaemon};
use crate::daemon::home::{NotOwn, read_api_file};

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

    /// Makes a call that an extension asked for.
    pub fn call(&mut self, ask: &Ask) -> Result<(), Asked> {
        self.ask(ask.method, &ask.target, &ask.body).map(|_| ())
    }

    /// Asks one request of the daemon, and gives the body of an answer of `2xx`. The client is
    /// found where there is none, and dropped after every failure but a refusal of another status
    /// than `401`, so the next request reads `api.json` again.
    fn ask(&mut self, method: &str, target: &str, body: &[u8]) -> Result<Vec<u8>, Asked> {
        let client = match self.client.take() {
            Some(client) => client,
            None => Client::find(&self.home).map_err(|error| not_found(&error))?,
        };
        let asked = match client.ask(method, target, body, self.wait) {
            Ok(Answered { status, body }) if (200..300).contains(&status) => {
                self.client = Some(client);
                return Ok(body);
            }
            Ok(Answered { status, body }) => refused(status, &body),
            Err(error) => not_answered(&error, &self.home, self.wait),
        };
        if matches!(asked, Asked::Refused { status, .. } if status != 401) {
            self.client = Some(client);
        }
        Err(asked)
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
    let title = serde_json::from_slice::<Problem>(body)
        .map(|problem| problem.message)
        .unwrap_or_else(|_| format!("an answer of {status}"));
    Asked::Refused { status, title }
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
    use std::net::TcpListener;
    use std::sync::mpsc;

    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::ProofKey;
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
