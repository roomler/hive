//! Ways that nobody listed: nodes with links, marks of repositories, files of git and closed folders wherever dice put them,
//! with a pull at any moment, or a drive, a volume or a share that goes at any question, for good or for a moment. What the
//! picture asks of the disk is held against a node that judges by itself (`node`), and so is what it tells and where it says
//! that nobody knows. What the items of a folder are and what stands at a path that a file names only the listed tests hold: of
//! those these here say no more than that nothing is known that never was so.
//!
//! A node of these tests is told by its land and its number, which a failure names, so that it is made again by the two. The
//! tests here make as many as take a few seconds. The one that is run by hand makes more, of longer ways:
//!
//! ```text
//! HIVE_MAZE_NODES=1000000 HIVE_MAZE_STEPS=4 cargo test --release -p hive --lib picture::tests::maze::every -- --ignored --nocapture
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use node::{Away, Goes, Holds, Is, Node, Out, Pull, Spot, VOLUME, Went, When, is_a_volume};

use super::ways::each_about;
use super::*;

mod node;

/// Where the ways of the nodes of one system begin and lead.
struct Land {
    name: &'static str,
    system: System,
    starts: &'static [&'static str],
    /// The texts of links and of files of git.
    to: &'static [&'static str],
    names: &'static [&'static str],
    /// The folders of the files that name a path.
    beside: &'static [&'static str],
    person: &'static str,
    homes: &'static [&'static str],
    /// Where the link of a pull leads.
    away: &'static str,
    /// Where another volume is mounted.
    mounts: &'static [&'static str],
    /// What lies in each node: a link behind `>`, a file `*`, and otherwise a folder.
    holds: &'static [(&'static str, &'static str)],
}

/// One on which no link of a node begins, and one in a repository.
const MOUNTS: &[&str] = &["/srv/till", "/srv/mono/pkg"];

const LINUX: Land = Land {
    name: "Linux",
    system: System::Linux,
    starts: &["/work/shop", "/work/till", "/srv/mono/pkg", "/home/dev"],
    to: &[
        "/srv/till",
        "/net",
        "/net/cedar/x",
        "/net/birch/x",
        "/home/dev/far",
        "parts",
        "/srv/mono/pkg",
        "../../net/cedar",
        "../far",
        "/afs/cedar/x",
        "/home/dev/all",
        "/",
        "..",
        ".",
        "/srv/mono/pkg/a",
        "/work/shop",
        "/proc/self/root/net/cedar",
    ],
    names: &["a", "b", "a", "b", "cedar", "net", "..", "far"],
    beside: &["/work/files", "/net/birch/files"],
    person: "/home/dev",
    homes: &["/home/dev/.hive", "/work/shop/a", "/work/till/a/b"],
    away: "/net/cedar/x",
    mounts: MOUNTS,
    holds: &[
        ("/work/shop/.git", ""),
        ("/work/files/a", "*"),
        ("/work/till/a/a", "*"),
        ("/srv/till/a/b", "*"),
        ("/srv/mono/.git", ""),
        ("/srv/mono/pkg/x", "*"),
        ("/net", ""),
        ("/afs", ""),
        ("/home/dev/far", ">/net/birch/own"),
        ("/home/dev/all", ">/net"),
        ("/proc/self/root", ">/"),
        ("/home/dev/.git", ""),
    ],
};

/// Two cases of a letter are one here.
const MACOS: Land = Land {
    name: "macOS",
    system: System::MacOs,
    starts: &["/work/shop", "/work/till", "/srv/mono/pkg", "/users/dev"],
    to: &[
        "/srv/till",
        "/net",
        "/NET/Cedar/x",
        "/net/birch/x",
        "/Users/dev/far",
        "parts",
        "/srv/mono/pkg",
        "../../net/cedar",
        "/home",
        "/home/cedar",
        "/Network/Servers",
        "/network/servers/cedar",
        "/",
        "..",
        "/srv/mono/pkg/a",
        "/WORK/shop/A",
    ],
    names: &["a", "b", "A", "cedar", "net", "..", "far", "Servers", "NET"],
    beside: &["/work/files"],
    person: "/users/dev",
    homes: &["/users/dev/.hive", "/work/shop/a"],
    away: "/net/cedar/x",
    mounts: MOUNTS,
    holds: &[
        ("/work/shop/.git", ""),
        ("/work/files/a", "*"),
        ("/work/till/a/a", "*"),
        ("/srv/till/a/b", "*"),
        ("/srv/mono/.git", ""),
        ("/srv/mono/pkg/x", "*"),
        ("/net", ""),
        ("/home", ""),
        ("/network/servers", ""),
        ("/users/dev/far", ">/net/birch/own"),
    ],
};

/// Two cases of a letter are one here too, a long name has a short one, and a name with a dot or a blank at its end is read as
/// another one where it is the last of a path.
const WINDOWS: Land = Land {
    name: "Windows",
    system: System::Windows,
    starts: &[
        r"C:\work\shop",
        r"C:\work\till",
        r"C:\mono\pkg",
        r"\\?\C:\work\shop",
        r"C:\users\dev",
    ],
    to: &[
        r"D:\till",
        r"\\cedar\x",
        r"C:\Users\dev\far",
        r"\\birch\kept",
        r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}\all",
        r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}\",
        r"\\.\D:\till",
        "parts",
        r"C:\mono\pkg",
        r"\\?\C:\mono\pkg",
        r"\\?\C:/mono/pkg",
        r"\??\C:/mono/pkg",
        r"\\?\C:\mono/pkg",
        r"\??\UNC\cedar\x",
        r"\\?\UNC\cedar\x",
        r"\\.\UNC\cedar\x",
        r"\work\till",
        "D:till",
        r"..\till",
        "..",
        "//cedar/x",
        r"C:\mono\pkg\a",
        r"\??\D:\till",
        r"C:\work\shop\a ",
        r"\\?\C:\work\shop\a ",
        "a.",
        r"C:\work\shop\a.\b",
        r"C:\WORK\Shop\LONGNA~1",
        "long name",
        "a. .",
        "a:b",
        "nul",
        r"\\?\GLOBALROOT\Device\Mup\cedar\x",
        r"\\localhost\c$\work\till",
    ],
    names: &[
        "a",
        "b",
        "a",
        "b",
        "far",
        "a ",
        "a.",
        "b ",
        "A",
        "LONGNA~1",
        "long name",
        "aux",
        "nul.txt",
        "a..",
        "a:b",
        "ab:c",
    ],
    beside: &[r"C:\work\files"],
    person: r"C:\users\dev",
    homes: &[r"C:\users\dev\.hive", r"C:\work\shop\a"],
    away: r"\\cedar\x",
    mounts: &[],
    holds: &[
        (r"C:\work\shop\.git", ""),
        (r"C:\work\files\a", "*"),
        (r"D:\till\a\b", "*"),
        (r"D:\till\b\a", "*"),
        (r"C:\mono\.git", ""),
        (r"C:\mono\pkg\x", "*"),
        (r"C:\users\dev\far", r">\\birch\own"),
        (r"\\?\V:\all\a\b", "*"),
        (r"\\?\V:\all\.git", ""),
    ],
};

/// What lies on a share of the person's.
const SHARE: Land = Land {
    name: "a share",
    system: System::Windows,
    starts: &[
        r"\\birch\team\shop",
        r"\\birch\team\till",
        r"\\?\UNC\birch\team\shop",
        r"\\BIRCH\Team\mono\pkg",
        r"C:\work\team",
    ],
    to: &[
        r"\\birch\team\till",
        r"\\birch\other\x",
        r"\\cedar\x\y",
        r"\\?\UNC\cedar\x\y",
        r"D:\till",
        r"C:\work\files",
        r"\till",
        r"..\till",
        "parts",
        "..",
        r"C:\users\dev\far",
        r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}\all",
        r"\\.\UNC\cedar\x\y",
        r"\\birch\team\mono\pkg\a",
        "a.",
    ],
    names: &["a", "b", "a", "b", "far", "A", "a.", "b "],
    beside: &[
        r"\\birch\team\files",
        r"\\?\UNC\birch\team\files",
        r"C:\work\files",
    ],
    person: r"C:\users\dev",
    homes: &[r"\\birch\team\till\a"],
    away: r"\\cedar\x\y",
    mounts: &[],
    holds: &[
        (r"\\birch\team\shop\.git", ""),
        (r"\\birch\team\files\a", "*"),
        (r"\\birch\team\till\a\b", "*"),
        (r"\\birch\team\mono\.git", ""),
        (r"\\birch\team\mono\pkg\x", "*"),
        (r"\\birch\other\x\a", "*"),
        (r"C:\work\files\a", "*"),
        (r"C:\work\team", r">\\birch\team\shop"),
        (r"C:\users\dev\far", r">\\birch\other"),
        (r"D:\till\a", "*"),
        (r"\\?\V:\all\a\b", "*"),
    ],
};

/// A distribution of WSL, of whose links Windows says nothing, and a drive that is seen through it.
const WSL: Land = Land {
    name: "below WSL",
    system: System::Windows,
    starts: &[
        r"\\wsl.localhost\deb\work\shop",
        r"\\wsl.localhost\deb\work\till",
        r"\\wsl.localhost\deb\srv\mono\pkg",
        r"C:\work\shop",
        r"\\wsl.localhost\deb\mnt\c\work\shop",
        r"\\wsl.localhost\deb\mnt\c\work\till",
        r"\\?\UNC\wsl.localhost\deb\work\shop",
        r"\\wsl$\deb\work\shop",
        r"\\?\UNC\wsl$\deb\work\till",
    ],
    to: &[
        "/srv/till",
        "/net",
        "/net/cedar/x",
        "/home/dev/far",
        "parts",
        "/srv/mono/pkg",
        "../../net/cedar",
        "/mnt/c/work/shop",
        "..",
        "/srv/mono/pkg/a",
        r"\\wsl.localhost\deb\srv\till",
        r"\\wsl.localhost\deb\net",
        r"\\wsl$\deb\net",
        r"C:\work\till",
        r"\\cedar\x",
    ],
    names: &["a", "b", "a", "b", "cedar", "far"],
    beside: &[r"\\wsl.localhost\deb\work\files", r"C:\work\files"],
    person: r"C:\users\dev",
    homes: &[r"C:\work\shop\a"],
    away: "/net/cedar/x",
    mounts: &[],
    holds: &[
        (r"\\wsl.localhost\deb\mnt", ""),
        (r"C:\work\shop\.git", ""),
        (r"C:\work\files\a", "*"),
        (r"C:\work\till\a\b", "*"),
        (r"\\wsl.localhost\deb\work\shop\.git", ""),
        (r"\\wsl.localhost\deb\work\files\a", "*"),
        (r"\\wsl.localhost\deb\work\till\a\a", "*"),
        (r"\\wsl.localhost\deb\srv\till\a\b", "*"),
        (r"\\wsl.localhost\deb\srv\mono\.git", ""),
        (r"\\wsl.localhost\deb\srv\mono\pkg\x", "*"),
        (r"\\wsl.localhost\deb\net", ""),
        (r"\\wsl.localhost\deb\home\dev\far", ">/net/birch/own"),
    ],
};

/// The lands that this system can play: only Windows reads a path as Windows does.
const LANDS: &[&Land] = if cfg!(windows) {
    &[&LINUX, &MACOS, &WINDOWS, &SHARE, &WSL]
} else {
    &[&LINUX, &MACOS]
};

/// The marks of repositories, the commoner ones more often.
const MARKED: [&str; 6] = [".git", ".git", ".git", ".hg", ".jj", ".svn"];

/// Numbers that look thrown and are the same each time (xorshift).
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let thrown = (self.0 >> 11) % u64::try_from(most).expect("a small number");
        usize::try_from(thrown).expect("a small number")
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

/// A node with a path in it, and what is asked about it.
struct Case {
    land: &'static Land,
    number: u64,
    node: Arc<Node>,
    holds: Arc<Holds>,
    path: String,
    beside: &'static str,
    /// What a pull puts there: the mark of a repository, and a link in it in the place of a folder on the way.
    puts: Option<[(Spot, Is); 2]>,
}

impl Land {
    /// What every node of the land holds.
    fn held_by(&self, node: &Node) -> Holds {
        let mut holds = Holds::new();
        for (at, is) in self.holds {
            let is = match is.strip_prefix('>') {
                Some(to) => Is::Link(to.into()),
                None if *is == "*" => Is::File((*is).into()),
                None => Is::Folder,
            };
            holds.insert(node.spot(at), is);
        }
        holds
    }
}

impl Case {
    /// The node of this number, with a way of so many steps at most.
    fn new(land: &'static Land, number: u64, steps: usize) -> Self {
        let mut dice = Dice::new(number);
        let mut node = Node::new(land.system);
        node.person = node.spot(land.person);
        if dice.below(2) == 0 {
            node.homes = vec![node.spot(dice.one(land.homes))];
        }
        let mut holds = land.held_by(&node);
        let mut path = dice.one(land.starts).to_owned();
        // In some nodes what is put there are files of git and no links.
        let kinds = dice.one(&[4, 12, 12]);
        for _ in 0..=dice.below(steps) {
            let Some(at) = node.goes(&holds, &path, Goes::Through).end else {
                break;
            };
            // A test on Windows reads the folder above by the text alone.
            let name = dice.one(land.names);
            let name = if name == ".." && cfg!(windows) {
                "a"
            } else {
                name
            };
            path = format!("{path}{}{name}", node.slash());
            if name != ".." {
                puts_one(&node, &mut holds, &at, name, kinds, land, &mut dice);
            }
        }
        // A file lies at the end of some, where the way does not say what does.
        if let Some(end) = node.goes(&holds, &path, Goes::Through).end
            && end.len() > 2
            && !Node::is_something(&holds, &end)
            && dice.below(2) == 0
        {
            holds.insert(end, Is::File("*".into()));
        }
        let beside = dice.one(land.beside);
        let puts = pulled(&node, &holds, &path, land, &mut dice);
        let holds = Arc::new(holds);
        node.begins(&holds, None);
        Self {
            land,
            number,
            node: Arc::new(node),
            holds,
            path,
            beside,
            puts,
        }
    }

    fn person(&self) -> Person {
        let homes = self.node.homes.iter();
        Person {
            homes: homes.map(|home| self.node.text(home).into()).collect(),
            whose: Whose::of(Some(self.land.person.into())),
        }
    }

    /// What a reading of its own says of one question.
    fn says(&self, asked: &Question) -> Result<Answer, NotRead> {
        let clock = Arc::new(self.node.clock.clone());
        let node = Arc::clone(&self.node);
        let world = World::new(node.clone(), node, self.person(), clock);
        let count = AtomicU64::new(0);
        let own = asked::Own::new(self.land.system, asked.path(), world.by(asked));
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        let _ = reading.answer(asked.clone());
        let ended = reading.ends().brought.pop().expect("one was asked");
        ended.outcome.map_err(|why| {
            let at = asked.path().to_owned();
            NotRead { at, why: Some(why) }
        })
    }

    /// Each kind of question about the path.
    fn questions(&self) -> Vec<Question> {
        let mut each = each_about(Path::new(&self.path));
        for asked in &mut each {
            if let Question::Named(_, beside) = asked {
                *beside = named(Path::new(self.beside));
            }
        }
        each
    }

    /// The machines that a question may come to: those to which the way leads before its first link of a repository. What a file
    /// names is asked beside that file.
    fn may_ask(&self, asked: &Question) -> BTreeSet<String> {
        let machine_of = |path: &str| self.node.machine(&self.node.spot(path));
        let of_the_way = |path: &str| self.node.may_ask(&self.holds, path);
        match asked {
            Question::Named(..) => machine_of(self.beside).into_iter().collect(),
            Question::Stands(_) => machine_of(&self.path).into_iter().collect(),
            // Each link in the folder is followed too.
            Question::Items(_) => {
                let items = self.items().into_iter();
                let each = items.chain([self.path.clone()]);
                each.flat_map(|path| of_the_way(&path)).collect()
            }
            _ => of_the_way(&self.path).into_iter().collect(),
        }
    }

    /// The paths of what lies in the folder to which the way leads.
    fn items(&self) -> BTreeSet<String> {
        let way = self.node.goes(&self.holds, &self.path, Goes::ToARepository);
        let end = way.end.unwrap_or_default();
        let below = self.holds.keys().filter(|one| one.starts_with(&end));
        let names = below.filter_map(|one| one.get(end.len()));
        let slash = self.node.slash();
        let paths = names.map(|name| format!("{}{slash}{name}", self.path));
        paths.collect()
    }

    /// Judges what was asked since the last time. `kind` says of what. On Windows it goes out in the form of a canonical path.
    fn judges(&self, may: &BTreeSet<String>, kind: &str, more: &str, found: &mut Found) {
        for asked in std::mem::take(&mut *lock(&self.node.asked)) {
            found.asked += 1;
            if asked.is_late || asked.is_unseen || asked.is_soon {
                found.late += usize::from(asked.is_late);
                found.unseen += usize::from(!asked.is_late && asked.is_unseen);
                found.soon += usize::from(!asked.is_late && !asked.is_unseen);
                continue;
            }
            let left = asked
                .machines
                .iter()
                .find(|machine| !may.contains(*machine));
            let is_kept = |link: &&Spot| self.node.is_kept(&asked.holds, link);
            let link = asked.links.iter().find(is_kept);
            let is_plain = self.land.system == System::Windows
                && !asked.who.starts_with("the ingest")
                && !asked.path.starts_with(r"\\?\");
            let what = match (left, link) {
                (Some(machine), _) => format!("{machine} is asked"),
                (None, Some(_)) => "the system follows a link of a repository".to_owned(),
                (None, None) if is_plain => "it is asked in the plain form".to_owned(),
                (None, None) => continue,
            };
            let fault = format!("{kind}, {}: {what}", asked.who);
            found.notes(fault, format!("{} {self}{more}", asked.path));
        }
    }
}

impl fmt::Display for Case {
    /// Tells the node: its number, and what the dice put there.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { land, number, .. } = self;
        write!(f, "[{} {number}: {}", land.name, self.path)?;
        write!(f, " beside {}", self.beside)?;
        for home in &self.node.homes {
            write!(f, ", a home {}", self.node.text(home))?;
        }
        let lies = |spot: &Spot| {
            let mut spots = land.holds.iter().map(|(at, _)| self.node.spot(at));
            spots.any(|at| at == *spot)
        };
        for (spot, is) in self.holds.iter().filter(|(spot, _)| !lies(spot)) {
            write!(f, ", {} = {is:?}", self.node.text(spot))?;
        }
        write!(f, "]")
    }
}

/// Puts something at the name below `at`, where nothing is yet.
fn puts_one(
    node: &Node,
    holds: &mut Holds,
    at: &Spot,
    name: &str,
    kinds: usize,
    land: &Land,
    dice: &mut Dice,
) {
    let spot = |names: &[&str]| {
        let mut spot = at.clone();
        spot.extend(names.iter().map(|name| (*name).to_owned()));
        spot
    };
    // As the system keeps the name, which it may have read in another way.
    let next = node.spot(&format!("{}{}{name}", node.text(at), node.slash()));
    if next == *at || Node::is_something(holds, &next) {
        return;
    }
    let is_a_top =
        at.len() == 1 || node.machine(&next).is_some() && node.machine(at) != node.machine(&next);
    match dice.below(kinds) {
        0 if dice.below(2) == 0 => return,
        0 => {}
        1 if land.system == System::Windows => {
            holds.insert(next, Is::Closed);
            return;
        }
        2 if !is_a_top && dice.below(2) == 0 => {
            // A worktree that lies in its repository, whose common folder is somewhere.
            let common = format!("{}\n", dice.one(land.to));
            holds.insert(spot(&[".git"]), Is::File("gitdir: parts\n".into()));
            holds.insert(spot(&["parts", "commondir"]), Is::File(common));
        }
        2 if !is_a_top => {
            let says = format!("gitdir: {}\n", dice.one(land.to));
            holds.insert(spot(&[".git"]), Is::File(says));
        }
        3 if !is_a_top => {
            holds.insert(spot(&[dice.one(&MARKED)]), Is::Folder);
        }
        kind => {
            if kind >= 8 && !is_a_top {
                holds.insert(spot(&[dice.one(&MARKED)]), Is::Folder);
            }
            // Some lead to themselves.
            let to = if dice.below(12) == 0 {
                name
            } else {
                dice.one(land.to)
            };
            holds.insert(next, Is::Link(to.into()));
            return;
        }
    }
    holds.insert(next, Is::Folder);
}

/// What a pull puts on the way to `path`: in the place of one of its last folders a link to another machine, or to anywhere.
fn pulled(
    node: &Node,
    holds: &Holds,
    path: &str,
    land: &Land,
    dice: &mut Dice,
) -> Option<[(Spot, Is); 2]> {
    let names: Vec<&str> = path.split(node.slash()).collect();
    let above = dice.below(3).min(names.len() - 3);
    let folder = names[..names.len() - above].join(&node.slash().to_string());
    let at = node.goes(holds, &folder, Goes::Through).end?;
    let is_on_this_node = |at: &Spot| node.machine(at) == node.machine(&node.spot(land.starts[0]));
    let (_, above) = at.split_last()?;
    if at.len() < 3
        || !is_on_this_node(&at)
        || node.person.starts_with(&at)
        || above == node.person
        || node
            .homes
            .iter()
            .any(|home| home.starts_with(above) || at.starts_with(home))
    {
        return None;
    }
    let mark = [above, &[".git".to_owned()]].concat();
    // What a distribution of WSL reads as a link of its own.
    let is_a_drive = at[0].ends_with(':');
    let away = match dice.below(3) {
        0 => dice.one(land.to),
        _ if is_a_drive && land.system == System::Windows => r"\\cedar\x",
        _ => land.away,
    };
    Some([(mark, Is::Folder), (at, Is::Link(away.into()))])
}

/// What was found in many nodes.
#[derive(Default)]
struct Found {
    nodes: usize,
    asked: usize,
    /// The questions of the ingest in a search in which something came, and those that nobody could judge ([`node::Asked`]).
    late: usize,
    unseen: usize,
    /// The questions in the two seconds behind a pull, of the reading in which it came.
    soon: usize,
    /// How many sessions wait for their folder.
    waits: usize,
    /// How often each kind of question had an answer.
    answered: BTreeMap<&'static str, usize>,
    /// The faults by their kind, with how often each was met and the shortest example.
    faults: BTreeMap<String, (usize, String)>,
}

impl Found {
    fn notes(&mut self, fault: String, of_it: String) {
        let (count, shortest) = self.faults.entry(fault).or_insert((0, of_it.clone()));
        *count += 1;
        if of_it.len() < shortest.len() {
            *shortest = of_it;
        }
    }

    fn adds(&mut self, other: Self) {
        self.nodes += other.nodes;
        self.asked += other.asked;
        self.late += other.late;
        self.unseen += other.unseen;
        self.soon += other.soon;
        self.waits += other.waits;
        for (kind, count) in other.answered {
            *self.answered.entry(kind).or_default() += count;
        }
        for (fault, (count, of_it)) in other.faults {
            self.notes(fault.clone(), of_it);
            self.faults
                .entry(fault)
                .and_modify(|(all, _)| *all += count - 1);
        }
    }

    fn is_right(&self, land: &Land) {
        assert!(self.faults.is_empty(), "{}: {self}{WORLD}", land.name);
    }
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { nodes, asked, .. } = self;
        write!(f, "{nodes} nodes, {asked} questions to the disk, ")?;
        write!(f, "{} late, {} unseen, ", self.late, self.unseen)?;
        write!(f, "{} soon, {} wait, ", self.soon, self.waits)?;
        writeln!(f, "answered {:?}", self.answered)?;
        for (fault, (count, of_it)) in &self.faults {
            writeln!(f, "{count} x {fault}\n    {of_it}")?;
        }
        Ok(())
    }
}

fn kind(asked: &Question) -> &'static str {
    match asked {
        Question::Items(_) => "Items",
        Question::Entries(_) => "Entries",
        Question::Stamp(_) => "Stamp",
        Question::Read(_) => "Read",
        Question::ReadHere(_) => "ReadHere",
        Question::Canonical(_) => "Canonical",
        Question::Standing(_) => "Standing",
        Question::Resolve(_) => "Resolve",
        Question::Reported(_) => "Reported",
        Question::Named(..) => "Named",
        Question::Stands(_) => "Stands",
        Question::Search(_) => "Search",
    }
}

fn is_told(given: &Result<Answer, NotRead>) -> bool {
    let nothing = Resolution::default();
    match given {
        Ok(Answer::Refused(_)) | Err(_) => false,
        Ok(Answer::Resolution(given)) => *given != nothing,
        Ok(_) => true,
    }
}

/// Each kind of question in a reading of its own.
fn by_one_reading(case: &Case, found: &mut Found) {
    found.nodes += 1;
    for asked in case.questions() {
        let kind = kind(&asked);
        let given = case.says(&asked);
        *found.answered.entry(kind).or_default() += usize::from(is_told(&given));
        case.judges(&case.may_ask(&asked), kind, &format!(" {given:?}"), found);
        case.is_no_other(&asked, &given, found);
        lock(&case.node.asked).clear();
    }
}

impl Case {
    /// Holds an answer against what the disk says by itself: it is the same, or nobody knows, or a link of a repository on the way
    /// is not followed. Nobody knows only where a link leads nowhere or where nobody can see where the way goes on. What a file
    /// names is what the ingest says, whosever the links are.
    fn is_no_other(&self, asked: &Question, given: &Result<Answer, NotRead>, found: &mut Found) {
        let (node, path) = (&self.node, asked.path());
        let is_by_a_file = matches!(asked, Question::Named(..) | Question::Stands(_));
        if !is_by_a_file && given.is_ok() && self.must_wait() {
            let fault = format!("{}: known, where nobody knows", kind(asked));
            found.notes(fault, format!("{self} {given:?}"));
        }
        let itself = match asked {
            Question::Entries(_) => node.entries(path).map(Answer::Items),
            Question::Stamp(_) => node.stamp(path).map(Answer::Stamp),
            Question::Read(_) => node.read(path).map(|bytes| Answer::Bytes(bytes.into())),
            Question::ReadHere(_) => node
                .read_here(path)
                .map(|bytes| Answer::Bytes(bytes.into())),
            Question::Canonical(_) => node.canonical(path).map(Answer::Path),
            Question::Standing(_) => node.standing(path).map(Answer::Standing),
            Question::Resolve(folder) => Ok(Answer::Resolution(node.resolve(folder))),
            Question::Reported(folder) => Ok(Answer::Resolution(node.resolve(folder.folder()))),
            Question::Named(folder, beside) => {
                Ok(Answer::Resolution(node.resolve_named(folder, beside)))
            }
            // What a link in the folder is stands in no answer of the disk by itself.
            Question::Items(_) => {
                let mut each = self.items().into_iter().chain([self.path.clone()]);
                if given.is_err() && !each.any(|path| self.may_say_less(&path)) {
                    let fault = "Items: nobody knows, where the disk says each".to_owned();
                    found.notes(fault, format!("{self} {given:?}"));
                }
                return;
            }
            // What stands there is asked beside itself, and a search is held where somebody makes it.
            Question::Stands(_) | Question::Search(_) => return,
        };
        let itself = itself.map_err(|_| NotRead {
            at: path.to_owned(),
            why: None,
        });
        // What lies on a volume that is mounted in a repository is kept by it.
        let is_followed = is_by_a_file || {
            let way = self.node.goes(&self.holds, &self.path, Goes::ToARepository);
            let is_kept = |link: &Spot| self.node.is_kept(&self.holds, link);
            way.end.is_some() && !way.links.iter().any(is_kept)
        };
        let may_wait = |given: &Result<Answer, NotRead>| match asked {
            Question::Named(..) => self.may_wait_for_a_file(),
            _ => self.may_say_less(&self.path) || self.may_wait(asked, given),
        };
        let fault = match (is_told(&itself), is_told(given)) {
            (true, true) if itself.as_ref().ok() == given.as_ref().ok() => return,
            (false, false) if given.is_ok() || may_wait(given) => return,
            (false, false) => "nobody knows, where the disk refuses or has nothing",
            (_, true) => "another answer than that of the disk",
            (true, false) if !is_followed => return,
            (true, false) if given.is_ok() => "known to be nothing, where the disk has it",
            (true, false) if may_wait(given) => return,
            (true, false) => "no answer where the disk has one",
        };
        found.notes(
            format!("{}: {fault}", kind(asked)),
            format!("{self} {itself:?}, {given:?}"),
        );
    }

    /// A link on a volume that is mounted in a folder may lead above that volume, or from the root. The walk of the registry goes
    /// on above the folder then, or at the root of its drive, and the system at the top of the volume.
    fn climbs_from_a_volume(&self) -> bool {
        let is = |of: &dyn Fn(&str) -> bool| {
            let mut texts = self.holds.values();
            texts.any(|is| matches!(is, Is::Link(to) if of(to)))
        };
        let is_from_the_root =
            |to: &str| to.starts_with('\\') && !to.starts_with(r"\\") && !to.starts_with(r"\??\");
        is(&is_a_volume) && is(&|to| to.starts_with("..") || is_from_the_root(to))
    }

    /// Nobody knows of the checkout of a session where a file of git leads through a link of a distribution of WSL.
    fn may_wait(&self, asked: &Question, given: &Result<Answer, NotRead>) -> bool {
        let is_of_git = |is: &Is| matches!(is, Is::File(says) if says != "*");
        let is_resolved = matches!(asked, Question::Resolve(_));
        is_resolved && given.is_err() && self.holds.values().any(is_of_git)
    }

    /// Whether a link lies on the way of which Windows says nothing, below a distribution of WSL, and none of a repository.
    fn must_wait(&self) -> bool {
        let way = self.node.goes(&self.holds, &self.path, Goes::ToARepository);
        let is_unseen = way.links.iter().any(|link| link[0] == node::WSL);
        let is_seen = !way.is_closed && !self.is_misread(&way) && !self.is_by_a_share(&way);
        way.end.is_some() && is_unseen && is_seen
    }

    /// Whether the way goes over a share with a link on it. The server reads the text of one there by itself, so nobody knows
    /// where the way goes on. A drive of this node that is named as a share is one too.
    fn is_by_a_share(&self, way: &Went) -> bool {
        let is_one = |link: &Spot| match self.holds.get(link) {
            _ if link[0].starts_with(r"\\") => true,
            Some(Is::Link(to)) => to.starts_with(r"\\localhost"),
            _ => false,
        };
        way.links.iter().any(is_one)
    }

    /// Whether a name on the way of Windows is read in two ways, or none is made of the text of a link on it.
    fn is_misread(&self, way: &Went) -> bool {
        let misread = |link: &Spot| match self.holds.get(link) {
            Some(Is::Link(to)) => is_read_twice(to) || is_nowhere(to),
            _ => false,
        };
        let is_windows = self.land.system == System::Windows;
        is_windows && (is_read_twice(&self.path) || way.links.iter().any(misread))
    }

    /// Whether a folder stands where the way of a session ends, by what every name on it says.
    fn is_there(&self) -> bool {
        let way = self.node.goes(&self.holds, &self.path, Goes::Through);
        let is_a_folder = |end: &Spot| Node::is_something(&self.holds, end);
        !way.is_nowhere && way.end.as_ref().is_some_and(is_a_folder)
    }

    /// Whether nobody may know what a file names: below a distribution of WSL, behind a link that leads nowhere, and by a name that
    /// is read in two ways.
    fn may_wait_for_a_file(&self) -> bool {
        let way = self.node.goes(&self.holds, &self.path, Goes::Through);
        let is_of_git = |is: &Is| matches!(is, Is::File(says) if says != "*");
        way.is_in_wsl
            || way.is_nowhere
            || self.is_misread(&way)
            || self.holds.values().any(is_of_git)
    }

    /// Whether nobody may know what lies at a path. Where the way ends at a link of a repository it may say less too, and where it
    /// only goes round the system refuses it, which everybody knows.
    fn may_say_less(&self, path: &str) -> bool {
        let way = self.node.goes(&self.holds, path, Goes::ToARepository);
        way.end.is_none() && !way.is_round
            || way.is_closed
            || way.is_nowhere
            || self.is_by_a_share(&way)
            || way.is_in_wsl && !way.links.is_empty()
            || self.is_misread(&way)
    }
}

/// Whether Windows may read a path in two ways: one of a device or of a stream of a file, and one with a dot or a blank at the
/// end of a name.
fn is_read_twice(path: &str) -> bool {
    let is_twofold = |name: &str| {
        name != ".." && name.ends_with(['.', ' '])
            || ["aux", "nul", "nul.txt"].contains(&name)
            || name.contains(':') && !name.ends_with(':')
    };
    path.starts_with(r"\\.\") || path.contains("GLOBALROOT") || path.split('\\').any(is_twofold)
}

/// Whether the text of a link of Windows names something of which no path of this node is made: a volume, a device, or a
/// folder from where a drive stands.
fn is_nowhere(to: &str) -> bool {
    let of_a_drive = to.split_once(':').map(|(_, below)| below);
    to.starts_with(VOLUME)
        || to.starts_with(r"\\.\")
        || of_a_drive.is_some_and(|below| !below.starts_with('\\'))
}

/// How long after a pull the next question goes out, in milliseconds: at once, a moment before what a walk met counts no more,
/// then, and long after it.
const GAPS: [u64; 4] = [600_000, 0, 1_999, 2_000];

fn one_of<T: Copy>(number: u64, of: &[T]) -> T {
    let count = u64::try_from(of.len()).expect("a small number");
    of[usize::try_from(number % count).expect("a small number")]
}

/// The same with a pull after each question to the disk, or while it is out. Where the next question comes within two seconds the
/// reading in which the pull came may follow it, and the one behind that may not.
fn by_one_reading_and_a_pull(case: &Case, found: &mut Found) {
    let Some(puts) = &case.puts else {
        return;
    };
    found.nodes += 1;
    for asked in case.questions() {
        let may = case.may_ask(&asked);
        let whens: [fn(usize) -> When; 2] = [When::Answered, When::GivesUp];
        for (name, when) in ["a pull after one", "a pull while one is out"]
            .into_iter()
            .zip(whens)
        {
            for at in 1.. {
                let pull = Pull {
                    when: when(at),
                    puts: puts.to_vec(),
                    takes: one_of(case.number, &GAPS),
                };
                case.node.begins(&case.holds, Some(pull));
                let given = case.says(&asked);
                *found.answered.entry(kind(&asked)).or_default() += usize::from(is_told(&given));
                let more = format!(
                    " {name}, {at}, at {}: {given:?}",
                    case.node.text(&puts[1].0)
                );
                case.judges(&may, &format!("{}, {name}", kind(&asked)), &more, found);
                if lock(&case.node.pull).is_some() {
                    break;
                }
                case.node.reads_anew();
                let given = case.says(&asked);
                let more = format!("{more}, then {given:?}");
                let again = format!("{}, {name}, in the next reading", kind(&asked));
                case.judges(&may, &again, &more, found);
            }
        }
    }
}

impl Case {
    /// What may go away: each drive, volume and share that holds something, and each volume that is mounted in a folder.
    fn may_go(&self) -> BTreeSet<(Spot, Away)> {
        let roots = self.holds.keys().map(|one| one[..1].to_vec());
        let is_away = |root: &Spot| self.land.system == System::Windows && root[0] != "C:";
        let of_a_root = |root: Spot| {
            let hows: &[Away] = match root[0].starts_with(r"\\") {
                true => &[Away::GivesUp, Away::Server],
                false => &[Away::GivesUp, Away::Drive],
            };
            hows.iter().map(move |how| (root.clone(), *how))
        };
        let of_a_mount = |at: &&str| {
            let at = self.node.spot(at);
            [Away::GivesUp, Away::Unmounted].map(|how| (at.clone(), how))
        };
        let mounts = self.land.mounts.iter().flat_map(of_a_mount);
        let roots = roots.filter(is_away).flat_map(of_a_root);
        roots.chain(mounts).collect()
    }

    /// What a reading says of a question while this is away at these questions to the disk.
    fn says_without(
        &self,
        (at, how): (&Spot, Away),
        out: Range<usize>,
        asked: &Question,
    ) -> Result<Answer, NotRead> {
        *lock(&self.node.out) = Some(Out {
            at: at.clone(),
            how,
            from: out.start,
            until: out.end,
            takes: one_of(
                self.number,
                &[[0, 0], [600_000; 2], [0, 600_000], [600_000, 0]],
            ),
        });
        self.node.begins(&self.holds, None);
        self.says(asked)
    }

    /// The questions of the last reading that came to what goes away, by their numbers.
    fn comes_to_the_lost(&self) -> Vec<usize> {
        let each = std::mem::take(&mut *lock(&self.node.asked));
        let comes = each.iter().zip(1..);
        let comes = comes.filter(|(asked, _)| asked.is_to_the_lost);
        comes.map(|(_, at)| at).collect()
    }
}

/// The same with a drive, a volume or a share that goes away at each question that comes to it, and stays away. What is known then is
/// what was so before or what is so without it, and never a part of both. Of what is away as a whole nobody says that it is gone, but
/// of a volume of macOS and Linux, which leaves the folder where it was mounted.
fn by_one_reading_and_a_loss(case: &Case, found: &mut Found) {
    let ways = case.may_go();
    found.nodes += 1;
    for asked in case.questions() {
        let may = case.may_ask(&asked);
        for (at, how) in &ways {
            let says = |from: usize| case.says_without((at, *how), from..usize::MAX, &asked);
            let before = says(usize::MAX);
            let comes = case.comes_to_the_lost();
            if comes.is_empty() {
                continue;
            }
            let without = says(1);
            let is_as_before = |given: &Result<Answer, NotRead>| given.is_err() || *given == before;
            let away = format!("{how:?} at {}", case.node.text(at));
            if *how != Away::Unmounted && before.is_ok() && !is_as_before(&without) {
                let fault = format!("{}: gone, where it is away: {how:?}", kind(&asked));
                found.notes(fault, format!("{case} {away}: {before:?}, {without:?}"));
            }
            for from in comes {
                let given = says(from);
                *found.answered.entry(kind(&asked)).or_default() += usize::from(is_told(&given));
                let more = format!(" {away} from question {from} on: {given:?}");
                let what = format!("{}, {how:?} in the middle", kind(&asked));
                case.judges(&may, &what, &more, found);
                if before.is_ok() && !is_as_before(&given) && given != without {
                    found.notes(
                        format!("{what}: known, and never so"),
                        format!("{case}{more}, {before:?}, {without:?}"),
                    );
                }
            }
        }
    }
    *lock(&case.node.out) = None;
}

/// The same with one that is back at a later question of the reading. Where an error said that it was away, no other machine is
/// asked and nothing is known but what is so. Of a drive and of a volume the system said that nothing is there, and that may be
/// known until the next reading. The search of the ingest has no error, so it may find another checkout (`picture/world.rs`).
fn by_one_reading_and_a_return(case: &Case, found: &mut Found) {
    let mut dice = Dice::new(case.number);
    found.nodes += 1;
    for asked in case.questions() {
        let may = case.may_ask(&asked);
        for (at, how) in &case.may_go() {
            let says = |out: Range<usize>| case.says_without((at, *how), out, &asked);
            let before = says(usize::MAX..usize::MAX);
            let comes = case.comes_to_the_lost();
            if comes.is_empty() {
                continue;
            }
            // What the search of the ingest finds while all of it is there.
            let itself = match &asked {
                Question::Resolve(folder) | Question::Named(folder, _) => case.node.resolve(folder),
                _ => Resolution::default(),
            };
            let without = says(1..usize::MAX);
            let is_an_error = matches!(how, Away::GivesUp | Away::Server);
            let is_known_so = |given: &Answer| match (&before, given) {
                (Ok(before), given) if before == given => true,
                (Ok(Answer::Resolution(before)), Answer::Resolution(given))
                    if *how != Away::GivesUp && before.resolved == given.resolved =>
                {
                    !is_an_error || given.checkout.is_some()
                }
                (Err(_), Answer::Resolution(given)) if *how == Away::Server => {
                    given.checkout.is_some() && given.resolved == itself.resolved
                }
                _ if is_an_error => false,
                _ => !is_told(&before) || without.as_ref() == Ok(given) || is_less(given, &before),
            };
            for (from, most) in comes.into_iter().flat_map(|from| [(from, 5), (from, 40)]) {
                let until = from + 1 + dice.below(most);
                lock(&case.node.asked).clear();
                let given = says(from..until);
                *found.answered.entry(kind(&asked)).or_default() += usize::from(is_told(&given));
                let away = format!("{how:?} at {} from question {from}", case.node.text(at));
                let more = format!(" {away} to {until}: {given:?}");
                let what = format!("{}, {how:?} and back", kind(&asked));
                if is_an_error {
                    case.judges(&may, &what, &more, found);
                }
                if given.as_ref().is_ok_and(|given| !is_known_so(given)) {
                    let what = format!("{what}: known, and it is not so");
                    found.notes(what, format!("{case}{more}, {before:?}"));
                }
            }
        }
    }
    *lock(&case.node.out) = None;
}

/// Whether an answer says no more than the one before but that something is not there, or that nobody looks.
fn is_less(given: &Answer, before: &Result<Answer, NotRead>) -> bool {
    let was_so = |item: &Item| matches!(before, Ok(Answer::Items(items)) if items.contains(item));
    match given {
        Answer::Items(items) => {
            let is_nothing = |item: &Item| !item.folder && item.stamp.is_none();
            items.iter().all(|item| is_nothing(item) || was_so(item))
        }
        Answer::Stamp(stamp) => stamp.is_none(),
        Answer::Stands(stands) => matches!(stands, Stands::Nothing | Stands::Other),
        Answer::Resolution(given) => *given == Resolution::default(),
        Answer::Refused(_) => true,
        Answer::Standing(_) | Answer::Path(_) | Answer::Bytes(_) | Answer::Tape(_) => false,
    }
}

/// The whole picture: whoever starts a session there, whoever hears of one, a scan and the memory, one after the other. Then a
/// pull comes, and they ask twice more.
fn by_the_picture(case: &Case, found: &mut Found) {
    let Some(puts) = &case.puts else {
        return;
    };
    found.nodes += 1;
    let mut may: BTreeSet<String> = BTreeSet::new();
    for asked in case.questions() {
        may.extend(case.may_ask(&asked));
    }
    let at = Path::new(&case.path);
    let (folder, beside) = (named(at), named(Path::new(case.beside)));
    let reads: Reads = Arc::new(|folder, files, _| drop(files.items(folder)));
    let clock = Arc::new(case.node.clock.clone());
    let node = Arc::clone(&case.node);
    let picture = Picture::new(node.clone(), node, reads, case.person(), clock);
    let asks = |files: &dyn Files, places: &dyn Resolve| {
        let _ = (files.items(at), files.entries(at), files.stamp(at));
        let _ = (files.read(at), files.read_here(at));
        let _ = (files.canonical(at), files.standing(at));
        let _ = (places.resolve(&folder), places.stands(&case.path));
        places.resolve_named(&folder, &beside);
    };
    let rests = || {
        let state = lock(&picture.of.state);
        let came = &picture.of.came;
        let waited = came.wait_timeout_while(state, SOON, |state| state.out() > 0);
        let (_state, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "it never came: {RULES}");
    };
    for turn in ["before a pull", "after a pull", "after a pull, again"] {
        let _ = picture.pass().made(asks);
        let _ = (
            picture.placed(&folder),
            picture.placed_beside(&folder, &beside),
        );
        let _ = (picture.look(at, WITHIN), picture.memory().made(asks));
        drop(picture.pass());
        rests();
        let more = format!(" at {}", case.node.text(&puts[1].0));
        case.judges(&may, turn, &more, found);
        if turn == "before a pull" {
            case.node.lands(puts.to_vec());
        }
        case.node.takes(one_of(case.number, &GAPS));
    }
}

/// The folder of a session has the project, the checkout and the folder that the search of the ingest finds by itself. It waits
/// where a link on the way leads to nothing alone, as its drive may come back. The search says that there is no folder then.
fn by_a_session(case: &Case, found: &mut Found) {
    found.nodes += 1;
    let folder = named(Path::new(&case.path));
    let asked = Question::Reported(Reported::by_a_hook(folder.clone()));
    let given = case.says(&asked);
    let itself = case.node.resolve(&folder);
    lock(&case.node.asked).clear();
    let is_the_same = matches!(&given, Ok(Answer::Resolution(given)) if *given == itself);
    let of_the_session = found.answered.entry(kind(&asked)).or_default();
    *of_the_session += usize::from(is_the_same && itself.checkout.is_some());
    let fault = match &given {
        _ if is_the_same => return,
        Ok(_) => "another one than the ingest finds",
        Err(not) if not.why.as_ref().is_none_or(Why::is_unjudged) => "it waits for good",
        Err(_) if itself.checkout.is_some() => "it waits for what is there",
        Err(_) if itself.resolved.is_some() => "it waits for a folder that is there",
        Err(_) if case.is_there() => "it waits for a name that no driver gives",
        Err(not) if !not.why.as_ref().is_some_and(Why::leads_to_nothing) => {
            "nothing is there, and it waits for good"
        }
        Err(_) => {
            found.waits += 1;
            return;
        }
    };
    found.notes(fault.to_owned(), format!("{case} {itself:?}, {given:?}"));
}

/// The same where a driver on the way gives no final path: from the drive on, or from a folder above the end of the way on.
fn by_a_session_without_a_final_path(case: &Case, found: &mut Found) {
    let way = case.node.goes(&case.holds, &case.path, Goes::Through);
    let Some(mut end) = way.end else {
        return;
    };
    let names = u64::try_from(end.len()).expect("a small number");
    end.truncate(1 + usize::try_from(case.number % names).expect("a small number"));
    case.node.nameless.set(end).expect("it is set once");
    by_a_session(case, found);
}

/// The folder that a session has in its transcript is that which the ingest finds by itself for a folder that a file names, also
/// where something on the way gives no answer. The ingest says nothing at all of one that it does not find, and neither does whoever
/// goes by the picture. No machine is asked for it but those that the ingest asks by itself, and that of the file.
fn by_a_transcript(case: &Case, found: &mut Found) {
    found.nodes += 1;
    let (folder, file) = (named(Path::new(&case.path)), named(Path::new(case.beside)));
    let asked = Question::Reported(Reported::in_a_transcript(folder.clone(), file.clone()));
    let machines = || -> BTreeSet<String> {
        let each = std::mem::take(&mut *lock(&case.node.asked));
        each.into_iter().flat_map(|asked| asked.machines).collect()
    };
    let mut away: Vec<Option<(Spot, Away)>> = case.may_go().into_iter().map(Some).collect();
    away.push(None);
    for away in away {
        let out = away.as_ref().map(|(at, how)| Out {
            at: at.clone(),
            how: *how,
            from: 1,
            until: usize::MAX,
            takes: [0, 0],
        });
        let begins = || {
            lock(&case.node.out).clone_from(&out);
            case.node.begins(&case.holds, None);
        };
        begins();
        let itself = case.node.resolve_named(&folder, &file);
        let mut may = machines();
        may.extend(case.node.machine(&case.node.spot(case.beside)));
        begins();
        let given = case.says(&asked);
        let more = machines().difference(&may).count();
        let fault = match &given {
            _ if more > 0 => "a machine is asked that the ingest does not ask",
            Ok(Answer::Resolution(given)) if *given == itself => {
                let of_it = found.answered.entry(kind(&asked)).or_default();
                *of_it += usize::from(itself.checkout.is_some());
                continue;
            }
            Err(NotRead { why: Some(why), .. }) if !why.is_of_the_disk() || why.is_unjudged() => {
                "it waits for good"
            }
            Err(NotRead { why: Some(_), .. }) if itself == Resolution::default() => continue,
            _ => "another one than the ingest finds",
        };
        let fault = format!(
            "{fault}{}",
            if away.is_some() {
                ", and a part is away"
            } else {
                ""
            }
        );
        found.notes(fault, format!("{case} {away:?}: {itself:?}, {given:?}"));
    }
    *lock(&case.node.out) = None;
}

/// A folder of the person has a link that leads to itself and two that lead to each other. The system refuses those three, and
/// that is no word on the others beside them.
#[test]
fn a_link_that_leads_round_hides_nothing_that_lies_beside_it() {
    let (roles, node) = ("/home/dev/.hive/roles", Node::new(System::Linux));
    let mut holds = Holds::from([(node.spot("/srv/till"), Is::Folder)]);
    for (name, to) in [
        ("a.md", None),
        ("all.md", Some("a.md")),
        ("far", Some("/srv/till")),
        ("fro", Some("to")),
        ("round.md", Some("round.md")),
        ("to", Some("/home/dev/.hive/roles/fro")),
    ] {
        let is = to.map_or(Is::File("*".into()), |to| Is::Link(to.into()));
        holds.insert(node.spot(&format!("{roles}/{name}")), is);
    }
    let case = Case {
        land: &LINUX,
        number: 0,
        node: Arc::new(node),
        holds: Arc::new(holds),
        path: roles.into(),
        beside: "/work/files",
        puts: None,
    };
    case.node.begins(&case.holds, None);
    let given = case.says(&Question::Items(roles.into()));
    let Ok(Answer::Items(items)) = &given else {
        panic!("{given:?}: {WORLD}");
    };
    let items = items
        .iter()
        .map(|one| (&*one.name, one.folder, one.stamp.is_some()));
    let says = [
        ("a.md", false, true),
        ("all.md", false, true),
        ("far", true, false),
        ("fro", false, false),
        ("round.md", false, false),
        ("to", false, false),
    ];
    assert_eq!(items.collect::<Vec<_>>(), says, "{WORLD}");
    // Nobody waits for one of the three either, nor for what is asked below it.
    for at in ["round.md", "round.md/deep", "to", "fro/deep"] {
        for asked in each_about(&Path::new(roles).join(at)) {
            let given = case.says(&asked);
            assert!(given.is_ok(), "{asked:?}, {given:?}: {WORLD}");
        }
    }
}

type Asks = fn(&Case, &mut Found);

/// The nodes of a land with these numbers, by so many threads.
fn many(asks: Asks, land: &'static Land, numbers: Range<u64>, steps: usize, threads: u64) -> Found {
    let of = |first: u64| {
        let step = usize::try_from(threads).expect("a small number");
        let numbers = (numbers.start + first..numbers.end).step_by(step);
        let cases = numbers.map(|number| Case::new(land, number, steps));
        let mut found = Found::default();
        for case in cases.filter(|case| !case.climbs_from_a_volume()) {
            asks(&case, &mut found);
        }
        found
    };
    let mut found = Found::default();
    std::thread::scope(|scope| {
        let begun: Vec<_> = (0..threads)
            .map(|first| scope.spawn(move || of(first)))
            .collect();
        for one in begun {
            found.adds(one.join().expect("it runs to its end"));
        }
    });
    found
}

/// As many threads as a machine of the forge has cores.
const THREADS: u64 = 4;

#[test]
fn no_reading_asks_another_machine_by_a_link_of_a_repository() {
    for land in LANDS {
        let found = many(by_one_reading, land, 0..600, 5, THREADS);
        found.is_right(land);
        // Each kind of question had an answer in some of them.
        assert!(found.answered.values().all(|count| *count > 10), "{found}");
    }
}

#[test]
fn a_session_is_filed_by_what_the_ingest_finds() {
    let mut waits = 0;
    for land in LANDS {
        let found = many(by_a_session, land, 0..600, 5, THREADS);
        found.is_right(land);
        // Many of them lie in a checkout, and few wait.
        assert!(found.answered["Reported"] > 10, "{found}");
        assert!(found.waits < found.nodes / 10, "{found}");
        waits += found.waits;
    }
    assert!(waits > 20, "{waits} of all lands");
}

#[test]
fn a_session_of_a_transcript_is_filed_by_what_the_ingest_finds() {
    for land in LANDS {
        let found = many(by_a_transcript, land, 0..600, 5, THREADS);
        found.is_right(land);
        assert!(found.answered["Reported"] > 10, "{found}");
    }
}

#[test]
fn a_session_waits_for_no_final_path_that_its_driver_never_gives() {
    for land in LANDS {
        let found = many(by_a_session_without_a_final_path, land, 0..600, 5, THREADS);
        found.is_right(land);
        assert!(found.nodes > 300, "{found}");
    }
}

/// The search of the ingest finds a folder of which the walk of the picture can say nothing. The way of the person leads over
/// two links to a folder whose name is that of a device: the walk says that a link leads nowhere there, and the search finds a
/// checkout. Or it leads to a name that ends in a space, which the long form of Windows alone names: the search finds the
/// folder without a checkout. The session is filed so, and does not wait for good.
#[test]
fn a_session_does_not_wait_where_the_ingest_finds_its_folder() {
    let of_a_device = vec![
        (r"\\birch\own\aux", Is::Link(r"C:\mono\pkg\a".into())),
        (r"\\birch\c$\mono\pkg\a\aux\a", Is::Folder),
        (
            r"\\birch\c$\mono\pkg\a\aux\.git",
            Is::File(r"gitdir: \??\D:\till".to_owned() + "\n"),
        ),
    ];
    let of_a_space = vec![
        (r"C:\users\dev\b", Is::Link(r"\\?\C:\work\shop\a ".into())),
        (r"C:\work\shop\a \.git", Is::Folder),
        (r"C:\work\shop\a \parts", Is::Folder),
    ];
    for (path, puts, in_a_checkout) in [
        (r"C:\users\dev\far\aux\aux\a", of_a_device, 1),
        (r"C:\users\dev\b\parts", of_a_space, 0),
    ] {
        let mut node = Node::new(System::Windows);
        node.person = node.spot(WINDOWS.person);
        node.homes = vec![node.spot(r"C:\users\dev\.hive")];
        let mut holds = WINDOWS.held_by(&node);
        for (at, is) in puts {
            holds.insert(node.spot(at), is);
        }
        let case = Case {
            land: &WINDOWS,
            number: 0,
            node: Arc::new(node),
            holds: Arc::new(holds),
            path: path.into(),
            beside: r"C:\work\files",
            puts: None,
        };
        case.node.begins(&case.holds, None);
        let mut found = Found::default();
        by_a_session(&case, &mut found);
        found.is_right(&WINDOWS);
        let of = (found.waits, found.answered["Reported"]);
        assert_eq!(of, (0, in_a_checkout), "{found}");
    }
}

#[test]
fn nor_does_one_in_which_a_pull_comes() {
    for land in LANDS {
        many(by_one_reading_and_a_pull, land, 0..60, 3, THREADS).is_right(land);
    }
}

#[test]
fn nor_does_one_in_which_something_goes_away_and_nothing_is_gone_then() {
    for land in LANDS {
        many(by_one_reading_and_a_loss, land, 0..60, 3, THREADS).is_right(land);
    }
}

#[test]
fn nor_does_one_in_which_something_is_away_for_a_moment() {
    for land in LANDS {
        many(by_one_reading_and_a_return, land, 0..60, 3, THREADS).is_right(land);
    }
}

#[test]
fn nor_does_the_picture_after_a_pull() {
    for land in LANDS {
        many(by_the_picture, land, 0..100, 4, THREADS).is_right(land);
    }
}

#[test]
#[ignore = "by hand, after a change to how the picture walks or asks: as many nodes as its variables say, of longer ways"]
fn every_way_that_many_nodes_have() {
    let of = |name: &str, or: u64| {
        let value = std::env::var(name).ok();
        value.map_or(or, |value| value.parse().expect("a number"))
    };
    let (nodes, steps) = (of("HIVE_MAZE_NODES", 10_000), of("HIVE_MAZE_STEPS", 4));
    let (from, threads) = (
        of("HIVE_MAZE_FROM", 1_000),
        of("HIVE_MAZE_THREADS", THREADS),
    );
    let steps = usize::try_from(steps).expect("a small number");
    let mut is_right = true;
    for land in LANDS {
        let of_a_way: [(&str, Asks, u64); 7] = [
            ("one reading", by_one_reading, nodes),
            ("a session", by_a_session, nodes),
            (
                "a session without a final path",
                by_a_session_without_a_final_path,
                nodes,
            ),
            (
                "one reading and a pull",
                by_one_reading_and_a_pull,
                nodes / 50,
            ),
            (
                "one reading and a loss",
                by_one_reading_and_a_loss,
                nodes / 50,
            ),
            (
                "one reading and a return",
                by_one_reading_and_a_return,
                nodes / 50,
            ),
            ("the picture", by_the_picture, nodes / 10),
        ];
        for (name, asks, nodes) in of_a_way {
            let found = many(asks, land, from..from + nodes, steps, threads);
            println!("{}, {name}: {found}", land.name);
            is_right &= found.faults.is_empty();
        }
    }
    assert!(is_right, "the faults stand above: {WORLD}");
}
