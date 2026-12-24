//! The JSON of every command reads as the type of the route that it printed, and the type writes
//! it back unchanged: `--json` prints the answers of the API as the daemon gave them, and adds
//! nothing that the contract does not hold.
//!
//! The JSON is read from the stored output of the snapshots (`snapshot.rs`), so the check covers
//! every golden log with no server of its own, with the revision of this build, and what the
//! example of the mock serves and reserves and its build, in the places of the placeholders that
//! the stored output holds for them (`snapshot::filled`).
//! `hive status --json` holds one member for each route that its loader asked
//! ([`hive::cli::status::MEMBERS`]), and `trees` as a list of trees. `hive jobs --json` holds a
//! list of pages of `events.list`, each held as one page ([`PAGED`]). `hive inbox --json` holds the
//! page of `inbox.list` and beside it, in the member `waiting`, a page of `sessions.list`; of a daemon
//! that does not serve the inbox it holds that page of sessions alone ([`inbox_faults`]).

use std::path::PathBuf;

use hive::cli::inbox::WAITING;
use hive::cli::status::MEMBERS;
use hive_api::contract::cost::CostTable;
use hive_api::contract::inbox::InboxPage;
use hive_api::contract::live::EventPage;
use hive_api::contract::tasks::TaskPage;
use hive_api::contract::views::{
    AccountPage, Installation, NodePage, One, PlacementPage, ProjectPage, RunTree, SiftedRuns,
    SiftedSessions,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Reads `value` as `T` and writes it back: the same value, or what differs.
fn through<T: DeserializeOwned + Serialize>(value: &Value) -> Result<(), String> {
    let read: T = serde_json::from_value(value.clone()).map_err(|why| why.to_string())?;
    let again = serde_json::to_value(&read).map_err(|why| why.to_string())?;
    if &again == value {
        Ok(())
    } else {
        Err(format!("written back as {again}"))
    }
}

/// Holds an answer to the type of its route.
fn held_to(route: &str, value: &Value) -> Result<(), String> {
    match route {
        "installation.get" => through::<Installation>(value),
        "nodes.list" => through::<NodePage>(value),
        "projects.list" => through::<ProjectPage>(value),
        "runs.list" => through::<SiftedRuns>(value),
        "runs.tree" => through::<One<RunTree>>(value),
        "sessions.list" => through::<SiftedSessions>(value),
        "placements.list" => through::<PlacementPage>(value),
        "inbox.list" => through::<InboxPage>(value),
        "accounts.list" => through::<AccountPage>(value),
        "tasks.list" => through::<TaskPage>(value),
        "cost.get" => through::<CostTable>(value),
        "events.list" => through::<EventPage>(value),
        other => Err(format!("no type is named here for the route {other}")),
    }
}

/// The commands whose `--json` is a list of the pages of their route, as the daemon gave them:
/// each page is held to the type of the route.
const PAGED: &[&str] = &["jobs"];

/// The route whose answer a command prints with `--json`, by its first word. Only the command
/// knows it, so it is named here by hand: a block that adds a look asks B15 for its line here, in
/// the same stack.
fn route_of(command: &str) -> Option<&'static str> {
    Some(match command {
        "runs" => "runs.list",
        "tree" => "runs.tree",
        "cost" => "cost.get",
        "accounts" => "accounts.list",
        "cache" | "sessions" => "sessions.list",
        "events" | "jobs" => "events.list",
        "why" => "placements.list",
        "tasks" => "tasks.list",
        _ => return None,
    })
}

/// What `hive status --json` holds that does not read as its routes.
fn status_faults(value: &Value) -> Vec<String> {
    let Some(members) = value.as_object() else {
        return vec!["it is no object".to_owned()];
    };
    let mut faults = Vec::new();
    for name in members.keys() {
        if !MEMBERS.iter().any(|(member, _)| member == name) {
            faults.push(format!("{name} is no member of MEMBERS"));
        }
    }
    for (member, route) in MEMBERS {
        let Some(answer) = members.get(*member) else {
            faults.push(format!("{member} is missing"));
            continue;
        };
        let held = if *member == "trees" {
            answer.as_array().map_or_else(
                || Err("it is no list".to_owned()),
                |trees| trees.iter().try_for_each(|tree| held_to(route, tree)),
            )
        } else {
            held_to(route, answer)
        };
        if let Err(why) = held {
            faults.push(format!("{member}: {why}"));
        }
    }
    faults
}

/// What `hive inbox --json` holds that does not read as its routes.
fn inbox_faults(value: &Value) -> Vec<String> {
    let mut page = value.clone();
    let waiting = page
        .as_object_mut()
        .and_then(|members| members.remove(WAITING));
    let held = match &waiting {
        Some(waiting) => vec![
            ("the page", held_to("inbox.list", &page)),
            (WAITING, held_to("sessions.list", waiting)),
        ],
        None => vec![("the page", held_to("sessions.list", &page))],
    };
    held.into_iter()
        .filter_map(|(member, held)| held.err().map(|why| format!("{member}: {why}")))
        .collect()
}

/// What the JSON that `hive <command> --json` printed holds that does not read as its routes.
pub fn faults_of(command: &str, value: &Value) -> Vec<String> {
    if command == "status" {
        return status_faults(value);
    }
    if command == "inbox" {
        return inbox_faults(value);
    }
    let held = route_of(command).map(|route| {
        if PAGED.contains(&command) {
            value.as_array().map_or_else(
                || Err("it is no list of pages".to_owned()),
                |pages| pages.iter().try_for_each(|page| held_to(route, page)),
            )
        } else {
            held_to(route, value)
        }
    });
    match held {
        Some(Ok(())) => Vec::new(),
        Some(Err(why)) => vec![why],
        None => vec!["no route is named here for the command".to_owned()],
    }
}

#[test]
fn the_json_of_every_command_reads_as_its_routes() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("cli");
    let mut faults = Vec::new();
    let mut held = 0;
    let logs = crate::snapshot::logs();
    for (log, _) in &logs {
        let file = folder.join(format!("{log}.json"));
        let text = std::fs::read_to_string(&file)
            .unwrap_or_else(|why| panic!("the stored JSON {} reads: {why}", file.display()));
        let text = crate::snapshot::filled(
            &text,
            u64::from(hive_api::contract::REVISION),
            &crate::snapshot::example(),
        );
        let mut command = None;
        for line in text.lines() {
            if let Some(head) = line.strip_prefix("-- hive ") {
                command = head
                    .split_whitespace()
                    .next()
                    .filter(|_| head.ends_with("(0)"))
                    .map(str::to_owned);
                continue;
            }
            let Some(command) = &command else {
                continue;
            };
            if line.starts_with("== ") || line.starts_with("! ") {
                continue;
            }
            let value: Value = match serde_json::from_str(line) {
                Ok(value) => value,
                Err(why) => {
                    faults.push(format!("{log}: hive {command}: {why}"));
                    continue;
                }
            };
            faults.extend(
                faults_of(command, &value)
                    .into_iter()
                    .map(|why| format!("{log}: hive {command} --json: {why}")),
            );
            held += 1;
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(
        held >= logs.len() * 9,
        "the JSON of nine commands at least in each of the {} golden logs, the seed log among them, and {held} were read",
        logs.len()
    );
}
