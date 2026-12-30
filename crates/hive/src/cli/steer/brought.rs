//! What a launch takes up from its folder and from its profile, as `hive steer launch` shows it before the yes:
//! hooks that are not Hive's, servers, plugins and the like ([`hive_claude::launch::brings`]).
//!
//! The command does not know on which account the daemon places the session, so it looks at each profile on
//! which it may run: the default one, and the one of each account of the accounts file that has a login of its
//! own. A profile with several names is one entry with all of them. The command looks by the function by which the
//! daemon does (`said::look`), so one folder has one print.
//!
//! **What refuses a start.** The same function refuses the settings with which no launch may start, and gives
//! the file and the name of what stands in it, and no value. So does the daemon where `hive setup` did not set
//! the profile up for this home, or where its folder is gone. The command says that before it asks
//! ([`Brought::refusals`]), so a try shows it also while steer is off. Of a profile that was not set up it says
//! beside it what else refuses, as far as the function comes to that. The profile of an account that was not set
//! up is passed over. Where the daemon starts nothing the command asks nothing and sends nothing
//! ([`Brought::starts_nowhere`]).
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
//! **What nobody will see.** The daemon reads the conversation of a session that it launched in the folder of the
//! transcripts of its profile, and does not where another user may write into that folder. Then no reply is shown
//! and no request is counted, so the command says so before it asks ([`Brought::unseen`]). It is no refusal: the
//! session works all the same.
//!
//! A command is shown as it is written, but for the word behind the name of a key, on the terminal of the person
//! whose file holds it. Signs of control are shown as such.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::adapter::harness;
use hive_claude::launch::Refused;
use hive_claude::launch::brings::{Asks, Brings, Found, Kind};
use hive_claude::launch::env::DEFAULT_PROFILE;
use hive_core::account::AccountKind;
use hive_registry::kinds::accounts;
use hive_registry::registry::Snapshot;

use super::launch::Here;
use crate::cli::out::text::printable;
use crate::daemon::defined::OfFiles;
use crate::daemon::launched::{conversation, said};
use crate::setup::harness::keeps;

/// The characters that a line of the list shows of a name or a command.
const WORDS_SHOWN: usize = 200;

/// The rules that the list names at the most.
const FEW: usize = 5;

/// The lines of things that need a yes which the question shows of one profile.
pub const LINES: usize = 50;

/// The last line of a list: what the yes is for, and what nobody looked at.
const LOOKED: &str = "Your yes counts for these too, and Hive asks again once one of them changes. It does not look at the text of a script or a module that one of them names, at the inside of an installed plugin, or at the servers that you added for yourself, which claude mcp list shows.\n";

/// What the command says of the default profile where the home keeps no record of its setup, in the words of the
/// daemon (`daemon/launching/first.rs`).
pub(super) const SET_UP_FIRST: &str = "Hive did not set up the profile of Claude Code on which this session would run, so nothing would report it: run hive setup claude first, with --config-dir where it is not the default profile.";

/// What a launch in one folder brings on each profile that it may run on.
pub(super) struct Brought {
    home: PathBuf,
    workspace: PathBuf,
    /// The default profile, where the folder of the person is known.
    default: Option<PathBuf>,
    on: Vec<On>,
    refused: Vec<No>,
}

/// A profile on which no launch may start.
struct No {
    profile: PathBuf,
    names: Vec<String>,
    /// Whether the home keeps a record of its setup.
    is_set_up: bool,
    /// What the settings refuse.
    why: Option<Refused>,
}

/// Why the daemon starts no session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Nowhere {
    /// Something of what a session would take up does not read.
    Unread,
    /// The profile was not set up, or the settings let no launch start.
    Refused,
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
    /// Looks at the folder `workspace` and at the profiles that the files name. `here` says what is managed.
    pub(super) fn of(
        files: &OfFiles,
        snapshot: &Snapshot,
        workspace: &Path,
        here: &Here<'_>,
    ) -> Self {
        let default = files.person().map(|person| person.join(DEFAULT_PROFILE));
        let first = (default.clone()).map(|folder| ("the default profile".to_owned(), folder));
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
        let mut refused: Vec<No> = Vec::new();
        for (name, profile) in first.into_iter().chain(listed) {
            if let Some(known) = on.iter_mut().find(|one| one.profile == profile) {
                known.names.push(name);
                continue;
            }
            if let Some(known) = refused.iter_mut().find(|one| one.profile == profile) {
                known.names.push(name);
                continue;
            }
            let is_set_up = keeps(files.home(), &profile);
            if !is_set_up && default.as_ref() != Some(&profile) {
                continue;
            }
            let policy = (here.policy)();
            let looked = said::look(files.home(), &profile, workspace, &here.managed, policy);
            let names = vec![name];
            match looked {
                Ok(brings) if is_set_up => on.push(On {
                    profile,
                    names,
                    brings,
                }),
                looked => refused.push(No {
                    profile,
                    names,
                    is_set_up,
                    // One line says that it was not set up, and not two.
                    why: (looked.err()).filter(|why| is_set_up || *why != Refused::NotSetUp),
                }),
            }
        }
        Self {
            home: files.home().to_owned(),
            workspace: workspace.to_owned(),
            default,
            on,
            refused,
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

    /// Why the daemon starts no session here, or `None` where it may start one.
    ///
    /// It places each launch on the default profile, whatever accounts are listed, as long as the hub gives the
    /// router none of them (`NoneListed`, `daemon/hub/spawned.rs`). So that profile alone decides here, and this
    /// is the one place that says so. Once accounts are placed, a launch ends here where no profile is left.
    pub(super) fn starts_nowhere(&self) -> Option<Nowhere> {
        let default = self.default.as_ref()?;
        if self.refused.iter().any(|no| no.profile == *default) {
            return Some(Nowhere::Refused);
        }
        self.places_on()?.is_unread().then_some(Nowhere::Unread)
    }

    /// What the launch brings on the profile on which the daemon places it ([`Brought::starts_nowhere`]).
    fn places_on(&self) -> Option<&On> {
        let default = self.default.as_ref()?;
        self.on.iter().find(|on| on.profile == *default)
    }

    /// The line that says that Hive will show no reply of this session, and why, where its daemon would not read
    /// the conversation.
    pub(super) fn unseen(&self) -> Option<String> {
        let on = self.places_on()?;
        let why = conversation::refused(&on.profile)?;
        Some(format!(
            "Hive will show no reply of this session and count none of its requests: it does not read the conversations in {}, since {}. It reads them once that folder and each one above it are yours and no other user may write into them, but may pass over what was written there before, also of the sessions that you started yourself. The session works all the same.\n",
            printable(&conversation::transcripts(&on.profile).to_string_lossy()),
            printable(&why.to_string())
        ))
    }

    /// The lines of the profiles on which no launch may start, in the words of the daemon: that Hive did not set
    /// the profile up, and the file and the name of what refuses in the settings.
    pub(super) fn refusals(&self) -> String {
        let mut words = String::new();
        for no in &self.refused {
            if !no.is_set_up {
                let _ = writeln!(words, "{SET_UP_FIRST}");
            }
            if let Some(why) = &no.why {
                let _ = writeln!(
                    words,
                    "Hive starts no session on {}: {}.",
                    no.names.join(", which is "),
                    printable(&why.to_string())
                );
            }
        }
        words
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
