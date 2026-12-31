//! The word of the person that a session is over, `POST /daemon/over`.
//!
//! Hive sees the end of a session by the process of its harness, or by the hook with which the harness says it. Of a
//! session that ran without the hooks of Hive it knows neither, nor of one that ended while no daemon ran and whose
//! hooks named no process. Such a session counts as one that runs until its transcript was silent for an hour
//! (`quiet.rs`). Where the importer reads no transcript of it, that is a day after its last event, and after a start of
//! the daemon an hour after it at the earliest (`unseen.rs`). Until then any request may come from it, so nothing starts a session, sets a budget that may hold it or turns
//! steer on (`inbox/sender.rs`). The person knows better, and says so.
//!
//! One whose last sign of life lies before the start of the machine holds up no launch and no budget, as nothing of it
//! runs, and the turn of steer on all the same. The list names beside its sessions those that hold up a launch ([`Listed`]).
//!
//! # What is written
//!
//! `session.ended` with the cause `stopped` and the person as its actor, in the run and under the agent of the
//! session. So the log says who said it. `lost` names nobody, and says that Hive presumed it.
//!
//! The end has the time of the last sign of life of the session, as a loss has ([`Tree::lost_at`]), and not that at which
//! it was said, which its id holds. So the silence before the word counts as no work of the session. Every event of after that
//! sign by which the session goes on takes the end back, as with every end: the hook that a harness fires right behind the word,
//! whatever the system says of its time, and also a line of its transcript from before the word that is read late. Whoever was
//! wrong about it finds the session among those that run again. Where the clock of the harness runs ahead, the sign lies after
//! the word, and so does the end: one of before it would end nothing.
//!
//! # Of which session
//!
//! Of one that the log holds the start of and no end of, but not
//!
//! - of one that Hive launched: it knows how that one ends, and `hive steer stop` ends it. An end `stopped` that names the
//!   person is the record of that command there, by which a later start of the daemon looks for the harness and ends it
//!   (`launched/part.rs`). So the word is not taken either where such a session ended and somebody took it up again by hand, in a
//!   harness that Hive sees no end of. The refusal says what helps then;
//! - of one whose process Hive knows, or where the system does not tell of it ([`Watched::may_run`]);
//! - of one that waits for its folder (`waits.rs`): the log does not hold yet what it did last, or nothing of it at all.
//!
//! The job of the writer judges it, by what stands then.
//!
//! # Whose word it is
//!
//! The person's alone, from a terminal: the path takes the token of `api.json` and no credential of a page
//! (`paths.rs`). The session that it is about may be the one that asks, and nobody knows its process. So the request is
//! judged as one whose answer depends on its sender ([`Hub::sender`]): it is the person's only where nothing above its
//! process is a harness, whether Hive knows a session there or not, and where its environment names none. That is
//! narrower than for a launch. The sessions of which no process is known are left out of that question, since they are
//! what it is about.
//!
//! **What that costs.** While a session of which no process is known counts as one that runs, a launch is refused whoever sends
//! it. This word is judged by its sender alone. So the judgement of the sender is all that stands between such a session and a
//! launch: what passes it says the word, also of its own session, and launches then. It is a guard and no wall. What it does not
//! see stands in `inbox/sender.rs` (Who sent it), and for the person in `docs/concepts/needs-you.md` (Whose an answer is).
//!
//! It comes after every hook that the spool holds: one of them may name the process.
//!
//! # The list
//!
//! `GET /daemon/over` lists the sessions that the word would be taken of, each with its project, its folder as the log
//! names it and its last sign of life ([`Silent`]), for whoever holds the token. The command asks the person by it. Right after a
//! start the daemon may not have read yet what the harness keeps of its processes, and then it says so beside the list
//! ([`Silents::learns`]): each of them may be one whose process it knows a moment later. The word is taken of them all the same,
//! since a daemon whose importer reads nothing would else take it of none.

use std::collections::BTreeSet;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::routes::Method;
use hive_api::server::{self, Answer};
use hive_core::actor::Actor;
use hive_core::clock::draw;
use hive_core::event::session::Ended;
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{ProjectId, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{Reader, Store, StoreError};
use hive_store::projections::tree::Tree;
use serde::{Deserialize, Serialize};

use super::let_go::let_go;
use super::{
    Appends, Arc, Hub, Origin, PoisonError, Served, Took, UNASKED, Viewing, end_of, inboxed, lock,
    not_written, tree_of,
};
use crate::daemon::inbox::sender::{self, Goes, Learns, LetGo};
use crate::daemon::watch::Watched;

/// The body of `POST /daemon/over`, by which the person says that this session is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Over {
    /// The session.
    pub session: SessionId,
}

/// The answer to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Ends {
    /// The session.
    pub session: SessionId,
    /// The event that says so.
    pub event: EventId,
}

/// A session of which nobody knows whether it runs.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Silent {
    /// The session.
    pub session: SessionId,
    /// Its project.
    pub project: ProjectId,
    /// Its folder, as the log names it: `None` where the log does not say it, or where nobody can say now whether it
    /// holds a value of the vault.
    pub folder: Option<String>,
    /// Its last sign of life.
    pub last: Timestamp,
}

/// The answer to `GET /daemon/over`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Silents {
    /// The time of the daemon.
    pub now: Timestamp,
    /// Whether the daemon still learns which sessions run, so that it may know the process of each of these soon.
    pub learns: bool,
    /// The sessions that the person may say it of, the one that is silent for the longest time first.
    pub sessions: Vec<Silent>,
}

/// The answer to `GET /daemon/over` whole: the sessions, and which of them hold up a launch.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Listed {
    /// The sessions that the person may say it of.
    #[serde(flatten)]
    pub silents: Silents,
    /// Those of them for which a launch is refused, and not the turn of steer on alone. `None` of a daemon of an older
    /// build, which does not say it.
    #[serde(default)]
    pub hold_a_launch: Option<Vec<SessionId>>,
}

/// Why the word is not taken of a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum NotOver {
    /// The log holds no start of it.
    Nowhere,
    /// It ended.
    Ended,
    /// Hive launched it.
    Launched,
    /// Hive knows its process, this one where it can name it.
    Runs(Option<u32>),
    /// It waits for its folder.
    Waits,
}

impl NotOver {
    fn refuses(self, session: SessionId) -> Problem {
        let (code, says) = match self {
            Self::Nowhere => (
                ErrorCode::NotFound,
                format!("The log holds no session {session}."),
            ),
            Self::Ended => (
                ErrorCode::CommandRefused,
                format!("The session {session} ended already, so there is nothing to say of it."),
            ),
            Self::Launched => (
                ErrorCode::CommandRefused,
                format!(
                    "Hive launched the session {session}, and of such a one this is not said. hive steer stop ends it where Hive still holds it. Where it was taken up again by hand since, end it there. Where it is open nowhere any more, take it up once more and end it, so that its harness says the end."
                ),
            ),
            Self::Runs(process) => {
                let process =
                    process.map_or("a process".to_owned(), |id| format!("the process {id}"));
                (
                    ErrorCode::CommandRefused,
                    format!(
                        "Hive knows {process} for the session {session}. Where it runs still, end the session there: Hive sees within about two minutes that the process ended."
                    ),
                )
            }
            Self::Waits => (
                ErrorCode::CommandRefused,
                format!(
                    "What Hive heard last of the session {session} waits for its folder, which gives no answer. Hive finds out what became of the session once that folder answers."
                ),
            ),
        };
        Problem::new(code, says)
    }
}

/// Whether the person may say of `session` that it is over, by the log in `tree` and by what `watch` knows of its process.
fn judged(tree: &Tree, watch: &Watched, session: SessionId) -> Result<(), NotOver> {
    if tree.run_and_agent(session).is_none() {
        return Err(NotOver::Nowhere);
    }
    if end_of(tree, session).is_some() {
        return Err(NotOver::Ended);
    }
    if tree.launched(session) {
        return Err(NotOver::Launched);
    }
    watch
        .may_run(session)
        .map_or(Ok(()), |process| Err(NotOver::Runs(process)))
}

impl<S: Store> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// The answer to a request on the path of this module, which passed the door with the token of `api.json`.
    pub(super) fn over(
        &mut self,
        method: &str,
        query: &str,
        body: &[u8],
        origin: Origin<'_>,
    ) -> Served {
        let refused = |code, says: &str| {
            let problem = Problem::new(code, says);
            Served::Whole(server::problem(&problem, &[]))
        };
        if !query.is_empty() {
            return refused(ErrorCode::BadParameter, "This path takes no query.");
        }
        // The door takes no method but these two.
        if method == Method::Get.name() {
            if !body.is_empty() {
                return refused(ErrorCode::BadBody, "The list takes no body.");
            }
            return Served::Whole(server::json(200, &self.listed()));
        }
        let Ok(Over { session }) = serde_json::from_slice(body) else {
            let says = "The session is named with {\"session\":\"<id>\"}.";
            return refused(ErrorCode::BadBody, says);
        };
        let sender = match origin {
            Origin::Posted(.., sender) => sender,
            Origin::Spooled(..) | Origin::Waited(..) => &UNASKED,
        };
        if let Some(problem) = sender::over_refuses(sender) {
            return Served::Whole(server::problem(&problem, &[]));
        }
        if self.waiting_live().contains_key(&session) {
            let problem = NotOver::Waits.refuses(session);
            return Served::Whole(server::problem(&problem, &[]));
        }
        match self.hand_off(self.says_over(session)) {
            Ok(waiting) => Served::Waits(waiting),
            Err(not) => Served::Whole(not_written(&not)),
        }
    }

    /// The job that writes the end of `session`, where the word is taken of it.
    fn says_over(
        &self,
        session: SessionId,
    ) -> impl FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send + 'static {
        let taking = self.taking(None);
        let declarations = Arc::clone(&self.declarations);
        let (ingest, viewed) = (self.ingest, Arc::clone(&self.viewed));
        let (node, person) = (self.installation.node, self.installation.person);
        let (inbox, watch) = (self.inbox(), Arc::clone(&self.watch));
        move |writer: &mut S, view: Viewing<S>| {
            let around = taking.around(declarations.as_ref());
            let mut viewed = viewed.lock().unwrap_or_else(PoisonError::into_inner);
            viewed.catch_up(writer, view)?;
            // Here and not before the job: an event of it or a hook that names its process may come until then.
            if let Err(not) = judged(&viewed.tree, &lock(&watch), session) {
                return Ok(Took::Over(session, Err(not)));
            }
            let tree = &viewed.tree;
            let (Some((run, agent)), Some(at)) =
                (tree.run_and_agent(session), tree.lost_at(session))
            else {
                return Ok(Took::Over(session, Err(NotOver::Nowhere)));
            };
            let drawn = draw(around.clock, around.entropy).map_err(StoreError::new)?;
            let event = Event::new(EventFields {
                id: drawn.id(EventId::new),
                at,
                node,
                source: Source::Hive,
                run: Some(run),
                agent: Some(agent),
                session: Some(session),
                turn: None,
                actor: Some(Actor::Person { person }),
                data: Data::SessionEnded(Ended {
                    cause: EndCause::Stopped {},
                    harness_id: None,
                }),
            });
            let event = event.map_err(StoreError::new)?;
            let text = serde_json::to_string(&event).map_err(StoreError::new)?;
            Appends::new(writer, &taking.through).append(vec![text])?;
            viewed.catch_up(writer, view)?;
            // An end takes the cause of an item of its session away (`inbox.rs`).
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &[]), None),
            )?;
            Ok(Took::Over(session, Ok(event.id)))
        }
    }

    /// The answer to the word once its job is kept.
    pub(super) fn answer_over(session: SessionId, took: Result<EventId, NotOver>) -> Answer {
        match took {
            Ok(event) => server::json(200, &Ends { session, event }),
            Err(not) => server::problem(&not.refuses(session), &[]),
        }
    }

    /// The sessions that the person may say it of, and which of them hold up a launch.
    fn listed(&self) -> Listed {
        let may_have_sent: BTreeSet<SessionId> = self.may_have_sent_it().into_iter().collect();
        let silents = self.silent();
        let named = silents.sessions.iter().map(|one| one.session);
        let hold_a_launch = named.filter(|one| may_have_sent.contains(one)).collect();
        Listed {
            silents,
            hold_a_launch: Some(hold_a_launch),
        }
    }

    /// Those of `sessions` that Hive launched and of which nothing runs that it holds, by their files, and no process that it knows. The person may not say it of
    /// one. Its end stood in the log and was lost there, and then the tick of the ends ends it (`let_go.rs`), or the home
    /// lost what it kept of it. Or it ended by itself since the daemon started: the part holds such a one in its memory until the
    /// next start, which ends it. There is none while nobody says what Hive holds, as before the part of the launches runs.
    pub(super) fn launched_and_let_go(&self, sessions: &[SessionId]) -> Vec<LetGo> {
        let Some(launches) = self.launches.now() else {
            return Vec::new();
        };
        let beginning = launches.beginning();
        let Some(held) = launches.held() else {
            return Vec::new();
        };
        let is_held = |one: &SessionId| beginning.contains_key(one) || held.contains(one);
        let unheld: Vec<SessionId> = {
            let followers = self.projections();
            let (tree, watch) = (tree_of(&followers), lock(&self.watch));
            (sessions.iter().copied())
                .filter(|one| judged(tree, &watch, *one) == Err(NotOver::Launched))
                .filter(|one| watch.may_run(*one).is_none() && !is_held(one))
                .collect()
        };
        let let_go = let_go(&*launches, unheld.iter().copied());
        let in_memory = launches.holds().unwrap_or_default();
        let shown = |session| LetGo {
            session,
            goes: if let_go.contains(&session) {
                Goes::ByItself
            } else if in_memory.contains(&session) {
                Goes::AtTheNextStart
            } else {
                Goes::Never
            },
        };
        unheld.into_iter().map(shown).collect()
    }

    /// The sessions that the person may say it of.
    pub(super) fn silent(&self) -> Silents {
        let waiting = self.waiting_live();
        let (live, through) = (self.live(), self.through());
        let followers = self.projections();
        let (tree, watch) = (tree_of(&followers), lock(&self.watch));
        let shown = |session: SessionId| {
            let (run, agent) = tree.run_and_agent(session)?;
            let record = (tree.sessions(agent).into_iter()).find(|record| record.id == session)?;
            let place = tree.place(record.placement.workspace());
            Some(Silent {
                session,
                project: tree.run(run)?.project,
                folder: place.and_then(|place| through.named(&place.folder)),
                last: tree.lost_at(session)?,
            })
        };
        let mut sessions: Vec<Silent> = (live.into_iter())
            .filter(|session| !waiting.contains_key(session))
            .filter(|session| judged(tree, &watch, *session).is_ok())
            .filter_map(shown)
            .collect();
        sessions.sort_by_key(|one| (one.last, one.session));
        Silents {
            now: self.clock.now(),
            learns: self.learns() == Learns::Soon,
            sessions,
        }
    }
}
