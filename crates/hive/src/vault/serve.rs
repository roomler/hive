//! The daemon's side of the vault: the part that opens the vault of the home at the start of the
//! daemon ([`VaultPart`]), and the routes of `secrets` (CC-3), which [`SecretsServe`] answers.
//!
//! # The part
//!
//! At its start the part opens the vault of the home for the daemon, which reads the book and the
//! grants and no value ([`super::By::Book`]), and ends every grant of an earlier daemon, since no
//! session of that daemon is launched by this one. A vault that does not open, or whose grants do
//! not end, is said through the diagnostics of the daemon and kept as its error: the daemon starts,
//! and every command of `secrets` is refused with it, so that nothing is admitted from a vault that
//! the daemon could not read whole. The part holds the vault for the node of the home until its
//! stop, and [`SecretsServe`] finds it by the node of the request.
//!
//! # The routes
//!
//! - `GET /v1/secrets` and `GET /v1/secrets/{handle}` give the records of the book of the node,
//!   with the last use and the catches of each from the log, and never a value.
//! - `POST /v1/secrets`, `.../rotated`, `.../scope` and `.../remove` record a change that
//!   `hive secrets` made in the book before it sent the command. Each is checked against the book
//!   first: the book holds the record that the body names, with the same backend, delivery, scope
//!   and guard, the record of a rotation is marked as rotated, and a removed handle is no longer in
//!   the book. A command that does not fit the book is refused, `422 command_refused`, and the
//!   command line takes its change back. One that fits writes its event, with the actor of the
//!   credential, and is answered `202` once the event is kept.
//! - `POST /v1/secrets/{handle}/use` admits one use of the helper: the vault finds the grant by
//!   the tag of its token and decides the use ([`hive_vault::vault::Vault::admit`]). An admitted
//!   use writes `secret.used` and is answered `202` once it is kept, and the helper reads the value
//!   only then; a refused one writes `secret.denied` and is answered `422 command_refused`. A token
//!   of no grant is refused with no event, as no use can be named. No answer, event or log holds the
//!   token.
//!
//! No answer holds a value, and no error does: the vault's errors hold none, and a body that does
//! not read is refused without its text.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::door::Reached;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::resource::Resource;
use hive_api::contract::secrets::{
    RotatedBody, ScopeBody, SecretCatch, SecretCaught, SecretOne, SecretPage, SecretUse,
    SecretView, StoreBody, UseBody, path_handle,
};
use hive_api::server::{Asking, State, json, problem};
use hive_core::actor::Actor;
use hive_core::clock::{Clock, draw};
use hive_core::cost::Count;
use hive_core::event::secret::{Removed, Rotated, Scoped, Stored as StoredSecret};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::handle::{Handle, SecretRef};
use hive_core::id::NodeId;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Appended, Position, Projection, Reader, Reads, StoreError, Stored, catch_up,
};
use hive_vault::deliver::GrantToken;
use hive_vault::handles::Record;
use hive_vault::vault::{Vault, VaultError};

use super::{By, NotOpened, said};
use crate::daemon::parts::{Part, Serve, With};
use crate::daemon::served::{Command, Decided, Reply, Serving};
use crate::daemon::sources::SystemEntropy;

/// What a request of `secrets` is refused with where no vault part runs for the node of the
/// daemon.
const NO_VAULT: &str = "This daemon opened no vault of its home, so it serves no route of secrets.";

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// The vaults that the parts of the daemons of this process hold, by their node: one, but in a
/// test that runs several daemons.
static OPEN: Mutex<Vec<(NodeId, Arc<Opened>)>> = Mutex::new(Vec::new());

/// The vault of a daemon, as its part opened it, and what the daemon follows of the log for the
/// views of its handles.
pub struct Opened {
    vault: Result<Vault, String>,
    seen: Mutex<Following>,
}

impl Opened {
    /// The vault of `home` for its daemon, its grants of an earlier daemon ended, or the words of
    /// why it is not.
    pub fn of(home: &std::path::Path) -> Self {
        let vault = super::open(home, By::Book)
            .and_then(|vault| vault.revoke_all().map(|()| vault).map_err(NotOpened::Vault))
            .map_err(|error| error.to_string());
        Self::over(vault)
    }

    /// The vault `vault`, or the words of why there is none.
    pub fn over(vault: Result<Vault, String>) -> Self {
        Self {
            vault,
            seen: Mutex::new(Following::default()),
        }
    }

    /// The vault, or why there is none.
    pub fn vault(&self) -> Result<&Vault, &str> {
        self.vault.as_ref().map_err(String::as_str)
    }
}

/// The part of the daemon that opens the vault of its home.
#[derive(Default)]
pub struct VaultPart {
    node: Option<NodeId>,
}

impl Part for VaultPart {
    fn name(&self) -> &'static str {
        "vault"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        let node = match super::node(with.home) {
            Ok(node) => node,
            Err(error) => {
                with.diagnostics
                    .say(format!("The vault serves no route of secrets: {error}."));
                return Ok(());
            }
        };
        let opened = Opened::of(with.home);
        if let Err(why) = &opened.vault {
            with.diagnostics.say(format!(
                "The vault of the home did not open, and every command of secrets is refused: {why}."
            ));
        }
        let mut open = lock(&OPEN);
        open.retain(|(held, _)| *held != node);
        open.push((node, Arc::new(opened)));
        self.node = Some(node);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(node) = self.node.take() {
            lock(&OPEN).retain(|(held, _)| *held != node);
        }
    }
}

/// The routes of `secrets`.
#[derive(Default)]
pub struct SecretsServe {
    given: Option<Arc<Opened>>,
}

impl SecretsServe {
    /// The routes of `secrets` over `opened`, in place of the vault that the part of the daemon
    /// holds: for a test.
    pub fn over(opened: Arc<Opened>) -> Self {
        Self {
            given: Some(opened),
        }
    }

    /// The vault of the daemon of `node`.
    fn opened(&self, node: NodeId) -> Option<Arc<Opened>> {
        match &self.given {
            Some(opened) => Some(Arc::clone(opened)),
            None => lock(&OPEN)
                .iter()
                .find(|(held, _)| *held == node)
                .map(|(_, opened)| Arc::clone(opened)),
        }
    }
}

impl Serve for SecretsServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Secrets]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let body = asking.body;
        let (route, params) = match asking.passed.reach() {
            Reached::Credential { route, params, .. } | Reached::Code { route, params } => {
                (route, params)
            }
            Reached::Refused {
                problem: refused,
                allow,
            } => {
                return Reply::Whole(problem(&refused, &allow));
            }
        };
        let state = serving.state;
        let Some(opened) = self.opened(state.installation.node) else {
            return whole(ErrorCode::NotBuilt, NO_VAULT);
        };
        let vault = match opened.vault() {
            Ok(vault) => vault,
            Err(why) if route.method == hive_api::contract::routes::Method::Get => {
                return whole(
                    ErrorCode::Internal,
                    format!("The vault of the home did not open: {why}."),
                );
            }
            Err(why) => {
                return refused(format!("The vault of the home did not open: {why}."));
            }
        };
        let handle = || path_handle(&params, "handle");
        match route.id {
            "secrets.list" => list(&opened, vault, state),
            "secrets.get" => match handle() {
                Ok(handle) => one(&opened, vault, state, &handle),
                Err(bad) => Reply::Whole(problem(&bad.problem(), &[])),
            },
            "secrets.store" => {
                let Some(body) = read::<StoreBody>(body) else {
                    return bad_body("a handle, its backend, delivery, scope and guard");
                };
                let handle = body.handle.clone();
                let fits = |record: &Record| {
                    record.backend == body.backend
                        && record.delivery == body.delivery
                        && record.scope == body.scope
                        && record.guard == body.guard
                };
                checked(vault, state, &handle, fits, "as the body names it").map_or_else(
                    |answer| answer,
                    |()| {
                        recorded(
                            state,
                            serving.actor,
                            Data::from(StoredSecret {
                                handle: body.handle,
                                backend: body.backend,
                                delivery: body.delivery,
                                scope: body.scope,
                                guard: body.guard,
                            }),
                        )
                    },
                )
            }
            "secrets.rotated" => {
                let handle = match handle() {
                    Ok(handle) => handle,
                    Err(bad) => return Reply::Whole(problem(&bad.problem(), &[])),
                };
                let Some(body) = read::<RotatedBody>(body) else {
                    return bad_body("the guard of the new value");
                };
                let fits = |record: &Record| record.rotated.is_some() && record.guard == body.guard;
                checked(
                    vault,
                    state,
                    &handle,
                    fits,
                    "rotated, with the guard that the body names",
                )
                .map_or_else(
                    |answer| answer,
                    |()| {
                        recorded(
                            state,
                            serving.actor,
                            Data::from(Rotated {
                                handle: handle.clone(),
                                guard: body.guard,
                            }),
                        )
                    },
                )
            }
            "secrets.scope" => {
                let handle = match handle() {
                    Ok(handle) => handle,
                    Err(bad) => return Reply::Whole(problem(&bad.problem(), &[])),
                };
                let Some(body) = read::<ScopeBody>(body) else {
                    return bad_body("the scope");
                };
                let fits = |record: &Record| record.scope == body.scope;
                checked(
                    vault,
                    state,
                    &handle,
                    fits,
                    "with the scope that the body names",
                )
                .map_or_else(
                    |answer| answer,
                    |()| {
                        recorded(
                            state,
                            serving.actor,
                            Data::from(Scoped {
                                handle: handle.clone(),
                                scope: body.scope,
                            }),
                        )
                    },
                )
            }
            "secrets.remove" => {
                let handle = match handle() {
                    Ok(handle) => handle,
                    Err(bad) => return Reply::Whole(problem(&bad.problem(), &[])),
                };
                if !body.is_empty() {
                    return whole(ErrorCode::BadBody, "The route takes no body.");
                }
                match vault.record(&handle) {
                    Err(error) => refused(said(&error)),
                    Ok(Some(_)) => refused(format!(
                        "The vault of this node still holds {}: hive secrets remove takes it out \
                         of the book before it sends the command.",
                        handle.as_str()
                    )),
                    Ok(None) => recorded(state, serving.actor, Data::from(Removed { handle })),
                }
            }
            "secrets.use" => {
                let handle = match handle() {
                    Ok(handle) => handle,
                    Err(bad) => return Reply::Whole(problem(&bad.problem(), &[])),
                };
                let Some(body) = read::<UseBody>(body) else {
                    return bad_body("the token of a grant");
                };
                use_of(vault, &handle, GrantToken::from_text(body.grant))
            }
            _ => whole(ErrorCode::NotFound, "No route of secrets is at this path."),
        }
    }
}

/// The body of a request as `T`, or `None` where it does not read. The body is never repeated.
fn read<T: serde::de::DeserializeOwned>(body: &[u8]) -> Option<T> {
    serde_json::from_slice(body).ok()
}

/// The refusal of a body that does not read, which names what the route takes and never repeats
/// the body.
fn bad_body(takes: &str) -> Reply {
    whole(
        ErrorCode::BadBody,
        format!("The body does not read: the route takes {takes}, as JSON."),
    )
}

/// An answer whole of the problem `code` with `message`.
fn whole(code: ErrorCode, message: impl Into<String>) -> Reply {
    Reply::Whole(problem(&Problem::new(code, message), &[]))
}

/// A command refused before any write, `422 command_refused`, with the rule in `message`.
fn refused(message: impl Into<String>) -> Reply {
    whole(ErrorCode::CommandRefused, message)
}

/// Whether the book holds a record of `handle` on the node of the daemon that `fits`, or the
/// refusal that says what it misses.
fn checked(
    vault: &Vault,
    state: &State<'_>,
    handle: &Handle,
    fits: impl Fn(&Record) -> bool,
    how: &str,
) -> Result<(), Reply> {
    match vault.record(handle) {
        Err(error) => Err(refused(said(&error))),
        Ok(Some(record)) if record.node == state.installation.node && fits(&record) => Ok(()),
        Ok(_) => Err(refused(format!(
            "The vault of this node holds no record of {} {how}: hive secrets writes the record \
             before it sends the command.",
            handle.as_str()
        ))),
    }
}

/// The clock of one answer: the time of the request.
struct At(Timestamp);

impl Clock for At {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// The command that writes the event of `data` on the node of the daemon, with the actor of the
/// credential, and is answered `202` once it is kept.
fn recorded(state: &State<'_>, actor: Option<&Actor>, data: Data) -> Reply {
    let Some(actor) = actor else {
        return refused("A command of secrets names who asked, and this request names nobody.");
    };
    let event = draw(&At(state.at), &SystemEntropy)
        .map_err(|_| "the system gave no randomness".to_owned())
        .and_then(|drawn| {
            Event::new(EventFields {
                id: drawn.id(EventId::new),
                at: state.at,
                node: state.installation.node,
                source: Source::Hive,
                run: None,
                agent: None,
                session: None,
                turn: None,
                actor: Some(actor.clone()),
                data,
            })
            .map_err(|error| format!("the event breaks a rule of its kind: {error:?}"))
        });
    match event {
        Ok(event) => written(vec![event], true),
        Err(why) => refused(format!("The command was not recorded: {why}.")),
    }
}

/// The command whose job writes `events` and records the command by the first of them where
/// `taken`, or refuses it, `422 command_refused`, once they are written.
fn written(events: Vec<Event>, taken: bool) -> Reply {
    let first = events.first().map(|event| event.id);
    let texts: Vec<String> = events
        .iter()
        .map(|event| serde_json::to_string(event).expect("an event is written as JSON"))
        .collect();
    let refusal = problem(
        &Problem::new(
            ErrorCode::CommandRefused,
            "The vault refused the use, and the log holds its secret.denied.",
        ),
        &[],
    );
    let conflict = problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[]);
    Reply::Command(Command::new(
        move |writing| {
            let appended = if texts.is_empty() {
                Vec::new()
            } else {
                writing.writer().append(texts)?
            };
            match (taken, first, appended.first()) {
                (true, Some(event), Some(Appended::New(at))) => {
                    Ok(Decided::Recorded { event, at: *at })
                }
                (false, _, _) => Ok(Decided::Refused(refusal)),
                (true, _, other) => Err(StoreError::new(format!(
                    "the event of a command of secrets was not new: {other:?}"
                ))),
            }
        },
        conflict,
    ))
}

/// The daemon's side of a use of the helper: the use admitted with `secret.used`, or refused with
/// `secret.denied`.
fn use_of(vault: &Vault, handle: &Handle, token: GrantToken) -> Reply {
    match vault.admit(&token, handle) {
        Ok(delivered) => {
            let events = delivered.events().to_vec();
            let admitted = match delivered.after(|_| Ok::<(), Infallible>(())) {
                Ok(admitted) => admitted.is_some(),
                Err(never) => match never {},
            };
            written(events, admitted)
        }
        Err(VaultError::Grant) => refused("The token names no grant of the vault of this daemon."),
        Err(error) => refused(said(&error)),
    }
}

/// The list of the handles of the node.
fn list(opened: &Opened, vault: &Vault, state: &State<'_>) -> Reply {
    let records = match vault.records() {
        Ok(records) => records,
        Err(error) => return whole(ErrorCode::Internal, said(&error)),
    };
    let seen = match opened.follow(state.reader) {
        Ok(seen) => seen,
        Err(error) => return whole(ErrorCode::Internal, error.to_string()),
    };
    let items = records
        .iter()
        .filter(|record| record.node == state.installation.node)
        .map(|record| view(record, &seen))
        .collect();
    let page = SecretPage {
        cursor: state.cursor.clone(),
        at: state.at,
        narrowed: None,
        items,
        next: None,
    };
    Reply::Whole(json(200, &page))
}

/// One handle of the node.
fn one(opened: &Opened, vault: &Vault, state: &State<'_>, handle: &Handle) -> Reply {
    let record = match vault.record(handle) {
        Ok(Some(record)) if record.node == state.installation.node => record,
        Ok(_) => {
            return whole(
                ErrorCode::NotFound,
                "The vault of this node holds no such handle.",
            );
        }
        Err(error) => return whole(ErrorCode::Internal, said(&error)),
    };
    let seen = match opened.follow(state.reader) {
        Ok(seen) => seen,
        Err(error) => return whole(ErrorCode::Internal, error.to_string()),
    };
    let one = SecretOne {
        cursor: state.cursor.clone(),
        at: state.at,
        item: view(&record, &seen),
    };
    Reply::Whole(json(200, &one))
}

/// The view of a record, with what the log says of its uses and catches.
fn view(record: &Record, seen: &Seen) -> SecretView {
    let (times, last) = seen
        .caught
        .get(&record.handle)
        .cloned()
        .unwrap_or((0, None));
    SecretView {
        handle: record.handle.clone(),
        backend: record.backend,
        node: record.node,
        delivery: record.delivery,
        scope: record.scope.clone(),
        guard: record.guard,
        seen: record.seen,
        stored: record.stored,
        rotated: record.rotated,
        last_use: seen.uses.get(&record.handle).cloned(),
        caught: SecretCaught {
            times: Count::new(times).unwrap_or_default(),
            last,
        },
    }
}

/// What the daemon follows of the log for the views: the last use and the catches of each
/// handle.
#[derive(Clone, Default)]
pub struct Seen {
    uses: BTreeMap<Handle, SecretUse>,
    caught: BTreeMap<Handle, (u64, Option<SecretCatch>)>,
}

impl Projection for Seen {
    fn name(&self) -> &'static str {
        "vault-seen"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["secret.used", "secret.caught"])
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        match &event.data {
            Data::SecretUsed(used) => {
                self.uses.insert(
                    used.handle.clone(),
                    SecretUse {
                        at: event.at,
                        node: event.node,
                        agent: event.agent,
                        run: event.run,
                        delivery: used.delivery,
                    },
                );
            }
            Data::SecretCaught(caught) => {
                if let SecretRef::Handle { handle } = &caught.secret {
                    let (times, last) = self.caught.entry(handle.clone()).or_default();
                    *times = times.saturating_add(1);
                    *last = Some(SecretCatch {
                        at: event.at,
                        door: caught.door.clone(),
                    });
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The views as far as the log was followed.
#[derive(Default)]
struct Following {
    seen: Seen,
    at: Option<Position>,
}

impl Opened {
    /// The views of the uses and catches, caught up with `reader`. Where the store fails, they
    /// start again from the beginning of the log at the next request.
    fn follow(&self, reader: &dyn Reader) -> Result<Seen, StoreError> {
        let mut following = lock(&self.seen);
        let Following { seen, at } = &mut *following;
        match catch_up(seen, reader, at.as_ref()) {
            Ok(reached) => {
                *at = reached;
                Ok(seen.clone())
            }
            Err(error) => {
                *following = Following::default();
                Err(error)
            }
        }
    }
}

/// The lock of `mutex`, also where a thread that held it panicked: what it guards stays whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
