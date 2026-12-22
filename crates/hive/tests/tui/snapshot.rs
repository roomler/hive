//! The first screen of every checkpoint of every golden log, at 80, 120 and 200 columns.
//!
//! For each golden log the mock server of the kit serves the log held, and releases it to each
//! checkpoint in turn. The cockpit loads what the server answers through the client of the command
//! line, as the binary does ([`Asker`]), makes the page at the time of the answers, and draws it on
//! a screen of text of 40 rows with nothing selected. The frames of a log at one width stand in one
//! file, `crates/hive/fixtures/tui/<log>.<width>.txt`, each under a line `== after <n> ==`, held
//! with `hold::snapshot`: a person reads the file to see the page, and writes it anew on purpose
//! with `HIVE_SNAPSHOT=write`. The logs and their checkpoints are those that the folder of the kit
//! holds, however many, and every file of the folder of the snapshots names one of them, or one of
//! the logs that are [`AWAITED`].
//!
//! The mock server runs until block B14 merges; the snapshots stay what the daemon must draw.

use std::path::{Path, PathBuf};
use std::time::Duration as Wait;

use hive::cli::tui::api::Asker;
use hive_api::contract::query::ProjectSet;
use hive_testkit::golden::hold;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::mock_api::{self, MockApi};
use hive_testkit::runner::home::Home;
use hive_tui::draw::{Shown, text};
use hive_tui::load::{self, Api, Asked, Inbox, Loaded, Stale};
use hive_tui::page::Page;
use hive_tui::page::tree::branches;
use hive_tui::page::words;
use hive_tui::page::zone::Zone;
use hive_tui::view::View;

/// The widths of the snapshots.
const WIDTHS: [u16; 3] = [80, 120, 200];

/// The rows of the snapshots.
const HEIGHT: u16 = 40;

/// The logs whose snapshots stand in the folder before the log itself is in the kit: a change of
/// the kit adds the log after its snapshots, so that the change that adds it finds them held.
/// A name leaves the list once its log is in the kit, and the test of the strays fails while a
/// golden log is still named here.
const AWAITED: [&str; 0] = [];

/// The golden logs: the kit's, by name, then the seed log of the mock server.
fn logs() -> Vec<(String, PathBuf)> {
    let kit = hive_testkit::golden::logs();
    let mut logs: Vec<(String, PathBuf)> = std::fs::read_dir(&kit)
        .unwrap_or_else(|why| {
            panic!(
                "the folder {} of the golden logs reads: {why}",
                kit.display()
            )
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    logs.sort();
    logs.push(("seed".to_owned(), mock_api::logs().join("seed")));
    logs
}

/// The folder of the snapshots.
fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("tui")
}

/// The file that holds the snapshots of a log at a width.
fn fixture(log: &str, width: u16) -> PathBuf {
    fixtures().join(format!("{log}.{width}.txt"))
}

/// The mock server on the log in `folder`, in `home`, held where `hold` says.
fn serve(home: &Path, folder: &Path, hold: bool) -> MockApi {
    let mut options =
        mock_api::Options::new(folder.to_path_buf(), home.to_path_buf(), mock_api::draw());
    options.hold = hold;
    options.request = Wait::from_secs(5);
    MockApi::start(options)
        .unwrap_or_else(|why| panic!("the mock server starts on {}: {why:?}", folder.display()))
}

/// What the server of `home` answers now, narrowed so.
fn loaded(home: &Path, narrowing: &ProjectSet) -> Loaded {
    load::load(&mut Asker::new(home), narrowing, &Stale::all(), None)
        .unwrap_or_else(|why| panic!("the server of {} answers: {why:?}", home.display()))
}

/// What the inbox of the server of `home` answers now, narrowed as the load that gave `loaded`.
fn inbox(home: &Path, narrowing: &ProjectSet, loaded: &Loaded) -> Inbox {
    load::inbox(&mut Asker::new(home), narrowing, &Stale::all(), loaded)
        .expect("a load of everything asks the inbox")
}

/// The frame of a cockpit that has just loaded these answers: the page at the time of the answers,
/// with nothing selected.
fn frame(loaded: &Loaded, inbox: &Inbox, width: u16) -> String {
    let zone = Zone::or_utc(&loaded.installation.zone);
    let page = Page::with_inbox(loaded, inbox, loaded.at, &zone);
    let view = View::new();
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: &[],
    };
    text(&shown, width, HEIGHT)
}

#[test]
fn every_checkpoint_of_every_golden_log_at_three_widths() {
    let mut failures = Vec::new();
    for (name, folder) in logs() {
        let log = GoldenLog::read(&folder)
            .unwrap_or_else(|why| panic!("the golden log {name} reads: {why:?}"));
        assert!(
            !log.views.checkpoints.is_empty(),
            "{name}: a golden log has a checkpoint to draw"
        );
        let home = Home::new(&format!("tui-snapshot-{name}")).expect("a home of the test");
        let server = serve(home.folder(), &folder, true);
        let mut texts: Vec<String> = WIDTHS.iter().map(|_| String::new()).collect();
        for checkpoint in &log.views.checkpoints {
            server.release(checkpoint.after);
            let loaded = loaded(home.folder(), &ProjectSet::default());
            let inbox = inbox(home.folder(), &ProjectSet::default(), &loaded);
            assert_eq!(
                loaded.at, checkpoint.at,
                "{name}: the answers after {} stand for the time of the checkpoint",
                checkpoint.after
            );
            for (text, width) in texts.iter_mut().zip(WIDTHS) {
                text.push_str(&format!("== after {} ==\n", checkpoint.after));
                text.push_str(&frame(&loaded, &inbox, width));
            }
        }
        drop(server);
        for (text, width) in texts.iter().zip(WIDTHS) {
            if let Err(why) = hold::snapshot(&fixture(&name, width), text) {
                failures.push(why.to_string());
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} snapshots of the first screen differ from what the cockpit draws:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn every_snapshot_names_a_golden_log_and_a_width() {
    let logs: Vec<String> = logs().into_iter().map(|(name, _)| name).collect();
    for awaited in AWAITED {
        assert!(
            !logs.iter().any(|known| known == awaited),
            "{awaited} is a golden log now, so it leaves AWAITED"
        );
    }
    let folder = fixtures();
    let mut strays = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap_or_else(|why| {
        panic!(
            "the folder {} of the snapshots reads: {why}",
            folder.display()
        )
    }) {
        let name = entry
            .expect("an entry of the folder of the snapshots reads")
            .file_name()
            .to_string_lossy()
            .into_owned();
        let named = name
            .strip_suffix(".txt")
            .and_then(|stem| stem.rsplit_once('.'))
            .is_some_and(|(log, width)| {
                (logs.iter().any(|known| known == log) || AWAITED.contains(&log))
                    && WIDTHS.iter().any(|known| known.to_string() == width)
            });
        if !named {
            strays.push(name);
        }
    }
    assert!(
        strays.is_empty(),
        "every file of {} is <log>.<width>.txt, of a golden log and a width of the snapshots: {strays:?}",
        folder.display()
    );
}

#[test]
fn a_narrowed_cockpit_names_its_projects_in_the_head() {
    let home = Home::new("tui-snapshot-narrowed").expect("a home of the test");
    let folder = hive_testkit::golden::logs().join("project-moved");
    let _server = serve(home.folder(), &folder, false);
    let whole = loaded(home.folder(), &ProjectSet::default());
    let narrowing = hive_tui::narrow::resolve("clients", &whole.projects)
        .expect("clients is a project of the log");
    let narrowed = loaded(home.folder(), &narrowing);
    for width in WIDTHS {
        let drawn = frame(&narrowed, &Inbox::NotServed, width);
        let head = drawn.lines().next().unwrap_or_default();
        assert!(
            head.contains("projects: clients"),
            "{width} columns: the head names the choice as chosen: {head:?}"
        );
        assert!(
            frame(&whole, &Inbox::NotServed, width)
                .lines()
                .next()
                .is_some_and(|head| head.contains("projects: all")),
            "{width} columns: the whole is named so"
        );
    }
    let paths = |loaded: &Loaded| -> Vec<String> {
        loaded
            .live
            .iter()
            .chain(&loaded.ended_today)
            .map(|view| view.project_path.clone())
            .collect()
    };
    assert!(
        paths(&narrowed)
            .iter()
            .all(|path| path == "clients" || path.starts_with("clients/")),
        "only the runs of clients and its subtree: {:?}",
        paths(&narrowed)
    );
    assert_eq!(
        narrowed.accounts.len(),
        whole.accounts.len(),
        "the limits stay whole"
    );
}

/// The client of the command line, that reads the installation in another zone, and keeps the
/// targets that it was asked.
struct InZone {
    /// The client.
    asker: Asker,
    /// The zone that the installation reads.
    zone: &'static str,
    /// What was asked.
    asked: Vec<String>,
}

impl Api for InZone {
    fn get(&mut self, target: &str) -> Result<Vec<u8>, Asked> {
        self.asked.push(target.to_owned());
        let body = self.asker.get(target)?;
        if target != "/v1/installation" {
            return Ok(body);
        }
        let mut installation: serde_json::Value =
            serde_json::from_slice(&body).expect("the installation reads");
        installation["zone"] = serde_json::json!(self.zone);
        Ok(installation.to_string().into_bytes())
    }
}

#[test]
fn a_run_that_started_before_the_day_of_the_zone_and_ended_in_it_is_shown() {
    // In the zone of the Marquesas, nine and a half hours behind UTC, the 6th of December starts
    // at 09:30 UTC: teaser-1 of the seed started at 09:26, on the day before, and ended at 09:44.
    let home = Home::new("tui-snapshot-ended-since").expect("a home of the test");
    let folder = mock_api::logs().join("seed");
    let _server = serve(home.folder(), &folder, false);
    let mut api = InZone {
        asker: Asker::new(home.folder()),
        zone: "Pacific/Marquesas",
        asked: Vec::new(),
    };
    let loaded = load::load(&mut api, &ProjectSet::default(), &Stale::all(), None)
        .unwrap_or_else(|why| panic!("the seed answers: {why:?}"));
    assert!(
        api.asked
            .iter()
            .any(|target| target
                == "/v1/runs?ended=true&ended_since=2026-12-06T09:30:00.000Z&limit=50"),
        "the runs that ended since the start of the day in the zone: {:?}",
        api.asked
    );
    let ended: Vec<&str> = loaded
        .ended_today
        .iter()
        .map(|view| view.run.name.as_str())
        .collect();
    assert_eq!(ended, ["promo-3", "trailer-2", "teaser-1"]);
    assert!(!loaded.more.ended, "the list of today was read whole");
    for width in WIDTHS {
        let drawn = frame(&loaded, &Inbox::NotServed, width);
        assert!(
            drawn.contains("teaser-1") && !drawn.contains(words::MORE_ENDED),
            "{width} columns: teaser-1 is shown, and nothing is said of more:\n{drawn}"
        );
    }
}

#[test]
fn the_branches_of_the_cockpit_are_those_of_hive_tree() {
    let mut trees = 0;
    for (name, folder) in logs() {
        let home = Home::new(&format!("tui-snapshot-tree-{name}")).expect("a home of the test");
        let _server = serve(home.folder(), &folder, false);
        let first = loaded(home.folder(), &ProjectSet::default());
        // The trees of the runs that ended today too, as where the person opened them.
        let ended = Stale {
            runs: first.ended_today.iter().map(|view| view.run.id).collect(),
            ..Stale::default()
        };
        let all = load::load(
            &mut Asker::new(home.folder()),
            &ProjectSet::default(),
            &ended,
            Some(&first),
        )
        .unwrap_or_else(|why| panic!("{name}: the trees load: {why:?}"));
        let page = Page::of(&all, all.at, &Zone::utc());
        for tree in all.trees.values().map(|tree| &tree.item) {
            let rendered = hive::cli::tree::render(tree);
            let rows: Vec<&str> = rendered.lines().skip(1).collect();
            let cards = &page
                .runs
                .iter()
                .find(|block| block.run == tree.run.run.id)
                .expect("a tree of the page is of a run of the page")
                .cards;
            assert_eq!(rows.len(), tree.agents.len(), "{name}: {rendered}");
            for ((branch, row), card) in branches(&tree.agents).iter().zip(&rows).zip(cards) {
                let label = format!("{}{}", branch.prefix, card.name);
                let drawn = row.get(2..).unwrap_or_default();
                assert!(
                    drawn == label || drawn.starts_with(&format!("{label} ")),
                    "{name}: hive tree draws {row:?}, and the cockpit {label:?}"
                );
                assert_eq!(
                    &card.branch, branch,
                    "{name}: the card stands on its branch"
                );
            }
            trees += 1;
        }
    }
    assert!(
        trees >= 8,
        "every golden log has a tree to compare: {trees}"
    );
}
