//! The answers to a rotation by hand, to the return to a session and to what a rotation would do, beside the
//! commands of the launched sessions.
//!
//! The hub hands every command of a session to one [`Serve`] (`daemon/launching.rs`). This one takes the two
//! that carry work from session to session, and gives the others on. Under the lock of the hub it copies
//! what the views show ([`super::shown`]), and the rest is work beside the lock that ends in a command.
//!
//! A prompt that no person sent goes to the next session of the agent where this one would write a large
//! context again for it ([`Carrying::replays`]). A prompt of anybody for a session that policy ended while it
//! rested starts the next one ([`Shown::waits_for_a_word`]). What was asked is answered then with the launch of
//! that session, whose first prompt ends with the same words.
//!
//! | Route | What it does |
//! |---|---|
//! | [`ROTATE`] | rotates the agent, by the way that the person names or by that of the chart |
//! | [`CONTINUE`] | goes on with the work of a session that ended, in it or in the next generation |
//! | `rotations.get` | says what both would do now and what they would cost ([`super::view`]) |
//!
//! **A return to a session has two halves.** Where its next request costs little it goes on in its place, and that is the
//! answer of the commands of the sessions (`daemon/launched/commands/own.rs`), which starts one process on it and no
//! second one. Where that request would write a large context again, the work goes to the next session of the agent. So
//! what this one decides is which of the two, and the refusals that hold for both.

use std::sync::Arc;

use hive_api::contract::door::{Reached, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch::PromptBody;
use hive_api::contract::resource::Resource;
use hive_api::contract::rotation::{ContinueBody, RotateBody, RotationView, Way as Named};
use hive_api::contract::routes::path_value;
use hive_api::contract::views::One;
use hive_api::server::{Answer, Asking, json, problem};
use hive_core::actor::Actor;
use hive_core::id::{AgentId, SessionId};
use hive_orch::rotation::decide::{Asked, Word};
use hive_orch::rotation::settings::Settings;

use super::carry::{Carrying, refused};
use super::plan::Asks;
use super::shown::{self, Shown};
use super::view::{Priced, nothing};
use super::wish::{Goes, Wish};
use crate::daemon::parts::Serve;
use crate::daemon::served::{
    Aside, Beside, Command, Decided, Deciding, Job, Reply, Serving, Working,
};

/// The id of the route that rotates an agent.
pub const ROTATE: &str = "agents.rotate";

/// The id of the route that goes on with a session that ended.
pub const CONTINUE: &str = "sessions.continue";

/// The id of the route that sends a prompt to a session.
const PROMPT: &str = "sessions.prompt";

/// The commands of the sessions with those of rotation among them.
pub struct Steered {
    /// What answers the other commands.
    commands: Box<dyn Serve>,
    carrying: Arc<Carrying>,
    settings: Settings,
}

fn not_found(what: &str) -> Answer {
    let words = format!("There is no {what} of this id.");
    problem(&Problem::new(ErrorCode::NotFound, words), &[])
}

impl Steered {
    /// The commands that `commands` answers, and those of rotation over `carrying`.
    pub fn new(commands: Box<dyn Serve>, carrying: Arc<Carrying>, settings: Settings) -> Self {
        Self {
            commands,
            carrying,
            settings,
        }
    }

    /// What the daemon shows of a session that does not take the prompt in `body` itself: one that was ended
    /// to rotate and whose next one waits for a word, and one that would write a large context again for a
    /// prompt that nobody typed. `None` for any other prompt, which the session takes or refuses, and for what
    /// does not read, which the command of the prompt refuses.
    fn onward(
        &self,
        params: &[(&'static str, &str)],
        body: &[u8],
        serving: &Serving<'_>,
    ) -> Option<Shown> {
        let actor = serving.actor?;
        let session: SessionId = path_value(params, "session").ok()?;
        // Whether the session is open elsewhere is said of this prompt in this session alone, and goes to no next one.
        let PromptBody { text, .. } = serde_json::from_slice(body).ok()?;
        let views = serving.state.views;
        let shown = views.session(session).ok()??;
        let asked = (actor.clone(), Some(text));
        let shown = shown::of(
            views,
            (&serving.inbox.facts, serving.inbox.inbox),
            &shown,
            asked,
            self.settings.large,
        )
        .ok()??;
        let typed = matches!(actor, Actor::Person { .. });
        let dear = self.settings.on && !typed && shown.is_dear();
        (shown.waits_for_a_word() || dear).then_some(shown)
    }

    /// What a rotation or a return asks for, and the session as the daemon shows it, or the answer that refuses it at
    /// once.
    fn asked(
        &self,
        route: &str,
        params: &[(&'static str, &str)],
        body: &[u8],
        serving: &Serving<'_>,
    ) -> Result<(Wish, Shown), Answer> {
        let views = serving.state.views;
        let unread = |unread: Problem| problem(&unread, &[]);
        let bad = |bad: String| problem(&Problem::new(ErrorCode::BadParameter, bad), &[]);
        let (session, wish, words, asks) = if route == ROTATE {
            let RotateBody {
                session: was_shown,
                way,
                account,
                tier,
                text,
                unknown_events,
            } = read_body(body).map_err(unread)?;
            let agent: AgentId =
                path_value(params, "agent").map_err(|error| bad(error.to_string()))?;
            let shown = views.agent(agent).map_err(unread)?;
            let shown = shown.ok_or_else(|| not_found("agent"))?;
            let session = shown
                .current
                .ok_or_else(|| refused("The agent has had no session yet."))?;
            if was_shown.is_some_and(|was_shown| was_shown != session) {
                let words = format!(
                    "The agent goes on in the session {session} by now, and not in the one that you were shown. Nothing was done. Look at it again."
                );
                return Err(problem(
                    &Problem::new(ErrorCode::CommandConflict, words),
                    &[],
                ));
            }
            let word = way.map(|way| match way {
                Named::Handoff => Word::Handoff,
                Named::Latest => Word::Latest,
                Named::Pack => Word::Pack,
            });
            let asked = Asked {
                account: account.is_some(),
                tier: tier.is_some(),
                ..Asked::default()
            };
            let asks = Asks {
                tier,
                unknown_events,
                ..Asks::default()
            };
            (session, Wish::Rotate { word, asked }, text, asks)
        } else {
            let ContinueBody {
                text,
                unknown_events,
                closed_elsewhere,
            } = read_body(body).map_err(unread)?;
            let asks = Asks {
                tier: None,
                unknown_events,
                closed_elsewhere,
                returns: true,
            };
            let session: SessionId =
                path_value(params, "session").map_err(|error| bad(error.to_string()))?;
            (session, Wish::Continue, text, asks)
        };
        let shown = views.session(session).map_err(unread)?;
        let shown = shown.ok_or_else(|| not_found("session"))?;
        let actor = serving.actor.cloned();
        let actor = actor.ok_or_else(|| refused("A rotation says who asked for it."))?;
        let shown = shown::of(
            views,
            (&serving.inbox.facts, serving.inbox.inbox),
            &shown,
            (actor, words),
            self.settings.large,
        )
        .map_err(unread)?;
        let mut shown = shown.ok_or_else(|| {
            refused(&format!(
                "The harness gave no id for the session {session}, so it cannot be carried on."
            ))
        })?;
        shown.plan.asks = asks;
        Ok((wish, shown))
    }

    /// What a rotation of the agent of `params` would do now.
    fn view(
        &self,
        params: &[(&'static str, &str)],
        serving: &Serving<'_>,
    ) -> Result<Reply, Answer> {
        let views = serving.state.views;
        let unread = |unread: Problem| problem(&unread, &[]);
        let agent: AgentId = path_value(params, "agent").map_err(|error| {
            problem(
                &Problem::new(ErrorCode::BadParameter, error.to_string()),
                &[],
            )
        })?;
        let held = views.agent(agent).map_err(unread)?;
        let held = held.ok_or_else(|| not_found("agent"))?;
        let (cursor, at) = (serving.state.cursor.clone(), serving.state.at);
        let shown = match held.current {
            Some(session) => views.session(session).map_err(unread)?,
            None => None,
        };
        let shown = match (shown, serving.actor) {
            (Some(shown), Some(actor)) => shown::of(
                views,
                (&serving.inbox.facts, serving.inbox.inbox),
                &shown,
                (actor.clone(), None),
                self.settings.large,
            )
            .map_err(unread)?,
            _ => None,
        };
        let Some(shown) = shown else {
            let item = RotationView {
                session: held.current,
                ..nothing(agent)
            };
            return Ok(Reply::Whole(json(200, &One { cursor, at, item })));
        };
        let priced = Priced::of(serving.inbox.facts.cost, &shown, at);
        let carrying = Arc::clone(&self.carrying);
        Ok(Reply::Aside(Aside::new(move || {
            Beside::Whole(match carrying.viewed(&shown, &priced) {
                Ok(item) => json(200, &One { cursor, at, item }),
                Err(answer) => answer,
            })
        })))
    }

    /// The work of `wish`, over what is `shown`. `in_its_place` is what answers a return to a session that goes on itself,
    /// and a prompt that the session takes itself.
    fn wished(&self, wish: Wish, shown: Shown, in_its_place: Option<Reply>) -> Reply {
        let carrying = Arc::clone(&self.carrying);
        let in_its_place = match in_its_place {
            Some(Reply::Working(working)) => working,
            Some(Reply::Command(Command { job, conflict, .. })) => {
                Working::new(move || Ok(job), conflict)
            }
            Some(Reply::Whole(answer)) => Working::new(move || Err(answer), conflict()),
            Some(Reply::Aside(_) | Reply::Reading(_)) | None => {
                Working::new(|| Err(refused("The session goes on as it is.")), conflict())
            }
        };
        // The door leaves its judgement where the work of that answer asks for it.
        let Working {
            work,
            judged,
            conflict,
        } = in_its_place;
        let goes = move || match carrying.wished(wish, shown)? {
            Goes::InItsPlace => work(),
            Goes::By(job) => Ok(job),
        };
        Reply::Working(Working {
            work: Box::new(goes),
            judged,
            conflict,
        })
    }
}

/// The job that rotates by `job`, or sends the prompt by `sends` where that refuses, as where the session went on
/// meanwhile.
fn onward_or(job: Job, sends: Job) -> Job {
    Box::new(move |deciding: &mut dyn Deciding| match job(deciding)? {
        Decided::Refused(_) => sends(deciding),
        recorded @ Decided::Recorded { .. } => Ok(recorded),
    })
}

/// `409 command_conflict`.
fn conflict() -> Answer {
    let words = "The id of the command was sent before with another path or body.";
    problem(&Problem::new(ErrorCode::CommandConflict, words), &[])
}

impl Serve for Steered {
    /// The commands of the sessions are of a resource that the server of phase 1 serves, so what answers them
    /// names none.
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Rotations]
    }

    /// Nothing rotates while the setting steer is off.
    fn stands(&self, steer: bool) -> bool {
        steer && self.commands.stands(steer)
    }

    /// What a rotation would do is no word of a conversation. Of any other route the commands of the sessions say it.
    fn the_persons(&self, route: &str) -> bool {
        self.commands.the_persons(route)
    }

    /// Who asks for a rotation is the actor of the request. Of any other route the commands of the sessions say it.
    fn asks_sender(&self, route: &str) -> bool {
        self.commands.asks_sender(route)
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        if let Reached::Credential { route, params, .. } = asking.passed.clone().reach()
            && [ROTATE, CONTINUE].contains(&route.id)
        {
            return match self.asked(route.id, &params, asking.body, serving) {
                Ok((wish, shown)) => {
                    let returns = route.id == CONTINUE;
                    let in_its_place = returns.then(|| self.commands.answer(asking, serving));
                    self.wished(wish, shown, in_its_place)
                }
                Err(answer) => Reply::Whole(answer),
            };
        }
        if let Reached::Credential { route, params, .. } = asking.passed.clone().reach()
            && route.resource == Resource::Rotations
        {
            return self.view(&params, serving).unwrap_or_else(Reply::Whole);
        }
        let onward = match asking.passed.clone().reach() {
            Reached::Credential { route, params, .. } if route.id == PROMPT => {
                self.onward(&params, asking.body, serving)
            }
            _ => None,
        };
        if let Some(shown) = onward.as_ref()
            && shown.waits_for_a_word()
        {
            let in_its_place = self.commands.answer(asking, serving);
            return self.wished(Wish::Prompt, shown.clone(), Some(in_its_place));
        }
        match (self.commands.answer(asking, serving), onward) {
            (Reply::Command(prompt), Some(shown)) => {
                let (carrying, settings) = (Arc::clone(&self.carrying), self.settings);
                let Command { job, conflict, .. } = prompt;
                let onward = move || {
                    Ok(match carrying.replays(&settings, shown) {
                        Ok(Some(rotates)) => onward_or(rotates, job),
                        // What stands in the way of a rotation keeps no prompt from its session.
                        Ok(None) | Err(_) => job,
                    })
                };
                Reply::Working(Working::new(onward, conflict))
            }
            (answered, _) => answered,
        }
    }
}

#[cfg(test)]
mod tests;
