//! What the file system of a node says of a folder that a session reported.
//!
//! The rules of a spelling read the text alone (`hive_core::place`). What only the file system
//! tells is read here, once for each workspace, when the ingest first meets it, and written into
//! the record of the workspace, so that the tree can say which workspaces are one place on every
//! rebuild without asking the file system again:
//!
//! - **the folder as the node resolves it**, every link followed: a symbolic link, a junction, a
//!   drive that `subst` made, a short name of eight and three letters, the true case of each
//!   name, the `/private` of macOS. It is what `std::fs::canonicalize` gives, spelled by the rules
//!   of its system, on Windows without the prefix `\\?\`;
//! - **its source on a Linux node**: the device and the folder of its file system, from the mount
//!   table, so that one folder reached through two bind mounts is one place;
//! - **the top of its checkout and the common folder of its repository**: the nearest folder at or
//!   above it that holds `.git`, and the folder that `.git` leads to. A worktree's `.git` is a file
//!   that names the folder of the worktree inside the repository, `gitdir: <folder>`, and that
//!   folder's `commondir` names the common folder, relative to it. So every worktree of one
//!   repository names one repository, and each worktree is a place of its own.
//!
//! On Windows a folder of a drive seen through WSL, `\\wsl.localhost\<distro>\mnt\<letter>\...`,
//! is the folder of that drive only when both show the same files: the resolver reads the folder
//! through both and compares the names that each holds and the time each was last written. Where
//! they differ, or one does not read, the folder stays the folder of WSL. The server of WSL may
//! refuse its mount of a drive to Windows, as it did on the node measured for this block, and on
//! such a node every folder of a drive seen through WSL stays a folder of WSL.
//!
//! A folder that does not resolve, as one that is gone, is recorded with none of these, and the
//! tree places it by its spelling alone.
//!
//! # A folder that a file names
//!
//! The folder that a running session reports is asked for as it is: its program works there already.
//! A folder that comes out of a file, as a definition, or the transcript of a session that is over, was
//! written by whoever may write that file. It is asked for beside the folder of the file alone
//! ([`Resolve::resolve_named`]): where it lies on this node, or on the share or the machine on which the
//! file lies (`hive_core::place::reach`), read through each link on its way (`hive_core::place::links`).
//! Any other folder is not asked for, and is placed by its spelling, as one that does not resolve. The
//! same holds for what the files of git name, on the way from a checkout to its repository, whoever
//! reported the folder. So no file makes the daemon contact another machine, or wait for one.
//!
//! What this does not see: a drive or a folder of this node that the person themselves mapped or mounted
//! from another machine, and a link that is put in the place of a folder between the walk and the question.

pub mod disk;

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling, System};

pub use self::disk::Disk;
use super::Seen;
use crate::projections::tree::places::Recorded;

/// What the file system of a node said of a folder when the ingest asked.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Resolution {
    /// The folder as the node spells it, every link followed, where it resolved.
    pub resolved: Option<Folder>,
    /// On a Linux node, the source of the resolved folder by the mount table
    /// (`hive_core::place::mounts::Mounts::source`).
    pub source: Option<String>,
    /// The top of the checkout that holds the folder, resolved. `None` where there is none, and where
    /// nobody knows it, as where the disk gave no answer for a name on the way to its repository.
    pub checkout: Option<Folder>,
    /// The common folder of the repository of that checkout, resolved.
    pub repository: Option<Folder>,
}

/// The file system of a node, which resolves a folder.
pub trait Resolve: Send + Sync {
    /// The system of the node, whose rules spell its folders.
    fn system(&self) -> System;

    /// What the file system says of the folder now. It never fails: what does not resolve is left
    /// `None`, and the folder is placed by its spelling.
    fn resolve(&self, folder: &Folder) -> Resolution;

    /// What [`Resolve::resolve`] says of a folder that a file names, once its way was walked. `may` says
    /// whether a folder may be asked for that the file system meets in turn, as the one of a drive that is
    /// seen through WSL: one that may not is left out.
    fn resolve_where(&self, folder: &Folder, _may: &dyn Fn(&Folder) -> bool) -> Resolution {
        self.resolve(folder)
    }

    /// What stands at a path that is spelled by the rules of the system, asked of the path itself: a
    /// link gives its text and is not followed. A file system that does not say it has no folder
    /// asked for that a file names.
    fn stands(&self, _path: &str) -> Stands {
        Stands::Other
    }

    /// What the file system says now of a folder that a file in the folder `beside` names (the module
    /// doc, A folder that a file names): what [`Resolve::resolve`] says of the folder to which it leads,
    /// and nothing where it may not be asked for. Nothing too where it resolves to a folder that may not
    /// be asked for beside itself, whose name another program could then be asked for in another way.
    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        let spelled = |folder: &Folder| Spelling::of(self.system(), folder);
        let led = |folder: &Folder| {
            let way = spelled(folder).way(&spelled(beside), &|path| self.stands(path));
            match way {
                Way::To(folder, Stands::Folder) => folder.folder().ok(),
                Way::To(..) | Way::Nothing | Way::Elsewhere => None,
            }
        };
        led(folder)
            .map(|folder| self.resolve_where(&folder, &|other| led(other).is_some()))
            .filter(|said| {
                let resolved = said.resolved.as_ref().map(spelled);
                resolved.is_none_or(|folder| folder.may_be_asked(&folder))
            })
            .unwrap_or_default()
    }
}

/// The file system of a node as it is asked for the folders that come out of a file: each is resolved
/// beside the folder of that file ([`Resolve::resolve_named`]). The daemon gives it to the ingest with
/// what it read in a transcript.
#[derive(Clone, Copy)]
pub struct Beside<'a> {
    /// The file system of the node.
    pub places: &'a dyn Resolve,
    /// The folder of the file.
    pub file: &'a Folder,
}

impl Resolve for Beside<'_> {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.places.resolve_named(folder, self.file)
    }

    fn stands(&self, path: &str) -> Stands {
        self.places.stands(path)
    }
}

/// A file system that resolves nothing: every folder is placed by its spelling alone. The tests of
/// the ingest give it, and the daemon gives [`Disk`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unresolved;

impl Resolve for Unresolved {
    fn system(&self) -> System {
        System::here()
    }

    fn resolve(&self, _folder: &Folder) -> Resolution {
        Resolution::default()
    }
}

/// What the record of the workspace of a session that an input came from says: the folder as the
/// input reported it, with what the file system said of it. `None` where the input said no folder.
pub fn recorded(seen: &Seen, places: &dyn Resolve) -> Option<Recorded> {
    let (folder, workspace) = seen.folder.as_ref()?;
    let resolution = places.resolve(folder);
    Some(Recorded {
        system: places.system(),
        workspace: *workspace,
        folder: folder.clone(),
        resolved: resolution.resolved,
        source: resolution
            .source
            .and_then(|source| Folder::new(source).ok()),
        checkout: resolution.checkout,
        repository: resolution.repository,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use hive_core::id::{ExternalId, NodeId, SessionId};
    use hive_core::name::HarnessName;

    use super::*;

    /// Where a folder that a file names is asked for.
    const NAMED: &str = "Resolve::resolve_named in crates/hive-store/src/ingest/places/mod.rs";

    /// A file system of a node of a system of its own, with links, which resolves every folder to itself
    /// and writes down each that it is asked for in any way.
    struct Counted {
        system: System,
        links: BTreeMap<&'static str, &'static str>,
        asked: Mutex<Vec<String>>,
    }

    impl Counted {
        fn new(system: System, links: &[(&'static str, &'static str)]) -> Self {
            Self {
                system,
                links: links.iter().copied().collect(),
                asked: Mutex::default(),
            }
        }

        fn note(&self, path: &str) {
            self.asked.lock().expect("the asked").push(path.to_owned());
        }
    }

    impl Resolve for Counted {
        fn system(&self) -> System {
            self.system
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            self.note(folder.as_str());
            Resolution {
                resolved: Some(folder.clone()),
                ..Resolution::default()
            }
        }

        fn stands(&self, path: &str) -> Stands {
            self.note(path);
            self.links
                .get(path)
                .map_or(Stands::Folder, |text| Stands::Link((*text).to_owned()))
        }
    }

    fn folder(text: &str) -> Folder {
        Folder::new(text).expect("a folder")
    }

    /// A file system that does not say what stands at a path has nothing asked for that a file names.
    #[test]
    fn a_file_system_that_says_nothing_of_a_path_is_not_asked_for_a_folder_of_a_file() {
        struct Silent;
        impl Resolve for Silent {
            fn system(&self) -> System {
                System::Linux
            }

            fn resolve(&self, folder: &Folder) -> Resolution {
                panic!("{folder:?} is asked for: {NAMED}");
            }
        }
        let said = Silent.resolve_named(&folder("/srv/shop"), &folder("/srv"));
        assert_eq!(said, Resolution::default(), "{NAMED}");
    }

    /// A folder below WSL may be one of a drive, which the file system then asks for there. Its way on the
    /// drive is walked too.
    #[test]
    fn a_folder_that_is_met_behind_the_one_named_is_walked_too() {
        struct Behind(Counted, &'static str);
        impl Resolve for Behind {
            fn system(&self) -> System {
                self.0.system()
            }

            fn resolve(&self, folder: &Folder) -> Resolution {
                self.0.resolve(folder)
            }

            fn resolve_where(&self, named: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
                let behind = folder(self.1);
                self.resolve(if may(&behind) { &behind } else { named })
            }

            fn stands(&self, path: &str) -> Stands {
                self.0.stands(path)
            }
        }
        let links = [
            (r"C:\src\away", r"\\cedar\work"),
            (r"C:\src\near", r"D:\near"),
        ];
        let named = r"\\wsl.localhost\one\mnt\c\src\shop";
        for (behind, found) in [
            (r"C:\src\shop", r"C:\src\shop"),
            (r"C:\src\near\shop", r"C:\src\near\shop"),
            (r"C:\src\away\shop", named),
            (r"C:\src\shop ", named),
            (r"\\cedar\work\shop", named),
        ] {
            let files = Behind(Counted::new(System::Windows, &links), behind);
            let said = files.resolve_named(&folder(named), &folder(r"C:\src"));
            assert_eq!(said.resolved, Some(folder(found)), "{behind}: {NAMED}");
            let asked = files.0.asked.lock().expect("the asked");
            assert!(
                !asked.iter().any(|path| path.contains("cedar")),
                "{asked:?}: {NAMED}"
            );
        }
    }

    /// The short name that Windows gives a folder tells nothing of its long one. Where that is a name that
    /// Windows reads in two ways, whoever asks for the folder again may be led to another.
    #[test]
    fn a_folder_that_resolves_to_a_name_of_two_ways_is_said_as_one_that_does_not_resolve() {
        struct Long(&'static str);
        impl Resolve for Long {
            fn system(&self) -> System {
                System::Windows
            }

            fn resolve(&self, _folder: &Folder) -> Resolution {
                Resolution {
                    resolved: Some(folder(self.0)),
                    checkout: Some(folder(self.0)),
                    ..Resolution::default()
                }
            }

            fn stands(&self, _path: &str) -> Stands {
                Stands::Folder
            }
        }
        let (short, beside) = (folder(r"C:\src\SHOPFR~1"), folder(r"C:\src"));
        let long = Long(r"C:\src\shopfront");
        let said = long.resolve_named(&short, &beside);
        assert_eq!(said.resolved, Some(folder(long.0)), "{NAMED}");
        for long in [r"C:\src\shopfront ", r"C:\src\shopfront..\app"] {
            let said = Long(long).resolve_named(&short, &beside);
            assert_eq!(said, Resolution::default(), "{long}: {NAMED}");
        }
    }

    /// Each folder that a file names: the system, the folder of the file, the folder that it names, and
    /// the one that is resolved, or none where nothing may be asked beyond this node.
    const CASES: &[(System, &str, &str, Option<&str>)] = &[
        (
            System::Windows,
            r"C:\src\shop",
            "c:/src/other/",
            Some(r"C:\src\other"),
        ),
        (
            System::Windows,
            r"C:\src\shop",
            r"C:\src\near",
            Some(r"D:\near"),
        ),
        (
            System::Windows,
            r"C:\src\shop",
            r"\\wsl$\one\srv",
            Some(r"\\wsl.localhost\one\srv"),
        ),
        (System::Windows, r"C:\src\shop", r"\\cedar\work\shop", None),
        (System::Windows, r"C:\src\shop", "//cedar/work/shop", None),
        (
            System::Windows,
            r"C:\src\shop",
            r"\\?\UNC\cedar\work\shop",
            None,
        ),
        (System::Windows, r"C:\src\shop", r"C:\src\away\shop", None),
        (System::Windows, r"C:\src\shop", "shop", None),
        (
            System::Windows,
            r"\\cedar\work\shop",
            r"\\cedar\work\other",
            Some(r"\\cedar\work\other"),
        ),
        (
            System::Windows,
            r"\\cedar\work\shop",
            r"C:\src\away\shop",
            Some(r"\\cedar\work\main\shop"),
        ),
        (
            System::Windows,
            r"\\cedar\work\shop",
            r"\\birch\work\other",
            None,
        ),
        (
            System::Linux,
            "/srv/shop",
            "/srv/other/",
            Some("/srv/other"),
        ),
        (System::Linux, "/srv/shop", "/net/cedar/work", None),
        (System::Linux, "/srv/shop", "/srv/away/x", None),
        (
            System::MacOs,
            "/srv/shop",
            "/Network/Servers/cedar/work",
            None,
        ),
    ];

    fn links(system: System) -> &'static [(&'static str, &'static str)] {
        match system {
            System::Windows => &[
                (r"C:\src\near", r"\??\D:\near"),
                (r"C:\src\away", r"\\cedar\work\main"),
            ],
            System::MacOs | System::Linux => &[("/srv/away", "/net/cedar")],
        }
    }

    #[test]
    fn a_folder_that_a_file_names_is_asked_for_beside_the_file_alone() {
        for (system, beside, named, found) in CASES {
            let places = Counted::new(*system, links(*system));
            let said = places.resolve_named(&folder(named), &folder(beside));
            let resolved = said.resolved.as_ref().map(Folder::as_str);
            assert_eq!(resolved, *found, "{named} beside {beside}: {NAMED}");
            let beside = Spelling::of(*system, &folder(beside));
            for asked in places.asked.lock().expect("the asked").iter() {
                let asked = Spelling::of(*system, &folder(asked));
                assert!(
                    !asked.is_elsewhere(&beside),
                    "{asked:?} was asked for {named}: {NAMED}"
                );
            }
        }
    }

    /// The folder of a session that a transcript reports is recorded with what the file system says of
    /// it, where it may be asked for beside the transcript, and by its spelling alone otherwise. A running
    /// session has its folder asked for wherever it lies.
    #[test]
    fn the_folder_of_a_session_out_of_a_transcript_is_asked_for_beside_the_transcript() {
        let node: NodeId = "0199a000-0000-7000-8000-000000000007"
            .parse()
            .expect("an id");
        let harness: HarnessName = "claude-code".parse().expect("a name");
        let harness_id = ExternalId::from_reported("s1").expect("an id");
        for (system, file, named, found) in CASES {
            let seen = Seen {
                session: SessionId::derived(&harness, None, &harness_id),
                harness_id: harness_id.clone(),
                folder: Some((folder(named), folder(named).workspace(node))),
            };
            let places = Counted::new(*system, links(*system));
            let file = folder(file);
            let told = Beside {
                places: &places,
                file: &file,
            };
            let record = recorded(&seen, &told).expect("a record");
            assert_eq!(record.folder, folder(named));
            let resolved = record.resolved.as_ref().map(Folder::as_str);
            assert_eq!(resolved, *found, "{named} beside {file:?}: {NAMED}");

            let places = Counted::new(*system, links(*system));
            let record = recorded(&seen, &places).expect("a record");
            assert_eq!(record.resolved, Some(folder(named)), "{named}");
            assert_eq!(*places.asked.lock().expect("the asked"), [*named]);
        }
    }
}
