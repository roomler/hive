//! The tests of the holders of a connection and of the climb: the climb on trees that the tests
//! draw, and the holders and the climb on the system, with processes of this test executable at
//! the other end of real connections on the loopback address.

use std::cell::Cell;
use std::collections::BTreeMap;

use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;

use super::*;

fn session(n: u8) -> SessionId {
    SessionId::new(
        Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
        [n; RANDOM_BYTES],
    )
}

/// The harness of a session, held under the process `id` made at `made`.
fn under(id: u32, made: u64) -> Held {
    Held::Under(Process { id, made })
}

/// A tree that a test draws: what the system says of each id, and the ids asked, in their order.
/// An id that the test names nowhere names no process.
#[derive(Default)]
struct Drawn {
    named: BTreeMap<u32, Named>,
    asked: Vec<u32>,
}

impl Drawn {
    /// A chain from the root down: each id, made at its time, a child of the one before it.
    fn chain(processes: &[(u32, u64)]) -> Self {
        let mut drawn = Self::default();
        let mut parent = None;
        for (id, made) in processes {
            drawn.says(
                *id,
                Named::Runs {
                    made: Some(*made),
                    parent,
                },
            );
            parent = Some(*id);
        }
        drawn
    }

    fn says(&mut self, id: u32, named: Named) -> &mut Self {
        self.named.insert(id, named);
        self
    }
}

impl Tree for Drawn {
    fn named(&mut self, id: u32) -> Named {
        self.asked.push(id);
        self.named.get(&id).copied().unwrap_or(Named::Gone)
    }
}

/// A tree that no climb may ask.
struct Unasked;

impl Tree for Unasked {
    fn named(&mut self, id: u32) -> Named {
        panic!("the climb asked of {id}, where it had nothing to look for");
    }
}

/// The root 1, made at 10, then 2 at 20, 3 at 30, 4 at 40 and 5 at 50, each the child of the one
/// before it.
fn five() -> Drawn {
    Drawn::chain(&[(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)])
}

fn held(ids: &[u32]) -> Holders {
    Holders::Held(
        ids.iter()
            .map(|id| Holder {
                id: *id,
                end_made: None,
            })
            .collect(),
    )
}

/// The daemon's own end of a connection that a test draws: whether it stands, which a lookup may
/// change.
struct DrawnEnd(Cell<bool>);

impl OwnEnd for DrawnEnd {
    fn connection(&self) -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    fn stands(&self) -> bool {
        self.0.get()
    }
}

#[test]
fn the_daemons_end_is_looked_at_after_the_holders_and_one_that_stands_no_more_is_untold() {
    let harnesses = [(session(1), under(3, 30))];
    let own = DrawnEnd(Cell::new(true));
    assert_eq!(
        told(&own, &harnesses, |_| held(&[5]), &mut five()),
        Whose::Session(session(1)),
        "the end stands, so the holders are those of the connection"
    );
    assert_eq!(
        told(
            &own,
            &harnesses,
            |_| {
                own.0.set(false);
                held(&[5])
            },
            &mut Unasked
        ),
        Whose::Untold(Untold::Gone),
        "a connection reset while the system named the holders, whose two ends a later one may have"
    );
    assert_eq!(
        told(&own, &harnesses, |_| held(&[5]), &mut Unasked),
        Whose::Untold(Untold::Gone),
        "a connection whose daemon's end stands no more"
    );
}

#[test]
fn a_holder_made_after_the_clients_end_is_a_later_process_and_ends_the_climb_untold() {
    let later = Holders::Held(vec![Holder {
        id: 5,
        end_made: Some(45),
    }]);
    let mut tree = five();
    assert_eq!(
        climbed(&later, &[(session(1), under(9, 5))], &mut tree),
        Whose::Untold(Untold::Gone),
        "the process 5, made at 50, under the id of the one that made the end at 45"
    );
    assert_eq!(tree.asked, [5], "the climb goes no further");
    let maker = Holders::Held(vec![Holder {
        id: 5,
        end_made: Some(50),
    }]);
    assert_eq!(
        climbed(&maker, &[(session(1), under(3, 30))], &mut five()),
        Whose::Session(session(1)),
        "the process made no later than the end"
    );
}

#[test]
fn a_harness_that_holds_the_connection_makes_it_its_sessions() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[3]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1))
    );
    assert_eq!(tree.asked, [3], "the climb ends at the harness");
}

#[test]
fn a_child_of_a_harness_at_any_depth_is_its_sessions() {
    for (harness, made) in [(4, 40), (3, 30), (2, 20), (1, 10)] {
        let mut tree = five();
        assert_eq!(
            climbed(
                &held(&[5]),
                &[
                    (session(9), under(9, 5)),
                    (session(1), under(harness, made))
                ],
                &mut tree
            ),
            Whose::Session(session(1)),
            "a child of the harness {harness}"
        );
    }
}

#[test]
fn a_climb_that_meets_no_harness_ends_at_the_root_with_no_session() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(9, 5))], &mut tree),
        Whose::NoSession
    );
    assert_eq!(tree.asked, [5, 4, 3, 2, 1], "it climbs to the root");
}

#[test]
fn a_climb_ends_at_a_process_made_before_every_harness_and_asks_no_further() {
    let mut tree = five();
    tree.says(2, Named::Refused);
    assert_eq!(
        climbed(
            &held(&[4]),
            &[(session(1), under(9, 35)), (session(2), under(8, 60))],
            &mut tree
        ),
        Whose::NoSession,
        "the process 3, made at 30, was made before every harness, so 2, which the system refuses, is not asked"
    );
    assert_eq!(tree.asked, [4, 3]);
}

#[test]
fn a_harness_under_the_id_of_a_process_made_at_another_time_is_another_process() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 31))], &mut tree),
        Whose::NoSession,
        "the id 3 names a process made at 30, and the harness was made at 31"
    );
}

#[test]
fn a_parent_made_after_its_child_is_a_later_process_and_ends_the_climb_untold() {
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: Some(60),
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Untold(Untold::Gone),
        "the parent of 5 ended, and a later process took its id"
    );
    assert_eq!(tree.asked, [5, 4], "the climb goes no further");
}

#[test]
fn a_parent_that_the_system_does_not_tell_ends_the_climb_untold() {
    for (named, why) in [
        (Named::Gone, Untold::Gone),
        (Named::Refused, Untold::Refused),
        (Named::Unanswered, Untold::Unanswered),
    ] {
        let mut tree = five();
        tree.says(4, named);
        assert_eq!(
            climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
            Whose::Untold(why),
            "a parent of which the system says {named:?}"
        );
    }
}

#[test]
fn holders_that_the_system_does_not_tell_are_untold() {
    for (holders, why) in [
        (Holders::Gone, Untold::Gone),
        (Holders::Held(Vec::new()), Untold::Gone),
        (Holders::Refused, Untold::Refused),
        (Holders::Unanswered, Untold::Unanswered),
    ] {
        assert_eq!(
            climbed(&holders, &[(session(1), under(3, 30))], &mut five()),
            Whose::Untold(why),
            "{holders:?}"
        );
    }
    let mut tree = five();
    tree.says(5, Named::Gone);
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Untold(Untold::Gone),
        "a holder that ended since the system named it"
    );
}

#[test]
fn answers_that_form_no_tree_are_untold() {
    let mut cycle = Drawn::default();
    cycle
        .says(
            5,
            Named::Runs {
                made: Some(50),
                parent: Some(4),
            },
        )
        .says(
            4,
            Named::Runs {
                made: Some(50),
                parent: Some(5),
            },
        );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut cycle),
        Whose::Untold(Untold::Unanswered),
        "a climb that meets a process twice"
    );
    let deep: Vec<(u32, u64)> = (1..=u32::try_from(CLIMB_MOST).expect("a count") + 1)
        .map(|id| (id, 100))
        .collect();
    let mut deep = Drawn::chain(&deep);
    let bottom = u32::try_from(CLIMB_MOST).expect("a count") + 1;
    assert_eq!(
        climbed(&held(&[bottom]), &[(session(1), under(0, 99))], &mut deep),
        Whose::Untold(Untold::Unanswered),
        "a climb past the most"
    );
    assert_eq!(deep.asked.len(), CLIMB_MOST);
}

#[test]
fn a_process_whose_time_the_system_does_not_tell_is_climbed_past() {
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: None,
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1)),
        "the harness above a process of another user"
    );
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: None,
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(4, 40))], &mut tree),
        Whose::Untold(Untold::Refused),
        "a process under the id of a harness whose time the system does not tell may be it"
    );
}

#[test]
fn the_id_of_a_harness_whose_question_failed_makes_the_climb_untold_and_a_harness_above_tells() {
    assert_eq!(
        climbed(
            &held(&[5]),
            &[(session(1), Held::Unanswered(4))],
            &mut five()
        ),
        Whose::Untold(Untold::Unanswered)
    );
    assert_eq!(
        climbed(
            &held(&[5]),
            &[
                (session(1), Held::Unanswered(4)),
                (session(2), under(2, 20))
            ],
            &mut five()
        ),
        Whose::Session(session(2))
    );
    assert_eq!(
        climbed(
            &held(&[5]),
            &[(session(1), Held::Unanswered(7))],
            &mut five()
        ),
        Whose::NoSession,
        "an unanswered harness that the climb does not meet"
    );
}

#[test]
fn with_no_harness_that_runs_a_connection_is_no_sessions_and_nothing_is_asked() {
    assert_eq!(climbed(&held(&[5]), &[], &mut Unasked), Whose::NoSession);
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), Held::Gone(3))], &mut Unasked),
        Whose::NoSession,
        "a harness held as gone is no harness"
    );
}

#[test]
fn a_harness_above_any_holder_makes_the_connection_its_sessions() {
    let mut tree = five();
    tree.says(
        7,
        Named::Runs {
            made: Some(70),
            parent: Some(6),
        },
    )
    .says(6, Named::Refused);
    assert_eq!(
        climbed(&held(&[5, 7]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1)),
        "one holder is the session's, though the climb of the other is untold"
    );
    let mut tree = five();
    tree.says(
        7,
        Named::Runs {
            made: Some(70),
            parent: Some(6),
        },
    )
    .says(6, Named::Refused)
    .says(
        8,
        Named::Runs {
            made: Some(80),
            parent: Some(1),
        },
    );
    assert_eq!(
        climbed(&held(&[7, 8]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Untold(Untold::Refused),
        "no holder is the session's, and the climb of one is untold"
    );
}

/// The tests on the system, with real connections between processes of this test executable.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod system {
    use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::daemon::sources::{self, Seen};

    /// The daemon's end of a connection that the test took, as the listener of the daemon gives it.
    struct Own<'stream> {
        stream: &'stream TcpStream,
        connection: Connection,
    }

    impl OwnEnd for Own<'_> {
        fn connection(&self) -> Connection {
            self.connection
        }

        fn stands(&self) -> bool {
            stands(self.stream, self.connection.client)
        }
    }

    /// The daemon's end of the connection of `stream`, a connection that the test took.
    fn own(stream: &TcpStream) -> Own<'_> {
        Own {
            stream,
            connection: connection(stream),
        }
    }

    /// The ids of the processes that the system names as the holders of the client's end of
    /// `connection`, where it names them. Windows says when it made the end, and each process
    /// that made it was made no later; Linux and macOS say no time.
    fn held_by(connection: Connection) -> Option<Vec<u32>> {
        let Holders::Held(held) = holders(connection) else {
            return None;
        };
        for holder in &held {
            if cfg!(windows) {
                let made = sources::process(holder.id).expect("the holder runs").made;
                let end = holder.end_made.expect("Windows says when it made the end");
                assert!(
                    made <= end,
                    "the process {} was made at {made}, after the end at {end}",
                    holder.id
                );
            } else {
                assert_eq!(holder.end_made, None, "a time of the end");
            }
        }
        Some(held.iter().map(|holder| holder.id).collect())
    }

    /// The variable that tells [`helper`] what to do: `waits`, `connects:<port>`,
    /// `starts:<port>` or `leaves:<port>`.
    const ASKED: &str = "HIVE_HOLDER_HELPER";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "daemon::holder::tests::system::helper";

    /// How long a test waits for a process to connect, to write, or to end, a timeout of a
    /// channel or of a socket: far past what a system takes to start a program.
    const WAIT: Duration = Duration::from_secs(60);

    /// The program of the tests of this module, in a process of its own: it does nothing without
    /// its variable. Asked to wait, it waits until its input ends. Asked to connect, it connects to
    /// the port on the loopback address, writes its id and a new line, and holds the connection
    /// until the test closes it. Asked to start, it starts a second that connects, and ends that
    /// one once its own input ends. Asked to leave, it starts a second that connects and ends at
    /// once, so that the second outlives its parent.
    #[test]
    #[ignore = "a helper program of block B14 that the tests of this module start; it does nothing without its variable"]
    #[allow(
        clippy::zombie_processes,
        reason = "asked to leave, it ends at once and leaves its child to outlive it, which is the point: the system hands the child to another parent, and the test ends it by closing the connection"
    )]
    fn helper() {
        let Some(asked) = std::env::var_os(ASKED) else {
            return;
        };
        let asked = asked.into_string().expect("the variable in plain text");
        let (what, port) = asked.split_once(':').unwrap_or((asked.as_str(), ""));
        match what {
            "waits" => {
                let _ = io::stdin().read_to_end(&mut Vec::new());
            }
            "connects" => {
                let port: u16 = port.parse().expect("a port");
                let mut stream =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test listens");
                writeln!(stream, "{}", std::process::id()).expect("the id is written");
                let _ = stream.read_to_end(&mut Vec::new());
            }
            "starts" | "leaves" => {
                let mut child = started(&format!("connects:{port}"));
                if what == "starts" {
                    let _ = io::stdin().read_to_end(&mut Vec::new());
                    drop(child.stdin.take());
                    let _ = child.wait();
                }
            }
            other => panic!("the helper is asked to {other}"),
        }
    }

    /// This test executable, running [`helper`] alone, asked `asked`.
    fn started(asked: &str) -> Child {
        Command::new(std::env::current_exe().expect("the test knows its program"))
            .args([HELPER, "--exact", "--ignored", "--nocapture", "--quiet"])
            .env(ASKED, asked)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("the helper does not start: {why}"))
    }

    /// Ends a helper: its input ends, and it is waited for within [`WAIT`].
    fn ended(mut child: Child) {
        drop(child.stdin.take());
        within(move || child.wait(), "the helper ends").expect("the helper is waited for");
    }

    /// What `work` gives, on a thread of its own, within [`WAIT`].
    fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, what: &str) -> T {
        let (gives, given) = mpsc::channel();
        thread::spawn(move || {
            let _ = gives.send(work());
        });
        given
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("{what} did not come within {WAIT:?}"))
    }

    /// A listener of the test on the loopback address, on a port that the system gives.
    fn listening() -> (TcpListener, u16) {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port that the system gives");
        let port = listener.local_addr().expect("the address").port();
        (listener, port)
    }

    /// The connection that comes to `listener` within [`WAIT`], with the id that its client wrote
    /// first.
    fn taken(listener: TcpListener) -> (TcpStream, u32) {
        let (stream, _) =
            within(move || listener.accept(), "a connection").expect("the connection is taken");
        stream
            .set_read_timeout(Some(WAIT))
            .expect("a timeout of the read");
        let mut line = String::new();
        BufReader::new(&stream)
            .read_line(&mut line)
            .expect("the client writes its id");
        let id = line.trim().parse().expect("an id");
        (stream, id)
    }

    /// The connection of `stream`, a connection that the test took, as the listener of the daemon
    /// keeps it.
    fn connection(stream: &TcpStream) -> Connection {
        Connection {
            daemon: stream.local_addr().expect("the daemon's end"),
            client: stream.peer_addr().expect("the client's end"),
        }
    }

    /// The harness of a session held under the process `id`, as the watch holds it.
    fn harness(id: u32) -> Held {
        match sources::seen(id) {
            Seen::Runs(process) => Held::Under(process),
            other => panic!("the system says {other:?} of the process {id}"),
        }
    }

    #[test]
    fn a_connection_of_this_process_is_held_by_this_process() {
        let (listener, port) = listening();
        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let (server, _) = listener.accept().expect("the connection is taken");
        let connection = connection(&server);
        assert_eq!(
            connection.client,
            client.local_addr().expect("the client's end"),
            "the client's end of the daemon is the local end of the client"
        );
        assert_eq!(held_by(connection), Some(vec![std::process::id()]));
        drop(client);
    }

    /// The test of the ticket: a connection from a child of the process of a session's harness is
    /// the session's.
    #[test]
    fn a_connection_from_a_child_of_a_session_is_the_sessions() {
        // A process of no session's tree, started before the harness, which the watch also holds.
        let other = started("waits");
        let (listener, port) = listening();
        let middle = started(&format!("starts:{port}"));
        let (stream, client) = taken(listener);
        let connection = own(&stream);
        assert_ne!(client, middle.id(), "the child of the harness connects");
        assert_eq!(held_by(connection.connection), Some(vec![client]));
        let (theirs, others) = (session(1), session(2));
        let (harness_of_theirs, harness_of_others) = (harness(middle.id()), harness(other.id()));
        assert_eq!(
            whose(
                &connection,
                &[(others, harness_of_others), (theirs, harness_of_theirs)]
            ),
            Whose::Session(theirs),
            "the connection of a child of a harness is the harness's session's"
        );
        assert_eq!(
            whose(&connection, &[(others, harness_of_others)]),
            Whose::NoSession,
            "the connection of a process outside the tree of every harness is no session's"
        );
        assert_eq!(
            whose(&connection, &[(theirs, harness(std::process::id()))]),
            Whose::Session(theirs),
            "this test's process is above the harness, so the connection is in its tree as well"
        );
        drop(stream);
        ended(middle);
        ended(other);
    }

    /// A process whose parent ended stands outside the tree of its session on Linux and macOS,
    /// which hand it to another parent, and its climb is untold on Windows, which keeps the id of
    /// the parent that ended (the module doc, The climb).
    #[test]
    fn a_process_whose_parent_ended_is_no_sessions_or_untold_as_the_system_keeps_it() {
        let (listener, port) = listening();
        let middle = started(&format!("leaves:{port}"));
        let (stream, client) = taken(listener);
        let mut middle = middle;
        let gone = middle.id();
        let left = within(move || middle.wait(), "the end of the parent").expect("an end");
        assert!(left.success(), "{left:?}");
        let connection = own(&stream);
        assert_eq!(held_by(connection.connection), Some(vec![client]));
        let mine = [(session(1), harness(std::process::id()))];
        let told = whose(&connection, &mine);
        if cfg!(windows) {
            assert_eq!(
                told,
                Whose::Untold(Untold::Gone),
                "Windows keeps the id of the parent {gone} that ended"
            );
        } else {
            assert_eq!(
                told,
                Whose::NoSession,
                "the system handed the process to another parent than {gone}"
            );
        }
        drop(stream);
    }

    #[test]
    fn a_connection_whose_client_closed_its_end_is_gone() {
        let (listener, port) = listening();
        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let (mut server, _) = listener.accept().expect("the connection is taken");
        let connection = connection(&server);
        drop(client);
        server
            .set_read_timeout(Some(WAIT))
            .expect("a timeout of the read");
        assert_eq!(
            server.read(&mut [0; 1]).expect("the end of the connection"),
            0,
            "the client closed its end"
        );
        assert_eq!(holders(connection), Holders::Gone);
        assert_eq!(
            whose(&own(&server), &[(session(1), harness(std::process::id()))]),
            Whose::Untold(Untold::Gone)
        );
    }

    #[test]
    fn the_tree_names_a_process_and_its_parent_as_the_sources_do() {
        let child = started("waits");
        let id = child.id();
        let made = sources::process(id).expect("the child runs").made;
        assert_eq!(
            OfTheSystem::default().named(id),
            Named::Runs {
                made: Some(made),
                parent: Some(std::process::id()),
            },
            "the child, made as the sources read it, under this process"
        );
        ended(child);
        assert_eq!(
            OfTheSystem::default().named(id),
            Named::Gone,
            "a child that ended"
        );
    }
}

/// The reading of what Windows writes: the rows of its table, only where they lie in the buffer,
/// the table read again where it grew, and the holders that the rows name.
#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_SUPPORTED, NO_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        MIB_TCP_STATE_CLOSE_WAIT, MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_TIME_WAIT,
        MIB_TCPROW_OWNER_MODULE,
    };

    use super::super::system::{Entry, Row as _, TRIES, found, of_tables, port, read, rows};
    use super::*;

    /// A word of four bytes of a table as Windows lays it in memory.
    fn word(bytes: [u8; 4]) -> u32 {
        u32::from_ne_bytes(bytes)
    }

    /// A word of eight bytes of a buffer, which holds the words of four `first` and `second` in
    /// this order in memory.
    fn pair(first: u32, second: u32) -> u64 {
        let mut bytes = [0_u8; 8];
        bytes[..4].copy_from_slice(&first.to_ne_bytes());
        bytes[4..].copy_from_slice(&second.to_ne_bytes());
        u64::from_ne_bytes(bytes)
    }

    /// A state of a row.
    fn state(state: i32) -> u32 {
        u32::try_from(state).expect("a state")
    }

    /// The connection of these tests: from `127.0.0.1:8080` to the daemon at `127.0.0.1:50000`.
    fn connection() -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    /// The row of IPv4 of the client's end of the connection, in the state `state`, made by the
    /// process `process` at `made`, as Windows lays it in a buffer of words: twenty of them.
    fn laid(state: u32, process: u32, made: i64) -> [u64; 20] {
        let mut row = [0_u64; 20];
        row[0] = pair(state, word([127, 0, 0, 1]));
        row[1] = pair(word([0x1f, 0x90, 0, 0]), word([127, 0, 0, 1]));
        row[2] = pair(word([0xc3, 0x50, 0, 0]), process);
        row[3] = u64::from_ne_bytes(made.to_ne_bytes());
        row
    }

    /// A table of the rows `rows` as Windows writes it to a buffer of words: the count, and the
    /// rows.
    fn table(rows: &[[u64; 20]]) -> Vec<u64> {
        let mut words = vec![pair(u32::try_from(rows.len()).expect("a count"), 0)];
        for row in rows {
            words.extend_from_slice(row);
        }
        words
    }

    /// What the row of the client's end of the connection says, in the state `state`, made by the
    /// process `process` at `made`.
    fn entry(state: u32, process: u32, made: i64) -> Entry {
        Entry {
            local: connection().client,
            remote: connection().daemon,
            state,
            process,
            made,
        }
    }

    /// The holder `id`, whose end Windows made at `made`.
    fn maker(id: u32, made: u64) -> Holder {
        Holder {
            id,
            end_made: Some(made),
        }
    }

    #[test]
    fn a_port_of_the_table_is_in_the_order_of_the_network() {
        assert_eq!(port(word([0x1f, 0x90, 0, 0])), 8080);
    }

    #[test]
    fn rows_are_read_only_where_every_row_that_the_count_names_lies_in_the_buffer() {
        let one = table(&[laid(5, 77, 1234)]);
        let read: Vec<Entry> = rows::<MIB_TCPROW_OWNER_MODULE>(&one)
            .expect("one row")
            .iter()
            .map(|row| row.read())
            .collect();
        assert_eq!(read, [entry(5, 77, 1234)]);
        let mut two = one.clone();
        two[0] = pair(2, 0);
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&two).is_none(),
            "a count of two rows, where one lies in the buffer"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&one[..one.len() - 1]).is_none(),
            "a count of one row, where nineteen of its twenty words lie in the buffer"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[pair(u32::MAX, 0), 0]).is_none(),
            "a count past every buffer"
        );
        assert_eq!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[pair(0, 0)]).map(|rows| rows.len()),
            Some(0),
            "a table of no rows"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[]).is_none(),
            "a buffer without its count"
        );
    }

    #[test]
    fn a_table_that_grew_since_its_size_was_asked_is_read_again_with_the_size_it_needs() {
        let served = table(&[laid(5, 77, 1234)]);
        let needs = u32::try_from(size_of_val(served.as_slice())).expect("a size");
        let mut said = [8, 100, needs].into_iter();
        let mut given = Vec::new();
        let took = read::<MIB_TCPROW_OWNER_MODULE>(|buffer| {
            given.push(buffer.len());
            if let Some(size) = said.next() {
                return Some((ERROR_INSUFFICIENT_BUFFER, size));
            }
            buffer.get_mut(..served.len())?.copy_from_slice(&served);
            Some((NO_ERROR, needs))
        });
        assert_eq!(
            took.map(|rows| rows.iter().map(|row| row.read()).collect::<Vec<_>>()),
            Some(vec![entry(5, 77, 1234)])
        );
        assert_eq!(
            given,
            [0, 1, 13, 21],
            "the size asked with no buffer, then a buffer of each size that the table said"
        );
        let mut asked = 0;
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| {
                asked += 1;
                Some((ERROR_INSUFFICIENT_BUFFER, asked * 8))
            })
            .is_none(),
            "a table that grows at every read"
        );
        assert_eq!(asked, u32::try_from(TRIES + 1).expect("a count"));
        let mut answers = [ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_SUPPORTED].into_iter();
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| Some((answers.next()?, 8))).is_none(),
            "a read that fails"
        );
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| Some((ERROR_NOT_SUPPORTED, 0))).is_none(),
            "a question of the size that fails"
        );
    }

    #[test]
    fn the_holder_is_the_process_of_the_row_of_the_clients_end_with_the_time_of_the_end() {
        let estab = state(MIB_TCP_STATE_ESTAB);
        assert_eq!(
            found(connection(), [entry(estab, 77, 1234)]),
            Holders::Held(vec![maker(77, 1234)])
        );
        assert_eq!(
            found(
                connection(),
                [entry(state(MIB_TCP_STATE_CLOSE_WAIT), 77, 1234)]
            ),
            Holders::Held(vec![maker(77, 1234)]),
            "the daemon closed its end and the client has not"
        );
        assert_eq!(
            found(
                connection(),
                [entry(state(MIB_TCP_STATE_TIME_WAIT), 77, 1234)]
            ),
            Holders::Gone,
            "the client closed its end"
        );
        assert_eq!(
            found(connection(), [entry(estab, 0, 1234)]),
            Holders::Gone,
            "a row of no process"
        );
        let daemons = Entry {
            local: connection().daemon,
            remote: connection().client,
            ..entry(estab, 77, 1234)
        };
        assert_eq!(
            found(connection(), [daemons]),
            Holders::Gone,
            "the row of the daemon's end"
        );
        for made in [0, -1] {
            assert_eq!(
                found(connection(), [entry(estab, 77, made)]),
                Holders::Unanswered,
                "a row without its time, {made}"
            );
        }
        assert_eq!(
            found(
                connection(),
                [
                    entry(estab, 78, 30),
                    entry(estab, 77, 20),
                    entry(estab, 77, 10)
                ]
            ),
            Holders::Held(vec![maker(77, 10), maker(78, 30)]),
            "each process once, with its earliest end, in the order of the ids"
        );
    }

    #[test]
    fn a_table_of_ipv6_that_cannot_be_read_is_taken_as_empty() {
        let row = MIB_TCPROW_OWNER_MODULE {
            dwState: state(MIB_TCP_STATE_ESTAB),
            dwLocalAddr: word([127, 0, 0, 1]),
            dwLocalPort: word([0x1f, 0x90, 0, 0]),
            dwRemoteAddr: word([127, 0, 0, 1]),
            dwRemotePort: word([0xc3, 0x50, 0, 0]),
            dwOwningPid: 77,
            liCreateTimestamp: 1234,
            ..MIB_TCPROW_OWNER_MODULE::default()
        };
        assert_eq!(
            of_tables(connection(), Some(vec![row]), None),
            Holders::Held(vec![maker(77, 1234)])
        );
        assert_eq!(
            of_tables(connection(), None, Some(Vec::new())),
            Holders::Unanswered,
            "without the table of IPv4"
        );
    }

    /// Windows names the process that made the client's end after it ended, and may give its id to
    /// a later process: the climb from the row takes that one for a later process.
    #[test]
    fn a_process_made_after_the_clients_end_under_the_id_of_its_maker_is_a_later_one() {
        let estab = state(MIB_TCP_STATE_ESTAB);
        assert_eq!(
            climbed(
                &found(connection(), [entry(estab, 4, 45)]),
                &[(session(1), under(3, 30))],
                &mut five()
            ),
            Whose::Session(session(1)),
            "the process 4, made at 40, made the end at 45"
        );
        let mut tree = five();
        assert_eq!(
            climbed(
                &found(connection(), [entry(estab, 4, 35)]),
                &[(session(1), under(9, 5))],
                &mut tree
            ),
            Whose::Untold(Untold::Gone),
            "the process 4, made at 40, under the id of the one that made the end at 35"
        );
        assert_eq!(tree.asked, [4], "the climb goes no further");
    }
}

/// The reading of what Linux writes: a row of its tables, as a machine whose bytes run from the
/// lowest writes it, and the holders that the walk of `/proc` finds.
#[cfg(target_os = "linux")]
mod linux {
    use std::io;

    use super::super::system::{Walked, decided};
    use super::*;

    /// The row of the client's end of a connection from `127.0.0.1:8080` to `127.0.0.1:50000`, of
    /// the user 1000, whose socket has the inode 12345.
    #[cfg(target_endian = "little")]
    const ROW: &str = "   3: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0000000000000000 20 4 30 10 -1";

    #[cfg(target_endian = "little")]
    fn connection() -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn a_row_of_the_table_reads_as_linux_writes_it() {
        use super::super::system::read;

        assert_eq!(read(ROW, connection()), Some((1000, 12345)));
        let mapped = ROW.replace("0100007F:", "0000000000000000FFFF00000100007F:");
        assert_eq!(
            read(&mapped, connection()),
            Some((1000, 12345)),
            "a socket of IPv6 that reaches an address of IPv4 names it as IPv6 maps it"
        );
        let daemons = Connection {
            daemon: connection().client,
            client: connection().daemon,
        };
        assert_eq!(read(ROW, daemons), None, "the row of the other end");
        assert_eq!(
            read(&ROW.replace("1F90", "1F91"), connection()),
            None,
            "the row of another port"
        );
        assert_eq!(
            read(&ROW.replace("0100007F:1F90", "0100007G:1F90"), connection()),
            None,
            "an address that is not hexadecimal"
        );
        assert_eq!(
            read(ROW.split(" 12345 ").next().expect("a row"), connection()),
            None,
            "a row that ends before its inode"
        );
    }

    /// What a walk found: the holders `held`, and whether a process refused, or a read failed.
    fn walked(held: &[u32], refused: bool, failed: bool) -> Walked {
        Walked {
            held: held.iter().copied().collect(),
            refused,
            failed,
        }
    }

    /// A row that is not read again.
    fn unread() -> io::Result<Option<(u32, u64)>> {
        panic!(
            "the row is read again only where no process holds the end, none refused, and no read failed"
        )
    }

    #[test]
    fn the_processes_that_hold_the_end_are_its_holders_and_no_row_is_read_again() {
        assert_eq!(
            decided(1000, 1000, &walked(&[7, 3], true, true), unread),
            held(&[3, 7]),
            "the processes that showed their descriptors and hold the end"
        );
    }

    #[test]
    fn a_socket_of_another_user_or_a_process_that_refused_is_refused() {
        assert_eq!(
            decided(1001, 1000, &walked(&[], false, false), unread),
            Holders::Refused,
            "a socket of another user, whose processes show their descriptors to no other user"
        );
        assert_eq!(
            decided(1000, 1000, &walked(&[], true, false), unread),
            Holders::Refused,
            "a process that did not show its descriptors"
        );
    }

    #[test]
    fn a_read_of_the_walk_that_failed_is_unanswered() {
        assert_eq!(
            decided(1000, 1000, &walked(&[], false, true), unread),
            Holders::Unanswered
        );
    }

    #[test]
    fn where_no_process_holds_the_end_the_row_read_again_tells_whether_it_is_gone() {
        for (again, holders, why) in [
            (Ok(None), Holders::Gone, "the row is gone"),
            (
                Ok(Some((1000, 0))),
                Holders::Gone,
                "the row has no inode now",
            ),
            (
                Ok(Some((1000, 12345))),
                Holders::Unanswered,
                "the row still names the inode",
            ),
            (
                Err(io::Error::other("a read of the table")),
                Holders::Unanswered,
                "the row is not read again",
            ),
        ] {
            assert_eq!(
                decided(1000, 1000, &walked(&[], false, false), || again),
                holders,
                "{why}"
            );
        }
    }
}

/// What the calls of macOS that read the processes say, which the tests of every system of the
/// family of Unix read.
#[cfg(unix)]
mod libproc {
    use core::ffi::c_int;

    use super::super::libproc::{TRIES, Unread, answered, listed};

    #[test]
    fn a_call_that_gives_nothing_failed_where_the_system_says_why() {
        assert_eq!(answered(64, 0), Ok(64));
        assert_eq!(
            answered(64, libc::EPERM),
            Ok(64),
            "a count, after the error of an earlier call"
        );
        assert_eq!(answered(0, 0), Ok(0), "a call that wrote nothing");
        assert_eq!(answered(0, libc::ESRCH), Err(Unread::Gone));
        assert_eq!(answered(0, libc::EPERM), Err(Unread::Refused));
        assert_eq!(answered(0, libc::EACCES), Err(Unread::Refused));
        assert_eq!(answered(0, libc::EIO), Err(Unread::Failed));
        assert_eq!(answered(-1, 0), Err(Unread::Failed));
    }

    #[test]
    fn a_list_of_the_processes_that_fills_its_room_is_read_again_with_more() {
        let running: Vec<c_int> = (1..=150).collect();
        let mut given = Vec::new();
        let ids = listed(10, |room| {
            given.push(room.len());
            let wrote = running.len().min(room.len());
            room[..wrote].copy_from_slice(&running[..wrote]);
            c_int::try_from(wrote).expect("a count")
        });
        assert_eq!(ids, Some(running.clone()));
        assert_eq!(
            given,
            [74, 148, 296],
            "room for the count and 64 more, and twice that where the list filled it"
        );
        let mut tries = 0;
        assert_eq!(
            listed(10, |room| {
                tries += 1;
                c_int::try_from(room.len()).expect("a count")
            }),
            None,
            "a list that fills every room"
        );
        assert_eq!(tries, TRIES);
        assert_eq!(listed(10, |_| -1), None, "a list that failed");
        assert_eq!(listed(-1, |_| 0), None, "a count that failed");
    }
}

/// The reading of what macOS writes: an end of a socket, and the descriptors of a process of
/// another user.
#[cfg(target_os = "macos")]
mod macos {
    use core::ffi::c_int;

    use super::super::libproc::Unread;
    use super::super::system::{end, own_user, sockets};

    /// A port as macOS keeps it: in the order of the network, as a number of the machine.
    fn port(port: u16) -> c_int {
        c_int::from(port.to_be())
    }

    #[test]
    fn an_end_of_a_socket_reads_as_macos_writes_it() {
        let mut four = [0_u8; 16];
        four[12..].copy_from_slice(&[127, 0, 0, 1]);
        assert_eq!(
            end(0x1, four, port(8080)),
            Some("127.0.0.1:8080".parse().expect("an end"))
        );
        let six = std::net::Ipv6Addr::LOCALHOST.octets();
        assert_eq!(
            end(0x2, six, port(50000)),
            Some("[::1]:50000".parse().expect("an end"))
        );
        assert_eq!(end(0, four, port(8080)), None, "an end of no family");
        assert_eq!(end(0x1, four, -1), None, "a port out of range");
    }

    /// macOS gives 0 where it refuses to list the descriptors of a process, here the first
    /// process, launchd, which is the administrator's: the refusal is told as one, and not taken
    /// for a process with no descriptors. An administrator may list them, and so tells nothing.
    #[test]
    fn the_descriptors_of_a_process_of_another_user_are_refused() {
        if own_user() == 0 {
            return;
        }
        assert!(
            matches!(sockets(1), Err(Unread::Refused)),
            "the descriptors of launchd"
        );
    }
}
