//! The conversation of a session over the socket of a daemon: read as pages, followed as it grows,
//! and gone on with after a restart.
//!
//! Each test serves a daemon in its own process on a home of its own (`kit.rs`). The transcript is
//! invented and lies in a folder that the importer of that daemon has on its list, so the way from
//! a session to its file is the real one. The importer ticks and the tail looks on the timer of the
//! daemon's sources, and a test waits for what it looks for within a bound that only a failure
//! reaches. What the reader does with a file that changes while it is read stands in the tests
//! beside its code (`src/transcript/tests.rs`), over files in memory, where no test waits.

mod kit;
mod load;

use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive::daemon::launched::conversation::PROFILE;
use hive::daemon::launched::part::SESSIONS;
use hive::daemon::logs::{LOG_FILE, LOGS};
use hive::daemon::sources::pause;
use hive::import::folders;
use hive_api::contract::transcripts::{
    SaidBy, SessionTitle, TitlePage, TitledBy, TranscriptItem, UnreadWhy, VIEWERS_MOST,
};
use hive_claude::adapter::HARNESS;
use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::session::{Launched, Prompted};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{ExternalId, RANDOM_BYTES, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::Writer as _;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_testkit::runner::process::Deadline;
use serde_json::{Value, json};

use kit::{
    SESSION, Serving, Transcripts, WAIT, append, home, line, of_the_worker, starts_the_worker,
    words,
};

/// The first lines of the invented session: a question and its answer.
fn began() -> String {
    line(1, "user", "count the apples") + &line(2, "assistant", "there are seven")
}

/// A person who opens a running session reads what was said, and then each line that the harness
/// writes, once and in its order, and a page read after it holds the same.
#[test]
fn a_session_is_read_and_then_followed_line_by_line() {
    let transcripts = Transcripts::of("read-projects", &began());
    let home = home("read", &transcripts);
    let daemon = Serving::start(home.folder(), 1);
    let session = daemon.session();
    let page = daemon.read(&session);
    assert_eq!(words(&page.items), ["count the apples", "there are seven"]);
    assert_eq!(page.older, None, "the page holds the first line");
    let newer = page.newer.expect("the end of the page");

    let target = format!("/v1/transcripts/{session}/live");
    let (status, mut live) = daemon.live(&target, Some(newer.as_str()));
    assert_eq!(status, 200);
    live.one("transcript_caught_up");
    transcripts.append(&line(3, "user", "and the pears"));
    assert_eq!(live.until("and the pears").0, ["and the pears"]);
    // Half a line is no line, until its end is written.
    let whole = line(4, "assistant", "there are nine");
    let (half, rest) = whole.split_at(40);
    transcripts.append(half);
    daemon.soon("the half is seen", || {
        let page = daemon.page(&format!("/v1/transcripts/{session}"));
        (page.unfinished.get() > 0).then_some(())
    });
    transcripts.append(rest);
    assert_eq!(live.until("there are nine").0, ["there are nine"]);

    let page = daemon.read(&session);
    assert_eq!(
        words(&page.items),
        [
            "count the apples",
            "there are seven",
            "and the pears",
            "there are nine"
        ]
    );
    daemon.stop();
    assert!(live.next().is_none(), "the stream ends whole at the stop");
}

/// A viewer whose daemon restarts connects again with the cursor of its last frame: what was
/// written meanwhile comes once, and nothing that it has comes again.
#[test]
fn a_viewer_goes_on_after_a_restart_of_the_daemon() {
    let transcripts = Transcripts::of("restart-projects", &began());
    let home = home("restart", &transcripts);
    let daemon = Serving::start(home.folder(), 2);
    let session = daemon.session();
    daemon.read(&session);
    let target = format!("/v1/transcripts/{session}/live");
    let (_, mut live) = daemon.live(&target, None);
    live.one("transcript_caught_up");
    transcripts.append(&line(3, "user", "before the restart"));
    let (_, cursor) = live.until("before the restart");
    daemon.stop();
    transcripts.append(&line(4, "assistant", "while it was down"));

    let daemon = Serving::start(home.folder(), 3);
    daemon.read(&session);
    let (_, mut again) = daemon.live(&target, Some(&cursor));
    assert_eq!(again.until("while it was down").0, ["while it was down"]);
    again.one("transcript_caught_up");
    transcripts.append(&line(5, "user", "after it"));
    assert_eq!(again.until("after it").0, ["after it"]);
    drop(again);
    daemon.stop();
}

/// As many viewers as the daemon takes see each line once, the next is told that the daemon is
/// busy, and the place of one that goes is free again.
#[test]
fn every_viewer_sees_each_line_once_and_one_that_goes_leaves_its_place() {
    let transcripts = Transcripts::of("viewers-projects", &began());
    let home = home("viewers", &transcripts);
    let daemon = Serving::start(home.folder(), 4);
    let session = daemon.session();
    daemon.read(&session);
    let target = format!("/v1/transcripts/{session}/live");
    let mut viewers: Vec<_> = (0..VIEWERS_MOST)
        .map(|_| {
            let (status, mut live) = daemon.live(&target, None);
            assert_eq!(status, 200);
            live.one("transcript_caught_up");
            live
        })
        .collect();
    let (status, body) = daemon.get(&target);
    assert_eq!((status, body["error"].as_str()), (503, Some("busy")));
    let (status, _) = daemon.live("/v1/events/live", None);
    assert_eq!(status, 200, "the viewers take no place of the events");

    transcripts.append(&line(3, "user", "to all of them"));
    for live in &mut viewers {
        assert_eq!(live.until("to all of them").0, ["to all of them"]);
    }
    viewers.pop();
    transcripts.append(&line(4, "user", "to those who stay"));
    for live in &mut viewers {
        assert_eq!(live.until("to those who stay").0, ["to those who stay"]);
    }
    let (_, mut live) = daemon.soon("the place is free again", || {
        let (status, live) = daemon.live(&target, None);
        (status == 200).then_some((status, live))
    });
    live.one("transcript_caught_up");
    drop((live, viewers));
    daemon.stop();
}

/// A file that the harness wrote anew is another conversation under the same name: its viewer is
/// told that what it holds does not stand, and an old cursor of a page is refused.
#[test]
fn a_transcript_that_is_cut_resets_its_viewer_and_ends_its_cursors() {
    let transcripts = Transcripts::of("cut-projects", &began());
    let home = home("cut", &transcripts);
    let daemon = Serving::start(home.folder(), 5);
    let session = daemon.session();
    daemon.read(&session);
    let newest = daemon.page(&format!("/v1/transcripts/{session}?limit=1"));
    let older = newest.older.expect("there is an older line");
    let target = format!("/v1/transcripts/{session}/live");
    let (_, mut live) = daemon.live(&target, None);
    live.one("transcript_caught_up");

    let shorter = line(9, "user", "from the start");
    fs::write(transcripts.path(), &shorter).expect("the file is written anew");
    let reset = live.one("transcript_reset");
    assert!(
        ["cut", "replaced"].contains(&reset.data["reason"].as_str().unwrap_or_default()),
        "{reset:?}"
    );
    transcripts.append(&line(10, "assistant", "as you wish"));
    assert_eq!(live.until("as you wish").0, ["as you wish"]);
    let (status, body) = daemon.get(&format!(
        "/v1/transcripts/{session}?before={}",
        older.as_str()
    ));
    assert_eq!(
        (status, body["error"].as_str()),
        (410, Some("cursor_unknown"))
    );
    drop(live);
    daemon.stop();
}

/// The transcript of an in-session worker is read by the worker's id under its session, and that
/// of the session holds none of it. An agent that is no worker of the session is not found.
#[test]
fn the_transcript_of_a_worker_is_read_by_its_id() {
    let transcripts = Transcripts::of("worker-projects", &(began() + &starts_the_worker(6)));
    fs::create_dir_all(transcripts.worker().parent().expect("a folder"))
        .expect("the folder of the workers");
    append(
        &transcripts.worker(),
        &(of_the_worker(&line(3, "user", "look into the barn"))
            + &of_the_worker(&line(4, "assistant", "the barn is empty"))),
    );
    let home = home("worker", &transcripts);
    let daemon = Serving::start(home.folder(), 6);
    let session = daemon.session();
    let worker = daemon.worker();
    let page = daemon.read(&format!("{session}?agent={worker}"));
    assert_eq!(
        words(&page.items),
        ["look into the barn", "the barn is empty"]
    );
    let page = daemon.read(&session);
    assert_eq!(words(&page.items), ["count the apples", "there are seven"]);

    let (_, mut live) = daemon.live(
        &format!("/v1/transcripts/{session}/live?agent={worker}"),
        None,
    );
    live.one("transcript_caught_up");
    append(
        &transcripts.worker(),
        &of_the_worker(&line(5, "assistant", "but the shed is full")),
    );
    assert_eq!(live.until("but the shed is full").0.len(), 1);
    drop(live);

    let unknown = "01900000-0000-7000-8000-000000000001";
    for target in [
        format!("/v1/transcripts/{unknown}"),
        format!("/v1/transcripts/{session}?agent={unknown}"),
        format!("/v1/transcripts/{session}/live?agent={unknown}"),
    ] {
        let (status, body) = daemon.get(&target);
        assert_eq!(
            (status, body["error"].as_str()),
            (404, Some("not_found")),
            "{target}"
        );
    }
    daemon.stop();
}

/// A worker that has no transcript is told so, and is never given that of its session.
#[test]
fn a_worker_with_no_transcript_is_not_given_that_of_its_session() {
    let transcripts = Transcripts::of("no-worker-projects", &(began() + &starts_the_worker(3)));
    let home = home("no-worker", &transcripts);
    let daemon = Serving::start(home.folder(), 11);
    let session = daemon.session();
    daemon.read(&session);
    let worker = daemon.worker();
    let page = daemon.page(&format!("/v1/transcripts/{session}?agent={worker}"));
    assert_eq!(
        page.unread.map(|unread| unread.why),
        Some(UnreadWhy::NoneListed)
    );
    assert!(page.items.is_empty() && page.newer.is_none());
    let target = format!("/v1/transcripts/{session}/live?agent={worker}");
    let (_, mut live) = daemon.live(&target, None);
    let unread = live.one("transcript_unread");
    assert_eq!(unread.data["why"], "none_listed", "{unread:?}");
    drop(live);
    daemon.stop();
}

/// Another program puts a file over the transcript while somebody views it, which Windows refuses
/// while the daemon has it open: it does so for the time of a look alone.
#[test]
fn a_file_is_put_over_the_transcript_while_somebody_views_it() {
    let transcripts = Transcripts::of("over-projects", &began());
    let home = home("over", &transcripts);
    let daemon = Serving::start(home.folder(), 12);
    let session = daemon.session();
    daemon.read(&session);
    let target = format!("/v1/transcripts/{session}/live");
    let (_, mut live) = daemon.live(&target, None);
    live.one("transcript_caught_up");
    let aside = transcripts.path().with_extension("aside");
    fs::write(&aside, began() + &line(3, "user", "put over it")).expect("the lines are written");
    daemon.soon("the file is put over the transcript", || {
        fs::rename(&aside, transcripts.path()).ok()
    });
    let page = daemon.soon("the importer takes it in", || {
        let page = daemon.page(&format!("/v1/transcripts/{session}"));
        (page.items.len() == 3).then_some(page)
    });
    assert_eq!(words(&page.items)[2], "put over it");
    let mut came = live.next().expect("the stream goes on");
    if came.event == "transcript_unread" {
        assert_eq!(came.data["why"], "not_looked", "{came:?}");
        came = live.next().expect("the stream goes on");
    }
    assert_eq!(came.event, "transcript_appended", "{came:?}");
    drop(live);
    daemon.stop();
}

/// A session whose transcript is gone says so on the page and on the stream, and its viewer is
/// told what came once the file is there again.
#[test]
fn a_session_whose_transcript_is_gone_says_so() {
    let transcripts = Transcripts::of("gone-projects", &began());
    let home = home("gone", &transcripts);
    let daemon = Serving::start(home.folder(), 7);
    let session = daemon.session();
    daemon.read(&session);
    let target = format!("/v1/transcripts/{session}/live");
    let (_, mut live) = daemon.live(&target, None);
    live.one("transcript_caught_up");
    fs::remove_file(transcripts.path()).expect("the transcript is removed");
    let unread = live.one("transcript_unread");
    assert_eq!(unread.data["why"], "gone", "{unread:?}");
    let page = daemon.page(&format!("/v1/transcripts/{session}"));
    assert_eq!(page.unread.map(|unread| unread.why), Some(UnreadWhy::Gone));
    assert!(page.items.is_empty() && page.newer.is_none());
    // The same lines are there again, with one more: the stream goes on where it stood. To the system
    // it is another file, which is said where a look finds it before the importer took it in.
    let aside = transcripts.path().with_extension("aside");
    fs::write(&aside, began() + &line(3, "user", "it is back")).expect("the lines are written");
    fs::rename(&aside, transcripts.path()).expect("the file is back");
    let page = daemon.read(&session);
    assert_eq!(
        words(&page.items).last().map(String::as_str),
        Some("it is back")
    );
    let mut back = live.next().expect("the stream goes on");
    if back.event == "transcript_unread" {
        assert_eq!(back.data["why"], "not_looked", "{back:?}");
        back = live.next().expect("the stream goes on");
    }
    assert_eq!(back.event, "transcript_appended", "{back:?}");
    assert_eq!(back.data["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        back.data["items"][0]["content"]["text"]["text"],
        "it is back"
    );
    live.one("transcript_caught_up");
    drop(live);
    daemon.stop();
}

/// A line of many megabytes in a file on a disk comes to its viewer as one item, with the start of its
/// text and its true length, and the lines after it come as ever.
#[test]
fn a_line_of_many_megabytes_comes_to_its_viewer() {
    let transcripts = Transcripts::of("large-projects", &began());
    let home = home("large", &transcripts);
    let daemon = Serving::start(home.folder(), 17);
    let session = daemon.session();
    daemon.read(&session);
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    let large = "apple ".repeat(1 << 20);
    transcripts.append(&line(3, "assistant", &large));
    let got = live.one("transcript_appended");
    let text = &got.data["items"][0]["content"]["text"];
    assert_eq!(text["bytes"].as_u64(), Some(large.len() as u64));
    assert_eq!(text["cut"], true, "a text of 6 MiB is shown by its start");
    assert!(
        text["text"]
            .as_str()
            .is_some_and(|text| !text.is_empty() && large.starts_with(text)),
        "the start of the text is given"
    );
    transcripts.append(&line(4, "user", "enough apples"));
    assert_eq!(live.until("enough apples").0, ["enough apples"]);
    drop(live);
    daemon.stop();
}

/// The folder of the transcript gets another name while somebody views it: the viewer is told that
/// there is nothing to read for as long as the importer has not found the file, and goes on where
/// it stood once it has.
#[test]
fn a_transcript_under_another_name_is_followed_where_its_viewer_stood() {
    let transcripts = Transcripts::of("renamed-projects", &began());
    let home = home("renamed", &transcripts);
    let daemon = Serving::start(home.folder(), 14);
    let session = daemon.session();
    daemon.read(&session);
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    let old = transcripts.path();
    let old = old.parent().expect("the folder of the project");
    let new = old.with_file_name("p-orchard");
    // Windows refuses it while the daemon has the file open, which it does for a look alone.
    daemon.soon("the folder gets its new name", || {
        fs::rename(old, &new).ok()
    });
    let moved = new.join(format!("{SESSION}.jsonl"));
    append(&moved, &line(3, "user", "under another name"));
    daemon.soon("the importer finds it", || {
        let page = daemon.page(&format!("/v1/transcripts/{session}"));
        (page.items.len() == 3).then_some(())
    });
    let mut came = live.next().expect("the stream goes on");
    while came.event == "transcript_unread" {
        let why = came.data["why"].as_str().unwrap_or_default();
        assert!(["gone", "not_looked"].contains(&why), "{came:?}");
        came = live.next().expect("the stream goes on");
    }
    assert_eq!(came.event, "transcript_appended", "{came:?}");
    assert_eq!(came.data["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        came.data["items"][0]["content"]["text"]["text"],
        "under another name"
    );
    drop(live);
    daemon.stop();
}

/// Another program holds the transcript and shares nothing, as Windows lets it: its viewer is told
/// so after a second, and is given what came once it is let go. The other systems have no such hold.
#[cfg(windows)]
#[test]
fn a_transcript_that_another_program_holds_is_read_on_once_it_is_let_go() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let transcripts = Transcripts::of("held-projects", &began());
    let home = home("held", &transcripts);
    let daemon = Serving::start(home.folder(), 15);
    let session = daemon.session();
    daemon.read(&session);
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    // It does not open so while the daemon has the file open, which it does for a look alone.
    let mut held = daemon.soon("the other program opens it", || {
        fs::OpenOptions::new()
            .append(true)
            .share_mode(0)
            .open(transcripts.path())
            .ok()
    });
    held.write_all(line(3, "user", "while it was held").as_bytes())
        .expect("the line is written");
    let unread = live.one("transcript_unread");
    assert_eq!(unread.data["why"], "locked", "{unread:?}");
    let page = daemon.page(&format!("/v1/transcripts/{session}"));
    assert_eq!(
        page.unread.map(|unread| unread.why),
        Some(UnreadWhy::Locked)
    );
    drop(held);
    assert_eq!(live.until("while it was held").0, ["while it was held"]);
    drop(live);
    daemon.stop();
}

/// A session that only its hooks tell of, and whose transcript lies in a folder that is not on the
/// list, says so on the page and on the stream, with the command that puts a folder on it. The hook
/// names the file, and nothing of it is read.
#[test]
fn a_session_whose_transcript_lies_in_no_listed_folder_names_the_command() {
    const OTHER: &str = "9b2f4c6d-1a3e-4b5f-8c7d-0e1f2a3b4c5d";
    let transcripts = Transcripts::of("listed-projects", &began());
    let elsewhere = Transcripts::of("unlisted-projects", &began().replace(SESSION, OTHER));
    let file = elsewhere.path().with_file_name(format!("{OTHER}.jsonl"));
    fs::rename(elsewhere.path(), &file).expect("the transcript has the name of its session");
    let home = home("unlisted", &transcripts);
    let daemon = Serving::start(home.folder(), 16);
    daemon.read(&daemon.session());
    let hook = json!({
        "hook_event_name": "SessionStart",
        "session_id": OTHER,
        "transcript_path": file,
        "cwd": "/work/shop",
        "source": "startup",
    });
    daemon.kept().hook(&hook.to_string());
    let session = daemon.soon("the session of the hook is listed", || {
        let (_, page) = daemon.get("/v1/sessions?limit=1000");
        page["items"].as_array()?.iter().find_map(|item| {
            (item["session"]["harness_id"] == OTHER)
                .then(|| item["session"]["id"].as_str().map(str::to_owned))?
        })
    });
    let unread = daemon.soon("the importer looked through its folders", || {
        let page = daemon.page(&format!("/v1/transcripts/{session}"));
        assert!(page.items.is_empty(), "nothing of the file is read");
        page.unread
            .filter(|unread| unread.why == UnreadWhy::NoneListed)
    });
    let command = "hive import transcripts <folder>";
    assert!(unread.says.contains(command), "{}", unread.says);
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    let told = live.one("transcript_unread");
    assert_eq!(told.data["why"], "none_listed", "{told:?}");
    assert_eq!(told.data["says"], unread.says.as_str());
    drop(live);
    daemon.stop();
}

/// No text of a conversation is kept: after it was imported, read, followed and printed by the
/// command, no file of the home of the daemon holds a word of it, its log among them. Two lines that
/// the daemon does not know hold the word too, since the log says of what is not known.
#[test]
fn no_file_of_the_home_holds_a_word_of_a_conversation() {
    const MARK: &str = "zymurgy-of-the-orchard";
    const LAST: &str = "the last line of the test";
    let transcripts = Transcripts::of("kept-projects", &began());
    transcripts.append(&line(3, "user", MARK));
    let mut unknown: Value =
        serde_json::from_str(&line(5, "user", MARK)).expect("a line of a test");
    unknown["type"] = json!("a-new-form");
    transcripts.append(&format!("{unknown}\n{{\"type\":\"user\",\"{MARK}\n"));
    let home = home("kept", &transcripts);
    let (daemon, log) = Serving::logged(home.folder(), 8);
    let session = daemon.session();
    let page = daemon.read(&session);
    assert!(words(&page.items).contains(&MARK.to_owned()));
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    transcripts.append(&line(4, "assistant", MARK));
    live.until(MARK);
    drop(live);
    let printed = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(["transcript", &session])
        .env(HOME_VAR, home.folder())
        .stdin(Stdio::null())
        .output()
        .expect("the program of the test runs");
    assert!(
        String::from_utf8_lossy(&printed.stdout).contains(MARK),
        "the command prints the conversation: {}",
        String::from_utf8_lossy(&printed.stderr)
    );
    daemon.stop();
    // The log is written in its order, so once it holds this line it holds each before it.
    log.say(LAST.to_owned());
    drop(log);
    let bound = Deadline::after(WAIT);
    let kept = home.folder().join(LOGS).join(LOG_FILE);
    while !fs::read_to_string(&kept).is_ok_and(|text| text.contains(LAST)) {
        assert!(!bound.passed(), "the log is written within {WAIT:?}");
        pause(Duration::from_millis(20));
    }
    let mut files = 0;
    each_file(home.folder(), &mut |path| {
        let bytes = fs::read(path).expect("a file of the home reads");
        files += 1;
        assert!(
            !bytes
                .windows(MARK.len())
                .any(|window| window == MARK.as_bytes()),
            "{} holds the text of a conversation",
            path.display()
        );
    });
    assert!(files > 3, "the home of a daemon that ran holds its files");
}

fn each_file(folder: &Path, with: &mut dyn FnMut(&Path)) {
    for entry in fs::read_dir(folder).expect("a folder of the home") {
        let entry = entry.expect("an entry of it");
        let path = entry.path();
        if entry.file_type().expect("its type").is_dir() {
            each_file(&path, with);
        } else {
            with(&path);
        }
    }
}

/// A value that the vault guards leaves the daemon as its handle, on the page and on
/// the stream, also one that was added while somebody views the conversation.
#[test]
fn a_value_of_the_vault_is_masked_on_the_page_and_on_the_stream() {
    const EARLY: &str = "quince-4417-lantern-marrow";
    const LATE: &str = "medlar-9023-thimble-gravel";
    let transcripts = Transcripts::of("masked-projects", &began());
    transcripts.append(&line(3, "user", &format!("open it with {EARLY} please")));
    let home = home("masked", &transcripts);
    fs::write(home.folder().join("vault.toml"), "system = \"none\"\n")
        .expect("vault.toml is written");
    let daemon = Serving::start(home.folder(), 9);
    let session = daemon.session();
    add(home.folder(), "vault:shop/early", EARLY);
    let page = daemon.read(&session);
    assert_eq!(
        words(&page.items).last().map(String::as_str),
        Some("open it with vault:shop/early please")
    );
    let (_, mut live) = daemon.live(&format!("/v1/transcripts/{session}/live"), None);
    live.one("transcript_caught_up");
    add(home.folder(), "vault:shop/late", LATE);
    transcripts.append(&line(4, "assistant", &format!("{EARLY} or {LATE}")));
    let said = "vault:shop/early or vault:shop/late";
    assert_eq!(live.until(said).0, [said]);
    drop(live);
    daemon.stop();
}

/// The conversation of a session that Hive launched is read where the folder of its profile is on no list, with
/// that of its worker and masked as every other. One that was started by hand beside it is not: the daemon knows
/// of none, and gives none of it once a hook names its file.
#[test]
fn a_session_that_hive_launched_is_read_on_a_profile_that_is_on_no_list() {
    const BY_HAND: &str = "9b2f4c6d-1a3e-4b5f-8c7d-0e1f2a3b4c5d";
    const VALUE: &str = "quince-4417-lantern-marrow";
    let transcripts = Transcripts::of("on-no-list-projects", &(began() + &starts_the_worker(6)));
    transcripts.append(&line(8, "user", &format!("open it with {VALUE} please")));
    fs::create_dir_all(transcripts.worker().parent().expect("a folder"))
        .expect("the folder of the workers");
    let said = line(3, "assistant", &format!("{VALUE} opens the barn"));
    append(&transcripts.worker(), &of_the_worker(&said));
    let beside = transcripts
        .path()
        .with_file_name(format!("{BY_HAND}.jsonl"));
    append(&beside, &began().replace(SESSION, BY_HAND));

    let home = home("on-no-list", &transcripts);
    assert!(folders::remove(home.folder(), HARNESS, &transcripts.folder()).expect("the list"));
    fs::write(home.folder().join("vault.toml"), "system = \"none\"\n")
        .expect("vault.toml is written");
    // As the launch leaves it.
    let kept = home.folder().join(SESSIONS).join(SESSION);
    fs::create_dir_all(&kept).expect("the folder of the session");
    let profile = transcripts.folder().parent().map(Path::to_owned);
    fs::write(
        kept.join(PROFILE),
        json!({ "profile": profile }).to_string(),
    )
    .expect("the profile of the session");

    let daemon = Serving::start(home.folder(), 33);
    let session = daemon.session();
    add(home.folder(), "vault:shop/barn", VALUE);
    let page = daemon.read(&session);
    assert_eq!(
        words(&page.items).last().map(String::as_str),
        Some("open it with vault:shop/barn please")
    );
    let worker = daemon.worker();
    let page = daemon.read(&format!("{session}?agent={worker}"));
    assert_eq!(words(&page.items), ["vault:shop/barn opens the barn"]);

    let sessions = || {
        let (_, page) = daemon.get("/v1/sessions?limit=1000");
        page["items"].as_array().cloned().unwrap_or_default()
    };
    assert_eq!(sessions().len(), 1, "of the other one nothing is known");
    let hook = json!({
        "hook_event_name": "SessionStart",
        "session_id": BY_HAND,
        "transcript_path": beside,
        "cwd": "/work/shop",
        "source": "startup",
    });
    daemon.kept().hook(&hook.to_string());
    let other = daemon.soon("the session of the hook is listed", || {
        sessions().iter().find_map(|item| {
            (item["session"]["harness_id"] == BY_HAND)
                .then(|| item["session"]["id"].as_str().map(str::to_owned))?
        })
    });
    // A line that comes later is read by a later tick, which passes over the other one as well.
    transcripts.append(&line(9, "assistant", "it is open"));
    daemon.soon("the next line is read", || {
        let page = daemon.read(&session);
        (words(&page.items).last()? == "it is open").then_some(())
    });
    let page = daemon.page(&format!("/v1/transcripts/{other}"));
    assert!(page.items.is_empty(), "nothing of it is read");
    assert_eq!(
        page.unread.map(|unread| unread.why),
        Some(UnreadWhy::NoneListed)
    );
    daemon.stop();
}

/// The title of a session as the transcript holds it, for the person alone, and none that is made up.
#[test]
fn a_session_is_given_its_title_and_a_later_one_as_the_harness_writes_it() {
    let named = |kind: &str, field: &str, title: &str| {
        let mut line = json!({ "type": kind, "sessionId": SESSION });
        line[field] = json!(title);
        format!("{line}\n")
    };
    let transcripts = Transcripts::of("titled-projects", &began());
    let home = home("titled", &transcripts);
    let daemon = Serving::start(home.folder(), 13);
    let session = daemon.session();
    let stranger = "019af463-8f9b-7fff-8203-040506070809";
    let titles = || {
        let (status, page) = daemon.get(&format!("/v1/titles?session={stranger},{session}"));
        assert_eq!(status, 200, "{page}");
        let page: TitlePage = serde_json::from_value(page).expect("a page of titles");
        let title = |item: &SessionTitle| {
            assert_eq!(item.session.to_string(), session);
            (item.title.text.clone(), item.by)
        };
        page.items.iter().map(title).collect::<Vec<_>>()
    };
    // The session is known, and its transcript holds no title yet.
    daemon.read(&session);
    assert_eq!(titles(), []);
    for (kind, field, title, by) in [
        ("ai-title", "aiTitle", "Count the fruit", TitledBy::Harness),
        ("ai-title", "aiTitle", "Count the pears", TitledBy::Harness),
        ("agent-name", "agentName", "The orchard", TitledBy::Given),
    ] {
        transcripts.append(&named(kind, field, title));
        assert_eq!(titles(), [(title.to_owned(), by)]);
    }
    daemon.stop();
}

/// Adds `value` under `handle` to the vault of `home`, as the person does.
fn add(home: &Path, handle: &str, value: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hive"))
        .args(["secrets", "add", handle, "--everywhere"])
        .env(HOME_VAR, home)
        .env_remove("HIVE_VAULT_GRANT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program of the test runs");
    let mut input = child.stdin.take().expect("its input is a pipe");
    input.write_all(value.as_bytes()).expect("the value");
    drop(input);
    let ran = child.wait_with_output().expect("it ends");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

/// The ids of the prompts of [`a_prompt_that_hive_handed_over_is_shown_as_the_persons`], as Hive gives them.
const BRIEF: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca401";
const IN_A_TURN: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca402";
const OF_AN_AGENT: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca403";
const LATER: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca404";
const LATER_OF_AN_AGENT: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca405";

/// How a line says that it is the first of its file, as each line of a test does.
const FIRST: &str = "\"parentUuid\":null";

/// The line `n` of a prompt that came on the stream under the id `given`, which names nobody.
fn handed(n: u32, given: &str, text: &str) -> String {
    let mut line: Value = serde_json::from_str(&line(n, "user", text)).expect("a line of a test");
    line["uuid"] = json!(given);
    line["promptSource"] = json!("sdk");
    line["turnOrigin"] = json!("sdk");
    format!("{line}\n")
}

/// The lines of one that a running turn took in: the harness's record that it waited, and the prompt.
fn taken_into_a_turn(n: u32, given: &str, text: &str) -> String {
    let mut line: Value = serde_json::from_str(&line(n, "user", "")).expect("a line of a test");
    let fields = line.as_object_mut().expect("an object");
    fields.remove("message");
    let waited = json!({
        "type": "queue-operation",
        "operation": "enqueue",
        "content": text,
        "commandUuid": given,
        "sessionId": SESSION,
        "timestamp": fields["timestamp"],
    });
    fields.insert("type".to_owned(), json!("attachment"));
    let attachment = json!({
        "type": "queued_command",
        "prompt": text,
        "source_uuid": given,
        "commandMode": "prompt",
    });
    fields.insert("attachment".to_owned(), attachment);
    format!("{waited}\n{line}\n")
}

/// Writes into the log of the daemon of `home`, which does not run, that Hive launched `session` of
/// `agent` and handed it `prompts`, each with who asked for it.
fn launched(home: &Path, session: &str, agent: &str, prompts: &[(&str, Actor)]) {
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let node = hive::vault::node(home).expect("the node of the home");
    let session: SessionId = session.parse().expect("the id of a session");
    let launch = Data::from(Launched {
        rotation: None,
        carry: None,
        continues: None,
    });
    let body = format!("sha256:{}", "a".repeat(64));
    let person = Actor::Person {
        person: "01a1b016-1680-7001-8001-000000000000"
            .parse()
            .expect("a person"),
    };
    let says = prompts.iter().map(|(given, actor)| {
        let given = ExternalId::from_reported(given).expect("the id of a prompt");
        let body = body.clone().try_into().expect("a reference");
        (actor.clone(), Data::from(Prompted::new(Some(given), body)))
    });
    let says = std::iter::once((person, launch)).chain(says);
    let texts = says.zip(1_u8..).map(|((actor, data), n)| {
        let event = Event::new(EventFields {
            id: EventId::new(at, [n; RANDOM_BYTES]),
            at,
            node,
            source: Source::Hive,
            run: Some(RunId::derived(session)),
            agent: Some(agent.parse().expect("the id of an agent")),
            session: Some(session),
            turn: None,
            actor: Some(actor),
            data,
        });
        serde_json::to_string(&event.expect("an event")).expect("the text of an event")
    });
    let made = draw(&SimulatedClock::new(at), &SeededEntropy::new(11)).expect("a draw");
    let roots = Roots::of_this_process();
    let mut store = SqliteStore::open(home, made, &roots, hive::cli::db::pause())
        .unwrap_or_else(|why| panic!("the store of the home opens: {why}"))
        .store;
    store.append(texts.collect()).expect("the log takes them");
    store
        .close()
        .unwrap_or_else(|why| panic!("the store closes: {why}"));
}

/// Who said each of `items`.
fn by(items: &[TranscriptItem]) -> Vec<SaidBy> {
    items.iter().map(|item| item.by).collect()
}

/// A prompt that the person gave through Hive names nobody in the transcript. It is theirs by Hive's own
/// record, on the page and on the stream: the brief, one that a running turn took in, and a later one. One
/// that an agent gave, and one that the record does not name, stay of nobody named, and so does each
/// before the record says that Hive launched the session, and each in the transcript of a worker.
#[test]
fn a_prompt_that_hive_handed_over_is_shown_as_the_persons() {
    let said = handed(1, BRIEF, "count the apples")
        + &line(2, "assistant", "I look")
        + &taken_into_a_turn(3, IN_A_TURN, "and the pears")
        + &handed(4, OF_AN_AGENT, "and the plums")
        + &line(5, "user", "and the nuts")
        + &starts_the_worker(6);
    let transcripts = Transcripts::of("handed-projects", &said);
    std::fs::create_dir_all(transcripts.worker().parent().expect("a folder")).expect("a folder");
    append(
        &transcripts.worker(),
        &(of_the_worker(&handed(1, BRIEF, "look into the barn"))
            + &of_the_worker(
                &handed(2, BRIEF, "and behind it").replace(FIRST, "\"parentUuid\":\"p-1\""),
            )),
    );
    let home = home("handed", &transcripts);
    let daemon = Serving::start(home.folder(), 31);
    let session = daemon.session();
    let worker = daemon.worker();
    let words = |page: Vec<TranscriptItem>| -> Vec<(String, SaidBy)> {
        let who = by(&page);
        let mut each = kit::words(&page).into_iter();
        let mut both = Vec::new();
        for (item, by) in page.iter().zip(who) {
            if !kit::words(std::slice::from_ref(item)).is_empty() {
                both.push((each.next().expect("its words"), by));
            }
        }
        both
    };
    let nobody = |text: &str| (text.to_owned(), SaidBy::Unstated);
    let person = |text: &str| (text.to_owned(), SaidBy::Person);
    let agent = |text: &str| (text.to_owned(), SaidBy::Agent);
    assert_eq!(
        words(daemon.read(&session).items),
        [
            nobody("count the apples"),
            agent("I look"),
            nobody("and the pears"),
            nobody("and the plums"),
            nobody("and the nuts"),
        ],
        "a session that Hive did not launch"
    );
    let (_, view) = daemon.get(&format!("/v1/sessions/{session}"));
    let of = view["item"]["session"]["agent"]
        .as_str()
        .expect("an agent")
        .to_owned();
    daemon.stop();

    let asked = Actor::Person {
        person: "01a1b016-1680-7001-8001-000000000000"
            .parse()
            .expect("a person"),
    };
    let another = Actor::Agent {
        agent: "01a1b016-1680-7001-8001-000000000009"
            .parse()
            .expect("an agent"),
    };
    launched(
        home.folder(),
        &session,
        &of,
        &[
            (BRIEF, asked.clone()),
            (IN_A_TURN, asked.clone()),
            (OF_AN_AGENT, another.clone()),
            (LATER, asked),
            (LATER_OF_AN_AGENT, another),
        ],
    );
    let daemon = Serving::start(home.folder(), 32);
    let page = daemon.read(&session);
    let newer = page.newer.clone().expect("the end of the page");
    assert_eq!(
        words(page.items),
        [
            person("count the apples"),
            agent("I look"),
            person("and the pears"),
            nobody("and the plums"),
            nobody("and the nuts"),
        ]
    );
    let of_it = daemon.soon("the transcript of the worker is found", || {
        let page = daemon.page(&format!("/v1/transcripts/{session}?agent={worker}"));
        page.unread.is_none().then_some(page)
    });
    assert_eq!(by(&of_it.items), [SaidBy::Caller, SaidBy::Unstated]);

    let target = format!("/v1/transcripts/{session}/live");
    let (_, mut live) = daemon.live(&target, Some(newer.as_str()));
    live.one("transcript_caught_up");
    let mut next = |text: String| {
        transcripts.append(&text);
        let got = live.one("transcript_appended");
        words(serde_json::from_value(got.data["items"].clone()).expect("the items of a frame"))
    };
    assert_eq!(
        next(handed(8, LATER, "and the figs")),
        [person("and the figs")]
    );
    assert_eq!(
        next(handed(9, LATER_OF_AN_AGENT, "and the dates")),
        [nobody("and the dates")]
    );
    drop(live);
    daemon.stop();
}
