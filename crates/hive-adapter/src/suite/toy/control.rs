//! The control of the toy adapter, over a stand-in harness that records every call that reached it.
//!
//! The stand-in keeps its processes in memory. Each starts with the version installed at the time
//! and keeps it, as a harness that runs keeps the version it was started from. The toy's reach of a
//! session names its process and the version that the process reported as it started, so the toy
//! compares a token with the session's version without asking the harness. A session of the
//! stand-in asks a permission or a question where the suite has it ask ([`StandIn::ask`]), and the
//! toy answers only what a session asked and did not have answered, as a harness that asks from
//! outside takes an answer only to what it asked. It takes an id and a setting in a form of its own
//! alone ([`FORM`]), which the stand-in gives the suite ([`StandIn::harness_id`],
//! [`StandIn::dial`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::id::{ExternalId, SessionId};
use hive_core::placement::{DialSetting, PlacementFields};

use crate::control::{CarryOver, Control, ControlError, Launch, Launched, Reach, Sink, Steer};
use crate::declare::{Declaration, HarnessVersion, NotVersion, Tested, Untested};
use crate::suite::{Asking, StandIn};

/// How each id of a session of the toy, and each setting of its model and its effort, begins. The toy
/// refuses another.
const FORM: &str = "toy-";

/// A process of the stand-in harness: the session it runs, the version it started with, and what
/// it was sent.
struct Process {
    session: String,
    version: Option<HarnessVersion>,
    sent: Vec<String>,
    /// The harness's id of the session, once the toy named it.
    harness_id: Option<ExternalId>,
    /// What the session asked and did not have answered.
    asked: BTreeSet<String>,
}

/// What the stand-in harness holds: the version installed, its processes, and every call that
/// reached it.
#[derive(Default)]
struct Held {
    installed: Option<HarnessVersion>,
    next: u64,
    processes: BTreeMap<u64, Process>,
    reached: Vec<String>,
}

/// The stand-in harness of the toy.
#[derive(Default)]
pub(crate) struct ToyHarness(Mutex<Held>);

impl ToyHarness {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The version installed, as the harness reports it when it is asked.
    fn version(&self) -> Option<HarnessVersion> {
        let mut held = self.held();
        held.reached.push(String::from("version"));
        held.installed.clone()
    }

    /// Starts a process of a session, which reports the version installed now.
    fn start(&self, session: String) -> (u64, Option<HarnessVersion>) {
        let mut held = self.held();
        held.reached.push(format!("start {session}"));
        let id = held.next;
        held.next += 1;
        let version = held.installed.clone();
        held.processes.insert(
            id,
            Process {
                session,
                version: version.clone(),
                sent: Vec::new(),
                harness_id: None,
                asked: BTreeSet::new(),
            },
        );
        (id, version)
    }

    /// Sends a process something, where it runs.
    fn send(&self, id: u64, what: String) -> bool {
        let mut held = self.held();
        held.reached.push(format!("send {id} {what}"));
        held.processes
            .get_mut(&id)
            .map(|process| process.sent.push(what))
            .is_some()
    }

    /// Names the harness's id of the session of a process.
    fn name(&self, id: u64, harness_id: &ExternalId) {
        if let Some(process) = self.held().processes.get_mut(&id) {
            process.harness_id = Some(harness_id.clone());
        }
    }

    /// Sends a process the answer to what its session asked, where it runs and asked it: what it
    /// asked is then answered.
    fn answer(&self, id: u64, asking: &Asking, what: String) -> bool {
        let mut held = self.held();
        let answered = held
            .processes
            .get_mut(&id)
            .is_some_and(|process| process.asked.remove(&format!("{asking:?}")));
        if answered {
            held.reached.push(format!("send {id} {what}"));
            if let Some(process) = held.processes.get_mut(&id) {
                process.sent.push(what);
            }
        }
        answered
    }

    /// Ends a process, where it runs.
    fn kill(&self, id: u64) -> bool {
        let mut held = self.held();
        held.reached.push(format!("kill {id}"));
        held.processes.remove(&id).is_some()
    }

    /// Attaches to a process again, where it runs, and changes nothing of it.
    fn attach(&self, id: u64) -> bool {
        let mut held = self.held();
        held.reached.push(format!("attach {id}"));
        held.processes.contains_key(&id)
    }
}

impl StandIn for ToyHarness {
    fn install(&self, version: Option<HarnessVersion>) {
        self.held().installed = version;
    }

    fn reached(&self) -> Vec<String> {
        self.held().reached.clone()
    }

    fn asks(&self) -> bool {
        true
    }

    fn ask(&self, session: &ExternalId, asking: &Asking) {
        for process in self.held().processes.values_mut() {
            if process.harness_id.as_ref() == Some(session) {
                process.asked.insert(format!("{asking:?}"));
            }
        }
    }

    fn harness_id(&self, drawn: &ExternalId) -> ExternalId {
        let known = "toy-harness"
            .parse()
            .map(|harness| SessionId::derived(&harness, None, drawn));
        known
            .ok()
            .and_then(|known| ExternalId::from_reported(&format!("{FORM}{known}")).ok())
            .unwrap_or_else(|| drawn.clone())
    }

    fn dial(&self, drawn: &DialSetting) -> DialSetting {
        DialSetting::try_from(format!("{FORM}{}", drawn.reported()))
            .unwrap_or_else(|_| drawn.clone())
    }

    fn running(&self) -> Vec<String> {
        self.held()
            .processes
            .iter()
            .map(|(id, process)| {
                format!(
                    "process {id} of the session {}, started at the version {:?}, sent {:?}",
                    process.session, process.version, process.sent
                )
            })
            .collect()
    }
}

/// The control of the toy: its declaration, and the stand-in harness it reaches.
pub(crate) struct ToyControl {
    declaration: Declaration,
    harness: Arc<ToyHarness>,
}

impl ToyControl {
    pub(crate) fn new(declaration: Declaration, harness: Arc<ToyHarness>) -> Self {
        Self {
            declaration,
            harness,
        }
    }

    /// The version as refused: not one to act on with the token.
    fn untested(&self, version: &HarnessVersion) -> ControlError {
        ControlError::Untested(Untested {
            harness: self.declaration.harness.clone(),
            version: version.clone(),
        })
    }

    /// Refuses a token that the declaration does not give.
    fn given(&self, tested: &Tested) -> Result<(), ControlError> {
        if self.declaration.gives(tested) {
            Ok(())
        } else {
            Err(self.untested(tested.version()))
        }
    }

    /// The process of a session and the version it reported as it started, from its reach, where
    /// the token is of that version.
    fn session(&self, reach: &Reach, tested: &Tested) -> Result<u64, ControlError> {
        self.given(tested)?;
        let (id, version) = reach.as_str().split_once(':').ok_or(ControlError::Gone)?;
        let id: u64 = id.parse().map_err(|_| ControlError::Gone)?;
        let version = HarnessVersion::from_reported(version).map_err(|_| ControlError::Gone)?;
        if version == *tested.version() {
            Ok(id)
        } else {
            Err(self.untested(&version))
        }
    }

    /// Refuses a model, an effort or the id of an earlier session that is not in the form of the toy, a
    /// cap, since the toy holds a session to none, and a session that is to start alone, since the toy
    /// has no such mode.
    fn takes(launch: &Launch, resumed: Option<&ExternalId>) -> Result<(), ControlError> {
        if launch.cap.is_some() || launch.alone.is_some() {
            return Err(ControlError::Cannot);
        }
        let dials = match &*launch.placement {
            PlacementFields::Chosen { model, effort, .. } => [Some(model), effort.as_ref()],
            PlacementFields::Observed { model, effort, .. } => [model.as_ref(), effort.as_ref()],
        };
        let ours = dials
            .into_iter()
            .flatten()
            .all(|dial| dial.reported().starts_with(FORM))
            && resumed.is_none_or(|id| id.reported().starts_with(FORM));
        if ours {
            Ok(())
        } else {
            Err(ControlError::Harness(Box::new(NotVersion)))
        }
    }

    /// Starts a session, and leaves no process where the harness reports another version than the
    /// token's as it starts. A session that it resumes runs under the harness's id of the session
    /// that it takes up again, and any other under an id of the harness's own, which names its
    /// process.
    fn start(
        &self,
        launch: &Launch,
        tested: &Tested,
        resumed: Option<&ExternalId>,
    ) -> Result<Launched, ControlError> {
        let (id, version) = self.harness.start(launch.session.to_string());
        let refused = match &version {
            Some(version) if version == tested.version() => None,
            Some(version) => Some(self.untested(version)),
            None => Some(ControlError::Harness(Box::new(NotVersion))),
        };
        if let Some(refused) = refused {
            self.harness.kill(id);
            return Err(refused);
        }
        let harness_id = match resumed {
            Some(resumed) => resumed.clone(),
            None => ExternalId::from_reported(&format!("toy-session-{id}"))
                .map_err(|_| ControlError::Harness(Box::new(NotVersion)))?,
        };
        self.harness.name(id, &harness_id);
        let reach = Reach::new(format!("{id}:{}", tested.version()));
        Ok(Launched::new(harness_id, reach))
    }
}

impl Control for ToyControl {
    fn installed(&self) -> Result<Tested, ControlError> {
        let version = self
            .harness
            .version()
            .ok_or_else(|| ControlError::Harness(Box::new(NotVersion)))?;
        self.declaration
            .tested(&version)
            .map_err(ControlError::Untested)
    }

    fn launch(
        &self,
        launch: Launch,
        tested: &Tested,
        _sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        Self::takes(&launch, None)?;
        self.start(&launch, tested, None)
    }

    fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError> {
        let id = self.session(reach, tested)?;
        if !self.declaration.can(steer.needs()) {
            return Err(ControlError::Cannot);
        }
        let sent = match Asking::of(&steer) {
            Some(asking) => self.harness.answer(id, &asking, format!("{steer:?}")),
            None => self.harness.send(id, format!("{steer:?}")),
        };
        if sent {
            Ok(())
        } else {
            Err(ControlError::Gone)
        }
    }

    fn carry(
        &self,
        carry: CarryOver,
        tested: &Tested,
        _sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        if carry
            .needs()
            .is_some_and(|needs| !self.declaration.can(needs))
        {
            return Err(ControlError::Cannot);
        }
        // A fresh session with an empty brief would carry nothing over.
        if matches!(&carry, CarryOver::Fresh { launch, .. } if launch.brief.is_empty()) {
            return Err(ControlError::Cannot);
        }
        match &carry {
            CarryOver::Resume { launch, from, .. } => Self::takes(launch, Some(from))?,
            CarryOver::Fresh { launch, .. } => Self::takes(launch, None)?,
        }
        match &carry {
            CarryOver::Resume {
                launch,
                from,
                fork: false,
            } => self.start(launch, tested, Some(from)),
            CarryOver::Resume { launch, .. } | CarryOver::Fresh { launch, .. } => {
                self.start(launch, tested, None)
            }
        }
    }

    fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError> {
        let id = self.session(reach, tested)?;
        if self.harness.kill(id) {
            Ok(())
        } else {
            Err(ControlError::Gone)
        }
    }

    fn reattach(&self, reach: &Reach, _sink: Arc<dyn Sink>) -> Result<(), ControlError> {
        let id = reach
            .as_str()
            .split_once(':')
            .and_then(|(id, _)| id.parse().ok())
            .ok_or(ControlError::Gone)?;
        if self.harness.attach(id) {
            Ok(())
        } else {
            Err(ControlError::Gone)
        }
    }
}
