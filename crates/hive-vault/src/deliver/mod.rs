//! Delivery in phase 2: through the environment at the start of a session, through a helper
//! command that the harness calls, and to Hive itself for a connection that Hive opens
//! (`docs/concepts/vault.md`, how a secret is delivered).
//!
//! # Every use is an event
//!
//! A delivery is a [`Delivered`]: the events of the uses and of the refusals, and then the value.
//! The value comes out through [`Delivered::after`] alone, once the caller wrote every event, so
//! no value is given whose use is not recorded. A refusal is `secret.denied` with its reason, and
//! gives no value. No event, no error and no refusal holds a byte of a value.
//!
//! # The environment
//!
//! The launcher of a session asks for handles by the names of the variables that they go into
//! ([`Ask`]). The values go into the environment of the process of the session alone, never into
//! an argument and never into the environment of Hive: [`Environment::apply`] puts them into a
//! command, and [`Environment::hand`] gives them to a launcher that builds the environment of the
//! process itself, as Hive's does. A value for the environment is UTF-8 with no NUL, which every
//! system's environment takes.
//!
//! # The helper
//!
//! A harness that reads a key from a command, as Claude Code reads an API key from its
//! `apiKeyHelper`, calls `hive secrets helper <handle>`. The launcher gave the session a grant: the
//! vault keeps it in `grants/<id>.json` of its folder, with what it lets the session take and the
//! tag of its token, never the token, and the launcher puts the token into the environment of the
//! session as [`GRANT_VARIABLE`]. The helper sends the token to the daemon as the command `use` of
//! the handle. The daemon finds the grant by the tag of the token, checks the handle and its scope
//! again, and appends `secret.used` or `secret.denied` before it answers
//! ([`crate::vault::Vault::admit`]). Only on its yes does the helper read the value from its store
//! ([`crate::vault::Vault::helper`]). With no daemon there is no event, and so no value. A grant
//! ends with its session ([`crate::vault::Vault::revoke`]), and every grant ends when the daemon
//! starts ([`crate::vault::Vault::revoke_all`]).
//!
//! # Hive's own use
//!
//! A value that Hive uses itself, as a header of the export of telemetry, is held by Hive for the
//! connection it opens ([`crate::vault::Vault::hold`]). Its handle is delivered `brokered`, and the
//! use names who asked: the person whose settings name the handle.
//!
//! # The wipe
//!
//! A value lives in a [`Secret`], which wipes its bytes when it drops. A delivery makes no copy of
//! a value of its own: [`Environment::apply`] lends the bytes of each value to the command and
//! drops it, [`Environment::hand`] gives the memory that held it, which its taker wipes and behind
//! whose end nothing of the value is left, and a token is written into its [`Secret`] where it is
//! made. The test `wipe` of the crate holds that no block of memory that the vault gives back to the allocator during a
//! delivery still holds the value, and that none that it still holds after it drops does.
//!
//! Three copies of a value stay unwiped, as a review measured them, and none is the vault's own:
//!
//! - **The command's.** [`Command`] keeps a copy of each value that it is given until it drops,
//!   and the standard library frees it without a wipe: one block, on Windows and on Linux, where it
//!   was measured. macOS was not measured.
//! - **The spawn's.** Starting the process makes copies of the environment and frees them without
//!   a wipe while the command still lives: `output()` freed one plain block and seven blocks in
//!   UTF-16 on Windows, and two plain blocks on Linux. Dropping the command early does not reach
//!   them.
//! - **The encrypted file's.** The age file of the vault leaves one plain block when a value is
//!   added, and one at every read.
//!
//! The start of a session that Hive launches makes neither of the first two: the keeper of the
//! session builds the block of its environment itself and overwrites it after the start. On
//! Windows the system makes a copy of its own on the way there, which nothing overwrites. A later
//! change measures an allocator of the binary that zeroes each block given back against the budget
//! of a hook, and takes it where the budget holds.

use std::process::Command;

use hive_core::actor::Actor;
use hive_core::event::secret::DenyReason;
use hive_core::handle::Handle;
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::RoleName;
use hive_registry::kinds::project::HandlePattern;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::backends::Secret;
use crate::folder::Keys;
use crate::scope::{Line, Step, Tree, UseOf};

#[cfg(test)]
mod tests;

/// The variable of the environment of a launched session that holds the token of its grant.
pub const GRANT_VARIABLE: &str = "HIVE_VAULT_GRANT";

/// The shortest value that the matcher guards, in bytes, its [`crate::matcher::MIN_LEN`]. A shorter
/// value is delivered `brokered` alone, never by the environment or the helper, where a model could
/// see it unguarded.
pub const SHORTEST: usize = crate::matcher::MIN_LEN;

/// The variables that the system reads for itself, and those that make a shell or an interpreter
/// run code or read a file at its start, which the vault never fills: a value there could be run,
/// or echoed into an error that a model reads.
const OF_THE_SYSTEM: [&str; 29] = [
    "PATH",
    "PATHEXT",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "SHELL",
    "BASH_ENV",
    "ENV",
    "ZDOTDIR",
    "PROMPT_COMMAND",
    "SHELLOPTS",
    "BASHOPTS",
    "PS4",
    "DOTNET_STARTUP_HOOKS",
    "PSMODULEPATH",
    "GCONV_PATH",
    "GIT_SSH_COMMAND",
    "IFS",
    "PYTHONSTARTUP",
    "PYTHONHOME",
    "PERL5OPT",
    "RUBYOPT",
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "_JAVA_OPTIONS",
];

/// The beginnings of the variables of Hive, of the loaders of the systems, and of the start of
/// interpreters: `NODE_OPTIONS` and the other `NODE_` variables, `PYTHONPATH` and the other
/// `PYTHON` variables, `PERL5LIB` and `PERLLIB`, `RUBYLIB`, and the functions that bash reads
/// from its environment. The prefix `NODE_` refuses `NODE_AUTH_TOKEN` as well, the usual variable
/// of a token of npm: it fails closed, and such a token is given under a name of the person's,
/// or by the helper.
const PREFIXES: [&str; 8] = [
    "HIVE_",
    "LD_",
    "DYLD_",
    "NODE_",
    "PYTHON",
    "PERL",
    "RUBY",
    "BASH_FUNC_",
];

/// The name of a variable of the environment: 1 to 128 of `A-Z`, `0-9` and `_`, not a digit
/// first, and none that starts with `HIVE_`, `LD_` or `DYLD_`, that the system reads for itself
/// (`PATH`, `PATHEXT`, `COMSPEC`, `HOME`, `TEMP` and the like), or that makes a shell or an
/// interpreter run code or read a file at its start (`BASH_ENV`, `ENV`, `NODE_OPTIONS`,
/// `PYTHONSTARTUP`, `PERL5OPT`, `RUBYOPT`, `JAVA_TOOL_OPTIONS` and their kin), or that makes a
/// shell print or run what it holds (`SHELLOPTS`, `PS4`, `PROMPT_COMMAND`). A variable that
/// a harness reads for its own key, as `ANTHROPIC_API_KEY`, is the person's to fill. Upper case
/// alone, so that two names differ on Windows, where names have no case, as they do elsewhere.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VariableName(String);

impl VariableName {
    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for VariableName {
    type Error = NotAVariable;

    fn try_from(text: String) -> Result<Self, NotAVariable> {
        let first = text
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_uppercase() || b == b'_');
        let rest = text
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        let own = !OF_THE_SYSTEM.contains(&text.as_str())
            && !PREFIXES.iter().any(|prefix| text.starts_with(prefix));
        if first && rest && own && text.len() <= 128 {
            Ok(Self(text))
        } else {
            Err(NotAVariable)
        }
    }
}

impl From<VariableName> for String {
    fn from(name: VariableName) -> Self {
        name.0
    }
}

/// A text that is no name of a variable that the vault fills. It does not repeat the text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAVariable;

impl core::fmt::Display for NotAVariable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(
            "a variable is A-Z, 0-9 and _, not a digit first, and not of Hive or of the system",
        )
    }
}

/// A handle that a launcher asks for, by the variable it goes into.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ask {
    /// The handle.
    pub handle: Handle,
    /// The variable.
    pub variable: VariableName,
}

/// The values of the environment of one session, and the handles that were refused. Its `Debug`
/// names the variables and shows no value.
#[derive(Debug, Default)]
pub struct Environment {
    values: Vec<(VariableName, Secret)>,
    /// The handles refused, with the reason of each.
    pub refused: Vec<(Handle, DenyReason)>,
}

impl Environment {
    /// An environment of these values, each checked as UTF-8 with no NUL by the vault.
    pub(crate) fn new(
        values: Vec<(VariableName, Secret)>,
        refused: Vec<(Handle, DenyReason)>,
    ) -> Self {
        Self { values, refused }
    }

    /// The variables that it fills, in the order they were asked for.
    pub fn variables(&self) -> impl Iterator<Item = &VariableName> {
        self.values.iter().map(|(name, _)| name)
    }

    /// Puts each value into the environment of `command`, the process of the session, and wipes
    /// what the vault held. The bytes of each value are lent to the command, which copies them;
    /// nothing else gets them, and no argument of the command changes.
    pub fn apply(self, command: &mut Command) {
        for (name, value) in &self.values {
            value.expose(|bytes| {
                // The vault took each value as UTF-8 with no NUL, so this always holds; a value
                // that did not would be left out rather than changed.
                if let Ok(text) = core::str::from_utf8(bytes) {
                    command.env(name.as_str(), text);
                }
            });
        }
    }

    /// Gives each value to `take`, with the variable that it goes into, in the order they were
    /// asked for: the way to a launcher that builds the environment of the process itself. The text
    /// is the memory that held the value, so the vault keeps no copy, and `take` has to put it into
    /// what wipes it. A command keeps copies that nothing wipes ([`Environment::apply`]).
    ///
    /// A value that is no text is wiped and left out, and `take` is not called for it. The vault
    /// refuses such a value before it comes here. All the same, a launcher that is given fewer
    /// values than it asked for has to refuse the start.
    pub fn hand<T>(self, mut take: impl FnMut(VariableName, String) -> T) -> Vec<T> {
        let texts = self.values.into_iter().filter_map(|(name, value)| {
            // The vault took each value as UTF-8, so this always holds; one that was none would be
            // wiped and left out rather than changed.
            match String::from_utf8(value.into_bytes()) {
                Ok(text) => Some((name, text)),
                Err(error) => {
                    drop(Secret::new(error.into_bytes()));
                    None
                }
            }
        });
        texts.map(|(name, text)| take(name, text)).collect()
    }
}

/// What a delivery gives: the events of its uses and refusals, and then its value. Its `Debug`
/// shows no value: a value is a [`Secret`] or holds one, and shows none.
#[derive(Debug)]
pub struct Delivered<T> {
    value: Option<T>,
    events: Vec<hive_core::event::Event>,
}

impl<T> Delivered<T> {
    /// A delivery of `value`, with its events.
    pub(crate) fn new(value: Option<T>, events: Vec<hive_core::event::Event>) -> Self {
        Self { value, events }
    }

    /// The events that the caller writes before it takes the value.
    pub fn events(&self) -> &[hive_core::event::Event] {
        &self.events
    }

    /// The value, once `write` wrote every event: the one way to it. Where `write` fails, the value
    /// is dropped, and so wiped, and not given. `None` where the delivery gives nothing, as a use
    /// that was refused.
    pub fn after<E>(
        self,
        write: impl FnOnce(&[hive_core::event::Event]) -> Result<(), E>,
    ) -> Result<Option<T>, E> {
        write(&self.events)?;
        Ok(self.value)
    }
}

/// The id of a grant: the tag of its token, the first 16 bytes of its SHA-256, in lower-case
/// hexadecimal, the name of its file. So the daemon finds the grant of a token by reading one file,
/// and the id gives nothing of the token back, as the tag gives nothing.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GrantId(String);

impl GrantId {
    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The id of the grant of `token`: its tag in hexadecimal.
    pub(crate) fn of(token: &GrantToken) -> Self {
        let mut text = String::with_capacity(32);
        for byte in token.tag() {
            text.push(char::from(HEX[usize::from(byte >> 4)]));
            text.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Self(text)
    }
}

impl TryFrom<String> for GrantId {
    type Error = NotAGrant;

    fn try_from(text: String) -> Result<Self, NotAGrant> {
        let fits = text.len() == 32
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits { Ok(Self(text)) } else { Err(NotAGrant) }
    }
}

impl From<GrantId> for String {
    fn from(id: GrantId) -> Self {
        id.0
    }
}

/// A text that is no id of a grant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAGrant;

impl core::fmt::Display for NotAGrant {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the id of a grant is 32 lower-case hexadecimal digits")
    }
}

/// The digits of hexadecimal, lower case.
const HEX: &[u8; 16] = b"0123456789abcdef";

/// The number of random bytes of a token.
const TOKEN_BYTES: usize = 32;

/// The token of a grant, which the launcher puts into the environment of its session alone: 32
/// random bytes in lower-case hexadecimal. Its `Debug` shows nothing of it, and it wipes itself
/// when it drops. The vault keeps its tag and never the token.
pub struct GrantToken(Secret);

impl GrantToken {
    /// A new token from `keys`, written where it is kept: the random bytes are wiped, and the text
    /// is made in a buffer that never grows, so no copy of it is left behind.
    pub(crate) fn made(keys: &dyn Keys) -> Result<Self, hive_core::clock::NoEntropy> {
        let mut bytes = Zeroizing::new([0_u8; TOKEN_BYTES]);
        keys.fill(bytes.as_mut_slice())?;
        let mut text = Vec::with_capacity(2 * TOKEN_BYTES);
        for byte in bytes.iter() {
            text.push(HEX[usize::from(byte >> 4)]);
            text.push(HEX[usize::from(byte & 0x0f)]);
        }
        Ok(Self(Secret::new(text)))
    }

    /// The token as the text of the variable [`GRANT_VARIABLE`], lent to `use_it`.
    pub fn expose<R>(&self, use_it: impl FnOnce(&str) -> R) -> R {
        self.0
            .expose(|bytes| use_it(core::str::from_utf8(bytes).unwrap_or_default()))
    }

    /// The token of the text of the variable, which it takes without a copy.
    pub fn from_text(text: String) -> Self {
        Self(Secret::new(text.into_bytes()))
    }

    /// The tag of the token: the first 16 bytes of its SHA-256. The token is 32 random bytes, so
    /// its tag gives nothing of it back, and two tokens have one tag with odds of 2^-128.
    pub(crate) fn tag(&self) -> [u8; 16] {
        let digest = self.0.expose(|bytes| Sha256::digest(bytes));
        let mut tag = [0_u8; 16];
        tag.copy_from_slice(&digest[..16]);
        tag
    }
}

impl core::fmt::Debug for GrantToken {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("GrantToken(..)")
    }
}

/// Whether two tags are equal, in a time that does not depend on where they differ.
pub(crate) fn same_tag(a: &[u8; 16], b: &[u8; 16]) -> bool {
    a.iter()
        .zip(b)
        .fold(0_u8, |differ, (x, y)| differ | (x ^ y))
        == 0
}

/// What a launched session may take from the helper: the file `grants/<id>.json`. It holds the tag
/// of the token and never the token.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Grant {
    /// Its id.
    pub(crate) id: GrantId,
    /// The tag of its token ([`GrantToken::tag`]).
    pub(crate) token_tag: [u8; 16],
    /// The use it stands for: the node, the tree of the session, its project line and its role.
    pub(crate) of: UseOf,
    /// The handles it lets the session take through the helper.
    pub(crate) handles: Vec<Handle>,
    /// Whether its session ended.
    pub(crate) revoked: bool,
}

/// The version of the file of a grant that this build writes and reads.
const GRANT_VERSION: u32 = 1;

/// The text of a grant.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantText {
    version: u32,
    id: GrantId,
    token_tag: String,
    of: UseText,
    handles: Vec<Handle>,
    revoked: bool,
}

/// The text of the use of a grant.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UseText {
    node: NodeId,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    line: Vec<StepText>,
    role: Option<RoleName>,
    actor: Option<Actor>,
}

/// The text of one project of the line of the use of a grant.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepText {
    project: ProjectId,
    sealed: bool,
    limit: Option<Vec<String>>,
}

impl Grant {
    /// The text of the file of the grant.
    pub(crate) fn to_text(&self) -> Vec<u8> {
        let of = &self.of;
        let text = GrantText {
            version: GRANT_VERSION,
            id: self.id.clone(),
            token_tag: self
                .token_tag
                .iter()
                .flat_map(|b| {
                    [
                        char::from(HEX[usize::from(b >> 4)]),
                        char::from(HEX[usize::from(b & 0x0f)]),
                    ]
                })
                .collect(),
            of: UseText {
                node: of.node,
                run: of.tree.run,
                agent: of.tree.agent,
                session: of.tree.session,
                line: of
                    .line
                    .0
                    .iter()
                    .map(|step| StepText {
                        project: step.project,
                        sealed: step.sealed,
                        limit: step
                            .limit
                            .as_ref()
                            .map(|limit| limit.iter().map(|p| p.as_str().to_owned()).collect()),
                    })
                    .collect(),
                role: of.role.clone(),
                actor: of.actor.clone(),
            },
            handles: self.handles.clone(),
            revoked: self.revoked,
        };
        // The text is made of strings, numbers and lists, so serde_json writes it without fail.
        let mut bytes = serde_json::to_vec_pretty(&text).expect("a grant is always written");
        bytes.push(b'\n');
        bytes
    }

    /// The grant of the text of its file, or `None` where the text is no grant of this build.
    pub(crate) fn from_text(bytes: &[u8]) -> Option<Self> {
        let text: GrantText = serde_json::from_slice(bytes).ok()?;
        if text.version != GRANT_VERSION || text.token_tag.len() != 32 {
            return None;
        }
        let mut token_tag = [0_u8; 16];
        for (at, pair) in text
            .token_tag
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
        {
            let digit = |b: u8| HEX.iter().position(|h| *h == b);
            let high = u8::try_from(digit(pair[0])?).ok()?;
            let low = u8::try_from(digit(pair[1])?).ok()?;
            token_tag[at] = (high << 4) | low;
        }
        let mut line = Vec::new();
        for step in text.of.line {
            let limit = match step.limit {
                Some(limit) => Some(
                    limit
                        .iter()
                        .map(|p| HandlePattern::new(p))
                        .collect::<Option<Vec<_>>>()?,
                ),
                None => None,
            };
            line.push(Step {
                project: step.project,
                sealed: step.sealed,
                limit,
            });
        }
        Some(Self {
            id: text.id,
            token_tag,
            of: UseOf {
                node: text.of.node,
                tree: Tree {
                    run: text.of.run,
                    agent: text.of.agent,
                    session: text.of.session,
                },
                line: Line(line),
                role: text.of.role,
                actor: text.of.actor,
            },
            handles: text.handles,
            revoked: text.revoked,
        })
    }
}
