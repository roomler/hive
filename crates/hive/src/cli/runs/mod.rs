//! `hive runs`: the runs, newest first, one line each.
//!
//! ```text
//!  #  run        project       took  agents  cost               state
//!  1  ep-7       media        1h00m       2  $0.51              needs you (2)
//!  2  trailer-2  media/clips    13m       1  $0.00 +1 unpriced  met
//!  more: --next p.1893484800000.019af463-8f9b-7001-8203-040506070809
//! ```
//!
//! A run's time is its duration as the answer gives it, to its outcome or to the `at` of the
//! answer, and its state is in the words of the cockpit's runs, with its times in the zone of the
//! installation: a run started by hand whose sessions all ended reads `quiet since 14:02, closes
//! 15:02`, and once it closed `closed 15:02`, and its time stands at the last end of its
//! sessions. `--live` keeps the runs that have
//! not ended, `--ended` those that have. An empty run, in which nothing was asked, is left out,
//! and a line under the rows says how many were; `--empty` shows them too. `--limit` and
//! `--next` page as the API does, and where a
//! page follows, the last line gives its `--next`, to be added to the same words. The token
//! stands whole on that line, since a cut token names no page: the daemon's take some 52 columns,
//! and the API allows 128. With `--json` it prints the page of `GET /v1/runs` as the daemon gave
//! it.

use hive_api::contract::query::EMPTY_FROM;
use hive_api::contract::views::SiftedRuns;
use hive_core::cost::Count;
use hive_tui::page::RunState;
use hive_tui::page::zone::Zone;

use super::code::Code;
use super::look::Look;
use super::look::cockpit::run_word;
use super::out::Style;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The words of a page, which every list of the command line takes.
pub const PAGE: [Word; 2] = [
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
    Word {
        name: "--next",
        value: Value::Next,
        many: false,
        required: false,
        about: "Shows the page that the page before named.",
    },
];

/// The word that shows what belongs to an empty run too, which the lists of runs and of sessions
/// leave out.
pub const EMPTY: Word = Word {
    name: "--empty",
    value: Value::Flag,
    many: false,
    required: false,
    about: "Shows those in which nothing was asked too.",
};

/// The parameter that leaves out what belongs to an empty run, or none where the daemon is of a
/// revision before it, which would refuse it: a daemon that has not started again since hive was
/// brought up to date gives the whole list.
pub fn without_empty(look: &Look<'_>) -> Option<(&'static str, String)> {
    (look.installation.typed.api.revision >= EMPTY_FROM).then(|| ("empty", "false".to_owned()))
}

/// What a list says of the `things` that a page left out because nothing was asked in them, and
/// how they are seen, or nothing where it left none out.
pub fn left_out(count: Option<Count>, thing: &str) -> Option<String> {
    let count = count.map_or(0, Count::get);
    let (things, are) = match count {
        0 => return None,
        1 => (thing.to_owned(), "is"),
        _ => (format!("{thing}s"), "are"),
    };
    Some(format!(
        "{count} {things} in which nothing was asked {are} left out: --empty shows them too."
    ))
}

/// The command.
pub const COMMAND: Command = Command {
    name: "runs",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "The runs, newest first, with their time, cost and state.",
    words: &[
        Word {
            name: "--live",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows the runs that have not ended.",
        },
        Word {
            name: "--ended",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows the runs that have ended.",
        },
        EMPTY,
        PAGE[0],
        PAGE[1],
    ],
    clashes: &[("--live", "--ended")],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The route that it asks.
pub const ASKS: &[&str] = &["runs.list"];

/// The columns of the list.
const COLUMNS: [Column; 7] = [
    Column {
        head: "#",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "run",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "project",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "took",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "agents",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "cost",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "state",
        align: Align::Left,
        shrinks: false,
    },
];

/// The column of the state, which is marked where a run needs the person.
const STATE: usize = 6;

/// The words of a page with no run.
pub const NO_RUN: &str = "No run.";

/// The words of a page with no run that left empty runs out.
const NO_RUN_SHOWN: &str = "No run to show.";

/// The text of a page of runs, within 80 columns, with the times of a state in `zone`.
pub fn render(page: &SiftedRuns, zone: &Zone) -> String {
    render_in(page, zone, Style::PLAIN)
}

/// [`render`], with the marks coloured where `style` colours.
pub fn render_in(page: &SiftedRuns, zone: &Zone, style: Style) -> String {
    let left_out = left_out(page.left_out, "run").map(|said| format!(" {said}\n"));
    if page.items.is_empty() {
        return left_out.map_or_else(
            || format!(" {NO_RUN}\n"),
            |said| format!(" {NO_RUN_SHOWN}\n{said}"),
        );
    }
    let mut table = Table::new(&COLUMNS);
    for (at, view) in page.items.iter().enumerate() {
        let (state, mark) = run_word(RunState::of(view), zone);
        table.row(vec![
            (at + 1).to_string(),
            printable(view.run.name.as_str()).into_owned(),
            printable(&view.project_path).into_owned(),
            figure::span(view.duration),
            view.agents.to_string(),
            figure::money(&view.cost),
            state,
        ]);
        if let Some(mark) = mark {
            table.mark(STATE, mark);
        }
    }
    let mut text = table.render_in(WIDTH, style);
    text.push_str(&left_out.unwrap_or_default());
    if let Some(next) = &page.next {
        text.push_str(&format!(" more: --next {}\n", next.as_str()));
    }
    text
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let mut params: Vec<(&str, String)> = Vec::new();
    if call.parsed.flag("--live") {
        params.push(("ended", "false".to_owned()));
    }
    if call.parsed.flag("--ended") {
        params.push(("ended", "true".to_owned()));
    }
    if !call.parsed.flag("--empty") {
        params.extend(without_empty(look));
    }
    for name in ["--limit", "--next"] {
        if let Some(value) = call.parsed.one(name) {
            params.push((&name[2..], value.to_owned()));
        }
    }
    let zone = Zone::or_utc(&look.installation.typed.zone);
    match look.get::<SiftedRuns>("runs.list", "/v1/runs", &params) {
        Ok(got) => call.show(&got.raw, |style| render_in(&got.typed, &zone, style)),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::spine::RunOutcome;
    use serde_json::json;

    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, ran, run_view};

    /// Three runs, newest first: one live that needs the person, one that met its goal with a
    /// request of unknown cost, one that was stopped.
    fn runs() -> serde_json::Value {
        json!([
            run_view(3, "ep-7", "media", 60, (510_000, 0), 2, 2, None),
            run_view(
                2,
                "trailer-2",
                "media/clips",
                13,
                (0, 1),
                1,
                0,
                Some(RunOutcome::Met)
            ),
            run_view(
                1,
                "teaser-1",
                "media/clips",
                18,
                (0, 0),
                1,
                0,
                Some(RunOutcome::Stopped)
            ),
        ])
    }

    #[test]
    fn runs_are_numbered_newest_first_with_their_time_cost_and_state() {
        let daemon = Fake::new().with("/v1/runs", fake::page(runs()));
        let (code, output, errors) = ran(&daemon, &["runs"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            " #  run        project       took  agents  cost               state\n\
             \x201  ep-7       media        1h00m       2  $0.51              needs you (2)\n\
             \x202  trailer-2  media/clips    13m       1  $0.00 +1 unpriced  met\n\
             \x203  teaser-1   media/clips    18m       1  $0.00              stopped\n"
        );
        assert_eq!(daemon.asked(), ["/v1/installation", "/v1/runs?empty=false"]);
    }

    /// The empty runs are left out and counted, `--empty` asks the whole list, and a daemon of a
    /// revision before the parameter is not asked it.
    #[test]
    fn runs_in_which_nothing_was_asked_are_left_out_and_counted() {
        let mut page = fake::page(runs());
        page["left_out"] = json!(281);
        let daemon = Fake::new().with("/v1/runs", page.clone());
        let (_, output, _) = ran(&daemon, &["runs"]);
        let said = " 281 runs in which nothing was asked are left out: --empty shows them too.";
        assert_eq!(output.lines().last(), Some(said));
        // Beside the page after it as well.
        let token = "p.1893484800000.019af463-8f9b-7001-8203-040506070809";
        page["next"] = json!(token);
        let (_, output, _) = ran(&Fake::new().with("/v1/runs", page.clone()), &["runs"]);
        assert!(
            output.ends_with(&format!("{said}\n more: --next {token}\n")),
            "{output}"
        );
        page["next"] = json!(null);
        page["items"] = json!([]);
        page["left_out"] = json!(1);
        let (_, output, _) = ran(&Fake::new().with("/v1/runs", page), &["runs"]);
        assert_eq!(
            output,
            " No run to show.\n 1 run in which nothing was asked is left out: --empty shows them too.\n"
        );
        let daemon = Fake::new();
        let (_, output, _) = ran(&daemon, &["runs", "--empty"]);
        assert_eq!(output, " No run.\n");
        assert_eq!(daemon.asked(), ["/v1/installation", "/v1/runs"]);
        let mut older = fake::installation("UTC");
        older["api"]["revision"] = json!(super::EMPTY_FROM - 1);
        let daemon = Fake::new().with("/v1/installation", older);
        let (code, ..) = ran(&daemon, &["runs"]);
        assert_eq!(code, Code::Done);
        assert_eq!(daemon.asked(), ["/v1/installation", "/v1/runs"]);
    }

    #[test]
    fn runs_take_the_words_of_the_list_and_say_the_next_page() {
        let mut page = fake::page(runs());
        let token = "p.1893484800000.019af463-8f9b-7001-8203-040506070809";
        page["next"] = json!(token);
        let daemon = Fake::new().with("/v1/runs", page);
        let (code, output, _) = ran(&daemon, &["runs", "--live", "--limit", "3"]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            output.lines().last(),
            Some(format!(" more: --next {token}").as_str()),
            "the last line names the page after it"
        );
        let (code, _, _) = ran(&daemon, &["runs", "--ended", "--next", token]);
        assert_eq!(code, Code::Done);
        assert_eq!(
            daemon.asked(),
            [
                "/v1/installation",
                "/v1/runs?ended=false&empty=false&limit=3",
                "/v1/installation",
                &format!("/v1/runs?ended=true&empty=false&next={token}"),
            ]
        );
        let empty = Fake::new();
        let (_, output, _) = ran(&empty, &["runs"]);
        assert_eq!(output, " No run.\n");
    }

    /// Three runs started by hand, in the three states of such a run: one whose session runs, one
    /// whose sessions all ended and that closes an hour after the last end, and one that closed.
    fn by_hand() -> serde_json::Value {
        let mut quiet = run_view(5, "session-a", "shop", 32, (0, 0), 1, 0, None);
        quiet["quiet_since"] = json!(fake::after(-28));
        quiet["closes_at"] = json!(fake::after(32));
        let mut closed = run_view(
            4,
            "session-b",
            "shop",
            30,
            (0, 0),
            1,
            0,
            Some(RunOutcome::Closed),
        );
        closed["quiet_since"] = json!(fake::after(-60));
        closed["closes_at"] = json!(fake::after(0));
        json!([
            run_view(6, "session-c", "shop", 5, (0, 0), 1, 0, None),
            quiet,
            closed,
        ])
    }

    #[test]
    fn a_run_started_by_hand_reads_running_quiet_since_and_closed_in_the_zone() {
        let page = fake::page(by_hand());
        let daemon = Fake::new().with("/v1/runs", page.clone());
        let (code, output, errors) = ran(&daemon, &["runs"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            " #  run        project  took  agents  cost   state\n\
             \x201  session-c  shop       5m       1  $0.00  running\n\
             \x202  session-a  shop      32m       1  $0.00  quiet since 07:32, closes 08:32\n\
             \x203  session-b  shop      30m       1  $0.00  closed 08:00\n"
        );
        let vienna = Fake::new()
            .with("/v1/installation", fake::installation("Europe/Vienna"))
            .with("/v1/runs", page.clone());
        let (_, output, _) = ran(&vienna, &["runs"]);
        assert!(
            output.contains("quiet since 08:32, closes 09:32") && output.contains("closed 09:00"),
            "the times in the zone of the installation:\n{output}"
        );
        let (code, output, _) = ran(&daemon, &["runs", "--json"]);
        assert_eq!(code, Code::Done);
        let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
        assert_eq!(value, page, "the page as the daemon gave it");
        assert_eq!(
            (
                &value["items"][1]["quiet_since"],
                &value["items"][1]["closes_at"]
            ),
            (&json!(fake::after(-28)), &json!(fake::after(32))),
            "with both times of the quiet run"
        );
    }

    #[test]
    fn runs_json_is_the_page_as_the_daemon_gave_it() {
        let page = fake::page(runs());
        let daemon = Fake::new().with("/v1/runs", page.clone());
        let (code, output, _) = ran(&daemon, &["runs", "--json"]);
        assert_eq!(code, Code::Done);
        let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
        assert_eq!(value, page);
        assert!(output.is_ascii() && output.ends_with('\n') && output.lines().count() == 1);
    }
}
