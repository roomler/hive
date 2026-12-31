//! The cockpit's page, made of the answers of a look.
//!
//! What `hive status` and `hive tree` show, the cockpit shows on its first screen: the head, the
//! items that need the person, the runs and their cards, the limits and today. The terminal
//! cockpit (B16) makes those figures from what its loader kept of the answers
//! (`hive_tui::load::Loaded`) into one page (`hive_tui::page::Page`), and the command line makes
//! the same page of its own answers, so that a figure, a name and a state read alike on both:
//!
//! - [`Recorder`] lets the cockpit's loader ask through the look, and keeps each answer as the
//!   daemon gave it, for `--json`;
//! - [`answered`] is a loaded page with no answer in it but the installation, which a command
//!   fills with the answers that it asked;
//! - [`page`] is the page of the answers at their own time: the command line reads no clock for
//!   a figure;
//! - [`above`] is what stands above the items that need the person: what the cockpit says of the sanitizer,
//!   and how many events of the log are lost, with how many of these are said [`apart`].

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use hive_api::contract::cost::{CostAmounts, CostTable};
use hive_api::contract::cursor::Cursor;
use hive_api::contract::routes::{Method, ROUTES};
use hive_api::contract::unknown_events::UnknownEvents;
use hive_api::contract::views::{Installation, One};
use hive_core::time::Timestamp;
use hive_tui::load::{self, Asked, Loaded, More, Stamp};
use hive_tui::page::zone::Zone;
use hive_tui::page::{CardState, Page, RunRow, RunState, words};
use serde_json::Value;

use super::{Fault, Look};
use crate::cli::out::text::{WIDTH, printable};
use crate::cli::out::{Mark, Style, figure};
use crate::cli::router::report::wrap;
use crate::daemon::placing::lost::{Told, only_hidden};
use crate::enforce::launch::lost;

/// The most secrets to rotate that are named. The text says how many more there are, and `hive status --json`
/// holds those that the daemon names.
const ROTATE_NAMED: usize = 3;

/// What a lost event of the log holds up, as the other surfaces say it. That a worker is asked about where the router
/// holds workers stands in the log of the daemon and in `docs/concepts/storage.md`, as the installation does not say
/// whether it does.
const MEANWHILE: &str = "Meanwhile Hive starts nothing on its own, and a launch needs your yes.";

/// What a list of what needs the person says where the daemon does not serve the inbox: an item may wait of which it knows
/// nothing, so nobody can say that nothing else does.
pub const NO_INBOX: &str = "The daemon gives no inbox now, as while steer is off, so an item may wait that is not shown here.";

/// The id of the route of `GET <target>`, as `runs.tree` for `/v1/runs/<id>/tree?a=b`, or
/// `the API` where no route of the contract has its path.
pub fn route_of(target: &str) -> &'static str {
    let path = target.split('?').next().unwrap_or(target);
    let given: Vec<&str> = path.split('/').collect();
    ROUTES
        .iter()
        .filter(|route| route.method == Method::Get)
        .find(|route| {
            let parts: Vec<&str> = route.path.split('/').collect();
            parts.len() == given.len()
                && parts
                    .iter()
                    .zip(&given)
                    .all(|(part, word)| part.starts_with('{') || part == word)
        })
        .map_or("the API", |route| route.id)
}

/// One answer that the loader asked for: its route, its target, and its body as the daemon gave
/// it.
#[derive(Clone, Debug)]
pub struct Recorded {
    /// The route, as `runs.list`.
    pub route: &'static str,
    /// The target, `/v1/runs?ended=false`.
    pub target: String,
    /// The body.
    pub raw: Value,
}

/// The cockpit's loader's way to ask, through a look. The installation is the one that the look
/// read first, and is not asked again. Every other answer is asked as the look asks, kept in the
/// order asked, and given to the loader. The first fault is kept, so that the command ends with
/// its code and its sentence.
pub struct Recorder<'l, 'a> {
    look: &'l Look<'a>,
    /// The answers, in the order asked.
    pub answers: Vec<Recorded>,
    /// The first fault, where an ask failed.
    pub fault: Option<Fault>,
}

impl<'l, 'a> Recorder<'l, 'a> {
    /// A recorder that asks through `look`.
    pub fn new(look: &'l Look<'a>) -> Self {
        Self {
            look,
            answers: Vec::new(),
            fault: None,
        }
    }

    /// The fault of a load that failed: the fault of the ask that failed, or else an answer that
    /// did not read as the loader reads it, which is the last one asked.
    pub fn fault(&mut self) -> Fault {
        if let Some(fault) = self.fault.take() {
            return fault;
        }
        let route = self.answers.last().map_or("the API", |answer| answer.route);
        Fault::Unread {
            route,
            newer: self.look.is_newer(),
        }
    }
}

impl load::Api for Recorder<'_, '_> {
    fn get(&mut self, target: &str) -> Result<Vec<u8>, Asked> {
        let route = route_of(target);
        let raw = if route == "installation.get" {
            Ok(self.look.installation.raw.clone())
        } else {
            self.look.ask(route, target)
        };
        match raw {
            Ok(raw) => {
                let body = raw.to_string().into_bytes();
                self.answers.push(Recorded {
                    route,
                    target: target.to_owned(),
                    raw,
                });
                Ok(body)
            }
            Err(fault) => {
                let said = Asked::Broken(fault.sentence());
                self.fault.get_or_insert(fault);
                Err(said)
            }
        }
    }
}

/// A loaded page that holds the installation and no other answer, as of `cursor` and `at`: the
/// day is that of `at` in the zone of the installation, and every list is empty.
pub fn answered(installation: &Installation, cursor: &Cursor, at: Timestamp) -> Loaded {
    let zone = Zone::or_utc(&installation.zone);
    Loaded {
        cursor: cursor.clone(),
        at,
        lists: Stamp {
            cursor: cursor.clone(),
            at,
        },
        installation: installation.clone(),
        day: zone.day(at),
        nodes: Vec::new(),
        projects: Vec::new(),
        narrowed: None,
        needs_you: Vec::new(),
        live: Vec::new(),
        ended_today: Vec::new(),
        trees: BTreeMap::new(),
        accounts: Vec::new(),
        today: CostTable {
            cursor: cursor.clone(),
            at,
            narrowed: None,
            zone: installation.zone.clone(),
            by: Vec::new(),
            rows: Vec::new(),
            total: CostAmounts::default(),
        },
        uses: None,
        more: More::default(),
    }
}

/// The cockpit's page of `loaded` at the time of its newest answer, in the zone of its
/// installation.
pub fn page(loaded: &Loaded) -> Page {
    Page::of(loaded, loaded.at, &Zone::or_utc(&loaded.installation.zone))
}

/// How many of the events that an installation counts as lost are none that is lost, or are lost for good.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Apart {
    /// Those that a damaged index only hides.
    pub hidden: u64,
    /// The indexes among them, of which nothing says whether an event is lost with one.
    pub indexes: u64,
    /// Those that nobody can accept, since the list does not name them ([`Told::nameless`]).
    pub nameless: u64,
}

impl Apart {
    /// What is said of these events, of which the installation counts `events`.
    pub fn said(self, events: NonZeroU32) -> String {
        let told = Told::new(events.into(), self.indexes).lacking(self.nameless);
        let hidden = only_hidden(told, self.hidden);
        let hidden = hidden
            .map(|hidden| format!(" {hidden}"))
            .unwrap_or_default();
        format!("{}{hidden}", lost(told.into()))
    }
}

/// How many of the events that the installation of `look` counts as lost are not, or cannot be accepted, by the list of these
/// events. The list is read only where some are counted. Where it does not answer, none is said to be apart, and the number
/// stands as the installation gives it.
pub fn apart(look: &Look<'_>) -> Apart {
    if look.installation.typed.unknown_events.is_none() {
        return Apart::default();
    }
    look.get::<One<UnknownEvents>>("unknown-events.list", "/v1/unknown-events", &[])
        .map_or(Apart::default(), |list| {
            let list = list.typed.item;
            let hidden = list.hidden.get();
            Apart {
                hidden,
                indexes: list.indexes.len().try_into().unwrap_or(u64::MAX),
                nameless: list.unlisted.get().saturating_sub(hidden),
            }
        })
}

/// What stands above the items that need the person: what the sanitizer cannot do at `at`, and below it the
/// first of the secrets to rotate, by their handles, both in the words of the cockpit ([`words`]), and then how
/// many events of the log are lost, in the words of the question about a launch, with those that are not said `apart`.
/// Each is whole, in lines of at most [`WIDTH`] columns that are marked as an alarm. It is empty where the
/// installation says nothing of them.
pub fn above(installation: &Installation, apart: Apart, at: Timestamp, style: Style) -> String {
    let state = installation.sanitizer.as_ref();
    let closed = state
        .map(|state| words::sanitizer(state, at))
        .unwrap_or_default();
    let rotate = state.and_then(|state| {
        let secrets = state.rotate.as_ref()?;
        let first = secrets.first.iter().take(ROTATE_NAMED);
        let named: Vec<String> = first.map(|one| one.handle.as_str().to_owned()).collect();
        words::rotate(secrets, &named)
    });
    let events = installation.unknown_events;
    let events = events.map(|events| format!("{} {MEANWHILE}", apart.said(events)));
    let mut text = String::new();
    for said in closed.iter().chain(&rotate).chain(&events) {
        for line in wrap(&printable(said), WIDTH - 1) {
            text.push_str(&format!(" {}\n", style.marked(Mark::Alarm, &line)));
        }
    }
    text
}

/// What a run's state reads as, in the words of the cockpit with its times in `zone`
/// ([`figure::run_state_in`]): `quiet since 14:02, closes 15:02` for a run started by hand whose
/// sessions all ended. And its mark: a run that needs the person is marked so.
pub fn run_word(state: RunState, zone: &Zone) -> (String, Option<Mark>) {
    (figure::run_state_in(zone, state), run_mark(state))
}

/// What the row of a run on the cockpit's page says of its state, in the words that the page made
/// in the zone of the installation ([`RunRow::words`]), and its mark as [`run_word`] gives it.
pub fn row_word(row: &RunRow) -> (String, Option<Mark>) {
    (row.words.clone(), run_mark(row.state))
}

/// The mark of a run's state: a run that needs the person is marked so.
fn run_mark(state: RunState) -> Option<Mark> {
    matches!(state, RunState::NeedsYou(_)).then_some(Mark::NeedsYou)
}

/// What a card's state reads as, in the words of the cockpit ([`figure::card_state`]), and its
/// mark: a card that waits for the person, and one whose session was lost, are marked so.
pub fn card_word(state: &CardState) -> (String, Option<Mark>) {
    let mark = match state {
        CardState::Waiting(_) => Some(Mark::Waiting),
        CardState::Lost => Some(Mark::Warn),
        _ => None,
    };
    (figure::card_state(state), mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_names_its_route() {
        for (target, route) in [
            ("/v1/installation", "installation.get"),
            ("/v1/runs?ended=false&project=a", "runs.list"),
            (
                "/v1/runs/019af463-8f9b-7001-8203-040506070809/tree",
                "runs.tree",
            ),
            ("/v1/runs/019af463-8f9b-7001-8203-040506070809", "runs.get"),
            ("/v1/cost?from=2030-01-07&to=2030-01-07&by=tier", "cost.get"),
            ("/v1/nowhere", "the API"),
        ] {
            assert_eq!(route_of(target), route, "{target}");
        }
    }
}
