//! Accounts, profiles and limits (`docs/concepts/account.md`).
//!
//! An account is the identity that pays: a subscription with limits, or an API key with a price
//! per token. A profile is one account as it is signed in on one node for one harness. A limit is
//! a usage window that a provider imposes on an account, observed and never computed.
//!
//! [`Account`] and [`Profile`] are what Hive records about an account and about where it is signed
//! in. The person's accounts file has a type of its own, which holds each of them beside the
//! person's settings for it: the handle of an API key, a budget, the configuration directory of a
//! profile. That file and its type belong to block B31, so the settings stay out of these records.
//!
//! Hive never holds a login. No field of these types holds a token, a key or a password, and none
//! can: a profile is signed in by the person with the vendor's own login, and the login stays
//! where the vendor put it. An API key is named by a handle in the person's accounts file and
//! stays there (principle 10 of `docs/architecture.md`). Hive tells accounts apart by a
//! fingerprint of 16 hexadecimal digits derived from the provider and the organisation id, never
//! from a token, by the one function [`AccountFingerprint::derive`].
//!
//! An event of a source that sees a session and not its account names the profile by a key, the
//! [`ProfileKey`](crate::id::ProfileKey): 16 hexadecimal digits derived from the node, the harness
//! and the configuration directory by the one function
//! [`ProfileKey::derive`](crate::id::ProfileKey::derive). The folder itself stays in the person's
//! accounts file, and the reader of that file derives the same key to say which account a profile
//! holds.

use core::fmt;
use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::checked_by;
use crate::id::{AccountFingerprint, AccountId, NodeId};
use crate::name::{HarnessName, define_name};
use crate::placement::{AccountRef, AccountSource, PlacementFields};
use crate::spine::{Generation, Session};

mod fingerprint;
mod limit;
mod profile;

pub use limit::{Limit, LimitReading, LimitWindow, Share};

define_name! {
    /// The name the person gives an account in their list, such as `personal-max`. It is a label:
    /// the account keeps its id when it is renamed.
    AccountName
}

define_name! {
    /// The name of a model provider, such as `anthropic`.
    ProviderName
}

define_name! {
    /// A free label on a Hive object, such as `work` on an account. A project narrows the accounts
    /// it may use by tag, so that a file in a repository names a tag and never an account.
    Tag
}

checked_by! {
    /// An account in the person's list: the identity that pays.
    ///
    /// Its tags are listed once each, in the order of the alphabet. It holds no login, as the
    /// module says. It is what Hive records about an account, and the type of the accounts file
    /// holds it beside the person's settings for it. It is not a projection of events: what the
    /// events leave about an account is its latest limit reading per window, kept beside it.
    /// Serialised as its fields,
    /// `{"id":"<id>","name":"personal-max","provider":"anthropic","kind":"subscription","fingerprint":"3f9a0c12b7e4d561","tags":["personal"]}`.
    Account(AccountFields) = "AccountFields", AccountError
}

/// The fields of an account, as they are written. [`Account::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AccountFields {
    /// The account's id. It is what refers to the account for good.
    pub id: AccountId,
    /// The person's name for it.
    pub name: AccountName,
    /// The provider it is an account at.
    pub provider: ProviderName,
    /// A subscription or an API account.
    pub kind: AccountKind,
    /// The fingerprint, once a harness has reported the account, or `None` before.
    pub fingerprint: Option<AccountFingerprint>,
    /// The tags by which a project may use it.
    pub tags: Vec<Tag>,
}

impl AccountFields {
    /// The rule of an account: its tags have one spelling.
    fn check(&self) -> Result<(), AccountError> {
        if self.tags.windows(2).all(|pair| pair[0] < pair[1]) {
            Ok(())
        } else {
            Err(AccountError::Tags)
        }
    }
}

/// How an account is metered.
///
/// Serialised as `"subscription"` or `"api"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// A subscription with limits: usage windows that the provider enforces.
    Subscription,
    /// An API key with a price per token, and no window. A budget is its ceiling.
    Api,
}

/// One account as it is signed in on one node for one harness.
///
/// The three name it, so that one account has one profile on a node for a harness. Where its
/// configuration lies on the node is the node's own business, kept in the person's accounts file
/// beside the profile and never in it. Like an account, it is what Hive records. Serialised as
/// `{"account":"<id>","node":"<id>","harness":"claude-code"}`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// The account signed in.
    pub account: AccountId,
    /// The node it is signed in on.
    pub node: NodeId,
    /// The harness it is signed in for.
    pub harness: HarnessName,
}

/// Checks the person's accounts together: no id, name or fingerprint twice, so that each of them
/// names one account.
pub fn check_accounts(accounts: &[Account]) -> Result<(), AccountError> {
    let (mut ids, mut names, mut prints) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for account in accounts {
        if !ids.insert(account.id) {
            return Err(AccountError::Duplicate);
        }
        if !names.insert(&account.name) {
            return Err(AccountError::DuplicateName);
        }
        if account
            .fingerprint
            .as_ref()
            .is_some_and(|f| !prints.insert(f))
        {
            return Err(AccountError::DuplicateFingerprint);
        }
    }
    Ok(())
}

/// Checks profiles against the accounts: each profile once, and each of a listed account.
pub fn check_profiles(profiles: &[Profile], accounts: &[Account]) -> Result<(), AccountError> {
    let mut seen = BTreeSet::new();
    if !profiles.iter().all(|profile| seen.insert(profile)) {
        return Err(AccountError::Duplicate);
    }
    let listed: BTreeSet<_> = accounts.iter().map(|account| account.id).collect();
    if profiles
        .iter()
        .all(|profile| listed.contains(&profile.account))
    {
        Ok(())
    } else {
        Err(AccountError::NotListed)
    }
}

/// Checks that a session which kept the account of the generation before runs on that account.
///
/// A listed account and a fingerprint are the same account when the listed account has that
/// fingerprint. An account that is not known yet on either session proves nothing and passes, and
/// so does a listed account whose fingerprint the list does not have yet, against a fingerprint:
/// that is the first day of an account, when a harness reports the fingerprint before the list
/// has it. A first session that says it kept is refused when it is built (`SpineError::KeptOnFirst`),
/// so it never reaches this check.
pub fn check_kept(sessions: &[Session], accounts: &[Account]) -> Result<(), AccountError> {
    for session in sessions {
        let PlacementFields::Chosen {
            account, reason, ..
        } = &*session.placement
        else {
            continue;
        };
        if reason.account != Some(AccountSource::Kept {}) {
            continue;
        }
        let before = session
            .generation
            .get()
            .checked_sub(1)
            .and_then(Generation::new);
        // A session is refused where it kept on the first generation, so there is one before.
        let Some(before) = before else { continue };
        let earlier = sessions
            .iter()
            .find(|other| other.agent == session.agent && other.generation == before);
        let Some(earlier) = earlier else { continue };
        let earlier_account = match &*earlier.placement {
            PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
                account
            }
        };
        if let (Some(kept), Some(was)) = (account, earlier_account)
            && same_account(kept, was, accounts) == Some(false)
        {
            return Err(AccountError::KeptChanged);
        }
    }
    Ok(())
}

/// Whether two references name one account, or `None` where that is not known yet: a listed
/// account whose fingerprint the list does not have, against a fingerprint.
fn same_account(a: &AccountRef, b: &AccountRef, accounts: &[Account]) -> Option<bool> {
    let print_of = |id: &AccountId| {
        let account = accounts.iter().find(|account| account.id == *id);
        account.and_then(|account| account.fingerprint.as_ref())
    };
    match (a, b) {
        (AccountRef::Listed { account }, AccountRef::Fingerprint { fingerprint })
        | (AccountRef::Fingerprint { fingerprint }, AccountRef::Listed { account }) => {
            print_of(account).map(|print| print == fingerprint)
        }
        _ => Some(a == b),
    }
}

/// A rule of accounts, profiles or limits that a value breaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccountError {
    /// Tags out of the order of the alphabet, or one tag twice.
    Tags,
    /// The same account or profile twice.
    Duplicate,
    /// Two accounts with one name.
    DuplicateName,
    /// Two accounts with one fingerprint, which Hive could not tell apart.
    DuplicateFingerprint,
    /// A profile of an account that is not in the person's list.
    NotListed,
    /// A share of more than the whole window.
    ShareTooLarge,
    /// A session that says it kept the account and runs on another.
    KeptChanged,
}

impl fmt::Display for AccountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Tags => "tags are listed once each, in the order of the alphabet",
            Self::Duplicate => "the same account or profile appears twice",
            Self::DuplicateName => "two accounts have one name",
            Self::DuplicateFingerprint => "two accounts have one fingerprint",
            Self::NotListed => "a profile is of an account in the person's list",
            Self::ShareTooLarge => "a share is at most the whole window, 1000000 parts",
            Self::KeptChanged => "a session that kept its account runs on the account before",
        })
    }
}

impl std::error::Error for AccountError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::SessionId;
    use crate::placement::{Placement, Reason, Tier, TierSource};
    use crate::spine::{RotationCause, SessionFields};
    use crate::strategy::{any_account_fields, config};
    use proptest::prelude::*;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";
    const OTHER: &str = "019af463-8f9b-7002-8203-040506070809";
    const NODE: &str = "019af463-8f9b-7003-8203-040506070809";
    const PRINT: &str = "3f9a0c12b7e4d561";

    fn account(id: &str, name: &str, print: Option<&str>) -> Account {
        Account::new(AccountFields {
            id: id.parse().unwrap(),
            name: name.parse().unwrap(),
            provider: "anthropic".parse().unwrap(),
            kind: AccountKind::Subscription,
            fingerprint: print.map(|print| print.to_owned().try_into().unwrap()),
            tags: vec![],
        })
        .unwrap()
    }

    #[test]
    fn an_account_is_written_as_its_fields_and_holds_no_login() {
        let json = format!(
            r#"{{"id":"{ID}","name":"personal-max","provider":"anthropic","kind":"subscription","fingerprint":"{PRINT}","tags":["personal","work"]}}"#
        );
        let read: Account = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        let api = json
            .replace("subscription", "api")
            .replace(&format!(r#""{PRINT}""#), "null");
        assert_eq!(
            serde_json::from_str::<Account>(&api).unwrap().kind,
            AccountKind::Api
        );
        for field in [
            r#""key":"vault:anthropic/work""#,
            r#""token":"x""#,
            r#""password":"x""#,
            r#""config_dir":"x""#,
        ] {
            let with = json.replacen('{', &format!("{{{field},"), 1);
            assert!(serde_json::from_str::<Account>(&with).is_err(), "{field}");
        }
        let unordered = json.replace(r#"["personal","work"]"#, r#"["work","personal"]"#);
        let twice = json.replace(r#"["personal","work"]"#, r#"["work","work"]"#);
        for broken in [unordered, twice] {
            assert!(
                serde_json::from_str::<Account>(&broken).is_err(),
                "{broken}"
            );
        }
    }

    #[test]
    fn an_id_a_name_and_a_fingerprint_each_name_one_account() {
        let first = account(ID, "personal-max", Some(PRINT));
        let unseen = account(OTHER, "second-max", None);
        assert_eq!(check_accounts(&[first.clone(), unseen.clone()]), Ok(()));
        let also_unseen = account(NODE, "api-work", None);
        assert_eq!(check_accounts(&[unseen, also_unseen]), Ok(()));
        for (second, error) in [
            (account(ID, "second-max", None), AccountError::Duplicate),
            (
                account(OTHER, "personal-max", None),
                AccountError::DuplicateName,
            ),
            (
                account(OTHER, "second-max", Some(PRINT)),
                AccountError::DuplicateFingerprint,
            ),
        ] {
            assert_eq!(check_accounts(&[first.clone(), second]), Err(error));
        }
    }

    #[test]
    fn a_profile_is_one_account_on_one_node_for_one_harness() {
        let json = format!(r#"{{"account":"{ID}","node":"{NODE}","harness":"claude-code"}}"#);
        let profile: Profile = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&profile).unwrap(), json);
        let with_dir = json.replace('}', r#","config_dir":"x"}"#);
        assert!(serde_json::from_str::<Profile>(&with_dir).is_err());
        let accounts = [account(ID, "personal-max", None)];
        assert_eq!(
            check_profiles(core::slice::from_ref(&profile), &accounts),
            Ok(())
        );
        let twice = [profile.clone(), profile.clone()];
        assert_eq!(
            check_profiles(&twice, &accounts),
            Err(AccountError::Duplicate)
        );
        let unlisted = Profile {
            account: OTHER.parse().unwrap(),
            ..profile
        };
        assert_eq!(
            check_profiles(&[unlisted], &accounts),
            Err(AccountError::NotListed)
        );
    }

    fn session(generation: u32, source: AccountSource, account: Option<AccountRef>) -> Session {
        let placement = Placement::new(PlacementFields::Chosen {
            harness: "claude-code".parse().unwrap(),
            node: NODE.parse().unwrap(),
            workspace: NODE.parse().unwrap(),
            tier: Tier::Deep,
            model: "claude-opus-4-5".to_owned().try_into().unwrap(),
            effort: None,
            account,
            reason: Reason {
                harness: None,
                tier: TierSource::Default {},
                downgraded_from: None,
                account: Some(source),
                node: None,
                workspace: None,
            },
        });
        let at = "2026-12-06T15:25:00.000Z".parse().unwrap();
        Session::new(SessionFields {
            id: SessionId::new(at, [generation as u8; 10]),
            agent: ID.parse().unwrap(),
            generation: Generation::new(generation).unwrap(),
            rotation: (generation > 1).then_some(RotationCause::Context),
            placement: placement.unwrap(),
            harness_id: None,
            started_at: at,
            end: None,
        })
        .unwrap()
    }

    #[test]
    fn a_kept_account_is_the_account_of_the_generation_before() {
        let listed = |id: &str| AccountRef::Listed {
            account: id.parse().unwrap(),
        };
        let print = AccountRef::Fingerprint {
            fingerprint: PRINT.to_owned().try_into().unwrap(),
        };
        let accounts = [account(ID, "personal-max", Some(PRINT))];
        let first = session(1, AccountSource::Priority {}, Some(listed(ID)));
        let kept = |account| {
            check_kept(
                &[first.clone(), session(2, AccountSource::Kept {}, account)],
                &accounts,
            )
        };
        assert_eq!(kept(Some(listed(ID))), Ok(()));
        assert_eq!(kept(Some(print)), Ok(()));
        assert_eq!(kept(None), Ok(()));
        assert_eq!(kept(Some(listed(OTHER))), Err(AccountError::KeptChanged));
        let alone = [session(3, AccountSource::Kept {}, Some(listed(OTHER)))];
        assert_eq!(check_kept(&alone, &accounts), Ok(()));
    }

    #[test]
    fn a_listed_account_without_its_fingerprint_yet_proves_nothing() {
        let print = |text: &str| AccountRef::Fingerprint {
            fingerprint: text.to_owned().try_into().unwrap(),
        };
        let first = session(
            1,
            AccountSource::Priority {},
            Some(AccountRef::Listed {
                account: ID.parse().unwrap(),
            }),
        );
        let kept = |accounts: &[Account], account| {
            let second = session(2, AccountSource::Kept {}, Some(account));
            check_kept(&[first.clone(), second], accounts)
        };
        let unseen = [account(ID, "personal-max", None)];
        assert_eq!(kept(&unseen, print(PRINT)), Ok(()));
        assert_eq!(kept(&[], print(PRINT)), Ok(()));
        let seen = [account(ID, "personal-max", Some(PRINT))];
        assert_eq!(kept(&seen, print(PRINT)), Ok(()));
        assert_eq!(
            kept(&seen, print("0123abcd0123abcd")),
            Err(AccountError::KeptChanged)
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_an_account_keeps_its_rules(fields in any_account_fields()) {
            let read = serde_json::from_str::<Account>(&serde_json::to_string(&fields).unwrap());
            match Account::new(fields) {
                Ok(account) => prop_assert_eq!(read.unwrap(), account),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
