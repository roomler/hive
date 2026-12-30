//! What the passes of the drain and the hand ahead of an end do with a hook that is refused, over a
//! started daemon with the sanitizer of its home, and what the log of the daemon says of it.

use std::fs::{self, File};
use std::time::UNIX_EPOCH;

use super::*;
use crate::daemon::home::{make_own_folder, write_own};
use crate::daemon::spool::aside::{Gone, KEPT_DAYS};
use crate::sanitizer::tests::{HANDLE, VALUE, guards_the_value};

/// The folder of the unread of `harness` in a home.
fn folder_of(home: &TestHome, harness: &str) -> PathBuf {
    home.folder().join(SPOOL).join(harness).join(UNREAD)
}

/// The names of the files of `harness` that lie aside, with what they hold.
fn aside(home: &TestHome, harness: &str) -> Vec<(String, String)> {
    let Ok(files) = fs::read_dir(folder_of(home, harness)) else {
        return Vec::new();
    };
    let read = |file: io::Result<fs::DirEntry>| {
        let file = file.expect("a file");
        let text = fs::read(file.path()).expect("the file reads");
        let name = file.file_name().to_string_lossy().into_owned();
        (name, String::from_utf8_lossy(&text).into_owned())
    };
    let mut aside: Vec<_> = files.map(read).collect();
    aside.sort();
    aside
}

/// Hooks that stay in the spool are said once with the reason, and again where the reason is another one
/// or where a pass left none meanwhile. A pass that ended early and saw none says nothing of that.
#[test]
fn hooks_that_stay_in_the_spool_are_said_once_for_each_reason() {
    let home = TestHome::new("stay-said").expect("a home of the test");
    let folder = home.folder().join(SPOOL).join("claude-code");
    for made in [home.folder(), &home.folder().join(SPOOL), &folder] {
        make_own_folder(made).expect("a folder of the spool");
    }
    let stays = [Some(2), None, Some(3), Some(0), Some(1), Some(1)];
    let (tick, ticks) = mpsc::channel::<()>();
    for _ in 1..stays.len() {
        tick.send(()).expect("the ticks wait");
    }
    drop(tick);
    let (mut said, mut passed) = (Vec::new(), 0);
    passes(
        home.folder(),
        &ticks,
        &AtomicBool::new(false),
        &Mutex::default(),
        || Ok(Back::default()),
        || {
            let stay = stays[passed];
            passed += 1;
            if passed == stays.len() {
                write_own(&folder.join(UNREAD), b"a file").expect("a file in that place");
            }
            let drained = Drained {
                stay: stay.unwrap_or(0),
                ..Drained::default()
            };
            match stay {
                Some(_) => Ok(drained),
                None => Err(Cut {
                    error: io::ErrorKind::ResourceBusy.into(),
                    drained,
                    got: Box::default(),
                }),
            }
        },
        |line| said.push(line),
    );
    assert_eq!(passed, stays.len());
    said.retain(|line: &String| line.contains("not set aside"));
    let searched = "they cannot be searched for secrets now";
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].contains("2 hooks") && said[0].ends_with(searched));
    assert!(said[1].contains("1 hooks") && said[1].ends_with(searched));
    let place = folder.join(UNREAD).display().to_string();
    assert!(said[2].ends_with(&place), "{said:?}");
}

/// A pass knows the values of the vault before it sets anything aside, also where no hook waits in the
/// spool, and what lies there goes by the clock of the daemon.
#[test]
fn a_pass_searches_what_lies_aside_and_ends_it_by_the_clock_of_the_daemon() {
    let home = TestHome::new("pass-aside").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    let folder = folder_of(&home, "claude-code");
    let harness = folder.parent().expect("the folder of the harness");
    for made in [&*home.folder().join(SPOOL), harness, &*folder] {
        make_own_folder(made).expect("a folder of the spool");
    }
    let now = u64::try_from(drain.clock.now().unix_millis()).expect("a time after 1970");
    let day = 24 * 60 * 60 * 1000;
    let long = u64::try_from(KEPT_DAYS).expect("a number of days") + 1;
    for (name, days) in [("earlier.hook", 1), ("masked-old.hook", long)] {
        write_own(&folder.join(name), VALUE.as_bytes()).expect("a file of an earlier build");
        File::options()
            .write(true)
            .open(folder.join(name))
            .and_then(|file| {
                file.set_modified(UNIX_EPOCH + Duration::from_millis(now - days * day))
            })
            .expect("the time of the file is set");
    }
    // The vault takes the value after the daemon read it last.
    guards_the_value(home.folder());
    drain.pass().expect("a pass of the drain");
    assert_eq!(
        aside(&home, "claude-code"),
        [("masked-earlier.hook".to_owned(), HANDLE.to_owned())]
    );
    closed(started.running).expect("the store of the test closes");
}

/// A hook that is refused where it is handed ahead of a read of the API lies aside without its values,
/// as one that a pass took does. No pass runs here.
#[test]
fn a_hook_refused_ahead_of_a_read_lies_aside_without_its_values() {
    // The daemon has no adapter for this harness, so it refuses each of its hooks.
    let harness = "retired";
    let home = TestHome::new("ahead-aside").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    guards_the_value(home.folder());
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let refused = serde_json::json!({ "tool_response": VALUE }).to_string();
    let (stamp, bound) = (stamp_at(1), &spool::BOUND);
    let kept = spool::keep(home.folder(), harness, &stamp, refused.as_bytes(), bound);
    assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
    let read = axum::extract::Request::builder()
        .uri("/v1/events?limit=50")
        .header("Host", format!("127.0.0.1:{}", started.port))
        .header(
            "Authorization",
            page_of(&started.hub, &started.token, started.port),
        )
        .body(Body::empty())
        .expect("a request of the test");
    let before = before_of(&drain, &Hand::default());
    let status = answering(&runtime, &started, &before, read)
        .recv_timeout(WAIT)
        .expect("the read is answered");
    assert_eq!(status, StatusCode::OK);
    // The hook leaves the spool once what lies aside is written.
    assert!(
        comes(|| spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
        "the hook left the spool"
    );
    let lies = aside(&home, harness);
    assert_eq!(lies.len(), 1, "{lies:?}");
    // What lies aside is the frame of the hook, with its input in it.
    let expected = serde_json::json!({ "tool_response": HANDLE }).to_string();
    assert!(lies[0].1.contains(&expected), "{lies:?}");
    assert!(!lies[0].1.contains("planted"), "{lies:?}");
    // It goes by the clock of the daemon, as what a pass set aside does.
    let since = fs::metadata(folder_of(&home, harness).join(&lies[0].0))
        .and_then(|metadata| metadata.modified())
        .expect("the time of the file");
    let now = u64::try_from(drain.clock.now().unix_millis()).expect("a time after 1970");
    assert_eq!(since, UNIX_EPOCH + Duration::from_millis(now));
    drop(runtime);
    closed(started.running).expect("the store of the test closes");
}

/// The log says each thing that a pass did, by itself and with the others, and nothing of a pass that
/// did nothing.
#[test]
fn the_line_of_a_pass_says_what_was_dropped_and_what_went() {
    let home = Path::new("home");
    let spool = home.join(SPOOL);
    let line = |drained: &Drained| drained_line(home, Ok(drained));
    let took = |hooks: u64| {
        format!(
            "hive daemon: took {hooks} hooks from the spool {}",
            spool.display()
        )
    };
    let aside = "set 1 hooks that do not read aside into unread/ beside them";
    let torn = "dropped 2 torn hooks of 30 bytes, which cannot be searched for secrets";
    let gone = "removed 4 files of 50 bytes from unread/, the oldest there";
    let dropped = Gone {
        torn: 2,
        torn_bytes: 30,
        ..Gone::default()
    };
    let went = Gone {
        files: 4,
        bytes: 50,
        ..Gone::default()
    };
    let both = Gone {
        files: 4,
        bytes: 50,
        ..dropped
    };
    let pass = |taken, unread, gone| Drained {
        taken,
        unread,
        gone,
        ..Drained::default()
    };
    assert_eq!(line(&pass(0, 0, Gone::default())), None);
    for (drained, said) in [
        (pass(3, 0, Gone::default()), took(3)),
        (
            pass(0, 1, Gone::default()),
            format!("{}, and {aside}", took(0)),
        ),
        (pass(0, 0, dropped), format!("{}, and {torn}", took(0))),
        (pass(0, 0, went), format!("{}, and {gone}", took(0))),
        (
            pass(3, 1, both),
            format!("{}, {aside}, {torn}, and {gone}", took(3)),
        ),
    ] {
        assert_eq!(line(&drained), Some(said));
    }
}
