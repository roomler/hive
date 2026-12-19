//! Who holds a connection to the daemon: the processes at the other end of a connection on the
//! loopback address, and whether they are a session's.
//!
//! An agent runs as the person's user, so it can read the token of `api.json` and ask the API as
//! the person. A request that comes from the process of a session's harness, or from a child of it
//! at any depth, is that session's and never the person's (ticket #130). The daemon reads that from
//! the system in two steps, each written once per system, and says so where the system does not
//! tell it. It asks the system nothing of this until it is asked ([`whose`]), so a request that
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
//! administrator. Where no process that shows them holds the client's end, the system refused
//! ([`Holders::Refused`]): on Linux where the table names another user as the owner of the socket,
//! or where a process did not show its descriptors; on macOS where the daemon's own end of the
//! connection, which the daemon reads of itself, still stands and a process did not show its
//! descriptors. An end that no process holds any more is gone ([`Holders::Gone`]): on Windows where
//! no row that a process holds is the client's, on Linux where its row is gone or has no inode,
//! and on macOS where the daemon's own end stands no more. Where the system says neither, the
//! answer is none ([`Holders::Unanswered`]), as where a question fails, such as a read of `/proc`
//! with too many files open.
//!
//! # The daemon's own end
//!
//! The two ends name the connection only while it stands. A client that resets its end frees its
//! port at once, and a later connection from that port to the daemon has the same two ends, so the
//! system names the processes of the later one. So [`whose`] looks at the daemon's own end of the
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
//! parent. Windows names the parent from one snapshot of its processes for the whole climb
//! (`CreateToolhelp32Snapshot`), Linux from `/proc/<id>/stat`, and macOS from `proc_pidinfo`.
//!
//! - A process that the watch holds as the harness of a session (`watch.rs`, `Held::Under`), the
//!   same id and the same time of making, makes the connection that session's
//!   ([`Whose::Session`]).
//! - The climb ends with no session ([`Whose::NoSession`]) at the root, a process whose parent is
//!   no process (the id 0, or its own id), and at a process made before the harness of every
//!   session: every process above it was made earlier still, so none of them is a harness. The
//!   second keeps the climb away from the processes of the system that a user may not ask about,
//!   as the protected processes of Windows.
//! - A parent made after its child is a later process under the id of a parent that ended, and so
//!   is a holder made after the client's end, where the system says when it made the end
//!   (Windows): the process that made the end was made no later. A parent that is gone, or such a
//!   later process, ends the climb untold ([`Untold::Gone`]). Windows keeps the id of a parent
//!   that ended, so this is where the climb from an orphan ends there. Linux and macOS hand an
//!   orphan to another parent, the first process or the nearest above it that takes up orphans,
//!   and the climb goes on from that one.
//! - A process that the system refuses to name ends the climb untold ([`Untold::Refused`]), and so
//!   does one whose question fails ([`Untold::Unanswered`]). macOS names the parent of a process
//!   of another user but not its time of making, and the climb goes on from it: it is no harness,
//!   since the daemon answered of each harness that it holds, but where its id is that of a
//!   harness the climb that ends without a session ends untold, refused. The same holds of a
//!   process whose id the watch holds as the harness of a session whose question failed
//!   (`Held::Unanswered`): unanswered.
//! - A climb that meets a process twice, or passes [`CLIMB_MOST`] processes, is untold,
//!   unanswered: the answers of the system do not form a tree.
//!
//! A connection is a session's where the climb from any of its holders meets that session's
//! harness. Otherwise the climb of the first holder, by its id, that ends untold makes it untold,
//! and a connection whose holders the system did not tell is untold for that reason.
//!
//! # The limits
//!
//! The tree is the system's record of who started whom, and no more. A process that leaves the
//! tree of its session is no longer seen as the session's: on Linux and macOS by a double fork, as
//! the shell's `( cmd & )` makes one, and on Windows by a start through a service of the system,
//! through WMI, or under a parent that its starter names in its own place (a spoofed parent).
//! Ticket #130 names this, and the presence of block B29 covers the short list of answers that need
//! more.
//!
//! The holders are the processes that hold the client's end when the daemon asks, which need not be
//! the one that wrote the request: on Linux and macOS a process that hands its end on to another
//! and closes its own is no longer named, and the other is. The look at the daemon's own end tells
//! a later connection on the same two ends from this one, and no more.
//!
//! The questions are asked one after the other, so a process that ends between two of them, and
//! whose id the system gives to another within that time, can be taken for the later one. Windows
//! and macOS keep the time of a process, and Windows that of a socket, from the clock of the node,
//! so where that clock was set back between the start of a parent and that of its child, or
//! between the start of a process and the making of its socket, the climb takes the one for a later
//! process and ends untold, or takes the child for one made before every harness and ends with no
//! session.
//!
//! A question walks every process of the node, and on Linux and macOS every descriptor of each,
//! and caches nothing. Block B33 calls [`whose`] off the workers of the runtime, through
//! `tokio::task::spawn_blocking`, one question at a time, and outside the lock of the hub.

#![warn(
    clippy::undocumented_unsafe_blocks,
    reason = "every call of the system here says why it is sound, in a comment that begins SAFETY"
)]

use std::collections::BTreeSet;
use std::net::SocketAddr;

use hive_core::id::SessionId;

use super::sources::Process;
use super::watch::Held;

/// The most processes that a climb passes before it ends untold: more than the depth of any tree of
/// processes that a system holds.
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
    /// The system refused to show a process that may hold it, as one of another user.
    Refused,
    /// The question failed, and the system said neither.
    Unanswered,
}

/// Why the daemon cannot tell whose a connection is (the module doc, The climb).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Untold {
    /// No process holds the connection, the daemon's end of it stands no more, or a process on the
    /// climb is gone.
    Gone,
    /// The system refused a question.
    Refused,
    /// A question failed, or what the system said is no tree.
    Unanswered,
}

/// Whose a connection is (the module doc, The climb).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Whose {
    /// The session's: the process of its harness holds the connection, or a child of it does, at
    /// any depth.
    Session(SessionId),
    /// No session's: the climb from every holder ended without the harness of a session.
    NoSession,
    /// The daemon cannot tell, for this reason.
    Untold(Untold),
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

/// The questions of a climb: what the system says of the process of an id.
pub trait Tree {
    /// What the system says of the process of the id `id`.
    fn named(&mut self, id: u32) -> Named;
}

/// The system's own tree of processes. On Windows it holds the snapshot of the processes that its
/// first question takes, so a climb asks one value of it.
#[derive(Default)]
pub struct OfTheSystem(system::Asked);

impl Tree for OfTheSystem {
    fn named(&mut self, id: u32) -> Named {
        self.0.named(id)
    }
}

/// The processes that hold the client's end of `connection` (the module doc, The holders).
pub fn holders(connection: Connection) -> Holders {
    system::holders(connection)
}

/// Whose the connection of `own` is, of the sessions whose harnesses `harnesses` names, as the
/// watch holds them (`Watched::harnesses`). It asks the system of every process, so it is called
/// off the workers of the runtime, one question at a time, and outside the lock of the hub (the
/// module doc, The limits).
pub fn whose(own: &dyn OwnEnd, harnesses: &[(SessionId, Held)]) -> Whose {
    told(own, harnesses, holders, &mut OfTheSystem::default())
}

/// Whose the connection of `own` is: the holders that `lookup` finds of its two ends, where the
/// daemon's end still stands after the lookup, and the climb through `tree` from each (the module
/// doc, The daemon's own end).
fn told(
    own: &dyn OwnEnd,
    harnesses: &[(SessionId, Held)],
    lookup: impl FnOnce(Connection) -> Holders,
    tree: &mut dyn Tree,
) -> Whose {
    let found = lookup(own.connection());
    if !own.stands() {
        return Whose::Untold(Untold::Gone);
    }
    climbed(&found, harnesses, tree)
}

/// Whose a connection with the holders `holders` is, of the sessions whose harnesses `harnesses`
/// names, by the climb through `tree` from each holder (the module doc, The climb).
pub fn climbed(holders: &Holders, harnesses: &[(SessionId, Held)], tree: &mut dyn Tree) -> Whose {
    let held = match holders {
        Holders::Held(held) => held,
        Holders::Gone => return Whose::Untold(Untold::Gone),
        Holders::Refused => return Whose::Untold(Untold::Refused),
        Holders::Unanswered => return Whose::Untold(Untold::Unanswered),
    };
    if held.is_empty() {
        return Whose::Untold(Untold::Gone);
    }
    let mut untold = None;
    for holder in held {
        match climb(*holder, harnesses, tree) {
            Whose::Session(session) => return Whose::Session(session),
            Whose::Untold(why) => untold = untold.or(Some(why)),
            Whose::NoSession => {}
        }
    }
    untold.map_or(Whose::NoSession, Whose::Untold)
}

/// The climb from the process `holder` (the module doc, The climb).
fn climb(holder: Holder, harnesses: &[(SessionId, Held)], tree: &mut dyn Tree) -> Whose {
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
    // Why the climb ends untold where it meets no harness.
    let mut doubt: Option<Untold> = None;
    while met.len() < CLIMB_MOST {
        if !met.insert(id) {
            return Whose::Untold(Untold::Unanswered);
        }
        let (made, parent) = match tree.named(id) {
            Named::Runs { made, parent } => (made, parent),
            Named::Gone => return Whose::Untold(Untold::Gone),
            Named::Refused => return Whose::Untold(Untold::Refused),
            Named::Unanswered => return Whose::Untold(Untold::Unanswered),
        };
        if made.zip(below).is_some_and(|(made, below)| made > below) {
            return Whose::Untold(Untold::Gone);
        }
        for (session, held) in harnesses {
            match (*held, made) {
                (Held::Under(harness), Some(made)) if harness == (Process { id, made }) => {
                    return Whose::Session(*session);
                }
                (Held::Under(harness), None) if harness.id == id => {
                    doubt = doubt.or(Some(Untold::Refused));
                }
                (Held::Unanswered(harness), _) if harness == id => {
                    doubt = doubt.or(Some(Untold::Unanswered));
                }
                _ => {}
            }
        }
        let before_every = !unanswered
            && made
                .zip(earliest)
                .is_some_and(|(made, earliest)| made < earliest);
        match parent {
            Some(parent) if !before_every => {
                id = parent;
                below = made.or(below);
            }
            _ => return doubt.map_or(Whose::NoSession, Whose::Untold),
        }
    }
    Whose::Untold(Untold::Unanswered)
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
/// time at which it made it, one snapshot of its processes with their parents, and the state of a
/// socket of the daemon.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read its table of the connections of TCP with the process of each, a snapshot of its processes with their parents, and the state of a socket, which the standard library does not give"
)]
mod system {
    use std::collections::{BTreeMap, HashMap};
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
    use std::os::windows::io::{
        AsRawHandle as _, AsRawSocket as _, FromRawHandle as _, OwnedHandle,
    };
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_FILES, GetLastError, INVALID_HANDLE_VALUE,
        NO_ERROR,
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
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    use super::{Connection, Holder, Holders, Named, parent_of};
    use crate::daemon::sources::{self, Seen};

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

    pub(super) fn holders(connection: Connection) -> Holders {
        of_tables(
            connection,
            table::<MIB_TCPROW_OWNER_MODULE>(),
            table::<MIB_TCP6ROW_OWNER_MODULE>(),
        )
    }

    /// The holders of the client's end of `connection` that the table of IPv4, `four`, and that of
    /// IPv6, `six`, name, each `None` where its read failed: none without the first, and the
    /// second is taken as empty, as Linux takes a system without IPv6.
    pub(super) fn of_tables(
        connection: Connection,
        four: Option<Vec<MIB_TCPROW_OWNER_MODULE>>,
        six: Option<Vec<MIB_TCP6ROW_OWNER_MODULE>>,
    ) -> Holders {
        let Some(four) = four else {
            return Holders::Unanswered;
        };
        let six = six.unwrap_or_default();
        found(
            connection,
            four.iter().map(Row::read).chain(six.iter().map(Row::read)),
        )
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

    /// The tree of Windows: the parent of each process as one snapshot names it, taken at the
    /// first question, and its time as `sources` reads it.
    #[derive(Default)]
    pub(super) struct Asked(Option<Option<HashMap<u32, u32>>>);

    impl Asked {
        pub(super) fn named(&mut self, id: u32) -> Named {
            let Some(parents) = self.0.get_or_insert_with(snapshot) else {
                return Named::Unanswered;
            };
            // A process that the snapshot does not name ended before it, and one made after it
            // under the id is a later process.
            let Some(&parent) = parents.get(&id) else {
                return Named::Gone;
            };
            match sources::seen(id) {
                Seen::Runs(process) => Named::Runs {
                    made: Some(process.made),
                    parent: parent_of(id, parent),
                },
                Seen::Gone => Named::Gone,
                Seen::Refused => Named::Refused,
                Seen::Unanswered => Named::Unanswered,
            }
        }
    }

    /// The parent of every process, by its id, as one snapshot of Windows names them.
    fn snapshot() -> Option<HashMap<u32, u32>> {
        // SAFETY: the call takes plain values and gives a handle or `INVALID_HANDLE_VALUE`.
        let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).ok()?,
            ..PROCESSENTRY32W::default()
        };
        let mut parents = HashMap::new();
        // SAFETY: the handle is the snapshot's, and the entry is a place of its own of the size
        // that its first field gives, which the call fills.
        let mut more = unsafe { Process32FirstW(handle.as_raw_handle(), &raw mut entry) } != 0;
        while more {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            // SAFETY: as for the first.
            more = unsafe { Process32NextW(handle.as_raw_handle(), &raw mut entry) } != 0;
        }
        // SAFETY: the call reads the last error of this thread, which the last walk set.
        (unsafe { GetLastError() } == ERROR_NO_MORE_FILES).then_some(parents)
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
    use std::collections::BTreeSet;
    use std::io;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    use super::{Connection, Holders, Named, held, parent_of};

    /// The tables of the sockets of TCP, of IPv4 and of IPv6.
    const TABLES: [&str; 2] = ["/proc/net/tcp", "/proc/net/tcp6"];

    /// The user and the inode of the socket of the client's end of `connection` in the tables, the
    /// inode 0 where no process holds it, and `None` where no row is the client's.
    fn row(connection: Connection) -> io::Result<Option<(u32, u64)>> {
        for table in TABLES {
            let text = match std::fs::read_to_string(table) {
                Ok(text) => text,
                // A system without IPv6 has no table of it.
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if let Some(found) = text.lines().skip(1).find_map(|line| read(line, connection)) {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// The user and the inode of a row of a table, where its local end is the client's and its
    /// remote end the daemon's: the second and third fields are the two ends, the eighth the user
    /// and the tenth the inode.
    pub(super) fn read(line: &str, connection: Connection) -> Option<(u32, u64)> {
        let fields: Vec<&str> = line.split_ascii_whitespace().collect();
        let local = address(fields.get(1)?)?;
        let remote = address(fields.get(2)?)?;
        if !connection.is_clients(local, remote) {
            return None;
        }
        Some((fields.get(7)?.parse().ok()?, fields.get(9)?.parse().ok()?))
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

    pub(super) fn holders(connection: Connection) -> Holders {
        let (user, inode) = match row(connection) {
            Ok(Some(found)) => found,
            Ok(None) => return Holders::Gone,
            Err(_) => return Holders::Unanswered,
        };
        if inode == 0 {
            return Holders::Gone;
        }
        let Ok(walked) = walked(inode) else {
            return Holders::Unanswered;
        };
        // SAFETY: the call takes nothing, reads the effective user of this process, and cannot
        // fail.
        let own = unsafe { libc::geteuid() };
        decided(user, own, &walked, || row(connection))
    }

    /// What a walk of the descriptors of every process found of a socket.
    #[derive(Default)]
    pub(super) struct Walked {
        /// The processes that hold it.
        pub(super) held: BTreeSet<u32>,
        /// Whether a process refused to show its descriptors.
        pub(super) refused: bool,
        /// Whether a read failed.
        pub(super) failed: bool,
    }

    /// The walk of the descriptors of every process for the socket of the inode `inode`, an error
    /// where `/proc` does not list its processes.
    fn walked(inode: u64) -> io::Result<Walked> {
        let link = format!("socket:[{inode}]");
        let mut walked = Walked::default();
        for process in std::fs::read_dir("/proc")? {
            let Ok(process) = process else {
                walked.failed = true;
                continue;
            };
            let Some(id) = process
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                continue;
            };
            let descriptors = match std::fs::read_dir(process.path().join("fd")) {
                Ok(descriptors) => descriptors,
                Err(error) => {
                    match error.kind() {
                        io::ErrorKind::PermissionDenied => walked.refused = true,
                        // A process that ended since the list.
                        io::ErrorKind::NotFound => {}
                        _ if error.raw_os_error() == Some(libc::ESRCH) => {}
                        _ => walked.failed = true,
                    }
                    continue;
                }
            };
            for descriptor in descriptors {
                let Ok(descriptor) = descriptor else {
                    walked.failed = true;
                    break;
                };
                // A descriptor closed since the list names nothing.
                if std::fs::read_link(descriptor.path())
                    .is_ok_and(|target| target.as_os_str() == link.as_str())
                {
                    walked.held.insert(id);
                    break;
                }
            }
        }
        Ok(walked)
    }

    /// The holders of the client's end of a connection, from the user that the table names as the
    /// owner of its socket, `user`, the user of this process, `own`, the walk, and the row of the
    /// end read again after the walk (`again`), which is read only where no process holds it,
    /// none refused, and no read failed.
    pub(super) fn decided(
        user: u32,
        own: u32,
        walked: &Walked,
        again: impl FnOnce() -> io::Result<Option<(u32, u64)>>,
    ) -> Holders {
        if !walked.held.is_empty() {
            return held(walked.held.clone());
        }
        if user != own || walked.refused {
            return Holders::Refused;
        }
        if walked.failed {
            return Holders::Unanswered;
        }
        // No process holds the inode: the end is gone where its row is gone now, or no process
        // holds it now.
        match again() {
            Ok(None | Some((_, 0))) => Holders::Gone,
            Ok(Some(_)) | Err(_) => Holders::Unanswered,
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

    pub(super) fn holders(connection: Connection) -> Holders {
        let Some(processes) = processes() else {
            return Holders::Unanswered;
        };
        let (mut ids, mut refused) = (BTreeSet::new(), false);
        for id in processes {
            match sockets(id) {
                Ok(sockets) => {
                    if let Ok(id) = u32::try_from(id)
                        && sockets
                            .iter()
                            .any(|socket| connection.is_clients(socket.local, socket.remote))
                    {
                        ids.insert(id);
                    }
                }
                Err(Unread::Gone | Unread::Failed) => {}
                Err(Unread::Refused) => refused = true,
            }
        }
        if !ids.is_empty() {
            return held(ids);
        }
        // The daemon's own end says whether the client's end stands: where the client closed it,
        // the daemon's end stands no more.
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

    pub(super) fn holders(_connection: Connection) -> Holders {
        Holders::Unanswered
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
