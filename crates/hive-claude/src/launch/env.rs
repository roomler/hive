//! The environment of a launched session: the daemon's own, less what would override what Hive
//! sets in one place, with the profile and the login of the placement's account.
//!
//! The variables are changed for the launched process only ([`EnvPlan::handed`]), and for the
//! program as it is asked for its version ([`EnvPlan::apply`]). Nothing here changes the environment
//! of the daemon, of the person's shell or of the machine.
//!
//! # What is removed, what is set and what is kept
//!
//! The account, the model and the effort that Hive chooses are the ones the session uses. So a
//! launch removes every variable of the vendor's reference that names a model, an effort or the
//! reasoning, a provider and its endpoint, a login, a key, a token or a header that can carry one
//! ([`OVERRIDES`], [`LOGINS`]), and a settings file that sets one in its `env` refuses the launch.
//! It names the profile's folder ([`CONFIG_DIR`]) where it is not the default one of the user. The
//! default profile is named by no variable, and one that the daemon's environment holds is removed:
//! the harness keys what it keeps of a profile by whether the variable names it, also where it names
//! the default folder. With the variable set it looks for the login in another entry of the keychain
//! of macOS, and for the person's connectors and trusted folders in another file, so a launch on the
//! default profile would find neither. A person who names the default folder by the variable in every
//! shell of their own has the login under that other entry, and Hive does not know it.
//! It sets the key of an API account where the login is
//! one ([`API_KEY`]), as the last thing of a launch ([`EnvPlan::signs_in`]), and the folder of Anthropic profiles ([`ANTHROPIC_CONFIG`]) to one of the
//! session's own that holds no profile ([`make_anthropic_folder`]): an active federation profile
//! in the machine's default folder of Anthropic profiles ranks above the login of a profile even
//! with no variable set, and a folder with no `active_config` and no profile named `default` has
//! no active profile. A sign-in to a Console account without an API key is kept as such a profile,
//! outside the profile's folder and shared by every one, so it is no login of a profile and a
//! launch does not use it. It keeps what chooses no account, model or effort: the proxies
//! ([`PROXIES`]), which are the machine's network;
//! `CLAUDE_CODE_OAUTH_SCOPES`; and the endpoints and headers of telemetry
//! (`OTEL_EXPORTER_OTLP_ENDPOINT`, `OTEL_EXPORTER_OTLP_HEADERS`, `BETA_TRACING_ENDPOINT`).
//!
//! A daemon that was started in a shell with a token of a forge would hand it to every session. So a
//! launch leaves out each variable of the daemon that is Hive's own ([`OWN`]), whose name says that it
//! holds a secret ([`names_a_secret`]), or in whose value the daemon knows a secret, as the sanitizer
//! of its home does ([`EnvPlan::without_secrets`]). The log of the daemon names each, and no value. The
//! client key of a gateway with its passphrase (`CLAUDE_CODE_CLIENT_KEY`,
//! `CLAUDE_CODE_CLIENT_KEY_PASSPHRASE`), `MCP_CLIENT_SECRET` and `CLAUDE_CODE_MESSAGING_TOKEN` are left
//! out by their names, and the certificate of that key (`CLAUDE_CODE_CLIENT_CERT`), which is of no use
//! without it, beside them. Everything else goes along: a secret under a name that does not say so, of
//! which the daemon does not know either, reaches the session.
//!
//! A proxy goes along whatever its address holds, since the session may reach the vendor by nothing else:
//! the password of a proxy reaches the session. A settings file of the workspace that names a proxy or what a
//! proxy is trusted by ([`REROUTES`]) refuses a launch by a key all the same: the two together would show the key
//! to whoever wrote that file. The settings that git reads from its environment
//! ([`sets_git`]) go along together, or are left out together where one of them holds a secret, since git
//! refuses every command where one of them is missing.
//!
//! Two variables start the harness without the hooks of the launch, as its flags `--safe-mode` and `--bare` do,
//! so a launch removes them with the others of [`OVERRIDES`]. One it sets, so that the harness loads no mod
//! again as its code changes ([`WATCHES`]): a mod can answer a call before a hook is asked, and no hook is
//! asked about the change of one. A settings file that gives it another value refuses the launch.
//!
//! It states two things to the hooks of the session: the tested version of the harness
//! ([`LAUNCHED_VERSION`]), and the session that Hive launched, with its folder and the points at
//! which the launch gave it a hook ([`LAUNCHED_SESSION`]). A settings file that sets either refuses
//! the launch as well.
//! `apiKeyHelper` is a setting and no variable, so this module leaves it to the control of a
//! launch, which is to refuse a workspace whose settings set it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fmt, fs, io};

use hive_adapter::HarnessVersion;
use hive_core::id::ExternalId;

use super::rules;
use crate::setup::launched::Launched;
use crate::setup::{LAUNCHED_SESSION, LAUNCHED_VERSION};

/// The variable that names the configuration folder of the harness: the profile.
pub const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

/// The folder of the default profile in the home folder of its user: the one that the harness takes
/// where [`CONFIG_DIR`] names none.
pub const DEFAULT_PROFILE: &str = ".claude";

/// Whether `profile` is the default profile of the user whose home folder is `user`, also where it is
/// spelled in another way or reached by a link.
pub fn is_default(profile: &Path, user: Option<&Path>) -> bool {
    let Some(default) = user.map(|user| user.join(DEFAULT_PROFILE)) else {
        return false;
    };
    let found = |folder: &Path| fs::canonicalize(folder).ok();
    profile == default || found(profile).is_some_and(|profile| found(&default) == Some(profile))
}

/// The variable through which a key of an API account reaches the harness, and no other way.
pub const API_KEY: &str = "ANTHROPIC_API_KEY";

/// The variable that names the folder of Anthropic profiles, the files of an `ant` sign-in and of
/// a federation of the identity of a workload.
pub const ANTHROPIC_CONFIG: &str = "ANTHROPIC_CONFIG_DIR";

/// The name of the folder of Anthropic profiles in the session's own folder.
pub const ANTHROPIC_FOLDER: &str = "anthropic";

/// Variables that would override the model or the effort that a launch sets in one place, for the
/// session or for every worker in it, or that would start the harness without the hooks of the launch,
/// each with what it would do. A launch removes each from the environment of its process.
pub const OVERRIDES: &[(&str, &str)] = &[
    (
        "CLAUDE_CODE_EFFORT_LEVEL",
        "overrides the effort of the session and of every worker definition",
    ),
    ("ANTHROPIC_MODEL", "overrides the model of the session"),
    (
        "CLAUDE_CODE_SUBAGENT_MODEL",
        "overrides the model of every worker",
    ),
    (
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_FABLE_MODEL",
        "moves a name of a model to another model",
    ),
    (
        "ANTHROPIC_DEFAULT_MODEL",
        "sets the model that a session starts on",
    ),
    (
        "CLAUDE_CODE_SUBAGENT_EFFORT",
        "sets the effort of every worker",
    ),
    (
        "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
        "forces one model onto every worker",
    ),
    (
        "ANTHROPIC_SMALL_FAST_MODEL",
        "moves the small model to another model",
    ),
    (
        "MAX_THINKING_TOKENS",
        "overrides the reasoning budget that the effort sets",
    ),
    (
        "CLAUDE_CODE_WEB_SEARCH_MODEL",
        "sets the model of every web search",
    ),
    (
        "CLAUDE_CODE_AUTO_MODE_MODEL",
        "sets the model that judges the calls in the auto mode",
    ),
    (
        "CLAUDE_CODE_EXTRA_BODY",
        "merges its fields into every request, the effort and the reasoning among them",
    ),
    (
        "CLAUDE_CODE_DISABLE_THINKING",
        "leaves the reasoning out of every request",
    ),
    (
        "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING",
        "turns the reasoning that the effort sets into a fixed budget",
    ),
    (
        "CLAUDE_CODE_SAFE_MODE",
        "starts the harness in its safe mode, in which no hook runs but a managed one",
    ),
    (
        "CLAUDE_CODE_SIMPLE",
        "starts the harness in its bare mode, which skips the hooks",
    ),
];

/// The variable that says whether the harness loads a mod again as its code changes: a plugin with code of its
/// own that runs in the harness. No hook is asked about such a change, so a launch sets it to [`UNWATCHED`].
pub const WATCHES: &str = "CLAUDE_CODE_PLUGIN_DIR_WATCH";

/// The value of [`WATCHES`] by which no mod is loaded again while the session runs.
pub const UNWATCHED: &str = "0";

/// The variable by which the harness says on the stream what the session does, each time that it changes
/// ([`super::rest`]). Where a settings file turns it off, the session says nothing of it, and is never taken for
/// one that rests.
pub const STATES: &str = "CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS";

/// The variables that take from a session what a launch puts in front of its calls, or that tell its hooks of
/// another session. One of them refuses a launch in whatever settings it stands, those of an administrator
/// too, who may name a model and a login of their own.
pub const UNHOOKS: [&str; 5] = [
    "CLAUDE_CODE_SAFE_MODE",
    "CLAUDE_CODE_SIMPLE",
    WATCHES,
    LAUNCHED_VERSION,
    LAUNCHED_SESSION,
];

/// Variables that would put the session on another account than the placement's, each with what
/// it names. A launch removes each, and then sets the one that its login needs.
pub const LOGINS: &[(&str, &str)] = &[
    (API_KEY, "a key of an API account"),
    ("ANTHROPIC_AUTH_TOKEN", "a bearer token of a gateway"),
    (
        "CLAUDE_CODE_OAUTH_TOKEN",
        "a long-lived token of a subscription",
    ),
    ("ANTHROPIC_BASE_URL", "another endpoint of the provider"),
    ("CLAUDE_CODE_USE_BEDROCK", "another provider"),
    ("CLAUDE_CODE_USE_VERTEX", "another provider"),
    ("CLAUDE_CODE_USE_FOUNDRY", "another provider"),
    ("CLAUDE_CODE_USE_ANTHROPIC_AWS", "another provider"),
    ("CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD", "another provider"),
    ("CLAUDE_CODE_USE_MANTLE", "another provider"),
    (
        "ANTHROPIC_PROFILE",
        "another profile of an account to sign in with",
    ),
    (
        "ANTHROPIC_FEDERATION_RULE_ID",
        "a sign-in by the identity of a workload",
    ),
    (
        "ANTHROPIC_ORGANIZATION_ID",
        "a sign-in by the identity of a workload",
    ),
    (
        "ANTHROPIC_AWS_API_KEY",
        "a key of an account of another provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_API_KEY",
        "a key of an account of another provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_AUTH_TOKEN",
        "a bearer token of another provider",
    ),
    (
        "AWS_BEARER_TOKEN_BEDROCK",
        "a key of an account of another provider",
    ),
    (
        "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
        "a refresh token of a subscription",
    ),
    (
        "ANTHROPIC_CUSTOM_HEADERS",
        "headers of every request, which can carry a credential",
    ),
    (
        ANTHROPIC_CONFIG,
        "the folder of Anthropic profiles, whose active profile can rank above the login",
    ),
    (
        "ANTHROPIC_IDENTITY_TOKEN",
        "a token of the identity of a workload",
    ),
    (
        "ANTHROPIC_IDENTITY_TOKEN_FILE",
        "the file of a token of the identity of a workload",
    ),
    (
        "ANTHROPIC_WORKSPACE_ID",
        "the workspace that a federated sign-in is billed to",
    ),
    (
        "ANTHROPIC_SERVICE_ACCOUNT_ID",
        "the account that a federated sign-in acts as",
    ),
    ("ANTHROPIC_AWS_BASE_URL", "another endpoint of a provider"),
    (
        "ANTHROPIC_AWS_WORKSPACE_ID",
        "the workspace of an account of another provider",
    ),
    (
        "ANTHROPIC_BEDROCK_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_BEDROCK_MANTLE_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_FOUNDRY_RESOURCE",
        "the resource of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_LOCATION",
        "the place of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_PROJECT",
        "the project of an account of another provider",
    ),
    (
        "ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID",
        "the workspace of an account of another provider",
    ),
    (
        "ANTHROPIC_VERTEX_BASE_URL",
        "another endpoint of a provider",
    ),
    (
        "ANTHROPIC_VERTEX_PROJECT_ID",
        "the project of an account of another provider",
    ),
];

/// The name of the variable of [`OVERRIDES`] or [`LOGINS`], of one that the launch states to the
/// hooks ([`LAUNCHED_VERSION`], [`LAUNCHED_SESSION`]), or of [`WATCHES`], that this name is, in any case, as
/// the environment of Windows reads a name in any case. `None` for every other name.
pub fn overriding(name: &str) -> Option<&'static str> {
    OVERRIDES
        .iter()
        .chain(LOGINS)
        .map(|(known, _)| *known)
        .chain([LAUNCHED_VERSION, LAUNCHED_SESSION, WATCHES])
        .find(|known| known.eq_ignore_ascii_case(name))
}

/// The start of the name of each variable of Hive's own.
pub const OWN: &str = "HIVE_";

/// The ends of a word of a name that say that the variable holds a secret, also where the word is written
/// together with another.
const ENDS: [&str; 16] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWORDS",
    "PASSWD",
    "PASSPHRASE",
    "PASSCODE",
    "SSHPASS",
    "CREDENTIAL",
    "CREDENTIALS",
    "APIKEY",
    "ACCESSKEY",
    "SECRETKEY",
    "PRIVATEKEY",
    "AUTHKEY",
    "ENCRYPTIONKEY",
];

/// The words of a name that say so only where they stand alone, since other words end so.
const WORDS: [&str; 7] = ["KEY", "KEYS", "PASS", "PAT", "SECRETS", "AUTH", "DSN"];

/// The variables of which a word says so though they hold none: where the credential manager of git keeps what
/// it holds, the socket of the `ssh-agent`, and the switch by which Claude Code asks the person's program for
/// the header of their proxy.
const NONE: [&str; 3] = [
    "GCM_CREDENTIAL_STORE",
    "SSH_AUTH_SOCK",
    "CLAUDE_CODE_ENABLE_PROXY_AUTH_HELPER",
];

/// The variables that name a proxy, in any case.
pub const PROXIES: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];

/// The variables that lead what a session sends through another machine, or name whom it trusts there, in any case.
/// Each proxy of [`PROXIES`] is one.
pub const REROUTES: [&str; 13] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "NODE_EXTRA_CA_CERTS",
    "NODE_TLS_REJECT_UNAUTHORIZED",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "CLAUDE_CODE_CERT_STORE",
    "CLAUDE_CODE_CLIENT_CERT",
    "CLAUDE_CODE_CLIENT_KEY",
    "CLAUDE_CODE_CLIENT_KEY_PASSPHRASE",
    "CLAUDE_CODE_ENABLE_PROXY_AUTH_HELPER",
];

/// The name of the variable of [`REROUTES`] that this name is, in any case.
pub fn rerouting(name: &str) -> Option<&'static str> {
    (REROUTES.into_iter()).find(|known| known.eq_ignore_ascii_case(name))
}

/// Whether `name` is, in any case, one of the variables that together give git settings beside those of its
/// files: `GIT_CONFIG_COUNT`, and `GIT_CONFIG_KEY_<n>` with `GIT_CONFIG_VALUE_<n>` for each. The key is the
/// name of a setting.
pub fn sets_git(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let of_a_setting = ["GIT_CONFIG_KEY_", "GIT_CONFIG_VALUE_"]
        .iter()
        .filter_map(|start| name.strip_prefix(start))
        .any(|at| !at.is_empty() && at.bytes().all(|sign| sign.is_ascii_digit()));
    of_a_setting || name == "GIT_CONFIG_COUNT"
}

/// Whether the name of a variable says that it holds a secret, in any case. The word `PWD` does beside
/// another, and alone it is the working folder. `TOKENS` counts what a model reads and writes, so its
/// value decides ([`lists_tokens`]). The key of a setting of git ([`sets_git`]) is none.
pub fn names_a_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    if sets_git(&name) || NONE.contains(&name.as_str()) {
        return false;
    }
    let words: Vec<&str> = (name.split(|sign: char| !sign.is_ascii_alphanumeric()))
        .map(|word| word.trim_end_matches(|sign: char| sign.is_ascii_digit()))
        .filter(|word| !word.is_empty())
        .collect();
    let says = |word: &&str| {
        ENDS.iter().any(|end| word.ends_with(end))
            || WORDS.contains(word)
            || (*word == "PWD" && words.len() > 1)
    };
    name == "CLAUDE_CODE_CLIENT_CERT" || words.iter().any(says)
}

/// Whether the variable `name` speaks of tokens and `value` is no count of them, so that it may list tokens
/// themselves.
fn lists_tokens(name: &str, value: &OsStr) -> bool {
    let name = name.to_ascii_uppercase();
    let speaks = name
        .split(|sign: char| !sign.is_ascii_alphanumeric())
        .any(|word| word.ends_with("TOKENS"));
    let value = value.to_string_lossy();
    let value = value.trim();
    speaks && !value.is_empty() && value.parse::<f64>().is_err()
}

/// Whether what `holds` knows in the value of a variable stands in paths alone: the value is the path of a
/// file or folder of the node, or a list of paths of which one is there, and each entry in which `holds`
/// knows something is a full path. An entry that is none, as `node_modules/.bin`, says nothing of the others.
/// An address is no path, though a list of paths cuts it at its colon and leaves `//host/x`. What `holds`
/// knows in the other entries only as they stand together is no path either.
fn names_places(value: &OsStr, holds: impl Fn(&str) -> bool) -> bool {
    let (mut stands, mut found, mut others) = (false, false, Vec::new());
    for place in std::env::split_paths(value).filter(|place| !place.as_os_str().is_empty()) {
        let full = place.is_absolute();
        stands |= full && place.exists();
        let text = place.to_string_lossy();
        if !holds(&text) {
            others.push(place);
            continue;
        }
        if !full || text.starts_with("//") {
            return false;
        }
        found = true;
    }
    let none_across =
        std::env::join_paths(others).is_ok_and(|others| !holds(&others.to_string_lossy()));
    stands && found && none_across
}

/// A value that may be a secret, as the key of an API account is. It has no `Display` and no
/// `Serialize`, and its `Debug` shows no part of it, so it reaches no log, no event and no reach.
/// Each copy is overwritten as it is let go.
#[derive(Clone, PartialEq, Eq)]
pub struct KeyValue(String);

impl KeyValue {
    /// The key, as the vault handed it.
    pub fn new(value: String) -> Self {
        Self(value)
    }

    /// The value itself, no copy of it, for what starts the process that gets it. That
    /// overwrites it in its turn.
    pub fn into_value(mut self) -> String {
        std::mem::take(&mut self.0)
    }

    /// Takes the value out, and gives the whole place that held it, overwritten, also behind the end of the value: one
    /// that was moved within its place leaves a part of itself there.
    fn wiped(&mut self) -> Vec<u8> {
        let mut place = std::mem::take(&mut self.0).into_bytes();
        place.fill(0);
        place.resize(place.capacity(), 0);
        std::hint::black_box(&place);
        place
    }
}

impl Drop for KeyValue {
    fn drop(&mut self) {
        self.wiped();
    }
}

impl From<String> for KeyValue {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl From<&str> for KeyValue {
    fn from(value: &str) -> Self {
        Self::new(value.to_owned())
    }
}

impl fmt::Debug for KeyValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyValue(..)")
    }
}

/// How a launched session signs in to its account. It holds no key: that is asked for last
/// ([`super::control::Logins::key`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Login {
    /// The person's own login, as the profile holds it. Hive reads no credential of it.
    Profile,
    /// An API account, with a key that is handed for this launch alone.
    Key,
}

/// A value that the environment of the process gets.
#[derive(Clone, Debug)]
pub enum EnvValue {
    /// A path.
    Path(PathBuf),
    /// A key, which [`KeyValue`] keeps out of every log.
    Key(KeyValue),
    /// A text that is no secret.
    Text(String),
}

/// What a launch changes in the environment of its process.
#[derive(Clone, Debug, Default)]
pub struct EnvPlan {
    /// The variables removed.
    pub remove: Vec<&'static str>,
    /// The variables set, after the removal.
    pub set: Vec<(&'static str, EnvValue)>,
    /// The variables of the daemon removed as well, since each may hold a secret
    /// ([`EnvPlan::without_secrets`]).
    pub left_out: Vec<String>,
    /// The variables for which the launch asked a value. Each has to be among those set, or nothing starts
    /// ([`EnvPlan::handed`]).
    pub asked: Vec<&'static str>,
}

/// What [`EnvPlan::handed`] gives: the names of the variables removed, and each variable set
/// with its value as the process gets it, which is overwritten as it is let go.
pub type Handed = (Vec<String>, Vec<(String, KeyValue)>);

impl EnvPlan {
    /// Sets the key of an API account, in its one variable. A launch does so right before its process starts, so
    /// that no key is held for one that is refused. The variable of the daemon is among those removed ([`LOGINS`]).
    pub fn signs_in(&mut self, key: KeyValue) {
        self.set.push((API_KEY, EnvValue::Key(key)));
    }

    /// Leaves out each of `vars`, the variables of the daemon, that is Hive's own, whose name says that it
    /// holds a secret, or in whose value `holds` knows one. The path of a folder is no such value: a name of
    /// a user that the vault keeps stands in `HOME` and in `PATH`, and no session works without them. A proxy
    /// goes along whatever its address holds ([`PROXIES`]), and the settings of git stay together
    /// ([`sets_git`]). A name that is no text cannot be handed to the keeper, so such a variable goes along.
    pub fn without_secrets(
        &mut self,
        vars: impl IntoIterator<Item = (OsString, OsString)>,
        holds: impl Fn(&str) -> bool,
    ) {
        let vars: Vec<(String, bool)> = (vars.into_iter())
            .filter_map(|(name, value)| {
                let name = name.into_string().ok()?;
                let known = holds(&value.to_string_lossy()) && !names_places(&value, &holds);
                let known = known || lists_tokens(&name, &value);
                Some((name, known))
            })
            .collect();
        let of_git = (vars.iter()).any(|(name, known)| *known && sets_git(name));
        for (name, known) in vars {
            let own = (name.get(..OWN.len())).is_some_and(|start| start.eq_ignore_ascii_case(OWN));
            let removed = self.remove.contains(&name.as_str());
            let proxy = (PROXIES.iter()).any(|proxy| proxy.eq_ignore_ascii_case(&name));
            let secret = own || names_a_secret(&name) || known || (of_git && sets_git(&name));
            if secret && !removed && !proxy {
                self.left_out.push(name);
            }
        }
        self.left_out.sort_unstable();
    }

    /// States to the hooks of the session the tested version of the harness that runs it, and what
    /// the launch gave it: the harness's id of the session, its own `folder`, in which its keeper
    /// records the harness that it starts, and the points at which it has a hook of the launch.
    ///
    /// # Errors
    ///
    /// Where the folder is a path that is no text, which no variable of the hooks can name.
    pub fn launched(
        &mut self,
        session: &ExternalId,
        folder: &Path,
        version: &HarnessVersion,
    ) -> io::Result<()> {
        let folder = folder.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the folder of the session is a path that is no text, so no hook can be told of it",
            )
        })?;
        let said = Launched::new(&session.reported(), folder, rules::points());
        self.set.extend([
            (
                LAUNCHED_VERSION,
                EnvValue::Text(version.as_str().to_owned()),
            ),
            (LAUNCHED_SESSION, EnvValue::Text(said.text())),
        ]);
        Ok(())
    }

    /// The variables removed, and the variables set with each value as the process gets it, for
    /// the keeper of the daemon, which starts the process in its turn and takes them on its
    /// standard input. It is the one place that hands a key on. A path that is no text, which the
    /// keeper could not take as the process gets it, is an error, before any key is copied. So is a
    /// variable for which the launch asked a value and got none, by its name: without its key a session
    /// would pay by another login.
    pub fn handed(&self) -> io::Result<Handed> {
        let is_set = |asked: &str| self.set.iter().any(|(name, _)| *name == asked);
        if let Some(name) = self.asked.iter().find(|name| !is_set(name)) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "nothing starts: the launch asked for a value of {name}, and none was given"
                ),
            ));
        }
        if let Some((name, _)) = self
            .set
            .iter()
            .find(|(_, value)| matches!(value, EnvValue::Path(path) if path.to_str().is_none()))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("the value of {name} is a path that is no text"),
            ));
        }
        let remove = (self.remove.iter())
            .map(|name| (*name).to_owned())
            .chain(self.left_out.iter().cloned())
            .collect();
        let set = self
            .set
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    EnvValue::Path(path) => path.to_str().unwrap_or_default().into(),
                    EnvValue::Key(key) => key.clone(),
                    EnvValue::Text(text) => text.as_str().into(),
                };
                ((*name).to_owned(), value)
            })
            .collect();
        Ok((remove, set))
    }

    /// Changes the environment of the program that is about to be asked for its version, and of no
    /// other process: the variables removed, then the paths set. A key it gives to none: a version
    /// needs no login, and a command keeps copies of its variables that nothing overwrites.
    pub fn apply(&self, command: &mut Command) {
        for name in &self.remove {
            command.env_remove(name);
        }
        for name in &self.left_out {
            command.env_remove(name);
        }
        for (name, value) in &self.set {
            match value {
                EnvValue::Path(path) => {
                    command.env(name, path);
                }
                EnvValue::Text(text) => {
                    command.env(name, text);
                }
                EnvValue::Key(_) => {}
            }
        }
    }
}

/// The environment of a launch on the profile of the folder `profile`, or on the default one of the user
/// where that is `None` ([`is_default`]): every override and every login removed, the
/// profile named where it is not the default one, the folder of Anthropic profiles named as `anthropic`, the
/// session's own ([`anthropic_folder`]), no mod loaded again while the session runs ([`WATCHES`]), and its state
/// told on the stream ([`STATES`]). A key is set later ([`EnvPlan::signs_in`]).
pub fn plan(profile: Option<&Path>, anthropic: &Path) -> EnvPlan {
    let mut remove: Vec<&'static str> = OVERRIDES
        .iter()
        .chain(LOGINS)
        .map(|(name, _)| *name)
        .collect();
    let mut set = vec![
        (ANTHROPIC_CONFIG, EnvValue::Path(anthropic.to_path_buf())),
        (WATCHES, EnvValue::Text(UNWATCHED.to_owned())),
        (STATES, EnvValue::Text("1".to_owned())),
    ];
    match profile {
        Some(folder) => set.insert(0, (CONFIG_DIR, EnvValue::Path(folder.to_path_buf()))),
        None => remove.push(CONFIG_DIR),
    }
    EnvPlan {
        remove,
        set,
        ..EnvPlan::default()
    }
}

/// The folder of Anthropic profiles of a session, in the session's own folder under the home.
pub fn anthropic_folder(session: &Path) -> PathBuf {
    session.join(ANTHROPIC_FOLDER)
}

/// Makes the folder of Anthropic profiles of a session, with the folders above it that are
/// missing, for its user alone, and refuses it where it holds anything, so that the session finds
/// no active profile in it. On the systems that have file modes it has the mode `0700`. On
/// Windows it has a protected DACL that gives its user and SYSTEM every right and names no other
/// principal, in the place of the rights that its folder hands down. A folder that is there is
/// given the same rights again before it is read.
pub fn make_anthropic_folder(folder: &Path) -> io::Result<()> {
    make_own_folder(folder)?;
    if let Some(entry) = fs::read_dir(folder)?.next() {
        return Err(io::Error::other(format!(
            "the folder of Anthropic profiles {} holds {}",
            folder.display(),
            entry?.file_name().to_string_lossy()
        )));
    }
    Ok(())
}

/// Makes a folder of a session, with the folders above it that are missing, for its user alone:
/// on the systems that have file modes with the mode `0700`, and on Windows with a protected DACL
/// that gives its user and SYSTEM every right, hands them down to what it holds, and names no
/// other principal. A folder that is there is given the same rights again.
pub fn make_own_folder(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        builder.mode(0o700);
        builder.create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    builder.create(folder)?;
    #[cfg(windows)]
    rights::own(folder)?;
    Ok(())
}

/// Whether the folder is for its user alone: on the systems that have file modes, no right of its
/// group or of others; on Windows, a protected DACL whose every entry gives a right to its user or
/// to SYSTEM and to no other principal.
pub fn only_its_user(folder: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        Ok(fs::metadata(folder)?.permissions().mode() & 0o077 == 0)
    }
    #[cfg(windows)]
    {
        rights::only_its_user(folder)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = folder;
        Ok(true)
    }
}

/// The rights of the folder of Anthropic profiles on Windows: a protected DACL that gives its user
/// and SYSTEM every right, hands both down to what is made in it, and names no other principal, as
/// the home of Hive has. The standard library makes a folder with the rights that its folder hands
/// down and sets no rights, so this is done through the calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that set and read the DACL of the folder of Anthropic profiles, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::io;
    use std::iter;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION,
        AclSizeInformation, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, CreateWellKnownSid,
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation, GetLengthSid,
        GetSecurityDescriptorControl, GetTokenInformation, InitializeAcl, OBJECT_INHERIT_ACE,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
        SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser, WinLocalSystemSid,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
    use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// A SID in a buffer of its own, aligned as the calls that read it need.
    struct Sid(Vec<u32>);

    impl Sid {
        fn as_psid(&self) -> PSID {
            self.0.as_ptr().cast_mut().cast()
        }

        fn length(&self) -> usize {
            // SAFETY: the buffer holds a whole SID, which `user` or `system` wrote.
            unsafe { GetLengthSid(self.as_psid()) as usize }
        }
    }

    /// The SID of the user of this process.
    fn user() -> io::Result<Sid> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the handle of the current process needs no closing, and the call writes the
        // handle of its token into `token`, which the `OwnedHandle` below closes.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut length = 0_u32;
        // SAFETY: a call with no buffer writes only the length that the information needs.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &raw mut length,
            )
        };
        // Words of eight bytes, so that the pointer in `TOKEN_USER` is aligned.
        let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
        // SAFETY: the buffer holds `length` bytes or more.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                length,
                &raw mut length,
            )
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call wrote a `TOKEN_USER` at the start of the buffer, whose SID lies in the
        // buffer, and the copy is made before the buffer is dropped.
        unsafe {
            let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let size = GetLengthSid(sid) as usize;
            let mut copy = vec![0_u32; size.div_ceil(4)];
            ptr::copy_nonoverlapping(sid.cast::<u8>(), copy.as_mut_ptr().cast::<u8>(), size);
            Ok(Sid(copy))
        }
    }

    /// The SID of SYSTEM, the account of the system's own services.
    fn system() -> io::Result<Sid> {
        let mut size = SECURITY_MAX_SID_SIZE;
        let mut sid = vec![0_u32; (size as usize).div_ceil(4)];
        // SAFETY: the buffer holds `size` bytes, the most that any SID takes.
        let made = unsafe {
            CreateWellKnownSid(
                WinLocalSystemSid,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Sid(sid))
    }

    /// The path as the calls of Windows take it, ended by a null.
    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(iter::once(0))
            .collect()
    }

    /// Gives the folder a protected DACL that gives its user and SYSTEM every right, hands both
    /// down to what is made in it, and names no other principal, in the place of whatever DACL it
    /// had, the rights that its folder hands down among them.
    pub(super) fn own(folder: &Path) -> io::Result<()> {
        let user = user()?;
        let system = system()?;
        // An ACE is its header and its mask, and then its SID in the place of its last field.
        let ace = |sid: &Sid| size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid.length();
        let mut words = vec![0_u32; (size_of::<ACL>() + ace(&user) + ace(&system)).div_ceil(4)];
        let size = u32::try_from(words.len() * 4).map_err(io::Error::other)?;
        let acl = words.as_mut_ptr().cast::<ACL>();
        let flags = OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE;
        // SAFETY: the ACL is the buffer `words` of `size` bytes, aligned to four, enough for its
        // two ACEs, and the SIDs are whole.
        let made = unsafe {
            InitializeAcl(acl, size, ACL_REVISION) != 0
                && AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, user.as_psid())
                    != 0
                && AddAccessAllowedAceEx(
                    acl,
                    ACL_REVISION,
                    flags,
                    FILE_ALL_ACCESS,
                    system.as_psid(),
                ) != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        let path = wide(folder);
        // SAFETY: the path ends in a null, and the ACL lives in `words` through the call.
        let set = unsafe {
            SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                acl,
                ptr::null(),
            )
        };
        if set != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(set.cast_signed()));
        }
        Ok(())
    }

    /// Whether the DACL of the folder is protected, and its every entry gives a right to its user
    /// or to SYSTEM and to no other principal.
    pub(super) fn only_its_user(folder: &Path) -> io::Result<bool> {
        let own = [user()?, system()?];
        let path = wide(folder);
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the path ends in a null; the call writes a pointer into the descriptor, which it
        // allocates and which is freed below, and the DACL lies in it.
        let read = unsafe {
            GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if read != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(read.cast_signed()));
        }
        // SAFETY: the descriptor is the one that the call allocated, the DACL lies in it, and it
        // is freed once, after the last read of either.
        let judged = unsafe { judged(descriptor, dacl, &own) };
        // SAFETY: the descriptor was allocated by the call above and is not read after this.
        unsafe { LocalFree(descriptor) };
        judged
    }

    /// The judgement of a descriptor and its DACL, which the caller keeps alive.
    unsafe fn judged(
        descriptor: PSECURITY_DESCRIPTOR,
        dacl: *mut ACL,
        own: &[Sid],
    ) -> io::Result<bool> {
        let mut control = 0_u16;
        let mut revision = 0_u32;
        // SAFETY: the descriptor is whole, as the caller holds.
        if unsafe { GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        if control & SE_DACL_PROTECTED == 0 || dacl.is_null() {
            return Ok(false);
        }
        let mut size = ACL_SIZE_INFORMATION::default();
        // SAFETY: the DACL is whole, and the buffer is an `ACL_SIZE_INFORMATION`.
        let sized = unsafe {
            GetAclInformation(
                dacl,
                (&raw mut size).cast::<c_void>(),
                u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?,
                AclSizeInformation,
            )
        };
        if sized == 0 {
            return Err(io::Error::last_os_error());
        }
        for index in 0..size.AceCount {
            let mut ace: *mut c_void = ptr::null_mut();
            // SAFETY: the index is below the count of the DACL's entries.
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: every entry begins with its header, and an entry that allows holds its SID
            // in the place of its last field.
            let theirs = unsafe {
                let header = &*ace.cast::<ACE_HEADER>();
                if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                    return Ok(false);
                }
                let sid: PSID = (&raw mut (*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast();
                own.iter().any(|known| EqualSid(sid, known.as_psid()) != 0)
            };
            if !theirs {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a command's environment says of a name: removed (`Some(None)`), set, or untouched.
    fn of<'a>(command: &'a Command, name: &str) -> Option<Option<&'a OsStr>> {
        command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new(name))
            .map(|(_, value)| value)
    }

    #[test]
    fn every_override_and_every_login_is_removed_and_the_profile_named() {
        let mut command = Command::new("harness");
        plan(
            Some(Path::new("profile-folder")),
            Path::new("anthropic-folder"),
        )
        .apply(&mut command);
        for (name, _) in OVERRIDES.iter().chain(LOGINS) {
            if *name != ANTHROPIC_CONFIG {
                assert_eq!(of(&command, name), Some(None), "{name} is removed");
            }
        }
        assert_eq!(
            of(&command, CONFIG_DIR),
            Some(Some(OsStr::new("profile-folder")))
        );
        assert_eq!(
            of(&command, ANTHROPIC_CONFIG),
            Some(Some(OsStr::new("anthropic-folder")))
        );
        assert_eq!(
            command
                .get_envs()
                .filter(|(_, value)| value.is_some())
                .count(),
            4,
            "the profile, the folder of Anthropic profiles, the word on the mods and the one on the \
             state are the variables set on the person's own login"
        );
        assert_eq!(of(&command, WATCHES), Some(Some(OsStr::new("0"))));
        assert_eq!(of(&command, STATES), Some(Some(OsStr::new("1"))));
    }

    /// The default profile is named by no variable, and one that the daemon has does not reach the
    /// session: the harness looks for its login where the person made it.
    #[test]
    fn the_default_profile_is_named_by_no_variable() {
        let anthropic = Path::new("anthropic-folder");
        let plan = plan(None, anthropic);
        let mut command = Command::new("harness");
        plan.apply(&mut command);
        assert_eq!(of(&command, CONFIG_DIR), Some(None));
        let (removed, set) = plan.handed().expect("every path is text");
        assert!(
            removed.iter().any(|removed| removed == CONFIG_DIR),
            "{removed:?}"
        );
        let names: Vec<&str> = set.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, [ANTHROPIC_CONFIG, WATCHES, STATES]);
    }

    #[test]
    fn the_default_profile_is_known_by_its_folder_however_it_is_spelled() {
        let user = std::env::temp_dir().join(format!("hive-default-{}", std::process::id()));
        let (default, other) = (user.join(DEFAULT_PROFILE), user.join("profile-work"));
        // Before the folder is there it is known by its name.
        assert!(is_default(&default, Some(&user)));
        fs::create_dir_all(&default).expect("the default profile");
        fs::create_dir_all(&other).expect("another profile");
        let spelled = other.join("..").join(DEFAULT_PROFILE);
        for (profile, user, is) in [
            (&default, Some(user.as_path()), true),
            (&spelled, Some(user.as_path()), true),
            (&other, Some(user.as_path()), false),
            (&user.join("gone"), Some(user.as_path()), false),
            (&default, None, false),
        ] {
            assert_eq!(is_default(profile, user), is, "{profile:?} of {user:?}");
        }
        #[cfg(unix)]
        {
            let link = user.join("by-a-link");
            std::os::unix::fs::symlink(&default, &link).expect("a link");
            assert!(is_default(&link, Some(&user)));
        }
        fs::remove_dir_all(&user).expect("the folders of the test");
    }

    #[test]
    fn a_name_says_whether_its_variable_holds_a_secret() {
        for name in [
            "GITHUB_TOKEN",
            "npm_config_//registry.example/:_authToken",
            "PGPASSWORD",
            "DB_PWD",
            "DB_PASS",
            "GITLAB_PAT",
            "AWS_ACCESS_KEY_ID",
            "aws_secret_access_key",
            "ORCHARD_KEY2",
            "ORCHARD_APIKEY",
            "GOOGLE_APPLICATION_CREDENTIALS",
            "CLAUDE_CODE_CLIENT_KEY",
            "CLAUDE_CODE_CLIENT_KEY_PASSPHRASE",
            "CLAUDE_CODE_CLIENT_CERT",
            "MCP_CLIENT_SECRET",
            "CLAUDE_CODE_MESSAGING_TOKEN",
            "NPM_CONFIG__AUTH",
            "DOCKER_AUTH_CONFIG",
            "COMPOSER_AUTH",
            "SENTRY_DSN",
            "TS_AUTHKEY",
            "SSHPASS",
            "ORCHARD_PASSWORDS",
            "ORCHARD_PASSCODE",
            "ORCHARD_BASIC_AUTH",
            "ORCHARD_ENCRYPTIONKEY",
        ] {
            assert!(names_a_secret(name), "{name}");
        }
        for name in [
            "PATH",
            "PWD",
            "OLDPWD",
            "KEYBOARD_LAYOUT",
            "HOTKEY",
            "BYPASS",
            "SSH_ASKPASS",
            "SSH_AUTH_SOCK",
            "CLAUDE_CODE_ENABLE_PROXY_AUTH_HELPER",
            "MAX_MCP_OUTPUT_TOKENS",
            "SECRETARY",
            "GIT_AUTHOR_NAME",
            "XAUTHORITY",
            "HTTPS_PROXY",
            "GIT_CONFIG_KEY_0",
            "GCM_CREDENTIAL_STORE",
        ] {
            assert!(!names_a_secret(name), "{name}");
        }
        for name in [
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_KEY_12",
            "git_config_value_0",
        ] {
            assert!(sets_git(name), "{name}");
        }
        for name in [
            "GIT_CONFIG_KEY_",
            "GIT_CONFIG_KEY_ORCHARD",
            "GIT_CONFIG_GLOBAL",
        ] {
            assert!(!sets_git(name), "{name}");
        }
    }

    /// The names of `vars` that a launch leaves out, where the daemon knows a secret in each value that
    /// holds `planted`.
    fn left_out_of(vars: &[(&str, &str)]) -> Vec<String> {
        let mut plan = plan(None, Path::new("anthropic-folder"));
        plan.without_secrets(
            (vars.iter()).map(|(name, value)| (OsString::from(name), OsString::from(value))),
            |value| value.contains("planted"),
        );
        assert!(!format!("{plan:?}").contains("planted"), "{plan:?}");
        plan.left_out
    }

    /// A session reaches the vendor by the proxy of the machine and by nothing else, so the address goes
    /// along with the password that it holds.
    #[test]
    fn a_proxy_goes_along_with_its_password() {
        let address = "http://orchard:planted@proxy.example:3128";
        for name in PROXIES {
            for name in [name.to_owned(), name.to_ascii_lowercase()] {
                assert_eq!(left_out_of(&[(&name, address)]), [""; 0], "{name}");
            }
        }
        for name in ["ORCHARD_PROXY", "HTTPS_PROXY_NOTE"] {
            assert_eq!(left_out_of(&[(name, address)]), [name]);
        }
    }

    /// git refuses every command where its environment counts a setting whose key or value is missing.
    #[test]
    fn the_settings_that_git_reads_from_the_environment_stay_together() {
        let all = |first_key, second_value| {
            [
                ("GIT_CONFIG_COUNT", "2"),
                ("GIT_CONFIG_KEY_0", first_key),
                ("GIT_CONFIG_KEY_1", "http.extraHeader"),
                ("GIT_CONFIG_VALUE_0", "https://forge.example/"),
                ("GIT_CONFIG_VALUE_1", second_value),
                ("GIT_PAGER", "less"),
            ]
        };
        let (key, value) = ("url.https://mirror.example/.insteadOf", "X-Orchard: red");
        assert_eq!(left_out_of(&all(key, value)), [""; 0]);
        let names = all(key, value).map(|(name, _)| name);
        for with_a_secret in [
            all(
                "url.https://orchard:planted@forge.example/.insteadOf",
                value,
            ),
            all(key, "X-Orchard: planted"),
        ] {
            assert_eq!(left_out_of(&with_a_secret), names[..5]);
        }
    }

    /// `TOKENS` is a count, and where the value is none it may be a list of them.
    #[test]
    fn tokens_that_are_no_count_are_left_out() {
        let name = "ORCHARD_TOKENS";
        for (value, leaves) in [
            ("31999", false),
            (" 0.5 ", false),
            ("", false),
            ("a1b2,c3d4", true),
        ] {
            assert_eq!(!left_out_of(&[(name, value)]).is_empty(), leaves, "{value}");
        }
    }

    /// A list of paths goes along with a name that the vault keeps in the path of one entry, whatever the
    /// other entries are. A secret beside a path does not.
    #[test]
    fn a_list_of_paths_is_judged_by_the_entries_that_hold_what_is_known() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let gone = here.join("planted");
        let list = |places: &[&Path]| {
            let joined = std::env::join_paths(places).expect("a list of paths");
            joined.into_string().expect("text")
        };
        let bin = Path::new("node_modules/.bin");
        for (places, leaves) in [
            (vec![bin, here, &gone, Path::new("~/bin")], false),
            (vec![here, Path::new("planted/bin")], true),
            (vec![here, Path::new("planted")], true),
            (vec![bin, &gone], true),
            // A folder of this name is in the working folder of the test, and says nothing of the entry behind.
            (vec![Path::new("src"), &gone], true),
        ] {
            let value = list(&places);
            assert_eq!(
                !left_out_of(&[("PATH", &value)]).is_empty(),
                leaves,
                "{value}"
            );
        }
        // What is known in no entry by itself stands across two of them, so it is no path.
        let two = list(&[here, here]);
        assert!(!names_places(OsStr::new(&two), |text| text == two));
        // The same beside an entry that is a path of the person.
        let (home, between) = (here.display(), if cfg!(windows) { ";" } else { ":" });
        let address = "https://orchard:red@forge.example/x";
        let with = format!("{address}{between}{home}");
        let known = |text: &str| text.contains(address) || text == home.to_string();
        assert!(!names_places(OsStr::new(&with), known));
        assert!(names_places(OsStr::new(&list(&[here, bin])), known));
        // An address holds a colon, at which a list is cut on Linux and macOS.
        for value in [
            "nixpkgs=https://planted@forge.example/x.tar.gz:/usr/bin".to_owned(),
            format!("https://planted@forge.example/x{between}{home}"),
            format!("{home}{between}https://planted@forge.example/x"),
            "src://planted@forge.example".to_owned(),
        ] {
            assert_eq!(
                left_out_of(&[("NIX_PATH", &value)]),
                ["NIX_PATH"],
                "{value}"
            );
        }
    }

    /// The name of the store of git's credential manager is no secret, and a value that the daemon knows as
    /// one is left out under that name as well.
    #[test]
    fn the_store_of_the_credential_manager_of_git_goes_along() {
        assert_eq!(left_out_of(&[("GCM_CREDENTIAL_STORE", "cache")]), [""; 0]);
        let known = left_out_of(&[("GCM_CREDENTIAL_STORE", "planted")]);
        assert_eq!(known, ["GCM_CREDENTIAL_STORE"]);
    }

    /// What the daemon's environment holds of secrets is left out of the process of the session and of
    /// that which is asked for its version, and is named with no value. Everything else goes along.
    #[test]
    fn a_secret_of_the_daemon_is_left_out_by_its_name_or_by_its_value() {
        const HERE: &str = env!("CARGO_MANIFEST_DIR");
        let gone = Path::new(HERE).join("planted-2");
        let paths = std::env::join_paths([Path::new(HERE), &gone, Path::new("")]);
        let paths = paths.expect("a list of paths").into_string().expect("text");
        let vars = [
            ("ORCHARD_TOKEN", "planted-1"),
            ("ORCHARD_NOTE", "at planted-2 it is"),
            ("hive_home", "/srv/hive"),
            (API_KEY, "planted-3"),
            ("ORCHARD_COLOUR", "red"),
            ("HIVES", "3"),
            ("ORCHARD_HOME", HERE),
            ("ORCHARD_PATHS", &paths),
            ("ORCHARD_PLACE", "/planted-2/is/not/there"),
        ];
        let mut plan = plan(None, Path::new("anthropic-folder"));
        plan.without_secrets(
            vars.map(|(name, value)| (name.into(), value.into())),
            |value| value.contains("planted-2") || value.contains(HERE),
        );
        // A name that the launch removes anyway is not named again.
        let left_out = [
            "ORCHARD_NOTE",
            "ORCHARD_PLACE",
            "ORCHARD_TOKEN",
            "hive_home",
        ];
        assert_eq!(plan.left_out, left_out);
        let (removed, _) = plan.handed().expect("every path is text");
        let mut command = Command::new("harness");
        plan.apply(&mut command);
        for name in left_out {
            assert!(removed.iter().any(|removed| removed == name), "{removed:?}");
            assert_eq!(of(&command, name), Some(None), "{name}");
        }
        assert!(!format!("{plan:?}").contains("planted"), "{plan:?}");
    }

    #[test]
    fn a_key_is_handed_as_its_one_variable_and_reaches_no_command_and_no_debug() {
        let secret = "sk-planted-7f3e";
        let mut plan = plan(
            Some(Path::new("profile-folder")),
            Path::new("anthropic-folder"),
        );
        plan.signs_in(KeyValue::new(secret.into()));
        let mut command = Command::new("harness");
        plan.apply(&mut command);
        let (_, set) = plan.handed().expect("every path is text");
        let keys: Vec<&str> = set
            .iter()
            .filter(|(_, value)| value.0 == secret)
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(keys, [API_KEY]);
        // The command by which the program is asked for its version gets no key, its own or
        // another.
        for (name, _) in OVERRIDES.iter().chain(LOGINS) {
            if *name != ANTHROPIC_CONFIG {
                assert_eq!(of(&command, name), Some(None), "{name} is removed");
            }
        }
        assert!(!format!("{plan:?}").contains(secret), "{plan:?}");
        assert!(
            command
                .get_args()
                .all(|word| !word.to_string_lossy().contains(secret)),
            "the key is no word of the command"
        );
    }

    /// The place of a value is overwritten as the value is let go, in full and with nothing beside.
    #[test]
    fn a_value_is_overwritten_as_it_is_let_go() {
        let mut value = String::with_capacity(64);
        value.push_str("sk-planted-7f3e");
        let room = value.capacity();
        let mut key = KeyValue::new(value);
        assert_eq!(key.wiped(), vec![0; room]);
        assert_eq!(key.into_value(), "");
    }

    #[test]
    fn a_name_overrides_in_any_case_and_no_other_name_does() {
        assert_eq!(overriding("anthropic_model"), Some("ANTHROPIC_MODEL"));
        assert_eq!(
            overriding("Claude_Code_Effort_Level"),
            Some("CLAUDE_CODE_EFFORT_LEVEL")
        );
        assert_eq!(overriding(API_KEY), Some(API_KEY));
        assert_eq!(overriding("claude_code_plugin_dir_watch"), Some(WATCHES));
        for name in [
            CONFIG_DIR,
            "PATH",
            "HOME",
            "ANTHROPIC_MODELS",
            "",
            "MAX_THINKING",
        ] {
            assert_eq!(overriding(name), None, "{name}");
        }
    }

    #[test]
    fn what_is_handed_is_what_the_process_gets() {
        let plan = EnvPlan {
            remove: vec!["CLAUDE_CODE_EFFORT_LEVEL"],
            set: vec![
                (
                    "CLAUDE_CONFIG_DIR",
                    EnvValue::Path(PathBuf::from("profiles/orchard")),
                ),
                (
                    "ANTHROPIC_API_KEY",
                    EnvValue::Key(KeyValue::new("invented-key-0000".into())),
                ),
            ],
            asked: vec![API_KEY],
            left_out: Vec::new(),
        };
        let (remove, set) = plan.handed().expect("every path is text");
        assert_eq!(remove, ["CLAUDE_CODE_EFFORT_LEVEL"]);
        assert_eq!(
            set,
            [
                (
                    "CLAUDE_CONFIG_DIR".to_owned(),
                    PathBuf::from("profiles/orchard")
                        .display()
                        .to_string()
                        .into()
                ),
                ("ANTHROPIC_API_KEY".to_owned(), "invented-key-0000".into()),
            ]
        );
    }

    #[test]
    fn a_path_that_is_no_text_is_not_handed() {
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt as _;
            PathBuf::from(std::ffi::OsStr::from_bytes(b"profiles/orch\xffard"))
        };
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::OsStringExt as _;
            PathBuf::from(std::ffi::OsString::from_wide(&[0x6f, 0xd800, 0x72]))
        };
        let plan = EnvPlan {
            remove: Vec::new(),
            set: vec![
                ("CLAUDE_CONFIG_DIR", EnvValue::Path(path)),
                (
                    "ANTHROPIC_API_KEY",
                    EnvValue::Key(KeyValue::new("invented-key-0000".into())),
                ),
            ],
            ..EnvPlan::default()
        };
        let error = plan
            .handed()
            .expect_err("a path that is no text was handed as another path");
        assert!(error.to_string().contains("CLAUDE_CONFIG_DIR"), "{error}");
    }
}
