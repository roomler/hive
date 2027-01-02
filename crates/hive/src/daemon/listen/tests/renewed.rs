//! A start over a store that SQLite calls damaged: it makes a new one of what still reads, says so while it does, and
//! serves.

use super::*;
use crate::daemon::logs::LOGS;

/// The home of a daemon before whose log holds a run, and the store of which names one of its pages free and uses it. It
/// gives the events that the store held.
fn damaged(word: &str) -> (TestHome, Vec<String>) {
    let home = TestHome::new(word).expect("a home of the test");
    stop(started(&home)).expect("the daemon before stops");
    let log = hive_testkit::mock_api::golden::GoldenLog::read(
        &hive_testkit::golden::logs().join("permission"),
    )
    .unwrap_or_else(|why| panic!("{why}"));
    let mut store = store_of(&home);
    store.append(log.texts).expect("the store takes the log");
    let texts = texts_of(&store);
    store.close().expect("the store closes");
    // The last writer did not close it.
    drop(store_of(&home));
    let file = home.folder().join(hive_store::sqlite::FILE);
    let mut bytes = fs::read(&file).expect("the file reads");
    // The header names the first page of the list of the free ones, and how many there are.
    bytes[32..36].copy_from_slice(&2_u32.to_be_bytes());
    bytes[36..40].copy_from_slice(&1_u32.to_be_bytes());
    fs::write(&file, bytes).expect("the file is written");
    (home, texts)
}

fn store_of(home: &TestHome) -> SqliteStore {
    let clock = SimulatedClock::new(Timestamp::MIN);
    SqliteStore::open(
        home.folder(),
        draw(&clock, &SeededEntropy::new(9)).expect("a draw"),
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .expect("the store of the home opens")
    .store
}

/// The texts of the first events of a store.
fn texts_of(store: &SqliteStore) -> Vec<String> {
    let most = NonZeroUsize::new(1_000).expect("a page");
    let page = store.reader().read(&Scope::All, None, most);
    let page = page.expect("the log reads");
    let events = page.entries.iter().filter_map(Entry::event);
    events.map(|stored| stored.text.get().to_owned()).collect()
}

/// The start says that its store is damaged while it makes the new one, and what came of it once it did, with where the old
/// file is. It serves with every event, and the next start has nothing to say of it.
#[test]
fn a_start_makes_a_damaged_store_anew_and_says_so() {
    let (home, texts) = damaged("says-renews");
    assert!(!texts.is_empty());
    let clock = Arc::new(Looks {
        at: Timestamp::from_unix_millis(1_893_456_000_000).expect("a time"),
        home: home.folder().to_owned(),
        seen: Mutex::default(),
    });
    let (diagnostics, queue) = Diagnostics::new();
    let started = start_from(
        &Config {
            home: home.folder().to_owned(),
            until_stdin_ends: false,
            detached: false,
            dev: None,
        },
        Arc::clone(&clock) as Arc<dyn Clock>,
        Arc::new(SeededEntropy::new(7)),
        diagnostics,
        |folder: &Path| read_api_file(folder),
        None,
        NEVER,
    )
    .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let seen = clock.seen.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(seen.contains(&(Some(Step::Renews), false)), "{seen:?}");
    drop(seen);
    stop(started).expect("the daemon stops");
    let said = queue.taken();
    let kept = hive_store::sqlite::anew::kept(home.folder()).expect("the home reads");
    let [kept] = &kept[..] else {
        panic!("one old file is kept: {kept:?}");
    };
    for words in [
        "the file of the store was damaged (",
        "Hive made a new one of everything that still read. It holds every event that the damaged file names, ",
        " in all. The last ones before the stop may be missing, and nothing would name them. The damaged file",
        &format!("is kept as {}", kept.file.display()),
        "you may delete it",
        "the store was checked, as its last writer did not stop cleanly",
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    let store = store_of(&home);
    assert_eq!(texts_of(&store)[..texts.len()], texts);
    store.close().expect("the store closes");
    // The daemon of the test writes no log, so nothing but the old file tells the next start of it, and a log that names it ends that.
    let says = || {
        let (diagnostics, queue) = Diagnostics::new();
        stop(started_saying(&home, diagnostics)).expect("the daemon stops");
        queue.taken()
    };
    let said = says();
    for words in [
        &format!(
            "that still read, at {}. No log of this home says so",
            kept.at
        ),
        "No event is known to be lost with it. The damaged file",
        &format!("is kept as {}", kept.file.display()),
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    assert_eq!(said.matches("damaged,").count(), 1, "{said}");
    let logs = home.folder().join(LOGS);
    fs::create_dir_all(&logs).expect("the folder is made");
    let rotated = Rotating::file_of(&logs, Rotation::DAEMON.kept);
    fs::write(rotated, format!("is kept as {}. Hive", kept.file.display())).expect("it is written");
    let said = says();
    assert!(!said.contains("damaged"), "{said}");
}

/// The words of a start that finds an old file which no log names say what the name of that file says.
#[test]
fn the_words_of_a_new_file_that_no_log_names_say_what_is_known() {
    let said = |lost| {
        unsaid_line(&OldFile {
            at: Timestamp::MIN,
            lost,
            file: PathBuf::from("the old file"),
        })
    };
    let known = "No event is known to be lost with it. The damaged file is kept as the old file";
    assert!(said(0).contains(known), "{}", said(0));
    for (lost, words) in [
        (1, "At least 1 event could"),
        (2, "At least 2 events could"),
    ] {
        let said = said(lost);
        assert!(
            said.contains(words) && said.contains("`hive db check`"),
            "{said}"
        );
    }
    // The name does not say whether a part of another table is lost.
    assert!(!said(0).contains("delete"), "{}", said(0));
}

/// The words name what is lost by its number, and what was wrong by its first problem. The number is the least that it can be where a part
/// of a table is lost as well, and after a stop that was not clean nobody knows of the last events.
#[test]
fn the_words_of_a_new_file_say_how_many_events_are_lost() {
    let renewed =
        |problems: &[&str], (held, lost), changed, tables: &[&'static str], was_closed| {
            let file = PathBuf::from("the old file");
            let renewed = Renewed {
                problems: problems.iter().map(|one| (*one).to_owned()).collect(),
                kept: hive_store::sqlite::anew::Kept {
                    at: Timestamp::MIN,
                    lost,
                    file,
                },
                was_closed,
                held,
                changed,
                tables: tables.to_vec(),
                cut: 0,
                unended: 0,
                ends_open: false,
            };
            renewed_line(&renewed)
        };
    let problems = ["a page", "a row", "a key"];
    let said = renewed(&problems, (12, 2), 3, &["names", "moved"], true);
    for words in [
        "damaged (a page; and 2 more)",
        "It holds 10 events, and at least 2 events could not be read any more",
        "`hive db check`",
        "names what is left. 3 events have another text than the one that came, and `hive db check` names them. A part",
        "A part of these tables of the store is lost: names, moved. The damaged file",
        "is kept as the old file. Hive does not use it any more and never removes it. A part of what the new one lacks may still be found there, so keep it until",
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    assert!(!said.contains("delete"), "{said}");
    let missing = "The last ones before the stop may be missing, and nothing would name them.";
    assert!(!said.contains(missing), "{said}");
    let said = renewed(&["a page"], (12, 1), 1, &[], false);
    for words in [
        "It holds 11 events, and 1 event could not be read any more.",
        &format!("names what is left. {missing} 1 event has another text"),
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    let said = renewed(&["a page"], (12, 0), 0, &[], true);
    assert!(!said.contains("another text"), "{said}");
    assert!(said.contains("damaged (a page), and"), "{said}");
    let every =
        "It holds every event that the damaged file names, 12 in all. The damaged file is kept";
    assert!(said.contains(every), "{said}");
    assert!(
        said.contains("never removes it: you may delete it"),
        "{said}"
    );
    assert!(!said.contains("could not be read"), "{said}");
    assert!(!said.contains("cut"), "{said}");
    assert!(!said.contains("without its end"), "{said}");
    assert!(!said.contains("tables"), "{said}");
}

/// A start that goes on with a damaged file says what is wrong with it and why no new one was made, and whether the next start tries again.
#[test]
fn a_start_that_goes_on_with_a_damaged_file_says_why() {
    for (for_now, again) in [(false, ""), (true, " The next start tries again.")] {
        let said = left_line(&Left {
            problems: vec!["a page".to_owned(), "a row".to_owned()],
            why: "1,200 events do not read".to_owned(),
            for_now,
        });
        for words in [
            "the file of the store is damaged (a page; and 1 more), and Hive made no new one of it: 1,200 events do not read.",
            &format!(
                "read.{again} It goes on with the file as it is, and ends where it needs a page that does not read. What it writes there can be lost"
            ),
            "`hive db check`",
        ] {
            assert!(said.contains(words), "{words:?} is not in {said}");
        }
    }
}

/// A page of the log that did not read is told, though no event is known to be missing.
#[test]
fn the_words_of_a_new_file_claim_no_every_where_a_page_of_the_log_did_not_read() {
    let renewed = Renewed {
        problems: vec!["a page".to_owned()],
        kept: hive_store::sqlite::anew::Kept {
            at: Timestamp::MIN,
            lost: 0,
            file: PathBuf::from("the old file"),
        },
        was_closed: true,
        held: 12,
        changed: 0,
        tables: vec!["events"],
        cut: 0,
        unended: 0,
        ends_open: false,
    };
    let said = renewed_line(&renewed);
    for words in [
        "It holds 12 events. A page of the log did not read, and no event is known to be missing with it.",
        "A part of these tables of the store is lost: events.",
    ] {
        assert!(said.contains(words), "{words:?} is not in {said}");
    }
    assert!(!said.contains("every event"), "{said}");
    assert!(!said.contains("delete"), "{said}");
}

/// Of a commit that may have been cut the words say so, and no more than is known: its events count neither as held nor as lost.
#[test]
fn the_words_of_a_new_file_say_that_a_commit_may_have_been_cut() {
    for (cut, many) in [(1, "1 event"), (3, "3 events")] {
        let renewed = Renewed {
            problems: vec!["a page".to_owned()],
            kept: OldFile {
                at: Timestamp::MIN,
                lost: 0,
                file: PathBuf::from("the old file"),
            },
            was_closed: false,
            held: 12,
            changed: 0,
            tables: Vec::new(),
            cut,
            unended: 0,
            ends_open: true,
        };
        let said = renewed_line(&renewed);
        for words in [
            "It holds 12 events. The last ones before",
            "a commit may have been cut there",
            &format!("nobody can tell, so {many} of it at the most count as no loss."),
            "so keep it until",
        ] {
            assert!(said.contains(words), "{words:?} is not in {said}");
        }
        assert!(!said.contains("every event"), "{said}");
        assert!(!said.contains("delete"), "{said}");
        assert!(!said.contains(OPEN), "{said}");
    }
}

/// What the words say of an end of the journal that names no change.
const OPEN: &str = " A part of its journal is of no commit that ended, or does not hold, and nobody can tell which events were in it. The";

/// The journal has such an end, and nothing says what was in it. So the words call nothing whole and the person keeps both, also where the
/// last writer closed the file and where an event is lost beside that.
#[test]
fn the_words_of_a_new_file_say_that_the_end_of_the_journal_names_nothing() {
    for (ends_open, was_closed, lost) in [
        (true, false, 0),
        (true, true, 0),
        (true, false, 2),
        (false, false, 0),
    ] {
        let said = renewed_line(&Renewed {
            problems: vec!["a page".to_owned()],
            kept: OldFile {
                at: Timestamp::MIN,
                lost,
                file: PathBuf::from("the old file"),
            },
            was_closed,
            held: 12,
            changed: 0,
            tables: Vec::new(),
            cut: 0,
            unended: 0,
            ends_open,
        });
        assert_eq!(said.contains(OPEN), ends_open, "{said}");
        assert_eq!(said.contains("so keep it until"), ends_open, "{said}");
        assert_eq!(said.contains("you may delete it"), !ends_open, "{said}");
        assert_eq!(said.contains("every event"), !ends_open, "{said}");
        let holds = format!("It holds {} events", 12 - lost);
        assert_eq!(said.contains(&holds), ends_open, "{said}");
    }
}

/// Of a commit without its end the words say that the new file has none of it, and that whoever wrote it may have been told otherwise, as a
/// hook is. Its events stand in the old journal alone, so the person keeps both.
#[test]
fn the_words_of_a_new_file_say_that_the_journal_ends_in_a_commit_without_its_end() {
    for (unended, many) in [(1, "1 event"), (6, "6 events")] {
        let said = renewed_line(&Renewed {
            problems: vec!["a page".to_owned()],
            kept: OldFile {
                at: Timestamp::MIN,
                lost: 0,
                file: PathBuf::from("the old file"),
            },
            was_closed: false,
            held: 12,
            changed: 0,
            tables: Vec::new(),
            cut: 0,
            unended,
            ends_open: true,
        });
        for words in [
            "It holds 12 events. The last ones before",
            &format!("ends in a commit without its end, of {many} at the most"),
            "may have been told that they were taken",
            "so keep it until",
        ] {
            assert!(said.contains(words), "{words:?} is not in {said}");
        }
        assert!(!said.contains(OPEN), "{said}");
        assert!(!said.contains("every event"), "{said}");
        assert!(!said.contains("delete"), "{said}");
    }
}

/// An old file that had a journal is kept with it, and the words name both.
#[test]
fn the_words_of_a_new_file_name_the_journal_of_the_old_one() {
    let home = TestHome::new("says-journal").expect("a home of the test");
    let file = home
        .folder()
        .join("hive.db.damaged-2026-05-04T03-02-01Z-lost-0");
    let journal = home
        .folder()
        .join("hive.db.damaged-2026-05-04T03-02-01Z-lost-0-wal");
    for of in [&file, &journal] {
        fs::write(of, "a part").expect("the file is written");
    }
    let renewed = Renewed {
        problems: vec!["a page".to_owned()],
        kept: hive_store::sqlite::anew::Kept {
            at: Timestamp::MIN,
            lost: 0,
            file: file.clone(),
        },
        was_closed: true,
        held: 12,
        changed: 0,
        tables: Vec::new(),
        cut: 0,
        unended: 0,
        ends_open: false,
    };
    for (lost, words) in [
        (0, "never removes them: you may delete both"),
        (
            1,
            "never removes them. A part of what the new one lacks may still be found there, so keep both",
        ),
    ] {
        let mut renewed = renewed.clone();
        renewed.kept.lost = lost;
        let said = renewed_line(&renewed);
        let (file, journal) = (file.display(), journal.display());
        for words in [
            &format!("is kept as {file}, and its journal as {journal}. Hive"),
            words,
        ] {
            assert!(said.contains(words), "{words:?} is not in {said}");
        }
    }
}
