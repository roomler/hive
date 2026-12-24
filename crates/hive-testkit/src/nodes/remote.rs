//! Every command that the runner sends to a node, in the order of a node's plan, each one line for
//! the node's shell, made from quoted values alone ([`super::shell`]).
//!
//! | Step | Does on the node, with its own tools | Limit |
//! |---|---|---|
//! | probe | says the system, the architecture, who the carrier runs as, the id of the landscape's user, the tools of the other steps, the language mode of PowerShell and the room on the disk, one `key=value` on a line ([`super::probe`]) | 30 s |
//! | clean | removes every folder `stage-*` under the root of the selftest that an earlier run left | 60 s |
//! | fetch | makes `stage-<run>` under the root and downloads the release's archive for the node into it over the node's own path: `Invoke-WebRequest -UseBasicParsing` on Windows, which takes the proxy of the system, and `curl -fsSL`, or `wget -q` where curl is missing, elsewhere, through the proxy that the landscape names for the node, where it names one | 240 s |
//! | sum | prints `sha256=<sum>` of the archive: `Get-FileHash -Algorithm SHA256` on Windows, or `certutil -hashfile <file> SHA256` where the language mode is not full or the cmdlet is not there, `shasum -a 256` on macOS, `sha256sum` on Linux and WSL | 60 s |
//! | unpack | unpacks the archive into the stage: on Windows with `$env:SystemRoot\System32\tar.exe` by its full path, which reads the zip of Windows where another `tar` comes first on the path of programs, and with `tar -xzf` elsewhere | 60 s |
//! | selftest | `<stage>/hive selftest --json --within <s> --checks <c>`, where `<s>` is the limit less 20 s, and on Windows its code after it, or 127 where it did not start, as `sh` gives, with the code of an earlier program, such as one of a profile, cleared before it, so that the code of the step is the selftest's and never 0 where it did not run; a list of no checks, or with an empty name, is refused for every shell | the carrier's own less [`super::carrier::MARGIN`] |
//! | clean | removes the stage of this run, and the root of the selftest where nothing else is in it: the fetch made that root before the selftest ran, so the selftest leaves it | 60 s |
//!
//! The runner holds the printed sum against the release's own, which the home read over its own
//! path ([`super::release::Release::hold`]): an archive that something on the node's path rewrote
//! fails there, by its name. A step that fails on the node ends with a code other than 0: a line
//! for PowerShell stops at its first error, and a line for `sh` joins its commands with `&&`.
//!
//! **A node that does not reach the release** ends the fetch with a code of [`UNREACHED`]: a name
//! that does not resolve, a connection or a proxy that is refused, a time that passed, or a
//! certificate that the node does not trust. The home read the sums of the same release just before,
//! so the way of the node is what is missing, and nothing of Hive ran there. A server that answers
//! that it lacks the archive ends the fetch with another code, and so does a disk that is full.
//!
//! **Who it runs as.** The probe says who the carrier runs commands as:
//!
//! | The carrier runs as | The runner |
//! |---|---|
//! | a user, or a user of Windows elevated | sends every step as it is |
//! | the superuser of Linux | sends every step after the probe inside `runuser -u <user> -- /bin/sh -c <line>`, with `XDG_RUNTIME_DIR` of that user where the system has it, and refuses the node where the landscape names no `user` |
//! | the superuser of macOS | inside `launchctl asuser <uid> sudo -u <user> -H /bin/sh -c <line>`, the same |
//! | the system account of Windows | refuses the node: no step runs |
//!
//! So the selftest and every step of the release run as the node's user, and the superuser runs
//! the probe and the drop alone. A node of WSL is reached through its node of Windows
//! ([`super::shell::through_wsl`]) and runs as the default user of its distribution, which may
//! not be the superuser.
//!
//! The probe is never sent through the drop: it is sent before the runner knows who the carrier
//! runs as, and [`line()`] sends it as the carrier runs it whatever reach it is given. The line
//! inside the drop first goes to the user's home with `cd`. On Linux it then unsets the
//! variables `XDG_CACHE_HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME` that the
//! carrier's own service may hold, so that the paths of the steps are the user's, and sets
//! `XDG_RUNTIME_DIR` to `/run/user/<uid>` where that folder is there, and unsets it where it is
//! not. `runuser` sets `HOME`, and `sudo -H` does. A probe that says another system or another
//! architecture than the tags of the node refuses the node, and so does a drop whose tools the
//! probe did not find. A reason of a refusal names no node and no user.
//!
//! **Paths** on the node are made on the node, from its own variables: the root of the selftest is
//! `$env:LOCALAPPDATA\hive-selftest` on Windows, `$HOME/Library/Caches/hive-selftest` on macOS
//! and `${XDG_CACHE_HOME:-$HOME/.cache}/hive-selftest` on Linux and WSL, as
//! `hive::selftest::prefix` makes it. No path of a node is written on the home's side.
//!
//! A line for `sh` holds no `"`, so that a node of WSL takes it through PowerShell, and so it names
//! a path in a variable: it starts with `IFS=; set -f;`, after which a variable that holds a path
//! with a space or a `*` is one word as it is, and then sets `r` to the root of the selftest. A
//! line for PowerShell sets `$r` to it with `Join-Path`. Each uses only what the constrained
//! language mode of PowerShell allows.

use std::time::Duration;

use super::landscape::{Node, NodeSystem};
use super::probe::{Facts, RunsAs};
use super::shell::{Shell, Unquotable, quote, through_wsl, word};

/// The limit of the probe.
pub const PROBE_LIMIT: Duration = Duration::from_secs(30);

/// The limit of the fetch.
pub const FETCH_LIMIT: Duration = Duration::from_secs(240);

/// The limit of the sum, the unpack and each clean.
pub const SHORT_LIMIT: Duration = Duration::from_secs(60);

/// The time between the limit of the selftest's step and its own `--within`: its start and its
/// report.
pub const SELFTEST_SLACK: Duration = Duration::from_secs(20);

/// The codes of the fetch of a node that did not reach the release: those of `curl` for a name that
/// does not resolve (5 and 6), a connection (7), a time (28), TLS (35 and 60), a connection that
/// broke off, also as a proxy refuses it (56), and a proxy (97), and those of `wget` for the
/// network (4) and TLS (5). The line for PowerShell, whose cmdlet has no codes, ends with 6.
pub const UNREACHED: &[i32] = &[4, 5, 6, 7, 28, 35, 56, 60, 97];

/// The folder under the root of the selftest that holds what one run of the runner fetched,
/// `stage-<run>`, and which the selftest's own sweep leaves.
pub const STAGE: &str = "stage-";

/// One step of a node's plan.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// See the module doc. It asks for the id of the landscape's user of the node, where it names
    /// one.
    Probe {
        /// The landscape's user.
        user: Option<String>,
    },
    /// The stages of earlier runs.
    CleanBefore,
    /// The archive from this URL, saved in the stage under this name.
    Fetch {
        /// The URL.
        url: String,
        /// The name of the file in the stage.
        file: String,
        /// The URL of the proxy that the landscape names for the node, for a line of `sh` alone.
        proxy: Option<String>,
    },
    /// The sum of the file of the stage.
    Sum {
        /// The name of the file in the stage.
        file: String,
    },
    /// The archive of the stage unpacked into it.
    Unpack {
        /// The name of the file in the stage.
        file: String,
    },
    /// The selftest of the stage, with these checks, within this bound.
    Selftest {
        /// The checks, by their names.
        checks: Vec<String>,
        /// Its `--within`.
        within: Duration,
    },
    /// The stage of this run, and the root of the selftest where it is empty then.
    CleanAfter,
}

impl Step {
    /// Its name in the results.
    pub fn name(&self) -> &'static str {
        match self {
            Step::Probe { .. } => "probe",
            Step::CleanBefore => "clean-before",
            Step::Fetch { .. } => "fetch",
            Step::Sum { .. } => "sum",
            Step::Unpack { .. } => "unpack",
            Step::Selftest { .. } => "selftest",
            Step::CleanAfter => "clean-after",
        }
    }
}

/// How a step reaches the node: its shell, and the drop or the way through WSL around it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reach {
    /// As the carrier runs it.
    Direct(Shell),
    /// From the superuser of Linux to a user.
    RunUser {
        /// The user.
        user: String,
    },
    /// From the superuser of macOS to a user.
    AsUser {
        /// The user.
        user: String,
        /// Its id, which the probe read.
        uid: u32,
    },
    /// Through a node of Windows to a distribution of WSL.
    Wsl {
        /// The distribution.
        distribution: String,
    },
}

/// The shell of the lines of a system: PowerShell on Windows, `sh` elsewhere.
pub const fn shell_of(system: NodeSystem) -> Shell {
    match system {
        NodeSystem::Windows => Shell::PowerShell,
        NodeSystem::MacOs | NodeSystem::Linux | NodeSystem::Wsl => Shell::Sh,
    }
}

/// The name of the node that the carrier sends a node's lines to: the node itself, or for a node
/// of WSL its node of Windows.
pub fn carrier_name(node: &Node) -> &str {
    node.through
        .as_ref()
        .map_or(node.name.as_str(), |through| through.node.as_str())
}

impl Reach {
    /// The reach of the probe, before anything is known of the node: as the carrier runs it, or
    /// through the node of Windows of a node of WSL.
    pub fn first(node: &Node) -> Self {
        match &node.through {
            Some(through) => Reach::Wsl {
                distribution: through.distribution.clone(),
            },
            None => Reach::Direct(shell_of(node.tags.system)),
        }
    }

    /// The reach of a node after its probe, or why the node is refused: the table of the module
    /// doc.
    pub fn of(node: &Node, facts: &Facts) -> Result<Self, String> {
        let system = node.tags.system;
        let said = match system {
            NodeSystem::Windows => "windows",
            NodeSystem::MacOs => "darwin",
            NodeSystem::Linux | NodeSystem::Wsl => "linux",
        };
        if facts.system != said {
            return Err(format!(
                "the probe says another system than the tag `system:{}` of the node",
                system.name()
            ));
        }
        if facts.arch != Some(node.tags.arch) {
            return Err(format!(
                "the probe says another architecture than the tag `arch:{}` of the node",
                node.tags.arch.name()
            ));
        }
        match (facts.runs_as, system) {
            (RunsAs::User | RunsAs::Elevated, _) => Ok(Reach::first(node)),
            (RunsAs::System, _) => Err(
                "the carrier runs commands as the system account of Windows: set the node to run them as the signed-in user"
                    .to_owned(),
            ),
            (RunsAs::Root, NodeSystem::Wsl) => Err(
                "the default user of the distribution is the superuser: give the distribution a default user of its own"
                    .to_owned(),
            ),
            (RunsAs::Root, NodeSystem::Windows) => {
                Err("the probe of Windows says the superuser of another system".to_owned())
            }
            (RunsAs::Root, NodeSystem::Linux | NodeSystem::MacOs) => {
                let Some(user) = &node.user else {
                    return Err(
                        "the carrier runs commands as the superuser, and the landscape names no user of the node to run the steps as"
                            .to_owned(),
                    );
                };
                let uid = match facts.user_uid {
                    None => {
                        return Err(
                            "the user that the landscape names for the node is not on the node"
                                .to_owned(),
                        );
                    }
                    Some(0) => {
                        return Err(
                            "the user that the landscape names for the node is the superuser"
                                .to_owned(),
                        );
                    }
                    Some(uid) => uid,
                };
                let (reach, tools): (Reach, &[&str]) = if system == NodeSystem::Linux {
                    (Reach::RunUser { user: user.clone() }, &["runuser"])
                } else {
                    (
                        Reach::AsUser {
                            user: user.clone(),
                            uid,
                        },
                        &["launchctl", "sudo"],
                    )
                };
                match tools.iter().find(|tool| !facts.has(tool)) {
                    Some(missing) => Err(format!(
                        "the carrier runs commands as the superuser, and the node has no `{missing}` to run the steps as the user"
                    )),
                    None => Ok(reach),
                }
            }
        }
    }

    /// The shell that the carrier gives the line to.
    pub fn shell(&self) -> Shell {
        match self {
            Reach::Direct(shell) => *shell,
            Reach::RunUser { .. } | Reach::AsUser { .. } => Shell::Sh,
            Reach::Wsl { .. } => Shell::PowerShell,
        }
    }

    /// `line`, a line for the shell of the node, as the line that the carrier gives its shell.
    pub fn wrap(&self, line: &str) -> Result<String, Unquotable> {
        match self {
            Reach::Direct(_) => Ok(line.to_owned()),
            Reach::Wsl { distribution } => through_wsl(distribution, line),
            Reach::RunUser { user } => Ok(format!(
                "runuser -u {user} -- /bin/sh -c {line}",
                user = quote(Shell::Sh, user)?,
                line = quote(Shell::Sh, &format!("{RUNUSER_START}{line}"))?,
            )),
            Reach::AsUser { user, uid } => Ok(format!(
                "launchctl asuser {uid} sudo -u {user} -H /bin/sh -c {line}",
                user = quote(Shell::Sh, user)?,
                line = quote(Shell::Sh, &format!("cd; {line}"))?,
            )),
        }
    }

    /// Whether it drops from the superuser to a user.
    pub fn drops(&self) -> bool {
        matches!(self, Reach::RunUser { .. } | Reach::AsUser { .. })
    }
}

/// The start of a line inside `runuser`: the user's home, the user's paths, and the user's
/// `XDG_RUNTIME_DIR` where the system has one.
const RUNUSER_START: &str = "cd; unset XDG_CACHE_HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME; d=/run/user/$(id -u); if [ -d $d ]; then export XDG_RUNTIME_DIR=$d; else unset XDG_RUNTIME_DIR; fi; ";

/// The line of a step for a node of `system`, reached by `reach`, in the run `run`. The probe is
/// never sent through a drop.
pub fn line(
    step: &Step,
    system: NodeSystem,
    reach: &Reach,
    run: &str,
) -> Result<String, Unquotable> {
    let shell = shell_of(system);
    let stage = format!("{STAGE}{run}");
    let body = match step {
        Step::Probe { user } => super::probe::line(shell, user.as_deref())?,
        Step::CleanBefore => match shell {
            Shell::PowerShell => format!(
                "{root}; if (Test-Path -LiteralPath $r) {{ Get-ChildItem -LiteralPath $r -Directory -Filter {stages} | Remove-Item -Recurse -Force }}",
                root = root(system),
                stages = quote(shell, &format!("{STAGE}*"))?,
            ),
            Shell::Sh => format!(
                "{root}; if [ -d $r ]; then find $r -mindepth 1 -maxdepth 1 -type d -name {stages} -exec rm -rf {{}} +; fi",
                root = root(system),
                stages = quote(shell, &format!("{STAGE}*"))?,
            ),
        },
        Step::CleanAfter => match shell {
            Shell::PowerShell => format!(
                "{root}; $s = Join-Path $r {stage}; if (Test-Path -LiteralPath $s) {{ Remove-Item -LiteralPath $s -Recurse -Force }}; if ((Test-Path -LiteralPath $r) -and -not (Get-ChildItem -LiteralPath $r -Force | Select-Object -First 1)) {{ Remove-Item -LiteralPath $r -Force }}",
                root = root(system),
                stage = quote(shell, &stage)?,
            ),
            Shell::Sh => format!(
                "{root}; rm -rf -- $r/{stage} && {{ rmdir -- $r 2>/dev/null || :; }}",
                root = root(system),
                stage = quote(shell, &stage)?,
            ),
        },
        Step::Fetch { url, file, proxy } => match shell {
            Shell::PowerShell => format!(
                "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; {root}; $s = Join-Path $r {stage}; New-Item -ItemType Directory -Force -Path $s | Out-Null; try {{ Invoke-WebRequest -UseBasicParsing -Uri {url} -OutFile (Join-Path $s {file}) }} catch {{ if ($_.FullyQualifiedErrorId -like 'WebCmdletWebResponseException*' -and -not $_.Exception.Response) {{ exit 6 }}; throw }}",
                root = root(system),
                stage = quote(shell, &stage)?,
                url = quote(shell, url)?,
                file = quote(shell, file)?,
            ),
            Shell::Sh => format!(
                "{root}; {proxy}s=$r/{stage}; mkdir -p -- $s && if command -v curl >/dev/null 2>&1; then curl -fsSL -o $s/{file} -- {url}; else wget -q -O $s/{file} -- {url}; fi",
                root = root(system),
                stage = quote(shell, &stage)?,
                url = quote(shell, url)?,
                file = quote(shell, file)?,
                // The small names are those that both programs read for both kinds of URL.
                proxy = match proxy {
                    Some(proxy) => {
                        let proxy = quote(shell, proxy)?;
                        format!("export http_proxy={proxy} https_proxy={proxy}; ")
                    }
                    None => String::new(),
                },
            ),
        },
        Step::Sum { file } => match system {
            NodeSystem::Windows => format!(
                "$ErrorActionPreference = 'Stop'; {root}; $f = Join-Path (Join-Path $r {stage}) {file}; if ($ExecutionContext.SessionState.LanguageMode -eq 'FullLanguage' -and (Get-Command -Name Get-FileHash -ErrorAction SilentlyContinue)) {{ $h = (Get-FileHash -Algorithm SHA256 -LiteralPath $f).Hash }} else {{ $h = (certutil.exe -hashfile $f SHA256)[1] -replace ' ', ''; if ($LASTEXITCODE -ne 0) {{ exit $LASTEXITCODE }} }}; '{key}' + $h.ToLower()",
                root = root(system),
                stage = quote(shell, &stage)?,
                file = quote(shell, file)?,
                key = super::release::SUM_KEY,
            ),
            NodeSystem::MacOs | NodeSystem::Linux | NodeSystem::Wsl => format!(
                "{root}; h=$({tool} $r/{stage}/{file}) && printf '{key}%s\\n' ${{h%% *}}",
                root = root(system),
                tool = if system == NodeSystem::MacOs {
                    "shasum -a 256"
                } else {
                    "sha256sum"
                },
                stage = quote(shell, &stage)?,
                file = quote(shell, file)?,
                key = super::release::SUM_KEY,
            ),
        },
        Step::Unpack { file } => match shell {
            Shell::PowerShell => format!(
                "$ErrorActionPreference = 'Stop'; {root}; $s = Join-Path $r {stage}; & (Join-Path $env:SystemRoot 'System32\\tar.exe') -xf (Join-Path $s {file}) -C $s; exit $LASTEXITCODE",
                root = root(system),
                stage = quote(shell, &stage)?,
                file = quote(shell, file)?,
            ),
            Shell::Sh => format!(
                "{root}; tar -xzf $r/{stage}/{file} -C $r/{stage}",
                root = root(system),
                stage = quote(shell, &stage)?,
                file = quote(shell, file)?,
            ),
        },
        Step::Selftest { checks, within } => {
            if checks.is_empty() || checks.iter().any(String::is_empty) {
                return Err(Unquotable::Empty);
            }
            let words = [
                "selftest".to_owned(),
                "--json".to_owned(),
                "--within".to_owned(),
                within.as_secs().to_string(),
                "--checks".to_owned(),
                checks.join(","),
            ]
            .iter()
            .map(|value| word(shell, value))
            .collect::<Result<Vec<String>, Unquotable>>()?
            .join(" ");
            match shell {
                Shell::PowerShell => format!(
                    "{root}; $global:LASTEXITCODE = $null; & (Join-Path (Join-Path $r {stage}) 'hive.exe') {words}; $c = $LASTEXITCODE; if ($null -eq $c) {{ exit 127 }}; exit $c",
                    root = root(system),
                    stage = quote(shell, &stage)?,
                ),
                Shell::Sh => format!(
                    "{root}; $r/{stage}/hive {words}",
                    root = root(system),
                    stage = quote(shell, &stage)?,
                ),
            }
        }
    };
    match step {
        Step::Probe { .. } if reach.drops() => Ok(body),
        _ => reach.wrap(&body),
    }
}

/// The start of a line that sets `r` to the root of the selftest of the node, from its own
/// variables, as `hive::selftest::prefix` makes it.
fn root(system: NodeSystem) -> &'static str {
    match system {
        NodeSystem::Windows => "$r = Join-Path $env:LOCALAPPDATA 'hive-selftest'",
        NodeSystem::MacOs => "IFS=; set -f; r=$HOME/Library/Caches/hive-selftest",
        NodeSystem::Linux | NodeSystem::Wsl => {
            "IFS=; set -f; r=${XDG_CACHE_HOME:-$HOME/.cache}/hive-selftest"
        }
    }
}
