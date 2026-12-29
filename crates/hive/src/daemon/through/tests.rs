//! The door of a job by itself: what it makes of an input, what each reading is for, and that no job
//! of the crate appends without it. The values are invented.

use std::num::NonZeroUsize;
use std::path::Path;

use hive_adapter::{Asked, Seen};
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::secret;
use hive_core::id::{ExternalId, SessionId, WorkspaceId};
use hive_core::strategy::examples;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Checked, MemoryStore, NoSanitizer, Reader as _, Scope, Store as _, StoreId,
};
use serde_json::{Value, json};

use super::*;
use crate::daemon::hub::testing::Noted;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// The door of a job over a vault that guards [`VALUE`].
fn through() -> JobDoor {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    JobDoor::of(Some(&sanitizer))
}

fn folder(text: &str) -> Folder {
    Folder::new(text.to_owned()).expect("a folder")
}

/// The text of an event whose folder holds `word`.
pub(crate) fn event(word: &str) -> String {
    let event = examples()
        .into_iter()
        .find(|event| event.data.name() == "workspace.recorded")
        .expect("an example of every kind");
    let mut event = serde_json::to_value(&event).expect("an event is JSON");
    event["data"]["folder"] = format!("/srv/{word}").into();
    event.to_string()
}

/// What the adapter reads of `input`, and what the person is told of it, or `None` where nothing was
/// found in it.
fn read(door: &JobDoor, input: &str) -> Option<(String, Option<String>)> {
    let masked = door.input(input.as_bytes())?;
    let text = String::from_utf8(masked.text.to_vec()).expect("text");
    Some((text, masked.withheld.map(|said| said.to_string())))
}

/// A text with more layers of escapes than are read.
fn deep() -> String {
    format!("\\{}", "x5c".repeat(40))
}

#[test]
fn an_input_is_masked_line_by_line_and_a_clean_one_is_none() {
    let line = |word: &str| format!("{}\n", serde_json::json!({ "cwd": word, "n": 1 }));
    let through = through();
    assert_eq!(read(&through, &line("src")), None);
    let input = [line("a"), line(VALUE), "no JSON\n".to_owned()].concat();
    let masked = [line("a"), line(HANDLE), "no JSON\n".to_owned()].concat();
    assert_eq!(read(&through, &input), Some((masked, None)));
    assert_eq!(read(&JobDoor::of(None), &line(VALUE)), None);
}

/// What was found in a hook is told by the place at which it stood in the input that came, wherever the hook begins there
/// and on however many lines it is written. The folder beside the text holds a value as well.
#[test]
fn a_secret_is_found_in_the_text_of_a_hook_however_it_is_laid_out() {
    let hook = |prompt: &str| {
        let input =
            json!({ "hook_event_name": "UserPromptSubmit", "cwd": VALUE, "prompt": prompt });
        let laid_out = serde_json::to_string_pretty(&input).expect("JSON");
        [
            input.to_string(),
            format!("{}{input}\n", "\n".repeat(1_000)),
            format!("{laid_out}\n"),
        ]
    };
    for (prompt, is_found) in [(format!("use {VALUE}"), true), ("hello".to_owned(), false)] {
        for input in hook(&prompt) {
            let read = AsRead::of(through(), input.as_bytes());
            assert!(read.masked.is_some(), "{input}");
            assert_eq!(read.found().is_some(), is_found, "{input}");
        }
    }
}

/// A line that cannot be searched to its end is read without what was held of it, whether that holds a
/// value or not, and the line beside it as it came. The person is told how much is missing, and why.
#[test]
fn a_line_that_is_held_is_never_read_as_it_came() {
    let through = through();
    let line = |prompt: serde_json::Value| {
        format!(
            "{}\n",
            serde_json::json!({ "prompt": prompt, "session_id": "s1" })
        )
    };
    let words = "[withheld: too many layers of escapes to search it for secrets";
    for (said, holds) in [
        (deep(), String::new()),
        (
            format!("{VALUE} {}", deep()),
            format!(", and it holds {HANDLE}"),
        ),
    ] {
        let input = [line(said.into()), line("go on".into())].concat();
        let read_as = [line("".into()), line("go on".into())].concat();
        let told = format!("1 of its texts are not in the log: {words}{holds}]");
        assert_eq!(read(&through, &input), Some((read_as, Some(told))));
    }
}

/// An input whose lines are one JSON value is read as one, so that what is held of it costs one string
/// and not the line that it stands on.
#[test]
fn an_input_on_several_lines_stays_one_value() {
    let through = through();
    let input = json!({ "prompt": deep(), "session_id": "s1", "cwd": VALUE });
    let input = serde_json::to_string_pretty(&input).expect("JSON");
    assert!(input.lines().count() > 3);
    for input in [input.clone(), format!("{input}\n")] {
        let (text, told) = read(&through, &input).expect("it was found");
        let now: Value = serde_json::from_str(&text).expect("it stays JSON");
        assert_eq!(
            now,
            json!({ "prompt": "", "session_id": "s1", "cwd": HANDLE })
        );
        assert!(told.is_some_and(|told| told.starts_with("1 of its texts")));
    }
}

/// The name of a member that is held keeps the words, since no reader asks for it, and the values beside
/// it are read. Of a line that is held as a whole nothing is read, and it still counts as a line.
#[test]
fn a_held_name_of_a_member_costs_no_other_field() {
    let through = through();
    let input = format!(
        "{}\n",
        serde_json::json!({ deep(): deep(), "session_id": "s1" })
    );
    let (text, told) = read(&through, &input).expect("it was found");
    let now: serde_json::Value = serde_json::from_str(&text).expect("the line stays JSON");
    assert_eq!(now["session_id"], "s1");
    assert_eq!(text.matches("[withheld").count(), 1, "{text}");
    assert_eq!(text.matches("\"\"").count(), 1, "{text}");
    assert!(told.is_some_and(|told| told.starts_with("2 of its texts")));
    let whole = format!("no JSON {}\n", deep());
    let (text, told) = read(&through, &[whole.as_str(), "{}\n"].concat()).expect("it was found");
    assert_eq!(text, "\"\"\n{}\n");
    assert!(told.is_some());
}

/// The base64 of `bytes`, without padding.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digits = |three: &[u8]| {
        let group = (0..3).fold(0, |group, n| {
            group << 8 | u32::from(three.get(n).copied().unwrap_or(0))
        });
        let digit = move |n: usize| char::from(DIGITS[(group >> (18 - 6 * n)) as usize & 63]);
        (0..=three.len()).map(digit).collect::<String>()
    };
    bytes.chunks(3).map(digits).collect()
}

/// The words of a call pass by the search of their input as they pass by a search of the words alone,
/// whatever stands beside them: no way to write the value is found in the words and not in the input, and
/// what is harmless stays so. An escape, a run of base64 or of digits, and a mark of a shell beside the
/// words could each make another text of their border.
#[test]
fn words_pass_with_their_input_as_they_pass_alone() {
    let (sanitizer, ..) = guarding();
    sanitizer.ready();
    let each = |write: fn(u8) -> String| VALUE.bytes().map(write).collect::<String>();
    let quoted = |text: &str| serde_json::to_string(text).expect("a string of JSON");
    let ways = [
        quoted(VALUE),
        quoted(&quoted(&quoted(VALUE))),
        format!("\"{}\"", each(|byte| format!("\\u{byte:04x}"))),
        quoted(&each(|byte| format!("\\x{byte:02x}"))),
        quoted(&each(|byte| format!("%{byte:02X}"))),
        quoted(&each(|byte| format!("%25{byte:02x}"))),
        quoted(&each(|byte| format!("{byte:02x}"))),
        quoted(&base64(VALUE.as_bytes())),
        quoted(&base64(format!("a{VALUE}b").as_bytes())),
        quoted(&base64(format!("ab{VALUE}").as_bytes())),
    ];
    let harmless = [
        "\"a word\"",
        "\"\\\\\"",
        "\"%2\"",
        "\"'\"",
        "\"41\"",
        "7",
        "null",
    ];
    let besides = [
        "a word", "\\", "\\\\", "\\x", "\\u00", "%", "%2", "'", "'\\'", "'\"'", "QUJD", "41", "\"",
    ];
    for (words, holds) in (ways.iter().map(|way| (way.as_str(), true)))
        .chain(harmless.iter().map(|word| (*word, false)))
    {
        for call in [
            words.to_owned(),
            format!("{{\"a\":{words}}}"),
            format!("[{words}]"),
        ] {
            let alone = sanitizer.check(secret::Door::Stored {}, call.as_bytes());
            assert_eq!(alone != Checked::Clean, holds, "{call}");
            for beside in besides.map(quoted) {
                for gap in ["", " ", "\n"] {
                    let input =
                        format!("{{{beside}:{gap}{call}{gap},\"b\":[{beside},{gap}{beside}]}}");
                    let door = JobDoor::of(Some(&sanitizer));
                    let (door, masked) = AsRead::of(door, input.as_bytes()).into_parts();
                    assert!(door.whole, "{input}");
                    let read = masked.map_or_else(|| input.as_bytes().into(), |masked| masked.text);
                    let calls = door.calls((input.as_bytes(), &read), &NoSanitizer);
                    let with = calls.check(secret::Door::Stored {}, call.as_bytes());
                    let expected = if holds { Checked::Held } else { Checked::Clean };
                    assert_eq!(with, expected, "{input}");
                }
            }
        }
    }
}

/// How the doors of a test say something, to `person` and in events.
pub(crate) fn says(person: &Diagnostics) -> Says {
    let at = Timestamp::from_unix_millis(7).expect("a time");
    let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
    let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(7));
    Says::new(person, NodeId::new(at, [2; 10]), &clock, &entropy)
}

/// Of a hook in which nobody finds the text that it is about, each secret counts that no other hook told: a text that
/// stands there twice, one that is no UTF-8, one under another name, and one in a member that is not there.
#[test]
fn the_secrets_of_a_text_that_nobody_finds_are_counted() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-other-value")]);
    sanitizer.ready();
    let value = serde_json::to_string(VALUE).expect("a text");
    let both = format!("[{value},{value},\"planted-other-value\"]");
    let place =
        r#""cwd":"/srv/planted-other-value","transcript_path":"/srv/planted-other-value/a""#;
    let input = |point: &str, more: &str| {
        format!(r#"{{"hook_event_name":"{point}",{place},"tool_name":"Bash",{more}}}"#)
    };
    let of = |member: &str| format!(r#""{member}":{both}"#);
    let twice = |member: &str| format!(r#""{member}":1,"{member}":{both}"#);
    for (point, member) in [
        ("UserPromptSubmit", "prompt"),
        ("PreToolUse", "tool_input"),
        ("PostToolUse", "tool_response"),
        ("PostToolUseFailure", "error"),
    ] {
        let mut invalid = input(point, &of(member)).into_bytes();
        let at = invalid.len() - 3;
        invalid[at] = 0xff;
        for (what, input, found, unplaced) in [
            ("read", input(point, &of(member)).into_bytes(), true, 0),
            (
                "clean",
                input(point, &format!(r#""{member}":"a""#)).into_bytes(),
                false,
                0,
            ),
            ("twice", input(point, &twice(member)).into_bytes(), false, 2),
            ("no UTF-8", invalid, false, 2),
            (
                "renamed",
                input(point, &of("renamed")).into_bytes(),
                false,
                2,
            ),
            (
                "missing",
                input(point, r#""renamed":1"#).into_bytes(),
                false,
                0,
            ),
        ] {
            let read = AsRead::of(JobDoor::of(Some(&sanitizer)), &input);
            let is = (read.found().is_some(), read.unplaced());
            assert_eq!(is, (found, unplaced), "{point}, {what}");
        }
    }
    let count =
        |input: &str| AsRead::of(JobDoor::of(Some(&sanitizer)), input.as_bytes()).unplaced();
    // Where its own text reads, another member says nothing of what the model was given.
    let beside = format!("\"prompt\":\"a\",{}", of("renamed"));
    assert_eq!(count(&input("UserPromptSubmit", &beside)), 0);
    // The input of a call was told by the hook before it.
    let call = format!("{},\"renamed\":{value}", of("tool_input"));
    assert_eq!(count(&input("PostToolUse", &call)), 1);
    // What a hook of another kind holds came in another one, and one that names no kind is read by nobody.
    assert_eq!(count(&input("PostToolBatch", &of("tool_calls"))), 0);
    assert_eq!(count(&format!("{{{}}}", of("prompt"))), 2);
}

/// A hook is known by the whole of its stamp: the hook of another session in the same millisecond is said as well.
#[test]
fn a_hook_of_the_same_millisecond_is_another_one() {
    let (diagnostics, queue) = Diagnostics::new();
    let says = says(&diagnostics);
    let door = JobDoor::of(None).saying(&says);
    let stamp = |seed: &str| -> Stamp {
        let text = format!("1893484800000.{}", seed.repeat(16));
        Stamp::parse(&text).expect("a stamp")
    };
    for (seed, is_new) in [("0a", true), ("0b", true), ("0a", false), ("0b", false)] {
        door.unread(1, Some(stamp(seed)));
        assert_eq!(!queue.taken().is_empty(), is_new, "{seed}");
    }
}

/// The person is told once that the sanitizer closed, also by the door of a hook, which takes the values
/// before it has anybody to tell. The log of the events says it as well: each job brings the same event
/// beside its first text, also where the batch of the job before failed, and another where the sanitizer
/// closes again.
#[test]
fn a_door_says_once_that_the_sanitizer_closed() {
    let (sanitizer, told, _) = guarding();
    let passed = |passed: Passed| -> Vec<Value> {
        let also = passed.also.iter().map(serde_json::to_value);
        also.map(|event| event.expect("JSON")).collect()
    };
    sanitizer.ready();
    told.closes(Some("the key is out of reach"));
    told.guards(&[]);
    sanitizer.ready();
    let (diagnostics, queue) = Diagnostics::new();
    let says = says(&diagnostics);
    let read = || AsRead::of(JobDoor::of(Some(&sanitizer)).saying(&says), b"{}");
    let (door, _) = read().into_parts();
    let first = passed(door.stored(event("src")));
    let unchecked = json!({ "door": { "kind": "stored" }, "secret": null, "event": null });
    assert_eq!(first.len(), 1);
    assert_eq!(
        (&first[0]["kind"], &first[0]["data"]),
        (&json!("secret.passed"), &unchecked)
    );
    assert_eq!(passed(door.stored(event("src"))), Vec::<Value>::new());
    let said = queue.taken();
    let closed = "hive daemon: the sanitizer is closed: the key is out of reach.";
    assert!(said.starts_with(closed), "{said}");
    assert_eq!(said.matches("hive daemon").count(), 1, "{said}");
    let next = || JobDoor::of(Some(&sanitizer)).saying(&says);
    assert_eq!(passed(next().stored(event("src"))), first);
    assert_eq!(queue.taken(), "");
    let (late, later) = (read(), read());
    told.closes(None);
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    assert_eq!(passed(next().stored(event("src"))), Vec::<Value>::new());
    // A job that asks at its first event says it too, once for each change.
    let said = queue.taken();
    assert!(said.contains("the sanitizer is open again"), "{said}");
    // What was read before and is handed between those of now belongs to the time that ended.
    for reading in [late, later] {
        let (door, _) = reading.into_parts();
        assert_eq!(passed(door.stored(event("src"))), first);
        assert_eq!(passed(next().stored(event("src"))), Vec::<Value>::new());
    }
    assert_eq!(queue.taken(), "", "nothing is new");
    told.closes(Some("the key is out of reach"));
    told.guards(&[]);
    sanitizer.ready();
    let again = passed(next().stored(event("src")));
    assert_eq!((again.len(), &again[0]["data"]), (1, &unchecked));
    assert_ne!(again[0]["id"], first[0]["id"]);
    let said = queue.taken();
    assert!(said.starts_with(closed), "{said}");
    assert_eq!(said.matches("hive daemon").count(), 1, "{said}");
}

/// A job waits behind others after its input was read. A value that comes into the vault meanwhile stands
/// neither in its events nor in what is kept of the input, whether the vault held nothing before, or
/// another value, or gave none. Where it gave none, the log says that texts passed, also where the
/// sanitizer is open at the job.
#[test]
fn a_job_checks_by_the_values_of_its_own_time() {
    const OTHER: (&str, &str) = ("vault:acme/tool", "planted_tool_02");
    let input = json!({ "cwd": VALUE, "tool": OTHER.1 }).to_string();
    for (before, closed) in [(None, None), (Some(OTHER), None), (None, Some("no key"))] {
        let (sanitizer, told, _) = guarding();
        told.closes(closed);
        told.guards(before.as_slice());
        sanitizer.ready();
        let says = says(&Diagnostics::new().0);
        let door = JobDoor::of(Some(&sanitizer)).saying(&says);
        let (door, masked) = AsRead::of(door, input.as_bytes()).into_parts();
        assert_eq!(masked.is_some(), before.is_some());
        let read = masked.map_or_else(|| input.clone().into_bytes(), |read| read.text.to_vec());
        assert!(String::from_utf8_lossy(&read).contains("value"), "{read:?}");
        told.closes(None);
        told.guards(&[(HANDLE, VALUE), OTHER]);
        sanitizer.ready();
        let kept = String::from_utf8(door.kept(&read)).expect("text");
        assert!(!kept.contains("planted") && kept.contains(HANDLE), "{kept}");
        let passed = door.stored(event("planted_tool_02"));
        assert!(!passed.text.contains("planted"), "{}", passed.text);
        assert_eq!(passed.also.len(), usize::from(closed.is_some()));
        // The next change of the vault is the next job's to see.
        told.guards(&[]);
        sanitizer.ready();
        assert!(
            !door
                .stored(event("planted_tool_02"))
                .text
                .contains("planted")
        );
    }
}

/// The person is told what an event holds where nothing takes the place of a value, and not the value,
/// also where the name of the secret holds it.
#[test]
fn a_value_that_stays_in_an_event_is_told() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[
        (HANDLE, "planted-value-03"),
        ("vault:acme/a-planted-value-03", VALUE),
    ]);
    sanitizer.ready();
    let (diagnostics, queue) = Diagnostics::new();
    let door = JobDoor::of(Some(&sanitizer)).saying(&says(&diagnostics));
    let mut used = examples()
        .into_iter()
        .map(|event| serde_json::to_value(&event).expect("an event is JSON"))
        .find(|event| event["kind"] == "secret.used")
        .expect("an example of every kind");
    assert_eq!(door.stored(used.to_string()).text, used.to_string());
    assert_eq!(queue.taken(), "");
    used["data"]["handle"] = "vault:acme/a-planted-value-03".into();
    let text = used.to_string();
    assert_eq!(
        door.stored(text.clone()).text,
        text,
        "a handle takes no other name"
    );
    let said = queue.taken();
    assert!(
        said.contains("secret.used") && said.contains(HANDLE),
        "{said}"
    );
    assert!(!said.contains("planted"), "{said}");
}

/// The log takes the masked folder, and the file system and the checkouts are asked about the
/// folder as it came.
#[test]
fn a_folder_that_holds_a_value_is_known_as_it_came() {
    let clock =
        SimulatedClock::new(hive_core::time::Timestamp::from_unix_millis(0).expect("a time"));
    let entropy = SeededEntropy::new(1);
    let made = || draw(&clock, &entropy).expect("seeded entropy draws");
    let node = made().id(NodeId::new);
    let session = made().id(SessionId::new);
    let seen = |text: &str| {
        let folder = folder(text);
        let workspace: WorkspaceId = folder.workspace(node);
        let id = ExternalId::try_from("s1".to_owned()).expect("an id of a harness");
        Seen::new(session, id, Some((folder, workspace)))
    };
    let mut through = through();
    let mut observed =
        Observed::default().with_seen(vec![seen("/srv/a"), seen("/srv/[vault:acme/reports-db]")]);
    let came = Observed::default().with_seen(vec![seen("/srv/a"), seen(&format!("/srv/{VALUE}"))]);
    through.as_it_came(&mut observed, came);
    let known = folder("/srv/[vault:acme/reports-db]");
    assert_eq!(through.real(&known), &folder(&format!("/srv/{VALUE}")));
    assert_eq!(through.real(&folder("/srv/a")), &folder("/srv/a"));
    assert_eq!(through.folders.len(), 1);

    // Also where the input comes out of a file, beside which its folders are asked for.
    let came = folder(&format!("/srv/{VALUE}"));
    for file in [None, Some(folder("/srv"))] {
        let places = Arc::new(Noted::new(System::Linux, &[]));
        let asked: Arc<dyn Resolve> = Arc::clone(&places) as _;
        let door = through.clone().resolving(&asked).beside(file);
        assert_eq!(door.resolve(&known).resolved.as_ref(), Some(&came));
        assert_eq!(door.asked(&known).as_ref(), Some(&came));
        let asked = places.asked();
        assert!(asked.contains(&came.as_str().to_owned()), "{asked:?}");
        assert!(asked.iter().all(|path| !path.contains('[')), "{asked:?}");
    }
    // What a file names on another machine is asked for by nobody.
    let door = through.beside(Some(folder("C:/work")));
    let door = door.resolving(&(Arc::new(Noted::new(System::Windows, &[])) as _));
    assert_eq!(door.asked(&folder("//box/share/src")), None);
}

/// The person decides on what a request asks in the very words of the harness. Where the two readings
/// hold other requests, none is given the words of another.
#[test]
fn a_request_has_the_words_that_came() {
    let clock =
        SimulatedClock::new(hive_core::time::Timestamp::from_unix_millis(0).expect("a time"));
    let entropy = SeededEntropy::new(1);
    let made = || draw(&clock, &entropy).expect("seeded entropy draws");
    let (one, two) = (made().id(EventId::new), made().id(EventId::new));
    let asks = |asked: &[(EventId, &str)]| {
        let asked = asked
            .iter()
            .map(|(id, words)| Asked::new(*id, (*words).to_owned()));
        let mut observed = Observed::default();
        observed.asked = asked.collect();
        observed
    };
    let words = |observed: &Observed| -> Vec<String> {
        observed
            .asked
            .iter()
            .map(|asked| asked.words.clone())
            .collect()
    };
    let mut through = through();
    let mut observed = asks(&[(one, HANDLE), (two, "ls")]);
    through.as_it_came(&mut observed, asks(&[(one, VALUE), (two, "ls")]));
    assert_eq!(words(&observed), [VALUE, "ls"]);
    let mut observed = asks(&[(two, "ls")]);
    through.as_it_came(&mut observed, asks(&[(one, VALUE), (two, "ls")]));
    assert_eq!(words(&observed), Vec::<String>::new());
}

/// A job that appends without the ingest has the values taken out of its texts. Under a closed sanitizer
/// the log says once that they passed unchecked, and the job is told of its own texts alone.
#[test]
fn an_append_without_the_ingest_passes_the_same_door() {
    let clock =
        SimulatedClock::new(hive_core::time::Timestamp::from_unix_millis(0).expect("a time"));
    let entropy = SeededEntropy::new(1);
    let id = draw(&clock, &entropy).expect("seeded entropy draws");
    let mut store = MemoryStore::new(StoreId::new(id));
    let text = |word: &&str| {
        let id = draw(&clock, &entropy).expect("seeded entropy draws");
        let mut text: Value = serde_json::from_str(&event(word)).expect("JSON");
        text["id"] = json!(id.id(EventId::new));
        text.to_string()
    };
    let mut appends = |door: &JobDoor, words: &[&str]| {
        Appends::new(&mut store, door)
            .append(words.iter().map(text).collect())
            .expect("the store takes the events")
            .len()
    };
    assert_eq!(appends(&through(), &[VALUE]), 1);
    let (closed, told, _) = guarding();
    told.closes(Some("the key is out of reach"));
    closed.ready();
    let door = JobDoor::of(Some(&closed)).saying(&says(&Diagnostics::new().0));
    assert_eq!(appends(&door, &["one", "two"]), 2);
    let read = (store.reader())
        .read(&Scope::All, None, const { NonZeroUsize::new(16).unwrap() })
        .expect("the store reads");
    let texts: Vec<&str> = (read.entries.iter())
        .filter_map(|entry| Some(entry.event()?.text.get()))
        .collect();
    assert_eq!(texts.len(), 4, "{texts:?}");
    let holds = |word: &str| texts.iter().filter(|text| text.contains(word)).count();
    assert_eq!((holds(HANDLE), holds("planted")), (1, 0), "{texts:?}");
    assert_eq!(holds("secret.passed"), 1, "{texts:?}");
}

/// A job that appends holds [`Appends`], or hands the ingest its writer. A new append to the writer
/// itself is found here by its words, and so is one that takes the writer of a test, which stands
/// behind no door.
#[test]
fn no_job_appends_to_the_writer_itself() {
    let calls = [
        "writer.append(",
        "store.append(",
        "(store).append(",
        "(writer).append(",
        "OverStore",
    ];
    assert_eq!(
        code_with(&calls),
        [
            "daemon/served.rs: impl<'a, R: Reader> OverStore<'a, R> {",
            "daemon/served.rs: impl<R: Reader> Writing for OverStore<'_, R> {",
            "daemon/served.rs: pub struct OverStore<'a, R> {",
            "daemon/through.rs: let mut appended = self.writer.append(batch)?;",
        ]
    );
}

/// The name of a run that a job claims without the ingest passes no door, since it is made of ids that the
/// daemon drew. Another claim, and a name or an id that comes from elsewhere, is found here by its words.
#[test]
fn a_name_that_is_claimed_without_the_door_is_made_of_ids_alone() {
    assert_eq!(
        code_with(&[".claim(", "names_of(&", "harness_id = uuid_of("]),
        [
            "daemon/launched/commands.rs: if writing.writer().claim(self.project, &name, id)? == Claim::Held {",
            "daemon/launched/commands.rs: let harness_id = uuid_of(random()?);",
            "daemon/launched/commands.rs: names: names_of(&harness_id, run),",
            "daemon/through.rs: self.writer.claim(project, name, run)",
        ]
    );
}

/// A door is made of the sanitizer of the home, in one place for the jobs of the hub and in one for an
/// input that is read before the hub is asked. A job that made a door of its own could leave the
/// sanitizer out, and one behind the open door of the store would. That one stands in one place alone, for
/// the tests of other crates.
#[test]
fn a_door_is_made_of_the_sanitizer_of_the_home() {
    assert_eq!(
        code_with(&[
            "JobDoor::",
            "Doors::",
            "AsRead::",
            "ingest::door",
            "door::Open",
            "&Open)",
        ]),
        [
            "daemon/hub.rs: AsRead::posted(self.through(), (harness, request.body), &self.launches)",
            "daemon/hub.rs: Doors::new(self.guard.clone(), self.says.clone(), launches).seeing(self.picture_and_waits())",
            "daemon/hub.rs: JobDoor::of(self.guard.as_ref()).saying(&self.says).resolving(&self.resolve)",
            "daemon/hub.rs: None => AsRead::of(self.through(), request.body),",
            "daemon/served.rs: Appends::new(self.writer, &Open)",
            "daemon/served.rs: use hive_store::ingest::door::Open;",
            "daemon/through.rs: AsRead::of(self.door(), input)",
            "daemon/through.rs: AsRead::posted(self.door(), (harness, input), &self.launches)",
            "daemon/through.rs: JobDoor::of(self.sanitizer.as_ref()).saying(&self.said)",
            "daemon/through.rs: use hive_store::ingest::door::{Door, Passed};",
        ]
    );
}

/// The lines of the code of the crate, without its tests, that hold one of `words`, each with its file.
fn code_with(words: &[&str]) -> Vec<String> {
    let crate_of = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = Vec::new();
    let mut folders = vec![crate_of.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder of the crate reads") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let source = std::fs::read_to_string(&path).expect("a file of the crate reads");
                let name = path.strip_prefix(&crate_of).expect("below the crate");
                let name = name.to_string_lossy().replace('\\', "/");
                sources.push((name, source.replace('\r', "")));
            }
        }
    }
    // What a module of a test holds in a file or a folder of its own.
    let of_tests: Vec<String> = sources
        .iter()
        .flat_map(|(name, source)| modules_of_tests(name, source))
        .collect();
    let tests = |name: &str| {
        let at = name.trim_end_matches(".rs");
        of_tests.iter().any(|of| {
            at == of
                || at
                    .strip_prefix(of.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    assert!(tests("daemon/through/tests.rs") && tests("daemon/hub/late.rs"));
    assert!(!tests("daemon/hub.rs") && !tests("daemon/hub/fold.rs"));
    let mut found: Vec<String> = sources
        .iter()
        .filter(|(name, _)| !tests(name))
        .flat_map(|(name, source)| {
            let lines = lines_with(source, words).into_iter();
            lines.map(move |line| format!("{name}: {line}"))
        })
        .collect();
    found.sort();
    found
}

/// The paths below the sources of the modules that the file `name` declares for tests alone.
fn modules_of_tests(name: &str, source: &str) -> Vec<String> {
    let at = name.trim_end_matches(".rs");
    let below = match at.rsplit_once('/') {
        Some((folder, "mod")) => format!("{folder}/"),
        None if ["lib", "main"].contains(&at) => String::new(),
        _ => format!("{at}/"),
    };
    let declared = source.split("#[cfg(test)]\n").skip(1).filter_map(|rest| {
        let line = rest.lines().next()?.trim();
        let (_, module) = line.strip_suffix(';')?.split_once("mod ")?;
        Some(format!("{below}{module}"))
    });
    declared.collect()
}

/// The lines of the code of `source`, without its tests, that hold one of `words`.
fn lines_with(source: &str, words: &[&str]) -> Vec<String> {
    // A module of tests inside the file goes to its last bracket, and what stands behind it is read.
    let code: String = source
        .split("#[cfg(test)]\n")
        .enumerate()
        .map(|(n, part)| {
            let module = part.lines().next().unwrap_or_default();
            let inside = n > 0 && module.contains("mod ") && module.ends_with('{');
            match part.split_once("\n}\n") {
                Some((_, rest)) if inside => rest.to_owned(),
                None if inside => String::new(),
                _ if part.starts_with(' ') && n > 0 => format!("#[cfg(test)]\n{part}"),
                _ => part.to_owned(),
            }
        })
        .collect();
    // A call that is broken over lines is one line here, and a function of a test is left out.
    let mut lines = Vec::new();
    for part in code
        .split("\n    #[cfg(test)]\n")
        .enumerate()
        .map(|(n, part)| match n {
            0 => part,
            _ => part.split_once("\n    }\n").map_or("", |(_, rest)| rest),
        })
    {
        let mut line = String::new();
        for text in part.lines().map(str::trim) {
            if !text.starts_with('.') {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(text);
        }
        lines.push(line);
    }
    lines.retain(|line| !line.starts_with("//") && words.iter().any(|word| line.contains(word)));
    lines
}
