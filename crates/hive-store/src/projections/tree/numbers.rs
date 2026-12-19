//! The numbers of the addresses of the agents of each run, kept between the changes of the run.
//!
//! The address of each agent of a run is a function of the starts of the run in their order, by
//! the time of each `agent.started` and then by the id of its agent, each with the name that it
//! states (the module doc of the tree, "The address of an agent"). The full pass walks the starts
//! in that order. What it leaves after each start, the names that the run holds and the numbers
//! given to each name so far, is all that the address of the next start in that order reads. So
//! the tree keeps it for each run, with the number that each agent took. A start that comes into
//! the run takes back what the agents after it in the order added, and the run gives them their
//! addresses again after it, as the full pass does: so a start costs work in line with the agents
//! after it, and none with those before it ([`Numbering::insert`]). A worker of a session starts
//! after every other agent of its run, and a hook that the spool kept while the daemon restarted
//! comes before the few that the daemon took since.
//!
//! The full pass runs again where what is kept no longer holds: where an agent leaves its run or
//! its start changes, and where a start is the first to state a name that an agent before it holds
//! as its address. That name is then the address of the new start, and the agent before it takes
//! another.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, RunId};
use hive_core::name::{AgentName, MAX_LEN};
use hive_core::time::Timestamp;

use super::visited;

/// A start by which an address is given: the time of the `agent.started` that stands, the id of
/// its agent, and the name that it states.
pub(super) type Start = (Timestamp, AgentId, AgentName);

/// The place of a start in the order of the addresses: its time, and then the id of its agent.
type Place = (Timestamp, AgentId);

/// The address of each agent, with the id of the agent.
pub(super) type Addresses = Vec<(AgentId, AgentName)>;

/// What the last pass over the agents of a run left, for each run that stands, where the pass
/// leaves anything ([`Numbering::full`]).
///
/// It equals what the full pass over the starts of the run leaves, whatever the order in which
/// the events came: so two trees of one set of events keep the same, and it is part of the
/// equality of two trees.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Numbers(BTreeMap<RunId, Numbering>);

impl Numbers {
    /// Notes that the record of an agent was made again, in the run `before` it was made and the
    /// run `after`, with the start that stands: the address kept for it, where it stays in a run
    /// whose numbering holds and its start is the one that its address was given for. An agent
    /// that comes into a run is noted to be addressed with the others ([`Numbers::joined`]); one
    /// that leaves a run, or whose start changed, ends what the run kept, so that the full pass
    /// runs.
    pub(super) fn moved(
        &mut self,
        id: AgentId,
        (before, after): (Option<RunId>, Option<RunId>),
        start: Option<(Timestamp, &AgentName)>,
    ) -> Option<AgentName> {
        if let Some(run) = before
            && let Some(numbering) = self.0.get_mut(&run)
        {
            let stays = after == Some(run);
            match numbering.given.get(&id) {
                Some(given) if stays && start == Some((given.at, &given.stated)) => {
                    return Some(given.address.clone());
                }
                Some(_) => {
                    self.0.remove(&run);
                }
                None if stays && numbering.joined.contains(&id) => {}
                None if stays => {
                    self.0.remove(&run);
                }
                None => {
                    numbering.joined.remove(&id);
                }
            }
        }
        if let Some(run) = after.filter(|after| before != Some(*after))
            && let Some(numbering) = self.0.get_mut(&run)
        {
            if numbering.given.contains_key(&id) {
                self.0.remove(&run);
            } else {
                numbering.joined.insert(id);
            }
        }
        None
    }

    /// The agents that came into a run since its last pass, taken: `None` where the run keeps no
    /// numbering, so that the full pass is to run.
    pub(super) fn joined(&mut self, run: RunId) -> Option<BTreeSet<AgentId>> {
        self.0
            .get_mut(&run)
            .map(|numbering| core::mem::take(&mut numbering.joined))
    }

    /// The addresses of agents that came into a run and of the agents after them, by its
    /// numbering ([`Numbering::insert`]). `None` where they cannot be given so, and then the run
    /// keeps nothing until the full pass.
    pub(super) fn insert(&mut self, run: RunId, starts: Vec<Start>) -> Option<Addresses> {
        let numbering = self.0.get_mut(&run)?;
        let addresses = numbering.insert(starts).filter(|_| !numbering.spent);
        if addresses.is_none() {
            self.0.remove(&run);
        }
        addresses
    }

    /// How many entries it holds: each run that keeps a numbering, and each address given in it.
    pub(super) fn len(&self) -> usize {
        self.0
            .values()
            .map(|numbering| 1 + numbering.given.len())
            .sum()
    }

    /// Keeps what the full pass over a run left, or nothing.
    pub(super) fn keep(&mut self, run: RunId, numbering: Option<Numbering>) {
        match numbering {
            Some(numbering) => self.0.insert(run, numbering),
            None => self.0.remove(&run),
        };
    }
}

/// The address given to an agent, with the start that it was given for.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Given {
    /// The time of the start.
    at: Timestamp,
    /// The name that the start states.
    stated: AgentName,
    /// The address.
    address: AgentName,
    /// The number of the address, where it is `<name>-<n>` and not the name itself.
    number: Option<usize>,
}

/// What a pass over the agents of a run leaves: the starts in their order, with the address and
/// the number that each took, from which a start that comes into the run takes its address.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Numbering {
    /// The name that each start states, in the order of the addresses.
    order: BTreeMap<Place, AgentName>,
    /// The address of each agent of the run.
    given: BTreeMap<AgentId, Given>,
    /// The names that the run holds: each name that a start states, and each address given.
    held: BTreeSet<AgentName>,
    /// The first start of each name that a start states, which holds the name as its address.
    firsts: BTreeMap<AgentName, Place>,
    /// The numbers given to the agents of each name after its first, by their starts: each
    /// search for the next goes on after the last, since each number below it was held when it
    /// was found, and what is held stays held.
    numbers: BTreeMap<AgentName, BTreeMap<Place, usize>>,
    /// The agents that came into the run since the pass, to be addressed with the others.
    joined: BTreeSet<AgentId>,
    /// Whether a name found no number that the run does not hold, so that its agent took the name
    /// itself, and what is kept holds no more.
    spent: bool,
}

impl Numbering {
    /// The full pass: the address of each agent whose start is among `starts`, in the order of the
    /// starts, as the module doc of the tree says, with what the pass leaves. Nothing is left where
    /// a name found no number that the run does not hold, which no name that keeps the rules of
    /// `hive-core` meets: that agent keeps the name that its start states.
    pub(super) fn full(starts: Vec<Start>) -> (Addresses, Option<Self>) {
        let mut numbering = Self::default();
        let addresses = numbering.insert(starts);
        let kept = addresses.is_some() && !numbering.spent;
        (addresses.unwrap_or_default(), kept.then_some(numbering))
    }

    /// The addresses of the agents whose starts are `starts`, none of which the run holds, and of
    /// every agent of the run whose start stands after the first of them, as the full pass over
    /// the run with them gives them, where that pass gives every agent before them the address
    /// that it holds. `None` where that is not so, or where an agent among them is addressed
    /// already, and then what the numbering holds is spent, to be made again by the full pass.
    /// Where a name finds no number, its agent takes the name itself, as in the full pass, and the
    /// numbering is spent likewise.
    ///
    /// The agents after the first new start take back what they added, their numbers, so that
    /// what is held is what the full pass holds at that start, but for the names that the new
    /// starts are the first to state. The full pass holds every name that a start states before
    /// it gives a number, so those names are taken in. A name held more changes no number given
    /// before, unless that number gave that very name, which is the case of `None`. Then each
    /// start from the first new one on takes its address as the full pass gives it.
    fn insert(&mut self, starts: Vec<Start>) -> Option<Addresses> {
        let Some(from) = starts.iter().map(|(at, id, _)| (*at, *id)).min() else {
            return Some(Vec::new());
        };
        let after: Vec<(Place, AgentName)> = self
            .order
            .range(from..)
            .inspect(|_| visited(1))
            .map(|(place, stated)| (*place, stated.clone()))
            .collect();
        for ((_, id), stated) in &after {
            let given = self.given.get(id)?;
            if given.number.is_some() {
                self.held.remove(&given.address);
                drop_number(&mut self.numbers, stated, &(given.at, *id));
            }
        }
        for (at, id, stated) in &starts {
            if self.given.contains_key(id)
                || self.order.insert((*at, *id), stated.clone()).is_some()
            {
                return None;
            }
            match self.firsts.get_mut(stated) {
                Some(first) => *first = (*first).min((*at, *id)),
                None => {
                    if !self.held.insert(stated.clone()) {
                        return None;
                    }
                    self.firsts.insert(stated.clone(), (*at, *id));
                }
            }
        }
        let mut addresses = Vec::with_capacity(starts.len() + after.len());
        let again = self
            .order
            .range(from..)
            .map(|(place, stated)| (*place, stated.clone()));
        for ((at, id), stated) in again.collect::<Vec<_>>() {
            visited(1);
            let (address, number) = if self.firsts.get(&stated) == Some(&(at, id)) {
                (stated.clone(), None)
            } else if let Some((n, address)) = self.number(&stated) {
                self.numbers
                    .entry(stated.clone())
                    .or_default()
                    .insert((at, id), n);
                (address, Some(n))
            } else {
                self.spent = true;
                (stated.clone(), None)
            };
            addresses.push((id, address.clone()));
            self.given.insert(
                id,
                Given {
                    at,
                    stated,
                    address,
                    number,
                },
            );
        }
        Some(addresses)
    }

    /// The first `<name>-<n>` after the last number given to the name, from 2 on, that the run
    /// does not hold, now held. Of `held.len() + 1` names one is free, since the run holds
    /// `held.len()` names, so the search ends before `held.len() + 3`.
    fn number(&mut self, name: &AgentName) -> Option<(usize, AgentName)> {
        let from = self
            .numbers
            .get(name)
            .and_then(|numbers| numbers.values().next_back())
            .map_or(2, |last| last + 1);
        let (n, address) = (from..self.held.len() + 3)
            .filter_map(|n| numbered(name, n).map(|address| (n, address)))
            .find(|(_, address)| !self.held.contains(address))?;
        self.held.insert(address.clone());
        Some((n, address))
    }
}

/// Takes the number of a start out of the numbers of its name.
fn drop_number(
    numbers: &mut BTreeMap<AgentName, BTreeMap<Place, usize>>,
    name: &AgentName,
    place: &Place,
) {
    if let Some(of_name) = numbers.get_mut(name) {
        of_name.remove(place);
        if of_name.is_empty() {
            numbers.remove(name);
        }
    }
}

/// `<name>-<n>`, with the name cut where the whole would pass the longest name.
fn numbered(name: &AgentName, n: usize) -> Option<AgentName> {
    visited(1);
    let suffix = format!("-{n}");
    let keep = MAX_LEN.checked_sub(suffix.len())?;
    let base: String = name.as_str().chars().take(keep).collect();
    format!("{base}{suffix}").parse().ok()
}
