//! `hive rotate` against a daemon of a unit test: which agent each word names, what is sent for each word, and
//! what the command says of every answer.

use std::cell::RefCell;
use std::io;
use std::path::Path;

use hive_core::spine::RunOutcome;
use serde_json::{Value, json};

use super::*;
use hive_api::contract::error::Problem;

use crate::cli::client::{Answered, Api, Commanded, NothingListens};
use crate::cli::look::fake::{self, Fake};
use crate::cli::out::{Out, Style};
use crate::cli::words::{Asked, engine};

/// The event of an answer that took a command.
const EVENT: &str = "019af463-8f9b-7c00-8abc-000000000023";

/// The agent, its run and its session of the tests.
const AGENT: u16 = 21;
const RUN: u16 = 11;
const SESSION: u16 = 31;

/// What a daemon of a test answers to a command.
#[derive(Clone, Copy)]
enum Then {
    Took,
    Problem(u16, &'static str),
    Nothing,
}

/// A daemon of a test, which records the commands that it gets.
struct Stub {
    fake: Fake,
    then: Then,
    commands: RefCell<Vec<(String, Value)>>,
}

impl Api for Stub {
    fn get(&self, target: &str) -> io::Result<Answered> {
        self.fake.get(target)
    }
}

impl Daemon for Stub {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        let body = serde_json::from_slice(body).expect("a body is JSON");
        self.commands.borrow_mut().push((target.to_owned(), body));
        let problem = |error| -> Problem {
            serde_json::from_value(json!({
                "error": error, "message": "refused by the test", "parameter": null, "cursor": null,
            }))
            .expect("a problem")
        };
        Ok(match self.then {
            Then::Took => Commanded::Accepted(
                serde_json::from_value(json!({
                    "command": EVENT, "event": EVENT, "cursor": "store.7",
                }))
                .expect("an answer that took a command"),
            ),
            Then::Problem(409, error) => Commanded::Conflict(problem(error)),
            Then::Problem(422, error) => Commanded::Refused(problem(error)),
            Then::Problem(status, error) => Commanded::Other(Answered {
                status,
                body: serde_json::to_vec(&problem(error)).expect("a problem writes"),
            }),
            Then::Nothing => {
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionRefused,
                    NothingListens { port: 43_210 },
                ));
            }
        })
    }
}

fn text(n: u16) -> String {
    fake::id::<AgentId>(n).to_string()
}

/// The agent `n` of the run `run`, named `name`, with the session [`SESSION`].
fn agent(n: u16, run: u16, name: &str) -> Value {
    let mut view = fake::agent_view(n, run, name);
    view["current"] = json!(text(SESSION));
    view
}

fn run_named(n: u16, name: &str, outcome: Option<RunOutcome>) -> Value {
    fake::run_view(n, name, "shop", 5, (0, 0), 1, 0, outcome)
}

/// A daemon with the agent `developer` of the run `export`.
fn holding() -> Fake {
    let developer = agent(AGENT, RUN, "developer");
    let sessions = fake::session(SESSION, (RUN, AGENT), "idle", None, None);
    Fake::new()
        .with("/v1/agents?name=developer&", fake::page(json!([developer])))
        .with(
            &format!("/v1/agents?run={}&", text(RUN)),
            fake::page(json!([developer])),
        )
        .with(&format!("/v1/agents/{}", text(AGENT)), fake::one(developer))
        .refusing(&format!("/v1/agents/{}", text(SESSION)), 404, "not_found")
        .refusing(&format!("/v1/agents/{}", text(99)), 404, "not_found")
        .refusing(&format!("/v1/sessions/{}", text(99)), 404, "not_found")
        .with(
            &format!("/v1/sessions/{}", text(SESSION)),
            fake::one(sessions.clone()),
        )
        .with("/v1/sessions?", fake::page(json!([sessions])))
        .with(
            "/v1/runs?name=export&",
            fake::page(json!([run_named(RUN, "export", None)])),
        )
}

fn stub(fake: Fake, then: Then) -> Stub {
    Stub {
        fake,
        then,
        commands: RefCell::new(Vec::new()),
    }
}

/// Runs `hive rotate <words>` against `stub`: its code, its output and its errors.
fn ran(stub: &Stub, words: &[&str]) -> (Code, String, String) {
    typed(stub, words, None)
}

/// The same at a terminal at which the person types `line`, or at none.
fn typed(stub: &Stub, words: &[&str], line: Option<&str>) -> (Code, String, String) {
    let words: Vec<&str> = [&["rotate"][..], words].concat();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = {
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
            panic!("hive {} reads", words.join(" "));
        };
        let mut out = Out::new(&mut output, Style::PLAIN);
        act(
            &mut Call {
                home: Path::new("home"),
                parsed: &parsed,
                look: None,
                out: &mut out,
                errors: &mut errors,
                input: &mut line.unwrap_or_default().as_bytes(),
            },
            stub,
            line.is_some(),
        )
    };
    let said = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, said(output), said(errors))
}

/// What a command line sent, which the daemon took.
fn sent(words: &[&str]) -> (String, Value) {
    let stub = stub(holding(), Then::Took);
    let (code, _, errors) = ran(&stub, words);
    assert_eq!((code, errors.as_str()), (Code::Done, ""), "{words:?}");
    let commands = stub.commands.take();
    assert_eq!(commands.len(), 1, "{words:?}");
    commands.into_iter().next().expect("one command")
}

#[test]
fn a_rotation_sends_what_the_words_say_and_leaves_the_rest_to_hive() {
    let target = format!("/v1/agents/{}/rotate", text(AGENT));
    let (to, body) = sent(&["developer"]);
    assert_eq!(to, target);
    assert_eq!(
        body,
        json!({"session": text(SESSION), "way": null, "account": null, "tier": null, "text": null})
    );
    for (flag, way) in [
        ("--handoff", "handoff"),
        ("--latest", "latest"),
        ("--pack", "pack"),
    ] {
        assert_eq!(sent(&["developer", flag]).1["way"], json!(way));
    }
    for tier in ["deep", "standard", "fast", "bulk", "max"] {
        assert_eq!(sent(&["developer", "--tier", tier]).1["tier"], json!(tier));
    }
    let (_, body) = sent(&["developer", "--say", "Now the tests."]);
    assert_eq!(body["text"], json!("Now the tests."));
}

/// Where the log holds events that Hive does not know, a rotation goes out on a yes at a terminal alone, with the
/// number that the person was shown. A look sends nothing, so it asks nothing.
#[test]
fn a_rotation_over_events_that_are_not_known_needs_a_yes_at_a_terminal() {
    let holding = || {
        let mut installation = fake::installation("UTC");
        installation["unknown_events"] = json!(2);
        (holding().with("/v1/installation", installation))
            .with(&format!("/v1/rotations/{}", text(AGENT)), {
                fake::one(view("pack", "none", &Value::Null, &Value::Null))
            })
            .refusing("/v1/unknown-events", 404, "not_found")
    };
    for (words, line, says) in [
        (&["developer"][..], None, NOT_ASKED),
        (&["developer"], Some("y es\n"), NOT_SAID),
        (&["developer", "--continue"], Some(""), NOT_SAID),
    ] {
        let stub = stub(holding(), Then::Took);
        let (code, output, errors) = typed(&stub, words, line);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{errors}");
        assert!(errors.contains(says) && errors.contains('2'), "{errors}");
        assert!(stub.commands.take().is_empty(), "{words:?}");
    }
    for words in [&["developer"][..], &["developer", "--continue"]] {
        let stub = stub(holding(), Then::Took);
        let (code, _, errors) = typed(&stub, words, Some("yes\n"));
        assert_eq!(code, Code::Done, "{errors}");
        assert!(errors.contains("counts for this rotation alone"));
        assert_eq!(stub.commands.take()[0].1["unknown_events"], json!(2));
    }
    let looks = stub(holding(), Then::Took);
    let (code, _, errors) = ran(&looks, &["developer", "--show"]);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
}

#[test]
fn an_agent_is_named_by_its_name_its_run_its_id_or_its_session() {
    let target = format!("/v1/agents/{}/rotate", text(AGENT));
    let (agent, session) = (text(AGENT), text(SESSION));
    // Every id of the fake ends alike, so what the surfaces show of a session is its start here.
    for word in ["developer", "export", &agent, &session, &session[..18]] {
        assert_eq!(sent(&[word]).0, target, "{word}");
    }
}

#[test]
fn a_word_that_names_no_agent_ends_with_4_and_sends_nothing() {
    let unknown = text(99);
    for word in ["reviewer", "a word\u{1b}[2J", &unknown] {
        let stub = stub(
            holding()
                .refusing("/v1/agents?name=a", 400, "bad_parameter")
                .refusing("/v1/runs?name=a", 400, "bad_parameter"),
            Then::Took,
        );
        let (code, output, errors) = ran(&stub, &[word]);
        assert_eq!((code, output.as_str()), (Code::NotThere, ""), "{errors}");
        let start = format!("hive rotate: No agent is \"{}\".", printable(word));
        assert!(errors.starts_with(&start), "{errors}");
        assert!(stub.commands.take().is_empty());
    }
}

#[test]
fn of_several_agents_none_is_taken_but_one_that_goes_on_stands_before_those_that_ended() {
    let mut over = agent(22, 12, "developer");
    over["agent"]["end"] = json!({"at": fake::AT, "outcome": "done"});
    let mut hosted = agent(23, RUN, "developer");
    hosted["agent"]["hosting"] = json!("in_session");
    hosted["agent"]["parent"] = json!(text(AGENT));
    let lists = |agents: Value| holding().with("/v1/agents?name=developer&", fake::page(agents));
    let first = agent(AGENT, RUN, "developer");
    let one = stub(lists(json!([over, first, hosted])), Then::Took);
    assert_eq!(ran(&one, &["developer"]).0, Code::Done);
    assert_eq!(
        one.commands.take()[0].0,
        format!("/v1/agents/{}/rotate", text(AGENT))
    );
    let two = stub(
        lists(json!([first, agent(24, 12, "developer")])).refusing("/v1/runs/", 404, "not_found"),
        Then::Took,
    );
    let (code, _, errors) = ran(&two, &["developer"]);
    assert_eq!(code, Code::Words);
    let lines: Vec<&str> = errors.lines().collect();
    assert_eq!(
        lines[0],
        "hive rotate: \"developer\" fits 2 agents, and none is taken. Name one by its id:"
    );
    assert_eq!(lines.len(), 3, "{errors}");
    assert!(lines[1].starts_with(&format!("  {}  developer of ", text(AGENT))));
    assert!(lines[2].starts_with(&format!("  {}  developer of ", text(24))));
    assert!(two.commands.take().is_empty());
}

#[test]
fn agents_of_every_page_count_and_a_refusal_lists_twenty_of_them() {
    let of =
        |ids: std::ops::Range<u16>| -> Value { ids.map(|n| agent(n, RUN, "developer")).collect() };
    let mut first = fake::page(of(30..50));
    first["next"] = json!("p2");
    let start = "/v1/agents?name=developer&";
    let fake = (holding().with(start, first))
        .with(
            &format!("{start}limit=1000&next=p2"),
            fake::page(of(50..51)),
        )
        .refusing("/v1/runs/", 404, "not_found");
    let stub = stub(fake, Then::Took);
    let (code, _, errors) = ran(&stub, &["developer"]);
    assert_eq!(code, Code::Words);
    let lines: Vec<&str> = errors.lines().collect();
    assert!(lines[0].contains(" fits 21 agents, "), "{errors}");
    assert_eq!((lines.len(), lines[21]), (22, "  and 1 more."));
    assert!(stub.commands.take().is_empty());
}

#[test]
fn a_session_that_ended_goes_on_by_its_own_command() {
    let (target, body) = sent(&["developer", "--continue", "--say", "Now the tests."]);
    assert_eq!(target, format!("/v1/sessions/{}/continue", text(SESSION)));
    assert_eq!(body, json!({"text": "Now the tests."}));
    let (_, body) = sent(&["developer", "--continue", "--closed-elsewhere"]);
    assert_eq!(body, json!({"text": null, "closed_elsewhere": true}));
    let none = fake::agent_view(AGENT, RUN, "developer");
    let stub = stub(
        holding().with("/v1/agents?name=developer&", fake::page(json!([none]))),
        Then::Took,
    );
    let (code, _, errors) = ran(&stub, &["developer", "--continue"]);
    assert_eq!(code, Code::NotThere);
    assert_eq!(
        errors,
        "hive rotate: The agent developer had no session yet.\n"
    );
    assert!(stub.commands.take().is_empty());
}

#[test]
fn what_cannot_be_sent_is_said_and_nothing_goes_out() {
    let stub = stub(holding(), Then::Took);
    for (words, why) in [
        (&["developer", "--say", " "][..], "--say takes words."),
        (
            &["developer", "--closed-elsewhere"],
            "--closed-elsewhere goes with --continue.",
        ),
    ] {
        let (code, output, errors) = ran(&stub, words);
        assert_eq!((code, output.as_str()), (Code::Words, ""));
        assert_eq!(errors, format!("hive rotate: {why}\n"));
    }
    assert!(stub.commands.take().is_empty());
}

/// The view of a session that Hive runs and that rotates by `way`: what its next request costs and what the rotation.
fn view(way: &str, document: &str, resume: &Value, rotation: &Value) -> Value {
    json!({
        "agent": text(AGENT),
        "session": text(SESSION),
        "handing_off": false,
        "document": document,
        "resume": resume,
        "on_rotate": {"way": way, "cost": rotation, "held": null},
        "on_continue": null,
    })
}

#[test]
fn a_look_at_a_rotation_says_its_way_and_its_costs_and_sends_nothing() {
    let sum = |micros: u64, unpriced: u64| json!({"money": micros, "unpriced": unpriced});
    let held = |words: &str| json!({"message": words, "parameter": null});
    let mut writes = view("latest", "current", &Value::Null, &sum(310_000, 1));
    writes["handing_off"] = json!(true);
    writes["on_rotate"]["held"] = held("The session is writing its handoff already.");
    let mut open = view("pack", "none", &sum(1_200_000, 0), &sum(310_000, 0));
    open["on_rotate"]["held"] = held("Hive did not start it. End it\u{1b}[2J where it runs.");
    open["on_continue"] = json!({
        "way": "resume", "cost": sum(1_200_000, 0), "held": held("It is open in a terminal."),
    });
    let mut closed = open.clone();
    closed["on_rotate"]["held"] = Value::Null;
    closed["on_continue"] = json!({"way": "pack", "cost": sum(310_000, 0), "held": null});
    let mut nameless = view("pack", "none", &Value::Null, &Value::Null);
    nameless["on_rotate"] = Value::Null;
    let mut fresh = nameless.clone();
    fresh["session"] = Value::Null;
    for (view, want) in [
        (
            view("handoff", "behind", &sum(1_200_000, 0), &sum(310_000, 0)),
            "developer: a rotation asks it for a handoff, and its next session starts from that.\nThe next request in its session costs $1.20, a rotation $0.31. The last document that is kept of it is older than its work.\n",
        ),
        (
            writes,
            "developer: a rotation starts its next session from the last document that is kept of it.\nThe next request in its session costs an unknown sum, a rotation $0.31 +1 unpriced. The last document that is kept of it holds all of its work.\nIt is refused now: The session is writing its handoff already.\n",
        ),
        (
            view("resume", "none", &sum(20_000, 0), &sum(20_000, 0)),
            "developer: its session goes on as cheaply as it is, and a rotation is refused unless you name its way.\nThe next request in its session costs $0.02. No document is kept of it.\n",
        ),
        (
            open,
            "developer: a rotation starts its next session from a pack of its transcript.\nThe next request in its session costs $1.20, a rotation $0.31. No document is kept of it.\nIt is refused now: Hive did not start it. End it\\u{1b}[2J where it runs.\nWith --continue the session goes on in its place, for $1.20.\nThat is refused now: It is open in a terminal.\n",
        ),
        (
            closed,
            "developer: a rotation starts its next session from a pack of its transcript.\nThe next request in its session costs $1.20, a rotation $0.31. No document is kept of it.\nWith --continue its work goes on in the next session, from a pack of its transcript, for $0.31.\n",
        ),
        (
            fresh,
            "developer: it had no session yet, so there is none to rotate.\n",
        ),
        (
            nameless,
            "developer: its harness gave no id of its session, so nothing can go on with its work yet.\n",
        ),
    ] {
        let fake = holding().with(
            &format!("/v1/rotations/{}", text(AGENT)),
            fake::one(view.clone()),
        );
        let stub = stub(fake, Then::Took);
        let said = ran(&stub, &["developer", "--show"]);
        assert_eq!(said, (Code::Done, want.to_owned(), String::new()));
        let (code, raw, _) = ran(&stub, &["developer", "--show", "--json"]);
        assert_eq!(code, Code::Done);
        let raw: Value = serde_json::from_str(&raw).expect("JSON");
        assert_eq!(raw, fake::one(view));
        assert!(stub.commands.take().is_empty());
    }
}

#[test]
fn what_the_daemon_answers_is_said_and_gives_the_code() {
    let took = stub(holding(), Then::Took);
    let (code, output, _) = ran(&took, &["developer"]);
    assert_eq!(code, Code::Done);
    assert!(output.starts_with(&format!(
        "developer: recorded as the event {EVENT}. Where it writes its handoff first, "
    )));
    let (_, output, _) = ran(&took, &["developer", "--pack"]);
    assert!(output.contains("Its next session starts once the one before has ended."));
    let (_, output, _) = ran(&took, &["developer", "--continue"]);
    assert!(output.contains("It goes on in the session that ended, or in its next one."));
    let (_, raw, _) = ran(&took, &["developer", "--json"]);
    let raw: Value = serde_json::from_str(&raw).expect("JSON");
    assert_eq!(raw["event"], json!(EVENT));
    for (then, want) in [
        (Then::Problem(422, "command_refused"), Code::Failed),
        (Then::Problem(409, "conflict"), Code::Failed),
        (Then::Problem(404, "not_found"), Code::NotThere),
        (Then::Problem(501, "not_built"), Code::Version),
        (Then::Nothing, Code::NoDaemon),
    ] {
        let stub = stub(holding(), then);
        let (code, output, errors) = ran(&stub, &["developer"]);
        assert_eq!((code, output.as_str()), (want, ""), "{errors}");
        let unknown = errors.contains("What was sent may be recorded all the same");
        assert_eq!(unknown, matches!(then, Then::Nothing), "{errors}");
    }
}
