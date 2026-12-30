//! The panel of the terminal UI and `hive answer` over one table of permissions: an option that one of
//! them does not take is not taken by the other either. Each has its own code of the rule, and a yes to
//! words that nobody saw whole is what the rule keeps out, so the two are held to the same items.
//!
//! The panel says what it offers ([`Offer`]). The command says it by what it sends: with `--yes` it asks
//! no question, and it sends an answer to no option but one that it takes. One case is left to the tests
//! of the panel: a permission shown whole with an option that is neither its yes nor its refusal, which
//! the command takes by its number and the panel leaves to the terminal of the session.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use hive_api::contract::inbox::{InboxItemView, ItemState};
use hive_api::server::Answer;
use hive_testkit::runner::home::Home;
use hive_tui::actions::inbox::Offer;
use serde_json::{Value, json};

use super::hub::{api_file, take, write};
use super::{EVENT, SESSION};
use crate::cli::client::Api as _;
use crate::cli::look::fake::{Fake, after, one};
use crate::cli::tests::ran;
use crate::daemon::home::write_api_file;

/// Words that the daemon gave whole.
const WHOLE: bool = false;

/// Words of which the daemon gave the start.
const CUT: bool = true;

/// The words of a text, `None` where the daemon does not hold them, with whether they are cut.
type Text = Option<(&'static str, bool)>;

/// An option with what it does.
type Choice = (Text, Text);

/// A permission by its name in the test, its question and its options, and the options that are taken.
type Case<'a> = (&'a str, Text, &'a [Choice], &'a [usize]);

fn words(text: Text) -> Value {
    text.map_or(Value::Null, |(text, cut)| json!({"text": text, "cut": cut}))
}

/// A permission with this question, and these options with what each does.
fn permission(question: Text, options: &[Choice]) -> Value {
    let body = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    let said: Vec<Value> = options
        .iter()
        .map(|(text, then)| json!({"text": words(*text), "then": words(*then)}))
        .collect();
    json!({
        "item": EVENT,
        "number": 3,
        "kind": {"kind": "permission", "request": SESSION},
        "question": body,
        "options": vec![json!({"text": body, "then": body}); options.len()],
        "recommended": null,
        "deadline": null,
        "raised_at": after(-4),
        "project": null,
        "run": null,
        "agent": null,
        "session": null,
        "state": ItemState::Open,
        "answer": null,
        "aside_until": null,
        "blocked": 0,
        "cold_at": null,
        "late_costs": null,
        "unpriced": false,
        "way": {"kind": "session"},
        "rule_takes": null,
        "said": {"question": words(question), "options": said, "answer": null},
    })
}

/// Ends the server of a test as it is dropped, also where the test failed, so that no failure hangs.
struct Ends<'a>(&'a AtomicBool, SocketAddr);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.1);
    }
}

/// The options, from 1, that `hive answer` sends an answer with to a daemon that holds `item`.
fn sent_by_the_command(item: &Value, options: usize) -> Vec<usize> {
    let home = Home::new("alike").expect("a home of the test");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the loopback");
    let at = listener.local_addr().expect("an address");
    write_api_file(home.folder(), &api_file(at.port())).expect("api.json is written");
    let over = AtomicBool::new(false);
    thread::scope(|scope| {
        let serves = scope.spawn(|| {
            let daemon = Fake::new().with(&format!("/v1/inbox/{EVENT}"), one(item.clone()));
            let mut choices = Vec::new();
            loop {
                let (mut stream, _) = listener.accept().expect("the client connects");
                if over.load(Ordering::SeqCst) {
                    return choices;
                }
                // A client that only looks whether something listens asks nothing.
                let Some(taken) = take(&mut stream) else {
                    continue;
                };
                let (status, body) = if taken.method == "POST" {
                    let body: Value = serde_json::from_slice(&taken.body).expect("a body");
                    let choice = body["choice"].as_u64().expect("an option");
                    choices.push(usize::try_from(choice).expect("a place") + 1);
                    let took = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
                    (202, took.to_string().into_bytes())
                } else {
                    let read = daemon.get(&taken.target).expect("an answer of the fake");
                    (read.status, read.body)
                };
                let answer = Answer {
                    status,
                    headers: Vec::new(),
                    body,
                };
                write(&mut stream, answer, &taken.proven);
            }
        });
        let ends = Ends(&over, at);
        for option in 1..=options {
            let option = option.to_string();
            let line = ["answer", EVENT, "--option", &option, "--yes"];
            let (_, said, errors) = ran(&line, Some(home.folder()));
            assert!(
                said.contains("is recorded") || errors.contains("does not show the whole"),
                "{line:?}: {said}{errors}"
            );
        }
        drop(ends);
        serves.join().expect("the server of the test ends")
    })
}

#[test]
fn the_panel_of_the_terminal_ui_and_the_command_take_the_same_options_of_a_permission() {
    let asks: Text = Some(("May the tool Bash run?", WHOLE));
    let (allow, deny): (Text, Text) = (Some(("allow", WHOLE)), Some(("deny", WHOLE)));
    let does: Text = Some(("The call goes on so.", WHOLE));
    let part: Text = Some(("The call goes", CUT));
    let (yes, no) = ((allow, does), (deny, does));
    let table: &[Case<'_>] = &[
        ("whole", asks, &[yes, no], &[1, 2]),
        ("a question that is missing", None, &[yes, no], &[2]),
        (
            "a question that is cut",
            Some(("May the tool", CUT)),
            &[yes, no],
            &[2],
        ),
        (
            "a yes that says not what it does",
            asks,
            &[(allow, None), no],
            &[2],
        ),
        (
            "a no that says the start of what it does",
            asks,
            &[yes, (deny, part)],
            &[2],
        ),
        ("a yes without its words", asks, &[(None, does), no], &[2]),
        (
            "a no without its words, by its place",
            asks,
            &[yes, (None, does)],
            &[2],
        ),
        ("no words at all", None, &[(None, None), (None, None)], &[2]),
        (
            "the start of a no",
            asks,
            &[yes, (Some(("deny", CUT)), does)],
            &[],
        ),
        (
            "the start of a yes",
            asks,
            &[(Some(("allow", CUT)), does), no],
            &[2],
        ),
        (
            "the start of a yes, and a no by its place",
            asks,
            &[(Some(("allow", CUT)), does), (None, does)],
            &[2],
        ),
        (
            "the start of another option",
            asks,
            &[(Some(("allow all", CUT)), does), no],
            &[2],
        ),
        (
            "another option, and the last without its words",
            asks,
            &[(Some(("allow all", WHOLE)), does), (None, does)],
            &[],
        ),
        (
            "a no, and the last without its words",
            asks,
            &[no, (None, does)],
            &[1],
        ),
        (
            "three options, the last without its words",
            asks,
            &[yes, yes, (None, does)],
            &[],
        ),
        ("two that refuse, and no question", None, &[no, no], &[1, 2]),
        ("a refusal alone", asks, &[no], &[1]),
        (
            "a refusal alone without its words",
            None,
            &[(None, None)],
            &[1],
        ),
    ];
    for (case, question, options, taken) in table {
        let item = permission(*question, options);
        let view: InboxItemView = serde_json::from_value(item.clone()).expect("an item");
        assert_eq!(Offer::of(&view).numbers, *taken, "{case}: the panel");
        let sent = sent_by_the_command(&item, options.len());
        assert_eq!(sent, *taken, "{case}: the command");
    }
}

/// The form of the terminal UI leaves out the project for unfiled work by the path that the daemon gives it.
#[test]
fn the_form_knows_the_project_for_unfiled_work_by_the_name_that_the_daemon_gives_it() {
    let given = crate::daemon::hub::UNFILED;
    assert_eq!(hive_tui::actions::start::UNFILED, given);
}
