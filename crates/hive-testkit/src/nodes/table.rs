//! The table of a check across the landscape: what leaves the home, after the publishing step
//! ([`super::publish`]) passed it.
//!
//! It names each node by its tags ([`super::landscape::Tags::public`]), with a number after them
//! where two nodes have the same tags, and never by its name. Its first part is a row for each
//! node: how it came out, where it came out so, and the hook's 99th percentile against its budget
//! where the selftest timed the hooks. Where is in the runner's own words alone, never in a text of
//! the node: the step that failed, with the checks asked of a selftest that failed which its report
//! does not say passed, or why the runner refused the node. Its second part is a row for each cell
//! asked, with each system: `green` where a node of the cell's kind and of that system passed every
//! check of the cell, `failed` where such a node ran and none passed them, `refused` where no such
//! node ran and the runner refused one, `untested` where the check had no such node, and the block
//! that checks a cell that the selftest does not.

use super::cells::{By, Cell, Kind, checks_for};
use super::check::{NodeResult, Outcome};
use super::landscape::NodeSystem;
use super::report::Outcome as ReportOutcome;

/// The table of `results` and `cells`, in Markdown.
pub fn table(results: &[NodeResult], cells: &[&Cell]) -> String {
    let names = row_names(results);
    let mut text =
        String::from("## The nodes\n\n| Node | Outcome | Where | Hook p99 |\n|---|---|---|---|\n");
    for (result, name) in results.iter().zip(&names) {
        let (outcome, place) = match &result.outcome {
            Outcome::Passed => ("passed", String::new()),
            Outcome::Failed { step, .. } => ("failed", failed_where(result, step, cells)),
            Outcome::Refused(why) => ("refused", why.clone()),
            Outcome::NotAsked => ("not asked", String::new()),
        };
        let hook = result
            .report
            .as_ref()
            .and_then(|report| Some((report.hook_p99_ms?, report.hook_budget_ms?)))
            .map(|(p99, budget)| format!("{p99} of {budget} ms"))
            .unwrap_or_default();
        text.push_str(&format!(
            "| {name} | {outcome} | {} | {hook} |\n",
            cell_text(&place)
        ));
    }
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
            text.push_str(&format!(" {} |", state(results, cell, system)));
        }
        text.push('\n');
    }
    text
}

/// Where a node failed, in the runner's own words: the step, and for the selftest the checks that
/// the runner asked of the node which its report does not say passed.
fn failed_where(result: &NodeResult, step: &str, cells: &[&Cell]) -> String {
    let Some(report) = result.report.as_ref().filter(|_| step == "selftest") else {
        return step.to_owned();
    };
    let not_passed: Vec<&str> = checks_for(&Kind::of(&result.node.tags), cells)
        .into_iter()
        .filter(|check| report.outcome_of(check) != Some(ReportOutcome::Passed))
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

/// The state of `cell` for `system`: the module doc.
fn state(results: &[NodeResult], cell: &Cell, system: NodeSystem) -> String {
    let checks = match cell.by {
        By::Later(block) => return format!("by {block}"),
        By::Selftest(checks) => checks,
    };
    let of_cell: Vec<&NodeResult> = results
        .iter()
        .filter(|result| {
            result.node.tags.system == system && Kind::of(&result.node.tags).contains(&cell.kind)
        })
        .collect();
    let ran: Vec<&NodeResult> = of_cell
        .iter()
        .copied()
        .filter(|result| !matches!(result.outcome, Outcome::NotAsked | Outcome::Refused(_)))
        .collect();
    let refused = of_cell
        .iter()
        .any(|result| matches!(result.outcome, Outcome::Refused(_)));
    let green = ran.iter().any(|result| {
        result.report.as_ref().is_some_and(|report| {
            checks
                .iter()
                .all(|check| report.outcome_of(check) == Some(ReportOutcome::Passed))
        })
    });
    match (green, ran.is_empty(), refused) {
        (true, _, _) => "green",
        (false, false, _) => "failed",
        (false, true, true) => "refused",
        (false, true, false) => "untested",
    }
    .to_owned()
}

/// A text as it stands in a cell of a Markdown table: on one line, with each `|` escaped.
fn cell_text(text: &str) -> String {
    text.replace(['\r', '\n'], " ").replace('|', "\\|")
}
