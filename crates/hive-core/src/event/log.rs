//! The log family: what the person said about the log itself. Of an event whose row a disk damaged, the
//! log holds the place and no longer the content (`docs/concepts/storage.md`). Of one that it lost whole, an
//! index of the store may be the last that says so.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Source, Version, Who};
use crate::actor::Actor;
use crate::cost::Count;
use crate::id::sha256;

/// What was left of a damaged row of a log when the person looked at it, or how an index of the store
/// differed from the log, as a digest that says nothing of it.
///
/// The store makes it from its own id, the change of the row and every byte that the row still holds
/// ([`LossMark::of`]). So a row that loses more later has another mark, and so has the row of the same
/// change in another store. A reader makes the mark of the row anew and holds it against this one.
///
/// The mark of an index is made of the id of the store, of the index and of how that differs from the log. So an
/// index that differs in another way has another one. No mark of an index is that of a row.
///
/// It is the SHA-256 as 64 lowercase hexadecimal digits after `sha256:`. It is no reference to a
/// body, since no body is behind it. Serialised as that text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "loss_mark_schema")]
pub struct LossMark(String);

impl LossMark {
    /// What stands before the digits.
    const SCHEME: &'static str = "sha256:";
    /// The number of hexadecimal digits of every mark.
    pub const DIGITS: usize = 64;

    /// The mark whose digest is that of `bytes`. The store says what these are, so that no two rows, no two
    /// indexes and no two states of one of them give the same ones.
    pub fn of(bytes: &[u8]) -> Self {
        let digits = sha256(bytes).map(|byte| format!("{byte:02x}"));
        Self(Self::SCHEME.to_owned() + &digits.concat())
    }

    /// The mark as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for LossMark {
    type Error = LossMarkError;

    fn try_from(text: String) -> Result<Self, LossMarkError> {
        let digits = text.strip_prefix(Self::SCHEME).ok_or(LossMarkError)?;
        let fits = digits.len() == Self::DIGITS
            && (digits.bytes()).all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits {
            Ok(Self(text))
        } else {
            Err(LossMarkError)
        }
    }
}

impl From<LossMark> for String {
    fn from(mark: LossMark) -> Self {
        mark.0
    }
}

/// The schema of a mark: `sha256:` and exactly 64 lowercase hexadecimal digits.
fn loss_mark_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let whole = LossMark::SCHEME.len() + LossMark::DIGITS;
    crate::schema::text("^sha256:[0-9a-f]{64}$", whole, whole)
}

/// Why a text is no mark of a damaged row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LossMarkError;

impl fmt::Display for LossMarkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the mark of a damaged row is sha256: and exactly 64 lowercase hexadecimal digits",
        )
    }
}

impl core::error::Error for LossMarkError {}

/// A row of the log whose event is lost, as the person was shown it. Serialised as
/// `{"change":17,"id":"<id>","shown":"sha256:..."}`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct LostRow {
    /// The change of the row, which is its place in the log.
    pub change: Count<1>,
    /// The id of its event, or `None` where nothing says it any more.
    pub id: Option<EventId>,
    /// What was left of the row then.
    pub shown: LossMark,
}

/// An index of the store, by which it finds the events of the log. An index holds an entry of each event, so
/// where the log lost a row whole, one of them may still name its event.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LogIndex {
    /// That of the ids of the events.
    Ids,
    /// That of their kinds.
    Kinds,
    /// That of their runs.
    Runs,
    /// That of their sessions.
    Sessions,
}

impl LogIndex {
    /// Every one, in their order.
    pub const ALL: [Self; 4] = [Self::Ids, Self::Kinds, Self::Runs, Self::Sessions];

    /// Its name, as it is serialised.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ids => "ids",
            Self::Kinds => "kinds",
            Self::Runs => "runs",
            Self::Sessions => "sessions",
        }
    }
}

/// An index of the store that did not agree with the log, where Hive could not tell by itself whether an
/// event is missing, as the person was shown it. Serialised as `{"index":"kinds","shown":"sha256:..."}`.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct UnlikeIndex {
    /// Which one.
    pub index: LogIndex,
    /// How it differed from the log then.
    pub shown: LossMark,
}

/// `log.loss_accepted`: the person looked at events of the log whose content a disk lost, or at indexes of
/// the store that may be the last trace of one, and knows of them.
///
/// A lost event may have been a stop or a limit of the person, so Hive starts nothing by itself while the
/// log holds one, and asks them. A damaged row stays in the log for ever. This is the word that ends the
/// questions for the rows that it names, and for no other. Hive does not make an index anew by itself while an
/// event may be missing that nothing else names. For the indexes that it names this is the word that lets
/// Hive do so.
///
/// Who said it and when are the envelope's actor and time. The actor is a person: a rule, a schedule or an
/// agent accepts no loss. Hive alone writes it, so its source is `hive`, and no hook, no stream and no
/// transcript may bring one. It sits at the installation and in no run, since no session takes part in it,
/// and it has no key.
///
/// How a reader counts these events:
///
/// - Each of them counts, beside those before it. It covers a row of the reader's own log that does not
///   read, where it names the change and the id of that row and the mark that the reader makes of it. It
///   covers an index of the reader's own store, where it names that and the mark that the reader makes.
/// - A row or an index that is damaged further has another mark by then, so it is covered no more. One that
///   is damaged later is named by none.
/// - One that a build cannot read in full covers nothing. Where its own row is damaged, it is a lost event
///   itself.
/// - None is taken back. What was lost is not there again, and who wants a stop or a limit gives it
///   anew.
///
/// That it stands in the log is a guard and no wall, as for the turn of the setting steer
/// ([`super::steer::Switched`]).
///
/// It names one row or one index at least. Serialised as
/// `{"rows":[{"change":17,"id":"<id>","shown":"sha256:..."}]}`, and with
/// `"indexes":[{"index":"kinds","shown":"sha256:..."}]` at its end where it names one.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LossAccepted {
    /// The rows, in the order of the log, each once.
    #[schemars(extend("uniqueItems" = true, "maxItems" = LossAccepted::MOST))]
    pub rows: Vec<LostRow>,
    /// The indexes, in the order `ids`, `kinds`, `runs` and `sessions`, each once. The list is left out, and
    /// is never empty, where the yes names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<UnlikeIndex>", length(min = 1), extend("uniqueItems" = true, "maxItems" = LogIndex::ALL.len()))]
    pub indexes: Option<Vec<UnlikeIndex>>,
}

impl LossAccepted {
    /// The most rows that one yes names.
    pub const MOST: usize = 1_000;

    /// Whether it names one row or one index at least, and whether the rows are [`LossAccepted::MOST`] at the most,
    /// in the order of the log and each once, and the indexes in their order and each once.
    fn fits(&self) -> bool {
        let rows = (self.rows.windows(2)).all(|pair| pair[0].change < pair[1].change);
        let indexes = match &self.indexes {
            None => !self.rows.is_empty(),
            Some(indexes) => {
                let ordered = (indexes.windows(2)).all(|pair| pair[0].index < pair[1].index);
                ordered && !indexes.is_empty()
            }
        };
        rows && indexes && self.rows.len() <= Self::MOST
    }
}

impl Kind for LossAccepted {
    const NAME: &'static str = "log.loss_accepted";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Hive writes it, a person is its actor, and it names its rows in the order of the log and its indexes in
    /// theirs.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if !matches!(event.actor, Some(Actor::Person { .. })) {
            return Err(EventError::Actor);
        }
        if event.source != Source::Hive || !self.fits() {
            return Err(EventError::Loss);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::MAX_EXACT;
    use crate::event::tests::{EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::strategy::HARNESS_SOURCES;

    const RULE: &str = r#"{"kind":"rule","rule":"always-on","project":null}"#;
    const MARK: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    /// A row of the change `change` as JSON.
    fn row(change: u64) -> String {
        format!(r#"{{"change":{change},"id":"{OTHER}","shown":"{MARK}"}}"#)
    }

    /// The text of an event of the kind that Hive wrote about `rows`.
    fn accepted(rows: &[String], actor: &str, depth: Depth) -> String {
        let data = format!(r#"{{"rows":[{}]}}"#, rows.join(","));
        of_hive(&data, actor, depth)
    }

    /// The text of an event of the kind that Hive wrote with `data`.
    fn of_hive(data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, "log.loss_accepted", data, actor, depth)
            .replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    #[test]
    fn a_person_accepts_the_rows_that_they_were_shown_and_one_whose_id_nobody_knows() {
        round_trip(&accepted(&[row(17)], PERSON, Depth::Installation));
        let nameless = row(4).replace(&format!(r#""{OTHER}""#), "null");
        let rows = [nameless, row(17), row(MAX_EXACT)];
        round_trip(&accepted(&rows, PERSON, Depth::Installation));
    }

    #[test]
    fn a_yes_names_its_rows_in_the_order_of_the_log_and_no_more_than_the_most() {
        let most = u64::try_from(LossAccepted::MOST).expect("a number");
        let rows = |to: u64| (1..=to).map(row).collect::<Vec<_>>();
        round_trip(&accepted(&rows(most), PERSON, Depth::Installation));
        for (rows, why) in [
            (Vec::new(), "no row"),
            (rows(most + 1), "one more than the most"),
            (vec![row(17), row(4)], "out of their order"),
            (vec![row(17), row(17)], "one twice"),
        ] {
            let whole = accepted(&rows, PERSON, Depth::Installation);
            assert_eq!(read(&whole).unwrap_err(), EventError::Loss, "{why}");
        }
    }

    /// A yes may name indexes beside its rows or alone, each once and in their order. One that names neither is none,
    /// and an index of another name is none that Hive has.
    #[test]
    fn a_yes_names_indexes_in_their_order_and_a_row_or_an_index_at_least() {
        let index = |name: &str| format!(r#"{{"index":"{name}","shown":"{MARK}"}}"#);
        let of = |rows: &[String], indexes: &str| {
            let data = format!(r#"{{"rows":[{}]{indexes}}}"#, rows.join(","));
            of_hive(&data, PERSON, Depth::Installation)
        };
        let list = |names: &[&str]| {
            let names: Vec<_> = names.iter().map(|name| index(name)).collect();
            format!(r#","indexes":[{}]"#, names.join(","))
        };
        let all = LogIndex::ALL.map(LogIndex::as_str);
        assert_eq!(all, ["ids", "kinds", "runs", "sessions"]);
        for names in [&all[..], &["kinds"], &["ids", "sessions"]] {
            round_trip(&of(&[row(17)], &list(names)));
            round_trip(&of(&[], &list(names)));
        }
        for (indexes, why) in [
            (String::new(), "neither a row nor an index"),
            (list(&["kinds", "ids"]), "out of their order"),
            (list(&["kinds", "kinds"]), "one twice"),
        ] {
            assert_eq!(
                read(&of(&[], &indexes)).unwrap_err(),
                EventError::Loss,
                "{why}"
            );
        }
        let empty = read(&of(&[row(17)], &list(&[]))).unwrap_err();
        assert_eq!(empty, EventError::Loss, "a list that names none");
        read(&of(&[row(17)], &list(&["nodes"]))).expect_err("no index of Hive");
    }

    #[test]
    fn nobody_but_a_person_accepts_a_loss_and_no_session_takes_part() {
        for actor in ["null", RULE] {
            let error = read(&accepted(&[row(17)], actor, Depth::Installation)).unwrap_err();
            assert!(
                matches!(error, EventError::Actor | EventError::NoActor),
                "log.loss_accepted with the actor {actor} is read: {error:?}. Only a person accepts a loss: hold that in the kind's check in src/event/log.rs"
            );
        }
        for depth in [Depth::Run, Depth::Agent, Depth::Session, Depth::Turn] {
            let whole = accepted(&[row(17)], PERSON, depth);
            assert_eq!(read(&whole).unwrap_err(), EventError::TooDeep, "{depth:?}");
        }
    }

    /// It ends a question to the person, and what a hook, a stream, a transcript or a source of a later build
    /// says ends none.
    #[test]
    fn hive_alone_says_that_a_loss_was_accepted() {
        let whole = accepted(&[row(17)], PERSON, Depth::Installation);
        let sources = HARNESS_SOURCES.iter().map(Source::as_str);
        for source in sources.chain(["api"]) {
            let other = whole.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&other).unwrap_err(),
                EventError::Loss,
                "log.loss_accepted from the source {source} is read. Only Hive writes it: hold that in the kind's check in src/event/log.rs"
            );
        }
        assert_eq!(
            EventError::Loss.to_string(),
            "only Hive says that lost events were accepted, and it names a row or an index at least, the rows in the order of the log and the indexes in theirs, each once"
        );
    }

    #[test]
    fn a_mark_is_that_of_its_bytes_and_64_lowercase_digits_after_its_scheme() {
        let mark = LossMark::of(b"test");
        assert_eq!(mark.as_str(), MARK);
        assert_eq!(LossMark::try_from(MARK.to_owned()), Ok(mark.clone()));
        assert_ne!(LossMark::of(b"tesu"), mark);
        let digits = &MARK["sha256:".len()..];
        for text in [
            digits.to_owned(),
            format!("sha256:{}", digits.to_uppercase()),
            format!("sha256:{}", &digits[1..]),
            format!("sha256:{digits}0"),
            format!("keyed:{digits}"),
            String::new(),
        ] {
            assert_eq!(
                LossMark::try_from(text.clone()),
                Err(LossMarkError),
                "{text}"
            );
        }
    }
}
