//! The tests of the words, the value and the list of `hive secrets`. The values are the invented
//! values of the kit's canary, the store is one in memory of the test's own, and the folder of the
//! vault is one of the test's own.

mod flow;

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::secret::{Delivery, Guard};
use hive_core::handle::{Backend as BackendKind, Handle, Reach, Scope};
use hive_core::id::{NodeId, ProjectId};
use hive_core::name::RoleName;
use hive_core::time::Timestamp;
use hive_testkit::canary::Canary;
use hive_vault::backends::{Backend, BackendError, MOST, Secret};
use hive_vault::folder::{PlainFiles, SeededKeys};
use hive_vault::handles::{EntryName, Mark, Record};
use hive_vault::vault::{Add, Opening, Vault};
use proptest::prelude::*;

use super::list::{self, EMPTY};
use super::value::{self, NoValue};
use super::words::{self, Asked, COMMANDS, Wrong};
use crate::cli::out::text::{WIDTH, width_of};

/// The seed of the canary values.
const SEED: u64 = 29;

/// The handle `vault:<path>`.
fn handle(path: &str) -> Handle {
    Handle::try_from(format!("vault:{path}")).unwrap()
}

/// A scope of every project, role and node.
fn everything() -> Scope {
    Scope {
        projects: Reach::Every {},
        roles: Reach::Every {},
        nodes: Reach::Every {},
    }
}

/// The canary value `n` as text.
fn value(canary: &Canary, n: usize) -> String {
    String::from_utf8(canary.values()[n].clone()).unwrap()
}

/// No word of `hive secrets` takes a value: a word after the handle, or after a command that takes
/// none, is refused, and its error does not hold it. No word of the command is named for a value.
#[test]
fn no_word_of_hive_secrets_takes_a_value() {
    let canary = Canary::new(SEED, 1);
    let planted = value(&canary, 0);
    let lines: [&[&str]; 9] = [
        &["add", "vault:acme/db", &planted],
        &["add", "vault:acme/db", "--delivery", "helper", &planted],
        &["rotated", "vault:acme/db", &planted],
        &["scope", "vault:acme/db", &planted],
        &["remove", "vault:acme/db", &planted],
        &["helper", "vault:acme/db", &planted],
        &["list", &planted],
        &["check", &planted],
        &["add", "vault:acme/db", "--value", &planted],
    ];
    for line in lines {
        let wrong = words::read(line).unwrap_err();
        assert!(
            matches!(wrong, Wrong::NotAWord { .. }),
            "{line:?} gave {wrong:?}"
        );
        let shown = wrong.to_string();
        assert!(
            canary.search("error", shown.as_bytes()).is_empty(),
            "{shown}"
        );
    }
    for word in [
        words::BACKEND,
        words::DELIVERY,
        words::PROJECT,
        words::ROLE,
        words::NODE,
        words::EVERYWHERE,
    ] {
        for named in ["value", "secret", "password", "token", "key"] {
            assert!(!word.contains(named), "{word} is named for a value");
        }
    }
}

/// A text where a handle, a command or the value of a word belongs is not repeated in the error,
/// as it may be a value typed in the wrong place.
#[test]
fn a_text_where_a_handle_belongs_is_not_repeated_in_the_error() {
    let canary = Canary::new(SEED, 1);
    let planted = value(&canary, 0);
    let glued = format!("--backend={planted}");
    let lines: [(&[&str], Wrong); 8] = [
        (&[&planted], Wrong::Unknown { at: 1 }),
        (&["add", &planted], Wrong::NotAHandle { at: 2 }),
        (&["rotated", &planted], Wrong::NotAHandle { at: 2 }),
        (&["scope", &planted], Wrong::NotAHandle { at: 2 }),
        (&["remove", &planted], Wrong::NotAHandle { at: 2 }),
        (&["helper", &planted], Wrong::NotAHandle { at: 2 }),
        (
            &["add", "vault:acme/db", &glued],
            Wrong::BadValue {
                at: 3,
                word: words::BACKEND,
            },
        ),
        (
            &["scope", "vault:acme/db", "--node", &planted],
            Wrong::BadValue {
                at: 4,
                word: words::NODE,
            },
        ),
    ];
    for (line, expected) in lines {
        let wrong = words::read(line).unwrap_err();
        assert_eq!(wrong, expected, "{line:?}");
        let shown = wrong.to_string();
        assert!(
            canary.search("error", shown.as_bytes()).is_empty(),
            "{shown}"
        );
        assert!(!shown.contains(&planted), "{shown}");
    }
}

/// The words read to what each command asks for, a kind of the scope that no word names reaching
/// every one of its kind; a word given twice, a word without its value and a command without its
/// handle are wrong.
#[test]
fn the_words_read_to_what_each_command_asks() {
    assert_eq!(words::read(&[]), Ok(Asked::List));
    assert_eq!(words::read(&["list"]), Ok(Asked::List));
    assert_eq!(words::read(&["check"]), Ok(Asked::Check));
    let db = handle("acme/db");
    assert_eq!(
        words::read(&["rotated", "vault:acme/db"]),
        Ok(Asked::Rotated(db.clone()))
    );
    assert_eq!(
        words::read(&["remove", "vault:acme/db"]),
        Ok(Asked::Remove(db.clone()))
    );
    assert_eq!(
        words::read(&["helper", "vault:acme/db"]),
        Ok(Asked::Helper(db.clone()))
    );
    let node = NodeId::new(Timestamp::from_unix_millis(2).unwrap(), [2; 10]).to_string();
    let added = words::read(&[
        "add",
        "vault:acme/db",
        "--backend=file",
        "--delivery",
        "brokered",
        "--role",
        "builder",
        "--role=reviewer",
        "--node",
        &node,
    ]);
    let roles: Vec<RoleName> = vec!["builder".parse().unwrap(), "reviewer".parse().unwrap()];
    assert_eq!(
        added,
        Ok(Asked::Add(Add {
            handle: db.clone(),
            backend: Some(BackendKind::File),
            delivery: Some(Delivery::Brokered),
            scope: Scope {
                projects: Reach::Every {},
                roles: Reach::Only { only: roles },
                nodes: Reach::Only {
                    only: vec![node.parse().unwrap()],
                },
            },
        }))
    );
    assert_eq!(
        words::read(&["add", "vault:acme/db", "--everywhere"]),
        Ok(Asked::Add(Add {
            handle: db.clone(),
            backend: None,
            delivery: None,
            scope: everything(),
        }))
    );
    assert_eq!(
        words::read(&["scope", "vault:acme/db", "--everywhere"]),
        Ok(Asked::Scope(db, everything()))
    );
    let wrong: [(&[&str], Wrong); 6] = [
        (
            &[
                "add",
                "vault:acme/db",
                "--backend",
                "file",
                "--backend=system",
            ],
            Wrong::Twice {
                word: words::BACKEND,
            },
        ),
        (
            &["add", "vault:acme/db", "--delivery"],
            Wrong::NoValue {
                word: words::DELIVERY,
            },
        ),
        (&["add"], Wrong::NoHandle { command: "add" }),
        (&["remove"], Wrong::NoHandle { command: "remove" }),
        (
            &["scope", "vault:acme/db", "--backend", "file"],
            Wrong::NotAWord {
                at: 3,
                command: "scope",
            },
        ),
        (
            &[
                "add",
                "vault:acme/db",
                "--role",
                "builder",
                "--role",
                "builder",
            ],
            Wrong::Scope,
        ),
    ];
    for (line, expected) in wrong {
        assert_eq!(words::read(line), Err(expected), "{line:?}");
    }
    for command in COMMANDS {
        assert!(words::USAGE.contains(&format!("hive secrets {command}")) || command == "list");
    }
}

/// A scope is never given by omission: `add` and `scope` with no project, role or node and no
/// `--everywhere` are refused, and so is `--everywhere` beside a project, a role or a node. The
/// error names no word that the person typed, and the usage names `--everywhere`.
#[test]
fn a_scope_is_never_given_by_omission() {
    let node = NodeId::new(Timestamp::from_unix_millis(2).unwrap(), [2; 10]).to_string();
    let none: [(&[&str], &str); 3] = [
        (&["add", "vault:acme/db"], "add"),
        (
            &[
                "add",
                "vault:acme/db",
                "--backend",
                "file",
                "--delivery=helper",
            ],
            "add",
        ),
        (&["scope", "vault:acme/db"], "scope"),
    ];
    for (line, command) in none {
        let wrong = words::read(line).unwrap_err();
        assert_eq!(wrong, Wrong::NoScope { command }, "{line:?}");
        let shown = wrong.to_string();
        assert!(!shown.contains("acme"), "{shown}");
        assert!(shown.contains(words::EVERYWHERE), "{shown}");
    }
    let project = ProjectId::new(Timestamp::from_unix_millis(3).unwrap(), [3; 10]).to_string();
    for command in ["add", "scope"] {
        for (word, value) in [
            (words::PROJECT, project.as_str()),
            (words::ROLE, "builder"),
            (words::NODE, node.as_str()),
        ] {
            for line in [
                [command, "vault:acme/db", "--everywhere", word, value],
                [command, "vault:acme/db", word, value, "--everywhere"],
            ] {
                let wrong = words::read(&line).unwrap_err();
                assert_eq!(wrong, Wrong::Everywhere, "{line:?}");
                let shown = wrong.to_string();
                assert!(!shown.contains("acme"), "{shown}");
                assert!(!shown.contains(value), "{shown}");
            }
        }
    }
    assert_eq!(
        words::read(&["scope", "vault:acme/db", "--everywhere", "--everywhere"]),
        Err(Wrong::Twice {
            word: words::EVERYWHERE,
        })
    );
    let canary = Canary::new(SEED, 1);
    let planted = value(&canary, 0);
    let glued = format!("--everywhere={planted}");
    let wrong = words::read(&["add", "vault:acme/db", &glued]).unwrap_err();
    assert_eq!(
        wrong,
        Wrong::NotAWord {
            at: 3,
            command: "add",
        }
    );
    let shown = wrong.to_string();
    assert!(
        canary.search("error", shown.as_bytes()).is_empty(),
        "{shown}"
    );
    for command in ["rotated", "remove", "helper"] {
        assert_eq!(
            words::read(&[command, "vault:acme/db", "--everywhere"]),
            Err(Wrong::NotAWord { at: 3, command }),
        );
    }
    assert!(words::USAGE.contains(words::EVERYWHERE), "{}", words::USAGE);
}

/// `--everywhere` gives exactly the scope that `add` and `scope` gave before with no word of
/// the scope: every project, role and node, those made later included, as the log writes it.
#[test]
fn everywhere_is_the_scope_of_every_project_role_and_node() {
    let db = handle("acme/db");
    let Ok(Asked::Add(added)) = words::read(&[
        "add",
        "vault:acme/db",
        "--delivery",
        "brokered",
        "--everywhere",
    ]) else {
        panic!("add --everywhere does not read");
    };
    assert_eq!(added.delivery, Some(Delivery::Brokered));
    assert_eq!(
        words::read(&["scope", "vault:acme/db", "--everywhere"]),
        Ok(Asked::Scope(db, added.scope.clone()))
    );
    assert_eq!(added.scope, everything());
    assert_eq!(
        serde_json::to_value(&added.scope).unwrap(),
        serde_json::json!({
            "projects": {"kind": "every"},
            "roles": {"kind": "every"},
            "nodes": {"kind": "every"},
        })
    );
}

/// A reader that gives its bytes a few at a time, then fails where `fails` says so.
struct Slow {
    bytes: Vec<u8>,
    at: usize,
    fails: bool,
}

impl Read for Slow {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.at == self.bytes.len() {
            if self.fails {
                return Err(io::Error::other("the pipe broke"));
            }
            return Ok(0);
        }
        let count = buffer.len().min(3).min(self.bytes.len() - self.at);
        buffer[..count].copy_from_slice(&self.bytes[self.at..self.at + count]);
        self.at += count;
        Ok(count)
    }
}

/// The value of the standard input as `from_input` reads it.
fn read(bytes: &[u8], fails: bool) -> Result<Vec<u8>, NoValue> {
    let mut slow = Slow {
        bytes: bytes.to_vec(),
        at: 0,
        fails,
    };
    value::from_input(&mut slow).map(|secret| secret.expose(<[u8]>::to_vec))
}

/// A value from the standard input loses one line end, `\n` or `\r\n`, and no more; an input of
/// no value, of more than a store keeps, or that does not read gives no value.
#[test]
fn a_value_from_the_standard_input_loses_one_line_end() {
    let canary = Canary::new(SEED, 1);
    let planted = canary.values()[0].clone();
    let with = |end: &[u8]| [planted.as_slice(), end].concat();
    assert_eq!(read(&with(b""), false), Ok(planted.clone()));
    assert_eq!(read(&with(b"\n"), false), Ok(planted.clone()));
    assert_eq!(read(&with(b"\r\n"), false), Ok(planted.clone()));
    assert_eq!(read(&with(b"\n\n"), false), Ok(with(b"\n")));
    assert_eq!(read(&with(b"\r"), false), Ok(with(b"\r")));
    assert_eq!(read(b"", false), Err(NoValue::Empty));
    assert_eq!(read(b"\r\n", false), Err(NoValue::Empty));
    assert_eq!(
        read(&with(b"\n"), true),
        Err(NoValue::Failed(io::ErrorKind::Other))
    );
    let most = vec![b'a'; MOST];
    assert_eq!(
        read(&[most.as_slice(), b"\r\n"].concat(), false),
        Ok(most.clone())
    );
    assert_eq!(
        read(&[most.as_slice(), b"a"].concat(), false),
        Err(NoValue::TooLong)
    );
    assert_eq!(
        read(&[most.as_slice(), b"a\r\n"].concat(), false),
        Err(NoValue::TooLong)
    );
    for no in [
        NoValue::Empty,
        NoValue::TooLong,
        NoValue::Failed(io::ErrorKind::Other),
    ] {
        let shown = no.to_string();
        assert!(
            canary.search("error", shown.as_bytes()).is_empty(),
            "{shown}"
        );
    }
}

/// The entries of a store in memory, for the vault of a test.
#[derive(Default)]
struct Memory(Mutex<BTreeMap<String, Vec<u8>>>);

/// The store of the vault of a test, over its entries in memory.
struct Store(Arc<Memory>);

impl Backend for Store {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let bytes = value.expose(<[u8]>::to_vec);
        self.0.0.lock().unwrap().insert(entry.text(), bytes);
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let entries = self.0.0.lock().unwrap();
        let bytes = entries.get(&entry.text()).ok_or(BackendError::Missing)?;
        Ok(Secret::new(bytes.clone()))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.0.0.lock().unwrap().remove(&entry.text());
        Ok(())
    }
}

/// A folder of the test's own, removed at its drop.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The list shows the handles of the node and never a value: three canary values stored, one of
/// them rotated, and none of them, in any form the canary knows, is in the list.
#[test]
fn the_list_shows_handles_and_never_a_value() {
    let folder =
        Folder(std::env::temp_dir().join(format!("hive-secrets-list-{}", std::process::id())));
    let canary = Canary::new(SEED, 4);
    let memory = Arc::new(Memory::default());
    let vault = Vault::open(Opening {
        folder: folder.0.join("vault"),
        node: NodeId::new(Timestamp::from_unix_millis(1).unwrap(), [1; 10]),
        system: Ok(Box::new(Store(Arc::clone(&memory)))),
        files: Arc::new(PlainFiles),
        clock: Arc::new(SimulatedClock::new(
            Timestamp::from_unix_millis(1_800_000_000_000).unwrap(),
        )),
        entropy: Arc::new(SeededEntropy::new(3)),
        keys: Arc::new(SeededKeys::new(5)),
    })
    .unwrap();
    assert_eq!(list::render(&vault.records().unwrap()), EMPTY);
    let deliveries = [Delivery::Environment, Delivery::Helper, Delivery::Brokered];
    for (n, delivery) in deliveries.into_iter().enumerate() {
        let add = Add {
            handle: handle(&format!("acme/handle-{n}")),
            backend: None,
            delivery: Some(delivery),
            scope: everything(),
        };
        vault
            .add(add, Secret::new(canary.values()[n].clone()))
            .unwrap();
    }
    let value = Secret::new(canary.values()[3].clone());
    let rotated = vault.rotate(&handle("acme/handle-0"), value).unwrap();
    vault.done(rotated).unwrap();
    let shown = list::render(&vault.records().unwrap());
    assert!(
        canary.search("list", shown.as_bytes()).is_empty(),
        "{shown}"
    );
    for n in 0..3 {
        assert!(shown.contains(&format!("vault:acme/handle-{n}")), "{shown}");
    }
    assert!(shown.starts_with(" HANDLE"), "{shown}");
    assert!(
        !shown.contains("unseen"),
        "an added or a rotated value is printed: {shown}"
    );
    assert_eq!(shown.lines().count(), 4, "{shown}");
}

/// A record of `handle`, `roles` and `guard` on node 1.
fn record(handle: Handle, roles: Reach<RoleName>, guard: Guard, seen: bool) -> Record {
    Record {
        handle,
        backend: BackendKind::File,
        mark: Mark::of_bytes([7; 8]),
        node: NodeId::new(Timestamp::from_unix_millis(1).unwrap(), [1; 10]),
        delivery: Delivery::Environment,
        scope: Scope {
            roles,
            ..everything()
        },
        guard,
        seen,
        stored: Timestamp::from_unix_millis(1_800_000_000_000).unwrap(),
        rotated: None,
    }
}

/// The guard column says `guarded`, `unseen` or `unguarded`, and the scope column `every` or what
/// the lists name.
#[test]
fn the_list_says_the_guard_and_the_scope_of_each_handle() {
    let roles = Reach::Only {
        only: vec!["builder".parse().unwrap(), "reviewer".parse().unwrap()],
    };
    let records = [
        record(handle("a/guarded"), Reach::Every {}, Guard::Guarded, true),
        record(handle("a/unseen"), roles, Guard::Guarded, false),
        record(handle("a/short"), Reach::Every {}, Guard::TooShort, true),
    ];
    let shown = list::render(&records);
    let rows: Vec<Vec<&str>> = shown
        .lines()
        .skip(1)
        .map(|line| {
            line.split("  ")
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [
            ["vault:a/guarded", "file", "environment", "every", "guarded"],
            [
                "vault:a/unseen",
                "file",
                "environment",
                "builder,reviewer",
                "unseen"
            ],
            ["vault:a/short", "file", "environment", "every", "unguarded"],
        ],
        "{shown}"
    );
}

proptest! {
    /// No row of the list passes 80 columns, whatever the handles and the roles of the scope.
    #[test]
    fn no_row_passes_80_columns(
        paths in proptest::collection::vec("[a-z0-9]{1,60}(/[a-z0-9-]{1,60}){0,3}", 1..6),
        roles in proptest::collection::vec("[a-z][a-z0-9-]{0,40}", 0..4),
    ) {
        let roles: Vec<RoleName> = roles.iter().filter_map(|role| role.parse().ok()).collect();
        let mut unique: Vec<RoleName> = Vec::new();
        for role in roles {
            if !unique.contains(&role) {
                unique.push(role);
            }
        }
        let reach = if unique.is_empty() { Reach::Every {} } else { Reach::Only { only: unique } };
        let records: Vec<Record> = paths
            .iter()
            .filter_map(|path| Handle::try_from(format!("vault:{path}")).ok())
            .map(|handle| record(handle, reach.clone(), Guard::Guarded, false))
            .collect();
        let shown = list::render(&records);
        for line in shown.lines() {
            prop_assert!(width_of(line) <= WIDTH, "{line}");
        }
    }
}
