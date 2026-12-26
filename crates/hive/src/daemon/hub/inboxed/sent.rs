//! The send in the hub (`inbox/send.rs`): the answer to a permission goes into the launched session that
//! asked, once, with the words that the person read, again where it did not arrive, and not once its
//! request waits no longer.

use std::collections::BTreeSet;
use std::sync::Mutex;

use hive_core::event::permission::{Decided, PermissionVerdict, ReportOn, Reported, Requested};
use hive_core::event::{EventKey, KindName, ReportKey, session};
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_store::blobs::clean::passed;
use hive_store::contract::{BlobError, MemoryStore, StoreError};
use serde_json::json;

use super::super::testing::hub_over;
use super::confirmed::{confirms, files, settles};
use super::turned::{self, posts};
use super::*;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::hub::with_the_log_followed;
use crate::daemon::inbox::confirmed::Declares;
use crate::daemon::inbox::send::{HeldSessions, Now, Says, Sends, ToSession, Told};
use crate::daemon::launched::part::{NotHeld, Outcome};
use crate::daemon::paths::STEER_OFF;
use hive_orch::inbox::give::{Give, gives};

/// The input of the call that the session asks to run, with two spaces that a reader of JSON drops.
const CALL: &str = r#"{"command":  "rm -r build", "description": "Clean"}"#;

/// The id of the call.
const ID: &str = "toolu_07";

/// The sessions that a daemon of a test holds: each answer that they were given, with who is told what
/// became of it, or none held at all.
#[derive(Default)]
struct Holds {
    given: Mutex<Vec<(ToSession, Told)>>,
    none: AtomicBool,
}

impl HeldSessions for Holds {
    fn give(&self, answer: ToSession, told: Told) -> Result<(), NotHeld> {
        if self.none.load(Ordering::SeqCst) {
            return Err(NotHeld);
        }
        self.given.lock().expect("the answers").push((answer, told));
        Ok(())
    }
}

impl Holds {
    /// The answers that they were given since the last call.
    fn took(&self) -> Vec<(ToSession, Told)> {
        std::mem::take(&mut *self.given.lock().expect("the answers"))
    }

    /// The one answer that they were given since the last call.
    fn one(&self) -> (ToSession, Told) {
        let mut took = self.took();
        assert_eq!(took.len(), 1, "one answer goes in");
        took.remove(0)
    }
}

/// A hub whose daemon holds sessions, with what it says.
struct Case {
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    holds: Arc<Holds>,
    said: Queue,
}

/// A hub over `store`, or over an empty one, with the setting steer as `on`.
fn case(on: bool, store: Option<MemoryStore>) -> Case {
    declaring(on, store, Arc::default())
}

/// The same, where the files declare `standing` as it starts.
fn declaring(on: bool, store: Option<MemoryStore>, standing: Arc<Declares>) -> Case {
    checked_by(Arc::new(Clean), on, store, standing)
}

/// The same, whose sanitizer is `sanitizer`.
fn checked_by(
    sanitizer: Arc<dyn Sanitizer>,
    on: bool,
    store: Option<MemoryStore>,
    standing: Arc<Declares>,
) -> Case {
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    let holds = Arc::new(Holds::default());
    let (moved, held) = (
        Arc::clone(&clock),
        Arc::clone(&holds) as Arc<dyn HeldSessions>,
    );
    let over = move |empty| store.unwrap_or(empty);
    let (diagnostics, said) = Diagnostics::new();
    let mut hubbed = hub_over(7, over, move |mut parts, token| {
        parts.diagnostics = diagnostics;
        parts.adapters = vec![Arc::new(Closer::new())];
        parts.clock = moved;
        parts.door.steer = on;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                sanitizer: Some(sanitizer),
                standing,
                ..Given::default()
            },
        )
    });
    // As the part does once it runs.
    hubbed.hub.answers_into(held);
    Case {
        hubbed,
        clock,
        holds,
        said,
    }
}

/// The session that Hive launched.
fn session() -> SessionId {
    SessionId::new(Timestamp::MIN, [21; RANDOM_BYTES])
}

/// A yes to a call with the input `shown`.
fn allows(shown: &str) -> Says {
    Says::Allow {
        shown: shown.to_owned(),
    }
}

/// The input of a call with which the agent of the session asks the person.
const ASKS: &str = r#"{"questions":  [{"question":"Which basket?","options":[{"label":"Red"}]}]}"#;

fn external(text: &str) -> ExternalId {
    ExternalId::try_from(text.to_owned()).expect("an id of the harness")
}

/// The id of the one request of the session.
fn request() -> EventId {
    EventId::derived(&EventKey {
        session: session(),
        kind: KindName::of::<Requested>(),
        harness_id: external(ID),
    })
}

impl Case {
    /// The text of an event of the launched session, with its id drawn from `seed` where `id` gives
    /// none, in its turn where the event sits in one.
    fn event(
        &self,
        source: Source,
        id: Option<EventId>,
        seed: u8,
        turn: bool,
        data: Data,
    ) -> String {
        let at = self.clock.now();
        let person = Actor::Person {
            person: self.hubbed.hub.installation.person,
        };
        let event = Event::new(EventFields {
            id: id.unwrap_or_else(|| EventId::new(at, [seed; RANDOM_BYTES])),
            at,
            node: self.hubbed.hub.installation.node,
            source,
            run: Some(RunId::new(Timestamp::MIN, [22; RANDOM_BYTES])),
            agent: Some(AgentId::new(Timestamp::MIN, [23; RANDOM_BYTES])),
            session: Some(session()),
            turn: turn.then(|| TurnId::new(Timestamp::MIN, [24; RANDOM_BYTES])),
            actor: matches!(data, Data::NeedsYouAnswered(_)).then_some(person),
            data,
        })
        .expect("an event");
        serde_json::to_string(&event).expect("a text")
    }

    /// The reference of `words` in the store.
    fn body(&mut self, words: &str) -> BodyRef {
        let words = passed(words.as_bytes());
        (self.hubbed.hub)
            .on_the_writer(move |writer| writer.put(words).map_err(StoreError::new))
            .expect("the store takes a body")
    }

    /// Hive launched the session, and its stream asks for the permission to run [`CALL`].
    fn asks_on_stream(&mut self) {
        self.asks_with("Bash", Some(ToolClass::Execute), CALL);
    }

    /// The same for a call of the tool `tool` with the input `call`.
    fn asks_with(&mut self, tool: &str, class: Option<ToolClass>, call: &str) {
        let asked = self.body(call);
        let launched = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        let requested = Requested {
            harness_id: Some(external(ID)),
            tool: external(tool),
            class,
        };
        let said = EventId::reported(&ReportKey {
            about: request(),
            kind: KindName::of::<Reported>(),
            source: Source::LaunchStream,
        });
        let reported = Reported {
            about: request(),
            on: ReportOn::Requested { asked: Some(asked) },
        };
        let stream = Source::LaunchStream;
        let texts = vec![
            self.event(
                Source::Hive,
                None,
                31,
                false,
                Data::SessionLaunched(launched),
            ),
            self.event(
                stream.clone(),
                Some(request()),
                0,
                true,
                Data::PermissionRequested(requested),
            ),
            self.event(
                stream,
                Some(said),
                0,
                true,
                Data::PermissionReported(reported),
            ),
        ];
        self.hubbed.hub.grow(texts).expect("the log grows");
    }

    /// A job of a hook of another session, after which the inbox raises what it has to raise.
    fn another_hook(&mut self, seed: u8) {
        let start = r#","source":"startup""#;
        post(
            &mut self.hubbed,
            u64::from(seed),
            seed,
            "SessionStart",
            start,
        );
    }

    /// The item about the request, as the job of a hook raised it.
    fn item(&mut self) -> NeedsYouId {
        self.another_hook(1);
        let inbox = self.hubbed.hub.projections();
        let items = super::super::one_of::<Inbox>(&inbox).items_about(request());
        assert_eq!(items.len(), 1, "one item for one permission");
        items[0]
    }

    /// The status and the body of the daemon's answer to the command `body`, the `n`th of its test, on the
    /// item `item`.
    fn commands(&mut self, n: u8, item: NeedsYouId, body: &serde_json::Value) -> (u16, String) {
        let token = self.hubbed.token.clone();
        let target = format!("/v1/inbox/{item}/answer");
        let id = format!("019af463-8f9b-7000-8000-0000000000{n:02}");
        let answer = self.hubbed.ask(
            "POST",
            &target,
            &token,
            &[("Hive-Command", id.as_str())],
            body.to_string().as_bytes(),
        );
        (
            answer.status,
            String::from_utf8(answer.body).expect("a text"),
        )
    }

    /// The person answers the item `item` with the option at `choice`, and the event that records it.
    fn answers(&mut self, item: NeedsYouId, choice: u32) -> EventId {
        let (status, body) = self.commands(1, item, &json!({ "choice": choice }));
        assert_eq!(status, 202, "{body}");
        let answered = of_kind(&self.hubbed, "needs_you.answered");
        serde_json::from_value(answered[0]["id"].clone()).expect("an id")
    }

    /// The answer of the standing rule `runs` to the item `item`, as an event of now.
    fn of_the_rule(&self, item: NeedsYouId, choice: u32) -> String {
        let answered = Data::NeedsYouAnswered(Answered::new(item, Some(choice), None));
        let text = self.event(Source::Hive, None, 34, true, answered);
        let mut event: serde_json::Value = serde_json::from_str(&text).expect("an event");
        event["actor"] = json!({ "kind": "rule", "rule": "runs", "project": null });
        event.to_string()
    }

    /// Whether the answer that `record` records may go into its session still, as the part asks it before
    /// each try.
    fn lets(&mut self, record: EventId) -> Option<bool> {
        let asked = self.hubbed.hub.gives_still(record);
        let (waiting, says) = asked.expect("the writer takes the question");
        assert!(waiting.kept_now().is_kept(), "the writer answers");
        *says.lock().expect("what it says")
    }

    /// The files that declare the standing rules say `rules` now, and are compared.
    fn declares(&mut self, rules: &'static str) {
        let hub = &mut self.hubbed.hub;
        hub.define_standing(files(rules));
        while let Some(comparing) = hub.rules_to_compare() {
            drop(hub.rules_compared(comparing.run()));
        }
    }

    /// The tick of the ends, as far as the inbox goes.
    fn tick(&mut self) {
        if let Some(waiting) = self.hubbed.hub.fall_due() {
            self.hubbed.hub.fell_due(waiting.kept_now());
        }
    }
}

#[test]
fn a_yes_goes_into_its_session_with_the_words_that_the_person_read() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    assert!(case.holds.took().is_empty(), "nobody answered it");
    let record = case.answers(item, 0);
    let (given, told) = case.holds.one();
    assert_eq!((given.record, given.session), (record, session()));
    assert_eq!(given.call, external(ID));
    assert!(given.says == allows(CALL), "every byte as it came");
    told(Outcome::Reached);
    let said = case.said.taken();
    let line = format!(
        "hive daemon: the answer {record} to the item {item} reached the session {}\n",
        session()
    );
    assert_eq!(said, line);

    // It goes in once, while the call that it let run still runs.
    case.another_hook(2);
    case.tick();
    assert!(case.holds.took().is_empty());
    assert_eq!(case.said.taken(), "");
}

/// A question of the agent is raised with an option for the words of the person and none that says yes. The
/// daemon refuses an answer without words, and says how to answer. The words go into the session once, with
/// the question that the person read, and where the call that waits is another one the log says so and
/// what to do.
#[test]
fn the_words_of_the_person_go_into_the_session_that_asked_a_question() {
    let mut case = case(true, None);
    case.asks_with("AskUserQuestion", None, ASKS);
    let item = case.item();
    // Blanks and characters that no screen shows are no words.
    let shows_nothing = [" \n", "\u{200b}", " \u{feff}\u{2060} ", "\u{0}", "\u{202e}"];
    let without = json!({ "choice": 0 });
    let blank = shows_nothing.map(|text| json!({ "choice": 0, "text": text }));
    for (n, body) in (20..).zip([without].into_iter().chain(blank)) {
        let (status, said) = case.commands(n, item, &body);
        assert_eq!(status, 422, "{said}");
        assert!(said.contains("write them beside the option"), "{said}");
    }
    for (n, body) in [
        (4, json!({ "choice": 1, "text": "Red" })),
        (5, json!({ "choice": null, "text": "Red" })),
    ] {
        let (status, said) = case.commands(n, item, &body);
        assert_eq!(status, 422, "{said}");
        assert!(said.contains("reach no session"), "{said}");
    }
    assert!(of_kind(&case.hubbed, "needs_you.answered").is_empty());
    assert!(case.holds.took().is_empty());

    let words = "  Red, and \"both\" handles\nof it\u{200b} ";
    let (status, said) = case.commands(6, item, &json!({ "choice": 0, "text": words }));
    assert_eq!(status, 202, "{said}");
    let (given, told) = case.holds.one();
    assert!(given.says == allows(ASKS), "the question that was shown");
    assert_eq!(given.words.as_deref(), Some(words), "as they were written");
    assert_eq!((given.session, given.call), (session(), external(ID)));
    told(Outcome::ShownAnother);
    let said = case.said.taken();
    assert!(
        said.contains("until the person interrupts the session"),
        "{said}"
    );
    assert!(
        !said.contains("basket") && !said.contains("handles"),
        "{said}"
    );
    case.tick();
    assert!(case.holds.took().is_empty(), "it goes in once");
}

/// Words that look like a secret go into no session and are not recorded. At a question the refusal says to
/// write them anew or to refuse the question, as no other option of it goes without words.
#[test]
fn words_that_look_like_a_secret_are_no_answer_to_a_question() {
    let masks = super::Says(|body| {
        let words = String::from_utf8_lossy(body);
        if words.contains("quince") {
            Checked::Rewritten(words.replace("quince", "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    });
    let mut case = checked_by(Arc::new(masks), true, None, Arc::default());
    case.asks_with("AskUserQuestion", None, ASKS);
    let item = case.item();
    let (status, said) = case.commands(2, item, &json!({ "choice": 0, "text": "Red quince" }));
    assert_eq!(status, 422, "{said}");
    assert!(said.contains("or refuse the question."), "{said}");
    assert!(!said.contains("quince"), "{said}");
    assert!(of_kind(&case.hubbed, "needs_you.answered").is_empty());
    assert!(case.holds.took().is_empty());
    let (status, said) = case.commands(3, item, &json!({ "choice": 0, "text": "Red" }));
    assert_eq!(status, 202, "{said}");
    assert_eq!(case.holds.one().0.words.as_deref(), Some("Red"));
}

/// A question is refused with no words, and no standing rule answers one, however wide it is: a yes that
/// stands in the log all the same goes to nobody.
#[test]
fn a_question_is_refused_with_no_words_and_no_rule_answers_it() {
    let mut refused = case(true, None);
    refused.asks_with("AskUserQuestion", None, ASKS);
    let item = refused.item();
    refused.answers(item, 1);
    assert!(refused.holds.one().0.says == Says::Deny);

    let mut ruled = case(true, None);
    let wide = "[[rule]]\nname = \"runs\"\nyes = { classes = [\"read\", \"write\", \"execute\"], patterns = [\"*\"] }\n";
    ruled.hubbed.hub.define_standing(files(wide));
    confirms(&mut ruled.hubbed, 1);
    ruled.asks_with("AskUserQuestion", None, ASKS);
    let item = ruled.item();
    ruled.clock.advance(ms(60 * 60_000));
    ruled.tick();
    assert!(of_kind(&ruled.hubbed, "needs_you.answered").is_empty());
    let answered = ruled.of_the_rule(item, 0);
    ruled
        .hubbed
        .hub
        .grow(vec![answered])
        .expect("the log grows");
    ruled.tick();
    assert!(ruled.holds.took().is_empty(), "a yes answers no question");
}

/// A daemon that serves has its writer on a thread of its own, and the projections take what the job of the
/// answer wrote with the hub free. The answer goes into its session from there too, and does not wait for a tick.
#[test]
fn an_answer_goes_in_at_once_where_the_projections_take_the_log_with_the_hub_free() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let queue = turned::Queue::under(&mut case.hubbed);
    let path = format!("/v1/inbox/{item}/answer");
    let waiting = posts(&mut case.hubbed, &path, 1).expect("the command waits for the writer");
    queue.run();
    let hub = Mutex::new(case.hubbed.hub);
    let answer = with_the_log_followed(&hub, waiting.kept_now(), Hub::answer_kept);
    assert_eq!(answer.status, 202);
    // The writer hands the answer over, with the words that its item showed.
    queue.run();
    let (given, _) = case.holds.one();
    assert_eq!((given.session, given.call), (session(), external(ID)));
}

#[test]
fn a_no_goes_into_its_session_and_carries_no_words() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let record = case.answers(item, 1);
    let (given, _told) = case.holds.one();
    assert_eq!((given.record, given.call), (record, external(ID)));
    assert!(given.says == Says::Deny);
}

/// A rule that says yes to a call of the class that runs a command.
const YES: &str =
    "[[rule]]\nname = \"runs\"\nyes = { classes = [\"execute\"], patterns = [\"cargo test*\"] }\n";

/// The same with another class.
const CHANGED: &str = "[[rule]]\nname = \"runs\"\nyes = { classes = [\"read\"] }\n";

/// What happens between the answer of a rule and the moment at which its session takes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Since {
    Nothing,
    /// The files that declare the rules say this now.
    Declared(&'static str),
    /// The person confirms the same rules again.
    ConfirmedAgain,
    /// Something came for the rules with which they are not compared yet.
    NotCompared,
}

/// A yes of a standing rule goes into the session only while the rule stands as the person had confirmed it
/// before, also where the rule goes as the job that hands the yes over waits. A no of it goes in all the
/// same.
#[test]
fn a_yes_of_a_rule_goes_in_only_while_the_rule_stands_as_it_was_confirmed() {
    let gone = Since::Declared("");
    for (since, choice, waits, goes) in [
        (Since::Nothing, 0, false, true),
        (Since::Nothing, 0, true, true),
        (gone, 0, false, false),
        (gone, 0, true, false),
        (gone, 1, false, true),
        (gone, 1, true, true),
        (Since::Declared(CHANGED), 0, false, false),
        (Since::ConfirmedAgain, 0, false, false),
        (Since::ConfirmedAgain, 1, false, true),
        (Since::NotCompared, 0, false, false),
    ] {
        let of = format!("{since:?}, option {choice}, its job waits: {waits}");
        let mut case = case(true, None);
        case.hubbed.hub.define_standing(files(YES));
        confirms(&mut case.hubbed, 1);
        case.asks_on_stream();
        let item = case.item();
        case.clock.advance(ms(1_000));
        case.holds.none.store(true, Ordering::SeqCst);
        let answered = case.of_the_rule(item, choice);
        case.hubbed.hub.grow(vec![answered]).expect("the log grows");
        case.said.taken();
        case.holds.none.store(false, Ordering::SeqCst);
        let queue = waits.then(|| turned::Queue::under(&mut case.hubbed));
        if queue.is_some() {
            assert!(case.hubbed.hub.fall_due().is_none(), "{of}: nothing is due");
        }

        case.clock.advance(ms(60 * 60_000));
        match since {
            Since::Nothing => {}
            Since::Declared(rules) => case.declares(rules),
            Since::ConfirmedAgain => {
                let mut again = of_kind(&case.hubbed, "needs_you.rules_confirmed").remove(0);
                let now = case.clock.now();
                again["id"] = json!(EventId::new(now, [7; RANDOM_BYTES]));
                again["at"] = json!(now);
                let grown = case.hubbed.hub.grow(vec![again.to_string()]);
                grown.expect("the log grows");
            }
            Since::NotCompared => case.hubbed.hub.standing.hold(true),
        }
        match &queue {
            Some(queue) => queue.run(),
            None => case.tick(),
        }
        let took = case.holds.took();
        assert_eq!(took.len(), usize::from(goes), "{of}");
        let says = took.first().map(|(given, _)| given.says == allows(CALL));
        assert_eq!(says, goes.then_some(choice == 0), "{of}");
        let said = case.said.taken();
        let is_over = !goes && since != Since::NotCompared;
        let over = "the standing rule that said yes does not stand now";
        assert_eq!(said.contains(over), is_over, "{of}: {said}");

        if since == Since::NotCompared {
            assert!(
                said.contains("the standing rules are not held against"),
                "{said}"
            );
            case.hubbed.hub.standing.hold(false);
            case.tick();
            assert_eq!(case.holds.took().len(), 1, "{of}: it stands after all");
        }
    }
}

/// An answer that the writer has yet to hand over as the person turns steer off goes into no session, not
/// on a later tick either.
#[test]
fn after_a_turn_off_no_answer_that_waits_goes_into_a_session() {
    for off in [false, true] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let queue = turned::Queue::under(&mut case.hubbed);
        let path = format!("/v1/inbox/{item}/answer");
        let waiting = posts(&mut case.hubbed, &path, 1).expect("a command waits for the writer");
        queue.run();
        let answer = case.hubbed.hub.answer_kept(waiting.kept_now());
        assert_eq!(answer.status, 202, "off: {off}");
        assert!(case.holds.took().is_empty(), "the writer has it to hand");
        if off {
            let turn = posts(&mut case.hubbed, STEER_OFF, 0).expect_err("this hub has no home");
            assert_eq!(turn.status, 500, "it is off all the same");
        }
        queue.run();
        assert_eq!(case.holds.took().len(), usize::from(!off), "off: {off}");
        assert!(!off || case.hubbed.hub.fall_due().is_none());
        queue.run();
        assert!(case.holds.took().is_empty(), "off: {off}");
    }
}

/// The part may ask whether an answer may go still, and the writer answers it only after the person turned
/// steer off. The answer may not go then, though steer was on as the part asked.
#[test]
fn a_question_that_waits_for_the_writer_as_steer_goes_off_lets_nothing_go() {
    for off in [false, true] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let record = case.answers(item, 0);
        let _never_told = case.holds.one();
        let queue = turned::Queue::under(&mut case.hubbed);
        let asked = case.hubbed.hub.gives_still(record);
        let (waiting, says) = asked.expect("the writer takes the question");
        if off {
            let turn = posts(&mut case.hubbed, STEER_OFF, 0).expect_err("this hub has no home");
            assert_eq!(turn.status, 500, "it is off all the same");
        }
        queue.run();
        assert!(waiting.kept_now().is_kept(), "the writer answers");
        assert_eq!(*says.lock().expect("what it says"), Some(!off));
    }
}

/// What comes between two tries of the yes of a rule, for which the keeper of its session gives no answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Between {
    Nothing,
    /// The person turns steer off.
    Off,
    /// The files declare the rule no more.
    RuleGone,
    /// The rules are to be compared again.
    RulesHeld,
    /// The person answers the item with a no.
    PersonSaysNo,
}

/// The part asks before each try, so an answer that waits there for its keeper goes in only while it stands.
/// One that was held back goes in on the tick where it stands after all, and the answer that came after it
/// goes in by itself.
#[test]
fn between_two_tries_an_answer_is_let_go_only_while_it_stands() {
    for (between, lets, goes) in [
        (Between::Nothing, Some(true), Some(allows(CALL))),
        (Between::Off, Some(false), None),
        (Between::RuleGone, Some(false), None),
        (Between::RulesHeld, None, None),
        (Between::PersonSaysNo, Some(false), Some(Says::Deny)),
    ] {
        let mut case = case(true, None);
        case.hubbed.hub.define_standing(files(YES));
        confirms(&mut case.hubbed, 1);
        case.asks_on_stream();
        let item = case.item();
        case.clock.advance(ms(1_000));
        let answered = case.of_the_rule(item, 0);
        case.hubbed.hub.grow(vec![answered]).expect("the log grows");
        let (given, told) = case.holds.one();
        assert_eq!(case.lets(given.record), Some(true), "{between:?}");
        assert!(case.hubbed.hub.steer_is_on());

        case.clock.advance(ms(1_000));
        match between {
            Between::Nothing => {}
            Between::Off => {
                let turn = posts(&mut case.hubbed, STEER_OFF, 0);
                assert_eq!(turn.expect_err("this hub has no home").status, 500);
            }
            Between::RuleGone => case.declares(""),
            Between::RulesHeld => case.hubbed.hub.standing.hold(true),
            Between::PersonSaysNo => {
                let no = Data::NeedsYouAnswered(Answered::new(item, Some(1), None));
                let no = case.event(Source::Hive, None, 35, true, no);
                case.hubbed.hub.grow(vec![no]).expect("the log grows");
            }
        }
        assert_eq!(case.lets(given.record), lets, "{between:?}");
        assert_eq!(case.hubbed.hub.steer_is_on(), between != Between::Off);
        case.said.taken();
        told(Outcome::Withheld);
        let said = case.said.taken();
        assert!(said.contains("was held back"), "{between:?}: {said}");
        case.tick();
        let took = case.holds.took();
        assert_eq!(took.len(), usize::from(goes.is_some()), "{between:?}");
        for (next, _) in took {
            assert!(Some(&next.says) == goes.as_ref(), "{between:?}");
            assert_eq!(case.lets(next.record), Some(true), "{between:?}");
        }
    }
}

/// An answer that did not arrive goes in again on the tick, and not with each job between, and the log of
/// the daemon says so once. Once the harness decided the request, nothing goes in any more.
#[test]
fn an_answer_that_did_not_arrive_goes_in_again_on_the_tick_while_its_request_waits() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    case.holds.none.store(true, Ordering::SeqCst);
    let record = case.answers(item, 0);
    let said = case.said.taken();
    assert!(said.contains(&record.to_string()), "{said}");
    assert!(said.contains("does not hold the session"), "{said}");
    case.holds.none.store(false, Ordering::SeqCst);
    case.another_hook(2);
    assert!(case.holds.took().is_empty(), "not before the tick");

    for said_again in [true, false] {
        case.tick();
        let (given, told) = case.holds.one();
        assert_eq!(given.record, record, "the same answer");
        case.tick();
        assert!(case.holds.took().is_empty(), "it is on its way");
        told(Outcome::NotReached);
        let said = case.said.taken();
        assert_eq!(said.contains("did not reach the session"), said_again);
        assert!(!said.contains("rm -r"), "{said}");
    }

    let decided = Decided {
        harness_id: Some(external(ID)),
        tool: external("Bash"),
        verdict: PermissionVerdict::Allow,
    };
    let id = EventId::derived(&EventKey {
        session: session(),
        kind: KindName::of::<Decided>(),
        harness_id: external(ID),
    });
    let text = case.event(
        Source::LaunchStream,
        Some(id),
        0,
        true,
        Data::PermissionDecided(decided),
    );
    case.hubbed.hub.grow(vec![text]).expect("the log grows");
    case.tick();
    assert!(case.holds.took().is_empty(), "it waits no longer");
}

/// An answer of which nothing tells whether it arrived goes in again on the tick, and the second time says
/// it. Until then nothing says that it did not arrive, whatever is told of a later time.
#[test]
fn an_answer_that_may_have_arrived_goes_in_again_until_something_says_so() {
    let first = EventId::new(Timestamp::MIN, [40; RANDOM_BYTES]);
    for (own, says) in [(true, "reached the session"), (false, "changed nothing")] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let record = case.answers(item, 0);
        let (_, told) = case.holds.one();
        told(Outcome::Unknown);
        let said = case.said.taken();
        assert!(said.contains("may have reached the session"), "{said}");
        for later in [Outcome::NotReached, Outcome::Withheld, Outcome::Unknown] {
            case.tick();
            let (given, told) = case.holds.one();
            assert_eq!(given.record, record, "the same answer");
            told(later);
            assert_eq!(case.said.taken(), "", "{later:?}");
        }
        case.tick();
        let (_, told) = case.holds.one();
        told(Outcome::AlreadyAnswered(if own { record } else { first }));
        let said = case.said.taken();
        assert!(said.contains(says), "{said}");
        assert!(!said.contains("may have"), "{said}");
        case.tick();
        assert!(case.holds.took().is_empty(), "it has an end now");
    }
    // Its request is gone, and nothing says what became of it.
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    case.answers(item, 0);
    let (_, told) = case.holds.one();
    told(Outcome::Unknown);
    drop(case.said.taken());
    case.tick();
    let (_, told) = case.holds.one();
    told(Outcome::Gone);
    assert_eq!(case.said.taken(), "", "it may have arrived before");
    case.tick();
    assert!(case.holds.took().is_empty(), "nothing waits for it");
}

/// Each other outcome is the last of its answer: it is said, and nothing goes in again.
#[test]
fn an_answer_with_an_end_goes_in_once() {
    let first = EventId::new(Timestamp::MIN, [40; RANDOM_BYTES]);
    let mut lines = BTreeSet::new();
    for outcome in [
        Outcome::AlreadyAnswered(first),
        Outcome::Gone,
        Outcome::AsksAQuestion,
        Outcome::ShownAnother,
        Outcome::HoldsASecret,
    ] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let record = case.answers(item, 0);
        let (_, told) = case.holds.one();
        told(outcome);
        let said = case.said.taken();
        assert_eq!(said.lines().count(), 1, "{outcome:?}: {said}");
        assert!(said.contains(&record.to_string()), "{outcome:?}: {said}");
        lines.insert(said.replace(&record.to_string(), ""));
        case.tick();
        assert!(case.holds.took().is_empty(), "{outcome:?}");
    }
    assert_eq!(lines.len(), 5, "each is said in its own words: {lines:?}");
}

/// What is to be given stands in the log alone, so a daemon that was killed before the answer arrived
/// gives it at its next start, and its keeper then names the first answer, which was this one.
#[test]
fn a_daemon_that_starts_again_gives_what_the_log_says_is_to_be_given() {
    let mut before = case(true, None);
    before.asks_on_stream();
    let item = before.item();
    let record = before.answers(item, 0);
    let _never_told = before.holds.one();
    let store = before.hubbed.hub.into_store().expect("the store");

    let off = case(false, Some(store));
    assert!(off.holds.took().is_empty(), "nothing with the setting off");
    let store = off.hubbed.hub.into_store().expect("the store");
    let after = case(true, Some(store));
    let (given, told) = after.holds.one();
    assert_eq!(given.record, record);
    told(Outcome::AlreadyAnswered(record));
    assert!(after.said.taken().contains("reached the session"));
}

/// Over a restart the yes of a standing rule goes in where the rule stands still by the files of that start,
/// and not where they declare it no more, nor where the store holds no more what the person confirmed and the
/// files declare something else. Where the file that declares the rules does not read, nobody knows, and it
/// waits: once the file reads again, it goes in where the rule stands.
#[test]
fn after_a_restart_a_yes_of_a_rule_goes_in_where_the_rule_stands_still() {
    use hive_store::contract::Writer;
    let broken = "[[rule";
    let more = format!("{YES}[[rule]]\nname = \"reads\"\nask = {{ classes = [\"read\"] }}\n");
    for (rules, is_kept, goes) in [
        (YES, true, true),
        (more.as_str(), true, true),
        ("", true, false),
        (more.as_str(), false, false),
        (broken, true, false),
    ] {
        let mut before = case(true, None);
        before.hubbed.hub.define_standing(files(YES));
        confirms(&mut before.hubbed, 1);
        before.asks_on_stream();
        let item = before.item();
        before.clock.advance(ms(1_000));
        before.holds.none.store(true, Ordering::SeqCst);
        let answered = before.of_the_rule(item, 0);
        let grown = before.hubbed.hub.grow(vec![answered]);
        grown.expect("the log grows");
        let texts = before.hubbed.texts();
        let mut store = before.hubbed.hub.into_store().expect("the store");
        if !is_kept {
            store = MemoryStore::new(Writer::store(&store));
            store.append(texts).expect("the store takes the log");
        }

        let mut after = declaring(true, Some(store), files(rules));
        assert_eq!(after.holds.took().len(), usize::from(goes), "{rules}");
        let said = after.said.taken();
        let is_known = rules != broken;
        let is_over = is_known && !goes;
        assert_eq!(said.contains("does not stand now"), is_over, "{said}");
        let not_known = "the standing rules are not held against";
        assert_eq!(said.contains(not_known), !is_known, "{said}");
        if rules == broken {
            after.hubbed.hub.define_standing(files(YES));
            settles(&mut after.hubbed);
            after.tick();
            assert_eq!(after.holds.took().len(), 1, "it reads again");
        }
    }
}

/// A yes carries the words of the question that the person read, also where the report of the request
/// holds others. An item that did not show its call offers no yes. Should one stand in the log all the
/// same, as from another build, nothing goes into the session, and neither where the option that was
/// chosen is not Hive's own word for a yes, which the log gives to nobody (`give.rs`).
#[test]
fn a_yes_carries_what_its_item_showed_and_goes_nowhere_where_that_was_no_call() {
    let shows = |tool: &str, call: &str| {
        format!("A session asks for the permission to use the tool {tool}, for this call:\n{call}")
    };
    let other = r#"{"command":"ls"}"#;
    // As the question of a call that a rule holds, whose reason holds a line that announces a call.
    let held = |call: &str| {
        let reason = "ask first.\nThis is the call:\nnone";
        format!(
            "A session asks for the permission to use the tool Bash.\nThe rule guard leaves the call to you, for this reason: {reason}\nThis is the call:\n{call}"
        )
    };
    for (question, first, goes) in [
        (shows("Bash", CALL), "allow", Some(CALL)),
        (shows("Bash", other), "allow", Some(other)),
        (held(CALL), "allow", Some(CALL)),
        (held(CALL), "deny", None),
        (shows("Bash", CALL), "deny", None),
        (shows("Read", "{}"), "allow", None),
        (
            "A session asks for the permission to use the tool Bash.".to_owned(),
            "allow",
            None,
        ),
    ] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let is_a_yes = first == "allow";
        let (question, first, last) = (case.body(&question), case.body(first), case.body("deny"));
        let option = |text: BodyRef| NeedsYouOption {
            then: text.clone(),
            text,
        };
        let item = NeedsYouId::new(Timestamp::MIN, [30; RANDOM_BYTES]);
        let raised = RaisedItem::new(RaisedItemFields {
            id: item,
            kind: NeedsYouKind::Permission { request: request() },
            question,
            options: vec![option(first), option(last)],
            recommended: None,
            deadline: None,
        })
        .expect("an item");
        let answered = Answered::new(item, Some(0), None);
        let texts = vec![
            case.event(Source::Hive, None, 32, true, Data::NeedsYouRaised(raised)),
            case.event(
                Source::Hive,
                None,
                33,
                true,
                Data::NeedsYouAnswered(answered),
            ),
        ];
        case.hubbed.hub.grow(texts).expect("the log grows");
        let took = case.holds.took();
        let says: Vec<Says> = took.into_iter().map(|(given, _)| given.says).collect();
        let expected: Vec<Says> = goes.map(allows).into_iter().collect();
        assert!(says == expected, "{goes:?}");
        let said = case.said.taken();
        let unsaid = said.contains("did not show the call");
        assert_eq!(unsaid, is_a_yes && goes.is_none(), "{said}");
        assert!(!said.contains("rm -r"), "{said}");
        case.tick();
        assert!(case.holds.took().is_empty(), "nor on the tick");
    }
}

/// A part that did not start holds no session. What the person answers then waits, and goes in as a part
/// starts, without a tick before it.
#[test]
fn an_answer_that_waits_for_the_part_goes_in_as_it_starts() {
    let mut case = case(true, None);
    let off = Arc::new(Holds::default());
    off.none.store(true, Ordering::SeqCst);
    case.hubbed.hub.answers_into(off);
    case.asks_on_stream();
    let item = case.item();
    let record = case.answers(item, 0);
    assert!(case.holds.took().is_empty(), "the part is off");
    let said = case.said.taken();
    assert!(said.contains("does not hold the session"), "{said}");
    let holds = Arc::clone(&case.holds) as Arc<dyn HeldSessions>;
    case.hubbed.hub.answers_into(holds);
    assert_eq!(case.holds.one().0.record, record);
}

/// The words of the item of a case, which the store reads only once it can.
struct ReadsLater {
    chosen: BodyRef,
    reads: bool,
}

impl Blobs for ReadsLater {
    fn put(&mut self, _: hive_store::contract::Passed) -> Result<BodyRef, BlobError> {
        Err(BlobError::Store(StoreError::new(
            "a case puts nothing here",
        )))
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        if !self.reads {
            return Err(BlobError::Store(StoreError::new("the disk is away")));
        }
        let words = if *body == self.chosen {
            "allow".to_owned()
        } else {
            format!(
                "A session asks for the permission to use the tool Bash, for this call:\n{CALL}"
            )
        };
        Ok(words.into_bytes())
    }
}

/// Where the store does not read what the item showed, the yes waits and the log says so. It goes in on the
/// next tick on which the store reads, with those words.
#[test]
fn a_yes_whose_question_did_not_read_once_goes_in_on_the_next_tick() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let record = case.answers(item, 0);
    drop(case.holds.took());
    let hub = &case.hubbed.hub;
    let followers = hub.projections();
    let now = Now {
        inbox: super::super::one_of::<Inbox>(&followers),
        standing: &hub.standing,
        node: hub.installation.node,
    };
    let all = gives(now.inbox);
    assert_eq!(all.len(), 1, "one answer is to be given");
    let mut blobs = ReadsLater {
        chosen: all[0].chosen.clone(),
        reads: false,
    };
    let sends = Sends::new(Arc::clone(&case.holds) as Arc<dyn HeldSessions>);
    let (diagnostics, said) = Diagnostics::new();
    sends.hand(sends.due(all.clone(), false), &now, &blobs, &diagnostics);
    assert!(case.holds.took().is_empty(), "nobody knows what it showed");
    let said = said.taken();
    assert!(said.contains("the store did not read"), "{said}");
    assert!(
        sends.due(all.clone(), false).is_empty(),
        "not before the tick"
    );
    blobs.reads = true;
    sends.hand(sends.due(all, true), &now, &blobs, &diagnostics);
    let (given, _told) = case.holds.one();
    assert_eq!(given.record, record);
    assert!(given.says == allows(CALL), "with the words that it showed");
}

/// An answer whose job the writer did not take goes in on the next tick, and one that is no longer to be
/// given is forgotten.
#[test]
fn an_answer_that_was_not_handed_over_waits_for_the_tick() {
    let body =
        || BodyRef::try_from(format!("{WITHHELD}:{}", "cd".repeat(20))).expect("a reference");
    let give = Give {
        item: NeedsYouId::new(Timestamp::MIN, [30; RANDOM_BYTES]),
        record: EventId::new(Timestamp::MIN, [31; RANDOM_BYTES]),
        session: session(),
        call: external(ID),
        tool: external("Bash"),
        verdict: PermissionVerdict::Deny,
        question: body(),
        chosen: body(),
    };
    let sends = Sends::new(Arc::new(Holds::default()));
    let all = || vec![give.clone()];
    assert_eq!(sends.due(all(), false), all());
    assert!(sends.due(all(), true).is_empty(), "it is on its way");
    sends.put_back(&[give.record]);
    assert!(sends.due(all(), false).is_empty(), "not before the tick");
    assert_eq!(sends.due(all(), true), all());
    assert!(sends.due(Vec::new(), true).is_empty());
    assert_eq!(sends.due(all(), false), all(), "it was forgotten");
}
