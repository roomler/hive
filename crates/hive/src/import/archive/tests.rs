//! The three archives, on invented files of their forms: what each gives, what stays unknown, what
//! is kept out, and that a second import changes nothing.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use hive_core::handle::SecretRef;
use hive_rules::sanitizer::{Finder, Hit};
use hive_testkit::runner::home::Home;
use proptest::prelude::*;

use super::*;

/// A value of a secret that the finder of the tests knows. It is invented.
const CANARY: &str = "canary-7f3a9c51d2e84b06";

const ONE: &str = "019af463-8f9b-7001-8203-040506070809";
const TWO: &str = "019af463-8f9b-7001-8203-04050607080a";
const THREE: &str = "019af463-8f9b-7001-8203-04050607080b";
const HUB: &str = "019af463-8f9b-7001-8203-04050607080c";

/// Finds [`CANARY`].
struct Planted;

impl Finder for Planted {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        text.windows(CANARY.len())
            .enumerate()
            .filter(|(_, bytes)| *bytes == CANARY.as_bytes())
            .map(|(start, bytes)| Hit {
                start,
                end: start + bytes.len(),
                secret: secret(),
            })
            .collect()
    }

    fn longest(&self) -> usize {
        CANARY.len()
    }
}

fn secret() -> SecretRef {
    serde_json::from_value(
        serde_json::json!({ "kind": "pattern", "pattern": "example-key", "project": null }),
    )
    .expect("a pattern")
}

/// Writes files below a folder of the test.
fn put(root: &Path, files: &[(&str, &str)]) {
    for (place, text) in files {
        let file = root.join(place);
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folders of a file");
        fs::write(file, text).expect("a file of the test");
    }
}

fn root(home: &Home, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = home.folder().join(name);
    fs::create_dir_all(&root).expect("the root");
    put(&root, files);
    root
}

fn session(text: &str) -> Option<SessionName> {
    Some(SessionName::of(text).expect("a session of the test"))
}

fn at<'a>(archive: &'a Archive, place: &str) -> &'a Document {
    archive
        .documents
        .iter()
        .find(|document| document.place.as_str() == place)
        .unwrap_or_else(|| panic!("{place} is a document of {archive:?}"))
}

const TILL: &str = "shop/2026-03-01-1015-till-import.md";
const PACK: &str = "shop/acct/2026-03-02-0900-till-import-0a1b2c3d.md";

fn handoffs(home: &Home) -> PathBuf {
    let till = format!(
        "\u{feff}# Till import: the reader is done\r\nWritten 2026-03-01T10:15Z. Session `{ONE}`, shop.\r\n\r\n## Goal\r\nThe key is {CANARY}.\r\n```\r\n## no heading\r\n```\r\n## Next steps\r\nThe totals.\r\n"
    );
    let pack = format!("# Pack\nSession {ONE} and session {TWO}\n## State\n");
    root(
        home,
        "handoffs",
        &[
            (TILL, &till),
            (PACK, &pack),
            ("shop/2026-13-01-1015-no-month.md", "# No\n"),
            ("shop/notes.txt", "none"),
            ("about.md", "# The archive\n"),
            ("shop/acct/deeper/2026-03-02-0900-x.md", "# Too deep\n"),
        ],
    )
}

const STATE: &str = r#"{"v":3,"id":"shop","hub":{"name":"h","sessionId":"HUB"},"flags":{"later":1},
"workers":[{"id":"W-1","generations":[{"n":1,"sessionId":"ONE","pid":4},{"n":2,"sessionId":"TWO"}]},
{"id":"W-2","generations":[{"n":1,"sessionId":"THREE"}]},{"id":7},{"id":"W-3","generations":[{"n":1,"sessionId":"unknown"}]}]}"#;

fn coordinator(home: &Home) -> PathBuf {
    let state = STATE
        .replace("ONE", ONE)
        .replace("TWO", TWO)
        .replace("THREE", THREE)
        .replace("HUB", HUB);
    root(
        home,
        "coordinator",
        &[
            ("shop/state.json", &state),
            ("shop/events.log", "2026-03-01T10:15:00Z\tW-1\tstarted\n"),
            ("shop/status.json", "{}"),
            ("shop/board.md", "# Board\n"),
            ("shop/hub-handoff.md", "# Hub\n"),
            ("shop/workers/W-1/brief.md", "# Brief\n"),
            ("shop/workers/W-1/handoff-g2.md", "# Two\n"),
            ("shop/workers/W-1/handoff-g3.md", "# Three\n"),
            ("shop/workers/W-1/status.json", "{}"),
            ("shop/workers/W-2/NOTES.md", "# Notes\n"),
            ("shop/workers/W-2/mailbox/001-go-on.md", "Go on.\n"),
            ("shop/workers/W-2/scratch.py", "pass\n"),
            ("shop/workers/W-3/progress.md", "# Progress\n"),
            ("torn/state.json", "{\"v\":"),
            ("torn/hub-handoff.md", "# Torn\n"),
        ],
    )
}

fn registry(home: &Home) -> PathBuf {
    let entry = |session: &str, more: &str| {
        format!("{{\"session_id\":\"{session}\",\"claude_cmdline\":\"run --key {CANARY}\"{more}}}")
    };
    let resumed = entry(
        TWO,
        &format!(",\"source\":\"resume\",\"continues\":\"{ONE}\",\"pid\":null"),
    );
    let cleared = format!(
        "\u{feff}{}",
        entry(
            THREE,
            &format!(",\"source\":\"clear\",\"continues\":\"{TWO}\"")
        )
    );
    root(
        home,
        "registry",
        &[
            (&format!("{ONE}.json"), &entry(ONE, ",\"ended_at\":\"x\"")),
            (&format!("{TWO}.json"), &resumed),
            (&format!("{THREE}.json"), &cleared),
            // The error of a reader of JSON quotes a text that stands in the place of an object.
            (&format!("{HUB}.json"), &format!("\"{CANARY}\"")),
            ("index.json", "{}"),
        ],
    )
}

#[test]
fn a_handoff_gives_its_place_its_time_without_a_zone_and_its_one_session() {
    let home = Home::new("archive-handoffs").expect("a home of the test");
    let archive = handoffs::read(&handoffs(&home), &[], &Planted).expect("the archive reads");
    assert_eq!(archive.documents.len(), 2, "{archive:?}");
    let till = at(&archive, TILL);
    assert_eq!(till.what, What::Handoff);
    assert_eq!(till.ties.own, session(ONE));
    assert_eq!(till.written, Written::NoZone("2026-03-01 10:15".to_owned()));
    assert_eq!(till.title(), Some("Till import: the reader is done"));
    assert_eq!(till.sections(), ["Goal", "Next steps"]);
    let pack = at(&archive, PACK);
    assert_eq!(pack.what, What::Pack);
    assert_eq!(pack.ties.own, None, "a text that names two names none");
    assert_eq!((archive.others, archive.kept_out.len()), (4, 0));
}

#[test]
fn a_document_of_a_coordinator_is_of_the_session_that_the_state_ties_it_to() {
    let home = Home::new("archive-coordinator").expect("a home of the test");
    let archive = coordinator::read(&coordinator(&home), &[], &Planted).expect("the archive reads");
    let of = |place: &str| at(&archive, place).ties.own;
    assert_eq!(of("shop/events.log"), session(HUB));
    assert_eq!(of("shop/hub-handoff.md"), session(HUB));
    assert_eq!(of("shop/workers/W-1/brief.md"), None, "one of two");
    assert_eq!(of("shop/workers/W-1/handoff-g2.md"), session(TWO));
    assert_eq!(
        of("shop/workers/W-1/handoff-g3.md"),
        None,
        "no generation 3"
    );
    assert_eq!(of("shop/workers/W-2/NOTES.md"), session(THREE));
    assert_eq!(of("shop/workers/W-2/mailbox/001-go-on.md"), session(THREE));
    assert_eq!(of("shop/workers/W-3/progress.md"), None, "an id of no form");
    assert_eq!(
        of("torn/hub-handoff.md"),
        None,
        "a state that does not read"
    );
    assert_eq!(archive.documents.len(), 9, "{archive:?}");
    assert_eq!(archive.others, 1, "the script; the views are passed over");
    let why: Vec<Why> = archive.kept_out.iter().map(|one| one.why).collect();
    assert_eq!(why, [Why::Form]);
    let lineage: Vec<Lineage> = archive.lineage.into_iter().collect();
    assert_eq!(
        lineage,
        [Lineage {
            session: SessionName::of(TWO).expect("a session"),
            from: SessionName::of(ONE).expect("a session"),
            how: How::Generation,
        }]
    );
}

#[test]
fn the_registry_gives_the_lineage_and_nothing_of_the_command_line() {
    let home = Home::new("archive-registry").expect("a home of the test");
    let archive = registry::read(&registry(&home), &[], &Planted).expect("the archive reads");
    assert!(archive.documents.is_empty());
    let lineage: Vec<(String, String, How)> = archive
        .lineage
        .iter()
        .map(|one| (one.session.to_string(), one.from.to_string(), one.how))
        .collect();
    assert_eq!(
        lineage,
        [
            (TWO.to_owned(), ONE.to_owned(), How::Resumed),
            (THREE.to_owned(), TWO.to_owned(), How::Unknown),
        ]
    );
    assert_eq!(archive.kept_out.len(), 1);
    assert_eq!(archive.kept_out[0].why, Why::Form);
    assert_eq!(archive.others, 1);
    let said = format!("{archive:?} {}", archive.kept_out[0].why);
    assert!(
        !said.contains("canary") && !said.contains("masked"),
        "{said}"
    );
}

#[test]
fn no_value_of_a_secret_leaves_an_archive() {
    let home = Home::new("archive-canary").expect("a home of the test");
    let folder = handoffs(&home);
    put(
        &folder,
        &[(&format!("shop/2026-03-03-1000-{CANARY}.md"), "# A name\n")],
    );
    let archive = handoffs::read(&folder, &[], &Planted).expect("the archive reads");
    assert!(!format!("{archive:?}").contains(CANARY));
    assert!(at(&archive, TILL).text.as_str().contains("[masked"));
    assert_eq!(
        archive.kept_out,
        [KeptOut {
            place: Some(ExternalId::from_reported("shop").expect("a place")),
            why: Why::Name
        }]
    );
}

#[test]
fn a_second_import_of_each_archive_gives_the_same_and_nothing_new() {
    let home = Home::new("archive-twice").expect("a home of the test");
    type Read = fn(&Path, &[PathBuf], &dyn Finder) -> io::Result<Archive>;
    let all: [(PathBuf, Read); 3] = [
        (handoffs(&home), handoffs::read),
        (coordinator(&home), coordinator::read),
        (registry(&home), registry::read),
    ];
    for (folder, read) in &all {
        let first = read(folder, &[], &Planted).expect("the archive reads");
        let held: BTreeSet<Mark> = first.documents.iter().map(Document::mark).collect();
        assert_eq!(
            held.len(),
            first.documents.len(),
            "each has a mark of its own"
        );
        assert_eq!(fresh(&first, &BTreeSet::new()).len(), first.documents.len());
        let second = read(folder, &[], &Planted).expect("the archive reads again");
        assert_eq!(second, first);
        assert!(fresh(&second, &held).is_empty());
    }
    let (folder, read) = &all[0];
    let held: BTreeSet<Mark> = read(folder, &[], &Planted)
        .expect("the archive reads")
        .documents
        .iter()
        .map(Document::mark)
        .collect();
    put(folder, &[(TILL, "# Till import\n## 2026-03-04 More\n")]);
    let later = read(folder, &[], &Planted).expect("the archive reads");
    let new = fresh(&later, &held);
    assert_eq!(new.len(), 1, "the one that changed, at its place");
    assert_eq!(new[0].place.as_str(), TILL);
}

#[test]
fn a_file_that_is_no_text_or_too_large_is_kept_out_with_why() {
    let home = Home::new("archive-kept-out").expect("a home of the test");
    let folder = root(&home, "handoffs", &[("shop/2026-03-01-1015-a.md", "")]);
    fs::write(folder.join("shop/2026-03-01-1016-b.md"), b"# \xFF\n").expect("a file");
    let large = fs::File::create(folder.join("shop/2026-03-01-1017-c.md")).expect("a file");
    large.set_len(FILE_MOST + 1).expect("a length");
    let archive = handoffs::read(&folder, &[], &Planted).expect("the archive reads");
    assert_eq!(archive.documents.len(), 1, "an empty handoff is one");
    let why: Vec<Why> = archive.kept_out.iter().map(|one| one.why).collect();
    assert_eq!(why, [Why::NoText, Why::TooLarge]);
}

#[cfg(unix)]
#[test]
fn a_link_is_passed_over_and_a_file_that_others_may_write_is_kept_out() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let home = Home::new("archive-links").expect("a home of the test");
    let elsewhere = root(&home, "elsewhere", &[("2026-03-01-1015-a.md", "# A\n")]);
    let folder = root(&home, "handoffs", &[("shop/2026-03-01-1016-b.md", "# B\n")]);
    symlink(&elsewhere, folder.join("linked")).expect("a link");
    let open = folder.join("shop/2026-03-01-1016-b.md");
    fs::set_permissions(&open, fs::Permissions::from_mode(0o666)).expect("a mode");
    let archive = handoffs::read(&folder, &[], &Planted).expect("the archive reads");
    assert!(archive.documents.is_empty(), "{archive:?}");
    assert_eq!(archive.others, 1);
    assert_eq!(
        archive.kept_out[0].why,
        Why::Unread(io::ErrorKind::PermissionDenied)
    );
}

/// What `hive import archive` ends with in the home, and its two outputs.
fn previewed(home: &Home, kind: &str, folder: &Path) -> (String, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = preview::run(home.folder(), &[], kind, folder, &mut output, &mut errors);
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("text");
    (format!("{code:?}"), text(output), text(errors))
}

fn ended(code: u8) -> String {
    format!("{:?}", std::process::ExitCode::from(code))
}

/// An archive that is larger than what the process may have open is read whole: one entry of a folder
/// is open at a time.
#[test]
fn an_archive_of_many_files_needs_few_open_ones() {
    use super::super::handle::open;
    let home = Home::new("archive-many").expect("a home of the test");
    let id = |at: usize| format!("019af463-8f9b-7001-8203-{at:012x}");
    let folder = |name: &str, files: &[(String, String)]| {
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        root(&home, name, &files)
    };
    let many = 60;
    let written = |at: usize| format!("shop/2026-03-01-10{at:02}-a.md");
    let handed: Vec<_> = (0..many)
        .map(|at| (written(at), "# A\n".to_owned()))
        .collect();
    let entries: Vec<_> = (1..=many)
        .map(|at| {
            let text = format!(
                "{{\"session_id\":\"{}\",\"continues\":\"{}\"}}",
                id(at),
                id(at - 1)
            );
            (format!("{}.json", id(at)), text)
        })
        .collect();
    let messages: Vec<_> = (0..many)
        .map(|at| {
            (
                format!("shop/workers/W-1/mailbox/{at:03}.md"),
                "Go on.\n".to_owned(),
            )
        })
        .collect();
    let (handed, entries, messages) = (
        folder("handoffs", &handed),
        folder("registry", &entries),
        folder("coordinator", &messages),
    );
    let (read, _) = open::within(8, || {
        [
            handoffs::read(&handed, &[], &Planted).expect("the handoffs read"),
            registry::read(&entries, &[], &Planted).expect("the registry reads"),
            coordinator::read(&messages, &[], &Planted).expect("the state reads"),
        ]
    });
    assert!(read.iter().all(|one| one.kept_out.is_empty()), "{read:?}");
    assert_eq!(read[0].documents.len(), many);
    assert_eq!(read[1].lineage.len(), many);
    assert_eq!(read[2].documents.len(), many);
}

/// Where the system gives no more files, the preview names what it did not open and does not end as if
/// it had read the archive.
#[test]
fn a_file_that_did_not_open_is_said_and_the_preview_fails() {
    use super::super::handle::open;
    let home = Home::new("archive-unopened").expect("a home of the test");
    let folder = root(
        &home,
        "handoffs",
        &[
            ("shop/2026-03-01-1015-a.md", "# A\n"),
            ("shop/2026-03-01-1016-b.md", "# B\n"),
        ],
    );
    let (code, _, errors) = previewed(&home, "handoffs", &folder);
    assert_eq!((code, errors.as_str()), (ended(0), ""));
    let first = KeptOut {
        place: Some(ExternalId::from_reported("shop/2026-03-01-1015-a.md").expect("a place")),
        why: Why::Wanting,
    };
    // The root and the folder of the project open before the first file, which does not.
    let opens = (0..20)
        .find(|opens| {
            open::but_one(*opens, || handoffs::read(&folder, &[], &Planted))
                .is_ok_and(|archive| archive.kept_out.first() == Some(&first))
        })
        .expect("one of the opens is that of the first file");
    let archive =
        open::but_one(opens, || handoffs::read(&folder, &[], &Planted)).expect("the root");
    assert_eq!(archive.documents.len(), 1, "{archive:?}");
    let (code, output, errors) = open::but_one(opens, || previewed(&home, "handoffs", &folder));
    assert_eq!(code, ended(1), "{output}");
    assert!(
        output
            .contains("  shop/2026-03-01-1015-a.md: it did not open, since the system had no more"),
        "{output}"
    );
    assert!(
        errors.contains("1 of the files and folders did not open or read"),
        "{errors}"
    );
}

/// A text that the sanitizer did not read to its end is kept out whole.
#[test]
fn a_text_that_the_sanitizer_holds_is_kept_out() {
    let home = Home::new("archive-held").expect("a home of the test");
    let deep = format!("# Deep\n\\{} {CANARY}\n", "x5c".repeat(40));
    let folder = root(&home, "handoffs", &[("shop/2026-03-01-1015-a.md", &deep)]);
    let archive = handoffs::read(&folder, &[], &Planted).expect("the archive reads");
    assert!(archive.documents.is_empty(), "a held text is a document");
    assert_eq!(archive.kept_out[0].why, Why::Held);
}

/// With a sanitizer that is closed no text is searched, so none is read.
#[test]
fn with_a_closed_sanitizer_the_preview_reads_nothing() {
    let home = Home::new("archive-closed").expect("a home of the test");
    let folder = handoffs(&home);
    // A vault whose first file is lost.
    let vault = crate::vault::folder(home.folder());
    fs::create_dir_all(&vault).expect("the folder of the vault");
    fs::write(vault.join("handles.json"), "{}").expect("a file of the vault");
    let (code, output, errors) = previewed(&home, "handoffs", &folder);
    assert_eq!((code, output.as_str()), (ended(1), ""));
    assert!(
        errors.contains("the sanitizer is closed, so nothing is read"),
        "{errors}"
    );
}

/// An entry of the registry is that of the session which names its file, or it is none.
#[test]
fn an_entry_of_another_session_than_its_name_says_is_kept_out() {
    let home = Home::new("archive-named").expect("a home of the test");
    let entry = format!("{{\"session_id\":\"{TWO}\",\"continues\":\"{ONE}\"}}");
    let folder = root(&home, "registry", &[(&format!("{THREE}.json"), &entry)]);
    let archive = registry::read(&folder, &[], &Planted).expect("the archive reads");
    assert!(archive.lineage.is_empty(), "{archive:?}");
    assert_eq!(archive.kept_out[0].why, Why::Form);
}

#[test]
fn a_name_that_does_not_fit_is_said_with_its_folder() {
    let home = Home::new("archive-long").expect("a home of the test");
    // Each of these letters is six signs of an id.
    let name = format!("shop/2026-03-01-1015-{}.md", "\u{0436}".repeat(60));
    let folder = root(&home, "handoffs", &[(&name, "# A\n")]);
    let (code, output, _) = previewed(&home, "handoffs", &folder);
    assert_eq!(code, ended(0), "{output}");
    assert!(
        output.contains("  shop: the name of a file in it is too long\n"),
        "{output}"
    );
}

#[test]
fn a_folder_that_is_another_archive_is_said_to_be_of_no_form() {
    let home = Home::new("archive-other").expect("a home of the test");
    let folder = registry(&home);
    let (code, output, _) = previewed(&home, "handoffs", &folder);
    assert_eq!(code, ended(0), "{output}");
    assert!(
        output.contains("No file has the form of this archive")
            && output.contains("  index.json\n"),
        "{output}"
    );
    let files: Vec<(String, &str)> = (1..=12)
        .map(|at| (format!("shop/{at:02}.md"), "# A\n"))
        .collect();
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (name.as_str(), *text))
        .collect();
    let (_, output, _) = previewed(&home, "handoffs", &root(&home, "loose", &files));
    assert!(output.contains("  shop/10.md\n  and 2 more\n"), "{output}");
}

#[test]
fn a_text_is_of_the_session_that_it_says_and_of_no_other_that_it_names() {
    for (text, own, earlier) in [
        (format!("Session `{ONE}`, shop."), session(ONE), None),
        (
            format!("Session: {ONE}\nIn session {ONE}."),
            session(ONE),
            None,
        ),
        (
            format!("It goes on from session {ONE}."),
            None,
            session(ONE),
        ),
        (format!("Goes on from Session `{ONE}`."), None, session(ONE)),
        (
            format!("Session {TWO}, which goes on from session `{ONE}`."),
            session(TWO),
            session(ONE),
        ),
        (format!("What session {ONE} left open."), None, None),
        (format!("Session {ONE} and session {TWO}"), None, None),
        (format!("Session {ONE}. Session {TWO}."), None, None),
        (
            format!("from session {ONE}, from session {TWO}"),
            None,
            None,
        ),
        (format!("Session {ONE}0"), None, None),
        (format!("ASession {ONE}"), None, None),
        (format!("Continues from: Session {ONE}"), None, session(ONE)),
        (
            format!("Session {TWO}\nContinues from: Session {ONE}"),
            session(TWO),
            session(ONE),
        ),
        (format!("Follows Session {ONE}."), None, None),
        (format!("Previous Session: `{ONE}`"), None, None),
        (
            format!("Session {TWO}. Previous Session: {ONE}"),
            None,
            None,
        ),
        (format!("- Session: {ONE}"), session(ONE), None),
        (format!("> Session {ONE}"), session(ONE), None),
        (
            format!("Written by hand. Session {ONE}"),
            session(ONE),
            None,
        ),
    ] {
        assert_eq!(handoffs::ties(&text), Ties { own, earlier }, "{text}");
    }
}

/// A name with a day or an hour that no calendar and no clock has states no time, and is none of an
/// archive.
#[test]
fn a_date_that_no_calendar_has_is_no_date() {
    let home = Home::new("archive-dates").expect("a home of the test");
    let names = [
        ("shop/2024-02-29-1015-a.md", true),
        ("shop/2026-02-28-2359-a.md", true),
        ("shop/2026-02-29-1015-a.md", false),
        ("shop/2100-02-29-1015-a.md", false),
        ("shop/2026-04-31-1015-a.md", false),
        ("shop/2026-03-01-2715-a.md", false),
        ("shop/2026-03-00-1015-a.md", false),
    ];
    let files = names.map(|(name, _)| (name, "# A\n"));
    let archive =
        handoffs::read(&root(&home, "handoffs", &files), &[], &Planted).expect("it reads");
    for (name, is_one) in names {
        let held = archive
            .documents
            .iter()
            .any(|one| one.place.as_str() == name);
        assert_eq!(held, is_one, "{name}");
    }
    assert_eq!(archive.others, 5);
}

#[test]
fn the_preview_counts_and_says_no_word_of_a_document() {
    let home = Home::new("archive-preview").expect("a home of the test");
    let folder = handoffs(&home);
    put(&folder, &[("shop/2026-03-03-1000-large.md", "\u{0}")]);
    let ran = |kind: &str, folder: &Path| previewed(&home, kind, folder);
    let (code, output, errors) = ran("handoffs", &folder);
    assert_eq!(code, ended(0), "{errors}");
    assert!(
        output.starts_with(
            "documents: 3, of a session: 1, of none that is known: 2\n  handoff: 2\n  pack: 1\n"
        ),
        "{output}"
    );
    assert!(
        output.contains("left alone: 4\n  about.md\n  shop/2026-13-01-1015-no-month.md\n  shop/acct/deeper\n  shop/notes.txt\nkept out: 0\n"),
        "{output}"
    );
    for word in ["Till import", ONE, CANARY] {
        assert!(!output.contains(word), "{output}");
    }
    let (code, output, _) = ran("handoffs", &folder.join("missing"));
    assert_eq!((code, output.as_str()), (ended(2), ""));
    let (code, _, errors) = ran("letters", &folder);
    assert_eq!(code, ended(2));
    assert!(
        errors.contains("handoffs, coordinator, registry"),
        "{errors}"
    );
}

proptest! {
    /// Any split of an import into two, with whatever was held before, leaves the same marks.
    #[test]
    fn what_is_fresh_is_what_is_not_held(
        texts in prop::collection::vec("[a-z#\n ]{0,20}", 0..12),
        holds in prop::collection::vec(any::<bool>(), 12),
    ) {
        let archive = Archive {
            documents: texts
                .iter()
                .enumerate()
                .map(|(at, text)| Document {
                    place: ExternalId::from_reported(&format!("p/{}", at % 5)).expect("a place"),
                    what: What::Handoff,
                    ties: Ties::default(),
                    written: Written::Unknown,
                    text: clean(text.as_bytes(), &Planted).expect("a clean text"),
                })
                .collect(),
            ..Archive::default()
        };
        let all: BTreeSet<Mark> = archive.documents.iter().map(Document::mark).collect();
        let mut held: BTreeSet<Mark> = archive
            .documents
            .iter()
            .zip(&holds)
            .filter(|(_, held)| **held)
            .map(|(document, _)| document.mark())
            .collect();
        for document in fresh(&archive, &held.clone()) {
            held.insert(document.mark());
        }
        prop_assert_eq!(&held, &all);
        prop_assert!(fresh(&archive, &held).is_empty());
    }

    /// No text, however it is cut, stops the reading of a session or of a heading.
    #[test]
    fn any_text_reads(text in "(Session |session:|`|[0-9a-f-]{0,40}|é|#|\n| ){0,30}") {
        let _ = handoffs::ties(&text);
        prop_assert!(headings(&text).all(|(level, title)| level <= 6 && !title.is_empty()));
    }
}

/// A file that only this holds: the system refuses every other open of it, to an administrator on Windows
/// as well. On the systems with file modes the user of the system, root, still opens it, so the names that
/// were asked for tell it there.
fn shut(path: &Path) -> fs::File {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let mut opens = fs::OpenOptions::new();
        opens.read(true).share_mode(0);
        opens.open(path).expect("the file of the test, held")
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let file = fs::File::open(path).expect("the file of the test");
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).expect("a mode");
        file
    }
}

/// A file whose name has no form of an archive may be the login of a harness. It is left alone at every
/// place, and nobody asks the system for it, not even for what it is: what is asked for is each folder and
/// each file of a form of the archive, and nothing else, whatever lies beside them.
#[test]
fn a_file_of_no_form_is_not_opened_wherever_it_stands() {
    use super::super::handle::open;
    type Read = fn(&Path, &[PathBuf], &dyn Finder) -> io::Result<Archive>;
    let home = Home::new("archive-login").expect("a home of the test");
    let entries = [ONE, TWO, THREE, HUB].map(|session| format!("{session}.json"));
    let entries = entries.each_ref().map(String::as_str);
    // Where the logins are put, and the entries that are opened, in their order.
    let all: [(PathBuf, Read, &[&str], &[&str]); 3] = [
        (
            handoffs(&home),
            handoffs::read,
            &["", "shop/", "shop/acct/", ".own/", "shop/.own/"],
            &[
                "shop",
                "2026-03-01-1015-till-import.md",
                "acct",
                "2026-03-02-0900-till-import-0a1b2c3d.md",
            ],
        ),
        (
            coordinator(&home),
            coordinator::read,
            &[
                "",
                "shop/",
                "shop/workers/",
                "shop/workers/W-1/",
                "shop/workers/W-2/mailbox/",
                "shop/workers/own/",
                ".own/",
            ],
            &[
                "shop",
                "state.json",
                "events.log",
                "hub-handoff.md",
                "workers",
                "W-1",
                "brief.md",
                "handoff-g2.md",
                "handoff-g3.md",
                "W-2",
                "NOTES.md",
                "mailbox",
                "001-go-on.md",
                "W-3",
                "progress.md",
                "torn",
                "state.json",
                "hub-handoff.md",
            ],
        ),
        (registry(&home), registry::read, &["", "own/"], &entries),
    ];
    for (folder, read, places, opened) in &all {
        let before = read(folder, &[], &Planted).expect("the archive reads");
        let mut held = Vec::new();
        for place in *places {
            for name in ["login.json", ".login.json", ".login.md"] {
                let file = format!("{place}{name}");
                put(folder, &[(&file, "{}")]);
                held.push(shut(&folder.join(file)));
            }
        }
        let (archive, asked) = open::asked(|| read(folder, &[], &Planted));
        let archive = archive.expect("the archive reads");
        assert_eq!(asked, *opened);
        assert_eq!(archive.kept_out, before.kept_out);
        assert_eq!(archive.documents, before.documents);
        assert!(archive.others > before.others, "each is counted");
        drop(held);
    }
}

/// A home folder and the folder of a harness are refused before anything in them is opened, though they
/// hold files in the forms of an archive.
#[test]
fn a_home_and_the_folder_of_a_harness_are_no_archive() {
    use super::super::handle::open;
    let home = Home::new("archive-homes").expect("a home of the test");
    let tells: [&[&str]; 7] = [
        &[],
        &[".bashrc"],
        &[".profile"],
        &[".zshrc"],
        &["ntuser.dat"],
        &["settings.json", "projects/one.jsonl"],
        &["config.toml", "sessions/one.jsonl"],
    ];
    for (at, tells) in tells.into_iter().enumerate() {
        for (kind, make) in [
            ("handoffs", handoffs as fn(&Home) -> PathBuf),
            ("coordinator", coordinator),
            ("registry", registry),
        ] {
            let folder = home.folder().join(format!("{kind}-{at}"));
            fs::rename(make(&home), &folder).expect("the folder of the case");
            for name in tells {
                put(&folder, &[(name, "{}")]);
            }
            // The first is told by its path alone, and the others by what they hold.
            let homes = if tells.is_empty() {
                vec![home.folder().join("missing"), folder.clone()]
            } else {
                Vec::new()
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let (code, asked) = open::asked(|| {
                preview::run(
                    home.folder(),
                    &homes,
                    kind,
                    &folder,
                    &mut output,
                    &mut errors,
                )
            });
            assert_eq!(format!("{code:?}"), ended(2), "{kind} {tells:?}");
            assert!(asked.is_empty(), "{kind} {tells:?}: {asked:?}");
            assert!(output.is_empty());
            let errors = String::from_utf8(errors).expect("text");
            assert!(errors.contains(HOME), "{errors}");
        }
    }
    // A folder below a home is an archive as any other.
    let below = handoffs(&home);
    let homes = [home.folder().to_owned()];
    let archive = handoffs::read(&below, &homes, &Planted).expect("the archive reads");
    assert_eq!(archive.documents.len(), 2);
}

/// `hive import archive` refuses the home of Hive, so the command gives the preview its homes.
#[test]
fn the_command_refuses_the_home_of_hive() {
    let home = Home::new("archive-command").expect("a home of the test");
    let folder = home.folder().to_str().expect("a path in Unicode");
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let words = ["archive", "handoffs", folder];
    let code = super::super::command::run(home.folder(), &words, &mut output, &mut errors);
    assert_eq!(format!("{code:?}"), ended(2));
    let errors = String::from_utf8(errors).expect("text");
    assert!(errors.contains(HOME), "{errors}");
}

/// Where the listing does not say whether an entry is a folder, a file is opened by its name, and what
/// could be a folder is said and not opened.
#[test]
fn an_entry_of_no_kind_that_is_known_is_opened_only_by_the_name_of_a_file() {
    use super::super::handle::open;
    let home = Home::new("archive-unknown").expect("a home of the test");
    let folder = root(
        &home,
        "handoffs",
        &[("shop/a.md", "# A\n"), ("b.md", "# B\n")],
    );
    let mut reading = Reading::new(&[], &Planted);
    let handle = reading.root(&folder).expect("the root");
    let (shop, asked) =
        open::asked(|| reading.opens(&handle, &["shop"], Hint::Unknown, Kind::Folder));
    assert!(shop.is_none() && asked.is_empty(), "{asked:?}");
    let why = Why::Unread(io::ErrorKind::Unsupported);
    assert_eq!(reading.archive.kept_out[0].why, why);
    let file = reading.opens(&handle, &["b.md"], Hint::Unknown, Kind::File);
    assert!(file.is_some());
}

/// An archive that read is one, though no session in it goes on from another and a stray file lies beside
/// its entries.
#[test]
fn an_archive_without_a_lineage_is_one() {
    let home = Home::new("archive-plain").expect("a home of the test");
    let entry = format!("{{\"session_id\":\"{ONE}\"}}");
    let registry = root(
        &home,
        "registry",
        &[(&format!("{ONE}.json"), &entry), (".DS_Store", "x")],
    );
    let state = root(
        &home,
        "coordinator",
        &[("shop/state.json", "{\"v\":3}"), ("shop/lock", "x")],
    );
    for (kind, folder) in [("registry", &registry), ("coordinator", &state)] {
        let (code, output, _) = previewed(&home, kind, folder);
        assert_eq!(code, ended(0), "{output}");
        assert!(
            output.contains("entries of a registry and states of a coordinator that read: 1\n")
                && output.contains("left alone: 1\n")
                && !output.contains("No file has the form"),
            "{output}"
        );
    }
}

/// The texts of an archive have a bound on their sum: what does not fit is said, with all that follows, and
/// the archive counts as one that did not read to its end.
#[test]
fn the_texts_of_an_archive_have_a_bound_on_their_sum() {
    let home = Home::new("archive-room").expect("a home of the test");
    let names = ["a.md", "b.md", "c.md", "d.md"];
    let files = [
        (names[0], "12345"),
        (names[1], "12345"),
        (names[2], "1"),
        (names[3], ""),
    ];
    let folder = root(&home, "handoffs", &files);
    let mut reading = Reading::new(&[], &Planted);
    assert_eq!(reading.room, TEXTS_MOST);
    reading.room = 9;
    let handle = reading.root(&folder).expect("the root");
    for name in names {
        let place = [name];
        let file = reading.opens(&handle, &place, Hint::Other, Kind::File);
        let file = file.expect("the file opens");
        reading.document(&file, &place, What::Handoff, Written::Unknown, |_| {
            Ties::default()
        });
    }
    let archive = reading.done();
    let taken: Vec<&str> = archive
        .documents
        .iter()
        .map(|one| one.place.as_str())
        .collect();
    assert_eq!(taken, ["a.md", "d.md"], "an empty text takes no room");
    let why: Vec<Why> = archive.kept_out.iter().map(|one| one.why).collect();
    assert_eq!(why, [Why::Full, Why::Full]);
    assert!(Why::Full.is_unread(), "so the preview ends with 1");
}
