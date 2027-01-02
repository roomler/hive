//! `hive steer budget` against a daemon of a unit test: what it lists, how it reads an amount and a place, what it asks of the
//! person, what it sends, and what it says of each answer.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;
use std::sync::Arc;

use hive_api::contract::REVISION;
use hive_core::id::{AccountId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_registry::file::Disk;
use hive_rules::contract::SanitizerRules;
use hive_rules::guard::{CacheClocks, CacheNow};
use hive_tui::actions::budget::{
    ACCOUNT_LEVEL_UNKNOWN, GOES_ON, HARNESS, LEVEL_UNKNOWN, Router, WHAT, WHAT_OF_ACCOUNT, ZERO,
};
use serde_json::{Value, json};

use super::super::budget::says::{
    BESIDE_UNREAD, BY_ID, LISTED, MAY_STAND, NONE, NOT_READ_AGAIN, NOT_SET, NOT_TAKEN, OLDER_BUILD,
    ONE_PLACE, PART, REMOVES,
};
use super::super::budget::{Sets, listed, removes, sets, works};
use super::{EVENT, Ran, nothing, problem};
use crate::cli::client::{Answered, Api, Commanded, Silent, WAIT};
use crate::cli::code::Code;
use crate::cli::look::fake::{self, Fake, id};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, Call, engine};
use crate::enforce::NoSpawns;
use crate::rules::order::Handles;
use crate::rules::table::{self, Table};
use crate::rules::{file, making};

/// What a daemon of a test answers to a change.
#[derive(Clone)]
enum Then {
    /// `202`, with what else holds the work.
    Takes { binds: Value, unweighed: Value },
    /// `202`, with what every command is answered with and no more.
    TakesAlone,
    /// `409`, or `422`, with the problem.
    Problem(u16, &'static str),
    /// Any other status, with the problem.
    Other(u16, &'static str),
    /// Nothing listens by then.
    Nothing,
    /// No answer comes in time.
    Late,
}

/// The day of the answers, in the zone `UTC`.
const TODAY: &str = "2030-01-07";

/// The question for what `place` spent on `day`, whole: every test asks for the day, and for the place alone.
fn cost_of(place: &str, day: &str) -> String {
    format!("/v1/cost?{place}&from={day}&to={day}")
}

fn of_project(n: u16) -> String {
    format!("project={}", id::<ProjectId>(n))
}

/// A daemon that lists these events of budgets, one list at each look and the last at every later one. It answers a question for a
/// cost only where that names the day and one place whole.
struct Of {
    fake: Fake,
    events: Vec<Value>,
    /// The events of the second page, where there is one.
    second: Option<Value>,
    /// Whether every look after the first one fails.
    fails_later: bool,
    day: &'static str,
    looks: Cell<usize>,
    then: Then,
    sent: RefCell<Vec<Value>>,
}

impl Of {
    fn new(events: &[Value]) -> Self {
        let mut below = fake::project(902, "ep-7");
        below["path"] = json!("media/ep-7");
        below["project"]["parent"] = json!(id::<ProjectId>(901));
        Self {
            fake: Fake::new()
                .with(
                    "/v1/projects",
                    fake::page(json!([fake::project(901, "media"), below,])),
                )
                .with(
                    "/v1/accounts",
                    fake::page(json!([
                        fake::account(910, Some("personal"), Some(1), json!([])),
                        fake::account(911, None, None, json!([])),
                    ])),
                ),
            events: vec![page(events)],
            second: None,
            fails_later: false,
            day: TODAY,
            looks: Cell::new(0),
            then: Then::Takes {
                binds: json!([]),
                unweighed: json!([]),
            },
            sent: RefCell::new(Vec::new()),
        }
    }

    fn then(mut self, then: Then) -> Self {
        self.then = then;
        self
    }

    fn with(mut self, start: &str, answer: Value) -> Self {
        self.fake = self.fake.with(start, answer);
        self
    }

    /// What the events are at the looks after the first one.
    fn later(mut self, events: &[Value]) -> Self {
        self.events.push(page(events));
        self
    }

    /// The project 902 spent `micros` today, with `unpriced` requests of unknown cost.
    fn spending(self, micros: u64, unpriced: u64) -> Self {
        let cost = fake::cost(json!([]), json!([]), fake::amounts(micros, unpriced));
        self.with(&cost_of(&of_project(902), TODAY), cost)
    }

    /// It holds the run `ep-7` of `media` with this cost.
    fn with_a_run(self, micros: u64) -> Self {
        let view = fake::run_view(700, "ep-7", "media", 5, (micros, 0), 1, 0, None);
        let one = format!("/v1/runs/{}", id::<RunId>(700));
        self.with("/v1/runs", fake::page(json!([view])))
            .with(&one, fake::one(view))
    }

    fn sent(&self) -> Vec<Value> {
        self.sent.borrow().clone()
    }
}

impl Api for Of {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if target.starts_with("/v1/cost") {
            let account = cost_of("by=account", self.day);
            let projects = target.starts_with("/v1/cost?project=")
                && target.ends_with(&cost_of("", self.day)["/v1/cost?".len()..]);
            assert!(
                projects || target == account,
                "{target} is no whole question"
            );
        }
        if !target.starts_with("/v1/events") {
            return self.fake.get(target);
        }
        let first = "/v1/events?kind=budget.set,budget.reached&limit=1000";
        if let Some(page) = &self.second
            && target == format!("{first}&after=store.1000")
        {
            return Ok(Answered {
                status: 200,
                body: page.to_string().into_bytes(),
            });
        }
        assert_eq!(target, first, "the events of the budgets alone are read");
        if self.fails_later && self.looks.get() > 0 {
            return Err(nothing());
        }
        if let Some((status, body)) = self.fake.answer(target) {
            return Ok(Answered { status, body });
        }
        let look = self.looks.replace(self.looks.get() + 1);
        let page = &self.events[look.min(self.events.len() - 1)];
        Ok(Answered {
            status: 200,
            body: page.to_string().into_bytes(),
        })
    }
}

impl Sets for Of {
    fn set(&self, target: &str, body: &[u8]) -> io::Result<(Commanded, Vec<u8>)> {
        assert_eq!(target, "/v1/budgets");
        let read = serde_json::from_slice::<hive_api::contract::budgets::BudgetBody>(body);
        self.sent
            .borrow_mut()
            .push(json!(read.expect("the daemon reads the body")));
        let taken = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
        let accepted = || serde_json::from_value(taken.clone()).expect("an answer");
        Ok(match &self.then {
            Then::Takes { binds, unweighed } => {
                let mut whole = taken.clone();
                whole["binds"] = binds.clone();
                whole["unweighed"] = unweighed.clone();
                (
                    Commanded::Accepted(accepted()),
                    whole.to_string().into_bytes(),
                )
            }
            Then::TakesAlone => (
                Commanded::Accepted(accepted()),
                taken.to_string().into_bytes(),
            ),
            Then::Problem(409, error) => (Commanded::Conflict(problem(error)), Vec::new()),
            Then::Problem(_, error) => (Commanded::Refused(problem(error)), Vec::new()),
            Then::Other(status, error) => (
                Commanded::Other(Answered {
                    status: *status,
                    body: serde_json::to_vec(&problem(error)).expect("a problem writes"),
                }),
                Vec::new(),
            ),
            Then::Nothing => return Err(nothing()),
            Then::Late => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    Silent {
                        port: 43_210,
                        wait: WAIT,
                    },
                ));
            }
        })
    }
}

/// A page of `events`.
fn page(events: &[Value]) -> Value {
    json!({
        "cursor": "store.1",
        "at": fake::AT,
        "narrowed": null,
        "items": events,
        "next": null,
    })
}

/// The event `n` at the minute `minute` from the time of the answers, in `run` where it is of one.
fn event(n: u16, minute: i64, kind: &str, run: Option<u16>, data: Value) -> Value {
    let mut event = json!({
        "id": id::<hive_core::event::EventId>(n),
        "at": fake::after(minute),
        "node": fake::NODE,
        "source": "hive",
        "kind": kind,
        "version": 1,
        "data": data,
    });
    if let Some(run) = run {
        event["run"] = json!(id::<RunId>(run));
    }
    if kind == "budget.set" {
        event["actor"] = json!({"kind": "person", "person": fake::PERSON});
    }
    json!({"state": "read", "cursor": format!("store.{n}"), "again": false, "event": event, "stored_version": 1})
}

fn set_at(n: u16, minute: i64, run: Option<u16>, place: Value, cap: Value) -> Value {
    event(
        n,
        minute,
        "budget.set",
        run,
        json!({"budget": place, "cap": cap, "unit": "money"}),
    )
}

/// The event `n` that set the cap of the project 902.
fn of_the_project(n: u16, minute: i64, cap: Value) -> Value {
    set_at(n, minute, None, project(902), cap)
}

fn project(n: u16) -> Value {
    json!({"kind": "project", "project": id::<ProjectId>(n)})
}

/// That the budget of the project 902 was reached at `cap` on the day from `from` to `until`, minutes from now.
fn reached(n: u16, minute: i64, cap: u64, (from, until): (i64, i64)) -> Value {
    let day = json!({"from": fake::after(from), "until": fake::after(until)});
    let data = json!({
        "budget": project(902), "day": day, "cap": cap, "unit": "money", "spent": cap, "unpriced": 0,
    });
    event(n, minute, "budget.reached", None, data)
}

/// Runs `hive steer budget <words>` against `daemon`, with `input` on its standard input.
fn ran(daemon: &Of, words: &[&str], mut input: &[u8]) -> Ran {
    let whole = [&["steer", "budget"], words].concat();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = {
        let Ok(Asked::Run(command, parsed)) = engine::read(crate::cli::COMMANDS, &whole) else {
            panic!("hive {} reads", whole.join(" "));
        };
        let run = match command.name {
            "budget" => listed,
            "set" => sets,
            "remove" => removes,
            other => panic!("hive steer budget {other}"),
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        };
        run(&mut call, daemon)
    };
    Ran {
        code,
        output: String::from_utf8_lossy(&output).into_owned(),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    }
}

/// The line that names the file of rules in the home of these tests and the other way out.
fn way_out() -> String {
    let file = Path::new("home").join("rules.toml");
    format!("The file of rules is {}. {REMOVES}\n", file.display())
}

const SET: &[&str] = &["set", "80usd", "--project", "media/ep-7"];
const REMOVE: &[&str] = &["remove", "--project", "media/ep-7"];

fn and_yes<'w>(words: &[&'w str]) -> Vec<&'w str> {
    [words, &["--yes"]].concat()
}

#[test]
fn a_cap_is_said_back_with_what_was_spent_and_what_it_does_and_is_sent_after_a_yes() {
    let daemon = Of::new(&[]).spending(79_100_000, 0);
    let ran = ran(&daemon, SET, b"yes\n");
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    for said in [
        "The budget of the project media/ep-7: $80.00 on each day.",
        "every project below it, and begins anew at each midnight in the zone UTC.",
        "Today it has spent $79.10, not counting what running sessions still hold.",
        "Type yes to set it to $80.00: ",
    ] {
        assert!(
            ran.errors.contains(said),
            "{said:?} is not in {}",
            ran.errors
        );
    }
    for said in WHAT {
        assert!(
            ran.errors.contains(said),
            "{said:?} is not in {}",
            ran.errors
        );
    }
    assert!(!ran.errors.contains("until now"), "{}", ran.errors);
    assert!(!ran.errors.contains("$0.90"), "{}", ran.errors);
    assert_eq!(
        daemon.sent(),
        [json!({"place": project(902), "cap": 80_000_000, "unit": "money"})]
    );
    assert_eq!(
        ran.output,
        format!(
            "$80.00 on each day is the cap of the project media/ep-7 now, recorded as the event {EVENT}.\n{LEVEL_UNKNOWN}\n{}{GOES_ON}\n",
            way_out()
        )
    );
}

/// No word of the command offers the level at which the router enforces, which nobody is given yet.
#[test]
fn the_words_say_what_holds_at_each_level_and_offer_none_that_nobody_is_given() {
    let daemon = Of::new(&[of_the_project(1, -9, json!(80_000_000))]);
    let set = ran(&daemon, SET, b"");
    let list = ran(&daemon, &[], b"");
    let all = format!("{}{}{}", set.errors, list.output, list.errors);
    assert!(all.contains(LEVEL_UNKNOWN), "{all}");
    assert!(!all.contains("enforce"), "{all}");
    let help = ["budget", "budget set", "budget remove"].map(|command| {
        let path: Vec<&str> = ["steer"].into_iter().chain(command.split(' ')).collect();
        let path = crate::cli::words::path_of(crate::cli::COMMANDS, &path);
        crate::cli::words::help::of_one(command, path.last().expect("the command"))
    });
    for help in help {
        assert!(
            !help.contains("enforce") && !help.contains("soft"),
            "{help}"
        );
    }
}

#[test]
fn a_line_that_does_not_say_yes_sends_nothing() {
    let stands = [of_the_project(1, -9, json!(50_000_000))];
    for input in [&b"no\n"[..], b"\n", b"", b"yes", b"80\n"] {
        for (words, not) in [(SET, NOT_SET), (REMOVE, NOT_TAKEN)] {
            let daemon = Of::new(&stands);
            let ran = ran(&daemon, words, input);
            assert_eq!(ran.code, Code::Failed, "{}", ran.errors);
            assert!(ran.errors.contains(not), "{}", ran.errors);
            assert_eq!((daemon.sent().len(), ran.output.as_str()), (0, ""));
        }
    }
}

#[test]
fn another_cap_names_the_one_that_it_replaces_and_taking_it_away_sends_no_cap() {
    let stands = [
        of_the_project(1, -9, json!(50_000_000)),
        of_the_project(2, -5, json!(60_500_000)),
    ];
    let daemon = Of::new(&stands);
    let set = ran(&daemon, SET, b"y\n");
    assert!(
        set.errors.contains("The cap was $60.50 until now."),
        "{}",
        set.errors
    );
    assert!(
        set.output.contains("It was $60.50 before."),
        "{}",
        set.output
    );
    let remove = ran(&daemon, REMOVE, b"y\n");
    assert_eq!(remove.code, Code::Done, "{}", remove.errors);
    assert!(
        remove.errors.contains("$60.50 on each day"),
        "{}",
        remove.errors
    );
    assert!(remove.output.contains("is taken away"), "{}", remove.output);
    assert!(
        !remove.output.contains(GOES_ON),
        "no cap is left: {}",
        remove.output
    );
    let caps: Vec<Value> = daemon.sent().iter().map(|one| one["cap"].clone()).collect();
    assert_eq!(caps, [json!(80_000_000), Value::Null]);
}

#[test]
fn a_cap_that_is_spent_already_says_so_before_the_yes() {
    for (cap, words) in [
        (
            "79.1usd",
            "Today it has spent $79.10, so nothing is left for the rest of this day. The next day has the whole cap again.".to_owned(),
        ),
        ("0usd", format!("Today it has spent $79.10. {ZERO}")),
    ] {
        let daemon = Of::new(&[]).spending(79_100_000, 0);
        let ran = ran(&daemon, &["set", cap, "--project", "media/ep-7"], b"");
        assert!(ran.errors.contains(&words), "{}", ran.errors);
    }
    let daemon = Of::new(&[]).spending(1_000_000, 2);
    let ran = ran(&daemon, SET, b"");
    let said = "at least $1.00 (2 requests of unknown cost), not counting what running sessions still hold.";
    assert!(ran.errors.contains(said), "{}", ran.errors);
}

#[test]
fn an_amount_that_is_none_asks_the_daemon_nothing() {
    for (amount, said) in [
        ("50", "names no currency"),
        ("80eur", "\"eur\" is no currency"),
        ("1,000usd", "no comma"),
        ("0.0000001usd", "It rounds no cap"),
        ("9007199254.740992usd", "more than Hive counts"),
        ("80\u{1b}[2Jusd", "no currency"),
    ] {
        let daemon = Of::new(&[]);
        let ran = ran(
            &daemon,
            &["set", amount, "--project", "media", "--yes"],
            b"",
        );
        assert_eq!(ran.code, Code::Words, "{amount}");
        assert!(ran.errors.contains(said), "{amount}: {}", ran.errors);
        assert!(!ran.errors.contains('\u{1b}'), "{:?}", ran.errors);
        assert!(daemon.fake.asked().is_empty() && daemon.sent().is_empty());
    }
}

#[test]
fn a_change_names_one_place_that_the_daemon_has() {
    let daemon = Of::new(&[]);
    for words in [&["set", "5usd", "--yes"][..], &["remove", "--yes"]] {
        let ran = ran(&daemon, words, b"");
        assert_eq!(
            (ran.code, ran.errors.contains(ONE_PLACE)),
            (Code::Words, true)
        );
    }
    let two = [
        "steer",
        "budget",
        "set",
        "5usd",
        "--run",
        "a",
        "--project",
        "b",
    ];
    assert!(engine::read(crate::cli::COMMANDS, &two).is_err());
    for (word, value) in [
        ("--project", "media/ep-8"),
        ("--project", "media/ep-7,media"),
        ("--account", "somebody"),
        // One that no list names has a fingerprint alone.
        ("--account", "3f9a0c12b7e4d561"),
        ("--run", "nothing"),
    ] {
        let ran = ran(&daemon, &["set", "5usd", word, value, "--yes"], b"");
        assert_eq!(ran.code, Code::NotThere, "{value}: {}", ran.errors);
    }
    assert!(daemon.sent().is_empty());
}

#[test]
fn each_place_is_sent_by_its_id_and_named_by_its_name() {
    let account = json!({"kind": "account", "account": id::<AccountId>(910)});
    let run = json!({"kind": "run", "run": id::<RunId>(700)});
    let by_id = id::<RunId>(700).to_string();
    let (of_project, of_purse) = (
        id::<ProjectId>(902).to_string(),
        id::<AccountId>(910).to_string(),
    );
    let account_by_id = account.clone();
    for (word, value, place, said) in [
        ("--project", "media", project(901), "the project media:"),
        ("--account", "personal", account, "the account personal:"),
        (
            "--run",
            "ep-7",
            run.clone(),
            "the run ep-7 of media: $5.00 over its whole life.",
        ),
        (
            "--project",
            &of_project,
            project(902),
            "the project media/ep-7:",
        ),
        (
            "--account",
            &of_purse,
            account_by_id,
            "the account personal:",
        ),
        ("--run", &by_id, run, "the run ep-7 of media:"),
    ] {
        let daemon = Of::new(&[]).with_a_run(4_000_000);
        let ran = ran(&daemon, &["set", "5usd", word, value], b"yes\n");
        assert_eq!(ran.code, Code::Done, "{value}: {}", ran.errors);
        assert!(
            ran.errors.contains(said),
            "{said:?} is not in {}",
            ran.errors
        );
        assert_eq!(daemon.sent()[0]["place"], place);
    }
}

/// Two projects may each have a run of one name, and a cap on the wrong one holds nothing.
#[test]
fn a_name_that_two_runs_have_takes_neither() {
    let of = |n, path| fake::run_view(n, "ep-7", path, 5, (0, 0), 1, 0, None);
    let two = fake::page(json!([of(700, "media"), of(701, "books")]));
    let daemon = Of::new(&[]).with("/v1/runs", two);
    let ran = ran(&daemon, &["set", "5usd", "--run", "ep-7", "--yes"], b"");
    assert_eq!(ran.code, Code::Words);
    for said in [
        "names 2 runs, and none is taken",
        "ep-7 of media",
        "ep-7 of books",
    ] {
        assert!(ran.errors.contains(said), "{}", ran.errors);
    }
    assert!(daemon.sent().is_empty());
}

#[test]
fn a_budget_of_a_place_that_the_daemon_shows_no_more_is_taken_away_by_its_id() {
    let gone = id::<ProjectId>(950).to_string();
    let words = ["remove", "--project", &gone, "--yes"];
    let daemon = Of::new(&[set_at(1, -9, None, project(950), json!(5_000_000))]);
    assert_eq!(ran(&daemon, &words, b"").code, Code::Done);
    assert_eq!(daemon.sent()[0]["cap"], Value::Null);
    let daemon = Of::new(&[]);
    assert_eq!(ran(&daemon, &words, b"").code, Code::NotThere);
    assert!(daemon.sent().is_empty());
}

#[test]
fn where_no_command_set_one_there_is_none_to_take_away() {
    let taken = of_the_project(2, -5, Value::Null);
    for events in [vec![], vec![of_the_project(1, -9, json!(5)), taken]] {
        let daemon = Of::new(&events);
        let ran = ran(&daemon, &and_yes(REMOVE), b"");
        assert_eq!(ran.code, Code::NotThere);
        assert!(
            ran.errors.contains("there is none to take away"),
            "{}",
            ran.errors
        );
        assert!(daemon.sent().is_empty());
    }
}

/// Two who set the budget of one place: the one who was asked first does not write over what came meanwhile.
#[test]
fn a_budget_that_was_changed_while_the_question_waited_is_not_written_over() {
    let before = of_the_project(1, -9, json!(50_000_000));
    let other = of_the_project(2, -1, json!(60_000_000));
    let none = of_the_project(3, -1, Value::Null);
    for (first, then, said) in [
        (
            vec![before.clone()],
            vec![before.clone(), other.clone()],
            "it is $60.00 on each day now",
        ),
        (
            vec![before.clone()],
            vec![before, none],
            "none stands there now",
        ),
        (vec![], vec![other], "it is $60.00 on each day now"),
    ] {
        let daemon = Of::new(&first).later(&then);
        let ran = ran(&daemon, SET, b"yes\n");
        assert_eq!(ran.code, Code::Failed);
        assert!(
            ran.errors.contains(said),
            "{said:?} is not in {}",
            ran.errors
        );
        assert!(daemon.sent().is_empty(), "{said}");
    }
}

#[test]
fn the_answer_names_what_else_holds_the_work_and_what_could_not_be_asked() {
    let file = json!({"kind": "project_file", "file": "media/.hive/project.toml"});
    let of = |place: Value, cap: u64, per: &str, stands: &Value| json!({"place": place, "cap": cap, "unit": "money", "per": per, "stands": stands});
    let binds = json!([
        of(project(902), 40_000_000, "day", &file),
        of(project(901), 90_500_000, "day", &json!({"kind": "command"})),
        of(
            json!({"kind": "swarm"}),
            1,
            "month",
            &json!({"kind": "organisation"})
        ),
    ]);
    let unweighed = json!([
        file,
        {"kind": "project_above", "file": "media/.hive/project.toml"},
        {"kind": "accounts_file", "file": "accounts.toml"},
        {"kind": "run_above"},
        {"kind": "run_folder", "run": id::<RunId>(700)},
        {"kind": "project_unknown", "project": id::<ProjectId>(901)},
        {"kind": "node"},
    ]);
    let daemon = Of::new(&[]).then(Then::Takes { binds, unweighed });
    let set = ran(&daemon, &and_yes(SET), b"");
    for said in [
        "- $40.00 on each day for this project, in the file media/.hive/project.toml\n",
        "- $90.50 on each day for the project media, set by a command\n",
        "a place that this build does not know, set in a way that this build does not know",
        "- the project file media/.hive/project.toml does not read",
        "- a run above this one is not known\n",
        "was not asked for its project files yet",
        "- no file gives the project media any more",
        "- something that this build does not know\n",
    ] {
        assert!(
            set.output.contains(said),
            "{said:?} is not in {}",
            set.output
        );
    }
    let json = ran(&daemon, &[&and_yes(SET)[..], &["--json"]].concat(), b"");
    let json: Value = serde_json::from_str(&json.output).expect("the answer as JSON");
    assert_eq!(json["binds"][0]["cap"], 40_000_000);
    assert_eq!(json["unweighed"][3]["kind"], "run_above");
    let daemon = Of::new(&[]).then(Then::TakesAlone);
    let ran = ran(&daemon, &and_yes(SET), b"");
    assert_eq!(ran.code, Code::Done, "the command stands");
    assert!(ran.errors.contains(BESIDE_UNREAD), "{}", ran.errors);
}

#[test]
fn each_answer_that_takes_nothing_has_its_code_and_says_where_it_may_stand() {
    for (then, code, said, may_stand) in [
        (
            Then::Problem(422, "command_refused"),
            Code::Failed,
            "422 command_refused",
            false,
        ),
        (
            Then::Problem(409, "command_conflict"),
            Code::Failed,
            "409 command_conflict",
            false,
        ),
        (
            Then::Other(404, "not_found"),
            Code::NotThere,
            "404 not_found",
            false,
        ),
        (
            Then::Other(400, "bad_body"),
            Code::Failed,
            "400 bad_body",
            false,
        ),
        (
            Then::Other(501, "not_built"),
            Code::Version,
            "501 not_built",
            false,
        ),
        (
            Then::Other(500, "internal"),
            Code::Failed,
            "500 internal",
            true,
        ),
        (Then::Nothing, Code::NoDaemon, "No daemon", true),
        (Then::Late, Code::Failed, "did not answer within 10 s", true),
    ] {
        let daemon = Of::new(&[]).then(then);
        let ran = ran(&daemon, &and_yes(SET), b"");
        assert_eq!(ran.code, code, "{said}: {}", ran.errors);
        assert!(
            ran.errors.contains(said),
            "{said:?} is not in {}",
            ran.errors
        );
        assert_eq!(ran.errors.contains(MAY_STAND), may_stand, "{}", ran.errors);
        assert_eq!(ran.output, "", "{said}");
        assert_eq!(daemon.sent().len(), 1, "{said}: it is sent once");
    }
}

#[test]
fn a_daemon_that_takes_no_budget_is_said_before_the_question() {
    let mut older = fake::installation("UTC");
    let serves = older["serves"].as_array_mut().expect("what it serves");
    serves.retain(|one| one != "budgets");
    let daemon = Of::new(&[]).with("/v1/installation", older);
    for words in [SET, REMOVE] {
        let ran = ran(&daemon, words, b"yes\n");
        assert_eq!(ran.code, Code::Version);
        assert!(ran.errors.contains(OLDER_BUILD), "{}", ran.errors);
        assert!(!ran.errors.contains("Type yes"), "{}", ran.errors);
    }
    let mut later = fake::installation("UTC");
    later["api"]["revision"] = json!(REVISION + 1);
    let daemon = Of::new(&[]).with("/v1/installation", later);
    let ran = ran(&daemon, &and_yes(SET), b"");
    assert_eq!(ran.code, Code::Done);
    assert!(ran.errors.contains("speaks revision"), "{}", ran.errors);
}

/// A person who wants to stop what is spent is not held up by a figure that lacks.
#[test]
fn a_cap_is_set_also_where_the_daemon_says_neither_what_stands_nor_what_was_spent() {
    let mut daemon = Of::new(&[]);
    daemon.fake = (daemon.fake)
        .refusing("/v1/events", 500, "internal")
        .refusing("/v1/cost", 500, "internal");
    let set = ran(&daemon, SET, b"yes\n");
    assert_eq!(set.code, Code::Done, "{}", set.errors);
    for said in [
        "budget there before is not known",
        "What it has spent is not known here.",
    ] {
        assert!(
            set.errors.contains(said),
            "{said:?} is not in {}",
            set.errors
        );
    }
    let remove = ran(&daemon, REMOVE, b"yes\n");
    assert!(
        remove.errors.contains("nobody knows its cap"),
        "{}",
        remove.errors
    );
    assert_eq!(daemon.sent().len(), 2);
}

#[test]
fn the_list_of_none_says_how_one_is_set() {
    let ran = ran(&Of::new(&[]), &[], b"");
    assert_eq!(
        (ran.code, ran.output.as_str(), ran.errors.as_str()),
        (Code::Done, NONE, "")
    );
}

#[test]
fn the_list_holds_each_budget_that_stands_with_what_was_spent() {
    let account = |reference: Value| json!({"kind": "account", "account": reference});
    let listed = json!({"kind": "listed", "account": id::<AccountId>(910)});
    let unlisted = json!({"kind": "fingerprint", "fingerprint": "3f9a0c12b7e4d561"});
    let events = [
        // The later of two holds, whatever the order in the log.
        of_the_project(4, -4, json!(80_000_000)),
        of_the_project(1, -9, json!(5_000_000)),
        set_at(2, -8, Some(700), json!({"kind": "run"}), json!(250_000_000)),
        set_at(3, -7, None, account(listed), json!(0)),
        // No list names this one, so it holds no work.
        set_at(5, -3, None, account(unlisted), json!(7_000_000)),
        // This one was taken away.
        set_at(6, -3, None, project(901), json!(7_000_000)),
        set_at(7, -2, None, project(901), Value::Null),
        reached(8, -1, 80_000_000, (-60, 60)),
    ];
    let daemon = Of::new(&events)
        .with_a_run(229_120_000)
        .spending(79_100_000, 1);
    let list = ran(&daemon, &[], b"");
    assert_eq!((list.code, list.errors.as_str()), (Code::Done, ""));
    let table: Vec<&str> = list.output.lines().skip(4).take(4).collect();
    // What a budget does goes by its place, so each sort of place that the list holds has its words.
    let does = format!("{LEVEL_UNKNOWN}\n{ACCOUNT_LEVEL_UNKNOWN}\n{}", way_out());
    assert!(list.output.starts_with(&does), "{}", list.output);
    assert_eq!(
        table,
        [
            " budget of               cap  spent               counts",
            " run ep-7 of media   $250.00  $229.12             its life",
            " project media/ep-7   $80.00  $79.10 +1 unpriced  today, reached",
            " account personal      $0.00  $0.00               today, nothing left",
        ],
        "{}",
        list.output
    );
    assert!(list.output.contains(LISTED), "{}", list.output);
    for said in WHAT {
        assert!(
            list.output.contains(said),
            "{said:?} is not in {}",
            list.output
        );
    }
    let json = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&json.output).expect("the list as JSON");
    assert_eq!(json["budgets"].as_array().map(Vec::len), Some(3));
    assert_eq!(json["budgets"][1]["place"], project(902));
    for row in json["budgets"].as_array().into_iter().flatten() {
        assert_eq!(row.get("left"), None, "nobody knows what is held: {row}");
    }
    assert_eq!(
        json["budgets"][1]["spent"],
        json!({"money": 79_100_000, "unpriced": 1})
    );
    assert_eq!(json["budgets"][1]["reached"], true);
    let per = [0, 1, 2].map(|at| json["budgets"][at]["per"].clone());
    assert_eq!(per, ["run", "day", "day"]);
    assert_eq!(
        (&json["unread"], &json["level"]),
        (&json!(0), &json!("unknown"))
    );
}

#[test]
fn a_budget_is_reached_by_an_event_of_its_cap_and_of_this_day_alone() {
    let set = of_the_project(1, -90, json!(80_000_000));
    for (more, is_reached) in [
        (vec![reached(2, -5, 80_000_000, (-60, 60))], true),
        // The same cap again changes nothing, and another one between the two does.
        (
            vec![
                reached(2, -5, 80_000_000, (-60, 60)),
                of_the_project(3, -4, json!(80_000_000)),
            ],
            true,
        ),
        (
            vec![
                reached(2, -5, 80_000_000, (-60, 60)),
                of_the_project(3, -4, json!(90_000_000)),
                of_the_project(4, -3, json!(80_000_000)),
            ],
            false,
        ),
        (vec![reached(2, -70, 80_000_000, (-90, -60))], false),
        (vec![reached(2, -70, 80_000_000, (-90, 0))], false),
        // A project file has the same place with a cap of its own.
        (vec![reached(2, -5, 70_000_000, (-60, 60))], false),
    ] {
        let events = [vec![set.clone()], more].concat();
        let ran = ran(&Of::new(&events), &["--json"], b"");
        let json: Value = serde_json::from_str(&ran.output).expect("the list as JSON");
        assert_eq!(json["budgets"][0]["reached"], is_reached, "{events:?}");
    }
}

/// A run holds the runs below it at any depth, one that hangs on a run which was taken into it as well, and no other.
#[test]
fn a_run_spends_what_the_runs_below_it_spend() {
    let of = |n: u16, parent: Option<u16>, micros: u64| {
        let mut view = fake::run_view(n, &format!("run-{n}"), "media", 5, (micros, 0), 1, 0, None);
        view["run"]["parent"] = json!(parent.map(id::<RunId>));
        if parent.is_some() {
            view["run"]["trigger"] = json!("run");
            view["run"]["started_by"] =
                json!({"kind": "agent", "agent": id::<hive_core::id::AgentId>(1)});
        }
        view
    };
    let top = of(700, None, 1_000_000);
    let runs = json!([
        of(705, Some(704), 16_000_000),
        of(704, None, 8_000_000),
        of(703, Some(799), 4_000_000),
        of(702, Some(701), 2_000_000),
        of(701, Some(700), 500_000),
        top,
    ]);
    let path = |n: u16| format!("/v1/runs/{}", id::<RunId>(n));
    let set = set_at(1, -9, Some(700), json!({"kind": "run"}), json!(250_000_000));
    let daemon = Of::new(&[set])
        .with("/v1/runs", fake::page(runs))
        .with(&path(700), fake::one(top.clone()))
        .with(&path(799), fake::one(top));
    let ran = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&ran.output).expect("the list as JSON");
    assert_eq!(
        json["budgets"][0]["spent"]["money"], 7_500_000,
        "{}",
        ran.errors
    );
}

/// A run that was taken into another one keeps the budget that a command gave it.
#[test]
fn a_run_that_is_part_of_another_one_is_named_by_both() {
    let view = fake::run_view(701, "ep-8", "media", 5, (0, 0), 1, 0, None);
    let old = id::<RunId>(700).to_string();
    let set = set_at(1, -9, Some(700), json!({"kind": "run"}), json!(5_000_000));
    let daemon = Of::new(&[set])
        .with("/v1/runs", fake::page(json!([view])))
        .with(&format!("/v1/runs/{old}"), fake::one(view));
    let whole = ran(&daemon, &[], b"");
    let takes_away = format!("{BY_ID}  hive steer budget remove --run {old}\n");
    assert!(whole.output.contains(&takes_away), "{}", whole.output);
    let list = ran(&daemon, &["--json"], b"");
    assert!(
        list.output
            .contains(&format!("run {old}, now part of ep-8 of media")),
        "{}",
        list.output
    );
    assert_eq!(
        ran(&daemon, &["remove", "--run", &old, "--yes"], b"").code,
        Code::Done
    );
    assert_eq!(daemon.sent()[0]["place"]["run"], old);
    let none = Of::new(&[]).with(
        &format!("/v1/runs/{old}"),
        daemon
            .fake
            .answer(&format!("/v1/runs/{old}"))
            .map(|(_, body)| serde_json::from_slice(&body).expect("a run"))
            .expect("the run"),
    );
    let ran = ran(&none, &["remove", "--run", &old, "--yes"], b"");
    let other = id::<RunId>(701);
    assert!(
        ran.errors.contains(&format!("--run {other} names it")),
        "{}",
        ran.errors
    );
}

#[test]
fn the_list_says_what_may_be_missing() {
    let unread = json!({"state": "later", "cursor": "store.2", "again": false});
    let mut lost = fake::installation("UTC");
    lost["unknown_events"] = json!(2);
    let daemon = Of::new(&[of_the_project(1, -9, json!(5)), unread]).with("/v1/installation", lost);
    let json = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&json.output).expect("the list as JSON");
    assert_eq!(json["unread"], 1);
    let list = ran(&daemon, &[], b"");
    assert!(
        list.errors.contains("2 events of the log are lost"),
        "{}",
        list.errors
    );
    assert!(
        list.output.contains("$0.000005"),
        "no cap is cut: {}",
        list.output
    );
    assert!(
        list.output
            .contains("1 of the events that say how a budget stands could not be read"),
        "{}",
        list.output
    );
    let mut silent = Of::new(&[of_the_project(1, -9, json!(5))]);
    silent.fake = silent.fake.refusing("/v1/cost", 500, "internal");
    let list = ran(&silent, &[], b"");
    assert_eq!(list.code, Code::Done);
    assert!(
        list.errors.contains("A question got no answer"),
        "{}",
        list.errors
    );
    assert!(list.output.contains("not known"), "{}", list.output);
}

/// What a cap does is said after it, asked or not, and the cap stands first: a shell may have eaten a part of what was typed.
#[test]
fn a_cap_set_without_a_question_is_said_back_first_with_what_it_does() {
    for (cap, first) in [
        ("50usd", "$50.00 on each day is the cap"),
        ("0usd", "$0.00 on each day is the cap"),
    ] {
        let words = ["set", cap, "--project", "media/ep-7"];
        let asked = ran(&Of::new(&[]), &words, b"yes\n");
        let unasked = ran(&Of::new(&[]), &and_yes(&words), b"");
        assert_eq!((unasked.code, &unasked.output), (Code::Done, &asked.output));
        assert!(unasked.output.starts_with(first), "{}", unasked.output);
        let said = asked.errors.find(LEVEL_UNKNOWN).expect("it is said");
        let figures = asked
            .errors
            .find("Today it has spent")
            .expect("and after it the figures");
        assert!(said < figures, "{}", asked.errors);
        // What --json prints has no place for it, so it is said beside that.
        let json = ran(
            &Of::new(&[]),
            &[&and_yes(&words)[..], &["--json"]].concat(),
            b"",
        );
        assert!(json.errors.contains(LEVEL_UNKNOWN), "{}", json.errors);
        for said in [LEVEL_UNKNOWN, GOES_ON] {
            assert!(
                unasked.output.contains(said),
                "{said:?} is not in {}",
                unasked.output
            );
        }
        assert_eq!(
            unasked.output.contains(ZERO),
            cap == "0usd",
            "{}",
            unasked.output
        );
    }
}

/// The day is the one of the zone of the installation, a project is asked for by itself, and an account has its own row.
#[test]
fn what_was_spent_is_that_of_the_place_on_this_day() {
    let listed = |n: u16| json!({"kind": "listed", "account": id::<AccountId>(n)});
    let account = json!({"kind": "account", "account": listed(910)});
    let events = [
        of_the_project(1, -9, json!(80_000_000)),
        set_at(2, -8, None, account, json!(50_000_000)),
    ];
    for (zone, day) in [("UTC", TODAY), ("Pacific/Pago_Pago", "2030-01-06")] {
        let row = |n: u16, micros| json!({"key": [{"by": "account", "account": listed(n)}], "amounts": fake::amounts(micros, 0)});
        let rows = json!([row(911, 9_000_000), row(910, 3_000_000)]);
        let accounts = fake::cost(json!(["account"]), rows, fake::amounts(12_000_000, 0));
        let own = fake::cost(json!([]), json!([]), fake::amounts(5_000_000, 0));
        let mut daemon = Of::new(&events)
            .with("/v1/installation", fake::installation(zone))
            .with(&cost_of("by=account", day), accounts)
            .with(&cost_of(&of_project(902), day), own);
        daemon.day = day;
        let list = ran(&daemon, &["--json"], b"");
        let json: Value = serde_json::from_str(&list.output).expect("the list as JSON");
        let spent = |at: usize| json["budgets"][at]["spent"]["money"].clone();
        assert_eq!(
            (spent(0), spent(1)),
            (json!(5_000_000), json!(3_000_000)),
            "{zone}: {}",
            list.errors
        );
    }
}

#[test]
fn the_events_past_the_first_page_count() {
    let mut first = page(&[of_the_project(1, -9, json!(80_000_000))]);
    first["next"] = json!("store.1000");
    let second = page(&[
        of_the_project(2, -8, json!(90_000_000)),
        set_at(3, -7, None, project(901), json!(7_000_000)),
    ]);
    let mut daemon = Of::new(&[]);
    daemon.events = vec![first];
    daemon.second = Some(second);
    let list = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&list.output).expect("the list as JSON");
    let caps: Vec<&Value> = json["budgets"]
        .as_array()
        .expect("the budgets")
        .iter()
        .map(|one| &one["cap"])
        .collect();
    assert_eq!(caps, [&json!(7_000_000), &json!(90_000_000)]);
}

/// The runs below a run are on any page up to its own start.
#[test]
fn a_run_spends_what_a_run_on_the_second_page_spends() {
    let of = |n: u16, micros: u64| {
        fake::run_view(n, &format!("run-{n}"), "media", 5, (micros, 0), 1, 0, None)
    };
    let mut below = of(701, 2_000_000);
    below["run"]["parent"] = json!(id::<RunId>(700));
    below["run"]["trigger"] = json!("run");
    below["run"]["started_by"] = json!({"kind": "agent", "agent": id::<hive_core::id::AgentId>(1)});
    let mut first = fake::page(json!([of(702, 8_000_000)]));
    first["next"] = json!("store.9");
    let top = of(700, 1_000_000);
    let set = set_at(1, -9, Some(700), json!({"kind": "run"}), json!(250_000_000));
    let daemon = Of::new(&[set])
        .with("/v1/runs?limit=1000", first)
        .with(
            "/v1/runs?limit=1000&next=store.9",
            fake::page(json!([below, top.clone()])),
        )
        .with(&format!("/v1/runs/{}", id::<RunId>(700)), fake::one(top));
    let list = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&list.output).expect("the list as JSON");
    assert_eq!(
        json["budgets"][0]["spent"]["money"], 3_000_000,
        "{}",
        list.errors
    );
}

/// An event that names an account by its fingerprint is of the account of the list that carries it.
#[test]
fn a_budget_of_a_fingerprint_is_that_of_the_account_that_carries_it() {
    let mut carries = fake::account(910, Some("personal"), Some(1), json!([]));
    carries["account"]["fingerprint"] = json!("3f9a0c12b7e4d561");
    let print = json!({"kind": "fingerprint", "fingerprint": "3f9a0c12b7e4d561"});
    let set = set_at(
        1,
        -9,
        None,
        json!({"kind": "account", "account": print}),
        json!(5_000_000),
    );
    let daemon = Of::new(&[set]).with("/v1/accounts", fake::page(json!([carries])));
    let list = ran(&daemon, &["--json"], b"");
    let json: Value = serde_json::from_str(&list.output).expect("the list as JSON");
    assert_eq!(
        json["budgets"][0]["name"], "account personal",
        "{}",
        list.errors
    );
}

/// The id of a place that is gone is the one word that takes its cap away, so it stands whole with that command, and the list asks
/// nothing of what it spent.
#[test]
fn a_place_that_is_gone_stands_by_its_whole_id_with_the_command_that_takes_its_cap_away() {
    let account =
        json!({"kind": "account", "account": {"kind": "listed", "account": id::<AccountId>(951)}});
    let daemon = Of::new(&[
        set_at(1, -9, None, project(950), json!(250_000_000)),
        set_at(2, -8, None, account, json!(70_000_000)),
        of_the_project(3, -7, json!(80_000_000)),
        set_at(4, -6, Some(700), json!({"kind": "run"}), json!(5_000_000)),
    ]);
    let mut gone = daemon;
    gone.fake = gone.fake.refusing("/v1/runs/", 404, "not_found");
    let list = ran(&gone, &[], b"");
    assert_eq!((list.code, list.errors.as_str()), (Code::Done, ""));
    let (run, project, purse) = (id::<RunId>(700), id::<ProjectId>(950), id::<AccountId>(951));
    for said in [
        format!(" project {project}  $250.00  "),
        format!(" account {purse}   $70.00  "),
        " project media/ep-7  ".to_owned(),
        format!(
            "{BY_ID}  hive steer budget remove --run {run}\n  hive steer budget remove --project {project}\n  hive steer budget remove --account {purse}\n"
        ),
    ] {
        assert!(
            list.output.contains(&said),
            "{said:?} is not in {}",
            list.output
        );
    }
    assert!(
        !list.output.contains('~'),
        "nothing is cut: {}",
        list.output
    );
    let asked = gone.fake.asked();
    let costs = asked.iter().filter(|one| one.starts_with("/v1/cost"));
    assert_eq!(costs.count(), 1, "{asked:?}");
    let typed = ["remove", "--project", &project.to_string(), "--yes"];
    assert_eq!(ran(&gone, &typed, b"").code, Code::Done);
}

#[test]
fn no_name_of_the_list_is_cut_and_two_that_read_alike_are_told_apart() {
    let named = |n: u16, path: &str| {
        let mut view = fake::project(n, "site");
        view["path"] = json!(path);
        view
    };
    let paths = [
        "clients/example/website-of-the-shop-a",
        "clients/example/website-of-the-shop-b",
    ];
    let views = json!([named(902, paths[0]), named(903, paths[1])]);
    let accounts = json!([
        fake::account(910, Some("personal"), Some(1), json!([])),
        fake::account(911, Some("personal"), Some(2), json!([])),
    ]);
    let account = |n: u16| json!({"kind": "account", "account": {"kind": "listed", "account": id::<AccountId>(n)}});
    let daemon = Of::new(&[
        of_the_project(1, -9, json!(80_000_000)),
        set_at(2, -8, None, project(903), json!(250_000_000)),
        set_at(3, -7, None, account(910), json!(1_000_000)),
        set_at(4, -6, None, account(911), json!(2_000_000)),
        reached(5, -1, 80_000_000, (-60, 60)),
    ])
    .with("/v1/projects", fake::page(views))
    .with("/v1/accounts", fake::page(accounts))
    .spending(79_100_000, 1);
    let list = ran(&daemon, &[], b"");
    let table: Vec<&str> = list.output.lines().skip(4).take(10).collect();
    let (one, other) = (id::<AccountId>(910), id::<AccountId>(911));
    assert_eq!(
        table,
        [
            " budget of",
            "        cap  spent               counts",
            &format!(" project {}", paths[0]),
            "     $80.00  $79.10 +1 unpriced  today, reached",
            &format!(" project {}", paths[1]),
            "    $250.00  $0.00               today",
            &format!(" account personal, {one}"),
            "      $1.00  $0.00               today",
            &format!(" account personal, {other}"),
            "      $2.00  $0.00               today",
        ],
        "{}",
        list.output
    );
    assert!(!list.output.contains(BY_ID), "{}", list.output);
}

/// A daemon that hangs lets each question wait for its whole time, so the first one that gets no answer is the last one.
#[test]
fn the_list_asks_nothing_more_after_a_question_without_an_answer() {
    let events: Vec<Value> = (1..=50u16)
        .map(|n| set_at(n, -9, Some(n), json!({"kind": "run"}), json!(5_000_000)))
        .chain([of_the_project(60, -9, json!(80_000_000))])
        .collect();
    for (start, asks) in [("/v1/runs/", 2), ("/v1/runs", 2)] {
        let mut daemon = Of::new(&events);
        daemon.fake = daemon.fake.refusing(start, 500, "internal");
        let list = ran(&daemon, &[], b"");
        assert_eq!(list.code, Code::Done);
        assert_eq!(daemon.fake.asked().len(), asks, "{:?}", daemon.fake.asked());
        assert_eq!(
            list.errors.matches("A question got no answer").count(),
            1,
            "{}",
            list.errors
        );
        assert!(
            !list.output.contains(BY_ID),
            "nobody knows that a place is gone: {}",
            list.output
        );
    }
}

#[test]
fn where_what_stands_does_not_read_after_the_yes_nothing_is_sent_and_it_is_said() {
    for words in [SET, REMOVE] {
        let mut daemon = Of::new(&[of_the_project(1, -9, json!(50_000_000))]);
        daemon.fails_later = true;
        let ran = ran(&daemon, words, b"yes\n");
        assert_eq!(ran.code, Code::NoDaemon);
        assert!(ran.errors.contains(NOT_READ_AGAIN), "{}", ran.errors);
        assert!(daemon.sent().is_empty());
    }
}

/// An event that does not read may be the budget that the person wants gone, so the command is sent.
#[test]
fn a_budget_that_may_stand_unread_is_taken_away() {
    let unread = json!({"state": "later", "cursor": "store.2", "again": false});
    let daemon = Of::new(&[unread]);
    assert_eq!(ran(&daemon, &and_yes(REMOVE), b"").code, Code::Done);
    assert_eq!(daemon.sent().len(), 1);
}

#[test]
fn a_cap_taken_away_says_what_goes_on_holding() {
    let stands = [of_the_project(1, -9, json!(50_000_000))];
    let daemon = Of::new(&stands).then(Then::Takes {
        binds: json!([]),
        unweighed: json!([]),
    });
    let alone = ran(&daemon, &and_yes(REMOVE), b"");
    let none = format!("Hive found no other cap that holds all of this work. {PART}\n");
    assert!(alone.output.ends_with(&none), "{}", alone.output);
    let set = ran(&daemon, &and_yes(SET), b"");
    assert!(!set.output.contains(PART), "{}", set.output);
    let binds = json!([{"place": project(901), "cap": 90_500_000, "unit": "money", "per": "day", "stands": {"kind": "command"}}]);
    let daemon = Of::new(&stands).then(Then::Takes {
        binds,
        unweighed: json!([]),
    });
    let held = ran(&daemon, &and_yes(REMOVE), b"");
    let other = format!("- $90.50 on each day for the project media, set by a command\n{PART}\n");
    assert!(held.output.ends_with(&other), "{}", held.output);
}

/// No budget of an account holds a session yet, so whoever sets one reads that before it is sent, asked or not, and what does hold.
#[test]
fn what_a_budget_of_an_account_leaves_undone_is_said_before_it_is_sent() {
    let words = ["set", "20usd", "--account", "personal"];
    let asked = ran(&Of::new(&[]), &words, b"no\n");
    let says = asked.errors.find(ACCOUNT_LEVEL_UNKNOWN);
    let says = says.expect("it is said with the question");
    let yes = asked.errors.find("Type yes").expect("the question");
    assert!(says < yes, "{}", asked.errors);
    assert!(!asked.errors.contains(LEVEL_UNKNOWN), "{}", asked.errors);
    assert!(!asked.errors.contains(HARNESS), "{}", asked.errors);
    for said in WHAT_OF_ACCOUNT {
        assert!(asked.errors.contains(said), "{}", asked.errors);
    }
    // Where the daemon does not answer the command, what was said before it stands.
    let daemon = Of::new(&[]).then(Then::Nothing);
    let unasked = ran(&daemon, &and_yes(&words), b"");
    assert_eq!(daemon.sent().len(), 1);
    let before = unasked.errors.find(ACCOUNT_LEVEL_UNKNOWN);
    let after = unasked.errors.find(MAY_STAND);
    assert!(before.is_some() && before < after, "{}", unasked.errors);
    let set = ran(&Of::new(&[]), &and_yes(&words), b"");
    assert!(set.output.contains(ACCOUNT_LEVEL_UNKNOWN), "{}", set.output);
    let json = ran(
        &Of::new(&[]),
        &[&and_yes(&words)[..], &["--json"]].concat(),
        b"",
    );
    let times = json.errors.matches(ACCOUNT_LEVEL_UNKNOWN).count();
    assert_eq!(times, 1, "{}", json.errors);
    // A budget of a project holds, so nothing is said before it where nobody is asked.
    let daemon = Of::new(&[]).then(Then::Nothing);
    let project = ran(&daemon, &and_yes(SET), b"");
    assert!(
        !project.errors.contains(LEVEL_UNKNOWN),
        "{}",
        project.errors
    );
}

/// The list as JSON names the level, and says what a cap does by it beside that.
#[test]
fn the_list_as_json_says_what_a_cap_does_beside_it() {
    let daemon = Of::new(&[of_the_project(1, -9, json!(80_000_000))]);
    let list = ran(&daemon, &["--json"], b"");
    assert!(list.errors.contains(LEVEL_UNKNOWN), "{}", list.errors);
    assert!(
        !list.errors.contains(ACCOUNT_LEVEL_UNKNOWN),
        "{}",
        list.errors
    );
    let none = ran(&Of::new(&[]), &["--json"], b"");
    assert_eq!(none.errors, "", "no cap stands, so there is nothing to say");
    let account =
        json!({"kind": "account", "account": {"kind": "listed", "account": id::<AccountId>(910)}});
    let daemon = Of::new(&[set_at(1, -9, None, account, json!(5_000_000))]);
    let list = ran(&daemon, &[], b"");
    assert!(
        list.output.starts_with(ACCOUNT_LEVEL_UNKNOWN),
        "{}",
        list.output
    );
    assert!(!list.output.contains(HARNESS), "{}", list.output);
}

/// The cap of a run holds over its life, so no word of a day stands with it.
#[test]
fn what_a_run_has_spent_is_said_over_its_life() {
    let daemon = Of::new(&[]).with_a_run(4_000_000);
    for (cap, said) in [
        (
            "5usd",
            "So far it has spent $4.00, not counting what running sessions still hold.",
        ),
        (
            "4usd",
            "So far it has spent $4.00, so nothing is left, and no new day gives it more.",
        ),
    ] {
        let ran = ran(&daemon, &["set", cap, "--run", "ep-7"], b"");
        assert!(ran.errors.contains(said), "{}", ran.errors);
    }
}

/// The question and the list name the zone by whose midnight a day ends.
#[test]
fn the_zone_of_the_day_is_named() {
    let zone = "Pacific/Pago_Pago";
    let daemon = |events: &[Value]| {
        let mut daemon = Of::new(events).with("/v1/installation", fake::installation(zone));
        daemon.day = "2030-01-06";
        daemon
    };
    let set = ran(&daemon(&[]), SET, b"");
    let said = format!("begins anew at each midnight in the zone {zone}.");
    assert!(set.errors.contains(&said), "{}", set.errors);
    let list = ran(
        &daemon(&[of_the_project(1, -9, json!(80_000_000))]),
        &[],
        b"",
    );
    let said = format!(", in the zone {zone}. {LISTED}");
    assert!(list.output.contains(&said), "{}", list.output);
}

/// Where no daemon published a list, nobody goes by what the file of rules said before, also where that does not read.
#[test]
fn without_a_list_in_force_nobody_knows_the_level_whatever_the_file_says() {
    let home = hive_testkit::runner::home::Home::new("budget-level").expect("a home of the test");
    let file = home.folder().join("rules.toml");
    for rules in [
        "[router]\nlevel = \"advise\"\n",
        "[router]\nlevel = advise\n",
    ] {
        std::fs::write(&file, rules).expect("the file of the rules");
        let works = works(home.folder(), None);
        let (level, is_of_before) = (works.level, works.is_of_before);
        assert_eq!((level, is_of_before), (Router::Unknown, false), "{rules}");
    }
}

/// No session, for a list that is made and asked nothing.
struct NoCaches;

impl CacheClocks for NoCaches {
    fn at(&self, _: SessionId, _: Timestamp) -> Option<CacheNow> {
        None
    }
}

/// The list in force does not say whether the router advises or enforces. So the file of rules is taken at its word where it is the
/// one that the list was made of, and nobody knows the level where it says something else, as until the daemon has read it.
#[test]
fn the_level_is_not_taken_from_a_file_that_is_not_the_one_in_force() {
    let advise = "[router]\nlevel = \"advise\"\n";
    let enforce = "[router]\nlevel = \"enforce\"\n";
    let more = format!("{advise}[cache_guard]\nlarge = 150000\n");
    for (in_force, now, level) in [
        (advise, advise, Router::Advise),
        (enforce, enforce, Router::Enforce),
        (advise, enforce, Router::Unknown),
        (enforce, advise, Router::Unknown),
        (advise, &more, Router::Unknown),
        (advise, "", Router::Unknown),
        // In shadow the list holds no rule of the router, and says so by itself.
        ("", advise, Router::Shadow),
    ] {
        let home =
            hive_testkit::runner::home::Home::new("budget-force").expect("a home of the test");
        let writes = |text: &str| {
            std::fs::write(home.folder().join(file::FILE), text).expect("the file of the rules");
        };
        writes(in_force);
        let definitions = file::read(home.folder(), &Disk).expect("the file reads");
        let handles = Handles {
            caches: Arc::new(NoCaches),
            profiles: Arc::new(making::NoProfiles),
            takes_answers: false,
            spawns: Arc::new(NoSpawns),
            records: None,
        };
        let list = making::make(SanitizerRules::of_this_build(), &definitions, &handles);
        let list = list.unwrap_or_else(|refused| panic!("{refused}"));
        table::publish(home.folder(), &Table::of(&list, &definitions)).expect("the list in force");
        writes(now);
        let works = works(home.folder(), None);
        assert_eq!(works.level, level, "{in_force:?}, and now {now:?}");
        assert!(!works.is_of_before, "the file reads: {now:?}");
    }
}
