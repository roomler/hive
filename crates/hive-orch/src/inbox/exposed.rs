//! The secrets that reached a model in a session, or that Hive stored: what the inbox raises an item for,
//! which asks the person to rotate the secret (`docs/concepts/needs-you.md`, the kind secret).
//!
//! The sanitizer writes one event for each time that it found one (`secret.exposed`, `secret.passed`), and
//! `secret.caught` where it acted on one. What it caught before a model read it raises nothing, but for a
//! value of the vault in the input of a call: the model wrote the input, so it knows the value, whether the
//! call was refused or ran. What a pattern takes for a secret there raises nothing, since a model writes
//! many a text of that form that opens nothing. An
//! agent that prints a key twenty times must raise one item and not twenty, so an item is about a secret
//! and a session: its id is made from the two ([`item`]), and the log takes it once, whoever writes it and
//! however often. How often the secret was found grows while the item stands ([`Exposures::times`]).
//!
//! An event that names no session raises nothing, since the person could not be told where the secret went.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::secret::{Caught, Door, Exposed, OpenDoor, Unchecked};
use hive_core::event::{Data, Event};
use hive_core::handle::SecretRef;
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::NeedsYouId;

use super::record::Key;

/// How a secret got where it was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reached {
    /// It stood in a prompt that the person typed, and went to the model.
    Prompt,
    /// It stood in the result of this tool, as the harness names it, and the model read it.
    Result(ExternalId),
    /// It stood in the input of a call, which the model wrote.
    Input,
    /// It stands in what Hive stored.
    Stored,
}

/// One time that a secret was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Exposure {
    /// The secret, by its handle or by the pattern that found it.
    pub secret: SecretRef,
    /// How it got there.
    pub reached: Reached,
    /// The run, where the envelope names one.
    pub run: Option<RunId>,
    /// The agent, where the envelope names one.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: SessionId,
    /// The turn, where the envelope names one.
    pub turn: Option<TurnId>,
}

impl Exposure {
    /// What `event` says was found, or `None` where it says nothing of a secret at a session.
    fn of(event: &Event) -> Option<Self> {
        let (secret, reached) = match &event.data {
            Data::SecretExposed(Exposed { secret, tool, .. }) => {
                (secret, Reached::Result(tool.clone()))
            }
            Data::SecretPassed(Unchecked { secret, door, .. }) => {
                let reached = match door {
                    OpenDoor::TypedPrompt {} => Reached::Prompt,
                    OpenDoor::Stored {} => Reached::Stored,
                };
                (secret.as_ref()?, reached)
            }
            Data::SecretCaught(Caught {
                secret: secret @ SecretRef::Handle { .. },
                door: Door::ToolCall { .. } | Door::Stored {},
                ..
            }) => (secret, Reached::Input),
            _ => return None,
        };
        Some(Self {
            secret: secret.clone(),
            reached,
            run: event.run,
            agent: event.agent,
            session: event.session?,
            turn: event.turn,
        })
    }
}

/// The id of the item that asks the person to rotate `secret`, which was found in `session`.
///
/// It is made as that of a call is ([`NeedsYouId::derived`]), and told apart from one by what no harness
/// gives as the id of a call: a handle, or a pattern with the project that added it.
///
/// `None` is for a secret whose name makes no such id, which no name of the contract is.
pub fn item(session: SessionId, secret: &SecretRef) -> Option<NeedsYouId> {
    let name = match secret {
        SecretRef::Handle { handle } => handle.as_str().to_owned(),
        SecretRef::Pattern { pattern, project } => {
            let of = project.map_or_else(String::new, |project| project.to_string());
            format!("pattern:{of}:{}", pattern.as_str())
        }
    };
    Some(NeedsYouId::derived(
        session,
        &ExternalId::try_from(name).ok()?,
    ))
}

/// What was found of each secret in each session, by the id of the item that is about both.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Exposures {
    found: BTreeMap<NeedsYouId, BTreeMap<Key, Exposure>>,
    /// Those that no event raised an item for.
    unraised: BTreeSet<NeedsYouId>,
}

impl Exposures {
    /// Takes in `event`, and gives the item that is about what it found, with its session.
    pub(super) fn take(&mut self, event: &Event) -> Option<(SessionId, NeedsYouId)> {
        let exposure = Exposure::of(event)?;
        let session = exposure.session;
        let about = item(session, &exposure.secret)?;
        let found = self.found.entry(about).or_default();
        found.insert((event.at, event.id), exposure);
        Some((session, about))
    }

    /// Says whether an event raised the item `about`. It is said again whenever that may have changed.
    pub(super) fn is_raised(&mut self, about: NeedsYouId, raised: bool) {
        if raised || !self.found.contains_key(&about) {
            self.unraised.remove(&about);
        } else {
            self.unraised.insert(about);
        }
    }

    /// Forgets what was found for the item `about`.
    pub(super) fn forget(&mut self, about: NeedsYouId) {
        self.found.remove(&about);
        self.unraised.remove(&about);
    }

    /// How often the secret of the item `about` was found in its session, or 0 for an item of another kind.
    pub(super) fn times(&self, about: NeedsYouId) -> usize {
        self.found.get(&about).map_or(0, BTreeMap::len)
    }

    /// The first time of each secret in each session that no item is about, with the id of the item to
    /// raise, in the order of those times.
    pub(super) fn unraised(&self) -> Vec<(NeedsYouId, &Exposure)> {
        let mut first: Vec<_> = (self.unraised.iter())
            .filter_map(|about| {
                let (key, exposure) = self.found.get(about)?.first_key_value()?;
                Some((key, *about, exposure))
            })
            .collect();
        first.sort_unstable_by_key(|(key, about, _)| (**key, *about));
        (first.into_iter())
            .map(|(_, about, exposure)| (about, exposure))
            .collect()
    }
}
