//! The daemon's side of the vault: the part that opens the vault of the home at the start of the
//! daemon ([`VaultPart`]), and the routes of `secrets` (CC-3), which [`SecretsServe`] answers.
//!
//! # The part
//!
//! At its start the part opens the vault of the home for the daemon, which reads the book and the
//! grants and no value ([`super::By::Book`]), and ends every grant of an earlier daemon, since no
//! session of that daemon is launched by this one. The daemon makes no vault: the person's first
//! `hive secrets add` makes it. In a home that holds none the part makes nothing, and each request
//! of the routes looks for the vault again, with no watch, until it stands; it is then opened and
//! kept while `vault.json` holds its id, which each request reads, and looked for again where the
//! vault is gone or made again with another id, as after a first add that was refused and took its
//! vault back ([`Opened::vault`]). No grant of an earlier daemon stands in a vault that did not
//! stand at the start. A look and an opening of the daemon make and write nothing
//! ([`super::standing`]): a folder whose id the first add has not yet written is no vault yet, and
//! no request meets the lock of that add. Until a vault stands the routes answer as over a book
//! that holds no record: the list is empty, a handle names nothing, and a use admits nothing. A
//! vault that does not open at the start, or whose grants do not end, is said through the
//! diagnostics of the daemon and kept as its error: the daemon starts, and every command of
//! `secrets` is refused with it, so that nothing is admitted from a vault that the daemon could not
//! read whole. One that is away at the start, behind a link that leads to nothing
//! ([`super::Place`]), is said as well, and each request looks for it again: its grants of an
//! earlier daemon end as it is opened, so none of them admits a use once the drive is back. That
//! ends a grant too that this daemon gave between the return and that request, so whoever gives one
//! opens the vault through this part first. One that stands and does not open at a request refuses
//! that request alone with why, and the next request looks again. The part holds the vault for the
//! node of the home until its
//! stop, and [`SecretsServe`] finds it by the node of the request. A daemon that holds no vault for
//! its node, as one whose part did not start for want of the ids of its home, answers as one whose
//! vault did not open: `500 internal` to a look and `422 command_refused` to a command. The build
//! serves the routes, so none of them answers `501 not_built`, and `GET /v1/installation` names
//! `secrets` truly.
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
//! Each route answers in the order of every route (the module doc of `routes.rs`): the handle of
//! its path, its query by the reader of the route, which takes no parameter, and its body, each
//! refused as the server of phase 1 refuses them, and only then the route itself. A route whose
//! path names a handle that names nothing answers `404 not_found` before any rule of the route is
//! asked: `GET`, `rotated`, `scope` and `use` where the book of the node holds no record of
//! it, and `remove` where the log holds no `secret.stored` of it on the node after its last
//! `secret.removed`, since `hive secrets remove` takes the record out of the book before it sends
//! the command. A use of such a handle writes `secret.denied` with the reason `unknown` where its
//! token names a live grant, since every use is an event and a session that asks for a handle
//! that does not exist is a probe worth noting, and writes nothing where it names none.
//!
//! No answer holds a value, and no error does: the vault's errors hold none, and a body that does
//! not read is refused without its text.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::door::{BODY_MOST, Reached, no_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::split;
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::Route;
use hive_api::contract::secrets::{
    RotatedBody, ScopeBody, SecretCatch, SecretCaught, SecretOne, SecretPage, SecretUse,
    SecretView, StoreBody, UseBody, path_handle,
};
use hive_api::server::{Asking, State, json, problem};
use hive_core::actor::Actor;
use hive_core::clock::{Clock, draw};
use hive_core::cost::Count;
use hive_core::event::secret::{DenyReason, Removed, Rotated, Scoped, Stored as StoredSecret};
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

use super::{By, Gone, NotOpened, said};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::parts::{Part, Serve, With};
use crate::daemon::served::{Command, Decided, Reply, Serving};
use crate::daemon::sources::SystemEntropy;

/// Why a request of `secrets` is refused where its path names a handle that names nothing.
const NO_HANDLE: &str = "The vault of this node holds no such handle.";

/// Why a request of `secrets` is refused where no vault part runs for the node of the daemon.
const NO_VAULT: &str = "This daemon opened no vault of its home, so it serves no route of secrets.";

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// The vaults that the parts of the daemons of this process hold, by their node: one, but in a
/// test that runs several daemons.
static OPEN: Mutex<Vec<(NodeId, Arc<Opened>)>> = Mutex::new(Vec::new());

/// The vault of a daemon, as its part opened it at the start or a request opened it once the
/// person's first add made it, and what the daemon follows of the log for the views of its handles.
pub struct Opened {
    /// The home whose vault a request opens once it stands, where it did not stand at the start;
    /// none where the vault was given.
    home: Option<PathBuf>,
    vault: Mutex<Kept>,
    seen: Mutex<Following>,
}

/// What a daemon keeps of its vault between its requests.
enum Kept {
    /// No vault stands, or the one that was kept no longer does.
    Not,
    /// The vault as it was opened, kept while `vault.json` holds its id.
    Open(Arc<Vault>),
    /// Why the vault of the start did not open.
    Refused(String),
    /// The vault was away at the start, as this was not there, so the grants of an earlier daemon have not ended.
    Away(Gone),
}

impl Opened {
    /// The vault of `home` for its daemon: opened now, its grants of an earlier daemon ended, where
    /// the home holds a vault, and by the first request after the person made it where the home
    /// holds none (the module doc, The part).
    pub fn of(home: &Path) -> Self {
        let kept = match Self::first(home) {
            Ok(None) => Kept::Not,
            Ok(Some(vault)) => Kept::Open(Arc::new(vault)),
            Err(NotOpened::Away(gone)) => Kept::Away(gone),
            Err(error) => Kept::Refused(error.to_string()),
        };
        Self {
            home: Some(home.to_owned()),
            vault: Mutex::new(kept),
            seen: Mutex::new(Following::default()),
        }
    }

    /// The vault of `home` as the daemon opens it first: with every grant of an earlier daemon ended.
    fn first(home: &Path) -> Result<Option<Vault>, NotOpened> {
        let Some(vault) = super::standing(home, By::Book)? else {
            return Ok(None);
        };
        vault.revoke_all().map_err(NotOpened::Vault)?;
        Ok(Some(vault))
    }

    /// The vault `vault`, or the words of why there is none.
    pub fn over(vault: Result<Vault, String>) -> Self {
        Self {
            home: None,
            vault: Mutex::new(match vault {
                Ok(vault) => Kept::Open(Arc::new(vault)),
                Err(why) => Kept::Refused(why),
            }),
            seen: Mutex::new(Following::default()),
        }
    }

    /// Why the vault of the start did not open, where it was opened and did not.
    fn refused_at_start(&self) -> Option<String> {
        match &*lock(&self.vault) {
            Kept::Refused(why) => Some(why.clone()),
            Kept::Away(gone) => Some(NotOpened::Away(*gone).to_string()),
            Kept::Not | Kept::Open(_) => None,
        }
    }

    /// The vault, or none while the home holds none. A vault that is kept is kept only while it
    /// still stands as it was opened: at each call `vault.json` is read, with no lock and no write,
    /// and where it is gone or holds another id, as after a first add that was refused and took
    /// its vault back, or one made again after it, the kept vault is dropped and the vault is
    /// looked for again. A vault that is not kept is looked for at each call until it stands, then
    /// opened and kept. Neither a look nor an opening makes or writes anything, so a folder whose
    /// id the person's first add has not yet written is no vault yet. A vault that stands and
    /// does not open at a call is not kept: the call has why, and the next looks again. Or why the
    /// vault of the start did not open, which is kept. One that was away at the start is looked for at
    /// each call too, and its grants of an earlier daemon end as it is opened.
    pub fn vault(&self) -> Result<Option<Arc<Vault>>, String> {
        let mut kept = lock(&self.vault);
        match &*kept {
            Kept::Refused(why) => return Err(why.clone()),
            Kept::Open(vault) => {
                if vault.stands().unwrap_or(false) {
                    return Ok(Some(Arc::clone(vault)));
                }
                *kept = Kept::Not;
            }
            Kept::Not | Kept::Away(_) => {}
        }
        let Some(home) = &self.home else {
            return Ok(None);
        };
        let found = if matches!(*kept, Kept::Away(_)) {
            Self::first(home)
        } else {
            super::standing(home, By::Book)
        };
        match found {
            Ok(None) => Ok(None),
            Ok(Some(vault)) => {
                let vault = Arc::new(vault);
                *kept = Kept::Open(Arc::clone(&vault));
                Ok(Some(vault))
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

/// The part of the daemon that opens the vault of its home.
#[derive(Default)]
pub struct VaultPart {
    node: Option<NodeId>,
}

impl VaultPart {
    /// Opens the vault of `home` and holds it for its node, and says through `diagnostics` where it does not open.
    pub(super) fn opens(&mut self, home: &Path, diagnostics: &Diagnostics) {
        let node = match super::node(home) {
            Ok(node) => node,
            Err(error) => {
                diagnostics.say(format!("The vault serves no route of secrets: {error}."));
                return;
            }
        };
        let opened = Opened::of(home);
        if let Some(why) = opened.refused_at_start() {
            diagnostics.say(format!(
                "The vault of the home did not open, and every command of secrets is refused: {why}."
            ));
        }
        let mut open = lock(&OPEN);
        open.retain(|(held, _)| *held != node);
        open.push((node, Arc::new(opened)));
        self.node = Some(node);
    }
}

impl Part for VaultPart {
    fn name(&self) -> &'static str {
        "vault"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        self.opens(with.home, with.diagnostics);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(node) = self.node.take() {
            lock(&OPEN).retain(|(held, _)| *held != node);
        }
    }
}

/// The routes of `secrets`, over the vault that the part of the daemon holds for its node.
#[derive(Default)]
pub struct SecretsServe;

impl SecretsServe {
    /// The vault of the daemon of `node`.
    fn opened(node: NodeId) -> Option<Arc<Opened>> {
        lock(&OPEN)
            .iter()
            .find(|(held, _)| *held == node)
            .map(|(_, opened)| Arc::clone(opened))
    }
}

/// A vault held for a node as the part holds it from its start to its stop, for a test of a hub
/// whose daemon starts no part: [`SecretsServe`] finds it by the node, until the hold drops.
#[cfg(test)]
pub(crate) struct Held(NodeId);

#[cfg(test)]
impl Held {
    /// Holds `opened` as the vault of the daemon of `node`.
    pub(crate) fn hold(node: NodeId, opened: Arc<Opened>) -> Self {
        let mut open = lock(&OPEN);
        open.retain(|(held, _)| *held != node);
        open.push((node, opened));
        Self(node)
    }
}

#[cfg(test)]
impl Drop for Held {
    fn drop(&mut self) {
        lock(&OPEN).retain(|(held, _)| *held != self.0);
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
        // Steps 2 to 4 of the order of a route (the module doc of `routes.rs`): the handle of the
        // path, the query, the body and what it holds. The route itself comes after them, and the
        // vault with it.
        if let Err(refusal) = before_the_route(route, &params, asking.query, body) {
            return Reply::Whole(problem(&refusal, &[]));
        }
        let asked = match Asked::of(route.id, &params, body) {
            Ok(asked) => asked,
            Err(answer) => return answer,
        };
        let state = serving.state;
        // A vault that did not open, and no vault at all, refuse a look as an error of the daemon
        // and a command as one that nothing can be admitted from.
        let not_open = |why: String| {
            if route.method == hive_api::contract::routes::Method::Get {
                whole(ErrorCode::Internal, why)
            } else {
                refused(why)
            }
        };
        let Some(opened) = Self::opened(state.installation.node) else {
            return not_open(NO_VAULT.to_owned());
        };
        match opened.vault() {
            Ok(vault) => asked.answered(&opened, vault.as_deref(), state, serving.actor),
            Err(why) => not_open(format!("The vault of the home did not open: {why}.")),
        }
    }
}

/// A request of `secrets` whose path, query and body read: steps 2 to 4 of the order of a route.
enum Asked {
    List,
    One(Handle),
    Store(StoreBody),
    Rotated(Handle, RotatedBody),
    Scope(Handle, ScopeBody),
    Remove(Handle),
    Use(Handle, UseBody),
}

impl Asked {
    /// The request of the route `id` with the values `params` of its path and the body `body`, or
    /// the answer that refuses it.
    fn of(id: &str, params: &[(&'static str, &str)], body: &[u8]) -> Result<Self, Reply> {
        let handle = || {
            path_handle(params, "handle").map_err(|bad| Reply::Whole(problem(&bad.problem(), &[])))
        };
        fn of<T: serde::de::DeserializeOwned>(body: &[u8], takes: &str) -> Result<T, Reply> {
            read::<T>(body).ok_or_else(|| bad_body(takes))
        }
        Ok(match id {
            "secrets.list" => Self::List,
            "secrets.get" => Self::One(handle()?),
            "secrets.store" => Self::Store(of(
                body,
                "a handle, its backend, delivery, scope and guard",
            )?),
            "secrets.rotated" => Self::Rotated(handle()?, of(body, "the guard of the new value")?),
            "secrets.scope" => Self::Scope(handle()?, of(body, "the scope")?),
            "secrets.remove" => Self::Remove(handle()?),
            "secrets.use" => Self::Use(handle()?, of(body, "the token of a grant")?),
            _ => {
                return Err(whole(
                    ErrorCode::NotFound,
                    "No route of secrets is at this path.",
                ));
            }
        })
    }

    /// The answer of the route over `vault`, or over a book that holds no record where the home
    /// holds no vault yet.
    fn answered(
        self,
        opened: &Opened,
        vault: Option<&Vault>,
        state: &State<'_>,
        actor: Option<&Actor>,
    ) -> Reply {
        let Some(vault) = vault else {
            return match self {
                Self::List => list(opened, &[], state),
                Self::Store(_) => refused(
                    "The home holds no vault, so no record fits the command: hive secrets add \
                     makes the vault before it sends it.",
                ),
                Self::Remove(handle) => removed(opened, state, actor, handle),
                Self::One(_) | Self::Rotated(..) | Self::Scope(..) | Self::Use(..) => {
                    whole(ErrorCode::NotFound, NO_HANDLE)
                }
            };
        };
        match self {
            Self::List => match vault.records() {
                Ok(records) => list(opened, &records, state),
                Err(error) => whole(ErrorCode::Internal, said(&error)),
            },
            Self::One(handle) => one(opened, vault, state, &handle),
            Self::Store(body) => {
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
                            actor,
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
            Self::Rotated(handle, body) => {
                if let Err(answer) = named(vault, state, &handle) {
                    return answer;
                }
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
                            actor,
                            Data::from(Rotated {
                                handle: handle.clone(),
                                guard: body.guard,
                            }),
                        )
                    },
                )
            }
            Self::Scope(handle, body) => {
                if let Err(answer) = named(vault, state, &handle) {
                    return answer;
                }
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
                            actor,
                            Data::from(Scoped {
                                handle: handle.clone(),
                                scope: body.scope,
                            }),
                        )
                    },
                )
            }
            Self::Remove(handle) => match vault.record(&handle) {
                Err(error) => refused(said(&error)),
                Ok(Some(_)) => refused(format!(
                    "The vault of this node still holds {}: hive secrets remove takes it out of \
                     the book before it sends the command.",
                    handle.as_str()
                )),
                Ok(None) => removed(opened, state, actor, handle),
            },
            Self::Use(handle, body) => use_of(
                vault,
                state.installation.node,
                &handle,
                GrantToken::from_text(body.grant),
            ),
        }
    }
}

/// The removal of `handle`, which the book of the node no longer holds: recorded where the log
/// holds it as stored, and `404` where it does not, as a handle that names nothing.
fn removed(opened: &Opened, state: &State<'_>, actor: Option<&Actor>, handle: Handle) -> Reply {
    match opened.follow(state.reader) {
        Err(error) => whole(ErrorCode::Internal, error.to_string()),
        Ok(seen) if !seen.held(state.installation.node, &handle) => {
            whole(ErrorCode::NotFound, NO_HANDLE)
        }
        Ok(_) => recorded(state, actor, Data::from(Removed { handle })),
    }
}

/// Steps 2 to 4 of the order of a route (the module doc of `routes.rs`), as the server of phase 1
/// takes them: the handle of the path, `400 bad_parameter` where it does not read; the query by
/// the reader of the route, `400 bad_parameter`; the body, `413 body_too_large` past
/// [`BODY_MOST`] bytes, and `400 bad_body` on a route that takes none. A body that the route
/// takes is read by the route, which refuses it without its text.
fn before_the_route(
    route: &Route,
    params: &[(&'static str, &str)],
    query: &str,
    body: &[u8],
) -> Result<(), Problem> {
    if route.path.contains("{handle}") {
        path_handle(params, "handle").map_err(|bad| bad.problem())?;
    }
    let pairs = split(query).map_err(|bad| bad.problem())?;
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    (route.query.read)(&pairs).map_err(|bad| bad.problem())?;
    if route.request.is_none() {
        no_body(body)
    } else if body.len() > BODY_MOST {
        Err(Problem::new(
            ErrorCode::BodyTooLarge,
            format!("A body is at most {BODY_MOST} bytes."),
        ))
    } else {
        Ok(())
    }
}

/// The record of `handle` on the node of the daemon, where the path of a command names it, or
/// `404 not_found` where the book holds none: a handle that names nothing.
fn named(vault: &Vault, state: &State<'_>, handle: &Handle) -> Result<Record, Reply> {
    match vault.record(handle) {
        Ok(Some(record)) if record.node == state.installation.node => Ok(record),
        Ok(_) => Err(whole(ErrorCode::NotFound, NO_HANDLE)),
        Err(error) => Err(refused(said(&error))),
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
        Ok(event) => written(vec![event], true, denied()),
        Err(why) => refused(format!("The command was not recorded: {why}.")),
    }
}

/// The refusal of a use that the vault denied, `422 command_refused`, once the log holds its
/// `secret.denied`.
fn denied() -> Problem {
    Problem::new(
        ErrorCode::CommandRefused,
        "The vault refused the use, and the log holds its secret.denied.",
    )
}

/// The command whose job writes `events` and records the command by the first of them where
/// `taken`, or refuses it with `refusal` once they are written.
fn written(events: Vec<Event>, taken: bool, refusal: Problem) -> Reply {
    let first = events.first().map(|event| event.id);
    let texts: Vec<String> = events
        .iter()
        .map(|event| serde_json::to_string(event).expect("an event is written as JSON"))
        .collect();
    let refusal = problem(&refusal, &[]);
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
/// `secret.denied`. A handle that the book of `node` does not hold names nothing, `404 not_found`:
/// once the log holds the `secret.denied` (`unknown`) of a live grant, and at once where the token
/// names a revoked grant or none. The book is read once, by the admit, for a token of a grant.
fn use_of(vault: &Vault, node: NodeId, handle: &Handle, token: GrantToken) -> Reply {
    match vault.admit(&token, handle) {
        Ok(delivered) => {
            let events = delivered.events().to_vec();
            // The one read of the book is the admit's: a use that it denies as `unknown`, and one
            // that it gives no event, as a revoked grant that asks for a handle that the vault
            // does not hold, name nothing.
            let unknown = events.is_empty()
                || events.iter().any(|event| {
                    matches!(&event.data, Data::SecretDenied(denied)
                        if matches!(denied.reason, DenyReason::Unknown {}))
                });
            let refusal = if unknown {
                Problem::new(ErrorCode::NotFound, NO_HANDLE)
            } else {
                denied()
            };
            let admitted = match delivered.after(|_| Ok::<(), Infallible>(())) {
                Ok(admitted) => admitted.is_some(),
                Err(never) => match never {},
            };
            written(events, admitted, refusal)
        }
        // A token of no grant writes nothing, so the read of the book that tells a handle that
        // names nothing from one that the token may not use records nothing either.
        Err(VaultError::Grant) => match vault.record(handle) {
            Ok(Some(record)) if record.node == node => {
                refused("The token names no grant of the vault of this daemon.")
            }
            Ok(_) => whole(ErrorCode::NotFound, NO_HANDLE),
            Err(error) => refused(said(&error)),
        },
        Err(error) => refused(said(&error)),
    }
}

/// The list of the handles of the node.
fn list(opened: &Opened, records: &[Record], state: &State<'_>) -> Reply {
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
        Ok(_) => return whole(ErrorCode::NotFound, NO_HANDLE),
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
/// handle, and the handles that the log holds as stored on each node and not removed since.
#[derive(Clone, Default)]
pub struct Seen {
    uses: BTreeMap<Handle, SecretUse>,
    caught: BTreeMap<Handle, (u64, Option<SecretCatch>)>,
    held: std::collections::BTreeSet<(NodeId, Handle)>,
}

impl Seen {
    /// Whether the log holds `handle` as stored on `node` after its last removal there.
    fn held(&self, node: NodeId, handle: &Handle) -> bool {
        self.held.contains(&(node, handle.clone()))
    }
}

impl Projection for Seen {
    fn name(&self) -> &'static str {
        "vault-seen"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&[
            "secret.stored",
            "secret.removed",
            "secret.used",
            "secret.caught",
        ])
    }

    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        match &event.data {
            Data::SecretStored(stored) => {
                self.held.insert((event.node, stored.handle.clone()));
            }
            Data::SecretRemoved(removed) => {
                self.held.remove(&(event.node, removed.handle.clone()));
            }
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
