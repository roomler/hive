//! The held events that an opening reads again, their texts decoded on a few threads beside its own.
//!
//! An opening by a build of other kinds reads every held event again (`reread` in the module above),
//! and most of its time goes into the decoding of the texts. [`in_order`] has them decoded on as many
//! threads as decode the log for a start ([`Threads`]).
//!
//! - **One thread writes.** The rows are read, and what the texts give is taken, on the thread of the
//!   opening alone, on its connection and in its transaction. The other threads get texts and give
//!   what they read in them, and know no store.
//! - **The same order.** The parts go to the threads in turn, and what they give is taken in the same
//!   turn, so each row is taken after the row before it, whichever thread is done first.
//! - **How much waits.** Two parts for each thread at the most, and no further one once the texts of
//!   those that wait reach [`BYTES`].
//! - **How it ends.** With the rows, or with the first error, which lets the threads go and waits for
//!   them. A panic while a text is decoded goes on in the thread of the opening, as if it had decoded
//!   the text itself.
//! - **Where no thread decodes**, the thread of the opening does: on a machine with one processor, where
//!   the system gives none, and for a log of one part, for which none is started.

use std::collections::VecDeque;
use std::panic::resume_unwind;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, Scope, ScopedJoinHandle};

use hive_core::event::ReadEvent;
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use serde_json::value::RawValue;
use uuid::Uuid;

use super::ahead::{Starts, Threads};
use super::damaged::{self, NotRead};
use super::seek::{self, At, Found};
use super::{append, read};
use crate::contract::StoreId;

/// The bytes of the texts that wait for a thread or were decoded and not taken yet, from which on no
/// further part is read.
const BYTES: usize = 8 * 1024 * 1024;

/// The name of the threads.
const NAME: &str = "hive-reread";

/// A held event that is read again.
#[derive(Debug)]
pub(super) struct Held {
    pub change: i64,
    /// Whether the build before could not read it, as its row says.
    pub unread: bool,
    /// The id of its row.
    pub id: Option<Uuid>,
    /// The first change of that id.
    pub first: Option<i64>,
    pub text: Result<String, NotRead>,
}

impl Held {
    /// The row that [`read::REREAD`] selects.
    fn of(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            change: row.get(0)?,
            text: damaged::text_of(row, 1)?,
            unread: row.get_ref(2)? == ValueRef::Integer(1),
            id: damaged::id_of(row, 3)?,
            first: damaged::number_of(row, 4)?,
        })
    }

    /// Whether it stands at its own change.
    fn is_placed(&self, came: &mut append::Came<'_>) -> rusqlite::Result<bool> {
        let text = self.text.as_deref().ok();
        came.is_placed(self.change, self.id, self.first, text)
    }
}

/// The first `take` held events after a change, each by the changes that the index of the ids names where
/// the table lost keys among them (`seek`).
pub(super) fn held(
    connection: &Connection,
    store: StoreId,
    after: i64,
    take: i64,
) -> rusqlite::Result<Vec<Held>> {
    let (mut held, mut placed) = (Vec::new(), true);
    let mut came = append::Came::new(connection, store);
    let in_order = seek::after(connection, read::REREAD, after, take, |row| {
        let row = Held::of(row)?;
        placed = row.is_placed(&mut came)?;
        held.push(row);
        Ok(placed)
    });
    match in_order {
        Ok(true) if placed => return Ok(held),
        Err(error) if !seek::refused(&error) => return Err(error),
        Ok(_) | Err(_) => {}
    }
    let changes: Vec<i64> = connection
        .prepare(read::CHANGES_ALL)?
        .query_map([after, take], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut at = At::new(connection, read::REREAD_AT)?;
    let mut found = at.rows(&changes, Held::of)?;
    at.own(&changes, &mut found, Held::of, |held| {
        held.is_placed(&mut came)
    })?;
    let row = |(change, found): (i64, rusqlite::Result<Found<Held>>)| {
        Ok(match found? {
            Found::Whole(held) | Found::Torn(held) => held,
            Found::Lost => Held {
                change,
                unread: false,
                id: None,
                first: None,
                text: Err(NotRead::Lost),
            },
        })
    };
    changes.into_iter().zip(found).map(row).collect()
}

/// What this build reads in the text of a held event.
#[derive(Debug)]
pub(super) struct Again {
    pub change: i64,
    /// Whether the build before could not read it.
    pub unread: bool,
    pub now: Now,
}

/// What a reading of a text gives that the opening writes or counts.
#[derive(Debug)]
pub(super) enum Now {
    /// The row does not read, for no build (`damaged`).
    Damaged,
    /// The build cannot read it, and this is its text, by which the opening tells whether it is the one
    /// that came where the build before read it.
    Unread(Box<RawValue>),
    /// An event that claims no name.
    Read,
    /// The start of a run, which claims a name of its project.
    Start(ProjectId, RunName, RunId),
}

impl Now {
    fn of(event: &ReadEvent) -> Self {
        append::start_of(event).map_or(Self::Read, |(project, name, run)| {
            Self::Start(project, name.clone(), run)
        })
    }
}

/// What the threads work with. A test changes one of them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Means {
    /// How many threads decode beside the one of the opening.
    pub threads: usize,
    /// The rows of a part.
    pub part: usize,
    pub bytes: usize,
    pub starts: Starts,
}

impl Means {
    /// Those of this machine.
    pub fn here() -> Self {
        Self {
            threads: Threads::here().decoding(),
            part: 512,
            bytes: BYTES,
            starts: || Ok(thread::Builder::new().name(NAME.to_owned())),
        }
    }
}

/// Takes the rows that `next` gives, a part of at most [`Means::part`] at a time and none at the end,
/// in their order, each as `read` reads its text. `next` and `take` run on the thread that calls.
pub(super) fn in_order<E>(
    means: Means,
    mut next: impl FnMut() -> Result<Vec<Held>, E>,
    read: &(impl Fn(String) -> Option<ReadEvent> + Sync),
    mut take: impl FnMut(Again) -> Result<(), E>,
) -> Result<(), E> {
    let first = next()?;
    if first.len() < means.part || means.threads == 0 {
        return here(first, next, read, take);
    }
    thread::scope(|scope| {
        let mut threads: Vec<Decoder<'_>> = (0..means.threads)
            .map_while(|_| Decoder::start(scope, means.starts, read))
            .collect();
        if threads.is_empty() {
            return here(first, next, read, take);
        }
        let most = 2 * threads.len();
        let mut waiting = VecDeque::new();
        let (mut bytes, mut turn, mut part) = (0, 0, first);
        loop {
            while !part.is_empty()
                && waiting.len() < most
                && (waiting.is_empty() || bytes < means.bytes)
            {
                let texts = part.iter().filter_map(|held| held.text.as_ref().ok());
                let size = texts.map(String::len).sum::<usize>();
                threads[turn].give(part);
                waiting.push_back((turn, size));
                bytes += size;
                turn = (turn + 1) % threads.len();
                part = next()?;
            }
            let Some((from, size)) = waiting.pop_front() else {
                return Ok(());
            };
            let Ok(decoded) = threads[from].decoded.recv() else {
                // Its thread ended before its work did, which a panic alone does.
                let ended = threads.swap_remove(from).thread.join();
                resume_unwind(ended.expect_err("a thread that decodes ends with its work"));
            };
            bytes -= size;
            for again in decoded {
                take(again)?;
            }
        }
    })
}

/// All of it on the thread that calls.
fn here<E>(
    first: Vec<Held>,
    mut next: impl FnMut() -> Result<Vec<Held>, E>,
    read: &impl Fn(String) -> Option<ReadEvent>,
    mut take: impl FnMut(Again) -> Result<(), E>,
) -> Result<(), E> {
    let mut part = first;
    while !part.is_empty() {
        for held in part {
            take(decode(held, read))?;
        }
        part = next()?;
    }
    Ok(())
}

/// What a held row reads as.
fn decode(held: Held, read: &impl Fn(String) -> Option<ReadEvent>) -> Again {
    let Held {
        change,
        unread,
        id,
        first: _,
        text,
    } = held;
    let event = text.clone().ok().and_then(read);
    let now = match event.filter(|event| Some(event.id()) == id) {
        None => damaged::read_of(id, text).map_or(Now::Damaged, Now::Unread),
        Some(event) => Now::of(&event),
    };
    Again {
        change,
        unread,
        now,
    }
}

/// A thread that decodes the parts it is given, one after the other, until nobody gives one.
struct Decoder<'scope> {
    parts: Sender<Vec<Held>>,
    decoded: Receiver<Vec<Again>>,
    thread: ScopedJoinHandle<'scope, ()>,
}

impl<'scope> Decoder<'scope> {
    /// A thread, where the system gives one.
    fn start<'env>(
        scope: &'scope Scope<'scope, 'env>,
        starts: Starts,
        read: &'env (impl Fn(String) -> Option<ReadEvent> + Sync),
    ) -> Option<Self> {
        let (parts, given) = channel::<Vec<Held>>();
        let (to, decoded) = channel();
        let work = move || {
            for part in given {
                let part = part.into_iter().map(|held| decode(held, read)).collect();
                if to.send(part).is_err() {
                    return;
                }
            }
        };
        let thread = starts()
            .and_then(|thread| thread.spawn_scoped(scope, work))
            .ok()?;
        Some(Self {
            parts,
            decoded,
            thread,
        })
    }

    fn give(&self, part: Vec<Held>) {
        // A thread that panicked takes none, and is found out where its answer is waited for.
        let _ = self.parts.send(part);
    }
}

#[cfg(test)]
mod tests;
