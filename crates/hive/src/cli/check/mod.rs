//! `hive check`: loads the definitions of the home and of a repository, and says what is wrong
//! with them, without the daemon and without the database.
//!
//! `hive check [--json] [<folder>...]` loads the home and, for each folder named, the repository
//! that holds it. A folder named that is none, or that no repository holds, is said on the standard
//! error, and the command ends with 2 and checks nothing. A folder named through a link that a
//! repository holds is checked where the system leads, and the link is said there too: the daemon
//! does not follow it to a checkout that it knows (`hive_registry::file::Whose`). Where no folder
//! is named, it loads the home, and the repository that holds the current folder where there is
//! one. The command is given the person's folder, in which it names the default home, and that
//! folder is no repository's checkout, whatever home the command uses: the search for the checkout
//! passes over it (`repository_of`). Nor is the folder whose `.hive` is the home, since the home is
//! no project. The report goes to the standard output, as text or, with `--json`, as one line of
//! JSON (`hive_registry::check`). No line that the command prints holds a control character, a
//! format character or a separator of lines: each is written as its escape
//! (`hive_registry::problem`). A file is shown relative to the current folder where it lies below
//! it. A project file without an id, and an account of the accounts file without one, is given a
//! fresh id to write, drawn from the clock and the entropy of the system. The code is 0 where the
//! check holds, 1 where it does not, and 2 where the words are wrong or a folder named is wrong.
//! Block B15 brings the parser of the command line, and this module reads its words itself until
//! then.
//!
//! The command reads files and writes none: the registry's `Files` has no write, and the command
//! opens neither the database nor the daemon's files.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_core::clock::draw;
use hive_core::id::ProjectId;
use hive_registry::check::Report;
use hive_registry::file::{Disk, Files, LinkOf, Reached, Root, Standing, Whose, repository_of};
use hive_registry::problem::printable;
use hive_registry::registry::load;

use crate::daemon::sources::{SystemClock, SystemEntropy};

/// What the command prints where it does not know its words.
pub const USAGE: &str = "usage: hive check [--json] [<folder>...]\n";

/// Runs `hive check` in the home `home`, for the person whose folder is `person`, with the words
/// after `check`, from the folder `here`. The person's folder is the one in which the command
/// names the default home, read where it names it.
pub fn run(
    home: &Path,
    person: Option<&Path>,
    words: &[&str],
    here: Option<&Path>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let mut fresh = || {
        draw(&SystemClock, &SystemEntropy)
            .ok()
            // Every id type makes the one UUID of a draw, so the text is an account's id as well.
            .map(|made| made.id(ProjectId::new).to_string())
    };
    check(home, person, words, here, &Disk, &mut fresh, output, errors)
}

/// What the words of the command ask for.
#[derive(Debug, PartialEq, Eq)]
struct Asked<'a> {
    /// Whether the report is JSON.
    json: bool,
    /// The folders named.
    folders: Vec<&'a str>,
}

/// Reads the words after `check`, or `None` where they are wrong: `--json` at most once, and no
/// other word that starts with `-`.
fn asked<'a>(words: &[&'a str]) -> Option<Asked<'a>> {
    let mut json = false;
    let mut folders = Vec::new();
    for word in words {
        match *word {
            "--json" if !json => json = true,
            word if word.starts_with('-') || word.is_empty() => return None,
            word => folders.push(word),
        }
    }
    Some(Asked { json, folders })
}

/// Runs the command over the files given, with ids drawn by `fresh`.
#[expect(
    clippy::too_many_arguments,
    reason = "the inputs of the command, each of which a test gives of its own"
)]
fn check(
    home: &Path,
    person: Option<&Path>,
    words: &[&str],
    here: Option<&Path>,
    files: &dyn Files,
    fresh: &mut dyn FnMut() -> Option<String>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let Some(asked) = asked(words) else {
        let _ = errors.write_all(USAGE.as_bytes());
        return ExitCode::from(2);
    };
    let mut roots = vec![Root::Home(home.to_owned())];
    let whose = Whose::at_home(home, person.map(Path::to_owned));
    if asked.folders.is_empty() {
        // The current folder adds its repository where there is one, and nothing where not.
        if let Some(here) = here
            && let Ok(checkout) = checkout_of(files, here, home, person)
        {
            say_of_a_link(&whose, files, &checkout, errors);
            roots.push(Root::Repository(checkout));
        }
    } else {
        let mut wrong = false;
        for word in &asked.folders {
            let folder = match here {
                Some(here) => here.join(word),
                None => PathBuf::from(word),
            };
            let said = match checkout_of(files, &folder, home, person) {
                Ok(checkout) => {
                    say_of_a_link(&whose, files, &checkout, errors);
                    roots.push(Root::Repository(checkout));
                    continue;
                }
                Err(Missing::Folder) => "is no folder",
                Err(Missing::Repository) => {
                    "lies in no repository, since no folder above it that may be a checkout holds `.hive/project.toml`"
                }
            };
            wrong = true;
            let _ = writeln!(errors, "hive check: {} {said}", printable(word));
        }
        if wrong {
            return ExitCode::from(2);
        }
    }
    let snapshot = load(&hive_registry::kinds::every(), &roots, files);
    let mut report = Report::of(&snapshot);
    report.suggest_ids(fresh);
    if let Some(here) = here {
        for problem in &mut report.problems {
            if let Ok(below) = Path::new(&problem.file).strip_prefix(here) {
                problem.file = below.display().to_string();
            }
        }
    }
    let shown = if asked.json {
        let mut json = report.json();
        json.push('\n');
        json
    } else {
        report.text()
    };
    let _ = output.write_all(shown.as_bytes());
    if report.holds() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Says of the checkout that was found, as it is spelt by the words, whether a link of a repository
/// is on the way to it.
fn say_of_a_link(whose: &Whose, files: &dyn Files, folder: &Path, errors: &mut dyn Write) {
    let Reached::Linked(LinkOf { link, repository }) = whose.checkout_at(files, folder) else {
        return;
    };
    let _ = writeln!(
        errors,
        "hive check: {} is a link that the repository {} holds. A checkout that the daemon knows by a path through it is read no more while the link is there",
        printable(&link.display().to_string()),
        printable(&repository.display().to_string())
    );
}

/// Why a folder named gives no checkout.
#[derive(Debug, PartialEq, Eq)]
enum Missing {
    /// The folder is none: nothing stands there, or a file does.
    Folder,
    /// No repository holds the folder.
    Repository,
}

/// The checkout of the repository that holds a folder, spelt as the folder was given. The search
/// goes up from the canonical folder, so that a `..` or a link in the words leads where the
/// system leads, and the checkout it finds is spelt as the nearest folder of the words above the
/// folder named whose canonical path it is, or by its canonical path where none is. Two folders
/// of one checkout give one root, which the load keeps once. The folder is asked what
/// stands there and nothing is listed, and the search follows no link of a repository
/// (`repository_of`), so nothing is asked of a place that a link in a checkout names. The search
/// is given the home, `home`, and the person's folder, `person`, so that neither the person's
/// folder nor the folder whose `.hive` is the home is a checkout.
fn checkout_of(
    files: &dyn Files,
    folder: &Path,
    home: &Path,
    person: Option<&Path>,
) -> Result<PathBuf, Missing> {
    let canonical = files
        .canonical(folder)
        .ok()
        .filter(|canonical| matches!(files.standing(canonical), Ok(Standing::Folder)))
        .ok_or(Missing::Folder)?;
    let found = repository_of(files, &canonical, home, person).ok_or(Missing::Repository)?;
    let spelt = folder
        .ancestors()
        .filter(|above| !above.as_os_str().is_empty())
        .find(|above| files.canonical(above).is_ok_and(|above| above == found));
    Ok(spelt.map_or(found, Path::to_path_buf))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use hive_core::clock::Draw;
    use hive_core::id::ProjectId;
    use hive_core::time::Timestamp;
    use hive_registry::file::Disk;
    use hive_testkit::runner::home::Home;

    use super::{USAGE, check, run};

    /// The seeded fixtures of the registry: a home and two repositories.
    fn seeded() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-registry")
            .join("fixtures")
            .join("seeded")
    }

    /// The clean fixtures of the registry: a home and two repositories that load without a
    /// problem.
    fn clean() -> PathBuf {
        seeded().with_file_name("clean")
    }

    /// A check run in the home `home`, from the folder `here`, with no person's folder: its code,
    /// its output and what it said on the standard error.
    fn checked(home: &Path, words: &[&str], here: Option<&Path>) -> (ExitCode, String, String) {
        checked_for(home, None, words, here)
    }

    /// A check run in the home `home`, for the person whose folder is `person`, from the folder
    /// `here`, as [`checked`].
    fn checked_for(
        home: &Path,
        person: Option<&Path>,
        words: &[&str],
        here: Option<&Path>,
    ) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(home, person, words, here, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).unwrap_or_else(|error| panic!("{error}")),
            String::from_utf8(errors).unwrap_or_else(|error| panic!("{error}")),
        )
    }

    /// A role, as a home holds one.
    const ROLE: &str = "---\ndescription: Reviews a change.\n---\nYou review.\n";

    /// A project file of a repository.
    const PROJECT: &str = "id = \"019a3c00-0000-7000-8000-000000000002\"\nname = \"outer\"\n";

    /// Writes a file, with the folders above it.
    fn write(file: &Path, text: &str) {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::write(file, text).unwrap_or_else(|error| panic!("{error}"));
    }

    /// A project file with an empty list under `[limits]` does not load, which stops every launch in its
    /// project. So the command says at the line of each what to write instead.
    #[test]
    fn an_empty_list_of_the_limits_is_said_with_what_to_write_instead() {
        let (_made, place) = place("check-empty-lists");
        let (home, repo) = (place.join("home"), place.join("repo"));
        folder(&home);
        let file = repo.join(".hive").join("project.toml");
        let lists = "[limits]\nlandscapes = []\nhandles = []\naccounts = []\n";
        write(&file, &format!("{PROJECT}{lists}"));
        let (code, said, errors) = checked_for(&home, None, &[], Some(&repo));
        assert_eq!((code, errors.as_str()), (ExitCode::from(1), ""), "{said}");
        for (line, key, some) in [
            (4, "landscapes", "name the landscapes allowed"),
            (5, "handles", "name the handles allowed"),
            (6, "accounts", "name the tags of the accounts allowed"),
        ] {
            let wanted = format!(
                "project.toml:{line}:1: error: an empty list of `{key}` restricts nothing, as no list does: leave the key out, {some}, or seal the project (`sealed = true` at the top of the file) to allow none [wrong_value]\n"
            );
            assert!(said.contains(&wanted), "{said}");
        }
        // Each way out that it names holds.
        for text in [
            PROJECT.to_owned(),
            format!(
                "{PROJECT}[limits]\nlandscapes = [\"lab\"]\nhandles = [\"vault:shop/*\"]\naccounts = [\"tag:work\"]\n"
            ),
            format!("sealed = true\n{PROJECT}{lists}"),
        ] {
            write(&file, &text);
            let (code, said, _) = checked_for(&home, None, &[], Some(&repo));
            assert_eq!(code, ExitCode::SUCCESS, "{text}{said}");
        }
    }

    /// A file whose only mistake is a limit wider than one above loads, and the check does not hold: the
    /// code is 1, since the person believes that a value counts which does not.
    #[test]
    fn a_wider_limit_alone_ends_the_check_with_1() {
        let (_made, place) = place("check-wider-limit");
        let (home, repo) = (place.join("home"), place.join("repo"));
        let above = home.join("projects").join("top").join("project.toml");
        write(
            &above,
            "id = \"019a3c00-0000-7000-8000-000000000001\"\n[limits]\nbudget_per_run_usd = 80\n",
        );
        for (cap, code, problems) in [
            ("80", ExitCode::SUCCESS, 0),
            ("97.31", ExitCode::from(1), 1),
        ] {
            write(
                &repo.join(".hive").join("project.toml"),
                &format!("{PROJECT}parent = \"top\"\n[limits]\nbudget_per_run_usd = {cap}\n"),
            );
            let (ended, said, errors) = checked_for(&home, None, &[], Some(&repo));
            assert_eq!((ended, errors.as_str()), (code, ""), "{said}");
            let lines: Vec<&str> = said.lines().filter(|line| line.contains("wider")).collect();
            assert_eq!(lines.len(), problems, "{said}");
            for line in lines {
                assert!(line.contains("project.toml:5:1: error: "), "{line}");
                assert!(line.contains(&above.display().to_string()), "{line}");
                assert!(line.ends_with("[wider_limit]"), "{line}");
                // The paths of the test hold numbers of their own, and none with a point.
                assert!(!line.contains("97.31"), "{line}");
            }
        }
    }

    /// Makes a folder, with the folders above it.
    fn folder(folder: &Path) {
        std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
    }

    /// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which
    /// every node makes, as the test kit makes one.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written again from
            // its parts, with the separator of the system alone.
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

    /// A folder made for a test, and its canonical path, written without the `\\?\` form of
    /// Windows, which `mklink` does not take.
    fn place(word: &str) -> (Home, PathBuf) {
        let made = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let canonical =
            std::fs::canonicalize(made.folder()).unwrap_or_else(|error| panic!("{error}"));
        let text = canonical.to_string_lossy();
        let plain = PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
        (made, plain)
    }

    /// The line of a `.hive` that leads out of its checkout.
    fn leaves(file: &Path) -> String {
        format!(
            "{}:1:1: error: the link leads out of its checkout, and nothing is asked of where it leads: a link in `.hive/` points within its checkout alone [leaves_checkout]",
            file.display()
        )
    }

    /// The folder whose `.hive` is the home is no checkout, so a check from a folder below it, in
    /// no checkout, checks the home alone, as it did before the search for the checkout stopped
    /// following links. Each home and each person's folder is made by the test, and the person's
    /// folder is given as the command gives the one in which it names the default home; here it is
    /// none of the folders searched, so that the home alone decides. The homes: a link out of a
    /// folder (a junction on Windows, a link of the system on Unix), straight and through another
    /// link, which its text does not tell; a home named through such a link, whose canonical folder
    /// holds a project file; and a home that a link of a folder names by its text, as where
    /// `HIVE_HOME` names the place that `~/.hive` leads to: by its canonical folder where
    /// `HIVE_HOME` names it through a link, or through that same link.
    #[test]
    fn the_folder_whose_hive_is_the_home_is_no_checkout() {
        let (_made, place) = place("check-home-folder");
        let away = place.join("away").join("hive");
        write(&away.join("roles").join("writer.md"), ROLE);
        let one = place.join("one");
        folder(&one.join("work"));
        link_folder(&away, &one.join(".hive"));
        link_folder(&place.join("away"), &place.join("via"));
        let via = place.join("via").join("hive");
        let four = place.join("four");
        folder(&four.join("work"));
        link_folder(&via, &four.join(".hive"));
        let two = place.join("two");
        write(&two.join(".hive").join("project.toml"), PROJECT);
        folder(&two.join("work"));
        link_folder(&two.join(".hive"), &place.join("alias"));
        let named = place.join("data").join("hive");
        folder(&named);
        let three = place.join("three");
        folder(&three.join("work"));
        link_folder(&named, &three.join(".hive"));
        let nobody = place.join("nobody");
        folder(&nobody);

        for (home, at) in [
            // The home as it is named.
            (one.join(".hive"), &one),
            (four.join(".hive"), &four),
            (place.join("alias"), &two),
            // A link whose text names the home.
            (named, &three),
            // `HIVE_HOME` names the home through a link, and the `.hive` of a folder names its
            // canonical folder, or names it through that same link.
            (via.clone(), &one),
            (via, &four),
        ] {
            let case = format!("the home {}, from {}", home.display(), at.display());
            in_no_checkout(&home, &nobody, &at.join("work"), &case);
        }
    }

    /// Holds that a check in the home `home`, for the person whose folder is `person`, from the
    /// folder `here`, finds no checkout: it checks the home alone, and the folder named `.` lies in
    /// no repository.
    fn in_no_checkout(home: &Path, person: &Path, here: &Path, case: &str) {
        let person = Some(person);
        let (code, alone, errors) = checked_for(home, person, &[], None);
        assert_eq!(errors, "", "{case}");
        assert_eq!(
            checked_for(home, person, &[], Some(here)),
            (code, alone, errors),
            "{case}"
        );
        assert_eq!(
            checked_for(home, person, &["."], Some(here)),
            (
                ExitCode::from(2),
                String::new(),
                "hive check: . lies in no repository, since no folder above it that may be a checkout holds `.hive/project.toml`\n".to_owned()
            ),
            "{case}"
        );
    }

    /// The person's folder is never a checkout, whatever home the command uses: its `.hive` is the
    /// name of the default home, so the search passes over it and asks nothing of that `.hive`, and
    /// a check from a folder below it, in no checkout, checks the home alone. Each home and each
    /// person's folder is made by the test, and the person's folder is given as the command gives
    /// the one in which it names the default home. The person's `.hive`: a link out to a folder
    /// that is not the home where `HIVE_HOME` names another (a junction on Windows, a link of the
    /// system on Unix), also with the person's folder given through a link; a folder with a project
    /// file; a link out to a folder with a project file; a link that reaches the home that
    /// `HIVE_HOME` names only through another link, or through the link by which `HIVE_HOME` names
    /// it; and the default home itself.
    #[test]
    fn the_persons_folder_is_never_a_checkout() {
        let (_made, place) = place("check-person-folder");
        let hive_home = place.join("home");
        write(&hive_home.join("roles").join("writer.md"), ROLE);
        let old = place.join("old");
        write(&old.join("roles").join("writer.md"), ROLE);
        let me = place.join("me");
        folder(&me.join("work"));
        link_folder(&old, &me.join(".hive"));
        let alias = place.join("alias");
        link_folder(&me, &alias);
        let kept = place.join("kept");
        write(&kept.join(".hive").join("project.toml"), PROJECT);
        folder(&kept.join("work"));
        let out = place.join("out").join("hive");
        write(&out.join("project.toml"), PROJECT);
        let led = place.join("led");
        folder(&led.join("work"));
        link_folder(&out, &led.join(".hive"));
        let away = place.join("away").join("hive");
        write(&away.join("roles").join("writer.md"), ROLE);
        link_folder(&place.join("away"), &place.join("via"));
        let via = place.join("via").join("hive");
        let six = place.join("six");
        folder(&six.join("work"));
        link_folder(&via, &six.join(".hive"));
        let default = me.join(".hive");

        for (home, at, person) in [
            // `HIVE_HOME` names a home, and the person's `.hive` leads out to another folder.
            (&hive_home, &me, &me),
            (&hive_home, &me, &alias),
            // The person's `.hive` holds a project file, or leads out to a folder that holds one.
            (&hive_home, &kept, &kept),
            (&hive_home, &led, &led),
            // The person's `.hive` reaches the home only through another link, or through the link
            // by which `HIVE_HOME` names it.
            (&away, &six, &six),
            (&via, &six, &six),
            // The default home.
            (&default, &me, &me),
        ] {
            let case = format!(
                "the home {}, from {}, for the person whose folder is {}",
                home.display(),
                at.display(),
                person.display()
            );
            in_no_checkout(home, person, &at.join("work"), &case);
        }
    }

    /// A folder whose own `.hive` leads out of it is a checkout of its own whose `.hive` is said
    /// to leave it, also where it lies in another checkout and its `.hive` leads into that one: the
    /// search takes the nearest folder with a `.hive`.
    #[test]
    fn a_folder_whose_hive_leads_out_of_it_is_a_checkout_of_its_own() {
        let (_made, place) = place("check-hive-out");
        let home = place.join("home");
        folder(&home);
        let outer = place.join("outer");
        write(&outer.join(".hive").join("project.toml"), PROJECT);
        folder(&outer.join("other"));
        let sub = outer.join("sub");
        folder(&sub.join("deep"));
        link_folder(&outer.join("other"), &sub.join(".hive"));

        for (here, words, code, said) in [
            (outer.clone(), vec![], ExitCode::SUCCESS, vec![]),
            (
                sub.clone(),
                vec![],
                ExitCode::FAILURE,
                vec![leaves(Path::new(".hive"))],
            ),
            (
                sub.join("deep"),
                vec![],
                ExitCode::FAILURE,
                vec![leaves(&sub.join(".hive"))],
            ),
            (
                outer.clone(),
                vec!["sub"],
                ExitCode::FAILURE,
                vec![leaves(&Path::new("sub").join(".hive"))],
            ),
        ] {
            let case = format!("hive check {words:?} in {}", here.display());
            let (ended, output, errors) = checked(&home, &words, Some(&here));
            assert_eq!((ended, errors.as_str()), (code, ""), "{case}: {output}");
            let lines: Vec<&str> = output.lines().collect();
            let problems = lines.len().saturating_sub(1);
            assert_eq!(lines[..problems], said, "{case}");
        }
    }

    /// A folder named on the command line is followed where the system leads, links and all: a
    /// link to a checkout (a junction on Windows) names that checkout, spelt by the link, and checks
    /// it as its own name does.
    #[test]
    fn a_folder_named_through_a_link_is_followed_where_the_system_leads() {
        let (_made, place) = place("check-named-link");
        let home = place.join("home");
        folder(&home);
        let repo = place.join("repo");
        write(&repo.join(".hive").join("project.toml"), PROJECT);
        write(&repo.join(".hive").join("notes.md"), "");
        link_folder(&repo, &place.join("linked"));

        let (code, by_name, errors) = checked(&home, &["repo"], Some(&place));
        assert_eq!(errors, "");
        assert!(by_name.contains("[unknown_file]"), "{by_name}");
        assert_eq!(
            checked(&home, &["linked"], Some(&place)),
            (code, by_name.replace("repo", "linked"), errors)
        );
    }

    /// The daemon does not follow a link of a repository to a checkout that it knows. The check
    /// reads the folder all the same, and says so with the link and the repository. Of a link of
    /// the person it says nothing.
    #[test]
    fn a_link_of_a_repository_on_the_way_to_a_folder_named_is_said() {
        let (_made, place) = place("check-pulled-link");
        let (home, repo, work) = (place.join(".hive"), place.join("repo"), place.join("work"));
        for one in [&home, &work.join(".git")] {
            folder(one);
        }
        write(&repo.join(".hive").join("project.toml"), PROJECT);
        for at in [&place, &work] {
            link_folder(&repo, &at.join("linked"));
        }
        let pulled = work.join("linked");
        let line = format!(
            "hive check: {} is a link that the repository {} holds. A checkout that the daemon knows by a path through it is read no more while the link is there\n",
            pulled.display(),
            work.display()
        );
        for (words, here, says) in [
            (&["work/linked"][..], &place, true),
            (&["linked"], &place, false),
            (&[], &pulled, true),
            (&[], &place.join("linked"), false),
        ] {
            let (code, _, errors) = checked(&home, words, Some(here));
            assert_eq!(code, ExitCode::SUCCESS, "{words:?}: {errors}");
            assert_eq!(errors, if says { line.as_str() } else { "" }, "{words:?}");
        }
        // The link lies in the checkout, and the way to that holds none.
        write(
            &work.join(".hive").join("project.toml"),
            &PROJECT.replace("outer", "work"),
        );
        folder(&work.join("packages").join("one"));
        link_folder(&work.join("packages").join("one"), &work.join("one"));
        for (words, here) in [(&["work/one"][..], &place), (&[], &work.join("one"))] {
            let (_, _, errors) = checked(&home, words, Some(here));
            assert_eq!(errors, "", "{words:?}");
        }
        // The person keeps their own folder as a repository.
        folder(&place.join(".git"));
        for (person, says) in [
            (None, false),
            (Some(place.as_path()), false),
            (Some(work.as_path()), true),
        ] {
            let (_, _, errors) = checked_for(&home, person, &["linked"], Some(&place));
            assert_eq!(errors.contains("is a link"), says, "{person:?}: {errors}");
        }
    }

    #[test]
    fn unknown_words_print_the_usage_and_end_with_two() {
        let home = Home::new("check-words").unwrap_or_else(|error| panic!("{error}"));
        for words in [
            &["--yaml"][..],
            &["--json", "--json"],
            &["-j"],
            &[""],
            &["repo-a", "--verbose"],
        ] {
            let (code, output, errors) = checked(home.folder(), words, Some(home.folder()));
            assert_eq!(code, ExitCode::from(2), "hive check {words:?}");
            assert_eq!(output, "");
            assert_eq!(errors, USAGE);
        }
    }

    #[test]
    fn a_check_of_the_seeded_fixtures_ends_with_one_and_prints_twenty_errors() {
        let seeded = seeded();
        let (code, output, errors) = checked(
            &seeded.join("installation"),
            &["repo-a", "repo-b"],
            Some(&seeded),
        );
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(errors, "");
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 21, "{output}");
        assert!(
            lines[20].ends_with(", 20 errors, 0 warnings"),
            "{}",
            lines[20]
        );
        for line in &lines[..20] {
            let file = line.split(':').next().unwrap_or_default();
            assert!(
                file.starts_with("installation")
                    || file.starts_with("repo-a")
                    || file.starts_with("repo-b"),
                "a file below the current folder is shown relative to it: {line}"
            );
            assert!(line.contains(": error: "), "{line}");
        }
    }

    /// An accounts file of the home with an account without an id and a profile whose folder is
    /// none, and an accounts file in a repository: each mistake is said with its file and its line,
    /// and the account without an id is given a fresh one to write.
    #[test]
    fn the_mistakes_of_an_accounts_file_are_said_with_their_file_and_line() {
        let (_made, folder) = place("check-accounts");
        let home = folder.join("home");
        let app = folder.join("app");
        write(
            &home.join("accounts.toml"),
            "[[account]]\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n\
             [[account]]\nid = \"019a3c00-0000-7000-8000-000000000003\"\nname = \"second-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n\
             \x20 [[account.profile]]\n  node = \"laptop\"\n  harness = \"claude-code\"\n  config_dir = \"claude-second\"\n",
        );
        write(&app.join(".hive").join("project.toml"), PROJECT);
        write(
            &app.join(".hive").join("accounts.toml"),
            "[[account]]\nid = \"019a3c00-0000-7000-8000-000000000004\"\nname = \"work-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n",
        );
        let at = Timestamp::from_unix_millis(1_767_225_600_000)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let given = Draw::given(at, [9; 10]).id(ProjectId::new).to_string();
        let mut fresh = || Some(Draw::given(at, [9; 10]).id(ProjectId::new).to_string());
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = check(
            &home,
            None,
            &["app"],
            Some(&folder),
            &Disk,
            &mut fresh,
            &mut output,
            &mut errors,
        );
        assert_eq!(code, ExitCode::FAILURE);
        assert_eq!(
            String::from_utf8(errors).unwrap_or_else(|error| panic!("{error}")),
            ""
        );
        let output = String::from_utf8(output).unwrap_or_else(|error| panic!("{error}"));
        let said: Vec<(String, String)> = output
            .lines()
            .filter(|line| line.contains(": error: "))
            .map(|line| {
                let (place, rest) = line.split_once(": error: ").unwrap_or_default();
                let code = rest
                    .rsplit_once(" [")
                    .map(|(_, code)| code)
                    .unwrap_or_default();
                (
                    place.replace('\\', "/"),
                    code.trim_end_matches(']').to_owned(),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("home/accounts.toml:1:1".to_owned(), "no_id".to_owned()),
                (
                    "home/accounts.toml:15:3".to_owned(),
                    "wrong_value".to_owned()
                ),
                (
                    "app/.hive/accounts.toml:1:1".to_owned(),
                    "personal_file".to_owned()
                ),
            ],
            "{output}"
        );
        let no_id = output
            .lines()
            .find(|line| line.ends_with("[no_id]"))
            .unwrap_or_default();
        assert!(
            no_id.contains(&format!("write `id = \"{given}\"`")),
            "{no_id}"
        );
        assert!(
            !output.contains("laptop") && !output.contains("work-max"),
            "no value of a file is repeated: {output}"
        );
    }

    #[test]
    fn one_checkout_named_twice_is_checked_once() {
        let clean = clean();
        let here = clean.join("repo-a");
        let (code, once, errors) = checked(&clean.join("installation"), &[], Some(&here));
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""), "{once}");
        let mut spellings = vec![
            vec!["../repo-a", "."],
            vec![".", "../repo-a"],
            vec![".hive/..", ".hive"],
        ];
        if cfg!(windows) {
            // Windows folds the case of a name.
            spellings.push(vec![".", "../REPO-A"]);
        }
        for words in spellings {
            let (code, output, errors) = checked(&clean.join("installation"), &words, Some(&here));
            assert_eq!(code, ExitCode::SUCCESS, "hive check {words:?}: {output}");
            assert_eq!(errors, "", "hive check {words:?}");
            assert_eq!(output, once, "hive check {words:?}");
        }
    }

    #[test]
    fn a_folder_that_the_home_lists_for_another_project_than_its_own_is_said_and_fails_nothing() {
        let (_made, at) = place("check-listed");
        let (home, shop) = (at.join("home"), at.join("shop"));
        let clients = home.join("projects").join("clients").join("project.toml");
        write(
            &clients,
            &format!(
                "id = \"019a3c00-0000-7000-8000-000000000001\"\n[[workspace]]\npath = '{}'\n",
                shop.display()
            ),
        );
        write(&shop.join(".hive").join("project.toml"), PROJECT);
        let (code, output, errors) = checked(&home, &["shop"], Some(&at));
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""), "{output}");
        let file = Path::new("shop").join(".hive").join("project.toml");
        let said = format!(
            "{}:2:1: warning: the home lists this folder for another project, in {}, so ",
            file.display(),
            clients.display()
        );
        assert!(output.contains(&said), "{output}");
        assert!(output.contains(" [name_differs]\n"), "{output}");
    }

    #[test]
    fn what_two_repositories_disagree_about_is_said_where_both_are_named() {
        let (_made, at) = place("check-both");
        let home = at.join("home");
        folder(&home);
        for (name, text) in [
            ("one", PROJECT.to_owned()),
            ("two", PROJECT.replace("outer", "other")),
        ] {
            write(&at.join(name).join(".hive").join("project.toml"), &text);
        }
        for (words, here, code) in [
            (&[][..], "one", ExitCode::SUCCESS),
            (&["."], "two", ExitCode::SUCCESS),
            (&["../one", "."], "two", ExitCode::FAILURE),
        ] {
            let (ended, output, errors) = checked(&home, words, Some(&at.join(here)));
            assert_eq!((ended, errors.as_str()), (code, ""), "{words:?}: {output}");
            let is_said = output.contains("[duplicate_id]");
            assert_eq!(is_said, code == ExitCode::FAILURE, "{output}");
        }
    }

    #[test]
    fn a_folder_named_that_is_none_or_in_no_repository_ends_with_two_and_checks_nothing() {
        let clean = clean();
        let home = clean.join("installation");
        let elsewhere = Home::new("check-elsewhere").unwrap_or_else(|error| panic!("{error}"));
        let alone = elsewhere.folder().display().to_string();
        let no_repository = "lies in no repository, since no folder above it that may be a checkout holds `.hive/project.toml`";
        for (words, said) in [
            (vec!["repo-a", "none-such"], vec!["none-such is no folder"]),
            (
                vec!["--json", "repo-a/.hive/project.toml", "repo-b"],
                vec!["repo-a/.hive/project.toml is no folder"],
            ),
            (
                vec![alone.as_str(), "repo-b", "repo-a/missing"],
                vec![
                    &*format!("{alone} {no_repository}"),
                    "repo-a/missing is no folder",
                ],
            ),
        ] {
            let (code, output, errors) = checked(&home, &words, Some(&clean));
            assert_eq!(code, ExitCode::from(2), "hive check {words:?}");
            assert_eq!(output, "", "nothing is checked: hive check {words:?}");
            let wanted: String = said
                .iter()
                .map(|line| format!("hive check: {line}\n"))
                .collect();
            assert_eq!(errors, wanted, "hive check {words:?}");
        }

        // With no folder named, a current folder in no repository adds nothing, and says nothing.
        let (code, alone_output, errors) = checked(&home, &[], Some(elsewhere.folder()));
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""));
        let (_, home_alone, _) = checked(&home, &[], None);
        assert_eq!(alone_output, home_alone);
        // A current folder in a repository adds that repository.
        let (code, below, errors) = checked(&home, &[], Some(&clean.join("repo-a").join(".hive")));
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""));
        let (_, named, _) = checked(&home, &[".hive"], Some(&clean.join("repo-a")));
        let summary = |output: &str| output.lines().last().unwrap_or_default().to_owned();
        assert_eq!(summary(&below), summary(&named));
        assert_ne!(summary(&below), summary(&home_alone));
    }

    #[test]
    fn what_a_check_prints_holds_no_hidden_character() {
        use hive_registry::file::Memory;
        use hive_registry::problem::hidden;

        let memory = Memory::new();
        let home = Path::new("home");
        // A role whose name turns the line around, and a router with a key that holds a separator
        // of lines and an override of direction.
        memory.write(
            &home.join("roles").join("a\u{202e}dm.exe.md"),
            b"---\n---\n",
        );
        memory.write(
            &home.join("router.toml"),
            "\"x\u{2028}y\u{202e}z\" = 1\n".as_bytes(),
        );
        let here = Path::new("work");
        // A folder named whose name turns the line around and ends it, which stands, with a file
        // below it, in no repository.
        let named = "\u{202e}gone\u{2029}";
        memory.write(&here.join(named).join("notes.txt"), b"");
        let printed = |words: &[&str]| {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = check(
                home,
                None,
                words,
                Some(here),
                &memory,
                &mut || None,
                &mut output,
                &mut errors,
            );
            let output = String::from_utf8(output).unwrap_or_else(|error| panic!("{error}"));
            let errors = String::from_utf8(errors).unwrap_or_else(|error| panic!("{error}"));
            for line in output.lines().chain(errors.lines()) {
                assert!(!line.chars().any(hidden), "hive check {words:?}: {line:?}");
            }
            (code, output, errors)
        };
        for words in [&[named][..], &["--json", named]] {
            let (code, output, errors) = printed(words);
            assert_eq!((code, output.as_str()), (ExitCode::from(2), ""));
            assert_eq!(
                errors,
                "hive check: \\u{202e}gone\\u{2029} lies in no repository, since no folder above it that may be a checkout holds `.hive/project.toml`\n"
            );
        }
        for json in [false, true] {
            let words: &[&str] = if json { &["--json"] } else { &[] };
            let (code, output, errors) = printed(words);
            assert_eq!((code, errors.as_str()), (ExitCode::FAILURE, ""), "{output}");
            if json {
                // A program reads back the name of the file exactly.
                let report: serde_json::Value =
                    serde_json::from_str(&output).unwrap_or_else(|error| panic!("{error}"));
                let files: Vec<&str> = report["problems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|problem| problem["file"].as_str())
                    .collect();
                assert!(
                    files.iter().any(|file| file.contains("a\u{202e}dm.exe.md")),
                    "{files:?}"
                );
            } else {
                assert!(output.contains("a\\u{202e}dm.exe.md"), "{output}");
            }
        }
    }

    /// The disk, with the place where each question of the check lands kept, which a path asked
    /// alone would not show. A question that follows links (`items`, `stamp`, `read`, `canonical`,
    /// and `entries` for its folder) lands where they lead, and `items` asks each entry of its
    /// folder as well, through its links. One that follows no link at its last name (`standing`
    /// and `read_here`) lands at that name, in the place that its folder leads to.
    #[cfg(unix)]
    #[derive(Default)]
    struct Landed(std::sync::Mutex<Vec<PathBuf>>);

    #[cfg(unix)]
    impl Landed {
        fn keep(&self, place: PathBuf) {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(place);
        }

        fn every(&self) -> Vec<PathBuf> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }

    /// Where a question that follows every link lands: the canonical path, or, where nothing is
    /// there, the end of a link that points nowhere, or the name in the place its folder leads to.
    #[cfg(unix)]
    fn followed(path: &Path) -> PathBuf {
        let mut path = path.to_owned();
        for _ in 0..=hive_registry::file::MOST_LINKS {
            if let Ok(found) = std::fs::canonicalize(&path) {
                return found;
            }
            let place = here(&path);
            match (std::fs::read_link(&place), place.parent()) {
                (Ok(text), Some(folder)) => path = folder.join(text),
                _ => return place,
            }
        }
        path
    }

    /// Where a question that follows no link at the last name lands.
    #[cfg(unix)]
    fn here(path: &Path) -> PathBuf {
        match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) if !folder.as_os_str().is_empty() => {
                followed(folder).join(name)
            }
            _ => path.to_owned(),
        }
    }

    #[cfg(unix)]
    impl hive_registry::file::Files for Landed {
        fn items(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
            self.keep(followed(folder));
            let items = Disk.items(folder)?;
            for item in &items {
                self.keep(followed(&folder.join(&item.name)));
            }
            Ok(items)
        }

        fn stamp(&self, file: &Path) -> std::io::Result<Option<hive_registry::file::Stamp>> {
            self.keep(followed(file));
            Disk.stamp(file)
        }

        fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            self.keep(followed(file));
            Disk.read(file)
        }

        fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
            self.keep(followed(path));
            Disk.canonical(path)
        }

        fn entries(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
            self.keep(followed(folder));
            Disk.entries(folder)
        }

        fn standing(&self, path: &Path) -> std::io::Result<hive_registry::file::Standing> {
            self.keep(here(path));
            Disk.standing(path)
        }

        fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            self.keep(here(file));
            Disk.read_here(file)
        }
    }

    /// Nothing that looks for the checkout follows a link of a repository: a link at the top of a
    /// checkout, a `.hive/` that leads to a folder outside that holds a project file, a project
    /// file that leads out, and the `.hive/` of a folder below a checkout that leads out. A link
    /// out on the way to a project file makes its folder a checkout, whose walk says it, and
    /// nothing is asked of a place outside. The folder that holds them all is the person's.
    #[cfg(unix)]
    #[test]
    fn nothing_that_looks_for_the_checkout_follows_a_link_of_the_repository() {
        use std::os::unix::fs::symlink;
        let made = Home::new("check-links").unwrap_or_else(|error| panic!("{error}"));
        let place = std::fs::canonicalize(made.folder()).unwrap_or_else(|error| panic!("{error}"));
        let write = |file: &Path, text: &str| {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
            }
            std::fs::write(file, text).unwrap_or_else(|error| panic!("{error}"));
        };
        let folder = |folder: &Path| {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        };
        let link = |target: &Path, link: &Path| {
            symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
        };
        let project = |name: &str| {
            format!("id = \"019a3c00-0000-7000-8000-000000000001\"\nname = \"{name}\"\n")
        };
        let outside = place.join("outside");
        write(&outside.join("hive").join("project.toml"), &project("x"));
        write(&outside.join("project.toml"), &project("x"));
        folder(&outside.join("far"));
        let home = place.join("home");
        folder(&home);
        let repo = place.join("repo");
        write(&repo.join(".hive").join("project.toml"), &project("repo"));
        link(&outside.join("far"), &repo.join("evil"));
        folder(&repo.join("sub"));
        link(&outside.join("hive"), &repo.join("sub").join(".hive"));
        let linked = place.join("linked");
        folder(&linked);
        link(&outside.join("hive"), &linked.join(".hive"));
        let file = place.join("file");
        folder(&file.join(".hive"));
        link(
            &outside.join("project.toml"),
            &file.join(".hive").join("project.toml"),
        );

        let leaves = |file: &str| {
            format!(
                "{file}:1:1: error: the link leads out of its checkout, and nothing is asked of where it leads: a link in `.hive/` points within its checkout alone [leaves_checkout]"
            )
        };
        for (here, words, code, said) in [
            (repo.clone(), vec![], ExitCode::SUCCESS, vec![]),
            (place.clone(), vec!["repo"], ExitCode::SUCCESS, vec![]),
            (
                repo.join("sub"),
                vec![],
                ExitCode::FAILURE,
                vec![leaves(".hive")],
            ),
            (
                place.clone(),
                vec!["repo/sub"],
                ExitCode::FAILURE,
                vec![leaves("repo/sub/.hive")],
            ),
            (
                linked.clone(),
                vec![],
                ExitCode::FAILURE,
                vec![leaves(".hive")],
            ),
            (
                file.clone(),
                vec![],
                ExitCode::FAILURE,
                vec![leaves(".hive/project.toml")],
            ),
            (
                place.clone(),
                vec!["linked", "file"],
                ExitCode::FAILURE,
                vec![leaves("file/.hive/project.toml"), leaves("linked/.hive")],
            ),
        ] {
            let landed = Landed::default();
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let ended = check(
                &home,
                Some(&place),
                &words,
                Some(&here),
                &landed,
                &mut || None,
                &mut output,
                &mut errors,
            );
            let output = String::from_utf8(output).unwrap_or_else(|error| panic!("{error}"));
            let errors = String::from_utf8(errors).unwrap_or_else(|error| panic!("{error}"));
            let case = format!("hive check {words:?} in {}", here.display());
            assert_eq!((ended, errors.as_str()), (code, ""), "{case}: {output}");
            let lines: Vec<&str> = output.lines().collect();
            let problems = lines.len().saturating_sub(1);
            assert_eq!(lines[..problems], said, "{case}");
            let landed = landed.every();
            assert!(!landed.is_empty(), "{case}");
            for at in landed {
                assert!(!at.starts_with(&outside), "{case}: {}", at.display());
            }
        }
    }

    #[test]
    fn json_is_one_line_with_the_fields_of_the_report() {
        let seeded = seeded();
        let (code, output, _) = checked(
            &seeded.join("installation"),
            &["--json", "repo-a", "repo-b"],
            Some(&seeded),
        );
        assert_eq!(code, ExitCode::FAILURE);
        assert!(output.ends_with('\n'));
        assert_eq!(output.lines().count(), 1, "{output}");
        let report: serde_json::Value =
            serde_json::from_str(&output).unwrap_or_else(|error| panic!("{error}: {output}"));
        let keys: Vec<&str> = report
            .as_object()
            .map(|object| object.keys().map(String::as_str).collect())
            .unwrap_or_default();
        assert_eq!(keys, ["errors", "files", "problems", "warnings"]);
        assert_eq!(report["errors"], 20);
        assert_eq!(report["warnings"], 0);
        let problems = report["problems"].as_array().cloned().unwrap_or_default();
        assert_eq!(problems.len(), 20);
        for problem in problems {
            let keys: Vec<&str> = problem
                .as_object()
                .map(|object| object.keys().map(String::as_str).collect())
                .unwrap_or_default();
            assert_eq!(
                keys,
                ["code", "column", "file", "line", "message", "severity"]
            );
            assert_eq!(problem["severity"], "error");
        }
    }

    /// Every file below a folder, by its path, with its bytes and its time.
    fn listing(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, Option<std::time::SystemTime>)> {
        let mut found = BTreeMap::new();
        let mut folders = vec![folder.to_owned()];
        while let Some(next) = folders.pop() {
            let entries = std::fs::read_dir(&next)
                .unwrap_or_else(|error| panic!("{}: {error}", next.display()));
            for entry in entries {
                let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{error}"));
                    let modified = std::fs::metadata(&path)
                        .and_then(|metadata| metadata.modified())
                        .ok();
                    found.insert(path, (bytes, modified));
                }
            }
        }
        found
    }

    /// Copies a folder with all it holds.
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap_or_else(|error| panic!("{error}"));
        for entry in std::fs::read_dir(from).unwrap_or_else(|error| panic!("{error}")) {
            let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
            let target = to.join(path.file_name().unwrap_or_default());
            if path.is_dir() {
                copy(&path, &target);
            } else {
                std::fs::copy(&path, &target).unwrap_or_else(|error| panic!("{error}"));
            }
        }
    }

    #[test]
    fn a_check_writes_no_file() {
        let place = Home::new("check-writes-nothing").unwrap_or_else(|error| panic!("{error}"));
        copy(&seeded(), place.folder());
        let before = listing(place.folder());
        assert!(
            before
                .keys()
                .any(|path| path.ends_with(Path::new("repo-b").join(".hive").join("router.toml"))),
            "the fixtures are copied"
        );
        for words in [&["repo-a", "repo-b"][..], &["--json", "repo-a"], &[]] {
            let (code, _, _) = checked(
                &place.folder().join("installation"),
                words,
                Some(place.folder()),
            );
            assert_eq!(code, ExitCode::FAILURE);
            assert_eq!(listing(place.folder()), before, "hive check {words:?}");
        }
    }

    #[test]
    fn a_project_file_without_an_id_is_given_a_fresh_one_to_write() {
        let seeded = seeded();
        let at = Timestamp::from_unix_millis(1_767_225_600_000)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let given = Draw::given(at, [7; 10]).id(ProjectId::new);
        let wanted = format!("write `id = \"{given}\"`");
        let mut fresh = || Some(Draw::given(at, [7; 10]).id(ProjectId::new).to_string());
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = check(
            &seeded.join("installation"),
            None,
            &["repo-b"],
            Some(&seeded),
            &Disk,
            &mut fresh,
            &mut output,
            &mut errors,
        );
        assert_eq!(code, ExitCode::FAILURE);
        let output = String::from_utf8(output).unwrap_or_else(|error| panic!("{error}"));
        let no_id: Vec<&str> = output
            .lines()
            .filter(|line| line.ends_with("[no_id]"))
            .collect();
        assert_eq!(no_id.len(), 1, "{output}");
        assert!(no_id[0].contains(&wanted), "{}", no_id[0]);

        // The command draws its id from the clock and the entropy of the system.
        let (_, output, _) = checked(&seeded.join("installation"), &["repo-b"], Some(&seeded));
        let line = output
            .lines()
            .find(|line| line.ends_with("[no_id]"))
            .unwrap_or_else(|| panic!("{output}"));
        let id = line
            .split("write `id = \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_else(|| panic!("{line}"));
        assert!(id.parse::<ProjectId>().is_ok(), "{line}");
        assert_ne!(id, given.to_string());
    }
}
