//! The daemon: one process for a home, which takes what the harnesses say, keeps the log, serves
//! the API and the web UI on the loopback address, and starts at logon.
//!
//! - [`home`]: the home directory, and the file that says where the API is.
//! - [`sources`]: the system's clock and the system's randomness, the one place that reads them,
//!   and what the system says of a process.
//! - [`lock`]: one daemon for a home, held by a lock of the system on a file of the home.
//! - [`kept`]: the port of the last start, which the next start binds again.
//! - [`ids`]: the node, the person and the project for unfiled work that the home keeps across
//!   its starts.
//! - [`logs`]: the log files of the home, which rotate.
//! - [`hub`]: the daemon without a socket: one request in, one answer out.
//! - [`defined`]: what the definition files of the person define (block B11), loaded at the start
//!   and scanned on the clock of the daemon.
//! - [`paths`]: the paths of the daemon's own beside the routes of the API: the hooks, telemetry,
//!   the stop, the key of the hooks and the pages of the web UI.
//! - [`picture`]: what was read last of each folder that the daemon goes by, so that nobody who has other work waits
//!   for a disk that hangs.
//! - [`holder`]: which processes hold a connection to the daemon, and whether they are a
//!   session's: a request from a session's process, or from a child of one, is never the
//!   person's.
//! - [`hook_key`]: the key that admits the path of a hook alone, for the hooks of the type `http`,
//!   kept across starts.
//! - [`keep`]: the one writer of the store, which takes jobs from a queue of a bound.
//! - [`starting`]: what a daemon says of itself while it starts, for the commands that wait for it.
//! - [`stamp`]: the stamp of a hook, from which the ids of what it makes are drawn, and which
//!   names its input.
//! - [`taken`]: the inputs of hooks that the daemon took, by their stamps, so that each is taken
//!   once.
//! - [`twins`]: the inputs of hooks that the daemon took of late, by the ids of the harness, so that
//!   what two hooks of one firing hand over is kept once.
//! - [`ends`]: the inputs of the hooks that ended a turn, kept while their sessions stand, so that
//!   an end is taken again after a hook of its turn that reaches the daemon after it.
//! - [`open`]: the calls and the requests that stand open in each session, which an adapter
//!   closes where its harness ends a turn.
//! - [`watch`]: the process of the harness of each session, watched so that a session whose
//!   harness is gone without an end ends `lost`, and kept in the home over a restart.
//! - [`quiet`]: the looks of the importer of transcripts, so that a session that no hook watches
//!   and whose transcript stays quiet for an hour ends `lost`.
//! - [`unseen`]: the sessions that nothing sees, which end `lost` a day after their last event and
//!   the last take of it, and after a start an hour after it at the earliest.
//! - [`spool`]: the hooks that the shim kept while no daemon answered, taken at the start and on a
//!   tick while the daemon serves.
//! - [`readings`]: the files of the last readings of the status line, which the start sweeps.
//! - [`telemetry`]: the receiver of what a harness sends by OpenTelemetry.
//! - [`live`]: the live stream on a connection.
//! - [`router`]: the list of the router, made from the ledger of shadow mode and the projection of
//!   cost.
//! - [`placing`]: what the daemon knows for the router's enforcement: the budgets set and reached, what
//!   each place has spent and holds, and the definition files of a piece of work.
//! - [`findings`]: the list of the findings, made from the findings that the analyser recorded,
//!   the tree and the ratings of the home.
//! - [`ui`]: the web UI from inside the binary, and the dev server in the mode of development.
//! - [`assets`]: which files of the built web UI the build embeds, and their types.
//! - [`listen`]: the socket, the start and the clean stop.
//! - `memory`: the memory that the daemon let go, given back to the system.
//! - `session`: on Windows, the window by which the daemon learns of the end of the session of its
//!   user, and stops cleanly before it lets the session end.
//! - [`diagnostics`]: the writer of what the daemon says on its standard error while it serves,
//!   which no request waits on.
//! - [`command`]: `hive daemon` and its commands: start, stop, restart, status, install and
//!   uninstall.
//! - [`background`]: the start of a daemon that outlives the command that started it.
//! - `again`: on Windows, the process of the entry of [`install`], which starts the daemon again after a
//!   failure.
//! - [`install`]: the start at logon on the three systems.
//! - [`parts`]: the one list of the parts that run in the daemon and of the crates that serve
//!   resources of the API.
//! - [`served`]: what a crate that serves a resource is given, the commands that it runs on the
//!   writer of the store, answered `202` once they are kept, and the writer of the parts.
//! - [`export`]: the export of telemetry, a part of the daemon that `export.toml` in the home
//!   switches on.
//! - [`import`]: the importer of transcripts, a part of the daemon that follows the folders on its
//!   list and writes through the writer of the store.
//! - [`launching`]: the part that holds the sessions that Hive launched (block B32), as the daemon
//!   makes it, over the writer of the store and the hub.
//! - [`inbox`]: what the jobs of the writer write for the needs-you items of the inbox, off until
//!   phase 2, and the words of an item, which reach the store only where a sanitizer passed them.
//!
//! - [`ruled`]: what the job of a hook reads for the rules beside its input: the version of the
//!   harness that it states, and the cache of the session that asks.
//!
//! `hive daemon` runs in the foreground: it serves until it is interrupted, or with
//! `--until-stdin-ends` until its standard input ends, which is how a program that started it
//! stops it on every system. `hive daemon start` starts it in the background and `stop` stops it
//! from another command line. `install` starts it at logon.

#[cfg(windows)]
pub mod again;
pub mod ahead;
pub mod assets;
pub mod background;
#[cfg(test)]
mod bytes;
pub mod command;
pub mod defined;
pub mod diagnostics;
mod disk;
pub mod ends;
pub mod export;
pub mod findings;
pub mod harness;
pub mod holder;
pub mod home;
pub mod hook_key;
pub mod hub;
pub mod ids;
pub mod import;
pub mod inbox;
pub mod install;
pub mod keep;
pub mod kept;
pub mod launched;
pub mod launching;
pub mod listen;
pub mod live;
pub mod lock;
pub mod logs;
mod memory;
pub mod messages;
pub mod once;
pub mod open;
pub mod opened;
pub mod parts;
pub mod paths;
pub mod picture;
pub mod placing;
pub mod proposals;
pub mod quiet;
pub mod readings;
pub mod router;
pub mod ruled;
pub mod runs;
pub mod served;
#[cfg(windows)]
pub mod session;
pub mod skips;
pub mod sources;
pub mod spool;
pub mod stamp;
pub mod starting;
pub mod steered;
pub mod taken;
pub mod tasks;
pub mod telemetry;
pub(crate) mod through;
pub mod to_rotate;
pub mod twins;
pub mod ui;
pub mod unsearched;
pub mod unseen;
pub mod waits;
pub mod watch;
