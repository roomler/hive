//! The policy: the routes, the default tier and harness, and what each tier is on each harness.
//!
//! A policy names no account. Which accounts a project may use, and in which order, is the
//! person's, and the state hands it to the router ([`State::accounts`](super::State)).

use hive_core::event::artifact::WorkspacePath;
use hive_core::id::ProjectId;
use hive_core::name::{HarnessName, RoleName, RuleName};
use hive_core::placement::{DialSetting, Tier};

use super::request::{Request, TaskKind};

/// The routes that are in force for a request, in their order, with the default tier and harness
/// and the dials.
///
/// The routes in force are those of the run's project, those that its ancestors hold it to, as a
/// pin of a parent holds in its children beside the child's own rules, and those of the
/// installation's own. Whoever makes the policy puts them together in the order in which they
/// apply. The router does not read the project tree: it takes the routes in the order given, and
/// each route says the project whose routes file declares it ([`Route::project`]). So a policy may
/// hold two routes of one name, one of each of two projects, and they are two routes.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Policy {
    /// The routes, in order, of whichever projects declare them. The first whose [`When`] matches
    /// a request gives its tier.
    pub routes: Vec<Route>,
    /// The tier where no route matches.
    pub default: Tier,
    /// The default harness, where no route that matches names one.
    pub harness: Option<HarnessName>,
    /// What each tier is on each harness. The first dial of a harness and a tier is what that tier
    /// is there, and a later one of the same pair is never read.
    pub dials: Vec<Dial>,
}

impl Policy {
    /// A policy with no route and no default harness, this default tier, and these dials.
    pub fn new(default: Tier, dials: Vec<Dial>) -> Self {
        Self {
            routes: Vec::new(),
            default,
            harness: None,
            dials,
        }
    }

    /// The first route whose [`When`] matches the request, which gives the tier.
    pub fn first_match(&self, request: &Request) -> Option<&Route> {
        self.routes.iter().find(|route| route.when.matches(request))
    }

    /// The route of a name that a project declares, or of the installation's own where the project
    /// is `None`, whose ladder a retry climbs. A route is found by both: one of the same name that
    /// another project declares is another route and is never found in its place. Of two routes
    /// of one project and one name, the first stands.
    pub fn route(&self, name: &RuleName, project: Option<ProjectId>) -> Option<&Route> {
        self.routes
            .iter()
            .find(|route| &route.name == name && route.project == project)
    }

    /// What a tier is on a harness: the first dial of the pair, or `None` where the policy does not
    /// say, and the tier cannot run there.
    pub fn dial(&self, harness: &HarnessName, tier: Tier) -> Option<&Dial> {
        self.dials
            .iter()
            .find(|dial| &dial.harness == harness && dial.tier == tier)
    }
}

/// One route: a named rule of a routes file that gives a tier where it matches.
///
/// A route is named by its name and the project that declares it, since a rule's name is unique
/// only within the project that declares it. A placement whose part it chose names both as the
/// source of that part, a retry names both for its ladder, and a policy finds it by both
/// ([`Policy::route`]).
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Route {
    /// Its name, unique within the project that declares it.
    pub name: RuleName,
    /// The project whose routes file declares it, or `None` for a route of the installation's
    /// own. It is the route's own and may be an ancestor of the request's project, and a placement
    /// names it beside the name.
    pub project: Option<ProjectId>,
    /// When it matches.
    pub when: When,
    /// The tier it gives.
    pub tier: Tier,
    /// The harness it asks for, such as one of another family for a reviewer, where it asks for
    /// one. The router takes it where it has what the request needs.
    pub harness: Option<HarnessName>,
    /// The tiers to retry at after a failed check, in order. The route's own tier comes before
    /// the first.
    pub ladder: Vec<Tier>,
}

impl Route {
    /// A route of this name, declared by this project or the installation's own where it is
    /// `None`, that gives this tier wherever it is asked, with no harness and no ladder.
    pub fn new(name: RuleName, project: Option<ProjectId>, tier: Tier) -> Self {
        Self {
            name,
            project,
            when: When::default(),
            tier,
            harness: None,
            ladder: Vec::new(),
        }
    }
}

/// What a route matches on. Every part it names must match, and a part it does not name matches
/// anything, so the empty `When` matches every request.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
#[non_exhaustive]
pub struct When {
    /// The role of the request.
    pub role: Option<RoleName>,
    /// The kind of the task of the request.
    pub kind: Option<TaskKind>,
    /// Patterns over paths inside a workspace: they match where the request touches a path that
    /// one of them matches. A request that names no path matches none.
    pub paths: Vec<PathPattern>,
}

impl When {
    /// Whether the request matches every part that this names.
    pub fn matches(&self, request: &Request) -> bool {
        let role = self
            .role
            .as_ref()
            .is_none_or(|role| request.role.as_ref() == Some(role));
        let kind = self
            .kind
            .as_ref()
            .is_none_or(|kind| request.kind.as_ref() == Some(kind));
        let paths = self.paths.is_empty()
            || self
                .paths
                .iter()
                .any(|pattern| request.paths.iter().any(|path| pattern.matches(path)));
        role && kind && paths
    }
}

/// A pattern over paths inside a workspace, such as `crates/media/**`.
///
/// Its segments are joined by `/`. A segment `**` stands for any number of segments, none among
/// them; in any other segment `*` stands for any characters but `/`, and every other character
/// for itself. A pattern names a place in a workspace and never a place on a machine, so it keeps
/// the rule of a [`WorkspacePath`]: no `:`, no `\`, no control character, no empty segment and no
/// segment `.` or `..`. A `**` stands alone in its segment.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct PathPattern(String);

impl PathPattern {
    /// The pattern of this text, or `None` where it is none.
    pub fn new(text: &str) -> Option<Self> {
        let fits = !text.is_empty()
            && text.chars().count() <= WorkspacePath::MAX_LEN
            && !text
                .chars()
                .any(|c| c == ':' || c == '\\' || c.is_control())
            && text.split('/').all(|segment| {
                !matches!(segment, "" | "." | "..") && (segment == "**" || !segment.contains("**"))
            });
        fits.then(|| Self(text.to_owned()))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the pattern matches a path, segment by segment.
    pub fn matches(&self, path: &WorkspacePath) -> bool {
        let pattern: Vec<&str> = self.0.split('/').collect();
        let path: Vec<&str> = path.as_str().split('/').collect();
        segments(&pattern, &path)
    }
}

/// Whether segments of a pattern match segments of a path. `matched[i][j]` says whether the
/// pattern from its segment `i` on matches the path from its segment `j` on.
fn segments(pattern: &[&str], path: &[&str]) -> bool {
    let mut matched = vec![vec![false; path.len() + 1]; pattern.len() + 1];
    matched[pattern.len()][path.len()] = true;
    for i in (0..pattern.len()).rev() {
        for j in (0..=path.len()).rev() {
            matched[i][j] = if pattern[i] == "**" {
                matched[i + 1][j] || (j < path.len() && matched[i][j + 1])
            } else {
                j < path.len() && segment(pattern[i], path[j]) && matched[i + 1][j + 1]
            };
        }
    }
    matched[0][0]
}

/// Whether one segment of a pattern, where `*` stands for any characters, matches one segment of
/// a path.
fn segment(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == '*' {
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
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// What one tier is on one harness: its model, its effort, and what it costs beside the others.
///
/// The tiers have no order of their own. Which of two tiers costs less on a harness is what their
/// dials there say, and so a downgrade goes to a tier whose dial costs less on the same harness.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Dial {
    /// The harness.
    pub harness: HarnessName,
    /// The tier.
    pub tier: Tier,
    /// The model the tier is on the harness.
    pub model: DialSetting,
    /// The effort, or `None` where the model has none to set.
    pub effort: Option<DialSetting>,
    /// What it costs, in a unit that is the same for every dial of a policy and for the budget
    /// of the state.
    pub cost: u64,
}

impl Dial {
    /// What a tier is on a harness, and what it costs.
    pub fn new(
        harness: HarnessName,
        tier: Tier,
        model: DialSetting,
        effort: Option<DialSetting>,
        cost: u64,
    ) -> Self {
        Self {
            harness,
            tier,
            model,
            effort,
            cost,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> WorkspacePath {
        WorkspacePath::try_from(text.to_owned()).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    fn pattern(text: &str) -> PathPattern {
        PathPattern::new(text).unwrap_or_else(|| panic!("{text} is a pattern"))
    }

    #[test]
    fn a_pattern_matches_segment_by_segment() {
        for (pattern_text, path_text, expected) in [
            ("crates/media/**", "crates/media/src/lib.rs", true),
            ("crates/media/**", "crates/media", true),
            ("crates/media/**", "crates/mediation/x.rs", false),
            ("agents/**/net/**", "agents/a/b/net/x.rs", true),
            ("agents/**/net/**", "agents/net/x.rs", true),
            ("agents/**/net/**", "agents/a/network/x.rs", false),
            ("docs/*.md", "docs/readme.md", true),
            ("docs/*.md", "docs/a/readme.md", false),
            ("docs/*.md", "docs/.md", true),
            ("*", "a", true),
            ("*", "a/b", false),
            ("**", "a/b/c", true),
            ("a*b*c", "aXbYc", true),
            ("a*b*c", "aXbY", false),
            ("src/main.rs", "src/main.rs", true),
            ("src/main.rs", "src/main.rsx", false),
        ] {
            assert_eq!(
                pattern(pattern_text).matches(&path(path_text)),
                expected,
                "the pattern {pattern_text} and the path {path_text}: look at PathPattern::matches in crates/hive-router/src/contract/policy.rs"
            );
        }
    }

    #[test]
    fn a_pattern_names_no_place_on_a_machine() {
        for text in [
            "", "/abs", "c:/x", "a\\b", "a//b", "a/./b", "../a", "a/**b", "a/b**", "a\u{7}",
        ] {
            assert_eq!(
                PathPattern::new(text),
                None,
                "{text:?} was taken as a pattern: look at PathPattern::new in crates/hive-router/src/contract/policy.rs"
            );
        }
        assert!(PathPattern::new("a/**/b/*.rs").is_some());
    }

    #[test]
    fn a_kind_of_a_task_is_a_name() {
        assert_eq!(
            TaskKind::new("bulk-read").map(|kind| kind.to_string()),
            Some("bulk-read".to_owned())
        );
        for text in ["", "Bulk", "-x", "con", &"x".repeat(65), "a b"] {
            assert_eq!(TaskKind::new(text), None, "{text:?}");
        }
    }
}
