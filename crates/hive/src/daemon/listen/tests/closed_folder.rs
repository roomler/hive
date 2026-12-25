//! What the drain says and what a handing does while the system does not let the daemon into a folder of
//! the spool, over a started daemon.

use super::*;
use crate::daemon::home::{make_own_folder, write_own};

/// The harness beside Claude Code whose folder closes.
const OTHER: &str = "other-harness";

/// The folder of `harness` in the spool of a home, made for this user.
fn folder_of(home: &TestHome, harness: &str) -> PathBuf {
    let folder = home.folder().join(SPOOL).join(harness);
    for made in [&home.folder().join(SPOOL), &folder] {
        make_own_folder(made).expect("a folder of the spool");
    }
    folder
}

/// What `count` passes of `drain` say, one after the other.
fn said_by(home: &TestHome, drain: &Drain, count: u32) -> Vec<String> {
    let (tick, ticks) = mpsc::channel::<()>();
    for _ in 1..count {
        tick.send(()).expect("the ticks wait");
    }
    drop(tick);
    let mut said = Vec::new();
    passes(
        home.folder(),
        &ticks,
        &AtomicBool::new(false),
        &drain.missed,
        || Ok(Back::default()),
        || drain.pass(),
        |line| said.push(line),
    );
    said
}

/// How many of `said` hold `words`.
fn hold(said: &[String], words: &str) -> usize {
    said.iter().filter(|line| line.contains(words)).count()
}

/// A drain over `started` that says what it says to the queue beside it.
fn telling(home: &TestHome, started: &Started) -> (Arc<Drain>, crate::daemon::diagnostics::Queue) {
    let mut drain = drain_of(home, started);
    let (diagnostics, queue) = Diagnostics::new();
    Arc::get_mut(&mut drain).expect("one drain").diagnostics = diagnostics;
    (drain, queue)
}

/// Hands ahead of what `whose` says within `budget`: whether it was cut, and how many hooks it gave. `None` is
/// a handing with nothing to do.
fn handed(drain: &Drain, whose: Whose, budget: Duration) -> Option<(bool, usize)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let _entered = runtime.enter();
    let end = End {
        stamp: stamp_at(9),
        whose,
        budget,
    };
    let ahead = drain.ahead(&end, &mut Deadline::after(budget))?;
    let did = (ahead.cut, ahead.given.len());
    (ahead.settle)(Vec::new());
    Some(did)
}

/// The end of a turn of the session `s`.
fn an_end() -> Whose {
    Whose::Session(Some("s".to_owned()))
}

/// A budget that a handing which asks again spends whole.
const SHORT: Duration = Duration::from_millis(200);

/// A hook in a file of its own that the hub refuses and that cannot be set aside is said once, though each
/// pass reads it, and so is the folder of the unread, in words of its own.
#[test]
fn a_refused_file_that_cannot_be_set_aside_is_said_once() {
    let home = TestHome::new("kept-file").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    let folder = folder_of(&home, "retired");
    let unread = folder.join(UNREAD);
    make_own_folder(&unread).expect("the folder of the unread");
    let file = folder.join(format!("{}.hook", stamp_at(1).text()));
    write_own(&file, b"{}").expect("a hook of an earlier build");
    let shut = spool::testing::closed(&unread);
    let said = said_by(&home, &drain, MISSES + 2);
    drop(shut);
    assert!(file.exists(), "it stays in the spool");
    let of_the_file = format!("refused the file {} of the spool", file.display());
    assert_eq!(hold(&said, &of_the_file), 1, "{said:#?}");
    let of_the_folder = format!("into the folder {} of the spool", unread.display());
    assert_eq!(hold(&said, &of_the_folder), 1, "{said:#?}");
    assert_eq!(hold(&said, "stays in the spool until the folder opens"), 1);
    assert_eq!(hold(&said, "starts a session is refused"), 0, "{said:#?}");
    let after = said_by(&home, &drain, 1);
    assert!(!file.exists(), "it is set aside once the folder opens");
    assert_eq!(hold(&after, "aside"), 1, "{after:#?}");
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// A hook that is refused in a segment, whose folder of the unread nobody enters, keeps its segment: the hooks
/// beside it are handed again at each pass, and the pass says once that it ended.
#[test]
fn a_segment_whose_refused_hook_cannot_be_set_aside_is_handed_again() {
    let home = TestHome::new("kept-frame").expect("a home of the test");
    for n in 1..=2 {
        spooled_at(&home, &stamp_at(n), "{}");
    }
    let unread = folder_of(&home, HARNESS).join(UNREAD);
    make_own_folder(&unread).expect("the folder of the unread");
    let refuses = |hook: &Spooled| hook.stamp.at == stamp_at(2).at;
    let shut = spool::testing::closed(&unread);
    let mut hands = Vec::new();
    for _ in 0..3 {
        let drained = spool::drain(home.folder(), |hook, _| {
            hands.push(hook.stamp.at);
            if refuses(hook) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(())
        });
        drained.expect_err("the pass ends at the folder");
    }
    drop(shut);
    assert_eq!(hands.len(), 6, "each pass hands both: {hands:?}");
    let drained = spool::drain(home.folder(), |hook, _| {
        if refuses(hook) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    });
    let drained = drained.expect("the pass goes through");
    assert_eq!((drained.taken, drained.unread), (1, 1));
    let left = spool::waiting(home.folder()).expect("the spool reads");
    assert!(left.is_empty(), "{left:?}");
}

/// The folder of another harness holds up no end of a turn of Claude Code, which its hooks need not precede.
/// What comes after every hook is cut there, and the log says it once, with the folder and the reason.
#[test]
fn a_closed_folder_of_another_harness_holds_up_no_end() {
    let home = TestHome::new("closed-other").expect("a home of the test");
    let started = started(&home);
    let (drain, queue) = telling(&home, &started);
    let other = folder_of(&home, OTHER);
    let shut = spool::testing::closed(&other);
    spooled_at(&home, &stamp_at(1), &session_start("s"));
    assert_eq!(
        handed(&drain, an_end(), Duration::from_secs(20)),
        Some((false, 1))
    );
    for _ in 0..3 {
        let read = handed(&drain, Whose::Every, SHORT).expect("it is told that it is cut");
        assert!(read.0, "a read comes after every hook");
    }
    let named = format!("did not let the handing read {}", other.display());
    let said: Vec<String> = queue.taken().lines().map(str::to_owned).collect();
    assert_eq!(hold(&said, &named), 1, "{said:#?}");
    assert_eq!(hold(&said, "writers held"), 0, "{said:#?}");
    drop(shut);
    let open = handed(&drain, Whose::Every, Duration::from_secs(20));
    assert!(open.is_none_or(|(cut, _)| !cut), "{open:?}");
    let shut = spool::testing::closed(&other);
    let again = handed(&drain, Whose::Every, SHORT).expect("it is told that it is cut");
    drop(shut);
    assert!(again.0);
    let said: Vec<String> = queue.taken().lines().map(str::to_owned).collect();
    assert_eq!(
        hold(&said, &named),
        1,
        "it is said again after it opened: {said:#?}"
    );
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// The own folder of an end holds it up until the passes missed it so often in a row, and never after: a hook
/// that ends a turn could not be kept there, and would be lost. A read is cut all the same.
#[test]
fn an_end_passes_over_its_own_folder_once_the_passes_missed_it() {
    let home = TestHome::new("closed-own").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    let own = folder_of(&home, HARNESS);
    let shut = spool::testing::closed(&own);
    for pass in 1..MISSES {
        said_by(&home, &drain, 1);
        assert_eq!(misses_of(&drain, &own), pass);
        let cut = handed(&drain, an_end(), SHORT);
        assert_eq!(cut, Some((true, 0)), "the end is cut after {pass} passes");
    }
    said_by(&home, &drain, 1);
    let over = handed(&drain, an_end(), Duration::from_secs(20));
    assert_eq!(over, None, "it is not cut, and has nothing to hand");
    let read = handed(&drain, Whose::Every, SHORT).expect("it is told that it is cut");
    assert!(read.0, "a read never passes over a folder");
    drop(shut);
    spooled_at(&home, &stamp_at(1), &session_start("s"));
    let open = handed(&drain, an_end(), Duration::from_secs(20));
    assert_eq!(open, Some((false, 1)), "it is handed once the folder opens");
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// The drain learns the sessions of the hooks that it can read beside a folder that it cannot enter, and keeps
/// what it knows of the files in that folder.
#[test]
fn the_sessions_are_learned_beside_a_closed_folder() {
    let home = TestHome::new("closed-learn").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    let other = folder_of(&home, OTHER);
    let shut = spool::testing::closed(&other);
    spooled_at(&home, &stamp_at(1), &session_start("s"));
    drain.learn();
    let known: Vec<Option<String>> = drain
        .sessions
        .lock()
        .expect("the sessions")
        .values()
        .cloned()
        .collect();
    drop(shut);
    assert_eq!(known, [Some("s".to_owned())]);
    let shut = spool::testing::closed(&folder_of(&home, HARNESS));
    drain.learn();
    let known = drain.sessions.lock().expect("the sessions").len();
    drop(shut);
    assert_eq!(known, 1, "its folder is closed, and the file may be there");
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// One that hands, for which the folder that nobody enters goes at its first ask.
struct Going {
    folder: PathBuf,
    shut: Option<spool::testing::Closed>,
    asked: u32,
}

impl spool::Handing<()> for Going {
    fn look(&mut self, _: &Spooled, refused: Option<&io::Error>) -> io::Result<bool> {
        Ok(refused.is_none())
    }

    fn segment(&mut self, _: &Path, held: Held) -> io::Result<bool> {
        if held == Held::Not {
            return Ok(true);
        }
        self.asked += 1;
        if self.asked > 5 {
            return Err(io::Error::other("the budget of the test ran out"));
        }
        if self.shut.take().is_some() {
            fs::remove_dir_all(&self.folder).expect("the folder goes");
        }
        Ok(true)
    }

    fn hand(&mut self, _: &Spooled, _: &[u8]) -> io::Result<Option<()>> {
        Ok(Some(()))
    }
}

/// A folder that goes while a handing asks for it again holds nothing, so the handing goes on.
#[test]
fn a_folder_that_goes_while_it_is_asked_for_ends_the_asks() {
    let home = TestHome::new("closed-goes").expect("a home of the test");
    let folder = folder_of(&home, OTHER);
    let mut going = Going {
        shut: Some(spool::testing::closed(&folder)),
        folder,
        asked: 0,
    };
    let (handed, given) =
        spool::hand_until(home.folder(), &stamp_at(9), &mut going).expect("the spool hands");
    assert_eq!((handed.cut(), given.len()), (false, 0));
    assert!(going.asked <= 2, "asked {} times", going.asked);
}
