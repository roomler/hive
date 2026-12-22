//! The names that the system gives this node and the home of the user, which a report replaces
//! ([`super::report::Plain`]).
//!
//! The variables do not hold them all: macOS sets neither `COMPUTERNAME` nor, for a program,
//! `HOSTNAME`; on Windows `COMPUTERNAME` is the NetBIOS name, at most 15 characters, which may
//! differ from the DNS name of the node in every character; and a Windows output may spell the home
//! in its short form (`C:\Users\ZORBLA~1`).
//! So the selftest asks the system once, in [`super::Env::of_this_process`], and a test gives
//! [`super::Env`] the names whole.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;

/// The names of this node: the values of `COMPUTERNAME` and `HOSTNAME` where they are set, and the
/// names that the system gives, `hosts`. Each once, in that order, compared without case.
pub fn nodes(vars: &BTreeMap<String, OsString>, hosts: Vec<String>) -> Vec<String> {
    let mut nodes: Vec<String> = Vec::new();
    let given = ["COMPUTERNAME", "HOSTNAME"].into_iter().filter_map(|name| {
        vars.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .and_then(|(_, value)| value.to_str())
            .map(str::to_owned)
    });
    for node in given.chain(hosts) {
        let node = node.trim().to_owned();
        if !node.is_empty() && !nodes.iter().any(|known| known.eq_ignore_ascii_case(&node)) {
            nodes.push(node);
        }
    }
    nodes
}

/// A form of the name of a node that the system may give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The name of the node alone.
    Host,
    /// The name of the node with its domain, which may name an organisation.
    FullyQualified,
}

/// The forms that [`hosts`] asks the system for, in that order.
const FORMS: [Form; 2] = [Form::Host, Form::FullyQualified];

/// The names that `source` gives of each of [`FORMS`], in that order, without the forms it does not
/// give. [`hosts`] gives the system as the source, and a test gives one of its own.
fn hosts_of(source: impl FnMut(Form) -> Option<String>) -> Vec<String> {
    FORMS.into_iter().filter_map(source).collect()
}

/// The names that the system gives this node: `gethostname` on macOS and Linux, which gives no
/// fully qualified form of its own, and on Windows the DNS host name and the fully qualified DNS
/// name of `GetComputerNameExW`. None where a call fails.
#[cfg(unix)]
pub fn hosts() -> Vec<String> {
    hosts_of(|form| match form {
        Form::Host => host(),
        Form::FullyQualified => None,
    })
}

/// The name of `gethostname`, or `None` where it fails.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "gethostname, which the standard library does not give"
)]
fn host() -> Option<String> {
    // The longest name of a node is 255 bytes on every system, and one more holds its end.
    let mut buffer = [0u8; 257];
    // SAFETY: the buffer is valid for its length, and `gethostname` writes no more than it.
    let done = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len() - 1) };
    if done != 0 {
        return None;
    }
    let end = buffer.iter().position(|&byte| byte == 0)?;
    let name = String::from_utf8_lossy(buffer.get(..end)?)
        .trim()
        .to_owned();
    (!name.is_empty()).then_some(name)
}

/// See the Unix one.
#[cfg(windows)]
pub fn hosts() -> Vec<String> {
    use windows_sys::Win32::System::SystemInformation::{
        ComputerNameDnsFullyQualified, ComputerNameDnsHostname,
    };

    hosts_of(|form| {
        computer_name(match form {
            Form::Host => ComputerNameDnsHostname,
            Form::FullyQualified => ComputerNameDnsFullyQualified,
        })
    })
}

/// The name of the node of the form `format` that `GetComputerNameExW` gives, or `None` where it
/// fails or gives none.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "GetComputerNameExW, which the standard library does not give"
)]
fn computer_name(
    format: windows_sys::Win32::System::SystemInformation::COMPUTER_NAME_FORMAT,
) -> Option<String> {
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::System::SystemInformation::GetComputerNameExW;

    // A DNS name is at most 255 characters, and one more holds its end.
    let mut buffer = vec![0u16; 256];
    let mut size = u32::try_from(buffer.len()).ok()?;
    // SAFETY: the buffer is valid for `size` characters, and the call writes no more than that.
    let mut done = unsafe { GetComputerNameExW(format, buffer.as_mut_ptr(), &raw mut size) };
    if done == 0 {
        // Where the buffer was too short, `size` is now what it needs, its end counted.
        buffer = vec![0u16; usize::try_from(size).ok()?.max(1)];
        size = u32::try_from(buffer.len()).ok()?;
        // SAFETY: as above, with the buffer of the size that the system asked for.
        done = unsafe { GetComputerNameExW(format, buffer.as_mut_ptr(), &raw mut size) };
    }
    if done == 0 {
        return None;
    }
    // On success `size` is the length of the name, its end not counted.
    buffer.truncate(usize::try_from(size).ok()?);
    let name = OsString::from_wide(&buffer).into_string().ok()?;
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

/// See the Unix one.
#[cfg(not(any(unix, windows)))]
pub fn hosts() -> Vec<String> {
    hosts_of(|_| None)
}

/// The short form of `path` that Windows gives where its folders have one, or `None` where it is
/// the same as `path`, where the path does not exist, and on macOS and Linux.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "GetShortPathNameW, which the standard library does not give"
)]
pub fn short(path: &Path) -> Option<String> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut buffer = vec![0u16; 1024];
    loop {
        let size = u32::try_from(buffer.len()).ok()?;
        // SAFETY: `wide` ends with 0, and the buffer is valid for `size` characters.
        let length = unsafe { GetShortPathNameW(wide.as_ptr(), buffer.as_mut_ptr(), size) };
        let length = usize::try_from(length).ok()?;
        if length == 0 {
            return None;
        }
        if length < buffer.len() {
            buffer.truncate(length);
            break;
        }
        // The buffer was too short, and `length` is what it needs, its end counted.
        buffer = vec![0u16; length];
    }
    let short = OsString::from_wide(&buffer).into_string().ok()?;
    let long = path.to_str()?;
    (!short.eq_ignore_ascii_case(long.trim_end_matches(['/', '\\']))
        && !short.eq_ignore_ascii_case(long))
    .then_some(short)
}

/// See the Windows one.
#[cfg(not(windows))]
pub fn short(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use std::path::PathBuf;

    use super::{Form, hosts_of, nodes};
    use crate::selftest::report::Plain;
    use crate::selftest::{Env, System};

    #[test]
    fn the_names_of_the_node_come_from_the_variables_and_the_system() {
        let vars: BTreeMap<String, OsString> = [
            ("ComputerName", "BOX-OF-QUUX"),
            ("HOSTNAME", "box-of-quux"),
            ("USER", "quux"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), OsString::from(value)))
        .collect();
        assert_eq!(
            nodes(&vars, vec!["quux-mac.example.test\n".to_owned()]),
            ["BOX-OF-QUUX", "quux-mac.example.test"],
            "each name once, without case, and the system's name after the variables"
        );
        assert_eq!(
            nodes(&BTreeMap::new(), vec![" ".to_owned()]),
            Vec::<String>::new()
        );
    }

    /// The fully qualified name that the system gives is a name of the node, and a report replaces
    /// it, its domain and the organisation that the domain names. A source of its own stands in for
    /// the system, which gives no domain on a node that has none.
    #[test]
    fn the_fully_qualified_name_of_the_node_is_asked_for_and_replaced() {
        let asked = hosts_of(|form| {
            Some(match form {
                Form::Host => "quuxbox".to_owned(),
                Form::FullyQualified => "quuxbox.zorbcorp.example.test".to_owned(),
            })
        });
        assert_eq!(
            asked,
            ["quuxbox", "quuxbox.zorbcorp.example.test"],
            "the name of the node and its fully qualified name, in that order"
        );
        assert_eq!(
            hosts_of(|form| (form == Form::FullyQualified).then(|| "quuxbox.lan".to_owned())),
            ["quuxbox.lan"],
            "a form that the source does not give is left out"
        );
        let vars: BTreeMap<String, OsString> = [("HOSTNAME", "quuxbox")]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), OsString::from(value)))
            .collect();
        let env = Env {
            program: PathBuf::from("hive"),
            system: System::Linux,
            nodes: nodes(&vars, asked),
            vars,
            identity: None,
            elevated: false,
            short_homes: Vec::new(),
        };
        assert_eq!(
            Plain::of(&env, None).said(
                "quuxbox.zorbcorp.example.test refused; zorbcorp.example.test and ZorbCorp said"
            ),
            "<node> refused; <domain> and <domain> said",
            "the fully qualified name, its domain and the organisation alone are replaced"
        );
    }

    /// macOS and Linux give the name of the node from the system, where no variable holds it.
    #[cfg(unix)]
    #[test]
    fn the_system_names_this_node() {
        let host = super::host().expect("the system gives the name of this node");
        assert!(
            !host.is_empty() && !host.contains('\0'),
            "the system gives a name with no zero character"
        );
        assert!(
            crate::selftest::Env::of_this_process()
                .expect("this process says what it runs")
                .nodes
                .iter()
                .any(|node| node.eq_ignore_ascii_case(&host)),
            "the environment of this process holds the name that the system gives, in any case"
        );
    }

    /// Windows gives the DNS name of the node, which `hostname.exe` prints and which may differ
    /// from `COMPUTERNAME` in every character, and the environment of this process holds it. The
    /// test says no name: an assertion that fails says only that the name is missing.
    #[cfg(windows)]
    #[test]
    fn the_system_names_this_node_on_windows() {
        let hosts = super::hosts();
        assert!(
            !hosts.is_empty(),
            "the system gives the DNS name of this node"
        );
        let system = std::env::var_os("SystemRoot").expect("Windows names its folder");
        let answer = std::process::Command::new(
            std::path::Path::new(&system)
                .join("System32")
                .join("hostname.exe"),
        )
        .output()
        .expect("hostname.exe runs");
        assert!(answer.status.success(), "hostname.exe ends with 0");
        let named = String::from_utf8_lossy(&answer.stdout).trim().to_owned();
        assert!(!named.is_empty(), "hostname.exe names this node");
        let nodes = crate::selftest::Env::of_this_process()
            .expect("this process says what it runs")
            .nodes;
        assert!(
            nodes.iter().any(|node| node.eq_ignore_ascii_case(&named)),
            "the environment of this process holds the name that hostname.exe gives"
        );
        assert!(
            hosts
                .iter()
                .all(|host| nodes.iter().any(|node| node.eq_ignore_ascii_case(host))),
            "the environment of this process holds each name that the system gives"
        );
    }

    /// Windows gives a short form of a folder whose name does not fit eight characters, and the
    /// selftest finds it, where the volume makes short forms at all.
    #[cfg(windows)]
    #[test]
    fn windows_gives_the_short_form_of_a_long_folder() {
        let home =
            hive_testkit::runner::home::Home::new("selftest-short").expect("a folder of the test");
        let long = home.folder().join("a folder with a long name");
        std::fs::create_dir_all(&long).expect("the long folder");
        match super::short(&long) {
            Some(short) => assert!(
                short.contains('~') && !short.contains("a folder with a long name"),
                "{short:?}"
            ),
            // A volume may make no short forms (fsutil 8dot3name). Then no output spells one.
            None => eprintln!("this volume makes no short forms"),
        }
    }
}
