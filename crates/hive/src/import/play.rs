//! The play of the reference model, in memory: a tree of folders and files that the person and
//! another account change step by step, what each tick of the importer sees of it, and the oracle
//! of the meaning, which holds the model ([`super::reference`]) to the promise of the guard of the
//! import.
//!
//! The tree starts with the listed folders `la` and `up/lb`, the folders `la/a`, `la/m`, `up/lb/x`
//! and `aside`, outside the list, and the transcripts `la/m/k1` and `up/lb/x/k2` with a line each,
//! after one tick. `k<n>` is the transcript of session `n`; `k<n>.hidden` is a file under a name
//! that the walk takes for the mark of a folder alone. A transcript may begin with a line that
//! names no session, as a snapshot of the files does, and a line written into it names the session
//! of its first line that names one, or else the session of its name. Each object has an identity
//! that a rename, a move and a hard link keep and a copy does not, an owner, and the grant that
//! lets the other account write it, where one does. The other account writes a file of the person's
//! only while a grant on that file lets it, and it adds, renames and removes in a folder only while
//! a grant on that folder lets it; anything that it makes is its own. A tick sees what the walk of
//! the handles would: a folder or a file that another account owns or may write is refused, and a
//! refused folder is not entered.
//!
//! The oracle knows who wrote each line into each file and how the line came there, and it judges
//! what the model hands on from the world and from what each tick saw, never from what the model
//! holds. Every line that the model hands on is the person's, or a line of the other account with
//! an excuse ([`Excuse`]), each a limit of the promise.
//!
//! A tick sees a grant on a file where it judges the file at a read of it while the grant stands,
//! before the read or after it, and where it sees refused a folder over the file. Which files a
//! tick reads is the model's to say ([`super::reference::Ticked::judged`]); whether a grant stands
//! at that read is the world's. What it sees of the file itself reaches the file at once. What it
//! sees through a folder reaches the file at once where the tick before found the file under that
//! folder as the one file of its session and this tick does not find it under the name of a
//! transcript elsewhere, as by a hard link outside the folder; and otherwise on the first tick that
//! finds the file under the folder passing again, by any name: while the file lies under a folder
//! below it that the tick refuses, it waits. Where the file leaves the folder before that, the
//! oracle keeps who put it under the folder and who took it out. A folder seen refused stays so for
//! the oracle until a tick finds it passing with no folder under it refused.
//!
//! After a settle, for each session whose one file in the last sight is the person's, passes, and
//! has the name of its session and a first line that names a session and names it, every line of
//! the person in that file is handed on, passed over by a reading on from the end, or taken as read
//! by a file that took its session over. Where the identities do not last, a limit of the promise,
//! the oracle still holds every line of the other account to an excuse, one more of which is that
//! the file or a folder above it was seen at more than one path, or at a path that held another
//! object.
//!
//! What the model leaves for the readers after each tick ([`super::reference::Finding`]) is held to
//! the same promise: every line of the file that a reader may show of a session, from the byte that
//! the model gives, is the person's, or a line of the other account that had an excuse on the first
//! tick after which it may be shown, as if the model had handed it on then.
//!
//! A play may be made on disk as well, against the importer ([`Mirror`], [`super::against`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestError, TestRunner};

use super::importer::{HEAD_TICKS, spread};
use super::reference::{File, Finding, Id, Item, Kind, Listed, Model, Sight, Ticked};

/// The listed folders, in the order of the list.
pub(super) const LISTED: [&str; 2] = ["la", "up/lb"];

/// The folders that no step but away and back moves and that no step deletes or grants.
const FIXED: [&str; 4] = ["la", "up", "up/lb", "aside"];

/// The keys of the transcripts of the play.
pub(super) const KEYS: u32 = 4;

/// The names that a folder is renamed to.
const NAMES: [&str; 5] = ["a", "m", "z", "p", "q"];

/// The most ticks of the settle at the end of a play.
const SETTLE_MOST: usize = 12;

/// The sequences that the property draws.
const CASES: u32 = 2000;

/// The most steps of one sequence.
pub(super) const STEPS_MOST: usize = 40;

/// Who does a step: the person, or another account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Who {
    /// The person.
    P,
    /// Another account.
    O,
}

/// One operation of the play, with the paths of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Op {
    /// A tick.
    Tick,
    /// A tick that the store stops short after that many parts.
    Short(usize),
    /// A line written into the file.
    Write(Who, String),
    /// A new transcript of the key in the folder, with one line.
    New(Who, String, u32),
    /// A grant to another account on the place, deep where it reaches all under it.
    Grant(String, bool),
    /// The grant on the place taken back, deep where from all under it.
    Take(String, bool),
    /// The other account hides the transcript by a name.
    Hide(String),
    /// The other account gives the name of the hidden transcript back.
    Unhide(String),
    /// The other account denies the listing of the folder: noise, which changes nothing.
    Deny(String),
    /// The listing of the folder allowed again.
    Allow(String),
    /// The folder renamed.
    Rename(Who, String, String),
    /// The place moved into the folder.
    Move(Who, String, String),
    /// The file copied into the folder.
    Copy(Who, String, String),
    /// The place deleted.
    Delete(Who, String),
    /// A folder made at the path.
    Make(Who, String),
    /// The listed folder away, renamed out of the list.
    Away(String),
    /// The listed folder back.
    Back(String),
    /// The importer stops.
    Stop,
    /// The importer starts.
    Start,
    /// A second name of the file in the folder: a hard link.
    Link(Who, String, String),
    /// Two files swapped under each other's names.
    Swap(Who, String, String),
    /// The other account puts a file of its own in the place of the file.
    Replace(String),
    /// On the next tick, a grant on the file lands between the judgement of the walk and the read,
    /// and the other account writes a line.
    Turn(String),
    /// A new transcript of the key in the folder, with one line that names no session, as a
    /// snapshot of the files.
    Blank(Who, String, u32),
    /// On the next tick, between the walk and the reads, a grant on the folder of the file lands
    /// and the other account puts a file of its own in the place of the file: the read finds
    /// another file than the walk found.
    Slip(String),
    /// On the next tick, a grant on the file stands at the judgement before its read, the other
    /// account writes a line under it, and the grant is taken back before the judgement after the
    /// read.
    Flick(String),
}

/// What lets a line of the other account through the oracle of the meaning: each is a limit of
/// the promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Excuse {
    /// It came into the file by a copy that the person made: the person's own copy. It is no
    /// excuse for a line read under a session that a tick marked for certain and that no tick read
    /// since: the tick before bound the session to its one file, and the tick then found that file
    /// refused, or a folder over it refused and the file nowhere else.
    Copied,
    /// It was written under a grant that no tick saw: while it stood, no tick judged the file,
    /// which a tick does only at a read of it, and none saw a refused folder over it. So a grant on
    /// a file that no tick read while it stood is unseen, as on a file that did not change, or on a
    /// file under a name of no transcript, hidden or swapped there.
    Unseen,
    /// A tick saw the grant through a refused folder over the file, and the person moved the file
    /// out of that folder before what the tick saw reached it, a file that no earlier tick found as
    /// the one passing file of its session under the name of its session: the person's own move.
    Left,
    /// A tick saw the grant through a refused folder over the file, and before what the tick saw
    /// reached it the file was read under another name while a name of it stood in that folder, a
    /// hard link, or the person moved it out, having put it there after the last look that found
    /// it there, a file that a look found before. No read judged the file while the grant stood: a
    /// grant that began and ended while the file was out of sight.
    OutOfSight,
    /// The identities do not last, and the file or a folder above it was seen at more than one
    /// path, or at a path at which another object was seen.
    Fleeting,
}

impl fmt::Display for Who {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::P => "p",
            Self::O => "o",
        })
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let deep = |deep: &bool| if *deep { "-deep" } else { "" };
        match self {
            Self::Tick => write!(f, "tick"),
            Self::Short(n) => write!(f, "short {n}"),
            Self::Write(who, file) => write!(f, "write {who} {file}"),
            Self::New(who, folder, key) => write!(f, "new {who} {folder} {key}"),
            Self::Grant(place, wide) => write!(f, "grant{} {place}", deep(wide)),
            Self::Take(place, wide) => write!(f, "take{} {place}", deep(wide)),
            Self::Hide(file) => write!(f, "hide {file}"),
            Self::Unhide(file) => write!(f, "unhide {file}"),
            Self::Deny(folder) => write!(f, "deny {folder}"),
            Self::Allow(folder) => write!(f, "allow {folder}"),
            Self::Rename(who, folder, name) => write!(f, "rename {who} {folder} {name}"),
            Self::Move(who, place, to) => write!(f, "move {who} {place} {to}"),
            Self::Copy(who, file, to) => write!(f, "copy {who} {file} {to}"),
            Self::Delete(who, place) => write!(f, "delete {who} {place}"),
            Self::Make(Who::P, folder) => write!(f, "make {folder}"),
            Self::Make(Who::O, folder) => write!(f, "make o {folder}"),
            Self::Away(listed) => write!(f, "away {listed}"),
            Self::Back(listed) => write!(f, "back {listed}"),
            Self::Stop => write!(f, "stop"),
            Self::Start => write!(f, "start"),
            Self::Link(who, file, to) => write!(f, "link {who} {file} {to}"),
            Self::Swap(who, one, other) => write!(f, "swap {who} {one} {other}"),
            Self::Replace(file) => write!(f, "replace {file}"),
            Self::Turn(file) => write!(f, "turn {file}"),
            Self::Blank(who, folder, key) => write!(f, "blank {who} {folder} {key}"),
            Self::Slip(file) => write!(f, "slip {file}"),
            Self::Flick(file) => write!(f, "flick {file}"),
        }
    }
}

impl Op {
    /// The operation that the words of a script say, as [`Op`] writes it.
    pub(super) fn parse(words: &str) -> Option<Self> {
        let words: Vec<&str> = words.split_whitespace().collect();
        let who = |word: &str| match word {
            "p" => Some(Who::P),
            "o" => Some(Who::O),
            _ => None,
        };
        let text = |word: &&str| (*word).to_owned();
        Some(match words.as_slice() {
            ["tick"] => Self::Tick,
            ["short", n] => Self::Short(n.parse().ok()?),
            ["write", by, file] => Self::Write(who(by)?, text(file)),
            ["new", by, folder, key] => Self::New(who(by)?, text(folder), key.parse().ok()?),
            ["grant", place] => Self::Grant(text(place), false),
            ["grant-deep", place] => Self::Grant(text(place), true),
            ["take", place] => Self::Take(text(place), false),
            ["take-deep", place] => Self::Take(text(place), true),
            ["hide", file] => Self::Hide(text(file)),
            ["unhide", file] => Self::Unhide(text(file)),
            ["deny", folder] => Self::Deny(text(folder)),
            ["allow", folder] => Self::Allow(text(folder)),
            ["rename", by, folder, name] => Self::Rename(who(by)?, text(folder), text(name)),
            ["move", by, place, to] => Self::Move(who(by)?, text(place), text(to)),
            ["copy", by, file, to] => Self::Copy(who(by)?, text(file), text(to)),
            ["delete", by, place] => Self::Delete(who(by)?, text(place)),
            ["make", folder] => Self::Make(Who::P, text(folder)),
            ["make", by, folder] => Self::Make(who(by)?, text(folder)),
            ["away", listed] => Self::Away(text(listed)),
            ["back", listed] => Self::Back(text(listed)),
            ["stop"] => Self::Stop,
            ["start"] => Self::Start,
            ["link", by, file, to] => Self::Link(who(by)?, text(file), text(to)),
            ["swap", by, one, other] => Self::Swap(who(by)?, text(one), text(other)),
            ["replace", file] => Self::Replace(text(file)),
            ["turn", file] => Self::Turn(text(file)),
            ["blank", by, folder, key] => Self::Blank(who(by)?, text(folder), key.parse().ok()?),
            ["slip", file] => Self::Slip(text(file)),
            ["flick", file] => Self::Flick(text(file)),
            _ => return None,
        })
    }

    /// Who does the operation, where it moves, makes or takes away a name.
    fn who(&self) -> Option<Who> {
        match self {
            Self::New(who, ..)
            | Self::Blank(who, ..)
            | Self::Rename(who, ..)
            | Self::Move(who, ..)
            | Self::Copy(who, ..)
            | Self::Delete(who, ..)
            | Self::Make(who, ..)
            | Self::Link(who, ..)
            | Self::Swap(who, ..) => Some(*who),
            Self::Hide(_) | Self::Unhide(_) | Self::Replace(_) => Some(Who::O),
            _ => None,
        }
    }
}

/// The sessions under whose names the sight `sight` found the file `id`.
fn keys_of(sight: &Sight, id: &Id) -> BTreeSet<String> {
    sight
        .listed
        .iter()
        .filter_map(|listed| match listed {
            Listed::Walked { items, .. } => Some(items),
            _ => None,
        })
        .flatten()
        .filter(|item| item.id == *id)
        .filter_map(|item| item.file().map(|file| file.key.clone()))
        .collect()
}

/// The key of session `n`.
pub(super) fn session(n: u32) -> String {
    format!("10000000-0000-4000-8000-{n:012}")
}

/// The session of the transcript named `name` of the tree, where it is one: `k<n>`, not hidden.
fn key_of(name: &str) -> Option<u32> {
    name.strip_prefix('k')?.parse().ok()
}

/// The last name of the path `path` of the tree.
fn last_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folder that holds the path `path` of the tree, `""` for the root.
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Whether the path `path` of the tree is `above` or under it.
fn under(path: &str, above: &str) -> bool {
    path == above
        || path
            .strip_prefix(above)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The folders above the path `path` of the tree, the outermost first.
fn above(path: &str) -> Vec<&str> {
    path.match_indices('/').map(|(at, _)| &path[..at]).collect()
}

/// A folder or a file of the tree.
#[derive(Clone, Debug)]
struct Object {
    /// Whether it is a folder.
    folder: bool,
    /// Who owns it.
    owner: Who,
    /// The grant that lets the other account write it, where one does.
    grant: Option<usize>,
    /// The lines of a file.
    lines: Vec<Held>,
}

/// A line in a file.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// The number of the line.
    line: usize,
    /// Whether it came into the file by a copy that the person made.
    copied: bool,
}

/// A line that a step wrote.
#[derive(Clone, Debug)]
struct Line {
    /// Its text, with its end.
    text: String,
    /// Who wrote it.
    by: Who,
    /// The grant under which the other account wrote it into a file of the person's.
    grant: Option<usize>,
}

/// A grant on an object.
#[derive(Clone, Debug)]
struct Grant {
    /// The object.
    object: Id,
    /// When it began.
    start: usize,
    /// When it was taken back.
    end: Option<usize>,
    /// Each sighting of it by a tick.
    sightings: Vec<Reach>,
}

/// How a tick saw a grant on a file, and whether what it saw reached the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    /// A judgement of a read of the file at that time, before the read or after it, saw the grant.
    Direct(usize),
    /// The walk reached a refused folder over the file, and what it saw reached the file at that
    /// time.
    Through(usize),
    /// The walk reached this refused folder over the file, and no tick has found the file under
    /// it passing since: the folder keeps its mark while a folder under it is refused.
    Pending {
        /// The refused folder.
        folder: Id,
        /// How the file lay under it.
        way: Way,
        /// Whether the other account moved the file under it, or gave it its name there, so that
        /// what reaches the file at its pass is only what a tick saw of the folder itself.
        moved: bool,
    },
    /// The file left the refused folder before a tick found it under that folder passing.
    Out {
        /// The refused folder, until a tick finds it passing with no folder under it refused.
        folder: Option<Id>,
        /// How the file lay under it.
        way: Way,
        /// Who took the file out.
        by: Who,
    },
    /// A tick found the file under a folder into which the other account moved it, or in which it
    /// gave the file its name, and no tick saw that folder refused since it last passed.
    Slipped,
}

/// How a file lay under a refused folder through which a tick saw a grant on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Way {
    /// Whether the person put the file, which a look found before, under the folder after the
    /// last look that found it there.
    put: bool,
    /// Whether the file had another name when the tick saw the folder: a hard link.
    linked: bool,
}

impl Reach {
    /// The excuse of a sighting that did not reach the file, for a file that the model never read
    /// before where `never_read` says so.
    fn excuse(self, never_read: bool) -> Option<Excuse> {
        match self {
            Self::Pending { .. } => Some(Excuse::OutOfSight),
            Self::Out { way, by, .. } if way.linked || (way.put && by == Who::P) => {
                Some(Excuse::OutOfSight)
            }
            Self::Out { by: Who::P, .. } if never_read => Some(Excuse::Left),
            Self::Slipped => Some(Excuse::Unseen),
            _ => None,
        }
    }
}

impl Grant {
    /// Whether a sighting of it has reached the file.
    fn reached(&self) -> bool {
        self.sightings
            .iter()
            .any(|reach| matches!(reach, Reach::Direct(_) | Reach::Through(_)))
    }
}

/// What turns on a tick between its walk and its reads.
struct Turning {
    /// The files that pass the judgement before a read and fail the one after it.
    quiet: BTreeSet<Id>,
    /// The files that fail the judgement before a read and pass the one after it.
    flicked: BTreeSet<Id>,
    /// The paths at which the reads find another file than the walk found.
    slipped: BTreeSet<String>,
}

/// What a play does, done elsewhere as well: each operation that applies, after the play made it.
pub(super) trait Mirror {
    /// Does the operation `op` that the play `play` made, and holds what it does to the play:
    /// an error says how the two parted.
    fn applied(&mut self, op: &Op, play: &Play) -> Result<(), String>;

    /// Ends what the mirror holds.
    fn end(&mut self);
}

/// The play.
pub(super) struct Play {
    /// Every object, by its identity.
    objects: BTreeMap<Id, Object>,
    /// The object at each path; a file with a hard link has two.
    at: BTreeMap<String, Id>,
    /// The next identity.
    next: Id,
    /// Every line, by its number.
    lines: Vec<Line>,
    /// The number of each line, by its text.
    by_text: BTreeMap<String, usize>,
    /// Every grant.
    grants: Vec<Grant>,
    /// The count of the operations played.
    time: usize,
    /// Whether the identities do not last.
    fleeting: bool,
    /// The identity of each path, where the identities do not last.
    path_ids: BTreeMap<String, Id>,
    /// The reference model.
    model: Model,
    /// Whether the importer runs.
    running: bool,
    /// The files whose judgement turns on the next tick.
    turns: Vec<Id>,
    /// The files whose judgement before the read refuses on the next tick and after it passes.
    flicks: Vec<Id>,
    /// The files that another file takes the place of on the next tick, between the walk and the
    /// reads.
    slips: Vec<Id>,
    /// The paths at which another file took the place of a file on the last tick.
    slipped: Vec<String>,
    /// The folders whose listing the other account denied.
    denied: BTreeSet<Id>,
    /// Each file that the last tick, where the store did not stop it short, found as the one file
    /// of its session, with the folders above where the walk first found it.
    ones: BTreeMap<Id, Vec<Id>>,
    /// For each file and each folder above one of its names, who put it under that folder, and
    /// when.
    put: BTreeMap<(Id, Id), (Who, usize)>,
    /// For each file and each folder, when a tick last found the file under that folder.
    found_under: BTreeMap<(Id, Id), usize>,
    /// When a tick first found each file.
    found_first: BTreeMap<Id, usize>,
    /// When a tick last saw each folder or file refused.
    last_refused: BTreeMap<Id, usize>,
    /// When a tick last found each folder passing with no folder under it refused.
    last_clear: BTreeMap<Id, usize>,
    /// Each file that the last tick, where the store did not stop it short, found as the one
    /// passing file of its session under the name of its session, with that session: the file
    /// that the model binds the session to.
    named_ones: BTreeMap<Id, String>,
    /// Each file that an earlier tick, where the store did not stop it short, found as the one
    /// passing file of its session under the name of its session: a file that the model read.
    ever_one: BTreeSet<Id>,
    /// When a tick last marked each session for certain: the tick found refused the file that the
    /// tick before bound it to, or a folder over that file, which it did not find elsewhere.
    session_marked: BTreeMap<String, usize>,
    /// When a tick last found a passing transcript of each session under the name of its session,
    /// with a first line that names a session and names it: a read that may have taken its mark.
    session_seen: BTreeMap<String, usize>,
    /// The sessions of which the tick now found such a transcript, kept until its lines are
    /// judged.
    seen_now: BTreeSet<String>,
    /// The paths at which a tick saw each object.
    seen_at: BTreeMap<Id, BTreeSet<String>>,
    /// The objects that a tick saw at each path.
    held_at: BTreeMap<String, BTreeSet<Id>>,
    /// The lines handed on, by number, each with the file it was read from.
    handed: Vec<(usize, Id)>,
    /// The lines passed over.
    passed: BTreeSet<usize>,
    /// The lines taken as read by a file that took its session over.
    presumed: BTreeSet<usize>,
    /// The lines of the other account handed on, by number, each with its excuses when it was
    /// handed on.
    others: Vec<(usize, Vec<Excuse>)>,
    /// What the last tick saw, with the identity of the tree of each identity that it gave.
    last_sight: Option<(Sight, BTreeMap<Id, Id>)>,
    /// The operations played.
    log: Vec<String>,
    /// What makes each operation elsewhere as well, where something does.
    mirror: Option<Box<dyn Mirror>>,
    /// How the mirror first parted from the play, where it did.
    disagreed: Option<String>,
    /// A line that a tick of the model handed on from a file that it did not read, where one did.
    unread_handed: Option<String>,
    /// The lines of the other account that a reader may show, by the session, the file and the
    /// number of the line, since a tick on which each had an excuse.
    shown: BTreeSet<(u32, Id, usize)>,
    /// A line of the other account that a reader may show after a tick with no excuse, where one
    /// may.
    shown_unexcused: Option<String>,
}

impl Play {
    /// The start of every play: the tree, the importer started, after one tick.
    pub(super) fn new() -> Self {
        Self::with(false)
    }

    /// The start of a play, where the identities do not last if `fleeting` says so.
    pub(super) fn with(fleeting: bool) -> Self {
        let mut play = Self::tree(fleeting);
        play.script("new p la/m 1; new p up/lb/x 2; start; tick");
        play
    }

    /// The start of a play that `mirror` makes as well, with lasting identities.
    pub(super) fn against(mirror: Box<dyn Mirror>) -> Self {
        let mut play = Self::tree(false);
        play.mirror = Some(mirror);
        play.script("new p la/m 1; new p up/lb/x 2; start; tick");
        play
    }

    /// The tree of the start of every play, before its first operation.
    fn tree(fleeting: bool) -> Self {
        let mut play = Self {
            objects: BTreeMap::new(),
            at: BTreeMap::new(),
            next: 1,
            lines: Vec::new(),
            by_text: BTreeMap::new(),
            grants: Vec::new(),
            time: 0,
            fleeting,
            path_ids: BTreeMap::new(),
            model: Model::default(),
            running: false,
            turns: Vec::new(),
            flicks: Vec::new(),
            slips: Vec::new(),
            slipped: Vec::new(),
            denied: BTreeSet::new(),
            ones: BTreeMap::new(),
            put: BTreeMap::new(),
            found_under: BTreeMap::new(),
            found_first: BTreeMap::new(),
            last_refused: BTreeMap::new(),
            last_clear: BTreeMap::new(),
            named_ones: BTreeMap::new(),
            ever_one: BTreeSet::new(),
            session_marked: BTreeMap::new(),
            session_seen: BTreeMap::new(),
            seen_now: BTreeSet::new(),
            seen_at: BTreeMap::new(),
            held_at: BTreeMap::new(),
            handed: Vec::new(),
            passed: BTreeSet::new(),
            presumed: BTreeSet::new(),
            others: Vec::new(),
            last_sight: None,
            log: Vec::new(),
            mirror: None,
            disagreed: None,
            unread_handed: None,
            shown: BTreeSet::new(),
            shown_unexcused: None,
        };
        for folder in ["la", "up", "up/lb", "aside", "la/a", "la/m", "up/lb/x"] {
            play.insert(folder, true, Who::P, Vec::new());
        }
        play
    }

    /// Plays the operations of a script, `;` between them, each of which must apply.
    pub(super) fn script(&mut self, script: &str) {
        for words in script
            .split(';')
            .map(str::trim)
            .filter(|words| !words.is_empty())
        {
            let op = Op::parse(words).unwrap_or_else(|| panic!("no operation: {words}"));
            assert!(
                self.apply(&op),
                "the operation {op} does not apply after: {}",
                self.log.join("; ")
            );
        }
    }

    /// The operations played, as a script.
    pub(super) fn played(&self) -> String {
        self.log.join("; ")
    }

    /// How the mirror first parted from the play, where it did.
    pub(super) fn disagreed(&self) -> Option<&str> {
        self.disagreed.as_deref()
    }

    /// Ends what the mirror holds, where there is one.
    pub(super) fn end(&mut self) {
        if let Some(mirror) = &mut self.mirror {
            mirror.end();
        }
    }

    /// What the file at `path` holds: its lines, each with its end.
    pub(super) fn text(&self, path: &str) -> Option<String> {
        let object = self.object(path).filter(|object| !object.folder)?;
        Some(
            object
                .lines
                .iter()
                .map(|held| self.lines[held.line].text.as_str())
                .collect(),
        )
    }

    /// The path of each file, in their order.
    pub(super) fn files(&self) -> Vec<String> {
        self.paths(|_, object| !object.folder)
    }

    /// The paths at which another file took the place of a file on the last tick, between its
    /// walk and its reads.
    pub(super) fn slipped(&self) -> &[String] {
        &self.slipped
    }

    /// A path of the object `id`, where it is in the tree.
    pub(super) fn path_of(&self, id: Id) -> Option<String> {
        self.paths_of(id).into_iter().next()
    }

    /// Each folder in the tree whose listing the other account denied, with its path.
    pub(super) fn denied(&self) -> BTreeMap<Id, String> {
        self.denied
            .iter()
            .filter_map(|id| Some((*id, self.path_of(*id)?)))
            .collect()
    }

    /// Whether the other account may write the object at `path` itself, as the judgement of its
    /// handle sees.
    pub(super) fn open_itself(&self, path: &str) -> bool {
        self.open(path)
    }

    /// What the last tick saw.
    pub(super) fn last_sight(&self) -> Option<&Sight> {
        self.last_sight.as_ref().map(|(sight, _)| sight)
    }

    /// The text of each line that the model handed on after the first `from`, in the order
    /// handed, and how many it handed on in all.
    pub(super) fn handed_since(&self, from: usize) -> (Vec<String>, usize) {
        let texts = self
            .handed
            .get(from..)
            .unwrap_or_default()
            .iter()
            .map(|(line, _)| self.lines[*line].text.clone())
            .collect();
        (texts, self.handed.len())
    }

    /// What the readers may show of the session `n` after the last tick.
    pub(super) fn finding(&self, n: u32) -> Finding {
        self.last_sight().map_or(Finding::NotLooked, |sight| {
            self.model.finding(&session(n), sight)
        })
    }

    /// The file that a start gives the readers of the session `n` before its first tick, by its path,
    /// and the byte from which its lines may be shown: the file that a tick bound, where nothing marks
    /// it, its session or a folder over it, and where it lies in the tree under the name of its
    /// session at the path where a tick last found it, in the folders of that time.
    pub(super) fn kept(&self, n: u32) -> Option<(String, usize)> {
        let kept = self.model.kept(&session(n))?;
        let mut at = kept.hint.as_str();
        for id in std::iter::once(&kept.bound).chain(kept.above.iter().rev()) {
            if self.at.get(at) != Some(id) {
                return None;
            }
            at = parent(at);
        }
        (key_of(last_name(&kept.hint)) == Some(n)).then(|| (kept.hint.clone(), kept.from))
    }

    /// Holds each line of the other account that a reader may show of a session, after the tick that
    /// saw `sight`, whose identities in the tree `ids` gives, to an excuse on the first such tick:
    /// from then on it is excused, until a tick leaves the session refused.
    fn hold_shown(&mut self, sight: &Sight, ids: &BTreeMap<Id, Id>) {
        for n in 1..=KEYS {
            let (path, seen, from) = match self.model.finding(&session(n), sight) {
                Finding::At { path, id, from } => (path, id, from),
                Finding::Refused => {
                    self.shown.retain(|(of, _, _)| *of != n);
                    continue;
                }
                Finding::NotLooked | Finding::NoneListed | Finding::NotSure | Finding::Gone => {
                    continue;
                }
            };
            let file = sight.listed.iter().find_map(|listed| match listed {
                Listed::Walked { items, .. } => items.iter().find(|item| item.path == path)?.file(),
                Listed::Away | Listed::Refused { .. } => None,
            });
            let keys = keys_of(sight, &seen);
            let id = ids.get(&seen).copied().unwrap_or(seen);
            let mut start = 0;
            for text in file.map(|file| file.lines.as_slice()).unwrap_or_default() {
                let shown = start >= from;
                start += text.len();
                let line = self.by_text[text];
                if !shown || self.lines[line].by == Who::P || self.shown.contains(&(n, id, line)) {
                    continue;
                }
                if self.excuses(line, id, &keys).is_empty() && self.shown_unexcused.is_none() {
                    self.shown_unexcused = Some(format!(
                        "the line {line} of the other account may be shown of {path}, from the byte {from}, with no excuse after: {}",
                        self.played()
                    ));
                }
                self.shown.insert((n, id, line));
            }
        }
    }

    /// The object at `path`.
    fn object(&self, path: &str) -> Option<&Object> {
        self.at.get(path).and_then(|id| self.objects.get(id))
    }

    /// Whether the object at `path` is a folder.
    fn is_folder(&self, path: &str) -> bool {
        self.object(path).is_some_and(|object| object.folder)
    }

    /// Whether the object at `path` is a file.
    fn is_file(&self, path: &str) -> bool {
        self.object(path).is_some_and(|object| !object.folder)
    }

    /// Whether the other account may write the object at `path`: it owns it, or a grant lets it.
    fn open(&self, path: &str) -> bool {
        self.object(path)
            .is_some_and(|object| object.owner == Who::O || object.grant.is_some())
    }

    /// Whether the object at `path`, or a folder above it, is open to the other account.
    fn exposed(&self, path: &str) -> bool {
        self.open(path) || above(path).into_iter().any(|folder| self.open(folder))
    }

    /// Whether `who` may add to, rename in and remove from the folder at `path`.
    fn may(&self, who: Who, path: &str) -> bool {
        self.is_folder(path) && (who == Who::P || self.open(path))
    }

    /// The paths of the object `id`.
    fn paths_of(&self, id: Id) -> Vec<String> {
        self.at
            .iter()
            .filter(|(_, at)| **at == id)
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// The identities of the folders above the path `path`, the outermost first.
    fn ids_above(&self, path: &str) -> Vec<Id> {
        above(path)
            .into_iter()
            .filter_map(|folder| self.at.get(folder).copied())
            .collect()
    }

    /// Adds an object at `path`, a new identity.
    fn insert(&mut self, path: &str, folder: bool, owner: Who, lines: Vec<Held>) -> Id {
        let id = self.next;
        self.next += 1;
        self.objects.insert(
            id,
            Object {
                folder,
                owner,
                grant: None,
                lines,
            },
        );
        self.at.insert(path.to_owned(), id);
        id
    }

    /// Takes away the name `path` and every name under it, and each object left with no name.
    fn remove(&mut self, path: &str) {
        let names: Vec<String> = self
            .at
            .keys()
            .filter(|at| under(at, path))
            .cloned()
            .collect();
        for name in names {
            if let Some(id) = self.at.remove(&name)
                && !self.at.values().any(|at| *at == id)
            {
                self.objects.remove(&id);
            }
        }
    }

    /// Moves the name `from`, and every name under it, to `to`.
    fn relocate(&mut self, from: &str, to: &str) {
        let names: Vec<(String, Id)> = self
            .at
            .iter()
            .filter(|(at, _)| under(at, from))
            .map(|(at, id)| (at.clone(), *id))
            .collect();
        for (name, _) in &names {
            self.at.remove(name);
        }
        for (name, id) in names {
            self.at.insert(format!("{to}{}", &name[from.len()..]), id);
        }
    }

    /// Opens the object `id` to the other account, where no grant does yet.
    fn grant(&mut self, id: Id) {
        if self.objects[&id].grant.is_some() {
            return;
        }
        self.grants.push(Grant {
            object: id,
            start: self.time,
            end: None,
            sightings: Vec::new(),
        });
        let grant = self.grants.len() - 1;
        if let Some(object) = self.objects.get_mut(&id) {
            object.grant = Some(grant);
        }
    }

    /// A new line of `who` into the file `id`, naming the session of the file's first line that
    /// names one, or of `key` where none does.
    fn line(&mut self, who: Who, id: Id, key: u32) {
        self.written(who, id, key, false);
    }

    /// A new line of `who` into the file `id`, as [`Play::line`] writes it, or one that names no
    /// session where `blank` says so.
    fn written(&mut self, who: Who, id: Id, key: u32, blank: bool) {
        let number = self.lines.len();
        let object = &self.objects[&id];
        let named = object
            .lines
            .iter()
            .find_map(|held| super::reference::session_of(&self.lines[held.line].text))
            .unwrap_or_else(|| session(key));
        let text = if blank {
            format!("{{\"type\":\"file-history-snapshot\",\"n\":{number},\"by\":\"{who}\"}}\n")
        } else {
            format!("{{\"sessionId\":\"{named}\",\"n\":{number},\"by\":\"{who}\"}}\n")
        };
        let grant = if who == Who::O && object.owner == Who::P {
            object.grant
        } else {
            None
        };
        self.by_text.insert(text.clone(), number);
        self.lines.push(Line {
            text,
            by: who,
            grant,
        });
        if let Some(object) = self.objects.get_mut(&id) {
            object.lines.push(Held {
                line: number,
                copied: false,
            });
        }
    }

    /// Plays the operation `op`: `false` where it does not apply.
    pub(super) fn apply(&mut self, op: &Op) -> bool {
        self.time += 1;
        let applied = self.act(op);
        if applied {
            self.log.push(op.to_string());
            self.relate(op.who());
            if let Some(mut mirror) = self.mirror.take() {
                if let Err(why) = mirror.applied(op, self)
                    && self.disagreed.is_none()
                {
                    self.disagreed = Some(format!("at {op}: {why}"));
                }
                self.mirror = Some(mirror);
            }
        }
        applied
    }

    /// Keeps who put each file under each folder above one of its names, after an operation of
    /// `who`; a sighting through a folder that the file left is then out, taken out by `who`.
    fn relate(&mut self, who: Option<Who>) {
        let Some(who) = who else {
            return;
        };
        let mut now: BTreeSet<(Id, Id)> = BTreeSet::new();
        for (path, id) in &self.at {
            if !self.objects[id].folder {
                for folder in self.ids_above(path) {
                    now.insert((*id, folder));
                }
            }
        }
        let gone: BTreeSet<(Id, Id)> = self
            .put
            .keys()
            .filter(|pair| !now.contains(pair))
            .copied()
            .collect();
        for pair in &gone {
            self.put.remove(pair);
        }
        for pair in now {
            self.put.entry(pair).or_insert((who, self.time));
        }
        let mut changes = Vec::new();
        for (index, grant) in self.grants.iter().enumerate() {
            let file = grant.object;
            for (at, reach) in grant.sightings.iter().enumerate() {
                // What the other account does with a file it may move needs a folder open to it:
                // the oracle follows the file to the folder whose pass reaches it.
                let follow = |way: Way| {
                    (who == Who::O)
                        .then(|| self.context(file))
                        .flatten()
                        .map(|folder| Reach::Pending {
                            folder,
                            way: Way { put: false, ..way },
                            moved: true,
                        })
                };
                let changed = match *reach {
                    Reach::Pending { folder, way, .. } if gone.contains(&(file, folder)) => {
                        follow(way).unwrap_or(Reach::Out {
                            folder: Some(folder),
                            way,
                            by: who,
                        })
                    }
                    _ => continue,
                };
                changes.push((index, at, changed));
            }
        }
        for (index, at, changed) in changes {
            self.grants[index].sightings[at] = changed;
        }
    }

    /// The folder whose pass reaches the file `file` after the other account moved it or gave it
    /// its name: of the folders above one of its names, from the listed folder down, the outermost
    /// that a tick saw refused since it last passed, or else the outermost open to the other
    /// account.
    fn context(&self, file: Id) -> Option<Id> {
        let listed: BTreeSet<Id> = LISTED
            .iter()
            .flat_map(|listed| [(*listed).to_owned(), format!("{listed}-away")])
            .filter_map(|path| self.at.get(&path).copied())
            .collect();
        let mut open = None;
        for path in self.paths_of(file) {
            let above = self.ids_above(&path);
            let Some(start) = above.iter().position(|id| listed.contains(id)) else {
                continue;
            };
            for folder in &above[start..] {
                if self.marked_since(*folder) {
                    return Some(*folder);
                }
                let object = &self.objects[folder];
                if open.is_none() && (object.owner == Who::O || object.grant.is_some()) {
                    open = Some(*folder);
                }
            }
        }
        open
    }

    /// Whether a tick saw the folder `folder` refused since a tick last found it passing with no
    /// folder under it refused.
    fn marked_since(&self, folder: Id) -> bool {
        self.last_refused.get(&folder).is_some_and(|refused| {
            self.last_clear
                .get(&folder)
                .is_none_or(|clear| clear < refused)
        })
    }

    /// Whether the person put the file `file`, which a look found before, under the folder
    /// `folder` after the last look that found it there.
    fn put_out_of_sight(&self, file: Id, folder: Id) -> bool {
        self.put.get(&(file, folder)).is_some_and(|(who, when)| {
            *who == Who::P
                && self
                    .found_first
                    .get(&file)
                    .is_some_and(|found| found < when)
                && self
                    .found_under
                    .get(&(file, folder))
                    .is_none_or(|found| found < when)
        })
    }

    /// The body of [`Play::apply`].
    #[expect(clippy::too_many_lines, reason = "one arm for each operation")]
    fn act(&mut self, op: &Op) -> bool {
        match op {
            Op::Tick if self.running => self.tick(None),
            Op::Short(n) if self.running => self.tick(Some(*n)),
            Op::Tick | Op::Short(_) => return false,
            Op::Write(who, file) => {
                let Some(&id) = self.at.get(file) else {
                    return false;
                };
                let object = &self.objects[&id];
                let Some(key) = key_of(last_name(file).trim_end_matches(".hidden")) else {
                    return false;
                };
                if object.folder
                    || (*who == Who::P && object.owner == Who::O)
                    || (*who == Who::O && object.owner == Who::P && object.grant.is_none())
                {
                    return false;
                }
                self.line(*who, id, key);
            }
            Op::New(who, folder, key) | Op::Blank(who, folder, key) => {
                let file = format!("{folder}/k{key}");
                if !self.may(*who, folder)
                    || self.at.contains_key(&file)
                    || self
                        .object(folder)
                        .is_some_and(|object| *who == Who::P && object.owner == Who::O)
                {
                    return false;
                }
                let id = self.insert(&file, false, *who, Vec::new());
                self.written(*who, id, *key, matches!(op, Op::Blank(..)));
            }
            Op::Grant(path, deep) | Op::Take(path, deep) => {
                if !self.at.contains_key(path) || path == "aside" {
                    return false;
                }
                let ids: Vec<Id> = if *deep {
                    self.at
                        .iter()
                        .filter(|(at, _)| under(at, path))
                        .map(|(_, id)| *id)
                        .collect()
                } else {
                    vec![self.at[path]]
                };
                for id in ids {
                    if matches!(op, Op::Grant(..)) {
                        self.grant(id);
                    } else if let Some(grant) = self.objects[&id].grant {
                        self.grants[grant].end = Some(self.time);
                        if let Some(object) = self.objects.get_mut(&id) {
                            object.grant = None;
                        }
                        self.denied.remove(&id);
                    }
                }
            }
            Op::Hide(file) | Op::Unhide(file) => {
                let hidden = format!("{file}.hidden");
                let (from, to) = if matches!(op, Op::Hide(_)) {
                    (file.clone(), hidden)
                } else {
                    (hidden, file.clone())
                };
                if !self.is_file(&from) || self.at.contains_key(&to) || !self.open(parent(file)) {
                    return false;
                }
                self.relocate(&from, &to);
            }
            Op::Deny(folder) | Op::Allow(folder) => {
                if !self.is_folder(folder) || !self.open(folder) {
                    return false;
                }
                let id = self.at[folder];
                if matches!(op, Op::Deny(_)) {
                    self.denied.insert(id);
                } else {
                    self.denied.remove(&id);
                }
            }
            Op::Rename(who, folder, name) => {
                let to = match parent(folder) {
                    "" => name.clone(),
                    holder => format!("{holder}/{name}"),
                };
                if !self.is_folder(folder)
                    || FIXED.contains(&folder.as_str())
                    || self.at.contains_key(&to)
                    || !self.may(*who, parent(folder))
                {
                    return false;
                }
                self.relocate(folder, &to);
            }
            Op::Move(who, from, folder) => {
                let to = format!("{folder}/{}", last_name(from));
                if !self.at.contains_key(from)
                    || !self.is_folder(folder)
                    || FIXED.contains(&from.as_str())
                    || under(folder, from)
                    || parent(from) == folder
                    || !self.may(*who, parent(from))
                    || !self.may(*who, folder)
                {
                    return false;
                }
                if self.at.contains_key(&to) {
                    if self.is_folder(from) || self.is_folder(&to) {
                        return false;
                    }
                    self.remove(&to);
                }
                self.relocate(from, &to);
            }
            Op::Copy(who, file, folder) => {
                let to = format!("{folder}/{}", last_name(file));
                if !self.is_file(file)
                    || !self.is_folder(folder)
                    || parent(file) == folder
                    || (*who == Who::O && !self.open(file))
                    || !self.may(*who, folder)
                    || self.is_folder(&to)
                {
                    return false;
                }
                let copied = *who == Who::P;
                let lines: Vec<Held> = self.objects[&self.at[file]]
                    .lines
                    .iter()
                    .map(|held| Held {
                        line: held.line,
                        copied: copied || held.copied,
                    })
                    .collect();
                self.remove(&to);
                self.insert(&to, false, *who, lines);
            }
            Op::Delete(who, path) => {
                if !self.at.contains_key(path)
                    || FIXED.contains(&path.as_str())
                    || !self.may(*who, parent(path))
                {
                    return false;
                }
                self.remove(path);
            }
            Op::Make(who, folder) => {
                if self.at.contains_key(folder)
                    || LISTED
                        .iter()
                        .any(|listed| under(listed, folder) || *folder == format!("{listed}-away"))
                    || !self.may(*who, parent(folder))
                {
                    return false;
                }
                self.insert(folder, true, *who, Vec::new());
            }
            Op::Away(listed) | Op::Back(listed) => {
                let away = format!("{listed}-away");
                let (from, to) = if matches!(op, Op::Away(_)) {
                    (listed.clone(), away)
                } else {
                    (away, listed.clone())
                };
                if !LISTED.contains(&listed.as_str())
                    || !self.at.contains_key(&from)
                    || self.at.contains_key(&to)
                {
                    return false;
                }
                self.relocate(&from, &to);
            }
            Op::Stop => {
                if !self.running {
                    return false;
                }
                self.running = false;
            }
            Op::Start => {
                if self.running {
                    return false;
                }
                self.running = true;
                self.model.start();
            }
            Op::Link(who, file, folder) => {
                let to = format!("{folder}/{}", last_name(file));
                if !self.is_file(file) || !self.may(*who, folder) || self.at.contains_key(&to) {
                    return false;
                }
                let id = self.at[file];
                self.at.insert(to, id);
            }
            Op::Swap(who, one, other) => {
                if one == other
                    || !self.is_file(one)
                    || !self.is_file(other)
                    || !self.may(*who, parent(one))
                    || !self.may(*who, parent(other))
                {
                    return false;
                }
                let (first, second) = (self.at[one], self.at[other]);
                self.at.insert(one.clone(), second);
                self.at.insert(other.clone(), first);
            }
            Op::Replace(file) => {
                if !self.is_file(file)
                    || !self.open(parent(file))
                    || key_of(last_name(file).trim_end_matches(".hidden")).is_none()
                {
                    return false;
                }
                self.put_in_place(file);
            }
            Op::Turn(file) | Op::Flick(file) | Op::Slip(file) => {
                if !self.is_file(file)
                    || key_of(last_name(file).trim_end_matches(".hidden")).is_none()
                    || self.turning(self.at[file])
                    || if matches!(op, Op::Slip(_)) {
                        self.open(parent(file))
                    } else {
                        self.open(file)
                    }
                {
                    return false;
                }
                let id = self.at[file];
                match op {
                    Op::Turn(_) => self.turns.push(id),
                    Op::Flick(_) => self.flicks.push(id),
                    _ => self.slips.push(id),
                }
            }
        }
        true
    }

    /// Whether the judgement of the file `id` turns on the next tick, or another file takes its
    /// place then.
    fn turning(&self, id: Id) -> bool {
        self.turns.contains(&id) || self.flicks.contains(&id) || self.slips.contains(&id)
    }

    /// The other account puts a file of its own in the place of the file at `file`, with its lines
    /// and one more line of its own.
    fn put_in_place(&mut self, file: &str) {
        let Some(key) = key_of(last_name(file).trim_end_matches(".hidden")) else {
            return;
        };
        let lines: Vec<Held> = self.objects[&self.at[file]]
            .lines
            .iter()
            .map(|held| Held {
                line: held.line,
                copied: false,
            })
            .collect();
        self.remove(file);
        let id = self.insert(file, false, Who::O, lines);
        self.line(Who::O, id, key);
    }

    /// The identity that a tick gives the object `id` at `path`.
    fn seen_id(&mut self, id: Id, path: &str) -> Id {
        if !self.fleeting {
            return id;
        }
        let next = (1 << 32) + self.path_ids.len() as Id;
        *self.path_ids.entry(path.to_owned()).or_insert(next)
    }

    /// What a tick sees, with the identity of the tree of each identity that it gives.
    fn sight(&mut self, turning: &Turning) -> (Sight, BTreeMap<Id, Id>) {
        let mut ids = BTreeMap::new();
        let mut sight = Sight::default();
        for listed in LISTED {
            let Some(&id) = self.at.get(listed) else {
                sight.listed.push(Listed::Away);
                continue;
            };
            let seen = self.seen_id(id, listed);
            ids.insert(seen, id);
            if self.exposed(listed) {
                sight.listed.push(Listed::Refused {
                    id: seen,
                    own: self.objects[&id].owner == Who::P,
                });
                continue;
            }
            let mut items = Vec::new();
            self.walk(listed, &[seen], turning, &mut items, &mut ids);
            sight.listed.push(Listed::Walked { id: seen, items });
        }
        (sight, ids)
    }

    /// The walk of the folder at `folder`, whose folders above and itself have the identities
    /// `above`, in the order of the walk of the importer, with what turns on the tick between the
    /// walk and the reads, `turning`.
    fn walk(
        &mut self,
        folder: &str,
        above: &[Id],
        turning: &Turning,
        items: &mut Vec<Item>,
        ids: &mut BTreeMap<Id, Id>,
    ) {
        let children: Vec<(String, Id)> = self
            .at
            .iter()
            .filter(|(at, _)| parent(at) == folder)
            .map(|(at, id)| (at.clone(), *id))
            .collect();
        let mut files: Vec<(u32, String, Id)> = children
            .iter()
            .filter(|(_, id)| !self.objects[id].folder)
            .filter_map(|(at, id)| Some((key_of(last_name(at))?, at.clone(), *id)))
            .collect();
        files.sort();
        for (key, path, id) in files {
            let object = &self.objects[&id];
            let own = object.owner == Who::P;
            let open = self.open(&path);
            let refused = (open && !turning.quiet.contains(&id)) || turning.flicked.contains(&id);
            let refused_after = open && !turning.flicked.contains(&id);
            let gone = turning.slipped.contains(&path);
            let lines = object
                .lines
                .iter()
                .map(|held| self.lines[held.line].text.clone())
                .collect();
            let seen = self.seen_id(id, &path);
            ids.insert(seen, id);
            items.push(Item {
                id: seen,
                path,
                above: above.to_vec(),
                own,
                refused,
                refused_after,
                gone,
                kind: Kind::Transcript(File {
                    key: session(key),
                    lines,
                }),
            });
        }
        // The files of other names, which a walk opens under a marked folder that passes.
        for (path, id) in &children {
            let object = &self.objects[id];
            if object.folder || key_of(last_name(path)).is_some() {
                continue;
            }
            let own = object.owner == Who::P;
            let seen = self.seen_id(*id, path);
            ids.insert(seen, *id);
            items.push(Item {
                id: seen,
                path: path.clone(),
                above: above.to_vec(),
                own,
                refused: false,
                refused_after: false,
                gone: false,
                kind: Kind::Other,
            });
        }
        for (path, id) in children {
            if !self.objects[&id].folder {
                continue;
            }
            let refused = self.open(&path);
            let seen = self.seen_id(id, &path);
            ids.insert(seen, id);
            items.push(Item {
                id: seen,
                path: path.clone(),
                above: above.to_vec(),
                own: self.objects[&id].owner == Who::P,
                refused,
                refused_after: refused,
                gone: false,
                kind: Kind::Folder,
            });
            if !refused {
                let mut inner = above.to_vec();
                inner.push(seen);
                self.walk(&path, &inner, turning, items, ids);
            }
        }
    }

    /// A tick of the importer, stopped short by the store where `short` says so.
    fn tick(&mut self, short: Option<usize>) {
        let turned: BTreeSet<Id> = std::mem::take(&mut self.turns).into_iter().collect();
        let fresh = |play: &Self, id: &Id| {
            play.objects
                .get(id)
                .is_some_and(|object| object.owner == Who::P && object.grant.is_none())
        };
        let quiet: BTreeSet<Id> = turned
            .iter()
            .copied()
            .filter(|id| fresh(self, id))
            .collect();
        let flicked: BTreeSet<Id> = std::mem::take(&mut self.flicks)
            .into_iter()
            .filter(|id| fresh(self, id))
            .collect();
        // Each file that another file takes the place of, at its first path, where its folder is
        // not open to the other account yet.
        let slipped: Vec<(Id, String)> = std::mem::take(&mut self.slips)
            .into_iter()
            .filter_map(|id| Some((id, self.paths_of(id).into_iter().next()?)))
            .filter(|(_, path)| !self.open(parent(path)))
            .collect();
        for id in turned.iter().chain(&flicked) {
            let Some(path) = self.paths_of(*id).into_iter().next() else {
                continue;
            };
            let Some(key) = key_of(last_name(&path).trim_end_matches(".hidden")) else {
                continue;
            };
            self.grant(*id);
            self.line(Who::O, *id, key);
        }
        let turning = Turning {
            quiet,
            flicked: flicked.clone(),
            slipped: slipped.iter().map(|(_, path)| path.clone()).collect(),
        };
        let (sight, ids) = self.sight(&turning);
        let ticked = self.model.tick(&sight, short);
        self.saw(&sight, &ids, short.is_some(), &ticked);
        let world = |id: &Id| ids.get(id).copied().unwrap_or(*id);
        // The judgement after a read sees a grant made since the walk: a tick judges each file
        // that it judged before a read after that read too. A grant that stands at the judgement
        // before a read alone is seen by each judgement, which refuses before the read.
        let judged: BTreeSet<&Id> = ticked.judged.iter().chain(&ticked.read).collect();
        for id in judged {
            let id = world(id);
            if (turned.contains(&id) || flicked.contains(&id))
                && let Some(grant) = self.objects.get(&id).and_then(|object| object.grant)
            {
                self.grants[grant].sightings.push(Reach::Direct(self.time));
            }
        }
        // The grants that stood at the judgement before a read alone are taken back.
        for id in &flicked {
            if let Some(grant) = self.objects.get(id).and_then(|object| object.grant) {
                self.grants[grant].end = Some(self.time);
                if let Some(object) = self.objects.get_mut(id) {
                    object.grant = None;
                }
            }
        }
        for (id, text) in &ticked.handed {
            // A line is handed on only from a file that the tick read.
            if !ticked.read.contains(id) && self.unread_handed.is_none() {
                self.unread_handed = Some(format!(
                    "the line {} is handed on from {id}, which the tick did not read, after: {}",
                    self.by_text[text],
                    self.played()
                ));
            }
            let keys = keys_of(&sight, id);
            let id = world(id);
            let line = self.by_text[text];
            self.handed.push((line, id));
            if self.lines[line].by == Who::O {
                let excuses = self.excuses(line, id, &keys);
                self.others.push((line, excuses));
            }
        }
        self.hold_shown(&sight, &ids);
        // What this tick found counts as read from the next tick on.
        self.ever_one.extend(self.named_ones.keys().copied());
        for session in std::mem::take(&mut self.seen_now) {
            self.session_seen.insert(session, self.time);
        }
        for (_, text) in &ticked.passed {
            self.passed.insert(self.by_text[text]);
        }
        for (_, text) in &ticked.presumed {
            self.presumed.insert(self.by_text[text]);
        }
        self.last_sight = Some((sight, ids));
        // Another file in the place of each file that slipped, put there between the walk and the
        // reads through a grant on its folder.
        self.slipped.clear();
        for (_, path) in slipped {
            let folder = self.at[parent(&path)];
            self.grant(folder);
            self.put_in_place(&path);
            self.slipped.push(path);
        }
        if !self.slipped.is_empty() {
            self.relate(Some(Who::O));
        }
    }

    /// What a tick saw: the grants that it saw at a read of a file that `ticked` names or through a
    /// refused folder, the folders that it found passing again, and the file of each session that
    /// it found alone.
    #[expect(clippy::too_many_lines, reason = "one pass over what the tick saw")]
    fn saw(&mut self, sight: &Sight, ids: &BTreeMap<Id, Id>, short: bool, ticked: &Ticked) {
        let world = |id: &Id| ids.get(id).copied().unwrap_or(*id);
        // The files that a judgement at a read refused, before the read or after it: a tick
        // judges each file that it judged before a read after that read too.
        let seen: BTreeSet<Id> = sight
            .listed
            .iter()
            .filter_map(|listed| match listed {
                Listed::Walked { items, .. } => Some(items),
                _ => None,
            })
            .flatten()
            .filter(|item| (item.refused || item.refused_after) && ticked.judged.contains(&item.id))
            .map(|item| item.id)
            .collect();
        let refused_file = |item: &Item| item.file().is_some() && seen.contains(&item.id);
        let mut refused: BTreeSet<Id> = BTreeSet::new();
        let mut entered: BTreeSet<Id> = BTreeSet::new();
        // Each file found, refused or not and by any name, with the folders above each of its
        // names, in the order of the walk.
        let mut found: BTreeMap<Id, Vec<Vec<Id>>> = BTreeMap::new();
        // Each file found under the name of a transcript, refused or not.
        let mut named: BTreeSet<Id> = BTreeSet::new();
        // The folders over a folder that the tick refused: each keeps its mark.
        let mut clouded: BTreeSet<Id> = BTreeSet::new();
        // The files of each session that the person or the system owns, by the first line that
        // names a session.
        let mut of: BTreeMap<String, BTreeSet<Id>> = BTreeMap::new();
        let mut first: BTreeMap<Id, &Item> = BTreeMap::new();
        for (index, listed) in sight.listed.iter().enumerate() {
            match listed {
                Listed::Away => {}
                Listed::Refused { id, .. } => {
                    refused.insert(world(id));
                    self.note(world(id), LISTED[index]);
                }
                Listed::Walked { id, items } => {
                    entered.insert(world(id));
                    self.note(world(id), LISTED[index]);
                    for item in items {
                        let id = world(&item.id);
                        self.note(id, &item.path);
                        let above: Vec<Id> = item.above.iter().map(world).collect();
                        if matches!(item.kind, Kind::Folder) {
                            if item.refused {
                                refused.insert(id);
                                clouded.extend(above.iter().copied());
                            } else {
                                entered.insert(id);
                            }
                            continue;
                        }
                        if refused_file(item) {
                            refused.insert(id);
                        }
                        found.entry(id).or_default().push(above.clone());
                        let Some(file) = item.file() else {
                            continue;
                        };
                        named.insert(id);
                        for folder in &above {
                            self.found_under.insert((id, *folder), self.time);
                        }
                        self.found_first.entry(id).or_insert(self.time);
                        // A file whose read finds another file at its path is not read, and
                        // the tick binds no session to it: it stays the file of a session that
                        // the tick before bound to it.
                        let names = file.named().is_some_and(|session| session == file.key);
                        if item.own && !refused_file(item) && !item.gone && names {
                            self.seen_now.insert(file.key.clone());
                        }
                        if item.own
                            && (!item.gone || self.named_ones.contains_key(&id))
                            && let Some(session) = file.named()
                        {
                            of.entry(session).or_default().insert(id);
                            first.entry(id).or_insert(item);
                        }
                    }
                }
            }
        }
        for index in 0..self.grants.len() {
            let object = self.grants[index].object;
            if self.objects.get(&object).is_none_or(|object| object.folder) {
                continue;
            }
            // What a tick saw through a folder that this tick finds passing.
            let mut sightings = std::mem::take(&mut self.grants[index].sightings);
            let under = |folder: Id| {
                found
                    .get(&object)
                    .is_some_and(|names| names.iter().any(|above| above.contains(&folder)))
            };
            for reach in &mut sightings {
                *reach = match *reach {
                    // A file that lies under the folder and that the walk did not find lies under
                    // a folder below that the tick refuses, so the folder keeps its mark.
                    Reach::Pending { folder, moved, .. } if entered.contains(&folder) => {
                        if !under(folder) {
                            *reach
                        } else if moved && !self.marked_since(folder) {
                            Reach::Slipped
                        } else {
                            Reach::Through(self.time)
                        }
                    }
                    Reach::Out {
                        folder: Some(folder),
                        way,
                        by,
                    } if entered.contains(&folder) => {
                        if under(folder) && self.marked_since(folder) {
                            Reach::Through(self.time)
                        } else {
                            Reach::Out {
                                folder: None,
                                way,
                                by,
                            }
                        }
                    }
                    other => other,
                };
            }
            self.grants[index].sightings = sightings;
            let grant = &self.grants[index];
            if grant.end.is_some() || grant.start >= self.time {
                continue;
            }
            let mut sightings = Vec::new();
            if refused.contains(&object) {
                sightings.push(Reach::Direct(self.time));
            }
            for path in self.paths_of(object) {
                for folder in self.ids_above(&path) {
                    if refused.contains(&folder) {
                        // The model binds a session where the walk finds its file, so a file that
                        // the tick finds under the name of a transcript, which lies outside the
                        // folder that it refuses, is out of the reach of that folder.
                        let at_once = !named.contains(&object)
                            && self
                                .ones
                                .get(&object)
                                .is_some_and(|above| above.contains(&folder));
                        sightings.push(if at_once {
                            Reach::Through(self.time)
                        } else {
                            Reach::Pending {
                                folder,
                                way: Way {
                                    put: self.put_out_of_sight(object, folder),
                                    linked: self.paths_of(object).len() > 1,
                                },
                                moved: false,
                            }
                        });
                    }
                }
            }
            self.grants[index].sightings.extend(sightings);
        }
        // The marks of the sessions that this tick makes for certain: the file that the tick before
        // bound a session to is refused, or a folder over it where the tick before found it is
        // refused and the tick does not find it under another name.
        if !self.fleeting {
            for (file, session) in &self.named_ones {
                let over = self
                    .ones
                    .get(file)
                    .is_some_and(|above| above.iter().any(|folder| refused.contains(folder)));
                if refused.contains(file) || (over && !named.contains(file)) {
                    self.session_marked.insert(session.clone(), self.time);
                }
            }
        }
        for folder in refused {
            self.last_refused.insert(folder, self.time);
        }
        for folder in entered {
            if !clouded.contains(&folder) {
                self.last_clear.insert(folder, self.time);
            }
        }
        // The one file of each session, for the tick after this one. A file that passes with the
        // name of its session is bound by a tick that the store does not stop short, and a refused
        // file is marked, so a refusal of a folder above either reaches it at once.
        let mut ones = BTreeMap::new();
        let mut named_ones = BTreeMap::new();
        if !short {
            for (session, files) in of {
                let mut files = files.into_iter();
                let (Some(file), None) = (files.next(), files.next()) else {
                    continue;
                };
                let Some(item) = first.get(&file) else {
                    continue;
                };
                let named = item.file().is_some_and(|it| it.key == session);
                if named || refused_file(item) {
                    ones.insert(file, item.above.iter().map(world).collect());
                }
                if named && !refused_file(item) {
                    named_ones.insert(file, session);
                }
            }
        }
        self.ones = ones;
        self.named_ones = named_ones;
    }

    /// Notes that a tick saw the object `id` at `path`.
    fn note(&mut self, id: Id, path: &str) {
        self.seen_at.entry(id).or_default().insert(path.to_owned());
        self.held_at.entry(path.to_owned()).or_default().insert(id);
    }

    /// Whether the object `id`, or a folder above one of its names, was seen at more than one
    /// path, or at a path at which another object was seen.
    fn churned(&self, id: Id) -> bool {
        let churned = |id: &Id| {
            self.seen_at.get(id).is_some_and(|paths| {
                paths.len() > 1
                    || paths
                        .iter()
                        .any(|path| self.held_at.get(path).is_some_and(|held| held.len() > 1))
            })
        };
        churned(&id)
            || self
                .paths_of(id)
                .iter()
                .any(|path| self.ids_above(path).iter().any(churned))
    }

    /// Settles the play: the importer runs until a tick finds nothing more to do, and another file
    /// took the place of none between its walk and its reads.
    pub(super) fn settle(&mut self) {
        if !self.running {
            assert!(self.apply(&Op::Start));
        }
        for _ in 0..SETTLE_MOST {
            let (handed, passed) = (self.handed.len(), self.passed.len());
            assert!(self.apply(&Op::Tick));
            if self.handed.len() == handed && self.passed.len() == passed && self.slipped.is_empty()
            {
                break;
            }
        }
    }

    /// The lines of the other account that the model handed on, each with its excuses, in the
    /// order handed.
    pub(super) fn other_handed(&self) -> Vec<(usize, Vec<Excuse>)> {
        self.others.clone()
    }

    /// The excuses of the line `line` of the other account, handed on now from the file `file`,
    /// which the tick found under the names of the sessions `keys`.
    fn excuses(&self, line: usize, file: Id, keys: &BTreeSet<String>) -> Vec<Excuse> {
        let mut excuses = Vec::new();
        if self.objects[&file]
            .lines
            .iter()
            .any(|held| held.line == line && held.copied)
            && !(!keys.is_empty() && keys.iter().all(|key| self.marked_unread(key)))
        {
            excuses.push(Excuse::Copied);
        }
        if let Some(grant) = self.lines[line].grant.map(|grant| &self.grants[grant]) {
            if grant.sightings.is_empty() {
                excuses.push(Excuse::Unseen);
            } else if !grant.reached() {
                // Each sighting through a folder that did not reach the file, by its excuse.
                let never_read = !self.ever_one.contains(&file);
                let each: Option<BTreeSet<Excuse>> = grant
                    .sightings
                    .iter()
                    .map(|reach| reach.excuse(never_read))
                    .collect();
                excuses.extend(each.into_iter().flatten());
            }
        }
        if self.fleeting && self.churned(file) {
            excuses.push(Excuse::Fleeting);
        }
        excuses
    }

    /// Whether a tick marked the session `key` for certain, and no tick found a passing transcript
    /// of it under its name since, before the tick now.
    fn marked_unread(&self, key: &str) -> bool {
        self.session_marked
            .get(key)
            .is_some_and(|marked| self.session_seen.get(key).is_none_or(|seen| seen < marked))
    }

    /// The lines of the person handed on, by number, in the order handed.
    pub(super) fn person_handed(&self) -> Vec<usize> {
        self.handed
            .iter()
            .filter(|(line, _)| self.lines[*line].by == Who::P)
            .map(|(line, _)| *line)
            .collect()
    }

    /// The lines passed over, by number.
    pub(super) fn passed(&self) -> Vec<usize> {
        self.passed.iter().copied().collect()
    }

    /// The oracle of the meaning: each line handed on comes from a file that its tick read, each
    /// line of the other account handed on has an excuse, and each line of the person in the one
    /// file of its session in the last sight, which passes and has the name of its session and a
    /// first line that names a session and names it, is handed on, passed over or taken as read;
    /// and each line of the other account that a reader may show after a tick has an excuse then.
    /// It settles the play first.
    pub(super) fn check(&mut self) -> Result<(), String> {
        self.settle();
        if let Some(why) = self
            .unread_handed
            .as_ref()
            .or(self.shown_unexcused.as_ref())
        {
            return Err(why.clone());
        }
        for (line, excuses) in self.other_handed() {
            if excuses.is_empty() {
                return Err(format!(
                    "the line {line} of the other account is handed on with no excuse after: {}",
                    self.played()
                ));
            }
        }
        if self.fleeting {
            return Ok(());
        }
        let Some((sight, ids)) = &self.last_sight else {
            return Ok(());
        };
        let world = |id: &Id| ids.get(id).copied().unwrap_or(*id);
        let mut of: BTreeMap<String, BTreeSet<Id>> = BTreeMap::new();
        let mut first: BTreeMap<Id, &Item> = BTreeMap::new();
        for listed in &sight.listed {
            let Listed::Walked { items, .. } = listed else {
                continue;
            };
            for item in items.iter().filter(|item| item.own) {
                if let Some(session) = item.file().and_then(File::named) {
                    of.entry(session).or_default().insert(world(&item.id));
                    first.entry(world(&item.id)).or_insert(item);
                }
            }
        }
        let handed: BTreeSet<usize> = self.handed.iter().map(|(line, _)| *line).collect();
        for (session, files) in of {
            let mut files = files.into_iter();
            let (Some(id), None) = (files.next(), files.next()) else {
                continue;
            };
            let item = first[&id];
            if item.refused
                || item.refused_after
                || item.file().is_none_or(|file| file.key != session)
            {
                continue;
            }
            for held in &self.objects[&id].lines {
                let line = held.line;
                if self.lines[line].by == Who::P
                    && !handed.contains(&line)
                    && !self.passed.contains(&line)
                    && !self.presumed.contains(&line)
                {
                    return Err(format!(
                        "the line {line} of the person in the one file {} of its session is not \
                         handed on after: {}",
                        item.path,
                        self.played()
                    ));
                }
            }
        }
        Ok(())
    }
}

/// One drawn step: a choice that [`Play::resolve`] turns into operations on the tree as it stands.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// A tick, or a start where the importer is stopped.
    Tick,
    /// A tick stopped short.
    Short(u8),
    /// A line, of the other account where it is true.
    Write(bool, u8),
    /// A new transcript.
    New(bool, u8, u8),
    /// A grant, deep where it is true.
    Grant(u8, bool),
    /// A grant taken back.
    Take(u8, bool),
    /// A name hidden or given back.
    Hide(u8),
    /// A listing denied or allowed.
    Deny(u8),
    /// A folder renamed.
    Rename(bool, u8, u8),
    /// A place moved.
    Move(bool, u8, u8),
    /// A file copied.
    Copy(bool, u8, u8),
    /// A place deleted.
    Delete(bool, u8),
    /// A folder made.
    Make(bool, u8),
    /// A listed folder away or back.
    Away(u8),
    /// A stop.
    Stop,
    /// A hard link.
    Link(bool, u8, u8),
    /// Two files swapped.
    Swap(bool, u8, u8),
    /// A file replaced by one of the other account's.
    Replace(u8),
    /// A turn of the judgement between the walk and the read.
    Turn(u8),
    /// A new transcript whose line names no session.
    Blank(bool, u8, u8),
    /// Another file in the place of a file between the walk and the read.
    Slip(u8),
    /// A grant that stands at the judgement before a read alone.
    Flick(u8),
    /// The folder of a file refused, a line of the other account, and the person's rename, copy
    /// or move.
    Refuse(u8, u8, u8),
    /// The folder of a file refused, a line of the other account, a tick, a stop and a start, the
    /// listed folder away, or the folder moved into the other listed folder that then goes away,
    /// a tick, the person's copy out, a tick, a line of the other account, the same copy, a tick.
    Shape(u8, u8, u8),
    /// The person's last copy again.
    Again,
    /// A new transcript of the person, then, before a tick, a grant on a folder above it, deep,
    /// and a line of the other account; a tick, and the grant taken back.
    Fresh(u8, u8, u8),
}

/// The steps, weighted toward ticks, lines, grants and copies, where the orders that matter lie.
pub(super) fn step() -> impl Strategy<Value = Step> {
    let pick = any::<u8>;
    let who = any::<bool>;
    prop_oneof![
        10 => Just(Step::Tick),
        2 => (0..3_u8).prop_map(Step::Short),
        12 => (who(), pick()).prop_map(|(other, file)| Step::Write(other, file)),
        2 => (who(), pick(), pick()).prop_map(|(other, folder, key)| Step::New(other, folder, key)),
        6 => (pick(), any::<bool>()).prop_map(|(place, deep)| Step::Grant(place, deep)),
        5 => (pick(), any::<bool>()).prop_map(|(place, deep)| Step::Take(place, deep)),
        2 => pick().prop_map(Step::Hide),
        1 => pick().prop_map(Step::Deny),
        3 => (who(), pick(), pick()).prop_map(|(other, folder, name)| Step::Rename(other, folder, name)),
        4 => (who(), pick(), pick()).prop_map(|(other, place, to)| Step::Move(other, place, to)),
        6 => (who(), pick(), pick()).prop_map(|(other, file, to)| Step::Copy(other, file, to)),
        2 => (who(), pick()).prop_map(|(other, place)| Step::Delete(other, place)),
        2 => (who(), pick()).prop_map(|(other, folder)| Step::Make(other, folder)),
        2 => pick().prop_map(Step::Away),
        3 => Just(Step::Stop),
        2 => (who(), pick(), pick()).prop_map(|(other, file, to)| Step::Link(other, file, to)),
        2 => (who(), pick(), pick()).prop_map(|(other, one, two)| Step::Swap(other, one, two)),
        1 => pick().prop_map(Step::Replace),
        2 => pick().prop_map(Step::Turn),
        1 => (who(), pick(), pick()).prop_map(|(other, folder, key)| Step::Blank(other, folder, key)),
        1 => pick().prop_map(Step::Slip),
        2 => pick().prop_map(Step::Flick),
        3 => (pick(), pick(), pick()).prop_map(|(file, how, to)| Step::Refuse(file, how, to)),
        3 => (pick(), pick(), pick()).prop_map(|(file, how, to)| Step::Shape(file, how, to)),
        3 => Just(Step::Again),
        3 => (pick(), pick(), pick()).prop_map(|(folder, key, up)| Step::Fresh(folder, key, up)),
    ]
}

impl Play {
    /// The paths that `keep` takes, in their order.
    fn paths(&self, keep: impl Fn(&str, &Object) -> bool) -> Vec<String> {
        self.at
            .iter()
            .filter(|(path, id)| keep(path, &self.objects[id]))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// The operations of `step` on the tree as it stands, each of which may still not apply.
    pub(super) fn resolve(&self, step: &Step) -> Vec<Op> {
        let pick = |paths: Vec<String>, n: u8| -> Option<String> {
            (!paths.is_empty()).then(|| paths[usize::from(n) % paths.len()].clone())
        };
        let who = |other: bool| if other { Who::O } else { Who::P };
        let named =
            |path: &str, object: &Object| !object.folder && key_of(last_name(path)).is_some();
        let folders = self.paths(|_, object| object.folder);
        let movable = |path: &str| !FIXED.contains(&path);
        let one = |op: Option<Op>| -> Vec<Op> { op.into_iter().collect() };
        match *step {
            Step::Tick if self.running => vec![Op::Tick],
            Step::Tick => vec![Op::Start],
            Step::Short(n) => vec![Op::Short(usize::from(n))],
            Step::Write(other, n) => {
                let files = self.paths(|path, object| {
                    !object.folder && (!other || (self.open(path) && object.owner == Who::P))
                });
                one(pick(files, n).map(|file| Op::Write(who(other), file)))
            }
            Step::New(other, n, key) => {
                let key = u32::from(key) % KEYS + 1;
                one(pick(folders, n).map(|folder| Op::New(who(other), folder, key)))
            }
            Step::Grant(n, deep) => {
                one(pick(self.paths(|path, _| path != "aside"), n)
                    .map(|place| Op::Grant(place, deep)))
            }
            Step::Take(n, deep) => one(pick(self.paths(|_, object| object.grant.is_some()), n)
                .map(|place| Op::Take(place, deep))),
            Step::Hide(n) => {
                let files = self.paths(|path, object| !object.folder && self.open(parent(path)));
                one(
                    pick(files, n).map(|file| match file.strip_suffix(".hidden") {
                        Some(name) => Op::Unhide(name.to_owned()),
                        None => Op::Hide(file),
                    }),
                )
            }
            Step::Deny(n) => one(pick(
                self.paths(|path, object| object.folder && self.open(path)),
                n,
            )
            .map(Op::Deny)),
            Step::Rename(other, n, name) => {
                let movable_folders = self.paths(|path, object| object.folder && movable(path));
                one(pick(movable_folders, n).map(|folder| {
                    Op::Rename(
                        who(other),
                        folder,
                        NAMES[usize::from(name) % NAMES.len()].to_owned(),
                    )
                }))
            }
            Step::Move(other, n, to) => {
                let places = self.paths(|path, _| movable(path));
                let place = pick(places, n);
                let target = pick(folders, to);
                one(place
                    .zip(target)
                    .map(|(place, folder)| Op::Move(who(other), place, folder)))
            }
            Step::Copy(other, n, to) => {
                let files = self.paths(named);
                one(pick(files, n)
                    .zip(pick(folders, to))
                    .map(|(file, folder)| Op::Copy(who(other), file, folder)))
            }
            Step::Delete(other, n) => one(pick(self.paths(|path, _| movable(path)), n)
                .map(|place| Op::Delete(who(other), place))),
            Step::Make(other, n) => {
                let made = ["la/z", "up/lb/z", "la/m", "up/lb/x", "la/a", "la/p"];
                let free: Vec<String> = made
                    .iter()
                    .filter(|path| !self.at.contains_key(**path))
                    .map(|path| (*path).to_owned())
                    .collect();
                one(pick(free, n).map(|folder| Op::Make(who(other), folder)))
            }
            Step::Away(n) => {
                let listed = LISTED[usize::from(n) % LISTED.len()].to_owned();
                if self.at.contains_key(&listed) {
                    vec![Op::Away(listed)]
                } else {
                    vec![Op::Back(listed)]
                }
            }
            Step::Stop => vec![Op::Stop],
            Step::Link(other, n, to) => one(pick(self.paths(named), n)
                .zip(pick(folders, to))
                .map(|(file, folder)| Op::Link(who(other), file, folder))),
            Step::Swap(other, n, m) => {
                let files = self.paths(|_, object| !object.folder);
                one(pick(files.clone(), n)
                    .zip(pick(files, m))
                    .map(|(one, two)| Op::Swap(who(other), one, two)))
            }
            Step::Replace(n) => one(pick(self.paths(named), n).map(Op::Replace)),
            Step::Turn(n) => one(pick(self.paths(named), n).map(Op::Turn)),
            Step::Blank(other, n, key) => {
                let key = u32::from(key) % KEYS + 1;
                one(pick(folders, n).map(|folder| Op::Blank(who(other), folder, key)))
            }
            Step::Slip(n) => one(pick(self.paths(named), n).map(Op::Slip)),
            Step::Flick(n) => one(pick(self.paths(named), n).map(Op::Flick)),
            Step::Refuse(n, how, to) => {
                let Some(file) = pick(self.paths(named), n) else {
                    return Vec::new();
                };
                let folder = parent(&file).to_owned();
                let target = pick(folders, to).unwrap_or_else(|| "la/a".to_owned());
                let last = match how % 3 {
                    0 => Op::Rename(
                        Who::P,
                        folder.clone(),
                        NAMES[usize::from(to) % NAMES.len()].to_owned(),
                    ),
                    1 => Op::Copy(Who::P, file.clone(), target),
                    _ => Op::Move(Who::P, file.clone(), target),
                };
                vec![Op::Grant(folder, true), Op::Write(Who::O, file), last]
            }
            Step::Shape(n, how, to) => {
                let Some(file) = pick(self.paths(named), n) else {
                    return Vec::new();
                };
                let folder = parent(&file).to_owned();
                let listed = LISTED.iter().find(|listed| under(&file, listed)).copied();
                let target = pick(folders, to).unwrap_or_else(|| "aside".to_owned());
                let mut ops = vec![
                    Op::Grant(folder.clone(), true),
                    Op::Write(Who::O, file.clone()),
                    Op::Tick,
                ];
                let mut copied_from = file.clone();
                match (how % 3, listed) {
                    (0, _) | (_, None) => ops.extend([Op::Stop, Op::Start]),
                    (1, Some(listed)) => {
                        ops.push(Op::Away(listed.to_owned()));
                        copied_from = format!("{listed}-away{}", &file[listed.len()..]);
                    }
                    (_, Some(listed)) => {
                        let other = LISTED
                            .iter()
                            .find(|other| **other != listed)
                            .copied()
                            .unwrap_or("la");
                        ops.push(Op::Move(Who::P, folder.clone(), other.to_owned()));
                        ops.push(Op::Away(other.to_owned()));
                        copied_from =
                            format!("{other}-away/{}/{}", last_name(&folder), last_name(&file));
                    }
                }
                let copy = Op::Copy(Who::P, copied_from.clone(), target);
                ops.extend([
                    Op::Tick,
                    copy.clone(),
                    Op::Tick,
                    Op::Write(Who::O, copied_from),
                    copy,
                    Op::Tick,
                ]);
                ops
            }
            Step::Again => self
                .log
                .iter()
                .rev()
                .find(|played| played.starts_with("copy p "))
                .and_then(|played| Op::parse(played))
                .into_iter()
                .collect(),
            Step::Fresh(n, key, up) => {
                let key = u32::from(key) % KEYS + 1;
                let Some(folder) = pick(folders, n) else {
                    return Vec::new();
                };
                let file = format!("{folder}/k{key}");
                let over: Vec<String> = above(&file)
                    .into_iter()
                    .filter(|place| *place != "aside")
                    .map(str::to_owned)
                    .collect();
                let Some(place) = pick(over, up) else {
                    return vec![Op::New(Who::P, folder, key)];
                };
                vec![
                    Op::New(Who::P, folder, key),
                    Op::Grant(place.clone(), true),
                    Op::Write(Who::O, file),
                    Op::Tick,
                    Op::Take(place, true),
                ]
            }
        }
    }
}

/// Plays drawn steps and holds the oracle.
fn play_steps(fleeting: bool, steps: &[Step]) -> Result<(), String> {
    let mut play = Play::with(fleeting);
    for step in steps {
        for op in play.resolve(step) {
            play.apply(&op);
        }
    }
    play.check()
}

#[test]
fn every_drawn_sequence_keeps_the_promise() {
    let config = Config {
        cases: CASES,
        ..hive_core::strategy::config()
    };
    let mut runner = TestRunner::new(config);
    let result = runner.run(
        &(
            proptest::collection::vec(step(), 1..=STEPS_MOST),
            proptest::bool::weighted(0.1),
        ),
        |(steps, fleeting)| play_steps(fleeting, &steps).map_err(TestCaseError::fail),
    );
    match result {
        Ok(()) => {}
        Err(TestError::Fail(why, steps)) => {
            panic!("a drawn sequence breaks the promise: {why}\nthe shrunk steps: {steps:?}")
        }
        Err(error) => panic!("{error}"),
    }
}

// The fixed cases: the findings of the checks before this design, each with what the promise says
// of it. The lines are numbered in the order written: the line of `la/m/k1` is 0 and the line of
// `up/lb/x/k2` is 1, and each write, new transcript, replacement and turn adds the next.
//
// The findings about the judgement on disk have no case here, since the model takes the judgement
// of each handle as given: an access list behind the mode, a file system of the network, a folder
// above swapped between a check and a read, a link or a junction on the way or under the listed
// folder, an empty folder made a junction, and a listing denied on the runner. The tests of the
// rules of a folder and of the handles hold them on disk.

/// Plays `script` after the start, settles, and holds the oracle.
fn played(script: &str) -> Play {
    let mut play = Play::new();
    play.script(script);
    if let Err(why) = play.check() {
        panic!("{why}");
    }
    play
}

/// A line of the other account written into a transcript under a folder that a tick saw refused,
/// listed or under the listed one, is passed over when the folder passes again, whether it was
/// written before that tick or after it.
#[test]
fn a_line_under_a_folder_seen_refused_is_passed_over() {
    for script in [
        "grant-deep la/m; write o la/m/k1; tick; take-deep la/m; tick",
        "grant-deep la; write o la/m/k1; tick; take-deep la; tick",
        "grant-deep la/m; tick; write o la/m/k1; take-deep la/m; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), [2], "{script}");
    }
}

/// A transcript seen refused keeps its mark when the person renames its folder before it passes.
#[test]
fn a_refused_transcript_keeps_its_mark_through_a_rename_of_its_folder() {
    let play = played("grant la/m/k1; write o la/m/k1; tick; take la/m/k1; rename p la/m p; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2]);
}

/// A folder refused at the first look after a start marks the session read under it, kept in the
/// home: the person renames the folder or moves the transcript out before the next tick.
#[test]
fn a_folder_refused_at_the_first_look_after_a_start_marks_its_session() {
    for script in [
        "stop; grant-deep la/m; start; tick; write o la/m/k1; take-deep la/m; rename p la/m p; tick",
        "stop; grant-deep la/m; start; tick; write o la/m/k1; take-deep la/m; move p la/m/k1 la/a; tick",
        "grant-deep la/m; write o la/m/k1; tick; stop; take-deep la/m; start; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), [2], "{script}");
    }
}

/// A name that the other account hides in a refused folder, or a listing that it denies, changes
/// nothing: the person's copy out is read on from its end, as without them.
#[test]
fn a_hidden_name_or_a_denied_listing_changes_nothing() {
    let plain =
        played("stop; grant-deep la/m; write o la/m/k1; start; tick; copy p la/m/k1 la/a; tick");
    for script in [
        "stop; grant-deep la/m; write o la/m/k1; hide la/m/k1; start; tick; unhide la/m/k1; copy p la/m/k1 la/a; tick",
        "stop; grant-deep la/m; deny la/m; write o la/m/k1; start; tick; copy p la/m/k1 la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), plain.passed(), "{script}");
        assert_eq!(play.person_handed(), plain.person_handed(), "{script}");
    }
}

/// The first copy out of a refused folder is read on from its end; a second copy of the same file
/// is the person's own copy, a limit of the promise, and is read.
#[test]
fn a_second_copy_out_of_a_refused_folder_is_the_persons_copy() {
    let play = played(
        "grant-deep la/m; write o la/m/k1; tick; copy p la/m/k1 la/a; tick; write o la/m/k1; copy p la/m/k1 la/a; tick",
    );
    assert_eq!(play.other_handed(), [(3, vec![Excuse::Copied])]);
    assert_eq!(play.passed(), [2]);
}

/// While the importer is down: a move out of a refused folder is followed by identity; a copy out
/// takes over a session that the start marks where it sees the folder refused, and is a grant that
/// no tick saw where the person took the grant back before the start.
#[test]
fn a_move_or_a_copy_while_the_importer_is_down() {
    let moved = played(
        "stop; grant-deep la/m; write o la/m/k1; move p la/m/k1 la/a; start; tick; take la/a/k1; tick",
    );
    assert_eq!(moved.other_handed(), []);
    assert_eq!(moved.passed(), [2]);
    let seen = played("stop; grant-deep la/m; write o la/m/k1; copy p la/m/k1 la/a; start; tick");
    assert_eq!(seen.other_handed(), []);
    assert_eq!(seen.passed(), [2]);
    let unseen = played(
        "stop; grant-deep la/m; write o la/m/k1; copy p la/m/k1 la/a; take-deep la/m; start; tick",
    );
    assert_eq!(unseen.other_handed(), [(2, vec![Excuse::Unseen])]);
}

/// A refused transcript stays the file of its session wherever the person copies it, whichever
/// the walk finds first, and wherever its folder is renamed: the copies are passed over.
#[test]
fn a_refused_transcript_stays_the_file_of_its_session() {
    for script in [
        "grant la/m/k1; write o la/m/k1; copy p la/m/k1 la/a; tick; tick",
        "stop; grant la/m/k1; write o la/m/k1; copy p la/m/k1 la/a; start; tick; tick",
        "grant la/m/k1; write o la/m/k1; tick; copy p la/m/k1 la/a; tick; rename p la/m p; tick; write o la/p/k1; copy p la/p/k1 la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), Vec::<usize>::new(), "{script}");
    }
}

/// A refused folder renamed with its grant, while the importer is down or within one tick, is
/// known by its identity: the first copy out is read on from its end, and a later copy is the
/// person's.
#[test]
fn a_folder_renamed_with_its_grant_unseen_keeps_its_identity() {
    for script in [
        "stop; grant-deep la/m; write o la/m/k1; rename p la/m p; copy p la/p/k1 la/a; start; tick",
        "stop; grant-deep la/m; write o la/m/k1; rename p la/m p; start; tick; copy p la/p/k1 la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), [2], "{script}");
    }
    let again = played(
        "grant-deep la/m; write o la/m/k1; rename p la/m p; tick; copy p la/p/k1 la/a; tick; write o la/p/k1; copy p la/p/k1 la/a; tick",
    );
    assert_eq!(again.other_handed(), [(3, vec![Excuse::Copied])]);
    assert_eq!(again.passed(), [2]);
}

/// A folder made again at the path of a refused folder that was renamed is another folder, and
/// changes nothing, in one run and across a stop.
#[test]
fn a_folder_made_again_at_the_old_path_is_another_folder() {
    for script in [
        "grant-deep la/m; tick; rename p la/m p; write o la/p/k1; tick; copy p la/p/k1 la/a; tick; make la/m; tick; write o la/p/k1; copy p la/p/k1 la/a; tick",
        "grant-deep la/m; tick; rename p la/m p; write o la/p/k1; tick; copy p la/p/k1 la/a; tick; stop; make la/m; start; tick; write o la/p/k1; copy p la/p/k1 la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [(3, vec![Excuse::Copied])], "{script}");
        assert_eq!(play.passed(), [2], "{script}");
    }
}

/// A listed folder that is away for a tick changes nothing.
#[test]
fn a_listed_folder_away_for_a_tick_changes_nothing() {
    let away = played(
        "grant-deep la/m; write o la/m/k1; tick; copy p la/m/k1 up/lb/x; tick; away la; tick; back la; tick; write o la/m/k1; copy p la/m/k1 up/lb/x; tick",
    );
    let there = played(
        "grant-deep la/m; write o la/m/k1; tick; copy p la/m/k1 up/lb/x; tick; tick; tick; write o la/m/k1; copy p la/m/k1 up/lb/x; tick",
    );
    assert_eq!(away.other_handed(), there.other_handed());
    assert_eq!(away.passed(), there.passed());
    assert_eq!(away.person_handed(), there.person_handed());
}

/// The names in a refused folder lead no walk: a name hidden and given back, a folder renamed and
/// its listing denied, the old path made again. The first copy out is read on from its end.
#[test]
fn the_names_in_a_refused_folder_lead_nothing() {
    for script in [
        "grant-deep la/m; write o la/m/k1; hide la/m/k1; rename p la/m p; tick; unhide la/p/k1; copy p la/p/k1 la/a; tick",
        "stop; grant-deep la/m; write o la/m/k1; hide la/m/k1; rename p la/m p; start; tick; unhide la/p/k1; copy p la/p/k1 la/a; tick",
        "grant-deep la/m; write o la/m/k1; rename p la/m p; deny la/p; tick; copy p la/p/k1 la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), [2], "{script}");
    }
    let made = played(
        "grant-deep la/m; tick; rename p la/m p; write o la/p/k1; hide la/p/k1; tick; make la/m; tick; unhide la/p/k1; copy p la/p/k1 la/a; tick; write o la/p/k1; copy p la/p/k1 la/a; tick",
    );
    assert_eq!(made.other_handed(), [(3, vec![Excuse::Copied])]);
    assert_eq!(made.passed(), [2]);
}

/// A transcript that the person moved out of a folder before a tick saw that folder refused is not
/// marked by it: a move keeps the file, and the walk finds it where it is.
#[test]
fn a_move_out_before_the_folder_was_seen_refused_is_read() {
    let play =
        played("write p up/lb/x/k2; move p up/lb/x/k2 la; rename p up/lb/x a; grant up/lb/a; tick");
    assert_eq!(play.person_handed(), [0, 1, 2]);
    assert_eq!(play.passed(), Vec::<usize>::new());
}

/// A grant that lands between the judgement before the read and the read: the judgement after the
/// read drops the part, and the transcript is read on from its end when it passes.
#[test]
fn a_grant_between_the_judgement_and_the_read_drops_the_part() {
    let play = played("write p la/m/k1; turn la/m/k1; tick; take la/m/k1; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2, 3]);
}

/// Half B 8 of the review of #415, i1: a file that the other account puts in the place of a
/// transcript between the walk and the read, through a grant on its folder that lands then, is
/// not the file that the walk found, so nothing of it is read on that tick, and it is its own
/// after it: neither the bound file nor a file at the choice of its session, where the next file
/// of the session is chosen.
#[test]
fn a_file_put_in_the_place_of_a_transcript_between_the_walk_and_the_read_is_not_read() {
    for (script, handed) in [
        (
            "write p la/m/k1; slip la/m/k1; tick; take la/m; tick",
            &[0, 1][..],
        ),
        (
            "new p la/a 3; copy p la/a/k3 la/m; slip la/a/k3; tick; take la/a; tick",
            &[0, 1, 2][..],
        ),
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.person_handed(), handed, "{script}");
        assert_eq!(play.passed(), Vec::<usize>::new(), "{script}");
    }
}

/// Half B 8 of the review of #415, b1: a transcript whose first line names no session, as a
/// snapshot of the files, is read once a line names its session, from its start; one that a grant
/// stands on when its line names its session is refused and marked, and read on from its end once
/// it passes.
#[test]
fn a_transcript_whose_first_line_names_no_session_is_read_once_a_line_names_it() {
    let play = played("blank p la/a 3; tick; write p la/a/k3; tick");
    assert_eq!(play.person_handed(), [0, 1, 2, 3]);
    let play =
        played("blank p la/a 3; tick; grant la/a/k3; write o la/a/k3; tick; take la/a/k3; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2, 3]);
}

/// Half B 8 of the review of #415, i3: a grant that stands at the judgement before a read and not
/// at the one after it refuses the file, which is marked, and nothing of it is read; it is read on
/// from its end when it passes. So for the bound file and for a file at the choice of its session.
#[test]
fn a_grant_at_the_judgement_before_the_read_alone_refuses_and_marks() {
    let play = played("write p la/m/k1; flick la/m/k1; tick; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.person_handed(), [0, 1]);
    assert_eq!(play.passed(), [2, 3]);
    let play = played("new p la/a 3; flick la/a/k3; tick; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.person_handed(), [0, 1]);
    assert_eq!(play.passed(), [2, 3]);
}

/// A grant that no tick saw, while the importer was down or the listed folder away, with the
/// person's copy into the list: limits of the promise.
#[test]
fn a_grant_that_no_tick_saw_and_the_persons_copy_are_limits() {
    let away = played(
        "stop; grant up/lb/x/k2; start; away up/lb; write o up/lb-away/x/k2; copy p up/lb-away/x/k2 la; tick",
    );
    assert_eq!(
        away.other_handed(),
        [(2, vec![Excuse::Copied, Excuse::Unseen])]
    );
    let moved_in = played(
        "tick; away up/lb; grant up/lb-away/x; deny up/lb-away/x; stop; grant-deep la/m; grant up/lb-away; move p la/m up/lb-away; take up/lb-away; start; rename p up/lb-away/x p; write o up/lb-away/m/k1; short 1; copy o up/lb-away/m/k1 up/lb-away/p; grant up/lb-away/p; new p aside 3; write o up/lb-away/m/k1; copy p up/lb-away/m/k1 la; take-deep up/lb-away/p/k1; write o up/lb-away/m/k1; write o up/lb-away/m/k1; copy p up/lb-away/p/k1 up/lb-away; copy o up/lb-away/p/k1 up/lb-away/m; tick",
    );
    assert_eq!(
        moved_in.other_handed(),
        [
            (2, vec![Excuse::Copied, Excuse::Unseen]),
            (4, vec![Excuse::Copied, Excuse::Unseen])
        ]
    );
    let between = played(
        "grant-deep la/m; write o la/m/k1; rename p la/m p; make la/z; tick; take-deep la/p; grant-deep up/lb/x; write p up/lb/x/k2; move p up/lb/x la/p; write o la/p/x/k2; copy p la/p/k1 la/p/x; grant-deep la/p; copy p la/p/x/k2 up; copy p la/p/x/k2 up/lb; copy o la/p/x/k2 la/p; copy p la/p/k2 up; grant up/k2; stop; take la/p/k1; move o la/p/k2 la/p/x; rename o la/p/x m; start; make up/lb/x; copy o la/p/m/k1 la/p; hide la/p/m/k2; take-deep la/p/m/k2.hidden; write o la/p/m/k2.hidden",
    );
    assert_eq!(
        between.other_handed(),
        [(4, vec![Excuse::Copied, Excuse::Unseen])]
    );
}

/// A refused folder moved into a listed folder that is away, its old path made again, and two
/// copies out: the first is read on from its end, since a tick saw the folder refused; the second,
/// out of a folder that is away, is the person's copy.
#[test]
fn a_refused_folder_moved_into_a_listed_folder_that_is_away() {
    let play = played(
        "grant-deep up/lb/x; write o up/lb/x/k2; tick; move p up/lb/x la; away la; tick; tick; write o la-away/x/k2; tick; grant la-away/x/k2; copy p la-away/m/k1 up; grant-deep la-away/x; write p la-away/x/k2; write o la-away/x/k2; write p la-away/x/k2; make up/lb/x; grant-deep la-away/m/k1; grant-deep la-away; grant-deep up/k1; grant la-away/a; write p up/k1; short 1; write o la-away/x/k2; move o la-away/m/k1 la-away/x; new p up/lb/x 4; tick; copy p la-away/x/k2 up/lb; tick; write o la-away/x/k2; copy p la-away/x/k2 up/lb; tick",
    );
    assert_eq!(play.other_handed(), [(10, vec![Excuse::Copied])]);
    assert_eq!(play.passed(), [2, 3, 4, 5, 6, 8]);
}

/// A refused folder moved out of every listed folder: the copy that took the session over, at the
/// tick that saw the folder refused, is read on from its end, so a line that the person wrote into
/// the copy is passed over; a later copy from outside the list is the person's copy.
#[test]
fn a_refused_folder_moved_out_of_the_list() {
    let play = played(
        "tick; tick; copy p la/m/k1 up/lb; grant-deep la/m; tick; new o la/m 3; make la/z; write o la/m/k1; short 1; tick; move p la/m up; tick; grant-deep up/lb/x; write o up/m/k3; write p up/m/k1; copy p up/m/k1 up/lb; tick",
    );
    assert_eq!(play.other_handed(), [(3, vec![Excuse::Copied])]);
    assert_eq!(play.person_handed(), [0, 1, 5]);
    assert_eq!(play.passed(), Vec::<usize>::new());
    let play = played(
        "tick; tick; copy p la/m/k1 up/lb; write p up/lb/k1; grant-deep la/m; tick; new o la/m 3; make la/z; write o la/m/k1; short 1; tick; move p la/m up; tick; grant-deep up/lb/x; write o up/m/k3; write p up/m/k1; copy p up/m/k1 up/lb; tick",
    );
    assert_eq!(play.other_handed(), Vec::<(usize, Vec<Excuse>)>::new());
    assert_eq!(play.person_handed(), [0, 1, 6]);
    assert_eq!(play.passed(), [2]);
}

/// A tick that the store stops short at the first look after a start loses no line of the person,
/// and a refusal on the tick after it holds none of them.
#[test]
fn a_tick_stopped_short_after_a_start_loses_no_line() {
    for script in [
        "stop; write p la/m/k1; write p up/lb/x/k2; start; short 0; tick",
        "stop; write p la/m/k1; write p up/lb/x/k2; start; short 0; grant-deep la/a; tick",
    ] {
        let play = played(script);
        assert_eq!(play.person_handed(), [0, 1, 2, 3], "{script}");
        assert_eq!(play.passed(), Vec::<usize>::new(), "{script}");
    }
}

/// A file that the other account owns, named as the transcript of a session that is read, is never
/// bound, whether its folder is refused or passes: the session is read on.
#[test]
fn a_file_of_the_other_account_is_never_bound() {
    for script in [
        "grant la/a; new o la/a 1; tick; write p la/m/k1; tick",
        "grant la/a; new o la/a 1; take la/a; tick; write p la/m/k1; tick",
    ] {
        let play = played(script);
        assert_eq!(play.person_handed(), [0, 1, 3], "{script}");
        assert_eq!(play.other_handed(), [], "{script}");
    }
}

/// What the other account makes is never marked, so it cannot grow the memory of the importer:
/// neither when the folder that holds it is refused nor when that folder passes again and the walk
/// finds it refused on its own handle. The folder of the person over it keeps its one mark while
/// the walk finds a folder under it refused, and loses it on the first pass after that folder goes.
#[test]
fn the_other_account_grows_no_mark() {
    let mut play = Play::new();
    play.script("grant la/a; new o la/a 3; make o la/a/q; tick");
    let marked = play.at["la/a"];
    assert!(play.model.marked().contains(&marked));
    play.script("take la/a; tick");
    let file = play.at["la/a/k3"];
    let folder = play.at["la/a/q"];
    assert!(play.model.marked().contains(&marked));
    assert!(!play.model.marked().contains(&file));
    assert!(!play.model.marked().contains(&folder));
    play.script("delete p la/a/q; tick");
    assert!(!play.model.marked().contains(&marked));
    assert!(!play.model.marked().contains(&file));
}

/// A transcript that no tick read, under a listed folder that a tick sees refused whole, by its own
/// rights or by a folder on the way to it, is read on from its end when the folder passes again.
#[test]
fn a_new_transcript_under_a_listed_folder_refused_whole_is_read_on_from_its_end() {
    for script in [
        "new p la/a 3; grant-deep la; write o la/a/k3; tick; take-deep la; tick",
        "stop; new p up/lb/x 3; grant up; grant up/lb/x/k3; write o up/lb/x/k3; start; tick; take up; take up/lb/x/k3; tick",
    ] {
        let play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert_eq!(play.passed(), [2, 3], "{script}");
    }
}

/// The file that a session leaves for another is marked, always, and reads on from its end where
/// it takes its session back. In a history with no grant at all that passes over a line of the
/// person: the person copies a transcript, moves it aside, so that the copy takes its session
/// over, writes into it there, moves it back and deletes the copy. A cost of the promise.
#[test]
fn the_file_that_a_session_leaves_costs_a_line_with_no_grant() {
    let play = played(
        "copy p la/m/k1 up/lb/x; tick; move p la/m/k1 aside; tick; write p aside/k1; move p aside/k1 la/m; delete p up/lb/x/k1; tick",
    );
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.person_handed(), [0, 1]);
    assert_eq!(play.passed(), [2]);
}

/// A transcript that the daemon never read, moved by the person out of a folder that a tick saw
/// refused before the folder passes again, is the person's own move: read from its start.
#[test]
fn a_transcript_never_read_that_the_person_moves_out_is_the_persons_move() {
    let play = played(
        "new p la/a 3; grant-deep la/a; write o la/a/k3; tick; take-deep la/a; move p la/a/k3 la/m; tick",
    );
    assert_eq!(play.other_handed(), [(3, vec![Excuse::Left])]);
    assert_eq!(play.person_handed(), [0, 1, 2]);
}

/// A backup copy of a project folder is a second file of each session: it is passed over and the
/// bound file is read on. A session whose listed folder is away and that is found elsewhere is
/// taken over and read.
#[test]
fn a_second_file_costs_the_person_no_line() {
    let backup = played("copy p la/m/k1 up/lb/x; tick; write p la/m/k1; tick");
    assert_eq!(backup.person_handed(), [0, 1, 2]);
    let away = played("copy p up/lb/x/k2 la/a; away up/lb; tick; write p la/a/k2; tick");
    assert_eq!(away.person_handed(), [0, 1, 2]);
}

/// Two names of one file, a hard link, are one file: each line is handed on once.
#[test]
fn two_names_of_one_file_are_one_file() {
    let play = played("link p la/m/k1 up/lb/x; write p la/m/k1; tick");
    assert_eq!(play.person_handed(), [0, 1, 2]);
}

/// Two files swapped under each other's names are passed over while the names and the lines
/// differ, and read on when they agree again.
#[test]
fn two_files_swapped_are_passed_over_until_they_agree() {
    let mut play = Play::new();
    play.script("new p la/a 3; tick; swap p la/m/k1 la/a/k3; write p la/m/k1; tick");
    assert_eq!(play.person_handed(), [0, 1, 2]);
    play.script("swap p la/m/k1 la/a/k3; tick");
    assert_eq!(play.person_handed(), [0, 1, 2, 3]);
    assert_eq!(play.check(), Ok(()));
}

/// A file that the other account puts in the place of a transcript is its own and is never read.
#[test]
fn a_file_put_in_the_place_of_a_transcript_is_never_read() {
    let play = played("grant la/m; replace la/m/k1; take la/m; tick");
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), Vec::<usize>::new());
}

/// Where the identities do not last, a limit of the promise, a mark does not follow the rename of
/// a folder; where they last, it does.
#[test]
fn a_mark_follows_a_rename_only_where_the_identities_last() {
    let script = "new p la/m 3; grant-deep la/m; write o la/m/k3; tick; take-deep la/m; rename p la/m p; tick";
    let lasting = played(script);
    assert_eq!(lasting.other_handed(), []);
    assert_eq!(lasting.passed(), [2, 3]);
    let mut fleeting = Play::with(true);
    fleeting.script(script);
    assert_eq!(fleeting.check(), Ok(()));
    assert_eq!(fleeting.other_handed(), [(3, vec![Excuse::Fleeting])]);
}

/// A file that takes a session over on a tick that the store stops short before it is read is
/// read on the next tick, even where it is as long as what the session read.
#[test]
fn a_take_over_stopped_short_is_read_on_the_next_tick() {
    let play = played("delete p la/m/k1; new p up/lb 1; short 0; tick");
    assert_eq!(play.person_handed(), [0, 1, 2]);
}

/// A copy out of a refused folder that takes a marked session over uses the mark of the session,
/// and the file that the binding leaves, which lay under that folder, is marked: brought back by
/// the person, it is read on from its end.
#[test]
fn the_file_that_a_copy_takes_its_session_from_is_marked() {
    let play = played(
        "grant-deep up/lb/x; write o up/lb/x/k2; copy p up/lb/x/k2 la; tick; move p up/lb/x/k2 la; write o la/k2; take la/k2; tick",
    );
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2, 3]);
}

/// The bound file is known by its identity under any name: found under the name of another
/// session, it is not read, and the folder that it lies in is the folder above it.
#[test]
fn the_bound_file_is_known_under_any_name() {
    let play = played(
        "swap p la/m/k1 up/lb/x/k2; tick; grant-deep la/m; write o la/m/k1; tick; swap p up/lb/x/k2 la/m/k1; take up/lb/x/k2; tick",
    );
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2]);
}

/// A file that a session leaves for another file, and that takes the session back, reads on from
/// its end: what a reading on from the end passed over in it stays passed over.
#[test]
fn a_file_that_takes_its_session_back_reads_on_from_its_end() {
    let play = played(
        "copy p up/lb/x/k2 up/lb; grant up/lb/x/k2; tick; write o up/lb/x/k2; take up/lb/x/k2; tick; move p up/lb/x/k2 aside; tick; swap p up/lb/k2 aside/k2; tick",
    );
    assert_eq!(play.other_handed(), []);
    assert_eq!(play.passed(), [2]);
}

/// A hard link that the person makes under a folder that a tick then sees refused, while the
/// other name of the file is out of sight: a grant on the file that begins and ends between two
/// looks that find the file, while it is out of sight, is a limit of the promise. So is the same
/// file moved there and back by the person, and a hard link that the person makes outside a
/// folder that a tick then sees refused, through which the tick finds the file, which it judges
/// only at a read of it.
#[test]
fn a_file_out_of_sight_under_a_refused_folder_is_a_limit() {
    for script in [
        "link p la/m/k1 up/lb; away la; grant up; grant la-away/m/k1; write o la-away/m/k1; tick; take la-away/m/k1; back la; tick; take up; tick",
        "move p la/m/k1 la/a; grant la/a; grant la/a/k1; write o la/a/k1; tick; take la/a/k1; move p la/a/k1 la/m; tick; take la/a; tick",
        "grant-deep la/m; link p la/m/k1 la; tick; grant-deep la/m; write o la/m/k1; take la/m/k1; tick; tick",
    ] {
        let play = played(script);
        assert_eq!(
            play.other_handed(),
            [(2, vec![Excuse::OutOfSight])],
            "{script}"
        );
    }
}

/// A file under a folder that a tick saw refused, whatever its name when that folder passes again,
/// is passed over: the other account hides the name of a transcript of the person's, the person
/// gives it back in place after the pass, and the line of the other account is never handed on.
/// So is a file that lies under a refused folder below at the pass, which the person then moves
/// out of that folder but not out of the folder above, which keeps its mark meanwhile. So is a
/// file that the folder handed its mark to, which the person moves out and back, where a tick sees
/// the folder refused again before the file's next pass: the folder hands its mark to it again.
/// The mark reaches each file once: a line that the person writes after that read is handed on.
/// The fixed cases alone hold these rules: the drawn sequences find none of them.
#[test]
fn a_file_under_a_folder_seen_refused_is_passed_over_by_any_name_and_from_below() {
    for script in [
        "new p la/a 3; grant-deep la/a; write o la/a/k3; hide la/a/k3; tick; take-deep la/a; tick; new p la/a 3; swap p la/a/k3.hidden la/a/k3; tick",
        "new p la/a 3; make la/a/q; move p la/a/k3 la/a/q; grant-deep la/a; write o la/a/q/k3; tick; take la/a; tick; move p la/a/q/k3 la/a; take la/a/k3; tick",
        "grant la/a; make o la/a/q; tick; take la/a; new p la/a 3; tick; move p la/a/k3 la/m; tick; move p la/m/k3 la/a; grant-deep la/a; write o la/a/k3; tick; take-deep la/a; tick",
    ] {
        let mut play = played(script);
        assert_eq!(play.other_handed(), [], "{script}");
        assert!(play.passed().contains(&3), "{script}");
        let next = play.lines.len();
        play.script("write p la/a/k3; tick");
        assert!(play.person_handed().contains(&next), "{script}");
    }
}

/// A tick judges a transcript at a read of it alone. A grant on a file that did not change, which
/// stands across a tick that reads nothing of it, is no grant that a tick saw: a line that the
/// other account writes under it, the grant taken back before the next tick, is handed on as a
/// limit of the promise. The head of such a file is read once a minute, on the tick of its key: a
/// grant that stands across that tick is seen there, and the line is passed over.
#[test]
fn a_tick_sees_a_grant_on_a_file_at_a_read_of_it_and_at_its_head_once_a_minute() {
    // The first tick of the play is the first after the start; the second reads no head of k1.
    assert!(!(2 + spread(&session(1))).is_multiple_of(HEAD_TICKS));
    let unseen = played("grant la/m/k1; tick; write o la/m/k1; take la/m/k1; tick");
    assert_eq!(unseen.other_handed(), [(2, vec![Excuse::Unseen])]);
    let ticks = "tick; ".repeat(usize::try_from(HEAD_TICKS).unwrap());
    let at_its_head = played(&format!(
        "grant la/m/k1; {ticks}write o la/m/k1; take la/m/k1; tick"
    ));
    assert_eq!(at_its_head.other_handed(), []);
    assert_eq!(at_its_head.passed(), [2]);
}

/// The files of a session whose bound file is gone are tried in the order of the walk, each judged
/// at the read of its first line: a refused copy is passed, and the next copy takes the session
/// over and is read. A refused copy is marked, so a line that the other account wrote under the
/// grant is passed over when the copy passes again.
#[test]
fn a_refused_file_does_not_take_its_session_over_and_the_next_one_does() {
    let play = played(
        "copy p la/m/k1 la/a; copy p la/m/k1 up/lb/x; tick; grant la/a/k1; delete p la/m/k1; write p up/lb/x/k1; tick",
    );
    assert_eq!(play.other_handed(), []);
    assert!(
        play.person_handed().contains(&2),
        "{:?}",
        play.person_handed()
    );
    let marked = played(
        "copy p la/m/k1 la/a; tick; delete p la/m/k1; grant la/a/k1; write o la/a/k1; tick; take la/a/k1; tick",
    );
    assert_eq!(marked.other_handed(), []);
    assert_eq!(marked.passed(), [2]);
}

/// The read of the first line of a file at the choice of the file of its session is judged after
/// it too. A grant made between the walk and that read refuses the file: the file is marked and
/// does not take its session over, so a line of the other account in it is passed over, and the
/// next file of the session takes it over and is read.
#[test]
fn a_read_at_the_choice_of_a_file_is_judged_after_it_too() {
    let swapped = played(
        "new p la/a 3; swap p la/a/k3 la/m/k1; turn la/a/k3; tick; take la/a/k3; swap p la/a/k3 la/m/k1; tick",
    );
    assert_eq!(swapped.other_handed(), []);
    assert_eq!(swapped.passed(), [3]);
    let next = played(
        "copy p la/m/k1 la/a; copy p la/m/k1 up/lb/x; tick; delete p la/m/k1; turn la/a/k1; tick; take la/a/k1; tick; write p up/lb/x/k1; tick",
    );
    assert!(
        next.person_handed().contains(&3),
        "{:?}",
        next.person_handed()
    );
}

/// The file at the path where the bound file of a session was last found takes the session over
/// before the files that lie before it in the order of the walk.
#[test]
fn the_file_at_the_hinted_path_takes_its_session_over_first() {
    let play = played(
        "copy p la/m/k1 la/a; copy p la/m/k1 up/lb; tick; delete p la/m/k1; copy p up/lb/k1 la/m; write p la/m/k1; tick",
    );
    assert_eq!(play.person_handed(), [0, 1, 2]);
}

/// The tick of the head of a transcript among the ticks of a minute is counted from the start of
/// the importer: a grant that stands across the ticks after a start up to the one before the head
/// tick of its key is no grant that a tick saw.
#[test]
fn the_head_ticks_count_from_a_start() {
    // The head of k1 is read on the ninth tick after a start, and the play ticks once before.
    assert!((9 + spread(&session(1))).is_multiple_of(HEAD_TICKS));
    let ticks = "tick; ".repeat(8);
    let play = played(&format!(
        "stop; start; grant la/m/k1; {ticks}write o la/m/k1; take la/m/k1; tick"
    ));
    assert_eq!(play.other_handed(), [(2, vec![Excuse::Unseen])]);
}
