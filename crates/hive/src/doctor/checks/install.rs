//! The checks of the install: `binary`, `marks` and `logon`.
//!
//! - `binary`: the program of the record (or of the default layout) is there; this program is
//!   that file; the first `hive` on the path, as the environment's `PATH` and on Windows `PATHEXT`
//!   find it, is that file. A `hive` of another folder first on the path is a `fail`: a person who
//!   types `hive` runs it. No `hive` on the path is a `warn`, or a `pass` where setup was asked to
//!   leave the path alone: the hooks name the program by its full path. Files `.old` and `.new`
//!   beside the program (`crate::setup::binary::leftovers`) are a `warn`. A program run from
//!   somewhere else than the layout, as a test build or a download not set up, is a `warn` that
//!   says to run `hive setup`.
//! - `marks`: macOS, the attribute `com.apple.quarantine` on the program, which `xattr -p` reads
//!   in a child (`/usr/bin/xattr`), is a `fail` with the command that takes it off; Windows, a
//!   stream `Zone.Identifier` on the program, which the doctor opens as the file
//!   `<program>:Zone.Identifier`, is a `warn`; Linux, `skip`. `skip` where the program is not
//!   there. The finding of a mark reads alike on both systems: the program bears the mark of a
//!   download, and the attribute or the stream that marks it.
//! - `logon`: block B14's `crate::daemon::install::installed` of the entry of the home names
//!   this program (`pass`), another program (`fail`, run `hive setup` again), or none (`fail`
//!   where the record says that setup installed it, `warn` where setup was run with
//!   `--no-logon` or not at all). An entry that cannot be read, as a tool of the system that does
//!   not answer within its bound, is a `warn` that says why. On Linux
//!   `crate::daemon::install::linux::lingering` that is `Some(false)` is a `warn` with
//!   `loginctl enable-linger`, as block B14 says; where it cannot be read (`None`, or no answer
//!   within the bound) it is a `warn` that says so, and never a `pass`. `skip` where the home
//!   or the program is not there, and where this build or this system cannot read the entries.
//!
//! An answer of the system that cannot be read is a `warn` or a `fail` that says why, and never
//! a `pass`: the rule outranks the shorthand of the design, which wrote such answers as an
//! `Option`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_core::place::System;

use super::{Given, is_the, on_path};
use crate::doctor::machine::{CHILD_MOST, Installed};
use crate::doctor::report::{Check, Findings, Id};
use crate::setup::binary::leftovers;
use crate::setup::layout::NoLayout;
use crate::setup::record::{LogonDone, PathDone};
use crate::setup::shell::{Shell, quoted_for};

/// The name of the program that a person types.
pub const PROGRAM: &str = "hive";

/// The attribute of a download on macOS.
pub const QUARANTINE: &str = "com.apple.quarantine";

/// The stream of a download on Windows.
pub const ZONE: &str = "Zone.Identifier";

/// The tool that reads an attribute on macOS.
pub const XATTR: &str = "/usr/bin/xattr";

/// The installed program, or the finding of the check `id` where it is not known.
fn program(given: &Given<'_>, id: Id) -> Result<PathBuf, Check> {
    given.program().map_err(|why| match why {
        NoLayout::NoUser => Check::fail(
            id,
            "the user's folder is not known, so neither is the folder of the installed program",
            "set HOME (USERPROFILE on Windows) and run hive doctor again",
        ),
        NoLayout::PrefixNotFull(prefix) => Check::fail(
            id,
            format!("the prefix {} is no full path", prefix.display()),
            "run hive setup again with a full path after --prefix",
        ),
        NoLayout::HomeNotFull(home) => Check::fail(
            id,
            format!("the home {} is no full path", home.display()),
            "name the home by its full path, in --home or in HIVE_HOME",
        ),
    })
}

/// The check `binary`.
pub fn binary(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let machine = given.machine;
    let program = match program(given, Id::Binary) {
        Ok(program) => program,
        Err(check) => return check,
    };
    if !program.is_file() {
        return Check::fail(
            Id::Binary,
            format!("the installed program {} is not there", program.display()),
            "install it with hive setup",
        );
    }
    let mut findings = Findings::of(Id::Binary);
    findings.pass(format!("the installed program is {}", program.display()));
    match machine.this() {
        Ok(this) if is_the(&this, &program) => findings.pass("this program is that file"),
        Ok(this) => findings.warn(
            format!("this program, {}, is not the installed one", this.display()),
            "run the installed program, or run hive setup from this one to install it",
        ),
        Err(error) => findings.warn(
            format!("the file of this program is not known: {error}"),
            "run the installed program",
        ),
    }
    // The step of the path comes before the one of the daemon, so a record that names neither is of
    // a setup that stopped before it, and not of `--no-path`.
    let path_left_alone = given
        .record
        .as_ref()
        .is_some_and(|record| record.path == PathDone::NotAsked && record.logon.is_some());
    match on_path(machine, PROGRAM) {
        Some(first) if is_the(&first, &program) => {
            findings.pass("it is the first hive on the path");
        }
        Some(first) => findings.fail(
            format!(
                "another program is the first hive on the path: {}",
                first.display()
            ),
            format!(
                "remove it, or put {} before its folder on the path",
                program.parent().unwrap_or(&program).display()
            ),
        ),
        None if path_left_alone => {
            findings.pass("setup was asked to leave the path alone, and no hive is on it");
        }
        None => findings.warn(
            "no hive is on the path: the hooks name the program by its full path, and a person who types hive does not find it",
            format!(
                "open a new terminal, which reads the path again; where hive is not found there, run hive setup without --no-path, or put {} on the path by hand",
                program.parent().unwrap_or(&program).display()
            ),
        ),
    }
    let left = leftovers(&program);
    if !left.is_empty() {
        let names: Vec<String> = left.iter().map(|file| file.display().to_string()).collect();
        findings.warn(
            format!("an upgrade left files beside it: {}", names.join(", ")),
            "run hive setup again once no hook runs them, which removes them",
        );
    }
    findings.check()
}

/// The check `marks`.
pub fn marks(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let machine = given.machine;
    let system = machine.system();
    if system == System::Linux {
        return Check::skip(Id::Marks, "Linux marks no download");
    }
    let program = match program(given, Id::Marks) {
        Ok(program) if program.is_file() => program,
        _ => {
            return Check::skip(Id::Marks, "needs the installed program, which is not there");
        }
    };
    match system {
        System::Windows => zone(&program),
        System::MacOs | System::Linux => quarantine(given, &program),
    }
}

/// Windows: the stream of a download on the program.
fn zone(program: &Path) -> Check {
    let stream = PathBuf::from(format!("{}:{ZONE}", program.display()));
    match fs::File::open(&stream) {
        Ok(_) => Check::warn(
            Id::Marks,
            format!(
                "the installed program bears the mark of a download ({ZONE}): SmartScreen and Smart App Control judge it at each start"
            ),
            quoted_for(Shell::Windows, program).map_or_else(
                || BY_HAND.to_owned(),
                |program| {
                    format!(
                        "take the mark off with Unblock-File -LiteralPath {} in PowerShell",
                        program.word
                    )
                },
            ),
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Check::pass(
            Id::Marks,
            "the installed program bears no mark of a download",
        ),
        Err(error) => Check::warn(
            Id::Marks,
            format!("the mark of a download on the installed program cannot be read: {error}"),
            quoted_for(Shell::Windows, program).map_or_else(
                || BY_HAND.to_owned(),
                |program| {
                    format!(
                        "look for it with Get-Item -LiteralPath {} -Stream * in PowerShell",
                        program.word
                    )
                },
            ),
        ),
    }
}

/// What a person does about a program whose name no command can hold safely ([`quoted_for`]).
const BY_HAND: &str =
    "look at the marks of the program by hand: its path holds a sign that no command holds safely";

/// `command` with the program after it, as a shell of macOS reads it.
fn xattr(command: &str, program: &Path) -> String {
    quoted_for(Shell::Posix, program).map_or_else(
        || BY_HAND.to_owned(),
        |program| format!("{command} {}", program.word),
    )
}

/// macOS: the attribute of a download on the program, which `xattr -p` reads.
fn quarantine(given: &Given<'_>, program: &Path) -> Check {
    let words = [
        "-p".into(),
        QUARANTINE.into(),
        program.as_os_str().to_owned(),
    ];
    match given
        .machine
        .run(Path::new(XATTR), &words, &[], b"", CHILD_MOST)
    {
        Ok(ran) if ran.code == Some(0) => Check::fail(
            Id::Marks,
            format!(
                "the installed program bears the mark of a download ({QUARANTINE}): Gatekeeper stops a program that is not notarised"
            ),
            xattr(
                "take the mark off with xattr -d com.apple.quarantine",
                program,
            ),
        ),
        Ok(ran) if ran.code == Some(1) => Check::pass(
            Id::Marks,
            "the installed program bears no mark of a download",
        ),
        Ok(ran) => Check::warn(
            Id::Marks,
            format!(
                "{XATTR} {}: {}",
                ran.code.map_or_else(
                    || "did not end within its bound".to_owned(),
                    |code| format!("ended with code {code}")
                ),
                String::from_utf8_lossy(&ran.errors).trim()
            ),
            xattr(
                "look at the attributes of the program with xattr -l",
                program,
            ),
        ),
        Err(error) => Check::warn(
            Id::Marks,
            format!("{XATTR} did not run: {error}"),
            xattr(
                "look at the attributes of the program with xattr -l",
                program,
            ),
        ),
    }
}

/// The check `logon`.
pub fn logon(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let machine = given.machine;
    let Ok(program) = program(given, Id::Logon) else {
        return Check::skip(Id::Logon, "needs the folder of the installed program");
    };
    if !given.home.is_dir() {
        return Check::skip(Id::Logon, "needs the home, which is not there");
    }
    let mut findings = Findings::of(Id::Logon);
    match machine.logon(&program, &given.home) {
        Err(error) if error.kind() == io::ErrorKind::Unsupported => {
            return Check::skip(Id::Logon, error.to_string());
        }
        Err(error) => findings.warn(
            format!("the start at logon cannot be read: {error}"),
            "run hive daemon install, which writes the entry again",
        ),
        Ok(Installed::Yes { program: named }) if is_the(&named, &program) => {
            findings.pass("the start at logon runs the installed program for this home");
        }
        Ok(Installed::Yes { program: named }) => findings.fail(
            format!(
                "the start at logon runs another program for this home: {}",
                named.display()
            ),
            "run hive setup again, which installs the entry of the installed program",
        ),
        Ok(Installed::No) => match given.record.as_ref().and_then(|record| record.logon) {
            Some(LogonDone::Installed) => findings.fail(
                "the daemon has no start at logon, though setup installed one",
                "install it again with hive daemon install",
            ),
            Some(LogonDone::Started) => findings.warn(
                "the daemon has no start at logon: setup started it once, with --no-logon or in a session that reaches no start at logon, so it is started by hand after each logon",
                "start it at each logon with hive daemon install, in a terminal of the desktop where this one does not reach the start at logon",
            ),
            None => findings.warn(
                "the daemon has no start at logon",
                "run hive setup, or start it at each logon with hive daemon install",
            ),
        },
    }
    if machine.system() == System::Linux {
        let ask = "see it with loginctl show-user --property=Linger, and keep the daemon running with loginctl enable-linger";
        match machine.lingering() {
            Ok(Some(true)) => findings.pass("lingering is on"),
            Ok(Some(false)) => findings.warn(
                "lingering is off: the user's manager ends the daemon when the user logs out",
                "keep it running with loginctl enable-linger",
            ),
            Ok(None) => findings.warn(
                "whether lingering is on cannot be read: loginctl gives no answer",
                ask,
            ),
            Err(error) => findings.warn(
                format!("whether lingering is on cannot be read: {error}"),
                ask,
            ),
        }
    }
    findings.check()
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::{Fake, record};
    use crate::setup::layout::program_name;

    /// A folder of one test, removed at its end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(word: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("hive-doctor-install-{word}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("the folder of the test");
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A machine whose user's folder lies in the folder of the test, with the program installed
    /// where the user's layout puts it and the home made.
    fn installed(folder: &Path) -> (Fake, PathBuf) {
        installed_on(folder, System::here())
    }

    /// [`installed`] on the layout of `system`.
    fn installed_on(folder: &Path, system: System) -> (Fake, PathBuf) {
        let mut machine = Fake::in_folder(folder);
        machine.system = system;
        machine.set("LOCALAPPDATA", folder.join("local"));
        let program = given_program(&machine, folder);
        fs::create_dir_all(program.parent().expect("a folder")).expect("the folder of the bin");
        fs::write(&program, b"the program").expect("the program");
        fs::create_dir_all(folder.join("home")).expect("the home");
        machine.this = program.clone();
        machine.set("PATH", program.parent().expect("a folder"));
        (machine, program)
    }

    fn given_program(machine: &Fake, folder: &Path) -> PathBuf {
        machine
            .given(&folder.join("home"))
            .program()
            .expect("the program of the layout")
    }

    /// Writes a program that the path finds: on the systems with modes, one that may be run.
    fn runnable(file: &Path) {
        fs::create_dir_all(file.parent().expect("a folder")).expect("the folder of the program");
        fs::write(file, b"a program").expect("the program");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("may be run");
        }
    }

    #[test]
    fn the_installed_program_first_on_the_path_passes_and_another_first_fails() {
        let folder = Folder::new("first");
        let (mut machine, program) = installed(&folder.0);
        runnable(&program);
        let home = folder.0.join("home");
        let clean = binary(&machine.given(&home), &[]);
        assert_eq!(clean.state, State::Pass, "{clean:?}");
        assert!(
            clean.says.contains("it is the first hive on the path"),
            "{clean:?}"
        );
        let other = folder.0.join("other");
        runnable(&other.join(program.file_name().expect("a name")));
        let path = std::env::join_paths([
            other.clone(),
            program.parent().expect("a folder").to_owned(),
        ])
        .expect("a path");
        machine.set("PATH", path);
        let shadowed = binary(&machine.given(&home), &[]);
        assert_eq!(shadowed.state, State::Fail, "{shadowed:?}");
        assert!(
            shadowed
                .says
                .contains("another program is the first hive on the path")
                && shadowed.says.contains(&other.display().to_string()),
            "{shadowed:?}"
        );
    }

    #[test]
    fn a_file_that_an_upgrade_left_beside_the_program_warns() {
        let folder = Folder::new("left");
        let (machine, program) = installed(&folder.0);
        runnable(&program);
        let old = crate::setup::binary::beside(&program, crate::setup::binary::OLD);
        fs::write(&old, b"the program before").expect("a file left");
        let check = binary(&machine.given(&folder.0.join("home")), &[]);
        assert_eq!(check.state, State::Warn, "{check:?}");
        assert!(
            check.says.contains("an upgrade left files beside it")
                && check.says.contains(&old.display().to_string()),
            "{check:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_mark_of_a_download_on_windows_warns() {
        let folder = Folder::new("zone");
        let (machine, program) = installed_on(&folder.0, System::Windows);
        let home = folder.0.join("home");
        let clean = marks(&machine.given(&home), &[]);
        assert_eq!(clean.state, State::Pass, "{clean:?}");
        let stream = PathBuf::from(format!("{}:{ZONE}", program.display()));
        fs::write(&stream, b"[ZoneTransfer]\r\nZoneId=3\r\n").expect("the stream of a download");
        let marked = marks(&machine.given(&home), &[]);
        assert_eq!(marked.state, State::Warn, "{marked:?}");
        assert!(
            marked
                .says
                .contains(&format!("bears the mark of a download ({ZONE})")),
            "{marked:?}"
        );
        assert!(
            marked
                .advice
                .as_deref()
                .is_some_and(|advice| advice.contains("Unblock-File")),
            "{marked:?}"
        );
    }

    #[test]
    fn a_missing_program_fails_and_marks_skip() {
        let folder = Folder::new("missing");
        let (machine, program) = installed(&folder.0);
        fs::remove_file(&program).expect("removed");
        let given = machine.given(&folder.0.join("home"));
        let check = binary(&given, &[]);
        assert_eq!(check.state, State::Fail, "{check:?}");
        assert!(check.says.contains("is not there"), "{check:?}");
        let marked = marks(&given, &[check]);
        assert_eq!(marked.state, State::Skip, "{marked:?}");
    }

    #[test]
    fn no_hive_on_the_path_warns_unless_setup_left_the_path_alone() {
        let folder = Folder::new("no-path");
        let (mut machine, _) = installed(&folder.0);
        machine.vars.remove("PATH");
        let check = binary(&machine.given(&folder.0.join("home")), &[]);
        assert!(check.says.contains("no hive is on the path"), "{check:?}");
        assert!(
            check
                .advice
                .as_deref()
                .is_some_and(|advice| advice.contains("new terminal")),
            "{check:?}"
        );
        let mut given = machine.given(&folder.0.join("home"));
        given.record = Some(record(&given_program(&machine, &folder.0)));
        let left_alone = binary(&given, &[]);
        assert!(
            left_alone.says.contains("leave the path alone")
                && !left_alone.says.contains("no hive is on the path"),
            "{left_alone:?}"
        );
    }

    #[test]
    fn a_program_named_hive_but_not_executable_is_not_on_the_path() {
        let folder = Folder::new("not-executable");
        let (machine, _) = installed(&folder.0);
        let other = folder.0.join("other");
        fs::create_dir_all(other.join(program_name(machine.system))).expect("a folder named hive");
        let mut machine = machine;
        let path = std::env::join_paths([
            other,
            given_program(&machine, &folder.0)
                .parent()
                .expect("a folder")
                .to_owned(),
        ])
        .expect("a path");
        machine.set("PATH", path);
        let check = binary(&machine.given(&folder.0.join("home")), &[]);
        assert!(
            !check.says.contains("another program"),
            "a folder named hive is no program: {check:?}"
        );
    }

    #[test]
    fn logon_names_what_the_entry_runs() {
        let folder = Folder::new("logon");
        let (mut machine, program) = installed_on(&folder.0, System::Windows);
        let home = folder.0.join("home");
        machine.logon = Ok(Installed::Yes {
            program: program.clone(),
        });
        assert_eq!(logon(&machine.given(&home), &[]).state, State::Pass);
        machine.logon = Ok(Installed::Yes {
            program: folder.0.join("elsewhere").join("hive"),
        });
        let other = logon(&machine.given(&home), &[]);
        assert_eq!(other.state, State::Fail, "{other:?}");
        assert!(other.says.contains("another program"), "{other:?}");
        machine.logon = Ok(Installed::No);
        assert_eq!(logon(&machine.given(&home), &[]).state, State::Warn);
        machine.logon = Err(io::ErrorKind::TimedOut);
        let unread = logon(&machine.given(&home), &[]);
        assert_eq!(unread.state, State::Warn, "{unread:?}");
        assert!(unread.says.contains("cannot be read"), "{unread:?}");
        machine.logon = Err(io::ErrorKind::Unsupported);
        assert_eq!(logon(&machine.given(&home), &[]).state, State::Skip);
        let linux = Folder::new("logon-linux");
        let (mut machine, program) = installed_on(&linux.0, System::Linux);
        let home = linux.0.join("home");
        machine.logon = Ok(Installed::Yes { program });
        machine.lingering = Ok(Some(false));
        let lingering = logon(&machine.given(&home), &[]);
        assert_eq!(lingering.state, State::Warn, "{lingering:?}");
        assert!(
            lingering
                .advice
                .as_deref()
                .is_some_and(|advice| advice.contains("enable-linger")),
            "{lingering:?}"
        );
        for unread in [Ok(None), Err(io::ErrorKind::TimedOut)] {
            machine.lingering = unread;
            let check = logon(&machine.given(&home), &[]);
            assert_eq!(check.state, State::Warn, "{unread:?}: {check:?}");
            assert!(
                check
                    .says
                    .contains("whether lingering is on cannot be read"),
                "{check:?}"
            );
        }
        machine.lingering = Ok(Some(true));
        assert_eq!(logon(&machine.given(&home), &[]).state, State::Pass);
    }

    #[test]
    fn logon_skips_without_the_home() {
        let folder = Folder::new("logon-no-home");
        let (machine, _) = installed(&folder.0);
        let check = logon(&machine.given(&folder.0.join("gone")), &[]);
        assert_eq!(check.state, State::Skip, "{check:?}");
    }

    #[test]
    fn marks_on_macos_ask_xattr() {
        let folder = Folder::new("marks-macos");
        let (mut machine, _) = installed_on(&folder.0, System::MacOs);
        let home = folder.0.join("home");
        machine.children.insert(
            "xattr".to_owned(),
            (Some(0), "0081;00000000;Safari;".to_owned()),
        );
        let marked = marks(&machine.given(&home), &[]);
        assert_eq!(marked.state, State::Fail, "{marked:?}");
        assert!(
            marked
                .says
                .contains(&format!("bears the mark of a download ({QUARANTINE})")),
            "{marked:?}"
        );
        assert!(
            marked
                .advice
                .as_deref()
                .is_some_and(|advice| advice.contains("xattr -d")),
            "{marked:?}"
        );
        machine
            .children
            .insert("xattr".to_owned(), (Some(1), String::new()));
        assert_eq!(marks(&machine.given(&home), &[]).state, State::Pass);
        for (code, says) in [
            (Some(2), "ended with code 2"),
            (None, "did not end within its bound"),
        ] {
            machine
                .children
                .insert("xattr".to_owned(), (code, String::new()));
            let odd = marks(&machine.given(&home), &[]);
            assert_eq!(odd.state, State::Warn, "{odd:?}");
            assert!(odd.says.contains(says), "{odd:?}");
        }
        machine.children.clear();
        assert_eq!(marks(&machine.given(&home), &[]).state, State::Warn);
    }
}
