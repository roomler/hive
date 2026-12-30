//! What `hive secrets` does with its words: the list and the check over the vault of the home, the
//! helper, and each change of the vault with the command that records it.
//!
//! # A change
//!
//! `add`, `rotated`, `scope` and `remove` go in this order, and each step that fails ends the
//! command before the next:
//!
//! 1. The words are read, and wrong words are refused with the usage before anything else is
//!    asked (code 2).
//! 2. The daemon of the home is asked for the handles of the vault, `GET /v1/secrets`: a home whose
//!    daemon does not answer (code 3), and a daemon that answers that it starts or does not serve
//!    `secrets`, or whose `api.json` is not the user's own (code 1), end the command before a value
//!    is asked for, so that the person never types a value that nothing records. A daemon that
//!    starts is waited for here ([`look::started`]), and no later step waits but for the connection
//!    to one whose port takes none yet.
//! 3. The vault is opened, and the value is read: typed at the prompt, which does not echo it,
//!    where the standard input is a terminal whose echo the prompt turns off, and from the
//!    standard input where it is no terminal. A terminal whose echo the prompt cannot turn off, as
//!    the mintty of Git Bash on Windows, gives no value, and the command ends with 1 (`prompt.rs`,
//!    Where it prompts).
//! 4. The vault makes the change: the value into its store, and the record into the book
//!    (`hive_vault::vault`).
//! 5. The command goes to the daemon (CC-3). Where the daemon took it, `202`, the change is
//!    finished ([`Vault::finish`]): the entry that the book no longer names is removed, and every
//!    print stays, as a session that started before the change may hold the old value (decision
//!    T148). Where the store does not remove that entry, the command names it and ends with 1,
//!    but where the person says that the node has no store: nothing removes it there, so the
//!    command says that and ends with 0, and the way out of a store that is gone ends well at
//!    each step. A `202` whose body does not read as the event is the daemon's word that it took the
//!    command all the same: the change is finished, and the command says that the answer did not
//!    read and ends with 1. Where the daemon did not take it, a refusal (`422`), a conflict
//!    (`409`), any other answer, or no answer, the change is taken back ([`Vault::undo`]), so
//!    that the book keeps no change that the log does not hold, and the command ends with 1.
//!    A removal that the daemon answers `404` stands, as its log does not hold the handle as
//!    stored: it never did, or the daemon recorded the removal, was started again before it
//!    answered, and knew the command no more as it was sent the second time ([`Unsure`]).
//!    Where another command changed the handle meanwhile, the undo leaves what that command made,
//!    and the command says so, and which entry of a value left its store or stays. Where the undo
//!    did not run, as another command held the vault or the book did not read or write, the
//!    change stands with no event in the log (or maybe none, where the daemon did not answer),
//!    and the command says so and names the entry of the value that a rotation or a removal
//!    switched away from, which no record names.
//!
//! Nothing that the command says holds a value: it says handles, stores, deliveries and the
//! words of the daemon's problems, which hold none either.

use std::io;
use std::path::Path;

use hive_api::contract::error::Problem;
use hive_api::contract::secrets::{RotatedBody, ScopeBody, StoreBody};
use hive_core::event::secret::Guard;
use hive_core::handle::{Backend as BackendKind, Handle};
use hive_vault::backends::{BackendError, Secret};
use hive_vault::deliver::{GRANT_VARIABLE, GrantToken};
use hive_vault::handles::{EntryName, Record};
use hive_vault::vault::{Change, Vault, VaultError};

use super::list;
use super::prompt::Input;
use super::value::{self, NoValue};
use super::words::{self, Asked, USAGE};
use crate::cli::client::{Answered, Client, Commanded, NothingListens, Unsure, WAIT};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault};
use crate::cli::words::Streams;
use crate::vault::{By, NotOpened, delivered_by, said};

/// The path of the handles of the vault.
const SECRETS: &str = "/v1/secrets";

/// The daemon of the home, as the command asks it.
pub trait Daemon {
    /// `GET <target>`, whatever the status of the answer.
    fn get(&self, target: &str) -> io::Result<Answered>;

    /// The command `body` to `target`, under an id of its own (`Client::command`).
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded>;
}

impl Daemon for Client {
    fn get(&self, target: &str) -> io::Result<Answered> {
        crate::cli::client::Api::get(self, target)
    }

    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        Client::command(self, target, body, WAIT)
    }
}

/// What the command reaches beyond its streams.
pub trait World {
    /// The daemon of the home, once it serves, or why there is none.
    fn daemon(&self) -> Result<Box<dyn Daemon + '_>, Fault>;

    /// The daemon of the home as it is now, or why there is none: one that starts is not waited for.
    fn daemon_now(&self) -> Result<Box<dyn Daemon + '_>, Fault>;

    /// The vault of the home, opened `by`, where it stands, and `None` where it does not, as
    /// before the person's first add: nothing is made or written.
    fn vault(&self, by: By) -> Result<Option<Vault>, NotOpened>;

    /// The vault of the home for the person's add, made where it does not stand.
    fn made(&self) -> Result<Vault, NotOpened>;

    /// What the standard input is: a terminal at which a person types the value, a terminal at
    /// which the prompt cannot hide it, or no terminal.
    fn input(&self) -> Input;

    /// The value typed at the terminal after `words`, which the terminal does not echo.
    fn typed(&self, words: &str) -> Result<Secret, NoValue>;

    /// The token of the grant of the session, from its environment, or `None`.
    fn grant(&self) -> Option<GrantToken>;
}

/// The world of the binary: the home, its daemon, its vault, and the terminal of the process.
pub struct System<'a> {
    /// The home.
    pub home: &'a Path,
}

impl World for System<'_> {
    fn daemon(&self) -> Result<Box<dyn Daemon + '_>, Fault> {
        look::started(self.home).map(|client| Box::new(client) as Box<dyn Daemon>)
    }

    fn daemon_now(&self) -> Result<Box<dyn Daemon + '_>, Fault> {
        Client::find(self.home)
            .map(|client| Box::new(client) as Box<dyn Daemon>)
            .map_err(|error| look::found(self.home, &error))
    }

    fn vault(&self, by: By) -> Result<Option<Vault>, NotOpened> {
        crate::vault::standing(self.home, by)
    }

    fn made(&self) -> Result<Vault, NotOpened> {
        crate::vault::open(self.home, By::Person)
    }

    fn input(&self) -> Input {
        super::prompt::input()
    }

    fn typed(&self, words: &str) -> Result<Secret, NoValue> {
        super::prompt::typed(words)
    }

    fn grant(&self) -> Option<GrantToken> {
        std::env::var(GRANT_VARIABLE)
            .ok()
            .map(GrantToken::from_text)
    }
}

/// `hive secrets` with the words after `secrets`.
pub fn run(words: &[&str], world: &dyn World, streams: &mut Streams<'_>) -> Code {
    let asked = match words::read(words) {
        Ok(asked) => asked,
        Err(wrong) => {
            let _ = write!(streams.errors, "hive secrets: {wrong}\n{USAGE}");
            return Code::Words;
        }
    };
    let ended = match asked {
        Asked::List => listed(world, streams),
        Asked::Check => checked(world, streams),
        Asked::Helper(handle) => helped(world, &handle, streams),
        asked => changed(world, asked, words, streams),
    };
    match ended {
        Ok(code) => code,
        Err(Ended(code, words)) => {
            let _ = writeln!(streams.errors, "hive secrets: {words}");
            code
        }
    }
}

/// How a command ended where it did not do what it was asked: its code and what it says.
struct Ended(Code, String);

impl Ended {
    fn failed(words: impl Into<String>) -> Self {
        Self(Code::Failed, words.into())
    }
}

/// The vault of the home, opened `by`, where it stands, or why it did not open. No command but an
/// add makes the vault, and each answers as over a book that holds no record where none stands.
fn standing(world: &dyn World, by: By) -> Result<Option<Vault>, Ended> {
    world
        .vault(by)
        .map_err(|error| Ended::failed(error.to_string()))
}

/// The vault where it stands, or the words of a vault that holds no `handle`.
fn holding(world: &dyn World, by: By, handle: &Handle) -> Result<Vault, Ended> {
    standing(world, by)?.ok_or_else(|| Ended::failed(said(&VaultError::Unknown(handle.clone()))))
}

/// What `hive secrets check` says of a matcher that finds every guarded value.
const MATCHER_WHOLE: &str = "The matcher finds every guarded value of this node.\n";

/// `hive secrets list`: the handles of the book, which reads no value.
fn listed(world: &dyn World, streams: &mut Streams<'_>) -> Result<Code, Ended> {
    let Some(vault) = standing(world, By::Book)? else {
        return write_out(streams, &list::render(&[]));
    };
    let records = vault
        .records()
        .map_err(|error| Ended::failed(said(&error)))?;
    let records: Vec<Record> = records
        .into_iter()
        .filter(|record| record.node == vault.node())
        .collect();
    write_out(streams, &list::render(&records))
}

/// `hive secrets check`: reads each guarded value once, takes its prints again, and says what
/// each read and whether the matcher opens. A check that stands and left the entry of the key of the
/// matcher before says all of that first, and then names the entry.
fn checked(world: &dyn World, streams: &mut Streams<'_>) -> Result<Code, Ended> {
    let Some(vault) = standing(world, By::Person)? else {
        return write_out(streams, MATCHER_WHOLE);
    };
    let (checked, stays) = match vault.check() {
        Ok(checked) => (checked, None),
        Err(error) => {
            let words = said(&error);
            match error {
                VaultError::KeyStays { checked, .. } => (checked, Some(words)),
                _ => return Err(Ended::failed(words)),
            }
        }
    };
    let mut text = String::new();
    let mut all = true;
    for one in &checked {
        match &one.read {
            Ok(()) => text.push_str(&format!("{}  read\n", one.handle.as_str())),
            Err(error) => {
                all = false;
                text.push_str(&format!("{}  {}\n", one.handle.as_str(), said(error)));
            }
        }
    }
    match vault.matcher() {
        Ok(_) => text.push_str(MATCHER_WHOLE),
        Err(error) => {
            all = false;
            text.push_str(&format!(
                "The matcher is closed, and the sanitizer holds texts back: {}\n",
                said(&error)
            ));
        }
    }
    let written = write_out(streams, &text);
    // Said also where the output did not write, as no later command names that entry.
    if let Some(stays) = stays {
        return Err(Ended::failed(stays));
    }
    written?;
    Ok(if all { Code::Done } else { Code::Failed })
}

/// `hive secrets helper <handle>`: the daemon admits the use of the grant of the session, and only
/// then is the value read and written to the standard output, alone.
fn helped(world: &dyn World, handle: &Handle, streams: &mut Streams<'_>) -> Result<Code, Ended> {
    let token = world.grant().ok_or_else(|| {
        Ended::failed(format!(
            "the helper runs in a session that Hive started, whose environment holds \
             {GRANT_VARIABLE}"
        ))
    })?;
    // Each start ends every grant of the daemon before, so a wait for one would end in its refusal.
    let daemon = found(world.daemon_now())?;
    let body = token.expose(use_body);
    drop(token);
    let target = format!("{SECRETS}/{}/use", segment(handle));
    let commanded = body.expose(|body| daemon.command(&target, body));
    drop(body);
    match commanded {
        Ok(Commanded::Accepted(_)) => {}
        Ok(other) => {
            return Err(Ended::failed(format!(
                "the daemon did not admit the use: {}",
                answer_of(&other)
            )));
        }
        Err(error) => return Err(unanswered(&error)),
    }
    let vault = holding(world, By::Helper, handle)?;
    let value = vault
        .helper(handle)
        .map_err(|error| Ended::failed(said(&error)))?;
    value
        .expose(|bytes| {
            streams
                .output
                .write_all(bytes)
                .and_then(|()| streams.output.flush())
        })
        .map_err(|error| Ended::failed(format!("the value was not written: {}", error.kind())))?;
    Ok(Code::Done)
}

/// The body of the command `use` for the token `text`, in a buffer that never grows and is wiped
/// when it drops.
fn use_body(text: &str) -> Secret {
    // A character of the token takes at most six bytes in JSON, as `\u001f`.
    let mut body = Vec::with_capacity(6 * text.len() + 16);
    #[derive(serde::Serialize)]
    struct Use<'a> {
        grant: &'a str,
    }
    // A write into a vector does not fail.
    let _ = serde_json::to_writer(&mut body, &Use { grant: text });
    Secret::new(body)
}

/// A change of the vault, with its command, as `words` ask for it.
fn changed(
    world: &dyn World,
    asked: Asked,
    words: &[&str],
    streams: &mut Streams<'_>,
) -> Result<Code, Ended> {
    let daemon = found(world.daemon())?;
    serves(daemon.as_ref())?;
    // `made` says that the vault did not stand before this add made it, so that a refused add
    // takes it away again.
    let (vault, made, change, target, body) = match asked {
        Asked::Add(add) => {
            let handle = add.handle.clone();
            let value = valued(world, &handle, words, streams)?;
            // What an add checks without a vault comes before one is made, so that an add that it
            // refuses leaves no vault behind.
            Vault::fits(&add, &value).map_err(|error| Ended::failed(said(&error)))?;
            let (vault, made) = match standing(world, By::Person)? {
                Some(vault) => (vault, false),
                None => (
                    world
                        .made()
                        .map_err(|error| Ended::failed(error.to_string()))?,
                    true,
                ),
            };
            let added = match vault.add(add, value) {
                Ok(added) => added,
                Err(error) => return Err(Ended::failed(not_added(vault, made, &error))),
            };
            let record = &added.record;
            let body = StoreBody {
                handle: record.handle.clone(),
                backend: record.backend,
                delivery: record.delivery,
                scope: record.scope.clone(),
                guard: record.guard,
            };
            (
                vault,
                made,
                Change::from(added),
                SECRETS.to_owned(),
                json(&body),
            )
        }
        Asked::Rotated(handle) => {
            let vault = holding(world, By::Person, &handle)?;
            let value = valued(world, &handle, words, streams)?;
            let change = vault
                .rotate(&handle, value)
                .map_err(|error| Ended::failed(unsent(&error)))?;
            let guard = match &change {
                Change::Rotated { after, .. } => after.guard,
                _ => Guard::Guarded,
            };
            let target = format!("{SECRETS}/{}/rotated", segment(&handle));
            (vault, false, change, target, json(&RotatedBody { guard }))
        }
        Asked::Scope(handle, scope) => {
            let vault = holding(world, By::Person, &handle)?;
            let change = vault
                .rescope(&handle, scope.clone())
                .map_err(|error| Ended::failed(unsent(&error)))?;
            let target = format!("{SECRETS}/{}/scope", segment(&handle));
            (vault, false, change, target, json(&ScopeBody { scope }))
        }
        Asked::Remove(handle) => {
            let vault = holding(world, By::Person, &handle)?;
            let change = vault
                .remove(&handle)
                .map_err(|error| Ended::failed(unsent(&error)))?;
            let target = format!("{SECRETS}/{}/remove", segment(&handle));
            (vault, false, change, target, Vec::new())
        }
        Asked::List | Asked::Check | Asked::Helper(_) => {
            return Err(Ended::failed("this is no change of the vault"));
        }
    };
    // Whether the daemon answered: where it did not, it may have recorded the command after all.
    let (refusal, answered) = match daemon.command(&target, &body) {
        Ok(Commanded::Accepted(_)) => return finished(&vault, change, None, streams),
        // A `202` is the daemon's word that it recorded the change, whatever its body holds.
        Ok(Commanded::Other(Answered { status: 202, .. })) => {
            return finished(&vault, change, Some(UNREAD), streams);
        }
        // A `404` to a removal is the daemon's word that its log holds the handle as never stored,
        // as after a restore of an older copy of the database: the removal stands, since an undo
        // would put back a record that no event names, and nothing records it.
        Ok(Commanded::Other(Answered { status: 404, .. }))
            if matches!(change, Change::Removed(_)) =>
        {
            return finished(&vault, change, Some(NOT_STORED), streams);
        }
        // So does a `404` to the second send of a removal whose first had no answer: the daemon may
        // have recorded it before it was started again, and an undo would put back a record that the
        // log says is removed.
        Err(error) if matches!(change, Change::Removed(_)) && no_longer_stored(&error) => {
            return finished(&vault, change, Some(NO_LONGER_STORED), streams);
        }
        Ok(answered) => (
            format!(
                "the daemon did not take the command: {}",
                answer_of(&answered)
            ),
            true,
        ),
        Err(error) => {
            let why = if Unsure::of(&error).is_some() {
                error.to_string()
            } else {
                format!(
                    "the daemon did not answer the command ({})",
                    unanswered(&error).1
                )
            };
            (
                format!(
                    "{why}; where it recorded it after all, its log holds an event that the vault \
                     does not"
                ),
                false,
            )
        }
    };
    let log = if answered {
        "the log holds no event of"
    } else {
        "the log may hold no event of"
    };
    let entry = |record: &Record| EntryName::new(vault.id(), &record.handle, &record.mark).text();
    let left = match &change {
        Change::Rotated { before, .. } => Some(Left {
            value: "the value before this change",
            entry: entry(before),
        }),
        Change::Removed(record) => Some(Left {
            value: "the removed value",
            entry: entry(record),
        }),
        Change::Added(_) | Change::Scoped { .. } => None,
    };
    let stored = matches!(change, Change::Added(_) | Change::Rotated { .. });
    match vault.undo(change) {
        Ok(()) => Err(Ended::failed(match unmade(vault, made) {
            Some(also) => format!("{refusal}. The change was taken back, and {also}."),
            None => format!("{refusal}. The change was taken back."),
        })),
        Err(error) => Err(Ended::failed(format!(
            "{refusal}. {}",
            not_taken_back(&error, left.as_ref(), stored, log)
        ))),
    }
}

/// Whether `error` says that the book may hold the change or not.
fn may_stand(error: &VaultError) -> bool {
    match error {
        VaultError::Unread { .. } => true,
        VaultError::Left { error, .. } => may_stand(error),
        _ => false,
    }
}

/// Whether the vault that an add made stays after `error`: its book may hold the add, or its
/// `known.json` may record the key of the matcher that the add left in its store. The vault would go
/// with the one file that tells whether that entry is in use.
fn vault_stays(error: &VaultError) -> bool {
    match error {
        VaultError::Unread { .. } | VaultError::KeyUnread { .. } => true,
        VaultError::Left { error, .. } => vault_stays(error),
        _ => false,
    }
}

/// The words of a change that failed before its command went to the daemon: where it may stand all
/// the same, they say that the log does not hold it.
fn unsent(error: &VaultError) -> String {
    let words = said(error);
    if may_stand(error) {
        format!("{words}. The log holds no event of this change")
    } else {
        words
    }
}

/// The words of an add that failed, once the vault that it `made` is taken away again, where it does
/// not stay ([`vault_stays`]).
pub(super) fn not_added(vault: Vault, made: bool, error: &VaultError) -> String {
    let words = unsent(error);
    if vault_stays(error) {
        return words;
    }
    match unmade(vault, made) {
        Some(also) => format!("{words}; {also}"),
        None => words,
    }
}

/// Takes away the vault that a refused add `made`, where it holds no record, so that the add
/// leaves no vault behind (`Vault::unmake`), and says what became of it. A vault that the add found
/// standing stays, and so does one that another command added a handle to meanwhile.
fn unmade(vault: Vault, made: bool) -> Option<String> {
    if !made {
        return None;
    }
    match vault.unmake() {
        Ok(true) => Some("the vault that this command made for it was taken away again".to_owned()),
        Ok(false) => None,
        Err(error) => Some(format!(
            "the vault that this command made for it stays, as it could not be taken away: {}",
            said(&error)
        )),
    }
}

/// What a removal that the daemon answered `404` says.
const NOT_STORED: &str = "the daemon answered 404: its log holds no record of the handle as \
                          stored, so it records no removal; the vault keeps the removal";

/// What a removal says that the daemon answered `404` as it was sent the second time.
const NO_LONGER_STORED: &str = "the command had no answer, and as it was sent again the daemon \
                                answered 404: its log does not hold the handle as stored, since \
                                it recorded the removal the first time or never held the handle; \
                                the vault keeps the removal";

/// Whether `error` says that the daemon answered the second send of a command `404`.
fn no_longer_stored(error: &io::Error) -> bool {
    Unsure::of(error)
        .is_some_and(|unsure| matches!(unsure.said, Commanded::Other(Answered { status: 404, .. })))
}

/// What a change whose command the daemon took with an answer that did not read says.
const UNREAD: &str = "the daemon took the command, 202, but its answer did not read as the event \
                      that records it; the vault keeps the change, as the log does";

/// Finishes a change whose command the daemon took, and says it is done, and that the value which it
/// switched away from left its store only where it did. `unread` says that the answer of the daemon
/// did not read, which ends the command with 1 after the change is done.
///
/// An entry that stays since the person says that the node has no store is no failure: nothing that
/// the person can run here removes it. The words then say nothing of the matcher, whose key may have
/// gone with that store.
fn finished(
    vault: &Vault,
    change: Change,
    unread: Option<&str>,
    streams: &mut Streams<'_>,
) -> Result<Code, Ended> {
    let done = done_words(&change);
    let (became, finish) = match vault.finish(change) {
        Ok(()) => (done.left.to_owned(), Ok(())),
        Err(VaultError::Stays {
            entry,
            removal: BackendError::NoStore(_),
        }) => {
            let given_up = format!(
                " Nothing removed the value from the store of the system, as vault.toml of the \
                 home says that this node has none: where that store still stands, remove the \
                 entry {entry} with its own tool."
            );
            (given_up, Ok(()))
        }
        Err(error) => (done.stays.to_owned(), Err(error)),
    };
    let written = write_out(streams, &format!("{}{became}{}\n", done.what, done.last));
    match (finish, unread) {
        (Ok(()), None) => written,
        (Ok(()), Some(unread)) => Err(Ended::failed(unread)),
        (Err(error), None) => Err(Ended::failed(said(&error))),
        (Err(error), Some(unread)) => Err(Ended::failed(format!("{unread}; {}", said(&error)))),
    }
}

/// The value that a rotation or a removal switched away from, and the name of its entry, which no
/// record names once the change stands.
pub(super) struct Left {
    /// The value, in words.
    value: &'static str,
    /// The name of its entry in its store.
    entry: String,
}

/// What an undo that did not take a change back says.
///
/// Where another command changed the handle meanwhile, it says so in words of its own: the vault
/// keeps what that command left, the log holds no event of this change, and `left`, the value
/// that a rotation or a removal switched away from, left its store, or stays there under the name
/// of its entry; the value that an add or a rotation `stored` stays where the record of the other
/// command names it.
///
/// Where the undo did not switch the book back, as another command held the vault or the book did
/// not read or write, the change stands in the vault with no event in the log, or maybe none where
/// the daemon did not answer, and the entry of `left`
/// stays in its store, named by no record: the words name it. They do not tell the person to run
/// the command again, which would leave that entry for good. Where the undo switched the book back
/// and the store kept the entry of the value that the change stored, the words of the vault name
/// that entry.
///
/// Where the write of the book failed and nothing tells what it holds after it, the words say that the
/// change may stand, and name each entry that the book may name.
///
/// `log` says what the log holds of the change: no event where the daemon answered, and maybe
/// none where it did not.
pub(super) fn not_taken_back(
    error: &VaultError,
    left: Option<&Left>,
    stored: bool,
    log: &str,
) -> String {
    let (overtaken, stays) = match error {
        VaultError::Overtaken(handle) => (handle, None),
        VaultError::Left {
            error: why,
            entry,
            removal,
        } => match why.as_ref() {
            VaultError::Overtaken(handle) => (handle, Some((entry, removal))),
            _ => return stands(error, left, log),
        },
        VaultError::Stays { .. } => {
            return format!("The change was taken back, but not whole: {}", said(error));
        }
        VaultError::Unread { .. } => {
            return format!(
                "The change may not have been taken back: {}. Where the book holds the change, \
                 {log} it.",
                said(error)
            );
        }
        _ => return stands(error, left, log),
    };
    let mut words = format!(
        "The change was not taken back: another command changed {} meanwhile, so the vault keeps \
         what that command left, and {log} this change.",
        overtaken.as_str()
    );
    if stored {
        words.push_str(
            " The value that this change stored stays where the record of that command names it.",
        );
    }
    match (left, stays) {
        (Some(left), None) => {
            words.push_str(&format!(
                " The entry of {} left its store, as no record names it.",
                left.value
            ));
        }
        (Some(left), Some((entry, removal))) => words.push_str(&format!(
            " The store did not remove the entry {entry} of {} ({removal}): no handle names it, \
             and it may hold the value until it is removed with the store's own tool.",
            left.value
        )),
        (None, _) => {}
    }
    words
}

/// What an undo that did not switch the book back says: why, that the change stands with no event
/// in the log, or maybe none, as `log` says, and the entry of `left`, which no record names.
fn stands(error: &VaultError, left: Option<&Left>, log: &str) -> String {
    let why = match error {
        VaultError::Busy => "another command held the vault".to_owned(),
        error => said(error),
    };
    let mut words =
        format!("The change was not taken back ({why}): it stands in the vault, and {log} it.");
    if let Some(left) = left {
        words.push_str(&format!(
            " The entry {} of {} stays in its store: no handle names it, and it holds the value \
             until it is removed with the store's own tool.",
            left.entry, left.value
        ));
    }
    words
}

/// The daemon of the home, or the end of a command that needs one.
fn found<'w>(daemon: Result<Box<dyn Daemon + 'w>, Fault>) -> Result<Box<dyn Daemon + 'w>, Ended> {
    daemon.map_err(|fault| Ended(fault.code(), fault.sentence()))
}

/// Whether the daemon serves `secrets`: its answer to the list of the handles.
fn serves(daemon: &dyn Daemon) -> Result<(), Ended> {
    match daemon.get(SECRETS) {
        Ok(Answered { status: 200, .. }) => Ok(()),
        Ok(answered) => Err(Ended::failed(format!(
            "the daemon of this home does not serve secrets, so nothing would record the change: {}",
            problem_of(&answered)
        ))),
        Err(error) => Err(unanswered(&error)),
    }
}

/// The end of a command whose request had no answer.
fn unanswered(error: &io::Error) -> Ended {
    let code = if NothingListens::of(error).is_some() {
        Code::NoDaemon
    } else {
        Code::Failed
    };
    Ended(code, format!("the daemon did not answer: {error}"))
}

/// The value of `handle`: typed at the prompt where the standard input is a terminal whose echo
/// it turns off, and read from the standard input where it is no terminal. A terminal whose echo
/// the prompt cannot turn off gives none, and nothing is read from it.
fn valued(
    world: &dyn World,
    handle: &Handle,
    words: &[&str],
    streams: &mut Streams<'_>,
) -> Result<Secret, Ended> {
    let value = match world.input() {
        Input::Terminal => world.typed(&format!(
            "The value of {} (it is not shown as it is typed): ",
            handle.as_str()
        )),
        Input::NoConsole => Err(NoValue::NoConsole),
        Input::Stream => value::from_input(streams.input),
    };
    value.map_err(|error| {
        Ended::failed(if error == NoValue::SeveralLines {
            format!("{error}, as in {}", from_a_file(words))
        } else {
            error.to_string()
        })
    })
}

/// The command of `words` with its value in a file on its standard input. The words read, so each
/// is one of the command, a handle or a name of a scope, and none is a value. PowerShell has no `<`.
fn from_a_file(words: &[&str]) -> String {
    let command = format!("hive secrets {} < FILE", words.join(" "));
    if cfg!(windows) {
        format!("`{command}`, or in PowerShell `cmd /c \"{command}\"`")
    } else {
        format!("`{command}`")
    }
}

/// What a change that the daemon took says: `what` was done, and then `left` where the value that it
/// switched away from left its store, and `stays` where the store did not remove it. A change that
/// switched away from none says nothing more. `last` ends what is said, whatever became of the entry.
struct Done {
    what: String,
    left: &'static str,
    stays: &'static str,
    last: &'static str,
}

/// What a removal ends with. The vault takes the value away from Hive alone: whoever holds a copy
/// of it, as a session that got it, can use it until it is revoked where it was issued.
const REVOKE: &str = " Where the value must no longer work, revoke it at its source.";

/// What a change that the daemon took says.
fn done_words(change: &Change) -> Done {
    let (what, left, stays) = match change {
        Change::Added(record) => {
            let store = match record.backend {
                BackendKind::System => "the store of the system",
                BackendKind::File => "the encrypted file of the vault",
            };
            let guard = match record.guard {
                Guard::Guarded => "the matcher finds the value wherever it appears",
                Guard::TooShort => {
                    "the value is too short for the matcher to find it, so it is delivered \
                     brokered alone"
                }
            };
            let what = format!(
                "Stored {} in {store}, delivered by {}; {guard}.",
                record.handle.as_str(),
                delivered_by(record.delivery)
            );
            (what, "", "")
        }
        Change::Rotated { after, .. } => (
            format!("Stored the new value of {}.", after.handle.as_str()),
            " The value before left its store, and the matcher still finds it beside the new one \
             until hive secrets check.",
            " The matcher still finds the value before beside the new one until hive secrets check.",
        ),
        Change::Scoped { after, .. } => (
            format!("{} has its new scope.", after.handle.as_str()),
            "",
            "",
        ),
        Change::Removed(record) => (
            format!("Removed {}.", record.handle.as_str()),
            " Its value left its store, and the matcher still finds it until a check takes the \
             prints anew under a new key.",
            " The matcher still finds its value until a check takes the prints anew under a new \
             key.",
        ),
    };
    let last = match change {
        Change::Removed(_) => REVOKE,
        Change::Added(_) | Change::Rotated { .. } | Change::Scoped { .. } => "",
    };
    Done {
        what,
        left,
        stays,
        last,
    }
}

/// The handle as one segment of a path: every byte but a letter, a digit, `-`, `.`, `_` and `~`
/// percent-encoded, as `vault%3Aclient%2Freports-db`.
pub fn segment(handle: &Handle) -> String {
    let mut segment = String::new();
    for byte in handle.as_str().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            segment.push(char::from(byte));
        } else {
            segment.push_str(&format!("%{byte:02X}"));
        }
    }
    segment
}

/// The body of a command as JSON.
fn json<T: serde::Serialize>(body: &T) -> Vec<u8> {
    serde_json::to_vec(body).expect("a body of secrets is written as JSON")
}

/// What an answer of the daemon that was not `202` says: the message of its problem.
fn answer_of(commanded: &Commanded) -> String {
    match commanded {
        Commanded::Accepted(_) => "it took it".to_owned(),
        Commanded::Conflict(problem) | Commanded::Refused(problem) => problem.message.clone(),
        Commanded::Other(answered) => problem_of(answered),
    }
}

/// The message of the problem of an answer, or its status where its body is no problem.
fn problem_of(answered: &Answered) -> String {
    serde_json::from_slice::<Problem>(&answered.body).map_or_else(
        |_| format!("it answered {}", answered.status),
        |problem| problem.message,
    )
}

/// Writes `text` to the standard output.
fn write_out(streams: &mut Streams<'_>, text: &str) -> Result<Code, Ended> {
    streams
        .output
        .write_all(text.as_bytes())
        .and_then(|()| streams.output.flush())
        .map(|()| Code::Done)
        .map_err(|error| Ended::failed(format!("the output did not write: {}", error.kind())))
}
