//! `hive status`: the first screen of the cockpit as a few lines, for a quick look and for a
//! script.
//!
//! ```text
//!  HIVE  laptop, 1 node online, projects: all                    Fri 4 Jan  22:14
//!  needs you  1  reviewer  shop-backend/export-214  waiting 12m  cold in 9m
//!  runs       1 live, 2 ended today
//!              export-214  shop-backend  needs you  3h12m  $18.39
//!  limits      a  5h 46%  wk 70%
//!              b  no limit read yet
//!  today      $18.39   deep 55%   standard 43%
//!             cache hit 94%  cold starts 0  $0.00
//! ```
//!
//! The command loads what the terminal cockpit loads, through the cockpit's own loader
//! (`hive_tui::load::load`), and makes the cockpit's page of it ([`cockpit`]): the head, the items
//! that need the person, the live runs, the limits and today, in the cockpit's words and figures.
//! The page is that of the time of the newest answer: a span that runs to now runs to it, as the
//! command line reads no clock for a figure. Today is the day of the answer of the lists in the
//! zone of the installation, as in the cockpit. The line of the runs counts apart the live runs
//! started by hand whose sessions all ended, `1 live, 1 quiet, 2 ended today`, and their rows
//! stand after those that run and say when each went quiet and when it closes. While the sanitizer is
//! closed, a text of its own above the items says for how long and why, whole. While secrets are to be
//! rotated, another below it names the first of them by their handles, whole as well, says how many more
//! there are and what the person runs. While events of the log are lost, a third says how many, what that
//! holds up, and which command names them.
//!
//! A session whose folder gives no answer, as on a drive that is away, waits in the daemon and stands in no
//! list. Where any does, a part above the items says how many they are, and of the first of them the
//! folder, the harness, since when it waits, how many of its inputs are kept, and how many had no room and
//! are lost. The line behind them says how many more there are and what those lost, as far as the daemon
//! says it:
//!
//! ```text
//!  waits      2 sessions stand in no list yet: their folders give no answer
//!             Once a folder answers, as with its drive back, what is kept is filed
//!             Z:\clients\oa<...>op-backend\web  claude-code  3h12m  3 kept, 4 lost
//!             a folder not named                claude-code    12m  12 kept
//! ```
//!
//! A long folder keeps its start, which names the drive, or begins the name of the share, and its end,
//! around [`FOLDER_CUT`]. It is cut to what the other columns leave, so that the harness stays beside it.
//! Where they leave less than [`FOLDER_LEAST`] columns, as with a long name of a harness, the harness gives
//! way to it. A folder that the daemon does not name is said to be such a one.
//!
//! Where the lists of the runs left out empty runs, in which nothing was asked, the line of the
//! runs says how many and the command that lists them, `281 empty left out: hive runs --empty`. That
//! stands on a line of its own where the line of the runs has no room for it, so that the command is
//! never cut.
//!
//! With `--json` it prints one object, each member the answer of one route as the daemon gave it
//! ([`MEMBERS`]), and `trees` a list of the answers of `runs.tree`, one for each live run: a script
//! reads each member by the schema of its route in the document of the API.

use std::collections::BTreeMap;

use hive_api::contract::resource::Resource;
use hive_api::contract::views::{SessionThatWaits, SessionsThatWait};
use hive_tui::draw::layout::{end_of, start_of};
use hive_tui::load::{self, Loaded, Stale};
use hive_tui::page::{Page, words};
use serde_json::Value;

use super::code::Code;
use super::look::cockpit::{self, Recorder, row_word};
use super::out::text::{Align, Column, Table, WIDTH, cut, printable, width_of};
use super::out::{Mark, Style, figure};
use super::router::report::wrap;
use super::words::{Call, Command, Kind, Run};

/// The command.
pub const COMMAND: Command = Command {
    name: "status",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "What needs you, what runs, the limits and today's spend.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The members of the JSON of `hive status`, each with the route whose answer it is, in the order
/// in which they are asked: those of the cockpit's loader. `trees` is a list, with one answer for
/// each live run.
pub const MEMBERS: &[(&str, &str)] = &[
    ("installation", "installation.get"),
    ("nodes", "nodes.list"),
    ("projects", "projects.list"),
    ("needs_you", "sessions.list"),
    ("runs", "runs.list"),
    ("ended_today", "runs.list"),
    ("trees", "runs.tree"),
    ("accounts", "accounts.list"),
    ("today", "cost.get"),
];

/// What `hive status` read: what the cockpit's loader keeps of the answers.
pub type Status = Loaded;

/// The columns of the label of a part, its blank before it included.
const LABEL: usize = 11;

/// The columns of a line of words beside the label.
const ROOM: usize = WIDTH - LABEL - 1;

/// The text of `hive status`, within 80 columns.
pub fn render(status: &Status) -> String {
    render_in(status, Style::PLAIN)
}

/// [`render`], with the marks coloured where `style` colours.
pub fn render_in(status: &Status, style: Style) -> String {
    render_counting(status, 0, cockpit::Apart::default(), style)
}

/// [`render_in`], with how many empty runs the lists left out, and how many of the events that are counted as lost
/// are not.
fn render_counting(status: &Status, left_out: u64, apart: cockpit::Apart, style: Style) -> String {
    let page = cockpit::page(status);
    let mut text = head(&page);
    let said = cockpit::above(&status.installation, apart, status.at, style);
    text.push_str(&said);
    let serves = status.installation.serves.contains(&Resource::Inbox);
    if let Some(waits) = waits(status) {
        text.push_str(&labelled("waits", &waits, style));
        text.push_str(&more_wait(status, style));
    }
    text.push_str(&labelled(
        "needs you",
        &needs_you(&page, !said.is_empty(), serves),
        style,
    ));
    text.push_str(&labelled("runs", &runs(status, &page, left_out), style));
    text.push_str(&labelled("limits", &limits(&page), style));
    text.push_str(&labelled("today", &today(&page), style));
    text
}

/// The head: the node, the nodes online, a zone that the build does not know, the projects, and
/// the time of the page at the right.
fn head(page: &Page) -> String {
    let head = &page.head;
    let more = if page.more.nodes { "+" } else { "" };
    let nodes = if head.online == 1 && more.is_empty() {
        "node"
    } else {
        "nodes"
    };
    let zone = head.zone.as_ref().map_or_else(String::new, |zone| {
        format!(", no zone {}: times in UTC", printable(zone))
    });
    let left = format!(
        " HIVE  {}, {}{more} {nodes} online{zone}, projects: {}",
        printable(&head.node),
        head.online,
        printable(&head.projects)
    );
    let time = &head.time;
    let room = WIDTH.saturating_sub(width_of(time) + 2);
    let left = cut(&left, room);
    let gap = WIDTH.saturating_sub(width_of(&left) + width_of(time));
    format!("{left}{}{time}\n", " ".repeat(gap))
}

/// A part of the text: what a table of it gives, its first line after its label and the others
/// under the first.
fn labelled(label: &str, part: &Part, style: Style) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(words) = &part.line {
        lines.extend(
            words
                .split('\n')
                .map(|line| format!(" {}", cut(line, ROOM))),
        );
    }
    if let Some(table) = &part.table {
        lines.extend(
            table
                .render_in(WIDTH - LABEL, style)
                .split_terminator('\n')
                .map(str::to_owned),
        );
    }
    let mut text = String::new();
    for (at, line) in lines.iter().enumerate() {
        let lead = if at == 0 {
            format!(" {label:<width$}", width = LABEL - 1)
        } else {
            " ".repeat(LABEL)
        };
        text.push_str(format!("{lead}{line}").trim_end());
        text.push('\n');
    }
    text
}

/// A part: a line of words, or more than one, then a table, either of which may be missing.
struct Part {
    line: Option<String>,
    table: Option<Table>,
}

/// A column of a name, which shrinks.
const NAME: Column = Column {
    head: "",
    align: Align::Left,
    shrinks: true,
};

/// A column of a figure, which does not.
const FIGURE: Column = Column {
    head: "",
    align: Align::Left,
    shrinks: false,
};

/// A column of a number, at the right.
const NUMBER: Column = Column {
    head: "",
    align: Align::Right,
    shrinks: false,
};

/// How many of the sessions that wait for their folder the text names.
const WAIT_NAMED: usize = 5;

/// The most columns of a folder for which a session waits.
const FOLDER_MOST: usize = 36;

/// The fewest columns that such a folder is cut to for the harness beside it. That is enough for a name as
/// long as `claude-code` with numbers of the inputs of up to six digits each. Past that the harness gives
/// way, and the folder has its room.
const FOLDER_LEAST: usize = 20;

/// What stands for the middle of a folder that was cut. Windows allows `<` and `>` in no name, and a
/// folder of Linux or macOS with this name is one that nobody makes, so what is shown is not taken for
/// the path of another folder, as `~` before a separator would be.
const FOLDER_CUT: &str = "<...>";

/// How many sessions wait for their folder: what the daemon counts, and no fewer than it gives.
fn waiting(waits: &SessionsThatWait) -> usize {
    let count = usize::try_from(waits.count).unwrap_or(usize::MAX);
    count.max(waits.first.len())
}

/// How many inputs of a session had no room, where any had none.
fn lost(one: &SessionThatWaits) -> Option<u32> {
    one.lost.filter(|lost| *lost > 0)
}

/// The sessions that wait for their folder, where any does: how many, what becomes of them, and the first
/// of them.
fn waits(status: &Status) -> Option<Part> {
    let waits = status.installation.waits.as_ref()?;
    let who = match waiting(waits) {
        0 => return None,
        1 => "1 session stands in no list yet: its folder gives no answer".to_owned(),
        count => format!("{count} sessions stand in no list yet: their folders give no answer"),
    };
    let first = || waits.first.iter().take(WAIT_NAMED);
    let rest: Vec<[String; 3]> = first()
        .map(|one| {
            let kept = format!("{} kept", one.kept);
            [
                printable(one.harness.as_str()).into_owned(),
                words::since(one.since, status.at),
                match lost(one) {
                    Some(lost) => format!("{kept}, {lost} lost"),
                    None => kept,
                },
            ]
        })
        .collect();
    let widest = |at: usize| rest.iter().map(|cells| width_of(&cells[at])).max();
    // The columns that the others leave the folder, from the harness on or from the time on.
    let left_from = |from: usize| {
        let others: usize = (from..3).filter_map(widest).map(|wide| wide + 2).sum();
        ROOM.saturating_sub(others)
    };
    let beside = left_from(0);
    let room = if beside < FOLDER_LEAST {
        left_from(1)
    } else {
        beside
    };
    let room = room.min(FOLDER_MOST);
    let mut table = Table::new(&[NAME, NAME, NUMBER, FIGURE]);
    table.give_way(&[1]);
    for (one, cells) in first().zip(&rest) {
        let folder = one.folder.as_ref().map_or_else(
            || "a folder not named".to_owned(),
            |folder| cut_folder(&printable(folder.as_str()), room),
        );
        let mut row = vec![folder];
        row.extend_from_slice(cells);
        table.row(row);
        if lost(one).is_some() {
            table.mark(3, Mark::Warn);
        }
    }
    Some(Part {
        line: Some(format!(
            "{who}\nOnce a folder answers, as with its drive back, what is kept is filed"
        )),
        table: Some(table),
    })
}

/// The line behind the sessions that [`waits`] names: how many more wait, and how many inputs those lost.
/// Where the daemon gave only some of them, the sum is said to be the least that it can be, and where it
/// gave no loss, nothing is said of one. Empty where no session is named or no more wait.
fn more_wait(status: &Status, style: Style) -> String {
    let Some(waits) = &status.installation.waits else {
        return String::new();
    };
    let named = waits.first.len().min(WAIT_NAMED);
    let more = waiting(waits) - named;
    if more == 0 || named == 0 {
        return String::new();
    }
    let rest = waits.first.iter().skip(WAIT_NAMED);
    let gone: u64 = rest.filter_map(lost).map(u64::from).sum();
    let least = if waiting(waits) > waits.first.len() {
        "at least "
    } else {
        ""
    };
    let inputs = if gone == 1 { "input" } else { "inputs" };
    let said = match gone {
        0 => String::new(),
        _ => {
            let said = format!("{least}{gone} {inputs} lost");
            format!(", {}", style.marked(Mark::Warn, &said))
        }
    };
    format!("{} and {more} more{said}\n", " ".repeat(LABEL))
}

/// A folder within `width` columns: whole where it fits, else its start and its end around
/// [`FOLDER_CUT`]. The end has half of the columns, and the start what the end leaves.
fn cut_folder(folder: &str, width: usize) -> String {
    if width_of(folder) <= width {
        return folder.to_owned();
    }
    let columns = |wide: usize| u16::try_from(wide).unwrap_or(u16::MAX);
    let room = width.saturating_sub(width_of(FOLDER_CUT));
    let end = end_of(folder, columns(room.div_ceil(2)));
    let start = start_of(folder, columns(room.saturating_sub(width_of(end))));
    format!("{start}{FOLDER_CUT}{end}")
}

/// The items that need the person, numbered as in the cockpit. Where none does and something is `said` above
/// them, nothing else does, or no session where the daemon does not serve the inbox (`serves`), in the words of `hive inbox`.
fn needs_you(page: &Page, said: bool, serves: bool) -> Part {
    if page.needs_you.is_empty() {
        let none = match (said, serves) {
            (false, _) => "nothing".to_owned(),
            (true, true) => "nothing else".to_owned(),
            (true, false) => wrap(&format!("no session. {}", cockpit::NO_INBOX), ROOM).join("\n"),
        };
        return Part {
            line: Some(none),
            table: None,
        };
    }
    let mut table = Table::new(&[NUMBER, NAME, NAME, FIGURE, FIGURE]);
    for row in &page.needs_you {
        table.row(vec![
            row.number.to_string(),
            printable(&row.who).into_owned(),
            printable(&row.run_path).into_owned(),
            format!("{} {}", row.what, row.since),
            row.cold_in
                .as_ref()
                .map(|left| format!("cold in {left}"))
                .unwrap_or_default(),
        ]);
        table.mark(3, Mark::NeedsYou);
    }
    Part {
        line: None,
        table: Some(table),
    }
}

/// How many runs are live, how many of them are quiet where any is, how many ended today and how
/// many empty ones were left out where any was, then the live runs, the quiet ones after those that
/// run.
fn runs(status: &Status, page: &Page, left_out: u64) -> Part {
    let more = |more: bool| if more { "+" } else { "" };
    let quiet = if page.quiet == 0 {
        String::new()
    } else {
        format!(", {} quiet", page.quiet)
    };
    let mut line = format!(
        "{}{} live{quiet}, {}{} ended today",
        page.live,
        more(page.more.live),
        status.ended_today.len(),
        more(page.more.ended)
    );
    if left_out > 0 {
        let empty = format!("{left_out} empty left out: hive runs --empty");
        let fits = line.len() + ", ".len() + empty.len() <= ROOM;
        line.push_str(if fits { ", " } else { "\n" });
        line.push_str(&empty);
    }
    let mut table = Table::new(&[NAME, NAME, FIGURE, NUMBER, FIGURE]);
    for block in page.runs.iter().take(status.live.len()) {
        let row = &block.row;
        let (state, mark) = row_word(row);
        table.row(vec![
            printable(&row.name).into_owned(),
            printable(&row.project).into_owned(),
            state,
            row.duration.clone(),
            row.cost.clone(),
        ]);
        if let Some(mark) = mark {
            table.mark(2, mark);
        }
    }
    Part {
        line: Some(line),
        table: (!table.is_empty()).then_some(table),
    }
}

/// Each account with its windows, marked past 75 % and 95 %.
fn limits(page: &Page) -> Part {
    if page.limits.is_empty() {
        return Part {
            line: Some("no account".to_owned()),
            table: None,
        };
    }
    let widest = page
        .limits
        .iter()
        .map(|row| row.windows.len().max(1))
        .max()
        .unwrap_or(1);
    let mut columns = vec![NAME];
    columns.extend(std::iter::repeat_n(FIGURE, widest + 1));
    let mut table = Table::new(&columns);
    for row in &page.limits {
        let mut cells = vec![printable(&row.account).into_owned()];
        let mut marks = Vec::new();
        for window in &row.windows {
            let mut cell = format!("{} {}", window.label, figure::percent(window.used));
            if let Some(out) = &window.runs_out {
                cell.push(' ');
                cell.push_str(out);
            }
            if let Some(reset) = &window.reset {
                cell.push(' ');
                cell.push_str(reset);
            }
            if let Some(mark) = Mark::of_used(window.used) {
                marks.push((cells.len(), mark));
            }
            cells.push(cell);
        }
        if row.windows.is_empty() {
            cells.push("no limit read yet".to_owned());
        }
        if let Some(money) = &row.narrowed_today {
            cells.push(format!("chosen {money}"));
        }
        table.row(cells);
        for (column, mark) in marks {
            table.mark(column, mark);
        }
    }
    Part {
        line: None,
        table: Some(table),
    }
}

/// Today's cost, its tiers, and the cache.
fn today(page: &Page) -> Part {
    let today = &page.today;
    let mut first = vec![today.money.clone()];
    first.extend(
        today
            .tiers
            .iter()
            .map(|(tier, share)| format!("{} {share}%", printable(tier))),
    );
    let mut second = Vec::new();
    if let Some(hit) = &today.cache_hit {
        second.push(format!("cache hit {hit}"));
    }
    second.push(format!(
        "cold starts {}  {}",
        today.cold_starts, today.cold_start_cost
    ));
    let mut table = Table::new(&[FIGURE]);
    table.row(vec![second.join("  ")]);
    Part {
        line: Some(first.join("   ")),
        table: Some(table),
    }
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let narrowing = look.projects.clone().unwrap_or_default();
    let mut recorder = Recorder::new(look);
    let loaded = match load::load(&mut recorder, &narrowing, &Stale::all(), None) {
        Ok(loaded) => loaded,
        Err(_) => {
            let fault = recorder.fault();
            return call.fault(&fault);
        }
    };
    let left_out = left_out(&recorder.answers);
    let json = json_of(&recorder.answers);
    // The text alone says it, so `--json` asks for nothing more.
    call.show(&json, |style| {
        render_counting(&loaded, left_out, cockpit::apart(look), style)
    })
}

/// How many empty runs the lists of the runs say that they left out.
fn left_out(answers: &[cockpit::Recorded]) -> u64 {
    let runs = answers.iter().filter(|answer| answer.route == "runs.list");
    runs.filter_map(|answer| answer.raw["left_out"].as_u64())
        .sum()
}

/// The JSON of `hive status`: each answer under its member of [`MEMBERS`], by the order of the
/// loader, which asks the live runs before those that ended today.
fn json_of(answers: &[cockpit::Recorded]) -> Value {
    let mut members: BTreeMap<&str, Value> = BTreeMap::new();
    let mut trees = Vec::new();
    for answer in answers {
        let member = match answer.route {
            "runs.list" if members.contains_key("runs") => "ended_today",
            "runs.tree" => {
                trees.push(answer.raw.clone());
                continue;
            }
            route => MEMBERS
                .iter()
                .find(|(_, of)| *of == route)
                .map_or(route, |(member, _)| member),
        };
        members.insert(member, answer.raw.clone());
    }
    members.insert("trees", Value::Array(trees));
    Value::Object(
        members
            .into_iter()
            .map(|(member, value)| (member.to_owned(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use serde_json::{Value, json};

    use super::MEMBERS;
    use crate::cli::code::Code;
    use crate::cli::look::cockpit;
    use crate::cli::look::fake::{self, Fake, ran};
    use crate::cli::out::text::width_of;
    use crate::cli::out::{Mark, Style};
    use crate::daemon::placing::lost::Told;

    /// The time of the lists of the tests: 20:00 in UTC, 05:00 of the next day in Tokyo.
    const EVENING: &str = "2030-01-07T20:00:00.000Z";

    /// A daemon in `zone` whose lists answer at [`EVENING`].
    fn daemon(zone: &str) -> Fake {
        Fake::new()
            .with("/v1/installation", fake::installation(zone))
            .with("/v1/nodes", fake::page_at(json!([]), EVENING))
    }

    #[test]
    fn status_today_is_the_day_of_the_answer_in_the_zone() {
        for (zone, since, day, time) in [
            (
                "Asia/Tokyo",
                "2030-01-07T15:00:00.000Z",
                "2030-01-08",
                "Tue 8 Jan  05:00",
            ),
            (
                "UTC",
                "2030-01-07T00:00:00.000Z",
                "2030-01-07",
                "Mon 7 Jan  20:00",
            ),
        ] {
            let daemon = daemon(zone);
            let (code, output, errors) = ran(&daemon, &["status"]);
            assert_eq!((code, errors.as_str()), (Code::Done, ""));
            let asked = daemon.asked();
            assert!(
                asked.iter().any(|target| target
                    .starts_with(&format!("/v1/runs?ended=true&ended_since={since}&limit=50"))),
                "the runs that ended today, from the start of the day in {zone}: {asked:?}"
            );
            assert!(
                asked.contains(&format!("/v1/cost?from={day}&to={day}&by=tier")),
                "today is the day of the answer in {zone}: {asked:?}"
            );
            let head = output.lines().next().unwrap_or_default();
            assert!(head.ends_with(time), "{head:?} shows {time}");
            assert_eq!(crate::cli::out::text::width_of(head), 80, "{head:?}");
        }
    }

    #[test]
    fn status_says_each_part_in_a_few_lines() {
        let (code, output, _) = ran(&daemon("UTC"), &["status"]);
        assert_eq!(code, Code::Done);
        // The node has no name, and its id does not leave room for the time: the head is cut.
        let head = format!(" HIVE  {}, 0 nodes online, projects: all", fake::NODE);
        let head = crate::cli::out::text::cut(&head, 80 - 2 - "Mon 7 Jan  20:00".len());
        assert_eq!(
            output,
            format!(
                "{head}  Mon 7 Jan  20:00\n\
                 \x20needs you  nothing\n\
                 \x20runs       0 live, 0 ended today\n\
                 \x20limits     no account\n\
                 \x20today      $0.00\n\
                 \x20           cache hit 75%  cold starts 1  $0.00\n"
            )
        );
    }

    /// A closed sanitizer is said above the items, whole and in lines of at most 80 columns, and nothing
    /// is said of an open one. The JSON gives it as the daemon gave it.
    #[test]
    fn status_says_above_the_items_that_the_sanitizer_is_closed() {
        let mut installation = fake::installation("UTC");
        let why = "the folder of the vault is there, and no vault stands in it: its file vault.json is missing\u{1b}[2J";
        installation["sanitizer"] =
            json!({"closed": {"since": "2030-01-07T18:58:00.000Z", "why": why}});
        let daemon = || daemon("UTC").with("/v1/installation", installation.clone());
        let (code, output, _) = ran(&daemon(), &["status"]);
        assert_eq!(code, Code::Done);
        let lines: Vec<&str> = output.lines().collect();
        let items = lines.iter().position(|line| line.starts_with(" needs you"));
        let said = &lines[1..items.expect("the items")];
        assert_eq!(
            said.iter()
                .map(|line| line.trim_start())
                .collect::<Vec<_>>()
                .join(" "),
            "Sanitizer closed 1h02m, no body stored: make the vault answer (hive doctor). Why: the folder of the vault is there, \
             and no vault stands in it: its file vault.json is missing\\u{1b}[2J"
        );
        for line in said {
            assert!(crate::cli::out::text::width_of(line) <= 80, "{line:?}");
        }
        let (_, output, _) = ran(&daemon(), &["status", "--json"]);
        let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
        assert_eq!(value["installation"], installation);
        let (_, open, _) = ran(&self::daemon("UTC"), &["status"]);
        assert!(!open.contains("anitizer"), "{open}");
    }

    /// The secrets to rotate are named above the items by their handles, whole and in lines of at most 80 columns, the
    /// first three and how many more there are, below what is said of a closed sanitizer. Nothing is said where there is
    /// none, and the JSON gives them as the daemon gave them.
    #[test]
    fn status_names_the_secrets_to_rotate_above_the_items() {
        let long = format!("vault:{}reports-db", "acme/".repeat(40));
        let handles = [
            &*long,
            "vault:acme/till",
            "vault:acme/db",
            "vault:acme/shop",
        ];
        let said_of = |sanitizer: serde_json::Value| {
            let mut installation = fake::installation("UTC");
            installation["sanitizer"] = sanitizer;
            let daemon = || daemon("UTC").with("/v1/installation", installation.clone());
            let (code, output, _) = ran(&daemon(), &["status"]);
            assert_eq!(code, Code::Done);
            let lines: Vec<&str> = output.lines().collect();
            let items = lines.iter().position(|line| line.starts_with(" needs you"));
            let items = items.expect("the items");
            let said = &lines[1..items];
            let none = if said.is_empty() {
                "nothing"
            } else {
                "nothing else"
            };
            assert_eq!(lines[items], format!(" needs you  {none}"));
            for line in said {
                assert!(crate::cli::out::text::width_of(line) <= 80, "{line:?}");
            }
            let (_, output, _) = ran(&daemon(), &["status", "--json"]);
            let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
            assert_eq!(value["installation"], installation);
            said.iter()
                .map(|line| line.trim().to_owned())
                .collect::<Vec<_>>()
        };
        let state = |count: u32, named: usize| {
            let first: Vec<_> = (handles[4 - named..].iter())
                .map(|handle| json!({ "handle": handle }))
                .collect();
            json!({ "count": count, "first": first })
        };
        assert_eq!(
            said_of(json!({ "rotate": state(1, 1) })),
            [
                "Rotate vault:acme/shop: hive secrets rotated <handle>, once the source has a",
                "new value. This line goes when it is rotated.",
            ]
        );
        let many = said_of(json!({ "rotate": state(60, 4) }));
        // A handle that is wider than a line breaks inside itself, and stands whole.
        assert!(many.concat().contains(&long), "{many:?}");
        let many = many.join(" ");
        assert!(
            many.contains(", vault:acme/till, vault:acme/db and 57 more: hive secrets rotated"),
            "{many}"
        );
        assert!(!many.contains("vault:acme/shop"), "{many}");
        let closed = json!({ "since": "2030-01-07T18:58:00.000Z", "why": "the vault is away" });
        // A closed sanitizer by itself is something that needs the person, too.
        assert!(!said_of(json!({ "closed": closed })).is_empty());
        let both = said_of(json!({ "closed": closed, "rotate": state(1, 1) }));
        assert!(both[0].starts_with("Sanitizer closed 1h02m"), "{both:?}");
        assert!(both[2].starts_with("Rotate vault:acme/shop: "), "{both:?}");
        assert!(said_of(json!({ "rotate": state(0, 0) })).is_empty());
    }

    /// While steer is off the daemon gives no inbox, so below a lost event the status does not say that nothing else needs the
    /// person. With nothing above it says what it said.
    #[test]
    fn status_does_not_say_that_nothing_else_waits_where_the_daemon_gives_no_inbox() {
        let of = |serves: bool, lost: bool| {
            let mut installation = fake::installation("UTC");
            if !serves {
                let all = installation["serves"].as_array_mut().expect("a list");
                all.retain(|resource| resource != "inbox");
            }
            if lost {
                installation["unknown_events"] = json!(1);
            }
            let daemon = daemon("UTC").with("/v1/installation", installation);
            let (code, output, errors) = ran(&daemon, &["status"]);
            assert_eq!((code, errors.as_str()), (Code::Done, ""));
            let from = output.find(" needs you  ").expect("the items");
            let to = output.find(" runs ").expect("the runs");
            output[from..to].to_owned()
        };
        assert_eq!(of(true, true), " needs you  nothing else\n");
        assert_eq!(
            of(false, true),
            " needs you  no session. The daemon gives no inbox now, as while steer is off, so\n            an item may wait that is not shown here.\n"
        );
        for serves in [true, false] {
            assert_eq!(of(serves, false), " needs you  nothing\n");
        }
    }

    /// How many events of the log are lost stands above the items, below what is said of the sanitizer, in the words of
    /// the question about a launch, which name the commands that help. Nothing is said where each is known.
    #[test]
    fn status_says_above_the_items_how_many_events_of_the_log_are_lost() {
        let of = |is_closed: bool, unknown: serde_json::Value| {
            let mut installation = fake::installation("UTC");
            if is_closed {
                installation["sanitizer"] = json!({ "closed": {
                    "since": "2030-01-07T18:58:00.000Z", "why": "the vault is away" } });
            }
            if !unknown.is_null() {
                installation["unknown_events"] = unknown;
            }
            let daemon = daemon("UTC").with("/v1/installation", installation);
            let (code, output, _) = ran(&daemon, &["status"]);
            assert_eq!(code, Code::Done);
            let lines: Vec<&str> = output.lines().collect();
            let items = lines.iter().position(|line| line.starts_with(" needs you"));
            let said = &lines[1..items.expect("the items")];
            assert!(
                said.iter()
                    .all(|line| crate::cli::out::text::width_of(line) <= 80)
            );
            let said: Vec<&str> = said.iter().map(|line| line.trim()).collect();
            said.join(" ")
        };
        assert_eq!(of(false, serde_json::Value::Null), "");
        let sanitizer = of(true, serde_json::Value::Null);
        assert!(!sanitizer.contains("log"), "{sanitizer}");
        for (events, begins) in [
            (1, "What one event of Hive's log said is lost, and it may"),
            (23, "What 23 events of Hive's log said is lost, and a stop"),
        ] {
            let told = Told::new(NonZeroU64::new(events).expect("a number"), 0);
            let says = crate::enforce::launch::lost(told.into());
            assert!(says.starts_with(begins), "{says}");
            let said = format!(
                "{says} Meanwhile Hive starts nothing on its own, and a launch needs your yes."
            );
            assert_eq!(of(false, json!(events)), said);
            assert_eq!(of(true, json!(events)), format!("{sanitizer} {said}"));
        }
    }

    /// Those that a damaged index only hides are said apart, in `hive status` and in `hive inbox` alike. The list that says
    /// it is read only where some events are lost and only for the text. A daemon that does not give it changes nothing else.
    #[test]
    fn what_a_damaged_index_only_hides_is_said_apart() {
        const LIST: &str = "/v1/unknown-events";
        let with = |unknown: Option<u32>, hidden: u32, indexes: Value| {
            let mut installation = fake::installation("UTC");
            if let Some(unknown) = unknown {
                installation["unknown_events"] = json!(unknown);
            }
            let list = json!({
                "held": unknown, "accepted": 0, "unlisted": hidden, "hidden": hidden, "rows": [], "indexes": indexes,
            });
            (daemon("UTC").with("/v1/installation", installation)).with(LIST, fake::one(list))
        };
        let of = |unknown: Option<u32>, hidden: u32| with(unknown, hidden, json!([]));
        let asked = |daemon: &fake::Fake| daemon.asked().iter().any(|target| target == LIST);
        for command in ["status", "inbox"] {
            let text = |daemon: &fake::Fake| {
                let (code, output, errors) = ran(daemon, &[command]);
                assert_eq!((code, errors.as_str()), (Code::Done, ""), "{command}");
                output.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            let some = of(Some(3), 2);
            let says = "2 of these are only hidden by a damaged index: nothing of them is lost, and Hive makes that index anew where it can, once the rest is accepted. Meanwhile Hive";
            let said = text(&some);
            assert!(said.contains(says), "{command}: {said}");
            for daemon in [
                of(Some(3), 0),
                of(Some(3), 2).refusing(LIST, 501, "not_built"),
            ] {
                let said = text(&daemon);
                assert!(said.contains("What 3 events of Hive's log said is lost"));
                assert!(!said.contains("only hidden"), "{command}: {said}");
            }
            // An index that does not agree is told apart too, and never as a hidden event.
            let index = json!([{ "index": "kinds", "why": "it does not agree" }]);
            let said = text(&with(Some(3), 2, index));
            let says = "All of these are only hidden by a damaged index";
            assert!(said.contains(says), "{command}: {said}");
            assert!(!said.contains("cannot name"), "{command}: {said}");
            // One that no list names and no index hides is said with the backup that ends it.
            let mut list = json!({
                "held": 3, "accepted": 0, "unlisted": 2, "hidden": 1, "rows": [], "indexes": [],
            });
            for (unlisted, says) in [
                (
                    2,
                    "cannot name 1 of them, so nobody can accept that one, and Hive goes on asking until a backup from before the damage is back.",
                ),
                (1, "(`hive db check` names them)."),
            ] {
                list["unlisted"] = json!(unlisted);
                let some = of(Some(3), 1).with(LIST, fake::one(list.clone()));
                let said = text(&some);
                assert!(said.contains(says), "{command}: {said}");
                assert_eq!(
                    said.contains("cannot name"),
                    unlisted == 2,
                    "{command}: {said}"
                );
            }
            let none = of(None, 0);
            assert!(!text(&none).contains("is lost"));
            assert!(!asked(&none), "{command}");
            let some = of(Some(3), 2);
            let (code, output, _) = ran(&some, &[command, "--json"]);
            assert_eq!(code, Code::Done);
            assert!(!output.contains("only hidden"), "{command}: {output}");
            assert!(!asked(&some), "{command}");
        }
    }

    /// A session that waits for its folder since this time of the day of [`EVENING`].
    fn waits_since(
        time: &str,
        folder: Option<&str>,
        kept: u32,
        lost: Option<u32>,
    ) -> serde_json::Value {
        let mut one = json!({"session": "019af463-8f9b-7007-8203-040506070809", "harness": "claude-code",
            "since": format!("2030-01-07T{time}:00.000Z"), "kept": kept});
        if let Some(folder) = folder {
            one["folder"] = json!(folder);
        }
        if let Some(lost) = lost {
            one["lost"] = json!(lost);
        }
        one
    }

    /// The lines of the part of the sessions that wait, where the daemon counts and gives these. The
    /// JSON gives them as the daemon gave them.
    fn said_of(count: u32, first: &[serde_json::Value]) -> Vec<String> {
        let mut installation = fake::installation("UTC");
        installation["waits"] = json!({"count": count, "first": first});
        let daemon = || daemon("UTC").with("/v1/installation", installation.clone());
        let (code, output, errors) = ran(&daemon(), &["status"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let (_, json, _) = ran(&daemon(), &["status", "--json"]);
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        assert_eq!(value["installation"], installation);
        for line in output.lines() {
            assert!(width_of(line) <= 80, "{line:?}");
        }
        let lines = output.lines().skip(1);
        let lines = lines.take_while(|line| !line.starts_with(" needs you"));
        lines.map(str::to_owned).collect()
    }

    /// The line that says what becomes of the sessions that wait.
    const FILED: &str =
        "            Once a folder answers, as with its drive back, what is kept is filed";

    /// A session that waits for its folder stands in no list, so the text says above the items how many
    /// wait, for which folder and since when, and what had no room.
    #[test]
    fn status_says_which_sessions_wait_for_their_folder() {
        assert_eq!(
            said_of(1, &[waits_since("19:48", Some("/work/shop"), 12, None)]),
            [
                " waits      1 session stands in no list yet: its folder gives no answer",
                FILED,
                "            /work/shop  claude-code  12m  12 kept",
            ]
        );
        let long = r"Z:\clients\oak\that-year\harbour\shop-backend\web";
        let two = [
            waits_since("16:48", Some(long), 3, Some(4)),
            waits_since("19:48", None, 12, Some(0)),
        ];
        assert_eq!(
            said_of(2, &two),
            [
                " waits      2 sessions stand in no list yet: their folders give no answer",
                FILED,
                r"            Z:\clients\oa<...>op-backend\web  claude-code  3h12m  3 kept, 4 lost",
                "            a folder not named                claude-code    12m  12 kept",
            ]
        );
        let hidden = said_of(1, &[waits_since("20:00", Some("/work/\u{1b}[2J"), 1, None)]);
        assert!(
            hidden[2].starts_with(r"            /work/\u{1b}[2J  "),
            "{hidden:?}"
        );
        let (_, none, _) = ran(&daemon("UTC"), &["status"]);
        assert!(!none.contains("waits"), "{none}");
        assert_eq!(said_of(0, &[]), [""; 0], "none waits");
    }

    /// The harness stays beside a long folder while that keeps its least columns, and gives way past that,
    /// where the folder has its room. A folder has no more than its most columns.
    #[test]
    fn a_folder_that_waits_leaves_room_for_the_harness() {
        let long = "/srv/share/clients/that-year/harbour/shop-backend/web";
        let harness = "  claude-code";
        for (kept, lost, shown, beside) in [
            (1, None, "/srv/share/clie<...>shop-backend/web", harness),
            (1_000, Some(700), "/srv/share<...>backend/web", harness),
            (999_999, Some(999_999), "/srv/sha<...>kend/web", harness),
            // The least columns, and one less.
            (1_000_000, Some(999_999), "/srv/sh<...>kend/web", harness),
            (
                1_000_000,
                Some(1_000_000),
                "/srv/share/cl<...>op-backend/web",
                "",
            ),
            (u32::MAX, Some(u32::MAX), "/srv/share<...>backend/web", ""),
        ] {
            let said = said_of(1, &[waits_since("08:00", Some(long), kept, lost)]);
            assert!(
                said[2].starts_with(&format!("            {shown}{beside}  12h00m  {kept} kept")),
                "{said:?}"
            );
        }
        let exact = "/srv/share/clients/of-that-year/shop";
        assert_eq!(width_of(exact), 36);
        let said = said_of(1, &[waits_since("08:00", Some(exact), 1, None)]);
        assert!(said[2].contains(exact), "{said:?}");
    }

    /// Of the sessions past those that are named the text says how many they are and what they lost. It
    /// claims no more than the daemon gave, and counts no fewer.
    #[test]
    fn status_says_what_the_sessions_that_it_does_not_name_lost() {
        let of = |lost: Option<u32>| waits_since("19:48", Some("/work/shop"), 1, lost);
        let named = vec![of(None); 5];
        let and = |lost: &[Option<u32>]| {
            let mut all = named.clone();
            all.extend(lost.iter().map(|lost| of(*lost)));
            all
        };
        let last = |count: u32, first: &[serde_json::Value]| {
            let said = said_of(count, first);
            assert_eq!(said.len(), 8, "{said:?}");
            said[7].trim_start().to_owned()
        };
        assert_eq!(said_of(5, &named).len(), 7, "all are named");
        assert_eq!(last(6, &and(&[Some(700)])), "and 1 more, 700 inputs lost");
        assert_eq!(last(7, &and(&[None, Some(1)])), "and 2 more, 1 input lost");
        assert_eq!(last(6, &and(&[Some(0)])), "and 1 more");
        assert_eq!(
            last(1_052, &and(&[Some(300), Some(400)])),
            "and 1047 more, at least 700 inputs lost"
        );
        assert_eq!(last(1_052, &and(&[None])), "and 1047 more");
        // A daemon with a fault counts fewer than it gives, or gives none of those that it counts.
        let fewer = and(&[Some(700)]);
        assert_eq!(last(1, &fewer), "and 1 more, 700 inputs lost");
        assert!(
            said_of(1, &fewer)[0].contains("6 sessions stand"),
            "it counts those that it is given"
        );
        assert_eq!(said_of(1, &named[..3]).len(), 5);
        let three = said_of(5, &named[..3]);
        assert_eq!(three.len(), 6, "{three:?}");
        assert_eq!(three[5], "            and 2 more", "past those that stand");
        assert_eq!(
            said_of(9, &[]),
            [
                " waits      9 sessions stand in no list yet: their folders give no answer",
                FILED
            ]
        );
    }

    /// A loss is a warning, of a session that is named and of those behind them, and nothing else of the
    /// part is coloured.
    #[test]
    fn a_loss_of_a_session_that_waits_is_marked() {
        let mut first = vec![waits_since("19:48", Some("/work/shop"), 1, None); 6];
        first[0]["lost"] = json!(4);
        first[1]["lost"] = json!(0);
        first[5]["lost"] = json!(700);
        let mut installation = fake::installation("UTC");
        installation["waits"] = json!({"count": 6, "first": first});
        let installation = serde_json::from_value(installation).expect("an installation");
        let cursor = serde_json::from_value(fake::page_at(json!([]), EVENING)["cursor"].clone());
        let status = cockpit::answered(
            &installation,
            &cursor.expect("a cursor"),
            EVENING.parse().expect("a time"),
        );
        let style = Style {
            terminal: true,
            colour: true,
        };
        let text = super::render_in(&status, style);
        let part = text.split(" needs you").next().expect("the part");
        for lost in ["1 kept, 4 lost", "700 inputs lost"] {
            assert!(part.contains(&style.marked(Mark::Warn, lost)), "{part:?}");
        }
        assert_eq!(part.matches('\u{1b}').count(), 4, "{part:?}");
    }

    /// A folder that is cut keeps its start and its end around a mark that is no part of a path, within
    /// the columns, and one that fits stays whole.
    #[test]
    fn a_folder_keeps_its_start_and_its_end() {
        for (folder, width, shown) in [
            // Exactly the width, and one column less.
            ("/work/shop-backend/web", 22, "/work/shop-backend/web"),
            ("/work/shop-backend/web", 21, "/work/sh<...>kend/web"),
            // The start ends with a separator, the end begins with one, and both.
            ("/work/of-that-year/harbour/web", 17, "/work/<...>ur/web"),
            ("/work/of-that-year/harbour/web", 13, "/wor<...>/web"),
            (r"Z:\clients\harbour\web", 12, r"Z:\<...>\web"),
            // A share keeps its server.
            (
                r"\\server\share\clients\harbour\web",
                25,
                r"\\server\s<...>arbour\web",
            ),
            // A wide character that has no room is left out whole.
            ("/work/会議室/会議室/web", 20, "/work/<...>議室/web"),
            ("/会議室/会議室/会議室", 15, "/会議<...>議室"),
            // The start has what such an end leaves.
            ("/work/shop/会議室/会議室", 15, "/work/<...>議室"),
        ] {
            let cut = super::cut_folder(folder, width);
            assert_eq!(cut, shown, "{folder} in {width}");
            assert!(width_of(&cut) <= width, "{cut} in {width}");
        }
    }

    /// A live run whose sessions all ended is counted apart as quiet, stands after the run that
    /// runs, and reads when it went quiet and when it closes, in the zone of the installation; the
    /// JSON gives the list as the daemon gave it, with both times.
    #[test]
    fn status_counts_a_quiet_run_apart_and_says_when_it_closes() {
        let running = fake::run_view(6, "session-c", "shop", 5, (0, 0), 1, 0, None);
        let mut quiet = fake::run_view(5, "session-a", "shop", 32, (0, 0), 1, 0, None);
        quiet["quiet_since"] = json!("2030-01-07T19:30:00.000Z");
        quiet["closes_at"] = json!("2030-01-07T20:30:00.000Z");
        let tree = |view: &serde_json::Value| json!({"cursor": "store.1", "at": EVENING, "item": {"run": view, "agents": [], "sessions": []}});
        let mut live = fake::page_at(json!([quiet.clone(), running.clone()]), EVENING);
        live["left_out"] = json!(3);
        let daemon = daemon("UTC")
            .with("/v1/runs?ended=false", live.clone())
            .with(
                &format!(
                    "/v1/runs/{}/tree",
                    running["run"]["id"].as_str().unwrap_or_default()
                ),
                tree(&running),
            )
            .with(
                &format!(
                    "/v1/runs/{}/tree",
                    quiet["run"]["id"].as_str().unwrap_or_default()
                ),
                tree(&quiet),
            );
        let (code, output, errors) = ran(&daemon, &["status"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""), "{output}");
        let lines: Vec<&str> = output
            .lines()
            .skip_while(|line| !line.starts_with(" runs"))
            .take(3)
            .collect();
        assert_eq!(
            lines,
            [
                " runs       1 live, 1 quiet, 0 ended today, 3 empty left out: hive runs --empty",
                "            session-c  shop  running                           5m  $0.00",
                "            session-a  shop  quiet since 19:30, closes 20:30  32m  $0.00",
            ],
            "{output}"
        );
        let (code, output, _) = ran(&daemon, &["status", "--json"]);
        assert_eq!(code, Code::Done);
        let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
        assert_eq!(value["runs"], live, "the live runs as the daemon gave them");
    }

    /// Each of the two lists of runs says how many empty runs it left out, and the line of the runs
    /// says both together with the command that lists them.
    #[test]
    fn status_says_how_many_empty_runs_the_lists_left_out() {
        let page = |left_out: u64| {
            let mut page = fake::page_at(json!([]), EVENING);
            page["left_out"] = json!(left_out);
            page
        };
        let daemon = daemon("UTC")
            .with("/v1/runs?ended=false", page(12))
            .with("/v1/runs?ended=true", page(269));
        let (code, output, errors) = ran(&daemon, &["status"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let line = output.lines().find(|line| line.starts_with(" runs"));
        assert_eq!(
            line,
            Some(" runs       0 live, 0 ended today, 281 empty left out: hive runs --empty")
        );
    }

    /// The command that lists the empty runs is never cut: it stands behind the counts of the runs
    /// where the line has room for it to its last column, and on a line of its own where it has not.
    #[test]
    fn the_command_that_lists_the_empty_runs_is_never_cut() {
        for (left_out, want) in [
            (
                10_000_000_000_u64,
                vec![
                    " runs       0 live, 0 ended today, 10000000000 empty left out: hive runs --empty",
                ],
            ),
            (
                100_000_000_000,
                vec![
                    " runs       0 live, 0 ended today",
                    "            100000000000 empty left out: hive runs --empty",
                ],
            ),
        ] {
            let mut live = fake::page_at(json!([]), EVENING);
            live["left_out"] = json!(left_out);
            let daemon = daemon("UTC").with("/v1/runs?ended=false", live);
            let (code, output, errors) = ran(&daemon, &["status"]);
            assert_eq!((code, errors.as_str()), (Code::Done, ""));
            let lines: Vec<&str> = output
                .lines()
                .skip_while(|line| !line.starts_with(" runs"))
                .take_while(|line| !line.starts_with(" limits"))
                .collect();
            assert_eq!(lines, want);
        }
    }

    #[test]
    fn status_json_holds_each_member_as_its_route_answered() {
        let daemon = daemon("UTC");
        let (code, output, _) = ran(&daemon, &["status", "--json"]);
        assert_eq!(code, Code::Done);
        assert_eq!(output.lines().count(), 1, "one line");
        let value: serde_json::Value = serde_json::from_str(&output).expect("JSON");
        let mut members: Vec<&str> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        members.sort_unstable();
        let mut named: Vec<&str> = MEMBERS.iter().map(|(member, _)| *member).collect();
        named.sort_unstable();
        named.dedup();
        assert_eq!(members, named);
        assert_eq!(value["trees"], json!([]), "no live run, no tree");
        assert_eq!(
            value["nodes"]["at"], EVENING,
            "each answer as the daemon gave it"
        );
        assert_eq!(
            value["installation"],
            fake::installation("UTC"),
            "the installation that the look read"
        );
        assert_eq!(
            daemon
                .asked()
                .iter()
                .filter(|target| target.as_str() == "/v1/installation")
                .count(),
            1,
            "the installation is asked once"
        );
    }

    #[test]
    fn status_ends_with_the_code_of_the_ask_that_failed() {
        let refusing = daemon("UTC").refusing("/v1/accounts", 404, "not_built");
        let (code, output, errors) = ran(&refusing, &["status"]);
        assert_eq!(code, Code::Version, "{errors}");
        assert!(output.is_empty());
        assert!(
            errors.starts_with("hive status: The daemon refused with 404 not_built"),
            "{errors}"
        );
        let unread = daemon("UTC").with("/v1/sessions", json!({"items": "none"}));
        let (code, _, errors) = ran(&unread, &["status"]);
        assert_eq!(
            (code, errors.as_str()),
            (
                Code::Failed,
                "hive status: The answer of sessions.list does not read.\n"
            )
        );
    }
}
