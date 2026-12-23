//! The play of the reference model against the importer, on disk: each operation of the play
//! ([`super::play`]) is made on a tree of folders and files of a temporary home, each tick of the
//! play is a tick of the importer over that tree, and after each tick the importer has handed on
//! exactly the lines that the model handed on, in the same order, and it leaves for the readers of
//! each session of the play what the model leaves ([`super::find`]): the file that the model bound,
//! at its path, with its identity and the byte from which it may be shown, or the reason why not. A
//! reader that opens that file by the same judgement reads what the play's file holds, or is
//! refused where that judgement refuses. After each start and before its first tick the readers have
//! the files that the bindings and the marks of the model give, and nothing else is looked at. No
//! anchored clause and no list of cases that do not count.
//!
//! The judgement of the importer is the play's ([`Sighted`]): a folder or a file is refused where
//! the sight of the tick gives it refused, a file before its first read by the judgement before a
//! read and after each read by the judgement after one, the way to a listed folder where the sight
//! refuses that folder whole, and the owner of each is the one that the play gives it. What the
//! play does to the tree it does on disk: a rename, a move, a hard link and a swap keep the
//! identity of a file, a copy and a replacement make another, and a listing that the other account
//! denies is denied to the user, by a mode on the systems with file modes and by a deny entry on
//! Windows. What the play deletes, or a move or a copy puts another file in the place of, is moved
//! out of the tree and kept until the case ends, so that no other file takes its identity. A file
//! that the play puts in the place of another between the walk of a tick and its reads is put there
//! on disk when the importer's walk is done ([`Judge::walked`]). The identities on disk last, so
//! the sequences are drawn with lasting identities alone.
//!
//! The sequences are those of the steps of the play, from the one seed of the property tests,
//! shared among [`LANES`] tests that run side by side, each of which plays one in that many. A
//! failure names the sequence, and prints the operations played, which go into the play as a fixed
//! case.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use hive_adapter::{Observed, Resume};
use hive_testkit::runner::home::Home;
use proptest::test_runner::{Config, TestCaseError, TestError, TestRunner};
use serde_json::Value;

use super::find::{self, Finding, Place, Places, Unopened};
use super::folders;
use super::handle::{Handle, Kind, Opened, deny_listing};
use super::importer::{Importer, Keep, Part, Progressing};
use super::play::{self, Mirror, Op, Play};
use super::progress::taken;
use super::reference::{self, Id, Listed, Sight};
use super::walk::{Judge, What};

/// The harness of the play.
const HARNESS: &str = "claude-code";

/// The sequences that the lanes draw, all from the one seed of the property tests.
const CASES: u32 = 2000;

/// The tests among which the sequences are shared, each playing one in this many, so that they
/// run side by side.
const LANES: u64 = 16;

/// The name on disk of the name `name` of the tree: the file of session `n` for `k<n>`, that name
/// with `.hidden` after it for `k<n>.hidden`, and any other name as it is.
fn disk_name(name: &str) -> String {
    if let Some(file) = name.strip_suffix(".hidden") {
        return format!("{}.hidden", disk_name(file));
    }
    match name.strip_prefix('k').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) => format!("{}.jsonl", play::session(n)),
        None => name.to_owned(),
    }
}

/// The path of the tree `path` with the name `name` in place of its last name.
fn renamed(path: &str, name: &str) -> String {
    match path.rsplit_once('/') {
        Some((holder, _)) => format!("{holder}/{name}"),
        None => name.to_owned(),
    }
}

/// The path of the tree that the entry of the last name of `path` takes in the folder `folder`.
fn into(path: &str, folder: &str) -> String {
    format!("{folder}/{}", path.rsplit('/').next().unwrap_or(path))
}

/// Gives back each folder under `folder`, and `folder` itself, the listing that a denial took
/// away, the outer first, so that the tree can be removed.
fn allow_all(folder: &Path) {
    deny_listing(folder, false);
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                allow_all(&entry.path());
            }
        }
    }
}

/// The importer's resume of a part: none, as no line of the play is a reading.
fn no_resume(_: Option<&Resume>) -> Option<Resume> {
    None
}

/// The keeper of a case: it keeps every progress, which it gives back to a start, and the lines of
/// each part that the importer handed on in the tick, and it refuses the part after `short` parts
/// of lines where the tick is stopped short. A progress alone is never refused, as the model
/// stops a tick only at a part of lines.
#[derive(Default)]
struct Kept {
    /// Every progress that the importer wrote, in its order.
    bodies: Vec<Value>,
    /// The lines of the parts of the tick, each with its end.
    lines: Vec<String>,
    /// The parts of lines of the tick after which the store stops it, where it does.
    short: Option<usize>,
    /// The parts of lines of the tick.
    parts: usize,
}

impl Keep for Kept {
    fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
        Ok(self.bodies.clone())
    }

    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
        if !part.bytes.is_empty() {
            if self.short == Some(self.parts) {
                return Err(io::Error::other("the store stopped the tick short"));
            }
            self.parts += 1;
            let text = std::str::from_utf8(part.bytes).map_err(io::Error::other)?;
            self.lines
                .extend(text.split_inclusive('\n').map(str::to_owned));
        }
        let observed = Observed::default();
        let body = progress(&observed);
        body.as_ref().map_or(Ok(()), taken)?;
        self.bodies.extend(body);
        Ok(observed)
    }
}

/// The judgement of the play for one tick, by what its sight gives at each path on disk.
struct Sighted {
    /// Each listed folder that is there, by its path: `None` where it is walked, and where it is
    /// refused whole whether the person owns it and whether the other account may write the
    /// folder itself, which its handle refuses, rather than a folder on its way alone.
    listed: BTreeMap<PathBuf, Option<(bool, bool)>>,
    /// Each folder and file that the walk reaches, by its path: whether its judgement refuses it,
    /// before a read and after one, and whether the person owns it.
    items: BTreeMap<PathBuf, (bool, bool, bool)>,
    /// The paths that the importer judged and the sight does not give.
    unknown: RefCell<Vec<PathBuf>>,
    /// The files to put in the place of others once the walk is done: for each, the path on disk,
    /// where the file there goes, and what the file put there holds.
    slips: RefCell<Vec<(PathBuf, PathBuf, String)>>,
    /// How a file did not go into the place of another, where one did not.
    slipped: RefCell<Option<String>>,
}

impl Sighted {
    /// The judgement of the sight `sight` of the tree on disk at `tree`, in the play `play`.
    fn new(tree: &Path, sight: &Sight, play: &Play) -> Self {
        let mut listed = BTreeMap::new();
        let mut items = BTreeMap::new();
        for (listed_path, seen) in play::LISTED.iter().zip(&sight.listed) {
            let path = on_disk(tree, listed_path);
            match seen {
                Listed::Away => {}
                Listed::Refused { own, .. } => {
                    listed.insert(path, Some((*own, play.open_itself(listed_path))));
                }
                Listed::Walked { items: walked, .. } => {
                    listed.insert(path, None);
                    for item in walked {
                        items.insert(
                            on_disk(tree, &item.path),
                            (item.refused, item.refused_after, item.own),
                        );
                    }
                }
            }
        }
        Self {
            listed,
            items,
            unknown: RefCell::new(Vec::new()),
            slips: RefCell::new(Vec::new()),
            slipped: RefCell::new(None),
        }
    }

    /// What the sight gives of `path`: refused before a read, after one, and owned by the person.
    /// A path that it does not give is refused, and kept for the failure of the tick.
    fn item(&self, path: &Path) -> (bool, bool, bool) {
        if let Some(refused) = self.listed.get(path) {
            let itself = refused.is_some_and(|(_, itself)| itself);
            return (itself, itself, refused.is_none_or(|(own, _)| own));
        }
        self.items.get(path).copied().unwrap_or_else(|| {
            self.unknown.borrow_mut().push(path.to_owned());
            (true, true, false)
        })
    }
}

impl Judge for Sighted {
    fn way(&self, folder: &Path) -> io::Result<()> {
        if matches!(self.listed.get(folder), Some(Some((_, false)))) {
            return Err(refused());
        }
        Ok(())
    }

    fn judge(&self, _: &Handle, path: &Path, what: What) -> io::Result<()> {
        let (before, after, _) = self.item(path);
        let refuses = match what {
            What::Listed | What::Folder | What::Transcript | What::Read => before,
            What::After => after,
        };
        if refuses { Err(refused()) } else { Ok(()) }
    }

    fn owned(&self, _: &Handle, path: &Path) -> bool {
        self.item(path).2
    }

    fn glimpsed(&self, path: &Path, _: Kind, _: Option<bool>) -> bool {
        self.item(path).2
    }

    fn walked(&self) {
        for (at, aside, text) in self.slips.take() {
            if let Err(error) = fs::rename(&at, &aside).and_then(|()| fs::write(&at, &text)) {
                self.slipped
                    .borrow_mut()
                    .get_or_insert_with(|| format!("{}: {error}", at.display()));
            }
        }
    }
}

/// The refusal of the judgement of the play.
fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "the other account owns it or may write it, in the play",
    )
}

/// The path on disk of the path `path` of the tree at `tree`.
fn on_disk(tree: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(tree.to_owned(), |at, name| at.join(disk_name(name)))
}

/// The tree of one case on disk and the importer over it.
pub(super) struct Disk {
    /// The home of the importer: the list of folders and the memory.
    home: PathBuf,
    /// The tree.
    tree: PathBuf,
    /// Where what the play deletes or replaces is kept until the case ends.
    gone: PathBuf,
    /// The entries moved there.
    removed: usize,
    /// The importer, where it runs.
    importer: Option<Importer>,
    /// The keeper.
    kept: Kept,
    /// The folders whose listing is denied on disk, each with its path when it was denied.
    denied: BTreeSet<Id>,
    /// Whether a listing was ever denied in the case.
    ever_denied: bool,
    /// The lines that the model handed on and that the ticks before compared.
    compared: usize,
}

impl Disk {
    /// The tree of the start of every play in the folder `case`, with its listed folders on the
    /// list of the home there.
    fn new(case: &Path) -> io::Result<Self> {
        let tree = case.join("tree");
        let gone = case.join("gone");
        for folder in ["la/a", "la/m", "up/lb/x", "aside"] {
            fs::create_dir_all(on_disk(&tree, folder))?;
        }
        fs::create_dir_all(&gone)?;
        for listed in play::LISTED {
            folders::add(case, HARNESS, &on_disk(&tree, listed))?;
        }
        Ok(Self {
            home: case.to_owned(),
            tree,
            gone,
            removed: 0,
            importer: None,
            kept: Kept::default(),
            denied: BTreeSet::new(),
            ever_denied: false,
            compared: 0,
        })
    }

    /// The path on disk of the path `path` of the tree.
    fn disk(&self, path: &str) -> PathBuf {
        on_disk(&self.tree, path)
    }

    /// Moves what lies at `path` of the tree out of the tree, where something does.
    fn remove(&mut self, path: &str) -> io::Result<()> {
        let at = self.disk(path);
        if fs::symlink_metadata(&at).is_err() {
            return Ok(());
        }
        self.removed += 1;
        fs::rename(at, self.gone.join(self.removed.to_string()))
    }

    /// Makes the file at `path` of the tree hold what the play's file there holds: the lines that
    /// it lacks are appended, and a file that the play holds alone is made.
    fn write(&self, play: &Play, path: &str) -> io::Result<()> {
        let Some(text) = play.text(path) else {
            return Ok(());
        };
        let at = self.disk(path);
        let held = match fs::read(&at) {
            Ok(held) => held,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        let rest = text
            .as_bytes()
            .strip_prefix(held.as_slice())
            .ok_or_else(|| {
                io::Error::other(format!(
                    "the file at {path} holds what the play's does not begin with"
                ))
            })?;
        if !rest.is_empty() {
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&at)?
                .write_all(rest)?;
        }
        Ok(())
    }

    /// Does on disk what the operation `op` did to the tree of `play`.
    fn act(&mut self, op: &Op, play: &Play) -> io::Result<()> {
        match op {
            Op::Tick | Op::Short(_) => {
                // The lines that a turn of the judgement wrote at the tick; a file put in the
                // place of another is put there once the walk is done.
                for path in play.files() {
                    if !play.slipped().contains(&path) {
                        self.write(play, &path)?;
                    }
                }
            }
            Op::Write(_, file) => self.write(play, file)?,
            Op::New(_, folder, key) | Op::Blank(_, folder, key) => {
                self.write(play, &format!("{folder}/k{key}"))?;
            }
            Op::Grant(..)
            | Op::Take(..)
            | Op::Deny(_)
            | Op::Allow(_)
            | Op::Turn(_)
            | Op::Slip(_)
            | Op::Flick(_) => {}
            Op::Hide(file) => fs::rename(self.disk(file), self.disk(&format!("{file}.hidden")))?,
            Op::Unhide(file) => {
                fs::rename(self.disk(&format!("{file}.hidden")), self.disk(file))?;
            }
            Op::Rename(_, folder, name) => {
                fs::rename(self.disk(folder), self.disk(&renamed(folder, name)))?;
            }
            Op::Move(_, from, folder) => {
                let to = into(from, folder);
                self.remove(&to)?;
                fs::rename(self.disk(from), self.disk(&to))?;
            }
            Op::Copy(_, file, folder) => {
                let to = into(file, folder);
                self.remove(&to)?;
                fs::copy(self.disk(file), self.disk(&to))?;
            }
            Op::Delete(_, path) => self.remove(path)?,
            Op::Make(_, folder) => fs::create_dir(self.disk(folder))?,
            Op::Away(listed) => {
                fs::rename(self.disk(listed), self.disk(&format!("{listed}-away")))?;
            }
            Op::Back(listed) => {
                fs::rename(self.disk(&format!("{listed}-away")), self.disk(listed))?;
            }
            Op::Stop => {
                if let Some(mut importer) = self.importer.take() {
                    importer.stop(&mut self.kept);
                }
            }
            Op::Start => {
                self.importer = Some(Importer::start(
                    &self.home,
                    HARNESS,
                    no_resume,
                    &mut self.kept,
                )?);
            }
            Op::Link(_, file, folder) => {
                fs::hard_link(self.disk(file), self.disk(&into(file, folder)))?;
            }
            Op::Swap(_, one, other) => {
                self.removed += 1;
                let aside = self.gone.join(format!("swap-{}", self.removed));
                fs::rename(self.disk(one), &aside)?;
                fs::rename(self.disk(other), self.disk(one))?;
                fs::rename(aside, self.disk(other))?;
            }
            Op::Replace(file) => {
                self.remove(file)?;
                self.write(play, file)?;
            }
        }
        Ok(())
    }

    /// Denies on disk the listing of each folder of `play` whose listing the other account denied,
    /// and gives it back to each that it no longer denies and that is still in the tree.
    fn deny(&mut self, play: &Play) {
        let now = play.denied();
        for (id, path) in &now {
            if !self.denied.contains(id) {
                deny_listing(&self.disk(path), true);
                self.ever_denied = true;
            }
        }
        for id in &self.denied {
            if !now.contains_key(id)
                && let Some(path) = play.path_of(*id)
            {
                deny_listing(&self.disk(&path), false);
            }
        }
        self.denied = now.into_keys().collect();
    }

    /// A tick of the importer over the tree, stopped short after `short` parts of lines where it
    /// says so, held to the lines that the tick of the model handed on.
    fn tick(&mut self, play: &Play, short: Option<usize>) -> Result<(), String> {
        let sight = play
            .last_sight()
            .ok_or("the play has no sight of the tick")?;
        let judge = Sighted::new(&self.tree, sight, play);
        for path in play.slipped() {
            self.removed += 1;
            let aside = self.gone.join(format!("slip-{}", self.removed));
            let text = play
                .text(path)
                .ok_or("the play put no file in the place of another")?;
            judge
                .slips
                .borrow_mut()
                .push((self.disk(path), aside, text));
        }
        self.kept.short = short;
        self.kept.parts = 0;
        self.kept.lines.clear();
        let importer = self
            .importer
            .as_mut()
            .ok_or("the play ticks where the importer does not run")?;
        let ticked = importer.tick_by(&mut self.kept, &judge);
        let (model, compared) = play.handed_since(self.compared);
        self.compared = compared;
        let handed = std::mem::take(&mut self.kept.lines);
        if !judge.slips.borrow().is_empty() {
            return Err("the importer did not say that its walk was done".to_owned());
        }
        if let Some(why) = judge.slipped.borrow().as_ref() {
            return Err(format!(
                "a file does not go into the place of another: {why}"
            ));
        }
        if let Some(path) = judge.unknown.borrow().first() {
            return Err(format!(
                "the importer judged {}, which the sight does not give",
                path.display()
            ));
        }
        if handed != model {
            return Err(format!(
                "the tick hands on {handed:?} in the importer and {model:?} in the model; the importer said {:?}",
                ticked.said
            ));
        }
        self.left(play, &judge)
            .map_err(|why| format!("{why}; the importer said {:?}", ticked.said))
    }

    /// The places of the importer, which the readers find by its home.
    fn places(&self) -> Option<std::sync::Arc<Places>> {
        find::of(&self.home, HARNESS)
    }

    /// Holds what the importer left for the readers of each session of the play to what the model
    /// left, and what a reader reads by the judgement `judge` of the tick to what the file holds.
    fn left(&self, play: &Play, judge: &Sighted) -> Result<(), String> {
        let places = self.places().ok_or("an importer that runs has no places")?;
        for n in 1..=play::KEYS {
            let model = play.finding(n);
            let found = places.find(&play::session(n));
            let agrees = match (&model, &found) {
                (reference::Finding::At { path, from, .. }, Finding::At(place)) => {
                    let at = self.disk(path);
                    if place.listed.join(&place.under) != at || place.from() != *from as u64 {
                        false
                    } else {
                        self.read(play, judge, path, place)?;
                        true
                    }
                }
                (reference::Finding::NotLooked, Finding::NotLooked)
                | (reference::Finding::NoneListed, Finding::NoneListed)
                | (reference::Finding::NotSure, Finding::NotSure)
                | (reference::Finding::Gone, Finding::Gone)
                | (reference::Finding::Refused, Finding::Refused) => true,
                _ => false,
            };
            if !agrees {
                return Err(format!(
                    "the tick leaves {found:?} of the session {n} in the importer and {model:?} in the model"
                ));
            }
        }
        Ok(())
    }

    /// Reads the file at `place` as a reader does, by the judgement `judge` of the tick, and holds it
    /// to the play's file at `path`: the same bytes, where the judgement passes before the read and
    /// after it, and another file where one took its place between the walk and the reads.
    fn read(&self, play: &Play, judge: &Sighted, path: &str, place: &Place) -> Result<(), String> {
        let text = play
            .text(path)
            .ok_or("the model bound no file of the play")?;
        let (before, after, _) = judge.item(&self.disk(path));
        let expected = if play.slipped().iter().any(|slipped| slipped == path) {
            Err(Unopened::Another)
        } else if before || after {
            Err(Unopened::Refused)
        } else {
            Ok(text.into_bytes())
        };
        let read = place
            .open_by(judge)
            .and_then(|reading| reading.read_at(0, usize::MAX));
        if read != expected {
            return Err(format!(
                "a reader reads {read:?} of {path} and the play gives {expected:?}"
            ));
        }
        // The file there is the one that the importer names.
        let identity = match Handle::at(&self.disk(path)) {
            Ok(Opened::File(file)) => file.identity().map_err(|error| error.to_string())?,
            other => return Err(format!("no file lies at {path}: {other:?}")),
        };
        if (identity == place.identity) == (expected == Err(Unopened::Another)) {
            return Err(format!("the place of {path} names another file"));
        }
        Ok(())
    }

    /// Holds that a start gives the files that the model kept and has looked at nothing else yet, and
    /// that nobody finds the places of an importer that went. A file in a folder whose listing is
    /// denied does not open.
    fn unlooked(&self, runs: bool, play: &Play) -> Result<(), String> {
        match self.places() {
            Some(places) if runs => {
                for n in 1..=play::KEYS {
                    let found = places.find(&play::session(n));
                    let kept = play.kept(n);
                    let denied = kept.as_ref().is_some_and(|(path, _)| {
                        let over = |denied: &String| path.starts_with(&format!("{denied}/"));
                        play.denied().values().any(over)
                    });
                    let agrees = match (&found, &kept) {
                        (Finding::At(place), Some((path, from))) => {
                            place.listed.join(&place.under) == self.disk(path)
                                && place.from() == *from as u64
                        }
                        (Finding::NotLooked, None) => true,
                        (Finding::NotLooked, Some(_)) => denied,
                        _ => false,
                    };
                    if !agrees {
                        return Err(format!(
                            "a start leaves {found:?} of the session {n} in the importer and {kept:?} in the model"
                        ));
                    }
                }
                Ok(())
            }
            None if !runs => Ok(()),
            places => Err(format!("the importer runs: {runs}, and it left {places:?}")),
        }
    }
}

impl Mirror for Disk {
    fn applied(&mut self, op: &Op, play: &Play) -> Result<(), String> {
        self.act(op, play)
            .map_err(|error| format!("{op} does not apply on disk: {error}"))?;
        self.deny(play);
        match op {
            Op::Tick => self.tick(play, None),
            Op::Short(n) => self.tick(play, Some(*n)),
            Op::Start => self.unlooked(true, play),
            Op::Stop => self.unlooked(false, play),
            _ => Ok(()),
        }
    }

    /// Gives back every listing that the case denied, so that its folder can be removed.
    fn end(&mut self) {
        if self.ever_denied {
            allow_all(&self.home);
        }
    }
}

/// Plays the steps `steps` in the folder `case`, on disk and in the model, settles, and holds
/// the importer to the model after each tick.
fn play_on_disk(case: &Path, steps: &[play::Step]) -> Result<(), String> {
    let disk = Disk::new(case).map_err(|error| format!("the tree does not make: {error}"))?;
    let mut play = Play::against(Box::new(disk));
    for step in steps {
        for op in play.resolve(step) {
            play.apply(&op);
        }
    }
    let checked = play.check();
    let result = match play.disagreed() {
        Some(why) => Err(format!(
            "{why}\nthe operations played, a fixed case as it stands: {}",
            play.played()
        )),
        None => checked,
    };
    play.end();
    result
}

/// Plays the operations of `script` after the start of a play, on disk and in the model, and
/// settles: the importer hands on what the model does after each tick.
fn play_script(name: &str, script: &str) {
    let home = Home::new(name).unwrap();
    let case = home.folder().join("case");
    fs::create_dir_all(&case).unwrap();
    let disk = Disk::new(&case).unwrap();
    let mut play = Play::against(Box::new(disk));
    play.script(script);
    let checked = play.check();
    play.end();
    if let Some(why) = play.disagreed() {
        panic!("{why}\nthe operations played: {}", play.played());
    }
    if let Err(why) = checked {
        panic!("{why}");
    }
}

/// The property in the lane `lane`: in every sequence that the seed draws, of which it plays one
/// in [`LANES`], the importer hands on after each tick what the model does. Once one fails, it
/// plays each that the shrink tries. A failure names the sequence and prints the shrunk steps and
/// the operations that they played.
fn every_sequence_in_the_lane_agrees(lane: u64) {
    let home = Home::new(&format!("import-against-{lane}")).unwrap();
    let config = Config {
        cases: CASES,
        ..hive_core::strategy::config()
    };
    let mut runner = TestRunner::new(config);
    let (drawn, first) = (
        std::cell::Cell::new(0_u64),
        std::cell::Cell::new(None::<u64>),
    );
    let result = runner.run(
        &proptest::collection::vec(play::step(), 1..=play::STEPS_MOST),
        |steps| {
            let n = drawn.get();
            drawn.set(n + 1);
            if first.get().is_none() && n % LANES != lane {
                return Ok(());
            }
            let case = home.folder().join(format!("c{n}"));
            fs::create_dir_all(&case).map_err(|error| TestCaseError::fail(error.to_string()))?;
            let result = play_on_disk(&case, &steps);
            let _ = fs::remove_dir_all(&case);
            if result.is_err() && first.get().is_none() {
                first.set(Some(n + 1));
            }
            result.map_err(TestCaseError::fail)
        },
    );
    match result {
        Ok(()) => {}
        Err(TestError::Fail(why, steps)) => {
            let drawn = first.get().unwrap_or_default();
            panic!(
                "the sequence drawn {drawn} of the seed hands on otherwise in the importer than in the model: {why}\nthe shrunk steps: {steps:?}"
            )
        }
        Err(error) => panic!("{error}"),
    }
}

/// The lanes, each a test of its own.
macro_rules! lanes {
    ($($name:ident = $lane:literal;)*) => {
        $(
            /// The property, in one of its lanes.
            #[test]
            fn $name() {
                every_sequence_in_the_lane_agrees($lane);
            }
        )*
    };
}

lanes! {
    the_importer_hands_on_what_the_model_does_lane_00 = 0;
    the_importer_hands_on_what_the_model_does_lane_01 = 1;
    the_importer_hands_on_what_the_model_does_lane_02 = 2;
    the_importer_hands_on_what_the_model_does_lane_03 = 3;
    the_importer_hands_on_what_the_model_does_lane_04 = 4;
    the_importer_hands_on_what_the_model_does_lane_05 = 5;
    the_importer_hands_on_what_the_model_does_lane_06 = 6;
    the_importer_hands_on_what_the_model_does_lane_07 = 7;
    the_importer_hands_on_what_the_model_does_lane_08 = 8;
    the_importer_hands_on_what_the_model_does_lane_09 = 9;
    the_importer_hands_on_what_the_model_does_lane_10 = 10;
    the_importer_hands_on_what_the_model_does_lane_11 = 11;
    the_importer_hands_on_what_the_model_does_lane_12 = 12;
    the_importer_hands_on_what_the_model_does_lane_13 = 13;
    the_importer_hands_on_what_the_model_does_lane_14 = 14;
    the_importer_hands_on_what_the_model_does_lane_15 = 15;
}

/// The start of a play on disk: the importer reads the line of each transcript, as the model does.
#[test]
fn the_start_of_a_play_agrees() {
    play_script("import-against-start", "");
}

/// Half B 6 of the review of #415, on disk: a file whose lines named another session is passed
/// over for the rest of the run, so a line of the other account written into it under a grant that
/// no tick saw while it was passed over is handed on as the model hands it on, with the excuse of
/// a grant unseen. It holds the importer's memory of such files.
#[test]
fn a_file_whose_lines_named_another_session_is_passed_over_on_disk() {
    play_script(
        "import-against-others",
        "swap p la/m/k1 up/lb/x/k2; delete p up/lb/x/k2; tick; grant la/m/k1; tick; write o la/m/k1; take la/m/k1; new p up/lb/x 2; swap p la/m/k1 up/lb/x/k2; tick",
    );
}

/// Half B 7 of the review of #415, on disk: a folder seen refused again after its pass hands its
/// mark again to each file under it, one it handed it to before as well. It holds that a mark set
/// anew on a folder forgets the files that it was handed to.
#[test]
fn a_folder_seen_refused_again_hands_its_mark_again_on_disk() {
    play_script(
        "import-against-forget",
        "grant la/a; make o la/a/q; tick; take la/a; new p la/a 3; tick; move p la/a/k3 la/m; tick; move p la/m/k3 la/a; grant-deep la/a; write o la/a/k3; tick; take-deep la/a; tick; write p la/a/k3; tick",
    );
}

/// Half B, the rule `other`, on disk: a transcript never read that the other account hid by a
/// name under a folder seen refused gets the mark of the folder at its pass under that name, so
/// that once its name is given back it is read on from its end and the line of the other account
/// in it is passed over.
#[test]
fn a_hidden_transcript_gets_the_mark_of_its_folder_on_disk() {
    play_script(
        "import-against-other",
        "new p la/m 3; grant-deep la/m; write o la/m/k3; hide la/m/k3; tick; take-deep la/m; tick; grant la/m; unhide la/m/k3; take la/m; tick; write p la/m/k3; tick",
    );
}

/// Half B 8 of the review of #415, on disk: i1, a file put in the place of a transcript between
/// the walk and the read; b1, a transcript whose first line names no session; i3, a grant that
/// stands at the judgement before a read alone.
#[test]
fn the_turns_between_the_walk_and_the_read_and_a_first_line_that_names_no_session_on_disk() {
    for (name, script) in [
        (
            "import-against-slip",
            "write p la/m/k1; slip la/m/k1; tick; take la/m; tick",
        ),
        (
            "import-against-slip-choice",
            "new p la/a 3; copy p la/a/k3 la/m; slip la/a/k3; tick; take la/a; tick",
        ),
        (
            "import-against-blank",
            "blank p la/a 3; tick; write p la/a/k3; tick",
        ),
        (
            "import-against-blank-grant",
            "blank p la/a 3; tick; grant la/a/k3; write o la/a/k3; tick; take la/a/k3; tick",
        ),
        (
            "import-against-flick",
            "write p la/m/k1; flick la/m/k1; tick; tick",
        ),
        (
            "import-against-flick-choice",
            "new p la/a 3; flick la/a/k3; tick; tick",
        ),
    ] {
        play_script(name, script);
    }
}

/// Round 5's break m20 on disk, which the drawn sequences no longer reach within the lanes: a
/// file that takes a session over on a tick that the store stops short before it is read does not
/// take the binding, and is read on the next tick, even where it is as long as what the session
/// read.
#[test]
fn a_take_over_stopped_short_is_read_on_the_next_tick_on_disk() {
    play_script(
        "import-against-short-take-over",
        "delete p la/m/k1; new p up/lb 1; short 0; tick",
    );
}
