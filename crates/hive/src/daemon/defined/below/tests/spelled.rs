//! The folder of a session as a harness may spell it on this system, over real folders.

use hive_registry::file::Disk as FilesOnDisk;
use hive_store::ingest::places::Disk;

use super::*;
use crate::daemon::defined::kept::tests::{SHOP, World};

/// The spellings of `at`, a canonical folder. This system may take one of another case as another folder.
fn spellings(at: &Path) -> Vec<String> {
    let text = at.to_str().expect("a text");
    let plain = text.strip_prefix(r"\\?\").unwrap_or(text);
    let mut all = vec![
        text.to_owned(),
        plain.to_owned(),
        format!("{plain}/"),
        plain.to_uppercase(),
        plain.to_lowercase(),
    ];
    if cfg!(windows) {
        let slashes = plain.replace('\\', "/");
        let (drive, below) = slashes.split_once(":/").expect("it lies on a drive");
        all.extend([
            format!("/{}/{below}", drive.to_lowercase()),
            format!(r"\\?\{}", plain.to_uppercase()),
            slashes,
        ]);
    }
    all
}

/// A session in a worktree is filed by the picture as by the disk, however the harness spells its folder, and brings the same
/// checkouts. By a path that the system does not take as it is, as `/c/work` of Git Bash, neither of them finds one.
#[test]
fn a_session_is_filed_alike_by_each_spelling_of_its_folder() {
    let mut met = 0;
    for n in 0.. {
        // Each is the first session of its node.
        let world = World::new("spelled");
        let shop = world.declare("Shop", (SHOP, "shop"), None);
        let tree = world.worktree_of(&shop, "Tree", (SHOP, "shop"), None);
        world.write("Tree/Src/a", "a");
        let own = FilesOnDisk.canonical(&tree.join("Src"));
        let mut all = spellings(&own.expect("the folder of the session"));
        let count = all.len();
        if n == count {
            let by_no_name_of_the_system = usize::from(cfg!(windows));
            let all_or_three = if cfg!(windows) { count } else { 3 };
            assert!(met >= all_or_three - by_no_name_of_the_system, "{met}");
            return;
        }
        let spelled = all.swap_remove(n);
        let mut daemons = [world.start_on_disk().0, world.start_on_disk().0];
        for daemon in &mut daemons {
            world.scan(daemon);
        }
        let person = Person {
            homes: vec![world.hive()],
            whose: daemons[1].whose(),
        };
        let disk = (Arc::new(FilesOnDisk) as _, Arc::new(Disk) as _);
        let picture = over(disk, person, &world.clock);
        let by_disk = daemons[0].checkouts(None);
        let by_picture = daemons[1].checkouts_by(None, &picture);
        let of = hook(&spelled);
        let began = picture.now();
        picture.look_all_over(&of, picture_waits());
        let known = || by_picture.is_known(&of, Some(began));
        picture.until((began, picture_waits()), known);
        let given = by_picture.known_below(&of, Some(began));
        let given = given.unwrap_or_else(|not| panic!("{spelled}: {not:?}: {RULES}"));
        let as_ever = by_disk.below(of.folder());
        let resolved = Disk.resolve(of.folder()).resolved;
        let at = resolved.as_ref().unwrap_or(of.folder());
        let above = Spelling::of(System::here(), at).ancestors();
        let [own, disk] = [&given, &as_ever].map(|below| {
            let below = below.as_ref()?;
            above
                .iter()
                .find_map(|above| below.declared(ids().node, above))
        });
        assert_eq!(own, disk, "{spelled}: {RULES}");
        if FilesOnDisk.canonical(Path::new(&spelled)).is_ok() {
            assert_eq!(own, Some(id(SHOP)), "{spelled}: {RULES}");
            met += 1;
        }
        let [disk, own] = daemons.each_ref().map(|daemon| {
            let snapshot = daemon.current();
            snapshot.roots().iter().cloned().collect::<BTreeSet<_>>()
        });
        assert_eq!(own, disk, "{spelled}: {RULES}");
    }
}
