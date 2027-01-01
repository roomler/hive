use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};

use hive_store::sqlite::schema::APPLICATION_ID;
use hive_testkit::runner::home::Home;

use super::*;
use crate::daemon::stamp::Stamp;

/// Every name that Hive makes in a home, and that a build from 0.1.0-rc.1 on made, as text and
/// not from the constants of the code: a part that gives a file another name keeps the old one on
/// the list, for a home that an older build filled.
const MADE: &[&str] = &[
    "api.json",
    "api.json.new",
    "daemon.json",
    "daemon.json.new",
    "starting.json",
    "starting.json.new",
    "launched-off.json",
    "launched-off.json.new",
    "hook-key.json",
    "hook-key.json.new",
    "watch.json",
    "watch.json.new",
    "checkouts.json",
    "checkouts.json.new",
    "checkouts.json.broken",
    "commands.jsonl",
    "commands.jsonl.new",
    "jobs-started/proposals",
    "daemon.lock",
    "hive-daemon-0badcafe.task.xml",
    "logs/daemon.log",
    "logs/daemon.1.log",
    "spool/claude-code.dropped",
    "spool/claude-code.dropped.new",
    "spool/claude-code.count",
    "spool/claude-code/open.log",
    "spool/claude-code/d1.seg",
    "spool/claude-code/1893456000000.0123456789abcdef0123456789abcdef.seg",
    "spool/claude-code/1893456000000.0123456789abcdef0123456789abcdef-1.seg.new",
    "spool/claude-code/1893456000000.0123456789abcdef0123456789abcdef.hook",
    "spool/claude-code/unread/d1.seg.12.torn",
    "spool/claude-code/unread/1893456000000.0123456789abcdef0123456789abcdef-1.hook",
    "spool/claude-code/waits/019af463-8f9b-7007-8203-040506070809.log",
    "spool/claude-code/waits/019af463-8f9b-7007-8203-040506070809.log.new",
    "spool/claude-code/waits/019af463-8f9b-7007-8203-040506070809.lost",
    "spool/claude-code/waits/019af463-8f9b-7007-8203-040506070809.lost.new",
    "taken/1893456000000",
    "taken/ends/1893456000000.0123456789abcdef0123456789abcdef.019af463-8f9b-7005-8203-040506070809.019af463-8f9b-7006-8203-040506070809.end",
    "statusline/claude-code/0123456789abcdef0123456789abcdef",
    "statusline/claude-code/0123456789abcdef0123456789abcdef.new",
    "export/state.json",
    "import/claude-code",
    "import/claude-code.lock",
    "import/claude-code.memory",
    "import/claude-code.memory.new",
    "rules/list.json",
    "rules/late.json",
    "rules/late.json.new",
    "launching/019af463-8f9b-7007-8203-040506070809.json",
    "launching/019af463-8f9b-7007-8203-040506070809.json.new",
    "sessions/10000000-0000-4000-8000-000000000001/launched.json",
    "sessions/10000000-0000-4000-8000-000000000001/keeper.json",
    "sessions/10000000-0000-4000-8000-000000000001/tree.json.new",
    "sessions/10000000-0000-4000-8000-000000000001/stream.jsonl",
    "sessions/10000000-0000-4000-8000-000000000001/harness.err",
    "sessions/10000000-0000-4000-8000-000000000001/pending/00000000000000000001-019af463-8f9b-7007-8203-040506070809.json",
    "sessions/10000000-0000-4000-8000-000000000001/connectors/mcp.json",
    "open.html",
    "open.html.new",
    "tui.json",
    "tui.json.4242.new",
    "ratings.jsonl",
    "vault/vault.json",
    "vault/handles.json",
    "vault/handles.json.4242-7.new",
    "vault/known.json",
    "vault/key.txt",
    "vault/key.json",
    "vault/vault.lock",
    "vault/grants/019af463-8f9b-7007-8203-040506070809.json",
    "vault/files/matcher.key.age",
    "vault/files/client/reports-db.0123.bound.age",
    "vault/files/client/reports-db.0123.bound.age.4242-8.new",
    "blobs/sha256/9f/86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    "blobs/sha256/9f/9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08.4242-1.part",
    "ids.json",
    "ids.json.new",
    "hive.db.lock",
    "hive.db-wal",
    "hive.db-shm",
    "hive.db-journal",
    "hive.db.before-7-1893",
    "hive.db.before-7-1893.part",
    "hive.db.anew",
    "hive.db.anew.kept",
    "hive.db.damaged-2026-05-04T03-02-01Z-lost-2",
    "hive.db.damaged-2026-05-04T03-02-01Z-lost-2-wal",
    "hive.db",
    "setup/claude/0123456789abcdef/record.json",
    "setup/claude/0123456789abcdef/before.json",
    "setup/claude/0123456789abcdef/after.json.hive-new",
    "setup/claude/0123456789abcdef/chained.json",
    "setup/claude/0123456789abcdef/http.json",
    "setup/install.json.new",
    "setup/install.json.4711.new",
    "setup/install.json",
];

/// Files of a person, in the home and in each kind of folder of Hive's, with names near to those of
/// the list among them.
const THEIRS: &[&str] = &[
    "rules.toml",
    "prices.toml",
    "accounts.toml",
    "vault.toml",
    "roles/writer.md",
    "projects/shop/project.toml",
    "nodes-check/1/table.md",
    "letter.txt",
    "api.json.bak",
    "hive.db.mine",
    "hive.db.before-the-move",
    "hive.db.before-7-1893.copy",
    "hive.db.anew.mine",
    "hive.db.damaged-and-mine",
    "hive.db.damaged-2026-05-04T03-02-01Z-lost-letter",
    "tui.json.old.new",
    "a.xml",
    "jobs-started/letter.txt",
    "logs/letter.txt",
    "logs/daemon.old.log",
    "logs/daemon.0.log",
    "logs/daemon.5.log",
    "logs/daemon.01.log",
    "logs/daemon.20300101.log",
    "spool/letter.dropped.txt",
    "spool/claude-code/letter.txt",
    "spool/claude-code/unread/letter.txt",
    "spool/claude-code/waits/letter.log",
    "spool/claude-code/waits/letter.lost",
    "spool/claude-code/waits/019af463-8f9b-7007-8203-040506070809.txt",
    "spool/claude-code/waits/019af4638f9b70078203040506070809.log",
    "spool/claude-code/waits/letters-of-a-friend-about-the-garden.lost",
    "spool/claude-code/waits.old/019af463-8f9b-7007-8203-040506070809.log",
    "taken/letter",
    "taken/ends/letter.end",
    "statusline/claude-code/letter",
    "export/letter.json",
    "import/letter",
    "rules/mine.toml",
    "launching/letter.json",
    "sessions/letter/stream.jsonl",
    "sessions/10000000-0000-4000-8000-000000000001/letter.txt",
    "sessions/10000000-0000-4000-8000-000000000001/pending/letter.json",
    "sessions/10000000-0000-4000-8000-000000000001/connectors/letter.json",
    "sessions/10000000-0000-4000-8000-000000000001/anthropic/profile.json",
    "vault/letter.txt",
    "vault/grants/letter.txt",
    "vault/files/client/letter.txt",
    "blobs/letter.txt",
    "blobs/sha256/9f/letter.txt",
    "setup/letter.txt",
    "setup/claude/0123456789abcdef/letter.json",
    "setup/claude/letter/record.json",
];

/// What Hive writes into the file `path` of [`MADE`], where its bytes tell whose it is.
fn real(path: &str) -> Option<Vec<u8>> {
    let stamp = "1893456000000.0123456789abcdef0123456789abcdef";
    if !MADE.contains(&path) {
        return None;
    }
    let is = |name: &str| path.strip_suffix(".new").unwrap_or(path) == name;
    let hook = r#"{"session_id":"one","hook_event_name":"Stop"}"#;
    let text = if is("api.json") {
        r#"{"api":1,"port":4242,"proof":"00","token":"00"}"#.to_owned()
    } else if is("daemon.json") {
        r#"{"port":4242,"process":7,"started_at":"2030-01-01T00:00:00.000Z"}"#.to_owned()
    } else if is("starting.json") {
        r#"{"made":8,"process":7,"step":"opens"}"#.to_owned()
    } else if is("launched-off.json") {
        r#"{"again":false,"made":8,"process":7,"why":"the store failed"}"#.to_owned()
    } else if is("hook-key.json") {
        r#"{"key":null,"port":4242}"#.to_owned()
    } else if is("watch.json") {
        r#"{"version":1,"boot":null,"held":[]}"#.to_owned()
    } else if is("checkouts.json") {
        r#"{"version":1,"checkouts":[{"folder":"/work/shop","since":"2030-01-01T00:00:00.000Z"}]}"#
            .to_owned()
    } else if path.starts_with("logs/") {
        "2030-01-01T00:00:00.000Z hive daemon: it serves\n2030".to_owned()
    } else if path.contains(".dropped") || path.contains(".count") {
        "too_large 2\nspool_full 14\n".to_owned()
    } else if path.contains("/waits/") && path.contains(".lost") {
        r#"{"lost":4,"folder":"/work/shop","since":"2030-01-01T00:00:00.000Z"}"#.to_owned()
    } else if path.starts_with("spool/") && path.contains(".hook") {
        hook.to_owned()
    } else if path.starts_with("spool/") {
        let stamp = Stamp::parse(stamp).expect("a stamp");
        let frame = spool::framed(&stamp, spool::NO_FLAGS, hook.as_bytes()).expect("a frame");
        return Some([frame.clone(), frame].concat());
    } else if path == "taken/1893456000000" {
        format!("{stamp}\n{stamp} 0123456789abcdef0123456789abcdef.18.ab29acaf\n")
    } else if path.starts_with("statusline/") {
        "0123456789abcdef".repeat(4)
    } else if is("export/state.json") {
        r#"{"version":1,"endpoint":"http://127.0.0.1:9","pending":[]}"#.to_owned()
    } else if is("import/claude-code") {
        let folder = std::env::temp_dir().join("a sh\u{f6}p");
        format!("{0}\n{0}\n", folder.display())
    } else if ["import/claude-code.lock", "jobs-started/proposals"].contains(&path) {
        String::new()
    } else if is("import/claude-code.memory") {
        r#"{"bindings":[],"handed":[],"marked":[]}"#.to_owned()
    } else if is("rules/late.json") {
        r#"{"version":1,"days":{}}"#.to_owned()
    } else if is("rules/list.json") {
        r#"{"closed":{},"format":1,"rules":[],"said":"00","version":"00"}"#.to_owned()
    } else if path.starts_with("blobs/") && !path.ends_with(".part") {
        "test".to_owned()
    } else if path == "ids.json.new" {
        r#"{"node":"one","person":"two","unfiled":"three"}"#.to_owned()
    } else if path.starts_with("setup/install.json.") {
        let record = record::Record::new(None, "/a sh\u{f6}p/hive".into());
        serde_json::to_string_pretty(&record).expect("a record")
    } else {
        return None;
    };
    Some(text.into_bytes())
}

/// How the bytes of the file `path` tell whose it is, by the list.
fn told_at(path: &str) -> Option<Told> {
    let mut list = HOME;
    for part in path.split('/') {
        let made = list
            .iter()
            .find(|made| !matches!(made.what, What::Ahead(_)) && made.is(OsStr::new(part)));
        match &made?.what {
            What::Folder(under) | What::AnyFolder(under) => list = under,
            What::Told(told) => return Some(*told),
            _ => return None,
        }
    }
    None
}

/// The files of `paths` in `home`, each with a text of a person.
fn letters(home: &Path, paths: &[&str]) {
    for path in paths {
        let file = home.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder is made");
        fs::write(&file, path).expect("the file is written");
    }
}

fn strangers(home: &Path) -> Vec<PathBuf> {
    unproven(home).strangers
}

/// Puts a store that was never closed into the home: its journal alone says that it is Hive's.
fn never_closed(home: &Path) {
    let (database, journal) = guard::moments::never_closed();
    fs::write(home.join("hive.db"), database).expect("the database");
    fs::write(home.join("hive.db-wal"), journal).expect("its journal");
}

/// The files of `paths` in `home`, each with what Hive writes there or with a text of its own.
fn fill(home: &Path, paths: &[&str]) {
    for path in paths {
        let file = home.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder is made");
        match *path {
            "hive.db" | "HIVE.db" => fs::write(&file, header(APPLICATION_ID)),
            "ids.json" => ids::write_ids(home, &the_ids()),
            "daemon.lock" => fs::write(&file, ""),
            "setup/install.json" | "Setup/install.json" => {
                fs::write(&file, real("setup/install.json.new").expect("a record"))
            }
            _ => fs::write(
                &file,
                real(path).unwrap_or_else(|| path.as_bytes().to_vec()),
            ),
        }
        .expect("the file is written");
    }
}

/// The header of a file of SQLite whose application id is `id`.
fn header(id: i32) -> Vec<u8> {
    let mut header = b"SQLite format 3\0".to_vec();
    header.resize(100, 0);
    header[68..72].copy_from_slice(&id.to_be_bytes());
    header
}

fn the_ids() -> hive_store::ingest::Home {
    let id = |last: u8| format!("019af463-8f9b-7005-8203-0405060708{last:02}");
    hive_store::ingest::Home {
        node: id(1).parse().expect("an id"),
        person: id(2).parse().expect("an id"),
        unfiled: id(3).parse().expect("an id"),
    }
}

/// The files under `home` that are there, by their paths with `/`.
fn files_in(home: &Path) -> Vec<String> {
    fn under(folder: &Path, home: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).expect("the folder lists") {
            let path = entry.expect("an entry").path();
            if fs::symlink_metadata(&path).expect("it is there").is_dir() {
                under(&path, home, found);
            } else {
                let below = path.strip_prefix(home).expect("below the home");
                found.push(below.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut found = Vec::new();
    under(home, home, &mut found);
    found.sort();
    found
}

fn sorted(paths: &[&str]) -> Vec<String> {
    let mut paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    paths.sort();
    paths
}

fn below(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect()
}

/// A folder of a test, and the home in it, filled with `paths`.
fn home_of(word: &str, paths: &[&str]) -> (Home, PathBuf) {
    let test = Home::new(word).expect("a folder of the test");
    let home = test.folder().join("home");
    fs::create_dir_all(&home).expect("the home is made");
    fill(&home, paths);
    (test, home)
}

/// A program that lies in no home of the tests.
fn elsewhere() -> &'static Path {
    Path::new("")
}

#[test]
fn every_name_that_hive_makes_or_made_goes_and_the_home_with_it() {
    let (_test, home) = home_of("setup-made-all", MADE);
    fs::create_dir_all(home.join("sessions/10000000-0000-4000-8000-000000000001/anthropic"))
        .expect("the empty folder of a session");
    assert_eq!(look(&home, elsewhere()), Taken::default());
    assert_eq!(files_in(&home), sorted(MADE), "a look removes nothing");
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(taken, Taken::default());
    assert!(!home.exists());
    assert_eq!(
        taken.said(Path::new("h"), true),
        "the home h is removed, with its database and logs"
    );
    take(&home, elsewhere()).expect("a home that is gone is nothing to do");
}

/// What the daemon keeps of a session that waits for its folder, by the code that writes it: the inputs, and the count of those
/// that had no room. All of it goes, and its folder. A file of a person beside it stays and is named.
#[test]
fn what_a_session_that_waits_left_goes_and_a_file_beside_it_stays() {
    use crate::daemon::spool::Note;
    use crate::daemon::waits::{BOUNDS, Bounds, Input, Kept, Said, Waits};

    let none = Bounds {
        of_one: 0,
        of_all: 0,
    };
    let fills = |home: &Path| {
        let one = "019af463-8f9b-7007-8203-040506070809"
            .parse()
            .expect("an id");
        let stamp = |n: u8| {
            let text = format!("189345600000{n}.0123456789abcdef0123456789abcdef");
            Stamp::parse(&text).expect("a stamp")
        };
        // As the file of the session holds it.
        let said = serde_json::json!({"kind": "hook", "folder": "/work/shop"});
        let said: Said = serde_json::from_value(said).expect("it reads");
        for (n, bounds, kept) in [(1, BOUNDS, Kept::Waits), (2, none, Kept::Lost)] {
            let input = Input {
                stamp: stamp(n),
                said: said.clone(),
                note: Note::default(),
                body: b"{}".to_vec(),
            };
            let (mut waits, _) = Waits::open(home, bounds);
            let came = waits.keep(("claude-code", one), &input);
            assert_eq!(came.expect("it is written"), kept);
        }
    };
    let (_test, home) = home_of("setup-made-waits", &["ids.json"]);
    fills(&home);
    let made = files_in(&home);
    assert_eq!(made.len(), 3, "the ids, the inputs and the count: {made:?}");
    // Where nothing proves the home, as after a person deleted it, they are told by what they hold.
    fs::remove_file(home.join("ids.json")).expect("the ids go");
    assert_eq!(strangers(&home), Vec::<PathBuf>::new());
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(taken, Taken::default());
    assert!(!home.exists());

    let letter = "spool/claude-code/waits/letter.txt";
    let (_test, home) = home_of("setup-made-waits-beside", &["ids.json", letter]);
    fills(&home);
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(below(&taken.stays), [letter]);
    assert_eq!(files_in(&home), [letter]);
}

/// The names that the list gives for its folders are those of the text above, whole.
#[test]
fn the_folders_of_a_home_are_those_that_hold_what_hive_makes() {
    let folders = MADE.iter().filter_map(|path| Some(path.split_once('/')?.0));
    assert_eq!(folders_of_a_home(), folders.collect());
}

#[test]
fn what_a_person_put_into_the_home_stays_wherever_it_lies_and_is_named() {
    let (_test, home) = home_of("setup-made-theirs", MADE);
    fill(&home, THEIRS);
    let seen = look(&home, elsewhere());
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(seen, taken, "the look before says what the removal keeps");
    assert_eq!(files_in(&home), sorted(THEIRS));
    for path in THEIRS {
        assert_eq!(
            fs::read_to_string(home.join(path)).expect("it reads"),
            *path,
            "no byte of it changed"
        );
        let stays = below(&taken.stays);
        assert!(
            stays
                .iter()
                .any(|stays| path == stays || path.starts_with(&format!("{stays}/"))),
            "{path} is among what is said to stay: {stays:?}"
        );
    }
    let again = take(&home, elsewhere()).expect("a second time");
    assert_eq!(again, taken, "and the second time takes no more");
}

#[test]
fn what_stays_is_said_with_its_count_and_the_first_names() {
    let of = |stays: &[&str]| Taken {
        stays: stays.iter().map(PathBuf::from).collect(),
        ..Taken::default()
    };
    let home = Path::new("h");
    assert_eq!(of(&[]).said(home, false), "remove the home h");
    assert_eq!(
        of(&["rules.toml"]).said(home, false),
        "remove what Hive made in the home h, and keep the folder: it holds 1 entry that Hive did not make: rules.toml"
    );
    assert_eq!(
        of(&["a", "b", "c", "d", "e"]).said(home, true),
        "what Hive made in the home h is removed, with its database and logs, and the folder is kept: it holds 5 entries that Hive did not make: a, b, c, d, e"
    );
    assert_eq!(
        of(&["a", "b", "c\u{1b}[2J", "d", "e", "f", "g"]).said(home, true),
        "what Hive made in the home h is removed, with its database and logs, and the folder is kept: it holds 7 entries that Hive did not make: a, b, c\\u{1b}[2J, d, e and 2 more"
    );
    let links = Taken {
        links: vec!["logs".into()],
        ..Taken::default()
    };
    assert_eq!(
        links.said(home, true),
        "the home h is removed, with its database and logs; what these links in it lead to stays: logs"
    );
}

#[test]
fn a_folder_where_hive_makes_a_file_stays_and_so_does_a_file_where_it_makes_a_folder() {
    let theirs = [
        "hive.db/letter.txt",
        "daemon.lock/letter.txt",
        "logs",
        "sessions",
    ];
    let (_test, home) = home_of("setup-made-kinds", &theirs);
    fill(&home, &["ids.json"]);
    fs::create_dir_all(home.join("api.json")).expect("an empty folder");
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(
        below(&taken.stays),
        ["api.json", "daemon.lock", "hive.db", "logs", "sessions"]
    );
    assert_eq!(files_in(&home), sorted(&theirs));
    assert!(home.join("api.json").is_dir());
}

/// A link at `link` to the folder `target`: a junction on Windows, which lets no user without a
/// right of its own make a link, and each user make a junction.
pub(in crate::setup) fn link_to_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("the link is made");
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch, so each path is written with the separator
        // of the system alone.
        let made = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link.components().collect::<PathBuf>())
            .arg(target.components().collect::<PathBuf>())
            .output()
            .expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

#[test]
fn a_link_in_the_home_goes_as_a_link_and_what_it_leads_to_stays() {
    let (test, home) = home_of(
        "setup-made-links",
        &["hive.db", "spool/claude-code/open.log"],
    );
    let disk = test.folder().join("disk");
    let there = [
        "logs/daemon.log",
        "unread/d1.seg.1.torn",
        "sha256/letter.txt",
    ];
    fill(&disk, &there);
    fs::create_dir_all(home.join("blobs")).expect("a folder");
    // At the top of the home, and in folders of Hive's, over files that have names of the list.
    link_to_folder(&disk.join("logs"), &home.join("logs"));
    link_to_folder(&disk.join("unread"), &home.join("spool/claude-code/unread"));
    link_to_folder(&disk.join("sha256"), &home.join("blobs/sha256"));
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(taken.stays, Vec::<PathBuf>::new());
    assert_eq!(
        below(&taken.links),
        ["logs", "spool/claude-code/unread", "blobs/sha256"]
    );
    assert!(!home.exists());
    assert_eq!(files_in(&disk), sorted(&there), "nothing was followed");
}

#[test]
fn a_link_that_a_person_made_beside_the_names_of_the_list_stays() {
    let (test, home) = home_of("setup-made-their-link", &["hive.db"]);
    let disk = test.folder().join("disk");
    fill(&disk, &["hive.db", "letter.txt"]);
    link_to_folder(&disk, &home.join("disk"));
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(below(&taken.stays), ["disk"]);
    assert_eq!(files_in(&disk), ["hive.db", "letter.txt"]);
    assert!(home.join("disk").join("letter.txt").is_file());
}

/// A database that is a link to a file on another disk, as `guard` reads it. Windows lets no user
/// without a right of its own make a link to a file.
#[cfg(unix)]
#[test]
fn a_database_that_is_a_link_goes_as_a_link() {
    let (test, home) = home_of("setup-made-linked-db", &["ids.json"]);
    let disk = test.folder().join("disk");
    fill(&disk, &["hive.db"]);
    std::os::unix::fs::symlink(disk.join("hive.db"), home.join("hive.db")).expect("a link");
    std::os::unix::fs::symlink(disk.join("gone"), home.join("api.json")).expect("a link");
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(below(&taken.links), ["api.json", "hive.db"]);
    assert!(!home.exists());
    assert_eq!(files_in(&disk), ["hive.db"]);
}

#[test]
fn a_home_that_is_a_link_is_emptied_of_what_hive_made_and_the_link_and_its_folder_stay() {
    let (test, there) = home_of("setup-made-linked-home", MADE);
    fill(&there, &["letter.txt"]);
    let home = test.folder().join("linked");
    link_to_folder(&there, &home);
    // Also where it is named with a separator behind it, through which a system looks past the link.
    let named = PathBuf::from(format!("{}/", home.display()));
    for (home, stays) in [(&home, vec!["letter.txt"]), (&named, vec![])] {
        let seen = look(home, elsewhere());
        assert!(seen.linked, "{}", home.display());
        let taken = take(home, elsewhere()).expect("nothing holds it up");
        assert_eq!(seen, taken);
        assert_eq!(below(&taken.stays), stays);
        assert!(taken.said(home, true).contains("it is a link, which stays"));
        assert!(
            fs::symlink_metadata(test.folder().join("linked")).is_ok_and(|home| home.is_symlink())
        );
        assert_eq!(files_in(&there), stays);
        let _ = fs::remove_file(there.join("letter.txt"));
    }
    assert!(there.is_dir());
}

#[test]
fn a_home_named_through_a_folder_of_its_own_goes_whole() {
    let (_test, home) = home_of("setup-made-dots", MADE);
    take(&home.join("logs").join(".."), elsewhere()).expect("nothing holds it up");
    assert!(!home.exists());
}

/// A run that ends before any one of its removals leaves what the next takes for a home of Hive,
/// and the next finishes: with a record of setup, with none, and with files of a person.
#[test]
fn a_removal_that_ends_anywhere_is_gone_on_with_by_the_next() {
    // One of each kind of place, in the order of the removal.
    let made = [
        "api.json",
        "logs/daemon.log",
        "spool/claude-code/open.log",
        "vault/files/client/reports-db.0123.bound.age",
        "hive.db.lock",
        "hive.db",
        "ids.json",
        "setup/claude/0123456789abcdef/record.json",
        "setup/install.json",
    ];
    for (word, made) in [("record", &made[..]), ("database", &made[..7])] {
        for theirs in [&[][..], &["logs/letter.txt", "rules.toml"]] {
            let mut ends_before = 0;
            loop {
                let (_test, home) = home_of(&format!("setup-made-stop-{word}"), made);
                fill(&home, theirs);
                let removed = Cell::new(0);
                let ended = catch_unwind(AssertUnwindSafe(|| {
                    take_with(&home, elsewhere(), &|_| {
                        if removed.get() == ends_before {
                            // An end of the run, which no hook of a panic says.
                            std::panic::resume_unwind(Box::new(()));
                        }
                        removed.set(removed.get() + 1);
                        Ok(())
                    })
                }));
                if ended.is_ok() {
                    assert!(ends_before > made.len(), "each removal was a place to end");
                    break;
                }
                let known = record::file(&home).is_file() || holds_hive(&home);
                if known {
                    take(&home, elsewhere()).expect("the next run");
                } else {
                    assert!(
                        !theirs.is_empty(),
                        "{word}: ended before removal {ends_before}, and the next run takes it for no home of Hive"
                    );
                }
                if theirs.is_empty() {
                    assert!(!home.exists(), "{word}: ended before removal {ends_before}");
                } else {
                    assert_eq!(files_in(&home), sorted(theirs), "{word}: {ends_before}");
                }
                ends_before += 1;
            }
        }
    }
}

/// What the system does not let go holds up nothing but the ids and the record, which the next undo
/// needs.
#[test]
fn a_file_that_does_not_go_is_named_and_the_record_stays_until_it_does() {
    let (_test, home) = home_of("setup-made-held", MADE);
    let asked = RefCell::new(Vec::new());
    let error = take_with(&home, elsewhere(), &|path| {
        asked.borrow_mut().push(path.to_owned());
        if path.ends_with("logs/daemon.log") {
            Err(io::Error::other("another program holds it"))
        } else {
            Ok(())
        }
    })
    .expect_err("a file is held");
    let said = error.to_string();
    assert!(
        said.starts_with("1 of its files and folders did not go")
            && said.contains("daemon.log: another program holds it"),
        "{said}"
    );
    let left = files_in(&home);
    let mut kept: Vec<&str> = MADE
        .iter()
        .copied()
        .filter(|path| path.starts_with("setup/"))
        .collect();
    kept.extend(["logs/daemon.log", "ids.json"]);
    assert_eq!(left, sorted(&kept), "all else is gone");
    take(&home, elsewhere()).expect("the next run");
    assert!(!home.exists());
}

/// Windows refuses the removal of a file that another program holds open without sharing that.
#[cfg(windows)]
#[test]
fn a_log_that_another_program_holds_open_is_named() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let (_test, home) = home_of("setup-made-open", MADE);
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(home.join("logs").join("daemon.log"))
        .expect("the log opens");
    let error = take(&home, elsewhere()).expect_err("the log is held");
    assert!(error.to_string().contains("daemon.log"), "{error}");
    assert!(record::file(&home).is_file());
    drop(held);
    take(&home, elsewhere()).expect("the next run");
    assert!(!home.exists());
}

#[test]
fn a_program_in_the_home_is_left_to_its_own_step_and_is_no_file_of_a_person() {
    let (_test, home) = home_of("setup-made-program", MADE);
    fill(&home, &["bin/hive", "bin/hive.old"]);
    let program = home.join("bin").join("hive");
    let seen = look(&home, &program);
    assert_eq!(seen.said(Path::new("h"), false), "remove the home h");
    let taken = take(&home, &program).expect("nothing holds it up");
    assert!(taken.program && taken.stays.is_empty(), "{taken:?}");
    assert!(
        taken.said(Path::new("h"), true).ends_with(
            "the program in it goes last, and the folder with it where it is empty then"
        ),
    );
    assert_eq!(files_in(&home), ["bin/hive", "bin/hive.old"]);
    fill(&home, &["bin/another"]);
    let taken = take(&home, &program).expect("nothing holds it up");
    assert_eq!(below(&taken.stays), ["bin/another"]);
    for path in ["bin/hive", "bin/hive.old", "bin/another"] {
        fs::remove_file(home.join(path)).expect("the program goes");
    }
    let taken = take(&home, &program).expect("nothing holds it up");
    assert_eq!(
        below(&taken.stays),
        ["bin"],
        "a folder that setup did not make stays, and is said"
    );
}

#[test]
fn a_folder_is_a_home_of_hive_by_its_database_by_its_ids_or_where_it_is_empty() {
    let holds = |paths: &[&str]| {
        let (_test, home) = home_of("setup-made-holds", &[]);
        for path in paths {
            // The proofs as Hive writes them, and else a text of a person.
            if ["hive.db", "ids.json"].contains(path) {
                fill(&home, &[path]);
            } else {
                letters(&home, &[path]);
            }
        }
        holds_hive(&home)
    };
    for made in ["hive.db", "ids.json"] {
        assert!(holds(&["letter.txt", made]), "{made}");
    }
    assert!(holds(&[]), "a folder that holds nothing");
    let (_test, home) = home_of("setup-made-holds-empty", &[]);
    fs::create_dir(home.join("setup")).expect("the folder of a record that is gone");
    fs::write(home.join("daemon.lock"), "").expect("the lock of a daemon that ended");
    assert!(holds_hive(&home));
    fs::create_dir(home.join("letters")).expect("a folder");
    assert!(!holds_hive(&home));
    for theirs in [
        "letter.txt",
        "logs/daemon.log",
        "api.json",
        "rules/list.json",
        "hive.db.mine",
        "hive.db/letter.txt",
        "hive.db.lock",
        "hive.db-wal",
        "hive.db.before-7-1893",
        "daemon.lock",
        "setup/letter.txt",
    ] {
        assert!(!holds(&[theirs]), "{theirs}");
    }
    let (_test, home) = home_of("setup-made-holds-none", &["letter.txt"]);
    assert!(!holds_hive(&home.join("nowhere")));
}

/// A name in another case is the same file on Windows and on macOS, and another on Linux.
#[test]
fn a_name_is_compared_as_the_system_compares_it() {
    let (_test, home) = home_of("setup-made-case", &["Logs/Daemon.log", "HIVE.db"]);
    let taken = take(&home, elsewhere()).expect("nothing holds it up");
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(taken, Taken::default());
        assert!(!home.exists());
    } else {
        assert_eq!(below(&taken.stays), ["HIVE.db", "Logs"]);
    }
}

/// The counts of coverage are Hive's in a build that measures it, and a person's file in every other.
#[test]
#[allow(unexpected_cfgs)]
fn the_counts_of_coverage_are_hives_only_where_it_measures_coverage() {
    // With a proof, since undo stops at a name of the list in a folder that has none.
    let (_test, home) = home_of("setup-made-counts", &["setup/install.json"]);
    let counts = home.join("default_9222953865281200682_0_6132.profraw");
    fs::write(&counts, "counts").expect("the counts are written");
    fs::write(home.join("default_shop.profraw"), "mine").expect("a file of the person");
    take(&home, Path::new("")).expect("undo ends");
    assert_eq!(counts.exists(), !cfg!(coverage));
    assert!(home.join("default_shop.profraw").is_file());
}

/// A database and ids of another program in a home of Hive stay, and are named. The files beside
/// such a database stay with it.
#[test]
fn a_database_and_ids_that_are_not_hives_stay_and_make_no_home() {
    let beside = ["hive.db-wal", "hive.db.before-7-1893"];
    for theirs in [
        header(0x1234_5678),
        header(0),
        b"a text".to_vec(),
        b"a text that is longer than the header of a file of SQLite, in which nothing is where it would be".to_vec(),
    ] {
        let (_test, home) = home_of("setup-made-foreign", &[]);
        fs::write(home.join("hive.db"), &theirs).expect("a database of the person");
        assert!(!holds_hive(&home));
        fs::write(home.join("ids.json"), r#"{"customers":[1,2,3]}"#).expect("their ids");
        assert!(!holds_hive(&home));
        assert_eq!(below(&strangers(&home)), ["hive.db", "ids.json"]);
        fill(&home, &beside);
        fill(&home, &["setup/install.json", "logs/daemon.log"]);
        let seen = look(&home, elsewhere());
        let taken = take(&home, elsewhere()).expect("nothing holds it up");
        assert_eq!(seen, taken);
        let stay = ["hive.db", beside[0], beside[1], "ids.json"];
        assert_eq!(below(&taken.stays), stay);
        assert_eq!(files_in(&home), stay);
        assert_eq!(fs::read(home.join("hive.db")).expect("it reads"), theirs);
    }
    // A file that never got a byte proves nothing, and holds nothing to keep.
    let (_test, home) = home_of("setup-made-no-byte", &["ids.json"]);
    fs::write(home.join("hive.db"), "").expect("a database without a byte");
    take(&home, elsewhere()).expect("nothing holds it up");
    assert!(!home.exists());
    fs::create_dir(&home).expect("the folder again");
    fs::write(home.join("hive.db"), "").expect("a database without a byte");
    assert!(!guard::is_of_hive(&home.join("hive.db")));
    assert!(holds_hive(&home), "as an empty folder");
}

/// The database of a first start that was killed before the id of Hive stood in it is nothing to lose:
/// undo takes it, with the ids or alone, and setup goes on over it. What a person put beside it stays.
#[test]
fn a_database_in_which_nothing_was_written_yet_goes() {
    for (at, moment) in guard::moments::all().iter().enumerate() {
        for made in [
            &["ids.json", "daemon.lock", "letter.txt"][..],
            &["letter.txt"],
            &[],
        ] {
            let (_test, home) = home_of("setup-made-blank", made);
            guard::moments::put(&home, moment);
            assert_eq!(
                unproven(&home),
                Unproven::default(),
                "moment {at}, {made:?}"
            );
            take(&home, elsewhere()).expect("nothing holds it up");
            let stays = made.contains(&"letter.txt");
            assert_eq!(home.exists(), stays, "moment {at}, {made:?}");
            if stays {
                assert_eq!(files_in(&home), ["letter.txt"], "moment {at}, {made:?}");
            }
        }
    }
    // A copy before a migration holds what a database held.
    let damaged = "hive.db.damaged-2026-05-04T03-02-01Z-lost-2";
    let (_test, home) = home_of("setup-made-blank-copy", &["hive.db.before-7-1893", damaged]);
    guard::moments::put(&home, &guard::moments::all()[4]);
    assert_eq!(below(&strangers(&home)), ["hive.db.before-7-1893", damaged]);
}

/// A store that was never closed, as one whose daemon was killed, says in its journal alone that it
/// is Hive's.
#[test]
fn a_store_that_was_never_closed_is_hives_by_its_journal() {
    let (_test, home) = home_of("setup-made-journal", &[]);
    never_closed(&home);
    let database = fs::read(home.join("hive.db")).expect("it reads");
    assert_eq!(database[68..72], [0; 4], "the header holds no id yet");
    assert!(holds_hive(&home));
    take(&home, elsewhere()).expect("nothing holds it up");
    assert!(!home.exists());
}

/// What setup refuses a folder for: files under names of the list, in a folder that is no home.
#[test]
fn a_folder_that_is_no_home_and_holds_names_of_hives_is_told() {
    let of = |paths: &[&str]| {
        let (_test, home) = home_of("setup-made-strangers", &[]);
        for path in paths {
            // The proofs as Hive writes them, and else a text of a person.
            if ["hive.db", "ids.json"].contains(path) {
                fill(&home, &[path]);
            } else {
                letters(&home, &[path]);
            }
        }
        below(&strangers(&home))
    };
    let theirs = [
        "api.json",
        "checkouts.json",
        "export/state.json",
        "import/claude-code",
        "logs/daemon.log",
        "open.html",
        "taken/2024",
        "vault/files/team/mail.age",
        "vault/key.txt",
        "watch.json",
    ];
    assert_eq!(of(&theirs), theirs);
    assert_eq!(of(&["logs", "api.json/letter.txt"]), ["api.json", "logs"]);
    assert_eq!(
        of(&["daemon.lock"]),
        ["daemon.lock"],
        "a lock that says something"
    );
    let near = [
        "letter.txt",
        "rules.toml",
        "logs/letter.txt",
        "logs/daemon.7.log",
        "vault/letter.txt",
        "vault/files/client/letter.txt",
    ];
    assert_eq!(of(&near), Vec::<String>::new());
    for proof in ["hive.db", "ids.json"] {
        assert_eq!(of(&["api.json", proof]), Vec::<String>::new(), "{proof}");
    }

    let (_test, home) = home_of("setup-made-strangers-none", &["letter.txt"]);
    assert_eq!(strangers(&home.join("nowhere")), Vec::<PathBuf>::new());
    for folder in ["logs", "vault/files", "setup/claude", "api.json"] {
        fs::create_dir_all(home.join(folder)).expect("an empty folder");
    }
    fs::write(home.join("daemon.lock"), "").expect("an empty lock");
    assert_eq!(strangers(&home), Vec::<PathBuf>::new());
    fill(&home, &["open.html"]);
    assert_eq!(below(&strangers(&home)), ["open.html"]);
    let record = record::Record::new(None, home.join("hive"));
    record::write(&home, &record).expect("the record of setup");
    assert_eq!(strangers(&home), Vec::<PathBuf>::new());
}

/// While a daemon holds the lock of the home, nothing goes, and while the home goes, no daemon takes
/// its lock.
#[test]
fn nothing_goes_from_under_a_daemon_and_none_starts_while_the_home_goes() {
    let (_test, home) = home_of("setup-made-daemon", MADE);
    let daemon = HomeLock::take(&home).expect("the lock of the home");
    let error = take(&home, elsewhere()).expect_err("a daemon runs");
    assert!(
        error.to_string().starts_with("a daemon runs in it"),
        "{error}"
    );
    assert_eq!(files_in(&home), sorted(MADE), "nothing is removed");
    daemon.release().expect("the daemon ends");

    let refused = Cell::new(0);
    take_with(&home, elsewhere(), &|_| {
        if home.join("daemon.lock").exists() {
            assert!(matches!(HomeLock::take(&home), Err(NotTaken::Held(_))));
            refused.set(refused.get() + 1);
        }
        Ok(())
    })
    .expect("nothing holds it up");
    assert!(refused.get() > MADE.len() / 2, "{}", refused.get());
    assert!(!home.exists());

    // Where the home had no lock yet, the removal makes one and takes it with the rest.
    let (_test, home) = home_of("setup-made-no-lock", &["hive.db", "letter.txt"]);
    take(&home, elsewhere()).expect("nothing holds it up");
    assert_eq!(files_in(&home), ["letter.txt"]);
}

/// The proofs of a home go last, the database first among them.
#[test]
fn the_database_the_lock_the_ids_and_the_record_go_last_and_in_this_order() {
    let (_test, home) = home_of("setup-made-order", MADE);
    let root = fs::canonicalize(&home).expect("it resolves");
    let asked = RefCell::new(Vec::new());
    take_with(&home, elsewhere(), &|path| {
        asked
            .borrow_mut()
            .push(path.strip_prefix(&root).expect("in the home").to_owned());
        Ok(())
    })
    .expect("nothing holds it up");
    let asked = below(&asked.into_inner());
    let place = |name: &str| asked.iter().position(|path| path == name).expect("it went");
    let database = place("hive.db");
    assert_eq!(
        asked[database..database + 3],
        ["hive.db", "daemon.lock", "ids.json"]
    );
    assert_eq!(
        asked[asked.len() - 3..],
        ["setup/install.json", "setup", ""]
    );
    for after in &asked[database + 3..asked.len() - 1] {
        assert!(after.starts_with("setup"), "{after}");
    }
}

/// What comes into a folder between the look at it and its removal stays, and is said.
#[test]
fn a_file_that_comes_meanwhile_is_not_taken_with_its_folder() {
    let (_test, home) = home_of("setup-made-late", MADE);
    let error = take_with(&home, elsewhere(), &|path| {
        if path.ends_with("logs") {
            fill(&home, &["logs/letter.txt"]);
        }
        Ok(())
    })
    .expect_err("the folder is not empty");
    assert!(error.to_string().contains("logs"), "{error}");
    assert!(home.join("logs/letter.txt").is_file());
    let taken = take(&home, elsewhere()).expect("the next run");
    assert_eq!(files_in(&home), ["logs/letter.txt"]);
    assert_eq!(
        below(&taken.stays),
        [Path::new("logs")
            .join("letter.txt")
            .to_string_lossy()
            .replace('\\', "/")]
    );

    // Into the home itself, once: a file of Hive's goes, and one of the person's stays.
    for (comes, stays) in [
        ("spool/claude-code/open.log", vec![]),
        ("letter.txt", vec!["letter.txt"]),
    ] {
        let (_test, home) = home_of("setup-made-late-top", &["hive.db"]);
        let root = fs::canonicalize(&home).expect("it resolves");
        let came = Cell::new(false);
        let taken = take_with(&home, elsewhere(), &|path| {
            if path == root && !came.replace(true) {
                fill(&home, &[comes]);
            }
            Ok(())
        })
        .expect("the second look takes it");
        assert_eq!(below(&taken.stays), stays);
        assert_eq!(home.exists(), !stays.is_empty());
    }
}

/// Where something did not go, the next undo knows the home, whichever proof it has.
#[test]
fn a_home_in_which_something_is_held_is_known_by_the_next_undo() {
    let held = |home: &Path, name: &str| {
        take_with(home, elsewhere(), &|path| {
            if path.ends_with(name) {
                return Err(io::Error::other("another program holds it"));
            }
            Ok(())
        })
        .expect_err("a file is held")
        .to_string()
    };
    let profile = "setup/claude/0123456789abcdef/before.json";
    for (made, name, left) in [
        (
            &["hive.db", "logs/daemon.log"][..],
            "daemon.log",
            &["hive.db", "logs/daemon.log"][..],
        ),
        (
            &["hive.db", "ids.json", "open.html"],
            "open.html",
            &["ids.json", "open.html"],
        ),
        (
            &["hive.db", profile, "setup/install.json"],
            "before.json",
            &[profile, "setup/install.json"],
        ),
        // Beside the record, where all before it went.
        (
            &["hive.db", "setup/install.json", "setup/install.json.new"],
            "install.json.new",
            &["setup/install.json", "setup/install.json.new"],
        ),
    ] {
        let (_test, home) = home_of("setup-made-known", made);
        let said = held(&home, name);
        assert!(said.contains("the next undo goes on with them"), "{said}");
        assert_eq!(files_in(&home), left);
        assert!(record::file(&home).is_file() || holds_hive(&home));
        take(&home, elsewhere()).expect("the next run");
        assert!(!home.exists());
    }

    // In another case, the record is the record where the system says so.
    let (_test, home) = home_of(
        "setup-made-known-case",
        &["Setup/install.json", "open.html"],
    );
    held(&home, "open.html");
    assert_eq!(files_in(&home), ["Setup/install.json", "open.html"]);
}

/// An empty home that is the folder of another program does not go on Windows, and the words say
/// that all in it did.
#[test]
fn a_folder_that_does_not_go_itself_is_said_and_is_taken_by_the_next_undo() {
    let (_test, home) = home_of("setup-made-folder-held", MADE);
    let root = fs::canonicalize(&home).expect("it resolves");
    let error = take_with(&home, elsewhere(), &|path| {
        if path == root {
            return Err(io::Error::other("another program is in it"));
        }
        Ok(())
    })
    .expect_err("the folder is held");
    let said = error.to_string();
    assert!(
        said.starts_with("what Hive made in it is removed")
            && said.ends_with("another program is in it"),
        "{said}"
    );
    assert_eq!(files_in(&home), Vec::<String>::new());
    assert!(holds_hive(&home));
    take(&home, elsewhere()).expect("the next run");
    assert!(!home.exists());
}

/// What Hive writes is known where nothing proves the home, whole, empty, and cut by a kill at any of
/// its bytes, and also beside its place: setup goes on in such a folder, and undo takes it away.
#[test]
fn what_hive_writes_is_known_by_its_bytes_wherever_a_kill_cut_it() {
    let mut names = 0;
    for path in MADE {
        let Some(bytes) = real(path) else {
            assert!(told_at(path).is_none(), "the test holds no text of {path}");
            continue;
        };
        let told = told_at(path).unwrap_or_else(|| panic!("nothing tells {path} by its bytes"));
        names += 1;
        // A body is moved into its place whole, and its name is that of the whole.
        let from = if path.starts_with("blobs/") {
            bytes.len()
        } else {
            1
        };
        for cut in from..=bytes.len() {
            assert!(told(Path::new(path), &bytes[..cut]), "{path}, cut at {cut}");
        }
        for bytes in [&bytes[..], &bytes[..bytes.len() / 2], &[]] {
            if from > 1 && !bytes.is_empty() && bytes.len() < from {
                continue;
            }
            let (_test, home) = home_of("setup-made-told", &["letter.txt", path]);
            fs::write(home.join(path), bytes).expect("it is written");
            assert_eq!(
                unproven(&home),
                Unproven {
                    strangers: Vec::new(),
                    left: vec![Path::new(path).components().collect()],
                }
            );
            assert!(holds_hive(&home), "{path}");
            let taken = take(&home, elsewhere()).expect("nothing holds it up");
            assert_eq!(below(&taken.stays), ["letter.txt"]);
            assert_eq!(files_in(&home), ["letter.txt"]);
        }
    }
    assert!(names > 30, "{names}");
}

/// A text of a person under any of these names is no file of Hive's, nor is what holds one of them
/// beside what Hive left: setup refuses the folder, and undo takes nothing from it.
#[test]
fn a_text_of_a_person_under_a_name_of_hives_is_a_stranger() {
    let (_test, home) = home_of("setup-made-told-not", &["spool/claude-code/open.log"]);
    assert!(holds_hive(&home));
    for path in MADE.iter().filter(|path| told_at(path).is_some()) {
        let told = told_at(path).expect("it is told");
        for theirs in [
            "Dear reader",
            "Dear reader\nof this",
            "2030-01-01 a day\n",
            "{\"a\":1}",
            "{\"a\":",
            "{\"lost\":1}",
            "{\"lost\":1,\"since\":\"2030-01-01T00:00:00.000Z\"}",
            "[1, 2]",
            "\u{fc}ber",
        ] {
            assert!(
                !told(Path::new(path), theirs.as_bytes()),
                "{path}: {theirs}"
            );
        }
        assert!(!told(Path::new(path), b"\xff\xfe\x00"), "{path}");
    }
    letters(&home, &["import/claude-code"]);
    let found = unproven(&home);
    assert_eq!(below(&found.strangers), ["import/claude-code"]);
    assert_eq!(below(&found.left), ["spool/claude-code/open.log"]);
    assert!(!holds_hive(&home));
}

/// A file of the spool that a power cut left as zeros holds nothing to lose, in the spool alone: setup goes on in such a folder,
/// and undo takes it away. One that holds a byte of anything else is a person's, also where that stands far behind the zeros.
#[test]
fn a_file_of_the_spool_that_holds_zeros_alone_is_nothing_to_lose() {
    use std::io::{Seek as _, SeekFrom, Write as _};

    let mut names = 0;
    for path in MADE.iter().filter(|path| told_at(path).is_some()) {
        let told = told_at(path).expect("it is told");
        let is_of_the_spool = path.starts_with("spool/");
        for length in [1, 8, 4096] {
            let bytes = vec![0; length];
            let is_hives = told(Path::new(path), &bytes);
            assert_eq!(is_hives, is_of_the_spool, "{path}, {length} zeros");
        }
        assert!(
            !told(Path::new(path), b"\0\0\0\0\0\0\0\0Dear reader"),
            "{path}"
        );
        let (_test, home) = home_of("setup-made-zeros", &[path]);
        fs::write(home.join(path), [0; 4096]).expect("it is written");
        assert_eq!(holds_hive(&home), is_of_the_spool, "{path}");
        if !is_of_the_spool {
            assert_eq!(below(&strangers(&home)), [*path]);
            continue;
        }
        names += 1;
        assert_eq!(strangers(&home), Vec::<PathBuf>::new(), "{path}");
        let taken = take(&home, elsewhere()).expect("nothing holds it up");
        assert_eq!(taken, Taken::default(), "{path}");
        assert!(!home.exists(), "{path}");
    }
    assert!(names > 10, "{names}");

    // The zeros reach past what is read of a file.
    let path = "spool/claude-code/open.log";
    let (_test, home) = home_of("setup-made-zeros-far", &[path]);
    let mut file = fs::File::create(home.join(path)).expect("a file");
    file.seek(SeekFrom::Start(16 * 1024 * 1024))
        .expect("a place in it");
    file.write_all(b"Dear reader").expect("it is written");
    drop(file);
    assert_eq!(below(&strangers(&home)), [path]);
    assert!(!holds_hive(&home));
}

/// A link under a name of Hive's is a person's, whatever it leads to.
#[test]
fn a_link_is_told_by_no_bytes() {
    let (test, home) = home_of("setup-made-told-link", &["logs/daemon.log"]);
    let logs = test.folder().join("logs");
    fs::rename(home.join("logs"), &logs).expect("the folder is moved");
    link_to_folder(&logs, &home.join("logs"));
    assert_eq!(below(&strangers(&home)), ["logs"]);
    assert!(!holds_hive(&home));

    // Also in the place of a folder of any name.
    let (test, home) = home_of("setup-made-any-link", &[]);
    let theirs = test.folder().join("theirs");
    fill(&theirs, &["letter.txt"]);
    fs::create_dir_all(home.join("vault/files")).expect("a folder of Hive's");
    assert!(holds_hive(&home));
    link_to_folder(&theirs, &home.join("vault/files/client"));
    assert_eq!(below(&strangers(&home)), ["vault/files/client"]);
    assert!(!holds_hive(&home));
}

/// A folder of the list that does not read may hold anything, so it makes no home of Hive.
#[cfg(unix)]
#[test]
fn a_folder_that_does_not_read_makes_no_home() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_test, home) = home_of("setup-made-unread", &["logs/daemon.log"]);
    let may = |mode| {
        fs::set_permissions(home.join("logs"), fs::Permissions::from_mode(mode))
            .expect("the rights are set");
    };
    assert!(holds_hive(&home));
    may(0o000);
    // The rights hold back no root.
    let reads = fs::read_dir(home.join("logs")).is_ok();
    let holds = holds_hive(&home);
    may(0o755);
    assert_eq!(holds, reads);
}

/// A line with the signs of a stamp that is none is a person's.
#[test]
fn a_stamp_that_does_not_read_is_none() {
    let stamp = "1893456000000.0123456789abcdef0123456789abcdef";
    assert!(Stamp::parse(stamp).is_ok());
    assert!(told::stamps(format!("{stamp}\n{stamp} 12\n").as_bytes()));
    for theirs in ["abc\n", "abc 12\n", "1893456000000\n", "abc 12"] {
        assert!(!told::stamps(theirs.as_bytes()), "{theirs:?}");
    }
}

/// The hash of a reading has 64 digits at the most.
#[test]
fn a_text_that_is_longer_than_a_hash_is_none() {
    assert!(told::hash("a".repeat(64).as_bytes()));
    assert!(!told::hash("a".repeat(65).as_bytes()));
}

/// The rule over all of it: wherever a removal ends, before any one of its entries, the next setup is
/// not refused in what is left, and the next undo knows it and takes the rest. The state at each
/// end is that on the disk as the removal comes to the entry.
#[test]
fn wherever_a_removal_ends_the_next_setup_and_the_next_undo_go_through() {
    let without = |names: &[&str]| -> Vec<&str> {
        let named = |path: &&str| names.iter().any(|name| path.starts_with(name));
        MADE.iter().copied().filter(|path| !named(path)).collect()
    };
    let told: Vec<&str> = MADE
        .iter()
        .copied()
        .filter(|path| told_at(path).is_some())
        .collect();
    let alone = without(&["setup/install.json", "ids.json"]);
    for (word, made, by_journal) in [
        ("all", MADE.to_vec(), false),
        ("all-by-journal", MADE.to_vec(), true),
        ("no-record", without(&["setup/install.json"]), false),
        ("database-alone", alone.clone(), false),
        ("journal-alone", alone, true),
        ("told", told, false),
    ] {
        for theirs in [&[][..], THEIRS] {
            let (_test, home) = home_of(&format!("setup-made-ends-{word}"), &made);
            letters(&home, theirs);
            if by_journal {
                never_closed(&home);
            }
            let stays = look(&home, elsewhere()).stays;
            let ends = Cell::new(0);
            take_with(&home, elsewhere(), &|path| {
                ends.set(ends.get() + 1);
                let at = format!("{word}, ended before {}", path.display());
                assert_eq!(unproven(&home).strangers, Vec::<PathBuf>::new(), "{at}");
                if record::file(&home).is_file() || holds_hive(&home) {
                    assert_eq!(look(&home, elsewhere()).stays, stays, "{at}");
                } else {
                    let mut left = files_in(&home);
                    left.retain(|path| path != "daemon.lock");
                    assert_eq!(left, sorted(theirs), "{at}");
                }
                Ok(())
            })
            .expect("nothing holds it up");
            assert!(ends.get() >= made.len(), "{word}: {} ends", ends.get());
            if theirs.is_empty() {
                assert!(!home.exists(), "{word}");
            } else {
                assert_eq!(files_in(&home), sorted(theirs), "{word}");
            }
        }
    }
}

/// A database that is held is still Hive's for the next undo, also where its journal alone says so,
/// and the ids and the record stay with it.
#[test]
fn a_database_that_does_not_go_keeps_what_says_whose_it_is() {
    for made in [
        &["ids.json", "logs/daemon.log", "setup/install.json"][..],
        &[],
    ] {
        let (_test, home) = home_of("setup-made-held-database", made);
        never_closed(&home);
        let error = take_with(&home, elsewhere(), &|path| {
            if path.ends_with("hive.db") {
                return Err(io::Error::other("another program holds it"));
            }
            Ok(())
        })
        .expect_err("the database is held");
        assert!(error.to_string().contains("hive.db"), "{error}");
        let left = files_in(&home);
        for name in ["hive.db", "hive.db-wal"] {
            assert!(left.iter().any(|path| path == name), "{left:?}");
        }
        assert_eq!(left.len(), made.len() + 2 - usize::from(!made.is_empty()));
        assert!(holds_hive(&home));
        take(&home, elsewhere()).expect("the next run");
        assert!(!home.exists());
    }
}

/// The lock is let go before the folder goes, since some disks keep a removed file until it is closed.
/// Linux alone names the open files of a process that are removed.
#[cfg(target_os = "linux")]
#[test]
fn the_lock_is_let_go_before_the_empty_folder_goes() {
    let (_test, home) = home_of("setup-made-lock-last", &["hive.db", "ids.json"]);
    let root = fs::canonicalize(&home).expect("it resolves");
    let open = || {
        fs::read_dir("/proc/self/fd")
            .expect("the open files")
            .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
            .filter(|file| file.starts_with(&root))
            .count()
    };
    let seen = RefCell::new(Vec::new());
    take_with(&home, elsewhere(), &|path| {
        if path == root || path.ends_with("ids.json") {
            seen.borrow_mut().push(open());
        }
        Ok(())
    })
    .expect("nothing holds it up");
    assert_eq!(
        seen.into_inner(),
        [1, 0],
        "held to the last file, and no longer"
    );
}

/// A file that a person puts under a name of Hive's into a folder without a proof stays, with all else
/// in the folder: after undo looked at it, and after a first try took what proved the home.
#[test]
fn a_file_that_a_person_puts_there_after_the_look_is_not_taken() {
    let (_test, home) = home_of("setup-made-came", &["spool/claude-code/open.log"]);
    assert!(holds_hive(&home), "the plan takes the folder");
    letters(&home, &["open.html"]);
    let error = take(&home, elsewhere()).expect_err("it is a stranger's");
    assert!(
        error
            .to_string()
            .contains("so no more of it is removed: open.html"),
        "{error}"
    );
    assert_eq!(
        files_in(&home),
        ["open.html", "spool/claude-code/open.log"],
        "and no lock of this run"
    );
    // A lock that stood there before stays.
    fill(&home, &["daemon.lock"]);
    take(&home, elsewhere()).expect_err("it is a stranger's");
    assert!(home.join("daemon.lock").is_file());

    let (_test, home) = home_of("setup-made-came-late", &["hive.db", "ids.json"]);
    let root = fs::canonicalize(&home).expect("it resolves");
    let error = take_with(&home, elsewhere(), &|path| {
        if path == root {
            letters(&home, &["tui.json"]);
        }
        Ok(())
    })
    .expect_err("it is a stranger's");
    assert!(error.to_string().contains("tui.json"), "{error}");
    let read = fs::read_to_string(home.join("tui.json")).expect("it stays");
    assert_eq!(read, "tui.json");
    assert_eq!(files_in(&home), ["tui.json"], "and no lock of this run");
}

/// The empty folder of a home in which a disk is mounted stays, and that is no failure. The error is
/// that of the system, which a test cannot have without a disk of its own.
#[cfg(unix)]
#[test]
fn the_place_of_a_mounted_disk_stays_and_is_no_failure() {
    let (_test, home) = home_of("setup-made-mounted", MADE);
    let root = fs::canonicalize(&home).expect("it resolves");
    let taken = take_with(&home, elsewhere(), &|path| {
        if path == root {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        Ok(())
    })
    .expect("all in it went");
    assert_eq!(files_in(&home), Vec::<String>::new());
    let said = taken.said(&home, true);
    assert!(
        said.contains("is removed") && said.contains("a disk is mounted there"),
        "{said}"
    );
    assert!(
        holds_hive(&home),
        "the next undo finds nothing to lose there"
    );
}

/// Whoever removes the folder of a home by hand loses nothing but what Hive made only where nothing
/// else lies in it, no link leads out of it, it is no link itself, and all of it could be read. The
/// program in it is another step's.
#[test]
fn a_home_is_hives_alone_only_where_nothing_else_is_in_it() {
    let paths = ["hive.db", "ids.json", "logs/daemon.log"];
    let (test, home) = home_of("setup-made-holds", &paths);
    let program = home.join("bin").join("hive");
    fs::create_dir_all(home.join("bin")).expect("a folder");
    fs::write(&program, "a program").expect("a program");
    assert_eq!(holds(&home, &program), Holds::Hives);
    assert_eq!(holds(&home, elsewhere()), Holds::More, "it is nobody's");

    let link = test.folder().join("link");
    link_to_folder(&home, &link);
    assert_eq!(holds(&link, &link.join("bin").join("hive")), Holds::More);

    let logs = test.folder().join("another-disk");
    fs::rename(home.join("logs"), &logs).expect("the folder is moved");
    link_to_folder(&logs, &home.join("logs"));
    assert_eq!(holds(&home, &program), Holds::More, "a link in it");
}

/// A home of which a part does not read is not said to be Hive's alone.
#[cfg(unix)]
#[test]
fn a_home_that_does_not_read_is_not_known_to_be_hives() {
    use std::os::unix::fs::PermissionsExt as _;
    let (_test, home) = home_of("setup-made-holds-unread", &["hive.db", "logs/daemon.log"]);
    let may = |mode| {
        fs::set_permissions(home.join("logs"), fs::Permissions::from_mode(mode))
            .expect("the rights are set");
    };
    may(0o000);
    // The rights hold back no root.
    let reads = fs::read_dir(home.join("logs")).is_ok();
    let holds = holds(&home, elsewhere());
    may(0o755);
    assert_eq!(holds == Holds::Hives, reads);
    assert_eq!(holds == Holds::Unread, !reads);
}

/// Files under names of Hive's in a folder that no database, no ids and no bytes prove to be a home are
/// not said to be Hive's. In a home that is one they are.
#[test]
fn files_under_names_of_hives_are_hives_alone_only_in_a_proven_home() {
    let (_test, home) = home_of("setup-made-strangers", &[]);
    let file = home.join("vault").join("files").join("bank.age");
    fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
    fs::write(file, "mine").expect("a file of the person");
    assert_eq!(holds(&home, elsewhere()), Holds::More);
    assert!(!shows_hive(&home));
    ids::write_ids(&home, &the_ids()).expect("the ids");
    assert_eq!(holds(&home, elsewhere()), Holds::Hives);
    assert!(shows_hive(&home));
}

/// An empty folder shows nothing of Hive, and a home that a daemon began does.
#[test]
fn an_empty_folder_shows_no_hive() {
    let (_test, home) = home_of("setup-made-shows", &[]);
    assert!(!shows_hive(&home));
    fill(&home, &["setup/install.json"]);
    assert!(shows_hive(&home), "by the bytes of the record");
}

/// Once undo took what setup keeps, a rest of the writing of its record shows no home of Hive beside a
/// file of the person. The installed program in the home, as under a prefix, is no such file.
#[test]
fn what_setup_keeps_shows_no_home_once_undo_took_it() {
    let (_test, home) = home_of("setup-made-after", &["setup/install.json.new"]);
    assert!(holds_hive_without_setup(&home, elsewhere()));
    let program = home.join("bin").join("hive");
    fs::create_dir_all(program.parent().expect("a folder")).expect("a folder");
    fs::write(&program, "a program").expect("a program");
    assert!(holds_hive_without_setup(&home, &program));
    assert!(!holds_hive_without_setup(&home, elsewhere()), "a stranger");
    fs::remove_dir_all(home.join("bin")).expect("it goes");
    fs::write(home.join("notes.txt"), "mine").expect("a file of the person");
    assert!(holds_hive(&home), "the rest of the record still stands");
    assert!(!holds_hive_without_setup(&home, elsewhere()));
}
