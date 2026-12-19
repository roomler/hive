//! The probe: what it prints on each system reads, and on this computer it prints no name and no
//! path.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::json;

use super::{checkout, device, shell_here, world};
use crate::nodes::carrier::bounded;
use crate::nodes::carrier::{Carrier, Target};
use crate::nodes::landscape::Arch;
use crate::nodes::probe::{self, Facts, KEYS, RunsAs};
use crate::nodes::remote::PROBE_LIMIT;
use crate::nodes::shell::Shell;
use crate::scrub::check::{check, own_names};

/// The node of the tests, an invented name.
const NODE: &str = "box-e";

/// What the probe of each system prints, as a node of it prints it, each with what it says.
#[test]
fn the_probe_reads_each_system() {
    let windows = "system=windows\r\narch=AMD64\r\nwindows_identity=user\r\nlanguage_mode=FullLanguage\r\ntools=tar,curl,certutil\r\nfree_mb=51200\r\n";
    assert_eq!(
        Facts::read(windows),
        Ok(Facts {
            system: "windows".to_owned(),
            arch: Some(Arch::X86_64),
            runs_as: RunsAs::User,
            user_uid: None,
            language_mode: Some("FullLanguage".to_owned()),
            tools: vec!["tar".to_owned(), "curl".to_owned(), "certutil".to_owned()],
            free_mb: Some(51200),
        })
    );
    let locked = "system=windows\narch=ARM64\nwindows_identity=elevated\nlanguage_mode=ConstrainedLanguage\ntools=\nfree_mb=900\n";
    let read = Facts::read(locked).expect("a locked-down node reads");
    assert_eq!(
        (
            read.arch,
            read.runs_as,
            read.language_mode.as_deref(),
            read.tools.len()
        ),
        (
            Some(Arch::Aarch64),
            RunsAs::Elevated,
            Some("ConstrainedLanguage"),
            0
        )
    );
    let system = "Cannot set property.\nsystem=windows\narch=AMD64\nwindows_identity=system\n";
    assert_eq!(
        Facts::read(system).map(|facts| facts.runs_as),
        Ok(RunsAs::System)
    );
    let mac = "system=darwin\narch=arm64\nuid=0\nuser_uid=501\ntools=curl,tar,shasum,launchctl,sudo,\nfree_mb=120000\n";
    let read = Facts::read(mac).expect("a Mac reads");
    assert_eq!(
        (read.system.as_str(), read.arch, read.runs_as, read.user_uid),
        ("darwin", Some(Arch::Aarch64), RunsAs::Root, Some(501))
    );
    assert!(read.has("launchctl") && !read.has("runuser"));
    let linux = "system=linux\narch=aarch64\nuid=1000\ntools=curl,tar,sha256sum,\nfree_mb=20000\n";
    let read = Facts::read(linux).expect("a server of Linux reads");
    assert_eq!(
        (read.system.as_str(), read.arch, read.runs_as, read.user_uid),
        ("linux", Some(Arch::Aarch64), RunsAs::User, None)
    );
    let odd = "system=linux\narch=riscv64\nuid=1000\n";
    assert_eq!(Facts::read(odd).map(|facts| facts.arch), Ok(None));
    for (wrong, says) in [
        ("arch=x86_64\nuid=1000\n", "no `system`"),
        ("system=windows\narch=AMD64\n", "no `windows_identity`"),
        (
            "system=windows\nwindows_identity=admin\n",
            "none that the runner knows",
        ),
        ("system=linux\nuid=me\n", "no number"),
        ("system=linux\n", "no `uid`"),
        ("system=linux\nuid=1000\nuid=0\n", "twice"),
        ("system=linux\nuid=0\nuser_uid=99999999999\n", "no id"),
    ] {
        match Facts::read(wrong) {
            Err(why) => assert!(why.contains(says), "{wrong:?}: {why}"),
            Ok(facts) => panic!("{wrong:?} read as {facts:?}"),
        }
    }

    for (shell, facts) in probe_here() {
        let system = match std::env::consts::OS {
            "macos" => "darwin",
            other => other,
        };
        if shell == shell_here() {
            assert_eq!(facts.system, system, "{shell:?}");
            let arch = match std::env::consts::ARCH {
                "x86_64" => Some(Arch::X86_64),
                "aarch64" => Some(Arch::Aarch64),
                _ => None,
            };
            assert_eq!(facts.arch, arch, "{shell:?}");
        }
        assert_ne!(facts.runs_as, RunsAs::System, "{shell:?}");
        assert!(facts.has("tar"), "{shell:?}: {facts:?}");
        assert!(
            facts.free_mb.is_some_and(|free| free > 0),
            "{shell:?}: {facts:?}"
        );
    }
}

/// The probe of each shell of this computer, run through the fake carrier, with its facts.
fn probe_here() -> Vec<(Shell, Facts)> {
    let mut shells = vec![shell_here()];
    if cfg!(windows) {
        shells.push(Shell::Sh);
    }
    shells
        .into_iter()
        .map(|shell| {
            let output = probe_output(shell);
            let facts =
                Facts::read(&output).unwrap_or_else(|why| panic!("{shell:?}: {why}: {output}"));
            (shell, facts)
        })
        .collect()
}

/// What the probe printed on this computer in `shell`, through the fake carrier.
fn probe_output(shell: Shell) -> String {
    let (_home, _world, carrier) = world("probe", &json!([device(NODE, true)]), &[]);
    let user = std::env::var("USER")
        .ok()
        .filter(|_| shell == Shell::Sh && !cfg!(windows));
    let line = probe::line(shell, user.as_deref()).expect("the probe's line");
    let ran = carrier
        .run(&Target { name: NODE, shell }, &line, PROBE_LIMIT)
        .unwrap_or_else(|failure| panic!("{shell:?}: the probe did not run: {failure:?}"));
    assert_eq!(ran.code, 0, "{shell:?}: {ran:?}");
    if user.is_some() {
        assert!(ran.output.contains("user_uid="), "{ran:?}");
    }
    ran.output
}

/// The name of this computer as the program `hostname` prints it, where it does.
fn host_name() -> Option<String> {
    let ran = bounded::run(
        "hostname",
        Command::new("hostname"),
        None,
        Duration::from_secs(30),
        4096,
    )
    .ok()?;
    let name = String::from_utf8_lossy(&ran.output).trim().to_owned();
    (ran.code == Some(0) && !name.is_empty()).then_some(name)
}

/// What the probe prints is `key=value` lines of its own keys, and holds no name of this computer
/// or of its user, and no path: the check of the fixtures finds nothing in it, on a runner of CI as
/// well, where it is given the names of the runner itself.
#[test]
fn the_probe_prints_no_name_and_no_path() {
    let mut names = own_names(&checkout()).expect("the names of this computer");
    for var in ["USER", "USERNAME", "LOGNAME", "COMPUTERNAME", "HOSTNAME"] {
        names.extend(std::env::var(var).ok());
    }
    names.extend(host_name());
    names.extend(host_name().and_then(|name| name.split('.').next().map(str::to_owned)));
    let paths: Vec<String> = ["HOME", "USERPROFILE", "LOCALAPPDATA", "TEMP", "TMPDIR"]
        .into_iter()
        .filter_map(|var| std::env::var(var).ok())
        .filter(|path| path.len() > 3)
        .collect();
    let mut shells = vec![shell_here()];
    if cfg!(windows) {
        shells.push(Shell::Sh);
    }
    for shell in shells {
        let output = probe_output(shell);
        for line in output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            let key = line.split_once('=').map(|(key, _)| key);
            assert!(
                key.is_some_and(|key| KEYS.contains(&key)),
                "{shell:?} printed a line that is no key of the probe: {line}"
            );
        }
        let findings = check(Path::new("probe.txt"), output.as_bytes(), None, &names);
        assert!(findings.is_empty(), "{shell:?}: {findings:?}");
        let lower = output.to_lowercase();
        for name in names.iter().filter(|name| name.len() >= 3) {
            let words: Vec<&str> = lower
                .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
                .collect();
            assert!(
                !words.contains(&name.to_lowercase().as_str()),
                "{shell:?} printed a name of this computer"
            );
        }
        for path in &paths {
            assert!(
                !lower.contains(&path.to_lowercase()),
                "{shell:?} printed a path of this computer"
            );
        }
    }
}

/// What the probe printed on this computer through PowerShell, with `line` as its line.
fn powershell_output(word: &str, line: &str) -> String {
    let (_home, _world, carrier) = world(word, &json!([device(NODE, true)]), &[]);
    let target = Target {
        name: NODE,
        shell: Shell::PowerShell,
    };
    carrier
        .run(&target, line, PROBE_LIMIT)
        .unwrap_or_else(|failure| panic!("the probe did not run: {failure:?}"))
        .output
}

/// The probe of Windows asks the `whoami` of `System32` by its full path, never one that comes
/// first on the path of programs, and where `whoami` did not run, or ran and printed no user, it
/// prints no line `windows_identity` and the node is refused: a failed check of the account never
/// reads as a plain user.
#[test]
fn a_probe_whose_whoami_did_not_run_is_refused() {
    let line = probe::line(Shell::PowerShell, None).expect("the probe's line");
    let whoami = "(Join-Path $env:SystemRoot 'System32\\whoami.exe') /user /groups";
    assert!(line.contains(whoami), "{line}");
    assert_eq!(line.matches("whoami").count(), 1, "{line}");
    if !cfg!(windows) {
        return;
    }
    for (word, instead) in [
        (
            "probe-no-whoami",
            "'System32\\no-whoami.exe') /user /groups",
        ),
        ("probe-whoami-failed", "'System32\\cmd.exe') /d /c exit 5"),
    ] {
        let output = powershell_output(
            word,
            &line.replace("'System32\\whoami.exe') /user /groups", instead),
        );
        assert!(!output.contains("windows_identity="), "{word}: {output}");
        match Facts::read(&output) {
            Err(why) => assert!(why.contains("no `windows_identity`"), "{word}: {why}"),
            Ok(facts) => panic!("{word}: read as {facts:?}"),
        }
    }
}

/// The probe of Windows runs whole where PowerShell is held to its constrained language mode, as on
/// a locked-down node: it says that mode, the account and the room on the disk.
#[test]
fn the_probe_reads_under_the_constrained_language_mode() {
    if !cfg!(windows) {
        return;
    }
    let line = probe::line(Shell::PowerShell, None).expect("the probe's line");
    let output = powershell_output(
        "probe-constrained",
        &format!("$ExecutionContext.SessionState.LanguageMode = 'ConstrainedLanguage'; {line}"),
    );
    let facts = Facts::read(&output).unwrap_or_else(|why| panic!("{why}: {output}"));
    assert_eq!(
        facts.language_mode.as_deref(),
        Some("ConstrainedLanguage"),
        "{output}"
    );
    assert_ne!(facts.runs_as, RunsAs::System, "{output}");
    assert!(facts.free_mb.is_some_and(|free| free > 0), "{output}");
    assert!(facts.has("tar"), "{output}");
}
