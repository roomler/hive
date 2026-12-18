//! The replay layer: each detector on its cases, and every detector on the samples of the kit.
//!
//! The case table (`cases`) names, for each detector, two logs on which it fires and one on which
//! it stays silent: samples of the kit, or cases of this crate, whose logs
//! `cases::every_case_plays_to_its_golden_log` holds as golden files. A test plays each log, folds
//! it, and runs the pass of the daemon over each of its runs (`world::passed`): every detector,
//! with the norms of the earlier runs of the project in the log. The two that fire hold one
//! finding of the detector at least, and the silent one none. The findings of every log in words
//! are held as the snapshot `fixtures/detect/<log>/findings.txt`, which `HIVE_SNAPSHOT=write`
//! writes. Every sample of the kit has one, so a change that adds a sample to the kit brings its
//! snapshot first, and every file of the folder is of a case or of a sample of the kit, or of a
//! sample that is [`AWAITED`].

use std::collections::BTreeMap;
use std::path::PathBuf;

use hive_analyse::detectors::all;
use hive_analyse::findings::pass::Passed;
use hive_analyse::findings::{Found, Measure, words};
use hive_core::spine::Run;
use hive_core::time::Duration;
use hive_testkit::golden::hold;
use hive_testkit::golden::samples::Sample;

use super::cases::all_cases;
use super::world::{Log, cases, every_case, folded_log, passed, passes};

/// The detectors whose facts come through a seam that no log fills in phase 1: what a session was
/// given, which waits on a kind that holds it. They are silent on every log, have no row in the
/// case table, and are held by the tests of their modules with a double of the seam. The seam to
/// the router is filled from the log (`detectors::shadow`), and `shadow-tier` has its row.
const SEAMED: &[&str] = &["given-unused"];

/// The samples whose snapshots stand in the folder of the cases before the sample is in the kit,
/// each with the version of a scenario in which it is written: a change of the kit adds a sample
/// after its snapshot, so that the change that adds it finds it held. A sample is awaited while the
/// kit reads scenarios of an earlier version than its own ([`awaited`]), and the test of the
/// strays fails while an awaited sample is in the kit. Once the kit reads its version, which the
/// guard of the contract freeze never lowers, the entry says nothing: the snapshot is that of a
/// sample of the kit, or a stray, as if the sample were not named, and the entry leaves the list at
/// the next change of this file.
const AWAITED: &[(&str, u32)] = &[("findings", 2)];

/// The samples that are [`AWAITED`] while the kit reads scenarios of an earlier version than
/// theirs.
fn awaited() -> Vec<&'static str> {
    AWAITED
        .iter()
        .filter(|(_, version)| hive_testkit::scenario::VERSION < *version)
        .map(|(sample, _)| *sample)
        .collect()
}

/// The file of the snapshot of the findings of a log.
fn snapshot_of(log: Log) -> PathBuf {
    cases().join(log.name()).join("findings.txt")
}

/// The pass over each run of a log, and the findings in words as its snapshot holds them: each
/// run by its name and whether it ended, then each finding with the agent it concerns and its
/// subject, its sentence, its numbers where the sentence is not its numbers alone, and the events
/// it rests on, and what the budget of a detector left out.
fn in_words(log: Log) -> (Vec<(Run, Passed)>, String) {
    let folded = folded_log(&log.log());
    let mut text = format!("The findings on {}, run by run.\n", log.name());
    let mut passes = Vec::new();
    for run in folded.runs() {
        let passed = passed(&folded, &run);
        let ended = if run.end.is_some() {
            "ended"
        } else {
            "not ended"
        };
        text.push_str(&format!("\nrun {}, {ended}\n", run.name.as_str()));
        if passed.found.is_empty() {
            text.push_str("  nothing found\n");
        }
        for found in &passed.found {
            let agent = found
                .agent
                .and_then(|agent| folded.tree.agent(agent))
                .map(|node| format!(" · agent {}", node.agent.name.as_str()))
                .unwrap_or_default();
            let subject = found
                .subject
                .as_ref()
                .map(|subject| format!(" · {}", subject.as_str()))
                .unwrap_or_default();
            text.push_str(&format!("  {}{agent}{subject}\n", found.detector));
            let statement = words::statement(found);
            text.push_str(&format!("    {statement}\n"));
            let plain = words::plain(found);
            if plain != statement {
                text.push_str(&format!("    {plain}\n"));
            }
            let events = if found.rests_on == 1 {
                "event"
            } else {
                "events"
            };
            text.push_str(&format!(
                "    rests on {} {events}, names {}\n",
                found.rests_on,
                found.events.len()
            ));
        }
        for (detector, over) in &passed.over {
            text.push_str(&format!("  {detector}: {over} more left out\n"));
        }
        passes.push((run, passed));
    }
    (passes, text)
}

/// Holds the words of the findings of a log to its snapshot, and gives the passes.
fn held(log: Log) -> Vec<(Run, Passed)> {
    let (passes, text) = in_words(log);
    hold::snapshot(&snapshot_of(log), &text).unwrap_or_else(|why| panic!("{why}"));
    passes
}

/// The findings of one detector in the passes of a log, each pass keeping the rules of a finding.
fn of_detector<'a>(log: Log, passes: &'a [(Run, Passed)], detector: &str) -> Vec<&'a Found> {
    for (run, passed) in passes {
        assert_eq!(
            passed.broken,
            [],
            "the pass over {} of {} found what breaks the rules of a finding",
            run.name.as_str(),
            log.name()
        );
    }
    passes
        .iter()
        .flat_map(|(_, passed)| &passed.found)
        .filter(|found| found.detector == detector)
        .collect()
}

#[test]
fn each_detector_fires_on_its_cases_and_not_on_its_counter_example() {
    let rows = all_cases();
    for detector in all() {
        let name = detector.name();
        assert!(
            rows.iter().any(|row| row.detector == name) || SEAMED.contains(&name),
            "{name} has no row in the case table and no seam that keeps it silent"
        );
    }
    for name in SEAMED {
        assert!(
            rows.iter().all(|row| row.detector != *name),
            "{name} is silent on every log while its seam is empty"
        );
    }
    let mut played: BTreeMap<&str, Vec<(Run, Passed)>> = BTreeMap::new();
    for row in &rows {
        for log in row.fires.iter().chain([&row.silent]) {
            let passes = played.entry(log.name()).or_insert_with(|| passes(*log));
            let found = of_detector(*log, passes, row.detector);
            if *log == row.silent {
                assert_eq!(
                    found,
                    Vec::<&Found>::new(),
                    "{} is silent on {}",
                    row.detector,
                    log.name()
                );
            } else {
                assert!(
                    !found.is_empty(),
                    "{} fires on {}",
                    row.detector,
                    log.name()
                );
            }
        }
    }
}

#[test]
fn the_findings_of_each_case_are_its_snapshot_and_quiet_holds_none() {
    for case in every_case() {
        let name: &'static str = Box::leak(case.into_boxed_str());
        let passes = held(Log::Case(name));
        for (run, passed) in &passes {
            assert_eq!(passed.broken, [], "{name}, run {}", run.name.as_str());
            if name == "quiet" {
                assert_eq!(passed.found, [], "nothing is found in quiet");
            }
        }
    }
}

/// A measure of a finding, by its name.
fn number(found: &Found, name: &str) -> Measure {
    found
        .number(name)
        .unwrap_or_else(|| panic!("{} names {name}", found.detector))
}

/// The findings on the sample ep-7, against the list under "What the picture shows" in
/// `docs/examples/content-production.md`. The sample has no end of its run: the facts are taken
/// at its last event, and the norms are none, since the log holds no earlier run of its project.
///
/// Item by item:
///
/// 1. The coordinator as the largest single line: `coordinator-share`, 30.8 % of the run
///    ($70.42), cache reads 50.0 % of its cost, 664 requests, 6 compactions. The page says 31 %,
///    half, 664 and six. Its context peaked at 111,351 tokens by the prompts of its requests, where
///    the page says 367,000: the sample is a scenario of the kit, and its tokens are not those of
///    the day.
/// 2. The worker that finished the film replaced nine times: `rotations`, 9 later generations of
///    `finish` over 2 hours 24 minutes, where the page says 2 hours 45 minutes, and also 5 of
///    `voice`, since a rotation is a finding from three on (D6 of B20). The median length of a
///    worker session is no finding: it is a norm, and the log holds no earlier run.
/// 3. The opening block: `opening-block`, a median opening of 81,303 tokens in 34 worker
///    sessions, resent at 98.6 % of their prompts. The page says about 62,000 and a third: in the
///    sample every request of a worker is as large as its first, so nearly all of it is resent.
/// 4. The effort level the same everywhere: no finding. The log holds no effort and no
///    `placement.decided`, so the seam to the router prices no session and `shadow-tier` is silent.
/// 5. The caches that lived five minutes: no finding. ep-7 writes no cache. The sample `cache`
///    holds a cold start after a pause of ten minutes, where `cold-start` fires.
/// 6. The tree idle before the six follow-ups: `tree-idle`, 1 hour 31 minutes in 4 stretches. The
///    page says two hours in total: the workers run through three of the coordinator's pauses of
///    ten minutes, and a tree with a worker running is not idle.
#[test]
fn the_findings_on_ep_7_are_the_list_of_the_page() {
    let passes = held(Log::Sample(Sample::Ep7));
    assert_eq!(passes.len(), 1, "ep-7 is one run");
    let (run, passed) = &passes[0];
    assert_eq!(run.end, None, "the run of ep-7 has not ended");
    assert_eq!(passed.broken, []);
    let names: Vec<&str> = passed.found.iter().map(|found| found.detector).collect();
    assert_eq!(
        names,
        [
            "coordinator-share",
            "opening-block",
            "rotations",
            "rotations",
            "tree-idle"
        ],
        "the list of the page, items 1, 3, 2 and 6, by the order of the findings"
    );

    let share = &passed.found[0];
    assert_eq!(number(share, "share"), Measure::Share(307_524));
    assert_eq!(words::measure(number(share, "share")), "30.8 %");
    assert_eq!(words::measure(number(share, "cost")), "$70.42");
    assert!(matches!(number(share, "cost"), Measure::Money(_)));
    assert_eq!(number(share, "cache_read_share"), Measure::Share(499_980));
    assert_eq!(number(share, "requests"), Measure::Count(664));
    assert_eq!(number(share, "compactions"), Measure::Count(6));
    assert_eq!(number(share, "peak_context"), Measure::Tokens(111_351));

    let opening = &passed.found[1];
    assert_eq!(number(opening, "median_opening"), Measure::Tokens(81_303));
    assert_eq!(number(opening, "sessions"), Measure::Count(34));
    assert_eq!(number(opening, "resent_share"), Measure::Share(985_701));

    let rotations: Vec<Measure> = passed.found[2..4]
        .iter()
        .map(|found| number(found, "rotations"))
        .collect();
    let mut counted = rotations.clone();
    counted.sort();
    assert_eq!(
        counted,
        [Measure::Count(5), Measure::Count(9)],
        "voice and finish"
    );

    let idle = &passed.found[4];
    assert_eq!(
        number(idle, "idle"),
        Measure::Duration(Duration::from_millis(5_460_000).expect("a span"))
    );
    assert_eq!(words::measure(number(idle, "idle")), "1h 31m");
    assert_eq!(number(idle, "stretches"), Measure::Count(4));
}

/// The samples of the kit other than ep-7 give the findings that their snapshots hold, and no
/// finding breaks a rule: `cache` its cold start after the person's pause of ten minutes and
/// those ten idle minutes, `export-214` its coordinator and its opening block, `forty` its opening
/// block and the nine rotations of the ten generations of `glyphs`, and `nightly-import` and
/// `ep-8-plan` nothing.
#[test]
fn the_other_samples_give_only_the_findings_their_snapshots_hold() {
    for sample in Sample::ALL.iter().filter(|sample| **sample != Sample::Ep7) {
        let passes = held(Log::Sample(*sample));
        for (run, passed) in &passes {
            assert_eq!(
                passed.broken,
                [],
                "{}, run {}",
                sample.name(),
                run.name.as_str()
            );
        }
        if *sample == Sample::Cache {
            let found = of_detector(Log::Sample(*sample), &passes, "cold-start");
            assert!(!found.is_empty(), "the cold start of cache");
        }
    }
}

/// Every file of the folder of the cases is a case, `<case>.yaml`, or the folder of the files of a
/// log: of a case, its golden log `events.jsonl` and its snapshot `findings.txt`, and of a sample
/// of the kit, or one that is [`AWAITED`], its snapshot alone. A name that is [`AWAITED`] names no
/// sample of the kit.
#[test]
fn every_snapshot_names_a_case_or_a_sample() {
    let case_names = every_case();
    let samples: Vec<&str> = Sample::ALL.iter().map(|sample| sample.name()).collect();
    let awaited = awaited();
    for awaited in &awaited {
        assert!(
            !samples.contains(awaited),
            "{awaited} is a sample of the kit now, so it leaves AWAITED"
        );
    }
    let folder = cases();
    let names = |folder: &std::path::Path| -> Vec<String> {
        let entries = std::fs::read_dir(folder)
            .unwrap_or_else(|why| panic!("the folder {} reads: {why}", folder.display()));
        let mut names: Vec<String> = entries
            .map(|entry| {
                entry
                    .expect("an entry of the folder reads")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    };
    let mut strays = Vec::new();
    for name in names(&folder) {
        if let Some(case) = name.strip_suffix(".yaml") {
            if !case_names.iter().any(|known| known == case) {
                strays.push(name);
            }
            continue;
        }
        let files = if case_names.contains(&name) {
            vec!["events.jsonl", "findings.txt"]
        } else if samples.contains(&name.as_str()) || awaited.contains(&name.as_str()) {
            vec!["findings.txt"]
        } else {
            strays.push(name);
            continue;
        };
        let held = names(&folder.join(&name));
        if held != files {
            strays.push(format!("{name}: {held:?}"));
        }
    }
    assert!(
        strays.is_empty(),
        "every file of {} is of a case, of a sample of the kit or of one awaited: {strays:?}",
        folder.display()
    );
}

/// Every finding on every log, of every case and every sample, is written as the second version
/// of `analysis.finding_recorded`, which the core takes, and read back as its row of the view of
/// the findings: the record's numbers are the finding's numbers as the core holds them, in their
/// order, with its count, its subject and the agent it concerns, and its row says what the finding
/// says. So each detector gives the numbers that the second version carries.
#[test]
fn every_finding_on_every_log_is_recorded_and_read_back_as_its_row() {
    use std::borrow::Cow;

    use hive_analyse::findings::view;
    use hive_analyse::findings::write;
    use hive_core::clock::Draw;
    use hive_core::event::{Event, ReadEvent};
    use hive_core::id::NodeId;
    use hive_core::time::Timestamp;

    let at = Timestamp::from_unix_millis(1_900_000_000_000).expect("a time");
    let node = Draw::given(at, [1; 10]).id(NodeId::new);
    let mut drawn: u64 = 0;
    let mut draws = || {
        drawn += 1;
        let mut random = [0; 10];
        random[..8].copy_from_slice(&drawn.to_be_bytes());
        Some(Draw::given(at, random))
    };
    let logs = every_case()
        .into_iter()
        .map(|case| Log::Case(Box::leak(case.into_boxed_str())))
        .chain(Sample::ALL.iter().map(|sample| Log::Sample(*sample)));
    let mut recorded = 0;
    for log in logs {
        for (run, passed) in passes(log) {
            let made = write::events(run.id, &passed.found, at, node, &mut draws, Duration::ZERO)
                .unwrap_or_else(|why| panic!("{}: {why:?}", log.name()));
            let read: Vec<Event> = made
                .all()
                .map(|event| {
                    let text = serde_json::to_string(event).expect("an event is JSON");
                    match text.parse::<ReadEvent>().expect("the text is an event") {
                        ReadEvent::Read(event) => *event,
                        ReadEvent::Unread(unread) => {
                            panic!("{}: unread: {:?}", log.name(), unread.error())
                        }
                    }
                })
                .collect();
            let rows = view::rows(
                &read,
                &|asked| (asked == run.id).then_some(run.project),
                &[],
            );
            assert_eq!(rows.len(), passed.found.len(), "{}", log.name());
            for (row, found) in rows.iter().zip(&passed.found) {
                let numbers: Vec<_> = found
                    .numbers
                    .iter()
                    .map(|number| number.recorded().expect("a number of the record"))
                    .collect();
                assert_eq!(row.detector.as_str(), found.detector, "{}", log.name());
                assert_eq!(row.numbers, numbers, "{}: {}", log.name(), found.detector);
                assert_eq!(row.rests_on.get(), found.rests_on);
                assert_eq!((row.agent, &row.subject), (found.agent, &found.subject));
                assert_eq!((row.run, row.project), (run.id, run.project));
                assert_eq!(row.statement, words::statement(found));
                for number in &found.numbers {
                    assert!(
                        matches!(
                            hive_analyse::findings::measure_name(&number.name),
                            Cow::Borrowed(_)
                        ),
                        "{}: {} names {}, which is not among the names of this build (findings::MEASURES)",
                        log.name(),
                        found.detector,
                        number.name
                    );
                }
                recorded += 1;
            }
        }
    }
    assert!(recorded > 20, "the logs hold findings of many detectors");
}
