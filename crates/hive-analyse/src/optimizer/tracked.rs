//! The seam of [`super::stale`] over a repository of git: what its index holds now, and what its
//! history held.
//!
//! The index and the history are asked, and never the disk by a path that an instruction file
//! names. So a link in the repository leads nowhere, and no share is touched. What a commit took away
//! is read from the objects of git ([`super::objects`]). A question that has no answer is
//! [`Stands::Unknown`], and a finder is then silent.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use hive_core::id::ExternalId;

use super::git::{Git, GitError};
use super::objects::{Change, Entry, Objects};
use super::stale::{Renamed, Repository, Runner, Stands};

/// The names of instruction files. A word that only they hold is not held by the repository.
pub const INSTRUCTIONS: &[&str] = &["AGENTS.md", "CLAUDE.local.md", "CLAUDE.md", "GEMINI.md"];

/// The fewest signs of a word that is looked for. A shorter one stands in too many places.
pub const SHORTEST: usize = 5;

/// The most files that a commit took away, and the most that it added, among which a pair is looked for,
/// those with the same bytes not counted. Of a greater commit nothing is told: the right one may be any.
const PAIRED: usize = 64;

/// The least that two files share, in hundredths, for one to be the other under a new name, as git has
/// it.
const ALIKE: usize = 50;

/// The most questions to the history of paths and commands, each of which git answers by going through
/// its commits. What is asked beyond them is unknown.
const ASKS: usize = 256;

/// The longest that one pass over a repository takes, from [`Tracked::new`] on.
const PASS: Duration = Duration::from_secs(60);

/// The most commits of a file that lists commands which are looked at, the most renames of one file
/// that are followed, and the most commits since a rename that changed the file.
const BACK: usize = 128;

/// The mode of another repository, a submodule.
const SUBMODULE: &str = "160000";

/// The files of a repository that git tracks, and its history.
pub struct Tracked {
    git: Git,
    /// The files of the index.
    files: BTreeMap<String, Entry>,
    /// The folders above them.
    folders: BTreeSet<String>,
    objects: Mutex<Objects>,
    /// The words of the files, read when the first is asked for.
    words: Mutex<Option<Words>>,
    /// How often the history was asked.
    asked: AtomicUsize,
    /// Its first commit.
    first: Option<ExternalId>,
}

impl Tracked {
    /// The repository in which the folder of `git` lies. Its paths count from the root of the
    /// working copy, so `git` stands there.
    pub fn new(git: &Git) -> Result<Self, GitError> {
        let git = git.within(PASS)?;
        // Each is a mode, an object, the side of a conflict, and behind a tab the path.
        let listed = git.parts(&["ls-files", "-s", "-z"])?;
        let files: BTreeMap<String, Entry> = listed
            .iter()
            .filter_map(|one| {
                let (entry, path) = one.split_once('\t')?;
                let mut entry = entry.split(' ').map(str::to_owned);
                let (mode, object) = (entry.next()?, entry.next()?);
                Some((path.to_owned(), Entry { mode, object }))
            })
            .collect();
        let objects = Mutex::new(Objects::open(&git)?);
        let first = git.first_commit()?;
        let mut folders = BTreeSet::new();
        for file in files.keys() {
            let mut path = file.as_str();
            while let Some((above, _)) = path.rsplit_once('/') {
                if !folders.insert(above.to_owned()) {
                    break;
                }
                path = above;
            }
        }
        Ok(Self {
            git,
            files,
            folders,
            objects,
            words: Mutex::default(),
            asked: AtomicUsize::new(0),
            first,
        })
    }

    /// The instruction files that git tracks, by their paths and in their order. A link is none of them.
    pub fn instructions(&self) -> impl Iterator<Item = &str> {
        let files = self.files.iter();
        let plain = files.filter(|(path, entry)| entry.mode.starts_with("100") && instructs(path));
        plain.map(|(path, _)| path.as_str())
    }

    /// The bytes of a file of the working copy with the ends of lines that git holds. A checkout can have
    /// a CR before each LF where git holds none, and a proposal is made of the file as git holds it.
    pub fn as_held(&self, path: &str, bytes: Vec<u8>) -> Vec<u8> {
        let returns = |bytes: &[u8]| bytes.iter().filter(|byte| **byte == b'\r').count();
        let ends = bytes.iter().filter(|byte| **byte == b'\n').count();
        let both = bytes.windows(2).filter(|two| two == b"\r\n").count();
        let is_so = ends > 0 && both == ends && returns(&bytes) == ends;
        if !is_so || self.blob(path).is_none_or(|held| held.contains('\r')) {
            return bytes;
        }
        bytes.into_iter().filter(|byte| *byte != b'\r').collect()
    }

    /// Whether some lines of a file of the working copy end in CR LF and others in LF, where git holds no
    /// CR. Git would not write it so, and no change of it is offered.
    pub fn has_both_ends(&self, path: &str, bytes: &[u8]) -> bool {
        let ends = bytes.iter().filter(|byte| **byte == b'\n').count();
        let both = bytes.windows(2).filter(|two| two == b"\r\n").count();
        let is_so = both > 0 && both < ends;
        is_so && self.blob(path).is_some_and(|held| !held.contains('\r'))
    }

    /// Whether both are checkouts of one repository: they share the folder of git, as worktrees do, or
    /// their first commit, as clones do ([`Git::first_commit`]). A shallow clone does not hold it, and counts
    /// as another repository.
    pub fn is_same(&self, other: &Self) -> bool {
        let common = |one: &Self| {
            let folder = one.git.line(&["rev-parse", "--git-common-dir"]).ok()?;
            std::fs::canonicalize(one.git.folder().join(folder)).ok()
        };
        let is_one = common(self).is_some_and(|folder| common(other) == Some(folder));
        is_one || self.first.is_some() && self.first == other.first
    }

    /// Whether questions were left without an answer since there were too many, git was too slow or a
    /// reader gave all that it may, so that something may be stale that nobody was told of.
    pub fn was_cut_short(&self) -> bool {
        self.git.was_late()
            || self.asked.load(Ordering::Relaxed) > ASKS
            || lock(&self.objects).is_used_up()
            || lock(&self.words)
                .as_ref()
                .is_some_and(|words| words.is_cut_short)
    }

    /// Whether the index holds a file or a folder of a path, or of a longer one that ends with it.
    fn stands(&self, path: &str) -> bool {
        let mut all = self.files.keys().chain(&self.folders);
        all.any(|one| {
            let above = one.strip_suffix(path);
            above.is_some_and(|above| above.is_empty() || above.ends_with('/'))
        })
    }

    /// The text of a file of the index.
    fn blob(&self, path: &str) -> Option<String> {
        self.text(&self.files.get(path)?.object)
    }

    fn text(&self, object: &str) -> Option<String> {
        String::from_utf8(lock(&self.objects).file(object).ok()?).ok()
    }

    /// Whether something that git does not track lies at a path, as what a build made does.
    fn untracked(&self, folder: &str, path: &str) -> Result<bool, GitError> {
        let mut args = vec!["ls-files".to_owned(), "-o".into(), "-z".into(), "--".into()];
        args.push(format!(":(top,literal){path}"));
        if !folder.is_empty() {
            args.push(format!(":(top,literal){folder}/{path}"));
        }
        Ok(!self.git.bytes(&args, b"")?.is_empty())
    }

    /// Whether a path lies in another repository below this one, or an ignore rule names it, so that it
    /// may stand on the disk of whoever reads of it.
    fn is_elsewhere(&self, paths: &[&str]) -> Result<bool, GitError> {
        let inside = |path: &str| {
            let mut submodules = self.files.iter().filter(|(_, one)| one.mode == SUBMODULE);
            submodules.any(|(above, _)| path.strip_prefix(above).is_some_and(is_below))
        };
        if paths.iter().any(|path| inside(path)) {
            return Ok(true);
        }
        let mut args = vec!["check-ignore", "--no-index", "--"];
        args.extend(paths);
        // It ends with 1 where no rule names one of them.
        Ok(self.git.run(&args, b"")?.status.code() != Some(1))
    }

    /// The last commits in which something of these paths changed, the newest first.
    fn commits(&self, most: usize, paths: &[&str]) -> Option<Vec<String>> {
        let most = format!("-{most}");
        let mut args = vec![&*most, "HEAD", "--"];
        args.extend(paths);
        self.rev_list(&args)
    }

    /// What `rev-list` gives, as long as not too much was asked.
    fn rev_list(&self, args: &[&str]) -> Option<Vec<String>> {
        if self.asked.fetch_add(1, Ordering::Relaxed) >= ASKS {
            return None;
        }
        let args = [&["rev-list"], args].concat();
        let commits = self.git.line(&args).ok()?;
        Some(commits.lines().map(str::to_owned).collect())
    }

    /// What a commit changed against its first parent, `None` where it has none.
    fn changes(&self, commit: &str) -> Option<Vec<Change>> {
        let mut objects = lock(&self.objects);
        let parent = objects.parent(commit).ok()??;
        objects.changes(Some(&parent), commit).ok()
    }

    /// The commit that took a path away, with the whole path that stood there and what the commit
    /// changed.
    fn taken(&self, path: &str) -> Option<(String, String, Vec<Change>)> {
        let (file, below) = (
            format!(":(top,glob)**/{path}"),
            format!(":(top,glob)**/{path}/**"),
        );
        // Nothing of that name stands now, so the last change is where it went, but where only the index
        // lacks it.
        let commit = self.commits(1, &[&file, &below])?.pop()?;
        let changes = self.changes(&commit)?;
        let mut gone = changes.iter().filter(|one| one.is.is_none());
        let gone = gone.find_map(|one| {
            let above = one.path.match_indices(path).map(|(at, _)| at);
            let mut whole = above.filter(|at| *at == 0 || one.path[..*at].ends_with('/'));
            let end = whole.find(|at| is_below(&one.path[at + path.len()..]))? + path.len();
            Some(one.path[..end].to_owned())
        })?;
        Some((commit, gone, changes))
    }

    /// The path that a file has now which a commit took away, by one unbroken chain of renames. It ends
    /// at a path only where no commit since took that one away, and none put another file in its place:
    /// one that is less than half like it. A file that came there is one of another branch, since git
    /// leaves out a merge that took a side as it was, so it is held against the one that was renamed.
    fn follow(&self, path: &str, commit: &str, changes: Vec<Change>) -> Option<String> {
        let (mut path, mut commit, mut changes) = (path.to_owned(), commit.to_owned(), changes);
        // What one commit left is what the next one found, so it is read once.
        let mut last = None;
        'renames: for _ in 0..BACK {
            path = self.renamed(&path, &changes)?;
            let left = changes.iter().find(|one| one.path == path)?;
            let left = left.is.as_ref()?.object.clone();
            for since in self.since(&commit, &path)? {
                let changed = self.changes(&since)?;
                let Some(it) = changed.iter().find(|one| one.path == path) else {
                    continue;
                };
                match (&it.was, &it.is) {
                    (_, None) => {
                        (commit, changes) = (since, changed);
                        continue 'renames;
                    }
                    (was, Some(is)) => {
                        let was = was.as_ref().map_or(&left, |was| &was.object);
                        if *was != is.object && !self.is_alike(was, &is.object, &mut last)? {
                            return None;
                        }
                    }
                }
            }
            return self.files.contains_key(&path).then_some(path);
        }
        None
    }

    /// Whether one version of a file is at least half like another, with the one that was read last.
    fn is_alike(&self, was: &str, is: &str, last: &mut Option<(String, Vec<u8>)>) -> Option<bool> {
        let mut objects = lock(&self.objects);
        let was = match last.take() {
            Some((object, bytes)) if object == was => bytes,
            _ => objects.file(was).ok()?,
        };
        let is_now = objects.file(is).ok()?;
        let is_alike = alike(&was, &is_now) >= ALIKE;
        *last = Some((is.to_owned(), is_now));
        Some(is_alike)
    }

    /// The commits since another one that changed a file, the oldest first, or `None` for more than
    /// [`BACK`].
    fn since(&self, commit: &str, path: &str) -> Option<Vec<String>> {
        let range = format!("{commit}..HEAD");
        let most = format!("-{}", BACK + 1);
        let at = format!(":(top,literal){path}");
        let mut commits = self.rev_list(&[&most, &range, "--", &at])?;
        commits.reverse();
        (commits.len() <= BACK).then_some(commits)
    }

    /// The path that a commit gave a file which it took away, by the pairs that git makes. A file that
    /// went and one that came are one pair where they alone hold the same bytes. Of the others, two are
    /// one where each is the one most like the other. Where another could be meant as well, none is told.
    fn renamed(&self, path: &str, changes: &[Change]) -> Option<String> {
        let gone = changes.iter().find(|one| one.path == path)?;
        let was = gone.was.as_ref().filter(|was| was.is_file())?;
        if gone.is.is_some() {
            return None;
        }
        let (mut went, mut came) = (Vec::new(), Vec::new());
        // How many of each hold the same bytes.
        let mut holding: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for one in changes {
            match (&one.was, &one.is) {
                (Some(was), None) if was.is_file() => {
                    holding.entry(&was.object).or_default().0 += 1;
                    went.push((&*one.path, &*was.object));
                }
                (None, Some(is)) if is.is_file() => {
                    holding.entry(&is.object).or_default().1 += 1;
                    came.push((&*one.path, &*is.object));
                }
                _ => {}
            }
        }
        match holding.get(&*was.object) {
            Some((1, 1)) => {
                let twin = came.iter().find(|(_, object)| *object == was.object);
                return twin.map(|(path, _)| (*path).to_owned());
            }
            Some((_, 0)) => {}
            // Of several alike none can be told for the one.
            _ => return None,
        }
        // A pair with the same bytes is one already, and neither of the two belongs to another file.
        for files in [&mut went, &mut came] {
            files.retain(|(_, object)| holding.get(object) != Some(&(1, 1)));
            if files.len() > PAIRED {
                return None;
            }
        }
        let mut objects = lock(&self.objects);
        let to = most_alike(&mut objects, (path, &was.object), &came)?;
        let back = most_alike(&mut objects, to, &went)?;
        (back.0 == path).then(|| to.0.to_owned())
    }

    /// The commit after which the file of a runner did not list a command any more.
    fn unlisted(&self, runner: Runner, file: &str, name: &str) -> Option<String> {
        let at = format!(":(top,literal){file}");
        let lists = |entry: &Option<Entry>| {
            let text = self.text(&entry.as_ref()?.object)?;
            Some(listed(runner, &text)?.contains(name))
        };
        for commit in self.commits(BACK, &[&at])? {
            let changes = self.changes(&commit)?;
            let change = changes.into_iter().find(|change| change.path == file)?;
            if lists(&change.was)? {
                return lists(&change.is).is_some_and(|is| !is).then_some(commit);
            }
        }
        None
    }
}

/// The words of a repository: those that its files hold now, and those that its history took away.
///
/// The files are read once, and the history from its last commit back for as long as a word that is
/// asked for has not been met, so that many words cost no more than one that never was.
struct Words {
    /// What reads them, `None` where nothing more can be read. What was not met by then is unknown.
    objects: Option<Objects>,
    here: BTreeSet<String>,
    /// The commits not looked at yet, the next one last, each with its parents behind it.
    commits: Vec<String>,
    /// The commit that took each word away.
    gone: BTreeMap<String, String>,
    /// Whether the reader gave all that it may before the words were read.
    is_cut_short: bool,
}

impl Words {
    fn open(git: &Git, files: &BTreeMap<String, Entry>) -> Self {
        let mut words = Self {
            objects: None,
            here: BTreeSet::new(),
            commits: Vec::new(),
            gone: BTreeMap::new(),
            is_cut_short: false,
        };
        let files = files.iter().filter(|(path, _)| !instructs(path));
        let objects: BTreeSet<&str> = files
            .filter(|(_, entry)| entry.is_file())
            .map(|(_, entry)| entry.object.as_str())
            .collect();
        // The words of a file that could not be read are not known, so no other is known to be gone.
        let read = (|| {
            let mut from = Objects::open(git).ok()?;
            for object in objects {
                let Ok(file) = from.file(object) else {
                    words.is_cut_short = from.is_used_up();
                    return None;
                };
                words.here.extend(read(&file));
            }
            let commits = git.line(&["rev-list", "--reverse", "--parents", "HEAD", "--"]);
            words.commits = commits.ok()?.lines().map(str::to_owned).collect();
            Some(from)
        })();
        words.objects = read;
        words
    }

    fn ask(&mut self, word: &str) -> Stands {
        if self.here.contains(word) {
            return Stands::Here;
        }
        loop {
            if let Some(commit) = self.gone.get(word) {
                return Stands::Gone {
                    commit: commit.clone(),
                    renamed: None,
                };
            }
            if self.back().is_none() {
                let read = self.objects.take();
                self.is_cut_short |= read.is_some_and(|read| read.is_used_up());
                return Stands::Unknown;
            }
        }
    }

    /// Goes one commit back, `None` where there is none or it cannot be read. A merge takes nothing
    /// away that its sides did not.
    fn back(&mut self) -> Option<()> {
        let objects = self.objects.as_mut()?;
        let line = self.commits.pop()?;
        let commits: Vec<&str> = line.split(' ').collect();
        let [commit, parent] = commits.as_slice() else {
            return Some(());
        };
        let (mut was, mut is) = (BTreeSet::new(), BTreeSet::new());
        for change in objects.changes(Some(parent), commit).ok()? {
            if instructs(&change.path) {
                continue;
            }
            for (entry, words) in [(change.was, &mut was), (change.is, &mut is)] {
                if let Some(entry) = entry.filter(Entry::is_file) {
                    words.extend(read(&objects.file(&entry.object).ok()?));
                }
            }
        }
        for word in was
            .difference(&is)
            .filter(|word| !self.here.contains(*word))
        {
            let gone = self.gone.entry(word.clone());
            gone.or_insert_with(|| (*commit).to_owned());
        }
        Some(())
    }
}

/// What a lock holds. A thread that fell while it held it left nothing half done that would tell a
/// lie: a reader that was stopped in an answer gives no other.
fn lock<T>(held: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether what is left of a path behind a name in it is nothing, or what lies below that name.
fn is_below(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with('/')
}

/// Whether a path is that of an instruction file, by its name.
pub fn instructs(path: &str) -> bool {
    INSTRUCTIONS.contains(&path.rsplit('/').next().unwrap_or(path))
}

/// The words of a file, of at least [`SHORTEST`] letters of ASCII, digits and `_`. A file with zero
/// bytes is read with them and without them, since a text of two bytes a sign has one in each.
fn read(bytes: &[u8]) -> BTreeSet<String> {
    let words = |bytes: &[u8]| -> Vec<String> {
        let in_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
        let words = bytes.split(|byte| !in_word(*byte));
        let long = words.filter(|word| word.len() >= SHORTEST);
        long.map(|word| String::from_utf8_lossy(word).into_owned())
            .collect()
    };
    let mut found: BTreeSet<String> = words(bytes).into_iter().collect();
    if bytes.contains(&0) {
        let without: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
        found.extend(words(&without));
    }
    found
}

/// The one of some files, each a path with its object, that is most like another one and at least half
/// like it. None where two are as much like it, and where one of the same name as it is also like it and
/// is not that one: git may pair two files by their names first.
fn most_alike<'a>(
    objects: &mut Objects,
    (path, object): (&str, &str),
    files: &[(&'a str, &'a str)],
) -> Option<(&'a str, &'a str)> {
    let name = |path: &str| path.rsplit('/').next().map(str::to_owned);
    let text = objects.file(object).ok()?;
    let mut like = Vec::new();
    for (other, object) in files {
        let alike = alike(&text, &objects.file(object).ok()?);
        if alike >= ALIKE {
            like.push((alike, *other, *object));
        }
    }
    let most = like.iter().map(|(alike, ..)| *alike).max()?;
    let mut best = like.iter().filter(|(alike, ..)| *alike == most);
    let (Some(best), None) = (best.next(), best.next()) else {
        return None;
    };
    let is_rival = |other: &str| name(other) == name(path) && other != best.1;
    let has_rival = like.iter().any(|(_, other, _)| is_rival(other));
    (!has_rival).then_some((best.1, best.2))
}

/// The longest piece of a line that is held against another, as git has it.
const PIECE: usize = 64;

/// The pieces of a file: its lines, and of a longer one each [`PIECE`] bytes. Without them a page of
/// prose that changed a word in each paragraph would be like no other.
fn pieces(file: &[u8]) -> impl Iterator<Item = &[u8]> {
    let lines = file.split_inclusive(|byte| *byte == b'\n');
    lines.flat_map(|line| line.chunks(PIECE))
}

/// How much of the longer of two files stands in both, in hundredths, by the bytes of their pieces.
fn alike(one: &[u8], other: &[u8]) -> usize {
    let mut left: BTreeMap<&[u8], usize> = BTreeMap::new();
    for piece in pieces(one) {
        *left.entry(piece).or_default() += 1;
    }
    let mut both = 0;
    for piece in pieces(other) {
        if let Some(left) = left.get_mut(piece).filter(|left| **left > 0) {
            *left -= 1;
            both += piece.len();
        }
    }
    both * 100 / one.len().max(other.len()).max(1)
}

impl Repository for Tracked {
    fn first_commit(&self) -> Option<ExternalId> {
        self.first.clone()
    }

    fn path(&self, folder: &str, path: &str) -> Stands {
        if self.stands(path) {
            return Stands::Here;
        }
        match self.untracked(folder, path) {
            Ok(true) => return Stands::Here,
            Ok(false) => {}
            Err(_) => return Stands::Unknown,
        }
        let Some((commit, from, changes)) = self.taken(path) else {
            return Stands::Unknown;
        };
        let below = format!("{folder}/{path}");
        let below = below.trim_start_matches('/');
        if self.is_elsewhere(&[path, below, &from]).unwrap_or(true) {
            return Stands::Unknown;
        }
        let to = self.follow(&from, &commit, changes);
        let renamed = to.map(|to| Renamed { from, to });
        Stands::Gone { commit, renamed }
    }

    fn command(&self, runner: Runner, name: &str) -> Stands {
        let is_one = |path: &&String| {
            let file = path.rsplit('/').next().unwrap_or(path);
            match runner {
                Runner::Just => {
                    matches!(file.to_ascii_lowercase().as_str(), "justfile" | ".justfile")
                }
                Runner::Make => matches!(file, "GNUmakefile" | "Makefile" | "makefile"),
                Runner::Npm => file == "package.json",
            }
        };
        let files: Vec<&String> = self.files.keys().filter(is_one).collect();
        let [file] = files.as_slice() else {
            return Stands::Unknown;
        };
        let names = self.blob(file).and_then(|text| listed(runner, &text));
        match names.map(|names| names.contains(name)) {
            Some(true) => Stands::Here,
            Some(false) => {
                let commit = self.unlisted(runner, file, name);
                commit.map_or(Stands::Unknown, |commit| Stands::Gone {
                    commit,
                    renamed: None,
                })
            }
            None => Stands::Unknown,
        }
    }

    fn word(&self, word: &str) -> Stands {
        let in_word = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
        if word.len() < SHORTEST || !word.chars().all(in_word) {
            return Stands::Unknown;
        }
        let mut words = lock(&self.words);
        words
            .get_or_insert_with(|| Words::open(&self.git, &self.files))
            .ask(word)
    }
}

/// The commands that the file of a runner lists, `None` where it takes in others.
fn listed(runner: Runner, text: &str) -> Option<BTreeSet<String>> {
    match runner {
        Runner::Just => recipes(text),
        Runner::Make => rules(text),
        Runner::Npm => {
            let read: serde_json::Value = serde_json::from_str(text).ok()?;
            let scripts = read.get("scripts")?.as_object()?;
            Some(scripts.keys().cloned().collect())
        }
    }
}

/// The lines of a file of a runner that begin a thing of it: neither indented nor a comment.
fn heads(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !line.starts_with([' ', '\t', '#']) && !line.trim().is_empty())
}

/// The recipes and the aliases of a justfile, `None` where it takes in another file.
fn recipes(text: &str) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for line in heads(text) {
        let mut words = line.split_whitespace();
        let first = words.next()?;
        if matches!(first, "import" | "import?" | "mod" | "mod?") {
            return None;
        }
        if first == "alias" {
            names.extend(words.next().map(str::to_owned));
            continue;
        }
        let assigns = line.find(':').is_none_or(|at| line[at..].starts_with(":="));
        let name = first.trim_start_matches('@');
        let end = name.find([':', '(']).unwrap_or(name.len());
        if !assigns && !name.starts_with('[') {
            names.insert(name[..end].to_owned());
        }
    }
    Some(names)
}

/// The targets of a makefile, `None` where it takes in another file or makes names by a pattern.
fn rules(text: &str) -> Option<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for line in heads(text) {
        let first = line.split_whitespace().next()?;
        if matches!(first, "include" | "-include" | "sinclude") {
            return None;
        }
        let Some((targets, needs)) = line.split_once(':') else {
            continue;
        };
        if needs.starts_with('=') || needs.starts_with(":=") || targets.contains('=') {
            continue;
        }
        if targets.contains(['%', '$']) {
            return None;
        }
        names.extend(targets.split_whitespace().map(str::to_owned));
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> Option<BTreeSet<String>> {
        Some(names.iter().map(|name| (*name).to_owned()).collect())
    }

    #[test]
    fn the_words_of_a_file_are_read_also_where_each_sign_has_two_bytes() {
        let set = |words: &[&str]| -> BTreeSet<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        let text = "fn load_all() { cart::other2(x) }";
        assert_eq!(read(text.as_bytes()), set(&["load_all", "other2"]));
        let two: Vec<u8> = text.bytes().flat_map(|byte| [byte, 0]).collect();
        assert_eq!(read(&two), set(&["load_all", "other2"]));
        assert!(read(b"load_all\0other").contains("load_all"));
    }

    #[test]
    fn two_files_are_as_alike_as_the_lines_that_both_hold() {
        assert_eq!(alike(b"a\nb\n", b"b\na\n"), 100);
        assert_eq!(alike(b"a\na\n", b"a\nb\n"), 50);
        assert_eq!(alike(b"", b"a\n"), 0);
        assert_eq!(alike(b"", b""), 0);
        // Of a long line what stands before a change and is as long as a piece counts.
        let long = |word: &str| format!("{}{word}\n", "a".repeat(2 * PIECE));
        assert_eq!(alike(long("one").as_bytes(), long("two").as_bytes()), 96);
    }

    #[test]
    fn a_justfile_lists_its_recipes_and_its_aliases() {
        let text = "set shell := [\"sh\"]\nout := \"x:y\"\n\n# Tests.\n[private]\n@test name='':\n    \
                    cargo test\nlint: test\n    just fmt:\nalias l := lint\n";
        assert_eq!(recipes(text), set(&["l", "lint", "test"]));
        assert_eq!(recipes("import 'more.just'\ntest:\n"), None);
        assert_eq!(recipes("mod web\ntest:\n"), None);
    }

    #[test]
    fn a_makefile_lists_its_targets() {
        let text = ".PHONY: all\nOUT := x\nCC = a:b\nall out/x: src\n\tcc: x\n";
        assert_eq!(rules(text), set(&[".PHONY", "all", "out/x"]));
        assert_eq!(rules("include more.mk\nall:\n"), None);
        assert_eq!(rules("%.o: %.c\nall:\n"), None);
    }
}
