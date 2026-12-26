//! The send in the hub (`inbox/send.rs`): the answer to a permission goes into the launched session that
//! asked, once, with the words that the person read, again where it did not arrive, and not once its
//! request waits no longer.

use std::collections::BTreeSet;
use std::sync::Mutex;

use hive_api::contract::inbox::{InboxItemView, Went};
use hive_core::event::permission::{Decided, PermissionVerdict, ReportOn, Reported, Requested};
use hive_core::event::{EventKey, KindName, ReportKey, session};
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_store::blobs::clean::passed;
use hive_store::contract::{BlobError, MemoryStore, StoreError};
use serde_json::json;

use super::super::testing::hub_over;
use super::confirmed::{confirms, files, settles};
use super::served::get;
use super::turned::{self, posts, posts_what};
use super::*;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::hub::with_the_log_followed;
use crate::daemon::inbox::confirmed::Declares;
use crate::daemon::inbox::send::{HeldSessions, KEPT, Now, Says, Sends, ToSession, Told};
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

    /// How far the answer in force of the item `item` came, as its own page says it, and whether the list of
    /// the inbox gives the item.
    fn went(&mut self, item: NeedsYouId) -> (serde_json::Value, bool) {
        let (status, page) = get(&mut self.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(status, 200, "{page}");
        let (_, listed) = get(&mut self.hubbed, "/v1/inbox");
        let items = listed["items"].as_array().expect("the items");
        let went = page["item"]["answer"]["went"].clone();
        (went, items.iter().any(|one| one["item"] == json!(item)))
    }

    /// The harness decides the request with `verdict`, as its stream says it.
    fn decides(&mut self, verdict: PermissionVerdict) {
        let decided = Decided {
            harness_id: Some(external(ID)),
            tool: external("Bash"),
            verdict,
        };
        let id = EventId::derived(&EventKey {
            session: session(),
            kind: KindName::of::<Decided>(),
            harness_id: external(ID),
        });
        let decided = Data::PermissionDecided(decided);
        let text = self.event(Source::LaunchStream, Some(id), 0, true, decided);
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
    }

    /// The person puts the item `item` aside until `until` as their command `n`: its status.
    fn puts_aside(&mut self, item: NeedsYouId, n: u8, until: Option<Timestamp>) -> u16 {
        let token = self.hubbed.token.clone();
        let command = format!("019af463-8f9b-7000-8000-0000000000{n}");
        let aside = self.hubbed.ask(
            "POST",
            &format!("/v1/inbox/{item}/defer"),
            &token,
            &[("Hive-Command", &command)],
            json!({ "until": until }).to_string().as_bytes(),
        );
        aside.status
    }

    /// Holds the routes to what the contract says of the answered item `item`, whose request `waits` or not:
    /// the list gives it where [`InboxItemView::listed`] says so and its request waits, and there it is put
    /// aside and another answer is taken, as [`InboxItemView::answerable`] says. An answer that names one of
    /// before or none is a conflict there, and every command is refused where the list does not give the item.
    /// The refusal is in force after it where the item took one. It gives how far the answer came.
    fn by_the_contract(&mut self, item: NeedsYouId, waits: bool, of: &str) -> serde_json::Value {
        let (_, page) = get(&mut self.hubbed, &format!("/v1/inbox/{item}"));
        let view: InboxItemView = serde_json::from_value(page["item"].clone()).expect("an item");
        let (went, listed) = self.went(item);
        assert_eq!(listed, view.listed() && waits, "{of}: in the list, {went}");
        let takes = view.answerable() && waits;
        assert_eq!(
            listed, takes,
            "{of}: what is listed takes an answer, {went}"
        );
        let until = self.clock.now().checked_add(ms(3_600_000));
        let aside = self.puts_aside(item, 90, until);
        assert_eq!(aside, if takes { 202 } else { 422 }, "{of}: aside, {went}");
        let (_, page) = get(&mut self.hubbed, &format!("/v1/inbox/{item}"));
        let shows = json!(until.filter(|_| takes));
        assert_eq!(page["item"]["aside_until"], shows, "{of}: {went}");
        assert_eq!(self.went(item), (went.clone(), listed), "{of}: put aside");
        let in_force = view.answer.as_ref().expect("an answer in force").event;
        let before = EventId::new(Timestamp::MIN, [41; RANDOM_BYTES]);
        for (n, seen) in [(91, None), (92, Some(before)), (93, Some(in_force))] {
            let answer = json!({ "choice": 1, "seen": seen });
            let (status, body) = self.commands(n, item, &answer);
            let expected = match (takes, seen == Some(in_force)) {
                (false, _) => 422,
                (true, false) => 409,
                (true, true) => 202,
            };
            assert_eq!(status, expected, "{of}: {went}, seen {seen:?}: {body}");
        }
        went
    }

    /// The answer of the standing rule `runs` to the item `item`, as an event of now.
    fn of_the_rule(&self, item: NeedsYouId, choice: u32) -> String {
        let answered = Data::NeedsYouAnswered(Answered::new(item, Some(choice), None));
        let text = self.event(Source::Hive, None, 34, true, answered);
        let mut event: serde_json::Value = serde_json::from_str(&text).expect("an event");
        event["actor"] = json!({ "kind": "rule", "rule": "runs", "project": null });
        event.to_string()
    }

    /// The standing rule `runs` answers the item `item` with a yes, in a job of this daemon, which so knows the
    /// answer as its own: the event that records it.
    fn rule_says_yes(&mut self, item: NeedsYouId) -> EventId {
        let answered = self.of_the_rule(item, 0);
        let event: serde_json::Value = serde_json::from_str(&answered).expect("an event");
        let record = serde_json::from_value(event["id"].clone()).expect("an id");
        let sends = self.hubbed.hub.sends.as_ref().expect("the send");
        sends.recorded(record);
        self.hubbed.hub.grow(vec![answered]).expect("the log grows");
        record
    }

    /// The person confirms the standing rules anew, as they are.
    fn confirms_again(&mut self) {
        let mut again = of_kind(&self.hubbed, "needs_you.rules_confirmed").remove(0);
        let now = self.clock.now();
        again["id"] = json!(EventId::new(now, [7; RANDOM_BYTES]));
        again["at"] = json!(now);
        let grown = self.hubbed.hub.grow(vec![again.to_string()]);
        grown.expect("the log grows");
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
/// the question that the person read. Where the call that waits is another one the log says so and what to
/// do, and the item stays in the list for it.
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
        said.contains("The person may refuse it in place of this answer"),
        "{said}"
    );
    assert!(
        !said.contains("basket") && !said.contains("handles"),
        "{said}"
    );
    case.tick();
    assert!(case.holds.took().is_empty(), "it goes in once");

    // The item stays in the list, and there the person refuses the question that waits, whatever it asks.
    let another = json!({ "kind": "another_call" });
    assert_eq!(case.went(item), (another, true));
    let words = of_kind(&case.hubbed, "needs_you.answered")[0]["id"].clone();
    let refuses = json!({ "choice": 1, "seen": words });
    let (status, said) = case.commands(7, item, &refuses);
    assert_eq!(status, 202, "{said}");
    let (given, told) = case.holds.one();
    assert!(given.says == Says::Deny && given.words.is_none());
    told(Outcome::Reached);
    let reached = json!({ "kind": "reached" });
    assert_eq!(case.went(item), (reached, false));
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
        if choice == 0 {
            case.rule_says_yes(item);
        } else {
            let answered = case.of_the_rule(item, choice);
            case.hubbed.hub.grow(vec![answered]).expect("the log grows");
        }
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
            Since::ConfirmedAgain => case.confirms_again(),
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

        if is_over && queue.is_none() {
            let rule = of_kind(&case.hubbed, "needs_you.answered").remove(0)["id"].clone();
            assert_eq!(
                case.went(item),
                (json!({ "kind": "rule_over" }), true),
                "{of}"
            );
            let own = json!({ "choice": 0, "seen": rule });
            let (status, body) = case.commands(3, item, &own);
            assert_eq!(status, 202, "{of}: {body}");
            let (given, _) = case.holds.one();
            assert!(given.says == allows(CALL), "{of}: the person's own yes");
        }
        if since == Since::NotCompared {
            assert!(
                said.contains("the standing rules are not held against"),
                "{said}"
            );
            // Nobody knows whether the rule is over, so nothing says that it is.
            assert_eq!(case.went(item), (kind("not_reached"), true), "{of}");
            case.hubbed.hub.standing.hold(false);
            case.tick();
            assert_eq!(case.holds.took().len(), 1, "{of}: it stands after all");
        }
    }
}

/// An answer that the writer has yet to hand over as the person turns steer off goes into no session, not
/// on a later tick either, and is said to be in none.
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
        // The job that was to hand it over handed nothing, so it is not on its way any more. The inbox is read
        // only while steer is on, so this is what the person reads who turns it on again. The reads wait for
        // the writer in this thread.
        queue.holds_no_more();
        case.hubbed.hub.door.steer = true;
        let word = if off { "not_reached" } else { "on_its_way" };
        assert_eq!(case.went(item), (kind(word), true), "off: {off}");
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

    case.decides(PermissionVerdict::Allow);
    case.tick();
    assert!(case.holds.took().is_empty(), "it waits no longer");
    assert_eq!(case.went(item).0, json!({ "kind": "gone" }));
}

/// The word `of` of an answer in force.
fn kind(of: &str) -> serde_json::Value {
    json!({ "kind": of })
}

/// The API says how far the answer in force came. While the session may not have the answer the item stays in
/// the list and the person may change it, and where the session had the first one, that one stands.
#[test]
fn the_api_says_how_far_an_answer_came_and_takes_another_until_it_arrived() {
    for (outcome, went, listed) in [
        (Outcome::Reached, kind("reached"), false),
        (Outcome::Gone, kind("gone"), false),
        (Outcome::NotReached, kind("not_reached"), true),
        (Outcome::AsksAQuestion, kind("needs_words"), true),
        (Outcome::ShownAnother, kind("another_call"), true),
        (Outcome::HoldsASecret, kind("another_call"), true),
        (Outcome::Unknown, kind("unknown"), true),
    ] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let first = case.answers(item, 0);
        assert_eq!(case.went(item), (kind("on_its_way"), true));
        let (_, told) = case.holds.one();
        case.said.taken();
        told(outcome);
        assert_eq!(case.went(item), (went, listed), "{outcome:?}");
        // The log names what the API has one word for.
        let said = case.said.taken();
        for (words, of) in [
            ("is not the one that its item showed", Outcome::ShownAnother),
            ("since it holds a secret", Outcome::HoldsASecret),
        ] {
            assert_eq!(said.contains(words), outcome == of, "{outcome:?}: {said}");
        }

        let (status, body) = case.commands(3, item, &json!({ "choice": 1, "seen": first }));
        assert_eq!(
            status,
            if listed { 202 } else { 422 },
            "{outcome:?}: {body}"
        );
        if listed {
            let (given, told) = case.holds.one();
            assert!(given.says == Says::Deny, "{outcome:?}: the newest answer");
            told(Outcome::AlreadyAnswered(first));
            let earlier = json!({ "kind": "earlier", "event": first });
            assert_eq!(case.went(item), (earlier, false), "{outcome:?}");
        }
    }
}

/// What came of an answer, for a row of the contract.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Came {
    /// Nothing was told of it.
    Nothing,
    Told(Outcome),
    /// A standing rule gave it, and stands no more since.
    RuleOver(Over),
}

/// How a standing rule stands no more as the person had confirmed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Over {
    TakenOut,
    Changed,
    ConfirmedAnew,
}

impl Over {
    /// What the files declare once the rule is over.
    fn declares(self) -> &'static str {
        match self {
            Self::TakenOut => "",
            Self::Changed => CHANGED,
            Self::ConfirmedAnew => YES,
        }
    }
}

/// Each word of the contract, with what the routes then do: while the request waits and once the harness
/// decided it, before the daemon looks at the answers again and after, and the same where a daemon before
/// this one recorded the answer and the session may have it. No word of a request that ended says that it
/// waits. Of an answer that this daemon did not record none says that it was given to nobody, and none that
/// it was held back since its rule is over.
#[test]
fn the_routes_do_what_the_contract_says_of_each_word() {
    let first = EventId::new(Timestamp::MIN, [40; RANDOM_BYTES]);
    let earlier = json!({ "kind": "earlier", "event": first });
    let told = Came::Told;
    // The words of an answer of this daemon while its request waits and once it ended, and of one of before.
    for (came, [waits, ended], [waits_of_before, ended_of_before]) in [
        (
            Came::Nothing,
            [kind("on_its_way"), kind("unknown")],
            [kind("on_its_way"), kind("unknown")],
        ),
        (
            told(Outcome::Reached),
            [kind("reached"), kind("reached")],
            [kind("reached"), kind("reached")],
        ),
        (
            told(Outcome::AlreadyAnswered(first)),
            [earlier.clone(), earlier.clone()],
            [earlier.clone(), earlier],
        ),
        (
            told(Outcome::Gone),
            [kind("gone"), kind("gone")],
            [NOTHING, NOTHING],
        ),
        (
            told(Outcome::NotReached),
            [kind("not_reached"), kind("gone")],
            [kind("not_reached"), NOTHING],
        ),
        (
            told(Outcome::Withheld),
            [kind("not_reached"), kind("gone")],
            [kind("not_reached"), NOTHING],
        ),
        (
            told(Outcome::AsksAQuestion),
            [kind("needs_words"), kind("gone")],
            [kind("needs_words"), kind("gone")],
        ),
        (
            told(Outcome::ShownAnother),
            [kind("another_call"), kind("gone")],
            [kind("another_call"), kind("gone")],
        ),
        (
            told(Outcome::HoldsASecret),
            [kind("another_call"), kind("gone")],
            [kind("another_call"), kind("gone")],
        ),
        (
            told(Outcome::Unknown),
            [kind("unknown"), kind("unknown")],
            [kind("unknown"), kind("unknown")],
        ),
        (
            Came::RuleOver(Over::TakenOut),
            [kind("rule_over"), kind("gone")],
            [kind("unknown"), NOTHING],
        ),
        (
            Came::RuleOver(Over::Changed),
            [kind("rule_over"), kind("gone")],
            [kind("unknown"), NOTHING],
        ),
        (
            Came::RuleOver(Over::ConfirmedAnew),
            [kind("rule_over"), kind("gone")],
            [kind("unknown"), NOTHING],
        ),
    ] {
        for (restarts, ends, ticks) in [
            (false, false, false),
            (false, false, true),
            (false, true, false),
            (false, true, true),
            (true, false, false),
            (true, false, true),
            (true, true, false),
            (true, true, true),
        ] {
            let of = format!("{came:?}, restarts {restarts}, ends {ends}, ticks {ticks}");
            let mut case = answered_so(came, restarts);
            let item = items_of(&case)[0];
            if ends {
                case.decides(PermissionVerdict::Allow);
            }
            if ticks {
                case.tick();
            }
            let word = match (restarts, ends) {
                (false, false) => &waits,
                (false, true) => &ended,
                (true, false) => &waits_of_before,
                (true, true) => &ended_of_before,
            };
            // What did not arrive is on its way again after a tick.
            if !(ticks && !ends && !case.holds.took().is_empty()) {
                assert_eq!(&case.went(item).0, word, "{of}");
            }
            case.by_the_contract(item, !ends, &of);
        }
    }
}

/// What the API gives of `went` where it says nothing.
const NOTHING: serde_json::Value = serde_json::Value::Null;

/// The items about the request of the session of `case`.
fn items_of(case: &Case) -> Vec<NeedsYouId> {
    let inbox = case.hubbed.hub.projections();
    super::super::one_of::<Inbox>(&inbox).items_about(request())
}

/// A case whose session asks, and whose answer came as `came` says, where `restarts` says so after a daemon
/// that gave the session the answer went.
fn answered_so(came: Came, restarts: bool) -> Case {
    let mut case = case(true, None);
    if matches!(came, Came::RuleOver(_)) {
        case.hubbed.hub.define_standing(files(YES));
        confirms(&mut case.hubbed, 1);
    }
    case.asks_on_stream();
    let item = case.item();
    case.clock.advance(ms(1_000));
    let over = match came {
        Came::RuleOver(over) => {
            case.rule_says_yes(item);
            Some(over)
        }
        _ => {
            case.answers(item, 0);
            None
        }
    };
    let (_, mut told) = case.holds.one();
    if let Some(over) = over {
        // The one that is there held it back before the session had it, and the one before gave it.
        told(if restarts {
            Outcome::Reached
        } else {
            Outcome::Withheld
        });
        case.clock.advance(ms(1_000));
        if over == Over::ConfirmedAnew {
            case.confirms_again();
        }
        if restarts {
            let store = case.hubbed.hub.into_store().expect("the store");
            case = declaring(true, Some(store), files(over.declares()));
            case.clock.advance(ms(60_000));
        } else {
            case.declares(over.declares());
            case.tick();
        }
        assert!(case.holds.took().is_empty(), "{over:?}: it is not given");
        return case;
    }
    if restarts {
        let store = case.hubbed.hub.into_store().expect("the store");
        case = self::case(true, Some(store));
        // It goes on from there, as a clock does. The ids of a test are drawn anew from its first moment.
        case.clock.advance(ms(60_000));
        told = case.holds.one().1;
    }
    if let Came::Told(outcome) = came {
        told(outcome);
    }
    case
}

/// On each tick a job is to ask anew whether the rule behind a yes stands. Until the writer ran it, nothing says
/// that the yes is on its way: nobody gives it. Nor where that job was not taken, or handed nothing over.
#[test]
fn a_yes_of_a_rule_that_is_over_is_told_as_such_while_the_writer_is_to_look_again() {
    for (restarts, waits, word) in [
        (false, true, Some(Went::RuleOver)),
        (false, false, Some(Went::Gone)),
        (true, true, Some(Went::Unknown)),
        (true, false, None),
    ] {
        let mut case = answered_so(Came::RuleOver(Over::TakenOut), restarts);
        let yes = of_kind(&case.hubbed, "needs_you.answered").remove(0)["id"].clone();
        let yes: EventId = serde_json::from_value(yes).expect("an id");
        let sends = case.hubbed.hub.sends.clone().expect("the send");
        let queue = turned::Queue::under(&mut case.hubbed);
        for step in ["before", "as the job waits", "after", "not taken"] {
            match step {
                "before" => {}
                "after" => queue.run(),
                "not taken" => {
                    let followers = case.hubbed.hub.projections();
                    let all = gives(super::super::one_of::<Inbox>(&followers));
                    assert_eq!(sends.due(all, true).len(), 1, "a job is to look again");
                    sends.put_back(&[yes]);
                }
                _ => assert!(case.hubbed.hub.fall_due().is_none(), "nothing is due"),
            }
            let went = sends.look().went(yes, [], waits);
            assert_eq!(went, word, "restarts {restarts}, waits {waits}: {step}");
        }
        assert!(case.holds.took().is_empty(), "nobody gives it");
    }
}

/// A standing rule said yes, and the call runs on it as the daemon starts again. By then the rule stands no
/// more, so nobody gives the yes again and nobody asks the keeper. The person is not told that it was held
/// back. They answer the item, and the keeper then names the yes.
#[test]
fn a_yes_of_a_rule_that_the_session_may_have_is_not_told_as_held_back() {
    for over in [Over::TakenOut, Over::Changed, Over::ConfirmedAnew] {
        let mut case = answered_so(Came::RuleOver(over), true);
        let item = items_of(&case)[0];
        for ticks in [false, true] {
            if ticks {
                case.tick();
            }
            assert_eq!(case.went(item), (kind("unknown"), true), "{over:?}");
        }
        let said = case.said.taken();
        assert!(!said.contains("the call waits on"), "{over:?}: {said}");
        let of_it = said.matches("does not know whether").count();
        assert_eq!(of_it, 1, "{over:?}: said once: {said}");

        let yes = of_kind(&case.hubbed, "needs_you.answered").remove(0)["id"].clone();
        let (status, body) = case.commands(3, item, &json!({ "choice": 1, "seen": yes }));
        assert_eq!(status, 202, "{over:?}: {body}");
        let (given, told) = case.holds.one();
        assert!(given.says == Says::Deny, "{over:?}: the no goes in");
        let yes: EventId = serde_json::from_value(yes).expect("an id");
        told(Outcome::AlreadyAnswered(yes));
        let earlier = json!({ "kind": "earlier", "event": yes });
        assert_eq!(case.went(item), (earlier, false), "{over:?}");
    }
}

/// The session had the yes before the daemon went. The person takes it back at the next daemon, before that
/// one knows. Whatever is told of the yes and in whatever order, the no is not told as given to nobody.
#[test]
fn a_no_after_a_restart_is_never_told_as_given_to_nobody() {
    for of_the_yes in [Outcome::Gone, Outcome::Withheld, Outcome::NotReached] {
        for decided_first in [false, true] {
            let of = format!("the yes {of_the_yes:?}, decided first: {decided_first}");
            let mut before = case(true, None);
            before.asks_on_stream();
            let item = before.item();
            let yes = before.answers(item, 0);
            let (_, told) = before.holds.one();
            told(Outcome::Reached);
            let store = before.hubbed.hub.into_store().expect("the store");

            let mut after = case(true, Some(store));
            let (_, told_yes) = after.holds.one();
            let (status, body) = after.commands(2, item, &json!({ "choice": 1, "seen": yes }));
            assert_eq!(status, 202, "{of}: {body}");
            let (_, told_no) = after.holds.one();
            told_yes(of_the_yes);
            if decided_first {
                after.decides(PermissionVerdict::Allow);
            }
            told_no(Outcome::Gone);
            // The list says what the page says, also before the log holds the decision.
            let unknown = (kind("unknown"), !decided_first);
            assert_eq!(after.went(item), unknown, "{of}");
            if !decided_first {
                after.decides(PermissionVerdict::Allow);
            }
            after.tick();
            assert_eq!(after.went(item), (kind("unknown"), false), "{of}");
        }
    }
}

/// An answer that was handed over is put back by nobody, as where the writer did not keep what it wrote beside
/// that job. Where two tries of one answer are under way all the same, what the keeper said stands: nothing
/// that is told of the other try later takes it back.
#[test]
fn what_the_keeper_said_of_an_answer_stands() {
    let first = EventId::new(Timestamp::MIN, [40; RANDOM_BYTES]);
    let earlier = json!({ "kind": "earlier", "event": first });
    for (says, went) in [
        (Outcome::Reached, kind("reached")),
        (Outcome::AlreadyAnswered(first), earlier),
    ] {
        for later in [
            Outcome::Gone,
            Outcome::Withheld,
            Outcome::NotReached,
            Outcome::Unknown,
        ] {
            let of = format!("{says:?}, then {later:?}");
            let mut case = case(true, None);
            case.asks_on_stream();
            let item = case.item();
            // A no needs no word of the store.
            let record = case.answers(item, 1);
            let (_, told) = case.holds.one();
            let sends = case.hubbed.hub.sends.clone().expect("the send");
            sends.put_back(&[record]);
            assert_eq!(case.went(item), (kind("on_its_way"), true), "{of}");
            case.tick();
            assert!(case.holds.took().is_empty(), "{of}: it is given once");

            {
                let hub = &case.hubbed.hub;
                let followers = hub.projections();
                let now = Now {
                    inbox: super::super::one_of::<Inbox>(&followers),
                    standing: &hub.standing,
                    node: hub.installation.node,
                };
                let again = gives(now.inbox);
                let blobs = ReadsLater {
                    chosen: again[0].chosen.clone(),
                    reads: false,
                };
                sends.hand(again, &now, &blobs, &hub.diagnostics);
            }
            let (_, told_again) = case.holds.one();
            told(says);
            let said = case.said.taken();
            told_again(later);
            assert_eq!(case.went(item), (went.clone(), false), "{of}: {said}");
            assert_eq!(case.said.taken(), "", "{of}: nothing more is said");
            case.tick();
            assert!(case.holds.took().is_empty(), "{of}: nor given again");
        }
    }
}

/// A yes that the session had before the daemon went is not told as given to nobody by the next daemon,
/// though the call that it let run ended and the part holds it no more, whichever of the two comes first.
#[test]
fn an_answer_of_the_daemon_before_is_never_told_as_given_to_nobody() {
    for (later, decided_first) in [
        (Outcome::Gone, false),
        (Outcome::Gone, true),
        (Outcome::Withheld, true),
        (Outcome::NotReached, true),
    ] {
        let of = format!("{later:?}, decided first: {decided_first}");
        let mut before = case(true, None);
        before.asks_on_stream();
        let item = before.item();
        before.answers(item, 0);
        let (_, told) = before.holds.one();
        told(Outcome::Reached);
        assert_eq!(before.went(item), (kind("reached"), false));
        let store = before.hubbed.hub.into_store().expect("the store");

        let mut after = case(true, Some(store));
        let (_, told) = after.holds.one();
        assert_eq!(after.went(item), (kind("on_its_way"), true), "{of}");
        if decided_first {
            after.decides(PermissionVerdict::Allow);
        }
        told(later);
        if !decided_first {
            after.decides(PermissionVerdict::Allow);
        }
        for ticks in [false, true] {
            if ticks {
                after.tick();
            }
            let silent = (serde_json::Value::Null, false);
            assert_eq!(after.went(item), silent, "{of}, ticks: {ticks}");
        }
        let said = after.said.taken();
        assert!(!said.contains("to nobody"), "{of}: {said}");
        assert_eq!(
            said.contains("does not know"),
            later == Outcome::Gone,
            "{said}"
        );
    }
}

/// The person takes a yes back while it is on its way. Where the yes arrived, the no is told as one that came
/// after it, where it may have, nobody knows, and only where it did not is the no told as given to nobody.
#[test]
fn an_answer_that_came_after_another_says_what_became_of_that_one() {
    for (of_the_yes, of_the_no) in [
        (Some(Outcome::Reached), Outcome::Withheld),
        (Some(Outcome::Reached), Outcome::Gone),
        (Some(Outcome::Unknown), Outcome::Withheld),
        (Some(Outcome::Unknown), Outcome::Gone),
        (None, Outcome::Gone),
        (Some(Outcome::Withheld), Outcome::Gone),
        (Some(Outcome::Withheld), Outcome::Withheld),
    ] {
        let of = format!("the yes {of_the_yes:?}, the no {of_the_no:?}");
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let yes = case.answers(item, 0);
        let (_, told_yes) = case.holds.one();
        case.clock.advance(ms(1_000));
        let (status, body) = case.commands(2, item, &json!({ "choice": 1, "seen": yes }));
        assert_eq!(status, 202, "{of}: {body}");
        let (given, told_no) = case.holds.one();
        assert!(given.says == Says::Deny);
        if let Some(outcome) = of_the_yes {
            told_yes(outcome);
        }
        let went = match of_the_yes {
            Some(Outcome::Reached) => json!({ "kind": "earlier", "event": yes }),
            Some(Outcome::Withheld) => kind("gone"),
            _ => kind("unknown"),
        };
        if of_the_no == Outcome::Gone {
            // The part knows of the end before the log does.
            told_no(of_the_no);
            let listed = went == kind("unknown");
            assert_eq!(case.went(item), (went.clone(), listed), "{of}: not yet");
            case.decides(PermissionVerdict::Allow);
        } else {
            case.decides(PermissionVerdict::Allow);
            assert_eq!(case.lets(given.record), Some(false), "{of}: it ended");
            told_no(of_the_no);
        }
        for ticks in [false, true] {
            if ticks {
                case.tick();
            }
            assert_eq!(
                case.went(item),
                (went.clone(), false),
                "{of}, ticks: {ticks}"
            );
        }
    }
}

/// What the person says last is in force, also where the clock of the machine was set back in between: the
/// no to an item that they had allowed, and the later of two times until which they put it aside.
#[test]
fn what_the_person_says_last_is_in_force_also_where_the_clock_was_set_back() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    case.clock.advance(ms(60_000));
    let back = |case: &Case| {
        let now = case.clock.now().unix_millis();
        let now = Timestamp::from_unix_millis(now - 5_000).expect("a time");
        case.clock.set(now);
    };
    for (n, minutes) in [(81, 60), (82, 30)] {
        let until = case.clock.now().checked_add(ms(minutes * 60_000));
        assert_eq!(case.puts_aside(item, n, until), 202);
        let (_, page) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(page["item"]["aside_until"], json!(until), "the last one");
        back(&case);
    }

    let yes = case.answers(item, 0);
    let (_, told) = case.holds.one();
    told(Outcome::NotReached);
    back(&case);
    let (status, body) = case.commands(2, item, &json!({ "choice": 1, "seen": yes }));
    assert_eq!(status, 202, "{body}");
    let (given, told) = case.holds.one();
    assert!(given.says == Says::Deny, "the no goes in at once");
    told(Outcome::NotReached);
    let (_, page) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
    assert_eq!(
        page["item"]["answer"]["choice"],
        json!(1),
        "they said no last"
    );
    case.tick();
    let (given, _) = case.holds.one();
    assert!(
        given.says == Says::Deny,
        "the yes that they took back stays out"
    );
}

/// Whether the session was given the answer in force is asked as the writer takes the new one: where it
/// arrived while the command waited, the person is told so and nothing is recorded.
#[test]
fn an_answer_that_arrives_while_another_waits_for_the_writer_stands() {
    for arrives in [false, true] {
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let yes = case.answers(item, 0);
        let (_, told) = case.holds.one();
        let queue = turned::Queue::under(&mut case.hubbed);
        let path = format!("/v1/inbox/{item}/answer");
        let no = json!({ "choice": 1, "seen": yes }).to_string();
        let waiting = posts_what(&mut case.hubbed, &path, 2, no.as_bytes());
        let waiting = waiting.expect("the command waits for the writer");
        if arrives {
            told(Outcome::Reached);
        }
        queue.run();
        let answer = case.hubbed.hub.answer_kept(waiting.kept_now());
        let status = if arrives { 422 } else { 202 };
        assert_eq!(answer.status, status, "arrives: {arrives}");
        let answered = of_kind(&case.hubbed, "needs_you.answered").len();
        assert_eq!(answered, if arrives { 1 } else { 2 });
    }
}

/// Two clients change one answer at one moment, and both name the one in force. The second is told that another
/// answer is in force by then, before the hub looked at the first: the item waits on, and nothing says that it
/// does not.
#[test]
fn of_two_answers_that_name_the_same_one_the_second_is_a_conflict() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let yes = case.answers(item, 0);
    let (_, told) = case.holds.one();
    told(Outcome::NotReached);
    let queue = turned::Queue::under(&mut case.hubbed);
    let path = format!("/v1/inbox/{item}/answer");
    let no = json!({ "choice": 1, "seen": yes }).to_string();
    let both = [2, 3].map(|n| {
        let waiting = posts_what(&mut case.hubbed, &path, n, no.as_bytes());
        waiting.expect("the command waits for the writer")
    });
    queue.run();
    let status = both.map(|waiting| case.hubbed.hub.answer_kept(waiting.kept_now()).status);
    assert_eq!(status, [202, 409]);
    assert_eq!(of_kind(&case.hubbed, "needs_you.answered").len(), 2);
}

/// The person takes a yes back while the job that is to hand it over waits for the writer. The job asks the log
/// as it runs, and hands nothing over. The no goes in by itself.
#[test]
fn a_yes_that_the_person_took_back_is_not_handed_over_by_a_job_that_waited() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let queue = turned::Queue::under(&mut case.hubbed);
    let path = format!("/v1/inbox/{item}/answer");
    let yes = posts(&mut case.hubbed, &path, 1).expect("the yes waits for the writer");
    queue.run();
    let kept = yes.kept_now();
    let recorded = of_kind(&case.hubbed, "needs_you.answered").remove(0)["id"].clone();
    // The writer takes the no before the job of the yes, which the hub asks for only now.
    let no = json!({ "choice": 1, "seen": recorded }).to_string();
    let no = posts_what(&mut case.hubbed, &path, 2, no.as_bytes());
    let no = no.expect("the no waits for the writer");
    assert_eq!(case.hubbed.hub.answer_kept(kept).status, 202, "the yes");
    queue.run();
    assert!(case.holds.took().is_empty(), "the yes goes to nobody");
    let kept = no.kept_now();
    assert_eq!(case.hubbed.hub.answer_kept(kept).status, 202, "the no");
    queue.run();
    let (given, _) = case.holds.one();
    assert!(given.says == Says::Deny, "the no alone goes in");
}

/// An answer that arrived is kept for as long as its request waits, however many others come after it, so
/// that it is not given again.
#[test]
fn an_answer_that_arrived_is_not_forgotten_while_its_request_waits() {
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let record = case.answers(item, 0);
    let (_, told) = case.holds.one();
    told(Outcome::Reached);
    let hub = &case.hubbed.hub;
    let arrived = gives(super::super::one_of::<Inbox>(&hub.projections()));
    assert_eq!(arrived.len(), 1, "its request waits");
    let sends = hub.sends.clone().expect("the send");
    let kept = i64::try_from(KEPT).expect("a number");
    for n in 0..kept + 3 {
        let later = case.clock.now().checked_add(ms(1_000 + n.unsigned_abs()));
        let other = no_of(EventId::new(later.expect("a time"), [31; RANDOM_BYTES]));
        let mut all = arrived.clone();
        all.push(other.clone());
        assert_eq!(sends.due(all, true), std::slice::from_ref(&other));
        sends.put_back(&[other.record]);
    }
    case.tick();
    assert!(case.holds.took().is_empty(), "it is given once");
    assert_eq!(sends.look().went(record, [], true), Some(Went::Reached));
}

/// The answer that a standing rule gives on the tick is one that this daemon recorded, so it may be told as
/// given to nobody. One that the daemon does not know as its own is not.
#[test]
fn what_a_rule_answers_is_recorded_by_this_daemon() {
    let (mut hubbed, clock) = hubbed(true, None);
    hubbed.hub.answers_into(Arc::new(Holds::default()));
    hubbed.hub.put_in_force(Arc::new(after_minutes(30)));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
    let turn = of_kind(&hubbed, "turn.started").pop().expect("a turn");
    let (text, _) = recommending(&hubbed, &clock, None, None);
    let mut asked: serde_json::Value = serde_json::from_str(&text).expect("an event reads");
    for id in ["run", "agent", "session", "turn"] {
        asked[id] = turn[id].clone();
    }
    let launched = launch_of(&turn, clock.now());
    let grown = hubbed.hub.grow(vec![launched, asked.to_string()]);
    grown.expect("the log grows");
    clock.advance(ms(31 * 60_000));
    ticks(&mut hubbed);
    let answered = of_kind(&hubbed, "needs_you.answered");
    assert_eq!(answered.len(), 1, "the rule answered: {answered:?}");
    let by_the_rule = serde_json::from_value(answered[0]["id"].clone()).expect("an id");
    let other = EventId::new(Timestamp::MIN, [31; RANDOM_BYTES]);
    let sends = hubbed.hub.sends.clone().expect("the send");
    for (record, went) in [(by_the_rule, Some(Went::Gone)), (other, None)] {
        assert_eq!(sends.due(vec![no_of(record)], false).len(), 1);
        sends.put_back(&[record]);
        assert_eq!(sends.look().went(record, [], false), went);
    }
}

/// The page of one item says of it what the list says, also of one that was put aside before it was answered or
/// after.
#[test]
fn the_page_of_an_item_under_way_says_what_the_list_says() {
    for (before, after) in [(false, false), (true, false), (false, true)] {
        let aside = before || after;
        let mut case = case(true, None);
        case.asks_on_stream();
        let item = case.item();
        let until = case.clock.now().checked_add(ms(3_600_000));
        if before {
            assert_eq!(case.puts_aside(item, 81, until), 202);
        }
        case.clock.advance(ms(1_000));
        case.answers(item, 0);
        let (_, told) = case.holds.one();
        told(Outcome::NotReached);
        if after {
            assert_eq!(case.puts_aside(item, 81, until), 202);
        }
        let (_, page) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
        let (_, list) = get(&mut case.hubbed, "/v1/inbox");
        assert_eq!(list["items"][0], page["item"], "aside: {aside}");
        assert_eq!(page["item"]["blocked"], json!(1), "aside: {aside}");
        assert_eq!(page["item"]["aside_until"].is_null(), !aside);
        case.decides(PermissionVerdict::Allow);
        let (_, page) = get(&mut case.hubbed, &format!("/v1/inbox/{item}"));
        assert_eq!(page["item"]["blocked"], json!(0), "it ended");
        assert!(page["item"]["aside_until"].is_null(), "it ended");
    }
}

/// An answer that may have arrived stays unknown to the API while it is given again, whatever is told of a
/// later time, until something says that the session has it.
#[test]
fn the_api_says_unknown_of_an_answer_until_something_tells_whether_it_arrived() {
    let unknown = || (json!({ "kind": "unknown" }), true);
    let mut case = case(true, None);
    case.asks_on_stream();
    let item = case.item();
    let first = case.answers(item, 0);
    let (_, told) = case.holds.one();
    told(Outcome::Unknown);
    for later in [Outcome::NotReached, Outcome::Withheld] {
        case.tick();
        let (_, told) = case.holds.one();
        assert_eq!(case.went(item), unknown(), "it is on its way again");
        told(later);
        assert_eq!(case.went(item), unknown(), "{later:?}");
    }
    case.tick();
    let (_, told) = case.holds.one();
    told(Outcome::AlreadyAnswered(first));
    assert_eq!(case.went(item), (json!({ "kind": "reached" }), false));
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
/// chosen is not Hive's own word for a yes, which the log gives to nobody (`give.rs`). Where a daemon before
/// recorded such a yes nobody here knows whether that one read a call there and gave it.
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
    let cases = [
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
    ];
    for ((question, first, goes), is_ours) in
        (cases.iter()).flat_map(|of| [true, false].map(|is_ours| (of, is_ours)))
    {
        let goes = *goes;
        let mut case = case(true, None);
        case.asks_on_stream();
        let is_a_yes = *first == "allow";
        let (question, first, last) = (case.body(question), case.body(first), case.body("deny"));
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
        if is_ours {
            let answered: serde_json::Value = serde_json::from_str(&texts[1]).expect("an event");
            let record = serde_json::from_value(answered["id"].clone()).expect("an id");
            (case.hubbed.hub.sends.as_ref().expect("the send")).recorded(record);
        }
        case.hubbed.hub.grow(texts).expect("the log grows");
        let took = case.holds.took();
        let says: Vec<Says> = took.into_iter().map(|(given, _)| given.says).collect();
        let expected: Vec<Says> = goes.map(allows).into_iter().collect();
        assert!(says == expected, "{goes:?}");
        let said = case.said.taken();
        let unsaid = said.contains("did not show the call");
        assert_eq!(unsaid, is_a_yes && goes.is_none(), "{said}");
        assert!(!said.contains("rm -r"), "{said}");
        let of_before = said.contains("does not know whether the one before it gave");
        assert_eq!(of_before, unsaid && !is_ours, "{said}");
        let (waits, ended) = if is_ours {
            (kind("another_call"), kind("gone"))
        } else {
            (kind("unknown"), NOTHING)
        };
        if unsaid {
            assert_eq!(case.went(item), (waits.clone(), true));
        }
        case.tick();
        assert!(case.holds.took().is_empty(), "nor on the tick");
        if unsaid {
            assert_eq!(case.went(item), (waits, true), "after the tick");
            case.decides(PermissionVerdict::Allow);
            assert_eq!(case.went(item), (ended, false), "once its request ended");
        }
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
    let went = sends.look().went(record, [], true);
    assert_eq!(went, Some(Went::NotReached));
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

/// A no to the request of the session, whose event `record` is.
fn no_of(record: EventId) -> Give {
    let body =
        || BodyRef::try_from(format!("{WITHHELD}:{}", "cd".repeat(20))).expect("a reference");
    Give {
        item: NeedsYouId::new(Timestamp::MIN, [30; RANDOM_BYTES]),
        record,
        session: session(),
        call: external(ID),
        tool: external("Bash"),
        verdict: PermissionVerdict::Deny,
        question: body(),
        chosen: body(),
    }
}

/// An answer whose job the writer did not take goes in on the next tick, and one that is no longer to be
/// given is forgotten.
#[test]
fn an_answer_that_was_not_handed_over_waits_for_the_tick() {
    let give = no_of(EventId::new(Timestamp::MIN, [31; RANDOM_BYTES]));
    let sends = Sends::new(Arc::new(Holds::default()));
    sends.recorded(give.record);
    let recorded = [true, false].map(|waits| sends.look().went(give.record, [], waits));
    assert_eq!(recorded, [Some(Went::OnItsWay), None]);
    let all = || vec![give.clone()];
    assert_eq!(sends.due(all(), false), all());
    assert!(sends.due(all(), true).is_empty(), "it is on its way");
    sends.put_back(&[give.record]);
    assert!(sends.due(all(), false).is_empty(), "not before the tick");
    assert_eq!(sends.due(all(), true), all());
    sends.put_back(&[give.record]);
    assert!(sends.due(Vec::new(), true).is_empty());
    assert_eq!(
        sends.look().went(give.record, [], false),
        Some(Went::Gone),
        "it came too late"
    );
    assert_eq!(
        sends.due(all(), false),
        all(),
        "its request waits after all"
    );
}

/// Of the answers of which nothing more is given the daemon keeps the last ones alone, and of those that are
/// to be given every one.
#[test]
fn what_became_of_an_old_answer_is_forgotten() {
    let give = |n: i64| {
        let at = Timestamp::from_unix_millis(n).expect("a time");
        no_of(EventId::new(at, [31; RANDOM_BYTES]))
    };
    let sends = Sends::new(Arc::new(Holds::default()));
    let kept = i64::try_from(KEPT).expect("a number");
    // The first is to be given all the time, and each other one came too late.
    for n in 0..kept + 3 {
        sends.recorded(give(n).record);
        assert_eq!(sends.due(vec![give(0), give(n)], false).len(), 1);
        if n > 0 {
            sends.put_back(&[give(n).record]);
        }
    }
    assert!(sends.due(vec![give(0)], false).is_empty());
    let went = |n: i64| sends.look().went(give(n).record, [], n == 0);
    assert_eq!(went(0), Some(Went::OnItsWay));
    assert_eq!((went(1), went(2), went(3)), (None, None, None));
    assert_eq!(went(4), Some(Went::Gone));
    assert_eq!(went(kept + 2), Some(Went::Gone));
    // Nobody knows any more what became of the second one, so a later answer to its item was not given to
    // nobody for all that is known.
    let last = give(kept + 2).record;
    let after = |other: i64| sends.look().went(last, [give(other).record, last], false);
    assert_eq!(
        (after(4), after(1)),
        (Some(Went::Gone), Some(Went::Unknown))
    );

    // With the setting off nothing asks what is to be given, and what is recorded then is bounded too.
    let sends = Sends::new(Arc::new(Holds::default()));
    for n in 0..kept + 3 {
        sends.recorded(give(n).record);
    }
    for (n, is_ours) in [(2, false), (3, true)] {
        assert_eq!(sends.due(vec![give(n)], false).len(), 1);
        sends.put_back(&[give(n).record]);
        let went = sends.look().went(give(n).record, [], false);
        assert_eq!(went, is_ours.then_some(Went::Gone), "{n}");
    }
}
