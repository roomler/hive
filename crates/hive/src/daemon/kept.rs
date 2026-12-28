//! What a daemon keeps for the next start of its home, and what it says of itself to a command
//! line: the file [`KEPT_FILE`], readable by its owner only, written once the daemon listens.
//!
//! # The port
//!
//! A surface finds the daemon again after a restart only where the address it knew still serves:
//! the origin of a page of the web UI holds the port, and so does the endpoint of telemetry that a
//! harness read when its session started. So a start binds, in turn and where the system lets it
//! ([`bind`]): the port that the hooks of the type `http` name, where the home holds their key
//! (`hook_key.rs`); the port of the start before it; a port drawn from [`DRAWN`]; and else one that
//! the system picks. Where another program holds the port of the hooks, the daemon so stays on the
//! port of the start before, start after start. The port that it bound is kept for the next start.
//! The token and the proof key of `api.json` are drawn anew at every start, as the door of the
//! contract says.
//!
//! Windows can hold ranges of ports for itself, and a program can take a free port in the
//! meantime, so a bind of the kept port may fail on any start: the next choice follows without a
//! wait, and the daemon says which port it took and why.
//!
//! On Windows a socket bound with `SO_REUSEADDR` may bind an address that another socket of the
//! same account listens on, and take its connections. The daemon binds with `SO_EXCLUSIVEADDRUSE`
//! ([`listen_on`]), which keeps every other socket off its own address, `127.0.0.1` and its port,
//! while it listens; the release of Windows on which this was measured refused such a bind without
//! the option as well. Neither keeps a socket off the wildcard address of the port. On Windows a
//! socket of the same account binds `0.0.0.0` and that port beside the daemon: it takes no
//! connection while the daemon listens, and every connection to the port, each hook of the type
//! `http` (`hook_key.rs`) among them, whenever the daemon's listener is closed, at a stop, a
//! restart or a crash. Nothing of the daemon's closes that: a hook of the type `http` trusts
//! whatever listens on its port while the daemon is down, and a reading of the process at the other
//! end of a connection (ticket #343) can at most name such a listener at the next start, as
//! `hook_key.rs` names a port of the hooks that it could not bind. Linux refuses a bind of the
//! wildcard address of
//! a port on which the daemon listens, also with `SO_REUSEADDR`, and shares a port by
//! `SO_REUSEPORT` only among sockets that each ask for it, which the daemon does not. macOS was not
//! measured.
//!
//! # The process
//!
//! The file names the process of the daemon and the time it started, so that `hive daemon status`
//! names what runs. The lock of the home says whether a daemon runs ([`super::lock`]), never this
//! file: a daemon that was killed leaves it behind.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::ops::Range;
use std::path::Path;

use hive_core::clock::Entropy;
use hive_core::time::Timestamp;
use serde_json::{Value, json};

use super::home::{read_own, write_own};

/// The name of the file in the home that keeps the port, and names the process of the daemon.
pub const KEPT_FILE: &str = "daemon.json";

/// The ports that a start draws from where it has no port of its own yet, or the kept one is
/// taken: below the ports that the three systems hand out for outgoing connections (from 32768 on
/// Linux, from 49152 on Windows and macOS), so that no outgoing connection takes the port while
/// the daemon is down.
pub const DRAWN: Range<u16> = 20_000..32_000;

/// How many ports a start draws from [`DRAWN`] before it lets the system pick one.
pub const DRAWS: u32 = 8;

/// What [`KEPT_FILE`] holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kept {
    /// The port that the daemon listens on, which the next start binds first.
    pub port: u16,
    /// The id of the process of the daemon.
    pub process: u32,
    /// When it started, by the clock of the daemon.
    pub started_at: Timestamp,
}

/// Which port a start took, and why: what the daemon says at its start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Took {
    /// A port that the start wanted: that the hooks of the type `http` name, or that of the start
    /// before.
    Kept(u16),
    /// A drawn port, where the start wanted none or the system refused each.
    Drawn(u16),
    /// A port that the system picked, where every drawn port was refused.
    Picked(u16),
}

impl Took {
    /// The port.
    pub fn port(self) -> u16 {
        match self {
            Self::Kept(port) | Self::Drawn(port) | Self::Picked(port) => port,
        }
    }
}

/// Binds `127.0.0.1` for a start: the ports of `wanted` in turn (the module doc, The port), then
/// up to [`DRAWS`] ports drawn from [`DRAWN`] with `entropy`, then a port that the system picks.
/// Never any address but the loopback. No step waits.
pub fn bind(wanted: &[Option<u16>], entropy: &dyn Entropy) -> io::Result<(TcpListener, Took)> {
    choose(wanted, entropy, |port| {
        let listener = listen_on(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        let port = listener.local_addr()?.port();
        Ok((listener, port))
    })
}

/// The choice of [`bind`]. `on` listens on a port, or for 0 on one that it picks, and gives which.
fn choose<L>(
    wanted: &[Option<u16>],
    entropy: &dyn Entropy,
    on: impl Fn(u16) -> io::Result<(L, u16)>,
) -> io::Result<(L, Took)> {
    // A port of 0 is no port that a start wants: the system would pick one for it.
    for port in wanted.iter().flatten().filter(|port| **port != 0) {
        if let Ok((listener, _)) = on(*port) {
            return Ok((listener, Took::Kept(*port)));
        }
    }
    for _ in 0..DRAWS {
        // A source that gives no bytes leaves the choice to the system.
        let Ok(bytes) = entropy.draw() else {
            break;
        };
        let port = drawn(bytes[0], bytes[1]);
        if let Ok((listener, _)) = on(port) {
            return Ok((listener, Took::Drawn(port)));
        }
    }
    let (listener, port) = on(0)?;
    Ok((listener, Took::Picked(port)))
}

/// A listener on `address`, as `TcpListener::bind` makes it, and on Windows bound with
/// `SO_EXCLUSIVEADDRUSE` (the module doc, The port).
#[cfg(not(windows))]
pub fn listen_on(address: SocketAddr) -> io::Result<TcpListener> {
    TcpListener::bind(address)
}

/// A listener on `address`, as `TcpListener::bind` makes it, and on Windows bound with
/// `SO_EXCLUSIVEADDRUSE` (the module doc, The port): the option is set before the bind, as
/// Windows asks. The backlog is that of the standard library.
#[cfg(windows)]
pub fn listen_on(address: SocketAddr) -> io::Result<TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};
    let socket = Socket::new(
        Domain::for_address(address),
        Type::STREAM,
        Some(Protocol::TCP),
    )?;
    exclusive(&socket)?;
    socket.bind(&address.into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

/// Sets `SO_EXCLUSIVEADDRUSE` on a socket that is not bound yet.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that sets SO_EXCLUSIVEADDRUSE, which neither the standard library nor the version of socket2 of the workspace gives"
)]
fn exclusive(socket: &socket2::Socket) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket as _;
    use windows_sys::Win32::Networking::WinSock::{
        SO_EXCLUSIVEADDRUSE, SOCKET, SOL_SOCKET, WSAGetLastError, setsockopt,
    };
    let on: i32 = 1;
    let raw = SOCKET::try_from(socket.as_raw_socket()).map_err(io::Error::other)?;
    // SAFETY: `raw` is the socket that `socket` owns for the whole call, and the value is an
    // `i32` on the stack whose size is passed with it, as the option asks.
    let set = unsafe {
        setsockopt(
            raw,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            (&raw const on).cast::<u8>(),
            4,
        )
    };
    if set == 0 {
        Ok(())
    } else {
        // SAFETY: reads the error of the call before, on the same thread.
        Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }))
    }
}

/// The port of [`DRAWN`] that two drawn bytes name.
fn drawn(high: u8, low: u8) -> u16 {
    let width = DRAWN.end - DRAWN.start;
    DRAWN.start + u16::from_be_bytes([high, low]) % width
}

/// The most bytes of [`KEPT_FILE`] that a reader reads.
const KEPT_MOST: usize = 4 * 1024;

/// Reads [`KEPT_FILE`] of a home: `None` where it is missing or does not read, which a start takes
/// as no kept port. Its reader follows no link and takes the file only where it is the user's own,
/// as the readers of `api.json` do.
pub fn read_kept(home: &Path) -> io::Result<Option<Kept>> {
    let bytes = match read_own(&home.join(KEPT_FILE), KEPT_MOST) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(None);
    };
    let port = value
        .get("port")
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok());
    let process = value
        .get("process")
        .and_then(Value::as_u64)
        .and_then(|process| u32::try_from(process).ok());
    let started_at = value
        .get("started_at")
        .and_then(Value::as_str)
        .and_then(|text| text.parse::<Timestamp>().ok());
    Ok(match (port, process, started_at) {
        (Some(port), Some(process), Some(started_at)) => Some(Kept {
            port,
            process,
            started_at,
        }),
        _ => None,
    })
}

/// Writes [`KEPT_FILE`] of a home, readable by its owner only, as `api.json` is written.
pub fn write_kept(home: &Path, kept: &Kept) -> io::Result<()> {
    let text = json!({
        "port": kept.port,
        "process": kept.process,
        "started_at": kept.started_at.to_string(),
    });
    let bytes = serde_json::to_vec(&text).map_err(io::Error::other)?;
    write_own(&home.join(KEPT_FILE), &bytes)
}

/// Keeps for the next start of a home a port that the system gives now, as a start before it would
/// have kept one: the next start binds it as its kept port. A test starts its daemons so, as each
/// test takes a port that the system gives it, and two tests whose randomness comes from one seed
/// would draw one port. The port is free for an instant only, which a test of a daemon can bear.
pub fn keep_a_port_of_the_system(home: &Path, started_at: Timestamp) -> io::Result<u16> {
    let port = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?
        .local_addr()?
        .port();
    write_kept(
        home,
        &Kept {
            port,
            process: std::process::id(),
            started_at,
        },
    )?;
    Ok(port)
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{NoEntropy, SeededEntropy};
    use hive_core::id::RANDOM_BYTES;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// No socket binds the address of the daemon beside it while it listens, not even one that
    /// asks to share it with `SO_REUSEADDR`, and on Linux none binds the wildcard address of its
    /// port either (the module doc, The port). On Windows a socket binds the wildcard address beside
    /// the daemon, which this test does not try.
    #[test]
    fn no_socket_binds_the_address_of_the_daemon_beside_it() {
        let (listener, _) = bind(&[], &SeededEntropy::new(11)).expect("a port");
        let address = listener.local_addr().expect("its address");
        let wildcard = SocketAddr::from((Ipv4Addr::UNSPECIFIED, address.port()));
        let tried: Vec<SocketAddr> = [Some(address), cfg!(target_os = "linux").then_some(wildcard)]
            .into_iter()
            .flatten()
            .collect();
        for at in tried {
            let beside = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)
                .expect("a socket");
            beside
                .set_reuse_address(true)
                .expect("the socket asks to share its address");
            assert!(
                beside.bind(&at.into()).is_err(),
                "a socket bound {at} beside the daemon on {address}: look at listen_on in crates/hive/src/daemon/kept.rs"
            );
        }
    }

    /// On Windows the listener of a start is bound with `SO_EXCLUSIVEADDRUSE` (the module doc, The
    /// port): the option reads back as set.
    #[cfg(windows)]
    #[test]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that reads SO_EXCLUSIVEADDRUSE back, which neither the standard library nor the version of socket2 of the workspace gives"
    )]
    fn the_listener_of_a_start_is_bound_with_exclusiveaddruse() {
        use std::os::windows::io::AsRawSocket as _;
        use windows_sys::Win32::Networking::WinSock::{
            SO_EXCLUSIVEADDRUSE, SOCKET, SOL_SOCKET, getsockopt,
        };
        let (listener, _) = bind(&[], &SeededEntropy::new(12)).expect("a port");
        let raw = SOCKET::try_from(listener.as_raw_socket()).expect("a socket of Windows");
        let (mut on, mut size): (i32, i32) = (0, 4);
        // SAFETY: `raw` is the socket that `listener` owns for the whole call, and the value is an
        // `i32` on the stack whose size is passed with it, as the option asks.
        let read = unsafe {
            getsockopt(
                raw,
                SOL_SOCKET,
                SO_EXCLUSIVEADDRUSE,
                (&raw mut on).cast::<u8>(),
                &raw mut size,
            )
        };
        assert_eq!(read, 0, "the option reads");
        assert_eq!(
            on, 1,
            "the listener is bound with SO_EXCLUSIVEADDRUSE: look at listen_on in crates/hive/src/daemon/kept.rs"
        );
    }

    /// A source that draws the same bytes each time: the first two name one port of [`DRAWN`].
    struct Always(u16);

    impl Entropy for Always {
        fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
            let mut bytes = [0; RANDOM_BYTES];
            bytes[..2].copy_from_slice(&(self.0 - DRAWN.start).to_be_bytes());
            Ok(bytes)
        }
    }

    /// A port of [`DRAWN`] that the test holds, so that a bind of it is refused.
    fn held() -> (TcpListener, u16) {
        DRAWN
            .clone()
            .find_map(|port| {
                TcpListener::bind((Ipv4Addr::LOCALHOST, port))
                    .ok()
                    .map(|listener| (listener, port))
            })
            .expect("a port of the drawn range is free")
    }

    /// The port that the system of [`beside`] picks.
    const PICKED: u16 = 40_000;

    /// The choice of a start on a system of the test, where other programs hold the ports of `held` and no
    /// other: the port that it listens on, and what it says of it. The ports of the machine are no matter of
    /// the test: one that it lets go is any program's, and each copy of a test draws the same from its seed.
    fn beside(held: &[u16], wanted: &[Option<u16>], entropy: &dyn Entropy) -> Took {
        let (listens, took) = choose(wanted, entropy, |port| match port {
            0 => Ok((PICKED, PICKED)),
            port if held.contains(&port) => Err(io::ErrorKind::AddrInUse.into()),
            port => Ok((port, port)),
        })
        .expect("a start binds");
        assert_eq!(listens, took.port(), "it says the port that it listens on");
        took
    }

    #[test]
    fn a_start_binds_the_port_of_the_start_before_it() {
        let home = Home::new("kept-port").expect("a home of the test");
        assert_eq!(
            read_kept(home.folder()).expect("a home without the file reads"),
            None
        );
        let took = beside(&[], &[], &SeededEntropy::new(3));
        assert!(
            matches!(took, Took::Drawn(port) if DRAWN.contains(&port)),
            "a start without a kept port draws one of the drawn range: {took:?}"
        );
        let kept = Kept {
            port: took.port(),
            process: 41,
            started_at: Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
        };
        write_kept(home.folder(), &kept).expect("the file is written");
        assert_eq!(read_kept(home.folder()).expect("it reads"), Some(kept));
        let port = read_kept(home.folder())
            .expect("it reads")
            .map(|kept| kept.port);
        assert_eq!(
            beside(&[], &[port], &SeededEntropy::new(4)),
            Took::Kept(kept.port),
            "the next start binds the kept port"
        );
        std::fs::write(home.folder().join(KEPT_FILE), b"{\"port\":\"no\"}")
            .expect("a file that does not read");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let file = home.folder().join(KEPT_FILE);
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
                .expect("the file is the owner's alone");
        }
        assert_eq!(
            read_kept(home.folder()).expect("a file that does not read is no error"),
            None,
            "a file that does not read keeps no port"
        );
    }

    /// The ports that a start wants are bound in turn: where another program holds the first, the
    /// start binds the second, and a drawn port only where both are held.
    #[test]
    fn a_start_binds_the_ports_that_it_wants_in_turn() {
        let (first, second) = (DRAWN.start, DRAWN.start + 1);
        let wanted = [Some(first), Some(second)];
        assert_eq!(
            beside(&[first], &wanted, &SeededEntropy::new(10)),
            Took::Kept(second),
            "a start binds the second port it wants where the first is held"
        );
        let took = beside(&[first, second], &wanted, &SeededEntropy::new(10));
        assert!(
            matches!(took, Took::Drawn(drawn) if !wanted.contains(&Some(drawn))),
            "a start draws a port where both that it wants are held: {took:?}"
        );
    }

    #[test]
    fn a_kept_port_that_is_taken_gives_a_drawn_port_without_a_wait() {
        let (_holding, port) = held();
        let took = beside(&[port], &[Some(port)], &SeededEntropy::new(5));
        assert!(
            matches!(took, Took::Drawn(drawn) if drawn != port && DRAWN.contains(&drawn)),
            "a kept port that is taken gives a drawn one: {took:?}"
        );
        let (_listener, took) = bind(&[Some(port)], &Always(port)).expect("a start binds");
        assert!(
            matches!(took, Took::Picked(picked) if picked != port && picked != 0),
            "where every drawn port is taken the system picks one: {took:?}"
        );
        let (_listener, took) = bind(&[Some(0)], &Always(port)).expect("a start binds");
        assert!(
            matches!(took, Took::Picked(_)),
            "a kept port of 0 is no kept port: {took:?}"
        );
    }

    #[test]
    fn every_bind_is_on_the_loopback_address() {
        let (_holding, port) = held();
        // The first port that nobody holds as the start itself binds it.
        let on_a_free_one = |binds: &dyn Fn(u16) -> io::Result<(TcpListener, Took)>| {
            DRAWN
                .clone()
                .find_map(|free| binds(free).ok().filter(|(_, took)| took.port() == free))
                .expect("a port of the drawn range is free")
        };
        let binds = [
            on_a_free_one(&|free| bind(&[Some(free)], &Always(port))),
            on_a_free_one(&|free| bind(&[], &Always(free))),
            bind(&[Some(port)], &Always(port)).expect("a picked bind"),
        ];
        let kinds: Vec<&str> = binds
            .iter()
            .map(|(_, took)| match took {
                Took::Kept(_) => "kept",
                Took::Drawn(_) => "drawn",
                Took::Picked(_) => "picked",
            })
            .collect();
        assert_eq!(kinds, ["kept", "drawn", "picked"]);
        for (listener, took) in &binds {
            let address = listener.local_addr().expect("an address");
            assert_eq!(
                address.ip(),
                Ipv4Addr::LOCALHOST,
                "the bind of {took:?} is on the loopback address"
            );
            assert_eq!(address.port(), took.port());
        }
    }
}
