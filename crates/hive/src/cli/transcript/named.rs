//! The session that a person names: by its id, by what the surfaces show of its id, by the name of its
//! run, or by the id that the harness gave it.
//!
//! The web UI shows the last characters of an id, and `hive events` the first. A list names the run of
//! a session, `session-7c1e2f3a` for one that the person started by hand. So a word names
//!
//! - the session of that id, for which no list is asked;
//! - else each session whose id starts or ends with the word, where it is [`LEAST`] characters or longer;
//! - and each session of a run of that name, and the one that the harness knows by that id.
//!
//! One session that fits is taken. Where several fit none is, and each is listed by its whole id, so
//! that the person takes one of them: a run holds a session for each generation of its agent.

use hive_api::contract::error::ErrorCode;
use hive_api::contract::views::{RunPage, SessionPage, SessionView};
use hive_core::id::{RunId, SessionId};

use super::show::second;
use crate::cli::code::Code;
use crate::cli::look::{Fault, Look};
use crate::cli::out::text::printable;
use crate::cli::sessions::state;

/// How many characters of an id name a session at the least, as many as the surfaces show.
pub const LEAST: usize = 8;

/// How many sessions are listed where several fit.
const LISTED: usize = 20;

/// The most that a page of the daemon holds.
const PAGE: &str = "1000";

/// Why no session is taken.
pub enum Not {
    /// None fits, or several do: what is said of it, and the code that the command ends with.
    Named(String, Code),
    /// The daemon did not say which sessions there are.
    Asked(Fault),
}

impl From<Fault> for Not {
    fn from(fault: Fault) -> Self {
        Self::Asked(fault)
    }
}

/// The session that `word` names.
///
/// # Errors
///
/// Where none fits, where several do, and the fault of a question to the daemon.
pub fn session(look: &Look<'_>, word: &str) -> Result<SessionId, Not> {
    if let Ok(session) = word.parse() {
        return Ok(session);
    }
    let runs = runs_of(look, word)?;
    let mut fits = Vec::new();
    let mut next = None;
    loop {
        let mut params = vec![("limit", PAGE.to_owned())];
        params.extend(next.take().map(|next| ("next", next)));
        let page = look
            .get::<SessionPage>("sessions.list", "/v1/sessions", &params)?
            .typed;
        fits.extend(
            page.items
                .into_iter()
                .filter(|view| runs.contains(&view.run) || is_named(view, word)),
        );
        match page.next {
            Some(token) => next = Some(token.as_str().to_owned()),
            None => break,
        }
    }
    match fits.as_slice() {
        [one] => Ok(one.session.id),
        [] => Err(Not::Named(
            format!(
                "No session is \"{}\". It takes the id of a session, its last {LEAST} characters or more, or the name of its run, as hive sessions lists it.",
                printable(word)
            ),
            Code::NotThere,
        )),
        fits => Err(Not::Named(several(word, fits), Code::Words)),
    }
}

/// The runs of the name `word`, one of each project at the most.
fn runs_of(look: &Look<'_>, word: &str) -> Result<Vec<RunId>, Fault> {
    let params = [("name", word.to_owned()), ("limit", PAGE.to_owned())];
    match look.get::<RunPage>("runs.list", "/v1/runs", &params) {
        Ok(page) => Ok(page.typed.items.iter().map(|view| view.run.id).collect()),
        // What no run can be named names none.
        Err(Fault::Refused { problem, .. }) if problem.error == ErrorCode::BadParameter => {
            Ok(Vec::new())
        }
        Err(fault) => Err(fault),
    }
}

/// Whether `word` is a part of the id of the session that names it, or the harness's id of it.
fn is_named(view: &SessionView, word: &str) -> bool {
    let id = view.session.id.to_string();
    let part = word.to_ascii_lowercase();
    let of_id = part.len() >= LEAST && (id.starts_with(&part) || id.ends_with(&part));
    of_id
        || view
            .session
            .harness_id
            .as_ref()
            .is_some_and(|id| id.as_str() == word)
}

/// What is said where `word` fits each of `fits`, the newest first.
fn several(word: &str, fits: &[SessionView]) -> String {
    let mut said = format!(
        "\"{}\" fits {} sessions, and none is taken. Name one by its id:",
        printable(word),
        fits.len()
    );
    for view in fits.iter().take(LISTED) {
        said.push_str(&format!(
            "\n  {}  {}, {} since {}",
            view.session.id,
            view.session.generation,
            state(view),
            second(view.since)
        ));
    }
    if fits.len() > LISTED {
        said.push_str(&format!("\n  and {} more.", fits.len() - LISTED));
    }
    said
}
