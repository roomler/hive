//! `hive steer budget`: the person caps what a run, a project or an account may spend (`docs/concepts/cost.md`), sees what was
//! spent of each cap, changes it and takes it away.
//!
//! - `hive steer budget` lists the budgets that commands set, with what was spent ([`stands`]). It calls no amount
//!   left: what is left is what the router has for new work, and no answer of the daemon says yet what is held. No name and no id is
//!   cut there, and a place that is gone stands with the command that takes its cap away.
//! - `hive steer budget set <amount>` with `--run`, `--project` or `--account` sets one, or gives one that stands another
//!   cap, `budgets.set`.
//! - `hive steer budget remove` with the same words takes one away, by the same route with no cap.
//!
//! The contract has these three places and money as the one unit, and every budget refuses work once it is reached. So no word
//! of the command names another place, a unit, or how strict a budget is.
//!
//! A change goes in this order, and each step that fails ends the command before the next, with nothing sent:
//!
//! 1. The words read: the amount as `hive_tui::actions::budget::amount` takes it, and one place.
//! 2. The daemon of the home is found, and one that starts is waited for. One that does not serve the budgets is said before
//!    anything is asked of the person.
//! 3. The place is looked up. A project is named by its path or its id, an account by its name or its id, and a run by its id or
//!    by its name, where one run alone has that name: a cap goes on no run that the command guessed. An id that the daemon
//!    shows no more is taken where a budget stands there, so that it can be taken away.
//! 4. What stands there and what was spent is read. Where the daemon does not say it the command says so and goes on, since a
//!    person who wants to stop what is spent is not to be stopped by a figure that lacks.
//! 5. The person is asked on the standard error, unless `--yes` gives the answer. The question says the amount back. After a yes
//!    the budget is read once more: one that somebody changed while the question waited is not written over, and where it does
//!    not read nothing is sent.
//! 6. The command goes to the daemon, which takes it from the person alone: one that a process of a session sends is refused
//!    there, whatever this command says. Of two that set one place at the same moment the last one holds.
//! 7. The answer says the cap back first and then, asked or not, what a cap does and does not do (`hive_tui::actions::budget::row`): that goes by the
//!    place and by the level of the router. Where nothing is asked, what a budget of an account leaves undone is said before the
//!    command goes out as well, since one that holds nothing is easily taken for one that does.

pub mod says;
pub mod stands;

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use hive_api::contract::budgets::{BudgetAccepted, BudgetBody, BudgetOf, SetUnit};
use hive_api::contract::resource::Resource;
use hive_api::contract::views::{CostSum, ProjectView, RunPage, RunView};
use hive_core::cost::Money;
use hive_core::event::placement::Level;
use hive_core::id::RunId;
use hive_core::time::Timestamp;
use hive_registry::file::Disk;
use hive_rules::list::Origin;
use hive_tui::actions::budget::{Place, Router, amount};
use hive_tui::page::zone::Zone;
use serde_json::{Value as Json, json};

use self::says::{
    MAY_STAND, NOT_READ_AGAIN, NOT_SET, NOT_TAKEN, Named, OLDER_BUILD, ONE_PLACE, Row, Works,
    place_of,
};
use self::stands::{Budgets, Stand};
use super::JSON;
use super::session::{confirmed, judged};
use crate::cli::client::{Api, Client, Commanded, WAIT};
use crate::cli::code::Code;
use crate::cli::look::named::Not;
use crate::cli::look::{self, Fault, Look};
use crate::cli::out::text::printable;
use crate::cli::words::{Call, Command, Kind, Run, Value, Word};
use crate::rules::{file, start, table};

/// The route of a change.
const ROUTE: &str = "budgets.set";

/// The path of a change.
const PATH: &str = "/v1/budgets";

const RUN: Word = Word {
    name: "--run",
    value: Value::Run,
    many: false,
    required: false,
    about: "The run, by its id or its name: it with every run below it, over its whole life.",
};

const PROJECT: Word = Word {
    name: "--project",
    value: Value::Text("project"),
    many: false,
    required: false,
    about: "The project, by its path or its id: it with every project below it, on each day.",
};

const ACCOUNT: Word = Word {
    name: "--account",
    value: Value::Text("account"),
    many: false,
    required: false,
    about: "The account, by its name or its id: the work that runs on it, on each day.",
};

/// The places of which one is named.
const CLASHES: &[(&str, &str)] = &[
    ("--run", "--project"),
    ("--run", "--account"),
    ("--project", "--account"),
];

const AMOUNT: Word = Word {
    name: "<amount>",
    value: Value::Text("amount"),
    many: false,
    required: true,
    about: "The cap with its currency, as 250usd or 12.50usd. 0usd leaves nothing at all.",
};

/// `hive steer budget`, the list, with the two commands that change one.
pub const BUDGET: Command = Command {
    name: "budget",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "The caps on what may be spent, and what was spent of each.",
    words: &[Word {
        about: "Prints the budgets with what was spent as JSON, in millionths of a dollar.",
        ..JSON
    }],
    clashes: &[],
    subcommands: &[SET, REMOVE],
    run: Run::Parsed(list),
};

/// `hive steer budget set <amount>`.
pub const SET: Command = Command {
    name: "set",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Sets the cap of one place, or changes it.",
    words: &[
        AMOUNT,
        RUN,
        PROJECT,
        ACCOUNT,
        Word {
            name: "--yes",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Sets it without asking once more.",
        },
        ANSWER,
    ],
    clashes: CLASHES,
    subcommands: &[],
    run: Run::Parsed(set),
};

/// `hive steer budget remove`.
pub const REMOVE: Command = Command {
    name: "remove",
    phase: 2,
    block: "B38",
    kind: Kind::Local,
    about: "Takes away the cap that a command set at one place.",
    words: &[
        RUN,
        PROJECT,
        ACCOUNT,
        Word {
            name: "--yes",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Takes it away without asking once more.",
        },
        ANSWER,
    ],
    clashes: CLASHES,
    subcommands: &[],
    run: Run::Parsed(remove),
};

/// The word that prints the answer to a change as JSON.
const ANSWER: Word = Word {
    about: "Prints the answer of the daemon as JSON, with the other caps that hold the work.",
    ..JSON
};

/// The daemon of the home, as the command asks it.
pub trait Sets: Api {
    /// The command `body` to `target` under an id of its own, with the whole answer.
    fn set(&self, target: &str, body: &[u8]) -> io::Result<(Commanded, Vec<u8>)>;
}

impl Sets for Client {
    fn set(&self, target: &str, body: &[u8]) -> io::Result<(Commanded, Vec<u8>)> {
        self.command_whole(target, body, WAIT)
    }
}

fn list(call: &mut Call<'_, '_>) -> Code {
    against(call, listed)
}

fn set(call: &mut Call<'_, '_>) -> Code {
    against(call, sets)
}

fn remove(call: &mut Call<'_, '_>) -> Code {
    against(call, removes)
}

/// Runs `does` against the daemon of the home.
fn against(call: &mut Call<'_, '_>, does: fn(&mut Call<'_, '_>, &dyn Sets) -> Code) -> Code {
    match look::started(call.home) {
        Ok(client) => does(call, &client),
        Err(fault) => call.fault(&fault),
    }
}

/// How the router of `home` works: its level by the list of the rules that the daemon published as the one in force, and what the
/// file of rules says now. `budgets` are those that stand, where they are known.
///
/// The list holds the rule of the router where that asks the budgets, and does not say at which level. The file says it, and is
/// taken at its word where it is the one that the list was made of. A list that stands in for a file which did not read at the
/// start says so by its rule [`start::HELD`].
pub fn works(home: &Path, budgets: Option<&Budgets>) -> Works {
    let now = file::read(home, &Disk);
    let table = table::read(home);
    let has_list = table.is_some();
    let level = table.map_or(Router::Unknown, |table| {
        let holds = |name: &str| {
            let mut rules = table.rules.iter();
            rules.any(|row| row.from == Origin::BuiltIn && row.name.as_str() == name)
        };
        if holds(start::HELD) {
            return Router::Refused;
        }
        if !holds(crate::enforce::NAME) {
            return Router::Shadow;
        }
        let of_the_list = now.as_ref().ok();
        let of_the_list = of_the_list.filter(|now| table::said(now) == table.said);
        match of_the_list.and_then(|now| now.settings.router) {
            Some(Level::Advise) => Router::Advise,
            Some(Level::Enforce) => Router::Enforce,
            _ => Router::Unknown,
        }
    });
    Works {
        level,
        caps_an_account: budgets.is_some_and(|all| {
            let mut stands = all.stands.iter();
            stands.any(|one| place_of(one.place) == Place::Account)
        }),
        is_of_before: now.is_err() && has_list && level != Router::Refused,
        file: home.join(file::FILE).display().to_string(),
    }
}

/// Says `words` on the standard error, and gives `code`.
fn said(call: &mut Call<'_, '_>, words: &str, code: Code) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {words}");
    code
}

/// Opens a look on `daemon`, and says once where it is of a later revision.
fn open<'d>(call: &mut Call<'_, '_>, daemon: &'d dyn Sets) -> Result<Look<'d>, Code> {
    let look = Look::open(daemon, None).map_err(|fault| call.fault(&fault))?;
    if let Some(newer) = look.newer() {
        said(call, &newer, Code::Done);
    }
    Ok(look)
}

/// `hive steer budget` against `daemon`.
pub fn listed(call: &mut Call<'_, '_>, daemon: &dyn Sets) -> Code {
    let look = match open(call, daemon) {
        Ok(look) => look,
        Err(code) => return code,
    };
    let budgets = match Budgets::read(&look) {
        Ok(budgets) => budgets,
        Err(fault) => return call.fault(&fault),
    };
    let zone = Zone::or_utc(&look.installation.typed.zone);
    let mut asks = Asks::new(&look);
    let stands = budgets.stands.iter();
    let rows: Vec<Row> = stands.map(|stand| asks.row(stand, budgets.at)).collect();
    if let Some(fault) = asks.fault {
        let words = format!(
            "A question got no answer, and no other was asked after it, so a name and what was spent may be missing: {}",
            fault.sentence()
        );
        said(call, &words, Code::Done);
    }
    if let Some(lost) = look.installation.typed.unknown_events {
        said(call, &lost_events(lost.get()), Code::Done);
    }
    let works = works(call.home, Some(&budgets));
    let raw = json_of(&budgets, &rows, (zone.name(), works.level));
    // The list as JSON names the level, and what a cap does by it is said beside that, whatever the command prints.
    if call.parsed.json() && !rows.is_empty() {
        said(call, &says::do_all(&works, &rows), Code::Done);
    }
    call.show(&raw, |_| says::list(&budgets, &rows, (&zone, &works)))
}

/// What is said where the log lost events, of which one may have been a budget.
fn lost_events(lost: u32) -> String {
    let events = match lost {
        1 => "1 event of the log is lost, which may have been a budget".to_owned(),
        lost => format!("{lost} events of the log are lost, and one may have been a budget"),
    };
    format!("{events}, so a cap may be missing here. hive db check names what is lost.")
}

/// The list as JSON: each place as the command that sets it names it, with amounts in millionths of a dollar, and the level of the
/// router, `null` where the file of rules does not read and `unknown` where nobody could say it. It has no field for what is left, since the command does not know what is held.
fn json_of(budgets: &Budgets, rows: &[Row], (zone, level): (&str, Router)) -> Json {
    let rows: Vec<Json> = (rows.iter())
        .map(|row| {
            let Stand {
                place,
                cap,
                event,
                at,
                reached,
            } = &row.stand;
            json!({
                "place": place,
                "name": row.name,
                "cap": cap,
                "unit": SetUnit::Money,
                "per": if matches!(place, BudgetOf::Run { .. }) { "run" } else { "day" },
                "spent": row.spent,
                "reached": reached,
                "event": event,
                "set_at": at,
            })
        })
        .collect();
    let level = match level {
        Router::Shadow => Some("shadow"),
        Router::Advise => Some("advise"),
        Router::Enforce => Some("enforce"),
        Router::Unknown => Some("unknown"),
        // As in the contract, where `null` says that the file of rules does not read.
        Router::Refused => None,
    };
    json!({
        "at": budgets.at,
        "zone": zone,
        "level": level,
        "budgets": rows,
        "unread": budgets.unread,
    })
}

/// The questions of the list. Each list of the daemon is asked once, and after the first question without an answer no other one is
/// asked: each would wait as long for a daemon that hangs.
struct Asks<'l, 'd> {
    look: &'l Look<'d>,
    projects: Option<Vec<ProjectView>>,
    accounts: Option<Vec<(String, String)>>,
    fault: Option<Fault>,
}

impl<'l, 'd> Asks<'l, 'd> {
    fn new(look: &'l Look<'d>) -> Self {
        Self {
            look,
            projects: None,
            accounts: None,
            fault: None,
        }
    }

    /// The answer to `question`, or `None` where this one or one before it got none.
    fn ask<T>(&mut self, question: impl FnOnce(&Look<'_>) -> Result<T, Fault>) -> Option<T> {
        if self.fault.is_some() {
            return None;
        }
        question(self.look)
            .map_err(|fault| self.fault = Some(fault))
            .ok()
    }

    /// The row of `stand` at `at`. Of a place that the daemon shows no more nobody asks what it spent.
    fn row(&mut self, stand: &Stand, at: Timestamp) -> Row {
        let place = stand.place;
        let (name, by_id, spent) = match place {
            BudgetOf::Run { run } => match self.ask(|look| stands::run(look, run)) {
                Some(Some(view)) => {
                    let is_part = view.run.id != run;
                    let own = run_name(&view);
                    let name = if is_part {
                        format!("run {run}, now part of {own}")
                    } else {
                        format!("run {own}")
                    };
                    let spent = self.ask(|look| stands::of_run(look, view));
                    (name, is_part, spent.flatten())
                }
                answered => (format!("run {run}"), answered.is_some(), None),
            },
            BudgetOf::Project { project } => {
                let id = project.to_string();
                let path = self.project(&id);
                self.named("project", &id, path, (place, at))
            }
            BudgetOf::Account { account } => {
                let id = account.to_string();
                let name = self.account(&id);
                self.named("account", &id, name, (place, at))
            }
        };
        Row {
            name,
            by_id,
            stand: stand.clone(),
            spent,
        }
    }

    /// The row of a `what` with the id `id`, which a list of the daemon names `name` or does not name.
    fn named(
        &mut self,
        what: &str,
        id: &str,
        name: Option<String>,
        (place, at): (BudgetOf, Timestamp),
    ) -> (String, bool, Option<CostSum>) {
        match name {
            Some(name) => {
                let spent = self.ask(|look| stands::spent(look, place, at));
                (format!("{what} {name}"), false, spent.flatten())
            }
            None => (format!("{what} {id}"), self.fault.is_none(), None),
        }
    }

    /// The name of the account of `id`, where the daemon lists it.
    fn account(&mut self, id: &str) -> Option<String> {
        if self.accounts.is_none() {
            let views = self.ask(stands::accounts)?;
            let listed = views.into_iter().filter_map(|view| view.account);
            let listed = listed.map(|one| (one.id.to_string(), one.name.as_str().to_owned()));
            self.accounts = Some(listed.collect());
        }
        let named = self.accounts.iter().flatten().find(|(own, _)| own == id);
        named.map(|(_, name)| printable(name).into_owned())
    }

    /// The path of the project of `id`, where the daemon lists it.
    fn project(&mut self, id: &str) -> Option<String> {
        if self.projects.is_none() {
            self.projects = Some(self.ask(stands::projects)?);
        }
        let mut projects = self.projects.iter().flatten();
        let named = projects.find(|view| view.project.id.to_string() == id);
        named.map(|view| printable(&view.path).into_owned())
    }
}

/// The name of a run with the path of its project, since a run of another project may have the same.
fn run_name(view: &RunView) -> String {
    format!(
        "{} of {}",
        printable(view.run.name.as_str()),
        printable(&view.project_path)
    )
}

/// The one place that the words name, or `None` where they name none.
fn place(call: &Call<'_, '_>) -> Option<(&'static str, String)> {
    ["--run", "--project", "--account"]
        .into_iter()
        .find_map(|word| Some((word, call.parsed.one(word)?.to_owned())))
}

/// Looks up the place that `word` names by `value`. `stands` says whether a budget stands at a place, which is then taken by its
/// id also where the daemon shows it no more.
fn lookup(
    look: &Look<'_>,
    (word, value): (&str, &str),
    stands: &dyn Fn(BudgetOf) -> bool,
) -> Result<Named, Not> {
    let shown = printable(value);
    let gone = |of: BudgetOf, what: &str| {
        stands(of).then(|| Named {
            of,
            name: format!("the {what} {shown}"),
            counts_as: None,
        })
    };
    let none = |what: &str, takes: &str| {
        Not::Named(format!("No {what} is \"{shown}\". {takes}"), Code::NotThere)
    };
    match word {
        "--run" => {
            if let Ok(run) = value.parse::<RunId>() {
                let of = BudgetOf::Run { run };
                return match stands::run(look, run)? {
                    Some(view) if view.run.id == run => Ok(Named {
                        of,
                        name: format!("the run {}", run_name(&view)),
                        counts_as: None,
                    }),
                    Some(view) => Ok(Named {
                        of,
                        name: format!("the run {run}, now part of {}", run_name(&view)),
                        counts_as: Some(view.run.id),
                    }),
                    None => {
                        gone(of, "run").ok_or_else(|| none("run", "hive runs lists them by name."))
                    }
                };
            }
            let view = one_run(look, value)?.ok_or_else(|| {
                none(
                    "run",
                    "It takes the name of a run as hive runs lists it, or an id.",
                )
            })?;
            Ok(Named {
                of: BudgetOf::Run { run: view.run.id },
                name: format!("the run {}", run_name(&view)),
                counts_as: None,
            })
        }
        "--project" => {
            let projects = stands::projects(look)?;
            let found = (projects.iter())
                .find(|view| view.path == value || view.project.id.to_string() == value);
            if let Some(view) = found {
                return Ok(Named {
                    of: BudgetOf::Project {
                        project: view.project.id,
                    },
                    name: format!("the project {}", printable(&view.path)),
                    counts_as: None,
                });
            }
            let by_id = value.parse().ok();
            by_id
                .and_then(|project| gone(BudgetOf::Project { project }, "project"))
                .ok_or_else(|| {
                    none(
                        "project",
                        "It takes the whole path of a project, as media/ep-7, or its id.",
                    )
                })
        }
        _ => {
            let accounts = stands::accounts(look)?;
            let mut listed = accounts.iter().filter_map(|view| view.account.as_ref());
            let found =
                listed.find(|one| one.name.as_str() == value || one.id.to_string() == value);
            if let Some(one) = found {
                return Ok(Named {
                    of: BudgetOf::Account { account: one.id },
                    name: format!("the account {}", printable(one.name.as_str())),
                    counts_as: None,
                });
            }
            let by_id = value.parse().ok();
            by_id
                .and_then(|account| gone(BudgetOf::Account { account }, "account"))
                .ok_or_else(|| {
                    none("account", "It takes the name of an account of your list, as hive accounts shows it with a number, or its id.")
                })
        }
    }
}

/// The one run that has the name `name`, or `None` where none has it. Where several projects have such a run none is taken.
fn one_run(look: &Look<'_>, name: &str) -> Result<Option<RunView>, Not> {
    let params = [("name", name.to_owned()), ("limit", "1000".to_owned())];
    let page = match look.get::<RunPage>("runs.list", "/v1/runs", &params) {
        Ok(page) => page.typed,
        // What no run can be named names none.
        Err(Fault::Refused { problem, .. })
            if problem.error == hive_api::contract::error::ErrorCode::BadParameter =>
        {
            return Ok(None);
        }
        Err(fault) => return Err(fault.into()),
    };
    let mut items = page.items;
    if items.len() < 2 {
        return Ok(items.pop());
    }
    let mut words = format!(
        "\"{}\" names {} runs, and none is taken. Name one by its id:",
        printable(name),
        items.len()
    );
    for view in items.iter().take(20) {
        let _ = write!(words, "\n  {}  {}", view.run.id, run_name(view));
    }
    if items.len() > 20 {
        let _ = write!(words, "\n  and {} more.", items.len() - 20);
    }
    Err(Not::Named(words, Code::Words))
}

/// `hive steer budget set` against `daemon`.
pub fn sets(call: &mut Call<'_, '_>, daemon: &dyn Sets) -> Code {
    let typed = call.parsed.one(AMOUNT.name).unwrap_or_default();
    match amount(typed) {
        Ok(cap) => changes(call, daemon, Some(cap)),
        Err(why) => {
            let words = why.sentence(|text| printable(text).into_owned());
            said(call, &words, Code::Words)
        }
    }
}

/// `hive steer budget remove` against `daemon`.
pub fn removes(call: &mut Call<'_, '_>, daemon: &dyn Sets) -> Code {
    changes(call, daemon, None)
}

/// Gives the place of the words the cap `cap`, or takes its budget away where that is `None` (the module doc).
fn changes(call: &mut Call<'_, '_>, daemon: &dyn Sets, cap: Option<Money>) -> Code {
    let Some((word, value)) = place(call) else {
        return said(call, ONE_PLACE, Code::Words);
    };
    let look = match open(call, daemon) {
        Ok(look) => look,
        Err(code) => return code,
    };
    if !look.serves(Resource::Budgets) {
        return said(call, OLDER_BUILD, Code::Version);
    }
    let budgets = match Budgets::read(&look) {
        Ok(budgets) => Some(budgets),
        Err(fault) => {
            let words = format!(
                "Whether a command set a budget there before is not known: {}",
                fault.sentence()
            );
            said(call, &words, Code::Done);
            None
        }
    };
    let stands = |of: BudgetOf| (budgets.as_ref()).is_some_and(|all| all.of(of).is_some());
    let named = match lookup(&look, (word, &value), &stands) {
        Ok(named) => named,
        Err(not) => return not.said(call),
    };
    let before = budgets.as_ref().and_then(|all| all.of(named.of)).cloned();
    if cap.is_none() && before.is_none() && budgets.as_ref().is_some_and(|all| all.unread == 0) {
        return said(call, &says::none_to_take(&named), Code::NotThere);
    }
    if !call.parsed.flag("--yes") {
        let question = match (cap, &before) {
            (Some(cap), before) => {
                let spent = spent(call, &look, &named, budgets.as_ref());
                let zone = Zone::or_utc(&look.installation.typed.zone);
                let about = (&zone, &works(call.home, budgets.as_ref()));
                says::set(&named, cap, before.as_ref(), spent.as_ref(), about)
            }
            (None, before) => says::take_away(&named, before.as_ref()),
        };
        if !confirmed(call, &question) {
            let not = if cap.is_some() { NOT_SET } else { NOT_TAKEN };
            return said(call, not, Code::Failed);
        }
        if budgets.is_some() {
            match Budgets::read(&look) {
                Ok(now) => {
                    let now = now.of(named.of);
                    if now.map(|one| one.event) != before.as_ref().map(|one| one.event) {
                        return said(call, &says::changed(&named, now), Code::Failed);
                    }
                }
                Err(fault) => {
                    let code = call.fault(&fault);
                    return said(call, NOT_READ_AGAIN, code);
                }
            }
        }
    }
    let is_of_account = place_of(named.of) == Place::Account;
    if cap.is_some() && is_of_account && call.parsed.flag("--yes") {
        let words = says::does(&works(call.home, budgets.as_ref()), Place::Account);
        said(call, &words, Code::Done);
    }
    let works = works(call.home, budgets.as_ref());
    sends(call, daemon, &look, (&named, cap, before.as_ref(), &works))
}

/// What the place of `named` spent by now, or `None` where the daemon does not say it, which is said.
fn spent(
    call: &mut Call<'_, '_>,
    look: &Look<'_>,
    named: &Named,
    budgets: Option<&Budgets>,
) -> Option<CostSum> {
    let at = budgets?.at;
    match stands::spent(look, named.of, at) {
        Ok(spent) => spent,
        Err(fault) => {
            let words = format!("What was spent is not known: {}", fault.sentence());
            said(call, &words, Code::Done);
            None
        }
    }
}

/// Sends the change, and says what came of it.
fn sends(
    call: &mut Call<'_, '_>,
    daemon: &dyn Sets,
    look: &Look<'_>,
    (named, cap, before, works): (&Named, Option<Money>, Option<&Stand>, &Works),
) -> Code {
    let body = BudgetBody {
        place: named.of,
        cap,
        unit: SetUnit::Money,
    };
    let body = serde_json::to_vec(&body).unwrap_or_default();
    let (commanded, whole) = match daemon.set(PATH, &body) {
        Ok((commanded, whole)) => (Ok(commanded), whole),
        Err(error) => (Err(error), Vec::new()),
    };
    let accepted = match judged(ROUTE, commanded, look.is_newer()) {
        Ok(accepted) => accepted,
        Err(not) => {
            let code = call.fault(&not.fault);
            if not.may_stand {
                said(call, MAY_STAND, code);
            }
            return code;
        }
    };
    // The command stands by what every command is answered with, so an answer that says the rest otherwise is no failure of it.
    let beside = serde_json::from_slice::<BudgetAccepted>(&whole).ok();
    let raw = serde_json::from_slice::<Json>(&whole).unwrap_or_default();
    if beside.is_none() {
        said(call, says::BESIDE_UNREAD, Code::Done);
    }
    // The answer as JSON has no place for it, and it is said whatever the command prints.
    let is_said = call.parsed.flag("--yes") && place_of(named.of) == Place::Account;
    if cap.is_some() && call.parsed.json() && !is_said {
        let words = says::does(works, place_of(named.of));
        said(call, &words, Code::Done);
    }
    call.show(&raw, |_| {
        let mut words = says::took(named, cap, before, (accepted.event, works));
        if let Some(beside) = &beside {
            let asks = std::cell::RefCell::new(Asks::new(look));
            let project = |id: &str| {
                let path = asks.borrow_mut().project(id);
                path.unwrap_or_else(|| id.to_owned())
            };
            words.push_str(&says::beside(named, beside, cap.is_none(), &project));
        }
        words
    })
}
