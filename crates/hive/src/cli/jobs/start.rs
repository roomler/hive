//! `hive jobs run <job>`: starts one of Hive's own jobs by hand.
//!
//! It leaves a mark in the home (`crate::scheduler::started`), which the scheduler of the daemon takes
//! at its next look, and the job fires as it does at its times: the firing stands in the log and in
//! `hive jobs`. It asks no daemon. Where none runs, the mark waits for its start. A daemon that read
//! `jobs.toml` before the job was switched on there reads it again at the mark.
//!
//! Only a job that `jobs.toml` switches on is started, and only one that comes at the times of a rule:
//! a job that watches runs or sessions fires for each of them by itself. One whose work this build does
//! not do yet (`crate::scheduler::JOINED`) is not started either, since its firing would do nothing.
//!
//! The code is 0 where the mark stands, 1 where it could not be written or `jobs.toml` does not read, and
//! 2 where the words are wrong, or the job is unknown, off, not built, or none that a person starts.

use std::path::Path;

use hive_orch::jobs::settings::{FILE, Settings};
use hive_orch::jobs::{Jobs, NotStarted, retention};
use hive_orch::timers::plan::LOOK_EVERY;
use hive_orch::timers::record::JobName;

use crate::cli::code::Code;
use crate::cli::out::shown;
use crate::cli::words::{Call, Command, Kind, Run, Value, Word};
use crate::scheduler::{JOINED, started};

/// The command.
pub const COMMAND: Command = Command {
    name: "run",
    phase: 2,
    block: "B34",
    kind: Kind::Local,
    about: "Starts a job by hand, at the next look of the daemon.",
    words: &[Word {
        name: "<job>",
        value: Value::Text("job"),
        many: false,
        required: true,
        about: "The job, as hive jobs names it. jobs.toml has to switch it on.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

fn run(call: &mut Call<'_, '_>) -> Code {
    // A local command runs without a home, and this one would write into the folder it stands in.
    let (code, said) = if call.home.as_os_str().is_empty() {
        (Code::Failed, "no home: set HIVE_HOME".to_owned())
    } else {
        start(
            call.home,
            call.parsed.one("<job>").unwrap_or_default(),
            JOINED,
        )
    };
    if code == Code::Done {
        return shown(call.out.text(&format!("{said}\n")));
    }
    let _ = writeln!(call.errors, "{}: {said}", call.command());
    code
}

/// Starts the job of a name in a build that joined the seams of `joined`: the code, and what it says.
fn start(home: &Path, word: &str, joined: &[&str]) -> (Code, String) {
    let text = match std::fs::read_to_string(home.join(FILE)) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return (Code::Failed, format!("{FILE} does not read: {error}.")),
    };
    let (settings, unread) = Settings::of_home(text.as_deref());
    if let Some(unread) = unread {
        return (Code::Failed, format!("{unread}."));
    }
    let jobs = Jobs::of(&settings);
    let Ok(name) = word.parse::<JobName>() else {
        return unknown(&jobs);
    };
    let startable = jobs.startable(&name);
    let is_on_and_not_built = match startable {
        Ok(()) => !joined.contains(&name.as_str()),
        // Its own block keeps it off, whatever the file says.
        Err(NotStarted::Off) => name.as_str() == retention::NAME && settings.retention.on,
        Err(_) => false,
    };
    if is_on_and_not_built {
        let says = format!(
            "the job {name} is on in {FILE}, and this build does not run it yet. Nothing was started."
        );
        return (Code::Words, says);
    }
    match startable {
        Ok(()) => match started::leave(home, &name) {
            Ok(()) => {
                let within = LOOK_EVERY.as_secs();
                let says = format!(
                    "The job {name} starts within {within} seconds where the daemon runs, else at its start. Where it runs already, it is not started again. hive jobs shows it."
                );
                (Code::Done, says)
            }
            Err(error) => (
                Code::Failed,
                format!("the start could not be left in the home: {error}."),
            ),
        },
        Err(NotStarted::Unknown) => unknown(&jobs),
        Err(NotStarted::Off) => (
            Code::Words,
            format!(
                "the job {name} is off. These lines of {FILE} in the home switch it on:\n\n[{name}]\non = true"
            ),
        ),
        Err(NotStarted::ByItself) => (
            Code::Words,
            format!(
                "the job {name} watches runs or sessions and starts for each of them by itself."
            ),
        ),
    }
}

/// What is said of a name that no job has.
fn unknown(jobs: &Jobs) -> (Code, String) {
    let mut names: Vec<String> = jobs.all().iter().map(ToString::to_string).collect();
    names.sort_unstable();
    (
        Code::Words,
        format!("no job has this name. The jobs are {}.", names.join(", ")),
    )
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::cli::out::Style;
    use crate::cli::words::Streams;

    /// The seams of a build that does the work of both.
    const BOTH: &[&str] = &["limits", "proposals"];

    fn stands(home: &Home, name: &str) -> bool {
        started::stands(home.folder(), &name.parse().expect("a name")).expect("it can be said")
    }

    #[test]
    fn a_job_that_is_on_gets_its_mark_and_no_other_does() {
        let home = Home::new("jobs-run").expect("a home");
        // With no jobs.toml every job is off.
        let (code, said) = start(home.folder(), "proposals", BOTH);
        assert_eq!(code, Code::Words);
        assert!(said.contains("[proposals]\non = true"), "{said}");
        let on = "[proposals]\non = true\n[analysis]\non = true\n[retention]\non = true\n";
        std::fs::write(home.folder().join(FILE), on).expect("the file");
        for (word, says) in [
            ("analysis", "by itself"),
            ("limits", "is off"),
            (
                "nothing",
                "The jobs are analysis, cache, handoff, limits, proposals, retention.",
            ),
            ("No Job", "no job has this name"),
            ("../proposals", "no job has this name"),
            ("retention", "this build does not run it yet"),
        ] {
            let (code, said) = start(home.folder(), word, BOTH);
            assert_eq!(code, Code::Words, "{word}: {said}");
            assert!(said.contains(says), "{word}: {said}");
        }
        assert!(!home.folder().join(started::FOLDER).exists(), "no mark yet");
        for _ in 0..2 {
            assert_eq!(start(home.folder(), "proposals", BOTH).0, Code::Done);
            assert!(stands(&home, "proposals") && !stands(&home, "limits"));
        }
        std::fs::write(home.folder().join(FILE), "[proposals]\non = 3\n").expect("the file");
        assert_eq!(start(home.folder(), "proposals", BOTH).0, Code::Failed);
    }

    /// The command as the binary runs it: whether its code is that of wrong words, and what it wrote.
    fn ran(home: Option<&Home>, words: &[&str]) -> (bool, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut streams = Streams {
            input: &mut std::io::empty(),
            output: &mut output,
            errors: &mut errors,
        };
        let place = home.map(|home| home.folder().to_owned());
        let words: Vec<&str> = ["jobs", "run"].iter().chain(words).copied().collect();
        let style = || Style::PLAIN;
        let code = crate::cli::run_with(crate::cli::COMMANDS, &words, place, &style, &mut streams);
        let is_refused = format!("{code:?}") == format!("{:?}", ExitCode::from(2));
        let both = [output, errors].concat();
        (is_refused, String::from_utf8(both).expect("text"))
    }

    #[test]
    fn a_word_behind_the_job_and_a_job_that_is_not_built_start_nothing() {
        let home = Home::new("jobs-words").expect("a home");
        let on = "[limits]\non = true\n[retention]\non = true\n[proposals]\non = true\n";
        std::fs::write(home.folder().join(FILE), on).expect("the file");
        for (words, says) in [
            (&["limits", "--dry-run"][..], "--dry-run"),
            (&["limits", "retention"], "retention"),
            (&["--json", "limits"], "--json"),
            (&[], "<job>"),
            // No seam of the three is joined.
            (&["limits"], "this build does not run it yet"),
            (&["proposals"], "this build does not run it yet"),
            (&["retention"], "this build does not run it yet"),
        ] {
            let (is_refused, said) = ran(Some(&home), words);
            assert!(is_refused && said.contains(says), "{words:?}: {said}");
        }
        let (_, help) = ran(Some(&home), &["limits", "--help"]);
        assert!(help.contains("hive jobs run"), "{help}");
        assert!(!home.folder().join(started::FOLDER).exists(), "no mark");
        let (_, said) = ran(None, &["limits"]);
        assert!(said.contains("no home"), "{said}");
    }
}
