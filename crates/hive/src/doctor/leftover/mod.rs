//! The check of the leftovers: a hook, a status line or a plugin of a tool that Hive replaces
//! (`docs/architecture.md`, section 10) which is still installed beside Hive's, which of the two
//! acts, and how the person takes it out. The check reads and changes nothing.
//!
//! Hive ships no names of such tools, since they are the person's own. The person names them once,
//! in the file [`list::FILE`] of the home, and [`list`] reads it. What the list does not name is
//! counted and never called a leftover. Without the list the check is a `skip`.
//!
//! It looks where the check of the hooks looks: at the `settings.json` of each profile, at the
//! project's `.claude/settings.json` and `.claude/settings.local.json` of the folder that the
//! doctor runs in, and at the managed settings that the doctor can read. In each it reads the
//! handlers of the type `command` at every point, the status line, the plugins that
//! `enabledPlugins` switches on, whose own files it does not open, and the other members that run a
//! program ([`MEMBERS`]). Where Hive's status line stands in a profile, it looks at the person's own
//! one too, which Hive keeps and runs inside its own.
//!
//! **What is seen.** A command in which the file name of a listed program stands as a word, however its
//! path is written ([`runs::names`]). It is shown with its file, its line and its text, which passes
//! the sanitizer of the home first.
//!
//! **What is advised.** A leftover is a `warn`: Hive works beside it. The advice names first what Hive
//! has to have shown beside the tool, and then the one entry that is taken out. It stands only where
//! the entry is one plain call of the listed script ([`runs::only_script`]) or a plugin, so that
//! nothing else can go with it. Every other entry in which a tool is seen is the person's to judge
//! ([`undecided`]), and gives no advice. A tool whose work this build does not do yet
//! ([`tools::Tool::stays`]) is named, with who acts, and said to stay, and gives no advice either.
//!
//! What it does not look at it says as well: a skill, an entry at logon, an MCP server, a file of
//! instructions and the files of a plugin. Where no settings file read, it is a `skip` and no `pass`.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_rules::sanitizer::{Finder, Masked, mask};
use serde_json::Value;

pub mod lines;
pub mod list;
pub mod runs;
pub mod tools;

#[cfg(test)]
mod tests;

use self::lines::{Lines, Step};
use self::list::{List, Unread};
use self::runs::{is_the_mark, names, only_script};
use self::tools::Tool;
use super::checks::harness::{LOCAL_SETTINGS, PROJECT, SETTINGS, SETTINGS_MOST, usual};
use super::checks::{Given, is_the};
use super::report::{Check, Findings, Id, State};
use crate::cli::out::text::printable;
use crate::daemon::sources::SystemClock;
use crate::sanitizer::HomeSanitizer;
use crate::setup::harness::{Known, line_not_back, named, parsed};

/// The page that says how a tool is switched off and on again.
pub const PAGE: &str = "docs/switching-off.md";

/// The members of the settings that run a program, beside the hooks and the status line. A tool there is
/// shown, and gets no advice: Hive takes the place of none of them.
const MEMBERS: [&str; 9] = [
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "fileSuggestion",
    "gcpAuthRefresh",
    "otelHeadersHelper",
    "policyHelper",
    "processWrapper",
    "subagentStatusLine",
];

/// Whose a settings file is.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Whose {
    /// The person's, in this profile.
    Profile(PathBuf),
    /// The project's of the folder that the doctor runs in.
    Project,
    /// The administrator's of the machine.
    Managed,
}

/// Where in a settings file something of a tool stands.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Place {
    /// A handler at this point of the hooks.
    Hook(String),
    /// The status line.
    Line,
    /// The person's own status line, which Hive's runs.
    Kept,
    /// A plugin that the settings switch on, by its name.
    Plugin(String),
    /// Another member that runs a program, of [`MEMBERS`].
    Member(&'static str),
}

/// One entry of a settings file in which a tool of the list is seen.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Entry {
    place: Place,
    /// The line of the file on which it begins. The person's own status line that Hive runs stands
    /// in no settings file.
    line: Option<usize>,
    /// The command with its words, as the settings hold it. A plugin has none.
    command: Option<String>,
    /// The path of the script, where the command runs that and nothing else.
    script: Option<String>,
    /// The tools that are seen, each with the name of the list that told it.
    told: Vec<(Tool, String)>,
}

impl Entry {
    /// The names that told the tool.
    fn of(&self, tool: Tool) -> impl Iterator<Item = &str> {
        let of_tool = self.told.iter().filter(move |(told, _)| *told == tool);
        of_tool.map(|(_, mark)| mark.as_str())
    }
}

/// A settings file that read.
struct Look {
    file: PathBuf,
    whose: Whose,
    settings: Value,
    /// Its text, without the byte order mark.
    text: String,
    known: Known,
}

/// What gives the values that the sanitizer of the home looks for, or `None` where it is closed.
type Values<'a> = &'a dyn Fn() -> Option<Arc<dyn Finder>>;

/// The check, under the name that the table of the doctor gives it.
pub fn leftover(id: Id, given: &Given<'_>) -> Check {
    leftover_where(id, given, Tool::stays, &|| {
        let sanitizer = HomeSanitizer::of(&given.home, Arc::new(SystemClock));
        sanitizer.ready();
        let values: Arc<dyn Finder> = sanitizer.values().ok()?;
        Some(values)
    })
}

/// [`leftover`], where `stays` says until when a tool stays. `values` is asked once at the most, and
/// not before a command is to be shown.
fn leftover_where(
    id: Id,
    given: &Given<'_>,
    stays: fn(Tool) -> Option<&'static str>,
    values: Values<'_>,
) -> Check {
    let file = given.home.join(list::FILE);
    let list = match list::read(&file) {
        Ok(Some(list)) => list,
        Ok(None) => {
            return Check::skip(
                id,
                format!(
                    "{} is not there, so no hook is called a leftover: it names the tools that Hive replaces on this node, and {PAGE} shows one",
                    file.display()
                ),
            );
        }
        Err(Unread(why)) => {
            return Check::warn(
                id,
                format!(
                    "{} does not read, so nobody can tell a leftover: {why}",
                    file.display()
                ),
                format!("mend {}, as {PAGE} shows it", file.display()),
            );
        }
    };
    let mut findings = Findings::of(id);
    let looks = looks(given, &mut findings);
    if looks.is_empty() {
        // A file that did not read is a finding of its own, and is no pass either.
        return if findings.state() == State::Pass {
            Check::skip(
                id,
                "no settings file of the harness was there to read, so no tool was looked for",
            )
        } else {
            findings.check()
        };
    }
    // The hooks of a project and of the machine run in the sessions of every profile.
    let in_a_profile = looks.iter().any(|look| {
        matches!(look.whose, Whose::Profile(_)) && holds_hives(&look.settings, &look.known)
    });
    let off = looks
        .iter()
        .find(|look| {
            look.settings
                .get("disableAllHooks")
                .and_then(Value::as_bool)
                == Some(true)
        })
        .map(|look| look.file.as_path());
    let mut others = 0;
    let mut held: Vec<(&Look, Vec<Entry>)> = Vec::new();
    for look in &looks {
        let kept = match &look.whose {
            Whose::Profile(profile) => line(&look.settings)
                .filter(|line| look.known.runs_in_line(line))
                .and_then(|_| line_not_back(&given.home, profile, false)),
            Whose::Project | Whose::Managed => None,
        };
        let (entries, untold) = entries(look, kept.as_deref(), &list);
        others += untold;
        held.push((look, entries));
    }
    // The scripts that each name of the list tells, with `None` for a command of any other form, which
    // may run one more.
    let mut scripts: BTreeMap<&str, BTreeSet<Option<&str>>> = BTreeMap::new();
    for entry in held.iter().flat_map(|(_, entries)| entries) {
        for (_, mark) in &entry.told {
            scripts
                .entry(mark)
                .or_default()
                .insert(entry.script.as_deref());
        }
    }
    let finder = OnceCell::new();
    let shown = |command: &str| shown(command, &**finder.get_or_init(values).as_ref()?);
    for (look, entries) in &held {
        let said = Said {
            given,
            file: &look.file,
            whose: &look.whose,
            beside: match look.whose {
                Whose::Profile(_) => holds_hives(&look.settings, &look.known),
                Whose::Project | Whose::Managed => in_a_profile,
            },
            off,
            stays,
            two_scripts: &|mark| scripts.get(mark).is_some_and(|scripts| scripts.len() > 1),
            shown: &shown,
        };
        for tool in Tool::ALL {
            say(&said, tool, entries, &mut findings);
        }
    }
    let named: Vec<&str> = list.tools().map(Tool::words).collect();
    findings.pass(if named.is_empty() {
        format!("{} names no tool", file.display())
    } else {
        format!(
            "looked for {} at hooks, statusLine, enabledPlugins, {} of {} {} and nowhere else: a skill, an entry at logon, an MCP server, a file of instructions and the files of a plugin are not looked at",
            named.join(", "),
            MEMBERS.join(", "),
            looks.len(),
            if looks.len() == 1 { "settings file" } else { "settings files" }
        )
    });
    if let Err(why) = given.machine.here() {
        findings.pass(format!(
            "the settings of a project were not looked at, since the folder that the doctor runs in is not known: {why}"
        ));
    }
    if others > 0 {
        findings.pass(format!(
            "{others} {} of other programs, which {} does not name: none is called a leftover",
            if others == 1 { "hook" } else { "hooks" },
            list::FILE
        ));
    }
    findings.check()
}

/// The settings files that read. One that does not is a finding.
fn looks(given: &Given<'_>, findings: &mut Findings) -> Vec<Look> {
    let program = given.program().ok();
    let program = program.as_deref().unwrap_or(Path::new("hive"));
    let mut looks = Vec::new();
    for (file, whose) in files(given) {
        match settings(&file) {
            None => {}
            Some(Err(why)) => findings.warn(
                format!(
                    "{} cannot be read, so nobody can tell whether it holds a leftover: {why}",
                    file.display()
                ),
                match whose {
                    Whose::Managed => {
                        "ask the administrator of the machine to let the user read the file"
                            .to_owned()
                    }
                    Whose::Profile(_) | Whose::Project => {
                        format!("mend the JSON of {}", file.display())
                    }
                },
            ),
            Some(Ok((settings, text))) => {
                let known = match &whose {
                    Whose::Profile(profile) => Known::of(&given.home, profile, program),
                    Whose::Project | Whose::Managed => Known::of(&given.home, &given.home, program),
                };
                looks.push(Look {
                    file,
                    whose,
                    settings,
                    text,
                    known,
                });
            }
        }
    }
    looks
}

/// The words of a command as the person may see them: a value that the sanitizer finds is masked,
/// and a sign that moves the cursor is written out. `None` where the sanitizer holds the text.
fn shown(command: &str, finder: &dyn Finder) -> Option<String> {
    let text = match mask(command.as_bytes(), finder) {
        Masked::Clean => command.to_owned(),
        Masked::Rewritten(rewritten) => String::from_utf8(rewritten.into_text()).ok()?,
        Masked::Held(_) => return None,
    };
    Some(printable(&text).into_owned())
}

/// The settings files that the check reads, each once.
fn files(given: &Given<'_>) -> Vec<(PathBuf, Whose)> {
    let mut files: Vec<(PathBuf, Whose)> = given
        .profiles
        .iter()
        .chain(&given.beside)
        .map(|profile| (profile.join(SETTINGS), Whose::Profile(profile.clone())))
        .collect();
    // Under `--no-harness` Hive has no hook in any session, and nothing stands beside it.
    if files.is_empty() {
        return files;
    }
    if let Ok(here) = given.machine.here() {
        for name in [SETTINGS, LOCAL_SETTINGS] {
            files.push((here.join(PROJECT).join(name), Whose::Project));
        }
    }
    for managed in given.machine.managed_settings() {
        files.push((managed, Whose::Managed));
    }
    let mut once: Vec<(PathBuf, Whose)> = Vec::new();
    for (file, whose) in files {
        if !once.iter().any(|(known, _)| is_the(known, &file)) {
            once.push((file, whose));
        }
    }
    once
}

/// A settings file as JSON, with its text: `None` where there is none, and the error where it does not
/// read.
fn settings(file: &Path) -> Option<Result<(Value, String), String>> {
    let bytes = match fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => return Some(Err(error.to_string())),
        Ok(metadata) if metadata.len() > SETTINGS_MOST => {
            return Some(Err(format!("it holds more than {SETTINGS_MOST} bytes")));
        }
        Ok(_) => fs::read(file),
    };
    Some(bytes.map_err(|error| error.to_string()).and_then(|bytes| {
        let settings = parsed(&bytes).map_err(|error| error.to_string())?;
        let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
        let text = text
            .strip_prefix('\u{feff}')
            .map(str::to_owned)
            .unwrap_or(text);
        Ok((settings, text))
    }))
}

/// The handlers of the hooks in the settings, each with its point, the place of its group there and
/// its own place in the group.
fn handlers(settings: &Value) -> impl Iterator<Item = (&str, usize, usize, &Value)> {
    let points = settings.get("hooks").and_then(Value::as_object);
    points.into_iter().flatten().flat_map(|(point, groups)| {
        let groups = groups.as_array().into_iter().flatten().enumerate();
        groups.flat_map(move |(group, of)| {
            let handlers = of.get("hooks").and_then(Value::as_array);
            let handlers = handlers.into_iter().flatten().enumerate();
            handlers.map(move |(at, handler)| (point.as_str(), group, at, handler))
        })
    })
}

/// The command of the status line in the settings.
fn line(settings: &Value) -> Option<&str> {
    settings.get("statusLine")?.get("command")?.as_str()
}

/// Whether the settings hold a hook of Hive's.
fn holds_hives(settings: &Value, known: &Known) -> bool {
    handlers(settings).any(|(_, _, _, handler)| known.runs_in_hook(handler))
}

/// The entries of a settings file in which a tool of the list is seen, and how many hooks are neither
/// Hive's nor told by the list. `kept` is the person's own status line, where Hive's runs it.
fn entries(look: &Look, kept: Option<&str>, list: &List) -> (Vec<Entry>, usize) {
    let (settings, known) = (&look.settings, &look.known);
    let mut entries = Vec::new();
    let mut untold = 0;
    let lines = Lines::of(&look.text);
    let line_at = |path: &[Step<'_>]| lines.as_ref()?.at(path);
    let read = |command: &str, args: Option<&[&str]>, place: Place, path: &[Step<'_>]| {
        let texts: Vec<&str> = std::iter::once(&command)
            .chain(args.unwrap_or_default())
            .copied()
            .collect();
        let told: Vec<(Tool, String)> = list
            .programs()
            .filter(|(_, mark)| names(&texts, mark))
            .map(|(tool, mark)| (tool, mark.to_owned()))
            .collect();
        (!told.is_empty()).then(|| Entry {
            place,
            line: (!path.is_empty()).then(|| line_at(path)).flatten(),
            command: Some(texts.join(" ")),
            script: only_script(command, args),
            told,
        })
    };
    for (point, group, at, handler) in handlers(settings) {
        if known.is_hook(handler) {
            continue;
        }
        let command = (handler.get("type").and_then(Value::as_str) == Some("command"))
            .then(|| handler.get("command").and_then(Value::as_str))
            .flatten();
        let args = handler.get("args").and_then(Value::as_array);
        let is_text = args.is_none_or(|args| args.iter().all(Value::is_string));
        let args: Option<Vec<&str>> =
            args.map(|args| args.iter().filter_map(Value::as_str).collect());
        let place = Place::Hook(point.to_owned());
        let path = [
            Step::Key("hooks"),
            Step::Key(point),
            Step::At(group),
            Step::Key("hooks"),
            Step::At(at),
        ];
        match command.and_then(|command| read(command, args.as_deref(), place, &path)) {
            Some(entry) => entries.push(Entry {
                // A word that is no text is not shown, so the entry is not the one that is shown.
                script: entry.script.filter(|_| is_text),
                ..entry
            }),
            None if !known.runs_in_hook(handler) => untold += 1,
            None => {}
        }
    }
    if let Some(line) = line(settings).filter(|line| !known.is_line(line)) {
        entries.extend(read(line, None, Place::Line, &[Step::Key("statusLine")]));
    }
    entries.extend(kept.and_then(|kept| read(kept, None, Place::Kept, &[])));
    for member in MEMBERS {
        let value = settings.get(member);
        let command = value.and_then(|value| {
            let held = || value.get("command").or_else(|| value.get("path"))?.as_str();
            value.as_str().or_else(held)
        });
        let place = Place::Member(member);
        entries.extend(command.and_then(|line| read(line, None, place, &[Step::Key(member)])));
    }
    let plugins = settings.get("enabledPlugins").and_then(Value::as_object);
    // The settings name the versions of a plugin that is on, or say `true`.
    let on = plugins
        .into_iter()
        .flatten()
        .filter(|(_, on)| !matches!(on, Value::Null | Value::Bool(false)));
    for (plugin, _) in on {
        let told: Vec<(Tool, String)> = list
            .plugins()
            .filter(|(_, mark)| mark == plugin)
            .map(|(tool, mark)| (tool, mark.to_owned()))
            .collect();
        if !told.is_empty() {
            entries.push(Entry {
                place: Place::Plugin(plugin.clone()),
                line: line_at(&[Step::Key("enabledPlugins"), Step::Key(plugin)]),
                command: None,
                script: None,
                told,
            });
        }
    }
    (entries, untold)
}

/// Where the findings of one file are said.
struct Said<'a> {
    given: &'a Given<'a>,
    file: &'a Path,
    whose: &'a Whose,
    /// Whether a hook of Hive's runs in the sessions that read the file.
    beside: bool,
    /// A file that was read and turns the hooks off.
    off: Option<&'a Path>,
    /// Until when a tool stays.
    stays: fn(Tool) -> Option<&'static str>,
    /// Whether a name of the list tells more than one script in the settings, or may do so.
    two_scripts: &'a dyn Fn(&str) -> bool,
    /// The words of a command as the person may see them.
    shown: &'a dyn Fn(&str) -> Option<String>,
}

/// Says what one file holds of one tool.
fn say(at: &Said<'_>, tool: Tool, entries: &[Entry], findings: &mut Findings) {
    let file = at.file.display();
    let words = tool.words();
    let stays = (at.stays)(tool)
        .map(|until| format!(". It stays {until}"))
        .unwrap_or_default();
    let mut ran: Vec<&Entry> = Vec::new();
    let mut ways: Vec<String> = Vec::new();
    for entry in entries.iter().filter(|one| one.of(tool).next().is_some()) {
        match way_out(at, tool, entry) {
            Ok(way) => {
                ran.push(entry);
                ways.push(way);
            }
            Err(why) => findings.pass(format!(
                "{file} names {words} ({}) {}: {}. Look at it yourself, since it {why}{stays}",
                marks(tool, &[entry]),
                places(&[entry]),
                spots(at, &[entry]),
            )),
        }
    }
    if ran.is_empty() {
        return;
    }
    let acts = at.off.map_or_else(
        || who_acts(at.beside, &ran),
        |off| format!("{} sets disableAllHooks, so it may not act", off.display()),
    );
    let what = format!(
        "{file} holds {words} ({}) {}: {acts}. It stands {}{stays}",
        marks(tool, &ran),
        places(&ran),
        spots(at, &ran),
    );
    // Where no hook of Hive's stands, the tool is all that there is, and nothing is left over.
    let is_beside = at.beside || ran.iter().any(|one| one.place == Place::Kept);
    if !stays.is_empty() || !is_beside {
        findings.pass(what);
        return;
    }
    let ways = ways.join(", and ");
    findings.warn(
        what,
        format!(
            "keep {words} until Hive has shown the same beside it: {}. Then {}, with a copy of what you take out, which is the way back ({PAGE})",
            tool.shown(),
            match at.whose {
                Whose::Managed =>
                    format!("ask the administrator of the machine to change the file: {ways}"),
                Whose::Profile(_) | Whose::Project => ways,
            }
        ),
    );
}

/// The line of an entry, for the person.
fn spot(entry: &Entry) -> String {
    match (&entry.place, entry.line) {
        (Place::Kept, _) => "inside Hive's status line".to_owned(),
        (_, Some(line)) => format!("at line {line}"),
        (_, None) => "at a line that was not found".to_owned(),
    }
}

/// Where the entries stand in the file, and the command of each as it stands there.
fn spots(at: &Said<'_>, entries: &[&Entry]) -> String {
    let spots: Vec<String> = entries
        .iter()
        .map(|one| match one.command.as_deref().map(at.shown) {
            None => spot(one),
            Some(Some(command)) => format!("{} as `{command}`", spot(one)),
            Some(None) => format!(
                "{} in a command that is not shown, since the sanitizer is closed or keeps it back",
                spot(one)
            ),
        })
        .collect();
    spots.join(", and ")
}

/// The names of the list that told the tool in these, each once.
fn marks(tool: Tool, entries: &[&Entry]) -> String {
    let mut marks: Vec<&str> = Vec::new();
    for mark in entries.iter().flat_map(|one| one.of(tool)) {
        if !marks.contains(&mark) {
            marks.push(mark);
        }
    }
    marks.join(", ")
}

/// Where these stand, each once.
fn places(entries: &[&Entry]) -> String {
    let mut points: Vec<&str> = Vec::new();
    let mut rest: Vec<&str> = Vec::new();
    for entry in entries {
        let (all, one) = match &entry.place {
            Place::Hook(point) => (&mut points, point.as_str()),
            Place::Member(member) => (&mut points, *member),
            Place::Line => (&mut rest, "as the status line"),
            Place::Kept => (&mut rest, "as the status line that Hive's runs"),
            Place::Plugin(_) => (&mut rest, "as a plugin"),
        };
        if !all.contains(&one) {
            all.push(one);
        }
    }
    let hooks = (!points.is_empty()).then(|| format!("at {}", points.join(", ")));
    hooks
        .into_iter()
        .chain(rest.into_iter().map(str::to_owned))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// Which of the two acts. The hooks of a profile run in every session of it. A rule of Hive's acts
/// in the sessions that Hive launched and in no other (`docs/concepts/interceptor.md`).
fn who_acts(beside: bool, ran: &[&Entry]) -> String {
    let mut acts: Vec<&str> = Vec::new();
    let hooks = ran
        .iter()
        .any(|one| matches!(one.place, Place::Hook(_) | Place::Plugin(_)));
    if hooks {
        acts.push(if beside {
            "in a session that you start yourself it acts and Hive only records, and in one that Hive launched both act"
        } else {
            "it acts alone, since no hook of Hive's runs there"
        });
    }
    for one in ran {
        let act = match one.place {
            Place::Line => "the harness runs one status line, which is this one and not Hive's",
            Place::Kept => "Hive's status line runs it and prints what it prints, so both act",
            Place::Hook(_) | Place::Plugin(_) | Place::Member(_) => continue,
        };
        if !acts.contains(&act) {
            acts.push(act);
        }
    }
    acts.join("; ")
}

/// Why nobody but the person can say what of an entry is to be taken out for a tool, or `None` where the
/// entry is one plain call of its script, or its plugin, and nothing else.
fn undecided(at: &Said<'_>, tool: Tool, entry: &Entry) -> Option<String> {
    if entry.told.iter().any(|(told, _)| *told != tool) {
        return Some("has to do with another tool of the list as well".to_owned());
    }
    if let Place::Member(member) = entry.place {
        return Some(format!(
            "is the program of {member}, which the harness needs for itself"
        ));
    }
    if matches!(entry.place, Place::Plugin(_)) {
        return None;
    }
    let script = entry.script.as_deref().unwrap_or_default();
    if !entry.of(tool).any(|mark| is_the_mark(script, mark)) {
        return Some("is no plain call of that program and nothing else".to_owned());
    }
    entry
        .of(tool)
        .find(|mark| (at.two_scripts)(mark))
        .map(|mark| format!("may be one of several programs that the name {mark} tells"))
}

/// How the person takes out an entry, or why that is theirs to judge.
fn way_out(at: &Said<'_>, tool: Tool, entry: &Entry) -> Result<String, String> {
    if let Some(why) = undecided(at, tool, entry) {
        return Err(why);
    }
    let file = at.file.display();
    let line = || {
        let line = entry.line.map(|line| line.to_string());
        line.ok_or("is not found again in the text of the file")
    };
    let command = || {
        let command = entry.command.as_deref().and_then(at.shown);
        command.ok_or("is not shown, so nobody can say which it is")
    };
    let words = at.words();
    Ok(match &entry.place {
        Place::Plugin(plugin) => format!(
            "set {plugin} to false under enabledPlugins at line {} of {file}",
            line()?
        ),
        Place::Kept => format!(
            "run hive setup claude --undo{words}, take out statusLine of {file}, whose command is then `{}`, and run hive setup claude{words}",
            command()?
        ),
        Place::Hook(point) => format!(
            "take out of hooks.{point} of {file} the entry at line {}, whose command is `{}`",
            line()?,
            command()?
        ),
        Place::Line | Place::Member(_) => {
            // Hive's own line stands in the settings of a profile and nowhere else.
            let then = if matches!(at.whose, Whose::Profile(_)) {
                format!(", and run hive setup claude{words}")
            } else {
                String::new()
            };
            format!(
                "take out statusLine at line {} of {file}, whose command is `{}`{then}",
                line()?,
                command()?
            )
        }
    })
}

impl Said<'_> {
    /// The words that name the profile of the file to `hive setup claude`: none where the command
    /// takes it by itself.
    fn words(&self) -> String {
        match self.whose {
            Whose::Profile(profile)
                if !usual(self.given.machine).is_some_and(|usual| is_the(&usual, profile)) =>
            {
                named(profile)
            }
            Whose::Profile(_) | Whose::Project | Whose::Managed => String::new(),
        }
    }
}
