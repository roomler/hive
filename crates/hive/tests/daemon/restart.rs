//! A restart: nothing is lost, the spool is drained, cursors hold, surfaces connect again, and no
//! session ends because the daemon restarted.
//!
//! The shim of these tests hands each hook over as the shim of block B12 does: it posts the hook
//! with its stamp to the daemon that the `api.json` of the home names, and keeps it in the spool
//! under the same stamp where no daemon takes it.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use hive::cli::client::read_answer;
use hive::daemon::home::read_api_file;
use hive::daemon::kept::read_kept;
use hive::daemon::lock::HomeLock;
use hive::daemon::spool::{BOUND, Kept, keep, waiting};
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive_api::contract::door::API_FILE;
use hive_api::contract::live::EventItem;
use hive_core::time::Timestamp;
use hive_testkit::runner::server::Server;

use super::commands::{Foreground, Started, run, until};
use super::live::{events_after, every_event, hook, kept, open};

/// The hooks of one session that a shim kept in the spool while it found no daemon.
const SPOOLED: [&str; 2] = [
    r#"{"hook_event_name":"SessionStart","session_id":"spooled","cwd":"/work/shop","source":"startup"}"#,
    r#"{"hook_event_name":"SubagentStart","session_id":"spooled","agent_id":"a1","agent_type":"Explore"}"#,
];

#[test]
fn a_restart_keeps_the_port_and_takes_what_was_spooled_once_it_serves() {
    let home = Started::new("restart");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let first = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    for (n, body) in (1_u8..).zip(SPOOLED) {
        let stamp = Stamp {
            at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n)).expect("a time"),
            seed: [n; SEED_BYTES],
        };
        let kept = keep(&home.folder, "claude-code", &stamp, body.as_bytes(), &BOUND)
            .expect("the hook is kept");
        assert!(matches!(kept, Kept::File(_)), "{kept:?}");
    }
    let restarted = run(&home.folder, &["daemon", "restart"]);
    assert_eq!(restarted.code(), Some(0), "{restarted:?}");
    let second = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    assert_eq!(second.port, first.port, "the restart keeps the port");
    assert_ne!(second.process, first.process, "another process serves");
    // The test asks the daemon through its API until the hooks of the spool are in the tree, and
    // then reads the spool until the drain removed what it took: a pass removes a segment once
    // the store is synced through its takes, after the tree shows its hooks, and a pass whose read
    // the system refused for an instant leaves the segment to the next pass, a tick later (the
    // module doc of the spool). The rename of `open.log` to a segment, beside which a listing on
    // Windows may name neither name, came before the hooks reached the tree, so a listing after it
    // names each segment that stands. A stop before the removal would leave a segment that the
    // next start takes again, which the record of the hooks taken keeps from being taken twice.
    assert!(
        until(|| {
            let tree = run(&home.folder, &["tree"]);
            tree.code() == Some(0) && tree.output.contains("explore")
        }),
        "the hooks of the spool are in the tree once the daemon serves: {:?}",
        run(&home.folder, &["tree"])
    );
    assert!(
        until(|| waiting(&home.folder).is_ok_and(|hooks| hooks.is_empty())),
        "the drain removes what it took from the spool once it serves: {:?} left",
        waiting(&home.folder).map(|hooks| hooks.len())
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    assert_eq!(
        waiting(&home.folder).expect("the spool reads").len(),
        0,
        "the daemon drained the spool once it served"
    );
}

/// The daemon of a home as its clients find it: at the port and with the token that the `api.json`
/// of the home names now, which a restart draws anew.
pub(super) struct OfTheHome {
    /// The folder of the home.
    pub(super) folder: PathBuf,
}

impl Server for OfTheHome {
    fn address(&self) -> SocketAddr {
        let api = read_api_file(&self.folder).expect("the api.json of the daemon reads");
        SocketAddr::from((Ipv4Addr::LOCALHOST, api.port))
    }

    fn token(&self) -> String {
        let api = read_api_file(&self.folder).expect("the api.json of the daemon reads");
        api.token.as_str().to_owned()
    }

    fn home(&self) -> &Path {
        &self.folder
    }
}

/// The stamp of the hook `n` of a test: its own time and its own seed, as a shim draws them.
fn stamp_of(n: u32) -> Stamp {
    let mut seed = [0_u8; SEED_BYTES];
    seed[..4].copy_from_slice(&n.to_le_bytes());
    seed[SEED_BYTES - 1] = 0x5a;
    Stamp {
        at: Timestamp::from_unix_millis(1_893_484_800_000 + i64::from(n)).expect("a time"),
        seed,
    }
}

/// How long the shim of the tests waits for each step of a post: far past what a step takes.
const POST_WAIT: Duration = Duration::from_secs(10);

/// What became of a hook that the shim of the tests handed over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Handed {
    /// The daemon answered it `200`.
    Taken,
    /// No daemon took it, and it is kept in the spool.
    Spooled,
}

/// Hands one hook of Claude Code over as the shim does: posted with its stamp, and kept in the
/// spool under the same stamp where no daemon answers it `200`.
fn hand(home: &Path, stamp: &Stamp, body: &str) -> Handed {
    if posted(home, stamp, body) == Some(200) {
        return Handed::Taken;
    }
    let kept = keep(home, "claude-code", stamp, body.as_bytes(), &BOUND).expect("the hook is kept");
    assert!(matches!(kept, Kept::File(_)), "{kept:?}");
    Handed::Spooled
}

/// The status of the answer of the daemon that the `api.json` of the home names to a hook posted
/// with its stamp, or `None` where none answered.
fn posted(home: &Path, stamp: &Stamp, body: &str) -> Option<u16> {
    let api = read_api_file(home).ok()?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, api.port));
    let mut stream = TcpStream::connect_timeout(&address, POST_WAIT).ok()?;
    stream.set_read_timeout(Some(POST_WAIT)).ok()?;
    stream.set_write_timeout(Some(POST_WAIT)).ok()?;
    let request = format!(
        "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n{STAMP}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        api.port,
        api.token.as_str(),
        stamp.text(),
        body.len()
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).ok()?;
    read_answer(&answer).map(|answered| answered.status)
}

/// The start of the session of the test of a restart under load.
const LOADED: &str = r#"{"hook_event_name":"SessionStart","session_id":"loaded","cwd":"/work/shop","source":"startup"}"#;

/// The start of the worker `agent` in that session.
fn worker_start(agent: &str) -> String {
    format!(
        r#"{{"hook_event_name":"SubagentStart","session_id":"loaded","agent_id":"{agent}","agent_type":"Explore"}}"#
    )
}

/// The hooks that the shim hands over before the restart, and again after it is done.
const AROUND: u32 = 40;

/// The most hooks that the shim hands over in the test, a bound of safety alone: the shim stops
/// once the test saw its count grow by [`AROUND`] after the restart, and no run reaches the bound.
/// A run that reaches it fails and names it.
const HOOKS_MOST: u32 = 50_000;

/// The most hooks that the shim spools one after another before the test has seen the restart
/// return: there it waits for the restart to be done. The spool keeps a hook in tens of
/// microseconds, so a shim that did not wait would spool the time of the restart multiplied by the
/// speed of a keep, a number that grows with how slow or loaded the runner is, reaches
/// [`HOOKS_MOST`] on a slow one, and gives the drain after the restart a time that grows with it.
const SPOOLED_IN_A_ROW: u32 = 500;

/// Ends the shim of a test when it is dropped, also where the test fails.
struct Ends(Arc<AtomicBool>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// The shim hands hooks over, one after another as fast as the daemon answers, while the daemon
/// restarts in the middle: those that a daemon takes and those that the shim spools while none
/// answers. Where it has spooled [`SPOOLED_IN_A_ROW`] in a row before the test has seen the restart
/// return, it waits for that before it hands the next, so that what it spools while no daemon
/// answers is the same on every runner, and the test holds the rule and not the speed of the
/// runner: the hooks are handed before, during and after the restart all the same, and every one
/// of them is held to the rule. Once the spool is drained, the log holds the start of each worker
/// once, under the id that the shim's hook gives it, no id holds two texts, and the log holds the
/// end of nothing.
#[test]
fn a_restart_under_load_loses_nothing_and_ends_no_session() {
    let home = Started::new("loaded");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let handed_count = Arc::new(AtomicU32::new(0));
    let ends = Ends(Arc::new(AtomicBool::new(false)));
    let restart_done = Arc::new(AtomicBool::new(false));
    let shim = {
        let folder = home.folder.clone();
        let count = Arc::clone(&handed_count);
        let ending = Arc::clone(&ends.0);
        let done = Arc::clone(&restart_done);
        thread::spawn(move || {
            let mut handed = vec![(String::new(), hand(&folder, &stamp_of(0), LOADED))];
            let mut spooled_in_a_row = 0;
            for n in 1..=HOOKS_MOST {
                if spooled_in_a_row >= SPOOLED_IN_A_ROW && !done.load(Ordering::SeqCst) {
                    until(|| done.load(Ordering::SeqCst) || ending.load(Ordering::SeqCst));
                    spooled_in_a_row = 0;
                }
                if ending.load(Ordering::SeqCst) {
                    break;
                }
                let agent = format!("worker-{n}");
                let body = worker_start(&agent);
                let what = hand(&folder, &stamp_of(n), &body);
                spooled_in_a_row = if what == Handed::Spooled {
                    spooled_in_a_row + 1
                } else {
                    0
                };
                handed.push((agent, what));
                count.store(n, Ordering::SeqCst);
            }
            handed
        })
    };
    assert!(
        until(|| handed_count.load(Ordering::SeqCst) >= AROUND),
        "the shim hands hooks over before the restart"
    );
    let restarted = run(&home.folder, &["daemon", "restart"]);
    restart_done.store(true, Ordering::SeqCst);
    assert_eq!(restarted.code(), Some(0), "{restarted:?}");
    let after = handed_count.load(Ordering::SeqCst);
    assert!(
        until(|| handed_count.load(Ordering::SeqCst) >= after + AROUND),
        "the shim hands hooks over after the restart: {} of HOOKS_MOST, {HOOKS_MOST}, handed",
        handed_count.load(Ordering::SeqCst)
    );
    drop(ends);
    let handed = shim.join().expect("the shim of the test ends");
    assert_eq!(
        handed[0].1,
        Handed::Taken,
        "the start of the session is taken before the restart"
    );
    // A hook that the shim spooled after the drain of the restart read the spool waits for the
    // next start. The test reads the spool once the daemon stopped, and asks the daemon through
    // its API once it serves again: on Windows a listing that a pass renames a file beside may
    // name it under neither name (the module doc of the spool).
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let left = waiting(&home.folder).expect("the spool reads").len();
    let again = run(&home.folder, &["daemon", "start"]);
    assert_eq!(again.code(), Some(0), "{again:?}");
    let spooled = handed
        .iter()
        .filter(|(_, handed)| *handed == Handed::Spooled)
        .count();
    let daemon = OfTheHome {
        folder: home.folder.clone(),
    };
    let sent: BTreeMap<String, usize> = handed
        .iter()
        .skip(1)
        .map(|(agent, _)| (agent.clone(), 1))
        .collect();
    let read = || {
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        let mut workers: BTreeMap<String, usize> = BTreeMap::new();
        for item in every_event(&daemon).values() {
            let kind = item["event"]["kind"].as_str().unwrap_or("").to_owned();
            if let Some(worker) = item["event"]["data"]["worker"]["harness_id"].as_str() {
                *workers.entry(worker.to_owned()).or_default() += 1;
            }
            *kinds.entry(kind).or_default() += 1;
        }
        (kinds, workers)
    };
    // The daemon takes the hooks that the spool held at its stop once it serves.
    until(|| read().1 == sent);
    let (kinds, workers) = read();
    assert_eq!(
        workers,
        sent,
        "the log holds the start of each worker that the shim handed over once, of {} hooks of which {spooled} were spooled and {left} were in the spool at the stop",
        handed.len()
    );
    assert_eq!(
        kinds.get("session.started"),
        Some(&1),
        "one start of the session: {kinds:?}"
    );
    let ended: Vec<&String> = kinds
        .keys()
        .filter(|kind| kind.ends_with(".ended"))
        .collect();
    assert!(
        ended.is_empty(),
        "the restart ends no session, no agent and no run: {kinds:?}"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let checked = run(&home.folder, &["db", "check"]);
    assert_eq!(checked.code(), Some(0), "{checked:?}");
    assert!(
        checked.output.contains(", 0 differing,"),
        "a hook that a daemon took and the shim spooled as well gives the same texts under the same ids, by its stamp: {checked:?}"
    );
}

/// The starts of a session and of a worker in it, before the restart, and of a second worker
/// after it.
const BEFORE: [&str; 2] = [
    r#"{"hook_event_name":"SessionStart","session_id":"followed","cwd":"/work/shop","source":"startup"}"#,
    r#"{"hook_event_name":"SubagentStart","session_id":"followed","agent_id":"w1","agent_type":"Explore"}"#,
];
const AFTER: &str = r#"{"hook_event_name":"SubagentStart","session_id":"followed","agent_id":"w2","agent_type":"Plan"}"#;

/// A stream that follows the log ends whole at the stop of the restart, and connects again to the
/// daemon that the restart started, with the cursor of its last frame and the new token: its
/// backlog is what a list after that cursor gives, and no reset, since the cursor is a position of
/// the store that the restart kept.
#[test]
fn a_stream_connects_again_after_a_restart_with_its_cursor() {
    let home = Started::new("followed");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let daemon = OfTheHome {
        folder: home.folder.clone(),
    };
    for body in BEFORE {
        hook(&daemon, body);
    }
    let (status, mut live) = open(&daemon, None);
    assert_eq!(status, 200, "the stream is served");
    let cursor = loop {
        let got = live.next();
        if got.event.as_deref() == Some("caught_up") {
            break got.id.expect("a caught_up names its cursor");
        }
    };
    let token = daemon.token();
    let restarted = run(&home.folder, &["daemon", "restart"]);
    assert_eq!(restarted.code(), Some(0), "{restarted:?}");
    assert!(
        live.ended_whole(),
        "the stream ends whole at the stop of the daemon, so that its client connects again"
    );
    assert_ne!(daemon.token(), token, "the restart draws a new token");
    hook(&daemon, AFTER);
    let (status, mut again) = open(&daemon, Some(&cursor));
    assert_eq!(status, 200, "the stream connects again");
    let mut backlog = BTreeMap::new();
    loop {
        let got = again.next();
        assert_ne!(
            got.event.as_deref(),
            Some("reset"),
            "the cursor of the daemon before the restart holds after it"
        );
        match (got.event.as_deref(), &got.data) {
            (Some("caught_up"), _) => break,
            (Some("event"), Some(data)) => {
                let item: EventItem = serde_json::from_str(data).expect("an item");
                backlog.insert(item.id().expect("an id"), kept(&item));
            }
            _ => {}
        }
    }
    drop(again);
    assert!(
        backlog
            .values()
            .any(|item| item["event"]["data"]["worker"]["harness_id"] == "w2"),
        "the backlog holds what the daemon took after the restart: {backlog:?}"
    );
    assert_eq!(
        backlog,
        events_after(&daemon, Some(&cursor)),
        "the backlog after the cursor is what a list after it gives"
    );
}

/// A daemon that a service starts (`--detached`) and that finds the home held by no daemon that answers
/// ends with 1, so that the service tries again, and the log of the home says once why, however often
/// it tries. Beside a daemon that answers it ends with 0, and once the lock is free it starts.
#[test]
fn a_daemon_of_a_service_ends_with_0_only_where_another_serves_the_home() {
    let home = Started::new("held");
    let lock = HomeLock::take(&home.folder).expect("the lock of the home");
    for round in 1..=2 {
        let refused = run(&home.folder, &["daemon", "--detached"]);
        assert_eq!(refused.code(), Some(1), "the try {round}: {refused:?}");
        let log = std::fs::read_to_string(home.folder.join("logs").join("daemon.log"));
        let log = log.expect("the log of the home");
        assert_eq!(
            log.matches("no daemon of the home answers").count(),
            1,
            "{log}"
        );
    }
    drop(lock);
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let second = run(&home.folder, &["daemon", "--detached"]);
    assert_eq!(second.code(), Some(0), "the home is served: {second:?}");
}

/// A start whose daemon ended since another process holds the home waits on: that one may be a daemon
/// that is busy, or stops. It is done once a daemon answers.
#[test]
fn a_start_beside_a_home_that_is_held_waits_until_a_daemon_answers() {
    let home = Started::new("busy");
    let lock = HomeLock::take(&home.folder).expect("the lock of the home");
    let folder = home.folder.clone();
    let start = thread::spawn(move || run(&folder, &["daemon", "start"]));
    let log = home.folder.join("logs").join("daemon.log");
    assert!(
        until(|| std::fs::read_to_string(&log)
            .is_ok_and(|log| log.contains("no daemon of the home answers"))),
        "the daemon of the command says why it ends"
    );
    // Two seconds, in which a command that takes that end for its own is over.
    let mut looks = 0;
    until(|| {
        looks += 1;
        looks > 20
    });
    assert!(!start.is_finished(), "the command waits on");
    drop(lock);
    let mut daemon = Foreground::start(&home.folder);
    let started = start.join().expect("the command ends");
    assert_eq!(started.code(), Some(0), "{started:?}");
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let ended = daemon.ended();
    assert_eq!(ended.code(), Some(0), "{ended:?}");
}

#[test]
fn a_second_daemon_of_one_home_ends_at_once_and_names_the_first() {
    let home = Started::new("second");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    let api = std::fs::read(home.folder.join(API_FILE)).expect("the api.json of the first");
    let mut second = Foreground::start(&home.folder);
    let ended = second.ended();
    assert_eq!(
        ended.code(),
        Some(1),
        "a second daemon of the home ends with 1: {ended:?}"
    );
    let home_text = home.folder.display().to_string();
    assert!(
        ended.errors.contains(&home_text)
            && ended
                .errors
                .contains(&format!("the process {}", kept.process))
            && ended.errors.contains(&format!("127.0.0.1:{}", kept.port)),
        "the second names the home, and the process and the port of the first: {ended:?}"
    );
    assert_eq!(
        std::fs::read(home.folder.join(API_FILE)).expect("the api.json of the first"),
        api,
        "the second wrote nothing over the api.json of the first"
    );
    assert_eq!(
        read_kept(&home.folder).expect("daemon.json reads"),
        Some(kept),
        "the second wrote nothing over the daemon.json of the first"
    );
    let status = run(&home.folder, &["daemon", "status"]);
    assert_eq!(status.code(), Some(0), "the first still runs: {status:?}");
}
