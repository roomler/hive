//! The fake harness: a harness and its model, played from a script.
//!
//! It is a library with a thin program around it. The library is what a test of one process uses,
//! as the conformance suite does over hundreds of cases; the program `hive-fake-harness` is what a
//! daemon, a shim or an adapter starts as it would start a harness.
//!
//! - [`script`] is what one fake session plays: the steps of one session in their order, each at
//!   its time. The runner makes one script for each session of a scenario.
//! - [`engine`] plays a script. It is a state machine without a clock, a socket or a file: a step
//!   goes in, the bytes of each surface come out, and an answer goes back in. So what a fake
//!   session says is a function of its script and of the answers it got, on every system.
//! - [`dialect`] is the seam between the steps and the bytes. A dialect writes a step as one
//!   harness writes it on each surface, reads that harness's launch flags and reads the answer to
//!   a hook. [`native`] is the dialect of the kit's own, and [`adapter`] is the adapter that reads
//!   it, which the kit holds to the conformance suite. The dialect of a real harness is added by
//!   the block that builds its adapter, in a folder of its own below this one: [`claude`], the
//!   hooks and the status line of Claude Code, whose cases the program plays through the hooks
//!   of its own settings file, in the place of a script.
//! - [`carry`] takes what the engine says to where a harness puts it: straight to a function of
//!   the same process ([`carry::Direct`]), or over the wire as a harness does ([`carry::Wire`]):
//!   an HTTP hook, a command hook, a status-line command, lines on standard output, a transcript
//!   file and a telemetry request.
//! - [`install`] is the installed harness that an adapter controls: its version, the journal of
//!   every call that reached it and the processes that run. It is the `StandIn` of the suite.
//! - [`args`] is the command line of the program, and the way a test finds the program.
//! - [`orphan`] is the process that a step of a script starts to run on after its session.
//! - [`catch`] is the stub daemon of the tests: a server of the loopback that takes what fake
//!   sessions send over HTTP, in order, and answers as its test says.
//!
//! No module of it writes with a macro that panics where the write fails (`print!`, `println!`,
//! `eprint!`, `eprintln!`): the program is built from these modules, and a thread of it that
//! unwound as it ends would leave its process parked (the module doc of `program.rs`).

#![deny(clippy::print_stdout, clippy::print_stderr)]

pub mod adapter;
pub mod args;
pub mod carry;
pub mod catch;
pub mod claude;
pub mod dialect;
pub mod engine;
pub mod install;
pub mod native;
pub mod orphan;
pub mod script;
