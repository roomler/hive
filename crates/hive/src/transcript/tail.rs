//! The live end of a conversation: one look at a file for all who view it, and what each viewer is
//! sent next.
//!
//! # The look
//!
//! While somebody views a transcript, one thread looks at it each [`EVERY`], on the timer of the
//! daemon's sources ([`Tail::look`]): it opens the file, asks its length and lets it go. Only a file
//! that grew is read, from where the last look stopped. No notice of a change is asked of the
//! system: such a notice comes late or never for a folder on a network, differs on the three systems,
//! and on Windows is not made while the writer holds the file open. A file that nobody views is not
//! looked at. The thread ends with the last viewer, and each file has its own, so a folder that does
//! not answer holds up the looks at its own files alone. A new viewer and a page are read in the few
//! places of the answers beside the lock of the hub (`daemon/served.rs`), which such a folder can
//! hold. A look that panics ends the streams of its viewers, whose clients connect again to a new one.
//!
//! # What is shared
//!
//! The lines of a look are read by the adapter, masked and written as frames once, and the newest of
//! these frames are kept, up to [`Bounds::kept`] bytes. A viewer that stands at their end takes them
//! from there, so ten viewers of one session cost one read. A viewer that fell behind them reads the
//! file at its own pace, frame by frame, as its client takes them. So it does where the vault knows
//! other values than it did when a frame was masked. No queue is kept for anybody.
//!
//! # What a look costs
//!
//! To open a file is to judge each folder over it, which costs some milliseconds. So a look starts
//! with a glance at the length of the file and at the time of its last change
//! ([`Shelf::glance`]), and goes no further where both are those of the look before it. Each
//! [`HEAD_LOOKS`] looks it goes on whatever they are. So a right that is taken from a folder is said
//! within that time while the file rests. No line is shown on the word of a glance: what is read is
//! judged at each read.
//!
//! # A file that changed
//!
//! Before it reads on, a look holds the place where the last one stopped against the file, by its
//! cursor (`cursor.rs`), and also each [`HEAD_LOOKS`] looks while the file rests. Where
//! it no longer fits, the viewers get a `transcript_reset`, `cut` where the file ends before that
//! place and `replaced` otherwise, and the stream goes on from the end of the file as it stands.
//! Lines that stood in a file while another account could write it are shown by no read
//! ([`Look::from`]). So a place before them fits no longer, and a stream that stood there is reset
//! to the end and gives none of them.
//!
//! Where there is nothing to read, the viewers get the reason once. Both the tail and each viewer
//! keep the place where they stood, and once the file can be read it is held against the file as
//! ever: a stream goes on there, or gets a `transcript_reset`, `found` where it had no place yet, and
//! then a `transcript_caught_up`. A file that the system does not open is said after
//! [`LOCKED_LOOKS`] looks in a row: a scanner that holds a file for a moment is no news.
//!
//! No item is given twice: each frame names a later place than the one before it.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError, Weak};
use std::time::Duration;

use hive_adapter::Line;
use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::{
    TranscriptCaughtUp, TranscriptFrame, TranscriptReset, TranscriptResetReason, UnreadWhy,
};
use tokio::sync::watch;

use super::Bounds;
use super::cursor::{BEFORE, cursor, place};
use super::file::{Bytes, Glance, Key, Look, Shelf, between};
use super::lines::{first, last_end};
use super::mask::Masks;
use super::page::{Reads, onward};
use super::unread;
use crate::daemon::sources::Deadline;
use crate::import::folders::Looks;

/// The time from one look at a viewed file to the next.
pub const EVERY: Duration = Duration::from_millis(250);

/// The looks from one check of a file that rests to the next: 5 seconds at [`EVERY`].
pub const HEAD_LOOKS: u32 = 20;

/// The looks in a row at which the system does not open a file before that is said: a second.
pub const LOCKED_LOOKS: u32 = 4;

/// The looks for which what was read of the accounts of the system is kept: a minute at [`EVERY`], as
/// the importer keeps it.
pub const ACCOUNT_LOOKS: u32 = 240;

/// What gives the masks as the vault stands now, or `None` where it guards values and gives no
/// matcher.
pub type Guards = Arc<dyn Fn() -> Option<Arc<Masks>> + Send + Sync>;

/// What reads a line of one transcript.
pub type Reader = Arc<dyn Fn(&[u8]) -> Option<Line> + Send + Sync>;

/// The transcripts that somebody views.
pub struct Tails {
    shelf: Arc<dyn Shelf>,
    guards: Guards,
    bounds: Bounds,
    /// The time from one look to the next, or `None` where nothing looks by itself, as in a test,
    /// which makes each look by a call.
    every: Option<Duration>,
    viewed: Mutex<HashMap<Key, Weak<Tail>>>,
    /// Whether the daemon stops: each thread of a look ends once it moves.
    stopping: watch::Sender<bool>,
}

impl Tails {
    /// The live ends of the transcripts of `shelf`, masked by what `guards` gives, each looked at
    /// once in `every` while somebody views it.
    pub fn new(
        shelf: Arc<dyn Shelf>,
        guards: Guards,
        bounds: Bounds,
        every: Option<Duration>,
    ) -> Self {
        Self {
            shelf,
            guards,
            bounds,
            every,
            viewed: Mutex::default(),
            stopping: watch::Sender::new(false),
        }
    }

    /// Ends the thread of each look.
    pub fn stop(&self) {
        self.stopping.send_replace(true);
    }

    /// A viewer of the transcript `key`, whose lines `reader` reads, that goes on after the cursor
    /// `after` or, without one, from the end of the file.
    ///
    /// # Errors
    ///
    /// The system starts no thread for the looks.
    pub fn view(
        &self,
        key: &Key,
        reader: &Reader,
        after: Option<TranscriptCursor>,
    ) -> io::Result<Viewer> {
        let tail = self.tail(key, reader)?;
        // The first viewer makes the first look, and each that comes meanwhile waits for it.
        tail.first.call_once(|| tail.look());
        Ok(Viewer::new(tail, after))
    }

    /// Waits until no thread looks at a file. It panics where one still does after a minute.
    #[cfg(test)]
    pub async fn rest(&self) {
        tokio::select! {
            () = self.stopping.closed() => {}
            () = Deadline::after(Duration::from_secs(60)) => panic!("a thread still looks"),
        }
    }

    /// Whether no thread looks at a file.
    #[cfg(test)]
    pub fn rests(&self) -> bool {
        self.stopping.receiver_count() == 0
    }

    /// How many transcripts somebody views.
    #[cfg(test)]
    pub fn viewed(&self) -> usize {
        let viewed = lock(&self.viewed);
        viewed
            .values()
            .filter(|tail| tail.strong_count() > 0)
            .count()
    }

    /// The tail of `key`, which this call makes where nobody views it.
    fn tail(&self, key: &Key, reader: &Reader) -> io::Result<Arc<Tail>> {
        let mut viewed = lock(&self.viewed);
        if let Some(tail) = viewed.get(key).and_then(Weak::upgrade)
            && !tail.failed.load(Ordering::Acquire)
        {
            return Ok(tail);
        }
        let tail = Arc::new(Tail {
            key: key.clone(),
            shelf: Arc::clone(&self.shelf),
            guards: Arc::clone(&self.guards),
            reader: Arc::clone(reader),
            bounds: self.bounds,
            state: Mutex::new(State::new()),
            first: Once::new(),
            looking: Mutex::default(),
            asked: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            moved: watch::Sender::new(0),
        });
        if let Some(every) = self.every {
            self.watch(&tail, every)?;
        }
        viewed.retain(|_, tail| tail.strong_count() > 0);
        viewed.insert(key.clone(), Arc::downgrade(&tail));
        Ok(tail)
    }

    /// Starts the thread that looks at `tail` once in `every` until nobody views it.
    fn watch(&self, tail: &Arc<Tail>, every: Duration) -> io::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let tail = Arc::downgrade(tail);
        let mut stopping = self.stopping.subscribe();
        std::thread::Builder::new()
            .name("transcript".to_owned())
            .spawn(move || {
                loop {
                    let stopped = runtime.block_on(async {
                        tokio::select! {
                            _ = stopping.wait_for(|stopping| *stopping) => true,
                            () = Deadline::after(every) => false,
                        }
                    });
                    let Some(tail) = tail.upgrade().filter(|_| !stopped) else {
                        return;
                    };
                    if !tail.looks() {
                        return;
                    }
                }
            })?;
        Ok(())
    }
}

/// One transcript that somebody views.
pub struct Tail {
    key: Key,
    shelf: Arc<dyn Shelf>,
    guards: Guards,
    reader: Reader,
    bounds: Bounds,
    state: Mutex<State>,
    /// The first look, which the first viewer makes.
    first: Once,
    /// Held for the time of a look, so that two never read at once. It is taken before the state.
    looking: Mutex<Accounts>,
    /// Whether a viewer could not read and asks to be woken by the next look.
    asked: AtomicBool,
    /// Whether a look panicked, after which none is made.
    failed: AtomicBool,
    /// Moves with each change of the state.
    moved: watch::Sender<u64>,
}

/// What the looks keep of the accounts of the system, by which the rights of the folders are judged.
#[derive(Default)]
struct Accounts {
    looks: Looks,
    /// The looks at the file since these were taken.
    used: u32,
}

/// What the looks at a transcript found.
struct State {
    /// How often what the viewers hold stopped standing.
    turn: u64,
    /// Why it did the last time.
    reason: TranscriptResetReason,
    /// Where the looks stand in the file, once one read it. It is kept while there is nothing to
    /// read.
    place: Option<Place>,
    /// Why there is nothing to read, or `None` where there is. It is never `None` without a place.
    unread: Option<UnreadWhy>,
    /// The looks in a row at which the system did not open the file.
    locked: u32,
    /// The looks since the place was last held against the file, or since the vault was asked.
    quiet: u32,
    /// What the last glance at the file found.
    seen: Option<Glance>,
}

/// Where the looks at a file stand.
struct Place {
    /// The end of the last line that was read.
    tip: u64,
    /// The cursor there.
    cursor: TranscriptCursor,
    /// Up to where no end of a line was found after that.
    sought: u64,
    /// The last bytes before that place, of the line that has no end yet.
    begun: Vec<u8>,
    /// The length of the file at the last look, or where the lines start that it left to the next.
    length: u64,
    /// The newest frames, each with where its lines start and end.
    kept: VecDeque<Kept>,
}

/// One frame that was read once for every viewer.
#[derive(Clone)]
struct Kept {
    start: u64,
    end: u64,
    /// The cursor of its end.
    cursor: TranscriptCursor,
    text: Arc<str>,
    /// The masks through which its texts went.
    masks: Arc<Masks>,
}

impl State {
    fn new() -> Self {
        Self {
            turn: 0,
            reason: TranscriptResetReason::Found,
            place: None,
            unread: Some(UnreadWhy::NotLooked),
            locked: 0,
            quiet: 0,
            seen: None,
        }
    }

    /// Where the looks stand, where there is something to read.
    fn read(&self) -> Option<&Place> {
        self.place.as_ref().filter(|_| self.unread.is_none())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a look opens the file.
enum Due {
    /// Nothing changed since the look before it.
    Not,
    /// Something changed, or was left to read.
    Changed,
    /// It is time for a whole look.
    Time,
}

/// What a look does with what stood before it.
enum Then<'a> {
    /// All stays as it is.
    Same,
    /// The file is read on: where its last whole line ends, and its length.
    On(Look<'a>, u64, u64),
    /// The file is taken up anew, for this reason.
    Anew(Look<'a>, TranscriptResetReason),
}

impl Tail {
    /// One look at the file, as the thread of the looks makes it: whether another may follow.
    fn looks(&self) -> bool {
        if catch_unwind(AssertUnwindSafe(|| self.look())).is_ok() {
            return true;
        }
        self.failed.store(true, Ordering::Release);
        self.moved.send_modify(|moved| *moved += 1);
        false
    }

    /// The place that `held` names in the file of `look`, or `None` where it fits it no longer, or lies
    /// before the lines that are shown.
    fn stands(&self, look: &Look<'_>, held: &TranscriptCursor) -> Result<Option<u64>, UnreadWhy> {
        let file = look.file.as_ref();
        let from = first(file, look.from, file.length()?, &self.bounds)?;
        place(&self.key, file, from, held)
    }

    /// One look at the file.
    pub fn look(&self) {
        let mut accounts = lock(&self.looking);
        if accounts.used >= ACCOUNT_LOOKS {
            *accounts = Accounts::default();
        }
        accounts.used += 1;
        let changed = match self.due() {
            Due::Not => false,
            Due::Changed => self.looked(&accounts.looks, false),
            Due::Time => self.looked(&accounts.looks, true),
        };
        if self.asked.swap(false, Ordering::AcqRel) || changed {
            self.moved.send_modify(|moved| *moved += 1);
        }
    }

    /// A glance at the file: whether it is opened now.
    fn due(&self) -> Due {
        let glance = self.shelf.glance(&self.key);
        let mut state = lock(&self.state);
        let same = glance.is_some() && state.seen == glance;
        state.seen = glance;
        state.quiet += 1;
        if state.quiet >= HEAD_LOOKS {
            state.quiet = 0;
            return Due::Time;
        }
        // Lines that the look before this one left are read whatever a glance finds, and a file that
        // the system did not open is tried again.
        let left = state
            .read()
            .is_some_and(|place| glance.is_none_or(|glance| place.length != glance.length));
        if same && !left && state.locked == 0 {
            Due::Not
        } else {
            Due::Changed
        }
    }

    /// One look at the file, `timely` where it is made whatever a glance found: whether it changed
    /// what stands.
    fn looked(&self, looks: &Looks, timely: bool) -> bool {
        let then = match self.then(looks, timely) {
            Ok(then) => then,
            Err(why) => return self.unread(why),
        };
        let took = match then {
            Then::Same => return false,
            Then::On(look, end, length) => self.on(&look, end, length),
            Then::Anew(look, reason) => self.anew(&look, reason).map(|()| true),
        };
        took.unwrap_or_else(|why| self.unread(why))
    }

    /// What the file asks for, by its length and by the place where the last look stopped.
    fn then<'a>(&self, looks: &'a Looks, timely: bool) -> Result<Then<'a>, UnreadWhy> {
        let look = self.shelf.open(&self.key, looks)?;
        let length = look.file.length()?;
        let mut state = lock(&self.state);
        state.locked = 0;
        let unread = state.unread;
        // What the vault does not tell is asked again after a while, and all else at once.
        if unread == Some(UnreadWhy::Unmasked) && !timely {
            return Ok(Then::Same);
        }
        let Some(stood) = &state.place else {
            return Ok(Then::Anew(look, TranscriptResetReason::Found));
        };
        let (tip, sought, held) = (stood.tip, stood.sought, stood.cursor.clone());
        let begun = stood.begun.clone();
        drop(state);
        if unread.is_some() {
            self.masks()?;
        }
        if length < tip {
            return Ok(Then::Anew(look, TranscriptResetReason::Cut));
        }
        if self.stands(&look, &held)? != Some(tip) {
            return Ok(Then::Anew(look, TranscriptResetReason::Replaced));
        }
        let file = look.file.as_ref();
        // An unfinished line that was cut, and may have been written on since, is sought from its start.
        let stands =
            sought <= length && !begun.contains(&b'\n') && begun_of(file, tip, sought)? == begun;
        let sought = if stands { sought } else { tip };
        let end = last_end(file, sought, length, &self.bounds)?.unwrap_or(tip);
        Ok(Then::On(look, end, length))
    }

    /// The masks, or why no text is given.
    fn masks(&self) -> Result<Arc<Masks>, UnreadWhy> {
        (self.guards)().ok_or(UnreadWhy::Unmasked)
    }

    /// Reads on to `end`, where the last whole line of a file of `length` bytes ends, or to where a
    /// look reads no more: whether there was a line, or there was nothing to read before.
    fn on(&self, look: &Look<'_>, end: u64, length: u64) -> Result<bool, UnreadWhy> {
        let Some(mut at) = lock(&self.state).place.as_ref().map(|place| place.tip) else {
            return Ok(false);
        };
        let from = at;
        let mut frames = Vec::new();
        if at < end {
            let masks = self.masks()?;
            while at < end && at - from < self.bounds.read {
                let Some((reached, appended)) = onward(look, self.reads(&masks), at, end)? else {
                    // It was cut while it was read, which the next look finds.
                    break;
                };
                let cursor = appended.cursor.clone();
                let text = Arc::from(TranscriptFrame::Appended(appended).text());
                frames.push(Kept {
                    start: at,
                    end: reached,
                    cursor,
                    text,
                    masks: Arc::clone(&masks),
                });
                at = reached;
            }
        }
        // Where lines are left for the next look, their ends were found and are found again.
        let sought = if at < end { at } else { length };
        let begun = begun_of(look.file.as_ref(), at, sought)?;
        let mut state = lock(&self.state);
        let changed = state.unread.take().is_some() || !frames.is_empty();
        let Some(place) = &mut state.place else {
            return Ok(false);
        };
        for kept in frames {
            place.tip = kept.end;
            place.cursor = kept.cursor.clone();
            place.kept.push_back(kept);
        }
        (place.sought, place.length, place.begun) = (sought, sought, begun);
        // What a page holds back is on no stream either, also where it was read before it was refused.
        place.kept.retain(|kept| kept.start >= look.from);
        let mut held: usize = place.kept.iter().map(|kept| kept.text.len()).sum();
        while held > self.bounds.kept && place.kept.len() > 1 {
            held -= place.kept.pop_front().map_or(0, |kept| kept.text.len());
        }
        Ok(changed)
    }

    /// Takes the file up at the end of its last whole line.
    fn anew(&self, look: &Look<'_>, reason: TranscriptResetReason) -> Result<(), UnreadWhy> {
        self.masks()?;
        let file = look.file.as_ref();
        let length = file.length()?;
        let from = first(file, look.from, length, &self.bounds)?;
        let tip = last_end(file, from, length, &self.bounds)?.unwrap_or(from);
        let cursor = cursor(&self.key, file, tip)?.ok_or(UnreadWhy::Other)?;
        let begun = begun_of(file, tip, length)?;
        let mut state = lock(&self.state);
        state.turn += 1;
        state.reason = reason;
        state.quiet = 0;
        state.unread = None;
        state.place = Some(Place {
            tip,
            cursor,
            sought: length,
            begun,
            length,
            kept: VecDeque::new(),
        });
        Ok(())
    }

    /// Notes that there is nothing to read, for the reason `why`: whether that is new.
    fn unread(&self, why: UnreadWhy) -> bool {
        let mut state = lock(&self.state);
        if why == UnreadWhy::Locked {
            state.locked += 1;
            if state.locked < LOCKED_LOOKS && state.unread.is_none() {
                return false;
            }
        } else {
            state.locked = 0;
        }
        if state.unread == Some(why) {
            return false;
        }
        state.quiet = 0;
        state.unread = Some(why);
        true
    }

    fn reads<'a>(&'a self, masks: &'a Masks) -> Reads<'a> {
        Reads {
            key: &self.key,
            read: self.reader.as_ref(),
            masks,
            bounds: &self.bounds,
        }
    }
}

/// The last bytes of the unfinished line that starts at `tip`, up to `end`, none where nothing stands
/// after `tip`.
fn begun_of(file: &dyn Bytes, tip: u64, end: u64) -> Result<Vec<u8>, UnreadWhy> {
    if end <= tip {
        return Ok(Vec::new());
    }
    let from = tip.max(end.saturating_sub(BEFORE));
    Ok(between(file, from, end)?.unwrap_or_default())
}

/// What a viewer is sent next. It holds words of a conversation, so it is printed nowhere.
#[derive(Clone, PartialEq, Eq)]
pub enum Next {
    /// This frame.
    Frame(Arc<str>),
    /// Nothing before the tail moves.
    Wait,
    /// Nothing more: no look is made any longer, and the client connects again.
    End,
}

/// One viewer of a transcript: where its client stands, and what it is sent next.
pub struct Viewer {
    tail: Arc<Tail>,
    /// Whether the client was told when to connect again, which comes first.
    greeted: bool,
    /// The turn of the tail that the client knows of.
    turn: u64,
    /// The end of what the client has.
    at: u64,
    /// The cursor there, or `None` where the client has no place yet.
    cursor: Option<TranscriptCursor>,
    /// The cursor that the client named, where nothing could be held against it yet.
    named: Option<TranscriptCursor>,
    /// Why what the client holds does not stand, where it does not and was not told.
    reset: Option<TranscriptResetReason>,
    /// Whether it was told that it has everything that stood when it came, or when the file could be
    /// read again.
    caught_up: bool,
    /// The reason that it was told last, while there is nothing to read.
    told: Option<UnreadWhy>,
    /// How often in a row it read nothing for itself, while the tail had something to read.
    tries: u32,
}

impl Viewer {
    fn new(tail: Arc<Tail>, after: Option<TranscriptCursor>) -> Self {
        let mut viewer = Self {
            greeted: false,
            turn: 0,
            at: 0,
            cursor: None,
            named: None,
            reset: None,
            caught_up: false,
            told: None,
            tries: 0,
            tail,
        };
        viewer.stand(after);
        viewer
    }

    /// Takes the place after the cursor `after`, or at the end of the file without one.
    fn stand(&mut self, after: Option<TranscriptCursor>) {
        let Some(after) = after else {
            self.at_the_end();
            return;
        };
        let looks = Looks::default();
        let found = self
            .tail
            .shelf
            .open(&self.tail.key, &looks)
            .and_then(|look| Ok((self.tail.stands(&look, &after)?, look.file.length()?)));
        match found {
            Ok((Some(at), _)) => {
                // The page may have been read after the last look, so the tail is brought up to it.
                let behind = |state: &State| state.read().is_some_and(|place| place.tip < at);
                if behind(&lock(&self.tail.state)) {
                    self.tail.look();
                }
                self.at_the_end();
                // Nothing is given while the tail reads nothing, as where the vault does not tell the
                // values, and the file may be another one by then.
                if lock(&self.tail.state).unread.is_some() {
                    self.named = Some(after);
                    return;
                }
                self.at = at;
                self.cursor = Some(after);
            }
            Ok((None, length)) => {
                self.at_the_end();
                self.reset = Some(gone(&after, length));
            }
            // The tail finds the same and says why.
            Err(_) => self.named = Some(after),
        }
    }

    /// Takes the place at the end of what the tail read.
    fn at_the_end(&mut self) {
        let state = lock(&self.tail.state);
        self.turn = state.turn;
        if let Some(place) = state.read() {
            self.at = place.tip;
            self.cursor = Some(place.cursor.clone());
        }
    }

    /// One look of the tail, as its thread makes it.
    #[cfg(test)]
    pub fn look(&self) {
        self.tail.looks();
    }

    /// How many frames the tail keeps.
    #[cfg(test)]
    pub fn kept(&self) -> usize {
        let state = lock(&self.tail.state);
        state.read().map_or(0, |place| place.kept.len())
    }

    /// A watch that moves when there may be more to send.
    pub fn watch(&self) -> watch::Receiver<u64> {
        self.tail.moved.subscribe()
    }

    /// What the client is sent next. It may read the file, so it is called where a thread may
    /// block.
    pub fn gives(&mut self) -> Next {
        if !self.greeted {
            self.greeted = true;
            return frame(&TranscriptFrame::Retry);
        }
        let tail = Arc::clone(&self.tail);
        if tail.failed.load(Ordering::Acquire) {
            return Next::End;
        }
        if lock(&tail.state).unread.is_none()
            && let Some(named) = self.named.take()
        {
            self.stand(Some(named));
            if self.named.is_some() {
                // The file went again. The next look of the tail says so, and wakes this viewer
                // whatever it finds.
                tail.asked.store(true, Ordering::Release);
                return Next::Wait;
            }
        }
        let (tip, cursor, kept, was) = {
            let state = lock(&tail.state);
            if let Some(why) = state.unread {
                if self.told == Some(why) {
                    return Next::Wait;
                }
                self.told = Some(why);
                self.tries = 0;
                return frame(&TranscriptFrame::Unread(unread::says(why)));
            }
            let Some(place) = state.read() else {
                return Next::Wait;
            };
            let was = self.told.take();
            if was.is_some() {
                self.caught_up = false;
            }
            let reset = if self.turn != state.turn && self.cursor.is_some() {
                Some(state.reason)
            } else {
                let none = self.cursor.is_none();
                self.reset
                    .take()
                    .or(none.then_some(TranscriptResetReason::Found))
            };
            if let Some(reason) = reset {
                self.reset = None;
                self.turn = state.turn;
                self.at = place.tip;
                self.cursor = Some(place.cursor.clone());
                return frame(&TranscriptFrame::Reset(TranscriptReset {
                    reason,
                    cursor: place.cursor.clone(),
                }));
            }
            if self.at == place.tip {
                if self.caught_up {
                    return Next::Wait;
                }
                self.caught_up = true;
                return frame(&TranscriptFrame::CaughtUp(TranscriptCaughtUp {
                    cursor: place.cursor.clone(),
                }));
            }
            if self.at > place.tip {
                drop(state);
                return self.ahead(was);
            }
            let kept = place.kept.iter().find(|kept| kept.start == self.at);
            (place.tip, self.cursor.clone(), kept.cloned(), was)
        };
        if let Some(kept) = kept
            && let Ok(masks) = tail.masks()
            && Masks::same(&kept.masks, &masks)
        {
            self.at = kept.end;
            self.cursor = Some(kept.cursor);
            return Next::Frame(kept.text);
        }
        self.behind(tip, cursor.as_ref(), was)
    }

    /// The client read further than the tail, which reads on at its next look. Where the file was cut
    /// before that look came as far, the tail stands and what the client holds does not, so its place
    /// is held against the file here, at each look until the tail is there.
    fn ahead(&mut self, was: Option<UnreadWhy>) -> Next {
        let tail = Arc::clone(&self.tail);
        if let Some(held) = self.cursor.clone() {
            let looks = Looks::default();
            let stands = tail
                .shelf
                .open(&tail.key, &looks)
                .and_then(|look| Ok((tail.stands(&look, &held)?, look.file.length()?)));
            if let Ok((None, length)) = stands {
                self.reset = Some(gone(&held, length));
                return self.gives();
            }
        }
        self.told = was;
        tail.asked.store(true, Ordering::Release);
        Next::Wait
    }

    /// Reads the file for this viewer alone, from where its client stands towards `tip`, where the
    /// tail stands. The cursor of its client, where it knows it, is held against the file first.
    /// `was` is why there was nothing to read, where the client was told so last.
    fn behind(
        &mut self,
        tip: u64,
        held: Option<&TranscriptCursor>,
        was: Option<UnreadWhy>,
    ) -> Next {
        let tail = Arc::clone(&self.tail);
        let tries = self.tries;
        self.tries += 1;
        // What the vault does not tell is asked again after a while.
        if was == Some(UnreadWhy::Unmasked) && !tries.is_multiple_of(HEAD_LOOKS) {
            self.told = was;
            tail.asked.store(true, Ordering::Release);
            return Next::Wait;
        }
        let read = || -> Result<Option<_>, UnreadWhy> {
            let masks = tail.masks()?;
            let looks = Looks::default();
            let look = tail.shelf.open(&tail.key, &looks)?;
            if let Some(held) = held
                && tail.stands(&look, held)? != Some(self.at)
            {
                return Ok(None);
            }
            onward(&look, tail.reads(&masks), self.at, tip)
        };
        match read() {
            Ok(Some((reached, appended))) => {
                self.tries = 0;
                self.at = reached;
                self.cursor = Some(appended.cursor.clone());
                frame(&TranscriptFrame::Appended(appended))
            }
            // The file changed. The next look of the tail says how, and wakes this viewer whatever it
            // finds. Where the tail finds nothing changed at its own place, what this client holds
            // still does not stand.
            Ok(None) => {
                self.reset = Some(TranscriptResetReason::Replaced);
                tail.asked.store(true, Ordering::Release);
                Next::Wait
            }
            // The tail may rest at a file that does not grow, and then says nothing of it.
            Err(why) => {
                tail.asked.store(true, Ordering::Release);
                if was == Some(why) || (why == UnreadWhy::Locked && self.tries < LOCKED_LOOKS) {
                    self.told = was;
                    return Next::Wait;
                }
                self.told = Some(why);
                frame(&TranscriptFrame::Unread(unread::says(why)))
            }
        }
    }
}

/// Why the cursor `held` does not stand in a file of `length` bytes.
fn gone(held: &TranscriptCursor, length: u64) -> TranscriptResetReason {
    if offset(held).is_some_and(|at| at > length) {
        TranscriptResetReason::Cut
    } else {
        TranscriptResetReason::Replaced
    }
}

/// The offset that a cursor names.
fn offset(cursor: &TranscriptCursor) -> Option<u64> {
    cursor.as_str().split_once('.')?.0.parse().ok()
}

fn frame(frame: &TranscriptFrame) -> Next {
    Next::Frame(Arc::from(frame.text()))
}
