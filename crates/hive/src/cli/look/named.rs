//! The session that a person names: by its id, by what the surfaces show of its id, by the name of its
//! run, or by the id that the harness gave it.
//!
//! `hive sessions` and the web UI show the last characters of an id ([`shown`]), and `hive events` the
//! first. A list names the run of a session, `session-7c1e2f3a` for one that the person started by hand.
//! So a word names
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

use super::{Fault, Look};
use crate::cli::code::Code;
use crate::cli::events::second;
use crate::cli::out::text::printable;
use crate::cli::sessions::state;
use crate::cli::words::Call;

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

impl Not {
    /// Says on the standard error of `call` why no session is taken, and gives the code.
    pub fn said(self, call: &mut Call<'_, '_>) -> Code {
        match self {
            Self::Named(said, code) => {
                let _ = writeln!(call.errors, "{}: {said}", call.command());
                code
            }
            Self::Asked(fault) => call.fault(&fault),
        }
    }
}

impl From<Fault> for Not {
    fn from(fault: Fault) -> Self {
        Self::Asked(fault)
    }
}

/// The last characters of the id of a session, as `hive sessions` and the web UI show it: `9c41be07`.
pub fn shown(session: SessionId) -> String {
    let id = session.to_string();
    id[id.len() - LEAST..].to_owned()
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
                "No session is \"{}\". It takes the id of a session or its last {LEAST} characters, as hive sessions lists them, or the name of its run.",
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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::cli::look::fake::{self, Fake, ran};

    /// The id of the session `n` of these tests: they differ at both ends.
    fn id_of(n: u16) -> String {
        let last = 0xa000_0000 + u32::from(n);
        format!("{n:08x}-8f9b-7000-8203-0405{last:08x}")
    }

    /// A page of the sessions `(n, run, state)`. The harness calls the session `n` `harness-n`.
    fn sessions(of: &[(u16, u16, &str)]) -> Value {
        let views = of.iter().map(|(n, run, state)| {
            let mut view = fake::session(*n, (*run, 700 + *n), state, None, None);
            view["session"]["id"] = json!(id_of(*n));
            view["session"]["harness_id"] = json!(format!("harness-{n}"));
            view
        });
        fake::page(views.collect())
    }

    /// A daemon that holds `of`, the newest first, and whose run 12 has a name.
    fn holding(of: &[(u16, u16, &str)]) -> Fake {
        let run = fake::run_view(12, "session-of-two", "shop", 5, (0, 0), 1, 0, None);
        Fake::new()
            .with("/v1/sessions", sessions(of))
            .with("/v1/runs?name=session-of-two&", fake::page(json!([run])))
            .with("/v1/events", fake::page(json!([])))
    }

    /// The session whose events `hive events --session <word>` asks `api` for.
    fn asked_for(api: &Fake, word: &str) -> Option<String> {
        let before = api.asked().len();
        let (code, _, errors) = ran(api, &["events", "--session", word]);
        assert_eq!(code, Code::Done, "{word}: {errors}");
        api.asked()[before..]
            .iter()
            .find_map(|target| target.strip_prefix("/v1/events?session="))
            .map(|rest| rest.split('&').next().unwrap_or(rest).to_owned())
    }

    /// What is said of `word`, with the code, and that no events are asked for.
    fn refused(api: &Fake, word: &str) -> (Code, String) {
        let (code, text, errors) = ran(api, &["events", "--session", word]);
        assert_eq!(text, "", "{word}");
        let asked = api.asked();
        assert!(!asked.iter().any(|target| target.starts_with("/v1/events")));
        (code, errors)
    }

    #[test]
    fn a_session_is_named_by_what_the_surfaces_show_of_it() {
        let api = holding(&[(3, 11, "running"), (2, 12, "idle"), (1, 13, "ended")]);
        let second = id_of(2);
        let listed = shown(second.parse().expect("an id"));
        assert_eq!(listed, second[28..]);
        for word in [
            second.as_str(),
            &listed,
            &second[20..],
            &second[..8],
            &second[..23],
            &listed.to_ascii_uppercase(),
            "session-of-two",
            "harness-2",
        ] {
            assert_eq!(asked_for(&api, word).as_ref(), Some(&second), "{word}");
        }
        // One that is named whole is asked for as it is, and no list is.
        let api = holding(&[]);
        assert_eq!(asked_for(&api, &second), Some(second));
        let lists = ["/v1/sessions", "/v1/runs"];
        assert!(
            !api.asked()
                .iter()
                .any(|target| lists.iter().any(|list| target.starts_with(list)))
        );
    }

    #[test]
    fn a_word_that_names_no_session_is_said_in_one_line_about_that_word() {
        let api = holding(&[(3, 11, "running"), (2, 14, "idle")]);
        let second = id_of(2);
        for word in [
            &second[29..],
            &second[..7],
            "8f9b-7000-8203",
            "session-of-two",
            "harness",
            "a word\u{1b}[2J",
        ] {
            let said = format!(
                "hive events: No session is \"{}\". It takes the id of a session or its last 8 characters, as hive sessions lists them, or the name of its run.\n",
                printable(word)
            );
            assert_eq!(refused(&api, word), (Code::NotThere, said));
        }
        // A word that no run can have as its name names none, and any other refusal is the daemon's.
        for (status, error, want) in [
            (400, "bad_parameter", Code::NotThere),
            (500, "internal", Code::Failed),
        ] {
            let api = holding(&[(3, 11, "running")]).refusing("/v1/runs", status, error);
            assert_eq!(refused(&api, "a b").0, want, "{error}");
        }
    }

    #[test]
    fn a_word_that_fits_several_sessions_lists_them_and_takes_none() {
        let api = holding(&[(3, 12, "running"), (2, 12, "ended"), (1, 13, "ended")]);
        let (code, errors) = refused(&api, "session-of-two");
        assert_eq!(code, Code::Words);
        let lines: Vec<&str> = errors.lines().collect();
        assert_eq!(
            lines[0],
            "hive events: \"session-of-two\" fits 2 sessions, and none is taken. Name one by its id:"
        );
        assert_eq!(lines.len(), 3, "{errors}");
        for (line, n, state) in [(lines[1], 3, "running"), (lines[2], 2, "ended")] {
            let want = format!("  {}  g1, {state} since 20", id_of(n));
            assert!(line.starts_with(&want), "{line}");
        }
        let many: Vec<_> = (0..25).map(|n| (n, 12, "ended")).collect();
        let (_, errors) = refused(&holding(&many), "session-of-two");
        assert_eq!(errors.lines().count(), LISTED + 2, "{errors}");
        assert!(errors.ends_with("\n  and 5 more.\n"), "{errors}");
    }

    /// A home may hold more sessions than a page, and one that fits on a later page fits as well.
    #[test]
    fn every_page_of_the_sessions_is_looked_through() {
        let mut first = sessions(&[(3, 12, "ended")]);
        first["next"] = json!("page-2");
        let api = holding(&[]).with("/v1/sessions?limit=1000", first).with(
            "/v1/sessions?limit=1000&next=page-2",
            sessions(&[(2, 12, "ended")]),
        );
        for n in [3, 2] {
            assert_eq!(asked_for(&api, &id_of(n)[28..]), Some(id_of(n)));
        }
    }
}
