//! The hooks of several sessions in a random order, over folders that answer or do not, in a daemon that stops and starts and is
//! handed some of them more than once. The measure is the log of the same day in folders that answer.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;

use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::ends::Ends;
use crate::daemon::hub::asked::{Launched, WITHIN, acts_on_them, by_place, rules_and_vault};
use crate::daemon::stamp::STAMP;
use crate::daemon::taken::Taken;

/// How many orders are tried.
const ROUNDS: u64 = 24;

/// The folder of each session. The first two answer or do not together.
const FOLDERS: [&str; 2] = ["/work/shop", "/srv/till"];
const SESSIONS: usize = 3;

/// The session that Hive launched, whose prompts, calls and results the vault is asked about.
const LAUNCHED: usize = 1;

struct Dice(u64);

impl Dice {
    /// One of `0..n`.
    fn of(&mut self, n: usize) -> usize {
        for shift in [13, -7, 17] {
            self.0 ^= if shift > 0 {
                self.0 << shift
            } else {
                self.0 >> -shift
            };
        }
        usize::try_from(self.0 % n as u64).expect("a small number")
    }
}

/// How an input comes to the daemon.
#[derive(Clone, Copy, PartialEq, Debug)]
enum By {
    /// Its shim posts it.
    Post,
    /// Its shim keeps it in the spool, with the rule by which it closed the point.
    Spool(Option<&'static str>),
}

/// An input of a session, with the ways in which it comes, one behind the other.
#[derive(Clone, Debug)]
struct One {
    path: &'static str,
    stamp: Stamp,
    body: String,
    is_launched: bool,
    ways: Vec<By>,
}

fn id_of(session: usize) -> String {
    // A run is named by the first signs of its session.
    format!("{session}b1c2d3e-0000-4000-8000-000000000001")
}

/// What comes of a session, in its order.
fn inputs(
    session: usize,
    dice: &mut Dice,
) -> Vec<(&'static str, serde_json::Value, Option<&'static str>)> {
    let (id, folder) = (id_of(session), FOLDERS[session % 2]);
    let hook = |name: &str, more: &serde_json::Value| {
        let mut hook = json!({
            "session_id": id, "cwd": folder, "hook_event_name": name, "prompt_id": "p-1", "permission_mode": "default",
        });
        let members = more.as_object().expect("an object").clone();
        hook.as_object_mut().expect("an object").extend(members);
        hook
    };
    let of = |name: &str, more| ("/hooks/claude-code", hook(name, &more), None);
    let line = json!({"profile": null, "status": {
        "session_id": id, "cwd": folder, "version": "2.1.300", "model": {"id": "m-1"},
    }});
    let said = [
        ("event.name", "api_request".to_owned()),
        ("session.id", id.clone()),
        ("request_id", format!("r-{session}")),
        ("query_source", "a side request".to_owned()),
        ("model", "m-1".to_owned()),
        ("input_tokens", "12".to_owned()),
        ("output_tokens", "12".to_owned()),
        ("cache_read_tokens", "0".to_owned()),
        ("cache_creation_tokens", "0".to_owned()),
        ("ttft_ms", "120".to_owned()),
        ("duration_ms", "1200".to_owned()),
        ("cost_usd_micros", "31".to_owned()),
    ];
    let said = said.map(|(key, text)| json!({"key": key, "value": {"stringValue": text}}));
    let telemetry = json!({"resourceLogs": [{"scopeLogs": [{"logRecords": [
        {"timeUnixNano": "1893456000000000000", "attributes": said},
    ]}]}]});
    let mut all = vec![
        of("SessionStart", json!({"source": "startup"})),
        of("UserPromptSubmit", json!({"prompt": "go on"})),
        ("/statusline/claude-code", line, None),
        ("/telemetry/claude-code/v1/logs", telemetry, None),
    ];
    let acts = acts_on_them();
    for _ in 0..3 {
        let (name, more, rule) = &acts[dice.of(acts.len())];
        let mut more = more.clone();
        if more["tool_use_id"].is_string() {
            more["tool_use_id"] = json!(format!("t{}", all.len()));
        }
        all.push(("/hooks/claude-code", hook(name, &more), Some(*rule)));
    }
    all.push(of("Stop", json!({"stop_hook_active": false})));
    all.push(of("SessionEnd", json!({"reason": "other"})));
    all
}

/// The inputs of all sessions in one order.
fn all_of(dice: &mut Dice) -> Vec<One> {
    let sessions = 0..SESSIONS;
    let mut left: Vec<_> = sessions
        .map(|session| inputs(session, dice).into_iter())
        .collect();
    let mut all = Vec::new();
    while left.iter().any(|one| one.len() > 0) {
        let session = dice.of(SESSIONS);
        let Some((path, body, rule)) = left[session].next() else {
            continue;
        };
        // What telemetry and a status line tell is told once and of now, so neither is ever spooled.
        let ways = match (path, dice.of(6)) {
            ("/hooks/claude-code", 0) => vec![By::Spool(None)],
            ("/hooks/claude-code", 1) => vec![By::Spool(rule)],
            ("/hooks/claude-code", 2) => vec![By::Post, By::Spool(None)],
            ("/hooks/claude-code", 3) => vec![By::Post, By::Spool(rule)],
            _ => vec![By::Post],
        };
        let n = u32::try_from(all.len()).expect("a small number") * 1000;
        all.push(One {
            path,
            stamp: stamp_at(n + 1),
            body: body.to_string(),
            is_launched: session == LAUNCHED,
            ways,
        });
    }
    all
}

/// A daemon of a round with the disk by which it goes.
struct Day {
    started: Started,
    case: Case,
    waits: Arc<Mutex<Waits>>,
    drain: Drain,
    said: crate::daemon::diagnostics::Queue,
}

impl Day {
    /// The daemon over `home`, whose folders do as `does` says and whose keeper has room for `queue` jobs.
    fn over(home: &TestHome, does: [Option<Does>; 2], queue: NonZeroUsize) -> Self {
        let adapter = Arc::new(ClaudeCode::observing());
        let started = started_reading_queued(home, adapter, queue);
        let (tested, _) = hive_claude::versions::TESTED[0];
        let (rules, sanitizer, guards) = rules_and_vault(home);
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        // The records of the home, by which a daemon knows after a start what the one before it took.
        let now = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let (taken, lines) = Taken::open(home.folder(), now, |at| hub.knows(at));
        assert_eq!(lines, [""; 0]);
        hub.record_takes(taken);
        let (ends, lines) = Ends::open(home.folder());
        assert_eq!(lines, [""; 0]);
        hub.record_ends(ends);
        hub.launched_by(Launched::with(&id_of(LAUNCHED), tested));
        hub.ruled_by(rules, WITHIN);
        hub.guarded_by(sanitizer, guards);
        drop(hub);
        let case = Case::with(FOLDERS);
        for (folder, does) in FOLDERS.iter().zip(does) {
            case.disk.turns(folder, does);
        }
        let (waits, lines) = Waits::open(home.folder(), BOUNDS);
        assert_eq!(lines, [""; 0]);
        let waits = goes_by(&started, &case, waits);
        let (drain, said) = drain_saying(home, &started);
        Self {
            started,
            case,
            waits,
            drain,
            said,
        }
    }

    /// Lets the daemon end as one that is told to stop.
    fn ends(self) {
        drop((self.drain, self.waits));
        stop(self.started).expect("it stops");
    }

    /// Has `one` come in the way `by`.
    fn takes(&self, home: &TestHome, one: &One, by: By) {
        match by {
            By::Post => {
                let host = format!("127.0.0.1:{}", self.started.port);
                let bearer = format!("Bearer {}", self.started.token.as_str());
                let (tested, _) = hive_claude::versions::TESTED[0];
                let stamp = one.stamp.text();
                let mut headers = vec![
                    ("Host", host.as_str()),
                    ("Authorization", bearer.as_str()),
                    ("Content-Type", "application/json"),
                    (STAMP, stamp.as_str()),
                ];
                headers.extend(one.is_launched.then_some((HARNESS_VERSION, tested)));
                let mut hub = (self.started.hub.lock()).unwrap_or_else(PoisonError::into_inner);
                hub.doors().looks(one.body.as_bytes());
                let answer = hub.handle(&Request {
                    method: "POST",
                    path: one.path,
                    query: "",
                    headers: &headers,
                    body: one.body.as_bytes(),
                });
                drop(hub);
                assert!(answer.status < 300, "{answer:?}: {one:?}");
            }
            By::Spool(closed) => {
                let (tested, _) = hive_claude::versions::TESTED[0];
                let note = Note {
                    closed: closed.map(str::to_owned),
                    stated: one.is_launched.then(|| tested.to_owned()),
                    ..Note::default()
                };
                let body = one.body.as_bytes();
                let kept = spool::keep_noted(
                    home.folder(),
                    HARNESS,
                    &one.stamp,
                    &note,
                    body,
                    &spool::BOUND,
                );
                assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
                self.passes();
            }
        }
        self.case.is_at_rest();
    }

    /// Passes of the drain until the spool is empty: a hook that finds no room is left for the next one.
    fn passes(&self) {
        for _ in 0..50 {
            let passed = self.drain.pass();
            self.case.is_at_rest();
            if passed.is_ok()
                && spool::waiting(&self.started.home)
                    .expect("it lists")
                    .is_empty()
            {
                return;
            }
        }
        panic!("the spool stays: {}", self.said.taken());
    }

    /// What the log holds of each session, in its order.
    fn told(&self) -> BTreeMap<String, Vec<String>> {
        let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for event in events_of(&self.started) {
            // Of a folder and of a decision on a place nothing says for which session it was.
            let Some(of) = event["session"].as_str().or(event["run"].as_str()) else {
                continue;
            };
            all.entry(of.to_owned())
                .or_default()
                .push(event.to_string());
        }
        all.into_iter()
            .map(|(of, texts)| (of, by_place(texts)))
            .collect()
    }
}

/// What happens in a day.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// The folder of this place does so from now on.
    Turns(usize, Option<Does>),
    /// So much time goes by.
    Later(Duration),
    /// The drain passes.
    Drains,
    /// The daemon stops and starts.
    StartsAgain,
    /// The input of this place comes in this way.
    Comes(usize, By),
}

/// A day of the inputs `all`, with what the folders do as it begins.
fn day_of(all: &[One], dice: &mut Dice) -> ([Option<Does>; 2], Vec<Act>) {
    let gives_up = |kind| Some(Does::GivesUp(kind));
    let states = [
        None,
        gives_up(io::ErrorKind::TimedOut),
        gives_up(io::ErrorKind::NotFound),
    ];
    let does = [(); 2].map(|()| states[1 + dice.of(2)]);
    let (mut acts, mut seen) = (Vec::new(), Vec::new());
    for (at, one) in all.iter().enumerate() {
        for by in &one.ways {
            for _ in 0..dice.of(3) {
                match dice.of(6) {
                    0 | 1 => acts.push(Act::Turns(dice.of(2), states[dice.of(3)])),
                    2 => acts.push(Act::Later([AGAIN, 2 * AGAIN][dice.of(2)])),
                    3 => acts.push(Act::Drains),
                    4 => acts.push(Act::StartsAgain),
                    // The answer did not reach the shim, which posts it once more.
                    _ if !seen.is_empty() => {
                        acts.push(Act::Comes(seen[dice.of(seen.len())], By::Post));
                    }
                    _ => {}
                }
            }
            acts.push(Act::Comes(at, *by));
        }
        if one.path.starts_with("/hooks") {
            seen.push(at);
        }
    }
    (does, acts)
}

/// What the log holds after a day, and how many inputs waited at most. Where `does` says nothing, the folders answer all day.
fn log_of(
    name: &str,
    all: &[One],
    acts: &[Act],
    does: Option<[Option<Does>; 2]>,
    queue: NonZeroUsize,
) -> (BTreeMap<String, Vec<String>>, usize) {
    let home = TestHome::new(name).expect("a home of the test");
    let is_away = does.is_some();
    let mut does = does.unwrap_or([None; 2]);
    let begins = |does| {
        let day = Day::over(&home, does, queue);
        for folder in FOLDERS.iter().filter(|_| !is_away) {
            let folder = Reported::by_a_hook(Folder::new(*folder).expect("a folder"));
            assert_eq!(day.case.picture.look_at(&folder, WAIT), Looked::Now);
        }
        day
    };
    let mut day = begins(does);
    let mut most = 0;
    for act in acts {
        match *act {
            Act::Turns(which, now) if is_away => {
                does[which] = now;
                day.case.disk.turns(FOLDERS[which], now);
            }
            Act::Turns(..) => {}
            Act::Later(time) => day.case.passes_by(time),
            Act::Drains => day.passes(),
            Act::StartsAgain => {
                day.ends();
                day = begins(does);
            }
            Act::Comes(at, by) => day.takes(&home, &all[at], by),
        }
        day.case.is_at_rest();
        let waiting = locked(&day.waits).waiting();
        most = most.max(waiting.iter().map(|one| one.inputs).sum());
    }
    for folder in FOLDERS {
        day.case.disk.turns(folder, None);
    }
    for _ in 0..12 {
        day.case.passes_by(AGAIN);
        for _ in 0..2 {
            day.passes();
        }
    }
    let said = day.said.taken();
    assert_eq!(locked(&day.waits).waiting(), [], "{name}: {said}");
    let told = day.told();
    day.ends();
    (told, most)
}

/// Whatever the folders do meanwhile, how often the daemon starts again and what comes twice: once they answer, the log holds of
/// each session what it would hold in folders that always did, in its order, and nothing more. So it is with a session whose
/// prompts were held, whose calls were refused and whose results were written over, and with a keeper that has room for one job.
#[test]
fn sessions_that_waited_in_any_order_are_in_the_log_as_any_other() {
    let mut waited = 0;
    for seed in 1..=ROUNDS {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let all = all_of(&mut dice);
        let (does, acts) = day_of(&all, &mut dice);
        let (expected, none) = log_of("orders-ever", &all, &acts, None, QUEUE_OF_JOBS);
        assert_eq!(none, 0, "the premise");
        let queue = if seed % 3 == 0 {
            NonZeroUsize::MIN
        } else {
            QUEUE_OF_JOBS
        };
        let (told, most) = log_of("orders-away", &all, &acts, Some(does), queue);
        waited += usize::from(most > 0);
        for (session, expected) in &expected {
            let told = told.get(session).map_or(&[][..], Vec::as_slice);
            let most = told.len().max(expected.len());
            let at = (0..most).find(|at| told.get(*at) != expected.get(*at));
            let differs = at.map(|at| (at, told.get(at), expected.get(at)));
            assert_eq!(differs, None, "{seed}, the log and the measure: {acts:?}");
        }
        assert_eq!(told.len(), expected.len(), "{seed}");
    }
    assert!(waited > 0, "the premise");
}
