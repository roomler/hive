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
//! (`hive_claude::setup::is_hive_handler` and `is_hive_status_line`, through [`super::joins`]):
//!
//! | The profile's settings | What setup does |
//! |---|---|
//! | no entry of Hive | `setup claude` |
//! | Hive's hook at every point that the adapter reads and Hive's status line, each naming the installed program and the home | nothing: [`Profile::Set`] |
//! | Hive's entries, naming another program or home, or not at every point | `setup claude --undo`, then `setup claude` |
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

use super::binary::same_file;
use super::joins::{
    OsFiles, home_node, is_hive_handler, is_hive_status_line, profile_key, read_kept, read_points,
    record_folder,
};
use super::shell;

/// The words of block B12's command, after the program.
pub const WORDS: [&str; 2] = ["setup", "claude"];

/// The variable that names the folder of a profile of Claude Code where `--config-dir` does not.
pub const CONFIG_VAR: &str = "CLAUDE_CONFIG_DIR";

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
    /// Hive's entries that name another program or home, or that are not whole: the programs
    /// that differ, as the entries name them.
    Other(Vec<String>),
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

/// Reads what the settings of a profile hold of Hive, for the installed program and the home that
/// the entries name: `None` for the default home, which the entries do not name.
pub fn read(profile: &Path, program: &Path, home: Option<&Path>) -> Profile {
    if !profile.is_dir() {
        return Profile::NoFolder;
    }
    let file = profile.join(SETTINGS);
    let bytes = match fs::read(&file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Profile::Clear,
        Err(error) => {
            return Profile::Unreadable(format!("{} does not read: {error}", file.display()));
        }
    };
    let settings: Value = match parsed(&bytes) {
        Ok(settings) => settings,
        Err(error) => {
            return Profile::Unreadable(format!("{} is no JSON: {error}", file.display()));
        }
    };
    let Some(settings) = settings.as_object() else {
        return Profile::Unreadable(format!("{} holds no JSON object", file.display()));
    };
    let mut any = false;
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
        for handler in handlers.filter(|handler| is_hive_handler(handler)) {
            any = true;
            match hook_names(handler) {
                Some((named, named_home))
                    if names(&named, program) && homes(named_home.as_deref(), home) =>
                {
                    points.insert(point.as_str());
                }
                Some((named, _)) => others.push(named),
                None => others.push(handler.to_string()),
            }
        }
    }
    let status = settings
        .get("statusLine")
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str)
        .filter(|command| is_hive_status_line(command));
    let status_set = status.is_some_and(|command| {
        any = true;
        let (named, named_home) = status_names(command);
        let set = names(&named, program) && homes(named_home.as_deref(), home);
        if !set {
            others.push(named);
        }
        set
    });
    if !any {
        Profile::Clear
    } else if others.is_empty() && status_set && read_points().all(|point| points.contains(point)) {
        Profile::Set
    } else {
        Profile::Other(others)
    }
}

/// The binary and the home that a hook names, in the form with no shell or in the one with a shell:
/// `None` for another form.
fn hook_names(handler: &Value) -> Option<(String, Option<String>)> {
    let command = handler.get("command")?.as_str()?;
    let Some(args) = handler.get("args") else {
        return typed_names(command);
    };
    let args: Vec<&str> = args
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

/// A word of a command without its quotes: `"..."`, `'...'` with `'\''` in it for a POSIX shell, or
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
/// status line writes on Windows, or as one file.
fn names(text: &str, program: &Path) -> bool {
    let named = path_of(text);
    named == program || same_file(&named, program)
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

/// The words that name a profile on a line that a person types ([`shell::quoted`]).
pub fn named(profile: &Path) -> String {
    all_named(&[profile])
}

/// [`named`] for several profiles, with the shell named once, after them all.
fn all_named(profiles: &[&Path]) -> String {
    let mut words = String::new();
    let mut powershell = false;
    for profile in profiles {
        words.push_str(" --config-dir ");
        match shell::quoted(profile) {
            Some(quoted) => {
                powershell |= quoted.powershell;
                words.push_str(&quoted.word);
            }
            // No line can hold its name safely.
            None => words.push_str("<its folder>"),
        }
    }
    if powershell {
        words.push_str(" (in PowerShell)");
    }
    words
}

/// What a person does where Claude Code is not there yet, for the profiles that they name, or none
/// for the one of the environment. Claude Code makes the folder of the profile that its variable
/// names.
pub fn first(profiles: &[PathBuf]) -> String {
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
    let named = all_named(&profiles);
    format!("install Claude Code, {runs}, and then run hive setup claude{named}")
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

/// Why neither undo nor another setup of the profile comes to its end under `home`, with what the
/// person does first: its status line is Hive's, and the home keeps no record of what stood there
/// before, which another home may ([`keeps`]). `None` where nothing stands in the way.
pub fn standing(profile: &Path, home: &Path, user: Option<&Path>) -> Option<String> {
    let file = profile.join(SETTINGS);
    let settings = parsed(&fs::read(&file).ok()?).ok()?;
    let command = settings
        .get("statusLine")?
        .get("command")?
        .as_str()
        .filter(|command| is_hive_status_line(command))?;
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
            format!(
                "the home {other} keeps it: first run hive setup claude --undo{} with HIVE_HOME set to {other}, which puts it back",
                named(profile),
                other = other.display()
            )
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
    words.push("--config-dir".into());
    words.push(profile.as_os_str().to_owned());
    words
}

#[cfg(test)]
mod tests {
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
        assert_eq!(read(&profile, &program, None), Profile::NoFolder);
        fs::create_dir_all(&profile).expect("the profile is made");
        assert_eq!(
            read(&profile, &program, None),
            Profile::Clear,
            "a profile without settings is clear"
        );
        let profile = profile_with(
            &home,
            &json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "notify-send done"}]}]},
                    "statusLine": {"type": "command", "command": "the-person's-line"}}),
        );
        assert_eq!(read(&profile, &program, None), Profile::Clear);
    }

    #[test]
    fn entries_naming_the_installed_program_are_set() {
        let home = Home::new("setup-harness-set").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let text = program.to_str().expect("a path of the test is text");
        let profile = profile_with(&home, &settings_of(text, None));
        assert_eq!(read(&profile, &program, None), Profile::Set);
        let named = home.folder().join("home");
        let named_text = named.to_str().expect("text");
        let profile = profile_with(&home, &settings_of(text, Some(named_text)));
        assert_eq!(
            read(&profile, &program, Some(&named)),
            Profile::Set,
            "the entries name the home that is not the default one"
        );
        let quoted = format!("'{}'", text.replace('\\', "/"));
        let mut settings = settings_of(text, None);
        settings["statusLine"]["command"] = json!(format!("{quoted} statusline --profile {KEY}"));
        let profile = profile_with(&home, &settings);
        assert_eq!(
            read(&profile, &program, None),
            Profile::Set,
            "a status line that quotes the binary names it"
        );
    }

    #[test]
    fn entries_naming_another_program_are_other() {
        let home = Home::new("setup-harness-other").expect("a folder of the test");
        let program = home.folder().join("bin").join("hive");
        let other = home.folder().join("old").join("hive");
        let other_text = other.to_str().expect("text").to_owned();
        let profile = profile_with(&home, &settings_of(&other_text, None));
        let Profile::Other(named) = read(&profile, &program, None) else {
            panic!("the entries name another program");
        };
        assert!(
            named.contains(&other_text),
            "the other program is named: {named:?}"
        );
        let text = program.to_str().expect("text");
        let profile = profile_with(&home, &settings_of(text, None));
        assert!(
            matches!(
                read(&profile, &program, Some(&home.folder().join("home"))),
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
            read(&profile, &program, None),
            Profile::Other(Vec::new()),
            "entries that miss a point that the adapter reads are not whole"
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
            matches!(read(&profile, &program, None), Profile::Unreadable(why) if why.contains("no JSON"))
        );
        fs::write(profile.join(SETTINGS), b"[1, 2]").expect("the settings are written");
        assert!(
            matches!(read(&profile, &program, None), Profile::Unreadable(why) if why.contains("no JSON object"))
        );
        for bytes in [&b""[..], b"\xEF\xBB\xBF\n", b"\xEF\xBB\xBF{}"] {
            fs::write(profile.join(SETTINGS), bytes).expect("the settings are written");
            assert_eq!(read(&profile, &program, None), Profile::Clear, "{bytes:?}");
        }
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
}
