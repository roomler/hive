//! Whether a path that a file names may be asked of the file system of the node. No I/O.
//!
//! A definition, the `.git` file of a worktree and its `commondir` hold paths, and whoever may write
//! to a repository writes them. A file system that is asked for a path contacts what the path names:
//! for a share it is another machine, for which the program then waits and at which the system signs
//! in for the person. So a path that came out of a file is judged by its text before anything is
//! asked, and one that fails is compared by its spelling alone, as a folder that does not resolve is.
//!
//! # The rule
//!
//! A path may be asked where it is absolute and lies on this node, or on the machine on which the
//! file lies that names it, since the program reads from there already ([`Spelling::may_be_asked`]).
//! Where it lies is read from its [`Spelling`]:
//!
//! | System | Lies on this node | Lies elsewhere |
//! |---|---|---|
//! | Windows | a drive, in every form that is spelled as one | a share, `\\server\share`, in every form that is spelled as one. A share is known by its server and its name, both whole |
//! | Windows | a distribution of WSL, `\\wsl.localhost\<distro>`, by the whole name of the server | every other path of a device, `\\?\...`, `\\.\...` and `\??\...`, and a path of a drive whose last name Windows reads as a device, as `NUL` or `COM1` |
//! | Windows | | a path with a name that Windows may read in two ways: one that ends in a blank or in two dots, whose end it leaves out at the end of a path and not in the middle, and one with a `:` |
//! | macOS, Linux, and below a distribution of WSL | every path that is not named beside | a folder below one of [`AUTOMOUNTED`], whose first name there is a machine that the system contacts when the folder is asked for |
//! | macOS, Linux, and below a distribution of WSL | | a path below one of the few folders that the kernel reads in a way of its own ([`OF_THE_KERNEL`]), as it may lead anywhere |
//!
//! On macOS and Linux each folder on the way counts, since the system asks for the names before a
//! `..` as well. On Windows a spelling holds no `..` on the way. Where a system may read two names as
//! one, as macOS does with two cases of a letter, they are one here.
//!
//! What is asked is the text of the spelling that was judged, and never the text of the file: the two
//! may be read in two ways, and only the one was judged.
//!
//! # What the text does not tell
//!
//! Each of these may be asked for, since its text is that of a folder of this node or of the share of the
//! file, and may still lead to another machine:
//!
//! - a link, also one of the system itself, as the name of the volume of the system under `/Volumes` of
//!   macOS; and a `..` behind a link, which climbs from where the link leads and not from where it
//!   stands;
//! - a drive to which the person mapped a share, and a folder where they mounted one, also below a
//!   distribution of WSL;
//! - a folder below which an automounter keeps machines by a map of the person's own;
//! - a folder of a share that its server hands on to another server;
//! - the server of WSL on a node that has no WSL, or not that distribution, where Windows may ask the
//!   network for a machine of that name.
//!
//! So a caller that asks for a path as it stands follows its links. One that is to follow none to
//! another machine reads them one at a time and judges each step, as [`Spelling::way`] does.

use super::{DATA_VOLUME, Folder, Parts, Spelling, Start, System, WSL, clean, lower, unc};

/// The folders below which the automounters of macOS and Linux keep the machines of a network, a
/// folder for each by its name, with the systems that have them: the map of all hosts, the cells of
/// AFS, and on macOS the servers of a network and the homes that its directory service keeps.
pub const AUTOMOUNTED: &[(&str, &[System])] = &[
    ("/net", &[System::Linux, System::MacOs]),
    ("/afs", &[System::Linux, System::MacOs]),
    ("/Network/Servers", &[System::MacOs]),
    ("/home", &[System::MacOs]),
];

/// The folders whose names the kernel reads in a way of its own, with the systems that have them: it
/// leads from them by a number, of a process, of an open file or of a volume, or reads the names behind
/// them as a path from the root. No checkout lies there.
const OF_THE_KERNEL: &[(&str, &[System])] = &[
    ("/proc", &[System::Linux]),
    ("/dev/fd", &[System::Linux, System::MacOs]),
    ("/.vol", &[System::MacOs]),
    ("/.nofollow", &[System::MacOs]),
    ("/.resolve", &[System::MacOs]),
];

/// Where a path lies, as its text says.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Lies {
    /// On this node, or nowhere that the text says.
    Here,
    /// On a share of Windows: its server and its name, as they are spelled.
    Share(String, String),
    /// Below a folder of [`AUTOMOUNTED`]: that folder, and the machine.
    Mounted(&'static str, String),
    /// At a device, or at a share that is not named whole. No two of them are one place.
    Unknown,
}

impl Spelling {
    /// Whether the path says a place by itself: on Windows from the root of a drive, or as a share or
    /// a device, and on macOS and Linux from the root.
    pub fn is_absolute(&self) -> bool {
        let start = Parts::read(self.system, &self.text).start;
        match self.system {
            System::Windows => {
                matches!(start, Start::Drive { rooted: true, .. } | Start::Unc { .. })
            }
            System::MacOs | System::Linux => start == Start::Root,
        }
    }

    /// Whether the path leads to another machine than the one on which `beside` lies, or to a device,
    /// as far as its text tells (the module doc of [`reach`](self)). `beside` is the folder of the
    /// file that names the path, as the system resolves it. A path that is not absolute leads nowhere,
    /// and so not elsewhere, but for one with a name that Windows reads in two ways and one that starts
    /// as the path of a device, `\??\`: these are elsewhere wherever they stand.
    pub fn is_elsewhere(&self, beside: &Spelling) -> bool {
        let own = beside.lies().pop().unwrap_or(Lies::Here);
        let same = self.system == beside.system && own != Lies::Unknown;
        self.lies()
            .iter()
            .any(|at| *at != Lies::Here && !(same && *at == own))
    }

    /// Whether the file system of this node may be asked for the path, which a file in the folder
    /// `beside` names: it is absolute, and not [elsewhere](Spelling::is_elsewhere). Then the text of
    /// this spelling is what is asked.
    pub fn may_be_asked(&self, beside: &Spelling) -> bool {
        self.is_absolute() && !self.is_elsewhere(beside)
    }

    /// The path that `named` names in a file of this folder: `named` itself where it is absolute, and
    /// otherwise the path that it names from here. This folder is given as the system resolves it, so
    /// that a `..` at the start of `named` is the folder above it. On Windows a path from the root is on
    /// the drive or the share of this folder, and `\??\` is read as `\\?\`, as in the text of a link.
    ///
    /// `None` where it names no path: where it is empty or too long, or holds a zero byte, and where it
    /// goes from the current folder of a drive, `C:src`. And `None` where this folder is none that the
    /// system resolved: where it is not absolute, or holds a `..`.
    pub fn from_here(&self, named: &str) -> Option<Self> {
        let named = Folder::new(named).ok()?;
        let here = Parts::read(self.system, &self.text);
        if !self.is_absolute() || here.names.iter().any(|name| name == "..") {
            return None;
        }
        let mut named = Parts::read(self.system, named.as_str());
        if self.system == System::Windows
            && named.start == Start::Root
            && let Some((first, rest)) = named.names.split_first()
            && first == NT
        {
            named = unc(core::iter::once("?")
                .chain(rest.iter().map(String::as_str))
                .collect());
        }
        let parts = match (self.system, &named.start) {
            (_, Start::Drive { rooted: false, .. }) => return None,
            (System::Windows, Start::Root) => Parts {
                start: here.start,
                names: named.names,
            },
            (System::Windows, Start::Relative) => {
                let names = here.names.iter().chain(&named.names);
                let names = clean(names.map(String::as_str), true);
                Parts {
                    start: here.start,
                    names,
                }
            }
            (System::MacOs | System::Linux, Start::Relative) => {
                let climbs = (named.names.iter().take_while(|name| *name == "..")).count();
                let kept = here.names.len().saturating_sub(climbs);
                let mut names = here.names;
                names.truncate(kept);
                names.extend(named.names.drain(climbs..));
                Parts {
                    start: here.start,
                    names,
                }
            }
            _ => named,
        };
        // Spelled again, as a folder above this one may be spelled by a rule of its own.
        let folder = Self::from_parts(self.system, &parts).folder().ok()?;
        Some(Self::of(self.system, &folder))
    }

    /// Where the path lies, last, and before that where each folder lies that the system asks for on
    /// the way to it.
    fn lies(&self) -> Vec<Lies> {
        let parts = Parts::read(self.system, &self.text);
        let reader = |system, any_case| Reader { system, any_case };
        if self.system == System::Windows && parts.names.iter().any(|name| is_twofold(name)) {
            return vec![Lies::Unknown];
        }
        match (self.system, &parts.start) {
            (
                System::Windows,
                Start::Unc {
                    server: Some(server),
                    share: Some(distribution),
                },
            ) if server == WSL && is_name(distribution) => {
                reader(System::Linux, true).lies(&parts.names)
            }
            (System::Windows, _) => vec![windows(&parts)],
            (System::MacOs, Start::Root) => reader(System::MacOs, true).lies(&parts.names),
            (System::Linux, Start::Root) => reader(System::Linux, false).lies(&parts.names),
            _ => vec![Lies::Here],
        }
    }
}

/// The first name of the form of a path that the kernel of Windows reads, `\??\`.
const NT: &str = "??";

/// Where a path of Windows lies.
fn windows(parts: &Parts) -> Lies {
    match &parts.start {
        Start::Drive { .. } if parts.names.last().is_some_and(|name| is_device(name)) => {
            Lies::Unknown
        }
        Start::Root if parts.names.first().is_some_and(|name| name == NT) => Lies::Unknown,
        Start::Drive { .. } | Start::Root | Start::Relative => Lies::Here,
        Start::Unc {
            server: Some(server),
            share,
        } => match share {
            // A distribution of WSL with a name is read before (`Spelling::lies`).
            Some(share) if is_name(share) && is_name(server) && server != "?" => {
                Lies::Share(server.clone(), share.clone())
            }
            _ => Lies::Unknown,
        },
        Start::Unc { server: None, .. } => Lies::Unknown,
    }
}

/// Whether a text names a server or a share: more than dots and blanks, which climb or are dropped.
fn is_name(text: &str) -> bool {
    !text.chars().all(|sign| matches!(sign, '.' | ' '))
}

/// Whether Windows may read a name of a path in two ways. It takes every blank and dot from the end of the
/// last name of a path, and from the end of a name before it one dot alone: so `shop ` is asked for as
/// the folder `shop`, and what lies below it is asked for in the folder `shop `, which may be a link. And a
/// name with a `:` is none of a file, but of a stream of one.
fn is_twofold(name: &str) -> bool {
    name != ".."
        && (name.contains(':') || name.strip_suffix('.').unwrap_or(name).ends_with(['.', ' ']))
}

/// Whether Windows reads the last name of a path of a drive as a device, whatever ending it bears.
fn is_device(name: &str) -> bool {
    let stem = name.split(['.', ':']).next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_ascii_uppercase();
    let is_port = |rest: &str| {
        let mut signs = rest.chars();
        matches!(
            signs.next(),
            Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}')
        ) && signs.next().is_none()
    };
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CLOCK$" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"]
        .iter()
        .any(|port| stem.strip_prefix(port).is_some_and(is_port))
}

/// Who reads the names of a path from the root of macOS or Linux.
#[derive(Clone, Copy)]
struct Reader {
    /// The system whose folders they are.
    system: System,
    /// Whether two cases of a letter may be one name: on macOS, and below a distribution of WSL, for
    /// which Windows asks.
    any_case: bool,
}

impl Reader {
    /// Where a path lies, by its names from the root, after where each folder on the way to it lies.
    fn lies(self, names: &[String]) -> Vec<Lies> {
        let mut at: Vec<&str> = Vec::new();
        let mut lies = vec![Lies::Here];
        for name in names {
            if name == ".." {
                at.pop();
            } else {
                at.push(name);
            }
            lies.push(self.folder(&at));
        }
        lies
    }

    /// Where the folder with these names from the root lies.
    fn folder(self, mut names: &[&str]) -> Lies {
        while self.system == System::MacOs
            && let Some(below) = self.below(names, &DATA_VOLUME)
        {
            names = below;
        }
        let of = |folders: &[(&'static str, &[System])]| {
            folders.iter().find_map(|(folder, systems)| {
                let above: Vec<&str> = folder.split('/').filter(|name| !name.is_empty()).collect();
                let below = (systems.contains(&self.system)).then(|| self.below(names, &above));
                Some((*folder, *below.flatten()?.first()?))
            })
        };
        if of(OF_THE_KERNEL).is_some() {
            return Lies::Unknown;
        }
        match of(AUTOMOUNTED) {
            Some((folder, machine)) if self.system == System::MacOs => {
                Lies::Mounted(folder, lower(machine))
            }
            Some((folder, machine)) => Lies::Mounted(folder, machine.to_owned()),
            None => Lies::Here,
        }
    }

    /// The names below the folder `folder`, where the names lead into it.
    fn below<'a, 'b>(self, names: &'a [&'b str], folder: &[&str]) -> Option<&'a [&'b str]> {
        let same = |(one, other): (&&str, &&str)| match self.any_case {
            true => folded(one) == folded(other),
            false => one == other,
        };
        let leads = names.len() > folder.len() && names.iter().zip(folder).all(same);
        leads.then(|| &names[folder.len()..])
    }
}

/// A name as a volume without case may compare it: the letters that Unicode folds to one are one, and
/// the signs that a volume of macOS passes over are gone.
fn folded(name: &str) -> String {
    let passed_over = |sign: &char| matches!(sign, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}');
    let signs = name.chars().filter(|sign| !passed_over(sign));
    let upper = signs.flat_map(char::to_uppercase);
    upper.flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::super::tests::any_folder;
    use super::*;
    use crate::strategy::config;

    /// Where the rule is made.
    const RULE: &str = "the rule of crates/hive-core/src/place/reach.rs";

    fn spelt(system: System, path: &str) -> Spelling {
        Spelling::of(system, &Folder::new(path).unwrap())
    }

    /// Whether a file in the folder `beside` may have the file system asked for `path`.
    fn asked(system: System, beside: &str, path: &str) -> bool {
        spelt(system, path).may_be_asked(&spelt(system, beside))
    }

    /// A folder of a drive, of a share and of a distribution of WSL, in which a file lies that names a
    /// path.
    const DRIVE: &str = r"C:\src\shop";
    const SHARE: &str = r"\\cedar\work\shop";
    const DISTRO: &str = r"\\wsl.localhost\one\home\dev\shop";

    #[test]
    fn a_path_of_a_drive_of_this_node_may_be_asked_in_every_form() {
        for path in [
            r"C:\shop",
            "c:/shop",
            r"D:\",
            r"\\?\C:\shop",
            r"\\.\C:\shop",
            "//?/c:/shop",
            "/c/shop",
            "/cygdrive/c/shop",
            r"\\localhost\c$\shop",
            r"\\?\UNC\127.0.0.1\c$\shop",
            // Separators in a row on a drive begin no share, and a `..` at its root stays there.
            r"C:\\cedar\work",
            r"C:\shop\..\..\cedar\work",
            r"C:\..\..\\cedar\work",
            // Names that only begin as the name of a device does.
            r"C:\console\com\com10\nullable\auxiliary",
            r"C:\shop\lpt",
            // A device is the last name of a path alone.
            r"C:\src\aux.d\shop",
            r"C:\nul\con\shop",
        ] {
            for beside in [DRIVE, SHARE, DISTRO] {
                assert!(asked(System::Windows, beside, path), "{path}: {RULE}");
                let path = spelt(System::Windows, path);
                assert!(
                    !path.is_elsewhere(&spelt(System::Windows, beside)),
                    "{path:?}"
                );
            }
        }
    }

    #[test]
    fn a_distribution_of_wsl_is_this_node_by_the_whole_name_of_its_server() {
        for path in [
            r"\\wsl.localhost\one\home",
            r"\\wsl$\one\home",
            r"\\WSL.LocalHost\One\home",
            "//WSL$/one/home",
            r"\\?\UNC\wsl.localhost\one\home",
            r"\\.\UNC\wsl$\one\home",
        ] {
            for beside in [DRIVE, SHARE, DISTRO] {
                assert!(asked(System::Windows, beside, path), "{path}: {RULE}");
            }
        }
        for path in [
            r"\\wsl.localhost.cedar\one\home",
            r"\\wsl.localhost.\one\home",
            r"\\wsl.localhost \one\home",
            r"\\wsl$cedar\one\home",
            r"\\wsl$.\one\home",
            r"\\wsl\one\home",
            r"\\cedar.wsl.localhost\one\home",
            r"\\wsl.localhost@80\one\home",
            // The place of the distribution holds no name of one.
            r"\\wsl.localhost",
            r"\\wsl$\",
            r"\\wsl.localhost\..\cedar\work",
            r"\\wsl.localhost\. \cedar\work",
        ] {
            for beside in [DRIVE, SHARE, DISTRO] {
                assert!(!asked(System::Windows, beside, path), "{path}: {RULE}");
                let path = spelt(System::Windows, path);
                assert!(
                    path.is_elsewhere(&spelt(System::Windows, beside)),
                    "{path:?}"
                );
            }
        }
    }

    #[test]
    fn a_share_may_be_asked_for_a_file_that_lies_on_it_alone() {
        for path in [
            r"\\cedar\work\other",
            r"\\cedar\work",
            "//cedar/work/other",
            r"/\cedar/work\other",
            r"\\CEDAR\Work\other",
            r"\\?\UNC\cedar\work\other",
            r"\\.\unc\cedar\work\other",
            // A `..` at the root of a share stays there.
            r"\\cedar\work\..\..\birch\work",
        ] {
            assert!(asked(System::Windows, SHARE, path), "{path}: {RULE}");
            for beside in [DRIVE, DISTRO, r"\\cedar\home\shop", r"\\birch\work\shop"] {
                assert!(!asked(System::Windows, beside, path), "{path}: {RULE}");
            }
        }
        for path in [
            r"\\cedar\home\shop",
            r"\\birch\work\shop",
            // A name that only begins with the one of the share, or bears more behind it.
            r"\\cedar.example\work\shop",
            r"\\cedar.\work\shop",
            r"\\cedar@80\work\shop",
            r"\\cedar\work2\shop",
            r"\\cedar\work.\shop",
            r"\\cedar\work \shop",
            r"\\cedar\..\birch\work",
            r"\\cedar",
            r"\\..\cedar\work",
            r"\\",
            // A share of this node that is no drive is a share.
            r"\\localhost\work\shop",
        ] {
            for beside in [DRIVE, SHARE, DISTRO] {
                assert!(!asked(System::Windows, beside, path), "{path}: {RULE}");
                let path = spelt(System::Windows, path);
                assert!(
                    path.is_elsewhere(&spelt(System::Windows, beside)),
                    "{path:?}"
                );
            }
        }
        // What climbs names no machine and no share, so nothing lies there, the path itself neither.
        for path in [
            r"\\cedar\..\birch\work",
            r"\\..\cedar\work",
            r"\\wsl.localhost\..\cedar\work",
        ] {
            assert!(!asked(System::Windows, path, path), "{path}: {RULE}");
        }
    }

    #[test]
    fn no_path_of_a_device_may_be_asked_also_from_one() {
        for path in [
            r"\\?\GLOBALROOT\Device\Mup\cedar\work",
            r"\\.\GLOBALROOT\Device\Mup\cedar\work",
            r"\\?\Volume{0}\shop",
            r"\\.\pipe\shop",
            r"\\?\C:shop",
            r"\\?\",
            r"\\.",
            r"\??\UNC\cedar\work\shop",
            r"\??\C:\shop",
            "/??/UNC/cedar/work/shop",
            r"C:\shop\NUL",
            r"C:\shop\src\aux",
            r"C:\shop\prn",
            r"C:\shop\com1.txt",
            r"C:\shop\COM0",
            r"C:\shop\Lpt\u{b9}",
            r"C:\shop\com\u{b2}",
            r"C:\shop\com\u{b3}.log",
            r"C:\shop\clock$",
            r"C:\ConOut$",
            r"C:\shop\con .txt",
            r"C:\conin$",
            r"C:\shop\nul:",
        ] {
            let path = path
                .replace("\\u{b9}", "\u{b9}")
                .replace("\\u{b2}", "\u{b2}")
                .replace("\\u{b3}", "\u{b3}");
            for beside in [DRIVE, SHARE, DISTRO, &path] {
                assert!(!asked(System::Windows, beside, &path), "{path}: {RULE}");
                let path = spelt(System::Windows, &path);
                assert!(
                    path.is_elsewhere(&spelt(System::Windows, beside)),
                    "{path:?}"
                );
            }
        }
    }

    #[test]
    fn a_path_with_a_name_that_windows_reads_in_two_ways_may_not_be_asked() {
        for beside in [DRIVE, SHARE, DISTRO] {
            for name in [
                "src ",
                "src..",
                "src. ",
                "src  ",
                "src .",
                "...",
                ". ",
                ".. ",
                " ",
                "src:x",
                "src::$DATA",
            ] {
                for path in [format!(r"{beside}\{name}"), format!(r"{beside}\{name}\app")] {
                    assert!(!asked(System::Windows, beside, &path), "{path}: {RULE}");
                    let path = spelt(System::Windows, &path);
                    assert!(
                        path.is_elsewhere(&spelt(System::Windows, beside)),
                        "{path:?}"
                    );
                }
            }
            // One dot at the end is left out wherever the name stands.
            for name in ["src.", "a b", " src", ".src", "a..b", "src"] {
                for path in [format!(r"{beside}\{name}"), format!(r"{beside}\{name}\app")] {
                    assert!(asked(System::Windows, beside, &path), "{path}: {RULE}");
                }
            }
        }
        for system in [System::Linux, System::MacOs] {
            for path in ["/srv/src /app", "/srv/src..", "/srv/a:b/app"] {
                assert!(asked(system, "/srv/shop", path), "{path}: {RULE}");
            }
        }
    }

    #[test]
    fn a_path_that_is_not_absolute_leads_nowhere_and_may_not_be_asked() {
        for (system, path) in [
            (System::Windows, "shop"),
            (System::Windows, r"..\shop"),
            (System::Windows, r"\shop"),
            (System::Windows, "/shop/src"),
            (System::Windows, "C:shop"),
            (System::Windows, "C:"),
            (System::Linux, "net/cedar"),
            (System::Linux, "../net/cedar"),
            (System::MacOs, "net/cedar"),
        ] {
            let beside = match system {
                System::Windows => DRIVE,
                System::MacOs | System::Linux => "/srv/shop",
            };
            let (path, beside) = (spelt(system, path), spelt(system, beside));
            assert!(!path.is_elsewhere(&beside), "{path:?}: {RULE}");
            assert!(!path.may_be_asked(&beside), "{path:?}: {RULE}");
        }
    }

    #[test]
    fn a_machine_below_an_automounted_folder_may_be_asked_for_a_file_that_lies_there_alone() {
        let both = [System::Linux, System::MacOs];
        for system in both {
            for path in [
                "/net/cedar/work",
                "/net/cedar",
                "//net/./cedar",
                "/srv/../net/cedar/work",
                "/afs/cedar.example/work",
            ] {
                assert!(!asked(system, "/srv/shop", path), "{path}: {RULE}");
                assert!(
                    asked(system, path.trim_end_matches("/work"), path),
                    "{path}: {RULE}"
                );
                assert!(!asked(system, "/net/birch/shop", path), "{path}: {RULE}");
            }
            // The system asks for each folder on the way, and a `..` climbs to another machine.
            for path in [
                "/net/birch/../../srv/shop",
                "/net/cedar/../birch/work",
                "/net/birch/../cedar/work",
                "/afs/cedar/work",
            ] {
                assert!(!asked(system, "/net/cedar/shop", path), "{path}: {RULE}");
            }
            for path in [
                "/net",
                "/net/",
                "/network/cedar",
                "/srv/net/cedar",
                "/srv/net/../net/cedar",
                "/afs",
                r"\\cedar\work",
                "//cedar/work",
                "/c/shop",
                "/mnt/c/shop",
                "/dev/null",
            ] {
                let absolute = path.starts_with('/');
                assert_eq!(asked(system, "/srv/shop", path), absolute, "{path}: {RULE}");
                let path = spelt(system, path);
                assert!(
                    !path.is_elsewhere(&spelt(system, "/srv/shop")),
                    "{path:?}: {RULE}"
                );
            }
        }
        // The names of macOS have no case, its data volume holds the same folders, and it has one more.
        for path in [
            "/NET/Cedar",
            "/af\u{17f}/cedar",
            "/Network/Server\u{17f}/cedar",
            "/Net\u{77}or\u{212a}/Servers/cedar",
            "/n\u{200d}et\u{feff}/cedar",
            "/System/Volumes/Data/System/Volumes/Data/net/cedar",
            "/System/Volumes/Data/net/cedar",
            "/system/volumes/data/Net/cedar/work",
            "/Network/Servers/cedar/work",
            "/home/cedar",
            "/Sy\u{17f}tem/Volumes/Data/home/cedar",
        ] {
            assert!(!asked(System::MacOs, "/srv/shop", path), "{path}: {RULE}");
            assert!(asked(System::Linux, "/srv/shop", path), "{path}: {RULE}");
        }
        assert!(asked(
            System::MacOs,
            "/net/cedar/shop",
            "/System/Volumes/Data/NET/CEDAR/work"
        ));
        assert!(!asked(System::Linux, "/net/cedar/shop", "/net/CEDAR/work"));
    }

    /// Windows asks a distribution for a path, which then lies where it lies for the distribution.
    #[test]
    fn a_machine_that_a_distribution_of_wsl_mounts_is_no_part_of_this_node() {
        for path in [
            r"\\wsl.localhost\one\net\cedar",
            r"\\wsl.localhost\one\net\cedar\work",
            r"\\wsl$\one\srv\..\net\cedar",
            "//wsl$/one/Net/cedar",
            r"\\?\UNC\wsl$\one\net\cedar",
        ] {
            for beside in [DRIVE, SHARE, DISTRO, r"\\wsl$\one\net\birch\shop"] {
                assert!(!asked(System::Windows, beside, path), "{path}: {RULE}");
            }
            let own = r"\\wsl$\one\net\cedar\shop";
            assert!(asked(System::Windows, own, path), "{path}: {RULE}");
        }
        for path in [
            r"\\wsl$\one",
            r"\\wsl$\one\net",
            r"\\wsl$\one\srv\net\cedar",
        ] {
            assert!(asked(System::Windows, DRIVE, path), "{path}: {RULE}");
        }
        assert!(!asked(
            System::Windows,
            DRIVE,
            r"\\wsl$\one\proc\1\root\net"
        ));
    }

    #[test]
    fn a_folder_that_the_kernel_reads_in_its_own_way_may_not_be_asked_also_from_one() {
        let (linux, macos) = (&[System::Linux][..], &[System::MacOs][..]);
        for (path, systems) in [
            ("/proc/self/root/net/cedar", linux),
            ("/proc/1/cwd", linux),
            ("/srv/../proc/self/cwd/../x", linux),
            ("/dev/fd/3/shop", &[System::Linux, System::MacOs]),
            ("/.vol/16777220/2/net", macos),
            ("/.nofollow/net/cedar", macos),
            ("/.resolve/1/net/cedar", macos),
            ("/.NoFollow/srv/shop", macos),
        ] {
            for system in [System::Linux, System::MacOs] {
                for beside in ["/srv/shop", path] {
                    let may = asked(system, beside, path);
                    assert_eq!(
                        may,
                        !systems.contains(&system),
                        "{path} beside {beside}: {RULE}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_machine_of_a_file_counts_on_its_own_system_alone() {
        let share = spelt(System::Windows, SHARE);
        assert!(share.may_be_asked(&share));
        assert!(!share.may_be_asked(&spelt(System::Linux, "/net/cedar")));
        let mounted = spelt(System::Linux, "/net/cedar/shop");
        assert!(mounted.may_be_asked(&mounted));
        assert!(!mounted.may_be_asked(&spelt(System::MacOs, "/net/cedar/shop")));
    }

    #[test]
    fn a_file_names_a_path_from_the_folder_that_holds_it() {
        let windows: &[(&str, &str, Option<&str>)] = &[
            (DRIVE, "C:/src/main/.git", Some(r"C:\src\main\.git")),
            (DRIVE, "../main/.git", Some(r"C:\src\main\.git")),
            (DRIVE, r"..\..\..\..\main", Some(r"C:\main")),
            (DRIVE, ".", Some(DRIVE)),
            (DRIVE, r"sub\.\x\..\y", Some(r"C:\src\shop\sub\y")),
            (DRIVE, r"\main", Some(r"C:\main")),
            (DRIVE, "/d/main", Some(r"D:\main")),
            (DRIVE, r"\\cedar\work", Some(r"\\cedar\work")),
            (DRIVE, "//cedar/work", Some(r"\\cedar\work")),
            (DRIVE, r"\??\C:\main", Some(r"C:\main")),
            (DRIVE, r"\??\UNC\cedar\work", Some(r"\\cedar\work")),
            (DRIVE, r"\??\Volume{0}\", Some(r"\\?\volume{0}")),
            (DRIVE, "C:main", None),
            (DRIVE, "D:", None),
            (DRIVE, "", None),
            (DRIVE, "a\0b", None),
            (SHARE, "../main/.git", Some(r"\\cedar\work\main\.git")),
            (
                SHARE,
                r"..\..\..\birch\work",
                Some(r"\\cedar\work\birch\work"),
            ),
            (SHARE, r"\main", Some(r"\\cedar\work\main")),
            (
                DISTRO,
                "/home/dev/main",
                Some(r"\\wsl.localhost\one\home\dev\main"),
            ),
            ("shop", "main", None),
            (r"C:shop", "main", None),
            (r"C:\src\..\shop", "main", Some(r"C:\shop\main")),
        ];
        let unix: &[(&str, &str, Option<&str>)] = &[
            ("/srv/shop", "/srv/main/.git", Some("/srv/main/.git")),
            ("/srv/shop", "../main/.git", Some("/srv/main/.git")),
            ("/srv/shop", "./.././../../main", Some("/main")),
            ("/srv/shop", ".", Some("/srv/shop")),
            // A `..` after a name is read after the link that the name may be.
            ("/srv/shop", "../main/../net", Some("/srv/main/../net")),
            (
                "/srv/shop",
                r"\\cedar\work",
                Some(r"/srv/shop/\\cedar\work"),
            ),
            ("/net/cedar/shop", "../../birch", Some("/net/birch")),
            ("/srv/shop", "", None),
            ("shop", "main", None),
            // A folder that no system resolved, whose `..` may climb from a link.
            ("/srv/shop/..", "main", None),
            ("/srv/shop/..", "../main", None),
            ("/srv/../shop", "/srv/main", None),
        ];
        for (here, named, found) in windows {
            let from = spelt(System::Windows, here).from_here(named);
            let from = from.as_ref().map(Spelling::text);
            assert_eq!(
                from, *found,
                "{named} from {here}: Spelling::from_here, {RULE}"
            );
        }
        for system in [System::Linux, System::MacOs] {
            for (here, named, found) in unix {
                let from = spelt(system, here).from_here(named);
                let from = from.as_ref().map(Spelling::text);
                assert_eq!(
                    from, *found,
                    "{named} from {here}: Spelling::from_here, {RULE}"
                );
            }
        }
        // A folder that a rule of macOS spells in another way is spelled so from here as well.
        let from = spelt(System::MacOs, "/private/x").from_here("../../var/y");
        assert_eq!(from.as_ref().map(Spelling::text), Some("/private/var/y"));
    }

    /// Names behind the start of a path, with separators of both kinds between them, and at times a
    /// `.` or a `..`.
    fn tail() -> impl Strategy<Value = String> {
        let name = select(vec![
            "src", "shop", "a b", ".", "..", "cedar", "work", "wsl$",
        ]);
        let separator = select(vec!["\\", "/", "\\\\", "/\\"]);
        proptest::collection::vec((name, separator), 0..6).prop_map(|names| {
            let one = |(name, separator): (&str, &str)| format!("{name}{separator}");
            names.into_iter().map(one).collect()
        })
    }

    /// A text with some of its letters in the other case.
    fn in_any_case(text: String) -> impl Strategy<Value = String> {
        proptest::collection::vec(any::<bool>(), text.len()).prop_map(move |upper| {
            let one = |(sign, upper): (char, &bool)| match upper {
                true => sign.to_ascii_uppercase(),
                false => sign.to_ascii_lowercase(),
            };
            text.chars().zip(&upper).map(one).collect()
        })
    }

    /// A path of Windows whose place is known since it was written there: the share, by its server and
    /// its name, or nothing for this node, and `None` where nobody may be asked for it.
    fn placed() -> impl Strategy<Value = (Option<Option<(String, String)>>, String)> {
        let drive = select(vec![
            r"C:\",
            "D:/",
            r"\\?\C:\",
            "//./c:/",
            r"\\localhost\c$\",
            "/c/",
        ]);
        let distro = select(vec![
            r"\\wsl.localhost\one\",
            "//wsl$/one/",
            r"\\?\UNC\wsl$\two\",
            "//./unc/wsl.localhost/one/",
        ]);
        let server = select(vec![
            "cedar",
            "birch",
            "cedar.",
            "cedar.example",
            "wsl.localhost.cedar",
            "wsl$1",
            "wsl",
        ]);
        let share = select(vec!["work", "home", "work.", "work2", "c$"]);
        let start = select(vec![
            r"\\",
            "//",
            r"\/",
            r"\\?\UNC\",
            "//./unc/",
            "//?/UNC/",
        ]);
        let nowhere = select(vec![
            r"\\?\GLOBALROOT\Device\Mup\cedar\work\",
            r"\\.\pipe\",
            r"\\?\Volume{1}\",
            r"\??\UNC\cedar\work\",
            r"\\cedar\..\work\",
            r"\\wsl$\..\cedar\work\",
            "src/",
            r"C:src\",
            r"\src\",
        ]);
        let own =
            |text: &'static str| in_any_case(text.to_owned()).prop_map(|text| (Some(None), text));
        prop_oneof![
            2 => drive.prop_flat_map(own),
            // Cygwin's form of a drive is read in lower case alone.
            1 => Just((Some(None), "/cygdrive/e/".to_owned())),
            2 => distro.prop_flat_map(own),
            4 => (start, server, share).prop_flat_map(|(start, server, share)| {
                let at = (server.to_owned(), share.to_owned());
                in_any_case(format!("{start}{server}\\{share}/")).prop_map(move |text| (Some(Some(at.clone())), text))
            }),
            1 => nowhere.prop_map(|text| (None, text.to_owned())),
        ]
    }

    /// A path of macOS or Linux, of names that the rule reads and others.
    fn on_unix() -> impl Strategy<Value = String> {
        let name = select(vec![
            "net",
            "NET",
            "afs",
            "af\u{17f}",
            "cedar",
            "Cedar",
            "birch",
            "..",
            "..",
            ".",
            "",
            "src",
            "Network",
            "Servers",
            "System",
            "Volumes",
            "Data",
            "Users",
            "home",
            "proc",
            "dev",
            "fd",
            ".vol",
        ]);
        let start = select(vec![
            "/",
            "/net/",
            "/net/cedar/",
            "/System/Volumes/Data/",
            "/Network/Servers/",
            "/.nofollow/",
            "",
        ]);
        (start, proptest::collection::vec(name, 1..8))
            .prop_map(|(start, names)| format!("{start}{}", names.join("/")))
    }

    /// The rule on macOS and Linux once more, on the text alone: each folder on the way to a path is
    /// written out, and none of them may begin with an automounted folder and a machine other than
    /// `own`, or with a folder of the kernel. The last machine on the way comes with it.
    fn plainly(system: System, path: &str, own: Option<&str>) -> (bool, Option<String>) {
        let (mut at, mut last, mut may) = (String::new(), None, path.starts_with('/'));
        for name in path.split('/') {
            match name {
                "" | "." => continue,
                ".." => at.truncate(at.rfind('/').unwrap_or(0)),
                name => at = format!("{at}/{name}"),
            }
            let mut text = at.clone();
            let mut roots = vec!["/net/", "/afs/"];
            let mut kernel = vec!["/dev/fd/", "/proc/"];
            if system == System::MacOs {
                text = text.to_lowercase().replace('\u{17f}', "s");
                while let Some(rest) = text.strip_prefix("/system/volumes/data/") {
                    text = format!("/{rest}");
                }
                roots.extend(["/network/servers/", "/home/"]);
                kernel = vec!["/dev/fd/", "/.vol/", "/.nofollow/"];
            }
            may &= !kernel.iter().any(|folder| text.starts_with(folder));
            let machine = |root: &&str| {
                let machine = text.strip_prefix(*root)?.split('/').next()?;
                Some(format!("{root}{machine}"))
            };
            last = roots.iter().find_map(machine);
            may &= last.is_none() || last.as_deref() == own;
        }
        (may, last)
    }

    proptest! {
        #![proptest_config(config())]

        /// A path of Windows may be asked where it was written to lie on this node, or on the share on
        /// which the file lies that names it, however it is written.
        #[test]
        fn a_path_of_windows_is_asked_where_it_was_written_to_lie((at, start) in placed(), tail in tail()) {
            let path = format!("{start}{tail}");
            for beside in [DRIVE, SHARE, DISTRO] {
                let may = match &at {
                    None => false,
                    Some(None) => true,
                    Some(Some((server, share))) => {
                        beside == SHARE && server == "cedar" && share == "work"
                    }
                };
                prop_assert_eq!(asked(System::Windows, beside, &path), may, "{} beside {}: {}", path, beside, RULE);
            }
        }

        /// Whatever the text of a path of Windows, what is asked begins with a drive, with the server of
        /// WSL or with the share of the file, and climbs nowhere.
        #[test]
        fn what_is_asked_on_windows_begins_on_this_node_or_beside_the_file(path in any_folder(), named in any_folder()) {
            for beside in [DRIVE, SHARE, DISTRO] {
                let beside = spelt(System::Windows, beside);
                let paths = [Some(Spelling::of(System::Windows, &path)), beside.from_here(named.as_str())];
                for path in paths.into_iter().flatten().filter(|path| path.may_be_asked(&beside)) {
                    let text = path.text();
                    let drive = text.as_bytes()[0].is_ascii_uppercase() && text[1..].starts_with(":\\");
                    let below = |start: &str| {
                        text.strip_prefix(start).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
                    };
                    let shared = beside.text() == SHARE && below(r"\\cedar\work");
                    prop_assert!(drive || below(r"\\wsl.localhost") || shared, "{}: {}", text, RULE);
                    prop_assert!(!text.split('\\').any(|name| name == ".."), "{}: {}", text, RULE);
                }
            }
        }

        /// The rule of macOS and Linux gives what the rule written out plainly gives, for a file on this
        /// node and for one on a machine of the network.
        #[test]
        fn a_path_of_macos_and_linux_is_asked_as_the_plain_rule_says(path in on_unix(), named in on_unix()) {
            for system in [System::MacOs, System::Linux] {
                for beside in ["/srv/shop", "/net/cedar/shop"] {
                    let own = plainly(system, beside, None).1;
                    let beside = spelt(system, beside);
                    let paths = [Folder::new(path.as_str()).ok().map(|path| Spelling::of(system, &path)), beside.from_here(&named)];
                    for path in paths.into_iter().flatten() {
                        let (may, _) = plainly(system, path.text(), own.as_deref());
                        prop_assert_eq!(path.may_be_asked(&beside), may, "{} beside {}: {}", path.text(), beside.text(), RULE);
                    }
                }
            }
        }
    }
}
