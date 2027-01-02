//! What came of a launch that the daemon recorded, as `hive steer launch` says it after the yes (`launch.rs`).
//!
//! The question names the tier as the files give it, and a budget may have lowered it since. The daemon answers
//! a launch once it is recorded and starts the session after that, so its answer says neither. Both stand in the
//! log, in the events of the session, which the command reads by `events.list`:
//!
//! 1. **What it runs on.** The decision of the router, `placement.decided`, is written in one append with
//!    `session.launched` where the router is on (`docs/concepts/router.md`, Three levels of control). So the
//!    first look holds it, or holds the launch alone: then the router works in shadow, where no budget is asked,
//!    and the session runs on what the files give. That is what the question showed, unless a file changed while
//!    the question waited: the daemon reads the files anew, and nothing says it then. A decision in shadow comes
//!    later and changes nothing, so it is not read. One line says what the session runs on where a decision gives
//!    it another than the question showed. It names the whole id of the session: `hive why` finds a session by the
//!    end of its id only once that has started, and the start may fail. Where accounts are listed the decision names
//!    the one that the order gave, which the question cannot know, so a line of its own says it.
//! 2. **Whether it starts.** `session.started` says that it did. An end of the session before any start says that
//!    it did not. The daemon's log says why, or in which file the harness said it, and the words name both files.
//!
//! Of an account that pays by an API key that line says so, since each request costs money there, and what is left
//! today of the budget that the accounts file sets ([`pays`]). It stands with the decision, so also where the start
//! fails or is not seen in time. A budget that a command set there may be lower, so the words name the file. What is
//! left is by what Hive has counted. Where it could not count at all the daemon starts nothing there, so no whole budget
//! is named for that.
//!
//! The command looks again after each pause of [`PAUSE_MS`], [`STARTS_WITHIN`] times at the most, and says it where
//! neither came by then. It reads no clock and counts the pauses alone, so a daemon that is slow to answer makes the
//! wait longer. Where a look fails it ends the wait and says what is not known. The launch stands in both cases, so
//! the command ends with 0, and with 1 where the session did not start.
//!
//! The words for a tier that a budget lowered and for a stop before the start are those of the terminal UI ([`became`]).
//!
//! With `--json` the answer of the daemon is printed alone, and nothing is waited for.

use std::path::Path;
use std::time::Duration;

use hive_api::contract::live::EventPage;
use hive_api::contract::views::{AccountPage, CostSum};
use hive_core::account::{Account, AccountKind};
use hive_core::cost::Money;
use hive_core::event::placement::Chosen;
use hive_core::id::SessionId;
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::EndCause;
use hive_registry::kinds::accounts;
use hive_registry::registry::Snapshot;
use hive_tui::actions::start::became::{self, KINDS, STOPPED, Stands, not_told};
use hive_tui::page::words;

use super::launch::said;
use crate::cli::code::Code;
use crate::cli::look::{Fault, Look, named};
use crate::cli::out::text::printable;
use crate::cli::words::Call;
use crate::daemon::launched::keeper::ERRORS;
use crate::daemon::logs::{LOG_FILE, LOGS};

/// The pause between two looks at the events of the session.
pub const PAUSE_MS: u64 = 500;

/// How many pauses a session has to start: 20 seconds, and beside them what the looks take.
pub const STARTS_WITHIN: usize = 40;

/// The most events of one look. A session that just started has a few of these kinds.
const MOST: usize = 100;

/// What the command says of a session that started.
pub const STARTED: &str = "The session has started.\n";

/// The model and the effort of a session, in words.
pub fn dial(model: &DialSetting, effort: Option<&DialSetting>) -> String {
    became::dial(model, effort, |name| printable(name).into_owned())
}

/// What the events of `session` say now.
fn stands(look: &Look<'_>, session: SessionId) -> Result<Stands, Fault> {
    let params = [
        ("session", session.to_string()),
        ("kind", KINDS.to_owned()),
        ("limit", MOST.to_string()),
    ];
    let page = look.get::<EventPage>("events.list", "/v1/events", &params)?;
    Ok(Stands::of(&page.typed))
}

/// The line that says what the session runs on, where that is not `shown`, the model and the effort that the
/// files gave before the launch.
fn differs(session: SessionId, chosen: &Chosen, shown: Option<&str>) -> Option<String> {
    let runs = dial(&chosen.model, chosen.effort.as_ref());
    let not = shown.filter(|shown| *shown != runs);
    let not = not.map_or_else(String::new, |shown| format!(", and not on {shown}"));
    if let Some(lowered) = became::lowered(session, chosen, &runs, &not) {
        return Some(format!("{lowered}\n"));
    }
    (shown != Some(runs.as_str()))
        .then(|| format!("It runs on {runs}{not}. hive why {session} says why.\n"))
}

/// The line that names the account on which the session runs, by the name that `accounts` gives it, or `None` where
/// the decision names none of the list.
fn runs_on(chosen: &Chosen, accounts: &[Account]) -> Option<String> {
    let Some(AccountRef::Listed { account }) = &chosen.account else {
        return None;
    };
    let listed = accounts.iter().find(|one| one.id == *account)?;
    let name = printable(listed.name.as_str());
    Some(format!("It runs on the account {name}.\n"))
}

/// What the command says of who pays for a session that runs as `chosen`, where its account pays by an API key by
/// the accounts file of `files`, and `None` for every other.
fn pays(look: &Look<'_>, files: &Snapshot, chosen: &Chosen) -> Option<String> {
    let on = chosen.account.as_ref()?;
    let AccountRef::Listed { account } = on else {
        return None;
    };
    let mut listed = accounts::of(files)?.listed.iter();
    let listed = listed.find(|one| one.account.id == *account)?;
    if listed.account.kind != AccountKind::Api {
        return None;
    }
    let amount = |money| {
        words::money(&CostSum {
            money,
            ..CostSum::default()
        })
    };
    let left = |cap: Money| {
        let page = look.get::<AccountPage>("accounts.list", "/v1/accounts", &[]);
        let page = page.ok()?;
        let today = page
            .typed
            .items
            .iter()
            .find(|one| one.reference == *on)?
            .today;
        let left = cap.micros().saturating_sub(today.money.micros());
        let left = amount(Money::from_micros(left).ok()?);
        // What an unpriced one cost is not in the sum.
        let most = if today.unpriced.get() == 0 {
            ""
        } else {
            " at the most"
        };
        Some(format!(
            "{left}{most} is left today, by what Hive has counted"
        ))
    };
    let of_file = listed.budget_per_day.map(|cap| {
        let left = left(cap).unwrap_or_else(|| "nobody says what is left today".to_owned());
        let cap = amount(cap);
        format!(" Of the {cap} a day that the accounts file lets it cost {left}.")
    });
    Some(format!(
        "{}{}\n",
        became::pays(&printable(listed.account.name.as_str())),
        of_file.unwrap_or_default()
    ))
}

/// Follows the launch of `session` until it started or did not, and says what came of it. `shown` is the model with
/// the effort that the files gave before the launch, where they gave one, and `files` are those files.
pub fn follow(
    call: &mut Call<'_, '_>,
    look: &Look<'_>,
    session: SessionId,
    (shown, files): (Option<&str>, &Snapshot),
    pause: &dyn Fn(Duration),
) -> Code {
    let mut is_told = false;
    let mut looks = 0;
    loop {
        let now = match stands(look, session) {
            Ok(now) => now,
            Err(fault) => {
                if !is_told {
                    said(call, &not_told(session), Code::Done);
                }
                let words = format!("{} {}", fault.sentence(), not_known(session, call.home));
                return said(call, &words, Code::Done);
            }
        };
        if !is_told && (now.launched || now.decided.is_some()) {
            is_told = true;
            let chosen = now.decided.as_ref();
            let model = chosen.and_then(|chosen| differs(session, chosen, shown));
            let account = chosen.and_then(|chosen| {
                let pays = pays(look, files, chosen);
                pays.or_else(|| runs_on(chosen, &accounts::accounts(files)))
            });
            for line in model.into_iter().chain(account) {
                let shown = call.show(&serde_json::Value::Null, |_| line);
                if shown != Code::Done {
                    return shown;
                }
            }
        }
        if now.started {
            let words = match now.ended {
                None => STARTED.to_owned(),
                Some(_) => ended(session),
            };
            return call.show(&serde_json::Value::Null, |_| words);
        }
        match now.ended {
            Some(EndCause::Stopped {}) => return said(call, STOPPED, Code::Failed),
            Some(_) => return said(call, &not_started(session, call.home), Code::Failed),
            None => {}
        }
        if looks == STARTS_WITHIN {
            if !is_told {
                said(call, &not_told(session), Code::Done);
            }
            return said(call, &not_yet(session, call.home), Code::Done);
        }
        pause(Duration::from_millis(PAUSE_MS));
        looks += 1;
    }
}

/// What it says of one that started and ended before the command saw it start.
pub fn ended(session: SessionId) -> String {
    format!(
        "The session started, and it has ended already. hive transcript {} shows what it said.\n",
        named::shown(session)
    )
}

/// What it says of one whose start failed.
pub fn not_started(session: SessionId, home: &Path) -> String {
    format!("The session did not start. {}", why(session, home))
}

/// What it says of one that neither started nor failed in the time in which the command looks.
pub fn not_yet(session: SessionId, home: &Path) -> String {
    format!(
        "The session has not started after {} seconds, and nothing says that it failed. hive sessions lists it once it has started. Where it stays away, do not launch again before you know why. {}",
        STARTS_WITHIN as u64 * PAUSE_MS / 1000,
        why(session, home)
    )
}

/// What it says where the daemon did not say what became of the start.
pub fn not_known(session: SessionId, home: &Path) -> String {
    format!(
        "The launch is recorded, and it is not known whether the session started. hive sessions lists it once it has. {}",
        why(session, home)
    )
}

/// Where the reason of a start that failed stands.
fn why(session: SessionId, home: &Path) -> String {
    let file = home.join(LOGS).join(LOG_FILE).display().to_string();
    format!(
        "Why a start failed stands in the daemon's log, in the lines that name the session {session}: in the file {}, or in the window in which hive daemon runs. They name the file {ERRORS} where the harness itself said why.",
        printable(&file)
    )
}
