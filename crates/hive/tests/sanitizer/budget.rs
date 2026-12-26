//! How many calls of an ordinary session that Hive launched the daemon refuses since nobody could judge
//! them in time, with ten sessions beside it, and how many results its hook holds back for the same reason.
//!
//! The rules of the sanitizer fail closed: a call that they were not asked about in time is refused, with
//! words that ask for a new try (`hive_rules::sanitizer::rules`). So a slow daemon stops work that holds no
//! secret, and this test says how often.
//!
//! The daemon runs on its real clock and with its own bounds. Its vault guards [`GUARDED`] values. One
//! session makes [`CALLS`] calls, each with a hook before it and one after it, whose result is [`RESULT`]
//! bytes long. Each hook waits for the answer of the one before, as in a harness. [`BESIDE`] more sessions
//! do the same at the same time, each on a connection of its own and with no pause between two hooks. A
//! session that works waits seconds for its model between two calls, so these ten ask far more than ten
//! sessions of a person do.
//!
//! A call counts as not judged where the daemon says that no rule could be asked, where it answers `503`,
//! and where its answer comes after [`CLOSED_WAIT`], when the shim has refused the call by itself. Nothing in
//! the calls is a secret, so no other call may be refused.
//!
//! A result is searched for secrets before the rules are asked, so its answer takes longer the longer it is. The
//! hook waits a second for it and then gives none of it to the model. The second test counts those, over results of
//! [`SIZES`] bytes, one in [`WITH_A_VALUE`] with a value of the vault in it, and says how long each size takes.
//!
//! A machine that has less to give gives other numbers, so the test holds a share that is far above what was
//! measured, and prints what it counted. A runner that GitHub hosts gives the least, and there it holds a half.
//! There the second test takes [`RESULTS_ON_A_RUNNER`] results of each size, so that it ends within a minute, and
//! holds the half up to [`HELD_ON_A_RUNNER`] bytes. Of a longer result it prints the count alone, since such a runner,
//! which measures the coverage too, may need seconds for one while ten sessions ask beside it. What an answer holds
//! is asserted at each size and on each machine.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use hive::cli::hook::WAITED_ANSWER_WAIT;
use hive::rules::fallback::CLOSED_WAIT;

use crate::daemon::{AGAIN, Kept, Serving, launched};

/// The calls of the session that is counted.
const CALLS: usize = 300;

/// The sessions beside it.
const BESIDE: usize = 10;

/// The bytes of the result of a call.
const RESULT: usize = 8 * 1024;

/// The values that the vault guards.
const GUARDED: usize = 40;

/// The bytes of the results that the second test measures: from a short command to a long file.
const SIZES: [usize; 5] = [1 << 10, 8 << 10, 32 << 10, 128 << 10, 512 << 10];

/// The results of each size.
const RESULTS: usize = 60;

/// The same on a runner that GitHub hosts: a multiple of [`WITH_A_VALUE`], so that each size has as many with a value.
const RESULTS_ON_A_RUNNER: usize = 8;

/// The bytes of the longest result whose share is held on a runner that GitHub hosts.
const HELD_ON_A_RUNNER: usize = 32 << 10;

/// One in so many results holds a value of the vault.
const WITH_A_VALUE: usize = 4;

/// The calls and the results out of a hundred that may go unjudged, on a machine that does nothing else.
const MOST_OF_A_HUNDRED: usize = 5;

/// The same on a runner that GitHub hosts, whose work goes by that of others.
const MOST_ON_A_RUNNER: usize = 50;

/// The variable that GitHub sets on each runner of its workflows, and its value on one that it hosts.
const RUNNER: (&str, &str) = ("RUNNER_ENVIRONMENT", "github-hosted");

/// The hook `point` of the session `session` for its `n`-th call, with the keys `more`.
fn hook(session: &str, point: &str, n: usize, more: &str) -> String {
    format!(
        r#"{{"session_id":"{session}","transcript_path":"/work/{session}/session.jsonl","cwd":"/work/{session}","hook_event_name":"{point}","prompt_id":"prompt-1","permission_mode":"default","tool_name":"Bash","tool_input":{{"command":"just test hive-store"}},"tool_use_id":"{session}-{n:04}"{more}}}"#
    )
}

/// A result of `bytes` bytes, as a run of tests prints it, with `last` at its end.
fn result_of(bytes: usize, last: &str) -> String {
    let line = r"test tests::a_pear_is_counted_once_and_an_apple_twice ... ok\n";
    let text = line.repeat(bytes / line.len());
    format!(r#","tool_response":{{"stderr":"","stdout":"{text}{last}"}}"#)
}

/// The `n`-th value that the vault guards.
fn value(n: usize) -> String {
    format!("planted-value-of-the-budget-{n:04}")
}

/// The number at `percent` of `times`, in milliseconds.
fn rank(times: &mut [Duration], percent: usize) -> f64 {
    times.sort_unstable();
    let at = (times.len() * percent).div_ceil(100).saturating_sub(1);
    times[at].as_secs_f64() * 1_000.0
}

/// Whether GitHub hosts this machine.
fn is_hosted() -> bool {
    std::env::var(RUNNER.0).is_ok_and(|runner| runner == RUNNER.1)
}

/// How many of a hundred may go unjudged on this machine.
fn most_of_a_hundred() -> usize {
    if is_hosted() {
        MOST_ON_A_RUNNER
    } else {
        MOST_OF_A_HUNDRED
    }
}

/// The results of each size that the second test takes on this machine, and the bytes of the longest one whose
/// share it holds.
fn results_and_held() -> (usize, usize) {
    if is_hosted() {
        (RESULTS_ON_A_RUNNER, HELD_ON_A_RUNNER)
    } else {
        (RESULTS, usize::MAX)
    }
}

/// What became of the calls of a session.
#[derive(Default, Debug)]
struct Counted {
    /// The calls.
    calls: usize,
    /// Those that the daemon refused since no rule could be asked.
    refused: usize,
    /// Those that it had no time for (`503`).
    turned_away: usize,
    /// Those that were answered after the shim had refused them.
    late: usize,
    /// The times of the answers to the hooks before a call.
    times: Vec<Duration>,
}

impl Counted {
    /// Makes the `n`-th call of `session`, and reads its result back.
    fn call(&mut self, kept: &mut Kept, session: &str, n: usize, result: &str) {
        let answer = kept.post(&hook(session, "PreToolUse", n, ""));
        let (status, body) = (answer.status, &answer.body);
        assert!(status == 200 || status == 503, "{status}: {body}");
        self.calls += 1;
        self.times.push(answer.took);
        if status == 503 {
            self.turned_away += 1;
        } else if body.contains(r#""permissionDecision":"deny""#) {
            assert!(body.contains("could not ask the rule"), "{body}");
            self.refused += 1;
        } else if answer.took > CLOSED_WAIT {
            self.late += 1;
        }
        kept.post(&hook(session, "PostToolUse", n, result));
    }

    /// The calls that nobody judged in time.
    fn unjudged(&self) -> usize {
        self.refused + self.turned_away + self.late
    }

    /// The numbers, for a person.
    fn said(mut self) -> String {
        let unjudged = self.unjudged();
        let mut rank = |percent| rank(&mut self.times, percent);
        format!(
            "{} of {} calls were not judged in time ({} refused by the daemon, {} turned away, {} late); the answers: 50th percentile {:.1} ms, 99th {:.1} ms, largest {:.1} ms",
            unjudged,
            self.calls,
            self.refused,
            self.turned_away,
            self.late,
            rank(50),
            rank(99),
            rank(100),
        )
    }
}

/// Holds that the rules are asked about `session`: a call that would show a file of secrets is refused by the
/// rule for it. Of a session that is not asked about, the count would say nothing.
fn is_asked(kept: &mut Kept, session: &str) {
    let call = hook(session, "PreToolUse", CALLS, "").replace("just test hive-store", "cat .env");
    let refused = (0..AGAIN).any(|_| {
        let answer = kept.post(&call).body;
        answer.contains(r#""permissionDecision":"deny""#) && answer.contains("holds secrets")
    });
    assert!(refused, "nobody judges the calls of {session}");
}

/// Plays `one` with a session of its own into a daemon of its own, with `beside` sessions at the same time that
/// make calls, and gives what it gives and how many calls the others made.
fn played<T>(beside: usize, one: impl FnOnce(&mut Kept, &str) -> T) -> (T, usize) {
    let values = (0..GUARDED).map(|n| value(n).into_bytes());
    let daemon = Serving::start("sanitizer-budget", values.collect());
    let result = result_of(RESULT, "");
    let is_over = AtomicBool::new(false);
    let counted = thread::scope(|scope| {
        let others: Vec<_> = (0..beside)
            .map(|n| {
                let (mut kept, result, is_over) = (daemon.kept(), &result, &is_over);
                scope.spawn(move || {
                    let mut counted = Counted::default();
                    let session = launched(n + 1);
                    while !is_over.load(Ordering::Relaxed) {
                        let at = counted.calls;
                        counted.call(&mut kept, &session, at, result);
                    }
                    counted.calls
                })
            })
            .collect();
        let mut kept = daemon.kept();
        let counted = one(&mut kept, &launched(0));
        is_asked(&mut kept, &launched(0));
        is_over.store(true, Ordering::Relaxed);
        let others = (others.into_iter())
            .map(|other| other.join().expect("a session beside ends"))
            .sum();
        (counted, others)
    });
    daemon.stop();
    counted
}

/// Few calls of an ordinary session go unjudged, alone and with ten sessions beside it (the module doc).
#[test]
fn few_calls_of_a_launched_session_go_unjudged_with_ten_sessions_beside_it() {
    for beside in [0, BESIDE] {
        let result = result_of(RESULT, "");
        let (counted, others) = played(beside, |kept, session| {
            let mut counted = Counted::default();
            for n in 0..CALLS {
                counted.call(kept, session, n, &result);
            }
            counted
        });
        let unjudged = counted.unjudged();
        let said = counted.said();
        let numbers = format!("{beside} sessions beside it, which made {others} calls: {said}");
        println!("{numbers}");
        assert!(unjudged * 100 <= CALLS * most_of_a_hundred(), "{numbers}");
    }
}

/// Few results of an ordinary session come later than its hook waits for them, whatever their size: with ten
/// sessions beside it as well. One that comes in time goes on as it came, or with the value masked (the module doc).
#[test]
fn few_results_of_a_launched_session_are_held_back_with_ten_sessions_beside_it() {
    let (results, held) = results_and_held();
    for beside in [0, BESIDE] {
        let (mut sizes, _) = played(beside, |kept, session| {
            let mut sizes = SIZES.map(|bytes| (bytes, 0_usize, Vec::new()));
            for n in 0..results * SIZES.len() {
                let (bytes, held_back, times) = &mut sizes[n % SIZES.len()];
                let last = (n % WITH_A_VALUE == 0).then(|| value(n % GUARDED));
                let result = result_of(*bytes, last.as_deref().unwrap_or_default());
                kept.post(&hook(session, "PreToolUse", CALLS + 1 + n, ""));
                let answer = kept.post(&hook(session, "PostToolUse", CALLS + 1 + n, &result));
                times.push(answer.took);
                let body = &answer.body;
                match answer.status {
                    200 => assert_eq!(body.contains("updatedToolOutput"), last.is_some(), "{n}"),
                    status => assert_eq!(status, 503, "{body}"),
                }
                assert!(last.is_none_or(|value| !body.contains(&value)), "{n}");
                *held_back += usize::from(answer.status == 503 || answer.took > WAITED_ANSWER_WAIT);
            }
            sizes
        });
        for (bytes, held_back, times) in &mut sizes {
            let mut rank = |percent| rank(times, percent);
            let numbers = format!(
                "{beside} sessions beside it: {held_back} of {results} results of {bytes} bytes were held back; the answers: 50th percentile {:.1} ms, 99th {:.1} ms, largest {:.1} ms",
                rank(50),
                rank(99),
                rank(100),
            );
            println!("{numbers}");
            let is_few = *held_back * 100 <= results * most_of_a_hundred();
            assert!(is_few || *bytes > held, "{numbers}");
        }
    }
}
