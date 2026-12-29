//! The tests of the vault: delivery by each of its three ways, and its refusals. The values are
//! the invented values of the kit's canary, the store of the system is one in memory that the test
//! shares, the folder is one of the test's own, and the clock is simulated.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hive_core::actor::Actor;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::secret::{Delivery, DenyReason, Guard};
use hive_core::event::{Data, Event, EventError, Source};
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::name::RoleName;
use hive_core::time::Timestamp;
use hive_testkit::canary::Canary;

use super::{Add, Opening, Vault, VaultError};
use crate::backends::{Backend, BackendError, BackendKind, MATCHER_KEY, MOST, Secret};
use crate::deliver::{Ask, GrantToken, VariableName};
use crate::folder::scratch::Scratch;
use crate::folder::{Files, Folder, PlainFiles, SeededKeys};
use crate::handles::{Book, EntryName, KeyId};
use crate::matcher::Known;
use crate::scope::{Line, Step, Tree, UseOf};

/// The seed of the canary values of every test here, so that a child process draws them again.
const SEED: u64 = 29;

/// A store in memory, shared with the test so that it can change a value behind the vault, which
/// counts its reads of values: a read of the key of the matcher is not counted.
#[derive(Default)]
struct Kept {
    entries: Mutex<BTreeMap<String, Secret>>,
    reads: AtomicUsize,
}

impl Kept {
    /// Puts `bytes` under the entry that the record of `handle` in `vault` names, as a person
    /// could with the store's own tool.
    fn put(&self, vault: &Vault, handle: &Handle, bytes: &[u8]) {
        let record = vault.record(handle).unwrap().unwrap();
        let entry = EntryName::new(vault.id(), handle, &record.mark);
        let mut entries = self.entries.lock().unwrap();
        entries.insert(entry.text(), Secret::new(bytes.to_vec()));
    }

    /// The reads so far.
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

/// The store of the system of a vault of a test.
struct Shared(Arc<Kept>);

impl Backend for Shared {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let kept = Secret::new(value.expose(<[u8]>::to_vec));
        self.0.entries.lock().unwrap().insert(entry.text(), kept);
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        if entry.handle().is_some() {
            self.0.reads.fetch_add(1, Ordering::SeqCst);
        }
        let entries = self.0.entries.lock().unwrap();
        let kept = entries.get(&entry.text()).ok_or(BackendError::Missing)?;
        Ok(Secret::new(kept.expose(<[u8]>::to_vec)))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.0.entries.lock().unwrap().remove(&entry.text());
        Ok(())
    }
}

/// A vault of one test, its store, its folder and its values.
struct Kit {
    vault: Vault,
    kept: Arc<Kept>,
    canary: Canary,
    scratch: Scratch,
}

/// Node `n`.
fn node(n: u8) -> NodeId {
    NodeId::new(Timestamp::from_unix_millis(i64::from(n)).unwrap(), [n; 10])
}

/// Project `n`.
fn project(n: u8) -> ProjectId {
    ProjectId::new(Timestamp::from_unix_millis(i64::from(n)).unwrap(), [n; 10])
}

/// The handle `vault:<path>`.
fn handle(path: &str) -> Handle {
    Handle::try_from(format!("vault:{path}")).unwrap()
}

/// The role `name`.
fn role(name: &str) -> RoleName {
    name.parse().unwrap()
}

/// The vault of the test `test`, on node 1, with three canary values.
fn kit(test: &str) -> Kit {
    kit_with(test, Arc::new(PlainFiles))
}

/// The vault of the test `test` over `files`.
fn kit_with(test: &str, files: Arc<dyn Files>) -> Kit {
    let scratch = Scratch::new(test);
    let kept = Arc::new(Kept::default());
    let vault = opened(
        scratch.folder().root(),
        Box::new(Shared(Arc::clone(&kept))),
        files,
        5,
    );
    Kit {
        vault,
        kept,
        canary: Canary::new(SEED, 3),
        scratch,
    }
}

/// The vault in the folder `root` on node 1, over `system` and `files`, with the keys of
/// `seed`.
fn opened(root: &Path, system: Box<dyn Backend>, files: Arc<dyn Files>, seed: u64) -> Vault {
    opened_over(root, Ok(system), files, seed)
}

/// [`opened`] over `system`, or over no store of the system and why none answers.
fn opened_over(
    root: &Path,
    system: Result<Box<dyn Backend>, BackendError>,
    files: Arc<dyn Files>,
    seed: u64,
) -> Vault {
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    Vault::open(Opening {
        folder: root.to_path_buf(),
        node: node(1),
        system,
        files,
        clock: Arc::new(SimulatedClock::new(at)),
        entropy: Arc::new(SeededEntropy::new(3)),
        keys: Arc::new(SeededKeys::new(seed)),
    })
    .unwrap()
}

/// A scope of every project, role and node.
fn everything() -> Scope {
    Scope {
        projects: Reach::Every {},
        roles: Reach::Every {},
        nodes: Reach::Every {},
    }
}

/// A scope of every project and node and of the role `name` alone.
fn only_role(name: &str) -> Scope {
    Scope {
        roles: Reach::Only {
            only: vec![role(name)],
        },
        ..everything()
    }
}

impl Kit {
    /// Adds `path` with canary value `n`, delivered by `delivery`, under `scope`.
    fn add(&self, path: &str, delivery: Delivery, scope: Scope, n: usize) -> Handle {
        let handle = handle(path);
        let add = Add {
            handle: handle.clone(),
            backend: None,
            delivery: Some(delivery),
            scope,
        };
        let value = Secret::new(self.canary.values()[n].clone());
        let added = self.vault.add(add, value).unwrap();
        assert_eq!(added.record.guard, Guard::Guarded);
        handle
    }

    /// Changes the scope of `handle` in the book, as a later command of the person does.
    fn rescope(&self, handle: &Handle, scope: Scope) {
        let mut book = Book::default();
        for mut record in self.vault.records().unwrap() {
            if &record.handle == handle {
                record.scope = scope.clone();
            }
            book.put(record);
        }
        let folder = self.scratch.folder();
        PlainFiles
            .write(&folder.book(), &book.to_text(self.vault.id()))
            .unwrap();
    }

    /// Every value of the canary found in `text`, named `place`.
    fn search(&self, place: &str, text: &str) -> usize {
        self.canary.search(place, text.as_bytes()).len()
    }
}

/// A use at the start of a session of an agent of `role` on node 1, in project 1.
fn session(role_name: &str) -> UseOf {
    let at = Timestamp::from_unix_millis(7).unwrap();
    UseOf {
        node: node(1),
        tree: Tree {
            run: Some(RunId::new(at, [7; 10])),
            agent: Some(AgentId::new(at, [8; 10])),
            session: Some(SessionId::new(at, [9; 10])),
        },
        line: Line(vec![Step {
            project: project(1),
            sealed: false,
            limit: None,
        }]),
        role: Some(role(role_name)),
        actor: None,
    }
}

/// A use of Hive itself, outside any run, asked for by a person.
fn of_hive() -> UseOf {
    let at = Timestamp::from_unix_millis(7).unwrap();
    UseOf {
        node: node(1),
        tree: Tree::default(),
        line: Line::default(),
        role: None,
        actor: Some(Actor::Person {
            person: PersonId::new(at, [4; 10]),
        }),
    }
}

/// The ask of `handle` into `variable`.
fn ask(handle: &Handle, variable: &str) -> Ask {
    Ask {
        handle: handle.clone(),
        variable: VariableName::try_from(variable.to_owned()).unwrap(),
    }
}

/// The events of a delivery, as the caller writes them, and its value.
fn written<T>(delivered: super::Delivered<T>) -> (Vec<Event>, Option<T>) {
    let mut events = Vec::new();
    let value = delivered
        .after(|given| {
            events.extend_from_slice(given);
            Ok::<(), ()>(())
        })
        .unwrap();
    (events, value)
}

/// The handle and the delivery of `secret.used`, or the handle and the reason of `secret.denied`.
fn what(event: &Event) -> (Handle, Result<Delivery, DenyReason>) {
    match &event.data {
        Data::SecretUsed(used) => (used.handle.clone(), Ok(used.delivery)),
        Data::SecretDenied(denied) => (denied.handle.clone(), Err(denied.reason.clone())),
        other => panic!("not an event of a use: {other:?}"),
    }
}

/// The bytes of a value.
fn bytes(value: &Secret) -> Vec<u8> {
    value.expose(<[u8]>::to_vec)
}

#[test]
fn a_value_is_given_only_after_its_events_are_written() {
    let kit = kit("given-after");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let second = kit.add(
        "acme/second",
        Delivery::Environment,
        only_role("reviewer"),
        1,
    );
    let delivered = kit
        .vault
        .environment(
            &session("coder"),
            &[ask(&first, "FIRST_KEY"), ask(&second, "SECOND_KEY")],
        )
        .unwrap();
    assert_eq!(delivered.events().len(), 2);
    let (events, environment) = written(delivered);
    let environment = environment.unwrap();
    assert_eq!(what(&events[0]), (first, Ok(Delivery::Environment)));
    assert_eq!(what(&events[1]), (second.clone(), Err(DenyReason::Role {})));
    assert_eq!(environment.refused, [(second, DenyReason::Role {})]);
    let filled: Vec<&str> = environment.variables().map(VariableName::as_str).collect();
    assert_eq!(filled, ["FIRST_KEY"]);

    let held = kit.add("acme/held", Delivery::Brokered, everything(), 2);
    let (events, value) = written(kit.vault.hold(&of_hive(), &held).unwrap());
    assert_eq!(what(&events[0]), (held, Ok(Delivery::Brokered)));
    assert_eq!(bytes(&value.unwrap()), kit.canary.values()[2]);
}

#[test]
fn a_failed_write_gives_no_value() {
    let kit = kit("failed-write");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let held = kit.add("acme/held", Delivery::Brokered, everything(), 1);
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 2);
    let down = |_: &[Event]| Err("the store of events is down");
    let environment = kit
        .vault
        .environment(&session("coder"), &[ask(&first, "FIRST_KEY")]);
    assert_eq!(
        environment.unwrap().after(down).err(),
        Some("the store of events is down")
    );
    let hold = kit.vault.hold(&of_hive(), &held).unwrap();
    assert_eq!(hold.after(down).err(), Some("the store of events is down"));
    let grant = kit
        .vault
        .grant(&session("coder"), core::slice::from_ref(&helped))
        .unwrap();
    assert!(grant.after(down).is_err());
    let token = GrantToken::from_text("0".repeat(64));
    assert_eq!(
        kit.vault.admit(&token, &helped).err(),
        Some(VaultError::Grant)
    );
}

#[test]
fn a_value_goes_only_to_a_use_its_scope_allows() {
    let kit = kit("scope");
    let elsewhere = Scope {
        projects: Reach::Only {
            only: vec![project(9)],
        },
        ..everything()
    };
    let other_node = Scope {
        nodes: Reach::Only {
            only: vec![node(2)],
        },
        ..everything()
    };
    let by_role = kit.add(
        "acme/by-role",
        Delivery::Environment,
        only_role("reviewer"),
        0,
    );
    let by_project = kit.add("acme/by-project", Delivery::Brokered, elsewhere, 1);
    let by_node = kit.add("acme/by-node", Delivery::Helper, other_node, 2);
    let unknown = handle("acme/never-added");
    let coder = session("coder");

    let (events, environment) = written(
        kit.vault
            .environment(
                &coder,
                &[ask(&by_role, "BY_ROLE"), ask(&unknown, "UNKNOWN")],
            )
            .unwrap(),
    );
    assert_eq!(environment.unwrap().variables().count(), 0);
    assert_eq!(what(&events[0]).1, Err(DenyReason::Role {}));
    assert_eq!(what(&events[1]).1, Err(DenyReason::Unknown {}));

    let mut of_project = of_hive();
    of_project.line = coder.line.clone();
    let (events, value) = written(kit.vault.hold(&of_project, &by_project).unwrap());
    assert!(value.is_none());
    assert_eq!(what(&events[0]).1, Err(DenyReason::Project {}));

    let (events, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&by_node))
            .unwrap(),
    );
    assert!(grant.is_none(), "no grant where every handle was refused");
    assert_eq!(what(&events[0]).1, Err(DenyReason::Node {}));
    let mut on_two = session("coder");
    on_two.node = node(2);
    let (events, _) = written(kit.vault.hold(&on_two, &by_project).unwrap());
    assert_eq!(
        what(&events[0]).1,
        Err(DenyReason::Node {}),
        "the value never leaves its node"
    );
    assert_eq!(kit.kept.reads(), 0, "a refused use reads no value");

    // The daemon holds each use of the helper to the scope again: a scope narrowed after the
    // grant refuses the use.
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let (_, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (_, token) = grant.unwrap();
    kit.rescope(&helped, only_role("reviewer"));
    let (events, admitted) = written(kit.vault.admit(&token, &helped).unwrap());
    assert!(admitted.is_none());
    assert_eq!(what(&events[0]), (helped, Err(DenyReason::Role {})));
    assert_eq!(kit.kept.reads(), 0);
}

/// The encrypted file of a handle whose scope is narrow, moved onto the name of one that every
/// session may use, gives no session its value: the delivery of the wide handle is refused, no
/// event of a use is given, and a check says the refusal of that handle alone. Back in its place,
/// the file of the wide handle is delivered again.
#[test]
fn a_file_moved_onto_the_name_of_a_handle_of_a_wider_scope_is_not_delivered() {
    let kit = kit("moved-file");
    let add = |path: &str, scope: Scope, n: usize| {
        let handle = handle(path);
        let add = Add {
            backend: Some(BackendKind::File),
            scope,
            ..adding(&handle)
        };
        let value = Secret::new(kit.canary.values()[n].clone());
        let record = kit.vault.add(add, value).unwrap().record;
        let entry = EntryName::new(kit.vault.id(), &handle, &record.mark);
        (handle, entry.file(&kit.scratch.folder().files()))
    };
    let (narrow, narrow_file) = add("acme/narrow", only_role("reviewer"), 0);
    let (wide, wide_file) = add("acme/wide", everything(), 1);
    let of_wide = std::fs::read(&wide_file).unwrap();
    std::fs::copy(&narrow_file, &wide_file).unwrap();

    let coder = session("coder");
    let Err(refused) = kit.vault.environment(&coder, &[ask(&wide, "WIDE")]) else {
        panic!("a file moved onto the name of another handle is delivered");
    };
    assert!(
        matches!(
            &refused,
            VaultError::Backend(BackendError::Failed(why)) if why.contains("was not made for it")
        ),
        "the refusal says why: {refused:?}"
    );
    assert_eq!(kit.search("the refusal", &format!("{refused:?}")), 0);
    for checked in kit.vault.check().unwrap() {
        assert_eq!(
            checked.read.is_ok(),
            checked.handle == narrow,
            "{checked:?}"
        );
    }

    std::fs::write(&wide_file, &of_wide).unwrap();
    let (_, environment) = written(
        kit.vault
            .environment(&coder, &[ask(&wide, "WIDE")])
            .unwrap(),
    );
    let environment = environment.unwrap();
    assert_eq!(environment.variables().count(), 1);
}

#[test]
fn a_value_with_a_nul_or_not_utf8_is_not_delivered_by_the_environment() {
    let kit = kit("nul");
    let value = kit.canary.values()[0].clone();
    let mut with_nul = value.clone();
    with_nul[12] = 0;
    let mut not_utf8 = value.clone();
    not_utf8[12] = 0xff;
    for (bad, delivery) in [
        (&with_nul, Delivery::Environment),
        (&not_utf8, Delivery::Environment),
        (&with_nul, Delivery::Helper),
    ] {
        let add = Add {
            handle: handle("acme/bad"),
            backend: None,
            delivery: Some(delivery),
            scope: everything(),
        };
        let refused = kit.vault.add(add, Secret::new(bad.clone()));
        assert!(matches!(refused, Err(VaultError::Value(_))));
    }
    let brokered = Add {
        handle: handle("acme/raw"),
        backend: None,
        delivery: Some(Delivery::Brokered),
        scope: everything(),
    };
    assert!(
        kit.vault
            .add(brokered, Secret::new(not_utf8.clone()))
            .is_ok()
    );

    // A value changed behind the vault, with the store's own tool, is held to the rule again.
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    for bad in [&with_nul, &not_utf8] {
        kit.kept.put(&kit.vault, &first, bad);
        let refused = kit
            .vault
            .environment(&session("coder"), &[ask(&first, "FIRST_KEY")]);
        assert!(matches!(refused, Err(VaultError::Value(_))));
    }
}

#[test]
fn a_short_value_is_delivered_by_neither_the_environment_nor_the_helper() {
    let kit = kit("short");
    let short = kit.canary.short();
    for delivery in [Delivery::Environment, Delivery::Helper] {
        let add = Add {
            handle: handle("acme/short"),
            backend: None,
            delivery: Some(delivery),
            scope: everything(),
        };
        let refused = kit.vault.add(add, Secret::new(short.clone()));
        assert_eq!(refused.err(), Some(VaultError::TooShort));
    }
    let add = Add {
        handle: handle("acme/short"),
        backend: None,
        delivery: None,
        scope: everything(),
    };
    let added = kit.vault.add(add, Secret::new(short.clone())).unwrap();
    assert_eq!(
        (added.record.guard, added.record.delivery),
        (Guard::TooShort, Delivery::Brokered)
    );
    let short_handle = added.record.handle;
    let asked = [ask(&short_handle, "SHORT")];
    let refused = kit.vault.environment(&session("coder"), &asked);
    assert_eq!(
        refused.err(),
        Some(VaultError::Delivery(Delivery::Brokered))
    );
    assert_eq!(
        kit.vault.helper(&short_handle).err(),
        Some(VaultError::Delivery(Delivery::Brokered))
    );
    let (_, held) = written(kit.vault.hold(&of_hive(), &short_handle).unwrap());
    assert_eq!(bytes(&held.unwrap()), short);

    // A value made short behind the vault is not delivered by either.
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 1);
    kit.kept.put(&kit.vault, &first, &short);
    kit.kept.put(&kit.vault, &helped, &short);
    let refused = kit
        .vault
        .environment(&session("coder"), &[ask(&first, "FIRST_KEY")]);
    assert_eq!(refused.err(), Some(VaultError::TooShort));
    assert_eq!(kit.vault.helper(&helped).err(), Some(VaultError::TooShort));
}

#[test]
fn a_grant_is_found_by_the_tag_of_its_token_and_keeps_no_token() {
    let kit = kit("grant-tag");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let (events, grant) = written(
        kit.vault
            .grant(&session("coder"), core::slice::from_ref(&helped))
            .unwrap(),
    );
    assert!(
        events.is_empty(),
        "a grant is no use: each use is admitted on its own"
    );
    let (id, token) = grant.unwrap();
    let file = kit
        .scratch
        .folder()
        .grants()
        .join(format!("{}.json", id.as_str()));
    let text = String::from_utf8(PlainFiles.read(&file).unwrap()).unwrap();
    token.expose(|token| {
        assert!(!text.contains(token), "the file holds no token");
        assert!(!text.contains(&token[..16]), "nor a part of one");
    });
    let tag: String = token.tag().iter().map(|b| format!("{b:02x}")).collect();
    assert!(text.contains(&tag));
    assert_eq!(
        id.as_str(),
        tag,
        "the file of a grant is named by the tag of its token"
    );

    let (events, admitted) = written(kit.vault.admit(&token, &helped).unwrap());
    assert_eq!(admitted, Some(()));
    assert_eq!(what(&events[0]), (helped.clone(), Ok(Delivery::Helper)));
    let again = GrantToken::from_text(token.expose(str::to_owned));
    assert!(kit.vault.admit(&again, &helped).is_ok());
    let mut other = token.expose(str::to_owned);
    other.replace_range(0..1, if other.starts_with('0') { "1" } else { "0" });
    let other = GrantToken::from_text(other);
    assert_eq!(
        kit.vault.admit(&other, &helped).err(),
        Some(VaultError::Grant)
    );
}

#[test]
fn a_live_grant_that_asks_for_a_handle_that_the_vault_does_not_hold_is_noted_as_unknown() {
    let kit = kit("unknown");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let coder = session("coder");
    let (_, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (id, token) = grant.unwrap();
    let nowhere = handle("acme/nowhere");

    let (events, admitted) = written(kit.vault.admit(&token, &nowhere).unwrap());
    assert!(admitted.is_none());
    assert_eq!(
        events.iter().map(what).collect::<Vec<_>>(),
        [(nowhere.clone(), Err(DenyReason::Unknown {}))],
        "a handle that the vault does not hold is unknown before the grant is asked whether it names it: Vault::admit"
    );
    assert_eq!(events[0].session, coder.tree.session);

    kit.vault.revoke(&id).unwrap();
    let (events, admitted) = written(kit.vault.admit(&token, &nowhere).unwrap());
    assert!(admitted.is_none());
    assert!(
        events.is_empty(),
        "a revoked grant that asks for a handle that the vault does not hold gives no event: Vault::admit"
    );
}

#[test]
fn a_revoked_grant_or_one_without_the_handle_gives_nothing_and_is_noted_as_denied() {
    let kit = kit("revoked");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let other = kit.add("acme/other", Delivery::Helper, everything(), 1);
    let coder = session("coder");
    let (_, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (id, token) = grant.unwrap();

    let (events, admitted) = written(kit.vault.admit(&token, &other).unwrap());
    assert!(admitted.is_none());
    assert_eq!(
        what(&events[0]),
        (other, Err(DenyReason::GrantUnnamed {})),
        "a grant without the handle is not said: Vault::admit"
    );
    assert_eq!(events[0].session, coder.tree.session);

    kit.vault.revoke(&id).unwrap();
    let (events, admitted) = written(kit.vault.admit(&token, &helped).unwrap());
    assert!(admitted.is_none());
    assert_eq!(
        what(&events[0]),
        (helped.clone(), Err(DenyReason::GrantRevoked {})),
        "a revoked grant is not said: Vault::admit"
    );
    assert_eq!(events[0].run, coder.tree.run);

    kit.vault.revoke_all().unwrap();
    assert_eq!(
        kit.vault.admit(&token, &helped).err(),
        Some(VaultError::Grant)
    );
    assert!(
        PlainFiles
            .list(&kit.scratch.folder().grants())
            .unwrap()
            .is_empty()
    );
    assert_eq!(kit.kept.reads(), 0);
}

/// A grant of the vault of `kit` for `handle`, with the file that it stands in.
fn granted(kit: &Kit, handle: &Handle) -> (GrantToken, std::path::PathBuf) {
    let (_, grant) = written(
        kit.vault
            .grant(&session("coder"), core::slice::from_ref(handle))
            .unwrap(),
    );
    let (id, token) = grant.unwrap();
    let file = format!("{}.json", id.as_str());
    (token, kit.scratch.folder().grants().join(file))
}

/// The pass at the start of the daemon removes what the vault wrote into the folder of the grants,
/// by its name, and what a cut-off write of a grant left there. A file that another put there
/// stays, however near its name comes to one of a grant.
#[test]
fn the_end_of_every_grant_leaves_a_file_that_is_no_grant() {
    let kit = kit("grants-alone");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let (_, first) = granted(&kit, &helped);
    let (_, second) = granted(&kit, &helped);
    let grants = kit.scratch.folder().grants();
    let id = first.file_stem().unwrap().to_str().unwrap().to_owned();
    let cut_off = grants.join(format!("{id}.json.41-7.new"));
    PlainFiles.write(&cut_off, b"{").unwrap();
    let mut others = vec![
        "notes.txt".to_owned(),
        "grant.json".to_owned(),
        format!("{}.json", &id[1..]),
        format!("{}g.json", &id[1..]),
        id.clone(),
        format!("{id}.jsonl"),
        format!("{id}.json.bak"),
        format!("{id}.json.new"),
        format!("{id}.json.41.new"),
        format!("{id}.json.-7.new"),
        format!("{id}.json.41-.new"),
        format!("{id}.json.41-7"),
        format!("{id}.json41-7.new"),
        format!("{id}.json.a-7.new"),
        format!("{id}.json.41-b.new"),
    ];
    for name in &others {
        PlainFiles.write(&grants.join(name), b"of another").unwrap();
    }
    kit.vault.revoke_all().unwrap();
    for gone in [&first, &second, &cut_off] {
        assert!(
            !gone.exists(),
            "{} stays: Vault::revoke_all",
            gone.display()
        );
    }
    let mut left: Vec<String> = PlainFiles
        .list(&grants)
        .unwrap()
        .iter()
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    left.sort();
    others.sort();
    assert_eq!(
        left, others,
        "a file that is no grant goes: Vault::revoke_all"
    );
}

/// A link in the place of the folder of the grants leads out of the vault: the pass at the start of
/// the daemon removes nothing behind it, not even a grant, and fails, so that the daemon opens no
/// vault of which a grant of an earlier daemon may still admit. On Unix the opening refuses such a
/// vault already, so the link is made once the vault is open.
#[test]
fn no_grant_is_removed_behind_a_link() {
    let kit = kit("grants-link");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let (token, file) = granted(&kit, &helped);
    let grants = kit.scratch.folder().grants();
    let away = kit.scratch.path().join("away");
    std::fs::rename(&grants, &away).unwrap();
    assert_eq!(
        kit.vault.revoke_all(),
        Ok(()),
        "a folder of the grants that is missing holds none"
    );
    link_to_folder(&away, &grants);
    assert!(matches!(kit.vault.revoke_all(), Err(VaultError::Folder(_))));
    assert!(
        away.join(file.file_name().unwrap()).exists(),
        "a grant behind a link is removed: Vault::revoke_all"
    );
    unlink(&grants);
    std::fs::rename(&away, &grants).unwrap();
    kit.vault.revoke_all().unwrap();
    assert_eq!(
        kit.vault.admit(&token, &helped).err(),
        Some(VaultError::Grant)
    );
    PlainFiles.write(&away, b"a file").unwrap();
    std::fs::remove_dir(&grants).unwrap();
    std::fs::rename(&away, &grants).unwrap();
    assert!(matches!(kit.vault.revoke_all(), Err(VaultError::Folder(_))));
}

/// A link at `link` to the folder `target`: a junction on Windows, which each user may make.
fn link_to_folder(target: &std::path::Path, link: &std::path::Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch, so each path is written with the separator
        // of the system alone.
        let made = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link.components().collect::<std::path::PathBuf>())
            .arg(target.components().collect::<std::path::PathBuf>())
            .output()
            .unwrap();
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// Removes the link at `link` and leaves what it leads to.
fn unlink(link: &std::path::Path) {
    #[cfg(unix)]
    std::fs::remove_file(link).unwrap();
    #[cfg(windows)]
    std::fs::remove_dir(link).unwrap();
}

#[test]
fn a_helper_use_is_admitted_with_its_event_before_the_value_is_read() {
    let kit = kit("helper");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let first = kit.add("acme/first", Delivery::Environment, everything(), 1);
    let coder = session("coder");
    let (_, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (_, token) = grant.unwrap();
    let admitted = kit.vault.admit(&token, &helped).unwrap();
    assert_eq!(kit.kept.reads(), 0, "the daemon reads no value");
    let event = &admitted.events()[0];
    assert_eq!(what(event), (helped.clone(), Ok(Delivery::Helper)));
    assert_eq!(
        (event.run, event.agent, event.session),
        (coder.tree.run, coder.tree.agent, coder.tree.session)
    );
    assert_eq!(event.actor, None);
    let (_, yes) = written(admitted);
    assert_eq!(yes, Some(()));
    let value = kit.vault.helper(&helped).unwrap();
    assert_eq!(kit.kept.reads(), 1);
    assert_eq!(bytes(&value), kit.canary.values()[0]);
    assert_eq!(
        kit.vault.helper(&first).err(),
        Some(VaultError::Delivery(Delivery::Environment))
    );
    let unknown = handle("acme/never-added");
    assert_eq!(
        kit.vault.helper(&unknown).err(),
        Some(VaultError::Unknown(unknown))
    );
}

#[test]
fn a_use_at_the_start_of_a_session_names_its_tree_and_no_actor() {
    let kit = kit("tree");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let coder = session("coder");
    let (events, _) = written(
        kit.vault
            .environment(&coder, &[ask(&first, "FIRST_KEY")])
            .unwrap(),
    );
    let event = &events[0];
    assert_eq!(event.run, coder.tree.run);
    assert_eq!(event.agent, coder.tree.agent);
    assert_eq!(event.session, coder.tree.session);
    assert_eq!((event.turn, event.actor.clone()), (None, None));
    assert_eq!((event.node, event.source.clone()), (node(1), Source::Hive));
}

#[test]
fn a_use_by_hive_itself_is_brokered_and_names_who_asked() {
    let kit = kit("brokered");
    let held = kit.add("acme/held", Delivery::Brokered, everything(), 0);
    let first = kit.add("acme/first", Delivery::Environment, everything(), 1);
    let person = of_hive();
    let (events, value) = written(kit.vault.hold(&person, &held).unwrap());
    assert!(value.is_some());
    assert_eq!(what(&events[0]), (held.clone(), Ok(Delivery::Brokered)));
    assert_eq!(events[0].actor, person.actor);
    assert_eq!(events[0].run, None);
    assert_eq!(
        kit.vault.hold(&person, &first).err(),
        Some(VaultError::Delivery(Delivery::Environment))
    );
    let nobody = UseOf {
        actor: None,
        ..of_hive()
    };
    let reads = kit.kept.reads();
    assert_eq!(
        kit.vault.hold(&nobody, &held).err(),
        Some(VaultError::Event(EventError::NoActor))
    );
    assert_eq!(
        kit.kept.reads(),
        reads,
        "a use that names nobody reads no value"
    );
}

#[test]
fn no_refusal_error_event_or_file_of_the_folder_holds_a_value() {
    let kit = kit("no-value");
    let first = kit.add(
        "acme/first",
        Delivery::Environment,
        only_role("reviewer"),
        0,
    );
    let helped = kit.add("acme/helped", Delivery::Helper, only_role("reviewer"), 1);
    let held = kit.add("acme/held", Delivery::Brokered, everything(), 2);
    let coder = session("coder");
    let mut shown = Vec::new();
    let mut events = Vec::new();
    let environment = kit
        .vault
        .environment(&coder, &[ask(&first, "FIRST_KEY")])
        .unwrap();
    shown.push(format!("{environment:?}"));
    events.extend(written(environment).0);
    let grant = kit
        .vault
        .grant(&coder, core::slice::from_ref(&helped))
        .unwrap();
    shown.push(format!("{grant:?}"));
    events.extend(written(grant).0);
    let hold = kit.vault.hold(&of_hive(), &held).unwrap();
    shown.push(format!("{hold:?}"));
    let reviewer = session("reviewer");
    let (_, grant) = written(
        kit.vault
            .grant(&reviewer, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (_, token) = grant.unwrap();
    shown.push(format!("{token:?}"));
    kit.rescope(&helped, only_role("coder"));
    let admitted = kit.vault.admit(&token, &helped).unwrap();
    shown.push(format!("{admitted:?}"));
    events.extend(written(admitted).0);
    let mut errors = vec![
        kit.vault.environment(&coder, &[ask(&held, "HELD")]).err(),
        kit.vault.helper(&first).err(),
        kit.vault.hold(&of_hive(), &first).err(),
    ];
    kit.kept.put(&kit.vault, &helped, &kit.canary.short());
    errors.push(kit.vault.helper(&helped).err());
    let add = Add {
        handle: first.clone(),
        backend: None,
        delivery: None,
        scope: everything(),
    };
    errors.push(
        kit.vault
            .add(add, Secret::new(kit.canary.values()[0].clone()))
            .err(),
    );
    let with_nul = Add {
        handle: handle("acme/with-nul"),
        backend: None,
        delivery: Some(Delivery::Environment),
        scope: everything(),
    };
    let value = [&kit.canary.values()[1][..], b"\0"].concat();
    errors.push(kit.vault.add(with_nul, Secret::new(value)).err());
    assert!(errors.iter().all(Option::is_some), "{errors:?}");
    shown.push(format!("{errors:?}"));
    for error in errors.iter().flatten() {
        assert_eq!(kit.search("an error", &format!("{error:?}")), 0);
    }
    assert!(
        events
            .iter()
            .any(|event| matches!(event.data, Data::SecretDenied(_)))
    );
    for event in &events {
        let text = serde_json::to_string(event).unwrap();
        assert_eq!(kit.search("an event", &text), 0);
    }
    for text in &shown {
        assert_eq!(kit.search("a Debug", text), 0, "{text}");
    }
    let found = kit.canary.search_tree(kit.scratch.path(), &[]).unwrap();
    assert!(found.is_empty(), "the folder holds no value: {found:?}");
}

/// The variable that tells [`the_child_of_a_test`] what to do in a process that a test started.
const CHILD: &str = "VAULT_TEST_CHILD";

/// The variable of the environment of the child.
const CHILD_KEY: &str = "CANARY_FIRST_KEY";

/// A process of this binary that runs [`the_child_of_a_test`] alone, for `part`.
fn child(part: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "vault::tests::the_child_of_a_test",
            "--nocapture",
        ])
        .args(["--test-threads", "1"])
        .env(CHILD, part)
        .env("RUST_BACKTRACE", "1");
    command
}

/// What a process that a test started does: nothing in a run of the tests.
#[test]
fn the_child_of_a_test() {
    let Ok(part) = std::env::var(CHILD) else {
        return;
    };
    let canary = Canary::new(SEED, 3);
    match part.as_str() {
        "environment" => {
            let given = std::env::var_os(CHILD_KEY).expect("the session has its variable");
            let same = given.as_encoded_bytes() == canary.values()[0].as_slice();
            assert!(same, "the variable holds another value");
        }
        "panic" => {
            let kit = kit("child-panic");
            let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
            let held = kit.add("acme/held", Delivery::Brokered, everything(), 1);
            let environment = kit
                .vault
                .environment(&session("coder"), &[ask(&first, CHILD_KEY)])
                .unwrap();
            let (_, value) = written(kit.vault.hold(&of_hive(), &held).unwrap());
            panic!("a panic while values live: {environment:?} {value:?}");
        }
        _ => panic!("no such part"),
    }
}

/// Whether `bytes`, the output of a child named `place`, holds no canary value.
fn clean(canary: &Canary, place: &str, bytes: &[u8]) -> bool {
    canary.search(place, bytes).is_empty()
}

#[test]
fn a_session_gets_its_environment_and_its_parent_does_not() {
    let kit = kit("child-environment");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let (_, environment) = written(
        kit.vault
            .environment(&session("coder"), &[ask(&first, CHILD_KEY)])
            .unwrap(),
    );
    let mut command = child("environment");
    environment.unwrap().apply(&mut command);
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        std::env::var_os(CHILD_KEY).is_none(),
        "the parent does not get it"
    );
    assert!(clean(
        &kit.canary,
        "the output of the child",
        &output.stdout
    ));
    assert!(clean(
        &kit.canary,
        "the errors of the child",
        &output.stderr
    ));
    let args = format!("{:?}", command.get_args().collect::<Vec<_>>());
    assert!(clean(
        &kit.canary,
        "the arguments of the child",
        args.as_bytes()
    ));
}

#[test]
fn a_panic_while_a_secret_lives_prints_no_value() {
    let output = child("panic").output().unwrap();
    assert!(!output.status.success());
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("a panic while values live"), "{errors}");
    assert!(errors.contains("Secret(..)"), "{errors}");
    let canary = Canary::new(SEED, 3);
    assert!(clean(&canary, "the output of the child", &output.stdout));
    assert!(clean(&canary, "the errors of the child", &output.stderr));
}

/// Opening a vault a second time over its folder reads the id that the first opening wrote, and
/// makes no second one.
#[test]
fn opening_makes_the_folder_and_the_id_once() {
    let kit = kit("open");
    let folder: &Folder = &kit.scratch.folder();
    let again = Vault::open(Opening {
        folder: folder.root().to_path_buf(),
        node: node(1),
        system: Err(BackendError::Unavailable("none in this test".to_owned())),
        files: Arc::new(PlainFiles),
        clock: Arc::new(SimulatedClock::new(Timestamp::from_unix_millis(0).unwrap())),
        entropy: Arc::new(SeededEntropy::new(4)),
        keys: Arc::new(SeededKeys::new(6)),
    })
    .unwrap();
    assert_eq!(again.id(), kit.vault.id());
    assert!(Path::new(&folder.id_file()).is_file());
}

/// The vault in `folder` where it stands, opened as a reader of its book opens it.
fn standing(folder: &Folder) -> Option<Vault> {
    Vault::standing(Opening {
        folder: folder.root().to_path_buf(),
        node: node(1),
        system: Err(BackendError::Unavailable("none in this test".to_owned())),
        files: Arc::new(PlainFiles),
        clock: Arc::new(SimulatedClock::new(Timestamp::from_unix_millis(0).unwrap())),
        entropy: Arc::new(SeededEntropy::new(4)),
        keys: Arc::new(SeededKeys::new(6)),
    })
    .unwrap()
}

/// A vault that does not stand opens as none, and nothing is made or written: where its folder is
/// missing, and where the folder stands with no id, as while the first add of the person writes
/// it. One that stands opens with its id.
#[test]
fn a_vault_that_does_not_stand_opens_as_none_and_nothing_is_made() {
    let kit = kit("standing");
    let elsewhere = Folder::at(kit.scratch.path().join("elsewhere"));
    assert!(standing(&elsewhere).is_none());
    assert!(!elsewhere.root().exists(), "no folder is made");
    PlainFiles.folder(elsewhere.root()).unwrap();
    assert!(standing(&elsewhere).is_none(), "a folder with no id");
    assert!(
        !elsewhere.id_file().exists() && !elsewhere.lock_file().exists(),
        "no id and no lock is written"
    );
    let stood = standing(&kit.scratch.folder()).expect("the vault of the kit stands");
    assert_eq!(stood.id(), kit.vault.id());
}

/// A vault whose book holds no record goes whole, with the key of its matcher, as after a first
/// add that was refused and taken back; one that holds a record stays.
#[test]
fn a_vault_that_holds_no_record_is_unmade_whole_with_the_key_of_its_matcher() {
    let kit = kit("unmake");
    let held = kit.add("acme/held", Delivery::Environment, everything(), 0);
    let again = || {
        opened(
            kit.scratch.folder().root(),
            Box::new(Shared(Arc::clone(&kit.kept))),
            Arc::new(PlainFiles),
            5,
        )
    };
    assert!(
        !again().unmake().unwrap(),
        "a vault that holds a record stays"
    );
    assert!(kit.scratch.folder().id_file().is_file());
    let removed = kit.vault.remove(&held).unwrap();
    kit.vault.finish(removed).unwrap();
    assert_eq!(
        kit.kept.entries.lock().unwrap().len(),
        1,
        "the key of the matcher alone"
    );
    assert!(
        again().unmake().unwrap(),
        "a vault that holds no record goes"
    );
    assert!(!kit.scratch.folder().root().exists());
    assert!(
        kit.kept.entries.lock().unwrap().is_empty(),
        "the key of the matcher goes with it"
    );
}

/// A vault that is open stands while `vault.json` holds its id, and no longer once it is unmade,
/// nor once another vault is made in its folder: a reader that keeps it open looks again.
#[test]
fn a_vault_that_is_kept_open_stands_until_its_folder_holds_another_id() {
    let kit = kit("stands");
    let again = || {
        opened(
            kit.scratch.folder().root(),
            Box::new(Shared(Arc::clone(&kit.kept))),
            Arc::new(PlainFiles),
            7,
        )
    };
    let kept = again();
    assert!(kept.stands().unwrap(), "the vault stands as it was opened");
    assert!(again().unmake().unwrap());
    assert!(
        !kept.stands().unwrap(),
        "a vault that was unmade no longer stands: Vault::stands"
    );
    let made = again();
    assert_ne!(made.id(), kept.id(), "the vault made again has another id");
    assert!(
        !kept.stands().unwrap(),
        "a vault whose folder holds another id no longer stands: Vault::stands"
    );
    assert!(made.stands().unwrap());
}

/// An opening that made the folder and whose id is not written takes the folder back, so that no
/// folder of a vault with no id stays; a folder that stood before the opening stays.
#[test]
fn an_opening_whose_id_is_not_written_takes_back_the_folder_that_it_made() {
    let scratch = Scratch::new("id-not-written");
    let open = |root: &Path| {
        Vault::open(Opening {
            folder: root.to_path_buf(),
            node: node(1),
            system: Err(BackendError::Unavailable("none in this test".to_owned())),
            files: Arc::new(Failing {
                failing: std::sync::atomic::AtomicBool::new(true),
            }),
            clock: Arc::new(SimulatedClock::new(Timestamp::from_unix_millis(0).unwrap())),
            entropy: Arc::new(SeededEntropy::new(4)),
            keys: Arc::new(SeededKeys::new(6)),
        })
    };
    let fresh = scratch.path().join("fresh");
    assert!(matches!(open(&fresh), Err(VaultError::Io(_))));
    assert!(
        !fresh.exists(),
        "the folder that the opening made is taken back: Vault::open"
    );
    let standing = scratch.path().join("standing");
    PlainFiles.folder(&standing).unwrap();
    assert!(matches!(open(&standing), Err(VaultError::Io(_))));
    assert!(standing.is_dir(), "a folder that stood before stays");
}

/// The files of a test whose writes fail while `failing` is set, as a full disk would.
struct Failing {
    failing: std::sync::atomic::AtomicBool,
}

impl Files for Failing {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("the disk of the test is full"));
        }
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// A revoke whose write fails removes the grant before it gives the error, so the grant admits no
/// use after it.
#[test]
fn a_revoke_whose_write_fails_leaves_no_grant_that_admits() {
    let files = Arc::new(Failing {
        failing: std::sync::atomic::AtomicBool::new(false),
    });
    let kit = kit_with("revoke-fails", Arc::clone(&files) as Arc<dyn Files>);
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let (_, grant) = written(
        kit.vault
            .grant(&session("coder"), core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (id, token) = grant.unwrap();
    files.failing.store(true, Ordering::SeqCst);
    assert!(matches!(kit.vault.revoke(&id), Err(VaultError::Io(_))));
    files.failing.store(false, Ordering::SeqCst);
    assert_eq!(
        kit.vault.admit(&token, &helped).err(),
        Some(VaultError::Grant),
        "a revoke that failed left a grant that admits a use: Vault::revoke"
    );
}

/// Uses are admitted while other grants are made and revoked beside them, and none fails: the
/// daemon reads the one file of the token's grant, and no file written or moved beside it.
#[test]
fn an_admit_beside_grants_made_and_revoked_never_fails() {
    let kit = kit("admit-race");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let coder = session("coder");
    let (_, grant) = written(
        kit.vault
            .grant(&coder, core::slice::from_ref(&helped))
            .unwrap(),
    );
    let (_, token) = grant.unwrap();
    std::thread::scope(|scope| {
        let vault = &kit.vault;
        let helped = &helped;
        let coder = &coder;
        let churn = scope.spawn(move || {
            for _ in 0..100 {
                let (_, other) =
                    written(vault.grant(coder, core::slice::from_ref(helped)).unwrap());
                let (other, _) = other.unwrap();
                vault.revoke(&other).unwrap();
            }
        });
        for n in 0..400 {
            let admitted = vault.admit(&token, helped);
            assert!(
                matches!(&admitted, Ok(delivered) if delivered.events().len() == 1),
                "admit {n} beside grants made and revoked: {:?}",
                admitted.err()
            );
        }
        churn.join().unwrap();
    });
}

/// The helper reads no value of a handle of another node.
#[test]
fn the_helper_reads_no_value_of_another_node() {
    let kit = kit("helper-node");
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let mut book = Book::default();
    for mut record in kit.vault.records().unwrap() {
        record.node = node(2);
        book.put(record);
    }
    PlainFiles
        .write(&kit.scratch.folder().book(), &book.to_text(kit.vault.id()))
        .unwrap();
    assert_eq!(
        kit.vault.helper(&helped).err(),
        Some(VaultError::Unknown(helped.clone()))
    );
    assert_eq!(kit.kept.reads(), 0);
}

/// What a store that asks the person does in the meantime, once.
type Meanwhile = Box<dyn FnOnce() + Send>;

/// A store that may ask the person: before it writes a value it runs what the test gave it, as
/// time passes while the person answers the store's prompt, and it removes nothing where the
/// test says so.
struct Asking {
    kept: Arc<Kept>,
    meanwhile: Mutex<Option<Meanwhile>>,
    removes: bool,
}

impl Asking {
    /// A store over `kept` that runs `meanwhile` at its first write of a value.
    fn new(kept: &Arc<Kept>, meanwhile: Meanwhile, removes: bool) -> Self {
        Self {
            kept: Arc::clone(kept),
            meanwhile: Mutex::new(Some(meanwhile)),
            removes,
        }
    }
}

impl Backend for Asking {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let meanwhile = match entry.handle() {
            Some(_) => self.meanwhile.lock().unwrap().take(),
            None => None,
        };
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Shared(Arc::clone(&self.kept)).put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        if !self.removes {
            return Err(BackendError::Failed("the store refused".to_owned()));
        }
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// The add of `handle` for the environment, for every use.
fn adding(handle: &Handle) -> Add {
    Add {
        handle: handle.clone(),
        backend: None,
        delivery: Some(Delivery::Environment),
        scope: everything(),
    }
}

/// Whether the whole name `name` of an entry is one of a key of the matcher, with an id or without.
fn is_matcher_key(name: &str) -> bool {
    let account = name.rsplit('/').next().unwrap_or_default();
    account == EntryName::MATCHER || account.starts_with(&format!("{}.", EntryName::MATCHER))
}

/// The names of the entries of keys of the matcher in `kept`.
fn matcher_keys(kept: &Kept) -> Vec<String> {
    let entries = kept.entries.lock().unwrap();
    entries
        .keys()
        .filter(|name| is_matcher_key(name))
        .cloned()
        .collect()
}

/// The names of the entries of values that `kept` holds, and the value of each: not the keys of
/// the matcher.
fn entries(kept: &Kept) -> BTreeMap<String, Vec<u8>> {
    let entries = kept.entries.lock().unwrap();
    entries
        .iter()
        .filter(|(name, _)| !is_matcher_key(name))
        .map(|(name, value)| (name.clone(), bytes(value)))
        .collect()
}

/// An add holds no lock while its store may ask the person (decision T88): another command takes
/// the lock of the folder in the meantime, as an admit or a revoke of the daemon does.
#[test]
fn an_add_holds_no_lock_while_its_store_may_ask_the_person() {
    let scratch = Scratch::new("add-asks");
    let kept = Arc::new(Kept::default());
    let folder = scratch.folder();
    let taken = Arc::new(Mutex::new(None));
    let meanwhile: Meanwhile = {
        let (folder, taken) = (folder.clone(), Arc::clone(&taken));
        Box::new(move || *taken.lock().unwrap() = Some(folder.lock().map(drop).is_ok()))
    };
    let store = Asking::new(&kept, meanwhile, true);
    let vault = opened(folder.root(), Box::new(store), Arc::new(PlainFiles), 5);
    let canary = Canary::new(SEED, 1);
    let asked = handle("acme/asks");
    let value = Secret::new(canary.values()[0].clone());
    let added = vault.add(adding(&asked), value).unwrap();
    assert_eq!(
        *taken.lock().unwrap(),
        Some(true),
        "the lock was held while the store could ask the person: Vault::add"
    );
    let entry = EntryName::new(vault.id(), &asked, &added.record.mark);
    assert_eq!(
        entries(&kept),
        BTreeMap::from([(entry.text(), canary.values()[0].clone())])
    );
}

/// A store over `kept` that runs `meanwhile` once, after it wrote the key of the matcher, where a
/// store may ask the person as it may for a value.
struct AtKey {
    kept: Arc<Kept>,
    meanwhile: Mutex<Option<Meanwhile>>,
}

impl Backend for AtKey {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let put = Shared(Arc::clone(&self.kept)).put(entry, value);
        let meanwhile = match entry.handle() {
            None => self.meanwhile.lock().unwrap().take(),
            Some(_) => None,
        };
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        put
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// An add reads the key of the matcher, and makes it where it is missing, outside the lock
/// (decision T88): a second add from another opening of the folder, made while the store of the
/// first add writes the key, finishes, and so does the first, under the one key.
#[test]
fn an_add_reads_and_makes_the_key_of_the_matcher_outside_the_lock() {
    let scratch = Scratch::new("add-key-asks");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let (first, later) = (handle("acme/first"), handle("acme/later"));
    let other: Arc<Mutex<Option<Result<(), VaultError>>>> = Arc::new(Mutex::new(None));
    let meanwhile: Meanwhile = {
        let (root, kept, later) = (root.clone(), Arc::clone(&kept), later.clone());
        let (value, other) = (canary.values()[1].clone(), Arc::clone(&other));
        Box::new(move || {
            let vault = opened(&root, Box::new(Shared(kept)), Arc::new(PlainFiles), 6);
            let added = vault.add(adding(&later), Secret::new(value)).map(drop);
            *other.lock().unwrap() = Some(added);
        })
    };
    let store = AtKey {
        kept: Arc::clone(&kept),
        meanwhile: Mutex::new(Some(meanwhile)),
    };
    let vault = opened(&root, Box::new(store), Arc::new(PlainFiles), 7);
    let value = Secret::new(canary.values()[0].clone());
    vault.add(adding(&first), value).unwrap();
    assert_eq!(
        *other.lock().unwrap(),
        Some(Ok(())),
        "the lock was held while the store could ask the person for the key: Vault::add"
    );
    assert_eq!(found(&vault, &text_of(&canary.values()[0])), [first]);
    assert_eq!(found(&vault, &text_of(&canary.values()[1])), [later]);
}

/// Two adds of one handle, the second made while the store of the first asks the person: the
/// first finds the handle taken under the lock, removes its own entry and says so, and the record
/// and the one entry left are the second's (decision T88).
#[test]
fn an_add_that_loses_the_race_removes_its_own_entry_and_says_so() {
    let scratch = Scratch::new("add-race");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let raced = handle("acme/raced");
    let meanwhile: Meanwhile = {
        let (root, kept, raced) = (root.clone(), Arc::clone(&kept), raced.clone());
        let second = canary.values()[1].clone();
        Box::new(move || {
            let other = opened(&root, Box::new(Shared(kept)), Arc::new(PlainFiles), 6);
            other.add(adding(&raced), Secret::new(second)).unwrap();
        })
    };
    let store = Asking::new(&kept, meanwhile, true);
    let vault = opened(&root, Box::new(store), Arc::new(PlainFiles), 5);
    let value = Secret::new(canary.values()[0].clone());
    assert_eq!(
        vault.add(adding(&raced), value).err(),
        Some(VaultError::Raced(raced.clone()))
    );
    let record = vault.record(&raced).unwrap().unwrap();
    let entry = EntryName::new(vault.id(), &raced, &record.mark);
    assert_eq!(
        entries(&kept),
        BTreeMap::from([(entry.text(), canary.values()[1].clone())]),
        "the store holds the entry of the add that lost: Vault::add"
    );
    let ask = Ask {
        handle: raced,
        variable: VariableName::try_from("RACED_KEY".to_owned()).unwrap(),
    };
    let (_, environment) = written(vault.environment(&session("builder"), &[ask]).unwrap());
    let mut command = Command::new("a-program-of-the-test");
    environment.unwrap().apply(&mut command);
    let given: Vec<_> = command
        .get_envs()
        .map(|(_, value)| value.map(ToOwned::to_owned))
        .collect();
    let second = String::from_utf8(canary.values()[1].clone()).unwrap();
    assert_eq!(given, [Some(std::ffi::OsString::from(second))]);
}

/// An add that finds the lock held after it stored its value removes the entry again and says
/// that the vault is busy, and so it removes the key of the matcher that it made, which no
/// `known.json` records (decision T171); where the store does not remove them, the add says
/// which entries are left.
#[test]
fn an_add_that_does_not_finish_removes_its_entry_or_says_it_is_left() {
    for removes in [true, false] {
        let scratch = Scratch::new(if removes { "add-busy" } else { "add-left" });
        let kept = Arc::new(Kept::default());
        let folder = scratch.folder();
        let held = Arc::new(Mutex::new(None));
        let meanwhile: Meanwhile = {
            let (folder, held) = (folder.clone(), Arc::clone(&held));
            Box::new(move || *held.lock().unwrap() = Some(folder.lock().unwrap()))
        };
        let store = Asking::new(&kept, meanwhile, removes);
        let vault = opened(folder.root(), Box::new(store), Arc::new(PlainFiles), 5);
        let canary = Canary::new(SEED, 1);
        let late = handle("acme/late");
        let value = Secret::new(canary.values()[0].clone());
        let error = vault.add(adding(&late), value).err();
        assert_eq!(vault.record(&late).unwrap(), None);
        if removes {
            assert_eq!(error, Some(VaultError::Busy));
            assert!(
                entries(&kept).is_empty(),
                "the entry of an add that did not finish stays"
            );
            assert_eq!(
                matcher_keys(&kept),
                Vec::<String>::new(),
                "the key of the matcher that no known.json records stays: Vault::add"
            );
        } else {
            let left = entries(&kept);
            let Some(VaultError::Left {
                error,
                entry,
                removal,
            }) = error
            else {
                panic!("an entry left is not said: {error:?}");
            };
            let VaultError::Left {
                error,
                entry: key,
                removal: key_removal,
            } = *error
            else {
                panic!("the key of the matcher left is not said");
            };
            assert_eq!(*error, VaultError::Busy);
            assert_eq!(left.keys().collect::<Vec<_>>(), [&entry]);
            assert_eq!(matcher_keys(&kept), [key]);
            for removal in [removal, key_removal] {
                assert_eq!(
                    removal,
                    BackendError::Failed("the store refused".to_owned())
                );
            }
        }
        drop(held);
    }
}

/// A folder of the vault, or its folder of grants, that the group or others may change is
/// refused at the opening, and so is a link under its folder of encrypted files; one that another
/// user owns is refused by the rule.
#[cfg(unix)]
#[test]
fn a_folder_that_another_may_change_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let kit = kit("folder-mode");
    let folder = kit.scratch.folder();
    let open = || {
        Vault::open(Opening {
            folder: folder.root().to_path_buf(),
            node: node(1),
            system: Err(BackendError::Unavailable("none in this test".to_owned())),
            files: Arc::new(PlainFiles),
            clock: Arc::new(SimulatedClock::new(Timestamp::from_unix_millis(0).unwrap())),
            entropy: Arc::new(SeededEntropy::new(4)),
            keys: Arc::new(SeededKeys::new(6)),
        })
        .map(|_| ())
    };
    assert_eq!(open(), Ok(()));
    let mode = |path: &Path, mode: u32| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    for wide in [0o777, 0o720, 0o702] {
        mode(folder.root(), wide);
        assert_eq!(
            open(),
            Err(VaultError::Folder(
                "another user may change a folder of the vault"
            )),
            "a folder of mode {wide:o} is opened: Vault::open"
        );
    }
    mode(folder.root(), 0o700);
    PlainFiles.folder(&folder.grants()).unwrap();
    mode(&folder.grants(), 0o777);
    assert!(matches!(open(), Err(VaultError::Folder(_))));
    mode(&folder.grants(), 0o700);
    assert_eq!(open(), Ok(()));
    // The folders of the encrypted files, under a vault folder that others may read and enter:
    // a user who may change one could move the file of one handle onto the name of another.
    mode(folder.root(), 0o755);
    let deep = folder.files().join("acme");
    PlainFiles.folder(&deep).unwrap();
    for wide in [folder.files(), deep.clone()] {
        mode(&wide, 0o777);
        assert!(
            matches!(open(), Err(VaultError::Folder(_))),
            "a folder of encrypted files that another may change is opened: Vault::open"
        );
        mode(&wide, 0o700);
    }
    assert_eq!(open(), Ok(()));
    // A link under the folder of encrypted files, to a folder that another may change or to a
    // file: the reads would follow the first, which no check of the folders reaches.
    let loose = folder.root().join("loose");
    PlainFiles.folder(&loose).unwrap();
    mode(&loose, 0o777);
    for (link, to) in [
        (folder.files().join("linked"), loose.clone()),
        (deep.join("linked.age"), folder.book()),
    ] {
        std::os::unix::fs::symlink(&to, &link).unwrap();
        assert_eq!(
            open(),
            Err(VaultError::Folder("a folder of the vault holds a link")),
            "a link under the folder of encrypted files is opened: Vault::open"
        );
        std::fs::remove_file(&link).unwrap();
    }
    assert_eq!(open(), Ok(()));
    // A grant is written only into a folder of grants that the user holds alone.
    let vault = opened(
        folder.root(),
        Box::new(Shared(Arc::clone(&kit.kept))),
        Arc::new(PlainFiles),
        7,
    );
    let helped = handle("acme/helped");
    let value = Secret::new(kit.canary.values()[0].clone());
    let add = Add {
        delivery: Some(Delivery::Helper),
        ..adding(&helped)
    };
    vault.add(add, value).unwrap();
    mode(&folder.grants(), 0o777);
    assert!(
        matches!(
            vault
                .grant(&session("coder"), core::slice::from_ref(&helped))
                .err(),
            Some(VaultError::Folder(_))
        ),
        "a grant is written into a folder of grants that another may change: Vault::grant"
    );
    mode(&folder.grants(), 0o700);
    let user = crate::folder::user();
    assert_eq!(
        crate::folder::refused_folder(0o40700, user.wrapping_add(1), user),
        Some("another user owns a folder of the vault")
    );
    assert_eq!(crate::folder::refused_folder(0o40755, user, user), None);
}

/// Files that count the reads and the listings of the vault.
#[derive(Default)]
struct Counting {
    reads: AtomicUsize,
    lists: AtomicUsize,
}

impl Files for Counting {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
        self.lists.fetch_add(1, Ordering::SeqCst);
        PlainFiles.list(folder)
    }
}

/// An admit reads the one file of its grant, named by the tag of its token, and the book, and
/// lists no folder, however many grants there are.
#[test]
fn an_admit_reads_the_one_file_of_its_grant() {
    let counting = Arc::new(Counting::default());
    let kit = kit_with("admit-one-file", Arc::clone(&counting) as Arc<dyn Files>);
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 0);
    let mut tokens = Vec::new();
    for role_name in ["coder", "builder", "reviewer"] {
        let (_, grant) = written(
            kit.vault
                .grant(&session(role_name), core::slice::from_ref(&helped))
                .unwrap(),
        );
        tokens.push(grant.unwrap().1);
    }
    let reads = counting.reads.load(Ordering::SeqCst);
    let lists = counting.lists.load(Ordering::SeqCst);
    let (events, admitted) = written(kit.vault.admit(&tokens[1], &helped).unwrap());
    assert_eq!(admitted, Some(()), "{events:?}");
    assert_eq!(
        (
            counting.reads.load(Ordering::SeqCst) - reads,
            counting.lists.load(Ordering::SeqCst) - lists
        ),
        (2, 0),
        "an admit reads more than the file of its grant and the book: Vault::admit"
    );
}

/// A store that writes the entry and then says that the write failed, as a write whose sync fails
/// after its file is in place, and removes an entry where `removes` says so.
struct Late {
    kept: Arc<Kept>,
    removes: bool,
}

impl Backend for Late {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).put(entry, value)?;
        Err(BackendError::Failed("the sync failed".to_owned()))
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        if !self.removes {
            return Err(BackendError::Failed("the store refused".to_owned()));
        }
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// An add whose store says that its write failed removes the entry, which may be in place, and
/// says which entry is left where the store does not remove it.
#[test]
fn an_add_whose_write_fails_removes_its_entry_or_says_it_is_left() {
    for removes in [true, false] {
        let scratch = Scratch::new(if removes { "put-fails" } else { "put-left" });
        let kept = Arc::new(Kept::default());
        let store = Late {
            kept: Arc::clone(&kept),
            removes,
        };
        let vault = opened(
            scratch.folder().root(),
            Box::new(store),
            Arc::new(PlainFiles),
            5,
        );
        let canary = Canary::new(SEED, 1);
        let late = handle("acme/late");
        let value = Secret::new(canary.values()[0].clone());
        let error = vault.add(adding(&late), value).err();
        let failed = VaultError::Backend(BackendError::Failed("the sync failed".to_owned()));
        assert_eq!(vault.record(&late).unwrap(), None);
        if removes {
            assert_eq!(error, Some(failed));
            assert!(
                entries(&kept).is_empty(),
                "the entry of a failed write stays"
            );
        } else {
            let Some(VaultError::Left { error, entry, .. }) = error else {
                panic!("an entry left is not said: {error:?}");
            };
            assert_eq!(*error, failed);
            assert_eq!(entries(&kept).keys().collect::<Vec<_>>(), [&entry]);
        }
    }
}

/// `value` between words, as a session could print it.
fn text_of(value: &[u8]) -> Vec<u8> {
    [b"the value is ".as_slice(), value, b" and no more"].concat()
}

/// The handles whose values the matcher of `vault` finds in `text`, in the order of their spans.
fn found(vault: &Vault, text: &[u8]) -> Vec<Handle> {
    let matcher = vault.matcher().unwrap();
    matcher
        .find(text)
        .into_iter()
        .map(|span| span.handle)
        .collect()
}

impl Kit {
    /// The id of the key of the matcher that `known.json` records, or none.
    fn recorded(&self) -> Option<KeyId> {
        std::fs::read(self.scratch.folder().known())
            .ok()
            .and_then(|bytes| Known::from_text(&bytes))
            .and_then(|known| known.key())
            .map(KeyId::of_bytes)
    }

    /// The name of the entry of the key of the matcher that `known.json` records, or of the entry
    /// without an id where it records none.
    fn key_entry(&self) -> String {
        match self.recorded() {
            Some(id) => EntryName::matcher(self.vault.id(), id).text(),
            None => EntryName::matcher_without_id(self.vault.id()).text(),
        }
    }

    /// The bytes of the key of the matcher in the store, or `None`.
    fn key(&self) -> Option<Vec<u8>> {
        let entries = self.kept.entries.lock().unwrap();
        entries.get(&self.key_entry()).map(bytes)
    }

    /// The name of the entry of the value of `handle`.
    fn entry(&self, handle: &Handle) -> String {
        let record = self.vault.record(handle).unwrap().unwrap();
        EntryName::new(self.vault.id(), handle, &record.mark).text()
    }

    /// Takes an entry out of the store, as a person could with the store's own tool.
    fn take(&self, entry: &str) -> Option<Secret> {
        self.kept.entries.lock().unwrap().remove(entry)
    }
}

/// An add takes the prints of a guarded value under the key of the matcher, which it makes with
/// the first, and the record says that the value is seen; a value too short to be guarded has no
/// prints. The matcher finds each guarded value, and `known.json` holds none of them.
#[test]
fn the_matcher_finds_each_guarded_value_that_was_added() {
    let kit = kit("matcher-finds");
    assert_eq!(kit.vault.matcher().unwrap().handles(), 0);
    assert_eq!(kit.key(), None, "a key is read or made for an empty vault");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let helped = kit.add("acme/helped", Delivery::Helper, everything(), 1);
    let short = handle("acme/short");
    let add = Add {
        delivery: None,
        ..adding(&short)
    };
    let added = kit.vault.add(add, Secret::new(b"short".to_vec())).unwrap();
    assert_eq!(
        (added.record.guard, added.record.seen),
        (Guard::TooShort, false)
    );
    assert!(kit.vault.record(&first).unwrap().unwrap().seen);
    assert_eq!(kit.key().map(|key| key.len()), Some(MATCHER_KEY));
    let values = kit.canary.values();
    let text = [text_of(&values[0]), text_of(&values[1]), text_of(b"short")].concat();
    assert_eq!(
        found(&kit.vault, &text),
        [first, helped],
        "an added value is not found: Vault::add"
    );
    let known = std::fs::read(kit.scratch.folder().known()).unwrap();
    assert_eq!(
        kit.search("known.json", &String::from_utf8(known).unwrap()),
        0
    );
}

/// Where the key of the matcher is missing, no matcher is made, never the empty one in its place,
/// and no value is added, until `hive secrets check` has made a new key and the prints again
/// (decision T73).
#[test]
fn a_missing_key_of_the_matcher_fails_closed_until_check_makes_the_prints_again() {
    let kit = kit("matcher-no-key");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let second = kit.add("acme/second", Delivery::Helper, everything(), 1);
    let values = kit.canary.values();
    let old = kit.key().unwrap();
    kit.take(&kit.key_entry()).unwrap();
    let missing = Some(VaultError::Matcher("the key of the matcher is missing"));
    assert_eq!(
        kit.vault.matcher().err(),
        missing,
        "a matcher is made without its key: Vault::matcher"
    );
    let third = handle("acme/third");
    let value = Secret::new(values[2].clone());
    assert_eq!(
        kit.vault.add(adding(&third), value).err(),
        missing,
        "a value is added without its prints: Vault::add"
    );
    assert_eq!(kit.key(), None, "a key is made in place of a lost one");
    assert_eq!(entries(&kit.kept).len(), 2);
    let read = |handle: &Handle| super::Checked {
        handle: handle.clone(),
        read: Ok(()),
    };
    assert_eq!(kit.vault.check().unwrap(), [read(&first), read(&second)]);
    assert_ne!(kit.key(), Some(old));
    let text = [text_of(&values[0]), text_of(&values[1])].concat();
    assert_eq!(found(&kit.vault, &text), [first, second]);
}

/// Prints taken under another key than the store holds, prints that are missing, and a file of
/// prints that does not read each close the matcher; an add whose key is not the key of the
/// prints is refused and removes its entry. `hive secrets check` opens the matcher again.
#[test]
fn prints_under_another_key_or_missing_close_the_matcher_until_check() {
    let kit = kit("matcher-other-key");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let values = kit.canary.values();
    let other = Secret::new(vec![7; MATCHER_KEY]);
    kit.kept
        .entries
        .lock()
        .unwrap()
        .insert(kit.key_entry(), other);
    let another = Some(VaultError::Matcher(
        "the fingerprints were taken under another key",
    ));
    assert_eq!(
        kit.vault.matcher().err(),
        another,
        "a matcher is made of prints under another key: Vault::matcher"
    );
    let second = handle("acme/second");
    let value = Secret::new(values[1].clone());
    assert_eq!(
        kit.vault.add(adding(&second), value).err(),
        another,
        "an add joins prints taken under another key: Vault::add"
    );
    assert_eq!(entries(&kit.kept).len(), 1);
    kit.vault.check().unwrap();
    assert_eq!(
        found(&kit.vault, &text_of(&values[0])),
        core::slice::from_ref(&first)
    );
    let known = kit.scratch.folder().known();
    for (text, words) in [
        (None, "a guarded value has no fingerprints"),
        (Some(b"not json".as_slice()), "the fingerprints do not read"),
    ] {
        match text {
            None => std::fs::remove_file(&known).unwrap(),
            Some(text) => PlainFiles.write(&known, text).unwrap(),
        }
        assert_eq!(
            kit.vault.matcher().err(),
            Some(VaultError::Matcher(words)),
            "a matcher is made without the prints of a value: Vault::matcher"
        );
        kit.vault.check().unwrap();
        assert_eq!(
            found(&kit.vault, &text_of(&values[0])),
            core::slice::from_ref(&first)
        );
    }
}

/// A check that makes a new key takes every print anew: a value that does not read is then unseen,
/// and the matcher stays closed until a later check reads it. Under a key that stays, a value that
/// does not read keeps its prints.
#[test]
fn a_value_that_a_check_under_a_new_key_cannot_read_keeps_the_matcher_closed() {
    let kit = kit("check-unread");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let second = kit.add("acme/second", Delivery::Environment, everything(), 1);
    let values = kit.canary.values();
    let text = [text_of(&values[0]), text_of(&values[1])].concat();
    kit.take(&kit.key_entry()).unwrap();
    kit.take(&kit.entry(&second)).unwrap();
    let checked = kit.vault.check().unwrap();
    assert_eq!(
        checked[1].read,
        Err(VaultError::Backend(BackendError::Missing))
    );
    assert!(
        !kit.vault.record(&second).unwrap().unwrap().seen,
        "a value that did not read keeps prints under a key that is gone: Vault::check"
    );
    assert_eq!(
        kit.vault.matcher().err(),
        Some(VaultError::Matcher("a guarded value has no fingerprints"))
    );
    kit.kept.put(&kit.vault, &second, &values[1]);
    assert!(kit.vault.check().unwrap().iter().all(|c| c.read.is_ok()));
    assert_eq!(found(&kit.vault, &text), [first.clone(), second.clone()]);
    kit.take(&kit.entry(&second)).unwrap();
    assert!(kit.vault.check().unwrap()[1].read.is_err());
    assert!(kit.vault.record(&second).unwrap().unwrap().seen);
    assert_eq!(found(&kit.vault, &text), [first, second]);
}

/// The files of a vault that a command may write: its book, its prints, its key file and the names
/// of its encrypted files.
fn written_files(folder: &Folder) -> (Vec<u8>, Vec<u8>, bool, Vec<PathBuf>) {
    let read = |path: PathBuf| std::fs::read(path).unwrap_or_default();
    let files = [folder.files(), folder.files().join("acme")]
        .iter()
        .flat_map(|folder| PlainFiles.list(folder).unwrap())
        .collect();
    (
        read(folder.book()),
        read(folder.known()),
        folder.file_key().exists(),
        files,
    )
}

/// Why no store of the system answers a person who came by `ssh` and has no session bus.
fn no_bus() -> BackendError {
    BackendError::Unavailable("no session bus answers".to_owned())
}

/// Why no store of the system answers where the person says that the node has none.
fn named_none() -> BackendError {
    BackendError::NoStore("the settings name none".to_owned())
}

/// The vault of `kit` on node 1 where no store of the system answers, as `why` says.
fn away_from(kit: &Kit, why: BackendError) -> Vault {
    let folder = kit.scratch.folder();
    opened_over(folder.root(), Err(why), Arc::new(PlainFiles), 11)
}

/// The answer where the store that does not answer, as `why` says, may hold the key of the matcher
/// and keeps the values of `kept`.
fn out_of_reach(why: BackendError, kept: &[&Handle]) -> VaultError {
    VaultError::Away {
        why,
        kept: kept.iter().map(|handle| (*handle).clone()).collect(),
    }
}

/// An add of `handle` to the encrypted file.
fn in_the_file(handle: &Handle) -> Add {
    Add {
        backend: Some(BackendKind::File),
        ..adding(handle)
    }
}

/// Where no store of the system answers a command, a key of the matcher that a vault with a value
/// in that store records is out of reach and not missing: a check and an add name that value, make
/// no key in the encrypted file and change nothing, and the matcher still stands for a command that
/// the store answers. So it is where the person says that the node has no store, until no record
/// names a value in it: a check then makes the prints again without the store.
#[test]
fn a_command_that_no_store_of_the_system_answers_makes_no_key_of_the_matcher() {
    let kit = kit("check-no-store");
    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
    let filed = handle("acme/filed");
    let values = kit.canary.values();
    kit.vault
        .add(in_the_file(&filed), Secret::new(values[1].clone()))
        .unwrap();
    let folder = kit.scratch.folder();
    let before = written_files(&folder);
    let text = [text_of(&values[0]), text_of(&values[1])].concat();
    let another = handle("acme/another");
    for why in [no_bus(), named_none()] {
        let away = away_from(&kit, why.clone());
        let refused = out_of_reach(why, &[&kept]);
        assert_eq!(
            away.check().err().as_ref(),
            Some(&refused),
            "a check takes a key that is out of reach for one that is lost: Vault::check"
        );
        for add in [adding(&another), in_the_file(&another)] {
            assert_eq!(
                away.add(add, Secret::new(values[2].clone())).err().as_ref(),
                Some(&refused),
                "an add says that the key is missing, or makes one: Vault::add"
            );
        }
        assert_eq!(away.matcher().err(), Some(refused), "the matcher is closed");
        assert!(
            written_files(&folder) == before,
            "a command that the store did not answer changed the vault"
        );
        assert_eq!(found(&kit.vault, &text), [kept.clone(), filed.clone()]);
    }

    let gone = away_from(&kit, named_none());
    let removed = gone.remove(&kept).unwrap();
    assert!(gone.finish(removed).is_err(), "the store keeps the entry");
    let checked = gone.check().unwrap();
    assert_eq!(checked.len(), 1);
    assert_eq!(checked[0].read, Ok(()));
    gone.add(adding(&kept), Secret::new(values[0].clone()))
        .unwrap();
    assert_eq!(found(&gone, &text), [kept, filed]);
}

/// The key is out of reach as well where the book names no value in the store and the vault keeps
/// a print that was taken under it: the one of a handle that another command removes now, whose
/// removal may be taken back, the one of a removed handle, which stays for a session that may
/// still hold the value, and the one of a value in the encrypted file. Only where the person says
/// that the node has no store does a check make another key, and the print of a removed handle goes.
#[test]
fn a_print_that_the_vault_keeps_holds_its_key_while_no_store_answers() {
    let kit = kit("prints-no-store");
    let value = kit.add("acme/removed", Delivery::Environment, everything(), 0);
    let folder = kit.scratch.folder();
    let values = kit.canary.values();
    let text = [text_of(&values[0]), text_of(&values[1])].concat();
    let away = away_from(&kit, no_bus());
    let refused = out_of_reach(no_bus(), &[]);

    let change = kit.vault.remove(&value).unwrap();
    assert_eq!(away.check().err().as_ref(), Some(&refused));
    kit.vault.undo(change).unwrap();
    assert_eq!(found(&kit.vault, &text), std::slice::from_ref(&value));

    let change = kit.vault.remove(&value).unwrap();
    kit.vault.finish(change).unwrap();
    let filed = handle("acme/filed");
    kit.vault
        .add(in_the_file(&filed), Secret::new(values[1].clone()))
        .unwrap();
    let before = written_files(&folder);
    assert_eq!(away.check().err().as_ref(), Some(&refused));
    let another = Secret::new(values[2].clone());
    assert_eq!(
        away.add(adding(&handle("acme/another")), another).err(),
        Some(refused),
        "an add says that the key is missing: Vault::out_of_reach"
    );
    assert!(written_files(&folder) == before, "the vault is changed");
    assert_eq!(found(&kit.vault, &text), [value, filed.clone()]);

    let gone = away_from(&kit, named_none());
    let another = Secret::new(values[2].clone());
    assert_eq!(
        gone.add(adding(&handle("acme/another")), another).err(),
        Some(out_of_reach(named_none(), &[])),
        "an add says that a key in the store that the settings give up is missing"
    );
    assert!(written_files(&folder) == before, "the vault is changed");
    assert_eq!(gone.check().unwrap().len(), 1);
    assert_eq!(found(&gone, &text), [filed]);
}

/// A rotation of a value in the store that does not answer is out of reach as well, also of one too
/// short to be guarded: it names every handle whose value is in that store, the short one among
/// them, as a check does, since each is lost where the store is, and it changes nothing.
#[test]
fn a_rotation_of_a_value_in_a_store_that_does_not_answer_names_all_that_the_store_keeps() {
    let kit = kit("rotate-no-store");
    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
    let short = handle("acme/short");
    let brokered = Add {
        delivery: Some(Delivery::Brokered),
        ..adding(&short)
    };
    kit.vault
        .add(brokered, Secret::new(b"short".to_vec()))
        .unwrap();
    let folder = kit.scratch.folder();
    let before = written_files(&folder);
    for why in [no_bus(), named_none()] {
        let away = away_from(&kit, why.clone());
        let refused = out_of_reach(why, &[&kept, &short]);
        for handle in [&kept, &short] {
            let value = Secret::new(kit.canary.values()[1].clone());
            assert_eq!(
                away.rotate(handle, value).err().as_ref(),
                Some(&refused),
                "a rotation gives no way on: Vault::rotate"
            );
        }
        assert_eq!(away.check().err(), Some(refused));
        assert!(written_files(&folder) == before, "the vault is changed");
    }
    // Once the guarded value is out of the book, the short one holds no check back.
    let gone = away_from(&kit, named_none());
    let removed = gone.remove(&kept).unwrap();
    assert!(gone.finish(removed).is_err(), "the store keeps the entry");
    assert_eq!(gone.check(), Ok(Vec::new()));
}

/// A store of the system over `kept` that opened, and answers nothing any more once `quiet` is set,
/// as the keychain of a user whose file was taken away.
struct Quits {
    kept: Arc<Kept>,
    quiet: Arc<AtomicBool>,
}

impl Quits {
    fn answers(&self) -> Result<Shared, BackendError> {
        if self.quiet.load(Ordering::SeqCst) {
            Err(no_bus())
        } else {
            Ok(Shared(Arc::clone(&self.kept)))
        }
    }
}

impl Backend for Quits {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        self.answers()?.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.answers()?.get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.answers()?.remove(entry)
    }
}

/// A store that opened and then stops answering gives the same answer as one that did not open: a
/// check, an add and a rotation name what the store keeps, and change nothing.
#[test]
fn a_store_that_stops_answering_after_its_opening_is_away_as_one_that_did_not_open() {
    let kit = kit("store-quits");
    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
    let folder = kit.scratch.folder();
    let values = kit.canary.values();
    let quiet = Arc::new(AtomicBool::new(false));
    let store = Quits {
        kept: Arc::clone(&kit.kept),
        quiet: Arc::clone(&quiet),
    };
    let vault = opened(folder.root(), Box::new(store), Arc::new(PlainFiles), 12);
    assert_eq!(vault.check().unwrap().len(), 1);
    let before = written_files(&folder);
    quiet.store(true, Ordering::SeqCst);

    let refused = out_of_reach(no_bus(), &[&kept]);
    assert_eq!(
        vault.check().err().as_ref(),
        Some(&refused),
        "a check gives the bare words of the store: Vault::match_key"
    );
    assert_eq!(vault.matcher().err().as_ref(), Some(&refused));
    let value = || Secret::new(values[1].clone());
    for answer in [
        vault.add(adding(&handle("acme/another")), value()).err(),
        vault.rotate(&kept, value()).err(),
    ] {
        // The store does not say either whether it removed what it may have written.
        assert!(
            matches!(answer, Some(VaultError::Left { error, .. }) if *error == refused),
            "a write gives the bare words of the store"
        );
    }
    assert!(written_files(&folder) == before, "the vault is changed");
    quiet.store(false, Ordering::SeqCst);
    assert_eq!(found(&vault, &text_of(&values[0])), [kept]);
}

/// Plain files that run `meanwhile` after the first read of the book, as another command that
/// changes the vault between two reads of a check does.
struct AfterTheBook {
    book: PathBuf,
    meanwhile: Mutex<Option<Meanwhile>>,
}

impl Files for AfterTheBook {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        let bytes = PlainFiles.read(path);
        if path == self.book {
            let meanwhile = self.meanwhile.lock().unwrap().take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
        }
        bytes
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// An add of a command that opened the store before the person said that the node has none may land
/// between the check's read of the book and its read of the prints. The check then reads prints
/// without a guarded value in the store, which would let it make another key: it finds the new
/// record under the lock, writes nothing and says that the vault is busy, and the key that it made
/// is gone.
#[test]
fn a_check_drops_no_print_of_a_value_that_was_added_after_it_read_the_book() {
    let kit = kit("check-late-add");
    let kept = handle("acme/kept");
    let value = kit.canary.values()[0].clone();
    let folder = kit.scratch.folder();
    let meanwhile: Meanwhile = {
        let (root, store) = (folder.root().to_path_buf(), Arc::clone(&kit.kept));
        let (kept, value) = (kept.clone(), value.clone());
        Box::new(move || {
            let other = opened(&root, Box::new(Shared(store)), Arc::new(PlainFiles), 6);
            other.add(adding(&kept), Secret::new(value)).unwrap();
        })
    };
    let files = AfterTheBook {
        book: folder.book(),
        meanwhile: Mutex::new(Some(meanwhile)),
    };
    let gone = opened_over(folder.root(), Err(named_none()), Arc::new(files), 11);
    assert_eq!(
        gone.check().err(),
        Some(VaultError::Busy),
        "a check drops the prints of a value that it did not read: Vault::check"
    );
    assert_eq!(
        found(&kit.vault, &text_of(&value)),
        std::slice::from_ref(&kept)
    );
    assert_eq!(
        PlainFiles.list(&folder.files()).unwrap(),
        Vec::<PathBuf>::new(),
        "the key that the check made stays"
    );
    assert_eq!(
        gone.check().err(),
        Some(out_of_reach(named_none(), &[&kept]))
    );
}

/// A key of the encrypted file that is not the one recorded, as in the entry without an id of a
/// build before the ids, is not taken while the store that may hold the recorded one does not
/// answer: the prints of the value in that store stay.
#[test]
fn another_key_in_the_file_is_not_taken_while_no_store_answers() {
    let kit = kit("another-key-no-store");
    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
    let folder = kit.scratch.folder();
    let file = crate::backends::file::FileStore::new(folder.clone(), Arc::new(PlainFiles));
    let without_id = EntryName::matcher_without_id(kit.vault.id());
    file.put(&without_id, &Secret::new(vec![9; MATCHER_KEY]))
        .unwrap();
    let before = written_files(&folder);
    assert_eq!(
        away_from(&kit, no_bus()).check().err(),
        Some(out_of_reach(no_bus(), &[&kept])),
        "a check takes prints under another key than the one that the store may hold"
    );
    assert!(written_files(&folder) == before, "the vault is changed");
    let text = text_of(&kit.canary.values()[0]);
    assert_eq!(found(&kit.vault, &text), [kept]);
}

/// So it is where the vault holds no print, as after a check under a new key that read no value: an
/// add and a rotation, which make the key of a vault without prints, make none while the store that
/// keeps a value and may hold the recorded key does not answer, and an add makes no key of the
/// encrypted file.
#[test]
fn a_vault_without_prints_makes_no_key_while_the_store_of_a_value_does_not_answer() {
    for of_a_file in [false, true] {
        let kit = kit(&format!("no-prints-no-store-{of_a_file}"));
        let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
        let filed = handle("acme/filed");
        let values = kit.canary.values();
        let folder = kit.scratch.folder();
        if of_a_file {
            let value = Secret::new(values[1].clone());
            kit.vault.add(in_the_file(&filed), value).unwrap();
            for file in PlainFiles.list(&folder.files().join("acme")).unwrap() {
                PlainFiles.remove(&file).unwrap();
            }
        }
        kit.take(&kit.key_entry()).unwrap();
        kit.take(&kit.entry(&kept)).unwrap();
        let checked = kit.vault.check().unwrap();
        assert!(checked.iter().all(|one| one.read.is_err()));
        assert!(kit.vault.records().unwrap().iter().all(|one| !one.seen));
        let before = written_files(&folder);
        assert_eq!(before.2, of_a_file, "the key of the encrypted file");
        let away = away_from(&kit, no_bus());
        let value = Secret::new(values[2].clone());
        let refused = if of_a_file {
            away.rotate(&filed, value).err()
        } else {
            away.add(adding(&filed), value).err()
        };
        assert_eq!(
            refused,
            Some(out_of_reach(no_bus(), &[&kept])),
            "a key is made beside the one that the store may hold: Vault::match_key"
        );
        assert!(
            written_files(&folder) == before,
            "a command that the store did not answer changed the vault, of a file: {of_a_file}"
        );
    }
}

/// A value in the store that no print is taken of, as it is too short, and one of another node say
/// nothing of the key of this node: with no store, an add of a vault without prints makes the key in
/// the encrypted file, and so does a check where the person says that the node has no store. Where a
/// guarded value of this node holds a check back, the short one is named beside it.
#[test]
fn a_value_whose_prints_this_node_does_not_take_from_the_store_holds_nothing_back() {
    let kit = kit("no-store-needed");
    let short = handle("acme/short");
    let brokered = Add {
        delivery: Some(Delivery::Brokered),
        ..adding(&short)
    };
    kit.vault
        .add(brokered, Secret::new(b"short".to_vec()))
        .unwrap();
    let values = kit.canary.values();
    let folder = kit.scratch.folder();
    let first = handle("acme/first");
    let here = away_from(&kit, no_bus());
    here.add(adding(&first), Secret::new(values[0].clone()))
        .unwrap();
    assert_eq!(found(&here, &text_of(&values[0])), [first]);

    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 1);
    for key in PlainFiles.list(&folder.files()).unwrap() {
        PlainFiles.remove(&key).unwrap();
    }
    assert_eq!(
        away_from(&kit, named_none()).check().err(),
        Some(out_of_reach(named_none(), &[&kept, &short])),
        "the values of this node"
    );
    let of_another_node = Vault::open(Opening {
        folder: folder.root().to_path_buf(),
        node: node(2),
        system: Err(named_none()),
        files: Arc::new(PlainFiles),
        clock: Arc::new(SimulatedClock::new(
            Timestamp::from_unix_millis(1_800_000_000_000).unwrap(),
        )),
        entropy: Arc::new(SeededEntropy::new(3)),
        keys: Arc::new(SeededKeys::new(11)),
    })
    .unwrap();
    assert!(of_another_node.check().is_ok(), "the value of another node");
}

/// A store over `kept` that runs `meanwhile` at its first read of a value, as a store that asks the
/// person does while the person decides.
struct SlowRead {
    kept: Arc<Kept>,
    meanwhile: Mutex<Option<Meanwhile>>,
}

impl Backend for SlowRead {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        let meanwhile = match entry.handle() {
            Some(_) => self.meanwhile.lock().unwrap().take(),
            None => None,
        };
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// A check reads the values outside the lock; where another command changed the prints in the
/// meantime, it writes nothing over them and says that the vault is busy.
#[test]
fn a_check_writes_nothing_where_another_command_changed_the_prints_meanwhile() {
    let scratch = Scratch::new("check-race");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let first = handle("acme/first");
    let later = handle("acme/later");
    let before = opened(
        &root,
        Box::new(Shared(Arc::clone(&kept))),
        Arc::new(PlainFiles),
        5,
    );
    let value = Secret::new(canary.values()[0].clone());
    before.add(adding(&first), value).unwrap();
    let meanwhile: Meanwhile = {
        let (root, kept, later) = (root.clone(), Arc::clone(&kept), later.clone());
        let value = canary.values()[1].clone();
        Box::new(move || {
            let other = opened(&root, Box::new(Shared(kept)), Arc::new(PlainFiles), 6);
            other.add(adding(&later), Secret::new(value)).unwrap();
        })
    };
    let store = SlowRead {
        kept: Arc::clone(&kept),
        meanwhile: Mutex::new(Some(meanwhile)),
    };
    let vault = opened(&root, Box::new(store), Arc::new(PlainFiles), 7);
    assert_eq!(
        vault.check().err(),
        Some(VaultError::Busy),
        "a check writes over prints that another command changed: Vault::check"
    );
    let text = [text_of(&canary.values()[0]), text_of(&canary.values()[1])].concat();
    assert_eq!(found(&vault, &text), [first, later]);
}

mod changes;
mod left;
mod race;
mod replaced;
mod unsynced;
