//! The publishing step: a text leaves the home only where it holds no name of the landscape or of
//! the carrier, no address and no path of a home.
//!
//! It holds the text to the rules of the check of the fixtures (`scrub::check::check`), with these
//! names as the person's own names:
//!
//! - every name of a node of the landscape, every user that it names, its carrier's organisation;
//! - every name, display name, id, overlay address and name of that address that the carrier
//!   listed ([`super::carrier::Device`]), of every device and not only of the test nodes;
//! - the names of this computer and its user, and the file of the person's names
//!   (`HIVE_OWN_NAMES`), as `scrub::check::own_names` finds them;
//! - the names of this computer and its user once more, which `own_names` does not look for on a
//!   runner of CI: the variables `COMPUTERNAME`, `HOSTNAME`, `USER`, `USERNAME` and `LOGNAME`,
//!   the files of the name of the host of Linux, what the program `hostname` prints, and on macOS
//!   each of the three names that the system keeps apart, as `scutil --get` prints them: the
//!   `ComputerName` that the person reads in the settings, the `LocalHostName` that the network
//!   knows with `.local` after it, and the `HostName` where one is set ([`host_programs`]). Each
//!   host counts whole and by its first label. `gethostname`, which `hostname` prints, gives
//!   only one of them on macOS, and the `ComputerName` never.
//!
//! So a hostname, a name that the person gave, an address of the overlay, a home folder or a name
//! of the person in a report or a table fails the step, with the line and the rule, never the text.
//! A finding of any rule fails it. Nothing is written then. Where no source gives the name of this
//! computer, the step fails, since that name is not known.
//!
//! The check looks for a name of three characters or more that is none of the stock names that it
//! passes, as `ubuntu`, `admin`, `user` or `hive`. A shorter name and a stock name pass it, so a
//! landscape gives its nodes and users names of their own.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::scrub::check::{Finding, check, own_names};

use super::carrier::Device;
use super::carrier::bounded;
use super::landscape::Landscape;

/// How long a program of [`host_programs`] has to print a name of this computer, which it does at
/// once.
const HOSTNAME_WAIT: Duration = Duration::from_secs(10);

/// The names that a published text may not hold.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Names(pub Vec<String>);

impl Names {
    /// The names of the landscape, of the carrier's list, and of this computer.
    pub fn of(landscape: &Landscape, devices: &[Device], repository: &Path) -> io::Result<Self> {
        Self::with_own(landscape, devices, own_names(repository)?)
    }

    /// As [`Names::of`], with the person's own names given: none where a runner of CI finds none,
    /// and the names of this computer are still among them.
    pub(crate) fn with_own(
        landscape: &Landscape,
        devices: &[Device],
        own: Vec<String>,
    ) -> io::Result<Self> {
        let mut names: Vec<String> = Vec::new();
        names.extend(landscape.carrier.org.clone());
        for node in &landscape.nodes {
            names.push(node.name.clone());
            names.extend(node.user.clone());
        }
        for device in devices {
            names.push(device.id.clone());
            names.push(device.name.clone());
            names.extend(device.aliases.iter().cloned());
        }
        names.extend(own);
        names.extend(this_computer()?);
        let mut kept: Vec<String> = Vec::new();
        for name in names {
            let name = name.trim().to_owned();
            if !name.is_empty() && !kept.iter().any(|have| have.eq_ignore_ascii_case(&name)) {
                kept.push(name);
            }
        }
        Ok(Names(kept))
    }
}

/// The names of this computer and its user that the module doc lists last.
fn this_computer() -> io::Result<Vec<String>> {
    let var = |name: &str| std::env::var(name).ok();
    let users: Vec<String> = ["USER", "USERNAME", "LOGNAME"]
        .into_iter()
        .filter_map(var)
        .collect();
    let mut hosts: Vec<String> = ["COMPUTERNAME", "HOSTNAME"]
        .into_iter()
        .filter_map(var)
        .collect();
    hosts.extend(
        ["/proc/sys/kernel/hostname", "/etc/hostname"]
            .into_iter()
            .filter_map(|file| fs::read_to_string(file).ok()),
    );
    for (program, words) in host_programs() {
        hosts.extend(printed_host_name(program, &words)?);
    }
    this_computer_of(users, &hosts)
}

/// The names that macOS keeps for a computer apart from one another, each as `scutil --get`
/// takes it.
pub const MACOS_NAMES: [&str; 3] = ["ComputerName", "LocalHostName", "HostName"];

/// The programs that print a name of this computer, each with its words: `hostname` on every
/// system, and on macOS `scutil --get` with each of [`MACOS_NAMES`].
pub fn host_programs() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut programs = vec![("hostname", Vec::new())];
    if cfg!(target_os = "macos") {
        programs.extend(MACOS_NAMES.map(|name| ("scutil", vec!["--get", name])));
    }
    programs
}

/// The names of this computer from its sources: the names of its user, and each host whole and its
/// first label. Where no source gave a host, the name that a text must not hold is not known, and
/// the step fails rather than let a text with that name through.
pub(crate) fn this_computer_of(users: Vec<String>, hosts: &[String]) -> io::Result<Vec<String>> {
    let mut names = users;
    let mut known = false;
    for host in hosts {
        let host = host.trim().trim_end_matches('.');
        if host.is_empty() {
            continue;
        }
        known = true;
        names.push(host.to_owned());
        names.extend(host.split('.').next().map(str::to_owned));
    }
    if !known {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the name of this computer is not known",
        ));
    }
    Ok(names)
}

/// A name of this computer as `program` with `words` prints it: none where the system has no
/// such program or it fails, as `scutil` does for a name that is not set, and an error where it
/// does not end within its wait, since the name that a text must not hold is not known then.
fn printed_host_name(program: &str, words: &[&str]) -> io::Result<Option<String>> {
    let mut command = Command::new(program);
    command.args(words);
    let printed = match bounded::run(program, command, None, HOSTNAME_WAIT, 4096) {
        Ok(printed) => printed,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    match printed.code {
        None => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "the program {program} did not end within {HOSTNAME_WAIT:?}, so the name of this computer is not known"
            ),
        )),
        Some(0) => Ok(Some(
            String::from_utf8_lossy(&printed.output).trim().to_owned(),
        )),
        Some(_) => Ok(None),
    }
}

/// The findings in `text`, which a file of the name `file` would hold. None is a pass.
pub fn hold(file: &Path, text: &str, names: &Names) -> Vec<Finding> {
    check(file, text.as_bytes(), None, &names.0)
}

/// Writes `text` to `to` where it holds no finding, and gives the findings otherwise, each
/// naming the file by its name alone.
pub fn write(to: &Path, text: &str, names: &Names) -> io::Result<Vec<Finding>> {
    let file = to.file_name().map_or(to, Path::new);
    let findings = hold(file, text, names);
    if findings.is_empty() {
        fs::write(to, text)?;
    }
    Ok(findings)
}
