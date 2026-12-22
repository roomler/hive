//! Windows: a scheduled task of the user, started at the user's logon, which needs no elevation.
//!
//! The task is registered from its XML ([`task_xml`]) with `schtasks.exe /Create /XML <file> /TN
//! <name> /F`, and removed with `/Delete /TN <name> /F`. The XML names:
//!
//! - a logon trigger of the user alone (`<LogonTrigger><UserId>`), which a user may make without
//!   elevation, where a trigger of any user needs it;
//! - the principal: the user, `InteractiveToken`, `LeastPrivilege`;
//! - the user, in both places, by the SID of the token of this process
//!   ([`crate::daemon::home::user_sid`]), and by no name: the variables that name a user are what
//!   the program above set, and a session of OpenSSH has the workgroup in `USERDOMAIN`, which is
//!   the domain of no account, so the Task Scheduler refused the task;
//! - the settings: `DisallowStartIfOnBatteries` and `StopIfGoingOnBatteries` false,
//!   `ExecutionTimeLimit` `PT0S` (none), `MultipleInstancesPolicy` `IgnoreNew`,
//!   `RestartOnFailure` three times a minute apart, `Hidden`, and `Priority` 5, that of a
//!   program that the user starts, where the default of a task, 7, is below it;
//! - the action: the program by its full path with `daemon --detached`, and the home where it is
//!   not the default one (`--home`), through the arguments of `hive` alone, so no shell runs.
//!
//! The daemon of a task shows no window. The manifest of the program (`build.rs`) asks Windows for
//! no console where the program is started without one, so the Task Scheduler gives the daemon none,
//! and the daemon waits for no terminal to open. A Windows before Windows 11 24H2 and Windows Server
//! 2025 does not know that policy and gives the daemon a console, which `--detached` lets go of as
//! the first act of the daemon (`FreeConsole`), so there a window may show for an instant at logon.
//! The daemon of a task stays the process of its task, so the task sees its end and starts it again
//! after a failure.
//!
//! The Task Scheduler gives a task no variables of its own, so the action names a home that is not
//! the default one with the flag `--home` of `hive daemon`, quoted as a program of Windows reads
//! its command line.
//!
//! The task of an entry is read with `/Query /TN <name> /XML ONE` ([`installed`]). That query
//! fails alike for a task that is not there and for a Task Scheduler that did not answer, in words
//! of the language of the system, so where it fails the list of every task, in the form of CSV
//! and without a line of headings, tells the two apart: a task that the list does not name is not
//! there, and a task that it names, or a list that failed as well, is an error (`installed_of`).
//! A task is found and removed by its own name and read for its program alone, so an entry that an
//! older Hive wrote, which names the user as `DOMAIN\name`, is found, removed and written anew as
//! any other.

use std::path::Path;

use super::Entry;

/// The XML of the task of an entry, for the user `user`: the text of the user's SID, such as
/// `S-1-5-21-...`.
pub fn task_xml(entry: &Entry, user: &str) -> String {
    let user = escaped(user);
    let name = escaped(&entry.name());
    let program = escaped(&entry.program.to_string_lossy());
    let home = escaped(&entry.home.to_string_lossy());
    let arguments = escaped(&arguments(entry));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts the Hive daemon of the home {home} at the logon of its user.</Description>
    <URI>\{name}</URI>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>3</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>{arguments}</Arguments>
      <WorkingDirectory>{home}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// The arguments of the program of the task: `daemon --detached`, and `--home` with the home where
/// it is not the default one.
fn arguments(entry: &Entry) -> String {
    let mut arguments = "daemon --detached".to_owned();
    if !entry.default_home {
        arguments.push_str(" --home ");
        arguments.push_str(&argument(&entry.home.to_string_lossy()));
    }
    arguments
}

/// One argument as a program of Windows reads it back from its command line: as it is where it
/// holds no space, tab or quote, and else in quotes, with each quote and the backslashes before a
/// quote escaped.
pub(crate) fn argument(text: &str) -> String {
    if !text.is_empty() && !text.contains([' ', '\t', '"']) {
        return text.to_owned();
    }
    let mut quoted = String::from("\"");
    let mut slashes = 0;
    for character in text.chars() {
        if character == '\\' {
            slashes += 1;
            continue;
        }
        if character == '"' {
            quoted.push_str(&"\\".repeat(slashes * 2 + 1));
        } else {
            quoted.push_str(&"\\".repeat(slashes));
        }
        quoted.push(character);
        slashes = 0;
    }
    quoted.push_str(&"\\".repeat(slashes * 2));
    quoted.push('"');
    quoted
}

/// A text as XML holds it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The program that the XML of a task that the Task Scheduler gives back runs, unescaped.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are read on Windows alone, and by the tests everywhere"
    )
)]
fn program_of(xml: &str) -> Option<String> {
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = start + xml[start..].find("</Command>")?;
    Some(
        xml[start..end]
            .trim()
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// The file of the XML that `schtasks.exe` reads, beside the files of the home: written in UTF-16
/// with its mark, as the XML says, and removed once the task is registered.
#[cfg(windows)]
fn task_file(entry: &Entry, xml: &str) -> std::io::Result<std::path::PathBuf> {
    let file = entry.home.join(format!("{}.task.xml", entry.name()));
    let mut bytes = vec![0xff, 0xfe];
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    std::fs::write(&file, bytes)?;
    Ok(file)
}

/// The user that a task of this process names: the SID of its token, as Windows gives it
/// (the module doc).
#[cfg(windows)]
fn user() -> std::io::Result<String> {
    crate::daemon::home::user_sid().map_err(|error| {
        std::io::Error::new(
            error.kind(),
            format!("Windows does not say which user this process runs as: {error}"),
        )
    })
}

#[cfg(windows)]
/// Registers the task of an entry, and starts it where no daemon of the home runs.
pub fn register(entry: &Entry) -> std::io::Result<(super::Done, Vec<super::Warning>)> {
    let was = installed(entry)?;
    let name = entry.name();
    let file = task_file(entry, &task_xml(entry, &user()?))?;
    let made = super::system(
        "schtasks",
        [
            "/Create".as_ref(),
            "/XML".as_ref(),
            file.as_os_str(),
            "/TN".as_ref(),
            name.as_ref(),
            "/F".as_ref(),
        ],
    );
    let _ = std::fs::remove_file(&file);
    made?;
    if !crate::daemon::command::answers(&entry.home) {
        super::system("schtasks", ["/Run", "/TN", &name])?;
    }
    Ok((done_of(&was, &entry.program), Vec::new()))
}

#[cfg(windows)]
/// Unregisters the task of an entry.
pub fn unregister(entry: &Entry) -> std::io::Result<super::Done> {
    if installed(entry)? == super::Installed::No {
        return Ok(super::Done::NothingInstalled);
    }
    super::system("schtasks", ["/Delete", "/TN", &entry.name(), "/F"])?;
    Ok(super::Done::Uninstalled)
}

#[cfg(windows)]
/// The task of an entry, as the Task Scheduler has it: none where it names no task of that name,
/// and an error where the Task Scheduler did not answer (the module doc).
pub fn installed(entry: &Entry) -> std::io::Result<super::Installed> {
    let name = entry.name();
    installed_of(
        &name,
        super::system("schtasks", ["/Query", "/TN", &name, "/XML", "ONE"]),
        || super::system("schtasks", ["/Query", "/FO", "CSV", "/NH"]),
    )
}

/// The task `name`, by the answer of the query of its XML, `queried`, and where that failed, by
/// the list of every task in the form of CSV that `list` gives (the module doc).
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are read on Windows alone, and by the tests everywhere"
    )
)]
fn installed_of(
    name: &str,
    queried: std::io::Result<String>,
    list: impl FnOnce() -> std::io::Result<String>,
) -> std::io::Result<super::Installed> {
    let failed = match queried {
        Ok(xml) => {
            return Ok(program_of(&xml).map_or(super::Installed::No, |program| {
                super::Installed::Yes {
                    program: program.into(),
                }
            }));
        }
        Err(failed) => failed,
    };
    match list() {
        Ok(tasks) if !lists(&tasks, name) => Ok(super::Installed::No),
        Ok(_) => Err(std::io::Error::other(format!(
            "the Task Scheduler names the task {name} and did not give it: {failed}"
        ))),
        Err(listed) => Err(std::io::Error::other(format!(
            "the Task Scheduler did not give the task {name}: {failed}; nor its list of tasks: {listed}"
        ))),
    }
}

/// Whether the list of tasks `tasks`, one line of CSV for each, with no head, names the task
/// `name` of the root folder, where `/Create /TN <name>` makes it: its first field is `\<name>`,
/// in any case, as the Task Scheduler names tasks.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are read on Windows alone, and by the tests everywhere"
    )
)]
fn lists(tasks: &str, name: &str) -> bool {
    tasks.lines().any(|line| {
        line.trim_start()
            .strip_prefix('"')
            .and_then(|rest| rest.split_once('"'))
            .and_then(|(task, _)| task.strip_prefix('\\'))
            .is_some_and(|task| task.eq_ignore_ascii_case(name))
    })
}

/// What an install did, by what was installed before it.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone"
    )
)]
fn done_of(was: &super::Installed, program: &Path) -> super::Done {
    match was {
        super::Installed::Yes { program: before } if before == program => {
            super::Done::AlreadyInstalled
        }
        _ => super::Done::Installed,
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::golden::hold;

    use super::*;
    use crate::daemon::install::testing::{entry, snapshots};

    /// The SID of an invented user.
    const USER: &str = "S-1-5-21-1000000001-1000000002-1000000003-1001";

    /// The namespace of a task of the Task Scheduler.
    const NAMESPACE: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";

    #[test]
    fn the_task_starts_on_battery_has_no_limit_of_time_and_needs_no_elevation() {
        let entry = entry(
            r"C:\Program Files\Hive\hive.exe",
            r"C:\Users\dev\Work & Play\hive home",
        );
        let xml = task_xml(&entry, USER);
        // The check of fixtures holds a snapshot to no address of the web, so the snapshot names
        // the namespace of a task by a word, and the test holds the address here.
        assert!(xml.contains(NAMESPACE), "the task names its namespace");
        let held = xml.replace(NAMESPACE, "<the namespace of a task>");
        hold::snapshot(&snapshots().join("task.xml"), &held).unwrap_or_else(|why| panic!("{why}"));
        for line in [
            "<LogonTrigger>",
            "<LogonType>InteractiveToken</LogonType>",
            "<RunLevel>LeastPrivilege</RunLevel>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "<Hidden>true</Hidden>",
            "<Priority>5</Priority>",
            r"<Command>C:\Program Files\Hive\hive.exe</Command>",
            r#"<Arguments>daemon --detached --home &quot;C:\Users\dev\Work &amp; Play\hive home&quot;</Arguments>"#,
        ] {
            assert!(xml.contains(line), "the task holds {line}:\n{xml}");
        }
        assert_eq!(
            xml.matches(&format!("<UserId>{USER}</UserId>")).count(),
            2,
            "the trigger and the principal name the user by the SID:\n{xml}"
        );
        assert_eq!(
            program_of(&xml).as_deref(),
            Some(r"C:\Program Files\Hive\hive.exe"),
            "the program reads back from the XML"
        );
        let default = Entry {
            default_home: true,
            ..entry
        };
        assert!(
            task_xml(&default, USER).contains("<Arguments>daemon --detached</Arguments>"),
            "the task of the default home names no home"
        );
    }

    /// The user of a task is the SID that the system's own `whoami` prints for this process, and no
    /// name that a variable holds: a session of OpenSSH has the workgroup in `USERDOMAIN`, which is
    /// the domain of no account.
    #[cfg(windows)]
    #[test]
    fn the_user_of_a_task_is_the_sid_of_the_process_and_no_name_of_a_variable() {
        let user = user().unwrap_or_else(|why| panic!("Windows names the user: {why}"));
        let whoami = Path::new(&std::env::var_os("SystemRoot").expect("the folder of Windows"))
            .join("System32")
            .join("whoami.exe");
        let said = std::process::Command::new(whoami)
            .args(["/user", "/FO", "CSV", "/NH"])
            .output()
            .expect("whoami runs");
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        let sid = said.trim().rsplit(',').next().unwrap_or_default();
        assert!(sid.starts_with("\"S-1-"), "whoami prints a SID last");
        assert!(
            sid.trim_matches('"') == user,
            "the task names the user by the SID of the process, as whoami prints it"
        );
    }

    /// An entry that an older Hive wrote names the user as `DOMAIN\name`. It is read as any other,
    /// so `uninstall` finds it, and an install of the same program finds it there and writes it anew.
    #[test]
    fn an_entry_that_names_its_user_as_an_older_hive_did_is_found() {
        use super::super::{Done, Installed};

        let entry = entry(r"C:\Hive\hive.exe", r"C:\hive home");
        let older = task_xml(&entry, r"EXAMPLE\dev");
        assert!(older.contains(r"<UserId>EXAMPLE\dev</UserId>"));
        let was = installed_of(&entry.name(), Ok(older), || {
            panic!("a query that answered asks for no list")
        })
        .expect("the task reads");
        assert_eq!(
            was,
            Installed::Yes {
                program: entry.program.clone()
            }
        );
        assert_eq!(done_of(&was, &entry.program), Done::AlreadyInstalled);
    }

    /// A query of a task that failed is told apart by the list of every task: a task that the list
    /// does not name is not there, and one that it names, or a list that failed too, is an error,
    /// so that a failure of the Task Scheduler is never read as a task that is not there.
    #[test]
    fn a_task_that_does_not_answer_is_an_error_and_one_that_is_not_listed_is_none() {
        use std::cell::Cell;
        use std::io;

        use super::super::Installed;

        let tasks = "\"\\Example Update Task\",\"12/15/2026 1:00:00 PM\",\"Ready\"\r\n\"\\Example\\hive-daemon\",\"N/A\",\"Ready\"\r\n\"\\HIVE-DAEMON-0A1B2C3D\",\"N/A\",\"Running\"\r\n";
        let xml = task_xml(&entry(r"C:\Hive\hive.exe", r"C:\hive home"), USER);
        let failed = || Err(io::Error::other("schtasks ended with 1: a message"));
        let listed = Cell::new(0);
        let list = |answer: io::Result<&'static str>| {
            let listed = &listed;
            move || {
                listed.set(listed.get() + 1);
                answer.map(str::to_owned)
            }
        };
        assert_eq!(
            installed_of("hive-daemon", Ok(xml), list(Ok(tasks))).ok(),
            Some(Installed::Yes {
                program: r"C:\Hive\hive.exe".into()
            }),
            "a task that the query gives is read from its XML"
        );
        assert_eq!(listed.get(), 0, "a query that answered asks for no list");
        assert_eq!(
            installed_of("hive-daemon", failed(), list(Ok(tasks))).ok(),
            Some(Installed::No),
            "a task of the root folder that the list does not name is not there; one of a folder below it is another task"
        );
        let named = installed_of("hive-daemon-0a1b2c3d", failed(), list(Ok(tasks)));
        assert!(
            named.is_err(),
            "a task that the list names, in any case, and that the query did not give is an error: {named:?}"
        );
        let unlisted = installed_of(
            "hive-daemon",
            failed(),
            list(Err(io::Error::other("schtasks did not run"))),
        );
        assert!(
            unlisted.is_err(),
            "a query and a list that both failed are an error: {unlisted:?}"
        );
        assert_eq!(listed.get(), 3, "each failed query asks for the list once");
        assert!(!lists("", "hive-daemon"), "an empty list names no task");
        assert!(
            !lists(
                "\"\\hive-daemon-0a1b2c3d\",\"N/A\",\"Ready\"",
                "hive-daemon"
            ),
            "a task whose name begins with the name is another task"
        );
    }

    /// The query of a task that is not there reads as no task, and asks the Task Scheduler alone:
    /// nothing is registered or removed.
    #[cfg(windows)]
    #[test]
    fn a_task_that_is_not_there_is_none() {
        let home = std::env::temp_dir().join("hive-test-a-home-that-no-task-names");
        let entry = entry(r"C:\Hive\hive.exe", &home.to_string_lossy());
        assert_eq!(
            installed(&entry).unwrap_or_else(|why| panic!("the Task Scheduler answers: {why}")),
            super::super::Installed::No,
            "the task {} is not there",
            entry.name()
        );
    }

    #[test]
    fn an_argument_reads_back_as_a_program_of_windows_reads_it() {
        assert_eq!(argument(r"C:\plain"), r"C:\plain");
        assert_eq!(argument(r"C:\with space"), r#""C:\with space""#);
        assert_eq!(argument(r"C:\ends with\"), r#""C:\ends with\\""#);
        assert_eq!(argument(r#"say "so""#), r#""say \"so\"""#);
        assert_eq!(argument(""), r#""""#);
    }
}
