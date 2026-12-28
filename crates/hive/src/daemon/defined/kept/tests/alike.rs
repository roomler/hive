//! The session that shadow mode decides, a worker of it, and a launch that Hive makes there then, asked of one daemon
//! in each state of the files that the work can meet (docs/concepts/router.md, Rules across the tree). All wait, or all
//! go by the same ways, each with the routes of a project above, which are the pin. The words before a launch, for
//! which a command reads the files by itself, say the same as a daemon that starts then.
//!
//! Hive launches only in a folder that the files declare for the project, so the launch that it makes is asked in these
//! states alone.

use std::sync::atomic::AtomicBool;

use hive_core::placement::DialSetting;
use hive_registry::kinds::prices;
use hive_router::tiers::{UNPRICED, cost_of};
use hive_store::ingest::attribute::{Declarations, project_of as filed_under};

use super::*;
use crate::daemon::defined::{Declared, OfFiles};

const OFFICE: u8 = 3;
const ANOTHER: u8 = 4;
const DESK: u8 = 5;
const SECOND: u8 = 6;

/// The link to `plain` through which the home lists a folder.
const LINK: &str = "links";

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
    /// The shop, below the clients, which lists the shed as a folder of its own.
    Lists,
    /// The desk, as the home says it.
    Desk,
}
use File::{Another, Broken, Desk, Gone, Lists, Office, Routes, Shop, Till, Top};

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
    /// The folder that goes while the daemon and both sessions run, where one does.
    leaves: Option<&'static str>,
    between: Between,
    /// What a session that started before the change is given, and one that started after it.
    given: [Is; 2],
    /// What the two are given after a restart, and once a scan knows that the folder went, where that is another thing.
    again: Option<[Is; 2]>,
}

const ROW: Row = Row {
    state: "",
    at: ("main", "main"),
    met: &[],
    files: [&[], &[]],
    leaves: None,
    between: Between::Nothing,
    given: [Pinned, Pinned],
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
        again: Some([Waits; 2]),
        ..ROW
    },
    Row {
        state: "broken as the session began",
        files: [&[("main", Broken)], &[]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "broken as the session began, and mended",
        files: [&[("main", Broken)], &[("main", Shop)]],
        given: [Waits, Pinned],
        ..ROW
    },
    Row {
        state: "broken as the session began, and another project then",
        files: [&[("main", Broken)], &[("main", Another)]],
        given: [Waits, Unpinned],
        ..ROW
    },
    Row {
        state: "whole, and the parent taken out of the only file",
        files: [&[("main", Shop)], &[("main", Top)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "deleted",
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "deleted, and another checkout has it",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Gone)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        // Each new session in either clone waits, until the person has the two files agree.
        state: "disagreeing later",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Top)]],
        given: [Pinned, Waits],
        ..ROW
    },
    Row {
        state: "disagreeing as the session began",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Top)], &[]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "disagreeing as the session began, and agreeing then",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Top)], &[("main", Shop)]],
        given: [Waits, Pinned],
        ..ROW
    },
    Row {
        state: "written later",
        files: [&[], &[("main", Shop)]],
        given: [Unpinned, Pinned],
        ..ROW
    },
    Row {
        state: "written later and broken",
        files: [&[], &[("main", Broken)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        // The tree has no place for its project as the file comes, so the checkout is one since ever.
        state: "written later and disagreeing",
        met: &["clone"],
        files: [&[("clone", Shop)], &[("main", Top)]],
        given: [Waits, Waits],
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
        given: [Waits, Waits],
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
        given: [Waits, Waits],
        between: Between::TakenOut("main/till"),
        again: Some([Waits, Pinned]),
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
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "below another, broken as the session began",
        at: ("main/till", "main/till"),
        files: [&[("main", Office), ("main/till", Broken)], &[]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "below one that is broken",
        at: ("main/till", "main/till"),
        files: [&[("main", Broken), ("main/till", Shop)], &[]],
        ..ROW
    },
    Row {
        state: "below one that is deleted",
        at: ("main/till", "main/till"),
        files: [&[("main", Office), ("main/till", Shop)], &[("main", Gone)]],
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
        given: [Unpinned, Unpinned],
        ..ROW
    },
    Row {
        state: "a worktree that lost it",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[("tree", Gone)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "a worktree, broken as the session began, and another project then",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Broken)], &[("tree", Another)]],
        given: [Waits, Unpinned],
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
        given: [Waits, Waits],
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
        given: [Pinned, Unpinned],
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
        given: [Waits, Unpinned],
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
        given: [Unpinned, Pinned],
        ..ROW
    },
    Row {
        // The main checkout still gives the shop its place, and a new session is one of the other project.
        state: "a worktree that says another project later",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[("tree", Another)]],
        given: [Pinned, Waits],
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
        given: [Waits, Waits],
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
        given: [Pinned, Waits],
        ..ROW
    },
    Row {
        // The person deletes a worktree as an ordinary thing. The main checkout above it holds the work then.
        state: "a worktree inside the main checkout that never had one, and that goes",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [&[("main", Shop)], &[]],
        leaves: Some("main/nested"),
        ..ROW
    },
    Row {
        state: "a worktree inside the main checkout, whole, and that goes",
        at: ("main/nested", "main/nested"),
        met: &["main"],
        files: [&[("main", Shop), ("main/nested", Shop)], &[]],
        leaves: Some("main/nested"),
        ..ROW
    },
    Row {
        state: "a worktree beside the main checkout, whole, and that goes",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[]],
        leaves: Some("tree"),
        ..ROW
    },
    Row {
        // The main checkout declares the project. A session that began once the file was lost is filed under none.
        state: "a worktree beside the main checkout that lost it, and that goes",
        at: ("tree", "tree"),
        met: &["main"],
        files: [&[("main", Shop), ("tree", Shop)], &[("tree", Gone)]],
        leaves: Some("tree"),
        given: [Waits, Waits],
        again: Some([Pinned, Waits]),
        ..ROW
    },
    Row {
        // Each session is filed under no project, and could move its own folder to end the wait.
        state: "broken as the session began, and that goes",
        files: [&[("main", Broken)], &[]],
        leaves: Some("main"),
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "disagreeing as the session began, and that goes",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Top)], &[]],
        leaves: Some("main"),
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "a folder of a checkout that goes",
        at: ("main/deep/down", "main/deep/down"),
        files: [&[("main", Shop)], &[]],
        leaves: Some("main/deep"),
        ..ROW
    },
    Row {
        state: "a folder of a repository below a folder that has the project file, and that goes",
        at: ("plain/shed/deep", "plain/shed/deep"),
        met: &["plain"],
        files: [&[("plain", Shop)], &[]],
        leaves: Some("plain/shed/deep"),
        ..ROW
    },
    Row {
        state: "a folder of a repository below a folder that lost its file, and that goes",
        at: ("plain/shed/deep", "plain/shed/deep"),
        met: &["plain"],
        files: [&[("plain", Shop)], &[("plain", Gone)]],
        leaves: Some("plain/shed/deep"),
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "a main checkout that says another project later, beside a worktree",
        met: &["tree"],
        files: [&[("main", Shop), ("tree", Shop)], &[("main", Another)]],
        given: [Pinned, Waits],
        ..ROW
    },
    Row {
        state: "a clone that says another project later",
        met: &["clone"],
        files: [&[("clone", Shop), ("main", Shop)], &[("main", Another)]],
        given: [Pinned, Waits],
        ..ROW
    },
    Row {
        state: "a folder of no repository, broken as the session began",
        at: ("plain", "plain"),
        files: [&[("plain", Broken)], &[]],
        given: [Waits, Waits],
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
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        // The home lists it for a project below the clients, and it has no project file of its own.
        state: "a repository that the home lists, below a folder that lost its file",
        at: ("plain/desk", "plain/desk"),
        met: &["plain"],
        files: [&[("plain", Another)], &[("plain", Gone)]],
        ..ROW
    },
    Row {
        // The person moved the project into the home, or a session took the file away. The home says whose it is.
        state: "a repository that the home lists, and that lost its own file",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Another)], &[("plain/desk", Gone)]],
        ..ROW
    },
    Row {
        // The person moved it into the home for good.
        state: "a repository that the home lists, and that lost its own file, and its entry taken out",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Another)], &[("plain/desk", Gone)]],
        between: Between::TakenOut("plain/desk"),
        ..ROW
    },
    Row {
        state: "a repository that the home lists and whose own file names another project, below a folder that lost its file",
        at: ("plain/desk", "plain/desk"),
        met: &["plain"],
        files: [
            &[("plain", Another), ("plain/desk", Office)],
            &[("plain", Gone)],
        ],
        ..ROW
    },
    Row {
        // The project file of the home places it still. The routes beside the other file go with that one.
        state: "a repository that the home lists and whose own file says the same project, deleted",
        at: ("plain/desk", "plain/desk"),
        files: [
            &[("plain/desk", Desk), ("plain/desk", Routes)],
            &[("plain/desk", Gone)],
        ],
        ..ROW
    },
    Row {
        state: "a repository that the home lists and whose own file says the same project, away with its drive",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Desk)], &[]],
        between: Between::Goes("plain"),
        again: Some([Waits; 2]),
        ..ROW
    },
    Row {
        state: "a repository that the home lists and whose own file names another project, away with its drive",
        at: ("plain/desk", "plain/desk"),
        files: [&[("plain/desk", Office)], &[]],
        between: Between::Goes("plain"),
        ..ROW
    },
    Row {
        // The home lists it through a link, and a second project of the home lists it as well.
        state: "a folder of no repository that the home lists, below a folder that lost its file",
        at: ("plain/garden", "plain/garden"),
        met: &["plain"],
        files: [&[("plain", Another)], &[("plain", Gone)]],
        ..ROW
    },
    Row {
        // It is nearer to the work than the folder that the home lists.
        state: "a checkout in a folder that the home lists, deleted",
        at: ("plain/garden/till", "plain/garden/till"),
        files: [
            &[("plain/garden/till", Shop)],
            &[("plain/garden/till", Gone)],
        ],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        // A session can write the file that lists it.
        state: "a repository that a checkout lists, below a folder that lost its file",
        at: ("plain/shed", "plain/shed"),
        met: &["clone", "plain"],
        files: [&[("clone", Lists), ("plain", Another)], &[("plain", Gone)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "work in a folder that the home lists on another node, below one that lost its file",
        at: ("plain/desk", "plain/porch"),
        met: &["plain"],
        files: [&[("plain", Another)], &[("plain", Gone)]],
        given: [Waits, Waits],
        ..ROW
    },
    Row {
        state: "gone with its folder",
        files: [&[("main", Shop)], &[]],
        between: Between::Goes("main"),
        again: Some([Waits; 2]),
        ..ROW
    },
    Row {
        state: "work elsewhere of one whose only file is deleted",
        at: ("main", "plain"),
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [Waits, Unpinned],
        ..ROW
    },
    Row {
        state: "away with its drive",
        at: ("drive/far", "drive/far"),
        files: [&[("drive/far", Shop)], &[]],
        between: Between::Goes("drive"),
        again: Some([Waits; 2]),
        ..ROW
    },
    Row {
        state: "work elsewhere of one that is away with its drive",
        at: ("drive/far", "plain"),
        files: [&[("drive/far", Shop)], &[]],
        between: Between::Goes("drive"),
        again: Some([Waits; 2]),
        ..ROW
    },
    Row {
        state: "deleted, and the kept checkouts cannot be read",
        files: [&[("main", Shop)], &[("main", Gone)]],
        given: [Waits, Waits],
        between: Between::Unread,
        again: Some([Waits; 2]),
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

    /// The clients of the home with their routes, three repositories, two worktrees of the first, and what the home
    /// lists for the desk, a project below the clients: a fourth repository, a folder of none through a link, and one of
    /// another node. A second project of the home lists that folder of none as well, and the first of the two has it. A
    /// fifth repository is the shed, which nothing of the home lists.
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
            "plain/shed/.git",
        ] {
            self.at(one);
        }
        let listed = |at: &Path| format!("[[workspace]]\npath = '{}'\n", at.display());
        let [desk, garden, porch] =
            ["desk", "garden", "porch"].map(|one| self.at(&format!("plain/{one}")));
        let link = self.home.folder().join(LINK);
        link_to_folder(&self.at("plain"), &link);
        let second = format!("id = \"{}\"\n\n{}", id(SECOND), listed(&garden));
        self.write("hive-home/projects/second/project.toml", &second);
        let [desk, garden, porch] = [&desk, &link.join("garden"), &porch].map(|at| listed(at));
        let listed = format!("{desk}\n{garden}\n{porch}node = \"elsewhere\"\n");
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
                Desk => ((DESK, "desk"), Some("clients")),
                Broken => {
                    self.write(&format!("{checkout}/.hive/project.toml"), "id = ");
                    continue;
                }
                Routes => {
                    let routes = "[default]\ntier = \"max\"\n";
                    self.write(&format!("{checkout}/.hive/router.toml"), routes);
                    continue;
                }
                Lists => {
                    let file = self.declare(checkout, (SHOP, "shop"), Some("clients"));
                    let file = file.join(".hive").join("project.toml");
                    let says = std::fs::read_to_string(&file).expect("the file");
                    let shed = self.at("plain/shed");
                    let says = format!("{says}\n[[workspace]]\npath = '{}'\n", shed.display());
                    std::fs::write(file, says).expect("the file");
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

/// What a launch, a worker and a launch once more are given in `place`.
pub(super) fn sides(watching: &Watching, facts: &Facts, place: &Place) -> [OfRoutes; 3] {
    let launch = || {
        let checkouts = watching.checkouts(None);
        let _ = checkouts.below(&place.folder);
        (checkouts.policies()).policy(facts, Some(&place.folder))
    };
    let before = launch();
    let stands = watching.grounds(None).stands(Some(place));
    let ways = stands.ways(facts.project, Some(facts.started_at));
    let list = prices::of(&stands.snapshot);
    let cost = |model: &DialSetting| {
        (list.as_ref()).map_or(UNPRICED, |list| {
            cost_of(&list.table, model, facts.started_at)
        })
    };
    let worker = ways.of(&request(facts), &cost).into();
    [before, worker, launch()]
}

/// What a launch that Hive makes in `place` now is given for the project of `facts`, or `None` where Hive launches
/// nothing there: no file declares the folder for that project. It asks as `crate::daemon::placing::launch::facts` does.
fn by_hive(watching: &Watching, facts: &Facts, place: &Place) -> Option<OfRoutes> {
    let grounds = watching.grounds(None);
    let folders = grounds.folders(facts.project, ids().node);
    let here = Spelling::of(Disk.system(), &place.folder);
    let declared = folders
        .iter()
        .find(|one| one.key == here.key() && one.resolved)?;
    let ways = grounds
        .stands(Some(declared))
        .ways(facts.project, Some(watching.clock.now()));
    Some(ways.of(&request(facts), &|_| 0).into())
}

/// What the words before a launch say of one in `place`.
pub(super) fn words(world: &World, facts: &Facts, place: &Place) -> OfRoutes {
    let of_the_home = OfFiles::read(&world.hive(), ids(), &FilesOnDisk, None);
    let files = of_the_home.with_the_kept(ANSWERED);
    let files = files.with_that_of(&place.folder, &FilesOnDisk);
    files.policy(&files.snapshot(), &request(facts), &place.folder)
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
pub(super) struct Silent {
    folder: Folder,
    answers: AtomicBool,
}

impl Silent {
    pub(super) fn of(folder: &Path) -> Self {
        Self {
            folder: text(folder),
            answers: AtomicBool::new(false),
        }
    }

    pub(super) fn answers(&self) {
        self.answers.store(true, Ordering::SeqCst);
    }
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
        let (watching, _) = world.start_by(places);
        assert_eq!(away(&watching.remembered).len(), 1, "{RULE}");
        silent.answers.store(true, Ordering::SeqCst);
        let stands = watching.grounds(None).stands(Some(&place));
        let ways = stands.ways(first.project, Some(first.started_at));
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

/// The folder of a worktree without its project file is not there any more by what the system resolves, and at first the
/// system does not say that nothing stands there, as where its drive hangs. So it is not gone, and work there waits. Once
/// the system says so the worktree is gone, and holds no work.
#[test]
fn a_checkout_whose_folder_gives_no_answer_is_not_one_that_is_gone() {
    let world = World::new("kept-hangs");
    world.repositories();
    world.says(&[("main", Shop), ("tree", Shop)]);
    let tree = world.at("tree");
    let place = place(&tree);
    let silent = Arc::new(Silent {
        folder: text(&tree),
        answers: AtomicBool::new(true),
    });
    let places = Arc::clone(&silent) as Arc<dyn Resolve>;
    let (mut watching, _) = world.start_by(places);
    let first = world.starts(&watching, "tree");
    world.scan(&mut watching);
    world.says(&[("tree", Gone)]);
    world.scan(&mut watching);

    silent.answers.store(false, Ordering::SeqCst);
    std::fs::rename(&tree, world.home.folder().join("left")).expect("the folder goes");
    let given = |watching: &Watching| sides(watching, &first, &place).each_ref().map(is);
    for is_first in [true, false] {
        // The registry says once that it does not read.
        let said = world.scan(&mut watching);
        assert!(is_first || said.is_none(), "{said:?}: {RULE}");
        assert_eq!(given(&watching), [Waits; 3], "nothing is known: {RULE}");
    }
    silent.answers.store(true, Ordering::SeqCst);
    assert!(world.scan(&mut watching).is_some(), "{RULE}");
    assert_eq!(given(&watching), [Pinned; 3], "{RULE}");
    // A plain folder comes, of which the registry has nothing to say.
    std::fs::create_dir(&tree).expect("a plain folder");
    let said = world.scan(&mut watching).expect("it is said");
    assert!(said.contains("went or came"), "{said}: {RULE}");
}

/// A checkout lost its project file, and its folder goes while the daemon runs. Where the drive goes on which it lies, it
/// may come back, so work there waits still. Where the folder goes alone it is gone, and holds no work of a project.
/// Work that is filed under none waits in both.
#[test]
fn a_checkout_whose_drive_goes_is_not_one_that_is_gone() {
    for (goes, wanted) in [("drive", Waits), ("drive/x/far", Pinned)] {
        let world = World::new("kept-drive");
        world.repositories();
        world.says(&[("clone", Shop), ("drive/x/far", Shop)]);
        let [clone, far] = ["clone", "drive/x/far"].map(|one| world.at(one));
        let place = place(&far);
        let (mut watching, _) = world.start_on_disk();
        for one in [&clone, &far] {
            let _ = watching.checkouts(None).below(&text(one));
        }
        world.scan(&mut watching);
        world.says(&[("drive/x/far", Gone)]);
        world.scan(&mut watching);
        let [of_shop, of_none] =
            [id(SHOP), ids().unfiled].map(|project| session(project, world.clock.now()));
        let given = |watching: &Watching, facts| sides(watching, facts, &place).each_ref().map(is);
        for one in [&of_shop, &of_none] {
            assert_eq!(given(&watching, one), [Waits; 3], "{RULE}");
        }

        let away = world.home.folder().join("away");
        std::fs::rename(world.home.folder().join(goes), away).expect("it goes");
        world.scan(&mut watching);
        assert_eq!(given(&watching, &of_shop), [wanted; 3], "{goes}: {RULE}");
        assert_eq!(given(&watching, &of_none), [Waits; 3], "{goes}: {RULE}");
    }
}

/// A session that is filed under no project moves its own checkout, and puts a link to the copy in the old place. It
/// waits as before: the worker is asked by the checkout that the log names as well as by the copy, which nobody knows.
/// The registry holds the two for one, after a restart the one that it reads first. The worker waits for either, and
/// the decisions of shadow mode, which go by the folder of the log alone, know the first one only.
#[test]
fn a_session_that_moves_its_checkout_and_leaves_a_link_waits_as_before() {
    for takes_the_file in [false, true] {
        let world = World::new("kept-moved-and-linked");
        world.repositories();
        world.says(&[("main", Broken)]);
        let main = world.at("main");
        let place = place(&main);
        let (mut watching, _) = world.start_on_disk();
        let first = world.starts(&watching, "main");
        assert_eq!(first.project, ids().unfiled, "{RULE}");
        world.scan(&mut watching);
        let given = |watching: &Watching| sides(watching, &first, &place).each_ref().map(is);
        assert_eq!(given(&watching), [Waits; 3], "{RULE}");

        let copy = world.home.folder().join("copy");
        std::fs::rename(&main, &copy).expect("the checkout moves");
        if takes_the_file {
            std::fs::remove_dir_all(copy.join(".hive")).expect("its file goes");
        }
        link_to_folder(&copy, &main);
        assert_eq!(given(&watching), [Waits; 3], "{RULE}");
        world.scan(&mut watching);
        assert_eq!(given(&watching), [Waits; 3], "{RULE}");
        drop(watching);
        let (mut watching, _) = world.start_on_disk();
        world.scan(&mut watching);
        let [_, worker, _] = given(&watching);
        assert_eq!(worker, Waits, "after a restart, {takes_the_file}: {RULE}");
    }
}

/// As before, and the work runs in the copy itself. A worker is asked by the checkout at the link at once. So are the
/// decisions of shadow mode once a session started in the copy whose file does not load. Else they know where the link
/// leads from the next scan on, though no file changed, and after a restart.
#[test]
fn work_in_the_copy_to_which_a_link_in_the_old_place_leads_waits() {
    for starts_again in [false, true] {
        let world = World::new("kept-in-the-copy");
        world.repositories();
        world.says(&[("main", Broken)]);
        let main = world.at("main");
        let (mut watching, _) = world.start_on_disk();
        let first = world.starts(&watching, "main");
        assert_eq!(first.project, ids().unfiled, "{RULE}");
        world.scan(&mut watching);

        let copy = world.home.folder().join("copy");
        std::fs::rename(&main, &copy).expect("the checkout moves");
        link_to_folder(&copy, &main);
        let place = place(&world.at("copy"));
        let given = |watching: &Watching| sides(watching, &first, &place).each_ref().map(is);
        let asks = |watching: &Watching| {
            let policies = watching.checkouts(None).policies();
            is(&policies.policy(&first, Some(&place.folder)))
        };
        assert_eq!(asks(&watching), Unpinned, "no scan saw the link: {RULE}");
        world.scan(&mut watching);
        assert_eq!(asks(&watching), Waits, "no session started there: {RULE}");
        if starts_again {
            drop(watching);
            watching = world.start_on_disk().0;
        }
        world.scan(&mut watching);
        assert_eq!(given(&watching), [Waits; 3], "{starts_again}: {RULE}");
    }
}

/// Another call has just had the registry read a checkout, and did not note yet since when it is one. So it came now: it
/// is no checkout of a session that began before.
#[test]
fn a_checkout_that_nobody_noted_yet_came_now() {
    let world = World::new("kept-not-noted");
    world.repositories();
    let main = world.at("main");
    let place = place(&main);
    let (watching, _) = world.start_on_disk();
    let first = world.starts(&watching, "main");
    assert_eq!(first.project, ids().unfiled, "{RULE}");
    world.says(&[("main", Shop)]);
    Registry::add_repository_shared(&watching.registry, &main, &FilesOnDisk);
    assert_eq!(noted(&watching.since, &main), None, "{RULE}");
    let shadow = watching.checkouts(None).policies();
    let shadow = shadow.policy(&first, Some(&place.folder));
    let stands = watching.grounds(None).stands(Some(&place));
    let worker = stands.ways(first.project, Some(first.started_at));
    let worker = worker.of(&request(&first), &|_| 0).into();
    assert_eq!([is(&shadow), is(&worker)], [Unpinned; 2], "{RULE}");
}

/// The files were read while a kept checkout was away, and it answers before the words of a launch are asked for. It
/// counts as away for what was read before, and as a checkout for what is read then.
#[test]
fn the_words_before_a_launch_know_a_checkout_that_answers_while_they_are_made() {
    let world = World::new("kept-in-between");
    world.repositories();
    world.says(&[("main", Shop)]);
    let main = world.at("main");
    let (mut watching, _) = world.start_on_disk();
    let first = world.starts(&watching, "main");
    world.scan(&mut watching);
    drop(watching);
    let silent = Silent {
        folder: text(&main),
        answers: AtomicBool::new(false),
    };
    let (watching, _) = world.start_by(Arc::new(silent));
    let files = watching.files();
    let before = files.snapshot();
    Registry::add_repository_shared(&watching.registry, &main, &FilesOnDisk);
    remembered_no_more(&watching.remembered, &main);
    let policy = |snapshot| files.policy(snapshot, &request(&first), &text(&main));
    assert_eq!(policy(&before), unknown(&main), "{RULE}");
    assert_eq!(is(&policy(&files.snapshot())), Pinned, "{RULE}");
}

/// The person turns a link that the home lists to another folder. No file changed, and the tenth scan goes by it. Those
/// before it do not ask for the listed folders, of which there may be hundreds.
#[test]
fn a_link_that_the_home_lists_is_asked_for_at_each_tenth_scan() {
    let world = World::new("kept-turned");
    world.repositories();
    world.says(&[("plain", Another)]);
    let garden = world.at("plain/garden");
    let place = place(&garden);
    let of_desk = session(id(DESK), at(1));
    let (mut watching, _) = world.start_on_disk();
    let _ = watching.checkouts(None).below(&text(&garden));
    world.says(&[("plain", Gone)]);
    world.scan(&mut watching);
    let given = |watching: &Watching| sides(watching, &of_desk, &place).each_ref().map(is);
    assert_eq!(given(&watching), [Pinned; 3], "{RULE}");
    assert_eq!(world.scan(&mut watching), None, "nothing changed: {RULE}");

    let link = world.home.folder().join(LINK);
    unlink(&link);
    link_to_folder(&world.at("beside"), &link);
    for quiet in 2..10 {
        assert_eq!(world.scan(&mut watching), None, "{quiet}: {RULE}");
        assert_eq!(given(&watching), [Pinned; 3], "{quiet}: {RULE}");
    }
    let said = world.scan(&mut watching).expect("it is said");
    assert!(said.contains("lists leads elsewhere now"), "{said}");
    assert_eq!(given(&watching), [Waits; 3], "{RULE}");
    for _ in 0..10 {
        assert_eq!(world.scan(&mut watching), None, "it is said once: {RULE}");
    }
}

/// A session puts a link to a checkout without its project file in the place of a folder that the home lists. The one
/// state in which the two differ: the decisions of shadow mode go by the folder that the log holds, and a worker waits
/// for the checkout to which the link leads.
#[test]
fn a_worker_waits_for_the_checkout_to_which_a_link_in_a_listed_folder_leads() {
    let world = World::new("kept-linked");
    world.repositories();
    world.says(&[("clone", Another)]);
    let deep = world.at("plain/garden/deep");
    let place = place(&deep);
    let of_desk = session(id(DESK), at(1));
    let (mut watching, _) = world.start_on_disk();
    let _ = watching.checkouts(None).below(&text(&world.at("clone")));
    world.says(&[("clone", Gone)]);
    world.scan(&mut watching);
    let given = |watching: &Watching| sides(watching, &of_desk, &place).each_ref().map(is);
    assert_eq!(given(&watching), [Pinned; 3], "{RULE}");
    std::fs::remove_dir(&deep).expect("the folder goes");
    link_to_folder(&world.at("clone"), &deep);
    let [shadow, worker, _] = given(&watching);
    assert_eq!([shadow, worker], [Pinned, Waits], "{RULE}");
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
    let (watching, _) = world.start_by(places);
    assert_eq!(watching.registry().repositories().len(), 0, "{RULE}");
    silent.answers.store(true, Ordering::SeqCst);
    let stands = watching.grounds(None).stands(Some(&place(&tree)));
    assert_eq!(stands.ways(id(SHOP), Some(at(1))).waits, None, "{RULE}");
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
    let (watching, _) = world.start_by(places);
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
        let mut ask = |watching: &Watching, when: &str, facts: &Facts, given: Is| {
            let [launch, worker, after] = sides(watching, facts, &place);
            let found = [&launch, &worker, &after].map(is);
            // The ways are the same with each route, dial and price, whatever file a wait names.
            let by_others = given != Waits && launch != worker;
            if found != [given; 3] || by_others {
                let state = row.state;
                wrong.push(format!(
                    "{state}, {when}: {found:?}, by others: {by_others}"
                ));
            }
            // Nobody launches into the project for unfiled work.
            if facts.project == ids().unfiled {
                return;
            }
            let of_hive = by_hive(watching, facts, &place);
            launches += usize::from(of_hive.is_some());
            let after_a_restart = when.ends_with("restart");
            let said = after_a_restart.then(|| words(&world, facts, &place));
            for other in of_hive.into_iter().chain(said) {
                let is_same = match (&other, &launch) {
                    (OfRoutes::Waits(other), OfRoutes::Waits(launch)) => other == launch,
                    _ => is(&other) == is(&launch),
                };
                if !is_same {
                    let state = row.state;
                    wrong.push(format!(
                        "{state}, {when}, a launch that Hive makes or its words: {other:?}"
                    ));
                }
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
        if let Some(folder) = row.leaves {
            let left = world.home.folder().join("left");
            std::fs::rename(world.at(folder), left).expect("the folder goes");
            let again = row.again.unwrap_or(row.given);
            for (when, given) in [("once it went", row.given), ("a scan later", again)] {
                ask(&watching, &format!("of before, {when}"), &first, given[0]);
                ask(&watching, &format!("of after, {when}"), &later, given[1]);
                world.scan(&mut watching);
            }
        }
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
        if !matches!(row.between, Between::Goes(_)) && row.leaves.is_none() {
            let last = world.starts(&watching, row.at.0);
            ask(&watching, "of a new daemon", &last, given[1]);
        }
        drop(holds);
    }
    assert!(wrong.is_empty(), "{RULE}\n{}", wrong.join("\n"));
    assert!(launches > ROWS.len(), "Hive launches in most states");
}
