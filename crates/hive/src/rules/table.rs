//! The file of the list in force, `<home>/rules/list.json`: the rules in order and what each
//! point does when the daemon cannot be reached.
//!
//! The daemon writes it whole under another name and renames it, readable by its owner only, at
//! its start and at each change of the list in force ([`publish`]). The shim reads it only where
//! the daemon did not answer in time, and `hive rules` reads it to say which list the daemon
//! holds. A file that is missing, larger than [`TABLE_MOST`], of another format, whose version is
//! not the version of what it holds, or that does not read is no table, and every point then
//! fails open.
//!
//! ```json
//! {"format":1,"version":"<64 hexadecimal digits>","said":"<64 hexadecimal digits>",
//!  "rules":[{"name":"cache-guard","from":"built_in","at":["prompt.before_send"],"runs":"code",
//!            "reports":false,"unreachable":"open","answered":"home"}],
//!  "closed":{"node":{"tool.before_call":"no-force-push"},"home":{}}}
//! ```
//!
//! The router at the level `enforce` closes no point, since it stands on the one of every tool. It closes the
//! calls that start workers, and its row says so by `closed` ([`Table::closes_workers`]). At every other level
//! that row says `open`.
//!
//! The version is the SHA-256 of the canonical text of the rules and their tables, the file
//! without its version, so that two daemons that made the same list write the same version. That
//! text holds `said`, the SHA-256 of the canonical text of the definitions the list was made
//! from ([`said`]): the settings of the rules built into Hive, the guard's `large` among them,
//! and each rule of the file with its condition and its action. So a list is the same only where
//! its rules, their order, what each says of itself and what each does are the same, and an edit
//! of an action alone makes another version.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use hive_core::event::placement::Level;
use hive_core::name::RuleName;
use hive_rules::contract::{Answered, Point, Runner, Unreachable};
use hive_rules::list::{Ordered, Origin};
use hive_rules::points;
use serde_json::{Map, Value, json};

use super::making::Definitions;
use super::order::Settings;
use crate::daemon::home::{make_own_folder, write_own};
use crate::enforce::NAME;
use hive_rules::contract::Typed;
use hive_rules::guard::GuardSettings;
use hive_rules::list::defined::{Act, Definition, When};

/// The folder of the interceptor in the home.
pub const FOLDER: &str = "rules";

/// The file of the list in force in that folder.
pub const FILE: &str = "list.json";

/// The format of the file that this build writes and reads.
pub const FORMAT: u64 = 1;

/// The most bytes of the file that a reader reads.
pub const TABLE_MOST: u64 = 1024 * 1024;

/// How many times [`publish`] writes the file before it gives up and removes it.
pub const WRITE_TRIES: u32 = 3;

/// One rule of the list in force, as the file and `hive rules` give it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// Its name.
    pub name: RuleName,
    /// Where it comes from.
    pub from: Origin,
    /// Its points, in the order in which it names them.
    pub at: Vec<Point>,
    /// What it runs.
    pub runs: Runner,
    /// Whether it only reports.
    pub reports: bool,
    /// What it does when it cannot be asked.
    pub unreachable: Unreachable,
    /// Where it is answered.
    pub answered: Answered,
}

/// The list in force as the file holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Table {
    /// The version of the list: 64 lowercase hexadecimal digits.
    pub version: String,
    /// What the definitions of the list say ([`said`]): 64 lowercase hexadecimal digits.
    pub said: String,
    /// Its rules, in order.
    pub rules: Vec<Row>,
    /// For each point that fails closed when the node is lost, the first rule that makes it, in
    /// the order of the points.
    pub closed_node: Vec<(Point, RuleName)>,
    /// For each point that fails closed when the home is lost, the first rule that makes it, in
    /// the order of the points.
    pub closed_home: Vec<(Point, RuleName)>,
}

impl Table {
    /// The table of a list, made from `definitions`.
    pub fn of(list: &Ordered, definitions: &Definitions) -> Self {
        let enforces = definitions.settings.router == Some(Level::Enforce);
        let rules = list
            .rules()
            .map(|(rule, from)| Row {
                name: rule.name().clone(),
                from: from.clone(),
                at: rule.points().to_vec(),
                runs: rule.runs(),
                reports: rule.reports_only(),
                unreachable: if is_router(rule.name(), from) && enforces {
                    Unreachable::Closed
                } else {
                    rule.unreachable()
                },
                answered: rule.answered(),
            })
            .collect();
        let unreachables = list.unreachables();
        let pairs = |closed: &std::collections::BTreeMap<Point, RuleName>| {
            closed
                .iter()
                .map(|(point, rule)| (*point, rule.clone()))
                .collect()
        };
        Self::versioned(
            said(definitions),
            rules,
            pairs(&unreachables.node),
            pairs(&unreachables.home),
        )
    }

    /// The table of these rows and closed points, with their version.
    fn versioned(
        said: String,
        rules: Vec<Row>,
        closed_node: Vec<(Point, RuleName)>,
        closed_home: Vec<(Point, RuleName)>,
    ) -> Self {
        let mut table = Self {
            version: String::new(),
            said,
            rules,
            closed_node,
            closed_home,
        };
        table.version = version_of(&table.canonical().to_string());
        table
    }

    /// The rule that makes `point` fail closed where `lost` cannot be reached, if any.
    pub fn closed_by(&self, point: Point, lost: Answered) -> Option<&RuleName> {
        let closed = match lost {
            Answered::Node => &self.closed_node,
            Answered::Home => &self.closed_home,
        };
        closed
            .iter()
            .find(|(at, _)| *at == point)
            .map(|(_, rule)| rule)
    }

    /// The rule of the sanitizer that searches what passes at `point` and does not close it, if any
    /// ([`Ordered::searched_at`]).
    pub fn searched_at(&self, point: Point) -> Option<&RuleName> {
        let searches = |row: &&Row| {
            row.from == Origin::Sanitizer
                && row.unreachable == Unreachable::Open
                && row.at.contains(&point)
        };
        self.rules.iter().find(searches).map(|row| &row.name)
    }

    /// The rule that refuses a call that starts workers where nobody can be asked about it, if any: the router at
    /// the level `enforce`.
    pub fn closes_workers(&self) -> Option<&RuleName> {
        let mut rules = self.rules.iter();
        let router = rules.find(|row| is_router(&row.name, &row.from))?;
        (router.unreachable == Unreachable::Closed).then_some(&router.name)
    }

    /// Whether the list holds the rule of the router, as it does at the levels advise and enforce.
    pub fn holds_the_router(&self) -> bool {
        self.rules.iter().any(|row| is_router(&row.name, &row.from))
    }

    /// The text of the file, with a line feed at its end.
    pub fn text(&self) -> String {
        let mut text = Value::Object(self.keys(Some(&self.version))).to_string();
        text.push('\n');
        text
    }

    /// The table of a text of the file, or `None` where it is no table of this format, where what
    /// its rules say is not 64 lowercase hexadecimal digits, or where its version is not the
    /// version of what it holds.
    pub fn read(text: &[u8]) -> Option<Self> {
        if u64::try_from(text.len()).map_or(true, |length| length > TABLE_MOST) {
            return None;
        }
        let value: Value = serde_json::from_slice(text).ok()?;
        let object = exactly(&value, &["format", "version", "said", "rules", "closed"])?;
        if object.get("format")?.as_u64()? != FORMAT {
            return None;
        }
        let version = object.get("version")?.as_str()?;
        let rules = object
            .get("rules")?
            .as_array()?
            .iter()
            .map(row_of)
            .collect::<Option<Vec<_>>>()?;
        let closed = exactly(object.get("closed")?, &["node", "home"])?;
        let said = object.get("said")?.as_str()?;
        if !is_digest(said) {
            return None;
        }
        let table = Self::versioned(
            said.to_owned(),
            rules,
            closed_of(closed.get("node")?)?,
            closed_of(closed.get("home")?)?,
        );
        (table.version == version).then_some(table)
    }

    /// The canonical text of the table: the file without its version.
    fn canonical(&self) -> Value {
        Value::Object(self.keys(None))
    }

    /// The keys of the file, with the version where it is given.
    fn keys(&self, version: Option<&str>) -> Map<String, Value> {
        let mut keys = Map::new();
        keys.insert("format".to_owned(), json!(FORMAT));
        if let Some(version) = version {
            keys.insert("version".to_owned(), json!(version));
        }
        keys.insert("said".to_owned(), json!(self.said));
        keys.insert(
            "rules".to_owned(),
            Value::Array(self.rules.iter().map(row_text).collect()),
        );
        keys.insert(
            "closed".to_owned(),
            json!({
                "node": closed_text(&self.closed_node),
                "home": closed_text(&self.closed_home),
            }),
        );
        keys
    }
}

/// Whether the rule `name` that comes from `from` is the one of the router.
fn is_router(name: &RuleName, from: &Origin) -> bool {
    *from == Origin::BuiltIn && name.as_str() == NAME
}

/// Whether `text` is a SHA-256 as the table writes it: 64 lowercase hexadecimal digits.
fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The 64 lowercase hexadecimal digits of the SHA-256 of a text.
fn version_of(text: &str) -> String {
    let version = hive_registry::version::version_of(text);
    version
        .as_str()
        .strip_prefix(hive_registry::version::PREFIX)
        .unwrap_or_else(|| unreachable!("a version begins with its prefix"))
        .to_owned()
}

/// The SHA-256 of the canonical text of what `definitions` say, in 64 lowercase hexadecimal
/// digits: the settings of the rules built into Hive and each rule of the file, in order, with its
/// points, its condition, its action, what it does when it cannot be asked and whether it only
/// reports. Every field of each is named here, so that a field added later is added to this text
/// or fails to build.
pub fn said(definitions: &Definitions) -> String {
    let Definitions { settings, rules } = definitions;
    let Settings {
        cache_guard,
        router,
    } = settings;
    let cache_guard = cache_guard.map(|GuardSettings { large }| json!({ "large": large }));
    let rules: Vec<Value> = rules.iter().map(definition_text).collect();
    let mut said = json!({ "cache_guard": cache_guard, "rules": rules });
    if let Some(level) = router {
        // Named only where the file says it, so that a file without it keeps its version.
        said["router"] = json!(level);
    }
    version_of(&said.to_string())
}

/// The canonical text of one definition of the file.
fn definition_text(definition: &Definition) -> Value {
    let Definition {
        name,
        at,
        when,
        act,
        unreachable,
        reports,
    } = definition;
    let When {
        harness,
        typed,
        tool,
        class,
        input,
    } = when;
    let act = match act {
        Act::Allow => json!({ "allow": {} }),
        Act::Deny { reason } => json!({ "deny": { "reason": reason } }),
        Act::Hold { reason } => json!({ "hold": { "reason": reason } }),
        Act::AddContext { text } => json!({ "add_context": { "text": text } }),
        Act::Template {
            template,
            runs,
            limit,
        } => json!({ "template": {
            "template": template.as_str(),
            "runs": runs_word(*runs),
            "limit_ms": limit.as_millis(),
        } }),
    };
    json!({
        "name": name.as_str(),
        "at": at.iter().map(|point| points::name(*point)).collect::<Vec<_>>(),
        "when": {
            "harness": harness.as_ref().map(|harness| harness.as_str()),
            "typed": typed.map(|typed| match typed {
                Typed::Person => "person",
                Typed::Nobody => "nobody",
            }),
            "tool": tool,
            "class": class.iter().cloned().map(String::from).collect::<Vec<_>>(),
            "input": input,
        },
        "act": act,
        "unreachable": unreachable_word(*unreachable),
        "reports": reports,
    })
}

/// The object of a value where it holds exactly these keys.
fn exactly<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Map<String, Value>> {
    let object = value.as_object()?;
    (object.len() == keys.len() && keys.iter().all(|key| object.contains_key(*key)))
        .then_some(object)
}

/// A row as the file holds it.
fn row_text(row: &Row) -> Value {
    json!({
        "name": row.name.as_str(),
        "from": from_word(&row.from),
        "at": row.at.iter().map(|point| points::name(*point)).collect::<Vec<_>>(),
        "runs": runs_word(row.runs),
        "reports": row.reports,
        "unreachable": unreachable_word(row.unreachable),
        "answered": answered_word(row.answered),
    })
}

/// The row of an object of the file.
fn row_of(value: &Value) -> Option<Row> {
    let object = exactly(
        value,
        &[
            "name",
            "from",
            "at",
            "runs",
            "reports",
            "unreachable",
            "answered",
        ],
    )?;
    let word = |key: &str| object.get(key).and_then(Value::as_str);
    let (from, runs) = (word("from")?, word("runs")?);
    let (unreachable, answered) = (word("unreachable")?, word("answered")?);
    Some(Row {
        name: word("name")?.parse().ok()?,
        from: [Origin::Sanitizer, Origin::BuiltIn, Origin::File]
            .into_iter()
            .find(|origin| from_word(origin) == from)?,
        at: object
            .get("at")?
            .as_array()?
            .iter()
            .map(|point| points::named(point.as_str()?))
            .collect::<Option<Vec<_>>>()?,
        runs: [Runner::Code, Runner::Script, Runner::Agent]
            .into_iter()
            .find(|runner| runs_word(*runner) == runs)?,
        reports: object.get("reports")?.as_bool()?,
        unreachable: [Unreachable::Open, Unreachable::Closed]
            .into_iter()
            .find(|fails| unreachable_word(*fails) == unreachable)?,
        answered: [Answered::Node, Answered::Home]
            .into_iter()
            .find(|place| answered_word(*place) == answered)?,
    })
}

/// The closed points of a table as the file holds them: an object from the name of each point to
/// its rule.
fn closed_text(closed: &[(Point, RuleName)]) -> Value {
    Value::Object(
        closed
            .iter()
            .map(|(point, rule)| (points::name(*point).to_owned(), json!(rule.as_str())))
            .collect(),
    )
}

/// The closed points of an object of the file, in the order of the points.
fn closed_of(value: &Value) -> Option<Vec<(Point, RuleName)>> {
    let mut closed = value
        .as_object()?
        .iter()
        .map(|(point, rule)| Some((points::named(point)?, rule.as_str()?.parse().ok()?)))
        .collect::<Option<Vec<(Point, RuleName)>>>()?;
    closed.sort_by_key(|(point, _)| *point);
    Some(closed)
}

/// The word of where a rule comes from.
pub fn from_word(from: &Origin) -> &'static str {
    match from {
        Origin::Sanitizer => "sanitizer",
        Origin::BuiltIn => "built_in",
        Origin::File => "file",
    }
}

/// The word of what a rule runs.
pub fn runs_word(runs: Runner) -> &'static str {
    match runs {
        Runner::Code => "code",
        Runner::Script => "script",
        Runner::Agent => "agent",
    }
}

/// The word of what a rule does when it cannot be asked.
pub fn unreachable_word(unreachable: Unreachable) -> &'static str {
    match unreachable {
        Unreachable::Open => "open",
        Unreachable::Closed => "closed",
    }
}

/// The word of where a rule is answered.
pub fn answered_word(answered: Answered) -> &'static str {
    match answered {
        Answered::Node => "node",
        Answered::Home => "home",
    }
}

/// The path of the file in a home.
pub fn path(home: &Path) -> PathBuf {
    home.join(FOLDER).join(FILE)
}

/// Writes the table into the home, whole and readable by its owner only, through the helpers of
/// the home of block B14 (`daemon/home.rs`).
pub fn write(home: &Path, table: &Table) -> io::Result<()> {
    make_own_folder(&home.join(FOLDER))?;
    write_own(&path(home), table.text().as_bytes())
}

/// Writes the table into the home, up to [`WRITE_TRIES`] times. Where no write succeeds, the
/// file of the list before it is removed, so that no shim answers by a list that is no longer in
/// force and every point fails open, and the error of the last write is given for the daemon to
/// report as a problem. Where the old file cannot be removed either, that error is given.
pub fn publish(home: &Path, table: &Table) -> io::Result<()> {
    let mut last = None;
    for _ in 0..WRITE_TRIES {
        match write(home, table) {
            Ok(()) => return Ok(()),
            Err(error) => last = Some(error),
        }
    }
    match fs::remove_file(path(home)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Err(last.unwrap_or_else(|| io::Error::other("the table was not written"))),
    }
}

/// The table of the home, or `None` where there is none that reads.
pub fn read(home: &Path) -> Option<Table> {
    let file = fs::File::open(path(home)).ok()?;
    if file.metadata().ok()?.len() > TABLE_MOST {
        return None;
    }
    let mut text = Vec::new();
    file.take(TABLE_MOST + 1).read_to_end(&mut text).ok()?;
    Table::read(&text)
}

#[cfg(test)]
mod tests;
