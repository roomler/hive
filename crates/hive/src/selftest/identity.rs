//! Who the selftest runs as, read without unsafe code: by `id -u` on macOS and Linux, and by
//! `whoami /user /groups /FO CSV /NH` on Windows, each started as a program by its full path.
//!
//! | It runs as | Read where | The selftest |
//! |---|---|---|
//! | a user | `id -u` is not 0; on Windows neither a service account nor a high level of integrity | runs |
//! | a user, elevated | Windows: the group of the high level of integrity, `S-1-16-12288`, or of the level of the system, `S-1-16-16384` | runs, and says so in its report, but where User Account Control elevated it: then it refuses |
//! | the superuser | `id -u` is 0 | refuses, with the code 3 |
//! | the system account | Windows: the user `S-1-5-18`, or one of the two service accounts `S-1-5-19` and `S-1-5-20`, which have no profile of a person either | refuses, with the code 3 |
//!
//! The ids of Windows are read and never the names: a name of a group is in the language of the
//! system, and an id is the same in every language. `whoami` is started from the folder
//! `System32` of the system, since a `whoami` of another kind may come first on the path, as that
//! of Git for Windows does, and answers otherwise.
//!
//! A process that User Account Control elevated is refused by `hive setup` (block B22), so the
//! selftest refuses it too, before it makes anything, and says to run it as the person
//! ([`super::Env::elevated`]). Where User Account Control is off, as on the runners that
//! GitHub hosts, an administrator is elevated by the level alone, and setup takes them as the user.
//!
//! A reading that fails is no user: the selftest refuses where it cannot say who it runs as. The
//! report holds the kind alone, never a name of the user.

use std::io;
use std::path::PathBuf;
use std::process::Command;

use hive_core::place::System;

/// Who a process runs as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Identity {
    /// A user, with the rights of that user.
    User,
    /// A user of Windows whose process runs elevated.
    Elevated,
    /// The superuser of macOS or Linux.
    Root,
    /// The system account of Windows.
    System,
}

/// The ids of the accounts of Windows that are no person: the system, the local service and the
/// network service.
const SERVICE_ACCOUNTS: &[&str] = &["S-1-5-18", "S-1-5-19", "S-1-5-20"];

/// The ids of the levels of integrity of an elevated process: high, and that of the system.
const ELEVATED_LEVELS: &[&str] = &["S-1-16-12288", "S-1-16-16384"];

impl Identity {
    /// Its name in the report.
    pub const fn name(self) -> &'static str {
        match self {
            Identity::User => "user",
            Identity::Elevated => "elevated",
            Identity::Root => "root",
            Identity::System => "system",
        }
    }

    /// Whether the selftest runs as it.
    pub const fn may_run(self) -> bool {
        matches!(self, Identity::User | Identity::Elevated)
    }

    /// Reads the answer of `id -u` on macOS and Linux, or of `whoami /user /groups /FO CSV /NH`
    /// on Windows: the table of the module doc, and `None` where the answer has not that form.
    pub fn read(system: System, answer: &str) -> Option<Self> {
        match system {
            System::Windows => read_whoami(answer),
            System::MacOs | System::Linux => {
                let uid: u32 = answer.trim().parse().ok()?;
                Some(if uid == 0 {
                    Identity::Root
                } else {
                    Identity::User
                })
            }
        }
    }
}

/// Reads the answer of `whoami /user /groups /FO CSV /NH`: a line of the user, its name and its
/// id, then a line of each group, its name, its kind, its id and its attributes.
fn read_whoami(answer: &str) -> Option<Identity> {
    let mut lines = answer
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(fields);
    let user = lines.next()?;
    let [_, user_id] = user.as_slice() else {
        return None;
    };
    if !user_id.starts_with("S-1-") {
        return None;
    }
    if SERVICE_ACCOUNTS.contains(&user_id.as_str()) {
        return Some(Identity::System);
    }
    let elevated = lines.any(|group| {
        group
            .get(2)
            .is_some_and(|id| ELEVATED_LEVELS.contains(&id.as_str()))
    });
    Some(if elevated {
        Identity::Elevated
    } else {
        Identity::User
    })
}

/// The fields of one line of CSV as `whoami` writes it: each in double quotes, a double quote
/// inside doubled, and the fields joined by commas.
pub(super) fn fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(std::mem::take(&mut field)),
            (c, _) => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// Who this process runs as, on `system`.
pub fn of_this_process(system: System) -> io::Result<Identity> {
    let (program, args): (PathBuf, &[&str]) = match system {
        System::Windows => (
            super::process::system_program("whoami.exe"),
            &["/user", "/groups", "/FO", "CSV", "/NH"],
        ),
        System::MacOs | System::Linux => (super::process::unix_program("id"), &["-u"]),
    };
    let mut command = Command::new(&program);
    command.args(args);
    let answer = super::process::ask(command, true)?;
    if !answer.status.success() {
        return Err(io::Error::other(format!(
            "the program that says who this process runs as ended with {}",
            answer.status
        )));
    }
    Identity::read(system, &String::from_utf8_lossy(&answer.stdout)).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "the answer of the program that says who this process runs as did not read",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answer of `whoami` for a user, with invented names, and the level of integrity given.
    fn whoami(user_id: &str, level: &str) -> String {
        format!(
            "\"example\\someone\",\"{user_id}\"\r\n\r\n\
             \"Mandatory Label\\Level\",\"Label\",\"{level}\",\"\"\r\n\
             \"Everyone\",\"Well-known group\",\"S-1-1-0\",\"Mandatory group, Enabled by default, Enabled group\"\r\n\
             \"BUILTIN\\Users\",\"Alias\",\"S-1-5-32-545\",\"Mandatory group, Enabled by default, Enabled group\"\r\n"
        )
    }

    #[test]
    fn the_identity_reads_whoami_and_id() {
        for system in [System::Linux, System::MacOs] {
            assert_eq!(Identity::read(system, "1000\n"), Some(Identity::User));
            assert_eq!(Identity::read(system, "501"), Some(Identity::User));
            assert_eq!(Identity::read(system, "0\n"), Some(Identity::Root));
            for wrong in ["", "root", "-1", "uid=0(root)", "0 0"] {
                assert_eq!(
                    Identity::read(system, wrong),
                    None,
                    "{wrong:?} is no answer of id -u, and is no user"
                );
            }
        }
        let windows = |answer: &str| Identity::read(System::Windows, answer);
        let person = "S-1-5-21-1111111111-2222222222-3333333333-1001";
        assert_eq!(
            windows(&whoami(person, "S-1-16-8192")),
            Some(Identity::User)
        );
        assert_eq!(
            windows(&whoami(person, "S-1-16-12288")),
            Some(Identity::Elevated),
            "the high level of integrity is a user elevated"
        );
        for service in SERVICE_ACCOUNTS {
            assert_eq!(
                windows(&whoami(service, "S-1-16-16384")),
                Some(Identity::System),
                "{service} is an account of the system"
            );
        }
        assert_eq!(
            windows("\"example\\some, one\",\"S-1-5-21-1-2-3-1001\"\n"),
            Some(Identity::User),
            "a comma inside a quoted name is part of the name"
        );
        for wrong in [
            "",
            "example\\someone",
            "\"example\\someone\"",
            "\"example\\someone\",\"nobody\"",
            "ERROR: Access is denied.",
        ] {
            assert_eq!(
                windows(wrong),
                None,
                "{wrong:?} is no answer of whoami, and is no user"
            );
        }
        let here = of_this_process(System::here()).expect("this process says who it runs as");
        assert!(
            matches!(
                here,
                Identity::User | Identity::Elevated | Identity::Root | Identity::System
            ),
            "the reading of this process gives a kind"
        );
    }
}
