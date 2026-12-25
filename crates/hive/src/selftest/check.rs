//! The checks of the selftest, in their one order, and what each needs before it.
//!
//! | Check | Does | Needs | Bound |
//! |---|---|---|---|
//! | `setup` | `hive setup` into the prefix, without the path of the user and without the start at logon, which starts the daemon of the prefix's home once | nothing | 60 s |
//! | `doctor` | `hive doctor --json`: every check of the doctor but the one that starts the harness of the person is asked, and none fails | `setup` | 60 s |
//! | `session` | one session played through the hooks and the status line that setup wrote, then the tree of its run read through the API | `setup` | 60 s |
//! | `hooks` | a hundred calls of one hook in each of its two forms, each timed in turn with an empty process of the system, against the budgets of block B12: of the form `command` Hive's share, the round trip less the empty process at the 99th percentile, and of the form `http` the round trip. The start of this program is timed beside them, so that a share over the budget names it where it is the cause | `setup` | 120 s |
//! | `load` | a thousand calls of hooks a second for ten seconds, over kept connections to the daemon of the prefix, each timed, against the budget of the daemon under load (the load test of block B14) | `setup` | 60 s |
//! | `restart` | `hive daemon stop`, ten calls of the hook with no daemon, `hive daemon start`, and the ten in the tree | `setup` | 60 s |
//! | `logon` | `hive daemon install` of the prefix's home, the daemon answering through the entry, and `hive daemon uninstall` | `setup` | 60 s |
//! | `undo` | `hive setup --undo --remove-home`, which stops the daemon, and the files of the prefix as they were before setup, the configuration folder among them | `setup` | 60 s |
//!
//! `undo` runs wherever `setup` ran, asked or not: a selftest never leaves a setup behind. The
//! removal of the prefix is no check: it runs always, last.
//!
//! `logon` and `load` run only where they are named. `logon` writes outside the prefix; `load`
//! asks the whole machine for ten seconds, and the nightly lane of budgets (block B23) asks for it
//! on the nodes, where it holds the budget as a bound. No cell asks for `load`.

use std::time::Duration;

/// One check.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Check {
    /// See the module doc.
    Setup,
    /// See the module doc.
    Doctor,
    /// See the module doc.
    Session,
    /// See the module doc.
    Hooks,
    /// See the module doc.
    Load,
    /// See the module doc.
    Restart,
    /// See the module doc.
    Logon,
    /// See the module doc.
    Undo,
}

impl Check {
    /// Every check, in the one order.
    pub const ALL: [Check; 8] = [
        Check::Setup,
        Check::Doctor,
        Check::Session,
        Check::Hooks,
        Check::Load,
        Check::Restart,
        Check::Logon,
        Check::Undo,
    ];

    /// Its name, as `--checks` and the report write it.
    pub const fn name(self) -> &'static str {
        match self {
            Check::Setup => "setup",
            Check::Doctor => "doctor",
            Check::Session => "session",
            Check::Hooks => "hooks",
            Check::Load => "load",
            Check::Restart => "restart",
            Check::Logon => "logon",
            Check::Undo => "undo",
        }
    }

    /// The check of a name.
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|check| check.name() == name)
    }

    /// The check that has to pass before this one runs.
    pub const fn needs(self) -> Option<Check> {
        match self {
            Check::Setup => None,
            _ => Some(Check::Setup),
        }
    }

    /// The most that it may take.
    pub const fn bound(self) -> Duration {
        match self {
            Check::Hooks => Duration::from_secs(120),
            _ => Duration::from_secs(60),
        }
    }
}

/// A set of checks, run in the order of [`Check::ALL`] whatever the order in which they were named:
/// a bit for each, which a `u8` holds for the eight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Checks(u8);

impl Checks {
    /// The checks that run where none are named: every check but `logon`, which is the one that
    /// writes outside the prefix, and `load`, which asks the whole machine.
    pub const DEFAULT: Checks = Checks(
        Self::bit(Check::Setup)
            | Self::bit(Check::Doctor)
            | Self::bit(Check::Session)
            | Self::bit(Check::Hooks)
            | Self::bit(Check::Restart)
            | Self::bit(Check::Undo),
    );

    /// The set of these checks, with `setup` and `undo` added where any check is named: every other
    /// check needs `setup`, and `undo` runs wherever `setup` ran.
    pub fn of(checks: &[Check]) -> Self {
        if checks.is_empty() {
            return Checks(0);
        }
        let named = checks
            .iter()
            .fold(0, |bits, check| bits | Self::bit(*check));
        Checks(named | Self::bit(Check::Setup) | Self::bit(Check::Undo))
    }

    /// The bit of a check in the set.
    const fn bit(check: Check) -> u8 {
        1 << (check as u8)
    }

    /// Whether it holds no check.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The names of its checks, in the one order, as the marker of a prefix keeps them.
    pub fn names(self) -> Vec<String> {
        self.in_order()
            .map(|check| check.name().to_owned())
            .collect()
    }

    /// Whether it holds a check.
    pub fn holds(self, check: Check) -> bool {
        self.0 & (1 << (check as u8)) != 0
    }

    /// Its checks, in the one order.
    pub fn in_order(self) -> impl Iterator<Item = Check> {
        Check::ALL
            .into_iter()
            .filter(move |check| self.holds(*check))
    }

    /// Reads `--checks`: names joined by `,`, each once, in any order. An empty name, a name that
    /// is no check and a name given twice are refused, with why.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut named = Vec::new();
        for name in text.split(',') {
            let Some(check) = Check::of_name(name) else {
                let known: Vec<&str> = Check::ALL.iter().map(|check| check.name()).collect();
                return Err(format!(
                    "{name:?} is no check: the checks are {}",
                    known.join(", ")
                ));
            };
            if named.contains(&check) {
                return Err(format!("the check {name} is named twice"));
            }
            named.push(check);
        }
        Ok(Self::of(&named))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checks_read_and_setup_and_undo_come_with_any_other() {
        let names =
            |checks: Checks| -> Vec<&'static str> { checks.in_order().map(Check::name).collect() };
        assert_eq!(
            names(Checks::read("hooks").expect("one name reads")),
            ["setup", "hooks", "undo"],
            "a check named alone brings setup before it and undo after it"
        );
        assert_eq!(
            names(Checks::read("logon,session").expect("two names read")),
            ["setup", "session", "logon", "undo"],
            "the checks run in their one order whatever the order of their names"
        );
        assert_eq!(
            names(Checks::read("undo").expect("undo reads")),
            ["setup", "undo"],
            "undo needs a setup to take back"
        );
        assert_eq!(
            names(Checks::read("setup").expect("setup reads")),
            ["setup", "undo"],
            "a setup is always taken back"
        );
        assert_eq!(
            Checks::read("setup,doctor,session,hooks,restart,undo")
                .expect("all but logon and load read"),
            Checks::DEFAULT,
            "the default is every check but logon and load"
        );
        assert!(
            !Checks::DEFAULT.holds(Check::Logon),
            "logon writes outside the prefix, so it runs only where it is named"
        );
        assert!(
            !Checks::DEFAULT.holds(Check::Load),
            "load asks the whole machine, so it runs only where it is named"
        );
        assert_eq!(
            names(Checks::read("load,hooks").expect("load reads")),
            ["setup", "hooks", "load", "undo"],
            "load runs after the hooks, on the daemon that setup started"
        );
        assert_eq!(
            Checks::of(&Check::ALL).names().len(),
            8,
            "the set holds every check at once"
        );
        assert_eq!(
            names(Checks::read("logon").expect("logon reads")),
            ["setup", "logon", "undo"]
        );
        for wrong in [
            "",
            "hooks,",
            "hooks,hooks",
            "Hooks",
            "nothing",
            "setup,,undo",
        ] {
            assert!(
                Checks::read(wrong).is_err(),
                "{wrong:?} is refused: an empty name, a name twice or no check"
            );
        }
        assert!(Checks::of(&[]).is_empty(), "no check named is no check");
        for check in Check::ALL {
            let set = Checks::of(&[check]);
            assert!(set.holds(check) && set.holds(Check::Setup) && set.holds(Check::Undo));
            assert_eq!(Check::of_name(check.name()), Some(check));
            assert_eq!(
                check.needs(),
                (check != Check::Setup).then_some(Check::Setup),
                "every check but setup needs setup"
            );
        }
        assert_eq!(
            Checks::read("restart,setup")
                .expect("two names read")
                .names(),
            ["setup", "restart", "undo"],
            "the names that the marker keeps are in the one order"
        );
    }

    #[test]
    fn the_cells_of_the_test_kit_name_the_checks_of_the_selftest() {
        use hive_testkit::nodes::cells::{By, CELLS, DAILY_ONE};
        let names: Vec<&str> = Check::ALL
            .iter()
            .filter(|check| **check != Check::Load)
            .map(|check| check.name())
            .collect();
        assert_eq!(
            DAILY_ONE,
            names.as_slice(),
            "the cell of a node in daily use runs every check of the selftest but load, in its order"
        );
        assert!(
            CELLS
                .iter()
                .all(|cell| !matches!(cell.by, By::Selftest(checks) if checks.contains(&"load"))),
            "no cell asks for load, which the nightly lane of budgets asks for"
        );
        let mut read_any = false;
        for cell in CELLS {
            if let By::Selftest(checks) = cell.by {
                let read = Checks::read(&checks.join(",")).unwrap_or_else(|why| {
                    panic!(
                        "the checks of the cell {:?} are words of --checks: {why}",
                        cell.kind
                    )
                });
                assert_eq!(
                    read.names(),
                    *checks,
                    "the cell {:?} names setup and undo and keeps the one order",
                    cell.kind
                );
                read_any = true;
            }
        }
        assert!(read_any, "at least one cell is checked by the selftest");
    }
}
