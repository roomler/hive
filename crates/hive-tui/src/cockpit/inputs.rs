//! The one channel on which everything comes to the cockpit ([`super::drive`]).
//!
//! A key, a new size, the answers of a load and of a call come in the order in which they were
//! sent, each as it is. The stream comes folded: the thread of a connection folds its frames into
//! the one [`News`] that waits, and wakes the cockpit only where none waited. So a burst of frames,
//! however long, holds one news and wakes the drawing once, a sign of life folds to nothing and
//! wakes nobody, and a drawing that is held up, as by a stalled terminal, holds no frame of the
//! stream: what waits for it is bounded (the module doc of [`crate::live`]).
//!
//! The news carries the number of its connection ([`Connection`]). The end of a connection is
//! folded into its news, after its frames, so that it never comes before them. A news of a later
//! connection takes the place of one of an earlier connection that waits, which the cockpit gave
//! up, and what an earlier connection sends while a later one's news waits is passed over: the
//! cockpit takes only what is of the connection that it follows now.

use std::sync::mpsc::{self, Receiver, RecvError, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{Connection, Ended, Input};
use crate::live::{Got, News};

/// A channel of the cockpit's inputs: the post on which the threads send, which is cloned for each,
/// and the inputs on which [`super::drive`] waits.
pub fn channel() -> (Post, Inputs) {
    let (sender, receiver) = mpsc::channel();
    let slot = Arc::new(Mutex::new(None));
    (
        Post {
            sender,
            slot: Arc::clone(&slot),
        },
        Inputs { receiver, slot },
    )
}

/// What wakes the cockpit: an input, or the news that waits in the slot.
enum Wake {
    Input(Input),
    News,
}

/// The news of a connection of the stream that waits for the cockpit, where some does.
type Slot = Arc<Mutex<Option<(Connection, News)>>>;

/// The side of the channel that sends.
#[derive(Clone)]
pub struct Post {
    sender: Sender<Wake>,
    slot: Slot,
}

/// The cockpit is gone, and takes nothing more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

impl Post {
    /// Sends an input, after those sent before it.
    pub fn send(&self, input: Input) -> Result<(), Gone> {
        self.sender.send(Wake::Input(input)).map_err(|_| Gone)
    }

    /// Folds frames of the connection into the news that waits, and wakes the cockpit where none
    /// waited and they hold something for it.
    pub fn frames(
        &self,
        connection: Connection,
        frames: impl IntoIterator<Item = impl Into<Got>>,
    ) -> Result<(), Gone> {
        self.fold(connection, |news| {
            for frame in frames {
                news.take(frame);
            }
        })
    }

    /// Folds the end of the connection into the news that waits, after its frames.
    pub fn ended(&self, connection: Connection, how: Ended) -> Result<(), Gone> {
        self.fold(connection, |news| news.ended = Some(how))
    }

    fn fold(&self, connection: Connection, fold: impl FnOnce(&mut News)) -> Result<(), Gone> {
        let wake = {
            let mut slot = lock(&self.slot);
            let waited = slot.is_some();
            match slot.as_mut() {
                // Of a connection before the one whose news waits: given up.
                Some((waiting, _)) if *waiting > connection => return Ok(()),
                Some((waiting, news)) if *waiting == connection => fold(news),
                _ => {
                    let mut news = News::default();
                    fold(&mut news);
                    if waited || !news.is_empty() {
                        *slot = Some((connection, news));
                    }
                }
            }
            !waited && slot.is_some()
        };
        if wake {
            self.sender.send(Wake::News).map_err(|_| Gone)?;
        }
        Ok(())
    }
}

/// The side of the channel that [`super::drive`] waits on.
pub struct Inputs {
    receiver: Receiver<Wake>,
    slot: Slot,
}

impl Inputs {
    /// The next input, waiting for it; an error once every post is gone.
    pub fn recv(&self) -> Result<Input, RecvError> {
        loop {
            if let Some(input) = self.open(self.receiver.recv()?) {
                return Ok(input);
            }
        }
    }

    /// The next input, waiting for it at most `wait`.
    pub fn recv_timeout(&self, wait: Duration) -> Result<Input, RecvTimeoutError> {
        loop {
            if let Some(input) = self.open(self.receiver.recv_timeout(wait)?) {
                return Ok(input);
            }
        }
    }

    /// The next input where one waits.
    pub fn try_recv(&self) -> Result<Input, TryRecvError> {
        loop {
            if let Some(input) = self.open(self.receiver.try_recv()?) {
                return Ok(input);
            }
        }
    }

    /// The input of a wake: the input itself, or the news, which the slot then no longer holds.
    fn open(&self, wake: Wake) -> Option<Input> {
        match wake {
            Wake::Input(input) => Some(input),
            Wake::News => lock(&self.slot)
                .take()
                .map(|(connection, news)| Input::Stream(connection, news)),
        }
    }
}

/// The slot, also after a thread panicked while it held it: a news is whole after every step.
fn lock(slot: &Slot) -> MutexGuard<'_, Option<(Connection, News)>> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use hive_api::contract::cursor::Cursor;
    use hive_api::contract::live::{CaughtUp, EventItem, Frame};
    use hive_core::event::Event;
    use hive_core::id::RunId;
    use hive_core::strategy::examples;

    use super::*;
    use crate::view::keys::Key;

    /// The connection of most of these tests.
    const ONE: Connection = Connection(1);

    /// When the keys of these tests were read.
    fn read() -> hive_core::time::Timestamp {
        "2026-12-06T10:00:00.000Z".parse().expect("a time")
    }

    fn cursor(n: u32) -> Cursor {
        Cursor::of("store", &n.to_string()).expect("a cursor of the grammar")
    }

    /// An example of `hive-core` of an event of a run.
    fn example() -> Event {
        examples()
            .into_iter()
            .find(|event| event.run.is_some())
            .expect("an example of an event of a run")
    }

    /// The same event of another run, the one numbered `run`.
    fn of_run(example: &Event, run: u8) -> Event {
        let mut fields = example.clone().into_fields();
        fields.run = Some(RunId::new(
            "2026-12-06T10:00:00.000Z".parse().expect("a time"),
            [run; 10],
        ));
        Event::new(fields).expect("an event of another run")
    }

    /// The frame of `event` at the cursor `n`.
    fn event(n: u32, event: &Event) -> Frame {
        let text = serde_json::value::to_raw_value(event).expect("an event is written");
        let (item, _) = EventItem::of(cursor(n), text, false).expect("an item");
        Frame::Event(item)
    }

    /// Every input that waits now.
    fn waiting(inputs: &Inputs) -> Vec<Input> {
        let mut all = Vec::new();
        while let Ok(input) = inputs.try_recv() {
            all.push(input);
        }
        all
    }

    /// How many wakes wait on the channel, each of which would wake the drawing: they are taken,
    /// and the news stays in the slot.
    fn wakes(inputs: &Inputs) -> usize {
        let mut wakes = 0;
        while inputs.receiver.try_recv().is_ok() {
            wakes += 1;
        }
        wakes
    }

    fn news(input: &Input) -> Option<&News> {
        match input {
            Input::Stream(_, news) => Some(news),
            _ => None,
        }
    }

    #[test]
    fn a_burst_of_frames_holds_one_news_and_wakes_the_drawing_once() {
        let (post, inputs) = channel();
        let example = example();
        let poster = std::thread::spawn(move || {
            post.frames(ONE, [Frame::Retry]).expect("the cockpit takes");
            // Ten thousand events, in reads of a hundred frames, while the drawing takes nothing.
            for read in 0..100_u32 {
                let frames: Vec<Frame> = (0..100)
                    .map(|n| event(read * 100 + n + 1, &example))
                    .chain([Frame::Alive])
                    .collect();
                post.frames(ONE, frames).expect("the cockpit takes");
            }
            post.frames(
                ONE,
                [Frame::CaughtUp(CaughtUp {
                    cursor: cursor(20_000),
                    narrowed: None,
                })],
            )
            .expect("the cockpit takes");
            post.ended(ONE, Ended::Closed).expect("the cockpit takes");
        });
        poster.join().expect("the poster ends");
        assert_eq!(wakes(&inputs), 1, "one wake for the burst");
        let (connection, news) = lock(&inputs.slot).take().expect("the news of the stream");
        assert_eq!(connection, ONE);
        assert!(news.opened && news.stale.lists && !news.stale.all);
        assert_eq!(
            news.stale.runs.len(),
            1,
            "the one run that every event names"
        );
        assert_eq!(news.position.last(), Some(&cursor(20_000)));
        assert_eq!(news.ended, Some(Ended::Closed), "the end, after the frames");
    }

    #[test]
    fn a_sign_of_life_wakes_nobody() {
        let (post, inputs) = channel();
        for _ in 0..1_000 {
            post.frames(ONE, [Frame::Alive]).expect("the cockpit takes");
        }
        assert_eq!(wakes(&inputs), 0, "nothing wakes the drawing");
        assert!(lock(&inputs.slot).is_none(), "and nothing waits");
        post.frames(ONE, [Frame::Alive, Frame::Retry])
            .expect("the cockpit takes");
        let came = waiting(&inputs);
        assert_eq!(came.len(), 1);
        assert!(news(&came[0]).is_some_and(|news| news.opened));
    }

    #[test]
    fn a_burst_of_many_runs_holds_at_most_its_bound_and_makes_everything_stale() {
        let most = u8::try_from(crate::live::RUNS_MOST).expect("a small bound");
        let example = example();
        let event_of_run = |n: u32, run: u8| event(n, &of_run(&example, run));
        let mut news = News::default();
        for run in 0..most {
            news.take(event_of_run(u32::from(run) + 1, run));
        }
        assert_eq!(news.stale.runs.len(), crate::live::RUNS_MOST);
        assert!(!news.stale.all, "up to the bound each run is marked");
        let mut more = News::default();
        more.take(event_of_run(1_000, most));
        let mut folded = news.clone();
        folded.add(more);
        assert!(
            folded.stale.all && folded.stale.runs.is_empty(),
            "one run more than the bound makes everything stale and keeps no run"
        );
        news.take(event_of_run(1_001, most));
        assert!(
            news.stale.all && news.stale.runs.is_empty(),
            "so does a frame"
        );
        news.take(event_of_run(1_002, most + 1));
        assert!(news.stale.runs.is_empty(), "and no run is kept after it");
        assert_eq!(news.position.last(), Some(&cursor(1_002)));
    }

    #[test]
    fn inputs_come_in_their_order_and_a_news_after_a_take_wakes_again() {
        let (post, inputs) = channel();
        let example = example();
        let event = |n: u32| event(n, &example);
        post.send(Input::Key(Key::Char('j'), read()))
            .expect("taken");
        post.frames(ONE, [Frame::Retry]).expect("taken");
        post.send(Input::Key(Key::Char('k'), read()))
            .expect("taken");
        post.frames(ONE, [event(2)]).expect("taken");
        let came = waiting(&inputs);
        assert_eq!(came.len(), 3, "j, the news, k");
        assert!(matches!(came[0], Input::Key(Key::Char('j'), _)));
        let first = news(&came[1]).expect("the news");
        assert!(
            first.opened && first.stale.lists,
            "both frames, in one news"
        );
        assert!(matches!(came[2], Input::Key(Key::Char('k'), _)));
        post.frames(ONE, [event(3)]).expect("taken");
        let came = waiting(&inputs);
        assert_eq!(came.len(), 1, "a news after the take wakes again");
        assert_eq!(
            news(&came[0]).and_then(|news| news.position.last()),
            Some(&cursor(3))
        );
        drop(inputs);
        assert_eq!(post.send(Input::Key(Key::Char('q'), read())), Err(Gone));
        assert_eq!(post.frames(ONE, [event(4)]), Err(Gone));
    }

    #[test]
    fn a_later_connection_takes_the_place_of_an_earlier_one_and_each_news_carries_its_number() {
        let caught_up = |n: u32| {
            Frame::CaughtUp(CaughtUp {
                cursor: cursor(n),
                narrowed: None,
            })
        };
        let (post, inputs) = channel();
        post.frames(ONE, [Frame::Retry]).expect("taken");
        post.frames(Connection(2), [Frame::Retry]).expect("taken");
        // The first connection, given up, sends while the second's news waits.
        post.frames(ONE, [caught_up(5)]).expect("taken");
        post.ended(ONE, Ended::Closed).expect("taken");
        let came = waiting(&inputs);
        assert_eq!(came.len(), 1, "one news");
        let Input::Stream(connection, news) = &came[0] else {
            panic!("the news of the stream")
        };
        assert_eq!(*connection, Connection(2));
        assert!(
            news.opened && news.position.last().is_none() && news.ended.is_none(),
            "nothing of the first: {news:?}"
        );
        // With no news waiting, what the first sends comes with its own number.
        post.frames(ONE, [caught_up(6)]).expect("taken");
        let came = waiting(&inputs);
        assert!(
            matches!(came[..], [Input::Stream(Connection(1), _)]),
            "the number of the first connection"
        );
    }
}
