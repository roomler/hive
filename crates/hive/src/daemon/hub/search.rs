//! The search of what passed unchecked, on the hub (`unsearched.rs`). The socket asks for a step on a tick of
//! its own (`listen.rs`): the hub gives what the step reads by ([`Hub::search`]), the step runs with no lock of
//! the hub held ([`Searching::run`]), and the hub keeps how far it came ([`Hub::searched`]) and hands the end to
//! the writer once the step reached the end of the log.

use std::sync::Arc;

use hive_store::contract::{Reader, Store, StoreError};

use super::{Hub, Kept, Took, Viewing, Waiting, inboxed, lock, one_of};
use crate::daemon::through::Appends;
use crate::daemon::unsearched::{END_BYTES, Pass, STEP_BYTES, Unsearched};
use crate::sanitizer::{HomeSanitizer, Known};

#[cfg(test)]
mod tests;

/// A step of the search, which holds no lock of the hub.
pub struct Searching {
    /// How far the search came.
    pass: Pass,
    guard: HomeSanitizer,
    reader: Arc<dyn Reader + Send + Sync>,
}

/// What became of a step, with how far the search came.
#[derive(Debug)]
pub enum Step {
    /// The sanitizer is closed, so nothing was searched. The search goes on from where it was once it opens.
    Closed(Pass),
    /// It searched a step, and the log goes on.
    Went(Pass),
    /// It searched up to the end of the log.
    AtEnd(Pass),
    /// The store did not read.
    Failed(Pass, StoreError),
}

impl Step {
    /// Whether the next step is due soon, and not at the next look.
    pub fn goes_on(&self) -> bool {
        matches!(self, Self::Went(_))
    }
}

impl Searching {
    /// Runs the step. It may wait for the store of the system, which the sanitizer asks for the key of the
    /// vault, and for the disk.
    pub fn run(self) -> Step {
        let Self {
            mut pass,
            guard,
            reader,
        } = self;
        guard.ready();
        let Known::Now(values) = guard.known() else {
            return Step::Closed(pass);
        };
        match pass.step(&*reader, &*values, STEP_BYTES) {
            Ok(true) => Step::AtEnd(pass),
            Ok(false) => Step::Went(pass),
            Err(error) => Step::Failed(pass, error),
        }
    }
}

impl<S> Hub<S>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    /// The next step of the search, or `None` where the hub has no sanitizer or nothing passed unchecked that was
    /// not searched. How far a search came that ended is let go then, so that the next one begins with its own
    /// stretch, also where the hub heard that the end was not kept though the log holds it.
    pub fn search(&mut self) -> Option<Searching> {
        let guard = self.guard.clone()?;
        let first = one_of::<Unsearched>(&self.projections()).first();
        let Some(first) = first else {
            self.pass = None;
            return None;
        };
        Some(Searching {
            pass: self.pass.take().unwrap_or_else(|| Pass::begin(first)),
            guard,
            reader: Arc::clone(&self.apart),
        })
    }

    /// Keeps how far a step came. Where it reached the end of the log, the end of the search is handed to the
    /// writer, and this is the wait for it, which the caller hands back to [`Hub::search_ended`]. Where the keeper
    /// takes no job now, the next look tries it again.
    pub fn searched(&mut self, step: Step) -> Option<Waiting> {
        match step {
            Step::Closed(pass) | Step::Went(pass) => self.pass = Some(pass),
            Step::Failed(pass, error) => {
                self.pass = Some(pass);
                self.diagnostics.say(format!(
                    "hive daemon: the search of what was written while the sanitizer was closed stopped, and the next look goes on with it: {error}"
                ));
            }
            Step::AtEnd(pass) => {
                self.pass = Some(pass.clone());
                return self.end_the_search(pass);
            }
        }
        None
    }

    /// Hands the end of the search to the writer (`unsearched.rs`, A step). The job writes nothing where the
    /// sanitizer closed again, where the log took more since `pass` than it reads, or where the log holds the end
    /// already, which the projections of the hub then take. Where a value was found, the
    /// inbox raises its item in the same job.
    fn end_the_search(&mut self, mut pass: Pass) -> Option<Waiting> {
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let (inbox, node) = (self.inbox(), self.installation.node);
        let says = self.says.clone();
        let job = move |writer: &mut S, view: Viewing<S>| {
            let through = &taking.through;
            let Some(values) = through.values_of_now() else {
                return Ok(Took::Searched(None));
            };
            let mut ended = Ok(false);
            view(writer, &mut |reader| {
                ended = pass.step(reader, values, END_BYTES);
            });
            if !ended? || pass.is_over() {
                return Ok(Took::Searched(None));
            }
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let texts = (pass
                .told(|session| viewed.tree.run_and_agent(session))
                .into_iter())
            .map(|(data, at)| {
                let event = says.event(data, at);
                let event = event.ok_or_else(|| StoreError::new("no id was drawn"))?;
                serde_json::to_string(&event).map_err(StoreError::new)
            })
            .collect::<Result<Vec<String>, StoreError>>()?;
            Appends::new(writer, through).append(texts)?;
            if pass.finds() {
                inboxed(
                    inbox.as_ref(),
                    &mut viewed,
                    writer,
                    view,
                    (ingest, node),
                    &taking.around(declarations.as_ref()),
                    (None, (through, &[]), None),
                )?;
            }
            Ok(Took::Searched(Some(through.line(pass.says()))))
        };
        self.hand_off(job).ok()
    }

    /// Takes what became of the end of the search, and tells the person once it is written. It says whether
    /// another look is due soon, since the job wrote nothing.
    pub fn search_ended(&mut self, kept: Kept) -> bool {
        match self.follow_kept(kept) {
            Ok(Took::Searched(Some(says))) => {
                self.pass = None;
                self.diagnostics.say(format!("hive daemon: {says}"));
                false
            }
            Ok(_) => true,
            Err(not) => {
                self.diagnostics.say(format!(
                    "hive daemon: the end of the search of what was written while the sanitizer was closed was not kept, and the next look tries it again: {not}"
                ));
                false
            }
        }
    }
}
