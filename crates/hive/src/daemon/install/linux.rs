//! Linux: a systemd user unit, which ends at logout unless lingering is on.
//!
//! The unit ([`unit()`]) runs the program by its full path with `daemon --detached`, with
//! `Environment=HIVE_HOME=...` where the home is not the default one, `Restart=on-failure`, and
//! `WantedBy=default.target`. It names no output: the daemon writes the logs of its home.
//!
//! `install` writes `<name>.service` into `$XDG_CONFIG_HOME/systemd/user/`, or
//! `~/.config/systemd/user/`, and runs `systemctl --user daemon-reload` and
//! `systemctl --user enable --now <name>.service`. `uninstall` runs
//! `systemctl --user disable --now <name>.service`, removes the file and reloads.
//!
//! [`lingering`] reads `loginctl show-user <user> --property=Linger`, which `install` and
//! `hive doctor` (block B22) say where it is `no`.
//!
//! A system without a manager of the user, as a container or WSL without systemd, gets an error
//! and nothing written.

use std::path::{Path, PathBuf};

use super::Entry;
use crate::daemon::home::HOME_VAR;

/// The unit of an entry.
pub fn unit(entry: &Entry) -> String {
    let environment = if entry.default_home {
        String::new()
    } else {
        format!(
            "Environment={}\n",
            quoted(&format!("{HOME_VAR}={}", entry.home.to_string_lossy()))
        )
    };
    format!(
        "[Unit]\n\
         Description=The Hive daemon of the home {home}\n\
         \n\
         [Service]\n\
         Type=simple\n\
         ExecStart={program} daemon --detached\n\
         {environment}\
         Restart=on-failure\n\
         RestartSec=5\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n",
        home = specifiers(&entry.home.to_string_lossy()),
        program = quoted(&entry.program.to_string_lossy()).replace('$', "$$"),
    )
}

/// A value as systemd reads it back: in double quotes, with each backslash and quote escaped, and
/// each `%` doubled, since systemd reads `%` as the start of a specifier.
fn quoted(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", specifiers(&escaped))
}

/// A text in which systemd finds no specifier: each `%` doubled.
fn specifiers(text: &str) -> String {
    text.replace('%', "%%")
}

/// The program of a unit that [`unit()`] wrote: the first word of its `ExecStart`, unquoted.
#[cfg_attr(
    not(target_os = "linux"),
    allow(
        dead_code,
        reason = "the units of Linux are read on Linux alone, and by the tests everywhere"
    )
)]
fn program_of(unit: &str) -> Option<String> {
    let line = unit
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))?;
    let rest = line.strip_prefix('"')?;
    let mut program = String::new();
    let mut characters = rest.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => program.push(characters.next()?),
            '"' => return Some(program.replace("%%", "%").replace("$$", "$")),
            other => program.push(other),
        }
    }
    None
}

/// The file of the unit of an entry, under `config`, the folder of the user's configuration.
pub fn file(entry: &Entry, config: &Path) -> PathBuf {
    config
        .join("systemd")
        .join("user")
        .join(format!("{}.service", entry.name()))
}

/// Whether lingering is on for the user: `None` where `loginctl` cannot say, as on a system
/// without systemd.
pub fn lingering() -> Option<bool> {
    let uid = super::system("id", ["-u"]).ok()?;
    let linger = super::system(
        "loginctl",
        ["show-user", uid.trim(), "--property=Linger", "--value"],
    )
    .ok()?;
    match linger.trim() {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

/// What the manager of the user and the files of the user have of the unit of an entry.
#[cfg(target_os = "linux")]
mod system {
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use super::super::{Done, Entry, Installed, Warning, system, user_folder};
    use super::{file, lingering, program_of, unit};

    /// The folder of the user's configuration: `XDG_CONFIG_HOME` where it is a full path, and else
    /// `~/.config`.
    fn config() -> io::Result<PathBuf> {
        if let Some(named) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
            && named.is_absolute()
        {
            return Ok(named);
        }
        user_folder()
            .map(|user| user.join(".config"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
    }

    /// The name of the unit of an entry, as `systemctl` takes it.
    fn service(entry: &Entry) -> String {
        format!("{}.service", entry.name())
    }

    /// Whether the user has a manager of its own that answers.
    pub(in super::super) fn managed() -> io::Result<()> {
        system("systemctl", ["--user", "show-environment"])
            .map(drop)
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!(
                        "this system runs no manager of the user (systemd --user), so the daemon cannot start at logon: {error}"
                    ),
                )
            })
    }

    /// Writes the unit of an entry, enables it and starts it. Nothing is written where the user has
    /// no manager. Lingering that is off is a warning.
    pub(in super::super) fn register(entry: &Entry) -> io::Result<(Done, Vec<Warning>)> {
        managed()?;
        let file = file(entry, &config()?);
        let text = unit(entry);
        let same = fs::read_to_string(&file).is_ok_and(|was| was == text);
        if !same {
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder)?;
            }
            fs::write(&file, text)?;
            system("systemctl", ["--user", "daemon-reload"])?;
        }
        system("systemctl", ["--user", "enable", "--now", &service(entry)])?;
        let warnings = if lingering() == Some(false) {
            vec![Warning::NoLingering]
        } else {
            Vec::new()
        };
        let done = if same {
            Done::AlreadyInstalled
        } else {
            Done::Installed
        };
        Ok((done, warnings))
    }

    /// Has the manager of the user start the unit of an entry.
    pub(in super::super) fn start_alone(entry: &Entry) -> io::Result<()> {
        managed()?;
        system("systemctl", ["--user", "start", &service(entry)]).map(drop)
    }

    /// Disables the unit of an entry and stops it, removes its file, and reloads the manager.
    pub(in super::super) fn unregister(entry: &Entry) -> io::Result<Done> {
        let file = file(entry, &config()?);
        if !file.exists() {
            return Ok(Done::NothingInstalled);
        }
        managed()?;
        system("systemctl", ["--user", "disable", "--now", &service(entry)])?;
        fs::remove_file(&file)?;
        system("systemctl", ["--user", "daemon-reload"])?;
        Ok(Done::Uninstalled)
    }

    /// The unit of an entry, as its file names it.
    pub(in super::super) fn installed(entry: &Entry) -> io::Result<Installed> {
        match fs::read_to_string(file(entry, &config()?)) {
            Ok(text) => Ok(
                program_of(&text).map_or(Installed::No, |program| Installed::Yes {
                    program: program.into(),
                }),
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Installed::No),
            Err(error) => Err(error),
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) use system::{installed, managed, register, start_alone, unregister};

#[cfg(test)]
mod tests {
    use hive_testkit::golden::hold;

    use super::*;
    use crate::daemon::install::testing::{entry, snapshots};

    #[test]
    fn the_unit_starts_again_after_a_failure_and_names_the_home() {
        let entry = entry(
            "/opt/hive tools/bin/hive",
            "/home/dev/Work \"100%\" & Play/hive home",
        );
        let text = unit(&entry);
        hold::snapshot(&snapshots().join("unit.service"), &text)
            .unwrap_or_else(|why| panic!("{why}"));
        for line in [
            "ExecStart=\"/opt/hive tools/bin/hive\" daemon --detached\n",
            "Environment=\"HIVE_HOME=/home/dev/Work \\\"100%%\\\" & Play/hive home\"\n",
            "Restart=on-failure\n",
            "WantedBy=default.target\n",
        ] {
            assert!(text.contains(line), "the unit holds {line}:\n{text}");
        }
        assert_eq!(
            program_of(&text).as_deref(),
            Some("/opt/hive tools/bin/hive"),
            "the program reads back from the unit"
        );
        assert_eq!(
            file(&entry, Path::new("/home/dev/.config")),
            Path::new("/home/dev/.config")
                .join("systemd")
                .join("user")
                .join(format!("{}.service", entry.name()))
        );
        let default = Entry {
            default_home: true,
            ..entry
        };
        assert!(
            !unit(&default).contains("Environment="),
            "the unit of the default home sets no variable"
        );
    }
}
