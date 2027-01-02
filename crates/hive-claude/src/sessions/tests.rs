//! The tests of the reader of the records, on records with invented values in a folder of the
//! test's own, never in a profile of the person.
//!
//! What each system is held to is written here for each system, with `cfg`, and never read from
//! the reader: the name of this system in `pidDomain`, and whether a record of this node reads
//! (on Windows) or is skipped as a form of `procStart` that no recording proves (on Linux and
//! macOS). A change of [`SYSTEM`] or of [`PROC_START_KNOWN`] fails them.

use std::fs;
use std::path::{Path, PathBuf};

use proptest::prelude::*;

use super::*;

/// This system as the harness names it in `pidDomain`.
#[cfg(windows)]
const THIS_SYSTEM: &str = "win32";
#[cfg(target_os = "linux")]
const THIS_SYSTEM: &str = "linux";
#[cfg(target_os = "macos")]
const THIS_SYSTEM: &str = "darwin";

/// The names of the systems that the harness writes in `pidDomain`, this one among them.
const SYSTEMS: [&str; 3] = ["win32", "linux", "darwin"];

/// Another system, whose records a folder that is shared with it holds: Linux beside Windows, as
/// WSL beside its machine, and Windows beside the others.
#[cfg(windows)]
const OTHER_SYSTEM: &str = "linux";
#[cfg(not(windows))]
const OTHER_SYSTEM: &str = "win32";

/// The invented time at which the system made the process of a record, in the ticks of Windows.
const MADE: u64 = 134_100_000_000_000_007;

/// The names of the invented machine of the tests.
fn names() -> Vec<String> {
    vec!["sample-node".to_owned()]
}

/// An invented record of the process `pid`, of the session `session`, of the node `domain`.
fn invented_of(pid: u32, session: &str, domain: &str) -> String {
    format!(
        r#"{{"pid":{pid},"sessionId":"{session}","cwd":"/work/sample","procStart":"{MADE}","pidDomain":"{domain}","version":"2.1.353","kind":"interactive","status":"idle","startedAt":1893456000000,"updatedAt":1893456000500,"entrypoint":"cli","peerProtocol":1,"peerFeatures":[],"asksForConvertedSkills":{{}}}}"#
    )
}

/// An invented record of the process `pid`, of the session `session`, of a process of this system
/// on the machine `sample-node`.
fn invented(pid: u32, session: &str) -> String {
    invented_of(pid, session, &format!("{THIS_SYSTEM}:sample-node"))
}

/// A config dir of the test's own, emptied first.
fn config(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "hive-claude-sessions-{test}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join(FOLDER)).expect("the folder of the test");
    folder
}

/// Writes a file of the records.
fn put(config: &Path, name: &str, text: &str) {
    fs::write(config.join(FOLDER).join(name), text).expect("the file of the test");
}

/// Reads the records of `config` on the invented machine.
fn read_here(config: &Path) -> Read {
    read(config, &names())
}

fn id(text: &str) -> ExternalId {
    ExternalId::from_reported(text).expect("an id")
}

/// A record of the tests, as the reader gives it.
fn sample(pid: u32, session: &str, domain: &str, updated_ms: Option<i64>) -> Record {
    Record {
        pid,
        session: id(session),
        proc_start: MADE,
        domain: domain.to_owned(),
        folder: None,
        version: None,
        updated_ms,
    }
}

/// How many records of this node `read` took or skipped.
fn met(read: &Read) -> u64 {
    read.records.len() as u64 + read.skipped.values().sum::<u64>()
}

#[test]
fn only_a_name_of_digits_and_json_is_a_record() {
    assert_eq!(record_name("4100.json"), Some(4100));
    assert_eq!(record_name("1.json"), Some(1));
    assert_eq!(record_name("4294967295.json"), Some(u32::MAX));
    for name in [
        "4100.key",
        "4100.json.key",
        "4100.json.tmp",
        "4100.JSON",
        ".json",
        "abc.json",
        "-41.json",
        "+41.json",
        "41 .json",
        "4294967296.json",
        "99999999999.json",
        "4100",
        "",
        // No process has the id 0, and no harness writes a leading zero.
        "0.json",
        "00.json",
        "04100.json",
    ] {
        assert_eq!(record_name(name), None, "{name:?}");
    }
}

/// On Windows a record of this node gives its session, its process and its node; on Linux and
/// macOS, where the form of `procStart` is known from no recording, it is skipped and counted under
/// its version.
#[test]
fn a_record_gives_its_session_and_its_process_where_the_form_of_its_start_is_known() {
    let config = config("reads");
    put(&config, "4100.json", &invented(4100, "s-one"));
    let read = read_here(&config);
    assert_eq!((read.unread, read.elsewhere), (0, 0));
    if cfg!(windows) {
        assert!(read.skipped.is_empty(), "{:?}", read.skipped);
        assert_eq!(
            read.records,
            [Record {
                pid: 4100,
                session: id("s-one"),
                proc_start: MADE,
                domain: "win32:sample-node".to_owned(),
                folder: Some("/work/sample".to_owned()),
                version: Some("2.1.353".to_owned()),
                updated_ms: Some(1_893_456_000_500),
            }]
        );
        assert_eq!(read.of(&id("s-one")).map(|record| record.pid), Some(4100));
    } else {
        assert_eq!(read.records, []);
        assert_eq!(
            read.skipped,
            BTreeMap::from([("2.1.353".to_owned(), 1)]),
            "a mark of the start that proves nothing on this system"
        );
    }
    assert_eq!(read.of(&id("s-two")), None);
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A record of another node is passed over and counted as one, never as a shape that no release
/// wrote, and nothing of it is judged: a record of another system of a machine of the same name, a
/// record of another machine, and one of another machine whose other fields are of no shape that
/// the reader takes.
#[test]
fn a_record_of_another_node_is_passed_over_unjudged() {
    let config = config("elsewhere");
    put(
        &config,
        "4100.json",
        &invented_of(4100, "s-one", &format!("{OTHER_SYSTEM}:sample-node")),
    );
    put(
        &config,
        "4200.json",
        &invented_of(4200, "s-two", &format!("{THIS_SYSTEM}:other-node")),
    );
    put(
        &config,
        "4300.json",
        &format!(
            r#"{{"pid":"4300","procStart":1.5,"pidDomain":"{OTHER_SYSTEM}:sample-node","version":"2.1.353"}}"#
        ),
    );
    let read = read_here(&config);
    assert_eq!(read.elsewhere, 3, "{read:?}");
    assert_eq!((met(&read), read.unread), (0, 0), "{read:?}");
    // With no name of this machine, no record is of this node.
    put(&config, "4400.json", &invented(4400, "s-four"));
    let read = super::read(&config, &[]);
    assert_eq!((read.elsewhere, met(&read)), (4, 0), "{read:?}");
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// The sessions of the records of other nodes are named. So is that of a record that names no node, since nobody
/// knows whose it is. A record of this node that reads says nothing here, since the reader judges it. One that does
/// not is named with its process, and by its file where it names no session.
#[test]
fn a_session_that_is_open_on_another_node_is_named() {
    let config = config("elsewhere-named");
    assert_eq!(elsewhere(&config, &names()), Elsewhere::default());
    let of_another = |domain: &str, session: &str, pid| {
        put(
            &config,
            &format!("{pid}.json"),
            &invented_of(pid, session, domain),
        );
    };
    of_another(&format!("{OTHER_SYSTEM}:sample-node"), "s-one", 4100);
    of_another(&format!("{THIS_SYSTEM}:other-node"), "s-two", 4200);
    put(&config, "4300.json", &invented(4300, "s-here"));
    put(&config, "4400.json", r#"{"pid":4400,"sessionId":"s-old"}"#);
    let of_this = format!(r#"{{"pid":4500,"pidDomain":"{THIS_SYSTEM}:sample-node"}}"#);
    put(&config, "4500.json", &of_this);
    // As a release that renamed the field of the session would write it.
    let renamed = invented_of(4510, "s-new", &format!("{THIS_SYSTEM}:sample-node"));
    let renamed = renamed.replace(r#""sessionId""#, r#""session""#);
    put(&config, "4510.json", &renamed);
    let here = format!("{THIS_SYSTEM}:sample-node");
    for pid in [4600, 4700] {
        let record = invented_of(pid, "s-odd", &here).replace(&MADE.to_string(), "late");
        put(&config, &format!("{pid}.json"), &record);
    }
    // One that holds another process than the one that its file names: the session may run in either.
    put(&config, "4800.json", &invented_of(4900, "s-two-ids", &here));
    let unjudged = |session: &str, pids: &[u32]| (id(session), pids.iter().copied().collect());
    let mut expected = Elsewhere {
        sessions: ["s-old", "s-one", "s-two"].map(id).into(),
        unnamed: [4500, 4510].into(),
        unjudged: [
            unjudged("s-odd", &[4600, 4700]),
            unjudged("s-two-ids", &[4800, 4900]),
        ]
        .into(),
        ..Elsewhere::default()
    };
    // On these systems the reader judges no record.
    if cfg!(not(windows)) {
        expected.unjudged.extend([unjudged("s-here", &[4300])]);
    }
    assert_eq!(elsewhere(&config, &names()), expected);
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A record of which nobody can say whose it is, or that is of another node and names no session, may be of any: it is
/// named by its file, and never passed over in silence.
#[test]
fn a_record_that_names_no_session_is_named_by_its_file() {
    for (at, record) in [
        format!(r#"{{"pid":4100,"pidDomain":"{OTHER_SYSTEM}:sample-node"}}"#),
        format!(r#"{{"pid":4100,"pidDomain":"{OTHER_SYSTEM}:sample-node","sessionId":7}}"#),
        format!(r#"{{"pid":4100,"pidDomain":"{OTHER_SYSTEM}:sample-node","sessionId":""}}"#),
        r#"{"pid":4100,"sessionId":"s-on"#.to_owned(),
        String::new(),
        "[]".to_owned(),
        " ".repeat(usize::try_from(RECORD_MOST).expect("a length") + 1),
    ]
    .iter()
    .enumerate()
    {
        let config = config(&format!("elsewhere-unnamed-{at}"));
        put(&config, "4100.json", record);
        assert_eq!(elsewhere(&config, &names()), one_unnamed(), "{at}");
        fs::remove_dir_all(&config).expect("the folder goes");
    }
    // A folder in the place of a record does not read.
    let config = config("elsewhere-folder");
    fs::create_dir_all(config.join(FOLDER).join("4100.json")).expect("a folder");
    assert_eq!(elsewhere(&config, &names()), one_unnamed());
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// The answer where the record of the process 4100 alone names no session.
fn one_unnamed() -> Elsewhere {
    Elsewhere {
        unnamed: [4100].into(),
        ..Elsewhere::default()
    }
}

/// A profile without the folder holds no record. Every other reason for which the system does not list it, or lists
/// it in part, leaves room for a record that nobody sees.
#[test]
fn a_folder_that_does_not_list_is_said() {
    let config = config("elsewhere-unlisted");
    let is_unlisted = || {
        let found = elsewhere(&config, &names());
        let rest = Elsewhere {
            is_unlisted: false,
            ..found.clone()
        };
        assert_eq!(rest, Elsewhere::default());
        found.is_unlisted
    };
    assert!(!is_unlisted(), "a folder without a record");
    let folder = config.join(FOLDER);
    fs::remove_dir_all(&folder).expect("the folder goes");
    assert!(!is_unlisted(), "a profile without the folder");
    fs::write(&folder, "").expect("a file");
    assert!(is_unlisted(), "a file in its place");
    fs::remove_file(&folder).expect("the file goes");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(config.join("away"), &folder).expect("a link");
        assert!(is_unlisted(), "a link whose place is away");
    }
    fs::remove_dir_all(&config).expect("the folder goes");
    assert!(is_unlisted(), "the profile is away");

    // The listing breaks off behind the first entry.
    let entry = ("4100.json".into(), folder.join("4100.json"));
    let broke = Err(io::Error::from(io::ErrorKind::TimedOut));
    let found = vec![(4100, folder.join("4100.json"))];
    let entries = [Ok(entry), broke];
    let listed = listed_of(entries.into_iter());
    assert_eq!(listed, (found, false));
    let said = told_by(listed, &names(), || true);
    assert!(said.is_unlisted, "what was listed says that there is more");
}

/// A record went between the listing and the look at it. That says something of its process only where the folder that
/// was listed is still at its place: a share that is taken away meanwhile takes the records of all that runs.
#[test]
fn a_record_that_went_with_its_folder_is_no_end_of_its_process() {
    let config = config("elsewhere-went");
    let folder = config.join(FOLDER);
    let listed = || (vec![(4100, folder.join("4100.json"))], true);
    let of = |stands: bool| told_by(listed(), &names(), || stands);
    assert_eq!(of(true), Elsewhere::default(), "its process ended");
    let is_away = Elsewhere {
        is_unlisted: true,
        ..Elsewhere::default()
    };
    assert_eq!(of(false), is_away);

    let before = lies_at(&folder);
    let stands = || before.is_some() && lies_at(&folder) == before;
    assert!(stands(), "nothing happened to it");
    fs::rename(&folder, config.join("before")).expect("the folder goes");
    assert!(!stands());
    // Windows names the record here, by a number of its own, and the others say that it is gone.
    let said = told_by(listed(), &names(), stands);
    assert_ne!(said, Elsewhere::default());
    fs::create_dir(&folder).expect("another folder");
    assert_eq!(stands(), cfg!(windows), "the numbers tell the two apart");
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A record went with its process only where the system says that no such file is there. What does not answer, or
/// refuses, says nothing of the process.
#[test]
fn a_record_is_gone_where_the_system_says_so_alone() {
    let config = config("elsewhere-gone");
    assert!(is_gone(&fs::symlink_metadata(config.join("4100.json"))));
    assert!(!is_gone(&fs::symlink_metadata(&config)), "it is there");
    fs::remove_dir_all(&config).expect("the folder goes");
    // On Windows: a folder above it that is not there, no access, a server and a share that are not found, which the standard library calls not found as
    // well, one that broke off, a sign-in that failed, and a network that does not answer.
    for number in [3, 5, 53, 67, 59, 64, 1326, 1231] {
        let error = io::Error::from_raw_os_error(number);
        assert!(!is_gone(&Err(error)), "{number}");
    }
    let unnumbered = io::Error::from(io::ErrorKind::NotFound);
    assert!(!is_gone(&Err(unnumbered)), "nobody asked the system");
}

/// The folder of the records lists, and the system lets nobody into it: what its records say is not known, so each
/// may be of any session.
#[cfg(unix)]
#[test]
fn a_record_in_a_folder_that_nobody_enters_is_named() {
    use std::os::unix::fs::PermissionsExt as _;

    let config = config("elsewhere-unentered");
    let record =
        format!(r#"{{"pid":4100,"pidDomain":"{OTHER_SYSTEM}:sample-node","sessionId":"s-one"}}"#);
    put(&config, "4100.json", &record);
    let folder = config.join(FOLDER);
    let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode));
    mode(0o400).expect("the folder is shut");
    let enters = fs::symlink_metadata(folder.join("4100.json")).is_ok();
    let found = elsewhere(&config, &names());
    mode(0o700).expect("the folder opens");
    if enters {
        eprintln!("the system lets this process search past the mode");
    } else {
        assert_eq!(found, one_unnamed());
    }
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// Whether a record is of this node is held for each system that the harness names, against the
/// name of this system written here.
#[test]
fn a_record_of_this_node_is_the_one_of_this_system_alone() {
    for system in SYSTEMS {
        let record = invented_of(4100, "s-one", &format!("{system}:sample-node"));
        let passed = record_of(&record);
        if system != THIS_SYSTEM {
            assert_eq!(passed, Err(Passed::Elsewhere), "{system}");
        } else if cfg!(windows) {
            assert_eq!(passed.map(|record| record.pid), Ok(4100), "{system}");
        } else {
            assert_eq!(
                passed,
                Err(Passed::Shape(Some("2.1.353".to_owned()))),
                "{system}"
            );
        }
    }
}

/// The record of `text` as the file of the process 4100 on the invented machine.
fn record_of(text: &str) -> Result<Record, Passed> {
    record(text.as_bytes(), 4100, &names())
}

#[test]
fn the_files_beside_the_records_are_never_opened() {
    let config = config("beside");
    put(&config, "4100.json", &invented(4100, "s-one"));
    // A key and other files whose content is no record: opened, each would count as unread or
    // skipped.
    put(&config, "4100.key", "not a record");
    put(&config, "4100.json.key", "not a record");
    put(&config, "4100.json.tmp", "not a record");
    put(&config, "notes.json", "not a record");
    put(&config, "0.json", "not a record");
    put(&config, "04100.json", "not a record");
    fs::create_dir(config.join(FOLDER).join("4200.json")).expect("a folder");
    let read = read_here(&config);
    assert_eq!((met(&read), read.elsewhere), (1, 0), "{read:?}");
    assert_eq!(
        read.unread, 1,
        "the folder named as a record is no file of its own"
    );
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A key beside a record that no one may open is never opened: an open of it would count as a
/// record that does not read. Only Unix takes a file from its owner by its mode alone.
#[cfg(unix)]
#[test]
fn a_key_that_no_one_may_open_is_never_asked_for() {
    use std::os::unix::fs::PermissionsExt as _;
    let config = config("locked-key");
    put(&config, "4100.json", &invented(4100, "s-one"));
    put(&config, "4100.key", "invented");
    let key = config.join(FOLDER).join("4100.key");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o000)).expect("the mode");
    let read = read_here(&config);
    assert_eq!((met(&read), read.unread), (1, 0));
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).expect("the mode");
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A record that is a link to a file beside the records, one named as the keys of the harness are,
/// is not followed and counts as a record that does not read. The file that it names holds an
/// invented record, so a link that the reader followed would give or skip a record. Windows makes
/// a link to a file only in developer mode or for an administrator: where it makes none, the test
/// says so and holds nothing.
#[test]
fn a_link_is_no_record() {
    let config = config("link");
    let key = config.join(FOLDER).join("5100.key");
    fs::write(&key, invented(4100, "s-one")).expect("the file of the test");
    let link = config.join(FOLDER).join("4100.json");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&key, &link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&key, &link);
    if let Err(error) = made {
        eprintln!("this system makes no link to a file here ({error}): the test holds nothing");
        fs::remove_dir_all(&config).expect("the folder goes");
        return;
    }
    let read = read_here(&config);
    assert_eq!(
        (met(&read), read.elsewhere, read.unread),
        (0, 0, 1),
        "{read:?}"
    );
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A FIFO in the place of a record is never waited on: the open waits for no writer, and what it
/// opened is no file of its own, so it counts as a record that does not read. Windows makes no
/// FIFO in a folder of files.
#[cfg(unix)]
#[test]
fn a_fifo_is_no_record_and_is_never_waited_on() {
    let config = config("fifo");
    put(&config, "4100.json", &invented(4100, "s-one"));
    let fifo = config.join(FOLDER).join("4300.json");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .expect("mkfifo starts");
    assert!(made.success(), "the FIFO {} is made", fifo.display());
    let read = read_here(&config);
    assert_eq!((met(&read), read.unread), (1, 1), "{read:?}");
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A folder of records that is a link is followed, as a profile that keeps its folders elsewhere
/// does, and what it holds is opened by the same rules: its record reads where the form of its
/// start is known, and the key beside it is never opened. Windows makes a link to a folder only in
/// developer mode or for an administrator: where it makes none, the test says so and holds
/// nothing.
#[test]
fn a_linked_folder_of_records_is_followed() {
    let config = config("linked-folder");
    let kept = config.join("kept-elsewhere");
    fs::create_dir(&kept).expect("the folder of the test");
    fs::write(kept.join("4100.json"), invented(4100, "s-one")).expect("the file of the test");
    fs::write(kept.join("4100.key"), "not a record").expect("the file of the test");
    let folder = config.join(FOLDER);
    fs::remove_dir(&folder).expect("the folder goes");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&kept, &folder);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(&kept, &folder);
    if let Err(error) = made {
        eprintln!("this system makes no link to a folder here ({error}): the test holds nothing");
        fs::remove_dir_all(&config).expect("the folder goes");
        return;
    }
    let read = read_here(&config);
    assert_eq!(
        (met(&read), read.elsewhere, read.unread),
        (1, 0, 0),
        "{read:?}"
    );
    if cfg!(windows) {
        assert_eq!(read.of(&id("s-one")).map(|record| record.pid), Some(4100));
    }
    fs::remove_dir_all(&config).expect("the folder goes");
}

#[test]
fn a_config_dir_without_records_holds_none() {
    let config = config("none");
    fs::remove_dir_all(config.join(FOLDER)).expect("the folder goes");
    assert_eq!(read_here(&config), Read::default());
    assert_eq!(read_here(&config.join("not-there")), Read::default());
    fs::remove_dir_all(&config).expect("the folder goes");
}

#[test]
fn a_record_of_an_unknown_shape_is_skipped_and_counted_by_its_version() {
    let config = config("shapes");
    let fields = format!(r#""procStart":"{MADE}","pidDomain":"{THIS_SYSTEM}:sample-node""#);
    // The process as text.
    put(
        &config,
        "4100.json",
        &format!(r#"{{"pid":"4100","sessionId":"s-one",{fields},"version":"9.0.0"}}"#),
    );
    // Another process than the name of its file.
    put(
        &config,
        "4200.json",
        &format!(r#"{{"pid":4300,"sessionId":"s-two",{fields},"version":"9.0.0"}}"#),
    );
    // No time of the start of the process.
    put(
        &config,
        "4400.json",
        &format!(
            r#"{{"pid":4400,"sessionId":"s-four","pidDomain":"{THIS_SYSTEM}:sample-node","version":"2.1.353"}}"#
        ),
    );
    // The time of the start as a number, and as a time of another form.
    put(
        &config,
        "4410.json",
        &format!(
            r#"{{"pid":4410,"sessionId":"s-four","procStart":{MADE},"pidDomain":"{THIS_SYSTEM}:sample-node","version":"2.1.353"}}"#
        ),
    );
    put(
        &config,
        "4420.json",
        &format!(
            r#"{{"pid":4420,"sessionId":"s-four","procStart":"1700000000.25","pidDomain":"{THIS_SYSTEM}:sample-node","version":"2.1.353"}}"#
        ),
    );
    // No domain, a domain that names no machine, one that names no system, and one as a number.
    put(
        &config,
        "4430.json",
        &format!(r#"{{"pid":4430,"sessionId":"s-four","procStart":"{MADE}"}}"#),
    );
    put(
        &config,
        "4440.json",
        &format!(
            r#"{{"pid":4440,"sessionId":"s-four","procStart":"{MADE}","pidDomain":"{THIS_SYSTEM}"}}"#
        ),
    );
    put(
        &config,
        "4450.json",
        &format!(
            r#"{{"pid":4450,"sessionId":"s-four","procStart":"{MADE}","pidDomain":"{THIS_SYSTEM}:"}}"#
        ),
    );
    put(
        &config,
        "4460.json",
        &format!(
            r#"{{"pid":4460,"sessionId":"s-four","procStart":"{MADE}","pidDomain":":sample-node"}}"#
        ),
    );
    put(
        &config,
        "4470.json",
        &format!(r#"{{"pid":4470,"sessionId":"s-four","procStart":"{MADE}","pidDomain":7}}"#),
    );
    // A folder of the session that is no text.
    put(
        &config,
        "4500.json",
        &format!(r#"{{"pid":4500,"sessionId":"s-five",{fields},"cwd":3}}"#),
    );
    // No object, half an object, and an empty file.
    put(&config, "4600.json", "[1,2]");
    put(&config, "4700.json", "{\"pid\":47");
    put(&config, "4710.json", "");
    // Too long.
    put(
        &config,
        "4800.json",
        &" ".repeat(usize::try_from(RECORD_MOST).expect("a length") + 1),
    );
    // Reads where the form of the start is known: fields that are null or missing, and fields
    // that it does not take, of any type, the kind of the session and what its process does among
    // them.
    put(
        &config,
        "4900.json",
        &format!(
            r#"{{"pid":4900,"sessionId":"s-nine",{fields},"cwd":null,"status":3,"kind":["bg"],"later":{{"a":1}}}}"#
        ),
    );
    let read = read_here(&config);
    let mut skipped = BTreeMap::from([
        ("9.0.0".to_owned(), 2),
        ("2.1.353".to_owned(), 3),
        (NO_VERSION.to_owned(), 9),
    ]);
    assert_eq!((read.unread, read.elsewhere), (1, 0));
    if cfg!(windows) {
        assert_eq!(read.skipped, skipped);
        assert_eq!(read.records.len(), 1);
        let record = &read.records[0];
        assert_eq!(
            (record.pid, &record.folder, &record.version),
            (4900, &None, &None)
        );
    } else {
        skipped.insert(NO_VERSION.to_owned(), 10);
        assert_eq!(read.skipped, skipped);
        assert_eq!(read.records, []);
    }
    assert_eq!(record_of(""), Err(Passed::Shape(None)), "an empty file");
    fs::remove_dir_all(&config).expect("the folder goes");
}

/// A record of the process 0 is no record, whatever the name of its file: no process has the id.
#[test]
fn a_record_of_the_process_0_is_no_record() {
    let text = format!(
        r#"{{"pid":0,"sessionId":"s-one","procStart":"{MADE}","pidDomain":"{THIS_SYSTEM}:sample-node","version":"2.1.353"}}"#
    );
    assert_eq!(
        record(text.as_bytes(), 0, &names()),
        Err(Passed::Shape(Some("2.1.353".to_owned())))
    );
}

#[test]
fn a_record_names_its_process_by_its_id_and_the_time_the_system_made_it() {
    let one = sample(4100, "s-one", "win32:sample-node", None);
    let mut later = one.clone();
    later.proc_start = MADE + 1;
    assert!(one.same_process(&one.clone()));
    assert!(!one.same_process(&later));
    assert!(one.made_at(MADE));
    assert!(
        !one.made_at(MADE + 1),
        "a process made a tick later took the id"
    );
    assert!(!one.made_at(MADE - 1));
}

#[test]
fn a_record_is_here_only_where_its_domain_names_this_system_and_this_machine() {
    let names = [
        "Sample-Node".to_owned(),
        "sample-node.example.test".to_owned(),
    ];
    let here = |domain: &str| sample(4100, "s-one", domain, None).here(&names);
    for system in SYSTEMS {
        assert_eq!(
            here(&format!("{system}:sample-node")),
            system == THIS_SYSTEM,
            "{system}: without case"
        );
        assert_eq!(
            here(&format!("{system}:SAMPLE-NODE.EXAMPLE.TEST")),
            system == THIS_SYSTEM,
            "{system}"
        );
        assert!(
            !here(&format!("{system}:other-node")),
            "{system}: a process of another machine that shares the folder"
        );
    }
    assert!(!here("sample-node"));
    assert!(!here(":sample-node"));
    assert!(!sample(4100, "s-one", &format!("{THIS_SYSTEM}:sample-node"), None).here(&[]));
}

#[test]
fn of_two_records_of_one_session_the_later_written_counts() {
    let domain = format!("{THIS_SYSTEM}:sample-node");
    let read = Read {
        records: vec![
            sample(4100, "s-one", &domain, Some(1_893_456_060_000)),
            sample(5200, "s-one", &domain, Some(1_893_456_000_000)),
            sample(5300, "s-two", &domain, None),
        ],
        ..Read::default()
    };
    assert_eq!(read.of(&id("s-one")).map(|record| record.pid), Some(4100));
    assert_eq!(read.of(&id("s-two")).map(|record| record.pid), Some(5300));
}

#[test]
fn the_profile_of_a_folder_of_projects_is_its_parent() {
    let profile = Path::new("base").join("profile");
    assert_eq!(
        profile_of(&profile.join("projects")),
        Some(profile.as_path())
    );
    assert_eq!(profile_of(&profile.join("elsewhere")), None);
    assert_eq!(profile_of(Path::new("projects")), None);
    assert_eq!(profile_of(Path::new("")), None);
}

proptest! {
    #[test]
    fn a_record_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..512), pid in any::<u32>()) {
        let _ = record(&bytes, pid, &names());
    }

    #[test]
    fn a_record_of_any_text_never_panics(text in "\\{\"pid\":[0-9]{1,12},\"sessionId\":\"[a-z-]{0,8}\",\"procStart\":\"?[0-9]{0,20}\"?,\"pidDomain\":\"[a-z0-9:-]{0,16}\"\\}") {
        let _ = record(text.as_bytes(), 41, &names());
    }
}
