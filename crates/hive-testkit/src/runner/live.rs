//! The live phase of the API, held on a log that grows.
//!
//! The check of the API (`mock_api/check.rs`) runs on a still log and says what it cannot hold
//! there. This module holds those on a server whose log a test makes grow ([`Grows`]), and gives
//! what failed, in the form of that check: sentences, each after the name of its case, with every
//! secret written `<secret>`.
//!
//! | Case | What it holds |
//! |---|---|
//! | [`released_after_caught_up`] | an event released after `caught_up` comes on every open stream that admits it, once, in the order of the log, narrowed as a list after the same cursor is |
//! | [`alive_in_a_silence`] | a stream on which nothing came for the silence of the server gets the comment `: alive`, and gets it again after every further silence |
//! | [`replaced_cursor`] | the cursor of a position whose id a later text took still reads: a list and a stream from it give what a reader of the whole log gets after that position, the later text marked `again` |
//! | [`moved_project`] | a stream narrowed to a project gives, as they come, the events of a project that came under it after the stream connected: a narrowing follows the project tree as it stands at each event |
//! | [`slow_client_cut_off`] | a client that takes no frame for the cut-off of the server is cut off, and a new stream from its last cursor misses nothing and repeats nothing |
//!
//! # How a case runs
//!
//! A case starts at what the server has released, and finds what it holds by releasing the log,
//! one event at a time but for the cut-off, and reading after each release what came. A case
//! whose log cannot show its rule within [`STEPS_MOST`] releases, or before the log ends, fails
//! and says so: no case passes on a log that shows nothing. [`run`] takes the cases in the order of
//! the table, each from where the one before left the log, and the cut-off last, since it releases
//! what is left.
//!
//! What a stream gives after a release is held to what a list gives after the newest cursor before
//! that release, narrowed alike: two reads of the same events after the same cursor, which the
//! contract makes alike (the module doc of `hive_api::contract::live`). A release settles before
//! anything is read ([`Grows::release_to`]), and no two narrowed reads are compared across a
//! release. A case ends each stream that it opened with a reset.
//!
//! # Times
//!
//! The times of the contract are measured by the server on its own clock, and a test starts the
//! mock with them short. A case reads the real clock for one wait alone, the second ask after a
//! `503 busy` (The client, below), through the deadline of the process layer, since a count of
//! pauses is no bound of time. Every other wait is a timeout of a socket or of a condition. A
//! request waits at most [`Bounds::read_ms`] for its whole answer, one read of a stream waits as
//! long, and a case waits as long for one frame that it expects, whatever comments come meanwhile.
//! A caller sets it to the cut-off of its server and half as much again, and the case of the
//! cut-off takes nothing for that long before it reads its client again.
//!
//! Once [`Bounds::case_ms`] has passed, a case stops before its next request and before the next
//! frame of a stream. A frame under way stops at the next read of its socket: the client of the kit
//! holds each stream that it opens to a wait as long as the case, from the moment that it asks for
//! it, counted in the ticks of its watch, which a busy machine lets run late, and the reader of
//! the connection of the cut-off looks at the bound of the case before each read. The client holds
//! the head and the whole of a connection to one wait, so the head of a stream that it opens waits
//! as long as the case. Only the readers notice a bound, before each read, so a read under way
//! when a bound passes ends by its own timeout: a case may wait one read more. A failure names
//! what did not come, whichever bound ended the wait.
//!
//! # The client
//!
//! A case reads through the client of the kit, `mock_api/client.rs`, and keeps its rules (its
//! module doc). A request says `Connection: close`, and the client waits for the server to close
//! the connection after the answer, so that the client leaves no port waiting. A stream ends with a
//! reset. A read whose wait ran out is the last read of its connection. Every read is bounded in
//! bytes, the head of an answer by 64 KiB, and a body and a frame of a stream by 16 MiB. A list is
//! read by `ask_within`, a stream is asked for by `open`, and its frames are read by `next_frame`,
//! whose lines end in any of the three ways of
//! [`LineEnds`](hive_api::contract::live::LineEnds). A case lists events 4 to a page, so that
//! a page of the events of [`write_log`] stays well within what the client reads of a body, as a
//! test holds, and comes whole within one read (`PAGE`). On the log of another server, four
//! events of more than 4 MiB each make a page longer than the client reads, and a case that lists
//! it fails with the error of the client, which takes the rest of the body for more than the
//! framing of the answer gives.
//!
//! What that client does not have stays here, over it.
//!
//! - **The bound of a frame and of a case.** The client holds a connection to one wait. A case
//!   waits for one frame that it expects for a read, whatever comments come meanwhile, and stops
//!   once its own bound passed, whichever connection it reads. Each of these bounds is the mark of
//!   a thread of this module (`Bound`), which the reader of a stream looks at before each frame,
//!   and a case before each request.
//! - **The second ask after a `503 busy`.** A server gives the place of a stream back when it
//!   notices that its client is gone, and may take a moment to notice, so a case that opens streams
//!   right after the case before it ended its own may find every place still taken. A stream
//!   refused as `503 busy` is asked for again, after a pause that starts at 5 ms and doubles up to
//!   half a second, until [`Bounds::read_ms`] has passed by the real clock since the first
//!   refusal, as the check of the API asks again (its module doc, The place of an ended stream).
//!   A case holds at most nine streams at once, fewer than a server serves.
//! - **The connection of the client of the cut-off.** Its receive buffer is set before it connects
//!   (The cut-off, below), and the client of the kit sets no option of a socket. This module
//!   connects it and sends its request (`Small`), and the client's own readers read its head,
//!   its body and its frames. It keeps the rules of a connection of the client: it is the one owner
//!   of its socket, its reader notes the close of the server and looks at the bound of the case
//!   before each read, and dropped before a read saw that close, it ends with a reset.
//!
//! # The cut-off
//!
//! A server cuts a client off when a write to it has waited for the cut-off, and a write waits only
//! once the buffers between the two are full. So the client that stops taking frames asks for a
//! receive buffer of 64 KiB before it connects, and the case releases events until they hold
//! [`FILLS`] bytes, four times the most that Linux grows the send buffer of a connection to by
//! itself. A log that holds fewer bytes of events after the case starts cannot show the cut-off,
//! and the case says so.
//!
//! The receive buffer matters on a machine whose sockets start with a large one. Windows and
//! Linux with their settings as they come start a socket with a small receive buffer and grow it
//! only as the client reads, and there the case holds without the buffer of its own. Linux set to
//! start a socket with a receive buffer of 32 MiB (`net.ipv4.tcp_rmem`) takes the released events
//! into the buffers between the two, and there the case fails without the buffer of its own and
//! holds with it: measured in a network namespace of its own with that setting, three runs of
//! three each way. No test of the kit holds it, since a test cannot change the socket settings
//! of its machine and the kit runs the same tests on three systems.
//!
//! # The log of the live phase
//!
//! [`write_log`] writes a golden log on which every case shows its rule: the tests of this module
//! run the cases on the mock over it, and a later block runs them over the same log on a server of
//! its own. It is the seed log of the mock, whose ids come again, and then an event of the run
//! `ep-7` of the project `media`, a checkpoint of its own where the project `clips` moved from
//! under `media` to under `books`, and an event of the run `trailer-2` of `clips`. A bulk of
//! events of a kind that no build knows, under the installation, ends it where it is asked for:
//! [`BULK`] of them hold more than [`FILLS`], which the cut-off needs, and every other case shows
//! its rule before the bulk. No log of the repository holds such a bulk: it is written where a test
//! runs. The log passes the check of the kit (`golden::check`): no event of `clips` lies between the
//! tree before the move and the tree after it, so a server that moves the project by hand moves it
//! anywhere after the seed log and before the event of `trailer-2`.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::Duration;

use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::live::{
    CONTENT_TYPE, CaughtUp, EventItem, EventPage, Frame, LAST_EVENT_ID,
};
use hive_api::contract::views::{ProjectPage, RunPage};
use serde::de::DeserializeOwned;
use serde_json::Value;
use socket2::{Domain, Protocol, SockRef, Socket, Type};

use super::process::{self, Deadline};
use super::server::Grows;
use crate::golden::format::{EVENTS, GoldenLog, LogError, VIEWS};
use crate::mock_api::check::scrub;
use crate::mock_api::{client, seed};

/// One thing that a server did not hold, as a sentence.
pub type Failure = String;

/// The bounds of the waits of a case, in milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// The most that a request waits for its whole answer, that one read of a stream waits, and
    /// that a case waits for one frame that it expects, whatever comments come meanwhile: the
    /// cut-off of the server and half as much again.
    pub read_ms: u64,
    /// The time after which a case stops before its next request and its next frame.
    pub case_ms: u64,
}

/// The bytes of events that the case of the cut-off releases while its client takes nothing.
pub const FILLS: u64 = 16 * 1024 * 1024;

/// The most releases that a case takes to find what it holds.
pub const STEPS_MOST: u32 = 256;

/// The events of the bulk that let [`slow_client_cut_off`] show the cut-off on a log of
/// [`write_log`]: of [`BULK_BYTES`] each, they hold more than [`FILLS`] together.
pub const BULK: u32 = 40;

/// The bytes of the data of each event of the bulk of [`write_log`].
pub const BULK_BYTES: usize = 512 * 1024;

const _: () = assert!(BULK as u64 * BULK_BYTES as u64 > FILLS);

/// The events of a page that a case lists. The client of the kit reads at most 16 MiB of a body
/// (`ANSWER_MOST` in `mock_api/client.rs`), and a page of events of the bulk of [`write_log`],
/// each with what an item adds to its event, stays well within it, at 2 MiB. The assertion below
/// holds it for the constants, and a test for the items as the mock writes them. A request waits
/// for its whole answer no longer than a read, so a page is short as well: a page of 16 events of
/// the bulk, 8 MiB, once did not come within the 1.5 s of a read of the tests while the tests of
/// the workspace ran side by side.
const PAGE: u32 = 4;

const _: () = assert!(PAGE as u64 * (BULK_BYTES as u64 + 4096) < client::ANSWER_MOST);

/// The receive buffer that the client of the cut-off asks for before it connects, so that the
/// cut-off holds on a machine whose sockets start with a large one (the module doc, The cut-off).
const RECEIVE_BUFFER: usize = 64 * 1024;

/// The most events that the case of the cut-off releases at once: it releases one, then twice as
/// many as before each time, up to this.
const STRIDE_MOST: u32 = 64;

/// The comments that [`alive_in_a_silence`] waits for, one after each silence.
const COMMENTS: usize = 3;

/// The most streams narrowed to a project that a case opens, so that a case keeps within the
/// streams that a server serves at once.
const NARROWED_MOST: usize = 8;

/// The most bytes of the body of a refused stream that a failure shows.
const REFUSAL_MOST: u64 = 4096;

/// The first pause before a stream refused as `503 busy` is asked for again, and the longest.
const BUSY_FIRST: Duration = Duration::from_millis(5);
const BUSY_MOST: Duration = Duration::from_millis(500);

/// Runs every case of the live phase, in the order of the module doc, each from where the one
/// before left the log.
pub fn run(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    let mut failures = released_after_caught_up(server, bounds);
    failures.extend(alive_in_a_silence(server, bounds));
    failures.extend(replaced_cursor(server, bounds));
    failures.extend(moved_project(server, bounds));
    failures.extend(slow_client_cut_off(server, bounds));
    failures
}

/// An event released after `caught_up` comes on every open stream that admits it, once, in the
/// order of the log, narrowed as a list after the same cursor is.
///
/// It opens a stream that is not narrowed and one narrowed to each project, up to eight, and
/// releases one event at a time, until a release has come on the stream that is not narrowed and
/// on a narrowed one, and a release was passed over by a narrowed one. After each release every
/// stream gives what a list narrowed alike gives after the cursor before it, and nothing more: at
/// the end every stream's next frame is a comment.
pub fn released_after_caught_up(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    Case::run(server, bounds, "released_after_caught_up", |case| {
        let mut narrowings = vec![Narrowed::all()];
        narrowings.extend(case.projects()?.into_iter().take(NARROWED_MOST));
        let mut followed = case.follow(narrowings)?;
        let (mut all, mut narrowed, mut passed_over) = (false, false, false);
        for _ in 0..STEPS_MOST {
            if !case.release(1) {
                break;
            }
            let came = case.step(&mut followed)?;
            let whole = came[0].len();
            all |= whole > 0;
            narrowed |= came[1..].iter().any(|items| !items.is_empty());
            passed_over |= came[1..].iter().any(|items| items.len() < whole);
            if all && narrowed && passed_over {
                return case.quiet(&mut followed);
            }
        }
        Err(case.cannot_show(
            "the releases brought no event that came on the stream that is not narrowed, on a narrowed one, and not on another",
        ))
    })
}

/// A silent stream gets its comment, again and again.
///
/// It opens a stream, reads it to its `caught_up`, releases nothing, and waits for three comments
/// in a row, each within [`Bounds::read_ms`].
pub fn alive_in_a_silence(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    Case::run(server, bounds, "alive_in_a_silence", |case| {
        let mut followed = case.follow(vec![Narrowed::all()])?;
        let stream = &mut followed[0].stream;
        for silence in 1..=COMMENTS {
            let bound = Bound::new(case.read);
            loop {
                match stream.next(&bound) {
                    Next::Frame(Frame::Alive) => break,
                    Next::Unknown => {}
                    Next::Frame(Frame::Event(item)) => {
                        return Err(format!(
                            "the stream gave {} while nothing was released",
                            describe(&item)
                        ));
                    }
                    Next::Frame(frame) => {
                        return Err(format!(
                            "the stream gave {} after its caught_up",
                            kind_of(&frame)
                        ));
                    }
                    Next::Stop(stop) => {
                        return Err(format!(
                            "the stream gave no comment for the silence {silence} of {COMMENTS} within {} ms, where a comment follows every silence of the server: {stop}",
                            case.bounds.read_ms
                        ));
                    }
                }
            }
        }
        Ok(())
    })
}

/// The cursor of a replaced position still reads.
///
/// It releases one event at a time, and reads after each release what came, until an id that came
/// in an earlier release of the case comes again. A list from the cursor of its earlier place then
/// gives, on what a reader that took everything up to that place keeps, what a reader of the whole
/// log keeps, with `again` on each id that the reader held; and a stream that connects again with
/// that cursor in [`LAST_EVENT_ID`] gives the same as its backlog, and no `reset`.
pub fn replaced_cursor(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    Case::run(server, bounds, "replaced_cursor", |case| {
        let (before, mut newest) = case.events(None, "")?;
        // The items that came in the releases of the case, in their order, and the place among
        // them of each id.
        let mut came: Vec<EventItem> = Vec::new();
        let mut places: BTreeMap<AnyUuid, usize> = BTreeMap::new();
        for _ in 0..STEPS_MOST {
            if !case.release(1) {
                break;
            }
            let (items, now) = case.events(Some(&newest), "")?;
            for item in items {
                let Some(id) = item.id() else {
                    continue;
                };
                if let Some(&place) = places.get(&id) {
                    let mut then = Kept::default();
                    for earlier in before.iter().chain(&came[..=place]) {
                        then.take(earlier);
                    }
                    return case.replaced_reads(came[place].cursor().as_str(), &then, id);
                }
                places.insert(id, came.len());
                came.push(item);
            }
            newest = now;
        }
        Err(case.cannot_show("no id that came in a release came again in a later one"))
    })
}

/// A narrowed stream follows a moved project.
///
/// It opens a stream narrowed to each project, up to eight, and releases one event at a time
/// until a stream gives an event of a run whose project its `caught_up` did not name: a project
/// that came under the narrowed one after the stream connected. After each release every stream
/// gives what a list narrowed alike gives after the cursor before it, and at the end every stream's
/// next frame is a comment.
pub fn moved_project(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    Case::run(server, bounds, "moved_project", |case| {
        let narrowings = case.projects()?.into_iter().take(NARROWED_MOST).collect();
        let mut followed = case.follow(narrowings)?;
        let mut runs = case.runs()?;
        for _ in 0..STEPS_MOST {
            if !case.release(1) {
                break;
            }
            let came = case.step(&mut followed)?;
            // Each stream with the run of each item that it gave, where the item names one.
            let ran: Vec<(&Followed, String)> = followed
                .iter()
                .zip(&came)
                .flat_map(|(stream, items)| {
                    items
                        .iter()
                        .filter_map(run_of)
                        .map(move |run| (stream, run))
                })
                .collect();
            if ran.iter().any(|(_, run)| !runs.contains_key(run)) {
                runs = case.runs()?;
            }
            let moved_in = ran.iter().any(|(stream, run)| {
                runs.get(run)
                    .is_some_and(|project| !stream.narrowed.contains(project))
            });
            if moved_in {
                return case.quiet(&mut followed);
            }
        }
        Err(case.cannot_show(
            "no narrowed stream gave an event of a run whose project came under the narrowed one after the stream connected",
        ))
    })
}

/// A client that takes no frame is cut off, and its cursor still holds.
///
/// It opens a stream with a receive buffer of 64 KiB, reads it to its `caught_up`, and then takes
/// nothing while it releases events until they hold [`FILLS`] bytes, and after that until the server
/// says that it cut its clients off ([`Grows::cut_off`]), or for [`Bounds::read_ms`] where the
/// server does not say it. Read again, the stream gives what its buffers held and ends: the
/// server cut it off. A new stream with the cursor of the last frame that the client took, in
/// [`LAST_EVENT_ID`], gives as its backlog what a list after that cursor gives.
pub fn slow_client_cut_off(server: &dyn Grows, bounds: Bounds) -> Vec<Failure> {
    Case::run(server, bounds, "slow_client_cut_off", |case| {
        let mut stalled = case.open(
            "",
            None,
            "the stream of the client that takes nothing",
            Some(RECEIVE_BUFFER),
        )?;
        let (_, caught_up) = stalled.opening(case.read)?;
        let mut last = caught_up.cursor.as_str().to_owned();
        let mut newest = last.clone();
        let (mut volume, mut events, mut stride) = (0_u64, 0_usize, 1_u32);
        while volume < FILLS {
            if !case.release(stride) {
                return Err(case.cannot_show(&format!(
                    "the releases held {events} events of {volume} bytes while the client took nothing, short of the {FILLS} bytes that fill the buffers between the two"
                )));
            }
            let (items, now) = case.events(Some(&newest), "")?;
            events += items.len();
            volume += items.iter().map(bytes_of).sum::<u64>();
            newest = now;
            stride = (stride * 2).min(STRIDE_MOST);
        }
        // The client takes nothing until the server cut it off, or else for the cut-off of the
        // server and half as much again.
        let told = server.cut_off();
        if !told {
            client::pause(case.read);
        }
        let (mut taken, mut bound) = (0_usize, Bound::new(case.read));
        loop {
            match stalled.next(&bound) {
                Next::Frame(Frame::Event(item)) => {
                    last = item.cursor().as_str().to_owned();
                    taken += 1;
                    bound = Bound::new(case.read);
                }
                Next::Frame(Frame::Alive) | Next::Unknown => {}
                Next::Frame(frame) => {
                    return Err(format!(
                        "{} gave {} after its caught_up",
                        stalled.what,
                        kind_of(&frame)
                    ));
                }
                Next::Stop(Stop::Ended(_)) => break,
                Next::Stop(Stop::Waited) => {
                    return Err(format!(
                        "a client that took no frame while {events} events of {volume} bytes were released, and {} after, was not cut off: read again, its stream gave {taken} events and then nothing for {} ms, and stayed open. A server cuts off a client that takes no frame for its cut-off",
                        if told {
                            "until its server said that it cut it off".to_owned()
                        } else {
                            format!("for {} ms", case.bounds.read_ms)
                        },
                        case.bounds.read_ms
                    ));
                }
                Next::Stop(stop) => {
                    return Err(format!(
                        "{} stopped after {taken} events: {stop}",
                        stalled.what
                    ));
                }
            }
        }
        drop(stalled);
        let mut again = case.open(
            "",
            Some(&last),
            "the stream from the last cursor that the cut-off client took",
            None,
        )?;
        let (backlog, _) = again.opening(case.read)?;
        let (listed, _) = case.events(Some(&last), "")?;
        if let Some(difference) = difference(&backlog, &listed) {
            return Err(format!(
                "after the cut-off, {} after the cursor {last} does not give what a list after it gives: {difference}",
                again.what
            ));
        }
        Ok(())
    })
}

/// Writes a golden log on which every case of the live phase shows its rule into `folder`, which
/// it makes where it is missing, and reads it back by the format (the module doc, The log of the
/// live phase). `bulk` events of a kind that no build knows end it, of [`BULK_BYTES`] each:
/// [`BULK`] of them let [`slow_client_cut_off`] show the cut-off, and a log with none shows every
/// other case.
pub fn write_log(folder: &Path, bulk: u32) -> Result<GoldenLog, LogError> {
    let of_seed = |file: &str, place: &str, what: &str| LogError {
        file: seed::folder().join(file),
        place: place.to_owned(),
        what: what.to_owned(),
    };
    let mut views: Value = serde_json::from_str(&seed::views_text())
        .map_err(|why| of_seed(VIEWS, "the file", &format!("it does not read: {why}")))?;
    let last = views["checkpoints"]
        .as_array()
        .and_then(|checkpoints| checkpoints.last())
        .cloned()
        .ok_or_else(|| of_seed(VIEWS, "checkpoints", "the seed log has no checkpoint"))?;
    let id_of = |list: &str, part: &str, name: &str| {
        last["views"][list]
            .as_array()
            .and_then(|views| views.iter().find(|view| view[part]["name"] == name))
            .and_then(|view| view[part]["id"].as_str())
            .map(str::to_owned)
            .ok_or_else(|| {
                of_seed(
                    VIEWS,
                    &format!("the views {list} of the last checkpoint"),
                    &format!("they hold no {part} named {name}"),
                )
            })
    };
    let books = id_of("projects", "project", "books")?;
    let trailer = id_of("runs", "run", "trailer-2")?;
    let episode = id_of("runs", "run", "ep-7")?;
    let mut events = seed::events();
    let node = events
        .first()
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .and_then(|first| first["node"].as_str().map(str::to_owned))
        .ok_or_else(|| {
            of_seed(
                EVENTS,
                "line 1",
                "the first event of the seed log names no node",
            )
        })?;
    let checkpoints = views["checkpoints"]
        .as_array_mut()
        .ok_or_else(|| of_seed(VIEWS, "checkpoints", "the seed log has no checkpoint"))?;
    // The run ep-7 of media goes on, and then clips moves under books, at a checkpoint of its own.
    events.push(made(
        1,
        61,
        &node,
        Some(&episode),
        "later.mark",
        r#"{"step":5}"#,
    ));
    let mut moved = last;
    move_clips(&mut moved["views"], &books);
    moved["after"] = events.len().into();
    moved["at"] = "2026-12-06T10:02:00.000Z".into();
    checkpoints.push(moved.clone());
    // The run trailer-2 of clips goes on, under books now.
    events.push(made(
        2,
        63,
        &node,
        Some(&trailer),
        "later.mark",
        r#"{"step":4}"#,
    ));
    moved["after"] = events.len().into();
    moved["at"] = "2026-12-06T10:04:00.000Z".into();
    checkpoints.push(moved.clone());
    if bulk > 0 {
        let data = format!(r#"{{"pad":"{}"}}"#, "p".repeat(BULK_BYTES));
        for n in 0..bulk {
            events.push(made(3 + n, 65, &node, None, "later.bulk", &data));
        }
        moved["after"] = events.len().into();
        moved["at"] = "2026-12-06T10:10:00.000Z".into();
        checkpoints.push(moved);
    }
    let written = |file: &str, why: &dyn fmt::Display| LogError {
        file: folder.join(file),
        place: "the file".to_owned(),
        what: format!("it is not written: {why}"),
    };
    std::fs::create_dir_all(folder).map_err(|why| written(EVENTS, &why))?;
    let mut text = events.join("\n");
    text.push('\n');
    std::fs::write(folder.join(EVENTS), text).map_err(|why| written(EVENTS, &why))?;
    let mut text = serde_json::to_string_pretty(&views).map_err(|why| written(VIEWS, &why))?;
    text.push('\n');
    std::fs::write(folder.join(VIEWS), text).map_err(|why| written(VIEWS, &why))?;
    GoldenLog::read(folder)
}

/// The text of an event of a kind that no build knows, as the seed log writes its own: its id made
/// from `n`, at `minute` after nine on the day of the seed log.
fn made(n: u32, minute: u32, node: &str, run: Option<&str>, kind: &str, data: &str) -> String {
    let run = run.map_or_else(|| "null".to_owned(), |run| format!("\"{run}\""));
    format!(
        r#"{{"id":"01a24b00-0000-7000-8000-{n:012x}","at":"2026-12-06T{:02}:{:02}:00.000Z","node":"{node}","source":"hook","run":{run},"agent":null,"session":null,"turn":null,"actor":null,"kind":"{kind}","version":1,"data":{data}}}"#,
        9 + minute / 60,
        minute % 60
    )
}

/// Moves the project `clips` under `books` in the views of a checkpoint: its parent, every path
/// that named it, and the order of the tree.
fn move_clips(views: &mut Value, books: &str) {
    fn rename(value: &mut Value) {
        match value {
            Value::String(text) if text == "media/clips" => *text = "books/clips".to_owned(),
            Value::Array(values) => values.iter_mut().for_each(rename),
            Value::Object(fields) => fields.values_mut().for_each(rename),
            _ => {}
        }
    }
    rename(views);
    if let Some(projects) = views["projects"].as_array_mut() {
        for view in projects.iter_mut() {
            if view["project"]["name"] == "clips" {
                view["project"]["parent"] = books.into();
            }
        }
        projects.sort_by(|one, other| {
            one["path"]
                .as_str()
                .unwrap_or_default()
                .cmp(other["path"].as_str().unwrap_or_default())
        });
    }
}

/// One case as it runs: its server, how it asks, and the bounds of the case.
struct Case<'a> {
    server: &'a dyn Grows,
    /// The address of the server, and as the client of the kit and the header `Host` name it.
    address: SocketAddr,
    host: String,
    token: String,
    bounds: Bounds,
    /// The wait of one request and of one read.
    read: Duration,
    /// The wait of the whole of a connection of a stream: the bound of the case.
    whole: Duration,
    /// What the server had released when the case started.
    start: u32,
    /// Whether a release of the case found the log at its end.
    ended: Cell<bool>,
    /// The bound of the whole case.
    spent: Bound,
}

impl<'a> Case<'a> {
    /// Runs the body of a case, and gives its failure, written after the name of the case, with
    /// every secret written `<secret>`.
    fn run(
        server: &'a dyn Grows,
        bounds: Bounds,
        name: &str,
        body: impl FnOnce(&Case<'a>) -> Result<(), String>,
    ) -> Vec<Failure> {
        let token = server.token();
        let address = server.address();
        let case = Case {
            server,
            address,
            host: address.to_string(),
            token: token.clone(),
            bounds,
            read: Duration::from_millis(bounds.read_ms.max(1)),
            whole: Duration::from_millis(bounds.case_ms.max(1)),
            start: server.released(),
            ended: Cell::new(false),
            spent: Bound::new(Duration::from_millis(bounds.case_ms)),
        };
        match body(&case) {
            Ok(()) => Vec::new(),
            Err(why) => vec![scrub(&format!("{name}: {why}"), &token)],
        }
    }

    /// Releases `more` events, and says whether the log grew.
    fn release(&self, more: u32) -> bool {
        let before = self.server.released();
        self.server.release_to(before.saturating_add(more));
        let grew = self.server.released() > before;
        if !grew {
            self.ended.set(true);
        }
        grew
    }

    /// The failure of a case whose log cannot show what it holds: `what` did not come, in the
    /// releases of the case up to the end of the log or to the most that a case takes.
    fn cannot_show(&self, what: &str) -> String {
        let (first, released) = (self.start + 1, self.server.released());
        let place = if released < first {
            format!("since the log ended at event {released}, where the case started")
        } else if self.ended.get() {
            format!("in the releases from event {first} to event {released}, where the log ended")
        } else {
            format!(
                "in the {STEPS_MOST} releases from event {first} to event {released}, the most that a case takes"
            )
        };
        format!("the log of the server cannot show this case: {what}, {place}")
    }

    /// The headers of a request of the case: the server, the token, what it accepts, and the
    /// cursor that a stream connects again with, where one is given.
    fn headers(&self, accept: &str, last: Option<&str>) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("Host", self.host.clone()),
            ("Authorization", format!("Bearer {}", self.token)),
            ("Accept", accept.to_owned()),
        ];
        if let Some(last) = last {
            headers.push((LAST_EVENT_ID, last.to_owned()));
        }
        headers
    }

    /// `GET target`, read as JSON where it is answered `200`. It is not asked once the bound of
    /// the case passed.
    fn get<T: DeserializeOwned>(&self, target: &str) -> Result<T, String> {
        if self.spent.passed() {
            return Err(format!("GET {target} was not asked: {}", Stop::Spent));
        }
        let headers = self.headers("application/json", None);
        let answer = client::ask_within(&self.host, "GET", target, &headers, b"", self.read)
            .map_err(|why| format!("GET {target}: {why}"))?;
        if answer.status != 200 {
            return Err(format!(
                "GET {target} was answered {} {}",
                answer.status,
                shown(&answer.body)
            ));
        }
        serde_json::from_slice(&answer.body)
            .map_err(|why| format!("GET {target} gave a body that does not read: {why}"))
    }

    /// The events after `after`, or from the beginning, narrowed by `query`, by pages, and the
    /// newest cursor of the log that the first page names.
    fn events(&self, after: Option<&str>, query: &str) -> Result<(Vec<EventItem>, String), String> {
        let mut items = Vec::new();
        let mut newest = None;
        let mut from = after.map(str::to_owned);
        loop {
            let mut target = format!("/v1/events?limit={PAGE}");
            if let Some(from) = &from {
                target.push_str(&format!("&after={from}"));
            }
            if !query.is_empty() {
                target.push_str(&format!("&{query}"));
            }
            let page: EventPage = self.get(&target)?;
            newest.get_or_insert_with(|| page.cursor.as_str().to_owned());
            items.extend(page.items);
            match page.next {
                Some(next) => from = Some(next.as_str().to_owned()),
                None => break,
            }
        }
        Ok((items, newest.unwrap_or_default()))
    }

    /// The newest cursor of the log.
    fn newest(&self) -> Result<String, String> {
        let page: EventPage = self.get("/v1/events?limit=1")?;
        Ok(page.cursor.as_str().to_owned())
    }

    /// A narrowing to each project, in the order of the tree.
    fn projects(&self) -> Result<Vec<Narrowed>, String> {
        let page: ProjectPage = self.get("/v1/projects")?;
        Ok(page
            .items
            .iter()
            .map(|view| Narrowed {
                what: format!("the stream narrowed to the project {}", view.path),
                query: format!("project={}", view.project.id),
            })
            .collect())
    }

    /// The project of each run, by pages.
    fn runs(&self) -> Result<BTreeMap<String, String>, String> {
        let mut runs = BTreeMap::new();
        let mut target = "/v1/runs?limit=1000".to_owned();
        loop {
            let page: RunPage = self.get(&target)?;
            for view in &page.items {
                runs.insert(view.run.id.to_string(), view.run.project.to_string());
            }
            match page.next {
                Some(next) => target = format!("/v1/runs?limit=1000&next={}", next.as_str()),
                None => return Ok(runs),
            }
        }
    }

    /// Opens the stream `GET /v1/events/live`, narrowed by `query`, from the cursor `last` where
    /// one is given, on a connection with a receive buffer of `receive` bytes where one is given,
    /// answered `200` with the content type of the stream. A stream refused as `503 busy` is asked
    /// for again (the module doc, The client), and none is asked for once the bound of the case
    /// passed.
    fn open(
        &self,
        query: &str,
        last: Option<&str>,
        what: &str,
        receive: Option<usize>,
    ) -> Result<Stream, String> {
        let target = if query.is_empty() {
            "/v1/events/live".to_owned()
        } else {
            format!("/v1/events/live?{query}")
        };
        let headers = self.headers(CONTENT_TYPE, last);
        let (mut pause, mut refused) = (BUSY_FIRST, None);
        let mut opening = loop {
            if self.spent.passed() {
                return Err(format!(
                    "GET {target} for {what} was not asked: {}",
                    Stop::Spent
                ));
            }
            let opening = self
                .connect(&target, &headers, receive)
                .map_err(|why| format!("GET {target} for {what}: {why}"))?;
            // The client of the kit asks once: the second ask after a 503 busy is this module's,
            // for a read from the first refusal by the real clock.
            if opening.status != 503 {
                break opening;
            }
            let asks_until = *refused.get_or_insert_with(|| Deadline::after(self.read));
            if asks_until.passed() {
                break opening;
            }
            drop(opening);
            process::pause(pause.min(asks_until.left()));
            pause = (pause * 2).min(BUSY_MOST);
        };
        if opening.status != 200 || !client::is_media(&opening.headers, CONTENT_TYPE) {
            let mut body = Vec::new();
            let _ = (&mut opening.reader)
                .take(REFUSAL_MOST)
                .read_to_end(&mut body);
            return Err(format!(
                "GET {target} for {what} was answered {} with the content type {:?}, where a stream is 200 with {CONTENT_TYPE}: {}",
                opening.status,
                values(&opening.headers, "content-type"),
                shown(&body)
            ));
        }
        Ok(Stream {
            what: what.to_owned(),
            reader: opening.reader,
            connection: opening.connection,
            spent: self.spent.flag(),
            stopped: None,
        })
    }

    /// Asks once for the stream `target`, and reads the head of its answer: through the client
    /// of the kit, the whole connection held to the bound of the case and each read of it after
    /// the head to a read, or on a connection of this module where a receive buffer is given.
    fn connect(
        &self,
        target: &str,
        headers: &[(&str, String)],
        receive: Option<usize>,
    ) -> io::Result<Opening> {
        let Some(receive) = receive else {
            let opened = client::open(&self.host, target, headers, self.whole)?;
            opened.connection.read_within(self.read);
            return Ok(Opening {
                status: opened.status,
                headers: opened.headers,
                reader: opened.reader,
                connection: Connection::Kit(opened.connection),
            });
        };
        let small = Small::open(self.address, target, headers, receive, self.read)?;
        let mut reader = BufReader::new(small.reader(self.spent.flag()));
        let (status, headers) = client::read_head(&mut reader)
            .map_err(|error| client::waited(error, self.read, "the head of the stream"))?;
        let reader = client::body_of(reader, &headers)?;
        Ok(Opening {
            status,
            headers,
            reader,
            connection: Connection::Small(small),
        })
    }

    /// Opens a stream for each narrowing, reads each to its `caught_up`, which names the newest
    /// cursor of the log, and gives them.
    fn follow(&self, narrowings: Vec<Narrowed>) -> Result<Vec<Followed>, String> {
        let newest = self.newest()?;
        let mut followed = Vec::new();
        for narrowed in narrowings {
            let mut stream = self.open(&narrowed.query, None, &narrowed.what, None)?;
            let (backlog, caught_up) = stream.opening(self.read)?;
            if let Some(first) = backlog.first() {
                return Err(format!(
                    "{} named no cursor and gave {} before its caught_up, though the log held nothing after {newest} when it connected",
                    narrowed.what,
                    describe(first)
                ));
            }
            if caught_up.cursor.as_str() != newest {
                return Err(format!(
                    "the caught_up of {} names the cursor {}, where the newest cursor of the log is {newest}",
                    narrowed.what,
                    caught_up.cursor.as_str()
                ));
            }
            followed.push(Followed {
                query: narrowed.query,
                narrowed: caught_up
                    .narrowed
                    .iter()
                    .flatten()
                    .map(ToString::to_string)
                    .collect(),
                stream,
                after: newest.clone(),
            });
        }
        Ok(followed)
    }

    /// Reads from each followed stream what the last release gave it, and holds it to what a list
    /// narrowed alike gives after the cursor before that release. Gives the items of each stream.
    fn step(&self, followed: &mut [Followed]) -> Result<Vec<Vec<EventItem>>, String> {
        let released = self.server.released();
        let mut came = Vec::new();
        for one in followed.iter_mut() {
            let (listed, newest) = self.events(Some(&one.after), &one.query)?;
            let (taken, stop) = one.stream.take(listed.len(), self.read);
            for (at, (given, wanted)) in taken.iter().zip(&listed).enumerate() {
                if given != wanted {
                    return Err(format!(
                        "after the release of event {released}, {} gave {} as its item {} after {}, where a list narrowed alike gives {}",
                        one.stream.what,
                        describe(given),
                        at + 1,
                        one.after,
                        describe(wanted)
                    ));
                }
            }
            if let Some(stop) = stop {
                return Err(format!(
                    "after the release of event {released}, {} gave {} of the {} items that a list narrowed alike gives after {}, and not {} within {} ms: {stop}",
                    one.stream.what,
                    taken.len(),
                    listed.len(),
                    one.after,
                    listed
                        .get(taken.len())
                        .map_or_else(|| "the next".to_owned(), describe),
                    self.bounds.read_ms
                ));
            }
            one.after = newest;
            came.push(taken);
        }
        Ok(came)
    }

    /// Holds each followed stream to have given nothing more than the lists after the releases:
    /// its next frame is a comment, after the silence that follows the last release.
    fn quiet(&self, followed: &mut [Followed]) -> Result<(), String> {
        for one in followed {
            let bound = Bound::new(self.read);
            loop {
                match one.stream.next(&bound) {
                    Next::Frame(Frame::Alive) => break,
                    Next::Unknown => {}
                    Next::Frame(Frame::Event(item)) => {
                        return Err(format!(
                            "{} gave {} after the last release of the case, which no list after {} gives: an item came twice, or one came that the stream does not admit",
                            one.stream.what,
                            describe(&item),
                            one.after
                        ));
                    }
                    Next::Frame(frame) => {
                        return Err(format!(
                            "{} gave {} after its caught_up",
                            one.stream.what,
                            kind_of(&frame)
                        ));
                    }
                    Next::Stop(stop) => {
                        return Err(format!(
                            "{} gave no comment within {} ms of silence after the last release: {stop}",
                            one.stream.what, self.bounds.read_ms
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Holds the cursor of a replaced position to read: `cursor` is the place of the id `id`
    /// before a later text took it, and `then` what a reader that took everything up to that
    /// place keeps.
    fn replaced_reads(&self, cursor: &str, then: &Kept, id: AnyUuid) -> Result<(), String> {
        let place = format!(
            "the cursor {cursor}, of the place of the event {} before a later text took its id,",
            id.0
        );
        let (listed, _) = self
            .events(Some(cursor), "")
            .map_err(|why| format!("a list after {place} did not read: {why}"))?;
        for item in &listed {
            let held = item.id().is_some_and(|id| then.holds(&id));
            if item.again() != held {
                return Err(format!(
                    "a list after {place} gives {}, whose again says {} where the reader {} the id at or before that cursor",
                    describe(item),
                    item.again(),
                    if held { "held" } else { "did not hold" }
                ));
            }
        }
        let mut follower = then.clone();
        for item in &listed {
            follower.take(item);
        }
        let (whole, _) = self.events(None, "")?;
        let mut fresh = Kept::default();
        for item in &whole {
            fresh.take(item);
        }
        if let Some(difference) = follower.difference(&fresh) {
            return Err(format!(
                "a reader that took everything up to {place} and then a list after it does not keep what a reader of the whole log keeps: {difference}"
            ));
        }
        let mut stream = self.open(
            "",
            Some(cursor),
            "the stream that connects again with the cursor of a replaced position",
            None,
        )?;
        let (backlog, _) = stream.opening(self.read)?;
        if let Some(difference) = difference(&backlog, &listed) {
            return Err(format!(
                "{} does not give as its backlog what a list after {place} gives: {difference}",
                stream.what
            ));
        }
        Ok(())
    }
}

/// A narrowing of a stream and of a list, and how a failure names its stream.
struct Narrowed {
    what: String,
    /// The parameters of the query, or nothing for the whole log.
    query: String,
}

impl Narrowed {
    /// The whole log.
    fn all() -> Self {
        Self {
            what: "the stream that is not narrowed".to_owned(),
            query: String::new(),
        }
    }
}

/// A stream that a case follows, with its narrowing.
struct Followed {
    query: String,
    /// The projects that its `caught_up` named, by id.
    narrowed: BTreeSet<String>,
    stream: Stream,
    /// The newest cursor of the log before the next release.
    after: String,
}

/// What a reader keeps of the log: each id with its item, as the item is but for `again`.
#[derive(Clone, Default, PartialEq, Eq)]
struct Kept(BTreeMap<AnyUuid, String>);

impl Kept {
    /// Takes an item in place of what it keeps of its id, and drops the id of a `left`.
    fn take(&mut self, item: &EventItem) {
        match item {
            EventItem::Left { id, .. } => {
                self.0.remove(id);
            }
            EventItem::Other { .. } => {}
            EventItem::Read { .. } | EventItem::Unread { .. } => {
                if let Some(id) = item.id() {
                    let mut value = serde_json::to_value(item).unwrap_or_default();
                    if let Some(fields) = value.as_object_mut() {
                        fields.remove("again");
                    }
                    self.0.insert(id, value.to_string());
                }
            }
        }
    }

    /// Whether it keeps the id.
    fn holds(&self, id: &AnyUuid) -> bool {
        self.0.contains_key(id)
    }

    /// The first id that it keeps otherwise than `other` does, said as a sentence.
    fn difference(&self, other: &Self) -> Option<String> {
        let ids: BTreeSet<&AnyUuid> = self.0.keys().chain(other.0.keys()).collect();
        ids.into_iter()
            .find_map(|id| match (self.0.get(id), other.0.get(id)) {
                (Some(_), None) => Some(format!(
                    "it keeps the id {}, which the whole log does not give",
                    id.0
                )),
                (None, Some(_)) => Some(format!(
                    "it misses the id {}, which the whole log gives",
                    id.0
                )),
                (Some(kept), Some(fresh)) if kept != fresh => Some(format!(
                    "it keeps the id {} as {kept}, where the whole log gives {fresh}",
                    id.0
                )),
                _ => None,
            })
    }
}

/// The first place where the items of a read differ from those of a list, said as a sentence.
fn difference(given: &[EventItem], listed: &[EventItem]) -> Option<String> {
    for (at, (one, other)) in given.iter().zip(listed).enumerate() {
        if one != other {
            return Some(format!(
                "its item {} is {} where the list gives {}",
                at + 1,
                describe(one),
                describe(other)
            ));
        }
    }
    if given.len() < listed.len() {
        return Some(format!(
            "it gives {} items and misses the {} after them, the first of which is {}",
            given.len(),
            listed.len() - given.len(),
            describe(&listed[given.len()])
        ));
    }
    if given.len() > listed.len() {
        return Some(format!(
            "it gives {} items more than the list, the first of which is {}",
            given.len() - listed.len(),
            describe(&given[listed.len()])
        ));
    }
    None
}

/// An item as a failure names it.
fn describe(item: &EventItem) -> String {
    let state = match item {
        EventItem::Read { .. } => "the event",
        EventItem::Unread { .. } => "the unread event",
        EventItem::Left { .. } => "the left of",
        EventItem::Other { .. } => "an item of a later state",
    };
    let id = item
        .id()
        .map_or_else(|| "with no id".to_owned(), |id| id.0.to_string());
    let again = if item.again() { ", again" } else { "" };
    format!(
        "{state} {id} at the cursor {}{again}",
        item.cursor().as_str()
    )
}

/// A frame as a failure names it.
fn kind_of(frame: &Frame) -> &'static str {
    match frame {
        Frame::Retry => "a retry",
        Frame::Event(_) => "an event",
        Frame::CaughtUp(_) => "a caught_up",
        Frame::Reset(_) => "a reset",
        Frame::Alive => "a comment",
    }
}

/// The run that an item names, by its id, where it names one.
fn run_of(item: &EventItem) -> Option<String> {
    match item {
        EventItem::Read { event, .. } => serde_json::from_str::<Value>(event.as_str())
            .ok()?
            .get("run")?
            .as_str()
            .map(str::to_owned),
        EventItem::Unread { unread, .. } => unread.run.map(|run| run.to_string()),
        EventItem::Left { .. } | EventItem::Other { .. } => None,
    }
}

/// The bytes of an item as it is written.
fn bytes_of(item: &EventItem) -> u64 {
    serde_json::to_string(item).map_or(0, |text| text.len() as u64)
}

/// The values of the header `name`, in any case.
fn values<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(given, _)| given.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
        .collect()
}

/// The start of a body, for a failure.
fn shown(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(&body[..body.len().min(300)]).into_owned();
    if body.len() > 300 {
        format!("{text}...")
    } else {
        text
    }
}

/// A bound of a wait that the client of the kit does not hold (the module doc, The client): one
/// frame that a case expects, or the whole case. A thread of its own marks it when it passes,
/// waiting on a condition with a timeout, and reads no clock. A reader looks at the mark before
/// each frame and before each request. Dropped, it ends its thread.
struct Bound {
    ended: Arc<(Mutex<bool>, Condvar)>,
    passed: Arc<AtomicBool>,
}

impl Bound {
    /// A bound that passes after `wait`.
    fn new(wait: Duration) -> Self {
        let ended = Arc::new((Mutex::new(false), Condvar::new()));
        let passed = Arc::new(AtomicBool::new(false));
        let (watched, mark) = (Arc::clone(&ended), Arc::clone(&passed));
        let _ = std::thread::Builder::new()
            .name("live-bound".to_owned())
            .spawn(move || {
                let (lock, changed) = &*watched;
                let held = lock.lock().unwrap_or_else(PoisonError::into_inner);
                let (held, waited) = changed
                    .wait_timeout_while(held, wait, |ended| !*ended)
                    .unwrap_or_else(PoisonError::into_inner);
                if !*held && waited.timed_out() {
                    mark.store(true, Ordering::SeqCst);
                }
            });
        Self { ended, passed }
    }

    /// Whether the bound passed.
    fn passed(&self) -> bool {
        self.passed.load(Ordering::SeqCst)
    }

    /// The mark of the bound, for a reader that looks at it before each read.
    fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.passed)
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let (lock, changed) = &*self.ended;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = true;
        changed.notify_all();
    }
}

/// Whether an error of a read says that the server reset the connection.
fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
    )
}

/// A stream as it is asked for: its status, its headers, its body through the decoding of its
/// framing, and its connection.
struct Opening {
    status: u16,
    headers: Vec<(String, String)>,
    reader: Box<dyn BufRead>,
    connection: Connection,
}

/// The connection of a stream: one of the client of the kit, or the connection of the client of
/// the cut-off ([`Small`]). Dropped before a read saw the server close it, either ends with a
/// reset.
enum Connection {
    Kit(client::Connection),
    Small(Small),
}

impl Connection {
    /// Whether a read saw the server close the connection, by an end or by a reset.
    fn closed(&self) -> bool {
        match self {
            Self::Kit(connection) => connection.closed(),
            Self::Small(small) => small.closed.load(Ordering::SeqCst),
        }
    }
}

/// The connection of the client of the cut-off, whose receive buffer is set before it connects:
/// the client of the kit sets no option of a socket (`open` in `mock_api/client.rs`), so this
/// module connects it. It keeps the rules of a connection of that client. It is the one owner of
/// its socket, which its reader holds weakly. Its reader notes the close of the server, and looks
/// at the bound of the case before each read. Dropped before a read saw the server close it, it
/// ends with a reset: the linger of its socket is set to zero before it closes.
struct Small {
    socket: Arc<TcpStream>,
    /// Set by a read that saw the server close the connection: an end or a reset.
    closed: Arc<AtomicBool>,
}

impl Small {
    /// Connects to `address` with a receive buffer of `receive` bytes, asked for before it
    /// connects so that the two sides agree on a window that it holds, and sends `GET target`
    /// with `headers` and `Connection: close`, as the client of the kit sends a request. Its
    /// connect, each write and each read wait at most `read`.
    fn open(
        address: SocketAddr,
        target: &str,
        headers: &[(&str, String)],
        receive: usize,
        read: Duration,
    ) -> io::Result<Self> {
        let socket = Socket::new(
            Domain::for_address(address),
            Type::STREAM,
            Some(Protocol::TCP),
        )?;
        socket.set_recv_buffer_size(receive)?;
        socket.connect_timeout(&address.into(), read)?;
        let small = Self {
            socket: Arc::new(TcpStream::from(socket)),
            closed: Arc::new(AtomicBool::new(false)),
        };
        small.socket.set_read_timeout(Some(read))?;
        small.socket.set_write_timeout(Some(read))?;
        let mut head = format!("GET {target} HTTP/1.1\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        (&*small.socket).write_all(head.as_bytes())?;
        Ok(small)
    }

    /// A reader of the connection, which looks at `spent`, the mark of the bound of the case,
    /// before each read.
    fn reader(&self, spent: Arc<AtomicBool>) -> SmallReader {
        SmallReader {
            socket: Arc::downgrade(&self.socket),
            closed: Arc::clone(&self.closed),
            spent,
        }
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        if !self.closed.load(Ordering::SeqCst) {
            let _ = SockRef::from(&*self.socket).set_linger(Some(Duration::ZERO));
        }
    }
}

/// The reader of a [`Small`], as `Kept` is the reader of a connection of the client of the kit: a
/// read of a connection whose case passed its bound is a wait that ran out, an error of the kind
/// `TimedOut`, and does not read the socket. A read that a signal interrupted is read again.
struct SmallReader {
    socket: Weak<TcpStream>,
    closed: Arc<AtomicBool>,
    spent: Arc<AtomicBool>,
}

impl Read for SmallReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(socket) = self.socket.upgrade() else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the connection of this reader was dropped",
            ));
        };
        loop {
            if self.spent.load(Ordering::SeqCst) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the bound of the whole case passed",
                ));
            }
            let read = (&*socket).read(buf);
            match &read {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Ok(0) if !buf.is_empty() => self.closed.store(true, Ordering::SeqCst),
                Err(error) if gone(error) => self.closed.store(true, Ordering::SeqCst),
                _ => {}
            }
            return read;
        }
    }
}

/// Why a stream gives no more frames.
#[derive(Clone, Debug)]
enum Stop {
    /// A read, or the wait for a frame, ran out.
    Waited,
    /// The bound of the whole case passed.
    Spent,
    /// The server ended the connection.
    Ended(String),
    /// A frame did not read.
    Bad(String),
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Waited => f.write_str("the wait ran out"),
            Self::Spent => f.write_str("the bound of the whole case passed"),
            Self::Ended(how) => f.write_str(how),
            Self::Bad(why) => write!(f, "a frame did not read: {why}"),
        }
    }
}

/// What the next read of a stream gives.
enum Next {
    /// A frame.
    Frame(Frame),
    /// A frame of a kind of a later revision, which a client passes over.
    Unknown,
    /// No frame, and none after it.
    Stop(Stop),
}

/// A stream that a case reads, frame by frame, with the client's `next_frame`. Dropped, it ends
/// with a reset, as its connection does.
struct Stream {
    /// How a failure names it.
    what: String,
    /// Its body, decoded by its framing.
    reader: Box<dyn BufRead>,
    connection: Connection,
    /// The mark of the bound of the case.
    spent: Arc<AtomicBool>,
    /// Why the stream gives no more frames, once it gives none.
    stopped: Option<Stop>,
}

impl Stream {
    /// The next frame, read unless the bound of the case or `bound` passed before it. A stream
    /// that stopped stays stopped: a read whose wait ran out is the last read of its connection.
    fn next(&mut self, bound: &Bound) -> Next {
        if let Some(stop) = &self.stopped {
            return Next::Stop(stop.clone());
        }
        if self.spent.load(Ordering::SeqCst) {
            return self.stop(Stop::Spent);
        }
        if bound.passed() {
            return self.stop(Stop::Waited);
        }
        match client::next_frame(&mut self.reader) {
            Ok(Some(text)) => match Frame::read(&text) {
                Ok(Some(frame)) => Next::Frame(frame),
                Ok(None) => Next::Unknown,
                Err(bad) => self.stop(Stop::Bad(bad.to_string())),
            },
            Ok(None) => self.stop(Stop::Ended("the server ended the connection".to_owned())),
            Err(error) if client::ran_out(&error) => self.stop(Stop::Waited),
            // A frame or a chunk that does not read, where the server did not end the connection
            // within it.
            Err(error)
                if error.kind() == io::ErrorKind::InvalidData && !self.connection.closed() =>
            {
                self.stop(Stop::Bad(error.to_string()))
            }
            Err(error) => self.stop(Stop::Ended(format!("the connection ended: {error}"))),
        }
    }

    fn stop(&mut self, stop: Stop) -> Next {
        self.stopped = Some(stop.clone());
        Next::Stop(stop)
    }

    /// The backlog of the stream and its `caught_up`, each frame within `read` of the one
    /// before. A `reset` in place of the backlog fails: the server did not know the cursor.
    fn opening(&mut self, read: Duration) -> Result<(Vec<EventItem>, CaughtUp), String> {
        let mut backlog = Vec::new();
        let mut bound = Bound::new(read);
        loop {
            match self.next(&bound) {
                Next::Frame(Frame::Retry | Frame::Alive) | Next::Unknown => {}
                Next::Frame(Frame::Event(item)) => {
                    backlog.push(item);
                    bound = Bound::new(read);
                }
                Next::Frame(Frame::CaughtUp(caught_up)) => return Ok((backlog, caught_up)),
                Next::Frame(Frame::Reset(reset)) => {
                    return Err(format!(
                        "{} began with a reset of the reason {:?} after {}: the server did not know its cursor",
                        self.what,
                        reset.reason,
                        if backlog.is_empty() {
                            "no event"
                        } else {
                            "events"
                        }
                    ));
                }
                Next::Stop(stop) => {
                    return Err(format!(
                        "{} gave {} events and no caught_up within {} ms a frame: {stop}",
                        self.what,
                        backlog.len(),
                        read.as_millis()
                    ));
                }
            }
        }
    }

    /// Takes `count` events, each within `read` of the one before, comments passed over, and says
    /// why it took fewer where it did.
    fn take(&mut self, count: usize, read: Duration) -> (Vec<EventItem>, Option<String>) {
        let mut taken = Vec::new();
        while taken.len() < count {
            let bound = Bound::new(read);
            loop {
                match self.next(&bound) {
                    Next::Frame(Frame::Event(item)) => {
                        taken.push(item);
                        break;
                    }
                    Next::Frame(Frame::Alive) | Next::Unknown => {}
                    Next::Frame(frame) => {
                        let why = format!("it gave {} in place of an event", kind_of(&frame));
                        return (taken, Some(why));
                    }
                    Next::Stop(stop) => return (taken, Some(stop.to_string())),
                }
            }
        }
        (taken, None)
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Shutdown, TcpListener};
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU32;
    use std::sync::mpsc::{self, RecvTimeoutError};

    use hive_api::contract::cursor::Cursor;
    use hive_api::contract::live::STREAMS_MOST;
    use hive_core::event::Stated;
    use serde_json::value::RawValue;

    use super::*;
    use crate::fake::catch;
    use crate::golden::check;
    use crate::mock_api::{Options, http};
    use crate::runner::home::Home;
    use crate::runner::server::{Mock, Server};

    /// The silence of the mock of these tests and its cut-off: short, so that no test waits the
    /// 15 or 30 seconds of the contract.
    const ALIVE: Duration = Duration::from_millis(250);
    const CUT_OFF: Duration = Duration::from_millis(1000);

    /// The bounds of the cases: the cut-off and half as much again for a read, and for a whole
    /// case far more than one takes.
    const BOUNDS: Bounds = Bounds {
        read_ms: 1500,
        case_ms: 120_000,
    };

    /// A log of [`write_log`] in a home of its own, and what its tests need to know of it.
    struct Log {
        _home: Home,
        folder: PathBuf,
        log: GoldenLog,
    }

    /// The log of the live phase, with `bulk` events of the bulk.
    fn live_log(bulk: u32) -> Log {
        let home = Home::new("live-log").expect("a home for the log");
        let folder = home.folder().join("log");
        let log = write_log(&folder, bulk)
            .unwrap_or_else(|why| panic!("the log of the live phase is written and reads: {why}"));
        Log {
            _home: home,
            folder,
            log,
        }
    }

    /// The mock on a log, held, with the short times of these tests, as `change` leaves them.
    fn mock_on(folder: &Path, change: impl FnOnce(&mut Options)) -> Mock {
        Mock::start(folder.to_owned(), |options| {
            options.hold = true;
            options.alive = ALIVE;
            options.cut_off = CUT_OFF;
            change(options);
        })
        .unwrap_or_else(|why| panic!("the mock starts: {why}"))
    }

    fn passes(failures: &[Failure], case: &str) {
        assert!(
            failures.is_empty(),
            "the case {case} of runner/live.rs fails on the mock, a server that keeps the contract:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn the_log_of_the_live_phase_passes_the_check_of_the_kit() {
        for bulk in [0, BULK] {
            let log = live_log(bulk);
            let findings = check::check(&log.log);
            assert!(
                findings.is_empty(),
                "the log of the live phase with {bulk} events of the bulk breaks rules of the kit:\n{}",
                findings.join("\n")
            );
            assert_eq!(
                log.log.len() as usize,
                seed::events().len() + 2 + bulk as usize,
                "the log is the seed log, two events after it, and its bulk"
            );
        }
    }

    #[test]
    fn an_event_released_after_caught_up_comes_once_on_every_stream() {
        let log = live_log(0);
        let mock = mock_on(&log.folder, |_| {});
        passes(
            &released_after_caught_up(&mock, BOUNDS),
            "released_after_caught_up",
        );
        assert!(mock.released() > 0, "the case released events");
    }

    #[test]
    fn a_silent_stream_gets_its_comment_again_and_again() {
        let log = live_log(0);
        let mock = mock_on(&log.folder, |_| {});
        passes(&alive_in_a_silence(&mock, BOUNDS), "alive_in_a_silence");
    }

    /// How long a case takes at the most to ask for the stream of [`alive_in_a_silence`], which it
    /// asks for first: a few reads.
    const ASKS_WITHIN: Duration = Duration::from_millis(4 * BOUNDS.read_ms);

    /// A stream refused as `503 busy` is asked for again. The test holds every place of the mock,
    /// and gives one back only once the relay between the case and the mock told it that it
    /// passed a refusal: so a case that does not ask again fails, however the threads of the test
    /// are timed.
    #[test]
    fn a_stream_refused_as_busy_is_asked_for_again() {
        let log = live_log(0);
        let (refused, told) = mpsc::channel();
        let server = Broken::tells_refusals(&log, refused);
        let mock = server.mock.address().to_string();
        let headers = [
            ("Host", mock.clone()),
            ("Authorization", format!("Bearer {}", server.token())),
            ("Accept", CONTENT_TYPE.to_owned()),
        ];
        let mut held: Vec<client::Opened> = (0..STREAMS_MOST)
            .map(|n| {
                let opened = client::open(&mock, "/v1/events/live", &headers, client::CLIENT_WAIT)
                    .unwrap_or_else(|why| panic!("the mock answers the held stream {n}: {why}"));
                assert_eq!(
                    opened.status, 200,
                    "the mock serves {STREAMS_MOST} streams at once, the held stream {n} among them"
                );
                opened
            })
            .collect();
        let (failures, refusal) = std::thread::scope(|scope| {
            let case = scope.spawn(|| alive_in_a_silence(&server, BOUNDS));
            let refusal = told.recv_timeout(ASKS_WITHIN);
            // A place is given back whether or not a refusal came, so that the case ends.
            drop(held.pop());
            (case.join().expect("the case runs to its end"), refusal)
        });
        drop(held);
        assert!(
            refusal.is_ok(),
            "the relay passed no answer 503 within {ASKS_WITHIN:?} while the test held every place of the mock: the case did not ask for its stream, or the mock did not refuse it"
        );
        passes(&failures, "alive_in_a_silence");
    }

    #[test]
    fn a_client_that_takes_nothing_is_cut_off_and_its_cursor_holds() {
        let log = live_log(BULK);
        let mock = mock_on(&log.folder, |_| {});
        passes(&slow_client_cut_off(&mock, BOUNDS), "slow_client_cut_off");
        assert!(
            mock.released() > log.log.len() - BULK,
            "the case released events of the bulk"
        );
    }

    /// The mock as a server that says when it cut its clients off, with what it had released each
    /// time that a case asked.
    struct Tells {
        mock: Mock,
        asked: mpsc::Sender<u32>,
    }

    impl Server for Tells {
        fn address(&self) -> SocketAddr {
            self.mock.address()
        }

        fn token(&self) -> String {
            self.mock.token()
        }

        fn home(&self) -> &Path {
            self.mock.home()
        }
    }

    impl Grows for Tells {
        fn released(&self) -> u32 {
            self.mock.released()
        }

        fn release_to(&self, count: u32) {
            self.mock.release_to(count);
        }

        fn cut_off(&self) -> bool {
            let _ = self.asked.send(self.mock.released());
            let within = Deadline::after(ENDS_WITHIN);
            while self.mock.api.streams() > 0 && !within.passed() {
                std::thread::yield_now();
            }
            self.mock.api.streams() == 0
        }
    }

    /// The case of the cut-off does not pause where its server says that it cut its clients off: it
    /// asks once, after its last release, and then reads. The bound of a read, for which it would
    /// pause, is an hour here, so a case that pauses does not end within the test.
    #[test]
    fn a_case_does_not_pause_where_its_server_says_that_it_cut_its_clients_off() {
        const HOUR_MS: u64 = 3_600_000;
        let log = live_log(BULK);
        let (asked, asks) = mpsc::channel();
        let server = Tells {
            mock: mock_on(&log.folder, |_| {}),
            asked,
        };
        let (gave, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let bounds = Bounds {
                read_ms: HOUR_MS,
                case_ms: HOUR_MS,
            };
            let failures = slow_client_cut_off(&server, bounds);
            let _ = gave.send((failures, server.released()));
        });
        let (failures, released) = ended
            .recv_timeout(THREAD_ENDS_WITHIN)
            .expect("the case ends, and does not pause for its read of an hour");
        passes(&failures, "slow_client_cut_off");
        assert_eq!(
            asks.try_iter().collect::<Vec<_>>(),
            [released],
            "the case asks its server once, after its last release"
        );
    }

    /// A case lists the log of the live phase with its bulk, from its start, in pages that the
    /// client reads whole: among them a page of the bulk alone, the longest page that a case lists
    /// of that log.
    #[test]
    fn a_page_that_a_case_lists_stays_within_what_the_client_reads() {
        let log = live_log(BULK);
        let mock = mock_on(&log.folder, |options| options.hold = false);
        let mut listed = Vec::new();
        let failures = Case::run(&mock, BOUNDS, "listing", |case| {
            listed = case.events(None, "")?.0;
            Ok(())
        });
        assert!(
            failures.is_empty(),
            "a case does not list the log of the live phase {PAGE} events to a page, where each page is within the {} bytes that the client of the kit reads of a body: {}",
            client::ANSWER_MOST,
            failures.join("\n")
        );
        let of_bulk = |item: &EventItem| bytes_of(item) > BULK_BYTES as u64;
        assert_eq!(
            listed.iter().filter(|item| of_bulk(item)).count(),
            BULK as usize,
            "a list of the whole log gives every event of its bulk"
        );
        let page = PAGE as usize;
        assert!(
            listed
                .chunks(page)
                .any(|items| items.len() == page && items.iter().all(of_bulk)),
            "no page of the list held {PAGE} events of the bulk alone, the longest page of this log, so the test held no page at its most"
        );
    }

    #[test]
    fn the_cursor_of_a_replaced_position_still_reads() {
        let log = live_log(0);
        let mock = mock_on(&log.folder, |_| {});
        passes(&replaced_cursor(&mock, BOUNDS), "replaced_cursor");
    }

    #[test]
    fn a_narrowed_stream_follows_a_moved_project() {
        let log = live_log(0);
        let mock = mock_on(&log.folder, |_| {});
        passes(&moved_project(&mock, BOUNDS), "moved_project");
        assert!(
            mock.released() > seed::events().len() as u32,
            "the case released past the seed log, to the move"
        );
    }

    #[test]
    fn every_case_holds_in_turn_on_one_log_that_grows() {
        let log = live_log(BULK);
        let mock = mock_on(&log.folder, |_| {});
        passes(&run(&mock, BOUNDS), "run");
    }

    #[test]
    fn a_case_fails_where_its_log_cannot_show_it() {
        // The seed log moves no project and holds a few kilobytes of events.
        for (name, case) in [
            ("moved_project", moved_project as CaseFn),
            ("slow_client_cut_off", slow_client_cut_off),
        ] {
            let mock = mock_on(&seed::folder(), |_| {});
            let failures = case(&mock, BOUNDS);
            assert!(
                failures.len() == 1 && failures[0].contains("cannot show this case"),
                "the case {name} on the seed log, which cannot show it, gave {failures:#?}, where it fails and says that its log cannot show it"
            );
        }
    }

    /// A case of this module, as a test names it.
    type CaseFn = fn(&dyn Grows, Bounds) -> Vec<Failure>;

    /// How many reads a case on a server that breaks its rule takes at the most.
    const READS_MOST: u64 = 20;

    /// How long a case on a server that breaks its rule takes at the most: twenty reads. Such a
    /// case waits for a few frames, each for a read at the most, and ends far within it, where a
    /// case whose reader misses the bound of a frame waits for the bound of the whole case.
    const ENDS_WITHIN: Duration = Duration::from_millis(READS_MOST * BOUNDS.read_ms);

    /// The bounds of a case on a server that breaks its rule: those of [`BOUNDS`], with a bound of
    /// the whole case twice [`ENDS_WITHIN`]. So a case that waits for the bound of the whole case
    /// is judged once [`ENDS_WITHIN`] passed, and still ends soon after.
    const BROKEN_BOUNDS: Bounds = Bounds {
        read_ms: BOUNDS.read_ms,
        case_ms: 2 * READS_MOST * BOUNDS.read_ms,
    };

    /// How long the thread of a case on a server that breaks its rule takes at the most to end,
    /// from its start: the bound of its case, a read under way when that bound passed, and two
    /// reads more for a request under way and for the end of its server.
    const THREAD_ENDS_WITHIN: Duration =
        Duration::from_millis(BROKEN_BOUNDS.case_ms + 3 * BROKEN_BOUNDS.read_ms);

    /// A case that runs on a server that breaks its rule, with the server, on a thread of its own:
    /// so the cases of a test run side by side, and one that does not end fails the test after
    /// [`ENDS_WITHIN`], and not after the bound of the case. The test then waits for the thread,
    /// within [`THREAD_ENDS_WITHIN`], and joins it: it leaves no thread behind, or names the one
    /// that it left.
    struct OnBroken {
        name: &'static str,
        breaks: &'static str,
        /// What the one failure of the case says after its name.
        said: &'static str,
        told: mpsc::Receiver<Vec<Failure>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl OnBroken {
        fn start(case: CaseFn, name: &'static str, broken: Broken, said: &'static str) -> Self {
            let breaks = broken.breaks;
            let (tell, told) = mpsc::channel();
            let thread = std::thread::Builder::new()
                .name(format!("broken-{name}"))
                .spawn(move || {
                    let failures = case(&broken, BROKEN_BOUNDS);
                    // The server ends before the case tells, so a thread that told has nothing
                    // left to do but to end.
                    drop(broken);
                    let _ = tell.send(failures);
                })
                .ok();
            Self {
                name,
                breaks,
                said,
                told,
                thread,
            }
        }

        /// Waits until `by` for the thread of the case to end, and joins it, or says that it is
        /// left. A thread ends by telling, or by a panic, and the channel ends with it: so a case
        /// that told before, to [`OnBroken::not_failed`], is not waited for again.
        fn end(mut self, by: Deadline) -> Option<String> {
            if let Err(RecvTimeoutError::Timeout) = self.told.recv_timeout(by.left()) {
                return Some(format!(
                    "the thread of the case {} on a server that breaks its rule ({}) did not end within {THREAD_ENDS_WITHIN:?} of its start, the bound of its case and three reads: it is left",
                    self.name, self.breaks
                ));
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            None
        }

        /// What the case gave, where it did not fail once with a failure that says `said` after
        /// its name within `wait`, and whether the wait ran out.
        fn not_failed(&self, wait: Duration) -> (Option<String>, bool) {
            let (name, breaks, said) = (self.name, self.breaks, self.said);
            let failures = match self.told.recv_timeout(wait) {
                Ok(failures) => failures,
                Err(RecvTimeoutError::Timeout) => {
                    return (
                        Some(format!(
                            "the case {name} on a server that breaks its rule ({breaks}) did not end within {ENDS_WITHIN:?}, where it waits for each frame no longer than a read of {} ms",
                            BOUNDS.read_ms
                        )),
                        true,
                    );
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return (
                        Some(format!(
                            "the case {name} on a server that breaks its rule ({breaks}) gave nothing: its thread did not start, or the case panicked"
                        )),
                        false,
                    );
                }
            };
            let failed = failures.len() == 1
                && failures[0].starts_with(&format!("{name}: "))
                && failures[0].contains(said);
            let wrong = (!failed).then(|| {
                format!(
                    "the case {name} on a server that breaks its rule ({breaks}) gave {failures:#?}, where it fails once, with a failure that says {said:?}"
                )
            });
            (wrong, false)
        }
    }

    #[test]
    fn the_live_cases_fail_on_a_server_that_breaks_each() {
        let log = live_log(0);
        let projects: BTreeMap<String, String> = log
            .log
            .views
            .checkpoints
            .last()
            .expect("a last checkpoint")
            .views
            .runs
            .iter()
            .map(|view| (view.run.id.to_string(), view.run.project.to_string()))
            .collect();
        let mut cases = vec![OnBroken::start(
            released_after_caught_up,
            "released_after_caught_up",
            Broken::relayed(&log, "a relay that drops the first live event", |_| {
                Box::new(DropFirstLive::default())
            }),
            "and not the event",
        )];
        cases.push(OnBroken::start(
            alive_in_a_silence,
            "alive_in_a_silence",
            Broken::relayed(&log, "a relay that passes one comment", |_| {
                Box::new(OneComment::default())
            }),
            "gave no comment for the silence 2 of 3",
        ));
        cases.push(OnBroken::start(
            replaced_cursor,
            "replaced_cursor",
            Broken::unknown_replaced(&log),
            "cursor_unknown",
        ));
        cases.push(OnBroken::start(
            moved_project,
            "moved_project",
            Broken::relayed(
                &log,
                "a relay that narrows by the tree of the caught_up",
                move |_| {
                    Box::new(Frozen {
                        narrowed: None,
                        projects: projects.clone(),
                    })
                },
            ),
            "and not the unread event",
        ));
        let bulk = live_log(BULK);
        cases.push(OnBroken::start(
            slow_client_cut_off,
            "slow_client_cut_off",
            Broken::keeps_its_clients(&bulk),
            "was not cut off",
        ));
        // Every case started before this deadline, so the thread of each ends by it.
        let ended_by = Deadline::after(THREAD_ENDS_WITHIN);
        // Each case has run for the whole wait once one wait ran out, since they started before
        // it: a case that has not ended by then is judged at once.
        let mut wait = ENDS_WITHIN;
        let mut wrong = Vec::new();
        for case in &cases {
            let (gave, ran_out) = case.not_failed(wait);
            if ran_out {
                wait = Duration::ZERO;
            }
            wrong.extend(gave);
        }
        for case in cases {
            wrong.extend(case.end(ended_by));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A server that breaks one rule of the live phase: the mock, behind a relay that changes what
    /// passes where one is given, and with a `release_to` that does not settle where it says so.
    struct Broken {
        breaks: &'static str,
        relay: Option<Relay>,
        mock: Mock,
        settles: bool,
        /// What the mock has released, for a relay that judges by it.
        released: Arc<AtomicU32>,
    }

    impl Broken {
        /// The mock behind a relay whose streams pass their frames through a filter that `filter`
        /// makes for each, which `breaks` names.
        fn relayed(
            log: &Log,
            breaks: &'static str,
            filter: impl Fn(&str) -> Box<dyn Filter> + Send + Sync + 'static,
        ) -> Self {
            let mock = mock_on(&log.folder, |_| {});
            let breaking = Breaking {
                filter: Box::new(filter),
                rewrite: None,
                refusals: None,
            };
            Self {
                breaks,
                relay: Some(Relay::start(mock.address(), Arc::new(breaking))),
                mock,
                settles: true,
                released: Arc::new(AtomicU32::new(0)),
            }
        }

        /// The mock behind a relay that passes everything as it comes and tells `refused` of each
        /// answer `503` that it passed, once it passed its head: it breaks no rule, and lets a test
        /// do something only once a refusal came.
        fn tells_refusals(log: &Log, refused: mpsc::Sender<()>) -> Self {
            let mock = mock_on(&log.folder, |_| {});
            let breaking = Breaking {
                filter: Box::new(|_| Box::new(Pass)),
                rewrite: None,
                refusals: Some(refused),
            };
            Self {
                breaks: "no rule: a relay that tells the test of each refusal",
                relay: Some(Relay::start(mock.address(), Arc::new(breaking))),
                mock,
                settles: true,
                released: Arc::new(AtomicU32::new(0)),
            }
        }

        /// The mock behind a relay that turns the cursor of every replaced position into one of no
        /// store, in the query and in `Last-Event-ID`, so that the mock does not know it.
        fn unknown_replaced(log: &Log) -> Self {
            let mock = mock_on(&log.folder, |_| {});
            let released = Arc::new(AtomicU32::new(0));
            let replaced = replaced_at(&log.log);
            let seen = Arc::clone(&released);
            let rewrite = move |cursor: &str| -> Option<String> {
                let position: u32 = cursor.parse::<Cursor>().ok()?.parts()?.1.parse().ok()?;
                let by = *replaced.get(&position)?;
                (by <= seen.load(Ordering::SeqCst)).then(|| "broken-unknown.0".to_owned())
            };
            let breaking = Breaking {
                filter: Box::new(|_| Box::new(Pass)),
                rewrite: Some(Box::new(rewrite)),
                refusals: None,
            };
            Self {
                breaks: "a relay that makes the cursor of a replaced position unknown",
                relay: Some(Relay::start(mock.address(), Arc::new(breaking))),
                mock,
                settles: true,
                released,
            }
        }

        /// The mock with a cut-off far past the bounds of the case, whose `release_to` does not
        /// settle, since a settle waits for the cut-off of a client that takes nothing.
        fn keeps_its_clients(log: &Log) -> Self {
            Self {
                breaks: "a server that does not cut off a client that takes nothing",
                relay: None,
                mock: mock_on(&log.folder, |options| {
                    options.cut_off = Duration::from_secs(600);
                }),
                settles: false,
                released: Arc::new(AtomicU32::new(0)),
            }
        }
    }

    impl Server for Broken {
        fn address(&self) -> SocketAddr {
            self.relay
                .as_ref()
                .map_or_else(|| self.mock.address(), |relay| relay.address)
        }

        fn token(&self) -> String {
            self.mock.token()
        }

        fn home(&self) -> &Path {
            self.mock.home()
        }
    }

    impl Grows for Broken {
        fn released(&self) -> u32 {
            self.mock.released()
        }

        fn release_to(&self, count: u32) {
            if self.settles {
                self.mock.release_to(count);
            } else {
                self.mock.api.release(count);
            }
            self.released.store(self.mock.released(), Ordering::SeqCst);
        }
    }

    /// Each position whose id a later line of the log that a store takes states, with the first
    /// such later position: a line that a store keeps out replaces nothing
    /// ([`taken`](crate::mock_api::golden::taken)).
    fn replaced_at(log: &GoldenLog) -> BTreeMap<u32, u32> {
        let taken = crate::mock_api::golden::taken(&log.texts);
        let ids: Vec<_> = log
            .texts
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a line of the log");
                Stated::of(&raw).expect("a line states its event").id
            })
            .collect();
        let mut replaced = BTreeMap::new();
        for (at, id) in ids.iter().enumerate() {
            let later = ids[at + 1..]
                .iter()
                .zip(&taken[at + 1..])
                .position(|(other, taken)| *taken && other == id);
            if let Some(later) = later {
                let position = |index: usize| u32::try_from(index + 1).expect("a short log");
                replaced.insert(position(at), position(at + 1 + later));
            }
        }
        replaced
    }

    #[test]
    fn the_relay_of_a_replaced_position_counts_only_a_line_that_a_store_takes() {
        let log = live_log(0);
        let taken = crate::mock_api::golden::taken(&log.log.texts);
        let replaced = replaced_at(&log.log);
        assert!(
            taken.contains(&false) && !replaced.is_empty(),
            "the log of the live phase holds a line that a store keeps out and a line that a store takes in the place of an earlier one, as the seed log does: {} kept out, {} replaced",
            taken.iter().filter(|taken| !**taken).count(),
            replaced.len()
        );
        for (position, by) in replaced {
            assert!(
                taken[by as usize - 1],
                "replaced_at in runner/live.rs says that line {by} replaces line {position}, where a store keeps line {by} out: a line that a store keeps out replaces nothing"
            );
        }
    }

    /// What passes a frame of a stream through a relay.
    trait Filter: Send {
        /// Whether the frame of this text passes.
        fn passes(&mut self, text: &str) -> bool;
    }

    /// Passes every frame.
    struct Pass;

    impl Filter for Pass {
        fn passes(&mut self, _: &str) -> bool {
            true
        }
    }

    /// Drops the first event after the `caught_up`, and passes every other frame.
    #[derive(Default)]
    struct DropFirstLive {
        caught_up: bool,
        dropped: bool,
    }

    impl Filter for DropFirstLive {
        fn passes(&mut self, text: &str) -> bool {
            match Frame::read(text) {
                Ok(Some(Frame::CaughtUp(_))) => self.caught_up = true,
                Ok(Some(Frame::Event(_))) if self.caught_up && !self.dropped => {
                    self.dropped = true;
                    return false;
                }
                _ => {}
            }
            true
        }
    }

    /// Passes the first comment, and no comment after it.
    #[derive(Default)]
    struct OneComment {
        passed: bool,
    }

    impl Filter for OneComment {
        fn passes(&mut self, text: &str) -> bool {
            if matches!(Frame::read(text), Ok(Some(Frame::Alive))) {
                return !std::mem::replace(&mut self.passed, true);
            }
            true
        }
    }

    /// Narrows a stream by the tree as it stood when it connected: drops each event after the
    /// `caught_up` of a narrowed stream whose run's project that `caught_up` did not name.
    struct Frozen {
        narrowed: Option<BTreeSet<String>>,
        projects: BTreeMap<String, String>,
    }

    impl Filter for Frozen {
        fn passes(&mut self, text: &str) -> bool {
            match Frame::read(text) {
                Ok(Some(Frame::CaughtUp(caught_up))) => {
                    self.narrowed = caught_up
                        .narrowed
                        .map(|projects| projects.iter().map(ToString::to_string).collect());
                }
                Ok(Some(Frame::Event(item))) => {
                    if let (Some(narrowed), Some(project)) = (
                        &self.narrowed,
                        run_of(&item).and_then(|run| self.projects.get(&run)),
                    ) {
                        return narrowed.contains(project);
                    }
                }
                _ => {}
            }
            true
        }
    }

    /// What a relay changes: the frames of each stream, through the filter that `filter` makes
    /// for its target, and each cursor of a request that `rewrite` gives another for. It tells
    /// `refusals`, where one is given, of each answer `503` that it passed.
    struct Breaking {
        filter: MakesFilter,
        rewrite: Option<Rewrites>,
        refusals: Option<mpsc::Sender<()>>,
    }

    /// What makes the filter of a stream, from the target of its request.
    type MakesFilter = Box<dyn Fn(&str) -> Box<dyn Filter> + Send + Sync>;

    /// What gives another cursor for a cursor of a request, or nothing to keep it.
    type Rewrites = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

    impl Breaking {
        /// The head of a request as it goes on to the mock: its `Host` the mock's own, and each
        /// cursor rewritten where `rewrite` says so, in `Last-Event-ID` and in the query.
        fn request(&self, head: &mut http::Head, own: SocketAddr, mock: SocketAddr) {
            for (name, value) in &mut head.headers {
                if name.eq_ignore_ascii_case("host") && *value == own.to_string() {
                    *value = mock.to_string();
                }
                if let Some(rewrite) = &self.rewrite
                    && name.eq_ignore_ascii_case(LAST_EVENT_ID)
                    && let Some(other) = rewrite(value)
                {
                    *value = other;
                }
            }
            let Some(rewrite) = &self.rewrite else {
                return;
            };
            head.target = head
                .target
                .split('&')
                .map(|pair| match pair.split_once("after=") {
                    Some((start, cursor)) => rewrite(cursor)
                        .map_or_else(|| pair.to_owned(), |other| format!("{start}after={other}")),
                    None => pair.to_owned(),
                })
                .collect::<Vec<_>>()
                .join("&");
        }
    }

    /// A relay between the client of a case and the mock, on a port of its own: it passes each
    /// request on and each answer back, as [`Breaking`] changes them. It reads the mock as the
    /// mock writes by default, with no chunks.
    struct Relay {
        address: SocketAddr,
        stopping: Arc<AtomicBool>,
        accept: Option<std::thread::JoinHandle<()>>,
    }

    impl Relay {
        fn start(mock: SocketAddr, breaking: Arc<Breaking>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the relay");
            let address = listener.local_addr().expect("the address of the relay");
            let stopping = Arc::new(AtomicBool::new(false));
            let stop = Arc::clone(&stopping);
            let accept = std::thread::spawn(move || {
                for asking in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(asking) = asking else {
                        continue;
                    };
                    let breaking = Arc::clone(&breaking);
                    let _ = std::thread::Builder::new()
                        .name("relay".to_owned())
                        .spawn(move || relay(&Arc::new(asking), address, mock, &breaking));
                }
            });
            Self {
                address,
                stopping,
                accept: Some(accept),
            }
        }
    }

    impl Drop for Relay {
        /// Wakes the accept with a connection of its own, waits for it, and ends that connection
        /// with a reset then ([`catch::wake`]).
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::SeqCst);
            let accept = self.accept.take();
            let _ = catch::wake(self.address, Duration::from_secs(10), || {
                if let Some(accept) = accept {
                    let _ = accept.join();
                }
            });
        }
    }

    /// Relays one connection, with the framing and the client of the kit: the request is read by
    /// `read_request` and sent on by `send`, the head of the answer is read by `read_head` and
    /// written back by `write_head`, and a stream passes frame by frame, as `next_frame` reads
    /// them. The end of the asking side ends the side of the mock with a reset, and the end of the
    /// mock's side ends the asking one.
    ///
    /// The thread that watches the asking side shares each socket with the relay and clones none:
    /// on Windows the clone of a socket is inherited by a process that starts meanwhile, which
    /// then holds the connection open after the relay let it go.
    fn relay(asking: &Arc<TcpStream>, own: SocketAddr, mock: SocketAddr, breaking: &Breaking) {
        let _ = asking.set_read_timeout(Some(Duration::from_secs(30)));
        let Ok(request) = http::read_request(&mut BufReader::new(&**asking)) else {
            return;
        };
        let mut head = request.head;
        breaking.request(&mut head, own, mock);
        let sent = client::send(
            &mock.to_string(),
            &head.method,
            &head.target,
            &without_connection(&head.headers),
            b"",
        );
        let Ok(upstream) = sent else {
            let _ = asking.shutdown(Shutdown::Both);
            return;
        };
        let upstream = Arc::new(upstream);
        let _ = asking.set_read_timeout(None);
        {
            let (watched, upstream) = (Arc::clone(asking), Arc::clone(&upstream));
            let _ = std::thread::Builder::new()
                .name("relay-watch".to_owned())
                .spawn(move || {
                    let _ = (&*watched).read(&mut [0; 1]);
                    let _ = SockRef::from(&*upstream).set_linger(Some(Duration::ZERO));
                    let _ = upstream.shutdown(Shutdown::Both);
                });
        }
        let mut from_mock = BufReader::new(&*upstream);
        let mut out: &TcpStream = asking;
        if let Ok((status, headers)) = client::read_head(&mut from_mock)
            && http::write_head(&mut out, status, &without_connection(&headers)).is_ok()
        {
            if status == 503
                && let Some(refusals) = &breaking.refusals
            {
                let _ = refusals.send(());
            }
            if client::is_media(&headers, CONTENT_TYPE) {
                let mut filter = (breaking.filter)(&head.target);
                while let Ok(Some(frame)) = client::next_frame(&mut from_mock) {
                    if filter.passes(&frame) && out.write_all(frame.as_bytes()).is_err() {
                        break;
                    }
                }
            } else {
                let _ = io::copy(&mut from_mock, &mut out);
            }
        }
        let _ = asking.shutdown(Shutdown::Both);
    }

    /// The headers but `Connection`, which the client and the framing of the kit each write
    /// themselves.
    fn without_connection(headers: &[(String, String)]) -> Vec<(&str, String)> {
        headers
            .iter()
            .filter(|(name, _)| !name.eq_ignore_ascii_case("connection"))
            .map(|(name, value)| (name.as_str(), value.clone()))
            .collect()
    }
}
