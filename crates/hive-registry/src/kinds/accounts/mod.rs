//! The accounts file: `~/.hive/accounts.toml`, the person's list of accounts, the profiles in which
//! each is signed in, their order, and the rules for using them. Hive reads it, and writes the one key
//! `order` where the person gives a new order by a command ([`reordered`]).
//!
//! ```toml
//! order = ["personal-max", "api-work"]
//!
//! [use]
//! new_sessions_until = "90%"
//! rotate_at = "96%"
//! between_subscriptions = "ask"
//!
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
//!
//! [[account]]
//! id = "019af463-8f9b-7002-8203-040506070809"
//! name = "api-work"
//! provider = "anthropic"
//! kind = "api"
//! key = "vault:anthropic/work"
//! budget_per_day_usd = 60
//! ```
//!
//! # Rules of the file
//!
//! - The file is personal: the loader refuses it inside a repository, where it would name
//!   somebody's accounts in a file that others read, and reads it in the home alone.
//! - `order` names each account of the file once, in the order in which they are used. Without it
//!   the order of the file stands. A list that leaves an account out is refused, since every reader
//!   takes the place of an account in the list for its place in the order. It stands above the first
//!   `[[account]]`, since a key below one is a key of that account.
//! - `[use]` holds the rules for using them ([`Using`]), and each key that it leaves out has its
//!   default. `[use.provider.<name>]` holds what differs for one provider, which is that of an account
//!   of the file.
//! - `id` is the account's id, a UUID in its canonical spelling, and is required. It stays when
//!   the account is renamed, and Hive never writes it into the file: `hive check` prints a fresh id
//!   for an account without one, as for a project.
//! - `name` is the person's name for the account (`AccountName`), `provider` the provider's name,
//!   `kind` is `subscription` or `api`, and `tags` are names, each once. No id and no name stands
//!   twice in the file.
//! - `key` is the handle of the key of an API account, and never the key: a value that is no handle
//!   is refused and not repeated. A subscription has none, since its login stays where the harness
//!   put it. `budget_per_day_usd` is the most that a day on the account may cost.
//! - Each `[[account.profile]]` names its harness and its configuration directory, `config_dir`:
//!   a folder written whole, or a folder below the person's folder written as `~/<names>`. It is of
//!   the node of the home, or of the other node that `node` names; a profile of this node names
//!   none. One harness and one folder stand once for each node, as the file reads them, so that
//!   `~/.claude` and `~\.claude` are one folder, and a profile is of one account.
//!
//! # The key of a profile
//!
//! A source that sees a session and not its account, as a status line does, names the profile of
//! the session by its key (`ProfileKey`), which `hive setup claude` writes into the status line.
//! [`keys`] derives the key of each profile of the node of the home the same way: the one function of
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
use hive_core::cost::Money;
use hive_core::handle::Handle;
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
use crate::value::Amount;

mod order;
mod using;

pub use order::{NotReordered, Reordered, reordered};
use using::using_of;
pub use using::{BetweenSubscriptions, ProviderUse, Strategy, UseEntry, Using, WhenAllUsed};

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
        let mut folders: Vec<Written> = Vec::new();
        let providers: Vec<ProviderName> = (fields.accounts.iter())
            .map(|entry| entry.provider.clone())
            .collect();
        let using = using_of(
            fields.using.unwrap_or_default(),
            &providers,
            "use",
            file,
            &mut problems,
        );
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
        // An account with a problem of its own is not listed, and the order is not held against it.
        if problems.is_empty()
            && let Some(order) = fields.order
        {
            in_order(&mut listed, &order, file, &mut problems);
        }
        if problems.is_empty() {
            Ok(Accounts { listed, using })
        } else {
            Err(problems)
        }
    }
}

/// The accounts file as it is written.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountsFile {
    /// The names of the accounts in the person's order, each once. Without it the order of the file
    /// stands. It stands above the first `[[account]]`, since a key below one is a key of that account.
    #[schemars(extend("uniqueItems" = true))]
    pub order: Option<Vec<AccountName>>,
    /// The rules for using the accounts.
    #[serde(rename = "use")]
    pub using: Option<UseEntry>,
    /// The accounts, in the person's order where `order` gives no other.
    #[serde(default, rename = "account")]
    pub accounts: Vec<AccountEntry>,
}

/// An account as the file writes it.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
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
    /// The handle of the key of an API account, `vault:<names>`, and never the key. Read as text, so
    /// that a value that is no handle is said to be none.
    #[schemars(with = "Option<Handle>")]
    pub key: Option<String>,
    /// The most that a day on it may cost, in US dollars.
    pub budget_per_day_usd: Option<Amount>,
    /// The profiles in which it is signed in.
    #[serde(default, rename = "profile")]
    pub profiles: Vec<ProfileEntry>,
}

/// A profile as the file writes it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileEntry {
    /// Another node, by the name the person gives it. A profile without it is of the node of the
    /// home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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
    /// The accounts, in the person's order.
    pub listed: Vec<Listed>,
    /// The person's rules for using them.
    pub using: Using,
}

/// One account of the file, with its profiles.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// The account, as Hive records it.
    pub account: Account,
    /// The profiles in which it is signed in, on the node of the home, in the order of the file.
    pub profiles: Vec<ListedProfile>,
    /// The profiles in which it is signed in on other nodes, each with the name of its node, in the
    /// order of the file. Their folders lie there, and nothing here asks for them.
    pub elsewhere: Vec<(LandscapeName, ListedProfile)>,
    /// The handle of the key of an API account, where the file names one.
    pub key: Option<Handle>,
    /// The most that a day on it may cost, where the file says so.
    pub budget_per_day: Option<Money>,
}

/// A profile of an account on one node.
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

/// A profile that stands in the file: its node, where it names one, its harness and its folder.
type Written = (Option<LandscapeName>, HarnessName, ConfigDir);

/// Puts the accounts into the order that the file writes, which names each of them once.
fn in_order(
    listed: &mut [Listed],
    order: &[AccountName],
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) {
    for (index, name) in order.iter().enumerate() {
        let at = Places::item("order", index);
        if order[..index].contains(name) {
            problems.push(file.problem(
                &at,
                Code::DuplicateName,
                "an account stands once in `order`",
            ));
        } else if listed.iter().all(|one| one.account.name != *name) {
            problems.push(file.problem(
                &at,
                Code::WrongValue,
                "expected the `name` of an account of this file",
            ));
        }
    }
    let place = |one: &Listed| order.iter().position(|name| *name == one.account.name);
    if listed.iter().any(|one| place(one).is_none()) {
        problems.push(file.problem(
            "order",
            Code::WrongValue,
            "`order` names every account of the file: add those that are missing, at the end where they are to be used last",
        ));
    }
    listed.sort_by_key(place);
}

/// An account of the file made from its entry, with the problems of the entry, or `None` where it
/// has one. The folders of the profiles listed before it are given, so that one harness and one
/// folder stand once.
fn listed_of(
    entry: AccountEntry,
    at: &str,
    file: &FileOf<'_>,
    folders: &mut Vec<Written>,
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
    let key = entry.key.and_then(|text| {
        let at = Places::key(at, "key");
        if entry.kind == AccountKind::Subscription {
            problems.push(file.problem(
                &at,
                Code::WrongValue,
                "a subscription has no key: its login stays where the harness put it, and Hive starts the harness in its profile",
            ));
            return None;
        }
        match file.handle(&at, &text) {
            Ok(handle) => Some(handle),
            Err(problem) => {
                problems.push(problem);
                None
            }
        }
    });
    let budget_per_day = entry.budget_per_day_usd.and_then(|amount| {
        let money = amount.money().ok();
        if money.is_none() {
            problems.push(file.problem(
                &Places::key(at, "budget_per_day_usd"),
                Code::WrongValue,
                "expected an amount of US dollars, as 40, 0.3 or \"0.30\"",
            ));
        }
        money
    });
    let mut profiles = Vec::new();
    let mut elsewhere = Vec::new();
    for (index, profile) in entry.profiles.into_iter().enumerate() {
        let at = Places::item(&Places::key(at, "profile"), index);
        let Some(config_dir) = ConfigDir::of(&profile.config_dir) else {
            problems.push(file.problem(
                &Places::key(&at, "config_dir"),
                Code::WrongValue,
                "expected the configuration directory of the profile: a folder written whole, or `~/<names>` below the person's folder",
            ));
            continue;
        };
        // One folder once as the file reads it: `~/.claude` and `~\.claude` are one folder.
        let written = (
            profile.node.clone(),
            profile.harness.clone(),
            config_dir.clone(),
        );
        if folders.contains(&written) {
            problems.push(file.problem(
                &Places::key(&at, "config_dir"),
                Code::DuplicateName,
                "a folder of a harness on a node is the profile of one account, and stands once in the file",
            ));
            continue;
        }
        folders.push(written);
        let listed = ListedProfile {
            harness: profile.harness,
            config_dir,
        };
        match profile.node {
            Some(node) => elsewhere.push((node, listed)),
            None => profiles.push(listed),
        }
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
    Some(Listed {
        account,
        profiles,
        elsewhere,
        key,
        budget_per_day,
    })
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
    use hive_core::account::Share;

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

    /// The whole file: the order that it writes, the rules for using the accounts, a profile on
    /// another node, which has no key here, an API account with the handle of its key, and a budget.
    #[test]
    fn the_order_the_rules_and_the_settings_of_each_account_load() {
        let text = format!(
            "order = [\"work-api\", \"personal-max\"]\n\n[use]\nstrategy = \"most-headroom\"\nnew_sessions_until = \"85%\"\nrotate_at = \"100%\"\nbetween_subscriptions = \"never\"\nwhen_all_used = \"ask\"\n\n[use.provider.rival]\nbetween_subscriptions = \"auto\"\n\n{}\n{}",
            account(
                A,
                "personal-max",
                "\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"/kept\"\n\n  [[account.profile]]\n  node = \"laptop\"\n  harness = \"claude-code\"\n  config_dir = \"/kept\"\n"
            ),
            account(
                B,
                "work-api",
                "key = \"vault:maker/work\"\nbudget_per_day_usd = 60\n"
            )
            .replace("subscription", "api")
            .replace("anthropic", "rival"),
        );
        let snapshot = loaded(&text, None);
        assert_eq!(said(&snapshot), []);
        let read = of(&snapshot).expect("the file loads");
        let [api, personal] = &read.listed[..] else {
            panic!("two accounts");
        };
        assert_eq!(api.account.id, id(B), "the order that the file writes");
        assert_eq!(
            api.key.as_ref().map(Handle::as_str),
            Some("vault:maker/work")
        );
        assert_eq!(api.budget_per_day, Money::from_micros(60_000_000).ok());
        assert_eq!(personal.profiles.len(), 1);
        assert_eq!(personal.elsewhere.len(), 1);
        assert_eq!(personal.elsewhere[0].0.as_str(), "laptop");
        let keys = keys(&snapshot, node(), None, &|folder| Some(folder.clone()));
        assert_eq!(keys.len(), 1, "a profile of another node has no key here");

        let provider = |name: &str| name.parse().unwrap_or_else(|_| panic!("a provider"));
        assert_eq!(
            read.using,
            Using {
                strategy: Strategy::MostHeadroom,
                new_sessions_until: Share::at_most_whole(850_000),
                rotate_at: Share::WHOLE,
                between: BetweenSubscriptions::Never,
                between_at: [(provider("rival"), BetweenSubscriptions::Auto)].into(),
                when_all_used: WhenAllUsed::Ask,
            }
        );
        // A file that writes no rule has the defaults, the question before a move among them.
        let snapshot = loaded(&account(A, "personal-max", ""), None);
        let using = &of(&snapshot).expect("the file loads").using;
        assert_eq!(*using, Using::default());
        assert_eq!(
            using.between(&provider("anthropic")),
            BetweenSubscriptions::Ask
        );
        assert_eq!(using.new_sessions_until, Share::at_most_whole(900_000));
        assert_eq!(using.rotate_at, Share::at_most_whole(960_000));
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
                account(A, "personal-max", "key = \"vault:maker/work\"\n"),
                vec![(6, 1, Code::WrongValue)],
            ),
            (
                account(A, "personal-max", "key = \"secret-word\"\n")
                    .replace("subscription", "api"),
                vec![(6, 1, Code::NotAHandle)],
            ),
            (
                account(A, "personal-max", "budget_per_day_usd = \"secret-word\"\n"),
                vec![(6, 22, Code::WrongValue)],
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
                format!(
                    "order = [\"secret-word\"]\n{}",
                    account(A, "personal-max", "")
                ),
                vec![(1, 10, Code::WrongValue), (1, 1, Code::WrongValue)],
            ),
            (
                format!(
                    "order = [\"personal-max\", \"personal-max\"]\n{}",
                    account(A, "personal-max", "")
                ),
                vec![(1, 26, Code::DuplicateName)],
            ),
            (
                format!(
                    "[use]\nrotate_at = \"secret-word\"\n{}",
                    account(A, "a", "")
                ),
                vec![(2, 1, Code::WrongValue)],
            ),
            (
                "[use]\nstrategy = \"secret-word\"\n".to_owned(),
                vec![(2, 12, Code::WrongValue)],
            ),
            (
                "[use]\nnew_sessions_until = \"97%\"\n".to_owned(),
                vec![(2, 1, Code::WrongValue)],
            ),
            (
                "[use]\nrotate_at = \"80%\"\n".to_owned(),
                vec![(2, 1, Code::WrongValue)],
            ),
            (
                format!(
                    "[use.provider.secret-word]\nbetween_subscriptions = \"never\"\n{}",
                    account(A, "personal-max", "")
                ),
                vec![(1, 15, Code::WrongValue)],
            ),
            // One folder of one harness twice on another node.
            (
                account(
                    A,
                    "personal-max",
                    &format!(
                        "{}{}",
                        profile(
                            "  node = \"laptop\"\n  harness = \"claude-code\"\n  config_dir = \"/kept\"\n"
                        ),
                        profile(
                            "  node = \"laptop\"\n  harness = \"claude-code\"\n  config_dir = \"/kept\"\n"
                        ),
                    ),
                ),
                vec![(15, 3, Code::DuplicateName)],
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

    /// A share is written as a text from `1%` to `100%`. Every other value is refused at its line with what
    /// one looks like, whatever its type, and both shares may be the same.
    #[test]
    fn a_share_that_is_none_is_told_what_one_looks_like() {
        for value in [
            "\"0%\"", "\"101%\"", "\"90\"", "\"05%\"", "\"\"", "90", "0.9", "true",
        ] {
            for key in ["new_sessions_until", "rotate_at"] {
                let snapshot = loaded(&format!("[use]\n{key} = {value}\n"), None);
                let said: Vec<_> = (snapshot.problems().iter())
                    .map(|problem| (problem.line, problem.code, problem.message.as_str()))
                    .collect();
                let expected = "expected a share of a window from `1%` to `100%`, as `90%`";
                assert_eq!(said, [(2, Code::WrongValue, expected)], "{key} = {value}");
            }
        }
        for same in ["1%", "9%", "10%", "95%", "100%"] {
            let text = format!("[use]\nnew_sessions_until = \"{same}\"\nrotate_at = \"{same}\"\n");
            let snapshot = loaded(&text, None);
            assert_eq!(said(&snapshot), [], "{same}");
            let using = &of(&snapshot).expect("the file loads").using;
            assert_eq!(using.new_sessions_until, using.rotate_at, "{same}");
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
