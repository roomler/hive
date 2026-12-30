//! A scan: the roots listed again, the files whose stamp moved or whose read failed read again,
//! the last good definition of a file that stopped loading kept, and what changed between two
//! snapshots. And a checkout that is added: its root alone read, and a snapshot made of the one
//! before with it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hive_core::plan::DefinitionVersion;

use super::load::{self, Asked, Known, Listed, Said};
use super::spent::Spent;
use super::{FileChange, FileState, Origin, Snapshot};
use crate::file::{Asks, Checkout, FilePath, Files, Lies, Root, Stamp};
use crate::kind::{Erased, Kinds};
use crate::problem::Code;
use crate::version::digest_of;

/// What a registry keeps of the files that the kinds ship, read once when it is made.
#[derive(Debug)]
pub(super) struct Shipped {
    /// The shipped files, read.
    pub(super) files: Vec<Arc<FileState>>,
    /// The errors of the shipped files whose path is none.
    pub(super) refused: Vec<Said>,
}

impl Shipped {
    /// The shipped files of the kinds, read.
    pub(super) fn of(kinds: &Kinds) -> Self {
        let (files, refused) = load::shipped(kinds);
        Self { files, refused }
    }
}

/// The snapshot of the roots as they stand, made from the snapshot before it (the module doc of
/// `crate::registry`). A file whose stamp is the one it had is taken over from the snapshot before,
/// and shared with it, unless `every` asks for every file to be read or the stamp is not believed
/// yet (the module doc there, A file that a scan passes over). A file that is read and does not
/// load, and loaded before, keeps the definition, the version and the places it had, with the
/// problems of its new text. A file that the listing may have missed, since its folder could not be
/// listed, is taken over as it was: only a listing that saw the folder says that a file is gone.
/// Beside it stands the canonical path of each of `roots`, in their order, and `None` for a
/// checkout behind a link of a repository, which the snapshot does not hold.
pub(super) fn refresh(
    kinds: &Kinds,
    roots: &[Known],
    shipped: &Shipped,
    before: &Snapshot,
    (files, asks): (&dyn Files, &Asks),
    every: bool,
) -> (Snapshot, Vec<Option<PathBuf>>) {
    let mut earlier: BTreeMap<&Origin, BTreeMap<&FilePath, &Arc<FileState>>> = BTreeMap::new();
    for file in &before.files {
        let of_root = earlier.entry(&file.origin).or_default();
        of_root.insert(&file.path, file);
    }
    let asked = load::roots_of(kinds, roots, &before.roots, files, asks);
    // What was known of a checkout stays also while a link is in its place.
    let linked = roots.iter().zip(&asked.places);
    let linked = linked.filter(|(_, place)| place.is_none());
    let mut lying: BTreeMap<Root, Lies> = linked
        .filter_map(|((root, _), _)| Some((root.clone(), before.checkouts.get(root)?.clone())))
        .collect();
    let Asked {
        roots,
        places,
        checkouts,
        mut said,
    } = asked;
    said.extend(shipped.refused.iter().cloned());
    let mut read_files = shipped.files.clone();
    for root in &roots {
        let origin = Origin::Root(root.clone());
        let earlier = earlier.get(&origin);
        let paths: Vec<&FilePath> = earlier
            .into_iter()
            .flat_map(BTreeMap::keys)
            .copied()
            .collect();
        let earlier = |path: &FilePath| earlier.and_then(|of_root| of_root.get(path)).copied();
        let listing = load::list(kinds, root, checkouts.get(root), &paths, files);
        // A kept project whose own folder cannot be listed stands at or below a folder that the walk
        // for the kept projects told already with the same words: one cause is told once.
        let folder = root.folder();
        for one in listing.said {
            let told = |other: &Said| {
                other.problem.message == one.problem.message
                    && folder.starts_with(&other.problem.file)
            };
            if one.path.is_some() || !said.iter().any(told) {
                said.push(one);
            }
        }
        for path in &listing.missed {
            let old = earlier(path);
            read_files.extend(old.filter(|old| old.loaded.is_some()).cloned());
        }
        let mut spent = Spent::of(root);
        for listed in listing.files {
            let Some(kind) = kinds.built().get(listed.kind) else {
                continue;
            };
            let kind = kind.as_ref();
            let old = earlier(&listed.path);
            let state = if let Some(why) = spent.over() {
                let (path, stamp) = (listed.path, listed.stamp);
                let fresh = load::left_out(kind, origin.clone(), path, stamp, why);
                left_out_again(old, fresh)
            } else {
                again(kind, root, listed, old, files, every)
            };
            spent.take(state.weight);
            read_files.push(state);
        }
    }
    for (root, checkout) in &checkouts {
        let known = before.checkouts.get(root);
        lying.extend(lies(known, checkout, files, every).map(|lies| (root.clone(), lies)));
    }
    let snapshot = load::assemble(kinds, roots, lying, read_files, said, Some(before));
    (snapshot, places)
}

/// A file at a scan: as it was where it is passed over or holds the bytes that it held, and read again
/// otherwise.
fn again(
    kind: &dyn Erased,
    root: &Root,
    listed: Listed,
    old: Option<&Arc<FileState>>,
    files: &dyn Files,
    every: bool,
) -> Arc<FileState> {
    // A read that failed is tried again at the next scan, whatever the stamp says: the
    // failure may have passed, as a file that an editor or a scanner held a moment.
    if let Some(old) = old
        && !every
        && listed.stamp.is_some()
        && old.stamp == listed.stamp
        && old.settled.load(Ordering::Relaxed)
        && !old
            .problems
            .iter()
            .any(|problem| problem.code == Code::Unreadable)
    {
        return Arc::clone(old);
    }
    let bytes = load::read_listed(files, root, &listed);
    if let Some(old) = old
        && holds_what_it_held(old, &bytes)
    {
        return restamped(old, listed.stamp);
    }
    let origin = Origin::Root(root.clone());
    let fresh = load::read(kind, origin, listed.path, listed.stamp, bytes);
    kept(old, fresh)
}

/// A file that a scan left out (`super::spent`): as it was where the scan before left it out for the same
/// reason, and otherwise with the definition that it gave last, where it gave one. It holds no bytes that a
/// later scan takes it by, so it is read once there is room for it.
fn left_out_again(old: Option<&Arc<FileState>>, fresh: FileState) -> Arc<FileState> {
    match old {
        Some(old) if old.stamp == fresh.stamp && old.problems == fresh.problems => Arc::clone(old),
        old => kept(old, fresh),
    }
}

/// Whether a file holds the bytes that it held when it was read last.
fn holds_what_it_held(old: &FileState, bytes: &io::Result<Vec<u8>>) -> bool {
    let now = bytes.as_deref().ok().map(digest_of);
    now.is_some() && now == old.bytes
}

/// A file that was read again with the bytes that it had: itself where its stamp stands, which is
/// believed from now on, and with the new stamp otherwise.
fn restamped(old: &Arc<FileState>, stamp: Option<Stamp>) -> Arc<FileState> {
    if old.stamp == stamp {
        old.settled.store(true, Ordering::Relaxed);
        return Arc::clone(old);
    }
    Arc::new(FileState {
        kind: old.kind,
        rank: old.rank.clone(),
        origin: old.origin.clone(),
        path: old.path.clone(),
        shown: old.shown.clone(),
        stamp,
        settled: AtomicBool::new(false),
        bytes: old.bytes,
        version: old.version.clone(),
        loaded: old.loaded.clone(),
        places: old.places.clone(),
        problems: old.problems.clone(),
        weight: old.weight,
    })
}

/// Where a checkout lies in git. What the snapshot before knew of it, `known`, stays, whatever its
/// file `.git` says since (the module doc of `crate::registry`, A worktree), and is added to where
/// `every` file is read.
fn lies(known: Option<&Lies>, checkout: &Checkout, files: &dyn Files, every: bool) -> Option<Lies> {
    let now = (every || known.is_none())
        .then(|| Lies::of(files, checkout))
        .flatten();
    learned(known.cloned(), now)
}

/// What is known of where a checkout lies, with what was read of it now.
fn learned(known: Option<Lies>, now: Option<Lies>) -> Option<Lies> {
    match (known, now) {
        (Some(mut known), Some(now)) => {
            known.learn(now);
            Some(known)
        }
        (known, now) => known.or(now),
    }
}

/// The files of a root that no snapshot holds yet, listed and read, and what is said of the rest:
/// what a checkout that is added brings (the module doc of `crate::registry`, A checkout added in
/// two phases).
#[derive(Debug)]
pub(super) struct Alone {
    lies: Option<Lies>,
    files: Vec<Arc<FileState>>,
    said: Vec<Said>,
}

/// The files of `root` alone, the repository with the checkout `within`, listed and read, and
/// nothing of another root.
pub(super) fn alone(kinds: &Kinds, root: &Root, within: &Checkout, files: &dyn Files) -> Alone {
    let lies = Lies::of(files, within);
    let (files, said) = load::read_root(kinds, root, Some(within), files);
    Alone { lies, files, said }
}

/// The snapshot `before` with the roots `new` and their files: the roots, the files and what was
/// said of the others taken over from `before` as they are, and the checks across files run again
/// over all of them, but where what they said stands (`super::near`, `super::kept`). Nothing here works
/// on the file system.
pub(super) fn with_roots(
    kinds: &Kinds,
    before: &Snapshot,
    new: impl Iterator<Item = (Root, Alone)>,
) -> Snapshot {
    let mut roots: BTreeSet<Root> = before.roots.iter().cloned().collect();
    let mut checkouts = before.checkouts.clone();
    let mut read_files = before.files.clone();
    let mut said = before.said.clone();
    for (root, alone) in new {
        let lies = learned(checkouts.remove(&root), alone.lies);
        checkouts.extend(lies.map(|lies| (root.clone(), lies)));
        roots.insert(root);
        read_files.extend(alone.files);
        said.extend(alone.said);
    }
    let roots = load::in_order(roots);
    load::assemble(kinds, roots, checkouts, read_files, said, Some(before))
}

/// A file that was read again and holds other bytes, against what the snapshot before held of it. Where
/// it loads with the version it had, the earlier definition is shared. Where it does not load and
/// loaded before, it keeps the last good definition, version and places, and says its problems.
fn kept(old: Option<&Arc<FileState>>, fresh: FileState) -> Arc<FileState> {
    let Some(old) = old else {
        return Arc::new(fresh);
    };
    match (&fresh.loaded, &old.loaded) {
        (Some(_), Some(last)) if fresh.version == old.version => Arc::new(FileState {
            loaded: Some(Arc::clone(last)),
            ..fresh
        }),
        (None, Some(last)) => Arc::new(FileState {
            version: old.version.clone(),
            loaded: Some(Arc::clone(last)),
            places: old.places.clone(),
            ..fresh
        }),
        _ => Arc::new(fresh),
    }
}

/// Each file whose version changed, appeared or went between two snapshots, in the order of a
/// snapshot. A file that never loaded has no version, and is in neither.
pub(super) fn changes(before: &Snapshot, after: &Snapshot) -> Vec<FileChange> {
    let versions = |snapshot: &Snapshot| -> BTreeMap<Key, (String, DefinitionVersion)> {
        snapshot
            .files
            .iter()
            .filter_map(|file| {
                let version = file.version.clone()?;
                Some((key(&file.origin, &file.path), (file.shown.clone(), version)))
            })
            .collect()
    };
    let mut before = versions(before);
    let after = versions(after);
    let mut changed = Vec::new();
    for (key, (shown, version)) in after {
        let earlier = before.remove(&key).map(|(_, version)| version);
        if earlier.as_ref() != Some(&version) {
            changed.push((
                key,
                FileChange {
                    file: shown,
                    before: earlier,
                    after: Some(version),
                },
            ));
        }
    }
    for (key, (shown, version)) in before {
        changed.push((
            key,
            FileChange {
                file: shown,
                before: Some(version),
                after: None,
            },
        ));
    }
    changed.sort_by(|one, other| one.0.cmp(&other.0));
    changed.into_iter().map(|(_, change)| change).collect()
}

/// The key of a file in the order of a snapshot: shipped, then the home, then the kept projects
/// and the repositories by their folder, then the path.
type Key = (u8, PathBuf, String);

/// The key of a file.
fn key(origin: &Origin, path: &FilePath) -> Key {
    let (rank, folder) = match origin {
        Origin::Shipped => (0, PathBuf::new()),
        Origin::Root(Root::Home(folder)) => (1, folder.clone()),
        Origin::Root(root) => (2, root.folder()),
    };
    (rank, folder, path.as_str().to_owned())
}
