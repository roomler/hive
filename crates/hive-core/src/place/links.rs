//! Where a path that a file names leads, one link at a time. No I/O: the caller says what stands at
//! each folder on the way.
//!
//! The text of a path does not tell that a link on the way leads to another machine, and a file system
//! that is asked for the whole path follows the link. So the way is worked out here, as the registry of
//! the definition files does it for the links of a checkout: each name on the way is asked for by itself,
//! a link gives its text and is never followed, and the text is read as a path that a file names in the
//! folder of the link. Each folder is judged by the rule of [`reach`](super::reach) before it is asked
//! for, so nothing on the way is asked of another machine than the one on which the file lies.
//!
//! Two differences from the systems stay. On Windows a way over a folder with the name of a device, as
//! `aux.d`, leads nowhere here, since each name is asked for as the last one of a path. And a link to a
//! file whose text ends in a separator leads to that file, where a system gives an error.
//!
//! What comes out holds no link, and no `..`. It is then asked for as a whole, to learn its true case
//! and whether it is a folder. A link that somebody puts there between the two is followed: the way says
//! where the path led when it was walked.

use super::{Parts, Spelling, Start};

/// The most links that one path is followed through, as the systems bound it.
pub const MOST_LINKS: usize = 40;
/// The most names that are asked for on the way of one path, those of the links on it counted.
pub const MOST_ASKED: usize = 1_024;

/// What stands at a path, asked of the path itself: a link is read, and never followed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stands {
    /// Nothing.
    Nothing,
    /// A link, a junction counted as one, with its text.
    Link(String),
    /// A folder.
    Folder,
    /// A regular file.
    File,
    /// Anything else, as a pipe or a device, a link whose text does not read, or a name of which the
    /// system does not say what it is.
    Other,
}

/// Where a path leads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Way {
    /// To this path, with no link on the way, and what stands there: a folder, a file, or something
    /// else.
    To(Spelling, Stands),
    /// To nothing: a name on the way is not there.
    Nothing,
    /// To another machine or to a device, by the text of the path or of a link on the way
    /// ([`Spelling::may_be_asked`]), or nobody can tell where: the path is not absolute, a name on the way
    /// does not say what it is, or it leads through more than [`MOST_LINKS`] links or over more than
    /// [`MOST_ASKED`] names.
    Elsewhere,
}

impl Spelling {
    /// Where the path leads that a file in the folder `beside` names (the module doc of
    /// [`links`](self)). `stands` says what stands at the text of a path, and is asked for no path that
    /// may not be asked for beside the file.
    pub fn way(&self, beside: &Spelling, stands: &dyn Fn(&str) -> Stands) -> Way {
        if !self.may_be_asked(beside) {
            return Way::Elsewhere;
        }
        let parts = Parts::read(self.system, &self.text);
        let root = |start: Start| Parts {
            start,
            names: Vec::new(),
        };
        // The names that are still to go, the next one last.
        let mut rest: Vec<String> = parts.names.into_iter().rev().collect();
        let mut at = root(parts.start);
        let mut last = Stands::Folder;
        let (mut links, mut asked) = (0, 0);
        while let Some(name) = rest.pop() {
            if name == ".." {
                // No link is on the way so far, so the folder above is the one before the last name.
                at.names.pop();
                last = Stands::Folder;
                continue;
            }
            let from = Self::from_parts(self.system, &at);
            at.names.push(name);
            let here = Self::from_parts(self.system, &at);
            asked += 1;
            if asked > MOST_ASKED || !here.may_be_asked(beside) {
                return Way::Elsewhere;
            }
            last = stands(&here.text);
            match &last {
                Stands::Nothing => return Way::Nothing,
                Stands::Folder => {}
                Stands::File | Stands::Other if rest.is_empty() => {}
                Stands::File => return Way::Nothing,
                Stands::Other => return Way::Elsewhere,
                Stands::Link(text) => {
                    links += 1;
                    let Some(to) = from.from_here(text).filter(|_| links <= MOST_LINKS) else {
                        return Way::Elsewhere;
                    };
                    let to = Parts::read(self.system, &to.text);
                    if is_volume(&to) {
                        last = Stands::Folder;
                        continue;
                    }
                    rest.extend(to.names.into_iter().rev());
                    at = root(to.start);
                    last = Stands::Folder;
                    if !Self::from_parts(self.system, &at).may_be_asked(beside) {
                        return Way::Elsewhere;
                    }
                }
            }
        }
        Way::To(Self::from_parts(self.system, &at), last)
    }
}

/// Whether the text of a link of Windows names a volume of this node by its own name, `\\?\Volume{...}\`,
/// and no folder of it: the volume is mounted at the folder that bears the text, which is then a folder
/// like any other.
fn is_volume(to: &Parts) -> bool {
    matches!(
        &to.start,
        Start::Unc { server: Some(server), share: Some(share) }
            if server == "?" && share.starts_with("volume{") && share.ends_with('}')
    ) && to.names.is_empty()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use proptest::prelude::*;
    use proptest::sample::select;

    use super::super::{Folder, System};
    use super::*;
    use crate::strategy::config;

    /// Where the walk is made.
    const WALK: &str = "Spelling::way in crates/hive-core/src/place/links.rs";

    /// A file system of a test: what stands at each path, with every path that it was asked for. A path
    /// that it does not hold is a folder where it holds one below it, and nothing otherwise.
    struct Tree {
        system: System,
        holds: BTreeMap<String, Stands>,
        asked: RefCell<Vec<String>>,
    }

    impl Tree {
        fn new(system: System, holds: &[(&str, Stands)]) -> Self {
            Self {
                system,
                holds: holds
                    .iter()
                    .map(|(at, stands)| ((*at).to_owned(), stands.clone()))
                    .collect(),
                asked: RefCell::default(),
            }
        }

        fn stands(&self, at: &str) -> Stands {
            self.asked.borrow_mut().push(at.to_owned());
            self.held(at)
        }

        fn held(&self, at: &str) -> Stands {
            let separator = if self.system == System::Windows {
                '\\'
            } else {
                '/'
            };
            let below = format!("{at}{separator}");
            match self.holds.get(at) {
                Some(stands) => stands.clone(),
                None if self.holds.keys().any(|one| one.starts_with(&below)) => Stands::Folder,
                None => Stands::Nothing,
            }
        }

        fn way(&self, path: &str, beside: &str) -> Way {
            let spelt = |path: &str| Spelling::of(self.system, &Folder::new(path).unwrap());
            spelt(path).way(&spelt(beside), &|at| self.stands(at))
        }

        /// The path to which `path` leads for a file in the folder `beside`: `Err` where it leads to
        /// nothing, with `false`, or elsewhere, with `true`.
        fn leads(&self, path: &str, beside: &str) -> Result<String, bool> {
            match self.way(path, beside) {
                Way::To(to, _) => Ok(to.text().to_owned()),
                Way::Nothing => Err(false),
                Way::Elsewhere => Err(true),
            }
        }
    }

    fn link(text: &str) -> Stands {
        Stands::Link(text.to_owned())
    }

    #[test]
    fn a_link_of_windows_is_read_and_never_followed_to_another_machine() {
        let tree = Tree::new(
            System::Windows,
            &[
                (r"C:\src\shop\.git", Stands::File),
                (r"C:\src\away", link(r"\\birch\work")),
                (r"C:\src\junction", link(r"\??\UNC\birch\work")),
                (
                    r"C:\src\device",
                    link(r"\\?\GLOBALROOT\Device\Mup\birch\work"),
                ),
                (r"C:\src\round", link(r"C:\src\junction\main")),
                (r"C:\src\main", link(r"\??\D:\main")),
                (r"C:\src\beside", link(r"..\src\shop")),
                (r"C:\src\volume", link(r"\\?\Volume{0a1b}\")),
                (r"C:\src\volume\shop", Stands::Folder),
                (r"C:\src\of_volume", link(r"\\?\Volume{0a1b}\shop")),
                (r"C:\src\bare", link(r"\\?\pipe")),
                (r"C:\src\unrooted", link("D:main")),
                (r"C:\src\pipe", Stands::Other),
                // At the end of a path Windows reads this name as the one of the folder beside it.
                (r"C:\src\shop ", link(r"\\birch\work")),
                (r"C:\src\twofold", link(r"C:\src\shop \main")),
                (r"C:\src\shared", link(r"\\cedar\work\main")),
                (r"D:\main\.git", Stands::Folder),
                (r"\\cedar\work\main\.git", Stands::Folder),
                (r"\\cedar\work\over", link(r"\\birch\work")),
                (r"\\cedar\work\home", link(r"\\cedar\home")),
                (r"\\cedar\work\near", link("main")),
            ],
        );
        let (drive, share) = (r"C:\src\shop", r"\\cedar\work\shop");
        for (path, beside, found) in [
            (r"C:\src\shop\.git", drive, Ok(r"C:\src\shop\.git")),
            (r"C:\", drive, Ok(r"C:\")),
            (r"C:\src\main\.git", drive, Ok(r"D:\main\.git")),
            (r"C:\src\beside\.git", drive, Ok(r"C:\src\shop\.git")),
            (r"C:\src\volume\shop", drive, Ok(r"C:\src\volume\shop")),
            (r"C:\src\pipe", drive, Ok(r"C:\src\pipe")),
            (r"C:\src\pipe\shop", drive, Err(true)),
            (r"C:\src\gone\shop", drive, Err(false)),
            (r"C:\src\shop\.git\config", drive, Err(false)),
            (r"C:\src\away", drive, Err(true)),
            (r"C:\src\away\shop", drive, Err(true)),
            (r"C:\src\junction", drive, Err(true)),
            (r"C:\src\junction", share, Err(true)),
            (r"C:\src\device", drive, Err(true)),
            (r"C:\src\round", drive, Err(true)),
            (r"C:\src\of_volume", drive, Err(true)),
            (r"C:\src\bare", drive, Err(true)),
            (r"C:\src\unrooted", drive, Err(true)),
            (r"C:\src\shop ", drive, Err(true)),
            (r"C:\src\shop \main", drive, Err(true)),
            (r"C:\src\twofold", drive, Err(true)),
            (r"C:\src\shared", drive, Err(true)),
            (r"C:\src\shared\.git", share, Ok(r"\\cedar\work\main\.git")),
            (r"\\cedar\work\near", share, Ok(r"\\cedar\work\main")),
            (r"\\cedar\work\over", share, Err(true)),
            (r"\\cedar\work\home", share, Err(true)),
            (r"\\cedar\work\near", drive, Err(true)),
            (r"..\main", drive, Err(true)),
        ] {
            tree.asked.borrow_mut().clear();
            let leads = tree.leads(path, beside);
            assert_eq!(
                leads,
                found.map(str::to_owned),
                "{path} beside {beside}: {WALK}"
            );
            let asked = tree.asked.borrow();
            let own = |at: &String| {
                let near = at.starts_with(r"C:\") || at.starts_with(r"D:\");
                let shared = beside == share && at.starts_with(r"\\cedar\work\");
                (near || shared) && !at.contains("shop ")
            };
            assert!(
                asked.iter().all(own),
                "{path}: {asked:?} were asked: {WALK}"
            );
        }
        // What stands at the end comes with the way.
        assert!(matches!(
            tree.way(r"C:\src\main\.git", drive),
            Way::To(_, Stands::Folder)
        ));
        assert!(matches!(
            tree.way(r"C:\src\shop\.git", drive),
            Way::To(_, Stands::File)
        ));
        assert!(matches!(
            tree.way(r"C:\src\volume", drive),
            Way::To(_, Stands::Folder)
        ));
    }

    #[test]
    fn a_link_of_a_unix_system_reaches_no_machine_of_an_automounter() {
        let tree = Tree::new(
            System::Linux,
            &[
                ("/srv/shop/.git", Stands::File),
                ("/srv/away", link("/net/birch/work")),
                ("/srv/up", link("../net")),
                ("/srv/root", link("/")),
                ("/srv/of_a_process", link("/proc/self/root")),
                ("/proc/self/root", link("/")),
                ("/srv/deep", link("/opt/one/two")),
                ("/opt/one/two/x", Stands::File),
                ("/opt/one/main", Stands::Folder),
                ("/net/cedar/work", Stands::Folder),
                ("/net/birch/work", Stands::Folder),
            ],
        );
        for (path, beside, found) in [
            ("/srv/shop/.git", "/srv/shop", Ok("/srv/shop/.git")),
            // A `..` behind a link is the folder above the one to which it leads.
            ("/srv/deep/../main", "/srv/shop", Ok("/opt/one/main")),
            ("/srv/shop/../deep", "/srv/shop", Ok("/opt/one/two")),
            ("/..", "/srv/shop", Ok("/")),
            ("/srv/shop/.git/../../deep", "/srv/shop", Err(false)),
            ("/srv/away", "/srv/shop", Err(true)),
            ("/srv/up/birch", "/srv/shop", Err(true)),
            ("/srv/up", "/srv/shop", Ok("/net")),
            // The links of the kernel are not read: what stands behind one is another at each time.
            ("/srv/of_a_process/srv/shop", "/srv/shop", Err(true)),
            ("/proc/self/root/srv/shop", "/srv/shop", Err(true)),
            ("/srv/root/net/birch/work", "/srv/shop", Err(true)),
            ("/srv/deep/../../../net/birch", "/srv/shop", Err(true)),
            ("/net/cedar/work", "/net/cedar/shop", Ok("/net/cedar/work")),
            ("/srv/away", "/net/cedar/shop", Err(true)),
        ] {
            tree.asked.borrow_mut().clear();
            let leads = tree.leads(path, beside);
            assert_eq!(
                leads,
                found.map(str::to_owned),
                "{path} beside {beside}: {WALK}"
            );
            let asked = tree.asked.borrow();
            let away = |at: &String| at.starts_with("/net/birch") || at.starts_with("/proc/");
            assert!(!asked.iter().any(away), "{path}: {asked:?} were asked");
        }
    }

    #[test]
    fn a_way_ends_after_the_most_links_and_the_most_names() {
        // `/0` leads to `/1`, and so on to the end of the row.
        let row = |links: usize| {
            let holds: Vec<(String, Stands)> = (0..links)
                .map(|n| (format!("/{n}"), link(&format!("{}", n + 1))))
                .chain([(format!("/{links}"), Stands::Folder)])
                .collect();
            Tree {
                system: System::Linux,
                holds: holds.into_iter().collect(),
                asked: RefCell::default(),
            }
        };
        assert_eq!(row(MOST_LINKS).leads("/0", "/"), Ok("/40".to_owned()));
        assert_eq!(row(MOST_LINKS + 1).leads("/0", "/"), Err(true));
        let round = Tree::new(System::Linux, &[("/a", link("b")), ("/b", link("a"))]);
        assert_eq!(round.leads("/a", "/"), Err(true));

        let long = |names: usize| {
            let path = "/a".repeat(names);
            let tree = Tree::new(System::Linux, &[(path.as_str(), Stands::Folder)]);
            (tree.leads(&path, "/").is_ok(), tree.asked.borrow().len())
        };
        assert_eq!(long(MOST_ASKED), (true, MOST_ASKED));
        assert_eq!(long(MOST_ASKED + 1), (false, MOST_ASKED));
    }

    /// A tree of Linux with links in it, whose texts are drawn: each of the paths `/a`, `/a/b`, `/c` and
    /// so on is a folder, a file, a link or nothing.
    fn tree() -> impl Strategy<Value = Vec<(String, Stands)>> {
        let at = select(vec![
            "/a", "/b", "/c", "/a/a", "/a/b", "/b/a", "/b/c", "/a/a/b", "/net", "/net/a",
            "/net/a/b",
        ]);
        let name = select(vec!["a", "b", "c", "..", ".", "net", ""]);
        let text =
            (any::<bool>(), proptest::collection::vec(name, 1..4)).prop_map(|(whole, names)| {
                format!("{}{}", if whole { "/" } else { "" }, names.join("/"))
            });
        let stands = prop_oneof![
            2 => Just(Stands::Folder),
            1 => Just(Stands::File),
            3 => text.prop_map(|text| link(if text.is_empty() { "." } else { &text })),
        ];
        proptest::collection::vec((at.prop_map(str::to_owned), stands), 0..9)
    }

    /// Whether the text of a path of Linux passes a folder below `/net`, whatever stands on the way.
    fn passes_a_machine(path: &str) -> bool {
        let mut done: Vec<&str> = Vec::new();
        path.split('/').any(|name| {
            match name {
                "" | "." => {}
                ".." => {
                    done.pop();
                }
                _ => done.push(name),
            }
            done.len() > 1 && done[0] == "net"
        })
    }

    /// Where a path of Linux leads in a tree, written out plainly: the first link on the way is put in the
    /// place of the path up to it, and the whole path is read again. `Err(true)` where a folder below
    /// `/net` stands on the way, or a link too many.
    fn plainly(tree: &Tree, path: &str, links: usize) -> Result<String, bool> {
        let names: Vec<&str> = path.split('/').collect();
        let mut done = String::new();
        for (index, name) in names.iter().enumerate() {
            let rest: Vec<&str> = names[index + 1..].to_vec();
            match *name {
                "" | "." => continue,
                ".." => {
                    done.truncate(done.rfind('/').unwrap_or(0));
                    continue;
                }
                _ => {}
            }
            let next = format!("{done}/{name}");
            if next.starts_with("/net/") {
                return Err(true);
            }
            let goes_on = rest.iter().any(|name| !matches!(*name, "" | "."));
            match tree.held(&next) {
                Stands::Nothing => return Err(false),
                Stands::File if goes_on => return Err(false),
                Stands::Link(_) if links == MOST_LINKS => return Err(true),
                Stands::Link(text) if text.starts_with('/') => {
                    return plainly(tree, &format!("{text}/{}", rest.join("/")), links + 1);
                }
                Stands::Link(text) => {
                    let to = format!("{done}/{text}/{}", rest.join("/"));
                    return plainly(tree, &to, links + 1);
                }
                _ => done = next,
            }
        }
        Ok(if done.is_empty() {
            "/".to_owned()
        } else {
            done
        })
    }

    proptest! {
        #![proptest_config(config())]

        /// The way of a path through drawn links is the one that the plain reading gives, and nothing
        /// below the automounted folder is asked for.
        #[test]
        fn the_way_is_the_one_that_reading_each_link_by_hand_gives(
            holds in tree(),
            path in proptest::collection::vec(select(vec!["a", "b", "c", "..", "net"]), 1..6),
        ) {
            let holds: Vec<(&str, Stands)> =
                holds.iter().map(|(at, stands)| (at.as_str(), stands.clone())).collect();
            let tree = Tree::new(System::Linux, &holds);
            let path = format!("/{}", path.join("/"));
            let plain = if passes_a_machine(&path) {
                Err(true)
            } else {
                plainly(&tree, &path, 0)
            };
            prop_assert_eq!(
                tree.leads(&path, "/srv/shop"),
                plain,
                "{} in {:?}: {}",
                path,
                tree.holds,
                WALK
            );
            let asked = tree.asked.borrow();
            prop_assert!(!asked.iter().any(|at| at.starts_with("/net/")), "{:?} were asked: {}", asked, WALK);
        }
    }
}
