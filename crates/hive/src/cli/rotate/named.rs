//! The agent that a person names. A word names
//!
//! - the agent of that id, or the one of the session of that id;
//! - else the agents of that name, one in each run at most;
//! - else the agents of the runs of that name, as a session that was started by hand has one;
//! - else the agent of the session that the word names for every command ([`look::named`](named::session)),
//!   as the last characters of its id.
//!
//! Among several the ones that go on stand before those that ended, and the ones with a session of their own
//! before those that another session hosts. One agent that is left is taken. Where several are none is, and each
//! is listed by its id, so that the person takes one of them.

use hive_api::contract::error::ErrorCode;
use hive_api::contract::views::{AgentPage, AgentView, One, RunPage, SessionView};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::spine::Hosting;
use serde::de::DeserializeOwned;

use crate::cli::code::Code;
use crate::cli::look::named::{self, Not};
use crate::cli::look::{Fault, Look};
use crate::cli::out::text::printable;
use crate::cli::sessions::Names;

/// How many agents a refusal lists.
const LISTED: usize = 20;

/// The agent that `word` names, or what the command says where it names none or several.
pub fn agent(look: &Look<'_>, word: &str) -> Result<AgentView, Not> {
    if let Ok(agent) = word.parse::<AgentId>() {
        if let Some(agent) = of_id(look, agent)? {
            return Ok(agent);
        }
        let session = word.parse::<SessionId>().ok();
        return of_session(look, session, word);
    }
    let mut fits = best(agents(look, ("name", word.to_owned()))?);
    if fits.is_empty() {
        for run in runs(look, word)? {
            fits.extend(agents(look, ("run", run.to_string()))?);
        }
        fits = best(fits);
    }
    match fits.len() {
        0 => match named::session(look, word) {
            Ok(session) => of_session(look, Some(session), word),
            Err(Not::Named(_, Code::NotThere)) => Err(nobody(word)),
            Err(not) => Err(not),
        },
        1 => Ok(fits.remove(0)),
        _ => Err(Not::Named(several(look, word, &fits)?, Code::Words)),
    }
}

/// The agent of `session`.
fn of_session(look: &Look<'_>, session: Option<SessionId>, word: &str) -> Result<AgentView, Not> {
    let Some(session) = session else {
        return Err(nobody(word));
    };
    let path = format!("/v1/sessions/{session}");
    let Some(view) = one::<SessionView>(look, "sessions.get", &path)? else {
        return Err(nobody(word));
    };
    of_id(look, view.session.agent)?.ok_or_else(|| nobody(word))
}

/// The agent of the id `agent`, where the daemon has it.
fn of_id(look: &Look<'_>, agent: AgentId) -> Result<Option<AgentView>, Fault> {
    one(look, "agents.get", &format!("/v1/agents/{agent}"))
}

/// One thing of the daemon, or `None` where it does not have it.
fn one<T: DeserializeOwned>(
    look: &Look<'_>,
    route: &'static str,
    path: &str,
) -> Result<Option<T>, Fault> {
    match look.get::<One<T>>(route, path, &[]) {
        Ok(read) => Ok(Some(read.typed.item)),
        Err(fault) if fault.code() == Code::NotThere => Ok(None),
        Err(fault) => Err(fault),
    }
}

/// Every agent of the list that `narrowed` narrows.
fn agents(look: &Look<'_>, narrowed: (&str, String)) -> Result<Vec<AgentView>, Fault> {
    let mut found = Vec::new();
    let mut next = None;
    loop {
        let mut params = vec![narrowed.clone(), ("limit", "1000".to_owned())];
        params.extend(next.take().map(|next| ("next", next)));
        let page = match look.get::<AgentPage>("agents.list", "/v1/agents", &params) {
            Ok(page) => page.typed,
            Err(fault) if is_no_name(&fault) => return Ok(found),
            Err(fault) => return Err(fault),
        };
        found.extend(page.items);
        match page.next {
            Some(token) => next = Some(token.as_str().to_owned()),
            None => return Ok(found),
        }
    }
}

/// The runs that are named `word`.
fn runs(look: &Look<'_>, word: &str) -> Result<Vec<RunId>, Fault> {
    let params = [("name", word.to_owned()), ("limit", "1000".to_owned())];
    match look.get::<RunPage>("runs.list", "/v1/runs", &params) {
        Ok(page) => Ok(page.typed.items.iter().map(|view| view.run.id).collect()),
        Err(fault) if is_no_name(&fault) => Ok(Vec::new()),
        Err(fault) => Err(fault),
    }
}

/// Whether the daemon refused a word that nothing can have as its name.
fn is_no_name(fault: &Fault) -> bool {
    matches!(fault, Fault::Refused { problem, .. } if problem.error == ErrorCode::BadParameter)
}

/// Those of `fits` that a person means first.
fn best(mut fits: Vec<AgentView>) -> Vec<AgentView> {
    let first: [fn(&AgentView) -> bool; 2] = [
        |view| view.agent.hosting == Hosting::OwnSession,
        |view| view.agent.end.is_none(),
    ];
    for means in first {
        if fits.iter().any(means) {
            fits.retain(means);
        }
    }
    fits
}

fn nobody(word: &str) -> Not {
    Not::Named(
        format!(
            "No agent is \"{}\". It takes the name of an agent or its id, the name of its run, or a session of it as hive sessions lists it.",
            printable(word)
        ),
        Code::NotThere,
    )
}

/// What the command says where `word` fits several agents.
fn several(look: &Look<'_>, word: &str, fits: &[AgentView]) -> Result<String, Fault> {
    let listed = &fits[..fits.len().min(LISTED)];
    let names = Names::of_runs(look, listed.iter().map(|view| view.agent.run))?;
    let mut said = format!(
        "\"{}\" fits {} agents, and none is taken. Name one by its id:",
        printable(word),
        fits.len()
    );
    for view in listed {
        said.push_str(&format!(
            "\n  {}  {} of {}",
            view.agent.id,
            printable(view.agent.name.as_str()),
            names.run_path(view.agent.run)
        ));
    }
    if fits.len() > LISTED {
        said.push_str(&format!("\n  and {} more.", fits.len() - LISTED));
    }
    Ok(said)
}
