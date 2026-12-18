//! The body of each check: the command lines of this binary that it runs, and what it holds of
//! their answers.
//!
//! **Before block B22 is joined** the selftest will stand in for `hive setup` and `hive doctor`,
//! which B22 builds, with what the main branch has: `setup` will copy this binary to the prefix and
//! run `hive setup claude` of block B12 and `hive daemon start` of block B14, `doctor` will not
//! run, and `undo` will take back what that setup did. The bodies of the checks are not built yet:
//! the parts of B25 that follow build them. The join will change the bodies of `setup`, `doctor`
//! and `undo` and nothing else, in a commit of B25's after B22 has landed. [`Stand`] says which a
//! build has, and the report names it.

/// Whether this build runs `setup`, `doctor` and `undo` through the commands of block B22.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stand {
    /// Through the stand-ins of the module doc.
    StandIn,
    /// Through `hive setup` and `hive doctor` of block B22.
    B22,
}

impl Stand {
    /// Its name in the report.
    pub const fn name(self) -> &'static str {
        match self {
            Stand::StandIn => "stand-in",
            Stand::B22 => "b22",
        }
    }
}

/// What this build has.
pub const STAND: Stand = Stand::StandIn;
