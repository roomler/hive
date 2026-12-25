//! The importer of transcripts and the receiver of telemetry, in the binary (block B13).
//!
//! The daemon follows the transcripts of each folder on its list ([`folders`]): the folder of the
//! projects of each profile that setup set up, and each folder that `hive import transcripts`
//! added. Its part of the importer ([`importer`]) looks on each tick at every transcript of those
//! folders ([`walk`]), reads what was appended since it last read ([`follow`]), and hands each part
//! of whole lines to the adapter of its harness with the resume of the part before, through the
//! keeper of the store, as a hook is handed. The events of a part and the progress of the import,
//! the event `import.progressed` ([`progress`]), are appended in one batch, so an import that a
//! stop interrupts goes on from the last batch kept and writes no line twice.
//!
//! The walk and the read go through handles ([`handle`]): a folder or a file is opened as itself,
//! and judged, listed and read through that one handle. The importer reads a line only from a
//! transcript that is the user's own and that no other account may write, found through folders
//! into which no other account may add, rename or remove, and it remembers by identity what it saw
//! refused, so that what another account wrote while it could is never read. The page of the
//! session in the docs states this promise in plain words and names its limits: what the guard of
//! the import does not stand against, and what it costs the user.
//!
//! The importer alone says which file a transcript is. After each tick it leaves that for the
//! readers of the daemon that show a transcript, with the read of the file under its own judgement
//! ([`find`]).
//!
//! The follower never blocks the harness and never writes to its files. It opens a file for
//! reading alone, with every sharing flag that lets another process write, rename and remove it,
//! reads what it needs and closes the file at once, so it holds no handle between two looks. It
//! takes no lock. It looks at the files on the tick of the daemon's sources and on no change notice
//! of the system, which can come late or not at all. A line that is not whole yet is left for the
//! next look.
//!
//! `hive import transcripts <dir>` adds a folder to the list and shows the progress of its import
//! from the log; `hive import check <dir>` reads a corpus without the daemon and prints, for each
//! shape of line, how many lines the importer read, passed over or did not know ([`command`]).
//!
//! The archives of the tools that Hive replaces are read by [`archive`], which gives what they hold
//! and appends nothing yet.
//!
//! Before the watch of processes takes a session of Claude Code as lost, the daemon asks the list
//! of background sessions of the harness whether its supervisor holds it ([`background`]).
//!
//! The receiver of telemetry ([`telemetry`]) is the part of the daemon that takes the bodies of the
//! exporter of logs of Claude Code, and `hive telemetry headers` ([`headers`]) is the helper that
//! the harness runs for the header of the token.

#[cfg(test)]
mod against;
pub mod archive;
pub mod background;
pub mod command;
pub mod find;
pub mod folders;
pub mod follow;
pub mod handle;
pub mod headers;
pub mod importer;
mod memory;
#[cfg(test)]
mod play;
pub mod progress;
#[cfg(test)]
mod reference;
pub mod telemetry;
pub mod walk;
