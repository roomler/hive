//! The release that the nodes fetch: where it lies, the name of its archive for each target, and
//! the checksums, which the home reads over its own path.
//!
//! A release is a folder of the web, given by its URL: the release workflow of block B22 publishes
//! one for each tag. It holds one archive for each target and the file `SHA256SUMS`, one line
//! `<sha-256 in small hex>  <file>` for each archive, as `tools/release/sums.mjs` writes it:
//!
//! | Target | Archive |
//! |---|---|
//! | Linux and WSL, x86_64 | `hive-<version>-x86_64-unknown-linux-gnu.tar.gz` |
//! | Linux and WSL, aarch64 | `hive-<version>-aarch64-unknown-linux-gnu.tar.gz` |
//! | Windows, x86_64 | `hive-<version>-x86_64-pc-windows-msvc.zip` |
//! | macOS, aarch64 | `hive-<version>-aarch64-apple-darwin.tar.gz` |
//!
//! An archive holds the binary at its top, `hive` or `hive.exe`, beside its `README.txt`. A node
//! of another system or architecture has no archive, and the runner sends it nothing past its
//! probe. A test makes such a release in a folder of its own, from the binary that it built, and
//! serves it on the loopback address ([`Staged`]).
//!
//! The home reads `SHA256SUMS` with `curl -fsSL`, which Windows has had since Windows 10, and holds
//! the sum that each node prints of the archive it fetched against it. The node's download and the
//! home's read take two paths: an archive that a proxy on the node's path rewrote has another sum,
//! and the step of the sum fails by the name of the archive ([`Release::hold`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::carrier::bounded;
use super::landscape::{Arch, NodeSystem};

/// The name of the file of the checksums.
pub const SUMS: &str = "SHA256SUMS";

/// The home's wait for `curl` to read the checksums.
pub const SUMS_WAIT: Duration = Duration::from_secs(60);

/// The most of the checksums that the home reads: far more than a line for each target.
const SUMS_MOST: usize = 64 * 1024;

/// The key of the line that the step of the sum prints on the node.
pub const SUM_KEY: &str = "sha256=";

/// The target of a node's system and architecture, where the release has one.
pub const fn target(system: NodeSystem, arch: Arch) -> Option<&'static str> {
    match (system, arch) {
        (NodeSystem::Linux | NodeSystem::Wsl, Arch::X86_64) => Some("x86_64-unknown-linux-gnu"),
        (NodeSystem::Linux | NodeSystem::Wsl, Arch::Aarch64) => Some("aarch64-unknown-linux-gnu"),
        (NodeSystem::Windows, Arch::X86_64) => Some("x86_64-pc-windows-msvc"),
        (NodeSystem::MacOs, Arch::Aarch64) => Some("aarch64-apple-darwin"),
        (NodeSystem::Windows | NodeSystem::MacOs, _) => None,
    }
}

/// Every target of a release.
pub const TARGETS: [&str; 4] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
];

/// The ending of the archive of a target: `.zip` for Windows, `.tar.gz` for the others.
fn ending(target: &str) -> &'static str {
    if target.contains("-windows-") {
        ".zip"
    } else {
        ".tar.gz"
    }
}

/// The name of the archive of a target in the release of `version`.
pub fn archive_name(version: &str, target: &str) -> String {
    format!("hive-{version}-{target}{}", ending(target))
}

/// The system and the architecture of this computer, where the release has a target for them.
pub fn here() -> Option<(NodeSystem, Arch)> {
    let system = match std::env::consts::OS {
        "windows" => NodeSystem::Windows,
        "macos" => NodeSystem::MacOs,
        "linux" => NodeSystem::Linux,
        _ => return None,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => Arch::X86_64,
        "aarch64" => Arch::Aarch64,
        _ => return None,
    };
    target(system, arch).map(|_| (system, arch))
}

/// A release, as the home read it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    /// The folder of the web, ending with `/`.
    pub base: String,
    /// Its version.
    pub version: String,
    /// The sum of each file, in small hexadecimal.
    pub sums: BTreeMap<String, String>,
}

impl Release {
    /// Reads the text of `SHA256SUMS`: one line `<64 small hex digits>  <file>` for each file, a
    /// file once, and at least one. A line in another form is refused, with its number.
    pub fn read_sums(text: &str) -> Result<BTreeMap<String, String>, String> {
        let mut sums = BTreeMap::new();
        for (at, line) in text.lines().enumerate() {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            let number = at + 1;
            let Some((sum, file)) = line.split_once("  ") else {
                return Err(format!("line {number} of {SUMS} is no `<sum>  <file>`"));
            };
            if sum.len() != 64
                || !sum
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            {
                return Err(format!(
                    "line {number} of {SUMS} has no sum of 64 small hexadecimal digits"
                ));
            }
            if file.is_empty()
                || file.starts_with(char::is_whitespace)
                || file.contains(['/', '\\'])
                || file.chars().any(char::is_control)
            {
                return Err(format!(
                    "line {number} of {SUMS} names no file at the top of the release"
                ));
            }
            if sums.insert(file.to_owned(), sum.to_owned()).is_some() {
                return Err(format!(
                    "line {number} of {SUMS} names a file that an earlier line named"
                ));
            }
        }
        if sums.is_empty() {
            return Err(format!("{SUMS} names no file"));
        }
        Ok(sums)
    }

    /// The release at `base` with the checksums `text`, and its version, which the names of its
    /// archives say alike.
    pub fn of(base: &str, text: &str) -> Result<Self, String> {
        if !base.ends_with('/') || !(base.starts_with("https://") || base.starts_with("http://")) {
            return Err(
                "the release is a folder of the web: http or https, ending with /".to_owned(),
            );
        }
        let sums = Self::read_sums(text)?;
        let mut version: Option<String> = None;
        for file in sums.keys() {
            let Some(found) = version_of(file) else {
                continue;
            };
            match &version {
                None => version = Some(found.to_owned()),
                Some(seen) if seen == found => {}
                Some(_) => {
                    return Err(format!(
                        "the archives of {SUMS} are of more than one version"
                    ));
                }
            }
        }
        let version = version.ok_or_else(|| format!("{SUMS} names no archive of a release"))?;
        Ok(Release {
            base: base.to_owned(),
            version,
            sums,
        })
    }

    /// Fetches `SHA256SUMS` of the release at `base` with `curl` on the home, and reads it.
    pub fn fetch(base: &str) -> Result<Self, String> {
        let url = format!("{base}{SUMS}");
        let mut curl = Command::new("curl");
        curl.args(["-fsSL", "--max-time"])
            .arg(SUMS_WAIT.as_secs().to_string())
            .arg("--")
            .arg(&url);
        let got = bounded::run(
            "curl",
            curl,
            None,
            SUMS_WAIT + Duration::from_secs(10),
            SUMS_MOST,
        )
        .map_err(|error| format!("curl did not run on the home: {error}"))?;
        if got.code != Some(0) {
            return Err(format!(
                "curl did not read {SUMS} of the release: {}",
                String::from_utf8_lossy(&got.errors).trim()
            ));
        }
        if got.cut {
            return Err(format!(
                "{SUMS} of the release is longer than {SUMS_MOST} bytes"
            ));
        }
        Self::of(base, &String::from_utf8_lossy(&got.output))
    }

    /// The archive of a node's system and architecture, where the release holds it.
    pub fn archive(&self, system: NodeSystem, arch: Arch) -> Option<String> {
        let name = archive_name(&self.version, target(system, arch)?);
        self.sums.contains_key(&name).then_some(name)
    }

    /// The URL of a file of the release.
    pub fn url(&self, file: &str) -> String {
        format!("{}{file}", self.base)
    }

    /// Holds what the step of the sum printed on the node against the release's sum of `file`:
    /// a line `sha256=<sum>`. A sum that differs fails by the name of the archive.
    pub fn hold(&self, file: &str, printed: &str) -> Result<(), String> {
        let Some(own) = self.sums.get(file) else {
            return Err(format!("the release has no sum of {file}"));
        };
        let said: Vec<String> = printed
            .lines()
            .filter_map(|line| line.trim().strip_prefix(SUM_KEY))
            .map(str::to_ascii_lowercase)
            .collect();
        match said.as_slice() {
            [] => Err(format!("the node printed no sum of {file}")),
            [sum] if sum == own => Ok(()),
            [_] => Err(format!(
                "the sum of {file} on the node is not the release's: something on the node's path rewrote it"
            )),
            _ => Err(format!("the node printed more than one sum of {file}")),
        }
    }
}

/// The version in the name of an archive of a release, where it is one.
fn version_of(file: &str) -> Option<&str> {
    TARGETS.iter().find_map(|target| {
        file.strip_prefix("hive-")?
            .strip_suffix(ending(target))?
            .strip_suffix(target)?
            .strip_suffix('-')
            .filter(|version| !version.is_empty())
    })
}

/// A release made by a test in a folder of its own, from a program that stands for the binary.
#[derive(Debug)]
pub struct Staged {
    /// The folder that the test serves.
    pub folder: PathBuf,
    /// The release, at the URL of the server.
    pub release: Release,
}

impl Staged {
    /// Makes the archive of this computer's target in `folder`, with `program` at its top as
    /// `hive` or `hive.exe`, packed by the `tar` of the system, and its `SHA256SUMS`, for the
    /// server at `base`.
    pub fn make(folder: &Path, program: &Path, version: &str, base: &str) -> Result<Self, String> {
        let (system, arch) = here().ok_or("this computer has no target of a release")?;
        let target = target(system, arch).ok_or("this computer has no target of a release")?;
        let name = archive_name(version, target);
        let pack = folder.join("pack");
        fs::create_dir_all(&pack).map_err(|error| format!("the folder of the pack: {error}"))?;
        let binary = if system == NodeSystem::Windows {
            "hive.exe"
        } else {
            "hive"
        };
        fs::copy(program, pack.join(binary))
            .map_err(|error| format!("the program of the pack: {error}"))?;
        let archive = folder.join(&name);
        let mut tar = if system == NodeSystem::Windows {
            let root = std::env::var_os("SystemRoot").ok_or("Windows names no SystemRoot")?;
            let mut tar = Command::new(Path::new(&root).join("System32").join("tar.exe"));
            tar.arg("-a").arg("-cf");
            tar
        } else {
            let mut tar = Command::new("tar");
            tar.arg("-czf");
            tar
        };
        tar.arg(&archive).arg("-C").arg(&pack).arg(binary);
        let packed = bounded::run("tar", tar, None, Duration::from_secs(120), 64 * 1024)
            .map_err(|error| format!("tar did not run: {error}"))?;
        if packed.code != Some(0) {
            return Err(format!(
                "tar did not pack the archive: {}",
                String::from_utf8_lossy(&packed.errors).trim()
            ));
        }
        fs::remove_dir_all(&pack).map_err(|error| format!("the folder of the pack: {error}"))?;
        let bytes = fs::read(&archive).map_err(|error| format!("the archive: {error}"))?;
        let sum: String = Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let text = format!("{sum}  {name}\n");
        fs::write(folder.join(SUMS), &text).map_err(|error| format!("{SUMS}: {error}"))?;
        Ok(Staged {
            folder: folder.to_path_buf(),
            release: Release::of(base, &text)?,
        })
    }
}
