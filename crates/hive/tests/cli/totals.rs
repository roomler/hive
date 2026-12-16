//! A script reads the command line during a play, and the totals that it reads hold together.
//!
//! The play is each golden log, served by a live daemon of this build (block B14) at each of its
//! checkpoints in turn: the store of its home grows by the lines of the log up to the checkpoint
//! while the daemon is stopped, and the daemon starts again on it at the time of the checkpoint, in
//! the world of the log (`daemon::Serving`). At each checkpoint the script runs the binary as a
//! person's script does, in a process of its own with the home in `HIVE_HOME` and its output in
//! a pipe, and reads:
//!
//! - `hive status --json`, whose `today` is the cost of the day of the answer by tier;
//! - `hive cost --today --by tier --json` and `hive cost --today --json`;
//! - `hive cost --today --by tier`, the text.
//!
//! The totals hold where the total of `today` is that of `cost --today` by tier and with no key,
//! the rows by tier add up to their total, and the total row of the text shows the money of the
//! total of the JSON. The logs play side by side, each with its own daemon and home.

use std::path::Path;
use std::process::{Command, Stdio};

use hive::cli::out::figure;
use hive::daemon::ids::write_ids;
use hive_api::contract::cost::{CostAmounts, CostTable};
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::runner::home::Home;
use serde_json::Value;

use crate::daemon::{Serving, append, own_ids, world_of};

/// What the binary printed for `words` in the home `home`, which ended with 0.
fn printed(home: &Path, words: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(words)
        .env("HIVE_HOME", home)
        .env_remove("NO_COLOR")
        .env_remove("TERM")
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("hive {} starts: {why}", words.join(" ")));
    assert!(
        output.status.success(),
        "hive {} ended with {:?}: {}",
        words.join(" "),
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("the output is UTF-8")
}

/// What the binary printed as JSON for `words`, read as a cost table.
fn table(home: &Path, words: &[&str]) -> CostTable {
    let text = printed(home, words);
    serde_json::from_str(&text)
        .unwrap_or_else(|why| panic!("hive {} prints a cost table: {why}", words.join(" ")))
}

/// The sum of the rows of a table.
fn sum(table: &CostTable) -> CostAmounts {
    table
        .rows
        .iter()
        .try_fold(CostAmounts::default(), |sum, row| {
            sum.checked_add(&row.amounts)
        })
        .expect("the rows add up within what JSON holds")
}

/// What does not hold at a checkpoint of a log, and whether the day there has a request.
fn faults_at(log: &str, after: u32, home: &Path) -> (Vec<String>, bool) {
    let mut faults = Vec::new();
    let mut fault = |what: String| faults.push(format!("{log} after {after}: {what}"));
    let status: Value = serde_json::from_str(&printed(home, &["status", "--json"]))
        .expect("hive status --json prints JSON");
    let today: CostTable = serde_json::from_value(status["today"].clone())
        .expect("the member today of hive status is a cost table");
    let by_tier = table(home, &["cost", "--today", "--by", "tier", "--json"]);
    let whole = table(home, &["cost", "--today", "--json"]);
    if today.total != by_tier.total {
        fault(format!(
            "today of status is {:?}, and cost --today by tier {:?}",
            today.total, by_tier.total
        ));
    }
    if whole.total != by_tier.total {
        fault(format!(
            "cost --today with no key is {:?}, and by tier {:?}",
            whole.total, by_tier.total
        ));
    }
    if sum(&by_tier) != by_tier.total {
        fault(format!(
            "the rows by tier add up to {:?}, and their total is {:?}",
            sum(&by_tier),
            by_tier.total
        ));
    }
    let text = printed(home, &["cost", "--today", "--by", "tier"]);
    let total = text.lines().last().unwrap_or_default();
    let money = figure::money(&by_tier.total.cost);
    if !total.starts_with(" total ") || !total.contains(&money) {
        fault(format!(
            "the last line of the text is {total:?}, not the total {money}"
        ));
    }
    let requested = by_tier.total.requests != CostAmounts::default().requests;
    (faults, requested)
}

/// Plays one log and gives what did not hold, at how many checkpoints the script read, and at how
/// many of those the day had a request.
fn played(name: &str, folder: &Path) -> (Vec<String>, usize, usize) {
    let log = GoldenLog::read(folder)
        .unwrap_or_else(|why| panic!("the golden log {name} reads: {why:?}"));
    let home = Home::new("totals").expect("a home of the test");
    write_ids(home.folder(), &own_ids(&log)).expect("the ids of the home are written");
    let (mut faults, mut requested, mut appended, mut read) = (Vec::new(), 0, 0, 0);
    for checkpoint in &log.views.checkpoints {
        read += 1;
        let to = usize::try_from(checkpoint.after).expect("a count of lines");
        append(home.folder(), &log, appended..to);
        appended = to;
        let serving = Serving::start(
            home.folder(),
            checkpoint.at,
            world_of(name, &log, checkpoint),
        );
        let (found, asked) = faults_at(name, checkpoint.after, home.folder());
        serving.stop();
        faults.extend(found);
        requested += usize::from(asked);
    }
    (faults, read, requested)
}

#[test]
fn a_script_reads_status_and_cost_during_a_play_and_the_totals_hold() {
    let logs = crate::snapshot::logs();
    let played: Vec<(Vec<String>, usize, usize)> = std::thread::scope(|scope| {
        let plays: Vec<_> = logs
            .iter()
            .map(|(name, folder)| scope.spawn(move || played(name, folder)))
            .collect();
        plays
            .into_iter()
            .map(|play| play.join().expect("a log is played"))
            .collect()
    });
    let faults: Vec<&String> = played.iter().flat_map(|(faults, _, _)| faults).collect();
    let checkpoints: usize = played.iter().map(|(_, checkpoints, _)| checkpoints).sum();
    let requested: usize = played.iter().map(|(_, _, requested)| requested).sum();
    assert!(
        faults.is_empty(),
        "{} totals do not hold:\n{}",
        faults.len(),
        faults
            .iter()
            .map(|fault| fault.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(
        checkpoints,
        crate::snapshot::checkpoints_of_the_logs(),
        "the script reads at every checkpoint of every log of the kit and of the seed log"
    );
    assert!(
        requested * 2 > checkpoints,
        "the day has a request at most checkpoints, so the totals hold something: {requested}"
    );
}
