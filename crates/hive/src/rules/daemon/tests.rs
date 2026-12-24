use std::fs;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::placement::Level;
use hive_core::id::{NodeId, RANDOM_BYTES};
use hive_rules::contract::{Can, Go, Point, Runner, Subject, Through, Typed, Unreachable};
use hive_rules::guard::{self, GuardSettings};
use hive_rules::list::asker::Asked;
use hive_rules::list::defined::Act;

use super::*;
use crate::rules::making::tests::{ANSWERS, Home, Levels, deny, name, runs, spawns_a_worker};
use crate::rules::making::{Holding, NoProfiles};
use crate::rules::order::Settings;
use crate::rules::start::{HELD, HELD_REASON};

/// The bound of an ask in the tests: long enough for a cold thread of the asker on a loaded
/// machine. No rule of the tests hangs.
const WITHIN: Duration = Duration::from_secs(5);

/// The ask at `point` of a harness that lets an answer refuse, hold, rewrite and add context.
fn ask_at(point: Point) -> Ask {
    let at = Timestamp::from_unix_millis(2_000).unwrap_or_else(|error| panic!("{error:?}"));
    let node = draw(&SimulatedClock::new(at), &SeededEntropy::new(28))
        .unwrap_or_else(|_| panic!("seeded entropy draws"))
        .id(NodeId::new);
    let mut ask = Ask::new(point, Through::Hook, at, node, Subject::Lifecycle);
    ask.can = Can::new(true, true, true, true);
    ask
}

/// What the list in force answers at `point`.
fn go_at(rules: &Rules, point: Point) -> Go {
    match rules.asker().ask(ask_at(point), WITHIN) {
        Asked::Answered(answer) => answer.go,
        unreached @ Asked::Unreached { .. } => {
            panic!("the list answers at {point:?}: {unreached:?}")
        }
    }
}

/// Whether `go` is the refusal of the rule `rule`.
fn refused_by(go: &Go, rule: &str) -> bool {
    matches!(go, Go::Refused { by, .. } if *by == name(rule))
}

/// A file of one rule, `rule`, that refuses the call of a tool.
fn one(rule: &str) -> Definitions {
    Definitions {
        rules: vec![deny(rule, &[Point::ToolAboutToRun], Unreachable::Closed)],
        ..Definitions::default()
    }
}

/// A file whose list is refused: an agent on the call of a tool, a point that every request
/// passes, under the name `rule`.
fn refused(rule: &str) -> Definitions {
    let mut agent = deny(rule, &[Point::ToolAboutToRun], Unreachable::Open);
    agent.act = Act::Template {
        template: "second-look"
            .parse()
            .unwrap_or_else(|error| panic!("a template's name: {error:?}")),
        runs: Runner::Agent,
        limit: hive_core::time::Duration::from_millis(30_000)
            .unwrap_or_else(|error| panic!("{error:?}")),
    };
    Definitions {
        rules: vec![agent],
        ..Definitions::default()
    }
}

/// The rules of the daemon of `home`, started from `read`, with what it said.
fn started(home: &Home, read: Result<Definitions, Unread>) -> (Rules, Vec<String>) {
    Rules::start(home.path(), read, Arc::new(NoProfiles), false)
        .unwrap_or_else(|error| panic!("{error}"))
}

/// The table that the daemon of `home` published, which a test reads as the shim does.
fn published(home: &Home) -> Option<Table> {
    table::read(home.path())
}

#[test]
fn a_daemon_with_no_file_of_rules_lets_every_point_go_on_and_publishes_its_table() {
    let home = Home::new("daemon-none");
    let (rules, said) = started(&home, Ok(Definitions::default()));
    assert_eq!(
        said,
        Vec::<String>::new(),
        "a start with no file says nothing"
    );
    let list = rules.asker().in_force();
    assert_eq!(
        published(&home),
        Some(Table::of(&list, &Definitions::default()))
    );
    for point in Point::ALL.iter().copied() {
        assert_eq!(go_at(&rules, point), Go::On, "at {point:?}");
    }
}

/// The daemon's own handle is asked of a spawn, at the level of the list in force: that of the start
/// and that of each later file.
#[test]
fn the_handle_that_the_daemon_gives_is_asked_of_a_spawn() {
    let at = |level| {
        let mut definitions = Definitions::default();
        definitions.settings.router = Some(level);
        definitions
    };
    let home = Home::new("daemon-spawns");
    let levels = Arc::new(Levels::default());
    let (rules, _) = Rules::start_with(
        home.path(),
        Ok(at(Level::Enforce)),
        Arc::new(NoProfiles),
        false,
        Arc::clone(&levels) as Arc<dyn Spawns>,
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let spawn = || {
        let asked = rules.asker().ask(spawns_a_worker(), WITHIN);
        assert!(matches!(asked, Asked::Answered(_)), "{asked:?}");
    };
    spawn();
    assert_eq!(rules.take(Ok(at(Level::Advise))), Vec::<String>::new());
    spawn();
    assert_eq!(levels.asked(), [Level::Enforce, Level::Advise]);
}

/// A daemon that takes the person's answers refuses the call that would give one from its start,
/// with no file of rules, and after each scan that puts another list in force. A daemon that takes
/// none has no such rule.
#[test]
fn the_answers_stay_the_persons_wherever_the_daemon_takes_them() {
    for takes in [true, false] {
        let home = Home::new(&format!("daemon-answers-{takes}"));
        let (rules, said) = Rules::start(
            home.path(),
            Ok(Definitions::default()),
            Arc::new(NoProfiles),
            takes,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(said, Vec::<String>::new());
        let refused = |rules: &Rules| {
            let asked = rules.asker().ask(runs(ANSWERS), WITHIN);
            let Asked::Answered(answer) = asked else {
                panic!("the list answers: {asked:?}");
            };
            refused_by(&answer.go, guard::answers::NAME)
        };
        assert_eq!(refused(&rules), takes, "at the start");
        let elsewhere = Definitions {
            rules: vec![deny(
                "no-prompt",
                &[Point::PromptSubmitted],
                Unreachable::Open,
            )],
            ..Definitions::default()
        };
        assert_eq!(rules.take(Ok(elsewhere)), Vec::<String>::new());
        assert!(refused_by(
            &go_at(&rules, Point::PromptSubmitted),
            "no-prompt"
        ));
        assert_eq!(refused(&rules), takes, "after a scan");
    }
}

#[test]
fn a_scan_that_gives_the_definitions_in_force_changes_nothing() {
    let home = Home::new("daemon-same");
    let (rules, _) = started(&home, Ok(one("no-force-push")));
    let before = rules.asker().in_force();
    fs::remove_file(table::path(home.path()))
        .unwrap_or_else(|error| panic!("the table of the test: {error}"));
    assert_eq!(rules.take(Ok(one("no-force-push"))), Vec::<String>::new());
    assert!(
        std::sync::Arc::ptr_eq(&before, &rules.asker().in_force()),
        "the list in force is not swapped"
    );
    assert_eq!(published(&home), None, "the table is not written again");
}

#[test]
fn a_scan_that_changed_the_file_puts_its_list_in_force_and_publishes_its_table() {
    let home = Home::new("daemon-changed");
    let (rules, _) = started(&home, Ok(one("no-force-push")));
    assert!(refused_by(
        &go_at(&rules, Point::ToolAboutToRun),
        "no-force-push"
    ));
    assert_eq!(rules.take(Ok(one("no-rm"))), Vec::<String>::new());
    assert!(refused_by(&go_at(&rules, Point::ToolAboutToRun), "no-rm"));
    let list = rules.asker().in_force();
    assert_eq!(published(&home), Some(Table::of(&list, &one("no-rm"))));
    assert_eq!(rules.take(Ok(Definitions::default())), Vec::<String>::new());
    assert_eq!(
        go_at(&rules, Point::ToolAboutToRun),
        Go::On,
        "the file is gone"
    );
}

#[test]
fn a_refused_file_at_a_scan_leaves_the_list_in_force_and_is_said_once() {
    let home = Home::new("daemon-refused");
    let (rules, _) = started(&home, Ok(one("no-force-push")));
    let table = published(&home);
    let said = rules.take(Ok(refused("second-look")));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("hive daemon: the file of rules makes no list")
            && said[0].contains("second-look"),
        "the line names the rule: {said:?}"
    );
    assert!(refused_by(
        &go_at(&rules, Point::ToolAboutToRun),
        "no-force-push"
    ));
    assert_eq!(
        published(&home),
        table,
        "the table of the list in force stays"
    );
    assert_eq!(
        rules.take(Ok(refused("second-look"))),
        Vec::<String>::new(),
        "the same refusal is not said again"
    );
    let other = rules.take(Ok(refused("third-look")));
    assert!(
        other.len() == 1 && other[0].contains("third-look"),
        "{other:?}"
    );
    assert_eq!(rules.take(Ok(one("no-rm"))), Vec::<String>::new());
    assert!(refused_by(&go_at(&rules, Point::ToolAboutToRun), "no-rm"));
    let again = rules.take(Ok(refused("third-look")));
    assert_eq!(
        again.len(),
        1,
        "the last refusal said is said again after a good list: {again:?}"
    );
}

/// The definitions in force, put back after a refused file, end its refusal: the same one after
/// them is said again.
#[test]
fn a_refusal_is_said_again_after_the_definitions_in_force_were_put_back() {
    let home = Home::new("daemon-put-back");
    let (rules, _) = started(&home, Ok(one("no-force-push")));
    assert_eq!(rules.take(Ok(refused("second-look"))).len(), 1);
    assert_eq!(rules.take(Ok(one("no-force-push"))), Vec::<String>::new());
    let again = rules.take(Ok(refused("second-look")));
    assert!(
        again.len() == 1 && again[0].contains("second-look"),
        "{again:?}"
    );
}

/// Profiles of which one holds a hook of the type `http` at the call of a tool, so that no rule
/// may close that point, until the test mends it.
#[derive(Default)]
struct Mended(std::sync::atomic::AtomicBool);

impl Profiles for Mended {
    fn http_points(&self) -> Vec<Holding> {
        if self.0.load(std::sync::atomic::Ordering::SeqCst) {
            return Vec::new();
        }
        vec![Holding::Http(
            PathBuf::from("profiles").join("an-invented-profile"),
            vec![Point::ToolAboutToRun],
        )]
    }
}

/// A list that the guard of the profiles refused is tried again at the next scan with the same
/// definitions, since a profile is mended in a file that the registry does not watch: after a
/// start that holds, and after a scan that was refused.
#[test]
fn a_list_refused_for_a_profile_is_in_force_at_the_next_scan_after_the_profile_is_mended() {
    for (at_the_start, label) in [(true, "daemon-mended-start"), (false, "daemon-mended-scan")] {
        let home = Home::new(label);
        let profiles = Arc::new(Mended::default());
        let read = if at_the_start {
            one("no-rm")
        } else {
            Definitions::default()
        };
        let (rules, said) = Rules::start(
            home.path(),
            Ok(read),
            Arc::clone(&profiles) as Arc<dyn Profiles>,
            false,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(said.len(), usize::from(at_the_start), "{said:?}");
        let refused = rules.take(Ok(one("no-rm")));
        assert_eq!(refused.len(), usize::from(!at_the_start), "{refused:?}");
        let before = go_at(&rules, Point::ToolAboutToRun);
        assert!(!refused_by(&before, "no-rm"), "{label}: {before:?}");
        profiles.0.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(rules.take(Ok(one("no-rm"))), Vec::<String>::new());
        let after = go_at(&rules, Point::ToolAboutToRun);
        assert!(refused_by(&after, "no-rm"), "{label}: {after:?}");
    }
}

#[test]
fn a_file_that_gives_no_definitions_at_a_scan_leaves_the_list_in_force_and_is_said_once() {
    let home = Home::new("daemon-unread");
    let (rules, _) = started(&home, Ok(one("no-force-push")));
    let unread = || Err(Unread::UnknownPoint(name("on-a-new-point")));
    let said = rules.take(unread());
    assert!(
        said.len() == 1
            && said[0].starts_with("hive daemon: the file of rules gives no list")
            && said[0].contains("on-a-new-point"),
        "{said:?}"
    );
    assert!(refused_by(
        &go_at(&rules, Point::ToolAboutToRun),
        "no-force-push"
    ));
    assert_eq!(rules.take(unread()), Vec::<String>::new());
}

#[test]
fn a_start_with_a_refused_file_holds_and_says_so_until_a_scan_gives_a_good_file() {
    let home = Home::new("daemon-held");
    let (rules, said) = started(&home, Ok(refused("second-look")));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("hive daemon: the file of rules is refused at the start")
            && said[0].contains("second-look"),
        "{said:?}"
    );
    assert!(matches!(
        go_at(&rules, Point::ToolAboutToRun),
        Go::Held { by, reason, .. } if by == name(HELD) && reason == HELD_REASON
    ));
    assert_eq!(
        rules.take(Ok(refused("second-look"))),
        Vec::<String>::new(),
        "the refusal of the start is not said again"
    );
    assert_eq!(rules.take(Ok(one("no-force-push"))), Vec::<String>::new());
    assert!(refused_by(
        &go_at(&rules, Point::ToolAboutToRun),
        "no-force-push"
    ));
    assert_eq!(
        rules.take(Ok(one("no-force-push"))),
        Vec::<String>::new(),
        "the definitions in force change nothing"
    );
}

#[test]
fn a_start_whose_file_does_not_read_holds_every_point_but_the_ends() {
    let home = Home::new("daemon-held-unread");
    let (rules, said) = started(&home, Err(Unread::UnknownPoint(name("on-a-new-point"))));
    assert!(
        said.len() == 1 && said[0].contains("on-a-new-point"),
        "{said:?}"
    );
    assert!(matches!(
        go_at(&rules, Point::PromptSubmitted),
        Go::Held { .. }
    ));
    assert_eq!(go_at(&rules, Point::AgentSaysDone), Go::On);
}

#[test]
fn a_table_that_is_not_written_is_said() {
    let home = Home::new("daemon-unwritten");
    // A file where the folder of the table would stand, so that the table cannot be written.
    fs::write(home.path().join("rules"), b"not a folder")
        .unwrap_or_else(|error| panic!("the file of the test: {error}"));
    let (rules, said) = started(&home, Ok(one("no-force-push")));
    assert!(
        said.len() == 1
            && said[0].starts_with("hive daemon: the table of the rules in force was not written"),
        "{said:?}"
    );
    let said = rules.take(Ok(one("no-rm")));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(refused_by(&go_at(&rules, Point::ToolAboutToRun), "no-rm"));
}

/// A start that holds says that its table was not written, beside why the file is refused.
#[test]
fn a_start_that_holds_says_that_its_table_is_not_written() {
    let home = Home::new("daemon-held-unwritten");
    fs::write(home.path().join("rules"), b"not a folder")
        .unwrap_or_else(|error| panic!("the file of the test: {error}"));
    let (_, said) = started(&home, Ok(refused("second-look")));
    assert!(
        said.len() == 2
            && said[0].starts_with("hive daemon: the file of rules is refused at the start")
            && said[1].starts_with("hive daemon: the table of the rules in force was not written"),
        "{said:?}"
    );
}

/// A table that was not written is tried at each scan until it is, whatever the scan found, and
/// is the table of the list in force. A fault that stays is said once, and its end is said.
#[test]
fn a_table_that_was_not_written_is_written_at_the_next_scan_that_can() {
    type Scan = fn(&Rules) -> Vec<String>;
    let scans: [(&str, Scan); 4] = [
        ("daemon-again-quiet", |rules| {
            rules.publish_again().into_iter().collect()
        }),
        ("daemon-again-same", |rules| {
            rules.take(Ok(one("no-force-push")))
        }),
        ("daemon-again-refused", |rules| {
            rules.take(Ok(refused("second-look")))
        }),
        ("daemon-again-unread", |rules| {
            rules.take(Err(Unread::UnknownPoint(name("on-a-new-point"))))
        }),
    ];
    let of_the_table = |said: Vec<String>| -> Vec<String> {
        said.into_iter()
            .filter(|line| line.starts_with("hive daemon: the table"))
            .collect()
    };
    for (label, scan) in scans {
        let home = Home::new(label);
        let blocked = home.path().join("rules");
        fs::write(&blocked, b"not a folder")
            .unwrap_or_else(|error| panic!("the file of the test: {error}"));
        let (rules, said) = started(&home, Ok(one("no-force-push")));
        assert_eq!(said.len(), 1, "{label}: {said:?}");
        assert_eq!(
            of_the_table(scan(&rules)),
            Vec::<String>::new(),
            "{label}: the same fault is not said again"
        );
        assert_eq!(published(&home), None, "{label}");
        fs::remove_file(&blocked).unwrap_or_else(|error| panic!("the file of the test: {error}"));
        assert_eq!(
            of_the_table(scan(&rules)),
            ["hive daemon: the table of the rules in force is written now"],
            "{label}"
        );
        let list = rules.asker().in_force();
        let table = published(&home);
        assert_eq!(table, Some(Table::of(&list, &one("no-force-push"))));
        assert!(
            table.is_some_and(|table| table
                .closed_by(Point::ToolAboutToRun, hive_rules::contract::Answered::Node)
                .is_some()),
            "{label}: the shim closes the point again"
        );
        assert_eq!(rules.publish_again(), None, "{label}: it is written");
    }
}

/// The table of a start that holds is tried again as any other.
#[test]
fn the_table_of_a_start_that_holds_is_written_at_the_next_scan_that_can() {
    let home = Home::new("daemon-again-held");
    let blocked = home.path().join("rules");
    fs::write(&blocked, b"not a folder")
        .unwrap_or_else(|error| panic!("the file of the test: {error}"));
    let (rules, _) = started(&home, Ok(refused("second-look")));
    fs::remove_file(&blocked).unwrap_or_else(|error| panic!("the file of the test: {error}"));
    assert!(rules.publish_again().is_some());
    let list = rules.asker().in_force();
    assert_eq!(
        published(&home),
        Some(Table::of(&list, &Definitions::default()))
    );
}

/// The line of a table that was not written says what the hooks do meanwhile: they go on at every
/// point, or go by the table before it where that one still stands.
#[test]
fn the_line_of_an_unwritten_table_says_by_what_the_hooks_go() {
    let home = Home::new("daemon-stands");
    let fault = Err(io::Error::other("an invented fault"));
    let line = |home: &Home| unpublished(home.path(), &fault).unwrap_or_default();
    let gone = line(&home);
    assert!(gone.contains("the hooks go on at every point: an invented fault"));
    let (_rules, _) = started(&home, Ok(one("no-force-push")));
    let stands = line(&home);
    assert!(
        stands.contains("the hooks go by the table of the list before it")
            && !stands.contains("every point"),
        "{stands}"
    );
    assert_eq!(unpublished(home.path(), &Ok(())), None);
}

/// The time of the asks of the tests of the cache.
fn at() -> Timestamp {
    Timestamp::from_unix_millis(2_000).unwrap_or_else(|error| panic!("{error:?}"))
}

fn session(byte: u8) -> SessionId {
    SessionId::new(at(), [byte; RANDOM_BYTES])
}

/// The ask of a prompt that nobody typed into the session 1.
fn scheduled() -> Ask {
    let mut ask = ask_at(Point::PromptSubmitted);
    ask.subject = Subject::Prompt {
        text: "Go on.".to_owned(),
        typed: Typed::Nobody,
    };
    ask.session = Some(session(1));
    ask
}

fn cache(warm: bool, context: u64) -> Option<CacheNow> {
    Some(CacheNow { warm, context })
}

#[test]
fn the_cache_guard_reads_the_cache_that_the_job_gives_with_its_ask() {
    let home = Home::new("daemon-cache");
    let guarded = Definitions {
        settings: Settings {
            cache_guard: Some(GuardSettings { large: 100_000 }),
            ..Settings::default()
        },
        ..Definitions::default()
    };
    let (rules, _) = started(&home, Ok(guarded));
    let clock = SimulatedClock::new(at());
    let go = |cache: Option<CacheNow>| match rules.decide(scheduled(), cache, WITHIN, &clock).asked
    {
        Asked::Answered(answer) => answer.go,
        unreached @ Asked::Unreached { .. } => panic!("the list answers: {unreached:?}"),
    };
    assert!(
        matches!(go(cache(false, 150_000)), Go::Held { by, .. } if by == name(guard::NAME)),
        "a large cold session holds a prompt that nobody typed"
    );
    assert_eq!(go(cache(true, 150_000)), Go::On, "a warm cache");
    assert_eq!(go(cache(false, 50_000)), Go::On, "a small context");
    assert_eq!(go(None), Go::On, "a session that Hive knows nothing of");
    let mut sessionless = scheduled();
    sessionless.session = None;
    let decided = rules.decide(sessionless, cache(false, 150_000), WITHIN, &clock);
    assert!(matches!(decided.asked, Asked::Answered(answer) if answer.go == Go::On));
}

#[test]
fn the_cache_of_an_ask_is_read_only_for_its_session_and_its_time_and_only_while_it_is_asked() {
    let caches = Caches::default();
    let later = Timestamp::from_unix_millis(2_001).unwrap_or_else(|error| panic!("{error:?}"));
    caches.put(Some(Cache {
        session: session(1),
        at: at(),
        cache: CacheNow {
            warm: false,
            context: 7,
        },
    }));
    assert_eq!(caches.at(session(1), at()), cache(false, 7));
    assert_eq!(caches.at(session(2), at()), None, "another session");
    assert_eq!(caches.at(session(1), later), None, "another time");
    let home = Home::new("daemon-cache-cleared");
    let (rules, _) = started(&home, Ok(Definitions::default()));
    let _ = rules.decide(
        scheduled(),
        cache(false, 7),
        WITHIN,
        &SimulatedClock::new(at()),
    );
    assert_eq!(
        rules.caches.at(session(1), at()),
        None,
        "the cache of an ask is gone once it is answered"
    );
}
