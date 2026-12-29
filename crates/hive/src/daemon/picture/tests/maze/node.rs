//! A node that a test plays, with every link that may stand on a way and every way in which a system reads a path.
//!
//! It is written a second time and by itself, so that it does not go by what it judges: of the walks of the picture and of
//! the registry nothing is used here. The search of the ingest is copied from `hive_store::ingest::places`, over this node.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::OnceLock;

use hive_core::place::links::Way;
use hive_core::time::Timestamp;
use hive_registry::file::{MARKS, NotAFile};

use super::super::*;

/// Where something lies: the root, and each name as the system keeps it. The root is empty on macOS and Linux, and on
/// Windows a drive `C:`, a share `\\server\share`, the volume `V:` or the distribution `wsl`.
pub(super) type Spot = Vec<String>;

pub(super) type Holds = BTreeMap<Spot, Is>;

/// What lies at a spot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Is {
    Folder,
    File(String),
    Link(String),
    /// Nobody may look at it.
    Closed,
}

/// A volume without a letter.
pub(super) const VOLUME: &str = r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}";

pub(super) const WSL: &str = "wsl";

/// The device behind each share of Windows.
const SHARES: &str = r"GLOBALROOT\Device\Mup\";

/// The short name of Windows for a long one.
const SHORT: (&str, &str) = ("longna~1", "long name");

/// When a pull comes, counted by the questions to the disk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum When {
    /// After this one was answered.
    Answered(usize),
    /// While this one is out, which then gives up.
    GivesUp(usize),
}

/// What a pull puts there.
pub(super) struct Pull {
    pub(super) when: When,
    pub(super) puts: Vec<(Spot, Is)>,
    /// How many milliseconds the clock goes on with it.
    pub(super) takes: u64,
}

/// How something is away.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Away {
    /// The system gives up each question for it.
    GivesUp,
    /// It is a drive, and the system says that nothing is there.
    Drive,
    /// The server is not there, which Windows says by a number.
    Server,
    /// It is a volume that was mounted there, and leaves an empty folder.
    Unmounted,
}

/// What goes away in the middle, at a question to the disk.
#[derive(Clone, Debug)]
pub(super) struct Out {
    pub(super) at: Spot,
    pub(super) how: Away,
    pub(super) from: usize,
    /// The question at which it is back.
    pub(super) until: usize,
    /// How many milliseconds the clock goes on as it goes, and as it is back.
    pub(super) takes: [u64; 2],
}

impl Out {
    fn is_out(&self, count: usize) -> bool {
        (self.from..self.until).contains(&count)
    }
}

/// A question to the disk.
pub(super) struct Asked {
    pub(super) path: String,
    pub(super) who: &'static str,
    /// The machines to which the way of the system comes.
    pub(super) machines: Vec<String>,
    /// The links that the system follows on it, but for a volume that is mounted in a folder.
    pub(super) links: Vec<Spot>,
    /// What lay on the node then.
    pub(super) holds: Arc<Holds>,
    /// It is one of the ingest, in the search in which the pull came or what was away is back. That search asks on by itself.
    pub(super) is_late: bool,
    /// It is one of the reading in which the pull came, and less than [`WITHIN`] behind it.
    pub(super) is_soon: bool,
    /// It goes to what is told to go away ([`Node::out`]).
    pub(super) is_to_the_lost: bool,
    /// The system followed a link of the person whose text nobody else reads, and met another one before its end.
    pub(super) is_unseen: bool,
}

/// How far a way is gone.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Goes {
    /// To its end.
    Through,
    /// To its last name, which is not followed.
    Itself,
    /// To the first link of a repository.
    ToARepository,
}

/// The way of the system to a path.
#[derive(Default, Clone)]
pub(super) struct Went {
    /// `None` where it is no path, where it stopped at a link, and where it goes round.
    pub(super) end: Option<Spot>,
    /// A distribution of WSL follows what is left of it.
    pub(super) is_in_wsl: bool,
    pub(super) machines: Vec<String>,
    pub(super) links: Vec<Spot>,
    /// It came through something at which nobody may look, or to it by a distribution of WSL, of which Windows says no more there.
    pub(super) is_closed: bool,
    /// It goes round over its links and has no end.
    pub(super) is_round: bool,
    /// Nothing is there where one of its links leads.
    pub(super) is_nowhere: bool,
    is_unseen: bool,
    /// How many machines and links it came to where it first comes to what goes away. While that is away it ends there.
    lost: Option<(usize, usize)>,
}

pub(super) struct Node {
    pub(super) system: System,
    pub(super) holds: Mutex<Arc<Holds>>,
    pub(super) person: Spot,
    pub(super) homes: Vec<Spot>,
    /// The place from which on the driver gives no final path.
    pub(super) nameless: OnceLock<Spot>,
    pub(super) asked: Mutex<Vec<Asked>>,
    pub(super) clock: SimulatedClock,
    pub(super) pull: Mutex<Option<Pull>>,
    pub(super) out: Mutex<Option<Out>>,
    /// When the pull came, in the reading of now.
    pulled: Mutex<Option<Timestamp>>,
    pub(super) count: AtomicUsize,
    /// How many searches of the ingest began, and the one in which the pull came or what was away is back, or 0.
    searches: AtomicUsize,
    pulled_in: AtomicUsize,
}

/// The number of an error by which a driver says that it does not know what it was asked for: 1 on Windows, and ENOTTY elsewhere.
const NO_FUNCTION: i32 = if cfg!(windows) { 1 } else { 25 };

thread_local! {
    /// The search of the ingest that runs on this thread, or 0, and whether it went through what nobody else sees.
    static SEARCH: Cell<(usize, bool)> = const { Cell::new((0, false)) };
}

impl Node {
    pub(super) fn new(system: System) -> Self {
        Self {
            system,
            holds: Mutex::default(),
            person: Vec::new(),
            homes: Vec::new(),
            nameless: OnceLock::new(),
            asked: Mutex::default(),
            clock: SimulatedClock::new("2026-03-01T09:00:00.000Z".parse().expect("a time")),
            pull: Mutex::default(),
            out: Mutex::default(),
            pulled: Mutex::default(),
            count: AtomicUsize::new(0),
            searches: AtomicUsize::new(0),
            pulled_in: AtomicUsize::new(0),
        }
    }

    /// The final path of what stands at `spot`.
    fn final_path(&self, spot: &Spot) -> io::Result<String> {
        if self
            .nameless
            .get()
            .is_some_and(|from| spot.starts_with(from))
        {
            // The error of a driver that knows no such function, of which no rule knows anything.
            return Err(io::Error::from_raw_os_error(NO_FUNCTION));
        }
        Ok(self.text(spot))
    }

    fn is_windows(&self) -> bool {
        self.system == System::Windows
    }

    pub(super) fn slash(&self) -> char {
        if self.is_windows() { '\\' } else { '/' }
    }

    /// Sets what lies there and when the pull comes, and forgets what was asked.
    pub(super) fn begins(&self, holds: &Arc<Holds>, pull: Option<Pull>) {
        *lock(&self.holds) = Arc::clone(holds);
        *lock(&self.pull) = pull;
        self.count.store(0, Ordering::SeqCst);
        self.pulled_in.store(0, Ordering::SeqCst);
        self.reads_anew();
        lock(&self.asked).clear();
    }

    /// Another reading begins, which knows nothing of what the one before met.
    pub(super) fn reads_anew(&self) {
        *lock(&self.pulled) = None;
    }

    /// Puts something there in the place of what lay there.
    pub(super) fn lands(&self, puts: Vec<(Spot, Is)>) {
        let mut holds = lock(&self.holds);
        let holds = Arc::make_mut(&mut holds);
        for (spot, is) in puts {
            holds.retain(|one, _| !one.starts_with(&spot));
            holds.insert(spot, is);
        }
    }

    /// A path as the system reads it: the root and the names.
    fn reads(&self, path: &str) -> Option<(String, Vec<String>)> {
        if !self.is_windows() {
            let path = path.replace('\\', "/");
            let names = path.strip_prefix('/')?.split('/');
            let names = names.filter(|name| !name.is_empty() && *name != ".");
            return Some((String::new(), names.map(str::to_owned).collect()));
        }
        let mut body = path.replace(VOLUME, r"\\?\V:");
        let starts = |body: &str, start: &str| body.strip_prefix(start).map(str::to_owned);
        let as_it_is = starts(&body, r"\\?\").or_else(|| starts(&body, r"\??\"));
        let is_as_it_is = as_it_is.is_some();
        if let Some(below) = as_it_is.or_else(|| starts(&body, r"\\.\")) {
            let share = starts(&below, r"UNC\").or_else(|| starts(&below, SHARES));
            body = share.map_or(below, |share| format!(r"\\{share}"));
        }
        if !is_as_it_is {
            body = body.replace('/', r"\");
        }
        let (root, names) = if let Some(share) = body.strip_prefix(r"\\") {
            let (server, rest) = share.split_once('\\')?;
            let (share, rest) = rest.split_once('\\').unwrap_or((rest, ""));
            let is_wsl = |of: &&str| server.eq_ignore_ascii_case(of);
            let root = if ["wsl.localhost", "wsl$"].iter().any(is_wsl) {
                WSL.to_owned()
            } else if server == "localhost" && share == "c$" {
                // A drive of this node, by the name of its share.
                "C:".to_owned()
            } else {
                format!(r"\\{server}\{share}").to_lowercase()
            };
            (root, rest)
        } else {
            let (drive, rest) = body.split_once('\\').unwrap_or((&body, ""));
            (drive.ends_with(':').then(|| drive.to_uppercase())?, rest)
        };
        // Windows opens nothing by a name with a slash.
        if is_as_it_is && names.contains('/') {
            return None;
        }
        let names = names.split('\\').filter(|name| !name.is_empty());
        if is_as_it_is {
            return Some((root, names.map(str::to_owned).collect()));
        }
        let mut read: Vec<String> = Vec::new();
        for name in names {
            match name {
                "." => {}
                ".." => drop(read.pop()),
                _ => read.push(name.to_owned()),
            }
        }
        // One dot goes from the end of a name on the way, and each dot and blank from the end of the last one.
        let last = read.pop();
        for name in &mut read {
            if name.ends_with('.') {
                name.pop();
            }
        }
        let last = last.map(|last| last.trim_end_matches(['.', ' ']).to_owned());
        read.extend(last.filter(|last| !last.is_empty()));
        Some((root, read))
    }

    /// A name below `at` as the system keeps it, which reads two cases of a letter as one but in a distribution of WSL.
    fn keeps(&self, at: &Spot, name: &str) -> String {
        if self.system == System::Linux || at[0] == WSL {
            return name.to_owned();
        }
        let name = name.to_lowercase();
        if self.is_windows() && name == SHORT.0 {
            return SHORT.1.to_owned();
        }
        name
    }

    /// The spot of a path without a link.
    pub(super) fn spot(&self, path: &str) -> Spot {
        let (root, names) = self.reads(path).expect("a whole path");
        let mut spot = vec![root];
        for name in names {
            if name == ".." {
                spot.truncate((spot.len() - 1).max(1));
            } else {
                let name = self.keeps(&spot, &name);
                spot.push(name);
            }
        }
        spot
    }

    /// The path of a spot.
    pub(super) fn text(&self, spot: &Spot) -> String {
        if !self.is_windows() {
            return format!("/{}", spot[1..].join("/"));
        }
        let root = match spot[0].as_str() {
            WSL => r"\\wsl.localhost\deb",
            "V:" => VOLUME,
            root => root,
        };
        format!(r"{root}\{}", spot[1..].join(r"\"))
    }

    /// The other machine on which something lies.
    pub(super) fn machine(&self, spot: &Spot) -> Option<String> {
        if let Some(share) = spot[0].strip_prefix(r"\\") {
            return share.split('\\').next().map(str::to_owned);
        }
        if self.is_windows() && spot[0] != WSL {
            return None;
        }
        // A star stands for each name of a folder.
        let name = |at: usize| spot.get(at).map(String::as_str).filter(|name| *name != "*");
        let is_mac = self.system == System::MacOs;
        let first = name(1)?;
        if ["net", "afs"].contains(&first) || is_mac && first == "home" {
            return name(2).map(|machine| format!("{first}/{machine}"));
        }
        if is_mac && first == "network" && name(2) == Some("servers") {
            return name(3).map(|machine| format!("servers/{machine}"));
        }
        None
    }

    /// Whether a repository keeps what lies there: one above it that is not the person's folder and in which no home lies, but
    /// for one that lies in that home. The way to a home is the person's.
    pub(super) fn is_kept(&self, holds: &Holds, spot: &Spot) -> bool {
        if self.homes.iter().any(|home| home.starts_with(spot)) {
            return false;
        }
        (1..spot.len()).any(|names| {
            let top = &spot[..names];
            let is_around = |home: &Spot| home.starts_with(top) && spot.starts_with(home);
            top != self.person
                && !self.homes.iter().any(is_around)
                && MARKS.iter().any(|mark| {
                    let mark = [top, &[(*mark).to_owned()]].concat();
                    Self::is_something(holds, &mark)
                })
        })
    }

    /// Whether something lies there or below.
    pub(super) fn is_something(holds: &Holds, spot: &Spot) -> bool {
        let mut from = holds.range(spot.clone()..);
        from.next().is_some_and(|(one, _)| one.starts_with(spot))
    }

    fn is_there(&self, holds: &Holds, spot: &Spot) -> bool {
        // Each name below an automounted folder is a machine, and a test knows of no mark there. Nothing is below a file.
        let is_below_a_file =
            || (1..spot.len()).any(|names| matches!(holds.get(&spot[..names]), Some(Is::File(_))));
        let is_a_machine = || {
            self.machine(spot).is_some()
                && !spot[spot.len() - 1].starts_with('.')
                && !is_below_a_file()
        };
        spot.len() == 1 || Self::is_something(holds, spot) || is_a_machine()
    }

    /// The way of the system to a path, link by link.
    pub(super) fn goes(&self, holds: &Holds, path: &str, how: Goes) -> Went {
        let mut went = Went::default();
        let Some((root, names)) = self.reads(path) else {
            return went;
        };
        let mut rest = VecDeque::from(names);
        let mut at: Spot = vec![root];
        went.is_in_wsl = at[0] == WSL;
        self.notes(&mut went, &at);
        // How many names are left behind the text of a link that the system alone reads. What the first one of them means, that
        // text says too.
        let mut unread: Option<usize> = None;
        // How many are left behind the text of the first link whose names are not all gone through.
        let mut led: Option<usize> = None;
        while let Some(name) = rest.pop_front() {
            if led.is_some_and(|led| rest.len() < led) {
                went.is_nowhere |= !self.is_there(holds, &at);
                led = None;
            }
            if name == ".." {
                // macOS and Linux go up from a folder that is there.
                if !self.is_windows() && at.len() > 1 && !self.is_there(holds, &at) {
                    return went;
                }
                if at.len() > 1 {
                    at.pop();
                }
                continue;
            }
            let folder = at.clone();
            at.push(self.keeps(&folder, &name));
            if at == [WSL, "mnt", "c"] {
                at = vec!["C:".to_owned()];
                continue;
            }
            let is_new = self.notes(&mut went, &at);
            went.is_unseen |= is_new && unread.is_some_and(|left| rest.len() + 1 >= left);
            went.is_closed |=
                holds.get(&at) == Some(&Is::Closed) && (went.is_in_wsl || !rest.is_empty());
            let Some(Is::Link(text)) = holds.get(&at) else {
                continue;
            };
            if how == Goes::Itself && rest.is_empty() {
                break;
            }
            if how == Goes::ToARepository && !is_a_volume(text) && self.is_kept(holds, &at) {
                return went;
            }
            unread = unread.filter(|left| rest.len() >= *left);
            went.is_unseen |= unread.is_some();
            // The server of a share goes through a link there by its own drives, and of a device no path is made.
            let is_of_the_server = at[0].starts_with(r"\\") && text.starts_with('\\')
                || at[0].starts_with(r"\\") && text.contains(':');
            if is_of_the_server || text.contains(SHARES) {
                unread = unread.or(Some(rest.len()));
            }
            went.links.push(at.clone());
            if went.links.len() > 40 {
                went.is_round = true;
                return went;
            }
            led = led.or(Some(rest.len()));
            let Some((from, names)) = self.leads(&mut went, folder, text) else {
                return went;
            };
            at = from;
            self.notes(&mut went, &at);
            for name in names.into_iter().rev() {
                rest.push_front(name);
            }
        }
        went.is_nowhere |= led.is_some() && !self.is_there(holds, &at);
        went.end = Some(at);
        went
    }

    /// Notes the machine on which something lies, and says whether it is a new one.
    fn notes(&self, went: &mut Went, at: &Spot) -> bool {
        let machine = self.machine(at);
        let is_new = |machine: &String| !went.machines.contains(machine);
        let machine = machine.filter(is_new);
        let is_new = machine.is_some();
        went.machines.extend(machine);
        if went.lost.is_none() && self.is_lost(at) {
            went.lost = Some((went.machines.len(), went.links.len()));
        }
        is_new
    }

    /// Whether something lies on what goes away. A volume leaves the folder where it was mounted.
    fn is_lost(&self, at: &Spot) -> bool {
        let is_on =
            |out: &Out| at.starts_with(&out.at) && (out.how != Away::Unmounted || *at != out.at);
        lock(&self.out).as_ref().is_some_and(is_on)
    }

    /// From where the text of a link in `folder` goes on, and through which names.
    fn leads(&self, went: &mut Went, folder: Spot, text: &str) -> Option<(Spot, Vec<String>)> {
        let names = |text: &str, by: &[char]| -> Vec<String> {
            let names = text.split(by);
            let names = names.filter(|name| !name.is_empty() && *name != ".");
            names.map(str::to_owned).collect()
        };
        // The distribution follows a link itself, and sees a drive below `/mnt`.
        if went.is_in_wsl {
            let text = match text.split_once(r":\") {
                Some((_, below)) => format!("/mnt/c/{}", below.replace('\\', "/")),
                None => text.replace('\\', "/"),
            };
            if text.starts_with("//") {
                return None;
            }
            let from = if text.starts_with('/') {
                vec![WSL.to_owned()]
            } else {
                folder
            };
            return Some((from, names(&text, &['/'])));
        }
        if let Some((mut root, names)) = self.reads(text) {
            // The server of a share reads a drive as one of its own.
            if let Some(share) = folder[0].strip_prefix(r"\\")
                && let Some(drive) = root.strip_suffix(':')
            {
                let server = share.split('\\').next().unwrap_or_default();
                root = format!(r"\\{server}\{}$", drive.to_lowercase());
            }
            went.is_in_wsl = root == WSL;
            return Some((vec![root], names));
        }
        // Windows opens nothing by a text in the form of a canonical path that is none.
        if self.is_windows() && (text.starts_with(r"\\?\") || text.starts_with(r"\??\")) {
            return None;
        }
        if self.is_windows() && text.starts_with(['\\', '/']) {
            return Some((vec![folder[0].clone()], names(text, &['\\', '/'])));
        }
        if self.is_windows()
            && let Some((drive, below)) = text.split_once(':')
        {
            let drive = format!("{}:", drive.to_uppercase());
            return Some((vec![drive], names(below, &['\\'])));
        }
        Some((folder, names(text, &['/', '\\'])))
    }

    /// The machines to which a path leads before its first link of a repository.
    pub(super) fn may_ask(&self, holds: &Holds, path: &str) -> Vec<String> {
        self.goes(holds, path, Goes::ToARepository).machines
    }

    fn asks(
        &self,
        path: &Path,
        how: Goes,
        who: &'static str,
    ) -> io::Result<(io::Result<Standing>, Went, Arc<Holds>)> {
        let path = path.to_str().expect("a text").to_owned();
        let path = if self.is_windows() {
            path
        } else {
            path.replace('\\', "/")
        };
        let holds = Arc::clone(&lock(&self.holds));
        let went = self.goes(&holds, &path, how);
        let is_the_ingest = who.starts_with("the ingest");
        let (search, was_unseen) = SEARCH.get();
        let is_unseen = went.is_unseen || is_the_ingest && was_unseen;
        SEARCH.set((search, is_unseen));
        let is_a_link =
            |link: &&Spot| !matches!(holds.get(*link), Some(Is::Link(to)) if is_a_volume(to));
        let count = self.count.fetch_add(1, Ordering::SeqCst) + 1;
        let is_out = |out: &Out| out.is_out(count);
        let lost = went
            .lost
            .filter(|_| lock(&self.out).as_ref().is_some_and(is_out));
        let (machines, links) = lost.unwrap_or((went.machines.len(), went.links.len()));
        let links = went.links.iter().take(links);
        lock(&self.asked).push(Asked {
            path,
            who,
            machines: went.machines[..machines].to_vec(),
            links: links.filter(is_a_link).cloned().collect(),
            holds: Arc::clone(&holds),
            is_unseen,
            is_late: is_the_ingest && search > 0 && self.pulled_in.load(Ordering::SeqCst) == search,
            is_soon: lock(&self.pulled).is_some_and(|at| self.is_soon(at)),
            is_to_the_lost: went.lost.is_some(),
        });
        if let Some(out) = &*lock(&self.out) {
            for (at, takes) in [out.from, out.until].into_iter().zip(out.takes) {
                self.takes(if at == count { takes } else { 0 });
            }
            if count == out.until {
                self.pulled_in.store(search, Ordering::SeqCst);
            }
            if went.lost.is_some() && out.is_out(count) {
                return match out.how {
                    Away::GivesUp => Err(io::ErrorKind::TimedOut.into()),
                    Away::Server => Err(io::Error::from_raw_os_error(53)),
                    Away::Drive | Away::Unmounted => {
                        let went = Went { end: None, ..went };
                        Ok((Err(io::ErrorKind::NotFound.into()), went, holds))
                    }
                };
            }
        }
        let mut pull = lock(&self.pull);
        let is_now = |pull: &mut Pull| matches!(pull.when, When::Answered(at) | When::GivesUp(at) if at == count);
        if let Some(Pull { when, puts, takes }) = pull.take_if(is_now) {
            *lock(&self.pulled) = Some(self.clock.now());
            self.takes(takes);
            self.lands(puts);
            self.pulled_in.store(search, Ordering::SeqCst);
            if when == When::GivesUp(count) {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        Ok((self.stood(&holds, &went), went, holds))
    }

    /// The clock goes on by so many milliseconds.
    pub(super) fn takes(&self, millis: u64) {
        let by = hive_core::time::Duration::from_millis(millis);
        let _ = self.clock.advance(by.expect("a time"));
    }

    /// Whether what a walk met at `at` counts still.
    fn is_soon(&self, at: Timestamp) -> bool {
        let gone = self.clock.now().since(at).expect("it goes on alone");
        u128::from(gone.as_millis()) < WITHIN.as_millis()
    }

    fn stood(&self, holds: &Holds, went: &Went) -> io::Result<Standing> {
        let nothing = || io::Error::from(io::ErrorKind::NotFound);
        let end = went.end.as_ref().ok_or_else(nothing)?;
        match holds.get(end) {
            Some(Is::Closed) => Err(io::ErrorKind::PermissionDenied.into()),
            Some(Is::Link(_)) if went.is_in_wsl => {
                Err(io::Error::other("a link that Windows does not read"))
            }
            Some(Is::Link(to)) => Ok(Standing::Link(to.into())),
            Some(Is::File(bytes)) => Ok(Standing::File(stamp(bytes))),
            Some(Is::Folder) => Ok(Standing::Folder),
            None if self.is_there(holds, end) => Ok(Standing::Folder),
            None => Err(nothing()),
        }
    }
}

/// Whether the text of a link is a whole volume, which is mounted there.
pub(super) fn is_a_volume(text: &str) -> bool {
    text.trim_end_matches('\\') == VOLUME
}

fn stamp(bytes: &str) -> Stamp {
    Stamp {
        len: bytes.len() as u64,
        modified: None,
        identity: None,
    }
}

impl Files for Node {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.entries(folder)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.lists(folder, "entries")
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        let (stood, ..) = self.asks(file, Goes::Through, "stamp")?;
        match stood {
            Ok(Standing::File(stamp)) => Ok(Some(stamp)),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Err(error),
            _ => Ok(None),
        }
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        let (_, went, holds) = self.asks(file, Goes::Through, "read")?;
        match went.end.and_then(|end| holds.get(&end).cloned()) {
            Some(Is::File(bytes)) => Ok(bytes.into()),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        let (_, went, holds) = self.asks(file, Goes::Itself, "read_here")?;
        match went.end.and_then(|end| holds.get(&end).cloned()) {
            Some(Is::File(bytes)) => Ok(bytes.into()),
            Some(_) => Err(NotAFile::error()),
            None => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let (stood, went, _) = self.asks(path, Goes::Through, "canonical")?;
        match stood {
            Err(error)
                if [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied]
                    .contains(&error.kind()) =>
            {
                Err(error)
            }
            _ => {
                let end = went.end.expect("something stands there");
                Ok(self.final_path(&end)?.into())
            }
        }
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.asks(path, Goes::Itself, "standing")?.0
    }
}

impl Node {
    fn lists(&self, folder: &Path, who: &'static str) -> io::Result<Vec<Item>> {
        // Windows is asked for the names below a folder by a path with a star.
        let below = folder.to_str().expect("a text").trim_end_matches('\\');
        let below = if self.is_windows() {
            PathBuf::from(format!(r"{below}\*"))
        } else {
            folder.to_owned()
        };
        let (_, went, holds) = self.asks(&below, Goes::Through, who)?;
        let Some(mut spot) = went.end else {
            return Ok(Vec::new());
        };
        if self.is_windows() {
            spot.pop();
        }
        if holds.get(&spot) == Some(&Is::Closed) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut items: Vec<Item> = Vec::new();
        for (one, is) in holds.range(spot.clone()..) {
            if !one.starts_with(&spot) {
                break;
            }
            let Some(name) = one.get(spot.len()) else {
                continue;
            };
            if items.iter().any(|item| item.name == *name) {
                continue;
            }
            let is = if one.len() == spot.len() + 1 {
                is
            } else {
                &Is::Folder
            };
            let is_a_link = matches!(is, Is::Link(_));
            items.push(Item {
                name: name.clone(),
                lossy: false,
                link: is_a_link && !went.is_in_wsl,
                folder: *is == Is::Folder,
                stamp: match is {
                    Is::File(bytes) => Some(stamp(bytes)),
                    _ => None,
                },
            });
        }
        Ok(items)
    }
}

/// The search of the ingest.
impl Node {
    fn folder(&self, path: &str) -> Option<Folder> {
        let asked = self.asks(Path::new(path), Goes::Through, "the ingest, canonical");
        let (Ok(Standing::Folder), went, _) = asked.ok()? else {
            return None;
        };
        let folder = Folder::new(self.final_path(&went.end?).ok()?).ok()?;
        Spelling::of(self.system, &folder).folder().ok()
    }

    fn line(&self, path: &str) -> Option<String> {
        let how = if self.is_windows() {
            Goes::Through
        } else {
            Goes::Itself
        };
        let (_, went, holds) = self.asks(Path::new(path), how, "the ingest, line").ok()?;
        match holds.get(&went.end?)? {
            Is::File(bytes) => Some(bytes.lines().next()?.trim_end().to_owned()),
            _ => None,
        }
    }

    fn checkout_of(&self, resolved: &Spelling) -> Option<(Folder, Folder)> {
        if !resolved.may_be_asked(resolved) {
            return None;
        }
        let stands = |path: &str| Resolve::stands(self, path);
        let marked = resolved.ancestors().into_iter().filter_map(|folder| {
            let mark = folder.from_here(".git")?;
            mark.may_be_asked(&folder).then_some((folder, mark))
        });
        let mut marked = marked.filter(|(_, mark)| stands(mark.text()) != Stands::Nothing);
        let (top, mark) = marked.next()?;
        let leads = |path: &Spelling| path.way(&top, &stands);
        let common = match leads(&mark) {
            Way::To(folder, Stands::Folder) => folder,
            Way::To(file, Stands::File) => {
                let line = self.line(file.text())?;
                let named = top.from_here(line.strip_prefix("gitdir: ")?)?;
                let Way::To(worktree, Stands::Folder) = leads(&named) else {
                    return None;
                };
                match leads(&worktree.from_here("commondir")?) {
                    Way::To(file, Stands::File) => {
                        let common = worktree.from_here(&self.line(file.text())?)?;
                        let Way::To(common, _) = common.way(&worktree, &stands) else {
                            return None;
                        };
                        common
                    }
                    Way::Nothing => worktree,
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some((top.folder().ok()?, self.folder(common.text())?))
    }

    fn searches_for(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        let spelt = Spelling::of(self.system, folder);
        let resolved = self.through_wsl(spelt.text(), may).or_else(|| {
            let resolved = self.folder(spelt.text())?;
            let drive = self.through_wsl(resolved.as_str(), may);
            Some(drive.unwrap_or(resolved))
        });
        let Some(resolved) = resolved else {
            return Resolution::default();
        };
        let found = self.checkout_of(&Spelling::of(self.system, &resolved));
        let (checkout, repository) = found.unzip();
        Resolution {
            source: None,
            resolved: Some(resolved),
            checkout,
            repository,
        }
    }

    /// The folder of a drive that is seen through a distribution of WSL.
    fn through_wsl(&self, path: &str, may: &dyn Fn(&Folder) -> bool) -> Option<Folder> {
        let below = path.strip_prefix(r"\\wsl.localhost\deb\mnt\c")?;
        let shown = Folder::new(format!(r"C:\{}", below.trim_start_matches('\\')));
        let shown = shown.ok().filter(|shown| may(shown))?;
        let drive = self.folder(shown.as_str())?;
        // It holds what is in the one against what is in the other.
        for folder in [drive.as_str(), path] {
            let _ = self.lists(Path::new(folder), "the ingest, entries");
        }
        Some(drive)
    }
}

impl Resolve for Node {
    fn system(&self) -> System {
        self.system
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.resolve_where(folder, &|_| true)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        let search = self.searches.fetch_add(1, Ordering::SeqCst) + 1;
        SEARCH.set((search, false));
        let given = self.searches_for(folder, may);
        SEARCH.set((0, false));
        given
    }

    /// Below a distribution of WSL the ingest has the system follow a link.
    fn stands(&self, path: &str) -> Stands {
        let how = if path.starts_with(r"\\wsl.localhost\") {
            Goes::Through
        } else {
            Goes::Itself
        };
        let asked = self.asks(Path::new(path), how, "the ingest, stands");
        match asked.and_then(|(stood, ..)| stood) {
            Ok(Standing::Link(to)) => Stands::Link(to.to_str().expect("a text").to_owned()),
            Ok(Standing::Folder) => Stands::Folder,
            Ok(Standing::File(_)) => Stands::File,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Stands::Nothing,
            Err(_) => Stands::Other,
        }
    }
}
