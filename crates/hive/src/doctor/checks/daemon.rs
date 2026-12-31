//! The checks of the daemon: `daemon`, `web` and `roundtrip`.
//!
//! - `daemon`: `crate::cli::client::Client::find` of the home, then `GET /v1/installation` with
//!   the proof of the nonce, as `hive daemon status` asks it (block B14). The findings: no
//!   `api.json` (`fail`, the daemon is not running: `hive daemon start`); an `api.json` that no
//!   daemon answers (`fail`, stale: `hive daemon start`); an answer without the proof (`fail`,
//!   another program holds the port); an `api.json` that the user does not own (`fail`, with the
//!   message of `NotOwn`); a daemon of another build than this program (`warn` where only the
//!   build differs, `fail` where the version of the API differs: `hive daemon restart`). A daemon
//!   that starts, which says so in a file of the home (`crate::daemon::starting::word`) and answers
//!   `503` meanwhile, or nobody: a `warn` that says how far it is and advises to wait, never to
//!   start it again, which would begin the whole start again. `web` and `roundtrip` skip. Of a
//!   daemon with nothing else to say, how often no rule answered an ask of it in the last days
//!   (`daemon/ruled/late.rs`): a `warn` that names each point with its count, those after which the
//!   call went on apart from those after which it was refused. It says how the setting steer stands
//!   where the person ever turned it, and a `warn` where that is not as they turned it. Before the
//!   asks, a `warn` where the file of the commands that act is half full (`daemon/once.rs`). Of a
//!   daemon whose part that holds the launched sessions did not start (`daemon/launching/off.rs`): a
//!   `warn` that says why, beside what else it found, since the daemon serves on without that part:
//!   until its next start, or until the folder of the sessions lists where that is the reason, for
//!   which the daemon asks it again by itself. Of a daemon of this build, each session of which it knows no
//!   process and which holds up a launch or the turn of steer on (`GET /daemon/over`, `daemon/hub/over.rs`): a
//!   `warn` that names it with its folder and how long it is silent, beside what else it found. Once steer is on,
//!   one that holds up no launch holds up nothing, and is not named. While the daemon still learns which sessions
//!   run, right after its start, the check says that and warns of none.
//! - `web`: `GET /` of the daemon answers 200 with an HTML page, the embedded web UI (block
//!   B17). A `404` is a build without the web UI, a `warn` that says so. `skip` where `daemon`
//!   failed.
//! - `roundtrip`: the input of a hook of a point that no adapter reads, `{"hook_event_name":
//!   "HiveDoctor", ...}` ([`PROBE`]), goes two ways. In this process it is posted to the daemon's
//!   path of the hooks of Claude Code through the client of the command line, which must answer
//!   200: the daemon took it and answered, and wrote no event, since it skips a point that it does
//!   not read. It goes through the client and not through block B12's `deliver`, which keeps in
//!   the spool of the home an input that the daemon does not answer within the shim's wait, and
//!   counts what it drops: both write into the home, and the doctor changes nothing. As a child,
//!   the installed program with the words of the hook that setup writes (`HOOK_ARGS`, and
//!   `--home <home>`), as the harness starts it, must end with 0 within the harness's `TIMEOUT`
//!   seconds, as the machine's clock reads it before and after: a start that takes longer, which
//!   endpoint protection that scans each start can cause, is a `fail` that names the time and the
//!   folder to exclude. The child is the shim itself, so it posts the probe as a hook would, and
//!   where the daemon does not answer it within the shim's wait it keeps it as a hook would: the
//!   daemon drains it and skips it. `skip` where the installed program is not there, since no hook
//!   can start then, where `daemon` failed, and where `database` failed:
//!   the daemon takes each hook into its store, so a database that fails fails each hook too.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use hive_api::contract::unknown_events::UnknownEvents;
use hive_api::contract::views::{Installation, One};
use hive_api::contract::{MAJOR, REVISION};
use hive_claude::adapter::HARNESS;
use hive_claude::setup::{HOME_WORD, HOOK_ARGS, TIMEOUT};
use hive_tui::page::words;

use super::{Given, needs};
use crate::cli::client::{Answered, Client, NotTheDaemon};
use crate::daemon::home::{HOME_VAR, NotOwn};
use crate::daemon::hub::HOOKS;
use crate::daemon::hub::over::Listed;
use crate::daemon::launching::off;
use crate::daemon::once;
use crate::daemon::paths::{OVER, STEER};
use crate::daemon::ruled::late;
use crate::daemon::starting;
use crate::daemon::steered::{self, Told};
use crate::doctor::machine::CHILD_MOST;
use crate::doctor::report::{Check, Findings, Id};

/// The point of the probe of the roundtrip, which no adapter reads.
pub const PROBE_POINT: &str = "HiveDoctor";

/// The input of the probe of the roundtrip: a hook of [`PROBE_POINT`], of a session of its own.
pub const PROBE: &[u8] = br#"{"hook_event_name":"HiveDoctor","session_id":"hive-doctor"}"#;

/// The most that the doctor waits for each step of a request to the daemon.
pub const ASK_WAIT: Duration = Duration::from_secs(5);

/// The daemon of the home and its answer to a request, or the finding of the check `id` where it
/// does not answer.
fn ask(
    given: &Given<'_>,
    id: Id,
    method: &str,
    target: &str,
    body: &[u8],
) -> Result<Answered, Check> {
    let found = Client::find(&given.home).map_err(|error| found_none(given, id, &error));
    let answered = found.and_then(|client| {
        client
            .ask(method, target, body, ASK_WAIT)
            .map_err(|error| answered_none(id, &error))
    });
    judged(given, id, answered)
}

/// What a question came to, where the daemon may be in its start: it answers `503` then, or nobody.
/// The word of the start is read after the question, so a daemon that got ready in between has
/// answered, or its `503` stands without a word.
fn judged(given: &Given<'_>, id: Id, answered: Result<Answered, Check>) -> Result<Answered, Check> {
    let busy = match &answered {
        Ok(answer) if answer.status != BUSY => return answered,
        Ok(_) => Some(is_busy(id)),
        Err(_) => None,
    };
    match starts(given, id).or(busy) {
        Some(check) => Err(check),
        None => answered,
    }
}

/// The finding of a `503` of a daemon that says no more that it starts.
fn is_busy(id: Id) -> Check {
    if id != Id::Daemon {
        return Check::skip(
            id,
            "needs the daemon, which was busy, as at the end of its start",
        );
    }
    Check::warn(
        id,
        "the daemon of the home answered that it is busy, as at the end of its start",
        WAIT,
    )
}

/// The status of an answer of a daemon that starts.
const BUSY: u16 = 503;

/// The advice while a daemon starts: a restart would begin the whole start again.
const WAIT: &str =
    "wait until it is ready, which hive daemon status says, and run hive doctor again";

/// The finding of a daemon of the home that starts, where one does: a `warn` of the check `daemon`,
/// since nothing is wrong with it, and a `skip` of a check that needs its answer.
fn starts(given: &Given<'_>, id: Id) -> Option<Check> {
    let word = starting::word(&given.home)?;
    if id != Id::Daemon {
        return Some(Check::skip(
            id,
            format!("needs the daemon, which starts: {}", word.step),
        ));
    }
    Some(Check::warn(
        id,
        format!(
            "the daemon of the home starts, the process {}: {}. It answers once it is ready",
            word.process.id, word.step
        ),
        WAIT,
    ))
}

/// The finding of a home whose `api.json` names no daemon.
fn found_none(given: &Given<'_>, id: Id, error: &io::Error) -> Check {
    let api_file = given.home.join(hive_api::contract::door::API_FILE);
    if let Some(why) = NotOwn::of(error) {
        return Check::fail(
            id,
            format!(
                "{} is not the user's own ({why}), so no command of Hive takes it",
                api_file.display()
            ),
            format!(
                "remove {} and start the daemon with hive daemon start",
                api_file.display()
            ),
        );
    }
    if error.kind() == io::ErrorKind::NotFound {
        return Check::fail(
            id,
            format!(
                "no daemon runs for the home {}: it holds no api.json",
                given.home.display()
            ),
            "start it with hive daemon start",
        );
    }
    Check::fail(
        id,
        format!("{} does not read: {error}", api_file.display()),
        "start the daemon again with hive daemon restart",
    )
}

/// The finding of a request that no daemon of the home answered.
fn answered_none(id: Id, error: &io::Error) -> Check {
    match NotTheDaemon::of(error) {
        Some(not) => Check::fail(
            id,
            format!("{not}: another program holds the port"),
            "stop the program that holds the port, and start the daemon with hive daemon start",
        ),
        None => Check::fail(
            id,
            format!(
                "the api.json of the home names a port where no daemon answers ({error}): a daemon that ended left it"
            ),
            "start the daemon again with hive daemon start",
        ),
    }
}

/// What the daemon of the home says of its installation, where it answers and this build reads it.
pub(super) fn installation(given: &Given<'_>) -> Option<Installation> {
    let answered = ask(given, Id::Daemon, "GET", "/v1/installation", b"").ok()?;
    let read = || serde_json::from_slice(&answered.body).ok();
    (answered.status == 200).then(read)?
}

/// The lost events of the log that wait for the word of the person and those that they accepted, as the daemon of the home
/// says it, where it answers and this build reads it.
pub(super) fn unknown_events(given: &Given<'_>) -> Option<UnknownEvents> {
    let answered = ask(given, Id::Database, "GET", "/v1/unknown-events", b"").ok()?;
    let read = || serde_json::from_slice::<One<UnknownEvents>>(&answered.body).ok();
    let one = (answered.status == 200).then(read)??;
    Some(one.item)
}

/// Whether the setting steer is on in the daemon of the home, or will be from its next start on. A daemon that does
/// not answer says of none, and steer counts as off.
pub(super) fn steers(given: &Given<'_>) -> bool {
    let Ok(answered) = ask(given, Id::Daemon, "GET", STEER, b"") else {
        return false;
    };
    is_on(&answered.body)
}

/// Whether the daemon says in `body` that steer is on in it, or that it will be from its next start on: then Hive
/// starts sessions, now or after that start.
fn is_on(body: &[u8]) -> bool {
    let said: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    ["holds", "next"]
        .iter()
        .any(|name| said.get(name).and_then(serde_json::Value::as_bool) == Some(true))
}

/// The check `daemon`.
pub fn daemon(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let answered = match ask(given, Id::Daemon, "GET", "/v1/installation", b"") {
        Ok(answered) => answered,
        Err(check) => return check,
    };
    if answered.status != 200 {
        return Check::fail(
            Id::Daemon,
            format!(
                "the daemon answered GET /v1/installation with {}",
                answered.status
            ),
            "start the daemon again with hive daemon restart",
        );
    }
    let installation: Installation = match serde_json::from_slice(&answered.body) {
        Ok(installation) => installation,
        Err(error) => {
            return Check::fail(
                Id::Daemon,
                format!("the answer of the daemon to GET /v1/installation does not read: {error}"),
                "start the daemon again with hive daemon restart",
            );
        }
    };
    let (major, revision) = (installation.api.major, installation.api.revision);
    if (major, revision) != (MAJOR, REVISION) {
        return Check::fail(
            Id::Daemon,
            format!(
                "the daemon of the home is of the build {} and serves the API {major}.{revision}, and this program of the build {} speaks {MAJOR}.{REVISION}",
                installation.build, given.hive
            ),
            "start the daemon of the installed program with hive daemon restart, or run hive setup from the newer download",
        );
    }
    if installation.build != given.hive {
        let another = Check::warn(
            Id::Daemon,
            format!(
                "the daemon of the home answers with its proof, and is of the build {}, where this program is of {}",
                installation.build, given.hive
            ),
            "start the daemon of the installed program with hive daemon restart",
        );
        return without_a_part(given, another);
    }
    let says = format!(
        "the daemon of the home answers with its proof: build {}, API {major}.{revision}",
        installation.build
    );
    without_a_part(given, held_up(given, as_it_serves(given, says)))
}

/// The finding of a daemon that answers as it should, as `says` tells it, with how the setting steer stands: a `warn`
/// where that is not as the person turned it, or where the record of the commands is half full.
fn as_it_serves(given: &Given<'_>, mut says: String) -> Check {
    if let Ok(answered) = ask(given, Id::Daemon, "GET", STEER, b"")
        && answered.status == 200
        && let Some(Told {
            says: steer,
            advice,
        }) = steered::told(&answered.body)
    {
        says = format!("{says}; {steer}");
        if let Some(advice) = advice {
            return Check::warn(Id::Daemon, says, advice);
        }
    }
    let record = given.home.join(once::FILE);
    if fs::metadata(&record).is_ok_and(|file| file.len() >= once::HALF) {
        return Check::warn(
            Id::Daemon,
            format!(
                "{says}. {} holds half of what it takes. Once it is full, Hive launches, prompts, interrupts and stops no session until the commands of more than a day ago go",
                record.display()
            ),
            "find out what sends Hive so many commands of a session, and stop it",
        );
    }
    unanswered(given, says)
}

/// `found`, the finding of a daemon that answers as it should, or a `warn` that names beside it each session of which
/// the daemon knows no process and which holds up a launch or the turn of steer on. While the daemon still learns which
/// sessions run, `found` says that beside it and is no worse for it.
fn held_up(given: &Given<'_>, found: Check) -> Check {
    let listed = ask(given, Id::Daemon, "GET", OVER, b"").map(|answered| answered.body);
    match listed.map(|body| serde_json::from_slice(&body)) {
        Ok(Ok(listed)) => with_the_silent(found, listed, steers(given)),
        _ => found,
    }
}

/// [`held_up`] by what the daemon `listed`, and by whether steer is on in it or from its next start on (`steers`).
fn with_the_silent(mut found: Check, listed: Listed, steers: bool) -> Check {
    let (now, mut held) = (listed.silents.now, listed.silents.sessions);
    // What holds up the turn on alone holds up nothing once it is turned on.
    if steers {
        let launch = listed.hold_a_launch.unwrap_or_default();
        held.retain(|one| launch.contains(&one.session));
    }
    if held.is_empty() {
        return found;
    }
    if listed.silents.learns {
        let learns = "It started a short time ago and still learns which sessions run";
        found.says = format!("{}. {learns}", found.says);
        return found;
    }
    let named: Vec<_> = (held.iter())
        .map(|one| {
            let folder = one
                .folder
                .as_deref()
                .unwrap_or("a folder that is not known");
            let silent = words::since(one.last, now);
            format!("{} in {folder}, silent for {silent}", one.session)
        })
        .collect();
    let mend = "say of each that you know to be over that it is, in a terminal with hive steer over <session>";
    Check::warn(
        Id::Daemon,
        format!(
            "{}. Hive knows no process of these sessions, and refuses a launch or the turn of steer on as long as they count as running: {}",
            found.says,
            named.join("; ")
        ),
        match found.advice {
            Some(advice) => format!("{mend}; {advice}"),
            None => mend.to_owned(),
        },
    )
}

/// `found`, the finding of a daemon that answers as it should, or a `warn` that says beside it why the
/// part that holds the launched sessions is off, where it is.
fn without_a_part(given: &Given<'_>, found: Check) -> Check {
    let Some(off::Said { why, again }) = off::said(&given.home) else {
        return found;
    };
    let mend = if again {
        "mend the folder sessions of the home, which the daemon asks again twice a minute: once it lists, the part starts by itself"
    } else {
        "mend what it names and what the other checks name, such as the database, and start the daemon again with hive daemon restart"
    };
    Check::warn(
        Id::Daemon,
        format!(
            "{}. The part of the daemon that holds the sessions that Hive launched did not start: {why}",
            found.says
        ),
        match found.advice {
            Some(advice) => format!("{mend}; {advice}"),
            None => mend.to_owned(),
        },
    )
}

/// The finding of a daemon that answers as it should, as `says` tells it, with what the home counts
/// of the asks that no rule answered in the last days (`daemon/ruled/late.rs`): a `warn` where there
/// were some, with how many at which point went on, and how many a closed point refused.
fn unanswered(given: &Given<'_>, says: String) -> Check {
    let days = match late::read(&given.home) {
        Ok(days) => days,
        // The count is a guard. The daemon says it and begins it anew at the next such ask.
        Err(why) => {
            return Check::pass(
                Id::Daemon,
                format!(
                    "{says}. How often no rule answered it in time is not known, since the count does not read: {why}"
                ),
            );
        }
    };
    // The daemon drops the old days where it writes the count, and a quiet one does not write it.
    let first = late::first_day(given.machine.clock().now());
    let mut points = BTreeMap::<&str, late::Asks>::new();
    for (point, asks) in days.range(first..).flat_map(|(_, points)| points) {
        points.entry(point).or_default().add(*asks);
    }
    let named = |then: &str, count: fn(&late::Asks) -> u64| {
        let points: Vec<_> = (points.iter())
            .filter(|(_, asks)| count(asks) > 0)
            .map(|(point, asks)| format!("{} at {point}", count(asks)))
            .collect();
        (!points.is_empty()).then(|| format!("{then}: {}", points.join(", ")))
    };
    let went: Vec<_> = [
        named("What passed went on", |asks| asks.passed),
        named("A rule that fails closed refused it", |asks| asks.refused),
    ]
    .into_iter()
    .flatten()
    .collect();
    if went.is_empty() {
        return Check::pass(Id::Daemon, says);
    }
    Check::warn(
        Id::Daemon,
        format!(
            "{says}. In the last {} days there were asks that no rule answered in time. {}",
            late::DAYS,
            went.join(". ")
        ),
        "see in the log of the daemon whether it names a rule that gave no answer, and otherwise give the machine less to do at once",
    )
}

/// The check `web`.
pub fn web(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) = needs(done, Id::Web, Id::Daemon) {
        return skip;
    }
    let answered = match ask(given, Id::Web, "GET", "/", b"") {
        Ok(answered) => answered,
        Err(check) => return check,
    };
    let page = answered
        .body
        .windows(5)
        .any(|five| five.eq_ignore_ascii_case(b"<html"));
    match answered.status {
        200 if page => Check::pass(Id::Web, "the daemon serves the web UI"),
        404 => Check::warn(
            Id::Web,
            "the daemon serves no web UI: this build holds none",
            "use a release of Hive, which holds it; a build from the sources holds it after just ui",
        ),
        status => Check::fail(
            Id::Web,
            format!("the daemon answered GET / with {status} and no page of the web UI"),
            "start the daemon again with hive daemon restart",
        ),
    }
}

/// The check `roundtrip`.
pub fn roundtrip(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) =
        needs(done, Id::Roundtrip, Id::Daemon).or_else(|| needs(done, Id::Roundtrip, Id::Database))
    {
        return skip;
    }
    let mut findings = Findings::of(Id::Roundtrip);
    match ask(
        given,
        Id::Roundtrip,
        "POST",
        &format!("{HOOKS}{HARNESS}"),
        PROBE,
    ) {
        Ok(answered) if answered.status == 200 => {
            findings.pass("the daemon takes a hook of Claude Code and answers it");
        }
        Ok(answered) => findings.fail(
            format!(
                "the daemon answered the probe of a hook with {}",
                answered.status
            ),
            "start the daemon again with hive daemon restart",
        ),
        Err(check) => return check,
    }
    match given.program() {
        Ok(program) if program.is_file() => hook(given, &program, &mut findings),
        _ if findings.failed() => {}
        // The hooks of a profile name that program, so each of them fails: no `pass` here.
        _ => {
            return Check::skip(
                Id::Roundtrip,
                "needs the installed program, which is not there: the daemon answers a hook, and none can start",
            );
        }
    }
    findings.check()
}

/// The installed program `program`, started as Claude Code starts a hook, ends with 0 within the
/// harness's `TIMEOUT`: the second way of the roundtrip.
fn hook(given: &Given<'_>, program: &Path, findings: &mut Findings) {
    let mut words: Vec<OsString> = HOOK_ARGS.iter().map(OsString::from).collect();
    words.push(HOME_WORD.into());
    words.push(given.home.as_os_str().to_owned());
    let vars = [(OsString::from(HOME_VAR), given.home.as_os_str().to_owned())];
    let bound = Duration::from_secs(u64::from(TIMEOUT));
    let folder = program.parent().unwrap_or(program).display().to_string();
    let scanned = format!(
        "exclude {folder} from the scan of each start by endpoint protection, or ask the administrator of the machine to"
    );
    match given
        .machine
        .run(program, &words, &vars, PROBE, CHILD_MOST)
    {
        Ok(ran) if ran.code == Some(0) && ran.took <= bound => findings.pass(format!(
            "a hook started as Claude Code starts it ends with 0 in {} ms",
            ran.took.as_millis()
        )),
        Ok(ran) if ran.code == Some(0) => findings.fail(
            format!(
                "a hook started as Claude Code starts it took {} ms, more than the {TIMEOUT} s that Claude Code gives it",
                ran.took.as_millis()
            ),
            scanned,
        ),
        Ok(ran) if ran.code.is_none() => findings.fail(
            format!(
                "a hook started as Claude Code starts it did not end within {} s",
                CHILD_MOST.as_secs()
            ),
            scanned,
        ),
        Ok(ran) => findings.fail(
            format!(
                "a hook started as Claude Code starts it ended with code {}: {}",
                ran.code.unwrap_or_default(),
                String::from_utf8_lossy(&ran.errors).trim()
            ),
            "run hive setup again, which puts the program in place",
        ),
        Err(error) => findings.fail(
            format!(
                "the installed program {} did not start as a hook: {error}",
                program.display()
            ),
            scanned,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;

    /// Steer counts as on while the daemon that runs holds it, also where the next start will not, and the other way
    /// round. An answer that says nothing of it counts as off.
    #[test]
    fn steer_counts_as_on_now_or_from_the_next_start() {
        for (holds, next, on) in [
            (true, true, true),
            (true, false, true),
            (false, true, true),
            (false, false, false),
        ] {
            let body = serde_json::json!({"holds": holds, "next": next}).to_string();
            assert_eq!(is_on(body.as_bytes()), on, "{body}");
        }
        for body in ["", "{}", r#"{"holds": "true"}"#] {
            assert!(!is_on(body.as_bytes()), "{body}");
        }
    }

    /// Each session that holds something up is named, and none that holds up nothing: once steer is on, that is one that
    /// holds up its turn on alone. A daemon that still learns which sessions run warns of none.
    #[test]
    fn a_session_is_named_where_it_holds_something_up() {
        let (older, other) = (
            "01a2c7cd-0000-7000-8000-000000000001",
            "01a2c7cd-0000-7000-8000-000000000002",
        );
        let project = "01a2c7cd-0000-7000-8000-000000000003";
        let listed = |learns: bool| -> Listed {
            let one = |session: &str, folder: Option<&str>, last: &str| serde_json::json!({"session": session, "project": project, "folder": folder, "last": last});
            serde_json::from_value(serde_json::json!({
                "now": "2030-01-04T12:00:00.000Z",
                "learns": learns,
                "sessions": [
                    one(older, Some("/work/shop"), "2030-01-01T12:00:00.000Z"),
                    one(other, None, "2030-01-04T11:30:00.000Z"),
                ],
                "hold_a_launch": [other],
            }))
            .expect("the list reads")
        };
        let found = || Check::pass(Id::Daemon, "it answers");

        let off = with_the_silent(found(), listed(false), false);
        assert_eq!(off.state, State::Warn, "{off:?}");
        for says in [
            format!("{older} in /work/shop, silent for 72h00m"),
            format!("{other} in a folder that is not known, silent for 30m"),
        ] {
            assert!(off.says.contains(&says), "{says}: {off:?}");
        }
        let on = with_the_silent(found(), listed(false), true);
        assert_eq!(on.state, State::Warn, "{on:?}");
        assert!(
            !on.says.contains(older) && on.says.contains(other),
            "{on:?}"
        );

        let learns = with_the_silent(found(), listed(true), false);
        assert_eq!(learns.state, State::Pass, "{learns:?}");
        assert!(learns.says.contains("still learns"), "{learns:?}");

        let mut none = listed(true);
        none.silents.sessions.clear();
        assert_eq!(with_the_silent(found(), none, false), found());
        let advised = Check::warn(Id::Daemon, "it answers", "do this");
        let both = with_the_silent(advised, listed(false), false).advice;
        assert!(both.is_some_and(
            |advice| advice.contains("hive steer over") && advice.ends_with("; do this")
        ));
    }

    /// A home whose daemon is in its start is no home without one: the check says how far it is, and
    /// the checks that need its answer skip. The word of a process that is gone counts for nothing.
    #[test]
    fn a_daemon_that_starts_is_said_to_start_with_its_count() {
        let home = hive_testkit::runner::home::Home::new("doctor-starts").expect("a home");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let none = daemon(&given, &[]);
        assert_eq!(none.state, State::Fail, "{none:?}");
        assert!(none.says.contains("no daemon runs"), "{none:?}");
        let this = crate::daemon::sources::process(std::process::id()).expect("this process");
        let step = starting::Step::Reads {
            read: 120,
            of: 1800,
        };
        let word = |process| starting::Word { process, step };
        starting::write_word(home.folder(), &word(this)).expect("the word is written");
        let starts = daemon(&given, &[]);
        assert_eq!(starts.state, State::Warn, "{starts:?}");
        assert!(
            starts.says.contains("starts") && starts.says.contains("120 of its 1800 events"),
            "{starts:?}"
        );
        assert!(!starts.says.contains("no daemon runs"), "{starts:?}");
        let advice = starts.advice.clone().expect("an advice");
        assert!(advice.starts_with("wait"), "{starts:?}");
        assert!(!advice.contains("restart"), "{starts:?}");
        // One that answers while it starts says the same.
        let answer = |status| {
            let body = Vec::new();
            Ok(Answered { status, body })
        };
        assert_eq!(judged(&given, Id::Daemon, answer(503)), Err(starts.clone()));
        assert_eq!(judged(&given, Id::Daemon, answer(200)), answer(200));
        let done = [starts];
        for check in [web(&given, &done), roundtrip(&given, &done)] {
            assert_eq!(check.state, State::Skip, "{check:?}");
            assert!(check.says.contains("120 of its 1800"), "{check:?}");
        }
        let gone = crate::daemon::sources::Process {
            made: this.made ^ 1,
            ..this
        };
        starting::write_word(home.folder(), &word(gone)).expect("the word is written");
        assert_eq!(daemon(&given, &[]).state, State::Fail);
        // Its start ended between the answer and the look at the word.
        let ended = judged(&given, Id::Daemon, answer(503)).expect_err("it is busy");
        assert_eq!(ended.state, State::Warn, "{ended:?}");
        assert_eq!(ended.advice, Some(advice));
        let skips = judged(&given, Id::Web, answer(503)).expect_err("it is busy");
        assert_eq!(skips.state, State::Skip, "{skips:?}");
    }

    /// What no rule answered in the last days is a warning that names each point with its count, and
    /// that says of a refused ask that it was refused and never that it went on. A day before them
    /// counts no more, and a count that does not read is said and warns of nothing.
    #[test]
    fn asks_that_no_rule_answered_warn_with_their_points_for_a_week() {
        let home = hive_testkit::runner::home::Home::new("doctor-late").expect("a home");
        let mut machine = Fake::in_folder(home.folder());
        let now = "2030-01-08T09:00:00.000Z".parse().expect("a time");
        machine.clock = hive_core::clock::SimulatedClock::new(now);
        let given = machine.given(home.folder());
        let found = || unanswered(&given, "it answers".to_owned());
        assert_eq!(found(), Check::pass(Id::Daemon, "it answers"));
        let folder = late::path(home.folder());
        let folder = folder.parent().expect("a folder");
        crate::daemon::home::make_own_folder(folder).expect("the folder is made");
        let write = |text: &str| {
            crate::daemon::home::write_own(&late::path(home.folder()), text.as_bytes())
                .expect("the count is written");
        };
        write(
            r#"{"version":1,"days":{"2030-01-01":{"tool.before_call":{"passed":4,"refused":4}}}}"#,
        );
        assert_eq!(found(), Check::pass(Id::Daemon, "it answers"));
        write(
            r#"{"version":1,"days":{"2030-01-01":{"tool.before_call":{"passed":4,"refused":4}},"2030-01-02":{"tool.before_call":{"passed":2,"refused":0}},"2030-01-08":{"prompt.before_send":{"passed":1,"refused":0},"tool.before_call":{"passed":3,"refused":6}}}}"#,
        );
        let warns = found();
        assert_eq!(warns.state, State::Warn, "{warns:?}");
        assert!(
            warns.says.ends_with(
                "What passed went on: 1 at prompt.before_send, 5 at tool.before_call. A rule that fails closed refused it: 6 at tool.before_call"
            ),
            "{warns:?}"
        );
        write(
            r#"{"version":1,"days":{"2030-01-08":{"tool.before_call":{"passed":0,"refused":1}}}}"#,
        );
        let refused = found();
        assert_eq!(refused.state, State::Warn, "{refused:?}");
        assert!(!refused.says.contains("went on"), "{refused:?}");
        write("no count");
        let unread = found();
        assert_eq!(unread.state, State::Pass, "{unread:?}");
        assert!(unread.says.contains("does not read"), "{unread:?}");
    }

    /// A daemon whose part of the launched sessions is off warns with the reason, beside what else it
    /// found, and one whose word is of a daemon that is gone warns of nothing.
    #[test]
    fn a_daemon_without_its_part_warns_with_the_reason() {
        let home = hive_testkit::runner::home::Home::new("doctor-part-off").expect("a home");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let answers = Check::pass(Id::Daemon, "it answers");
        assert_eq!(without_a_part(&given, answers.clone()), answers);
        let this = crate::daemon::sources::process(std::process::id()).expect("this process");
        let write = |made: u64, again: bool| {
            let word = serde_json::json!({
                "process": this.id, "made": made, "why": "database disk image is malformed",
                "again": again,
            });
            let file = home.folder().join(off::OFF_FILE);
            crate::daemon::home::write_own(&file, word.to_string().as_bytes())
                .expect("the word is written");
        };
        write(this.made, false);
        let warns = without_a_part(&given, answers.clone());
        assert_eq!(warns.state, State::Warn, "{warns:?}");
        assert!(warns.says.starts_with("it answers. "), "{warns:?}");
        assert!(
            warns.says.ends_with("database disk image is malformed"),
            "{warns:?}"
        );
        let late = Check::warn(Id::Daemon, "asks went on", "give it less to do");
        let both = without_a_part(&given, late);
        assert!(both.says.starts_with("asks went on. "), "{both:?}");
        let advice = both.advice.expect("an advice");
        assert!(advice.contains("hive daemon restart"), "{advice}");
        assert!(advice.ends_with("give it less to do"), "{advice}");
        write(this.made, true);
        let advice = without_a_part(&given, answers.clone()).advice;
        let advice = advice.expect("an advice");
        assert!(advice.starts_with("mend the folder sessions"), "{advice}");
        assert!(!advice.contains("restart"), "{advice}");
        write(this.made ^ 1, false);
        assert_eq!(without_a_part(&given, answers.clone()), answers);
    }

    #[test]
    fn the_roundtrip_skips_where_the_daemon_or_the_database_failed() {
        let folder = std::env::temp_dir();
        let machine = Fake::in_folder(&folder);
        for need in [Id::Daemon, Id::Database] {
            let done = [Check::fail(need, "failed", "mend it")];
            let check = roundtrip(&machine.given(&folder), &done);
            assert_eq!(check.state, State::Skip, "{check:?}");
            assert!(check.says.contains(&need.to_string()), "{check:?}");
        }
    }

    #[test]
    fn a_hook_that_starts_slowly_or_ends_badly_fails() {
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        let program = folder.join("hive-doctor-roundtrip-program");
        let name = "hive-doctor-roundtrip-program".to_owned();
        let bound = Duration::from_secs(u64::from(TIMEOUT));
        let started = |machine: &Fake| {
            let mut findings = Findings::of(Id::Roundtrip);
            hook(&machine.given(&folder), &program, &mut findings);
            findings.check()
        };
        machine
            .children
            .insert(name.clone(), (Some(0), String::new()));
        machine.took = bound;
        assert_eq!(started(&machine).state, State::Pass);
        machine.took = bound + Duration::from_millis(1);
        let slow = started(&machine);
        assert_eq!(slow.state, State::Fail, "{slow:?}");
        assert!(slow.says.contains("more than"), "{slow:?}");
        assert!(
            slow.advice
                .as_deref()
                .is_some_and(|advice| advice.contains("endpoint protection")),
            "{slow:?}"
        );
        machine.took = Duration::ZERO;
        for (code, says) in [(None, "did not end within"), (Some(3), "ended with code 3")] {
            machine.children.insert(name.clone(), (code, String::new()));
            let ended = started(&machine);
            assert_eq!(ended.state, State::Fail, "{ended:?}");
            assert!(ended.says.contains(says), "{ended:?}");
        }
        machine.children.clear();
        let unstarted = started(&machine);
        assert_eq!(unstarted.state, State::Fail, "{unstarted:?}");
        assert!(unstarted.says.contains("did not start"), "{unstarted:?}");
    }

    /// The page of a build of the web UI of the test's own making, which the daemon of the test
    /// serves in place of the files of the build: a build of the tests holds no web UI.
    const PAGE: &[crate::daemon::ui::Asset] = &[crate::daemon::ui::Asset {
        path: "index.html",
        bytes: b"<!doctype html><html><head><title>Hive</title></head></html>",
        content_type: "text/html; charset=utf-8",
    }];

    /// The checks `daemon` and `web` against the real answers of a daemon that serves a page of
    /// the web UI, in a home of the test's own, on a port of its own: the page comes to the doctor
    /// through the client, which takes no answer without the proof of api.json.
    #[test]
    fn the_web_ui_of_a_daemon_passes() {
        use std::sync::{Arc, PoisonError, mpsc};

        use hive_core::clock::{SeededEntropy, SimulatedClock};
        use hive_core::time::Timestamp;
        use hive_testkit::runner::home::Home as TestHome;

        use crate::daemon::diagnostics::Diagnostics;
        use crate::daemon::kept;
        use crate::daemon::listen::{Config, serve, start};

        let test = TestHome::new("doctor-web").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(test.folder(), at).expect("a port of its own");
        let started = start(
            &Config {
                home: test.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .expect("the daemon of the test starts");
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .serving(PAGE);
        let (stop, stops) = tokio::sync::oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        let serving = std::thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        let machine = Fake::in_folder(test.folder());
        let given = machine.given(test.folder());
        let daemon = daemon(&given, &[]);
        let web = web(&given, std::slice::from_ref(&daemon));
        let says = installation(&given);
        let _ = stop.send(());
        let served = end.recv_timeout(Duration::from_secs(30));
        let _ = serving.join();
        assert_ne!(daemon.state, State::Fail, "{daemon:?}");
        assert_eq!(web.state, State::Pass, "{web:?}");
        assert!(says.is_some(), "it says who waits (`checks/spool.rs`)");
        assert!(installation(&given).is_none(), "it ended");
        assert!(
            matches!(served, Ok(Ok(()))),
            "the serving ended well: {served:?}"
        );
    }
}
