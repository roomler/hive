//! The daemon of a test: a turn of the driver over a store, with no hub and no keeper. It appends
//! each batch of a look and hands the store's answer to the driver, answers what a job asks
//! outside through a seam of the test, and has the book read what the store committed. The kill
//! test runs it in its child and after the restart, and the tests of the simulated clock run it
//! over a store in memory. It marks each point of [`super::points`] on its way.

use hive_core::clock::{Clock, Entropy};
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, Position, Store, StoreError, catch_up};
use hive_store::log::follow::Followers;

use super::book::Book;
use super::drive::{Answer, Ask, Driver, Pending, Runner, Stopped};
use super::points::{Point, reached};

/// What a test's daemon writes to and reads from.
pub trait Port {
    /// Appends the texts of a batch, as the keeper of the daemon does.
    fn append(&mut self, texts: Vec<String>) -> Result<Vec<Appended>, StoreError>;

    /// Has the book read what the store committed since it last read.
    fn catch_up(&mut self, book: &mut Book) -> Result<(), StoreError>;
}

/// A port over a store, which keeps the position its book has read up to.
#[derive(Debug)]
pub struct Over<S> {
    /// The store.
    pub store: S,
    at: Option<Position>,
}

impl<S: Store> Over<S> {
    /// A port over a store, whose book has read nothing yet.
    pub fn new(store: S) -> Self {
        Self { store, at: None }
    }

    /// Has the next catch-up read the store from its start, for a book made again, as a daemon
    /// that opens again does.
    pub fn read_again(&mut self) {
        self.at = None;
    }
}

impl<S: Store> Port for Over<S> {
    fn append(&mut self, texts: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.store.append(texts)
    }

    fn catch_up(&mut self, book: &mut Book) -> Result<(), StoreError> {
        self.at = catch_up(book, &self.store.reader(), self.at.as_ref())?;
        Ok(())
    }
}

/// The sources and the seam of one turn: the daemon's clock and source of randomness, and the
/// answer of the seams to each ask.
pub struct Sources<'a> {
    /// The clock of the daemon.
    pub clock: &'a dyn Clock,
    /// The source of randomness of the daemon.
    pub entropy: &'a dyn Entropy,
    /// The answer to an ask.
    pub answer: &'a dyn Fn(&Ask) -> Answer,
}

/// One turn at `now`: a look of the driver, each of its batches through the port in its order, the
/// firings that ask outside answered and written, and the book caught up.
pub fn turn(
    driver: &mut Driver,
    port: &mut dyn Port,
    book: &mut Book,
    runner: &mut dyn Runner,
    now: Timestamp,
    sources: &Sources<'_>,
) -> Result<(), Stopped> {
    let seen = Followers::new();
    let looked = driver.look(book, &seen, runner, now, (sources.clock, sources.entropy))?;
    reached(Point::Looked);
    for pending in looked.batches {
        send(driver, port, pending)?;
    }
    for outside in looked.outside {
        reached(Point::AskedOutside);
        let answer = (sources.answer)(&outside.ask);
        let pending = driver.finish(outside, answer, &seen, runner, now)?;
        reached(Point::JobDone);
        send(driver, port, pending)?;
    }
    port.catch_up(book).map_err(Stopped::Store)?;
    reached(Point::Read);
    Ok(())
}

/// Sends one batch to the store and gives the driver the store's answer, marking the points of
/// its kind on the way: a firing, or the sets and the cancels of a look.
fn send(driver: &mut Driver, port: &mut dyn Port, pending: Pending) -> Result<(), Stopped> {
    let batch = pending.batch;
    let fires = batch
        .texts
        .first()
        .is_some_and(|text| kind(text) == "timer.fired");
    let sets = !fires && !batch.sets.is_empty();
    let cancels = !fires && !batch.ends.is_empty();
    if fires {
        reached(Point::FiredSent);
    }
    if sets {
        reached(Point::SetSent);
    }
    if cancels {
        reached(Point::CancelSent);
    }
    // An answer that is no commit stops the driver here, so what follows is a commit.
    driver.written(port.append(batch.texts))?;
    if fires {
        reached(Point::FiredCommitted);
    }
    if sets {
        reached(Point::SetCommitted);
    }
    Ok(())
}

/// The kind of the event of a stored text, or nothing.
fn kind(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get("kind")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}
