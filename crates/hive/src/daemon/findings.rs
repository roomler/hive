//! The list of the findings, `findings.list`, as the daemon makes it: the findings that the
//! detectors of the analyser (block B20) recorded follow the log ([`Recorded`], a projection), and
//! each item is a row of [`view::rows`] over them, with the project of its run as the tree gives
//! it and the ratings of the home, newest first ([`view::newest_first`]). The daemon runs no pass
//! of the analyser: the list shows what the log holds.
//!
//! - **A finding** is an event `analysis.finding_recorded` whose actor is a rule, its detector, in
//!   a run whose project the tree knows, or, where the run folded and the tree forgot it, whose
//!   row of the answer rows names it (`hub/fold.rs`), as [`view::rows`] says. A finding of the
//!   diagnosis, the marker of the analyser and an event that this build does not read give no
//!   item.
//! - **The ratings** are read from their file in the home
//!   ([`FILE`](hive_analyse::findings::rated::FILE)) at each answer, so that a rating that
//!   `hive detect rate` adds shows at the next answer. A file that does not
//!   read reads as no rating, and each detector is then shown as the build puts it by default:
//!   `hive detect ratings` says why the file does not read.
//! - **An event that comes again** in place of the earlier event of its id takes its place, and
//!   one of another kind takes the finding out.

use core::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;

use hive_analyse::findings::rated::Rating;
use hive_analyse::findings::view::{self, Row};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::findings::FindingView;
use hive_api::server::rows::{EMPTY_RUNS, RUNS};
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{ProjectId, RunId};
use hive_store::contract::{Projection, Reads, StoreError, Stored};
use hive_store::log::fold::{FoldedRead, Key, Mark};
use hive_store::projections::tree::Tree;

use crate::cli::detect;

/// The kinds that [`Recorded`] reads.
pub const KINDS: &[&str] = &["analysis.finding_recorded"];

/// The findings that the log holds: every event `analysis.finding_recorded` that this build reads,
/// by the bytes of its id.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Recorded {
    events: BTreeMap<[u8; 16], Event>,
}

impl Recorded {
    /// The events held, in the order of their ids.
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.values()
    }

    fn take(&mut self, stored: &Stored) {
        if let ReadEvent::Read(event) = &stored.event
            && matches!(event.data, Data::AnalysisFindingRecorded(_))
        {
            self.events.insert(*event.id.as_bytes(), (**event).clone());
        }
    }
}

impl Projection for Recorded {
    fn name(&self) -> &'static str {
        "findings"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        self.take(event);
    }

    /// The text that comes again stands for its id, whatever its kind.
    fn replace(&mut self, event: &Stored) -> bool {
        self.events.remove(event.event.id().as_bytes());
        self.take(event);
        true
    }

    fn reset(&mut self) {
        self.events.clear();
    }
}

/// The list of the findings over the findings that the log holds and the tree, as of one cursor.
#[derive(Clone, Copy)]
pub struct Found<'a> {
    /// The findings that the log holds.
    pub recorded: &'a Recorded,
    /// The tree, which gives the project of each run that stands.
    pub tree: &'a Tree,
    /// The answer rows that the hub reads and their mark, where it reads any: the row of a run
    /// that folded gives its project, which the tree no longer holds.
    pub rows: Option<(&'a dyn FoldedRead, Mark)>,
    /// The home whose file of ratings is read, or `None` to read none.
    pub home: Option<&'a Path>,
}

impl core::fmt::Debug for Found<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Found")
            .field("recorded", &self.recorded)
            .field("rows", &self.rows.map(|(_, mark)| mark))
            .field("home", &self.home)
            .finish_non_exhaustive()
    }
}

impl Found<'_> {
    /// The items of the list, newest first: by their time and then by the id of their event, both
    /// descending. The project of a run is that of the tree, and of its row where it folded, each
    /// row read once; a row that does not read is an error of the answer.
    ///
    /// # Errors
    ///
    /// Where the row of a run that folded does not read.
    pub fn items(&self) -> Result<Vec<FindingView>, Problem> {
        let ratings: Vec<Rating> = self
            .home
            .and_then(|home| detect::ratings(home).ok())
            .map(|(ratings, _)| ratings)
            .unwrap_or_default();
        let read: RefCell<BTreeMap<RunId, Option<ProjectId>>> = RefCell::default();
        let failed: RefCell<Option<StoreError>> = RefCell::default();
        let project = |run: RunId| {
            if let Some(record) = self.tree.run(run) {
                return Some(record.project);
            }
            let (rows, mark) = self.rows?;
            if let Some(project) = read.borrow().get(&run) {
                return *project;
            }
            let project = match folded_project(rows, mark, run) {
                Ok(project) => project,
                Err(error) => {
                    failed.borrow_mut().get_or_insert(error);
                    None
                }
            };
            read.borrow_mut().insert(run, project);
            project
        };
        let items = list(self.recorded, &project, &ratings);
        match failed.into_inner() {
            None => Ok(items),
            Some(error) => Err(Problem::new(
                ErrorCode::Internal,
                format!("The rows of the folded runs were not read: {error}"),
            )),
        }
    }
}

/// The project of a run that folded, as its row names it: under the mark that the answers read,
/// or under a mark that holds its group, where that mark holds no row of it.
fn folded_project(
    rows: &dyn FoldedRead,
    mark: Mark,
    run: RunId,
) -> Result<Option<ProjectId>, StoreError> {
    let text = run.to_string();
    let found = rows.found(&Key::Run(run))?;
    for mark in core::iter::once(mark).chain(found.into_iter().map(|at| at.mark)) {
        for family in [RUNS, EMPTY_RUNS] {
            if let Some(row) = rows.row(&mark, family, &text)? {
                return Ok(row.project);
            }
        }
    }
    Ok(None)
}

/// The items over the findings held, the project of each run as `project` names it and the
/// ratings given, newest first.
fn list(
    recorded: &Recorded,
    project: &dyn Fn(RunId) -> Option<ProjectId>,
    ratings: &[Rating],
) -> Vec<FindingView> {
    let events: Vec<Event> = recorded.events().cloned().collect();
    let mut rows = view::rows(&events, project, ratings);
    view::newest_first(&mut rows);
    rows.into_iter().map(item).collect()
}

/// The item of a row, field for field.
fn item(row: Row) -> FindingView {
    let Row {
        event,
        at,
        run,
        project,
        detector,
        about,
        agent,
        session,
        subject,
        numbers,
        rests_on,
        statement,
        shown,
    } = row;
    FindingView {
        event,
        at,
        run,
        project,
        detector,
        about,
        agent,
        session,
        subject,
        numbers,
        rests_on,
        statement,
        shown,
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU64;

    use hive_analyse::findings::rated::{LEAST_RATED, Verdict};
    use hive_core::event::EventId;
    use hive_store::contract::position::Position;
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer, catch_up, rebuild};
    use hive_store::log::fold::{
        Folded, FoldedWrite as _, Group, MemoryFolds, Place, Row as FoldedRow,
    };

    use super::*;

    /// Where the rules of the list are stated.
    const LIST: &str = "the module doc of crates/hive/src/daemon/findings.rs";

    /// An id of the kind `T` from the number `n`.
    fn id<T: core::str::FromStr>(n: u32) -> T {
        format!(
            "019af463-8f9b-7{:03x}-8203-0405060708{:02x}",
            n >> 8,
            n & 0xff
        )
        .parse()
        .unwrap_or_else(|_| panic!("the id {n} of a test reads"))
    }

    /// The text of a finding of the first version of its kind, of the event of number `n`, in the
    /// run of number `run`, at the minute `minute` of an hour, of a detector by the name of its
    /// rule, or of the diagnosis where there is none.
    fn finding(n: u32, run: u32, minute: u32, rule: Option<&str>) -> String {
        let actor = rule.map_or_else(
            || "null".to_owned(),
            |rule| format!(r#"{{"kind":"rule","rule":"{rule}","project":null}}"#),
        );
        let body = |digit: char| format!("sha256:{}", digit.to_string().repeat(64));
        format!(
            r#"{{"id":"{}","at":"2030-01-01T08:{minute:02}:00.000Z","node":"{}","source":"hive","run":"{}","agent":null,"session":null,"turn":null,"actor":{actor},"kind":"analysis.finding_recorded","version":1,"data":{{"id":"{}","about":"time","class":null,"step":null,"role":null,"agent":"{}","runs":[],"statement":"{}","evidence":"{}"}}}}"#,
            id::<EventId>(0x100 + n),
            id::<uuid::Uuid>(0x500),
            id::<RunId>(0x200 + run),
            id::<uuid::Uuid>(0x300 + n),
            id::<uuid::Uuid>(0x400 + n),
            body('a'),
            body('b'),
        )
    }

    /// The findings of a store that holds `texts`, each appended alone.
    fn recorded(texts: &[String]) -> Recorded {
        let mut store = MemoryStore::new(StoreId::from_uuid(id(0x600)));
        for text in texts {
            store
                .append(vec![text.clone()])
                .expect("the store of a test takes a text");
        }
        let mut recorded = Recorded::default();
        rebuild(&mut recorded, &store.reader()).expect("the store in memory reads");
        recorded
    }

    /// The project of the runs 1 and 2, and of no other run.
    fn project(run: RunId) -> Option<ProjectId> {
        [id(0x201), id(0x202)].contains(&run).then(|| id(0x700))
    }

    fn listed(recorded: &Recorded, ratings: &[Rating]) -> Vec<(EventId, String, bool)> {
        list(recorded, &project, ratings)
            .into_iter()
            .map(|item| (item.event, item.detector.as_str().to_owned(), item.shown))
            .collect()
    }

    /// The project of a run that folded is that of its row, which an empty run has in a family of
    /// its own.
    #[test]
    fn the_project_of_a_folded_run_is_read_from_the_row_of_an_empty_run_too() {
        let mark = Mark::of("build", "prices", "UTC", &[("tree", 1)], &[0; 32]);
        let at = Position::new(StoreId::from_uuid(id(0x600)), NonZeroU64::MIN, 0);
        let mut folds = MemoryFolds::default();
        for (n, family) in [(1, RUNS), (2, EMPTY_RUNS)] {
            let run: RunId = id(0x200 + n);
            let place = Place {
                at: None,
                id: id(0x200 + n),
            };
            let mut row = FoldedRow::new(family, run.to_string(), place);
            row.project = Some(id(0x700 + n));
            let folded = Folded {
                group: Group::of(run),
                mark,
                at,
                rows: vec![row],
            };
            folds.fold(&[folded]).expect("the rows are written");
        }
        for (n, project) in [(1, Some(id(0x701))), (2, Some(id(0x702))), (3, None)] {
            let read = folded_project(&folds, mark, id(0x200 + n)).expect("the rows read");
            assert_eq!(read, project, "the run {n}");
        }
    }

    /// The list holds the findings of detectors in the runs whose project is known, newest first
    /// by their time and then by the id of their event: no finding of the diagnosis, and none of a
    /// run that the tree does not know.
    #[test]
    fn the_list_is_the_findings_of_detectors_newest_first() {
        let held = recorded(&[
            finding(1, 1, 10, Some("made-up-detector")),
            finding(2, 2, 30, Some("another-made-up")),
            finding(3, 1, 30, Some("made-up-detector")),
            finding(4, 1, 50, None),
            finding(5, 3, 55, Some("made-up-detector")),
            finding(6, 2, 20, Some("made-up-detector")),
        ]);
        let events: Vec<EventId> = listed(&held, &[])
            .into_iter()
            .map(|(event, _, _)| event)
            .collect();
        assert_eq!(
            events,
            [id(0x103), id(0x102), id(0x106), id(0x101)],
            "{LIST}"
        );
    }

    /// A finding whose id comes again as an event of another kind is taken out of the list, and
    /// the other findings stay.
    #[test]
    fn a_finding_whose_id_comes_again_as_another_kind_is_taken_out() {
        let mut store = MemoryStore::new(StoreId::from_uuid(id(0x600)));
        for text in [
            finding(1, 1, 30, Some("made-up-detector")),
            finding(2, 1, 40, Some("made-up-detector")),
        ] {
            store
                .append(vec![text])
                .expect("the store of a test takes a text");
        }
        let mut held = Recorded::default();
        let at = rebuild(&mut held, &store.reader()).expect("the store in memory reads");
        assert_eq!(held.events().count(), 2, "both findings are held: {LIST}");
        // The same id, an earlier time, so that the store holds this text in place of the
        // finding, and a kind that this build does not read.
        let other = format!(
            r#"{{"id":"{}","at":"2030-01-01T08:10:00.000Z","node":"{}","source":"hive","run":"{}","agent":null,"session":null,"turn":null,"actor":null,"kind":"analysis.made_up_kind","version":1,"data":{{}}}}"#,
            id::<EventId>(0x101),
            id::<uuid::Uuid>(0x500),
            id::<RunId>(0x201),
        );
        store
            .append(vec![other])
            .expect("the store of a test takes a text");
        catch_up(&mut held, &store.reader(), at.as_ref()).expect("the store in memory reads");
        let events: Vec<EventId> = listed(&held, &[])
            .into_iter()
            .map(|(event, _, _)| event)
            .collect();
        assert_eq!(events, [id(0x102)], "{LIST}");
    }

    /// A detector that the ratings of the home put on is shown, and the others are not.
    #[test]
    fn the_ratings_decide_which_detectors_are_shown() {
        let held = recorded(&[
            finding(1, 1, 10, Some("made-up-detector")),
            finding(2, 1, 20, Some("another-made-up")),
        ]);
        let ratings: Vec<Rating> = (1..=LEAST_RATED)
            .map(|n| Rating {
                finding: format!("finding-{n}"),
                detector: "made-up-detector".parse().expect("a name of a rule"),
                run: String::new(),
                verdict: Verdict::Right,
            })
            .collect();
        assert_eq!(
            listed(&held, &ratings)
                .into_iter()
                .map(|(_, detector, shown)| (detector, shown))
                .collect::<Vec<_>>(),
            [
                ("another-made-up".to_owned(), false),
                ("made-up-detector".to_owned(), true)
            ],
            "{LIST}"
        );
        assert!(
            listed(&held, &[]).iter().all(|(_, _, shown)| !shown),
            "no rating shows no detector that the build does not put on: {LIST}"
        );
    }
}
