//! `hive secrets` against the daemon's routes of `secrets` through the hub of a test
//! ([`Joined`]), and against daemons of a test's own that refuse, conflict, do not serve
//! `secrets`, or do not answer: each change is recorded once the daemon took it and taken back
//! where it did not, no value is asked for before the daemon is known to serve, and no output,
//! answer, event or file holds a value. A daemon of a test may also let another command change
//! the handle before it answers, which is how a race of two commands is played here, in order and
//! with no wait.

use std::cell::{Cell, RefCell};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hive_api::contract::command::Accepted;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_vault::backends::{Backend, BackendError, BackendKind, MOST, Secret};
use hive_vault::deliver::GrantToken;
use hive_vault::folder::Files;
use hive_vault::handles::EntryName;
use hive_vault::scope::{Line, Step, Tree, UseOf};
use hive_vault::vault::{Add, Opening, Vault, VaultError};

use crate::cli::client::{Answered, Commanded, Unsure};
use crate::cli::code::Code;
use crate::cli::look::{Fault, fake::Fake, starts};
use crate::cli::secrets::command::{Daemon, World, not_added, not_taken_back, run, segment};
use crate::cli::secrets::prompt::Input;
use crate::cli::secrets::value::NoValue;
use crate::cli::words::Streams;
use crate::daemon::starting;
use crate::vault::files::HomeFiles;
use crate::vault::tests::{Joined, Store, everywhere, handle};
use crate::vault::{By, NotOpened, opening};

/// What a daemon of a test does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It answers through the hub of the kit.
    Hub,
    /// It starts for longer than a command waits.
    Starts,
    /// Its `api.json` is not the user's own.
    NotOwn,
    /// It answers the list `501 not_built`, as a daemon that does not serve `secrets`.
    NotBuilt,
    /// It answers the list, and refuses each command, `422`.
    Refuses,
    /// It answers the list, and each command with a conflict, `409`.
    Conflicts,
    /// It answers the list, and each command `500`.
    Fails,
    /// It answers the list, and no command.
    Silent,
    /// It answers the list, and of the two sends of a command the second alone, which it refuses,
    /// `422`.
    RefusesTheSecond,
    /// It records each command and ends before it answers. The command is sent again to the daemon
    /// that is started in its place, which does not know its id any more.
    Restarts,
    /// It answers the list, and each command `202` with a body that does not read.
    Unread,
    /// It answers the list, and lets another command change the handle of each command before
    /// it refuses it, `422`: the other gives a rotated handle a new scope, and adds a removed
    /// handle again.
    Overtaken,
    /// It answers the list, and takes the lock of the vault before it refuses each command,
    /// `422`, as another command of the vault holds it: the undo finds the vault busy. The test
    /// lets the lock go after the command.
    Busy,
}

/// The world of a test: the kit, what its daemon does, the value typed at its prompt where its
/// input is a terminal, or why the prompt gives none, and the token of its grant.
struct Test {
    joined: Joined,
    does: Does,
    typed: Option<Result<Vec<u8>, NoValue>>,
    no_console: bool,
    store: Cell<Stores>,
    /// The file of the vault whose next write fails, and the one reading after it.
    fails: Cell<Option<&'static str>>,
    grant: RefCell<Option<GrantToken>>,
    held: RefCell<Option<std::fs::File>>,
    asked: Cell<usize>,
    opened: Cell<usize>,
    daemons: Cell<usize>,
}

impl Test {
    fn new(word: &str, does: Does) -> Self {
        Self::over(Joined::new(word), does)
    }

    /// The test `word` in a home that holds no vault, as before the person's first add.
    fn fresh(word: &str, does: Does) -> Self {
        Self::over(Joined::fresh(word), does)
    }

    fn over(joined: Joined, does: Does) -> Self {
        Self {
            joined,
            does,
            typed: None,
            no_console: false,
            store: Cell::new(Stores::All),
            fails: Cell::new(None),
            grant: RefCell::new(None),
            held: RefCell::new(None),
            asked: Cell::new(0),
            opened: Cell::new(0),
            daemons: Cell::new(0),
        }
    }

    /// `hive secrets` with `words`, and `input` on its standard input: its code, its output and
    /// its errors.
    fn run(&self, words: &[&str], input: &[u8]) -> (Code, Vec<u8>, String) {
        let mut input = Counted(input, &self.asked);
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(
            words,
            self,
            &mut Streams {
                input: &mut input,
                output: &mut output,
                errors: &mut errors,
            },
        );
        (
            code,
            output,
            String::from_utf8(errors).expect("the errors are text"),
        )
    }

    /// The value `n` of the canary.
    fn value(&self, n: usize) -> Vec<u8> {
        self.joined.canary.values()[n].clone()
    }
}

/// What the store of the system of a test does beside keeping its entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stores {
    /// Everything that it is asked.
    All,
    /// It says that it kept the key of the matcher, and keeps none.
    LosesTheKey,
    /// It removes no entry.
    RemovesNothing,
    /// None answers, as for a person who came by `ssh` and has no session bus.
    Away,
    /// The node has none, as `vault.toml` says.
    NamedNone,
}

/// The store of the system of a test, over its entries in memory, as [`Stores`] says.
struct TestStore(Store, Stores);

impl Backend for TestStore {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        if self.1 == Stores::LosesTheKey && entry.handle().is_none() {
            return Ok(());
        }
        self.0.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.0.get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        if self.1 == Stores::RemovesNothing {
            return Err(BackendError::Failed(
                "the store of the test removes nothing".to_owned(),
            ));
        }
        self.0.remove(entry)
    }
}

/// The files of the home, of which the first write of the file `name` fails with nothing written, and
/// so does the one reading of it that comes next.
struct FailsOnce {
    name: &'static str,
    wrote: AtomicBool,
    read: AtomicBool,
}

impl Files for FailsOnce {
    fn folder(&self, path: &Path) -> io::Result<()> {
        HomeFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.ends_with(self.name) && !self.wrote.swap(true, Ordering::SeqCst) {
            return Err(io::Error::other("the write of the test failed"));
        }
        HomeFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        HomeFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if path.ends_with(self.name)
            && self.wrote.load(Ordering::SeqCst)
            && !self.read.swap(true, Ordering::SeqCst)
        {
            return Err(io::Error::other("the reading of the test failed"));
        }
        HomeFiles.read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        HomeFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        HomeFiles.list(folder)
    }
}

/// An input that counts its reads.
struct Counted<'a>(&'a [u8], &'a Cell<usize>);

impl Read for Counted<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.1.set(self.1.get() + 1);
        self.0.read(buffer)
    }
}

impl World for Test {
    fn daemon(&self) -> Result<Box<dyn Daemon + '_>, Fault> {
        self.daemons.set(self.daemons.get() + 1);
        let step = starting::Step::Opens;
        match self.does {
            Does::Starts => Err(Fault::Starts { step }),
            Does::NotOwn => Err(Fault::NotOwn {
                home: PathBuf::from("home"),
                why: "another user can write it".to_owned(),
            }),
            _ => Ok(Box::new(TestDaemon(self))),
        }
    }

    fn daemon_now(&self) -> Result<Box<dyn Daemon + '_>, Fault> {
        if self.does == Does::Starts {
            let home = PathBuf::from("home");
            return Err(Fault::NoDaemon { home });
        }
        self.daemon()
    }

    fn vault(&self, by: By) -> Result<Option<Vault>, NotOpened> {
        self.opened.set(self.opened.get() + 1);
        Vault::standing(self.opening(by)).map_err(NotOpened::Vault)
    }

    fn made(&self) -> Result<Vault, NotOpened> {
        self.opened.set(self.opened.get() + 1);
        Vault::open(self.opening(By::Person)).map_err(NotOpened::Vault)
    }

    fn input(&self) -> Input {
        if self.no_console {
            Input::NoConsole
        } else if self.typed.is_some() {
            Input::Terminal
        } else {
            Input::Stream
        }
    }

    fn typed(&self, words: &str) -> Result<Secret, NoValue> {
        assert!(words.contains("it is not shown"), "{words}");
        self.asked.set(self.asked.get() + 1);
        self.typed.clone().expect("a typed value").map(Secret::new)
    }

    fn grant(&self) -> Option<GrantToken> {
        self.grant.borrow_mut().take()
    }
}

impl Test {
    /// The vault of the home, opened `by`, which stands.
    fn stood(&self, by: By) -> Vault {
        self.vault(by).unwrap().expect("the vault stands")
    }

    /// The opening of the vault of the home `by`, over files of which one fails where the test says so.
    fn opening(&self, by: By) -> Opening {
        let opening = opening(self.joined.home.folder(), self.joined.node, self.system(by));
        match self.fails.get() {
            Some(name) => Opening {
                files: Arc::new(FailsOnce {
                    name,
                    wrote: AtomicBool::new(false),
                    read: AtomicBool::new(false),
                }),
                ..opening
            },
            None => opening,
        }
    }

    /// The store of the system of the test, as a vault opened `by` has it.
    fn system(&self, by: By) -> Result<Box<dyn Backend>, BackendError> {
        match (by, self.store.get()) {
            (By::Book, _) => Err(BackendError::Unavailable("reads no value".to_owned())),
            (_, Stores::Away) => Err(BackendError::Unavailable(
                "no session bus answers".to_owned(),
            )),
            (_, Stores::NamedNone) => Err(BackendError::NoStore(
                "vault.toml of the home names no store of the system".to_owned(),
            )),
            (By::Person | By::Helper | By::Matcher, stores) => Ok(Box::new(TestStore(
                Store(std::sync::Arc::clone(&self.joined.memory)),
                stores,
            ))),
        }
    }
}

/// The daemon of a test.
struct TestDaemon<'t>(&'t Test);

/// The problem `code` as an answer.
fn problem(code: ErrorCode) -> Problem {
    Problem::new(code, format!("the daemon of the test answers {code:?}"))
}

impl Daemon for TestDaemon<'_> {
    fn get(&self, target: &str) -> io::Result<Answered> {
        if self.0.does == Does::NotBuilt {
            let body = serde_json::to_vec(&problem(ErrorCode::NotBuilt)).unwrap();
            return Ok(Answered { status: 501, body });
        }
        let answer = self.0.joined.ask("GET", target, b"", false);
        Ok(Answered {
            status: answer.status,
            body: answer.body,
        })
    }

    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        match self.0.does {
            Does::Hub | Does::NotBuilt | Does::Starts | Does::NotOwn => {}
            Does::RefusesTheSecond => {
                let said = Commanded::Refused(problem(ErrorCode::CommandRefused));
                return Err(io::Error::other(Unsure { said }));
            }
            // The answer of the daemon that ends is lost. The kit gives each command an id of its
            // own, so the second is one that the daemon in its place never saw.
            Does::Restarts => {
                let first = self.0.joined.ask("POST", target, body, true);
                assert_eq!(
                    first.status, 202,
                    "the daemon that ends recorded the command"
                );
            }
            Does::Refuses => return Ok(Commanded::Refused(problem(ErrorCode::CommandRefused))),
            Does::Conflicts => {
                return Ok(Commanded::Conflict(problem(ErrorCode::CommandConflict)));
            }
            Does::Fails => {
                let body = serde_json::to_vec(&problem(ErrorCode::Internal)).unwrap();
                return Ok(Commanded::Other(Answered { status: 500, body }));
            }
            Does::Silent => return Err(io::Error::from(io::ErrorKind::ConnectionReset)),
            Does::Unread => {
                return Ok(Commanded::Other(Answered {
                    status: 202,
                    body: b"{\"accepted\":".to_vec(),
                }));
            }
            Does::Overtaken => {
                self.overtake(target);
                return Ok(Commanded::Refused(problem(ErrorCode::CommandRefused)));
            }
            Does::Busy => {
                let lock = std::fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .open(crate::vault::folder(self.0.joined.home.folder()).join("vault.lock"))?;
                lock.try_lock()
                    .expect("the lock of the vault is free when the daemon answers");
                *self.0.held.borrow_mut() = Some(lock);
                return Ok(Commanded::Refused(problem(ErrorCode::CommandRefused)));
            }
        }
        let answer = self.0.joined.ask("POST", target, body, true);
        let problem = || serde_json::from_slice::<Problem>(&answer.body).expect("a problem");
        let commanded = match answer.status {
            202 => Commanded::Accepted(
                serde_json::from_slice::<Accepted>(&answer.body).expect("an accepted command"),
            ),
            409 => Commanded::Conflict(problem()),
            422 => Commanded::Refused(problem()),
            status => Commanded::Other(Answered {
                status,
                body: answer.body.clone(),
            }),
        };
        if self.0.does == Does::Restarts && answer.status != 202 {
            return Err(io::Error::other(Unsure { said: commanded }));
        }
        Ok(commanded)
    }
}

impl TestDaemon<'_> {
    /// Another command changes the handle of the command to `target` before the daemon answers:
    /// it gives a rotated handle a new scope, and adds a removed handle again with the value 3 of
    /// the canary.
    fn overtake(&self, target: &str) {
        let joined = &self.0.joined;
        let vault = joined.vault();
        let handle = handle("acme/raced");
        if target.ends_with("/rotated") {
            let scope = Scope {
                roles: Reach::Only {
                    only: vec!["reviewer".parse().unwrap()],
                },
                ..everywhere()
            };
            let scoped = vault.rescope(&handle, scope).unwrap();
            vault.done(scoped).unwrap();
        } else if target.ends_with("/remove") {
            let add = Add {
                handle,
                backend: None,
                delivery: None,
                scope: everywhere(),
            };
            vault
                .add(add, Secret::new(joined.canary.values()[3].clone()))
                .unwrap();
        }
    }
}

/// The entries of the store of the system, by name.
fn entries(test: &Test) -> Vec<String> {
    test.joined.memory.entries().into_keys().collect()
}

/// Whether `entry` is an entry of a key of the matcher, `hive/<vault id>/matcher.<key id>`, which
/// no handle names.
fn is_matcher(entry: &str) -> bool {
    entry
        .split('/')
        .nth(2)
        .and_then(|name| name.strip_prefix(EntryName::MATCHER))
        .is_some_and(|key| key.starts_with('.'))
}

/// The handles whose values the matcher of the vault finds in `value`.
fn found(test: &Test, value: &[u8]) -> Vec<Handle> {
    let text = [b"in a text: ".as_slice(), value, b" and more"].concat();
    let vault = test.stood(By::Person);
    vault
        .matcher()
        .expect("the matcher opens")
        .find(&text)
        .into_iter()
        .map(|span| span.handle)
        .collect()
}

/// What the answer of each removal ends with, whatever became of its entry.
const REVOKE: &str = " Where the value must no longer work, revoke it at its source.\n";

#[test]
fn each_change_is_recorded_once_the_daemon_took_it_and_nothing_shows_a_value() {
    let mut test = Test::new("secrets-flow", Does::Hub);
    let handle = handle("acme/flow");
    let mut outputs = Vec::new();
    let mut add = test.value(0);
    add.extend_from_slice(b"\r\n");
    let (code, output, errors) = test.run(&["add", "vault:acme/flow", "--everywhere"], &add);
    assert_eq!(code, Code::Done, "{errors}");
    let said = String::from_utf8(output.clone()).unwrap();
    assert!(
        said.starts_with("Stored vault:acme/flow in the store of the system"),
        "{said}"
    );
    outputs.push(output);
    assert_eq!(test.joined.events("secret.stored").len(), 1);
    assert_eq!(found(&test, &test.value(0)), std::slice::from_ref(&handle));
    let entry = entries(&test);
    assert_eq!(entry.len(), 2, "the value and the key of the matcher");
    // The value of a rotation is typed at the prompt.
    test.typed = Some(Ok(test.value(1)));
    let (code, output, errors) = test.run(&["rotated", "vault:acme/flow"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    outputs.push(output);
    assert_eq!(test.joined.events("secret.rotated").len(), 1);
    assert_eq!(
        entries(&test).len(),
        2,
        "the entry of the value before left its store"
    );
    assert_eq!(
        found(&test, &test.value(0)),
        std::slice::from_ref(&handle),
        "a session that started before the rotation may print the value before (T148)"
    );
    assert_eq!(found(&test, &test.value(1)), std::slice::from_ref(&handle));
    test.typed = None;
    let (code, output, errors) = test.run(&["scope", "vault:acme/flow", "--role", "reviewer"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    outputs.push(output);
    assert_eq!(test.joined.events("secret.scoped").len(), 1);
    let (code, output, errors) = test.run(&["list"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    let list = String::from_utf8(output.clone()).unwrap();
    assert!(
        list.contains("vault:acme/flow") && list.contains("reviewer"),
        "{list}"
    );
    outputs.push(output);
    let (code, output, errors) = test.run(&["remove", "vault:acme/flow"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    for (n, before) in outputs.iter().enumerate() {
        assert!(
            !String::from_utf8_lossy(before).contains("revoke"),
            "the command {n}, which removes nothing, speaks of a revoke"
        );
    }
    let said = String::from_utf8(output.clone()).unwrap();
    assert!(
        said.contains("Its value left its store") && said.ends_with(REVOKE),
        "{said}"
    );
    outputs.push(output);
    assert_eq!(test.joined.events("secret.removed").len(), 1);
    assert_eq!(test.stood(By::Book).records().unwrap(), []);
    assert_eq!(
        entries(&test).len(),
        1,
        "the key of the matcher alone stays"
    );
    assert_eq!(
        found(&test, &test.value(1)),
        [handle],
        "the prints of a removed value stay"
    );
    for event in test.joined.texts() {
        let event: serde_json::Value = serde_json::from_str(&event).unwrap();
        assert_eq!(event["actor"]["kind"], "person", "{event}");
    }
    let outputs = outputs.concat();
    test.joined.no_value_anywhere(&[("the output", &outputs)]);
}

#[test]
fn a_change_that_the_daemon_did_not_take_is_taken_back() {
    for does in [Does::Refuses, Does::Conflicts, Does::Fails, Does::Silent] {
        let word = format!("secrets-undo-{does:?}").to_lowercase();
        let test = Test::new(&word, does);
        let (code, output, errors) = test.run(
            &["add", "vault:acme/undone", "--everywhere"],
            &test.value(0),
        );
        assert_eq!(code, Code::Failed, "{does:?}: {errors}");
        assert!(output.is_empty());
        assert!(
            errors.contains("The change was taken back"),
            "{does:?}: {errors}"
        );
        assert_eq!(test.stood(By::Book).records().unwrap(), [], "{does:?}");
        assert!(
            entries(&test).iter().all(|entry| is_matcher(entry)),
            "{does:?}: the entry of the value left its store: {:?}",
            entries(&test)
        );
        test.joined
            .no_value_anywhere(&[("the errors", errors.as_bytes())]);
    }
    // Each change of a handle that the daemon recorded, then did not take.
    let mut hub = Test::new("secrets-undo-changes", Does::Hub);
    let (code, _, errors) = hub.run(
        &[
            "add",
            "vault:acme/kept",
            "--delivery",
            "helper",
            "--everywhere",
        ],
        &hub.value(0),
    );
    assert_eq!(code, Code::Done, "{errors}");
    let before = hub.stood(By::Book).records().unwrap();
    let kept = entries(&hub);
    let mut said = Vec::new();
    for does in [Does::Refuses, Does::Conflicts, Does::Fails, Does::Silent] {
        hub.does = does;
        for (words, input) in [
            (&["rotated", "vault:acme/kept"][..], hub.value(1)),
            (
                &[
                    "scope",
                    "vault:acme/kept",
                    "--node",
                    "019af463-8f9b-7001-8203-040506070809",
                ][..],
                Vec::new(),
            ),
            (&["remove", "vault:acme/kept"][..], Vec::new()),
        ] {
            let (code, output, errors) = hub.run(words, &input);
            assert_eq!(code, Code::Failed, "{does:?} {words:?}: {errors}");
            assert!(output.is_empty(), "{does:?} {words:?}");
            assert!(
                errors.contains("The change was taken back"),
                "{does:?}: {errors}"
            );
            assert_eq!(
                hub.stood(By::Book).records().unwrap(),
                before,
                "{does:?} {words:?}: the record is as it was"
            );
            assert_eq!(
                entries(&hub),
                kept,
                "{does:?} {words:?}: the store holds what it held"
            );
            said.extend_from_slice(errors.as_bytes());
        }
    }
    assert_eq!(hub.joined.texts().len(), 1, "only the add was recorded");
    hub.joined.no_value_anywhere(&[("the errors", &said)]);
}

/// The names of the entries that the records of the book of `test` name, and of the key of the
/// matcher, in their order.
fn named(test: &Test) -> Vec<String> {
    let vault = test.stood(By::Book);
    let mut named: Vec<String> = vault
        .records()
        .unwrap()
        .iter()
        .map(|record| EntryName::new(vault.id(), &record.handle, &record.mark).text())
        .chain(entries(test).into_iter().filter(|entry| is_matcher(entry)))
        .collect();
    named.sort();
    named
}

#[test]
fn an_undo_that_another_command_overtook_says_so_and_leaves_no_value_unnamed() {
    let mut test = Test::new("secrets-overtaken", Does::Hub);
    let (code, _, errors) = test.run(&["add", "vault:acme/raced", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let mut said = Vec::new();
    // A rotation that the daemon refused once another command gave the handle a new scope.
    test.does = Does::Overtaken;
    let (code, output, errors) = test.run(&["rotated", "vault:acme/raced"], &test.value(1));
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(output.is_empty());
    assert!(
        errors.contains("another command changed vault:acme/raced meanwhile")
            && errors.contains("the log holds no event of this change")
            && errors.contains("The entry of the value before this change left its store")
            && errors.contains(
                "The value that this change stored stays where the record of that command names it"
            ),
        "{errors}"
    );
    assert!(!errors.contains("took its own entry out"), "{errors}");
    assert_eq!(
        entries(&test),
        named(&test),
        "the store keeps no value that no record names"
    );
    let record = test
        .stood(By::Book)
        .record(&handle("acme/raced"))
        .unwrap()
        .unwrap();
    assert!(
        record.rotated.is_some(),
        "the vault keeps what the other command left"
    );
    said.extend_from_slice(errors.as_bytes());
    // A removal that the daemon refused once another command added the handle again.
    let (code, _, errors) = test.run(&["remove", "vault:acme/raced"], b"");
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("The entry of the removed value left its store"),
        "{errors}"
    );
    assert_eq!(entries(&test), named(&test));
    said.extend_from_slice(errors.as_bytes());
    // A store that removes nothing: the entry that stays is named.
    test.store.set(Stores::RemovesNothing);
    let (code, _, errors) = test.run(&["rotated", "vault:acme/raced"], &test.value(2));
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("The store did not remove the entry hive/")
            && errors.contains("vault:acme/raced")
            && errors.contains("of the value before this change")
            && errors.contains("store's own tool"),
        "{errors}"
    );
    said.extend_from_slice(errors.as_bytes());
    test.joined.no_value_anywhere(&[("the errors", &said)]);
}

#[test]
fn an_undo_that_finds_the_vault_busy_says_the_change_stands_and_names_the_entry_before() {
    let mut test = Test::new("secrets-busy", Does::Hub);
    let (code, _, errors) = test.run(&["add", "vault:acme/busy", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let mut said = String::new();
    test.does = Does::Busy;
    for (words, input) in [
        (["rotated", "vault:acme/busy"], test.value(1)),
        (["remove", "vault:acme/busy"], Vec::new()),
    ] {
        let (code, output, errors) = test.run(&words, &input);
        let held = test.held.borrow_mut().take();
        assert!(held.is_some(), "the daemon held the vault");
        drop(held);
        assert_eq!(code, Code::Failed, "{errors}");
        assert!(output.is_empty());
        assert!(
            errors.contains("not taken back (another command held the vault)")
                && errors.contains("it stands in the vault, and the log holds no event of it")
                && errors.contains("store's own tool"),
            "{errors}"
        );
        assert!(!errors.contains("run this one again"), "{errors}");
        said.push_str(&errors);
        let named = named(&test);
        let unnamed: Vec<String> = entries(&test)
            .into_iter()
            .filter(|entry| !named.contains(entry))
            .collect();
        assert!(
            !unnamed.is_empty(),
            "the change stands, and its entry before"
        );
        for entry in unnamed {
            assert!(said.contains(&entry), "no words name {entry}");
        }
    }
    let record = test.stood(By::Book).record(&handle("acme/busy")).unwrap();
    assert!(record.is_none(), "the removal stands");
    test.joined
        .no_value_anywhere(&[("the errors", said.as_bytes())]);
}

/// A removal of a handle that the book holds and the log never held as stored, as after a restore
/// of an older copy of the database, is answered `404`: the removal stands and says so, and no
/// event records it.
#[test]
fn a_removal_that_the_daemon_finds_never_stored_stands_and_says_so() {
    let test = Test::new("secrets-never-stored", Does::Hub);
    let vault = test.stood(By::Person);
    vault
        .add(
            Add {
                handle: handle("acme/restored"),
                backend: None,
                delivery: None,
                scope: everywhere(),
            },
            Secret::new(test.value(0)),
        )
        .unwrap();
    let (code, output, errors) = test.run(&["remove", "vault:acme/restored"], b"");
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("404") && errors.contains("no record of the handle as stored"),
        "{errors}"
    );
    assert_eq!(
        test.stood(By::Book).records().unwrap(),
        [],
        "the removal stands"
    );
    assert_eq!(
        entries(&test).len(),
        1,
        "the key of the matcher alone stays"
    );
    assert!(test.joined.events("secret.removed").is_empty());
    test.joined
        .no_value_anywhere(&[("the output", &output), ("the errors", errors.as_bytes())]);
}

/// A daemon that recorded a command, ended before it answered and was started again does not know
/// the command as it is sent the second time. A rotation and a new scope fit the book as they did,
/// so they are recorded again, and the change stands. A removal is answered `404`, as the log holds
/// the handle no more: it stands as well, since the log says that the handle is removed.
#[test]
fn a_change_recorded_by_a_daemon_that_ended_before_it_answered_stands() {
    let mut test = Test::new("secrets-restarts", Does::Hub);
    let mut said = Vec::new();
    let (code, _, errors) = test.run(&["add", "vault:acme/kept", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    test.does = Does::Restarts;
    for (words, kind) in [
        (&["rotated", "vault:acme/kept"][..], "secret.rotated"),
        (
            &[
                "scope",
                "vault:acme/kept",
                "--node",
                "019af463-8f9b-7001-8203-040506070809",
            ][..],
            "secret.scoped",
        ),
    ] {
        let (code, output, errors) = test.run(words, &test.value(1));
        assert_eq!(code, Code::Done, "{words:?}: {errors}");
        assert_eq!(test.joined.events(kind).len(), 2, "{words:?}");
        said.extend_from_slice(&output);
    }
    assert_eq!(found(&test, &test.value(1)), [handle("acme/kept")]);

    let (code, output, errors) = test.run(&["remove", "vault:acme/kept"], b"");
    said.extend_from_slice(&output);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("404")
            && errors.contains("recorded the removal the first time")
            && errors.contains("the vault keeps the removal")
            && !errors.contains("taken back"),
        "{errors}"
    );
    assert_eq!(
        test.stood(By::Book).records().unwrap(),
        [],
        "the vault holds a handle that the log says is removed"
    );
    assert!(entries(&test).iter().all(|entry| is_matcher(entry)));
    assert_eq!(test.joined.events("secret.removed").len(), 1);
    test.joined
        .no_value_anywhere(&[("the output", &said), ("the errors", errors.as_bytes())]);
}

/// A second send that the daemon refuses says nothing of the first: the change is taken back, a
/// removal as well, and the words say that the daemon answered, and that what it did is not known.
#[test]
fn a_command_refused_at_its_second_send_is_said_to_be_not_known() {
    let mut test = Test::new("secrets-second-refused", Does::Hub);
    let (code, _, errors) = test.run(&["add", "vault:acme/kept", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let before = test.stood(By::Book).records().unwrap();
    test.does = Does::RefusesTheSecond;
    for words in [
        &["add", "vault:acme/new", "--everywhere"][..],
        &["remove", "vault:acme/kept"],
    ] {
        let (code, output, errors) = test.run(words, &test.value(1));
        assert_eq!(code, Code::Failed, "{words:?}: {errors}");
        assert!(output.is_empty(), "{words:?}");
        assert!(
            errors.contains("whether the daemon did the command is not known")
                && errors.contains("its log holds an event that the vault does not")
                && errors.contains("The change was taken back")
                && !errors.contains("did not answer"),
            "{words:?}: {errors}"
        );
        assert_eq!(
            test.stood(By::Book).records().unwrap(),
            before,
            "{words:?}: the vault is as it was"
        );
    }
}

/// In a home that holds no vault, no command but an add that stands makes one: the list and the
/// check answer as over a book that holds no record; a removal, a rotation and a change of scope
/// say that the vault holds no such handle, and ask for no value; an add that the vault refuses
/// before its change, and one that the daemon refuses, leave no vault behind and no entry in a
/// store. The first add that the daemon takes makes the vault.
#[test]
fn in_a_home_with_no_vault_only_an_add_that_stands_makes_one() {
    let refusing = Test::fresh("secrets-no-vault-refused", Does::Refuses);
    let folder = crate::vault::folder(refusing.joined.home.folder());
    let (code, output, errors) = refusing.run(&["list"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(output, crate::cli::secrets::list::EMPTY.as_bytes());
    assert!(!folder.exists(), "the list makes no vault");
    let (code, output, errors) = refusing.run(&["check"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(
        output,
        b"The matcher finds every guarded value of this node.\n"
    );
    assert!(!folder.exists(), "the check makes no vault");
    let changes: [&[&str]; 3] = [
        &["remove", "vault:acme/none"],
        &["rotated", "vault:acme/none"],
        &["scope", "vault:acme/none", "--role", "reviewer"],
    ];
    for words in changes {
        let (code, _, errors) = refusing.run(words, &refusing.value(0));
        assert_eq!(code, Code::Failed, "{words:?}");
        assert!(
            errors.contains("holds no handle vault:acme/none"),
            "{words:?}: {errors}"
        );
    }
    assert_eq!(refusing.asked.get(), 0, "no value is asked for");
    assert!(!folder.exists(), "no command but an add makes the vault");
    let looks = refusing.opened.get();
    let (code, _, errors) = refusing.run(
        &[
            "add",
            "vault:acme/short",
            "--delivery",
            "helper",
            "--everywhere",
        ],
        b"short",
    );
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("too short"), "{errors}");
    assert_eq!(
        refusing.opened.get(),
        looks,
        "an add that its checks refuse opens no vault"
    );
    assert!(
        !folder.exists(),
        "an add that the vault refuses makes no vault"
    );
    let (code, _, errors) = refusing.run(
        &["add", "vault:acme/refused", "--everywhere"],
        &refusing.value(0),
    );
    assert_eq!(code, Code::Failed);
    assert!(
        errors.contains(
            "The change was taken back, and the vault that this command made for it \
             was taken away again."
        ),
        "{errors}"
    );
    assert!(
        !folder.exists(),
        "an add that the daemon refuses leaves no vault"
    );
    assert_eq!(entries(&refusing), Vec::<String>::new(), "and no entry");
    refusing
        .joined
        .no_value_anywhere(&[("the errors", errors.as_bytes())]);

    let taking = Test::fresh("secrets-no-vault-taken", Does::Hub);
    let folder = crate::vault::folder(taking.joined.home.folder());
    let (code, _, errors) = taking.run(
        &["add", "vault:acme/first", "--everywhere"],
        &taking.value(0),
    );
    assert_eq!(code, Code::Done, "{errors}");
    assert!(
        folder.is_dir(),
        "the first add that the daemon takes makes the vault"
    );
    assert_eq!(taking.joined.events("secret.stored").len(), 1);
}

/// A vault that the daemon opened and kept, and that is taken away, as by a first add that was
/// refused, is made again by the next add, and the daemon takes that add and serves the new vault
/// with no new start.
#[test]
fn an_add_after_the_vault_was_taken_away_is_taken_with_no_new_start_of_the_daemon() {
    let test = Test::fresh("secrets-made-again", Does::Hub);
    let folder = crate::vault::folder(test.joined.home.folder());
    let first = test.made().expect("the vault is made");
    let listed = test.joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200, "the daemon opens and keeps the vault");
    assert!(first.unmake().unwrap(), "the vault is taken away");
    assert!(!folder.exists());

    let (code, _, errors) = test.run(&["add", "vault:acme/again", "--everywhere"], &test.value(0));
    assert_eq!(
        code,
        Code::Done,
        "the daemon takes the add into the vault made again: Opened::vault: {errors}"
    );
    assert_eq!(test.joined.events("secret.stored").len(), 1);
    let listed = test.joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200);
    let listed: serde_json::Value = serde_json::from_slice(&listed.body).expect("a page");
    assert_eq!(
        listed["items"].as_array().map(Vec::len),
        Some(1),
        "the daemon serves the vault made again"
    );
    test.joined
        .no_value_anywhere(&[("the errors", errors.as_bytes())]);
}

#[test]
fn a_202_whose_body_does_not_read_finishes_the_change_and_says_so() {
    let test = Test::new("secrets-unread", Does::Unread);
    let (code, output, errors) = test.run(
        &["add", "vault:acme/unread", "--everywhere"],
        &test.value(0),
    );
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("202") && errors.contains("did not read as the event"),
        "{errors}"
    );
    let said = String::from_utf8(output.clone()).unwrap();
    assert!(said.starts_with("Stored vault:acme/unread"), "{said}");
    assert_eq!(
        test.stood(By::Book).records().unwrap().len(),
        1,
        "the change stands, as the daemon took it"
    );
    test.joined
        .no_value_anywhere(&[("the output", &output), ("the errors", errors.as_bytes())]);
}

/// Several lines at the prompt store nothing, make no vault and tell the daemon of no change, and
/// the error names the command that takes such a value from the standard input, whose words are
/// those that were typed.
#[test]
fn several_lines_at_the_prompt_change_nothing_and_the_error_says_the_command_for_them() {
    let mut test = Test::fresh("secrets-several-lines", Does::Hub);
    test.typed = Some(Err(NoValue::SeveralLines));
    let add = ["add", "vault:acme/key", "--role", "builder"];
    let (code, output, errors) = test.run(&add, b"never read");
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(output.is_empty());
    let said = "A value of several lines goes in by the standard input, as in `hive secrets add \
                vault:acme/key --role builder < FILE`";
    assert!(errors.contains(said), "{errors}");
    assert_eq!(
        errors.contains(
            "in PowerShell `cmd /c \"hive secrets add vault:acme/key --role builder < FILE\"`"
        ),
        cfg!(windows),
        "{errors}"
    );
    assert!(
        test.vault(By::Book).unwrap().is_none(),
        "no vault was made for it"
    );
    assert_eq!(test.joined.events("secret.stored").len(), 0);
    // A rotation leaves the value that it was to replace.
    test.typed = None;
    let (code, _, errors) = test.run(&add, &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let before = (test.stood(By::Book).records().unwrap(), entries(&test));
    test.typed = Some(Err(NoValue::SeveralLines));
    let (code, _, errors) = test.run(&["rotated", "vault:acme/key"], b"never read");
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("`hive secrets rotated vault:acme/key < FILE`"),
        "{errors}"
    );
    assert_eq!(
        (test.stood(By::Book).records().unwrap(), entries(&test)),
        before
    );
    assert_eq!(test.joined.events("secret.rotated").len(), 0);
}

#[test]
fn a_terminal_that_is_no_console_gives_no_value_and_says_how_to_give_one() {
    let mut test = Test::new("secrets-no-console", Does::Hub);
    test.no_console = true;
    for words in [
        &["add", "vault:acme/mintty", "--everywhere"][..],
        &["rotated", "vault:acme/mintty"][..],
    ] {
        let (code, output, errors) = test.run(words, b"never read");
        assert_eq!(code, Code::Failed, "{words:?}: {errors}");
        assert!(output.is_empty());
        assert!(
            errors.contains("no console")
                && errors.contains("console window")
                && errors.contains("winpty")
                && errors.contains("standard input"),
            "{errors}"
        );
    }
    assert_eq!(test.asked.get(), 0, "nothing was typed or read");
    assert_eq!(test.stood(By::Book).records().unwrap(), []);
    assert!(
        entries(&test).iter().all(|entry| is_matcher(entry)),
        "no value was stored"
    );
}

#[test]
fn no_value_is_asked_for_before_the_daemon_is_known_to_serve_secrets() {
    let test = Test::new("secrets-not-built", Does::NotBuilt);
    let (code, output, errors) = test.run(&["add", "vault:acme/early", "--everywhere"], b"x");
    assert_eq!(code, Code::Failed);
    assert!(output.is_empty());
    assert!(errors.contains("does not serve secrets"), "{errors}");
    assert_eq!(test.asked.get(), 0, "no value was read");
    assert_eq!(test.opened.get(), 0, "the vault was not opened");
    // Wrong words end before the daemon is asked.
    let (code, _, errors) = test.run(&["add", "vault:acme/early"], b"x");
    assert_eq!(code, Code::Words);
    assert!(
        errors.contains("needs a scope") && errors.contains("usage: hive secrets"),
        "{errors}"
    );
    assert_eq!((test.daemons.get(), test.asked.get()), (1, 0));
    test.joined
        .no_value_anywhere(&[("the errors", errors.as_bytes())]);
}

/// While the daemon starts no value is typed or read, and the vault stays shut. So it is where its `api.json` is not
/// the user's own, which ends the command with 1. The helper does not wait for the start, which ends its grant.
#[test]
fn no_value_is_asked_for_while_the_daemon_starts() {
    let mut test = Test::new("secrets-starts", Does::Starts);
    test.typed = Some(Ok(test.value(0)));
    *test.grant.borrow_mut() = Some(GrantToken::from_text("0".repeat(64)));
    let add = &["add", "vault:acme/early", "--everywhere"][..];
    for (does, words, code, says) in [
        (Does::Starts, add, Code::NoDaemon, "Hive starts: "),
        (
            Does::Starts,
            &["rotated", "vault:acme/early"],
            Code::NoDaemon,
            "Hive starts: ",
        ),
        (
            Does::Starts,
            &["helper", "vault:acme/early"],
            Code::NoDaemon,
            "No daemon runs in the home ",
        ),
        (
            Does::NotOwn,
            add,
            Code::Failed,
            "The api.json of home is not",
        ),
    ] {
        test.does = does;
        let ran = test.run(words, b"x");
        assert_eq!((ran.0, ran.1.len()), (code, 0), "{words:?}: {}", ran.2);
        let says = format!("hive secrets: {says}");
        assert!(ran.2.starts_with(&says), "{words:?}: {}", ran.2);
        assert_eq!((test.asked.get(), test.opened.get()), (0, 0), "{words:?}");
    }
}

/// A change waits for a daemon that starts, and asks for the handles once it serves.
#[test]
fn a_change_waits_for_a_daemon_that_starts() {
    let daemon = || Fake::new().with("/v1/secrets", serde_json::json!({}));
    let words = ["secrets", "remove", "vault:acme/none"];
    let ran = starts::waits(daemon, &words, Code::NoDaemon);
    assert_eq!(ran.asked, ["GET /v1/installation", "GET /v1/secrets"]);
    assert_eq!(ran.code, Code::Failed.into(), "no vault stands: {ran:?}");
}

/// A use of a session of a builder on the node of `test`.
fn session(test: &Test) -> UseOf {
    let at = Timestamp::from_unix_millis(7).unwrap();
    UseOf {
        node: test.joined.node,
        tree: Tree {
            run: Some(RunId::new(at, [7; 10])),
            agent: Some(AgentId::new(at, [8; 10])),
            session: Some(SessionId::new(at, [9; 10])),
        },
        line: Line(vec![Step {
            project: ProjectId::new(at, [1; 10]),
            sealed: false,
            limit: None,
        }]),
        role: Some("builder".parse().unwrap()),
        actor: None,
    }
}

#[test]
fn the_helper_writes_the_value_only_after_the_daemon_admitted_its_use() {
    let test = Test::new("secrets-helper", Does::Hub);
    let (code, _, errors) = test.run(
        &[
            "add",
            "vault:acme/key",
            "--delivery",
            "helper",
            "--everywhere",
        ],
        &test.value(2),
    );
    assert_eq!(code, Code::Done, "{errors}");
    let mut said = errors.into_bytes();
    let vault = test.stood(By::Person);
    let handle = handle("acme/key");
    let granted = vault
        .grant(&session(&test), std::slice::from_ref(&handle))
        .unwrap();
    let (grant, token) = granted
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant is made");
    let text = token.expose(str::to_owned);
    *test.grant.borrow_mut() = Some(GrantToken::from_text(text.clone()));
    let (code, output, errors) = test.run(&["helper", "vault:acme/key"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    assert_eq!(
        output,
        test.value(2),
        "the value alone, on the standard output"
    );
    said.extend_from_slice(errors.as_bytes());
    let used = test.joined.events("secret.used");
    assert_eq!(used.len(), 1);
    assert_eq!(
        used[0]["actor"],
        serde_json::Value::Null,
        "a use names no actor"
    );
    vault.revoke(&grant).unwrap();
    *test.grant.borrow_mut() = Some(GrantToken::from_text(text));
    let (code, output, errors) = test.run(&["helper", "vault:acme/key"], b"");
    assert_eq!(code, Code::Failed);
    assert!(output.is_empty(), "a refused use gives no value");
    assert!(errors.contains("did not admit"), "{errors}");
    said.extend_from_slice(errors.as_bytes());
    let denied = test.joined.events("secret.denied");
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0]["data"]["reason"]["kind"], "grant_revoked");
    // A token of no grant is refused and writes nothing.
    *test.grant.borrow_mut() = Some(GrantToken::from_text("0".repeat(64)));
    let (code, _, errors) = test.run(&["helper", "vault:acme/key"], b"");
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("no grant"), "{errors}");
    said.extend_from_slice(errors.as_bytes());
    assert_eq!(test.joined.texts().len(), 3);
    // A helper outside a session that Hive started has no token.
    let (code, _, errors) = test.run(&["helper", "vault:acme/key"], b"");
    assert_eq!(code, Code::Failed);
    assert!(errors.contains("HIVE_VAULT_GRANT"), "{errors}");
    said.extend_from_slice(errors.as_bytes());
    test.joined.no_value_anywhere(&[("the errors", &said)]);
}

#[test]
fn the_check_says_what_each_value_read_and_whether_the_matcher_opens() {
    let test = Test::new("secrets-check", Does::Hub);
    for (n, path) in ["acme/one", "acme/two"].into_iter().enumerate() {
        let (code, _, errors) = test.run(
            &["add", &format!("vault:{path}"), "--everywhere"],
            &test.value(n),
        );
        assert_eq!(code, Code::Done, "{errors}");
    }
    let (code, output, errors) = test.run(&["check"], b"");
    assert_eq!(code, Code::Done, "{errors}");
    let said = String::from_utf8(output.clone()).unwrap();
    assert!(
        said.contains("vault:acme/one  read") && said.contains("vault:acme/two  read"),
        "{said}"
    );
    assert!(
        said.contains("The matcher finds every guarded value"),
        "{said}"
    );
    // A value that left its store behind the vault is said, and closes nothing that was open.
    let gone: Vec<String> = entries(&test)
        .into_iter()
        .filter(|entry| entry.contains("acme/one"))
        .collect();
    for entry in &gone {
        test.joined.memory.0.lock().unwrap().remove(entry);
    }
    let (code, again, _) = test.run(&["check"], b"");
    assert_eq!(code, Code::Failed);
    let again = String::from_utf8(again).unwrap();
    assert!(
        again.contains("vault:acme/one  the store holds no such entry"),
        "{again}"
    );
    test.joined
        .no_value_anywhere(&[("the output", &[output, again.into_bytes()].concat())]);
    assert_eq!(segment(&handle("acme/one")), "vault%3Aacme%2Fone");
}

#[test]
fn the_check_says_that_the_matcher_is_closed_and_ends_with_1() {
    let test = Test::new("secrets-check-closed", Does::Hub);
    let (code, _, errors) = test.run(
        &["add", "vault:acme/closed", "--everywhere"],
        &test.value(0),
    );
    assert_eq!(code, Code::Done, "{errors}");
    // The key of the matcher is gone, and the store loses the one that the check makes anew, so
    // every value reads and the matcher stays closed.
    for entry in entries(&test) {
        if is_matcher(&entry) {
            test.joined.memory.0.lock().unwrap().remove(&entry);
        }
    }
    test.store.set(Stores::LosesTheKey);
    let (code, output, errors) = test.run(&["check"], b"");
    let said = String::from_utf8(output.clone()).unwrap();
    assert_eq!(code, Code::Failed, "{said}{errors}");
    assert!(said.contains("vault:acme/closed  read"), "{said}");
    assert!(
        said.contains("The matcher is closed, and the sanitizer holds texts back"),
        "{said}"
    );
    assert!(!said.contains("finds every guarded value"), "{said}");
    test.joined.no_value_anywhere(&[("the output", &output)]);
}

/// A check that takes another key of the matcher and cannot remove the one before stands. It says
/// what each value read all the same, and then names the entry, which it does not call a value.
#[test]
fn a_check_that_leaves_the_key_before_still_says_what_each_value_read() {
    let test = Test::new("secrets-check-stays", Does::Hub);
    for (n, path) in ["acme/one", "acme/two"].into_iter().enumerate() {
        let (code, _, errors) = test.run(
            &["add", &format!("vault:{path}"), "--everywhere"],
            &test.value(n),
        );
        assert_eq!(code, Code::Done, "{errors}");
    }
    let mut before = None;
    for entry in entries(&test) {
        if is_matcher(&entry) || entry.contains("acme/one") {
            test.joined.memory.0.lock().unwrap().remove(&entry);
        }
        if is_matcher(&entry) {
            before = Some(entry);
        }
    }
    let before = before.expect("the vault made a key of the matcher");
    test.store.set(Stores::RemovesNothing);
    let (code, output, errors) = test.run(&["check"], b"");
    let said = String::from_utf8(output.clone()).unwrap();
    assert_eq!(code, Code::Failed, "{said}{errors}");
    assert!(
        said.contains("vault:acme/one  the store holds no such entry")
            && said.contains("vault:acme/two  read")
            && said.contains("The matcher is closed"),
        "{said}"
    );
    assert!(
        errors.contains(&format!("the store did not remove the entry {before}"))
            && errors.contains("holds no value"),
        "{errors}"
    );
    test.joined
        .no_value_anywhere(&[("the output", &output), ("the errors", errors.as_bytes())]);
}

/// An output that does not write, as a closed pipe.
struct Closed;

impl io::Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Test {
    /// `hive secrets check` over an output that does not write: its code and its errors.
    fn checked_over_a_closed_pipe(&self) -> (Code, String) {
        let mut errors = Vec::new();
        let code = run(
            &["check"],
            self,
            &mut Streams {
                input: &mut io::empty(),
                output: &mut Closed,
                errors: &mut errors,
            },
        );
        (code, String::from_utf8(errors).unwrap())
    }
}

/// A check that leaves no entry fails where its output does not write.
#[test]
fn a_check_whose_output_does_not_write_fails() {
    let test = Test::new("secrets-check-unwritten", Does::Hub);
    let (code, _, errors) = test.run(&["add", "vault:acme/one", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let (code, errors) = test.checked_over_a_closed_pipe();
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(errors.contains("the output did not write"), "{errors}");
}

/// The entry that a check leaves is named also where its list has no reader, as no later command
/// names it.
#[test]
fn a_check_whose_output_does_not_write_still_names_the_entry_that_stays() {
    let test = Test::new("secrets-check-closed-pipe", Does::Hub);
    let (code, _, errors) = test.run(&["add", "vault:acme/one", "--everywhere"], &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
    let key = entries(&test).into_iter().find(|entry| is_matcher(entry));
    let key = key.expect("the vault made a key of the matcher");
    test.joined.memory.0.lock().unwrap().remove(&key);
    test.store.set(Stores::RemovesNothing);
    let (code, errors) = test.checked_over_a_closed_pipe();
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(errors.contains(&key), "{errors}");
}

/// Each command whose write of the book failed, and the reading after it, says that the change may
/// stand and that the log holds no event of it, removes no entry, and leaves the vault that an add
/// made.
#[test]
fn a_command_whose_book_does_not_write_or_read_says_that_the_log_holds_nothing() {
    let commands: [&[&str]; 4] = [
        &["add", "vault:acme/one", "--everywhere"],
        &["rotated", "vault:acme/one"],
        &["scope", "vault:acme/one", "--role", "reviewer"],
        &["remove", "vault:acme/one"],
    ];
    for words in commands {
        let first = words[0] == "add";
        let test = if first {
            Test::fresh("secrets-unread-book", Does::Hub)
        } else {
            Test::new("secrets-unread-book", Does::Hub)
        };
        if !first {
            let (code, _, errors) = test.run(commands[0], &test.value(0));
            assert_eq!(code, Code::Done, "{errors}");
        }
        let before = entries(&test);
        test.fails.set(Some("handles.json"));
        let (code, _, errors) = test.run(words, &test.value(1));
        assert_eq!(code, Code::Failed, "{words:?}: {errors}");
        assert!(
            errors.contains("it may hold this change or not")
                && errors.contains("The log holds no event of this change"),
            "{words:?}: {errors}"
        );
        assert!(!errors.contains("was taken away again"), "{errors}");
        let after = entries(&test);
        assert!(
            before.iter().all(|entry| after.contains(entry)),
            "{words:?}: {after:?}"
        );
        test.fails.set(None);
        assert!(test.vault(By::Person).unwrap().is_some(), "{words:?}");
    }
}

/// The first add of a home whose write of `known.json` failed, and the reading after it, leaves the
/// key of the matcher that it made and names it, and the vault stays with it. The add can be made
/// again.
#[test]
fn a_first_add_whose_key_may_be_recorded_leaves_the_vault() {
    let test = Test::fresh("secrets-unread-prints", Does::Hub);
    let words = ["add", "vault:acme/one", "--everywhere"];
    test.fails.set(Some("known.json"));
    let (code, _, errors) = test.run(&words, &test.value(0));
    assert_eq!(code, Code::Failed, "{errors}");
    let left: Vec<String> = entries(&test).into_iter().collect();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(
        is_matcher(&left[0]) && errors.contains(&left[0]),
        "{errors}"
    );
    assert!(!errors.contains("was taken away again"), "{errors}");
    test.fails.set(None);
    assert!(test.vault(By::Person).unwrap().is_some());
    let (code, _, errors) = test.run(&words, &test.value(0));
    assert_eq!(code, Code::Done, "{errors}");
}

/// The vault that an add made stays where its book may hold the add, and goes after any other
/// failure. The words say then that the log does not hold it.
#[test]
fn a_vault_whose_book_may_hold_its_first_add_stays() {
    let unread = || VaultError::Unread {
        why: "the folder was not synced".to_owned(),
        entries: vec!["hive/v/vault:acme/one.1".to_owned()],
    };
    let around = VaultError::Left {
        error: Box::new(unread()),
        entry: "hive/v/matcher.1".to_owned(),
        removal: BackendError::Missing,
    };
    for (error, stays) in [(unread(), true), (around, true), (VaultError::Busy, false)] {
        let test = Test::fresh("secrets-first-add", Does::Hub);
        let folder = crate::vault::folder(test.joined.home.folder());
        let words = not_added(test.made().unwrap(), true, &error);
        assert_eq!(folder.exists(), stays, "{words}");
        assert_eq!(
            words.ends_with("The log holds no event of this change"),
            stays,
            "{words}"
        );
        assert_eq!(words.contains("was taken away again"), !stays, "{words}");
    }
}

/// A command whose store does not answer names the handles whose values that store keeps and both
/// ways on: the store reached again, and the store given up, with each step in its order. The steps
/// lead out, and no value is in any of the words.
#[test]
fn a_command_without_its_store_names_what_the_store_keeps_and_both_ways_on() {
    let test = Test::new("secrets-away", Does::Hub);
    let mut said = Vec::new();
    let mut ran = |words: &[&str], n: usize| {
        let (code, output, errors) = test.run(words, &test.value(n));
        said.extend_from_slice(&output);
        said.extend_from_slice(errors.as_bytes());
        (code, String::from_utf8(output).unwrap(), errors)
    };
    let filed = [
        "add",
        "vault:acme/filed",
        "--backend",
        "file",
        "--everywhere",
    ];
    assert_eq!(
        ran(&["add", "vault:acme/kept", "--everywhere"], 0).0,
        Code::Done
    );
    assert_eq!(ran(&filed, 1).0, Code::Done);
    let new_in_the_file = ["add", "vault:acme/new", "--backend", "file", "--everywhere"];
    let commands: [&[&str]; 5] = [
        &["check"],
        &["add", "vault:acme/new", "--everywhere"],
        &new_in_the_file,
        &["rotated", "vault:acme/filed"],
        &["rotated", "vault:acme/kept"],
    ];

    for (stores, why, back, steps) in [
        (
            Stores::Away,
            "no store answers: no session bus answers",
            "run this where the store answers",
            "write system = \"none\" to vault.toml of the home, then remove each of these handles \
             with hive secrets remove, then run hive secrets check, then add them again",
        ),
        (
            Stores::NamedNone,
            "no store answers: vault.toml of the home names no store of the system",
            "take that line out of vault.toml and run this where the store answers",
            "is gone for good, remove each of these handles with hive secrets remove, then run hive \
             secrets check, then add them again",
        ),
    ] {
        test.store.set(stores);
        for words in commands {
            let (code, _, errors) = ran(words, 2);
            assert_eq!(code, Code::Failed, "{words:?}: {errors}");
            assert!(
                errors.contains(why) && errors.contains(back) && errors.contains(steps),
                "{words:?} names no way on: {errors}"
            );
            assert!(
                errors.contains("the store of the system, which keeps vault:acme/kept:")
                    && !errors.contains("acme/filed"),
                "{words:?} names another handle than the one that the store keeps: {errors}"
            );
        }
    }
    test.store.set(Stores::All);
    let (code, output, errors) = ran(&["check"], 2);
    assert_eq!(code, Code::Done, "the vault is as it was: {output}{errors}");

    // The way out of a store that is gone, as the words give it.
    test.store.set(Stores::NamedNone);
    let (code, output, errors) = ran(&["remove", "vault:acme/kept"], 2);
    assert_eq!(code, Code::Done, "a step of the way out fails: {errors}");
    assert!(
        errors.is_empty()
            && output.starts_with(
                "Removed vault:acme/kept. Nothing removed the value from the store of the system"
            )
            && output.contains("remove the entry hive/")
            && !output.contains("left its store")
            && !output.contains("the matcher")
            && output.ends_with(REVOKE),
        "{output}"
    );
    test.store.set(Stores::Away);
    let (code, _, errors) = ran(&["check"], 2);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("the key of the matcher may be in the store of the system: ")
            && errors.contains(
                "write system = \"none\" to vault.toml of the home, then run hive secrets check"
            ),
        "{errors}"
    );
    test.store.set(Stores::NamedNone);
    let (code, _, errors) = ran(&["add", "vault:acme/kept", "--everywhere"], 0);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(
        errors.contains("is gone for good, run hive secrets check") && !errors.contains("missing"),
        "an add names another way on than the check: {errors}"
    );
    for (words, n) in [
        (&["check"][..], 2),
        (&["add", "vault:acme/kept", "--everywhere"][..], 0),
        (&["check"][..], 2),
    ] {
        let (code, output, errors) = ran(words, n);
        assert_eq!(code, Code::Done, "{words:?}: {output}{errors}");
    }
    test.joined.no_value_anywhere(&[("what is said", &said)]);
}

/// A removal whose store does not remove the entry says so in the words that fit it: the change is
/// done, the value is not said to have left its store, and the entry that stays is named. It ends
/// with 1, as the person has that entry to remove.
#[test]
fn a_removal_whose_store_keeps_the_entry_does_not_say_that_the_value_left() {
    for (word, stores, why) in [
        ("secrets-stays", Stores::RemovesNothing, "removes nothing"),
        ("secrets-stays-away", Stores::Away, "no session bus answers"),
    ] {
        let test = Test::new(word, Does::Hub);
        let (code, _, errors) =
            test.run(&["add", "vault:acme/kept", "--everywhere"], &test.value(0));
        assert_eq!(code, Code::Done, "{errors}");
        test.store.set(stores);
        let (code, output, errors) = test.run(&["remove", "vault:acme/kept"], b"");
        let output = String::from_utf8(output).unwrap();
        assert_eq!(code, Code::Failed, "{stores:?}: {output}{errors}");
        assert!(
            output.starts_with("Removed vault:acme/kept.")
                && !output.contains("left its store")
                && output.ends_with(REVOKE),
            "{stores:?}: {output}"
        );
        assert!(
            errors.contains("the store did not remove the entry hive/")
                && errors.contains(why)
                && errors.contains("store's own tool"),
            "{stores:?}: {errors}"
        );
    }
}

/// An undo after which the book does not read says that the change may stand, and calls no entry one
/// that no handle names: it may be the one in use.
#[test]
fn an_undo_that_may_not_have_been_written_calls_no_entry_unused() {
    let unread = VaultError::Unread {
        why: "the folder was not synced".to_owned(),
        entries: vec!["hive/v/vault:acme/one.1".to_owned()],
    };
    let words = not_taken_back(&unread, None, true, "the log holds no event of");
    assert!(
        words.starts_with("The change may not have been taken back: ")
            && words.contains("the book may name the entry hive/v/vault:acme/one.1")
            && words.ends_with("Where the book holds the change, the log holds no event of it."),
        "{words}"
    );
    assert!(!words.contains("no handle names it"), "{words}");
}

#[test]
fn the_usage_fits_80_columns() {
    for line in crate::cli::secrets::words::USAGE.lines() {
        assert!(line.chars().count() <= 80, "{line}");
    }
}
