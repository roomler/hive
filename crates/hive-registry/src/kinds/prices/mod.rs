//! The price table: `prices.toml`, shipped with Hive and laid under the installation's own in the
//! home.
//!
//! ```toml
//! # ~/.hive/prices.toml
//! as_of = 2026-12-13
//! neutral = { inference_geo = "global", speed = ["standard", "normal"] }
//!
//! [[model]]
//! names = ["claude-haiku-5-5"]
//! window = 1000000
//!
//! [[model.price]]
//! from = 2026-12-01
//! input = "0.10"
//! output = "0.50"
//! cache_read = "0.01"
//! cache_write = { "5m" = "0.125", "1h" = "0.20" }
//!
//! [[model.price]]
//! from = 2026-12-01
//! prompt_above = 100000
//! input = "0.50"
//! output = "2.50"
//!
//! [[use]]
//! unit = "web_search_requests"
//! from = 2026-12-01
//! per_million = "10000"
//! ```
//!
//! # Rules of one file
//!
//! - Every amount is US dollars per million tokens, or per million uses for a `[[use]]`: a whole
//!   number, a decimal, or a decimal text, as `Money::from_dollars` reads it.
//! - `as_of` and every `from` are days, `YYYY-MM-DD` (`crate::value::Day`), read as midnight UTC.
//! - A `[[model]]` lists every spelling by which a harness names the model, one at least, and its
//!   prices hold for each spelling: the table of `hive-core` keys its rows on the spelling a
//!   harness wrote. A spelling is written once in a file, or it is `duplicate_name`. `window` is
//!   the context window in tokens, the same for each spelling.
//! - A `[[model.price]]` gives the price of each token class it names, one at least, from `from`
//!   on, under the conditions of `when` (a table of a name and a setting each), and for prompts
//!   longer than `prompt_above` tokens where that is written. A class left out has no row there.
//! - `cache_write` names the lifetime of each price, as `5m` or `1h`: a whole number and `s`, `m`
//!   or `h`.
//! - A name or a setting of a condition, and the unit of a use, is printable text without spaces,
//!   as the harness reports it.
//! - `neutral` names each condition that changes no price with its setting, or with a list of its
//!   settings where a harness writes one setting in more than one word, as
//!   `speed = ["standard", "normal"]`. A list names one setting at least and each setting once, or
//!   it is `wrong_value` at the setting, which names the first by its index in the list.
//! - The rows that a file gives make a `PriceTable` of `hive-core`, whose checks hold: two prices
//!   of one key from one day are `prices` at the second, naming the first by its path.
//!
//! # Rules across files
//!
//! - The home's table is laid over the shipped one (`PriceTable::laid_over`), and [`of`] gives the
//!   result. A home table that cannot be laid over it is `prices`. The neutral settings of both
//!   tables join, so a home table that lists a setting of a name adds it to the shipped ones.
//!
//! The shipped file is `shipped.toml` beside this module, dated, and carries every spelling of the
//! models of the harnesses that Hive ships an adapter for. B10 prices requests with [`of`], and
//! reads windows with [`PriceList::window`].

use std::collections::BTreeMap;

use hive_core::cost::{
    CacheLifetime, Condition, Count, MAX_EXACT, Money, PriceTable, PriceTableFields, TokenClass,
    TokenRow, UseRow,
};
use hive_core::id::ExternalId;
use hive_core::placement::DialSetting;
use hive_core::time::{Duration, Timestamp};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern, Shipped};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};
use crate::value::{Amount, Day};

/// The kind of the price table.
#[derive(Clone, Copy, Debug, Default)]
pub struct PricesKind;

/// The file that Hive ships.
const SHIPPED: &[Shipped] = &[Shipped {
    path: "prices.toml",
    text: include_str!("shipped.toml"),
}];

/// What an amount that is no money is refused with, as the reader of an [`Amount`] refuses one.
const AMOUNT: &str = "expected an amount of US dollars, as 40, 0.3 or \"0.30\"";

impl Kind for PricesKind {
    type Fields = PricesFile;
    type Definition = PriceList;
    const NAME: &'static str = "prices";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: &[Pattern {
                scope: Scope::Installation,
                glob: "prices.toml",
            }],
        }
    }

    fn make(&self, fields: PricesFile, file: &FileOf<'_>) -> Result<PriceList, Vec<Problem>> {
        let mut problems = Vec::new();
        let neutral = neutral_of(&fields.neutral, file, &mut problems);
        let mut made = Made::default();
        for (index, model) in fields.models.iter().enumerate() {
            made.model(model, &Places::item("model", index), file, &mut problems);
        }
        for (index, entry) in fields.uses.iter().enumerate() {
            made.use_row(entry, &Places::item("use", index), file, &mut problems);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let table = PriceTable::new(PriceTableFields {
            as_of: fields.as_of.timestamp(),
            neutral,
            tokens: made.tokens,
            uses: made.uses.into_iter().map(|(row, _)| row).collect(),
        })
        .map_err(|error| {
            vec![file.problem(
                "",
                Code::Prices,
                format!("the rows of this file make no price table: {error}"),
            )]
        })?;
        Ok(PriceList {
            table,
            windows: made.windows,
        })
    }

    fn shipped(&self) -> &'static [Shipped] {
        SHIPPED
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let all = snapshot.all::<PricesKind>();
        let Some(shipped) = all.iter().find(|one| one.origin == Origin::Shipped) else {
            return;
        };
        for own in all.iter().filter(|one| one.origin != Origin::Shipped) {
            if let Err(error) = own.definition.table.laid_over(&shipped.definition.table) {
                problems.push(snapshot.problem(
                    &own.origin,
                    &own.path,
                    "",
                    Code::Prices,
                    format!(
                        "this table cannot be laid over the table that Hive ships, so the shipped one holds alone: {error}"
                    ),
                ));
            }
        }
    }
}

/// What a price of a model holds for: one price holds for each.
type Priced = (TokenClass, Vec<Condition>, Option<u64>, Timestamp);

/// The rows that a file makes, those of the uses with the path of the entry that wrote it, and the windows.
#[derive(Default)]
struct Made {
    /// Each spelling of a model, with the path of the first entry that names it.
    spellings: BTreeMap<String, String>,
    tokens: Vec<TokenRow>,
    uses: Vec<(UseRow, String)>,
    windows: BTreeMap<String, Count>,
}

impl Made {
    /// The rows of one `[[model]]`, at `at`.
    fn model(
        &mut self,
        model: &ModelEntry,
        at: &str,
        file: &FileOf<'_>,
        problems: &mut Vec<Problem>,
    ) {
        let names_at = Places::key(at, "names");
        if model.names.is_empty() {
            problems.push(file.problem(
                &names_at,
                Code::WrongValue,
                "expected every spelling by which a harness names the model, one at least",
            ));
        }
        let mut spellings = Vec::new();
        for (index, name) in model.names.iter().enumerate() {
            let name_at = Places::item(&names_at, index);
            match DialSetting::try_from(name.clone()) {
                Err(_) => problems.push(file.problem(
                    &name_at,
                    Code::WrongValue,
                    "expected the spelling of a model as a harness writes it: printable text without spaces, of 1 to 128 characters",
                )),
                Ok(spelling) => match self.spellings.get(name) {
                    Some(first) => problems.push(file.problem(
                        &name_at,
                        Code::DuplicateName,
                        format!(
                            "each spelling of a model is written once in a file, and `{first}` above names this one"
                        ),
                    )),
                    None => {
                        self.spellings.insert(name.clone(), name_at);
                        spellings.push(spelling);
                    }
                },
            }
        }
        if let Some(window) = model.window {
            match Count::new(window) {
                Ok(window) => {
                    for spelling in &spellings {
                        self.windows.insert(spelling.as_str().to_owned(), window);
                    }
                }
                Err(_) => problems.push(file.problem(
                    &Places::key(at, "window"),
                    Code::WrongValue,
                    "expected the context window in tokens, a whole number below 2^53",
                )),
            }
        }
        // A spelling is written once in a file, so the prices of this model alone can meet.
        let mut firsts = BTreeMap::new();
        let prices_at = Places::key(at, "price");
        for (index, price) in model.prices.iter().enumerate() {
            let price_at = Places::item(&prices_at, index);
            self.price(price, (&spellings, &mut firsts), &price_at, file, problems);
        }
    }

    /// The rows of one `[[model.price]]` for each spelling of its model, at `at`. `firsts` holds the path of
    /// the first price of the model for each class, conditions, length of prompt and day.
    fn price(
        &mut self,
        price: &PriceEntry,
        (spellings, firsts): (&[DialSetting], &mut BTreeMap<Priced, String>),
        at: &str,
        file: &FileOf<'_>,
        problems: &mut Vec<Problem>,
    ) {
        let conditions = conditions_of(&price.when, &Places::key(at, "when"), file, problems);
        if price.prompt_above.is_some_and(|above| above > MAX_EXACT) {
            problems.push(file.problem(
                &Places::key(at, "prompt_above"),
                Code::WrongValue,
                "expected a number of prompt tokens, a whole number below 2^53",
            ));
        }
        let mut classes: Vec<(TokenClass, Money)> = Vec::new();
        let plain = [
            ("input", TokenClass::Input {}, &price.input),
            ("output", TokenClass::Output {}, &price.output),
            ("cache_read", TokenClass::CacheRead {}, &price.cache_read),
        ];
        for (key, class, amount) in plain {
            if let Some(amount) = amount
                && let Some(money) = money_at(amount, &Places::key(at, key), file, problems)
            {
                classes.push((class, money));
            }
        }
        let writes_at = Places::key(at, "cache_write");
        for (lifetime, amount) in &price.cache_write {
            let lifetime_at = Places::key(&writes_at, lifetime);
            let Some(lifetime) = lifetime_of(lifetime) else {
                problems.push(file.problem(
                    &lifetime_at,
                    Code::WrongValue,
                    "expected the lifetime of a write to the cache: a whole number above 0 and `s`, `m` or `h`, as `5m` or `1h`",
                ));
                continue;
            };
            if let Some(money) = money_at(amount, &lifetime_at, file, problems) {
                classes.push((TokenClass::CacheWrite { lifetime }, money));
            }
        }
        if price.input.is_none()
            && price.output.is_none()
            && price.cache_read.is_none()
            && price.cache_write.is_empty()
        {
            problems.push(file.problem(
                at,
                Code::MissingKey,
                "a price names the price of one class of tokens at least: `input`, `output`, `cache_read` or `cache_write`",
            ));
        }
        let from = price.from.timestamp();
        if spellings.is_empty() {
            return;
        }
        let mut twice = None;
        classes.retain(|(class, _)| {
            let priced = (*class, conditions.clone(), price.prompt_above, from);
            let first = firsts.get(&priced).cloned();
            if first.is_none() {
                firsts.insert(priced, at.to_owned());
            }
            let is_first = first.is_none();
            twice = twice.take().or(first);
            is_first
        });
        for spelling in spellings {
            self.tokens
                .extend(classes.iter().map(|(class, per_million)| TokenRow {
                    model: spelling.clone(),
                    class: *class,
                    conditions: conditions.clone(),
                    prompt_above: price.prompt_above,
                    from,
                    per_million: *per_million,
                }));
        }
        if let Some(first) = twice {
            problems.push(file.problem(
                at,
                Code::Prices,
                format!(
                    "`{first}` prices a class of tokens of this model under the same conditions and length of prompt from the same day, and one price holds there"
                ),
            ));
        }
    }

    /// The row of one `[[use]]`, at `at`.
    fn use_row(
        &mut self,
        entry: &UseEntry,
        at: &str,
        file: &FileOf<'_>,
        problems: &mut Vec<Problem>,
    ) {
        let unit = ExternalId::try_from(entry.unit.clone());
        if unit.is_err() {
            problems.push(file.problem(
                &Places::key(at, "unit"),
                Code::WrongValue,
                "expected the unit of a use as the harness names it: printable text without spaces, of 1 to 256 characters",
            ));
        }
        let per_million = money_at(
            &entry.per_million,
            &Places::key(at, "per_million"),
            file,
            problems,
        );
        let (Ok(unit), Some(per_million)) = (unit, per_million) else {
            return;
        };
        let from = entry.from.timestamp();
        let first = self
            .uses
            .iter()
            .find(|(other, _)| other.unit == unit && other.from == from);
        if let Some((_, first)) = first {
            problems.push(file.problem(
                at,
                Code::Prices,
                format!("`{first}` prices this unit from the same day, and one price holds there"),
            ));
            return;
        }
        self.uses.push((
            UseRow {
                unit,
                from,
                per_million,
            },
            at.to_owned(),
        ));
    }
}

/// What a condition that is no such text is refused with.
const CONDITION: &str = "expected a condition as the harness reports it: a name and a setting, each printable text without spaces, of 1 to 256 characters";

/// The conditions that change no price, each name with each of its settings, sorted by name and
/// setting as the table of `hive-core` asks. A name or a setting that is no such text, a list of no
/// setting and a setting listed twice are each a `wrong_value` problem, at the name or at the
/// setting, and the setting listed twice names the first by its index in the list.
fn neutral_of(
    written: &BTreeMap<String, NeutralSettings>,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Vec<Condition> {
    let mut conditions = Vec::new();
    for (name, settings) in written {
        let name_at = Places::key("neutral", name);
        let Ok(name) = ExternalId::try_from(name.clone()) else {
            problems.push(file.problem(&name_at, Code::WrongValue, CONDITION));
            continue;
        };
        // Each setting with its place and its index in the list, which a message names, as the
        // place holds the name of the condition, a key of the file.
        let listed: Vec<(String, usize, &String)> = match settings {
            NeutralSettings::One(setting) => vec![(name_at.clone(), 0, setting)],
            NeutralSettings::List(list) => list
                .iter()
                .enumerate()
                .map(|(index, setting)| (Places::item(&name_at, index), index, setting))
                .collect(),
        };
        if listed.is_empty() {
            problems.push(file.problem(
                &name_at,
                Code::WrongValue,
                "expected the settings of a condition that change no price: a setting, or a list of one setting at least",
            ));
        }
        let mut firsts: BTreeMap<&String, usize> = BTreeMap::new();
        for (setting_at, index, setting) in listed {
            if let Some(first) = firsts.get(setting) {
                problems.push(file.problem(
                    &setting_at,
                    Code::WrongValue,
                    format!(
                        "each setting of a condition that changes no price is listed once, and the setting at `[{first}]` of this list names this one"
                    ),
                ));
                continue;
            }
            match ExternalId::try_from(setting.clone()) {
                Ok(text) => conditions.push(Condition {
                    name: name.clone(),
                    setting: text,
                }),
                Err(_) => problems.push(file.problem(&setting_at, Code::WrongValue, CONDITION)),
            }
            firsts.insert(setting, index);
        }
    }
    conditions.sort();
    conditions
}

/// The conditions of a table of names and settings, sorted by name as the table of `hive-core`
/// asks, with a `wrong_value` problem for each name or setting that is no such text.
fn conditions_of(
    written: &BTreeMap<String, String>,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Vec<Condition> {
    let mut conditions = Vec::new();
    for (name, setting) in written {
        match (
            ExternalId::try_from(name.clone()),
            ExternalId::try_from(setting.clone()),
        ) {
            (Ok(name), Ok(setting)) => conditions.push(Condition { name, setting }),
            _ => problems.push(file.problem(&Places::key(at, name), Code::WrongValue, CONDITION)),
        }
    }
    conditions
}

/// The money of an amount, or a `wrong_value` problem at `at`.
fn money_at(
    amount: &Amount,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Money> {
    let money = amount.money().ok();
    if money.is_none() {
        problems.push(file.problem(at, Code::WrongValue, AMOUNT));
    }
    money
}

/// The lifetime of a write to the cache written as a whole number above 0 and `s`, `m` or `h`.
fn lifetime_of(text: &str) -> Option<CacheLifetime> {
    let (number, seconds) = [("s", 1), ("m", 60), ("h", 3_600)]
        .into_iter()
        .find_map(|(unit, seconds)| Some((text.strip_suffix(unit)?, seconds)))?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let millis = number
        .parse::<u64>()
        .ok()?
        .checked_mul(seconds)?
        .checked_mul(1_000)?;
    CacheLifetime::new(Duration::from_millis(millis).ok()?).ok()
}

/// A price table as it is written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PricesFile {
    /// The date of the table.
    pub as_of: Day,
    /// The conditions that change no price, by name: a setting, or a list of settings.
    #[serde(default)]
    pub neutral: BTreeMap<String, NeutralSettings>,
    /// The models.
    #[serde(default, rename = "model")]
    pub models: Vec<ModelEntry>,
    /// The uses that are no tokens.
    #[serde(default, rename = "use")]
    pub uses: Vec<UseEntry>,
}

/// The settings of one condition that change no price, as a file writes them: a setting, as
/// `speed = "standard"`, or a list of settings, as `speed = ["standard", "normal"]`, where a
/// harness writes one setting in more than one word. It is read by hand, with one message for every
/// value that is neither.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum NeutralSettings {
    /// One setting.
    One(String),
    /// A list of settings, one at least and each once.
    List(#[schemars(length(min = 1), extend("uniqueItems" = true))] Vec<String>),
}

impl<'de> Deserialize<'de> for NeutralSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SettingsVisitor)
    }
}

/// The visitor of [`NeutralSettings`]: a text, or a list of texts.
struct SettingsVisitor;

impl<'de> serde::de::Visitor<'de> for SettingsVisitor {
    type Value = NeutralSettings;

    fn expecting(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("a setting of a condition, as \"standard\", or a list of settings, as [\"standard\", \"normal\"]")
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<NeutralSettings, E> {
        Ok(NeutralSettings::One(text.to_owned()))
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(
        self,
        mut seq: A,
    ) -> Result<NeutralSettings, A::Error> {
        let mut settings = Vec::new();
        while let Some(setting) = seq.next_element::<String>()? {
            settings.push(setting);
        }
        Ok(NeutralSettings::List(settings))
    }
}

/// One model as it is written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelEntry {
    /// Every spelling by which a harness names it.
    pub names: Vec<String>,
    /// Its context window, in tokens.
    pub window: Option<u64>,
    /// Its prices.
    #[serde(default, rename = "price")]
    pub prices: Vec<PriceEntry>,
}

/// The prices of a model from a date, under conditions, as they are written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PriceEntry {
    /// From when.
    pub from: Day,
    /// The conditions, by name and setting.
    #[serde(default)]
    pub when: BTreeMap<String, String>,
    /// The length of prompt above which these prices hold, in tokens.
    pub prompt_above: Option<u64>,
    /// Input tokens.
    pub input: Option<Amount>,
    /// Output tokens.
    pub output: Option<Amount>,
    /// Tokens read from the cache.
    pub cache_read: Option<Amount>,
    /// Tokens written to the cache, by lifetime.
    #[serde(default)]
    pub cache_write: BTreeMap<String, Amount>,
}

/// A use that is no token as it is written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseEntry {
    /// The unit, as the harness reports it.
    pub unit: String,
    /// From when.
    pub from: Day,
    /// The price per million uses.
    pub per_million: Amount,
}

/// A price table as the registry loaded it, with the windows of its models.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PriceList {
    /// The table of `hive-core`.
    pub table: PriceTable,
    /// The context window of each spelling of a model, by the spelling.
    pub windows: BTreeMap<String, Count>,
}

impl PriceList {
    /// The context window of a model, by the spelling a harness wrote, where the table names it.
    /// It is what B10's `Windows` asks of a model.
    pub fn window(&self, model: &DialSetting) -> Option<Count> {
        self.windows.get(model.as_str()).copied()
    }

    /// The date of the table.
    pub fn as_of(&self) -> Timestamp {
        self.table.as_of
    }
}

/// The price table of a snapshot: the home's laid over the shipped one, or the shipped one where
/// the home has none or its table does not load or lay over. A window of the home's table stands
/// over the shipped one of the same spelling.
pub fn of(snapshot: &Snapshot) -> Option<PriceList> {
    let all = snapshot.all::<PricesKind>();
    let shipped = all
        .iter()
        .find(|one| one.origin == Origin::Shipped)
        .map(|one| &one.definition);
    let home = all
        .iter()
        .find(|one| matches!(one.origin, Origin::Root(Root::Home(_))))
        .map(|one| &one.definition);
    match (home, shipped) {
        (Some(home), Some(shipped)) => Some(match home.table.laid_over(&shipped.table) {
            Ok(table) => {
                let mut windows = shipped.windows.clone();
                windows.extend(
                    home.windows
                        .iter()
                        .map(|(name, window)| (name.clone(), *window)),
                );
                PriceList { table, windows }
            }
            Err(_) => shipped.clone(),
        }),
        (Some(one), None) | (None, Some(one)) => Some(one.clone()),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use hive_core::cost::{Billing, BillingFields, CacheWrite, TokenCountFields, TokenCounts};

    use super::*;
    use crate::file::{FilePath, Memory};
    use crate::kind::Kinds;
    use crate::registry::load;

    /// The home of a test.
    fn home() -> Root {
        Root::Home(PathBuf::from("home"))
    }

    /// The snapshot of a home that holds a price table of this text, beside the shipped one.
    fn with_home(text: &str) -> Snapshot {
        let memory = Memory::new();
        memory.write(&PathBuf::from("home").join("prices.toml"), text.as_bytes());
        load(&Kinds::new().with(PricesKind), &[home()], &memory)
    }

    /// The line, the column and the code of each problem.
    fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
        snapshot
            .problems()
            .iter()
            .map(|problem| (problem.line, problem.column, problem.code))
            .collect()
    }

    /// The table of the home.
    fn own(snapshot: &Snapshot) -> PriceList {
        let path = FilePath::new("prices.toml").unwrap_or_else(|| panic!("a path"));
        match snapshot.find::<PricesKind>(&Origin::Root(home()), &path) {
            Some(one) => one.definition.clone(),
            None => panic!("the table did not load: {:?}", snapshot.problems()),
        }
    }

    fn model(text: &str) -> DialSetting {
        DialSetting::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text} is a model"))
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap_or_else(|_| panic!("{text} is a time"))
    }

    fn dollars(text: &str) -> Money {
        Money::from_dollars(text).unwrap_or_else(|_| panic!("{text} is money"))
    }

    fn lifetime(minutes: u64) -> CacheLifetime {
        Duration::from_millis(minutes * 60_000)
            .ok()
            .and_then(|duration| CacheLifetime::new(duration).ok())
            .unwrap_or_else(|| panic!("a lifetime"))
    }

    /// A million tokens of each class, the cache written with the given lifetimes.
    fn million(class: TokenClass) -> TokenCounts {
        let mut fields = TokenCountFields::default();
        let count = Count::new(1_000_000).unwrap_or_else(|_| panic!("a count"));
        match class {
            TokenClass::Input {} => fields.input = count,
            TokenClass::Output {} => fields.output = count,
            TokenClass::CacheRead {} => fields.cache_read = count,
            TokenClass::CacheWrite { lifetime } => fields.cache_write.push(CacheWrite {
                lifetime,
                tokens: Count::new(1_000_000).unwrap_or_else(|_| panic!("a count")),
            }),
        }
        TokenCounts::new(fields).unwrap_or_else(|_| panic!("counts"))
    }

    /// A billing under these conditions.
    fn under(conditions: &[(&str, &str)]) -> Billing {
        let id = |text: &str| {
            ExternalId::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text} is an id"))
        };
        Billing::new(BillingFields {
            conditions: conditions
                .iter()
                .map(|(name, setting)| Condition {
                    name: id(name),
                    setting: id(setting),
                })
                .collect(),
            uses: Vec::new(),
        })
        .unwrap_or_else(|_| panic!("a billing"))
    }

    const TABLE: &str = "as_of = 2026-12-13\nneutral = { speed = \"standard\" }\n\n\
        [[model]]\nnames = [\"m-1-20250101\", \"m-1\"]\nwindow = 200000\n\n\
        [[model.price]]\nfrom = 2026-01-01\ninput = 3\noutput = \"15.00\"\ncache_read = 0.3\ncache_write = { \"5m\" = \"3.75\", \"1h\" = 6 }\n\n\
        [[model.price]]\nfrom = 2026-01-01\nprompt_above = 100000\ninput = 6\n\n\
        [[model.price]]\nfrom = 2026-01-01\nwhen = { speed = \"fast\" }\ninput = 9\n\n\
        [[use]]\nunit = \"web_search_requests\"\nfrom = 2026-01-01\nper_million = \"10000\"\n";

    #[test]
    fn a_price_table_gives_rows_for_each_spelling_and_class() {
        let snapshot = with_home(TABLE);
        assert_eq!(snapshot.problems(), &[]);
        let list = own(&snapshot);
        // Two spellings, and five classes, one threshold and one condition each.
        assert_eq!(list.table.tokens.len(), 2 * (5 + 1 + 1));
        assert_eq!(list.table.uses.len(), 1);
        assert_eq!(list.as_of(), at("2026-12-13T00:00:00.000Z"));
        assert_eq!(list.table.neutral.len(), 1);
        for spelling in ["m-1-20250101", "m-1"] {
            assert_eq!(list.window(&model(spelling)).map(Count::get), Some(200_000));
            let one = |class: TokenClass, billing: &Billing| {
                list.table
                    .cost(
                        &model(spelling),
                        at("2026-06-01T00:00:00.000Z"),
                        &million(class),
                        billing,
                    )
                    .unwrap_or_else(|error| panic!("{spelling} {class:?}: {error}"))
            };
            let standard = under(&[("speed", "standard")]);
            assert_eq!(one(TokenClass::Input {}, &standard), dollars("6"));
            assert_eq!(one(TokenClass::Output {}, &standard), dollars("15"));
            // The threshold is of input alone: a long prompt read from the cache keeps its price.
            assert_eq!(one(TokenClass::CacheRead {}, &standard), dollars("0.3"));
            assert_eq!(
                one(
                    TokenClass::CacheWrite {
                        lifetime: lifetime(60)
                    },
                    &standard
                ),
                dollars("6")
            );
            assert_eq!(one(TokenClass::Output {}, &Billing::NONE), dollars("15"));
            assert_eq!(
                one(
                    TokenClass::CacheWrite {
                        lifetime: lifetime(5)
                    },
                    &Billing::NONE
                ),
                dollars("3.75")
            );
        }
        assert_eq!(list.window(&model("other")), None);
        // A price holds from its day on, and nothing before it.
        assert_eq!(
            list.table.cost(
                &model("m-1"),
                at("2025-12-31T00:00:00.000Z"),
                &million(TokenClass::Output {}),
                &Billing::NONE
            ),
            Err(hive_core::cost::CostError::NoPrice(TokenClass::Output {}))
        );
    }

    #[test]
    fn a_model_lists_its_spellings_each_once_in_the_file() {
        let snapshot = with_home(
            "as_of = 2026-12-13\n[[model]]\nnames = []\n[[model]]\nnames = [\"a\", \"b c\"]\n[[model]]\nnames = [\"c\", \"a\"]\n",
        );
        assert_eq!(
            said(&snapshot),
            [
                (3, 1, Code::WrongValue),
                (5, 15, Code::WrongValue),
                (7, 15, Code::DuplicateName)
            ]
        );
        let duplicate = &snapshot.problems()[2].message;
        assert!(duplicate.contains("`model[1].names[0]`"), "{duplicate}");
    }

    /// A model without a spelling is one problem, and prices nothing: two like prices of it do not meet.
    #[test]
    fn the_prices_of_a_model_without_a_spelling_meet_none() {
        let price = "[[model.price]]\nfrom = 2026-01-01\ninput = 1\n";
        let model = |names: &str| {
            let model = format!("as_of = 2026-12-13\n[[model]]\nnames = [{names}]\n");
            said(&with_home(&format!("{model}{price}{price}")))
        };
        assert_eq!(model(""), [(3, 1, Code::WrongValue)]);
        assert_eq!(model("\"m\""), [(7, 1, Code::Prices)]);
    }

    #[test]
    fn two_prices_of_one_key_from_one_day_are_prices() {
        let snapshot = with_home(
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n\
             [[model.price]]\nfrom = 2026-01-01\ninput = 1\n\
             [[model.price]]\nfrom = 2026-01-01\noutput = 2\n\
             [[model.price]]\nfrom = 2026-01-01\ninput = 3\n\
             [[model.price]]\nfrom = 2026-02-01\ninput = 4\n\
             [[use]]\nunit = \"u\"\nfrom = 2026-01-01\nper_million = 1\n\
             [[use]]\nunit = \"u\"\nfrom = 2026-01-01\nper_million = 2\n",
        );
        assert_eq!(
            said(&snapshot),
            [(10, 1, Code::Prices), (20, 1, Code::Prices)]
        );
        let messages: Vec<&str> = snapshot
            .problems()
            .iter()
            .map(|problem| problem.message.as_str())
            .collect();
        assert!(messages[0].contains("`model[0].price[0]`"), "{messages:?}");
        assert!(messages[1].contains("`use[0]`"), "{messages:?}");
    }

    #[test]
    fn a_price_names_a_class_and_its_lifetimes_and_conditions_are_read() {
        let snapshot = with_home(
            "as_of = 2026-12-13\nneutral = { \"a b\" = \"x\" }\n[[model]]\nnames = [\"m\"]\n\
             [[model.price]]\nfrom = 2026-01-01\nwhen = { speed = \"\" }\n\
             [[model.price]]\nfrom = 2026-01-01\ncache_write = { \"5m\" = 1, \"5 min\" = 2, \"0h\" = 3, \"m\" = 4 }\n",
        );
        assert_eq!(
            said(&snapshot),
            [
                (2, 13, Code::WrongValue),
                (7, 10, Code::WrongValue),
                (5, 1, Code::MissingKey),
                (10, 40, Code::WrongValue),
                (10, 27, Code::WrongValue),
                (10, 50, Code::WrongValue),
            ]
        );
        assert_eq!(
            lifetime_of("90s"),
            Duration::from_millis(90_000)
                .ok()
                .and_then(|duration| CacheLifetime::new(duration).ok())
        );
        assert_eq!(lifetime_of("1h"), Some(lifetime(60)));
        for text in [
            "",
            "h",
            "-1h",
            "+1h",
            "1d",
            "1 h",
            "0m",
            "99999999999999999h",
            "1É",
            "É",
        ] {
            assert_eq!(lifetime_of(text), None, "{text}");
        }
    }

    /// A neutral condition names a setting, as before, or a list of settings, and each of them
    /// changes no price.
    #[test]
    fn a_neutral_condition_names_a_setting_or_a_list_of_settings() {
        let snapshot = with_home(
            "as_of = 2026-12-13\nneutral = { inference_geo = \"global\", speed = [\"standard\", \"normal\"] }\n\
             [[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ninput = 3\n",
        );
        assert_eq!(snapshot.problems(), &[]);
        let list = own(&snapshot);
        let neutral: Vec<(&str, &str)> = list
            .table
            .neutral
            .iter()
            .map(|condition| (condition.name.as_str(), condition.setting.as_str()))
            .collect();
        assert_eq!(
            neutral,
            [
                ("inference_geo", "global"),
                ("speed", "normal"),
                ("speed", "standard")
            ]
        );
        for billing in [
            under(&[("inference_geo", "global"), ("speed", "normal")]),
            under(&[("speed", "standard")]),
        ] {
            assert_eq!(
                list.table.cost(
                    &model("m"),
                    at("2026-06-01T00:00:00.000Z"),
                    &million(TokenClass::Input {}),
                    &billing
                ),
                Ok(dollars("3"))
            );
        }
        // A setting alone reads as it always did.
        let one = own(&with_home(
            "as_of = 2026-12-13\nneutral = { speed = \"standard\" }\n",
        ));
        assert_eq!(
            one.table.neutral,
            [Condition {
                name: ExternalId::try_from("speed".to_owned()).unwrap_or_else(|_| panic!("a name")),
                setting: ExternalId::try_from("standard".to_owned())
                    .unwrap_or_else(|_| panic!("a setting")),
            }]
        );
    }

    /// A list of no setting, and a setting listed twice, are `wrong_value` at their place, and the
    /// problem names the file, its line and the first setting by its index in the list, and never
    /// the name of the condition, which is a key of the file.
    #[test]
    fn a_neutral_list_names_one_setting_at_least_and_each_once() {
        let snapshot = with_home(
            "as_of = 2026-12-13\nneutral = { service_tier = [\"standard\", \"flex\", \"standard\"], speed = [] }\n",
        );
        assert_eq!(
            said(&snapshot),
            [(2, 49, Code::WrongValue), (2, 62, Code::WrongValue)]
        );
        let problems = snapshot.problems();
        let twice = problems[0].to_string();
        assert!(twice.contains("prices.toml:2:49:"), "{twice}");
        assert!(
            twice.contains("the setting at `[0]` of this list"),
            "{twice}"
        );
        assert!(!twice.contains("service_tier"), "{twice}");
        let empty = problems[1].to_string();
        assert!(empty.contains("prices.toml:2:62:"), "{empty}");
        assert!(empty.contains("one setting at least"), "{empty}");
        // A table with such a list does not load, and the shipped one holds alone.
        let shipped = of(&load(
            &Kinds::new().with(PricesKind),
            &[home()],
            &Memory::new(),
        ));
        assert_eq!(of(&snapshot), shipped);
        // A setting that is no text of a harness is refused at its place in the list.
        let spaced =
            with_home("as_of = 2026-12-13\nneutral = { speed = [\"standard\", \"a b\"] }\n");
        assert_eq!(said(&spaced), [(2, 34, Code::WrongValue)]);
    }

    /// No problem of the kind repeats a key, a name or a value of the file. Every key that the file
    /// chooses, and the values that a problem stands at, hold a marker, and each problem that the
    /// kind and its reader give is provoked.
    #[test]
    fn no_problem_repeats_a_key_or_a_value_of_the_file() {
        const MARKER: &str = "tok-SECRET-123";
        // The problems of the kind: each `make` finds in one file.
        let made = "as_of = 2026-12-13\n\
            neutral = { \"tok-SECRET-123 x\" = \"a\", tok-SECRET-123 = [\"tok-SECRET-123\", \"tok-SECRET-123\", \"tok-SECRET-123 x\"], tok-SECRET-123-none = [] }\n\
            [[model]]\nnames = []\n\
            [[model]]\nnames = [\"tok-SECRET-123\", \"tok-SECRET-123 x\", \"tok-SECRET-123\"]\nwindow = 9007199254740992\n\
            [[model.price]]\nfrom = 2026-01-01\n\
            when = { tok-SECRET-123 = \"tok-SECRET-123\", \"tok-SECRET-123 x\" = \"a\", tok-SECRET-123-none = \"\" }\n\
            prompt_above = 9007199254740992\ninput = 1\n\
            cache_write = { \"tok-SECRET-123\" = 1, \"5m\" = 2 }\n\
            [[model.price]]\nfrom = 2026-01-01\nwhen = { tok-SECRET-123 = \"tok-SECRET-123\" }\n\
            [[model]]\nnames = [\"tok-SECRET-123-m\"]\n\
            [[model.price]]\nfrom = 2026-01-01\nwhen = { tok-SECRET-123 = \"tok-SECRET-123\" }\ninput = 1\n\
            [[model.price]]\nfrom = 2026-01-01\nwhen = { tok-SECRET-123 = \"tok-SECRET-123\" }\ninput = 2\n\
            [[use]]\nunit = \"tok-SECRET-123 x\"\nfrom = 2026-01-01\nper_million = 1\n\
            [[use]]\nunit = \"tok-SECRET-123\"\nfrom = 2026-01-01\nper_million = 1\n\
            [[use]]\nunit = \"tok-SECRET-123\"\nfrom = 2026-01-01\nper_million = 2\n";
        let snapshot = with_home(made);
        // Each problem of `make`, at its place.
        assert_eq!(
            said(&snapshot),
            [
                (2, 75, Code::WrongValue),
                (2, 93, Code::WrongValue),
                (2, 13, Code::WrongValue),
                (2, 114, Code::WrongValue),
                (4, 1, Code::WrongValue),
                (6, 28, Code::WrongValue),
                (6, 48, Code::DuplicateName),
                (7, 1, Code::WrongValue),
                (10, 45, Code::WrongValue),
                (10, 71, Code::WrongValue),
                (11, 1, Code::WrongValue),
                (13, 17, Code::WrongValue),
                (14, 1, Code::MissingKey),
                (23, 1, Code::Prices),
                (28, 1, Code::WrongValue),
                (35, 1, Code::Prices),
            ]
        );
        for problem in snapshot.problems() {
            let shown = problem.to_string();
            assert!(!shown.contains(MARKER), "{shown}");
        }
        // The problems of the reader, one a file: a key that the kind does not know at each table,
        // a value of the wrong type or no money at each key that the file chooses, a key that is
        // missing, a date that is none and a key written twice.
        let read = [
            "as_of = 2026-12-13\ntok-SECRET-123 = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\ntok-SECRET-123 = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ntok-SECRET-123 = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\n[[use]]\nunit = \"u\"\nfrom = 2026-01-01\nper_million = 1\ntok-SECRET-123 = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\nneutral = { tok-SECRET-123 = 5 }\n",
            "as_of = 2026-12-13\nneutral = { tok-SECRET-123 = [\"tok-SECRET-123\", 5] }\n",
            "as_of = 2026-12-13\nneutral = { tok-SECRET-123 = { tok-SECRET-123 = \"tok-SECRET-123\" } }\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ninput = 1\nwhen = { tok-SECRET-123 = 5 }\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ncache_write = { tok-SECRET-123 = true }\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ninput = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ncache_write = { tok-SECRET-123 = \"tok-SECRET-123\" }\n",
            "as_of = 2026-12-13\n[[use]]\nunit = \"u\"\nfrom = 2026-01-01\nper_million = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"tok-SECRET-123\", 5]\n",
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ninput = [\"tok-SECRET-123\"]\n",
            "neutral = { tok-SECRET-123 = \"tok-SECRET-123\" }\n",
            "as_of = \"tok-SECRET-123\"\n",
            "as_of = 2026-12-13\nneutral = { tok-SECRET-123 = \"a\", tok-SECRET-123 = \"b\" }\n",
        ];
        let mut codes = Vec::new();
        for text in read {
            let snapshot = with_home(text);
            for problem in snapshot.problems() {
                let shown = problem.to_string();
                assert!(!shown.contains(MARKER), "{text}: {shown}");
            }
            codes.push(said(&snapshot));
        }
        assert_eq!(
            codes,
            [
                [(2, 1, Code::UnknownKey)],
                [(4, 1, Code::UnknownKey)],
                [(6, 1, Code::UnknownKey)],
                [(6, 1, Code::UnknownKey)],
                [(2, 30, Code::WrongValue)],
                [(2, 49, Code::WrongValue)],
                [(2, 30, Code::WrongValue)],
                [(7, 27, Code::WrongValue)],
                [(6, 34, Code::WrongValue)],
                [(6, 9, Code::WrongValue)],
                [(6, 34, Code::WrongValue)],
                [(5, 15, Code::WrongValue)],
                [(3, 28, Code::WrongValue)],
                [(6, 9, Code::WrongValue)],
                [(1, 1, Code::MissingKey)],
                [(1, 9, Code::WrongValue)],
                [(2, 35, Code::Syntax)],
            ]
        );
    }

    /// Under the shipped table a request that telemetry writes under `speed=normal` costs what one
    /// under `speed=standard` costs, for every model, class and time. The shipped table lists
    /// these neutral settings and no other, so that no setting without rows of its own is priced
    /// as standard.
    #[test]
    fn the_shipped_table_prices_speed_normal_as_standard() {
        let snapshot = load(&Kinds::new().with(PricesKind), &[], &Memory::new());
        let list = of(&snapshot).unwrap_or_else(|| panic!("the shipped table"));
        let neutral: Vec<(&str, &str)> = list
            .table
            .neutral
            .iter()
            .map(|condition| (condition.name.as_str(), condition.setting.as_str()))
            .collect();
        assert_eq!(
            neutral,
            [
                ("inference_geo", "global"),
                ("service_tier", "standard"),
                ("speed", "normal"),
                ("speed", "standard")
            ]
        );
        let standard = under(&[
            ("inference_geo", "global"),
            ("service_tier", "standard"),
            ("speed", "standard"),
        ]);
        let normal = under(&[("speed", "normal")]);
        let fast = under(&[("speed", "fast")]);
        for spelling in list.windows.keys() {
            for class in [
                TokenClass::Input {},
                TokenClass::Output {},
                TokenClass::CacheRead {},
                TokenClass::CacheWrite {
                    lifetime: lifetime(60),
                },
            ] {
                let cost = |billing: &Billing| {
                    list.table.cost(
                        &model(spelling),
                        at("2026-12-13T00:00:00.000Z"),
                        &million(class),
                        billing,
                    )
                };
                let priced = cost(&standard);
                assert!(priced.is_ok(), "{spelling} {class:?}: {priced:?}");
                assert_eq!(cost(&normal), priced, "{spelling} {class:?}");
                assert_eq!(cost(&Billing::NONE), priced, "{spelling} {class:?}");
                if ["claude-opus-5-6", "claude-opus-5-5"].contains(&spelling.as_ref()) {
                    assert_ne!(cost(&fast), priced, "{spelling} {class:?}");
                }
            }
        }
    }

    /// A table of the home names its neutral settings in the same form, and they join the shipped
    /// ones.
    #[test]
    fn the_neutral_settings_of_the_home_join_the_shipped_ones() {
        let snapshot = with_home(
            "as_of = 2026-12-14\nneutral = { inference_geo = [\"global\", \"anywhere\"] }\n",
        );
        assert_eq!(snapshot.problems(), &[]);
        let list = of(&snapshot).unwrap_or_else(|| panic!("a table"));
        let input = |billing: &Billing| {
            list.table.cost(
                &model("claude-opus-5-5"),
                at("2026-12-14T00:00:00.000Z"),
                &million(TokenClass::Input {}),
                billing,
            )
        };
        let joined = under(&[("inference_geo", "anywhere"), ("speed", "normal")]);
        assert_eq!(input(&joined), Ok(dollars("4")));
        assert_eq!(input(&Billing::NONE), Ok(dollars("4")));
        assert!(input(&under(&[("inference_geo", "us")])).is_err());
    }

    #[test]
    fn an_amount_that_is_no_money_is_wrong_value_and_not_repeated() {
        let snapshot = with_home(
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\n[[model.price]]\nfrom = 2026-01-01\ninput = \"3,00\"\n",
        );
        assert_eq!(said(&snapshot), [(6, 9, Code::WrongValue)]);
        assert!(!snapshot.problems()[0].to_string().contains("3,00"));
        let snapshot = with_home(
            "as_of = 2026-12-13\n[[model]]\nnames = [\"m\"]\nwindow = 9007199254740992\n[[model.price]]\nfrom = 2026-01-01\nprompt_above = 9007199254740992\ninput = 1\n",
        );
        assert_eq!(
            said(&snapshot),
            [(4, 1, Code::WrongValue), (7, 1, Code::WrongValue)]
        );
        for problem in snapshot.problems() {
            assert!(!problem.message.contains("9007199254740992"), "{problem}");
        }
    }

    #[test]
    fn the_home_table_is_laid_over_the_shipped_one() {
        let snapshot = with_home(
            "as_of = 2026-12-23\n[[model]]\nnames = [\"claude-opus-5-5\", \"opus-of-a-proxy\"]\nwindow = 500000\n\
             [[model.price]]\nfrom = 2026-12-14\ninput = 1\n",
        );
        assert_eq!(snapshot.problems(), &[]);
        let list = of(&snapshot).unwrap_or_else(|| panic!("a table"));
        let input = |at_time: &str, spelling: &str| {
            list.table
                .cost(
                    &model(spelling),
                    at(at_time),
                    &million(TokenClass::Input {}),
                    &Billing::NONE,
                )
                .ok()
        };
        // The person's price holds from its day on, and the shipped one before it.
        assert_eq!(
            input("2026-12-14T00:00:00.000Z", "claude-opus-5-5"),
            Some(dollars("1"))
        );
        assert_eq!(
            input("2026-12-13T00:00:00.000Z", "claude-opus-5-5"),
            Some(dollars("4"))
        );
        assert_eq!(
            input("2026-12-14T00:00:00.000Z", "opus-of-a-proxy"),
            Some(dollars("1"))
        );
        // A class that the person did not price keeps the shipped price.
        assert_eq!(
            list.table
                .cost(
                    &model("claude-opus-5-5"),
                    at("2026-12-14T00:00:00.000Z"),
                    &million(TokenClass::Output {}),
                    &Billing::NONE,
                )
                .ok(),
            Some(dollars("20"))
        );
        assert_eq!(list.as_of(), at("2026-12-23T00:00:00.000Z"));
        assert_eq!(
            list.window(&model("claude-opus-5-5")).map(Count::get),
            Some(500_000)
        );
        assert_eq!(
            list.window(&model("claude-haiku-4-5")).map(Count::get),
            Some(200_000)
        );
        // Without a table of the home, the shipped one holds alone.
        let shipped = of(&load(
            &Kinds::new().with(PricesKind),
            &[home()],
            &Memory::new(),
        ))
        .unwrap_or_else(|| panic!("the shipped table"));
        assert_eq!(shipped.as_of(), at("2026-12-22T00:00:00.000Z"));
        // And with a table of the home that does not load, too, which says why.
        let broken = with_home("as_of = 2026-12-14\n[[model]]\nnames = []\n");
        assert_eq!(said(&broken), [(3, 1, Code::WrongValue)]);
        assert_eq!(of(&broken), Some(shipped));
        assert_eq!(of(&Snapshot::default()), None);
    }

    #[test]
    fn every_shipped_file_loads_without_a_problem() {
        let snapshot = load(&Kinds::new().with(PricesKind), &[], &Memory::new());
        assert_eq!(snapshot.problems(), &[]);
        let shipped = snapshot.all::<PricesKind>();
        assert_eq!(shipped.len(), SHIPPED.len());
        let list = &shipped[0].definition;
        assert_eq!(list.as_of(), at("2026-12-22T00:00:00.000Z"));
        // Each spelling of every model of the vendor's page, by which Claude Code names it, has a
        // window and a price of each class, under no condition, at any time.
        let spellings = [
            "claude-fable-5-2",
            "claude-mythos-5-2",
            "claude-fable-5-1",
            "claude-mythos-5-1",
            "claude-fable-5",
            "claude-mythos-5",
            "claude-opus-5-6",
            "claude-opus-5-5",
            "claude-opus-5",
            "claude-opus-4-8",
            "claude-opus-4-7",
            "claude-opus-4-6",
            "claude-opus-4-5-20251101",
            "claude-opus-4-5",
            "claude-opus-4-1-20250805",
            "claude-opus-4-20250514",
            "claude-sonnet-5-6",
            "claude-sonnet-5-5",
            "claude-sonnet-5",
            "claude-sonnet-4-6",
            "claude-sonnet-4-5-20250929",
            "claude-sonnet-4-5",
            "claude-sonnet-4-20250514",
            "claude-haiku-5-5",
            "claude-haiku-4-5-20251001",
            "claude-haiku-4-5",
        ];
        assert_eq!(list.windows.len(), spellings.len());
        let classes = [
            TokenClass::Input {},
            TokenClass::Output {},
            TokenClass::CacheRead {},
            TokenClass::CacheWrite {
                lifetime: lifetime(5),
            },
            TokenClass::CacheWrite {
                lifetime: lifetime(60),
            },
        ];
        let neutral = under(&[
            ("inference_geo", "global"),
            ("service_tier", "standard"),
            ("speed", "standard"),
        ]);
        for spelling in spellings {
            assert!(list.window(&model(spelling)).is_some(), "{spelling}");
            for class in classes {
                for when in ["1970-01-01T00:00:00.000Z", "2026-12-22T00:00:00.000Z"] {
                    for billing in [&Billing::NONE, &neutral] {
                        let cost =
                            list.table
                                .cost(&model(spelling), at(when), &million(class), billing);
                        assert!(cost.is_ok(), "{spelling} {class:?} {when}: {cost:?}");
                    }
                }
            }
        }
        let cost = |spelling: &str, class: TokenClass, billing: &Billing, prompt: u64| {
            let mut fields = TokenCountFields::default();
            let count = Count::new(prompt).unwrap_or_else(|_| panic!("a count"));
            match class {
                TokenClass::Output {} => {
                    fields.input = count;
                    fields.output = Count::new(1_000_000).unwrap_or_else(|_| panic!("a count"));
                }
                _ => fields.input = count,
            }
            let counts = TokenCounts::new(fields).unwrap_or_else(|_| panic!("counts"));
            list.table.cost(
                &model(spelling),
                at("2026-12-22T00:00:00.000Z"),
                &counts,
                billing,
            )
        };
        // Fast mode has rows of its own, and a long prompt to Haiku 5.5 its higher prices.
        let fast = under(&[("speed", "fast")]);
        assert_eq!(
            cost("claude-opus-5-5", TokenClass::Input {}, &fast, 1_000_000),
            Ok(dollars("8"))
        );
        assert_eq!(
            cost(
                "claude-opus-5-5",
                TokenClass::Input {},
                &Billing::NONE,
                1_000_000
            ),
            Ok(dollars("4"))
        );
        assert_eq!(
            cost(
                "claude-haiku-5-5",
                TokenClass::Input {},
                &Billing::NONE,
                100_000
            ),
            Ok(dollars("0.01"))
        );
        assert_eq!(
            cost(
                "claude-haiku-5-5",
                TokenClass::Input {},
                &Billing::NONE,
                1_000_000
            ),
            Ok(dollars("0.5"))
        );
        // The models of December 2026, each class as the vendor's page prices it.
        let hour = TokenClass::CacheWrite {
            lifetime: lifetime(60),
        };
        let five = TokenClass::CacheWrite {
            lifetime: lifetime(5),
        };
        for (spelling, billing, prices) in [
            (
                "claude-opus-5-6",
                &Billing::NONE,
                ["4", "20", "0.2", "5", "8"],
            ),
            ("claude-opus-5-6", &fast, ["8", "40", "0.4", "10", "16"]),
            (
                "claude-sonnet-5-6",
                &Billing::NONE,
                ["2", "10", "0.1", "2.5", "4"],
            ),
        ] {
            let classes = [
                TokenClass::Input {},
                TokenClass::Output {},
                TokenClass::CacheRead {},
                five,
                hour,
            ];
            for (class, price) in classes.into_iter().zip(prices) {
                let cost = list.table.cost(
                    &model(spelling),
                    at("2026-12-22T00:00:00.000Z"),
                    &million(class),
                    billing,
                );
                assert_eq!(cost, Ok(dollars(price)), "{spelling} {class:?}");
            }
        }
        // Batch and inference in the United States have no rows: their cost is unknown.
        for unknown in [
            under(&[("service_tier", "batch")]),
            under(&[("inference_geo", "us")]),
        ] {
            assert!(cost("claude-opus-5-5", TokenClass::Input {}, &unknown, 1_000_000).is_err());
        }
        // A web search costs a hundredth of a dollar, and a fetch nothing beyond its tokens.
        let unit = |text: &str| ExternalId::try_from(text.to_owned()).ok();
        let search = unit("web_search_requests").and_then(|unit| {
            list.table
                .use_row(&unit, at("2026-12-22T00:00:00.000Z"))
                .map(|row| row.per_million)
        });
        assert_eq!(search, Some(dollars("10000")));
        let fetch = unit("web_fetch_requests").and_then(|unit| {
            list.table
                .use_row(&unit, at("2026-12-22T00:00:00.000Z"))
                .map(|row| row.per_million)
        });
        assert_eq!(fetch, Some(Money::ZERO));
    }
}
