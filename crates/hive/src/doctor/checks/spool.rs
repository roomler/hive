//! The check `spool`: whether a hook lies aside that the daemon could not read, and whether a session waits for its folder.
//!
//! The daemon sets a hook aside that it refuses for what it holds, in the folder `unread` of its harness
//! in the spool (`crate::daemon::spool::aside`), where a file lies for a few days and is then removed.
//! One that lies there is a `warn` that names the folder: Hive reads that harness wrong, or something
//! else wrote it. What went since, and what was never kept, as a hook that a crash cut, is said with
//! either state and is no finding, since nobody can look at it any more. A folder that does not list is a
//! `warn` too, and so is a link or a file in the place of such a folder or of the spool: the daemon
//! sets nothing aside there, and what it refuses stays in the spool until the folder is one of the home.
//!
//! A session whose folder gives no answer, as on a drive that is away, waits in the spool and is in no list before the folder
//! answers (`crate::daemon::waits`). The files there say how many wait, for how long, and how many inputs are kept and lost,
//! also while no daemon runs, and that is a `warn`. A session waits since its first input came, also where that one had no
//! room and is lost, as `hive status` and `GET /v1/installation` say it. The name of a folder can hold a value of the vault,
//! which the doctor does not read. So it names the folders that the running daemon names, whose sanitizer passed them, and
//! none where no daemon answers. A file of such a session that does not read, and a folder of them that does not list, is
//! said with its place in the home and the error, and has an advice of its own: no drive that comes back helps there.
//!
//! An input that the spool did not take is lost: the spool holds its most bytes, as after days without a daemon, or the disk
//! refused it. The hook program counts each in a file beside the spool (`crate::cli::hook`, What it drops it counts), and
//! the check says how many. The file holds no time, so the check says by the time of the file when the last one was
//! lost. That is a `warn` for [`LOST_FOR_MS`] after it, and is said without one later, since nothing brings such an input back.
//! The file counts what was dropped for other reasons too, such as an input that the daemon refused. That is no word of this check.
//!
//! `spool` skips where `home` failed.

use std::fs;
use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use hive_api::contract::views::SessionsThatWait;
use hive_claude::adapter::HARNESS as CLAUDE_CODE;
use hive_core::time::Timestamp;
use hive_tui::page::words;

use super::daemon::installation;
use super::{Given, needs};
use crate::cli::hook::{Dropped, dropped, dropped_file};
use crate::daemon::spool::aside::{Aside, KEPT_DAYS, asides, links};
use crate::daemon::waits::{BOUNDS, Waits};
use crate::doctor::report::{Check, Id, State};

/// How many of the folders for which sessions wait the check names, and how many of the files that do not read.
const NAMED: usize = 3;

/// How long after the last input that was lost the check warns of it: a week.
pub const LOST_FOR_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The check `spool`.
pub fn spool(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) = needs(done, Id::Spool, Id::Home) {
        return skip;
    }
    let now = given.machine.clock().now();
    let told = || installation(given).and_then(|installation| installation.waits);
    let waits = with_who_waits(unread(given), (&given.home, now), told);
    with_what_was_lost(waits, &given.home, now)
}

/// `check`, with how many inputs the spool of `home` did not take, where the hook program counted any, and when the last
/// one was lost.
fn with_what_was_lost(check: Check, home: &Path, now: Timestamp) -> Check {
    let file = dropped_file(home, CLAUDE_CODE);
    let written = match fs::symlink_metadata(&file).and_then(|file| file.modified()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return check,
        written => written.ok(),
    };
    let last = written
        .and_then(|written| written.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_millis()).ok())
        .and_then(|millis| Timestamp::from_unix_millis(millis).ok());
    let counts = dropped(home, CLAUDE_CODE);
    let of = |why: Dropped| {
        let mut all = Dropped::ALL.iter().zip(counts);
        all.find(|(one, _)| **one == why)
            .map_or(0, |(_, count)| count)
    };
    let (full, unkept) = (of(Dropped::SpoolFull), of(Dropped::Unkept));
    let all = counts
        .iter()
        .fold(0, |all: u64, one| all.saturating_add(*one));
    if all == 0 {
        // The hook program writes the file with a count alone.
        return beside(
            check,
            format!(
                "how many inputs were lost is not known: {} does not read",
                file.display()
            ),
            Some(
                "give that file to the user of the home, who alone may write it, or take it out, which begins the count anew",
            ),
        );
    }
    let lost = full.saturating_add(unkept);
    if lost == 0 {
        return check;
    }
    let inputs = |count: u64| {
        if count == 1 {
            "1 input".to_owned()
        } else {
            format!("{count} inputs")
        }
    };
    let mut whys = Vec::new();
    if full > 0 {
        whys.push(format!("{} as the spool was full", inputs(full)));
    }
    if unkept > 0 {
        whys.push(format!(
            "{} as the disk did not take what a hook wrote",
            inputs(unkept)
        ));
    }
    // The time is that of the last count of any reason.
    let when = last.map_or_else(String::new, |last| {
        let word = if all == lost {
            "the last at"
        } else {
            "none after"
        };
        format!(", {word} {last}")
    });
    let says = format!("hooks lost {}{when}", whys.join(" and "));
    let is_new =
        last.is_none_or(|last| last.unix_millis() > now.unix_millis().saturating_sub(LOST_FOR_MS));
    let mut mends = Vec::new();
    if full > 0 {
        mends.push("let the daemon run, which empties the spool: hive daemon start starts it, and hive daemon status says whether it runs");
    }
    if unkept > 0 {
        mends.push("see that the disk of the home has room and that you may write into the folder spool of the home");
    }
    let advice = format!("{}. What was lost does not come back", mends.join("; "));
    beside(check, says, is_new.then_some(advice.as_str()))
}

/// `check` with something said beside it, which is a warning where it has an advice.
fn beside(check: Check, says: String, advice: Option<&str>) -> Check {
    let says = format!("{}; {says}", check.says);
    match advice {
        None => Check { says, ..check },
        Some(advice) => {
            let before = check
                .advice
                .map_or_else(String::new, |before| format!("{before}; "));
            Check::warn(Id::Spool, says, format!("{before}{advice}"))
        }
    }
}

/// `check`, with the sessions that wait for their folder in `home` at `now`, where any does. `told` asks the daemon for what it
/// says of them, and is asked only then.
fn with_who_waits(
    check: Check,
    (home, now): (&Path, Timestamp),
    told: impl FnOnce() -> Option<SessionsThatWait>,
) -> Check {
    // The lines of the read tell of files that read as well, with bytes that no build of now takes. They are no finding.
    let (waits, _) = Waits::read(home, BOUNDS);
    let (waiting, unread) = (waits.waiting(), waits.does_not_read());
    let mut says = vec![check.says.clone()];
    let mut advice: Vec<String> = Vec::new();
    advice.extend(check.advice.clone().filter(|_| check.state != State::Pass));
    if let Some(first) = waiting.iter().map(|one| one.first).min() {
        let kept: usize = waiting.iter().map(|one| one.inputs).sum();
        let lost: u64 = waiting.iter().map(|one| one.lost).sum();
        let long = words::since(first, now);
        let who = match waiting.len() {
            1 => format!("1 session stands in no list yet, for {long}: its folder gives no answer"),
            count => {
                format!(
                    "{count} sessions stand in no list yet, the first for {long}: their folders give no answer"
                )
            }
        };
        let lost = if lost > 0 {
            format!(", {lost} lost")
        } else {
            String::new()
        };
        says.push(format!("{who}, {kept} kept{lost}"));
        let told = told();
        says.extend(
            told.iter()
                .flat_map(|told| folders_of(told, waits.are_listed())),
        );
        advice.push("bring back the drive or the share on which the folder lies. Once a folder answers, as with its drive back, what is kept is filed".to_owned());
    }
    if !unread.is_empty() {
        says.push(match unread.len() {
            1 => "1 file or folder of sessions that wait does not read".to_owned(),
            count => format!("{count} files or folders of sessions that wait do not read"),
        });
        says.extend(unread.iter().take(NAMED).cloned());
        if unread.len() > NAMED {
            says.push(format!("and {} more", unread.len() - NAMED));
        }
        advice.push("let the user of the home read each of these files and folders, and end a program that holds one. Remove none of them: it holds what came of a session".to_owned());
    }
    if says.len() == 1 {
        return check;
    }
    Check::warn(Id::Spool, says.join("; "), advice.join("; "))
}

/// The folders that the daemon names, each once, and of how many sessions it names none. It gives the first sessions alone, and
/// leaves out a folder that its sanitizer does not pass. So where it names not all, those said to be more are the least.
///
/// The daemon counts a session whose file does not read, and the check counts it among the files. So the number is said by
/// itself and never as one of those that the check counted. It is the least where not `all_listed`: nobody knows of the sessions
/// in a folder that does not list.
fn folders_of(told: &SessionsThatWait, all_listed: bool) -> Vec<String> {
    let mut folders: Vec<&str> = Vec::new();
    let named = told.first.iter().filter_map(|one| one.folder.as_ref());
    let mut unnamed = usize::try_from(told.count).unwrap_or(usize::MAX);
    for folder in named {
        unnamed = unnamed.saturating_sub(1);
        if !folders.contains(&folder.as_str()) {
            folders.push(folder.as_str());
        }
    }
    let mut says = Vec::new();
    if !folders.is_empty() {
        let least = if unnamed > 0 { "at least " } else { "" };
        let more = match folders.len().saturating_sub(NAMED) {
            0 => String::new(),
            more => format!(" and {least}{more} more"),
        };
        folders.truncate(NAMED);
        says.push(format!("no answer from {}{more}", folders.join(", ")));
    }
    if unnamed > 0 {
        says.push(if folders.is_empty() {
            "the daemon names no folder".to_owned()
        } else {
            let least = if all_listed { "" } else { "at least " };
            let sessions = if unnamed == 1 { "session" } else { "sessions" };
            format!("the daemon names no folder for {least}{unnamed} {sessions}")
        });
    }
    says
}

/// What lies aside unread.
fn unread(given: &Given<'_>) -> Check {
    let read = asides(&given.home).and_then(|asides| Ok((asides, links(&given.home)?)));
    let (asides, links) = match read {
        Ok(read) => read,
        Err(error) => {
            return Check::warn(
                Id::Spool,
                format!("the spool of the hooks does not list: {error}"),
                "give the folder spool of the home back to the user of the home",
            );
        }
    };
    let went: Vec<String> = asides.iter().filter_map(went).collect();
    let lies: Vec<String> = asides.iter().filter_map(lies).collect();
    let says = |first: String| {
        let all: Vec<String> = [first].into_iter().chain(went).collect();
        all.join("; ")
    };
    if !links.is_empty() {
        let links: Vec<String> = links
            .iter()
            .map(|link| link.display().to_string())
            .collect();
        let links = format!(
            "Hive sets nothing aside where a link or a file stands in the place of a folder of the spool: {}",
            links.join(", ")
        );
        return Check::warn(
            Id::Spool,
            says(
                [links]
                    .into_iter()
                    .chain(lies)
                    .collect::<Vec<_>>()
                    .join("; "),
            ),
            "put a folder of its own in that place: what the link leads to stays as it is",
        );
    }
    if lies.is_empty() {
        return Check::pass(Id::Spool, says("no hook lies aside unread".to_owned()));
    }
    Check::warn(
        Id::Spool,
        says(lies.join("; ")),
        format!(
            "look at the files there, each of which goes after {KEPT_DAYS} days: Hive reads this harness wrong, or something else wrote them"
        ),
    )
}

/// What lies aside, or `None` where nothing does.
fn lies(aside: &Aside) -> Option<String> {
    (aside.files > 0).then(|| {
        format!(
            "{} that the daemon could not read, in {}: {} bytes",
            of(aside.files, &aside.harness),
            aside.folder.display(),
            aside.bytes
        )
    })
}

/// What went, or `None` where nothing did.
fn went(aside: &Aside) -> Option<String> {
    let gone = aside.gone;
    let removed = (gone.files > 0).then(|| {
        format!(
            "{} removed for age or for the size of the folder ({} bytes)",
            of(gone.files, &aside.harness),
            gone.bytes
        )
    });
    let torn = (gone.torn > 0).then(|| {
        format!(
            "{} cut or too long, and never kept ({} bytes)",
            of(gone.torn, &aside.harness),
            gone.torn_bytes
        )
    });
    let said: Vec<String> = removed.into_iter().chain(torn).collect();
    (!said.is_empty()).then(|| said.join("; "))
}

/// So many hooks of a harness.
fn of(files: u64, harness: &str) -> String {
    let hooks = if files == 1 { "hook" } else { "hooks" };
    format!("{files} {hooks} of {harness}")
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use hive_api::contract::views::SessionThatWaits;
    use hive_core::event::workspace::Folder;
    use hive_core::id::SessionId;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::spool::{Note, SPOOL, UNREAD};
    use crate::daemon::stamp::{SEED_BYTES, Stamp};
    use crate::daemon::waits::{Bounds, Input, Kept, Said};
    use crate::doctor::testing::Fake;

    const HARNESS: &str = "claude-code";
    const MINUTE: i64 = 60_000;

    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + minutes * MINUTE).expect("a time")
    }

    fn session(n: u8) -> SessionId {
        format!("019af463-8f9b-7007-8203-0405060708{n:02}")
            .parse()
            .expect("a session")
    }

    /// What is said of a hook whose session waits for `folder`, and nothing more, as its file holds it.
    fn said(folder: &str) -> Said {
        let said = serde_json::json!({"kind": "hook", "folder": folder});
        serde_json::from_value(said).expect("it reads")
    }

    /// Input `n` of a session comes at that minute, for a folder of that name.
    fn comes(home: &Home, bounds: Bounds, of: SessionId, (n, folder): (i64, &str)) -> Kept {
        let (mut waits, _) = Waits::open(home.folder(), bounds);
        let input = Input {
            stamp: Stamp {
                at: at(n),
                seed: [u8::try_from(n).expect("a small number"); SEED_BYTES],
            },
            said: said(folder),
            note: Note::default(),
            body: b"{}".to_vec(),
        };
        waits.keep((HARNESS, of), &input).expect("it is written")
    }

    /// What the daemon says of `count` sessions that wait, the first of them for `folders`, each named or not.
    fn told(count: u32, folders: &[Option<&str>]) -> SessionsThatWait {
        let first = folders.iter().map(|folder| SessionThatWaits {
            session: session(1),
            harness: HARNESS.to_owned().try_into().expect("a harness"),
            folder: folder.map(|folder| Folder::new(folder.to_owned()).expect("a folder")),
            since: at(0),
            kept: 1,
            lost: None,
        });
        SessionsThatWait {
            count,
            first: first.collect(),
        }
    }

    /// What the hook program counted as lost is said, with the time of the file, and warns for a week after it. What it
    /// dropped for another reason is no word of the check, and a count that does not read is said.
    #[test]
    fn what_a_full_spool_lost_warns_for_a_week() {
        let home = Home::new("doctor-spool-lost").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let clean = spool(&given, &[]);
        assert_eq!(clean.state, State::Pass, "{clean:?}");
        let file = dropped_file(home.folder(), HARNESS);
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folder of the spool");
        let counted = |text: &str| {
            crate::daemon::home::write_own(&file, text.as_bytes()).expect("a count");
            let millis = u64::try_from(at(0).unix_millis()).expect("a time");
            let written = UNIX_EPOCH + std::time::Duration::from_millis(millis);
            let opened = fs::OpenOptions::new()
                .write(true)
                .open(&file)
                .expect("it opens");
            opened.set_modified(written).expect("its time");
        };
        let week = LOST_FOR_MS / MINUTE;
        let after = |minutes: i64| with_what_was_lost(clean.clone(), home.folder(), at(minutes));
        counted("spool_full 12\n");
        let says = format!(
            "{}; hooks lost 12 inputs as the spool was full, the last at {}",
            clean.says,
            at(0)
        );
        for (minutes, state) in [
            (1, State::Warn),
            (week - 1, State::Warn),
            (week, State::Pass),
        ] {
            let check = after(minutes);
            assert_eq!(check.state, state, "{minutes}: {check:?}");
            assert_eq!(check.says, says, "{minutes}");
            assert_eq!(check.advice.is_some(), state == State::Warn, "{check:?}");
        }
        assert!(
            after(1)
                .advice
                .is_some_and(|advice| advice.contains("hive daemon start")),
            "what empties the spool is said"
        );
        counted("too_large 2\nspool_full 1\nunkept 3\n");
        let both = after(1);
        let advice = both.advice.unwrap_or_default();
        for mends in ["hive daemon start", "the disk of the home has room"] {
            assert!(advice.contains(mends), "{mends}: {advice}");
        }
        let both = both.says;
        assert!(
            both.ends_with(&format!(
                "hooks lost 1 input as the spool was full and 3 inputs as the disk did not take what a hook wrote, none after {}",
                at(0)
            )),
            "{both}"
        );
        // What the disk refused is lost as well where the spool was never full, and no daemon helps there.
        counted("unkept 3\n");
        let disk = after(1);
        assert_eq!(disk.state, State::Warn, "{disk:?}");
        assert_eq!(
            disk.says,
            format!(
                "{}; hooks lost 3 inputs as the disk did not take what a hook wrote, the last at {}",
                clean.says,
                at(0)
            )
        );
        let advice = disk.advice.unwrap_or_default();
        assert!(
            advice.contains("the disk of the home has room")
                && !advice.contains("hive daemon start"),
            "{advice}"
        );
        counted("refused 4\n");
        assert_eq!(after(1), clean, "nothing that the spool did not take");
        counted("no count");
        let unread = after(week * 2);
        assert_eq!(unread.state, State::Warn, "{unread:?}");
        assert!(unread.says.contains("does not read"), "{unread:?}");
        // The check itself says it, beside what it found before.
        counted("spool_full 12\n");
        assert!(spool(&given, &[]).says.contains("hooks lost 12 inputs"));
        let warned = Check::warn(Id::Spool, "a hook lies aside", "look at it");
        let advice = with_what_was_lost(warned, home.folder(), at(1)).advice;
        assert!(
            advice.is_some_and(|advice| advice.starts_with("look at it; let the daemon run")),
            "both are advised"
        );
    }

    /// Sessions that wait for their folder warn, by the files alone: how many, for how long, what is kept and what was lost. Their
    /// folders are named where the daemon names them, and by no other word.
    #[test]
    fn a_session_that_waits_for_its_folder_warns() {
        let home = Home::new("doctor-spool-waits").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let clean = unread(&given);
        let found = |told: &dyn Fn() -> Option<SessionsThatWait>| {
            with_who_waits(unread(&given), (home.folder(), at(192)), told)
        };
        let nobody: &dyn Fn() -> _ = &|| panic!("nobody waits, and nobody is asked");
        assert_eq!(found(nobody), clean);

        let (one, other) = (session(1), session(2));
        assert_eq!(comes(&home, BOUNDS, one, (0, "/work/planted")), Kept::Waits);
        assert_eq!(comes(&home, BOUNDS, one, (1, "/work/planted")), Kept::Waits);
        let waits = found(&|| None);
        assert_eq!(waits.state, State::Warn);
        assert_eq!(
            waits.says,
            "no hook lies aside unread; 1 session stands in no list yet, for 3h12m: its folder gives no answer, 2 kept"
        );
        assert!(
            waits
                .advice
                .is_some_and(|advice| advice.starts_with("bring back"))
        );

        let none = Bounds {
            of_one: 1,
            of_all: 1,
        };
        assert_eq!(comes(&home, none, other, (2, "/work/planted")), Kept::Lost);
        let folders = ["/srv/a", "/srv/b", "/srv/a", "/srv/c", "/srv/d"].map(Some);
        let named = found(&|| Some(told(5, &folders)));
        assert_eq!(
            named.says,
            "no hook lies aside unread; 2 sessions stand in no list yet, the first for 3h12m: their folders give no answer, 2 kept, 1 lost; no answer from /srv/a, /srv/b, /srv/c and 1 more"
        );
        let alone = spool(&given, &[]).says;
        assert!(alone.contains("2 sessions stand in no list yet"), "{alone}");
        assert!(!alone.contains("planted"), "{alone}");

        // A hook lies aside too, and the file of one that waits does not read.
        let harness = home.folder().join(SPOOL).join(HARNESS);
        fs::create_dir_all(harness.join(UNREAD)).expect("the folder of the unread");
        fs::write(harness.join(UNREAD).join("masked-1.hook"), "{}").expect("a hook");
        let file = harness.join("waits").join(format!("{one}.log"));
        fs::remove_file(&file).expect("it goes");
        fs::create_dir(&file).expect("a folder in its place");
        let both = found(&|| None);
        for part in [
            "1 hook of claude-code that",
            "1 session stands in no list yet",
            "; 1 file or folder of sessions that wait does not read; ",
        ] {
            assert!(both.says.contains(part), "{part}: {both:?}");
        }
        let advice = both.advice.unwrap_or_default();
        let at = |part: &str| {
            advice
                .find(part)
                .unwrap_or_else(|| panic!("{part}: {advice}"))
        };
        assert!(
            at("7 days") < at("bring back") && at("bring back") < at("Remove none"),
            "{advice}"
        );
    }

    /// A session waits since its first input came, as the list of the daemon says it: also where that one had no room, and also
    /// where another session has the oldest input that is kept.
    #[test]
    fn a_session_waits_since_its_first_input_also_where_that_one_is_lost() {
        let home = Home::new("doctor-spool-first").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let found = || with_who_waits(unread(&given), (home.folder(), at(192)), || None).says;
        let none = Bounds {
            of_one: 1,
            of_all: 1,
        };
        let (one, other) = (session(1), session(2));
        assert_eq!(comes(&home, none, one, (0, "/work/shop")), Kept::Lost);
        assert_eq!(comes(&home, BOUNDS, one, (120, "/work/shop")), Kept::Waits);
        assert_eq!(
            found(),
            "no hook lies aside unread; 1 session stands in no list yet, for 3h12m: its folder gives no answer, 1 kept, 1 lost"
        );
        assert_eq!(comes(&home, BOUNDS, other, (60, "/work/shop")), Kept::Waits);
        assert_eq!(
            found(),
            "no hook lies aside unread; 2 sessions stand in no list yet, the first for 3h12m: their folders give no answer, 2 kept, 1 lost"
        );
    }

    /// Where the file of a session does not read, the daemon counts one session more than the check does. So the number of those
    /// without a folder is no part of the number before it, and it is exact. It is the least where a folder of them does not list.
    #[test]
    fn the_sessions_without_a_folder_are_counted_as_the_least_where_a_folder_does_not_list() {
        let home = Home::new("doctor-spool-least").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let found = || {
            with_who_waits(unread(&given), (home.folder(), at(9)), || {
                Some(told(2, &[Some("/srv/a")]))
            })
            .says
        };
        let starts = "no hook lies aside unread; 1 session stands in no list yet, for 9m: its folder gives no answer, 1 kept; no answer from /srv/a; the daemon names no folder for";
        assert_eq!(
            comes(&home, BOUNDS, session(1), (0, "/work/shop")),
            Kept::Waits
        );
        assert_eq!(found(), format!("{starts} 1 session"));

        let unread = "1 file or folder of sessions that wait does not read; ";
        let of = home.folder().join(SPOOL).join(HARNESS).join("waits");
        let file = of.join(format!("{}.log", session(2)));
        fs::create_dir(&file).expect("a folder in the place of a file");
        let one = found();
        assert!(
            one.starts_with(&format!("{starts} 1 session; {unread}")),
            "{one}"
        );
        assert!(one.contains(&file.display().to_string()), "{one}");
        fs::remove_dir(&file).expect("it goes");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;

            // The folder of another harness, so that the session above is known.
            let shut = home.folder().join(SPOOL).join("shop").join("waits");
            fs::create_dir_all(&shut).expect("a folder of sessions that wait");
            let mode = |mode| fs::set_permissions(&shut, fs::Permissions::from_mode(mode));
            mode(0o000).expect("it does not list");
            // The rights hold back no root.
            let is_shut = fs::read_dir(&shut).is_err();
            let folder = found();
            mode(0o700).expect("it lists");
            if is_shut {
                let least = format!("{starts} at least 1 session; {unread}");
                assert!(folder.starts_with(&least), "{folder}");
                assert!(folder.contains(&shut.display().to_string()), "{folder}");
            }
        }
    }

    /// The folders that the daemon names, with "at least" where it does not name all, and a word for those that it does not name.
    #[test]
    fn the_folders_that_the_daemon_names_are_said_and_that_it_names_no_more() {
        let four = ["/srv/a", "/srv/b", "/srv/c", "/srv/d"].map(Some);
        let named = "no answer from /srv/a, /srv/b, /srv/c and";
        assert_eq!(
            folders_of(&told(4, &four), true),
            [format!("{named} 1 more")]
        );
        assert_eq!(
            folders_of(&told(60, &four), true),
            [
                format!("{named} at least 1 more"),
                "the daemon names no folder for 56 sessions".to_owned()
            ]
        );
        assert_eq!(
            folders_of(&told(2, &[Some("/srv/a"), None]), true),
            [
                "no answer from /srv/a",
                "the daemon names no folder for 1 session"
            ]
        );
        assert_eq!(
            folders_of(&told(60, &four), false)[1],
            "the daemon names no folder for at least 56 sessions"
        );
        assert_eq!(
            folders_of(&told(1, &[None]), true),
            ["the daemon names no folder"]
        );
    }

    /// Where the files of sessions that wait do not read, each is said with its place and the error, a few of them by name. So
    /// is their folder where it does not list. No drive helps there, so the advice speaks of none, and nobody asks the daemon.
    #[test]
    fn a_file_of_a_session_that_waits_and_does_not_read_is_named() {
        let home = Home::new("doctor-spool-unread").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let found = || {
            with_who_waits(unread(&given), (home.folder(), at(9)), || {
                panic!("no folder is known, and nobody is asked")
            })
        };
        let of = home.folder().join(SPOOL).join(HARNESS).join("waits");
        let place = |n: u8| of.join(format!("{}.log", session(n)));
        fs::create_dir_all(place(1)).expect("a folder in the place of a file");
        // One that reads holds bytes of no input, and is no finding.
        fs::write(place(9), "of a later build").expect("a file");
        let one = found();
        assert_eq!(one.state, State::Warn);
        let start = format!(
            "no hook lies aside unread; 1 file or folder of sessions that wait does not read; the inputs of a session that waits for its folder do not read now, {}: ",
            place(1).display()
        );
        assert!(one.says.starts_with(&start), "{one:?}");
        assert!(one.says.len() > start.len(), "the error: {one:?}");
        assert!(
            !one.says.contains(&place(9).display().to_string()),
            "{one:?}"
        );
        let advice = one.advice.unwrap_or_default();
        assert!(advice.starts_with("let the user of the home"), "{advice}");
        assert!(!advice.contains("drive"), "{advice}");

        for n in 2..=5 {
            fs::create_dir(place(n)).expect("a folder in the place of a file");
        }
        let five = found().says;
        assert!(
            five.contains("; 5 files or folders of sessions that wait do not read; "),
            "{five}"
        );
        assert!(five.contains(&place(3).display().to_string()), "{five}");
        assert!(!five.contains(&place(4).display().to_string()), "{five}");
        assert!(five.ends_with("; and 2 more"), "{five}");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;

            let mode = |mode| fs::set_permissions(&of, fs::Permissions::from_mode(mode));
            mode(0o000).expect("it does not list");
            let refused = fs::read_dir(&of).err();
            let folder = found();
            mode(0o700).expect("it lists");
            // The rights hold back no root.
            if let Some(error) = refused {
                assert_eq!(folder.state, State::Warn);
                assert_eq!(
                    folder.says,
                    format!(
                        "no hook lies aside unread; 1 file or folder of sessions that wait does not read; the sessions that wait for their folder do not list now, {}: {error}",
                        of.display()
                    )
                );
            }
        }
    }

    /// The check asks the daemon of the home for the folders: one that answers with sessions that wait has them named.
    #[test]
    fn the_folders_come_from_the_daemon_that_answers() {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::net::{Ipv4Addr, TcpListener};

        use hive_api::contract::MAJOR;
        use hive_api::contract::door::{ApiFile, Token};
        use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};

        let home = Home::new("doctor-spool-asks").expect("a home of the test");
        assert_eq!(
            comes(&home, BOUNDS, session(1), (0, "/work/planted")),
            Kept::Waits
        );
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let file = ApiFile {
            api: MAJOR,
            port: listener.local_addr().expect("its address").port(),
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        };
        crate::daemon::home::write_api_file(home.folder(), &file).expect("api.json");
        let mut body = crate::cli::look::fake::installation("UTC");
        body["waits"] = serde_json::to_value(told(1, &[Some("/srv/a")])).expect("JSON");
        let body = body.to_string();
        // It answers each request with the installation, for as long as the test runs.
        std::thread::spawn(move || {
            for mut stream in listener.incoming().map_while(Result::ok) {
                let lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let head: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                let mut fields = head.iter().filter_map(|line| line.split_once(": "));
                let nonce = fields.find(|(name, _)| name.eq_ignore_ascii_case(NONCE));
                let Some(nonce) = nonce.and_then(|(_, nonce)| Nonce::read(nonce)) else {
                    continue;
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\n{PROOF}: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    file.proof.prove(&nonce),
                    body.len()
                );
            }
        });
        let machine = Fake::in_folder(home.folder());
        let found = spool(&machine.given(home.folder()), &[]);
        assert!(
            found.says.ends_with("1 kept; no answer from /srv/a"),
            "{found:?}"
        );
    }

    #[test]
    fn a_hook_that_lies_aside_warns_and_what_went_is_said() {
        let home = Home::new("doctor-spool").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let found = || spool(&given, &[]);
        let clean = "no hook lies aside unread";
        assert_eq!((found().state, &*found().says), (State::Pass, clean));

        let harness = home.folder().join(SPOOL).join("claude-code");
        let unread = harness.join(UNREAD);
        fs::create_dir_all(&unread).expect("the folder of the unread");
        assert_eq!((found().state, &*found().says), (State::Pass, clean));
        let (one, other) = (unread.join("masked-1.hook"), unread.join("masked-2.hook"));
        fs::write(&one, "{}").expect("a hook");
        fs::write(&other, "none").expect("a hook");
        let lies = found();
        assert_eq!(lies.state, State::Warn, "{lies:?}");
        let folder = unread.display().to_string();
        assert!(lies.says.starts_with("2 hooks of claude-code"), "{lies:?}");
        assert!(
            lies.says.contains(&folder) && lies.says.ends_with("6 bytes"),
            "{lies:?}"
        );
        assert!(lies.advice.is_some_and(|advice| advice.contains("7 days")));

        fs::remove_file(one).expect("it went");
        let one = found();
        assert_eq!(one.state, State::Warn, "{one:?}");
        assert!(one.says.starts_with("1 hook of claude-code"), "{one:?}");
        fs::remove_file(other).expect("it went");
        let count = harness.with_file_name("claude-code.count");
        fs::write(count, "unread 3 70 2 9\n").expect("the count");
        let went = found();
        assert_eq!(went.state, State::Pass, "{went:?}");
        for part in [
            clean,
            "3 hooks of claude-code removed",
            "(70 bytes)",
            "2 hooks of claude-code cut",
            "(9 bytes)",
        ] {
            assert!(went.says.contains(part), "{part}: {went:?}");
        }

        // Where others went before, one that lies aside warns all the same, and both are said.
        fs::write(unread.join("masked-3.hook"), "{}").expect("a hook");
        let both = found();
        assert_eq!(both.state, State::Warn, "{both:?}");
        for part in [
            "1 hook of claude-code that",
            "3 hooks of claude-code removed",
        ] {
            assert!(both.says.contains(part), "{part}: {both:?}");
        }
    }

    /// A link at `link` to the folder `target`: a junction on Windows, which each user may make.
    fn link_to_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).expect("the link is made");
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written with the
            // separator of the system alone.
            let made = std::process::Command::new("cmd")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(link.components().collect::<std::path::PathBuf>())
                .arg(target.components().collect::<std::path::PathBuf>())
                .output()
                .expect("mklink runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    #[test]
    fn a_link_in_the_place_of_a_folder_warns_and_is_named() {
        let home = Home::new("doctor-spool-link").expect("a home of the test");
        let elsewhere = Home::new("doctor-spool-elsewhere").expect("a folder of a person");
        fs::write(elsewhere.folder().join("letter.txt"), "a letter").expect("a file of a person");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        let spool_of = home.folder().join(SPOOL);
        let other = spool_of.join("claude-code").join(UNREAD);
        fs::create_dir_all(&other).expect("the folder of the unread");
        fs::write(other.join("masked-1.hook"), "{}").expect("a hook");
        let unread = spool_of.join("shop").join(UNREAD);
        fs::create_dir_all(spool_of.join("shop")).expect("the folder of a harness");
        link_to_folder(elsewhere.folder(), &unread);
        let linked = spool(&given, &[]);
        assert_eq!(linked.state, State::Warn, "{linked:?}");
        for part in [&*unread.display().to_string(), "1 hook of claude-code that"] {
            assert!(linked.says.contains(part), "{part}: {linked:?}");
        }
        assert!(!linked.says.contains("of shop"), "{linked:?}");
        assert!(
            linked
                .advice
                .is_some_and(|advice| advice.contains("a folder of its own"))
        );

        let away = Home::new("doctor-spool-away").expect("a home of the test");
        link_to_folder(elsewhere.folder(), &away.folder().join(SPOOL));
        let machine = Fake::in_folder(away.folder());
        let linked = spool(&machine.given(away.folder()), &[]);
        assert_eq!(linked.state, State::Warn, "{linked:?}");
        let place = away.folder().join(SPOOL).display().to_string();
        assert!(linked.says.contains(&place), "{linked:?}");
    }

    #[test]
    fn a_spool_that_does_not_list_warns_and_a_home_that_failed_skips() {
        let home = Home::new("doctor-spool-shut").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        fs::write(home.folder().join(SPOOL), "no folder").expect("a file in its place");
        let shut = spool(&given, &[]);
        assert_eq!(shut.state, State::Warn, "{shut:?}");
        assert!(shut.says.contains("does not list"), "{shut:?}");
        let failed = Check::fail(Id::Home, "it is not there", "make it");
        assert_eq!(spool(&given, &[failed]).state, State::Skip);
    }
}
