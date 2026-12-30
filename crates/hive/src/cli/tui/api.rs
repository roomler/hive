//! The cockpit's way to ask the API: the client of the command line (`crate::cli::client`), which
//! finds the daemon through `api.json` and takes an answer only where it proves the nonce.
//!
//! The reads ([`Api::get`]) of an [`Asker`] go over one connection that is kept from one load to the
//! next ([`Keeping`]). A load opens a new one only where the daemon closed the last, as it does
//! after two idle minutes, where it needs the room and as it stops, or where an answer did not let
//! it stand. The thread that loads and the one that reads for a panel, a field or an extension hold an
//! asker each, so an open terminal UI keeps two such connections at most. A call that acts goes on a
//! connection of its own.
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
//! A call that acts ([`Asker::records`]) is said not to be sent only where that is sure: where no
//! client was found, or where nothing took a connection before the call and the daemon said that it
//! starts, or none held the lock of the home. From then on the daemon may have read the call, also
//! where a later connection finds no daemon any more, as one that read it and ended: each such end
//! is [`Undone::NotKnown`]. So is an answer of `5xx`, since a daemon that failed may have taken the
//! call before, and so is any answer but `202` to the second send of a command ([`Unsure`]). A
//! refusal is an answer of `4xx` alone, but `401`, and to a first send.
//!
//! A daemon reads its events as it starts, which may take minutes, and says so in a file of its home
//! ([`starting`]). Until its start has gone on for a while it takes no connection, and from then on its
//! front (`daemon/listen/front.rs`) answers every request with `503 busy` and takes nothing. So a
//! `503` that comes while one process says that it starts, before the call and after the answer, is
//! the front's, and says that nothing was taken, of a second send as well. With no such word on both
//! sides it is an answer of a daemon that failed. While the daemon starts, a request is said to find
//! that, and not that no daemon runs.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_api::contract::command::Accepted;
use hive_api::contract::error::Problem;
use hive_tui::cockpit::{Undone, why};
use hive_tui::extend::Ask;
use hive_tui::load::{Api, Asked};

use crate::cli::client::{
    Answered, CONNECT_MOST, Client, Commanded, Keeping, NotTheDaemon, Unsure,
};
use crate::daemon::home::{NotOwn, read_api_file};
use crate::daemon::lock::HomeLock;
use crate::daemon::starting::{self, Step, Word};

/// How long a request waits for its answer.
pub const WAIT: Duration = Duration::from_secs(10);

/// The first words of what is said in the place of an answer while the daemon of the home starts.
const STARTS: &str = "Hive starts, and answers once it has read its events";

/// How a request ended that was not done.
struct Ended {
    asked: Asked,
    /// Whether that is the answer to the second send of a command, whose first brought none.
    again: bool,
}

impl From<Asked> for Ended {
    fn from(asked: Asked) -> Self {
        Self {
            asked,
            again: false,
        }
    }
}

/// The client of the home, found when it is first needed, and the connection that it keeps for its
/// reads.
pub struct Asker {
    home: PathBuf,
    client: Option<Keeping>,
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

    /// The end of such a call, without what records it.
    #[cfg(test)]
    pub fn call(&mut self, ask: &Ask) -> Result<(), Undone> {
        self.records(ask).map(|_| ())
    }

    /// Makes a call that an extension asked for: a `POST` as a command, and a call of another
    /// method as a plain request. The module doc says how each end is told. Of a command that the daemon took it gives
    /// what the daemon says of it: the event that records it.
    pub fn records(&mut self, ask: &Ask) -> Result<Option<Accepted>, Undone> {
        let before = starting::word(&self.home);
        if self.client.is_none() {
            let found = Client::find(&self.home).map_err(|error| self.not_sent(&not_found(&error)));
            self.client = Some(Keeping::new(found?));
        }
        // The lock is looked at only where nothing listens and nothing says that it starts, since the
        // look takes it for a moment.
        if !listens(&self.home)
            && (before.is_some() || !HomeLock::probe(&self.home).unwrap_or(false))
        {
            self.client = None;
            return Err(self.not_sent(&Asked::NoDaemon));
        }
        let answered = if ask.method == "POST" {
            self.command(&ask.target, &ask.body).map(Some)
        } else {
            self.ask(|client, wait| {
                client
                    .client()
                    .ask(ask.method, &ask.target, &ask.body, wait)
            })
            .map(|_| None)
            .map_err(Ended::from)
        };
        answered.map_err(|Ended { asked, again }| {
            if let Some(word) = of_the_front(&asked, before, starting::word(&self.home)) {
                return Undone::NotSent(starts(&word));
            }
            match if again { second(&asked) } else { asked } {
                Asked::Broken(why) => Undone::NotKnown(why),
                // A daemon that started again after it read the call refuses the token of before, and
                // one that failed may have taken the call before it did.
                Asked::Refused { status: 409, title } => Undone::Conflict(title),
                Asked::Refused { status, title } if status != 401 && status < 500 => {
                    Undone::Refused(status, title)
                }
                Asked::Refused { status, title } => Undone::NotKnown(answered_with(status, &title)),
                asked => Undone::NotKnown(why(&asked)),
            }
        })
    }

    /// Why a call was not sent.
    fn not_sent(&self, asked: &Asked) -> Undone {
        let word = starting::word(&self.home).filter(|_| *asked == Asked::NoDaemon);
        Undone::NotSent(word.map_or_else(|| why(asked), |word| starts(&word)))
    }

    /// Sends the command `body` to `target`, which is done where the daemon took it (`202`). A
    /// conflict, a refusal and every other answer read as those of a request.
    fn command(&mut self, target: &str, body: &[u8]) -> Result<Accepted, Ended> {
        let mut again = false;
        self.with_client(
            |client, wait| match client.client().command(target, body, wait) {
                Ok(commanded) => Ok(taken(commanded)),
                Err(error) => match Unsure::of(&error) {
                    Some(unsure) => {
                        again = true;
                        Ok(taken(unsure.said.clone()))
                    }
                    None => Err(error),
                },
            },
        )
        .map_err(|asked| Ended { asked, again })
    }

    /// Asks the daemon one request, which `asks` makes, and gives the body of an answer of `2xx`.
    fn ask(
        &mut self,
        asks: impl FnOnce(&mut Keeping, Duration) -> io::Result<Answered>,
    ) -> Result<Vec<u8>, Asked> {
        self.with_client(|client, wait| {
            let Answered { status, body } = asks(client, wait)?;
            Ok(if (200..300).contains(&status) {
                Ok(body)
            } else {
                Err(refused(status, &body))
            })
        })
    }

    /// Asks through the client of the home. The client is found where there is none, and dropped,
    /// with the connection that it keeps, after every failure but a refusal of another status than
    /// `401`, so the next request reads `api.json` again.
    fn with_client<T>(
        &mut self,
        asks: impl FnOnce(&mut Keeping, Duration) -> io::Result<Result<T, Asked>>,
    ) -> Result<T, Asked> {
        let mut client = match self.client.take() {
            Some(client) => client,
            None => Client::find(&self.home)
                .map(Keeping::new)
                .map_err(|error| not_found(&error))?,
        };
        let answered = asks(&mut client, self.wait)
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
        let before = starting::word(&self.home);
        let answered = self.ask(|client, wait| client.look(target, wait));
        answered.map_err(|asked| {
            let now = starting::word(&self.home);
            let word = match asked {
                Asked::NoDaemon => now,
                _ => of_the_front(&asked, before, now),
            };
            word.map_or(asked, |word| Asked::Broken(starts(&word)))
        })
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

/// The word of the start whose front gave this answer and took nothing (the module doc): `before` is
/// the word that stood before the request, and `after` the one after its answer.
fn of_the_front(asked: &Asked, before: Option<Word>, after: Option<Word>) -> Option<Word> {
    let busy = matches!(asked, Asked::Refused { status: 503, .. });
    let one = before?.process == after?.process;
    after.filter(|_| busy && one)
}

/// That the daemon starts, and how far it is where its word says that.
fn starts(word: &Word) -> String {
    match word.step {
        Step::Other => STARTS.to_owned(),
        step => format!("{STARTS}: {step}"),
    }
}

/// What the daemon says of a command that it took, or why it did not take it.
fn taken(commanded: Commanded) -> Result<Accepted, Asked> {
    Err(match commanded {
        Commanded::Accepted(accepted) => return Ok(accepted),
        Commanded::Conflict(problem) => refusal(409, problem),
        Commanded::Refused(problem) => refusal(422, problem),
        Commanded::Other(Answered { status, .. }) if (200..300).contains(&status) => {
            Asked::Broken(format!("its answer of {status} to a command does not read"))
        }
        Commanded::Other(Answered { status, body }) => refused(status, &body),
    })
}

/// What is said of a command whose first send brought no answer, and whose second brought `asked`,
/// which says nothing of the first.
fn second(asked: &Asked) -> Asked {
    let said = match asked {
        Asked::Refused { status, title } => answered_with(*status, title),
        Asked::Broken(why) => why.clone(),
        asked => why(asked),
    };
    Asked::Broken(format!(
        "it brought no answer, and when it was sent again, {said}"
    ))
}

/// That the daemon answered with this status and these words.
fn answered_with(status: u16, title: &str) -> String {
    format!("the daemon answered {status}: {title}")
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
    use hive_api::contract::door::{API_FILE, ApiFile, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::write_api_file;
    use crate::daemon::lock::LOCK_FILE;
    use crate::daemon::sources::{Process, process};
    use crate::daemon::starting::{STARTING_FILE, write_word};

    /// That a call was not sent, as no daemon runs.
    fn no_daemon() -> Undone {
        Undone::NotSent(why(&Asked::NoDaemon))
    }

    /// A port of the loopback address at which nothing listens, for as long as the socket is held: it
    /// is bound and never listens, so the system refuses a connection to it, and gives the port to no
    /// other test, as it may give the port of a listener that was dropped.
    fn quiet() -> (tokio::net::TcpSocket, u16) {
        let socket = tokio::net::TcpSocket::new_v4().expect("a socket");
        socket
            .bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .expect("a port");
        let port = socket.local_addr().expect("an address").port();
        (socket, port)
    }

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
    /// body stands for the id of the command that it read, and a status of 0 for a connection that it
    /// ends with no answer. A connection that sends nothing is no
    /// request, as the look before a call makes one.
    fn answers(
        home: &Path,
        answers: Vec<(u16, &'static str)>,
    ) -> mpsc::Receiver<(String, Option<String>, String)> {
        answers_after(home, answers, || {})
    }

    /// [`answers`], where the daemon does `first` before each answer, once it has read the request.
    fn answers_after(
        home: &Path,
        answers: Vec<(u16, &'static str)>,
        mut first: impl FnMut() + Send + 'static,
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
                first();
                if status == 0 {
                    continue;
                }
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

    /// The event and the cursor of [`TAKEN`].
    const RECORDED: [&str; 2] = ["019af463-8f9b-7007-8203-040506070809", "m1.ab.9"];

    /// The event and the cursor of a command that the daemon took.
    fn recorded(answer: Result<Option<Accepted>, Undone>) -> [String; 2] {
        let accepted = answer.expect("the daemon took it").expect("a command");
        [
            accepted.event.to_string(),
            accepted.cursor.as_str().to_owned(),
        ]
    }

    #[test]
    fn a_post_of_an_extension_goes_as_a_command_under_an_id_of_its_own() {
        let home = Home::new("tui-api-command").expect("a home");
        let hears = answers(home.folder(), vec![(202, TAKEN), (202, TAKEN)]);
        let mut asker = Asker::new(home.folder());
        let mut ids = Vec::new();
        for _ in 0..2 {
            assert_eq!(recorded(asker.records(&an_ask("POST"))), RECORDED);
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
                (503, NO),
                (500, "none"),
                (202, "none"),
            ],
        );
        let mut asker = Asker::new(home.folder());
        let no = || "No".to_owned();
        for (status, undone) in [
            (409, Undone::Conflict(no())),
            (422, Undone::Refused(422, no())),
            (404, Undone::Refused(404, "an answer of 404".to_owned())),
        ] {
            assert_eq!(asker.call(&an_ask("POST")), Err(undone));
            assert!(asker.client.is_some(), "{status} keeps the client");
        }
        // A daemon that failed may have taken the call before it did.
        for said in ["501: No", "503: No", "500: an answer of 500"] {
            assert_eq!(
                asker.call(&an_ask("POST")),
                Err(Undone::NotKnown(format!("the daemon answered {said}")))
            );
        }
        assert_eq!(
            asker.call(&an_ask("POST")),
            Err(Undone::NotKnown(
                "its answer of 202 to a command does not read".to_owned()
            ))
        );
        // The lock of the home is not asked for while something listens: the look takes it.
        assert!(!home.folder().join(LOCK_FILE).exists());
    }

    #[test]
    fn a_refusal_of_a_second_send_says_nothing_of_the_first() {
        let home = Home::new("tui-api-second").expect("a home");
        let second = [(409, NO), (422, NO), (503, NO), (200, "none"), (202, TAKEN)];
        let sends = second.iter().flat_map(|answer| [(0, ""), *answer]);
        let hears = answers(home.folder(), sends.collect());
        let mut asker = Asker::new(home.folder());
        for said in [
            "the daemon answered 409: No",
            "the daemon answered 422: No",
            "the daemon answered 503: No",
            "its answer of 200 to a command does not read",
        ] {
            let not_known = format!("it brought no answer, and when it was sent again, {said}");
            assert_eq!(
                asker.call(&an_ask("POST")),
                Err(Undone::NotKnown(not_known))
            );
        }
        assert_eq!(recorded(asker.records(&an_ask("POST"))), RECORDED);
        assert_eq!(hears.iter().count(), 10, "each call is sent twice");
    }

    /// The word of a start of this process, which has read a part of its events.
    fn a_start() -> Word {
        Word {
            process: process(std::process::id()).expect("this process"),
            step: Step::Reads { read: 40, of: 900 },
        }
    }

    /// What is said while [`a_start`] stands.
    const IT_STARTS: &str = "Hive starts, and answers once it has read its events: it has read 40 \
                             of its 900 events";

    /// The body of the `503` of the front of a start.
    const BUSY: &str =
        r#"{"error":"busy","message":"Hive starts.","parameter":null,"cursor":null}"#;

    #[test]
    fn the_front_of_a_start_takes_nothing_so_a_call_that_it_answered_was_not_sent() {
        let home = Home::new("tui-api-front").expect("a home");
        write_word(home.folder(), &a_start()).expect("the word");
        // A command, one whose first send broke, a call of another method, a load, and a failure
        // that is not the front's.
        let sent = vec![
            (503, BUSY),
            (0, ""),
            (503, BUSY),
            (503, BUSY),
            (503, BUSY),
            (500, NO),
        ];
        let hears = answers(home.folder(), sent);
        let mut asker = Asker::new(home.folder());
        let starts = Err(Undone::NotSent(IT_STARTS.to_owned()));
        assert_eq!(asker.call(&an_ask("POST")), starts);
        assert_eq!(asker.call(&an_ask("POST")), starts, "of a second send");
        assert_eq!(asker.call(&an_ask("PUT")), starts);
        assert_eq!(
            asker.get("/v1/installation"),
            Err(Asked::Broken(IT_STARTS.to_owned()))
        );
        let failed = Undone::NotKnown("the daemon answered 500: No".to_owned());
        assert_eq!(asker.call(&an_ask("POST")), Err(failed));
        assert_eq!(hears.iter().count(), 6, "each request reached the front");
    }

    #[test]
    fn a_503_is_not_known_where_the_word_of_the_start_did_not_stand_on_both_sides() {
        let not_known = || Err(Undone::NotKnown("the daemon answered 503: No".to_owned()));
        let refused = || {
            Err(Asked::Refused {
                status: 503,
                title: "No".to_owned(),
            })
        };
        // The word comes after the call was sent.
        let home = Home::new("tui-api-front-after").expect("a home");
        let folder = home.folder().to_owned();
        let _hears = answers_after(home.folder(), vec![(503, NO), (503, NO)], move || {
            write_word(&folder, &a_start()).expect("the word");
        });
        let mut asker = Asker::new(home.folder());
        assert_eq!(asker.call(&an_ask("POST")), not_known());
        std::fs::remove_file(home.folder().join(STARTING_FILE)).expect("the word goes");
        assert_eq!(asker.get("/v1/installation"), refused());
        // It goes before the answer.
        let home = Home::new("tui-api-front-before").expect("a home");
        write_word(home.folder(), &a_start()).expect("the word");
        let word = home.folder().join(STARTING_FILE);
        let _hears = answers_after(home.folder(), vec![(503, NO)], move || {
            std::fs::remove_file(&word).expect("the word goes");
        });
        assert_eq!(Asker::new(home.folder()).call(&an_ask("POST")), not_known());
        // Another process says it than before.
        let busy = Asked::Refused {
            status: 503,
            title: "No".to_owned(),
        };
        let word = a_start();
        let other = Word {
            process: Process {
                made: word.process.made + 1,
                ..word.process
            },
            ..word
        };
        assert_eq!(of_the_front(&busy, Some(other), Some(word)), None);
        assert_eq!(of_the_front(&busy, Some(word), Some(word)), Some(word));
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
                matches!(answer, Err(Undone::NotKnown(_))),
                "{method}: {answer:?}"
            );
            // The next call finds nothing that listens, and none of it goes out. It is sent to a port
            // of its own, as that of the daemon that ended may be another test's by now.
            let (_held, port) = quiet();
            names(home.folder(), port);
            assert_eq!(asker.call(&an_ask(method)), Err(no_daemon()));
        }
        // A daemon that holds the lock of the home and does not listen may read the call later.
        let home = Home::new("tui-api-starts").expect("a home");
        let (_held, port) = quiet();
        names(home.folder(), port);
        let lock = HomeLock::take(home.folder()).expect("the lock of the home");
        let mut asker = Asker::new(home.folder());
        asker.wait = Duration::from_millis(300);
        let answer = asker.call(&an_ask("POST"));
        assert!(matches!(answer, Err(Undone::NotKnown(_))), "{answer:?}");
        // One that says that it starts reads none before it listens.
        write_word(home.folder(), &a_start()).expect("the word");
        let starts = Err(Undone::NotSent(IT_STARTS.to_owned()));
        assert_eq!(asker.call(&an_ask("POST")), starts);
        assert_eq!(
            asker.get("/v1/installation"),
            Err(Asked::Broken(IT_STARTS.to_owned()))
        );
        std::fs::remove_file(home.folder().join(API_FILE)).expect("api.json goes");
        assert_eq!(asker.call(&an_ask("POST")), starts, "with no api.json yet");
        drop(lock);
        // No `api.json` at all: nothing was sent either.
        let home = Home::new("tui-api-no-file").expect("a home");
        let answer = Asker::new(home.folder()).call(&an_ask("POST"));
        assert_eq!(answer, Err(no_daemon()));
    }

    #[test]
    fn a_call_that_a_server_of_no_proof_took_or_a_token_of_before_is_not_known() {
        let home = Home::new("tui-api-other").expect("a home");
        let _hears = answers(home.folder(), vec![(401, NO)]);
        let answer = Asker::new(home.folder()).call(&an_ask("POST"));
        assert!(
            matches!(&answer, Err(Undone::NotKnown(why)) if why.contains("the daemon answered 401")),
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
            matches!(&answer, Err(Undone::NotKnown(why)) if why.contains("not the daemon")),
            "{answer:?}"
        );
    }

    #[test]
    fn a_call_of_another_method_goes_as_a_plain_request() {
        let home = Home::new("tui-api-plain").expect("a home");
        let hears = answers(home.folder(), vec![(204, ""), (200, "{}")]);
        let mut asker = Asker::new(home.folder());
        for method in ["PUT", "DELETE"] {
            assert_eq!(asker.records(&an_ask(method)), Ok(None));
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
        let (_held, port) = quiet();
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
