//! The check across the landscape, with a carrier written here that answers each step at once,
//! as a node that passes would, and answers busy past one command at a time on a node.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::json;

use crate::nodes::carrier::{Carrier, Device, Failure, Ran, Target};
use crate::nodes::cells::{self, By, Cell, DAILY_ONE, Kind, NOBODY_ONE};
use crate::nodes::check::{
    self, Asked, NodeResult, Outcome, SAME_DEVICE, exit_code, next_folder, run, write,
};
use crate::nodes::cli;
use crate::nodes::landscape::Landscape;
use crate::nodes::publish::Names;
use crate::nodes::release::{Release, TARGETS, archive_name};
use crate::nodes::report::ReportRead;
use crate::nodes::shell::Shell;
use crate::nodes::table::{last_line, not_green, row_names, table};
use crate::runner::home::Home;

/// A landscape of invented names: a locked-down laptop of Windows with its WSL, two servers of
/// Linux with the same tags, and a Mac.
const LANDSCAPE: &str = r#"
[carrier]
kind = "roomler"
program = "roomler"

[[node]]
name = "lattice-3"
kind = "execution"
tags = ["hive-test", "system:windows", "arch:x86_64", "session:desktop", "network:proxy", "managed:yes", "use:daily"]

[[node]]
name = "lattice-3-wsl"
kind = "execution"
tags = ["hive-test", "system:wsl", "arch:x86_64", "session:none", "network:proxy", "managed:yes", "use:daily"]
through = "lattice-3"
distribution = "Ubuntu"

[[node]]
name = "quillon-7"
kind = "execution"
tags = ["hive-test", "system:linux", "arch:x86_64", "session:desktop", "network:open", "managed:no", "use:daily"]

[[node]]
name = "quillon-8"
kind = "execution"
tags = ["hive-test", "system:linux", "arch:x86_64", "session:desktop", "network:open", "managed:no", "use:daily"]

[[node]]
name = "mesa-9"
kind = "execution"
tags = ["hive-test", "system:macos", "arch:aarch64", "session:desktop", "network:open", "managed:no", "use:daily"]
"#;

/// The node that [`LANDSCAPE`] lacks for every cell of phase 1 to be green: a desktop of Windows that
/// is not managed.
const DESKTOP: &str = r#"
[[node]]
name = "harrow-5"
kind = "execution"
tags = ["hive-test", "system:windows", "arch:x86_64", "session:desktop", "network:open", "managed:no", "use:daily"]
"#;

/// The sum of every archive of the release of the tests.
const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// How many times a probe of the side-by-side test yields, once another command is in flight with
/// it, to give a third room to come in: [`Stand::enter`].
const ROOM: u32 = 100_000;

/// The bound of the wait of a probe of the side-by-side test for another command beside it:
/// [`Stand::enter`]. A run that is not side by side fails the test in it, and does not hang it.
const TOGETHER: Duration = Duration::from_secs(60);

/// One command as the carrier got it: the name it was sent to, whether through WSL, its step and
/// the whole line.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Got {
    name: String,
    wsl: bool,
    step: &'static str,
    command: String,
}

/// The commands in flight: how many now, the most at once, how many times a command came in to
/// find another in flight, and how many probes came in.
#[derive(Default)]
struct Flight {
    now: usize,
    most: usize,
    met: u64,
    probes: usize,
}

/// The carrier of these tests.
struct Stand {
    devices: Vec<Device>,
    /// The step that fails, with a code of 1, on the node of this name.
    fails: Option<(&'static str, &'static str)>,
    /// The step that ends with a code of 1 on the node of this name, whatever it prints.
    ends_with_1: Option<(&'static str, &'static str)>,
    /// The code that the fetch ends with on the node of this name.
    fetch_code: Option<(&'static str, i32)>,
    /// What a step prints on the node of a name, in place of what a node that passes prints.
    said: Vec<(&'static str, &'static str, String)>,
    /// Where set, the probes of the run: each probe waits until another command is in flight
    /// with it, or until every probe of the run came in, so that nodes that may run side by side
    /// do. A condition, bounded by [`TOGETHER`], whose failure names what did not come. Then it
    /// gives a third command [`ROOM`].
    together: Option<usize>,
    on: Mutex<HashMap<String, u32>>,
    flight: Mutex<Flight>,
    turn: Condvar,
    journal: Mutex<Vec<Got>>,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stand {
    fn new(fails: Option<(&'static str, &'static str)>) -> Self {
        Stand::of(&landscape(), fails)
    }

    fn of(landscape: &Landscape, fails: Option<(&'static str, &'static str)>) -> Self {
        let mut devices: Vec<Device> = landscape
            .nodes
            .iter()
            .filter(|node| node.through.is_none())
            .map(|node| device(&node.name, false))
            .collect();
        devices.push(device("home-z", true));
        Stand {
            devices,
            fails,
            ends_with_1: None,
            fetch_code: None,
            said: Vec::new(),
            together: None,
            on: Mutex::new(HashMap::new()),
            flight: Mutex::new(Flight::default()),
            turn: Condvar::new(),
            journal: Mutex::new(Vec::new()),
        }
    }

    fn journal(&self) -> Vec<Got> {
        held(&self.journal).clone()
    }

    /// The commands sent to the node of `name`, directly or through WSL, in their order.
    fn sent_to(&self, name: &str) -> Vec<Got> {
        self.journal()
            .into_iter()
            .filter(|got| got.name == name)
            .collect()
    }

    /// A command comes in, and a probe waits as [`Stand::together`] says.
    fn enter(&self, probe: bool) {
        let mut flight = held(&self.flight);
        let met = flight.met;
        flight.now += 1;
        flight.most = flight.most.max(flight.now);
        if flight.now >= 2 {
            flight.met += 1;
        }
        flight.probes += usize::from(probe);
        self.turn.notify_all();
        if let Some(probes) = self.together.filter(|_| probe) {
            let (flight, waited) = self
                .turn
                .wait_timeout_while(flight, TOGETHER, |flight| {
                    flight.met == met && flight.probes < probes
                })
                .unwrap_or_else(PoisonError::into_inner);
            drop(flight);
            assert!(
                !waited.timed_out(),
                "no other command came in beside a probe, and not every probe of the run came in, within {} s: the run is not side by side",
                TOGETHER.as_secs()
            );
            // Then the probe gives a third command room to come in beside it, which only a cap
            // that does not hold lets in. A run that holds the cap passes without it: it is no
            // wait for the test to pass, only room for a broken cap to show.
            for _ in 0..ROOM {
                if held(&self.flight).now > 2 {
                    break;
                }
                std::thread::yield_now();
            }
        }
    }

    fn leave(&self) {
        held(&self.flight).now -= 1;
    }
}

fn device(name: &str, this: bool) -> Device {
    Device {
        id: format!("id-{name}"),
        name: name.to_owned(),
        aliases: Vec::new(),
        os: "linux".to_owned(),
        online: true,
        tags: vec!["hive-test".to_owned()],
        this,
    }
}

/// The step of a line, by what only that step's line holds.
fn step_of(command: &str) -> &'static str {
    if command.contains("free_mb") {
        "probe"
    } else if command.contains("--json") {
        "selftest"
    } else if command.contains("sha256=") {
        "sum"
    } else if command.contains("Invoke-WebRequest") || command.contains("curl -fsSL") {
        "fetch"
    } else if command.contains("tar") {
        "unpack"
    } else {
        "clean"
    }
}

/// A report of the selftest of every check of a daily node, in which each passed, or all but
/// `hooks` where `failed`.
fn report(failed: bool) -> String {
    let outcome = |check: &str| {
        if failed && check == "hooks" {
            "failed"
        } else {
            "passed"
        }
    };
    let checks: Vec<_> = DAILY_ONE
        .iter()
        .map(|check| json!({ "check": check, "outcome": outcome(check), "took_ms": 5, "said": null }))
        .collect();
    json!({
        "selftest": 1, "version": "0.0.9", "identity": "user",
        "outcome": if failed { "failed" } else { "passed" },
        "checks": checks,
        "hooks": { "p99_ms": 141, "share_p99_ms": 41, "budget_ms": 50 }, "left": [],
    })
    .to_string()
}

impl Carrier for Stand {
    fn devices(&self) -> Result<Vec<Device>, Failure> {
        Ok(self.devices.clone())
    }

    fn run(&self, target: &Target<'_>, command: &str, _limit: Duration) -> Result<Ran, Failure> {
        let wsl = command.starts_with("wsl.exe");
        let got = Got {
            name: target.name.to_owned(),
            wsl,
            step: step_of(command),
            command: command.to_owned(),
        };
        {
            let mut on = self.on.lock().expect("the commands in flight");
            let count = on.entry(target.name.to_ascii_lowercase()).or_insert(0);
            if *count >= 1 {
                self.journal.lock().expect("the journal").push(Got {
                    step: "busy",
                    ..got
                });
                return Err(Failure::Busy);
            }
            *count += 1;
        }
        self.enter(got.step == "probe");
        let fails = self
            .fails
            .is_some_and(|(name, step)| name == target.name && !wsl && step == got.step);
        let ends_with_1 = self
            .ends_with_1
            .is_some_and(|(name, step)| name == target.name && !wsl && step == got.step);
        let said = self
            .said
            .iter()
            .find(|(name, step, _)| *name == target.name && !wsl && *step == got.step);
        let output = match got.step {
            _ if said.is_some() => said.map(|(_, _, text)| text.clone()).unwrap_or_default(),
            "probe" if target.shell == Shell::PowerShell && !wsl => {
                "system=windows\r\narch=AMD64\r\nwindows_identity=user\r\nfree_mb=900\r\n"
                    .to_owned()
            }
            "probe" if target.name == "mesa-9" => {
                "system=darwin\narch=arm64\nuid=501\nfree_mb=900\n".to_owned()
            }
            "probe" => "system=linux\narch=x86_64\nuid=1000\nfree_mb=900\n".to_owned(),
            // A sum that fails is one that something on the path rewrote: the step itself ran.
            "sum" if fails => format!("sha256={}\n", SUM.replace('0', "f")),
            "sum" => format!("sha256={SUM}\n"),
            "selftest" => report(fails),
            _ => String::new(),
        };
        let got_step = got.step;
        self.journal.lock().expect("the journal").push(got);
        self.leave();
        *self
            .on
            .lock()
            .expect("the commands in flight")
            .entry(target.name.to_ascii_lowercase())
            .or_insert(1) -= 1;
        Ok(Ran {
            code: match self.fetch_code {
                Some((name, code)) if name == target.name && got_step == "fetch" => code,
                _ => i32::from((fails && got_step != "sum") || ends_with_1),
            },
            output,
            errors: String::new(),
            truncated: false,
            took_ms: 1,
        })
    }

    fn limit(&self) -> Duration {
        Duration::from_secs(300)
    }
}

fn landscape() -> Landscape {
    Landscape::parse(LANDSCAPE).expect("the landscape of the tests reads")
}

fn release() -> Release {
    let sums: String = TARGETS
        .iter()
        .map(|target| format!("{SUM}  {}\n", archive_name("0.0.9", target)))
        .collect();
    Release::of("http://127.0.0.1:9/", &sums).expect("the release of the tests reads")
}

fn asked(side_by_side: usize) -> Asked {
    Asked {
        landscape: landscape(),
        release: release(),
        cells: cells::of_phase(1).collect(),
        nodes: None,
        side_by_side,
        run: "1".to_owned(),
    }
}

/// Phase 1 asked of a landscape whose nodes make every cell of it green, where each passes.
fn asked_of_whole() -> Asked {
    Asked {
        landscape: Landscape::parse(&format!("{LANDSCAPE}{DESKTOP}")).expect("it reads"),
        ..asked(8)
    }
}

fn no_pause(_: Duration) {}

/// The steps of a result, by their names, one space apart.
fn steps(result: &NodeResult) -> String {
    let names: Vec<&str> = result.steps.iter().map(|step| step.step).collect();
    names.join(" ")
}

/// Holds that every node passed.
fn all_passed(results: &[NodeResult]) {
    for result in results {
        assert_eq!(result.outcome, Outcome::Passed, "{}", result.node.name);
    }
}

#[test]
fn nodes_check_runs_side_by_side_and_one_command_at_a_time_per_node() {
    // Each probe waits for another command in flight, so the first two lanes surely run side by
    // side, and then gives a third room, which a cap that does not hold lets in.
    let mut stand = Stand::new(None);
    stand.together = Some(5);
    let results = run(&stand, &asked(2), &no_pause).expect("the check runs");
    all_passed(&results);
    let journal = stand.journal();
    assert!(journal.iter().all(|got| got.step != "busy"), "{journal:?}");
    assert_eq!(held(&stand.flight).most, 2, "two nodes side by side");
    for result in &results {
        let all = "probe clean-before fetch sum unpack selftest clean-after";
        assert_eq!(steps(result), all, "{}", result.node.name);
        assert!(result.report.is_some(), "{}", result.node.name);
    }
}

#[test]
fn a_wsl_node_runs_after_its_windows_node() {
    // The node of WSL first in the order asked as well: it still runs after its node of Windows.
    for order in [
        None,
        Some(vec!["lattice-3-wsl".to_owned(), "lattice-3".to_owned()]),
    ] {
        let stand = Stand::new(None);
        let mut asked = asked(8);
        asked.nodes = order.clone();
        let results = run(&stand, &asked, &no_pause).expect("the check runs");
        all_passed(&results);
        let journal = stand.journal();
        assert!(journal.iter().all(|got| got.step != "busy"), "{journal:?}");
        let of_lattice: Vec<&Got> = journal
            .iter()
            .filter(|got| got.name == "lattice-3")
            .collect();
        assert_eq!(of_lattice.len(), 14, "{order:?}: {of_lattice:?}");
        assert!(
            of_lattice[..7].iter().all(|got| !got.wsl) && of_lattice[7..].iter().all(|got| got.wsl),
            "{order:?}: {of_lattice:?}"
        );
    }
}

#[test]
fn a_step_that_fails_stops_the_node_and_its_stage_is_cleaned() {
    let stand = Stand::new(Some(("quillon-7", "unpack")));
    let asked = asked(8);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let failed = &results[2];
    assert_eq!(
        failed.outcome,
        Outcome::Failed {
            step: "unpack",
            why: "code 1".to_owned()
        }
    );
    let cleaned = "probe clean-before fetch sum unpack clean-after";
    assert_eq!(steps(failed), cleaned);
    assert_eq!(exit_code(&results, &asked.cells), 1);

    let stand = Stand::new(Some(("quillon-8", "probe")));
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert_eq!(steps(&results[3]), "probe", "no fetch, so no clean");

    let stand = Stand::new(Some(("mesa-9", "sum")));
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert!(
        matches!(&results[4].outcome, Outcome::Failed { step: "sum", why } if why.contains("rewrote")),
        "{:?}",
        results[4].outcome
    );
}

#[test]
fn a_node_of_no_kind_asked_runs_nothing() {
    let stand = Stand::new(None);
    let mut asked = asked(8);
    asked.cells = vec![cells::cell(Kind::LockedDown, 1).expect("the cell")];
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let not_asked: Vec<&str> = results
        .iter()
        .filter(|result| result.outcome == Outcome::NotAsked)
        .map(|result| result.node.name.as_str())
        .collect();
    assert_eq!(
        not_asked,
        ["lattice-3-wsl", "quillon-7", "quillon-8", "mesa-9"]
    );
    let journal = stand.journal();
    assert!(
        journal
            .iter()
            .all(|got| got.name == "lattice-3" && !got.wsl),
        "{journal:?}"
    );
    assert_eq!(exit_code(&results, &asked.cells), 0);
}

#[test]
fn the_results_are_written_under_the_home_and_the_table_only_once_it_passed() {
    let home = Home::new("nodes-check-write").expect("a home");
    let stand = Stand::new(None);
    let asked = asked(8);
    let mut results = run(&stand, &asked, &no_pause).expect("the check runs");
    let (first, run) = next_folder(home.folder()).expect("a folder");
    assert_eq!(run, "1");
    assert_eq!(first, home.folder().join(check::FOLDER).join("1"));
    let findings = write(
        &first,
        &results,
        &asked.cells,
        &Names(vec!["quillon-7".to_owned()]),
    )
    .expect("the results are written");
    assert_eq!(findings, Vec::new());
    let whole = std::fs::read_to_string(first.join("results.json")).expect("the results");
    assert!(
        whole.contains("quillon-7"),
        "the results at home name the nodes"
    );
    let text = std::fs::read_to_string(first.join(check::TABLE)).expect("the table");
    assert_eq!(text, table(&results, &asked.cells));

    results[2].outcome = Outcome::Refused("quillon-7 said no".to_owned());
    let (second, run) = next_folder(home.folder()).expect("a second folder");
    assert_eq!(run, "2");
    let findings = write(
        &second,
        &results,
        &asked.cells,
        &Names(vec!["quillon-7".to_owned()]),
    )
    .expect("the results are written");
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert!(second.join("results.json").is_file());
    assert!(
        !second.join(check::TABLE).exists(),
        "no table where a name is in it"
    );
}

#[test]
fn the_table_names_each_node_by_its_tags_and_numbers_twins() {
    let stand = Stand::new(None);
    let asked = asked(8);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let linux = "linux x86_64 desktop open unmanaged daily";
    assert_eq!(
        row_names(&results),
        [
            "windows x86_64 desktop proxy managed daily".to_owned(),
            "wsl x86_64 no-session proxy managed daily".to_owned(),
            format!("{linux} (1)"),
            format!("{linux} (2)"),
            "macos aarch64 desktop open unmanaged daily".to_owned(),
        ]
    );
    let text = table(&results, &asked.cells);
    for node in &asked.landscape.nodes {
        assert!(!text.contains(&node.name), "{text}");
    }
    assert!(
        text.contains(&format!("| {linux} (2) | passed |  | 41 of 50 ms |")),
        "{text}"
    );
}

#[test]
fn an_untested_cell_says_untested() {
    let stand = Stand::new(Some(("lattice-3", "selftest")));
    let mut asked = asked(8);
    asked.nodes = Some(vec!["Quillon-7".to_owned(), "lattice-3".to_owned()]);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let text = table(&results, &asked.cells);
    let row = |kind: Kind| row_of(&text, kind);
    // The columns: windows, macos, linux, wsl.
    assert!(
        row(Kind::Unmanaged).ends_with("| untested | untested | green | untested |"),
        "{text}"
    );
    assert!(
        row(Kind::LockedDown).ends_with("| failed | untested | untested | untested |"),
        "{text}"
    );
    assert!(text.contains("| failed | selftest: hooks |"), "{text}");
    let missing = Asked {
        nodes: Some(vec!["nobody-1".to_owned()]),
        ..asked
    };
    assert_eq!(
        run(&stand, &missing, &no_pause).map(|_| ()),
        Err("the landscape has no node of a name asked".to_owned())
    );
}

#[test]
fn the_exit_code_says_whether_every_node_passed() {
    let asked = asked_of_whole();
    let stand = Stand::of(&asked.landscape, None);
    let mut results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert_eq!(exit_code(&results, &asked.cells), 0);
    // The other of two alike makes every cell green, and the check still says that one is missing.
    let mut one_less = results.clone();
    for outcome in [
        Outcome::Unreached("the node did not reach the release".to_owned()),
        Outcome::Refused("the probe says another system".to_owned()),
    ] {
        let twin = one_less
            .iter_mut()
            .find(|result| result.node.name == "quillon-8")
            .expect("the second of two alike");
        twin.outcome = outcome.clone();
        assert!(not_green(&one_less, &asked.cells).is_empty());
        assert_eq!(exit_code(&one_less, &asked.cells), 1, "{outcome:?}");
    }
    results[4].outcome = Outcome::Refused("the probe says another system".to_owned());
    assert_eq!(exit_code(&results, &asked.cells), 1);
    results
        .iter_mut()
        .for_each(|result| result.outcome = Outcome::NotAsked);
    assert_eq!(exit_code(&results, &asked.cells), 1, "no node ran");
    let words = |line: &str| {
        line.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let wrongs = "--release http://127.0.0.1:9|B25 --phase 1|B25 B26|--side-by-side 9|--phase|--phase 9|--nodes a --nodes b|-x|B2S|run|B250|B";
    for wrong in wrongs.split('|') {
        assert_eq!(cli::main(&words(wrong)), 2, "{wrong}");
    }
    assert_eq!(
        cli::main(&words("B07")),
        0,
        "a block that names no cell passes at once"
    );
    let read = cli::read(&words("b25 --nodes a,,b")).expect("it reads");
    assert_eq!(read.release, cli::LATEST);
    assert_eq!(read.cells, cells::of_block("B25").expect("its cells"));
    assert_eq!(read.nodes, Some(vec!["a".to_owned(), "b".to_owned()]));
    assert_eq!(read.side_by_side, 8);
}

/// Where no `--release` is given and the latest release does not read, as in a phase whose only
/// release is a candidate, the failure says that the latest leaves a candidate out and how to name
/// one; a release that was named fails with its own reason alone.
#[test]
fn a_latest_release_that_does_not_read_says_to_name_the_candidate() {
    let why = "curl did not read SHA256SUMS of the release: 404";
    let said = cli::release_failure(cli::LATEST, why);
    assert!(said.starts_with(why), "{said}");
    assert!(said.contains("prerelease"), "{said}");
    assert!(
        said.contains(&format!("--release {}", cli::BY_TAG)),
        "{said}"
    );
    assert_eq!(
        cli::release_failure("https://example.test/releases/download/v9.9.9-rc.1/", why),
        why
    );
}

#[test]
fn a_report_of_a_form_the_runner_reads_reads_and_another_is_refused() {
    let read =
        ReportRead::read(&format!("a line of the shell\n{}\n", report(false))).expect("it reads");
    assert_eq!(read.form, 1);
    assert_eq!(read.checks.len(), DAILY_ONE.len());
    assert_eq!(
        (read.hook_p99_ms, read.hook_share_p99_ms),
        (Some(141), Some(41))
    );
    assert_eq!(
        read.hooks, None,
        "a report from before the times of the hooks"
    );
    for (text, says) in [
        ("no JSON at all", "printed no report"),
        ("{\"selftest\":2}", "of the form 2"),
        ("{\"selftest\":1,\"version\":\"0.0.9\"}", "no `checks`"),
        ("{not json", "is no JSON"),
        (
            "{\"selftest\":1,\"version\":\"0.0.9\",\"identity\":\"user\",\"checks\":[],\"left\":[]}",
            "has no outcome of the run",
        ),
    ] {
        let why = ReportRead::read(text).expect_err(text);
        assert!(why.contains(says), "{text}: {why}");
    }
}

#[test]
fn a_report_missing_or_in_part_is_never_a_pass_at_code_0() {
    let mut partial: serde_json::Value =
        serde_json::from_str(&report(false)).expect("the report is JSON");
    partial["identity"] = json!("wren-ostrich-4");
    partial
        .as_object_mut()
        .expect("the report is an object")
        .remove("outcome");
    let mut contrary: serde_json::Value =
        serde_json::from_str(&report(true)).expect("the report is JSON");
    contrary["outcome"] = json!("passed");
    for (said, says, read) in [
        (
            String::new(),
            "code 0: the selftest printed no report",
            false,
        ),
        (
            partial.to_string(),
            "code 0: the report of the selftest has no outcome of the run",
            false,
        ),
        (contrary.to_string(), "hooks failed", true),
    ] {
        let mut stand = Stand::new(None);
        stand.said = vec![("quillon-7", "selftest", said.clone())];
        let mut asked = asked(8);
        asked.nodes = Some(vec!["quillon-7".to_owned()]);
        let results = run(&stand, &asked, &no_pause).expect("the check runs");
        let result = &results[0];
        assert!(
            matches!(&result.outcome, Outcome::Failed { step: "selftest", why } if why.contains(says) && !why.contains("wren") && !why.contains("quillon")),
            "{said}: {:?}",
            result.outcome
        );
        assert_eq!(result.report.is_some(), read, "{said}");
        assert_eq!(exit_code(&results, &asked.cells), 1, "{said}");
    }
}

/// A report that says passed at code 0 fails the node where a check asked of it did not run, was
/// refused, was skipped or is missing, and where a check that was not asked did not come out as
/// skipped or passed. A check that was not asked and was skipped stands against nothing.
#[test]
fn a_check_asked_that_did_not_pass_fails_the_node_whose_report_says_passed() {
    let judged = |check: &str, outcome: Option<&str>| {
        let mut said: serde_json::Value =
            serde_json::from_str(&report(false)).expect("the report is JSON");
        let checks = said["checks"].as_array_mut().expect("the checks");
        checks.retain(|read| read["check"] != check);
        if let Some(outcome) = outcome {
            checks.push(json!({ "check": check, "outcome": outcome, "took_ms": 0, "said": null }));
        }
        let asked = asked_of_whole();
        let mut stand = Stand::of(&asked.landscape, None);
        stand.said = vec![("quillon-7", "selftest", said.to_string())];
        let results = run(&stand, &asked, &no_pause).expect("the check runs");
        (
            results[2].outcome.clone(),
            exit_code(&results, &asked.cells),
        )
    };
    for (check, outcome, says) in [
        ("restart", Some("not_run"), "restart not_run"),
        ("restart", Some("refused"), "restart refused"),
        ("restart", Some("skipped"), "restart skipped"),
        ("restart", None, "restart missing"),
        ("load", Some("not_run"), "load not_run"),
        ("load", Some("refused"), "load refused"),
    ] {
        let (outcome, code) = judged(check, outcome);
        assert!(
            matches!(&outcome, Outcome::Failed { step: "selftest", why } if why.ends_with(&format!("not passed: {says}"))),
            "{says}: {outcome:?}"
        );
        assert_eq!(code, 1, "{says}");
    }
    for outcome in ["skipped", "passed"] {
        assert_eq!(
            judged("load", Some(outcome)),
            (Outcome::Passed, 0),
            "{outcome}"
        );
    }
}

/// What the check gives where the selftest of the Mac, the one node of its system, prints `said` and
/// ends with `code`, every other node passing: why the Mac failed, or `None`, the last word of the
/// row of the unmanaged nodes for macOS, and the exit code.
fn of_the_mac(said: &serde_json::Value, code: i32) -> (Option<String>, String, i32) {
    let asked = asked_of_whole();
    let mut stand = Stand::of(&asked.landscape, None);
    stand.said = vec![("mesa-9", "selftest", said.to_string())];
    stand.ends_with_1 = (code == 1).then_some(("mesa-9", "selftest"));
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let why = match &results[4].outcome {
        Outcome::Passed => None,
        Outcome::Failed {
            step: "selftest",
            why,
        } => Some(why.clone()),
        other => panic!("{other:?}"),
    };
    let row = row_of(&table(&results, &asked.cells), Kind::Unmanaged);
    // The columns: the row, the phase, windows, macos, linux, wsl.
    let cell = row.split('|').nth(4).expect("the cell").trim().to_owned();
    (why, cell, exit_code(&results, &asked.cells))
}

/// The report of a node that passes, as JSON.
fn passed() -> serde_json::Value {
    serde_json::from_str(&report(false)).expect("the report is JSON")
}

#[test]
fn a_cell_is_green_only_where_its_node_passed() {
    assert_eq!(of_the_mac(&passed(), 0), (None, "green".to_owned(), 0));

    // Every check passed, and the run failed for what it left behind.
    let mut left = passed();
    left["outcome"] = json!("failed");
    left["left"] = json!(["prefix"]);
    let why = "the selftest failed with code 1, places left behind: 1";
    let failed = "failed".to_owned();
    assert_eq!(
        of_the_mac(&left, 1),
        (Some(why.to_owned()), failed.clone(), 1)
    );

    // A check that the report lists twice, first as passed.
    let mut twice = passed();
    twice["checks"]
        .as_array_mut()
        .expect("the checks")
        .push(json!({ "check": "restart", "outcome": "not_run", "took_ms": 0, "said": null }));
    let why = "the selftest passed with code 0, its checks not passed: restart not_run";
    assert_eq!(of_the_mac(&twice, 0), (Some(why.to_owned()), failed, 1));
}

#[test]
fn a_selftest_of_another_version_than_the_release_fails_the_node() {
    let mut other = passed();
    other["version"] = json!("0.0.1");
    let why = "the selftest passed with code 0, its version is 0.0.1 and the release is 0.0.9";
    assert_eq!(
        of_the_mac(&other, 0),
        (Some(why.to_owned()), "failed".to_owned(), 1)
    );
}

#[test]
fn a_report_that_does_not_say_passed_fails_the_node_at_code_0() {
    for outcome in ["failed", "not_run", "refused", "skipped"] {
        let mut said = passed();
        said["outcome"] = json!(outcome);
        let why = format!("the selftest {outcome} with code 0");
        assert_eq!(of_the_mac(&said, 0), (Some(why), "failed".to_owned(), 1));
    }
}

#[test]
fn a_code_other_than_0_fails_the_node_whose_report_says_passed() {
    let why = "the selftest passed with code 1";
    assert_eq!(
        of_the_mac(&passed(), 1),
        (Some(why.to_owned()), "failed".to_owned(), 1)
    );
}

/// Every node passes, and a cell that no node is of is still not green: the exit code is 1 and the
/// last line names it, with no name of a node.
#[test]
fn a_cell_asked_that_is_not_green_fails_the_check_and_stands_in_its_last_line() {
    let whole = asked_of_whole();
    let results = run(&Stand::of(&whole.landscape, None), &whole, &no_pause).expect("it runs");
    assert_eq!(not_green(&results, &whole.cells), Vec::<String>::new());
    let later = "Not checked yet: a throwaway virtual machine (by B22)";
    assert_eq!(
        last_line(&results, &whole.cells),
        format!("every cell asked of the selftest is green. {later}")
    );
    assert_eq!(exit_code(&results, &whole.cells), 0);

    let unmanaged = Kind::Unmanaged.row();
    let mut asked = asked(8);
    let results = run(&Stand::new(None), &asked, &no_pause).expect("the check runs");
    all_passed(&results);
    assert_eq!(
        last_line(&results, &asked.cells),
        format!("not green: {unmanaged} on windows: untested. {later}")
    );
    assert_eq!(exit_code(&results, &asked.cells), 1);

    // One node of Linux alone, and the locked-down laptop, which fails.
    asked.nodes = Some(vec!["quillon-7".to_owned(), "lattice-3".to_owned()]);
    let stand = Stand::new(Some(("lattice-3", "selftest")));
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert_eq!(
        last_line(&results, &asked.cells),
        format!(
            "not green: {unmanaged} on windows: untested; {unmanaged} on macos: untested; {} on windows: failed; {}: untested. Nodes that failed or were refused: 1. {later}",
            Kind::LockedDown.row(),
            Kind::NobodyLoggedIn.row()
        )
    );
}

/// The cell of a throwaway machine, once a block gave it checks.
static THROWAWAY: Cell = Cell {
    kind: Kind::Throwaway,
    phase: 1,
    says: "",
    by: By::Selftest(NOBODY_ONE),
};

/// A cell left to a later block is passed over only while it has no checks: with checks it counts as
/// any other, and one that failed is never named as not checked yet.
#[test]
fn a_cell_that_a_block_gave_checks_counts_as_any_other() {
    let node = r#"
[[node]]
name = "vesper-2"
kind = "execution"
tags = ["hive-test", "system:linux", "arch:x86_64", "session:none", "network:open", "managed:no", "use:throwaway"]
"#;
    let asked = Asked {
        landscape: Landscape::parse(&format!("{LANDSCAPE}{node}")).expect("it reads"),
        cells: vec![&THROWAWAY],
        ..asked(8)
    };
    let row = Kind::Throwaway.row();
    for (fails, line, code) in [
        (
            None,
            "every cell asked of the selftest is green".to_owned(),
            0,
        ),
        (
            Some(("vesper-2", "selftest")),
            format!("not green: {row} on linux: failed. Nodes that failed or were refused: 1"),
            1,
        ),
    ] {
        let stand = Stand::of(&asked.landscape, fails);
        let results = run(&stand, &asked, &no_pause).expect("the check runs");
        assert_eq!(last_line(&results, &asked.cells), line);
        assert_eq!(exit_code(&results, &asked.cells), code);
    }
}

/// A node that did not reach the release is untested and not failed: its row says so, its cell is
/// untested, its stage is cleaned, and the check still ends with 1.
#[test]
fn a_node_that_does_not_reach_the_release_is_untested() {
    let asked = asked_of_whole();
    for code in [6, 22] {
        let mut stand = Stand::of(&asked.landscape, None);
        stand.fetch_code = Some(("mesa-9", code));
        let results = run(&stand, &asked, &no_pause).expect("the check runs");
        let text = table(&results, &asked.cells);
        let cell = |word: &str| {
            row_of(&text, Kind::Unmanaged)
                .ends_with(&format!("| green | {word} | green | untested |"))
        };
        assert_eq!(steps(&results[4]), "probe clean-before fetch clean-after");
        assert_eq!(exit_code(&results, &asked.cells), 1, "code {code}");
        let line = last_line(&results, &asked.cells);
        if code == 6 {
            assert!(matches!(results[4].outcome, Outcome::Unreached(_)));
            assert!(
                text.contains(
                    "| untested | the node did not reach the release over its own path, code 6 |"
                ),
                "{text}"
            );
            assert!(cell("untested"), "{text}");
            assert!(
                line.contains("on macos: untested. Nodes that did not reach the release: 1"),
                "{line}"
            );
        } else {
            assert!(matches!(
                results[4].outcome,
                Outcome::Failed { step: "fetch", .. }
            ));
            assert!(cell("failed"), "{text}");
        }
    }
}

/// The proxy that the landscape names for a node is in the line of its fetch and in no other.
#[test]
fn the_proxy_of_a_node_is_given_to_its_fetch_alone() {
    let text = LANDSCAPE.replace(
        "name = \"quillon-7\"",
        "name = \"quillon-7\"\nproxy = \"http://gate.vantor.example:3128\"",
    );
    let asked = Asked {
        landscape: Landscape::parse(&text).expect("it reads"),
        ..asked(8)
    };
    let stand = Stand::new(None);
    all_passed(&run(&stand, &asked, &no_pause).expect("the check runs"));
    let with: Vec<(String, &str)> = stand
        .journal()
        .into_iter()
        .filter(|got| got.command.contains("gate.vantor.example"))
        .map(|got| (got.name, got.step))
        .collect();
    assert_eq!(with, [("quillon-7".to_owned(), "fetch")]);
    let names = Names::of(
        &asked.landscape,
        &[],
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
    )
    .expect("the names");
    assert!(names.0.contains(&"gate.vantor.example".to_owned()));
}

/// The words of the carrier's program follow the runner's own where the publishing step passes
/// them, bounded, and are withheld where they hold a name.
#[test]
fn the_carrier_s_own_words_are_told_where_they_hold_no_name() {
    let names = Names(vec!["quillon-7".to_owned()]);
    let told = |said: &str| check::failure_told(&Failure::Unread(said.to_owned()), Some(&names));
    let words = "the carrier answered in a form that the runner does not read";
    let unknown = "error: unrecognized subcommand 'devices'";
    assert_eq!(
        told(&format!("{unknown}\n\nUsage: x")),
        format!("{words}: {unknown}")
    );
    assert_eq!(
        told(&"ab ".repeat(400)).chars().count(),
        words.len() + 2 + check::SAID_MOST
    );
    assert_eq!(told(""), words);
    let withheld = format!(
        "{words}. Its own words are withheld, since they hold a name, a path or an address"
    );
    assert_eq!(told("no route to quillon-7"), withheld);
    assert_eq!(
        told(&format!("{}quillon-7", "ab ".repeat(98))),
        withheld,
        "a name at the cut"
    );
    assert_eq!(
        check::failure_told(&Failure::Unread(unknown.to_owned()), None),
        withheld
    );
    assert_eq!(
        check::failure_told(&Failure::Offline, Some(&names)),
        "the carrier does not see the node"
    );
}

/// The row of the cell of `kind` in phase 1 in the table `text`.
fn row_of(text: &str, kind: Kind) -> String {
    let start = format!("| {} | 1 |", kind.row());
    text.lines()
        .find(|line| line.starts_with(&start))
        .unwrap_or_else(|| panic!("no row {start}: {text}"))
        .to_owned()
}

#[test]
fn a_root_node_drops_to_its_user_on_every_step_after_the_probe() {
    let mut stand = Stand::new(None);
    stand.said = vec![
        (
            "quillon-7",
            "probe",
            "system=linux\narch=x86_64\nuid=0\nuser_uid=1000\ntools=runuser,curl,tar,sha256sum\nfree_mb=900\n"
                .to_owned(),
        ),
        (
            "mesa-9",
            "probe",
            "system=darwin\narch=arm64\nuid=0\nuser_uid=501\ntools=launchctl,sudo,curl,tar,shasum\nfree_mb=900\n"
                .to_owned(),
        ),
    ];
    let mut asked = asked(8);
    for node in &mut asked.landscape.nodes {
        if node.name == "quillon-7" || node.name == "mesa-9" {
            node.user = Some("tamsin".to_owned());
        }
    }
    asked.nodes = Some(vec!["quillon-7".to_owned(), "mesa-9".to_owned()]);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    all_passed(&results);
    for (name, drop) in [
        ("quillon-7", "runuser -u 'tamsin' -- /bin/sh -c "),
        (
            "mesa-9",
            "launchctl asuser 501 sudo -u 'tamsin' -H /bin/sh -c ",
        ),
    ] {
        let sent = stand.sent_to(name);
        assert_eq!(sent.len(), 7, "{name}: {sent:?}");
        assert_eq!(sent[0].step, "probe", "{name}");
        assert!(
            !sent[0].command.starts_with("runuser") && !sent[0].command.starts_with("launchctl"),
            "{name}: the probe is never sent through the drop: {}",
            sent[0].command
        );
        for got in &sent[1..] {
            assert!(
                got.command.starts_with(drop),
                "{name}: {} without the drop: {}",
                got.step,
                got.command
            );
        }
    }
}

#[test]
fn one_device_is_one_lane_and_a_second_name_for_it_is_refused() {
    // `id-quillon-7` is the carrier's id of the device that `quillon-7` names.
    let twice = format!(
        "{LANDSCAPE}\n[[node]]\nname = \"id-quillon-7\"\nkind = \"execution\"\ntags = [\"hive-test\", \"system:linux\", \"arch:x86_64\", \"session:desktop\", \"network:open\", \"managed:no\", \"use:daily\"]\n"
    );
    let stand = Stand::new(None);
    let mut asked = asked(8);
    asked.landscape = Landscape::parse(&twice).expect("the landscape reads");
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert_eq!(results[2].node.name, "quillon-7");
    assert_eq!(results[2].outcome, Outcome::Passed);
    assert_eq!(results[5].node.name, "id-quillon-7");
    assert_eq!(results[5].outcome, Outcome::Refused(SAME_DEVICE.to_owned()));
    assert!(results[5].steps.is_empty());
    let journal = stand.journal();
    assert!(
        journal.iter().all(|got| got.name != "id-quillon-7"),
        "{journal:?}"
    );
    assert_eq!(exit_code(&results, &asked.cells), 1);

    // The order of the landscape decides which name runs.
    asked.nodes = Some(vec!["id-quillon-7".to_owned(), "quillon-7".to_owned()]);
    let stand = Stand::new(None);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert_eq!(results[0].outcome, Outcome::Passed);
    assert_eq!(results[1].outcome, Outcome::Refused(SAME_DEVICE.to_owned()));
    assert!(stand.journal().iter().all(|got| got.name == "id-quillon-7"));
}

#[test]
fn the_table_says_where_in_the_runner_s_words_alone() {
    let mut said: serde_json::Value =
        serde_json::from_str(&report(true)).expect("the report is JSON");
    said["checks"]
        .as_array_mut()
        .expect("the checks")
        .push(json!({ "check": "wren-ostrich-2", "outcome": "failed", "took_ms": 1, "said": "wren-ostrich-3" }));
    let mut stand = Stand::new(None);
    stand.said = vec![
        ("quillon-7", "selftest", said.to_string()),
        (
            "quillon-8",
            "probe",
            "system=linux\narch=x86_64\nuid=wren-ostrich-1\nfree_mb=900\n".to_owned(),
        ),
    ];
    let asked = asked(8);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert!(
        matches!(&results[3].outcome, Outcome::Failed { step: "probe", why } if why.contains("wren-ostrich-1")),
        "the results at home keep what the node said: {:?}",
        results[3].outcome
    );
    let text = table(&results, &asked.cells);
    assert!(!text.contains("wren"), "{text}");
    let linux = "linux x86_64 desktop open unmanaged daily";
    assert!(
        text.contains(&format!("| {linux} (1) | failed | selftest: hooks |")),
        "{text}"
    );
    assert!(
        text.contains(&format!("| {linux} (2) | failed | probe |")),
        "{text}"
    );
}

/// The times of the hooks stand in a part of their own, and a check that failed by the start of the
/// program says so where the node failed.
#[test]
fn the_table_sets_the_times_of_the_hooks_beside_each_other() {
    let timed = |start_share: u64, by_the_start: Option<bool>| {
        let mut said: serde_json::Value =
            serde_json::from_str(&report(true)).expect("the report is JSON");
        said["hooks"] = json!({
            "calls": 100, "p50_ms": 581, "p95_ms": 612, "p99_ms": 640, "share_p99_ms": 518,
            "empty_p50_ms": 70, "empty_p95_ms": 95, "start_p50_ms": 70 + start_share,
            "start_p95_ms": 602, "start_share_p50_ms": start_share, "http_p50_ms": 7,
            "http_p95_ms": 11, "budget_ms": 50,
        });
        if let Some(by) = by_the_start {
            said["hooks"]["by_the_start"] = json!(by);
        }
        said.to_string()
    };
    // The report judges the cause, and the table reads no numbers for it.
    let read = |by| ReportRead::read(&timed(494, by)).expect("it reads");
    assert_eq!(
        [Some(true), Some(false), None].map(|by| read(by).hooks.map(|hooks| hooks.by_the_start)),
        [Some(true), Some(false), Some(false)]
    );
    let mut stand = Stand::new(None);
    stand.said = vec![
        ("quillon-7", "selftest", timed(494, Some(true))),
        ("quillon-8", "selftest", timed(60, Some(false))),
    ];
    let asked = asked(8);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let text = table(&results, &asked.cells);
    let linux = "linux x86_64 desktop open unmanaged daily";
    for row in [
        format!(
            "| {linux} (1) | failed | selftest: hooks (the start of the program) | 518 of 50 ms |"
        ),
        format!("| {linux} (2) | failed | selftest: hooks | 518 of 50 ms |"),
        format!("| {linux} (1) | 100 | 581, 612 | 70, 95 | 564, 602 | 494 | 7, 11 |"),
        format!("| {linux} (2) | 100 | 581, 612 | 70, 95 | 130, 602 | 60 | 7, 11 |"),
    ] {
        assert!(text.contains(&row), "{row}\n{text}");
    }
    assert_eq!(
        text.matches("\n## The hooks\n").count(),
        1,
        "one part for the nodes that timed them: {text}"
    );
    // The start is named beside `hooks` alone, also where another check failed with it.
    let mut two: serde_json::Value =
        serde_json::from_str(&timed(494, Some(true))).expect("the report is JSON");
    for check in two["checks"].as_array_mut().expect("a list") {
        if check["check"] == "restart" {
            check["outcome"] = json!("failed");
        }
    }
    stand.said = vec![("quillon-7", "selftest", two.to_string())];
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    let text = table(&results, &asked.cells);
    let row = format!(
        "| {linux} (1) | failed | selftest: hooks (the start of the program), restart | 518 of 50 ms |"
    );
    assert!(text.contains(&row), "{row}\n{text}");
    let none = run(&Stand::new(None), &asked, &no_pause).expect("the check runs");
    assert!(
        !table(&none, &asked.cells).contains("## The hooks"),
        "no part where no report holds them"
    );
}

#[test]
fn a_refused_node_shows_as_refused() {
    let mut stand = Stand::new(None);
    stand.said = vec![(
        "mesa-9",
        "probe",
        "system=linux\narch=x86_64\nuid=501\nfree_mb=900\n".to_owned(),
    )];
    let asked = asked(8);
    let results = run(&stand, &asked, &no_pause).expect("the check runs");
    assert!(
        matches!(&results[4].outcome, Outcome::Refused(why) if why.contains("another system")),
        "{:?}",
        results[4].outcome
    );
    assert_eq!(steps(&results[4]), "probe");
    let text = table(&results, &asked.cells);
    assert!(
        text.contains("| macos aarch64 desktop open unmanaged daily | refused | the probe says another system than the tag `system:macos` of the node |"),
        "{text}"
    );
    // The columns: windows, macos, linux, wsl.
    assert!(
        row_of(&text, Kind::Unmanaged).ends_with("| untested | refused | green | untested |"),
        "{text}"
    );
}
