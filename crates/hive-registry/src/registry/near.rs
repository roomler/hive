//! What a file of one root is held against near it: the files of its own root, those of the home and those
//! that ship with Hive, and nothing of another root.
//!
//! The checks of a kind across files run over every root at once ([`crate::kind::Kind::check`]), at each
//! change and at each checkout that is added, so that what they take grows with all that the registry holds.
//! A check that asks for nothing beyond a root, its home and what ships has a form of its own
//! ([`crate::kind::Kind::check_near`]). It is given a [`Near`], which shows it nothing else, and what it said
//! of a root stands in the next snapshot as it is while the files of the root, of the home and those that
//! ship are the same. So a checkout that holds much takes the time of its checks once, and the hook of a
//! session that starts in another checkout later does not wait for them.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Origin, Snapshot};
use crate::file::{FilePath, Root};
use crate::kind::{Kind, Kinds, Loaded};
use crate::problem::{Code, Problem, Severity, bounded};

/// What the checks near each root said of its files, by the root, no more of one file than are said
/// ([`bounded`]).
pub(super) type Said = BTreeMap<Origin, Arc<Vec<Problem>>>;

/// The files that a check near one root sees.
#[derive(Clone, Copy, Debug)]
pub struct Near<'a> {
    snapshot: &'a Snapshot,
    origin: &'a Origin,
    /// Those whose files it sees beside its own ([`further`]).
    further: &'a [Origin],
}

impl<'a> Near<'a> {
    /// Where the files of the root come from.
    pub fn origin(&self) -> &'a Origin {
        self.origin
    }

    /// The definitions of a kind in the files of the root, in the order of their paths.
    pub fn own<K: Kind>(&self) -> impl Iterator<Item = &'a Loaded<K::Definition>> {
        of::<K>(self.snapshot, self.origin)
    }

    /// The definitions of a kind that a file of the root may mean, the nearest first: those of the root
    /// itself, then those of the home, then those that ship with Hive.
    pub fn outward<K: Kind>(&self) -> impl Iterator<Item = &'a Loaded<K::Definition>> {
        let own = self.origin;
        let further = self.further.iter().filter(move |origin| *origin != own);
        let snapshot = self.snapshot;
        self.own::<K>()
            .chain(further.flat_map(move |origin| of::<K>(snapshot, origin)))
    }

    /// An error at the place of a path of the values of a file of the root, as [`Snapshot::problem`] makes
    /// one.
    pub fn problem(
        &self,
        path: &FilePath,
        at: &str,
        code: Code,
        message: impl Into<String>,
    ) -> Problem {
        self.snapshot.problem(self.origin, path, at, code, message)
    }

    /// A warning at the place of a path of the values of a file of the root, as [`Near::problem`] says it.
    pub fn warning(
        &self,
        path: &FilePath,
        at: &str,
        code: Code,
        message: impl Into<String>,
    ) -> Problem {
        Problem {
            severity: Severity::Warning,
            ..self.problem(path, at, code, message)
        }
    }
}

/// The definitions of a kind in the files of an origin.
fn of<'a, K: Kind>(
    snapshot: &'a Snapshot,
    origin: &'a Origin,
) -> impl Iterator<Item = &'a Loaded<K::Definition>> {
    let files = snapshot.of_origin(origin);
    let files = files.filter(|file| file.kind == K::NAME);
    files.filter_map(|file| file.loaded_as::<K>())
}

/// The origins whose files every root sees beside its own, the nearest first: the home, and what ships.
fn further(snapshot: &Snapshot) -> Vec<Origin> {
    let mut homes = snapshot.roots.iter();
    let home = homes.find(|root| matches!(root, Root::Home(_)));
    let home = home.map(|home| Origin::Root(home.clone()));
    home.into_iter().chain([Origin::Shipped]).collect()
}

/// Whether two snapshots hold the same files of an origin, each shared between them.
fn is_shared(one: &Snapshot, other: &Snapshot, origin: &Origin) -> bool {
    let (one, other) = (one.at_rank(origin), other.at_rank(origin));
    one.len() == other.len()
        && (one.iter())
            .zip(other)
            .all(|(one, other)| Arc::ptr_eq(one, other))
}

/// What the checks near each root of a snapshot say, with what they said in the snapshot `before` taken over
/// for each root of which they would see the same files.
pub(super) fn said(kinds: &Kinds, snapshot: &Snapshot, before: Option<&Snapshot>) -> Said {
    let further = &further(snapshot)[..];
    let before = before.filter(|before| {
        let mut origins = further.iter();
        self::further(before) == further
            && origins.all(|origin| is_shared(snapshot, before, origin))
    });
    let of_root = |origin: &Origin| {
        let known = before.and_then(|before| {
            let said = before.near.get(origin)?;
            is_shared(snapshot, before, origin).then(|| Arc::clone(said))
        });
        known.unwrap_or_else(|| {
            let mut problems = Vec::new();
            let near = Near {
                snapshot,
                origin,
                further,
            };
            for kind in kinds.built() {
                kind.check_near(&near, &mut problems);
            }
            Arc::new(bounded(problems))
        })
    };
    let roots = snapshot.roots.iter().cloned().map(Origin::Root);
    let origins = [Origin::Shipped].into_iter().chain(roots);
    origins
        .map(|origin| {
            let said = of_root(&origin);
            (origin, said)
        })
        .collect()
}
