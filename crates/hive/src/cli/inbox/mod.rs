//! `hive inbox`: what needs the person, as a numbered list, in the order of the API.
//!
//! Where the daemon serves the resource `inbox`, a row is an item of `inbox.list`, in the order of
//! the inbox: the open items, those that a standing rule took and the person may still overturn, those
//! whose answer may not have reached its session, and those put aside.
//!
//! ```text
//!  2  editor-1     media/ep-7  question       4m  cold in 15m
//!     | Which way shall the agent go?
//!     1. | Keep the cut
//!        then | The scene stays as it is.
//!     2. recommended
//!        | Cut again
//!        then | The scene is cut again.
//!     3 blocked, expires in 30m
//!  -  coordinator  media/ep-7  idle for you  12m  cold in 5m
//!     cannot be answered here
//! ```
//!
//! A row says the number of the item, which the inbox gives and which stays, the agent, the run as
//! `<project path>/<run name>`, both named by the tree of the run as the terminal cockpit names
//! them, the kind of the item, how long it waits, and when the first cache that it holds up goes
//! cold, as of the time of the answer. An item that no agent raised is Hive's. The lines under it
//! give the words of the item, where the daemon gives them (`InboxItemView::said`): the question,
//! its options from 1 with what the agent then does, the recommended one marked, and the answer in
//! force. They are words of an agent, so each line of them stands behind a `|` that Hive writes, and
//! a row that goes on with the line above it behind a `:`. A control character in them, and what a
//! terminal does not show, stands as its escape and moves nothing, and no words can pass for what Hive
//! says ([`needs::said`]). Where words are missing or not all of a text is shown, the first lines say
//! so in full, and where the whole is read. The last lines say where the item stands, and what
//! attaches to the terminal where that alone answers it. An item that this build does not read is one
//! row that says so. The words are those of the terminal cockpit ([`needs`]).
//!
//! An item that was answered says so, and how far its answer came on the way to its session.
//!
//! A session that waits on no item of the list, such as one started by hand whose hook made no item, is
//! not lost: it stands after the items, with no number, as one that cannot be answered
//! here. Where the inbox has more items than one page holds, an item behind it may name the
//! session, so nothing is said of its answer. Where the read of the inbox fails, the sessions that
//! wait are printed with no number, and the command says the failure and ends with its code, so the
//! list never shows itself empty.
//!
//! Where the sanitizer is closed, a secret waits to be rotated or events of the log are lost, the inbox says so
//! first, in the words that `hive status` has for it ([`cockpit::above`]), with those of these events that
//! are not lost said apart. Where no row stands below
//! that, nothing else needs the person, and the inbox says it so. It says it also where the inbox itself
//! does not read.
//!
//! The daemon gives no item of the inbox while steer is off, and nobody can say then whether one waits. So where
//! something stands above and no session waits, the inbox says those two and not that nothing else needs the person
//! ([`cockpit::NO_INBOX`]).
//!
//! Where the daemon does not serve the inbox, a row is a session that waits for the person
//! (`sessions.list?needs_you=true`), newest first, as the API orders them, and its number is its
//! place in this list, from 1:
//!
//! ```text
//!  1  editor-1     media/ep-7  waiting        3m  cold in 15m
//!  2  coordinator  media/ep-7  idle for you  12m  cold in 5m
//! ```
//!
//! Such a row says what the session waits in, `waiting` for a permission or an answer and
//! `idle for you` where it finished its turn, each as the list of the cockpit that needs you says
//! it.
//!
//! The list asks the most items that one page holds, so that it is whole, and says on its last line
//! where more wait than it shows. With `--json` it prints the page of `inbox.list` as the daemon
//! gave it, with one member more, `waiting`: the page of `GET /v1/sessions?needs_you=true` with the
//! sessions that no item names. Where the daemon does not serve the inbox it prints that page of
//! sessions as the daemon gave it.

use std::collections::BTreeSet;

use hive_api::contract::inbox::{InboxItemView, ItemState};
use hive_api::contract::query::Paging;
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{SessionPage, SessionView};
use hive_core::id::{RunId, SessionId};
use hive_core::time::Timestamp;
use hive_tui::load::{Listed, ListedPage, UnreadItem};
use hive_tui::page::needs;
use hive_tui::page::zone::Zone;
use serde_json::Value;

use super::code::Code;
use super::look::{Look, cockpit};
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH};
use super::router::report::wrap;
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

/// The routes that it asks of every daemon: the sessions that need the person, and the tree of each
/// run for the names. Where the daemon serves the inbox, it asks `inbox.list` first.
pub const ASKS: &[&str] = &["sessions.list", "runs.tree"];

/// What the inbox says where nothing needs the person.
pub const NOTHING: &str = "Nothing needs you.";

/// What it says where nothing needs the person but what stands above it.
pub const NOTHING_ELSE: &str = "Nothing else needs you.";

/// What it says in that place where the daemon does not serve the inbox, before [`cockpit::NO_INBOX`].
pub const NO_SESSION: &str = "No session waits for you.";

/// What the inbox says on its last line where more needs the person than one page holds.
pub const MORE: &str = "More need you than are shown here.";

/// The member of `--json` that holds the sessions that wait and that no item names.
pub const WAITING: &str = "waiting";

/// Before each line under a row.
const INDENT: &str = "    ";

/// The columns of the list, which has no heads: the number, who, where, what, since, and the
/// cache.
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

/// When the cache of a session goes cold, while it is warm.
fn cold(session: &SessionView, at: Timestamp) -> String {
    session
        .cache
        .as_ref()
        .filter(|cache| cache.warm)
        .and_then(|cache| figure::countdown(at, cache.cold_at))
        .map(|left| format!("cold in {left}"))
        .unwrap_or_default()
}

/// The cells of a session that waits, with `number` as its first.
fn waiting_cells(
    session: &SessionView,
    names: &Names,
    at: Timestamp,
    number: String,
) -> Vec<String> {
    vec![
        number,
        names.agent(session.run, session.session.agent),
        names.run_path(session.run),
        state(session).to_owned(),
        figure::since(session.since, at),
        cold(session, at),
    ]
}

/// The list with no row, below `said`, what the installation says of the sanitizer and of the log. `serves` says whether the
/// daemon gave the items of the inbox.
fn empty(said: &str, serves: bool) -> String {
    let nothing = match (said.is_empty(), serves) {
        (true, _) => NOTHING.to_owned(),
        (false, true) => NOTHING_ELSE.to_owned(),
        (false, false) => {
            wrap(&format!("{NO_SESSION} {}", cockpit::NO_INBOX), WIDTH - 1).join("\n")
        }
    };
    format!("{said}{nothing}\n")
}

/// The list of the sessions that wait, within 80 columns, with the names of `names`: numbered by
/// their places, or with no number where `numbered` is not set. It stands below `said`, what the
/// installation says of the sanitizer.
pub fn render(page: &SessionPage, names: &Names, numbered: bool, said: &str) -> String {
    if page.items.is_empty() {
        return empty(said, false);
    }
    let mut table = Table::new(COLUMNS);
    for (at, session) in page.items.iter().enumerate() {
        let number = if numbered {
            (at + 1).to_string()
        } else {
            "-".to_owned()
        };
        table.row(waiting_cells(session, names, page.at, number));
    }
    let mut text = said.to_owned() + &table.render(WIDTH);
    if page.next.is_some() {
        text.push_str(MORE);
        text.push('\n');
    }
    text
}

/// The cells of an item.
fn item_cells(item: &InboxItemView, names: &Names, at: Timestamp) -> Vec<String> {
    vec![
        item.number.to_string(),
        match (item.run, item.agent) {
            (Some(run), Some(agent)) => names.agent(run, agent),
            _ => "Hive".to_owned(),
        },
        item.run.map(|run| names.run_path(run)).unwrap_or_default(),
        needs::kind(&item.kind).to_owned(),
        figure::since(item.raised_at, at),
        match item.cold_at {
            Some(cold) => figure::countdown(at, cold)
                .map_or_else(|| "cold".to_owned(), |left| format!("cold in {left}")),
            None => String::new(),
        },
    ]
}

/// The cells of an item that this build does not read, as one of a kind that a newer daemon knows.
fn unread_cells(item: &UnreadItem, names: &Names, at: Timestamp) -> Vec<String> {
    vec![
        item.number.to_string(),
        match (item.run, item.agent) {
            (Some(run), Some(agent)) => names.agent(run, agent),
            _ => "Hive".to_owned(),
        },
        item.run.map(|run| names.run_path(run)).unwrap_or_default(),
        needs::NOT_KNOWN.to_owned(),
        figure::since(item.raised_at, at),
        String::new(),
    ]
}

/// The lines under the row of an item: its words, where it stands, and what attaches to the
/// terminal that alone answers it, as the cockpit writes them ([`needs`]).
fn under(item: &Listed, zone: &Zone, at: Timestamp) -> String {
    let room = u16::try_from(WIDTH - INDENT.len()).unwrap_or(u16::MAX);
    let lines = match item {
        Listed::Item(item) => {
            let mut lines = needs::said(item, room);
            lines.extend(needs::noted(&needs::notes(item, zone, at), room));
            lines.extend(needs::attach(item, room));
            lines
        }
        Listed::Unread(item) => needs::noted(&needs::unread_notes(item, zone, at), room),
    };
    lines
        .into_iter()
        .map(|line| format!("{INDENT}{line}\n"))
        .collect()
}

/// The text of the inbox: its items, then `waiting`, the sessions that wait and that no item names,
/// with the names of `names` and the times of day in `zone`, below `said`, what the installation says of
/// the sanitizer.
pub fn render_items(
    page: &ListedPage,
    waiting: &SessionPage,
    names: &Names,
    zone: &Zone,
    said: &str,
) -> String {
    if page.items.is_empty() && waiting.items.is_empty() {
        return empty(said, true);
    }
    let mut table = Table::new(COLUMNS);
    for item in &page.items {
        table.row(match item {
            Listed::Item(item) => item_cells(item, names, page.at),
            Listed::Unread(item) => unread_cells(item, names, page.at),
        });
    }
    for session in &waiting.items {
        table.row(waiting_cells(session, names, page.at, "-".to_owned()));
    }
    let mut text = said.to_owned();
    for (place, row) in table.render(WIDTH).lines().enumerate() {
        text.push_str(row);
        text.push('\n');
        match page.items.get(place) {
            Some(item) => text.push_str(&under(item, zone, page.at)),
            // Behind a page that was cut, an item may name the session.
            None if page.next.is_none() => {
                text.push_str(&format!("{INDENT}{}\n", needs::ELSEWHERE));
            }
            None => {}
        }
    }
    if page.next.is_some() || waiting.next.is_some() {
        text.push_str(MORE);
        text.push('\n');
    }
    text
}

/// The sessions that wait on an item of `page`: an open one, or an answered one, which the list gives only
/// while its session may wait on it still. The session of an item that a rule took may wait again while the
/// person may still overturn it, so that one names none.
fn named(page: &ListedPage) -> BTreeSet<SessionId> {
    page.items
        .iter()
        .map(|item| match item {
            Listed::Item(item) => (item.state, item.session),
            Listed::Unread(item) => (item.state, item.session),
        })
        .filter(|(state, _)| matches!(state, ItemState::Open | ItemState::Answered))
        .filter_map(|(_, session)| session)
        .collect()
}

/// The run of an item, where it has one.
fn run_of(item: &Listed) -> Option<RunId> {
    match item {
        Listed::Item(item) => item.run,
        Listed::Unread(item) => item.run,
    }
}

/// The page of `inbox.list` as the daemon gave it, with the member [`WAITING`]: the page of the
/// sessions, as the daemon gave it, without those that an item names.
fn with_waiting(mut inbox: Value, mut sessions: Value, named: &BTreeSet<SessionId>) -> Value {
    if let Some(items) = sessions.get_mut("items").and_then(Value::as_array_mut) {
        items.retain(|view| {
            view.pointer("/session/id")
                .and_then(Value::as_str)
                .and_then(|id| id.parse::<SessionId>().ok())
                .is_none_or(|id| !named.contains(&id))
        });
    }
    if let Some(members) = inbox.as_object_mut() {
        members.insert(WAITING.to_owned(), sessions);
    }
    inbox
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    let limit = ("limit", Paging::MOST.to_string());
    let inbox = look
        .serves(Resource::Inbox)
        .then(|| look.get::<ListedPage>("inbox.list", "/v1/inbox", core::slice::from_ref(&limit)));
    let params = [("needs_you", "true".to_owned()), limit];
    let sessions = match look.get::<SessionPage>("sessions.list", "/v1/sessions", &params) {
        Ok(page) => page,
        Err(fault) => return call.fault(&fault),
    };
    let installation = &look.installation.typed;
    let apart = if parsed.json() {
        cockpit::Apart::default()
    } else {
        cockpit::apart(look)
    };
    let said = cockpit::above(installation, apart, sessions.typed.at, call.out.style);
    match inbox {
        None => {
            if parsed.json() {
                return super::out::shown(call.out.json(&sessions.raw));
            }
            match Names::of(look, &sessions.typed.items, false) {
                Ok(names) => {
                    let text = render(&sessions.typed, &names, true, &said);
                    super::out::shown(call.out.text(&text))
                }
                Err(fault) => call.fault(&fault),
            }
        }
        // The sessions that wait are shown, and the failure is said: a list with no row says
        // nothing of itself, since the items were not read.
        Some(Err(fault)) => {
            if !parsed.json() {
                let text = waiting_text(look, &sessions.typed, &said);
                if !text.is_empty() {
                    let code = super::out::shown(call.out.text(&text));
                    if code != Code::Done {
                        return code;
                    }
                }
            }
            call.fault(&fault)
        }
        Some(Ok(inbox)) => {
            let named = named(&inbox.typed);
            if parsed.json() {
                let value = with_waiting(inbox.raw, sessions.raw, &named);
                return super::out::shown(call.out.json(&value));
            }
            let mut waiting = sessions.typed;
            waiting
                .items
                .retain(|view| !named.contains(&view.session.id));
            let runs = inbox
                .typed
                .items
                .iter()
                .filter_map(run_of)
                .chain(waiting.items.iter().map(|view| view.run));
            let zone = Zone::or_utc(&look.installation.typed.zone);
            match Names::of_runs(look, runs) {
                Ok(names) => super::out::shown(call.out.text(&render_items(
                    &inbox.typed,
                    &waiting,
                    &names,
                    &zone,
                    &said,
                ))),
                Err(fault) => call.fault(&fault),
            }
        }
    }
}

/// The list of the sessions that wait with no number below `said`, what the installation says of the
/// sanitizer, or that alone where none waits or their names were not had either.
fn waiting_text(look: &Look<'_>, page: &SessionPage, said: &str) -> String {
    let named = (!page.items.is_empty()).then(|| Names::of(look, &page.items, false));
    match named {
        Some(Ok(names)) => render(page, &names, false, said),
        _ => said.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_api::contract::inbox::InboxPage;
    use hive_core::event::EventId;
    use hive_core::id::PersonId;
    use hive_testkit::mock_api::{self, MockApi};
    use hive_testkit::runner::home::Home;
    use serde_json::json;

    use super::*;
    use crate::cli::events::testing::{mock, ran};
    use crate::cli::look::fake::{self, Fake, after, id, one, page, run_view, session};
    use crate::cli::out::text::width_of;
    use crate::daemon::placing::lost::Told;

    /// What stands below what the installation says, where no session waits and the daemon gives no inbox.
    const BELOW_NO_INBOX: &str = "No session waits for you. The daemon gives no inbox now, as while steer is off,\nso an item may wait that is not shown here.\n";

    /// An open question `n` with the number `number`, raised four minutes before the answer, of no
    /// session, with the members of `more` in the place of its own.
    fn item(n: u16, number: u32, more: Value) -> Value {
        let mut item = json!({
            "item": id::<hive_core::needs::NeedsYouId>(n), "number": number,
            "kind": {"kind": "question"}, "question": format!("sha256:{}", "a".repeat(64)),
            "options": [], "recommended": null, "deadline": null, "raised_at": after(-4),
            "project": null, "run": null, "agent": null, "session": null, "state": ItemState::Open,
            "answer": null, "aside_until": null, "blocked": 0, "cold_at": null,
            "late_costs": null, "unpriced": false, "way": {"kind": "session"}, "rule_takes": null,
        });
        for (name, value) in more.as_object().expect("the members are an object") {
            item[name] = value.clone();
        }
        item
    }

    /// The members of an item that the session `n` of the agent `agent` of the run 1 raised.
    fn raised_by(n: u16, agent: u16) -> Value {
        json!({
            "session": id::<SessionId>(n),
            "agent": id::<hive_core::id::AgentId>(agent),
            "run": id::<hive_core::id::RunId>(1),
        })
    }

    /// The words of a text.
    fn words(text: &str) -> Value {
        json!({"text": text, "cut": false})
    }

    /// A daemon with the run `shop/export` of the agents `coordinator` (11) and `developer` (12),
    /// whose sessions 21 and 22 wait.
    fn two_wait() -> Fake {
        let tree = json!({
            "run": run_view(1, "export", "shop", 5, (1_000, 0), 2, 2, None),
            "agents": [
                fake::agent_view(11, 1, "coordinator"),
                fake::agent_view(12, 1, "developer"),
            ],
            "sessions": [],
        });
        Fake::new()
            .with(
                "/v1/sessions",
                page(json!([
                    session(21, (1, 11), "waiting", Some(15), None),
                    session(22, (1, 12), "waiting", Some(15), None),
                ])),
            )
            .with(
                &format!("/v1/runs/{}", id::<hive_core::id::RunId>(1)),
                one(tree),
            )
    }

    #[test]
    fn the_items_stand_in_the_order_of_the_inbox_and_then_the_sessions_that_none_names() {
        let fake = two_wait().with(
            "/v1/inbox",
            page(json!([
                item(31, 7, json!({"kind": {"kind": "plan"}})),
                item(32, 2, raised_by(22, 12)),
            ])),
        );
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let rows: Vec<&str> = text
            .lines()
            .filter(|line| !line.starts_with(INDENT))
            .collect();
        assert_eq!(
            rows,
            [
                " 7  Hive                      plan       4m",
                " 2  developer    shop/export  question   4m",
                " -  coordinator  shop/export  waiting   <1m  cold in 15m",
            ]
        );
        assert!(
            text.ends_with("cold in 15m\n    cannot be answered here\n"),
            "{text}"
        );
        let (code, printed, _) = fake::ran(&fake, &["inbox", "--json"]);
        assert_eq!(code, Code::Done);
        let value: Value = serde_json::from_str(&printed).expect("one line of JSON");
        assert_eq!(value["items"].as_array().map(Vec::len), Some(2));
        let waiting: SessionPage =
            serde_json::from_value(value[WAITING].clone()).expect("a page of sessions");
        assert_eq!(
            waiting
                .items
                .iter()
                .map(|view| view.session.id)
                .collect::<Vec<_>>(),
            [id::<SessionId>(21)],
            "the session that no item names, once, and not the one that an item names"
        );
    }

    #[test]
    fn behind_a_page_of_the_inbox_that_was_cut_nothing_is_said_of_the_answer_of_a_session() {
        let mut cut = page(json!([item(32, 2, raised_by(22, 12))]));
        cut["next"] = json!("page-2");
        let (code, text, _) = fake::ran(&two_wait().with("/v1/inbox", cut), &["inbox"]);
        assert_eq!(code, Code::Done);
        assert!(
            text.contains("coordinator") && !text.contains(needs::ELSEWHERE),
            "{text}"
        );
        assert!(text.ends_with(&format!("{MORE}\n")), "{text}");
    }

    #[test]
    fn an_inbox_that_does_not_read_is_said_and_the_sessions_that_wait_are_shown_with_no_number() {
        let fake = two_wait().refusing("/v1/inbox", 500, "internal");
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!(code, Code::Failed);
        assert!(errors.contains("500 internal"), "{errors}");
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(
            text.lines()
                .all(|line| line.trim_start().starts_with("-  ")),
            "a number here would be that of an item: {text}"
        );
        // With nothing that waits the list is not said to be empty, and the JSON is none.
        let fake = Fake::new().refusing("/v1/inbox", 500, "internal");
        for line in [&["inbox"][..], &["inbox", "--json"]] {
            let (code, text, errors) = fake::ran(&fake, line);
            assert_eq!((code, text.as_str()), (Code::Failed, ""), "{line:?}");
            assert!(errors.contains("500 internal"), "{errors}");
        }
    }

    /// The sanitizer that is closed, and the secrets to rotate, stand above the rows, also where the inbox does not
    /// read or is not served, in the words of the status. Below them nothing else needs the person, but where the daemon gives
    /// no inbox: an item may wait there that nobody sees. The JSON holds what it held.
    #[test]
    fn what_the_sanitizer_asks_of_the_person_stands_first_and_then_nothing_else_needs_them() {
        let closed = json!({"since": after(-62), "why": "the vault is away"});
        let rotate = json!({"count": 1, "first": [{"handle": "vault:acme/shop"}]});
        let says_closed = " Sanitizer closed 1h02m, no body stored: make the vault answer (hive doctor).\n Why: the vault is away\n";
        let says_rotate = " Rotate vault:acme/shop: hive secrets rotated <handle>, once the source has a\n new value. This line goes when it is rotated.\n";
        for (state, said) in [
            (json!({"closed": closed}), says_closed.to_owned()),
            (json!({"rotate": rotate}), says_rotate.to_owned()),
            (
                json!({"closed": closed, "rotate": rotate}),
                format!("{says_closed}{says_rotate}"),
            ),
        ] {
            let of = |fake: Fake, serves: bool| {
                let mut installation = fake::installation("UTC");
                installation["sanitizer"] = state.clone();
                if !serves {
                    let all = installation["serves"].as_array_mut().expect("a list");
                    all.retain(|resource| resource != "inbox");
                }
                fake.with("/v1/installation", installation)
            };
            for serves in [true, false] {
                let (code, text, errors) = fake::ran(&of(Fake::new(), serves), &["inbox"]);
                assert_eq!((code, errors.as_str()), (Code::Done, ""));
                let below = if serves {
                    "Nothing else needs you.\n"
                } else {
                    BELOW_NO_INBOX
                };
                assert_eq!(text, format!("{said}{below}"), "{serves}");
                let (_, plain, _) = fake::ran(&two_wait(), &["inbox"]);
                let (code, text, _) = fake::ran(&of(two_wait(), true), &["inbox"]);
                assert_eq!((code, text), (Code::Done, format!("{said}{plain}")));
                assert!(plain.lines().count() > 1, "{plain}");
            }
            for (fake, rows) in [(Fake::new(), 0), (two_wait(), 2)] {
                let fake = of(fake, true).refusing("/v1/inbox", 500, "internal");
                let (code, text, errors) = fake::ran(&fake, &["inbox"]);
                assert_eq!(code, Code::Failed, "{errors}");
                let below = text.strip_prefix(&said).unwrap_or_else(|| panic!("{text}"));
                assert_eq!(below.lines().count(), rows, "{text}");
                assert!(!below.contains("needs you"), "it was not read: {text}");
            }
            for fake in [Fake::new, two_wait] {
                let json = |fake: Fake| fake::ran(&fake, &["inbox", "--json"]);
                assert_eq!(json(of(fake(), true)), json(fake()));
            }
        }
        let (_, text, _) = fake::ran(&Fake::new(), &["inbox"]);
        assert_eq!(text, "Nothing needs you.\n");
    }

    /// The whole output while the only thing that waits is an event that no command names: what ends it stands there, and no
    /// command that names none. With no inbox it says that an item may wait too.
    #[test]
    fn the_inbox_says_how_an_event_that_nothing_names_ends_with_and_without_the_items() {
        for serves in [true, false] {
            let mut installation = fake::installation("UTC");
            installation["unknown_events"] = json!(1);
            if !serves {
                let all = installation["serves"].as_array_mut().expect("a list");
                all.retain(|resource| resource != "inbox");
            }
            let list = json!({
                "held": 1, "accepted": 0, "unlisted": 1, "hidden": 0, "rows": [], "indexes": [],
            });
            let fake = (Fake::new().with("/v1/installation", installation))
                .with("/v1/unknown-events", one(list));
            let (code, text, errors) = fake::ran(&fake, &["inbox"]);
            assert_eq!((code, errors.as_str()), (Code::Done, ""));
            let below = if serves {
                "Nothing else needs you.\n"
            } else {
                BELOW_NO_INBOX
            };
            assert_eq!(
                text,
                format!(
                    " What one event of Hive's log said is lost, and it may have been a stop or a\n limit of yours. `hive db accept` cannot name it, so nobody can accept it, and\n Hive goes on asking until a backup from before the damage is back. `hive db\n accept`, at a terminal of yours, says how the backup is taken back. Meanwhile\n Hive starts nothing on its own, and a launch needs your yes.\n{below}"
                )
            );
        }
    }

    /// How many events of the log are lost stands above the rows, below what is said of the sanitizer and without
    /// it, also where nothing waits or the inbox does not read. Nothing is said of the log where each is known.
    #[test]
    fn the_inbox_says_first_how_many_events_of_the_log_are_lost() {
        let of = |fake: Fake, closed: bool, unknown: Option<u32>| {
            let mut installation = fake::installation("UTC");
            if closed {
                installation["sanitizer"] =
                    json!({"closed": {"since": after(-62), "why": "the vault is away"}});
            }
            if let Some(unknown) = unknown {
                installation["unknown_events"] = json!(unknown);
            }
            fake::ran(&fake.with("/v1/installation", installation), &["inbox"]).1
        };
        let events = core::num::NonZeroU64::new(2).expect("a number");
        let says = format!(
            "{} Meanwhile Hive starts nothing on its own, and a launch needs your yes.",
            crate::enforce::launch::lost(Told::new(events, 0).into())
        );
        assert!(
            says.starts_with("What 2 events of Hive's log said is lost, and a stop or a limit")
        );
        for closed in [false, true] {
            for (fake, rows) in [
                (Fake::new as fn() -> Fake, "Nothing else needs you.\n"),
                (two_wait, ""),
                (|| two_wait().refusing("/v1/inbox", 500, "internal"), ""),
            ] {
                let known = of(fake(), closed, None);
                assert!(!known.contains("Hive's log"), "{known}");
                let lost = of(fake(), closed, Some(2));
                let above = if closed {
                    " Why: the vault is away\n"
                } else {
                    ""
                };
                let (sanitizer, below) = match known.split_once(above).filter(|_| closed) {
                    Some((said, below)) => (format!("{said}{above}"), below.to_owned()),
                    None => (String::new(), known),
                };
                let said = lost.strip_prefix(&sanitizer).expect("the sanitizer first");
                let words = said.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(words.starts_with(&says), "{lost}");
                let below = if rows.is_empty() { &below } else { rows };
                assert!(said.ends_with(below), "{lost}");
            }
        }
    }

    #[test]
    fn a_daemon_that_does_not_serve_the_inbox_is_not_asked_for_it() {
        let mut installation = fake::installation("UTC");
        installation["serves"]
            .as_array_mut()
            .expect("a list")
            .retain(|resource| resource != "inbox");
        let fake = two_wait().with("/v1/installation", installation);
        let (code, text, _) = fake::ran(&fake, &["inbox"]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            text,
            " 1  coordinator  shop/export  waiting  <1m  cold in 15m\n \
             2  developer    shop/export  waiting  <1m  cold in 15m\n"
        );
        assert!(
            !fake
                .asked()
                .iter()
                .any(|target| target.starts_with("/v1/inbox")),
            "{:?}",
            fake.asked()
        );
    }

    #[test]
    fn an_item_says_its_words_and_where_it_stands_under_its_row() {
        let evil = "Which way?\u{1b}[2J\n 9  Hive  plan 1m";
        let said = json!({
            "question": words(evil),
            "options": [
                {"text": words("Keep it"), "then": words("Nothing moves.")},
                {"text": words(&"w ".repeat(100)), "then": null},
            ],
            "answer": words("Keep it, and say so."),
        });
        let body = format!("sha256:{}", "b".repeat(64));
        let option = json!({"text": body, "then": body});
        let more = json!({
            "options": [option, option], "recommended": 0, "said": said, "blocked": 3,
            "aside_until": after(20),
        });
        let fake = Fake::new().with("/v1/inbox", page(json!([item(31, 1, more)])));
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[1..8],
            [
                "    Words of this item are missing here. Do not answer before you have read the",
                "    whole.",
                "    | Which way?\\u{1b}[2J",
                "    |  9  Hive  plan 1m",
                "    1. recommended",
                "       | Keep it",
                "       then | Nothing moves.",
            ],
            "{text}"
        );
        assert!(
            lines[8].starts_with("    2. | w w") && lines[9].starts_with("       :  w w"),
            "{text}"
        );
        assert!(
            lines.contains(&format!("       then {}", needs::NO_THEN).as_str()),
            "{text}"
        );
        assert_eq!(
            lines[lines.len() - 2..],
            [
                "    answered | Keep it, and say so.",
                "    put aside until 08:20, 3 blocked",
            ],
            "{text}"
        );
        assert!(lines.iter().all(|line| width_of(line) <= WIDTH), "{text}");
        assert!(
            !text
                .chars()
                .any(|character| character != '\n' && super::super::out::text::moves(character)),
            "{text:?}"
        );
    }

    /// An item whose answer may not have reached its session says that it was answered and how far that came.
    /// Its session waits on it, so it does not stand a second time as one that nobody can answer here.
    #[test]
    fn an_answered_item_says_how_far_its_answer_came_and_its_session_stands_once() {
        let mut sent = raised_by(22, 12);
        sent["state"] = json!("answered");
        sent["answer"] = json!({
            "event": id::<EventId>(40), "at": after(-1),
            "by": {"kind": "person", "person": id::<PersonId>(41)},
            "choice": 0, "went": {"kind": "not_reached"},
        });
        let items = json!([item(31, 7, json!({})), item(32, 2, sent)]);
        let fake = two_wait().with("/v1/inbox", page(items));
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert!(
            text.contains(
                "    answered with option 1, not in the session yet, and given again by itself\n"
            ),
            "{text}"
        );
        let numbers: Vec<_> = text
            .lines()
            .filter(|line| !line.starts_with(INDENT))
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        assert_eq!(numbers, ["7", "2", "-"], "its session stands once: {text}");
    }

    /// An item of a kind that this build does not know stands in its place, and takes no other.
    #[test]
    fn an_item_that_does_not_read_is_one_row_that_says_so() {
        let mut newer = raised_by(22, 12);
        newer["kind"] = json!({"kind": "new_kind"});
        let items = json!([item(31, 7, json!({})), item(32, 2, newer)]);
        let fake = two_wait().with("/v1/inbox", page(items));
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert!(
            text.contains(
                " 2  developer    shop/export  not known   4m\n    \
                 this build does not read an item of the kind new_kind, so nothing of what it\n"
            ),
            "{text}"
        );
        let numbers: Vec<_> = text
            .lines()
            .filter(|line| !line.starts_with(INDENT))
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        assert_eq!(numbers, ["7", "2", "-"], "its session stands once: {text}");
    }

    /// One that was answered says so, and that nobody knows how far that came. Its session waits on it, so it
    /// stands there alone.
    #[test]
    fn an_answered_item_that_does_not_read_says_to_look_at_its_session_which_stands_once() {
        let mut newer = raised_by(22, 12);
        newer["kind"] = json!({"kind": "new_kind"});
        newer["state"] = json!("answered");
        let items = json!([item(31, 7, json!({})), item(32, 2, newer)]);
        let fake = two_wait().with("/v1/inbox", page(items));
        let (code, text, errors) = fake::ran(&fake, &["inbox"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let note =
            "answered, and how far that came is not known to this build, so look at the session";
        assert!(flat.contains(note), "{text}");
        let numbers: Vec<_> = text
            .lines()
            .filter(|line| !line.starts_with(INDENT))
            .filter_map(|line| line.split_whitespace().next())
            .collect();
        assert_eq!(numbers, ["7", "2", "-"], "its session stands once: {text}");
    }

    /// A terminal that alone answers an item is reached by the command under its row.
    #[test]
    fn an_item_that_its_terminal_answers_shows_the_command_that_attaches() {
        let way = json!({"kind": "attach", "harness_session": null, "command": "claude attach 7"});
        let items = json!([item(31, 7, json!({"way": way}))]);
        let fake = Fake::new().with("/v1/inbox", page(items));
        let (_, text, _) = fake::ran(&fake, &["inbox"]);
        assert!(
            text.ends_with(
                "    cannot be answered here\n    to attach to it:\n    | claude attach 7\n"
            ),
            "{text}"
        );
    }

    #[test]
    fn words_that_the_api_cut_are_said_to_be_cut_before_them() {
        let said = json!({
            "question": {"text": "rm -r build", "cut": true},
            "options": [{"text": words("Allow"), "then": null}],
            "answer": null,
        });
        let body = format!("sha256:{}", "b".repeat(64));
        let option = json!({"text": body, "then": body});
        let more = json!({"options": [option], "said": said});
        let fake = Fake::new().with("/v1/inbox", page(json!([item(31, 1, more)])));
        let (code, text, _) = fake::ran(&fake, &["inbox"]);
        assert_eq!(code, Code::Done);
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let at = |part: &str| flat.find(part).unwrap_or_else(|| panic!("{part}: {text}"));
        assert!(
            at(needs::PARTIAL) < at("rm -r build cut here: the question goes on"),
            "{text}"
        );
        assert!(
            at("rm -r build cut here: the question goes on") < at("1. | Allow"),
            "{text}"
        );
    }

    /// The session of an item that a rule took may wait again, and is then a row of its own.
    #[test]
    fn a_session_is_not_lost_behind_its_item_that_a_rule_took() {
        let of = |state: ItemState| {
            let session = "01b8eec3-8040-74d5-907d-13a4b93e5f9f";
            let value = page(json!([item(
                31,
                1,
                json!({"state": state, "session": session})
            )]));
            named(&serde_json::from_value(value).expect("a page of items")).len()
        };
        assert_eq!((of(ItemState::Open), of(ItemState::Taken)), (1, 0));
    }

    /// Of a server that gives an answered item of each word that keeps one in the list, every row says that
    /// it was answered and how far that came.
    #[test]
    fn each_answered_item_of_the_mock_says_how_far_its_answer_came() {
        let home = Home::new("cli").expect("a home of the test");
        let folder = hive_testkit::golden::logs().join("permission");
        let mut options =
            mock_api::Options::new(folder, home.folder().to_path_buf(), mock_api::draw());
        options.answers = true;
        let _api = MockApi::start(options).expect("the mock server starts");
        let (code, printed, errors) = ran(&["inbox", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let listed: InboxPage = serde_json::from_str(&printed).expect("a page of items");
        let (_, text, _) = ran(&["inbox"], home.folder());
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let answered = |item: &&InboxItemView| item.state == ItemState::Answered;
        let said: BTreeSet<&str> = (listed.items.iter().filter(answered))
            .filter_map(|item| needs::went(item.answer.as_ref()?))
            .collect();
        assert_eq!(said.len(), 6, "{said:?}");
        for said in said {
            assert_eq!(flat.matches(said).count(), 1, "{said}: {text}");
        }
        assert_eq!(flat.matches(" answered with option ").count(), 6, "{text}");
    }

    /// The mock serves the inbox, so the rows are its items, and after them the sessions that wait
    /// and that none of them names.
    #[test]
    fn the_inbox_of_a_golden_log_loses_no_wait_and_lists_none_twice() {
        let (mut items, mut others) = (0, 0);
        for log in [
            "permission",
            "project-moved",
            "cache",
            "export-214",
            "ep-8-plan",
        ] {
            let home = Home::new("cli").expect("a home of the test");
            let _api = mock(log, home.folder());
            let (code, printed, errors) = ran(&["inbox", "--json"], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{log}: {errors}");
            let value: Value = serde_json::from_str(&printed).expect("one line of JSON");
            let listed: ListedPage =
                serde_json::from_value(value.clone()).expect("a page of items");
            let inbox: InboxPage = serde_json::from_value(value.clone()).expect("a page of items");
            let waiting: SessionPage =
                serde_json::from_value(value[WAITING].clone()).expect("a page of sessions");
            let named = named(&listed);
            assert!(
                waiting
                    .items
                    .iter()
                    .all(|view| view.needs_you() && !named.contains(&view.session.id)),
                "{log}: what waits and has no item"
            );
            let (code, text, errors) = ran(&["inbox"], home.folder());
            assert_eq!(code, ExitCode::SUCCESS, "{log}: {errors}");
            let rows: Vec<&str> = text
                .lines()
                .filter(|line| !line.starts_with(INDENT))
                .collect();
            if inbox.items.is_empty() && waiting.items.is_empty() {
                assert_eq!(text, format!("{NOTHING}\n"), "{log}");
                continue;
            }
            assert_eq!(
                rows.len(),
                inbox.items.len() + waiting.items.len(),
                "{log}: {text}"
            );
            for (row, item) in rows.iter().zip(&inbox.items) {
                assert!(
                    row.trim_start().starts_with(&format!("{}  ", item.number)),
                    "{log}: the number that the inbox gave: {row}"
                );
                assert!(row.contains(needs::kind(&item.kind)), "{log}: {row}");
            }
            for (row, view) in rows[inbox.items.len()..].iter().zip(&waiting.items) {
                assert!(
                    row.trim_start().starts_with('-') && row.contains(state(view)),
                    "{log}: {row}"
                );
            }
            assert_eq!(
                text.matches(needs::ELSEWHERE).count(),
                waiting.items.len(),
                "{log}: {text}"
            );
            for line in text.lines() {
                assert!(width_of(line) <= WIDTH, "{log}: {line}");
            }
            items += inbox.items.len();
            others += waiting.items.len();
        }
        assert!(
            items >= 1 && others >= 1,
            "{items} items and {others} sessions with none"
        );
    }
}
