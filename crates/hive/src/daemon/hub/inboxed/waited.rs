//! What becomes of the hooks of a session that waits for its folder (`waits.rs`, What became of an input lies beside it), for the
//! rules, the vault and the inbox. The measure is the log of the same hooks in a folder that answers.

use std::io;

use hive_core::event::workspace::Folder;
use hive_store::contract::{Reader, Store};
use serde_json::json;

use super::super::asked::{acts_on_them, by_place, rules_and_vault};
use super::turned::Queue;
use super::*;
use crate::daemon::hook_key::{Ask, Keys};
use crate::daemon::picture::tests::{Case, Does};
use crate::daemon::picture::{AGAIN, Reported};
use crate::daemon::waits::{BOUNDS, Bounds, Waits};
use crate::daemon::watch::Watched;
use crate::sanitizer::guards::HomeGuards;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

const RULES: &str = "the module doc of crates/hive/src/daemon/waits.rs";

/// The folder of the session.
const SHOP: &str = "/work/shop";

const GIVES_UP: Option<Does> = Some(Does::GivesUp(io::ErrorKind::TimedOut));

fn held<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How a hook comes to the daemon.
#[derive(Clone, Copy, Debug)]
enum By {
    /// Its shim posts it.
    Post,
    /// From the spool, with the rule by which its shim closed the point.
    Spool(Option<&'static str>),
    /// The harness posts it itself, with the key of the hooks and no stamp.
    Key,
}

/// A hook of the session: its number, its point, what it says and how it comes.
type Hook = (u8, &'static str, Value, By);

/// A daemon of the test, its vault and its rules, and the disk by which it goes.
struct Day {
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    case: Case,
    /// What each hook was answered with.
    answers: Vec<(u16, String)>,
    does: Option<Does>,
    launched: bool,
    home: Home,
    /// The bearer of the key of the hooks.
    key: String,
}

impl Day {
    /// One whose folder does as `does` says. A session of it is one that Hive launched where `launched`.
    fn new(does: Option<Does>, launched: bool) -> Self {
        let home = Home::new("hub-waited").expect("a home");
        Self::over(home, (does, launched), Vec::new(), T0)
    }

    /// The next one over the home and the log of this one, whose watch asks `system`.
    fn starts_again(self, system: &Arc<impl Processes + 'static>) -> Self {
        let (texts, now) = (self.hubbed.texts(), self.clock.now().unix_millis());
        let now = now.try_into().expect("a time");
        let next = Self::over(self.home, (self.does, self.launched), texts, now);
        starts_again(&next.hubbed, &next.home, system, &next.clock);
        next
    }

    fn over(
        home: Home,
        (does, launched): (Option<Does>, bool),
        texts: Vec<String>,
        now: u64,
    ) -> Self {
        use hive_store::contract::Writer as _;
        let (tested, _) = hive_claude::versions::TESTED[0];
        let clock = Arc::new(SimulatedClock::new(at(now - T0)));
        let moved = Arc::clone(&clock);
        let keys = Keys::none();
        let key = keys.give(Ask::Give, clock.now(), PORT, || Some([5; 32]));
        let key = key.expect("the key is given").expect("a key");
        let key = format!("Bearer {}", key.as_str());
        let mut hubbed = hub_with(7, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = moved;
            parts.door.steer = true;
            parts.store.append(texts).expect("the store takes the log");
            let token = Some(token);
            Hub::with(
                parts,
                Given {
                    token,
                    hook_keys: Some(Arc::new(keys)),
                    ..Given::default()
                },
            )
        });
        if launched {
            hubbed.hub.launched_by(Launched::with("s1", tested));
        }
        let (rules, sanitizer, guards) = rules_and_vault(&home);
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.guarded_by(sanitizer, guards);
        let case = Case::with([SHOP]);
        case.disk.turns(SHOP, does);
        let (waits, lines) = Waits::open(home.folder(), BOUNDS);
        assert_eq!(lines, [""; 0]);
        hubbed.hub.go_by(&case.picture, waits);
        let day = Self {
            hubbed,
            clock,
            case,
            answers: Vec::new(),
            does,
            launched,
            home,
            key,
        };
        day.looks();
        day
    }

    /// As the serving has the folder of a hook read before its job.
    fn looks(&self) {
        let hook = json!({"cwd": SHOP}).to_string();
        self.hubbed.hub.doors().looks(hook.as_bytes());
        self.case.is_at_rest();
    }

    fn takes(&mut self, (n, point, more, by): &Hook) {
        let (tested, _) = hive_claude::versions::TESTED[0];
        let mut input = json!({
            "hook_event_name": point, "session_id": "s1", "prompt_id": "p1", "permission_mode": "default", "cwd": SHOP,
        });
        let members = more.as_object().expect("an object").clone();
        input.as_object_mut().expect("an object").extend(members);
        let input = input.to_string();
        let stamp = format!(
            "{}.{}",
            T0 + 1000 * u64::from(*n),
            format!("{n:02x}").repeat(16)
        );
        let token = self.hubbed.token.clone();
        let answer = match by {
            By::Post => {
                let mut headers = vec![(STAMP, stamp.as_str())];
                headers.extend(self.launched.then_some((HARNESS_VERSION, tested)));
                let path = "/hooks/claude-code";
                self.hubbed
                    .ask("POST", path, &token, &headers, input.as_bytes())
            }
            By::Key => {
                let key = self.key.clone();
                let path = "/hooks/claude-code";
                self.hubbed.ask("POST", path, &key, &[], input.as_bytes())
            }
            By::Spool(closed) => {
                let note = Note {
                    closed: closed.map(str::to_owned),
                    stated: self.launched.then(|| tested.to_owned()),
                    ..Note::default()
                };
                let host = format!("127.0.0.1:{PORT}");
                let request = Request {
                    method: "POST",
                    path: "/hooks/claude-code",
                    query: "",
                    headers: &[("Host", &host), ("Authorization", &token), (STAMP, &stamp)],
                    body: input.as_bytes(),
                };
                let served = self.hubbed.hub.serve_spooled(&request, &note, None, None);
                let Served::Waits(waiting) = served else {
                    panic!("a hook of the spool is a job of the hub");
                };
                self.hubbed.hub.answer_kept(waiting.kept_now())
            }
        };
        let said = String::from_utf8_lossy(&answer.body).into_owned();
        assert_eq!(answer.status, 200, "{input}: {said}");
        self.answers.push((answer.status, said));
        self.case.is_at_rest();
    }

    fn waiting(&self) -> usize {
        let waits = self.hubbed.hub.waits().expect("the sessions that wait");
        let waiting = held(&waits).waiting();
        waiting.iter().map(|one| one.inputs).sum()
    }

    /// The folder answers from now on, and the drain hands what waited.
    fn goes_on(&mut self) {
        self.hands(usize::MAX);
        assert_eq!(self.waiting(), 0, "{RULES}");
    }

    /// The folder answers from now on, and the drain comes to so many of the inputs that wait.
    fn hands(&mut self, most: usize) {
        self.case.disk.turns(SHOP, None);
        self.case.passes_by(AGAIN);
        hands_what_waited(&mut self.hubbed, &self.case, SHOP, most);
    }

    fn log(&self) -> Vec<String> {
        by_place(self.hubbed.texts())
    }
}

/// The drain hands so many of the inputs that wait to the log of `hubbed`, once somebody knows `folder`.
pub(in crate::daemon::hub) fn hands_what_waited<S: Store>(
    hubbed: &mut Hubbed<S>,
    case: &Case,
    folder: &str,
    most: usize,
) where
    S::Reader: Reader + Send + Sync,
{
    let folder = Reported::by_a_hook(Folder::new(folder).expect("a folder"));
    for _ in 0..3 {
        if case.picture.reported(&folder).is_err() {
            case.picture.asks_again();
            case.is_at_rest();
        }
    }
    let waits = hubbed.hub.waits().expect("the sessions that wait");
    let waiting = held(&waits).waiting();
    for one in waiting {
        let inputs = held(&waits).next(one.session, usize::MAX, u64::MAX);
        for input in inputs.expect("it reads").into_iter().take(most) {
            let of = (one.harness.as_str(), one.session);
            let reading = hubbed.hub.doors().read(&input.body);
            let step = InOrder::new(false);
            let served = hubbed.hub.serve_waiting(of, &input, Some(&reading), &step);
            let Served::Waits(waiting) = served else {
                panic!("it is a job of the hub");
            };
            let answer = hubbed.hub.answer_kept(waiting.kept_now());
            assert_eq!(answer.status, 200, "{answer:?}: {RULES}");
            held(&waits)
                .went(one.session, &[input.stamp])
                .expect("it is let go");
        }
    }
}

/// Hands `hooks` to a daemon whose folder does as `does` says and answers in the end, and gives what each was answered with and
/// the log.
fn of(does: Option<Does>, launched: bool, hooks: &[Hook]) -> (Vec<(u16, String)>, Vec<String>) {
    let mut day = Day::new(does, launched);
    for hook in hooks {
        day.takes(hook);
    }
    assert_eq!(day.waiting() > 0, does.is_some(), "the premise: {hooks:?}");
    if does.is_some() {
        day.goes_on();
    }
    (day.answers.clone(), day.log())
}

/// A prompt that was held, a call that was refused, a result that was written over and a request that the rules answered are in the
/// log as those of a session in a folder that answers, with every item for the person and none more. So it is where the shim
/// answered, and where it gave up the answer of the daemon and brings the hook once more, whatever it did itself.
#[test]
fn what_became_of_a_hook_that_waited_is_in_the_log_as_of_any_other() {
    for launched in [true, false] {
        for (point, more, rule) in acts_on_them() {
            let ways = [
                vec![By::Post],
                vec![By::Spool(None)],
                vec![By::Spool(Some(rule))],
                vec![By::Post, By::Spool(None)],
                vec![By::Post, By::Spool(Some(rule))],
                vec![By::Post, By::Post],
                vec![By::Spool(None), By::Spool(None)],
            ];
            for ways in ways {
                let mut hooks: Vec<Hook> =
                    vec![(1, "SessionStart", json!({"source": "startup"}), By::Post)];
                hooks.extend(ways.iter().map(|by| (2, point, more.clone(), *by)));
                hooks.push((
                    3,
                    "PreToolUse",
                    json!({"tool_name": "Read", "tool_use_id": "t2", "tool_input": {}}),
                    By::Post,
                ));
                hooks.push((4, "Stop", json!({"stop_hook_active": false}), By::Post));
                let (answers, log) = of(None, launched, &hooks);
                let (waited_answers, waited) = of(GIVES_UP, launched, &hooks);
                let what = format!("{point} {more}, {ways:?}, launched: {launched}");
                assert_eq!(waited_answers, answers, "{what}: {RULES}");
                assert_eq!(waited, log, "{what}: {RULES}");
            }
        }
    }
}

/// The clock of the machine is set back while a session waits. What is posted goes to the log as it came, as where the folder
/// answers, and what the shim of one of them brings again goes there right behind it.
#[test]
fn what_is_posted_goes_to_the_log_as_it_came_though_the_clock_goes_back() {
    let call =
        |id: &str, tool: &str| json!({"tool_name": tool, "tool_use_id": id, "tool_input": {}});
    let mut result = call("t2", "Read");
    result["tool_response"] = json!({"stdout": "3", "stderr": ""});
    let again = [
        vec![],
        vec![By::Post],
        vec![By::Spool(None)],
        vec![By::Spool(Some("no-bash"))],
        vec![By::Spool(None), By::Post],
    ];
    for launched in [true, false] {
        for again in &again {
            let mut hooks: Vec<Hook> = vec![
                (100, "SessionStart", json!({"source": "startup"}), By::Post),
                (
                    101,
                    "UserPromptSubmit",
                    json!({"prompt": "count"}),
                    By::Post,
                ),
                (102, "PreToolUse", call("t2", "Read"), By::Post),
                // The clock says less from here on.
                (10, "PostToolUse", result.clone(), By::Post),
                (11, "PreToolUse", call("t1", "Bash"), By::Post),
            ];
            hooks.extend((again.iter()).map(|by| (11, "PreToolUse", call("t1", "Bash"), *by)));
            hooks.push((12, "Stop", json!({"stop_hook_active": false}), By::Post));
            hooks.push((13, "SessionEnd", json!({"reason": "other"}), By::Post));
            let (answers, log) = of(None, launched, &hooks);
            let (waited_answers, waited) = of(GIVES_UP, launched, &hooks);
            let what = format!("again {again:?}, launched: {launched}: {RULES}");
            assert_eq!(waited_answers, answers, "{what}");
            assert_eq!(waited, log, "{what}");
        }
    }
}

/// What the log of `day` holds, each event by its kind and with the handle that it names, where it names one.
fn kinds_and_handles(day: &Day) -> Vec<(String, Value)> {
    let of = |text: String| {
        let event: Value = serde_json::from_str(&text).expect("an event");
        let kind = event["kind"].as_str().expect("a kind").to_owned();
        (kind, event["data"]["secret"].clone())
    };
    day.hubbed.texts().into_iter().map(of).collect()
}

/// The harness posts its own hook of a firing, and the one of the shim comes behind it with the older stamp, through the spool. That
/// one goes to the log first. What is told of the secrets lies beside the one that came first, and is told all the same.
#[test]
fn a_secret_is_told_where_the_other_hook_of_the_firing_goes_to_the_log_first() {
    let mut shown =
        json!({"tool_name": "Read", "tool_use_id": "t1", "tool_input": {"file_path": "notes.txt"}});
    shown["tool_response"] = json!({"stdout": format!("it is {VALUE}"), "stderr": ""});
    let written =
        json!({"tool_name": "Write", "tool_use_id": "t1", "tool_input": {"content": VALUE}});
    for (point, more, tells) in [
        ("PostToolUse", shown, "secret.exposed"),
        ("PreToolUse", written, "secret.caught"),
    ] {
        let mut logs = Vec::new();
        for does in [None, GIVES_UP] {
            // This home did not launch the session, as after a /clear.
            let mut day = Day::new(does, false);
            day.takes(&(1, "SessionStart", json!({"source": "startup"}), By::Post));
            day.clock.set(at(3000));
            day.takes(&(3, point, more.clone(), By::Key));
            day.takes(&(2, point, more.clone(), By::Spool(None)));
            day.clock.set(at(4000));
            if does.is_some() {
                assert_eq!(day.waiting(), 3, "the premise");
                // The one with the older stamp is there, and the other waits still.
                day.hands(2);
                let log = kinds_and_handles(&day);
                assert!(
                    !log.iter().any(|(kind, _)| kind == tells),
                    "{tells} is there already"
                );
                assert_eq!(day.waiting(), 1, "the premise");
                day.goes_on();
            }
            logs.push(kinds_and_handles(&day));
        }
        let is_told = |(kind, handle): &&(String, Value)| kind == tells && !handle.is_null();
        assert_eq!(logs[0].iter().filter(is_told).count(), 1, "the premise");
        assert_eq!(logs[1], logs[0], "{point}: {RULES}");
    }
}

/// The daemon is killed once the log has what waited of a session, and before its file is gone. The next hand of the same inputs says
/// nothing twice: no secret, no decision and no item.
#[test]
fn what_is_handed_twice_is_told_once() {
    for launched in [true, false] {
        for (point, more, _) in acts_on_them() {
            let mut day = Day::new(GIVES_UP, launched);
            day.takes(&(1, "SessionStart", json!({"source": "startup"}), By::Post));
            day.takes(&(2, point, more.clone(), By::Post));
            let folder = day.home.folder().join("spool/claude-code/waits");
            let file = folder.join(format!("{}.log", Day::session()));
            let kept = std::fs::read(&file).expect("the file of the session");
            day.goes_on();
            let log = day.log();
            std::fs::write(&file, kept).expect("it is there again");
            let (waits, lines) = Waits::open(day.home.folder(), BOUNDS);
            assert_eq!(lines, [""; 0]);
            day.hubbed.hub.go_by(&day.case.picture, waits);
            assert_eq!(day.waiting(), 2, "the premise");
            day.goes_on();
            assert_eq!(
                day.log(),
                log,
                "{point} {more}, launched: {launched}: {RULES}"
            );
        }
    }
}

/// What the adapter does not read of a hook is said once, as it comes: not again as it goes to the log, and not where it comes again.
#[test]
fn what_is_not_read_of_a_hook_is_said_once() {
    // A call that has no id.
    let call = json!({"tool_name": "Read", "tool_input": {}});
    for again in [
        vec![],
        vec![By::Post],
        vec![By::Spool(None), By::Spool(Some("no-bash"))],
    ] {
        for does in [None, GIVES_UP] {
            let mut day = Day::new(does, false);
            let said = day.hubbed.hub.own_queue();
            day.takes(&(1, "SessionStart", json!({"source": "startup"}), By::Post));
            for by in [By::Post].iter().chain(&again) {
                day.takes(&(2, "PreToolUse", call.clone(), *by));
            }
            assert_eq!(day.waiting() > 1, does.is_some(), "the premise");
            if does.is_some() {
                day.goes_on();
            }
            let said = said.taken();
            let count = said
                .lines()
                .filter(|line| line.contains("skipped in part"))
                .count();
            assert_eq!(
                count,
                1,
                "{again:?}, waits: {}: {said}: {RULES}",
                does.is_some()
            );
        }
    }
}

/// The first of two hooks of one firing finds no room to wait, and the second does. The log has the second alone, with what was decided
/// of it and what is told of its secrets.
#[test]
fn what_the_second_hook_of_a_firing_says_counts_where_the_first_had_no_room() {
    let with = format!("make {VALUE}");
    let of_command = |command: &str| json!({"tool_name": "Bash", "tool_use_id": "t1", "tool_input": {"command": command}});
    let start: Hook = (1, "SessionStart", json!({"source": "startup"}), By::Post);
    for (command, says) in [("make", "rule.decided"), (with.as_str(), "secret.caught")] {
        for [first, second] in [[By::Post, By::Key], [By::Key, By::Post]] {
            let call = of_command(command);
            let second: Hook = (3, "PreToolUse", call.clone(), second);
            let (answers, log) = of(None, true, &[start.clone(), second.clone()]);
            let is_said = log.iter().any(|text| text.contains(says));
            assert!(is_said, "the premise: {log:?}");
            let mut day = Day::new(GIVES_UP, true);
            day.takes(&start);
            let with_room = |day: &mut Day, of_one: u64| {
                let bounds = Bounds { of_one, ..BOUNDS };
                let (waits, lines) = Waits::open(day.home.folder(), bounds);
                assert_eq!(lines, [""; 0]);
                day.hubbed.hub.go_by(&day.case.picture, waits);
            };
            with_room(&mut day, 1);
            day.takes(&(2, "PreToolUse", call, first));
            assert_eq!(day.waiting(), 1, "the premise: it is lost");
            with_room(&mut day, BOUNDS.of_one);
            day.takes(&second);
            day.goes_on();
            let what = format!("{command}, {first:?}: {RULES}");
            assert_eq!(day.answers.last(), answers.last(), "{what}");
            assert_eq!(day.log(), log, "{what}");
        }
    }
}

/// The harness runs a hook of setup beside that of the launch, and posts it itself with the key of the hooks. So the hub gets one
/// firing twice, in either order, and an agent may start again under its id. What waits is known as the twin of what comes, as in a
/// folder that answers, also where the drain comes to a part of it in between: the rules answer both alike and decide once, and
/// the log holds the firing once.
#[test]
fn two_hooks_of_one_firing_are_one_where_they_wait() {
    let call = json!({"tool_name": "Bash", "tool_use_id": "t1", "tool_input": {"command": "make"}});
    let mut result = call.clone();
    result["tool_response"] = json!({"stdout": "made", "stderr": ""});
    let agent = json!({"agent_id": "a0000000000000001", "agent_type": "reviewer"});
    let points = [
        ("PreToolUse", call),
        ("PostToolUse", result),
        ("SubagentStart", agent),
    ];
    let mut ways: Vec<Vec<By>> = vec![Vec::new()];
    for most in 1..=4 {
        let before: Vec<_> = (ways.iter())
            .filter(|ways| ways.len() == most - 1)
            .cloned()
            .collect();
        ways.extend(
            (before.iter())
                .flat_map(|ways| [By::Post, By::Key].map(|by| [&ways[..], &[by]].concat())),
        );
    }
    let start: Hook = (1, "SessionStart", json!({"source": "startup"}), By::Post);
    for (point, more) in &points {
        for ways in ways.iter().filter(|ways| ways.len() > 1) {
            let mut hooks: Vec<Hook> = vec![start.clone()];
            hooks.extend(
                [2, 4, 5, 6]
                    .into_iter()
                    .zip(ways)
                    .map(|(n, by)| (n, *point, more.clone(), *by)),
            );
            // By this one the session waits on where the drain comes to the first of the others alone.
            let other = json!({"tool_name": "Read", "tool_use_id": "t2", "tool_input": {}});
            hooks.insert(2, (3, "PreToolUse", other, By::Post));
            let (answers, log) = of(None, true, &hooks);
            // The drain comes to the first of them behind so many.
            for cut in 0..ways.len() {
                let mut day = Day::new(GIVES_UP, true);
                for (at, hook) in hooks.iter().enumerate() {
                    if cut > 0 && at == cut + 2 {
                        day.hands(2);
                    }
                    day.takes(hook);
                }
                assert_ne!(day.waiting(), 0, "the premise");
                day.goes_on();
                let what = format!("{point}, {ways:?}, cut behind {cut}: {RULES}");
                assert_eq!(day.answers, answers, "{what}");
                assert_eq!(day.log(), log, "{what}");
            }
        }
    }
}

impl Day {
    /// Posts the hook `point` of the session `secs` seconds after the start of the case, which is now, naming `process` as its
    /// harness.
    fn posts(&mut self, secs: u64, point: &str, more: &str, process: Option<&str>) {
        self.clock.set(at(secs * 1000));
        let seed = u8::try_from(secs % 251).expect("a small number");
        post_by(&mut self.hubbed, secs * 1000, seed, point, more, process);
        self.case.is_at_rest();
    }

    /// The tick of the ends.
    fn ticks(&mut self) {
        if let Some(waiting) = self.hubbed.hub.lose_gone() {
            self.hubbed.hub.lost(waiting.kept_now());
        }
    }

    /// The words with which a launch by a program that belongs to no session is refused, where it is.
    fn refuses(&self) -> Option<String> {
        let [launch, _] = self.refusals();
        launch
    }

    /// The same, and those with which the turn of steer on is, which any session may have sent as well.
    fn refusals(&self) -> [Option<String>; 2] {
        use hive_api::contract::door::Asked;
        let host = format!("127.0.0.1:{PORT}");
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", &self.hubbed.token),
        ];
        let of = |path: &str| {
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            let hub = &self.hubbed.hub;
            hub.asks_whose(&asked, b"").expect("it is asked");
            let refused = hub.not_the_persons(&asked, b"", Whose::NoSession)?;
            assert_eq!(refused.status, 422, "{path}");
            let said: Value = serde_json::from_slice(&refused.body).expect("a problem");
            Some(said["message"].as_str().expect("its words").to_owned())
        };
        ["/v1/sessions", crate::daemon::paths::STEER_ON].map(of)
    }

    /// The session, as the harness calls it to Hive.
    fn session() -> SessionId {
        let id = ExternalId::from_reported("s1").expect("an id");
        let harness = hive_claude::adapter::declaration().harness;
        SessionId::derived(&harness, None, &id)
    }
}

/// A call of the session, by which it goes on.
fn call(n: u32) -> String {
    format!(r#","tool_name":"Read","tool_use_id":"toolu_{n}","tool_input":{{}}"#)
}

/// A session that waits may have sent a command that is for the person alone as any other may, though the log holds nothing of
/// it. So the command is refused while nobody knows its harness, and taken once a hook names that, once it is gone and once the
/// session ended, also behind a start of the daemon. The measure is a session in a folder that answers.
#[test]
fn a_session_that_waits_counts_among_those_that_run() {
    let of = |does: Option<Does>, comes_back: bool, first: Option<&str>| {
        let system = Arc::new(Harness(AtomicBool::new(false)));
        let home = Home::new("hub-waited-runs").expect("a home");
        let mut day = Day::over(home, (does, false), Vec::new(), T0);
        starts_again(&day.hubbed, &day.home, &system, &day.clock);
        let mut said = Vec::new();
        let mut tells = |day: &Day, what: &'static str| {
            said.push((what, day.refusals().map(|words| words.is_some())));
        };
        tells(&day, "nothing runs");
        // The process that the third names runs no more as its hook comes.
        let is_gone = first == Some("43");
        let source = if is_gone { "resume" } else { "startup" };
        system.0.store(is_gone, Ordering::SeqCst);
        let more = format!(r#","source":"{source}""#);
        day.posts(1, "SessionStart", &more, first);
        system.0.store(false, Ordering::SeqCst);
        tells(&day, "it started");
        day.ticks();
        tells(&day, "a tick knows no more");
        day = day.starts_again(&system);
        tells(&day, "a start knows no more");
        day.posts(2, "PreToolUse", &call(1), Some("41"));
        tells(&day, "a hook names its harness");
        day.ticks();
        tells(&day, "its harness runs");
        day = day.starts_again(&system);
        tells(&day, "its harness runs, behind a start");
        if comes_back {
            // What it named while it waited is known on as it goes to the log.
            day.does = None;
            day.goes_on();
            tells(&day, "its harness runs, and the folder answers");
            day.ticks();
            tells(&day, "its harness runs, and the folder answered a tick ago");
            day = day.starts_again(&system);
            tells(
                &day,
                "its harness runs, and the folder answered, behind a start",
            );
        }
        system.0.store(true, Ordering::SeqCst);
        for _ in 0..3 {
            day.ticks();
        }
        tells(&day, "its harness is gone");
        day.ticks();
        tells(&day, "its harness is gone still");
        day.posts(3, "PreToolUse", &call(2), None);
        tells(&day, "it went on, in a harness that nobody names");
        for _ in 0..3 {
            day.ticks();
        }
        tells(&day, "it went on, and ticks know no more");
        system.0.store(false, Ordering::SeqCst);
        day.posts(4, "PreToolUse", &call(3), Some("42"));
        tells(&day, "another harness is named");
        system.0.store(true, Ordering::SeqCst);
        for _ in 0..3 {
            day.ticks();
        }
        tells(&day, "that one is gone too");
        day.posts(5, "PreToolUse", &call(4), None);
        tells(&day, "it goes on");
        day.posts(6, "SessionEnd", r#","reason":"other""#, None);
        tells(&day, "it ended");
        day.ticks();
        tells(&day, "it ended a tick ago");
        day = day.starts_again(&system);
        tells(&day, "it ended, behind a start");
        day.posts(7, "SessionStart", r#","source":"resume""#, None);
        tells(&day, "it is taken up again");
        assert_eq!(day.waiting() > 0, day.does.is_some(), "the premise");
        said
    };
    for comes_back in [false, true] {
        for first in [None, Some("41"), Some("43")] {
            let said = of(None, comes_back, first);
            assert_eq!(said[1].1, [first != Some("41"); 2], "the premise");
            assert_eq!(of(GIVES_UP, comes_back, first), said, "{first:?}: {RULES}");
        }
    }
}

/// Of a session that waits for its folder the log holds nothing, or not what it did last where a part of it went there already.
/// The word of the person that it is over is not taken then, and it is on no list of those that it would be taken of. Once the
/// log holds all of it, it is.
#[test]
fn of_a_session_that_waits_the_person_does_not_say_that_it_is_over() {
    for handed in [0, 1] {
        let mut day = Day::new(GIVES_UP, false);
        day.posts(1, "SessionStart", r#","source":"startup""#, None);
        day.posts(2, "PreToolUse", &call(1), None);
        if handed > 0 {
            day.hands(handed);
        }
        let logged = of_kind(&day.hubbed, "session.started").len();
        assert_eq!((day.waiting(), logged), (2 - handed, handed), "the premise");
        let (status, words) = super::over::says(&mut day.hubbed, Day::session());
        assert_eq!(status, 422, "{handed}: {words}");
        assert!(words.contains("waits for its folder"), "{words}");
        assert_eq!(super::over::listed(&mut day.hubbed).sessions, []);
        assert_eq!(of_kind(&day.hubbed, "session.ended"), [] as [Value; 0]);
        day.goes_on();
        assert_eq!(super::over::listed(&mut day.hubbed).sessions.len(), 1);
        let (status, words) = super::over::says(&mut day.hubbed, Day::session());
        assert_eq!(status, 200, "{handed}: {words}");
        assert_eq!(day.refuses(), None, "{handed}");
    }
}

/// A record of a live process names the harness of a session that waits as that of any other. One of a process that is gone says
/// nothing of a session that went on in a harness which nobody names.
#[test]
fn a_record_of_the_harness_tells_of_a_session_that_waits() {
    let of = |does: Option<Does>, is_gone: bool, source: &str| {
        let system = Arc::new(Harness(AtomicBool::new(is_gone)));
        let mut day = Day::new(does, false);
        starts_again(&day.hubbed, &day.home, &system, &day.clock);
        let more = format!(r#","source":"{source}""#);
        day.posts(1, "SessionStart", &more, None);
        let mut runs = Vec::new();
        for is_read in [false, true] {
            if is_read {
                day.hubbed.hub.looked(with_a_record_of(41, &day.clock));
            }
            for _ in 0..4 {
                day.ticks();
            }
            runs.push(day.refusals().map(|words| words.is_some()));
        }
        assert_eq!(day.waiting() > 0, does.is_some(), "the premise");
        runs
    };
    for (is_gone, source, runs) in [(false, "startup", false), (true, "resume", true)] {
        let said = of(None, is_gone, source);
        assert_eq!(said, [[true; 2], [runs; 2]], "the premise, {source}");
        assert_eq!(of(GIVES_UP, is_gone, source), said, "{source}: {RULES}");
    }
}

/// What a look of the importer brings where the harness left one record: that its process `pid` runs the session.
fn with_a_record_of(pid: u32, clock: &SimulatedClock) -> crate::daemon::quiet::Look {
    let record = hive_claude::sessions::Record {
        pid,
        session: ExternalId::from_reported("s1").expect("an id"),
        proc_start: 1,
        domain: format!("{}:sample-node", hive_claude::sessions::SYSTEM),
        folder: None,
        version: None,
        updated_ms: Some(i64::try_from(T0 + 1_500).expect("a time")),
    };
    crate::daemon::quiet::Look {
        harness: "claude-code".to_owned(),
        grown: BTreeSet::new(),
        found: BTreeSet::new(),
        left: BTreeSet::new(),
        began: clock.now(),
        ended: clock.now(),
        whole: true,
        is_cut: false,
        records: hive_claude::sessions::Read {
            records: vec![record],
            ..hive_claude::sessions::Read::default()
        },
    }
}

/// A harness goes on in another session, as after `/clear`. The end of the one before waits, and what the process sends then is of
/// the other alone.
#[test]
fn a_session_whose_end_waits_is_not_the_one_that_its_harness_runs() {
    let of = |does: Option<Does>| {
        let mut day = Day::new(does, false);
        let system = Arc::new(Harness(AtomicBool::new(false)));
        starts_again(&day.hubbed, &day.home, &system, &day.clock);
        day.posts(1, "SessionStart", r#","source":"startup""#, Some("41"));
        day.posts(2, "SessionEnd", r#","reason":"clear""#, Some("41"));
        day.case.disk.turns(SHOP, None);
        day.case.passes_by(AGAIN);
        day.looks();
        let more = r#","source":"clear""#;
        post_of(
            "s2",
            &mut day.hubbed,
            3_000,
            3,
            "SessionStart",
            more,
            Some("41"),
        );
        assert_eq!(
            day.waiting(),
            if does.is_some() { 2 } else { 0 },
            "the premise"
        );
        day.hubbed.hub.live_in(41)
    };
    let runs = of(None);
    assert_eq!(runs.len(), 1, "the premise");
    assert_eq!(of(GIVES_UP), runs, "Hub::live_in: {RULES}");
}

/// The system started again since a session that waits was heard last, so nothing of it runs.
#[test]
fn a_session_that_waits_and_ended_with_the_system_runs_no_more() {
    let of = |does: Option<Does>| {
        let mut day = Day::new(does, false);
        day.posts(1, "SessionStart", r#","source":"startup""#, None);
        day.clock.set(at(100_000));
        [99_500, 50_000].map(|ago| {
            // The daemon starts with the system, or behind it.
            let home = day.home.folder();
            let system = StartedAgo::of(Some(ago));
            let (said, _lines) = crate::daemon::diagnostics::Diagnostics::new();
            let system = (system as Arc<dyn Processes>, None);
            let clock = &*day.clock;
            *day.hubbed.hub.watched() = Watched::kept_in(home, system, clock, &said);
            day.refuses().is_some()
        })
    };
    assert_eq!(of(None), [true, false], "the premise");
    assert_eq!(
        of(GIVES_UP),
        [true, false],
        "Hub::may_have_sent_it: {RULES}"
    );
}

/// The ticks found the harness of a session gone that waits, and the clock of the machine is set back. Then the person takes the session
/// up again in a harness that nobody names. Its last hook has an older stamp than one before, and it counts among those that run all the
/// same: a launch may come from it.
#[test]
fn a_session_that_is_taken_up_again_behind_a_clock_set_back_may_run() {
    let system = Arc::new(Harness(AtomicBool::new(false)));
    let mut day = Day::new(GIVES_UP, false);
    starts_again(&day.hubbed, &day.home, &system, &day.clock);
    day.posts(1, "SessionStart", r#","source":"startup""#, Some("41"));
    day.posts(5, "PreToolUse", &call(1), Some("41"));
    system.0.store(true, Ordering::SeqCst);
    for _ in 0..3 {
        day.ticks();
    }
    assert_eq!(day.refusals(), [None, None], "the premise");
    day.posts(4, "SessionStart", r#","source":"resume""#, None);
    let is_refused = |day: &Day| day.refusals().map(|words| words.is_some());
    assert_eq!(is_refused(&day), [true; 2], "Hub::waiting_live: {RULES}");
    day.ticks();
    assert_eq!(is_refused(&day), [true; 2], "Hub::waiting_gone: {RULES}");
}

/// A tick finds a session over, whose end waits. Before the job of the tick runs, the session is taken up again in a harness that
/// its hook names. The daemon knows that one on.
#[test]
fn a_session_that_waits_is_taken_up_again_while_a_tick_lets_go_of_it() {
    let of = |does: Option<Does>| {
        let mut day = Day::new(does, false);
        let system = Arc::new(Harness(AtomicBool::new(false)));
        starts_again(&day.hubbed, &day.home, &system, &day.clock);
        day.posts(1, "SessionStart", r#","source":"startup""#, Some("41"));
        day.posts(2, "SessionEnd", r#","reason":"other""#, Some("41"));
        let queue = Queue::under(&mut day.hubbed);
        let stamp = format!("{}.{}", T0 + 3_000, "03".repeat(16));
        let host = format!("127.0.0.1:{PORT}");
        let input = json!({"hook_event_name": "SessionStart", "session_id": "s1", "source": "resume", "cwd": SHOP});
        let served = day.hubbed.hub.serve(&Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &day.hubbed.token),
                (STAMP, &stamp),
                (HARNESS_PROCESS, "42"),
            ],
            body: input.to_string().as_bytes(),
        });
        let Served::Waits(hook) = served else {
            panic!("the hook is a job of the writer");
        };
        let tick = day.hubbed.hub.lose_gone().expect("the tick has a job");
        queue.holds_no_more();
        assert_eq!(day.hubbed.hub.answer_kept(hook.kept_now()).status, 200);
        day.hubbed.hub.lost(tick.kept_now());
        assert_eq!(
            day.waiting(),
            if does.is_some() { 3 } else { 0 },
            "the premise"
        );
        day.refusals()
    };
    assert_eq!(of(None), [None, None], "the premise");
    assert_eq!(of(GIVES_UP), [None, None], "Hub::lose_gone: {RULES}");
}

/// Nobody knows the run of a session that waits, so the budget of any run may hold its work. A command that sets one is refused as
/// a launch is.
#[test]
fn a_session_that_waits_may_be_one_whose_work_a_budget_holds() {
    use crate::daemon::inbox::sender::Persons;
    use hive_api::contract::budgets::BudgetOf;

    let mut day = Day::new(None, false);
    day.posts(1, "SessionStart", r#","source":"startup""#, None);
    day.posts(2, "SessionEnd", r#","reason":"other""#, None);
    let run = of_kind(&day.hubbed, "run.started")[0]["run"].clone();
    let run = run.as_str().expect("the run").parse().expect("an id");
    let mut next = Day::over(day.home, (GIVES_UP, false), day.hubbed.texts(), T0);
    let holds_up = |day: &Day| {
        let budget = Persons::Budget(Some(BudgetOf::Run { run }));
        day.hubbed
            .hub
            .unheld(budget)
            .expect("the log holds the run")
    };
    assert_eq!(holds_up(&next), [], "the premise");
    let start = |name: &str, seed, hubbed: &mut Hubbed| {
        let more = r#","source":"startup","reason":"other""#;
        post_of("s2", hubbed, 3_000, seed, name, more, None);
    };
    start("SessionStart", 3, &mut next.hubbed);
    next.case.is_at_rest();
    assert_eq!(next.waiting(), 1, "the premise");
    assert_eq!(
        holds_up(&next).len(),
        1,
        "Hub::held_by in crates/hive/src/daemon/hub.rs"
    );
    start("SessionEnd", 4, &mut next.hubbed);
    assert_eq!(holds_up(&next), [], "it ended");
}

/// A drive may be away for days, so a session that waits for a folder on it counts for an hour after its last hook, and no
/// longer. A hook more has it count again.
#[test]
fn a_session_that_waits_and_is_quiet_for_an_hour_runs_no_more() {
    const HOUR: u64 = 60 * 60;
    let system = Arc::new(Harness(AtomicBool::new(false)));
    let mut day = Day::new(GIVES_UP, false);
    day.posts(1, "SessionStart", r#","source":"startup""#, None);
    day.posts(5, "PreToolUse", &call(5), None);
    for (secs, counts) in [
        (5, true),
        (4 + HOUR, true),
        (5 + HOUR, false),
        (9 * HOUR, false),
    ] {
        day.clock.set(at(secs * 1000));
        assert_eq!(day.refuses().is_some(), counts, "{secs} s: {RULES}");
        day = day.starts_again(&system);
        assert_eq!(
            day.refuses().is_some(),
            counts,
            "{secs} s, a start: {RULES}"
        );
    }
    day.posts(9 * HOUR, "PreToolUse", &call(6), None);
    assert!(day.refuses().is_some(), "{RULES}");
}

/// The folder of a session that waits holds a value of the vault in its name. Whoever is refused reads it as the log will name it, and
/// reads no name while the vault cannot be asked.
#[test]
fn a_refusal_names_a_folder_as_the_log_does() {
    let folder = format!("/work/{VALUE}/shop");
    let mut day = Day::new(None, false);
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
    day.hubbed.hub.guarded_by(sanitizer.clone(), guards);
    day.case.writes(&format!("{folder}/file"), "1");
    day.case.disk.turns(&folder, GIVES_UP);
    let looks = json!({"cwd": folder}).to_string();
    day.hubbed.hub.doors().looks(looks.as_bytes());
    day.case.is_at_rest();
    let start = json!({"source": "startup", "cwd": folder});
    day.takes(&(1, "SessionStart", start, By::Post));
    assert_eq!(day.waiting(), 1, "the premise");
    let session = Day::session().to_string();
    let says = |day: &Day| day.refusals().map(|words| words.expect("it is refused"));
    for words in says(&day) {
        assert!(
            words.contains(&format!("The session {session} started in /work/"))
                && words.contains(HANDLE)
                && !words.contains(VALUE),
            "{words}: {RULES}"
        );
    }
    told.closes(Some("the key is out of reach"));
    told.guards(&[(HANDLE, VALUE), ("vault:acme/other", "another planted 02")]);
    sanitizer.ready();
    for words in says(&day) {
        assert!(
            words.contains(&format!(
                "The session {session} started in a folder which gives no answer now"
            )) && !words.contains("/work/")
                && !words.contains(VALUE),
            "{words}: {RULES}"
        );
    }
}

/// No list shows a session that waits, so the refusal says what the person can look at: its folder, or the file of it that does
/// not read. Such a one counts for as long as that file does not read, since nobody knows whether it ended.
#[test]
fn a_refusal_says_which_folder_or_which_file_holds_the_session() {
    let system = Arc::new(Harness(AtomicBool::new(false)));
    let mut day = Day::new(GIVES_UP, false);
    day.posts(1, "SessionStart", r#","source":"startup""#, None);
    let session = Day::session().to_string();
    let words = day.refuses().expect("it is refused");
    assert!(
        words.contains(&session) && words.contains(SHOP),
        "{words}: {RULES}"
    );
    day.posts(2, "SessionEnd", r#","reason":"other""#, None);
    assert_eq!(day.refuses(), None, "it ended: {RULES}");

    let folder = day
        .home
        .folder()
        .join("spool")
        .join("claude-code")
        .join("waits");
    let file = folder.join(format!("{session}.log"));
    let aside = day.home.folder().join("aside");
    std::fs::rename(&file, &aside).expect("it is away");
    std::fs::create_dir(&file).expect("a folder in its place");
    let (does, home) = (day.does, day.home);
    let case = Case::with([SHOP]);
    case.disk.turns(SHOP, does);
    drop(day.hubbed);
    let (mut hubbed, clock) = hubbed(true, None);
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}: {RULES}");
    hubbed.hub.go_by(&case.picture, waits);
    let mut day = Day {
        hubbed,
        clock,
        case,
        answers: Vec::new(),
        does,
        launched: false,
        home,
        key: String::new(),
    };
    starts_again(&day.hubbed, &day.home, &system, &day.clock);
    day.clock.set(at(48 * 60 * 60 * 1000));
    for _ in 0..3 {
        let words = day.refuses().expect("nobody knows whether it runs");
        let names = [session.as_str(), &file.display().to_string()];
        assert!(
            names.iter().all(|name| words.contains(name)),
            "{words}: {RULES}"
        );
        day.ticks();
    }
    std::fs::remove_dir(&file).expect("it is removed");
    std::fs::rename(&aside, &file).expect("it is back");
    let waits = day.hubbed.hub.waits().expect("the sessions that wait");
    assert_eq!(held(&waits).reads_again(), [""; 0]);
    assert_eq!(day.refuses(), None, "its end is known again: {RULES}");
}

/// What is kept of a session that ended does not read: somebody may have taken it up, and the log does not say so yet.
/// So the judgement whether Hive may go on with it is told.
#[test]
fn a_session_of_which_something_is_kept_that_does_not_read_is_said_to_wait() {
    let mut day = Day::new(None, false);
    day.posts(1, "SessionStart", r#","source":"startup""#, None);
    day.posts(2, "SessionEnd", r#","reason":"prompt_input_exit""#, None);
    let waits = |day: &Day| {
        let facts = day.hubbed.hub.facts_of(Day::session()).expect("it started");
        (facts.waits, facts.end.is_some())
    };
    assert_eq!(waits(&day), (false, true), "the premise");
    let folder = day.home.folder().join("spool").join("claude-code");
    let file = folder.join("waits").join(format!("{}.log", Day::session()));
    std::fs::create_dir_all(&file).expect("a folder in the place of its file");
    let (kept, lines) = Waits::open(day.home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}");
    day.hubbed.hub.go_by(&day.case.picture, kept);
    assert_eq!(waits(&day), (true, true), "Hub::facts_of: {RULES}");
}
