//! The release that the nodes fetch: its checksums, the archive of each target, and the hold of a
//! sum that a node printed.

use crate::nodes::landscape::{Arch, NodeSystem};
use crate::nodes::release::{Release, TARGETS, archive_name, target};

/// A sum of 64 small hexadecimal digits.
fn sum(digit: char) -> String {
    std::iter::repeat_n(digit, 64).collect()
}

/// The checksums of a release of every target, as `tools/release/sums.mjs` writes them.
fn every_target(version: &str) -> String {
    TARGETS
        .iter()
        .zip(['1', '2', '3', '4'])
        .map(|(target, digit)| format!("{}  {}\n", sum(digit), archive_name(version, target)))
        .collect()
}

/// The checksums read, one line for each file in the form that `sha256sum --check` reads, and a
/// line in any other form is refused with its number; so is a file named twice, a sum in capitals
/// or of another length, a file below the top of the release, and a text that names no file.
#[test]
fn the_sums_read_and_a_line_that_does_not_is_refused() {
    let text = every_target("1.2.3");
    let sums = Release::read_sums(&text).expect("the sums read");
    assert_eq!(sums.len(), 4);
    assert_eq!(
        sums.get("hive-1.2.3-x86_64-pc-windows-msvc.zip"),
        Some(&sum('3'))
    );
    assert_eq!(
        Release::read_sums(&text.replace('\n', "\r\n")).expect("the sums read"),
        sums,
        "the ends of the lines of Windows read"
    );
    let first = format!("{}  hive-1.2.3-aarch64-apple-darwin.tar.gz\n", sum('a'));
    for (bad, says) in [
        (format!("{first}{} hive-1.2.3-a.zip\n", sum('b')), "line 2"),
        (format!("{first}{}  hive-1.2.3-a.zip\n", sum('B')), "line 2"),
        (
            format!("{first}{}  hive-1.2.3-a.zip\n", &sum('b')[..63]),
            "line 2",
        ),
        (
            format!("{first}{}  dist/hive-1.2.3-a.zip\n", sum('b')),
            "line 2",
        ),
        (format!("{first}{}  \n", sum('b')), "line 2"),
        (format!("{first}{first}"), "line 2"),
        ("\n\n".to_owned(), "names no file"),
    ] {
        match Release::read_sums(&bad) {
            Err(why) => assert!(why.contains(says), "{bad:?}: {why}"),
            Ok(read) => panic!("{bad:?} read as {read:?}"),
        }
    }
}

/// Each target of a node has the archive that the release workflow packs for it, a node of WSL
/// that of Linux, and a system and architecture without a target has none. The version of a
/// release is the one that the names of its archives say alike.
#[test]
fn each_target_has_its_archive_name() {
    let release = Release::of("http://127.0.0.1:1/", &every_target("1.2.3")).expect("a release");
    assert_eq!(release.version, "1.2.3");
    for (system, arch, archive) in [
        (
            NodeSystem::Linux,
            Arch::X86_64,
            Some("hive-1.2.3-x86_64-unknown-linux-gnu.tar.gz"),
        ),
        (
            NodeSystem::Wsl,
            Arch::X86_64,
            Some("hive-1.2.3-x86_64-unknown-linux-gnu.tar.gz"),
        ),
        (
            NodeSystem::Linux,
            Arch::Aarch64,
            Some("hive-1.2.3-aarch64-unknown-linux-gnu.tar.gz"),
        ),
        (
            NodeSystem::Wsl,
            Arch::Aarch64,
            Some("hive-1.2.3-aarch64-unknown-linux-gnu.tar.gz"),
        ),
        (
            NodeSystem::Windows,
            Arch::X86_64,
            Some("hive-1.2.3-x86_64-pc-windows-msvc.zip"),
        ),
        (NodeSystem::Windows, Arch::Aarch64, None),
        (
            NodeSystem::MacOs,
            Arch::Aarch64,
            Some("hive-1.2.3-aarch64-apple-darwin.tar.gz"),
        ),
        (NodeSystem::MacOs, Arch::X86_64, None),
    ] {
        assert_eq!(
            release.archive(system, arch).as_deref(),
            archive,
            "{system:?} {arch:?}"
        );
    }
    assert_eq!(
        target(NodeSystem::Wsl, Arch::X86_64),
        target(NodeSystem::Linux, Arch::X86_64)
    );
    assert_eq!(
        release.url("SHA256SUMS"),
        "http://127.0.0.1:1/SHA256SUMS",
        "a file of the release is under its folder"
    );

    let linux_only = format!("{}  hive-1.2.3-x86_64-unknown-linux-gnu.tar.gz\n", sum('1'));
    let release = Release::of("https://127.0.0.1:1/r/", &linux_only).expect("a release");
    assert_eq!(
        release.archive(NodeSystem::Windows, Arch::X86_64),
        None,
        "an archive that the release lacks is none"
    );

    let mixed = format!(
        "{linux_only}{}  hive-1.2.4-x86_64-pc-windows-msvc.zip\n",
        sum('2')
    );
    assert!(
        Release::of("https://127.0.0.1:1/r/", &mixed).is_err(),
        "two versions"
    );
    let none = format!("{}  notes.txt\n", sum('2'));
    assert!(
        Release::of("https://127.0.0.1:1/r/", &none).is_err(),
        "no archive"
    );
    for base in ["https://127.0.0.1:1/r", "file:///r/", "127.0.0.1:1/r/"] {
        assert!(
            Release::of(base, &linux_only).is_err(),
            "{base} is no folder of the web"
        );
    }
}

/// What a node printed holds against the release's sum where it is one line `sha256=<sum>` of
/// that sum, in capitals as well; a sum that differs fails by the name of the archive, and so does
/// output without a sum or with two.
#[test]
fn the_printed_sum_holds_against_the_release() {
    let file = "hive-1.2.3-aarch64-apple-darwin.tar.gz";
    let own = format!("{}{}", sum('c')[..32].to_owned(), &sum('7')[..32]);
    let release =
        Release::of("https://127.0.0.1:1/r/", &format!("{own}  {file}\n")).expect("a release");
    assert_eq!(release.hold(file, &format!("sha256={own}\n")), Ok(()));
    assert_eq!(
        release.hold(
            file,
            &format!("a line of the shell\r\nsha256={}\r\n", own.to_uppercase())
        ),
        Ok(())
    );
    for printed in [
        format!("sha256={}\n", sum('5')),
        String::new(),
        format!("sha256={own}\nsha256={own}\n"),
        own.clone(),
    ] {
        let failed = release
            .hold(file, &printed)
            .expect_err("the sum does not hold");
        assert!(failed.contains(file), "{printed:?}: {failed}");
    }
    assert!(
        release
            .hold("other.zip", &format!("sha256={own}\n"))
            .is_err()
    );
}
