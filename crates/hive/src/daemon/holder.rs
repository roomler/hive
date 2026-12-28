//! Who holds a connection to the daemon: the processes at the other end of a connection on the
//! loopback address, and whether they are a session's.
//!
//! An agent runs as the person's user, so it can read the token of `api.json` and ask the API as
//! the person. A request that comes from the process of a session's harness, or from a child of it
//! at any depth, is that session's and never the person's (ticket #130). The daemon reads that from
//! the system in two steps, each written once per system, and says so where the system does not
//! tell it. It asks the system nothing of this until it is asked ([`told`]), so a request that
//! does not ask costs no more than the two ends that the listener keeps.
//!
//! # The holders
//!
//! The listener keeps the two ends of each connection that it takes ([`Connection`], `listen.rs`).
//! The system names the processes that hold the client's end ([`holders`]):
//!
//! - Windows keeps a table of the connections of TCP, each with the process that made its socket
//!   and the time at which the system made the socket (`GetExtendedTcpTable` with
//!   `TCP_TABLE_OWNER_MODULE_ALL`, for IPv4 and for IPv6). The row whose local end is the client's
//!   and whose remote end is the daemon's names the process, with that time
//!   ([`Holder::end_made`]). A row in a state in which the client has closed its end, or owned by
//!   no process, is gone, and a row without its time makes the answer none. A table of IPv6 that
//!   cannot be read is taken as empty, as Linux takes a system without IPv6, so an end that it
//!   alone would name is gone.
//! - Linux keeps the same table without the process (`/proc/net/tcp` and `/proc/net/tcp6`), with
//!   the user and the inode of each socket. The processes whose descriptors name that inode
//!   (`/proc/<id>/fd`) hold it. A row with no inode is one that no process holds: gone.
//! - macOS keeps no such table for a user. The daemon asks each process for its descriptors
//!   (`proc_pidinfo` with `PROC_PIDLISTFDS`) and for what each socket among them is
//!   (`proc_pidfdinfo` with `PROC_PIDFDSOCKETINFO`), and the processes with a socket of TCP whose
//!   local end is the client's and whose remote end is the daemon's hold it.
//!
//! On Linux and macOS a socket that a process handed on to a child is held by both, so the holders
//! are a list. Windows names the process that made the socket, and goes on naming it after that
//! process ended, while a child that it handed the socket to still holds it: the climb starts from
//! the process that made it, and takes a process of its id made after the socket for a later one
//! (The climb).
//!
//! Linux and macOS show the descriptors of a process of another user to no one but an
//! administrator, and Linux shows those of a process that asked to hide them to nobody else either,
//! as the `sshd` that carries a tunnel does. Of a process that holds a capability which the daemon does not,
//! Linux lists the descriptors and refuses what each of them is, so that process hides as well. systemd gives
//! one (`cap_wake_alarm`, since its version 254) to a login at the machine, and so to every program of a
//! desktop that is started from that login and not by the manager of the user, whose services hold none. Where no process that shows them holds the client's end,
//! Linux still says one thing: the user of the socket, in the table. One of another user is held by a
//! program of that user ([`Holders::AnotherUsers`]). One of the daemon's own user is taken to be held by a
//! process of that user that hides, and the daemon names each of these ([`Holders::Hidden`]). It is so for the
//! person's, and not for every one that a program means to conceal (The limits). The manager that systemd
//! keeps for each user who is logged in and the `(sd-pam)` beside it hide too, on nearly every machine, and hold
//! no connection to the daemon. So neither is a reason to think that one that hides holds this one: where no
//! other process of the user hides, the system refused. Beside others they are named with them, since any
//! program can take their names. One that ended and
//! that the program which started it did not collect shows its descriptors to nobody either, and holds none, so
//! it is passed over, and so is one that was collected before its lines were read: the row is read after that,
//! and a child to which it left the connection is in the next look. A process whose first thread ended while others run looks the same but for the number of
//! its threads, and it may hold the connection. On macOS the
//! system refused ([`Holders::Refused`]) where the daemon's own end of the connection, which the daemon
//! reads of itself, still stands and a process did not show its descriptors. An end that no process holds any more is gone ([`Holders::Gone`]): on Windows where
//! no row that a process holds is the client's, on Linux where its row is gone or has no inode,
//! and on macOS where the daemon's own end stands no more. Where the system says neither, the
//! answer is none ([`Holders::Unanswered`]), as where a question fails, such as a read of `/proc`
//! with too many files open.
//!
//! # The daemon's own end
//!
//! The two ends name the connection only while it stands. A client that resets its end frees its
//! port at once, and a later connection from that port to the daemon has the same two ends, so the
//! system names the processes of the later one. So [`told`] looks at the daemon's own end of the
//! connection after it asked for the holders ([`OwnEnd::stands`], which the listener gives:
//! `listen::connection`). While the daemon's end stands, its socket open and connected to the
//! client's end, the system gives those two ends to no other connection, so the holders that it
//! named were those of this one. Where it stands no more, the connection is untold, gone.
//!
//! The daemon reads it of its socket ([`stands`]): the system names the client's end as the other
//! end of the socket, which Linux and macOS cease to do once the connection was reset. Windows
//! names it all the same, so there the daemon also reads the state of the socket (`WSAIoctl` with
//! `SIO_TCP_INFO`), which stands where the connection stands or where the client alone closed its
//! end.
//!
//! # The climb
//!
//! From each holder the daemon climbs the tree of processes ([`climbed`]): the process, then its
//! parent, then the parent of that, each as the system names it now ([`Named`]): whether it runs,
//! the time at which the system made it, in the unit of `sources::Process`, and the id of its
//! parent. Windows names both of every process in one snapshot for the whole climb
//! (`NtQuerySystemInformation` with `SystemProcessInformation`), Linux in `/proc/<id>/stat`, and
//! macOS by `proc_pidinfo`. None of the three opens a process, so the climb goes past one that this
//! user may not open, as the service of Windows that starts the browser and the terminal of a
//! person.
//!
//! - A process that the watch holds as the harness of a session (`watch.rs`, `Held::Under`), the
//!   same id and the same time of making, makes the connection that session's
//!   ([`Whose::Session`]).
//! - The climb ends with no session ([`Whose::NoSession`]) at the root, a process whose parent is
//!   no process (the id 0, or its own id), and at a process made before the harness of every
//!   session: every process above it was made earlier still, so none of them is a harness. The
//!   second keeps the climb away from the processes of the system that a user may not ask about,
//!   as the protected processes of Windows.
//! - The holder itself has to be one that the system names. Where it is gone, or was made after the
//!   client's end, so that it is a later process under the id of the one that made the end (Windows
//!   says when it made the end), the process that held it ended ([`Untold::Ended`]). Where the system
//!   refuses it or the question fails, it named nobody. The connection is untold in each
//!   ([`Whose::Untold`]).
//! - Above the holder the climb can break off, and the connection is then not placed
//!   ([`Whose::Unplaced`]): no session's harness was met, and what stood further up is not known.
//!   So it is at a parent that is gone, and at one made after its child, which is a later process
//!   under the id of a parent that ended ([`Untold::Gone`]). Windows keeps the id of a parent that
//!   ended, so this is where the climb from an orphan ends there, as that of a browser or a
//!   terminal whose starter ended, which many a person's are. Windows gives that id to any later
//!   process, so also to one below the orphan, which the climb came by, as the program that sent the
//!   request, its shell or its terminal. It is told by its time like any other. Linux and macOS hand an orphan to
//!   another parent, the first process or the nearest above it that takes up orphans, and the climb
//!   goes on from that one. A parent that the system refuses to name breaks the climb off
//!   ([`Untold::Refused`]).
//! - macOS names the parent of a process of another user but not its time of making, and the climb
//!   goes on from it: it is no harness, since the daemon answered of each harness that it holds. But
//!   where its id is that of a harness, a climb that meets no session is not placed, refused.
//! - A process whose id the watch holds as the harness of a session whose question failed
//!   (`Held::Unanswered`) is taken for that harness where it runs the program of one
//!   (`harness.rs`) and the climb meets no other.
//! - A climb at which a question fails, that meets a process twice which was not made after its child, or that
//!   passes [`CLIMB_MOST`] processes says nothing of what stands further up, and nothing in the system makes a
//!   person's program such a one: the connection is untold ([`Untold::Unanswered`]), so the question is asked
//!   once more.
//!
//! A connection is a session's where the climb from any of its holders meets that session's
//! harness, or an environment on that climb leads to one (The environment). Otherwise the first
//! holder, by its id, that is untold makes it untold, and where none is, the first that is not
//! placed makes it so. A connection whose holders the system did not tell is untold for that
//! reason.
//!
//! Of the processes that hide, one holds the connection and nobody says which, so it is untold as
//! well, and the climb from each of them says more: where one stands below a session, the connection
//! may be that session's ([`Untold::HiddenBelow`]); where each climb ended with no session, it is held
//! by a program that no session started, as far as the tree tells ([`Untold::Hidden`]); and where one
//! broke off, nobody can tell, for the reason of the climb: the system refused ([`Untold::Refused`]), or a
//! process went away or was not read, and the same question may get another answer
//! ([`Untold::Unanswered`]). What each counts for is decided where the request is judged
//! (`inbox/sender.rs`).
//!
//! # The environment
//!
//! A program that starts another in its own place, or that ends once it started it, takes the
//! command out of the tree of its session. That is no trick: Git Bash on Windows does so for
//! everything that `timeout`, `env`, `nohup`, `xargs` or a further `bash -c` starts, and so does a
//! shell that puts a command into the background and ends, on every system. So where a climb met no
//! harness, the daemon asks each process that it passed, from the holder on, for the variable by
//! which a harness names itself to what it starts (`harness.rs`, `sources::variable`). The process
//! that it names, made no later than the one that names it, is climbed from as a holder is: where
//! that climb meets the harness of a session, the connection is that session's. The processes that
//! it passes are asked in turn, for a harness that was started below another. The environment of a holder
//! that is empty is that of a process whose program Linux still puts in place, so it says nothing yet: a
//! connection that no session is found for is then not placed, and the question is asked once more
//! ([`Whose::asks_again`]). A number says nothing
//! of itself: the system gives the id of a harness that ended to any later process, which may stand
//! below another session. So the process of the number has to be one that the watch holds, or one
//! that runs the program of a harness.
//!
//! A process that was made before the harness of every session was started below none, and is not
//! asked. An environment that does not read, and one that names no such process, change nothing: the
//! connection is what the climb made of it, and one that is not placed says what the environment of
//! its holder was ([`Whose::Unplaced`]), which holds what everything above it handed down. So a
//! failed read makes nothing a session's.
//!
//! Two answers are none of these and leave the connection untold:
//!
//! - The holder ended before its environment was asked for ([`Untold::Ended`]). A program can send a
//!   request, leave the connection to a child and end, and the child reads the answer. Windows goes on
//!   naming the program as the holder. Where it ends after the snapshot of the processes was taken, the
//!   climb begins there, and below a program such as `timeout` it ends there too: nothing is left
//!   that says what started it. Linux shows an environment to all to whom it shows the descriptors of the
//!   process, and it refuses both once the process ends. So there a holder that was found by its descriptors
//!   and does not give its environment is one that ended.
//! - The climb broke off, and neither the holder nor any process that it passed shows all that it goes by
//!   ([`Untold::Bare`], Windows). So it is with a program of Git Bash's own, a script of `bash` or `perl`
//!   among them, and with every program of Cygwin and MSYS2: their runtime ends the process that starts
//!   the next, and keeps the variables to itself (`sources.rs`, Its program and its environment). One
//!   process of the climb that shows an environment is enough to place it as above, since each hands
//!   its own to the next. So the person's `hive`, `curl` and browser are placed, which are no programs of that
//!   runtime, also where one of them stands in between.
//!
//! The system refuses the environment of a process with more
//! rights than the daemon, and so of everything that a session with more rights starts. What a
//! sender that does not read counts for while such a session runs is decided where the answer is
//! judged (`inbox/sender.rs`).
//!
//! # A harness that no session names
//!
//! A route that asks who sent a request (`inbox/sender.rs`, Who sent it) writes a name under it, so there
//! the look answers one question more ([`Told::below`]): whether a harness started the holder that is the
//! harness of no session that the watch holds. So it is with one whose first hook is on its way, and in a
//! profile without Hive's hooks. From each holder the daemon climbs to the first harness that the watch
//! holds, or to the root, also past a process that was made before every harness that it holds. A process on
//! that way that runs the program of a harness is one, and so is the process that an environment there names
//! as the harness below which it was started, also where it runs no more: what a session leaves running
//! still names it. `harness.rs` knows the program of Claude Code alone, so what another harness starts is told as
//! what no harness started.
//!
//! Where that climb broke off and neither the holder nor anything that it passed shows an environment, nothing
//! says whether a harness started it ([`Below::Unshown`]). So it is on Windows with a script of Git Bash, with
//! what runs with more rights than the daemon and whose starter ended, and everywhere with a holder that ended
//! before it was asked. That is said whether the watch holds a harness or none, where the climb of a refusal
//! asks nothing.
//!
//! It is said as well of a holder whose own environment tells nothing, wherever its climb ends, but where that
//! meets a harness or an environment above the holder names one. So it is with a holder that ended under the look,
//! as a program that sends its request, leaves the connection to a child and ends, and with one whose environment
//! is empty, as Linux still puts its program in place. What a harness started and left behind stands below another
//! program by then, whose own environment says nothing of it. So the question is asked once more. Where Linux shows
//! what a holder holds and not its environment, that is a holder on its way out as well ([`Tree::shows_both`]). A
//! program that was started with nothing in its environment stays nobody's.
//!
//! A process above the holder that ended under the look can have been a harness, as below it a script of Git Bash
//! can stand, which shows nothing. So it is the same with that one, where nothing below it showed an environment
//! and the climb does not come to the harness of a session further up, which counts as anywhere. An empty
//! environment above the holder counts as one that does not read.
//!
//! Of the processes that hide each is climbed from, as for a session, and a harness above one of them counts:
//! it may be that one that holds the connection. A harness that hides itself shows no environment, but Linux
//! gives its name to everyone, so one that runs as `claude` is found there and what it starts is nobody's.
//!
//! One end that breaks off on Windows is a root all the same: the process of the system that starts every service
//! (`wininit.exe`), whose own starter ends as the system starts. The daemon may read neither its environment nor
//! those of most services. A service that forwards a connection stands below it, as the ssh server at the
//! near end of a tunnel to a page, so what comes through there is no harness's. The snapshot names that process
//! by its name in the session 0, which holds no program of a desktop. Any process of which Windows tells neither the
//! program nor the environment would be too much to take for a root: one of a harness that runs as another user
//! is such a process. And a daemon of an administrator may read the program of the real one.
//!
//! No refusal goes by these answers, since the harness of the person's own is no session's.
//!
//! # The limits
//!
//! The tree is the system's record of who started whom, and an environment is what a process was
//! given and may have changed. A process that leaves the tree of its session and carries no variable
//! of its harness is no longer seen as the session's: one that a service of the system starts, or
//! WMI, or `cron`, whose environment is that of the service, and one that left the tree after its
//! starter took the variable away. On Linux the second is still seen where Hive launched the session, below the keeper
//! (`watch/keepers.rs`). macOS shows no environment of the programs that it protects, its
//! own among them. Ticket #130 names this, and the presence of block B29 covers the short list of
//! answers that need more.
//!
//! The variable goes with everything that a session starts, so a terminal or a browser that a
//! session opened is that session's for as long as its harness runs, and what the person sends from
//! it is refused. The refusal names the session (`inbox/sender.rs`).
//!
//! The holders are the processes that hold the client's end when the daemon asks, which need not be
//! the one that wrote the request: on Linux and macOS a process that hands its end on to another
//! and closes its own is no longer named, and the other is. The look at the daemon's own end tells
//! a later connection on the same two ends from this one, and no more.
//!
//! A program can hold a connection where no process shows it and none hides: while the socket is under way from
//! one process to another or to itself (`SCM_RIGHTS`), or in the descriptors of a thread that keeps its own
//! (`unshare` with `CLONE_FILES`). Linux says of such a one what it says of one that hides, so where a process
//! of the user hides below no session, as the `sshd` of a login, the connection of a session's program that does
//! this is told as that one's ([`Untold::Hidden`]). A program that leaves its connection to a child while the
//! daemon looks is named by nobody either, as it ended before it was read and the child came after the list. The
//! next look names the child ([`Whose::asks_again`]). One that goes on leaving it to another outruns every look.
//!
//! The questions are asked one after the other, so a process that ends between two of them, and
//! whose id the system gives to another within that time, can be taken for the later one. Windows
//! and macOS keep the time of a process, and Windows that of a socket, from the clock of the node,
//! so where that clock was set back between the start of a parent and that of its child, or
//! between the start of a process and the making of its socket, the climb takes the one for a later
//! process and breaks off there, or takes the child for one made before every harness and ends with
//! no session.
//!
//! # One look for all that wait
//!
//! A look walks every process of the node, and on Linux and macOS every descriptor of each. So one
//! look is made at a time, and it answers every question that waited as it began ([`Looks`]): the
//! holders of all their connections from one walk, and each process asked once for all the climbs. A
//! question that comes during a look waits for the end of it and is answered by the next. So a
//! question waits for two looks at the most, however many come beside it: one that takes what only
//! the person does is not held up behind a flood of others. The daemon serves a bounded count of
//! connections (`listen::CONNECTIONS_MOST`), and each of them asks one question at a time, so that
//! many wait at the most and no more. Nothing is kept from one look to the next.
//!
//! [`told`] is called off the workers of the runtime, through `tokio::task::spawn_blocking`, and
//! outside the lock of the hub.

#![warn(
    clippy::undocumented_unsafe_blocks,
    reason = "every call of the system here says why it is sound, in a comment that begins SAFETY"
)]

use std::collections::{BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use hive_core::id::{RANDOM_BYTES, SessionId};
use hive_core::time::Timestamp;

use super::harness::{self, Around, Role};
use super::sources::{self, Process};
use super::watch::Held;

/// The most processes that a climb passes before it breaks off and says nothing: more than the depth of any
/// tree that the programs of a person make. A program can make a deeper one, and is refused for it.
pub const CLIMB_MOST: usize = 1024;

/// A connection to the daemon, by its two ends as its socket names them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Connection {
    /// The daemon's end: the address and the port that it listens on.
    pub daemon: SocketAddr,
    /// The client's end: the address and the port that the client connected from.
    pub client: SocketAddr,
}

impl Connection {
    /// Whether a socket whose local end is `local` and whose remote end is `remote` is the
    /// client's end of this connection.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    fn is_clients(self, local: SocketAddr, remote: SocketAddr) -> bool {
        same(local, self.client) && same(remote, self.daemon)
    }

    /// Whether a socket whose local end is `local` and whose remote end is `remote` is the
    /// daemon's end of this connection.
    #[cfg(target_os = "macos")]
    fn is_daemons(self, local: SocketAddr, remote: SocketAddr) -> bool {
        same(local, self.daemon) && same(remote, self.client)
    }
}

/// Whether two ends are one: the same port, and the same address, where an IPv4 address that IPv6
/// maps is that IPv4 address, as a socket of IPv6 that reaches an address of IPv4 names it.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn same(one: SocketAddr, other: SocketAddr) -> bool {
    one.port() == other.port() && one.ip().to_canonical() == other.ip().to_canonical()
}

/// The daemon's own end of a connection that its listener took, as the handler of a request on it
/// finds it (`listen::connection`, the module doc, The daemon's own end).
pub trait OwnEnd {
    /// The two ends of the connection, as the listener took it.
    fn connection(&self) -> Connection;

    /// Whether the daemon's end stands: its socket is open, and connected to the client's end that
    /// the listener took.
    fn stands(&self) -> bool;
}

/// Whether the daemon's end of a connection, the socket of `stream`, stands: the system names
/// `client` as its other end, and on Windows holds it in a state in which the connection stands, or
/// in which the client alone closed its end (the module doc, The daemon's own end).
pub fn stands(stream: &std::net::TcpStream, client: SocketAddr) -> bool {
    #[cfg(windows)]
    let open = system::open(stream);
    #[cfg(not(windows))]
    let open = true;
    stream.peer_addr().is_ok_and(|peer| peer == client) && open
}

/// A process that holds the client's end of a connection, as the system names it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Holder {
    /// Its id.
    pub id: u32,
    /// The time at which the system made the client's end, in the unit of `sources::Process`,
    /// where the system names the process that made it (Windows): that process was made no later,
    /// so a process of the id made after it is a later one (the module doc, The climb).
    pub end_made: Option<u64>,
}

/// What the system says of the processes that hold the client's end of a connection (the module
/// doc, The holders).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Holders {
    /// These processes hold it, in ascending order of their ids and each once.
    Held(Vec<Holder>),
    /// No process holds it: the client closed its end, or the connection is there no more.
    Gone,
    /// A program of another user holds it, by the user that the system names for the socket (Linux).
    AnotherUsers,
    /// One of these processes holds it, all that are of the user of the daemon and hide their
    /// descriptors (Linux), in ascending order of their ids and each once.
    Hidden(Vec<Holder>),
    /// The system refused to show a process that may hold it, as one of another user, or on Linux the
    /// manager of this one and its `(sd-pam)` where nothing else of this user hides.
    Refused,
    /// The question failed, and the system said neither.
    Unanswered,
}

/// Why the daemon cannot tell, or not to the end, whose a connection is (the module doc, The climb).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Untold {
    /// No process holds the connection, the daemon's end of it stands no more, or a process on the
    /// climb is gone.
    Gone,
    /// The process that the system named as the holder ended (the module doc, The environment).
    Ended,
    /// Neither the holder nor any process that the climb passed shows all that it goes by, as programs of
    /// Git Bash's own (the module doc, The environment).
    Bare,
    /// The system refused a question.
    Refused,
    /// A question failed, or what the system said is no tree, or one deeper than a climb goes.
    Unanswered,
    /// A program of another user holds the connection.
    AnotherUsers,
    /// A process of the user of the daemon that hides its descriptors holds the connection, and no
    /// such process stands below a session.
    Hidden,
    /// Such a process holds it, and one of them stands below this session, whose harness runs as the
    /// process of this id.
    HiddenBelow(SessionId, u32),
}

/// Whether the system refuses to say who holds the connection of a browser on another machine
/// ([`Untold::Refused`]), as macOS does: the program that carries it here is another user's or hides, and macOS
/// tells of neither. Linux tells of both, and refuses where nothing of the person's holds the connection.
pub const REFUSED_MAY_BE_ELSEWHERE: bool = cfg!(target_os = "macos");

/// Whose a connection is (the module doc, The climb).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Whose {
    /// The session's, by the harness that runs as the process of this id: that process holds the
    /// connection, or a child of it does, at any depth, or one that was started below it as its
    /// environment says.
    Session(SessionId, u32),
    /// No session's: the climb from every holder ended without the harness of a session.
    NoSession,
    /// A process that the system names holds it, and its climb met no harness and broke off before
    /// its end, for this reason: whether a session stood further up is not known. The environments
    /// that were asked lead to no session. That of the holder says this, or where it names no
    /// harness, that of a process above it does.
    Unplaced(Untold, Around),
    /// The system names no process that holds it, for this reason.
    Untold(Untold),
}

impl Whose {
    /// Whether the same question may get another answer: the connection or a process went away under the
    /// question, which may have left the connection to another that the system names from then on, or the
    /// question failed. So may one that is laid to a process that hides, or that the system refused: a program
    /// that left its connection to a child under the look ended before it was read, and the child came after
    /// the list, so no process was seen to hold it. The next look lists that child. And a holder whose
    /// environment was empty may name a harness once its program is in place.
    pub fn asks_again(self) -> bool {
        match self {
            Self::Untold(why) => match why {
                Untold::Gone
                | Untold::Ended
                | Untold::Unanswered
                | Untold::Hidden
                | Untold::Refused => true,
                Untold::Bare | Untold::AnotherUsers | Untold::HiddenBelow(..) => false,
            },
            Self::Unplaced(_, around) => around == Around::Empty,
            Self::Session(..) | Self::NoSession => false,
        }
    }
}

/// What one look says of a connection.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Told {
    /// Whose it is.
    pub whose: Whose,
    /// Whether a harness that is the harness of no session that the watch holds started it.
    pub below: Below,
}

impl Told {
    /// Whether the same question may get another answer ([`Whose::asks_again`]). A holder that went away
    /// under the question shows nothing either, and where no harness is known the climb does not say that it
    /// went.
    pub fn asks_again(self) -> bool {
        self.whose.asks_again() || self.below == Below::Unshown
    }
}

impl From<Whose> for Told {
    fn from(whose: Whose) -> Self {
        Self {
            whose,
            below: Below::NoHarness,
        }
    }
}

/// Whether a harness that is the harness of no session that the watch holds started a process which holds a
/// connection (the module doc, A harness that no session names).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Below {
    /// None did, as far as the system says, or it was not asked.
    NoHarness,
    /// The one that runs, or ran, as the process of this id did.
    Harness(u32),
    /// Nothing says it: the climb broke off, and neither the holder nor anything that it passed shows an
    /// environment, or that of the holder is empty or gone with it.
    Unshown,
}

/// What the system says of the process of an id: one step of the climb.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Named {
    /// A process of the id runs.
    Runs {
        /// The time at which the system made it, in the unit of `sources::Process`, where the
        /// system says it: macOS says it of a process of this user alone.
        made: Option<u64>,
        /// The id of its parent, `None` at the root of the tree.
        parent: Option<u32>,
    },
    /// No process of the id runs.
    Gone,
    /// The system refused the question.
    Refused,
    /// The question failed, and the system said neither.
    Unanswered,
}

/// The questions of a climb: what the system says of a process.
pub trait Tree {
    /// What the system says of the process of the id `id`.
    fn named(&mut self, id: u32) -> Named;

    /// What the environment of `process` says of the harness below which it was started.
    fn around(&mut self, process: Process) -> Around;

    /// Whether `process` can be the harness of a session.
    fn role(&mut self, process: Process) -> Role;

    /// Whether the process of the id `id` is the one with which Windows starts every service, above which
    /// nothing runs (the module doc, A harness that no session names).
    fn starts_the_services(&mut self, id: u32) -> bool {
        let _ = id;
        false
    }

    /// Whether the system shows the environment of a process to all to whom it shows its connections, so that
    /// a holder that does not give its own runs no more (the module doc, The environment). A tree that does not
    /// say so counts as one that does not show it, which refuses more.
    fn shows_both(&self) -> bool {
        false
    }
}

/// The system's own tree of processes. On Windows it holds the snapshot of the processes that its
/// first question takes, so a climb asks one value of it.
#[derive(Default)]
pub struct OfTheSystem(system::Asked);

impl Tree for OfTheSystem {
    fn named(&mut self, id: u32) -> Named {
        self.0.named(id)
    }

    fn around(&mut self, process: Process) -> Around {
        harness::named_in(|name| sources::variable(process, name))
    }

    fn role(&mut self, process: Process) -> Role {
        harness::of_the_system(process)
    }

    #[cfg(windows)]
    fn starts_the_services(&mut self, id: u32) -> bool {
        self.0.starts_the_services(id)
    }

    fn shows_both(&self) -> bool {
        cfg!(target_os = "linux")
    }
}

/// A tree that is asked once of each process, and gives every later question its first answer: that
/// of one look, for all the questions that it answers.
struct Once<T> {
    tree: T,
    named: HashMap<u32, Named>,
    around: HashMap<Process, Around>,
    roles: HashMap<Process, Role>,
}

impl<T: Tree> Once<T> {
    fn new(tree: T) -> Self {
        Self {
            tree,
            named: HashMap::new(),
            around: HashMap::new(),
            roles: HashMap::new(),
        }
    }
}

impl<T: Tree> Tree for Once<T> {
    fn named(&mut self, id: u32) -> Named {
        let tree = &mut self.tree;
        *(self.named.entry(id)).or_insert_with(|| tree.named(id))
    }

    fn around(&mut self, process: Process) -> Around {
        let tree = &mut self.tree;
        *(self.around.entry(process)).or_insert_with(|| tree.around(process))
    }

    fn role(&mut self, process: Process) -> Role {
        let tree = &mut self.tree;
        *(self.roles.entry(process)).or_insert_with(|| tree.role(process))
    }

    /// What the tree says of it, which asks the system nothing more.
    fn starts_the_services(&mut self, id: u32) -> bool {
        self.tree.starts_the_services(id)
    }

    fn shows_both(&self) -> bool {
        self.tree.shows_both()
    }
}

/// The processes that hold the client's end of `connection` (the module doc, The holders).
#[cfg(test)]
pub fn holders(connection: Connection) -> Holders {
    let mut found = system::holders(&[connection]);
    found.pop().expect("an answer for the connection")
}

/// Whose the connection of `own` is, of the sessions whose harnesses `harnesses` names, as the
/// watch holds them (`Watched::harnesses`), and where it is asked `for_a_name`, whether a harness that none
/// of them has started it. It asks the system of every process, in one look for all
/// the questions that wait, so it is called off the workers of the runtime and outside the lock of
/// the hub (the module doc, One look for all that wait).
pub fn told(own: &dyn OwnEnd, harnesses: Vec<(SessionId, Held)>, for_a_name: bool) -> Told {
    LOOKS.told(own, harnesses, for_a_name, |questions| {
        look(
            questions,
            system::holders,
            &mut Once::new(OfTheSystem::default()),
        );
    })
}

/// Whose the connection of `own` is alone ([`told`]).
#[cfg(test)]
pub fn whose(own: &dyn OwnEnd, harnesses: Vec<(SessionId, Held)>) -> Whose {
    told(own, harnesses, false).whose
}

/// The looks of the daemon.
static LOOKS: Looks = Looks::new();

/// The questions of [`told`] that wait, and the look that is made now (the module doc, One look for
/// all that wait).
struct Looks {
    waiting: Mutex<Waiting>,
    /// A look ended, and the questions that it took have their answers.
    ended: Condvar,
}

/// What waits for a look.
struct Waiting {
    questions: Vec<Question>,
    /// Whether a look is made now, by the thread of one of the questions that it took.
    looking: bool,
}

/// A question that waits for a look: the connection, and the harnesses against which it is asked.
struct Question {
    connection: Connection,
    harnesses: Vec<(SessionId, Held)>,
    /// Whether the harness that no session names is asked for as well.
    for_a_name: bool,
    answer: Arc<Mutex<Option<Told>>>,
}

impl Question {
    /// Gives it its answer, the first that it is given.
    fn answers(&self, told: Told) {
        locked(&self.answer).get_or_insert(told);
    }
}

impl Drop for Question {
    /// A look that ended without an answer, as by a panic, answered nothing.
    fn drop(&mut self) {
        self.answers(Whose::Untold(Untold::Unanswered).into());
    }
}

/// The value of `mutex`, also after a panic of another thread: no step here leaves it half made.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Looks {
    const fn new() -> Self {
        Self {
            waiting: Mutex::new(Waiting {
                questions: Vec::new(),
                looking: false,
            }),
            ended: Condvar::new(),
        }
    }

    /// What is said of the connection of `own`, as `look` answers it: the thread of a question that finds
    /// no look being made makes one, for every question that waits then, and the others wait for it.
    /// After the look the daemon's own end still has to stand, or the holders that the system named
    /// may be those of a later connection (the module doc, The daemon's own end).
    fn told(
        &self,
        own: &dyn OwnEnd,
        harnesses: Vec<(SessionId, Held)>,
        for_a_name: bool,
        look: impl FnOnce(&[Question]),
    ) -> Told {
        /// The end of a look, also by a panic.
        struct Ends<'looks>(&'looks Looks);

        impl Drop for Ends<'_> {
            fn drop(&mut self) {
                locked(&self.0.waiting).looking = false;
                self.0.ended.notify_all();
            }
        }

        let answer = Arc::new(Mutex::new(None));
        let mut waiting = locked(&self.waiting);
        waiting.questions.push(Question {
            connection: own.connection(),
            harnesses,
            for_a_name,
            answer: Arc::clone(&answer),
        });
        while waiting.looking {
            waiting = (self.ended.wait(waiting)).unwrap_or_else(PoisonError::into_inner);
            if locked(&answer).is_some() {
                break;
            }
        }
        if locked(&answer).is_none() {
            waiting.looking = true;
            let questions = std::mem::take(&mut waiting.questions);
            drop(waiting);
            // The questions go before the end is said, so each has its answer by then.
            let _ends = Ends(self);
            let questions = questions;
            look(&questions);
        } else {
            drop(waiting);
        }
        let told = *locked(&answer);
        match told {
            _ if !own.stands() => Whose::Untold(Untold::Gone).into(),
            Some(told) => told,
            None => Whose::Untold(Untold::Unanswered).into(),
        }
    }
}

/// Answers each of `questions` by one look: the holders that `lookup` finds of all their
/// connections, in their order, and the climbs through `tree` from each.
fn look(
    questions: &[Question],
    lookup: impl FnOnce(&[Connection]) -> Vec<Holders>,
    tree: &mut dyn Tree,
) {
    let connections: Vec<Connection> = questions
        .iter()
        .map(|question| question.connection)
        .collect();
    for (question, found) in questions.iter().zip(lookup(&connections)) {
        question.answers(Told {
            whose: climbed(&found, &question.harnesses, tree),
            below: match question.for_a_name {
                true => below(&found, &question.harnesses, tree),
                false => Below::NoHarness,
            },
        });
    }
}

/// Whose a connection with the holders `holders` is, of the sessions whose harnesses `harnesses`
/// names, by the climb through `tree` from each holder (the module doc, The climb).
pub fn climbed(holders: &Holders, harnesses: &[(SessionId, Held)], tree: &mut dyn Tree) -> Whose {
    let held = match holders {
        Holders::Held(held) => held,
        Holders::Gone => return Whose::Untold(Untold::Gone),
        Holders::AnotherUsers => return Whose::Untold(Untold::AnotherUsers),
        Holders::Hidden(hidden) => return Whose::Untold(one_of(hidden, harnesses, tree)),
        Holders::Refused => return Whose::Untold(Untold::Refused),
        Holders::Unanswered => return Whose::Untold(Untold::Unanswered),
    };
    if held.is_empty() {
        return Whose::Untold(Untold::Gone);
    }
    let shown = tree.shows_both();
    let (mut untold, mut unplaced) = (None, None);
    for holder in held {
        match placed(*holder, shown, harnesses, tree) {
            told @ Whose::Session(..) => return told,
            told @ Whose::Untold(_) => untold = untold.or(Some(told)),
            told @ Whose::Unplaced(..) => unplaced = unplaced.or(Some(told)),
            Whose::NoSession => {}
        }
    }
    untold.or(unplaced).unwrap_or(Whose::NoSession)
}

/// What the climbs from the processes `hidden` say of a connection that one of them holds: that it may
/// be a session's, that it is none's, or neither (the module doc, The climb).
fn one_of(hidden: &[Holder], harnesses: &[(SessionId, Held)], tree: &mut dyn Tree) -> Untold {
    let mut why = Untold::Hidden;
    for holder in hidden {
        // The system does not show what one that hides holds, nor its environment.
        match placed(*holder, false, harnesses, tree) {
            Whose::Session(session, process) => return Untold::HiddenBelow(session, process),
            Whose::NoSession => {}
            Whose::Untold(Untold::Gone | Untold::Ended | Untold::Unanswered)
            | Whose::Unplaced(Untold::Gone | Untold::Unanswered, _)
                if why != Untold::Refused =>
            {
                why = Untold::Unanswered;
            }
            Whose::Untold(_) | Whose::Unplaced(..) => why = Untold::Refused,
        }
    }
    why
}

/// Whose the process `holder` is: by the climb from it, and where that met no harness, by the
/// environments of the processes that it passed (the module doc, The environment). `shown` is whether the
/// system shows the environment of the holder as long as it runs.
fn placed(
    holder: Holder,
    shown: bool,
    harnesses: &[(SessionId, Held)],
    tree: &mut dyn Tree,
) -> Whose {
    let mut passed = Vec::new();
    let end = climb(holder, harnesses, tree, &mut passed);
    if matches!(end, Whose::Session(..) | Whose::Untold(_)) {
        return end;
    }
    // A holder of which the system does not say when it was made is not asked: it does not read.
    let mut said = Around::Unread;
    let mut next = 0;
    // The climb from a process that an environment names passes further ones, each once.
    while let Some(process) = passed.get(next).copied() {
        next += 1;
        let around = tree.around(process);
        if process.id == holder.id {
            said = if shown && around == Around::Unread {
                Around::Ended
            } else {
                around
            };
        }
        // One that shows its environment above one that shows a part of it says what was handed down.
        if said == Around::Bare && around == Around::Silent {
            said = around;
        }
        let Around::Names(id) = around else {
            continue;
        };
        if matches!(said, Around::Silent | Around::Bare) {
            said = around;
        }
        if is_a_harness(id, process, harnesses, tree) {
            let named = Holder {
                id,
                end_made: Some(process.made),
            };
            if let theirs @ Whose::Session(..) = climb(named, harnesses, tree, &mut passed) {
                return theirs;
            }
        }
    }
    match (end, said) {
        (_, Around::Ended) => Whose::Untold(Untold::Ended),
        // What a question that failed left out may be a session, so the climb says nothing.
        (Whose::Unplaced(Untold::Unanswered, _), _) => Whose::Untold(Untold::Unanswered),
        (Whose::Unplaced(..), Around::Bare) => Whose::Untold(Untold::Bare),
        (Whose::Unplaced(why, _), said) => Whose::Unplaced(why, said),
        // It does not say yet below what it was started.
        (Whose::NoSession, Around::Empty) => Whose::Unplaced(Untold::Unanswered, said),
        (end, _) => end,
    }
}

/// Whether the system says that `parent` started `child`, which both run.
pub fn is_child(child: Process, parent: Process) -> bool {
    let named = OfTheSystem::default().named(child.id);
    matches!(named, Named::Runs { made, parent: Some(id) }
        if id == parent.id && made.is_none_or(|made| made == child.made))
}

/// The id of the harness below which the process of the id `id` runs, as `tree` says, where one is found:
/// for a command that has no daemon to ask, and so no session to ask about. It climbs, and reads the
/// environments, as [`told`] does, and any process that can be the harness of a session counts. Where
/// the climb breaks off and no environment names one, none is found.
pub fn harness_above(id: u32, tree: &mut dyn Tree) -> Option<u32> {
    // No process has this id, so the climb meets no session and passes every process up to the root.
    let any = [(
        SessionId::new(Timestamp::MIN, [0; RANDOM_BYTES]),
        Held::Unanswered(0),
    )];
    let mut passed = Vec::new();
    let own = Holder { id, end_made: None };
    climb(own, &any, tree, &mut passed);
    passed.into_iter().find_map(|process| {
        if tree.role(process) == Role::Harness {
            return Some(process.id);
        }
        match tree.around(process) {
            Around::Names(named) if is_a_harness(named, process, &[], tree) => Some(named),
            _ => None,
        }
    })
}

/// Whether a harness that is none of `harnesses` started one of `holders`, by the climb through `tree` from
/// each and the environments on it (the module doc, A harness that no session names).
fn below(holders: &Holders, harnesses: &[(SessionId, Held)], tree: &mut dyn Tree) -> Below {
    let (Holders::Held(held) | Holders::Hidden(held)) = holders else {
        return Below::NoHarness;
    };
    // Of a process that hides the system does not show the environment either, as long as it runs.
    let shown = matches!(holders, Holders::Held(_)) && tree.shows_both();
    let mut told = Below::NoHarness;
    for holder in held {
        match started_below(*holder, shown, harnesses, tree) {
            Below::NoHarness => {}
            Below::Unshown => told = Below::Unshown,
            harness @ Below::Harness(_) => return harness,
        }
    }
    told
}

/// What [`below`] says of one holder. `shown` is whether the system shows its environment as long as it runs.
fn started_below(
    holder: Holder,
    shown: bool,
    harnesses: &[(SessionId, Held)],
    tree: &mut dyn Tree,
) -> Below {
    let is_held = |process: Process| {
        harnesses.iter().any(|(_, held)| match *held {
            Held::Under(harness) => harness == process,
            Held::Unanswered(id) => id == process.id,
            Held::Gone(_) => false,
        })
    };
    let mut met = BTreeSet::new();
    // What a climb that breaks off here says, and one that ends at the root.
    let (mut broken_off, mut at_the_root) = (Below::Unshown, Below::NoHarness);
    // Whether a process that was passed showed its environment.
    let mut said = false;
    // The process to ask of next, and the time of making of the nearest one below it.
    let mut next = Some((holder.id, holder.end_made));
    while let Some((id, below)) = next.take() {
        // Whoever runs the tests may do so in a session, which is nothing that a test says.
        if cfg!(test) && id == std::process::id() {
            return at_the_root;
        }
        if met.len() >= CLIMB_MOST || !met.insert(id) {
            return broken_off;
        }
        let Named::Runs { made, parent } = tree.named(id) else {
            return broken_off;
        };
        if made.zip(below).is_some_and(|(made, below)| made > below) {
            return broken_off;
        }
        if let Some(process) = made.map(|made| Process { id, made }) {
            if is_held(process) {
                return Below::NoHarness;
            }
            if tree.role(process) == Role::Harness {
                return Below::Harness(id);
            }
            let its_own = id == holder.id;
            match tree.around(process) {
                Around::Names(harness) if !names_one_held(harness, process, tree, is_held) => {
                    return Below::Harness(harness);
                }
                Around::Names(_) => {
                    (broken_off, at_the_root) = (Below::NoHarness, Below::NoHarness);
                    said = true;
                }
                Around::Silent => {
                    broken_off = at_the_root;
                    said = true;
                }
                // It says no more, or not yet, below what it was started, and what stands above cannot say it.
                Around::Ended if !said => at_the_root = Below::Unshown,
                Around::Empty if its_own => at_the_root = Below::Unshown,
                Around::Unread if its_own && shown => at_the_root = Below::Unshown,
                Around::Bare | Around::Ended | Around::Empty | Around::Unread => {}
            }
        }
        if tree.starts_the_services(id) {
            broken_off = at_the_root;
        }
        next = parent.map(|parent| (parent, made.or(below)));
    }
    at_the_root
}

/// Whether the process of the id `id` that runs now was made no later than `by`, whose environment names it,
/// and is one that `is_held` says is the harness of a session.
fn names_one_held(
    id: u32,
    by: Process,
    tree: &mut dyn Tree,
    is_held: impl Fn(Process) -> bool,
) -> bool {
    match tree.named(id) {
        Named::Runs {
            made: Some(made), ..
        } => made <= by.made && is_held(Process { id, made }),
        _ => false,
    }
}

/// Whether the process of the id `id`, which the environment of `by` names as the harness below which
/// it was started, was made no later than `by` and is a harness: one that `harnesses` holds, or one
/// that runs the program of one (the module doc, The environment).
fn is_a_harness(
    id: u32,
    by: Process,
    harnesses: &[(SessionId, Held)],
    tree: &mut dyn Tree,
) -> bool {
    let Named::Runs {
        made: Some(made), ..
    } = tree.named(id)
    else {
        return false;
    };
    let process = Process { id, made };
    made <= by.made
        && (harnesses
            .iter()
            .any(|(_, held)| *held == Held::Under(process))
            || tree.role(process) == Role::Harness)
}

/// The climb from the process `holder` (the module doc, The climb). It adds to `passed` each process
/// that it met and that may have been started below a harness: not one made before every harness,
/// and none whose time the system does not say.
fn climb(
    holder: Holder,
    harnesses: &[(SessionId, Held)],
    tree: &mut dyn Tree,
    passed: &mut Vec<Process>,
) -> Whose {
    let earliest = harnesses
        .iter()
        .filter_map(|(_, held)| match held {
            Held::Under(process) => Some(process.made),
            Held::Gone(_) | Held::Unanswered(_) => None,
        })
        .min();
    let unanswered = harnesses
        .iter()
        .any(|(_, held)| matches!(held, Held::Unanswered(_)));
    if earliest.is_none() && !unanswered {
        return Whose::NoSession;
    }
    let mut met = BTreeSet::new();
    let mut id = holder.id;
    // The time of making of the nearest process below that the system said it of, and before the
    // first step that of the client's end, where the system says it.
    let mut below: Option<u64> = holder.end_made;
    // What a process that it went past makes of a climb that meets no harness.
    let mut doubt: Option<Whose> = None;
    let end = loop {
        let nothing_further = Whose::Unplaced(Untold::Unanswered, Around::Silent);
        if met.len() >= CLIMB_MOST {
            break nothing_further;
        }
        let is_new = met.insert(id);
        // The system has to name the holder itself, and may break off further up.
        let breaks_off: fn(Untold) -> Whose = if met.len() == 1 {
            |why| match why {
                Untold::Gone => Whose::Untold(Untold::Ended),
                why => Whose::Untold(why),
            }
        } else {
            |why| Whose::Unplaced(why, Around::Silent)
        };
        let (made, parent) = match tree.named(id) {
            Named::Runs { made, parent } => (made, parent),
            Named::Gone => break breaks_off(Untold::Gone),
            Named::Refused => break breaks_off(Untold::Refused),
            Named::Unanswered => break breaks_off(Untold::Unanswered),
        };
        // Before a second meeting counts for a circle: a process that the climb came by may have the id of a
        // parent that ended.
        if made.zip(below).is_some_and(|(made, below)| made > below) {
            break breaks_off(Untold::Gone);
        }
        if !is_new {
            break nothing_further;
        }
        for (session, held) in harnesses {
            match (*held, made) {
                (Held::Under(harness), Some(made)) if harness == (Process { id, made }) => {
                    return Whose::Session(*session, id);
                }
                (Held::Under(harness), None) if harness.id == id => {
                    doubt = doubt.or(Some(Whose::Unplaced(Untold::Refused, Around::Silent)));
                }
                (Held::Unanswered(harness), Some(made))
                    if harness == id
                        && !matches!(doubt, Some(Whose::Session(..)))
                        && tree.role(Process { id, made }) == Role::Harness =>
                {
                    doubt = Some(Whose::Session(*session, id));
                }
                _ => {}
            }
        }
        let before_every = !unanswered
            && made
                .zip(earliest)
                .is_some_and(|(made, earliest)| made < earliest);
        if let Some(made) = made.filter(|_| !before_every)
            && !passed.contains(&Process { id, made })
        {
            passed.push(Process { id, made });
        }
        match parent {
            Some(parent) if !before_every => {
                id = parent;
                below = made.or(below);
            }
            _ => break Whose::NoSession,
        }
    };
    doubt.unwrap_or(end)
}

/// The parent `parent` that the system names of the process `id`: `None` at the root, where it is
/// no process, the id 0, or the process itself.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn parent_of(id: u32, parent: u32) -> Option<u32> {
    (parent != 0 && parent != id).then_some(parent)
}

/// The processes that the system names as holders, each once and with no time of its end: on Linux
/// and macOS, which name the processes that hold the socket.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn held(ids: BTreeSet<u32>) -> Holders {
    Holders::Held(
        ids.into_iter()
            .map(|id| Holder { id, end_made: None })
            .collect(),
    )
}

/// What Windows says: its table of the connections of TCP with the process that made each and the
/// time at which it made it, one snapshot of its processes with their parents and their times, and
/// the state of a socket of the daemon.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read its table of the connections of TCP with the process of each, a snapshot of its processes with their parents and times, and the state of a socket, which the standard library does not give"
)]
mod system {
    use std::collections::{BTreeMap, HashMap};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
    use std::os::windows::io::AsRawSocket as _;
    use std::ptr;

    use windows_sys::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_INSUFFICIENT_BUFFER, NO_ERROR, STATUS_INFO_LENGTH_MISMATCH, STATUS_SUCCESS,
        UNICODE_STRING,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP_STATE_CLOSE_WAIT, MIB_TCP_STATE_ESTAB,
        MIB_TCP6ROW_OWNER_MODULE, MIB_TCP6TABLE_OWNER_MODULE, MIB_TCPROW_OWNER_MODULE,
        MIB_TCPTABLE_OWNER_MODULE, TCP_TABLE_OWNER_MODULE_ALL,
    };
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_INET6, SIO_TCP_INFO, TCP_INFO_v0, TCPSTATE_CLOSE_WAIT, TCPSTATE_ESTABLISHED,
        WSAIoctl,
    };
    use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

    use super::{Connection, Holder, Holders, Named, parent_of};

    /// How many times the table is read again where it grew between the question of its size
    /// and the read.
    pub(super) const TRIES: usize = 8;

    /// A word of the buffer of a table: eight bytes, the size of the time of a row.
    const WORD: usize = size_of::<u64>();

    // The rows of both tables follow the count at the offset of a word of eight bytes, and lie
    // aligned in a buffer of such words. A row of IPv4 is 160 bytes and one of IPv6 192, as the
    // tests lay them.
    const _: () = assert!(
        core::mem::offset_of!(MIB_TCPTABLE_OWNER_MODULE, table) == WORD
            && core::mem::offset_of!(MIB_TCP6TABLE_OWNER_MODULE, table) == WORD
            && align_of::<MIB_TCPROW_OWNER_MODULE>() <= align_of::<u64>()
            && align_of::<MIB_TCP6ROW_OWNER_MODULE>() <= align_of::<u64>()
            && size_of::<MIB_TCPROW_OWNER_MODULE>() == 160
            && size_of::<MIB_TCP6ROW_OWNER_MODULE>() == 192
    );

    /// What a row of a table says of a connection.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Entry {
        /// Its local end.
        pub(super) local: SocketAddr,
        /// Its remote end.
        pub(super) remote: SocketAddr,
        /// Its state.
        pub(super) state: u32,
        /// The id of the process that made its socket.
        pub(super) process: u32,
        /// The time at which Windows made its socket, in hundreds of nanoseconds since 1601, as
        /// the row gives it: data of the table, and no read of a clock.
        pub(super) made: i64,
    }

    /// A row of a table of the connections of TCP with their processes.
    ///
    /// # Safety
    ///
    /// It is a record of numbers and arrays of them, of which every value of every byte is a
    /// value, aligned to no more than a word of eight bytes: [`rows`] reads it from the bytes of a
    /// buffer of such words.
    pub(super) unsafe trait Row: Copy {
        /// The family of the addresses of its table.
        const FAMILY: u16;

        /// What it says of its connection.
        fn read(&self) -> Entry;
    }

    // SAFETY: a record of words of four and eight bytes and an array of words of eight, aligned to
    // eight, as the assertion above holds.
    unsafe impl Row for MIB_TCPROW_OWNER_MODULE {
        const FAMILY: u16 = AF_INET;

        fn read(&self) -> Entry {
            let four = |address: u32| IpAddr::V4(Ipv4Addr::from(address.to_ne_bytes()));
            Entry {
                local: SocketAddr::new(four(self.dwLocalAddr), port(self.dwLocalPort)),
                remote: SocketAddr::new(four(self.dwRemoteAddr), port(self.dwRemotePort)),
                state: self.dwState,
                process: self.dwOwningPid,
                made: self.liCreateTimestamp,
            }
        }
    }

    // SAFETY: a record of arrays of bytes, words of four and eight bytes and an array of words of
    // eight, aligned to eight, as the assertion above holds.
    unsafe impl Row for MIB_TCP6ROW_OWNER_MODULE {
        const FAMILY: u16 = AF_INET6;

        fn read(&self) -> Entry {
            let six = |address: [u8; 16]| IpAddr::V6(Ipv6Addr::from(address));
            Entry {
                local: SocketAddr::new(six(self.ucLocalAddr), port(self.dwLocalPort)),
                remote: SocketAddr::new(six(self.ucRemoteAddr), port(self.dwRemotePort)),
                state: self.dwState,
                process: self.dwOwningPid,
                made: self.liCreateTimestamp,
            }
        }
    }

    /// A port of a table: in the order of the network, in the first two bytes of its word as the
    /// word lies in memory.
    pub(super) fn port(word: u32) -> u16 {
        let [high, low, ..] = word.to_ne_bytes();
        u16::from_be_bytes([high, low])
    }

    /// The rows of the table of the family of `R`, `None` where the read failed.
    fn table<R: Row>() -> Option<Vec<R>> {
        read(|buffer| {
            let mut size = u32::try_from(size_of_val(buffer)).ok()?;
            let at = if buffer.is_empty() {
                ptr::null_mut()
            } else {
                buffer.as_mut_ptr().cast()
            };
            // SAFETY: the buffer is `size` bytes long and lives through the call, which writes no
            // more than `size` bytes to it, or the size that it needs to `size`; an empty one is
            // null, of no size, which asks for the size alone.
            let code = unsafe {
                GetExtendedTcpTable(
                    at,
                    &raw mut size,
                    0,
                    u32::from(R::FAMILY),
                    TCP_TABLE_OWNER_MODULE_ALL,
                    0,
                )
            };
            Some((code, size))
        })
    }

    /// The rows of a table that `ask` reads into a buffer of words, and gives the code of the call
    /// and the size in bytes that the table needs or took, `None` where the buffer is too long to
    /// name: the size, asked with an empty buffer, then the table in a buffer of that size, read
    /// again with the size that it needs where it grew since, at most [`TRIES`] times.
    pub(super) fn read<R: Row>(
        mut ask: impl FnMut(&mut [u64]) -> Option<(u32, u32)>,
    ) -> Option<Vec<R>> {
        let (code, mut size) = ask(&mut [])?;
        if code != ERROR_INSUFFICIENT_BUFFER && code != NO_ERROR {
            return None;
        }
        for _ in 0..TRIES {
            // Words, so that the count and every row lie aligned, and zeroed, so that every byte
            // that is read was written, by the zeroing or by the call.
            let words = usize::try_from(size).ok()?.div_ceil(WORD).max(1);
            let mut buffer = vec![0_u64; words];
            match ask(&mut buffer)? {
                (NO_ERROR, _) => return rows(&buffer),
                (ERROR_INSUFFICIENT_BUFFER, needed) => size = needed,
                _ => return None,
            }
        }
        None
    }

    /// The rows of a table that Windows wrote to `buffer`: as many as the count in the first four
    /// bytes of its first word says, after that word, where they all lie in the buffer, and `None`
    /// where they do not.
    pub(super) fn rows<R: Row>(buffer: &[u64]) -> Option<Vec<R>> {
        let [one, two, three, four, ..] = buffer.first()?.to_ne_bytes();
        let count = usize::try_from(u32::from_ne_bytes([one, two, three, four])).ok()?;
        let room = buffer.len().checked_sub(1)?.checked_mul(WORD)? / size_of::<R>();
        if count > room {
            return None;
        }
        let first = buffer.as_ptr().wrapping_add(1).cast::<R>();
        // SAFETY: `count` rows lie in the buffer after its first word, as `room` holds; they are
        // aligned, since a row is aligned to no more than a word of the buffer (`Row`); every byte
        // of them was written, by the zeroing or by the call; and every value of every byte of a
        // row is a value (`Row`). The slice borrows the buffer and is copied before the buffer
        // goes.
        Some(unsafe { std::slice::from_raw_parts(first, count) }.to_vec())
    }

    /// Whether a row in the state `state` is held by its process: the connection stands, or the
    /// daemon closed its end and the client has not.
    fn holds(state: u32) -> bool {
        matches!(
            i32::try_from(state),
            Ok(MIB_TCP_STATE_ESTAB | MIB_TCP_STATE_CLOSE_WAIT)
        )
    }

    pub(super) fn holders(connections: &[Connection]) -> Vec<Holders> {
        of_tables(
            connections,
            table::<MIB_TCPROW_OWNER_MODULE>(),
            table::<MIB_TCP6ROW_OWNER_MODULE>(),
        )
    }

    /// The holders of the client's end of each of `connections` that the table of IPv4, `four`, and
    /// that of IPv6, `six`, name, each `None` where its read failed: none without the first, and the
    /// second is taken as empty, as Linux takes a system without IPv6.
    pub(super) fn of_tables(
        connections: &[Connection],
        four: Option<Vec<MIB_TCPROW_OWNER_MODULE>>,
        six: Option<Vec<MIB_TCP6ROW_OWNER_MODULE>>,
    ) -> Vec<Holders> {
        let Some(four) = four else {
            return vec![Holders::Unanswered; connections.len()];
        };
        let six = six.unwrap_or_default();
        let entries: Vec<Entry> = four
            .iter()
            .map(Row::read)
            .chain(six.iter().map(Row::read))
            .collect();
        connections
            .iter()
            .map(|connection| found(*connection, entries.iter().copied()))
            .collect()
    }

    /// The holders of the client's end of `connection` among `entries`: the process of each entry
    /// whose local end is the client's and whose remote end is the daemon's, in a state in which
    /// it is held, with the time at which Windows made its socket. An entry of no process names
    /// none, and one without its time makes the answer none, since a later process under its id
    /// could not be told from the one that made it.
    pub(super) fn found(
        connection: Connection,
        entries: impl IntoIterator<Item = Entry>,
    ) -> Holders {
        let mut held: BTreeMap<u32, u64> = BTreeMap::new();
        for entry in entries {
            if !connection.is_clients(entry.local, entry.remote)
                || !holds(entry.state)
                || entry.process == 0
            {
                continue;
            }
            let Some(made) = u64::try_from(entry.made).ok().filter(|made| *made != 0) else {
                return Holders::Unanswered;
            };
            let kept = held.entry(entry.process).or_insert(made);
            *kept = (*kept).min(made);
        }
        if held.is_empty() {
            Holders::Gone
        } else {
            Holders::Held(
                held.into_iter()
                    .map(|(id, made)| Holder {
                        id,
                        end_made: Some(made),
                    })
                    .collect(),
            )
        }
    }

    /// Whether Windows holds the socket of `stream` in a state in which its connection stands, or in
    /// which its other end alone closed it: the first field of the record of the version 0 that
    /// `SIO_TCP_INFO` gives.
    pub(super) fn open(stream: &TcpStream) -> bool {
        let version = 0_u32;
        // Words, so that the record lies aligned, and room for all of it.
        let mut info = [0_u64; size_of::<TCP_INFO_v0>().div_ceil(WORD)];
        let (Ok(socket), Ok(room), Ok(asked)) = (
            usize::try_from(stream.as_raw_socket()),
            u32::try_from(size_of_val(&info)),
            u32::try_from(size_of_val(&version)),
        ) else {
            return false;
        };
        let mut wrote = 0_u32;
        // SAFETY: the socket is the stream's, which is open while the stream is borrowed; the
        // question is the version, a word of its own of `asked` bytes; the answer is a place of its
        // own of `room` bytes, which the call writes no more than, and `wrote` a place of its own
        // for the count that it wrote; with no record of an overlapped call and no routine, the
        // call ends before it returns.
        let code = unsafe {
            WSAIoctl(
                socket,
                SIO_TCP_INFO,
                (&raw const version).cast(),
                asked,
                info.as_mut_ptr().cast(),
                room,
                &raw mut wrote,
                ptr::null_mut(),
                None,
            )
        };
        let [one, two, three, four, ..] = info[0].to_ne_bytes();
        code == 0
            && usize::try_from(wrote).is_ok_and(|wrote| wrote >= size_of::<i32>())
            && matches!(
                i32::from_ne_bytes([one, two, three, four]),
                TCPSTATE_ESTABLISHED | TCPSTATE_CLOSE_WAIT
            )
    }

    /// What the snapshot says of a process: its parent, the time at which Windows made it, in
    /// hundreds of nanoseconds since 1601, as `sources` reads it, and whether it starts the services.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Listed {
        /// The id of its parent, which Windows keeps after the parent ended.
        pub(super) parent: u32,
        /// The time at which Windows made it.
        pub(super) made: u64,
        /// Whether it is the process with which Windows starts every service: [`SERVICES`], in the session 0.
        pub(super) starts_the_services: bool,
    }

    /// The name of the program with which Windows starts every service.
    const SERVICES: &str = "wininit.exe";

    /// The tree of Windows: the parent and the time of each process as one snapshot names them,
    /// taken at the first question.
    #[derive(Default)]
    pub(super) struct Asked(pub(super) Option<Option<HashMap<u32, Listed>>>);

    impl Asked {
        pub(super) fn named(&mut self, id: u32) -> Named {
            let Some(listed) = self.0.get_or_insert_with(snapshot) else {
                return Named::Unanswered;
            };
            // A process that the snapshot does not name ended before it, and one made after it
            // under the id is a later process.
            listed.get(&id).map_or(Named::Gone, |of| Named::Runs {
                made: (of.made != 0).then_some(of.made),
                parent: parent_of(id, of.parent),
            })
        }

        pub(super) fn starts_the_services(&mut self, id: u32) -> bool {
            let listed = self.0.get_or_insert_with(snapshot).as_ref();
            (listed.and_then(|listed| listed.get(&id))).is_some_and(|of| of.starts_the_services)
        }
    }

    /// The bytes that the first question of the snapshot has room for, and the room that a later
    /// one has past what Windows said it needs, since processes start in between.
    const ROOM: usize = 512 * 1024;

    /// Every process of Windows by its id, as one snapshot names them. It opens none, so it names
    /// those as well that this user may not open.
    fn snapshot() -> Option<HashMap<u32, Listed>> {
        let mut bytes = ROOM;
        for _ in 0..TRIES {
            // Words, so that the first record lies aligned, and zeroed, so that every byte that is
            // read was written, by the zeroing or by the call.
            let mut buffer = vec![0_u64; bytes.div_ceil(WORD)];
            let room = u32::try_from(size_of_val(buffer.as_slice())).ok()?;
            let mut needed = 0_u32;
            // SAFETY: the buffer is `room` bytes long and lives through the call, which writes no
            // more than `room` bytes to it, and the size that it wrote or needs to `needed`, a
            // place of its own.
            let status = unsafe {
                NtQuerySystemInformation(
                    SystemProcessInformation,
                    buffer.as_mut_ptr().cast(),
                    room,
                    &raw mut needed,
                )
            };
            match status {
                STATUS_SUCCESS => return listed(&buffer),
                STATUS_INFO_LENGTH_MISMATCH => {
                    bytes = bytes.max(usize::try_from(needed).ok()?).checked_add(ROOM)?;
                }
                _ => return None,
            }
        }
        None
    }

    // Where the record of a process of the snapshot holds its id, that of its parent and the time
    // at which Windows made it: the parent follows the id, and the time comes after the private
    // size of the working set, two counts and the cycles, twenty-four bytes in what the record of
    // the crate reserves.
    pub(super) const ID: usize = core::mem::offset_of!(SYSTEM_PROCESS_INFORMATION, UniqueProcessId);
    pub(super) const PARENT: usize = core::mem::offset_of!(SYSTEM_PROCESS_INFORMATION, Reserved2);
    pub(super) const MADE: usize =
        core::mem::offset_of!(SYSTEM_PROCESS_INFORMATION, Reserved1) + 24;
    // Where it holds the session of Windows in which the process runs, and its name: the count of the bytes
    // of that, and the address of its first word, which lies in the same buffer.
    pub(super) const SESSION: usize = core::mem::offset_of!(SYSTEM_PROCESS_INFORMATION, SessionId);
    pub(super) const NAME: usize = core::mem::offset_of!(SYSTEM_PROCESS_INFORMATION, ImageName);
    pub(super) const NAME_AT: usize = NAME + core::mem::offset_of!(UNICODE_STRING, Buffer);

    /// The processes of the records that Windows wrote to `buffer`, each of which gives in its
    /// first word of four bytes how far the next one lies, and the last one 0. `None` where a
    /// record does not lie in the buffer.
    pub(super) fn listed(buffer: &[u64]) -> Option<HashMap<u32, Listed>> {
        // The word of four bytes at the byte `at`, which every field that is read is aligned to.
        let four = |at: usize| -> Option<u32> {
            let bytes = buffer.get(at / WORD)?.to_ne_bytes();
            let start = at % WORD;
            let word = bytes.get(start..start + size_of::<u32>())?;
            Some(u32::from_ne_bytes(word.try_into().ok()?))
        };
        // The word of two bytes at the byte `at`.
        let two = |at: usize| -> Option<u16> {
            let bytes = buffer.get(at / WORD)?.to_ne_bytes();
            let start = at % WORD;
            let word = bytes.get(start..start + size_of::<u16>())?;
            Some(u16::from_ne_bytes(word.try_into().ok()?))
        };
        // Whether the record at the byte `at` names `SERVICES`. A name that lies elsewhere is none.
        let is_named = |at: usize| -> Option<bool> {
            if usize::from(two(at + NAME)?) != SERVICES.len() * size_of::<u16>() {
                return Some(false);
            }
            let bytes = buffer.get((at + NAME_AT) / WORD)?.to_ne_bytes();
            let start = (at + NAME_AT) % WORD;
            let address = bytes.get(start..start + size_of::<usize>())?;
            let address = usize::from_ne_bytes(address.try_into().ok()?);
            let first = address.checked_sub(buffer.as_ptr().addr())?;
            let mut said = SERVICES.bytes().enumerate();
            Some(said.all(|(nth, letter)| {
                let word = first.checked_add(nth * size_of::<u16>()).and_then(two);
                (word.and_then(|word| u8::try_from(word).ok()))
                    .is_some_and(|word| word.eq_ignore_ascii_case(&letter))
            }))
        };
        let mut listed = HashMap::new();
        let mut at = 0_usize;
        loop {
            // Windows lays the low half of a word of eight bytes first. An id fits its low half.
            let (low, high) = (four(at + MADE)?, four(at + MADE + size_of::<u32>())?);
            listed.insert(
                four(at + ID)?,
                Listed {
                    parent: four(at + PARENT)?,
                    made: u64::from(high) << u32::BITS | u64::from(low),
                    starts_the_services: four(at + SESSION)? == 0 && is_named(at) == Some(true),
                },
            );
            match four(at)? {
                0 => return Some(listed),
                next => at = at.checked_add(usize::try_from(next).ok()?)?,
            }
        }
    }
}

/// What Linux says: its tables of the sockets of TCP, the descriptors of each process, and the
/// line of each process in `/proc`.
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "the call of the system that names the user of this process, which the standard library does not give"
)]
mod system {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::path::PathBuf;

    use super::{Connection, Holder, Holders, Named, held, parent_of};

    /// The tables of the sockets of TCP, of IPv4 and of IPv6.
    const TABLES: [&str; 2] = ["/proc/net/tcp", "/proc/net/tcp6"];

    /// The user and the inode of the socket of the client's end of each of `connections` in the
    /// tables, in their order, the inode 0 where no process holds it, and `None` where no row is the
    /// client's.
    fn row_of_each(connections: &[Connection]) -> io::Result<Vec<Option<(u32, u64)>>> {
        let mut found = vec![None; connections.len()];
        for table in TABLES {
            let text = match std::fs::read_to_string(table) {
                Ok(text) => text,
                // A system without IPv6 has no table of it.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            for row in text.lines().skip(1).filter_map(Row::read) {
                for (connection, found) in connections.iter().zip(&mut found) {
                    if found.is_none() && connection.is_clients(row.local, row.remote) {
                        *found = Some((row.user, row.inode));
                    }
                }
            }
        }
        Ok(found)
    }

    /// The row of [`row_of_each`] for one connection.
    fn row(connection: Connection) -> io::Result<Option<(u32, u64)>> {
        Ok(row_of_each(&[connection])?.pop().flatten())
    }

    /// What a row of a table says of a socket: its two ends, its user and its inode.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Row {
        pub(super) local: SocketAddr,
        pub(super) remote: SocketAddr,
        pub(super) user: u32,
        pub(super) inode: u64,
    }

    impl Row {
        /// The row of the line `line` of a table: the second and third fields are the two ends, the
        /// eighth the user and the tenth the inode.
        pub(super) fn read(line: &str) -> Option<Self> {
            let fields: Vec<&str> = line.split_ascii_whitespace().collect();
            Some(Self {
                local: address(fields.get(1)?)?,
                remote: address(fields.get(2)?)?,
                user: fields.get(7)?.parse().ok()?,
                inode: fields.get(9)?.parse().ok()?,
            })
        }
    }

    /// An end of a table: the address in hexadecimal, as words of memory, a colon, and the port in
    /// hexadecimal.
    fn address(text: &str) -> Option<SocketAddr> {
        let (ip, port) = text.split_once(':')?;
        let port = u16::from_str_radix(hex(port)?, 16).ok()?;
        let ip = match ip.len() {
            8 => IpAddr::V4(Ipv4Addr::from(word(ip)?)),
            32 => {
                let mut bytes = [0_u8; 16];
                for (at, four) in bytes.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    *four = word(ip.get(at * 8..at * 8 + 8)?)?;
                }
                IpAddr::V6(Ipv6Addr::from(bytes))
            }
            _ => return None,
        };
        Some(SocketAddr::new(ip, port))
    }

    /// Four bytes of an address, which the system writes as one word of memory in hexadecimal, so
    /// in the order of the bytes of this machine.
    fn word(text: &str) -> Option<[u8; 4]> {
        u32::from_str_radix(hex(text)?, 16)
            .ok()
            .map(u32::to_ne_bytes)
    }

    /// The text, where it is hexadecimal digits and nothing else.
    fn hex(text: &str) -> Option<&str> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(text)
    }

    pub(super) fn holders(connections: &[Connection]) -> Vec<Holders> {
        let Ok(rows) = row_of_each(connections) else {
            return vec![Holders::Unanswered; connections.len()];
        };
        let inodes: BTreeSet<u64> = rows
            .iter()
            .flatten()
            .map(|(_, inode)| *inode)
            .filter(|inode| *inode != 0)
            .collect();
        let walked = if inodes.is_empty() {
            Ok(BTreeMap::new())
        } else {
            walked(&inodes)
        };
        // SAFETY: the call takes nothing, reads the effective user of this process, and cannot
        // fail.
        let own = unsafe { libc::geteuid() };
        // Each process that hides is asked once for all the connections that wait.
        let asked = RefCell::new(BTreeMap::new());
        let hides = |id: u32| {
            let mut asked = asked.borrow_mut();
            *(asked.entry(id)).or_insert_with(|| {
                // Linux still shows the lines of a process that hides.
                hides(std::fs::read_to_string(format!("/proc/{id}/status")), own)
            })
        };
        connections
            .iter()
            .zip(rows)
            .map(|(connection, row_of_it)| {
                let Some((user, inode)) = row_of_it.filter(|(_, inode)| *inode != 0) else {
                    return Holders::Gone;
                };
                match walked.as_ref().map(|walked| walked.get(&inode)) {
                    Ok(Some(walked)) => decided((user, own), walked, || row(*connection), hides),
                    Ok(None) | Err(_) => Holders::Unanswered,
                }
            })
            .collect()
    }

    /// What a walk of the descriptors of every process found of a socket.
    #[derive(Clone, Default)]
    pub(super) struct Walked {
        /// The processes that hold it.
        pub(super) held: BTreeSet<u32>,
        /// The processes that did not show their descriptors.
        pub(super) refused: BTreeSet<u32>,
        /// Whether a read failed.
        pub(super) failed: bool,
    }

    /// The walk of the descriptors of every process for the sockets of `inodes`, each with what the
    /// walk found of it, an error where `/proc` does not list its processes.
    fn walked(inodes: &BTreeSet<u64>) -> io::Result<BTreeMap<u64, Walked>> {
        let mut walk = Walk::default();
        for process in std::fs::read_dir("/proc")? {
            let Ok(process) = process else {
                walk.alike.failed = true;
                continue;
            };
            let Some(id) = process
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            let shown = std::fs::read_dir(process.path().join("fd")).map(|shown| {
                shown.map(|one| one.map(|one| descriptor(std::fs::read_link(one.path()))))
            });
            walk.takes(id, shown, inodes);
        }
        Ok(inodes
            .iter()
            .map(|inode| (*inode, walk.of(*inode)))
            .collect())
    }

    /// A walk under way.
    #[derive(Default)]
    pub(super) struct Walk {
        /// The processes that hold each socket.
        held: BTreeMap<u64, BTreeSet<u32>>,
        /// What it found of every socket alike.
        alike: Walked,
    }

    impl Walk {
        /// Takes what the process `id` shows: each of its descriptors, or why Linux does not list them. The
        /// holders of the sockets of `inodes` are kept.
        pub(super) fn takes(
            &mut self,
            id: u32,
            shown: io::Result<impl Iterator<Item = io::Result<Descriptor>>>,
            inodes: &BTreeSet<u64>,
        ) {
            let shown = match shown {
                Ok(shown) => shown,
                Err(error) => {
                    match error.kind() {
                        io::ErrorKind::PermissionDenied => {
                            self.alike.refused.insert(id);
                        }
                        // A process that ended since the list.
                        _ if is_gone(&error) => {}
                        _ => self.alike.failed = true,
                    }
                    return;
                }
            };
            for descriptor in shown {
                match descriptor {
                    Ok(Descriptor::Socket(inode)) if inodes.contains(&inode) => {
                        self.held.entry(inode).or_default().insert(id);
                    }
                    Ok(Descriptor::Socket(_) | Descriptor::Other) => {}
                    Ok(Descriptor::Refused) => {
                        self.alike.refused.insert(id);
                        return;
                    }
                    Err(_) => {
                        self.alike.failed = true;
                        return;
                    }
                }
            }
        }

        /// What it found of the socket `inode`.
        pub(super) fn of(&self, inode: u64) -> Walked {
            Walked {
                held: self.held.get(&inode).cloned().unwrap_or_default(),
                ..self.alike.clone()
            }
        }
    }

    /// Whether `error` says that the process that was read ended.
    fn is_gone(error: &io::Error) -> bool {
        error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH)
    }

    /// What a descriptor of a process is.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) enum Descriptor {
        /// The socket of this inode.
        Socket(u64),
        /// Something else, or one that was closed since the list.
        Other,
        /// Linux refuses to say it, as of a process that holds a capability which this one does not.
        Refused,
    }

    /// What the descriptor is whose link gave `link`.
    pub(super) fn descriptor(link: io::Result<PathBuf>) -> Descriptor {
        match link {
            Ok(target) => {
                (target.to_str().and_then(socket)).map_or(Descriptor::Other, Descriptor::Socket)
            }
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Descriptor::Refused,
            Err(_) => Descriptor::Other,
        }
    }

    /// The inode of the socket that a descriptor names, where its link `link` names one.
    pub(super) fn socket(link: &str) -> Option<u64> {
        let inode = link.strip_prefix("socket:[")?.strip_suffix(']')?;
        inode.parse().ok()
    }

    /// What a process is that did not show its descriptors.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) enum Hides {
        /// One of the user of the daemon, by any of the four that Linux keeps of it: the real, the
        /// effective, the saved and that of its files.
        Ours,
        /// One of the user of the daemon that goes by the name of one that systemd keeps for a login, which
        /// holds no connection.
        OfTheLogin,
        /// One of another user.
        AnotherUsers,
        /// It ended, whether the program that started it collected it or not. It holds nothing.
        Ended,
    }

    /// What a process is, which did not show its descriptors to the user `own`, by the read `lines` of its
    /// lines, or `None` where they do not read. One that is gone by then ended: a program that ends refuses its
    /// descriptors until it is collected, and any may be, at any moment. The row is read after this, so where
    /// that still names a socket this was not its last holder, and a child to which it left the socket is in the
    /// next look.
    pub(super) fn hides(lines: io::Result<String>, own: u32) -> Option<Hides> {
        match lines {
            Ok(lines) => told_by(&lines, own),
            Err(error) => is_gone(&error).then_some(Hides::Ended),
        }
    }

    /// What the lines `status` of a process say of it. Linux closes the descriptors of a thread before it
    /// shows the thread as ended. Where the first thread ended and others run, the process is shown as
    /// ended as well, and those hold its descriptors on, so the threads are counted.
    pub(super) fn told_by(status: &str, own: u32) -> Option<Hides> {
        let line = |name: &str| status.lines().find_map(|line| line.strip_prefix(name));
        let ended = line("State:")?.trim_start().starts_with(['Z', 'X', 'x']);
        let threads: u32 = line("Threads:")?.trim().parse().ok()?;
        let mut users = line("Uid:")?.split_ascii_whitespace();
        Some(if ended && threads <= 1 {
            Hides::Ended
        } else if !users.any(|user| user.parse() == Ok(own)) {
            Hides::AnotherUsers
        } else if OF_THE_LOGIN.contains(&line("Name:")?.trim()) {
            Hides::OfTheLogin
        } else {
            Hides::Ours
        })
    }

    /// The names of the two processes that systemd keeps for a user for as long as that one is logged in: its
    /// manager, which holds a capability that its services do not, and the one beside it that waits for the end
    /// of the login (`man 5 systemd.exec`, `PAMName=`). Both hide what they hold.
    const OF_THE_LOGIN: [&str; 2] = ["systemd", "(sd-pam)"];

    /// What the processes are that did not show their descriptors.
    #[derive(Default)]
    struct Hiding {
        /// Those of the user of the daemon.
        ours: Vec<Holder>,
        /// Whether one of these may hold a connection: another than those of the login.
        may_hold: bool,
        /// Whether one of another user is among them.
        another_users: bool,
    }

    /// What the processes `refused` are. `None` where one did not read, as where Linux keeps the processes of
    /// other users from this one.
    fn hiding(refused: &BTreeSet<u32>, hides: impl Fn(u32) -> Option<Hides>) -> Option<Hiding> {
        let mut hiding = Hiding::default();
        for id in refused {
            let told = hides(*id)?;
            if matches!(told, Hides::Ours | Hides::OfTheLogin) {
                hiding.ours.push(Holder {
                    id: *id,
                    end_made: None,
                });
            }
            hiding.may_hold |= told == Hides::Ours;
            hiding.another_users |= told == Hides::AnotherUsers;
        }
        Some(hiding)
    }

    /// The holders of the client's end of a connection, from the user that the table names as the
    /// owner of its socket and the user of this process, `(user, own)`, the walk, the row of the end
    /// read again (`again`), and what a process is that did not show its descriptors (`hides`). The
    /// last two are asked only where the socket is of this user and no process that shows its
    /// descriptors holds it. The row is read after the processes: where it still names a socket, one that
    /// ended by then was not its last holder.
    pub(super) fn decided(
        (user, own): (u32, u32),
        walked: &Walked,
        again: impl FnOnce() -> io::Result<Option<(u32, u64)>>,
        hides: impl Fn(u32) -> Option<Hides>,
    ) -> Holders {
        if !walked.held.is_empty() {
            return held(walked.held.clone());
        }
        if user != own {
            return Holders::AnotherUsers;
        }
        let hiding = if walked.failed {
            None
        } else {
            hiding(&walked.refused, hides)
        };
        match (again(), hiding) {
            // The end is gone where its row is gone now, or no process holds it now.
            (Ok(None | Some((_, 0))), _) => Holders::Gone,
            (Ok(Some(_)), Some(hiding)) if hiding.may_hold => Holders::Hidden(hiding.ours),
            // A process of another user may hold what this user made, and one that took the name of that of
            // the login what a session made.
            (Ok(Some(_)), Some(hiding)) if hiding.another_users || !hiding.ours.is_empty() => {
                Holders::Refused
            }
            (Ok(Some(_)) | Err(_), _) => Holders::Unanswered,
        }
    }

    /// The tree of Linux: the line of each process in `/proc`.
    #[derive(Default)]
    pub(super) struct Asked;

    impl Asked {
        /// The state, the parent and the tick at which Linux made the process `id`, counted since
        /// the system started: the third, the fourth and the 22nd fields of `/proc/<id>/stat`, as
        /// `sources` reads the 22nd.
        pub(super) fn named(&mut self, id: u32) -> Named {
            let line = match std::fs::read_to_string(format!("/proc/{id}/stat")) {
                Ok(line) => line,
                Err(error) => return not_read(&error),
            };
            // The name of the program stands in brackets as the second field and may hold any
            // character, so the fields are counted after its last closing bracket, from the third.
            let Some(fields) = line.rfind(')').and_then(|at| line.get(at + 1..)) else {
                return Named::Unanswered;
            };
            let fields: Vec<&str> = fields.split_ascii_whitespace().collect();
            let parent = fields.get(4 - 3).and_then(|parent| parent.parse().ok());
            let made = fields.get(22 - 3).and_then(|made| made.parse().ok());
            match (fields.first(), parent, made) {
                (Some(&("Z" | "X" | "x")), _, _) => Named::Gone,
                (Some(_), Some(parent), Some(made)) => Named::Runs {
                    made: Some(made),
                    parent: parent_of(id, parent),
                },
                _ => Named::Unanswered,
            }
        }
    }

    /// What an error of the read of the line of a process says of it, as `sources` reads it: gone,
    /// refused, or no answer.
    fn not_read(error: &io::Error) -> Named {
        if error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(libc::ESRCH) {
            Named::Gone
        } else if error.kind() == io::ErrorKind::PermissionDenied {
            Named::Refused
        } else {
            Named::Unanswered
        }
    }
}

/// What the calls of macOS that read the processes say, apart from the calls, so that the tests of
/// every system of the family of Unix read it.
#[cfg(any(target_os = "macos", all(test, unix)))]
mod libproc {
    use core::ffi::c_int;

    /// How many times the list of the processes is read again, with twice the room, where it
    /// filled the room that it had.
    pub(super) const TRIES: usize = 8;

    /// Why a question about a process was not answered.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) enum Unread {
        /// The process ended.
        Gone,
        /// The system refused the question, as of a process of another user.
        Refused,
        /// The question failed.
        Failed,
    }

    /// What the error `error` of the system says of a process: gone, refused, or no answer.
    pub(super) fn why(error: c_int) -> Unread {
        match error {
            libc::ESRCH => Unread::Gone,
            libc::EPERM | libc::EACCES => Unread::Refused,
            _ => Unread::Failed,
        }
    }

    /// What a call of `proc_pidinfo` that gave `returned` says, where `error` is the error of the
    /// system after the call, cleared before it: the count of the bytes that it wrote, or why it
    /// wrote none. The call gives 0 where it fails, and never less (`libproc.c`), and the error
    /// says why; 0 with no error is a call that wrote nothing.
    pub(super) fn answered(returned: c_int, error: c_int) -> Result<usize, Unread> {
        match usize::try_from(returned) {
            Ok(wrote) if wrote > 0 || error == 0 => Ok(wrote),
            _ => Err(why(error)),
        }
    }

    /// The ids of every process, as `list` writes them to the room that it is given and gives the
    /// count of the ids that it wrote, `None` where it fails: room for `count` and 64 more, for the
    /// processes that start meanwhile, and where the call filled all of it, and so may have cut
    /// the list short, twice the room, at most [`TRIES`] times.
    pub(super) fn listed(
        count: c_int,
        mut list: impl FnMut(&mut [c_int]) -> c_int,
    ) -> Option<Vec<c_int>> {
        let mut room = usize::try_from(count).ok()?.checked_add(64)?;
        for _ in 0..TRIES {
            let mut ids: Vec<c_int> = vec![0; room];
            let wrote = usize::try_from(list(&mut ids)).ok()?;
            if wrote < room {
                ids.truncate(wrote);
                return Some(ids);
            }
            if wrote > room {
                return None;
            }
            room = room.checked_mul(2)?;
        }
        None
    }
}

/// What macOS says: the descriptors of each process and what each socket among them is, and what
/// it knows of each process.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "the calls of the system that list its processes, the descriptors of a process and what a socket among them is, and read what it knows of a process, which the standard library does not give"
)]
mod system {
    use core::ffi::c_int;
    use core::mem::offset_of;
    use std::collections::BTreeSet;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    use super::libproc::{Unread, answered, listed, why};
    use super::{Connection, Holders, Named, held, parent_of};

    /// `PROC_PIDFDSOCKETINFO` of `<sys/proc_info.h>`: what a socket among the descriptors of a
    /// process is, as a `struct socket_fdinfo`.
    const PROC_PIDFDSOCKETINFO: c_int = 3;
    /// `SOCKINFO_TCP`: a socket of TCP, whose part of its protocol is a `struct tcp_sockinfo`.
    const SOCKINFO_TCP: c_int = 2;
    /// `INI_IPV4`: the addresses of the socket are of IPv4, in the last four bytes of each.
    const INI_IPV4: u8 = 0x1;
    /// `INI_IPV6`: the addresses of the socket are of IPv6.
    const INI_IPV6: u8 = 0x2;
    /// `TSI_S_ESTABLISHED`: the state of a connection of TCP that stands.
    const TSI_S_ESTABLISHED: c_int = 4;

    /// `struct tcp_sockinfo` of `<sys/proc_info.h>`: its `struct in_sockinfo`, then its own fields.
    #[allow(
        dead_code,
        reason = "the layout of the system, of which the daemon reads some fields alone"
    )]
    #[repr(C)]
    struct TcpSockinfo {
        insi_fport: c_int,
        insi_lport: c_int,
        insi_gencnt: u64,
        insi_flags: u32,
        insi_flow: u32,
        insi_vflag: u8,
        insi_ip_ttl: u8,
        insi_rfu_1: u32,
        insi_faddr: [u8; 16],
        insi_laddr: [u8; 16],
        insi_v4: u8,
        insi_v6: [u32; 3],
        tcpsi_state: c_int,
        tcpsi_timer: [c_int; 4],
        tcpsi_mss: c_int,
        tcpsi_flags: u32,
        tcpsi_rfu_1: u32,
        tcpsi_tp: u64,
    }

    /// `struct socket_fdinfo` of `<sys/proc_info.h>`: a `struct proc_fileinfo`, then a `struct
    /// socket_info`, whose part of its protocol is a union of which `struct un_sockinfo`, 528
    /// bytes, is the largest, so the part of its protocol is a `struct tcp_sockinfo` and the rest
    /// of that union.
    #[allow(
        dead_code,
        reason = "the layout of the system, of which the daemon reads some fields alone"
    )]
    #[repr(C)]
    struct SocketFdinfo {
        pfi: [u64; 3],
        soi_stat: [u64; 17],
        soi_so: u64,
        soi_pcb: u64,
        soi_type: c_int,
        soi_protocol: c_int,
        soi_family: c_int,
        soi_shorts: [i16; 7],
        soi_error: u16,
        soi_oobmark: u32,
        soi_rcv: [u32; 6],
        soi_snd: [u32; 6],
        soi_kind: c_int,
        soi_rfu_1: u32,
        tcp: TcpSockinfo,
        rest: [u64; (528 - 120) / 8],
    }

    // The layout of `<sys/proc_info.h>` on macOS, whose types have the sizes and the alignment of
    // a system of 64 bits on arm64 and on x86_64 alike.
    const _: () = assert!(
        size_of::<TcpSockinfo>() == 120
            && offset_of!(TcpSockinfo, insi_vflag) == 24
            && offset_of!(TcpSockinfo, insi_faddr) == 32
            && offset_of!(TcpSockinfo, insi_laddr) == 48
            && offset_of!(TcpSockinfo, tcpsi_state) == 80
            && size_of::<SocketFdinfo>() == 792
            && offset_of!(SocketFdinfo, soi_family) == 184
            && offset_of!(SocketFdinfo, soi_kind) == 256
            && offset_of!(SocketFdinfo, tcp) == 264
    );

    /// A socket of TCP among the descriptors of a process: its local end, its remote end and its
    /// state.
    pub(super) struct Socket {
        local: SocketAddr,
        remote: SocketAddr,
        state: c_int,
    }

    /// The error of the system of this thread, 0 where there is none.
    fn error() -> c_int {
        std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
    }

    /// Clears the error of the system of this thread, so that a call that gives 0 says by it
    /// whether it failed.
    fn clear() {
        // SAFETY: the call gives the place of the error of this thread, which lives as long as the
        // thread, and 0 is a value of it.
        unsafe { *libc::__error() = 0 };
    }

    /// What the error of the last call says of a process: gone, refused, or no answer.
    fn unread() -> Unread {
        why(error())
    }

    /// The effective user of this process.
    #[cfg(test)]
    pub(super) fn own_user() -> u32 {
        // SAFETY: the call takes nothing, reads the effective user of this process, and cannot
        // fail.
        unsafe { libc::geteuid() }
    }

    /// The ids of every process, `None` where the list failed.
    fn processes() -> Option<Vec<c_int>> {
        // SAFETY: a null list of no size asks for the count of the processes alone.
        let count = unsafe { libc::proc_listallpids(core::ptr::null_mut(), 0) };
        listed(count, |ids| {
            let Ok(bytes) = c_int::try_from(size_of_val(ids)) else {
                return -1;
            };
            // SAFETY: the list is `bytes` bytes long and lives through the call, which writes no
            // more than that and gives the count of the ids that it wrote.
            unsafe { libc::proc_listallpids(ids.as_mut_ptr().cast(), bytes) }
        })
    }

    /// The sockets of TCP among the descriptors of the process `id`.
    pub(super) fn sockets(id: c_int) -> Result<Vec<Socket>, Unread> {
        let entry = size_of::<libc::proc_fdinfo>();
        clear();
        // SAFETY: a null list of no size asks for the size that the list of descriptors needs.
        let needed =
            unsafe { libc::proc_pidinfo(id, libc::PROC_PIDLISTFDS, 0, core::ptr::null_mut(), 0) };
        let room = answered(needed, error())? / entry;
        if room == 0 {
            return Ok(Vec::new());
        }
        let mut list = vec![
            libc::proc_fdinfo {
                proc_fd: 0,
                proc_fdtype: 0,
            };
            room
        ];
        let bytes = c_int::try_from(room * entry).map_err(|_| Unread::Failed)?;
        clear();
        // SAFETY: the list is `bytes` bytes long and lives through the call, which writes no more
        // than that and gives the count of the bytes that it wrote.
        let wrote = unsafe {
            libc::proc_pidinfo(
                id,
                libc::PROC_PIDLISTFDS,
                0,
                list.as_mut_ptr().cast(),
                bytes,
            )
        };
        let wrote = answered(wrote, error())?;
        if wrote > room * entry || wrote % entry != 0 {
            return Err(Unread::Failed);
        }
        list.truncate(wrote / entry);
        let socket = u32::try_from(libc::PROX_FDTYPE_SOCKET).map_err(|_| Unread::Failed)?;
        let mut sockets = Vec::new();
        for descriptor in list
            .iter()
            .filter(|descriptor| descriptor.proc_fdtype == socket)
        {
            if let Some(found) = tcp(id, descriptor.proc_fd)? {
                sockets.push(found);
            }
        }
        Ok(sockets)
    }

    /// The socket of TCP that the descriptor `descriptor` of the process `id` is, `None` where it
    /// is another socket.
    fn tcp(id: c_int, descriptor: c_int) -> Result<Option<Socket>, Unread> {
        let size = c_int::try_from(size_of::<SocketFdinfo>()).map_err(|_| Unread::Failed)?;
        // SAFETY: every field of the record is a number or an array of them, of which zero is a
        // value.
        let mut info: SocketFdinfo = unsafe { core::mem::zeroed() };
        // SAFETY: the record is a place of its own of the size given, which the call writes no
        // more than, and gives the count of the bytes that it wrote.
        let wrote = unsafe {
            libc::proc_pidfdinfo(
                id,
                descriptor,
                PROC_PIDFDSOCKETINFO,
                (&raw mut info).cast(),
                size,
            )
        };
        if wrote <= 0 {
            // A descriptor closed since the list is no socket now.
            return match error() {
                libc::EBADF | libc::ENOENT => Ok(None),
                _ => Err(unread()),
            };
        }
        // The record is read only where the system wrote all of it, as this layout has it.
        if wrote != size {
            return Err(Unread::Failed);
        }
        if info.soi_kind != SOCKINFO_TCP {
            return Ok(None);
        }
        let tcp = &info.tcp;
        let (Some(local), Some(remote)) = (
            end(tcp.insi_vflag, tcp.insi_laddr, tcp.insi_lport),
            end(tcp.insi_vflag, tcp.insi_faddr, tcp.insi_fport),
        ) else {
            return Ok(None);
        };
        Ok(Some(Socket {
            local,
            remote,
            state: tcp.tcpsi_state,
        }))
    }

    /// An end of a socket of the system: an address of IPv4 in the last four bytes, or of IPv6 in
    /// all sixteen, as its flag says, and the port in the order of the network.
    pub(super) fn end(flag: u8, address: [u8; 16], port: c_int) -> Option<SocketAddr> {
        let port = u16::from_be(u16::try_from(port).ok()?);
        let ip = if flag & INI_IPV4 != 0 {
            let [.., a, b, c, d] = address;
            IpAddr::V4(Ipv4Addr::new(a, b, c, d))
        } else if flag & INI_IPV6 != 0 {
            IpAddr::V6(Ipv6Addr::from(address))
        } else {
            return None;
        };
        Some(SocketAddr::new(ip, port))
    }

    pub(super) fn holders(connections: &[Connection]) -> Vec<Holders> {
        let Some(processes) = processes() else {
            return vec![Holders::Unanswered; connections.len()];
        };
        let (mut ids, mut refused) = (vec![BTreeSet::new(); connections.len()], false);
        for id in processes {
            match sockets(id) {
                Ok(sockets) => {
                    let Ok(id) = u32::try_from(id) else {
                        continue;
                    };
                    for (connection, ids) in connections.iter().zip(&mut ids) {
                        if sockets
                            .iter()
                            .any(|socket| connection.is_clients(socket.local, socket.remote))
                        {
                            ids.insert(id);
                        }
                    }
                }
                Err(Unread::Gone | Unread::Failed) => {}
                Err(Unread::Refused) => refused = true,
            }
        }
        connections
            .iter()
            .zip(ids)
            .map(|(connection, ids)| {
                if ids.is_empty() {
                    held_by_none(*connection, refused)
                } else {
                    held(ids)
                }
            })
            .collect()
    }

    /// What it means that no process that showed its descriptors holds the client's end of
    /// `connection`, where one refused to show them as `refused` says. The daemon's own end says
    /// whether the client's end stands: where the client closed it, the daemon's end stands no more.
    fn held_by_none(connection: Connection, refused: bool) -> Holders {
        let Ok(own) = c_int::try_from(std::process::id()) else {
            return Holders::Unanswered;
        };
        let Ok(own) = sockets(own) else {
            return Holders::Unanswered;
        };
        let stands = own.iter().any(|socket| {
            connection.is_daemons(socket.local, socket.remote) && socket.state == TSI_S_ESTABLISHED
        });
        if !stands {
            Holders::Gone
        } else if refused {
            Holders::Refused
        } else {
            Holders::Unanswered
        }
    }

    /// The tree of macOS: what the system knows of each process.
    #[derive(Default)]
    pub(super) struct Asked;

    impl Asked {
        /// The state, the parent and the time at which macOS made the process `id`, in
        /// microseconds as `sources` reads it; of a process of another user the state and the
        /// parent alone.
        pub(super) fn named(&mut self, id: u32) -> Named {
            let (Ok(size), Ok(pid)) = (
                c_int::try_from(size_of::<libc::proc_bsdinfo>()),
                c_int::try_from(id),
            ) else {
                return Named::Gone;
            };
            // SAFETY: zero is a value of every field of the record.
            let mut info: libc::proc_bsdinfo = unsafe { core::mem::zeroed() };
            // SAFETY: the record is a place of its own of the size given, which the call writes no
            // more than.
            let wrote = unsafe {
                libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
            };
            if wrote <= 0 {
                return match unread() {
                    Unread::Gone => Named::Gone,
                    Unread::Refused => short(pid, id),
                    Unread::Failed => Named::Unanswered,
                };
            }
            if wrote != size {
                return Named::Unanswered;
            }
            if info.pbi_status == libc::SZOMB {
                return Named::Gone;
            }
            info.pbi_start_tvsec
                .checked_mul(1_000_000)
                .and_then(|seconds| seconds.checked_add(info.pbi_start_tvusec))
                .map_or(Named::Unanswered, |made| Named::Runs {
                    made: Some(made),
                    parent: parent_of(id, info.pbi_ppid),
                })
        }
    }

    /// What macOS says of a process of another user: its state and its parent, which it tells
    /// every user, without its time.
    fn short(pid: c_int, id: u32) -> Named {
        let Ok(size) = c_int::try_from(size_of::<libc::proc_bsdshortinfo>()) else {
            return Named::Unanswered;
        };
        // SAFETY: zero is a value of every field of the record.
        let mut info: libc::proc_bsdshortinfo = unsafe { core::mem::zeroed() };
        // SAFETY: the record is a place of its own of the size given, which the call writes no
        // more than.
        let wrote = unsafe {
            libc::proc_pidinfo(
                pid,
                libc::PROC_PIDT_SHORTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        if wrote <= 0 {
            return match unread() {
                Unread::Gone => Named::Gone,
                Unread::Refused => Named::Refused,
                Unread::Failed => Named::Unanswered,
            };
        }
        if wrote != size {
            return Named::Unanswered;
        }
        if info.pbsi_status == libc::SZOMB {
            return Named::Gone;
        }
        Named::Runs {
            made: None,
            parent: parent_of(id, info.pbsi_ppid),
        }
    }
}

/// A system that says nothing of a connection here.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod system {
    use super::{Connection, Holders, Named};

    pub(super) fn holders(connections: &[Connection]) -> Vec<Holders> {
        vec![Holders::Unanswered; connections.len()]
    }

    /// Nothing.
    #[derive(Default)]
    pub(super) struct Asked;

    impl Asked {
        pub(super) fn named(&mut self, _id: u32) -> Named {
            Named::Unanswered
        }
    }
}

#[cfg(test)]
mod tests;
