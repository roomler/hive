//! Values as a definition file writes them, read the same way in every format: an amount of
//! money, a day, and a name that has no name type of its own in `hive-core`. Each reads with one
//! message for every value that is none, and names no value it was given (the module doc of
//! `crate::problem`).

use schemars::JsonSchema;

/// An amount of US dollars as a file writes it: a whole number, a decimal, or a decimal text. The
/// project's limits and the price table read money so. It is read by hand, with one message for
/// every value that is none: "an amount of US dollars, as 40, 0.3 or \"0.30\"".
#[derive(Clone, PartialEq, Debug, serde::Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Amount {
    /// A whole number of dollars.
    Whole(u64),
    /// A decimal, read by its shortest spelling.
    Decimal(f64),
    /// A decimal text, as `"0.30"`.
    Text(String),
}

impl<'de> serde::Deserialize<'de> for Amount {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(AmountVisitor)
    }
}

/// What every amount that is none is refused with.
const AMOUNT: &str = "an amount of US dollars, as 40, 0.3 or \"0.30\"";

/// The visitor of an [`Amount`]: a whole number from 0, a decimal or a decimal text, each of
/// which is money.
struct AmountVisitor;

impl AmountVisitor {
    /// The amount where it is money, or the error of a value that is none.
    fn money<E: serde::de::Error>(
        &self,
        amount: Amount,
        found: serde::de::Unexpected<'_>,
    ) -> Result<Amount, E> {
        match amount.money() {
            Ok(_) => Ok(amount),
            Err(_) => Err(E::invalid_value(found, self)),
        }
    }
}

impl serde::de::Visitor<'_> for AmountVisitor {
    type Value = Amount;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(AMOUNT)
    }

    fn visit_u64<E: serde::de::Error>(self, whole: u64) -> Result<Amount, E> {
        self.money(Amount::Whole(whole), serde::de::Unexpected::Unsigned(whole))
    }

    fn visit_i64<E: serde::de::Error>(self, whole: i64) -> Result<Amount, E> {
        match u64::try_from(whole) {
            Ok(whole) => self.visit_u64(whole),
            Err(_) => Err(E::invalid_value(
                serde::de::Unexpected::Signed(whole),
                &self,
            )),
        }
    }

    fn visit_f64<E: serde::de::Error>(self, decimal: f64) -> Result<Amount, E> {
        self.money(
            Amount::Decimal(decimal),
            serde::de::Unexpected::Float(decimal),
        )
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Amount, E> {
        self.money(
            Amount::Text(text.to_owned()),
            serde::de::Unexpected::Str(text),
        )
    }
}

impl Amount {
    /// The amount as money, or why it is none.
    /// A decimal is read by its shortest spelling without an exponent, so `0.3` is 30 cents and
    /// not the float nearest to it.
    pub fn money(&self) -> Result<hive_core::cost::Money, hive_core::cost::CostError> {
        use hive_core::cost::Money;
        match self {
            Self::Whole(whole) => Money::from_dollars(&whole.to_string()),
            Self::Decimal(decimal) => Money::from_dollars(&decimal.to_string()),
            Self::Text(text) => Money::from_dollars(text),
        }
    }
}

/// A day, `YYYY-MM-DD`, as a file writes it: a date of TOML, `2026-12-01`, or a text of one,
/// `"2026-12-01"`, which is how YAML writes it. It stands for midnight UTC of the day, from 1970 on
/// ([`Day::timestamp`]). A date of TOML reaches serde as a map of one entry, which the crate
/// `toml` names `$__toml_private_datetime`, whose value is its text: the reader takes that, and
/// refuses a time, an offset and any other value with one message, "a day, as 2026-12-01". A unit
/// test reads a date of TOML through the crate, so that a version of it that hands a date over in
/// another way fails it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, JsonSchema)]
#[serde(into = "String")]
#[schemars(with = "String", extend("format" = "date"))]
pub struct Day(String);

impl Day {
    /// Midnight UTC of the day.
    pub fn timestamp(&self) -> hive_core::time::Timestamp {
        // Reading made the day only of a text whose midnight is a timestamp.
        midnight(&self.0).unwrap_or(hive_core::time::Timestamp::MIN)
    }

    /// The text of the day, `YYYY-MM-DD`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Midnight UTC of a day written `YYYY-MM-DD`, or `None` where the text is no such day.
fn midnight(text: &str) -> Option<hive_core::time::Timestamp> {
    if text.len() != 10 {
        return None;
    }
    format!("{text}T00:00:00.000Z").parse().ok()
}

/// What every day that is none is refused with.
const DAY: &str = "a day, as 2026-12-01";

/// The name under which the crate `toml` hands a date of TOML to serde, as a map of one entry.
const TOML_DATE: &str = "$__toml_private_datetime";

/// The visitor of a [`Day`]: a text, or the map of a date of TOML.
struct DayVisitor;

impl<'de> serde::de::Visitor<'de> for DayVisitor {
    type Value = Day;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(DAY)
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Day, E> {
        match midnight(text) {
            Some(_) => Ok(Day(text.to_owned())),
            None => Err(E::invalid_value(serde::de::Unexpected::Str(text), &self)),
        }
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Day, A::Error> {
        match map.next_key::<String>()? {
            Some(key) if key == TOML_DATE => {
                let text: String = map.next_value()?;
                self.visit_str(&text)
            }
            _ => Err(serde::de::Error::invalid_type(
                serde::de::Unexpected::Map,
                &self,
            )),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Day {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DayVisitor)
    }
}

impl From<Day> for String {
    fn from(day: Day) -> Self {
        day.0
    }
}

/// A text that keeps the one rule of every name of `hive-core`: 1 to 64 of `a` to `z`, `0` to
/// `9`, `-` and `_`, a letter or a digit first, and no name that Windows reserves. For what a
/// definition names that has no name type of its own in `hive-core`: a skill, a kind of task.
#[derive(
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "hive_core::name::RoleName")]
pub struct PlainName(String);

impl PlainName {
    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PlainName {
    type Error = hive_core::name::NameError;

    /// Checks the text by the one rule, as a name of `hive-core` reads it.
    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse::<hive_core::name::RoleName>()?;
        Ok(Self(text))
    }
}

impl From<PlainName> for String {
    fn from(name: PlainName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::format::{Format, read};
    use crate::problem::Code;

    #[derive(Debug, Deserialize)]
    struct Priced {
        price: Amount,
    }

    #[derive(Debug, Deserialize)]
    struct Dated {
        as_of: Day,
    }

    #[derive(Debug, Deserialize)]
    struct Named {
        skill: PlainName,
    }

    /// The fields of a text, or the code and the message of its problem.
    fn fields<T: serde::de::DeserializeOwned>(
        format: Format,
        text: &str,
    ) -> Result<T, (Code, String)> {
        read::<T>(format, text)
            .map(|read| read.fields)
            .map_err(|unread| (unread.code, unread.message))
    }

    #[test]
    fn an_amount_is_whole_decimal_or_text_in_each_format() {
        let micros = |format: Format, text: &str| {
            fields::<Priced>(format, text)
                .ok()
                .and_then(|priced| priced.price.money().ok())
                .map(hive_core::cost::Money::micros)
        };
        for format in [Format::Toml, Format::Yaml] {
            let equals = if format == Format::Toml { " = " } else { ": " };
            assert_eq!(
                micros(format, &format!("price{equals}40\n")),
                Some(40_000_000)
            );
            assert_eq!(
                micros(format, &format!("price{equals}0.3\n")),
                Some(300_000)
            );
            assert_eq!(
                micros(format, &format!("price{equals}\"0.30\"\n")),
                Some(300_000)
            );
            assert_eq!(micros(format, &format!("price{equals}0\n")), Some(0));
        }
    }

    #[test]
    fn an_amount_that_is_none_is_refused_with_one_message() {
        let refused = [
            (Format::Toml, "price = \"3,00\"\n"),
            (Format::Toml, "price = -1\n"),
            (Format::Toml, "price = -0.5\n"),
            (Format::Toml, "price = nan\n"),
            (Format::Toml, "price = true\n"),
            (Format::Toml, "price = 1e300\n"),
            (Format::Yaml, "price: \"3,00\"\n"),
            (Format::Yaml, "price: [1]\n"),
        ];
        for (format, text) in refused {
            assert_eq!(
                fields::<Priced>(format, text).map(|_| ()),
                Err((Code::WrongValue, format!("expected {AMOUNT}"))),
                "{text}"
            );
        }
    }

    #[test]
    fn a_day_is_a_date_of_toml_or_a_text() {
        let day =
            |format: Format, text: &str| fields::<Dated>(format, text).map(|dated| dated.as_of);
        let first = day(Format::Toml, "as_of = 2026-12-01\n");
        assert_eq!(first.as_ref().map(Day::as_str), Ok("2026-12-01"));
        assert_eq!(
            first.map(|day| day.timestamp().to_string()),
            Ok("2026-12-01T00:00:00.000Z".to_owned())
        );
        assert_eq!(
            day(Format::Toml, "as_of = \"2026-12-01\"\n")
                .as_ref()
                .map(Day::as_str),
            Ok("2026-12-01")
        );
        assert_eq!(
            day(Format::Yaml, "as_of: 2026-12-01\n")
                .as_ref()
                .map(Day::as_str),
            Ok("2026-12-01")
        );
        for (format, text) in [
            (Format::Toml, "as_of = 2026-12-01T10:00:00Z\n"),
            (Format::Toml, "as_of = 2026-12-01T10:00:00\n"),
            (Format::Toml, "as_of = 10:00:00\n"),
            (Format::Toml, "as_of = \"2026-02-30\"\n"),
            (Format::Toml, "as_of = \"1969-12-31\"\n"),
            (Format::Toml, "as_of = 20261201\n"),
            (Format::Yaml, "as_of: 2026-12-1\n"),
            (Format::Yaml, "as_of: {a: 1}\n"),
        ] {
            assert_eq!(
                day(format, text).map(|_| ()),
                Err((Code::WrongValue, format!("expected {DAY}"))),
                "{text}"
            );
        }
    }

    #[test]
    fn a_plain_name_keeps_the_rule_of_a_name() {
        assert_eq!(
            fields::<Named>(Format::Toml, "skill = \"review-code\"\n")
                .map(|named| named.skill.as_str().to_owned()),
            Ok("review-code".to_owned())
        );
        for format in [Format::Toml, Format::Yaml] {
            let equals = if format == Format::Toml { " = " } else { ": " };
            let refused = fields::<Named>(format, &format!("skill{equals}\"Not A Name\"\n"));
            assert_eq!(
                refused.as_ref().map_err(|(code, _)| *code).map(|_| ()),
                Err(Code::WrongValue)
            );
            assert!(
                refused.is_err_and(|(_, message)| !message.contains("Not A Name")),
                "{format:?}"
            );
        }
    }
}
