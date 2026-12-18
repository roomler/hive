//! What the probe of a node says of it: one `key=value` on each line, which the probe's line for
//! the node's shell prints with the node's own tools.
//!
//! | Key | Holds | Read from |
//! |---|---|---|
//! | `system` | `windows`, `darwin`, `linux` | `uname -s`, or the probe of PowerShell itself |
//! | `arch` | as `uname -m` or `PROCESSOR_ARCHITECTURE` say it | |
//! | `uid` | the id of the user on macOS and Linux | `id -u` |
//! | `user_uid` | the id of the landscape's `user`, where it names one and the node has it | `id -u -- <user>` |
//! | `windows_identity` | `system`, `elevated` or `user` | `whoami /user /groups` of `System32`, by its full path: the user `S-1-5-18`, the group `S-1-16-12288`, and any other user `S-1-5-` |
//! | `language_mode` | PowerShell's language mode, as `ConstrainedLanguage` | `$ExecutionContext.SessionState.LanguageMode` |
//! | `tools` | the tools of the steps that it has: `curl`, `wget`, `tar`, `sha256sum`, `shasum`, `runuser`, `launchctl`, `sudo` with `sh`, and `tar`, `curl`, `certutil`, `wsl` with PowerShell | `command -v`, `Get-Command` |
//! | `free_mb` | the room on the disk of the home of the user that the carrier runs as, in MiB | `df -Pk`, `Get-PSDrive` |
//!
//! It prints no name of the user and no path: the runner needs none, and the results that it keeps
//! at home need none. What `whoami` prints, which holds the name of the user, stays in a variable
//! of the probe. Where `whoami` did not run, or printed no user, the probe prints no line
//! `windows_identity`, and [`Facts::read`] refuses the node. It calls the `whoami` of `System32` by
//! its full path, so that another first on the path of programs, as that of Git, is never asked.
//! The probe's lines use the stock cmdlets and the operators that PowerShell's constrained language
//! mode allows, so that it says that mode where a node is held to it, and the line for `sh` holds
//! no `"`, so that a node of WSL takes it through PowerShell ([`super::shell::through_wsl`]).
//!
//! A line that is no `key=value`, and a key that the probe does not print, are read past: a shell
//! of a node may print a line of its own. A key printed twice is refused.

use super::landscape::Arch;
use super::shell::{Shell, Unquotable, quote};

/// Who the carrier runs commands as on a node.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunsAs {
    /// A user.
    User,
    /// A user of Windows, elevated.
    Elevated,
    /// The superuser of macOS or Linux.
    Root,
    /// The system account of Windows.
    System,
}

/// What the probe said.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Facts {
    /// The system, as the probe printed it.
    pub system: String,
    /// The architecture.
    pub arch: Option<Arch>,
    /// Who the carrier runs commands as.
    pub runs_as: RunsAs,
    /// The id of the landscape's user, where it names one and the node has it.
    pub user_uid: Option<u32>,
    /// PowerShell's language mode.
    pub language_mode: Option<String>,
    /// The tools found.
    pub tools: Vec<String>,
    /// The room on the disk, in MiB.
    pub free_mb: Option<u64>,
}

/// The keys that the probe prints.
pub const KEYS: &[&str] = &[
    "system",
    "arch",
    "uid",
    "user_uid",
    "windows_identity",
    "language_mode",
    "tools",
    "free_mb",
];

/// The tools that the probe looks for with `sh`.
pub const SH_TOOLS: &[&str] = &[
    "curl",
    "wget",
    "tar",
    "sha256sum",
    "shasum",
    "runuser",
    "launchctl",
    "sudo",
];

/// The tools that the probe looks for with PowerShell, each as its `.exe`.
pub const POWERSHELL_TOOLS: &[&str] = &["tar", "curl", "certutil", "wsl"];

impl Facts {
    /// Reads the output of the probe.
    pub fn read(output: &str) -> Result<Self, String> {
        let mut said: Vec<(&str, &str)> = Vec::new();
        for line in output.lines() {
            let Some((key, value)) = line.trim().split_once('=') else {
                continue;
            };
            if !KEYS.contains(&key) {
                continue;
            }
            if said.iter().any(|(seen, _)| *seen == key) {
                return Err(format!("the probe printed `{key}` twice"));
            }
            said.push((key, value.trim()));
        }
        let value = |key: &str| {
            said.iter()
                .find(|(seen, _)| *seen == key)
                .map(|(_, value)| *value)
                .filter(|value| !value.is_empty())
        };
        let number = |key: &str| -> Result<Option<u64>, String> {
            value(key)
                .map(|text| {
                    text.parse::<u64>()
                        .map_err(|_| format!("the probe's `{key}` is no number: {text}"))
                })
                .transpose()
        };
        let system = value("system")
            .ok_or("the probe printed no `system`")?
            .to_lowercase();
        let runs_as = if system == "windows" {
            match value("windows_identity") {
                Some("user") => RunsAs::User,
                Some("elevated") => RunsAs::Elevated,
                Some("system") => RunsAs::System,
                Some(other) => {
                    return Err(format!(
                        "the probe's `windows_identity` is none that the runner knows: {other}"
                    ));
                }
                None => return Err("the probe of Windows printed no `windows_identity`".to_owned()),
            }
        } else {
            match number("uid")? {
                Some(0) => RunsAs::Root,
                Some(_) => RunsAs::User,
                None => return Err("the probe printed no `uid`".to_owned()),
            }
        };
        let user_uid = number("user_uid")?
            .map(|uid| {
                u32::try_from(uid).map_err(|_| format!("the probe's `user_uid` {uid} is no id"))
            })
            .transpose()?;
        let arch = value("arch").and_then(|arch| match arch.to_lowercase().as_str() {
            "x86_64" | "amd64" | "x64" => Some(Arch::X86_64),
            "aarch64" | "arm64" => Some(Arch::Aarch64),
            _ => None,
        });
        Ok(Facts {
            system,
            arch,
            runs_as,
            user_uid,
            language_mode: value("language_mode").map(str::to_owned),
            tools: value("tools")
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|tool| !tool.is_empty())
                .map(str::to_owned)
                .collect(),
            free_mb: number("free_mb")?,
        })
    }

    /// Whether the node has a tool.
    pub fn has(&self, tool: &str) -> bool {
        self.tools.iter().any(|have| have == tool)
    }
}

/// The probe's line for `shell`, with the id of `user` where the landscape names one.
pub fn line(shell: Shell, user: Option<&str>) -> Result<String, Unquotable> {
    Ok(match shell {
        Shell::Sh => {
            let user = user
                .map(|user| {
                    quote(Shell::Sh, user).map(|user| {
                        format!("u=$(id -u -- {user} 2>/dev/null) && printf 'user_uid=%s\\n' $u; ")
                    })
                })
                .transpose()?
                .unwrap_or_default();
            format!(
                "printf 'system=%s\\n' $(uname -s | tr '[:upper:]' '[:lower:]'); \
                 printf 'arch=%s\\n' $(uname -m); \
                 printf 'uid=%s\\n' $(id -u); \
                 {user}\
                 printf 'tools='; for t in {tools}; do command -v $t >/dev/null 2>&1 && printf '%s,' $t; done; printf '\\n'; \
                 printf 'free_mb=%s\\n' $(cd && df -Pk . | awk 'NR==2 {{print int($4/1024)}}')",
                tools = SH_TOOLS.join(" ")
            )
        }
        Shell::PowerShell => {
            let tools: Vec<String> = POWERSHELL_TOOLS
                .iter()
                .map(|tool| quote(Shell::PowerShell, tool))
                .collect::<Result<_, _>>()?;
            format!(
                "'system=windows'; \
                 'arch=' + $(if ($env:PROCESSOR_ARCHITEW6432) {{ $env:PROCESSOR_ARCHITEW6432 }} else {{ $env:PROCESSOR_ARCHITECTURE }}); \
                 $g = (& (Join-Path $env:SystemRoot 'System32\\whoami.exe') /user /groups) -join ' '; \
                 if ($g -match 'S-1-5-18\\b') {{ 'windows_identity=system' }} elseif ($g -match 'S-1-16-12288\\b') {{ 'windows_identity=elevated' }} elseif ($g -match 'S-1-5-') {{ 'windows_identity=user' }}; \
                 'language_mode=' + $ExecutionContext.SessionState.LanguageMode; \
                 'tools=' + ((@({tools}) | Where-Object {{ Get-Command ($_ + '.exe') -ErrorAction SilentlyContinue }}) -join ','); \
                 'free_mb=' + ((Get-PSDrive -Name ($env:LOCALAPPDATA.Substring(0, 1))).Free -shr 20)",
                tools = tools.join(", ")
            )
        }
    })
}
