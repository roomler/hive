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

/// The ways to close a folder: nobody lists it, and on Unix also that it lists and nobody enters it.
fn ways_to_close() -> Vec<fn(&Path) -> spool::testing::Closed> {
    vec![
        spool::testing::closed,
        #[cfg(unix)]
        spool::testing::unentered,
    ]
}

/// A folder that nobody enters is missed as the folder, whether it lists or not and whatever it holds: an
/// end passes over it once the passes missed it so often in a row, and the log names it and no file in it. The
/// first handing that enters it forgets the mark.
#[test]
fn a_folder_that_nobody_enters_is_missed_whole_whatever_it_holds() {
    for (close, holds) in ways_to_close()
        .into_iter()
        .flat_map(|close| [(close, false), (close, true)])
    {
        let home = TestHome::new("closed-whole").expect("a home of the test");
        let started = started(&home);
        let drain = drain_of(&home, &started);
        let own = folder_of(&home, HARNESS);
        if holds {
            spooled_at(&home, &stamp_at(1), &session_start("s"));
        }
        let shut = close(&own);
        let said = said_by(&home, &drain, MISSES);
        drain.learn();
        let over = handed(&drain, an_end(), Duration::from_secs(20));
        let read = handed(&drain, Whose::Every, SHORT).expect("it is told that it is cut");
        let missed = [own.clone(), own.join(spool::OPEN)].map(|path| misses_of(&drain, &path));
        drop(shut);
        assert_eq!(missed, [MISSES, 0], "the folder alone is missed: {said:#?}");
        let of_the_folder = format!("into the folder {} of the spool", own.display());
        assert_eq!(hold(&said, &of_the_folder), 1, "{said:#?}");
        assert_eq!(hold(&said, spool::OPEN), 0, "{said:#?}");
        assert_eq!(over, None, "the end is not cut, and has nothing to hand");
        assert!(read.0, "a read never passes over a folder");
        let open = handed(&drain, an_end(), Duration::from_secs(20));
        assert_eq!(open, holds.then_some((false, 1)));
        assert_eq!(misses_of(&drain, &own), 0, "the handing entered it");
        drop(drain);
        closed(started.running).expect("the store of the test closes");
    }
}

/// The mark is of the folder and not of what lies in it: where the folder opened and no pass saw it yet, an end
/// asks again for an `open.log` that the system does not let go for a moment, and hands the hook before it.
#[test]
fn an_end_asks_again_for_a_file_in_a_folder_that_opened() {
    let home = TestHome::new("closed-opened").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    let own = folder_of(&home, HARNESS);
    let shut = spool::testing::closed(&own);
    said_by(&home, &drain, MISSES);
    drop(shut);
    assert_eq!(misses_of(&drain, &own), MISSES, "no pass saw it open");
    spooled_at(&home, &stamp_at(1), &session_start("s"));
    spool::testing::refuse_seals(1);
    let end = handed(&drain, an_end(), Duration::from_secs(20));
    spool::testing::refuse_seals(0);
    assert_eq!(end, Some((false, 1)));
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// Passes that a busy keeper cuts count the closings of a folder in a row, and forget them once they enter it.
#[test]
fn a_pass_that_is_cut_forgets_a_folder_that_opened() {
    let home = TestHome::new("closed-cut").expect("a home of the test");
    let own = folder_of(&home, HARNESS);
    folder_of(&home, OTHER);
    let body = b"{}";
    spool::keep(home.folder(), OTHER, &stamp_at(1), body, &spool::BOUND).expect("it is kept");
    let misses = Mutex::new(HashMap::new());
    let mut said = Vec::new();
    let mut counts = Vec::new();
    for is_closed in [true, false, true, false, true, true, true, true] {
        let shut = is_closed.then(|| spool::testing::closed(&own));
        let (tick, ticks) = mpsc::channel::<()>();
        drop(tick);
        passes(
            home.folder(),
            &ticks,
            &AtomicBool::new(false),
            &misses,
            || Ok(Back::default()),
            || {
                let cut = spool::drain(home.folder(), |_, _| Err(io::Error::other("busy")));
                assert!(cut.is_err(), "the keeper is busy at each pass");
                cut
            },
            |line| said.push(line),
        );
        drop(shut);
        let misses = misses.lock().expect("the misses");
        counts.push(misses.get(&own).copied().unwrap_or(0));
    }
    assert_eq!(counts, [1, 0, 1, 0, 1, 2, 3, 4]);
    let of_the_folder = format!("into the folder {} of the spool", own.display());
    assert_eq!(hold(&said, &of_the_folder), 1, "{said:#?}");
}

/// An `open.log` that the system does not let the passes move is never passed over by an end of its own
/// harness, so the log says that such an end is held up, and that none is by the file of another harness.
#[test]
fn the_log_says_what_waits_for_an_appended_file() {
    let home = TestHome::new("open-log-said").expect("a home of the test");
    let started = started(&home);
    let drain = drain_of(&home, &started);
    for harness in [HARNESS, OTHER] {
        folder_of(&home, harness);
        let input = session_start("s");
        spool::keep(
            home.folder(),
            harness,
            &stamp_at(1),
            input.as_bytes(),
            &spool::BOUND,
        )
        .expect("it is kept");
    }
    spool::testing::refuse_seals(2 * MISSES);
    let said = said_by(&home, &drain, MISSES);
    spool::testing::refuse_seals(1_000);
    let end = handed(&drain, an_end(), SHORT);
    spool::testing::refuse_seals(0);
    assert_eq!(end, Some((true, 0)), "its own is never passed over");
    let of = |harness: &str| {
        let file = home.folder().join(SPOOL).join(harness).join(spool::OPEN);
        let lines: Vec<&String> = said
            .iter()
            .filter(|line| line.contains(&file.display().to_string()))
            .collect();
        assert_eq!(lines.len(), 1, "it is said once: {said:#?}");
        lines[0].clone()
    };
    let own = of(HARNESS);
    assert!(
        own.ends_with("that ends a turn or a session is held up"),
        "{own}"
    );
    assert!(
        own.contains("confirms the standing rules or turns steer on is refused as busy"),
        "{own}"
    );
    let other = of(OTHER);
    assert!(
        other.ends_with("no hook that ends a turn or a session waits for them"),
        "{other}"
    );
    drop(drain);
    closed(started.running).expect("the store of the test closes");
}

/// The drain learns the sessions of the hooks that it can read beside a folder that it cannot enter, whatever
/// that folder holds, and keeps what it knows of the files in it.
#[test]
fn the_sessions_are_learned_beside_a_closed_folder() {
    for close in ways_to_close() {
        let home = TestHome::new("closed-learn").expect("a home of the test");
        let started = started(&home);
        let drain = drain_of(&home, &started);
        let other = folder_of(&home, OTHER);
        spool::keep(home.folder(), OTHER, &stamp_at(1), b"{}", &spool::BOUND).expect("it is kept");
        let shut = close(&other);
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
        let shut = close(&folder_of(&home, HARNESS));
        drain.learn();
        let known = drain.sessions.lock().expect("the sessions").len();
        drop(shut);
        assert_eq!(known, 1, "its folder is closed, and the file may be there");
        drop(drain);
        closed(started.running).expect("the store of the test closes");
    }
}

/// A handing that hangs inside a call of the system holds no command past the deadline, and what it hands once
/// it comes back is settled all the same.
#[test]
fn a_handing_that_does_not_come_back_is_waited_for_no_longer_than_the_deadline() {
    let home = TestHome::new("closed-hangs").expect("a home of the test");
    let started = started(&home);
    let (back, comes) = mpsc::channel::<()>();
    let (told, settled) = mpsc::channel();
    let comes = Mutex::new(comes);
    let before: HandAhead = Arc::new(move |_: &End, _: &mut Deadline| {
        let comes = comes.lock().unwrap_or_else(PoisonError::into_inner);
        comes.recv().expect("the test lets it go");
        let told = told.clone();
        Some(Ahead {
            given: Vec::new(),
            cut: false,
            waits: Vec::new(),
            flying: Flying::default(),
            settle: Box::new(move |_| told.send(()).expect("the test waits")),
        })
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    let hand = Hand::default();
    let within = (hand.deadline(), hand.deadline());
    let hub = Arc::clone(&started.hub);
    let waits = runtime.spawn(after_every_hook(hub, before, within));
    assert!(settled.try_recv().is_err(), "it hangs");
    hand.pass();
    let holds_all = runtime.block_on(waits).expect("it does not panic");
    assert!(!holds_all, "nobody knows what it would have handed");
    back.send(()).expect("it still hangs");
    settled.recv().expect("it is settled");
    drop(runtime);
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
