//! The router's file: `router.toml` in a project's folder, the installation's own in the home,
//! and the one that Hive ships.
//!
//! ```toml
//! # .hive/router.toml
//!
//! # A pin: the requirement, stated once, in a place that enforces it.
//! [[rule]]
//! name = "net-and-media"
//! pin = true
//! match = { paths = ["agents/**/net/**", "crates/media/**"] }
//! tier = "max"
//! why = "networking and media: field bugs cost a release cycle"
//!
//! [[rule]]
//! name = "reviewers"
//! match = { role = "reviewer" }
//! tier = "deep"
//! ladder = ["max"]
//!
//! [default]
//! tier = "standard"
//! harness = "claude-code"
//!
//! [tiers.claude-code]
//! deep = { model = "opus", effort = "high" }
//! fast = { model = "haiku" }
//! ```
//!
//! An entry of the router is a rule, and the file and its tables say so: the glossary gives
//! "route" to the way one node reaches another. The first rule that matches gives the tier, and may
//! name the harness. `[default]` gives them where no rule matched. `[tiers.<harness>]` says what
//! each tier is on that harness: a model and an effort (`docs/concepts/model-and-effort.md`). The
//! file that Hive ships holds the default tier and the tiers of every harness that Hive ships an
//! adapter for, and no rule, so a person's file names tiers only to change one. Which accounts a
//! project may use is a limit of its project file, and this file names no account.
//!
//! # Rules of one file
//!
//! - Every rule has a `name`, unique in its file, since a placement stores the name of the rule
//!   that chose it, and a name by position would point at another rule after a reorder. Two rules
//!   of one name are `duplicate_name` at the second.
//! - `match` has `role`, `kind` and `paths`, each optional. A rule without a part matches every
//!   request in that part, and an empty `match` matches every request.
//! - `paths` are patterns of paths in a workspace, as the router's `PathPattern` reads them:
//!   segments joined by `/`, `**` alone in its segment for any number of segments, `*` for any
//!   characters but `/` in a segment, and no `:`, no `\`, no control character, no empty segment,
//!   no `.` and no `..`. Any other is `bad_pattern`.
//! - `tier`, the tiers of `ladder`, the tier of `[default]` and each key of a table of `[tiers]`
//!   are tiers. Another word is `unknown_tier`, with the five listed.
//! - In `[tiers]`, `model` is the setting of the model dial as the harness takes it, and `effort`
//!   that of the effort dial, left out where the model has none to set or the harness is to take
//!   its own. A tier that a file names replaces the dial of the file below whole, so a dial
//!   without `effort` sets none and takes nothing of the dial below. Each setting is 1 to 128
//!   characters of printable ASCII, as `DialSetting` of `hive-core` holds it, of which the first is
//!   a letter or a digit. A setting that begins otherwise is `bad_setting`, and the problem does
//!   not repeat it: a setting becomes an argument of the harness, and one that begins with `-`
//!   would read as a flag of its own.
//! - A rule that an earlier rule of the file covers can never match, and is `never_matches` at the
//!   later rule, naming the earlier ([`covered_by`]). The router takes the first match, so a pin
//!   that is meant to hold has to come before the rules it overrides. Whether a pin is tried before
//!   the other rules of its file is an open question of the router's contract, so the check holds
//!   under either order: a pin is `never_matches` only where an earlier pin covers it, and a rule
//!   that is no pin where an earlier rule covers it, pin or not. The rules of one file are compared up to
//!   [`MOST_COMPARED`] steps, far more than the rules that a person writes take. A file whose rules take
//!   more is `too_large` at the rule at which they end, and does not load.
//!
//! # Rules across files
//!
//! - Every tier that a rule names, its `tier` and the tiers of its `ladder`, and the tier of
//!   `[default]`, has a dial on the harness it runs on. Where no file gives that harness that tier,
//!   it is `no_dial` at the tier ([`no_dial`]). The files of a file of a project are its own, those
//!   of the projects above it in the tree, the installation's and the shipped one; of a file of the
//!   installation, it and the shipped one. The harness is the rule's own, or else the harness of the
//!   nearest `[default]` of those files that names one, its own first.
//! - The check claims only what is certain. Where a project above has several checkouts, a dial
//!   in any of them counts. The level of a project above holds each of its checkouts, and where
//!   the nearest level that names a default harness or a default tier has a checkout that names
//!   another, or names none, none is taken: under that checkout a level below would decide. A file
//!   whose project is left out of the tree is not judged, and neither is a rule or a `[default]`
//!   for which no file names a harness.
//!
//! The router (B19) makes its `Policy` of these files: its `Route`s of the rules of the
//! installation, the pins of the parents (B27) and the project's own, a [`PathGlob`] made its
//! `PathPattern`; its `Dial`s of the tiers, the project's first, then those of the projects above
//! it, then the installation's, then the shipped ones, so that the first dial of a harness and a
//! tier holds, each with its cost from the price table; its default from the nearest file that
//! names one.

use std::collections::{BTreeMap, HashSet};

use hive_core::name::{HarnessName, RoleName, RuleName};
use hive_core::placement::{DialSetting, Tier};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Loaded, Pattern, Shipped};
use crate::kinds::project;
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};
use crate::value::PlainName;

/// The kind of the router's file.
#[derive(Clone, Copy, Debug, Default)]
pub struct RouterKind;

/// The patterns of the router's file.
const PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "router.toml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "router.toml",
    },
];

/// The file that Hive ships.
const SHIPPED: &[Shipped] = &[Shipped {
    path: "router.toml",
    text: include_str!("shipped.toml"),
}];

impl Kind for RouterKind {
    type Fields = RouterFile;
    type Definition = RouterDefinition;
    const NAME: &'static str = "router";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(
        &self,
        fields: RouterFile,
        file: &FileOf<'_>,
    ) -> Result<RouterDefinition, Vec<Problem>> {
        let mut problems = Vec::new();
        // Each rule that reads whole, by its index in the file.
        let mut read: Vec<(usize, Rule)> = Vec::new();
        // The first rule of each name.
        let mut named: BTreeMap<&RuleName, usize> = BTreeMap::new();
        for (index, entry) in fields.rules.iter().enumerate() {
            let at = Places::item("rule", index);
            let first = *named.entry(&entry.name).or_insert(index);
            if first != index {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own in its file, and `rule[{first}]` above has this one"
                    ),
                ));
            }
            if let Some(rule) = rule_of(entry, &at, file, &mut problems) {
                read.push((index, rule));
            }
        }
        let rules: Vec<Rule> = read.iter().map(|(_, rule)| rule.clone()).collect();
        let laid: Vec<Laid<'_>> = rules.iter().map(Laid::of).collect();
        let mut left = Compared(MOST_COMPARED);
        for (position, (index, _)) in read.iter().enumerate() {
            let Ok(earlier) = covered_within(&laid, position, &mut left) else {
                problems.push(file.problem(
                    &Places::item("rule", *index),
                    Code::TooLarge,
                    format!(
                        "to compare this rule and those above it with each other takes more than {MOST_COMPARED} steps, the most that the rules of a file may take, so nothing of the file is read: write fewer patterns, or shorter ones"
                    ),
                ));
                break;
            };
            if let Some(earlier) = earlier {
                let earlier = read[earlier].0;
                problems.push(file.problem(
                    &Places::item("rule", *index),
                    Code::NeverMatches,
                    format!(
                        "this rule never matches: `rule[{earlier}]` above matches every request that it matches, and the first rule that matches holds"
                    ),
                ));
            }
        }
        let default = fields.default.unwrap_or_default();
        let default_tier = default
            .tier
            .as_deref()
            .and_then(|text| tier_at(text, "default.tier", file, &mut problems));
        let tiers = dials_of(fields.tiers, file, &mut problems);
        if problems.is_empty() {
            Ok(RouterDefinition {
                rules,
                default: default_tier,
                harness: default.harness,
                tiers,
            })
        } else {
            Err(problems)
        }
    }

    fn shipped(&self) -> &'static [Shipped] {
        SHIPPED
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        problems.extend(no_dial(snapshot));
    }
}

/// The router's file as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouterFile {
    /// The rules, in their order.
    #[serde(default, rename = "rule")]
    pub rules: Vec<RuleEntry>,
    /// The tier and the harness where no rule matched.
    pub default: Option<DefaultEntry>,
    /// What each tier is on each harness. The keys of each table are read as text, so that a tier
    /// that is none is `unknown_tier`.
    #[serde(default)]
    #[schemars(with = "BTreeMap<HarnessName, BTreeMap<Tier, DialEntry>>")]
    pub tiers: BTreeMap<HarnessName, BTreeMap<String, DialEntry>>,
}

/// One rule as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleEntry {
    /// The rule's name, unique in its file.
    pub name: RuleName,
    /// Whether it is a pin, which holds for every project below the one that declares it.
    #[serde(default)]
    pub pin: bool,
    /// What it matches.
    #[serde(default, rename = "match")]
    pub matches: MatchEntry,
    /// The tier it gives.
    #[schemars(with = "Tier")]
    pub tier: String,
    /// The harness it names.
    pub harness: Option<HarnessName>,
    /// The tiers to try after a failed check, one rung each.
    #[serde(default)]
    #[schemars(with = "Vec<Tier>")]
    pub ladder: Vec<String>,
    /// Why the rule is there, for the person who reads the file and the reason of a placement.
    pub why: Option<String>,
}

/// What a rule matches, as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchEntry {
    /// The role of the agent.
    pub role: Option<RoleName>,
    /// The kind of the task, a name.
    pub kind: Option<PlainName>,
    /// Patterns of the paths the task touches.
    #[serde(default)]
    pub paths: Vec<String>,
}

/// `[default]` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultEntry {
    /// The tier where no rule matched.
    #[schemars(with = "Option<Tier>")]
    pub tier: Option<String>,
    /// The harness where no rule names one.
    pub harness: Option<HarnessName>,
}

/// The settings of a tier on one harness, as they are written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DialEntry {
    /// The model.
    #[schemars(with = "WrittenSetting")]
    pub model: DialSetting,
    /// The effort, where one is set. A dial without it sets none, and the harness takes its own:
    /// a dial replaces the dial of the file below whole, and takes nothing of it.
    #[schemars(with = "Option<WrittenSetting>")]
    pub effort: Option<DialSetting>,
}

/// A setting of a dial as a file writes it, for the schema: a `DialSetting` of `hive-core` whose
/// first character is a letter or a digit ([`written_setting`]).
pub struct WrittenSetting;

impl JsonSchema for WrittenSetting {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "WrittenSetting".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "The setting of a dial, the model or the effort, as the harness takes it: 1 to 128 characters of printable ASCII, `!` to `~`, of which the first is a letter or a digit.",
            "type": "string",
            "minLength": 1,
            "maxLength": DialSetting::MAX_LEN,
            "pattern": "^[A-Za-z0-9][!-~]*$"
        })
    }
}

/// Whether a setting may be written in a file: its first character is a letter or a digit, so
/// that a harness never reads it as a flag. The setting of `hive-core` records what a harness
/// reported, whatever that was, and holds no such rule.
pub fn written_setting(setting: &DialSetting) -> bool {
    setting
        .as_str()
        .starts_with(|first: char| first.is_ascii_alphanumeric())
}

/// The router's file, read.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RouterDefinition {
    /// The rules, in their order.
    pub rules: Vec<Rule>,
    /// The tier where no rule matched.
    pub default: Option<Tier>,
    /// The harness where no rule names one.
    pub harness: Option<HarnessName>,
    /// What each tier is on each harness, in the order of the harnesses' names and then of the
    /// tiers as the file writes them.
    pub tiers: Vec<TierDial>,
}

/// One rule, read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rule {
    /// Its name.
    pub name: RuleName,
    /// Whether it is a pin.
    pub pin: bool,
    /// The role it matches, or every role.
    pub role: Option<RoleName>,
    /// The kind of task it matches, or every kind.
    pub kind: Option<PlainName>,
    /// The paths it matches, or every request where none.
    pub paths: Vec<PathGlob>,
    /// The tier it gives.
    pub tier: Tier,
    /// The harness it names.
    pub harness: Option<HarnessName>,
    /// Its ladder.
    pub ladder: Vec<Tier>,
    /// Why it is there.
    pub why: Option<String>,
}

/// What one tier is on one harness.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TierDial {
    /// The harness.
    pub harness: HarnessName,
    /// The tier.
    pub tier: Tier,
    /// The model.
    pub model: DialSetting,
    /// The effort, where one is set: none sets no effort, and the harness takes its own.
    pub effort: Option<DialSetting>,
}

/// A pattern of paths in a workspace, by the grammar of the router's `PathPattern`, which this
/// crate does not depend on. A test of the router (B19) holds that the two take the same texts.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PathGlob(String);

impl PathGlob {
    /// The longest pattern, in characters: the longest path in a workspace of `hive-core`, which is
    /// the longest pattern of the router's contract too.
    pub const MAX_LEN: usize = hive_core::event::artifact::WorkspacePath::MAX_LEN;

    /// The pattern of a text, or `None` where it is none.
    pub fn new(text: &str) -> Option<Self> {
        let fits = !text.is_empty()
            && text.chars().count() <= Self::MAX_LEN
            && !text
                .chars()
                .any(|character| matches!(character, ':' | '\\') || character.is_control())
            && text.split('/').all(|segment| {
                !matches!(segment, "" | "." | "..") && (segment == "**" || !segment.contains("**"))
            });
        fits.then(|| Self(text.to_owned()))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether every path that `other` matches is matched by this pattern too. It answers yes only
    /// where that is certain, so that `never_matches` is never said of a rule that can match: a
    /// segment `**` of this pattern takes any run of segments of the other, `**` among them; a
    /// segment with `*` takes a segment of the other that has no `*` and fits it, or that is the
    /// same text; any other segment takes the same text alone.
    pub fn includes(&self, other: &Self) -> bool {
        self.lies_over(&other.0, segment_includes)
    }

    /// Whether this pattern matches a path in a workspace, its segments joined by `/` as git spells them.
    /// The path is read as it stands: a `*` in the name of a file, which Linux and macOS allow, is a
    /// character like any other, and so is a `\`. `**` takes any run of segments, none among them, and
    /// any other segment one that it fits. [`PathGlob::includes`] is no answer to this, since it reads
    /// the other side as a pattern and says no where it is not certain.
    pub fn takes(&self, path: &str) -> bool {
        self.lies_over(path, segment_fits)
    }

    /// [`lies_over`] for one question, to its end.
    fn lies_over(&self, other: &str, fits: Fits) -> bool {
        let left = &mut Compared::without_end();
        lies_over(&segments(&self.0), &segments(other), fits, left).unwrap_or(false)
    }
}

/// The segments of a pattern or a path.
fn segments(text: &str) -> Vec<&str> {
    text.split('/').collect()
}

/// Whether the segments of a pattern lie over those of another text, where `fits` says it of one segment
/// that is not `**` and one of the other. What stands between two `**` is laid over the first segments that
/// it fits, since any run may follow: so a `**` that was passed is never tried again.
fn lies_over(
    wide: &[&str],
    narrow: &[&str],
    fits: Fits,
    left: &mut Compared,
) -> Result<bool, Spent> {
    let (mut w, mut n) = (0, 0);
    // The segment after the last `**`, and the one of the other from which it was tried last.
    let mut run = None;
    loop {
        left.take(1)?;
        let fitted = match (wide.get(w), narrow.get(n)) {
            (Some(&"**"), _) => {
                w += 1;
                run = Some((w, n));
                continue;
            }
            (Some(one), Some(other)) => fits(one, other, left)?,
            (None, None) => return Ok(true),
            // From a later segment on, the other is shorter still.
            (Some(_), None) => return Ok(false),
            (None, Some(_)) => false,
        };
        if fitted {
            (w, n) = (w + 1, n + 1);
        } else if let Some((after, from)) = &mut run {
            *from += 1;
            (w, n) = (*after, *from);
        } else {
            return Ok(false);
        }
    }
}

/// The most steps that the comparing of the rules of one file takes. A step is a rule or a segment that is
/// looked at, sixteen characters of a name that is compared whole, or one where a `*` is tried on it.
const MOST_COMPARED: usize = 5_000_000;

/// The steps that a comparing may still take.
struct Compared(usize);

/// The steps are spent, and nothing is known.
#[derive(Debug)]
struct Spent;

impl Compared {
    /// For one question, whose steps have the length of its two texts as their bound.
    const fn without_end() -> Self {
        Self(usize::MAX)
    }

    fn take(&mut self, steps: usize) -> Result<(), Spent> {
        self.0 = self.0.checked_sub(steps).ok_or(Spent)?;
        Ok(())
    }
}

/// Whether a segment of a pattern takes a segment of another text, in the steps that are left.
type Fits = fn(&str, &str, &mut Compared) -> Result<bool, Spent>;

/// Whether a segment of a pattern, not `**`, takes a segment of another pattern: the same text, or
/// a segment without `*` that it fits.
fn segment_includes(wide: &str, narrow: &str, left: &mut Compared) -> Result<bool, Spent> {
    // What compares a name whole, or looks for a `*` in it, takes many characters at a step.
    left.take(wide.len() / 16 + narrow.len() / 16)?;
    Ok(wide == narrow
        || (wide.contains('*') && !narrow.contains('*') && segment_fits(wide, narrow, left)?))
}

/// Whether a segment of a pattern, where `*` stands for any characters, fits a segment of a path,
/// as the router's `PathPattern` matches one. It compares bytes: what follows a `*` begins with a whole
/// character, so it fits where a character begins and nowhere else.
fn segment_fits(pattern: &str, text: &str, left: &mut Compared) -> Result<bool, Spent> {
    let (pattern, text) = (pattern.as_bytes(), text.as_bytes());
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        left.take(1)?;
        if p < pattern.len() && pattern[p] == b'*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((at, from)) = star {
            p = at + 1;
            t = from + 1;
            star = Some((at, from + 1));
        } else {
            return Ok(false);
        }
    }
    Ok(pattern[p..].iter().all(|byte| *byte == b'*'))
}

/// The earlier rule of a set that covers a rule, where there is one: a rule whose role and kind
/// are each none or the same as the later rule's, and whose paths are none, or include each of the
/// later rule's patterns one by one, where the later rule has some. A rule with a pattern that is
/// none covers nothing and is covered by nothing. A pin is covered by an earlier pin alone, since
/// the router may try the pins of a file before its other rules.
pub fn covered_by(rules: &[Rule], later: usize) -> Option<usize> {
    let laid: Vec<Laid<'_>> = rules.iter().map(Laid::of).collect();
    covered_within(&laid, later, &mut Compared::without_end()).unwrap_or(None)
}

/// A rule with the segments of its patterns, taken apart once for every comparison.
struct Laid<'a> {
    rule: &'a Rule,
    paths: Vec<Vec<&'a str>>,
}

impl<'a> Laid<'a> {
    fn of(rule: &'a Rule) -> Self {
        let paths = rule.paths.iter().map(|path| segments(&path.0)).collect();
        Self { rule, paths }
    }

    /// Whether the paths of this rule cover those of a later one: it has none, or each pattern of the later
    /// rule, which has some, is included by one of them.
    fn paths_cover(&self, later: &Self, left: &mut Compared) -> Result<bool, Spent> {
        if self.paths.is_empty() || later.paths.is_empty() {
            return Ok(self.paths.is_empty());
        }
        'later: for narrow in &later.paths {
            for wide in &self.paths {
                if lies_over(wide, narrow, segment_includes, left)? {
                    continue 'later;
                }
            }
            return Ok(false);
        }
        Ok(true)
    }
}

/// [`covered_by`] in the steps that are left.
fn covered_within(
    rules: &[Laid<'_>],
    later: usize,
    left: &mut Compared,
) -> Result<Option<usize>, Spent> {
    let Some(laid) = rules.get(later) else {
        return Ok(None);
    };
    let rule = laid.rule;
    for (position, before) in rules[..later].iter().enumerate() {
        left.take(1)?;
        let earlier = before.rule;
        let order = earlier.pin || !rule.pin;
        let role = earlier
            .role
            .as_ref()
            .is_none_or(|role| rule.role.as_ref() == Some(role));
        let kind = earlier
            .kind
            .as_ref()
            .is_none_or(|kind| rule.kind.as_ref() == Some(kind));
        if order && role && kind && before.paths_cover(laid, left)? {
            return Ok(Some(position));
        }
    }
    Ok(None)
}

/// The router files whose dials and defaults a router file is placed with, from the nearest: its
/// own; for each project above its project in the tree, one level, with one entry for each
/// checkout of that project, `None` where that checkout has no router file that loaded; the
/// installation's; and the shipped ones. `None` where the file belongs to a project that is left
/// out of the tree, or to none.
fn levels_of<'a>(
    snapshot: &Snapshot,
    routers: &[&'a Loaded<RouterDefinition>],
    tree: &[hive_core::spine::Project],
    file: &'a Loaded<RouterDefinition>,
) -> Option<Vec<Vec<Option<&'a RouterDefinition>>>> {
    let router_at = |origin: &Origin| -> Option<&'a RouterDefinition> {
        routers
            .iter()
            .find(|one| one.origin == *origin)
            .map(|one| &one.definition)
    };
    let of_roots = |wanted: &dyn Fn(&Origin) -> bool| -> Vec<Option<&'a RouterDefinition>> {
        snapshot
            .roots()
            .iter()
            .map(|root| Origin::Root(root.clone()))
            .filter(|origin| wanted(origin))
            .map(|origin| router_at(&origin))
            .collect()
    };
    let mut levels = vec![vec![Some(&file.definition)]];
    match &file.origin {
        Origin::Shipped => return Some(levels),
        Origin::Root(Root::Home(_)) => {}
        Origin::Root(Root::Repository(_) | Root::Kept { .. }) => {
            let own = project::project_of(snapshot, &file.origin)?;
            let mut above = tree.iter().find(|one| one.id == own)?.parent;
            while let Some(id) = above {
                levels.push(of_roots(&|origin: &Origin| {
                    project::project_of(snapshot, origin) == Some(id)
                }));
                above = tree.iter().find(|one| one.id == id)?.parent;
            }
            levels.push(of_roots(&|origin: &Origin| {
                matches!(origin, Origin::Root(Root::Home(_)))
            }));
        }
    }
    levels.push(
        routers
            .iter()
            .filter(|one| one.origin == Origin::Shipped)
            .map(|one| Some(&one.definition))
            .collect(),
    );
    Some(levels)
}

/// What the nearest level that names it gives: one answer, or `None` where no level names one, or
/// where the nearest that does is not of one mind: a checkout of it names another, or names
/// nothing, so that under that checkout a level below would decide.
fn nearest<T: PartialEq + Clone>(
    levels: &[Vec<Option<&RouterDefinition>>],
    named: impl Fn(&RouterDefinition) -> Option<&T>,
) -> Option<T> {
    let level = levels
        .iter()
        .find(|level| level.iter().flatten().any(|file| named(file).is_some()))?;
    let given: Vec<Option<&T>> = level.iter().map(|entry| entry.and_then(&named)).collect();
    let first = given.first().copied().flatten()?;
    given
        .iter()
        .all(|other| *other == Some(first))
        .then(|| first.clone())
}

/// The `no_dial` problems of a snapshot: each tier that a rule or a `[default]` names, on the
/// harness it runs on, for which no file that the router places it with gives a dial.
pub fn no_dial(snapshot: &Snapshot) -> Vec<Problem> {
    const NO_DIAL: &str = "no router file that holds for this file gives this tier a dial on the harness that it runs on: write it under `[tiers.<harness>]` here, in a project above, in the installation's file, or name another harness";
    let routers = snapshot.all::<RouterKind>();
    let tree = project::tree(snapshot).projects;
    let mut problems = Vec::new();
    for file in &routers {
        let Some(levels) = levels_of(snapshot, &routers, &tree, file) else {
            continue;
        };
        let tiers = levels.iter().flatten().flatten();
        let dials: HashSet<(&HarnessName, Tier)> = tiers
            .flat_map(|router| router.tiers.iter().map(|dial| (&dial.harness, dial.tier)))
            .collect();
        let has_dial = |harness: &HarnessName, tier: Tier| dials.contains(&(harness, tier));
        let default_harness = nearest(&levels, |router| router.harness.as_ref());
        let mut said = |at: String| {
            problems.push(snapshot.problem(&file.origin, &file.path, &at, Code::NoDial, NO_DIAL));
        };
        for (index, rule) in file.definition.rules.iter().enumerate() {
            let Some(harness) = rule.harness.as_ref().or(default_harness.as_ref()) else {
                continue;
            };
            let at = Places::item("rule", index);
            if !has_dial(harness, rule.tier) {
                said(Places::key(&at, "tier"));
            }
            let ladder = Places::key(&at, "ladder");
            for (rung, tier) in rule.ladder.iter().enumerate() {
                if !has_dial(harness, *tier) {
                    said(Places::item(&ladder, rung));
                }
            }
        }
        let own = &file.definition;
        if own.harness.is_some() || own.default.is_some() {
            let tier = nearest(&levels, |router| router.default.as_ref());
            if let (Some(harness), Some(tier)) = (default_harness.as_ref(), tier)
                && !has_dial(harness, tier)
            {
                said(if own.default.is_some() {
                    "default.tier".to_owned()
                } else {
                    "default.harness".to_owned()
                });
            }
        }
    }
    problems
}

/// What every tier word that is none is refused with.
pub(crate) const TIERS: &str = "a tier is one of deep, standard, fast, bulk and max";

/// The tier of a text at a path of a file, or an `unknown_tier` problem there.
fn tier_at(text: &str, path: &str, file: &FileOf<'_>, problems: &mut Vec<Problem>) -> Option<Tier> {
    let tier = tier_of(text);
    if tier.is_none() {
        problems.push(file.problem(path, Code::UnknownTier, TIERS));
    }
    tier
}

/// One rule read, or `None` with its problems said, where a tier or a pattern is none.
fn rule_of(
    entry: &RuleEntry,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Rule> {
    let tier = tier_at(&entry.tier, &Places::key(at, "tier"), file, problems);
    let ladder_at = Places::key(at, "ladder");
    let ladder: Vec<Option<Tier>> = entry
        .ladder
        .iter()
        .enumerate()
        .map(|(index, text)| tier_at(text, &Places::item(&ladder_at, index), file, problems))
        .collect();
    let paths_at = Places::key(&Places::key(at, "match"), "paths");
    let paths: Vec<Option<PathGlob>> = entry
        .matches
        .paths
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let glob = PathGlob::new(text);
            if glob.is_none() {
                problems.push(file.problem(
                    &Places::item(&paths_at, index),
                    Code::BadPattern,
                    "a pattern of paths in a workspace: names joined by `/`, `**` alone in its name, `*` within a name, and no `:`, `\\`, control character, empty name, `.` or `..`",
                ));
            }
            glob
        })
        .collect();
    Some(Rule {
        name: entry.name.clone(),
        pin: entry.pin,
        role: entry.matches.role.clone(),
        kind: entry.matches.kind.clone(),
        paths: paths.into_iter().collect::<Option<_>>()?,
        tier: tier?,
        harness: entry.harness.clone(),
        ladder: ladder.into_iter().collect::<Option<_>>()?,
        why: entry.why.clone(),
    })
}

/// The dials of `[tiers]`, in the order of the harnesses' names and then of the tiers as the file
/// writes them, with an `unknown_tier` problem for each key that is no tier.
fn dials_of(
    tiers: BTreeMap<HarnessName, BTreeMap<String, DialEntry>>,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Vec<TierDial> {
    let mut dials = Vec::new();
    for (harness, table) in tiers {
        let above = Places::key("tiers", harness.as_str());
        let mut entries: Vec<(String, DialEntry)> = table.into_iter().collect();
        entries.sort_by_cached_key(|(key, _)| file.places.at(&Places::key(&above, key)));
        for (key, dial) in entries {
            let at = Places::key(&above, &key);
            let settings = [
                ("model", Some(&dial.model)),
                ("effort", dial.effort.as_ref()),
            ];
            for (name, setting) in settings {
                if setting.is_some_and(|setting| !written_setting(setting)) {
                    problems.push(file.problem(
                        &Places::key(&at, name),
                        Code::BadSetting,
                        "a setting of a dial begins with a letter or a digit, so that the harness never reads it as a flag",
                    ));
                }
            }
            if let Some(tier) = tier_at(&key, &at, file, problems) {
                dials.push(TierDial {
                    harness: harness.clone(),
                    tier,
                    model: dial.model,
                    effort: dial.effort,
                });
            }
        }
    }
    dials
}

/// Reads a tier as a file writes it.
pub fn tier_of(text: &str) -> Option<Tier> {
    match text {
        "deep" => Some(Tier::Deep),
        "standard" => Some(Tier::Standard),
        "fast" => Some(Tier::Fast),
        "bulk" => Some(Tier::Bulk),
        "max" => Some(Tier::Max),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hive_core::strategy::config;
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;
    use crate::file::{FilePath, Memory, Root};
    use crate::kind::Kinds;
    use crate::problem::Severity;
    use crate::registry::{Origin, Snapshot, load};

    /// The snapshot of one router file in a home, with the shipped one.
    fn loaded(text: &str) -> Snapshot {
        let memory = Memory::new();
        memory.write(&Path::new("home").join("router.toml"), text.as_bytes());
        load(
            &Kinds::new().with(RouterKind),
            &[Root::Home(Path::new("home").to_owned())],
            &memory,
        )
    }

    /// The definition of the home's router file.
    fn definition(snapshot: &Snapshot) -> RouterDefinition {
        let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
        let path = FilePath::new("router.toml").unwrap_or_else(|| panic!("a path"));
        match snapshot.find::<RouterKind>(&origin, &path) {
            Some(loaded) => loaded.definition.clone(),
            None => panic!("the router file did not load: {:?}", snapshot.problems()),
        }
    }

    /// The line, the column and the code of each problem.
    fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
        snapshot
            .problems()
            .iter()
            .map(|problem| (problem.line, problem.column, problem.code))
            .collect()
    }

    /// A pattern of a text that is one.
    fn glob(text: &str) -> PathGlob {
        PathGlob::new(text).unwrap_or_else(|| panic!("{text:?} is a pattern"))
    }

    #[test]
    fn every_shipped_file_loads_without_a_problem() {
        let snapshot = load(&Kinds::new().with(RouterKind), &[], &Memory::new());
        assert_eq!(snapshot.problems(), &[]);
        let shipped = snapshot.all::<RouterKind>();
        assert_eq!(shipped.len(), SHIPPED.len());
        let router = &shipped[0].definition;
        assert_eq!(router.default, Some(Tier::Standard));
        assert!(router.rules.is_empty(), "the shipped file holds no rule");
        // Every tier on the one harness that Hive ships an adapter for, in the order of the table
        // of docs/concepts/model-and-effort.md.
        let tiers: Vec<(&str, Tier)> = router
            .tiers
            .iter()
            .map(|dial| (dial.harness.as_str(), dial.tier))
            .collect();
        assert_eq!(
            tiers,
            [
                ("claude-code", Tier::Deep),
                ("claude-code", Tier::Standard),
                ("claude-code", Tier::Fast),
                ("claude-code", Tier::Bulk),
                ("claude-code", Tier::Max),
            ]
        );
    }

    #[test]
    fn every_shipped_tier_names_a_model_that_the_shipped_price_table_prices() {
        use hive_core::cost::TokenClass;

        let snapshot = load(&crate::kinds::every(), &[], &Memory::new());
        assert_eq!(snapshot.problems(), &[]);
        let list = crate::kinds::prices::of(&snapshot).unwrap_or_else(|| panic!("a table"));
        let routers = snapshot.all::<RouterKind>();
        assert!(!routers[0].definition.tiers.is_empty());
        for dial in &routers[0].definition.tiers {
            let model = dial.model.as_str();
            for class in [TokenClass::Input {}, TokenClass::Output {}] {
                let row = list.table.row(&dial.model, class, list.as_of(), &[], 1);
                assert!(
                    matches!(row, Ok(Some(_))),
                    "{model} has no row of {class:?}: {row:?}"
                );
            }
            assert!(list.window(&dial.model).is_some(), "{model} has no window");
        }
    }

    #[test]
    fn rules_keep_the_order_of_the_file() {
        let router = definition(&loaded(
            "[[rule]]\nname = \"zeta\"\nmatch = { role = \"reviewer\" }\ntier = \"deep\"\n\n\
             [[rule]]\nname = \"alpha\"\npin = true\nmatch = { kind = \"bulk-read\", paths = [\"docs/**\"] }\ntier = \"bulk\"\nharness = \"claude-code\"\nladder = [\"standard\", \"max\"]\nwhy = \"reading\"\n\n\
             [default]\ntier = \"fast\"\nharness = \"claude-code\"\n",
        ));
        let names: Vec<&str> = router.rules.iter().map(|rule| rule.name.as_str()).collect();
        assert_eq!(names, ["zeta", "alpha"]);
        let alpha = &router.rules[1];
        assert!(alpha.pin);
        assert_eq!(alpha.tier, Tier::Bulk);
        assert_eq!(alpha.ladder, [Tier::Standard, Tier::Max]);
        assert_eq!(alpha.paths, [glob("docs/**")]);
        assert_eq!(
            alpha.kind.as_ref().map(PlainName::as_str),
            Some("bulk-read")
        );
        assert_eq!(alpha.why.as_deref(), Some("reading"));
        assert_eq!(router.default, Some(Tier::Fast));
        assert_eq!(
            router.harness.as_ref().map(HarnessName::as_str),
            Some("claude-code")
        );
    }

    #[test]
    fn the_tiers_keep_the_order_of_the_file_within_a_harness() {
        let router = definition(&loaded(
            "[tiers.omp]\nmax = { model = \"m-1\" }\nbulk = { model = \"m-2\", effort = \"low\" }\n\n\
             [tiers.claude-code]\nfast = { model = \"haiku\" }\ndeep = { model = \"opus\", effort = \"high\" }\n",
        ));
        let tiers: Vec<(&str, Tier, &str, Option<&str>)> = router
            .tiers
            .iter()
            .map(|dial| {
                (
                    dial.harness.as_str(),
                    dial.tier,
                    dial.model.as_str(),
                    dial.effort.as_ref().map(DialSetting::as_str),
                )
            })
            .collect();
        assert_eq!(
            tiers,
            [
                ("claude-code", Tier::Fast, "haiku", None),
                ("claude-code", Tier::Deep, "opus", Some("high")),
                ("omp", Tier::Max, "m-1", None),
                ("omp", Tier::Bulk, "m-2", Some("low")),
            ]
        );
    }

    #[test]
    fn a_rule_without_a_name_is_missing_key() {
        let snapshot = loaded("[[rule]]\ntier = \"deep\"\n");
        assert_eq!(said(&snapshot), [(1, 1, Code::MissingKey)]);
        assert!(snapshot.problems()[0].message.contains("name"));
    }

    #[test]
    fn a_second_rule_of_one_name_is_duplicate_name() {
        let snapshot = loaded(
            "[[rule]]\nname = \"same\"\nmatch = { role = \"a\" }\ntier = \"deep\"\n\n\
             [[rule]]\nname = \"same\"\nmatch = { role = \"b\" }\ntier = \"fast\"\n\n\
             [[rule]]\nname = \"same\"\nmatch = { role = \"c\" }\ntier = \"fast\"\n",
        );
        let second = (7, 1, Code::DuplicateName);
        assert_eq!(said(&snapshot), [second, (12, 1, Code::DuplicateName)]);
        // The third names the first of that name as well, and not the second.
        for problem in snapshot.problems() {
            let message = &problem.message;
            assert!(message.contains("`rule[0]`"), "{message}");
            assert!(!message.contains("same"), "{message}");
        }
    }

    #[test]
    fn a_word_that_is_no_tier_is_unknown_tier_wherever_a_tier_stands() {
        let snapshot = loaded(
            "[[rule]]\nname = \"a\"\ntier = \"huge\"\nladder = [\"max\", \"tiny\"]\n\n\
             [default]\ntier = \"medium\"\n\n\
             [tiers.claude-code]\nhigh = { model = \"opus\" }\n",
        );
        assert_eq!(
            said(&snapshot),
            [
                (3, 1, Code::UnknownTier),
                (4, 18, Code::UnknownTier),
                (7, 1, Code::UnknownTier),
                (10, 1, Code::UnknownTier),
            ]
        );
        for (problem, word) in snapshot
            .problems()
            .iter()
            .zip(["huge", "tiny", "medium", "high"])
        {
            assert_eq!(problem.message, TIERS);
            assert!(!problem.message.contains(word));
        }
    }

    #[test]
    fn a_pattern_that_is_none_is_bad_pattern() {
        for (text, column) in [
            ("../x", 20),
            ("a/**b", 20),
            ("c:/x", 20),
            ("a\\\\b", 20),
            ("a//b", 20),
            ("", 20),
        ] {
            let snapshot = loaded(&format!(
                "[[rule]]\nname = \"a\"\nmatch = {{ paths = [\"ok/**\", \"{text}\"] }}\ntier = \"deep\"\n"
            ));
            assert_eq!(
                said(&snapshot),
                [(3, column + 9, Code::BadPattern)],
                "{text:?}"
            );
        }
        assert!(PathGlob::new(&"a".repeat(PathGlob::MAX_LEN)).is_some());
        assert!(PathGlob::new(&"a".repeat(PathGlob::MAX_LEN + 1)).is_none());
        assert!(PathGlob::new(&"\u{e9}".repeat(PathGlob::MAX_LEN)).is_some());
        assert!(PathGlob::new("a\u{7}").is_none());
        assert!(PathGlob::new("/a").is_none());
        assert!(PathGlob::new("a/**/b/*.rs").is_some());
    }

    #[test]
    fn the_longest_pattern_is_the_longest_path_of_a_workspace() {
        use hive_core::event::artifact::WorkspacePath;

        let longest = WorkspacePath::MAX_LEN;
        let text = |length: usize| format!("{}/**", "a".repeat(length - 3));
        for (length, expected) in [
            (longest, vec![]),
            (longest + 1, vec![(3, 20, Code::BadPattern)]),
        ] {
            let snapshot = loaded(&format!(
                "[[rule]]\nname = \"r\"\nmatch = {{ paths = [\"{}\"] }}\ntier = \"deep\"\n",
                text(length)
            ));
            assert_eq!(said(&snapshot), expected, "{length}");
        }
        // What reads as a pattern is a path of a workspace, once its stars are names.
        assert!(WorkspacePath::try_from(text(longest).replace('*', "x")).is_ok());
    }

    #[test]
    fn a_rule_covered_by_an_earlier_one_never_matches() {
        let snapshot = loaded(
            "[[rule]]\nname = \"all-of-crates\"\nmatch = { paths = [\"crates/**\"] }\ntier = \"deep\"\n\n\
             [[rule]]\nname = \"media\"\nmatch = { role = \"reviewer\", paths = [\"crates/media/*.rs\"] }\ntier = \"max\"\n\n\
             [[rule]]\nname = \"docs\"\nmatch = { paths = [\"docs/**\"] }\ntier = \"fast\"\n",
        );
        assert_eq!(said(&snapshot), [(6, 1, Code::NeverMatches)]);
        let message = &snapshot.problems()[0].message;
        assert!(message.contains("`rule[0]`"), "{message}");
        assert!(!message.contains("all-of-crates"), "{message}");
        // A pin covered by an earlier pin never matches, and so does a rule covered by a pin.
        for (first, second) in [("pin = true\n", "pin = true\n"), ("pin = true\n", "")] {
            let snapshot = loaded(&format!(
                "[[rule]]\nname = \"crates\"\n{first}match = {{ paths = [\"crates/**\"] }}\ntier = \"deep\"\n\n\
                 [[rule]]\nname = \"media\"\n{second}match = {{ paths = [\"crates/media/**\"] }}\ntier = \"max\"\n"
            ));
            assert_eq!(
                said(&snapshot),
                [(7, 1, Code::NeverMatches)],
                "{first:?} {second:?}"
            );
        }
        // A pin after a plain rule that covers it may be tried first, and nothing is said.
        let snapshot = loaded(
            "[[rule]]\nname = \"all-of-crates\"\nmatch = { paths = [\"crates/**\"] }\ntier = \"deep\"\n\n\
             [[rule]]\nname = \"media\"\npin = true\nmatch = { paths = [\"crates/media/**\"] }\ntier = \"max\"\n",
        );
        assert_eq!(said(&snapshot), []);
        // The pin that is meant to hold comes first, and then nothing is said.
        let snapshot = loaded(
            "[[rule]]\nname = \"media\"\npin = true\nmatch = { paths = [\"crates/media/**\"] }\ntier = \"max\"\n\n\
             [[rule]]\nname = \"all-of-crates\"\nmatch = { paths = [\"crates/**\"] }\ntier = \"deep\"\n",
        );
        assert_eq!(said(&snapshot), []);
    }

    /// A rule of a role, a kind and paths.
    fn rule(role: Option<&str>, kind: Option<&str>, paths: &[&str]) -> Rule {
        Rule {
            name: "r".parse().unwrap_or_else(|_| panic!("a name")),
            pin: false,
            role: role.map(|role| role.parse().unwrap_or_else(|_| panic!("a role"))),
            kind: kind.map(|kind| {
                PlainName::try_from(kind.to_owned()).unwrap_or_else(|_| panic!("a kind"))
            }),
            paths: paths.iter().map(|text| glob(text)).collect(),
            tier: Tier::Deep,
            harness: None,
            ladder: Vec::new(),
            why: None,
        }
    }

    #[test]
    fn a_rule_is_covered_only_where_each_part_of_it_is() {
        let every = rule(None, None, &[]);
        let reviewer = rule(Some("reviewer"), None, &[]);
        let writer = rule(Some("writer"), None, &[]);
        let media = rule(None, None, &["crates/media/**"]);
        let reviewer_media = rule(Some("reviewer"), Some("fix"), &["crates/media/src/*.rs"]);
        let two = rule(None, None, &["crates/media/**", "docs/**"]);
        let pinned = |rule: &Rule| Rule {
            pin: true,
            ..rule.clone()
        };
        for (rules, later, expected) in [
            (vec![every.clone(), reviewer.clone()], 1, Some(0)),
            (vec![reviewer.clone(), every.clone()], 1, None),
            (vec![writer.clone(), reviewer.clone()], 1, None),
            (vec![reviewer.clone(), reviewer_media.clone()], 1, Some(0)),
            (vec![media.clone(), reviewer_media.clone()], 1, Some(0)),
            (vec![reviewer_media.clone(), media.clone()], 1, None),
            // A rule with paths matches no request without paths, which a rule without matches.
            (vec![media.clone(), every.clone()], 1, None),
            // Each pattern of the later rule has to be included by one of the earlier.
            (vec![media.clone(), two.clone()], 1, None),
            (vec![two.clone(), media.clone()], 1, Some(0)),
            (
                vec![writer.clone(), every.clone(), media.clone()],
                2,
                Some(1),
            ),
            (vec![every.clone()], 0, None),
            (vec![every.clone()], 5, None),
            // A pin is covered by an earlier pin alone, and covers a later rule of either sort.
            (vec![every.clone(), pinned(&media)], 1, None),
            (vec![pinned(&every), pinned(&media)], 1, Some(0)),
            (vec![pinned(&every), media.clone()], 1, Some(0)),
            (
                vec![every.clone(), pinned(&every), pinned(&media)],
                2,
                Some(1),
            ),
        ] {
            assert_eq!(covered_by(&rules, later), expected, "{rules:?} at {later}");
        }
    }

    #[test]
    fn a_pattern_includes_another_only_where_it_is_certain() {
        for (wide, narrow, expected) in [
            ("**", "a/b/c", true),
            ("**", "**", true),
            ("a/**", "a", true),
            ("a/**", "a/**/b", true),
            ("a/**", "**", false),
            ("a/**", "ab/c", false),
            ("**/b", "b", true),
            ("**/b", "a/x/b", true),
            ("**/b", "a/**/b", true),
            ("*", "a", true),
            ("*", "*", true),
            ("*", "*a", false),
            ("*", "a/b", false),
            ("*", "**", false),
            ("*.rs", "main.rs", true),
            ("*.rs", "main.rsx", false),
            ("*.rs", "*.rs", true),
            ("a*b*c", "aXbYc", true),
            ("src/main.rs", "src/main.rs", true),
            ("src/main.rs", "src/*.rs", false),
            ("agents/**/net/**", "agents/a/net/x.rs", true),
            ("agents/**/net/**", "agents/**/net/**", true),
            ("agents/**/net/**", "agents/a/network/x.rs", false),
        ] {
            assert_eq!(
                glob(wide).includes(&glob(narrow)),
                expected,
                "{wide} and {narrow}"
            );
        }
    }

    #[test]
    fn a_pattern_takes_the_paths_that_it_matches() {
        for (pattern, path, expected) in [
            ("**", "a/b/c", true),
            ("**/b", "b", true),
            ("**/b", "a/x/b", true),
            ("**/b", "a/x/c", false),
            ("a/**", "a", true),
            ("a/**", "a/b/c", true),
            ("a/**", "ab/c", false),
            ("a/**/c", "a/c", true),
            ("a/**/c", "a/x/y/c", true),
            ("a/**/c", "a/x/y", false),
            ("src/*.rs", "src/main.rs", true),
            ("src/*.rs", "src/a/main.rs", false),
            ("src/*.rs", "SRC/main.rs", false),
            ("src/main.rs", "src/main.rs", true),
            ("src/main.rs", "src/main.rsx", false),
            // A sign in the name of a file is that sign, whatever it means in a pattern.
            ("src/*.rs", "src/a*.rs", true),
            ("crates/*/src/**", "crates/a*/src/x.rs", true),
            ("crates/*/src/**", "crates/**/src/x.rs", true),
            ("src/**", "**/x.rs", false),
            ("src/main.rs", "src/*.rs", false),
            ("src/main.rs", "src/**", false),
            ("src/*.rs", "src/a?.rs", true),
            ("src/ab.rs", "src/a?.rs", false),
            ("src/*.rs", "src/[ab].rs", true),
            ("src/a.rs", "src/[ab].rs", false),
            ("src/[ab].rs", "src/[ab].rs", true),
            ("src/*.rs", "src/a\\b.rs", true),
            ("src/a/*.rs", "src/a\\b.rs", false),
        ] {
            assert_eq!(glob(pattern).takes(path), expected, "{pattern} and {path}");
        }
    }

    /// Whether one pattern lies over another by every way there is, from the table of what each of their
    /// ends lies over: what `holds` says in fewer steps.
    fn by_every_way(wide: &str, narrow: &str, fits: Fits) -> bool {
        let wide: Vec<&str> = wide.split('/').collect();
        let narrow: Vec<&str> = narrow.split('/').collect();
        let fits = |i: usize, j: usize| {
            fits(wide[i], narrow[j], &mut Compared::without_end()).unwrap_or(false)
        };
        let mut held = vec![vec![false; narrow.len() + 1]; wide.len() + 1];
        held[wide.len()][narrow.len()] = true;
        for i in (0..wide.len()).rev() {
            for j in (0..=narrow.len()).rev() {
                held[i][j] = if wide[i] == "**" {
                    held[i + 1][j] || (j < narrow.len() && held[i][j + 1])
                } else {
                    j < narrow.len() && fits(i, j) && held[i + 1][j + 1]
                };
            }
        }
        held[0][0]
    }

    /// The rules of a file are compared up to a bound. A file whose patterns spend it does not load, and says
    /// so with the bound, at the rule at which they end and once: no rule is left out in silence.
    #[test]
    fn the_comparing_of_the_rules_of_a_file_ends() {
        let slow = "a/".repeat(500);
        let rules = |count: usize| {
            let of = |n: usize| {
                let path = format!("**/{slow}b{n}");
                format!("[[rule]]\nname = \"r{n}\"\nmatch.paths = [\"{path}\"]\ntier = \"deep\"\n")
            };
            (0..count).map(of).collect::<String>()
        };
        let covered = "[[rule]]\nname = \"a\"\nmatch.paths = [\"a/**\"]\ntier = \"deep\"\n\
                       [[rule]]\nname = \"b\"\nmatch.paths = [\"a/b\"]\ntier = \"deep\"\n";
        let spent = loaded(&format!("{covered}{}", rules(40)));
        let [never, too_large] = spent.problems() else {
            panic!("what was found before is said too: {:?}", said(&spent));
        };
        assert_eq!(never.code, Code::NeverMatches);
        assert_eq!(
            (too_large.code, too_large.severity),
            (Code::TooLarge, Severity::Error)
        );
        assert!(too_large.file.ends_with("router.toml") && too_large.line > 9);
        assert!(too_large.message.contains(&MOST_COMPARED.to_string()));
        assert!(!too_large.message.contains("a/a"), "{too_large}");
        assert_eq!(spent.all::<RouterKind>().len(), 1, "the shipped file alone");
        // With steps to spare the same rules are compared to their end, and hold.
        assert_eq!(definition(&loaded(&rules(9))).rules.len(), 9);

        let two = [rule(None, None, &["a/**"]), rule(None, None, &["a/b"])];
        let two = two.each_ref().map(Laid::of);
        let mut left = Compared(1_000);
        assert!(matches!(covered_within(&two, 1, &mut left), Ok(Some(0))));
        assert!(left.0 > 990, "a short pattern takes few steps: {}", left.0);
        assert!(covered_within(&two, 1, &mut Compared(3)).is_err());
    }

    /// The steps that it takes to look for a rule that covers the last one of a file.
    fn steps_of(rules: &[Rule]) -> usize {
        let laid: Vec<Laid<'_>> = rules.iter().map(Laid::of).collect();
        let mut left = Compared::without_end();
        let covered = covered_within(&laid, rules.len() - 1, &mut left);
        assert!(matches!(covered, Ok(None)), "{covered:?}");
        usize::MAX - left.0
    }

    /// Whatever grows with a file is counted: a rule, a name that is compared whole on either side, and the
    /// characters on which a `*` is tried. What is not counted has no end.
    #[test]
    fn each_work_of_the_comparing_counts_in_steps() {
        let two = |wide: &str, narrow: &str| {
            steps_of(&[rule(None, None, &[wide]), rule(None, None, &[narrow])])
        };
        assert!(two("a", "b") < 10);
        let long = "k".repeat(960);
        for (what, steps, least) in [
            ("a long name over a short one", two(&long, "b"), 60),
            ("a short name over a long one", two("b", &long), 60),
            ("a star over a long name", two("*b", &long), 960),
        ] {
            assert!((least..least + 70).contains(&steps), "{what}: {steps}");
        }
        let reviewer = rule(Some("reviewer"), None, &[]);
        let writer = rule(Some("writer"), None, &[]);
        let earlier = vec![writer; 1_000];
        let steps = steps_of(&[earlier, vec![reviewer]].concat());
        assert_eq!(steps, 1_000, "one for each rule above");
    }

    /// A file that a person writes stays below the bound, one of 200 patterns over 200 paths among them, each
    /// path held against every pattern, since the last pattern alone includes it.
    #[test]
    fn the_rules_that_a_person_writes_are_compared_to_their_end() {
        let all = |of: &dyn Fn(usize) -> String, last: &str| -> Rule {
            let paths: Vec<String> = (1..200).map(of).chain([last.to_owned()]).collect();
            let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
            rule(None, None, &paths)
        };
        for (wide, narrow) in [
            (
                all(&|n| format!("**/*-part-{n}.test.ts"), "packages/**"),
                all(
                    &|n| format!("packages/shop/src/components/basket-row-{n}.test.ts"),
                    "docs",
                ),
            ),
            (
                all(
                    &|n| format!("crates/shop-{n}/src/**/*_made.rs"),
                    "crates/**",
                ),
                all(
                    &|n| format!("crates/shop-other-{n}/src/basket/rows/row_{n}_kept.rs"),
                    "docs",
                ),
            ),
        ] {
            let steps = steps_of(&[wide, narrow]);
            assert!(steps > 200 * 200, "each is held against each: {steps}");
            assert!(steps < MOST_COMPARED, "{steps} steps");
        }
    }

    /// A path of a few short segments, of which some are alike. With `stars` it is a pattern.
    fn drawn(stars: bool) -> impl Strategy<Value = String> {
        let plain = vec!["a", "b", "ab", "bb", "a.b"];
        let wide = vec!["**", "*", "a*", "*b", "a*b"];
        let segments = if stars { [plain, wide].concat() } else { plain };
        vec(select(segments), 1..6).prop_map(|segments| segments.join("/"))
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_048, ..config() })]

        /// Of a path without a star the pattern of its text matches that path alone, so the two
        /// questions have one answer.
        #[test]
        fn a_pattern_takes_a_path_without_a_star_as_it_includes_it(
            pattern in drawn(true),
            path in drawn(false),
        ) {
            let includes = glob(&pattern).includes(&glob(&path));
            prop_assert_eq!(glob(&pattern).takes(&path), includes);
        }

        /// A pattern includes and takes what it does by every way of laying it over the other.
        #[test]
        fn a_pattern_is_laid_over_another_as_by_every_way(
            wide in drawn(true),
            narrow in drawn(true),
        ) {
            let includes = by_every_way(&wide, &narrow, segment_includes);
            prop_assert_eq!(glob(&wide).includes(&glob(&narrow)), includes);
            let takes = by_every_way(&wide, &narrow, segment_fits);
            prop_assert_eq!(glob(&wide).takes(&narrow), takes);
        }
    }

    #[test]
    fn the_file_names_no_account() {
        let snapshot = loaded("[accounts]\nallow = [\"tag:acme\"]\n");
        assert_eq!(said(&snapshot), [(1, 2, Code::UnknownKey)]);
    }

    #[test]
    fn a_router_file_loads_in_a_repository_beside_the_shipped_one() {
        let memory = Memory::new();
        let text = b"[[rule]]\nname = \"a\"\ntier = \"deep\"\n";
        memory.write(&Path::new("repo").join(".hive").join("router.toml"), text);
        memory.write(&Path::new("repo").join(".hive").join("project.toml"), b"");
        let snapshot = load(
            &Kinds::new().with(RouterKind),
            &[Root::Repository(Path::new("repo").to_owned())],
            &memory,
        );
        assert_eq!(
            snapshot.all::<RouterKind>().len(),
            2,
            "{:?}",
            snapshot.problems()
        );
    }
}
