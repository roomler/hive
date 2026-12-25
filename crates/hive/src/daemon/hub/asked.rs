//! The job of a hook and the rules (the module doc of the hub, The rules): the kit's fake harness
//! posts its hooks to a hub with a list in force, and the answer that it reads, the events of the
//! log and what the adapter was told are held.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_adapter::{
    Adapter, Control, Cx, Declaration, HarnessVersion, Input, ObserveError, Observed, Tested, Tree,
};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::event::rule::{Asked, By, Done};
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{ExternalId, RANDOM_BYTES};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_rules::contract::{
    Action, Answer as RuleAnswer, Answered, Ask, Can, Point, Rule, Runner, SanitizerRules, Subject,
    Unreachable, Verdict,
};
use hive_rules::guard::{self, GuardSettings, answers};
use hive_rules::list::Ordered;
use hive_rules::list::asker::ASK_MOST;
use hive_rules::list::defined::{Act, Definition, When};
use hive_testkit::fake::adapter::{NativeAdapter, kit_harness};
use hive_testkit::fake::dialect::Moment;
use hive_testkit::fake::native::{HARNESS, LINE, Line, Reply};
use hive_testkit::fake::script::{Step, ToolEnd, Usage};
use hive_testkit::runner::home::Home;
use serde_json::value::RawValue;

use super::testing::{Cutting, FULL, Hubbed, NOT_COMMITTED, PORT, hub_with};
use super::{Answer, Request, Served};
use crate::cli::hook::{
    ANSWER_WAIT, Around, Delivered, HARNESS_VERSION, WAITED_ANSWER_WAIT, deliver,
};
use crate::daemon::ruled::{Launches, Since};
use crate::daemon::spool::Note;
use crate::daemon::stamp::{STAMP, Stamp};
use crate::rules::daemon::Rules;
use crate::rules::fallback::CLOSED_WAIT;
use crate::rules::ids::RuleEntropy;
use crate::rules::making::{Definitions, NoProfiles};
use crate::rules::table::{self, Table};

/// The bound of an ask in the tests: long enough for a cold thread of the asker on a loaded
/// machine. No rule of the tests hangs.
pub(crate) const WITHIN: Duration = Duration::from_secs(30);

/// The reason of the rule `no-bash`.
pub(crate) const WHY: &str = "no command runs in the test";

/// The context that the rule `tells-readers` adds.
pub(crate) const ADDED: &str = "the page says more";

/// The time of the start of a session of the tests, in milliseconds since the epoch.
const T0: i64 = 1_893_484_800_000;

/// The input of a hook of the fake harness: `step`, `ms` after the start of the session, in the
/// turn `turn`.
pub(crate) fn hook(ms: i64, turn: Option<u64>, moment: Moment, step: Step) -> Vec<u8> {
    Line {
        fake: LINE,
        harness: HARNESS.to_owned(),
        version: Some("1.0".to_owned()),
        session: "asked".to_owned(),
        parent: None,
        model: "claude-opus-4-1".to_owned(),
        workspace: "/work/app".to_owned(),
        at_ms: T0 + ms,
        count: u64::try_from(ms).expect("a count"),
        turn,
        moment,
        step,
    }
    .text()
    .into_bytes()
}

/// The hook before the call of the tool `tool`, which asks whether it may run.
pub(crate) fn before_call(ms: i64, tool: &str) -> Vec<u8> {
    hook(
        ms,
        Some(1),
        Moment::Before,
        Step::Tool {
            id: format!("call-{ms}"),
            name: tool.to_owned(),
            input: "git push --force".to_owned(),
            takes_ms: 10,
            ends: ToolEnd::Result {
                text: "done".to_owned(),
            },
        },
    )
}

/// The rules of a home of their own that refuse the call of the tool `Bash`, under the name
/// `no-bash`.
pub(crate) fn no_bash(home: &Home) -> Arc<Rules> {
    let deny = Act::Deny {
        reason: WHY.to_owned(),
    };
    one_rule(home, "no-bash", Point::ToolAboutToRun, Some("Bash"), deny)
}

/// The rules of a home of their own that hold the one rule `name` at `at`, of the tool `tool` or of
/// all that passes, which does `act` and fails open.
pub(crate) fn one_rule(
    home: &Home,
    name: &str,
    at: Point,
    tool: Option<&str>,
    act: Act,
) -> Arc<Rules> {
    ruled(
        home,
        Definitions {
            rules: vec![definition(name, at, tool, act)],
            ..Definitions::default()
        },
    )
}

/// The rules of [`no_bash`], and one that adds [`ADDED`] to the call of the tool `Read`.
pub(crate) fn no_bash_and_context_to_read(home: &Home) -> Arc<Rules> {
    let at = Point::ToolAboutToRun;
    let deny = Act::Deny {
        reason: WHY.to_owned(),
    };
    let add = Act::AddContext {
        text: ADDED.to_owned(),
    };
    ruled(
        home,
        Definitions {
            rules: vec![
                definition("no-bash", at, Some("Bash"), deny),
                definition("tells-readers", at, Some("Read"), add),
            ],
            ..Definitions::default()
        },
    )
}

/// The rule `name` at `at`, of the tool `tool` or of all that passes, which does `act` and fails
/// open.
fn definition(name: &str, at: Point, tool: Option<&str>, act: Act) -> Definition {
    Definition {
        name: name.parse().expect("a name of a rule"),
        at: vec![at],
        when: When {
            tool: tool.into_iter().map(str::to_owned).collect(),
            ..When::default()
        },
        act,
        unreachable: Unreachable::Open,
        reports: false,
    }
}

/// The rules of `definitions`, in force and published in `home`.
fn ruled(home: &Home, definitions: Definitions) -> Arc<Rules> {
    let (rules, said) = Rules::start(home.folder(), Ok(definitions), Arc::new(NoProfiles), false)
        .expect("the asker of the test starts");
    assert_eq!(said, Vec::<String>::new());
    Arc::new(rules)
}

/// A home that launched one session of Claude Code: its id, and the version of its harness.
pub(crate) struct Launched {
    session: String,
    version: &'static str,
    tree: Option<Tree>,
}

impl Launched {
    /// The launches of a home that launched `session` with `version`, and nothing else.
    pub(crate) fn with(session: &str, version: &'static str) -> Arc<dyn Launches> {
        Arc::new(Self {
            session: session.to_owned(),
            version,
            tree: None,
        })
    }

    /// As [`Launched::with`], of a session that stands in `tree`.
    pub(crate) fn within(session: &str, version: &'static str, tree: Tree) -> Arc<dyn Launches> {
        Arc::new(Self {
            session: session.to_owned(),
            version,
            tree: Some(tree),
        })
    }
}

impl Launches for Launched {
    fn version(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        (harness == "claude-code" && session == self.session)
            .then(|| HarnessVersion::from_reported(self.version).expect("a version"))
    }

    fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        self.version(harness, session).and(self.tree)
    }
}

/// A rule that adds [`ADDED`] to the end of a turn, and moves a clock as it is asked.
pub(crate) struct Moves {
    name: RuleName,
    clock: Option<(Arc<SimulatedClock>, hive_core::time::Duration)>,
}

impl Moves {
    /// The list of this rule alone, which moves the clock of `clock` by its time where it has one.
    pub(crate) fn list(clock: Option<(Arc<SimulatedClock>, hive_core::time::Duration)>) -> Ordered {
        let moves = Self {
            name: "moves".parse().expect("a name of a rule"),
            clock,
        };
        Ordered::of(
            SanitizerRules::of_this_build(),
            Vec::new(),
            vec![Arc::new(moves)],
        )
        .expect("the list is made")
    }
}

impl Rule for Moves {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &[Point::AgentSaysDone]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        if let Some((clock, by)) = &self.clock {
            clock.advance(*by);
        }
        Some(Verdict::Act(Action::AddContext {
            text: ADDED.to_owned(),
        }))
    }
}

/// A hub that reads the fake harness through `adapter`, and asks `rules`.
fn hub(adapter: Arc<dyn Adapter>, rules: Option<Arc<Rules>>) -> Hubbed {
    let mut hubbed = hub_with(7, move |mut parts, _| {
        parts.adapters = vec![adapter];
        super::Hub::new(parts)
    });
    if let Some(rules) = rules {
        hubbed.hub.ruled_by(rules, WITHIN);
    }
    hubbed
}

/// A hub that reads the fake harness, and asks `rules`.
fn native(rules: Option<Arc<Rules>>) -> Hubbed {
    hub(Arc::new(NativeAdapter::observing(kit_harness())), rules)
}

/// The stamp of the `n`-th hook of a test.
fn stamp(n: u8) -> Stamp {
    Stamp {
        at: Timestamp::from_unix_millis(T0 + i64::from(n) * 1_000).expect("a time"),
        seed: [n; 16],
    }
}

impl Hubbed {
    /// Posts the hook `body` with the stamp of `n`, and gives what the harness reads of the answer.
    fn posted(&mut self, n: u8, body: &[u8]) -> Reply {
        let token = self.token.clone();
        let stamp = stamp(n).text();
        let path = format!("/hooks/{HARNESS}");
        let answer = self.ask("POST", &path, &token, &[(STAMP, &stamp)], body);
        assert_eq!(answer.status, 200, "{answer:?}");
        // A hook that asks nothing is answered with nothing, which goes on.
        if answer.body.is_empty() {
            return Reply::GoOn;
        }
        serde_json::from_slice(&answer.body).unwrap_or_else(|why| panic!("{why}: {answer:?}"))
    }

    /// Hands the hook `body` of the spool with the stamp of `n` and the note `note` to the hub, as
    /// the drain hands it, and gives whether what its job kept holds a decision.
    fn spooled(&mut self, n: u8, note: &Note, body: &[u8]) -> bool {
        self.spooled_of(HARNESS, n, note, body)
    }

    /// Hands a hook of the harness `harness` over as [`Hubbed::spooled`] does.
    fn spooled_of(&mut self, harness: &str, n: u8, note: &Note, body: &[u8]) -> bool {
        let host = format!("127.0.0.1:{PORT}");
        let (token, stamp) = (self.token.clone(), stamp(n).text());
        let served = self.hub.serve_spooled(
            &Request {
                method: "POST",
                path: &format!("/hooks/{harness}"),
                query: "",
                headers: &[("Host", &host), ("Authorization", &token), (STAMP, &stamp)],
                body,
            },
            note,
            None,
            None,
        );
        let Served::Waits(waiting) = served else {
            panic!("a hook of the spool is a job of the hub");
        };
        let kept = waiting.kept_now();
        let decides = kept.ruled().expect("the hook is kept").decides;
        assert_eq!(self.hub.answer_kept(kept).status, 200);
        decides
    }

    /// The events of the log, in its order.
    pub(crate) fn events(&self) -> Vec<Event> {
        self.texts()
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a text of the log is JSON");
                match ReadEvent::from_text(raw) {
                    Ok(ReadEvent::Read(event)) => *event,
                    other => panic!("an event of the log reads: {other:?}"),
                }
            })
            .collect()
    }
}

/// The decisions among `events`, each with its event.
fn decisions(events: &[Event]) -> Vec<(&Event, &hive_core::event::rule::Decided)> {
    events
        .iter()
        .filter_map(|event| match &event.data {
            Data::RuleDecided(decided) => Some((event, decided)),
            _ => None,
        })
        .collect()
}

/// A call that a rule refuses is answered as refused in the form of the harness, with the reason
/// of the rule. The decision follows the call in the log, in its session and its turn, names the
/// call, and has the first id that the stamp of the hook gives a decision.
#[test]
fn a_call_that_a_rule_refuses_is_answered_as_refused_and_its_decision_follows_it() {
    let home = Home::new("asked-refused").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    assert_eq!(
        hub.posted(1, &before_call(1_000, "Bash")),
        Reply::Refused {
            why: WHY.to_owned()
        }
    );
    let events = hub.events();
    let [(event, decided)] = decisions(&events)[..] else {
        panic!("one decision: {events:?}");
    };
    let called = events
        .iter()
        .position(|event| matches!(event.data, Data::ToolCalled(_)))
        .expect("the call is in the log");
    let at = events
        .iter()
        .position(|other| other.id == event.id)
        .expect("the decision is in the log");
    assert!(called < at, "the decision after its call: {events:?}");
    let call = &events[called];
    assert_eq!(
        (event.run, event.agent, event.session, event.turn),
        (call.run, call.agent, call.session, call.turn),
        "where the call is"
    );
    assert!(event.session.is_some() && event.turn.is_some(), "{event:?}");
    assert_eq!(decided.rule.as_str(), "no-bash");
    assert_eq!((decided.asked, decided.done), (Asked::Deny, Done::Applied));
    let named = decided.call.as_ref().expect("the call is named");
    assert_eq!(
        (named.harness_id.clone(), named.tool.clone()),
        (
            Some(ExternalId::from_reported("call-1000").expect("an id")),
            ExternalId::from_reported("Bash").expect("a tool")
        )
    );
    let mut bytes = [0; RANDOM_BYTES];
    bytes.copy_from_slice(
        &hive_core::clock::Entropy::draw(&RuleEntropy::of(stamp(1).seed)).expect("a seed draws"),
    );
    assert_eq!(event.id, EventId::new(stamp(1).at, bytes));
}

/// Asking changes nothing of what the log holds of the harness: the events of a call that a rule
/// refused, of one that no rule matched and of one in a hub without a list are the same, their ids
/// among them. A call that no rule matches goes on and writes no decision.
#[test]
fn the_events_of_a_call_are_the_same_whether_a_rule_matched_it_or_not() {
    let home = Home::new("asked-same").expect("a home of the test");
    let quiet = Home::new("asked-quiet").expect("a home of the test");
    let mut without = native(None);
    let mut refused = native(Some(no_bash(&home)));
    let mut unmatched = native(Some(ruled(&quiet, Definitions::default())));
    let call = before_call(1_000, "Bash");
    assert_eq!(without.posted(1, &call), Reply::GoOn);
    assert!(matches!(refused.posted(1, &call), Reply::Refused { .. }));
    assert_eq!(unmatched.posted(1, &call), Reply::GoOn);
    let texts = without.texts();
    assert!(!texts.is_empty(), "the call is in the log");
    assert_eq!(unmatched.texts(), texts, "a list where no rule matches");
    let of_the_harness: Vec<String> = refused
        .texts()
        .into_iter()
        .filter(|text| !text.contains("rule.decided"))
        .collect();
    assert_eq!(of_the_harness, texts, "beside the decision");
    assert_eq!(refused.texts().len(), texts.len() + 1);
    // A call of another tool in the list that refuses goes on.
    assert_eq!(refused.posted(2, &before_call(2_000, "Read")), Reply::GoOn);
    assert_eq!(decisions(&refused.events()).len(), 1);
}

/// An input that the hub took before is answered as at its first take, also where another list is
/// in force by then, and its decision stands in the log once. Where the hub does not know the
/// answer any more, as after a restart, the list of now answers, and the log holds nothing new.
#[test]
fn an_input_taken_again_is_answered_as_it_was_and_its_decision_is_kept_once() {
    let home = Home::new("asked-again").expect("a home of the test");
    let quiet = Home::new("asked-again-quiet").expect("a home of the test");
    let (refusing, silent) = (no_bash(&home), ruled(&quiet, Definitions::default()));
    let mut hub = native(Some(Arc::clone(&refusing)));
    let refused = Reply::Refused {
        why: WHY.to_owned(),
    };
    let call = before_call(1_000, "Bash");
    assert_eq!(hub.posted(1, &call), refused);
    let texts = hub.texts();
    assert_eq!(hub.posted(1, &call), refused);
    hub.hub.ruled_by(Arc::clone(&silent), WITHIN);
    assert_eq!(hub.posted(1, &call), refused, "the list of then");
    assert_eq!(hub.texts(), texts, "no later take writes anything");
    let other = before_call(2_000, "Bash");
    assert_eq!(hub.posted(2, &other), Reply::GoOn);
    let texts = hub.texts();
    hub.hub.ruled_by(refusing, WITHIN);
    assert_eq!(hub.posted(2, &other), Reply::GoOn, "the list of then");
    hub.hub.ruled = Arc::default();
    assert_eq!(hub.posted(2, &other), refused, "after a restart");
    assert_eq!(hub.texts(), texts, "no later take writes anything");
}

/// The input of a hook of Claude Code before the call `call` of the tool `Bash`, which runs
/// `command`.
fn of_claude_code(call: &str, command: &str) -> Vec<u8> {
    serde_json::json!({
        "hook_event_name": "PreToolUse",
        "session_id": "asked",
        "prompt_id": "p1",
        "tool_name": "Bash",
        "tool_use_id": call,
        "tool_input": { "command": command },
    })
    .to_string()
    .into_bytes()
}

/// Of the two hooks of one firing of a launched session (`twins.rs`), the one of setup states no
/// version and the one of the launch does. Whichever comes first, both get the one answer, the
/// refusal, the log holds the call once and the decision once, naming the call, and an input that
/// comes again is answered as before.
#[test]
fn two_hooks_of_one_firing_write_one_decision_and_both_get_its_answer() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    for states in [[false, true], [true, false], [true, true]] {
        let home = Home::new("asked-twins").expect("a home of the test");
        let adapter = Arc::new(ClaudeCode::observing());
        let mut hub = hub(adapter, Some(no_bash(&home)));
        hub.hub.launched_by(Launched::with("asked", tested));
        let token = hub.token.clone();
        let input = of_claude_code("toolu_1", "just test");
        let mut refused = |n: u8, states: bool| {
            let stamp = stamp(n).text();
            let mut headers = vec![(STAMP, stamp.as_str())];
            if states {
                headers.push((HARNESS_VERSION, tested));
            }
            let path = "/hooks/claude-code";
            let answer = hub.ask("POST", path, &token, &headers, &input);
            assert_eq!(answer.status, 200, "{answer:?}");
            String::from_utf8_lossy(&answer.body).contains(WHY)
        };
        for (n, states) in [(1, states[0]), (2, states[1])] {
            assert!(refused(n, states), "the hook {n}, which states: {states}");
            assert!(refused(n, states), "the hook {n} again");
        }
        let events = hub.events();
        let calls = events
            .iter()
            .filter(|event| matches!(event.data, Data::ToolCalled(_)))
            .count();
        assert_eq!(calls, 1, "{states:?}: {events:?}");
        let [(event, decided)] = decisions(&events)[..] else {
            panic!("one decision, {states:?}: {events:?}");
        };
        assert_eq!((decided.asked, decided.done), (Asked::Deny, Done::Applied));
        assert!(decided.call.is_some(), "the call is named: {decided:?}");
        assert!(event.session.is_some(), "the session is named: {event:?}");
    }
}

/// What a rule of a test does where a call is about to run.
pub(crate) enum Does {
    /// It never matches.
    Nothing,
    /// It says of which tool it is asked, and does not match.
    Says(std::sync::mpsc::Sender<ExternalId>),
    Panics,
    Refuses,
    /// It moves the clock by the time, and refuses.
    Moves(Arc<SimulatedClock>, Duration),
    /// It waits until the test ends, half of [`WITHIN`] at the most, and refuses.
    Waits(Mutex<std::sync::mpsc::Receiver<()>>),
}

/// A rule at the points of a call, and at the ends of a turn and of a sub-agent.
struct Toy {
    name: RuleName,
    unreachable: Unreachable,
    does: Does,
}

impl Rule for Toy {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &[
            Point::ToolAboutToRun,
            Point::ToolResultBack,
            Point::AgentSaysDone,
            Point::WorkerStopped,
        ]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        self.unreachable
    }
    fn answered(&self) -> Answered {
        Answered::Home
    }
    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        match &self.does {
            Does::Nothing => return None,
            Does::Says(asked) => {
                if let Subject::ToolCall { tool, .. } = &ask.subject {
                    let _ = asked.send(tool.clone());
                }
                return None;
            }
            Does::Panics => panic!("the rule {} panics on purpose", self.name),
            Does::Refuses => {}
            Does::Moves(clock, by) => {
                let by = u64::try_from(by.as_millis()).expect("a time");
                clock.advance(hive_core::time::Duration::from_millis(by).expect("a duration"));
            }
            Does::Waits(until) => {
                let until = until.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = until.recv_timeout(WITHIN / 2);
            }
        }
        Some(Verdict::Act(Action::Deny {
            reason: WHY.to_owned(),
        }))
    }
}

/// Where the list does not answer, a rule that fails closed refuses the call and leaves its
/// decision in the log as unreached. Where none does, the call goes on and the log holds no
/// decision. The hub says either once a minute.
#[test]
fn a_call_that_the_list_does_not_answer_is_decided_as_its_rules_declare() {
    for closes in [true, false] {
        let home = Home::new("asked-unreached").expect("a home of the test");
        let first = if closes {
            Unreachable::Closed
        } else {
            Unreachable::Open
        };
        let mut hub = native(Some(first_and(&home, first, Does::Panics)));
        let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
        hub.hub.diagnostics = diagnostics;
        for n in [1, 2] {
            let reply = hub.posted(n, &before_call(i64::from(n) * 1_000, "Bash"));
            assert_eq!(
                matches!(&reply, Reply::Refused { why } if why.contains("first")),
                closes,
                "{reply:?}"
            );
        }
        let events = hub.events();
        let decided: Vec<_> = decisions(&events)
            .iter()
            .map(|(_, decided)| {
                (
                    decided.rule.as_str().to_owned(),
                    decided.asked,
                    decided.done,
                )
            })
            .collect();
        let expected = ("first".to_owned(), Asked::Deny, Done::Unreached);
        assert_eq!(decided, vec![expected; if closes { 2 } else { 0 }]);
        let said = said.taken();
        let lines: Vec<&str> = said.lines().collect();
        let [line] = lines.as_slice() else {
            panic!("one line in a minute: {lines:?}");
        };
        assert!(line.contains("the rule second panicked"), "{line}");
        assert_eq!(line.contains("the rule first, which fails closed"), closes);
    }
}

/// A list whose first rule fails closed or open, and whose second does `does` at a call.
pub(crate) fn first_and(home: &Home, first: Unreachable, does: Does) -> Arc<Rules> {
    let rules = ruled(home, Definitions::default());
    let toy = |name: &str, unreachable, does| -> Arc<dyn Rule> {
        Arc::new(Toy {
            name: name.parse().expect("a name of a rule"),
            unreachable,
            does,
        })
    };
    let list = Ordered::of(
        SanitizerRules::of_this_build(),
        Vec::new(),
        vec![
            toy("first", first, Does::Nothing),
            toy("second", Unreachable::Open, does),
        ],
    )
    .expect("the list is made");
    rules.asker().replace(list);
    rules
}

/// The bound of the queue, the ask, the commit and the wait together, as the socket gives it.
const MOST: Duration = crate::daemon::listen::Bounds::DAEMON.ruled;

impl Hubbed {
    /// Serves the hook `body` with the stamp of `n`, whose request came `ago` before now by the
    /// clock of the hub, within `most` in all.
    fn posted_ago(&mut self, n: u8, ago: Duration, most: Duration, body: &[u8]) -> Answer {
        self.posted_ago_of(HARNESS, &[], (n, ago, most), body)
    }

    /// Posts a hook of `harness` as [`Hubbed::posted_ago`] does, with the headers `more`.
    fn posted_ago_of(
        &mut self,
        harness: &str,
        more: &[(&str, &str)],
        (n, ago, most): (u8, Duration, Duration),
        body: &[u8],
    ) -> Answer {
        let host = format!("127.0.0.1:{PORT}");
        let (token, stamp) = (self.token.clone(), stamp(n).text());
        let now = self.hub.clock.now().unix_millis();
        let ago = i64::try_from(ago.as_millis()).expect("a time");
        let since = Since {
            at: Timestamp::from_unix_millis(now - ago).expect("a time"),
            most,
        };
        let mut headers = vec![
            ("Host", host.as_str()),
            ("Authorization", &token),
            (STAMP, &stamp),
        ];
        headers.extend_from_slice(more);
        let served = self.hub.serve_since(
            &Request {
                method: "POST",
                path: &format!("/hooks/{harness}"),
                query: "",
                headers: &headers,
                body,
            },
            since,
            None,
        );
        let Served::Waits(waiting) = served else {
            panic!("a hook is a job of the hub");
        };
        self.hub.answer_kept(waiting.kept_now())
    }

    /// The decisions of the log: the rule of each, and what was done.
    fn decided(&self) -> Vec<(String, Done)> {
        decisions(&self.events())
            .iter()
            .map(|(_, decided)| (decided.rule.as_str().to_owned(), decided.done))
            .collect()
    }
}

/// Where the queue took the time of an answer at a point that no rule closes, no rule is asked: the
/// answer is the one that goes on, which is not recorded. The hub says so and names no rule that
/// held it up.
#[test]
fn an_ask_whose_time_the_queue_took_goes_on_where_no_rule_closes_its_point() {
    let last = ANSWER_WAIT * 2 / 3 - Duration::from_millis(1);
    for ago in [MOST, last] {
        let home = Home::new("asked-queued").expect("a home of the test");
        let mut hub = native(Some(first_and(&home, Unreachable::Open, Does::Panics)));
        let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
        hub.hub.diagnostics = diagnostics;
        let answer = hub.posted_ago(1, ago, MOST, &before_call(1_000, "Bash"));
        assert_eq!(answer.status, 200, "{ago:?}: {answer:?}");
        let body = String::from_utf8_lossy(&answer.body).into_owned();
        assert!(!body.contains("could not ask"), "{body}");
        assert_eq!(hub.decided(), [], "{ago:?}");
        let said = said.taken();
        assert!(
            said.contains("the list of rules gave no answer in time"),
            "{said}"
        );
        assert!(!said.contains("panicked"), "no rule is asked: {said}");
    }
}

/// Where nothing is left of the time of an answer, the list is not even asked with no time to
/// wait: the first tool of which the rule hears is the one of the call after it.
#[test]
fn a_call_with_no_time_left_does_not_reach_the_rules() {
    let home = Home::new("asked-nothing-left").expect("a home of the test");
    let (says, asked) = std::sync::mpsc::channel();
    let mut hub = native(Some(first_and(&home, Unreachable::Open, Does::Says(says))));
    for (n, ago, most, tool) in [(1, MOST, MOST, "Bash"), (2, Duration::ZERO, WITHIN, "Read")] {
        let answer = hub.posted_ago(n, ago, most, &before_call(i64::from(n) * 1_000, tool));
        assert_eq!(answer.status, 200, "{tool}: {answer:?}");
    }
    let first = asked.recv_timeout(WITHIN).expect("the second is asked");
    assert_eq!(first.as_str(), "Read");
}

/// At a point that a rule closes, the shim waits longer and then refuses, so the rules are still
/// asked while it waits, less the last third: a call that the queue held up past the wait at an
/// open point reaches them. How fast the rule answers is a matter of the machine, so the test
/// holds that it is asked, and not what comes of it.
#[test]
fn a_call_that_the_queue_held_up_at_a_closed_point_is_still_asked() {
    let last = CLOSED_WAIT * 2 / 3 - Duration::from_millis(1);
    for ago in [MOST, ANSWER_WAIT, last] {
        let home = Home::new("asked-longer").expect("a home of the test");
        let (says, asked) = std::sync::mpsc::channel();
        let mut hub = native(Some(first_and(
            &home,
            Unreachable::Closed,
            Does::Says(says),
        )));
        let answer = hub.posted_ago(1, ago, MOST, &before_call(1_000, "Bash"));
        assert_eq!(answer.status, 200, "{ago:?}: {answer:?}");
        asked.recv_timeout(WITHIN).expect("the rule is asked");
    }
}

/// The hub asks for longer only where the harness takes a refusal. Claude Code takes none of the
/// result of a call: its shim waits there no longer for a rule that fails closed, so what comes
/// after that wait is not asked.
#[test]
fn a_point_where_the_harness_takes_no_refusal_is_due_as_an_open_one() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let call = of_claude_code("toolu_1", "just test");
    let result = String::from_utf8(call.clone())
        .expect("an input of text")
        .replace("PreToolUse", "PostToolUse")
        .into_bytes();
    for (input, ago, status) in [
        (&call, ANSWER_WAIT, 200),
        (&result, Duration::ZERO, 200),
        (&result, ANSWER_WAIT, 503),
    ] {
        let home = Home::new("asked-takes").expect("a home of the test");
        let rules = first_and(&home, Unreachable::Closed, Does::Nothing);
        let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(rules));
        hub.hub.launched_by(Launched::with("asked", tested));
        let states = [(HARNESS_VERSION, tested)];
        let answer = hub.posted_ago_of("claude-code", &states, (1, ago, MOST), input);
        assert_eq!(answer.status, status, "{ago:?}: {answer:?}");
    }
}

/// What a daemon whose list gives no answer says at a point that a rule closes, and what the shim
/// says there with no daemon, by one table: a call is refused each time, and the end of a turn or
/// of a sub-agent once. The end that comes after a refused one is let go, and the log and the daemon
/// say so.
#[test]
fn the_daemon_and_the_shim_refuse_an_end_that_no_rule_answered_once() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let call = r#","tool_name":"Bash","tool_input":{},"tool_use_id":"toolu_1""#;
    let worker = r#","agent_id":"a1","agent_type":"Explore""#;
    for (name, more, before, refuses) in [
        ("PreToolUse", call, false, true),
        ("PreToolUse", call, true, true),
        ("Stop", "", false, true),
        ("Stop", "", true, false),
        ("SubagentStop", worker, false, true),
        ("SubagentStop", worker, true, false),
    ] {
        let case = format!("{name}, refused before: {before}");
        let input = format!(
            r#"{{"hook_event_name":"{name}","session_id":"asked","cwd":"/work/shop","prompt_id":"p1"{more},"stop_hook_active":{before}}}"#
        );
        let home = Home::new("asked-end").expect("a home of the test");
        let rules = first_and(&home, Unreachable::Closed, Does::Panics);
        let table = Table::of(&rules.asker().in_force(), &Definitions::default());
        table::publish(home.folder(), &table).expect("the table is written");
        let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(rules));
        hub.hub.launched_by(Launched::with("asked", tested));
        let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
        hub.hub.diagnostics = diagnostics;
        let (token, first) = (hub.token.clone(), stamp(1).text());
        let headers = [(STAMP, first.as_str()), (HARNESS_VERSION, tested)];
        let answer = hub.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &headers,
            input.as_bytes(),
        );
        assert_eq!(answer.status, 200, "{case}: {answer:?}");
        let done = if refuses {
            Done::Unreached
        } else {
            Done::Unable
        };
        assert_eq!(hub.decided(), [("first".to_owned(), done)], "{case}");
        let said = said.taken();
        assert_eq!(
            said.contains("the end is let go"),
            !refuses,
            "{case}: {said}"
        );

        let mut by_the_shim = Vec::new();
        let around = Around {
            stamp: Some(stamp(2)),
            stated: HarnessVersion::from_reported(tested).ok(),
            // The process of the tests is older than a hook can be.
            made: None,
            ..Around::here("claude-code", &[])
        };
        let delivered = deliver(
            "claude-code",
            home.folder(),
            &mut input.as_bytes(),
            &mut by_the_shim,
            &around,
        );
        assert!(matches!(delivered, Delivered::Spooled(_)), "{delivered:?}");

        // An input that comes too late for the list is left to its shim, and counted as what the
        // shim does.
        let rules = first_and(&home, Unreachable::Closed, Does::Nothing);
        let mut late = self::hub(Arc::new(ClaudeCode::observing()), Some(rules));
        late.hub.launched_by(Launched::with("asked", tested));
        let count = late.hub.count_in(home.folder());
        let states = [(HARNESS_VERSION, tested)];
        let of = (3, WAITED_ANSWER_WAIT, MOST);
        let left = late.posted_ago_of("claude-code", &states, of, input.as_bytes());
        assert_eq!(left.status, 503, "{case}: {left:?}");
        late.hub.write_late().expect("a home").run();
        assert!(!count.waits());
        let days = crate::daemon::ruled::late::read(home.folder()).expect("the count reads");
        let asks: Vec<_> = days.values().flat_map(|points| points.values()).collect();
        let [asks] = asks[..] else {
            panic!("{case}: one point: {days:?}");
        };
        let counted = if refuses { (0, 1) } else { (1, 0) };
        assert_eq!((asks.passed, asks.refused), counted, "{case}");
        assert_eq!(
            String::from_utf8_lossy(&answer.body),
            String::from_utf8_lossy(&by_the_shim),
            "{case}"
        );
        assert_eq!(!by_the_shim.is_empty(), refuses, "{case}");
    }
}

/// A session whose rule hangs ends its turn at the second try: the daemon says of the first end that
/// it was refused, and within the same minute that the second is let go, and says neither again.
#[test]
fn the_second_of_two_ends_is_said_to_be_let_go_though_the_first_was_said_to_be_refused() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let home = Home::new("asked-two-ends").expect("a home of the test");
    let rules = first_and(&home, Unreachable::Closed, Does::Panics);
    let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(rules));
    hub.hub.launched_by(Launched::with("asked", tested));
    let count = hub.hub.count_in(home.folder());
    let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
    hub.hub.diagnostics = diagnostics;
    let token = hub.token.clone();
    let ends = [(1, false), (2, true), (3, false), (4, true)];
    let lines = ends.map(|(n, before)| {
        let input = format!(
            r#"{{"hook_event_name":"Stop","session_id":"asked","cwd":"/work/shop","prompt_id":"p{n}","stop_hook_active":{before}}}"#
        );
        let stamp = stamp(n).text();
        let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
        let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, input.as_bytes());
        assert_eq!((answer.status, answer.body.is_empty()), (200, before));
        let said = said.taken();
        let refused = said.contains("which fails closed, refused the point");
        (refused, said.contains("since an end was refused before"))
    });
    let nothing = (false, false);
    assert_eq!(lines, [(true, false), (false, true), nothing, nothing]);
    assert!(count.waits());
    hub.hub.write_late().expect("a home").run();
    let days = crate::daemon::ruled::late::read(home.folder()).expect("the count reads");
    let asks: Vec<_> = days.values().flat_map(|points| points.values()).collect();
    assert!(
        matches!(asks[..], [asks] if (asks.passed, asks.refused) == (2, 2)),
        "{days:?}"
    );
}

/// A rule closes its own point alone, where it fails closed and the harness takes a refusal.
#[test]
fn a_rule_closes_a_point_where_the_harness_takes_a_refusal() {
    let any = Can::new(true, true, true, true);
    let none = Can::new(false, true, true, true);
    let (call, prompt) = (Point::ToolAboutToRun, Point::PromptSubmitted);
    for (first, point, can, closed) in [
        (Unreachable::Closed, call, any, true),
        (Unreachable::Closed, call, none, false),
        (Unreachable::Closed, prompt, any, false),
        (Unreachable::Open, call, any, false),
    ] {
        let home = Home::new("asked-closes").expect("a home of the test");
        let rules = first_and(&home, first, Does::Nothing);
        let is = crate::daemon::ruled::closes(rules.asker(), point, can);
        assert_eq!(is, closed, "{first:?} at {point:?} with {can:?}");
    }
}

/// Where too little is left for the commit and the way back, and where the shim gave up while the
/// list was asked, nothing is answered but `503`, and the log holds the call and no decision.
#[test]
fn an_ask_that_comes_too_late_for_the_shim_is_answered_with_nothing_and_decides_nothing() {
    let (open, closed) = (Unreachable::Open, Unreachable::Closed);
    for (first, in_the_ask) in [(open, false), (open, true), (closed, false), (closed, true)] {
        let wait = if first == closed {
            CLOSED_WAIT
        } else {
            ANSWER_WAIT
        };
        let home = Home::new("asked-late").expect("a home of the test");
        let mut hub = native(None);
        let clock = Arc::new(SimulatedClock::new(hub.hub.clock.now()));
        hub.hub.clock = Arc::clone(&clock) as Arc<dyn hive_core::clock::Clock>;
        let does = if in_the_ask {
            Does::Moves(clock, wait)
        } else {
            Does::Refuses
        };
        hub.hub.ruled_by(first_and(&home, first, does), WITHIN);
        let ago = if in_the_ask {
            Duration::ZERO
        } else {
            wait * 2 / 3 + Duration::from_millis(1)
        };
        let answer = hub.posted_ago(1, ago, WITHIN, &before_call(1_000, "Bash"));
        assert_eq!(answer.status, 503, "{answer:?}");
        let events = hub.events();
        let called = |event: &&Event| matches!(event.data, Data::ToolCalled(_));
        assert_eq!(events.iter().filter(called).count(), 1, "{events:?}");
        assert_eq!(decisions(&events), [], "nothing is decided");
    }
}

/// The ask gets what the queue left of the time of the answer, and no more: a rule that answers
/// long after it is not waited for.
#[test]
fn an_ask_waits_for_no_longer_than_what_is_left() {
    let home = Home::new("asked-cut").expect("a home of the test");
    let (held, holds) = std::sync::mpsc::channel::<()>();
    let slow = Does::Waits(Mutex::new(holds));
    let mut hub = native(Some(first_and(&home, Unreachable::Open, slow)));
    let answer = hub.posted_ago(
        1,
        Duration::ZERO,
        Duration::from_millis(5),
        &before_call(1_000, "Bash"),
    );
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(hub.decided(), [], "the call goes on");
    drop(held);
}

/// The daemon waits for the answer of the list within the bound of an ask at a point of
/// milliseconds: a hub that no test gave another bound has that one.
#[test]
fn a_hub_waits_for_the_list_within_the_bound_of_an_ask() {
    assert_eq!(native(None).hub.asks_within, ASK_MOST);
}

/// Two inputs under one id of a call are one to the log, and one to the rules only where both say
/// the same of the call: where the second names another tool or another input, it is asked by
/// itself, and what the rules decide of it is written.
#[test]
fn a_second_input_of_one_call_that_says_something_else_is_asked_by_itself() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let second = of_claude_code("toolu_1", "just test");
    let of_read = String::from_utf8(second.clone())
        .expect("an input of text")
        .replace(r#""tool_name":"Bash""#, r#""tool_name":"Read""#);
    let of_another = of_claude_code("toolu_1", "just lint");
    for (case, first, expected) in [
        ("the same", second.clone(), 1),
        ("another tool", of_read.into_bytes(), 1),
        ("another input", of_another, 2),
    ] {
        let home = Home::new("asked-differs").expect("a home of the test");
        let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(no_bash(&home)));
        hub.hub.launched_by(Launched::with("asked", tested));
        let token = hub.token.clone();
        let mut refused = |n: u8, input: &[u8]| {
            let stamp = stamp(n).text();
            let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
            let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, input);
            assert_eq!(answer.status, 200, "{case}: {answer:?}");
            String::from_utf8_lossy(&answer.body).contains(WHY)
        };
        assert_eq!(
            refused(1, &first),
            case != "another tool",
            "{case}: the first"
        );
        assert!(refused(2, &second), "{case}: the second");
        assert_eq!(hub.decided().len(), expected, "{case}");
        let events = hub.events();
        let called = |event: &&Event| matches!(event.data, Data::ToolCalled(_));
        assert_eq!(
            events.iter().filter(called).count(),
            1,
            "{case}: {events:?}"
        );
    }
}

/// The second hook of one firing, which alone was asked, is answered as before where it comes
/// again under another list. The record of its take holds the position of its decision, so that a
/// store put back to before the decision knows the take no more.
#[test]
fn the_answer_to_a_second_hook_is_kept_with_the_position_of_its_decision() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let home = Home::new("asked-second").expect("a home of the test");
    let quiet = Home::new("asked-second-quiet").expect("a home of the test");
    let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(no_bash(&home)));
    let token = hub.token.clone();
    let input = of_claude_code("toolu_1", "just test");
    let refused = |hub: &mut Hubbed, n: u8| {
        let stamp = stamp(n).text();
        let headers = [(STAMP, stamp.as_str())];
        let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, &input);
        assert_eq!(answer.status, 200, "{answer:?}");
        String::from_utf8_lossy(&answer.body).contains(WHY)
    };
    assert!(!refused(&mut hub, 1), "no launch of the session is known");
    hub.hub.launched_by(Launched::with("asked", tested));
    assert!(refused(&mut hub, 2), "the second is asked");
    let at_of = |hub: &Hubbed, n: u8| {
        super::lock(&hub.hub.taken)
            .at_of(&stamp(n))
            .expect("the take has a position")
            .change()
    };
    assert!(at_of(&hub, 1) < at_of(&hub, 2), "the decision comes after");
    let silent = ruled(&quiet, Definitions::default());
    hub.hub.ruled_by(silent, WITHIN);
    assert!(refused(&mut hub, 2), "the list of then");
    assert_eq!(hub.decided().len(), 1);
}

/// The answer to an input whose group did not commit is forgotten with its decision: no harness
/// heard it. Where the input comes again too late to be asked, and then in time, the list of then
/// answers it.
#[test]
fn the_answer_to_an_input_that_was_not_kept_is_forgotten() {
    let home = Home::new("asked-cut-off").expect("a home of the test");
    let quiet = Home::new("asked-cut-off-quiet").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    hub.hub
        .hand_over(|store| {
            let keeper = Cutting {
                store: Arc::new(Mutex::new(store)),
                cut: Arc::new(core::sync::atomic::AtomicU8::new(NOT_COMMITTED)),
            };
            Ok((keeper, ()))
        })
        .expect("the keeper of the test takes the store");
    let call = before_call(1_000, "Bash");
    let now = Duration::ZERO;
    assert_ne!(hub.posted_ago(1, now, WITHIN, &call).status, 200, "the cut");
    assert_eq!(hub.posted_ago(1, ANSWER_WAIT, WITHIN, &call).status, 503);
    let silent = ruled(&quiet, Definitions::default());
    hub.hub.ruled_by(silent, WITHIN);
    assert_eq!(hub.posted(1, &call), Reply::GoOn, "the list of then");
    assert_eq!(hub.decided(), []);
}

/// A posted hook that the full queue of the writer refuses is asked of no rule and read by nobody.
/// The daemon says so once a minute at the most, and not where it has no rules to ask.
#[test]
fn a_hook_that_a_full_queue_refuses_is_said_once_a_minute() {
    let home = Home::new("asked-full").expect("a home of the test");
    for (rules, said_then) in [(Some(no_bash(&home)), [1, 0, 1]), (None, [0, 0, 0])] {
        let has_rules = rules.is_some();
        let mut hub = native(rules);
        let clock = Arc::new(SimulatedClock::new(hub.hub.clock.now()));
        hub.hub.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let (diagnostics, said) = crate::daemon::diagnostics::Diagnostics::new();
        hub.hub.diagnostics = diagnostics;
        let cut = Arc::new(core::sync::atomic::AtomicU8::new(FULL));
        let cutting = Arc::clone(&cut);
        hub.hub
            .hand_over(|store| {
                let store = Arc::new(Mutex::new(store));
                Ok((Cutting { store, cut }, ()))
            })
            .expect("the keeper of the test takes the store");
        let (token, stamp) = (hub.token.clone(), stamp(1).text());
        let path = format!("/hooks/{HARNESS}");
        let call = before_call(1_000, "Bash");
        for (ms, lines) in [59_999, 1, 0].into_iter().zip(said_then) {
            cutting.store(FULL, core::sync::atomic::Ordering::SeqCst);
            let answer = hub.ask("POST", &path, &token, &[(STAMP, &stamp)], &call);
            assert_eq!(answer.status, 503, "{answer:?}");
            let said = said.taken();
            let full = said.matches("no rule is asked of them").count();
            assert_eq!(full, lines, "rules: {has_rules}: {said}");
            clock.advance(hive_core::time::Duration::from_millis(ms).expect("a duration"));
        }
    }
}

/// A hook at the door of the key of the hooks, which the harness posts itself and which states no
/// version, is answered as one at the door of the token: refused where this home launched its
/// session, and by one decision with the hook of the launch, and asked nothing where it did not,
/// whatever it states.
#[test]
fn a_launched_session_is_ruled_the_same_at_the_door_of_the_key() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    for (launched, states) in [(true, None), (true, Some(tested)), (false, Some(tested))] {
        let home = Home::new("asked-key").expect("a home of the test");
        let mut hub = hub_with(7, |parts, token| {
            super::Hub::with(
                parts,
                super::Given {
                    token: Some(token),
                    ..super::Given::default()
                },
            )
        });
        hub.hub.ruled_by(no_bash(&home), WITHIN);
        if launched {
            hub.hub.launched_by(Launched::with("asked", tested));
        }
        let token = hub.token.clone();
        let given = hub.ask("POST", "/daemon/hook-key", &token, &[], b"{}");
        let given: serde_json::Value = serde_json::from_slice(&given.body).expect("the key");
        let key = format!("Bearer {}", given["key"].as_str().expect("a key"));
        let input = of_claude_code("toolu_1", "just test");
        let path = "/hooks/claude-code";
        let of_the_key: Vec<_> = (states.iter())
            .map(|states| (HARNESS_VERSION, *states))
            .collect();
        let stamp = stamp(1).text();
        let of_the_launch = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
        for (door, headers) in [(&key, &of_the_key[..]), (&token, &of_the_launch[..])] {
            let answer = hub.ask("POST", path, door, headers, &input);
            assert_eq!(answer.status, 200, "{answer:?}");
            let refused = String::from_utf8_lossy(&answer.body).contains(WHY);
            assert_eq!(refused, launched, "{states:?}: {answer:?}");
        }
        assert_eq!(hub.decided().len(), usize::from(launched), "{states:?}");
    }
}

/// A hook of the spool is taken and no rule is asked of it: its shim answered the harness, which
/// has gone on.
#[test]
fn a_hook_of_the_spool_asks_no_rule() {
    let home = Home::new("asked-spool").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    let decides = hub.spooled(1, &Note::default(), &before_call(1_000, "Bash"));
    assert!(!decides, "nothing was decided");
    let events = hub.events();
    assert!(
        events
            .iter()
            .any(|event| matches!(event.data, Data::ToolCalled(_))),
        "the call is in the log: {events:?}"
    );
    assert_eq!(decisions(&events), []);
}

/// The note of a hook whose point the rule `no-bash` closed after the shim waited 250 ms.
fn closed_by_no_bash() -> Note {
    Note {
        closed: Some("no-bash".to_owned()),
        waited: Some(hive_core::time::Duration::from_millis(250).expect("a wait")),
        ..Note::default()
    }
}

/// A hook of the spool whose point a rule closed has the decision of its shim in the log, after the
/// call that it names: unreached, by the shim, with the time that the shim waited. A second pass
/// over the hook writes nothing more.
#[test]
fn a_hook_of_the_spool_whose_point_a_rule_closed_has_the_decision_of_its_shim() {
    let home = Home::new("asked-shim").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    let call = before_call(1_000, "Bash");
    hub.spooled(1, &closed_by_no_bash(), &call);
    let events = hub.events();
    let [(event, decided)] = decisions(&events)[..] else {
        panic!("one decision: {events:?}");
    };
    assert_eq!(decided.rule.as_str(), "no-bash");
    assert_eq!(
        (decided.asked, decided.done),
        (Asked::Deny, Done::Unreached)
    );
    assert_eq!(
        (decided.by, decided.took.as_millis()),
        (Some(By::Shim), 250)
    );
    assert!(decided.call.is_some(), "the call is named");
    let of = |wanted: &Event| events.iter().position(|other| other.id == wanted.id);
    let called = events
        .iter()
        .find(|event| matches!(event.data, Data::ToolCalled(_)))
        .expect("the call is in the log");
    assert!(of(called) < of(event), "after its call: {events:?}");
    let texts = hub.texts();
    hub.spooled(1, &closed_by_no_bash(), &call);
    assert_eq!(hub.texts(), texts, "a second pass writes nothing");
}

/// A daemon that answered a hook too late decided on it, and its shim did as well: the log holds
/// both decisions, and a count that takes the one of the shim where there is one counts what was
/// applied, once for the input.
#[test]
fn a_hook_that_a_late_daemon_decided_too_holds_both_decisions_and_the_shims_counts() {
    let home = Home::new("asked-late").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    let call = before_call(1_000, "Bash");
    assert!(matches!(hub.posted(1, &call), Reply::Refused { .. }));
    let before = hub.texts();
    hub.spooled(1, &closed_by_no_bash(), &call);
    let after = hub.texts();
    assert_eq!(after[..before.len()], before[..], "nothing written changes");
    assert_eq!(
        after.len(),
        before.len() + 1,
        "the decision of the shim alone"
    );
    let events = hub.events();
    let both = decisions(&events);
    assert_eq!(
        both.iter()
            .map(|(_, decided)| (decided.by, decided.done))
            .collect::<Vec<_>>(),
        [(None, Done::Applied), (Some(By::Shim), Done::Unreached)]
    );
    assert_ne!(both[0].0.id, both[1].0.id, "each has an id of its own");
    assert_eq!(both[0].1.call, both[1].1.call, "of one call");
    let applied: Vec<Done> = both
        .iter()
        .filter(|(_, decided)| {
            decided.by.is_some()
                || !both
                    .iter()
                    .any(|(_, other)| other.by.is_some() && other.call == decided.call)
        })
        .map(|(_, decided)| decided.done)
        .collect();
    assert_eq!(
        applied,
        [Done::Unreached],
        "the one of the shim was applied"
    );
}

/// A daemon that answered a hook too late recorded what it decided as applied, and the shim, which
/// no rule had refuse, let the call go on: the log then says of each such decision, as the shim,
/// that the answer went on without it. A second pass writes nothing more. A daemon that started in
/// between knows no answer that it gave, and finds the decision in the log.
#[test]
fn what_a_late_daemon_decided_is_taken_back_where_the_shim_let_it_go_on() {
    for starts_again in [false, true] {
        taken_back(starts_again);
    }
}

/// One case of the test above: the memory of the answers is empty where the daemon `starts_again`.
fn taken_back(starts_again: bool) {
    let home = Home::new("asked-taken-back").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    let call = before_call(1_000, "Bash");
    assert!(matches!(hub.posted(1, &call), Reply::Refused { .. }));
    if starts_again {
        hub.hub.ruled = Arc::default();
    }
    let waited = hive_core::time::Duration::from_millis(30).expect("a wait");
    let note = Note {
        waited: Some(waited),
        ..Note::default()
    };
    hub.spooled(1, &note, &call);
    let events = hub.events();
    let both = decisions(&events);
    let said: Vec<_> = (both.iter())
        .map(|(_, decided)| (decided.by, decided.asked, decided.done))
        .collect();
    assert_eq!(
        said,
        [
            (None, Asked::Deny, Done::Applied),
            (Some(By::Shim), Asked::Deny, Done::Unable)
        ]
    );
    assert_eq!(both[1].1.took, waited, "after the wait of the shim");
    assert_eq!(both[0].1.call, both[1].1.call, "of one call");
    let texts = hub.texts();
    hub.spooled(1, &note, &call);
    assert_eq!(hub.texts(), texts, "a second pass writes nothing");
}

/// Where the shim refused by the rule that closed the point, and a late daemon had refused by
/// another, the decision of the daemon is taken back and the refusal of the shim follows it.
#[test]
fn a_refusal_of_another_rule_is_taken_back_before_the_one_of_the_shim() {
    let home = Home::new("asked-another").expect("a home of the test");
    let mut hub = native(Some(no_bash(&home)));
    let call = before_call(1_000, "Bash");
    assert!(matches!(hub.posted(1, &call), Reply::Refused { .. }));
    let note = Note {
        closed: Some("closes".to_owned()),
        ..closed_by_no_bash()
    };
    hub.spooled(1, &note, &call);
    let events = hub.events();
    let said: Vec<_> = (decisions(&events).iter())
        .map(|(_, decided)| (decided.rule.as_str().to_owned(), decided.by, decided.done))
        .collect();
    let shim = Some(By::Shim);
    assert_eq!(
        said,
        [
            ("no-bash".to_owned(), None, Done::Applied),
            ("no-bash".to_owned(), shim, Done::Unable),
            ("closes".to_owned(), shim, Done::Unreached),
        ]
    );
}

/// What a hook of the spool takes back is what a daemon decided of its own stamp. A hook that was
/// answered as the first of its firing has no decision of its own, and that of the first, whose
/// answer reached the harness, stands.
#[test]
fn a_hook_of_the_spool_takes_back_no_decision_of_the_other_hook_of_its_firing() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    for (first_is_asked, back) in [(true, 0), (false, 1)] {
        let home = Home::new("asked-other").expect("a home of the test");
        let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(no_bash(&home)));
        let input = of_claude_code("toolu_1", "just test");
        let token = hub.token.clone();
        for (n, is_asked) in [(1, first_is_asked), (2, true)] {
            if is_asked {
                hub.hub.launched_by(Launched::with("asked", tested));
            }
            let stamp = stamp(n).text();
            let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
            let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, &input);
            assert_eq!(answer.status, 200, "{answer:?}");
        }
        let note = Note {
            stated: Some(tested.to_owned()),
            ..Note::default()
        };
        hub.spooled_of("claude-code", 2, &note, &input);
        let done: Vec<Done> = hub.decided().into_iter().map(|(_, done)| done).collect();
        let unable = done.iter().filter(|done| **done == Done::Unable).count();
        assert_eq!((done.len(), unable), (1 + back, back), "{first_is_asked}");
    }
}

/// A decision that the harness could not take came about for nobody, so there is nothing to take
/// back.
#[test]
fn a_decision_that_the_harness_could_not_take_is_not_taken_back() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let home = Home::new("asked-unable").expect("a home of the test");
    let add = Act::AddContext {
        text: ADDED.to_owned(),
    };
    let rules = one_rule(&home, "adds", Point::PermissionRequested, Some("Bash"), add);
    let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(rules));
    hub.hub.launched_by(Launched::with("asked", tested));
    let input = serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "session_id": "asked",
        "prompt_id": "p1",
        "tool_name": "Bash",
        "tool_input": { "command": "just test" },
    });
    let input = input.to_string().into_bytes();
    let (token, stamp) = (hub.token.clone(), stamp(1).text());
    let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, tested)];
    let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, &input);
    assert_eq!(answer.status, 200, "{answer:?}");
    let expected = [("adds".to_owned(), Done::Unable)];
    assert_eq!(hub.decided(), expected);
    let note = Note {
        stated: Some(tested.to_owned()),
        ..Note::default()
    };
    hub.spooled_of("claude-code", 1, &note, &input);
    assert_eq!(hub.decided(), expected, "nothing is taken back");
}

/// The end of a turn that a rule closed and that the shim let go, since it had been refused before,
/// has the refusal of that rule in the log as one that the end went on without.
#[test]
fn an_end_that_the_shim_let_go_has_the_decision_of_the_rule_that_closed_it() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let mut hub = hub(Arc::new(ClaudeCode::observing()), None);
    hub.hub.launched_by(Launched::with("asked", tested));
    let input = serde_json::json!({
        "hook_event_name": "Stop",
        "session_id": "asked",
        "prompt_id": "p1",
        "stop_hook_active": true,
    });
    let input = input.to_string().into_bytes();
    let note = Note {
        stated: Some(tested.to_owned()),
        let_go: Some("ends-with-tests".to_owned()),
        ..Note::default()
    };
    for pass in ["the first pass", "a second pass"] {
        hub.spooled_of("claude-code", 1, &note, &input);
        let events = hub.events();
        let [(_, decided)] = decisions(&events)[..] else {
            panic!("{pass}: one decision: {events:?}");
        };
        assert_eq!(decided.rule.as_str(), "ends-with-tests", "{pass}");
        assert_eq!(
            (decided.by, decided.asked, decided.done),
            (Some(By::Shim), Asked::Deny, Done::Unable),
            "{pass}"
        );
    }
}

/// An ask that no rule answered is counted by its day and point: as one that went on where no rule
/// closes the point, and as one that was refused where one does, whether the daemon refused it or
/// left it to its shim. One that was answered is none, and one at a point where no rule stands would
/// have asked nobody. The answer of the hook waits for no file: the home holds the count once the
/// write of the tick ran.
#[test]
fn an_ask_that_no_rule_answered_is_counted_as_what_became_of_it() {
    let late = CLOSED_WAIT * 2 / 3 + Duration::from_millis(1);
    let (open, closed) = (Unreachable::Open, Unreachable::Closed);
    let call = Point::ToolAboutToRun;
    let prompt = Point::PromptSubmitted;
    for (case, first, does, ago, point, status, counted) in [
        ("on", open, Does::Refuses, MOST, call, 200, Some((1, 0))),
        ("late", closed, Does::Refuses, late, call, 503, Some((0, 1))),
        (
            "refused",
            closed,
            Does::Panics,
            Duration::ZERO,
            call,
            200,
            Some((0, 1)),
        ),
        (
            "answered",
            open,
            Does::Refuses,
            Duration::ZERO,
            call,
            200,
            None,
        ),
        ("no rule", open, Does::Refuses, MOST, prompt, 200, None),
    ] {
        let home = Home::new("asked-counted").expect("a home of the test");
        let rules = if point == call {
            first_and(&home, first, does)
        } else {
            let act = Act::Deny {
                reason: WHY.to_owned(),
            };
            one_rule(&home, "elsewhere", point, None, act)
        };
        let mut hub = native(Some(rules));
        hub.hub.home = Some(home.folder().to_owned());
        // The bound of the socket only where it is over: the thread of the rules answers in real time.
        let most = if ago == MOST { MOST } else { WITHIN };
        let answer = hub.posted_ago(1, ago, most, &before_call(1_000, "Bash"));
        assert_eq!(answer.status, status, "{case}: {answer:?}");
        let in_the_log = hub.decided() == [("first".to_owned(), Done::Unreached)];
        assert_eq!(in_the_log, case == "refused", "{case}");
        let file = crate::daemon::ruled::late::path(home.folder());
        assert!(!file.exists(), "{case}: the answer waited for the file");
        hub.hub.write_late().expect("a home").run();
        assert_eq!(file.exists(), counted.is_some(), "{case}");
        let days = crate::daemon::ruled::late::read(home.folder()).expect("the count reads");
        let counts: Vec<_> = (days.values().flatten())
            .map(|(point, asks)| (point.as_str(), (asks.passed, asks.refused)))
            .collect();
        let expected: Vec<_> = (counted.into_iter())
            .map(|counted| ("tool.before_call", counted))
            .collect();
        assert_eq!(counts, expected, "{case}");
    }
}

/// The hub reads the cache of the session from the projections for the cache guard: a prompt that
/// nobody typed into a session whose context is large is held once the cache of its last request
/// is cold, and goes on while it is warm, into a session of a small context, and where Hive knows
/// no request of the session.
#[test]
fn a_scheduled_prompt_into_a_large_cold_session_is_held() {
    let prompt = |ms: i64| {
        hook(
            ms,
            None,
            Moment::Before,
            Step::Prompt {
                text: "the check of the hour".to_owned(),
                nobody: true,
            },
        )
    };
    let guarded = |label: &str, written: Option<u64>| {
        let home = Home::new(label).expect("a home of the test");
        let mut definitions = Definitions::default();
        definitions.settings.cache_guard = Some(GuardSettings { large: 100_000 });
        let mut hub = native(Some(ruled(&home, definitions)));
        let start = hook(0, None, Moment::After, Step::Start { resumed_from: None });
        hub.posted(1, &start);
        let begins = Step::Prompt {
            text: "the first prompt".to_owned(),
            nobody: false,
        };
        hub.posted(2, &hook(1_000, Some(1), Moment::After, begins));
        if let Some(written) = written {
            let request = Step::Request(Usage {
                input: 100,
                cache_read: 0,
                cache_write: written,
                output: 10,
                takes_ms: 500,
                model: None,
            });
            hub.posted(3, &hook(2_000, Some(1), Moment::After, request));
        }
        hub.posted(4, &hook(4_000, Some(1), Moment::After, Step::Stop));
        (home, hub)
    };
    let (_home, mut hub) = guarded("asked-guard", Some(150_000));
    assert_eq!(hub.posted(60, &prompt(60_000)), Reply::GoOn, "warm");
    assert_eq!(
        hub.posted(200, &prompt(600_000)),
        Reply::Held {
            why: guard::REASON.to_owned()
        },
        "cold and large"
    );
    let events = hub.events();
    let [(event, decided)] = decisions(&events)[..] else {
        panic!("one decision: {events:?}");
    };
    assert_eq!(decided.rule.as_str(), guard::NAME);
    assert_eq!((decided.asked, decided.done), (Asked::Hold, Done::Applied));
    assert_eq!(decided.call, None, "a prompt is no call");
    assert!(event.session.is_some(), "the session is named: {event:?}");
    let (_home, mut hub) = guarded("asked-small", Some(50_000));
    assert_eq!(hub.posted(200, &prompt(600_000)), Reply::GoOn, "small");
    let (_home, mut hub) = guarded("asked-unknown", None);
    assert_eq!(hub.posted(200, &prompt(600_000)), Reply::GoOn, "unknown");
}

/// An adapter that notes the version stated beside each input that it observes, and asks for the
/// ends of the turn of the input, as the one of a harness may.
struct Noting {
    adapter: Arc<dyn Adapter>,
    stated: Arc<Mutex<Vec<Option<String>>>>,
}

impl Adapter for Noting {
    fn declaration(&self) -> &Declaration {
        self.adapter.declaration()
    }

    fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
        self.stated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(input.stated.map(HarnessVersion::as_str).map(str::to_owned));
        let observed = self.adapter.observe(input, cx)?;
        for event in &observed.events {
            if let (Some(session), Some(turn)) = (event.session, event.turn) {
                cx.known.turn_ends(session, turn);
            }
        }
        Ok(observed)
    }

    fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
        self.adapter.reply(point, answer, tested)
    }

    fn control(&self) -> Option<&dyn Control> {
        self.adapter.control()
    }
}

/// A hook of a session that this home launched is ruled by the version of the launch, whatever it
/// states: none and another one take no session out of the rules, and a hook that nothing holds
/// back gets no grant. A session that was not launched gains nothing by stating a version. Of the
/// frames of the spool, which no rule answers, the adapter is told the version of the launch where
/// the frame states that one. Every hook is recorded.
#[test]
fn a_launched_session_is_ruled_by_the_version_of_its_launch_whatever_its_hooks_state() {
    let [(tested, _), (other, _), ..] = hive_claude::versions::TESTED else {
        panic!("two tested versions");
    };
    let cases = [
        (
            "launched with it",
            Some(("asked", *tested)),
            Some(*tested),
            Some(*tested),
            Some(*tested),
        ),
        (
            "launched with another",
            Some(("asked", *other)),
            Some(*tested),
            Some(*other),
            None,
        ),
        (
            "another session launched",
            Some(("else", *tested)),
            Some(*tested),
            None,
            None,
        ),
        ("no launch known", None, Some(*tested), None, None),
        (
            "launched, and states none",
            Some(("asked", *tested)),
            None,
            Some(*tested),
            None,
        ),
        (
            "launched, and states no version that reads",
            Some(("asked", *tested)),
            Some("2.1 4"),
            Some(*tested),
            None,
        ),
    ];
    for (case, launched, states, posted, framed) in cases {
        let home = Home::new("asked-launched").expect("a home of the test");
        let stated = Arc::<Mutex<Vec<Option<String>>>>::default();
        let noting = Noting {
            adapter: Arc::new(ClaudeCode::observing()),
            stated: Arc::clone(&stated),
        };
        let mut hub = hub(Arc::new(noting), Some(no_bash(&home)));
        if let Some((session, version)) = launched {
            hub.hub.launched_by(Launched::with(session, version));
        }
        let told = |expected: Option<&str>| {
            let told = core::mem::take(&mut *stated.lock().unwrap_or_else(PoisonError::into_inner));
            assert!(!told.is_empty(), "{case}: the adapter observed the hook");
            assert!(
                told.iter().all(|told| told.as_deref() == expected),
                "{case}: {told:?}"
            );
        };
        let token = hub.token.clone();
        let mut headers = Vec::new();
        headers.extend(states.map(|states| (HARNESS_VERSION, states)));
        let input = of_claude_code("toolu_1", "just test");
        let answer = hub.ask("POST", "/hooks/claude-code", &token, &headers, &input);
        assert_eq!(answer.status, 200, "{case}: {answer:?}");
        let refused = String::from_utf8_lossy(&answer.body).contains(WHY);
        assert_eq!(refused, posted.is_some(), "{case}: {answer:?}");
        told(posted);
        let input = String::from_utf8(of_claude_code("toolu_3", "just test")).expect("a text");
        let input = input.replace(r#""tool_name":"Bash""#, r#""tool_name":"Read""#);
        let path = "/hooks/claude-code";
        let answer = hub.ask("POST", path, &token, &headers, input.as_bytes());
        assert_eq!(answer.status, 200, "{case}: {answer:?}");
        let answered = String::from_utf8_lossy(&answer.body);
        assert!(
            !answered.contains("permissionDecision"),
            "{case}: {answered}"
        );
        told(posted);
        let note = Note {
            stated: states.map(str::to_owned),
            ..Note::default()
        };
        let spooled = of_claude_code("toolu_2", "just test");
        assert!(!hub.spooled_of("claude-code", 2, &note, &spooled), "{case}");
        told(framed);
        let events = hub.events();
        let calls = events
            .iter()
            .filter(|event| matches!(event.data, Data::ToolCalled(_)))
            .count();
        assert_eq!(calls, 3, "{case}: each call is recorded");
        let decided = usize::from(posted.is_some());
        assert_eq!(decisions(&events).len(), decided, "{case}");
    }
}

/// A late hook of a turn that ended, which opens nothing before that end, is observed twice (the
/// module doc of the hub, The ends taken again), and each observation has the version.
#[test]
fn the_version_that_a_hook_states_reaches_each_observation_of_it() {
    let stated = Arc::<Mutex<Vec<Option<String>>>>::default();
    let mut hub = hub(
        Arc::new(Noting {
            adapter: Arc::new(ClaudeCode::observing()),
            stated: Arc::clone(&stated),
        }),
        None,
    );
    hub.hub.launched_by(Launched::with("asked", "2.1.4"));
    let token = hub.token.clone();
    let mut observed = |n: u8, input: &str| {
        let stamp = stamp(n).text();
        let headers = [(HARNESS_VERSION, "2.1.4"), (STAMP, stamp.as_str())];
        let path = "/hooks/claude-code";
        let answer = hub.ask("POST", path, &token, &headers, input.as_bytes());
        assert_eq!(answer.status, 200, "{answer:?}");
        core::mem::take(&mut *stated.lock().unwrap_or_else(PoisonError::into_inner))
    };
    observed(
        1,
        r#"{"hook_event_name":"SessionStart","session_id":"asked","source":"startup"}"#,
    );
    observed(
        2,
        r#"{"hook_event_name":"UserPromptSubmit","session_id":"asked","prompt_id":"p1","prompt":"Go on."}"#,
    );
    observed(
        9,
        r#"{"hook_event_name":"Stop","session_id":"asked","prompt_id":"p1","stop_hook_active":false}"#,
    );
    let twice = observed(
        8,
        r#"{"hook_event_name":"PostToolUse","session_id":"asked","prompt_id":"p1","tool_name":"Bash","tool_use_id":"toolu_1","tool_input":{"command":"just test"},"tool_response":{"stdout":"done"}}"#,
    );
    assert_eq!(twice, vec![Some("2.1.4".to_owned()); 2]);
}

/// A call by which an agent of Claude Code would answer an item of the inbox is refused with the
/// reason of the rule built into Hive, by the command and by the route, where the daemon takes
/// the person's answers. A read of the inbox goes on, and so does the same call where the daemon
/// takes none. This home launched the session: another is asked nothing.
#[test]
fn a_call_of_claude_code_that_would_answer_an_item_of_the_inbox_is_refused() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let call = |n: i64, command: &str| of_claude_code(&format!("toolu_{n}"), command);
    for takes_answers in [true, false] {
        let home = Home::new(&format!("asked-answers-{takes_answers}")).expect("a home");
        let (rules, _) = Rules::start(
            home.folder(),
            Ok(Definitions::default()),
            Arc::new(NoProfiles),
            takes_answers,
        )
        .expect("the asker of the test starts");
        let mut hub = hub(Arc::new(ClaudeCode::observing()), Some(Arc::new(rules)));
        hub.hub.launched_by(Launched::with("asked", tested));
        let token = hub.token.clone();
        let mut refused = |ms: i64, command: &str| {
            let headers = [(HARNESS_VERSION, tested)];
            let path = "/hooks/claude-code";
            let answer = hub.ask("POST", path, &token, &headers, &call(ms, command));
            assert_eq!(answer.status, 200, "{answer:?}");
            String::from_utf8_lossy(&answer.body).contains(answers::REASON)
        };
        assert_eq!(
            refused(1, "cd /tmp && hive.exe answer 1 yes"),
            takes_answers
        );
        let route = "curl -X POST http://127.0.0.1:7777/v1/inbox/1/answer";
        assert_eq!(refused(2, route), takes_answers);
        assert!(!refused(3, "hive inbox"), "a read of the inbox goes on");
        let decided: Vec<String> = decisions(&hub.events())
            .iter()
            .map(|(_, decided)| decided.rule.as_str().to_owned())
            .collect();
        let expected = if takes_answers { 2 } else { 0 };
        assert_eq!(decided, vec![answers::NAME.to_owned(); expected]);
    }
}
