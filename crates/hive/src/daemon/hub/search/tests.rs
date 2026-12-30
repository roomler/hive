//! The search on a hub: what passed while its sanitizer was closed is found once it opens, told once and ended
//! once, also where a daemon ends at any point of it, and the person is asked to rotate what was found. The
//! values are invented.

use std::num::NonZeroUsize;
use std::sync::{Arc, LazyLock, Mutex};

use hive_claude::adapter::ClaudeCode;
use hive_core::event::EventId;
use hive_core::id::{ProjectId, RANDOM_BYTES, RunId};
use hive_core::name::RunName;
use hive_core::strategy::examples;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Counts, Difference, MemoryStore, Page, Position, ReadError, Scope, StoreId, Stored, Writer as _,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::super::testing::{Hubbed, hub_with};
use super::super::{Given, NotWritten};
use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::listen::search_a_step;
use crate::daemon::stamp::STAMP;
use crate::daemon::to_rotate::ToRotate;
use crate::daemon::unsearched::{BEFORE, PAGE};
use crate::sanitizer::tests::{HANDLE, Told, VALUE, guarding};

/// A second secret, whose value reads as the name of a tool.
const TOOL: (&str, &str) = ("vault:acme/tool", "planted_tool_02");

/// A third, which the vault takes later.
const NEW: (&str, &str) = ("vault:acme/new", "planted_new_03");

const WHY: Option<&str> = Some("the key is out of reach");

/// A sanitizer that never had a value, and is closed.
fn closed() -> (HomeSanitizer, Arc<Told>) {
    let (sanitizer, told, _) = guarding();
    told.guards(&[]);
    told.closes(WHY);
    sanitizer.ready();
    (sanitizer, told)
}

/// The vault answers from now on, with the first two values.
fn opens(told: &Told) {
    told.closes(None);
    told.guards(&[(HANDLE, VALUE), TOOL]);
}

/// A hub of Claude Code over a store that holds `texts`, whose ids are drawn by `seed`: one over the log of another
/// draws none of its ids again. Its inbox raises its items where `steer` is on.
fn hubbed(seed: u64, texts: Vec<String>, guard: Option<HomeSanitizer>, steer: bool) -> Hubbed {
    hub_with(seed, move |mut parts, token| {
        parts.door.steer = steer;
        parts.adapters = vec![Arc::new(ClaudeCode::observing())];
        parts.store.append(texts).expect("the store takes the log");
        let token = Some(token);
        Hub::with(
            parts,
            Given {
                token,
                guard,
                ..Given::default()
            },
        )
    })
}

/// Posts the hook `point` of the session `s1` in the folder `cwd`, stamped `n` seconds after the start of the case.
fn post(hubbed: &mut Hubbed, n: u8, point: &str, cwd: &str, more: &Value) {
    let mut input = json!({
        "hook_event_name": point, "session_id": "s1", "prompt_id": "p1", "cwd": cwd,
    });
    for (key, value) in more.as_object().expect("an object") {
        input[key] = value.clone();
    }
    let at = 1_893_484_800_000 + u64::from(n) * 1_000;
    let stamp = format!("{at}.{}", format!("{n:02x}").repeat(16));
    let (tested, _) = hive_claude::versions::TESTED[0];
    let token = hubbed.token.clone();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &[(STAMP, &stamp), (HARNESS_VERSION, tested)],
        input.to_string().as_bytes(),
    );
    assert_eq!(answer.status, 200, "{input}");
}

/// A turn whose folder holds the first value and whose tool is the second.
fn turn(hubbed: &mut Hubbed) {
    let folder = format!("/srv/{VALUE}/shop");
    let started = json!({ "source": "startup" });
    post(hubbed, 1, "SessionStart", &folder, &started);
    let prompt = json!({ "prompt": "go on" });
    post(hubbed, 2, "UserPromptSubmit", &folder, &prompt);
    let tool = format!("mcp__{}__read", TOOL.1);
    let call = json!({ "tool_name": tool, "tool_use_id": "t1", "tool_input": {} });
    post(hubbed, 3, "PreToolUse", &folder, &call);
}

/// The text of the `n`th event of a log that something else wrote, whose folder holds `word`.
fn event(n: usize, word: &str) -> String {
    // All examples are made at once, which takes a while.
    static EXAMPLE: LazyLock<Value> = LazyLock::new(|| {
        let mut all = examples().into_iter();
        let example = all.find(|event| event.data.name() == "workspace.recorded");
        serde_json::to_value(example.expect("an example of every kind")).expect("JSON")
    });
    let mut event = EXAMPLE.clone();
    let at = Timestamp::from_unix_millis(i64::try_from(n).expect("a small number"));
    event["id"] = json!(EventId::new(at.expect("a time"), [9; RANDOM_BYTES]));
    event["data"]["folder"] = format!("/srv/{word}").into();
    event.to_string()
}

/// `many` such texts from the `n`th on, in which nothing stands.
fn plain(n: usize, many: usize) -> Vec<String> {
    (n..n + many).map(|n| event(n, "src")).collect()
}

/// One look of the socket: a step, and the end where the step reached the end of the log. It says whether another
/// follows, or `None` where there is nothing to search.
fn step(hubbed: &mut Hubbed) -> Option<bool> {
    let step = hubbed.hub.search()?.run();
    let goes_on = step.goes_on();
    Some(match hubbed.hub.searched(step) {
        Some(waiting) => hubbed.hub.search_ended(waiting.kept_now()),
        None => goes_on,
    })
}

/// Steps until none follows, and gives how many there were.
fn search(hubbed: &mut Hubbed) -> usize {
    let mut steps = 1;
    while step(hubbed).expect("there is something to search") {
        steps += 1;
        assert!(steps < 100, "the search ends");
    }
    steps
}

/// The events of the log, as JSON.
fn log(hubbed: &Hubbed) -> Vec<Value> {
    (hubbed.texts().iter())
        .map(|text| serde_json::from_str(text).expect("an event reads"))
        .collect()
}

/// What the log says of what passed unchecked and of the items about it, in its order: the event that tells of a
/// stretch, a secret with the place in the log of the event that holds it, an item with its secret, and the end of a
/// search with the place of the event that it ends, and its count.
fn told_of(hubbed: &Hubbed) -> Vec<String> {
    let log = log(hubbed);
    let place = |id: &Value| {
        let mut events = log.iter();
        events
            .position(|event| event["id"] == *id)
            .expect("the log holds it")
    };
    (log.iter())
        .filter_map(|event| {
            let data = &event["data"];
            let handle = |secret: &Value| secret["handle"].as_str().expect("a handle").to_owned();
            Some(match event["kind"].as_str().expect("a kind") {
                "secret.passed" if data["secret"].is_null() => "unchecked".to_owned(),
                "secret.passed" => {
                    assert_eq!(data["door"]["kind"], "stored");
                    format!("{} in {}", handle(&data["secret"]), place(&data["event"]))
                }
                "secret.searched" => {
                    let of = place(&data["passed"]);
                    format!("{of} ended with {}", data["found"])
                }
                "needs_you.raised" => format!("rotate {}", handle(&data["kind"]["secret"])),
                _ => return None,
            })
        })
        .collect()
}

/// The place in the log of the first event that holds `value`, as JSON writes it.
fn first(hubbed: &Hubbed, value: &str) -> usize {
    let value = serde_json::to_string(value).expect("JSON");
    let value = value.trim_matches('"');
    let texts = hubbed.texts();
    let mut texts = texts.iter();
    texts
        .position(|text| text.contains(value))
        .expect("the value passed")
}

/// A value in any name that a hook gives is found once the sanitizer opens, and the person is asked to rotate the
/// secret in the session in which it passed. Neither what is written of it nor what the daemon says holds the value,
/// and the event that does stays as it is.
#[test]
fn a_value_in_each_kind_of_name_is_found_and_asked_about() {
    let shop = "/srv/shop";
    let folder = format!("/srv/{VALUE}/shop");
    let tool = format!("mcp__{}__read", TOOL.1);
    for (kind, point, cwd, more, (handle, value)) in [
        (
            "a folder",
            "SessionStart",
            folder.as_str(),
            json!({ "source": "startup" }),
            (HANDLE, VALUE),
        ),
        (
            "a model",
            "SessionStart",
            shop,
            json!({ "source": "startup", "model": TOOL.1 }),
            TOOL,
        ),
        (
            "the type of a worker",
            "SubagentStart",
            shop,
            json!({ "agent_id": "a1", "agent_type": TOOL.1 }),
            TOOL,
        ),
        (
            "a tool",
            "PreToolUse",
            shop,
            json!({ "tool_name": tool, "tool_use_id": "t1", "tool_input": {} }),
            TOOL,
        ),
        (
            "an error of a turn",
            "StopFailure",
            shop,
            json!({ "error": TOOL.1 }),
            TOOL,
        ),
    ] {
        let (sanitizer, told) = closed();
        let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
        let queue = hubbed.hub.own_queue();
        if point != "SessionStart" {
            let started = json!({ "source": "startup" });
            post(&mut hubbed, 1, "SessionStart", shop, &started);
            let prompt = json!({ "prompt": "go on" });
            post(&mut hubbed, 2, "UserPromptSubmit", shop, &prompt);
        }
        post(&mut hubbed, 3, point, cwd, &more);
        let texts = hubbed.texts();
        let holds = first(&hubbed, value);
        assert_eq!(step(&mut hubbed), Some(false), "{kind}: it is closed");
        assert_eq!(
            hubbed.texts(),
            texts,
            "{kind}: a closed sanitizer writes nothing"
        );
        let _ = queue.taken();

        opens(&told);
        search(&mut hubbed);
        assert_eq!(
            told_of(&hubbed),
            [
                "unchecked".to_owned(),
                format!("{handle} in {holds}"),
                "1 ended with 1".to_owned(),
                format!("rotate {handle}"),
            ],
            "{kind}"
        );
        let now = hubbed.texts();
        assert_eq!(now[..texts.len()], texts, "{kind}: what is stored stays");
        let said = queue.taken();
        let wrote = [now[texts.len()..].concat(), said.clone()].concat();
        assert!(!wrote.contains("plant"), "{kind}: {wrote}");
        assert!(
            said.contains(handle) && said.contains("are to be rotated"),
            "{said}"
        );
        let log = log(&hubbed);
        for of in ["run", "agent", "session"] {
            let is = &log[holds][of];
            let item = log.iter().find(|event| event["kind"] == "needs_you.raised");
            let item = item.expect("the item is raised");
            assert!(!item[of].is_null(), "{kind}: {of}: {item}");
            if of != "agent" && !is.is_null() {
                assert_eq!(item[of], *is, "{kind}: {of}");
            }
        }
        assert!(hubbed.hub.search().is_none(), "{kind}: it is searched");
    }
}

/// With the setting `steer` off the inbox asks nothing. The installation names the secret all the same, with the event
/// that holds its value.
#[test]
fn a_secret_that_was_found_is_named_where_the_inbox_is_off() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), false);
    turn(&mut hubbed);
    opens(&told);
    search(&mut hubbed);
    let (value, tool) = (first(&hubbed, VALUE), first(&hubbed, TOOL.1));
    let is = [
        "unchecked".to_owned(),
        format!("{HANDLE} in {value}"),
        format!("{} in {tool}", TOOL.0),
        "1 ended with 2".to_owned(),
    ];
    assert_eq!(told_of(&hubbed), is);
    let named = one_of::<ToRotate>(&hubbed.hub.projections()).told();
    let named = named.expect("two secrets wait");
    let events: Vec<Value> = (named.first.iter()).map(|one| json!(one.event)).collect();
    let log = log(&hubbed);
    assert_eq!(
        events,
        [&log[value]["id"], &log[tool]["id"]].map(Value::clone)
    );
}

/// Where no value is found, the log and the person are told that as well.
#[test]
fn a_search_that_finds_nothing_ends_too() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    let queue = hubbed.hub.own_queue();
    told.closes(None);
    told.guards(&[NEW]);
    search(&mut hubbed);
    assert_eq!(told_of(&hubbed), ["unchecked", "1 ended with 0"]);
    let said = queue.taken();
    assert!(
        said.contains("no value of the vault stands whole in it"),
        "{said}"
    );
    assert!(hubbed.hub.search().is_none());
}

/// A log of a build that searched nothing holds such an event with none that ends it. The first daemon that searches
/// takes it up, with a sanitizer that was open since its start.
#[test]
fn what_an_earlier_build_left_unsearched_is_searched() {
    let (sanitizer, told) = closed();
    let mut before = hubbed(7, Vec::new(), Some(sanitizer.clone()), true);
    turn(&mut before);
    // The build before wrote the event of a batch behind its texts.
    let mut texts = before.texts();
    texts.swap(0, 1);
    opens(&told);
    let mut hubbed = hubbed(8, texts, Some(sanitizer), true);
    search(&mut hubbed);
    let told = told_of(&hubbed);
    assert_eq!(told.len(), 6, "{told:?}");
    assert!(told[3].ends_with("ended with 2"), "{told:?}");
}

/// What came between the last step and the job of the end is searched too. Where that is more than the job reads, it
/// writes nothing, and the search goes on.
#[test]
fn the_end_reads_what_came_meanwhile() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    opens(&told);
    let page = PAGE.get();
    for (from, came, ends) in [
        (0, plain(0, page + 1), false),
        (
            1_000,
            vec![event(1_000, &"x".repeat(END_BYTES)), event(1_001, "src")],
            false,
        ),
        (2_000, vec![event(2_000, NEW.1)], true),
    ] {
        let mut last = hubbed.hub.search().expect("a step").run();
        for _ in 0..10 {
            if last.goes_on() {
                assert!(hubbed.hub.searched(last).is_none());
                last = hubbed.hub.search().expect("a step").run();
            }
        }
        assert!(matches!(last, Step::AtEnd(_)), "{last:?}");
        told.guards(&[(HANDLE, VALUE), TOOL, NEW]);
        hubbed.hub.guard().expect("it has one").ready();
        hubbed.hub.grow(came).expect("the log grows");
        let waiting = hubbed.hub.searched(last).expect("the end is handed");
        let goes_on = hubbed.hub.search_ended(waiting.kept_now());
        assert_eq!(goes_on, !ends, "from {from}");
        if !ends {
            assert_eq!(told_of(&hubbed), ["unchecked"], "from {from}");
        }
    }
    let told = told_of(&hubbed);
    let late = first(&hubbed, NEW.1);
    assert!(told.contains(&format!("{} in {late}", NEW.0)), "{told:?}");
    assert!(told.contains(&"1 ended with 3".to_owned()), "{told:?}");
}

/// The sanitizer closes in the middle of a search: it goes on from where it was, and ends what passed since as well,
/// with the value of a secret that is new in the vault. What was found before stays found, also where the vault that
/// opens then is another one, as one that was made anew, and knows it no more.
#[test]
fn a_search_goes_on_after_the_sanitizer_closed_again() {
    for made_anew in [false, true] {
        let (sanitizer, told) = closed();
        let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer.clone()), true);
        turn(&mut hubbed);
        hubbed
            .hub
            .grow(plain(0, 2 * PAGE.get()))
            .expect("the log grows");
        opens(&told);
        assert_eq!(step(&mut hubbed), Some(true));
        // A job that finds the sanitizer open ends the time in which it was closed, and one under the closed one
        // begins another.
        appends(&mut hubbed, vec![event(5_000, "src")]);
        told.closes(WHY);
        told.guards(&[]);
        sanitizer.ready();
        appends(&mut hubbed, vec![event(5_001, NEW.1)]);
        assert_eq!(step(&mut hubbed), Some(false), "it is closed");
        assert_eq!(told_of(&hubbed), ["unchecked", "unchecked"]);

        told.closes(None);
        if made_anew {
            told.guards(&[NEW]);
        } else {
            told.guards(&[(HANDLE, VALUE), TOOL, NEW]);
        }
        let left = search(&mut hubbed);
        assert!(left <= 2, "it does not begin again: {left} steps");
        let told = told_of(&hubbed);
        // The folder of the third is that of no session, so no item asks for it.
        assert_eq!(told.len(), 9, "{told:?}");
        assert!(told[4].starts_with(NEW.0), "{told:?}");
        assert!(told[5].ends_with("ended with 3"), "{told:?}");
        assert!(told[6].ends_with("ended with 1"), "{told:?}");
        assert!(hubbed.hub.search().is_none());
    }
}

/// The job of the end writes nothing where the sanitizer closed since the last step, and the search goes on once it is open.
#[test]
fn an_end_under_a_closed_sanitizer_writes_nothing() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer.clone()), true);
    turn(&mut hubbed);
    opens(&told);
    let last = hubbed.hub.search().expect("a step").run();
    assert!(matches!(last, Step::AtEnd(_)), "{last:?}");
    told.closes(WHY);
    told.guards(&[]);
    sanitizer.ready();
    let texts = hubbed.texts();
    let waiting = hubbed.hub.searched(last).expect("the end is handed");
    hubbed.hub.search_ended(waiting.kept_now());
    assert_eq!(hubbed.texts(), texts);
    opens(&told);
    assert_eq!(search(&mut hubbed), 1);
    assert_eq!(told_of(&hubbed).len(), 6);
}

/// A step that the store does not read, and an end that it does not keep, are told, and the next look goes on from where the
/// search was.
#[test]
fn a_search_that_fails_goes_on_with_the_next_look() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    hubbed
        .hub
        .grow(plain(0, PAGE.get()))
        .expect("the log grows");
    let queue = hubbed.hub.own_queue();
    opens(&told);
    assert_eq!(step(&mut hubbed), Some(true));
    let Step::AtEnd(pass) = hubbed.hub.search().expect("a step").run() else {
        panic!("it reads the rest of the log");
    };
    let failed = Step::Failed(pass, StoreError::new("the disk is away"));
    assert!(!failed.goes_on());
    assert!(hubbed.hub.searched(failed).is_none());
    let said = queue.taken();
    assert!(said.contains("the disk is away"), "{said}");
    let kept = Kept(Err(NotWritten::Lost), None);
    assert!(!hubbed.hub.search_ended(kept));
    let said = queue.taken();
    assert!(said.contains("the next look tries it again"), "{said}");
    assert_eq!(told_of(&hubbed), ["unchecked"]);
    hubbed.hub.asks_no_disk();
    assert_eq!(search(&mut hubbed), 1, "it goes on from where it was");
    assert_eq!(told_of(&hubbed).len(), 6);
}

/// The writer may say that the end was not kept though the log holds it, as where the sync after it failed. The next
/// look then writes nothing, whether another job came between or not, and what passes later is searched by itself:
/// what the search before it told is not told again, and the log before it is not read again.
#[test]
fn an_end_that_the_log_holds_is_not_told_again() {
    for (comes_between, passes_at_once) in [(false, false), (true, false), (false, true)] {
        let case = format!("{comes_between}, {passes_at_once}");
        let (sanitizer, told) = closed();
        let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer.clone()), true);
        turn(&mut hubbed);
        opens(&told);
        let last = hubbed.hub.search().expect("a step").run();
        let waiting = hubbed.hub.searched(last).expect("the end is handed");
        drop(waiting.kept_now());
        let queue = hubbed.hub.own_queue();
        let lost = Kept(Err(NotWritten::Lost), None);
        assert!(!hubbed.hub.search_ended(lost), "{case}");
        let before = told_of(&hubbed);
        assert_eq!(before.len(), 6, "{case}: the log holds the end: {before:?}");
        let open = one_of::<Unsearched>(&hubbed.hub.projections()).first();
        assert!(open.is_some(), "{case}: the hub knows it not");

        if comes_between {
            hubbed.hub.grow(plain(0, 1)).expect("the log grows");
        }
        if !passes_at_once {
            while step(&mut hubbed) == Some(true) {}
            assert!(hubbed.hub.search().is_none(), "{case}: nothing is open");
            let said = queue.taken();
            assert!(!said.contains("was searched"), "{case}: {said}");
            assert_eq!(told_of(&hubbed), before, "{case}");
            hubbed
                .hub
                .grow(plain(1_000, 2 * PAGE.get()))
                .expect("the log grows");
        }
        // A job that finds the sanitizer open ends the time in which it was closed.
        appends(&mut hubbed, vec![event(5_000, "src")]);
        told.closes(WHY);
        told.guards(&[]);
        sanitizer.ready();
        appends(&mut hubbed, vec![event(5_001, NEW.1)]);
        told.closes(None);
        told.guards(&[(HANDLE, VALUE), TOOL, NEW]);
        let steps = search(&mut hubbed);
        assert_eq!(steps, 1, "{case}: it begins with its own stretch");
        let at = first(&hubbed, NEW.1);
        let is = [
            "unchecked".to_owned(),
            format!("{} in {at}", NEW.0),
            format!("{} ended with 1", at - 1),
        ];
        assert_eq!(told_of(&hubbed)[before.len()..], is, "{case}");
        assert!(hubbed.hub.search().is_none(), "{case}");
    }
}

/// The event which says that texts passed unchecked stands before all texts of its job, so a job that appends many has the first
/// of them searched as well.
#[test]
fn the_first_text_of_a_long_job_is_searched() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    let mut texts = plain(0, 2 * BEFORE);
    texts[0] = event(0, VALUE);
    hubbed.hub.grow(plain(1_000, 1)).expect("the log grows");
    appends(&mut hubbed, texts);
    opens(&told);
    search(&mut hubbed);
    let is = [
        "unchecked".to_owned(),
        format!("{HANDLE} in 2"),
        "1 ended with 1".to_owned(),
    ];
    assert_eq!(told_of(&hubbed), is);
}

/// Appends `texts` as a job of the hub that goes round the ingest does.
fn appends(hubbed: &mut Hubbed, texts: Vec<String>) {
    let through = hubbed.hub.through();
    let job = move |writer: &mut MemoryStore| {
        let asked = texts.len();
        let appended = Appends::new(writer, &through).append(texts)?;
        assert_eq!(appended.len(), asked);
        Ok(())
    };
    hubbed.hub.on_the_writer(job).expect("it is kept");
    hubbed.hub.catch_up_under_the_lock();
}

/// A daemon that ends at any point of a search has told nothing, or all of it. However often that comes about, the log
/// says in the end what one search without a break says.
#[test]
fn a_daemon_that_ends_at_any_point_loses_nothing_and_tells_nothing_twice() {
    let mut ends = [0; 4];
    for seed in 0..30_u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut drawn = |most: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).expect("31 bits") % most
        };
        let (sanitizer, told) = closed();
        let mut one = hubbed(1_000 * seed, Vec::new(), Some(sanitizer.clone()), true);
        turn(&mut one);
        one.hub
            .grow(plain(0, drawn(PAGE.get() * 3 / 2)))
            .expect("the log grows");
        let is = {
            let mut whole = hubbed(
                1_000 * seed + 500,
                one.texts(),
                Some(sanitizer.clone()),
                true,
            );
            opens(&told);
            search(&mut whole);
            told_of(&whole)
        };
        assert_eq!(is.len(), 6, "{is:?}");
        // Items of one job stand in the order of their ids, which are drawn.
        let sorted = |mut told: Vec<String>| {
            told.sort();
            told
        };
        let is = sorted(is);
        for start in 1..50 {
            if one.hub.search().is_none() {
                break;
            }
            // The daemon ends before a step, after it, or while its end is written, or after some of them.
            for step in 0.. {
                assert!(step < 100, "the search ends");
                let Some(searching) = one.hub.search() else {
                    ends[0] += 1;
                    break;
                };
                if drawn(4) == 0 {
                    ends[1] += 1;
                    break;
                }
                let step = searching.run();
                if drawn(4) == 0 {
                    ends[2] += 1;
                    break;
                }
                if let Some(waiting) = one.hub.searched(step) {
                    if drawn(2) == 0 {
                        ends[3] += 1;
                        break;
                    }
                    one.hub.search_ended(waiting.kept_now());
                }
            }
            one = hubbed(
                1_000 * seed + start,
                one.texts(),
                Some(sanitizer.clone()),
                true,
            );
        }
        assert_eq!(sorted(told_of(&one)), is, "the seed {seed}");
    }
    assert!(
        ends.iter().all(|&ends| ends > 1),
        "a point was left out: {ends:?}"
    );
}

/// The socket takes a step and the end of a search as it runs them, and says when another follows.
#[test]
fn the_socket_searches_step_by_step() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    hubbed
        .hub
        .grow(plain(0, PAGE.get()))
        .expect("the log grows");
    let hub = Arc::new(Mutex::new(hubbed.hub));
    let runtime = (tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build())
    .expect("a runtime of the test");
    let step = || runtime.block_on(search_a_step(&hub));
    let is_open = || {
        let hub = lock(&hub);
        one_of::<Unsearched>(&hub.projections()).first().is_some()
    };
    assert!(!step(), "it is closed");
    opens(&told);
    assert!(step(), "the log goes on");
    assert!(is_open());
    assert!(!step(), "it is the end");
    assert!(!is_open());
    assert!(!step(), "nothing is left");
}

/// A hub without a sanitizer has nothing to search by.
#[test]
fn a_hub_without_a_sanitizer_searches_nothing() {
    let (sanitizer, _) = closed();
    let mut shut = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut shut);
    let mut bare = hubbed(8, shut.texts(), None, true);
    assert!(bare.hub.search().is_none());
}

/// The ingest tries a name for the run of a session, and drops what the door gave with a name that another run holds. The
/// job says all the same that its texts passed unchecked.
#[test]
fn a_run_whose_first_name_is_taken_passes_no_text_unsaid() {
    let started = |session: &str, folder: &str| json!({ "source": "startup", "session_id": session, "cwd": folder });
    let (sanitizer, told) = closed();
    opens(&told);
    sanitizer.ready();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer.clone()), true);
    post(
        &mut hubbed,
        1,
        "SessionStart",
        "",
        &started("abcdefgh-1", "/srv/shop"),
    );
    let before = hubbed.texts().len();
    assert_eq!(told_of(&hubbed), Vec::<String>::new());
    told.closes(WHY);
    told.guards(&[]);
    sanitizer.ready();
    let folder = format!("/srv/{}/shop", NEW.1);
    post(
        &mut hubbed,
        2,
        "SessionStart",
        "",
        &started("abcdefgh-2", &folder),
    );
    let names: Vec<Value> = (log(&hubbed).into_iter())
        .filter(|event| event["kind"] == "run.started")
        .map(|event| event["data"]["name"].clone())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names[0], "session-abcdefgh", "the premise");
    assert!(
        names[1]
            .as_str()
            .is_some_and(|name| name.starts_with("session-abcdefgh-"))
    );
    assert_eq!(told_of(&hubbed), ["unchecked"]);
    let kind = |at: usize| log(&hubbed)[at]["kind"].clone();
    assert_eq!(
        [kind(before), kind(before + 1)],
        ["run.started", "secret.passed"]
    );
}

/// The reader apart of a hub, which notes each read that comes while the lock of the hub is held.
struct Apart {
    reader: Arc<dyn Reader + Send + Sync>,
    hub: std::sync::Weak<Mutex<Hub<MemoryStore>>>,
    /// The reads, and those under the lock.
    noted: Arc<Mutex<(usize, usize)>>,
}

impl Reader for Apart {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let is_held = (self.hub.upgrade()).is_some_and(|hub| hub.try_lock().is_err());
        let mut noted = lock(&self.noted);
        noted.0 += 1;
        noted.1 += usize::from(is_held);
        drop(noted);
        self.reader.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

/// A step reads the log once, on the reader apart of the hub, and with no lock of the hub held.
#[test]
fn a_step_reads_the_log_with_no_lock_of_the_hub_held() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    hubbed
        .hub
        .grow(plain(0, 2 * PAGE.get()))
        .expect("the log grows");
    let hub = Arc::new(Mutex::new(hubbed.hub));
    let noted = Arc::default();
    let mut locked = lock(&hub);
    let apart = Apart {
        reader: locked.reader_apart(),
        hub: Arc::downgrade(&hub),
        noted: Arc::clone(&noted),
    };
    locked.read_apart_on(Arc::new(apart));
    drop(locked);
    opens(&told);
    let runtime = (tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build())
    .expect("a runtime of the test");
    let mut steps = 1;
    while runtime.block_on(search_a_step(&hub)) {
        steps += 1;
        assert!(steps < 100, "the search ends");
    }
    assert_eq!((steps, *lock(&noted)), (3, (3, 0)));
}

/// A job that looked at the vault while that was closed and wrote only after the end of the search begins a stretch of its
/// own, which is searched as well.
#[test]
fn a_job_that_comes_late_is_searched_too() {
    let (sanitizer, told) = closed();
    let mut hubbed = hubbed(7, Vec::new(), Some(sanitizer), true);
    turn(&mut hubbed);
    let late = hubbed.hub.through();
    assert!(late.values_of_now().is_none(), "it is closed");
    opens(&told);
    search(&mut hubbed);
    let before = told_of(&hubbed);
    let job = move |writer: &mut MemoryStore| {
        Appends::new(writer, &late).append(vec![event(5_000, TOOL.1)])?;
        Ok(())
    };
    hubbed.hub.on_the_writer(job).expect("it is kept");
    hubbed.hub.catch_up_under_the_lock();
    search(&mut hubbed);
    let (after, at) = (told_of(&hubbed), hubbed.texts().len());
    let is = [
        "unchecked".to_owned(),
        format!("{} in {}", TOOL.0, at - 3),
        format!("{} ended with 1", at - 4),
    ];
    assert_eq!(after[before.len()..], is);
    assert!(hubbed.hub.search().is_none());
}
