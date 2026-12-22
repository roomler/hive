//! The accounts that a project may use (`docs/concepts/project.md`, Sealed projects, and the limit
//! "the accounts allowed").
//!
//! The list of a project's file tightens what the projects above it allow, so an account is let
//! through where each project of the line lets it through, from the work's own up to the nearest
//! seal: a list that names the account, by its tag or its name, or no list where the project is not
//! sealed. A sealed project inherits nothing from above, so with no list of its own it may use no
//! account, and what stands above the seal is not asked. The handles of the vault are held the same
//! way (`hive_vault::scope`).
//!
//! A file that does not read gives neither a list nor a seal, and says nothing of the projects above
//! it. That is never taken for a file with no list, which lets every account through
//! ([`Line::Unread`]). What the files below it say holds all the same: a list only tightens, so an
//! account that a list or a seal rules out is ruled out whatever stands above. What the files above
//! it say is not known to hold, since the file may seal its project.

use hive_core::account::Account;
use hive_core::id::ProjectId;
use hive_registry::kinds::project::AccountSelector;
use hive_registry::problem::Problem;

/// What the files of the project of a piece of work, and of the projects above it, say.
#[derive(Clone, Copy, Debug)]
pub enum Line<'a> {
    /// The project and those above it, nearest first, each by the definition of its file. Where a
    /// file read once and does so no longer, the registry keeps the last definition that it gave,
    /// and that one holds.
    Read(&'a [Step]),
    /// The file of one of them does not read, and no definition of it is kept. What it lists, what
    /// it seals and its budgets are not known, and so it is not known whether a list above it holds.
    Unread {
        /// The projects of the line below that file, whose files read, nearest first.
        steps: &'a [Step],
        /// The problems of the file, which name it and say what is wrong with it.
        problems: &'a [Problem],
    },
}

impl Line<'_> {
    /// The projects whose lists and seals hold, nearest first.
    pub fn steps(&self) -> &[Step] {
        match self {
            Self::Read(steps) | Self::Unread { steps, .. } => steps,
        }
    }
}

/// One project of the line of a piece of work, by one file of it: a project whose checkouts restrict
/// its accounts each in a file has a step for each ([`super::files::Limited::steps`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The project.
    pub project: ProjectId,
    /// Whether it is sealed.
    pub sealed: bool,
    /// The accounts that its file allows, or `None` where its file has no list. An empty list
    /// allows none.
    ///
    /// The caller has the list from the registry
    /// (`hive_registry::kinds::project::LimitsDefinition::accounts`), which reads a file with no list
    /// and a file with an empty one alike, as an empty `Vec`. It gives `None` for that: a project
    /// with no list is common, and an empty list is not to be read as none in silence, so the
    /// reader of the registry has to refuse one in a project that is not sealed. For a sealed
    /// project the two say the same.
    pub accounts: Option<Vec<AccountSelector>>,
}

/// Whether a list names an account, which it never does for one that no list of the person holds.
pub(super) fn names(allowed: &[AccountSelector], account: Option<&Account>) -> bool {
    account.is_some_and(|account| {
        allowed.iter().any(|selector| match selector {
            AccountSelector::Tag(tag) => account.tags.contains(tag),
            AccountSelector::Name(name) => account.name == *name,
        })
    })
}

/// Whether a project may use an account: `account` as the person's list holds it, or `None` for
/// one that no list holds, which no selector names. `line` is the project and the projects above
/// it, nearest first.
pub fn through(account: Option<&Account>, line: &[Step]) -> bool {
    for step in line {
        let lets = match &step.accounts {
            Some(allowed) => names(allowed, account),
            None => !step.sealed,
        };
        if !lets {
            return false;
        }
        if step.sealed {
            return true;
        }
    }
    true
}
