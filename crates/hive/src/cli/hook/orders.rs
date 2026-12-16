//! The closings of the adapter of Claude Code hold whatever the order in which the hooks of one
//! turn reach the daemon. Each case below is the hooks of one turn in the order of the harness,
//! each with its stamp. The test plays a case through the hub in every order of arrival, with the
//! same stamps, and holds the log that the store keeps of each order to the log of the harness's
//! order, but for the time of an event where the time alone differs. In every order of every case
//! the projection of what stands open, the writer's view of it and a rebuild of it from the log
//! agree, and one log gives one projection.
//!
//! A `PreToolUse` that reaches Hive after the `Interrupt` of its turn is closed as that interrupt
//! closed what stood at it, since the daemon takes the input of the end again after it (the module
//! doc of the hub of the daemon, The ends taken again), so the call that the person refused keeps
//! the log of the harness's order in every order. A `PreToolUse` taken again after the
//! `Interrupt` that refused its call, as from the spool of a shim whose answer came late, leaves
//! the log of one take. The cases of the known limits of the closings (the module doc of the hooks
//! of `hive-claude`, The closings) are played for the views alone: a call of the same tool beside
//! the call that the person refused at such an interrupt, whose end reaches Hive after the
//! interrupt, a tie of one millisecond between the end of a call and an interrupt, and a
//! `PreToolUse` that reaches Hive after the end of its session.
//!
//! The cases of the fake harness of the test kit are played as well, each in the order of arrival
//! that the kit gives where the points that the harness fires side by side arrive the other way
//! round, with the stamps in the order in which they were fired: among them an `Interrupt` that
//! arrives after the prompt of the task notification that followed it, and after the prompt and
//! the end of the turn that the harness started beside it. Each keeps the log of the harness's
//! order.

use std::collections::{BTreeMap, BTreeSet};

use hive_testkit::fake::claude::case::{Case as KitCase, Fired, Order, Run, Start};

use crate::daemon::hub::testing::{Hubbed, hub_with};
use crate::daemon::hub::{Given, Hub};
use crate::daemon::open::Outstanding;
use crate::daemon::stamp::STAMP;

/// The time of the start of a case, in milliseconds since the epoch.
const T0: u64 = 1_893_484_800_000;

fn hubbed() -> Hubbed {
    hub_with(7, |parts, token| {
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    })
}

/// Posts `hook` stamped `ms` after the start of the case, with a seed of its own.
fn post(hubbed: &mut Hubbed, ms: u64, seed: u8, hook: &str) {
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let token = hubbed.token.clone();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &[(STAMP, stamp.as_str())],
        hook.as_bytes(),
    );
    assert_eq!(answer.status, 200, "{hook}");
}

fn hook(point: &str, more: &str) -> String {
    format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
    )
}

fn pre(tool: &str, call: &str) -> String {
    hook(
        "PreToolUse",
        &format!(r#","tool_name":"{tool}","tool_use_id":"{call}","tool_input":{{}}"#),
    )
}

fn worker_pre(tool: &str, call: &str) -> String {
    hook(
        "PreToolUse",
        &format!(
            r#","tool_name":"{tool}","tool_use_id":"{call}","tool_input":{{}},"agent_id":"a0000000000000001","agent_type":"Explore""#
        ),
    )
}

fn asked(tool: &str) -> String {
    hook(
        "PermissionRequest",
        &format!(r#","tool_name":"{tool}","tool_input":{{}}"#),
    )
}

fn post_tool(tool: &str, call: &str) -> String {
    hook(
        "PostToolUse",
        &format!(
            r#","tool_name":"{tool}","tool_use_id":"{call}","tool_input":{{}},"tool_response":{{}},"duration_ms":5"#
        ),
    )
}

fn failure(tool: &str, call: &str, interrupt: bool) -> String {
    hook(
        "PostToolUseFailure",
        &format!(
            r#","tool_name":"{tool}","tool_use_id":"{call}","tool_input":{{}},"is_interrupt":{interrupt},"duration_ms":5"#
        ),
    )
}

fn denied(tool: &str, call: &str) -> String {
    hook(
        "PermissionDenied",
        &format!(r#","tool_name":"{tool}","tool_use_id":"{call}","tool_input":{{}}"#),
    )
}

fn stop() -> String {
    hook("Stop", r#","stop_hook_active":false"#)
}

fn stop_failure() -> String {
    hook("StopFailure", r#","error":"rate_limit""#)
}

fn interrupt(reason: &str) -> String {
    hook(
        "Interrupt",
        &format!(r#","source":"user","reason":"{reason}""#),
    )
}

fn session_end() -> String {
    hook("SessionEnd", r#","reason":"prompt_input_exit""#)
}

/// Every order of `n` hooks, each an order of their indices.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for rest in orders(n - 1) {
        for at in 0..=rest.len() {
            let mut one = rest.clone();
            one.insert(at, n - 1);
            out.push(one);
        }
    }
    out
}

/// The log of an order, each event with its time and without it, as the text of its JSON.
#[derive(PartialEq, Eq, Debug)]
struct Kept {
    /// The texts of the events, as the store keeps them.
    texts: BTreeSet<String>,
    /// The same texts, each without its time.
    timeless: BTreeSet<String>,
}

impl Kept {
    fn of(texts: Vec<String>) -> Self {
        let timeless = texts
            .iter()
            .map(|text| {
                let mut event: serde_json::Value =
                    serde_json::from_str(text).expect("an event of the log reads");
                if let Some(fields) = event.as_object_mut() {
                    fields.remove("at");
                }
                event.to_string()
            })
            .collect();
        Self {
            texts: texts.into_iter().collect(),
            timeless,
        }
    }
}

/// What one order of a case leaves: its log, and the projection of what stands open live, in the
/// writer's view, and rebuilt from the log.
struct Played {
    kept: Kept,
    live: Outstanding,
    writer: Outstanding,
    rebuilt: Outstanding,
}

/// Plays the hooks of `case` in `order` after the start of the session and its prompt.
fn play(case: &[(u64, String)], order: &[usize]) -> Played {
    let mut hubbed = hubbed();
    post(
        &mut hubbed,
        0,
        1,
        r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#,
    );
    post(
        &mut hubbed,
        10,
        2,
        &hook("UserPromptSubmit", r#","prompt":"x""#),
    );
    for at in order {
        let (ms, input) = &case[*at];
        let seed = u8::try_from(*at + 3).expect("a case holds few hooks");
        post(&mut hubbed, *ms, seed, input);
    }
    let kept = Kept::of(hubbed.texts());
    // The writer's view takes the last job at the start of the next: a hook of another session.
    post(
        &mut hubbed,
        5_000,
        200,
        r#"{"hook_event_name":"SessionStart","session_id":"s2","cwd":"/work/shop","source":"startup"}"#,
    );
    let [live, writer, rebuilt] = hubbed.outstanding();
    Played {
        kept,
        live,
        writer,
        rebuilt,
    }
}

/// A case: its name, what it is held to, and its hooks in the order of the harness, each with the
/// milliseconds of its stamp after the start.
type Case = (&'static str, Held, Vec<(u64, String)>);

/// What a case is held to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// The log of every order is that of the harness's order but for times.
    Log,
    /// The views agree in every order, and the log is a known limit.
    Views,
}

/// The orders of a case whose log differs from that of the harness's order beyond times, each with
/// what only the harness's log holds and what only its own holds, without times.
fn play_every_order(name: &str, case: &[(u64, String)], held: Held) -> Vec<String> {
    let harness: Vec<usize> = (0..case.len()).collect();
    let first = play(case, &harness);
    let mut differ = Vec::new();
    let mut logs: BTreeMap<BTreeSet<String>, Outstanding> = BTreeMap::new();
    for order in orders(case.len()) {
        let played = play(case, &order);
        assert_eq!(
            played.live, played.writer,
            "{name} in the order {order:?}: the projection and the writer's view agree"
        );
        assert_eq!(
            played.live, played.rebuilt,
            "{name} in the order {order:?}: the projection is that of a rebuild"
        );
        let one = logs
            .entry(played.kept.texts.clone())
            .or_insert_with(|| played.rebuilt.clone());
        assert_eq!(
            *one, played.rebuilt,
            "{name} in the order {order:?}: one log gives one projection"
        );
        if held == Held::Log && played.kept.timeless != first.kept.timeless {
            let only_harness: Vec<_> = first
                .kept
                .timeless
                .difference(&played.kept.timeless)
                .collect();
            let only_this: Vec<_> = played
                .kept
                .timeless
                .difference(&first.kept.timeless)
                .collect();
            differ.push(format!(
                "{name} in the order {order:?}: only the harness's order holds {only_harness:#?}, \
                 and only this order {only_this:#?}"
            ));
        }
    }
    differ
}

/// Each case of the hooks of one turn, played in every order of arrival, keeps the log of the
/// harness's order but for times (the module doc).
#[test]
fn the_closings_hold_whatever_the_order_in_which_the_hooks_of_a_turn_come() {
    let cases: Vec<Case> = vec![
        (
            "a call that ran, then Stop",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, post_tool("Bash", "toolu_A")),
                (300, stop()),
            ],
        ),
        (
            "a request that nobody answered, then Stop",
            Held::Log,
            vec![
                (100, pre("Write", "toolu_A")),
                (200, asked("Write")),
                (300, stop()),
            ],
        ),
        (
            "a call refused by the person",
            Held::Log,
            vec![
                (100, pre("Write", "toolu_A")),
                (200, asked("Write")),
                (300, interrupt("permission_denied")),
            ],
        ),
        (
            "a running call interrupted",
            Held::Log,
            vec![(100, pre("Bash", "toolu_A")), (300, interrupt("user"))],
        ),
        (
            "a failure at an interrupt, then Interrupt",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, failure("Bash", "toolu_A", true)),
                (300, interrupt("user")),
            ],
        ),
        (
            "a call refused with no question, then Stop",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, denied("Bash", "toolu_A")),
                (300, stop()),
            ],
        ),
        (
            "a call that ran, then StopFailure",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, post_tool("Bash", "toolu_A")),
                (300, stop_failure()),
            ],
        ),
        (
            "two calls of one tool, the earlier refused by the person",
            Held::Views,
            vec![
                (100, pre("Read", "toolu_A")),
                (110, pre("Read", "toolu_B")),
                (200, asked("Read")),
                (250, post_tool("Read", "toolu_B")),
                (300, interrupt("permission_denied")),
            ],
        ),
        (
            "two calls of one tool, the later refused by the person",
            Held::Views,
            vec![
                (100, pre("Read", "toolu_A")),
                (110, pre("Read", "toolu_B")),
                (200, asked("Read")),
                (250, post_tool("Read", "toolu_A")),
                (300, interrupt("permission_denied")),
            ],
        ),
        (
            "a turn with a further end, each closing a call",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, stop()),
                (300, pre("Bash", "toolu_B")),
                (400, stop()),
            ],
        ),
        (
            "a turn with a further end, each after a call that ran",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (150, post_tool("Bash", "toolu_A")),
                (200, stop()),
                (300, pre("Bash", "toolu_B")),
                (350, post_tool("Bash", "toolu_B")),
                (400, stop()),
            ],
        ),
        (
            "a turn with a further end, a call refused before it and one that ran after",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (200, stop()),
                (300, pre("Bash", "toolu_B")),
                (350, post_tool("Bash", "toolu_B")),
                (400, stop()),
            ],
        ),
        (
            "a call of a worker beside Stop",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (150, worker_pre("Glob", "toolu_W")),
                (300, stop()),
            ],
        ),
        (
            "the end of a call and an interrupt in one millisecond",
            Held::Views,
            vec![
                (100, pre("Bash", "toolu_A")),
                (300, post_tool("Bash", "toolu_A")),
                (300, interrupt("user")),
            ],
        ),
        (
            "the end of a call and Stop in one millisecond",
            Held::Log,
            vec![
                (100, pre("Bash", "toolu_A")),
                (300, post_tool("Bash", "toolu_A")),
                (300, stop()),
            ],
        ),
        (
            "a call refused at Stop before the end of its session",
            Held::Views,
            vec![
                (100, pre("Bash", "toolu_A")),
                (300, stop()),
                (400, session_end()),
            ],
        ),
    ];
    let mut differ = Vec::new();
    for (name, held, case) in &cases {
        differ.extend(play_every_order(name, case, *held));
    }
    assert!(
        differ.is_empty(),
        "{} orders keep another log than the harness's order beyond times; the first: {:#?}",
        differ.len(),
        differ.iter().take(3).collect::<Vec<_>>()
    );
}

/// The `PreToolUse` of the call that the person refused, which the daemon took and its shim spooled
/// as well, taken again after the `Interrupt` that refused the call, as the drain before the end
/// of the turn or of the session takes it: the log holds the call `refused` and the decision
/// `deny`, in both orders of the arrival of the request and the `Interrupt`, as where nothing
/// came again (`daemon/taken.rs`).
#[test]
fn a_call_refused_by_the_person_taken_again_after_the_interrupt_stays_refused() {
    let case = [
        (100, pre("Write", "toolu_A")),
        (200, asked("Write")),
        (300, interrupt("permission_denied")),
    ];
    for order in [[0, 1, 2], [0, 2, 1]] {
        let once = play(&case, &order).kept;
        let mut hubbed = hubbed();
        post(
            &mut hubbed,
            0,
            1,
            r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#,
        );
        post(
            &mut hubbed,
            10,
            2,
            &hook("UserPromptSubmit", r#","prompt":"x""#),
        );
        for at in order {
            let (ms, input) = &case[at];
            let seed = u8::try_from(at + 3).expect("a case holds few hooks");
            post(&mut hubbed, *ms, seed, input);
        }
        let (ms, input) = &case[0];
        post(&mut hubbed, *ms, 3, input);
        let twice = Kept::of(hubbed.texts());
        let says = |kept: &Kept, kind: &str, word: &str| {
            kept.texts
                .iter()
                .any(|text| text.contains(&format!("\"kind\":\"{kind}\"")) && text.contains(word))
        };
        assert!(
            says(&once, "tool.finished", "\"refused\"")
                && says(&once, "permission.decided", "\"deny\""),
            "in the order {order:?} one take refuses the call: {:#?}",
            once.texts
        );
        assert!(
            twice == once,
            "in the order {order:?} the PreToolUse taken again after the Interrupt leaves the log of one take: only one take holds {:#?}, and only two {:#?}",
            once.texts.difference(&twice.texts).collect::<Vec<_>>(),
            twice.texts.difference(&once.texts).collect::<Vec<_>>()
        );
    }
}

/// The points of `case` of the fake harness in `order`, each with the stamp of its time: a tenth of
/// a second after the point before it, with a seed of its own.
fn points_of(case: KitCase, order: Order) -> Vec<(String, Fired)> {
    let mut run = Run::at("s-late", Start::New, false, "/work/shop", "/config");
    run.order = order;
    let mut points = Vec::new();
    for beat in case.beats(&run) {
        for fired in beat.arriving() {
            let n = u64::try_from(points.len()).expect("a case holds few points") + 1;
            let seed = format!("{:02x}", n % 256).repeat(16);
            points.push((format!("{}.{seed}", T0 + 100 * n), fired.clone()));
        }
    }
    points
}

/// The log that the points give in the order of `arrival`, each point by its index.
fn log_of(points: &[(String, Fired)], arrival: &[usize]) -> BTreeSet<String> {
    let mut hubbed = hubbed();
    let token = hubbed.token.clone();
    for at in arrival {
        let (stamp, fired) = &points[*at];
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(STAMP, stamp.as_str())],
            fired.input.as_bytes(),
        );
        assert_eq!(answer.status, 200, "{}", fired.input);
    }
    hubbed.texts().into_iter().collect()
}

/// The late first take (decision D59): in each case of the fake harness in which the person
/// refuses a call at its question, and in the case of a call that the person stops, in both orders
/// of the request and the `Interrupt`, a `PreToolUse` that reaches the daemon after any later point
/// of its session, the `Interrupt` among them, leaves the log of the harness's order: the call
/// `refused` with its `deny`, or `interrupted` at `stop`. The daemon takes the `Interrupt` again
/// after it (the module doc of the hub of the daemon, The ends taken again).
#[test]
fn a_pre_tool_use_that_comes_after_the_interrupt_of_its_turn_closes_as_the_interrupt_did() {
    let mut differ = Vec::new();
    for case in [
        KitCase::RefusedByPerson,
        KitCase::SkillRefused,
        KitCase::Interrupted,
    ] {
        for order in [Order::Harness, Order::Reversed] {
            let points = points_of(case, order);
            let named = |point: &str| {
                points
                    .iter()
                    .position(|(_, fired)| fired.point == point)
                    .unwrap_or_else(|| panic!("{case:?} fires {point}"))
            };
            let (pre, end) = (named("PreToolUse"), named("SessionEnd"));
            let harness: Vec<usize> = (0..points.len()).collect();
            let logged = log_of(&points, &harness);
            for later in pre + 1..end {
                let mut arrival: Vec<usize> =
                    harness.iter().copied().filter(|n| *n != pre).collect();
                let at = arrival
                    .iter()
                    .position(|n| *n == later)
                    .expect("the point is in the order");
                arrival.insert(at + 1, pre);
                let late = log_of(&points, &arrival);
                if late != logged {
                    differ.push(format!(
                        "{case:?} in the order {order:?}, the PreToolUse after {}: only the harness's order holds {:#?}, and only this order {:#?}",
                        points[later].1.point,
                        logged.difference(&late).collect::<Vec<_>>(),
                        late.difference(&logged).collect::<Vec<_>>()
                    ));
                }
            }
        }
    }
    assert!(
        differ.is_empty(),
        "{} late takes keep another log than the harness's order; the first: {:#?}",
        differ.len(),
        differ.iter().take(2).collect::<Vec<_>>()
    );
}

/// The points of `case` of the fake harness in the order in which they arrive in `order`, each
/// with the stamp of its time: the points are stamped in the order in which the harness fired
/// them, a tenth of a second apart, each with a seed of its own, since the shims of the points
/// that the harness fires side by side start in that order (decision D18).
fn arriving_of(case: KitCase, order: Order) -> Vec<(String, Fired)> {
    let mut run = Run::at("s-kit", Start::New, false, "/work/shop", "/config");
    run.order = order;
    let mut fired_so_far = 0_u64;
    let mut points = Vec::new();
    for beat in case.beats(&run) {
        let first = fired_so_far;
        fired_so_far += u64::try_from(beat.fired().len()).expect("a beat holds few points");
        for fired in beat.arriving() {
            let at = beat
                .fired()
                .iter()
                .position(|one| std::ptr::eq(one, fired))
                .expect("a point that arrives is one that fired");
            let n = first + u64::try_from(at).expect("a beat holds few points") + 1;
            let seed = format!("{:02x}", n % 256).repeat(16);
            points.push((format!("{}.{seed}", T0 + 100 * n), fired.clone()));
        }
    }
    points
}

/// Each case of the fake harness whose points that the harness fires side by side can arrive the
/// other way round keeps the log of the harness's order when they do: among them an `Interrupt`
/// that arrives after the prompt of the task notification that followed it, and after the prompt
/// and the end of the turn that the harness started beside it (decision D57).
#[test]
fn every_case_of_the_fake_harness_keeps_its_log_when_its_points_side_by_side_arrive_reversed() {
    let mut differ = Vec::new();
    let mut played = 0_usize;
    for case in KitCase::all() {
        let harness = arriving_of(case, Order::Harness);
        let reversed = arriving_of(case, Order::Reversed);
        if reversed == harness {
            continue;
        }
        played += 1;
        let all: Vec<usize> = (0..harness.len()).collect();
        let logged = log_of(&harness, &all);
        let arrived = log_of(&reversed, &all);
        if arrived != logged {
            differ.push(format!(
                "{}: only the harness's order holds {:#?}, and only the other {:#?}",
                case.name(),
                logged.difference(&arrived).collect::<Vec<_>>(),
                arrived.difference(&logged).collect::<Vec<_>>()
            ));
        }
    }
    assert!(played >= 2, "the kit plays its orders of arrival: {played}");
    assert!(
        differ.is_empty(),
        "{} cases keep another log where their points side by side arrive the other way round: {differ:#?}",
        differ.len()
    );
}
