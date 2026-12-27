//! What a launch takes up from its folder and from its profile, as `hive steer launch` shows it before the yes:
//! hooks that are not Hive's, servers, plugins and the like ([`hive_claude::launch::brings`]).
//!
//! The command does not know on which account the daemon places the session, so it looks at each profile on
//! which it may run: the default one, and the one of each account of the accounts file that has a login of its
//! own. A profile with several names is one entry with all of them. One that `hive setup` did not set up for
//! this home, or with whose settings no launch may start, is passed over, since the daemon refuses a launch
//! there in words of its own. The command looks by the function by which the daemon does (`said::look`), so one
//! folder has one print.
//!
//! What was said yes to before and did not change is not shown again (`daemon/launched/said.rs`). The list has
//! a line for each thing that a yes is asked for, with the file that brings it, and the variables of a file
//! have one line by their names. Where a yes was given before, what is new since then stands first, under words
//! of its own. The question shows [`LINES`] lines of a profile and counts the others by their kind, so that no
//! flood of one kind pushes the rest out of the window. The rules that allow some calls of a tool come last, as a
//! count with the first few: there may be hundreds, and nothing is asked for them.
//!
//! **The yes to the list is typed at a terminal.** `--yes`, a pipe and a file say yes to a launch and to no list:
//! where the list needs a yes they launch nothing, and the list is said whole ([`Brought::needs_a_yes`]). So
//! nothing that a session left in the folder goes on by a script that the person wrote before it. A yes is kept
//! before the launch is sent, since the daemon goes by it, and is taken back where the daemon did not take the
//! launch: so a launch that a session asks for leaves none. A command that is killed between the two leaves it,
//! and whoever may write to the home may write one.
//!
//! A command is shown as it is written, but for the word behind the name of a key, on the terminal of the person
//! whose file holds it. Signs of control are shown as such.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::adapter::harness;
use hive_claude::launch::brings::{Asks, Brings, Found, Kind};
use hive_claude::launch::env::DEFAULT_PROFILE;
use hive_core::account::AccountKind;
use hive_registry::kinds::accounts;
use hive_registry::registry::Snapshot;

use super::launch::Here;
use crate::cli::out::text::printable;
use crate::daemon::defined::OfFiles;
use crate::daemon::launched::said;
use crate::setup::harness::keeps;

/// The characters that a line of the list shows of a name or a command.
const WORDS_SHOWN: usize = 200;

/// The rules that the list names at the most.
const FEW: usize = 5;

/// The lines of things that need a yes which the question shows of one profile.
pub const LINES: usize = 50;

/// The last line of a list: what the yes is for, and what nobody looked at.
const LOOKED: &str = "Your yes counts for these too, and Hive asks again once one of them changes. It does not look at the text of a script or a module that one of them names, at the inside of an installed plugin, or at the servers that you added for yourself, which claude mcp list shows.\n";

/// What a launch in one folder brings on each profile that it may run on.
pub(super) struct Brought {
    home: PathBuf,
    workspace: PathBuf,
    on: Vec<On>,
}

/// What it brings on one profile.
struct On {
    profile: PathBuf,
    /// What the list calls it: `the default profile`, `the profile of the account studio`.
    names: Vec<String>,
    brings: Brings,
}

impl On {
    fn is_unread(&self) -> bool {
        self.brings.unread().next().is_some()
    }
}

impl Brought {
    /// Looks at the folder `workspace` and at the profiles that the files name. `here` says what is managed. A
    /// profile on which managed settings let no launch start is passed over: the daemon refuses it in its words.
    pub(super) fn of(
        files: &OfFiles,
        snapshot: &Snapshot,
        workspace: &Path,
        here: &Here<'_>,
    ) -> Self {
        let default = files.person().map(|person| person.join(DEFAULT_PROFILE));
        let default = default.map(|folder| ("the default profile".to_owned(), folder));
        let listed = accounts::of(snapshot)
            .into_iter()
            .flat_map(|file| &file.listed)
            .filter(|listed| listed.account.kind == AccountKind::Subscription);
        let listed = listed.filter_map(|listed| {
            let profile = (listed.profiles.iter()).find(|one| one.harness == harness())?;
            files.profile(&profile.config_dir)?;
            let folder = profile.config_dir.folder(files.person())?;
            let name = printable(listed.account.name.as_str()).into_owned();
            let name = format!("the profile of the account {name}");
            Some((name, PathBuf::from(folder.as_str())))
        });
        let mut on: Vec<On> = Vec::new();
        for (name, profile) in default.into_iter().chain(listed) {
            if let Some(known) = on.iter_mut().find(|one| one.profile == profile) {
                known.names.push(name);
                continue;
            }
            if !keeps(files.home(), &profile) {
                continue;
            }
            let policy = (here.policy)();
            let looked = said::look(files.home(), &profile, workspace, &here.managed, policy);
            if let Ok(brings) = looked {
                on.push(On {
                    profile,
                    names: vec![name],
                    brings,
                });
            }
        }
        Self {
            home: files.home().to_owned(),
            workspace: workspace.to_owned(),
            on,
        }
    }

    /// Whether the person said yes to what a launch on this profile brings, or it brings nothing of the kind.
    fn stands(&self, on: &On) -> bool {
        said::stands(&self.home, &on.profile, &self.workspace, &on.brings)
    }

    /// Whether the list holds something that waits for the yes of the person.
    pub(super) fn needs_a_yes(&self) -> bool {
        let mut on = self.on.iter();
        on.any(|on| matches!(on.brings.asks(), Asks::Print(_)) && !self.stands(on))
    }

    /// Whether the daemon starts no session here on any profile, since nobody knows what it would take up.
    pub(super) fn starts_nowhere(&self) -> bool {
        !self.on.is_empty() && self.on.iter().all(On::is_unread)
    }

    /// The list, or `None` where there is nothing to say yes to and nothing to mend. It shows `most` lines of
    /// each profile.
    pub(super) fn list(&self, most: usize) -> Option<String> {
        let mut words = String::new();
        for on in self.on.iter().filter(|on| !self.stands(on)) {
            let _ = writeln!(
                words,
                "Beside what Hive gives it, the session takes this up from the folder and from {}:",
                on.names.join(", which is ")
            );
            let new = said::new_lines(&self.home, &on.profile, &self.workspace, &on.brings);
            listed(&mut words, &on.brings, new.as_deref(), most);
        }
        if words.is_empty() {
            return None;
        }
        words.push_str(LOOKED);
        Some(words)
    }

    /// Keeps the yes of the person to the list, for each profile.
    pub(super) fn keep(&self) -> io::Result<Kept<'_>> {
        let mut kept = Kept {
            home: &self.home,
            names: Vec::new(),
        };
        for on in &self.on {
            match said::keep(&self.home, &on.profile, &self.workspace, &on.brings) {
                Ok(name) => kept.names.extend(name),
                Err(error) => {
                    // Nothing is launched, so the others are not to stand either.
                    let _ = kept.take_back();
                    return Err(error);
                }
            }
        }
        Ok(kept)
    }
}

/// The yeses that were kept for one launch, by their names.
pub(super) struct Kept<'a> {
    home: &'a Path,
    names: Vec<String>,
}

impl Kept<'_> {
    /// Takes them back.
    pub(super) fn take_back(self) -> io::Result<()> {
        let mut names = self.names.iter();
        names.try_for_each(|name| said::take_back(self.home, name))
    }
}

/// Writes a line of the list.
fn line(words: &mut String, name: &str, says: &str) {
    let _ = writeln!(words, "  {name:<12} {says}");
}

/// Writes the lines of what is brought on one profile, `most` of those that a yes is asked for. `new` are those
/// that the last yes did not hold, where there was one.
fn listed(words: &mut String, brings: &Brings, new: Option<&[&Found]>, most: usize) {
    for place in brings.unread() {
        let says = format!(
            "{}. No session starts there until it reads, or is gone",
            printable(place)
        );
        line(words, "does not read", &says);
    }
    let found = brings.found();
    let (asked, free): (Vec<&Found>, Vec<&Found>) = found.iter().partition(|one| one.is_asked_for);
    let mut left = most;
    match new {
        // Where something does not read there is no yes, so nothing is said of an earlier one.
        Some(new) if !brings.unread().any(|_| true) => {
            let (new, stood): (Vec<&Found>, Vec<&Found>) =
                asked.into_iter().partition(|one| new.contains(one));
            if new.is_empty() {
                words.push_str("  You said yes here before, and each of these lines stood there. What changed is behind one of them, as a value or the bytes of a file, or a line went away.\n");
            } else {
                words.push_str("  You said yes here before. New or changed since then:\n");
                lines(words, &new, &mut left);
                if !stood.is_empty() {
                    words.push_str("  As it was then:\n");
                }
            }
            lines(words, &stood, &mut left);
        }
        _ => lines(words, &asked, &mut left),
    }
    let holds = |kind| found.iter().any(|one| one.kind == kind);
    if holds(Kind::Variable) {
        line(
            words,
            "",
            "By a variable a shell or a program may take up a file or another program by itself.",
        );
    }
    if holds(Kind::Mod) {
        line(
            words,
            "",
            "A mod runs inside the harness, and may let a call through that Hive holds back.",
        );
    }
    for one in free.iter().filter(|one| one.kind == Kind::Managed) {
        line(words, name_of(one.kind), &shown(one));
    }
    let rules = free.into_iter().filter(|one| one.kind == Kind::Allowed);
    let rules = Vec::from_iter(rules.map(shown));
    let few = rules[..rules.len().min(FEW)].join(", ");
    let says = match rules.len() {
        0 => return,
        1 => format!("1 rule that allows some calls of a tool: {few}"),
        count => {
            let first = if count > FEW { ", the first" } else { "" };
            format!("{count} rules that allow some calls of a tool{first}: {few}")
        }
    };
    line(words, "and", &says);
}

/// Writes a line for each of `things`, `left` at the most, which it counts down, and one for each kind of the
/// others with their count. The things come in the order of their kinds.
fn lines(words: &mut String, things: &[&Found], left: &mut usize) {
    let (first, rest) = things.split_at(things.len().min(*left));
    *left -= first.len();
    for one in first {
        let says = format!("{}  ({})", shown(one), printable(&one.place));
        line(words, name_of(one.kind), &says);
    }
    for kind in rest.chunk_by(|one, next| one.kind == next.kind) {
        let says = format!(
            "{} more are not shown here. The same command with --yes says the whole list, and launches nothing",
            kind.len()
        );
        line(words, name_of(kind[0].kind), &says);
    }
}

/// The name or the command of a thing, cut where it is long.
fn shown(one: &Found) -> String {
    let words = printable(&one.words);
    let count = words.chars().count();
    if count <= WORDS_SHOWN {
        return words.into_owned();
    }
    let first: String = words.chars().take(WORDS_SHOWN).collect();
    format!("{first} ... ({count} characters in all)")
}

/// What a kind is called in the list.
fn name_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Mod => "mod",
        Kind::Hook => "hook",
        Kind::Server => "server",
        Kind::Plugin => "plugin",
        Kind::Marketplace => "marketplace",
        Kind::Mode => "mode",
        Kind::Variable => "variables",
        Kind::Setting => "setting",
        Kind::File => "file",
        Kind::Folder => "folder",
        Kind::Allowed => "allows",
        Kind::Managed => "managed",
    }
}
