//! The key of an account that pays by one: what has to stand before a launch on it is recorded, and the way of the
//! key out of the vault right before the harness starts.
//!
//! **Whose word it is.** A session gets a key where each of these says so, and nothing else brings one:
//!
//! - the accounts file of the home, which names the handle of the key for the account (`key`). A file of a
//!   repository names no account;
//! - the record of that handle in the vault: its delivery is `environment`, and its scope covers the node, the
//!   project and the role. The project is one that the home keeps, by the folder that its own file lists
//!   ([`seal::grants`]), so a repository claims no key with a file of its own, and the lists of the project files
//!   take away and give nothing;
//! - the value itself, which begins as a key of the provider does ([`BEGINS`]). The handle of another secret, put
//!   there by a slip, is sent to nobody.
//!
//! **Before the launch is recorded** ([`First::may_pay`]) the book of the vault is asked, which holds no value, on the
//! thread of the request. So is what the settings of the workspace would do with the session's requests
//! ([`keeps_the_way`]), since the control refuses that as the session starts, and whether Hive could count what the
//! session costs ([`is_counted_on`]).
//!
//! **Right before the start** ([`First::key_of`]) the vault is opened with the store of the person, which never asks them
//! here. A launch gets a key only where it was placed as one that pays, under a budget of that account, since the accounts
//! file may have changed meanwhile, and whether Hive could count is asked once more. The use is in the log before the value is given, and so is a refusal by
//! the scope. The value moves from the memory of the vault into the one that the control holds, and no copy of it stays
//! behind.
//!
//! No refusal and no error here holds a value: they name the account and the handle.

use std::io;
use std::path::Path;

use hive_claude::launch::control::{account, settings};
use hive_claude::launch::env::{API_KEY, KeyValue};
use hive_claude::launch::profile::keeps_the_way;
use hive_core::event::secret::{Delivery, DenyReason};
use hive_core::handle::{Handle, Reach};
use hive_core::id::{AccountId, NodeId, ProjectId};
use hive_core::place::{Folder, Spelling, System};
use hive_core::placement::AccountRef;
use hive_registry::file::Root;
use hive_registry::kinds::accounts;
use hive_registry::registry::{Origin, Snapshot};
use hive_registry::tree::line::{NotKnown, Work};
use hive_registry::tree::seal;
use hive_vault::deliver::{Ask, VariableName};
use hive_vault::handles::Record;
use hive_vault::scope::{Line, Step, Tree, UseOf, allows};
use hive_vault::vault::Vault;

use super::{First, listed, lock, named, not};
use crate::daemon::defined::{OfFiles, folder_there};
use crate::daemon::launched::conversation;
use crate::daemon::launched::keys::{KeyOf, Records};
use crate::vault::{By, NotOpened, delivered_by, said, standing};

/// The project file of a checkout, in its folder `.hive`.
const PROJECT_FILE: &str = "project.toml";

/// The provider whose key Claude Code takes in its variable.
const PROVIDER: &str = "anthropic";

/// How each key of that provider begins (`docs/concepts/sanitizer.md`).
const BEGINS: &str = "sk-ant-";

/// Why no session starts on the account `name`, which pays by a key, as it follows that name in a list of accounts that the
/// order passed over.
fn behind(name: &str, why: &io::Error) -> String {
    let why = why.to_string();
    let why = why.trim_end_matches('.');
    let of_it = why.strip_prefix(&format!("The account {name} "));
    of_it.map_or_else(
        || format!("pays by an API key, and no session gets it here. {why}"),
        str::to_owned,
    )
}

/// Opens the vault of the home, or says that it has none.
pub(super) type Opens = Box<dyn Fn(By) -> Result<Option<Vault>, NotOpened> + Send + Sync>;

/// What opens the vault of the home of `files`, with the store of the person where a value is read.
pub(super) fn of_the_home(files: &OfFiles) -> Opens {
    let home = files.home().to_owned();
    Box::new(move |by| standing(&home, by))
}

/// The handle that the accounts file names for the key of an account that pays by one. It asks no disk.
///
/// # Errors
///
/// Where the account is one of another provider, or names no key.
pub(super) fn handle_of(of: &accounts::Listed) -> io::Result<&Handle> {
    let name = &of.account.name;
    if of.account.provider.as_str() != PROVIDER {
        return not(format!(
            "The account {name} pays by an API key of the provider {}, and Hive launches Claude Code with a key of {PROVIDER} alone.",
            of.account.provider
        ));
    }
    of.key.as_ref().map_or_else(
        || {
            not(format!(
                "The account {name} pays by an API key, and the accounts file names none for it. Write key = \"vault:...\" in its block, above its [[account.profile]], with the handle under which you stored the key with hive secrets add."
            ))
        },
        Ok,
    )
}

/// The handle of the account `of`, which pays by a key, with what the book of the vault of `node` holds of it, as far as a
/// session of each project needs it. `vault` opens the vault for the book, which reads no value.
///
/// # Errors
///
/// Why no session gets that key, whatever its project is.
fn in_the_book<'a>(
    of: &'a accounts::Listed,
    node: NodeId,
    vault: &Opens,
) -> io::Result<(&'a Handle, Record)> {
    let (name, handle) = (of.account.name.as_str(), handle_of(of)?);
    let vault = vault(By::Book);
    let vault = vault.or_else(|why| not(closed(name, handle, Some(&why.to_string()))))?;
    let record = vault.map(|vault| vault.record(handle)).transpose();
    let record = record.or_else(|why| not(closed(name, handle, Some(&said(&why)))))?;
    let Some(record) = record.flatten() else {
        return not(closed(name, handle, None));
    };
    if record.delivery != Delivery::Environment {
        return not(format!(
            "The account {name} pays by an API key, and its handle {of} has the delivery {}, where a session gets its key by environment. Take it out with hive secrets remove {of} and store the key again with --delivery environment.",
            delivered_by(record.delivery),
            of = handle.as_str()
        ));
    }
    // A session that Hive launches has no role.
    let refuses = if record.node != node || !record.scope.nodes.covers(&node) {
        Some(DenyReason::Node {})
    } else if !matches!(record.scope.roles, Reach::Every {}) {
        Some(DenyReason::Role {})
    } else {
        None
    };
    refuses.map_or_else(
        || Ok((handle, record)),
        |reason| not(denied(name, handle, &reason)),
    )
}

/// Why no session gets the key of the account `of`, which pays by one, on this node, whatever its project is, in words that
/// follow the name of the account. It asks the book of the vault of the home, which holds no value. Whether the key
/// reaches a project, only a launch there says ([`First::gets_no_key`]).
pub fn no_key(files: &OfFiles, of: &accounts::Listed) -> Option<String> {
    in_no_project(of, files.node(), &of_the_home(files))
}

/// What [`no_key`] says, by the vault that `vault` opens.
pub(super) fn in_no_project(of: &accounts::Listed, node: NodeId, vault: &Opens) -> Option<String> {
    let why = in_the_book(of, node, vault).err()?;
    Some(behind(of.account.name.as_str(), &why))
}

/// The checkout in which a folder lies, as the snapshot spells it, or as the disk does where the snapshot does not hold
/// it. `folder` is a folder as the file system resolves it.
fn checkout(snapshot: &Snapshot, folder: &Folder) -> Option<Origin> {
    let here = System::here();
    let holds_a_file = |at: &Spelling| {
        let root = Root::Repository(at.text().into());
        // One that cannot be asked for may be there, and then the line of the project is not known.
        !matches!(
            std::fs::symlink_metadata(root.folder().join(PROJECT_FILE)),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    let above = Spelling::of(here, folder).ancestors();
    let at = above.into_iter().find(holds_a_file)?;
    let is_it = |folder: Option<Folder>| {
        folder.is_some_and(|folder| Spelling::of(here, &folder).key() == at.key())
    };
    let roots = || {
        let roots = snapshot.roots().iter();
        roots.filter_map(|root| match root {
            Root::Repository(path) => Some((root, path)),
            Root::Home(_) | Root::Kept { .. } => None,
        })
    };
    let spelled = |path: &Path| path.to_str().and_then(|path| Folder::new(path).ok());
    let known = (roots().find(|(_, path)| is_it(spelled(path))))
        .or_else(|| roots().find(|(_, path)| is_it(folder_there(path))));
    let root = known.map(|(root, _)| root.clone());
    Some(Origin::Root(
        root.unwrap_or_else(|| Root::Repository(at.text().into())),
    ))
}

/// The line of `project` for work in `folder`, as the vault walks it.
fn line(snapshot: &Snapshot, project: ProjectId, folder: &Folder) -> io::Result<Line> {
    let checkout = checkout(snapshot, folder);
    let work = Work {
        folder,
        checkout: checkout.as_ref(),
    };
    let grants = seal::grants(snapshot, project, work).or_else(|why| {
        // A folder that the home names by a link, with `~` or with a node is compared by its text and counts for nothing.
        let helps = match why {
            NotKnown::NotListed => format!(
                " Name it there in full, as path = '{}', without ~, a node or a link.",
                folder.as_str()
            ),
            // The file of the home alone would not do: with one of the checkout beside it the launch is refused.
            NotKnown::NotKept => format!(
                " That file names the folder in full, in a [[workspace]] with path = '{}'. A project is kept in the home or in its repositories and never in both, so what .hive/project.toml of the checkout says goes into that file, and the file of the checkout goes. Once that is committed, whoever else uses it has it no more.",
                folder.as_str()
            ),
            _ => String::new(),
        };
        not(format!(
            "Hive gives no key to a session of {}, since {why}.{helps}",
            named(snapshot, project)
        ))
    })?;
    let steps = grants.handle_line().into_iter().map(|step| Step {
        project: step.project,
        sealed: step.sealed,
        limit: step.limit,
    });
    Ok(Line(steps.collect()))
}

/// Why the vault refuses a handle to a launch, and what helps.
fn denied(name: &str, handle: &Handle, reason: &DenyReason) -> String {
    let handle = handle.as_str();
    let why = match reason {
        DenyReason::Unknown {} => {
            return format!(
                "The account {name} pays by an API key, and the vault of this node holds no handle {handle}, which the accounts file names for it. Store the key with hive secrets add {handle} --delivery environment and the scope of the projects that may use it."
            );
        }
        DenyReason::Project {} => {
            "its scope does not cover the project of this session, or a project file above the folder does not let it through"
        }
        DenyReason::Role {} => "its scope names roles, and this session has none of them",
        DenyReason::Node {} => "it is held for another node, or its scope does not cover this one",
        DenyReason::Person { .. } | DenyReason::GrantRevoked {} | DenyReason::GrantUnnamed {} => {
            "nobody may use it so"
        }
    };
    format!(
        "The account {name} pays by an API key, and the vault does not give its handle {handle} to this session: {why}. hive secrets shows the scope, and hive secrets scope {handle} sets another one."
    )
}

/// Whether Hive could count what a session on `profile` costs, a profile of the account `name`, which pays by a key. It
/// counts the requests of a session that it launched from the transcript alone, and reads that by the rule of the
/// import, which this asks as well. What is not counted would leave the budget of the day as it was, for each launch.
///
/// # Errors
///
/// Why not, in words for the person.
fn is_counted_on(name: &str, profile: &Path) -> io::Result<()> {
    uncounted(profile).map_or(Ok(()), |why| {
        not(format!("The account {name} pays by an API key. {why}"))
    })
}

/// Why Hive could not count what a session on `profile` costs, with what helps, or `None` where it could. The command
/// line says it before it asks (`cli/steer/brought.rs`).
pub fn uncounted(profile: &Path) -> Option<String> {
    let why = conversation::refused(profile)?;
    Some(format!(
        "Hive could not count what a session costs there, so no budget would hold it. It counts by the conversations in {}, and does not read them, since {why}. It reads them once that folder and each one above it are yours and no other user may write into them.",
        conversation::transcripts(profile).display()
    ))
}

/// Why a launch gets no key from a vault that is not there or does not open.
fn closed(name: &str, handle: &Handle, why: Option<&str>) -> String {
    match why {
        Some(why) => format!(
            "The account {name} pays by an API key, and the vault does not give its handle {}: {why}.",
            handle.as_str()
        ),
        None => denied(name, handle, &DenyReason::Unknown {}),
    }
}

impl First {
    /// Why no session of `project` in `folder` starts on the account `of`, which pays by a key, with its profile
    /// `profile`, in words that follow the name of the account, or `None` where one may.
    pub(super) fn gets_no_key(
        &self,
        snapshot: &Snapshot,
        of: &accounts::Listed,
        on: (ProjectId, &Folder),
        profile: &Path,
    ) -> Option<String> {
        let may = self.may_pay(snapshot, of, on, profile);
        may.err().map(|why| behind(of.account.name.as_str(), &why))
    }

    /// Whether a session on the account `of`, which pays by a key, could get that key in `folder`, a folder of `project`,
    /// on `profile`, by the book of the vault, which holds no value.
    ///
    /// # Errors
    ///
    /// Why not, in words for the person.
    fn may_pay(
        &self,
        snapshot: &Snapshot,
        of: &accounts::Listed,
        (project, folder): (ProjectId, &Folder),
        profile: &Path,
    ) -> io::Result<()> {
        let name = of.account.name.as_str();
        handle_of(of)?;
        let used = UseOf {
            node: self.files.node(),
            tree: Tree::default(),
            line: line(snapshot, project, folder)?,
            role: None,
            actor: None,
        };
        let (handle, record) = in_the_book(of, self.files.node(), &self.vault)?;
        if let Err(reason) = allows(handle, &record.node, &record.scope, &used) {
            return not(denied(name, handle, &reason));
        }
        let keeps = settings(profile, Path::new(folder.as_str())).and_then(|it| keeps_the_way(&it));
        keeps.or_else(|refused| not(format!("The session cannot start there: {refused}.")))?;
        is_counted_on(name, profile)
    }

    /// The account of this id in the files by which a launch goes.
    fn that_pays(
        snapshot: &Snapshot,
        account: Option<&AccountRef>,
    ) -> io::Result<accounts::Listed> {
        let id: AccountId = match account {
            Some(AccountRef::Listed { account }) => *account,
            _ => return not("The launch names no account of the list that pays by an API key."),
        };
        listed(snapshot, id).cloned()
    }

    /// The key of the account of a launch, out of the vault, once `records` has its use.
    ///
    /// # Errors
    ///
    /// Why there is none, in words that hold no part of a key.
    pub(super) fn key_of(&self, of: KeyOf<'_>, records: &Records<'_>) -> io::Result<KeyValue> {
        let launch = of.launch;
        let snapshot = self.snapshot();
        let payer = Self::that_pays(&snapshot, account(&launch.placement))?;
        let (name, handle) = (payer.account.name.as_str(), handle_of(&payer)?);
        if !lock(&self.paying).remove(&launch.session) || launch.cap.is_none() {
            return not(format!(
                "The account {name} pays by an API key, and no budget of that account held this session as it was placed, so it gets no key. Launch it again."
            ));
        }
        is_counted_on(name, &launch.profile)?;
        let folder = folder_there(&launch.workspace);
        let project = self.folder(&snapshot, launch.placement.workspace());
        let (Some(folder), Some((project, _))) = (folder, project) else {
            return not(
                "No project file on this node declares the folder of this session any more.",
            );
        };
        let used = UseOf {
            node: self.files.node(),
            tree: Tree {
                run: Some(of.run),
                agent: Some(of.agent),
                session: Some(launch.session),
            },
            line: line(&snapshot, project, &folder)?,
            role: launch.role.clone(),
            actor: None,
        };
        let vault = (self.vault)(By::Helper);
        let vault = vault.or_else(|why| not(closed(name, handle, Some(&why.to_string()))))?;
        let Some(vault) = vault else {
            return not(closed(name, handle, None));
        };
        let variable = VariableName::try_from(API_KEY.to_owned());
        let variable = variable.or_else(|why| not(why.to_string()))?;
        let asked = Ask {
            handle: handle.clone(),
            variable,
        };
        let given = vault.environment(&used, &[asked]);
        let given = given.or_else(|why| not(closed(name, handle, Some(&said(&why)))))?;
        let mut given = given.after(records)?.unwrap_or_default();
        if let Some((_, reason)) = given.refused.pop() {
            return not(denied(name, handle, &reason));
        }
        let keys = given.hand(|_, text| (text.starts_with(BEGINS), KeyValue::new(text)));
        match keys.into_iter().next() {
            Some((true, key)) => Ok(key),
            Some((false, _)) => not(format!(
                "The account {name} pays by an API key, and what the vault holds under {} is no key of {PROVIDER}, which begins with {BEGINS}. It was given to nobody.",
                handle.as_str()
            )),
            None => not(format!(
                "The account {name} pays by an API key, and the vault gave no value under {}, so no session starts.",
                handle.as_str()
            )),
        }
    }
}
