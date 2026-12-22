//! The checks of the system: `clock`, `long_paths`, `proxy` and `trust`.
//!
//! - `clock`: the machine's clock is not behind the time of the build, which the release sets at
//!   build time in `HIVE_BUILT_AT`, as the seconds since 1970 or as a timestamp of `hive-core`
//!   (`2026-12-15T10:00:00.000Z`). A clock behind it is a `fail`: the times of events and the
//!   lifetimes of tokens go wrong. A build without the time, as a build of a developer, `skip`s.
//! - `long_paths`: Windows, `LongPathsEnabled` that is not 1 is a `warn`: a worktree deep in a
//!   repository may pass the 260 characters that a program without long paths can open. A value
//!   that cannot be read is a `warn` that says why. Elsewhere `skip`.
//! - `proxy`: `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY`, in either case, and on Windows the
//!   user's Internet settings. Hive goes by none of them, since its hooks and commands call the
//!   daemon on the machine itself; the harness goes by the variables, and a browser by the Internet
//!   settings. Variables whose exceptions (`NO_PROXY`) do not spare `127.0.0.1` and `localhost`
//!   are a `warn`: a program that honours them would send the calls to the daemon to the proxy.
//!   Windows spares the loopback address of the Internet settings by itself, so their proxy is a
//!   `warn` only where its exceptions hold [`TAKES_LOOPBACK`], which takes that back. A proxy that
//!   spares the loopback address is a `pass` that names it, and so is a script that names the
//!   proxy, so a report of a node behind a proxy says that it saw it. A proxy and a script are
//!   named by their scheme, host and port alone, without a user or a password. Settings that only
//!   look for a script by themselves, as Windows comes, name no proxy, and the `pass` says that
//!   they look. Internet settings that cannot be read are a `warn` that says why.
//! - `trust`: `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE` and `SSL_CERT_DIR`, where set, name a file
//!   or folder that is there and whose files hold at least one `-----BEGIN CERTIFICATE-----`
//!   (`warn` where not: the harness cannot reach its service through an inspecting proxy). `skip`
//!   where none is set.
//!
//! An answer of the system that cannot be read is a `warn` or a `fail` that says why, and never
//! a `pass`: the rule outranks the shorthand of the design, which wrote such answers as an
//! `Option`.

use std::ffi::OsString;
use std::fs;
use std::io::Read as _;
use std::path::Path;

use hive_core::place::System;
use hive_core::time::Timestamp;

use super::Given;
use crate::doctor::machine::SystemProxy;
use crate::doctor::report::{Check, Findings, Id};

/// The variable of the time of the build, which the release sets.
pub const BUILT_AT_VAR: &str = "HIVE_BUILT_AT";

/// The variables of a proxy, each also in small letters.
pub const PROXY_VARS: [&str; 3] = ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY"];

/// The variable of the exceptions of a proxy, also in small letters.
pub const NO_PROXY: &str = "NO_PROXY";

/// What the exceptions of the Internet settings hold where Windows is not to spare the loopback
/// address, as a program sets it that reads the calls of others.
pub const TAKES_LOOPBACK: &str = "<-loopback>";

/// The variables of trusted certificates.
pub const TRUST_VARS: [&str; 3] = ["NODE_EXTRA_CA_CERTS", "SSL_CERT_FILE", "SSL_CERT_DIR"];

/// What a file of certificates in PEM holds.
pub const PEM: &[u8] = b"-----BEGIN CERTIFICATE-----";

/// The most bytes of a file of certificates that the check reads.
pub const PEM_MOST: u64 = 16 * 1024 * 1024;

/// The most files of a folder of certificates that the check reads.
pub const FOLDER_MOST: usize = 4096;

/// The time of a build as `HIVE_BUILT_AT` gives it: the seconds since 1970, or a timestamp of
/// `hive-core`.
pub fn built_at(text: &str) -> Option<Timestamp> {
    let text = text.trim();
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        let seconds: i64 = text.parse().ok()?;
        return Timestamp::from_unix_millis(seconds.checked_mul(1000)?).ok();
    }
    text.parse().ok()
}

/// The check `clock`.
pub fn clock(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let Some(text) = given.built_at else {
        return Check::skip(Id::Clock, "this build carries no time of its build");
    };
    let Some(built) = built_at(text) else {
        return Check::skip(
            Id::Clock,
            format!("the time of this build, {text:?}, does not read as a time"),
        );
    };
    let now = given.machine.clock().now();
    if now < built {
        return Check::fail(
            Id::Clock,
            format!("the clock of the system says {now}, before this build was made at {built}"),
            "set the system's clock right: the times of events and the lifetimes of tokens go by it",
        );
    }
    Check::pass(
        Id::Clock,
        format!("the clock of the system says {now}, after this build was made at {built}"),
    )
}

/// The check `long_paths`.
pub fn long_paths(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    if given.machine.system() != System::Windows {
        return Check::skip(Id::LongPaths, "not Windows");
    }
    let advice = "an administrator turns them on with the group policy Enable Win32 long paths, or by setting LongPathsEnabled to 1 under HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem";
    match given.machine.long_paths() {
        Ok(Some(1)) => Check::pass(Id::LongPaths, "long paths are allowed"),
        Ok(Some(value)) => Check::warn(
            Id::LongPaths,
            format!(
                "long paths are off (LongPathsEnabled is {value}): a program that does not opt in opens no path of more than 260 characters, as one deep in a worktree"
            ),
            advice,
        ),
        Ok(None) => Check::warn(
            Id::LongPaths,
            "long paths are off (LongPathsEnabled is not set): a program that does not opt in opens no path of more than 260 characters, as one deep in a worktree",
            advice,
        ),
        Err(error) => Check::warn(
            Id::LongPaths,
            format!("whether long paths are allowed cannot be read: {error}"),
            advice,
        ),
    }
}

/// The entries of a list of exceptions, split at commas, semicolons and white space, in small
/// letters.
fn entries(exceptions: &str) -> Vec<String> {
    exceptions
        .split([',', ';', ' ', '\t'])
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Whether the exceptions of `NO_PROXY` leave the loopback address alone: they name `localhost`
/// and `127.0.0.1`, or `*`. `127.0.0.0/8` and `127.*` name the loopback address as well, and
/// `.localhost` and `*.localhost` the name.
pub fn spares_loopback(exceptions: &str) -> bool {
    let entries = entries(exceptions);
    if entries.iter().any(|entry| entry == "*") {
        return true;
    }
    let name = entries
        .iter()
        .any(|entry| matches!(entry.as_str(), "localhost" | ".localhost" | "*.localhost"));
    let address = entries.iter().any(|entry| {
        matches!(
            entry.as_str(),
            "127.0.0.1" | "127.0.0.0/8" | "127.*" | "127.0.0.*" | "127.0.0.1/32"
        )
    });
    name && address
}

/// A proxy as the finding names it: its scheme, host and port, without a user or a password.
pub fn shown_proxy(value: &str) -> String {
    let (scheme, rest) = value
        .split_once("://")
        .map_or(("", value), |(scheme, rest)| (scheme, rest));
    let rest = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
    let host = rest.split('/').next().unwrap_or(rest);
    if scheme.is_empty() {
        host.to_owned()
    } else {
        format!("{scheme}://{host}")
    }
}

/// A variable of the machine in capitals or in small letters, where it is set and not empty.
fn either_case(given: &Given<'_>, name: &str) -> Option<(String, String)> {
    [name.to_owned(), name.to_ascii_lowercase()]
        .into_iter()
        .find_map(|name| {
            let value = given.machine.var(&name)?;
            let value = value.to_string_lossy().trim().to_owned();
            (!value.is_empty()).then_some((name, value))
        })
}

/// The check `proxy`.
pub fn proxy(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let mut findings = Findings::of(Id::Proxy);
    let proxies: Vec<(String, String)> = PROXY_VARS
        .iter()
        .filter_map(|name| either_case(given, name))
        .collect();
    if !proxies.is_empty() {
        let named: Vec<String> = proxies
            .iter()
            .map(|(name, value)| format!("{name} names {}", shown_proxy(value)))
            .collect();
        match either_case(given, NO_PROXY) {
            Some((name, exceptions)) if spares_loopback(&exceptions) => findings.pass(format!(
                "{}, and {name} spares the loopback address",
                named.join(", ")
            )),
            Some((name, _)) => findings.warn(
                format!(
                    "{}, and {name} does not spare the loopback address: a program that honours them sends the calls to the daemon to the proxy",
                    named.join(", ")
                ),
                "add localhost,127.0.0.1 to NO_PROXY and no_proxy",
            ),
            None => findings.warn(
                format!(
                    "{}, and no NO_PROXY spares the loopback address: a program that honours them sends the calls to the daemon to the proxy",
                    named.join(", ")
                ),
                "set NO_PROXY and no_proxy to localhost,127.0.0.1",
            ),
        }
    }
    let system = match given.machine.system_proxy() {
        Ok(system) => system,
        Err(error) => {
            findings.warn(
                format!("the proxy of the Internet settings cannot be read: {error}"),
                format!("look at the proxy in the Internet settings, and where its exceptions hold {TAKES_LOOPBACK}, take that out"),
            );
            None
        }
    };
    if let Some(system) = &system {
        internet(system, proxies.is_empty(), &mut findings);
    }
    let check = findings.check();
    if check.says.is_empty() {
        return Check::pass(
            Id::Proxy,
            if system.is_some_and(|system| system.detects) {
                "no proxy is named; the Internet settings look for one by themselves, as Windows comes, and a browser goes by what they find"
            } else {
                "no proxy is named"
            },
        );
    }
    check
}

/// What the check `proxy` finds in the Internet settings of Windows. `no_variable` says that no
/// variable of the environment names a proxy, by which the harness would go.
fn internet(system: &SystemProxy, no_variable: bool, findings: &mut Findings) {
    let named = match (&system.server, &system.script) {
        (None, None) => return,
        (Some(server), None) => shown_proxy(server),
        (None, Some(script)) => format!("by the script of {}", shown_proxy(script)),
        (Some(server), Some(script)) => format!(
            "{} and another by the script of {}",
            shown_proxy(server),
            shown_proxy(script)
        ),
    };
    if system.server.is_some()
        && entries(&system.exceptions)
            .iter()
            .any(|entry| entry == TAKES_LOOPBACK)
    {
        findings.warn(
            format!("the Internet settings name the proxy {named}, and their exceptions hold {TAKES_LOOPBACK}: a browser sends the page of the daemon to the proxy"),
            format!("take {TAKES_LOOPBACK} out of the exceptions of the proxy in the Internet settings"),
        );
        return;
    }
    let harness = if no_variable {
        "; Claude Code goes by HTTPS_PROXY and HTTP_PROXY, which are not set"
    } else {
        ""
    };
    findings.pass(format!(
        "the Internet settings name the proxy {named}: a browser goes by them, and Windows spares the loopback address; Hive goes by no proxy{harness}"
    ));
}

/// The check `trust`.
pub fn trust(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let named: Vec<(&str, OsString)> = TRUST_VARS
        .iter()
        .filter_map(|name| {
            let value = given.machine.var(name)?;
            (!value.is_empty()).then_some((*name, value))
        })
        .collect();
    if named.is_empty() {
        return Check::skip(
            Id::Trust,
            "the environment names no file of trusted certificates",
        );
    }
    let mut findings = Findings::of(Id::Trust);
    for (name, value) in named {
        let paths: Vec<std::path::PathBuf> = if name == "SSL_CERT_DIR" {
            std::env::split_paths(&value).collect()
        } else {
            vec![value.into()]
        };
        for path in paths {
            let advice =
                format!("point {name} at the certificates of the proxy in PEM, or unset it");
            match holds_certificates(&path) {
                Ok(true) => findings.pass(format!(
                    "{name} names {}, which holds certificates",
                    path.display()
                )),
                Ok(false) => findings.warn(
                    format!(
                        "{name} names {}, which holds no certificate in PEM: the harness cannot reach its service through an inspecting proxy",
                        path.display()
                    ),
                    advice,
                ),
                Err(error) => findings.warn(
                    format!(
                        "{name} names {}, which does not read ({error}): the harness cannot reach its service through an inspecting proxy",
                        path.display()
                    ),
                    advice,
                ),
            }
        }
    }
    findings.check()
}

/// Whether a file, or a file of a folder, holds a certificate in PEM.
fn holds_certificates(path: &Path) -> std::io::Result<bool> {
    let metadata = fs::metadata(path)?;
    if metadata.is_dir() {
        for entry in fs::read_dir(path)?.take(FOLDER_MOST) {
            let file = entry?.path();
            if file.is_file() && pem(&file).unwrap_or(false) {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    pem(path)
}

/// Whether a file holds a certificate in PEM, in its first [`PEM_MOST`] bytes.
fn pem(file: &Path) -> std::io::Result<bool> {
    let mut bytes = Vec::new();
    fs::File::open(file)?
        .take(PEM_MOST)
        .read_to_end(&mut bytes)?;
    Ok(bytes.windows(PEM.len()).any(|window| window == PEM))
}

#[cfg(test)]
mod tests {
    use std::io;

    use hive_core::clock::SimulatedClock;

    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;

    #[test]
    fn spares_loopback() {
        for (exceptions, spared) in [
            ("", false),
            ("localhost,127.0.0.1", true),
            ("LOCALHOST, 127.0.0.1", true),
            ("localhost", false),
            ("127.0.0.1", false),
            ("*", true),
            ("<local>", false),
            ("localhost;127.0.0.0/8", true),
            (".localhost 127.*", true),
            ("example.org,localhost.example.org,127.0.0.10", false),
            ("::1,localhost", false),
        ] {
            assert_eq!(super::spares_loopback(exceptions), spared, "{exceptions:?}");
        }
    }

    #[test]
    fn clock_behind_the_build_fails() {
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        let built = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        machine.clock = SimulatedClock::new(
            Timestamp::from_unix_millis(built.unix_millis() - 1000).expect("a time"),
        );
        let mut given = machine.given(&folder);
        given.built_at = Some("1893456000");
        let behind = clock(&given, &[]);
        assert_eq!(behind.state, State::Fail, "{behind:?}");
        assert!(
            behind.says.contains("2030-01-01T00:00:00.000Z"),
            "{behind:?}"
        );
        given.built_at = Some("2029-12-31T23:59:58.000Z");
        assert_eq!(clock(&given, &[]).state, State::Pass);
        given.built_at = None;
        assert_eq!(clock(&given, &[]).state, State::Skip);
        given.built_at = Some("yesterday");
        assert_eq!(clock(&given, &[]).state, State::Skip);
    }

    #[test]
    fn a_proxy_is_named_without_its_user_and_password() {
        assert_eq!(
            shown_proxy("http://someone:secret@proxy.example:3128/"),
            "http://proxy.example:3128"
        );
        assert_eq!(shown_proxy("proxy.example:3128"), "proxy.example:3128");
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        assert_eq!(proxy(&machine.given(&folder), &[]).state, State::Pass);
        machine.set("https_proxy", "http://someone:secret@proxy.example:3128");
        let taken = proxy(&machine.given(&folder), &[]);
        assert_eq!(taken.state, State::Warn, "{taken:?}");
        assert!(!taken.says.contains("secret"), "{taken:?}");
        machine.set("NO_PROXY", "localhost,127.0.0.1");
        let spared = proxy(&machine.given(&folder), &[]);
        assert_eq!(spared.state, State::Pass, "{spared:?}");
        assert!(
            spared.says.contains("proxy.example:3128"),
            "a pass names the proxy: {spared:?}"
        );
        machine.vars.clear();
        machine.proxy = Err(io::ErrorKind::PermissionDenied);
        let unread = proxy(&machine.given(&folder), &[]);
        assert_eq!(unread.state, State::Warn, "{unread:?}");
        assert!(unread.says.contains("cannot be read"), "{unread:?}");
    }

    /// What the check says of these Internet settings, with no variable of a proxy but `vars`.
    fn of_the_settings(settings: &SystemProxy, vars: &[(&str, &str)]) -> Check {
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        for (name, value) in vars {
            machine.set(name, value);
        }
        machine.proxy = Ok(Some(settings.clone()));
        proxy(&machine.given(&folder), &[])
    }

    const NONE: SystemProxy = SystemProxy {
        detects: false,
        script: None,
        server: None,
        exceptions: String::new(),
    };

    #[test]
    fn a_script_that_names_the_proxy_is_said_and_so_is_who_goes_by_it() {
        let script = SystemProxy {
            detects: true,
            script: Some("http://someone:secret@wpad.example/proxy.pac?key=secret".to_owned()),
            ..NONE
        };
        let by_script = of_the_settings(&script, &[]);
        assert_eq!(by_script.state, State::Pass, "{by_script:?}");
        for said in [
            "by the script of http://wpad.example",
            "a browser goes by them",
            "Hive goes by no proxy",
            "Claude Code goes by HTTPS_PROXY and HTTP_PROXY, which are not set",
        ] {
            assert!(by_script.says.contains(said), "{said}: {by_script:?}");
        }
        for wrong in ["no proxy is named", "secret"] {
            assert!(!by_script.says.contains(wrong), "{wrong}: {by_script:?}");
        }
        let both = of_the_settings(
            &script,
            &[
                ("HTTPS_PROXY", "http://proxy.example:3128"),
                ("NO_PROXY", "localhost,127.0.0.1"),
            ],
        );
        assert_eq!(both.state, State::Pass, "{both:?}");
        assert!(!both.says.contains("are not set"), "{both:?}");
        let looks = of_the_settings(
            &SystemProxy {
                detects: true,
                ..NONE
            },
            &[],
        );
        assert_eq!(looks.state, State::Pass, "{looks:?}");
        assert!(
            looks.says.contains("no proxy is named") && looks.says.contains("look for one"),
            "{looks:?}"
        );
        assert_eq!(of_the_settings(&NONE, &[]).says, "no proxy is named");
    }

    #[test]
    fn windows_spares_the_loopback_address_of_the_internet_settings_unless_they_take_it() {
        for exceptions in ["", "*.example.org", "<local>"] {
            let spared = of_the_settings(
                &SystemProxy {
                    server: Some("proxy.example:8080".to_owned()),
                    exceptions: exceptions.to_owned(),
                    ..NONE
                },
                &[],
            );
            assert_eq!(spared.state, State::Pass, "{exceptions:?}: {spared:?}");
            assert!(spared.says.contains("proxy.example:8080"), "{spared:?}");
        }
        let taken = of_the_settings(
            &SystemProxy {
                server: Some("proxy.example:8080".to_owned()),
                exceptions: "*.example.org;<-Loopback>".to_owned(),
                ..NONE
            },
            &[],
        );
        assert_eq!(taken.state, State::Warn, "{taken:?}");
        assert!(
            taken
                .advice
                .as_deref()
                .is_some_and(|advice| advice.contains("take <-loopback> out")),
            "{taken:?}"
        );
    }

    #[test]
    fn long_paths_off_warns() {
        let folder = std::env::temp_dir();
        let mut machine = Fake::in_folder(&folder);
        machine.system = System::Windows;
        assert_eq!(long_paths(&machine.given(&folder), &[]).state, State::Pass);
        machine.long_paths = Ok(Some(0));
        assert_eq!(long_paths(&machine.given(&folder), &[]).state, State::Warn);
        machine.long_paths = Ok(None);
        assert_eq!(long_paths(&machine.given(&folder), &[]).state, State::Warn);
        machine.long_paths = Err(io::ErrorKind::PermissionDenied);
        let unread = long_paths(&machine.given(&folder), &[]);
        assert_eq!(unread.state, State::Warn, "{unread:?}");
        assert!(unread.says.contains("cannot be read"), "{unread:?}");
        machine.system = System::Linux;
        assert_eq!(long_paths(&machine.given(&folder), &[]).state, State::Skip);
    }

    #[test]
    fn trust_reads_the_files_that_the_environment_names() {
        let folder = std::env::temp_dir().join(format!("hive-doctor-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder");
        let mut machine = Fake::in_folder(&folder);
        assert_eq!(trust(&machine.given(&folder), &[]).state, State::Skip);
        let file = folder.join("proxy.pem");
        fs::write(
            &file,
            b"-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n",
        )
        .expect("a certificate");
        machine.set("NODE_EXTRA_CA_CERTS", &file);
        machine.set("SSL_CERT_DIR", &folder);
        assert_eq!(trust(&machine.given(&folder), &[]).state, State::Pass);
        machine.set("SSL_CERT_FILE", folder.join("gone.pem"));
        let gone = trust(&machine.given(&folder), &[]);
        assert_eq!(gone.state, State::Warn, "{gone:?}");
        assert!(gone.says.contains("SSL_CERT_FILE"), "{gone:?}");
        fs::write(&file, b"no certificate").expect("a file");
        machine.vars.remove("SSL_CERT_FILE");
        machine.vars.remove("SSL_CERT_DIR");
        assert_eq!(trust(&machine.given(&folder), &[]).state, State::Warn);
        let _ = fs::remove_dir_all(&folder);
    }
}
