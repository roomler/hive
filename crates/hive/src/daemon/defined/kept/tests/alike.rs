//! A launch and a worker of one session, asked of one daemon in each state of the files that its work can meet
//! (docs/concepts/router.md, Rules across the tree). Both wait, or both go by the same ways, each with the routes of a
//! project above, which are the pin. Where they do not, the row names why ([`Given`]).
//!
//! A launch is asked in two ways, since they differ. One is the decision that shadow mode makes of a session that runs,
//! by the policies of the checkouts. The other is the launch that Hive makes itself, by the files of its folder
//! (`crate::daemon::placing::launch`). Hive launches only in a folder that the files declare for the project, so the
//! second one is asked in these states alone.

use std::sync::atomic::AtomicBool;

use hive_core::placement::DialSetting;
use hive_registry::kinds::prices;
use hive_router::rules::files::ways_from;
use hive_router::tiers::{UNPRICED, cost_of};
use hive_store::ingest::attribute::{Declarations, project_of as filed_under};

use super::*;
use crate::daemon::defined::Declared;

const OFFICE: u8 = 3;
const ANOTHER: u8 = 4;
const DESK: u8 = 5;

/// What the project file of a checkout says, or what else is written there.
#[derive(Clone, Copy)]
enum File {
    /// The shop, below the clients, whose routes are the pin.
    Shop,
    /// The shop, below nothing.
    Top,
    /// The office, below the clients.
    Office,
    /// The shop, below the office.
    Till,
    /// Another project, below nothing.
    Another,
    /// Nothing that reads.
    Broken,
    /// There is none.
    Gone,
    /// Routes of the checkout beside its project file, which are not those of the clients.
    Routes,
}
use File::{Another, Broken, Gone, Office, Routes, Shop, Till, Top};

/// What one side is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Is {
    /// It waits.
    Waits,
    /// It goes by the routes of the clients.
    Pinned,
    /// It goes by the rules of the installation alone.
    Unpinned,
}
use Is::{Pinned, Unpinned, Waits};

/// What the sides are given: a launch as shadow mode decides it, and a worker. A launch that Hive makes is given what
/// the worker is, but where the row says otherwise.
#[derive(Clone, Copy)]
enum Given {
    /// Both the same.
    Both(Is),
    /// The home lists the folder for the project. The checkout there lost its own project file, or one above it did. A
    /// launch that Hive makes sees no checkout without its file, so it goes on by the home and is pinned. Shadow mode and
    /// a worker wait for the file. Where a checkout above lost its own, this row is to be `Both(Pinned)` once the list of
    /// the home goes before what stands above the folder, and each is to be `Both` once all are asked by one door to the
    /// files.
    ByHome,
    /// What the home keeps of the checkouts is not asked for each worker, and not for each launch. This row is to be
    /// `Both(Waits)` once it is asked for all work.
    Kept(Is, Is),
    /// The only project file of the project says another place for it, or is gone and the work is elsewhere. Shadow mode
    /// asks by the place that the home keeps, and waits for the person. A worker and a launch that Hive makes are not
    /// asked by it yet, and go past the pin. This row is to be `Both(Waits)` once they are.
    PastThePin,
    /// The home lists the repository for the project, and the folder above it lost its own project file. A worker is
    /// asked by the list, and shadow mode waits for the project that is gone from the folder above. This row is to be
    /// `Both(Pinned)` once shadow mode is asked by the list as well.
    Listed,
}
use Given::{Both, ByHome, Kept, Listed, PastThePin};

impl Given {
    /// What a launch is given by shadow mode, a worker then, and a launch by shadow mode after it.
    fn each(self) -> [Is; 3] {
        match self {
            Both(both) => [both, both, both],
            Kept(launch, worker) => [launch, worker, launch],
            ByHome => [Waits; 3],
            PastThePin => [Waits, Unpinned, Waits],
            Listed => [Waits, Pinned, Waits],
        }
    }

    /// Whether `launch` is what a launch that Hive makes is given, or `None` where Hive launches nothing.
    fn is_by_hive(self, launch: Option<Is>) -> bool {
        match self {
            ByHome => launch == Some(Pinned),
            _ => launch.is_none_or(|launch| launch == self.each()[1]),
        }
    }
}

/// What happens between two daemons.
#[derive(Clone, Copy)]
enum Between {
    Nothing,
    /// This folder goes. A checkout in it is away with it, and one that it is itself is gone.
    Goes(&'static str),
    /// The file that keeps the checkouts cannot be read.
    Unread,
    /// The person takes the entry of this checkout out of that file.
    TakenOut(&'static str),
}

struct Row {
    state: &'static str,
    /// The folder that the sessions start in, and the one that they ask from.
    at: (&'static str, &'static str),
    /// The checkouts that another session was in before.
    met: &'static [&'static str],
    /// The files as the first session starts, and what is written then.
    files: [&'static [(&'static str, File)]; 2],
    between: Between,
    /// What a session that started before the change is given, and one that started after it.
    given: [Given; 2],
    /// What the two are given after a restart, where that is another thing.
    again: Option<[Given; 2]>,
}

const ROW: Row = Row {
    state: "",
    at: ("main", "main"),
    met: &[],
    files: [&[], &[]],
    between: Between::Nothing,
    given: [Both(Pinned), Both(Pinned)],
    again: None,
};

const ROWS: &[Row] = &[
    Row {
        state: "whole",
        files: [&[("main", Shop)], &[]],
        ..ROW
    },
    Row {
        // It counts as it loaded last, and a daemon that starts then has nothing of it.
        state: "broken later",
        files: [&[("main", Shop)], &[("main", Broken)]],
        again: Some([Both(Waits); 2]),
        ..ROW
    },
    Row {
        state: "broken as the session began",
        files: [&[("main", Broken)], &[]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "broken as the session began, and mended",
        files: [&[("main", Broken)], &[("main", Shop)]],
        given: [Both(Waits), Both(Pinned)],
        ..ROW
    },
    Row {
        state: "broken as the session began, and another project then",
        files: [&[("main", Broken)], &[("main", Another)]],
        given: [Both(Waits), Both(Unpinned)],
        ..ROW
    },
    Row {
        state: "whole, and the parent taken out of the only file",
        files: [&[("main", Shop)], &[("main", Top)]],
        given: [PastThePin, PastThePin],
        ..ROW
    },
    Row {
        state: "deleted",
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "deleted, and another checkout has it",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Gone)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        // Each new session in either clone waits, until the person has the two files agree.
        state: "disagreeing later",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Top)]],
        given: [Both(Pinned), Both(Waits)],
        ..ROW
    },
    Row {
        state: "disagreeing as the session began",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Top)], &[]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "disagreeing as the session began, and agreeing then",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Top)], &[("main", Shop)]],
        given: [Both(Waits), Both(Pinned)],
        ..ROW
    },
    Row {
        state: "written later",
        files: [&[], &[("main", Shop)]],
        given: [Both(Unpinned), Both(Pinned)],
        ..ROW
    },
    Row {
        state: "written later and broken",
        files: [&[], &[("main", Broken)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        // The tree has no place for its project as the file comes, so the checkout is one since ever.
        state: "written later and disagreeing",
        met: &["clone"],
        files: [&[("clone", Shop)], &[("main", Top)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "below another, whole",
        at: ("main/till", "main/till"),
        files: [&[("main", Office), ("main/till", Till)], &[]],
        ..ROW
    },
    Row {
        state: "below another, deleted",
        at: ("main/till", "main/till"),
        files: [
            &[("main", Office), ("main/till", Till)],
            &[("main/till", Gone)],
        ],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        // The person took it away for good. What was filed under the project before is of none that a file declares.
        state: "below another, deleted, and its entry taken out",
        at: ("main/till", "main/till"),
        files: [
            &[("main", Office), ("main/till", Till)],
            &[("main/till", Gone)],
        ],
        given: [Both(Waits), Both(Waits)],
        between: Between::TakenOut("main/till"),
        again: Some([Both(Waits), Both(Pinned)]),
        ..ROW
    },
    Row {
        state: "below another, written later",
        at: ("main/till", "main/till"),
        files: [&[("main", Office)], &[("main/till", Till)]],
        ..ROW
    },
    Row {
        // The run is of the office as this checkout has it, and no other checkout's routes are its own.
        state: "below another, written later, and another checkout has routes",
        at: ("main/till", "main/till"),
        met: &["clone"],
        files: [
            &[("clone", Office), ("clone", Routes), ("main", Office)],
            &[("main/till", Shop)],
        ],
        ..ROW
    },
    Row {
        state: "below another, deleted, and another checkout has it",
        at: ("main/till", "main/till"),
        met: &["clone/till"],
        files: [
            &[
                ("main", Office),
                ("main/till", Till),
                ("clone", Office),
                ("clone/till", Till),
            ],
            &[("main/till", Gone)],
        ],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "below another, broken as the session began",
        at: ("main/till", "main/till"),
        files: [&[("main", Office), ("main/till", Broken)], &[]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "below one that is broken",
        at: ("main/till", "main/till"),
        files: [&[("main", Broken), ("main/till", Shop)], &[]],
        given: [Both(Pinned), Both(Pinned)],
        ..ROW
    },
    Row {
        state: "below one that is deleted",
        at: ("main/till", "main/till"),
        files: [&[("main", Office), ("main/till", Shop)], &[("main", Gone)]],
        given: [Both(Pinned), Both(Pinned)],
        ..ROW
    },
    Row {
        state: "a worktree, whole",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[]],
        ..ROW
    },
    Row {
        state: "a worktree that never had one",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop)], &[]],
        given: [Both(Unpinned), Both(Unpinned)],
        ..ROW
    },
    Row {
        state: "a worktree that lost it",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[("tree", Gone)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "a worktree, broken as the session began, and another project then",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Broken)], &[("tree", Another)]],
        given: [Both(Waits), Both(Unpinned)],
        ..ROW
    },
    Row {
        // The session can write the file of the main checkout as well.
        state: "a worktree, broken as the session began, and another project then there and in the main checkout",
        at: ("tree", "tree"),
        met: &["main"],
        files: [
            &[("main", Shop), ("tree", Broken)],
            &[("tree", Another), ("main", Another)],
        ],
        given: [Both(Waits), PastThePin],
        ..ROW
    },
    Row {
        // The run is filed under the project above it.
        state: "a project of a worktree alone, broken as the session began, and another project then",
        at: ("tree/till", "tree/till"),
        met: &["main"],
        files: [
            &[("main", Office), ("tree", Office), ("tree/till", Broken)],
            &[("tree/till", Another)],
        ],
        given: [Both(Pinned), Both(Unpinned)],
        ..ROW
    },
    Row {
        // The run is filed nowhere. The main checkout has no project file at that folder, and the one above it says
        // nothing of the work.
        state: "a project of a worktree alone with none above it, broken as the session began, and another project then",
        at: ("tree/till", "tree/till"),
        met: &["main"],
        files: [
            &[("main", Office), ("tree/till", Broken)],
            &[("tree/till", Another)],
        ],
        given: [Both(Waits), Both(Unpinned)],
        ..ROW
    },
    Row {
        // The branch brings it, and its first session is filed under it.
        state: "a project of a worktree alone, whole",
        at: ("tree/till", "tree/till"),
        met: &["main"],
        files: [
            &[("main", Office), ("tree", Office), ("tree/till", Till)],
            &[],
        ],
        ..ROW
    },
    Row {
        state: "a project of a worktree alone, and nobody met the main checkout",
        at: ("tree/till", "tree/till"),
        files: [
            &[("main", Office), ("tree", Office), ("tree/till", Till)],
            &[],
        ],
        ..ROW
    },
    Row {
        // Its project has a place by the main checkout, so the worktree is a checkout since its file came.
        state: "a worktree, written later and disagreeing",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop)], &[("tree", Top)]],
        given: [Both(Unpinned), Both(Pinned)],
        ..ROW
    },
    Row {
        // The main checkout still gives the shop its place, and a new session is one of the other project.
        state: "a worktree that says another project later",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[("tree", Another)]],
        given: [Both(Pinned), PastThePin],
        ..ROW
    },
    Row {
        state: "a worktree that disagrees with a main checkout which nobody met",
        at: ("tree", "tree"),
        files: [&[("main", Shop), ("tree", Top)], &[]],
        ..ROW
    },
    Row {
        state: "a worktree inside the main checkout, whole",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [&[("main", Shop), ("main/nested", Shop)], &[]],
        ..ROW
    },
    Row {
        state: "a worktree inside the main checkout that never had one",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [&[("main", Shop)], &[]],
        ..ROW
    },
    Row {
        state: "a worktree inside the main checkout that lost it",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [
            &[("main", Shop), ("main/nested", Shop)],
            &[("main/nested", Gone)],
        ],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "a worktree inside the main checkout that says another project later",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [
            &[("main", Shop), ("main/nested", Shop)],
            &[("main/nested", Another)],
        ],
        given: [Both(Pinned), PastThePin],
        ..ROW
    },
    Row {
        state: "a main checkout that says another project later, beside a worktree",
        met: &["tree"],
        files: [&[("main", Shop), ("tree", Shop)], &[("main", Another)]],
        given: [Both(Pinned), PastThePin],
        ..ROW
    },
    Row {
        state: "a clone that says another project later",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Another)]],
        given: [Both(Pinned), PastThePin],
        ..ROW
    },
    Row {
        state: "a folder of no repository, broken as the session began",
        at: ("plain", "plain"),
        files: [&[("plain", Broken)], &[]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        state: "a folder of no repository, whole",
        at: ("plain", "plain"),
        files: [&[("plain", Shop)], &[]],
        ..ROW
    },
    Row {
        state: "a folder of no repository, deleted",
        at: ("plain", "plain"),
        files: [&[("plain", Shop)], &[("plain", Gone)]],
        given: [Both(Waits), Both(Waits)],
        ..ROW
    },
    Row {
        // The home lists it for a project below the clients, and it has no project file of its own.
        state: "a repository that the home lists, below a folder that lost its file",
        at: ("plain/desk", "plain/desk"),
        met: &["plain"],
        files: [&[("plain", Another)], &[("plain", Gone)]],
        given: [Listed, Listed],
        ..ROW
    },
    Row {
        state: "a repository that the home lists, and that lost its own file",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Another)], &[("plain/desk", Gone)]],
        given: [ByHome, ByHome],
        ..ROW
    },
    Row {
        // The person moved it into the home for good.
        state: "a repository that the home lists, and that lost its own file, and its entry taken out",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Another)], &[("plain/desk", Gone)]],
        given: [ByHome, ByHome],
        between: Between::TakenOut("plain/desk"),
        again: Some([Both(Pinned); 2]),
        ..ROW
    },
    Row {
        state: "a repository that the home lists and whose own file names another project, below a folder that lost its file",
        at: ("plain/desk", "plain/desk"),
        met: &["plain"],
        files: [
            &[("plain", Another), ("plain/desk", Shop)],
            &[("plain", Gone)],
        ],
        given: [ByHome, ByHome],
        ..ROW
    },
    Row {
        state: "a folder of no repository that the home lists, below a folder that lost its file",
        at: ("plain/garden", "plain/garden"),
        met: &["plain"],
        files: [&[("plain", Another)], &[("plain", Gone)]],
        given: [ByHome, ByHome],
        ..ROW
    },
    Row {
        state: "gone with its folder",
        files: [&[("main", Shop)], &[]],
        between: Between::Goes("main"),
        again: Some([Both(Waits); 2]),
        ..ROW
    },
    Row {
        state: "work elsewhere of one whose only file is deleted",
        at: ("main", "plain"),
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [PastThePin, Both(Unpinned)],
        ..ROW
    },
    Row {
        state: "away with its drive",
        at: ("drive/far", "drive/far"),
        files: [&[("drive/far", Shop)], &[]],
        between: Between::Goes("drive"),
        again: Some([Both(Waits); 2]),
        ..ROW
    },
    Row {
        state: "work elsewhere of one that is away with its drive",
        at: ("drive/far", "plain"),
        files: [&[("drive/far", Shop)], &[]],
        between: Between::Goes("drive"),
        again: Some([Kept(Waits, Unpinned); 2]),
        ..ROW
    },
    Row {
        state: "deleted, and the kept checkouts cannot be read",
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [Both(Waits), Both(Waits)],
        between: Between::Unread,
        again: Some([Kept(Waits, Unpinned); 2]),
        ..ROW
    },
];

impl World {
    /// The folder `name` of the test, by its canonical path.
    fn at(&self, name: &str) -> PathBuf {
        let folder = self.home.folder().join(name);
        std::fs::create_dir_all(&folder).expect("a folder of a test");
        FilesOnDisk.canonical(&folder).expect("the folder")
    }

    /// The clients of the home with their routes, three repositories, two worktrees of the first, and a fourth
    /// repository and a folder of none that the home lists for the desk, a project below the clients.
    fn repositories(&self) {
        let project = format!("id = \"{}\"\n", id(CLIENTS));
        self.write("hive-home/projects/clients/project.toml", &project);
        let pin = "[default]\ntier = \"fast\"\n";
        self.write("hive-home/projects/clients/router.toml", pin);
        for one in [
            "main/.git",
            "clone/.git",
            "drive/far/.git",
            "plain/desk/.git",
        ] {
            self.at(one);
        }
        let listed = ["plain/desk", "plain/garden"]
            .map(|one| format!("[[workspace]]\npath = '{}'\n", text(&self.at(one)).as_str()))
            .concat();
        let desk = format!("id = \"{}\"\n\n{listed}", id(DESK));
        self.write("hive-home/projects/clients/desk/project.toml", &desk);
        for (tree, name) in [("tree", "tree"), ("main/nested", "nested")] {
            let admin = format!("main/.git/worktrees/{name}");
            self.write(&format!("{admin}/commondir"), "../..\n");
            let admin = self.at(&admin);
            self.write(
                &format!("{tree}/.git"),
                &format!("gitdir: {}\n", admin.display()),
            );
        }
    }

    fn says(&self, files: &[(&str, File)]) {
        for (checkout, file) in files {
            let (project, parent) = match file {
                Shop => ((SHOP, "shop"), Some("clients")),
                Top => ((SHOP, "shop"), None),
                Office => ((OFFICE, "office"), Some("clients")),
                Till => ((SHOP, "shop"), Some("clients/office")),
                Another => ((ANOTHER, "another"), None),
                Broken => {
                    self.write(&format!("{checkout}/.hive/project.toml"), "id = ");
                    continue;
                }
                Routes => {
                    let routes = "[default]\ntier = \"max\"\n";
                    self.write(&format!("{checkout}/.hive/router.toml"), routes);
                    continue;
                }
                Gone => {
                    let file = self.at(checkout).join(".hive").join("project.toml");
                    std::fs::remove_file(file).expect("the file goes");
                    continue;
                }
            };
            self.declare(checkout, project, parent);
        }
    }

    /// The person takes the entry of the checkout `name` out of the file that keeps them.
    fn takes_out(&self, name: &str) {
        let checkout = text(&self.at(name));
        let kept = std::fs::read_to_string(self.file()).expect("the file");
        let mut kept: KeptCheckouts = serde_json::from_str(&kept).expect("its form");
        let before = kept.checkouts.len();
        kept.checkouts.retain(|one| one.folder != checkout);
        assert_eq!(kept.checkouts.len() + 1, before, "{name}: {RULE}");
        let kept = serde_json::to_string(&kept).expect("its form");
        std::fs::write(self.file(), kept).expect("the file");
    }

    /// A session that starts in the folder `name` now, filed as the ingest files it.
    fn starts(&self, watching: &Watching, name: &str) -> Facts {
        let folder = text(&self.at(name));
        let spelled = Spelling::of(Disk.system(), &folder);
        let of = |declared: &dyn Declarations| {
            filed_under(declared, ids().node, &spelled, ids().unfiled)
        };
        let project = match watching.checkouts(None).below(&folder) {
            Some(declared) => of(&*declared),
            None => {
                let snapshot = watching.grounds(None).stands(None).snapshot;
                of(&Declared::of(&snapshot, ids().node, &Disk))
            }
        };
        session(project, self.clock.now())
    }
}

/// What a launch that Hive makes in `place` is given for the project of `facts`, or `None` where Hive launches nothing
/// there: no file declares the folder for that project. It asks as `crate::daemon::placing::launch::facts` does.
fn by_hive(watching: &Watching, facts: &Facts, place: &Place) -> Option<OfRoutes> {
    let grounds = watching.grounds(None);
    let folders = grounds.folders(facts.project, ids().node);
    let here = Spelling::of(Disk.system(), &place.folder);
    let declared = folders
        .iter()
        .find(|one| one.key == here.key() && one.resolved)?;
    let stands = grounds.stands(Some(declared));
    let had = grounds.stood(facts.project);
    let ways = ways_from(
        &stands.snapshot,
        facts.project,
        stands.own.as_ref(),
        had.as_ref(),
    );
    Some(ways.of(&request(facts), &|_| 0).into())
}

/// What a launch, a worker and a launch once more are given in `place`, the launches as shadow mode decides them.
fn sides(watching: &Watching, facts: &Facts, place: &Place) -> [OfRoutes; 3] {
    let launch = || {
        let checkouts = watching.checkouts(None);
        let _ = checkouts.below(&place.folder);
        (checkouts.policies()).policy(facts, Some(&place.folder))
    };
    let before = launch();
    let stands = watching.grounds(None).stands(Some(place));
    let began = Some(facts.started_at);
    let ways = routes_of(&stands, (facts.project, ids().unfiled), began);
    let list = prices::of(&stands.snapshot);
    let cost = |model: &DialSetting| {
        (list.as_ref()).map_or(UNPRICED, |list| {
            cost_of(&list.table, model, facts.started_at)
        })
    };
    let worker = ways.of(&request(facts), &cost).into();
    [before, worker, launch()]
}

fn is(given: &OfRoutes) -> Is {
    match given {
        OfRoutes::Waits(_) => Waits,
        OfRoutes::By(policy) if policy.default == Tier::Fast => Pinned,
        OfRoutes::By(_) => Unpinned,
        OfRoutes::NoRoutes => panic!("no routes: {RULE}"),
    }
}

/// The disk, on which one folder gives no answer until it is let.
struct Silent {
    folder: Folder,
    answers: AtomicBool,
}

impl Resolve for Silent {
    fn system(&self) -> System {
        Disk.system()
    }
    fn resolve(&self, folder: &Folder) -> Resolution {
        Disk.resolve(folder)
    }
    fn stands(&self, path: &str) -> Stands {
        let spelled = |folder: &Folder| Spelling::of(Disk.system(), folder);
        let asked = spelled(&Folder::new(path).expect("a folder"));
        let is_it = asked.key() == spelled(&self.folder).key();
        if is_it && !self.answers.load(Ordering::SeqCst) {
            return Stands::Other;
        }
        Disk.stands(path)
    }
}

/// A kept checkout gave no answer as the daemon started, so the registry holds nothing of it. The first to ask there is
/// a worker, and it is given what a launch is: the pin where the project file stands, and a wait where it is gone.
#[test]
fn a_worker_is_the_first_to_ask_in_a_kept_checkout_that_no_start_has_read() {
    for (file, wanted) in [(Shop, Pinned), (Gone, Waits)] {
        let world = World::new("kept-not-read");
        world.repositories();
        world.says(&[("main", Shop)]);
        let main = world.at("main");
        let place = place(&main);
        let (mut watching, _) = world.start_on_disk();
        let first = world.starts(&watching, "main");
        world.says(&[("main", file)]);
        world.scan(&mut watching);
        drop(watching);

        let silent = Arc::new(Silent {
            folder: text(&main),
            answers: AtomicBool::new(false),
        });
        let places = Arc::clone(&silent) as Arc<dyn Resolve>;
        let (watching, _) = world.start_on(Arc::new(FilesOnDisk), places);
        assert_eq!(away(&watching.remembered).len(), 1, "{RULE}");
        silent.answers.store(true, Ordering::SeqCst);
        let stands = watching.grounds(None).stands(Some(&place));
        let ways = routes_of(
            &stands,
            (first.project, ids().unfiled),
            Some(first.started_at),
        );
        let worker = is(&ways.of(&request(&first), &|_| 0).into());
        assert_eq!(worker, wanted, "{RULE}");
        assert!(
            away(&watching.remembered).is_empty(),
            "it is a root now: {RULE}"
        );
        let given = sides(&watching, &first, &place);
        assert_eq!(given.each_ref().map(is), [wanted; 3], "{RULE}");
    }
}

/// The kept checkout is a worktree here, and its main checkout is read before it, by whose file the project has its
/// place.
#[test]
fn a_kept_worktree_that_no_start_has_read_comes_behind_its_main_checkout() {
    let world = World::new("kept-tree-not-read");
    world.repositories();
    world.says(&[("main", Shop), ("tree", Top)]);
    let [main, tree] = ["main", "tree"].map(|name| world.at(name));
    world.keep(&[&tree]);
    let silent = Silent {
        folder: text(&tree),
        answers: AtomicBool::new(false),
    };
    let silent = Arc::new(silent);
    let places = Arc::clone(&silent) as Arc<dyn Resolve>;
    let (watching, _) = world.start_on(Arc::new(FilesOnDisk), places);
    assert_eq!(watching.registry().repositories().len(), 0, "{RULE}");
    silent.answers.store(true, Ordering::SeqCst);
    watching.grounds(None).stands(Some(&place(&tree)));
    let read = watching.registry().repositories();
    assert_eq!(read, [main, tree], "{RULE}");
}

/// The kept worktree lost its project file as well, so nothing at its folder says that a checkout is there. A session
/// brings the main checkout all the same, before the worktree.
#[test]
fn a_session_in_a_kept_worktree_that_lost_its_file_brings_the_main_checkout() {
    let world = World::new("kept-tree-without-a-file");
    world.repositories();
    world.says(&[("main", Shop), ("tree", Shop), ("tree", Gone)]);
    let [main, tree] = ["main", "tree"].map(|name| world.at(name));
    world.keep(&[&tree]);
    let silent = Arc::new(Silent {
        folder: text(&tree),
        answers: AtomicBool::new(false),
    });
    let places = Arc::clone(&silent) as Arc<dyn Resolve>;
    let (watching, _) = world.start_on(Arc::new(FilesOnDisk), places);
    assert_eq!(watching.registry().repositories().len(), 0, "{RULE}");
    silent.answers.store(true, Ordering::SeqCst);
    let _ = watching.checkouts(None).below(&text(&tree));
    let read = watching.registry().repositories();
    assert_eq!(read, [main, tree], "{RULE}");
}

/// Each state is asked while the daemon that met it runs, and after a restart.
#[test]
fn a_launch_and_a_worker_wait_or_go_by_the_same_ways_in_each_state_of_the_files() {
    let (mut wrong, mut launches) = (Vec::new(), 0);
    for row in ROWS {
        let world = World::new("kept-alike");
        world.repositories();
        world.says(row.files[0]);
        let place = place(&world.at(row.at.1));
        let mut ask = |watching: &Watching, when: &str, facts: &Facts, given: Given| {
            let [launch, worker, after] = sides(watching, facts, &place);
            let found = [&launch, &worker, &after].map(is);
            let of_hive = by_hive(watching, facts, &place).map(|launch| is(&launch));
            launches += usize::from(of_hive.is_some());
            // The ways are the same with each route, dial and price, whatever file a wait names.
            let by_others = matches!(given, Both(Pinned | Unpinned)) && launch != worker;
            if found != given.each() || !given.is_by_hive(of_hive) || by_others {
                let state = row.state;
                wrong.push(format!(
                    "{state}, {when}: {found:?}, a launch of Hive: {of_hive:?}, by others: {by_others}"
                ));
            }
        };
        let (mut watching, _) = world.start_on_disk();
        world.scan(&mut watching);
        for met in row.met {
            let _ = watching.checkouts(None).below(&text(&world.at(met)));
        }
        world.scan(&mut watching);
        let first = world.starts(&watching, row.at.0);
        world.says(row.files[1]);
        world.scan(&mut watching);
        let later = world.starts(&watching, row.at.0);
        ask(&watching, "of before", &first, row.given[0]);
        ask(&watching, "of after", &later, row.given[1]);
        world.scan(&mut watching);
        drop(watching);

        if let Between::TakenOut(checkout) = row.between {
            world.takes_out(checkout);
        }
        let holds = matches!(row.between, Between::Unread).then(|| held(&world.file()));
        if let Between::Goes(folder) = row.between {
            let away = world.home.folder().join("away");
            std::fs::rename(world.at(folder), away).expect("the folder goes");
        }
        let (mut watching, _) = world.start_on_disk();
        world.scan(&mut watching);
        let given = row.again.unwrap_or(row.given);
        ask(&watching, "of before, after a restart", &first, given[0]);
        ask(&watching, "of after, after a restart", &later, given[1]);
        // No session starts in a folder that is gone.
        if !matches!(row.between, Between::Goes(_)) {
            let last = world.starts(&watching, row.at.0);
            ask(&watching, "of a new daemon", &last, given[1]);
        }
        drop(holds);
    }
    assert!(wrong.is_empty(), "{RULE}\n{}", wrong.join("\n"));
    assert!(launches > ROWS.len(), "Hive launches in most states");
}
