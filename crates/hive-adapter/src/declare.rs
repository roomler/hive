//! What an adapter declares about its harness, and the token that a version of the harness was
//! tested.

use core::cmp::Ordering;
use core::fmt;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{KindName, Source};
use hive_core::name::HarnessName;
use hive_rules::contract::{Can, Point};

/// What an adapter declares of its harness. The router and the cockpit read it instead of
/// assuming, and the daemon reads from it what an answer may do at each point.
///
/// A missing capability degrades one feature, never the adapter: a harness without hooks that can
/// block is observed and not steered, and one that cannot answer a permission from outside shows
/// its needs-you items as "attach to the terminal".
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Declaration {
    /// The harness.
    pub harness: HarnessName,
    /// The versions of the harness that the adapter was tested against. Only these are steered.
    pub tested: Vec<VersionRange>,
    /// The levels the adapter reaches the harness on, at least one.
    pub levels: BTreeSet<AdapterLevel>,
    /// What the harness can do, each through the levels that reach it, which are levels of
    /// [`Declaration::levels`]. A capability not named is one the harness does not have, or that
    /// the adapter has not confirmed.
    pub capabilities: BTreeMap<Capability, BTreeSet<AdapterLevel>>,
    /// What each hook point of the harness lets an answer do. A point not named has no hook. A
    /// point lets an answer do no more than the most that an answer may do there
    /// ([`Point::most`]), so no rewrite at the point of a permission, whatever the harness lets a
    /// hook do. It lets an answer do more than let what passes go on only where the harness has
    /// hooks that can block or rewrite ([`Capability::BlockingHooks`]), and rewrite a tool's
    /// result only where a hook can change the result of the harness's own tools
    /// ([`Capability::RewriteOwnToolResult`]).
    pub points: BTreeMap<Point, Can>,
    /// Which source writes which event.
    pub writers: Writers,
    /// Where the harness's own ids of its sessions are unique.
    pub session_ids: IdScope,
}

impl Declaration {
    /// The declaration of a harness that is reached on these levels, with no tested version, no
    /// capability, no hook and no writer yet.
    pub fn new(harness: HarnessName, levels: BTreeSet<AdapterLevel>, session_ids: IdScope) -> Self {
        Self {
            harness,
            tested: Vec::new(),
            levels,
            capabilities: BTreeMap::new(),
            points: BTreeMap::new(),
            writers: Writers::default(),
            session_ids,
        }
    }

    /// Whether the harness has a capability.
    pub fn can(&self, capability: Capability) -> bool {
        self.capabilities.contains_key(&capability)
    }

    /// The token that lets Hive steer this version of the harness, or why it is not given: the
    /// version is in no range that the adapter was tested against. An untested version is
    /// observed, with a warning, and never steered.
    ///
    /// It is the one constructor of a token. An adapter calls it, for a version that its harness
    /// reported. The daemon takes its tokens from two places only: what an adapter made of an input
    /// that reported a tested version ([`crate::Observed::tested`]), and the call that asks the
    /// harness installed on the node for its version ([`crate::Control::installed`]). A token made
    /// otherwise still steers nothing that it should not: every call of [`crate::Control`] that
    /// changes a session compares the token's version with the version that the session's harness
    /// reported.
    pub fn tested(&self, version: &HarnessVersion) -> Result<Tested, Untested> {
        if self.tested.iter().any(|range| range.holds(version)) {
            Ok(Tested {
                harness: self.harness.clone(),
                version: version.clone(),
            })
        } else {
            Err(Untested {
                harness: self.harness.clone(),
                version: version.clone(),
            })
        }
    }

    /// Whether this declaration gives the token: it is of this harness, and of a version that this
    /// declaration was tested against. An adapter steers only with a token that its own
    /// declaration gives, so a token made from another declaration steers nothing.
    pub fn gives(&self, tested: &Tested) -> bool {
        self.tested(&tested.version).as_ref() == Ok(tested)
    }
}

/// A level an adapter reaches its harness on. An adapter may use more than one. It is named apart
/// from the level of control of `hive-core` (`hive_core::event::placement::Level`), which is the
/// one `Level` of the workspace.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum AdapterLevel {
    /// A process per prompt, line-delimited JSON out, kill to cancel, a session id to resume. Every
    /// harness has it.
    Exec,
    /// The harness's own live protocol.
    Native,
    /// The Agent Client Protocol, over standard input and output.
    Acp,
}

impl AdapterLevel {
    /// Every level, in the order of the page of the harness, each once.
    pub const ALL: &'static [Self] = &[Self::Exec, Self::Native, Self::Acp];
}

/// What a harness can do, as the table of capabilities of the page of the harness names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum Capability {
    /// A structured event stream.
    EventStream,
    /// Live follow-up prompts.
    FollowUp,
    /// Steering in the middle of a turn.
    SteerMidTurn,
    /// Interrupting a turn.
    Interrupt,
    /// Answering a permission from outside, by [`crate::Steer::AnswerPermission`] or by a way of the
    /// adapter that compares the call which waits with the one that the person was shown.
    AnswerPermission,
    /// Answering a question from outside.
    AnswerQuestion,
    /// Hooks that can block or rewrite.
    BlockingHooks,
    /// A hook can change the result of the harness's own tools.
    RewriteOwnToolResult,
    /// Sub-agents with their own model.
    SubAgentModel,
    /// It tells which sub-agent did what.
    SubAgentAttribution,
    /// It reports money, and not only tokens.
    ReportsMoney,
    /// It reports subscription limits.
    ReportsLimits,
    /// The account's home can be chosen per process.
    AccountHomePerProcess,
    /// It reads the file of instructions for agents of a workspace.
    ReadsAgentsFile,
    /// It reads Agent Skills.
    ReadsSkills,
    /// It is an MCP client.
    McpClient,
    /// A session can be resumed.
    Resume,
    /// A session can be forked.
    Fork,
    /// It takes a session id that Hive gives at launch.
    TakesSessionId,
    /// It has a mode in which a session loads nothing by itself ([`crate::Launch::alone`]), in the
    /// releases that the adapter names.
    StartsAlone,
}

impl Capability {
    /// Every capability, in the order of the table of the page of the harness, each once.
    pub const ALL: &'static [Self] = &[
        Self::EventStream,
        Self::FollowUp,
        Self::SteerMidTurn,
        Self::Interrupt,
        Self::AnswerPermission,
        Self::AnswerQuestion,
        Self::BlockingHooks,
        Self::RewriteOwnToolResult,
        Self::SubAgentModel,
        Self::SubAgentAttribution,
        Self::ReportsMoney,
        Self::ReportsLimits,
        Self::AccountHomePerProcess,
        Self::ReadsAgentsFile,
        Self::ReadsSkills,
        Self::McpClient,
        Self::Resume,
        Self::Fork,
        Self::TakesSessionId,
        Self::StartsAlone,
    ];
}

/// Which source of the adapter writes which event, so that one occurrence is written once.
///
/// It names only kinds of this build, each under the keying that the kind declares, and each for
/// a source of the adapter and never `hive`. A kind is named by its type, with `KindName::of`, so
/// that a kind that this build does not have does not compile:
///
/// ```
/// use std::collections::BTreeMap;
///
/// use hive_adapter::Writers;
/// use hive_core::event::{KindName, Source, session, turn};
///
/// let mut writers = Writers::default();
/// // `session.compacted` has no key: the hook alone writes it.
/// writers.unkeyed = BTreeMap::from([(KindName::of::<session::Compacted>(), Source::Hook)]);
/// // `turn.started` is keyed by its occurrence: where the harness gives no id of the prompt, the
/// // hook alone writes it, with a made id.
/// writers.unidentified = BTreeMap::from([(KindName::of::<turn::Started>(), Source::Hook)]);
/// assert_eq!(writers.unkeyed.keys().next().map(KindName::as_str), Some("session.compacted"));
/// ```
#[derive(Clone, PartialEq, Eq, Default, Debug)]
#[non_exhaustive]
pub struct Writers {
    /// For each kind with no key, the one source of this adapter that writes it. Another source
    /// that sees the same occurrence writes nothing of it.
    pub unkeyed: BTreeMap<KindName, Source>,
    /// For each kind keyed by its occurrence, the one source that writes it, with a made id, where
    /// the harness gives no id of the occurrence. Another source writes it only with the harness's
    /// id.
    pub unidentified: BTreeMap<KindName, Source>,
}

/// Where a harness's own ids of its sessions are unique.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum IdScope {
    /// On one node only: the id of a session is derived with the node.
    Node,
    /// Everywhere: the id of a session is derived without the node.
    Everywhere,
}

/// A version of a harness, as the harness reports it, such as `2.1.4`.
///
/// 1 to 64 characters of printable ASCII. Versions are ordered by their parts between dots, from
/// the first: a part of digits as a number, before every part that is not, and a part that is not
/// by its text. A version that runs out of parts first comes first, so `2.1` comes before `2.1.0`.
/// Two numbers of one value, such as `1` and `01`, are ordered by their text, so that two versions
/// are equal exactly where their texts are.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct HarnessVersion(String);

impl HarnessVersion {
    /// The version a harness reported, or why it is none.
    pub fn from_reported(text: &str) -> Result<Self, NotVersion> {
        let ok = (1..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_graphic());
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(NotVersion)
        }
    }

    /// The version as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The order of two parts of a version: a number before a text, numbers by their value and then
/// by their text, texts by their text.
fn part_order(one: &str, other: &str) -> Ordering {
    let number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    match (number(one), number(other)) {
        (true, true) => {
            let value = |part: &str| {
                let digits = part.trim_start_matches('0');
                (digits.len(), digits.to_owned())
            };
            value(one).cmp(&value(other)).then_with(|| one.cmp(other))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => one.cmp(other),
    }
}

impl PartialOrd for HarnessVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HarnessVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let mut mine = self.0.split('.');
        let mut theirs = other.0.split('.');
        loop {
            match (mine.next(), theirs.next()) {
                (Some(one), Some(two)) => match part_order(one, two) {
                    Ordering::Equal => {}
                    unequal => return unequal,
                },
                (None, Some(_)) => return Ordering::Less,
                (Some(_), None) => return Ordering::Greater,
                (None, None) => return Ordering::Equal,
            }
        }
    }
}

impl fmt::Display for HarnessVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A text a harness reported that is no version.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotVersion;

impl fmt::Display for NotVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a version is 1 to 64 printable ASCII characters")
    }
}

impl std::error::Error for NotVersion {}

/// The versions from one to another that the adapter was tested against. The first is not after
/// the last.
///
/// A range holds its two ends and, between them, the versions whose parts are all numbers, such as
/// `1.4` or `1.5.2` between `1.0` and `1.9`. A text that was never a release between two tested
/// versions, such as a nightly build `1.3.7-nightly`, is in a range only as one of its ends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct VersionRange {
    /// The first.
    pub first: HarnessVersion,
    /// The last.
    pub last: HarnessVersion,
}

impl VersionRange {
    /// The versions from the first to the last, or `None` where the first is after the last.
    pub fn new(first: HarnessVersion, last: HarnessVersion) -> Option<Self> {
        (first <= last).then_some(Self { first, last })
    }

    /// Whether the range holds a version: one of its ends, or a version between them whose parts
    /// are all numbers.
    pub fn holds(&self, version: &HarnessVersion) -> bool {
        let numbers = version
            .as_str()
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
        *version == self.first
            || *version == self.last
            || (numbers && &self.first < version && version < &self.last)
    }
}

/// The token that a version of a harness was tested: what launching, steering, carrying over,
/// stopping and every reply to a hook other than "go on" require. Only [`Declaration::tested`]
/// makes it, and an adapter takes only a token that its own declaration gives
/// ([`Declaration::gives`]). So an unknown version of a harness is observed and never steered.
///
/// The daemon takes a token from what an adapter made of an input whose harness reported a tested
/// version ([`crate::Observed::tested`]), or from the call that asks the harness installed on the
/// node ([`crate::Control::installed`]). It gives the token of an input back with the reply to the
/// hook of that very input ([`crate::Adapter::reply`]), and keeps a token with the session for
/// every call that steers. An adapter compares the token's version with
/// the version that the session's harness reported, so a session of an untested version is never
/// steered, whoever made the token:
///
/// ```
/// use std::sync::Arc;
///
/// use hive_adapter::{Control, ControlError, Launch, Launched, Sink, Steer};
///
/// fn launch_and_interrupt(
///     control: &dyn Control,
///     launch: Launch,
///     sink: Arc<dyn Sink>,
/// ) -> Result<Launched, ControlError> {
///     let tested = control.installed()?;
///     let launched = control.launch(launch, &tested, sink)?;
///     control.steer(&launched.reach, Steer::Interrupt, &tested)?;
///     Ok(launched)
/// }
/// ```
///
/// Code that steers without the token does not compile. The token is made by a declaration:
///
/// ```
/// use hive_adapter::{Control, ControlError, Declaration, HarnessVersion, Reach, Steer, Tested};
///
/// fn interrupt(
///     control: &dyn Control,
///     reach: &Reach,
///     declaration: &Declaration,
///     version: &HarnessVersion,
/// ) -> Result<(), ControlError> {
///     let tested = declaration.tested(version).map_err(ControlError::Untested)?;
///     control.steer(reach, Steer::Interrupt, &tested)
/// }
/// ```
///
/// and by nothing else outside this crate (E0451, a private field):
///
/// ```compile_fail
/// use hive_adapter::{Control, ControlError, Declaration, HarnessVersion, Reach, Steer, Tested};
///
/// fn interrupt(
///     control: &dyn Control,
///     reach: &Reach,
///     declaration: &Declaration,
///     version: &HarnessVersion,
/// ) -> Result<(), ControlError> {
///     let tested = Tested { harness: declaration.harness.clone(), version: version.clone() };
///     control.steer(reach, Steer::Interrupt, &tested)
/// }
/// ```
///
/// A steer is sent with a token:
///
/// ```
/// use hive_adapter::{Control, ControlError, Declaration, HarnessVersion, Reach, Steer};
///
/// fn interrupt(
///     control: &dyn Control,
///     reach: &Reach,
///     declaration: &Declaration,
///     version: &HarnessVersion,
/// ) -> Result<(), ControlError> {
///     control.steer(reach, Steer::Interrupt, &declaration.tested(version).map_err(ControlError::Untested)?)
/// }
/// ```
///
/// and not without one (E0061, an argument missing):
///
/// ```compile_fail
/// use hive_adapter::{Control, ControlError, Declaration, HarnessVersion, Reach, Steer};
///
/// fn interrupt(
///     control: &dyn Control,
///     reach: &Reach,
///     declaration: &Declaration,
///     version: &HarnessVersion,
/// ) -> Result<(), ControlError> {
///     control.steer(reach, Steer::Interrupt)
/// }
/// ```
///
/// A token keeps the version that it was made for, which the comparison with the session's
/// version reads:
///
/// ```
/// use hive_adapter::{HarnessVersion, Tested};
///
/// fn another_version(mut tested: Tested, version: HarnessVersion) -> Tested {
///     tested
/// }
/// ```
///
/// and outside this crate nothing changes it (E0616, a private field):
///
/// ```compile_fail
/// use hive_adapter::{HarnessVersion, Tested};
///
/// fn another_version(mut tested: Tested, version: HarnessVersion) -> Tested {
///     tested.version = version;
///     tested
/// }
/// ```
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tested {
    harness: HarnessName,
    version: HarnessVersion,
}

impl Tested {
    /// The harness.
    pub fn harness(&self) -> &HarnessName {
        &self.harness
    }

    /// The version.
    pub fn version(&self) -> &HarnessVersion {
        &self.version
    }
}

/// A version that the adapter was not tested against: it is observed, and never steered.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Untested {
    /// The harness.
    pub harness: HarnessName,
    /// The version.
    pub version: HarnessVersion,
}

impl fmt::Display for Untested {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} is not a version its adapter was tested against: it is observed and not steered",
            self.harness, self.version
        )
    }
}

impl std::error::Error for Untested {}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::test_runner::TestRunner;

    use super::*;

    fn version(text: &str) -> HarnessVersion {
        HarnessVersion::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    /// A token made from its parts, or one whose version was changed after it was made, is not
    /// given by the declaration where its version is not tested. Outside this crate neither line
    /// compiles (the doc of [`Tested`] shows them refused), and here they compile, so that a
    /// rename of what they name stops this build as well.
    #[test]
    fn a_token_made_or_changed_by_hand_is_not_given() {
        let harness: HarnessName = "some-harness"
            .parse()
            .unwrap_or_else(|error| panic!("{error:?}"));
        let mut declaration =
            Declaration::new(harness, BTreeSet::from([AdapterLevel::Exec]), IdScope::Node);
        declaration.tested.push(VersionRange {
            first: version("1.0"),
            last: version("1.9"),
        });
        let declaration = &declaration;
        let version = &version("2.0");
        let tested = Tested {
            harness: declaration.harness.clone(),
            version: version.clone(),
        };
        assert!(
            !declaration.gives(&tested),
            "{declaration:?} gives {tested:?}, a token of a version that it was not tested against. Next: give a token only of a version in a tested range, in Declaration::gives in crates/hive-adapter/src/declare.rs"
        );
        let mut tested = declaration
            .tested(&HarnessVersion::from_reported("1.4").unwrap_or_else(|error| panic!("{error}")))
            .unwrap_or_else(|untested| panic!("{untested}"));
        let version = version.clone();
        tested.version = version;
        assert!(
            !declaration.gives(&tested),
            "{declaration:?} gives {tested:?}, a token whose version was changed to one that it was not tested against. Next: compare the version of the token in Declaration::gives in crates/hive-adapter/src/declare.rs"
        );
    }

    /// Versions are ordered by their parts between dots: numbers by their value and before texts,
    /// a version that runs out of parts first before the other, and two versions are equal exactly
    /// where their texts are.
    #[test]
    fn versions_are_ordered_by_their_parts() {
        let ordered = [
            "0.9",
            "1",
            "1.0",
            "1.01",
            "1.1",
            "1.2",
            "1.9",
            "1.10",
            "1.10.0",
            "1.a",
            "1.b",
            "2",
            "10",
            "10.0-beta",
            "a",
        ];
        for pair in ordered.windows(2) {
            assert!(
                version(pair[0]) < version(pair[1]),
                "{} comes before {}: look at Ord for HarnessVersion in crates/hive-adapter/src/declare.rs",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(
            NotVersion.to_string(),
            "a version is 1 to 64 printable ASCII characters"
        );
        for text in ["", "1 0", "1.0\n", "é", &"9".repeat(65)] {
            assert_eq!(
                HarnessVersion::from_reported(text),
                Err(NotVersion),
                "{text:?}"
            );
        }
        let mut runner = TestRunner::new(hive_core::strategy::config());
        let text = "[0-9a.]{1,6}";
        runner
            .run(&(text, text, text), |(one, two, three)| {
                let (one, two, three) = (version(&one), version(&two), version(&three));
                prop_assert_eq!(one.cmp(&two) == Ordering::Equal, one == two);
                prop_assert_eq!(one.cmp(&two), two.cmp(&one).reverse());
                if one <= two && two <= three {
                    prop_assert!(one <= three);
                }
                Ok(())
            })
            .unwrap_or_else(|error| {
                panic!("the order of versions is not a total order that agrees with equality: look at Ord for HarnessVersion in crates/hive-adapter/src/declare.rs: {error}")
            });
    }

    /// A range holds its ends and what lies between, and no range runs backwards. A declaration
    /// gives a token for a version in a range, and takes back only the tokens it gives.
    #[test]
    fn a_declaration_gives_a_token_only_for_a_tested_version() {
        assert_eq!(VersionRange::new(version("2"), version("1")), None);
        let range = VersionRange::new(version("1.0"), version("1.9"))
            .unwrap_or_else(|| panic!("1.0 is not after 1.9"));
        for (text, holds) in [
            ("0.9", false),
            ("1.0", true),
            ("1.5.2", true),
            ("1.05", true),
            ("1.9", true),
            ("1.3.7-nightly", false),
            ("1.5-beta", false),
            ("1.5.", false),
            ("1.9.1", false),
            ("1.10", false),
        ] {
            assert_eq!(
                range.holds(&version(text)),
                holds,
                "{text}: a range holds its ends and the versions of numbers between them: look at VersionRange::holds in crates/hive-adapter/src/declare.rs"
            );
        }
        let nightly = VersionRange::new(version("1.3"), version("1.9-nightly"))
            .unwrap_or_else(|| panic!("1.3 is not after 1.9-nightly"));
        for (text, holds) in [
            ("1.9-nightly", true),
            ("1.4", true),
            ("1.9", true),
            ("1.4-nightly", false),
        ] {
            assert_eq!(nightly.holds(&version(text)), holds, "{text}");
        }

        let declaration = |name: &str| {
            let harness: HarnessName = name.parse().unwrap_or_else(|error| panic!("{error:?}"));
            let mut declaration =
                Declaration::new(harness, BTreeSet::from([AdapterLevel::Exec]), IdScope::Node);
            declaration.tested.push(range.clone());
            declaration
        };
        let mine = declaration("mine");
        let token = mine
            .tested(&version("1.4"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(token.harness().as_str(), "mine");
        assert_eq!(token.version().as_str(), "1.4");
        assert!(mine.gives(&token));
        let untested = mine
            .tested(&version("2.0"))
            .expect_err("2.0 is in no range");
        assert_eq!(
            untested.to_string(),
            "mine 2.0 is not a version its adapter was tested against: it is observed and not steered"
        );
        let other = declaration("other")
            .tested(&version("1.4"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !mine.gives(&other),
            "a token of another harness steers nothing: look at Declaration::gives"
        );
        let mut wider = declaration("mine");
        wider.tested = vec![VersionRange {
            first: version("0"),
            last: version("9"),
        }];
        let forged = wider
            .tested(&version("2.0"))
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !mine.gives(&forged),
            "a token of a version that this declaration was not tested against steers nothing: look at Declaration::gives"
        );
        assert!(
            mine.can(Capability::EventStream)
                == mine.capabilities.contains_key(&Capability::EventStream)
        );
    }

    /// The words of the page of the harness for a capability: its row of the table of
    /// capabilities. A capability added to the enum does not compile here until it has its words.
    fn words_of_capability(capability: Capability) -> &'static str {
        match capability {
            Capability::EventStream => "structured event stream",
            Capability::FollowUp => "live follow-up prompts",
            Capability::SteerMidTurn => "steer in the middle of a turn",
            Capability::Interrupt => "interrupt a turn",
            Capability::AnswerPermission => "answer a permission from outside",
            Capability::AnswerQuestion => "answer a question from outside",
            Capability::BlockingHooks => "hooks that can block or rewrite",
            Capability::RewriteOwnToolResult => {
                "a hook can change the result of the harness's own tools"
            }
            Capability::SubAgentModel => "sub-agents with their own model",
            Capability::SubAgentAttribution => "tells which sub-agent did what",
            Capability::ReportsMoney => "reports money, not only tokens",
            Capability::ReportsLimits => "reports subscription limits",
            Capability::AccountHomePerProcess => "account home selectable per process",
            Capability::ReadsAgentsFile => "reads `AGENTS.md`",
            Capability::ReadsSkills => "reads Agent Skills",
            Capability::McpClient => "MCP client",
            Capability::Resume => "resume a session",
            Capability::Fork => "fork a session",
            Capability::TakesSessionId => "takes a session id from Hive",
            Capability::StartsAlone => "starts with nothing loaded by itself",
        }
    }

    /// The words of the page of the harness for a level: its item of the list of the three ways to
    /// reach a harness.
    fn words_of_level(level: AdapterLevel) -> &'static str {
        match level {
            AdapterLevel::Exec => "Exec",
            AdapterLevel::Native => "Native control",
            AdapterLevel::Acp => "ACP",
        }
    }

    /// The capabilities are the rows of the table of capabilities of the page of the harness, in
    /// both directions and in its order: a row that names no capability fails, as does a
    /// capability that has no row.
    #[test]
    fn the_capabilities_are_the_rows_of_the_page() {
        let rows = crate::page::first_cells("Capabilities");
        let named: Vec<&str> = Capability::ALL
            .iter()
            .map(|capability| words_of_capability(*capability))
            .collect();
        for row in &rows {
            assert!(
                named.contains(&row.as_str()),
                "The row {row:?} of the table of capabilities of docs/concepts/harness.md names no capability of Capability::ALL. Next: add the capability to Capability, to Capability::ALL and to words_of_capability in crates/hive-adapter/src/declare.rs, or take the row out of the page"
            );
        }
        for (capability, words) in Capability::ALL.iter().zip(&named) {
            assert!(
                rows.iter().any(|row| row == words),
                "Capability::{capability:?} has no row {words:?} in the table of capabilities of docs/concepts/harness.md. Next: add the row to the page, with a cell for each harness, or take the capability out of Capability"
            );
        }
        assert_eq!(
            rows, named,
            "The rows of the table of capabilities of docs/concepts/harness.md are not those of Capability::ALL, each once, in the same order. Next: list each capability once in Capability::ALL, in the order of the page"
        );
    }

    /// The levels are the items of the list of the three ways to reach a harness of the page of the
    /// harness, in both directions and in its order.
    #[test]
    fn the_levels_are_the_ways_of_the_page() {
        let section = crate::page::section("Three ways to reach a harness");
        let items: Vec<&str> = section
            .lines()
            .filter_map(|line| line.strip_prefix("- **"))
            .filter_map(|line| line.split_once("**").map(|(words, _)| words))
            .collect();
        let named: Vec<&str> = AdapterLevel::ALL
            .iter()
            .map(|level| words_of_level(*level))
            .collect();
        assert_eq!(
            items, named,
            "The ways to reach a harness of docs/concepts/harness.md are not the levels of AdapterLevel::ALL, each once, in the same order. Next: give each way of the page a level, in AdapterLevel, AdapterLevel::ALL and words_of_level in crates/hive-adapter/src/declare.rs, or take the way out of the page"
        );
    }
}
