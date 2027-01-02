//! The budgets that the person's accounts file sets: `budget_per_day_usd` of an account is the most that a day on
//! it may cost.
//!
//! Each is a budget of the account on a day, weighed beside those that a command set there and beside those of the
//! runs and the projects. None takes the place of another, so the tightest holds. Like every budget it holds the
//! work that the router places: a launch, and a worker of a session that Hive launched, where the account of that
//! session is known.
//!
//! A file that no longer loads keeps what it said last, as every definition file does. One that never loaded sets
//! nothing, and lists no account either ([`never_read`]).

use std::path::Path;

use hive_core::cost::Money;
use hive_core::id::AccountId;
use hive_registry::file::Root;
use hive_registry::kinds::accounts::{self, ACCOUNTS_FILE, AccountsKind};
use hive_registry::registry::{Origin, Snapshot};
use hive_router::budget::{Budget, Place};

/// The budgets of a day that the accounts file of the home sets, in the order of the file.
pub fn of_accounts(snapshot: &Snapshot) -> impl Iterator<Item = Budget> + '_ {
    let listed = accounts::of(snapshot).into_iter();
    listed.flat_map(|file| &file.listed).filter_map(|one| {
        Some(Budget {
            place: Place::Account(one.account.id),
            cap: one.budget_per_day?,
        })
    })
}

/// The budget of a day that the accounts file sets for `account`, and the file as the registry shows it.
pub fn of_account(snapshot: &Snapshot, account: AccountId) -> Option<(Money, &str)> {
    let place = Place::Account(account);
    let cap = of_accounts(snapshot).find(|one| one.place == place)?.cap;
    let files = snapshot.all::<AccountsKind>().into_iter();
    let mut of_the_home = files.filter(|one| matches!(one.origin, Origin::Root(Root::Home(_))));
    let file = of_the_home.find_map(|one| snapshot.shown(&one.origin, &one.path))?;
    Some((cap, file))
}

/// The accounts file of the home, as the registry shows it, where it stands and never loaded: nobody knows then
/// which budgets it sets.
pub fn never_read(snapshot: &Snapshot) -> Option<&str> {
    if accounts::of(snapshot).is_some() {
        return None;
    }
    let homes = snapshot.roots().iter().filter_map(|root| match root {
        Root::Home(home) => Some(home.join(ACCOUNTS_FILE)),
        Root::Kept { .. } | Root::Repository(_) => None,
    });
    let files: Vec<_> = homes.collect();
    let mut problems = snapshot.problems().iter();
    let of_it = problems.find(|one| files.iter().any(|file| file == Path::new(&one.file)));
    of_it.map(|one| one.file.as_str())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use hive_registry::file::Memory;
    use hive_registry::kinds::every;
    use hive_registry::registry::load;

    use super::*;

    const API: &str = "019af463-8f9b-7003-8203-040506070811";
    const OTHER: &str = "019af463-8f9b-7003-8203-040506070812";
    const BARE: &str = "019af463-8f9b-7003-8203-040506070813";

    fn account(id: &str, name: &str, more: &str) -> String {
        format!(
            "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"api\"\n{more}\n"
        )
    }

    /// The home of a test with this accounts file, and a repository with that one.
    fn snapshot(of_the_home: Option<&str>, of_the_repository: Option<&str>) -> Snapshot {
        let memory = Memory::new();
        let (home, work) = (PathBuf::from("home"), PathBuf::from("orchard"));
        if let Some(text) = of_the_home {
            memory.write(&home.join(ACCOUNTS_FILE), text.as_bytes());
        }
        if let Some(text) = of_the_repository {
            let file = work.join(".hive").join(ACCOUNTS_FILE);
            memory.write(&file, text.as_bytes());
        }
        let roots = [Root::Home(home), Root::Repository(work)];
        load(&every(), &roots, &memory)
    }

    #[test]
    fn a_budget_of_a_day_stands_for_each_account_that_has_one() {
        let text = [
            account(API, "api", "budget_per_day_usd = 0.3\n"),
            account(BARE, "bare", ""),
            account(OTHER, "other", "budget_per_day_usd = 7\n"),
        ]
        .concat();
        let snapshot = snapshot(Some(&text), None);
        let of = |id: &str| id.parse::<AccountId>().expect("an id");
        let caps = [(API, 300_000), (OTHER, 7_000_000)];
        let caps = caps.map(|(id, cap)| (of(id), Money::from_micros(cap).expect("an amount")));
        let each = caps.map(|(one, cap)| Budget {
            place: Place::Account(one),
            cap,
        });
        let budgets: Vec<Budget> = of_accounts(&snapshot).collect();
        assert_eq!(budgets, each, "in the order of the file");
        for (one, cap) in caps {
            let (found, file) = of_account(&snapshot, one).expect("its budget");
            assert_eq!(found, cap);
            assert_eq!(Path::new(file), Path::new("home").join(ACCOUNTS_FILE));
        }
        assert_eq!(of_account(&snapshot, of(BARE)), None);
        assert_eq!(never_read(&snapshot), None);
    }

    /// The list of accounts is the person's own, so a repository sets no budget of one and takes none away.
    #[test]
    fn a_repository_sets_no_budget_of_an_account() {
        let text = account(API, "api", "budget_per_day_usd = 1000\n");
        let snapshot = snapshot(None, Some(&text));
        assert_eq!(of_accounts(&snapshot).count(), 0);
        assert_eq!(never_read(&snapshot), None, "the home has no such file");
    }

    #[test]
    fn a_file_that_never_loaded_is_named() {
        for text in ["[[account]]\nid = \n", "[[account]]\nname = \"api\"\n"] {
            let snapshot = snapshot(Some(text), None);
            assert_eq!(of_accounts(&snapshot).count(), 0, "{text}");
            let file = never_read(&snapshot).expect("the file");
            assert_eq!(Path::new(file), Path::new("home").join(ACCOUNTS_FILE));
        }
    }
}
