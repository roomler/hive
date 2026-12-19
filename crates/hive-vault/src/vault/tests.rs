//! The tests of the vault: delivery by each of its three ways, and its refusals. The values are
//! the invented values of the kit's canary, the store of the system is one in memory that the test
//! shares, the folder is one of the test's own, and the clock is simulated.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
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
use crate::backends::{Backend, BackendError, BackendKind, MOST, Secret};
use crate::deliver::{Ask, GrantToken, VariableName};
use crate::folder::scratch::Scratch;
use crate::folder::{Files, Folder, PlainFiles, SeededKeys};
use crate::handles::{Book, EntryName};
use crate::scope::{Line, Step, Tree, UseOf};

/// The seed of the canary values of every test here, so that a child process draws them again.
const SEED: u64 = 29;

/// A store in memory, shared with the test so that it can change a value behind the vault, which
/// counts its reads.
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
        self.0.reads.fetch_add(1, Ordering::SeqCst);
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
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    Vault::open(Opening {
        folder: root.to_path_buf(),
        node: node(1),
        system: Ok(system),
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
    assert_eq!(what(&events[0]), (other, Err(DenyReason::Unknown {})));
    assert_eq!(events[0].session, coder.tree.session);

    kit.vault.revoke(&id).unwrap();
    let (events, admitted) = written(kit.vault.admit(&token, &helped).unwrap());
    assert!(admitted.is_none());
    assert_eq!(
        what(&events[0]),
        (helped.clone(), Err(DenyReason::Unknown {}))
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
    /// A store over `kept` that runs `meanwhile` at its first write.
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
        let meanwhile = self.meanwhile.lock().unwrap().take();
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

/// The names of the entries that `kept` holds, and the value of each.
fn entries(kept: &Kept) -> BTreeMap<String, Vec<u8>> {
    let entries = kept.entries.lock().unwrap();
    entries
        .iter()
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
/// that the vault is busy; where the store does not remove it, the add says which entry is left.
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
            assert_eq!(*error, VaultError::Busy);
            assert_eq!(left.keys().collect::<Vec<_>>(), [&entry]);
            assert_eq!(
                removal,
                BackendError::Failed("the store refused".to_owned())
            );
        }
        drop(held);
    }
}

/// A folder of the vault, or its folder of grants, that the group or others may change is
/// refused at the opening, and one that another user owns is refused by the rule.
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

mod changes;
