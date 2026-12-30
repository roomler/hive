//! A launch that the end of the daemon cut before its session had its brief, in the hub (`inbox/unbriefed.rs`): the person
//! has one item about it at the run, which goes by itself, and nothing else changes.

use hive_core::event::run;
use hive_core::spine::RunOutcome;
use hive_store::blobs::clean::passed;
use hive_store::contract::StoreError;

use super::*;
use crate::daemon::inbox::unbriefed::{AGAIN, NotBriefed, STANDS};

impl Case {
    /// The case over a session that Hive launched into a run of its own and of which nothing else is known.
    fn cut(on: bool) -> Self {
        let mut case = Self::not_stopped(on);
        case.clock.advance(ms(1_000));
        let at = case.clock.now();
        case.launch["run"] = json!(RunId::new(at, [111; RANDOM_BYTES]));
        case.launch["agent"] = json!(AgentId::new(at, [112; RANDOM_BYTES]));
        case.launch["session"] = json!(SessionId::new(at, [113; RANDOM_BYTES]));
        case.launch["id"] = json!(EventId::new(at, [114; RANDOM_BYTES]));
        case.launch["at"] = json!(at);
        let text = case.launch.to_string();
        case.hubbed.hub.grow(vec![text]).expect("the log grows");
        case
    }

    /// The end of the run as the part writes it with that of the session.
    fn run_ends(&mut self) {
        let at = self.clock.now();
        let ended = Event::new(EventFields {
            id: EventId::new(at, [115; RANDOM_BYTES]),
            at,
            node: self.hubbed.hub.installation.node,
            source: Source::Hive,
            run: self.place("run"),
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: Data::RunEnded(run::Ended {
                outcome: RunOutcome::NotStarted,
            }),
        });
        let text = serde_json::to_string(&ended.expect("an event")).expect("a text");
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
    }

    /// The part says that the session never had its brief.
    fn not_briefed(&mut self) {
        let told = NotBriefed {
            session: self.place("session"),
            run: self.place("run"),
            agent: self.place("agent"),
            launch: self.place("id"),
            brief: self.brief.clone(),
        };
        let waiting = self.hubbed.hub.not_briefed(told);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }
}

/// The person has one item about a launch that was cut, at the run, however often the part says it and the daemon starts
/// again, and also once they have seen it. It gives the command that starts a session, on a row of its own.
#[test]
fn a_launch_that_was_cut_is_one_item_with_the_command_that_starts_a_session() {
    use hive_api::contract::inbox::InboxItemView;
    use hive_tui::page::needs;
    let mut case = Case::cut(true);
    case.ends(false, 0);
    case.run_ends();
    let brief = passed(b"Go.");
    let brief =
        (case.hubbed.hub).on_the_writer(move |writer| writer.put(brief).map_err(StoreError::new));
    case.brief = Some(brief.expect("the store takes a body"));
    case.not_briefed();
    let words = case.words();
    let session: SessionId = case.place("session");
    let named = session.to_string();
    for part in [&*named, "had its brief", "The brief was:\nGo.\n"] {
        assert!(words.contains(part), "{part}: {words}");
    }
    assert_eq!(words.lines().last(), Some(AGAIN));
    let raised = of_kind(&case.hubbed, "needs_you.raised").remove(0);
    assert_eq!(
        (&raised["run"], &raised["agent"], &raised["session"]),
        (&case.launch["run"], &Value::Null, &Value::Null)
    );
    assert_eq!(raised["data"]["kind"], json!({"kind": "question"}));
    assert_eq!(raised["data"]["recommended"], Value::Null);
    let item: InboxItemView =
        serde_json::from_value(case.items().remove(0)).expect("an item of the API");
    let rows = needs::said(&item, 80);
    let row = format!("{}{AGAIN}", needs::MARK);
    assert!(rows.contains(&row), "{rows:#?}");
    for again in ["at once", "after a start"] {
        if again == "after a start" {
            case.restarts();
        }
        case.not_briefed();
        assert_eq!(case.written(), [0, 1, 0], "{again}");
        assert_eq!(case.items().len(), 1, "{again}");
    }
}

/// The item goes by itself after a day, also where the daemon started again meanwhile, and does not come back.
#[test]
fn an_item_about_a_launch_that_was_cut_goes_by_itself_after_a_day() {
    let mut case = Case::cut(true);
    case.ends(false, 0);
    case.not_briefed();
    case.restarts();
    case.clock.advance(ms(STANDS - 60_001));
    assert!(case.hubbed.hub.fall_due().is_none(), "within the day");
    case.clock.advance(ms(1));
    let waiting = case.hubbed.hub.fall_due().expect("due after the day");
    case.hubbed.hub.fell_due(waiting.kept_now());
    assert_eq!(case.items(), Vec::<Value>::new());
    case.not_briefed();
    assert_eq!(case.written(), [0, 1, 0]);
}

/// Nothing is written of a session that goes on, of one that Hive did not launch, and with the setting steer off.
#[test]
fn nothing_is_written_of_a_launch_that_the_log_does_not_hold_as_over() {
    for why in ["it goes on", "not launched", "steer is off"] {
        let mut case = Case::cut(why != "steer is off");
        match why {
            "it goes on" => {}
            "not launched" => {
                let at = case.clock.now();
                case.launch["session"] = json!(SessionId::new(at, [116; RANDOM_BYTES]));
                case.ends(false, 0);
            }
            _ => {
                case.ends(false, 0);
            }
        }
        case.not_briefed();
        assert_eq!(case.written(), [0; 3], "{why}");
    }
}
