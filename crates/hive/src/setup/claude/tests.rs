//! The tests of `hive setup claude` on files: each test makes its own home of Hive and its own
//! folder of a profile through the test kit, and writes its own invented settings into it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive_core::id::NodeId;
use hive_core::place::System;
use hive_testkit::runner::home::Home;

use super::files::Rights;
use super::*;

/// The node of the tests.
const NODE: &str = "019af463-8f9b-7005-8203-040506070809";

/// The bytes of a file beside the settings that setup is never to open.
const CANARY: &[u8] = b"{\"invented\": \"a file that setup does not open\"}\n";

/// A settings file of the person's.
const SETTINGS: &[u8] = b"{\n  \"model\": \"sonnet\",\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"bash ~/.claude/line.sh\"\n  }\n}\n";

/// The binary that the hooks of the tests run. It is never started.
const BINARY: &str = "/opt/hive/bin/hive";

fn node() -> NodeId {
    NODE.parse().unwrap()
}

/// A call of setup to the files.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Call {
    Read,
    Link,
    Create,
    Rename,
    Remove,
    Folder,
    RemoveFolder,
    Resolve,
    IsFile,
    Rights,
    PutRights,
    Folders,
    Hold,
}

/// The files of the system, with each call written down, and something done where setup makes a
/// file, as another writer would do meanwhile.
struct Watched<'a> {
    calls: RefCell<Vec<(Call, PathBuf)>>,
    on_create: Box<dyn Fn(&Path) + 'a>,
}

impl<'a> Watched<'a> {
    fn new() -> Self {
        Self::doing(|_| {})
    }

    fn doing(on_create: impl Fn(&Path) + 'a) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            on_create: Box::new(on_create),
        }
    }

    fn saw(&self, call: Call, path: &Path) {
        self.calls.borrow_mut().push((call, path.to_path_buf()));
    }

    fn calls(&self) -> Vec<(Call, PathBuf)> {
        self.calls.borrow().clone()
    }
}

impl Files for Watched<'_> {
    fn read(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        self.saw(Call::Read, path);
        OsFiles.read(path)
    }
    fn link(&self, path: &Path) -> std::io::Result<Option<PathBuf>> {
        self.saw(Call::Link, path);
        OsFiles.link(path)
    }
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> std::io::Result<()> {
        self.saw(Call::Create, path);
        (self.on_create)(path);
        OsFiles.create(path, bytes, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.saw(Call::Rename, from);
        self.saw(Call::Rename, to);
        OsFiles.rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.saw(Call::Remove, path);
        OsFiles.remove(path)
    }
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        self.saw(Call::Folder, path);
        OsFiles.folder(path)
    }
    fn remove_folder(&self, path: &Path) -> std::io::Result<()> {
        self.saw(Call::RemoveFolder, path);
        OsFiles.remove_folder(path)
    }
    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        self.saw(Call::Resolve, folder);
        OsFiles.resolve(folder)
    }
    fn is_file(&self, path: &Path) -> bool {
        self.saw(Call::IsFile, path);
        OsFiles.is_file(path)
    }
    fn rights(&self, path: &Path) -> std::io::Result<Option<Rights>> {
        self.saw(Call::Rights, path);
        OsFiles.rights(path)
    }
    fn create_own(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.saw(Call::Create, path);
        (self.on_create)(path);
        OsFiles.create_own(path, bytes)
    }
    fn put_rights(&self, path: &Path, rights: &Rights) -> std::io::Result<()> {
        self.saw(Call::PutRights, path);
        OsFiles.put_rights(path, rights)
    }
    fn folders(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        self.saw(Call::Folders, folder);
        OsFiles.folders(folder)
    }
    fn hold(&self, file: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
        self.saw(Call::Hold, file);
        OsFiles.hold(file)
    }
}

/// The daemon of the tests: what it says of the start at logon and of lingering, and the keys
/// that it gives, each ask written down. It holds the file of the key in no home.
struct FakeDaemon {
    at_logon: Result<bool, String>,
    lingering: Option<bool>,
    key: RefCell<Option<String>>,
    turns: RefCell<u32>,
    asked: RefCell<Vec<String>>,
    /// The port that it listens on.
    listens: Cell<u16>,
}

impl FakeDaemon {
    fn new() -> Self {
        Self {
            at_logon: Ok(true),
            lingering: Some(true),
            key: RefCell::new(None),
            turns: RefCell::new(0),
            asked: RefCell::new(Vec::new()),
            listens: Cell::new(4317),
        }
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    fn key(&self) -> Option<String> {
        self.key.borrow().clone()
    }
}

impl Daemon for FakeDaemon {
    fn at_logon(&self) -> Result<bool, String> {
        self.at_logon.clone()
    }
    fn lingering(&self) -> Option<bool> {
        self.lingering
    }
    fn port(&self) -> Option<u16> {
        Some(self.listens.get())
    }
    fn hook_key(&self, ask: &str) -> Result<(Option<String>, u16), String> {
        self.asked.borrow_mut().push(ask.to_owned());
        let mut key = self.key.borrow_mut();
        let drawn = |turn: u32| format!("an-invented-key-{turn:027}");
        match ask {
            "{}" => {
                if key.is_none() {
                    *key = Some(drawn(0));
                }
            }
            r#"{"turn":true}"# => {
                *self.turns.borrow_mut() += 1;
                *key = Some(drawn(*self.turns.borrow()));
            }
            r#"{"forget":true}"# => *key = None,
            other => return Err(format!("an ask that the daemon does not read: {other}")),
        }
        Ok((key.clone(), self.listens.get()))
    }
}

/// A home of Hive and a folder of a profile, made for one test through the kit. The profile's
/// name holds a space and a letter outside ASCII. The home is the default home of the folder that
/// the tests give as the user's home folder, the root of the place.
struct Place {
    _made: Home,
    root: PathBuf,
    home: PathBuf,
    profile: PathBuf,
}

impl Place {
    fn new(word: &str) -> Self {
        let made = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let canonical =
            std::fs::canonicalize(made.folder()).unwrap_or_else(|error| panic!("{error}"));
        let text = canonical.to_string_lossy().into_owned();
        let root = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
        let home = root.join(".hive");
        let profile = root.join("claude profil \u{e9}t\u{e9}");
        for folder in [&home, &profile] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        Self {
            _made: made,
            root,
            home,
            profile,
        }
    }

    fn settings(&self) -> PathBuf {
        settings(&self.profile)
    }

    fn key(&self) -> ProfileKey {
        profile_key(&OsFiles, node(), &self.profile).expect("the profile is a folder")
    }

    /// Runs the command with these words and these files, with no variable of the environment set,
    /// in the default home, and gives its code, its output and its errors.
    fn run(&self, words: &[&str], files: &dyn Files) -> (ExitCode, String, String) {
        self.run_with(words, files, &FakeDaemon::new())
    }

    /// Runs the command as [`Place::run`] does, with this daemon.
    fn run_with(
        &self,
        words: &[&str],
        files: &dyn Files,
        daemon: &dyn Daemon,
    ) -> (ExitCode, String, String) {
        let none = |_: &str| -> Option<OsString> { None };
        self.run_in(
            words,
            files,
            &none,
            Path::new(BINARY),
            Some(&self.root),
            daemon,
        )
    }

    /// Runs the command as [`Place::run`] does, with this environment, this binary and this
    /// user's home folder, of which the home may not be the default home.
    fn run_as(
        &self,
        words: &[&str],
        files: &dyn Files,
        env: &dyn Fn(&str) -> Option<OsString>,
        binary: &Path,
        user: Option<&Path>,
    ) -> (ExitCode, String, String) {
        self.run_in(words, files, env, binary, user, &FakeDaemon::new())
    }

    fn run_in(
        &self,
        words: &[&str],
        files: &dyn Files,
        env: &dyn Fn(&str) -> Option<OsString>,
        binary: &Path,
        user: Option<&Path>,
        daemon: &dyn Daemon,
    ) -> (ExitCode, String, String) {
        let cx = Context {
            home: &self.home,
            files,
            env,
            user,
            binary,
            node: Some(node()),
            system: System::here(),
            daemon,
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(words, &cx, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).unwrap(),
            String::from_utf8(errors).unwrap(),
        )
    }

    fn named(&self) -> [&str; 2] {
        ["--config-dir", self.profile.to_str().unwrap()]
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which every
/// node makes.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch, so each path is written again from its
        // parts, with the separator of the system alone.
        let link: PathBuf = link.components().collect();
        let target: PathBuf = target.components().collect();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

#[test]
fn a_named_profile_is_the_only_one_and_the_environment_is_not_read() {
    let read = std::cell::Cell::new(false);
    let env = |_: &str| {
        read.set(true);
        None
    };
    let options = options(&["--config-dir", "own folder", "--dry-run"], &env, None).unwrap();
    assert_eq!(options.profiles, [PathBuf::from("own folder")]);
    assert!(options.dry_run);
    assert!(!read.get());
}

#[test]
fn without_a_named_profile_the_environment_names_it_and_then_the_users_home() {
    let user = Path::new("/home/dev");
    let set = |name: &str| (name == "CLAUDE_CONFIG_DIR").then(|| OsString::from("/srv/profile"));
    let unset = |_: &str| None;
    let empty = |_: &str| Some(OsString::new());
    assert_eq!(
        options(&[], &set, Some(user)).unwrap().profiles,
        [PathBuf::from("/srv/profile")]
    );
    for env in [&unset as &dyn Fn(&str) -> Option<OsString>, &empty] {
        assert_eq!(
            options(&["--undo"], env, Some(user)).unwrap().profiles,
            [user.join(".claude")]
        );
    }
    assert!(options(&[], &unset, None).is_err());
    assert!(options(&["--config-dir"], &unset, None).is_err());
    assert!(options(&["--force"], &unset, None).is_err());
}

/// Setup, its dry run, and undo open the settings file of the profile and the file beside it that
/// they rename over it, take the lock over that file, and resolve the folder; nothing else of the profile. The files of the
/// harness that lie beside the settings, with its credentials among them, are never opened.
#[test]
fn setup_opens_no_file_of_the_profile_but_its_settings() {
    let place = Place::new("setup-opens");
    let profile = &place.profile;
    for name in [".credentials.json", ".claude.json", "settings.local.json"] {
        std::fs::write(profile.join(name), CANARY).unwrap();
    }
    std::fs::create_dir(profile.join("projects")).unwrap();
    std::fs::write(profile.join("projects").join("one.jsonl"), CANARY).unwrap();
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let watched = Watched::new();
    let named = place.named();
    for words in [
        vec![named[0], named[1], "--dry-run"],
        vec![named[0], named[1]],
        vec![named[0], named[1], "--undo", "--dry-run"],
        vec![named[0], named[1], "--undo"],
    ] {
        let (code, _, errors) = place.run(&words, &watched);
        assert_eq!(code, ExitCode::SUCCESS, "{words:?}: {errors}");
    }
    let settings = place.settings();
    let beside = files::beside(&settings);
    let in_profile: BTreeSet<(Call, PathBuf)> = watched
        .calls()
        .into_iter()
        .filter(|(_, path)| path.starts_with(profile))
        .collect();
    let allowed: BTreeSet<(Call, PathBuf)> = [
        (Call::Resolve, profile.clone()),
        (Call::Read, settings.clone()),
        (Call::Link, settings.clone()),
        (Call::Hold, settings.clone()),
        (Call::Create, beside.clone()),
        (Call::Rename, beside.clone()),
        (Call::Rename, settings.clone()),
    ]
    .into();
    assert_eq!(in_profile, allowed);
    for (_, path) in watched.calls() {
        assert!(
            path.starts_with(profile) || path.starts_with(&place.home),
            "{} is neither the profile nor the home",
            path.display()
        );
    }
    for name in [".credentials.json", ".claude.json", "settings.local.json"] {
        assert_eq!(read(&profile.join(name)), CANARY);
    }
    assert_eq!(read(&settings), SETTINGS);
}

/// The dry run makes, renames and removes nothing, in the profile and in the home, and prints the
/// change as a diff.
#[test]
fn the_dry_run_writes_nothing() {
    let place = Place::new("setup-dry-run");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let named = place.named();
    let watched = Watched::new();
    let (code, output, errors) = place.run(&[named[0], named[1], "--dry-run"], &watched);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let writes: Vec<(Call, PathBuf)> = watched
        .calls()
        .into_iter()
        .filter(|(call, _)| !matches!(call, Call::Read | Call::Link | Call::Resolve | Call::IsFile))
        .collect();
    assert_eq!(writes, []);
    assert_eq!(read(&place.settings()), SETTINGS);
    assert!(!place.home.join("setup").exists());
    let path = place.settings().display().to_string();
    assert!(
        output.starts_with(&format!("--- {path}\n+++ {path}\n@@ ")),
        "{output}"
    );
    assert!(output.contains("\n+  \"hooks\": {\n"), "{output}");
    assert!(output.contains(&format!(
        "{BINARY} statusline --profile {}",
        place.key().as_str()
    )));

    // A profile with no settings file: the dry run makes none.
    let bare = Place::new("setup-dry-run-bare");
    let named = bare.named();
    let (code, output, _) = bare.run(&[named[0], named[1], "--dry-run"], &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(!bare.settings().exists());
    assert!(output.contains("+{\n"), "{output}");

    // Undo in a dry run leaves the file as setup left it, and the record.
    let (code, _, _) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS);
    let set = read(&place.settings());
    let watched = Watched::new();
    let (code, output, _) = place.run(&named_words(&place, &["--undo", "--dry-run"]), &watched);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        watched
            .calls()
            .iter()
            .all(|(call, _)| matches!(call, Call::Read | Call::Link | Call::Resolve))
    );
    assert_eq!(read(&place.settings()), set);
    assert!(
        record_folder(&place.home, &place.key())
            .join("record.json")
            .exists()
    );
    assert!(output.contains("\n-  \"hooks\": {\n"), "{output}");
}

fn named_words<'a>(place: &'a Place, more: &[&'a str]) -> Vec<&'a str> {
    let mut words = vec!["--config-dir", place.profile.to_str().unwrap()];
    words.extend_from_slice(more);
    words
}

/// Setup and undo give the bytes before, the record holds the person's status line until undo,
/// and a profile with no settings file has none again after undo.
#[test]
fn undo_after_setup_gives_the_bytes_before_and_removes_the_record() {
    let place = Place::new("setup-undo");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let (code, output, errors) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains("set up"), "{output}");
    assert!(
        output.contains("your own status line command was bash ~/.claude/line.sh\n"),
        "setup prints the command of the person's that it replaces: {output}"
    );
    let key = place.key();
    assert_eq!(
        chained(&OsFiles, &place.home, &key).as_deref(),
        Some("bash ~/.claude/line.sh")
    );
    let set: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    assert_eq!(
        set["statusLine"]["command"],
        format!("{BINARY} statusline --profile {}", key.as_str())
    );
    let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("already"), "{errors}");

    let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(read(&place.settings()), SETTINGS);
    assert!(!record_folder(&place.home, &key).exists());
    assert_eq!(chained(&OsFiles, &place.home, &key), None);
    let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("nothing to undo"), "{errors}");

    let bare = Place::new("setup-undo-bare");
    let (code, output, _) = bare.run(&named_words(&bare, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS);
    assert!(
        !output.contains("your own"),
        "a file without a status line had no command: {output}"
    );
    assert!(bare.settings().is_file());
    let (code, _, errors) = bare.run(&named_words(&bare, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(!bare.settings().exists());
}

/// A settings file that another writer changes between the reading of setup and its rename is
/// left as that writer left it, and setup keeps no record.
#[test]
fn a_file_that_changes_while_setup_runs_is_left() {
    let place = Place::new("setup-changed");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let settings = place.settings();
    let theirs = b"{\"model\": \"opus\"}\n";
    let watched = Watched::doing(|path: &Path| {
        if path == files::beside(&settings) {
            std::fs::write(&settings, theirs).unwrap();
        }
    });
    let (code, _, errors) = place.run(&named_words(&place, &[]), &watched);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("changed while setup ran"), "{errors}");
    assert_eq!(read(&settings), theirs);
    assert!(!files::beside(&settings).exists());
    assert!(
        !record_folder(&place.home, &place.key())
            .join("record.json")
            .exists()
    );
}

/// Where the settings file is a link, setup and undo write the file that it names, beside that
/// file, and the link stays as it was.
#[test]
fn a_linked_settings_file_stays_a_link() {
    let place = Place::new("setup-linked");
    let shared = place.profile.parent().unwrap().join("shared");
    std::fs::create_dir(&shared).unwrap();
    let target = shared.join("settings.json");
    std::fs::write(&target, SETTINGS).unwrap();
    let named = Path::new("..").join("shared").join("settings.json");
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(&named, place.settings());
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(&named, place.settings());
    if let Err(error) = made {
        // Windows makes a link to a file only in developer mode or for an administrator.
        eprintln!("this system makes no link to a file here ({error}): the test holds nothing");
        return;
    }
    let watched = Watched::new();
    let (code, _, errors) = place.run(&named_words(&place, &[]), &watched);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let is_link = |path: &Path| {
        std::fs::symlink_metadata(path)
            .unwrap()
            .file_type()
            .is_symlink()
    };
    assert!(is_link(&place.settings()));
    assert_eq!(std::fs::read_link(place.settings()).unwrap(), named);
    assert!(
        read(&target)
            .windows(18)
            .any(|bytes| bytes == b"statusline --profi")
    );
    // The file beside is made in the folder of the file that the link names, by the path that the
    // link gives, which leads through the folder of the profile.
    let shared_folder = std::fs::canonicalize(&shared).unwrap();
    let made: Vec<PathBuf> = watched
        .calls()
        .into_iter()
        .filter(|(call, _)| *call == Call::Create)
        .map(|(_, path)| path)
        .filter(|path| path.file_name() == files::beside(&target).file_name())
        .collect();
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(
        std::fs::canonicalize(made[0].parent().unwrap()).unwrap(),
        shared_folder
    );
    assert!(!files::beside(&place.settings()).exists());
    assert!(!files::beside(&target).exists());

    let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(is_link(&place.settings()));
    assert_eq!(read(&target), SETTINGS);
}

/// Two folders give two keys, and one folder gives one key however it is reached: through a link
/// (a junction on Windows), and on Windows in another case. Each profile then holds a status line
/// of its own key, and setup through the link finds the entries of the folder that it names.
#[test]
fn two_profiles_give_two_keys_and_one_folder_one_key() {
    let one = Place::new("setup-profile-one");
    let two = Place::new("setup-profile-two");
    let linked = one.profile.parent().unwrap().join("linked");
    link_folder(&one.profile, &linked);
    let key = |folder: &Path| profile_key(&OsFiles, node(), folder);
    assert_ne!(key(&one.profile), key(&two.profile));
    assert_eq!(key(&linked), key(&one.profile));
    if cfg!(windows) {
        let upper = PathBuf::from(one.profile.to_str().unwrap().to_uppercase());
        assert_eq!(key(&upper), key(&one.profile));
    }
    let other: NodeId = "019af463-8f9b-7005-8203-0405060708ff".parse().unwrap();
    assert_ne!(
        profile_key(&OsFiles, other, &one.profile),
        key(&one.profile)
    );
    assert_eq!(key(&one.profile.join("not there")), None);

    let words = [
        "--config-dir",
        one.profile.to_str().unwrap(),
        "--config-dir",
        two.profile.to_str().unwrap(),
    ];
    let (code, _, errors) = one.run(&words, &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    for place in [&one, &two] {
        let set: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
        let line = format!("{BINARY} statusline --profile {}", place.key().as_str());
        assert_eq!(set["statusLine"]["command"], line.as_str());
        assert!(
            record_folder(&one.home, &place.key())
                .join("record.json")
                .is_file()
        );
    }
    let (code, _, errors) = one.run(&["--config-dir", linked.to_str().unwrap()], &OsFiles);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("already"), "{errors}");
    std::fs::remove_dir(&linked).ok();
}

/// Words that do not read or clash, a home with no node, and a folder that is not there are
/// refused, and nothing is written.
#[test]
fn what_setup_refuses_it_leaves_unwritten() {
    let place = Place::new("setup-refuses");
    let watched = Watched::new();
    for (words, code) in [
        (named_words(&place, &["--yes"]), 2),
        (named_words(&place, &["--undo", "--http"]), 2),
        (named_words(&place, &["--undo", "--turn-key"]), 2),
        (named_words(&place, &["--turn-key"]), 2),
        (vec!["--turn-key", "--dry-run"], 2),
    ] {
        let (got, _, _) = place.run(&words, &watched);
        assert_eq!(got, ExitCode::from(code), "{words:?}");
    }
    let gone = place.profile.join("gone");
    let (code, _, errors) = place.run(&["--config-dir", gone.to_str().unwrap()], &watched);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("no folder of a profile"), "{errors}");
    assert!(!gone.exists());
    let env = |_: &str| -> Option<OsString> { None };
    let cx = Context {
        home: &place.home,
        files: &watched,
        env: &env,
        user: None,
        binary: Path::new(BINARY),
        node: None,
        system: System::here(),
        daemon: &FakeDaemon::new(),
    };
    let mut errors = Vec::new();
    let code = run(&named_words(&place, &[]), &cx, &mut Vec::new(), &mut errors);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(String::from_utf8(errors).unwrap().contains("no node"));
    assert!(
        watched
            .calls()
            .iter()
            .all(|(call, _)| matches!(call, Call::Resolve))
    );
    assert!(!place.settings().exists());
}

/// The files of the system, but that the settings file reads as a link.
struct Linked;

impl Files for Linked {
    fn read(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        OsFiles.read(path)
    }
    fn link(&self, path: &Path) -> std::io::Result<Option<PathBuf>> {
        Ok(path
            .ends_with("settings.json")
            .then(|| PathBuf::from("dotfiles/settings.json")))
    }
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> std::io::Result<()> {
        OsFiles.create(path, bytes, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        OsFiles.rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.remove(path)
    }
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.folder(path)
    }
    fn remove_folder(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.remove_folder(path)
    }
    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        OsFiles.resolve(folder)
    }
    fn is_file(&self, path: &Path) -> bool {
        OsFiles.is_file(path)
    }
    fn rights(&self, path: &Path) -> std::io::Result<Option<Rights>> {
        OsFiles.rights(path)
    }
    fn create_own(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        OsFiles.create_own(path, bytes)
    }
    fn put_rights(&self, path: &Path, rights: &Rights) -> std::io::Result<()> {
        OsFiles.put_rights(path, rights)
    }
    fn folders(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        OsFiles.folders(folder)
    }
    fn hold(&self, file: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
        OsFiles.hold(file)
    }
}

/// The mode of a file on a system of modes, and `None` on Windows.
fn mode_of(path: &Path) -> Option<u32> {
    match OsFiles
        .rights(path)
        .unwrap_or_else(|error| panic!("{error}"))
    {
        Some(Rights::Mode(mode)) => Some(mode),
        _ => None,
    }
}

/// Sets the mode of a file on a system of modes.
fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

/// The form http writes the key of the daemon into the hooks but the start and the points that a
/// rule can close, which stay commands of the binary as the start does, the file readable by its
/// owner alone, and says what the form trusts; undo gives the bytes before with their mode, and
/// the last undo of the form asks the daemon to forget the key.
#[test]
fn the_form_http_holds_the_key_for_its_owner_alone_and_undo_puts_the_file_back() {
    let place = Place::new("setup-http");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    set_mode(&place.settings(), 0o644);
    let daemon = FakeDaemon::new();
    let (code, output, errors) =
        place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let key = daemon.key().expect("the daemon drew a key");
    let after: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    let hooks = &after["hooks"];
    assert_eq!(hooks["SessionStart"][0]["hooks"][0]["type"], "command");
    for point in [
        "UserPromptSubmit",
        "PreToolUse",
        "PermissionRequest",
        "SubagentStop",
        "Stop",
    ] {
        let handler = &hooks[point][0]["hooks"][0];
        assert_eq!(
            handler["type"], "command",
            "{point}: a point that a rule can close stays a command: look at handler in crates/hive-claude/src/setup/mod.rs"
        );
        let start = &hooks["SessionStart"][0]["hooks"][0];
        assert_eq!(
            (&handler["command"], &handler["args"]),
            (&start["command"], &start["args"]),
            "{point}: the command is that of the start, the binary of Hive: {handler}"
        );
    }
    assert_eq!(
        hooks["PostToolUse"][0]["hooks"][0],
        serde_json::json!({
            "type": "http",
            "url": "http://127.0.0.1:4317/hooks/claude-code",
            "headers": {"Authorization": format!("Bearer {key}")},
            "timeout": 1,
        })
    );
    assert_eq!(after["statusLine"]["type"], "command");
    if cfg!(unix) {
        assert_eq!(
            mode_of(&place.settings()),
            Some(0o600),
            "the file that holds the key is its owner's alone: look at set_up in crates/hive/src/setup/claude/mod.rs"
        );
    }
    assert!(
        output.contains("whatever listens on 127.0.0.1:4317"),
        "setup says what the form trusts: {output}"
    );
    let (code, _, errors) = place.run_with(&named_words(&place, &["--undo"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(
        read(&place.settings()),
        SETTINGS,
        "undo gives the bytes before"
    );
    if cfg!(unix) {
        assert_eq!(
            mode_of(&place.settings()),
            Some(0o644),
            "undo puts the mode before back: look at undo in crates/hive/src/setup/claude/mod.rs"
        );
    }
    assert_eq!(
        daemon.asked(),
        ["{}", r#"{"forget":true}"#],
        "the last undo of the form asks the daemon to forget the key"
    );
    assert!(!record_folder(&place.home, &place.key()).exists());
}

/// Setup refuses the form http where the daemon does not start at logon, where lingering is off or
/// not known, and where the settings file is a link, and writes nothing.
#[test]
fn the_form_http_is_refused_where_its_hooks_would_be_lost_or_its_key_shared() {
    let place = Place::new("setup-http-guards");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let words = named_words(&place, &["--http"]);
    let cases: [(&str, FakeDaemon, &dyn Files, &str); 5] = [
        (
            "not at logon",
            FakeDaemon {
                at_logon: Ok(false),
                ..FakeDaemon::new()
            },
            &OsFiles,
            "hive daemon install",
        ),
        (
            "not known whether at logon",
            FakeDaemon {
                at_logon: Err("the entry does not read".into()),
                ..FakeDaemon::new()
            },
            &OsFiles,
            "is not known",
        ),
        (
            "lingering off",
            FakeDaemon {
                lingering: Some(false),
                ..FakeDaemon::new()
            },
            &OsFiles,
            "lingering is off",
        ),
        (
            "lingering not known",
            FakeDaemon {
                lingering: None,
                ..FakeDaemon::new()
            },
            &OsFiles,
            "lingering",
        ),
        ("a link", FakeDaemon::new(), &Linked, "is a link"),
    ];
    for (case, daemon, files, said) in cases {
        let (code, _, errors) = place.run_with(&words, files, &daemon);
        assert_eq!(code, ExitCode::FAILURE, "{case}: {errors}");
        assert!(
            errors.contains(said),
            "{case}: {errors}: look at http_form and set_up in crates/hive/src/setup/claude/mod.rs"
        );
        assert_eq!(
            read(&place.settings()),
            SETTINGS,
            "{case}: nothing is written"
        );
        assert!(
            !record_folder(&place.home, &place.key()).exists(),
            "{case}: no record is written"
        );
        assert!(daemon.asked().is_empty(), "{case}: no key is drawn");
    }
}

/// A turn of the key writes the entries of each profile in the form http again with the turned
/// key, keeps the person's change, and undo still gives the bytes before with that change.
#[test]
fn a_turn_of_the_key_writes_each_profile_of_the_form_again() {
    let place = Place::new("setup-turn");
    let other = place.root.join("another profile");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    for profile in [&place.profile, &other] {
        let words = ["--config-dir", profile.to_str().unwrap(), "--http"];
        let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    }
    let first = daemon.key().expect("a key");
    // The person changes the file after setup.
    let changed = String::from_utf8(read(&place.settings()))
        .unwrap()
        .replacen("\"model\": \"sonnet\"", "\"model\": \"opus\"", 1);
    std::fs::write(place.settings(), &changed).unwrap();
    // The words that the daemon names where it could not bind the port of the hooks.
    let (code, output, errors) = place.run_with(&["--http", "--turn-key"], &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let turned = daemon.key().expect("a turned key");
    assert_ne!(turned, first);
    for file in [place.settings(), settings(&other)] {
        let text = String::from_utf8(read(&file)).unwrap();
        assert!(
            text.contains(&turned) && !text.contains(&first),
            "{}: the entries name the turned key alone: {text}",
            file.display()
        );
        assert!(output.contains(&file.display().to_string()), "{output}");
    }
    assert!(
        String::from_utf8(read(&place.settings()))
            .unwrap()
            .contains("\"model\": \"opus\"")
    );
    for profile in [&place.profile, &other] {
        let words = ["--config-dir", profile.to_str().unwrap(), "--undo"];
        let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    }
    assert_eq!(
        String::from_utf8(read(&place.settings())).unwrap(),
        String::from_utf8(SETTINGS.to_vec()).unwrap().replacen(
            "\"model\": \"sonnet\"",
            "\"model\": \"opus\"",
            1
        ),
        "undo after a turn gives the bytes before with the person's change"
    );
    assert!(
        !settings(&other).exists(),
        "a file that setup made goes with undo"
    );
    assert_eq!(
        daemon.asked(),
        ["{}", "{}", r#"{"turn":true}"#, r#"{"forget":true}"#],
        "the key is forgotten once, after the last profile of the form"
    );
    // A turn names no profile, so it needs no profile that the environment or the user's folder
    // would name, and says where the home holds none of the form.
    let none = |_: &str| -> Option<OsString> { None };
    let (code, output, errors) = place.run_in(
        &["--turn-key"],
        &OsFiles,
        &none,
        Path::new(BINARY),
        None,
        &daemon,
    );
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains("holds no record"), "{output}");
}

/// Where the daemon gives another port than a profile of the form http set up before names, setup
/// of another profile writes that profile again with the port of now, and leaves a profile that
/// names it; so does a second setup of that profile itself, which it refuses as set up; undo still
/// gives the bytes before.
#[test]
fn setup_writes_again_a_profile_of_the_form_http_whose_port_the_daemon_left() {
    let place = Place::new("setup-moved");
    let other = place.root.join("another profile");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let words = ["--config-dir", place.profile.to_str().unwrap(), "--http"];
    let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let names = |file: &Path, port: u16| {
        String::from_utf8(read(file))
            .unwrap()
            .contains(&format!("http://127.0.0.1:{port}/hooks/claude-code"))
    };
    assert!(names(&place.settings(), 4317));
    // The daemon moved to another port, as where another program took its port.
    daemon.listens.set(4318);
    let words = ["--config-dir", other.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    for file in [place.settings(), settings(&other)] {
        assert!(
            names(&file, 4318) && !names(&file, 4317),
            "{}: the hooks name the port of now alone: look at run in crates/hive/src/setup/claude/mod.rs: {output}",
            file.display()
        );
    }
    let again = |file: &Path| {
        output.lines().any(|line| {
            line.starts_with(&file.display().to_string()) && line.contains("written again")
        })
    };
    assert!(again(&place.settings()), "{output}");
    assert!(!again(&settings(&other)), "{output}");
    assert!(
        output.lines().any(
            |line| line.starts_with(&place.settings().display().to_string())
                && line.contains("port 4317")
                && line.contains("turn the key")
        ),
        "where the port moved, setup says that a turn of the key is due: {output}"
    );
    // A setup that finds each profile as the daemon gives it writes none again.
    let third = place.root.join("a third profile");
    std::fs::create_dir_all(&third).unwrap();
    let words = ["--config-dir", third.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(!output.contains("written again"), "{output}");
    // The daemon moves again, and the person runs `--http` again on the profile set up first: it
    // is refused as set up, and still written again with the port of now.
    daemon.listens.set(4319);
    let words = ["--config-dir", place.profile.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::FAILURE, "{errors}");
    assert!(errors.contains("--undo first"), "{errors}");
    assert!(
        names(&place.settings(), 4319) && !names(&place.settings(), 4318),
        "a second --http on a profile set up writes it again with the port of now: look at open in run in crates/hive/src/setup/claude/mod.rs: {errors}"
    );
    assert!(
        output.lines().any(
            |line| line.starts_with(&place.settings().display().to_string())
                && line.contains("port 4318")
                && line.contains("turn the key")
        ),
        "{output}"
    );
    for profile in [&place.profile, &other, &third] {
        let words = ["--config-dir", profile.to_str().unwrap(), "--undo"];
        let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    }
    assert_eq!(read(&place.settings()), SETTINGS.to_vec());
    assert!(!settings(&other).exists() && !settings(&third).exists());
}

/// A dry run of the form http asks the daemon nothing, names the key as a placeholder and writes
/// nothing.
#[test]
fn a_dry_run_of_the_form_http_asks_the_daemon_nothing() {
    let place = Place::new("setup-http-dry");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let (code, output, errors) = place.run_with(
        &named_words(&place, &["--http", "--dry-run"]),
        &OsFiles,
        &daemon,
    );
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains(&format!("Bearer {DRY_KEY}")), "{output}");
    assert!(daemon.asked().is_empty());
    assert_eq!(read(&place.settings()), SETTINGS);
}

/// The node of a home is the one that the daemon wrote into its file of ids, a home without one
/// has none, and a file that does not hold the ids of a home is an error.
#[test]
fn the_node_of_the_home_is_the_one_of_its_ids() {
    let place = Place::new("setup-node");
    assert_eq!(home_node(&place.home).unwrap(), None);
    let at = hive_core::time::Timestamp::from_unix_millis(1_893_456_000_000).unwrap();
    let ids = hive_store::ingest::Home {
        node: node(),
        person: hive_core::id::PersonId::new(at, [5; hive_core::id::RANDOM_BYTES]),
        unfiled: hive_core::id::ProjectId::new(at, [6; hive_core::id::RANDOM_BYTES]),
    };
    crate::daemon::ids::write_ids(&place.home, &ids).unwrap();
    assert_eq!(home_node(&place.home).unwrap(), Some(node()));
    std::fs::write(
        place.home.join(crate::daemon::ids::IDS_FILE),
        format!("{{\"node\":\"{NODE}\"}}"),
    )
    .unwrap();
    assert!(home_node(&place.home).is_err());
}

/// Where the home is not the default home of the user, or there is no user's home folder, setup
/// names the home in each hook and in the status line, so that a harness started without the
/// `HIVE_HOME` of setup reaches it. Without the record of the profile in the home, as after the
/// home was removed, undo takes out Hive's hooks, leaves Hive's status line, which it cannot give
/// back, and says so with the code 1, again at each run; it finds nothing once the person wrote
/// their own command back.
#[test]
fn a_home_that_is_not_the_default_is_named_and_undo_without_its_record_takes_out_the_hooks() {
    assert_eq!(
        named_home(Path::new("/u/.hive"), Some(Path::new("/u"))),
        None
    );
    assert_eq!(
        named_home(Path::new("/srv/hive"), Some(Path::new("/u"))),
        Some(Path::new("/srv/hive"))
    );
    assert_eq!(
        named_home(Path::new("/u/.hive"), None),
        Some(Path::new("/u/.hive"))
    );

    let place = Place::new("setup-named-home");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let none = |_: &str| -> Option<OsString> { None };
    let elsewhere = place.root.join("another user");
    let run = |words: &[&str]| {
        place.run_as(
            &named_words(&place, words),
            &OsFiles,
            &none,
            Path::new(BINARY),
            Some(&elsewhere),
        )
    };
    let (code, output, errors) = run(&[]);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains("bash ~/.claude/line.sh"), "{output}");
    let home = place.home.to_str().unwrap();
    let set: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    for point in ["SessionStart", "Stop"] {
        assert_eq!(
            set["hooks"][point][0]["hooks"][0]["args"],
            serde_json::json!(["hook", "claude-code", "--home", home])
        );
    }
    let line = entries::status_line_command(
        BINARY,
        &place.key(),
        Some(home),
        System::here(),
        shell(&OsFiles, &none, System::here()),
    );
    assert_eq!(set["statusLine"]["command"], line.as_str());
    assert!(line.contains(" --home "), "{line}");

    // The home loses its record: undo takes out the hooks and leaves the status line.
    std::fs::remove_dir_all(record_folder(&place.home, &place.key())).unwrap();
    let (code, output, errors) = run(&["--undo", "--dry-run"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        output.contains("\n-  \"hooks\": {\n") || output.contains("-      {"),
        "{output}"
    );
    assert!(
        errors.contains("the status line is still Hive's"),
        "{errors}"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&read(&place.settings())).unwrap(),
        set
    );
    let (code, output, errors) = run(&["--undo"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(output.contains("Hive's hooks are taken out"), "{output}");
    assert!(
        errors.contains(&format!(
            "the status line is still Hive's, {line}, and undo cannot put yours back"
        )),
        "{errors}"
    );
    let undone: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    assert_eq!(undone["model"], "sonnet");
    assert_eq!(undone["statusLine"]["command"], line.as_str());
    let hooks = undone["hooks"].as_object().unwrap();
    assert!(
        hooks
            .values()
            .all(|groups| groups == &serde_json::json!([])),
        "Hive's groups are gone, and the lists around them stay: {hooks:?}"
    );
    let once = read(&place.settings());
    let (code, output, errors) = run(&["--undo"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(!output.contains("taken out"), "{output}");
    assert!(errors.contains("still Hive's"), "{errors}");
    assert_eq!(read(&place.settings()), once);

    // The person writes their own command back: there is nothing left to undo.
    let mut theirs = undone;
    theirs["statusLine"]["command"] = serde_json::Value::from("bash ~/.claude/line.sh");
    std::fs::write(
        place.settings(),
        serde_json::to_vec_pretty(&theirs).unwrap(),
    )
    .unwrap();
    let (code, _, errors) = run(&["--undo"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("nothing to undo"), "{errors}");
}

/// Undo after the home is gone starts no daemon and asks for none: it takes out the hooks, and says
/// that nothing is to be undone where the file holds nothing of Hive's. Setup still needs the node.
#[test]
fn undo_without_a_home_takes_out_the_hooks_and_asks_for_no_daemon() {
    let place = Place::new("setup-undo-no-home");
    std::fs::write(place.settings(), br#"{"model": "sonnet"}"#).unwrap();
    let words = named_words(&place, &[]);
    let (code, _, errors) = place.run(&words, &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    std::fs::remove_dir_all(&place.home).unwrap();
    let without = |more: &[&str]| {
        let cx = Context {
            home: &place.home,
            files: &OsFiles,
            env: &|_: &str| -> Option<OsString> { None },
            user: Some(&place.root),
            binary: Path::new(BINARY),
            node: None,
            system: System::here(),
            daemon: &FakeDaemon::new(),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(&named_words(&place, more), &cx, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).unwrap(),
            String::from_utf8(errors).unwrap(),
        )
    };
    let set = read(&place.settings());
    let (_, output, errors) = without(&["--undo", "--dry-run"]);
    assert!(output.contains("SessionStart"), "{output}");
    assert!(!errors.contains("start the daemon"), "{errors}");
    assert_eq!(read(&place.settings()), set, "a dry run writes nothing");
    let (_, output, errors) = without(&["--undo"]);
    assert!(output.contains("Hive's hooks are taken out"), "{output}");
    assert!(!errors.contains("start the daemon"), "{errors}");
    std::fs::write(place.settings(), br#"{"model": "sonnet"}"#).unwrap();
    let (code, output, errors) = without(&["--undo"]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("nothing to undo"), "{errors}");
    assert!(!errors.contains("start the daemon"), "{errors}");
    assert_eq!(output, "");
    assert!(!place.home.exists(), "undo makes no home");
    let (code, _, errors) = without(&[]);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        errors.ends_with(" has no node yet: start the daemon once with hive daemon start\n"),
        "{errors}"
    );
}

/// The status line names the binary by its absolute path, as the hooks do, also where the `PATH`
/// of setup leads to it by the name `hive`: a harness started with another `PATH` finds no
/// `hive`, or another.
#[test]
fn the_status_line_names_the_binary_by_its_path_whatever_the_path_holds() {
    let place = Place::new("setup-binary-path");
    let folder = place.root.join("bin");
    std::fs::create_dir_all(&folder).unwrap();
    let binary = folder.join(if cfg!(windows) { "hive.exe" } else { "hive" });
    std::fs::write(&binary, b"").unwrap();
    let path = std::env::join_paths([&folder]).unwrap();
    let env = |name: &str| (name == "PATH").then(|| path.clone());
    let (code, _, errors) = place.run_as(
        &named_words(&place, &[]),
        &OsFiles,
        &env,
        &binary,
        Some(&place.root),
    );
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    let named = binary.to_str().unwrap();
    assert_eq!(
        set["statusLine"]["command"],
        entries::status_line_command(
            named,
            &place.key(),
            None,
            System::here(),
            shell(&OsFiles, &env, System::here())
        )
        .as_str()
    );
    assert_eq!(set["hooks"]["Stop"][0]["hooks"][0]["command"], named);
}

/// On Windows the status line runs in Git Bash where the harness finds it, and in PowerShell
/// otherwise; off Windows in a POSIX shell.
#[test]
fn the_status_line_runs_in_git_bash_where_the_harness_finds_it() {
    struct Present(Vec<PathBuf>);
    impl Files for Present {
        fn read(&self, _: &Path) -> std::io::Result<Option<Vec<u8>>> {
            unreachable!()
        }
        fn link(&self, _: &Path) -> std::io::Result<Option<PathBuf>> {
            unreachable!()
        }
        fn create(&self, _: &Path, _: &[u8], _: Option<&Path>) -> std::io::Result<()> {
            unreachable!()
        }
        fn rename(&self, _: &Path, _: &Path) -> std::io::Result<()> {
            unreachable!()
        }
        fn remove(&self, _: &Path) -> std::io::Result<()> {
            unreachable!()
        }
        fn folder(&self, _: &Path) -> std::io::Result<()> {
            unreachable!()
        }
        fn remove_folder(&self, _: &Path) -> std::io::Result<()> {
            unreachable!()
        }
        fn resolve(&self, _: &Path) -> Option<PathBuf> {
            unreachable!()
        }
        fn is_file(&self, path: &Path) -> bool {
            self.0.iter().any(|present| present == path)
        }
        fn rights(&self, _: &Path) -> std::io::Result<Option<Rights>> {
            unreachable!()
        }
        fn create_own(&self, _: &Path, _: &[u8]) -> std::io::Result<()> {
            unreachable!()
        }
        fn put_rights(&self, _: &Path, _: &Rights) -> std::io::Result<()> {
            unreachable!()
        }
        fn folders(&self, _: &Path) -> std::io::Result<Vec<String>> {
            unreachable!()
        }
        fn hold(&self, _: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
            unreachable!()
        }
    }
    let none = |_: &str| -> Option<OsString> { None };
    assert_eq!(
        shell(&Present(Vec::new()), &none, System::Linux),
        Shell::Posix
    );
    assert_eq!(
        shell(&Present(Vec::new()), &none, System::MacOs),
        Shell::Posix
    );
    assert_eq!(
        shell(&Present(Vec::new()), &none, System::Windows),
        Shell::PowerShell
    );
    let named = |name: &str| {
        (name == "CLAUDE_CODE_GIT_BASH_PATH").then(|| OsString::from("D:/Git/bin/bash.exe"))
    };
    assert_eq!(
        shell(
            &Present(vec![PathBuf::from("D:/Git/bin/bash.exe")]),
            &named,
            System::Windows
        ),
        Shell::Posix
    );
    assert_eq!(
        shell(&Present(Vec::new()), &named, System::Windows),
        Shell::PowerShell
    );
    let root = |name: &str| (name == "ProgramFiles").then(|| OsString::from("E:/Programs"));
    let installed = Path::new("E:/Programs")
        .join("Git")
        .join("bin")
        .join("bash.exe");
    assert_eq!(
        shell(&Present(vec![installed]), &root, System::Windows),
        Shell::Posix
    );
}

/// A refused form http asks the daemon for no key: the guards of the profiles, a link and a file
/// that holds Hive's entries already, come before the key is drawn, so that none is left behind.
#[test]
fn a_form_http_that_every_profile_refuses_draws_no_key() {
    let place = Place::new("setup-http-no-key");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let words = named_words(&place, &["--http"]);
    let daemon = FakeDaemon::new();
    let (code, _, errors) = place.run_with(&words, &Linked, &daemon);
    assert_eq!(code, ExitCode::FAILURE, "{errors}");
    assert!(errors.contains("is a link"), "{errors}");
    assert!(
        daemon.asked().is_empty(),
        "a link is refused before the key is drawn: look at http_form in crates/hive/src/setup/claude/mod.rs"
    );
    let (code, _, errors) = place.run_with(&named_words(&place, &[]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set_up = read(&place.settings());
    let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::FAILURE, "{errors}");
    assert!(errors.contains("--undo first"), "{errors}");
    assert!(
        daemon.asked().is_empty(),
        "a file that holds Hive's entries already is refused before the key is drawn: look at http_form in crates/hive/src/setup/claude/mod.rs"
    );
    assert_eq!(read(&place.settings()), set_up, "nothing is written");
}

/// The dry run of undo names the key `<key>`, as that of setup does, with a record and without
/// one, and writes nothing.
#[test]
fn a_dry_run_of_undo_does_not_show_the_key() {
    let place = Place::new("setup-http-undo-dry");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let (code, _, errors) = place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let key = daemon.key().expect("the daemon drew a key");
    let set_up = read(&place.settings());
    let record = record_folder(&place.home, &place.key());
    let kept = record::read(&OsFiles, &record).unwrap();
    let (code, output, errors) = place.run_with(
        &named_words(&place, &["--undo", "--dry-run"]),
        &OsFiles,
        &daemon,
    );
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains(&format!("Bearer {DRY_KEY}")), "{output}");
    assert!(
        !output.contains(&key),
        "the dry run of undo shows no key: look at shown_diff in crates/hive/src/setup/claude/mod.rs: {output}"
    );
    assert_eq!(read(&place.settings()), set_up, "nothing is written");
    assert_eq!(record::read(&OsFiles, &record).unwrap(), kept);
    // Without the record, as under another home.
    std::fs::remove_dir_all(&record).unwrap();
    let (_, output, _) = place.run_with(
        &named_words(&place, &["--undo", "--dry-run"]),
        &OsFiles,
        &daemon,
    );
    assert!(output.contains(&format!("Bearer {DRY_KEY}")), "{output}");
    assert!(
        !output.contains(&key),
        "the dry run of undo without a record shows no key: look at unrecorded in crates/hive/src/setup/claude/mod.rs: {output}"
    );
    assert_eq!(read(&place.settings()), set_up, "nothing is written");
}

/// No dry run shows the value of a header `Authorization`, whatever its scheme, nor the token after
/// a `Bearer` elsewhere in the file.
#[test]
fn a_dry_run_shows_no_value_of_a_header_authorization() {
    let text = br#"{"headers": {"Authorization" : "Basic aW52ZW50ZWQ6a2V5"}, "a": {"authorization":"Bearer an.invented-key"}, "b": {"AUTHORIZATION":"an\"invented key"}, "c": {"Authorization":""}, "command": "curl -H 'X: Bearer invented'"}"#;
    assert_eq!(
        String::from_utf8(masked(text)).unwrap(),
        r#"{"headers": {"Authorization" : "Basic <key>"}, "a": {"authorization":"Bearer <key>"}, "b": {"AUTHORIZATION":"an\"invented <key>"}, "c": {"Authorization":""}, "command": "curl -H 'X: Bearer <key>'"}"#,
        "look at masked in crates/hive/src/setup/claude/mod.rs"
    );
    // A hook of the person's of the type http, with a header of the scheme Basic.
    let place = Place::new("setup-http-basic");
    let person = br#"{
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "http",
            "url": "http://127.0.0.1:9/invented",
            "headers": { "Authorization": "Basic aW52ZW50ZWQ6a2V5" }
          }
        ]
      }
    ]
  }
}
"#;
    std::fs::write(place.settings(), person).unwrap();
    let daemon = FakeDaemon::new();
    for more in [&["--dry-run"][..], &["--http", "--dry-run"]] {
        let (code, output, errors) = place.run_with(&named_words(&place, more), &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert!(output.contains("Basic <key>"), "{output}");
        assert!(!output.contains("aW52ZW50ZWQ6a2V5"), "{more:?}: {output}");
    }
    let (code, _, errors) = place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let (code, output, errors) = place.run_with(
        &named_words(&place, &["--undo", "--dry-run"]),
        &OsFiles,
        &daemon,
    );
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(output.contains("Basic <key>"), "{output}");
    assert!(!output.contains("aW52ZW50ZWQ6a2V5"), "{output}");
}

/// Setup writes a profile of the form again where the key that its hooks name is not the one that
/// the daemon gives, and not where only the bytes of the file differ, as after the harness wrote
/// it again in its own layout.
#[test]
fn setup_writes_again_a_profile_whose_key_differs_and_not_one_whose_bytes_alone_do() {
    let place = Place::new("setup-key-moved");
    let other = place.root.join("another profile");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let words = ["--config-dir", place.profile.to_str().unwrap(), "--http"];
    let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    // The harness writes the file again, in its own layout, with a value of the person's.
    let mut value: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    value["theme"] = serde_json::json!("dark");
    let laid_out = serde_json::to_vec(&value).unwrap();
    std::fs::write(place.settings(), &laid_out).unwrap();
    let words = ["--config-dir", other.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        !output.contains("written again"),
        "a file whose hooks name the port and the key of now is not written again: look at rewrite in crates/hive/src/setup/claude/mod.rs: {output}"
    );
    assert_eq!(read(&place.settings()), laid_out);
    // The daemon gives another key on the same port, as after its file was lost.
    *daemon.key.borrow_mut() = Some("another-invented-key-0000000000000000000000".to_owned());
    let third = place.root.join("a third profile");
    std::fs::create_dir_all(&third).unwrap();
    let words = ["--config-dir", third.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let line = output
        .lines()
        .find(|line| line.starts_with(&place.settings().display().to_string()))
        .unwrap_or_else(|| panic!("the profile is written again: {output}"));
    assert!(line.contains("with the key"), "{line}");
    assert!(!line.contains("turn the key"), "{line}");
    assert!(
        String::from_utf8(read(&place.settings()))
            .unwrap()
            .contains("Bearer another-invented-key-0000000000000000000000")
    );
}

/// Setup writes a profile of the form again where its hooks name the port and the key of now but
/// a point that a rule can close holds one of Hive's hooks of the type `http`, as a setup before
/// such points stayed the command wrote it, and then it holds the command there and is not written
/// again by the next setup.
#[test]
fn setup_writes_again_a_profile_of_an_older_setup_whose_closable_points_hold_http_hooks() {
    use hive_claude::hooks::point::HookPoint;

    let place = Place::new("setup-closable-http");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let words = ["--config-dir", place.profile.to_str().unwrap(), "--http"];
    let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let closable: BTreeSet<HookPoint> = HookPoint::READ
        .iter()
        .copied()
        .filter(|point| point.closable())
        .collect();
    assert!(!closable.is_empty());
    let set_up = read(&place.settings());
    assert_eq!(
        entries::http_closable(&set_up),
        Some(BTreeSet::new()),
        "setup of today writes no hook of the type http at a closable point"
    );
    // The layout of an older setup: Hive's hook of the type http at every point that a rule can
    // close, in the file and in the record, with the address and the key of now.
    let mut older: serde_json::Value = serde_json::from_slice(&set_up).unwrap();
    let http = older["hooks"]["PostToolUse"][0]["hooks"][0].clone();
    assert_eq!(http["type"], "http", "{http}");
    for point in &closable {
        for group in older["hooks"][point.name()].as_array_mut().unwrap() {
            for handler in group["hooks"].as_array_mut().unwrap() {
                if entries::is_hive_handler(handler) {
                    *handler = http.clone();
                }
            }
        }
    }
    let older = serde_json::to_vec_pretty(&older).unwrap();
    assert_eq!(entries::http_closable(&older), Some(closable));
    assert_eq!(entries::http_named(&older), entries::http_named(&set_up));
    std::fs::write(place.settings(), &older).unwrap();
    let record = record_folder(&place.home, &place.key());
    std::fs::write(record.join("after.json"), &older).unwrap();

    let other = place.root.join("another profile");
    std::fs::create_dir_all(&other).unwrap();
    let words = ["--config-dir", other.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let line = output
        .lines()
        .find(|line| line.starts_with(&place.settings().display().to_string()))
        .unwrap_or_else(|| {
            panic!(
                "the profile of an older setup is written again: look at rewrite in crates/hive/src/setup/claude/mod.rs: {output}"
            )
        });
    assert!(line.contains("written again as commands"), "{line}");
    assert!(!line.contains("turn the key"), "{line}");
    let rewritten = read(&place.settings());
    assert_eq!(
        entries::http_closable(&rewritten),
        Some(BTreeSet::new()),
        "the closable points hold the command"
    );
    assert_eq!(rewritten, set_up, "the file is as setup of today writes it");

    let third = place.root.join("a third profile");
    std::fs::create_dir_all(&third).unwrap();
    let words = ["--config-dir", third.to_str().unwrap(), "--http"];
    let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        !output.contains("written again"),
        "a profile written again is not written again by the next setup: {output}"
    );
    assert_eq!(read(&place.settings()), set_up);
}

/// The files of the system, but that the system refuses to put the rights of a file back.
struct Refusing;

impl Files for Refusing {
    fn read(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        OsFiles.read(path)
    }
    fn link(&self, path: &Path) -> std::io::Result<Option<PathBuf>> {
        OsFiles.link(path)
    }
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> std::io::Result<()> {
        OsFiles.create(path, bytes, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        OsFiles.rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.remove(path)
    }
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.folder(path)
    }
    fn remove_folder(&self, path: &Path) -> std::io::Result<()> {
        OsFiles.remove_folder(path)
    }
    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        OsFiles.resolve(folder)
    }
    fn is_file(&self, path: &Path) -> bool {
        OsFiles.is_file(path)
    }
    fn rights(&self, path: &Path) -> std::io::Result<Option<Rights>> {
        OsFiles.rights(path)
    }
    fn create_own(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        OsFiles.create_own(path, bytes)
    }
    fn put_rights(&self, _: &Path, _: &Rights) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "an invented refusal",
        ))
    }
    fn folders(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        OsFiles.folders(folder)
    }
    fn hold(&self, file: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
        OsFiles.hold(file)
    }
}

/// Where the system refuses the rights before setup, undo writes the file all the same, readable
/// by its owner alone, and says that they are not put back.
#[test]
fn undo_says_where_the_rights_before_are_not_put_back() {
    let place = Place::new("setup-http-refused");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let daemon = FakeDaemon::new();
    let (code, _, errors) = place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let (code, output, errors) =
        place.run_with(&named_words(&place, &["--undo"]), &Refusing, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(
        read(&place.settings()),
        SETTINGS,
        "undo gives the bytes before"
    );
    assert!(
        output.contains("are not put back (an invented refusal)"),
        "undo says that the rights are not put back: look at undo in crates/hive/src/setup/claude/mod.rs: {output}"
    );
    assert!(!output.contains("hands down"), "{output}");
    // The file keeps the rights that undo made it with, its owner's alone, which are never wider
    // than those found or those of setup.
    #[cfg(unix)]
    assert_eq!(
        mode_of(&place.settings()),
        Some(0o600),
        "look at write_whole_as in crates/hive/src/setup/claude/files.rs"
    );
    #[cfg(windows)]
    {
        let kept = crate::daemon::home::testing::acl::dacl_of(&place.settings());
        assert!(
            kept.protected && kept.others.is_empty(),
            "look at write_whole_as in crates/hive/src/setup/claude/files.rs: {kept:?}"
        );
    }
}

/// The owner, whether the DACL is protected, and the entries of the DACL in order, of the rights
/// of a file on Windows: what a test compares, and not the text, whose marks of control the system
/// works out again.
#[cfg(windows)]
fn entries_of(rights: Option<Rights>) -> (String, bool, Vec<String>) {
    let Some(Rights::Descriptor(text)) = rights else {
        panic!("the rights of a file on Windows are a descriptor: {rights:?}");
    };
    let dacl = text.find("D:").expect("the rights hold a DACL");
    let owner = text[..dacl].trim_start_matches("O:").to_owned();
    let rest = &text[dacl + 2..];
    let marks = &rest[..rest.find('(').unwrap_or(rest.len())];
    let mut entries: Vec<String> = rest[marks.len()..]
        .split_inclusive(')')
        .map(str::to_owned)
        .collect();
    entries.sort();
    (owner, marks.contains('P'), entries)
}

/// On Windows the settings file that holds the key admits no account but its owner and SYSTEM,
/// whatever its folder hands down, and undo gives back the owner and the DACL that it had: its own
/// entries, and where it was not protected, those that its folder hands down at the undo.
#[cfg(windows)]
#[test]
fn on_windows_the_form_http_holds_the_key_for_its_owner_alone_and_undo_puts_the_rights_back() {
    use crate::daemon::home::testing::acl;
    let place = Place::new("setup-http-dacl");
    // A profile in a folder that every user of the computer reads.
    let shared = place.root.join("shared profile");
    acl::read_by_every_user(&shared);
    let file = settings(&shared);
    std::fs::write(&file, SETTINGS).unwrap();
    assert!(
        !acl::dacl_of(&file).others.is_empty(),
        "the file takes the rights of its folder"
    );
    let inherited = OsFiles.rights(&file).unwrap();
    let daemon = FakeDaemon::new();
    let set_up = || {
        let words = ["--config-dir", shared.to_str().unwrap(), "--http"];
        let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    };
    let undo = || {
        let words = ["--config-dir", shared.to_str().unwrap(), "--undo"];
        let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert!(!output.contains("not put back"), "{output}");
        assert_eq!(read(&file), SETTINGS);
    };
    // What the folder hands down to a file made in it now.
    let handed_down = || {
        let fresh = shared.join("fresh.json");
        std::fs::write(&fresh, b"{}").unwrap();
        let rights = OsFiles.rights(&fresh).unwrap();
        std::fs::remove_file(&fresh).unwrap();
        entries_of(rights)
    };
    set_up();
    let written = acl::dacl_of(&file);
    assert!(
        written.protected
            && written.owned_by_the_user
            && written.names_the_owner
            && written.names_system
            && written.others.is_empty(),
        "the file that holds the key admits its owner and SYSTEM alone: look at create_own in crates/hive/src/setup/claude/files.rs: {written:?}"
    );
    undo();
    assert_eq!(
        entries_of(OsFiles.rights(&file).unwrap()),
        entries_of(inherited),
        "undo gives back the rights that the folder handed down"
    );

    // The folder hands down another entry after setup: the file takes it at the undo, as it
    // takes what its folder hands down.
    set_up();
    acl::set_dacl(
        &shared,
        &format!(
            "D:(A;OICI;FA;;;{})(A;OICI;GRGX;;;BU)(A;OICI;FR;;;AU)",
            acl::user_text()
        ),
    );
    undo();
    let now = entries_of(OsFiles.rights(&file).unwrap());
    assert!(
        now.2.iter().any(|entry| entry.ends_with(";;;AU)")),
        "the entry that the folder hands down since setup reaches the file: look at descriptor::put in crates/hive/src/setup/claude/files.rs: {now:?}"
    );
    assert_eq!(now, handed_down());

    // A file with an entry of its own, which its folder does not hand down, beside those that it
    // does. `SetFileSecurityW` protects a DACL that it sets, so the file takes it through the
    // calls of undo.
    let user = acl::user_text();
    OsFiles
        .put_rights(
            &file,
            &Rights::Descriptor(format!("O:{user}D:(A;;FA;;;{user})")),
        )
        .unwrap();
    // The entry as the system writes it: an account that has an alias of SDDL, such as the
    // built-in Administrator (`LA`), is named by the alias and not by its SID. The file belongs
    // to the account that runs the test, so its owner names that account the same way.
    let owner = entries_of(OsFiles.rights(&file).unwrap()).0;
    let mut expected = handed_down();
    expected.2.push(format!("(A;;FA;;;{owner})"));
    expected.2.sort();
    assert_eq!(entries_of(OsFiles.rights(&file).unwrap()), expected);
    set_up();
    undo();
    assert_eq!(
        entries_of(OsFiles.rights(&file).unwrap()),
        expected,
        "undo gives back the entry of the file's own and those that its folder hands down: look at undo in crates/hive/src/setup/claude/mod.rs"
    );

    // A file whose DACL is protected keeps it as it was, and takes nothing from its folder.
    acl::set_dacl(
        &file,
        &format!("D:P(A;;FA;;;{})(A;;FR;;;BU)", acl::user_text()),
    );
    let found = OsFiles.rights(&file).unwrap();
    set_up();
    assert_ne!(OsFiles.rights(&file).unwrap(), found);
    undo();
    assert_eq!(
        entries_of(OsFiles.rights(&file).unwrap()),
        entries_of(found),
        "undo gives back the protected DACL found"
    );
}

/// On Windows, where the owner that the record holds is one that the account may not give, undo
/// puts the DACL back all the same and says that the owner is not.
#[cfg(windows)]
#[test]
fn on_windows_undo_says_where_the_owner_is_not_put_back() {
    let place = Place::new("setup-http-owner");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let found = OsFiles.rights(&place.settings()).unwrap();
    let daemon = FakeDaemon::new();
    let (code, _, errors) = place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    // The record names SYSTEM as the owner before setup, as a file of another account would.
    let http = record_folder(&place.home, &place.key()).join("http.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&http).unwrap()).unwrap();
    let text = value["descriptor"].as_str().unwrap().to_owned();
    let dacl = &text[text.find("D:").unwrap()..];
    value["descriptor"] = serde_json::json!(format!("O:SY{dacl}"));
    std::fs::write(&http, serde_json::to_vec(&value).unwrap()).unwrap();
    let (code, output, errors) =
        place.run_with(&named_words(&place, &["--undo"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(read(&place.settings()), SETTINGS);
    let now = entries_of(OsFiles.rights(&place.settings()).unwrap());
    let found = entries_of(found);
    assert_eq!((now.1, &now.2), (found.1, &found.2), "the DACL is put back");
    if now.0 == "SY" {
        // An account that holds the right to give any owner, as a runner of CI may.
        assert!(!output.contains("not put back"), "{output}");
    } else {
        assert!(
            output.contains("the DACL is put back, and the owner is not"),
            "undo says that the owner is not put back: look at descriptor::put in crates/hive/src/setup/claude/files.rs: {output}"
        );
        assert!(
            !output.contains("keeps"),
            "undo says nothing of the DACL that is put back: {output}"
        );
        assert_eq!(now.0, found.0, "the file keeps the owner that undo gave it");
    }
}

/// A hook of another program that ends in the words of Hive's, in a file of the person's.
const OF_ANOTHER_PROGRAM: &[u8] = b"{\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"/opt/other/watcher --key an-invented-word hook claude-code\"}]}\n    ]\n  }\n}\n";

/// A hook of another program stays byte for byte through setup without a record, undo with the
/// record and undo without one. Each says where it stands, and shows nothing of its command.
#[test]
fn a_hook_of_another_program_stays_and_setup_and_undo_say_where() {
    let place = Place::new("setup-look-alike");
    let words = named_words(&place, &[]);
    let undo = named_words(&place, &["--undo"]);
    let hook = "/opt/other/watcher --key an-invented-word hook claude-code";
    let says = |output: &str, errors: &str| {
        assert!(
            output.contains(
                "hooks.Stop holds an entry that looks like Hive's and is of another program"
            ),
            "{output}{errors}"
        );
        assert!(!errors.contains("an-invented-word"), "{errors}");
    };
    std::fs::write(place.settings(), OF_ANOTHER_PROGRAM).unwrap();

    let (code, output, errors) = place.run(&undo, &OsFiles);
    assert_eq!(code, ExitCode::FAILURE, "nothing of Hive's stands there");
    assert!(errors.contains("nothing to undo"), "{errors}");
    says(&output, &errors);
    assert!(!output.contains("an-invented-word"), "{output}");
    assert_eq!(read(&place.settings()), OF_ANOTHER_PROGRAM);

    let (code, output, errors) = place.run(&words, &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    says(&output, &errors);
    assert!(!output.contains("an-invented-word"), "{output}");
    let set = read(&place.settings());
    assert!(String::from_utf8_lossy(&set).contains(hook));

    let (code, output, errors) = place.run(&undo, &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    says(&output, &errors);
    assert_eq!(read(&place.settings()), OF_ANOTHER_PROGRAM);

    // The same file as setup left it, with no record in the home.
    std::fs::write(place.settings(), &set).unwrap();
    let (_, output, errors) = place.run(&undo, &OsFiles);
    says(&output, &errors);
    assert!(output.contains("Hive's hooks are taken out"), "{output}");
    let undone: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
    let before: serde_json::Value = serde_json::from_slice(OF_ANOTHER_PROGRAM).unwrap();
    assert_eq!(undone["hooks"]["Stop"], before["hooks"]["Stop"]);
}

/// A binary of another name set the profile up: another binary finds its entries by the record of
/// the home, refuses to set them up twice, and undoes them.
#[test]
fn the_entries_of_a_binary_of_another_name_are_known_by_the_record() {
    let place = Place::new("setup-other-name");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let none = |_: &str| -> Option<OsString> { None };
    let run = |more: &[&str], binary: &str| {
        place.run_as(
            &named_words(&place, more),
            &OsFiles,
            &none,
            Path::new(binary),
            Some(&place.root),
        )
    };
    let (code, _, errors) = run(&[], "/opt/hive/hive-0.1");
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set = read(&place.settings());
    let (code, _, errors) = run(&[], BINARY);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("run setup with --undo first"), "{errors}");
    assert_eq!(read(&place.settings()), set);
    let (code, _, errors) = run(&["--undo"], BINARY);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(read(&place.settings()), SETTINGS);
}

/// Where the person put something before Hive's status line, undo changes nothing and keeps the
/// record, which holds the only copy of their own command. Once the line is as setup wrote it, undo
/// puts that command back.
#[test]
fn undo_keeps_the_record_while_a_line_of_the_person_wraps_hives() {
    let place = Place::new("setup-wrapped-line");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set = String::from_utf8(read(&place.settings())).unwrap();
    let wrapped = set.replacen(
        "\"/opt/hive/bin/hive statusline",
        "\"nice /opt/hive/bin/hive statusline",
        1,
    );
    assert_ne!(wrapped, set);
    std::fs::write(place.settings(), &wrapped).unwrap();
    let (code, output, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::FAILURE, "{output}");
    assert!(errors.contains("`statusLine` was changed"), "{errors}");
    assert!(!output.contains("taken out"), "{output}");
    assert_eq!(read(&place.settings()), wrapped.as_bytes());
    assert_eq!(
        chained(&OsFiles, &place.home, &place.key()).as_deref(),
        Some("bash ~/.claude/line.sh")
    );
    std::fs::write(place.settings(), &set).unwrap();
    let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(read(&place.settings()), SETTINGS);
}

/// A status line of another program that ends in Hive's words goes into the record, as any of the
/// person's does: setup names the command that it replaced, and does not say that it stays.
#[test]
fn setup_does_not_say_that_a_status_line_which_it_replaces_stays() {
    let place = Place::new("setup-like-line");
    let theirs = "{\"statusLine\": {\"type\": \"command\", \"command\": \"watcher statusline --profile fedcba9876543210\"}}";
    std::fs::write(place.settings(), theirs).unwrap();
    let (code, output, errors) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        output.contains("your own status line command was watcher"),
        "{output}"
    );
    assert!(!output.contains("stays as it is"), "{output}");
    let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(read(&place.settings()), theirs.as_bytes());
}

/// The person's own status line is in the record alone once setup ran. Where they took Hive's entries
/// out by hand, another setup says it before its own record takes the place of that one, whether the
/// file holds another line now or none; and where the file holds the same line again, it says nothing.
#[test]
fn setup_says_the_line_that_only_an_earlier_record_holds() {
    let mine = "bash ~/.claude/line.sh";
    for (now, says) in [
        ("{}", Some("the file holds none now")),
        (
            r#"{"statusLine": {"type": "command", "command": "another"}}"#,
            Some("the file holds another now"),
        ),
        (std::str::from_utf8(SETTINGS).unwrap(), None),
    ] {
        let place = Place::new("setup-kept-line");
        std::fs::write(place.settings(), SETTINGS).unwrap();
        let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        std::fs::write(place.settings(), now).unwrap();
        for more in [&["--dry-run"][..], &[]] {
            let (code, output, errors) = place.run(&named_words(&place, more), &OsFiles);
            assert_eq!(code, ExitCode::SUCCESS, "{errors}");
            let kept = format!("before an earlier setup was {mine}\n");
            assert_eq!(output.contains(&kept), says.is_some(), "{more:?}: {output}");
            assert!(says.is_none_or(|says| output.contains(says)), "{output}");
        }
        let (code, _, errors) = place.run(&named_words(&place, &["--undo"]), &OsFiles);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert_eq!(read(&place.settings()), now.as_bytes());
    }
}

/// Where undo does not put the person's own status line back, it says the line and the reason before
/// the record goes; where it puts it back, it says neither.
#[test]
fn undo_says_the_line_that_it_does_not_put_back() {
    for (line, says) in [
        (Some("another"), Some("another command stands there now")),
        (None, Some("is not there any more")),
        (Some("Hive's"), None),
    ] {
        let place = Place::new("setup-line-not-back");
        std::fs::write(place.settings(), SETTINGS).unwrap();
        let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let mut now: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
        match line {
            Some("another") => now["statusLine"]["command"] = serde_json::json!("another"),
            Some(_) => {}
            None => {
                now.as_object_mut().unwrap().remove("statusLine");
            }
        }
        std::fs::write(place.settings(), now.to_string()).unwrap();
        for more in [&["--undo", "--dry-run"][..], &["--undo"]] {
            let (code, output, errors) = place.run(&named_words(&place, more), &OsFiles);
            assert_eq!(code, ExitCode::SUCCESS, "{errors}");
            let own = "your own status line command before setup was bash ~/.claude/line.sh\n";
            assert_eq!(output.contains(own), says.is_some(), "{more:?}: {output}");
            assert!(says.is_none_or(|says| output.contains(says)), "{output}");
        }
    }
}

/// Setup writes a profile of the form over HTTP again where the key moved, and its record with it:
/// where Hive's status line is not there any more, it says the line that the record before held.
#[test]
fn a_profile_that_is_written_again_has_its_line_of_before_said() {
    for (another, says) in [
        (Some("another"), "the file holds another now"),
        (None, "the file holds none now"),
    ] {
        let place = Place::new("setup-line-again");
        std::fs::write(place.settings(), SETTINGS).unwrap();
        let daemon = FakeDaemon::new();
        let (code, _, errors) =
            place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        let mut now: serde_json::Value = serde_json::from_slice(&read(&place.settings())).unwrap();
        match another {
            Some(another) => now["statusLine"]["command"] = serde_json::json!(another),
            None => {
                now.as_object_mut().unwrap().remove("statusLine");
            }
        }
        std::fs::write(place.settings(), now.to_string()).unwrap();
        *daemon.key.borrow_mut() = Some("another-invented-key-0000000000000000000000".to_owned());
        let other = place.root.join("another profile");
        std::fs::create_dir_all(&other).unwrap();
        let words = ["--config-dir", other.to_str().unwrap(), "--http"];
        let (code, output, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert!(output.contains("written again with the key"), "{output}");
        let kept = "before an earlier setup was bash ~/.claude/line.sh\n";
        assert!(output.contains(kept) && output.contains(says), "{output}");
    }
}

/// The lock is taken once at a time, by whichever spelling of the profile it is asked for, leaves
/// nothing in the folder, and is free once it was let go.
#[test]
fn one_lock_at_a_time_is_held_over_a_profile_and_nothing_of_it_is_left() {
    let place = Place::new("setup-lock");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let link = place.root.join("link");
    link_folder(&place.profile, &link);
    let held = OsFiles
        .hold(&place.settings())
        .unwrap_or_else(|why| panic!("{why:?}"));
    for profile in [&place.profile, &link] {
        assert!(
            matches!(OsFiles.hold(&settings(profile)), Err(files::NotHeld::Other)),
            "{} is held",
            profile.display()
        );
    }
    drop(held);
    let names = || -> Vec<OsString> {
        let entries = std::fs::read_dir(&place.profile).unwrap();
        entries.map(|entry| entry.unwrap().file_name()).collect()
    };
    assert_eq!(names(), ["settings.json"]);
    drop(
        OsFiles
            .hold(&settings(&link))
            .unwrap_or_else(|why| panic!("{why:?}")),
    );
    assert_eq!(names(), ["settings.json"]);
}

/// The files of the system, whose lock over a profile answers as a test says, and whose waits take
/// no time.
struct Waiting<'a> {
    files: Watched<'a>,
    /// What the lock answers at its first looks: `true` where another holds it, `false` where the
    /// system refuses it. After them it is that of the system.
    answers: RefCell<VecDeque<bool>>,
    /// Where links lead at the first looks at one. After them they are those of the system.
    links: RefCell<VecDeque<Option<PathBuf>>>,
    waited: Cell<Duration>,
}

impl Waiting<'_> {
    fn new(answers: impl IntoIterator<Item = bool>) -> Self {
        Self {
            files: Watched::new(),
            answers: RefCell::new(answers.into_iter().collect()),
            links: RefCell::default(),
            waited: Cell::new(Duration::ZERO),
        }
    }
}

impl Files for Waiting<'_> {
    fn read(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        self.files.read(path)
    }
    fn link(&self, path: &Path) -> std::io::Result<Option<PathBuf>> {
        let link = self.links.borrow_mut().pop_front();
        link.map_or_else(|| self.files.link(path), Ok)
    }
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> std::io::Result<()> {
        self.files.create(path, bytes, like)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.files.rename(from, to)
    }
    fn remove(&self, path: &Path) -> std::io::Result<()> {
        self.files.remove(path)
    }
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        self.files.folder(path)
    }
    fn remove_folder(&self, path: &Path) -> std::io::Result<()> {
        self.files.remove_folder(path)
    }
    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        self.files.resolve(folder)
    }
    fn is_file(&self, path: &Path) -> bool {
        self.files.is_file(path)
    }
    fn rights(&self, path: &Path) -> std::io::Result<Option<Rights>> {
        self.files.rights(path)
    }
    fn create_own(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.files.create_own(path, bytes)
    }
    fn put_rights(&self, path: &Path, rights: &Rights) -> std::io::Result<()> {
        self.files.put_rights(path, rights)
    }
    fn folders(&self, folder: &Path) -> std::io::Result<Vec<String>> {
        self.files.folders(folder)
    }
    fn hold(&self, file: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
        match self.answers.borrow_mut().pop_front() {
            Some(true) => Err(files::NotHeld::Other),
            Some(false) => Err(files::NotHeld::Refused(std::io::Error::other(
                "an invented refusal",
            ))),
            None => self.files.hold(file),
        }
    }
    fn wait(&self, pause: Duration) {
        self.waited.set(self.waited.get() + pause);
    }
}

/// A command that finds the lock held waits ten seconds at most. Once the lock is let go it does
/// its work, and else it reads and writes nothing, ends with 1 and says that it can be run again. A
/// folder that refuses the lock is set up all the same, and the command says what is missing.
#[test]
fn a_command_waits_for_the_lock_and_goes_on_only_where_the_folder_takes_none() {
    let writes = |files: &Waiting<'_>| {
        let calls = files.files.calls();
        calls
            .into_iter()
            .filter(|(call, _)| !matches!(call, Call::Link | Call::Resolve | Call::IsFile))
            .count()
    };
    for more in [&[][..], &["--undo"], &["--http"]] {
        let place = Place::new("setup-waits");
        std::fs::write(place.settings(), SETTINGS).unwrap();
        if more == ["--undo"] {
            let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
            assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        }
        let before = read(&place.settings());
        let words = named_words(&place, more);

        let held = Waiting::new([true; 1000]);
        let (code, _, errors) = place.run(&words, &held);
        assert_eq!(code, ExitCode::FAILURE, "{more:?}");
        assert!(errors.contains("run the command again"), "{errors}");
        assert_eq!(held.waited.get(), Duration::from_secs(10), "{more:?}");
        assert_eq!(read(&place.settings()), before);
        if more != ["--http"] {
            assert_eq!(writes(&held), 0, "{more:?}: {:?}", held.files.calls());
        }

        let let_go = Waiting::new([true, true, false, true]);
        let (code, output, errors) = place.run(&words, &let_go);
        assert_eq!(code, ExitCode::SUCCESS, "{more:?}: {errors}");
        assert_eq!(let_go.waited.get(), Duration::from_millis(400));
        assert!(!output.contains("takes no lock"), "{output}");
        assert_ne!(read(&place.settings()), before);
    }
    let place = Place::new("setup-no-lock");
    let refused = Waiting::new([false; 1000]);
    let (code, output, errors) = place.run(&named_words(&place, &[]), &refused);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert!(
        output.contains("takes no lock (an invented refusal)")
            && output.contains("run one at a time"),
        "{output}"
    );
    assert!(place.settings().is_file());
}

/// A lock that the system refuses now and then is waited for: only refusals in a row say that the
/// folder takes none. A link that leads elsewhere once the lock is held is followed again.
#[test]
fn the_lock_is_of_the_file_that_the_settings_lead_to_under_it() {
    let place = Place::new("setup-lock-moves");
    let files = Waiting::new([false, false, false, false, true, false, false, false, false]);
    let mut output = Vec::new();
    let held = hold(&files, &place.settings(), &mut output).unwrap();
    assert!(held.is_some() && output.is_empty(), "{output:?}");
    drop(held);

    let [one, other] = ["one", "other"].map(|name| {
        let folder = place.root.join(name);
        std::fs::create_dir(&folder).unwrap();
        folder.join("settings.json")
    });
    let files = Waiting::new([]);
    files.links.borrow_mut().extend([
        Some(one.clone()),
        None,
        Some(other.clone()),
        None,
        Some(other.clone()),
        None,
    ]);
    let held = hold(&files, &place.settings(), &mut output).unwrap();
    let looks: Vec<_> = files.files.calls();
    assert_eq!(
        looks,
        [(Call::Hold, one.clone()), (Call::Hold, other.clone())]
    );
    assert!(OsFiles.hold(&one).is_ok(), "the first lock is let go");
    assert!(matches!(OsFiles.hold(&other), Err(files::NotHeld::Other)));
    drop(held);
}

/// A turn of the key holds the lock of every profile of the form, in one order whatever the order of
/// their records, before it asks the daemon for the new key. Without one of them nothing is turned.
#[test]
fn a_turn_of_the_key_takes_every_lock_before_the_key_is_turned() {
    let place = Place::new("setup-turn-locks");
    let daemon = FakeDaemon::new();
    let profiles = ["c", "a", "b"].map(|name| place.root.join(name));
    for profile in &profiles {
        std::fs::create_dir(profile).unwrap();
        let words = ["--config-dir", profile.to_str().unwrap(), "--http"];
        let (code, _, errors) = place.run_with(&words, &OsFiles, &daemon);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    }
    let asked = daemon.asked();
    let before = profiles.each_ref().map(|profile| read(&settings(profile)));
    let held = OsFiles
        .hold(&settings(&profiles[0]))
        .unwrap_or_else(|why| panic!("{why:?}"));
    let waits = Waiting::new([]);
    let (code, _, errors) = place.run_with(&["--turn-key"], &waits, &daemon);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(errors.contains("this one changed nothing"), "{errors}");
    assert_eq!(daemon.asked(), asked, "no key is turned");
    assert_eq!(
        profiles.each_ref().map(|profile| read(&settings(profile))),
        before
    );
    drop(held);

    let watched = Watched::new();
    let (code, _, errors) = place.run_with(&["--turn-key"], &watched, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_eq!(daemon.asked().len(), asked.len() + 1);
    let locked: Vec<PathBuf> = watched
        .calls()
        .into_iter()
        .filter(|(call, _)| *call == Call::Hold)
        .map(|(_, path)| path)
        .collect();
    let order = ["a", "b", "c"].map(|name| settings(&place.root.join(name)));
    assert_eq!(locked, order, "each lock once, in one order");
}

/// Undo under a home without a node waits for the lock as any other, and changes nothing without it.
#[test]
fn undo_without_a_node_takes_the_lock() {
    let place = Place::new("setup-lock-no-node");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let (code, _, errors) = place.run(&named_words(&place, &[]), &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set = read(&place.settings());
    let undo = |files: &dyn Files| {
        let cx = Context {
            home: &place.root.join("another-home"),
            files,
            env: &|_: &str| -> Option<OsString> { None },
            user: Some(&place.root),
            binary: Path::new(BINARY),
            node: None,
            system: System::here(),
            daemon: &FakeDaemon::new(),
        };
        let mut errors = Vec::new();
        let words = named_words(&place, &["--undo"]);
        let code = run(&words, &cx, &mut Vec::new(), &mut errors);
        (code, String::from_utf8(errors).unwrap())
    };
    let held = OsFiles
        .hold(&place.settings())
        .unwrap_or_else(|why| panic!("{why:?}"));
    let waits = Waiting::new([]);
    let (code, errors) = undo(&waits);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        errors.contains("another setup or undo is at work"),
        "{errors}"
    );
    assert_eq!(waits.waited.get(), Duration::from_secs(10));
    assert_eq!(read(&place.settings()), set);
    drop(held);
    let (code, errors) = undo(&OsFiles);
    assert_eq!(code, ExitCode::FAILURE, "that home holds no record");
    assert!(
        errors.contains("the status line is still Hive's"),
        "{errors}"
    );
    assert_ne!(read(&place.settings()), set, "the hooks are taken out");
}

/// A setup that writes another profile again, whose hooks name a port that the daemon left, takes
/// the lock of that profile for it, and leaves it as it is without the lock.
#[test]
fn a_profile_whose_port_moved_is_written_again_under_its_lock() {
    let place = Place::new("setup-lock-port");
    let daemon = FakeDaemon::new();
    let (code, _, errors) = place.run_with(&named_words(&place, &["--http"]), &OsFiles, &daemon);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    let set = read(&place.settings());
    daemon.listens.set(4318);
    let [one, two] = ["one", "two"].map(|name| {
        let folder = place.root.join(name);
        std::fs::create_dir(&folder).unwrap();
        folder
    });
    let set_up = |profile: &Path, files: &dyn Files| {
        let words = ["--config-dir", profile.to_str().unwrap(), "--http"];
        place.run_with(&words, files, &daemon)
    };
    let held = OsFiles
        .hold(&place.settings())
        .unwrap_or_else(|why| panic!("{why:?}"));
    let waits = Waiting::new([]);
    let (code, _, errors) = set_up(&one, &waits);
    assert_eq!(code, ExitCode::FAILURE);
    assert!(
        errors.contains(&place.settings().display().to_string())
            && errors.contains("another setup or undo is at work"),
        "{errors}"
    );
    assert_eq!(waits.waited.get(), Duration::from_secs(10));
    assert_eq!(read(&place.settings()), set);
    assert!(
        settings(&one).is_file(),
        "the profile that was named is set up"
    );
    drop(held);
    let (code, _, errors) = set_up(&two, &OsFiles);
    assert_eq!(code, ExitCode::SUCCESS, "{errors}");
    assert_ne!(read(&place.settings()), set, "written with the port of now");
}

/// Whole runs of the command over one profile at once, in many orders of their calls, over files in
/// memory: the person's status line stands at every moment in the settings, or in the record of the
/// home whose status line the settings hold.
mod at_once {
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

    use super::*;

    /// The person's status line of [`SETTINGS`].
    const LINE: &str = "bash ~/.claude/line.sh";
    /// The calls of a turn that lasts until its run ends.
    const ALL: usize = usize::MAX;
    /// The calls of a turn that kills its run where it stands.
    const KILL: usize = usize::MAX - 1;

    /// The files, by their path.
    type Texts = BTreeMap<PathBuf, Vec<u8>>;
    /// The turns of a play: which run, and how many calls it makes.
    type Turns = Vec<(usize, usize)>;

    /// One run of the command, under the first or the second home.
    #[derive(Clone, Copy, Debug)]
    enum Run {
        Set(usize),
        Undo(usize),
        Turn,
    }

    /// What two runs share.
    struct State {
        /// The place in `texts` of each file. A file that was renamed keeps its place, and so does
        /// one that is still being written when another renames it.
        disk: BTreeMap<PathBuf, usize>,
        texts: Vec<Vec<u8>>,
        /// Which run holds the lock over which file.
        locks: BTreeMap<PathBuf, usize>,
        turns: Turns,
        ended: [bool; 2],
        killed: [bool; 2],
        /// Which run waits for a lock.
        blocked: [bool; 2],
        steps: [usize; 2],
        /// The first moment at which the line stood nowhere, or the settings were no JSON.
        lost: Option<String>,
        log: Vec<String>,
    }

    struct World<'a> {
        place: &'a Place,
        homes: [PathBuf; 2],
        records: [PathBuf; 2],
        state: Mutex<State>,
        moved: Condvar,
    }

    impl World<'_> {
        fn state(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Whether the line stands where it can be found.
        fn stands(&self, state: &State) -> bool {
            let json = |path: &Path| -> Option<serde_json::Value> {
                serde_json::from_slice(&state.texts[*state.disk.get(path)?]).ok()
            };
            let Some(settings) = json(&self.place.settings()) else {
                return false;
            };
            let command = settings["statusLine"]["command"]
                .as_str()
                .unwrap_or_default();
            let record = &self.records[usize::from(command.contains("--home"))];
            command == LINE
                || (command.contains(" statusline --profile ")
                    && json(&record.join("record.json"))
                        .is_some_and(|record| record["chained"] == true)
                    && json(&record.join("chained.json")).is_some_and(|line| line == LINE))
        }
    }

    impl State {
        /// The run that makes the next call: that of the first turn which is not used up, and after
        /// the turns the first run that can.
        fn next(&mut self) -> Option<usize> {
            while let Some((run, left)) = self.turns.first().copied() {
                if left == KILL {
                    self.killed[run] = true;
                    self.end(run);
                } else if left > 0 && !self.ended[run] && !self.blocked[run] {
                    return Some(run);
                }
                self.turns.remove(0);
            }
            (0..2).find(|run| !self.ended[*run] && !self.blocked[*run])
        }

        /// Ends a run, and lets go of its lock, as the system does.
        fn end(&mut self, run: usize) {
            self.ended[run] = true;
            self.locks.retain(|_, holder| *holder != run);
            self.blocked = [false; 2];
        }
    }

    /// The files as one of the two runs has them: each call waits for the turn of its run.
    struct Hands<'a>(&'a World<'a>, usize);

    impl Hands<'_> {
        /// Does one call. A call that gives `None` waits for a lock, and is done again once a lock
        /// was let go.
        fn step<T>(
            &self,
            what: &str,
            path: &Path,
            mut call: impl FnMut(&mut State) -> Option<T>,
        ) -> T {
            let Self(world, me) = *self;
            let mut state = world.state();
            loop {
                let next = state.next();
                world.moved.notify_all();
                if state.killed[me] {
                    drop(state);
                    std::panic::resume_unwind(Box::new("killed"));
                }
                if next != Some(me) {
                    state = world
                        .moved
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                    continue;
                }
                let Some(done) = call(&mut state) else {
                    state.blocked[me] = true;
                    continue;
                };
                if let Some(turn) = state.turns.first_mut()
                    && turn.1 != ALL
                {
                    turn.1 -= 1;
                }
                state.steps[me] += 1;
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                state.log.push(format!("{me} {what} {name}"));
                if state.lost.is_none() && !world.stands(&state) {
                    state.lost = Some(state.log.join(", "));
                }
                return done;
            }
        }
    }

    struct Held<'a>(&'a Hands<'a>, PathBuf);

    impl files::Held for Held<'_> {}

    impl Drop for Held<'_> {
        fn drop(&mut self) {
            // The system lets go of the lock of a killed run ([`State::end`]).
            if !std::thread::panicking() {
                self.0.step("lets go", &self.1, |state| {
                    state.blocked = [false; 2];
                    state.locks.remove(&self.1)
                });
            }
        }
    }

    impl Files for Hands<'_> {
        fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
            self.step("reads", path, |state| {
                Some(Ok(state.disk.get(path).map(|at| state.texts[*at].clone())))
            })
        }
        fn link(&self, _: &Path) -> io::Result<Option<PathBuf>> {
            Ok(None)
        }
        fn create(&self, path: &Path, bytes: &[u8], _: Option<&Path>) -> io::Result<()> {
            let at = self.step("makes", path, |state| {
                if state.disk.contains_key(path) {
                    return Some(Err(io::Error::from(ErrorKind::AlreadyExists)));
                }
                state.texts.push(Vec::new());
                let at = state.texts.len() - 1;
                state.disk.insert(path.to_owned(), at);
                Some(Ok(at))
            })?;
            self.step("fills", path, |state| {
                state.texts[at] = bytes.to_vec();
                Some(Ok(()))
            })
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.step("renames to", to, |state| {
                let Some(at) = state.disk.remove(from) else {
                    return Some(Err(ErrorKind::NotFound.into()));
                };
                state.disk.insert(to.to_owned(), at);
                Some(Ok(()))
            })
        }
        fn remove(&self, path: &Path) -> io::Result<()> {
            self.step("removes", path, |state| {
                let gone = state.disk.remove(path);
                Some(gone.map(|_| ()).ok_or(ErrorKind::NotFound.into()))
            })
        }
        fn folder(&self, _: &Path) -> io::Result<()> {
            Ok(())
        }
        fn remove_folder(&self, _: &Path) -> io::Result<()> {
            Ok(())
        }
        fn resolve(&self, folder: &Path) -> Option<PathBuf> {
            Some(folder.to_owned())
        }
        fn is_file(&self, _: &Path) -> bool {
            false
        }
        fn rights(&self, _: &Path) -> io::Result<Option<Rights>> {
            Ok(None)
        }
        fn create_own(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            self.create(path, bytes, None)
        }
        fn put_rights(&self, _: &Path, _: &Rights) -> io::Result<()> {
            Ok(())
        }
        fn folders(&self, folder: &Path) -> io::Result<Vec<String>> {
            self.step("lists", folder, |state| {
                let names: BTreeSet<String> = state
                    .disk
                    .keys()
                    .filter_map(|path| path.strip_prefix(folder).ok()?.to_str())
                    .filter_map(|below| below.split_once(std::path::MAIN_SEPARATOR))
                    .map(|(name, _)| name.to_owned())
                    .collect();
                Some(Ok(names.into_iter().collect()))
            })
        }
        fn hold(&self, file: &Path) -> Result<Box<dyn files::Held + '_>, files::NotHeld> {
            self.step("holds", file, |state| {
                if state.locks.contains_key(file) {
                    return None;
                }
                state.locks.insert(file.to_owned(), self.1);
                Some(())
            });
            Ok(Box::new(Held(self, file.to_owned())))
        }
    }

    /// What a play left.
    struct Played {
        files: Texts,
        steps: [usize; 2],
        /// The calls until the line stood nowhere, where it did.
        lost: Option<String>,
    }

    /// Does the runs over these files, their calls in the order of `turns`. `http` gives the first
    /// run the form `http`.
    fn play(place: &Place, files: &Texts, runs: &[Run], http: bool, turns: Turns) -> Played {
        let homes = [place.home.clone(), place.root.join("second-home")];
        let world = World {
            place,
            records: [0, 1].map(|home: usize| {
                let folder = Folder::new(place.profile.to_str().unwrap()).unwrap();
                let spelled = Spelling::of(System::here(), &folder).folder().unwrap();
                record_folder(&homes[home], &entries::profile_key(node(), &spelled))
            }),
            homes,
            state: Mutex::new(State {
                disk: files.keys().cloned().zip(0..).collect(),
                texts: files.values().cloned().collect(),
                locks: BTreeMap::new(),
                turns,
                ended: [runs.is_empty(), runs.len() < 2],
                killed: [false; 2],
                blocked: [false; 2],
                steps: [0; 2],
                lost: None,
                log: Vec::new(),
            }),
            moved: Condvar::new(),
        };
        let one = |me: usize, run: Run| {
            let (home, mut words) = match run {
                Run::Set(home) => (home, named_words(place, &[])),
                Run::Undo(home) => (home, named_words(place, &["--undo"])),
                Run::Turn => (0, vec!["--turn-key"]),
            };
            if http {
                words.push("--http");
            }
            let daemon = FakeDaemon::new();
            // Each run gets a key of its own.
            *daemon.turns.borrow_mut() = u32::try_from(me).unwrap() * 10;
            let cx = Context {
                home: &world.homes[home],
                files: &Hands(&world, me),
                env: &|_| None,
                user: Some(&place.root),
                binary: Path::new(BINARY),
                node: Some(node()),
                system: System::here(),
                daemon: &daemon,
            };
            // A run that loses the race may end with 1. What counts is what stands.
            let _ = super::super::run(&words, &cx, &mut Vec::new(), &mut Vec::new());
        };
        std::thread::scope(|scope| {
            for (me, run) in runs.iter().enumerate() {
                let (world, one) = (&world, &one);
                scope.spawn(move || {
                    let done =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(me, *run)));
                    let mut state = world.state();
                    let killed = state.killed[me];
                    state.end(me);
                    world.moved.notify_all();
                    drop(state);
                    if let Err(why) = done
                        && !killed
                    {
                        std::panic::resume_unwind(why);
                    }
                });
            }
        });
        let state = world.state();
        Played {
            files: state
                .disk
                .iter()
                .map(|(path, at)| (path.clone(), state.texts[*at].clone()))
                .collect(),
            steps: state.steps,
            lost: state.lost.clone(),
        }
    }

    /// Plays every pair of runs that can meet at a profile in every order of their calls with three
    /// changes of turn, of which it takes each `stride`th, and each run killed after each of its
    /// calls beside one that comes then. It gives the count of the orders.
    fn play_all(stride: usize) -> usize {
        let place = Place::new("setup-at-once");
        let clean: Texts = [(place.settings(), SETTINGS.to_vec())].into();
        let alone = |files: &Texts, run: Run, http: bool| {
            let played = play(&place, files, &[run], http, Vec::new());
            assert_eq!(played.lost, None, "{run:?} alone");
            played
        };
        let set = alone(&clean, Run::Set(0), false).files;
        let http = alone(&clean, Run::Set(0), true).files;
        assert!(set != clean && http != clean && http != set);
        let mut plays: Vec<(&Texts, [Run; 2], Turns)> = Vec::new();
        for (before, runs) in [
            (&clean, [Run::Set(0), Run::Set(0)]),
            (&clean, [Run::Set(0), Run::Set(1)]),
            (&clean, [Run::Set(0), Run::Undo(0)]),
            (&set, [Run::Undo(0), Run::Set(0)]),
            (&set, [Run::Undo(0), Run::Set(1)]),
            (&set, [Run::Undo(0), Run::Undo(0)]),
            (&http, [Run::Turn, Run::Undo(0)]),
            (&http, [Run::Turn, Run::Turn]),
            (&http, [Run::Turn, Run::Set(0)]),
        ] {
            let [first, second] = runs.map(|run| alone(before, run, false).steps[0]);
            let mut orders = Vec::new();
            for one in 0..=first {
                for two in 1..=second {
                    for three in 1..=first {
                        orders.push(vec![(0, one), (1, two), (0, three), (1, ALL)]);
                    }
                }
            }
            let taken = orders.into_iter().step_by(stride);
            let killed = (0..=first).map(|calls| vec![(0, calls), (0, KILL)]);
            plays.extend(taken.chain(killed).map(|turns| (before, runs, turns)));
        }
        let at = AtomicUsize::new(0);
        let lost = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while let Some((before, runs, turns)) =
                        plays.get(at.fetch_add(1, Ordering::Relaxed))
                    {
                        let played = play(&place, before, runs, false, turns.clone());
                        if let Some(calls) = played.lost {
                            lost.lock().unwrap().push(format!("{runs:?}: {calls}"));
                        }
                    }
                });
            }
        });
        let mut lost = lost.into_inner().unwrap();
        lost.sort_by_key(String::len);
        assert!(
            lost.is_empty(),
            "in {} of {} orders the person's status line stood nowhere for a moment, the shortest {}: look at alone in crates/hive/src/setup/claude/mod.rs",
            lost.len(),
            plays.len(),
            lost[0]
        );
        plays.len()
    }

    #[test]
    fn two_runs_over_one_profile_never_lose_the_status_line_of_the_person() {
        assert!(play_all(23) > 1000);
    }

    #[test]
    #[ignore = "by hand, after a change to what the command writes: every order that the test beside it takes a part of"]
    fn two_runs_over_one_profile_in_every_order_never_lose_the_status_line_of_the_person() {
        println!("{} orders", play_all(1));
    }
}
