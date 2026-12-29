//! The values of Hive itself in a home of the test's own. Each value is invented.

use std::fs;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration as Wait, SystemTime};

use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::handle::SecretRef;
use hive_core::time::{Duration, Timestamp};
use hive_rules::sanitizer::{Masked, mask};
use hive_testkit::runner::home::Home;

use hive_vault::matcher::Form;

use super::*;
use crate::daemon::home::write_own_file;
use crate::sanitizer::keeping::Vaults;
use crate::sanitizer::{Closed, HomeSanitizer, Known as Knows, OfVault, SentIn, Values, WithOwn};

const TOKEN: &str = "Qm7-xT2_vLk9RzA4bNc8WdE1fGh3JpS5uYt6oKi0MaX";
const PROOF: &str = "Zr4sB9wNq1LcV7tHy2-KgD6jXm8_PfE3aUo5RiC0eTb";
const KEY: &str = "h8KfY3-uWq6TzR1mVb9LsN4_dGx7CjP2oEa5IiB0cQw";
const PREVIOUS: &str = "t5JnR8_aXe2GvM7kSp4-HyD9wUc1ZfL6bQo3TiK0rCm";
const KEEPER: &str = "V2dGp7-sLy4NxB9_eQa6KtW1hRj8MuF3cZo5YiT0vEk";
const ANOTHER: &str = "k9PwC4_zHt7RbX2-nUf6JgS1mDq8VyL3aEo5KiN0pGx";

/// The most that a test waits for a thread of its own: a bound far past what it takes, which only a failure reaches.
const MOST: Wait = Wait::from_secs(30);

/// The home of a test, its sanitizer, and the clock that the test moves. At its start that clock is far behind the
/// times of the files, so that each look lists the sessions.
struct Test {
    home: Home,
    sanitizer: HomeSanitizer,
    clock: SimulatedClock,
}

impl Test {
    /// A home with these files before the first look.
    fn with(name: &str, files: &[(&str, String)]) -> Self {
        let home = Home::new(name).expect("a folder");
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(0).expect("a time"));
        let sanitizer = HomeSanitizer::of(home.folder(), Arc::new(clock.clone()));
        let test = Self {
            home,
            sanitizer,
            clock,
        };
        for (file, text) in files {
            test.writes(file, text);
        }
        test
    }

    fn writes(&self, file: &str, text: &str) {
        let path = self.home.folder().join(file);
        let (folder, name) = (path.parent().expect("a folder"), path.file_name());
        let name = name.and_then(|name| name.to_str()).expect("a name");
        write_own_file(folder, name, text.as_bytes()).expect("the file is written");
    }

    fn removes(&self, file: &str) {
        fs::remove_file(self.home.folder().join(file)).expect("the file goes");
    }

    /// The values after one more look. The sanitizer is open, whatever stands in the files.
    fn values(&self) -> Arc<Values> {
        self.sanitizer.ready();
        match self.sanitizer.known() {
            Knows::Now(values) => values,
            Knows::Before { why, .. } => panic!("it is closed: {why:?}"),
        }
    }

    /// The handles of what is found in `text` after one more look.
    fn found(&self, text: &str) -> Vec<String> {
        let hits = self.values().find(text.as_bytes());
        let handles = hits.into_iter().filter_map(|hit| match hit.secret {
            SecretRef::Handle { handle } => Some(handle.as_str().to_owned()),
            SecretRef::Pattern { .. } => None,
        });
        handles.collect()
    }
}

fn api(token: &str, proof: &str) -> String {
    format!(r#"{{"api":1,"port":47123,"token":"{token}","proof":"{proof}"}}"#)
}

fn hook_key(key: &str, previous: &str) -> String {
    format!(r#"{{"key":"{key}","previous":{previous},"turned":"2030-01-01T00:00:00Z","port":1}}"#)
}

fn reach(token: &str) -> String {
    format!(r#"{{"port":47124,"token":"{token}","proof":"{PROOF}","keeper":77,"since":0}}"#)
}

#[test]
fn each_value_of_hive_itself_is_masked_under_its_name() {
    let test = Test::with(
        "own-each",
        &[
            ("api.json", api(TOKEN, PROOF)),
            ("hook-key.json", hook_key(KEY, &format!("\"{PREVIOUS}\""))),
            ("sessions/one/keeper.json", reach(KEEPER)),
        ],
    );
    for (value, handle) in [
        (TOKEN, "vault:hive/api-token"),
        (PROOF, "vault:hive/api-proof"),
        (KEY, "vault:hive/hook-key"),
        (PREVIOUS, "vault:hive/hook-key"),
        (KEEPER, "vault:hive/keeper-token"),
    ] {
        let found = test.found(&format!("Bearer {value}"));
        assert!(found.iter().any(|one| one == handle), "{handle}: {found:?}");
        let hex: String = value.bytes().map(|byte| format!("{byte:02x}")).collect();
        assert!(!test.found(&hex).is_empty(), "{handle}, in hex");
    }
    let text = format!("curl -H 'Authorization: Bearer {TOKEN}' localhost");
    let Masked::Rewritten(masked) = mask(text.as_bytes(), &*test.values()) else {
        panic!("it is masked");
    };
    let masked = String::from_utf8(masked.into_text()).expect("a text");
    assert!(
        !masked.contains(TOKEN) && masked.contains("vault:hive/api-token"),
        "{masked}"
    );
    let sent = test.sanitizer.sent_in(None, &text);
    assert!(matches!(sent, SentIn::Found(_)), "{sent:?}");
    // The rest of the files is no secret.
    assert_eq!(
        test.found("port 47123, 47124, keeper 77, since 0, 2030-01-01T00:00:00Z"),
        [""; 0]
    );
}

/// A sanitizer over no home, and one of a home without the files, find nothing and are open.
#[test]
fn a_home_without_the_files_has_no_value_of_hive() {
    let test = Test::with("own-none", &[]);
    assert_eq!(test.found(TOKEN), [""; 0]);
    let known = test.sanitizer.known();
    assert_eq!(test.sanitizer.news(&known), None);
}

#[test]
fn a_file_that_does_not_read_closes_nothing_and_is_said_once() {
    let test = Test::with("own-half", &[("api.json", api(TOKEN, PROOF))]);
    assert!(!test.found(TOKEN).is_empty());
    test.writes("api.json", &format!("{{\"api\":1,\"token\":\"{ANOTHER}"));
    let known = |test: &Test| Knows::Now(test.values());
    let said = test.sanitizer.news(&known(&test)).expect("it is said");
    assert!(
        said.contains("api.json does not read") && !said.contains(ANOTHER),
        "{said}"
    );
    for _ in 0..3 {
        assert!(!test.found(TOKEN).is_empty(), "what was known stays known");
        assert_eq!(test.sanitizer.news(&known(&test)), None);
    }
    assert_eq!(test.sanitizer.closed(), None);
    assert_eq!(test.sanitizer.sent_in(None, "a text"), SentIn::Clean);
    // It counts as not read, so that one that was held by another for a moment is read again as it stands.
    let read = lock(&test.sanitizer.0.own.held);
    let now = seen(&test.home.folder().join("api.json"));
    assert_ne!(read.files.get(Path::new("api.json")), Some(&now));
    drop(read);
    // It has another length than the first one. One of the same length, written within one step of the clock of the file
    // system, would count as the same, which no daemon does: it writes the file once at its start.
    test.writes("api.json", &api(ANOTHER, PROOF));
    assert!(!test.found(ANOTHER).is_empty(), "it is read again");
}

/// The folder of the sessions may be anything too, and so may what stands in it.
#[test]
fn a_folder_that_does_not_list_is_said_once_and_a_stray_file_never() {
    let test = Test::with("own-stray", &[("sessions", "no folder".to_owned())]);
    let news = || test.sanitizer.news(&Knows::Now(test.values()));
    let said = news().expect("it is said");
    assert!(said.contains("sessions does not list"), "{said}");
    assert_eq!((news(), news()), (None, None));
    test.removes("sessions");
    test.writes("sessions/a-stray-file", "no folder");
    test.writes("sessions/one/keeper.json", &reach(KEEPER));
    assert!(!test.found(KEEPER).is_empty());
    assert_eq!((news(), news()), (None, None));
}

/// A daemon that starts again draws another token, and a session that ends takes its file away. The values before stand
/// in transcripts.
#[test]
fn a_value_stays_known_once_its_file_holds_another_or_is_gone() {
    let keeper = "sessions/one/keeper.json";
    let test = Test::with(
        "own-stays",
        &[("api.json", api(TOKEN, PROOF)), (keeper, reach(KEEPER))],
    );
    assert!(!test.found(TOKEN).is_empty() && !test.found(KEEPER).is_empty());
    test.writes("api.json", &api(ANOTHER, PROOF));
    test.removes(keeper);
    assert!(!test.found(ANOTHER).is_empty());
    assert!(!test.found(TOKEN).is_empty() && !test.found(KEEPER).is_empty());
    test.removes("api.json");
    assert!(!test.found(ANOTHER).is_empty());
}

/// The folder of a session is there before its keeper is.
#[test]
fn the_keeper_of_a_session_that_starts_is_found_as_soon_as_it_is_there() {
    let test = Test::with(
        "own-starts",
        &[("sessions/old/session.json", "{}".to_owned())],
    );
    assert_eq!(test.found(KEEPER), [""; 0]);
    for name in ["one", "two", "three"] {
        test.writes(&format!("sessions/{name}/session.json"), "{}");
    }
    assert_eq!(test.found(KEEPER), [""; 0]);
    test.writes("sessions/two/keeper.json", &reach(KEEPER));
    assert!(!test.found(KEEPER).is_empty());
    // One that takes longer than a start does is asked about in its turn.
    let long = u64::try_from(YOUNG_MS + 1).expect("a time");
    let long = Duration::from_millis(long).expect("a time");
    test.clock.advance(long);
    test.values();
    assert!(lock(&test.sanitizer.0.own.held).young.is_empty());
    test.writes("sessions/three/keeper.json", &reach(ANOTHER));
    let is_found = (0..4).any(|_| !test.found(ANOTHER).is_empty());
    assert!(is_found);
}

/// The clock of a file system goes in steps, so a folder that is made right behind a listing may leave the time of its
/// folder as it was.
#[test]
fn a_session_that_starts_in_the_same_step_as_the_listing_is_found() {
    let test = Test::with(
        "own-step",
        &[("sessions/old/session.json", "{}".to_owned())],
    );
    let sessions = test.home.folder().join(part::SESSIONS);
    let changed = fs::metadata(&sessions).and_then(|found| found.modified());
    let changed = changed.expect("a time");
    let since = changed.duration_since(UNIX_EPOCH).expect("a time");
    let since = u64::try_from(since.as_millis()).expect("a time");
    test.clock
        .advance(Duration::from_millis(since + 20).expect("a time"));
    let is_kept = || lock(&test.sanitizer.0.own.held).folder.is_some();
    test.values();
    assert!(!is_kept(), "the folder changed 20 ms ago");
    test.writes("sessions/one/keeper.json", &reach(KEEPER));
    sets_time(&sessions, changed);
    assert!(!test.found(KEEPER).is_empty());
    test.clock
        .advance(Duration::from_millis(200).expect("a time"));
    test.values();
    assert!(is_kept(), "the folder changed 220 ms ago");
    test.writes("sessions/two/keeper.json", &reach(ANOTHER));
    sets_time(&sessions, changed + Wait::from_millis(210));
    assert!(!test.found(ANOTHER).is_empty(), "its time is another");
}

/// Gives `folder` this time as that of its last change.
fn sets_time(folder: &Path, time: SystemTime) {
    let mut options = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES,
        };
        options
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    let opened = options.read(true).open(folder);
    opened
        .and_then(|folder| folder.set_modified(time))
        .expect("the folder takes the time");
}

/// More sessions than one look asks about came and have no keeper, as where each start failed.
#[test]
fn the_keeper_of_the_newest_session_is_found_beside_many_without_one() {
    let test = Test::with(
        "own-newest",
        &[("sessions/old/session.json", "{}".to_owned())],
    );
    test.values();
    for n in 0..3 * YOUNG_MOST {
        test.writes(&format!("sessions/s{n}/session.json"), "{}");
        test.values();
    }
    test.writes("sessions/new/session.json", "{}");
    for _ in 0..5 {
        test.values();
        let held = lock(&test.sanitizer.0.own.held);
        let next = held.young.front().map(|(name, _)| name.clone());
        assert_eq!(next, Some("new".into()), "it is asked about at each look");
    }
    test.writes("sessions/new/keeper.json", &reach(KEEPER));
    assert!(!test.found(KEEPER).is_empty(), "the newest at once");
    test.writes("sessions/s1/keeper.json", &reach(ANOTHER));
    let is_found = (0..YOUNG_MOST).any(|_| !test.found(ANOTHER).is_empty());
    assert!(is_found, "an older one in its turn");
}

/// The first sessions of a home, whose folder is not there before.
#[test]
fn the_keepers_of_the_first_sessions_are_found_as_soon_as_they_are_there() {
    let test = Test::with("own-first", &[]);
    assert_eq!(test.found(KEEPER), [""; 0]);
    for n in 0..6 {
        test.writes(&format!("sessions/s{n}/session.json"), "{}");
    }
    assert_eq!(test.found(KEEPER), [""; 0]);
    test.writes("sessions/s5/keeper.json", &reach(KEEPER));
    assert!(!test.found(KEEPER).is_empty());
}

/// A folder whose session ended long ago can get another keeper. Its turn comes, however many there are.
#[test]
fn another_keeper_in_a_folder_that_was_there_is_found_in_its_turn() {
    let files: Vec<(String, String)> = (0..40)
        .map(|n| (format!("sessions/s{n}/session.json"), "{}".to_owned()))
        .collect();
    let files: Vec<(&str, String)> = (files.iter())
        .map(|(file, text)| (file.as_str(), text.clone()))
        .collect();
    let test = Test::with("own-turns", &files);
    test.writes("sessions/s39/keeper.json", &reach(ANOTHER));
    assert!(
        !test.found(ANOTHER).is_empty(),
        "the first look asks about each"
    );
    test.writes("sessions/s7/keeper.json", &reach(KEEPER));
    let is_found = (0..=40 / IN_TURN).any(|_| !test.found(KEEPER).is_empty());
    assert!(is_found);
}

/// What a file of the home holds in the place of a key may be anything. A word or a number is masked in no text.
#[test]
fn nothing_that_reads_as_a_word_or_a_number_is_taken() {
    for value in [
        "",
        "47123",
        "Qm7-xT2_vLk9RzA",
        "Qm7-xT2_vLk9RzA4bNc8WdE1fGh3JpS",
        "12345678901234567890",
        "0123456789012345",
        "a-word-of-the-project",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "The token of the daemon 1",
        "THE token of the daemon of Hive, 1 of 2",
        "2030-01-01_00-00-00_1234567890123",
        "a-word-of-the-project-and-another-one",
    ] {
        assert!(!is_drawn(value), "{value}");
    }
    for value in [TOKEN, PROOF, KEY, PREVIOUS, KEEPER, ANOTHER] {
        assert!(is_drawn(value), "{value}");
    }
    let test = Test::with(
        "own-words",
        &[("api.json", api("a-word-of-the-project", "8080"))],
    );
    assert_eq!(test.found("a-word-of-the-project on 8080"), [""; 0]);
}

/// What is asked about the rows of a text alone finds what the matcher finds in the whole of it, wherever a value stands
/// and whatever stands beside it.
#[test]
fn a_text_gives_the_same_by_its_rows_as_whole() {
    let test = Test::with("own-rows", &[("api.json", api(TOKEN, PROOF))]);
    test.sanitizer.ready();
    let by_rows = OfHive(test.sanitizer.0.own.matcher());
    let encoded = |form: Form, value: &str| {
        String::from_utf8(form.encode(value.as_bytes()).to_vec()).expect("a text")
    };
    let mut texts = vec![String::new(), "a".repeat(200), "a b ".repeat(50)];
    for form in Form::ALL {
        for value in [TOKEN, PROOF] {
            let value = encoded(form, value);
            for before in [
                "",
                " ",
                "\"",
                "abc",
                "=",
                "a.b/",
                &"x".repeat(31),
                &"y ".repeat(40),
            ] {
                for behind in ["", " ", "\"}", "==\n", "abcd", &" z".repeat(40)] {
                    texts.push(format!("{before}{value}{behind}"));
                    texts.push(format!("{before}{value}{behind}{value}"));
                }
            }
        }
    }
    let mut found = 0;
    for text in &texts {
        let whole: Vec<_> = by_rows.0.find(text.as_bytes());
        let whole: Vec<_> = (whole.into_iter())
            .map(|span| (span.start, span.end, span.handle))
            .collect();
        let rows = by_rows.find(text.as_bytes()).into_iter().map(|hit| {
            let SecretRef::Handle { handle } = hit.secret else {
                panic!("{text}: a pattern");
            };
            (hit.start, hit.end, handle)
        });
        assert_eq!(rows.collect::<Vec<_>>(), whole, "{text}");
        found += whole.len();
    }
    assert!(found >= texts.len() - 3, "{found} of {}", texts.len());
    // A text without a row is asked about nowhere.
    assert_eq!(rows(b"let answer = shop.orders(42);").count(), 0);
    let row = "a".repeat(SHORTEST);
    assert!(rows(row.as_bytes()).eq(std::iter::once(0..SHORTEST)));
    assert_eq!(rows(&row.as_bytes()[1..]).count(), 0);
    let behind = format!("a word: {row}");
    assert!(rows(behind.as_bytes()).eq(std::iter::once(8..8 + SHORTEST)));
}

/// A session that starts brings a value. The texts that the others are searching then are not held for it.
#[test]
fn a_new_value_makes_no_other_values_of_those_that_a_text_was_searched_by() {
    let test = Test::with("own-same", &[("api.json", api(TOKEN, PROOF))]);
    let before = test.values();
    test.writes("sessions/one/keeper.json", &reach(KEEPER));
    let after = test.values();
    assert!(!Arc::ptr_eq(&before, &after), "it finds one more value");
    assert!(before.are_those_of(&after));
}

/// Until the first look ended nobody knows a value, so each waits for it. Behind it nobody waits for a look that runs.
#[test]
fn the_first_look_is_waited_for_and_no_later_one() {
    let test = Test::with("own-waits", &[("api.json", api(TOKEN, PROOF))]);
    let own = &test.sanitizer.0.own;
    let now = test.clock.now();
    thread::scope(|threads| {
        let held = lock(&own.held);
        let first = threads.spawn(|| {
            own.looks(now);
            own.matcher().longest()
        });
        // One that does not wait ends within these turns.
        for _ in 0..100_000 {
            if first.is_finished() {
                break;
            }
            thread::yield_now();
        }
        drop(held);
        assert!(first.join().expect("it looks") > 0, "it waited");

        let (says, hears) = mpsc::channel();
        let held = lock(&own.held);
        threads.spawn(move || {
            own.looks(now);
            let _ = says.send(own.matcher().longest());
        });
        let known = hears.recv_timeout(MOST);
        drop(held);
        assert!(known.is_ok_and(|known| known > 0), "it did not wait");
    });
}

/// How much of a text is held back while it comes in pieces, and the words of the log, where the vault guards a value,
/// where it guards none, and beside the values of Hive.
#[test]
fn the_values_of_hive_count_for_the_length_and_not_for_the_vault() {
    let test = Test::with("own-both", &[("api.json", api(TOKEN, PROOF))]);
    let values = test.values();
    let own = values.known.own.clone();
    let key = MatchKey::from_bytes([7; 32]);
    let mut known = Known::under(key.id());
    let handle = Handle::try_from("vault:shop/pin".to_owned()).expect("a handle");
    let prints = Known::prints_of(&key, &handle, b"mR4-tX9qLw2_bN7c").expect("a value");
    known.put(&handle, prints);
    let vault = OfVault(Arc::new(Matcher::of(key, known)));
    assert!(vault.longest() > 0 && vault.longest() < own.longest());
    let both = WithOwn {
        vault,
        since: Vaults::default(),
        own,
    };
    assert_eq!(both.longest(), both.own.longest());

    let why = Closed("the vault does not open".to_owned());
    let values = Some(values);
    let said = test.sanitizer.news(&Knows::Before { values, why });
    let said = said.expect("it is said");
    assert!(
        said.ends_with("not against the values of the vault"),
        "{said}"
    );
}
