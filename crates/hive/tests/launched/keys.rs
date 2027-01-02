//! A launch on an account that pays by a key: the key is asked for with the session's whole tree right before the
//! harness starts, it is given once the log holds the record of its use, and where there is none the session does not
//! begin. One whose harness has its key from elsewhere is ended.

use hive::daemon::launched::keys::{KeyOf, Records};
use hive_claude::launch::env::{API_KEY, KeyValue};
use hive_core::event::secret::{Delivery, Used};

use super::unstarted::folder_of;
use super::*;

/// Where the rules are stated.
const RULES: &str = "look at the module doc of crates/hive/src/daemon/launched/keys.rs";

/// A key that no provider made.
const PLANTED: &str = "sk-planted-7d02-orchard";

/// The login of every account is a key.
struct ByKey;

impl Logins for ByKey {
    fn login(&self, _: Option<&AccountRef>) -> io::Result<Login> {
        Ok(Login::Key)
    }
}

/// Why a vault of the tests gives no key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum No {
    /// It is locked.
    Locked,
    /// The log does not take the record of the use.
    Unrecorded,
}

/// The accounts of a daemon with a vault that hands out a key, and keeps what it was asked with.
struct Vault {
    folders: Folders,
    memory: Arc<Memory>,
    asked: Mutex<Vec<(SessionId, RunId, AgentId)>>,
    gives: Result<&'static str, No>,
    /// Whether the writer takes nothing.
    deaf: Arc<AtomicBool>,
}

/// The record of a use in the tree of the session.
fn used(of: &KeyOf<'_>) -> Event {
    Event::new(EventFields {
        id: EventId::new(at(), [61; RANDOM_BYTES]),
        at: at(),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        source: Source::Hive,
        run: Some(of.run),
        agent: Some(of.agent),
        session: Some(of.launch.session),
        turn: None,
        actor: None,
        data: Data::SecretUsed(Used {
            handle: Handle::try_from("vault:orchard/api".to_owned()).expect("a handle"),
            delivery: Delivery::Environment,
            answered: None,
        }),
    })
    .expect("an event of a test")
}

impl Profiles for Vault {
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf> {
        self.folders.profile(placement)
    }

    fn key(&self, of: KeyOf<'_>, records: &Records<'_>) -> io::Result<KeyValue> {
        let named = (of.launch.session, of.run, of.agent);
        self.asked.lock().expect("the list").push(named);
        if self.gives == Err(No::Locked) {
            return Err(io::Error::other("the vault is locked"));
        }
        let deaf = self.gives == Err(No::Unrecorded);
        self.deaf.store(deaf, Ordering::SeqCst);
        let kept = records(&[used(&of)]);
        self.deaf.store(false, Ordering::SeqCst);
        kept?;
        let kinds = self.memory.kinds();
        let is_kept = kinds.iter().any(|kind| kind == "secret.used");
        assert!(is_kept, "the record is not kept yet: {kinds:?}");
        Ok(KeyValue::from(self.gives.unwrap_or(PLANTED)))
    }
}

/// A writer that takes nothing while it is told so.
struct Deaf(Arc<Memory>, Arc<AtomicBool>);

impl Write for Deaf {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if self.1.load(Ordering::SeqCst) {
            return Err(NotWritten::Lost);
        }
        self.0.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.0.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.0.flight()
    }
}

/// A daemon that launched a session on an account that pays by a key, with its part, the session and the vault, which
/// gives this key, or none.
fn launched_by_a_key(
    home: &Home,
    gives: Result<&'static str, No>,
) -> (Daemon, Launched, SessionId, Arc<Vault>) {
    let kit = installed(home.folder());
    let waits = || Step::Await(Awaited::FollowUp);
    let steps = vec![
        Step::Start { resumed_from: None },
        waits(),
        waits(),
        Step::End { exit: 0 },
    ];
    let mut daemon = Daemon::new(home.folder()).with_kit(&kit, steps);
    let deaf = Arc::new(AtomicBool::new(false));
    daemon.writer = Arc::new(Deaf(Arc::clone(&daemon.memory), Arc::clone(&deaf)));
    let vault = Arc::new(Vault {
        folders: Folders(home.folder().to_owned()),
        memory: Arc::clone(&daemon.memory),
        asked: Mutex::default(),
        gives,
        deaf,
    });
    let seams = LaunchSeams {
        logins: Some(Arc::new(ByKey)),
        profile: Some(Arc::clone(&vault) as Arc<dyn Profiles>),
        ..every_seam(home.folder())
    };
    let mut launched = part(seams, &kit, &Arc::new(Taken::default()));
    daemon.start(&mut launched);
    let body = launch_body("Pick the apples.");
    let session = match daemon.ask(&launched, "sessions.launch", None, &body) {
        Ok(session) => session.expect("a launch names its session"),
        Err(answer) => panic!("the launch is refused: {}", answer.status),
    };
    (daemon, launched, session, vault)
}

/// The files below `folder` that hold `text`, by their names.
fn holding(folder: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding(&path, text));
        } else if let Ok(bytes) = std::fs::read(&path)
            && (bytes.windows(text.len())).any(|part| part == text.as_bytes())
        {
            found.push(path.display().to_string());
        }
    }
    found
}

#[test]
fn a_key_is_given_with_the_tree_of_its_session_once_its_use_is_recorded() {
    let home = Home::new("launched-keys").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let (daemon, launched, session, vault) = launched_by_a_key(&home, Ok(PLANTED));
    daemon.within("the session takes its brief", || {
        let folder = kept_folders(home.folder()).remove(&session);
        folder.is_some_and(|folder| stream_lines(&folder).len() >= 2)
    });
    let folder = kept_folders(home.folder()).remove(&session);
    let first = stream_lines(&folder.expect("the folder")).remove(0);
    let first: serde_json::Value = serde_json::from_str(&first).expect("a line of JSON");
    assert_eq!(first["apiKeySource"], API_KEY, "the harness has the key");

    let launch = of_kind(&daemon, "session.launched").remove(0);
    let tree = (
        session,
        launch.run.expect("a run"),
        launch.agent.expect("an agent"),
    );
    assert_eq!(*vault.asked.lock().expect("the list"), [tree], "{RULES}");
    let uses = of_kind(&daemon, "secret.used");
    let of = |one: &Event| (one.session, one.run, one.agent);
    let named: Vec<_> = uses.iter().map(of).collect();
    assert_eq!(
        named,
        [(Some(tree.0), Some(tree.1), Some(tree.2))],
        "{RULES}"
    );
    let kinds = daemon.memory.kinds();
    let place = |kind: &str| kinds.iter().position(|one| one == kind);
    assert!(
        place("session.launched") < place("secret.used"),
        "{kinds:?}"
    );

    let stop = serde_json::json!({});
    let stopped = daemon.ask(&launched, "sessions.stop", Some(session), &stop);
    assert!(stopped.is_ok(), "the stop is refused");
    daemon.within("the part holds no session", || launched.held().is_empty());
    assert_eq!(holding(home.folder(), PLANTED), [""; 0], "{RULES}");
    let store = events(&daemon.memory.0.lock().expect("the store").written.reader());
    assert!(!store.concat().contains(PLANTED), "{RULES}");
    assert!(!daemon.diagnosed().contains(PLANTED), "{RULES}");
}

/// The stand-in says that it has no key where its variable is empty, as the harness does of a session that pays by the
/// login of its profile.
#[test]
fn a_session_whose_harness_has_its_key_from_elsewhere_is_ended_and_the_log_says_so() {
    let home = Home::new("launched-keys-elsewhere").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let (daemon, launched, session, _) = launched_by_a_key(&home, Ok(""));
    let says = format!(
        "the session {session} was launched on an account that pays by an API key, and its harness says that it has its key from none"
    );
    daemon.within("the log says why it is ended", || {
        daemon.diagnosed().contains(&says)
    });
    daemon.within("the log has its end", || !ends(&daemon).is_empty());
    // The part may have let the session go by now, and then nothing in the folder says whose it is.
    let folder = folder_of(&home);
    daemon.within("its keeper goes", || !folder.join(REACH).exists());
    drop(launched);
}

#[test]
fn a_session_without_its_key_does_not_begin_and_says_why() {
    for (no, name, says) in [
        (No::Locked, "launched-keys-locked", "the vault is locked"),
        (
            No::Unrecorded,
            "launched-keys-unrecorded",
            "the log did not take the record of its use",
        ),
    ] {
        let home = Home::new(name).expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let (daemon, launched, _, vault) = launched_by_a_key(&home, Err(no));
        daemon.within("the run of the launch ends", || {
            !run_ends(&daemon).is_empty()
        });
        assert_eq!(
            run_ends(&daemon),
            [RunOutcome::NotStarted],
            "{says}: {RULES}"
        );
        assert_eq!(vault.asked.lock().expect("the list").len(), 1, "{says}");
        assert_eq!(recorded(&daemon, "secret.used"), 0, "{says}: {RULES}");
        assert!(launched.held().is_empty(), "{says}");
        daemon.within("the log says why", || daemon.diagnosed().contains(says));
        assert!(!daemon.diagnosed().contains(PLANTED), "{RULES}");
    }
}
