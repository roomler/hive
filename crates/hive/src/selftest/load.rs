//! The check `load`: calls of hooks over kept connections to the daemon of the prefix, as the load
//! test of block B14 makes them (`tests/daemon/load.rs`), each timed against the budget of an
//! answer.
//!
//! **The calls.** It reads the port and the token of the daemon from `api.json` of the prefix's
//! home, as the hook shim does, and opens [`CONNECTIONS`] connections to it, each kept for all of
//! its calls. Each connection plays a session of its own, under an id that the selftest draws:
//! `SessionStart`, then `PreToolUse` and `PostToolUse` of each call of a tool, with the inputs that
//! `session` and `hooks` give their handlers ([`session::input`]), each posted as
//! `POST /hooks/claude-code` with the token. The connections post at once, and each posts its next
//! call once the last is answered, so that the daemon answers as fast as it can: [`CALLS`] calls
//! in all, a thousand a second for ten seconds where it holds the rate.
//!
//! **The times.** Each call is timed by the clock of the system, from before its request is
//! written to after its answer is read whole, and the run of the calls from before the first to
//! after the last. A call is bounded by the less of [`CALL_BOUND`] and the time left of the check,
//! for its whole request and its whole answer, and the connections make no call once the time of
//! the check is gone. A connection whose call failed makes no other.
//!
//! **What holds.** It passes where every call was made and answered `200`, the 99th percentile of
//! the answers is within [`BUDGET_MS`], the budget of block B12 for the round trip of a hook of the
//! form `http`, which starts no process, and the calls together took no more than [`SECONDS`]: a
//! thousand a second. A call that was not answered is said before the calls that the time of the
//! check cut, and those before an answer or a run over its time, so that a failure by the time of
//! the machine alone says only that. The report keeps the 99th percentile and the budget wherever
//! a call was answered.
//!
//! **The floor.** Before the calls, the same kept connections ask at once for the floor of the
//! machine as the load test of block B14 measures it, [`FLOOR`] times together, each asking again
//! once it is answered: `GET /v1/actor` ([`FLOOR_ROUTE`]) with the token, the cheapest route of the
//! daemon, which writes nothing to the store. Each ask is timed and bounded as a call is, and a
//! connection whose ask was not answered `200` asks no more and makes no call. Where an ask was
//! answered, the report keeps the floor's 99th percentile beside that of the calls, as
//! `load_floor_p99_ms`, so that it tells the machine from Hive's path, and an ask not answered
//! fails the check.
//!
//! It holds the budget as it is, on every machine: it takes the floor of the machine or the disk
//! away from nothing, as the load test of block B14 does beyond a slow machine and holds nothing of
//! on a runner that GitHub hosts. A node that cannot answer within the budget under its own work is
//! a finding for its person. That is why it runs only where it is named (the module doc of
//! [`super::check`]): it is asked on a node, where it holds the budget as a bound.

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::thread;
use std::time::Duration;

use hive_core::clock::{Clock, Entropy};
use hive_core::time::Timestamp;

use super::check::Check;
use super::report::{CheckReport, Load, Outcome, Percentiles};
use super::session::{self, Played};
use super::steps::Context;
use super::timing;
use crate::daemon::home::read_api_file;

/// The kept connections, which post at once, as many as the load test of block B14 keeps.
pub const CONNECTIONS: u32 = 16;

/// The calls a second that the run holds to.
pub const RATE: u32 = 1000;

/// The seconds of the run.
pub const SECONDS: u32 = 10;

/// The calls of the run: [`RATE`] a second for [`SECONDS`].
pub const CALLS: u32 = RATE * SECONDS;

/// The calls that each connection makes: its `SessionStart` and the two points of each of its
/// calls of a tool.
pub const EACH: u32 = CALLS / CONNECTIONS;

/// The budget of an answer at the 99th percentile, in milliseconds: that of block B12 for the round
/// trip of a hook of the form `http`.
pub const BUDGET_MS: u64 = super::steps::HOOK_BUDGET_MS;

/// The most that one call takes, its connect included, before the time left of the check.
pub const CALL_BOUND: Duration = Duration::from_secs(5);

/// The path of the hooks of Claude Code.
pub const ROUTE: &str = "/hooks/claude-code";

/// The asks of the floor of the machine, over the kept connections at once, as many as the load
/// test of block B14 asks.
pub const FLOOR: u32 = 2000;

/// The asks of the floor that each connection makes.
pub const FLOOR_EACH: u32 = FLOOR / CONNECTIONS;

/// The route of the floor: the cheapest of the daemon, which writes nothing to the store.
pub const FLOOR_ROUTE: &str = "/v1/actor";

/// The most bytes of the answer of one call that a connection keeps.
pub const ANSWER_MOST: usize = 1 << 20;

/// The end of the head of an answer.
const HEAD_END: &[u8] = b"\r\n\r\n";

/// The most bytes of one read.
const READ_MOST: usize = 8 * 1024;

/// The point and the number of the call of a tool of the `n`th call of a connection, counted from
/// 0: `SessionStart` first, then `PreToolUse` and `PostToolUse` of the call 1, of the call 2, and
/// so on.
pub fn hook_of(n: u32) -> (&'static str, u32) {
    match n {
        0 => ("SessionStart", 0),
        n if n % 2 == 1 => ("PreToolUse", n.div_ceil(2)),
        n => (session::TIMED_POINT, n / 2),
    }
}

/// `load`: see the module doc.
pub fn run(context: &Context<'_>) -> (CheckReport, Option<Load>) {
    run_by(
        &context.prefix.home(),
        &context.prefix.work(),
        context.clock,
        context.entropy,
        context.deadline,
    )
}

/// `load` against the daemon of the home `home`, with its sessions in the folder `work`, by
/// `deadline` as `clock` reads it.
pub fn run_by(
    home: &Path,
    work: &Path,
    clock: &dyn Clock,
    entropy: &dyn Entropy,
    deadline: Timestamp,
) -> (CheckReport, Option<Load>) {
    let check = Check::Load;
    let file = match read_api_file(home) {
        Ok(file) => file,
        Err(error) => {
            return (
                failed(check, format!("the daemon names no port: {error}")),
                None,
            );
        }
    };
    let Some(played) = sessions(clock, entropy, work) else {
        return (
            failed(
                check,
                "the system gave no randomness for the id of a session".to_owned(),
            ),
            None,
        );
    };
    let mut kept = Vec::new();
    for _ in 0..CONNECTIONS {
        let now = clock.now();
        let call = timing::after(now, CALL_BOUND.min(timing::between(now, deadline)));
        match Kept::open(file.port, file.token.as_str(), clock, call) {
            Ok(connection) => kept.push(connection),
            Err(error) => {
                return (
                    failed(check, format!("the daemon took no connection: {error}")),
                    None,
                );
            }
        }
    }
    let loaded = loaded(clock, deadline, kept, &played);
    held(&loaded)
}

/// The sessions of the [`CONNECTIONS`], one each, each under an id of its own drawn from `clock`
/// and `entropy`, in the folder `work`; `None` where the system gave no randomness.
pub fn sessions(clock: &dyn Clock, entropy: &dyn Entropy, work: &Path) -> Option<Vec<Played>> {
    (0..CONNECTIONS)
        .map(|_| {
            hive_core::clock::draw(clock, entropy)
                .ok()
                .map(|drawn| Played {
                    session: drawn.uuid().to_string(),
                    work: work.to_owned(),
                })
        })
        .collect()
}

/// One kept connection, which posts one input at a time.
pub trait Post: Send {
    /// Posts `body` and reads its answer whole by `deadline`, as `clock` reads it: the status of the
    /// answer.
    ///
    /// # Errors
    ///
    /// Where the request was not written whole or the answer not read whole by `deadline`, or the
    /// answer does not read.
    fn post(&mut self, body: &[u8], clock: &dyn Clock, deadline: Timestamp) -> io::Result<u16>;

    /// Asks for the floor, [`FLOOR_ROUTE`], and reads its answer whole by `deadline`, as `clock`
    /// reads it: the status of the answer.
    ///
    /// # Errors
    ///
    /// As [`Post::post`].
    fn floor(&mut self, clock: &dyn Clock, deadline: Timestamp) -> io::Result<u16>;
}

/// What the calls of one connection, or of all of them, made.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Posted {
    /// The calls made, and those of them answered `200`.
    pub calls: u32,
    /// See [`Posted::calls`].
    pub answered: u32,
    /// The time of each call answered `200`, in milliseconds.
    pub took: Vec<u64>,
    /// What the first call that was not answered `200` met.
    pub first: Option<String>,
}

/// What the run of the calls made: the calls of every connection, the asks of the floor before
/// them, and the time of the run, in milliseconds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Loaded {
    /// The calls of every connection together.
    pub posted: Posted,
    /// The asks of the floor of every connection together.
    pub floor: Posted,
    /// The time from before the first call to after the last.
    pub run_ms: u64,
}

/// The asks of the floor and then the calls of every connection of `kept`, the session of each in
/// `played` beside it, each made at once on threads of their own while `clock` says that time is
/// left before `deadline`. A connection whose ask of the floor was not answered `200` makes no
/// call.
pub fn loaded<P: Post>(
    clock: &dyn Clock,
    deadline: Timestamp,
    mut kept: Vec<P>,
    played: &[Played],
) -> Loaded {
    kept.truncate(played.len());
    let floors = at_once(&mut kept, |post, _| floored(post, clock, deadline));
    let began = clock.now();
    let each = at_once(&mut kept, |post, n| {
        if floors[n].first.is_some() {
            Posted::default()
        } else {
            posted(post, clock, deadline, &played[n])
        }
    });
    let run_ms = millis(timing::between(began, clock.now()));
    Loaded {
        posted: together(each),
        floor: together(floors),
        run_ms,
    }
}

/// What `each` made of every connection of `kept`, by its place, called at once on threads of
/// their own. A thread that panicked or did not start made one call, which failed.
fn at_once<P: Post>(kept: &mut [P], each: impl Fn(&mut P, usize) -> Posted + Sync) -> Vec<Posted> {
    let each = &each;
    thread::scope(|scope| {
        let threads: Vec<_> = kept
            .iter_mut()
            .enumerate()
            .map(|(n, post)| {
                thread::Builder::new()
                    .name("selftest-load".to_owned())
                    .spawn_scoped(scope, move || each(post, n))
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| match thread {
                Ok(thread) => thread.join().unwrap_or_else(|_| Posted {
                    calls: 1,
                    first: Some("the thread of a connection panicked".to_owned()),
                    ..Posted::default()
                }),
                Err(error) => Posted {
                    calls: 1,
                    first: Some(format!("the thread of a connection did not start: {error}")),
                    ..Posted::default()
                },
            })
            .collect()
    })
}

/// The calls of every connection together, the first that failed of the first connection with one.
fn together(each: Vec<Posted>) -> Posted {
    let mut all = Posted::default();
    for one in each {
        all.calls = all.calls.saturating_add(one.calls);
        all.answered = all.answered.saturating_add(one.answered);
        all.took.extend(one.took);
        all.first = all.first.or(one.first);
    }
    all
}

/// The [`FLOOR_EACH`] asks of the floor of one connection, as [`posted`] makes its calls.
pub fn floored(post: &mut dyn Post, clock: &dyn Clock, deadline: Timestamp) -> Posted {
    timed(FLOOR_EACH, clock, deadline, |_, by| {
        ("the floor", post.floor(clock, by))
    })
}

/// The [`EACH`] calls of one connection in the session `played`, in the order of [`hook_of`],
/// while `clock` says that time is left before `deadline`, each bounded by [`CALL_BOUND`] and that
/// time. It stops at the first call that is not answered `200`.
pub fn posted(
    post: &mut dyn Post,
    clock: &dyn Clock,
    deadline: Timestamp,
    played: &Played,
) -> Posted {
    timed(EACH, clock, deadline, |n, by| {
        let (point, call) = hook_of(n);
        let body = serde_json::to_vec(&session::input(point, played, call)).unwrap_or_default();
        (point, post.post(&body, clock, by))
    })
}

/// `count` calls of `call`, the `n`th given its number and its deadline, while `clock` says that
/// time is left before `deadline`, each bounded by [`CALL_BOUND`] and that time and timed from
/// before it to after it. It stops at the first call that is not answered `200`, which `call` names.
fn timed(
    count: u32,
    clock: &dyn Clock,
    deadline: Timestamp,
    mut call: impl FnMut(u32, Timestamp) -> (&'static str, io::Result<u16>),
) -> Posted {
    let mut posted = Posted::default();
    for n in 0..count {
        let start = clock.now();
        let left = timing::between(start, deadline);
        if left.is_zero() {
            break;
        }
        posted.calls += 1;
        let (what, answer) = call(n, timing::after(start, CALL_BOUND.min(left)));
        let took = millis(timing::between(start, clock.now()));
        let met = match answer {
            Ok(200) => {
                posted.answered += 1;
                posted.took.push(took);
                continue;
            }
            Ok(status) => format!("{what} was answered {status}"),
            Err(error) => format!("{what} was not answered: {error}"),
        };
        posted.first = Some(met);
        break;
    }
    posted
}

/// Whether the calls of `load` held, and what the report keeps of them (the module doc, What
/// holds).
pub fn held(loaded: &Loaded) -> (CheckReport, Option<Load>) {
    let check = Check::Load;
    let posted = &loaded.posted;
    let floor = &loaded.floor;
    let p99 = Percentiles::of(&posted.took).p99;
    let load = (!posted.took.is_empty()).then(|| Load {
        p99_ms: p99,
        budget_ms: BUDGET_MS,
        floor_p99_ms: (!floor.took.is_empty()).then(|| Percentiles::of(&floor.took).p99),
    });
    let said = if posted.answered < posted.calls {
        Some(format!(
            "{} of {} calls were not answered 200 within their bound: {}",
            posted.calls - posted.answered,
            posted.calls,
            posted.first.as_deref().unwrap_or("nothing")
        ))
    } else if floor.answered < floor.calls {
        Some(format!(
            "{} of {} asks of the floor were not answered 200 within their bound: {}",
            floor.calls - floor.answered,
            floor.calls,
            floor.first.as_deref().unwrap_or("nothing")
        ))
    } else if posted.calls < CALLS {
        Some(format!(
            "{} of {CALLS} calls were made within the time of the check",
            posted.calls
        ))
    } else if p99 > BUDGET_MS {
        Some(format!(
            "an answer under load took {p99} ms at the 99th percentile, over its budget of {BUDGET_MS} ms"
        ))
    } else if loaded.run_ms > u64::from(SECONDS) * 1000 {
        Some(format!(
            "the {CALLS} calls took {} ms, more than the {SECONDS} s of {RATE} a second",
            loaded.run_ms
        ))
    } else {
        None
    };
    let report = match said {
        Some(why) => failed(check, why),
        None => CheckReport::of(check, Outcome::Passed, None),
    };
    (report, load)
}

/// A check that did not hold, because of `why`.
fn failed(check: Check, why: String) -> CheckReport {
    CheckReport::of(check, Outcome::Failed, Some(why))
}

/// A length of time in whole milliseconds.
fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// A connection kept to the daemon, which posts hooks with the token of `api.json`.
pub struct Kept {
    stream: TcpStream,
    /// The head of a request, but its length.
    head: String,
    /// The request of the floor, whole.
    floor: Vec<u8>,
    /// What was read past the answer before.
    pending: Vec<u8>,
}

impl Kept {
    /// A connection to the port `port` of the loopback address, made by `deadline`, which posts
    /// with `token`.
    ///
    /// # Errors
    ///
    /// Where no connection is made by `deadline`.
    pub fn open(
        port: u16,
        token: &str,
        clock: &dyn Clock,
        deadline: Timestamp,
    ) -> io::Result<Self> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&address, left_of(clock, deadline)?)?;
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            head: format!(
                "POST {ROUTE} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\n"
            ),
            floor: format!(
                "GET {FLOOR_ROUTE} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n\r\n"
            )
            .into_bytes(),
            pending: Vec::new(),
        })
    }

    /// Reads more of the answer by `deadline` into `pending`.
    fn more(&mut self, clock: &dyn Clock, deadline: Timestamp) -> io::Result<()> {
        self.stream
            .set_read_timeout(Some(left_of(clock, deadline)?))?;
        let mut buffer = [0; READ_MOST];
        match self.stream.read(&mut buffer) {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the daemon closed the connection",
            )),
            Ok(read) => {
                self.pending.extend_from_slice(&buffer[..read]);
                if self.pending.len() > ANSWER_MOST {
                    return Err(io::Error::other(format!(
                        "an answer of more than {ANSWER_MOST} bytes"
                    )));
                }
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(()),
            Err(error) => Err(silent_or(error)),
        }
    }

    /// Writes `request` whole and reads its answer whole by `deadline`: the status of the answer.
    fn ask(&mut self, request: &[u8], clock: &dyn Clock, deadline: Timestamp) -> io::Result<u16> {
        let mut written = 0;
        while written < request.len() {
            self.stream
                .set_write_timeout(Some(left_of(clock, deadline)?))?;
            match self.stream.write(&request[written..]) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "the daemon took no more of the request",
                    ));
                }
                Ok(wrote) => written += wrote,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(silent_or(error)),
            }
        }
        let head = loop {
            if let Some(at) = self
                .pending
                .windows(HEAD_END.len())
                .position(|window| window == HEAD_END)
            {
                break at + HEAD_END.len();
            }
            self.more(clock, deadline)?;
        };
        let (status, length) = head_of(&self.pending[..head])?;
        if length > ANSWER_MOST {
            return Err(io::Error::other(format!(
                "an answer of more than {ANSWER_MOST} bytes"
            )));
        }
        while self.pending.len() < head + length {
            self.more(clock, deadline)?;
        }
        self.pending.drain(..head + length);
        Ok(status)
    }
}

impl Post for Kept {
    fn post(&mut self, body: &[u8], clock: &dyn Clock, deadline: Timestamp) -> io::Result<u16> {
        let mut request =
            format!("{}Content-Length: {}\r\n\r\n", self.head, body.len()).into_bytes();
        request.extend_from_slice(body);
        self.ask(&request, clock, deadline)
    }

    fn floor(&mut self, clock: &dyn Clock, deadline: Timestamp) -> io::Result<u16> {
        let request = std::mem::take(&mut self.floor);
        let status = self.ask(&request, clock, deadline);
        self.floor = request;
        status
    }
}

/// The status and the length of the body of the head of an answer.
///
/// # Errors
///
/// Where the head does not start with a status line of HTTP/1, a length that does not read, or a body in chunks, which a kept
/// connection cannot read by a length.
pub fn head_of(head: &[u8]) -> io::Result<(u16, usize)> {
    let text = String::from_utf8_lossy(head);
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .filter(|line| line.starts_with("HTTP/1."))
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|status| status.parse().ok())
        .ok_or_else(|| io::Error::other("an answer without a status"))?;
    let mut length = 0;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value
                .trim()
                .parse()
                .map_err(|_| io::Error::other("an answer whose length does not read"))?;
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            return Err(io::Error::other("an answer in chunks"));
        }
    }
    Ok((status, length))
}

/// The time left before `deadline`, or the error that the time of the call is gone.
fn left_of(clock: &dyn Clock, deadline: Timestamp) -> io::Result<Duration> {
    let left = timing::between(clock.now(), deadline);
    if left.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the time of the call was gone",
        ));
    }
    Ok(left)
}

/// `error`, said as the time of the call gone where the socket's time ran out.
fn silent_or(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => {
            io::Error::new(io::ErrorKind::TimedOut, "the time of the call was gone")
        }
        _ => error,
    }
}

#[cfg(test)]
mod tests;
