//! The fourth part of setup: the harness, through `hive setup claude` and nothing else.
//!
//! Setup does not write a file of Claude Code's configuration. It starts the installed binary with
//! `setup claude --config-dir <folder>` (block B12) for each profile, as a child with `HIVE_HOME`
//! set to the home of the layout, and gives the child's output and code through. That command
//! holds every rule of a profile: its record under `<home>/setup/claude/`, its backup, its refusal
//! of a profile that holds Hive's entries already (`AlreadySet`, which ends with 1).
//!
//! So that setup run again, and an upgrade, pass through that refusal, setup first reads, and
//! never writes, the `settings.json` of each profile, with block B12's own tests of an entry
//! (`hive_claude::setup::is_hives_own_handler` and `is_hives_own_status_line`, through [`super::joins`]
//! and [`Known`]), so a hook of another program that ends in Hive's words is no entry of Hive's:
//!
//! | The profile's settings | What setup does |
//! |---|---|
//! | no entry of Hive | `setup claude` |
//! | Hive's hook at every point that the adapter reads and Hive's status line, each naming the installed program and the home | nothing: [`Profile::Set`] |
//! | the same, and the hook at the end of a session has no `timeout`, as builds before 2026-12-30 wrote it ([`ends_with_no_limit`]) | as for the next, but where the status line cannot be put back: then nothing, and setup says so and goes on |
//! | Hive's entries, naming another program or home, or not at every point | `setup claude --undo`, then `setup claude`; nothing where the status line cannot be put back ([`standing`]), and setup says what comes first and ends with 1 |
//! | a file that is no JSON, or that `setup claude` refuses | the child's message, and setup ends with 1 |
//! | no folder of the profile | nothing, and setup says so |
//!
//! `setup claude` refuses a folder that is not there, and setup makes none: a folder of Claude
//! Code's is Claude Code's to make. A person who installs Claude Code after Hive runs `hive setup
//! claude` then, as the end of setup says, and `hive doctor` says so until they do. The harness's
//! own program is not needed.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use hive_claude::setup as entries;
use hive_core::id::ProfileKey;
use hive_core::place::{Folder, Spelling, System};

use super::binary::same_file;
use super::joins::{
    Files, OsFiles, home_node, is_hives_own_handler, is_hives_own_status_line, names_profile,
    profile_key, read_kept, read_kept_http, read_points, record_folder, remove_kept,
    runs_hives_line, wraps_hive,
};
use super::layout::Layout;
use super::shell;
use super::steps::Options;
use crate::cli::out::text::printable;

/// The words of block B12's command, after the program.
pub const WORDS: [&str; 2] = ["setup", "claude"];

/// The variable that names the folder of a profile of Claude Code where `--config-dir` does not.
pub const CONFIG_VAR: &str = "CLAUDE_CONFIG_DIR";

/// The word that names a profile.
const CONFIG_DIR: &str = "--config-dir";

/// The word that says that the profile which stood at a folder is deleted.
pub const GONE: &str = "--gone";

/// The end of what undo says where a command in it takes undo to its end.
pub const ENDS: &str = " ends it";

/// The words for a profile whose folder only the person knows, which they write between the quotes. As
/// they stand they name no folder, and undo refuses them before it takes anything back.
pub const ITS_FOLDER: &str = " --config-dir \"its folder\"";

/// What undo cannot know, and what follows from a wrong `--gone`.
pub const NOT_SEEN: &str = "Undo cannot see whether a folder was deleted: the hooks and the status line of a profile that is there still would go on calling a program that is gone";

/// The word that leaves the profiles.
const NO_HARNESS: &str = "--no-harness";

/// The file of a profile that setup reads, and that `setup claude` writes.
pub const SETTINGS: &str = "settings.json";

/// The words of the hook after the binary, before a home.
const HOOK_ARGS: [&str; 2] = ["hook", "claude-code"];

/// The word before the home in the words of a hook and of the status line.
const HOME_WORD: &str = "--home";

/// The words of the status line between the binary and the key of the profile.
const STATUS_WORDS: &str = " statusline --profile ";

/// What a profile's settings hold of Hive, as setup reads them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Profile {
    /// No entry of Hive.
    Clear,
    /// Hive's entries, whole, each naming the installed program and the home.
    Set,
    /// Hive's entries of another home: the programs that they name, each once, with the home where
    /// the program is the installed one.
    Other(Vec<String>),
    /// Hive's entries that are not whole or that name another program, of which some name the
    /// home, as where the person put their own status line back: what differs, as the entries name
    /// it.
    Part(Vec<String>),
    /// The settings cannot be read as a JSON object: what is wrong.
    Unreadable(String),
    /// The folder of the profile is not there.
    NoFolder,
}

/// The folders of the profiles: those of `--config-dir`, else the one of [`CONFIG_VAR`], else
/// `~/.claude`.
pub fn profiles(
    named: &[PathBuf],
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
) -> Vec<PathBuf> {
    if !named.is_empty() {
        return named.to_vec();
    }
    let folder = env(CONFIG_VAR)
        .filter(|folder| !folder.is_empty())
        .map_or_else(|| user.join(".claude"), PathBuf::from);
    vec![folder]
}

/// The JSON of a settings file, which may begin with a byte order mark: Claude Code and block B12's
/// setup read one that does. A blank file holds no settings.
pub fn parsed(bytes: &[u8]) -> serde_json::Result<Value> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Object(serde_json::Map::new()));
    }
    serde_json::from_slice(bytes)
}

/// Which programs are Hive's beside those with its name: what a record of the profile in the home
/// names, since `hive setup claude` writes the path of the binary that runs it, whatever its name, and
/// the program that a caller asks about.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Known {
    programs: Vec<String>,
}

impl Known {
    /// Those of the record that `home` keeps of the profile, and `program`.
    pub fn of(home: &Path, profile: &Path, program: &Path) -> Self {
        let mut programs =
            kept_record(home, profile).map_or_else(Vec::new, |record| record.programs());
        programs.extend(program.to_str().map(str::to_owned));
        Self { programs }
    }

    fn programs(&self) -> Vec<&str> {
        self.programs.iter().map(String::as_str).collect()
    }

    /// Whether a handler of a hook is Hive's own.
    pub fn is_hook(&self, handler: &Value) -> bool {
        is_hives_own_handler(handler, &self.programs())
    }

    /// Whether a handler of a hook is Hive's own, or wraps its program.
    pub fn runs_in_hook(&self, handler: &Value) -> bool {
        self.is_hook(handler) || wraps_hive(handler, &self.programs())
    }

    /// Whether a status line command is Hive's own.
    pub fn is_line(&self, command: &str) -> bool {
        is_hives_own_status_line(command, &self.programs())
    }

    /// Whether a status line command is Hive's own, or wraps it.
    pub fn runs_in_line(&self, command: &str) -> bool {
        self.is_line(command) || runs_hives_line(command, &self.programs())
    }
}

/// Reads what the settings of a profile hold of Hive, for the installed program and the home that
/// the entries name: `None` for the default home, which the entries do not name.
pub fn read(profile: &Path, program: &Path, home: Option<&Path>, known: &Known) -> Profile {
    let settings = match settings_of_profile(profile) {
        Ok(Some(settings)) => settings,
        Ok(None) if profile.is_dir() => return Profile::Clear,
        Ok(None) => return Profile::NoFolder,
        Err(why) => return Profile::Unreadable(why),
    };
    let mut any = false;
    let mut ours = false;
    let mut others = Vec::new();
    let mut points = BTreeSet::new();
    let hooks = settings.get("hooks").and_then(Value::as_object);
    for (point, groups) in hooks.into_iter().flatten() {
        let handlers = groups
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten();
        for handler in handlers.filter(|handler| known.is_hook(handler)) {
            any = true;
            if handler.get("type").and_then(Value::as_str) == Some("http") {
                // It names no program: the status line, or the record of the profile, says whose it is.
                continue;
            }
            match hook_names(handler) {
                Some((named, named_home))
                    if names(&named, program) && homes(named_home.as_deref(), home) =>
                {
                    ours = true;
                    points.insert(point.as_str());
                }
                Some((named, named_home)) => {
                    ours |= homes(named_home.as_deref(), home);
                    differs(&mut others, &named, named_home.as_deref(), program);
                }
                None => push_once(&mut others, handler.to_string()),
            }
        }
    }
    let status = settings
        .get("statusLine")
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str)
        .filter(|command| known.is_line(command));
    let status_set = status.is_some_and(|command| {
        any = true;
        let (named, named_home) = status_names(command);
        let of_home = homes(named_home.as_deref(), home);
        ours |= of_home;
        let set = names(&named, program) && of_home;
        if !set {
            differs(&mut others, &named, named_home.as_deref(), program);
        }
        set
    });
    if !any {
        Profile::Clear
    } else if others.is_empty() && status_set && read_points().all(|point| points.contains(point)) {
        Profile::Set
    } else if ours {
        Profile::Part(others)
    } else {
        Profile::Other(others)
    }
}

/// Whether Hive's own hook at the end of a session has no `timeout` in the settings of `profile`, as builds before
/// 2026-12-30 wrote it. The harness ends such a hook 1.5 seconds after it began it, the start of its process among them, and the end
/// of the session is lost where that takes longer (`hive_claude::setup::TIMEOUT`).
pub fn ends_with_no_limit(profile: &Path, known: &Known) -> bool {
    let settings = settings_of_profile(profile).ok().flatten();
    let groups = settings
        .as_ref()
        .and_then(|settings| settings.get("hooks")?.get("SessionEnd")?.as_array());
    let handlers = groups
        .into_iter()
        .flatten()
        .filter_map(|group| group.get("hooks")?.as_array())
        .flatten();
    (handlers.filter(|handler| known.is_hook(handler))).any(|own| own.get("timeout").is_none())
}

/// Names in `others`, once, what an entry names that is not of the installed program and the home.
fn differs(others: &mut Vec<String>, named: &str, named_home: Option<&str>, program: &Path) {
    let says = if names(named, program) {
        let home = named_home.map_or_else(
            || "the default home".to_owned(),
            |home| format!("the home {}", path_of(home).display()),
        );
        format!("the same program with {home}")
    } else {
        path_of(named).display().to_string()
    };
    push_once(others, says);
}

/// Adds a text where it is not there.
fn push_once(all: &mut Vec<String>, says: String) {
    if !all.contains(&says) {
        all.push(says);
    }
}

/// [`read`] for undo, which takes a profile only where it can show each entry of Hive's in it to be
/// its own: of this home, or held by the home's record of the profile and of no home that stands, as
/// after the home was moved, or in the form over HTTP, which names no program. One entry of another Hive's, or one that is not
/// known, and the whole profile is left.
pub fn owned(
    profile: &Path,
    program: &Path,
    named_home: Option<&Path>,
    home: &Path,
    user: Option<&Path>,
) -> Profile {
    let known = Known::of(home, profile, program);
    let state = read(profile, program, named_home, &known);
    let default = user.map(|user| user.join(".hive"));
    // A status line that the person wrote something around is of the home that keeps its record, also
    // where it is all that is left of Hive.
    if state == Profile::Clear && changed_line(home, profile).is_some() {
        let left = settings_of_profile(profile).ok().flatten();
        let of_another_home = left.is_some_and(|settings| {
            all_entries(&settings, &known).iter().any(|entry| {
                matches!(
                    entry.whose(program, home, default.as_deref()),
                    Whose::Other(_)
                )
            })
        });
        if !of_another_home {
            return Profile::Part(Vec::new());
        }
    }
    let (Profile::Other(others) | Profile::Part(others)) = &state else {
        return state;
    };
    let now = settings_of_profile(profile)
        .ok()
        .flatten()
        .map(|settings| all_entries(&settings, &known))
        .unwrap_or_default();
    // What the person wrote around an entry says nothing of whose the others are.
    let now: Vec<Entry> = now.into_iter().filter(|entry| !entry.wraps).collect();
    let whose: Vec<Whose> = now
        .iter()
        .map(|entry| entry.whose(program, home, default.as_deref()))
        .collect();
    let of_a_home_that_stands = whose.iter().any(|whose| matches!(whose, Whose::Other(_)));
    let foreign = of_a_home_that_stands || whose.contains(&Whose::Unknown);
    let of_record = kept_record(home, profile)
        .and_then(|record| parsed(&record.after).ok())
        .is_some_and(|after| owners(now).is_subset(&owners(all_entries(&after, &known))));
    // A copy of a home holds the record of the original, whose hooks stay while that stands.
    if (of_record && !of_a_home_that_stands) || (matches!(state, Profile::Part(_)) && !foreign) {
        Profile::Part(others.clone())
    } else {
        Profile::Other(others.clone())
    }
}

/// One entry of Hive's in the settings of a profile.
struct Entry {
    /// Where it stands: the point of a hook, or `statusLine`.
    place: String,
    /// The program that it names. A hook over HTTP names none, and stands as its whole text, which
    /// holds the port and the key of its daemon.
    program: String,
    /// The home that it names: `None` for the default one.
    home: Option<PathBuf>,
    /// Whether it posts over HTTP, and so names neither.
    posts: bool,
    /// Its command, and in the form with no shell, where it is not Hive's own, its words behind it.
    command: String,
    /// The text of its command in the file, and how many handlers of the same point stand before it
    /// with that same text.
    text: String,
    before: usize,
    /// Whether a shell reads the command, and so a variable or a `~` in it.
    shell: bool,
    /// Whether it is not Hive's and runs a program of Hive all the same, as a wrapper does: undo
    /// takes no such entry out, and the program stays for it.
    wraps: bool,
}

/// Whose an entry is. Undo takes away only what it can show to be this Hive's.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Whose {
    /// Of this home, and it runs the program.
    This,
    /// Of another home, which stands, and it runs the program or may.
    Other(PathBuf),
    /// It names another program, and so has no part in this one.
    Elsewhere,
    /// Not known, or not one that undo takes out: it wraps the program for this home, or it may run
    /// the program, and names the program or the home by a word that only a
    /// shell resolves, on a share, or by the path of a home that is not there, which may be away for
    /// now.
    Unknown,
}

impl Entry {
    /// Whose the entry is, for `program` and the home `home`.
    fn whose(&self, program: &Path, home: &Path, default_home: Option<&Path>) -> Whose {
        let runs = names(&self.program, program) || holds(&self.command, program);
        let named = self.home.as_deref().or(default_home);
        let set_before = self.shell && self.command.contains(HOME_VAR);
        let of_this = named.is_some_and(|named| !set_before && same_profile(named, home));
        if self.posts || (!runs && self.program_known()) {
            Whose::Elsewhere
        } else if runs && of_this && !self.wraps {
            Whose::This
        } else {
            match named {
                Some(named) if !of_this && self.home_known() && named.is_dir() => {
                    Whose::Other(named.to_path_buf())
                }
                _ => Whose::Unknown,
            }
        }
    }

    /// Whether the home that it names is known: a whole path, or none at all. A word that only the
    /// shell of the person resolves says nothing here, and neither does a variable set before the
    /// program.
    fn home_known(&self) -> bool {
        !(self.shell && self.command.contains(HOME_VAR))
            && self
                .home
                .as_ref()
                .is_none_or(|home| plain(home, self.shell))
    }

    /// Where it stands, for a person who looks for it: the point, and the line of the file.
    fn stands(&self, profile: &Path) -> String {
        let line = fs::read_to_string(profile.join(SETTINGS))
            .ok()
            .zip(serde_json::to_string(&self.text).ok())
            .and_then(|(text, command)| {
                let from = text.find(&format!("\"{}\"", self.place))?;
                let (at, _) = text[from..].match_indices(&command).nth(self.before)?;
                Some(text[..from + at].matches('\n').count() + 1)
            });
        line.map_or_else(
            || self.place.clone(),
            |line| format!("{} (line {line})", self.place),
        )
    }

    /// Whether the program that it names is known: a whole path. The bare name, or a word that
    /// only the shell of the person resolves, may be any.
    fn program_known(&self) -> bool {
        // Behind another command, the last one is Hive's.
        let last = self.program.rsplit(['&', ';', '|']).next();
        self.posts
            || plain(Path::new(&self.program), self.shell)
            || last.is_some_and(|last| self.shell && plain(Path::new(&unquoted(last)), true))
    }
}

/// The variable that names the home, which a person may set before the program in a command.
const HOME_VAR: &str = "HIVE_HOME=";

/// Whether a word is a whole path as it stands: one that is there, or one without anything that a
/// shell would replace.
fn plain(word: &Path, shell: bool) -> bool {
    let text = word.to_string_lossy();
    let share = text.starts_with(r"\\") && !text.starts_with(r"\\?\");
    word.is_absolute()
        && !(cfg!(windows) && share)
        && (!shell || word.exists() || !text.contains(['$', '%', '`']))
}

/// The first word of a command that a shell reads, without its quotes: what it runs.
fn first_word(command: &str) -> String {
    let command = command.trim_start();
    let command = command.strip_prefix("& ").unwrap_or(command).trim_start();
    let end = match command.chars().next() {
        Some(quote @ ('"' | '\'')) => command[1..].find(quote).map(|at| at + 2),
        _ => command.find(char::is_whitespace),
    };
    unquoted(&command[..end.unwrap_or(command.len())])
}

/// Whether a handler of a hook runs `program`, or names it whole in its command, whatever words follow:
/// it calls nothing once that program is gone.
fn calls(handler: &Value, program: &Path) -> bool {
    let is_it = |word: &str| path_of(word).is_absolute() && names(word, program);
    let text = |key: &str| handler.get(key).and_then(Value::as_str);
    let Some(command) = text("command").filter(|_| text("type") == Some("command")) else {
        return false;
    };
    match handler.get("args") {
        Some(args) => {
            let args = args.as_array().into_iter().flatten();
            let mut args = args.filter_map(Value::as_str);
            is_it(command) || args.any(|word| holds(word, program))
        }
        None => is_it(&first_word(command)) || holds(command, program),
    }
}

/// What a handler that [`calls`] a program names of it and of a home, where its words are not those
/// that setup writes. A home that is read wrong is none that stands, and so is not known.
fn loose_names(handler: &Value, command: &str) -> (String, Option<String>) {
    let Some(args) = handler.get("args") else {
        let home = command
            .split_once(&format!(" {HOME_WORD} "))
            .map(|(_, home)| unquoted(home));
        return (first_word(command), home);
    };
    let words: Vec<&str> = args
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let home = words
        .windows(2)
        .find(|words| words[0] == HOME_WORD)
        .map(|words| words[1].to_owned());
    (command.to_owned(), home)
}

/// Each entry in the settings that is Hive's, or that wraps a program of Hive.
fn all_entries(settings: &Value, known: &Known) -> Vec<Entry> {
    entries(settings, known, None)
}

/// [`all_entries`], and each other hook that calls `program`, which the last look asks for.
fn entries(settings: &Value, known: &Known, program: Option<&Path>) -> Vec<Entry> {
    let handlers = settings
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .flat_map(|(point, groups)| {
            let groups = groups.as_array().into_iter().flatten();
            groups.map(move |group| (point, group))
        })
        .flat_map(|(point, group)| {
            let handlers = group.get("hooks").and_then(Value::as_array);
            handlers
                .into_iter()
                .flatten()
                .map(move |handler| (point, handler))
        })
        .scan(
            Vec::new(),
            |seen: &mut Vec<(&String, &str)>, (point, handler)| {
                let command = handler.get("command").and_then(Value::as_str);
                let this = (point, command.unwrap_or_default());
                let before = seen.iter().filter(|seen| **seen == this).count();
                seen.push(this);
                Some((point, handler, before))
            },
        )
        .filter_map(|(point, handler, before)| {
            let known_as = known.runs_in_hook(handler);
            let loose = !known_as && program.is_some_and(|program| calls(handler, program));
            (known_as || loose).then_some((point, handler, before, loose))
        })
        .map(|(point, handler, before, loose)| {
            let wraps = !known.is_hook(handler);
            let posts = handler.get("type").and_then(Value::as_str) == Some("http");
            let text = handler.get("command").and_then(Value::as_str);
            let text = text.unwrap_or_default().to_owned();
            let names = if loose {
                loose_names(handler, &text)
            } else {
                hook_names(handler).unwrap_or_else(|| {
                    let command = handler.get("command").and_then(Value::as_str);
                    let named = command.filter(|_| !posts).map(str::to_owned);
                    (named.unwrap_or_else(|| handler.to_string()), None)
                })
            };
            let shell = handler.get("args").is_none();
            let mut command = text.clone();
            if wraps && !shell {
                // The wrapper is the command, and the program stands among its words.
                let args = handler.get("args").and_then(Value::as_array);
                for word in args.into_iter().flatten().filter_map(Value::as_str) {
                    command.push(' ');
                    command.push_str(word);
                }
            }
            let stands = (text, before);
            (point.clone(), names, posts, command, stands, shell, wraps)
        });
    let status = settings
        .get("statusLine")
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str)
        .filter(|command| known.runs_in_line(command))
        .map(|command| {
            (
                "statusLine".to_owned(),
                status_names(command),
                false,
                command.to_owned(),
                (command.to_owned(), 0),
                true,
                !known.is_line(command),
            )
        });
    handlers
        .chain(status)
        .map(
            |(place, (program, home), posts, command, (text, before), shell, wraps)| Entry {
                place,
                program: path_of(&program).display().to_string(),
                home: home.map(|home| path_of(&home)),
                posts,
                command,
                text,
                before,
                shell,
                wraps,
            },
        )
        .collect()
}

/// The program and the home of each entry.
fn owners(entries: Vec<Entry>) -> BTreeSet<(String, Option<PathBuf>)> {
    entries
        .into_iter()
        .map(|entry| (entry.program, entry.home))
        .collect()
}

/// What the last look of undo, right before the program goes, looks at.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Look {
    /// Every profile that anything knows of, each once.
    pub profiles: Vec<PathBuf>,
    /// Those of them that undo takes its entries out of, which a dry run counts as taken.
    pub taken: Vec<PathBuf>,
    /// The home.
    pub home: PathBuf,
    /// The default home, which an entry without a home names, where the user's folder is known.
    pub default_home: Option<PathBuf>,
    /// The folders of the records of block B12 whose profiles nothing names ([`unnamed`]), which
    /// `--no-harness` leaves: the hooks of those profiles may run the program, and no look finds them.
    pub unnamed: Vec<PathBuf>,
    /// The profiles of the record whose folder is not there ([`away`]), so that no look reads them.
    pub away: Vec<PathBuf>,
    /// Whether the words leave the harness (`--no-harness`): what is not there keeps the program
    /// then, and holds nothing else up.
    pub leaves: bool,
    /// The words of the run, which each command that goes on from it repeats.
    pub again: Again,
}

/// Whether a profile runs the program, as its settings are at the last look.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Runs {
    /// Its settings were read, or are not there, and none of its entries does.
    No,
    /// Entries do for other homes, which stand: those homes.
    ForOthers(Vec<PathBuf>),
    /// Entries of this home still do: where they stand in the settings, and whether entries of
    /// another home, or of nobody known, stand beside them, for which `hive setup claude --undo`
    /// leaves the whole profile.
    ForThis(Vec<String>, bool),
    /// Entries do or may do, and it is not known for whom ([`Whose::Unknown`]): where they stand.
    Maybe(Vec<String>),
    /// The settings do not open or do not read, so nothing is known of them: what is wrong.
    Unknown(String),
}

/// What a [`Look`] found of the profiles that may run the program: none where it may go.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Seen {
    /// The profiles that hold the program back until the person did something, with what stands
    /// there.
    pub held: Vec<(PathBuf, String)>,
    /// The profiles of other homes that run the program, with what is said of each, and the records
    /// of profiles that nothing names, whose hooks may ([`Look::unnamed`]).
    pub shared: Vec<(PathBuf, String)>,
    /// Whether the last of `held` ends with the command that brings undo to its end.
    pub ends: bool,
}

impl Look {
    /// Reads each profile again for `program`, which any hook that calls it holds back, whatever words
    /// follow the program there; what a person types is a line of `call`. `dry` is a dry run, which has taken nothing out.
    pub fn sees(&self, program: &Path, call: &Call, dry: bool) -> Seen {
        // What takes hooks out leaves none of them.
        let whole = call.whole();
        let mut seen = Seen::default();
        for profile in &self.profiles {
            if dry && self.taken.contains(profile) {
                continue;
            }
            let file = profile.join(SETTINGS).display().to_string();
            match self.runs(profile, program) {
                Runs::No => {}
                Runs::ForOthers(homes) => {
                    let homes: Vec<String> = homes
                        .iter()
                        .map(|home| home.display().to_string())
                        .collect();
                    let says = format!(
                        "{file} runs it for the Hive of the home {}",
                        homes.join(" and of the home ")
                    );
                    seen.shared.push((profile.clone(), says));
                }
                Runs::ForThis(places, beside) => {
                    let or = if beside {
                        String::new()
                    } else {
                        let undo = call.line("setup claude --undo", &[profile]);
                        format!(", or with {undo}")
                    };
                    let says = format!(
                        "{file} still runs it at {}: take that out of it by hand{or}",
                        places.join(", "),
                    );
                    seen.held.push((profile.clone(), says));
                }
                Runs::Maybe(places) => {
                    let says = format!(
                        "{file} runs it, or may, at {}, for a home that is not there, by words that only a shell resolves or with words that setup does not write, so it is not known whose that is, and it is left: take it out by hand, or name the program and a home that stands by their whole paths",
                        places.join(", ")
                    );
                    seen.held.push((profile.clone(), says));
                }
                Runs::Unknown(why) => {
                    let says =
                        format!("{why}, so it is not known what its hooks run, and it is left");
                    seen.held.push((profile.clone(), says));
                }
            }
        }
        for record in &self.unnamed {
            let says = format!(
                "the hooks of a profile of Claude Code that nothing names run it: the home keeps its record in {}. {} takes them out. {NOT_SEEN}. Only where it was, --gone with it, or with the folder of the record, says so",
                record.display(),
                whole.again("setup --undo", &[], ITS_FOLDER)
            );
            seen.shared.push((record.clone(), says));
        }
        if let Some(first) = self.away.first() {
            let kept_for = if self.leaves {
                &mut seen.shared
            } else {
                &mut seen.held
            };
            kept_for.push((first.clone(), self.all_away(&whole)));
            seen.ends = !self.leaves;
        }
        seen
    }

    /// What is said of the profiles whose folder is not there. No undo keeps the answer for one of
    /// them, so one command names them all, and whoever follows the words comes to an end.
    fn all_away(&self, call: &Call) -> String {
        let paths: Vec<&Path> = self.away.iter().map(PathBuf::as_path).collect();
        let folders: Vec<String> = paths
            .iter()
            .map(|folder| folder.display().to_string())
            .collect();
        let folders = folders.join(" and ");
        let moved = call.again("setup --undo", &[], ITS_FOLDER);
        // A record that nothing names may be of one of them, as through a link that is gone too.
        let unnamed = self.unnamed.iter().map(PathBuf::as_path);
        let gone: Vec<&Path> = paths.iter().copied().chain(unnamed).collect();
        let gone = call.again("setup --undo", &gone, "");
        let others = if self.unnamed.is_empty() {
            String::new()
        } else {
            let records: Vec<String> = self
                .unnamed
                .iter()
                .map(|record| record.display().to_string())
                .collect();
            format!(
                " The home keeps a record in {} too, which may be of another profile.",
                records.join(" and in ")
            )
        };
        let (begins, one) = if paths.len() == 1 {
            (
                format!(
                    "the folder {folders} of a profile is not there, so its hooks may run it still"
                ),
                "it was renamed, or its disk is away",
            )
        } else {
            (
                format!(
                    "the folders {folders} of profiles are not there, so their hooks may run it still"
                ),
                "one was renamed, or its disk is away",
            )
        };
        format!(
            "{begins}. Where {one}, {moved} takes them out at its place. {NOT_SEEN}.{others} Once no profile with the hooks of this Hive is left, {gone}{ENDS}"
        )
    }

    /// Whether the profile runs the program now.
    pub fn runs(&self, profile: &Path, program: &Path) -> Runs {
        let settings = match settings_of_profile(profile) {
            Ok(Some(settings)) => settings,
            Ok(None) => return Runs::No,
            Err(_) if says_nothing_of_hive(profile) => return Runs::No,
            Err(why) => return Runs::Unknown(why),
        };
        let (mut others, mut mine, mut maybe) = (Vec::new(), Vec::new(), Vec::new());
        let known = Known::of(&self.home, profile, program);
        for entry in entries(&settings, &known, Some(program)) {
            match entry.whose(program, &self.home, self.default_home.as_deref()) {
                Whose::This => push_once(&mut mine, entry.stands(profile)),
                Whose::Other(home) if !others.contains(&home) => others.push(home),
                Whose::Unknown => push_once(&mut maybe, entry.stands(profile)),
                Whose::Other(_) | Whose::Elsewhere => {}
            }
        }
        if !mine.is_empty() {
            Runs::ForThis(mine, !others.is_empty() || !maybe.is_empty())
        } else if !maybe.is_empty() {
            Runs::Maybe(maybe)
        } else if others.is_empty() {
            Runs::No
        } else {
            Runs::ForOthers(others)
        }
    }
}

/// The profiles in `states` whose folder is not there, of those that the record of setup names in
/// `recorded` or that the home keeps a record of, so that nobody knows what their hooks run: one may
/// have been renamed or moved, or lie on a disk that is not connected. Those that the person says are
/// gone (`--gone`) are not among the states.
pub fn away(home: &Path, recorded: &[&PathBuf], states: &[(PathBuf, Profile)]) -> Vec<PathBuf> {
    let mut away: Vec<PathBuf> = Vec::new();
    for (profile, state) in states {
        if *state == Profile::NoFolder
            && !away.iter().any(|known| same_folder(known, profile))
            && (recorded.iter().any(|known| same_folder(known, profile))
                || holds_record(home, profile))
        {
            away.push(profile.clone());
        }
    }
    away
}

/// Whether settings that do not read as JSON open, and hold no word of Hive's in them, in UTF-8 or in
/// UTF-16: a comment of the person in a file that Hive never wrote to is no reason to keep the
/// program. A letter written as an escape could hide one.
fn says_nothing_of_hive(profile: &Path) -> bool {
    fs::read(profile.join(SETTINGS)).is_ok_and(|bytes| {
        let plain: Vec<u8> = bytes.into_iter().filter(|byte| *byte != 0).collect();
        let text = String::from_utf8_lossy(&plain).to_lowercase();
        !["hive", "claude-code", "\\u"]
            .iter()
            .any(|word| text.contains(word))
    })
}

/// The settings of a profile: `None` where there are none, and else what is wrong with a file that
/// does not open or holds no JSON object, as one in UTF-16.
fn settings_of_profile(profile: &Path) -> Result<Option<Value>, String> {
    let file = profile.join(SETTINGS);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            // What a link names may be away for a while, as on a disk that is not there now.
            let link = [profile, file.as_path()].into_iter().find(|path| {
                fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink()) && !path.exists()
            });
            return link.map_or(Ok(None), |link| {
                Err(format!(
                    "{} is a link to what is not there now",
                    link.display()
                ))
            });
        }
        Err(error) => return Err(format!("{} does not read: {error}", file.display())),
    };
    let settings = parsed(&bytes).map_err(|error| {
        format!(
            "{} is no JSON ({error}): make it strict JSON in UTF-8, without a comment",
            file.display()
        )
    })?;
    if settings.is_object() {
        Ok(Some(settings))
    } else {
        Err(format!("{} holds no JSON object", file.display()))
    }
}

/// The binary and the home that a hook names, in the form without a shell, or in the one with a
/// shell, whose last words are Hive's: `None` for another form.
pub fn hook_names(handler: &Value) -> Option<(String, Option<String>)> {
    let command = handler.get("command")?.as_str()?;
    if handler.get("args").is_none() {
        if command.contains(HOME_VAR) {
            return None;
        }
        return typed_names(command);
    }
    let args: Vec<&str> = handler
        .get("args")?
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Option<_>>()?;
    let home = match args.strip_prefix(&HOOK_ARGS[..])? {
        [] => None,
        [word, home] if *word == HOME_WORD => Some((*home).to_owned()),
        _ => return None,
    };
    Some((command.to_owned(), home))
}

/// The binary and the home that a hook in the form with a shell names, whose last words are Hive's,
/// without the quotes that a person writes: `None` for another form.
pub fn typed_names(command: &str) -> Option<(String, Option<String>)> {
    let (binary, rest) = command.rsplit_once(&format!(" {}", HOOK_ARGS.join(" ")))?;
    let home = rest.trim().strip_prefix(HOME_WORD).map(unquoted);
    Some((unquoted(binary), home))
}

/// The binary and the home that Hive's status line names, unquoted as the shell of the harness
/// reads them.
fn status_names(command: &str) -> (String, Option<String>) {
    let command = command.trim_end();
    let Some((binary, rest)) = command.split_once(STATUS_WORDS) else {
        return (command.to_owned(), None);
    };
    let home = rest
        .split_once(&format!(" {HOME_WORD} "))
        .map(|(_, home)| unquoted(home));
    (unquoted(binary), home)
}

/// Whether a command that a shell reads holds the path of the program, in either spelling of it and
/// whole: a longer name that begins with it is another one.
fn holds(command: &str, program: &Path) -> bool {
    let plain = |text: &str| {
        if cfg!(windows) {
            text.replace('\\', "/").to_lowercase()
        } else {
            text.to_owned()
        }
    };
    let (command, program) = (plain(command), plain(&program.display().to_string()));
    command.match_indices(&program).any(|(at, _)| {
        !command[at + program.len()..]
            .starts_with(|next: char| next.is_alphanumeric() || "-_./".contains(next))
    })
}

/// A word of a status line without its quotes: `'...'` with `'\''` in it for a POSIX shell, or
/// `& '...'` and `'...'` with `''` in it for PowerShell.
fn unquoted(word: &str) -> String {
    let word = word.trim();
    let word = word.strip_prefix("& ").unwrap_or(word);
    let double = word
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'));
    if let Some(inner) = double {
        return inner.to_owned();
    }
    match word
        .strip_prefix('\'')
        .and_then(|inner| inner.strip_suffix('\''))
    {
        Some(inner) => inner.replace(r"'\''", "'").replace("''", "'"),
        None => word.to_owned(),
    }
}

/// Whether the text of an entry names the program: as it is, or with the forward slashes that the
/// status line writes on Windows, or as another spelling of its path, or a link to it. Two hard links of one file
/// are two programs: where one goes, the other stays.
fn names(text: &str, program: &Path) -> bool {
    let named = path_of(text);
    named == program
        || matches!(
            (fs::canonicalize(&named), fs::canonicalize(program)),
            (Ok(named), Ok(program)) if named == program
        )
}

/// The path that a word of an entry names, in the spelling of the system: the status line writes
/// forward slashes on Windows.
fn path_of(text: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(text.replace('/', "\\"))
    } else {
        PathBuf::from(text)
    }
}

/// Whether the home that an entry names is the home that it should name.
fn homes(named: Option<&str>, home: Option<&Path>) -> bool {
    match (named, home) {
        (None, None) => true,
        (Some(named), Some(home)) => names(named, home),
        _ => false,
    }
}

/// Whether two paths name one profile: the same text, or one folder, as another spelling of it or a
/// link to it does.
pub fn same_profile(one: &Path, other: &Path) -> bool {
    one == other || same_file(one, other)
}

/// [`same_profile`], also where the folder is not there: it is the one that both led to.
pub fn same_folder(one: &Path, other: &Path) -> bool {
    same_profile(one, other) || stood(one, LINKS) == stood(other, LINKS)
}

/// Whether a word stands on a line as it is: a shell reads none of its signs and splits it nowhere.
fn is_bare(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|sign| {
            sign.is_alphanumeric() || "._-/:".contains(sign) || (cfg!(windows) && sign == '\\')
        })
}

/// A word of a line that a person reads: as it is, or as [`shell::quoted`] writes it. What no line can
/// hold is shown with its signs as their escapes, in quotes too, so that a shell runs nothing of it.
pub fn quoted(word: &str) -> String {
    if is_bare(word) {
        return word.to_owned();
    }
    let shown = printable(word);
    shell::quoted(Path::new(shown.as_ref())).map_or_else(String::new, |quoted| quoted.word)
}

/// A line that a person types to run `program` with `words`, with what a shell needs where the path
/// does not stand there as it is. Where no line can hold its path safely, one word in quotes that is no
/// command stands in its place.
pub fn typed(program: &Path, words: &str) -> String {
    typed_in(program, words, false, true)
}

/// [`typed`], where PowerShell alone reads the words if `powershell` is set. Where the words do not
/// hold each path (`whole` is not set), the line runs no program at all.
fn typed_in(program: &Path, words: &str, powershell: bool, whole: bool) -> String {
    // No line can hold one of its names, and a bare name of the program would run another Hive.
    if !whole || shell::quoted(program).is_none() {
        let shell = if cfg!(windows) {
            " (in PowerShell)"
        } else {
            ""
        };
        return format!("{} {words}{shell}", in_place_of("program", program));
    }
    let shell = if powershell { " (in PowerShell)" } else { "" };
    if program.to_str().is_some_and(is_bare) {
        return format!("{} {words}{shell}", program.display());
    }
    match shell::quoted(program) {
        None => format!("{} {words}{shell}", in_place_of("program", program)),
        Some(quoted) if powershell || quoted.powershell => {
            format!("& {} {words} (in PowerShell)", quoted.word)
        }
        Some(quoted) if cfg!(windows) => {
            format!("{} {words} (in PowerShell with & before it)", quoted.word)
        }
        Some(quoted) => format!("{} {words}", quoted.word),
    }
}

/// What stands on a line in the place of a path that no line can hold: one word in quotes, which names
/// the path, is neither a program nor a folder, and holds no sign that a shell acts on.
fn in_place_of(what: &str, path: &Path) -> String {
    quoted(&format!("the {what} {}", path.to_string_lossy()))
}

/// How a person calls one Hive: its program, and what names its home where that is not the default
/// one. Every command that setup and undo print is a line of it, so that none runs in another home, as
/// that of a daily Hive beside this one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Call {
    /// The program.
    pub program: PathBuf,
    /// The prefix, where setup had one.
    pub prefix: Option<PathBuf>,
    /// The home, where it is not the default one.
    pub home: Option<PathBuf>,
    /// The words of the run that the command goes on from.
    pub words: Again,
}

/// The words of a run of setup or of undo that a command which goes on from it repeats, so that it does
/// nothing that the run would not have done.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Again {
    /// The words without a value.
    pub flags: Vec<&'static str>,
    /// The folders of `--config-dir`, as full paths.
    pub profiles: Vec<PathBuf>,
    /// The folders of `--gone`, as full paths.
    pub gone: Vec<PathBuf>,
}

impl Again {
    /// The words of `options`, without those that only look.
    pub fn of(options: &Options) -> Self {
        let flags = [
            (options.no_path, "--no-path"),
            (options.no_logon, "--no-logon"),
            (options.no_harness, NO_HARNESS),
            (options.no_import, "--no-import"),
            (options.remove_home, "--remove-home"),
        ];
        let full = |folders: &[PathBuf]| -> Vec<PathBuf> {
            let full = |folder: &PathBuf| std::path::absolute(folder);
            let full = |folder| full(folder).unwrap_or_else(|_| folder.clone());
            folders.iter().map(full).collect()
        };
        Self {
            flags: flags
                .into_iter()
                .filter_map(|(given, word)| given.then_some(word))
                .collect(),
            profiles: full(&options.profiles),
            gone: full(&options.gone),
        }
    }
}

impl Call {
    /// The Hive of `layout`, called by `program`.
    pub fn of(layout: &Layout, program: &Path) -> Self {
        Self {
            program: program.to_path_buf(),
            prefix: layout.prefix.clone(),
            home: (!layout.default_home).then(|| layout.home.clone()),
            words: Again::default(),
        }
    }

    /// The call that goes on from the run with `words`.
    pub fn after(self, words: &Again) -> Self {
        Self {
            words: words.clone(),
            ..self
        }
    }

    /// The call without `--no-harness`.
    fn whole(&self) -> Self {
        let mut whole = self.clone();
        whole.words.flags.retain(|word| *word != NO_HARNESS);
        whole
    }

    /// The line that runs `words` for the profiles `profiles`. `hive setup` takes the prefix and the
    /// home as words of its own, and every other command the home from `HIVE_HOME`.
    pub fn line(&self, words: &str, profiles: &[&Path]) -> String {
        let takes_home = words.starts_with("setup") && !words.starts_with("setup claude");
        let mut paths = if takes_home {
            self.places()
        } else {
            Vec::new()
        };
        paths.extend(profiles.iter().map(|profile| (CONFIG_DIR, *profile)));
        self.over(words, &paths, takes_home)
    }

    /// The line that goes on from the run: `words`, with the words of the run behind them, `gone` as
    /// folders of `--gone`, and `more` at the end. Undo stops for a folder of `--config-dir` that is not
    /// there, so its line leaves such a one out.
    pub fn again(&self, words: &str, gone: &[&Path], more: &str) -> String {
        let undo = words.starts_with("setup --undo");
        let mut text = words.to_owned();
        for flag in &self.words.flags {
            text.push(' ');
            text.push_str(flag);
        }
        text.push_str(more);
        let mut paths = self.places();
        let profiles = self.words.profiles.iter().map(PathBuf::as_path);
        paths.extend(
            profiles
                .filter(|profile| !undo || profile.is_dir())
                .map(|profile| (CONFIG_DIR, profile)),
        );
        let said = self.words.gone.iter().map(PathBuf::as_path);
        let more = gone.iter().copied();
        paths.extend(
            said.filter(|said| !gone.contains(said))
                .chain(more)
                .map(|folder| (GONE, folder)),
        );
        self.over(&text, &paths, true)
    }

    /// The words that name the prefix and the home to `hive setup`.
    fn places(&self) -> Vec<(&str, &Path)> {
        let prefix = self.prefix.as_deref().map(|prefix| ("--prefix", prefix));
        let home = self.home.as_deref().map(|home| ("--home", home));
        prefix.into_iter().chain(home).collect()
    }

    /// The line that runs `words` on `path`, which stands behind them without a word of its own.
    pub fn on(&self, words: &str, path: &Path) -> String {
        self.over(words, &[("", path)], false)
    }

    /// The line of `words` and `paths`, which name the home where `takes_home` is set.
    fn over(&self, words: &str, paths: &[(&str, &Path)], takes_home: bool) -> String {
        let (text, powershell, whole) = with_paths(words, paths);
        let line = typed_in(&self.program, &text, powershell, whole);
        match &self.home {
            Some(home) if !takes_home => {
                let home = quoted(&home.to_string_lossy());
                format!("{line} with HIVE_HOME set to {home}")
            }
            _ => line,
        }
    }
}

/// `words` with each path behind its word, whether PowerShell alone reads them, and whether they hold
/// each path as it is.
fn with_paths(words: &str, paths: &[(&str, &Path)]) -> (String, bool, bool) {
    let mut text = words.to_owned();
    let (mut powershell, mut whole) = (false, true);
    for (word, path) in paths {
        let word = if word.is_empty() {
            String::new()
        } else {
            format!(" {word}")
        };
        match shell::quoted(path) {
            Some(quoted) => {
                powershell |= quoted.powershell;
                text.push_str(&format!("{word} {}", quoted.word));
            }
            None => {
                whole = false;
                powershell |= cfg!(windows);
                text.push_str(&format!("{word} {}", in_place_of("folder", path)));
            }
        }
    }
    (text, powershell, whole)
}

/// The words that name a profile on a line that a person types ([`shell::quoted`]).
pub fn named(profile: &Path) -> String {
    all_named(&[profile])
}

/// [`named`] for several profiles, with the shell named once, after them all.
fn all_named(profiles: &[&Path]) -> String {
    let paths: Vec<(&str, &Path)> = profiles
        .iter()
        .map(|profile| (CONFIG_DIR, *profile))
        .collect();
    let (mut words, powershell, _) = with_paths("", &paths);
    if powershell {
        words.push_str(" (in PowerShell)");
    }
    words
}

/// What a person does where Claude Code is not there yet, for the profiles that they name, or none
/// for the one of the environment. Claude Code makes the folder of the profile that its variable
/// names. The last command is a line of `call`, where there is one.
pub fn first(profiles: &[PathBuf], call: Option<&Call>) -> String {
    let runs: Vec<String> = profiles
        .iter()
        .map(|profile| {
            format!(
                "run claude once with {CONFIG_VAR} set to {}",
                profile.display()
            )
        })
        .collect();
    let runs = if runs.is_empty() {
        "run claude once".to_owned()
    } else {
        runs.join(", ")
    };
    let profiles: Vec<&Path> = profiles.iter().map(PathBuf::as_path).collect();
    let last = call.map_or_else(
        || format!("hive setup claude{}", all_named(&profiles)),
        |call| call.line("setup claude", &profiles),
    );
    format!("install Claude Code, {runs}, and then run {last}")
}

/// Block B12's record of the profile in the home, where it keeps one that reads.
fn kept_record(home: &Path, profile: &Path) -> Option<hive_claude::setup::Record> {
    let node = home_node(home).ok()??;
    let key = profile_key(&OsFiles, node, profile)?;
    read_kept(&OsFiles, &record_folder(home, &key)).ok()?
}

/// Whether the home keeps block B12's record of the profile, from which undo puts the person's
/// status line back. What does not read counts as one: undo itself says what is wrong with it.
pub fn keeps(home: &Path, profile: &Path) -> bool {
    match home_node(home) {
        Ok(Some(node)) => profile_key(&OsFiles, node, profile).is_some_and(|key| {
            !matches!(read_kept(&OsFiles, &record_folder(home, &key)), Ok(None))
        }),
        Ok(None) => false,
        Err(_) => true,
    }
}

/// The folders of block B12's records in the home.
fn record_folders(home: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = fs::read_dir(home.join("setup").join("claude"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| matches!(read_kept(&OsFiles, folder), Ok(Some(_))))
        .collect();
    folders.sort();
    folders
}

/// The profiles that block B12's records in the home name by their folder, which only those of the
/// form over HTTP do.
pub fn kept_profiles(home: &Path) -> Vec<PathBuf> {
    record_folders(home)
        .iter()
        .filter_map(|folder| read_kept_http(&OsFiles, folder).ok()?)
        .map(|http| http.profile)
        .collect()
}

/// The links that [`stood`] follows, so that a ring of them ends.
const LINKS: u8 = 32;

/// A folder as the file system resolves it, with each link followed, whether it is there or not: the
/// same before setup makes it and after.
#[cfg(windows)]
pub(super) fn resolved(folder: &Path) -> PathBuf {
    stood(folder, LINKS)
}

/// A folder as the file system resolved it while it stood: for what is not there, a link is followed to
/// where it leads, and the name stands below the folder above it.
fn stood(folder: &Path, links: u8) -> PathBuf {
    if let Some(resolved) = OsFiles.resolve(folder) {
        return resolved;
    }
    let Some((above, name)) = folder.parent().zip(folder.file_name()) else {
        return folder.to_path_buf();
    };
    match fs::read_link(folder) {
        Ok(target) if links > 0 => stood(&above.join(target), links - 1),
        _ => stood(above, links).join(name),
    }
}

/// The folders of block B12's records that a profile has in the home, by the key that it has or, where
/// its folder is not there, had: as a folder of that name, or through a link of that name.
fn records_of(home: &Path, profile: &Path) -> Vec<PathBuf> {
    let Ok(Some(node)) = home_node(home) else {
        return Vec::new();
    };
    let of = |key: ProfileKey| record_folder(home, &key);
    if let Some(key) = profile_key(&OsFiles, node, profile) {
        return vec![of(key)];
    }
    let had = |links| {
        let folder = Folder::new(stood(profile, links).to_str()?).ok()?;
        let spelled = Spelling::of(System::here(), &folder).folder().ok()?;
        Some(of(entries::profile_key(node, &spelled)))
    };
    [0, LINKS].into_iter().filter_map(had).collect()
}

/// Whether the home holds a record of block B12 for a profile, whether its folder is there or not.
pub fn holds_record(home: &Path, profile: &Path) -> bool {
    let kept = record_folders(home);
    let mut of_it = records_of(home, profile).into_iter();
    of_it.any(|folder| kept.contains(&folder))
}

/// Those of `known` that a folder which is not there may be: the one of this very spelling, or else each
/// that differs from it only as the system takes no notice of, as the case of the letters on Windows.
/// None of them is there.
pub fn gone_as<'k>(folder: &Path, known: &[&'k PathBuf]) -> Vec<&'k PathBuf> {
    if let Some(exact) = known.iter().find(|known| same_folder(known, folder)) {
        return vec![exact];
    }
    let key = |folder: &Path| {
        let folder = Folder::new(stood(folder, LINKS).to_str()?).ok()?;
        let spelled = Spelling::of(System::here(), &folder);
        Some(spelled.key().to_owned())
    };
    let Some(asked) = key(folder) else {
        return Vec::new();
    };
    let mut fits: Vec<&PathBuf> = Vec::new();
    for one in known {
        if !one.is_dir()
            && key(one).as_ref() == Some(&asked)
            && !fits.iter().any(|fit| same_folder(fit, one))
        {
            fits.push(one);
        }
    }
    fits
}

/// Whether a folder is the one of a record of block B12 in the home, as undo prints it for a profile
/// that nothing names.
pub fn is_record(home: &Path, folder: &Path) -> bool {
    let kept = record_folders(home);
    kept.iter().any(|record| same_profile(record, folder))
}

/// The folders of block B12's records in the home that are of none of `named`, which name a profile or
/// the record itself: a record knows its profile by a key alone, so the folder of such a one is not
/// known here.
pub fn unnamed(home: &Path, named: &[PathBuf]) -> Vec<PathBuf> {
    let known: BTreeSet<PathBuf> = named
        .iter()
        .flat_map(|profile| records_of(home, profile))
        .collect();
    let mut unknown = record_folders(home);
    unknown.retain(|folder| {
        !known.contains(folder) && !named.iter().any(|named| same_profile(named, folder))
    });
    unknown
}

/// The folders of block B12's records in the home, of profiles that undo does not take its entries
/// out of: those handed over to another Hive, those that hold nothing of Hive any more and those whose
/// folder is gone. `kept` are the profiles that it does, or that do not read, and `unnamed` the
/// folders that are of nobody known.
pub fn stale(home: &Path, kept: &[&Path], unnamed: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(Some(node)) = home_node(home) else {
        return Vec::new();
    };
    let mut folders = record_folders(home);
    folders.retain(|folder| {
        !unnamed.contains(folder)
            && !kept.iter().any(|profile| {
                profile_key(&OsFiles, node, profile)
                    .is_some_and(|key| record_folder(home, &key) == *folder)
            })
    });
    folders
}

/// The status line of the person that the record of block B12 in `folder` keeps, which undo says
/// before the record goes: where the person took Hive's entries out by hand, it stands nowhere else.
pub fn line_before(folder: &Path) -> Option<String> {
    let record = read_kept(&OsFiles, folder).ok()??;
    serde_json::from_slice(record.chained.as_deref()?).ok()
}

/// The command of the status line in settings.
fn line_in(settings: &Value) -> Option<&str> {
    settings.get("statusLine")?.get("command")?.as_str()
}

/// Whether the settings of a profile hold a status line.
pub fn has_line(profile: &Path) -> bool {
    let settings = settings_of_profile(profile).ok().flatten();
    settings.is_some_and(|settings| line_in(&settings).is_some())
}

/// The status line of a profile as it stands and as setup wrote it, where the person changed it and it
/// is still the one of this profile, by its key: with a word before it, or within another command.
/// `None` where the home keeps no record of the profile.
fn changed_line(home: &Path, profile: &Path) -> Option<(String, String)> {
    let after = parsed(&kept_record(home, profile)?.after).ok()?;
    let set = line_in(&after)?;
    let settings = settings_of_profile(profile).ok()??;
    let now = line_in(&settings)?;
    (now != set && names_profile(now, set)).then(|| (now.to_owned(), set.to_owned()))
}

/// The status line of the person that the home keeps of a profile whose settings do not hold it: its
/// only copy. With `replaced`, only where another one, which is not Hive's, or none stands there.
pub fn line_not_back(home: &Path, profile: &Path, replaced: bool) -> Option<String> {
    let record = kept_record(home, profile)?;
    let before: String = serde_json::from_slice(record.chained.as_deref()?).ok()?;
    let settings = settings_of_profile(profile).ok().flatten();
    let now = settings.as_ref().and_then(line_in);
    let after = parsed(&record.after).ok();
    let is_hives = now.is_some() && now == after.as_ref().and_then(line_in);
    (now != Some(before.as_str()) && !(replaced && is_hives)).then_some(before)
}

/// The records in the home of the profiles that stand, of `profiles`, whose status line of the person
/// is not back ([`line_not_back`]).
pub fn lines_kept(home: &Path, profiles: &[&Path]) -> Vec<(PathBuf, PathBuf, String)> {
    let standing = profiles.iter().filter(|profile| profile.is_dir());
    standing
        .filter_map(|profile| {
            let line = line_not_back(home, profile, false)?;
            let folder = records_of(home, profile).into_iter().next()?;
            Some((profile.to_path_buf(), folder, line))
        })
        .collect()
}

/// The status lines of persons that the records in the home keep, but for those of `profiles` and
/// those in `folders`: they go with the home.
pub fn lines_with_the_home(
    home: &Path,
    profiles: &[&Path],
    folders: &[PathBuf],
) -> Vec<(PathBuf, String)> {
    let taken: Vec<PathBuf> = profiles
        .iter()
        .flat_map(|profile| records_of(home, profile))
        .collect();
    record_folders(home)
        .into_iter()
        .filter(|folder| !taken.contains(folder) && !folders.contains(folder))
        .filter_map(|folder| line_before(&folder).map(|line| (folder, line)))
        .collect()
}

/// The folders of block B12's records that the home still holds once those of `profiles` and those in
/// `folders` are gone, each with whether it reads. Of one that does not, nobody knows what it keeps.
pub fn records_left(home: &Path, profiles: &[&Path], folders: &[PathBuf]) -> Vec<(PathBuf, bool)> {
    let taken: Vec<PathBuf> = profiles
        .iter()
        .flat_map(|profile| records_of(home, profile))
        .collect();
    let mut left: Vec<(PathBuf, bool)> = fs::read_dir(home.join("setup").join("claude"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|folder| folder.is_dir() && !taken.contains(folder) && !folders.contains(folder))
        .filter_map(|folder| match read_kept(&OsFiles, &folder) {
            Ok(None) => None,
            read => Some((folder, read.is_ok())),
        })
        .collect();
    left.sort();
    left
}

/// Removes records of block B12 that [`stale`] named.
pub fn forget(folders: &[PathBuf]) -> io::Result<()> {
    folders
        .iter()
        .try_for_each(|folder| remove_kept(&OsFiles, folder))
}

/// Why neither undo nor another setup of the profile comes to its end under `home`, with what the
/// person does first: its status line is Hive's, and the home keeps no record of what stood there
/// before, which another home may ([`keeps`]), or the person changed the line that setup wrote, and
/// then both are said. `None` where nothing stands in the way.
pub fn standing(profile: &Path, home: &Path, user: Option<&Path>, call: &Call) -> Option<String> {
    let file = profile.join(SETTINGS);
    if let Some((now, set)) = changed_line(home, profile) {
        return Some(format!(
            "the status line of Hive in {} was changed since setup: the command of statusLine is {} there, and first has to be {} again, as setup wrote it",
            file.display(),
            Value::String(now),
            Value::String(set)
        ));
    }
    let settings = parsed(&fs::read(&file).ok()?).ok()?;
    let known = Known::of(home, profile, &call.program);
    let command = settings
        .get("statusLine")?
        .get("command")?
        .as_str()
        .filter(|command| known.runs_in_line(command))?;
    if keeps(home, profile) {
        return None;
    }
    let (_, named_home) = status_names(command);
    let other = named_home
        .map(|other| path_of(&other))
        .or_else(|| user.map(|user| user.join(".hive")))
        .filter(|other| other != home && !same_file(other, home) && keeps(other, profile));
    let first = other.map_or_else(
        || {
            format!(
                "first take statusLine out of {}, or write a command of your own there",
                file.display()
            )
        },
        |other| {
            let other = Call {
                home: Some(other),
                ..call.clone()
            };
            let undo = other.line("setup claude --undo", &[profile]);
            let home = other.home.as_deref().unwrap_or(home).display();
            format!("the home {home} keeps it: first run {undo}, which puts it back")
        },
    );
    Some(format!(
        "the status line of {} is Hive's, and the home {} keeps no record of what stood there before; {first}",
        file.display(),
        home.display()
    ))
}

/// The words of the child for one profile: `setup claude --config-dir <profile>`, with `--undo`
/// where `undo` is set.
pub fn words(profile: &Path, undo: bool) -> Vec<OsString> {
    let mut words: Vec<OsString> = WORDS.iter().map(OsString::from).collect();
    if undo {
        words.push("--undo".into());
    }
    words.push(CONFIG_DIR.into());
    words.push(profile.as_os_str().to_owned());
    words
}

/// The profile that the words of a child set up ([`words`] without `undo`).
pub fn set_up_by(words: &[OsString]) -> Option<&Path> {
    match words {
        [setup, claude, flag, profile]
            if setup == WORDS[0] && claude == WORDS[1] && flag == "--config-dir" =>
        {
            Some(Path::new(profile))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// An invented key in the header of a hook of the form http.
    const HOOK_KEY: &str = "Bearer an-invented-key-of-forty-three-characters-0";

    use hive_testkit::runner::home::Home;
    use serde_json::json;

    use super::*;

    /// A key of a profile, invented, of the length of every key.
    const KEY: &str = "0123456789abcdef";

    /// The settings that block B12's setup writes for `program` and `home`, beside a hook and a
    /// setting of the person's.
    fn settings_of(program: &str, home: Option<&str>) -> Value {
        let mut args = vec![json!("hook"), json!("claude-code")];
        let mut status = format!("{program} statusline --profile {KEY}");
        if let Some(home) = home {
            args.extend([json!("--home"), json!(home)]);
            status.push_str(&format!(" --home {home}"));
        }
        let mut hooks = serde_json::Map::new();
        for point in read_points() {
            hooks.insert(
                point.to_owned(),
                json!([{"hooks": [{"type": "command", "command": program, "args": args, "timeout": 5}]}]),
            );
        }
        hooks.insert(
            "PreToolUse".to_owned(),
            json!([
                {"matcher": "Bash", "hooks": [{"type": "command", "command": "the-person's-check"}]},
                {"hooks": [{"type": "command", "command": program, "args": args, "timeout": 5}]}
            ]),
        );
        json!({"model": "a model", "hooks": hooks, "statusLine": {"type": "command", "command": status}})
    }

    /// A profile of the test whose settings hold `settings`.
    fn profile_with(home: &Home, settings: &Value) -> PathBuf {
        let profile = home.folder().join("profile");
        fs::create_dir_all(&profile).expect("the profile is made");
        fs::write(
            profile.join(SETTINGS),
            serde_json::to_vec_pretty(settings).expect("JSON"),
        )
        .expect("the settings are written");
        profile
    }

    #[test]
    fn a_profile_without_hive_is_clear() {
        let home = Home::new("setup-harness-clear").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let profile = home.folder().join("profile");
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::NoFolder
        );
        fs::create_dir_all(&profile).expect("the profile is made");
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Clear,
            "a profile without settings is clear"
        );
        let profile = profile_with(
            &home,
            &json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "notify-send done"}]}]},
                    "statusLine": {"type": "command", "command": "the-person's-line"}}),
        );
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Clear
        );
    }

    #[test]
    fn entries_naming_the_installed_program_are_set() {
        let home = Home::new("setup-harness-set").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let text = program.to_str().expect("a path of the test is text");
        let profile = profile_with(&home, &settings_of(text, None));
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Set
        );
        let named = home.folder().join("home");
        let named_text = named.to_str().expect("text");
        let profile = profile_with(&home, &settings_of(text, Some(named_text)));
        assert_eq!(
            read(&profile, &program, Some(&named), &Known::default()),
            Profile::Set,
            "the entries name the home that is not the default one"
        );
        let quoted = format!("'{}'", text.replace('\\', "/"));
        let mut settings = settings_of(text, None);
        settings["statusLine"]["command"] = json!(format!("{quoted} statusline --profile {KEY}"));
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Set,
            "a status line that quotes the binary names it"
        );
    }

    /// The hook of an earlier build at the end of a session names no limit. One of the person's that names none says
    /// nothing of Hive's.
    #[test]
    fn a_hook_of_hive_at_the_end_with_no_limit_is_found() {
        let home = Home::new("setup-harness-no-limit").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let mut settings = settings_of(program.to_str().expect("text"), None);
        let own = settings["hooks"]["SessionEnd"][0].clone();
        let persons = json!({"hooks": [{"type": "command", "command": "the-person's-end"}]});
        settings["hooks"]["SessionEnd"] = json!([persons, own]);
        let known = Known::default();
        let profile = profile_with(&home, &settings);
        assert!(!ends_with_no_limit(&profile, &known), "Hive's has one");
        let hook = settings["hooks"]["SessionEnd"][1]["hooks"][0].as_object_mut();
        hook.expect("Hive's hook").remove("timeout");
        let profile = profile_with(&home, &settings);
        assert!(ends_with_no_limit(&profile, &known), "Hive's has none");
        assert_eq!(
            read(&profile, &program, None, &known),
            Profile::Set,
            "it runs all the same, and nothing calls it broken"
        );
    }

    #[test]
    fn a_program_of_another_name_is_hives_where_it_is_known() {
        let home = Home::new("setup-harness-named").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let other = home.folder().join("old").join("hive-0.1");
        let profile = profile_with(
            &home,
            &settings_of(other.to_str().expect("a path of the test is text"), None),
        );
        let none = Known::default();
        assert_eq!(
            read(&profile, &program, None, &none),
            Profile::Clear,
            "entries of a program that nothing names are none of Hive's"
        );
        let known = Known::of(home.folder(), &profile, &other);
        assert!(matches!(
            read(&profile, &program, None, &known),
            Profile::Other(_) | Profile::Part(_)
        ));
        assert_eq!(read(&profile, &other, None, &known), Profile::Set);
    }

    #[test]
    fn entries_naming_another_program_are_other() {
        let home = Home::new("setup-harness-other").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let other = home.folder().join("old").join("hive");
        let other_text = other.to_str().expect("text").to_owned();
        let profile = profile_with(&home, &settings_of(&other_text, None));
        let Profile::Part(named) = read(&profile, &program, None, &Known::default()) else {
            panic!("the entries name another program and this home");
        };
        assert!(
            named.contains(&other_text),
            "the other program is named: {named:?}"
        );
        let text = program.to_str().expect("text");
        let profile = profile_with(&home, &settings_of(text, None));
        assert!(
            matches!(
                read(
                    &profile,
                    &program,
                    Some(&home.folder().join("home")),
                    &Known::default()
                ),
                Profile::Other(_)
            ),
            "entries for the default home are other for a home that is named"
        );
        let mut settings = settings_of(text, None);
        settings["hooks"]
            .as_object_mut()
            .expect("an object")
            .remove("SessionEnd");
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Part(Vec::new()),
            "entries that miss a point that the adapter reads are not whole"
        );
        let mut settings = settings_of(text, None);
        settings["statusLine"]["command"] = json!("the-person's-line");
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Part(Vec::new()),
            "the hooks are this program's where the status line is the person's"
        );
        // The hooks over HTTP name no program: the status line beside them says whose they are.
        let mut settings = settings_of(text, None);
        for (_, groups) in settings["hooks"].as_object_mut().expect("an object") {
            *groups = json!([{"hooks": [{"type": "http", "url": "http://127.0.0.1:1/hooks/claude-code", "headers": {"Authorization": HOOK_KEY}}]}]);
        }
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Part(Vec::new())
        );
        settings["statusLine"]["command"] = json!("the-person's-line");
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None, &Known::default()),
            Profile::Other(Vec::new()),
            "nothing says that they are this program's"
        );
    }

    #[test]
    fn a_file_that_is_no_json_is_unreadable() {
        let home = Home::new("setup-harness-unreadable").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let profile = home.folder().join("profile");
        fs::create_dir_all(&profile).expect("the profile is made");
        fs::write(profile.join(SETTINGS), b"{ \"hooks\": ").expect("the settings are written");
        assert!(
            matches!(read(&profile, &program, None, &Known::default()), Profile::Unreadable(why) if why.contains("no JSON"))
        );
        fs::write(profile.join(SETTINGS), b"[1, 2]").expect("the settings are written");
        assert!(
            matches!(read(&profile, &program, None, &Known::default()), Profile::Unreadable(why) if why.contains("no JSON object"))
        );
    }

    #[test]
    fn undo_owns_what_its_home_or_its_record_says() {
        let test = Home::new("setup-harness-owned").expect("a folder of the test");
        let program = test.folder().join("bin").join("hive");
        let text = program.to_str().expect("text");
        let (home, other) = (test.folder().join("home"), test.folder().join("other"));
        for folder in [&home, &other] {
            fs::create_dir_all(folder).expect("a home");
        }
        let named = |home: &Path| Some(home.to_str().expect("text").to_owned());
        let owned = |profile: &Path| owned(profile, &program, Some(&home), &home, None);
        // Another program, by its whole path: a path of another form could be any.
        let elsewhere = test.folder().join("elsewhere").join("hive");
        let elsewhere = elsewhere.to_str().expect("text");
        let profile = profile_with(&test, &settings_of(elsewhere, named(&home).as_deref()));
        assert!(matches!(owned(&profile), Profile::Part(_)), "of this home");
        let theirs = settings_of(text, named(&other).as_deref());
        let profile = profile_with(&test, &theirs);
        let Profile::Other(others) = owned(&profile) else {
            panic!("the other home is there");
        };
        assert_eq!(
            others,
            [format!(
                "the same program with the home {}",
                other.display()
            )],
            "each is said once"
        );
        // The hooks alone say it as well, without a status line.
        let mut hooks = settings_of(elsewhere, named(&home).as_deref());
        hooks
            .as_object_mut()
            .expect("an object")
            .remove("statusLine");
        assert!(matches!(
            owned(&profile_with(&test, &hooks)),
            Profile::Part(_)
        ));
        // One entry of a home that is gone does not make those of a home that stands ours.
        let mut mixed = theirs.clone();
        let gone = test.folder().join("gone");
        mixed["hooks"]["Stop"] =
            settings_of(text, named(&gone).as_deref())["hooks"]["Stop"].clone();
        assert!(matches!(
            owned(&profile_with(&test, &mixed)),
            Profile::Other(_)
        ));
        // An entry of a home that is gone, which may be away for now, is not known to be ours.
        let away = profile_with(&test, &settings_of(text, named(&gone).as_deref()));
        assert!(matches!(owned(&away), Profile::Other(_)), "not known");
        // An entry that names no home is of the default one, whether it is gone or stands.
        let user = test.folder().join("user");
        let bare = profile_with(&test, &settings_of(text, None));
        let of_user = || super::owned(&bare, &program, Some(&home), &home, Some(&user));
        assert!(
            matches!(of_user(), Profile::Other(_)),
            "the default home is gone"
        );
        fs::create_dir_all(user.join(".hive")).expect("the default home");
        assert!(
            matches!(of_user(), Profile::Other(_)),
            "the default home stands"
        );
        let profile = profile_with(&test, &theirs);
        // The home was moved here with its record, whose entries name where it was.
        let at = hive_core::time::Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let node = hive_core::id::NodeId::new(at, [4; hive_core::id::RANDOM_BYTES]);
        crate::daemon::ids::write_ids(
            &home,
            &hive_store::ingest::Home {
                node,
                person: hive_core::id::PersonId::new(at, [5; hive_core::id::RANDOM_BYTES]),
                unfiled: hive_core::id::ProjectId::new(at, [6; hive_core::id::RANDOM_BYTES]),
            },
        )
        .expect("the ids of the home");
        let key = profile_key(&OsFiles, node, &profile).expect("a key");
        let keep = |settings: &Value| {
            crate::setup::claude::record::write(
                &OsFiles,
                &record_folder(&home, &key),
                &hive_claude::setup::Record {
                    before: None,
                    after: serde_json::to_vec(settings).expect("JSON"),
                    chained: None,
                    made: hive_claude::setup::Made {
                        hooks: true,
                        points: Vec::new(),
                    },
                },
            )
            .expect("the record of the profile");
        };
        keep(&theirs);
        assert!(
            matches!(owned(&profile), Profile::Other(_)),
            "a copy of the home that they name, which stands"
        );
        let away = test.folder().join("away");
        fs::rename(&other, &away).expect("the home moves");
        assert!(matches!(owned(&profile), Profile::Part(_)), "of the record");
        fs::rename(&away, &other).expect("the home is back");
        let gone = test.folder().join("gone");
        let record = [record_folder(&home, &key)];
        assert!(unnamed(&home, std::slice::from_ref(&profile)).is_empty());
        assert_eq!(unnamed(&home, &[]), record);
        assert_eq!(unnamed(&home, std::slice::from_ref(&gone)), record);
        // The key of a folder that is gone is that of its path, through a link that leads there too.
        assert!(holds_record(&home, &profile) && !holds_record(&home, &gone));
        let place = test.folder().join("another-place");
        fs::rename(&profile, &place).expect("the profile is renamed");
        assert!(holds_record(&home, &profile) && !holds_record(&home, &place));
        assert!(unnamed(&home, std::slice::from_ref(&profile)).is_empty());
        #[cfg(unix)]
        {
            let link = test.folder().join("a-link");
            std::os::unix::fs::symlink(&profile, &link).expect("a link");
            assert!(holds_record(&home, &link));
        }
        fs::rename(&place, &profile).expect("the profile is back");
        // The form over HTTP names no program: the record of the profile says whose it is.
        let mut over_http = settings_of(text, named(&home).as_deref());
        for (_, groups) in over_http["hooks"].as_object_mut().expect("an object") {
            *groups = json!([{"hooks": [{"type": "http", "url": "http://127.0.0.1:1/hooks/claude-code", "headers": {"Authorization": HOOK_KEY}}]}]);
        }
        keep(&over_http);
        over_http["statusLine"]["command"] = json!("the-person's-line");
        let profile = profile_with(&test, &over_http);
        assert_eq!(owned(&profile), Profile::Part(Vec::new()));
        // Its record names the folder, so that undo looks at it whatever else names it.
        assert!(kept_profiles(&home).is_empty());
        let http = record_folder(&home, &key).join("http.json");
        fs::write(http, json!({"profile": &profile}).to_string()).expect("the record");
        assert_eq!(kept_profiles(&home), std::slice::from_ref(&profile));
        // Undo forgets it where the profile is not its own any more, and keeps those it takes back.
        assert!(stale(&home, &[&profile], &[]).is_empty());
        assert!(stale(&home, &[], &record).is_empty(), "of nobody known");
        assert_eq!(stale(&home, &[], &[]), record);
        // The hooks of another daemon over HTTP are not of the record, which is stale.
        for (_, groups) in over_http["hooks"].as_object_mut().expect("an object") {
            *groups = json!([{"hooks": [{"type": "http", "url": "http://127.0.0.1:2/hooks/claude-code", "headers": {"Authorization": HOOK_KEY}}]}]);
        }
        let profile = profile_with(&test, &over_http);
        assert_eq!(owned(&profile), Profile::Other(Vec::new()));
        // A stale record: another home set the profile up since.
        let profile = profile_with(&test, &theirs);
        assert!(matches!(owned(&profile), Profile::Other(_)));
        fs::remove_dir_all(&other).expect("the other home goes");
        assert!(
            matches!(owned(&profile), Profile::Other(_)),
            "a home that is gone may be away for now"
        );
    }

    #[test]
    fn the_last_look_lets_the_program_go_only_where_none_runs_it() {
        let test = Home::new("setup-harness-look").expect("a folder of the test");
        let program = test.folder().join("bin").join("hive");
        let (home, other) = (test.folder().join("home"), test.folder().join("other"));
        let user = test.folder().join("user");
        for folder in [&home, &other] {
            fs::create_dir_all(folder).expect("a home");
        }
        let text = program.to_str().expect("text");
        let of = |program: &str, home: &Path| settings_of(program, home.to_str());
        let call = Call {
            program: program.clone(),
            prefix: None,
            home: Some(home.clone()),
            words: Again::default(),
        };
        let look = Look {
            profiles: vec![test.folder().join("profile")],
            taken: vec![test.folder().join("profile")],
            home: home.clone(),
            default_home: Some(user.join(".hive")),
            unnamed: Vec::new(),
            away: Vec::new(),
            leaves: false,
            again: Again::default(),
        };
        // The line of the file is said beside each place; the test of it is its own.
        let bare = |places: Vec<String>| -> Vec<String> {
            let place = |place: String| place.split(" (line ").next().unwrap_or("").to_owned();
            places.into_iter().map(place).collect()
        };
        let runs = |settings: &Value| match look.runs(&profile_with(&test, settings), &program) {
            Runs::ForThis(places, beside) => Runs::ForThis(bare(places), beside),
            Runs::Maybe(places) => Runs::Maybe(bare(places)),
            other => other,
        };
        assert_eq!(
            look.runs(&look.profiles[0], &program),
            Runs::No,
            "no folder"
        );
        assert_eq!(runs(&json!({"model": "a model"})), Runs::No);
        // Another program, by its whole path: a path of another form could be any.
        let elsewhere = test.folder().join("elsewhere").join("hive");
        let elsewhere = elsewhere.to_str().expect("text");
        assert_eq!(runs(&of(elsewhere, &home)), Runs::No);
        assert_eq!(
            runs(&of(text, &other)),
            Runs::ForOthers(vec![other.clone()])
        );
        // Of this home; of one that is gone, or of the default home, which is gone, it is not known.
        let mut of_this = of(text, &home);
        assert!(matches!(runs(&of_this), Runs::ForThis(_, false)));
        assert!(matches!(
            runs(&of(text, &test.folder().join("gone"))),
            Runs::Maybe(_)
        ));
        assert!(matches!(runs(&settings_of(text, None)), Runs::Maybe(_)));
        fs::create_dir_all(user.join(".hive")).expect("the default home");
        assert!(matches!(runs(&settings_of(text, None)), Runs::ForOthers(_)));
        // What still stands is named, also beside the entries of a home that stands.
        of_this.as_object_mut().expect("an object").remove("hooks");
        let line = |beside| Runs::ForThis(vec!["statusLine".to_owned()], beside);
        assert_eq!(runs(&of_this), line(false));
        of_this["hooks"] = of(text, &other)["hooks"].clone();
        assert_eq!(runs(&of_this), line(true));
        // The form with a shell names it as well, also behind another command.
        let shell = |command: String| {
            runs(&json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": command}
            ]}]}}))
        };
        let (mine, theirs) = (home.display(), other.display());
        for typed in [
            format!("\"{text}\""),
            format!("& '{text}'"),
            text.replace('\\', "/"),
        ] {
            let of_this = shell(format!("{typed} hook claude-code --home \"{mine}\""));
            assert_eq!(
                of_this,
                Runs::ForThis(vec!["Stop".to_owned()], false),
                "{typed}"
            );
            let behind = shell(format!("true && {typed} hook claude-code --home {theirs}"));
            assert_eq!(behind, Runs::ForOthers(vec![other.clone()]), "{typed}");
            // Undo takes no such line out, so it is not one of this home's to take.
            let wrapped = shell(format!(
                "true && {typed} hook claude-code --home \"{mine}\""
            ));
            assert_eq!(wrapped, Runs::Maybe(vec!["Stop".to_owned()]), "{typed}");
        }
        // A wrapper in the form with no shell names the program among its words.
        let nice = test.folder().join("nice");
        let wrapped = |program: &Path| {
            runs(&json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": nice, "args": [program, "hook", "claude-code"]}
            ]}]}}))
        };
        assert_ne!(wrapped(&program), Runs::No);
        assert_eq!(
            wrapped(&test.folder().join("elsewhere").join("hive")),
            Runs::No
        );
        let longer = shell(format!("{text}-of-another hook claude-code"));
        assert_eq!(longer, Runs::No, "a longer name is another program");
        let other_program = test.folder().join("elsewhere").join("hive");
        let behind = shell(format!(
            "true && \"{}\" hook claude-code",
            other_program.display()
        ));
        assert_eq!(behind, Runs::No, "another program behind a command");
        // What only a shell resolves may be this program, or this home.
        let maybe = Runs::Maybe(vec!["Stop".to_owned()]);
        for command in [
            format!("\"{text}\" hook claude-code --home $HOME/other"),
            format!("\"{text}\" hook claude-code --home ~/other"),
            format!("HIVE_HOME={theirs} \"{text}\" hook claude-code"),
            format!("hive hook claude-code --home {mine}"),
            format!("$HOME/bin/hive hook claude-code --home {mine}"),
        ] {
            assert_eq!(shell(command.clone()), maybe, "{command}");
            let state = owned(&look.profiles[0], &program, Some(&home), &home, Some(&user));
            assert!(
                matches!(state, Profile::Other(_) | Profile::Clear),
                "undo leaves it: {command}: {state:?}"
            );
        }
        let bare = shell(format!("hive hook claude-code --home {theirs}"));
        assert_eq!(bare, Runs::ForOthers(vec![other.clone()]));
        assert_eq!(look.sees(&program, &call, false).shared.len(), 1);
        // At the default home, an entry without a home is of this one, but not where the line sets the
        // variable of the home before the program.
        let default = Look {
            home: user.join(".hive"),
            ..look.clone()
        };
        for (before, own) in [("", true), ("HIVE_HOME=/work/other ", false)] {
            let command = format!("{before}\"{text}\" hook claude-code");
            shell(command.clone());
            let runs = default.runs(&look.profiles[0], &program);
            assert_eq!(
                matches!(runs, Runs::ForThis(..)),
                own,
                "{command}: {runs:?}"
            );
            assert_eq!(matches!(runs, Runs::Maybe(_)), !own, "{command}: {runs:?}");
        }
        assert_eq!(runs(&of_this), line(true));
        // A dry run has taken nothing out, so it passes over what undo would take.
        assert_eq!(look.sees(&program, &call, false).held.len(), 1);
        assert_eq!(look.sees(&program, &call, true), Seen::default());
        // What does not open or read is not known, where a word of Hive's stands in it.
        let file = look.profiles[0].join(SETTINGS);
        let whole = of(elsewhere, &other).to_string();
        let wide: Vec<u8> = whole.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for bytes in [
            format!("// a comment\n{whole}").into_bytes(),
            wide,
            b"[\"claude-code\"]".to_vec(),
        ] {
            fs::write(&file, bytes).expect("the settings");
            assert!(matches!(
                look.runs(&look.profiles[0], &program),
                Runs::Unknown(_)
            ));
        }
        for bytes in [&b"// a comment\n{}"[..], b"[]"] {
            fs::write(&file, bytes).expect("the settings");
            assert_eq!(look.runs(&look.profiles[0], &program), Runs::No);
        }
        fs::write(&file, [&b"\xEF\xBB\xBF"[..], whole.as_bytes()].concat()).expect("the settings");
        assert_eq!(look.runs(&look.profiles[0], &program), Runs::No);
        // A blank file holds no settings, as block B12 has it.
        fs::write(&file, b"\xEF\xBB\xBF \n").expect("the settings");
        assert_eq!(look.runs(&look.profiles[0], &program), Runs::No);
        assert_eq!(
            read(&look.profiles[0], &program, None, &Known::default()),
            Profile::Clear
        );
        fs::remove_file(&file).expect("the settings go");
        // A link to what is away for now is no profile without settings.
        #[cfg(unix)]
        {
            let away = test.folder().join("away");
            std::os::unix::fs::symlink(&away, &file).expect("a link");
            assert!(matches!(
                look.runs(&look.profiles[0], &program),
                Runs::Unknown(_)
            ));
            fs::remove_file(&file).expect("the link goes");
            let linked = test.folder().join("linked");
            std::os::unix::fs::symlink(&away, &linked).expect("a link");
            assert!(matches!(look.runs(&linked, &program), Runs::Unknown(_)));
            assert!(matches!(
                read(&linked, &program, None, &Known::default()),
                Profile::Unreadable(_)
            ));
        }
        fs::create_dir(&file).expect("a folder, which does not open as a file");
        assert!(matches!(
            look.runs(&look.profiles[0], &program),
            Runs::Unknown(_)
        ));
        assert_eq!(look.sees(&program, &call, false).held.len(), 1);
    }

    /// What keeps the program is said with the line of the file on which the command stands.
    #[test]
    fn what_keeps_the_program_is_said_with_its_line() {
        let test = Home::new("setup-harness-line").expect("a folder of the test");
        let program = test.folder().join("bin").join("hive");
        let home = test.folder().join("home");
        fs::create_dir_all(&home).expect("a home");
        let command = format!(
            "\"{}\" hook claude-code --home $HOME/hive",
            program.display()
        );
        let command = serde_json::to_string(&command).expect("JSON");
        let profile = test.folder().join("profile");
        fs::create_dir_all(&profile).expect("the profile");
        let text = format!(
            "{{\n\"hooks\": {{\n\"Stop\": [{{\"hooks\": [\n{{\"type\": \"command\", \"command\": {command}}}\n]}}]}}}}"
        );
        fs::write(profile.join(SETTINGS), text).expect("the settings");
        let call = Call {
            program: program.clone(),
            prefix: None,
            home: Some(home.clone()),
            words: Again::default(),
        };
        let look = Look {
            profiles: vec![profile],
            taken: Vec::new(),
            home,
            default_home: None,
            unnamed: Vec::new(),
            away: Vec::new(),
            leaves: false,
            again: Again::default(),
        };
        let seen = look.sees(&program, &call, false);
        assert_eq!(seen.held.len(), 1, "{seen:?}");
        assert!(seen.held[0].1.contains("Stop (line 4)"), "{seen:?}");
    }

    /// A hook that calls the program keeps it, whatever words follow, since it would call nothing once
    /// that is gone. A program beside it, and a file whose name begins as its name does, keep nothing.
    #[test]
    fn a_hook_that_calls_the_program_keeps_it_whatever_words_follow() {
        let test = Home::new("setup-harness-calls").expect("a folder of the test");
        let program = test.folder().join("bin").join("hive");
        let (home, other) = (test.folder().join("home"), test.folder().join("other"));
        for folder in [&home, &other, &test.folder().join("bin")] {
            fs::create_dir_all(folder).expect("a folder");
        }
        fs::write(&program, "a program").expect("a program");
        let text = program.to_str().expect("text");
        let (home_text, other_text) = (home.to_str().expect("text"), other.to_str().expect("text"));
        let look = Look {
            profiles: vec![test.folder().join("profile")],
            taken: Vec::new(),
            home: home.clone(),
            default_home: None,
            unnamed: Vec::new(),
            away: Vec::new(),
            leaves: false,
            again: Again::default(),
        };
        let runs = |handler: Value| {
            let settings = json!({"hooks": {"Stop": [{"hooks": [handler]}]}});
            look.runs(&profile_with(&test, &settings), &program)
        };
        let args = |program: &str, args: &[&str]| {
            runs(json!({"type": "command", "command": program, "args": args}))
        };
        let shell = |command: String| runs(json!({"type": "command", "command": command}));
        let mine = ["hook", "--mine", "claude-code"];
        for kept in [
            args(text, &mine),
            args(text, &[]),
            args(
                text,
                &["hook", "--mine", "claude-code", "--home", home_text],
            ),
            args("nice", &[&[text][..], &mine].concat()),
            args("sh", &["-c", &format!("'{text}' hook --mine claude-code")]),
            shell(format!("\"{text}\" hook --mine claude-code")),
            shell(format!("'{text}' hook claude-code --mine")),
            shell(format!("& '{text}' list")),
            shell(format!("true && '{text}' list")),
            shell(format!("'{text}'")),
        ] {
            assert!(matches!(kept, Runs::Maybe(_)), "{kept:?}");
        }
        for of_another in [
            args(
                text,
                &["hook", "--mine", "claude-code", "--home", other_text],
            ),
            shell(format!(
                "\"{text}\" hook --mine claude-code --home \"{other_text}\""
            )),
        ] {
            assert_eq!(of_another, Runs::ForOthers(vec![other.clone()]));
        }
        let beside = test.folder().join("elsewhere").join("hive");
        let beside = beside.to_str().expect("text");
        for free in [
            args(beside, &mine),
            args("notify", &["done"]),
            args("notify", &[&format!("{text}.log")]),
            shell(format!("\"{beside}\" hook --mine claude-code")),
            shell(format!("cat \"{text}.log\"")),
            runs(json!({"type": "prompt", "prompt": text})),
        ] {
            assert_eq!(free, Runs::No);
        }
        #[cfg(unix)]
        {
            let link = test.folder().join("a-link");
            std::os::unix::fs::symlink(&program, &link).expect("a link");
            let link = link.to_str().expect("text");
            assert!(matches!(args(link, &mine), Runs::Maybe(_)));
            let typed = shell(format!("{link} hook --mine claude-code"));
            assert!(matches!(typed, Runs::Maybe(_)), "{typed:?}");
        }
    }

    /// The line that is said is the one of the hook that keeps the program, also where another hook of
    /// the point runs the same program for a home that stands.
    #[test]
    fn a_hook_with_words_of_the_persons_is_said_with_its_own_line() {
        let test = Home::new("setup-harness-own-line").expect("a folder of the test");
        let program = test.folder().join("bin").join("hive");
        let other = test.folder().join("other");
        let profile = test.folder().join("profile");
        for folder in [&other, &profile] {
            fs::create_dir_all(folder).expect("a folder");
        }
        let hook = |more: &[&str]| {
            let args = [&["hook"][..], more, &["claude-code"]].concat();
            json!({"type": "command", "command": program, "args": args}).to_string()
        };
        let of_other = json!({"type": "command", "command": program,
            "args": ["hook", "claude-code", "--home", other]});
        let text = format!(
            "{{\n\"hooks\": {{\n\"Stop\": [{{\"hooks\": [\n{of_other},\n{}\n]}}]}}}}",
            hook(&["--mine"])
        );
        fs::write(profile.join(SETTINGS), text).expect("the settings");
        let look = Look {
            profiles: vec![profile.clone()],
            taken: Vec::new(),
            home: test.folder().join("home"),
            default_home: None,
            unnamed: Vec::new(),
            away: Vec::new(),
            leaves: false,
            again: Again::default(),
        };
        assert_eq!(
            look.runs(&profile, &program),
            Runs::Maybe(vec!["Stop (line 5)".to_owned()])
        );
    }

    /// Where one of two hard links goes, the other stays: each is a program of its own.
    #[test]
    fn a_hard_link_to_the_program_is_another_program() {
        let test = Home::new("setup-harness-linked").expect("a folder of the test");
        let (one, two) = (test.folder().join("one"), test.folder().join("two"));
        fs::write(&one, b"a program").expect("a program");
        fs::hard_link(&one, &two).expect("a hard link");
        assert!(names(one.to_str().expect("text"), &one));
        assert!(!names(two.to_str().expect("text"), &one));
        let round = test
            .folder()
            .join("..")
            .join(test.folder().file_name().expect("a name"));
        let round = round.join("one");
        assert!(
            names(round.to_str().expect("text"), &one),
            "another spelling"
        );
    }

    /// Of a folder that is not there nothing is known, and one that does not read is there.
    #[test]
    fn a_profile_that_is_not_there_is_away_where_a_record_knows_it() {
        let at = |name: &str| PathBuf::from("/no-folder-of-a-test").join(name);
        let (gone, other) = (at("gone"), at("other"));
        let of = |states: &[(PathBuf, Profile)]| away(&at("home"), &[&gone, &other], states);
        let not_there = |profile: &PathBuf| (profile.clone(), Profile::NoFolder);
        assert_eq!(
            of(&[not_there(&gone), not_there(&gone), not_there(&at("typed"))]),
            std::slice::from_ref(&gone),
            "each once, and none that no record knows"
        );
        assert_eq!(of(&[not_there(&gone), not_there(&other)]).len(), 2);
        for state in [
            Profile::Clear,
            Profile::Set,
            Profile::Unreadable("why".to_owned()),
        ] {
            assert!(of(&[(gone.clone(), state)]).is_empty(), "the look says it");
        }
    }

    /// A folder that is gone is found in another spelling of its letters where the system takes them for
    /// one, but not where two would fit.
    #[test]
    fn a_folder_that_is_gone_is_found_as_the_system_spells_it() {
        let at = |name: &str| std::env::temp_dir().join("no-folder-of-a-test").join(name);
        let (one, other) = (at("one"), at("ONE"));
        let blind = System::here() != System::Linux;
        assert_eq!(gone_as(&at("one"), &[&other, &one]), [&one], "exactly");
        let found = gone_as(&at("One"), &[&one, &one]);
        assert_eq!(found, if blind { vec![&one] } else { Vec::new() });
        let found = gone_as(&at("One"), &[&one, &other]);
        assert_eq!(found.len(), if blind { 2 } else { 0 });
        assert!(gone_as(&at("another"), &[&one, &other]).is_empty());
    }

    #[test]
    fn a_line_to_type_names_the_program_and_the_home_that_it_is_for() {
        let full = |name: &str| PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }).join(name);
        let (program, prefix, home) = (full("hive"), full("prefix"), full("home"));
        let own = Call {
            program: program.clone(),
            prefix: None,
            home: None,
            words: Again::default(),
        };
        let there = Call {
            prefix: Some(prefix.clone()),
            home: Some(home.clone()),
            ..own.clone()
        };
        let word = |path: &Path| shell::quoted(path).expect("a plain name").word;
        let (called, prefix, home) = (
            quoted(&program.to_string_lossy()),
            word(&prefix),
            word(&home),
        );
        let bare = quoted(&there.home.as_ref().expect("a home").to_string_lossy());
        for (words, more) in [
            ("setup", format!(" --prefix {prefix} --home {home}")),
            ("setup --undo", format!(" --prefix {prefix} --home {home}")),
            ("setup claude", format!(" with HIVE_HOME set to {bare}")),
            ("daemon start", format!(" with HIVE_HOME set to {bare}")),
        ] {
            for (call, more) in [(&own, ""), (&there, more.as_str())] {
                let line = call
                    .line(words, &[])
                    .replace("& ", "")
                    .replace(" (in PowerShell)", "");
                assert_eq!(line, format!("{called} {words}{more}"));
            }
        }
        let odd = own.line("setup --undo", &[Path::new("a$(b)")]);
        let after = if cfg!(windows) {
            " (in PowerShell)"
        } else {
            ""
        };
        assert_eq!(
            odd,
            format!("{called} setup --undo --config-dir 'a$(b)'{after}"),
            "one shell reads the whole line"
        );
        // What goes on from a run repeats its words, but for a folder that undo would stop for.
        let test = Home::new("setup-harness-again").expect("a folder of the test");
        let (stands, away) = (test.folder().to_path_buf(), test.folder().join("away"));
        let words = Again::of(&Options {
            undo: true,
            profiles: vec![stands.clone(), away.clone()],
            gone: vec![away.clone()],
            no_path: true,
            no_logon: true,
            no_harness: true,
            remove_home: true,
            dry_run: true,
            json: true,
            ..Options::default()
        });
        let run = there.after(&words);
        let plain = |line: String| line.replace("& ", "").replace(" (in PowerShell)", "");
        let (stands, gone) = (word(&stands), word(&away));
        let flags = "--no-path --no-logon --no-harness --remove-home";
        let places = format!("--prefix {prefix} --home {home}");
        assert_eq!(
            plain(run.again("setup --undo", &[&away], "")),
            format!("{called} setup --undo {flags} {places} --config-dir {stands} --gone {gone}")
        );
        assert!(
            !run.whole()
                .again("setup --undo", &[], "")
                .contains(NO_HARNESS)
        );
        let setup = plain(run.again("setup", &[], ""));
        assert!(setup.contains(&format!("--config-dir {gone}")), "{setup}");
    }

    #[test]
    fn a_line_to_type_is_quoted_where_a_path_holds_a_space() {
        assert_eq!(
            typed(Path::new("hive"), "setup --undo"),
            "hive setup --undo"
        );
        let spaced = typed(Path::new("a b"), "setup --undo");
        assert!(spaced.starts_with("\"a b\" setup --undo"), "{spaced}");
        assert_eq!(spaced.contains("PowerShell"), cfg!(windows));
        let signs = typed(Path::new("a$(b)"), "setup --undo");
        let (before, after) = if cfg!(windows) {
            ("& ", " (in PowerShell)")
        } else {
            ("", "")
        };
        assert_eq!(signs, format!("{before}'a$(b)' setup --undo{after}"));
        assert_eq!(
            typed(Path::new("a\nb"), "setup --undo"),
            format!(r"'the program a\u{{a}}b' setup --undo{after}")
        );
        // A path that no line holds keeps the program of the line from running too.
        let odd = Call {
            program: "hive".into(),
            prefix: Some("a\nb".into()),
            home: None,
            words: Again::default(),
        };
        assert_eq!(
            odd.line("setup --undo", &[]),
            format!(r#""the program hive" setup --undo --prefix 'the folder a\u{{a}}b'{after}"#)
        );
        assert!(named(Path::new("a$(b)")).contains("--config-dir 'a$(b)'"));
    }

    #[test]
    fn a_hook_in_the_form_with_a_shell_is_read_without_its_quotes() {
        let named = |home: Option<&str>| Some(("/a b/hive".to_owned(), home.map(str::to_owned)));
        for (command, names) in [
            ("\"/a b/hive\" hook claude-code", named(None)),
            (
                "& '/a b/hive' hook claude-code --home '/c d'",
                named(Some("/c d")),
            ),
            ("/a b/hive hook claude-code --home /c", named(Some("/c"))),
            ("/a b/hive statusline", None),
        ] {
            assert_eq!(typed_names(command), names, "{command}");
        }
    }

    #[test]
    fn the_profiles_are_named_or_of_the_environment() {
        let user = Path::new("users").join("someone");
        let named = [PathBuf::from("one"), PathBuf::from("two")];
        let none = |_: &str| None;
        assert_eq!(profiles(&named, &none, &user), named);
        assert_eq!(profiles(&[], &none, &user), [user.join(".claude")]);
        let env = |name: &str| (name == CONFIG_VAR).then(|| OsString::from("elsewhere"));
        assert_eq!(profiles(&[], &env, &user), [PathBuf::from("elsewhere")]);
        assert_eq!(
            words(Path::new("one"), true),
            ["setup", "claude", "--undo", "--config-dir", "one"].map(OsString::from)
        );
    }

    /// A file beside the folders of the records is no record.
    #[test]
    fn a_file_beside_the_records_is_none_that_undo_leaves() {
        let home = Home::new("setup-harness-beside").expect("a folder of the test");
        let records = home.folder().join("setup").join("claude");
        fs::create_dir_all(records.join("a-profile")).expect("a folder");
        fs::write(records.join("notes.txt"), "mine").expect("a file of the person");
        assert_eq!(records_left(home.folder(), &[], &[]), Vec::new());
        fs::write(records.join("a-profile").join("record.json"), "{").expect("a record");
        let left = [(records.join("a-profile"), false)];
        assert_eq!(records_left(home.folder(), &[], &[]), left);
    }
}
