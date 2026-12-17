//! The shells of the nodes.
//!
//! A command reaches a node as one line, which the carrier gives to the node's shell: PowerShell on
//! Windows, `sh` on macOS, Linux and WSL.

/// A shell of a node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shell {
    /// `sh`.
    Sh,
    /// Windows PowerShell 5.1, or PowerShell 7.
    PowerShell,
}

impl Shell {
    /// Its name for the carrier's `--shell`.
    pub const fn name(self) -> &'static str {
        match self {
            Shell::Sh => "sh",
            Shell::PowerShell => "powershell",
        }
    }
}
