//! A vault that is away: its folder is a link, and what the link leads to is gone, as a drive that was taken out. Each
//! link is made in the folder of the test and leads into it. No value is in these tests but an invented one, which goes
//! into the encrypted file of the vault.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_core::event::secret::Delivery;
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use hive_vault::backends::Secret;
use hive_vault::deliver::GrantToken;
use hive_vault::vault::Add;

use super::gate::session;
use super::{everywhere, handle};
use crate::cli::code::Code;
use crate::cli::secrets::command::{System, run};
use crate::cli::words::Streams;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::parts::Part as _;
use crate::import::archive::preview;
use crate::vault::serve::{Opened, VaultPart};
use crate::vault::{By, Gone, NotOpened, Place, SETTINGS, folder, open, place, standing};

/// Makes a link at the second path that leads to the folder at the first, and says whether the system let the test.
type Links = fn(&Path, &Path) -> bool;

/// Each kind of link to a folder that the system has, by name.
pub(crate) const LINKS: &[(&str, Links)] = &[
    #[cfg(unix)]
    ("a link of the system", |target, link| {
        std::os::unix::fs::symlink(target, link).expect("the link is made");
        true
    }),
    #[cfg(windows)]
    ("a junction", |target, link| {
        // `mklink` reads a `/` as the start of a switch.
        let [target, link] = [target, link].map(|path| path.components().collect::<PathBuf>());
        let mut made = std::process::Command::new("cmd");
        made.args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target);
        let made = made.output().expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
        true
    }),
    #[cfg(windows)]
    ("a link of the system", |target, link| {
        /// `ERROR_PRIVILEGE_NOT_HELD`: a person makes such a link only as an administrator or in the mode for
        /// developers.
        const NOT_HELD: i32 = 1314;
        match std::os::windows::fs::symlink_dir(target, link) {
            Err(error) if error.raw_os_error() == Some(NOT_HELD) => false,
            made => made.map(|()| true).expect("the link is made"),
        }
    }),
];

/// Takes a link to a folder away, and nothing of what it leads to.
pub(crate) fn unlink(link: &Path) {
    let gone = if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    };
    gone.expect("the link goes");
}

/// A home whose vault holds one handle and one grant, and stands on a drive of the test.
struct Moved {
    home: Home,
    token: GrantToken,
    node: NodeId,
}

impl Moved {
    /// The home of a test, whose vault is moved onto the drive and to which `links` leads, or `None` where the system
    /// does not let the test make such a link.
    fn new(links: Links) -> Option<Self> {
        let home = Home::new("vault-away").expect("a home of the test");
        let at = Timestamp::from_unix_millis(7).expect("a time");
        let node = NodeId::new(at, [2; 10]);
        let ids = hive_store::ingest::Home {
            node,
            person: PersonId::new(at, [3; 10]),
            unfiled: ProjectId::new(at, [4; 10]),
        };
        crate::daemon::ids::write_ids(home.folder(), &ids).expect("the ids of the home");
        std::fs::write(home.folder().join(SETTINGS), "system = \"none\"\n").expect("vault.toml");
        let vault = open(home.folder(), By::Person).expect("the vault opens");
        let key = handle("acme/key");
        let add = Add {
            handle: key.clone(),
            backend: None,
            delivery: Some(Delivery::Helper),
            scope: everywhere(),
        };
        let value = Secret::new(b"planted-value-01".to_vec());
        vault.add(add, value).expect("the value is stored");
        let (_, token) = vault
            .grant(&session(node, 7), &[key])
            .expect("the grant is written")
            .after(|_| Ok::<(), ()>(()))
            .expect("the event is kept")
            .expect("a grant");
        let moved = Self { home, token, node };
        std::fs::create_dir(moved.drive()).expect("the drive");
        std::fs::rename(moved.link(), moved.drive().join("vault")).expect("the vault moves");
        links(&moved.drive().join("vault"), &moved.link()).then_some(moved)
    }

    fn link(&self) -> PathBuf {
        folder(self.home.folder())
    }

    fn drive(&self) -> PathBuf {
        self.home.folder().join("drive")
    }

    /// Takes the drive out.
    fn takes_out(&self) {
        std::fs::rename(self.drive(), self.home.folder().join("taken")).expect("the drive goes");
    }

    /// Does what the words of a vault that is away say: puts the drive back, and where the system opens no vault behind
    /// a link, the folder of the vault in the place of the link.
    fn helps(&self) {
        std::fs::rename(self.home.folder().join("taken"), self.drive()).expect("it is back");
        if !cfg!(windows) {
            unlink(&self.link());
            std::fs::rename(self.drive().join("vault"), self.link()).expect("the vault moves");
        }
    }

    /// Whether the token of the grant admits a use in the vault that `opened` holds.
    fn admits(&self, opened: &Opened) -> bool {
        let vault = opened.vault().expect("the vault opens").expect("a vault");
        assert_eq!(vault.node(), self.node);
        vault.admit(&self.token, &handle("acme/key")).is_ok()
    }
}

/// `hive secrets` with `words` in `home`: its code, its output and its errors.
fn command(home: &Path, words: &[&str]) -> (Code, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut streams = Streams {
        input: &mut std::io::empty(),
        output: &mut output,
        errors: &mut errors,
    };
    let code = run(words, &System { home }, &mut streams);
    let [output, errors] = [output, errors].map(|text| String::from_utf8(text).expect("text"));
    (code, output, errors)
}

/// Whoever opens a vault that is away reads that it is and what helps, an add makes none in its place, and no command
/// says that the vault holds nothing. It opens as before once the person did what the words say, and a home whose link
/// was taken away has no vault.
#[test]
fn a_vault_behind_a_link_that_leads_to_nothing_is_no_home_without_one() {
    for (kind, links) in LINKS {
        let Some(moved) = Moved::new(*links) else {
            continue;
        };
        let home = moved.home.folder();
        moved.takes_out();
        let before = std::fs::read_link(moved.link()).expect("a link");
        let says_it = |why: Option<NotOpened>, who: &str| {
            let why = why.map(|why| why.to_string()).unwrap_or_default();
            let whole = why.contains("is a link") && why.contains("remove the link");
            assert!(whole, "{kind}, {who}: {why:?}");
        };
        for by in [By::Person, By::Helper, By::Matcher, By::Book] {
            says_it(standing(home, by).err(), "standing");
        }
        says_it(open(home, By::Person).err(), "open");
        for word in ["list", "check"] {
            let words: &[&str] = if word == "list" { &[] } else { &[word] };
            let (code, output, errors) = command(home, words);
            assert_eq!(
                (code, output.as_str()),
                (Code::Failed, ""),
                "{kind}, {word}"
            );
            assert!(errors.contains("is a link"), "{kind}, {word}: {errors}");
        }
        assert_eq!(std::fs::read_link(moved.link()).expect("a link"), before);
        assert!(!moved.drive().exists(), "{kind}: nothing is made");

        moved.helps();
        let back = standing(home, By::Book)
            .expect("it opens")
            .expect("a vault");
        assert_eq!(back.records().expect("the book").len(), 1, "{kind}");

        if cfg!(windows) {
            unlink(&moved.link());
        } else {
            std::fs::remove_dir_all(moved.link()).expect("the vault goes");
        }
        assert!(standing(home, By::Book).is_ok_and(|vault| vault.is_none()));
    }
}

/// A daemon whose vault is away as it starts refuses each request with why, and serves the vault once it is back, with no
/// new start. The grants of a daemon before end as it opens the vault. One that is away for a time while the daemon
/// runs keeps the grants of this daemon.
#[test]
fn a_vault_that_was_away_as_the_daemon_started_opens_with_no_grant_of_a_daemon_before() {
    for (kind, links) in LINKS {
        for is_away_at_the_start in [true, false] {
            let Some(moved) = Moved::new(*links) else {
                continue;
            };
            if !cfg!(windows) {
                // No vault opens behind a link here, so the one of a daemon that runs stands in the home itself.
                moved.takes_out();
                moved.helps();
            }
            let away = || {
                if !cfg!(windows) {
                    std::fs::rename(moved.link(), moved.drive().join("vault")).expect("it moves");
                    links(&moved.drive().join("vault"), &moved.link());
                }
                moved.takes_out();
            };
            if is_away_at_the_start {
                away();
            }
            let opened = Opened::of(moved.home.folder());
            if !is_away_at_the_start {
                // This daemon gave a grant, as far as the vault can tell.
                let vault = open(moved.home.folder(), By::Person).expect("the vault opens");
                let key = handle("acme/key");
                assert!(
                    !moved.admits(&opened),
                    "{kind}: the grant of a daemon before"
                );
                let (_, token) = vault
                    .grant(&session(moved.node, 8), std::slice::from_ref(&key))
                    .expect("the grant is written")
                    .after(|_| Ok::<(), ()>(()))
                    .expect("the event is kept")
                    .expect("a grant");
                away();
                assert!(opened.vault().is_err_and(|why| why.contains("is a link")));
                moved.helps();
                let vault = opened.vault().expect("it opens").expect("a vault");
                assert!(vault.admit(&token, &key).is_ok(), "{kind}: its own grant");
                continue;
            }
            for _ in 0..2 {
                assert!(opened.vault().is_err_and(|why| why.contains("is a link")));
            }
            let (diagnostics, queue) = Diagnostics::new();
            let mut part = VaultPart::default();
            part.opens(moved.home.folder(), &diagnostics);
            part.stop();
            let said = queue.taken();
            let whole = said.contains("did not open") && said.contains("is a link");
            assert!(whole, "{kind}: the log of the daemon says {said:?}");
            moved.helps();
            assert!(
                !moved.admits(&opened),
                "{kind}: the grant of a daemon before"
            );
        }
    }
}

/// A home that is away itself, or behind a folder that is, has a vault for all that anybody can tell. It is told from a
/// home that was never made, each in words of its own, and nothing is made there.
#[test]
fn a_home_that_is_not_there_is_no_home_without_a_vault() {
    for (kind, links) in LINKS {
        let Some(moved) = Moved::new(*links) else {
            continue;
        };
        // The vault stands in the home itself again, and the home is reached over a link.
        unlink(&moved.link());
        std::fs::rename(moved.drive().join("vault"), moved.link()).expect("the vault moves");
        let outer = Home::new("vault-way").expect("a folder of the test");
        let (way, drive) = (outer.folder().join("way"), outer.folder().join("drive"));
        std::fs::create_dir(&drive).expect("the drive");
        let within = drive.join("home");
        std::fs::rename(moved.home.folder(), &within).expect("the home moves");
        for (named, target) in [(way.join("home"), &drive), (way.clone(), &within)] {
            assert!(links(target, &way), "{kind}: it was made before");
            let is_there = || standing(&named, By::Book).map(|vault| vault.is_some());
            assert_eq!(is_there(), Ok(true), "{kind}");
            let taken = outer.folder().join("taken");
            std::fs::rename(&drive, &taken).expect("the drive goes");
            for by in [By::Person, By::Helper, By::Matcher, By::Book] {
                assert_eq!(
                    standing(&named, by).err(),
                    Some(NotOpened::Away(Gone::Home))
                );
            }
            let made = open(&named, By::Person).err();
            assert_eq!(made, Some(NotOpened::Away(Gone::Home)), "{kind}");
            let (code, output, errors) = command(&named, &["check"]);
            assert_eq!((code, output.as_str()), (Code::Failed, ""), "{kind}");
            assert!(errors.contains("connect the drive"), "{kind}: {errors}");
            assert!(!drive.exists(), "{kind}: nothing is made");
            std::fs::rename(&taken, &drive).expect("the drive is back");
            assert_eq!(is_there(), Ok(true), "{kind}");
            unlink(&way);
        }
        std::fs::rename(&within, moved.home.folder()).expect("the home is back");

        let never = outer.folder().join("never").join("home");
        let why = standing(&never, By::Book).err();
        assert_eq!(why, Some(NotOpened::Away(Gone::NoHome)));
        let why = why.map(|why| why.to_string()).unwrap_or_default();
        assert!(why.contains("hive daemon start"), "{why}");
        assert_eq!(
            open(&never, By::Person).err(),
            Some(NotOpened::Away(Gone::NoHome))
        );
        assert!(!outer.folder().join("never").exists(), "nothing is made");
    }
}

/// A home that was never made is told as one also where its path is relative, and the preview of an archive shows
/// nothing in it, since nobody can tell what to look for.
#[test]
fn a_home_that_was_never_made_is_told_by_a_relative_path_and_by_a_preview() {
    let never = Path::new("a-home-that-nobody-made");
    let what = place(never).expect("it says");
    assert_eq!(what, Place::Away(Gone::NoHome));
    let archive = Home::new("vault-preview").expect("a folder of the test");
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let ended = preview::run(
        never,
        &[],
        "handoffs",
        archive.folder(),
        &mut output,
        &mut errors,
    );
    assert_eq!(ended, ExitCode::FAILURE);
    let errors = String::from_utf8(errors).expect("text");
    let whole = output.is_empty() && errors.contains("no home of Hive stands there");
    assert!(whole, "{errors}");
}

/// What the system refuses to say, and a file in the place of the home or of the folder, is an error and never a home
/// without a vault.
#[test]
fn what_cannot_be_asked_for_is_no_home_without_a_vault() {
    let home = Home::new("vault-unasked").expect("a home of the test");
    let is_unasked = |home: &Path, what: &str| {
        assert!(place(home).is_err(), "{what}: {:?}", place(home));
        let why = standing(home, By::Book).err();
        assert!(matches!(why, Some(NotOpened::Home(_))), "{what}: {why:?}");
    };
    let file = home.folder().join("file");
    std::fs::write(&file, "").expect("a file");
    is_unasked(&file, "a file for a home");
    std::fs::rename(&file, folder(home.folder())).expect("the file moves");
    is_unasked(home.folder(), "a file for the folder of a vault");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |bits| {
            let mode = std::fs::Permissions::from_mode(bits);
            std::fs::set_permissions(home.folder(), mode).expect("the mode of the home");
        };
        mode(0o000);
        // The system lets the user root look at everything.
        let is_shut = std::fs::read_dir(home.folder()).is_err();
        let found = place(home.folder());
        mode(0o700);
        let kind = found.err().map(|error| error.kind());
        if is_shut {
            assert_eq!(kind, Some(std::io::ErrorKind::PermissionDenied));
        }
    }
}

/// The one rule: nothing, a folder and a link that leads to one are told from a link that leads to nothing.
#[test]
fn what_stands_in_the_place_of_a_vault_is_told_apart() {
    for (kind, links) in LINKS {
        let home = Home::new("vault-place").expect("a home of the test");
        let (link, target) = (folder(home.folder()), home.folder().join("target"));
        let is = |what: Place| assert_eq!(place(home.folder()).expect("it says"), what, "{kind}");
        is(Place::Nothing);
        std::fs::create_dir(&link).expect("a folder");
        is(Place::Folder);
        std::fs::remove_dir(&link).expect("the folder goes");
        std::fs::create_dir(&target).expect("a folder");
        if !links(&target, &link) {
            continue;
        }
        is(Place::Folder);
        std::fs::remove_dir(&target).expect("the target goes");
        is(Place::Away(Gone::Vault));
        unlink(&link);
        is(Place::Nothing);
    }
}
