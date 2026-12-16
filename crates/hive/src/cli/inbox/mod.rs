//! `hive inbox`: what needs the person, as a numbered list, in the order of the API.
//!
//! ```text
//!  1  editor-1     media/ep-7  waiting        3m  cold in 15m
//!  2  coordinator  media/ep-7  idle for you  12m  cold in 5m
//! ```
//!
//! In phase 1 an item is a session that waits for the person (`sessions.list?needs_you=true`),
//! newest first, as the API orders them (B05's note, D8): the order by what waiting costs, the
//! question of an item and the answers are the inbox's (B33), which `hive answer` brings in phase
//! 2. A number is the place of the item in this list, from 1. A row says the agent, the run as
//! `<project path>/<run name>`, both named by the tree of the run as the terminal cockpit names
//! them, what the session waits in, `waiting` for a permission or an answer and `idle for you`
//! where it finished its turn, how long it has waited, and while its prompt cache is warm, when it
//! goes cold: each as the list of the cockpit that needs you says it, as of the time of the answer.
//!
//! The list asks the most items that one page holds, so that it is whole, and says on its last line
//! where more wait than it shows. With `--json` it prints the page of
//! `GET /v1/sessions?needs_you=true` as the daemon gave it.

use hive_api::contract::query::Paging;
use hive_api::contract::views::SessionPage;

use super::code::Code;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH};
use super::sessions::{Names, state};
use super::words::{Call, Command, Kind, Run};

/// The command.
pub const COMMAND: Command = Command {
    name: "inbox",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "What needs you, as a numbered list.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the sessions that need the person, and the tree of each of their runs
/// for the names.
pub const ASKS: &[&str] = &["sessions.list", "runs.tree"];

/// What the inbox says where nothing needs the person.
pub const NOTHING: &str = "Nothing needs you.";

/// What the inbox says on its last line where more sessions need the person than one page holds.
pub const MORE: &str = "More need you than are shown here.";

/// The columns of the list, which has no heads.
const COLUMNS: &[Column] = &[
    Column {
        head: "",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "",
        align: Align::Left,
        shrinks: false,
    },
];

/// The text of the inbox, within 80 columns, with the names of `names`.
pub fn render(page: &SessionPage, names: &Names) -> String {
    if page.items.is_empty() {
        return format!("{NOTHING}\n");
    }
    let mut table = Table::new(COLUMNS);
    for (at, session) in page.items.iter().enumerate() {
        let cold = session
            .cache
            .as_ref()
            .filter(|cache| cache.warm)
            .and_then(|cache| figure::countdown(page.at, cache.cold_at))
            .map(|left| format!("cold in {left}"))
            .unwrap_or_default();
        table.row(vec![
            (at + 1).to_string(),
            names.agent(session.run, session.session.agent),
            names.run_path(session.run),
            state(session).to_owned(),
            figure::since(session.since, page.at),
            cold,
        ]);
    }
    let mut text = table.render(WIDTH);
    if page.next.is_some() {
        text.push_str(MORE);
        text.push('\n');
    }
    text
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    let params = [
        ("needs_you", "true".to_owned()),
        ("limit", Paging::MOST.to_string()),
    ];
    let page = match look.get::<SessionPage>("sessions.list", "/v1/sessions", &params) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    if parsed.json() {
        return super::out::shown(call.out.json(&page.raw));
    }
    match Names::of(look, &page.typed.items, false) {
        Ok(names) => super::out::shown(call.out.text(&render(&page.typed, &names))),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::cli::events::testing::{mock, ran};
    use crate::cli::out::text::width_of;

    #[test]
    fn inbox_numbers_from_1() {
        let mut most = 0;
        for log in ["permission", "project-moved", "cache", "export-214"] {
            let home = Home::new("cli").expect("a home of the test");
            let _api = mock(log, home.folder());
            let (code, json, errors) = ran(&["inbox", "--json"], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{log}: {errors}");
            let page: SessionPage = serde_json::from_str(&json).expect("a page of sessions");
            assert!(
                page.items.iter().all(|view| view.needs_you()),
                "{log}: the inbox asks for what needs the person"
            );
            let (code, text, errors) = ran(&["inbox"], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{log}: {errors}");
            if page.items.is_empty() {
                assert_eq!(text, format!("{NOTHING}\n"), "{log}");
                continue;
            }
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), page.items.len(), "{log}: {text}");
            for (at, (line, view)) in lines.iter().zip(&page.items).enumerate() {
                assert!(
                    line.trim_start().starts_with(&format!("{}  ", at + 1)),
                    "{log}: the place of the item in the order of the API, from 1: {line}"
                );
                assert!(line.contains(state(view)), "{log}: {line}");
                assert!(line.contains('/'), "{log}: the run by its path: {line}");
                assert!(width_of(line) <= WIDTH, "{log}: {line}");
            }
            most = most.max(page.items.len());
        }
        assert!(most >= 2, "a golden log has two items or more to number");
    }
}
