//! What an entry of `sanitizer.toml` that allows a text does at the doors of the hub: nothing until the person said
//! yes to it in the inbox (`crate::daemon::inbox::allowed`). The texts are invented.

use std::sync::Arc;

use hive_api::contract::door::{Asked, admit};
use hive_api::contract::inbox::InboxItemView;
use hive_api::contract::views::One;
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock as _, SeededEntropy, SimulatedClock};
use hive_core::event::needs::Answered;
use hive_core::event::secret::{Allowed, FileAllowed};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::handle::PatternName;
use hive_core::id::{PersonId, ProjectId, RANDOM_BYTES, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::{AllowedText, InForce, SanitizerDefinition};
use hive_rules::sanitizer::rules::Guards;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{Blobs as _, Passed, Writer as _};
use hive_testkit::runner::home::Home;
use hive_vault::folder::Files as _;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::asked::{Launched, WITHIN};
use super::testing::{Hubbed, PORT, hub_with};
use super::{Given, Hub};
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::diagnostics::{Diagnostics, Queue};
use crate::daemon::harness::Role;
use crate::daemon::holder::Whose;
use crate::daemon::inbox::allowed::{ASKED_A_DAY, ASKED_MOST};
use crate::daemon::sources::{Process, Seen, Shown};
use crate::daemon::stamp::STAMP;
use crate::daemon::watch::Processes;
use crate::enforce::NoSpawns;
use crate::rules::daemon::Rules;
use crate::rules::making::{Definitions, NoProfiles};
use crate::sanitizer::allowed::{AllowKey, Code, KEY};
use crate::sanitizer::consent::{self, Asking, Spent, Yes};
use crate::sanitizer::guards::HomeGuards;
use crate::sanitizer::tests::guarding;
use crate::vault::files::HomeFiles;

/// A text that the pattern of the test takes for a secret.
const TEXT: &str = "shop_plantedxword";

/// The time at which a case begins, in milliseconds since the epoch.
const T0: i64 = 1_893_484_800_000;

/// A release that the adapter was tested against, with which the session `s1` was launched.
const TESTED: &str = "2.1.346";

/// A hub that launched the session `s1`, whose list holds the rules of the sanitizer.
struct Case {
    hubbed: Hubbed,
    said: Queue,
    clock: Arc<SimulatedClock>,
    /// The hooks and the commands so far.
    n: u8,
}

impl Case {
    /// A hub of `home` over a store that holds `texts`, which raises items where `on` says so. It starts `minutes`
    /// after the first one, and takes the file of the home once it runs.
    fn over(home: &Home, on: bool, texts: Vec<String>, minutes: u8) -> Self {
        Self::started(home, on, (texts, minutes), None)
    }

    /// The same, where `first` is what the file of the home adds at the start: the daemon gives it to the sanitizer before
    /// it makes the hub, which reads the log.
    fn started(home: &Home, on: bool, log: (Vec<String>, u8), first: Option<InForce>) -> Self {
        Self::holding(home, on, log, first, None)
    }

    /// The same, where the store has the body `words`.
    fn holding(
        home: &Home,
        on: bool,
        (texts, minutes): (Vec<String>, u8),
        first: Option<InForce>,
        words: Option<&str>,
    ) -> Self {
        let words = words.map(str::to_owned);
        let (sanitizer, told, clock) = guarding();
        told.stands_in(home.folder());
        sanitizer.ready();
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        let (rules, _) = Rules::start_guarded(
            home.folder(),
            Ok(Definitions::default()),
            Arc::new(NoProfiles),
            false,
            Arc::new(NoSpawns),
            Some(Arc::clone(&guards) as Arc<dyn Guards>),
        )
        .expect("the asker of the test starts");
        let (diagnostics, said) = Diagnostics::new();
        let at = T0 + i64::from(minutes) * 60_000;
        // One clock for both, as in the daemon.
        clock.set(Timestamp::from_unix_millis(at).expect("a time"));
        let clock = Arc::new(clock);
        let moved = Arc::clone(&clock);
        if let Some(first) = first {
            sanitizer.adds(first);
        }
        let mut hubbed = hub_with(7, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = moved;
            parts.diagnostics = diagnostics;
            parts.door.steer = on;
            if let Some(words) = words {
                let words = Passed::through(&Clean, words.into_bytes());
                (parts.store.put(words.expect("it passes"))).expect("the store takes a body");
            }
            parts.store.append(texts).expect("the store takes the log");
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    guard: Some(sanitizer),
                    guards: Some(guards),
                    ..Given::default()
                },
            )
        });
        hubbed.hub.ruled_by(Arc::new(rules), WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", TESTED));
        Self {
            hubbed,
            said,
            clock,
            n: minutes,
        }
    }

    /// The stamp of the next hook, or the id of the next command.
    fn next(&mut self) -> u8 {
        self.n += 1;
        let step = hive_core::time::Duration::from_millis(1_000).expect("a second");
        self.clock.advance(step);
        self.n
    }

    /// Whether a prompt with [`TEXT`] in it is held in the session that Hive launched.
    fn holds(&mut self) -> bool {
        let n = self.next();
        let stamp = format!(
            "{}.{}",
            self.clock.now().unix_millis(),
            format!("{n:02x}").repeat(16)
        );
        let prompt = json!({
            "hook_event_name": "UserPromptSubmit", "session_id": "s1", "prompt_id": format!("p{n}"),
            "cwd": "/srv/shop", "prompt": format!("use {TEXT}"),
        });
        let token = self.hubbed.token.clone();
        let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, TESTED)];
        let body = prompt.to_string().into_bytes();
        let answer = (self.hubbed).ask("POST", "/hooks/claude-code", &token, &headers, &body);
        assert_eq!(answer.status, 200, "{answer:?}");
        String::from_utf8_lossy(&answer.body).contains(r#""block""#)
    }

    /// One tick of the inbox.
    fn ticks(&mut self) {
        if let Some(waiting) = self.hubbed.hub.fall_due() {
            self.hubbed.hub.fell_due(waiting.kept_now());
        }
    }

    /// The person gives `answer` to `item`.
    fn answers(&mut self, item: NeedsYouId, answer: &Value) {
        let n = self.next();
        let command = format!("019af463-8f9b-7000-8000-0000000000{n:02x}");
        let token = self.hubbed.token.clone();
        let path = format!("/v1/inbox/{item}/answer");
        let headers = [("Hive-Command", command.as_str())];
        let body = answer.to_string().into_bytes();
        let answer = self.hubbed.ask("POST", &path, &token, &headers, &body);
        assert_eq!(answer.status, 202, "{answer:?}");
    }

    /// What a client of the home reads of the item of `entry`, as `hive sanitize` does: the status, and whether the
    /// answer in force is a yes.
    fn read(&mut self, entry: &AllowedText) -> (u16, bool) {
        let token = self.hubbed.token.clone();
        let path = format!("/v1/inbox/{}", item_of(entry));
        let answer = self.hubbed.ask("GET", &path, &token, &[], b"");
        let one = serde_json::from_slice::<One<InboxItemView>>(&answer.body);
        let given = one.ok().and_then(|one| one.item.answer);
        let is_yes = given.is_some_and(|given| consent::is_yes(&given.by, given.choice));
        (answer.status, is_yes)
    }

    /// The events of the log of the kind `kind`.
    fn of_kind(&self, kind: &str) -> Vec<Value> {
        (self.hubbed.texts().iter())
            .map(|text| serde_json::from_str::<Value>(text).expect("an event reads"))
            .filter(|event| event["kind"] == kind)
            .collect()
    }

    /// The kinds of the events of the log that are about an entry, in their order.
    fn of_entries(&self) -> Vec<String> {
        let kinds = (self.hubbed.texts().into_iter()).map(|text| {
            let event: Value = serde_json::from_str(&text).expect("an event reads");
            event["kind"].as_str().expect("a kind").to_owned()
        });
        let is_of =
            |kind: &String| kind.starts_with("needs_you.") || kind.starts_with("secret.allow");
        kinds.filter(is_of).collect()
    }

    /// The items raised so far, each by its id.
    fn asked(&self) -> Vec<Value> {
        let raised = self.of_kind("needs_you.raised");
        raised.iter().map(|one| one["data"]["id"].clone()).collect()
    }
}

/// The pattern `shop`, which takes [`TEXT`] for a secret.
fn shop() -> PatternName {
    "shop".parse().expect("a name")
}

/// The entry of the test, by the key of `home`, which is drawn where it has none.
fn entry(home: &Home) -> AllowedText {
    let key = AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
    AllowedText {
        pattern: shop(),
        print: key.print(&shop(), TEXT.as_bytes()),
        at: Timestamp::from_unix_millis(T0 - 60_000).expect("a time"),
        note: "a word of the tests".to_owned(),
        line: 5,
    }
}

/// The yes that `entry` needs where none was spent.
fn first(entry: &AllowedText) -> Yes {
    Yes::now(entry, &Spent::default())
}

/// The yes that `entry` needs once the first one is spent.
fn second(entry: &AllowedText) -> Yes {
    Yes::now(entry, &Spent::from_iter([*first(entry).end().as_bytes()]))
}

/// A case in which the person said yes to `one`, which the file has, and the tick recorded it.
fn with_a_yes(home: &Home, one: &AllowedText) -> Case {
    let mut case = Case::over(home, true, Vec::new(), 0);
    let with = file(std::slice::from_ref(one));
    case.hubbed.hub.define_sanitizer(with);
    case.ticks();
    case.answers(item_of(one), &json!({ "choice": consent::YES }));
    case.ticks();
    assert!(!case.holds());
    case
}

/// The item that asks for it.
fn item_of(entry: &AllowedText) -> NeedsYouId {
    first(entry).item()
}

/// The code of `entry` by the key of `home`.
fn code(home: &Home, entry: &AllowedText) -> Code {
    let key = AllowKey::of(home.folder()).expect("it reads");
    key.expect("a key").code(entry)
}

/// The entry of the test, for another text.
fn of_another_text(home: &Home) -> AllowedText {
    let key = AllowKey::of(home.folder()).expect("it reads");
    AllowedText {
        print: (key.expect("a key")).print(&shop(), b"shop_anotherxword"),
        ..entry(home)
    }
}

/// The words of the first item: its question and its options.
fn words_of(case: Case) -> (String, Vec<String>) {
    let data = case.of_kind("needs_you.raised")[0]["data"].clone();
    let store = case.hubbed.hub.into_store().expect("the store");
    let read = |of: &Value| {
        let of: BodyRef = serde_json::from_value(of.clone()).expect("a body");
        String::from_utf8(store.get(&of).expect("it is there")).expect("words")
    };
    let options = data["options"].as_array().expect("options");
    let options = options.iter().map(|one| read(&one["text"])).collect();
    (read(&data["question"]), options)
}

/// The file with the pattern `shop` and these entries.
fn file(allowed: &[AllowedText]) -> InForce {
    InForce {
        adds: SanitizerDefinition {
            patterns: vec![(shop(), "shop_[a-z]{12}".parse().expect("a form"))],
            allowed: allowed.to_vec(),
            ..SanitizerDefinition::default()
        },
        unread: None,
    }
}

/// An entry with the right key and the right print changes nothing by itself. The person is asked once, by an item that
/// opens with the code of the entry and names the pattern, the time and the note, and never the text. Once the log holds their yes the text passes,
/// and the log says who allowed it, once. So it is after another start of the daemon, which asks nobody again.
#[test]
fn an_entry_lets_a_text_pass_once_the_person_said_yes_to_it() {
    let home = Home::new("allows-once").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    assert!(case.holds());
    assert_eq!(case.read(&one), (404, false), "nobody asked yet");
    case.ticks();
    assert!(case.holds());
    assert_eq!(case.read(&one), (200, false));
    case.ticks();
    let raised = case.of_kind("needs_you.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    let (event, data) = (&raised[0], &raised[0]["data"]);
    assert_eq!(data["id"], json!(item_of(&one)));
    assert_eq!(data["kind"], json!({ "kind": "question" }));
    assert_eq!(data["recommended"], Value::Null, "no rule may take it");
    assert!(
        event["run"].is_null() && event["session"].is_null(),
        "{event}"
    );
    assert_eq!(data["options"].as_array().map(Vec::len), Some(2));
    let said = case.said.taken();
    let words = "what `sanitizer.toml` allows at line 5 has no yes of the person";
    assert_eq!(said.matches(words).count(), 1, "{said}");

    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    assert!(!case.holds(), "the answer is in the log");
    assert_eq!(case.read(&one), (200, true), "a client reads it at once");
    assert_eq!(case.of_kind("secret.allowed").len(), 0);
    let before_the_tick = case.hubbed.texts();
    case.ticks();
    assert!(!case.holds());
    case.ticks();
    let recorded = case.of_kind("secret.allowed");
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0]["id"], json!(first(&one).0));
    assert_eq!(recorded[0]["actor"]["kind"], "person");
    assert_eq!(recorded[0]["data"]["pattern"], "shop");
    assert_eq!(case.said.taken(), "", "nothing waits");

    let texts = case.hubbed.texts();
    let (words, options) = words_of(case);
    assert!(
        words.starts_with(&consent::opening(code(&home, &one))),
        "{words}"
    );
    for part in ["`shop`", &one.at.to_string(), &one.note] {
        assert!(words.contains(part), "{part}: {words}");
    }
    // The option that opens the text is the one that says yes.
    assert_eq!(options, ["I allowed it", "It was not me"]);
    assert_eq!(consent::YES, 0);
    assert!(!words.contains(TEXT) && !words.contains(&one.print.to_string()));

    for (on, texts) in [
        (true, &texts),
        (false, &texts),
        (true, &before_the_tick),
        (false, &before_the_tick),
    ] {
        let mut next = Case::over(&home, on, texts.clone(), 10);
        next.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(&one)));
        next.ticks();
        assert!(!next.holds(), "steer {on}");
        next.ticks();
        for kind in ["needs_you.raised", "secret.allowed"] {
            assert_eq!(next.of_kind(kind).len(), 1, "{kind}, steer {on}");
        }
        assert_eq!(next.said.taken(), "", "steer {on}");
    }
}

/// The event of an answer to `item` that a standing rule gave: the first option.
fn by_a_rule(case: &Case, item: NeedsYouId) -> String {
    let at = case.clock.now();
    let event = Event::new(EventFields {
        id: EventId::new(at, [6; RANDOM_BYTES]),
        at,
        node: case.hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Rule {
            rule: "takes-all".parse().expect("a name"),
            project: None,
        }),
        data: Data::NeedsYouAnswered(Answered::new(item, Some(consent::YES), None)),
    })
    .expect("an event");
    serde_json::to_string(&event).expect("an event is JSON")
}

/// The other option, words of the person and the answer of a rule open nothing, and nobody is asked a second time.
#[test]
fn nothing_but_the_yes_of_a_person_opens_an_entry() {
    let answers = [
        Some(json!({ "choice": 1 })),
        Some(json!({ "text": "yes" })),
        None,
    ];
    for answer in answers {
        let home = Home::new("allows-no").expect("a home");
        let mut case = Case::over(&home, true, Vec::new(), 0);
        let one = entry(&home);
        let item = item_of(&one);
        case.hubbed.hub.define_sanitizer(file(&[one]));
        case.ticks();
        match &answer {
            Some(answer) => case.answers(item, answer),
            None => {
                let given = by_a_rule(&case, item);
                case.hubbed.hub.grow(vec![given]).expect("the log grows");
            }
        }
        case.ticks();
        assert!(case.holds(), "{answer:?}");
        case.ticks();
        assert_eq!(case.asked(), [json!(item)], "{answer:?}");
        assert_eq!(case.of_kind("secret.allowed").len(), 0, "{answer:?}");
        // The answer is no yes, and not one that the log refuses.
        let said = case.said.taken();
        assert!(!said.contains("was not written"), "{answer:?}: {said}");
    }
}

/// A yes belongs to the entry as it reads, at whatever line. One of which a part changed is held and asked about anew, and
/// the one that the person allowed left the file with the change, so that its yes is spent.
#[test]
fn a_changed_entry_waits_for_a_yes_of_its_own() {
    let home = Home::new("allows-changed").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    case.ticks();
    assert!(!case.holds());
    let moved = AllowedText {
        line: 40,
        ..one.clone()
    };
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&moved)));
    assert!(!case.holds());
    let later = Timestamp::from_unix_millis(T0 - 59_999).expect("a time");
    let key = AllowKey::of(home.folder())
        .expect("it reads")
        .expect("a key");
    let others = [
        AllowedText {
            note: "a word of the tests.".to_owned(),
            ..one.clone()
        },
        AllowedText {
            at: later,
            ..one.clone()
        },
        AllowedText {
            print: key.print(&shop(), b"shop_anotherxword"),
            ..one.clone()
        },
        AllowedText {
            pattern: "other".parse().expect("a name"),
            ..one.clone()
        },
    ];
    let mut asked = vec![json!(item_of(&one))];
    for other in others {
        // It is asked about, and answered with no, so that the next one is not behind it.
        case.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(&other)));
        assert!(case.holds(), "{other:?}");
        case.ticks();
        asked.push(json!(item_of(&other)));
        assert_eq!(case.asked(), asked, "{other:?}");
        case.answers(item_of(&other), &json!({ "choice": 1 }));
        case.ticks();
        assert!(case.holds(), "{other:?}");
        case.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(&moved)));
        assert!(case.holds(), "{other:?}");
    }
}

/// While the setting steer is off nobody is asked, and the log says what waits.
#[test]
fn an_entry_waits_while_nobody_can_be_asked() {
    let home = Home::new("allows-off").expect("a home");
    let mut case = Case::over(&home, false, Vec::new(), 0);
    let one = entry(&home);
    let allowed = file(std::slice::from_ref(&one));
    case.hubbed.hub.define_sanitizer(allowed);
    for _ in 0..2 {
        case.ticks();
        assert!(case.holds());
        assert_eq!(case.read(&one), (501, false), "no inbox is served");
    }
    assert_eq!(case.asked(), Vec::<Value>::new());
    let said = case.said.taken();
    assert_eq!(said.matches("at line 5 has no yes").count(), 1, "{said}");
    case.hubbed.hub.steers();
    case.ticks();
    assert_eq!(case.asked().len(), 1);
}

/// The end of a yes is written while the setting is off as well, and the entry that waits beside it is not asked about.
#[test]
fn the_end_of_a_yes_is_written_while_nobody_can_be_asked() {
    let home = Home::new("allows-off-ends").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    case.hubbed.hub.define_sanitizer(with);
    case.ticks();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    case.ticks();
    assert!(!case.holds());
    let mut off = Case::over(&home, false, case.hubbed.texts(), 10);
    let other = AllowedText {
        note: "another note".to_owned(),
        ..one
    };
    let with = file(std::slice::from_ref(&other));
    off.hubbed.hub.define_sanitizer(with);
    off.ticks();
    off.ticks();
    assert!(off.holds());
    assert_eq!(off.of_kind("secret.allowance_ended").len(), 1);
    assert_eq!(off.asked().len(), 1, "about the first entry alone");
}

/// Whoever fills the file, and fills it again, raises no more than a few items beside what else waits.
#[test]
fn a_file_full_of_entries_does_not_fill_the_inbox() {
    let home = Home::new("allows-many").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let many = |of: &str| -> Vec<AllowedText> {
        let made = (0..10).map(|n| AllowedText {
            note: format!("{of} {n}"),
            ..one.clone()
        });
        // Each stands twice in the file.
        made.flat_map(|entry| [entry.clone(), entry]).collect()
    };
    // While nobody can be asked, no question holds another one back.
    let mut off = Case::over(&home, false, Vec::new(), 0);
    off.hubbed.hub.define_sanitizer(file(&many("off")));
    off.ticks();
    let said = off.said.taken();
    assert!(
        said.contains("has no yes") && !said.contains("wait in the inbox"),
        "{said}"
    );
    for of in ["first", "second"] {
        case.hubbed.hub.define_sanitizer(file(&many(of)));
        for _ in 0..3 {
            case.ticks();
        }
        assert_eq!(case.asked().len(), ASKED_MOST, "{of}");
        let said = case.said.taken();
        let words = "4 questions about entries wait in the inbox already";
        // The second file has its entries at the same lines, so there is nothing new to say of it.
        let times = usize::from(of == "first");
        assert_eq!(said.matches(words).count(), times, "{of}: {said}");
    }
    let first = item_of(&many("first")[0]);
    assert_eq!(case.asked()[0], json!(first));
    case.answers(first, &json!({ "choice": 1 }));
    case.ticks();
    let asked = case.asked();
    assert_eq!(asked.len(), ASKED_MOST + 1);
    assert_eq!(asked[ASKED_MOST], json!(item_of(&many("second")[0])));
}

/// The answer to such an item is refused in the shell of a session, as each one is.
#[test]
fn a_session_does_not_answer_for_its_own_entry() {
    let home = Home::new("allows-shell").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    let host = format!("127.0.0.1:{PORT}");
    let asked = hive_api::contract::door::Asked {
        method: "POST",
        path: &format!("/v1/inbox/{}/answer", item_of(&one)),
        headers: &[
            ("Host", &host),
            ("Authorization", &case.hubbed.token),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ],
    };
    let session = SessionId::new(case.clock.now(), [9; RANDOM_BYTES]);
    let refused = (case.hubbed.hub).not_the_persons(&asked, b"", Whose::Session(session, 41));
    let refused = refused.expect("it is not the person's");
    assert!((400..500).contains(&refused.status), "{refused:?}");
    let persons = (case.hubbed.hub).not_the_persons(&asked, b"", Whose::NoSession);
    assert!(persons.is_none(), "{persons:?}");
}

/// Without the key of the home a yes opens nothing, and the log says why. With the key it does, once the file is read
/// again.
#[test]
fn a_yes_opens_nothing_without_the_key_of_the_home() {
    let home = Home::new("allows-key").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let key = home.folder().join(KEY);
    let stood = std::fs::read(&key).expect("the key");
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    std::fs::remove_file(&key).expect("the key goes");
    let _ = case.said.taken();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    case.ticks();
    let said = case.said.taken();
    assert!(case.holds());
    assert!(
        said.contains(KEY) && said.contains("no yes opens it"),
        "{said}"
    );
    assert_eq!(case.of_kind("secret.allowed").len(), 0);
    (HomeFiles.write(&key, &stood)).expect("the key comes back");
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    assert!(!case.holds());
}

/// Whoever writes an entry writes its time, of which the ids of its item and of its yes are made. The first and the last
/// time that there is are asked about and allowed as any other.
#[test]
fn the_time_of_an_entry_can_be_any() {
    for at in [Timestamp::MIN, Timestamp::MAX] {
        let home = Home::new("allows-times").expect("a home");
        let mut one = entry(&home);
        one.at = at;
        let mut case = Case::over(&home, true, Vec::new(), 0);
        case.hubbed.hub.define_sanitizer(file(&[one.clone()]));
        case.ticks();
        assert!(case.holds(), "{at}");
        case.answers(item_of(&one), &json!({"choice": 0}));
        case.ticks();
        assert!(!case.holds(), "{at}");
        assert_eq!(case.of_kind("secret.allowed").len(), 1, "{at}");
        let texts = case.hubbed.texts();
        let mut again = Case::over(&home, true, texts, 5);
        again.hubbed.hub.define_sanitizer(file(&[one]));
        again.ticks();
        assert!(!again.holds(), "{at}");
        assert_eq!(again.asked().len(), 1, "{at}");
        assert_eq!(again.of_kind("secret.allowed").len(), 1, "{at}");
    }
}

/// Two entries that differ in the text alone, of which the file holds the print, ask with other codes: the person tells
/// the one that they made from one that something else wrote with the same note and the same time.
#[test]
fn an_entry_for_another_text_asks_with_another_code() {
    let home = Home::new("allows-codes").expect("a home");
    let one = entry(&home);
    let asked = |entry: &AllowedText| {
        let mut case = Case::over(&home, true, Vec::new(), 0);
        case.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(entry)));
        case.ticks();
        words_of(case).0
    };
    let other = of_another_text(&home);
    let opens = consent::opening(code(&home, &one));
    assert!(asked(&one).starts_with(&opens));
    let words = asked(&other);
    assert!(!words.starts_with(&opens), "{words}");
    assert!(
        words.starts_with(&consent::opening(code(&home, &other))),
        "{words}"
    );
}

/// Without the key nobody can say the code of an entry, so nobody is asked about one, and the log says why.
#[test]
fn nobody_is_asked_without_the_key_of_the_home() {
    let home = Home::new("allows-no-key").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let key = home.folder().join(KEY);
    let stood = std::fs::read(&key).expect("the key");
    std::fs::remove_file(&key).expect("the key goes");
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    case.ticks();
    assert_eq!(case.asked(), Vec::<Value>::new());
    let said = case.said.taken();
    assert_eq!(
        said.matches("nobody is asked about it now").count(),
        1,
        "{said}"
    );
    (HomeFiles.write(&key, &stood)).expect("the key comes back");
    case.ticks();
    assert_eq!(case.asked(), [json!(item_of(&one))]);
}

/// The event that raised the item about `one`, with the question of another entry in the place of its own, as another version
/// of Hive puts it in other words.
fn in_other_words(home: &Home, one: &AllowedText) -> Value {
    let raised = |entry: &AllowedText| {
        let mut case = Case::over(home, true, Vec::new(), 0);
        let with = file(std::slice::from_ref(entry));
        case.hubbed.hub.define_sanitizer(with);
        case.ticks();
        case.of_kind("needs_you.raised")[0].clone()
    };
    let (mut own, other) = (raised(one), raised(&of_another_text(home)));
    own["data"]["question"] = other["data"]["question"].clone();
    own
}

/// The items about `entry`, in their order.
fn items_of(entry: &AllowedText) -> Vec<Value> {
    first(entry)
        .items()
        .take(4)
        .map(|item| json!(item))
        .collect()
}

/// A yes of the person to an item of the entry that asked in other words is no yes to the entry: they did not read the
/// question that it makes. So they are asked in the words of this daemon, by the next item, and once. A no to other words
/// stands.
#[test]
fn an_answer_to_other_words_opens_nothing() {
    let home = Home::new("allows-words").expect("a home");
    let one = entry(&home);
    let items = items_of(&one);
    let event = in_other_words(&home, &one);
    for (choice, asked) in [(None, 2), (Some(consent::YES), 2), (Some(1), 1)] {
        let mut case = Case::over(&home, true, vec![event.to_string()], 10);
        case.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(&one)));
        assert!(case.holds());
        if let Some(choice) = choice {
            case.answers(item_of(&one), &json!({ "choice": choice }));
        }
        assert!(case.holds(), "{choice:?}");
        case.ticks();
        case.ticks();
        assert!(case.holds(), "{choice:?}");
        assert_eq!(case.of_kind("secret.allowed").len(), 0, "{choice:?}");
        assert_eq!(case.asked(), items[..asked], "{choice:?}");
        if asked == 2 {
            let anew = first(&one).items().nth(1).expect("the next item");
            case.answers(anew, &json!({ "choice": consent::YES }));
            assert!(!case.holds(), "{choice:?}");
            case.ticks();
            assert_eq!(case.of_kind("secret.allowed").len(), 1, "{choice:?}");
            assert_eq!(case.asked().len(), 2, "{choice:?}");
        }
    }
}

/// A no is found by each version of Hive, whichever item it was given to: here the version before this one asked again in
/// words of its own, and the person said no to those.
#[test]
fn a_no_is_not_lost_where_the_words_change_again() {
    let home = Home::new("allows-words-no").expect("a home");
    let one = entry(&home);
    let items = items_of(&one);
    let before = in_other_words(&home, &one);
    let mut again = before.clone();
    (again["id"], again["data"]["id"]) = (json!(second(&one).end()), items[1].clone());
    for (choice, asked) in [(consent::YES, 3), (1, 2)] {
        let texts = vec![before.to_string(), again.to_string()];
        let mut case = Case::over(&home, true, texts, 10);
        let anew = first(&one).items().nth(1).expect("the next item");
        case.answers(anew, &json!({ "choice": choice }));
        case.hubbed
            .hub
            .define_sanitizer(file(std::slice::from_ref(&one)));
        case.ticks();
        case.ticks();
        assert!(case.holds(), "{choice}");
        assert_eq!(case.asked(), items[..asked], "{choice}");
    }
}

/// A question that is asked again in other words counts among those of the day, as each other one.
#[test]
fn what_is_asked_again_in_other_words_counts_among_those_of_the_day() {
    let home = Home::new("allows-words-day").expect("a home");
    let one = entry(&home);
    let made = |n: usize| AllowedText {
        note: format!("round {n}"),
        ..one.clone()
    };
    let raised = in_other_words(&home, &one);
    let texts = (0..ASKED_A_DAY - 1).map(|n| {
        let mut event = raised.clone();
        let yes = first(&made(n));
        (event["id"], event["data"]["id"]) = (json!(yes.end()), json!(yes.item()));
        event.to_string()
    });
    let mut case = Case::over(&home, true, texts.collect(), 1);
    for n in 0..ASKED_A_DAY - 1 {
        case.answers(item_of(&made(n)), &json!({ "choice": consent::YES }));
    }
    let two = file(&[made(0), made(1)]);
    case.hubbed.hub.define_sanitizer(two);
    case.ticks();
    case.ticks();
    assert_eq!(case.asked().len(), ASKED_A_DAY, "one of the two");
    let said = case.said.taken();
    assert!(
        said.contains("asked about 12 entries within a day"),
        "{said}"
    );
}

/// A yes to one entry opens no other of the same file, and none that takes its place between the question and the yes.
#[test]
fn a_yes_to_one_entry_opens_no_other() {
    let home = Home::new("allows-two").expect("a home");
    let (one, other) = (entry(&home), of_another_text(&home));
    let both = [one.clone(), other.clone()];
    for then in [&both[..], &both[..1]] {
        let mut case = Case::over(&home, true, Vec::new(), 0);
        case.hubbed.hub.define_sanitizer(file(&both));
        case.ticks();
        case.hubbed.hub.define_sanitizer(file(then));
        case.answers(item_of(&other), &json!({ "choice": consent::YES }));
        assert!(case.holds(), "{then:?}");
        case.ticks();
        assert!(case.holds(), "{then:?}");
        case.answers(item_of(&one), &json!({ "choice": consent::YES }));
        assert!(!case.holds(), "{then:?}");
    }
}

/// Every process runs.
struct AllRun;

impl Processes for AllRun {
    fn process(&self, id: u32) -> Seen {
        Seen::Runs(Process { id, made: 1 })
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// Any live session may have written the entry. So while the process of one is not known, nobody can say that the answer
/// is not its own, and none is taken, as no confirmation of a rule is. The hooks that wait in the spool come first, since
/// one of them can be the start of such a session.
#[test]
fn an_answer_waits_while_the_process_of_a_live_session_is_not_known() {
    let home = Home::new("allows-unheld").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    case.hubbed.hub.watch_with(Arc::new(AllRun));
    let one = entry(&home);
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    let host = format!("127.0.0.1:{PORT}");
    let token = case.hubbed.token.clone();
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let path = format!("/v1/inbox/{}/answer", item_of(&one));
    let asked = Asked {
        method: "POST",
        path: &path,
        headers: &headers,
    };
    let judged = |case: &Case| {
        let refused = case
            .hubbed
            .hub
            .not_the_persons(&asked, b"", Whose::NoSession);
        refused.map(|refused| refused.status)
    };
    assert_eq!(judged(&case), None, "no session lives");
    let n = case.next();
    let stamp = format!(
        "{}.{}",
        case.clock.now().unix_millis(),
        format!("{n:02x}").repeat(16)
    );
    let start = json!({
        "hook_event_name": "SessionStart", "session_id": "s2", "cwd": "/srv/shop", "source": "startup",
    });
    let body = start.to_string().into_bytes();
    let stamped = [(STAMP, stamp.as_str())];
    let took = case
        .hubbed
        .ask("POST", "/hooks/claude-code", &token, &stamped, &body);
    assert_eq!(took.status, 200);
    assert_eq!(judged(&case), Some(422), "s2 may have written the entry");
    // No session asked it, and the person reads of all that are in the way at once.
    let hub = &case.hubbed.hub;
    let refused = hub.not_the_persons(&asked, b"", Whose::NoSession);
    let words = String::from_utf8(refused.expect("refused").body).expect("words");
    assert!(
        words.contains("Any session can have written the entry")
            && words.contains("answer it in the web UI")
            && !words.contains("which asked"),
        "{words}"
    );
    let hub = &case.hubbed.hub;
    let passed = admit(hub.door(), &asked).expect("the door passes it");
    assert!(hub.comes_after_the_spool(&passed));
    // What says so is read of the projections, so the door takes its turn at them, and for no read.
    assert!(hub.door_needs_projections(&asked));
    let reads = Asked {
        method: "GET",
        path: "/v1/inbox",
        ..asked
    };
    assert!(!hub.door_needs_projections(&reads));
}

/// The patterns that the file adds change no word of Hive in the item, and where the note or the name of the pattern would
/// be masked nobody is asked, and the log says which entry it is.
#[test]
fn the_file_does_not_change_the_words_of_the_question() {
    let home = Home::new("allows-hive-words").expect("a home");
    let one = entry(&home);
    let mut turned = file(std::slice::from_ref(&one));
    for (name, form) in [
        ("no-that-was-somebody-else", "I a[a-z ]{9}"),
        ("yes-hold-it-as-before", "It [a-z ]{10}"),
        ("hive-made-this-entry", "A s[a-z ]{9,60}"),
    ] {
        let form = form.parse().expect("a form");
        turned
            .adds
            .patterns
            .push((name.parse().expect("a name"), form));
    }
    let mut case = Case::over(&home, true, Vec::new(), 0);
    case.hubbed.hub.define_sanitizer(turned);
    case.ticks();
    let (question, options) = words_of(case);
    let key = AllowKey::of(home.folder())
        .expect("it reads")
        .expect("a key");
    let asking = Asking::of(one.clone(), &key, &Spent::default());
    assert_eq!(question, consent::question(&asking));
    assert_eq!(options, ["I allowed it", "It was not me"]);

    let noted = AllowedText {
        note: format!("as {TEXT}"),
        ..one.clone()
    };
    let named = AllowedText {
        pattern: TEXT.parse().expect("a name"),
        ..one
    };
    for hidden in [noted, named] {
        let mut case = Case::over(&home, true, Vec::new(), 0);
        case.hubbed.hub.define_sanitizer(file(&[hidden]));
        case.ticks();
        case.ticks();
        assert_eq!(case.asked(), Vec::<Value>::new());
        let said = case.said.taken();
        assert_eq!(
            said.matches("nobody can be asked about the entry at line 5")
                .count(),
            1,
            "{said}"
        );
        assert!(!said.contains(TEXT), "{said}");
    }
}

/// A yes ends with its entry. Once the file has the entry no more, the text is held, and the log says once that the yes is
/// spent. The same entry holds nothing open where it comes back, however soon, and the person is asked anew, by another
/// item that says that it is back. A yes to that one opens it again.
#[test]
fn an_entry_that_comes_back_is_asked_about_anew() {
    for ticks in [0, 2] {
        let home = Home::new("allows-back").expect("a home");
        let mut case = Case::over(&home, true, Vec::new(), 0);
        let one = entry(&home);
        let with = file(std::slice::from_ref(&one));
        case.hubbed.hub.define_sanitizer(with.clone());
        case.ticks();
        case.answers(item_of(&one), &json!({ "choice": consent::YES }));
        case.ticks();
        assert!(!case.holds());
        // Nobody knows what a file has that does not read.
        let unread = InForce {
            unread: Some(3),
            ..file(&[])
        };
        case.hubbed.hub.define_sanitizer(unread);
        case.ticks();
        case.hubbed.hub.define_sanitizer(with.clone());
        assert!(!case.holds());
        assert_eq!(case.of_kind("secret.allowance_ended").len(), 0);

        case.hubbed.hub.define_sanitizer(file(&[]));
        assert!(case.holds(), "the person took it out");
        for _ in 0..ticks {
            case.ticks();
        }
        case.hubbed.hub.define_sanitizer(with.clone());
        assert!(case.holds(), "{ticks}");
        case.ticks();
        case.ticks();
        assert!(case.holds(), "{ticks}");
        let ended = case.of_kind("secret.allowance_ended");
        assert_eq!(ended.len(), 1, "{ended:?}");
        assert_eq!(ended[0]["data"], json!({ "allowed": first(&one).0 }));
        assert!(ended[0]["actor"].is_null(), "{ended:?}");
        let again = second(&one);
        assert_eq!(case.asked(), [json!(item_of(&one)), json!(again.item())]);

        // Another start of the daemon knows it from the log.
        let mut next = Case::over(&home, true, case.hubbed.texts(), 10);
        next.hubbed.hub.define_sanitizer(with);
        next.ticks();
        assert!(next.holds() && next.asked().len() == 2, "{ticks}");
        next.answers(again.item(), &json!({ "choice": consent::YES }));
        assert!(!next.holds(), "{ticks}");
        next.ticks();
        assert_eq!(next.of_kind("secret.allowed").len(), 2);
        assert_eq!(next.of_kind("secret.allowance_ended").len(), 1);
    }
}

/// An entry that left the file while no daemon ran is found at the next start, whether the sanitizer has the file before
/// the hub reads the log, as the daemon does it, or after.
#[test]
fn a_yes_ends_where_its_entry_went_while_no_daemon_ran() {
    let home = Home::new("allows-away").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    case.hubbed.hub.define_sanitizer(with.clone());
    case.ticks();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    // The next daemon finds the answer in the inbox, whether a tick recorded it or not.
    let answered = case.hubbed.texts();
    case.ticks();
    for texts in [answered, case.hubbed.texts()] {
        let mut next = Case::over(&home, true, texts.clone(), 10);
        next.hubbed.hub.define_sanitizer(with.clone());
        assert!(!next.holds(), "before the first tick");
        let mut next = Case::started(&home, true, (texts.clone(), 10), Some(with.clone()));
        assert!(!next.holds(), "it stood there all the time");
        for (before, ticks) in [(false, 1), (true, 1), (true, 0)] {
            let gone = file(&[]);
            let mut away = if before {
                Case::started(&home, true, (texts.clone(), 10), Some(gone))
            } else {
                let mut away = Case::over(&home, true, texts.clone(), 10);
                away.hubbed.hub.define_sanitizer(gone);
                away
            };
            for _ in 0..ticks {
                away.ticks();
            }
            away.hubbed.hub.define_sanitizer(with.clone());
            assert!(away.holds(), "{before} {ticks}");
            away.ticks();
            away.ticks();
            assert!(away.holds(), "{before} {ticks}");
            for kind in ["secret.allowed", "secret.allowance_ended"] {
                assert_eq!(away.of_kind(kind).len(), 1, "{kind}, {before} {ticks}");
            }
            assert_eq!(away.asked().len(), 2, "it is asked about anew");
        }
    }
}

/// The event that records the yes to `entry`, by `data`.
fn recorded(case: &Case, entry: &AllowedText, data: Data) -> String {
    let at = Timestamp::from_unix_millis(T0).expect("a time");
    let event = Event::new(EventFields {
        id: first(entry).0,
        at,
        node: case.hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person {
            person: PersonId::new(at, [8; RANDOM_BYTES]),
        }),
        data,
    });
    serde_json::to_string(&event.expect("an event")).expect("JSON")
}

/// A yes that the log records opens nothing where the inbox has no item about its entry, by whichever kind it is recorded.
/// So the person is asked, and once. The end of it counts by its id: the entry then needs the next yes.
#[test]
fn a_recorded_yes_opens_nothing_without_its_item() {
    let home = Home::new("allows-kinds").expect("a home");
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    let at = Timestamp::from_unix_millis(T0).expect("a time");
    let case = Case::over(&home, true, Vec::new(), 0);
    let of_a_text = Data::SecretAllowed(Allowed {
        pattern: shop(),
        project: None,
        within: None,
    });
    let of_a_file = Data::SecretFileAllowed(FileAllowed {
        project: ProjectId::new(at, [9; RANDOM_BYTES]),
        answered: item_of(&one),
    });
    let node = case.hubbed.hub.installation.node;
    let ended = consent::ended(first(&one), at, node).expect("an event");
    let ended = serde_json::to_string(&ended).expect("JSON");
    for data in [of_a_text, of_a_file] {
        let given = recorded(&case, &one, data);
        for (texts, item) in [
            (vec![given.clone()], first(&one).item()),
            (vec![given, ended.clone()], second(&one).item()),
        ] {
            let mut next = Case::started(&home, true, (texts, 10), Some(with.clone()));
            assert!(next.holds());
            next.ticks();
            next.ticks();
            assert!(next.holds());
            assert_eq!(next.asked(), [json!(item)]);
            let said = next.said.taken();
            assert!(
                said.contains("at line 5 has no yes of the person"),
                "{said}"
            );
            next.answers(item, &json!({ "choice": consent::YES }));
            assert!(!next.holds());
        }
    }
}

/// A yes that the log records opens nothing where its item asked in other words. The person is asked again, by the next
/// item, and is told that they said yes to the same entry where the words of then open with its code, as those of another
/// version of Hive do. What they are told is part of the question, so their yes holds over a start of the daemon.
#[test]
fn a_recorded_yes_to_other_words_is_asked_for_again() {
    const TOLD: &str = "You said yes to this same entry before.";
    let home = Home::new("allows-anew").expect("a home");
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    let opens = consent::opening(code(&home, &one));
    let of_another = consent::opening(code(&home, &of_another_text(&home)));
    let same = format!("{opens} In the words of then.");
    let another = format!("{of_another} In the words of then.");
    for (words, is_there, is_answered, is_told) in [
        (&same, true, true, true),
        // The person gave no answer.
        (&same, true, false, false),
        // The store has the words no more.
        (&same, false, true, false),
        (&another, true, true, false),
        (&format!("Hive says: {opens}"), true, true, false),
    ] {
        // What the log of then has: the item, the yes to it, and the record of the yes.
        let then = with_a_yes(&home, &one);
        let mut texts = Vec::new();
        for text in then.hubbed.texts() {
            let mut event: Value = serde_json::from_str(&text).expect("an event reads");
            match event["kind"].as_str() {
                Some("needs_you.raised") => event["data"]["question"] = json!(refers(words)),
                Some("needs_you.answered" | "secret.allowed") if !is_answered => continue,
                _ => {}
            }
            texts.push(event.to_string());
        }
        let log = (texts, 10);
        let body = is_there.then_some(words.as_str());
        let mut next = Case::holding(&home, true, log.clone(), Some(with.clone()), body);
        assert!(next.holds(), "{words}");
        // Nothing is asked where the setting is off, and the log of the daemon says it.
        let mut off = Case::holding(&home, false, log, Some(with.clone()), body);
        off.ticks();
        assert!(off.holds() && off.asked().len() == 1, "{words}");
        let said = off.said.taken();
        assert!(
            said.contains("at line 5 has no yes of the person"),
            "{said}"
        );
        next.ticks();
        next.ticks();
        assert!(next.holds(), "{words}");
        assert_eq!(next.asked(), items_of(&one)[..2], "{words}");
        let anew = first(&one).items().nth(1).expect("the next item");
        next.answers(anew, &json!({ "choice": consent::YES }));
        assert!(!next.holds(), "{words}");
        next.ticks();
        assert_eq!(next.of_kind("secret.allowed").len(), 1, "it is recorded");
        let texts = next.hubbed.texts();
        let asked = question_of(next, 1);
        assert!(asked.starts_with(&opens), "{asked}");
        assert_eq!(asked.contains(TOLD), is_told, "{words}: {asked}");
        let mut later = Case::started(&home, true, (texts, 20), Some(with.clone()));
        assert!(!later.holds(), "{words}");
        assert!(later.hubbed.hub.fall_due().is_none(), "the log has the yes");
        assert_eq!(later.asked().len(), 2, "{words}");
    }
}

/// The reference by which a store has `words`.
fn refers(words: &str) -> String {
    let digest = Sha256::digest(words);
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{digest}")
}

/// The question of the item that was raised as the `nth`, from 0 on.
fn question_of(case: Case, nth: usize) -> String {
    let question = case.of_kind("needs_you.raised")[nth]["data"]["question"].clone();
    let store = case.hubbed.hub.into_store().expect("the store");
    let of: BodyRef = serde_json::from_value(question).expect("a body");
    String::from_utf8(store.get(&of).expect("it is there")).expect("words")
}

/// The yes to an entry that came back holds over another start of the daemon, also where no tick recorded it: the file has
/// the entry at the start, so it did not come into it then.
#[test]
fn a_second_yes_holds_over_a_start_before_its_tick() {
    for recorded in [true, false] {
        let home = Home::new("allows-second").expect("a home");
        let one = entry(&home);
        let with = file(std::slice::from_ref(&one));
        let mut case = with_a_yes(&home, &one);
        case.hubbed.hub.define_sanitizer(file(&[]));
        case.ticks();
        case.hubbed.hub.define_sanitizer(with.clone());
        case.ticks();
        case.answers(second(&one).item(), &json!({ "choice": consent::YES }));
        assert!(!case.holds());
        if recorded {
            case.ticks();
        }
        let texts = (case.hubbed.texts(), 30);
        let mut next = Case::started(&home, true, texts, Some(with));
        assert!(!next.holds(), "recorded {recorded}");
        next.ticks();
        next.ticks();
        assert!(!next.holds(), "recorded {recorded}");
        assert_eq!(next.asked().len(), 2, "recorded {recorded}");
        assert_eq!(next.of_kind("secret.allowed").len(), 2);
        assert_eq!(next.of_kind("secret.allowance_ended").len(), 1);
    }
}

/// An end that this build cannot read in full, as one of a later version, ends the yes all the same
/// (`hive_core::event::secret::AllowanceEnded`).
#[test]
fn an_end_of_a_later_version_ends_the_yes() {
    let home = Home::new("allows-later").expect("a home");
    let one = entry(&home);
    let mut case = with_a_yes(&home, &one);
    case.hubbed.hub.define_sanitizer(file(&[]));
    case.ticks();
    let mut later = 0;
    let texts = (case.hubbed.texts().into_iter()).map(|text| {
        let mut event: Value = serde_json::from_str(&text).expect("an event reads");
        if event["kind"] != "secret.allowance_ended" {
            return text;
        }
        later += 1;
        event["version"] = json!(2);
        event["data"] = json!({ "of": "words of a later version" });
        event.to_string()
    });
    let texts: Vec<String> = texts.collect();
    assert_eq!(later, 1);
    let with = file(std::slice::from_ref(&one));
    let mut next = Case::started(&home, true, (texts, 10), Some(with));
    assert!(next.holds());
    next.ticks();
    assert_eq!(
        next.asked(),
        [json!(item_of(&one)), json!(second(&one).item())]
    );
}

/// A yes that a later version recorded, and that this build cannot read in full, holds by the answer in the inbox, and its
/// event stays in the log as it came.
#[test]
fn a_yes_of_a_later_version_stays_as_it_came() {
    let home = Home::new("allows-later-yes").expect("a home");
    let one = entry(&home);
    let case = with_a_yes(&home, &one);
    let mut came = Vec::new();
    let texts = (case.hubbed.texts().into_iter()).map(|text| {
        let mut event: Value = serde_json::from_str(&text).expect("an event reads");
        if event["kind"] != "secret.allowed" {
            return text;
        }
        event["version"] = json!(2);
        event["data"]["why"] = json!("a word of a later version");
        came.push(event.clone());
        event.to_string()
    });
    let texts: Vec<String> = texts.collect();
    assert_eq!(came.len(), 1);
    let with = file(std::slice::from_ref(&one));
    let mut next = Case::started(&home, true, (texts, 10), Some(with));
    assert!(!next.holds());
    next.ticks();
    next.ticks();
    assert!(!next.holds() && next.asked().len() == 1);
    assert_eq!(next.of_kind("secret.allowed"), came);
}

/// The daemon writes the end of a yes as soon as it finds the entry gone, and does not leave it to the next tick. So one
/// that stops within that minute does not forget it.
#[test]
fn the_end_of_a_yes_is_written_once_the_file_is_taken() {
    let home = Home::new("allows-at-once").expect("a home");
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    let mut case = with_a_yes(&home, &one);
    assert!(case.hubbed.hub.end_yeses().is_none(), "none ended");
    case.hubbed.hub.define_sanitizer(file(&[]));
    let waiting = case.hubbed.hub.end_yeses().expect("one ended");
    case.hubbed.hub.fell_due(waiting.kept_now());
    assert_eq!(case.of_kind("secret.allowance_ended").len(), 1);
    assert!(case.hubbed.hub.end_yeses().is_none(), "it is written");
    let texts = (case.hubbed.texts(), 10);
    let mut next = Case::started(&home, true, texts, Some(with));
    assert!(next.holds());
}

/// A yes that ends and an entry that comes back within one tick stand in the log in the order in which they came, and once.
#[test]
fn the_log_has_a_yes_and_its_end_in_their_order() {
    let home = Home::new("allows-order").expect("a home");
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    let mut case = Case::over(&home, true, Vec::new(), 0);
    case.hubbed.hub.define_sanitizer(with.clone());
    case.ticks();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    for _ in 0..2 {
        case.hubbed.hub.define_sanitizer(file(&[]));
        case.hubbed.hub.define_sanitizer(with.clone());
        assert!(case.holds());
    }
    case.ticks();
    case.ticks();
    assert_eq!(
        case.of_entries(),
        [
            "needs_you.raised",
            "needs_you.answered",
            "secret.allowed",
            "secret.allowance_ended",
            "needs_you.raised"
        ]
    );
}

/// Once the log has the yes, and once it has its end, a tick has nothing to write. And what the hub does right after it
/// took the file is to write ends alone: about an entry that is new, the next tick asks.
#[test]
fn a_tick_with_nothing_new_hands_over_no_job() {
    let home = Home::new("allows-quiet").expect("a home");
    let mut case = with_a_yes(&home, &entry(&home));
    assert!(case.hubbed.hub.fall_due().is_none(), "after the yes");
    case.hubbed.hub.define_sanitizer(file(&[]));
    case.ticks();
    assert!(case.hubbed.hub.fall_due().is_none(), "after its end");
    let new = of_another_text(&home);
    case.hubbed.hub.define_sanitizer(file(&[new]));
    assert!(case.hubbed.hub.end_yeses().is_none(), "no yes ended");
    assert!(case.hubbed.hub.fall_due().is_some(), "the tick asks");
}

/// The key is read at each tick: once it is gone nothing passes any more in a daemon that runs, and the log says it once.
/// Once it is back the text passes again, and nobody is asked anew.
#[test]
fn a_key_that_goes_closes_what_was_allowed() {
    let home = Home::new("allows-key-goes").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    case.hubbed
        .hub
        .define_sanitizer(file(std::slice::from_ref(&one)));
    case.ticks();
    case.answers(item_of(&one), &json!({ "choice": consent::YES }));
    case.ticks();
    assert!(!case.holds());
    let key = home.folder().join(KEY);
    let stood = std::fs::read(&key).expect("the key");
    std::fs::remove_file(&key).expect("the key goes");
    let _ = case.said.taken();
    case.ticks();
    case.ticks();
    assert!(case.holds());
    assert_eq!(
        case.said
            .taken()
            .matches("is looked for all the same")
            .count(),
        1
    );
    (HomeFiles.write(&key, &stood)).expect("the key comes back");
    case.ticks();
    assert!(!case.holds());
    assert_eq!(case.asked().len(), 1);
}

/// Each answer makes room for the next question, but no more than a few are raised within a day, and the log says so. The
/// next day the person is asked again.
#[test]
fn a_file_that_changes_without_end_asks_a_few_times_a_day() {
    let home = Home::new("allows-flood").expect("a home");
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let one = entry(&home);
    let made = |n: usize| AllowedText {
        note: format!("round {n}"),
        ..one.clone()
    };
    for n in 0..ASKED_A_DAY + 4 {
        case.hubbed.hub.define_sanitizer(file(&[made(n)]));
        case.ticks();
        assert_eq!(case.asked().len(), (n + 1).min(ASKED_A_DAY));
        if n < ASKED_A_DAY {
            case.answers(item_of(&made(n)), &json!({ "choice": 1 }));
        }
    }
    let said = case.said.taken();
    assert!(
        said.contains("asked about 12 entries within a day"),
        "{said}"
    );
    let hours = |hours: u64| hive_core::time::Duration::from_millis(hours * 3_600_000);
    case.clock.advance(hours(23).expect("a time"));
    case.ticks();
    assert_eq!(case.asked().len(), ASKED_A_DAY);
    case.clock.advance(hours(1).expect("a time"));
    case.ticks();
    assert_eq!(case.asked().len(), ASKED_A_DAY + 1);
}

/// Entries about which nobody can be asked take no place of one that the person made.
#[test]
fn entries_that_nobody_is_asked_about_keep_no_other_out() {
    let home = Home::new("allows-hidden").expect("a home");
    let own = entry(&home);
    let hidden = (10..).take(ASKED_MOST + 1).map(|line| AllowedText {
        note: format!("{line} as {TEXT}"),
        line,
        ..own.clone()
    });
    let all: Vec<AllowedText> = hidden.chain([own.clone()]).collect();
    let mut case = Case::over(&home, true, Vec::new(), 0);
    case.hubbed.hub.define_sanitizer(file(&all));
    case.ticks();
    case.ticks();
    assert_eq!(case.asked(), [json!(item_of(&own))]);
    let said = case.said.taken();
    let words = "nobody can be asked about the entry at lines 10, 11, 12, 13, 14, since";
    assert!(said.contains(words), "{said}");
}

/// While the sanitizer is closed no words pass, so no item is raised, also where the tick has the end of a yes to write.
/// Once it is open the person is asked, in whole words.
#[test]
fn nobody_is_asked_while_the_sanitizer_is_closed() {
    use crate::sanitizer::tests::{HANDLE, VALUE};
    let home = Home::new("allows-closed").expect("a home");
    let one = entry(&home);
    let gone = of_another_text(&home);
    let mut case = Case::over(&home, true, Vec::new(), 0);
    let (sanitizer, told, _) = guarding();
    told.stands_in(home.folder());
    sanitizer.ready();
    let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
    case.hubbed.hub.guarded_by(sanitizer.clone(), guards);
    let define = |case: &mut Case, entry: &AllowedText| {
        let with = file(std::slice::from_ref(entry));
        case.hubbed.hub.define_sanitizer(with);
    };
    define(&mut case, &gone);
    case.ticks();
    case.answers(item_of(&gone), &json!({ "choice": consent::YES }));
    case.ticks();
    assert_eq!(case.of_kind("secret.allowed").len(), 1);
    let turns = |closed: Option<&'static str>| {
        told.closes(closed);
        told.guards(&[(HANDLE, VALUE)]);
        sanitizer.ready();
        assert_eq!(sanitizer.closed().is_some(), closed.is_some());
    };
    turns(Some("the store says no"));
    define(&mut case, &one);
    case.ticks();
    case.ticks();
    assert_eq!(case.of_kind("secret.allowance_ended").len(), 1);
    assert_eq!(case.asked(), [json!(item_of(&gone))]);
    let said = case.said.taken();
    assert!(!said.contains("nobody can be asked"), "{said}");
    turns(None);
    case.ticks();
    assert_eq!(case.asked(), [json!(item_of(&gone)), json!(item_of(&one))]);
    let key = AllowKey::of(home.folder())
        .expect("it reads")
        .expect("a key");
    let asking = Asking::of(one, &key, &Spent::default());
    let (of, answer) = (
        &case.of_kind("needs_you.raised")[1]["data"]["question"],
        None,
    );
    let of: BodyRef = serde_json::from_value(of.clone()).expect("a body");
    assert_eq!(asking.says(&of, answer), consent::Says::Waits);
}

/// The questions that a run asks take no place of an entry.
#[test]
fn the_questions_of_runs_keep_no_entry_out() {
    let home = Home::new("allows-runs").expect("a home");
    let one = entry(&home);
    let with = file(std::slice::from_ref(&one));
    let mut before = Case::over(&home, true, Vec::new(), 0);
    before.hubbed.hub.define_sanitizer(with.clone());
    before.ticks();
    let raised = before.of_kind("needs_you.raised")[0].clone();
    let other = |id: &Value, n: usize| {
        let id = id.as_str().expect("an id");
        json!(format!("{}{n:04x}", &id[..id.len() - 4]))
    };
    let texts = (1..=ASKED_A_DAY).map(|n| {
        let mut event = raised.clone();
        event["id"] = other(&raised["id"], n);
        event["data"]["id"] = other(&raised["data"]["id"], n);
        event["run"] = other(&raised["id"], 100 + n);
        event.to_string()
    });
    let mut case = Case::over(&home, true, texts.collect(), 10);
    case.hubbed.hub.define_sanitizer(with);
    case.ticks();
    let asked = case.asked();
    assert_eq!(asked.len(), ASKED_A_DAY + 1);
    assert_eq!(asked[ASKED_A_DAY], json!(item_of(&one)));
}
