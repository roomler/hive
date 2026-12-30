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
//!    end of its id only once that has started, and the start may fail.
//! 2. **Whether it starts.** `session.started` says that it did. An end of the session before any start says that
//!    it did not. The daemon's log says why, and the words name its file.
//!
//! The command looks again after each pause of [`PAUSE_MS`], [`STARTS_WITHIN`] times at the most, and says it where
//! neither came by then. It reads no clock and counts the pauses alone, so a daemon that is slow to answer makes the
//! wait longer. Where a look fails it ends the wait and says what is not known. The launch stands in both cases, so
//! the command ends with 0, and with 1 where the session did not start.
//!
//! With `--json` the answer of the daemon is printed alone, and nothing is waited for.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

use hive_api::contract::live::{EventItem, EventPage};
use hive_core::event::placement::{Chosen, Level};
use hive_core::event::{Data, ReadEvent};
use hive_core::id::SessionId;
use hive_core::placement::DialSetting;
use hive_core::spine::EndCause;

use super::launch::{said, tier_name};
use crate::cli::code::Code;
use crate::cli::look::{Fault, Look, named};
use crate::cli::out::text::printable;
use crate::cli::words::Call;
use crate::daemon::logs::{LOG_FILE, LOGS};

/// The pause between two looks at the events of the session.
pub const PAUSE_MS: u64 = 500;

/// How many pauses a session has to start: 20 seconds, and beside them what the looks take.
pub const STARTS_WITHIN: usize = 40;

/// The kinds of the events that are read.
const KINDS: &str = "placement.decided,session.launched,session.started,session.ended";

/// The most events of one look. A session that just started has a few of these kinds.
const MOST: usize = 100;

/// What the command says of a session that started.
pub const STARTED: &str = "The session has started.\n";

/// The model and the effort of a session, in words.
pub fn dial(model: &DialSetting, effort: Option<&DialSetting>) -> String {
    let model = model.reported();
    let mut words = format!("the model {}", printable(&model));
    if let Some(effort) = effort {
        let _ = write!(words, " at the effort {}", printable(&effort.reported()));
    }
    words
}

/// What the events of a session say of its launch.
#[derive(Default)]
struct Stands {
    /// Whether the record of the launch was read, so that a decision made for it was read too.
    launched: bool,
    /// What the router decided for the launch, where it is on.
    decided: Option<Chosen>,
    started: bool,
    /// How the session ended.
    ended: Option<EndCause>,
}

/// What the events of `session` say now.
fn stands(look: &Look<'_>, session: SessionId) -> Result<Stands, Fault> {
    let params = [
        ("session", session.to_string()),
        ("kind", KINDS.to_owned()),
        ("limit", MOST.to_string()),
    ];
    let page = look.get::<EventPage>("events.list", "/v1/events", &params)?;
    let mut stands = Stands::default();
    for item in &page.typed.items {
        let EventItem::Read { event, .. } = item else {
            continue;
        };
        let Ok(ReadEvent::Read(event)) = event.read() else {
            continue;
        };
        match event.into_fields().data {
            Data::SessionLaunched(_) => stands.launched = true,
            // The first one is that of the launch. A later one is of a worker of the session.
            Data::PlacementDecided(decided)
                if decided.level != Level::Shadow && stands.decided.is_none() =>
            {
                stands.decided = Some(decided.placement);
            }
            Data::SessionStarted(_) => stands.started = true,
            Data::SessionEnded(ended) => stands.ended = Some(ended.cause),
            _ => {}
        }
    }
    Ok(stands)
}

/// The line that says what the session runs on, where that is not `shown`, the model and the effort that the
/// files gave before the launch.
fn differs(session: SessionId, chosen: &Chosen, shown: Option<&str>) -> Option<String> {
    let runs = dial(&chosen.model, chosen.effort.as_ref());
    let lowered = chosen.reason.downgraded_from;
    if lowered.is_none() && shown == Some(runs.as_str()) {
        return None;
    }
    let not = shown.filter(|shown| *shown != runs);
    let not = not.map_or_else(String::new, |shown| format!(", and not on {shown}"));
    Some(match lowered {
        Some(from) => format!(
            "A budget lowered it from {} to {}: it runs on {runs}{not}. hive why {session} names the budget.\n",
            tier_name(from),
            tier_name(chosen.tier)
        ),
        None => format!("It runs on {runs}{not}. hive why {session} says why.\n"),
    })
}

/// Follows the launch of `session` until it started or did not, and says what came of it. `shown` is the model with
/// the effort that the files gave before the launch, where they gave one.
pub fn follow(
    call: &mut Call<'_, '_>,
    look: &Look<'_>,
    session: SessionId,
    shown: Option<&str>,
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
            let line = now.decided.as_ref();
            if let Some(line) = line.and_then(|chosen| differs(session, chosen, shown)) {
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

/// What the command says of a session that somebody stopped before it started.
pub const STOPPED: &str = "The session was stopped before it started.";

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

/// What it says where the daemon did not say what the router decided.
pub fn not_told(session: SessionId) -> String {
    format!(
        "It is not known whether a budget lowered the tier. hive why {session} says what the session runs on."
    )
}

/// Where the reason of a start that failed stands.
fn why(session: SessionId, home: &Path) -> String {
    let file = home.join(LOGS).join(LOG_FILE).display().to_string();
    format!(
        "Why a start failed stands in the daemon's log, in the lines that name the session {session}: in the file {}, or in the window in which hive daemon runs.",
        printable(&file)
    )
}
