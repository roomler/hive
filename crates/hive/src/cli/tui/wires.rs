//! The cockpit wired to the daemon: the loader's thread, the stream's connection, and the loop of
//! [`hive_tui::cockpit::drive`] on the caller's thread. The binary runs it on the terminal, and a
//! test on a screen of text, with the keys sent by hand.
//!
//! The start ([`start`]), in order: the narrowing (the words of `--project`, which are remembered,
//! else the choice remembered in the home), the first load on the caller's thread, so that a home
//! without a daemon ends the command with its sentence, then the loader's thread. The binary runs
//! the start before it takes the terminal, so that no load that waits stands between the person
//! and Ctrl+C: while it waits, Ctrl+C ends the command as it ends any other. Then the loop
//! ([`Started::run`]) runs at once on the terminal taken, with the keys read beside it. Every later
//! load runs on the loader's thread, and the stream on a thread of each connection.
//!
//! The daemon is found through `api.json` of the home alone ([`api::Asker`], [`stream::Stream`]),
//! against the mock server of the test kit as against the daemon: the join with the daemon of
//! block B14 changes no line of this file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::{Page, ProjectView};
use hive_core::clock::Clock;
use hive_tui::cockpit::inputs::{Inputs, Post};
use hive_tui::cockpit::{self, Cockpit, Doer, Effect, Ended, Input};
use hive_tui::draw::Screen;
use hive_tui::extend::Ask;
use hive_tui::live;
use hive_tui::load::{self, Api as _, Asked, Loaded, Stale};

use super::{Failed, Options, api, remember, stream};

/// Runs the cockpit of `home` on `screen` until it quits: the start ([`start`]), then the loop
/// ([`Started::run`]). `inputs` is the channel on which the threads send what comes, and on which
/// the caller sends the keys: the binary from the terminal, a test by hand.
pub fn cockpit(
    home: &Path,
    options: &Options,
    clock: Arc<dyn Clock>,
    screen: &mut dyn Screen,
    inputs: (Post, Inputs),
) -> Result<(), Failed> {
    let (sender, receiver) = inputs;
    start(home, options, clock, sender)?.run(screen, &receiver)
}

/// The cockpit of a home after its start, which [`Started::run`] drives.
pub struct Started {
    cockpit: Cockpit,
    effects: Vec<Effect>,
    wires: Wires,
    clock: Arc<dyn Clock>,
}

/// Starts the cockpit of `home`: the narrowing, the first load on this thread, then the loader's
/// thread, which sends its answers on `sender`. A home without a daemon fails the start.
pub fn start(
    home: &Path,
    options: &Options,
    clock: Arc<dyn Clock>,
    sender: Post,
) -> Result<Started, Failed> {
    let mut asker = api::Asker::new(home);
    let narrowing = narrowing(home, options, &mut asker)?;
    let (mut cockpit, first) = Cockpit::new(narrowing);
    let mut last = None;
    let mut effects = Vec::new();
    for effect in first {
        match effect {
            Effect::Load { stale, narrowing } => {
                let loaded =
                    load::load(&mut asker, &narrowing, &stale, None).map_err(Failed::Asked)?;
                last = Some(loaded.clone());
                effects.extend(cockpit.on(Input::Loaded(Box::new(Ok(loaded))), clock.now()));
            }
            other => effects.push(other),
        }
    }
    let (jobs, taken) = mpsc::channel();
    let answers = sender.clone();
    std::thread::Builder::new()
        .name("hive-tui-loader".to_owned())
        .spawn(move || loader(asker, last, &taken, &answers))
        .map_err(Failed::Terminal)?;
    Ok(Started {
        cockpit,
        effects,
        wires: Wires::new(home, jobs, sender),
        clock,
    })
}

impl Started {
    /// Drives the cockpit on `screen` until it quits, with what comes on `receiver`
    /// ([`hive_tui::cockpit::drive`]).
    pub fn run(self, screen: &mut dyn Screen, receiver: &Inputs) -> Result<(), Failed> {
        let Self {
            mut cockpit,
            effects,
            mut wires,
            clock,
        } = self;
        let driven = cockpit::drive(
            &mut cockpit,
            effects,
            receiver,
            &*clock,
            screen,
            &mut wires,
            hive_tui::EXTENSIONS,
        );
        drop(wires);
        driven.map_err(Failed::Terminal)
    }
}

/// The projects to narrow to, as [`super::narrowing`] chooses them. Only a start that is
/// narrowed, by `--project` or by a choice remembered, asks the list of projects first.
fn narrowing(home: &Path, options: &Options, asker: &mut api::Asker) -> Result<ProjectSet, Failed> {
    let narrowed =
        options.project.is_some() || remember::read(home).is_some_and(|set| !set.0.is_empty());
    if !narrowed {
        return Ok(ProjectSet::default());
    }
    super::narrowing(home, options, &projects(asker)?)
}

/// The list of projects, not narrowed.
fn projects(asker: &mut api::Asker) -> Result<Vec<ProjectView>, Failed> {
    let body = asker.get("/v1/projects").map_err(Failed::Asked)?;
    serde_json::from_slice::<Page<ProjectView>>(&body)
        .map(|page| page.items)
        .map_err(|why| Failed::Asked(Asked::Broken(format!("the list of projects: {why}"))))
}

/// A job of the loader's thread.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Job {
    /// Load what is stale.
    Load {
        /// What is stale.
        stale: Stale,
        /// The chosen projects.
        narrowing: ProjectSet,
    },
    /// Make a call of an extension.
    Ask(Ask),
}

/// What the binary does for the cockpit: it sends loads and calls to the loader, holds the stream's
/// connection, and remembers the narrowing.
pub struct Wires {
    home: PathBuf,
    jobs: Sender<Job>,
    inputs: Post,
    stream: Option<stream::Stream>,
}

impl Wires {
    /// The wires of the cockpit of `home`.
    pub fn new(home: &Path, jobs: Sender<Job>, inputs: Post) -> Self {
        Self {
            home: home.to_path_buf(),
            jobs,
            inputs,
            stream: None,
        }
    }
}

impl Doer for Wires {
    fn act(&mut self, effect: Effect) {
        match effect {
            Effect::Load { stale, narrowing } => {
                let _ = self.jobs.send(Job::Load { stale, narrowing });
            }
            Effect::Ask(ask) => {
                let _ = self.jobs.send(Job::Ask(ask));
            }
            Effect::Stream {
                connection,
                narrowing,
                after,
                last,
            } => {
                if let Some(before) = self.stream.take() {
                    before.shut();
                }
                let target = live::target(&narrowing, Some(&after));
                match stream::Stream::open(&self.home, &target, last.as_ref()) {
                    Ok((stream, reader)) => {
                        stream.follow(reader, connection, self.inputs.clone());
                        self.stream = Some(stream);
                    }
                    Err(asked) => {
                        let _ = self.inputs.ended(connection, Ended::Refused(asked));
                    }
                }
            }
            Effect::Remember(set) => {
                // A choice that cannot be kept is only not remembered.
                let _ = remember::write(&self.home, &set);
            }
            Effect::Draw | Effect::Quit => {}
        }
    }
}

impl Drop for Wires {
    /// Ends the stream's connection. The loader ends with its job under way, since its channel of
    /// jobs closes with the wires.
    fn drop(&mut self) {
        if let Some(stream) = self.stream.take() {
            stream.shut();
        }
    }
}

/// The loader's thread: one job at a time, until the cockpit is gone. It keeps the last answers,
/// starting from `last`, those of the first load, and merges each load into them.
pub fn loader(
    mut asker: api::Asker,
    mut last: Option<Loaded>,
    jobs: &Receiver<Job>,
    inputs: &Post,
) {
    for job in jobs {
        let input = match job {
            Job::Load { stale, narrowing } => {
                let answer = load::load(&mut asker, &narrowing, &stale, last.as_ref());
                if let Ok(loaded) = &answer {
                    last = Some(loaded.clone());
                }
                Input::Loaded(Box::new(answer))
            }
            Job::Ask(ask) => Input::Answered(asker.call(&ask)),
        };
        if inputs.send(input).is_err() {
            return;
        }
    }
}
