//! What a rotation reads of the transcript of a session, in one walk from its first line to its last.
//!
//! The walk feeds the pack ([`Gather`]), which holds little however long the transcript is. It says as well
//! what the agent answered to Hive's question for its handoff.
//!
//! A line that is longer than the reader holds, or that the harness's reader does not know, is passed
//! over, and the pack says how many were. A transcript that cannot be read gives why, and whoever asked
//! decides what comes of it. No text of it is printed.

use hive_adapter::conversation::Line;
use hive_api::contract::transcripts::UnreadWhy;
use hive_core::event::session::CarryHow;
use hive_orch::pack::gather::{Gather, Givers};
use hive_orch::pack::tools::Tools;

use crate::transcript::Bounds;
use crate::transcript::file::Look;
use crate::transcript::lines::{Fore, first, last_end};

/// Walks the transcript `look`, whose lines `read` reads. `carried` is what the session was launched with, and
/// `givers` say who gave the prompts that Hive sent: a line that names nobody is a prompt where they know its text.
///
/// # Errors
///
/// Why the transcript cannot be read.
pub fn hear(
    look: &Look<'_>,
    read: &dyn Fn(&[u8]) -> Option<Line>,
    tools: Option<&'static Tools>,
    carried: Option<CarryHow>,
    givers: &Givers<'_>,
    bounds: &Bounds,
) -> Result<Gather, UnreadWhy> {
    let file = look.file.as_ref();
    let length = file.length()?;
    let from = first(file, look.from, length, bounds)?;
    let end = last_end(file, from, length, bounds)?.unwrap_or(from);
    let mut lines = Fore::new(file, from, end, *bounds);
    let mut gathered = Gather::new(tools, carried);
    while let Some(line) = lines.line()? {
        match line.bytes {
            Some(bytes) => gathered.line(read(&bytes).ok_or(UnreadWhy::NoReader)?, givers),
            None => gathered.passed_over(),
        }
    }
    Ok(gathered)
}

#[cfg(test)]
mod tests;
