//! macOS: a LaunchAgent, which runs in the person's session and needs no LaunchDaemon.
//!
//! The property list ([`plist`]) names the label of the entry, the program by its full path with
//! `daemon --detached`, `HIVE_HOME` where the home is not the default one, `RunAtLoad`, and
//! `KeepAlive` with `SuccessfulExit` false, so launchd starts the daemon again after a failure and
//! not after a clean stop. It names no output files: the daemon writes the logs of its home.
//!
//! Its `ProcessType` is `Interactive`. The daemon answers each hook of a harness within the budget
//! of the hook, so it is bound by latency. Under `Background` launchd throttles it, and on a hosted
//! runner of macOS the first hook after a start by launchd found no answer in time and went to the
//! spool, where a daemon started by hand answered it at once. `Adaptive` follows XPC activity,
//! which the daemon has none of, and `Standard` leaves the class to the system.
//!
//! `install` writes `~/Library/LaunchAgents/<label>.plist` and runs
//! `launchctl bootstrap gui/<uid> <file>`; `uninstall` runs `launchctl bootout gui/<uid>/<label>`
//! and removes the file. A bootstrap of a label that is loaded already is taken as done.

use std::path::{Path, PathBuf};

use super::Entry;
use crate::daemon::home::HOME_VAR;

/// The label of an entry: its name. launchd asks only that a label be unique for the user, and a
/// name in the form of a domain would name a domain that is no one's of Hive.
pub fn label(entry: &Entry) -> String {
    entry.name()
}

/// The property list of the agent of an entry.
pub fn plist(entry: &Entry) -> String {
    let label = escaped(&label(entry));
    let program = escaped(&entry.program.to_string_lossy());
    let environment = if entry.default_home {
        String::new()
    } else {
        format!(
            "  <key>EnvironmentVariables</key>\n  <dict>\n    <key>{HOME_VAR}</key>\n    <string>{}</string>\n  </dict>\n",
            escaped(&entry.home.to_string_lossy())
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>daemon</string>
    <string>--detached</string>
  </array>
{environment}  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#
    )
}

/// The file of the agent of an entry under the user's folder `user`.
pub fn file(entry: &Entry, user: &Path) -> PathBuf {
    user.join("Library")
        .join("LaunchAgents")
        .join(format!("{}.plist", label(entry)))
}

/// A text as XML holds it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The program of a property list that [`plist`] wrote: the first string of its arguments.
#[cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "the agents of macOS are read on macOS alone, and by the tests everywhere"
    )
)]
fn program_of(plist: &str) -> Option<String> {
    let arguments = plist.find("<key>ProgramArguments</key>")?;
    let rest = &plist[arguments..];
    let start = rest.find("<string>")? + "<string>".len();
    let end = start + rest[start..].find("</string>")?;
    Some(
        rest[start..end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// What launchd and the files of the user have of the agent of an entry.
#[cfg(target_os = "macos")]
mod system {
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    use super::super::{Done, Entry, Installed, Warning, system, user_folder};
    use super::{file, label, plist, program_of};

    /// The domain of the person's session in launchd: `gui/<uid>`.
    fn domain() -> io::Result<String> {
        let uid = system("id", ["-u"])?;
        Ok(format!("gui/{}", uid.trim()))
    }

    /// Whether launchd has the domain of the person's session, in which it starts an agent.
    pub(in super::super) fn reached() -> io::Result<()> {
        system("launchctl", ["print", &domain()?])
            .map(drop)
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!(
                        "the user has no graphical session, in which launchd starts it: {error}"
                    ),
                )
            })
    }

    /// The file of the agent of an entry in the folder of the user.
    fn agent_file(entry: &Entry) -> io::Result<PathBuf> {
        user_folder()
            .map(|user| file(entry, &user))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))
    }

    /// Whether launchd has the agent of an entry loaded.
    fn loaded(domain: &str, entry: &Entry) -> bool {
        system(
            "launchctl",
            ["print", &format!("{domain}/{}", label(entry))],
        )
        .is_ok()
    }

    /// Writes the agent of an entry and loads it, which starts it (`RunAtLoad`). An agent that is
    /// loaded as it would be written is started where no daemon of the home answers.
    pub(in super::super) fn register(entry: &Entry) -> io::Result<(Done, Vec<Warning>)> {
        let domain = domain()?;
        let file = agent_file(entry)?;
        let text = plist(entry);
        let same = fs::read_to_string(&file).is_ok_and(|was| was == text);
        let loaded = loaded(&domain, entry);
        if same && loaded {
            if !crate::daemon::command::answers(&entry.home) {
                system(
                    "launchctl",
                    ["kickstart", &format!("{domain}/{}", label(entry))],
                )?;
            }
            return Ok((Done::AlreadyInstalled, Vec::new()));
        }
        if loaded {
            system(
                "launchctl",
                ["bootout", &format!("{domain}/{}", label(entry))],
            )?;
        }
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&file, text)?;
        system(
            "launchctl",
            ["bootstrap".as_ref(), domain.as_ref(), file.as_os_str()],
        )?;
        Ok((Done::Installed, Vec::new()))
    }

    /// Has launchd start the agent of an entry, which it loads where it is not loaded.
    pub(in super::super) fn start_alone(entry: &Entry) -> io::Result<()> {
        let domain = domain()?;
        if loaded(&domain, entry) {
            let agent = format!("{domain}/{}", label(entry));
            return system("launchctl", ["kickstart", &agent]).map(drop);
        }
        let file = agent_file(entry)?;
        system(
            "launchctl",
            ["bootstrap".as_ref(), domain.as_ref(), file.as_os_str()],
        )
        .map(drop)
    }

    /// Unloads the agent of an entry, which stops its daemon, and removes its file.
    pub(in super::super) fn unregister(entry: &Entry) -> io::Result<Done> {
        let domain = domain()?;
        let file = agent_file(entry)?;
        let loaded = loaded(&domain, entry);
        if loaded {
            system(
                "launchctl",
                ["bootout", &format!("{domain}/{}", label(entry))],
            )?;
        }
        let removed = match fs::remove_file(&file) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        Ok(if loaded || removed {
            Done::Uninstalled
        } else {
            Done::NothingInstalled
        })
    }

    /// The agent of an entry, as its file names it.
    pub(in super::super) fn installed(entry: &Entry) -> io::Result<Installed> {
        match fs::read_to_string(agent_file(entry)?) {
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

#[cfg(target_os = "macos")]
pub(super) use system::{installed, reached, register, start_alone, unregister};

#[cfg(test)]
mod tests {
    use hive_testkit::golden::hold;

    use super::*;
    use crate::daemon::install::testing::{entry, snapshots};

    /// The type of the document of a property list, as macOS writes it.
    const DOCTYPE: &str = "http://www.apple.com/DTDs/PropertyList-1.0.dtd";

    #[test]
    fn the_agent_is_interactive_so_launchd_does_not_throttle_its_answers() {
        let text = plist(&entry("/usr/local/bin/hive", "/Users/dev/.hive-other"));
        assert!(
            text.contains("<key>ProcessType</key>\n  <string>Interactive</string>"),
            "the agent runs as an interactive process:\n{text}"
        );
        assert!(
            !text.contains("Background"),
            "the agent is no background process:\n{text}"
        );
    }

    #[test]
    fn the_agent_starts_at_load_and_again_after_a_failure_only() {
        let entry = entry(
            "/Applications/Hive.app/Contents/MacOS/hive",
            "/Users/dev/Work & Play/hive home",
        );
        let text = plist(&entry);
        // The check of fixtures holds a snapshot to no address of the web, so the snapshot names
        // the type of the document by a word, and the test holds the address here.
        assert!(
            text.contains(DOCTYPE),
            "the agent names the type of its document"
        );
        let text = text.replace(DOCTYPE, "<the type of a property list>");
        hold::snapshot(&snapshots().join("agent.plist"), &text)
            .unwrap_or_else(|why| panic!("{why}"));
        for part in [
            "<key>RunAtLoad</key>\n  <true/>",
            "<key>KeepAlive</key>\n  <dict>\n    <key>SuccessfulExit</key>\n    <false/>",
            "<key>HIVE_HOME</key>\n    <string>/Users/dev/Work &amp; Play/hive home</string>",
        ] {
            assert!(text.contains(part), "the agent holds {part}:\n{text}");
        }
        assert_eq!(
            program_of(&text).as_deref(),
            Some("/Applications/Hive.app/Contents/MacOS/hive"),
            "the program reads back from the agent"
        );
        assert_eq!(
            file(&entry, Path::new("/Users/dev")),
            Path::new("/Users/dev")
                .join("Library")
                .join("LaunchAgents")
                .join(format!("{}.plist", entry.name()))
        );
        let default = Entry {
            default_home: true,
            ..entry
        };
        assert!(
            !plist(&default).contains("EnvironmentVariables"),
            "the agent of the default home sets no variable"
        );
    }
}
