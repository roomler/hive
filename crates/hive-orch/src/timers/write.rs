//! The texts of the events of the timers, made for the store to append.
//!
//! The ids of a `timer.set` that a look makes, and of a cancel, are drawn from the daemon's
//! clock and source. The ids of the events of a firing, its `timer.fired` and the next `timer.set`
//! of its job, are drawn from a clock that stands at the time the timer was due and from the
//! seeded source of [`super::seed`], in the order they stand in the batch, so a firing made again
//! makes the same ids and the store keeps it once. The texts of the job's own events stand
//! between the two, as the job made them. The `at` of each event is the time of the batch.

use core::fmt;

use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::id::NodeId;
use hive_core::time::Timestamp;

use super::plan::{Firing, Wish};
use super::record::{CancelWhy, Cancelled, Fired, JobName, Place, Set, TimerId, TimerOutcome};
use super::seed::{DueClock, FiringEntropy};

/// What the events of a node are made with: its id, and the time of the batch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Writing {
    /// The node that writes.
    pub node: NodeId,
    /// The `at` of each event of the batch.
    pub at: Timestamp,
}

/// The texts of one batch in its order, with the timers that it sets and those that it ends.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Batch {
    /// The texts, each one event.
    pub texts: Vec<String>,
    /// The timers the batch sets, each with its job, its place and its key.
    pub sets: Vec<(TimerId, JobName, Wish)>,
    /// The timers the batch fires or cancels.
    pub ends: Vec<TimerId>,
}

/// Why the text of an event was not made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotMade {
    /// The source of randomness gave nothing.
    NoEntropy,
    /// The fields break a rule of the event, as a place with a gap in its tree does: a fault of
    /// the job that wished it.
    Event(EventError),
    /// The event did not write as text: a fault of this build.
    Text(String),
}

impl From<NoEntropy> for NotMade {
    fn from(_: NoEntropy) -> Self {
        Self::NoEntropy
    }
}

impl fmt::Display for NotMade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEntropy => f.write_str("the source of randomness gave nothing"),
            Self::Event(error) => write!(f, "the event breaks a rule: {error}"),
            Self::Text(error) => write!(f, "the event does not write as text: {error}"),
        }
    }
}

/// The text of an event of a timer at a place, with its id drawn from `clock` and `entropy`.
fn text(
    writing: Writing,
    place: Place,
    data: Data,
    clock: &dyn Clock,
    entropy: &dyn Entropy,
) -> Result<String, NotMade> {
    let event = Event::new(EventFields {
        id: draw(clock, entropy)?.id(EventId::new),
        at: writing.at,
        node: writing.node,
        source: Source::Hive,
        run: place.run,
        agent: place.agent,
        session: place.session,
        turn: None,
        actor: None,
        data,
    })
    .map_err(NotMade::Event)?;
    serde_json::to_string(&event).map_err(|error| NotMade::Text(error.to_string()))
}

/// The id and the text of a `timer.set` of a job: the id of the timer is drawn first, then the id
/// of the event.
pub fn set(
    writing: Writing,
    job: &JobName,
    wish: &Wish,
    clock: &dyn Clock,
    entropy: &dyn Entropy,
) -> Result<(TimerId, String), NotMade> {
    let timer = draw(clock, entropy)?.id(TimerId::new);
    let data = Data::TimerSet(Set {
        timer,
        job: job.clone(),
        key: wish.key.clone(),
        due: wish.due,
    });
    Ok((timer, text(writing, wish.place, data, clock, entropy)?))
}

/// The text of a `timer.cancelled`.
pub fn cancelled(
    writing: Writing,
    (timer, job, place): (TimerId, &JobName, Place),
    why: CancelWhy,
    clock: &dyn Clock,
    entropy: &dyn Entropy,
) -> Result<String, NotMade> {
    let data = Data::TimerCancelled(Cancelled {
        timer,
        job: job.clone(),
        why,
    });
    text(writing, place, data, clock, entropy)
}

/// The batch of a firing whose job began at `began` and ended with `outcome` and the texts
/// `texts`: its `timer.fired`, the texts, and the `timer.set` of the job's next time where it has
/// one, which stands at the installation with no key. Every id is drawn from the firing's own
/// sources, in that order.
pub fn firing(
    writing: Writing,
    firing: &Firing,
    began: Timestamp,
    (outcome, texts): (TimerOutcome, Vec<String>),
    next: Option<Timestamp>,
) -> Result<Batch, NotMade> {
    let (clock, entropy) = (
        DueClock(firing.due),
        FiringEntropy::of(firing.timer, firing.due),
    );
    let fired = Data::TimerFired(Fired {
        timer: firing.timer,
        job: firing.job.clone(),
        due: firing.due,
        began,
        late: firing.late,
        outcome,
    });
    let mut batch = Batch {
        texts: vec![text(writing, firing.place, fired, &clock, &entropy)?],
        sets: Vec::new(),
        ends: vec![firing.timer],
    };
    batch.texts.extend(texts);
    if let Some(due) = next {
        let wish = Wish {
            place: Place::default(),
            key: None,
            due,
        };
        let (timer, set) = set(writing, &firing.job, &wish, &clock, &entropy)?;
        batch.texts.push(set);
        batch.sets.push((timer, firing.job.clone(), wish));
    }
    Ok(batch)
}
