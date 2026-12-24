//! Windows: a scheduled task of the user, started at the user's logon, which needs no elevation.
//!
//! The task is registered from its XML ([`task_xml`]) with `schtasks.exe /Create /XML <file> /TN
//! <name> /F`, and removed with `/Delete /TN <name> /F`. The XML names:
//!
//! - a logon trigger of the user alone (`<LogonTrigger><UserId>`), which a user may make without
//!   elevation, where a trigger of any user needs it;
//! - the principal: the user, `InteractiveToken`, `LeastPrivilege`, whoever registers it: a task
//!   that its user may change and that ran elevated would be a way to more rights;
//! - who may change it: the user, SYSTEM and the administrators, and nobody else
//!   ([`descriptor`]). Without that, a task that an elevated process registers, as one of a
//!   session of OpenSSH of an administrator is, may be changed and removed by an elevated process
//!   alone, and the terminal of the same user on the desktop is refused;
//! - the user, in both places, by the SID of the token of this process
//!   ([`crate::daemon::home::user_sid`]), and by no name: the variables that name a user are what
//!   the program above set, and a session of OpenSSH has the workgroup in `USERDOMAIN`, which is
//!   the domain of no account, so the Task Scheduler refused the task;
//! - the settings: `DisallowStartIfOnBatteries` and `StopIfGoingOnBatteries` false,
//!   `ExecutionTimeLimit` `PT0S` (none), `MultipleInstancesPolicy` `IgnoreNew`, `Hidden`, and
//!   `Priority` 5, that of a program that the user starts, where the default of a task, 7, is below
//!   it. It asks for no `RestartOnFailure`: on the runners of the merge queue that setting started
//!   no program again, whether it was killed or ended with a code;
//! - the action: the program by its full path with `daemon --again`, and the home where it is
//!   not the default one (`--home`), through the arguments of `hive` alone, so no shell runs.
//!
//! The daemon of a task shows no window. The manifest of the program (`build.rs`) asks Windows for
//! no console where the program is started without one, so the Task Scheduler gives its process none,
//! and that process waits for no terminal to open. A Windows before Windows 11 24H2 and Windows Server
//! 2025 does not know that policy and gives it a console, which `--again` lets go of as its first act
//! (`FreeConsole`), so there a window may show for an instant at logon. The process of the task is the
//! starter (`again.rs`): it starts the daemon with no console, at the logon and again after each
//! failure, and ends once the daemon ended with 0.
//!
//! The Task Scheduler gives a task no variables of its own, so the action names a home that is not
//! the default one with the flag `--home` of `hive daemon`, quoted as a program of Windows reads
//! its command line.
//!
//! A task is read through the interface of the Task Scheduler (`windows/scheduler.rs`): its XML, and
//! who may change it. It is found and removed by its own name and read for its program alone, so an
//! entry that an older Hive wrote, which names the user as `DOMAIN\name`, is found, removed and
//! written anew as any other.
//!
//! An install reads the task that stands before it writes one ([`standing`]). A task that is as it
//! would be written, with the rights that hold for it on this machine, is left as it is. What counts
//! of its principal and its settings is listed by name ([`COUNTS`]), `Volatile` and
//! `DisallowStartOnRemoteAppSession` among them; any other setting is no difference. The task of an
//! older Hive runs the daemon itself (`daemon --detached`), which nothing starts again after a
//! failure: it starts the daemon at logon as it should, and is written anew. Any other task
//! is removed first and then written anew, since a task that is written over another keeps the
//! rights of that one, though its XML gives back the new descriptor (measured on Windows 11). Where
//! the new one is not made, the one before is put back. Where the Task Scheduler refuses the
//! removal, as it does for a task that an elevated process of an older Hive registered, a task that
//! starts this daemon as it should is kept with a warning, and one that does not is the error
//! [`super::Locked`]. Both name the command that takes the task away.
//!
//! All users of a machine share the folder of the tasks. A task that runs as another user, or that
//! this user may not read, is no entry of this one: it is neither changed nor removed, also by a
//! process that may. So the task of the default home is named by the path of the home, as every
//! other. An older Hive named it [`super::NAME`], for each user alike. Such a task that is this
//! user's and starts this home ([`older`]) is read as the entry where no other stands. An install
//! takes it away once the new one is registered, and an uninstall takes both.

use std::collections::BTreeSet;
use std::path::Path;

use super::Entry;

#[cfg(windows)]
mod scheduler;

/// What stands under the name of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Found {
    /// No task.
    No,
    /// A task that this user may not read, so one of another user: a user may read the task that
    /// runs as that user, whoever registered it.
    Closed,
    /// A task.
    Task(Task),
}

/// A task as the Task Scheduler gives it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Task {
    /// Its XML.
    pub xml: String,
    /// Who may read, change and remove it, as it holds on this machine, in the words of Windows for
    /// a security descriptor, where they read.
    pub rights: Option<String>,
}

/// The user of a task.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct User {
    /// The SID, such as `S-1-5-21-...`.
    pub sid: String,
    /// The name, as `DOMAIN\name`, where Windows knows it: the Task Scheduler gives the user of a
    /// trigger by it, whatever was written.
    pub name: Option<String>,
    /// The rights that Hive gives the task of the user ([`descriptor`]), as Windows writes them.
    pub rights: String,
}

/// The XML of the task of an entry, for the user `user`: the text of the user's SID, such as
/// `S-1-5-21-...`.
pub fn task_xml(entry: &Entry, user: &str) -> String {
    let user = escaped(user);
    let name = escaped(&entry.name_by_path());
    let program = escaped(&entry.program.to_string_lossy());
    let home = escaped(&entry.home.to_string_lossy());
    let arguments = escaped(&arguments(entry));
    let descriptor = descriptor(&user);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts the Hive daemon of the home {home} at the logon of its user.</Description>
    <URI>\{name}</URI>
    <SecurityDescriptor>{descriptor}</SecurityDescriptor>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>{arguments}</Arguments>
      <WorkingDirectory>{home}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Who may read, change and remove the task of the user `user`, a SID, in the words of Windows for a
/// security descriptor: SYSTEM, the administrators and the user, each in full, and nobody by the
/// folder of the task (`P`). The Task Scheduler adds that the user may read it, and gives the text
/// back as it was written. It names no owner, which a user without elevation may not set.
fn descriptor(user: &str) -> String {
    const SYSTEM: &str = "S-1-5-18";
    const ADMINISTRATORS: &str = "S-1-5-32-544";
    format!("D:P(A;;FA;;;{SYSTEM})(A;;FA;;;{ADMINISTRATORS})(A;;FA;;;{user})")
}

/// The arguments of the program of the task: `daemon --again`, and `--home` with the home where it is
/// not the default one.
fn arguments(entry: &Entry) -> String {
    arguments_with("--again", entry)
}

/// The arguments that an older Hive gave the program of the task, which is then the daemon itself.
fn older_arguments(entry: &Entry) -> String {
    arguments_with("--detached", entry)
}

/// The arguments of a task whose program is `hive daemon <flag>`.
fn arguments_with(flag: &str, entry: &Entry) -> String {
    let mut arguments = format!("daemon {flag}");
    if !entry.default_home {
        arguments.push_str(" --home ");
        arguments.push_str(&argument(&entry.home.to_string_lossy()));
    }
    arguments
}

/// One argument as a program of Windows reads it back from its command line: as it is where it
/// holds no space, tab or quote, and else in quotes, with each quote and the backslashes before a
/// quote escaped.
pub(crate) fn argument(text: &str) -> String {
    if !text.is_empty() && !text.contains([' ', '\t', '"']) {
        return text.to_owned();
    }
    let mut quoted = String::from("\"");
    let mut slashes = 0;
    for character in text.chars() {
        if character == '\\' {
            slashes += 1;
            continue;
        }
        if character == '"' {
            quoted.push_str(&"\\".repeat(slashes * 2 + 1));
        } else {
            quoted.push_str(&"\\".repeat(slashes));
        }
        quoted.push(character);
        slashes = 0;
    }
    quoted.push_str(&"\\".repeat(slashes * 2));
    quoted.push('"');
    quoted
}

/// A text as XML holds it.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The program that the XML of a task that the Task Scheduler gives back runs, unescaped.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are read on Windows alone, and by the tests everywhere"
    )
)]
fn program_of(xml: &str) -> Option<String> {
    element(xml, "Command").map(unescaped)
}

/// What the first element `name` of `xml` holds, as it is written there.
fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}");
    let mut rest = xml;
    loop {
        rest = &rest[rest.find(&open)? + open.len()..];
        // The name of another element may begin with this one.
        if rest.starts_with(|next: char| next == '>' || next == '/' || next.is_whitespace()) {
            break;
        }
    }
    let (tag, held) = rest.split_once('>')?;
    if tag.ends_with('/') {
        return Some("");
    }
    held.split_once(&format!("</{name}>")).map(|(held, _)| held)
}

/// The names of the elements in `xml`, sorted, but for `Enabled`, which the Task Scheduler leaves out
/// where it is `true` and which is held by its value ([`COUNTS`]).
fn elements(xml: &str) -> Vec<&str> {
    let mut names: Vec<&str> = xml
        .split('<')
        .skip(1)
        .filter_map(|tag| {
            tag.split(|next: char| next == '>' || next == '/' || next.is_whitespace())
                .next()
        })
        .filter(|name| !name.is_empty() && *name != "Enabled")
        .collect();
    names.sort_unstable();
    names
}

/// A text that XML holds, as it was before [`escaped`].
fn unescaped(text: &str) -> String {
    text.trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// A task that stands under the name of an entry, held against the one that an install would write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// It is as it would be written: an install leaves it as it is.
    Right,
    /// It starts this daemon at the logon of this user, with the least rights, and differs in what
    /// is around that: who may change it, or a setting that lets it start all the same.
    Serves,
    /// It does not start this daemon as it should.
    Other,
}

/// What of a task counts, by the element that holds it: the path of the element, what the Task
/// Scheduler takes where the element is missing, as it leaves out what is the default, and whether
/// the task starts the daemon as it should only where this is right.
const COUNTS: [(&[&str], &str, bool); 19] = [
    (&["Actions", "Exec", "Command"], "", true),
    (&["Actions", "Exec", "Arguments"], "", true),
    (&["Principals", "Principal", "LogonType"], "", true),
    (
        &["Principals", "Principal", "RunLevel"],
        "LeastPrivilege",
        true,
    ),
    (
        &["Principals", "Principal", "ProcessTokenSidType"],
        "default",
        true,
    ),
    (&["Triggers", "LogonTrigger", "Enabled"], "true", true),
    (&["Settings", "Enabled"], "true", true),
    // A task that is volatile is gone at the next start of Windows.
    (&["Settings", "Volatile"], "false", true),
    (
        &["Settings", "DisallowStartOnRemoteAppSession"],
        "false",
        true,
    ),
    (&["Actions", "Exec", "WorkingDirectory"], "", false),
    (&["Settings", "MultipleInstancesPolicy"], "IgnoreNew", false),
    (&["Settings", "DisallowStartIfOnBatteries"], "true", false),
    (&["Settings", "StopIfGoingOnBatteries"], "true", false),
    (&["Settings", "RunOnlyIfNetworkAvailable"], "false", true),
    (&["Settings", "RunOnlyIfIdle"], "false", true),
    (&["Settings", "AllowStartOnDemand"], "true", false),
    (&["Settings", "Hidden"], "false", false),
    (&["Settings", "ExecutionTimeLimit"], "PT72H", false),
    (&["Settings", "Priority"], "7", false),
];

impl User {
    /// Whether `held`, the user that a task names, is this one: by the SID, or by the name.
    fn is(&self, held: &str) -> bool {
        held == self.sid
            || self
                .name
                .as_ref()
                .is_some_and(|name| name.to_lowercase() == held.to_lowercase())
    }
}

/// What the element at `path` of `xml` holds, unescaped.
fn at(xml: &str, path: &[&str]) -> Option<String> {
    path.iter()
        .try_fold(xml, |held, name| element(held, name))
        .map(unescaped)
}

/// The user as whom the task `xml` runs, as the task names it: the Task Scheduler gives the SID,
/// whatever was written.
fn owner(xml: &str) -> Option<String> {
    at(xml, &["Principals", "Principal", "UserId"])
}

/// Whether the rights `given` are those that Hive gives, `wanted`: the same entries, whatever their
/// order. The Task Scheduler adds that the user may read the task, which the user may anyhow.
fn as_given(given: &str, wanted: &str) -> bool {
    let entries = |rights: &str| -> BTreeSet<String> {
        rights
            .split('(')
            .skip(1)
            .filter_map(|entry| entry.split(')').next())
            .map(str::to_owned)
            .collect()
    };
    let (given, wanted) = (entries(given), entries(wanted));
    given.is_superset(&wanted)
        && given
            .difference(&wanted)
            .all(|more| wanted.contains(&more.replace(";FR;", ";FA;")))
}

/// How the task that the Task Scheduler gave stands to the entry for `user`.
///
/// The user, as whom it runs and at whose logon it starts, is named by the SID or by the name. A
/// task whose triggers or actions hold anything that an install does not write, as a second one, a
/// delay or an end, is another, and so is one that differs in what starts it, by the list [`COUNTS`],
/// but for the arguments of an older Hive, by which it starts the daemon all the same. Its
/// rights are those that hold on this machine, and not those of its XML. Rights that did not read
/// are not right.
pub fn standing(task: &Task, entry: &Entry, user: &User) -> Standing {
    let xml = task.xml.as_str();
    let wanted = task_xml(entry, &user.sid);
    let read = |xml: &str, path: &[&str], missing: &str| {
        at(xml, path).unwrap_or_else(|| missing.to_owned())
    };
    let logon = at(xml, &["Triggers", "LogonTrigger", "UserId"]);
    if [owner(xml), logon]
        .iter()
        .any(|held| !held.as_ref().is_some_and(|held| user.is(held)))
    {
        return Standing::Other;
    }
    for part in ["Triggers", "Actions"] {
        let holds = |xml| element(xml, part).map(elements);
        if holds(xml) != holds(&wanted) {
            return Standing::Other;
        }
    }
    let mut stands = match &task.rights {
        Some(rights) if as_given(rights, &user.rights) => Standing::Right,
        _ => Standing::Serves,
    };
    for (path, missing, needed) in COUNTS {
        let given = read(xml, path, missing);
        if given != read(&wanted, path, missing) {
            let older = path.ends_with(&["Arguments"]) && given == older_arguments(entry);
            if needed && !older {
                return Standing::Other;
            }
            stands = Standing::Serves;
        }
    }
    stands
}

/// A file of an XML that `schtasks.exe` reads, beside the files of the home: written in UTF-16 with
/// its mark, as the XML says. Its drop removes it.
#[cfg(windows)]
struct TaskFile(std::path::PathBuf);

#[cfg(windows)]
impl TaskFile {
    /// The file of `xml` for the task `name` of the entry, one of its own for each `part` of an
    /// install.
    fn write(entry: &Entry, name: &str, part: &str, xml: &str) -> std::io::Result<Self> {
        let file = Self(entry.home.join(format!("{name}.{part}.xml")));
        let mut bytes = vec![0xff, 0xfe];
        for unit in xml.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(&file.0, bytes)?;
        Ok(file)
    }
}

#[cfg(windows)]
impl Drop for TaskFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The user that a task of this process names: the SID of its token, as Windows gives it
/// (the module doc).
#[cfg(windows)]
pub fn user() -> std::io::Result<User> {
    let sid = crate::daemon::home::user_sid().map_err(|error| {
        std::io::Error::new(
            error.kind(),
            format!("Windows does not say which user this process runs as: {error}"),
        )
    })?;
    Ok(User {
        name: scheduler::name_of(&sid),
        rights: scheduler::as_windows_writes(&descriptor(&sid))?,
        sid,
    })
}

#[cfg(windows)]
/// Registers the task of an entry, where it does not stand as it should, and starts it where no
/// daemon of the home runs.
pub fn register(entry: &Entry) -> std::io::Result<(super::Done, Vec<super::Warning>)> {
    let name = entry.name_by_path();
    let user = user()?;
    let (done, mut warnings) = registered(
        entry,
        &user,
        &task(&name)?,
        |part, xml| TaskFile::write(entry, &name, part, xml),
        || delete(&name),
        |file| create(&name, file),
    )?;
    if !crate::daemon::command::answers(&entry.home) {
        let broke_away = started(
            &warnings,
            || {
                if goes_on(entry) {
                    return Ok(());
                }
                ran(entry, &mut || run(entry)).map(drop)
            },
            || {
                crate::daemon::background::spawn_starter(&entry.program, &entry.home)
                    .map(|starter| starter.broke_away)
            },
            crate::daemon::command::refused_for(),
        )?;
        if !broke_away {
            warnings.push(super::Warning::InJob);
        }
    }
    warnings.extend(replaced(entry, &user, task, delete));
    Ok((done, warnings))
}

#[cfg(windows)]
/// Starts the daemon of the home so that it is started again after a failure, where the home has an
/// entry for the program of `entry` or a starter: `None` where it has neither, and where nothing starts.
pub fn start(entry: &Entry) -> Option<super::ByEntry> {
    let asked = entry.clone();
    let way = within(SCHEDULER_MOST, move || way(&asked, &user()?, task));
    // Of a Task Scheduler that says nothing, no entry is known.
    start_by(entry, way.unwrap_or(Way::Nothing), &mut || run(entry))
}

#[cfg(windows)]
/// Whether the home has a task of `entry`, by which the Task Scheduler starts its daemon. The error says
/// why it starts none by one that stands: that of an older Hive runs the program in another way, and
/// no task starts where the user has no session at the desktop.
pub fn starts_alone(entry: &Entry) -> std::io::Result<bool> {
    let asked = entry.clone();
    let way = within(SCHEDULER_MOST, move || way(&asked, &user()?, task))?;
    let why = match way {
        Way::Nothing => return Ok(false),
        Way::Starter => "it is one of an older Hive, which hive daemon install writes anew",
        Way::Task if !crate::setup::session::at_the_desktop() => {
            "the Task Scheduler starts it at the desktop alone, and the user has no session there"
        }
        Way::Task => return Ok(true),
    };
    Err(std::io::Error::other(why))
}

#[cfg(windows)]
/// Has the Task Scheduler start the daemon of the home by the task of `entry`, and starts nothing
/// itself where that brings none.
pub fn start_alone(entry: &Entry) -> std::io::Result<()> {
    if goes_on(entry) || ran(entry, &mut || run(entry))? {
        return Ok(());
    }
    Err(std::io::Error::other(
        "the Task Scheduler started no daemon by the task of the home, as where the user has no session at the desktop",
    ))
}

/// What the entry of a home is for a start of its daemon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The task runs the starter of this program in this home, as an install writes it.
    Task,
    /// The task runs this program in another way, as that of an older Hive, which runs the daemon
    /// itself: the starter is started beside it.
    Starter,
    /// There is none for this program.
    Nothing,
}

/// The way of a start by what `read` finds of the entry for `user`. A person who starts the daemon of
/// one program gets that one, so the task of another program is no way.
pub fn way(
    entry: &Entry,
    user: &User,
    read: impl Fn(&str) -> std::io::Result<Found>,
) -> std::io::Result<Way> {
    let found = read(&entry.name_by_path())?;
    let own = own(entry, user, &found).ok().flatten();
    let older = older(entry, user, &read);
    let same = |task: &Task| {
        program_of(&task.xml)
            .is_some_and(|program| program.eq_ignore_ascii_case(&entry.program.to_string_lossy()))
    };
    if older.as_ref().is_some_and(|task| !same(task)) {
        return Ok(Way::Nothing);
    }
    Ok(match own {
        Some(task) if !same(task) => Way::Nothing,
        Some(task)
            if at(&task.xml, &["Actions", "Exec", "Arguments"]) == Some(arguments(entry)) =>
        {
            Way::Task
        }
        None if older.is_none() => Way::Nothing,
        _ => Way::Starter,
    })
}

#[cfg(windows)]
/// [`start`] by its `way`, where `run` runs the task. Where that starts nothing, the starter is started
/// here. So it is in a home whose starter waited between two tries, whatever its entry: that one ends,
/// and the daemon that this starts is started again after a failure as the one before.
pub fn start_by(
    entry: &Entry,
    way: Way,
    run: &mut dyn FnMut() -> std::io::Result<()>,
) -> Option<super::ByEntry> {
    let by_entry = |broke_away| super::ByEntry { broke_away };
    if way == Way::Nothing && !crate::daemon::again::stands(&entry.home) {
        return None;
    }
    if goes_on(entry) || way == Way::Task && ran(entry, run).unwrap_or(false) {
        return Some(by_entry(true));
    }
    crate::daemon::background::spawn_starter(&entry.program, &entry.home)
        .ok()
        .map(|starter| by_entry(starter.broke_away))
}

#[cfg(windows)]
/// The pause between two looks at what a start brings.
fn pauses() {
    crate::daemon::sources::pause(std::time::Duration::from_millis(100));
}

#[cfg(windows)]
/// Whether a starter of the home brings a daemon, so that the task is not run. One that waits to try
/// again ends, since the Task Scheduler starts no second instance of its task.
fn goes_on(entry: &Entry) -> bool {
    use crate::daemon::lock::HomeLock;

    let held = || HomeLock::probe(&entry.home).unwrap_or(false);
    // The daemon that holds the home already may be in its stop, and then its starter ends too.
    let before = held();
    let mut comes = || crate::daemon::starting::word(&entry.home).is_some() || !before && held();
    crate::daemon::again::brings(&entry.home, &mut comes, &mut pauses)
}

#[cfg(windows)]
/// Runs the task of the entry with `run`, and says whether a starter or a daemon of the home came.
fn ran(entry: &Entry, run: &mut dyn FnMut() -> std::io::Result<()>) -> std::io::Result<bool> {
    use crate::daemon::starting::word;

    came(
        run,
        &mut || crate::daemon::again::stands(&entry.home) || word(&entry.home).is_some(),
        &mut || crate::daemon::command::answers(&entry.home),
        &mut pauses,
    )
}

#[cfg(windows)]
/// Asks the Task Scheduler to run the task of the entry now.
fn run(entry: &Entry) -> std::io::Result<()> {
    let name = entry.name_by_path();
    within(SCHEDULER_MOST, move || {
        super::system("schtasks", ["/Run", "/TN", &name]).map(drop)
    })
}

/// How long a start waits for each answer of the Task Scheduler.
#[cfg(windows)]
const SCHEDULER_MOST: std::time::Duration = std::time::Duration::from_secs(10);

/// What `asks` gives within `most`. It runs on a thread of its own, which a system that does not answer
/// keeps until the command ends.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the Task Scheduler is asked on Windows alone, and by the tests everywhere"
    )
)]
fn within<T: Send + 'static>(
    most: std::time::Duration,
    asks: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    let (says, answer) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("scheduler".to_owned())
        .spawn(move || says.send(asks()))?;
    answer.recv_timeout(most).unwrap_or_else(|_| {
        Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!(
                "the Task Scheduler did not answer within {} s",
                most.as_secs()
            ),
        ))
    })
}

/// How often a task is run until something of it is seen, and how many looks each run has: three
/// seconds.
const RUNS: u32 = 2;

/// The looks of one run ([`RUNS`]).
const RUN_LOOKS: u32 = 30;

/// Runs a task with `run` until `seen` finds what it starts, and says whether it did. A run that ends
/// well may start nothing: the task starts in a session at the desktop alone, and has no second
/// instance beside one that runs, for which the Task Scheduler may still take one that has only just
/// ended. `answers` asks the daemon of the home, which may take seconds beside one that is silent, so
/// it is asked once for each run, after its looks. A first run that fails is an error. A second one that
/// fails is none: the first was taken, and what it starts may still come.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are run on Windows alone, and by the tests everywhere"
    )
)]
fn came(
    run: &mut dyn FnMut() -> std::io::Result<()>,
    seen: &mut dyn FnMut() -> bool,
    answers: &mut dyn FnMut() -> bool,
    pauses: &mut dyn FnMut(),
) -> std::io::Result<bool> {
    for before in 0..RUNS {
        match run() {
            Err(error) if before == 0 => return Err(error),
            Err(_) => return Ok(false),
            Ok(()) => {}
        }
        for _ in 0..RUN_LOOKS {
            if seen() {
                return Ok(true);
            }
            pauses();
        }
        if seen() || answers() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes away with `delete` the task that an older Hive registered for the entry, once the one of
/// the entry stands: the warning where the Task Scheduler does not let it go. A daemon that finds its
/// home served ends, so the two together do no harm where they run one program, and where they do
/// not, either program may serve the home after a logon.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn replaced(
    entry: &Entry,
    user: &User,
    read: impl Fn(&str) -> std::io::Result<Found>,
    mut delete: impl FnMut(&str) -> std::io::Result<()>,
) -> Option<super::Warning> {
    let task = older(entry, user, read)?;
    let refused = delete(super::NAME).err()?;
    Some(super::Warning::Older {
        locked: locked(super::NAME, &refused),
        other: other(&task, entry),
    })
}

/// The task that an older Hive registered for the default home, under the name that it gave the task
/// of every user: only where the entry is the one of the default home, and `read` finds a task of
/// `user` that starts the program or the home of the entry.
fn older(
    entry: &Entry,
    user: &User,
    read: impl Fn(&str) -> std::io::Result<Found>,
) -> Option<Task> {
    if !entry.default_home {
        return None;
    }
    let Ok(Found::Task(task)) = read(super::NAME) else {
        return None;
    };
    let same = |name: &str, path: &Path| {
        at(&task.xml, &["Actions", "Exec", name])
            .is_some_and(|held| held.eq_ignore_ascii_case(&path.to_string_lossy()))
    };
    let ours = owner(&task.xml).is_some_and(|owner| user.is(&owner))
        && (same("WorkingDirectory", &entry.home) || same("Command", &entry.program));
    ours.then_some(task)
}

/// Starts the daemon by its task with `run`. A task that this user may not change may be one that
/// this user may not start either: where `warnings` say so and the Task Scheduler refuses, the
/// starter is started with `spawn`, and the daemon runs now all the same. A run that the Task Scheduler
/// did not answer in time ([`within`]) counts as one that was taken: the task is registered, the run may
/// still come, and the wait for the daemon says whether it did. It says whether what it started lives
/// outside the job of this command.
///
/// In the shell of a session, whose harness is the process `harness`, nothing is started with `spawn`:
/// that would end with the session.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn started(
    warnings: &[super::Warning],
    run: impl FnOnce() -> std::io::Result<()>,
    spawn: impl FnOnce() -> std::io::Result<bool>,
    harness: Option<u32>,
) -> std::io::Result<bool> {
    match run() {
        Err(error) if !warnings.is_empty() => match harness {
            Some(harness) => {
                let said = crate::daemon::command::refusal("install", harness, Some(&error));
                Err(std::io::Error::new(error.kind(), said))
            }
            None => spawn(),
        },
        Err(error) if error.kind() == std::io::ErrorKind::TimedOut => Ok(true),
        ran => ran.map(|()| true),
    }
}

/// Registers the task of the entry for `user` with `create`, where what stands under its name,
/// `found`, is not that already (the module doc). One that stands goes first, with `delete`, so that
/// its rights go with it, and is put back from its XML where the new one is not made. What `create`
/// takes is written with `write`, by its part in the install and its XML, before anything is
/// removed: a home that takes no file keeps the task that stands.
///
/// Where the Task Scheduler refuses the task with its descriptor, it is asked for the task without
/// one, which it gives rights by who registers it.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn registered<F>(
    entry: &Entry,
    user: &User,
    found: &Found,
    write: impl Fn(&str, &str) -> std::io::Result<F>,
    delete: impl FnOnce() -> std::io::Result<()>,
    mut create: impl FnMut(&F) -> std::io::Result<()>,
) -> std::io::Result<(super::Done, Vec<super::Warning>)> {
    let task = own(entry, user, found)?;
    let stands = task.map(|task| standing(task, entry, user));
    if stands == Some(Standing::Right) {
        return Ok((super::Done::AlreadyInstalled, Vec::new()));
    }
    let xml = task_xml(entry, &user.sid);
    let plain = xml.replace(
        &format!(
            "    <SecurityDescriptor>{}</SecurityDescriptor>\n",
            descriptor(&user.sid)
        ),
        "",
    );
    let (new, plain) = (write("task", &xml)?, write("plain", &plain)?);
    let before = task.map(|task| write("before", &task.xml)).transpose()?;
    if task.is_some()
        && let Err(refused) = delete()
    {
        let locked = locked(&entry.name_by_path(), &refused);
        return if stands == Some(Standing::Serves) {
            Ok((
                super::Done::AlreadyInstalled,
                vec![super::Warning::Locked(locked)],
            ))
        } else {
            Err(std::io::Error::other(locked))
        };
    }
    if let Err(refused) = create(&new).or_else(|refused| create(&plain).map_err(|_| refused)) {
        let Some(before) = before else {
            return Err(refused);
        };
        let before = match create(&before) {
            Ok(()) => "is put back".to_owned(),
            Err(why) => format!("is removed, and was not put back: {why}"),
        };
        return Err(std::io::Error::other(format!(
            "{refused}; the one that stood before {before}"
        )));
    }
    let was = task.map_or(super::Installed::No, |task| installed_by(&task.xml));
    Ok((done_of(&was, &entry.program), Vec::new()))
}

/// The task of `user` in `found`, or none where nothing stands. One of another user is the error
/// [`super::Locked::Another`].
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn own<'a>(entry: &Entry, user: &User, found: &'a Found) -> std::io::Result<Option<&'a Task>> {
    let another = match found {
        Found::No => return Ok(None),
        Found::Closed => None,
        Found::Task(task) => match owner(&task.xml) {
            Some(owner) if user.is(&owner) => return Ok(Some(task)),
            another => another,
        },
    };
    Err(std::io::Error::other(super::Locked::Another {
        name: entry.name_by_path(),
        user: another,
    }))
}

/// The task `name` of the entry, which stands and which the Task Scheduler did not let this process
/// change, for the reason `refused`.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn locked(name: &str, refused: &std::io::Error) -> super::Locked {
    super::Locked::Own {
        name: name.to_owned(),
        why: refused.to_string(),
        remove: format!("schtasks /Delete /TN {name} /F"),
    }
}

#[cfg(windows)]
/// Asks the Task Scheduler to make the task `name` from the XML in `file`.
fn create(name: &str, file: &TaskFile) -> std::io::Result<()> {
    super::system(
        "schtasks",
        [
            "/Create".as_ref(),
            "/XML".as_ref(),
            file.0.as_os_str(),
            "/TN".as_ref(),
            name.as_ref(),
            "/F".as_ref(),
        ],
    )
    .map(drop)
}

#[cfg(windows)]
/// Unregisters the task of an entry, and the one that an older Hive registered for it.
pub fn unregister(entry: &Entry) -> std::io::Result<super::Done> {
    unregistered(entry, &user()?, task, delete)
}

/// Removes with `delete` each task of the entry for `user` that `read` finds by its name. One that
/// the Task Scheduler does not let go is the error [`super::Locked`], and keeps no other.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn unregistered(
    entry: &Entry,
    user: &User,
    read: impl Fn(&str) -> std::io::Result<Found>,
    mut delete: impl FnMut(&str) -> std::io::Result<()>,
) -> std::io::Result<super::Done> {
    let mut names = Vec::new();
    let name = entry.name_by_path();
    if matches!(own(entry, user, &read(&name)?), Ok(Some(_))) {
        names.push(name);
    }
    if older(entry, user, &read).is_some() {
        names.push(super::NAME.to_owned());
    }
    if names.is_empty() {
        return Ok(super::Done::NothingInstalled);
    }
    let mut left = None;
    for name in names {
        if let Err(refused) = delete(&name) {
            left.get_or_insert(locked(&name, &refused));
        }
    }
    left.map_or(Ok(super::Done::Uninstalled), |left| {
        Err(std::io::Error::other(left))
    })
}

#[cfg(windows)]
/// Asks the Task Scheduler to remove the task `name`.
fn delete(name: &str) -> std::io::Result<()> {
    super::system("schtasks", ["/Delete", "/TN", name, "/F"]).map(drop)
}

#[cfg(windows)]
/// The task of an entry, as the Task Scheduler has it, or the one that an older Hive registered for
/// it: none where it has no such task, or one of another user, and an error where the Task Scheduler
/// did not answer.
pub fn installed(entry: &Entry) -> std::io::Result<super::Installed> {
    entered(entry, &user()?, task)
}

/// The program that `task` runs, where it is not the one of the entry.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn other(task: &Task, entry: &Entry) -> Option<std::path::PathBuf> {
    program_of(&task.xml)
        .filter(|program| !program.eq_ignore_ascii_case(&entry.program.to_string_lossy()))
        .map(Into::into)
}

/// What `read` finds of the entry for `user`. Where one of an older Hive stands beside it and runs
/// another program, that is the program given, since it may be the one that serves the home.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone, and by the tests everywhere"
    )
)]
fn entered(
    entry: &Entry,
    user: &User,
    read: impl Fn(&str) -> std::io::Result<Found>,
) -> std::io::Result<super::Installed> {
    let found = read(&entry.name_by_path())?;
    let own = own(entry, user, &found).ok().flatten().cloned();
    let older = older(entry, user, &read);
    if let Some(program) = older.as_ref().and_then(|task| other(task, entry)) {
        return Ok(super::Installed::Yes { program });
    }
    Ok(own
        .or(older)
        .map_or(super::Installed::No, |task| installed_by(&task.xml)))
}

#[cfg(windows)]
/// What stands under the name `name` in the root folder of the Task Scheduler.
pub fn task(name: &str) -> std::io::Result<Found> {
    scheduler::read(name)
}

/// What a task whose XML is `task` says of the entry: the program that it runs.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the tasks of Windows are read on Windows alone, and by the tests everywhere"
    )
)]
fn installed_by(task: &str) -> super::Installed {
    program_of(task).map_or(super::Installed::No, |program| super::Installed::Yes {
        program: program.into(),
    })
}

/// What an install did, by what was installed before it.
#[cfg_attr(
    not(windows),
    allow(
        dead_code,
        reason = "the entries of Windows are registered on Windows alone"
    )
)]
fn done_of(was: &super::Installed, program: &Path) -> super::Done {
    match was {
        super::Installed::Yes { program: before } if before == program => {
            super::Done::AlreadyInstalled
        }
        _ => super::Done::Installed,
    }
}

#[cfg(test)]
mod tests {
    use hive_testkit::golden::hold;

    use super::*;
    use crate::daemon::install::testing::{entry, snapshots};

    /// The SID of an invented user.
    const USER: &str = "S-1-5-21-1000000001-1000000002-1000000003-1001";

    /// The namespace of a task of the Task Scheduler.
    const NAMESPACE: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";

    #[test]
    fn the_task_starts_on_battery_has_no_limit_of_time_and_needs_no_elevation() {
        let entry = entry(
            r"C:\Program Files\Hive\hive.exe",
            r"C:\Users\dev\Work & Play\hive home",
        );
        let xml = task_xml(&entry, USER);
        // The check of fixtures holds a snapshot to no address of the web, so the snapshot names
        // the namespace of a task by a word, and the test holds the address here.
        assert!(xml.contains(NAMESPACE), "the task names its namespace");
        let held = xml.replace(NAMESPACE, "<the namespace of a task>");
        hold::snapshot(&snapshots().join("task.xml"), &held).unwrap_or_else(|why| panic!("{why}"));
        for line in [
            "<LogonTrigger>",
            "<LogonType>InteractiveToken</LogonType>",
            "<RunLevel>LeastPrivilege</RunLevel>",
            "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
            "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
            "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>",
            "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>",
            "<Hidden>true</Hidden>",
            "<Priority>5</Priority>",
            "<SecurityDescriptor>D:P(A;;FA;;;S-1-5-18)(A;;FA;;;S-1-5-32-544)(A;;FA;;;S-1-5-21-1000000001-1000000002-1000000003-1001)</SecurityDescriptor>",
            r"<Command>C:\Program Files\Hive\hive.exe</Command>",
            r#"<Arguments>daemon --again --home &quot;C:\Users\dev\Work &amp; Play\hive home&quot;</Arguments>"#,
        ] {
            assert!(xml.contains(line), "the task holds {line}:\n{xml}");
        }
        assert_eq!(
            xml.matches(&format!("<UserId>{USER}</UserId>")).count(),
            2,
            "the trigger and the principal name the user by the SID:\n{xml}"
        );
        assert_eq!(
            program_of(&xml).as_deref(),
            Some(r"C:\Program Files\Hive\hive.exe"),
            "the program reads back from the XML"
        );
        let default = Entry {
            default_home: true,
            ..entry
        };
        assert!(
            task_xml(&default, USER).contains("<Arguments>daemon --again</Arguments>"),
            "the task of the default home names no home"
        );
    }

    /// The user of a task is the SID that the system's own `whoami` prints for this process, and no
    /// name that a variable holds: a session of OpenSSH has the workgroup in `USERDOMAIN`, which is
    /// the domain of no account.
    #[cfg(windows)]
    #[test]
    fn the_user_of_a_task_is_the_sid_of_the_process_and_no_name_of_a_variable() {
        let user = user()
            .unwrap_or_else(|why| panic!("Windows names the user: {why}"))
            .sid;
        let whoami = Path::new(&std::env::var_os("SystemRoot").expect("the folder of Windows"))
            .join("System32")
            .join("whoami.exe");
        let said = std::process::Command::new(whoami)
            .args(["/user", "/FO", "CSV", "/NH"])
            .output()
            .expect("whoami runs");
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        let sid = said.trim().rsplit(',').next().unwrap_or_default();
        assert!(sid.starts_with("\"S-1-"), "whoami prints a SID last");
        assert!(
            sid.trim_matches('"') == user,
            "the task names the user by the SID of the process, as whoami prints it"
        );
    }

    /// An entry that an older Hive wrote names the user as `DOMAIN\name`. It is read as any other,
    /// so `uninstall` finds it, and an install of the same program finds it there and writes it anew.
    #[test]
    fn an_entry_that_names_its_user_as_an_older_hive_did_is_found() {
        use super::super::{Done, Installed};

        let entry = entry(r"C:\Hive\hive.exe", r"C:\hive home");
        let older = task_xml(&entry, r"EXAMPLE\dev");
        assert!(older.contains(r"<UserId>EXAMPLE\dev</UserId>"));
        let was = installed_by(&older);
        assert_eq!(
            was,
            Installed::Yes {
                program: entry.program.clone()
            }
        );
        assert_eq!(done_of(&was, &entry.program), Done::AlreadyInstalled);
    }

    /// The invented user of the tests, with a name that is not ASCII.
    fn dev() -> User {
        User {
            sid: USER.to_owned(),
            name: Some("EXAMPLE\\d\u{e9}v".to_owned()),
            rights: descriptor(USER),
        }
    }

    /// The task of `xml` with the rights that the Task Scheduler gives one that Hive wrote anew: those
    /// of the descriptor, in another order, and that the user may read it.
    fn right_task(xml: &str) -> Task {
        Task {
            xml: xml.to_owned(),
            rights: Some(format!(
                "D:(A;;FA;;;S-1-5-18)(A;;FA;;;{USER})(A;;FA;;;S-1-5-32-544)(A;;FR;;;{USER})"
            )),
        }
    }

    /// The rights of a task that an elevated process registered with no descriptor, or wrote over one
    /// that it had registered so, as measured on Windows 11: its user may read it, and no more.
    fn locked_rights() -> Option<String> {
        Some(format!(
            "D:(A;ID;0x1f019f;;;S-1-5-32-544)(A;ID;0x1f019f;;;S-1-5-18)(A;ID;FA;;;S-1-5-32-544)(A;;FR;;;{USER})"
        ))
    }

    /// The file of a task in a test: its XML itself.
    #[expect(clippy::unnecessary_wraps, reason = "a write of a file may fail")]
    fn as_text(_: &str, xml: &str) -> std::io::Result<String> {
        Ok(xml.to_owned())
    }

    /// How a task of `xml` with the right rights stands.
    fn stands(xml: &str, entry: &Entry) -> Standing {
        standing(&right_task(xml), entry, &dev())
    }

    /// The entry of the tests of what stands, with its task as an install writes it.
    fn written() -> (Entry, String) {
        let entry = entry(r"C:\Hive\hive.exe", r"C:\hive home");
        let task = task_xml(&entry, USER);
        (entry, task)
    }

    /// `task` with `to` in the place of `from`, which it holds.
    fn with(task: &str, from: &str, to: &str) -> String {
        assert!(task.contains(from), "the task holds {from}:\n{task}");
        task.replace(from, to)
    }

    /// The task never runs elevated, whoever registers it and whoever may change it: a task that
    /// its user may change and that ran with the highest rights would be a way to more rights. A
    /// task that does is none that an install leaves or keeps.
    #[test]
    fn a_task_that_its_user_may_change_runs_with_the_least_rights() {
        let (entry, task) = written();
        assert!(task.contains(&descriptor(USER)));
        assert_eq!(task.matches("<RunLevel>").count(), 1);
        assert!(task.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(!task.contains("HighestAvailable"));
        let elevated = with(&task, "LeastPrivilege", "HighestAvailable");
        assert_eq!(stands(&elevated, &entry), Standing::Other);
    }

    /// The rights that hold for a task are what counts, and not the descriptor of its XML, which the
    /// Task Scheduler gives back though the task kept the rights of the one that it was written over.
    /// Such a task locks its user out on the desktop, and was right by its text.
    #[test]
    fn the_rights_that_hold_for_a_task_are_what_counts() {
        let (entry, xml) = written();
        assert!(xml.contains(&descriptor(USER)));
        let with_rights = |rights: Option<String>| {
            let xml = xml.clone();
            standing(&Task { xml, rights }, &entry, &dev())
        };
        let given = right_task(&xml).rights.expect("rights");
        assert_eq!(with_rights(Some(given.clone())), Standing::Right);
        assert_eq!(with_rights(Some(descriptor(USER))), Standing::Right);
        for rights in [
            None,
            locked_rights(),
            Some("D:".to_owned()),
            Some("D:NO_ACCESS_CONTROL".to_owned()),
            // Anyone else may change it, or the user may not.
            Some(format!("{given}(A;;FA;;;S-1-1-0)")),
            Some(format!("{given}(D;;FA;;;{USER})")),
            Some(with(&given, &format!("(A;;FA;;;{USER})"), "")),
        ] {
            assert_eq!(with_rights(rights.clone()), Standing::Serves, "{rights:?}");
        }
    }

    /// What stands is right as it was written, also where the Task Scheduler leaves out what is the
    /// default, and serves where only what is around the start of the daemon differs.
    #[test]
    fn a_task_is_held_by_what_counts() {
        const OTHER: &str = "S-1-5-21-1000000001-1000000002-1000000003-1002";
        let (entry, task) = written();
        assert_eq!(stands(&task, &entry), Standing::Right);
        let mut spare = with(&task, "      <RunLevel>LeastPrivilege</RunLevel>\n", "");
        spare = with(
            &spare,
            "    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n",
            "",
        );
        spare = with(&spare, "<Enabled>true</Enabled>", "");
        assert_eq!(
            stands(&spare, &entry),
            Standing::Right,
            "a default that is left out is no difference"
        );
        let trigger = format!("<Enabled>true</Enabled>\n      <UserId>{USER}</UserId>");
        for (from, to, wanted) in [
            ("<Priority>5</Priority>", "", Standing::Serves),
            ("PT0S", "PT72H", Standing::Serves),
            (
                trigger.as_str(),
                "<Enabled>true</Enabled><UserId>Example\\D\u{c9}V</UserId>",
                Standing::Right,
            ),
            (
                trigger.as_str(),
                r"<Enabled>true</Enabled><UserId>EXAMPLE\other</UserId>",
                Standing::Other,
            ),
            // A trigger of any user.
            (trigger.as_str(), "<Enabled>true</Enabled>", Standing::Other),
            (USER, OTHER, Standing::Other),
            ("hive.exe", "other.exe", Standing::Other),
            ("daemon --again", "daemon", Standing::Other),
            // The task of an older Hive: it starts the daemon, and nothing starts it again.
            ("daemon --again", "daemon --detached", Standing::Serves),
            (
                r"daemon --again --home &quot;C:\hive home",
                r"daemon --detached --home &quot;C:\elsewhere",
                Standing::Other,
            ),
            (
                "<Enabled>true</Enabled>",
                "<Enabled>false</Enabled>",
                Standing::Other,
            ),
            // The task itself is switched off, and its trigger is not.
            (
                "<Enabled>true</Enabled>\n    <Hidden>",
                "<Enabled>false</Enabled>\n    <Hidden>",
                Standing::Other,
            ),
            (
                r"<WorkingDirectory>C:\hive home",
                r"<WorkingDirectory>C:\elsewhere",
                Standing::Serves,
            ),
            // What an install does not write, and what keeps the task from starting the daemon: gone at
            // the next start of Windows, not in a session of remote programs, and a lesser token.
            (
                "<WakeToRun>",
                "<Volatile>true</Volatile><WakeToRun>",
                Standing::Other,
            ),
            (
                "<WakeToRun>",
                "<DisallowStartOnRemoteAppSession>true</DisallowStartOnRemoteAppSession><WakeToRun>",
                Standing::Other,
            ),
            (
                "<RunLevel>",
                "<ProcessTokenSidType>none</ProcessTokenSidType><RunLevel>",
                Standing::Other,
            ),
            // A setting that is not in the list.
            (
                "<WakeToRun>",
                "<UseUnifiedSchedulingEngine>true</UseUnifiedSchedulingEngine><WakeToRun>",
                Standing::Right,
            ),
            ("InteractiveToken", "Password", Standing::Other),
            ("LogonTrigger>", "BootTrigger>", Standing::Other),
            (
                "</Exec>",
                "</Exec><Exec><Command>other.exe</Command></Exec>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "</LogonTrigger><LogonTrigger><Enabled>true</Enabled></LogonTrigger>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "<Delay>PT10H</Delay></LogonTrigger>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "<EndBoundary>2026-01-01T00:00:00</EndBoundary></LogonTrigger>",
                Standing::Other,
            ),
            (
                "<RunOnlyIfIdle>false",
                "<RunOnlyIfIdle>true",
                Standing::Other,
            ),
            (
                "<RunOnlyIfNetworkAvailable>false",
                "<RunOnlyIfNetworkAvailable>true",
                Standing::Other,
            ),
            (
                "<Exec>",
                "<ComHandler><ClassId>{00000000-0000-0000-0000-000000000000}</ClassId></ComHandler><Exec>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "</LogonTrigger><TimeTrigger><StartBoundary>2026-01-01T00:00:00</StartBoundary></TimeTrigger>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "<StartBoundary>2036-01-01T00:00:00</StartBoundary></LogonTrigger>",
                Standing::Other,
            ),
            (
                "</LogonTrigger>",
                "<Repetition><Interval>PT1H</Interval></Repetition></LogonTrigger>",
                Standing::Other,
            ),
            (
                "<AllowStartOnDemand>true",
                "<AllowStartOnDemand>false",
                Standing::Serves,
            ),
        ] {
            assert_eq!(
                stands(&with(&task, from, to), &entry),
                wanted,
                "{from} as {to}"
            );
        }
        let trigger_of_another = with(
            &task,
            &trigger,
            &format!("<Enabled>true</Enabled><UserId>{OTHER}</UserId>"),
        );
        assert_eq!(stands(&trigger_of_another, &entry), Standing::Other);
        assert_eq!(stands("", &entry), Standing::Other);
    }

    /// A home and a program with letters outside ASCII are held as any other.
    #[test]
    fn a_task_of_a_path_outside_ascii_is_right_as_it_was_written() {
        let entry = entry(
            "C:\\M\u{fc}ller\\hive.exe",
            "C:\\M\u{fc}ller\\\u{416}\u{436} home",
        );
        let task = task_xml(&entry, USER);
        assert_eq!(stands(&task, &entry), Standing::Right);
        for (from, to) in [("ller\\hive.exe", "ler\\hive.exe"), ("\u{416}", "\u{417}")] {
            assert_ne!(stands(&with(&task, from, to), &entry), Standing::Right);
        }
    }

    /// An install asks for nothing where the task is right, and removes any other before it writes
    /// one, since a task written over another keeps its rights. Where the removal is refused, it
    /// keeps a task that starts the daemon and says how to take it away, and fails with that for any
    /// other.
    #[test]
    fn a_task_that_is_right_is_left_and_one_that_is_locked_names_the_way_out() {
        use std::cell::RefCell;
        use std::io;

        use super::super::{Done, Locked, Warning};

        let (entry, right) = written();
        let plain = with(
            &right,
            &format!(
                "    <SecurityDescriptor>{}</SecurityDescriptor>\n",
                descriptor(USER)
            ),
            "",
        );
        // As an elevated process of an older Hive registered it, and as one wrote over that.
        let older = Found::Task(Task {
            xml: plain.clone(),
            rights: locked_rights(),
        });
        let over = Found::Task(Task {
            xml: right.clone(),
            rights: locked_rights(),
        });
        let other = Found::Task(right_task(&with(&right, "hive.exe", "older.exe")));
        let error = || io::Error::other("schtasks ended with 1: ERROR: x");

        let left = registered(
            &entry,
            &dev(),
            &Found::Task(right_task(&right)),
            as_text,
            || panic!("nothing is removed"),
            |_| panic!("nothing is written"),
        );
        assert_eq!(left.expect("done"), (Done::AlreadyInstalled, Vec::new()));

        // What is asked, in order: a removal as "delete", and a task that is written by its XML. The
        // Task Scheduler of the test refuses a descriptor where `plain_alone` is set.
        for plain_alone in [false, true] {
            for (found, done) in [
                (&Found::No, Done::Installed),
                (&older, Done::AlreadyInstalled),
                (&over, Done::AlreadyInstalled),
                (&other, Done::Installed),
            ] {
                let asked = RefCell::new(Vec::new());
                let made = registered(
                    &entry,
                    &dev(),
                    found,
                    as_text,
                    || {
                        asked.borrow_mut().push("delete".to_owned());
                        Ok(())
                    },
                    |xml| {
                        asked.borrow_mut().push(xml.to_owned());
                        if plain_alone && xml.contains("SecurityDescriptor") {
                            return Err(error());
                        }
                        Ok(())
                    },
                );
                assert_eq!(made.expect("done"), (done, Vec::new()));
                let mut wanted = Vec::new();
                if *found != Found::No {
                    wanted.push("delete".to_owned());
                }
                wanted.push(right.clone());
                if plain_alone {
                    wanted.push(plain.clone());
                }
                assert_eq!(asked.into_inner(), wanted);
            }
        }

        let remove = format!("schtasks /Delete /TN {} /F", entry.name_by_path());
        let locked = Locked::Own {
            name: entry.name_by_path(),
            why: "schtasks ended with 1: ERROR: x".to_owned(),
            remove: remove.clone(),
        };
        let refused = |found: &Found| {
            registered(
                &entry,
                &dev(),
                found,
                as_text,
                || Err(error()),
                |_| panic!("nothing is written over a locked task"),
            )
        };
        for found in [&older, &over] {
            assert_eq!(
                refused(found).expect("the task is kept"),
                (
                    Done::AlreadyInstalled,
                    vec![Warning::Locked(locked.clone())]
                )
            );
        }
        let failed = refused(&other).expect_err("it is locked");
        assert_eq!(Locked::of(&failed), Some(&locked));
        assert!(
            failed.to_string().contains(&remove),
            "the error names the way out: {failed}"
        );
        let gone = unregistered(&entry, &dev(), |_| Ok(older.clone()), |_| Err(error()))
            .expect_err("it stays");
        assert_eq!(
            Locked::of(&gone),
            Some(&locked),
            "an uninstall names it too"
        );
        assert_eq!(
            unregistered(&entry, &dev(), |_| Ok(older.clone()), |_| Ok(())).ok(),
            Some(Done::Uninstalled)
        );
    }

    /// An install that removed the task that stood and cannot make the new one puts the one before
    /// back, and says so, or that it could not.
    #[test]
    fn a_task_that_is_not_made_anew_is_put_back() {
        use std::io;

        use super::super::Locked;

        let (entry, right) = written();
        let before = with(&right, "hive.exe", "older.exe");
        let found = Found::Task(right_task(&before));
        for (back, says) in [(true, "is put back"), (false, "was not put back: no room")] {
            let mut made = Vec::new();
            let failed = registered(
                &entry,
                &dev(),
                &found,
                as_text,
                || Ok(()),
                |xml| {
                    made.push(xml.to_owned());
                    if *xml != before {
                        return Err(io::Error::other("the new one is refused"));
                    }
                    if back {
                        Ok(())
                    } else {
                        Err(io::Error::other("no room"))
                    }
                },
            )
            .expect_err("it is refused");
            assert_eq!(made.last(), Some(&before));
            assert_eq!(Locked::of(&failed), None);
            let said = failed.to_string();
            assert!(
                said.starts_with("the new one is refused") && said.contains(says),
                "{said}"
            );
        }
        // A home that takes no file keeps the task that stands: every file is there first.
        for part in ["task", "plain", "before"] {
            let full = registered(
                &entry,
                &dev(),
                &found,
                |written, xml| {
                    if written == part {
                        return Err(io::Error::other("no room"));
                    }
                    as_text(written, xml)
                },
                || panic!("nothing is removed"),
                |_| panic!("nothing is made"),
            )
            .expect_err("the file does not write");
            assert_eq!(full.to_string(), "no room");
        }
        let alone = registered(
            &entry,
            &dev(),
            &Found::No,
            as_text,
            || panic!("none stands"),
            |_| Err(io::Error::other("it is refused")),
        )
        .expect_err("it is refused");
        assert_eq!(alone.to_string(), "it is refused", "none stood before");
        assert_eq!(Locked::of(&alone), None);
    }

    /// A task that is kept though this user may not change it may be one that this user may not
    /// start: the daemon is started without it then, and by the task alone in every other case.
    #[test]
    fn a_kept_task_that_does_not_start_the_daemon_is_no_failure() {
        use std::cell::Cell;
        use std::io;

        use super::super::{Locked, Warning};

        let locked = [Warning::Locked(Locked::Own {
            name: "hive-daemon".to_owned(),
            why: "x".to_owned(),
            remove: "y".to_owned(),
        })];
        let (refused, late) = (io::ErrorKind::Other, io::ErrorKind::TimedOut);
        for (warnings, fails, spawns, done) in [
            (&locked[..], Some(refused), true, true),
            (&locked[..], Some(late), true, true),
            (&locked[..], None, false, true),
            (&[], Some(refused), false, false),
            // The task is registered, and what was not answered may still start it.
            (&[], Some(late), false, true),
            (&[], None, false, true),
        ] {
            let in_a_session = started(
                warnings,
                || fails.map_or(Ok(()), |kind| Err(io::Error::from(kind))),
                || panic!("nothing is started in the shell of a session"),
                Some(4242),
            );
            assert_eq!(in_a_session.is_ok(), done && !spawns, "{in_a_session:?}");
            if spawns {
                let said = in_a_session.expect_err("it is refused").to_string();
                assert!(said.contains("the process 4242"), "{said}");
                assert!(said.contains("Type hive daemon install"), "{said}");
            }
            let spawned = Cell::new(false);
            let ended = started(
                warnings,
                || fails.map_or(Ok(()), |kind| Err(io::Error::from(kind))),
                || {
                    spawned.set(true);
                    Ok(false)
                },
                None,
            );
            // What the Task Scheduler starts is in no job of this command.
            assert_eq!(
                (spawned.get(), ended.ok()),
                (spawns, done.then_some(!spawns)),
                "{warnings:?}, {fails:?}"
            );
        }
    }

    /// A run of the task that starts nothing is made once more, and then given up. A first one that the
    /// Task Scheduler refuses is an error at once, and a second one is not: the first was taken.
    #[test]
    fn a_task_whose_run_starts_nothing_is_run_once_more() {
        use std::cell::Cell;

        for (comes, looks_then, runs_then, says) in [
            (Some(0), 0, 1, true),
            (Some(5), 5, 1, true),
            (Some(RUN_LOOKS + 2), RUN_LOOKS + 2, 2, true),
            (None, RUNS * RUN_LOOKS, RUNS, false),
        ] {
            let (runs, looks, asks) = (Cell::new(0), Cell::new(0), Cell::new(0));
            let done = came(
                &mut || {
                    runs.set(runs.get() + 1);
                    Ok(())
                },
                &mut || comes.is_some_and(|comes| looks.get() >= comes),
                &mut || {
                    asks.set(asks.get() + 1);
                    false
                },
                &mut || looks.set(looks.get() + 1),
            );
            assert_eq!(done.ok(), Some(says), "{comes:?}");
            assert_eq!((looks.get(), runs.get()), (looks_then, runs_then));
            // Beside a home that is held and silent each question takes seconds.
            assert_eq!(asks.get(), looks_then / RUN_LOOKS, "once for each run");
        }
        let refused = came(
            &mut || Err(std::io::Error::other("refused")),
            &mut || panic!("nothing is looked for"),
            &mut || panic!("nobody is asked"),
            &mut || (),
        );
        assert!(refused.is_err());
        for kind in [std::io::ErrorKind::Other, std::io::ErrorKind::TimedOut] {
            let mut runs = 0;
            let second = came(
                &mut || {
                    runs += 1;
                    if runs == 1 {
                        Ok(())
                    } else {
                        Err(std::io::Error::from(kind))
                    }
                },
                &mut || false,
                &mut || false,
                &mut || (),
            );
            assert_eq!(second.ok(), Some(false), "nothing came yet: {kind:?}");
            assert_eq!(runs, 2);
        }
        let answered = came(&mut || Ok(()), &mut || false, &mut || true, &mut || ());
        assert_eq!(answered.ok(), Some(true), "a daemon answers");
    }

    /// A start runs the task of this program and this home that starts a daemon again after a failure.
    /// Beside that of an older Hive, or one that names another home, it starts the starter itself. The
    /// task of another program, which a person who starts this one does not mean, is no way, and
    /// neither is that of another user.
    #[test]
    fn a_start_goes_through_an_entry_of_the_same_program_alone() {
        use super::super::NAME;

        let (entry, mine) = written();
        let ways = |entry: &Entry, own: Option<&String>, older: Option<&String>| {
            let read = |name: &str| {
                let task = if name == NAME { older } else { own };
                Ok(task.map_or(Found::No, |xml| Found::Task(right_task(xml))))
            };
            way(entry, &dev(), read).expect("it reads")
        };
        let upper = with(&mine, r"C:\Hive\hive.exe", r"C:\HIVE\HIVE.EXE");
        let before = with(&mine, "--again", "--detached");
        let strange = with(&mine, r"C:\hive home&quot;<", r"C:\other home&quot;<");
        let program = with(&mine, "hive.exe", "hive.exe.old");
        let user = with(
            &mine,
            USER,
            "S-1-5-21-1000000001-1000000002-1000000003-1002",
        );
        for (task, says) in [
            (Some(&mine), Way::Task),
            (Some(&upper), Way::Task),
            (Some(&before), Way::Starter),
            (Some(&strange), Way::Starter),
            (Some(&program), Way::Nothing),
            (Some(&user), Way::Nothing),
            (None, Way::Nothing),
        ] {
            assert_eq!(ways(&entry, task, None), says, "{task:?}");
        }
        let silent = way(&entry, &dev(), |_| Err(std::io::Error::other("x")));
        assert!(silent.is_err());

        // The task that an older Hive gave the default home, alone and beside the one of the entry.
        let entry = Entry {
            default_home: true,
            ..entry
        };
        let mine = task_xml(&entry, USER);
        let program = with(&mine, "hive.exe", "hive.exe.old");
        for (own, older, says) in [
            (None, Some(&mine), Way::Starter),
            (Some(&mine), Some(&mine), Way::Task),
            (Some(&mine), Some(&program), Way::Nothing),
            (None, Some(&program), Way::Nothing),
        ] {
            assert_eq!(ways(&entry, own, older), says, "{own:?} {older:?}");
        }
    }

    /// A Task Scheduler that does not answer keeps no start waiting.
    #[test]
    fn a_task_scheduler_that_says_nothing_is_not_waited_for() {
        use std::time::Duration;

        let (says, answers) = std::sync::mpsc::channel::<()>();
        let waited = within(Duration::from_millis(20), move || {
            let _ = answers.recv();
            Ok(41)
        });
        let kind = waited.map_err(|error| error.kind());
        assert_eq!(kind, Err(std::io::ErrorKind::TimedOut));
        drop(says);
        let answered = within(Duration::from_secs(60), || Ok(41));
        assert_eq!(answered.ok(), Some(41));
        let refused = within(Duration::from_secs(60), || {
            Err::<u32, _>(std::io::Error::other("refused"))
        });
        assert_eq!(
            refused.map_err(|why| why.to_string()),
            Err("refused".to_owned())
        );
    }

    /// The task of another user under the name of the entry, or one that this user may not read, is
    /// never written over or removed, and no word tells the person to delete it.
    #[test]
    fn a_task_of_another_user_is_not_touched() {
        use super::super::{Done, Locked};

        const OTHER: &str = "S-1-5-21-1000000001-1000000002-1000000003-1002";
        let (entry, right) = written();
        let theirs = task_xml(&entry, OTHER);
        let nobodys = with(
            &right,
            &format!("<Principal id=\"Author\">\n      <UserId>{USER}</UserId>"),
            "<Principal id=\"Author\">",
        );
        for (found, whose) in [
            (Found::Task(right_task(&theirs)), Some(OTHER.to_owned())),
            (Found::Task(right_task(&nobodys)), None),
            (Found::Closed, None),
        ] {
            let refused = registered(
                &entry,
                &dev(),
                &found,
                as_text,
                || panic!("nothing is removed"),
                |_| panic!("nothing is written"),
            )
            .expect_err("it is another user's");
            assert_eq!(
                Locked::of(&refused),
                Some(&Locked::Another {
                    name: entry.name_by_path(),
                    user: whose
                })
            );
            let said = refused.to_string();
            assert!(
                said.contains("that of another user") && !said.contains("/Delete"),
                "{said}"
            );
            let left = unregistered(
                &entry,
                &dev(),
                |_| Ok(found.clone()),
                |_| panic!("nothing is removed"),
            );
            assert_eq!(left.ok(), Some(Done::NothingInstalled));
        }
    }

    /// The task that an older Hive registered for the default home, under the one name that it gave
    /// every user, is this user's where it says so and starts this home or this program. It is read
    /// as the entry, an install takes it away, and an uninstall takes both. The task of another user
    /// under that name, or one that does not read, is never touched.
    #[test]
    fn the_task_of_an_older_hive_is_replaced_and_that_of_another_user_is_not() {
        use std::cell::RefCell;
        use std::collections::BTreeMap;
        use std::io;

        use super::super::{Done, Installed, Locked, NAME, Warning};

        const OTHER: &str = "S-1-5-21-1000000001-1000000002-1000000003-1002";
        let entry = Entry {
            default_home: true,
            ..entry(r"C:\Hive\hive.exe", r"C:\Users\dev\.hive")
        };
        let new = entry.name_by_path();
        assert_ne!(new, NAME);
        let mine = task_xml(&entry, USER);
        let elsewhere = Entry {
            program: r"C:\Old\hive.exe".into(),
            ..entry.clone()
        };
        let strange = Entry {
            home: r"C:\Users\dev\other".into(),
            ..elsewhere.clone()
        };
        let there = Installed::Yes {
            program: entry.program.clone(),
        };
        let refused = || Err(io::Error::other("schtasks ended with 1: ERROR: x"));
        for (plain, ours) in [
            (Some(mine.clone()), true),
            (Some(task_xml(&elsewhere, USER)), true),
            (Some(task_xml(&strange, USER)), false),
            (Some(task_xml(&entry, OTHER)), false),
            (Some(with(&mine, USER, r"EXAMPLE\dev")), false),
            (None, false),
        ] {
            let tasks = RefCell::new(BTreeMap::new());
            if let Some(plain) = &plain {
                tasks.borrow_mut().insert(NAME.to_owned(), plain.clone());
            }
            let read = |name: &str| {
                Ok(match tasks.borrow().get(name) {
                    Some(xml) => Found::Task(right_task(xml)),
                    None => Found::No,
                })
            };
            let delete = |name: &str| {
                assert!(tasks.borrow_mut().remove(name).is_some(), "{name} stands");
                Ok(())
            };
            assert_eq!(
                entered(&entry, &dev(), read).expect("it reads") != Installed::No,
                ours,
                "{plain:?}"
            );
            // An install: the new task first, then the old one goes.
            tasks.borrow_mut().insert(new.clone(), mine.clone());
            assert_eq!(replaced(&entry, &dev(), read, delete), None);
            assert_eq!(tasks.borrow().contains_key(NAME), plain.is_some() && !ours);
            assert_eq!(entered(&entry, &dev(), read).expect("it reads"), there);
            // An uninstall over both.
            if let Some(plain) = &plain {
                tasks.borrow_mut().insert(NAME.to_owned(), plain.clone());
            }
            assert_eq!(
                unregistered(&entry, &dev(), read, delete).expect("it goes"),
                Done::Uninstalled
            );
            assert!(!tasks.borrow().contains_key(&new));
            assert_eq!(tasks.borrow().contains_key(NAME), plain.is_some() && !ours);
            assert_eq!(
                unregistered(&entry, &dev(), read, delete).expect("nothing is there"),
                Done::NothingInstalled
            );
        }

        // One that is locked is said, and keeps the new one neither from standing nor from going.
        let both = |_: &str| Ok(Found::Task(right_task(&mine)));
        let old = Locked::Own {
            name: NAME.to_owned(),
            why: "schtasks ended with 1: ERROR: x".to_owned(),
            remove: format!("schtasks /Delete /TN {NAME} /F"),
        };
        assert_eq!(
            replaced(&entry, &dev(), both, |_| refused()),
            Some(Warning::Older {
                locked: old.clone(),
                other: None
            })
        );
        let before = |_: &str| {
            Ok(Found::Task(right_task(&with(
                &mine,
                "hive.exe",
                "before.exe",
            ))))
        };
        let Some(Warning::Older {
            other: Some(other), ..
        }) = replaced(&entry, &dev(), before, |_| refused())
        else {
            panic!("the other program is named");
        };
        assert_eq!(other, Path::new(r"C:\Hive\before.exe"));
        // The doctor hears of the other program, also where the new task stands beside it.
        let beside = |name: &str| {
            if name == NAME {
                before(name)
            } else {
                both(name)
            }
        };
        assert_eq!(
            entered(&entry, &dev(), beside).expect("it reads"),
            Installed::Yes { program: other }
        );
        assert_eq!(entered(&entry, &dev(), both).expect("it reads"), there);
        let mut asked = Vec::new();
        let left = unregistered(&entry, &dev(), both, |name| {
            asked.push(name.to_owned());
            if name == NAME { refused() } else { Ok(()) }
        })
        .expect_err("the old one is left");
        assert_eq!(asked, [new.clone(), NAME.to_owned()]);
        assert_eq!(Locked::of(&left), Some(&old));

        // A task of the plain name that does not read is one of another user.
        let unread = |name: &str| {
            Ok(if name == NAME {
                Found::Closed
            } else {
                Found::No
            })
        };
        assert_eq!(
            entered(&entry, &dev(), unread).expect("it reads"),
            Installed::No
        );
        assert_eq!(
            replaced(&entry, &dev(), unread, |_| panic!("not asked")),
            None
        );
        // A home that is not the default one never had the plain name.
        let named = Entry {
            default_home: false,
            ..entry
        };
        assert_eq!(
            replaced(&named, &dev(), both, |_| panic!("not asked")),
            None
        );
    }

    /// The query of a task that is not there reads as no task, and asks the Task Scheduler alone:
    /// nothing is registered or removed.
    #[cfg(windows)]
    #[test]
    fn a_task_that_is_not_there_is_none() {
        let home = std::env::temp_dir().join("hive-test-a-home-that-no-task-names");
        let entry = entry(r"C:\Hive\hive.exe", &home.to_string_lossy());
        assert_eq!(
            installed(&entry).unwrap_or_else(|why| panic!("the Task Scheduler answers: {why}")),
            super::super::Installed::No,
            "the task {} is not there",
            entry.name_by_path()
        );
    }

    #[test]
    fn an_argument_reads_back_as_a_program_of_windows_reads_it() {
        assert_eq!(argument(r"C:\plain"), r"C:\plain");
        assert_eq!(argument(r"C:\with space"), r#""C:\with space""#);
        assert_eq!(argument(r"C:\ends with\"), r#""C:\ends with\\""#);
        assert_eq!(argument(r#"say "so""#), r#""say \"so\"""#);
        assert_eq!(argument(""), r#""""#);
    }
}
