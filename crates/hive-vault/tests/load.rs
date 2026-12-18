//! The budget of the matcher, in B23's lane of budgets (a test target named `load`): a megabyte of
//! text with a hundred planted values in every form, read in one pass. It prints the measures of
//! the budget `vault.matcher` through the kit (`hive_testkit::nightly::budget`), the times of a
//! pass `pass.p50`, `pass.p90`, `pass.p99` and `pass.largest`, each a line `hive-budget` that the
//! night reads, and a line for a person beside them. It holds the bound of ten milliseconds in a
//! build for release alone, where the night runs it.
//!
//! # What holds on every machine
//!
//! Every planted occurrence is found as its span under its handle, a form of base64 with 3
//! characters on each side, the most that the groups of its value reach beyond a form at any
//! offset, and nothing else is. That holds in every build and on every runner.
//!
//! # The bound
//!
//! The time is real time, measured with the one reader of the real clock that the test kit gives
//! the tests of other crates (`hive_testkit::runner::process::Deadline`): a span is what is left of
//! a deadline set at its start. The test never waits for it. The matcher reads the text [`PASSES`]
//! times, and the measure is the median of the passes, so that one pass that the machine held up
//! does not decide it.
//!
//! The bound holds in a build for release alone: a debug build of the matcher, of `sha2` with it,
//! is many times slower, and says nothing of the budget. Every change builds and runs the test in
//! debug, which holds what holds on every machine and prints the time. A runner hosted by GitHub is
//! no node, and the time of one pass there waits on whatever else the runner does, so the test
//! holds no bound there and prints the time, as the load test of the daemon does: the nightly lane
//! of budgets (B23) holds it there against the times of the nights before, and a person's machine,
//! a node and every runner that a person hosts hold the bound as it is. The test knows such a
//! runner by the variable `RUNNER_ENVIRONMENT`, which GitHub sets to `github-hosted` on a runner
//! that it hosts.

use std::time::Duration;

use hive_core::handle::Handle;
use hive_testkit::nightly::budget::Spread;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::{Form, Known, MatchKey, Matcher, forms};

/// The size of the text: a megabyte.
const TEXT: usize = 1 << 20;

/// The planted values.
const VALUES: usize = 100;

/// How many times the matcher reads the text.
const PASSES: usize = 7;

/// The bound of the median pass, held in a build for release off a runner hosted by GitHub.
const BOUND: Duration = Duration::from_millis(10);

/// The longest pass the test measures: a pass past it reads as it.
const LONGEST: Duration = Duration::from_secs(600);

/// The variable that GitHub sets on each runner of its workflows, which says who hosts the runner.
const RUNNER_ENVIRONMENT: &str = "RUNNER_ENVIRONMENT";

/// The value of [`RUNNER_ENVIRONMENT`] on a runner that GitHub hosts.
const GITHUB_HOSTED: &str = "github-hosted";

/// What the test does with the bound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bound {
    /// It holds the bound, and prints the time.
    Held,
    /// It prints the time alone: a debug build, or a runner hosted by GitHub.
    Printed,
}

impl Bound {
    /// The bound in a build for release or not, under the value of [`RUNNER_ENVIRONMENT`],
    /// `runner`, where the variable is set.
    fn on(release: bool, runner: Option<&str>) -> Self {
        if release && runner != Some(GITHUB_HOSTED) {
            Self::Held
        } else {
            Self::Printed
        }
    }
}

/// A generator of invented bytes, the same on every machine: xorshift of 64 bits.
struct Invented(u64);

impl Invented {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below `below`.
    fn below(&mut self, below: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(below).unwrap()).unwrap()
    }

    /// One of `bytes`.
    fn of(&mut self, bytes: &[u8]) -> u8 {
        bytes[self.below(bytes.len())]
    }
}

/// The bytes that a planted value is made of: letters and digits, with a space, symbols and bytes
/// past ASCII, so that its forms of URL-encoding and of base64 differ by case, by `+` and by
/// alphabet.
const VALUE_BYTES: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 /+=?&\xab\xcd\xef\xff";

/// The bytes of the text around the values: words of letters and spaces, as a tool result is.
const FILLER_BYTES: &[u8] = b"abcdefghijklmnopqrstuvwxyz      .,\n";

/// A hundred invented values with their handles, each 16 to 48 bytes long.
fn values(invented: &mut Invented) -> Vec<(Handle, Vec<u8>)> {
    (0..VALUES)
        .map(|n| {
            let handle = Handle::try_from(format!("vault:load/value-{n:03}")).unwrap();
            let len = 16 + invented.below(33);
            let mut value: Vec<u8> = (0..len).map(|_| invented.of(VALUE_BYTES)).collect();
            // Each value holds a space and a byte past ASCII at least once.
            value[3] = b' ';
            value[len - 4] = 0xff;
            (handle, value)
        })
        .collect()
}

/// A megabyte of filler with every value planted in every form, and the span of each: where it was
/// planted, and for a form of base64 the characters on each side that the groups of its value reach
/// at any offset.
fn text(
    values: &[(Handle, Vec<u8>)],
    invented: &mut Invented,
) -> (Vec<u8>, Vec<(usize, usize, Handle)>) {
    let planted: Vec<(&Handle, &[u8], Vec<u8>)> = values
        .iter()
        .flat_map(|(handle, value)| {
            forms::of(value)
                .into_iter()
                .map(move |(_, bytes)| (handle, value.as_slice(), bytes.to_vec()))
        })
        .collect();
    let planted_bytes: usize = planted.iter().map(|(_, _, bytes)| bytes.len()).sum();
    let gap = (TEXT - planted_bytes) / (planted.len() + 1);
    let mut text = Vec::with_capacity(TEXT);
    let mut spans = Vec::with_capacity(planted.len());
    for (handle, value, bytes) in planted {
        text.extend((0..gap).map(|_| invented.of(FILLER_BYTES)));
        // Each form of the value that is these bytes is found, and each takes what it reaches.
        let (before, after) = Form::ALL
            .into_iter()
            .filter(|form| *form.encode(value) == bytes[..])
            .map(|form| beside(form, value.len()))
            .fold((0, 0), |(before, after), (more_before, more_after)| {
                (before.max(more_before), after.max(more_after))
            });
        spans.push((
            text.len() - before,
            text.len() + bytes.len() + after,
            handle.clone(),
        ));
        text.extend_from_slice(&bytes);
    }
    text.extend((text.len()..TEXT).map(|_| invented.of(FILLER_BYTES)));
    spans.sort();
    (text, spans)
}

/// How many characters the span of a form of a value of `value` bytes takes before the form and
/// after it: for a form of base64 at any offset, the most that the groups of four characters of the
/// value reach beyond its form at any of the three offsets. At `offset` bytes into a group of three,
/// the form starts at the first character after the value's first `8 * offset` bits and ends with
/// the last character that holds bits of the value alone, and the groups end with the group of
/// three bytes that holds its last byte.
fn beside(form: Form, value: usize) -> (usize, usize) {
    match form {
        Form::Base64 { .. } => (0..3)
            .map(|offset: usize| {
                let before = (offset * 8).div_ceil(6);
                let len = (offset + value) * 8 / 6 - before;
                let groups = (offset + value).div_ceil(3) * 4;
                (before, groups - before - len)
            })
            .fold((0, 0), |(before, after), (more_before, more_after)| {
                (before.max(more_before), after.max(more_after))
            }),
        Form::Plain | Form::Url { .. } | Form::Hex { .. } => (0, 0),
    }
}

/// One pass of the matcher over `text`, and its time.
fn pass(matcher: &Matcher, text: &[u8]) -> (Vec<(usize, usize, Handle)>, Duration) {
    let deadline = Deadline::after(LONGEST);
    let spans = matcher.find(text);
    let took = LONGEST.saturating_sub(deadline.left());
    let found = spans
        .into_iter()
        .map(|span| (span.start, span.end, span.handle))
        .collect();
    (found, took)
}

/// Every planted value in every form in a megabyte, found in one pass, under ten milliseconds in a
/// build for release off a runner hosted by GitHub.
#[test]
fn the_matcher_reads_a_megabyte_in_under_ten_milliseconds() {
    let bound = Bound::on(
        !cfg!(debug_assertions),
        std::env::var(RUNNER_ENVIRONMENT).ok().as_deref(),
    );
    let mut invented = Invented(0x9e37_79b9_7f4a_7c15);
    let key = MatchKey::from_bytes(*b"an invented key of the load test");
    let values = values(&mut invented);
    let mut known = Known::default();
    for (handle, value) in &values {
        known.put(handle, Known::prints_of(&key, handle, value).unwrap());
    }
    let matcher = Matcher::of(key, known);
    let (text, planted) = text(&values, &mut invented);
    assert_eq!(text.len(), TEXT);
    let mut times = Vec::with_capacity(PASSES);
    for _ in 0..PASSES {
        let (found, took) = pass(&matcher, &text);
        assert_eq!(
            found.len(),
            planted.len(),
            "every planted occurrence is found, and nothing else"
        );
        assert_eq!(
            found, planted,
            "the spans are those of the occurrences planted"
        );
        times.push(took);
    }
    let spread = Spread::of(times.clone());
    for measure in spread.measures("vault.matcher", "pass") {
        measure.print();
    }
    times.sort();
    let median = times[PASSES / 2];
    assert_eq!(
        spread.median, median,
        "the median of an odd count is its middle"
    );
    println!(
        "the matcher: {:.3} ms at the median of {PASSES} passes over {TEXT} bytes with {} occurrences of {VALUES} values; fastest {:.3} ms, slowest {:.3} ms; bound {} ms, {bound:?}",
        median.as_secs_f64() * 1e3,
        planted.len(),
        times[0].as_secs_f64() * 1e3,
        times[PASSES - 1].as_secs_f64() * 1e3,
        BOUND.as_millis(),
    );
    if bound == Bound::Held {
        assert!(
            median < BOUND,
            "the matcher read a megabyte in {median:?} at the median of {PASSES} passes, past its bound of {BOUND:?}"
        );
    }
}

/// The bound is held in a build for release, but on a runner hosted by GitHub, and never in a
/// debug build.
#[test]
fn the_bound_is_held_in_release_but_on_a_runner_hosted_by_github() {
    for (release, runner, bound) in [
        (true, None, Bound::Held),
        (true, Some("self-hosted"), Bound::Held),
        (true, Some(""), Bound::Held),
        (true, Some("GitHub-hosted"), Bound::Held),
        (true, Some("github-hosted"), Bound::Printed),
        (false, None, Bound::Printed),
        (false, Some("self-hosted"), Bound::Printed),
        (false, Some("github-hosted"), Bound::Printed),
    ] {
        assert_eq!(
            Bound::on(release, runner),
            bound,
            "the bound in release {release} under {RUNNER_ENVIRONMENT} {runner:?}"
        );
    }
}
