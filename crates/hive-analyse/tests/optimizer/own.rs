//! An accepted proposal for a file in no repository writes that file with the shown diff alone.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use hive_analyse::proposals::accept::{Offered, Refusal};
use hive_analyse::proposals::diff::Diff;
use hive_analyse::proposals::draft::{Draft, Edit};
use hive_analyse::proposals::own;
use hive_analyse::proposals::rails::Refused;
use hive_store::blobs::clean::Clean;
use hive_testkit::runner::home::Home;

use super::world::instructions;

const TEXT: &str = "One\r\nTwo\nThree\nFour\nFive\nSix\nSeven\nEight";

fn offer(folder: &Path, diff: &Diff) -> Result<Offered, Refusal> {
    own::offer(folder, diff, &Clean)
}

/// Accepts it, where the look before it said the same and wrote nothing.
fn accept(folder: &Path, diff: &Offered) -> Result<(), Refusal> {
    let whole = || fs::read(folder.join("AGENTS.md")).ok();
    let before = (names(folder), whole());
    let looked = own::look(folder, diff, &Clean);
    assert_eq!((names(folder), whole()), before, "the look wrote something");
    let accepted = own::accept(folder, diff, &Clean);
    assert_eq!(looked, accepted, "the look says something else");
    accepted
}

/// A folder of the person with the file, and the diff that takes `Two` away as it was offered.
fn own(word: &str) -> (Home, Offered) {
    let home = Home::new(word).expect("a folder");
    fs::write(home.folder().join("AGENTS.md"), TEXT).expect("the file");
    let draft = Draft::new(&instructions(1, TEXT), &[Edit::removes(1..2)]).expect("a draft");
    let diff = offer(home.folder(), draft.diff()).expect("it is offered");
    (home, diff)
}

fn text(folder: &Path) -> String {
    fs::read_to_string(folder.join("AGENTS.md")).expect("the file")
}

/// The names in a folder: a refusal leaves no file behind.
fn names(folder: &Path) -> Vec<String> {
    let names = fs::read_dir(folder).expect("the folder");
    let mut names: Vec<String> = names
        .map(|one| {
            one.expect("a name")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn the_file_gets_the_shown_diff_and_the_way_back_gives_it_again() {
    let (home, diff) = own("own-written");
    let before = names(home.folder());
    let shown = Offered::read(&diff.to_string()).expect("the diff is read again");
    assert_eq!(shown, diff);
    accept(home.folder(), &shown).expect("it is written");
    assert_eq!(text(home.folder()), TEXT.replace("Two\n", ""));
    assert_eq!(names(home.folder()), before);
    // As where the daemon was killed behind the write: there is nothing left to do, and nothing is written.
    assert_eq!(accept(home.folder(), &shown), Ok(()), "twice");
    assert_eq!(text(home.folder()), TEXT.replace("Two\n", ""));
    let mut other = shown.diff().reversed();
    if let Some(hashes) = &mut other.hashes {
        hashes.is = "0".repeat(64);
    }
    let other = Offered::read(&other.to_string()).expect("a diff");
    assert_eq!(accept(home.folder(), &other), Err(Refusal::NotTheDiff));
    assert_eq!(names(home.folder()), before);
    let back = shown.diff().reversed().to_string();
    let back = Offered::read(&back).expect("the way back is read");
    accept(home.folder(), &back).expect("the way back");
    assert_eq!(text(home.folder()), TEXT);
}

/// The last line stands outside the lines that the diff shows.
#[test]
fn a_file_that_changed_anywhere_since_is_refused() {
    let (home, diff) = own("own-changed");
    assert!(!diff.to_string().contains("Eight"), "{diff}");
    let changed = TEXT.replace("Eight", "Nine");
    fs::write(home.folder().join("AGENTS.md"), &changed).expect("the file");
    let before = names(home.folder());
    assert_eq!(accept(home.folder(), &diff), Err(Refusal::ChangedSince));
    assert_eq!(text(home.folder()), changed);
    assert_eq!(names(home.folder()), before);
}

#[test]
fn what_is_no_plain_file_of_the_folder_is_refused() {
    let (home, diff) = own("own-plain");
    let with = |path: &str| Diff {
        path: path.to_owned(),
        ..diff.diff().clone()
    };
    for path in ["../AGENTS.md", "/AGENTS.md", "C:/AGENTS.md", "", "."] {
        let answer = offer(home.folder(), &with(path));
        assert_eq!(answer, Err(Refusal::NoPlainFile), "{path}");
        assert_eq!(Offered::read(&with(path).to_string()), None, "{path}");
    }
    let accept = |path: &str| {
        let read = Offered::read(&with(path).to_string()).expect("a diff");
        accept(home.folder(), &read)
    };
    let gone = accept("OTHER.md");
    assert_eq!(gone, Err(Refusal::NotRead(ErrorKind::NotFound)));
    fs::create_dir(home.folder().join("folder")).expect("a folder");
    assert_eq!(accept("folder"), Err(Refusal::NoPlainFile));
    let never = Diff {
        hashes: None,
        ..diff.diff().clone()
    };
    assert_eq!(Offered::read(&never.to_string()), None);
    fs::write(home.folder().join("notes.md"), TEXT).expect("another file");
    assert_eq!(
        accept("notes.md"),
        Err(Refusal::Rail(Refused::NoInstructions))
    );
    #[cfg(unix)]
    {
        let link = home.folder().join("link.md");
        std::os::unix::fs::symlink(home.folder().join("AGENTS.md"), link).expect("a link");
        assert_eq!(accept("link.md"), Err(Refusal::NoPlainFile));
    }
    assert_eq!(text(home.folder()), TEXT);
}

/// A pin that the person set in the file is not known to the diff, and the rails see it all the same.
#[test]
fn a_diff_of_pinned_text_is_refused() {
    let (home, diff) = own("own-pinned");
    let pinned = TEXT.replace("Three", "Three <!-- hive:pin -->");
    fs::write(home.folder().join("AGENTS.md"), &pinned).expect("the file");
    let edit = Edit::removes(1..2);
    let free = Draft::new(
        &instructions(1, &pinned.replace("hive:pin", "nothing")),
        &[edit],
    );
    let shown = free.expect("a draft").diff().to_string();
    let forged = Diff::parse(&shown.replace("nothing", "hive:pin")).expect("a diff");
    let answer = offer(home.folder(), &forged);
    assert_eq!(answer, Err(Refusal::Rail(Refused::Pinned)));
    assert_eq!(accept(home.folder(), &diff), Err(Refusal::ChangedSince));
    assert_eq!(text(home.folder()), pinned);
}
