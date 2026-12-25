//! The check across the test landscape, and first what it refuses before it sends any command.
//!
//! **Before any command** the runner reads the landscape and asks the carrier for its nodes. It
//! refuses the whole landscape where the carrier's list does not hold this computer
//! ([`admit_landscape`]): the carrier runs a command only on a node of the organisation of the
//! node that sends it, so the file is one of another organisation. It refuses, and sends nothing
//! to, a node of the landscape that lacks the tag `hive-test` there or at the carrier, whose name
//! the carrier lists for no device or for two, a name or another name of a device alike, or that
//! the carrier does not see now ([`admit`]). A node of WSL is held to these through its node of
//! Windows, which the carrier reaches. It also refuses a node that is the device of another node of
//! the landscape, which the carrier reaches by another name ([`run`]): one device is one lane. A
//! refused node is a row of the results with its reason, in the runner's own words, which name no
//! node.
//!
//! **The run** ([`run`]) plans each node that it admits ([`plan`]): the probe, the clean of the
//! stages of earlier runs, the fetch, the sum and the unpack of the archive of its target, the
//! selftest of the checks of its kinds among the cells asked, and the clean of its stage. The
//! selftest of a node passes only where each check asked of it passed, and its binary is of the
//! version of the release. A node that no cell asked is of runs nothing. It runs at most
//! [`SIDE_BY_SIDE`] nodes side by side and one command at a time on each: a node of WSL runs after
//! its node of Windows, which the carrier reaches by the same name. A node stops at its first step
//! that fails, and where a fetch was sent the clean of its stage runs all the same ([`run_node`]).
//!
//! **The results** are written to `<home>/nodes-check/<n>/`, where `<n>` is the number after the
//! highest in that folder and names the run, and so the stage on each node: no clock is read. The
//! folder holds `results.json`, which names the nodes and stays at home, and `table.md`
//! ([`super::table`]), written only after the publishing step passed it ([`write`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::TEST_TAG;
use super::carrier::{Carrier, Device, Failure, MARGIN, Ran, Target, send};
use super::cells::{Cell, Kind, checks_for};
use super::landscape::{Landscape, Node};
use super::probe::Facts;
use super::publish::{self, Names};
use super::release::Release;
use super::remote::{
    FETCH_LIMIT, PROBE_LIMIT, Reach, SELFTEST_SLACK, SHORT_LIMIT, Step, UNREACHED, carrier_name,
    line,
};
use super::report::{Outcome as ReportOutcome, ReportRead};
use super::table::{not_green, table};
use crate::scrub::check::Finding;

/// Whether the carrier's list, of the organisation of the landscape, holds this computer, or why
/// the runner refuses the whole landscape.
pub fn admit_landscape(devices: &[Device]) -> Result<(), String> {
    if devices.iter().any(|device| device.this) {
        Ok(())
    } else {
        Err(
            "the carrier's list of the organisation of the landscape does not hold this computer: run the file from a node of that organisation"
                .to_owned(),
        )
    }
}

/// Whether the runner may send `node` a command, by the carrier's list, or why it sends it
/// nothing: the module doc.
pub fn admit(node: &Node, devices: &[Device]) -> Result<(), String> {
    device_of(node, devices).map(drop)
}

/// The device of the carrier's list that the runner sends `node` its commands on, where
/// [`admit`] lets it, or why it sends it nothing.
pub fn device_of<'a>(node: &Node, devices: &'a [Device]) -> Result<&'a Device, String> {
    if !node.tags.all.iter().any(|tag| tag == TEST_TAG) {
        return Err(format!("the landscape does not tag the node `{TEST_TAG}`"));
    }
    let name = carrier_name(node);
    let whose = if node.through.is_some() {
        "its node of Windows"
    } else {
        "the node"
    };
    let listed: Vec<&Device> = devices
        .iter()
        .filter(|device| {
            alike(&device.id, name)
                || alike(&device.name, name)
                || device.aliases.iter().any(|alias| alike(alias, name))
        })
        .collect();
    let device = match listed.as_slice() {
        [] => {
            return Err(format!(
                "the carrier lists no device by the name of {whose}"
            ));
        }
        [device] => *device,
        more => {
            return Err(format!(
                "the carrier lists {} devices by the name of {whose}: in the landscape, name it by the id of the one that is meant",
                more.len()
            ));
        }
    };
    if !device.tags.iter().any(|tag| tag == TEST_TAG) {
        return Err(format!("the carrier does not tag {whose} `{TEST_TAG}`"));
    }
    if !device.online {
        return Err(format!("the carrier does not see {whose} now"));
    }
    Ok(device)
}

/// Why the runner refuses a node that is the device of another node, reached by another name.
pub const SAME_DEVICE: &str =
    "the carrier reaches the node on the device of another node of the landscape, by another name";

/// Whether a name or an id that the carrier lists stands for the node of `name`: the two alike
/// without case, after one dot at the end is taken from each, or a short name alike with the first
/// label of a full name, either way: a short name of the landscape and a full name that the carrier
/// lists, or a full name of the landscape and a short name that the carrier lists. An address is
/// never a full name.
fn alike(listed: &str, name: &str) -> bool {
    fn bare(text: &str) -> &str {
        text.strip_suffix('.').unwrap_or(text)
    }
    let (listed, name) = (bare(listed), bare(name));
    if name.is_empty() {
        return false;
    }
    listed.eq_ignore_ascii_case(name) || first_label(name, listed) || first_label(listed, name)
}

/// Whether `short`, a name of one label, is the first label of `full`, a full name that is no
/// address.
fn first_label(short: &str, full: &str) -> bool {
    !short.is_empty()
        && !short.contains('.')
        && full.contains('.')
        && full.parse::<std::net::IpAddr>().is_err()
        && full
            .split('.')
            .next()
            .is_some_and(|label| label.eq_ignore_ascii_case(short))
}

/// The most nodes that the check runs side by side.
pub const SIDE_BY_SIDE: usize = 8;

/// What a check across the landscape is asked to do.
#[derive(Clone, Debug)]
pub struct Asked {
    /// The landscape.
    pub landscape: Landscape,
    /// The release that the nodes fetch.
    pub release: Release,
    /// The cells to check.
    pub cells: Vec<&'static Cell>,
    /// The names of the nodes to run, or `None` for every node of the landscape.
    pub nodes: Option<Vec<String>>,
    /// The most nodes side by side, at least one.
    pub side_by_side: usize,
    /// The name of the run, which names the stage on each node.
    pub run: String,
}

/// How a node came out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Every step ran and the selftest passed.
    Passed,
    /// A step failed: its name, and why, in words that name no node.
    Failed {
        /// The step.
        step: &'static str,
        /// Why.
        why: String,
    },
    /// The runner sent it nothing after the probe, or nothing at all, and why, in the runner's own
    /// words, which hold no text of a node.
    Refused(String),
    /// The node did not reach the release over its own path ([`UNREACHED`]), so nothing of Hive ran
    /// on it, and why, in the runner's own words: its cells stay untested.
    Unreached(String),
    /// No cell asked is of its kinds, so it ran nothing.
    NotAsked,
}

/// What one step gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StepResult {
    /// Its name.
    pub step: &'static str,
    /// The carrier's answer to its last try.
    pub answer: Result<Ran, Failure>,
    /// Its tries.
    pub tries: u32,
}

/// What the check gave of one node.
#[derive(Clone, PartialEq, Debug)]
pub struct NodeResult {
    /// The node, with its name, which stays at home.
    pub node: Node,
    /// How it came out.
    pub outcome: Outcome,
    /// What its probe said.
    pub facts: Option<Facts>,
    /// Its steps, in their order.
    pub steps: Vec<StepResult>,
    /// The report of its selftest, where it printed one that reads.
    pub report: Option<ReportRead>,
}

/// The steps of a node: the probe, the clean of earlier stages, the fetch, the sum and the unpack
/// of the archive of its target, the selftest of the checks of its kinds in `cells` within the
/// limit of `selftest` less [`SELFTEST_SLACK`], and the clean of the stage. Where the release has
/// no archive for the node, it is refused.
pub fn plan(
    node: &Node,
    release: &Release,
    cells: &[&Cell],
    selftest: Duration,
) -> Result<Vec<Step>, String> {
    let file = release
        .archive(node.tags.system, node.tags.arch)
        .ok_or("the release has no archive for the system and the architecture of the node")?;
    let checks = checks_for(&Kind::of(&node.tags), cells)
        .into_iter()
        .map(str::to_owned)
        .collect();
    Ok(vec![
        Step::Probe {
            user: node.user.clone(),
        },
        Step::CleanBefore,
        Step::Fetch {
            url: release.url(&file),
            file: file.clone(),
            proxy: node.proxy.as_ref().map(|proxy| proxy.url.clone()),
        },
        Step::Sum { file: file.clone() },
        Step::Unpack { file },
        Step::Selftest {
            checks,
            within: selftest.saturating_sub(SELFTEST_SLACK),
        },
        Step::CleanAfter,
    ])
}

/// The limit of a step, the selftest's being `selftest`.
fn limit_of(step: &Step, selftest: Duration) -> Duration {
    match step {
        Step::Probe { .. } => PROBE_LIMIT,
        Step::Fetch { .. } => FETCH_LIMIT,
        Step::Selftest { .. } => selftest,
        Step::CleanBefore | Step::Sum { .. } | Step::Unpack { .. } | Step::CleanAfter => {
            SHORT_LIMIT
        }
    }
}

/// A failure of the carrier in words that name nothing: the words of the failure itself may hold
/// a name or a path, and stay in the results at home.
pub fn failure_words(failure: &Failure) -> &'static str {
    match failure {
        Failure::NoProgram(_) => "the carrier's program could not be started",
        Failure::NoService(_) => "the carrier's program could not reach its service",
        Failure::Offline => "the carrier does not see the node",
        Failure::Busy => "the node ran as many commands as the carrier lets it",
        Failure::Refused(_) => "a gate of the carrier refused the command",
        Failure::TimedOut => "the step passed its limit on the node",
        Failure::NoAnswer => "the carrier did not answer within the limit and the margin",
        Failure::Unread(_) => "the carrier answered in a form that the runner does not read",
    }
}

/// The most characters of the carrier's own words that the runner prints.
pub const SAID_MOST: usize = 300;

/// A failure of the carrier for the person at the home: [`failure_words`], and after them the first
/// line of the carrier's own words, at most [`SAID_MOST`] characters of it, where the publishing
/// step passes that line. Where it does not, or where the `names` that it looks for are not known,
/// the words are withheld, and the text says so.
pub fn failure_told(failure: &Failure, names: Option<&Names>) -> String {
    let words = failure_words(failure);
    let said = match failure {
        Failure::NoProgram(said)
        | Failure::NoService(said)
        | Failure::Refused(said)
        | Failure::Unread(said) => said.trim().lines().next().unwrap_or(""),
        Failure::Offline | Failure::Busy | Failure::TimedOut | Failure::NoAnswer => "",
    };
    if said.is_empty() {
        return words.to_owned();
    }
    // The whole line is held before it is cut, so that no part of a name passes at the cut.
    if names.is_some_and(|names| publish::hold(Path::new("carrier.txt"), said, names).is_empty()) {
        let kept: String = said.chars().take(SAID_MOST).collect();
        format!("{words}: {kept}")
    } else {
        format!("{words}. Its own words are withheld, since they hold a name, a path or an address")
    }
}

/// Runs the steps of `node` one after the other, each one command at a time, and stops at the
/// first that fails. Where a fetch was sent, the clean of the stage runs after it all the same.
pub fn run_node(
    carrier: &dyn Carrier,
    node: &Node,
    steps: &[Step],
    release: &Release,
    run: &str,
    pause: &dyn Fn(Duration),
) -> NodeResult {
    let mut result = NodeResult {
        node: node.clone(),
        outcome: Outcome::Passed,
        facts: None,
        steps: Vec::new(),
        report: None,
    };
    let selftest = carrier.limit().saturating_sub(MARGIN);
    let mut reach = Reach::first(node);
    let mut fetched = false;
    let send_step = |step: &Step, reach: &Reach, result: &mut NodeResult| -> Option<Ran> {
        let made = match line(step, node.tags.system, reach, run) {
            Ok(made) => made,
            Err(why) => {
                result.outcome = failed(step, format!("its line does not quote: {why:?}"));
                return None;
            }
        };
        let target = Target {
            name: carrier_name(node),
            shell: reach.shell(),
        };
        let sent = send(carrier, &target, &made, limit_of(step, selftest), pause);
        result.steps.push(StepResult {
            step: step.name(),
            answer: sent.answer.clone(),
            tries: sent.tries,
        });
        match sent.answer {
            Ok(ran) => Some(ran),
            Err(failure) => {
                result.outcome = failed(step, failure_words(&failure).to_owned());
                None
            }
        }
    };
    for step in steps.iter().filter(|step| **step != Step::CleanAfter) {
        fetched |= matches!(step, Step::Fetch { .. });
        let Some(ran) = send_step(step, &reach, &mut result) else {
            break;
        };
        let judged = match step {
            Step::Probe { .. } if ran.code == 0 => match Facts::read(&ran.output) {
                Ok(facts) => {
                    let of = Reach::of(node, &facts);
                    result.facts = Some(facts);
                    match of {
                        Ok(of) => {
                            reach = of;
                            Ok(())
                        }
                        Err(why) => {
                            result.outcome = Outcome::Refused(why);
                            break;
                        }
                    }
                }
                Err(why) => Err(why),
            },
            Step::Fetch { .. } if UNREACHED.contains(&ran.code) => {
                result.outcome = Outcome::Unreached(format!(
                    "the node did not reach the release over its own path, code {}",
                    ran.code
                ));
                break;
            }
            Step::Sum { file } if ran.code == 0 => release.hold(file, &ran.output),
            Step::Selftest { checks, .. } => {
                let read = ReportRead::read(&ran.output);
                // The step passes only where `judge` finds nothing against a report that reads: a
                // report missing or in part is never a pass.
                let judged = match &read {
                    Ok(report) => judge(report, ran.code, checks, &release.version),
                    Err(why) => Err(format!("code {}: {why}", ran.code)),
                };
                result.report = read.ok();
                judged
            }
            _ if ran.code == 0 => Ok(()),
            _ => Err(format!("code {}", ran.code)),
        };
        if let Err(why) = judged {
            result.outcome = failed(step, why);
            break;
        }
    }
    if fetched && steps.contains(&Step::CleanAfter) {
        let before = result.outcome.clone();
        match send_step(&Step::CleanAfter, &reach, &mut result) {
            Some(ran) if ran.code != 0 => {
                result.outcome = failed(&Step::CleanAfter, format!("code {}", ran.code));
            }
            _ => {}
        }
        if before != Outcome::Passed {
            result.outcome = before;
        }
    }
    result
}

/// Whether the selftest that ended with `code` and `report` passed, or why not: it passes only on
/// code 0 and a report that says passed, that is of the version `release`, and in which nothing
/// stands against the checks `asked` ([`against`]). The reason says what the selftest left behind by
/// its number alone.
fn judge(report: &ReportRead, code: i32, asked: &[String], release: &str) -> Result<(), String> {
    let against = against(report, asked);
    let same = report.version == release;
    if report.outcome == ReportOutcome::Passed && code == 0 && same && against.is_empty() {
        return Ok(());
    }
    let mut why = format!("the selftest {} with code {code}", report.outcome.name());
    if !same {
        why.push_str(&format!(
            ", its version is {} and the release is {release}",
            report.version
        ));
    }
    if !report.left.is_empty() {
        why.push_str(&format!(", places left behind: {}", report.left.len()));
    }
    if !against.is_empty() {
        why.push_str(&format!(", its checks not passed: {}", against.join(", ")));
    }
    Err(why)
}

/// What stands against a pass in `report` of a selftest that was asked `asked`, each check with
/// how it came out: every check asked that did not pass, one that the report leaves out as
/// `missing`, and every other check that is neither passed nor skipped. The selftest passes as a
/// whole where a check that it was asked did not run, as where the time left could not hold it, and
/// a node on which a check did not run has not passed that check.
fn against(report: &ReportRead, asked: &[String]) -> Vec<String> {
    let missing = asked
        .iter()
        .filter(|check| report.outcome_of(check).is_none())
        .map(|check| format!("{check} missing"));
    report
        .checks
        .iter()
        .filter(|check| match check.outcome {
            ReportOutcome::Passed => false,
            ReportOutcome::Skipped => asked.contains(&check.check),
            ReportOutcome::Failed | ReportOutcome::NotRun | ReportOutcome::Refused => true,
        })
        .map(|check| format!("{} {}", check.check, check.outcome.name()))
        .chain(missing)
        .collect()
}

/// The outcome of a step that failed.
fn failed(step: &Step, why: String) -> Outcome {
    Outcome::Failed {
        step: step.name(),
        why,
    }
}

/// Runs the check across the landscape on the nodes that the carrier lists now: [`run_on`].
pub fn run(
    carrier: &dyn Carrier,
    asked: &Asked,
    pause: &(dyn Fn(Duration) + Sync),
) -> Result<Vec<NodeResult>, String> {
    let devices = carrier.devices().map_err(|failure| {
        format!(
            "the carrier did not list its nodes: {}",
            failure_words(&failure)
        )
    })?;
    run_on(carrier, &devices, asked, pause)
}

/// Runs the check across the landscape, with `devices` as the carrier's list: refuses it where that
/// list does not hold this computer, refuses each node that [`admit`] or [`plan`] refuses, and runs
/// the rest at most [`Asked::side_by_side`] at a time. The nodes that the carrier reaches by one name, a node of
/// Windows and the nodes of WSL through it, are one lane, run one after the other, the node of
/// Windows first: so each node of the carrier has one command at a time. The results are in the
/// order of the landscape. A lane is keyed by the device that [`device_of`] matched, and a node
/// that is the device of a lane reached by another name is refused with [`SAME_DEVICE`].
pub fn run_on(
    carrier: &dyn Carrier,
    devices: &[Device],
    asked: &Asked,
    pause: &(dyn Fn(Duration) + Sync),
) -> Result<Vec<NodeResult>, String> {
    admit_landscape(devices)?;
    let nodes: Vec<&Node> = match &asked.nodes {
        None => asked.landscape.nodes.iter().collect(),
        Some(names) => names
            .iter()
            .map(|name| {
                asked
                    .landscape
                    .node(name)
                    .ok_or("the landscape has no node of a name asked")
            })
            .collect::<Result<_, _>>()?,
    };
    let selftest = carrier.limit().saturating_sub(MARGIN);
    let results: Mutex<Vec<Option<NodeResult>>> = Mutex::new(vec![None; nodes.len()]);
    // Each lane with the id of its device and the name that the carrier reaches it by.
    let mut lanes: Vec<(String, String, Lane)> = Vec::new();
    for (at, node) in nodes.iter().enumerate() {
        let not_run = |outcome| NodeResult {
            node: (*node).clone(),
            outcome,
            facts: None,
            steps: Vec::new(),
            report: None,
        };
        if checks_for(&Kind::of(&node.tags), &asked.cells).is_empty() {
            lock(&results)[at] = Some(not_run(Outcome::NotAsked));
            continue;
        }
        let name = carrier_name(node).to_ascii_lowercase();
        let lane = device_of(node, devices).and_then(|device| {
            match lanes.iter().position(|(id, _, _)| *id == device.id) {
                Some(at) if lanes[at].1 != name => Err(SAME_DEVICE.to_owned()),
                found => Ok((device.id.clone(), found)),
            }
        });
        let planned = lane.and_then(|lane| {
            plan(node, &asked.release, &asked.cells, selftest).map(|steps| (lane, steps))
        });
        match planned {
            Err(why) => lock(&results)[at] = Some(not_run(Outcome::Refused(why))),
            Ok(((_, Some(found)), steps)) => lanes[found].2.push((at, steps)),
            Ok(((id, None), steps)) => lanes.push((id, name, vec![(at, steps)])),
        }
    }
    for (_, _, lane) in &mut lanes {
        lane.sort_by_key(|(at, _)| nodes[*at].through.is_some());
    }
    let queue = Mutex::new(
        lanes
            .into_iter()
            .map(|(_, _, lane)| lane)
            .collect::<Vec<_>>(),
    );
    let workers = asked.side_by_side.max(1).min(lock(&queue).len());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(lane) = {
                    let mut queue = lock(&queue);
                    (!queue.is_empty()).then(|| queue.remove(0))
                } {
                    for (at, steps) in lane {
                        let ran = run_node(
                            carrier,
                            nodes[at],
                            &steps,
                            &asked.release,
                            &asked.run,
                            pause,
                        );
                        lock(&results)[at] = Some(ran);
                    }
                }
            });
        }
    });
    Ok(results
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .into_iter()
        .flatten()
        .collect())
}

/// The nodes that the carrier reaches by one name, each by its place in the results, with its
/// steps.
type Lane = Vec<(usize, Vec<Step>)>;

/// A lock that a thread that panicked holding it does not poison for the others.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The exit code of a check of `cells`: 0 where at least one node was asked, each node asked passed,
/// and each cell that the selftest checks is green ([`not_green`]), and 1 otherwise.
pub fn exit_code(results: &[NodeResult], cells: &[&Cell]) -> i32 {
    let passed = results
        .iter()
        .any(|result| result.outcome == Outcome::Passed);
    let fell = results
        .iter()
        .any(|result| !matches!(result.outcome, Outcome::Passed | Outcome::NotAsked));
    i32::from(!passed || fell || !not_green(results, cells).is_empty())
}

/// Makes the folder of the results of a new check, `<home>/nodes-check/<n>`, where `<n>` is the
/// number after the highest in that folder, and gives it with `<n>`, which also names the run.
pub fn next_folder(home: &Path) -> io::Result<(PathBuf, String)> {
    let all = home.join(FOLDER);
    fs::create_dir_all(&all)?;
    let highest = fs::read_dir(&all)?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    let run = (highest + 1).to_string();
    let folder = all.join(&run);
    fs::create_dir(&folder)?;
    Ok((folder, run))
}

/// Writes the results into `folder`: `results.json`, which holds the names and stays at home, and
/// `table.md`, the table of [`table`], only where the publishing step passes it. It gives the
/// findings of that step: none where it wrote the table.
pub fn write(
    folder: &Path,
    results: &[NodeResult],
    cells: &[&Cell],
    names: &Names,
) -> io::Result<Vec<Finding>> {
    let whole: Vec<Value> = results.iter().map(result_json).collect();
    let text = serde_json::to_string_pretty(&whole).map_err(io::Error::other)?;
    fs::write(folder.join("results.json"), text)?;
    publish::write(&folder.join(TABLE), &table(results, cells), names)
}

/// The file of the table in the folder of a check.
pub const TABLE: &str = "table.md";

/// The folder under the home that holds the results of each check.
pub const FOLDER: &str = "nodes-check";

/// One result as `results.json` holds it.
fn result_json(result: &NodeResult) -> Value {
    let outcome = match &result.outcome {
        Outcome::Passed => json!({ "outcome": "passed" }),
        Outcome::Failed { step, why } => json!({ "outcome": "failed", "step": step, "why": why }),
        Outcome::Refused(why) => json!({ "outcome": "refused", "why": why }),
        Outcome::Unreached(why) => json!({ "outcome": "unreached", "why": why }),
        Outcome::NotAsked => json!({ "outcome": "not_asked" }),
    };
    let steps: Vec<Value> = result
        .steps
        .iter()
        .map(|step| match &step.answer {
            Ok(ran) => json!({
                "step": step.step, "tries": step.tries, "code": ran.code, "took_ms": ran.took_ms,
                "output": ran.output, "errors": ran.errors, "truncated": ran.truncated,
            }),
            Err(failure) => json!({
                "step": step.step, "tries": step.tries, "failure": format!("{failure:?}"),
            }),
        })
        .collect();
    json!({
        "node": result.node.name,
        "tags": result.node.tags.public(),
        "result": outcome,
        "facts": result.facts.as_ref().map(|facts| format!("{facts:?}")),
        "steps": steps,
        "report": result.report.as_ref().map(|report| report.whole.clone()),
    })
}
