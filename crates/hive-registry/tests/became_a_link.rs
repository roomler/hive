//! A checkout that is a root already and whose folder is a link by now (`hive_registry::file`, The
//! way to a checkout). A repository holds the folders of the checkouts inside of it, so a pull can
//! put a link in the place of one. The scans go on, and nothing is asked of where that link leads.
//! A link that the person made is followed as ever.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Files, Item, Root, Stamp, Standing};
use hive_registry::kinds;
use hive_registry::problem::Problem;
use hive_registry::registry::{ReadCheckout, Registry};
use hive_registry::version::VERIFY_EVERY;
use hive_testkit::runner::home::Home;

/// Where the rule is stated.
const RULE: &str = "The way to a checkout, in crates/hive-registry/src/file/way.rs";

/// The id of the project `N`.
const ID: &str = "019a3c00-0000-7000-8000-00000000000N";

/// The kinds of links to a folder that a system has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Made {
    /// A symbolic link.
    Symbolic,
    /// A junction of Windows.
    Junction,
}

/// Makes a link to a folder, and says whether the node lets the test make one of this kind: Windows
/// lets a person make a symbolic link who holds the right to, and has junctions, which no other
/// system has.
fn link_folder(kind: Made, target: &Path, link: &Path) -> bool {
    match kind {
        #[cfg(unix)]
        Made::Symbolic => std::os::unix::fs::symlink(target, link)
            .map(|()| true)
            .unwrap_or_else(|error| panic!("{error}")),
        #[cfg(windows)]
        Made::Symbolic => std::os::windows::fs::symlink_dir(target, link).is_ok(),
        Made::Junction if cfg!(windows) => {
            // `mklink` reads a `/` as the start of a switch, so each path is written from its parts.
            let [link, target] = [link, target].map(|path| path.components().collect::<PathBuf>());
            let mut made = std::process::Command::new("cmd");
            made.args(["/C", "mklink", "/J"]).arg(&link).arg(&target);
            let made = made.output().unwrap_or_else(|error| panic!("{error}"));
            assert!(made.status.success(), "a junction is made: {made:?}");
            true
        }
        Made::Junction => false,
    }
}

/// Takes a link away, and nothing of where it leads.
fn unlink(link: &Path) {
    let gone = if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    };
    gone.unwrap_or_else(|error| panic!("{error}"));
}

/// Writes a file, with the folders above it.
fn write(file: &Path, text: &str) {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
    }
    std::fs::write(file, text).unwrap_or_else(|error| panic!("{error}"));
}

/// Writes the project file of the checkout `at`.
fn declares(at: &Path, number: usize) {
    let id = ID.replace('N', &number.to_string());
    let text = format!("id = \"{id}\"\nname = \"shop-{number}\"\n");
    write(&at.join(".hive").join("project.toml"), &text);
}

/// The disk, with each path of which something is asked that the system can answer only by
/// following it to its end, or by going through it to a name below.
#[derive(Default)]
struct Followed {
    asked: Mutex<Vec<PathBuf>>,
    /// A folder of which the system gives no answer.
    silent: Mutex<Option<PathBuf>>,
}

impl Followed {
    fn note(&self, path: &Path) {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(path.to_owned());
    }

    /// Notes the folder above, for a question about the name itself.
    fn note_above(&self, path: &Path) {
        self.note(path.parent().unwrap_or(path));
    }

    /// What was asked since this was asked last that goes through `link`.
    fn through(&self, link: &Path) -> Vec<PathBuf> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let mut asked = std::mem::take(&mut *asked);
        asked.retain(|path| path.starts_with(link));
        asked
    }
}

impl Files for Followed {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.note(folder);
        Disk.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.note(file);
        Disk.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.note(file);
        Disk.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.note(path);
        Disk.canonical(path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.note(folder);
        Disk.entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.note_above(path);
        let silent = self.silent.lock().unwrap_or_else(PoisonError::into_inner);
        if silent.as_deref() == Some(path) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Disk.standing(path)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.note_above(file);
        Disk.read_here(file)
    }
}

/// A folder of a test as the system resolves it, as the daemon gives each checkout.
fn canonical(folder: &Path) -> PathBuf {
    let found = Disk.canonical(folder);
    found.unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
}

/// The checkouts that a registry holds as roots.
fn checkouts(registry: &Registry) -> Vec<PathBuf> {
    let snapshot = registry.current();
    let roots = snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(checkout) => Some(checkout.clone()),
        _ => None,
    });
    roots.collect()
}

fn locked(registry: &Mutex<Registry>) -> std::sync::MutexGuard<'_, Registry> {
    registry.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The kinds of links that this system has.
fn kinds_of_links() -> &'static [Made] {
    if cfg!(windows) {
        &[Made::Symbolic, Made::Junction]
    } else {
        &[Made::Symbolic]
    }
}

/// A folder of its own with a home, a repository `shop` that holds the checkout `web` at `at`, and
/// a folder `elsewhere` that a link leads to, which holds a checkout itself and one named `web`.
struct World {
    _home: Home,
    top: PathBuf,
    shop: PathBuf,
    web: PathBuf,
    elsewhere: PathBuf,
    files: Followed,
    registry: Registry,
}

impl World {
    fn new(at: &str) -> Self {
        let home = Home::new("became-a-link").unwrap_or_else(|error| panic!("{error}"));
        let top = canonical(home.folder());
        let (shop, elsewhere) = (top.join("shop"), top.join("elsewhere"));
        let web = below(&shop, at);
        folder(&shop.join(".git"));
        declares(&shop, 1);
        declares(&web, 2);
        declares(&elsewhere, 3);
        declares(&elsewhere.join("web"), 4);
        let files = Followed::default();
        let mut registry = Registry::new(kinds::every(), &top.join("me").join(".hive"));
        registry.load(&files, Timestamp::MIN);
        Self {
            _home: home,
            top,
            shop,
            web,
            elsewhere,
            files,
            registry,
        }
    }

    /// The same with the repository and its checkout as roots.
    fn with_both(at: &str) -> Self {
        let mut world = Self::new(at);
        for checkout in [world.shop.clone(), world.web.clone()] {
            world.registry.add_repository(&checkout, &world.files);
        }
        let both = [world.shop.clone(), world.web.clone()];
        assert_eq!(checkouts(&world.registry), both);
        world
    }

    /// Moves the folder `at` away and puts a link to `elsewhere` in its place, as a pull does.
    /// `None` where the node lets the test make no link of this kind.
    fn pull(&self, at: &Path, kind: Made) -> Option<()> {
        std::fs::rename(at, self.top.join("before")).unwrap_or_else(|error| panic!("{error}"));
        let made = link_folder(kind, &self.elsewhere, at);
        if !made {
            println!("this node lets the test make no link of the kind {kind:?}");
            assert!(
                std::env::var_os("CI").is_none(),
                "a node of CI makes a link of each kind: {kind:?}"
            );
        }
        self.files.through(at);
        made.then_some(())
    }

    /// Puts the folder back in the place of the link.
    fn put_back(&self, at: &Path) {
        unlink(at);
        std::fs::rename(self.top.join("before"), at).unwrap_or_else(|error| panic!("{error}"));
    }

    fn scan(&mut self) -> bool {
        (self.registry.scan(&self.files, Timestamp::MIN)).is_some()
    }

    fn problems(&self) -> Vec<Problem> {
        self.registry.current().problems().to_vec()
    }
}

/// The folder of this path below another one.
fn below(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_owned(), |at, name| at.join(name))
}

/// Makes a folder, with those above it.
fn folder(at: &Path) {
    std::fs::create_dir_all(at).unwrap_or_else(|error| panic!("{error}"));
}

/// A kind of link that every node lets a test make.
const ANY: Made = if cfg!(windows) {
    Made::Junction
} else {
    Made::Symbolic
};

/// A checkout inside a repository, and one two folders below its top, are roots. A pull puts a link
/// in the place of the folder, or of the one above it. No scan after that asks for anything behind
/// the link, and the checkout is a root again once its folder is back.
#[test]
fn no_scan_follows_a_link_that_a_repository_put_in_the_place_of_a_checkout() {
    for (at, linked) in [
        ("web", "web"),
        ("apps/web", "apps/web"),
        ("apps/web", "apps"),
    ] {
        for kind in kinds_of_links() {
            let mut world = World::with_both(at);
            let read = world.registry.current().files();
            let link = below(&world.shop, linked);
            if world.pull(&link, *kind).is_none() {
                continue;
            }
            for scan in 0..=VERIFY_EVERY {
                assert_eq!(world.scan(), scan == 0, "{at}, {linked}, {kind:?}: {RULE}");
                assert_eq!(
                    world.files.through(&link),
                    Vec::<PathBuf>::new(),
                    "{at}, {linked} is a link ({kind:?}), scan {scan}: {RULE}"
                );
            }
            let shop = [world.shop.clone()];
            assert_eq!(
                checkouts(&world.registry),
                shop,
                "{linked}, {kind:?}: {RULE}"
            );
            assert_eq!(world.registry.repositories(), shop, "{RULE}");
            assert_eq!(world.registry.current().files(), read - 1, "{RULE}");

            world.put_back(&link);
            assert!(world.scan(), "{RULE}");
            let both = [world.shop.clone(), world.web.clone()];
            assert_eq!(checkouts(&world.registry), both, "{RULE}");
            assert_eq!(world.registry.repositories(), both, "{RULE}");
            assert_eq!(world.registry.current().files(), read, "{RULE}");
        }
    }
}

/// The system gives no answer for the folder above a checkout, as on a share that is away. The
/// checkout stays a root with what its files gave, and nothing is asked of it until there is an
/// answer.
#[test]
fn a_checkout_of_which_nobody_knows_stays_a_root_and_is_asked_for_nothing() {
    let mut world = World::with_both("web");
    let read = world.registry.current().files();
    let both = [world.shop.clone(), world.web.clone()];
    *(world.files.silent.lock()).unwrap_or_else(PoisonError::into_inner) = Some(world.shop.clone());
    world.files.through(&world.top);
    for _ in 0..=VERIFY_EVERY {
        world.scan();
        assert_eq!(checkouts(&world.registry), both, "{RULE}");
        assert_eq!(world.registry.current().files(), read, "{RULE}");
        assert_eq!(
            world.files.through(&world.shop),
            Vec::<PathBuf>::new(),
            "{RULE}"
        );
    }
}

/// The same after a link of the repository stood there. The checkout is no root before somebody
/// knows what is there now.
#[test]
fn a_checkout_behind_a_link_of_which_nobody_knows_any_more_stays_none() {
    let mut world = World::with_both("web");
    let web = world.web.clone();
    world.pull(&web, ANY).unwrap_or_else(|| panic!("a link"));
    world.scan();
    let shop = [world.shop.clone()];
    assert_eq!(checkouts(&world.registry), shop, "{RULE}");
    let silent = |world: &World, folder: Option<PathBuf>| {
        *(world.files.silent.lock()).unwrap_or_else(PoisonError::into_inner) = folder;
    };
    silent(&world, Some(world.shop.clone()));
    world.files.through(&world.top);
    for _ in 0..=VERIFY_EVERY {
        world.scan();
        assert_eq!(checkouts(&world.registry), shop, "{RULE}");
        assert_eq!(world.registry.repositories(), shop, "{RULE}");
        let asked = world.files.through(&world.shop);
        assert_eq!(asked, Vec::<PathBuf>::new(), "{RULE}");
    }
    silent(&world, None);
    world.put_back(&web);
    world.scan();
    let both = [world.shop.clone(), world.web.clone()];
    assert_eq!(checkouts(&world.registry), both, "{RULE}");
}

/// The folders above many checkouts are walked at each scan, and each is asked for once.
#[test]
fn a_scan_asks_as_much_for_the_folders_above_many_checkouts_as_above_two() {
    let asked = |count: usize| {
        let mut world = World::with_both("web");
        for n in 0..count {
            let one = world.shop.join(format!("app-{n}"));
            declares(&one, 6);
            world.registry.add_repository(&one, &world.files);
        }
        world.scan();
        world.files.through(&world.top);
        world.scan();
        // The question what stands at `shop` is one about a name in the folder above.
        let asked = world.files.through(&world.top);
        asked.iter().filter(|path| **path == world.top).count()
    };
    assert_eq!(asked(0), asked(7), "{RULE}");
}

/// A session starts in a checkout whose folder became a link in that moment: it is no root, and
/// nothing is asked behind the link. It starts there again once the folder is back, before a scan:
/// the checkout is a root then, and its files are there once.
#[test]
fn a_checkout_that_is_added_behind_a_link_is_a_root_once_its_folder_is_there() {
    let world = World::new("web");
    let read = world.registry.current().files();
    world
        .pull(&world.web, ANY)
        .unwrap_or_else(|| panic!("a link"));
    let registry = Mutex::new(world.registry);
    let add = || Registry::add_repository_shared(&registry, &world.web, &world.files);
    for _ in 0..2 {
        let added = add();
        assert!(!added.new, "{RULE}");
        assert_eq!(added.snapshot.files(), read, "{RULE}");
        assert_eq!(locked(&registry).repositories(), Vec::<PathBuf>::new());
        assert_eq!(
            world.files.through(&world.web),
            Vec::<PathBuf>::new(),
            "{RULE}"
        );
    }

    unlink(&world.web);
    declares(&world.web, 2);
    for new in [true, false] {
        let added = add();
        assert_eq!(added.new, new, "{RULE}");
        assert_eq!(added.snapshot.files(), read + 1, "{RULE}");
        let is_root = std::slice::from_ref(&world.web);
        assert_eq!(locked(&registry).repositories(), is_root);
    }
    let changed = Registry::scan_shared(&registry, &world.files, Timestamp::MIN);
    assert!(changed.is_none(), "{RULE}: {changed:?}");
}

/// The folder is back and a session starts there. A scan makes the checkout a root while the
/// session's own reading of it goes on, which then adds nothing.
#[test]
fn a_checkout_that_a_scan_brings_back_while_it_is_read_has_its_files_once() {
    let mut world = World::with_both("web");
    let read = world.registry.current().files();
    world
        .pull(&world.web, ANY)
        .unwrap_or_else(|| panic!("a link"));
    world.scan();
    world.put_back(&world.web);
    let registry = Mutex::new(world.registry);
    let reading = Registry::read_repository(&registry, &world.web, &world.files);
    let ReadCheckout::New(reading) = reading else {
        panic!("it is no root yet: {reading:?}")
    };
    Registry::scan_shared(&registry, &world.files, Timestamp::MIN);
    let added = Registry::add_read(&registry, vec![*reading], &world.files);
    let [added] = added.as_slice() else {
        panic!("one checkout was read: {added:?}")
    };
    assert!(!added.new, "{RULE}");
    assert_eq!(added.snapshot.files(), read, "{RULE}");
    assert_eq!(locked(&registry).repositories(), [world.shop, world.web]);
}

/// A checkout is added by the way to it, in either way in which one is added: nothing is asked
/// behind a link of a repository, and what it leads to is no root.
#[test]
fn a_checkout_is_added_by_the_way_to_it() {
    for shared in [false, true] {
        let mut world = World::new("web");
        world
            .pull(&world.web, ANY)
            .unwrap_or_else(|| panic!("a link"));
        world.registry = adds(world.registry, &world.web, &world.files, shared);
        let asked = world.files.through(&world.web);
        assert_eq!(asked, Vec::<PathBuf>::new(), "{shared}: {RULE}");
        assert_eq!(world.registry.repositories(), Vec::<PathBuf>::new());
    }
}

/// Adds a checkout to a registry, with its lock let go while the files are read or without one.
fn adds(mut registry: Registry, checkout: &Path, files: &dyn Files, shared: bool) -> Registry {
    if !shared {
        registry.add_repository(checkout, files);
        return registry;
    }
    let registry = Mutex::new(registry);
    Registry::add_repository_shared(&registry, checkout, files);
    registry
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A checkout is a root by the name of a link of the person, whose folder becomes a repository
/// then. The link is one of it from there on, so a session that starts in the checkout itself makes
/// that one a root.
#[test]
fn a_root_behind_a_link_is_not_the_checkout_to_which_it_leads() {
    for shared in [false, true] {
        let mut world = World::new("web");
        let named = world.top.join("named");
        assert!(link_folder(ANY, &world.elsewhere, &named));
        world.registry = adds(world.registry, &named, &world.files, shared);
        assert_eq!(world.registry.repositories(), std::slice::from_ref(&named));
        folder(&world.top.join(".git"));
        world.registry = adds(world.registry, &world.elsewhere, &world.files, shared);
        world.scan();
        let is_root = std::slice::from_ref(&world.elsewhere);
        assert_eq!(world.registry.repositories(), is_root, "{shared}: {RULE}");
        assert_eq!(checkouts(&world.registry), is_root, "{shared}: {RULE}");
    }
}

/// A checkout that comes back keeps its place in the order of the roots, and is one root.
#[test]
fn a_checkout_that_is_added_again_keeps_its_place() {
    for shared in [false, true] {
        let mut world = World::with_both("web");
        world
            .pull(&world.web, ANY)
            .unwrap_or_else(|| panic!("a link"));
        world.scan();
        world.registry = adds(world.registry, &world.elsewhere, &world.files, shared);
        world.put_back(&world.web);
        world.registry = adds(world.registry, &world.web, &world.files, shared);
        let all = [&world.shop, &world.web, &world.elsewhere].map(Clone::clone);
        assert_eq!(world.registry.repositories(), all, "{shared}: {RULE}");
    }
}

/// Makes the empty folder a mount point of a volume that no node has, as Windows keeps one whose
/// volume is away. `mklink` takes no such volume.
#[cfg(windows)]
fn mount_what_is_away(at: &Path, below: &str, scripts: &Path) {
    const MOUNT: &str = r#"param([string]$Folder, [string]$Text)
Add-Type -TypeDefinition @"
using System; using System.ComponentModel; using System.IO; using System.Runtime.InteropServices;
using System.Text; using Microsoft.Win32.SafeHandles;
public static class Mount {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  static extern SafeFileHandle CreateFileW(string n, uint a, uint s, IntPtr p, uint d, uint f, IntPtr t);
  [DllImport("kernel32.dll", SetLastError=true)]
  static extern bool DeviceIoControl(SafeFileHandle h, uint c, byte[] i, int n, IntPtr o, int m, out int r, IntPtr v);
  public static void Set(string folder, string text) {
    byte[] name = Encoding.Unicode.GetBytes(text);
    var bytes = new MemoryStream(); var to = new BinaryWriter(bytes);
    to.Write(0xA0000003u); to.Write((ushort)(name.Length + 12)); to.Write((ushort)0);
    to.Write((ushort)0); to.Write((ushort)name.Length); to.Write((ushort)(name.Length + 2)); to.Write((ushort)0);
    to.Write(name); to.Write(0); to.Flush();
    using (var h = CreateFileW(folder, 0x40000000u, 7, IntPtr.Zero, 3, 0x02200000u, IntPtr.Zero)) {
      int r; var all = bytes.ToArray();
      if (h.IsInvalid || !DeviceIoControl(h, 0x000900A4u, all, all.Length, IntPtr.Zero, 0, out r, IntPtr.Zero))
        throw new Win32Exception(Marshal.GetLastWin32Error());
    }
  }
}
"@
[Mount]::Set($Folder, $Text)
"#;
    // The shell takes no path of the long form.
    let plain = |path: &Path| path.to_string_lossy().replace(r"\\?\", "");
    folder(at);
    let script = scripts.join("mount.ps1");
    write(&script, MOUNT);
    let away = format!(r"\??\Volume{{00000000-0000-0000-0000-000000000000}}\{below}");
    let mut shell = std::process::Command::new("powershell");
    shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
    let made = (shell.arg(plain(&script)).arg(plain(at)).arg(away).output())
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(made.status.success(), "a mount point is made: {made:?}");
}

/// A checkout lies on a volume that is mounted in a folder, or behind a link of the person to a
/// folder of a volume, and the volume is taken away. Nobody knows what stands there, so the
/// checkout keeps its files, and the reason is said.
#[cfg(windows)]
#[test]
fn a_checkout_on_a_volume_that_is_away_keeps_its_files() {
    for (below_the_volume, path) in [("", "app"), ("", "dev/app"), ("work", "app"), ("", "")] {
        let mut world = World::new("web");
        let drive = world.top.join("drive");
        let app = match path {
            "" => drive.clone(),
            path => below(&drive, path),
        };
        declares(&app, 6);
        world.registry.add_repository(&app, &world.files);
        let read = world.registry.current().files();
        let moved = world.top.join("moved");
        std::fs::rename(&drive, &moved).unwrap_or_else(|error| panic!("{error}"));
        mount_what_is_away(&drive, below_the_volume, &world.top);
        for _ in 0..=VERIFY_EVERY {
            world.scan();
            let is_root = std::slice::from_ref(&app);
            assert_eq!(world.registry.repositories(), is_root, "{path}: {RULE}");
            let now = world.registry.current().files();
            assert_eq!(now, read, "{below_the_volume}, {path}: {RULE}");
            assert_eq!(world.problems().len(), 1, "{path}: {:?}", world.problems());
        }
        std::fs::remove_dir(&drive).unwrap_or_else(|error| panic!("{error}"));
        std::fs::rename(&moved, &drive).unwrap_or_else(|error| panic!("{error}"));
        world.scan();
        assert_eq!(world.registry.current().files(), read, "{path}: {RULE}");
        assert_eq!(world.problems(), [], "{path}: {RULE}");
    }
}

/// The disk, on which something happens while a scan lists its first folder: the ways to the
/// checkouts are walked then.
struct Meanwhile<'a> {
    files: &'a Followed,
    then: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl<'a> Meanwhile<'a> {
    fn new(files: &'a Followed, then: impl FnOnce() + Send + 'a) -> Self {
        Self {
            files,
            then: Mutex::new(Some(Box::new(then))),
        }
    }

    fn happens(&self) {
        let then = self.then.lock().unwrap_or_else(PoisonError::into_inner);
        let then = { then }.take();
        if let Some(then) = then {
            then();
        }
    }
}

impl Files for Meanwhile<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.happens();
        self.files.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.files.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.files.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.files.canonical(path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.happens();
        self.files.entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.files.standing(path)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.files.read_here(file)
    }
}

/// A scan sees the link and is dropped, since a checkout was added while it read. The checkout is
/// what the snapshot that stands says: a root with its files until the next scan, and none until
/// then where its folder came back.
#[test]
fn a_dropped_scan_leaves_the_roots_that_the_snapshot_has() {
    let world = World::with_both("web");
    let read = world.registry.current().files();
    world
        .pull(&world.web, ANY)
        .unwrap_or_else(|| panic!("a link"));
    let registry = Mutex::new(world.registry);
    let meanwhile = Meanwhile::new(&world.files, || {
        Registry::add_repository_shared(&registry, &world.elsewhere, &world.files);
    });
    let dropped = Registry::scan_shared(&registry, &meanwhile, Timestamp::MIN);
    assert!(dropped.is_none());
    let all = [&world.shop, &world.web, &world.elsewhere].map(Clone::clone);
    assert_eq!(locked(&registry).repositories(), all, "{RULE}");
    assert_eq!(locked(&registry).current().files(), read + 1);

    Registry::scan_shared(&registry, &world.files, Timestamp::MIN);
    let of = [world.shop.clone(), world.elsewhere.clone()];
    assert_eq!(locked(&registry).repositories(), of, "{RULE}");
    assert_eq!(locked(&registry).current().files(), read, "{RULE}");

    // The folder is back, and the scan that sees it is dropped as well.
    unlink(&world.web);
    declares(&world.web, 2);
    let another = world.top.join("another");
    declares(&another, 6);
    let meanwhile = Meanwhile::new(&world.files, || {
        Registry::add_repository_shared(&registry, &another, &world.files);
    });
    let dropped = Registry::scan_shared(&registry, &meanwhile, Timestamp::MIN);
    assert!(dropped.is_none());
    let of = [&world.shop, &world.elsewhere, &another].map(Clone::clone);
    assert_eq!(locked(&registry).repositories(), of, "{RULE}");
    Registry::scan_shared(&registry, &world.files, Timestamp::MIN);
    let all = [&world.shop, &world.web, &world.elsewhere, &another].map(Clone::clone);
    assert_eq!(locked(&registry).repositories(), all, "{RULE}");
}

/// A scan sees the link. Before it ends the folder is back, and a session makes the checkout a root
/// again. It is one in the snapshot and among the repositories, whichever ends last.
#[test]
fn a_checkout_that_a_session_brings_back_while_a_scan_goes_on_is_a_root() {
    let mut world = World::with_both("web");
    world
        .pull(&world.web, ANY)
        .unwrap_or_else(|| panic!("a link"));
    world.scan();
    let (before, registry) = (world.top.join("before"), Mutex::new(world.registry));
    let meanwhile = Meanwhile::new(&world.files, || {
        unlink(&world.web);
        std::fs::rename(&before, &world.web).unwrap_or_else(|error| panic!("{error}"));
        let added = Registry::add_repository_shared(&registry, &world.web, &world.files);
        assert!(added.new, "{RULE}");
    });
    Registry::scan_shared(&registry, &meanwhile, Timestamp::MIN);
    let both = [world.shop.clone(), world.web.clone()];
    assert_eq!(locked(&registry).repositories(), both, "{RULE}");
    assert_eq!(checkouts(&locked(&registry)), both, "{RULE}");
}

/// A pull takes the folder away first and puts the link there after. The way was walked between the
/// two: nothing is asked where nothing stood, so nothing goes through the link, at a scan that
/// reads everything again as well.
#[test]
fn nothing_is_asked_where_the_link_comes_after_the_folder_went() {
    for scans in [0, VERIFY_EVERY - 1] {
        let mut world = World::with_both("web");
        for _ in 0..scans {
            world.scan();
        }
        let before = world.top.join("before");
        std::fs::rename(&world.web, before).unwrap_or_else(|error| panic!("{error}"));
        let registry = Mutex::new(world.registry);
        let meanwhile = Meanwhile::new(&world.files, || {
            assert!(link_folder(ANY, &world.elsewhere, &world.web));
            world.files.through(&world.top);
        });
        Registry::scan_shared(&registry, &meanwhile, Timestamp::MIN);
        let asked = world.files.through(&world.web);
        assert_eq!(asked, Vec::<PathBuf>::new(), "after {scans} scans: {RULE}");
    }
}

/// The file of a worktree inside of another repository gives way to the one of its main checkout.
/// It is a worktree still where a link was in its place meanwhile, and its folder comes back
/// without its `.git`, whether a scan or a session finds it first.
#[test]
fn a_worktree_is_one_still_after_a_link_was_in_its_place() {
    for scans in [true, false] {
        a_worktree_comes_back(scans);
    }
}

fn a_worktree_comes_back(scans: bool) {
    let mut world = World::with_both("web");
    let (main, tree) = (world.top.join("main"), world.shop.join("tree"));
    folder(&main.join(".git"));
    declares(&main, 5);
    let says_another_name = || {
        let id = ID.replace('N', "5");
        let text = format!("id = \"{id}\"\nname = \"another\"\n");
        write(&tree.join(".hive").join("project.toml"), &text);
    };
    says_another_name();
    let of = main.join(".git").join("worktrees").join("tree");
    write(&tree.join(".git"), &format!("gitdir: {}\n", of.display()));
    for checkout in [&main, &tree] {
        world.registry.add_repository(checkout, &world.files);
    }
    let gives_way = world.problems();
    let [said] = gives_way.as_slice() else {
        panic!("one problem: {gives_way:?}")
    };
    assert!(said.message.contains("main checkout of this worktree"));

    world.pull(&tree, ANY).unwrap_or_else(|| panic!("a link"));
    assert!(world.scan(), "{RULE}");
    assert!(!checkouts(&world.registry).contains(&tree), "{RULE}");
    unlink(&tree);
    says_another_name();
    if scans {
        assert!(world.scan(), "{RULE}");
    } else {
        world.registry.add_repository(&tree, &world.files);
    }
    assert!(checkouts(&world.registry).contains(&tree), "{RULE}");
    assert_eq!(world.problems(), gives_way, "{RULE}");
}

/// The person moved a folder with their checkouts and left a link in its place. A checkout that is
/// known by its old path is read through that link, scan after scan, also where they keep their own
/// folder as a repository.
#[test]
fn a_link_of_the_person_is_followed_as_ever() {
    for kind in kinds_of_links() {
        for dotfiles in [false, true] {
            let mut world = World::new("web");
            let me = world.top.join("me");
            if dotfiles {
                folder(&me.join(".git"));
            }
            let app = me.join("src").join("web");
            declares(&app, 6);
            world.registry.add_repository(&app, &world.files);
            assert_eq!(checkouts(&world.registry), std::slice::from_ref(&app));
            if world.pull(&me.join("src"), *kind).is_none() {
                continue;
            }
            let read = world.registry.current().files();
            for scan in 0..=VERIFY_EVERY {
                // The first scan finds the file of the checkout to which the link leads.
                assert_eq!(world.scan(), scan == 0, "{dotfiles}, {kind:?}, scan {scan}");
                assert_eq!(checkouts(&world.registry), std::slice::from_ref(&app));
                assert_eq!(world.registry.current().files(), read);
            }
        }
    }
}

/// A home that stands elsewhere does not tell whose folder is the person's, and whoever knows says so.
#[test]
fn the_folder_of_the_person_is_told_where_the_home_does_not_stand_in_it() {
    for told in [false, true] {
        let world = World::new("web");
        let me = world.top.join("me");
        folder(&me.join(".git"));
        let app = me.join("src").join("web");
        declares(&app, 6);
        let registry = Registry::new(kinds::every(), &world.top.join("home"));
        let mut registry = registry.of_the_person(told.then(|| me.clone()));
        registry.load(&world.files, Timestamp::MIN);
        registry.add_repository(&app, &world.files);
        world
            .pull(&me.join("src"), ANY)
            .unwrap_or_else(|| panic!("a link"));
        registry.scan(&world.files, Timestamp::MIN);
        assert_eq!(checkouts(&registry).len(), usize::from(told), "{RULE}");
    }
}
