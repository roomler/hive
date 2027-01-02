//! What the daemon shows of a session, copied under the lock of the hub.
//!
//! The numbers and the names come from the views, as every answer of the API does, so a rotation is decided by
//! what the person saw, and a session that ended long ago shows as any other. What runs in a session that
//! lives no view says, and it is read from the run tree beside them ([`Inside`]). What a view does not say,
//! as the name of an account that nobody listed, the document leaves out.

use hive_api::contract::error::Problem;
use hive_api::contract::views::{SessionState, SessionView};
use hive_api::server::read::Views;
use hive_core::account::Share;
use hive_core::actor::Actor;
use hive_core::id::SessionId;
use hive_core::placement::PlacementFields;
use hive_core::spine::{AgentRole, RotationCause};
use hive_core::time::Timestamp;
use hive_orch::inbox::facts::StoreFacts;
use hive_orch::inbox::record::Inbox;
use hive_orch::rotation::read::{self, Inside};

use super::plan::{Asks, Plan};
use crate::daemon::served::Write;

/// What the daemon shows of a session at one time, as far as a rotation needs it.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The session and what its document says. The decision puts its own cause in the place of the one here.
    pub plan: Plan,
    /// What the session does, and the workers that it hosts.
    pub inside: Inside,
    /// Whether no generation of its agent came after it.
    pub latest: bool,
    /// The later session of its agent that lives, where there is one.
    pub goes_on_in: Option<SessionId>,
    /// Whether its account has room for one more turn.
    pub turn_left: bool,
    /// Whether its cache is warm.
    pub warm: bool,
    /// When its cache goes cold or went cold, where it has one.
    pub cold_at: Option<Timestamp>,
    /// The tokens of its context: 0 before its first prompt, and `None` where nothing says them.
    pub context: Option<u64>,
    /// The share of the window of its model that the context takes, where the window is known.
    pub share: Option<Share>,
    /// The tokens from which a context is large, by the settings.
    pub large: u64,
}

/// What the daemon shows of the session of `shown`, for somebody who asks as `actor` and says `words`, or
/// `None` where it does not show what a document needs: the run or the agent of the session, the harness's
/// id of it, or what runs in it while it lives.
///
/// # Errors
///
/// The problem of a view that does not read.
pub fn of(
    views: &dyn Views,
    (facts, inbox): (&StoreFacts<'_>, &Inbox),
    shown: &SessionView,
    (actor, words): (Actor, Option<String>),
    large: u64,
) -> Result<Option<Shown>, Problem> {
    let session = &shown.session;
    let (Some(run), Some(agent)) = (views.run(shown.run)?, views.agent(session.agent)?) else {
        return Ok(None);
    };
    let Some(harness_id) = session.harness_id.clone() else {
        return Ok(None);
    };
    let inside = read::inside(session.id, facts.tree, facts.activity, inbox);
    let inside = match (inside, &session.end) {
        (Some(inside), _) => inside,
        // The tree no longer holds a session that ended long ago, and nothing runs in one.
        (None, Some(_)) => Inside::NOTHING,
        (None, None) => return Ok(None),
    };
    let placement = &session.placement;
    let (tier, reference) = match &**placement {
        PlacementFields::Chosen { tier, account, .. } => (Some(*tier), account),
        PlacementFields::Observed { account, .. } => (None, account),
    };
    let role = match &agent.agent.role {
        Some(AgentRole::Role { role }) => Some(role.clone()),
        Some(AgentRole::Reported { .. }) | None => None,
    };
    let (mut account, mut turn_left) = (None, true);
    if let Some(reference) = reference {
        let accounts = views.accounts()?;
        if let Some(view) = accounts.iter().find(|view| view.reference == *reference) {
            account = view
                .account
                .as_ref()
                .map(|account| account.name.to_string());
            turn_left = view
                .limits
                .iter()
                .all(|limit| limit.used_now < Share::WHOLE);
        }
    }
    let later = agent.current.filter(|current| *current != session.id);
    let later = later.map(|later| views.session(later)).transpose()?;
    let goes_on_in = (later.flatten().map(|view| view.session)).filter(|later| later.end.is_none());
    let nodes = views.nodes(None)?;
    let node = nodes.iter().find(|view| view.node == placement.node());
    let context = shown.context.as_ref();
    Ok(Some(Shown {
        plan: Plan {
            project: shown.project,
            run: shown.run,
            run_name: run.run.name.to_string(),
            agent: session.agent,
            agent_name: agent.agent.name.to_string(),
            role,
            session: session.id,
            harness_id,
            generation: session.generation,
            node: placement.node(),
            ran: placement.clone(),
            harness: placement.harness().clone(),
            tier,
            account,
            node_name: node.and_then(|view| view.name.as_ref().map(ToString::to_string)),
            end: session.end.as_ref().map(|end| end.cause),
            cause: RotationCause::Context,
            words: words
                .map(|words| words.trim().to_owned())
                .filter(|words| !words.is_empty()),
            actor,
            asks: Asks::default(),
        },
        inside,
        latest: agent.current == Some(session.id),
        goes_on_in: goes_on_in.map(|later| later.id),
        turn_left,
        warm: shown.cache.as_ref().is_some_and(|cache| cache.warm),
        cold_at: shown.cache.as_ref().map(|cache| cache.cold_at),
        context: match (context, shown.state) {
            (Some(context), _) => Some(context.tokens.get()),
            (None, SessionState::Starting) => Some(0),
            (None, _) => None,
        },
        share: context.and_then(|context| context.share),
        large,
    }))
}

/// What the daemon shows of each of `sessions` now, for `actor`, who asks without a word. One that does not
/// show is left out.
pub fn each(writer: &dyn Write, sessions: &[SessionId], actor: &Actor, large: u64) -> Vec<Shown> {
    let mut all = Vec::new();
    // It runs under the lock of the hub, whose order of the locks knows none of this folder: it copies and takes no lock.
    writer.shows(&mut |views, facts, inbox| {
        // A look runs again where the store moved on beside it.
        all.clear();
        for session in sessions {
            if let Ok(Some(view)) = views.session(*session)
                && let Ok(Some(shown)) =
                    of(views, (facts, inbox), &view, (actor.clone(), None), large)
            {
                all.push(shown);
            }
        }
    });
    all
}

/// What runs in `session` as the run tree has it now, or `None` where the tree does not hold it.
pub fn inside(writer: &dyn Write, session: SessionId) -> Option<Inside> {
    let mut inside = None;
    // Under the lock of the hub as well, and it takes none.
    writer.shows(&mut |_, facts, inbox| {
        inside = read::inside(session, facts.tree, facts.activity, inbox);
    });
    inside
}

#[cfg(test)]
pub(super) mod tests;
