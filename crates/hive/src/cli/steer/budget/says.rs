//! What `hive steer budget` says: of a place, of a budget, of the caps that hold beside it, and the questions.
//!
//! What a budget does and does not do is said in the words of `hive_tui::actions::budget`, which the web UI holds too.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use hive_api::contract::budgets::{
    BudgetAccepted, BudgetOf, CapPer, CapPlace, CapStands, CapUnit, StillBinds, Unasked,
};
use hive_api::contract::views::CostSum;
use hive_core::cost::Money;
use hive_core::event::EventId;
use hive_core::id::RunId;
use hive_tui::actions::budget::{
    GOES_ON, Over, Place, RULES_OF_BEFORE, Router, WHAT, ZERO, exact, is_used_up, of_spent, says,
    says_beside, what,
};
use hive_tui::page::zone::Zone;

use super::stands::{Budgets, Stand};
use crate::cli::out::figure;
use crate::cli::out::text::{Align, Column, Table, WIDTH, printable, width_of};

/// What is said where no place is named, or more than one.
pub const ONE_PLACE: &str =
    "Name the place of the budget: --run, --project or --account, one of them.";

/// What is said where the daemon takes no budget.
pub const OLDER_BUILD: &str = "The daemon that runs takes no budget: it is of an older build of Hive. hive daemon restart starts this one.";

/// What is said where the person did not answer yes to a budget.
pub const NOT_SET: &str = "The budget was not set: no line said yes. --yes sets it without asking.";

/// What is said where the person did not answer yes to taking one away.
pub const NOT_TAKEN: &str =
    "The budget still stands: no line said yes. --yes takes it away without asking.";

/// What is said where the command went out and nobody knows whether the daemon took it.
pub const MAY_STAND: &str = "Nobody knows whether the daemon took the command. hive steer budget shows what stands now. It does no harm to send the command again: of two for one place the last one holds.";

/// What is said where the daemon took the command and its answer does not say what else holds the work.
pub const BESIDE_UNREAD: &str = "The daemon took the command, and its answer does not say in a way that this build reads which other caps hold the same work.";

/// What is said where the person said yes, and what stands by then could not be read.
pub const NOT_READ_AGAIN: &str = "Nothing was sent, since nobody knows whether the budget was changed while the question waited. Run the command again, or with --yes, which sends it without that look.";

/// What a list of caps that hold the same work leaves out.
pub const PART: &str = "A cap that holds a part of this work alone, as the one of a run for its project, is not named here, and may still refuse that part.";

/// What is said where no budget stands.
pub const NONE: &str = "No command set a budget that stands. hive steer budget set 250usd --project <path> sets one for each day of a project, and --run and --account name the other places.\n";

/// What is said above the commands that take away the caps of places without a name.
pub const BY_ID: &str = "\nA place that is gone, or that is part of another run now, is named by its id. This takes such a cap away:\n";

/// What the list leaves out.
pub const LISTED: &str = "A cap that stands in a file, as in the [limits] of a project file, is not listed here, since no answer of the daemon lists those. What was spent does not count what running sessions still hold, nor what a request of unknown cost may have cost. Hive weighs both, so it may refuse work before the cap is spent, and no amount is called left here.";

/// How the other way out is typed.
pub const REMOVES: &str = "hive steer budget remove takes a budget away.";

/// How the router of the home works.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Works {
    /// At which level, by the rules in force.
    pub level: Router,
    /// Whether these are those of before, since the file of rules does not read as it stands now.
    pub is_of_before: bool,
    /// Whether a command set a budget on an account that stands, as far as it is known.
    pub caps_an_account: bool,
    /// The file of rules, whether it is there or not.
    pub file: String,
}

/// The place of a budget in the words that every surface has.
pub fn place_of(place: BudgetOf) -> Place {
    match place {
        BudgetOf::Run { .. } => Place::Run,
        BudgetOf::Project { .. } => Place::Project,
        BudgetOf::Account { .. } => Place::Account,
    }
}

/// The places of `rows`, each once.
fn places(rows: &[Row]) -> Vec<Place> {
    let mut places = Vec::new();
    for row in rows {
        let place = place_of(row.stand.place);
        if !places.contains(&place) {
            places.push(place);
        }
    }
    places
}

/// What a budget of `place` does as the router `works`, beside the others that stand.
pub fn does(works: &Works, place: Place) -> String {
    with_the_file(
        works,
        says_beside(works.level, place, works.caps_an_account),
    )
}

/// What the budgets of `rows` do together as the router `works`.
pub fn do_all(works: &Works, rows: &[Row]) -> String {
    with_the_file(works, says(works.level, &places(rows)))
}

/// `words` of what budgets do, with where the file of rules is and how a budget is taken away.
fn with_the_file(works: &Works, words: Vec<&str>) -> String {
    let file = format!("The file of rules is {}. {REMOVES}", printable(&works.file));
    let mut words = words;
    if works.is_of_before {
        words.push(RULES_OF_BEFORE);
    }
    if words.iter().any(|says| says.contains("file of rules")) {
        words.push(&file);
    }
    words.join("\n")
}

/// A place that the words of the command name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Named {
    /// The place, as the command sends it.
    pub of: BudgetOf,
    /// What it is called, as `the project media/ep-7`.
    pub name: String,
    /// The run that it was taken into, where it is such a one.
    pub counts_as: Option<RunId>,
}

/// The time over which a cap at `place` counts.
pub fn per(place: BudgetOf) -> &'static str {
    match place {
        BudgetOf::Run { .. } => "over its whole life",
        BudgetOf::Project { .. } | BudgetOf::Account { .. } => "on each day",
    }
}

/// The same for the words that every surface has.
fn over(place: BudgetOf) -> Over {
    match place {
        BudgetOf::Run { .. } => Over::Life,
        BudgetOf::Project { .. } | BudgetOf::Account { .. } => Over::Day,
    }
}

/// The command that takes away the cap of `place`, as it is typed.
pub fn takes_away(place: BudgetOf) -> String {
    let (word, id) = match place {
        BudgetOf::Run { run } => ("--run", run.to_string()),
        BudgetOf::Project { project } => ("--project", project.to_string()),
        BudgetOf::Account { account } => ("--account", account.to_string()),
    };
    format!("hive steer budget remove {word} {id}")
}

/// What counts in a budget at `place`, a whole sentence, with the zone `zone` of a day.
fn counts(place: BudgetOf, zone: &Zone) -> String {
    let day = |what: &str| {
        format!(
            "It counts {what}, and begins anew at each midnight in the zone {}.",
            zone.name()
        )
    };
    match place {
        BudgetOf::Run { .. } => {
            "It counts the run with every run below it, and never begins anew.".to_owned()
        }
        BudgetOf::Project { .. } => day("the project with every project below it"),
        BudgetOf::Account { .. } => day("the work of which Hive knows that it runs on the account"),
    }
}

/// The question before a budget of `cap` is set at `named`, where `before` stood until now.
pub fn set(
    named: &Named,
    cap: Money,
    before: Option<&Stand>,
    sum: Option<&CostSum>,
    (zone, works): (&Zone, &Works),
) -> String {
    let (name, per) = (&named.name, per(named.of));
    let was = before.map_or_else(String::new, |before| {
        format!(" The cap was {} until now.", exact(before.cap))
    });
    format!(
        "The budget of {name}: {} {per}.{was}\n{}\n\n{} {}\n\n{}\n\nType yes to set it to {}: ",
        exact(cap),
        does(works, place_of(named.of)),
        counts(named.of, zone),
        of_spent(cap, sum, over(named.of)),
        what(place_of(named.of)).join("\n"),
        exact(cap),
    )
}

/// The question before the budget `stand` of `named` is taken away.
///
/// `stand` is `None` where nobody knows whether one stands.
pub fn take_away(named: &Named, stand: Option<&Stand>) -> String {
    let cap = stand.map_or_else(
        || "nobody knows its cap".to_owned(),
        |stand| format!("{} {}", exact(stand.cap), per(named.of)),
    );
    format!(
        "The budget of {}: {cap}. Every cap that stands elsewhere goes on holding, as the one of a file: the answer names those that hold all of this work, and none that holds a part of it alone. A session that Hive launched under it keeps the cap that its harness got.\nType yes to take it away: ",
        named.name,
    )
}

/// What is said where the budget of `named` is another one than as the question was asked.
pub fn changed(named: &Named, now: Option<&Stand>) -> String {
    let now = now.map_or_else(
        || "none stands there now".to_owned(),
        |now| format!("it is {} {} now", exact(now.cap), per(now.place)),
    );
    format!(
        "Nothing was sent: the budget of {} was changed while the question waited, and {now}. Run the command again to go by that.",
        named.name
    )
}

/// What is said where no command set a budget at `named`, so that none is taken away. `of` is the budget that a run has by
/// another id.
pub fn none_to_take(named: &Named) -> String {
    let counts_as = named.counts_as.map_or_else(String::new, |run| {
        format!(" The run was taken into the run {run}, which may have one: --run {run} names it.")
    });
    format!(
        "No command set a budget of {} that stands, so there is none to take away. A cap that stands in a file is changed in that file.{counts_as}",
        named.name
    )
}

/// What is said once the daemon took a budget of `cap`, or took one away where it is `None`. The cap stands first: a shell may have
/// eaten a part of what was typed, and with `--yes` nothing was said of it before.
pub fn took(
    named: &Named,
    cap: Option<Money>,
    before: Option<&Stand>,
    (event, works): (EventId, &Works),
) -> String {
    let per = per(named.of);
    let was = before.map_or_else(String::new, |before| {
        format!(" It was {} before.", exact(before.cap))
    });
    match cap {
        Some(cap) => {
            let zero = match cap {
                Money::ZERO => format!("{ZERO}\n"),
                _ => String::new(),
            };
            format!(
                "{} {per} is the cap of {} now, recorded as the event {event}.{was}\n{zero}{}\n{GOES_ON}\n",
                exact(cap),
                named.name,
                does(works, place_of(named.of))
            )
        }
        None => format!(
            "The budget of {} is taken away, recorded as the event {event}.{was}\n",
            named.name
        ),
    }
}

/// What else holds all the work of `named`, as the answer says it, and what could not be asked for a cap. `project` gives the path
/// of a project, and `is_away` says that the budget was taken away, where it is said as well that no other cap holds the work.
pub fn beside(
    named: &Named,
    answer: &BudgetAccepted,
    is_away: bool,
    project: &dyn Fn(&str) -> String,
) -> String {
    let mut words = String::new();
    if answer.binds.is_empty() && is_away {
        let _ = writeln!(
            words,
            "Hive found no other cap that holds all of this work. {PART}"
        );
    }
    if !answer.binds.is_empty() {
        words.push_str(
            "These caps hold all of this work too, and this command changes none of them:\n",
        );
        for one in &answer.binds {
            let _ = writeln!(words, "- {}", binds(named, one, project));
        }
        let _ = writeln!(words, "{PART}");
    }
    if !answer.unweighed.is_empty() {
        words.push_str("One more may hold it, since Hive could not ask everything:\n");
        for one in &answer.unweighed {
            let _ = writeln!(words, "- {}", unasked(one, project));
        }
    }
    words
}

/// One cap that holds the work beside the one of the command.
fn binds(named: &Named, one: &StillBinds, project: &dyn Fn(&str) -> String) -> String {
    let cap = match one.unit {
        CapUnit::Money => exact(one.cap),
        CapUnit::Other => "a cap in a unit that this build does not know".to_owned(),
    };
    let per = match one.per {
        CapPer::Run => "over the whole life of the run",
        CapPer::Day => "on each day",
        CapPer::Other => "over a time that this build does not know",
    };
    let place = match (one.place, named.of) {
        (CapPlace::Run { run }, BudgetOf::Run { run: own }) if run == own => "this run".to_owned(),
        (CapPlace::Project { project }, BudgetOf::Project { project: own }) if project == own => {
            "this project".to_owned()
        }
        (CapPlace::Account { account }, BudgetOf::Account { account: own }) if account == own => {
            "this account".to_owned()
        }
        (CapPlace::Run { run }, _) => format!("the run {run}"),
        (CapPlace::Project { project: id }, _) => {
            format!("the project {}", project(&id.to_string()))
        }
        (CapPlace::Account { account }, _) => format!("the account {account}"),
        (CapPlace::Other, _) => "a place that this build does not know".to_owned(),
    };
    let stands = match &one.stands {
        CapStands::Command {} => "set by a command".to_owned(),
        CapStands::ProjectFile { file } | CapStands::AccountsFile { file } => {
            format!("in the file {}", printable(file))
        }
        CapStands::Other => "set in a way that this build does not know".to_owned(),
    };
    format!("{cap} {per} for {place}, {stands}")
}

/// One thing that could not be asked for a cap.
fn unasked(one: &Unasked, project: &dyn Fn(&str) -> String) -> String {
    match one {
        Unasked::ProjectFile { file } => format!(
            "the project file {} does not read, so nobody knows its caps",
            printable(file)
        ),
        Unasked::ProjectAbove { file } => format!(
            "nobody knows which projects stand above the one of the file {}, since the project files do not agree",
            printable(file)
        ),
        Unasked::AccountsFile { file } => {
            format!("the file of the accounts {} does not read", printable(file))
        }
        Unasked::RunAbove {} => "a run above this one is not known".to_owned(),
        Unasked::RunFolder { run } => format!(
            "the folder of the run {run} was not asked for its project files yet, which hold all the same once Hive reads them"
        ),
        Unasked::ProjectUnknown { project: id } => format!(
            "no file gives the project {} any more, so nobody knows what stands above it",
            project(&id.to_string())
        ),
        Unasked::Other => "something that this build does not know".to_owned(),
    }
}

/// The column of the places. Its cells are never cut: a name or an id is what the command that changes a cap takes.
const PLACE: Column = Column {
    head: "budget of",
    align: Align::Left,
    shrinks: false,
};

/// The columns of the figures of the list.
const FIGURES: [Column; 3] = [
    Column {
        head: "cap",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "spent",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "counts",
        align: Align::Left,
        shrinks: false,
    },
];

/// One budget of the list: its place, what stands, and what was spent, where that is known.
#[derive(Clone, Debug)]
pub struct Row {
    /// Its place by name, without an article, as `project media/ep-7`.
    pub name: String,
    /// Whether the daemon has no name of its own for it, so that its cap is changed by its id alone.
    pub by_id: bool,
    /// What stands.
    pub stand: Stand,
    /// What was spent, or `None` where nobody knows it.
    pub spent: Option<CostSum>,
}

/// The names of `rows`, each told apart from every other one: where two read alike, each says its id as well.
fn names(rows: &[Row]) -> Vec<String> {
    let mut times: BTreeMap<&str, usize> = BTreeMap::new();
    for row in rows {
        *times.entry(&row.name).or_default() += 1;
    }
    (rows.iter())
        .map(
            |row| match (times.get(row.name.as_str()), row.stand.place) {
                (Some(0 | 1) | None, _) => row.name.clone(),
                (_, BudgetOf::Run { run }) => format!("{}, {run}", row.name),
                (_, BudgetOf::Project { project }) => format!("{}, {project}", row.name),
                (_, BudgetOf::Account { account }) => format!("{}, {account}", row.name),
            },
        )
        .collect()
}

/// The budgets of `rows` with their figures. Where a name does not fit beside them, each name has a line of its own above its
/// figures, so that none is cut.
fn table(rows: &[Row]) -> String {
    let names = names(rows);
    let cells = |row: &Row| {
        let counts = match row.stand.place {
            BudgetOf::Run { .. } => "its life",
            _ => "today",
        };
        let reached = if row.stand.reached { ", reached" } else { "" };
        let spent = row.spent.as_ref();
        let used_up = match spent {
            Some(sum) if is_used_up(row.stand.cap, sum.money) => ", nothing left",
            _ => "",
        };
        vec![
            exact(row.stand.cap),
            spent.map_or_else(|| "not known".to_owned(), figure::money),
            format!("{counts}{reached}{used_up}"),
        ]
    };
    let mut figures = Table::new(&FIGURES);
    let [cap, spent, counts] = FIGURES;
    let mut beside = Table::new(&[PLACE, cap, spent, counts]);
    for (row, name) in rows.iter().zip(&names) {
        figures.row(cells(row));
        beside.row([vec![name.clone()], cells(row)].concat());
    }
    let figures = figures.render(WIDTH);
    let wide = |text: &str| text.lines().map(width_of).max().unwrap_or(0);
    let widest = names.iter().map(|name| width_of(name)).max().unwrap_or(0);
    if 1 + widest.max(width_of(PLACE.head)) + 1 + wide(&figures) <= WIDTH {
        return beside.render(WIDTH);
    }
    let heads = [PLACE.head].into_iter();
    let heads = heads.chain(names.iter().map(String::as_str));
    heads
        .zip(figures.lines())
        .fold(String::new(), |mut text, (name, line)| {
            let _ = writeln!(text, " {name}\n   {line}");
            text
        })
}

/// The list of the budgets, below what the router does with them, with what it leaves out.
pub fn list(budgets: &Budgets, rows: &[Row], (zone, works): (&Zone, &Works)) -> String {
    let mut words = if rows.is_empty() {
        NONE.to_owned()
    } else {
        let mut by_id = String::new();
        for row in rows.iter().filter(|row| row.by_id) {
            let _ = writeln!(by_id, "  {}", takes_away(row.stand.place));
        }
        if !by_id.is_empty() {
            by_id.insert_str(0, BY_ID);
        }
        let head = zone.head(budgets.at);
        let places = places(rows);
        let is_held = places.iter().any(|place| *place != Place::Account);
        let beside = if is_held {
            &WHAT[..]
        } else {
            what(Place::Account)
        };
        format!(
            "{}\n\n{}{by_id}\nAs of {head}, in the zone {}. {LISTED}\n{}\n",
            do_all(works, rows),
            table(rows),
            zone.name(),
            beside.join("\n")
        )
    };
    if budgets.unread > 0 {
        let _ = writeln!(
            words,
            "{} of the events that say how a budget stands could not be read, so one may be missing here or have another cap.",
            budgets.unread
        );
    }
    words
}
