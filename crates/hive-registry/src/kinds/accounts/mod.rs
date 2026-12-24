//! The accounts file: `~/.hive/accounts.toml`, the person's list of accounts and of the profiles in
//! which each is signed in, as far as phase 1 reads it. Block B11 reads this part first, and block
//! B31 grows the kind: profiles on other nodes, an API key named by a handle, a budget, the order.
//!
//! ```toml
//! [[account]]
//! id = "019af463-8f9b-7001-8203-040506070809"
//! name = "personal-max"
//! provider = "anthropic"
//! kind = "subscription"
//! tags = ["personal"]
//!
//!   [[account.profile]]
//!   harness = "claude-code"
//!   config_dir = "~/.claude-personal"
//! ```
//!
//! # Rules of the file
//!
//! - The file is personal: the loader refuses it inside a repository, where it would name
//!   somebody's accounts in a file that others read, and reads it in the home alone.
//! - `id` is the account's id, a UUID in its canonical spelling, and is required. It stays when
//!   the account is renamed, and Hive never writes it into the file: `hive check` prints a fresh id
//!   for an account without one, as for a project.
//! - `name` is the person's name for the account (`AccountName`), `provider` the provider's name,
//!   `kind` is `subscription` or `api`, and `tags` are names, each once. No id and no name stands
//!   twice in the file.
//! - Each `[[account.profile]]` names its harness and its configuration directory, `config_dir`:
//!   a folder written whole, or a folder below the person's folder written as `~/<names>`. A
//!   profile is of the node of the home in phase 1, so a profile that names a `node` is refused:
//!   profiles on other nodes come with B31, as does every other key that B31 adds, which is no
//!   key of this build. One harness and one folder stand once in the file as the file reads them,
//!   so that `~/.claude` and `~\.claude` are one folder, and a profile is of one account.
//!
//! # The key of a profile
//!
//! A source that sees a session and not its account, as a status line does, names the profile of
//! the session by its key (`ProfileKey`), which `hive setup claude` writes into the status line.
//! [`keys`] derives the key of each profile of the file the same way: the one function of
//! `hive-core`, `ProfileKey::derive`, over the node of the home, the harness and the folder as the
//! file system of the node resolves it. The caller gives the resolver, since this crate reads no
//! file system beyond the files of its kinds: the daemon gives the one by which it resolves the
//! folder of a session, which reads the folder through every link, junction and short name and
//! spells it by the rules of its system, as setup does. Only the folder that it resolves is used,
//! so a resolve step that does no lookup of a checkout suits as well. So two spellings of one
//! folder give one key, and a folder that does not resolve, as one that is not there, gives none.
//! Where two spellings of the file resolve to one folder, the first profile stands.

use std::path::{Path, PathBuf};

use hive_core::account::{Account, AccountFields, AccountKind, AccountName, ProviderName, Tag};
use hive_core::id::{AccountId, NodeId, ProfileKey};
use hive_core::name::{HarnessName, LandscapeName};
use hive_core::place::Folder;
use hive_core::placement::AccountRef;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};

mod using;

pub use using::{BetweenSubscriptions, Strategy, Using, WhenAllUsed};

/// The name of the accounts file in the home.
pub const ACCOUNTS_FILE: &str = "accounts.toml";

/// The kind of the accounts file.
#[derive(Clone, Copy, Debug, Default)]
pub struct AccountsKind;

impl Kind for AccountsKind {
    type Fields = AccountsFile;
    type Definition = Accounts;
    const NAME: &'static str = "accounts";
    const PERSONAL: bool = true;

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: &[Pattern {
                scope: Scope::Installation,
                glob: ACCOUNTS_FILE,
            }],
        }
    }

    fn make(&self, fields: AccountsFile, file: &FileOf<'_>) -> Result<Accounts, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut listed: Vec<Listed> = Vec::new();
        let mut folders: Vec<(HarnessName, ConfigDir)> = Vec::new();
        for (index, entry) in fields.accounts.into_iter().enumerate() {
            let at = Places::item("account", index);
            let Some(one) = listed_of(entry, &at, file, &mut folders, &mut problems) else {
                continue;
            };
            if listed
                .iter()
                .any(|other| other.account.id == one.account.id)
            {
                problems.push(file.problem(
                    &Places::key(&at, "id"),
                    Code::DuplicateId,
                    "each account has an id of its own, and an account above in the file has this one",
                ));
            } else if listed
                .iter()
                .any(|other| other.account.name == one.account.name)
            {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    "each account has a name of its own, and an account above in the file has this one",
                ));
            } else {
                listed.push(one);
            }
        }
        if problems.is_empty() {
            Ok(Accounts { listed })
        } else {
            Err(problems)
        }
    }
}

/// The accounts file as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountsFile {
    /// The accounts, in the person's order.
    #[serde(default, rename = "account")]
    pub accounts: Vec<AccountEntry>,
}

/// An account as the file writes it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountEntry {
    /// The account's id. Read as text, so that an account without one, or with another text, is
    /// told what to write.
    #[schemars(with = "AccountId")]
    pub id: Option<String>,
    /// The person's name for it.
    pub name: AccountName,
    /// The provider it is an account at.
    pub provider: ProviderName,
    /// A subscription or an API account.
    pub kind: AccountKind,
    /// The tags by which a project may use it.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// The profiles in which it is signed in.
    #[serde(default, rename = "profile")]
    pub profiles: Vec<ProfileEntry>,
}

/// A profile as the file writes it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileEntry {
    /// A node, by the name the person gives it. Refused in phase 1, where a profile is of the
    /// node of the home: profiles on other nodes come with B31. It is read so that the file says
    /// so, and it is no key of the schema yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub node: Option<LandscapeName>,
    /// The harness it is signed in for.
    pub harness: HarnessName,
    /// Its configuration directory: a folder written whole, or `~/<names>` below the person's
    /// folder.
    pub config_dir: String,
}

/// What the accounts file defines: the accounts in the person's order, each with its profiles.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Accounts {
    /// The accounts, in the order of the file.
    pub listed: Vec<Listed>,
}

/// One account of the file, with its profiles.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// The account, as Hive records it.
    pub account: Account,
    /// The profiles in which it is signed in, on the node of the home, in the order of the file.
    pub profiles: Vec<ListedProfile>,
}

/// A profile of an account on the node of the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ListedProfile {
    /// The harness it is signed in for.
    pub harness: HarnessName,
    /// Its configuration directory, as the file writes it.
    pub config_dir: ConfigDir,
}

/// The configuration directory of a profile, as the file writes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ConfigDir {
    /// A folder written whole.
    Whole(Folder),
    /// A folder below the person's folder, `~` with the names after it, which are none for `~`
    /// alone.
    Person(String),
}

impl ConfigDir {
    /// The configuration directory of a text, or `None` where it is no folder written whole and
    /// no folder below the person's: `~` alone, `~/` or `~\` and names, a text from the root
    /// (`/`), a share (`\\`) or a drive (`C:\`, `C:/`). Which of them a system reads as a folder
    /// is its own business, and the resolver says it: a folder that does not resolve has no key.
    pub fn of(text: &str) -> Option<Self> {
        if text == "~" {
            return Some(Self::Person(String::new()));
        }
        if let Some(below) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
            return (!below.is_empty()).then(|| Self::Person(below.to_owned()));
        }
        let bytes = text.as_bytes();
        let drive = bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\');
        if text.starts_with('/') || text.starts_with("\\\\") || drive {
            Folder::new(text).ok().map(Self::Whole)
        } else {
            None
        }
    }

    /// The folder that it names, for the person whose folder is `person`: `None` for a folder
    /// below the person's where no person's folder is known, or where the folder is no text.
    pub fn folder(&self, person: Option<&Path>) -> Option<Folder> {
        match self {
            Self::Whole(folder) => Some(folder.clone()),
            Self::Person(below) => {
                let mut folder = PathBuf::from(person?);
                if !below.is_empty() {
                    folder.push(below);
                }
                Folder::new(folder.to_str()?).ok()
            }
        }
    }
}

/// An account of the file made from its entry, with the problems of the entry, or `None` where it
/// has one. The folders of the profiles listed before it are given, so that one harness and one
/// folder stand once.
fn listed_of(
    entry: AccountEntry,
    at: &str,
    file: &FileOf<'_>,
    folders: &mut Vec<(HarnessName, ConfigDir)>,
    problems: &mut Vec<Problem>,
) -> Option<Listed> {
    let before = problems.len();
    let id = match entry.id.as_deref() {
        None => {
            problems.push(file.problem(
                at,
                Code::NoId,
                "an account names its id, `id = \"<id>\"`: `hive check` prints a fresh one to write",
            ));
            None
        }
        Some(text) => {
            let id = text.parse::<AccountId>().ok();
            if id.is_none() {
                problems.push(file.problem(
                    &Places::key(at, "id"),
                    Code::WrongValue,
                    "expected an account's id, a UUID of version 7 or 8 in its canonical spelling: `hive check` prints a fresh one to write",
                ));
            }
            id
        }
    };
    let mut tags: Vec<Tag> = Vec::new();
    for (index, tag) in entry.tags.into_iter().enumerate() {
        if tags.contains(&tag) {
            problems.push(file.problem(
                &Places::item(&Places::key(at, "tags"), index),
                Code::DuplicateName,
                "each tag of `tags` is written once",
            ));
        } else {
            tags.push(tag);
        }
    }
    tags.sort();
    let mut profiles = Vec::new();
    for (index, profile) in entry.profiles.into_iter().enumerate() {
        let at = Places::item(&Places::key(at, "profile"), index);
        if profile.node.is_some() {
            problems.push(file.problem(
                &Places::key(&at, "node"),
                Code::NotBuilt,
                "profiles on other nodes come with B31: a profile of this build is of the node of the home, and names no node",
            ));
            continue;
        }
        let Some(config_dir) = ConfigDir::of(&profile.config_dir) else {
            problems.push(file.problem(
                &Places::key(&at, "config_dir"),
                Code::WrongValue,
                "expected the configuration directory of the profile: a folder written whole, or `~/<names>` below the person's folder",
            ));
            continue;
        };
        // One folder once as the file reads it: `~/.claude` and `~\.claude` are one folder.
        let written = (profile.harness.clone(), config_dir.clone());
        if folders.contains(&written) {
            problems.push(file.problem(
                &Places::key(&at, "config_dir"),
                Code::DuplicateName,
                "a folder of a harness is the profile of one account, and stands once in the file",
            ));
            continue;
        }
        folders.push(written);
        profiles.push(ListedProfile {
            harness: profile.harness,
            config_dir,
        });
    }
    let id = id?;
    if problems.len() > before {
        return None;
    }
    let account = Account::new(AccountFields {
        id,
        name: entry.name,
        provider: entry.provider,
        kind: entry.kind,
        fingerprint: None,
        tags,
    })
    .ok()?;
    Some(Listed { account, profiles })
}

/// The accounts file of the home in a snapshot, or `None` where the home has none or it never
/// loaded. A file that no longer loads keeps its last good definition, as every file does.
pub fn of(snapshot: &Snapshot) -> Option<&Accounts> {
    snapshot
        .all::<AccountsKind>()
        .into_iter()
        .find(|one| matches!(one.origin, Origin::Root(Root::Home(_))))
        .map(|one| &one.definition)
}

/// The accounts of the home, in the person's order, as Hive records them: none where the home has
/// no accounts file.
pub fn accounts(snapshot: &Snapshot) -> Vec<Account> {
    of(snapshot)
        .map(|accounts| {
            accounts
                .listed
                .iter()
                .map(|listed| listed.account.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The key of each profile of the accounts of the home on the node `node`, with its account, in
/// the order of the file (the module doc, The key of a profile). `person` is the person's folder,
/// below which `~` names a folder, and `resolve` gives a folder as the file system of the node
/// resolves it, spelled by the rules of its system, or `None` where it does not resolve. A profile
/// whose folder does not resolve has no key. Where two profiles resolve to one folder of one
/// harness, the key is the first one's.
pub fn keys(
    snapshot: &Snapshot,
    node: NodeId,
    person: Option<&Path>,
    resolve: &dyn Fn(&Folder) -> Option<Folder>,
) -> Vec<(ProfileKey, AccountRef)> {
    let mut keys: Vec<(ProfileKey, AccountRef)> = Vec::new();
    let Some(accounts) = of(snapshot) else {
        return keys;
    };
    for listed in &accounts.listed {
        for profile in &listed.profiles {
            let Some(resolved) = profile
                .config_dir
                .folder(person)
                .and_then(|folder| resolve(&folder))
            else {
                continue;
            };
            let key = ProfileKey::derive(node, &profile.harness, &resolved);
            if keys.iter().all(|(known, _)| *known != key) {
                keys.push((
                    key,
                    AccountRef::Listed {
                        account: listed.account.id,
                    },
                ));
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::Memory;
    use crate::kind::Kinds;
    use crate::registry::load;

    const A: &str = "019af463-8f9b-7001-8203-040506070809";
    const B: &str = "019af463-8f9b-7002-8203-040506070809";
    const NODE: &str = "019af463-8f9b-7005-8203-040506070809";

    /// A snapshot of the home `home` that holds the accounts file `text`, and of the repository
    /// `app` that holds `in_repository` as its accounts file where it is given.
    fn loaded(text: &str, in_repository: Option<&str>) -> Snapshot {
        let memory = Memory::new();
        memory.write(&Path::new("home").join(ACCOUNTS_FILE), text.as_bytes());
        let mut roots = vec![Root::Home(PathBuf::from("home"))];
        if let Some(other) = in_repository {
            memory.write(
                &Path::new("app").join(".hive").join(ACCOUNTS_FILE),
                other.as_bytes(),
            );
            roots.push(Root::Repository(PathBuf::from("app")));
        }
        load(&Kinds::new().with(AccountsKind), &roots, &memory)
    }

    /// The line, the column and the code of each problem of a snapshot.
    type Said = Vec<(u32, u32, Code)>;

    /// The line, the column and the code of each problem.
    fn said(snapshot: &Snapshot) -> Said {
        snapshot
            .problems()
            .iter()
            .map(|problem| (problem.line, problem.column, problem.code))
            .collect()
    }

    /// An account of the tests with the id `id`, the name `name` and the lines `more` after them.
    fn account(id: &str, name: &str, more: &str) -> String {
        format!(
            "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n{more}"
        )
    }

    /// The text of a folder of the tests.
    fn folder(text: &str) -> Folder {
        Folder::new(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    /// The node of the tests.
    fn node() -> NodeId {
        NODE.parse().unwrap_or_else(|_| panic!("a node"))
    }

    /// An id of a text that is one. The text is not said where it is not one: an id of an account
    /// is not written to a log, in a test as outside one.
    fn id(text: &str) -> AccountId {
        text.parse()
            .unwrap_or_else(|_| panic!("an id of the tests"))
    }

    #[test]
    fn the_accounts_load_in_the_order_of_the_file_with_their_profiles() {
        let text = format!(
            "{}\n{}",
            account(
                B,
                "personal-max",
                "tags = [\"personal\", \"home\"]\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-personal\"\n\n  [[account.profile]]\n  harness = \"codex\"\n  config_dir = \"/home/dev/.codex\"\n"
            ),
            account(A, "work-max", ""),
        );
        let snapshot = loaded(&text, None);
        assert_eq!(said(&snapshot), []);
        let accounts = of(&snapshot).expect("the file loads");
        assert_eq!(accounts.listed.len(), 2);
        let first = &accounts.listed[0];
        assert_eq!(first.account.id, id(B), "the order of the file stands");
        assert_eq!(first.account.name.as_str(), "personal-max");
        assert_eq!(first.account.provider.as_str(), "anthropic");
        assert_eq!(first.account.kind, AccountKind::Subscription);
        assert_eq!(first.account.fingerprint, None);
        let tags: Vec<&str> = first.account.tags.iter().map(Tag::as_str).collect();
        assert_eq!(
            tags,
            ["home", "personal"],
            "the tags of a record are sorted"
        );
        assert_eq!(
            first.profiles,
            [
                ListedProfile {
                    harness: "claude-code"
                        .parse()
                        .unwrap_or_else(|_| panic!("a harness")),
                    config_dir: ConfigDir::Person(".claude-personal".to_owned()),
                },
                ListedProfile {
                    harness: "codex".parse().unwrap_or_else(|_| panic!("a harness")),
                    config_dir: ConfigDir::Whole(folder("/home/dev/.codex")),
                },
            ]
        );
        assert_eq!(accounts.listed[1].account.id, id(A));
        assert!(accounts.listed[1].profiles.is_empty());
        let records: Vec<AccountId> = super::accounts(&snapshot)
            .iter()
            .map(|account| account.id)
            .collect();
        assert_eq!(records, [id(B), id(A)]);
    }

    #[test]
    fn a_home_without_the_file_has_no_accounts_and_no_keys() {
        let memory = Memory::new();
        let snapshot = load(
            &Kinds::new().with(AccountsKind),
            &[Root::Home(PathBuf::from("home"))],
            &memory,
        );
        assert!(of(&snapshot).is_none());
        assert!(super::accounts(&snapshot).is_empty());
        assert!(
            keys(&snapshot, node(), Some(Path::new("/home/dev")), &|f| Some(
                f.clone()
            ))
            .is_empty()
        );
    }

    /// Each field that is wrong is said at its line, with its code, and its value is never
    /// repeated.
    #[test]
    fn each_field_that_is_wrong_is_said_at_its_place() {
        let profile = |lines: &str| format!("\n  [[account.profile]]\n{lines}");
        let cases: Vec<(String, Said)> = vec![
            (
                "[[account]]\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"api\"\n"
                    .to_owned(),
                vec![(1, 1, Code::NoId)],
            ),
            (
                account("secret-word", "personal-max", ""),
                vec![(2, 1, Code::WrongValue)],
            ),
            (
                account(A, "personal-max", "colour = \"secret-word\"\n"),
                vec![(6, 1, Code::UnknownKey)],
            ),
            (
                account(A, "personal-max", "").replace("subscription", "secret-word"),
                vec![(5, 8, Code::WrongValue)],
            ),
            (
                account(A, "personal-max", "tags = [\"a\", \"b\", \"a\"]\n"),
                vec![(6, 19, Code::DuplicateName)],
            ),
            (
                account(
                    A,
                    "personal-max",
                    &profile(
                        "  node = \"secret-word\"\n  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n",
                    ),
                ),
                vec![(8, 3, Code::NotBuilt)],
            ),
            (
                account(
                    A,
                    "personal-max",
                    &profile("  harness = \"claude-code\"\n  config_dir = \"secret-word\"\n"),
                ),
                vec![(9, 3, Code::WrongValue)],
            ),
            (
                account(
                    A,
                    "personal-max",
                    &profile("  harness = \"claude-code\"\n  config_dir = \"~/\"\n"),
                ),
                vec![(9, 3, Code::WrongValue)],
            ),
            (
                account(
                    A,
                    "personal-max",
                    &format!(
                        "{}{}",
                        profile("  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n"),
                        profile("  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n"),
                    ),
                ),
                vec![(13, 3, Code::DuplicateName)],
            ),
            (
                format!(
                    "{}{}",
                    account(
                        A,
                        "personal-max",
                        &profile("  harness = \"claude-code\"\n  config_dir = \"~/.claude\"\n"),
                    ),
                    account(
                        B,
                        "second-max",
                        &profile("  harness = \"claude-code\"\n  config_dir = '~\\.claude'\n"),
                    ),
                ),
                vec![(18, 3, Code::DuplicateName)],
            ),
            (
                format!(
                    "{}{}",
                    account(A, "personal-max", ""),
                    account(A, "second-max", "")
                ),
                vec![(7, 1, Code::DuplicateId)],
            ),
            (
                format!(
                    "{}{}",
                    account(A, "personal-max", ""),
                    account(B, "personal-max", "")
                ),
                vec![(8, 1, Code::DuplicateName)],
            ),
            (
                account(A, "personal-max", "").replace(
                    "[[account]]\n",
                    "order = [\"secret-word\"]\n\n[[account]]\n",
                ),
                vec![(1, 1, Code::UnknownKey)],
            ),
        ];
        for (text, expected) in cases {
            let snapshot = loaded(&text, None);
            assert_eq!(said(&snapshot), expected, "{text}");
            assert!(
                of(&snapshot).is_none(),
                "a file in error defines nothing: {text}"
            );
            for problem in snapshot.problems() {
                assert!(
                    !problem.message.contains("secret-word"),
                    "{}: {text}",
                    problem.message
                );
            }
        }
    }

    #[test]
    fn the_file_is_refused_inside_a_repository_and_read_in_the_home() {
        let text = account(A, "personal-max", "");
        let snapshot = loaded(&text, Some(&text));
        assert_eq!(
            snapshot
                .problems()
                .iter()
                .map(|problem| (problem.file.replace('\\', "/"), problem.code))
                .collect::<Vec<_>>(),
            [("app/.hive/accounts.toml".to_owned(), Code::PersonalFile)]
        );
        assert_eq!(
            super::accounts(&snapshot).len(),
            1,
            "the home's file is read"
        );
    }

    #[test]
    fn a_configuration_directory_is_written_whole_or_below_the_person_s_folder() {
        for (text, read) in [
            ("~", Some(ConfigDir::Person(String::new()))),
            ("~/.claude", Some(ConfigDir::Person(".claude".to_owned()))),
            ("~\\.claude", Some(ConfigDir::Person(".claude".to_owned()))),
            (
                "/home/dev/.claude",
                Some(ConfigDir::Whole(folder("/home/dev/.claude"))),
            ),
            (
                "C:\\Users\\dev\\.claude",
                Some(ConfigDir::Whole(folder("C:\\Users\\dev\\.claude"))),
            ),
            (
                "c:/Users/dev/.claude",
                Some(ConfigDir::Whole(folder("c:/Users/dev/.claude"))),
            ),
            (
                "\\\\server\\share\\.claude",
                Some(ConfigDir::Whole(folder("\\\\server\\share\\.claude"))),
            ),
            ("", None),
            ("~/", None),
            ("~dev/.claude", None),
            (".claude", None),
            ("C:.claude", None),
            ("\\.claude", None),
        ] {
            assert_eq!(ConfigDir::of(text), read, "{text}");
        }
        let person = Path::new("/home/dev");
        assert_eq!(
            ConfigDir::Person(".claude".to_owned()).folder(Some(person)),
            Some(folder(&person.join(".claude").display().to_string()))
        );
        assert_eq!(
            ConfigDir::Person(String::new()).folder(Some(person)),
            Some(folder(&person.display().to_string()))
        );
        assert_eq!(ConfigDir::Person(".claude".to_owned()).folder(None), None);
        assert_eq!(
            ConfigDir::Whole(folder("/srv/.claude")).folder(None),
            Some(folder("/srv/.claude"))
        );
    }

    /// The key of each profile is the one function of `hive-core` over the node, the harness and
    /// the folder as the resolver gives it, with its account; a folder that does not resolve, and
    /// one below the person's where no person's folder is known, give none; two profiles that
    /// resolve to one folder of one harness give the first one's key alone.
    #[test]
    fn the_key_of_each_profile_is_derived_from_the_resolved_folder() {
        let text = format!(
            "{}\n{}",
            account(
                A,
                "personal-max",
                "\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-personal\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"/gone\"\n"
            ),
            account(
                B,
                "work-max",
                "\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"/linked\"\n\n  [[account.profile]]\n  harness = \"codex\"\n  config_dir = \"/linked\"\n"
            ),
        );
        let snapshot = loaded(&text, None);
        assert_eq!(said(&snapshot), []);
        let person = Path::new("/home/dev");
        let personal = person.join(".claude-personal").display().to_string();
        let resolved = folder("/resolved/personal");
        let resolve = |given: &Folder| -> Option<Folder> {
            if given.as_str() == personal || given.as_str() == "/linked" {
                Some(resolved.clone())
            } else {
                None
            }
        };
        let claude: HarnessName = "claude-code"
            .parse()
            .unwrap_or_else(|_| panic!("a harness"));
        let codex: HarnessName = "codex".parse().unwrap_or_else(|_| panic!("a harness"));
        let listed = |account: &str| AccountRef::Listed {
            account: id(account),
        };
        assert_eq!(
            keys(&snapshot, node(), Some(person), &resolve),
            [
                (ProfileKey::derive(node(), &claude, &resolved), listed(A)),
                (ProfileKey::derive(node(), &codex, &resolved), listed(B)),
            ],
            "the folder that does not resolve has no key, and the second profile of one folder and one harness gives none"
        );
        assert_eq!(
            keys(&snapshot, node(), None, &resolve),
            [
                (ProfileKey::derive(node(), &claude, &resolved), listed(B)),
                (ProfileKey::derive(node(), &codex, &resolved), listed(B)),
            ],
            "without the person's folder, a folder below it has no key"
        );
        let other: NodeId = "019af463-8f9b-7006-8203-040506070809"
            .parse()
            .unwrap_or_else(|_| panic!("a node"));
        assert_ne!(
            keys(&snapshot, other, Some(person), &resolve)[0].0,
            keys(&snapshot, node(), Some(person), &resolve)[0].0,
            "the node is part of the key"
        );
    }
}
