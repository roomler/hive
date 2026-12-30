//! The end of a launched session that never started.
//!
//! A harness that refuses an option, a setting or a login takes its brief and ends by itself a moment later, before
//! any hook of it ran. The log then holds an end of the session and no start, and nothing else says that its run is
//! over: the tree closes a run after the last of its sessions, and holds no session that never started. So a thread
//! of its own ([`Unstarted::run`]) looks at each such end that the part wrote or found. It records the end
//! `not_started` of the run that the launch opened, by nobody and at the time of the end of the session, and says
//! once in the daemon's log how the harness ended and in which files its words stand. It never says the words: they
//! may hold anything.
//!
//! The end of a run that Hive made stands for good, whatever its sessions do. So it is recorded only where nothing
//! says that the session started: no start and no other event of the harness stands in the log, its stream holds no
//! first line of a session (`stream::init_version`), no hook of it lies in the spool, and none waits for its folder
//! (`waits.rs`). While one of the last two does, the end is looked at again after a pause that grows to a minute: the
//! start of a session that ran while no daemon did reaches the log only then. A hook goes from the spool to those that
//! wait for its folder, and from there to the log, and is written to the next before it leaves the last. They are looked
//! at in that order, so that one that moves meanwhile is found.
//!
//! The stop of a person stands in the log before it is carried out, and a harness that runs may still start. So an end
//! that no keeper told is looked at again until the harness is gone. Once it is gone, no hook of the session runs that
//! could still come.
//!
//! A run that the launch joined goes on, and so does one that another session joined, or that has an end already.
//!
//! Each start of the part looks at the folder of every session that Hive launched. So an end that a daemon killed in
//! between left alone, or one from before the part looked at any, is settled then, and nobody has to do anything.
//!
//! Two may tell of one end: the launch that failed, and what follows the keeper of its session. The one that only found
//! the end may be first, and the end of the run is then written before the one that wrote that of the session tells of
//! it. So the thread keeps the sessions that it said.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, OnceLock};

use hive_adapter::IdScope;
use hive_claude::launch::stream;
use hive_core::clock::Clock;
use hive_core::event::{Data, EventFields, EventId, ReadEvent, Source, run};
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId};
use hive_core::spine::{EndCause, RunOutcome};
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, ReadError, Reader, Scope, StoreError};

use super::commands::text_of;
use super::keeper::{ERRORS, STREAM};
use super::part::{Found, Shared, absent, each_event, folders_in, harness_in, until_done};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::served::Write;
use crate::daemon::spool::{self, SPOOL};

/// The folder of the sessions that wait for their folder, in that of their harness in the spool (`waits.rs`).
const WAITS: &str = "waits";

/// How many events of a session one read of the log takes. A start stands among the first.
const EVENTS_PAGE: NonZeroUsize = NonZeroUsize::new(64).expect("not zero");

/// The end of a session of which the log holds no start, as the part found it.
pub(super) struct Ended {
    /// Hive's id of the session.
    pub(super) session: SessionId,
    /// The session's own folder.
    pub(super) folder: PathBuf,
    /// The exit code of its harness, where its keeper told one.
    pub(super) code: Option<i32>,
    /// Whether the part wrote that end just now, so that nobody said it before.
    pub(super) wrote: bool,
    /// Whether its launch failed, so that the session never had its brief. It did no work then, although its harness may
    /// have written the first line of its stream.
    pub(super) failed: bool,
}

/// What settles the ends of the sessions that never started.
pub(super) struct Unstarted {
    pub(super) shared: Arc<Shared>,
    pub(super) writer: Arc<dyn Write>,
    pub(super) reader: Box<dyn Reader>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) diagnostics: Diagnostics,
    pub(super) open: Arc<AtomicBool>,
    /// The home.
    pub(super) home: PathBuf,
    /// The folder of the sessions in it.
    pub(super) sessions: PathBuf,
}

/// What the log says of a session that Hive launched.
#[derive(Default)]
struct Told {
    /// Its launch.
    launch: Option<Launched>,
    /// Whether anything says that it started.
    started: bool,
    /// Its last end, where Hive did not take it back: how it ended, and when.
    ended: Option<(EndCause, Timestamp)>,
}

/// The launch of a session, as its record says it.
#[derive(Clone, Copy)]
struct Launched {
    node: NodeId,
    run: Option<RunId>,
    agent: Option<AgentId>,
    at: Timestamp,
}

impl Told {
    /// What the log says of the session `session`, read until something says that it started.
    fn of(log: &dyn Reader, session: SessionId) -> Result<Self, ReadError> {
        let (mut told, mut after) = (Self::default(), None);
        loop {
            let page = log.read(&Scope::Session(session), after.as_ref(), EVENTS_PAGE)?;
            (page.entries.iter())
                .filter_map(Entry::event)
                .for_each(|stored| told.takes(&stored.event));
            if told.started || !page.more || page.until.is_none() || page.until == after {
                return Ok(told);
            }
            after = page.until;
        }
    }

    /// Takes what the next event of the session says.
    fn takes(&mut self, event: &ReadEvent) {
        let ReadEvent::Read(event) = event else {
            // An event of a later build may say that it started.
            self.started = true;
            return;
        };
        match &event.data {
            Data::SessionLaunched(_) => {
                self.launch = Some(Launched {
                    node: event.node,
                    run: event.run,
                    agent: event.agent,
                    at: event.at,
                });
            }
            Data::SessionEnded(end) => self.ended = Some((end.cause, event.at)),
            // Hive takes an end back so where the harness ran on after a stop.
            Data::SessionResumed(_) if event.source == Source::Hive => self.ended = None,
            // Hive says so of a session whose harness told of it before its start came.
            Data::SessionMet(_) => self.started = true,
            // Its start, and whatever else the harness says of a session that runs.
            _ => self.started |= event.source != Source::Hive,
        }
    }

    /// The launch and the end of the session, where it ended and nothing says that it started.
    fn unstarted(&self) -> Option<(Launched, (EndCause, Timestamp))> {
        self.launch.zip(self.ended).filter(|_| !self.started)
    }
}

/// Whether a hook of the session `session` of the harness `harness`, which that names `harness_id`, lies in the spool of
/// `home`, or waits there for its folder ([`Unstarted::waits`]). `between` runs between the two looks: a test has a hook
/// move there.
pub(super) fn waits_in(
    home: &Path,
    harness: &str,
    session: SessionId,
    harness_id: &ExternalId,
    between: impl FnOnce(),
) -> io::Result<bool> {
    let of_harness = home.join(SPOOL).join(harness);
    let (hooks, closed) = spool::waiting_beside(home)?;
    if closed.contains(&of_harness) {
        return Ok(true);
    }
    let named = harness_id.as_str().as_bytes();
    for hook in hooks.iter().filter(|hook| hook.harness == harness) {
        match spool::read(hook) {
            Ok(body) if !body.windows(named.len()).any(|part| part == named) => {}
            // One that never reads says nothing of any session.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {}
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Ok(_) | Err(_) => return Ok(true),
        }
    }
    between();
    Ok(!absent(&inputs_of(&of_harness, session)))
}

/// Whether `event` of a session says that it works or may do so: a prompt, whatever belongs to a turn, and what this build
/// does not read. Its launch, its start and its end say nothing of it.
pub(super) fn works(event: &ReadEvent) -> bool {
    match event {
        ReadEvent::Read(event) => {
            event.turn.is_some() || matches!(event.data, Data::SessionPrompted(_))
        }
        ReadEvent::Unread(_) => true,
    }
}

/// Whether the run `run` is over by the end of the session `session` that `launch` launched: the launch opened it, no
/// other session and no other agent came into it, and it has no end.
fn is_over_with(
    log: &dyn Reader,
    run: RunId,
    session: SessionId,
    launch: Launched,
) -> Result<bool, ReadError> {
    let (mut opened, mut goes_on) = (false, false);
    each_event(log, &Scope::Run(run), &mut |event| {
        // The start of a run and the launch that opened it are of one record. A session that continues another one is
        // launched into the run of that, which began before.
        opened |= matches!(event.data, Data::RunStarted(_)) && event.at == launch.at;
        goes_on |= matches!(event.data, Data::RunEnded(_))
            || event.session.is_some_and(|other| other != session)
            || (matches!(event.data, Data::AgentStarted(_)) && event.agent != launch.agent);
    })?;
    Ok(opened && !goes_on)
}

impl Unstarted {
    /// Settles each session of the home whose end nobody settled, and then each that `told` gives, until it gives none
    /// as the part shuts.
    pub(super) fn run(&self, told: &Receiver<Option<Ended>>) {
        // Where the folder does not list, the part did not start.
        let folders = folders_in(&self.sessions).unwrap_or_default();
        let before = folders.into_iter().filter_map(|folder| {
            let session = self.session_in(&folder)?;
            // Of nearly every session the log says at once that it started.
            let told = Told::of(&*self.reader, session);
            if told.is_ok_and(|told| told.unstarted().is_none()) {
                return None;
            }
            Some(Ended {
                session,
                folder,
                code: None,
                wrote: false,
                failed: false,
            })
        });
        let said = RefCell::new(BTreeSet::new());
        let settled = |ended: &Ended| self.settled(ended, &said);
        until_done(
            told,
            before.collect(),
            &*self.clock,
            settled,
            |ended, why| {
                self.diagnostics.say(format!(
                "launched: the session {} ended, and it is not known yet whether it had started ({why}); it is looked at again",
                ended.session
            ));
            },
        );
    }

    /// The session whose folder is `folder`, by the id of its harness, which names the folder.
    fn session_in(&self, folder: &Path) -> Option<SessionId> {
        let declaration = &self.shared.given.declaration;
        // An id that holds on one node alone names no session without the node.
        (declaration.session_ids == IdScope::Everywhere).then_some(())?;
        let harness_id = id_in(folder)?;
        Some(SessionId::derived(&declaration.harness, None, &harness_id))
    }

    /// Settles the end `ended`, and says whether nothing is left to do of it: false where its harness may run on, or a
    /// hook of the session is still to reach the log. `said` holds the sessions that this start of the part said.
    ///
    /// # Errors
    ///
    /// Why it is not known whether the session started, or why the end of its run is not recorded.
    fn settled(&self, ended: &Ended, said: &RefCell<BTreeSet<SessionId>>) -> Result<bool, String> {
        if !self.open.load(Ordering::SeqCst) {
            return Ok(true);
        }
        let Some(harness_id) = id_in(&ended.folder) else {
            return Ok(true);
        };
        if ended.code.is_none() && harness_in(&ended.folder) != Found::Gone {
            return Ok(false);
        }
        let began = !ended.failed
            && began(&ended.folder, &harness_id)
                .map_err(|error| format!("its stream does not read: {error}"))?;
        if began {
            return Ok(true);
        }
        let waits = self.waits(ended.session, &harness_id);
        if waits.map_err(|error| format!("the spool does not read: {error}"))? {
            return Ok(false);
        }
        let Some((cause, over)) = self.ends_the_run(ended.session)? else {
            return Ok(true);
        };
        // Said where this start of the part wrote the end of the session or that of its run, by the first that tells.
        if (ended.wrote || over) && said.borrow_mut().insert(ended.session) {
            let how = how(cause, ended.code);
            let words = words_in(&ended.folder);
            let run = if over {
                " Its run ends as not started."
            } else {
                ""
            };
            self.diagnostics.say(format!(
                "launched: the session {} ended before it started: {how}. {words}{run}",
                ended.session
            ));
        }
        Ok(true)
    }

    /// Whether a hook of the session `session`, which its harness names `harness_id`, lies in the spool, or waits for
    /// its folder. A hook that moves meanwhile is one that lies there: the spool comes first, which it leaves only once it
    /// waits or stands in the log.
    fn waits(&self, session: SessionId, harness_id: &ExternalId) -> io::Result<bool> {
        let harness = self.shared.given.declaration.harness.as_str();
        waits_in(&self.home, harness, session, harness_id, || {})
    }

    /// Records the end of the run that the launch of the session `session` opened, where that is over by the end of the
    /// session. It gives how the session ended, and whether it recorded the end of the run, or `None` where the
    /// log says that the session started or runs. The job looks for all of it, so that nothing is recorded between the
    /// look and the end.
    fn ends_the_run(&self, session: SessionId) -> Result<Option<(EndCause, bool)>, String> {
        let now = self.clock.now();
        let random = (self.shared.given.entropy.draw())
            .map_err(|_| "the system gave no randomness for an id".to_owned())?;
        let found = Arc::new(OnceLock::new());
        let finds = Arc::clone(&found);
        let written = self.writer.write(Box::new(move |writing| {
            let mut read = Ok(None);
            writing.view(&mut |log| {
                read = Told::of(log, session).and_then(|told| {
                    let Some((launch, (cause, at))) = told.unstarted() else {
                        return Ok(None);
                    };
                    let over = match launch.run {
                        Some(run) => is_over_with(log, run, session, launch)?,
                        None => false,
                    };
                    Ok(Some((launch, cause, at, over)))
                });
            });
            let read =
                read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
            let Some((launch, cause, at, over)) = read else {
                return Ok(());
            };
            if over {
                let end = EventFields {
                    id: EventId::new(now, random),
                    at,
                    node: launch.node,
                    source: Source::Hive,
                    run: launch.run,
                    agent: None,
                    session: None,
                    turn: None,
                    actor: None,
                    data: Data::RunEnded(run::Ended {
                        outcome: RunOutcome::NotStarted,
                    }),
                };
                writing.writer().append(vec![text_of(end)?])?;
            }
            let _ = finds.set((cause, over));
            Ok(())
        }));
        written.map_err(|error| format!("the end of its run is not recorded: {error}"))?;
        Ok(found.get().copied())
    }
}

/// Where the inputs of the session `session` lie while it waits for its folder, in the folder `of_harness` of the
/// spool.
fn inputs_of(of_harness: &Path, session: SessionId) -> PathBuf {
    of_harness.join(WAITS).join(format!("{session}.log"))
}

/// The id of the harness for the session whose folder is `folder`.
fn id_in(folder: &Path) -> Option<ExternalId> {
    ExternalId::from_reported(folder.file_name()?.to_str()?).ok()
}

/// Whether the stream in `folder` holds the first line of the session that its harness names `harness_id`.
fn began(folder: &Path, harness_id: &ExternalId) -> io::Result<bool> {
    holds(folder, |line| {
        stream::init_version(line, harness_id).is_some()
    })
}

/// Why the session whose folder is `folder` works or may do so, by its stream: that holds a line of a turn
/// (`stream::is_work`), or does not read.
pub(super) fn at_work_in(folder: &Path) -> Option<String> {
    match holds(folder, stream::is_work) {
        Ok(false) => None,
        Ok(true) => Some("its stream holds a turn, or a line that does not read".into()),
        Err(error) => Some(format!("its stream does not read ({error})")),
    }
}

/// Whether the stream in `folder` holds a line that is `one`. One that is not there holds none.
fn holds(folder: &Path, one: impl Fn(&[u8]) -> bool) -> io::Result<bool> {
    let stream = match fs::File::open(folder.join(STREAM)) {
        Ok(stream) => stream,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    for line in io::BufRead::split(io::BufReader::new(stream), b'\n') {
        if one(&line?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How a session ended before it started, by the cause of its end and by the exit code of its harness, where its keeper
/// told one.
fn how(cause: EndCause, code: Option<i32>) -> String {
    let harness = match code {
        Some(signal @ ..0) if cfg!(unix) => {
            format!("the signal {} ended its harness", signal.unsigned_abs())
        }
        Some(code) => format!("its harness ended with the exit code {code}"),
        None => match cause {
            EndCause::Closed {} => "its harness ended with the exit code 0".into(),
            EndCause::Crashed {} => "its harness ended with an exit code that is not 0".into(),
            EndCause::Killed {} => "a signal ended its harness".into(),
            EndCause::Stopped {} => return "it was stopped".into(),
            EndCause::Lost {} | EndCause::Rotated {} => {
                "its harness is gone, and nothing says how it ended".into()
            }
        },
    };
    match cause {
        EndCause::Stopped {} => format!("it was stopped, and {harness}"),
        _ => harness,
    }
}

/// Where the words of the harness of the session in `folder` stand: what it wrote on its standard error, and on its
/// standard output, where a harness may say as well why it does not start.
pub(super) fn words_in(folder: &Path) -> String {
    let wrote = |name: &&str| fs::metadata(folder.join(name)).is_ok_and(|file| file.len() > 0);
    let files: Vec<String> = [ERRORS, STREAM]
        .iter()
        .filter(|name| wrote(name))
        .map(|name| folder.join(name).display().to_string())
        .collect();
    if files.is_empty() {
        "The harness wrote nothing.".into()
    } else {
        format!(
            "What the harness wrote stands in {}.",
            files.join(" and in ")
        )
    }
}

#[cfg(test)]
mod tests {
    use hive_core::body::BodyRef;
    use hive_core::event::{Event, session, turn};
    use hive_core::id::{RANDOM_BYTES, TurnId};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::inbox::WITHHELD;
    use crate::daemon::spool::Note;
    use crate::daemon::stamp::{SEED_BYTES, Stamp};
    use crate::daemon::waits::{BOUNDS, Input, Kind, Said, Waits};

    /// What says that a session started may lie in a folder of the spool that the system does not let the daemon list now.
    #[test]
    fn a_folder_of_the_spool_that_does_not_open_may_hold_a_hook_of_the_session() {
        let home = Home::new("unstarted-closed").expect("a folder");
        let harness = hive_claude::adapter::harness();
        let harness_id = ExternalId::from_reported("orchard").expect("an id");
        let session = SessionId::derived(&harness, None, &harness_id);
        let of_harness = home.folder().join(SPOOL).join(harness.as_str());
        fs::create_dir_all(&of_harness).expect("the folder of the harness");
        let waits = || waits_in(home.folder(), harness.as_str(), session, &harness_id, || {});
        assert!(!waits().expect("the spool reads"), "it holds nothing");
        let closed = spool::testing::closed(&of_harness);
        assert!(waits().expect("the spool reads"), "nobody knows it");
        drop(closed);
        // One that lets the daemon in and does not say what it holds: no file of it is found by its name alone.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let rights = |mode| {
                let rights = fs::Permissions::from_mode(mode);
                fs::set_permissions(&of_harness, rights).expect("the rights of the folder");
            };
            rights(0o300);
            assert!(waits().expect("the spool reads"), "nobody knows it");
            rights(0o700);
        }
        assert!(!waits().expect("the spool reads"), "it holds nothing");
    }

    /// A hook that goes from the spool to those that wait for its folder between the two looks is found: the place that
    /// it leaves is looked at first.
    #[test]
    fn a_hook_that_moves_between_the_two_looks_is_found() {
        let home = Home::new("unstarted-moves").expect("a folder");
        let harness = hive_claude::adapter::harness();
        let harness_id = ExternalId::from_reported("orchard").expect("an id");
        let session = SessionId::derived(&harness, None, &harness_id);
        let of_harness = home.folder().join(SPOOL).join(harness.as_str());
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let seed = [4; SEED_BYTES];
        let body = br#"{"session_id":"orchard"}"#;
        let stamp = Stamp { at, seed };
        spool::keep(home.folder(), harness.as_str(), &stamp, body, &spool::BOUND)
            .expect("the hook waits in the spool");
        let moves = || {
            let to = inputs_of(&of_harness, session);
            fs::create_dir_all(to.parent().expect("a folder")).expect("the folder of the waits");
            fs::write(to, "one").expect("it waits for its folder");
            for file in fs::read_dir(&of_harness).expect("the spool").flatten() {
                if file.path().is_file() {
                    fs::remove_file(file.path()).expect("it leaves the spool");
                }
            }
        };
        let waits = |moves: &dyn Fn()| {
            waits_in(home.folder(), harness.as_str(), session, &harness_id, moves)
                .expect("the spool reads")
        };
        assert!(waits(&moves), "it is in one of the two");
        moves();
        assert!(waits(&|| {}), "it waits for its folder");
        let (hooks, _) = spool::waiting_beside(home.folder()).expect("the spool reads");
        assert!(hooks.is_empty(), "it left the spool");
    }

    /// What the log says names how the harness ended: by the code that its keeper told, and otherwise by the cause of
    /// the end.
    #[test]
    fn the_words_name_how_the_harness_ended() {
        let (closed, crashed) = (EndCause::Closed {}, EndCause::Crashed {});
        for (cause, code, words) in [
            (closed, Some(0), "its harness ended with the exit code 0"),
            (crashed, Some(3), "its harness ended with the exit code 3"),
            (closed, None, "its harness ended with the exit code 0"),
            (
                crashed,
                None,
                "its harness ended with an exit code that is not 0",
            ),
            (EndCause::Killed {}, None, "a signal ended its harness"),
            (
                EndCause::Lost {},
                None,
                "its harness is gone, and nothing says how it ended",
            ),
            (EndCause::Stopped {}, None, "it was stopped"),
            (
                EndCause::Stopped {},
                Some(3),
                "it was stopped, and its harness ended with the exit code 3",
            ),
        ] {
            assert_eq!(how(cause, code), words);
        }
        let by_signal = how(EndCause::Killed {}, Some(-9));
        let words = if cfg!(unix) {
            "the signal 9 ended its harness"
        } else {
            "its harness ended with the exit code -9"
        };
        assert_eq!(by_signal, words);
    }

    /// Any word of its harness says that a session started, as its start is one, and so does any event that this build
    /// does not read. The record of its launch, that of its end and what Hive itself did do not.
    #[test]
    fn a_session_of_which_its_harness_said_anything_started() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let harness = hive_claude::adapter::harness();
        let harness_id = ExternalId::from_reported("orchard").expect("an id");
        let session = SessionId::derived(&harness, None, &harness_id);
        let of_turn = |turn, source, data| {
            let event = Event::new(EventFields {
                id: EventId::new(at, [2; RANDOM_BYTES]),
                at,
                node: NodeId::new(at, [3; RANDOM_BYTES]),
                source,
                run: Some(RunId::new(at, [4; RANDOM_BYTES])),
                agent: Some(AgentId::new(at, [5; RANDOM_BYTES])),
                session: Some(session),
                turn,
                actor: None,
                data,
            });
            ReadEvent::Read(Box::new(event.expect("an event")))
        };
        let says = |source, data| of_turn(None, source, data);
        let launch = says(
            Source::Hive,
            Data::SessionLaunched(session::Launched {
                rotation: None,
                carry: None,
                continues: None,
            }),
        );
        let ends = |source| {
            let (cause, harness_id) = (EndCause::Crashed {}, None);
            says(
                source,
                Data::SessionEnded(session::Ended { cause, harness_id }),
            )
        };
        let resumes = |source| {
            let (rotation, placement) = (None, None);
            says(
                source,
                Data::SessionResumed(session::Resumed {
                    rotation,
                    placement,
                }),
            )
        };
        let met = Data::SessionMet(session::Met {
            harness,
            harness_id,
        });
        let later = serde_json::to_string(&launch).expect("JSON");
        let later = later.replace("session.launched", "session.of_a_later_build");
        let later: ReadEvent = later.parse().expect("the text of an event");
        assert!(matches!(later, ReadEvent::Unread(_)));
        // Of these, no start says that it works, and a session is ended only where nothing does.
        let turn = Some(TurnId::new(at, [6; RANDOM_BYTES]));
        let turn = of_turn(
            turn,
            Source::LaunchStream,
            Data::TurnStarted(turn::Started { harness_id: None }),
        );
        let body = BodyRef::try_from(format!("{WITHHELD}:{}", "ab".repeat(20)));
        let body = body.expect("a reference");
        let prompted = Data::SessionPrompted(session::Prompted::new(None, body));
        for (event, is_work) in [
            (&launch, false),
            (&ends(Source::Hive), false),
            (&resumes(Source::Hook), false),
            (&says(Source::Hive, met.clone()), false),
            (&says(Source::Hive, prompted), true),
            (&turn, true),
            (&later, true),
        ] {
            assert_eq!(works(event), is_work, "{event:?}");
        }
        for (more, is_unstarted) in [
            (vec![], false),
            (vec![ends(Source::Hive)], true),
            (vec![ends(Source::Hive), resumes(Source::Hive)], false),
            (
                vec![
                    ends(Source::Hive),
                    resumes(Source::Hive),
                    ends(Source::Hive),
                ],
                true,
            ),
            (vec![says(Source::Hive, met), ends(Source::Hive)], false),
            (vec![resumes(Source::Hook), ends(Source::Hive)], false),
            (
                vec![ends(Source::Hive), resumes(Source::LaunchStream)],
                false,
            ),
            (vec![later, ends(Source::Hive)], false),
        ] {
            let mut told = Told::default();
            told.takes(&launch);
            more.iter().for_each(|event| told.takes(event));
            assert_eq!(told.unstarted().is_some(), is_unstarted, "{more:?}");
        }
        let mut told = Told::default();
        told.takes(&ends(Source::Hive));
        assert!(told.unstarted().is_none(), "Hive did not launch it");
    }

    /// A stream that says nothing of a turn, or that is not there, is of a session that waits. One that does not read says
    /// nothing of it, so its session may work.
    #[test]
    fn a_stream_with_a_turn_or_that_does_not_read_is_of_a_session_that_may_work() {
        let home = Home::new("launched-at-work").expect("a folder");
        let stream = home.folder().join(STREAM);
        let why = || at_work_in(home.folder());
        assert_eq!(why(), None, "there is none");
        let first = "{\"type\":\"system\",\"subtype\":\"init\"}\n";
        fs::write(&stream, first).expect("a file");
        assert_eq!(why(), None, "the first line alone");
        fs::write(&stream, format!("{first}{{\"type\":\"user\"}}\n")).expect("a file");
        assert!(why().is_some_and(|why| why.contains("holds a turn")));
        fs::remove_file(&stream).expect("the file goes");
        fs::create_dir(&stream).expect("a folder");
        assert!(why().is_some_and(|why| why.contains("does not read (")));
    }

    /// The words name each file in which the harness wrote anything, and no other.
    #[test]
    fn the_words_name_the_files_that_hold_anything() {
        let home = Home::new("launched-words").expect("a folder");
        let of = |name: &str| home.folder().join(name).display().to_string();
        assert_eq!(words_in(home.folder()), "The harness wrote nothing.");
        fs::write(home.folder().join(ERRORS), "").expect("a file");
        assert_eq!(words_in(home.folder()), "The harness wrote nothing.");
        fs::write(home.folder().join(STREAM), "no login\n").expect("a file");
        let stream = format!("What the harness wrote stands in {}.", of(STREAM));
        assert_eq!(words_in(home.folder()), stream);
        fs::write(home.folder().join(ERRORS), "no option\n").expect("a file");
        let both = format!(
            "What the harness wrote stands in {} and in {}.",
            of(ERRORS),
            of(STREAM)
        );
        assert_eq!(words_in(home.folder()), both);
    }

    /// The file of a session that waits for its folder stands where this module looks for it.
    #[test]
    fn a_session_that_waits_for_its_folder_is_found_where_its_inputs_lie() {
        let home = Home::new("launched-waits").expect("a folder");
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; RANDOM_BYTES]);
        let harness = hive_claude::adapter::harness();
        let file = inputs_of(&home.folder().join(SPOOL).join(harness.as_str()), session);
        assert!(absent(&file));
        let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
        let input = Input {
            stamp: Stamp {
                at,
                seed: [4; SEED_BYTES],
            },
            said: Said::of(Kind::Hook, "/work/orchard".into()),
            note: Note::default(),
            body: b"{}".to_vec(),
        };
        waits
            .keep((harness.as_str(), session), &input)
            .expect("the input is kept");
        assert!(!absent(&file), "look at the path in waits.rs");
    }
}
