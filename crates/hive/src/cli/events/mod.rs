//! `hive events`: the log, one line for each event, and `--follow` for each event as it comes.
//!
//! ```text
//! 2030-01-07T08:00:01Z  turn.started               run 019af463  session 019af464
//! 2030-01-07T08:00:41Z  tool.finished              run 019af463  session 019af464
//! 2030-01-07T08:01:00Z  (unread: data)             run 019af463
//! --after store.7 goes on from here.
//! ```
//!
//! A line says when the event happened, to the second in UTC, its kind, and the run and the session
//! or the agent that it belongs to, each by the first eight characters of its id. An event that the
//! daemon keeps unread says why in place of its kind, `(unread: <part>)`, with what its text
//! states. In a read narrowed to projects, an event that left the narrowing is `(left)` with its
//! id, and an item of a state of a later revision `(other)`. An item that comes `again` is printed
//! again: it takes the place of the one of its id.
//!
//! Without `--follow` it prints a page of `GET /v1/events` after `--after`, or from the start of
//! the log, in the order of the log, and its last line says the cursor to go on from: the `next` of
//! the page, or where the page read to the newest event, the cursor of the log then, after which
//! `--follow` misses nothing, the cursor whole, since a cut one names no place. `--run`, `--session` and `--kind` narrow as the API does, a run named
//! by its id or its name ([`Look::run`]) and a session as `look::named` reads it. With `--json` it prints the page as the daemon gave it.
//!
//! With `--follow` it reads the live stream ([`follow`]). Its JSON is one line for each frame of
//! the contract that carries data, `{"data":<item>,"frame":"event"}`, `{"data":<caught up>,
//! "frame":"caught_up"}` or `{"data":<reset>,"frame":"reset"}`, the names in the order of their
//! letters as every JSON of the command line, each `data` by the schema of its frame in the
//! document of the API (`x-hive-frames`).
//!
//! `--after` is held to the grammar of a cursor by the engine of the words, before the look opens
//! (`Value::reads`), and a word that is none ends the command with 2 whether or not a daemon runs.

pub mod follow;

use std::fmt::Display;

use hive_api::contract::cursor::Cursor;
use hive_api::contract::live::{EventItem, EventPage, UnreadPart};
use hive_core::event::ReadEvent;
use hive_core::time::Timestamp;

use super::code::Code;
use super::look::{Look, named};
use super::out::text::{WIDTH, cut, printable, width_of};
use super::words::{Call, Command, Kind, Run, Value, Word};
use follow::Follower;

/// The command.
pub const COMMAND: Command = Command {
    name: "events",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "The log of events, and with --follow each one as it comes.",
    words: &[
        Word {
            name: "--follow",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints each event as it comes, until it is stopped.",
        },
        Word {
            name: "--after",
            value: Value::Cursor,
            many: false,
            required: false,
            about: "Starts after this cursor: from the start, or the newest with --follow.",
        },
        Word {
            name: "--run",
            value: Value::Run,
            many: false,
            required: false,
            about: "Shows the events of one run, by its id or its name.",
        },
        Word {
            name: "--session",
            value: Value::Session,
            many: false,
            required: false,
            about: "Shows the events of one session, by its id or the name of its run.",
        },
        Word {
            name: "--kind",
            value: Value::Text("kind"),
            many: false,
            required: false,
            about: "Shows the events of these kinds or families, split at commas.",
        },
        Word {
            name: "--limit",
            value: Value::Count {
                least: 1,
                most: 1000,
            },
            many: false,
            required: false,
            about: "Shows at most this many, 100 where it is not given.",
        },
    ],
    clashes: &[("--follow", "--limit")],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The routes that it asks: the page, or the stream, and the run and the session of a name.
pub const ASKS: &[&str] = &["events.list", "events.live", "runs.list", "sessions.list"];

/// The columns of the kind of an event in a line: the longest name of a kind that this build knows.
/// A longer name, of a later build, is cut.
pub const KIND_COLUMNS: usize = 25;

/// The characters of an id in a line: the first eight.
pub const ID_CHARACTERS: usize = 8;

/// The text of a page of events, one line each, within 80 columns, and a last line that says the
/// cursor to go on from, never cut, since a cut cursor names no place: the daemon's take a few
/// columns, and the grammar allows 128.
pub fn render(page: &EventPage) -> String {
    let mut text = String::new();
    for item in &page.items {
        text.push_str(&line(item));
        text.push('\n');
    }
    let after = page.next.as_ref().unwrap_or(&page.cursor);
    text.push_str(&format!("--after {} goes on from here.\n", after.as_str()));
    text
}

/// The line of one item, within 80 columns and without its line feed: the time, the kind, and the
/// run and the session or the agent.
pub fn line(item: &EventItem) -> String {
    let (at, kind, ids) = match item {
        EventItem::Read { event, .. } => match event.read() {
            Ok(ReadEvent::Read(event)) => (
                Some(event.at),
                event.data.name().to_owned(),
                [
                    event.run.map(|run| ("run", short(run))),
                    event
                        .session
                        .map(|session| ("session", short(session)))
                        .or_else(|| event.agent.map(|agent| ("agent", short(agent)))),
                ],
            ),
            Ok(ReadEvent::Unread(unread)) => {
                let stated = unread.stated();
                (
                    stated.at,
                    stated
                        .kind
                        .as_ref()
                        .map_or_else(|| "(unread)".to_owned(), |kind| kind.as_str().to_owned()),
                    [
                        stated.run.map(|run| ("run", short(run))),
                        stated
                            .session
                            .map(|session| ("session", short(session)))
                            .or_else(|| stated.agent.map(|agent| ("agent", short(agent)))),
                    ],
                )
            }
            Err(_) => (None, "(no event)".to_owned(), [None, None]),
        },
        EventItem::Unread { unread, .. } => (
            unread.at,
            format!("(unread: {})", part(unread.why)),
            [
                unread.run.map(|run| ("run", short(run))),
                unread
                    .session
                    .map(|session| ("session", short(session)))
                    .or_else(|| unread.agent.map(|agent| ("agent", short(agent)))),
            ],
        ),
        EventItem::Left { id, .. } => (
            None,
            "(left)".to_owned(),
            [Some(("event", short(id.0))), None],
        ),
        EventItem::Other { .. } => (None, "(other)".to_owned(), [None, None]),
    };
    let kind = cut(&kind, KIND_COLUMNS);
    let mut line = format!(
        "{:<20}  {kind}{}",
        at.map(second).unwrap_or_default(),
        " ".repeat(KIND_COLUMNS - width_of(&kind)),
    );
    for (what, id) in ids.into_iter().flatten() {
        line.push_str(&format!("  {what} {id}"));
    }
    cut(line.trim_end(), WIDTH).trim_end().to_owned()
}

/// A time to the second, in UTC: `2030-01-07T08:00:01Z`.
pub fn second(at: Timestamp) -> String {
    let text = at.to_string();
    match text.get(..19) {
        Some(head) if text.len() > 20 => format!("{head}Z"),
        _ => text,
    }
}

/// The first characters of an id, as a line of the command line names a run, a session, an agent
/// or an event: `019af463`.
pub fn short(id: impl Display) -> String {
    id.to_string().chars().take(ID_CHARACTERS).collect()
}

/// The word of the part of an event that the daemon's build cannot read.
fn part(why: UnreadPart) -> &'static str {
    match why {
        UnreadPart::Envelope => "envelope",
        UnreadPart::Kind => "kind",
        UnreadPart::Version => "version",
        UnreadPart::Data => "data",
        UnreadPart::Rule => "rule",
        UnreadPart::Other => "other",
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let (Some(look), parsed) = (call.look, call.parsed) else {
        return Code::Failed;
    };
    // The words held `--after` to the grammar of a cursor before the look opened (the module doc).
    let after = parsed
        .one("--after")
        .and_then(|after| after.parse::<Cursor>().ok());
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
    if let Some(kinds) = parsed.one("--kind") {
        params.push(("kind", kinds.to_owned()));
    }
    if parsed.flag("--follow") {
        let target = look.target("events.live", hive_tui::live::PATH, &params);
        return follow::follow(
            call.home,
            &target,
            Follower::new(after, parsed.json()),
            call.out,
            call.errors,
            &crate::daemon::sources::pause,
        );
    }
    if let Some(after) = after {
        params.push(("after", after.as_str().to_owned()));
    }
    if let Some(limit) = parsed.one("--limit") {
        params.push(("limit", limit.to_owned()));
    }
    match look.get::<EventPage>("events.list", "/v1/events", &params) {
        Ok(page) if parsed.json() => super::out::shown(call.out.json(&page.raw)),
        Ok(page) => super::out::shown(call.out.text(&render(&page.typed))),
        Err(fault) => call.fault(&fault),
    }
}

/// The id of the run that `word` names, as the value of a parameter: its id, or the newest run of
/// its name ([`Look::run`]), or `None` where no run holds the name.
pub(crate) fn named_run(look: &Look<'_>, word: &str) -> Result<Option<String>, super::look::Fault> {
    look.run(word).map(|run| run.map(|run| run.to_string()))
}

/// Says that `word` names no run, and gives the code 4.
pub(crate) fn no_run(call: &mut Call<'_, '_>, word: &str) -> Code {
    let _ = writeln!(
        call.errors,
        "{}: --run names \"{}\", which is no run of this home.",
        call.command(),
        printable(word)
    );
    Code::NotThere
}

/// What the tests of the commands of this lane run on: the mock server of the test kit on a golden
/// log, and a command line run against it.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;
    use std::process::ExitCode;
    use std::time::Duration;

    use hive_testkit::mock_api::{self, MockApi};

    use crate::cli::out::Style;
    use crate::cli::words::Streams;
    use crate::cli::{COMMANDS, run_with};

    /// The mock server on the golden log `log` of the kit, or on its seed log, the whole log
    /// released, in `home`.
    pub(crate) fn mock(log: &str, home: &Path) -> MockApi {
        let folder = if log == "seed" {
            mock_api::logs().join("seed")
        } else {
            hive_testkit::golden::logs().join(log)
        };
        let mut options = mock_api::Options::new(folder, home.to_path_buf(), mock_api::draw());
        options.request = Duration::from_secs(5);
        MockApi::start(options)
            .unwrap_or_else(|why| panic!("the mock server starts on {log}: {why}"))
    }

    /// A command line run in `home` into a pipe: its code, and what it wrote on its standard output
    /// and on its standard error.
    pub(crate) fn ran(words: &[&str], home: &Path) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run_with(
            COMMANDS,
            words,
            Some(home.to_path_buf()),
            &|| Style::PLAIN,
            &mut Streams {
                input: &mut &b""[..],
                output: &mut output,
                errors: &mut errors,
            },
        );
        (
            code,
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&errors).into_owned(),
        )
    }
}

#[cfg(test)]
mod refused;

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_api::contract::cursor::AnyUuid;
    use hive_api::contract::live::UnreadEvent;
    use hive_testkit::mock_api::seed;
    use hive_testkit::runner::home::Home;
    use proptest::prelude::*;
    use serde_json::value::RawValue;

    use super::testing::{mock, ran};
    use super::*;

    fn cursor(n: u32) -> Cursor {
        Cursor::of("store", &n.to_string()).expect("a cursor of the grammar")
    }

    /// The item of the `n`th event of the seed log, from 1.
    fn seeded(n: usize) -> EventItem {
        let text = seed::events()[n - 1].clone();
        let raw = RawValue::from_string(text).expect("an event of the seed is JSON");
        EventItem::of(cursor(1), raw, false)
            .expect("an event of the seed reads")
            .0
    }

    #[test]
    fn an_event_is_one_line_of_its_time_its_kind_and_its_ids() {
        let unread = |kind: Option<&str>, why: UnreadPart| EventItem::Unread {
            cursor: cursor(5),
            again: false,
            unread: Box::new(UnreadEvent {
                id: any(7),
                at: Some(Timestamp::from_unix_millis(1_893_484_801_000).expect("a time")),
                node: None,
                source: None,
                run: Some(
                    "019af463-8f9b-7001-8203-040506070809"
                        .parse()
                        .expect("a run"),
                ),
                agent: None,
                session: None,
                turn: None,
                kind: kind.map(|kind| {
                    hive_core::event::KindName::try_from(kind.to_owned())
                        .expect("a kind of the grammar")
                }),
                version: None,
                why,
                reason: "a reason".to_owned(),
                text: "{}".to_owned(),
            }),
        };
        let pad = |n: usize| " ".repeat(n);
        let cases = [
            (
                seeded(1),
                format!("2026-12-06T09:00:00Z  run.started{}  run 01a24a94", pad(14)),
            ),
            (
                seeded(2),
                format!(
                    "2026-12-06T09:01:00Z  agent.started{}  run 01a24a94  agent 01a24a95",
                    pad(12)
                ),
            ),
            (
                seeded(3),
                format!(
                    "2026-12-06T09:02:00Z  session.started{}  run 01a24a94  session 01a24a96",
                    pad(10)
                ),
            ),
            (
                unread(None, UnreadPart::Data),
                format!(
                    "2030-01-01T08:00:01Z  (unread: data){}  run 019af463",
                    pad(11)
                ),
            ),
            (
                EventItem::Left {
                    cursor: cursor(6),
                    id: any(9),
                },
                format!("{}  (left){}  event 00000000", pad(20), pad(19)),
            ),
            (
                EventItem::Other {
                    cursor: cursor(7),
                    again: true,
                },
                format!("{}  (other)", pad(20)),
            ),
        ];
        for (item, want) in cases {
            assert_eq!(line(&item), want);
        }
        let long = line(&unread(
            Some("a_family_of_a_later_build.with_a_long_kind"),
            UnreadPart::Kind,
        ));
        assert!(
            long.starts_with("2030-01-01T08:00:01Z  (unread: kind)"),
            "a kind is said where the daemon's build reads it: {long}"
        );
    }

    /// An id of any version.
    fn any(n: u32) -> AnyUuid {
        format!("00000000-0000-4000-8000-{n:012x}")
            .parse()
            .expect("a uuid")
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn the_line_of_any_event_fits_80_columns_and_keeps_its_kind_whole(
            event in hive_core::strategy::event_of(hive_core::strategy::data()),
            again in proptest::bool::ANY,
        ) {
            let text = serde_json::value::to_raw_value(&event).expect("an event is written as JSON");
            let (item, _) = EventItem::of(cursor(1), text, again).expect("an event of this build reads");
            let line = line(&item);
            prop_assert!(width_of(&line) <= WIDTH, "{} columns: {line}", width_of(&line));
            prop_assert_eq!(line.trim_end(), line.as_str());
            prop_assert!(
                line.contains(&format!("  {}", event.data.name())),
                "the kind is whole: {line}"
            );
            if let Some(run) = event.run {
                prop_assert!(line.contains(&format!("  run {}", short(run))), "{line}");
            }
        }
    }

    #[test]
    fn the_column_of_the_kind_holds_the_longest_kind_of_this_build() {
        assert_eq!(
            hive_core::event::Data::KINDS
                .iter()
                .map(|kind| width_of(kind))
                .max(),
            Some(KIND_COLUMNS),
            "a kind of this build is never cut, and the column is no wider than its longest"
        );
    }

    #[test]
    fn a_page_says_the_cursor_to_go_on_from_on_its_last_line() {
        let page = |next: Option<Cursor>| EventPage {
            cursor: cursor(9),
            at: Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
            narrowed: None,
            items: vec![seeded(1)],
            next,
        };
        let cut_short = render(&page(Some(cursor(1))));
        assert_eq!(
            cut_short.lines().last(),
            Some("--after store.1 goes on from here.")
        );
        assert_eq!(cut_short.lines().count(), 2);
        assert_eq!(
            render(&page(None)).lines().last(),
            Some("--after store.9 goes on from here."),
            "a page that read to the newest event goes on after the cursor of the log"
        );
    }

    #[test]
    fn a_page_of_the_log_is_printed_and_goes_on_after_its_last_line() {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock("seed", home.folder());
        let (code, json, errors) = ran(&["events", "--limit", "3", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let first: EventPage = serde_json::from_str(&json).expect("the page as the daemon gave it");
        assert_eq!(first.items.len(), 3);
        let next = first.next.expect("the seed log holds more than 3 events");
        let (code, text, errors) = ran(&["events", "--limit", "3"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert_eq!(
            lines[..3],
            first.items.iter().map(line).collect::<Vec<_>>()[..]
        );
        assert_eq!(
            lines[3],
            format!("--after {} goes on from here.", next.as_str())
        );
        let (code, json, errors) = ran(
            &["events", "--after", next.as_str(), "--limit", "2", "--json"],
            home.folder(),
        );
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let second: EventPage = serde_json::from_str(&json).expect("the page after");
        assert!(
            second
                .items
                .iter()
                .all(|item| first.items.iter().all(|before| before.id() != item.id())),
            "the next page goes on after the first"
        );
    }

    #[test]
    fn a_run_is_named_by_its_name_and_a_name_of_no_run_ends_with_4() {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock("seed", home.folder());
        let (code, json, errors) = ran(&["events", "--run", "ep-7", "--json"], home.folder());
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let page: EventPage = serde_json::from_str(&json).expect("a page");
        assert!(
            !page.items.is_empty(),
            "the run ep-7 of the seed has events"
        );
        let (code, _, errors) = ran(&["events", "--run", "no-run-holds-this"], home.folder());
        assert_eq!(code, ExitCode::from(4), "{errors}");
        assert_eq!(
            errors,
            "hive events: --run names \"no-run-holds-this\", which is no run of this home.\n"
        );
    }

    #[test]
    fn a_word_that_is_no_cursor_ends_with_2_and_is_said_printable() {
        let home = Home::new("cli").expect("a home of the test");
        let _api = mock("seed", home.folder());
        for follow in [false, true] {
            let mut words = vec!["events", "--after", "no\u{1b}[2Jcursor"];
            if follow {
                words.push("--follow");
            }
            let (code, output, errors) = ran(&words, home.folder());
            assert_eq!(code, ExitCode::from(2), "--follow {follow}: {errors}");
            assert_eq!(output, "");
            assert_eq!(
                errors.lines().next(),
                Some(
                    "hive events: --after takes a cursor of the log, and \"no\\u{1b}[2Jcursor\" is none."
                ),
                "--follow {follow}: the engine of the words refuses it, and shows the usage"
            );
        }
    }

    /// The cursor to go on from stands whole on the last line, whatever its length within the
    /// grammar of a cursor: a cut cursor names no place.
    #[test]
    fn the_cursor_to_go_on_from_is_never_cut() {
        let cursor = format!("{}.{}", "m".repeat(63), "7".repeat(64));
        for next in [false, true] {
            let mut page = serde_json::json!({
                "cursor": "store.1",
                "at": "2030-01-01T00:00:00.000Z",
                "narrowed": null,
                "items": [],
                "next": null,
            });
            page[if next { "next" } else { "cursor" }] = serde_json::json!(cursor);
            let page: EventPage = serde_json::from_value(page).expect("a page of events");
            assert_eq!(
                render(&page),
                format!("--after {cursor} goes on from here.\n"),
                "the cursor of the {} stands whole",
                if next { "next page" } else { "log" }
            );
        }
    }
}
