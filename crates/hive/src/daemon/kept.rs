//! What a daemon keeps for the next start of its home, and what it says of itself to a command
//! line: the file [`KEPT_FILE`], readable by its owner only, written once the daemon listens.
//!
//! # The port
//!
//! A surface finds the daemon again after a restart only where the address it knew still serves:
//! the origin of a page of the web UI holds the port, and so does the endpoint of telemetry that a
//! harness read when its session started. So a start binds the port of the start before it where
//! the system lets it ([`bind`]), and else a port drawn from [`DRAWN`], and else one that the
//! system picks. The port that it bound is kept for the next start. The token and the proof key of
//! `api.json` are drawn anew at every start, as the door of the contract says.
//!
//! Windows can hold ranges of ports for itself, and a program can take a free port in the
//! meantime, so a bind of the kept port may fail on any start: the next choice follows without a
//! wait, and the daemon says which port it took and why.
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
    /// The kept port.
    Kept(u16),
    /// A drawn port, where there was no kept port or the system refused it.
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

/// Binds `127.0.0.1` for a start: the kept port first, then up to [`DRAWS`] ports drawn from
/// [`DRAWN`] with `entropy`, then a port that the system picks. Never any address but the
/// loopback. No step waits.
pub fn bind(kept: Option<u16>, entropy: &dyn Entropy) -> io::Result<(TcpListener, Took)> {
    let on = |port: u16| TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
    // A port of 0 is no port of a start before: the system picks one for it.
    if let Some(port) = kept.filter(|port| *port != 0)
        && let Ok(listener) = on(port)
    {
        return Ok((listener, Took::Kept(port)));
    }
    for _ in 0..DRAWS {
        // A source that gives no bytes leaves the choice to the system.
        let Ok(bytes) = entropy.draw() else {
            break;
        };
        let port = drawn(bytes[0], bytes[1]);
        if let Ok(listener) = on(port) {
            return Ok((listener, Took::Drawn(port)));
        }
    }
    let listener = on(0)?;
    let port = listener.local_addr()?.port();
    Ok((listener, Took::Picked(port)))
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

    #[test]
    fn a_start_binds_the_port_of_the_start_before_it() {
        let home = Home::new("kept-port").expect("a home of the test");
        assert_eq!(
            read_kept(home.folder()).expect("a home without the file reads"),
            None
        );
        let (first, took) = bind(None, &SeededEntropy::new(3)).expect("the first start binds");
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
        drop(first);
        let port = read_kept(home.folder())
            .expect("it reads")
            .map(|kept| kept.port);
        let (_second, took) = bind(port, &SeededEntropy::new(4)).expect("the next start binds");
        assert_eq!(
            took,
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

    #[test]
    fn a_kept_port_that_is_taken_gives_a_drawn_port_without_a_wait() {
        let (_holding, port) = held();
        let (listener, took) = bind(Some(port), &SeededEntropy::new(5)).expect("a start binds");
        assert!(
            matches!(took, Took::Drawn(drawn) if drawn != port && DRAWN.contains(&drawn)),
            "a kept port that is taken gives a drawn one: {took:?}"
        );
        assert_eq!(
            listener.local_addr().expect("an address").port(),
            took.port()
        );
        let (_listener, took) = bind(Some(port), &Always(port)).expect("a start binds");
        assert!(
            matches!(took, Took::Picked(picked) if picked != port && picked != 0),
            "where every drawn port is taken the system picks one: {took:?}"
        );
        let (_listener, took) = bind(Some(0), &Always(port)).expect("a start binds");
        assert!(
            matches!(took, Took::Picked(_)),
            "a kept port of 0 is no kept port: {took:?}"
        );
    }

    #[test]
    fn every_bind_is_on_the_loopback_address() {
        let (_holding, port) = held();
        let (kept, _) = bind(None, &SeededEntropy::new(6)).expect("a drawn bind");
        let kept_port = kept.local_addr().expect("an address").port();
        drop(kept);
        let binds = [
            bind(Some(kept_port), &SeededEntropy::new(7)).expect("a kept bind"),
            bind(None, &SeededEntropy::new(8)).expect("a drawn bind"),
            bind(Some(port), &Always(port)).expect("a picked bind"),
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
