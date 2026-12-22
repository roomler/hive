//! A default browser that is a snap, on Linux, and the page that it can read.
//!
//! A snap may not read a hidden folder of the user's home folder, so it shows no page of `~/.hive`
//! ("Access to the file was denied"), and Ubuntu ships Firefox as a snap, as it does Chromium. A
//! snap reads its own folder, `~/snap/<snap>/common`. So where the default browser is a snap that
//! has such a folder, the page is written there, as [`PAGE_FILE`], with the same rights and in the
//! same way as in the home. Every other browser is given the file in the home.
//!
//! - **Which browser it is.** `xdg-settings get default-web-browser` names its desktop file, and
//!   snapd names the desktop file of a snap `<snap>_<app>.desktop`, or `<snap>+<key>_<app>.desktop`
//!   for a snap that is installed a second time under a key ([`snap_of`]). Where there is no
//!   `xdg-settings`, where it fails, and where it does not end within [`ASK_MOST`], the browser is
//!   taken for no snap.
//! - **A snap without a folder.** snapd makes the folder at the first start of the snap. Before
//!   that, the page is written into the home, the browser is started on it, which makes the folder,
//!   and the command takes the page away and says to run `hive open` again. A desktop file of another program that is named
//!   as one of a snap ends here as well, and its browser reads the page in the home.
//! - **The end of the page.** The folder is not Hive's, so the page goes once its code is dead. The
//!   command does not wait for that: it starts this program again as `hive open`
//!   [`TAKE_AWAY`]` <snap>`, which waits as long as a code lives and removes the page where it is
//!   still the one that it found ([`take_away`]). No code stands in its arguments. Where that
//!   process does not start, or is ended first, the page holds a dead code until the next
//!   `hive open` takes its place, or undo removes it ([`pages`]).
//!
//! A browser of a flatpak has a desktop file with no `_` as snapd writes it, and is given the file
//! in the home: `flatpak run --file-forwarding`, which its desktop file names, hands it that one
//! file through the portal of documents, in whatever folder it lies.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive_api::contract::door::CODE_LIFETIME_MS;

/// The file of the page in the folder of a snap. The folder is another program's, so the name says
/// whose the file is.
pub const PAGE_FILE: &str = "hive-open.html";

/// The hidden word of `hive open` that takes the page of a snap away (the module doc).
pub const TAKE_AWAY: &str = "--take-away";

/// The program that names the default browser.
const SETTINGS_PROGRAM: &str = "xdg-settings";

/// The most that the command waits for the name of the default browser, by the timeout of a
/// channel. `xdg-settings` reads a few files and ends well within it.
pub const ASK_MOST: Duration = Duration::from_secs(5);

/// A snap, by the name of its folder under `~/snap`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Snap {
    /// `<snap>`, or `<snap>_<key>` for one that is installed under a key.
    name: String,
}

impl Snap {
    /// The snap named `name`, where that is a name that snapd gives a folder.
    pub fn named(name: &str) -> Option<Self> {
        let (snap, key) = name
            .split_once('_')
            .map_or((name, None), |(snap, key)| (snap, Some(key)));
        let plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
        let named = !snap.is_empty() && snap.bytes().all(|byte| plain(byte) || byte == b'-');
        let keyed = key.is_none_or(|key| !key.is_empty() && key.bytes().all(plain));
        (named && keyed).then(|| Self {
            name: name.to_owned(),
        })
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The folder that the snap reads in every one of its revisions, under the user's folder.
    pub fn folder(&self, user: &Path) -> PathBuf {
        user.join("snap").join(&self.name).join("common")
    }
}

/// The snap whose desktop file is named `desktop`, as `firefox_firefox.desktop`: `None` for the
/// name of any other desktop file (the module doc).
pub fn snap_of(desktop: &str) -> Option<Snap> {
    let (snap, app) = desktop.trim().strip_suffix(".desktop")?.split_once('_')?;
    // A `_` in the name of the snap would be another program's: snapd writes a key after a `+`.
    (!app.is_empty())
        .then(|| Snap::named(&snap.replacen('+', "_", 1)))
        .flatten()
}

/// The command that names the default browser of the user.
pub fn settings() -> Command {
    let mut command = Command::new(SETTINGS_PROGRAM);
    command.args(["get", "default-web-browser"]);
    command
}

/// The snap that `settings` names as the default browser ([`settings`]): `None` where it names
/// another browser or none, does not start, fails, or does not end within `most`.
pub fn default_browser(mut settings: Command, most: Duration) -> Option<Snap> {
    let child = settings
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (sends, said) = mpsc::channel();
    thread::Builder::new()
        .name("hive-open-settings".to_owned())
        .spawn(move || {
            let _ = sends.send(child.wait_with_output());
        })
        .ok()?;
    let output = said.recv_timeout(most).ok()?.ok()?;
    output
        .status
        .success()
        .then(|| snap_of(&String::from_utf8_lossy(&output.stdout)))
        .flatten()
}

/// Whether `folder` is a folder itself, and no link to one, which a snap could not follow.
pub fn is_folder(folder: &Path) -> bool {
    fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir())
}

/// Whether `file` is a file itself, and no link.
fn is_file(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|found| found.is_file())
}

/// Starts this program again to take the page of `snap` away once its code is dead (the module
/// doc), in a group of its own, so that the end of the terminal does not end it. It is not waited
/// for.
pub fn start_take_away(snap: &Snap) -> io::Result<()> {
    let mut command = Command::new(std::env::current_exe()?);
    command
        .args(["open", TAKE_AWAY, snap.name()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().map(drop)
}

/// Waits with `pause` as long as a code lives, and removes the page of `snap` under `user` where it
/// is then still the one that was there before the wait: a later `hive open` wrote another, whose
/// code lives, and its own process takes that away.
pub fn take_away(user: &Path, snap: &Snap, pause: &dyn Fn(Duration)) -> io::Result<()> {
    let page = snap.folder(user).join(PAGE_FILE);
    if !is_file(&page) {
        return Ok(());
    }
    let found = fs::read(&page)?;
    pause(Duration::from_millis(CODE_LIFETIME_MS));
    if is_file(&page) && fs::read(&page)? == found {
        return removed(&page);
    }
    Ok(())
}

/// Removes `page`, where it is there.
fn removed(page: &Path) -> io::Result<()> {
    match fs::remove_file(page) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Each page that `hive open` left in the folder of a snap under the user's folder `user`: for
/// undo, which removes them. The default browser may have changed since, so every snap is looked at.
pub fn pages(user: &Path) -> Vec<PathBuf> {
    let Ok(snaps) = fs::read_dir(user.join("snap")) else {
        return Vec::new();
    };
    let mut pages: Vec<PathBuf> = snaps
        .flatten()
        .filter_map(|entry| Snap::named(entry.file_name().to_str()?))
        .map(|snap| snap.folder(user).join(PAGE_FILE))
        .filter(|page| is_file(page))
        .collect();
    pages.sort();
    pages
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use hive_testkit::runner::home::Home;

    use super::*;

    /// The most that a test waits for a program of its own.
    const MOST: Duration = Duration::from_secs(30);

    /// The snap that the tests name.
    fn firefox() -> Snap {
        Snap::named("firefox").expect("a name of a snap")
    }

    #[test]
    fn a_desktop_file_of_a_snap_names_its_folder_and_every_other_names_none() {
        let name = |desktop: &str| snap_of(desktop).map(|snap| snap.name().to_owned());
        assert_eq!(
            name("firefox_firefox.desktop\n").as_deref(),
            Some("firefox")
        );
        assert_eq!(
            name("chromium_chromium.desktop").as_deref(),
            Some("chromium")
        );
        assert_eq!(
            name("a-browser_app_two.desktop").as_deref(),
            Some("a-browser")
        );
        assert_eq!(
            name("firefox+work_firefox.desktop").as_deref(),
            Some("firefox_work"),
            "a snap under a key has the folder <snap>_<key>"
        );
        for other in [
            "",
            "firefox.desktop",
            "google-chrome.desktop",
            "org.mozilla.firefox.desktop",
            "org.example.a_browser.desktop",
            "firefox_firefox",
            "_firefox.desktop",
            "firefox_.desktop",
            "Firefox_firefox.desktop",
            ".._x.desktop",
            "a/b_x.desktop",
            "a+_x.desktop",
        ] {
            assert_eq!(name(other), None, "{other:?} is no desktop file of a snap");
        }
        let user = Path::new("user");
        assert_eq!(
            firefox().folder(user),
            user.join("snap").join("firefox").join("common")
        );
    }

    #[test]
    fn a_system_without_xdg_settings_has_no_snap_for_its_browser() {
        let test = Home::new("open-no-settings").expect("a folder of the test");
        let missing = Command::new(test.folder().join("no-such-xdg-settings"));
        assert_eq!(default_browser(missing, MOST), None);
        let settings = settings();
        assert_eq!(settings.get_program(), "xdg-settings");
        assert_eq!(
            settings.get_args().collect::<Vec<_>>(),
            ["get", "default-web-browser"]
        );
    }

    /// An invented `xdg-settings` that prints `says` and ends with `code`: a script that the shell
    /// of the system reads.
    #[cfg(unix)]
    fn invented(test: &Home, says: &str, code: u8) -> Command {
        let script = test.folder().join("xdg-settings");
        fs::write(&script, format!("echo '{says}'\nexit {code}\n")).expect("the script is written");
        let mut command = Command::new("sh");
        command.arg(script);
        command
    }

    /// The snap that an invented `xdg-settings` names, one that names another browser or none, and
    /// one that fails: a script of the shell, which Windows has none of.
    #[cfg(unix)]
    #[test]
    fn the_browser_that_xdg_settings_names_is_read() {
        let test = Home::new("open-settings").expect("a folder of the test");
        let asked = |says, code| default_browser(invented(&test, says, code), MOST);
        assert_eq!(asked("firefox_firefox.desktop", 0), Some(firefox()));
        assert_eq!(asked("firefox.desktop", 0), None, "a browser that is none");
        assert_eq!(asked("", 0), None, "no browser is set");
        assert_eq!(
            asked("firefox_firefox.desktop", 2),
            None,
            "an xdg-settings that failed names none"
        );
    }

    #[test]
    fn the_page_goes_once_its_code_is_dead_and_a_later_page_stays() {
        let test = Home::new("open-take-away").expect("a folder of the test");
        let user = test.folder();
        let folder = firefox().folder(user);
        let page = folder.join(PAGE_FILE);
        take_away(user, &firefox(), &|_| panic!("no page, no wait")).expect("no page is there");
        fs::create_dir_all(&folder).expect("the folder of the snap");
        fs::write(&page, "one").expect("a page");
        fs::write(folder.join("other"), "kept").expect("a file of the snap");
        let waited = Cell::new(Duration::ZERO);
        take_away(user, &firefox(), &|wait| {
            assert!(page.is_file(), "the page stays while its code lives");
            waited.set(waited.get() + wait);
        })
        .expect("the page goes");
        assert_eq!(waited.get(), Duration::from_millis(CODE_LIFETIME_MS));
        assert!(!page.exists(), "the page is gone");
        fs::write(&page, "one").expect("a page");
        take_away(user, &firefox(), &|_| {
            fs::write(&page, "two").expect("a later page takes its place");
        })
        .expect("the later page stays");
        assert_eq!(fs::read_to_string(&page).expect("it reads"), "two");
        assert_eq!(pages(user), [page], "undo finds the page that is left");
        assert_eq!(
            fs::read_to_string(folder.join("other")).expect("it reads"),
            "kept"
        );
    }

    #[test]
    fn undo_finds_the_page_of_every_snap() {
        let test = Home::new("open-pages").expect("a folder of the test");
        let user = test.folder();
        assert!(pages(user).is_empty(), "a user without a snap");
        let mut left = Vec::new();
        for (name, page) in [("chromium", true), ("firefox", true), ("notes", false)] {
            let folder = Snap::named(name).expect("a name").folder(user);
            fs::create_dir_all(&folder).expect("the folder of a snap");
            if page {
                fs::write(folder.join(PAGE_FILE), "page").expect("a page");
                left.push(folder.join(PAGE_FILE));
            }
        }
        assert_eq!(pages(user), left);
    }
}
