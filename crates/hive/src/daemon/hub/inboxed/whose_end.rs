//! The person has a session of Hive open in two terminals beside the process of Hive, and closes one of them
//! (`hub/whose_end.rs`): the log goes on saying that somebody is in the session and that the process of Hive runs. Where
//! nobody else is known to be in it, the end stands where it was told.

use super::runs_on::{Case, PROCESS, again};
use super::*;
use crate::daemon::launched::keeper::Record;

/// The harness of each of the two terminals.
const TERMINALS: [u32; 2] = [41, 42];

/// What runs on the system of the case, each by its id with the time at which it was made.
pub(crate) struct System(pub(crate) Mutex<BTreeMap<u32, u64>>);

impl Processes for System {
    fn process(&self, id: u32) -> Seen {
        let runs = self.0.lock().expect("the processes");
        (runs.get(&id)).map_or(Seen::Gone, |made| Seen::Runs(Process { id, made: *made }))
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// The harness of `process` opens the session, or tells its end in it for `why`.
fn opens(case: &mut Case, process: u32) {
    case.hook_by(Some(process), "SessionStart", r#","source":"resume""#);
}

fn closes(case: &mut Case, process: Option<u32>, why: &str) {
    let why = format!(r#","reason":"{why}""#);
    case.hook_by(process, "SessionEnd", &why);
}

const EXIT: &str = "prompt_input_exit";

/// A session with which Hive went on, whose process had a turn, and what runs beside it.
fn gone_on() -> (Case, Arc<System>) {
    let mut case = Case::new();
    let runs = [(PROCESS.harness, 17), (41, 5), (42, 6)];
    let system = Arc::new(System(Mutex::new(BTreeMap::from(runs))));
    (case.hubbed.hub).watch_with(Arc::clone(&system) as Arc<dyn Processes>);
    let prompt = r#","prompt":"On.""#;
    case.hook_by(Some(PROCESS.harness), "UserPromptSubmit", prompt);
    (case, system)
}

/// Since when somebody else is in the session, as the log says it.
fn in_it_since(case: &Case) -> Option<Timestamp> {
    let viewed = super::super::lock(&case.hubbed.hub.viewed);
    let last = viewed.tree.processes(case.part.tree.session);
    last.and_then(hive_store::projections::tree::last::Last::in_it_since)
}

fn now(case: &Case) -> Timestamp {
    case.clock.now()
}

/// Whichever of the two is closed or goes on in another session, the other one is in the session still, and the process
/// of Hive runs on: the session goes on, what that process asked waits for the person in Hive, and no look has anything to
/// take back. Once the other one is closed too, that end stands, and the looks take it back.
#[test]
fn the_end_of_one_of_two_terminals_leaves_the_other_one_in_the_session() {
    for (first, why) in [(0, EXIT), (1, EXIT), (0, "clear"), (1, "resume")] {
        let what = format!("{first}, {why}");
        let (mut case, _system) = gone_on();
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        case.hook_by(Some(PROCESS.harness), "PreToolUse", call);
        case.streams();
        opens(&mut case, TERMINALS[0]);
        opens(&mut case, TERMINALS[1]);
        let came = now(&case);
        let state = case.state();

        closes(&mut case, Some(TERMINALS[first]), why);
        let end = of_kind(&case.hubbed, "session.ended").pop();
        let end: Timestamp = serde_json::from_value(end.expect("it")["at"].clone()).expect("at");
        let before = came.unix_millis() - 1;
        assert_eq!(
            end.unix_millis(),
            before,
            "{what}: right before the last start of a terminal"
        );
        assert_eq!(in_it_since(&case), Some(came), "{what}");
        assert!(case.is_hives(), "{what}");
        assert_eq!(case.state(), state, "{what}");
        let items = case.items();
        assert_eq!(items.len(), 1, "{what}: {items:?}");
        assert_eq!(items[0]["way"]["kind"], "session", "{what}: {items:?}");
        assert_eq!(case.taken_back(), 1, "{what}: with its end");
        let asked = case.part.asked.load(Ordering::SeqCst);
        case.look(0);
        case.look(again());
        assert_eq!(case.taken_back(), 1, "{what}: no look finds an end");
        assert_eq!(case.part.asked.load(Ordering::SeqCst), asked, "{what}");

        closes(&mut case, Some(TERMINALS[1 - first]), EXIT);
        assert_eq!(in_it_since(&case), None, "{what}");
        assert_eq!(case.state(), "ended", "{what}");
        case.look(0);
        case.look(again());
        assert_eq!(case.taken_back(), 2, "{what}");
        assert!(case.is_hives(), "{what}");
    }
}

/// An end stands where it was told where the watch knows nobody else in the session, where the hook names no process, and
/// where it is that of Hive's own process.
#[test]
fn an_end_stands_where_nobody_else_is_known_to_be_in_the_session() {
    type Comes = fn(&mut Case, &System);
    let cases: [(&str, Comes, Option<u32>); 8] = [
        ("one terminal alone", |case, _| opens(case, 41), Some(41)),
        (
            "the other one was closed",
            |case, _| {
                opens(case, 41);
                opens(case, 42);
                closes(case, Some(42), EXIT);
            },
            Some(41),
        ),
        (
            "the other one went on in another session",
            |case, _| {
                opens(case, 42);
                closes(case, Some(42), "clear");
                opens(case, 41);
            },
            Some(41),
        ),
        (
            "the process of the other one is gone",
            |case, system| {
                opens(case, 42);
                opens(case, 41);
                system.0.lock().expect("the processes").remove(&42);
            },
            Some(41),
        ),
        (
            "another program has its id since",
            |case, system| {
                opens(case, 42);
                opens(case, 41);
                system.0.lock().expect("the processes").insert(42, 9);
            },
            Some(41),
        ),
        (
            "nobody can name the other one",
            |case, _| {
                case.opens();
                opens(case, 41);
            },
            Some(41),
        ),
        (
            "the hook of the end names no process",
            |case, _| {
                opens(case, 41);
                opens(case, 42);
            },
            None,
        ),
        (
            "the process of Hive tells it",
            |case, _| opens(case, 41),
            Some(PROCESS.harness),
        ),
    ];
    for (what, comes, tells) in cases {
        let (mut case, system) = gone_on();
        comes(&mut case, &system);
        let before = case.taken_back();
        closes(&mut case, tells, EXIT);
        let end = of_kind(&case.hubbed, "session.ended").pop().expect("it");
        assert_eq!(end["at"], serde_json::json!(now(&case)), "{what}");
        assert_eq!(case.state(), "ended", "{what}");
        assert_eq!(case.taken_back(), before, "{what}: after two looks alone");
    }
}

/// A terminal that left the session and came back to it is in it again, also where the daemon started in between.
#[test]
fn a_terminal_that_came_back_is_in_the_session_again() {
    let (mut case, _system) = gone_on();
    opens(&mut case, 42);
    closes(&mut case, Some(42), "resume");
    opens(&mut case, 41);
    opens(&mut case, 42);
    let came = now(&case);
    closes(&mut case, Some(41), EXIT);
    assert_eq!(in_it_since(&case), Some(came));
}

/// Where the process of Hive is gone, its end is the part's to say, and nothing says that it runs on.
#[test]
fn nothing_says_of_a_process_that_is_gone_that_it_runs_on() {
    let (mut case, _system) = gone_on();
    opens(&mut case, 41);
    opens(&mut case, 42);
    let came = now(&case);
    case.runs(None::<Record>);
    closes(&mut case, Some(41), EXIT);
    assert_eq!(in_it_since(&case), Some(came));
    assert_eq!(case.taken_back(), 0);
    assert!(!case.is_hives());
}
