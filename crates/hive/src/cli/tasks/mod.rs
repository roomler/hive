//! `hive tasks`: the tasks of the runs, in the order in which they were made, each with its owner, its
//! run, its status, its checklist and when it last moved (`docs/concepts/task-and-checklist.md`).
//!
//! ```text
//!  #  id        list  owner         run   checked  open for         status     moved
//!  1  06070809  hive  developer-1   ep-7      2/4  script, person  in_review     3m
//!  2  4c5d6e7f  #3    explorer      ep-7        -  -                doing        12m
//! ```
//!
//! `list` says whose list holds the task: `hive` for one that Hive keeps, or, for one mirrored from
//! the list of a harness, the harness's id of it. `open for` names who has to tick what is open.
//! The daemon has no route for the words of a task yet, so the list shows none, and `--json` gives
//! the reference of its title. The agents and the runs are named as `hive sessions` names them.
//!
//! `--run`, `--agent` and `--session` narrow as the API does: the tasks of a run, those that an agent
//! owns now, and those of the harness's own list of a session. `--limit` and `--next` page as the
//! API does. With `--json` it prints the page of `GET /v1/tasks` as the daemon gave it, and asks
//! nothing more.

use hive_api::contract::tasks::{TaskPage, TaskView};
use hive_core::task::{Checker, TaskStatus};

use super::code::Code;
use super::events::{named_run, no_run};
use super::look::named;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH};
use super::runs::PAGE;
use super::sessions::Names;
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The command.
pub const COMMAND: Command = Command {
    name: "tasks",
    phase: 3,
    block: "B42",
    kind: Kind::Look,
    about: "The tasks of the runs, and who has to tick what is open in each.",
    words: &[
        Word {
            name: "--run",
            value: Value::Run,
            many: false,
            required: false,
            about: "Shows the tasks of one run, by its id or its name.",
        },
        Word {
            name: "--agent",
            value: Value::Id("agent"),
            many: false,
            required: false,
            about: "Shows the tasks that one agent owns, by its id.",
        },
        Word {
            name: "--session",
            value: Value::Session,
            many: false,
            required: false,
            about: "Shows the tasks of the harness's own list of one session.",
        },
        PAGE[0],
        PAGE[1],
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the page, the tree of each of its runs for the names, and the run and
/// the session of a name.
pub const ASKS: &[&str] = &["tasks.list", "runs.tree", "runs.list", "sessions.list"];

/// The columns of the list.
const COLUMNS: &[Column] = &[
    column("#", Align::Right, false),
    column("id", Align::Left, false),
    column("list", Align::Left, false),
    column("owner", Align::Left, true),
    column("run", Align::Left, true),
    column("checked", Align::Right, false),
    column("open for", Align::Left, true),
    column("status", Align::Left, false),
    column("moved", Align::Right, false),
];

const fn column(head: &'static str, align: Align, shrinks: bool) -> Column {
    Column {
        head,
        align,
        shrinks,
    }
}

/// The text of a page of tasks, within 80 columns, with the names of `names`. Its last line says
/// the `--next` of the page after it, where there is one.
pub fn render(page: &TaskPage, names: &Names) -> String {
    let mut text = if page.items.is_empty() {
        "No task.\n".to_owned()
    } else {
        let mut table = Table::new(COLUMNS);
        for (at, view) in page.items.iter().enumerate() {
            table.row(row(at, view, names, page));
        }
        table.render(WIDTH)
    };
    if let Some(next) = &page.next {
        text.push_str(&format!("--next {} shows the next page.\n", next.as_str()));
    }
    text
}

/// The cells of the row of a task, at `at` on its page.
fn row(at: usize, view: &TaskView, names: &Names, page: &TaskPage) -> Vec<String> {
    let task = &view.task;
    let id = task.id.to_string();
    let checked = task.checklist.iter().filter(|line| line.check.is_some());
    vec![
        (at + 1).to_string(),
        id[id.len() - named::LEAST..].to_owned(),
        task.harness_id
            .as_ref()
            .map_or_else(|| "hive".to_owned(), |id| format!("#{}", id.as_str())),
        task.owner
            .map_or_else(|| "-".to_owned(), |owner| names.agent(task.run, owner)),
        names.run_name(task.run),
        match task.checklist.len() {
            0 => "-".to_owned(),
            lines => format!("{}/{lines}", checked.count()),
        },
        open_for(view),
        status(task.status).to_owned(),
        figure::since(view.changed_at, page.at),
    ]
}

/// Who has to tick the open lines of a task, each named once, the person last, or `-` where no line
/// is open. A task that was dropped waits for nobody.
fn open_for(view: &TaskView) -> String {
    if view.task.status == TaskStatus::Dropped {
        return "-".to_owned();
    }
    let open: Vec<&Checker> = (view.task.checklist.iter())
        .filter(|line| line.check.is_none())
        .map(|line| &line.by)
        .collect();
    let has = |fits: fn(&Checker) -> bool| open.iter().any(|by| fits(by));
    let who = [
        ("agent", has(|by| matches!(by, Checker::Agent {}))),
        ("script", has(|by| matches!(by, Checker::Script { .. }))),
        ("verifier", has(|by| matches!(by, Checker::Verifier { .. }))),
        ("person", has(|by| matches!(by, Checker::Person {}))),
    ];
    let who: Vec<&str> = who
        .iter()
        .filter(|(_, is)| *is)
        .map(|(by, _)| *by)
        .collect();
    if who.is_empty() {
        "-".to_owned()
    } else {
        who.join(", ")
    }
}

/// The word of a status, as the API writes it.
fn status(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "todo",
        TaskStatus::Doing => "doing",
        TaskStatus::Blocked => "blocked",
        TaskStatus::InReview => "in_review",
        TaskStatus::Done => "done",
        TaskStatus::Dropped => "dropped",
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if let Some(word) = parsed.one("--run") {
        match named_run(look, word) {
            Ok(Some(run)) => params.push(("run", run)),
            Ok(None) => return no_run(call, word),
            Err(fault) => return call.fault(&fault),
        }
    }
    if let Some(word) = parsed.one("--session") {
        match named::session(look, word) {
            Ok(session) => params.push(("session", session.to_string())),
            Err(not) => return not.said(call),
        }
    }
    for (word, param) in [
        ("--agent", "agent"),
        ("--limit", "limit"),
        ("--next", "next"),
    ] {
        if let Some(value) = parsed.one(word) {
            params.push((param, value.to_owned()));
        }
    }
    let page = match look.get::<TaskPage>("tasks.list", "/v1/tasks", &params) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    if parsed.json() {
        return super::out::shown(call.out.json(&page.raw));
    }
    let runs = page.typed.items.iter().map(|view| view.task.run);
    let names = match Names::of_runs(look, runs) {
        Ok(names) => names,
        Err(fault) => return call.fault(&fault),
    };
    super::out::shown(call.out.text(&render(&page.typed, &names)))
}

#[cfg(test)]
mod tests;
