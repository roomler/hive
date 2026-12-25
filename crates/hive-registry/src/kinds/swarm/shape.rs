//! What stands behind a key of a swarm file, read so that a slip of the person is said in plain words.
//!
//! The reader of YAML says of a text in the place of a mapping that it expected the start of a mapping, and of
//! a key with nothing behind it the same. Whoever writes the file has never heard of either. So each key
//! that asks for a shape names itself, says what stands there and what has to, and shows one line that would do
//! ([`Words`]). A key with nothing behind it is a key left out. No message holds a value of the file.

use core::fmt;
use core::marker::PhantomData;
use core::str::FromStr;

use hive_core::name::{HarnessName, RoleName, SwarmName};
use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeOwned, DeserializeSeed, Deserializer};
use serde::de::{Error, MapAccess, SeqAccess, Visitor};

use super::{CoordinatorEntry, LimitsEntry, MessagesEntry, VerifyEntry, WorkerEntry};

/// What is said of a value that is no such thing.
#[derive(Clone, Copy)]
struct Words {
    /// What the value is, by its key.
    what: &'static str,
    /// What has to stand there.
    wants: &'static str,
    /// A line that would do.
    example: &'static str,
}

impl Words {
    /// The error of a value that is `found`.
    fn refuse<E: Error>(self, found: &str) -> E {
        let Self {
            what,
            wants,
            example,
        } = self;
        E::custom(format!(
            "{what} is {found} here, and has to be {wants}: `{example}`"
        ))
    }
}

/// What of YAML a key takes. Whatever it does not take is refused in its words.
trait Takes: Copy {
    /// What is made of it.
    type Made;

    /// Its words.
    fn words(self) -> Words;

    fn map<'de, A: MapAccess<'de>>(self, _: A) -> Result<Self::Made, A::Error> {
        Err(self.words().refuse("a mapping"))
    }

    fn list<'de, A: SeqAccess<'de>>(self, _: A) -> Result<Self::Made, A::Error> {
        Err(self.words().refuse("a list"))
    }

    fn text<E: Error>(self, _: &str) -> Result<Self::Made, E> {
        Err(self.words().refuse("a text"))
    }

    fn number<E: Error>(self, _: u64) -> Result<Self::Made, E> {
        Err(self.words().refuse("a number"))
    }

    /// The error of a number that is no whole one above 0. It is `found` where that is what matters.
    fn no_number<E: Error>(self, _found: &str) -> E {
        self.words().refuse("a number")
    }
}

/// What it means that nothing stands where a value may.
#[derive(Clone, Copy)]
enum Nothing {
    /// The key is left out.
    LeftOut,
    /// It is an entry of a list, and none is left out, since the places of the others go by their number.
    Refused,
}

/// Reads a value by what its key takes, and as `None` where the key is left out.
struct Seen<T>(T, Nothing);

impl<'de, T: Takes> Visitor<'de> for Seen<T> {
    type Value = Option<T::Made>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.words().wants)
    }

    fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
        match self.1 {
            Nothing::LeftOut => Ok(None),
            Nothing::Refused => Err(self.0.words().refuse("empty")),
        }
    }

    fn visit_none<E: Error>(self) -> Result<Self::Value, E> {
        self.visit_unit()
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        self.0.map(map).map(Some)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, list: A) -> Result<Self::Value, A::Error> {
        self.0.list(list).map(Some)
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Self::Value, E> {
        self.0.text(text).map(Some)
    }

    fn visit_u64<E: Error>(self, number: u64) -> Result<Self::Value, E> {
        self.0.number(number).map(Some)
    }

    fn visit_i64<E: Error>(self, number: i64) -> Result<Self::Value, E> {
        match u64::try_from(number) {
            Ok(number) => self.visit_u64(number),
            Err(_) => Err(self.0.no_number("a number below 0")),
        }
    }

    fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
        Err(self.0.no_number("no whole number"))
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
        Err(self.0.words().refuse("`true` or `false`"))
    }
}

impl<'de, T: Takes> DeserializeSeed<'de> for Seen<T> {
    type Value = Option<T::Made>;

    fn deserialize<D: Deserializer<'de>>(self, value: D) -> Result<Self::Value, D::Error> {
        value.deserialize_any(self)
    }
}

/// A key takes a mapping, which reads into `T`.
struct Mapping<T>(Words, PhantomData<T>);

impl<T> Clone for Mapping<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Mapping<T> {}

impl<T: DeserializeOwned> Takes for Mapping<T> {
    type Made = T;

    fn words(self) -> Words {
        self.0
    }

    fn map<'de, A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
        T::deserialize(MapAccessDeserializer::new(map))
    }
}

/// A key takes a list of mappings, each of which reads into `T`.
struct List<T> {
    words: Words,
    entry: Mapping<T>,
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for List<T> {}

impl<T: DeserializeOwned> Takes for List<T> {
    type Made = Vec<T>;

    fn words(self) -> Words {
        self.words
    }

    fn list<'de, A: SeqAccess<'de>>(self, mut list: A) -> Result<Vec<T>, A::Error> {
        let mut made = Vec::new();
        while let Some(entry) = list.next_element_seed(Seen(self.entry, Nothing::Refused))? {
            made.extend(entry);
        }
        Ok(made)
    }
}

/// A key takes a whole number.
#[derive(Clone, Copy)]
struct Number(Words);

impl Takes for Number {
    type Made = u32;

    fn words(self) -> Words {
        self.0
    }

    fn number<E: Error>(self, number: u64) -> Result<u32, E> {
        u32::try_from(number).map_err(|_| self.0.refuse("a number that is far too large"))
    }

    fn no_number<E: Error>(self, found: &str) -> E {
        self.0.refuse(found)
    }
}

/// A key takes a text, which reads into `T`: a name, or the text as it is. A number is none, since YAML reads
/// `007` as 7.
struct Text<T>(Words, PhantomData<T>);

impl<T> Clone for Text<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Text<T> {}

impl<T: FromStr<Err: fmt::Display>> Takes for Text<T> {
    type Made = T;

    fn words(self) -> Words {
        self.0
    }

    fn text<E: Error>(self, text: &str) -> Result<T, E> {
        text.parse().map_err(E::custom)
    }
}

/// Reads the value of a key that a file has to write.
fn needed<'de, T: Takes, D: Deserializer<'de>>(
    key: &'static str,
    takes: T,
    value: D,
) -> Result<T::Made, D::Error> {
    let made = Seen(takes, Nothing::LeftOut).deserialize(value)?;
    made.ok_or_else(|| D::Error::missing_field(key))
}

/// `coordinator`.
pub(super) fn coordinator<'de, D: Deserializer<'de>>(
    value: D,
) -> Result<CoordinatorEntry, D::Error> {
    let words = Words {
        what: "`coordinator`",
        wants: "its role in braces",
        example: "coordinator: { role: coordinator }",
    };
    needed("coordinator", Mapping(words, PhantomData), value)
}

/// `workers`.
pub(super) fn workers<'de, D: Deserializer<'de>>(value: D) -> Result<Vec<WorkerEntry>, D::Error> {
    let takes = List {
        words: Words {
            what: "`workers`",
            wants: "a list with an entry for each role",
            example: "workers: [{ role: writer, max: 3 }]",
        },
        entry: Mapping(
            Words {
                what: "an entry of `workers`",
                wants: "a role and its `max` in braces",
                example: "- { role: writer, max: 3 }",
            },
            PhantomData,
        ),
    };
    needed("workers", takes, value)
}

/// `verify`.
pub(super) fn verify<'de, D: Deserializer<'de>>(value: D) -> Result<Vec<VerifyEntry>, D::Error> {
    let takes = List {
        words: Words {
            what: "`verify`",
            wants: "a list with an entry for each check",
            example: "verify: [{ role: reviewer, on: writer.done }]",
        },
        entry: Mapping(
            Words {
                what: "an entry of `verify`",
                wants: "the role that checks and what it checks, in braces",
                example: "- { role: reviewer, on: writer.done }",
            },
            PhantomData,
        ),
    };
    Ok(Seen(takes, Nothing::LeftOut)
        .deserialize(value)?
        .unwrap_or_default())
}

/// `limits`.
pub(super) fn limits<'de, D: Deserializer<'de>>(value: D) -> Result<LimitsEntry, D::Error> {
    let words = Words {
        what: "`limits`",
        wants: "one or more limits in braces",
        example: "limits: { concurrent: 3, budget_usd: 40 }",
    };
    let made = Seen(Mapping(words, PhantomData), Nothing::LeftOut).deserialize(value)?;
    Ok(made.unwrap_or_default())
}

/// `messages`.
pub(super) fn messages<'de, D: Deserializer<'de>>(value: D) -> Result<MessagesEntry, D::Error> {
    let words = Words {
        what: "`messages`",
        wants: "one or both of its bounds in braces",
        example: "messages: { waiting: 20, exchanged: 10 }",
    };
    let made = Seen(Mapping(words, PhantomData), Nothing::LeftOut).deserialize(value)?;
    Ok(made.unwrap_or_default())
}

/// `name` of the swarm.
pub(super) fn name<'de, D: Deserializer<'de>>(value: D) -> Result<Option<SwarmName>, D::Error> {
    let words = Words {
        what: "`name`",
        wants: "the name of the file without `.yaml`, in quotes where it is a number",
        example: "name: delivery",
    };
    Seen(Text(words, PhantomData), Nothing::LeftOut).deserialize(value)
}

/// `description` of the swarm.
pub(super) fn description<'de, D: Deserializer<'de>>(value: D) -> Result<Option<String>, D::Error> {
    let words = Words {
        what: "`description`",
        wants: "one line of text, in quotes where it is a number",
        example: "description: Plans, writes and reviews a change",
    };
    Seen(Text(words, PhantomData), Nothing::LeftOut).deserialize(value)
}

/// A name of a role, which a file has to write.
pub(super) fn role<'de, D: Deserializer<'de>>(value: D) -> Result<RoleName, D::Error> {
    let words = Words {
        what: "`role`",
        wants: "the name of one role, in quotes where it is a number",
        example: "role: writer",
    };
    needed("role", Text(words, PhantomData), value)
}

/// `harness` of a check.
pub(super) fn harness<'de, D: Deserializer<'de>>(
    value: D,
) -> Result<Option<HarnessName>, D::Error> {
    let words = Words {
        what: "`harness`",
        wants: "the name of one harness, or `other-family`",
        example: "harness: other-family",
    };
    Seen(Text(words, PhantomData), Nothing::LeftOut).deserialize(value)
}

/// `on` of a check.
pub(super) fn on<'de, D: Deserializer<'de>>(value: D) -> Result<String, D::Error> {
    let words = Words {
        what: "`on`",
        wants: "one role of `workers` and `.done`",
        example: "on: writer.done",
    };
    needed("on", Text(words, PhantomData), value)
}

/// The words of a key whose value is a whole number.
const fn whole(what: &'static str, example: &'static str) -> Number {
    Number(Words {
        what,
        wants: "a whole number without quotes",
        example,
    })
}

/// `max` of a role.
pub(super) fn max<'de, D: Deserializer<'de>>(value: D) -> Result<u32, D::Error> {
    needed("max", whole("`max`", "max: 3"), value)
}

/// `limits.depth`.
pub(super) fn depth<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    Seen(whole("`depth`", "depth: 2"), Nothing::LeftOut).deserialize(value)
}

/// `limits.concurrent`.
pub(super) fn concurrent<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    Seen(whole("`concurrent`", "concurrent: 3"), Nothing::LeftOut).deserialize(value)
}

/// `limits.workers`.
pub(super) fn most_workers<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    let number = whole("`limits.workers`", "limits: { workers: 40 }");
    Seen(number, Nothing::LeftOut).deserialize(value)
}

/// `messages.waiting`.
pub(super) fn waiting<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    Seen(whole("`waiting`", "waiting: 20"), Nothing::LeftOut).deserialize(value)
}

/// `messages.exchanged`.
pub(super) fn exchanged<'de, D: Deserializer<'de>>(value: D) -> Result<Option<u32>, D::Error> {
    Seen(whole("`exchanged`", "exchanged: 10"), Nothing::LeftOut).deserialize(value)
}
