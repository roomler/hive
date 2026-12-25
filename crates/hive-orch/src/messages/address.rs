//! The address of an agent, `<run>/<agent>`, such as `export-214/developer-2`. It names the agent
//! and no session of it, so it holds across rotations.

use core::fmt;
use core::str::FromStr;

use hive_core::name::{AgentName, NameError, RunName};
use hive_core::spine::Agent;

use super::Refusal;

/// The address of an agent: its run by its name, and its own name within the run. An address
/// without a run is of the run of the one who writes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Address {
    /// The run, or `None` for the run of the one who writes the address.
    pub run: Option<RunName>,
    /// The agent.
    pub agent: AgentName,
}

impl FromStr for Address {
    type Err = NameError;

    fn from_str(text: &str) -> Result<Self, NameError> {
        let (run, agent) = match text.split_once('/') {
            Some((run, agent)) => (Some(run.parse()?), agent),
            None => (None, text),
        };
        Ok(Self {
            run,
            agent: agent.parse()?,
        })
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(run) = &self.run {
            write!(f, "{}/", run.as_str())?;
        }
        f.write_str(self.agent.as_str())
    }
}

impl Address {
    /// The agent that the address names, for a writer in the run of the name `run`, among the
    /// agents of that run.
    ///
    /// # Errors
    ///
    /// The address names another run, which no message leaves its own for, or no agent of this one.
    pub fn find<'a>(&self, run: &RunName, agents: &'a [Agent]) -> Result<&'a Agent, Refusal> {
        if self.run.as_ref().is_some_and(|named| named != run) {
            return Err(Refusal::OtherRun);
        }
        let mut agents = agents.iter();
        (agents.find(|agent| agent.name == self.agent)).ok_or(Refusal::NoAgent)
    }
}
