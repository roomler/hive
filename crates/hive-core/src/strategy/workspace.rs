//! Generators of the workspace family: systems, folders and the records of workspaces.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::{every, id};
use crate::event::workspace::{Folder, Recorded, System};
use crate::id::WorkspaceId;

/// Any system.
pub fn system() -> impl Strategy<Value = System> {
    every()
}

/// Any folder: a folder as one of the three systems spells it, or now and then any text of up to
/// 40 characters without a zero byte, which a folder takes as well.
pub fn folder() -> impl Strategy<Value = Folder> {
    prop_oneof![
        3 => system().prop_flat_map(folder_of),
        1 => "[^\\u{0}]{1,40}".prop_map(|text| Folder::new(text).unwrap()),
    ]
}

/// The invented names that the folders of [`folder_of`] are made of: words of the scrubber of the
/// test kit, none of which is a folder of homes. A folder of a golden file is drawn from these, so
/// it names no owner of a home but the invented one, `dev`.
const NAMES: &[&str] = &[
    "alder", "birch", "cedar", "dune", "ember", "fern", "grove", "heath",
];

/// A folder as a system spells it, from invented names: in the home of the invented owner `dev`,
/// or on a drive of Windows, below `/Volumes` on macOS, and below `/srv` on Linux.
pub fn folder_of(system: System) -> impl Strategy<Value = Folder> {
    let names = proptest::collection::vec(proptest::sample::select(NAMES), 1..4);
    (names, "[C-F]", any::<bool>()).prop_map(move |(names, drive, home)| {
        let text = match (system, home) {
            (System::Windows, true) => format!("C:\\Users\\dev\\{}", names.join("\\")),
            (System::Windows, false) => format!("{drive}:\\{}", names.join("\\")),
            (System::MacOs, true) => format!("/Users/dev/{}", names.join("/")),
            (System::MacOs, false) => format!("/Volumes/{}", names.join("/")),
            (System::Linux, true) => format!("/home/dev/{}", names.join("/")),
            (System::Linux, false) => format!("/srv/{}", names.join("/")),
        };
        Folder::new(text).unwrap()
    })
}

/// The source of a mount on Linux: the device as `major:minor`, a space, and a folder on it.
fn mount() -> impl Strategy<Value = Folder> {
    let names = proptest::collection::vec(proptest::sample::select(NAMES), 0..4);
    (0..300_u32, 0..64_u32, names).prop_map(|(major, minor, names)| {
        Folder::new(format!("{major}:{minor} /{}", names.join("/"))).unwrap()
    })
}

/// The generator of the data of the workspace family. A record keeps the rules of its kind: a
/// source of a mount only on Linux with a resolved folder, and the checkout and the repository
/// together or neither.
pub(super) fn workspace_kinds() -> Vec<Generator> {
    let recorded = system().prop_flat_map(|system| {
        (
            id(WorkspaceId::new),
            folder_of(system),
            of(folder_of(system)),
            of(mount()),
            of((folder_of(system), folder_of(system))),
        )
            .prop_map(move |(workspace, folder, resolved, source, checkout)| {
                let source = source.filter(|_| system == System::Linux && resolved.is_some());
                let (checkout, repository) = checkout.unzip();
                Recorded {
                    workspace,
                    system,
                    folder,
                    resolved,
                    source,
                    checkout,
                    repository,
                }
            })
    });
    vec![kind(recorded)]
}
