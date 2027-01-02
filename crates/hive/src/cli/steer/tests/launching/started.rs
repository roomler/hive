//! What `hive steer launch` says after the yes: what the session runs on where a budget lowered it, and whether
//! it started. The daemon of these tests gives the events of the session look by look, and no pause waits.

use std::cell::{Cell, RefCell};
use std::io;

use hive_core::event::secret::Delivery;
use serde_json::{Value, json};

use super::super::super::session::Daemon;
use hive_tui::actions::start::became::STOPPED;

use super::super::super::started::{PAUSE_MS, STARTED, STARTS_WITHIN};
use super::super::{Ran, SESSION, Stub, Then, fake, nothing};
use super::{At, account, takes};
use crate::cli::client::{Answered, Api, Commanded};
use crate::cli::code::Code;

/// The target of a look at the events of the session.
const LOOK: &str = "/v1/events?session=";

/// The start of the line that says what a budget did.
const LOWERED: &str = "A budget lowered it from ";

/// A daemon that takes a launch, and whose looks at the events of the session give `looks`, the last one again and
/// again, each with the events of the kinds that were asked for alone. `None` is a look that gets no answer.
struct Follows {
    stub: Stub,
    looks: RefCell<Vec<Option<Value>>>,
    asked: Cell<usize>,
}

impl Follows {
    fn new(looks: Vec<Option<Value>>) -> Self {
        Self {
            stub: takes(),
            looks: RefCell::new(looks),
            asked: Cell::new(0),
        }
    }
}

impl Api for Follows {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if !target.starts_with(LOOK) {
            return self.stub.get(target);
        }
        self.asked.set(self.asked.get() + 1);
        let mut looks = self.looks.borrow_mut();
        let look = if looks.len() > 1 {
            looks.remove(0)
        } else {
            looks[0].clone()
        };
        let mut page = look.ok_or_else(nothing)?;
        let kinds = target
            .split(['?', '&'])
            .find_map(|one| one.strip_prefix("kind="));
        let kinds: Vec<&str> = kinds.unwrap_or_default().split(',').collect();
        let items = page["items"].as_array_mut().expect("the items of a page");
        items.retain(|item| {
            let kind = item["event"]["kind"].as_str();
            kind.is_some_and(|kind| kinds.contains(&kind))
        });
        Ok(Answered {
            status: 200,
            body: page.to_string().into_bytes(),
        })
    }
}

impl Daemon for Follows {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        self.stub.command(target, body)
    }
}

/// The events of `kinds` of the session, each with its data, as a page of the log.
pub(super) fn page(kinds: &[(&str, Value)]) -> Value {
    let item = |(n, (kind, data)): (usize, &(&str, Value))| {
        // An end that Hive caused names who asked for it, and reads as no event without.
        let is_stop = data["cause"]["kind"] == "stopped";
        let actor = is_stop.then(|| json!({"kind": "person", "person": fake::PERSON}));
        json!({
            "state": "read",
            "cursor": format!("store.{}", n + 1),
            "again": false,
            "stored_version": 1,
            "event": {
                "id": format!("019af463-8f9b-7c00-8abc-0000000001{n:02}"),
                "at": fake::AT,
                "node": fake::NODE,
                "source": "hive",
                "run": "019af463-8f9b-7003-8203-040506070809",
                "agent": "019af463-8f9b-7004-8203-040506070809",
                "session": SESSION,
                "turn": null,
                "actor": actor,
                "kind": kind,
                "version": 1,
                "data": data,
            },
        })
    };
    fake::page(kinds.iter().enumerate().map(item).collect())
}

/// The record of the launch.
pub(super) fn launched() -> (&'static str, Value) {
    (
        "session.launched",
        json!({"rotation": null, "carry": null, "continues": null}),
    )
}

/// The start of the session.
pub(super) fn started() -> (&'static str, Value) {
    (
        "session.started",
        json!({"harness": "claude-code", "workspace": WORKSPACE, "harness_id": "one"}),
    )
}

/// An end of the session.
fn ended(cause: &str) -> (&'static str, Value) {
    (
        "session.ended",
        json!({"cause": {"kind": cause}, "harness_id": null}),
    )
}

const WORKSPACE: &str = "019af463-8f9b-7006-8203-040506070809";

/// The decision of the router at `level` for the tier `tier` with its model and its effort, lowered from `from`.
fn decided(
    level: &str,
    (tier, model, effort): (&str, &str, Option<&str>),
    from: Option<&str>,
) -> (&'static str, Value) {
    let placement = json!({
        "harness": "claude-code",
        "node": fake::NODE,
        "workspace": WORKSPACE,
        "tier": tier,
        "model": model,
        "effort": effort,
        "account": null,
        "reason": {
            "harness": {"kind": "default"},
            "tier": {"kind": "person", "person": fake::PERSON},
            "downgraded_from": from,
            "account": null,
            "node": {"kind": "fit"},
            "workspace": {"kind": "kept"},
        },
    });
    (
        "placement.decided",
        json!({"placement": placement, "level": level}),
    )
}

const DEEP: (&str, &str, Option<&str>) = ("deep", "large", Some("high"));

/// Launches on the tier `deep` with a yes over these looks, and gives what the command said and how often it looked.
fn launches(at: &At, looks: Vec<Option<Value>>) -> (Ran, usize) {
    launched_over(at, Follows::new(looks))
}

/// [`launches`], over this daemon.
fn launched_over(at: &At, daemon: Follows) -> (Ran, usize) {
    at.pauses.borrow_mut().clear();
    let words = ["--brief", "Go on.", "--tier", "deep"];
    let ran = at.launch(&daemon, &at.folder("shop"), &words, b"yes\n");
    let question = "  runs on  deep, by your word: the model large at the effort high\n";
    assert!(ran.errors.contains(question), "{}", ran.errors);
    assert!(ran.output.contains(SESSION), "{}", ran.output);
    let pauses = at.pauses.borrow();
    let is_even = pauses.iter().all(|one| one.as_millis() == PAUSE_MS.into());
    assert!(is_even, "{pauses:?}");
    assert_eq!(pauses.len() + 1, daemon.asked.get(), "a pause between two");
    (ran, daemon.asked.get())
}

/// The question said the model of the tier `deep`, the model `large` at the effort `high`. With 19 dollars left of the
/// budget the session gets the tier `standard`, and with 9 the tier `fast`: the answer says it, with the model of the
/// question beside it where that is another. The same line comes at both levels of a router that is on.
#[test]
fn a_tier_that_a_budget_lowered_is_said_after_the_yes_with_the_model_that_it_is_not() {
    let at = At::new("steer-launch-lowered");
    let and_not = ", and not on the model large at the effort high";
    for (gets, says, not) in [
        (
            ("standard", "middle", Some("medium")),
            "standard: it runs on the model middle at the effort medium",
            and_not,
        ),
        (
            ("fast", "small", None),
            "fast: it runs on the model small",
            and_not,
        ),
        // Two tiers may have the same model at the same effort. The budget lowered the tier all the same.
        (
            ("standard", "large", Some("high")),
            "standard: it runs on the model large at the effort high",
            "",
        ),
        // A name that a terminal would take for an order is shown as its escape.
        (
            ("fast", "sm%1B[2Jall", Some("lo%07w")),
            "fast: it runs on the model sm\\u{1b}[2Jall at the effort lo\\u{7}w",
            and_not,
        ),
    ] {
        for level in ["advise", "enforce"] {
            let now = [decided(level, gets, Some("deep")), launched(), started()];
            let (ran, looks) = launches(&at, vec![Some(page(&now))]);
            assert_eq!((ran.code, looks), (Code::Done, 1), "{}", ran.errors);
            let line = format!(
                "\n{LOWERED}deep to {says}{not}. hive why {SESSION} names the budget.\n{STARTED}"
            );
            assert!(ran.output.ends_with(&line), "{}", ran.output);
        }
    }
}

/// Without a budget the session runs on what the question said, so no line says a model. Nor does one where the
/// router works in shadow: its decision comes after the start, may name another tier than the person did, and
/// changes nothing. A later decision is that of a worker of the session.
#[test]
fn a_launch_that_runs_on_what_the_question_said_names_no_other_model() {
    let at = At::new("steer-launch-as-said");
    let other = ("standard", "middle", Some("medium"));
    for now in [
        vec![decided("enforce", DEEP, None), launched(), started()],
        vec![launched(), started()],
        vec![launched(), started(), decided("shadow", other, None)],
        vec![
            decided("advise", DEEP, None),
            launched(),
            started(),
            decided("advise", other, Some("deep")),
        ],
    ] {
        let (ran, _) = launches(&at, vec![Some(page(&now))]);
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        assert!(!ran.output.contains("runs on the model"), "{}", ran.output);
        assert!(!ran.errors.contains("not known"), "{}", ran.errors);
        assert!(ran.output.ends_with(STARTED), "{}", ran.output);
    }
    // The files changed while the question waited, and no budget lowered anything.
    let now = [decided("enforce", other, None), launched(), started()];
    let (ran, _) = launches(&at, vec![Some(page(&now))]);
    let says = "\nIt runs on the model middle at the effort medium, and not on the model large at the effort high.";
    assert!(ran.output.contains(says), "{}", ran.output);
    assert!(!ran.output.contains(LOWERED), "{}", ran.output);
}

/// The question names several profiles where several accounts are listed, so the account that the order gave is said
/// after the yes, once, by its name. One that no list holds is not named, nor is one where the decision names none.
#[test]
fn the_account_on_which_the_session_runs_is_said_after_the_yes() {
    const SECOND: &str = "019af463-8f9b-7003-8203-040506070802";
    let at = At::new("steer-launch-account");
    let list = [
        super::account(1, "home", "subscription", ".claude"),
        super::account(2, "studio", "subscription", ".claude-studio"),
    ];
    at.write("hive/accounts.toml", &list.concat());
    at.set_up(".claude-studio");
    let on = |account: &str| {
        let (kind, mut of) = decided("enforce", DEEP, None);
        of["placement"]["account"] = json!({"kind": "listed", "account": account});
        of["placement"]["reason"]["account"] = json!({"kind": "priority"});
        (kind, of)
    };
    let recorded = page(&[on(SECOND), launched()]);
    let runs = page(&[on(SECOND), launched(), started()]);
    let (ran, _) = launches(&at, vec![Some(recorded), Some(runs)]);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    let says = format!("\nIt runs on the account studio.\n{STARTED}");
    assert!(ran.output.ends_with(&says), "{}", ran.output);
    assert_eq!(ran.output.matches("on the account").count(), 1);
    for decision in [
        on("019af463-8f9b-7003-8203-040506070809"),
        decided("enforce", DEEP, None),
    ] {
        let now = [decision, launched(), started()];
        let (ran, _) = launches(&at, vec![Some(page(&now))]);
        assert!(!ran.output.contains("on the account"), "{}", ran.output);
    }
}

/// With the decision the command says where the session pays by an API key: on which account, and what is left today of
/// the budget of the accounts file. Of an account with a login it says the account alone. What the file and the daemon say
/// of another account that pays by a key, which stands before this one in both, is none of it.
#[test]
fn a_session_that_pays_by_a_key_says_on_which_account_and_what_is_left_today() {
    const PAID: &str = "019af463-8f9b-7003-8203-040506070803";
    const SPARE: &str = "019af463-8f9b-7003-8203-040506070804";
    let at = At::new("steer-launch-pays");
    at.set_up(".claude-paid");
    at.set_up(".claude-spare");
    let keys = ["paid", "spare"].map(|name| (name, Delivery::Environment));
    at.stores(&keys);
    let placed = |on: &str| {
        let (kind, mut data) = decided("advise", DEEP, None);
        data["placement"]["account"] = json!({"kind": "listed", "account": on});
        data["placement"]["reason"]["account"] = json!({"kind": "priority"});
        (kind, data)
    };
    let on = |on: &str| vec![Some(page(&[placed(on), launched(), started()]))];
    // An entry of the file with this line for its budget, and the daemon's view of the account.
    let listed = |n: u8, name: &str, kind: &str, budget: &str| {
        let text = account(n, name, kind, &format!(".claude-{name}"));
        text.replacen("\n\n", &format!("\n{budget}\n"), 1)
    };
    let seen = |n: u16, (id, name, kind): (&str, &str, &str), (money, unpriced): (u32, u32)| {
        let mut view = fake::account(n, Some(name), Some(u32::from(n)), json!([]));
        view["reference"]["account"] = id.into();
        view["account"]["id"] = id.into();
        view["account"]["kind"] = kind.into();
        view["today"] = json!({"money": money, "unpriced": unpriced});
        view
    };
    let pays = "The session pays by an API key, on the account paid, so each request costs money.";
    for (kind, budget, today, says) in [
        (
            "api",
            "budget_per_day_usd = 60\n",
            Some((18_250_000, 0)),
            format!(
                "{pays} Of the $60.00 a day that the accounts file lets it cost $41.75 is left today, by what Hive has counted.\n"
            ),
        ),
        (
            "api",
            "budget_per_day_usd = 60\n",
            Some((18_250_000, 2)),
            format!(
                "{pays} Of the $60.00 a day that the accounts file lets it cost $41.75 at the most is left today, by what Hive has counted.\n"
            ),
        ),
        (
            "api",
            "budget_per_day_usd = 60\n",
            None,
            format!(
                "{pays} Of the $60.00 a day that the accounts file lets it cost nobody says what is left today.\n"
            ),
        ),
        ("api", "", Some((18_250_000, 0)), format!("{pays}\n")),
        (
            "subscription",
            "",
            Some((18_250_000, 0)),
            "It runs on the account paid.\n".to_owned(),
        ),
    ] {
        let spare = listed(4, "spare", "api", "budget_per_day_usd = 33\n");
        let text = spare + &listed(3, "paid", kind, budget);
        at.write("hive/accounts.toml", &text);
        let mut daemon = Follows::new(on(PAID));
        if let Some(today) = today {
            let spare = seen(4, (SPARE, "spare", "api"), (5_000_000, 7));
            let views = json!([spare, seen(3, (PAID, "paid", kind), today)]);
            let fake = std::mem::take(&mut daemon.stub.fake);
            daemon.stub.fake = fake.with("/v1/accounts", fake::page(views));
        }
        let (ran, _) = launched_over(&at, daemon);
        assert_eq!(ran.code, Code::Done, "{}", ran.errors);
        let ends = format!("{says}{STARTED}");
        assert!(ran.output.ends_with(&ends), "{}\n{ends}", ran.output);
        let pays = ran.output.contains("pays by");
        assert_eq!(pays, kind == "api", "{}", ran.output);
    }

    // It stands with the decision, so also where the start fails, comes late or is not seen.
    at.write(
        "hive/accounts.toml",
        &account(3, "paid", "api", ".claude-paid"),
    );
    let recorded = || Some(page(&[placed(PAID), launched()]));
    let crashed = page(&[placed(PAID), launched(), ended("crashed")]);
    for (looks, code) in [
        (vec![recorded()], Code::Done),
        (vec![recorded(), None], Code::Done),
        (vec![Some(crashed)], Code::Failed),
    ] {
        let (ran, _) = launched_over(&at, Follows::new(looks));
        assert_eq!(ran.code, code, "{}", ran.errors);
        assert!(ran.output.ends_with(&format!("{pays}\n")), "{}", ran.output);
    }
}

/// The command looks again until the session started, and says the lowered tier once.
#[test]
fn a_session_that_takes_a_moment_to_start_is_waited_for() {
    let at = At::new("steer-launch-waits");
    let lowered = decided("advise", ("fast", "small", None), Some("deep"));
    let recorded = page(&[lowered.clone(), launched()]);
    let runs = page(&[lowered, launched(), started()]);
    let looks = vec![
        Some(page(&[])),
        Some(recorded.clone()),
        Some(recorded),
        Some(runs),
    ];
    let (ran, looks) = launches(&at, looks);
    assert_eq!((ran.code, looks), (Code::Done, 4), "{}", ran.errors);
    assert_eq!(ran.output.matches(LOWERED).count(), 1, "{}", ran.output);
    assert!(ran.output.ends_with(STARTED), "{}", ran.output);
}

/// An end before any start is a start that failed: the window says so and names the log, and the command ends with 1.
/// A stop that came first is no failure of the start. A session that ended after its start had one. No session is
/// listed before it started, so `hive why` finds one whose start failed by its whole id alone, and the words name that.
#[test]
fn a_start_that_failed_is_said_with_where_the_reason_stands() {
    let at = At::new("steer-launch-fails");
    let log = at.hive().join("logs").join("daemon.log");
    let log = log.display().to_string();
    let lowered = decided("advise", ("fast", "small", None), Some("deep"));
    for cause in ["lost", "crashed"] {
        let looks = vec![
            Some(page(&[lowered.clone(), launched()])),
            Some(page(&[lowered.clone(), launched(), ended(cause)])),
        ];
        let (ran, looks) = launches(&at, looks);
        assert_eq!((ran.code, looks), (Code::Failed, 2), "{}", ran.errors);
        let says = "hive steer launch: The session did not start. ";
        assert!(ran.errors.contains(says), "{}", ran.errors);
        for part in [log.as_str(), "the file harness.err"] {
            assert!(ran.errors.contains(part), "{part}: {}", ran.errors);
        }
        assert!(!ran.output.contains(STARTED), "{}", ran.output);
        let names = format!(" hive why {SESSION} names the budget.\n");
        assert!(ran.output.ends_with(&names), "{}", ran.output);
    }
    let (ran, _) = launches(&at, vec![Some(page(&[launched(), ended("stopped")]))]);
    assert_eq!(ran.code, Code::Failed);
    assert!(ran.errors.contains(STOPPED), "{}", ran.errors);
    assert!(!ran.errors.contains(&log), "{}", ran.errors);
    let now = [launched(), started(), ended("crashed")];
    let (ran, _) = launches(&at, vec![Some(page(&now))]);
    assert_eq!(ran.code, Code::Done, "{}", ran.errors);
    let says = "The session started, and it has ended already. hive transcript ";
    assert!(ran.output.contains(says), "{}", ran.output);
}

/// Where the log says neither a start nor an end in the time that the command looks, it says that, and no more. The
/// launch stands, so it ends with 0.
#[test]
fn a_session_that_says_nothing_in_time_is_said_to_have_said_nothing() {
    let at = At::new("steer-launch-silent");
    let (ran, looks) = launches(&at, vec![Some(page(&[launched()]))]);
    assert_eq!((ran.code, looks), (Code::Done, STARTS_WITHIN + 1));
    let says = "The session has not started after 20 seconds, and nothing says that it failed.";
    assert!(ran.errors.contains(says), "{}", ran.errors);
    assert!(!ran.errors.contains("a budget lowered"), "{}", ran.errors);
    assert!(!ran.output.contains(STARTED), "{}", ran.output);
    // Not even the record of the launch: then nobody knows what the router decided either.
    let (ran, _) = launches(&at, vec![Some(page(&[]))]);
    let unknown = format!(
        "It is not known whether a budget lowered the tier. hive why {SESSION} says what the session runs on."
    );
    assert!(ran.errors.contains(&unknown), "{}", ran.errors);
    assert!(ran.errors.contains(says), "{}", ran.errors);
}

/// A daemon that gives no answer to a look ends the wait, and the words say what is not known: the start alone where
/// the decision was read before, and else both.
#[test]
fn a_daemon_that_does_not_answer_a_look_leaves_it_said_as_not_known() {
    let at = At::new("steer-launch-gone");
    let budget = "It is not known whether a budget lowered the tier.";
    let start = "it is not known whether the session started.";
    let first = Some(page(&[
        decided("advise", ("fast", "small", None), Some("deep")),
        launched(),
    ]));
    for (looks, knows) in [(vec![None], false), (vec![first, None], true)] {
        let asks = looks.len();
        let (ran, looks) = launches(&at, looks);
        assert_eq!((ran.code, looks), (Code::Done, asks), "{}", ran.errors);
        assert_eq!(ran.errors.contains(budget), !knows, "{}", ran.errors);
        assert_eq!(ran.output.contains(LOWERED), knows, "{}", ran.output);
        assert!(ran.errors.contains(start), "{}", ran.errors);
    }
}

/// A launch that the daemon refused is followed by nothing, and neither is one with `--json`, whose answer is that of
/// the daemon alone.
#[test]
fn a_refused_launch_and_one_with_json_are_not_followed() {
    let at = At::new("steer-launch-not-followed");
    let shop = at.folder("shop");
    let mut daemon = Follows::new(vec![None]);
    let words = ["--brief", "Go on.", "--yes", "--json"];
    let ran = at.launch(&daemon, &shop, &words, b"");
    assert_eq!((ran.code, daemon.asked.get()), (Code::Done, 0));
    assert_eq!(ran.errors, "");
    let answer: Value = serde_json::from_str(&ran.output).expect("one answer of JSON");
    assert!(answer["event"].is_string(), "{answer}");
    daemon.stub.then = Then::Problem(422, "command_refused");
    let ran = at.launch(&daemon, &shop, &words[..3], b"");
    assert_eq!((ran.code, daemon.asked.get()), (Code::Failed, 0));
    assert_eq!(ran.output, "");
    assert!(at.pauses.borrow().is_empty(), "nothing is waited for");
}
