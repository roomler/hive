//! The secret service of Linux, on a private bus with a keyring of the test or a fake of the test
//! (`fake`), and with no bus.

mod calls;
mod fake;
/// The calls of the store, which it shows to nobody, for the one test that asks what they hold.
#[path = "../../src/backends/system/linux/calls.rs"]
#[allow(dead_code, reason = "the test needs one of them")]
mod of_the_store;
mod relay;

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hive_vault::backends::file::FileStore;
use hive_vault::backends::system::linux::SecretService;
use hive_vault::backends::system::{self, SystemPlace};
use hive_vault::backends::{
    Backend, BackendError, BackendKind, Backends, Interaction, Secret, contract,
};
use hive_vault::folder::Folder;
use hive_vault::handles::EntryName;
use zbus::{Connection, block_on};

use self::calls::{Object, OwnedObjectPath, OwnedValue, Value, connect};
use self::fake::{Asked, Fake, Setting};
use super::{Scratch, TestFiles, entry, fresh_vault};

/// The password of the keyring of the test, which holds invented values alone.
const PASSWORD: &[u8] = b"invented-password-of-a-test-keyring";

/// Held while a test of this module starts a process, and by the test of a socket that nobody
/// listens on for as long as its listener lives. A child holds a copy of every descriptor of the
/// tests from its start until it runs its program. So the listener that the test has dropped could
/// still take a connection in the child of a test beside it, and reset it once the child runs its
/// program: the socket would not be stale yet, and the store would read a refusal in the handshake.
/// The test of a bus that closes its connection does not hold it, since a reset is what it tests.
static STARTS: Mutex<()> = Mutex::new(());

/// The lock of the starts of processes ([`STARTS`]), also where a test that held it failed.
fn starts_held() -> MutexGuard<'static, ()> {
    STARTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the bus of a test starts at the first call to the name of the secret service.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Starts {
    /// A keyring daemon of the test.
    Keyring,
    /// A program of the test that ends at once, so that the bus fails to start the service.
    Broken,
    /// Nothing: nobody owns the name, or a fake of the test owns it.
    Nothing,
}

/// A session bus of the test, with a keyring daemon of the test where it starts one, and with
/// every file of both in its temporary folder. The bus starts the keyring at the first call to its
/// name, and holds that call until the keyring owns the name, so the test waits for nothing; the
/// keyring ends with its bus.
struct PrivateService {
    bus: Child,
    address: String,
    _scratch: Scratch,
}

impl PrivateService {
    fn start(test: &str, starts: Starts) -> Self {
        let scratch = Scratch::new(test);
        let home = scratch.path();
        for folder in ["run", "data", "config", "cache", "services"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let program = home.join("service");
        match starts {
            Starts::Keyring => {
                let found = {
                    let _starts = starts_held();
                    Command::new("gnome-keyring-daemon")
                        .arg("--version")
                        .output()
                };
                assert!(
                    found.is_ok_and(|said| said.status.success()),
                    "gnome-keyring-daemon, which the store tests of Linux need: CI installs it (docs/testing.md)"
                );
                std::fs::write(home.join("password"), PASSWORD).unwrap();
                std::fs::write(&program, format!(
                    "#!/bin/sh\nexec gnome-keyring-daemon --foreground --unlock --components=secrets < \"{}\" 2> \"{}\"\n",
                    home.join("password").display(),
                    home.join("keyring.log").display()
                )).unwrap();
            }
            Starts::Broken => std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap(),
            Starts::Nothing => {}
        }
        if starts != Starts::Nothing {
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::write(
                home.join("services/org.freedesktop.secrets.service"),
                format!(
                    "[D-BUS Service]\nName=org.freedesktop.secrets\nExec={}\n",
                    program.display()
                ),
            )
            .unwrap();
        }
        let config = home.join("bus.conf");
        std::fs::write(&config, format!(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n<busconfig><type>session</type><listen>unix:path={}</listen><auth>EXTERNAL</auth><servicedir>{}</servicedir><policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n",
            home.join("bus").display(),
            home.join("services").display()
        )).unwrap();
        let mut bus = {
            let mut command = isolated(Command::new("dbus-daemon"), home);
            command
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--print-address=1"])
                .stdout(Stdio::piped())
                .stderr(std::fs::File::create(home.join("bus.log")).unwrap());
            let _starts = starts_held();
            command.spawn().expect(
                "dbus-daemon, which the store tests of Linux need: CI installs it (docs/testing.md)",
            )
        };
        // The bus prints its address once it listens.
        let mut address = String::new();
        BufReader::new(bus.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        let address = address.trim().to_owned();
        assert!(
            !address.is_empty(),
            "the bus of the test printed no address"
        );
        Self {
            bus,
            address,
            _scratch: scratch,
        }
    }

    /// A connection of the test to the bus, for the calls that the store never makes. Its first call
    /// to the service is made, as the store makes its own: a keyring daemon under load can take it
    /// for the call of nobody, and answer that there is no default collection.
    fn connection(&self) -> Connection {
        let bus = connect(&self.address);
        let service = Object::new(
            &bus,
            "/org/freedesktop/secrets",
            "org.freedesktop.Secret.Service",
        );
        let _: OwnedObjectPath = service.call("ReadAlias", &("default",)).unwrap();
        bus
    }

    fn place(&self) -> SystemPlace {
        SystemPlace::Bus(self.address.clone())
    }
}

impl Drop for PrivateService {
    fn drop(&mut self) {
        let _ = self.bus.kill();
        let _ = self.bus.wait();
    }
}

/// A command with no variable of the person's environment but the path of the programs, and with
/// its home and the folders of XDG in the folder of the test.
fn isolated(mut command: Command, home: &Path) -> Command {
    command
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .stdin(Stdio::null());
    command
}

#[test]
fn a_private_secret_service_keeps_the_contract() {
    let service = PrivateService::start("service", Starts::Keyring);
    let store = system::open(&service.place(), Interaction::Refused).unwrap();
    contract::check(store.as_ref(), &fresh_vault()).unwrap();
}

#[test]
fn a_handle_is_added_used_and_removed_in_a_private_secret_service() {
    let service = PrivateService::start("handle-service", Starts::Keyring);
    let store = system::open(&service.place(), Interaction::Refused).unwrap();
    let apart = system::open(&service.place(), Interaction::Refused).unwrap();
    let scratch = Scratch::new("handle-service-vault");
    super::handle::added_used_and_removed(&scratch, Ok(store), Some(apart.as_ref()));
}

#[test]
fn a_handle_is_added_used_and_removed_in_the_encrypted_file_where_no_bus_answers() {
    let scratch = Scratch::new("handle-no-bus");
    let nowhere = format!("unix:path={}", scratch.path().join("no-bus").display());
    let system = system::open(&SystemPlace::Bus(nowhere), Interaction::Refused);
    assert!(
        matches!(system, Err(BackendError::Unavailable(_))),
        "{:?}",
        system.as_ref().err()
    );
    super::handle::added_used_and_removed(&scratch, system, None);
}

#[test]
fn a_locked_collection_is_refused_without_a_prompt() {
    let service = PrivateService::start("locked", Starts::Keyring);
    let store = system::open(&service.place(), Interaction::Refused).unwrap();
    let kept = entry(&fresh_vault(), "vault:stores/locked");
    store
        .put(&kept, &Secret::new(b"invented".to_vec()))
        .unwrap();

    let bus = service.connection();
    let secrets = |path: &str, interface: &str| Object::new(&bus, path, interface);
    let service_proxy = secrets("/org/freedesktop/secrets", "org.freedesktop.Secret.Service");
    let collection: OwnedObjectPath = service_proxy.call("ReadAlias", &("default",)).unwrap();
    let _: (Vec<OwnedObjectPath>, OwnedObjectPath) = service_proxy
        .call("Lock", &(vec![collection.clone()],))
        .unwrap();

    assert_eq!(store.get(&kept).err(), Some(BackendError::Asks));
    assert_eq!(
        store.put(&kept, &Secret::new(b"other".to_vec())),
        Err(BackendError::Asks)
    );
    assert_eq!(store.remove(&kept), Err(BackendError::Asks));
    let locked: bool = secrets(collection.as_str(), "org.freedesktop.Secret.Collection")
        .is("Locked")
        .unwrap();
    assert!(locked, "no prompt unlocked the collection");
}

#[test]
fn two_items_of_one_entry_are_refused() {
    let service = PrivateService::start("two-items", Starts::Keyring);
    let store = system::open(&service.place(), Interaction::Refused).unwrap();
    let twice = entry(&fresh_vault(), "vault:stores/twice");
    let bus = service.connection();
    let secrets = |path: &str, interface: &str| Object::new(&bus, path, interface);
    let service_proxy = secrets("/org/freedesktop/secrets", "org.freedesktop.Secret.Service");
    let collection: OwnedObjectPath = service_proxy.call("ReadAlias", &("default",)).unwrap();
    let (_, session): (OwnedValue, OwnedObjectPath) = service_proxy
        .call("OpenSession", &("plain", Value::from("")))
        .unwrap();
    let attributes = HashMap::from([
        ("hive-vault", twice.vault().as_str().to_owned()),
        ("handle", twice.account().to_owned()),
    ]);
    for label in ["one", "two"] {
        let properties = HashMap::from([
            ("org.freedesktop.Secret.Item.Label", Value::from(label)),
            (
                "org.freedesktop.Secret.Item.Attributes",
                Value::from(attributes.clone()),
            ),
        ]);
        let secret = (
            session.clone(),
            Vec::<u8>::new(),
            label.as_bytes().to_vec(),
            "text/plain",
        );
        let _: (OwnedObjectPath, OwnedObjectPath) =
            secrets(collection.as_str(), "org.freedesktop.Secret.Collection")
                .call("CreateItem", &(properties, secret, false))
                .unwrap();
    }
    let answer = store.get(&twice);
    assert!(
        matches!(answer, Err(BackendError::Failed(ref why)) if why.contains("2 items of one entry")),
        "{answer:?}"
    );
}

#[test]
fn no_session_bus_gives_no_store_and_the_vault_takes_the_file() {
    let scratch = Scratch::new("no-bus");
    let nowhere = format!("unix:path={}", scratch.path().join("no-bus").display());
    let system = system::open(&SystemPlace::Bus(nowhere), Interaction::Refused);
    assert!(
        matches!(system, Err(BackendError::Unavailable(_))),
        "{:?}",
        system.as_ref().err()
    );
    let backends = Backends {
        system,
        file: Box::new(FileStore::new(
            Folder::at(scratch.path().join("vault")),
            Arc::new(TestFiles),
        )),
    };
    assert_eq!(backends.default_kind(), BackendKind::File);
    let kept = entry(&fresh_vault(), "vault:stores/file");
    let store = backends.of(backends.default_kind()).unwrap();
    store
        .put(&kept, &Secret::new(b"invented".to_vec()))
        .unwrap();
    assert_eq!(
        store.get(&kept).unwrap().expose(<[u8]>::to_vec),
        b"invented"
    );
}

/// The store over a fake of the test, opened with `interaction`.
fn over_a_fake(
    test: &str,
    setting: Setting,
    interaction: Interaction,
) -> (PrivateService, Fake, Box<dyn Backend>) {
    let service = PrivateService::start(test, Starts::Nothing);
    let fake = Fake::serve(&service.address, setting);
    let store = system::open(&service.place(), interaction).unwrap();
    (service, fake, store)
}

/// gnome-keyring can end at a first call that opens a session, and with it what the person unlocked.
#[test]
fn the_first_call_to_the_service_only_reads() {
    let (_service, fake, _store) =
        over_a_fake("first-call", Setting::default(), Interaction::Refused);
    assert_eq!(fake.first(), Some("ReadAlias"));
}

#[test]
fn a_locked_item_in_an_open_collection_is_refused_without_a_prompt() {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        ..Setting::default()
    };
    let (_service, fake, store) = over_a_fake("locked-item", setting, Interaction::Refused);
    let kept = entry(&fresh_vault(), "vault:stores/locked-item");
    assert_eq!(store.get(&kept).err(), Some(BackendError::Asks));
    assert_eq!(store.remove(&kept), Err(BackendError::Asks));
    assert_eq!(
        fake.asked(),
        Asked::default(),
        "no unlock, no prompt, no read"
    );
}

#[test]
fn a_prompt_that_a_call_hands_back_is_dismissed_where_nobody_may_be_asked() {
    let setting = Setting {
        prompts: true,
        ..Setting::default()
    };
    let (_service, fake, store) = over_a_fake("dismissed", setting, Interaction::Refused);
    let kept = entry(&fresh_vault(), "vault:stores/dismissed");
    assert_eq!(
        store.put(&kept, &Secret::new(b"invented".to_vec())),
        Err(BackendError::Asks)
    );
    assert_eq!(store.remove(&kept), Err(BackendError::Asks));
    assert_eq!(
        fake.asked(),
        Asked {
            dismissals: 2,
            writes: 1,
            ..Asked::default()
        },
        "each prompt is dismissed and none is shown"
    );
}

#[test]
fn where_a_person_is_there_the_prompt_is_shown_and_a_dismissal_refuses() {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        person_dismisses: true,
        ..Setting::default()
    };
    let (_service, fake, store) = over_a_fake("person", setting, Interaction::Allowed);
    let kept = entry(&fresh_vault(), "vault:stores/person");
    let refused = store.get(&kept);
    assert!(
        matches!(refused, Err(BackendError::Failed(ref why)) if why.contains("dismissed")),
        "{:?}",
        refused.err()
    );
    assert_eq!(
        fake.asked(),
        Asked {
            unlocks: 1,
            prompts: 1,
            ..Asked::default()
        }
    );

    fake.person_dismisses(false);
    let read = store.get(&kept).unwrap();
    assert_eq!(read.expose(<[u8]>::to_vec), fake::VALUE);
    assert_eq!(
        fake.asked(),
        Asked {
            unlocks: 2,
            prompts: 2,
            reads: 1,
            ..Asked::default()
        }
    );
}

#[test]
fn a_prompt_ends_where_the_service_leaves_the_bus() {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        leaves_at_prompt: true,
        ..Setting::default()
    };
    let (_service, fake, store) = over_a_fake("leaves", setting, Interaction::Allowed);
    let kept = entry(&fresh_vault(), "vault:stores/leaves");
    let ended = store.get(&kept);
    assert!(
        matches!(ended, Err(BackendError::Failed(ref why)) if why.contains("closed before")),
        "{:?}",
        ended.err()
    );
    assert_eq!(fake.asked().prompts, 1);
}

/// What a read gives where the service answers the call of its prompt only once the person has
/// answered, and the person takes longer than a call may.
fn after_a_slow_person(test: &str, dismisses: bool) -> Result<Vec<u8>, BackendError> {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        ..Setting::default()
    };
    let (service, fake, _store) = over_a_fake(test, setting, Interaction::Allowed);
    let kept = entry(&fresh_vault(), "vault:stores/slow-person");
    let silent = service._scratch.path().join("silent");
    let _listener = std::os::unix::net::UnixListener::bind(&silent).unwrap();
    let silent = SystemPlace::Bus(format!("unix:path={}", silent.display()));
    let mut last = Err(BackendError::Missing);
    // Where the machine is so slow that the bound ends another call, the next is longer.
    for tenths in [2, 20, 200] {
        let bound = Duration::from_millis(100 * tenths);
        let (tells, told) = std::sync::mpsc::channel();
        fake.holds_prompts(tells);
        last = std::thread::scope(|scope| {
            let read = scope.spawn(|| {
                SecretService::open_within(&service.place(), Interaction::Allowed, bound)
                    .and_then(|store| store.get(&kept))
                    .map(|value| value.expose(<[u8]>::to_vec))
            });
            while told.recv_timeout(Duration::from_millis(10)).is_err() {
                if read.is_finished() {
                    return read.join().unwrap();
                }
            }
            // The bound passes twice while the person thinks: a bus that says nothing keeps it.
            for _ in 0..2 {
                let ended = SecretService::open_within(&silent, Interaction::Refused, bound);
                assert!(ended.is_err());
            }
            assert!(!read.is_finished(), "the read ended before the person did");
            fake.person_answers(dismisses);
            read.join().unwrap()
        });
        let late = |why: &str| why.contains("did not answer in time");
        if !matches!(last, Err(BackendError::Failed(ref why)) if late(why)) {
            break;
        }
    }
    last
}

#[test]
fn a_person_has_longer_for_a_prompt_than_a_call_has() {
    let read = after_a_slow_person("slow-person", false);
    assert_eq!(read, Ok(fake::VALUE.to_vec()));
}

#[test]
fn a_dismissal_that_only_the_answer_of_the_prompt_says_is_a_refusal() {
    let read = after_a_slow_person("slow-dismissal", true);
    assert!(
        matches!(read, Err(BackendError::Failed(ref why)) if why.contains("the error ")),
        "{read:?}"
    );
}

/// A store over a fake whose write goes on past the bound: the store has said that no answer came,
/// and the fake may still do the write.
fn after_a_late_write(
    test: &str,
    then: impl FnOnce(&PrivateService, &Fake, &SecretService, &EntryName),
) {
    // Where the machine is so slow that the bound ends another call, the next is longer.
    for tenths in [2, 20, 200] {
        let (service, fake, _store) = over_a_fake(
            &format!("{test}-{tenths}"),
            Setting::default(),
            Interaction::Refused,
        );
        fake.holds_writes();
        let bound = Duration::from_millis(100 * tenths);
        let Ok(store) = SecretService::open_within(&service.place(), Interaction::Refused, bound)
        else {
            continue;
        };
        let kept = entry(&fresh_vault(), "vault:stores/late");
        let written = store.put(&kept, &Secret::new(b"invented".to_vec()));
        assert!(
            matches!(written, Err(BackendError::Failed(_))),
            "{written:?}"
        );
        if fake.write_came() {
            return then(&service, &fake, &store, &kept);
        }
    }
    panic!("no write came to the fake");
}

#[test]
fn a_write_that_is_done_after_the_bound_is_taken_back() {
    after_a_late_write("late-write", |_, fake, store, kept| {
        fake.does_the_write();
        assert_eq!(store.remove(kept), Ok(()));
        assert!(!fake.keeps_the_write(), "the value stays in the keyring");
        assert_eq!(store.remove(kept), Ok(()), "nothing is left to look for");
    });
}

#[test]
fn a_write_that_is_refused_after_the_bound_left_nothing() {
    after_a_late_write("late-refusal", |_, fake, store, kept| {
        fake.refuses_the_write();
        assert_eq!(store.remove(kept), Ok(()));
    });
}

/// The message holds one end of a pair of sockets, and the other reads its end once nobody holds the
/// message any more: not the thread that waits, not the bus, and not the program that is asked.
#[test]
fn a_call_that_is_not_answered_does_not_keep_its_message() {
    let service = PrivateService::start("kept-message", Starts::Nothing);
    let silent = connect(&service.address);
    block_on(silent.request_name("org.example.Silent")).unwrap();
    // Long, so that a message that is kept fails the test and does not hang it.
    let enough = Duration::from_secs(20);
    let store = of_the_store::Connection::at(&service.address, enough).unwrap();

    let (mut witness, held) = UnixStream::pair().unwrap();
    #[allow(deprecated, reason = "version 6 has it under another name as well")]
    let body = zbus::zvariant::OwnedFd::from(OwnedFd::from(held));
    let path = OwnedObjectPath::try_from("/invented").unwrap();
    let answer = store
        .begin(
            "org.example.Silent",
            &path,
            "org.example.Silent",
            "Keep",
            &body,
        )
        .unwrap();
    drop(body);

    witness.set_read_timeout(Some(enough)).unwrap();
    let read = witness.read(&mut [0]);
    assert_eq!(read.ok(), Some(0), "the message is still held");
    assert!(
        answer.within(Duration::ZERO).is_none(),
        "the call still waits"
    );
}

/// Whether `removed` says that a write may have been done, whose item is not there.
fn may_have_been_done(removed: &Result<(), BackendError>) -> bool {
    matches!(removed, Err(BackendError::Failed(why)) if why.contains("may have been done"))
}

#[test]
fn a_write_that_another_service_took_with_it_is_not_said_to_be_removed() {
    for (test, answered) in [("answered-and-left", true), ("left-and-done", false)] {
        after_a_late_write(test, |service, fake, store, kept| {
            if answered {
                fake.does_the_write();
            }
            fake.leaves();
            let next = Fake::serve(&service.address, Setting::default());
            next.holds_writes();
            // Asked again, the store says it again: it learns no more.
            for _ in 0..3 {
                let removed = store.remove(kept);
                assert!(may_have_been_done(&removed), "{test}: {removed:?}");
            }
            fake.does_the_write();
            assert!(fake.keeps_the_write());
        });
    }
}

#[test]
fn a_write_that_nobody_knows_the_end_of_is_not_said_to_be_removed() {
    after_a_late_write("unknown-write", |_, fake, store, kept| {
        let removed = store.remove(kept);
        // Which of the two would be done last is not known either.
        let again = store.put(kept, &Secret::new(b"other".to_vec()));
        assert_eq!(again, removed);
        fake.does_the_write();
        assert!(fake.keeps_the_write());
        assert!(
            matches!(removed, Err(BackendError::Failed(ref why)) if why.contains("may still")),
            "{removed:?}"
        );
        // Asked again, the store knows.
        assert_eq!(store.remove(kept), Ok(()));
        assert!(!fake.keeps_the_write(), "the value stays in the keyring");
    });
}

#[test]
fn a_write_ends_where_the_service_leaves_the_bus() {
    let setting = Setting {
        leaves_at_write: true,
        ..Setting::default()
    };
    let (service, _fake, store) = over_a_fake("leaves-write", setting, Interaction::Refused);
    let kept = entry(&fresh_vault(), "vault:stores/leaves-write");
    let written = store.put(&kept, &Secret::new(b"invented".to_vec()));
    assert!(
        matches!(written, Err(BackendError::Failed(ref why)) if why.contains("failed connection")),
        "{written:?}"
    );
    let next = Fake::serve(&service.address, Setting::default());
    next.holds_writes();
    let removed = store.remove(&kept);
    assert!(may_have_been_done(&removed), "{removed:?}");
}

#[test]
fn a_removal_that_is_not_answered_says_that_the_entry_may_be_gone() {
    for tenths in [2, 20, 200] {
        let setting = Setting {
            leaves_removals: true,
            ..Setting::default()
        };
        let (service, fake, _store) = over_a_fake(
            &format!("late-removal-{tenths}"),
            setting,
            Interaction::Refused,
        );
        let bound = Duration::from_millis(100 * tenths);
        let removed = SecretService::open_within(&service.place(), Interaction::Refused, bound)
            .and_then(|store| store.remove(&entry(&fresh_vault(), "vault:stores/late-removal")));
        if fake.asked().unanswered > 0 {
            assert!(
                matches!(removed, Err(BackendError::Failed(ref why)) if why.contains("may be gone")),
                "{removed:?}"
            );
            return;
        }
    }
    panic!("no removal came to the fake");
}

/// The signal of a prompt is what counts, and the error that answers the call right behind it is
/// not: which of the two the store sees first is a matter of chance, so it is asked many times.
#[test]
fn what_the_person_said_counts_before_an_error_that_comes_behind_it() {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        errs_after_prompt: true,
        ..Setting::default()
    };
    let (_service, _fake, store) = over_a_fake("error-behind", setting, Interaction::Allowed);
    let kept = entry(&fresh_vault(), "vault:stores/error-behind");
    for round in 0..200 {
        let read = store.get(&kept).map(|value| value.expose(<[u8]>::to_vec));
        assert_eq!(read, Ok(fake::VALUE.to_vec()), "round {round}");
    }
}

#[test]
fn an_error_that_answers_another_call_leaves_the_prompt() {
    let setting = Setting {
        item_locked: true,
        prompts: true,
        ..Setting::default()
    };
    let (_service, fake, store) = over_a_fake("another-call", setting, Interaction::Allowed);
    let kept = entry(&fresh_vault(), "vault:stores/another-call");
    let (tells, told) = std::sync::mpsc::channel();
    fake.holds_prompts(tells);
    let read = std::thread::scope(|scope| {
        let read = scope.spawn(|| store.get(&kept).map(|value| value.expose(<[u8]>::to_vec)));
        told.recv().unwrap();
        fake.refuses_sessions(true);
        let other = store.put(&kept, &Secret::new(b"invented".to_vec()));
        assert!(
            matches!(other, Err(BackendError::Failed(ref why)) if why.contains("AccessDenied")),
            "{other:?}"
        );
        fake.refuses_sessions(false);
        fake.person_answers(false);
        read.join().unwrap()
    });
    assert_eq!(read, Ok(fake::VALUE.to_vec()));
}

#[test]
fn each_session_is_closed() {
    let (_service, fake, store) = over_a_fake("sessions", Setting::default(), Interaction::Refused);
    let kept = entry(&fresh_vault(), "vault:stores/sessions");
    store.get(&kept).unwrap();
    store
        .put(&kept, &Secret::new(b"invented".to_vec()))
        .unwrap();
    // One at the opening, and one for each of the two.
    let sessions = fake.sessions();
    assert_eq!((sessions.opened, sessions.closed), (3, 3));
}

#[test]
fn a_service_that_takes_a_call_and_never_answers_is_a_refusal() {
    // Where the machine is so slow that the bound ends the connecting, the next is longer.
    for tenths in [2, 20, 200] {
        let setting = Setting {
            says_nothing: true,
            ..Setting::default()
        };
        let service = PrivateService::start(&format!("says-nothing-{tenths}"), Starts::Nothing);
        let fake = Fake::serve(&service.address, setting);
        let bound = Duration::from_millis(100 * tenths);
        let answer =
            SecretService::open_within(&service.place(), Interaction::Refused, bound).map(drop);
        let Err(BackendError::Failed(why)) = answer else {
            panic!("{answer:?}");
        };
        if fake.asked().unanswered > 0 {
            assert_eq!(why, "the secret service did not answer in time");
            assert_eq!(fake.asked().unanswered, 1, "no second call after the first");
            return;
        }
    }
    panic!("no call came to the fake");
}

#[test]
fn a_bus_that_never_answers_is_a_refusal() {
    let scratch = Scratch::new("silent-bus");
    let path = scratch.path().join("bus");
    // The system takes the connection for the listener, which never looks at it.
    let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let place = SystemPlace::Bus(format!("unix:path={}", path.display()));
    let bound = Duration::from_millis(100);
    let answer = SecretService::open_within(&place, Interaction::Refused, bound).map(drop);
    assert_eq!(
        answer,
        Err(BackendError::Failed(
            "the session bus did not answer in time".to_owned()
        ))
    );
}

#[test]
fn only_a_bus_with_no_service_is_no_store_and_a_service_that_refuses_is_a_refusal() {
    for (test, starts) in [("nobody", Starts::Nothing), ("broken", Starts::Broken)] {
        let service = PrivateService::start(test, starts);
        let answer = system::open(&service.place(), Interaction::Refused);
        assert!(
            matches!(answer, Err(BackendError::Unavailable(_))),
            "{test}: {:?}",
            answer.err()
        );
    }

    let service = PrivateService::start("refuses", Starts::Nothing);
    let _fake = Fake::serve(
        &service.address,
        Setting {
            refuses_sessions: true,
            ..Setting::default()
        },
    );
    let refused = system::open(&service.place(), Interaction::Refused);
    assert!(
        matches!(refused, Err(BackendError::Failed(ref why)) if why.contains("AccessDenied")),
        "{:?}",
        refused.as_ref().err()
    );
    let scratch = Scratch::new("refuses-file");
    let backends = Backends {
        system: refused,
        file: Box::new(FileStore::new(
            Folder::at(scratch.path().join("vault")),
            Arc::new(TestFiles),
        )),
    };
    assert_eq!(backends.default_kind(), BackendKind::System);
    assert!(backends.of(backends.default_kind()).is_err());
}

/// RUSTSEC-2026-0724: such a message cut the store off from the bus, and each call after it failed.
#[test]
fn a_message_with_an_unknown_header_field_leaves_the_store_on_the_bus() {
    let service = PrivateService::start("unknown-field", Starts::Nothing);
    let _fake = Fake::serve(&service.address, Setting::default());
    let scratch = Scratch::new("unknown-field-relay");
    let path = scratch.path().join("bus");
    relay::start(&path, &service.address);
    let place = SystemPlace::Bus(format!("unix:path={}", path.display()));
    let store = system::open(&place, Interaction::Refused).unwrap();
    let kept = entry(&fresh_vault(), "vault:stores/unknown-field");
    store.get(&kept).unwrap();
}

#[test]
fn a_bus_that_closes_the_connection_at_once_is_a_refusal() {
    let scratch = Scratch::new("closing-bus");
    let path = scratch.path().join("bus");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    // Accepts one connection, reads the first byte of its handshake and closes it with the rest
    // unread, so that the connection always ends in the same way: it is reset once it has written.
    let _closer = std::thread::spawn(move || {
        if let Some(Ok(mut stream)) = listener.incoming().next() {
            let _ = std::io::Read::read(&mut stream, &mut [0]);
        }
    });
    let answer = system::open(
        &SystemPlace::Bus(format!("unix:path={}", path.display())),
        Interaction::Refused,
    );
    assert!(
        matches!(answer, Err(BackendError::Failed(_))),
        "{:?}",
        answer.err()
    );
}

#[test]
fn a_bus_reached_through_a_file_is_a_refusal() {
    let scratch = Scratch::new("bus-through-a-file");
    let file = scratch.path().join("file");
    std::fs::write(&file, b"invented").unwrap();
    // The connection fails with "not a directory", for root too, and never reaches a bus.
    let answer = system::open(
        &SystemPlace::Bus(format!("unix:path={}", file.join("bus").display())),
        Interaction::Refused,
    );
    assert!(
        matches!(answer, Err(BackendError::Failed(_))),
        "{:?}",
        answer.err()
    );
}

#[test]
fn a_bus_whose_socket_nobody_listens_on_is_no_store() {
    let scratch = Scratch::new("stale-bus");
    let path = scratch.path().join("bus");
    {
        // No test starts a process while the listener lives, so no child holds a copy of it.
        let _starts = starts_held();
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    }
    assert!(path.exists(), "the socket stays after its listener");
    let answer = system::open(
        &SystemPlace::Bus(format!("unix:path={}", path.display())),
        Interaction::Refused,
    );
    assert!(
        matches!(answer, Err(BackendError::Unavailable(_))),
        "{:?}",
        answer.err()
    );
}
