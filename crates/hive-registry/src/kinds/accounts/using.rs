//! How the person wants their accounts used: the rules beside the order of the accounts
//! (`docs/concepts/account.md`, The order). `hive_router::accounts` decides by them.

use std::collections::BTreeMap;

use hive_core::account::{ProviderName, Share};
use schemars::JsonSchema;
use serde::de::Visitor;
use serde::{Deserialize, Deserializer, Serialize};

use crate::kind::FileOf;
use crate::place::Places;
use crate::problem::{Code, Problem};

/// The person's rules for using their accounts. [`Using::default`] is what holds where the person
/// wrote none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Using {
    /// How an account is chosen for a new session.
    pub strategy: Strategy,
    /// The share of any window of an account from which on new sessions go to the next account.
    pub new_sessions_until: Share,
    /// The share of any window of an account from which on the agents that run on it are rotated to
    /// the next account.
    pub rotate_at: Share,
    /// What happens before a move from a subscription that is used up to another one of the same
    /// provider, for a provider that [`Self::between_at`] does not name.
    pub between: BetweenSubscriptions,
    /// The same for the providers that the person names.
    pub between_at: BTreeMap<ProviderName, BetweenSubscriptions>,
    /// What happens when the whole order is used up.
    pub when_all_used: WhenAllUsed,
}

impl Using {
    /// What happens before a move between two subscriptions of a provider.
    pub fn between(&self, provider: &ProviderName) -> BetweenSubscriptions {
        self.between_at
            .get(provider)
            .copied()
            .unwrap_or(self.between)
    }
}

impl Default for Using {
    fn default() -> Self {
        Self {
            strategy: Strategy::default(),
            new_sessions_until: Share::at_most_whole(900_000),
            rotate_at: Share::at_most_whole(960_000),
            between: BetweenSubscriptions::default(),
            between_at: BTreeMap::new(),
            when_all_used: WhenAllUsed::default(),
        }
    }
}

/// How an account is chosen for a new session.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Strategy {
    /// The first account of the person's order that has headroom.
    #[default]
    Priority,
    /// The emptiest account, whatever the order.
    MostHeadroom,
}

/// What happens before a move from a subscription that is used up to another one of the same
/// provider.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum BetweenSubscriptions {
    /// The person is asked, once per window, and nothing moves before the answer.
    #[default]
    Ask,
    /// The work goes on there without a question.
    Auto,
    /// The other subscriptions of the provider are skipped.
    Never,
}

/// What happens when the whole order is used up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhenAllUsed {
    /// The work is held until an account has headroom again.
    #[default]
    Wait,
    /// The person is asked.
    Ask,
}

/// What a value of a share that is none is refused with, whatever its type.
const SHARE: &str = "a share of a window from `1%` to `100%`, as `90%`";

/// The texts that [`percent`] reads, for the schema.
const SHARE_PATTERN: &str = "^(?:[1-9][0-9]?|100)%$";

/// Reads the text of a share. A number, as `90` or `0.9`, is told how a share is written.
fn share_text<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    struct Text(String);
    struct TextVisitor;

    impl Visitor<'_> for TextVisitor {
        type Value = Text;

        fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            formatter.write_str(SHARE)
        }

        fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Text, E> {
            Ok(Text(text.to_owned()))
        }
    }

    impl<'de> Deserialize<'de> for Text {
        fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
            from.deserialize_any(TextVisitor)
        }
    }

    Ok(Option::<Text>::deserialize(from)?.map(|text| text.0))
}

/// The table `[use]` as the file writes it. What it leaves out is as [`Using::default`] says.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseEntry {
    /// How an account is chosen for a new session.
    pub strategy: Option<Strategy>,
    /// The share of any window of an account from which on new sessions go to the next account, as
    /// `90%`.
    #[serde(default, deserialize_with = "share_text")]
    #[schemars(regex(pattern = SHARE_PATTERN))]
    pub new_sessions_until: Option<String>,
    /// The share of any window of an account from which on its agents are rotated to the next
    /// account, as `96%`.
    #[serde(default, deserialize_with = "share_text")]
    #[schemars(regex(pattern = SHARE_PATTERN))]
    pub rotate_at: Option<String>,
    /// What happens before a move from a subscription that is used up to another one of the same
    /// provider.
    pub between_subscriptions: Option<BetweenSubscriptions>,
    /// What happens when the whole order is used up.
    pub when_all_used: Option<WhenAllUsed>,
    /// What differs for a provider, by its name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub provider: BTreeMap<ProviderName, ProviderUse>,
}

/// What differs for a provider, as the file writes it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProviderUse {
    /// What happens before a move between two subscriptions of this provider.
    pub between_subscriptions: BetweenSubscriptions,
}

/// The rules that a file writes, with their problems. `at` is the place of the table, and `providers` are
/// those of the accounts of the file.
pub(super) fn using_of(
    entry: UseEntry,
    providers: &[ProviderName],
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Using {
    let mut using = Using::default();
    let mut share = |text: Option<&String>, key: &str, share: &mut Share| -> bool {
        match text.map(|text| percent(text)) {
            Some(Some(read)) => *share = read,
            Some(None) => problems.push(file.problem(
                &Places::key(at, key),
                Code::WrongValue,
                format!("expected {SHARE}"),
            )),
            None => {}
        }
        text.is_some()
    };
    share(
        entry.new_sessions_until.as_ref(),
        "new_sessions_until",
        &mut using.new_sessions_until,
    );
    let rotates = share(entry.rotate_at.as_ref(), "rotate_at", &mut using.rotate_at);
    if using.new_sessions_until > using.rotate_at {
        // Where the file writes one of the two alone, that is the one to change.
        let key = if rotates {
            "rotate_at"
        } else {
            "new_sessions_until"
        };
        problems.push(file.problem(
            &Places::key(at, key),
            Code::WrongValue,
            "`rotate_at` is no less than `new_sessions_until`, which are 96% and 90% where the file leaves them out: else an agent would leave an account on which new sessions still start",
        ));
    }
    using.strategy = entry.strategy.unwrap_or_default();
    using.between = entry.between_subscriptions.unwrap_or_default();
    using.when_all_used = entry.when_all_used.unwrap_or_default();
    for (provider, its) in entry.provider {
        // A rule under a misspelt name would hold for nobody, and what it forbids would happen.
        if !providers.contains(&provider) {
            problems.push(file.problem(
                &Places::key(&Places::key(at, "provider"), provider.as_str()),
                Code::WrongValue,
                "expected the `provider` of an account of this file",
            ));
        }
        using.between_at.insert(provider, its.between_subscriptions);
    }
    using
}

/// The share that a text such as `90%` writes, from 1 to 100 per cent.
fn percent(text: &str) -> Option<Share> {
    let digits = text.strip_suffix('%')?;
    let plain = digits.bytes().all(|byte| byte.is_ascii_digit()) && !digits.starts_with('0');
    let of: u32 = digits.parse().ok().filter(|_| plain)?;
    (of <= 100)
        .then(|| Share::per_million(of * 10_000).ok())
        .flatten()
}
