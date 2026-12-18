//! The cells: the kinds of node against the checks of each phase. Each acceptance block names the
//! cells it needs, and a block with a line for a real node names its own.
//!
//! [`CELLS`] is the table of the page `docs/testing.md`, section "The cells", row by row: the test
//! `the_cells_of_the_page_are_the_cells_of_the_code` reads the page and holds that each of its
//! cells says what [`Cell::says`] says, and that the page has no cell that the code has not.
//!
//! A cell that the selftest checks names its checks, which a test of the selftest holds to the words
//! of its `--checks` and to their one order; one that a later block checks names that
//! block, and runs nothing until then. A cell is green for a system where a node of its kind and of
//! that system passed every check of the cell. The table of results of the runner, which a later
//! part of this block will build, will say for each cell each system on which it is green, failed or
//! untested.
//!
//! **The kinds** are read from the tags of a node ([`Kind::of`]); a node may be of several kinds,
//! as a locked-down laptop behind a VPN.
//!
//! **The blocks.** [`BLOCKS`] names the cells of each block of a phase in which the selftest
//! checks a cell: phase 1 today. The test `every_block_with_a_node_line_names_its_cells` reads the
//! generated table of the page that lists the lines of each block ticked on a real node, and holds
//! that each such block of those phases names its cells here, and that every block named here has
//! such a line. A later block that brings the first check of its phase names the blocks of that
//! phase in the same change.

use super::landscape::{Network, Tags};

/// A kind of node, as the rows of the page's table name them.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// A laptop or a desktop of a system, not managed: `session:desktop`, `managed:no`, `use:daily`.
    Unmanaged,
    /// A locked-down corporate laptop: `managed:yes`, `session:desktop`.
    LockedDown,
    /// A node behind a VPN that carries all traffic: `network:vpn`.
    BehindVpn,
    /// A node nobody is logged into: `session:none`.
    NobodyLoggedIn,
    /// A throwaway virtual machine: `use:throwaway`.
    Throwaway,
}

impl Kind {
    /// Every kind, in the order of the rows of the page.
    pub const ALL: [Kind; 5] = [
        Kind::Unmanaged,
        Kind::LockedDown,
        Kind::BehindVpn,
        Kind::NobodyLoggedIn,
        Kind::Throwaway,
    ];

    /// The kinds of a node, in the order of [`Kind::ALL`].
    pub fn of(tags: &Tags) -> Vec<Kind> {
        Kind::ALL
            .into_iter()
            .filter(|kind| match kind {
                Kind::Unmanaged => tags.desktop && !tags.managed && !tags.throwaway,
                Kind::LockedDown => tags.desktop && tags.managed,
                Kind::BehindVpn => tags.network == Network::Vpn,
                Kind::NobodyLoggedIn => !tags.desktop,
                Kind::Throwaway => tags.throwaway,
            })
            .collect()
    }

    /// The words in bold that start its row on the page.
    pub const fn row(self) -> &'static str {
        match self {
            Kind::Unmanaged => "a laptop or desktop of each system",
            Kind::LockedDown => "a locked-down corporate laptop",
            Kind::BehindVpn => "a node behind a VPN that carries all traffic",
            Kind::NobodyLoggedIn => "a node nobody is logged into",
            Kind::Throwaway => "a throwaway virtual machine",
        }
    }
}

/// Who checks a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// The selftest, with these checks.
    Selftest(&'static [&'static str]),
    /// A later block, which adds its checks to the selftest or to the runner.
    Later(&'static str),
}

/// One cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    /// The kind of node.
    pub kind: Kind,
    /// The phase, 1 to 5.
    pub phase: u8,
    /// What the page says of it, word for word.
    pub says: &'static str,
    /// Who checks it.
    pub by: By,
}

/// The checks of a phase-1 cell of a node in daily use that is not managed: every check of the
/// selftest but `load`, which the nightly lane of budgets asks for and no cell, in its order, the
/// start at logon among them.
pub const DAILY_ONE: &[&str] = &[
    "setup", "doctor", "session", "hooks", "restart", "logon", "undo",
];

/// The checks of a locked-down node in phase 1: observe mode and the hooks, nothing at logon.
pub const LOCKED_ONE: &[&str] = &["setup", "session", "hooks", "undo"];

/// The checks of a node nobody is logged into in phase 1.
pub const NOBODY_ONE: &[&str] = &["setup", "doctor", "undo"];

/// Every cell of the page, row by row and phase by phase.
pub const CELLS: &[Cell] = &[
    Cell {
        kind: Kind::Unmanaged,
        phase: 1,
        says: "install for one user, `hive doctor`, a scenario observed, hook timings, undo",
        by: By::Selftest(DAILY_ONE),
    },
    Cell {
        kind: Kind::Unmanaged,
        phase: 2,
        says: "a session launched, steered and stopped",
        by: By::Later("B32"),
    },
    Cell {
        kind: Kind::Unmanaged,
        phase: 3,
        says: "a swarm of scenario sessions. A schedule set for the night fires after the lid is opened",
        by: By::Later("B52"),
    },
    Cell {
        kind: Kind::Unmanaged,
        phase: 4,
        says: "joins the home over its own network path, runs a launched session and forwards it",
        by: By::Later("B53"),
    },
    Cell {
        kind: Kind::Unmanaged,
        phase: 5,
        says: "a search and a brokered connection from the node",
        by: By::Later("B68"),
    },
    Cell {
        kind: Kind::LockedDown,
        phase: 1,
        says: "observe mode. A hook stays under the budget of its form over a hundred calls",
        by: By::Selftest(LOCKED_ONE),
    },
    Cell {
        kind: Kind::LockedDown,
        phase: 2,
        says: "a rotation",
        by: By::Later("B40"),
    },
    Cell {
        kind: Kind::LockedDown,
        phase: 4,
        says: "the installer for one user installs without admin rights. The node agent dials out through the proxy",
        by: By::Later("B60"),
    },
    Cell {
        kind: Kind::BehindVpn,
        phase: 4,
        says: "the node agent stays connected to the home. A route to a target behind the VPN is checked and used",
        by: By::Later("B55"),
    },
    Cell {
        kind: Kind::NobodyLoggedIn,
        phase: 1,
        says: "`hive doctor` on a server with no desktop",
        by: By::Selftest(NOBODY_ONE),
    },
    Cell {
        kind: Kind::NobodyLoggedIn,
        phase: 4,
        says: "the service mode of its system runs a launched session after a restart",
        by: By::Later("B60"),
    },
    Cell {
        kind: Kind::Throwaway,
        phase: 1,
        says: "install, upgrade and undo leave nothing behind",
        by: By::Later("B22"),
    },
    Cell {
        kind: Kind::Throwaway,
        phase: 3,
        says: "a schedule catches up after sleep and wake",
        by: By::Later("B47"),
    },
    Cell {
        kind: Kind::Throwaway,
        phase: 4,
        says: "an update of home and node in the middle of a run ends no session",
        by: By::Later("B62"),
    },
];

/// The cells that a block names: an acceptance block those of its phase, and a block with a line
/// for a real node the cells of that line.
pub const BLOCKS: &[(&str, &[(Kind, u8)])] = &[
    ("B12", &[(Kind::LockedDown, 1)]),
    ("B22", &[(Kind::Unmanaged, 1), (Kind::NobodyLoggedIn, 1)]),
    ("B25", &[(Kind::Unmanaged, 1), (Kind::LockedDown, 1)]),
    ("B26", &[(Kind::Unmanaged, 1), (Kind::LockedDown, 1)]),
];

/// The cells of a phase.
pub fn of_phase(phase: u8) -> impl Iterator<Item = &'static Cell> {
    CELLS.iter().filter(move |cell| cell.phase == phase)
}

/// The cell of a kind in a phase, where the page has one.
pub fn cell(kind: Kind, phase: u8) -> Option<&'static Cell> {
    CELLS
        .iter()
        .find(|cell| cell.kind == kind && cell.phase == phase)
}

/// The cells that a block names, or `None` where it names none. A block is named as `B25`, and in
/// any case.
pub fn of_block(block: &str) -> Option<Vec<&'static Cell>> {
    let (_, named) = BLOCKS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(block))?;
    Some(
        named
            .iter()
            .filter_map(|(kind, phase)| cell(*kind, *phase))
            .collect(),
    )
}

/// The checks that a node runs for a set of cells: every check of every cell of its kinds, each
/// once, in the selftest's order. A cell that a later block checks adds none.
pub fn checks_for(kinds: &[Kind], cells: &[&Cell]) -> Vec<&'static str> {
    let asked: Vec<&'static str> = cells
        .iter()
        .filter(|cell| kinds.contains(&cell.kind))
        .filter_map(|cell| match cell.by {
            By::Selftest(checks) => Some(checks),
            By::Later(_) => None,
        })
        .flatten()
        .copied()
        .collect();
    DAILY_ONE
        .iter()
        .copied()
        .filter(|check| asked.contains(check))
        .collect()
}
