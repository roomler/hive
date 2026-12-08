//! The account family: a limit was observed, a profile changed (`docs/concepts/account.md`).
//!
//! An account belongs to no run, so these kinds sit in no run. The node is the envelope's: the node
//! whose harness reported the reading, or on which the profile changed.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::account::Limit;
use crate::actor::Actor;
use crate::name::HarnessName;
use crate::placement::AccountRef;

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
}
