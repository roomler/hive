//! A daemon goes right behind the start of a keeper, which comes up while the next daemon looks at what was left
//! (`launched/claim.rs`). Of the two one begins the session, and never both: the daemon is a process that the test kills,
//! and the keeper waits for the word of the test at two places, before it takes its start and before it has a reach.

use std::cell::Cell;
use std::io::{Read, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;

use hive::daemon::launched::commands::own::Stood;
use hive_testkit::fake::orphan;

use super::super::keeper::{end_the_line_of_the_harness, keeps_over};
use super::gone_on::{OWN, Standing, closed_in, goes_on, lives, on, person, record, starts, words};
use super::*;

const CLAIM: &str = "look at crates/hive/src/daemon/launched/claim.rs and who calls it";

/// The variable that makes [`held_keeper`] play a keeper: the place at which it waits ([`Place`]).
const HELD: &str = "HIVE_LAUNCHED_HELD";

/// The variable that gives it the port of the test, to which it says that it is there.
const PORT: &str = "HIVE_LAUNCHED_HELD_PORT";

/// The variable that makes [`going_daemon`] run: the home of the daemon.
const GOES: &str = "HIVE_LAUNCHED_GOES";

/// The variable that names the installed fake harness to it.
const KIT: &str = "HIVE_LAUNCHED_GOES_KIT";

/// The variable that says what it starts ([`What`]).
const STARTS: &str = "HIVE_LAUNCHED_GOES_STARTS";

/// Where the keeper waits for the word of the test.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    /// It has its spec, and wrote nothing.
    BeforeItsStart,
    /// It has its stream, and no reach.
    BeforeItsReach,
}

/// What the daemon starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Launch,
    Return,
}

/// The word of the test, for which a keeper waits once.
struct Word(Mutex<Option<u16>>);

impl Word {
    /// Says at the port of the test which process this is, and waits until the test lets it go on or is gone.
    fn waits(&self) {
        let port = self.0.lock().expect("the port").take();
        let Some(port) = port else { return };
        let mut test = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test");
        test.write_all(&std::process::id().to_le_bytes())
            .expect("the test hears it");
        let _ = test.read(&mut [0]);
    }
}

/// A spec that is over once the test says so.
struct LateSpec<R>(R, Option<Arc<Word>>);

impl<R: Read> Read for LateSpec<R> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let read = self.0.read(to)?;
        if read == 0
            && let Some(word) = &self.1
        {
            word.waits();
        }
        Ok(read)
    }
}

/// The clock of the system, which a keeper asks first for the time of its reach. It answers that once the test says so.
struct LateClock(Arc<Word>);

impl Clock for LateClock {
    fn now(&self) -> Timestamp {
        self.0.waits();
        SystemClock.now()
    }
}

/// A program of the tests below: the keeper of the program, which waits at its place. Without its variable it passes at
/// once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn held_keeper() {
    let (Ok(place), Ok(port)) = (std::env::var(HELD), std::env::var(PORT)) else {
        return;
    };
    end_the_line_of_the_harness();
    let word = Arc::new(Word(Mutex::new(Some(port.parse().expect("a port")))));
    let input = hive::daemon::launched::keeper::standard_input().expect("its spec");
    if place == format!("{:?}", Place::BeforeItsStart) {
        keeps_over(LateSpec(input, Some(word)), Arc::new(SystemClock));
    }
    keeps_over(LateSpec(input, None), Arc::new(LateClock(word)));
}

/// A program of the tests below: a daemon whose keepers wait, which starts one, writes what it recorded in [`RECORDED`] and
/// waits to be killed. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn going_daemon() {
    let (Some(home), Some(kit)) = (std::env::var_os(GOES), std::env::var_os(KIT)) else {
        return;
    };
    let (home, kit) = (PathBuf::from(home), PathBuf::from(kit));
    SEED.store(SEED_APART, Ordering::SeqCst);
    let daemon = Daemon::new(&home).with_kit(&kit, turns(1));
    let mut keeper = helper(&kit, AGAIN_MOST);
    keeper.words[0] = "part::begun::held_keeper".into();
    for name in [HELD, PORT] {
        keeper
            .vars
            .push((name.into(), std::env::var_os(name).expect("a value")));
    }
    let mut part = part_kept_by(every_seam(&home), &Arc::new(Taken::default()), keeper);
    Standing::named(&part, None);
    daemon.start(&mut part);
    if std::env::var(STARTS).as_deref() == Ok("Return") {
        let stood = closed_in(&daemon, &home);
        on(&daemon, &part, &stood, Some("Weigh the pears."));
    } else {
        daemon
            .ask(
                &part,
                "sessions.launch",
                None,
                &launch_body("Pick the apples."),
            )
            .unwrap_or_else(|answer| panic!("{}", words(&answer)));
    }
    let recorded = {
        let stores = daemon.memory.0.lock();
        events(
            &stores
                .unwrap_or_else(PoisonError::into_inner)
                .written
                .reader(),
        )
    };
    std::fs::write(home.join("recorded.part"), recorded.join("\n")).expect("the records");
    std::fs::rename(home.join("recorded.part"), home.join(RECORDED)).expect("the records");
    loop {
        std::thread::park();
    }
}

/// The keeper that waits for the word of the test. One that did not get it is killed with the test.
struct Held {
    keeper: u32,
    start: Option<u64>,
    /// The connection on which it waits.
    waits: TcpStream,
    goes: Cell<bool>,
}

impl Held {
    fn goes_on(&self) {
        self.goes.set(true);
        let told = self.waits.shutdown(std::net::Shutdown::Both);
        told.expect("the word");
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if !self.goes.get() && self.start.is_some() && start_of(self.keeper) == self.start {
            orphan::kill(self.keeper);
        }
    }
}

/// What a daemon left that was killed while the keeper that it had started waited.
struct Left {
    /// Before the rest, which goes with the test as well.
    held: Held,
    _ends: Ends,
    home: Home,
    kit: PathBuf,
    /// The next daemon, whose log holds what the one before recorded.
    daemon: Daemon,
    session: SessionId,
    folder: PathBuf,
    /// The process of the keeper.
    keeper: u32,
}

/// A clock that the test moves on. It stands at the time of the system, at which the killed daemon wrote its records, since an
/// end that is written of a start stands behind it.
fn from_now_on() -> Arc<SimulatedClock> {
    Arc::new(SimulatedClock::new(SystemClock.now()))
}

impl Left {
    /// A daemon starts `what`, and is killed once the keeper of it waits at `place`.
    fn by(what: What, place: Place) -> Self {
        let home = Home::new("launched-part-begun-late").expect("a folder");
        let ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        if what == What::Return {
            lives(&kit, &[1]);
        }
        let listens = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listens.local_addr().expect("its port").port();
        let before = std::process::Command::new(std::env::current_exe().expect("this executable"))
            .args([
                "part::begun::going_daemon",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env(GOES, home.folder())
            .env(KIT, &kit)
            .env(STARTS, format!("{what:?}"))
            .env(HELD, format!("{place:?}"))
            .env(PORT, port.to_string())
            .stdin(std::process::Stdio::null())
            .spawn()
            .expect("the daemon starts");
        // Killed with the test as well.
        let before = Waiting(before);
        let daemon = Daemon::new(home.folder());
        listens.set_nonblocking(true).expect("the port");
        let mut comes = None;
        daemon.within("the keeper comes", || {
            comes = listens.accept().ok();
            comes.is_some()
        });
        let (mut waits, _) = comes.expect("its connection");
        waits.set_nonblocking(false).expect("its connection");
        waits.set_read_timeout(Some(WAIT)).expect("its connection");
        let mut keeper = [0; 4];
        waits.read_exact(&mut keeper).expect("it says which it is");
        let keeper = u32::from_le_bytes(keeper);
        let held = Held {
            keeper,
            start: start_of(keeper),
            waits,
            goes: Cell::new(false),
        };
        daemon.within("the daemon wrote what it recorded", || {
            home.folder().join(RECORDED).exists()
        });
        drop(before);

        let recorded = std::fs::read_to_string(home.folder().join(RECORDED)).expect("its records");
        let recorded: Vec<String> = recorded.lines().map(str::to_owned).collect();
        daemon.memory.run(|writing| {
            let kept = writing.writer().append(recorded);
            kept.expect("the records are kept");
        });
        daemon.memory.run(|_| ());
        let (session, folder) =
            (kept_folders(home.folder()).into_iter().next()).expect("one is kept");
        let made = |name: &str| folder.join(name).exists();
        let premise = (made(STREAM), made(REACH), made(TREE));
        let has_stream = place == Place::BeforeItsReach;
        assert_eq!(
            premise,
            (has_stream, false, false),
            "the premise of {place:?}"
        );
        Self {
            _ends: ends,
            home,
            kit,
            daemon,
            session,
            folder,
            keeper,
            held,
        }
    }

    /// The keeper that waits before its start took it, as it stands then, and wrote nothing else: the folder of its
    /// files. What names it is cut in its middle where `is_cut` says so.
    fn took(&self, is_cut: bool) -> PathBuf {
        let own = Record {
            harness: self.keeper,
            start: start_of(self.keeper),
            keeper_start: start_of(self.keeper),
            boot: boot(),
        };
        let begun = std::fs::read_dir(self.home.folder().join(LAUNCHING));
        let begun = begun.expect("the launch is kept").next();
        let begun = std::fs::read(begun.expect("one").expect("a file").path());
        let begun = serde_json::from_slice::<Launching>(&begun.expect("the launch"));
        let begun = begun.expect("it reads").event;
        let name = uuid::Uuid::from_bytes(*begun.as_bytes());
        let place = self.folder.join("starts");
        std::fs::create_dir_all(&place).expect("the folder of the starts");
        let own = serde_json::to_vec(&own).expect("JSON");
        let own = if is_cut { &own[..own.len() / 2] } else { &own };
        std::fs::write(place.join(format!("{name}.keeper")), own).expect("who it is");
        std::fs::write(place.join(format!("{name}.taken")), "").expect("its claim");
        place
    }

    /// The next daemon starts its part.
    fn starts_again(&self) -> Launched {
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(self.home.folder()), &self.kit, &taken);
        Standing::named(&again, None);
        self.daemon.start(&mut again);
        again
    }

    /// The ends of the session of Hive's process, past that of the terminal where the person had it before.
    fn ends(&self, what: What) -> Vec<String> {
        ends(&self.daemon).split_off(usize::from(what == What::Return))
    }

    /// The harness of the session, by the record of its keeper, once the system says that it runs.
    fn runs(&self) -> u32 {
        let mut harness = None;
        self.daemon.within("its harness runs", || {
            let tree = std::fs::read(self.folder.join(TREE)).ok();
            let tree = tree.and_then(|tree| serde_json::from_slice::<Record>(&tree).ok());
            harness = tree.map(|tree| tree.harness);
            harness.is_some_and(|harness| orphan::runs(harness) == Ok(true))
        });
        harness.expect("its process")
    }

    /// The person sends the session a prompt.
    fn prompts(&self, again: &Launched) -> Result<(), String> {
        let asked = (self.daemon).ask(again, "sessions.prompt", Some(self.session), &text("Done?"));
        asked.map(|_| ()).map_err(|answer| words(&answer))
    }

    /// Hive goes on with it once more, with one process that takes the words of the person.
    fn goes_on_once_more(&self, again: &Launched, before: usize) {
        let stood = Stood {
            session: self.session,
            ..closed_in(&Daemon::new(self.home.folder()), self.home.folder())
        };
        self.daemon.within("the person gets through", || {
            let asked = goes_on(again, &stood, &person(), None);
            asked.is_ok_and(|asked| record(&self.daemon, asked).is_ok())
        });
        self.runs();
        self.daemon.within("its harness says so", || {
            starts(&self.kit) == (before + 1, 0)
        });
    }
}

/// The keeper comes up once the next daemon said that the start never began. It ends, and leaves no harness and nothing
/// that a later start takes for a session. The log has one end of it, and Hive can go on with a session of the person.
#[test]
fn a_keeper_that_comes_after_the_next_daemon_begins_nothing() {
    for what in [What::Return, What::Launch] {
        let left = Left::by(what, Place::BeforeItsStart);
        let again = left.starts_again();
        left.daemon
            .within("its end is recorded", || !left.ends(what).is_empty());
        left.daemon
            .within("the session is let go", || again.held().is_empty());
        assert_eq!(
            orphan::runs(left.keeper),
            Ok(true),
            "the premise of {what:?}"
        );
        left.held.goes_on();
        assert!(gone_within(left.keeper), "{what:?}: {CLAIM}");
        for name in [STREAM, REACH, TREE, ERRORS, KEPT] {
            assert!(
                !left.folder.join(name).exists(),
                "{what:?}: {name}: {CLAIM}"
            );
        }
        assert_eq!(starts(&left.kit), (0, 0), "{what:?}: {CLAIM}");
        assert_eq!(left.ends(what), ["lost"], "{what:?}: {CLAIM}");
        if what == What::Return {
            left.goes_on_once_more(&again, 0);
            assert_eq!(left.ends(what), ["lost"], "{CLAIM}");
        }
    }
}

/// The keeper took its start, and the next daemon finds it on its way. It is waited for and not taken for gone: no end is
/// written and no other process starts. Once it is there, the session has the one process, and as its words went with the
/// daemon that had them, that one is ended, once.
#[test]
fn a_keeper_that_is_on_its_way_is_waited_for() {
    for what in [What::Return, What::Launch] {
        let mut left = Left::by(what, Place::BeforeItsReach);
        // The daemon asks again as the test moves it, so that the process is seen before it is ended.
        let clock = from_now_on();
        left.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let again = left.starts_again();
        left.waits_for_it(&again, what);
        left.held.goes_on();
        let harness = left.runs();
        left.daemon.within("its harness says so", || {
            let (resumed, anew) = starts(&left.kit);
            resumed + anew == 1
        });
        assert_eq!(left.ends(what), Vec::<String>::new(), "{what:?}: {CLAIM}");
        let second = hive_core::time::Duration::from_millis(1_000).expect("a duration");
        left.daemon.within("its end is recorded", || {
            clock.advance(second);
            !left.ends(what).is_empty()
        });
        // The part holds it as one that ended by itself, until a next start or a next process.
        left.daemon.within("nothing of its process is left", || {
            clock.advance(second);
            [REACH, TREE]
                .iter()
                .all(|name| !left.folder.join(name).exists())
        });
        for process in [left.keeper, harness] {
            assert!(gone_within(process), "{what:?}: {process} runs on: {CLAIM}");
        }
        let (resumed, anew) = starts(&left.kit);
        assert_eq!(resumed + anew, 1, "{what:?}: {CLAIM}");
        assert_eq!(left.ends(what), ["lost"], "{what:?}: {CLAIM}");
        if what == What::Return {
            left.goes_on_once_more(&again, 1);
            left.prompts(&again).expect("it takes prompts");
        }
    }
}

/// A keeper that took its start and died on its way holds nothing up, whether the next daemon found it running or not, and
/// whether it had made its stream or not: the session gets its end, once, and Hive can go on with one of the person.
#[test]
fn a_keeper_that_died_on_its_way_holds_nothing_up() {
    for what in [What::Return, What::Launch] {
        for (was_found, place) in [
            (true, Place::BeforeItsReach),
            (false, Place::BeforeItsReach),
            (true, Place::BeforeItsStart),
        ] {
            let left = Left::by(what, place);
            if place == Place::BeforeItsStart {
                left.took(false);
            }
            let dies = || {
                orphan::kill(left.keeper);
                assert!(gone_within(left.keeper), "it is killed");
            };
            if !was_found {
                dies();
            }
            let again = left.starts_again();
            if was_found {
                left.waits_for_it(&again, what);
                dies();
            }
            left.daemon
                .within("its end is recorded", || !left.ends(what).is_empty());
            left.daemon
                .within("the session is let go", || again.held().is_empty());
            assert_eq!(starts(&left.kit), (0, 0), "{what:?}: {CLAIM}");
            if what == What::Return {
                left.goes_on_once_more(&again, 0);
            }
            assert_eq!(left.ends(what), ["lost"], "{what:?}: {CLAIM}");
        }
    }
}

impl Left {
    /// The next daemon, whose part is `again`, asked the keeper, which waits. It holds the session and wrote no end of it, and
    /// lets no other process start on it.
    fn waits_for_it(&self, again: &Launched, what: What) {
        self.daemon.within("the keeper is asked", || {
            self.daemon
                .diagnosed()
                .contains("the keeper has only begun")
        });
        assert_eq!(again.held(), [self.session], "{what:?}: {CLAIM}");
        assert_eq!(self.ends(what), Vec::<String>::new(), "{what:?}: {CLAIM}");
        // It would go in ahead of the words that went with the daemon, or in their place.
        let refused = self.prompts(again).expect_err("a prompt goes in");
        assert!(refused.contains("is still starting a process"), "{refused}");
        if what == What::Return {
            let stood = closed_in(&Daemon::new(self.home.folder()), self.home.folder());
            let asked = goes_on(again, &stood, &person(), None);
            let asked = asked.map_err(|answer| words(&answer));
            let refused = asked.and_then(|asked| record(&self.daemon, asked));
            let refused = refused.expect_err("another process starts");
            assert!(refused.contains("is still starting a process"), "{refused}");
        }
        assert_eq!(starts(&self.kit), (0, 0), "{what:?}: {CLAIM}");
    }
}

/// The keeper took its start and died before it wrote anything of the session, as where the computer went off. What names it
/// is whole then, or cut where the disk lost its end. Neither holds the session up, and nothing of it is left.
#[test]
fn a_keeper_that_died_right_behind_its_claim_holds_nothing_up() {
    for what in [What::Return, What::Launch] {
        for is_cut in [false, true] {
            let left = Left::by(what, Place::BeforeItsStart);
            let place = left.took(is_cut);
            orphan::kill(left.keeper);
            assert!(gone_within(left.keeper), "it is killed");
            let again = left.starts_again();
            left.daemon
                .within("its end is recorded", || !left.ends(what).is_empty());
            left.daemon
                .within("the session is let go", || again.held().is_empty());
            let files = std::fs::read_dir(&place).expect("the folder").count();
            assert_eq!(files, 0, "{what:?}, {is_cut}: {CLAIM}");
            assert_eq!(starts(&left.kit), (0, 0), "{what:?}: {CLAIM}");
            if what == What::Return {
                left.goes_on_once_more(&again, 0);
            }
            assert_eq!(left.ends(what), ["lost"], "{what:?}: {CLAIM}");
        }
    }
}

/// Where the system does not let the next daemon call a start off, its keeper may come still. The session is held and gets no
/// end, and nothing else starts on it or goes in, until the start is called off, which is tried again. The keeper begins
/// nothing then.
#[test]
fn a_start_that_cannot_be_called_off_is_tried_again() {
    for what in [What::Return, What::Launch] {
        for how in ["a file in its place", "nothing is written there"] {
            let left = Left::by(what, Place::BeforeItsStart);
            let place = left.folder.join("starts");
            if how == "a file in its place" {
                std::fs::write(&place, "").expect("a file");
            } else if !shut(&place) {
                continue;
            }
            let again = left.starts_again();
            left.daemon.within("it is tried again", || {
                let said = left.daemon.diagnosed();
                said.contains("does not let it be called off") && said.contains("it is tried again")
            });
            left.daemon.within("the part looked at it", || {
                let said = left.daemon.diagnosed();
                said.contains("did not answer") || !again.held().contains(&left.session)
            });
            let case = format!("{what:?}, {how}: {CLAIM}");
            assert_eq!(again.held(), [left.session], "{case}");
            assert_eq!(left.ends(what), Vec::<String>::new(), "{case}");
            assert!(left.prompts(&again).is_err(), "{case}");
            if what == What::Return {
                let stood = closed_in(&Daemon::new(left.home.folder()), left.home.folder());
                let asked = goes_on(&again, &stood, &person(), None);
                let asked = asked.map_err(|answer| words(&answer));
                let refused = asked.and_then(|asked| record(&left.daemon, asked));
                let refused = refused.expect_err("another process starts");
                assert!(refused.contains("is still starting a process"), "{refused}");
            }
            let is_stopped = what == What::Launch;
            if is_stopped {
                let nothing = serde_json::json!({});
                let asked =
                    (left.daemon).ask(&again, "sessions.stop", Some(left.session), &nothing);
                asked.unwrap_or_else(|answer| panic!("{case}: {}", words(&answer)));
                left.daemon.within("the stop waits for it", || {
                    (left.daemon.diagnosed())
                        .contains("is not done yet: a keeper of it may begin still")
                });
                // The stop is the record of its end. Hive lets go of the session once it is carried out.
                assert_eq!(left.ends(what), ["stopped"], "{case}");
                assert_eq!(again.held(), [left.session], "{case}");
            }
            if how == "a file in its place" {
                std::fs::remove_file(&place).expect("the file goes");
            } else {
                opened(&place);
            }
            left.daemon
                .within("its end is recorded", || !left.ends(what).is_empty());
            left.daemon
                .within("the session is let go", || again.held().is_empty());
            assert_eq!(orphan::runs(left.keeper), Ok(true), "the premise");
            left.held.goes_on();
            assert!(gone_within(left.keeper), "{case}");
            assert_eq!(starts(&left.kit), (0, 0), "{case}");
            if what == What::Return {
                left.goes_on_once_more(&again, 0);
            }
            let end = if is_stopped { "stopped" } else { "lost" };
            assert_eq!(left.ends(what), [end], "{case}");
        }
    }
}

/// Makes the folder `place`, in which the system lets nobody write. False where it has no such thing, or lets this user all
/// the same.
#[cfg(unix)]
fn shut(place: &Path) -> bool {
    std::fs::create_dir_all(place).expect("the folder");
    std::fs::set_permissions(place, std::fs::Permissions::from_mode(0o500)).expect("its mode");
    std::fs::write(place.join("one"), "").is_err()
}

#[cfg(not(unix))]
fn shut(_: &Path) -> bool {
    false
}

/// The same folder takes files again.
#[cfg(unix)]
fn opened(place: &Path) {
    std::fs::set_permissions(place, std::fs::Permissions::from_mode(0o700)).expect("its mode");
}

#[cfg(not(unix))]
fn opened(_: &Path) {}

/// A keeper that hangs on its way is waited for as long as the daemon waits that starts one, and is ended then, before it
/// starts a harness: within the two minutes that the person is told. The session gets its end, once, and Hive can go on with one of the person.
#[test]
fn a_keeper_that_hangs_on_its_way_is_ended_after_a_minute() {
    for what in [What::Return, What::Launch] {
        let mut left = Left::by(what, Place::BeforeItsReach);
        let clock = from_now_on();
        left.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let again = left.starts_again();
        left.waits_for_it(&again, what);
        let by = |millis| hive_core::time::Duration::from_millis(millis).expect("a duration");
        let asks = || {
            let said = left.daemon.diagnosed();
            said.matches("the keeper has only begun").count()
        };
        let before = asks();
        clock.advance(by(59_000));
        left.daemon.within("it is asked again", || asks() > before);
        assert_eq!(orphan::runs(left.keeper), Ok(true), "{what:?}: {CLAIM}");
        assert_eq!(left.ends(what), Vec::<String>::new(), "{what:?}: {CLAIM}");
        clock.advance(by(61_000));
        left.daemon.within("it is ended within two minutes", || {
            orphan::runs(left.keeper) == Ok(false)
        });
        left.daemon.within("its end is recorded", || {
            clock.advance(by(1_000));
            !left.ends(what).is_empty()
        });
        left.daemon.within("the session is let go", || {
            clock.advance(by(1_000));
            again.held().is_empty()
        });
        let said = left.daemon.diagnosed();
        let ended = said.matches("did not say within 60 s where it is reached");
        assert_eq!(ended.count(), 1, "{said}");
        assert_eq!(starts(&left.kit), (0, 0), "{what:?}: {CLAIM}");
        let files = std::fs::read_dir(left.folder.join("starts")).expect("the folder");
        assert_eq!(files.count(), 0, "{what:?}: {CLAIM}");
        if what == What::Return {
            left.goes_on_once_more(&again, 0);
        }
        assert_eq!(left.ends(what), ["lost"], "{what:?}: {CLAIM}");
    }
}

/// The keeper comes up once the next daemon went on with the session by another process, which stands in the same folder.
/// What took its start from it outlives what the next process took out of the folder, and it touches no file of that one.
#[test]
fn a_keeper_that_comes_beside_the_next_process_leaves_it_alone() {
    let left = Left::by(What::Return, Place::BeforeItsStart);
    assert!(left.folder.ends_with(OWN), "{}", left.folder.display());
    let again = left.starts_again();
    left.goes_on_once_more(&again, 0);
    let files = || {
        [REACH, TREE, STREAM, ARRIVED, ERRORS, KEPT].map(|name| {
            let bytes = std::fs::read(left.folder.join(name));
            (name, bytes.expect("a file of the process that runs"))
        })
    };
    let before = files();
    assert_eq!(orphan::runs(left.keeper), Ok(true), "the premise");
    left.held.goes_on();
    assert!(gone_within(left.keeper), "{CLAIM}");
    assert!(
        files() == before,
        "a file of the other process changed: {CLAIM}"
    );
    assert_eq!(starts(&left.kit), (1, 0), "{CLAIM}");
    assert_eq!(again.held(), [left.session], "{CLAIM}");
    assert_eq!(left.ends(What::Return), ["lost"], "{CLAIM}");
}
