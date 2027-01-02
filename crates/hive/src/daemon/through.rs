//! What the texts of one job of the hub pass on their way into the log, and what the job reads of
//! an input: the values that the sanitizer of the home knows (B30, `crate::sanitizer`).
//!
//! **Every event passes one door.** The ingest gives each event to [`JobDoor`]
//! (`hive_store::ingest::door::Door`), and a job that appends without the ingest, that of a timer, of
//! a shadow decision, of a command and of a part, holds no writer but [`Appends`], which gives each
//! text to the same door. A job looks at the vault once, at its first text.
//!
//! **The events are checked by the values of the job, and not by those of the reading of its input.** A
//! job waits behind others, and a value may come into the vault meanwhile. So the door asks again what is
//! known, which never waits. What stays of the reading is what it gave away: a name that the adapter cut
//! in such a value holds a part of it, which nothing finds any more, and so does a line that the daemon
//! says of that input. Where the sanitizer was closed at the reading, `secret.passed` says so, also where
//! it is open at the job.
//!
//! **An input is masked before its adapter reads it** ([`JobDoor::input`]), since an adapter cuts a
//! long name, and no matcher finds a value in half of it. That of a hook, and what a part hands of a
//! transcript, is masked before the hub is asked ([`AsRead`]), with no lock held and off the writer of
//! the store, which takes one input after the other, so that a large one holds up no other. The events
//! of an input, what the hub keeps of it and what it says of one that it cannot read come from the
//! masked input. A line of the stream of a session that Hive launched is read so too, though its control
//! observes it itself ([`AsRead::line`]): the door by which it was read goes with what was made of it
//! into the job that takes that ([`LineRead`]). What decides reads the input as it came: an answer to other words is an answer to
//! another call. So where a value was masked, the adapter reads the input twice, and
//! [`JobDoor::as_it_came`] puts together what each reading is for:
//!
//! | From the masked input | From the input as it came |
//! |---|---|
//! | the events and every id | what the rules are asked about |
//! | the readings dropped and the warnings | the words of a request for a permission, which pass the gate of the bodies |
//! | | whether the person typed a prompt, which the adapter tells by how its text begins |
//! | the sessions, each with its folder as the log holds it | the folder that the file system is asked about |
//!
//! **The words of a request are searched once.** They are the call as it stands in the input, byte for
//! byte, as long as the call is, and the search of the input went over them. So the job passes them where
//! they stand in the input as the adapter read it, and withholds them where they stand only in the one
//! that came, which was masked in them ([`JobDoor::calls`]). It searches them itself, on the writer, where
//! a value came into the vault since, where the sanitizer was closed at the reading or is at the job, where
//! an adapter gives words that do not stand in the input, and where what the adapter read is not the text
//! that was searched as a whole: a line whose strings were searched to their end each by itself
//! ([`sanitizer::Input::searched`]), and one of which something was withheld.
//!
//! So a run whose folder holds a value is filed under the project that its real folder declares,
//! while the log holds the folder with the handle in it. What came is kept in memory for each door that
//! comes after it (`super::placing::came`), since whoever reads the files of a session later knows its place by
//! the log ([`JobDoor::stood`]).
//!
//! **What was withheld is no identity.** A string that cannot be searched to its end gives way to
//! words that are alike for each such string, so two folders known by them would be one, and in a log
//! that only grows they would stay one. The same holds for a string in which a pattern masked a part.
//! The adapter reads an empty string in its place ([`sanitizer::Input::emptied`]), which is no id, no folder and no
//! name, so what hangs on it is skipped and not taken for something else, and the daemon says what was
//! left out, in the same words. The rules are asked about the input as it came all the same.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use hive_adapter::{HarnessVersion, Observed, Seen, Skipped};
use hive_api::contract::views::SanitizerClosed;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::secret::{OpenDoor, Unchecked};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::handle::SecretRef;
use hive_core::id::{NodeId, ProjectId, RunId};
use hive_core::name::RunName;
use hive_core::place::{Folder, System};
use hive_core::time::Timestamp;
use hive_rules::contract::Ask;
use hive_rules::sanitizer::{self, Finder as _, Masked, MaskedEvent, Stay, Stood};
use hive_store::contract::{Appended, Claim, Sanitizer, StoreError, Writer};
use hive_store::ingest::door::{Door, Passed};
use hive_store::ingest::places::{Resolution, Resolve};
use hive_store::projections::tree::places::Place;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::diagnostics::Diagnostics;
use super::disk::FoldersOnDisk;
use super::hub::Checkouts;
use super::picture::{EndsWith, NotRead, Picture, Reported, Unread};
use super::placing::came::Came;
use super::ruled::{self, LaunchesNow};
use super::stamp::Stamp;
use super::steered::LastLook;
use super::unsearched::At;
use super::waits::Waits;
use crate::sanitizer::guards::{SeenBefore, subject_of};
use crate::sanitizer::noticed::Found;
use crate::sanitizer::{HomeSanitizer, Known, Reading, Searched, Values};
use seen::Look;

pub(crate) mod seen;
#[cfg(test)]
pub(crate) mod tests;

/// The door of one job of the hub. It has no default, so whoever makes one names its sanitizer.
#[derive(Clone)]
pub(crate) struct JobDoor {
    /// The sanitizer of the home, or `None` for a hub without one: every text then passes.
    sanitizer: Option<HomeSanitizer>,
    /// What it knew as the input of the job was read.
    known: OnceLock<Option<Known>>,
    /// What it knows at the first text of the job.
    now: OnceLock<Option<Known>>,
    /// Whether the input as the adapter reads it was searched to its end as a whole. It is not said of an
    /// input that this door did not read.
    whole: bool,
    /// The folders that hold a value, as the log holds each, with the folder as it came.
    folders: BTreeMap<Folder, Folder>,
    /// The file system of the node, which is asked about the folders as they came.
    places: Arc<dyn Resolve>,
    /// What was read of it last, by which a job goes in its place where the daemon keeps it (`hub/waiting.rs`).
    picture: Option<Picture>,
    /// The first folder of which the picture knew nothing as the job asked for it.
    unknown: Arc<OnceLock<NotRead>>,
    /// Whether the input is what a running session says of itself, so that the folder in it is its own.
    is_of_a_session: bool,
    /// Whether the session waited long enough for a folder of which the disk says that nothing is there.
    is_over: bool,
    /// When the look at the folder of the input began, where somebody looked.
    came: Option<Timestamp>,
    /// When the sessions began that the log does not hold ([`JobDoor::begin`]).
    begun: Arc<OnceLock<BTreeMap<Folder, Timestamp>>>,
    /// The sessions whose run the log holds ([`JobDoor::filed`]).
    sessions: Arc<Mutex<Filed>>,
    /// The folder of the file out of which the input comes: a folder that the input names is asked for
    /// beside it alone. `None` for what a session says that runs on this node.
    file: Option<Folder>,
    /// How the door says what stays in an event and what passed unchecked.
    said: Option<Says>,
    /// Set once the door gave the event of what passes unchecked, which a job brings once.
    unchecked: OnceLock<()>,
}

/// How a door says what it could not do: to the person in the log of the daemon, and in the log of the
/// events. With it goes what the doors of all jobs share.
#[derive(Clone)]
pub(crate) struct Says {
    person: Diagnostics,
    node: NodeId,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    /// The time for which the sanitizer is closed. The doors of all jobs share it.
    unchecked: Arc<Mutex<Unasked>>,
    /// The folders that hold a value, as they came through the door of any job.
    came: Arc<Came>,
    /// The last hooks of which it was said that no event tells their secrets, so that one that comes again out of the
    /// spool is said once.
    untold: Arc<Mutex<VecDeque<Stamp>>>,
    /// The looks for the person.
    look: Look,
}

/// How many of these hooks are kept.
const UNTOLD: usize = 64;

/// A time in which texts pass that the values of now were not asked for.
#[derive(Default)]
struct Unasked {
    /// The event that says so, once a text passed.
    event: Option<Event>,
    /// Whether a door found the sanitizer open since. An input that was read before can still come after
    /// that, and belongs to this time, so the event stays until a door finds the sanitizer closed again, or a job
    /// comes whose texts are checked by older values as well ([`Says::passed`]).
    over: bool,
    /// Since when the sanitizer is closed and why, as the last look of a door or of the person found it.
    closed: Option<SanitizerClosed>,
}

impl Unasked {
    /// Takes what a look at `now` found. The time stays that of the first look which found the sanitizer
    /// closed, whatever the reason became since.
    fn takes(&mut self, known: &Known, now: Timestamp) {
        self.closed = match known {
            Known::Now(_) => None,
            Known::Before { why, .. } => Some(SanitizerClosed {
                since: self.closed.as_ref().map_or(now, |closed| closed.since),
                why: why.0.clone(),
            }),
        };
    }
}

impl Says {
    pub(crate) fn new(
        person: &Diagnostics,
        node: NodeId,
        clock: &Arc<dyn Clock>,
        entropy: &Arc<dyn Entropy>,
    ) -> Self {
        Self {
            person: person.clone(),
            node,
            clock: Arc::clone(clock),
            entropy: Arc::clone(entropy),
            unchecked: Arc::default(),
            came: Arc::default(),
            untold: Arc::default(),
            look: Look::default(),
        }
    }

    /// Whether the hook of `stamp` is new among those of which no event tells their secrets, which it is not again. One
    /// without a stamp comes once.
    fn is_new(&self, stamp: Option<Stamp>) -> bool {
        let Some(stamp) = stamp else {
            return true;
        };
        let mut untold = (self.untold.lock()).unwrap_or_else(PoisonError::into_inner);
        let is_new = !untold.contains(&stamp);
        if is_new {
            untold.push_front(stamp);
            untold.truncate(UNTOLD);
        }
        is_new
    }

    /// The folders that hold a value, as they came.
    pub(crate) fn came(&self) -> &Arc<Came> {
        &self.came
    }

    /// Looks at what `sanitizer` knows, for a door: says what is new of it, and keeps whether a time in
    /// which it is closed ended or another began. Of two doors at once the later look is said last.
    fn looks(&self, sanitizer: &HomeSanitizer) -> Known {
        let mut unasked = (self.unchecked.lock()).unwrap_or_else(PoisonError::into_inner);
        let known = sanitizer.known();
        if matches!(known, Known::Now(_)) {
            unasked.over = true;
        } else if unasked.over {
            unasked.event = None;
            unasked.over = false;
        }
        unasked.takes(&known, self.clock.now());
        if let Some(news) = sanitizer.news(&known) {
            self.person.say(format!("hive daemon: {news}"));
        }
        known
    }

    /// What the last look for the person found ([`Doors::asks`]): the values that are known, and since when the sanitizer
    /// is closed and why.
    pub(crate) fn found(&self) -> (Option<Known>, Option<SanitizerClosed>) {
        self.look.found()
    }

    /// Looks at what `sanitizer` knows for the person, who asks whether it is closed, and gives with it since when
    /// it is and why. It is one look at the files of the vault, which can hang, so it goes under no lock ([`Look`]).
    /// No text passes by it, so it begins and ends no time of which the log of the events tells.
    fn sees(&self, sanitizer: &HomeSanitizer) -> (Known, Option<SanitizerClosed>) {
        let known = sanitizer.known();
        let mut unasked = (self.unchecked.lock()).unwrap_or_else(PoisonError::into_inner);
        unasked.takes(&known, self.clock.now());
        (known, unasked.closed.clone())
    }

    /// The event `secret.passed` for a job whose texts pass by older values alone: from it on texts pass
    /// that the values of now were not asked for.
    ///
    /// It is the same event for each job until the sanitizer closes again. The store keeps an id once, so
    /// the log says it once, and one that went with a batch which failed comes with the next job. A job that is
    /// `late`, whose texts pass by older values though a door found the sanitizer open since, brings another: what
    /// passed by the first may be searched already (`unsearched.rs`).
    fn passed(&self, late: bool) -> Option<Event> {
        let mut unasked = (self.unchecked.lock()).unwrap_or_else(PoisonError::into_inner);
        if late && unasked.over {
            unasked.event = None;
            unasked.over = false;
        }
        if unasked.event.is_none() {
            unasked.event = self.event(
                Data::SecretPassed(Unchecked {
                    door: OpenDoor::Stored {},
                    secret: None,
                    event: None,
                }),
                At::default(),
            );
        }
        unasked.event.clone()
    }

    /// A new event of the sanitizer that stands `at` that place, at the time of the clock, or `None` where no
    /// id is drawn.
    pub(crate) fn event(&self, data: Data, at: At) -> Option<Event> {
        let id = draw(&*self.clock, &*self.entropy).ok()?.id(EventId::new);
        Event::new(EventFields {
            id,
            at: self.clock.now(),
            node: self.node,
            source: Source::Hive,
            run: at.run,
            agent: at.agent,
            session: at.session,
            turn: at.turn,
            actor: None,
            data,
        })
        .ok()
    }
}

/// An input in which something was found, as the adapter reads it.
#[derive(Clone)]
pub(crate) struct AsMasked {
    /// The input with each value masked, and without what was withheld.
    pub(crate) text: Arc<[u8]>,
    /// What was withheld, in the words that say why, for the person.
    pub(crate) withheld: Option<Arc<str>>,
    /// Whether this text is the one that was searched, to its end and as a whole.
    whole: bool,
    /// Where each secret stood in the input as it came.
    stood: Vec<Stood>,
}

/// How many different secrets `stood` in `input`, that of a hook about a prompt, a call or a result, where that text does
/// not read, or stands under no name that Hive knows, as in a release that renamed it: [`Found::of`] finds nothing in it
/// then, which is no word that nothing stood there. A folder or a file whose name holds a value stands in every hook of its
/// session, and the input of a call was told before the call ran, so what stands in these counts for nothing.
fn unplaced(input: &[u8], stood: &[Stood]) -> usize {
    #[derive(Deserialize)]
    struct Hook<'a> {
        hook_event_name: String,
        #[serde(borrow)]
        prompt: Option<&'a RawValue>,
        #[serde(borrow)]
        tool_input: Option<&'a RawValue>,
        #[serde(borrow)]
        tool_response: Option<&'a RawValue>,
        #[serde(borrow)]
        error: Option<&'a RawValue>,
        #[serde(borrow)]
        cwd: Option<&'a RawValue>,
        #[serde(borrow)]
        transcript_path: Option<&'a RawValue>,
    }

    let mut told = [None, None, None];
    // Of one that does not read nobody knows what stood where.
    if let Ok(hook) = serde_json::from_slice::<Hook<'_>>(input) {
        let text = match hook.hook_event_name.as_str() {
            "UserPromptSubmit" => hook.prompt,
            "PreToolUse" => hook.tool_input,
            "PostToolUse" => hook.tool_response,
            "PostToolUseFailure" => hook.error,
            _ => return 0,
        };
        if text.is_some() {
            return 0;
        }
        told = [hook.cwd, hook.transcript_path, hook.tool_input].map(|member| {
            // The member is a part of the text of the input.
            let text = member?.get();
            let start = text.as_ptr().addr() - input.as_ptr().addr();
            Some(start..start + text.len())
        });
    }
    let is_told = |stood: &Stood| {
        let ranges = || told.iter().flatten();
        (stood.at.as_ref()).is_some_and(|at| {
            ranges().any(|member| member.start <= at.start && at.end <= member.end)
        })
    };
    let secrets = stood.iter().filter(|stood| !is_told(stood));
    let mut different: Vec<&SecretRef> = Vec::new();
    for Stood { secret, .. } in secrets {
        if !different.contains(&secret) {
            different.push(secret);
        }
    }
    different.len()
}

/// The most different words that a line about what was withheld holds.
const SAID: usize = 4;

/// What the harness reads in the place of the reason of a refusal while the vault cannot be asked.
const REFUSED_UNCHECKED: &str = "Hive refused this call, and nothing was started. The reason is left out, since the vault cannot be asked now whether a value of it stands there. The same call may be made again later. If it is refused like this again and again, go on without it and tell the person that Hive cannot ask the vault.";

/// What the person reads behind the fixed words about a launch while the vault cannot be asked.
const LAUNCH_UNCHECKED: &str = "The rest of what Hive says here is withheld until its vault answers, since a value of the vault may stand in it. The command hive secrets check says why the vault does not answer, and mends it.";

/// What the harness reads in the place of other words about a call while the vault cannot be asked.
const SAID_UNCHECKED: &str = "Hive has words about this call that are left out, since the vault cannot be asked now whether a value of it stands in them. Tell the person that Hive cannot ask the vault.";

impl JobDoor {
    /// The door of a job, over what `sanitizer` knows when the job asks first.
    pub(crate) fn of(sanitizer: Option<&HomeSanitizer>) -> Self {
        Self {
            sanitizer: sanitizer.cloned(),
            known: OnceLock::new(),
            now: OnceLock::new(),
            whole: false,
            folders: BTreeMap::new(),
            places: Arc::new(FoldersOnDisk),
            picture: None,
            unknown: Arc::default(),
            is_of_a_session: false,
            is_over: false,
            came: None,
            begun: Arc::default(),
            sessions: Arc::default(),
            file: None,
            said: None,
            unchecked: OnceLock::new(),
        }
    }

    /// This door before its first text, which says by `said` what stays in an event, and that the
    /// sanitizer closed or opened.
    pub(crate) fn saying(mut self, said: &Says) -> Self {
        self.said = Some(said.clone());
        self
    }

    /// This door, whose job notes in `filed` the sessions whose run the log holds.
    fn noting(mut self, filed: &Arc<Mutex<Filed>>) -> Self {
        self.sessions = Arc::clone(filed);
        self
    }

    /// This door, which asks `places` about the folders, and not the file system of this node.
    pub(crate) fn resolving(mut self, places: &Arc<dyn Resolve>) -> Self {
        self.places = Arc::clone(places);
        self
    }

    /// This door for a job of the writer, which asks no disk where there is a `picture` of it.
    pub(crate) fn seeing(mut self, picture: Option<&Picture>) -> Self {
        self.picture = picture.cloned();
        self.unknown = Arc::default();
        self.begun = Arc::default();
        self
    }

    /// When the look at the folder of the input began, where somebody looked ([`Doors::looks`]).
    pub(crate) fn came(&self) -> Option<Timestamp> {
        self.came
    }

    /// Says that the log holds the run of the session that a harness calls `name`: nobody looks for its checkouts any more.
    pub(crate) fn filed(&self, name: &str) {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.takes(number_of(name));
    }

    /// Says when the sessions of the input began that the log does not hold, each by its folder as the log holds that. What was
    /// read before counts for none of them: whoever makes a checkout and starts a session in it asks for what stands there now.
    pub(crate) fn begin(&self, begun: BTreeMap<Folder, Timestamp>) {
        let _ = self.begun.set(begun);
    }

    /// When the session of `folder`, as the log holds that, began, where it is one that the log does not hold.
    pub(crate) fn began(&self, folder: &Folder) -> Option<Timestamp> {
        self.begun.get()?.get(folder).copied()
    }

    /// This door for what a running session says of itself, as by a hook. The one folder that it names is the one in which its
    /// program works, and is asked for as such ([`Reported`]).
    pub(crate) fn of_a_session(mut self) -> Self {
        self.is_of_a_session = true;
        self
    }

    /// This door for a session that waits no more where the disk says that nothing is at its folder (`Drain::waited`).
    pub(crate) fn past_its_wait(mut self, is_over: bool) -> Self {
        self.is_over = is_over;
        self
    }

    /// Whether nobody waits any more for what `unread` says.
    pub(crate) fn is_past(&self, unread: &Unread) -> bool {
        self.is_over && unread.ends() == EndsWith::WithADay
    }

    /// Whether everything is known that the job asked for through this door or a copy of it. What it made of the rest is
    /// not to be kept.
    ///
    /// # Errors
    ///
    /// The first folder of which nobody knows.
    pub(crate) fn is_known(&self) -> Result<(), StoreError> {
        match self.unknown.get() {
            Some(not) => Err(StoreError::new(not.clone())),
            None => Ok(()),
        }
    }

    /// What the disk says of `folder`, the folder of a session as the log holds it.
    ///
    /// # Errors
    ///
    /// Where nobody knows. Of a folder out of a file that is where no answer came yet, also since nobody asked: the file is
    /// there still when one comes. A folder that the system gave up, or where nothing is, is placed by its text, as an input of
    /// that kind has nobody who waits for it.
    pub(crate) fn placed(&self, folder: &Folder) -> Result<Resolution, NotRead> {
        let began = self.began(folder);
        let folder = self.real(folder);
        let said = match (&self.picture, &self.file) {
            (Some(picture), Some(file)) => {
                let folder = Reported::in_a_transcript(folder.clone(), file.clone());
                match picture.reported_since(&folder, began) {
                    Ok(known) => known.given,
                    // The search of the ingest has no error: of such a folder it says that none is there.
                    Err(NotRead { why: Some(why), .. }) if why.is_of_the_disk() => {
                        Resolution::default()
                    }
                    Err(not) => return Err(not),
                }
            }
            (Some(picture), None) if self.is_of_a_session => {
                let folder = Reported::by_a_hook(folder.clone());
                match picture.reported_or_not(&folder, began) {
                    // What it said last is of no account where nothing is there and nobody waits any more.
                    Ok(known) if self.is_over && known.is_silent => Resolution::default(),
                    Ok(known) => known.given,
                    // The search of the ingest finds nothing there either.
                    Err(unread) if self.is_past(&unread) => Resolution::default(),
                    Err(unread) => return Err(unread.not),
                }
            }
            (Some(picture), None) => picture.placed(folder)?.given,
            (None, Some(file)) => self.places.resolve_named(folder, file),
            (None, None) => self.places.resolve(folder),
        };
        self.keeps_all(&said);
        Ok(said)
    }

    /// Whether `folder`, of which [`JobDoor::placed`] knows nothing, gives no answer now, and not only none yet.
    pub(crate) fn is_silent(&self, folder: &Folder) -> bool {
        let picture = self.picture.as_ref();
        picture.is_some_and(|picture| picture.is_silent(&self.as_reported(folder)))
    }

    /// `folder`, the folder of a session as the log holds it, as the picture is asked for it.
    pub(crate) fn as_reported(&self, folder: &Folder) -> Reported {
        let folder = self.real(folder).clone();
        match &self.file {
            Some(file) => Reported::in_a_transcript(folder, file.clone()),
            None => Reported::by_a_hook(folder),
        }
    }

    /// This door for an input out of a file in the folder `file`, where it is given.
    pub(crate) fn beside(mut self, file: Option<Folder>) -> Self {
        self.file = file;
        self
    }

    /// Says in the log of the daemon that `count` secrets stood in the hook of `stamp`, of which no event can tell it, once
    /// for a hook. Nothing is said of none.
    pub(crate) fn untold(&self, count: usize, stamp: Option<Stamp>) {
        self.says_untold(
            count,
            stamp,
            "a prompt or a result that names no turn or no call",
        );
    }

    /// The same of a hook that went on and in which nobody finds the text that it is about ([`AsRead::unplaced`]).
    pub(crate) fn unread(&self, count: usize, stamp: Option<Stamp>) {
        self.says_untold(
            count,
            stamp,
            "a hook in which Hive cannot read the prompt, the call or the result",
        );
    }

    /// The line of both, about the secrets that stood in `what`.
    fn says_untold(&self, count: usize, stamp: Option<Stamp>, what: &str) {
        if let (Some(said), 1..) = (&self.said, count)
            && said.is_new(stamp)
        {
            said.person.say(format!(
                "hive daemon: {count} of the secrets that the vault or a pattern knows stood in {what}, so no event \
                 of the log says it. Look at the last lines of your sessions, and rotate what went to the model"
            ));
        }
    }

    /// Looks at what the sanitizer knows. It never waits for the vault.
    fn looks(&self) -> Option<Known> {
        let sanitizer = self.sanitizer.as_ref()?;
        Some(match &self.said {
            Some(said) => said.looks(sanitizer),
            None => sanitizer.known(),
        })
    }

    /// The values by which the input of the job is read.
    fn of_the_reading(&self) -> Option<&Arc<Values>> {
        values(self.known.get_or_init(|| self.looks()).as_ref()?)
    }

    /// The values by which the texts of the job are checked.
    fn of_the_job(&self) -> Option<&Arc<Values>> {
        values(self.now.get_or_init(|| self.looks()).as_ref()?)
    }

    /// The values that the vault guards now, or `None` where it could not be asked for the texts of this job, and
    /// where there is no sanitizer.
    pub(crate) fn values_of_now(&self) -> Option<&Values> {
        match self.now.get_or_init(|| self.looks()).as_ref()? {
            Known::Now(values) => Some(values),
            Known::Before { .. } => None,
        }
    }

    /// The input of a harness with each value masked, or `None` where nothing was found in it: the adapter
    /// then reads it as it came. It is read line by line, as a transcript is written, and as one where
    /// its lines together are one JSON value. A line that cannot be searched to its end is never read as
    /// it came, but without what is held of it ([`sanitizer::Input::emptied`]).
    pub(crate) fn input(&self, input: &[u8]) -> Option<AsMasked> {
        masked(input, self.of_the_reading()?)
    }

    /// `input`, what the home keeps for a time of an input as the adapter read it. Where a value came into
    /// the vault since it was read, it is searched again, on the thread of the job.
    pub(crate) fn kept(&self, input: &[u8]) -> Vec<u8> {
        let (before, now) = (self.of_the_reading(), self.of_the_job());
        let newer = now.filter(|now| before.is_none_or(|before| !Arc::ptr_eq(before, now)));
        newer
            .and_then(|now| masked(input, now))
            .map_or_else(|| input.to_vec(), |masked| masked.text.to_vec())
    }

    /// `line`, what the daemon says of an input as it came, with each value masked. One that cannot be searched
    /// to its end gives way to words that say so.
    pub(crate) fn line(&self, line: String) -> String {
        self.said_or(line, "hive daemon: a line about a hook is left out, since it was not searched to its end for the values of the vault")
    }

    /// `words`, what the harness reads of a call, with each value masked as in [`Self::line`], since the router
    /// names a file by its path and a model as the call gave it. `refuses` says whether they are the reason of a
    /// refusal, and `is_fixed` of words that they need no look: they name nothing of the call and of its place, or
    /// another rule than the router said them, whose words go out at every other tool as they are.
    ///
    /// While a vault stands that cannot be asked, other words are left out, since nobody can say whether a value
    /// stands in them (`docs/concepts/sanitizer.md`, Unchecked means unsent). A home without a vault has no value to
    /// look for, so there they go out as they are.
    pub(crate) fn words(
        &self,
        words: String,
        refuses: bool,
        is_fixed: impl Fn(&str) -> bool,
    ) -> String {
        if self.is_closed() && !is_fixed(&words) {
            let left_out = if refuses {
                REFUSED_UNCHECKED
            } else {
                SAID_UNCHECKED
            };
            return left_out.to_owned();
        }
        self.said_or(words, "Hive has words about this call that are left out, since they were not searched to their end for the values of the vault. Tell the person.")
    }

    /// Whether a vault stands that could not be asked for the texts of this job.
    fn is_closed(&self) -> bool {
        let known = self.now.get_or_init(|| self.looks());
        matches!(known, Some(Known::Before { .. }))
    }

    /// `words`, what the person reads of a launch, with each value masked as in [`Self::line`], since they name
    /// files and folders by their paths. While a vault stands that cannot be asked they are left out, as those of a
    /// call are ([`Self::words`]). What stands in their place is `fixed`, which the code says of itself, and what helps.
    pub(crate) fn of_launch(&self, words: String, fixed: &str) -> String {
        if self.is_closed() {
            return format!("{fixed} {LAUNCH_UNCHECKED}");
        }
        self.said_or(words, "Hive has words about this launch that are left out, since they were not searched to their end for the values of the vault.")
    }

    /// Whether the value is known now that `named` holds, a folder that a hook named with one. While the vault cannot
    /// be asked only those are known that were found before, and what the disk says of a folder with another one could
    /// not be kept. The folder is asked about by itself: that some values are known says nothing of it, since those of
    /// Hive itself always are. What a pattern finds makes no folder known either.
    fn knows_value_in(&self, named: &Folder) -> bool {
        match self.now.get_or_init(|| self.looks()) {
            None => false,
            Some(Known::Now(_)) => true,
            Some(Known::Before { values, .. }) => {
                let known = values.as_ref().and_then(|values| values.known());
                known.is_some_and(|known| !known.find(named.as_str().as_bytes()).is_empty())
            }
        }
    }

    /// `folder` as the log names it, with each value masked. It is `None` while a vault stands that cannot be asked, and where the
    /// name cannot be searched to its end.
    pub(crate) fn named(&self, folder: &Folder) -> Option<String> {
        if self.is_closed() {
            return None;
        }
        self.said(folder.as_str().to_owned())
    }

    /// `text` with each value masked, or `or` where it cannot be searched to its end.
    fn said_or(&self, text: String, or: &str) -> String {
        self.said(text).unwrap_or_else(|| or.to_owned())
    }

    /// `text` with each value masked, or `None` where it cannot be searched to its end.
    fn said(&self, text: String) -> Option<String> {
        let Some(values) = self.of_the_job() else {
            return Some(text);
        };
        match sanitizer::mask(text.as_bytes(), &**values) {
            Masked::Clean => Some(text),
            Masked::Rewritten(masked) => Some(String::from_utf8_lossy(masked.text()).into_owned()),
            Masked::Held(_) => None,
        }
    }

    /// What passes the words of the requests of an input, which came as `came` and which the adapter read
    /// as `read` (the module doc, The words of a request): `sanitizer`, where the reading does not say it.
    pub(crate) fn calls<'a>(
        &self,
        (came, read): (&'a [u8], &'a [u8]),
        sanitizer: &'a dyn Sanitizer,
    ) -> Searched<'a> {
        let reading = self.as_at_the_reading().then_some(Reading {
            came,
            read,
            whole: self.whole,
        });
        Searched { reading, sanitizer }
    }

    /// Whether what is known now is what the input was searched by, with the sanitizer open at both.
    fn as_at_the_reading(&self) -> bool {
        let looks = || self.looks();
        match (self.known.get_or_init(looks), self.now.get_or_init(looks)) {
            (Some(Known::Now(before)), Some(Known::Now(now))) => Arc::ptr_eq(before, now),
            _ => false,
        }
    }

    /// Gives `observed`, what the adapter read of a masked input, what is read from the input as it
    /// came, of which `came` is what the adapter read.
    ///
    /// Where nothing was withheld both hold the same things in the same order, since a value is masked
    /// inside the string that holds it. Where something was, the masked input can ask nothing, and the
    /// rules are asked about the input as it came all the same. The words of a request then belong to
    /// one that is read from both, and where the two do not match, no request is given any.
    ///
    /// The ask keeps the session of a call whose worker was withheld, by which a budget holds it. Where it is
    /// recorded, [`where_logged`] says.
    ///
    /// The log says that the person typed a prompt only where the input as it came says it. A harness
    /// submits prompts of its own, as the notice that a task in the background ended, and such a one is
    /// known by the beginning of its text, which is gone where a part of the text was withheld.
    pub(crate) fn as_it_came(&mut self, observed: &mut Observed, came: Observed) {
        let typed: BTreeSet<EventId> = came.events.iter().filter_map(typed_prompt).collect();
        observed
            .events
            .retain(|event| typed_prompt(event).is_none_or(|prompt| typed.contains(&prompt)));
        match (observed.ask.as_mut(), came.ask) {
            (Some(ask), Some(real)) => ask.subject = real.subject,
            (None, Some(real)) => {
                observed.ask = Some(real);
                observed.tested = came.tested;
            }
            (_, None) => {}
        }
        if observed.asked.len() != came.asked.len() {
            observed.asked.clear();
        }
        for (asked, came) in observed.asked.iter_mut().zip(came.asked) {
            asked.words = came.words;
        }
        self.folders_of(came.seen);
    }

    /// Keeps the folder of each of `came`, the sessions as the input names them as it came, beside the folder
    /// as the log holds it.
    fn folders_of(&mut self, came: Vec<Seen>) {
        for (came, _) in came.into_iter().filter_map(|seen| seen.folder) {
            if let Some(folder) = self.in_the_log(&came) {
                self.names(&came);
                self.folders.insert(folder, came);
            }
        }
    }

    /// Keeps `came`, a folder as it came, for the doors of other jobs, by the `values` that the log holds it
    /// without.
    fn keeps(&self, came: &Folder, values: Option<&Arc<Values>>) {
        if let Some((said, values)) = self.said.as_ref().zip(values) {
            said.came.keeps(came, &**values);
        }
    }

    /// Keeps the folders of `said`, what the disk said of one, as [`Self::keeps`] does.
    fn keeps_all(&self, said: &Resolution) {
        let folders = [&said.resolved, &said.checkout, &said.repository];
        for came in folders.into_iter().flatten() {
            self.keeps(came, self.of_the_job());
        }
    }

    /// Keeps `came`, a folder with a value that the input names, for the doors of other jobs. Where a hook named it,
    /// the disk may be asked where it leads. One that a file names is asked for beside that file alone.
    pub(crate) fn names(&self, came: &Folder) {
        if self.file.is_some() {
            self.keeps(came, self.of_the_reading());
        } else if let Some((said, values)) = self.said.as_ref().zip(self.of_the_reading()) {
            said.came.names(came, &**values);
        }
    }

    /// `place`, a place as the log holds it, by its folders as they came, or `None` where nobody knows them.
    /// `cwd` is the folder that a hook of its session names now, as it came, where there is one. It is asked where no
    /// hook before told the place, as after a restart, and it tells the place only where the log would hold it, or
    /// the folder to which it leads, as it holds the place. Once the folder is known the disk says its checkout and
    /// its repository. It may wait for the store of the system and for the disk, so no lock is held.
    pub(crate) fn stood(&self, place: &Place, cwd: Option<&Folder>) -> Option<Place> {
        let nothing = Arc::default();
        let came = self.said.as_ref().map_or(&nothing, |said| &said.came);
        came.place(place).or_else(|| {
            if let Some(sanitizer) = &self.sanitizer {
                sanitizer.ready();
            }
            if let Some(cwd) = cwd {
                self.keeps(cwd, self.of_the_job());
            }
            let folder = came.folder(&place.folder);
            self.resolve(&folder.or_else(|| self.led_to(&place.folder, cwd))?);
            came.place(place)
        })
    }

    /// Whether a hook named a folder with a value of which the disk was not asked yet where it leads.
    pub(crate) fn has_to_ask(&self) -> bool {
        let said = self.said.as_ref();
        said.is_some_and(|said| !said.came.waits().is_empty())
    }

    /// Asks the disk where the folders lead that hooks named with a value, each once, and keeps what it says for the
    /// doors of other jobs: a place that the log holds by the folder behind a link is known then. It may wait for the
    /// store of the system and for the disk, so no lock is held, and no job of the writer does it. A folder whose value
    /// nobody knows while the vault is closed waits on ([`Self::knows_value_in`]).
    pub(crate) fn leads(&self) {
        let Some(said) = self.said.as_ref().filter(|_| self.has_to_ask()) else {
            return;
        };
        if let Some(sanitizer) = &self.sanitizer {
            sanitizer.ready();
        }
        let waits = said.came.waits().into_iter();
        for named in waits.filter(|named| self.knows_value_in(named)) {
            self.keeps_all(&self.places.resolve_named(&named, &named));
            said.came.was_asked(&named);
        }
    }

    /// The folder that the log holds as `logged`, as the disk spells it, where `cwd` leads to it, or else one that
    /// a hook named before: by a link, or by a short name of Windows. Each is asked for beside itself, so a link to
    /// another machine is not followed (`super::placing::near`). One that a hook named before is asked for once, and
    /// waits on while nobody knows its value ([`Self::knows_value_in`]). `cwd` is asked for by each call.
    fn led_to(&self, logged: &Folder, cwd: Option<&Folder>) -> Option<Folder> {
        let said = self.said.as_ref()?;
        let waits = said.came.waits().into_iter();
        let others = waits.filter(|named| self.knows_value_in(named) && said.came.was_asked(named));
        cwd.cloned().into_iter().chain(others).find_map(|named| {
            self.keeps_all(&self.places.resolve_named(&named, &named));
            said.came.folder(logged)
        })
    }

    /// The folder as the log holds it, where it holds a value: masked as the string that it is in an
    /// input.
    fn in_the_log(&self, folder: &Folder) -> Option<Folder> {
        let text = serde_json::to_string(folder.as_str()).ok()?;
        let Masked::Rewritten(masked) = sanitizer::mask(text.as_bytes(), &**self.of_the_reading()?)
        else {
            return None;
        };
        let text: String = serde_json::from_slice(masked.text()).ok()?;
        Folder::new(text).ok()
    }

    /// The folder that the checkouts are asked about for `folder`, a folder as the log holds it: the one that
    /// came, and for one that a file names the one to which it leads beside that file, or `None` where it
    /// may not be asked for or leads to none. A folder that is placed by its text ([`JobDoor::placed`]) is in none either.
    ///
    /// # Errors
    ///
    /// Where nobody knows it.
    pub(crate) fn asked(&self, folder: &Folder) -> Result<Option<Reported>, NotRead> {
        let real = self.real(folder);
        Ok(match (&self.picture, &self.file) {
            (Some(_), Some(file)) => (self.placed(folder)?.resolved)
                .map(|_| Reported::in_a_transcript(real.clone(), file.clone())),
            (Some(_), None) if self.is_over && self.placed(folder)?.resolved.is_none() => None,
            (None, Some(_)) => (self.placed(folder)?.resolved).map(Reported::by_a_hook),
            (_, None) => Some(Reported::by_a_hook(real.clone())),
        })
    }

    /// The folder to which `folder` leads, a folder as the log holds it: the one that came, and for one that a file names the
    /// one beside that file, where it leads to one.
    pub(crate) fn leads_to(&self, folder: &Folder) -> Option<Folder> {
        match self.file {
            Some(_) => self.resolve(folder).resolved,
            None => Some(self.real(folder).clone()),
        }
    }

    /// The folder as it came of a folder as the log holds it.
    pub(crate) fn real<'a>(&'a self, folder: &'a Folder) -> &'a Folder {
        self.folders.get(folder).unwrap_or(folder)
    }
}

/// `ask` as what is decided of it is recorded, which is where the log knows the call to be. Below an id that was
/// withheld, or that does not read, it knows nothing, so a call whose worker is not known is one of its run.
pub(crate) fn where_logged(ask: &mut Ask) {
    ask.agent = ask.run.and(ask.agent);
    ask.session = ask.agent.and(ask.session);
    ask.turn = ask.session.and(ask.turn);
}

/// The prompt that `event` says the person typed, by the id of the event of its turn, or `None` where it
/// says something else.
fn typed_prompt(event: &Event) -> Option<EventId> {
    match (&event.data, &event.actor) {
        (Data::TurnReported(reported), Some(Actor::Person { .. })) => Some(reported.about),
        _ => None,
    }
}

/// `input` with each of `values` masked ([`JobDoor::input`]), or `None` where none stands in it.
fn masked(input: &[u8], values: &Values) -> Option<AsMasked> {
    let (mut found, mut whole) = (false, true);
    let mut text = Vec::new();
    let (mut count, mut words) = (0_usize, BTreeSet::new());
    let mut stood = Vec::new();
    let one = is_one_value(input);
    for line in input.split_inclusive(|&byte| byte == b'\n' && !one) {
        let Some(masked) = sanitizer::input(line, values) else {
            text.extend(line);
            continue;
        };
        found = true;
        // An empty string in the place of words makes another text of it.
        whole &= masked.searched() && masked.withheld().is_empty();
        let from = line.as_ptr().addr() - input.as_ptr().addr();
        stood.extend(masked.stood().map(|Stood { at, secret }| Stood {
            at: at.map(|at| from + at.start..from + at.end),
            secret,
        }));
        text.extend(masked.emptied());
        for withheld in masked.withheld() {
            count += 1;
            words.insert(withheld.words.clone());
        }
    }
    let more = if words.len() > SAID {
        ", and others"
    } else {
        ""
    };
    let words: Vec<String> = words.into_iter().take(SAID).collect();
    let withheld = (count > 0).then(|| {
        let words = words.join(", ");
        format!("{count} of its texts are not in the log: {words}{more}").into()
    });
    found.then(|| AsMasked {
        text: text.into(),
        withheld,
        whole,
        stood,
    })
}

/// The values of now, or those of before, of which [`Says::passed`] tells.
fn values(known: &Known) -> Option<&Arc<Values>> {
    match known {
        Known::Now(values) => Some(values),
        Known::Before { values, .. } => values.as_ref(),
    }
}

/// Whether `input` is one JSON value on several lines. The second line of a transcript ends the look.
fn is_one_value(input: &[u8]) -> bool {
    input.trim_ascii().contains(&b'\n')
        && serde_json::from_slice::<serde::de::IgnoredAny>(input).is_ok()
}

/// Whether `text` is the event that starts a run.
fn is_start_of_a_run(text: &str) -> bool {
    let read = text.parse::<ReadEvent>();
    matches!(read, Ok(ReadEvent::Read(event)) if matches!(event.data, Data::RunStarted(_)))
}

impl Door for JobDoor {
    fn stored(&self, text: String) -> Passed {
        let masked = match self.of_the_job() {
            Some(values) => sanitizer::event(&text, &**values),
            None => MaskedEvent::Clean,
        };
        let text = match masked {
            MaskedEvent::Clean => text,
            MaskedEvent::Masked(event) => event.text,
            // The event is written all the same, since a run without it is told wrong.
            MaskedEvent::Stays(event, stays) => {
                if let Some(said) = &self.said {
                    said.person.say(stays_line(&event.text, &stays));
                }
                event.text
            }
        };
        let mut looks = [&self.known, &self.now]
            .into_iter()
            .filter_map(|known| known.get()?.as_ref());
        let closed = looks.any(|known| matches!(known, Known::Before { .. }));
        let passed = match (&self.said, self.unchecked.get()) {
            (Some(said), None) if closed => said.passed(self.is_closed()),
            _ => None,
        };
        // The ingest tries one name for a run after another, and drops what came with a name that is taken. So the
        // event comes with the next text once more, and the store keeps it once.
        if passed.is_some() && !is_start_of_a_run(&text) {
            let _ = self.unchecked.set(());
        }
        Passed {
            text,
            also: passed.into_iter().collect(),
        }
    }
}

/// What the person is told of an event that holds a value where nothing can take its place, as in the
/// handle of a secret that is the value of another: the event, its kind, the fields and the secrets,
/// each in words that hold no value.
fn stays_line(event: &str, stays: &[Stay]) -> String {
    let event: serde_json::Value = serde_json::from_str(event).unwrap_or_default();
    let word = |field: &str| event[field].as_str().unwrap_or("unknown").to_owned();
    let says: BTreeSet<&str> = stays.iter().map(|stay| stay.says.as_str()).collect();
    format!(
        "hive daemon: the event {} of the kind {} was written with the value of a secret in it, which is to be rotated: {}",
        word("id"),
        word("kind"),
        says.into_iter().collect::<Vec<_>>().join("; ")
    )
}

/// What makes a door off the lock of the hub: the sanitizer of the home, and how a door says something.
#[derive(Clone)]
pub struct Doors {
    sanitizer: Option<HomeSanitizer>,
    said: Says,
    /// The sessions of which the rules are asked.
    launches: LaunchesNow,
    /// What is known of the disk, with the sessions that wait for it.
    folders: Option<(Picture, Arc<Mutex<Waits>>)>,
    checkouts: Option<Arc<dyn Checkouts>>,
    filed: Arc<Mutex<Filed>>,
}

/// The last sessions of which a job said that the log holds their run, by the numbers of their names, the oldest first.
///
/// The checkouts of each other one are looked for with each input. The first of them may open no run, as a status line that says
/// nothing new, and the one that does is filed by what stands there as it comes.
#[derive(Default)]
struct Filed {
    all: HashSet<u64>,
    by_age: VecDeque<u64>,
}

/// How many of them are known. The checkouts of one that is forgotten are looked for once more.
const FILED_MOST: usize = 4096;

impl Filed {
    fn takes(&mut self, session: u64) {
        if !self.all.insert(session) {
            return;
        }
        self.by_age.push_back(session);
        if self.by_age.len() > FILED_MOST
            && let Some(oldest) = self.by_age.pop_front()
        {
            self.all.remove(&oldest);
        }
    }
}

/// The number of the name that a harness gives a session.
fn number_of(name: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    hasher.finish()
}

/// How long a hook waits for its folder. In a test it is as long as its own disk takes, so that no test
/// goes by how busy the machine is ([`Picture::new`]).
const LOOK: Duration = if cfg!(test) {
    Duration::from_mins(1)
} else {
    Duration::from_millis(250)
};

impl Doors {
    pub(crate) fn new(sanitizer: Option<HomeSanitizer>, said: Says, launches: LaunchesNow) -> Self {
        Self {
            sanitizer,
            said,
            launches,
            folders: None,
            checkouts: None,
            filed: Arc::default(),
        }
    }

    /// These doors, of a daemon whose jobs go by what the picture knows of the disk.
    pub(crate) fn seeing(mut self, folders: Option<(Picture, Arc<Mutex<Waits>>)>) -> Self {
        self.folders = folders;
        self
    }

    /// These doors, which have the checkouts of a session that begins looked for too.
    pub(crate) fn looking_for(mut self, checkouts: Option<Arc<dyn Checkouts>>) -> Self {
        self.checkouts = checkouts;
        self
    }

    pub(crate) fn folders(&self) -> Option<&(Picture, Arc<Mutex<Waits>>)> {
        self.folders.as_ref()
    }

    /// Has the folder that `input` names read, that of a hook or of a status line: a session that begins in a folder that
    /// answers goes to the log at once, by what stands there now and not by what an earlier hook found. A harness waits
    /// meanwhile, so it is waited for [`LOOK`] at most, and not at all where the folder is known to give no answer. No lock
    /// is held.
    ///
    /// While the log does not hold the run of the session, the checkouts that hold its folder are looked for as well, in the same
    /// time, as the run is filed by them. One that goes on has its project, and waits for its folder alone.
    ///
    /// It gives the time at which the look began, for an input that does not say when it was made.
    pub(crate) fn looks(&self, input: &[u8]) -> Option<Timestamp> {
        #[derive(Deserialize)]
        struct Names {
            cwd: Option<Folder>,
            #[serde(default)]
            session_id: serde_json::Value,
            /// What the harness gave its status line, in the envelope of the command that posts it. In a hook it may be anything.
            #[serde(default)]
            status: serde_json::Value,
        }

        let (picture, _) = self.folders.as_ref()?;
        let began = picture.now();
        let names: Names = serde_json::from_slice(input).ok()?;
        let of_the_status = || Folder::new(names.status["cwd"].as_str()?).ok();
        let folder = names.cwd.or_else(of_the_status);
        let folder = Reported::by_a_hook(folder?);
        let session = [&names.session_id, &names.status["session_id"]];
        let is_filed = session
            .iter()
            .find_map(|name| name.as_str())
            .is_some_and(|name| {
                let filed = self.filed.lock().unwrap_or_else(PoisonError::into_inner);
                filed.all.contains(&number_of(name))
            });
        match &self.checkouts {
            Some(checkouts) if !is_filed => {
                let known = || checkouts.is_known(&folder, Some(began));
                picture.finds_out(&folder, (began, LOOK), known);
            }
            _ => {
                picture.look_at(&folder, LOOK);
            }
        }
        Some(began)
    }

    /// Has the sanitizer make its matcher, so that the job of a text that comes next finds the values
    /// known. It may wait for the store of the system, so no lock is held.
    pub(crate) fn ready(&self) {
        if let Some(sanitizer) = &self.sanitizer {
            sanitizer.ready();
        }
    }

    /// Has the person wait for a look no longer than `most`.
    #[cfg(test)]
    pub(crate) fn asks_for(&self, most: Duration) {
        self.said.look.waits_for(most);
    }

    /// Has a look taken for the person, who asks whether the sanitizer is closed, so that the hub can say what it found
    /// ([`Says::found`]). It waits for a bounded time, and no lock is held.
    pub(crate) fn asks(&self) {
        if let Some(sanitizer) = &self.sanitizer {
            self.said.look.asks(&self.said, sanitizer);
        }
    }

    /// A hook that is to be set aside, with each value masked, or `None` while nothing can search it. A
    /// home without a sanitizer has it as it came.
    pub(crate) fn searched(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        match &self.sanitizer {
            Some(sanitizer) => sanitizer.input(bytes),
            None => Some(bytes.to_vec()),
        }
    }

    /// Reads `input`, that of a hook or of a part, once the values are known. A long one takes its time,
    /// so no lock is held.
    pub(crate) fn read(&self, input: &[u8]) -> AsRead {
        AsRead::of(self.door(), input)
    }

    /// The same for an input of `harness` that is posted ([`AsRead::posted`]).
    pub(crate) fn read_posted(&self, harness: &str, input: &[u8]) -> AsRead {
        AsRead::posted(self.door(), (harness, input), &self.launches)
    }

    /// The door of a job, once the values are known.
    fn door(&self) -> JobDoor {
        self.ready();
        let door = JobDoor::of(self.sanitizer.as_ref()).saying(&self.said);
        door.noting(&self.filed)
    }
}

/// The input of a hook or of a part as the sanitizer read it before the hub is asked, with the door of
/// its job.
#[derive(Clone)]
pub struct AsRead {
    through: JobDoor,
    /// The input as the adapter reads it, where something was found in it.
    masked: Option<AsMasked>,
    /// What was seen in the text that the rules are asked about, which search nothing themselves, or `None` where
    /// they are asked about none.
    seen: Option<SeenBefore>,
    /// The version with which this home launched the session of an input that was posted, where it did: the rules are
    /// asked about it then, and of no other.
    launched: Option<HarnessVersion>,
    /// The secrets that were found in the text that it is about.
    found: Option<Found>,
    /// How many different secrets stood in it where nobody finds that text.
    unplaced: usize,
}

impl AsRead {
    /// The same of an input whose folder was looked at from `came` on ([`Doors::looks`]).
    pub(crate) fn since(mut self, came: Option<Timestamp>) -> Self {
        self.through.came = came;
        self
    }

    /// Reads `input` for the door of its job, by what the sanitizer knows now.
    pub(crate) fn of(mut through: JobDoor, input: &[u8]) -> Self {
        let masked = through.input(input);
        through.whole = masked.as_ref().is_none_or(|masked| masked.whole);
        let found = (masked.as_ref()).and_then(|masked| Found::of(input, &masked.stood));
        let without = masked.as_ref().filter(|_| found.is_none());
        let unplaced = without.map_or(0, |masked| unplaced(input, &masked.stood));
        Self {
            through,
            masked,
            seen: None,
            launched: None,
            found,
            unplaced,
        }
    }

    /// The secrets that were found in the text that the input is about, for the job that records them.
    pub(crate) fn found(&self) -> Option<Found> {
        self.found.clone()
    }

    /// How many different secrets stood in the input where nobody finds the text that it is about: no event tells them.
    pub(crate) fn unplaced(&self) -> usize {
        self.unplaced
    }

    /// The same for `input`, that of a hook of `harness` that is posted. Whether the rules are asked about it is
    /// asked here, once: the job of the hook goes by this answer ([`AsRead::launched`]), so no text that they judge
    /// was left unsearched, and none is searched for them in vain. It goes by what this home knows of the session and
    /// not by what the hook says of itself. A hook that the harness posts states no version, and neither does one of
    /// a session that a person took up by hand and that counts as launched all the same (`launching.rs`). The home
    /// knows of a session before its harness starts, so no hook of it comes too early for this.
    pub(crate) fn posted(
        through: JobDoor,
        (harness, input): (&str, &[u8]),
        launches: &LaunchesNow,
    ) -> Self {
        let launched = ruled::known(harness, input, None, launches.now().as_deref());
        let read = if launched.is_some() {
            Self::for_the_rules(through, input)
        } else {
            Self::of(through, input)
        };
        Self { launched, ..read }
    }

    /// The same for an input that the rules are asked about, that of a session that this home launched. They
    /// search nothing themselves, so what stands in the text of the prompt, the call or the result is seen here, on
    /// no thread that others wait for. Where nothing was found in the whole input that is known already. The text
    /// is searched by itself only where something was.
    fn for_the_rules(through: JobDoor, input: &[u8]) -> Self {
        let read = Self::of(through, input);
        let Some(sanitizer) = &read.through.sanitizer else {
            return read;
        };
        let by = (read.through.of_the_reading()).filter(|_| read.masked.is_none());
        let seen = match by {
            Some(by) => Some(SeenBefore::clean(Arc::clone(by))),
            None => subject_of(input).map(|subject| sanitizer.sees(&subject)),
        };
        Self { seen, ..read }
    }

    /// What was seen in the text that the rules are asked about.
    pub(crate) fn seen(&self) -> Option<SeenBefore> {
        self.seen.clone()
    }

    /// The version of the launch of its session, where the rules are asked about it ([`AsRead::posted`]).
    pub(crate) fn launched(&self) -> Option<HarnessVersion> {
        self.launched.clone()
    }

    /// The door of the job, and the masked input where something was found in the input.
    pub(crate) fn into_parts(self) -> (JobDoor, Option<AsMasked>) {
        (self.through, self.masked)
    }

    /// What `observe` says of `line`, the line of a stream that this read: of it masked, where something was
    /// found in it. The door keeps its folder as it came. The control of the stream reads by itself what
    /// decides, and the words of a request, from the line as it came.
    pub(crate) fn line(
        self,
        line: &[u8],
        observe: &mut dyn FnMut(&[u8]) -> Observed,
    ) -> (Observed, LineRead) {
        let (mut through, masked) = self.into_parts();
        let Some(masked) = masked else {
            let withheld = None;
            return (observe(line), LineRead { through, withheld });
        };
        let observed = observe(&masked.text);
        let came = observe(line);
        // The log takes nothing of such a line, as of what the agent says, so nothing of it is missing there.
        let passed = (came.skipped.iter()).any(|not| matches!(not, Skipped::PointNotRead { .. }));
        through.folders_of(came.seen);
        let withheld = masked.withheld.filter(|_| !passed);
        (observed, LineRead { through, withheld })
    }

    /// `text`, which this read as one text of JSON, as the log names it.
    pub(crate) fn text(self, text: &str) -> String {
        match self.masked {
            Some(masked) => serde_json::from_slice(&masked.text).unwrap_or_default(),
            None => text.to_owned(),
        }
    }
}

/// How a line of a stream was read, for the job that takes what was made of it.
#[derive(Clone)]
pub struct LineRead {
    through: JobDoor,
    /// What was withheld of it, until it is said.
    withheld: Option<Arc<str>>,
}

impl LineRead {
    /// This for one job. A later one, as where the first was not kept, says no more what was withheld.
    pub(crate) fn once(&mut self) -> Self {
        Self {
            through: self.through.clone(),
            withheld: self.withheld.take(),
        }
    }

    /// Whether something was withheld of the line that nobody said yet.
    pub(crate) fn withholds(&self) -> bool {
        self.withheld.is_some()
    }

    /// The door of the job, and what was withheld of the line, to be said.
    pub(crate) fn into_parts(self) -> (JobDoor, Option<Arc<str>>) {
        (self.through, self.withheld)
    }
}

/// The file system of the node, asked about the folders as they came, and about those that a file names
/// beside that file alone.
impl Resolve for JobDoor {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.placed(folder).unwrap_or_else(|not| {
            // The job fails for it at its end ([`JobDoor::is_known`]).
            let _ = self.unknown.set(not);
            Resolution::default()
        })
    }
}

/// The writer of the store as a job that appends without the ingest holds it: each text passes the
/// door before it is appended.
pub struct Appends<'a> {
    writer: &'a mut dyn Writer,
    door: &'a dyn Door,
    /// The last look of the job at the setting steer, where it is one by steer.
    last: Option<&'a LastLook>,
}

impl<'a> Appends<'a> {
    /// The writer behind `door`.
    pub(crate) fn new(writer: &'a mut dyn Writer, door: &'a dyn Door) -> Self {
        let last = None;
        Self { writer, door, last }
    }

    /// The same for a job that looks at the setting steer a last time by `last`, right before it writes.
    pub(crate) fn after(self, last: &'a LastLook) -> Self {
        let last = Some(last);
        Self { last, ..self }
    }

    /// Appends `texts` as [`Writer::append`] appends a batch, and says of each what became of it,
    /// in their order. What the door writes of itself goes before them, in the same batch, so that none of them
    /// stands before the event which says that it passed unchecked (`unsearched.rs`).
    ///
    /// # Errors
    ///
    /// Why the store does not take the batch, or that the person turned steer off before a job by steer came to
    /// its first one.
    pub fn append(&mut self, texts: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        let mut also = Vec::new();
        let texts: Vec<String> = texts
            .into_iter()
            .map(|text| {
                let passed = self.door.stored(text);
                also.extend(passed.also);
                passed.text
            })
            .collect();
        let own = also.len();
        let mut batch = Vec::with_capacity(own + texts.len());
        for event in also {
            batch.push(serde_json::to_string(&event).map_err(StoreError::new)?);
        }
        batch.extend(texts);
        self.last.map_or(Ok(()), LastLook::acts)?;
        let mut appended = self.writer.append(batch)?;
        Ok(appended.split_off(own))
    }

    /// Claims `name` for `run` as [`Writer::claim`] does.
    ///
    /// The name is stored as it is given, since it holds no text of a person or of a harness: the one
    /// job that claims here, that of a launch, makes it of letters of two ids that the daemon drew. The
    /// name of a run that an input names is the ingest's to claim. It is no act: a job that is not let to the log
    /// after it takes it back.
    ///
    /// # Errors
    ///
    /// Why the store does not take the claim.
    pub fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.writer.claim(project, name, run)
    }
}
