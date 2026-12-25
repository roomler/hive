//! The account family: a limit was observed, a profile changed, the person skipped an account or
//! changed the order of the accounts (`docs/concepts/account.md`).
//!
//! An account belongs to no run, so these kinds sit in no run. The node is the envelope's: the node
//! whose harness reported the reading, or on which the profile changed.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::account::Limit;
use crate::actor::Actor;
use crate::decider::PersonDecider;
use crate::id::AccountId;
use crate::name::HarnessName;
use crate::placement::AccountRef;
use crate::time::Timestamp;

/// `account.limit_observed`: a harness reported how much of a window of an account was used.
///
/// The data is the reading itself, a leaf type of the account module: the account, the window, the
/// share used and the reset time. A reading is an observation and names no actor. The kind has no
/// key: a reading is a sample, not an occurrence that two sources share, and each source writes
/// its own readings, each with a made id. Serialised as
/// `{"account":{"kind":"listed","account":"<id>"},"window":{"kind":"five_hour"},"used":960000,"resets_at":"..."}`.
impl Kind for Limit {
    const NAME: &'static str = "account.limit_observed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `account.profile_changed`: the account that a profile of a harness is signed in to on the
/// envelope's node changed, or the profile was signed out.
///
/// A node may hold several profiles of one harness, so the event names the account the profile held
/// before as well as the one it holds now. The account before says which account the profile held,
/// and does not tell two profiles of one account apart: Hive knows one profile of an account on a
/// node for a harness. The two differ, signed out being one of them. The person signs a profile
/// in with the harness's own login. The actor is none or a person: the person where Hive saw the
/// person do it. Where Hive only noticed the change, the event names no actor. No agent, rule or
/// schedule signs a profile in. The kind has no key: one source writes it for its occurrence, the
/// one that the adapter of the harness names, or Hive where it made the change. Serialised as
/// `{"harness":"claude-code","was":null,"account":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileChanged {
    /// The harness whose sign-in changed.
    pub harness: HarnessName,
    /// The account the profile was signed in to before, or `None` where it was signed out or is
    /// new. It says which account the profile held, and does not tell two profiles of one account
    /// apart. The `account` of the profile's change before says the same, and this event stands
    /// for what Hive saw now; a reader of both events reports a difference.
    pub was: Option<AccountRef>,
    /// The account now signed in, or `None` where the profile is signed out.
    pub account: Option<AccountRef>,
}

impl Kind for ProfileChanged {
    const NAME: &'static str = "account.profile_changed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only a person signs a profile in or out, and the account after differs from the account
    /// before.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            None | Some(Actor::Person { .. }) => {}
            Some(_) => return Err(EventError::Actor),
        }
        if self.was == self.account {
            return Err(EventError::Profile);
        }
        Ok(())
    }
}

/// `account.skip_set`: the person leaves an account of their list out for a while, or takes that back.
///
/// The newest one of an account holds. A skipped account takes no new session and no agent moves to it.
/// It is a command. The actor is a person: no agent, rule or schedule skips an account. The kind has no
/// key: Hive writes it once, as it takes the command. Serialised as `{"account":"<id>","skipped":true,"until":"..."}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkipSet {
    /// The account, which is one of the person's list.
    pub account: AccountId,
    /// Whether it is skipped from here on. `false` takes a skip back, and changes nothing where the
    /// account was not skipped.
    pub skipped: bool,
    /// When the skip ends by itself, or `None` where it lasts until the person takes it back. A skip
    /// that is taken back has no end.
    pub until: Option<Timestamp>,
}

impl Kind for SkipSet {
    const NAME: &'static str = "account.skip_set";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only a person skips an account, and only a skip has an end.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_a_person(event)?;
        if !self.skipped && self.until.is_some() {
            return Err(EventError::Accounts);
        }
        Ok(())
    }
}

/// `account.reordered`: the person changed the order of their accounts.
///
/// The order itself stands in the accounts file, which is where it is read. The event records who
/// changed it, when, and what it was. It is a command. The actor is a person: no agent, rule or
/// schedule changes the order. The kind has no key: Hive writes it once, as it takes the command.
/// Serialised as
/// `{"order":["<id>","<other id>"],"before":["<other id>","<id>"]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reordered {
    /// The accounts of the person's list in the new order, each once.
    #[schemars(length(min = 2), extend("uniqueItems" = true))]
    pub order: Vec<AccountId>,
    /// The same accounts in the order before.
    #[schemars(length(min = 2), extend("uniqueItems" = true))]
    pub before: Vec<AccountId>,
}

impl Kind for Reordered {
    const NAME: &'static str = "account.reordered";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only a person changes the order, and both lists hold the same accounts, each once, in two orders.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_a_person(event)?;
        let sorted = |list: &[AccountId]| {
            let mut list = list.to_vec();
            list.sort_unstable();
            list
        };
        let accounts = sorted(&self.order);
        let each_once = accounts.windows(2).all(|two| two[0] != two[1]);
        if !each_once || accounts != sorted(&self.before) || self.order == self.before {
            return Err(EventError::Accounts);
        }
        Ok(())
    }
}

/// Holds that a person is the actor of an event.
fn by_a_person(event: &EventFields) -> Result<(), EventError> {
    let actor = event.actor.clone().ok_or(EventError::NoActor)?;
    PersonDecider::try_from(actor)
        .map(|_| ())
        .map_err(|_| EventError::Actor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::EventError;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    #[test]
    fn a_limit_is_observed_outside_any_run() {
        let reading = r#"{"account":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"},"window":{"kind":"five_hour"},"used":960000,"resets_at":"2026-12-06T18:00:00.000Z"}"#;
        round_trip(&text(
            EVENT,
            "account.limit_observed",
            reading,
            "null",
            Depth::Installation,
        ));
        let in_run = read(&text(
            EVENT,
            "account.limit_observed",
            reading,
            "null",
            Depth::Run,
        ));
        assert_eq!(in_run.unwrap_err(), EventError::TooDeep);
        let by_person = read(&text(
            EVENT,
            "account.limit_observed",
            reading,
            PERSON,
            Depth::Installation,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
        let changed = r#"{"harness":"claude-code","was":null,"account":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}}"#;
        round_trip(&text(
            EVENT,
            "account.profile_changed",
            changed,
            PERSON,
            Depth::Installation,
        ));
        let out = r#"{"harness":"claude-code","was":{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"},"account":null}"#;
        round_trip(&text(
            EVENT,
            "account.profile_changed",
            out,
            "null",
            Depth::Installation,
        ));
        let rule = r#"{"kind":"rule","rule":"always-test","project":null}"#;
        let by_rule = read(&text(
            EVENT,
            "account.profile_changed",
            out,
            rule,
            Depth::Installation,
        ));
        assert_eq!(by_rule.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_profile_names_the_account_it_held_before_and_moves_to_another() {
        const ONE: &str = r#"{"kind":"fingerprint","fingerprint":"3f9a0c12b7e4d561"}"#;
        const OTHER: &str = r#"{"kind":"fingerprint","fingerprint":"7c41d09e2b3a5f68"}"#;
        let changed = |was: &str, account: &str| {
            let data = format!(r#"{{"harness":"claude-code","was":{was},"account":{account}}}"#);
            read(&text(
                EVENT,
                "account.profile_changed",
                &data,
                PERSON,
                Depth::Installation,
            ))
        };
        round_trip(&serde_json::to_string(&changed(ONE, OTHER).unwrap()).unwrap());
        for (was, account) in [("null", "null"), (ONE, ONE)] {
            assert_eq!(
                changed(was, account).err(),
                Some(EventError::Profile),
                "account.profile_changed from {was} to {account} is read. A profile changes from one account to another, signed out being one of them: hold that in ProfileChanged::check in src/event/account.rs and refuse a breach with EventError::Profile"
            );
        }
    }

    const A: &str = "019af463-8f9b-7001-8203-040506070801";
    const B: &str = "019af463-8f9b-7001-8203-040506070802";

    #[test]
    fn only_a_person_skips_an_account_and_only_a_skip_has_an_end() {
        let skip = |skipped: bool, until: &str, actor: &str, depth: Depth| {
            let data = format!(r#"{{"account":"{A}","skipped":{skipped},"until":{until}}}"#);
            text(EVENT, "account.skip_set", &data, actor, depth)
        };
        let end = r#""2026-12-06T18:00:00.000Z""#;
        for (skipped, until) in [(true, end), (true, "null"), (false, "null")] {
            round_trip(&skip(skipped, until, PERSON, Depth::Installation));
        }
        let refused = |text: &str| read(text).unwrap_err();
        assert_eq!(
            refused(&skip(false, end, PERSON, Depth::Installation)),
            EventError::Accounts
        );
        assert_eq!(
            refused(&skip(true, end, "null", Depth::Installation)),
            EventError::NoActor
        );
        let rule = r#"{"kind":"rule","rule":"always-test","project":null}"#;
        assert_eq!(
            refused(&skip(true, end, rule, Depth::Installation)),
            EventError::Actor
        );
        assert_eq!(
            refused(&skip(true, end, PERSON, Depth::Run)),
            EventError::TooDeep
        );
    }

    #[test]
    fn a_new_order_holds_the_accounts_of_the_one_before_each_once() {
        let list = |ids: &[&str]| serde_json::to_string(ids).unwrap();
        let reordered = |order: &[&str], before: &[&str], actor: &str| {
            let data = format!(r#"{{"order":{},"before":{}}}"#, list(order), list(before));
            text(
                EVENT,
                "account.reordered",
                &data,
                actor,
                Depth::Installation,
            )
        };
        round_trip(&reordered(&[A, B], &[B, A], PERSON));
        for (order, before) in [
            (&[A, B][..], &[A, B][..]),
            (&[A][..], &[A, B][..]),
            (&[A, B][..], &[A][..]),
            (&[A, A][..], &[A, B][..]),
            (&[A, A, B][..], &[A, B, A][..]),
            (&[][..], &[][..]),
        ] {
            let refused = read(&reordered(order, before, PERSON)).unwrap_err();
            assert_eq!(refused, EventError::Accounts, "{order:?} from {before:?}");
        }
        let by_nobody = read(&reordered(&[A, B], &[B, A], "null"));
        assert_eq!(by_nobody.unwrap_err(), EventError::NoActor);
    }
}
