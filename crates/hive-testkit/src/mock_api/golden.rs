//! The format of a golden log of the API: what the mock server reads, and what the test kit (B06)
//! writes its golden logs in and names as `golden::format`.
//!
//! A golden log is a folder with two files.
//!
//! - **[`EVENTS`], `events.jsonl`:** the log, one stored text of an event per line, each line
//!   ending with one line feed, in the order of the log. The first line is position 1. A line is
//!   kept as it is, byte for byte: an event that this build cannot read in full stays in the log.
//!   Each line is a text given to a store in the order of the file, and the rule of the store
//!   decides which text of an id stands (`held_first` and the doc of `Writer::append` in
//!   `hive_store::contract`), whatever the order in which the texts came. A line under an id that
//!   comes first before the text that the id holds takes its place, at its own position. Any other
//!   line under an id that the store holds is kept out: it is no change, and no read gives it
//!   ([`taken`]). So two sources that report one occurrence leave the text of the better source,
//!   where both state one version.
//! - **[`VIEWS`], `views.json`:** [`GoldenViews`], the views of phase 1 that the builder of the
//!   log intends, at named positions of the log. The builder writes them from the facts that it
//!   means the log to hold, never by a projection, so that the projections (B09, B10) are held
//!   against them by replay and the mock server serves them as they are. Of the texts of an id,
//!   they reflect the one that a store holds.
//!
//! The views are written at checkpoints. A checkpoint names how many events of the log it reflects
//! (`after`), the time at which its answers are made (`at`), the day of that time in the zone of
//! the installation (`today`), and every view after those events. The first checkpoint reflects
//! no event (`after` is 0), each one after it reflects more than the one before, and the last
//! reflects the whole log. A server that has released the first `n` events of the log answers
//! from the checkpoint with the greatest `after` at or below `n`. A narrowed read of events takes
//! the project tree and the projects of the runs as they stand at an event from the first
//! checkpoint at or past its position ([`GoldenLog::standing`]).
//!
//! Each view is a list in the order of its route, unnarrowed: the runs and the sessions newest
//! first, the agents by their starts, the placements newest first, and the projects in the order
//! of the tree. [`GoldenLog::read`] holds a log to these rules and names the file, the place and
//! the rule of the first that it breaks.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use hive_api::contract::cost::CostLine;
use hive_api::contract::query::Day;
use hive_api::contract::views::{
    AccountView, AgentView, NodeView, PlacementView, ProjectView, RunView, SessionView, Uses,
};
use hive_core::clock::Draw;
use hive_core::event::Stated;
use hive_core::id::{AgentId, NodeId, PersonId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, MemoryStore, StoreId, Writer};

/// The file of the log in the folder of a golden log.
pub const EVENTS: &str = "events.jsonl";

/// The file of the views in the folder of a golden log.
pub const VIEWS: &str = "views.json";

/// The format of [`VIEWS`] that this build reads. A change of the format raises it.
pub const FORMAT: u32 = 1;

/// The file [`VIEWS`]: the views that the builder of a log intends, at its checkpoints. Strict: it
/// refuses a field that it does not know, since its builder and its readers are of one build.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoldenViews {
    /// The format, [`FORMAT`].
    pub format: u32,
    /// What the installation of the log is.
    pub installation: InstallationFacts,
    /// The checkpoints, by `after`: the first at 0, the last at the length of the log.
    pub checkpoints: Vec<Checkpoint>,
}

/// What a golden log says of its installation, which no event says: its node, its person and the
/// zone of its days. The resources it serves and the version of the API come from the build.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallationFacts {
    /// The node of the home.
    pub node: NodeId,
    /// The person of the installation, the actor of its token.
    pub person: PersonId,
    /// The zone of its days, an IANA name such as `UTC`.
    pub zone: String,
}

/// The views after the first `after` events of the log.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    /// How many events of the log it reflects, from the first.
    pub after: u32,
    /// The time of the answers that are made from it: what the clock of a server says while it
    /// answers from this checkpoint.
    pub at: Timestamp,
    /// The day of `at` in the zone of the installation, which the share of a day is counted in.
    pub today: Day,
    /// The views.
    pub views: Views,
}

/// Every view of phase 1, each a list in the order of its route, unnarrowed.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Views {
    /// The project tree, in its order.
    pub projects: Vec<ProjectView>,
    /// The runs, newest first.
    pub runs: Vec<RunView>,
    /// The agents, by their starts.
    pub agents: Vec<AgentView>,
    /// The sessions, newest first.
    pub sessions: Vec<SessionView>,
    /// The placements, newest first.
    pub placements: Vec<PlacementView>,
    /// The accounts, in the person's order, each with `narrowed_today` left `null`: a server marks
    /// the share of the chosen projects from the cost lines.
    pub accounts: Vec<AccountView>,
    /// The nodes, the home first, each with `narrowed_sessions` left `null`.
    pub nodes: Vec<NodeView>,
    /// The cost lines, the finest grain of cost, which a server sums by
    /// [`hive_api::contract::cost::table`].
    pub cost_lines: Vec<CostLine>,
    /// What each agent used, by agent. An agent that used nothing may be left out.
    pub uses: Vec<AgentUses>,
}

/// What one agent used.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentUses {
    /// The agent.
    pub agent: AgentId,
    /// What it used.
    pub uses: Uses,
}

/// A golden log as it is read: the stored texts of its events, in their order, and its views.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GoldenLog {
    /// The stored text of each event, as the line holds it, without its line feed.
    pub texts: Vec<String>,
    /// The views.
    pub views: GoldenViews,
}

/// Why a golden log does not read: the file, the place in it, and the rule that it breaks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LogError {
    /// The file.
    pub file: PathBuf,
    /// Where in the file: a line, or the path of a value.
    pub place: String,
    /// The rule that it breaks.
    pub what: String,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at {}: {}. The format of a golden log is in mock_api/golden.rs of the test kit",
            self.file.display(),
            self.place,
            self.what
        )
    }
}

impl std::error::Error for LogError {}

impl GoldenLog {
    /// Reads the golden log of a folder, and holds it to the rules of the format.
    pub fn read(folder: &Path) -> Result<Self, LogError> {
        let events = folder.join(EVENTS);
        let views = folder.join(VIEWS);
        let text = |file: &Path| {
            std::fs::read_to_string(file).map_err(|why| LogError {
                file: file.to_owned(),
                place: "the file".to_owned(),
                what: format!("it does not read: {why}"),
            })
        };
        Self::of_texts(&text(&events)?, &text(&views)?).map_err(|error| LogError {
            file: if error.file == Path::new(VIEWS) {
                views
            } else {
                events
            },
            ..error
        })
    }

    /// Reads a golden log from the texts of its two files, and holds it to the rules of the
    /// format. The file of an error is [`EVENTS`] or [`VIEWS`], by its name alone.
    pub fn of_texts(events: &str, views: &str) -> Result<Self, LogError> {
        let texts = read_events(events)?;
        let views = read_views(views, texts.len())?;
        Ok(Self { texts, views })
    }

    /// The checkpoint that a server answers from where it has released the first `released`
    /// events: the one with the greatest `after` at or below it.
    pub fn checkpoint(&self, released: u32) -> &Checkpoint {
        let checkpoints = &self.views.checkpoints;
        checkpoints
            .iter()
            .rev()
            .find(|checkpoint| checkpoint.after <= released)
            .unwrap_or(&checkpoints[0])
    }

    /// The checkpoint that stands for the project tree and the projects of the runs at the event
    /// at `position`: the first with `after` at or past it, the last where none is. A narrowed
    /// read of events admits each event by it ([`Narrowing::admits`]), so that an event is
    /// admitted alike whatever was released when it is read. No projection is built from the log:
    /// the views of the builder stand for the tree.
    ///
    /// [`Narrowing::admits`]: hive_api::contract::live::Narrowing::admits
    pub fn standing(&self, position: u32) -> &Checkpoint {
        let checkpoints = &self.views.checkpoints;
        checkpoints
            .iter()
            .find(|checkpoint| checkpoint.after >= position)
            .unwrap_or(&checkpoints[checkpoints.len() - 1])
    }

    /// The number of events of the log.
    pub fn len(&self) -> u32 {
        u32::try_from(self.texts.len()).unwrap_or(u32::MAX)
    }

    /// Whether the log holds no event.
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty()
    }
}

/// Whether a store takes each line of a log, by its position less one: the lines given in the order
/// of the file to the store in memory of the store's contract, which says of each what became of
/// it ([`Writer::append`]). A line is taken where it is new or comes first before the text that
/// its id holds, and kept out otherwise, the same text again among them. The format reads no rule
/// of its own here: the rule of every store decides it.
pub fn taken(texts: &[String]) -> Vec<bool> {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [0; RANDOM_BYTES])));
    store
        .append(texts.to_vec())
        .expect("the store in memory fails only after a panic in the middle of a change")
        .iter()
        .map(|appended| matches!(appended, Appended::New(_) | Appended::Replaced { .. }))
        .collect()
}

fn events_error(place: String, what: impl Into<String>) -> LogError {
    LogError {
        file: PathBuf::from(EVENTS),
        place,
        what: what.into(),
    }
}

fn views_error(place: impl Into<String>, what: impl Into<String>) -> LogError {
    LogError {
        file: PathBuf::from(VIEWS),
        place: place.into(),
        what: what.into(),
    }
}

/// The lines of the log: each one stored text of an event, which states at least its id, and each
/// ended by one line feed.
fn read_events(text: &str) -> Result<Vec<String>, LogError> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let body = text
        .strip_suffix('\n')
        .ok_or_else(|| events_error("its end".to_owned(), "the last line ends with a line feed"))?;
    let mut texts = Vec::new();
    for (at, line) in body.split('\n').enumerate() {
        let place = format!("line {}", at + 1);
        if line.is_empty() || line.contains('\r') {
            return Err(events_error(
                place,
                "a line holds one event and ends with one line feed, with no carriage return",
            ));
        }
        let raw = RawValue::from_string(line.to_owned())
            .map_err(|why| events_error(place.clone(), format!("it is no JSON: {why}")))?;
        Stated::of(&raw).map_err(|why| events_error(place, format!("{why}")))?;
        texts.push(line.to_owned());
    }
    if texts.len() > u32::MAX as usize {
        return Err(events_error(
            "its end".to_owned(),
            "a log holds at most 2^32 - 1 events",
        ));
    }
    Ok(texts)
}

/// The views of a log of `events` events, held to the rules of the format.
fn read_views(text: &str, events: usize) -> Result<GoldenViews, LogError> {
    let views: GoldenViews = serde_json::from_str(text)
        .map_err(|why| views_error(format!("line {}", why.line()), format!("{why}")))?;
    if views.format != FORMAT {
        return Err(views_error(
            "format",
            format!("this build reads the format {FORMAT}"),
        ));
    }
    let checkpoints = &views.checkpoints;
    let (Some(first), Some(last)) = (checkpoints.first(), checkpoints.last()) else {
        return Err(views_error(
            "checkpoints",
            "a log has at least one checkpoint",
        ));
    };
    if first.after != 0 {
        return Err(views_error(
            "checkpoints/0/after",
            "the first checkpoint reflects no event: its after is 0",
        ));
    }
    if last.after as usize != events {
        return Err(views_error(
            format!("checkpoints/{}/after", checkpoints.len() - 1),
            format!(
                "the last checkpoint reflects the whole log: its after is {events}, the number of lines of {EVENTS}"
            ),
        ));
    }
    for (at, pair) in checkpoints.windows(2).enumerate() {
        if pair[1].after <= pair[0].after || pair[1].at < pair[0].at {
            return Err(views_error(
                format!("checkpoints/{}", at + 1),
                "each checkpoint reflects more events than the one before, at the same time or later",
            ));
        }
    }
    for (at, checkpoint) in checkpoints.iter().enumerate() {
        check_views(&checkpoint.views).map_err(|(place, what)| {
            views_error(format!("checkpoints/{at}/views/{place}"), what)
        })?;
    }
    Ok(views)
}

/// The rules of the views of one checkpoint: each thing once, each named thing known, and each
/// list in the order of its route.
fn check_views(views: &Views) -> Result<(), (String, String)> {
    let fail = |place: String, what: &str| Err((place, what.to_owned()));
    let projects: BTreeSet<_> = views.projects.iter().map(|view| view.project.id).collect();
    if projects.len() != views.projects.len() {
        return fail("projects".to_owned(), "each project is listed once");
    }
    for (at, view) in views.projects.iter().enumerate() {
        let parent_before = view.project.parent.is_none_or(|parent| {
            views.projects[..at]
                .iter()
                .any(|before| before.project.id == parent)
        });
        if !parent_before {
            return fail(
                format!("projects/{at}"),
                "a project comes after its parent, in the order of the tree",
            );
        }
    }
    let runs: BTreeSet<_> = views.runs.iter().map(|view| view.run.id).collect();
    if runs.len() != views.runs.len() {
        return fail("runs".to_owned(), "each run is listed once");
    }
    for (at, view) in views.runs.iter().enumerate() {
        if !projects.contains(&view.run.project) {
            return fail(
                format!("runs/{at}"),
                "the project of a run is in the projects",
            );
        }
    }
    let newest_first = |keys: Vec<(Timestamp, String)>| keys.windows(2).all(|p| p[0] >= p[1]);
    if !newest_first(
        views
            .runs
            .iter()
            .map(|view| (view.run.started_at, view.run.id.to_string()))
            .collect(),
    ) {
        return fail(
            "runs".to_owned(),
            "the runs are newest first: by started_at, then by id, both descending",
        );
    }
    let agents: BTreeSet<_> = views.agents.iter().map(|view| view.agent.id).collect();
    if agents.len() != views.agents.len() {
        return fail("agents".to_owned(), "each agent is listed once");
    }
    for (at, view) in views.agents.iter().enumerate() {
        if !runs.contains(&view.agent.run) {
            return fail(format!("agents/{at}"), "the run of an agent is in the runs");
        }
    }
    let by_start = views
        .agents
        .iter()
        .map(|view| {
            (
                view.started_at.is_none(),
                view.started_at,
                view.agent.id.to_string(),
            )
        })
        .collect::<Vec<_>>();
    if !by_start.windows(2).all(|pair| pair[0] <= pair[1]) {
        return fail(
            "agents".to_owned(),
            "the agents are by started_at, an agent without a start last, then by id",
        );
    }
    let sessions: BTreeSet<_> = views.sessions.iter().map(|view| view.session.id).collect();
    if sessions.len() != views.sessions.len() {
        return fail("sessions".to_owned(), "each session is listed once");
    }
    for (at, view) in views.sessions.iter().enumerate() {
        if !agents.contains(&view.session.agent) || !runs.contains(&view.run) {
            return fail(
                format!("sessions/{at}"),
                "the agent and the run of a session are in the agents and the runs",
            );
        }
    }
    if !newest_first(
        views
            .sessions
            .iter()
            .map(|view| (view.session.started_at, view.session.id.to_string()))
            .collect(),
    ) {
        return fail(
            "sessions".to_owned(),
            "the sessions are newest first: by started_at, then by id, both descending",
        );
    }
    if !newest_first(
        views
            .placements
            .iter()
            .map(|view| (view.at, view.event.to_string()))
            .collect(),
    ) {
        return fail(
            "placements".to_owned(),
            "the placements are newest first: by at, then by event id, both descending",
        );
    }
    for (at, view) in views.placements.iter().enumerate() {
        if !sessions.contains(&view.session) {
            return fail(
                format!("placements/{at}"),
                "the session of a placement is in the sessions",
            );
        }
    }
    for (at, view) in views.accounts.iter().enumerate() {
        if view.narrowed_today.is_some() {
            return fail(
                format!("accounts/{at}"),
                "narrowed_today is null: a server marks the share of the chosen projects",
            );
        }
    }
    for (at, view) in views.nodes.iter().enumerate() {
        if view.narrowed_sessions.is_some() {
            return fail(
                format!("nodes/{at}"),
                "narrowed_sessions is null: a server counts the sessions of the chosen projects",
            );
        }
    }
    for (at, line) in views.cost_lines.iter().enumerate() {
        if !sessions.contains(&line.session) {
            return fail(
                format!("cost_lines/{at}"),
                "the session of a cost line is in the sessions",
            );
        }
    }
    let used: BTreeSet<_> = views.uses.iter().map(|uses| uses.agent).collect();
    if used.len() != views.uses.len() || !used.is_subset(&agents) {
        return fail(
            "uses".to_owned(),
            "each agent of the uses is listed once and is in the agents",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_api::seed;

    /// The error of the seed log with one change to its log or to its views.
    fn changed(events: impl Fn(String) -> String, views: impl Fn(&mut GoldenViews)) -> LogError {
        let mut held = seed::views();
        views(&mut held);
        let text = serde_json::to_string_pretty(&held).expect("the views are written");
        GoldenLog::of_texts(&events(seed::events_text()), &text)
            .expect_err("a log that breaks a rule of the format")
    }

    #[test]
    fn a_log_that_breaks_a_rule_is_named_by_its_file_and_place() {
        let same = |text: String| text;
        let keep = |_: &mut GoldenViews| {};
        let cases: [(LogError, &str, &str); 6] = [
            (
                changed(|text| text.trim_end().to_owned(), keep),
                EVENTS,
                "its end",
            ),
            (
                changed(|text| text.replacen('\n', "\n\n", 1), keep),
                EVENTS,
                "line 2",
            ),
            (
                changed(|text| text.replacen("{\"id\"", "{\"di\"", 1), keep),
                EVENTS,
                "line 1",
            ),
            (
                changed(same, |views| views.checkpoints[0].after = 1),
                VIEWS,
                "checkpoints/0/after",
            ),
            (
                changed(same, |views| {
                    if let Some(last) = views.checkpoints.last_mut() {
                        last.after += 1;
                    }
                }),
                VIEWS,
                "checkpoints/2/after",
            ),
            (
                changed(same, |views| views.checkpoints[2].views.runs.reverse()),
                VIEWS,
                "checkpoints/2/views/runs",
            ),
        ];
        for (error, file, place) in cases {
            assert_eq!(error.file, Path::new(file), "{error}");
            assert_eq!(error.place, place, "{error}");
            assert!(error.to_string().contains("golden.rs"), "{error}");
        }
    }

    #[test]
    fn a_server_answers_from_the_greatest_checkpoint_at_or_below_its_position() {
        let log = GoldenLog::of_texts(&seed::events_text(), &seed::views_text())
            .expect("the seed log reads");
        let afters: Vec<u32> = log
            .views
            .checkpoints
            .iter()
            .map(|checkpoint| checkpoint.after)
            .collect();
        for released in 0..=log.len() {
            let greatest = afters.iter().rev().find(|after| **after <= released);
            assert_eq!(Some(&log.checkpoint(released).after), greatest);
        }
    }

    #[test]
    fn an_event_is_judged_by_the_tree_as_it_stands_at_that_event() {
        let log = GoldenLog::of_texts(&seed::events_text(), &seed::views_text())
            .expect("the seed log reads");
        let afters: Vec<u32> = log
            .views
            .checkpoints
            .iter()
            .map(|checkpoint| checkpoint.after)
            .collect();
        assert_eq!(
            afters,
            [0, 17, 59],
            "the checkpoints of the seed log moved: write the positions of this test anew from views.json"
        );
        let written = [
            (1, 17),
            (2, 17),
            (16, 17),
            (17, 17),
            (18, 59),
            (19, 59),
            (58, 59),
            (59, 59),
        ];
        for (position, after) in written {
            assert_eq!(
                log.standing(position).after,
                after,
                "the event at position {position} of the seed log is judged by the checkpoint after {}, where an event is judged by the tree as it stands at that event, which is the first checkpoint at or after it (GoldenLog::standing in golden.rs)",
                log.standing(position).after
            );
        }
    }
}
