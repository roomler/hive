//! A client that keeps its connection from one look to the next.
//!
//! A command of the command line asks a request or two and ends, and opens a connection for each
//! (the module doc of the client). The terminal UI asks some ten for each load of its page, and
//! loads up to four times a second while events come. A closed connection holds its port for a while
//! after its end, on Windows for about two minutes, so one connection for each request would hold
//! thousands of the 16,384 ports that Windows hands out. The daemon keeps the connection of a client
//! with a credential (the module doc of `daemon/listen.rs`, The serving), and [`Keeping`] asks its
//! looks over one.
//!
//! # Looks alone
//!
//! A kept connection carries `GET` alone: [`Keeping::look`] takes neither a method nor a body, and
//! a `GET` of the API changes nothing. So a look may be asked again where its connection broke, and
//! no command is ever sent twice for the end of a kept connection: a command goes through the
//! client that it holds ([`Keeping::client`]), on a connection of its own and under its id.
//!
//! # A look over a kept connection
//!
//! Each look draws a nonce of its own, and its answer is held against the proof key of the
//! `api.json` that the connection was opened with. An answer without the proof is not taken and the
//! connection is dropped, whatever its answers before proved: what follows is what follows such an
//! answer to [`Client::ask`] (the module doc of the client, The proof).
//!
//! The daemon closes a kept connection where it idled for two minutes, where it needs room for
//! another one, and as it stops. A look that finds its connection closed or broken is asked once
//! more on a new connection, and nobody is told. The new one is opened as every connection of the
//! client is, so it finds a daemon that started again at another port. One that breaks too is the
//! error of the look, and is not tried a third time.
//!
//! One deadline bounds the whole of a look, with the second connection and the second ask. A look
//! whose time ran out on the kept connection is [`Silent`], and is not asked again: the server took
//! it.
//!
//! A connection is kept only after an answer that carried its proof, that read whole by its length
//! and that did not say `Connection: close`, as the refusals of the door and the front of a daemon
//! that starts do. After every other end of a look the next one opens a new connection, so that
//! what is left of one answer is never read as the next.

use super::{
    Again, Answered, ApiFile, Came, Client, Clock, Deadline, Duration, Request, Silent,
    SystemClock, TcpStream, does_not_read, io, not_the_daemon,
};

/// A client that asks its looks over one connection for as long as the daemon keeps it (the module
/// doc).
#[derive(Debug)]
pub struct Keeping {
    client: Client,
    /// The open connection, between two looks.
    line: Option<Line>,
}

/// An open connection.
#[derive(Debug)]
struct Line {
    stream: TcpStream,
    /// The `api.json` whose port took it: its token goes with each look over the connection, and
    /// its proof key judges each answer.
    file: ApiFile,
}

impl Keeping {
    /// The client that asks as `client` does, with no connection open yet.
    pub fn new(client: Client) -> Self {
        Self { client, line: None }
    }

    /// The client that it asks through, for a request that is no look: that one goes on a
    /// connection of its own.
    pub fn client(&self) -> &Client {
        &self.client
    }

    /// Asks `GET <target>` over the kept connection, or over a new one where none is open or the
    /// daemon closed it in the meantime, the whole within `wait` from now by the clock of the
    /// system. The errors are those of [`Client::ask`].
    pub fn look(&mut self, target: &str, wait: Duration) -> io::Result<Answered> {
        self.look_by(&SystemClock, target, wait)
    }

    /// [`Keeping::look`], its deadline read through `clock`.
    fn look_by(&mut self, clock: &dyn Clock, target: &str, wait: Duration) -> io::Result<Answered> {
        let deadline = Deadline::after(clock, wait);
        let came = match self.line.take() {
            Some(line) => match self.over(line, &deadline, target, wait) {
                Err(error) if Silent::of(&error).is_none() => self.anew(&deadline, target, wait)?,
                came => came?,
            },
            None => self.anew(&deadline, target, wait)?,
        };
        let used = match came {
            Ok(answered) => return answered.ok_or_else(does_not_read),
            Err(used) => used,
        };
        // A daemon that started again at the port that it keeps: its api.json names a new token and
        // a new key, which the client keeps for the looks after this one too.
        self.client.file = self
            .client
            .moved(Again::Unproven, &used)
            .ok_or_else(|| not_the_daemon(used.port))?;
        self.anew(&deadline, target, wait)?
            .map_err(|used| not_the_daemon(used.port))?
            .ok_or_else(does_not_read)
    }

    /// The look over a new connection. The client keeps the `api.json` that the connect used, which
    /// may be a newer one than it had.
    fn anew(
        &mut self,
        deadline: &Deadline<'_>,
        target: &str,
        wait: Duration,
    ) -> io::Result<Result<Option<Answered>, ApiFile>> {
        let (stream, file) = self.client.connect(deadline, wait)?;
        self.client.file = file.clone();
        self.over(Line { stream, file }, deadline, target, wait)
    }

    /// The look over `line`, which is kept where the answer lets it: the answer, `None` where it
    /// does not read, or the file whose key it does not prove.
    fn over(
        &mut self,
        mut line: Line,
        deadline: &Deadline<'_>,
        target: &str,
        wait: Duration,
    ) -> io::Result<Result<Option<Answered>, ApiFile>> {
        let look = Request {
            method: "GET",
            target,
            body: b"",
            command: None,
            keeps: true,
        };
        Ok(
            match look.over(&mut line.stream, &line.file, deadline, wait)? {
                Came::Proven { answered, keeps } => {
                    if keeps {
                        self.line = Some(line);
                    }
                    Ok(answered)
                }
                Came::Unproven => Err(line.file),
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{Ipv4Addr, TcpListener};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::thread;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::Token;
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_core::clock::SimulatedClock;
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::super::{NotTheDaemon, broke, whole_millis};
    use super::*;
    use crate::daemon::home::write_api_file;
    use crate::daemon::lock::HomeLock;

    /// The wait of a look of a test: far past any step of it.
    const WAIT: Duration = Duration::from_secs(30);

    /// The target of the looks.
    const TARGET: &str = "/v1/installation";

    /// What the server of a test does with one request.
    enum Does {
        /// It answers `200` with the proof under the proof key of this byte.
        Proves(u8),
        /// It refuses the token with the proof under this key and says `Connection: close`, as the
        /// door does.
        Refuses(u8),
        /// It answers `200` and says `Connection: close`, and would take another request.
        SaysClose,
        /// It answers `200` with the proof of the nonce of the request before.
        ProvesTheLast,
        /// It answers `200` with no proof.
        ProvesNothing,
        /// It answers `200` with more bytes than its length says.
        SaysMore,
        /// It closes the connection with no answer.
        Closes,
        /// It says nothing, and keeps the connection open until its client closes it.
        SaysNothing,
        /// It sends the first byte of an answer once the clock of the look is past its deadline.
        Dribbles(Arc<SimulatedClock>),
    }

    /// The clock of a look whose connection closes once its wait is over: it stands at 0 for the
    /// readings of the look over that connection, which are its deadline, the write and the read of
    /// the answer, and stands at the end of [`WAIT`] from the next one on.
    struct Over(AtomicUsize);

    impl Clock for Over {
        fn now(&self) -> Timestamp {
            let passed = match self.0.fetch_add(1, Ordering::SeqCst) {
                0..3 => 0,
                _ => whole_millis(WAIT),
            };
            Timestamp::from_unix_millis(i64::try_from(passed).expect("a wait")).expect("a time")
        }
    }

    /// The value of the field `name` in the head of a request.
    fn field(head: &str, name: &str) -> Option<String> {
        head.split("\r\n")
            .filter_map(|line| line.split_once(": "))
            .find(|(field, _)| field.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.to_owned())
    }

    /// The proof of the nonce of the request `head` under the proof key of `key`.
    fn proof(head: &str, key: u8) -> String {
        field(head, NONCE)
            .and_then(|nonce| Nonce::read(&nonce))
            .map(|nonce| ProofKey::from_bytes([key; 32]).prove(&nonce))
            .unwrap_or_default()
    }

    /// The head of the next request on `stream`, or `None` where its client closed it.
    fn request(stream: &mut TcpStream) -> Option<String> {
        let _ = stream.set_read_timeout(Some(WAIT));
        let mut head = Vec::new();
        let mut byte = [0; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if !stream.read(&mut byte).is_ok_and(|n| n == 1) {
                return None;
            }
            head.push(byte[0]);
        }
        Some(String::from_utf8_lossy(&head).into_owned())
    }

    /// An answer of `status` with these fields and this body, whose length it gives as `length`.
    fn answer(status: u16, fields: &str, length: usize, body: &str) -> String {
        format!("HTTP/1.1 {status} X\r\n{fields}Content-Length: {length}\r\n\r\n{body}")
    }

    /// A server of a test at a port of its own. It takes one connection after another, does on each
    /// what `connections` says of it, one thing for each request, and closes it then. A connection
    /// past the last it closes once it read a request. It sends each request that it read, with the
    /// number of its connection.
    fn server(connections: Vec<Vec<Does>>) -> (u16, mpsc::Receiver<(usize, String)>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
        let port = listener.local_addr().expect("a bound port").port();
        let (says, heard) = mpsc::channel();
        thread::spawn(move || {
            let past = std::iter::repeat_with(|| vec![Does::Closes]);
            for (number, does) in connections.into_iter().chain(past).enumerate() {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut before = String::new();
                for does in does {
                    let Some(head) = request(&mut stream) else {
                        break;
                    };
                    if says.send((number, head.clone())).is_err() {
                        return;
                    }
                    let proven = |key| format!("{PROOF}: {}\r\n", proof(&head, key));
                    let said = match does {
                        Does::Proves(key) => answer(200, &proven(key), 2, "{}"),
                        Does::Refuses(key) => {
                            let fields = format!("{}Connection: close\r\n", proven(key));
                            answer(401, &fields, 2, "{}")
                        }
                        Does::SaysClose => {
                            let fields = format!("{}connection: x, Close\r\n", proven(8));
                            answer(200, &fields, 2, "{}")
                        }
                        Does::ProvesTheLast => {
                            answer(200, &format!("{PROOF}: {}\r\n", proof(&before, 8)), 2, "{}")
                        }
                        Does::ProvesNothing => answer(200, "", 2, "{}"),
                        Does::SaysMore => answer(200, &proven(8), 2, "{}{}"),
                        Does::Closes => break,
                        Does::SaysNothing => String::new(),
                        Does::Dribbles(clock) => {
                            clock.set(Timestamp::MAX);
                            "H".to_owned()
                        }
                    };
                    let _ = stream.write_all(said.as_bytes());
                    before = head;
                }
            }
        });
        (port, heard)
    }

    /// The `api.json` of `port`, with the token of `token` and the proof key of `proof`.
    fn file(port: u16, token: u8, proof: u8) -> ApiFile {
        ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes([token; 32]),
            proof: ProofKey::from_bytes([proof; 32]),
        }
    }

    /// A client of `port` that keeps its connection, with the token 7 and the proof key 8.
    fn keeping(port: u16, home: Option<PathBuf>) -> Keeping {
        Keeping::new(Client {
            file: file(port, 7, 8),
            home,
            waits_until: None,
            told: None,
        })
    }

    /// The numbers of the connections of the requests that a server heard so far.
    fn connections(heard: &mpsc::Receiver<(usize, String)>) -> Vec<usize> {
        heard.try_iter().map(|(number, _)| number).collect()
    }

    /// Asks one look, which is to be answered with `200`.
    fn answered(keeping: &mut Keeping) {
        let answered = keeping
            .look(TARGET, WAIT)
            .unwrap_or_else(|why| panic!("the look is answered: {why}"));
        assert_eq!((answered.status, &answered.body[..]), (200, &b"{}"[..]));
    }

    /// Asks one look, which is to be refused as that of a server that is not the daemon.
    fn not_taken(keeping: &mut Keeping, port: u16) {
        let refused = keeping.look(TARGET, WAIT);
        assert_eq!(
            refused.as_ref().err().and_then(NotTheDaemon::of),
            Some(NotTheDaemon { port }),
            "an answer without the proof of its own nonce is not taken: {refused:?}"
        );
    }

    #[test]
    fn many_looks_go_over_one_connection_each_with_a_nonce_of_its_own() {
        let (port, heard) = server(vec![(0..20).map(|_| Does::Proves(8)).collect()]);
        let mut keeping = keeping(port, None);
        for _ in 0..20 {
            answered(&mut keeping);
        }
        let heard: Vec<(usize, String)> = heard.try_iter().collect();
        assert_eq!(heard.len(), 20);
        assert!(
            heard.iter().all(|(number, _)| *number == 0),
            "each look went over the first connection"
        );
        let nonces: std::collections::BTreeSet<String> = heard
            .iter()
            .filter_map(|(_, head)| field(head, NONCE))
            .collect();
        assert_eq!(nonces.len(), 20, "no nonce is used twice");
        for (_, head) in &heard {
            assert!(head.starts_with("GET /v1/installation HTTP/1.1\r\n"));
            assert_eq!(field(head, "Connection"), None);
        }
    }

    #[test]
    fn a_connection_that_the_daemon_closed_in_the_meantime_is_opened_anew() {
        let (port, heard) = server(vec![
            vec![Does::Proves(8)],
            vec![Does::Proves(8), Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        for _ in 0..3 {
            answered(&mut keeping);
        }
        assert_eq!(connections(&heard), [0, 1, 1]);
    }

    #[test]
    fn a_look_that_a_kept_connection_took_and_did_not_answer_is_asked_once_more_and_no_third_time()
    {
        let (port, heard) = server(vec![
            vec![Does::Proves(8), Does::Closes],
            vec![Does::Proves(8), Does::Closes],
            vec![Does::Closes],
            vec![Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        answered(&mut keeping);
        answered(&mut keeping);
        assert_eq!(connections(&heard), [0, 0, 1]);
        let ended = keeping.look(TARGET, WAIT);
        assert!(
            ended.as_ref().is_err_and(broke),
            "the new connection broke too, which is the error of the look: {ended:?}"
        );
        assert_eq!(connections(&heard), [1, 2]);
        answered(&mut keeping);
        assert_eq!(connections(&heard), [3]);
    }

    #[test]
    fn an_answer_without_the_proof_of_its_own_nonce_is_not_taken_on_a_kept_connection() {
        for does in [Does::ProvesTheLast, Does::ProvesNothing, Does::Proves(5)] {
            let (port, heard) = server(vec![
                vec![Does::Proves(8), does, Does::Proves(8)],
                vec![Does::Proves(8)],
            ]);
            let mut keeping = keeping(port, None);
            answered(&mut keeping);
            not_taken(&mut keeping, port);
            answered(&mut keeping);
            assert_eq!(
                connections(&heard),
                [0, 0, 1],
                "the connection of such an answer carries no other look"
            );
        }
    }

    #[test]
    fn a_daemon_that_started_again_at_its_port_is_reached_and_its_api_json_is_kept() {
        let home = Home::new("kept").expect("a home of the test");
        let (port, heard) = server(vec![
            vec![Does::Proves(8)],
            vec![Does::Refuses(6)],
            vec![Does::Proves(6), Does::Proves(6)],
        ]);
        let write = |home: &Path, token, proof| {
            write_api_file(home, &file(port, token, proof)).expect("api.json is written");
        };
        write(home.folder(), 7, 8);
        let mut keeping = keeping(port, Some(home.folder().to_owned()));
        answered(&mut keeping);
        write(home.folder(), 9, 6);
        answered(&mut keeping);
        answered(&mut keeping);
        let heard: Vec<(usize, Option<String>)> = heard
            .try_iter()
            .map(|(number, head)| (number, field(&head, "Authorization")))
            .collect();
        let bearer = |token: u8| {
            Some(format!(
                "Bearer {}",
                Token::from_bytes([token; 32]).as_str()
            ))
        };
        assert_eq!(
            heard,
            [
                (0, bearer(7)),
                (1, bearer(7)),
                (2, bearer(9)),
                (2, bearer(9)),
            ],
            "the look after the restart learns the new token, and the next ones use it"
        );
        assert_eq!(keeping.client().file, file(port, 9, 6));
    }

    #[test]
    fn an_answer_that_says_close_or_more_than_its_length_ends_the_connection() {
        let (port, heard) = server(vec![
            vec![Does::SaysClose, Does::Proves(8)],
            vec![Does::SaysMore, Does::Proves(8)],
            vec![Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        answered(&mut keeping);
        let more = keeping.look(TARGET, WAIT);
        assert!(more.is_err(), "such an answer does not read: {more:?}");
        answered(&mut keeping);
        assert_eq!(connections(&heard), [0, 1, 2]);
    }

    #[test]
    fn a_look_whose_time_ran_out_on_a_kept_connection_is_not_asked_again() {
        let clock = Arc::new(SimulatedClock::new(Timestamp::MIN));
        let (port, heard) = server(vec![
            vec![Does::Proves(8), Does::Dribbles(Arc::clone(&clock))],
            vec![Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        answered(&mut keeping);
        let ended = keeping.look_by(&*clock, TARGET, WAIT);
        assert_eq!(
            ended.as_ref().err().and_then(Silent::of),
            Some(Silent { port, wait: WAIT }),
            "{ended:?}"
        );
        assert_eq!(connections(&heard), [0, 0], "the look was sent once");
        answered(&mut keeping);
        assert_eq!(connections(&heard), [1]);
    }

    #[test]
    fn a_look_whose_wait_ended_in_a_read_is_not_asked_again() {
        // The clock stands, so the wait ends in the timeout of the socket alone, and the deadline
        // has time left for a second ask.
        let clock = SimulatedClock::new(Timestamp::MIN);
        let (port, heard) = server(vec![
            vec![Does::Proves(8), Does::SaysNothing, Does::SaysNothing],
            vec![Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        answered(&mut keeping);
        let wait = Duration::from_millis(200);
        let ended = keeping.look_by(&clock, TARGET, wait);
        assert_eq!(
            ended.as_ref().err().and_then(Silent::of),
            Some(Silent { port, wait }),
            "{ended:?}"
        );
        assert_eq!(connections(&heard), [0, 0], "the look was sent once");
    }

    #[test]
    fn the_second_connection_of_a_look_has_no_wait_of_its_own() {
        // A second connection with a wait of its own would have all of it left, and be answered.
        let clock = Over(AtomicUsize::new(0));
        let (port, heard) = server(vec![
            vec![Does::Proves(8), Does::Closes],
            vec![Does::Proves(8)],
        ]);
        let mut keeping = keeping(port, None);
        answered(&mut keeping);
        let ended = keeping.look_by(&clock, TARGET, WAIT);
        assert_eq!(
            ended.as_ref().err().and_then(Silent::of),
            Some(Silent { port, wait: WAIT }),
            "{ended:?}"
        );
        assert_eq!(connections(&heard), [0, 0], "the look was sent once");
    }

    #[test]
    fn a_request_of_the_client_says_that_its_connection_closes_and_a_look_does_not() {
        let (port, heard) = server(vec![vec![Does::Proves(8)], vec![Does::Proves(8)]]);
        let mut keeping = keeping(port, None);
        let asked = keeping
            .client()
            .ask("GET", TARGET, b"", WAIT)
            .unwrap_or_else(|why| panic!("the request is answered: {why}"));
        assert_eq!(asked.status, 200);
        answered(&mut keeping);
        let says: Vec<(usize, Option<String>)> = heard
            .try_iter()
            .map(|(number, head)| (number, field(&head, "Connection")))
            .collect();
        assert_eq!(says, [(0, Some("close".to_owned())), (1, None)]);
    }

    #[test]
    fn the_api_json_that_a_new_connection_used_is_kept() {
        let home = Home::new("kept-port").expect("a home of the test");
        let (_held, gone) = super::super::testing::quiet();
        let (port, heard) = server(vec![vec![Does::Proves(8)]]);
        write_api_file(home.folder(), &file(port, 7, 8)).expect("api.json is written");
        let _lock = HomeLock::take(home.folder()).expect("the test holds the lock of the home");
        let mut keeping = keeping(gone, Some(home.folder().to_owned()));
        answered(&mut keeping);
        assert_eq!(connections(&heard), [0]);
        assert_eq!(
            keeping.client().port(),
            port,
            "the next connection goes to the port at which the daemon serves now"
        );
    }
}
