//! The check `spool`: whether a hook lies aside that the daemon could not read.
//!
//! The daemon sets a hook aside that it refuses for what it holds, in the folder `unread` of its harness
//! in the spool (`crate::daemon::spool::aside`), where a file lies for a few days and is then removed.
//! One that lies there is a `warn` that names the folder: Hive reads that harness wrong, or something
//! else wrote it. What went since, and what was never kept, as a hook that a crash cut, is said with
//! either state and is no finding, since nobody can look at it any more. A folder that does not list is a
//! `warn` too, and so is a link or a file in the place of such a folder or of the spool: the daemon
//! sets nothing aside there, and what it refuses stays in the spool until the folder is one of the home.
//!
//! `spool` skips where `home` failed.

use super::{Given, needs};
use crate::daemon::spool::aside::{Aside, KEPT_DAYS, asides, links};
use crate::doctor::report::{Check, Id};

/// The check `spool`.
pub fn spool(given: &Given<'_>, done: &[Check]) -> Check {
    if let Some(skip) = needs(done, Id::Spool, Id::Home) {
        return skip;
    }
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

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::spool::{SPOOL, UNREAD};
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;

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
