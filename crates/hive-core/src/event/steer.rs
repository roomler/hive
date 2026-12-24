//! The steer family: the person turned the setting steer of an installation on or off, by which an
//! answer that is given through Hive goes into the session that asked
//! (`docs/concepts/needs-you.md`).

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Source, Version, Who};
use crate::actor::Actor;
use crate::id::sha256;

/// Which home on which machine an event is about, as a digest that says neither.
///
/// The daemon makes it from the id of the event, what the system says of the machine and the place
/// of the home ([`HomeMark::of`]). A home that is copied or moved takes its files with it, the id
/// of its node and its log among them, and this no longer fits it. The id of the event is in it so
/// that no two events hold one value: the log gives no mark by which the machine is known again.
///
/// It is the SHA-256 as 64 lowercase hexadecimal digits after `sha256:`. It is no reference to a
/// body, since no body is behind it. Serialised as that text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "home_mark_schema")]
pub struct HomeMark(String);

impl HomeMark {
    /// What stands before the digits.
    const SCHEME: &'static str = "sha256:";
    /// The number of hexadecimal digits of every mark.
    pub const DIGITS: usize = 64;

    /// The mark of the home at `home` on the machine that the system names `machine`, in the event
    /// `event`: the SHA-256 of the id of the event as text, the length of `machine` as 8 bytes, the
    /// highest first, `machine` and `home`. With the length no two pairs give the same bytes.
    pub fn of(event: EventId, machine: &[u8], home: &[u8]) -> Self {
        let mut bytes = event.to_string().into_bytes();
        bytes.extend((machine.len() as u64).to_be_bytes());
        bytes.extend(machine);
        bytes.extend(home);
        let digest = sha256(&bytes);
        let digits = digest.iter().map(|byte| format!("{byte:02x}"));
        Self(Self::SCHEME.to_owned() + &digits.collect::<String>())
    }

    /// The mark as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for HomeMark {
    type Error = HomeMarkError;

    fn try_from(text: String) -> Result<Self, HomeMarkError> {
        let digits = text.strip_prefix(Self::SCHEME).ok_or(HomeMarkError)?;
        let fits = digits.len() == Self::DIGITS
            && digits
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits {
            Ok(Self(text))
        } else {
            Err(HomeMarkError)
        }
    }
}

impl From<HomeMark> for String {
    fn from(mark: HomeMark) -> Self {
        mark.0
    }
}

/// The schema of a mark: `sha256:` and exactly 64 lowercase hexadecimal digits.
fn home_mark_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let whole = HomeMark::SCHEME.len() + HomeMark::DIGITS;
    crate::schema::text("^sha256:[0-9a-f]{64}$", whole, whole)
}

/// Why a text is no mark of a home.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HomeMarkError;

impl fmt::Display for HomeMarkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the mark of a home is sha256: and exactly 64 lowercase hexadecimal digits")
    }
}

impl core::error::Error for HomeMarkError {}

/// `steer.switched`: the person turned the setting steer of the installation on or off.
///
/// With steer on, an answer that is given through Hive goes into a running session, so turning it on
/// gives a right. A session runs as the person's user and can write every file of the home, so the
/// yes stands in the log and in no file of settings, as the confirmation of the standing rules does
/// ([`super::needs::RulesConfirmed`]). That is a guard and no wall: the log is a file of the home too,
/// and a process that writes into it can put such an event there.
///
/// Who turned it and when are the envelope's actor and time. The actor is a person: a rule, a
/// schedule or an agent turns nothing on. Hive alone writes it, so its source is `hive`, and no
/// hook, no stream and no transcript may bring one. It sits at the installation and in no run,
/// since no session takes part in it, and it has no key.
///
/// How a reader counts these events:
///
/// - Steer is off where there is none.
/// - Only one whose `node` is the reader's own counts. The last one stands: the one with the later
///   `at`, and of two at one time the one that says off.
/// - One that says on holds only where its `place` is that of the reader's home on the reader's
///   machine. The node alone does not tell: its id is kept in a file of the home, and is copied
///   with it. So a home that was copied or moved is off until the person turns it on there.
/// - After one that a build cannot read in full, as one of a later version, steer is off. To pass
///   over it would leave on what the event may have turned off.
///
/// A writer gives it a time that is never before that of the last one that it holds, so that a clock
/// that was set back leaves no "on" standing after a later "off".
///
/// Serialised as `{"on":true,"place":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Switched {
    /// Whether steer is on from here.
    pub on: bool,
    /// The home and the machine for which it holds. An event that turns steer on names it, and one
    /// that turns it off may leave it out, since off holds everywhere.
    pub place: Option<HomeMark>,
}

impl Kind for Switched {
    const NAME: &'static str = "steer.switched";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, a person is its actor, and one that turns steer on names its place.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Person { .. })) {
            return Err(EventError::Actor);
        }
        if event.source != Source::Hive || (self.on && self.place.is_none()) {
            return Err(EventError::Steer);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::strategy::HARNESS_SOURCES;

    const RULE: &str = r#"{"kind":"rule","rule":"always-on","project":null}"#;
    const PLACE: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    /// The text of an event of the kind that Hive wrote, with the data `data`.
    fn switched(data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, "steer.switched", data, actor, depth)
            .replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    fn on() -> String {
        format!(r#"{{"on":true,"place":"{PLACE}"}}"#)
    }

    #[test]
    fn a_person_turns_steer_on_for_one_home_and_off_for_any() {
        for data in [
            on(),
            format!(r#"{{"on":false,"place":"{PLACE}"}}"#),
            r#"{"on":false,"place":null}"#.to_owned(),
        ] {
            round_trip(&switched(&data, PERSON, Depth::Installation));
        }
        let nowhere = switched(r#"{"on":true,"place":null}"#, PERSON, Depth::Installation);
        assert_eq!(
            read(&nowhere).unwrap_err(),
            EventError::Steer,
            "steer.switched turns steer on and names no home. A copy of the home would be on too: hold that in the kind's check in src/event/steer.rs"
        );
    }

    #[test]
    fn nobody_but_a_person_turns_steer_and_no_session_takes_part() {
        for actor in ["null", RULE] {
            let whole = switched(&on(), actor, Depth::Installation);
            let error = read(&whole).unwrap_err();
            assert!(
                matches!(error, EventError::Actor | EventError::NoActor),
                "steer.switched with the actor {actor} is read: {error:?}. Only a person turns steer: hold that in the kind's check in src/event/steer.rs"
            );
        }
        for depth in [Depth::Run, Depth::Agent, Depth::Session, Depth::Turn] {
            let whole = switched(&on(), PERSON, depth);
            assert_eq!(read(&whole).unwrap_err(), EventError::TooDeep, "{depth:?}");
        }
    }

    /// It gives a right, and what a hook, a stream, a transcript or a source of a later build says
    /// gives none.
    #[test]
    fn hive_alone_says_that_steer_was_turned() {
        let whole = switched(&on(), PERSON, Depth::Installation);
        round_trip(&whole);
        let sources = HARNESS_SOURCES.iter().map(Source::as_str);
        for source in sources.chain(["api"]) {
            let other = whole.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&other).unwrap_err(),
                EventError::Steer,
                "steer.switched from the source {source} is read. Only Hive writes it: hold that in the kind's check in src/event/steer.rs"
            );
        }
        assert_eq!(
            EventError::Steer.to_string(),
            "only Hive says that steer was turned, and one that turns it on names its home"
        );
    }

    #[test]
    fn a_mark_is_the_same_for_one_home_in_one_event_and_for_nothing_else() {
        let (event, other): (EventId, EventId) = (EVENT.parse().unwrap(), OTHER.parse().unwrap());
        let mark = HomeMark::of(event, b"machine", b"/home/hive");
        assert_eq!(mark, HomeMark::of(event, b"machine", b"/home/hive"));
        assert_eq!(
            HomeMark::try_from(mark.as_str().to_owned()),
            Ok(mark.clone())
        );
        for (event, machine, home) in [
            (other, "machine", "/home/hive"),
            (event, "machine-2", "/home/hive"),
            (event, "machine", "/home/hive-2"),
            // The same bytes one after the other, parted at another place.
            (event, "machine/home", "/hive"),
            (event, "", "machine/home/hive"),
        ] {
            let another = HomeMark::of(event, machine.as_bytes(), home.as_bytes());
            assert_ne!(another, mark, "{machine} at {home}");
        }
    }

    #[test]
    fn a_mark_is_64_lowercase_digits_after_its_scheme() {
        let digits = &PLACE["sha256:".len()..];
        assert!(HomeMark::try_from(PLACE.to_owned()).is_ok());
        for text in [
            digits.to_owned(),
            format!("sha256:{}", digits.to_uppercase()),
            format!("sha256:{}", &digits[1..]),
            format!("sha256:{digits}0"),
            format!("keyed:{digits}"),
            "sha256:".to_owned(),
            String::new(),
        ] {
            assert_eq!(
                HomeMark::try_from(text.clone()),
                Err(HomeMarkError),
                "{text}"
            );
        }
    }
}
