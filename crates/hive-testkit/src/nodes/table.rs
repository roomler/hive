//! The table of a check across the landscape: what leaves the home, after the publishing step
//! ([`super::publish`]) passed it.
//!
//! It names each node by its tags ([`super::landscape::Tags::public`]), with a number after them
//! where two nodes have the same tags, and never by its name. Its first part is a row for each
//! node: how it came out, where it came out so, and Hive's share of a hook at the 99th percentile
//! against its budget where the selftest timed the hooks. Where is in the runner's own words alone,
//! never in a text of the node: the step that failed, with the checks asked of a selftest that failed
//! which its report does not say passed, or why the runner refused the node. Beside `hooks` it says
//! where the check failed by the start of the program, as the report judges it
//! ([`BY_THE_START`]). Its second part stands where a report holds the times of the hooks: a row for
//! each such node, with the two forms of a hook, the start of the program and the empty process
//! beside each other. Its last part is a row for each cell asked, with each system: `green` where a node of the cell's kind and of that system passed, and
//! with it every check of the cell, `failed` where such a node ran and none passed, `refused` where
//! no such node ran and the runner refused one, `untested` where the check had no such node, or none
//! that reached the release, and the block that checks a cell that the selftest does not. A node that
//! failed makes no cell green, whatever the checks of its report say.
//!
//! [`not_green`] says which of the cells asked are not green, and [`last_line`] says it in the last
//! line of the program.

use super::cells::{By, Cell, Kind, checks_for};
use super::check::{NodeResult, Outcome};
use super::landscape::NodeSystem;
use super::report::{Outcome as ReportOutcome, Times};

/// What the table says beside a `hooks` that failed by the start of the program: the report judges it
/// ([`super::report::HooksRead::by_the_start`]).
pub const BY_THE_START: &str = "the start of the program";

/// The table of `results` and `cells`, in Markdown.
pub fn table(results: &[NodeResult], cells: &[&Cell]) -> String {
    let names = row_names(results);
    let mut text = String::from(
        "## The nodes\n\n| Node | Outcome | Where | Hive's share of a hook, p99 |\n|---|---|---|---|\n",
    );
    for (result, name) in results.iter().zip(&names) {
        let (outcome, place) = match &result.outcome {
            Outcome::Passed => ("passed", String::new()),
            Outcome::Failed { step, .. } => ("failed", failed_where(result, step, cells)),
            Outcome::Refused(why) => ("refused", why.clone()),
            Outcome::Unreached(why) => ("untested", why.clone()),
            Outcome::NotAsked => ("not asked", String::new()),
        };
        let hook = result
            .report
            .as_ref()
            .and_then(|report| Some((report.hook_share_p99_ms?, report.hook_budget_ms?)))
            .map(|(share, budget)| format!("{share} of {budget} ms"))
            .unwrap_or_default();
        text.push_str(&format!(
            "| {name} | {outcome} | {} | {hook} |\n",
            cell_text(&place)
        ));
    }
    text.push_str(&hooks_table(results, &names));
    text.push_str("\n## The cells\n\n| Cell | Phase |");
    for system in NodeSystem::ALL {
        text.push_str(&format!(" {} |", system.name()));
    }
    text.push_str("\n|---|---|");
    text.push_str(&"---|".repeat(NodeSystem::ALL.len()));
    text.push('\n');
    for cell in cells {
        text.push_str(&format!("| {} | {} |", cell.kind.row(), cell.phase));
        for system in NodeSystem::ALL {
            let word = match cell.by {
                By::Later(block) => format!("by {block}"),
                By::Selftest(checks) => state(results, cell.kind, checks, system).name().to_owned(),
            };
            text.push_str(&format!(" {word} |"));
        }
        text.push('\n');
    }
    text
}

/// The part of the table with the times of the hooks, a row for each of `results` whose report holds
/// them under its name of `names`, or nothing where none does.
fn hooks_table(results: &[NodeResult], names: &[String]) -> String {
    let both = |times: Times| format!("{}, {}", times.p50, times.p95);
    let rows: String = results
        .iter()
        .zip(names)
        .filter_map(|(result, name)| Some((name, result.report.as_ref()?.hooks?)))
        .map(|(name, hooks)| {
            format!(
                "| {name} | {} | {} | {} | {} | {} | {} |\n",
                hooks.calls,
                both(hooks.command),
                both(hooks.empty),
                both(hooks.start),
                hooks.start_share_p50_ms,
                both(hooks.http)
            )
        })
        .collect();
    if rows.is_empty() {
        return rows;
    }
    format!(
        "\n## The hooks\n\nMilliseconds, at the 50th and the 95th percentile.\n\n| Node | Calls | Hook, `command` | Empty process | Start of the program | The start above an empty process, p50 | Hook, `http` |\n|---|---|---|---|---|---|---|\n{rows}"
    )
}

/// Where a node failed, in the runner's own words: the step, and for the selftest the checks that
/// the runner asked of the node which its report does not say passed.
fn failed_where(result: &NodeResult, step: &str, cells: &[&Cell]) -> String {
    let Some(report) = result.report.as_ref().filter(|_| step == "selftest") else {
        return step.to_owned();
    };
    let not_passed: Vec<String> = checks_for(&Kind::of(&result.node.tags), cells)
        .into_iter()
        .filter(|check| report.outcome_of(check) != Some(ReportOutcome::Passed))
        .map(|check| {
            if check == "hooks" && report.hooks.is_some_and(|hooks| hooks.by_the_start) {
                format!("{check} ({BY_THE_START})")
            } else {
                check.to_owned()
            }
        })
        .collect();
    if not_passed.is_empty() {
        step.to_owned()
    } else {
        format!("{step}: {}", not_passed.join(", "))
    }
}

/// The name of each row: the public tags of its node, and ` (<k>)` after them where two nodes
/// have the same tags, `k` counting from 1 in the order of the results.
pub fn row_names(results: &[NodeResult]) -> Vec<String> {
    let tags: Vec<String> = results
        .iter()
        .map(|result| result.node.tags.public())
        .collect();
    tags.iter()
        .enumerate()
        .map(|(at, own)| {
            if tags.iter().filter(|other| *other == own).count() < 2 {
                own.clone()
            } else {
                let k = tags[..at].iter().filter(|other| *other == own).count() + 1;
                format!("{own} ({k})")
            }
        })
        .collect()
}

/// The systems that a laptop or a desktop has. WSL is none of them: a node of it is a part of a
/// computer of Windows, and a cell of it counts where such a node ran or was refused.
const OF_A_DESKTOP: [NodeSystem; 3] = [NodeSystem::Windows, NodeSystem::MacOs, NodeSystem::Linux];

/// The cells of `cells` that are not green, each in words that name no node, in the order of the
/// table: a cell on a system where it failed or was refused, the cell of a laptop or desktop of each
/// system on each system of [`OF_A_DESKTOP`] where it is untested, and each other cell that is
/// untested on every system. A cell left to a later block ([`By::Later`]) is none of them, and
/// [`last_line`] names it apart: it has no checks, so no report can be one of it. The change that
/// gives it checks makes it [`By::Selftest`], and from then on it counts as any other.
pub fn not_green(results: &[NodeResult], cells: &[&Cell]) -> Vec<String> {
    let mut found = Vec::new();
    for cell in cells {
        let By::Selftest(checks) = cell.by else {
            continue;
        };
        let row = cell.kind.row();
        let states =
            NodeSystem::ALL.map(|system| (system, state(results, cell.kind, checks, system)));
        if states.iter().all(|(_, state)| *state == State::Untested) {
            found.push(format!("{row}: untested"));
            continue;
        }
        for (system, state) in states {
            let falls_short = match state {
                State::Green => false,
                State::Failed | State::Refused => true,
                State::Untested => cell.kind == Kind::Unmanaged && OF_A_DESKTOP.contains(&system),
            };
            if falls_short {
                found.push(format!("{row} on {}: {}", system.name(), state.name()));
            }
        }
    }
    found
}

/// The last line of the program: the cells asked that are not green, or that each is, how many
/// nodes failed or were refused, how many did not reach the release, and the cells asked that a later
/// block checks. It names no node.
pub fn last_line(results: &[NodeResult], cells: &[&Cell]) -> String {
    let not_green = not_green(results, cells);
    let mut line = if not_green.is_empty() {
        "every cell asked of the selftest is green".to_owned()
    } else {
        format!("not green: {}", not_green.join("; "))
    };
    let fell = results
        .iter()
        .filter(|result| matches!(result.outcome, Outcome::Failed { .. } | Outcome::Refused(_)))
        .count();
    if fell > 0 {
        line.push_str(&format!(". Nodes that failed or were refused: {fell}"));
    }
    let unreached = results
        .iter()
        .filter(|result| matches!(result.outcome, Outcome::Unreached(_)))
        .count();
    if unreached > 0 {
        line.push_str(&format!(
            ". Nodes that did not reach the release: {unreached}"
        ));
    }
    let later: Vec<String> = cells
        .iter()
        .filter_map(|cell| match cell.by {
            By::Later(block) => Some(format!("{} (by {block})", cell.kind.row())),
            By::Selftest(_) => None,
        })
        .collect();
    if !later.is_empty() {
        line.push_str(&format!(". Not checked yet: {}", later.join("; ")));
    }
    line
}

/// How a cell that the selftest checks came out on a system: the module doc.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Green,
    Failed,
    Refused,
    Untested,
}

impl State {
    /// Its word in the table.
    const fn name(self) -> &'static str {
        match self {
            State::Green => "green",
            State::Failed => "failed",
            State::Refused => "refused",
            State::Untested => "untested",
        }
    }
}

/// The state on `system` of the cell of `kind` that the selftest checks with `checks`.
fn state(results: &[NodeResult], kind: Kind, checks: &[&str], system: NodeSystem) -> State {
    let of_cell: Vec<&NodeResult> = results
        .iter()
        .filter(|result| {
            result.node.tags.system == system && Kind::of(&result.node.tags).contains(&kind)
        })
        .collect();
    let ran: Vec<&NodeResult> = of_cell
        .iter()
        .copied()
        .filter(|result| {
            !matches!(
                result.outcome,
                Outcome::NotAsked | Outcome::Refused(_) | Outcome::Unreached(_)
            )
        })
        .collect();
    let refused = of_cell
        .iter()
        .any(|result| matches!(result.outcome, Outcome::Refused(_)));
    let green = ran.iter().any(|result| {
        result.outcome == Outcome::Passed
            && result.report.as_ref().is_some_and(|report| {
                checks
                    .iter()
                    .all(|check| report.outcome_of(check) == Some(ReportOutcome::Passed))
            })
    });
    match (green, ran.is_empty(), refused) {
        (true, _, _) => State::Green,
        (false, false, _) => State::Failed,
        (false, true, true) => State::Refused,
        (false, true, false) => State::Untested,
    }
}

/// A text as it stands in a cell of a Markdown table: on one line, with each `|` escaped.
fn cell_text(text: &str) -> String {
    text.replace(['\r', '\n'], " ").replace('|', "\\|")
}
