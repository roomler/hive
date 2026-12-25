//! The schema and its migrations, which only go forward.
//!
//! A migration is a file of SQL under `crates/hive-store/migrations/`, numbered from 1, built into
//! the binary. The number of the last migration that a file holds is its `PRAGMA user_version`,
//! and its `PRAGMA application_id` says that it is a store of Hive. The opening:
//!
//! - refuses a file of another program, whose application id is another and which holds tables;
//! - refuses a file whose version is later than the last migration of this build, with the
//!   versions in the message: it was written by a newer Hive;
//! - where the file lacks migrations, copies the file beside it first, as it stands when the
//!   opening begins to migrate it: `VACUUM INTO`, written to
//!   `hive.db.before-<version>-<last change>.part`, synced and moved onto
//!   `hive.db.before-<version>-<last change>`, so that a copy under that name is whole. A copy of
//!   that name that is there already is kept where it holds the same last change with the same
//!   check as the file, and is made again over itself otherwise; a copy of an earlier state keeps
//!   its own name and is left as it is; a part that a stop left is made again. It then runs every
//!   missing migration and sets the version in one transaction, so a migration that fails leaves
//!   the file as it was. The database file is never swapped, so nothing waits on another process
//!   that holds it open.

use core::fmt;

/// The application id of a store of Hive: `Hive` in ASCII.
pub const APPLICATION_ID: i32 = 0x4869_7665;

/// What a migration does after its SQL, on the connection of the opening.
pub type Then = fn(&rusqlite::Connection) -> Result<(), crate::contract::StoreError>;

/// One migration: its number, its name, its SQL and what it does after its SQL.
#[derive(Clone, Copy, Debug)]
pub struct Migration {
    /// The version that a file holds once it ran.
    pub version: u32,
    /// The name, as its file names it.
    pub name: &'static str,
    /// The SQL.
    pub sql: &'static str,
    /// What the migration does after its SQL, in the same transaction, that SQL cannot do:
    /// migration 5 deflates the streams of the data of the folded groups, which its SQL copies
    /// as they are.
    pub then: Option<Then>,
}

/// Every migration, in order. A later block adds one at the end and changes none.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "events",
        sql: include_str!("../../migrations/0001-events.sql"),
        then: None,
    },
    Migration {
        version: 2,
        name: "folded",
        sql: include_str!("../../migrations/0002-folded.sql"),
        then: None,
    },
    Migration {
        version: 3,
        name: "rows-indexes",
        sql: include_str!("../../migrations/0003-rows-indexes.sql"),
        then: None,
    },
    Migration {
        version: 4,
        name: "rows-of-group",
        sql: include_str!("../../migrations/0004-rows-of-group.sql"),
        then: None,
    },
    Migration {
        version: 5,
        name: "folded-marks",
        sql: include_str!("../../migrations/0005-folded-marks.sql"),
        then: Some(super::folded::deflate_plain),
    },
    Migration {
        version: 6,
        name: "rows-of-an-id",
        sql: include_str!("../../migrations/0006-rows-of-an-id.sql"),
        then: None,
    },
    Migration {
        version: 7,
        name: "bodies-owed",
        sql: include_str!("../../migrations/0007-bodies-owed.sql"),
        then: None,
    },
    Migration {
        version: 8,
        name: "events-of-kind",
        sql: include_str!("../../migrations/0008-events-of-kind.sql"),
        then: None,
    },
];

/// The version of the last migration of this build.
pub fn known() -> u32 {
    MIGRATIONS.last().map_or(0, |migration| migration.version)
}

/// Why the schema of a file is not taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotTaken {
    /// A newer Hive wrote the file.
    Newer {
        /// The version of the file.
        found: u32,
        /// The last version of this build.
        known: u32,
    },
}

impl fmt::Display for NotTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Newer { found, known } => write!(
                f,
                "the database was written by a newer Hive: its schema is version {found}, and this Hive knows versions up to {known}. Run that Hive or a newer one, or restore a backup that this Hive wrote"
            ),
        }
    }
}

impl std::error::Error for NotTaken {}

/// The migrations that a file of a version lacks, in order, or why the file is not taken.
pub fn missing(found: u32) -> Result<&'static [Migration], NotTaken> {
    missing_of(MIGRATIONS, found)
}

/// [`missing`] over a list of migrations: the opening's, which a test gives a list of its own.
pub(super) fn missing_of(
    migrations: &'static [Migration],
    found: u32,
) -> Result<&'static [Migration], NotTaken> {
    let known = migrations.last().map_or(0, |migration| migration.version);
    if found > known {
        return Err(NotTaken::Newer { found, known });
    }
    let first = migrations
        .iter()
        .position(|migration| migration.version > found)
        .unwrap_or(migrations.len());
    Ok(&migrations[first..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two migrations, as a later build holds them.
    const TWO: &[Migration] = &[
        Migration {
            version: 1,
            name: "events",
            sql: "",
            then: None,
        },
        Migration {
            version: 2,
            name: "later",
            sql: "",
            then: None,
        },
    ];

    #[test]
    fn the_migrations_are_numbered_from_one_without_a_gap() {
        for (at, migration) in MIGRATIONS.iter().enumerate() {
            assert_eq!(migration.version as usize, at + 1, "{}", migration.name);
        }
    }

    #[test]
    fn a_file_runs_only_the_migrations_it_lacks() {
        let versions = |found| -> Vec<u32> {
            missing_of(TWO, found)
                .unwrap()
                .iter()
                .map(|migration| migration.version)
                .collect()
        };
        assert_eq!(versions(0), [1, 2]);
        assert_eq!(versions(1), [2]);
        assert_eq!(versions(2), [] as [u32; 0]);
    }

    #[test]
    fn a_file_of_a_newer_hive_is_refused_with_both_versions() {
        let refused = missing_of(TWO, 3).unwrap_err();
        assert_eq!(refused, NotTaken::Newer { found: 3, known: 2 });
        let message = refused.to_string();
        assert!(
            message.contains("version 3") && message.contains("up to 2"),
            "{message}"
        );
    }
}
