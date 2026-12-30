//! The threads that read the disk for a picture.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Weak, mpsc};

use super::asked::{Answers, Own, Question, Read, Reading, made};
use super::places::State;
use super::tape::Searches;
use super::world::World;
use super::{Kept, LANES, Reads, lock};

/// How many threads wait for the next place. A thread more that is done ends.
const IDLE: usize = 2 * LANES;

/// What a thread reads.
pub(super) struct Job {
    kept: Weak<Kept>,
    world: Arc<World>,
    count: Arc<AtomicU64>,
    place: u64,
    number: u64,
    own: Own,
    /// The link that led to it or through it, where one did.
    link: Option<Own>,
    whole: Option<Reads>,
    searches: Option<Arc<dyn Searches>>,
    questions: Vec<Question>,
    /// How the thread is handed the next one. The thread keeps no way to itself, so it ends with the picture.
    next: mpsc::Sender<Job>,
}

/// The threads that wait for a place.
#[derive(Default)]
pub(super) struct Idle {
    of: Vec<mpsc::Sender<Job>>,
    /// Whether one of the others wakes whoever listens ([`super::Picture::on_answer`]), and whether there is news that
    /// it did not tell.
    is_waking: bool,
    has_news: bool,
    /// The threads that there are.
    #[cfg(test)]
    pub(super) threads: Arc<()>,
    /// Whether the system gives no thread.
    #[cfg(test)]
    pub(super) has_none: bool,
}

impl Idle {
    /// Takes a thread that is done, where not too many wait already. It ends else.
    fn takes_back(&mut self, done: Option<mpsc::Sender<Job>>) {
        if self.of.len() < IDLE {
            self.of.extend(done);
        }
    }

    /// One that waits, or a new one, or `None` where the system gives none.
    fn takes(&mut self) -> Option<mpsc::Sender<Job>> {
        if let Some(idle) = self.of.pop() {
            return Some(idle);
        }
        #[cfg(test)]
        if self.has_none {
            return None;
        }
        let (gives, jobs) = mpsc::channel::<Job>();
        #[cfg(test)]
        let counted = Arc::clone(&self.threads);
        let thread = std::thread::Builder::new().name("hive-reads".to_owned());
        let started = thread.spawn(move || {
            #[cfg(test)]
            let _counted = counted;
            while let Ok(job) = jobs.recv() {
                job.does();
            }
        });
        started.is_ok().then_some(gives)
    }
}

/// Ends a reading, also one that panicked, which brought nothing.
struct Ends {
    kept: Weak<Kept>,
    place: u64,
    number: u64,
    /// Nothing, where the reading panicked.
    read: Read,
    next: Option<mpsc::Sender<Job>>,
}

impl Drop for Ends {
    fn drop(&mut self) {
        let Some(kept) = self.kept.upgrade() else {
            return;
        };
        let now = kept.clock.now();
        let mut state = lock(&kept.state);
        let read = std::mem::take(&mut self.read);
        let is_news = state.ended(self.place, self.number, read, now);
        state.idle.has_news |= is_news;
        // Whoever is woken may take his time. So one thread tells it all, and takes no other place meanwhile.
        let wakes = state.idle.has_news && !std::mem::replace(&mut state.idle.is_waking, true);
        if !wakes {
            state.idle.takes_back(self.next.take());
        }
        kept.start(&mut state);
        drop(state);
        kept.came.notify_all();
        if wakes {
            while self.takes_news(&kept) {
                let wakes = lock(&kept.wakes).clone();
                if let Some(wakes) = wakes {
                    // One that panics is told the next news all the same.
                    let _ = catch_unwind(AssertUnwindSafe(|| wakes()));
                }
            }
        }
    }
}

impl Ends {
    /// Whether there is news to tell, which is told then. Where there is none, this thread is done.
    fn takes_news(&mut self, kept: &Kept) -> bool {
        let idle = &mut lock(&kept.state).idle;
        idle.is_waking = std::mem::take(&mut idle.has_news);
        if !idle.is_waking {
            idle.takes_back(self.next.take());
        }
        idle.is_waking
    }
}

impl Job {
    fn does(self) {
        let mut ends = Ends {
            kept: self.kept,
            place: self.place,
            number: self.number,
            read: Read::default(),
            next: None,
        };
        // A link gives its text before anything behind it is asked, so that it counts for where it leads.
        let (kept, place) = (Weak::clone(&ends.kept), self.place);
        let tells = |to: &Path| {
            let kept = kept.upgrade();
            kept.is_none_or(|kept| lock(&kept.state).leads(place, to))
        };
        let of = (&self.own, self.link.as_ref());
        let reading = Reading::new(&self.world, &self.count, of, &tells);
        let reading = reading.searching(self.searches);
        if let Some(reads) = &self.whole {
            // What was not told is asked again, and nobody waits for more.
            let _ = made(&reading, |files, places| {
                reads(self.own.folder(), files, places);
            });
        }
        let also: Vec<Question> = self.questions.iter().filter_map(Question::also).collect();
        let also = also.into_iter().filter(|one| !self.questions.contains(one));
        for question in also.chain(self.questions.iter().cloned()) {
            let _ = reading.answer(question);
        }
        ends.read = reading.ends();
        ends.next = Some(self.next);
    }
}

impl Kept {
    /// Hands the places that may be read now to the readers.
    pub(super) fn start(self: &Arc<Self>, state: &mut State) {
        let now = self.clock.now();
        while let Some(begun) = state.begins(now) {
            let is_late = (self.bounds.is_late_at_once)(begun.own.folder());
            let next = state.idle.takes();
            let (place, number) = (begun.place, begun.number);
            let handed = next.is_some_and(|next| {
                let job = Job {
                    kept: Arc::downgrade(self),
                    world: Arc::clone(&self.world),
                    count: Arc::clone(&self.count),
                    place,
                    number,
                    own: begun.own,
                    link: begun.link,
                    whole: begun.wants.whole.map(|_| Arc::clone(&self.reads)),
                    searches: lock(&self.searches).clone(),
                    questions: begun.wants.questions.into_iter().collect(),
                    next: next.clone(),
                };
                next.send(job).is_ok()
            });
            if !handed {
                state.ended(place, number, Read::default(), now);
            } else if is_late {
                state.is_late(place, now);
            }
        }
    }
}
