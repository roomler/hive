use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::{Owner, find};
use hive_analyse::proposals::accept::offer;
use hive_analyse::proposals::plan::plan;

use super::{Around, Places, USAGE, listed_in, look};
use crate::daemon::ids::IDS_FILE;
use crate::daemon::proposals::Looked;
use crate::daemon::proposals::testing::Desk;
use crate::daemon::sources::SystemClock;
use crate::sanitizer::HomeSanitizer;

impl Desk {
    /// The command from the folder of the repository: its code, its output and its errors.
    fn looks(&self, words: &[&str]) -> (ExitCode, String, String) {
        self.looks_by(&|folder| self.as_hive(folder), words)
    }

    /// The same, asking `git`.
    fn looks_by(&self, git: &dyn Fn(&Path) -> Git, words: &[&str]) -> (ExitCode, String, String) {
        self.looks_from(Some(&self.at("shop")), git, words)
    }

    /// The same from the folder `here`.
    fn looks_from(
        &self,
        here: Option<&Path>,
        git: &dyn Fn(&Path) -> Git,
        words: &[&str],
    ) -> (ExitCode, String, String) {
        let (home, person, harness) = (self.at("home"), self.at("person"), self.at("harness"));
        let sanitizer = HomeSanitizer::of(&home, Arc::new(SystemClock));
        sanitizer.ready();
        let around = Around {
            home: &home,
            harness: Some(&harness),
            sanitizer: &sanitizer,
            git,
        };
        let listed = listed_in(&home, Some(&person));
        let from = Places {
            person: Some(&person),
            here,
            listed: listed.as_ref().map_err(ToString::to_string),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = look(&around, &from, words, &mut output, &mut errors);
        let text = |bytes| String::from_utf8(bytes).expect("text");
        (code, text(output), text(errors))
    }
}

/// The exit code has no equality of its own.
fn same(one: ExitCode, two: ExitCode) -> bool {
    format!("{one:?}") == format!("{two:?}")
}

/// A desk whose repository names a file that was renamed, and says one thing twice.
fn seeded() -> Desk {
    let desk = Desk::new();
    desk.write("shop/src/list.rs", "pub fn sort() {}\n");
    desk.write(
        "shop/AGENTS.md",
        "# Shop\n\n- Read `src/list.rs` before you sort the items.\n- Ask before you delete a file.\n- Say what you ran.\n- Ask before you delete a file.\n",
    );
    desk.commit();
    desk.git(&["mv", "src/list.rs", "src/items.rs"]);
    desk.commit();
    desk
}

#[test]
fn each_fault_is_told_and_nothing_is_written() {
    let desk = seeded();
    let before = (
        desk.git(&["rev-parse", "HEAD"]),
        desk.git(&["count-objects", "-v"]),
    );
    let (code, output, errors) = desk.looks(&[]);
    assert!(same(code, ExitCode::SUCCESS), "{errors}");
    assert_eq!(errors, "");
    for said in [
        "Looked through 1 instruction file and found 2 things to look at.",
        "`src/items.rs`",
        "AGENTS.md",
        "Hive can propose a change for it.",
        "Nothing was written.",
    ] {
        assert!(output.contains(said), "{said:?} is not in:\n{output}");
    }
    assert_eq!(
        desk.git(&["status", "--porcelain"]),
        "",
        "the working copy stays"
    );
    let after = (
        desk.git(&["rev-parse", "HEAD"]),
        desk.git(&["count-objects", "-v"]),
    );
    assert_eq!(after, before, "no commit and no object is made");
    let home = std::fs::read_dir(desk.at("home")).expect("the home");
    assert_eq!(home.count(), 0, "the home stays empty");
}

#[test]
fn a_clean_repository_and_no_repository_give_nothing() {
    let desk = Desk::new();
    desk.write("shop/AGENTS.md", "# Shop\n\n- Say what you ran.\n");
    desk.commit();
    let (code, output, _) = desk.looks(&[]);
    assert!(same(code, ExitCode::SUCCESS));
    assert!(
        output.starts_with("Looked through 1 instruction file and found nothing."),
        "{output}"
    );
    // What git does not track no other session of the project loads.
    desk.write(
        "shop/notes/AGENTS.md",
        "- Say what you ran.\n- Say what you ran.\n",
    );
    assert!(
        desk.looks(&[])
            .1
            .starts_with("Looked through 1 instruction file and found nothing.")
    );
}

/// Nobody takes the look at their own file for one at the repository in which they stand.
#[test]
fn a_current_folder_in_no_repository_of_hive_is_said() {
    let desk = seeded();
    desk.write("harness/CLAUDE.md", "# Mine\n\n- Say what you ran.\n");
    desk.write("person/plain/AGENTS.md", "- One.\n- One.\n");
    desk.git_in("person/plain", &["init", "-q", "-b", "main"]);
    let git = |folder: &Path| desk.as_hive(folder);
    let why = "the current folder lies in no repository with a project of Hive";
    for (here, why) in [
        (Some(desk.at("person/plain")), why),
        (Some(desk.at("person")), why),
        (Some(desk.at("gone")), "the current folder is no folder"),
        (None, "the current folder is not known"),
    ] {
        let (code, output, errors) = desk.looks_from(here.as_deref(), &git, &[]);
        assert!(same(code, ExitCode::FAILURE), "{here:?}: {errors}");
        assert!(
            output.starts_with("Looked through 1 instruction file and found nothing."),
            "the person's own file is looked through: {output}"
        );
        let said = format!("hive proposals look: no repository was looked through: {why}");
        assert!(errors.starts_with(&said), "{here:?}: {errors}");
        assert_eq!(errors.lines().count(), 1, "{errors}");
    }
    // A folder that is named is looked through from there, and nothing is said of the current one.
    let shop = desk.at("shop");
    let shop = shop.to_str().expect("a text");
    let (code, output, errors) = desk.looks_from(Some(&desk.at("person")), &git, &[shop]);
    assert!(same(code, ExitCode::SUCCESS), "{errors}");
    assert!(
        output.starts_with("Looked through 2 instruction files ") && errors.is_empty(),
        "{output}{errors}"
    );
}

#[test]
fn the_persons_own_file_is_read_beside_those_of_the_project() {
    let desk = Desk::new();
    desk.write(
        "shop/CLAUDE.md",
        "# Shop\n\n- Ask before you delete a file.\n",
    );
    desk.commit();
    desk.write(
        "harness/CLAUDE.md",
        "# Mine\n\n- Ask before you delete a file.\n",
    );
    let (_, output, errors) = desk.looks(&[]);
    assert!(
        output.starts_with("Looked through 2 instruction files and found 1 thing"),
        "{output}{errors}"
    );
}

/// A worktree shares the folder of git, and a clone the first commit alone.
#[test]
fn a_second_checkout_of_a_repository_is_not_looked_through() {
    let desk = Desk::new();
    desk.write("shop/AGENTS.md", "# Shop\n\n- Say what you ran.\n");
    desk.commit();
    desk.git(&["worktree", "add", "-q", "-b", "beside", "../beside"]);
    desk.git(&["clone", "-q", ".", "../copy"]);
    desk.write("copy/more", "More\n");
    desk.git_in("copy", &["add", "-A"]);
    desk.git_in("copy", &["commit", "-q", "-m", "More"]);
    // A history that it took in since does not make it another repository.
    desk.git_in("copy", &["switch", "-q", "--orphan", "notes"]);
    desk.git_in("copy", &["commit", "-q", "--allow-empty", "-m", "Notes"]);
    desk.git_in("copy", &["switch", "-q", "main"]);
    let merge = ["merge", "-q", "--allow-unrelated-histories"];
    let notes = ["-m", "The notes", "notes"];
    desk.git_in("copy", &[&merge[..], &notes].concat());
    // A worktree without a commit in common, as one for pages has none.
    desk.git(&["worktree", "add", "-q", "--detach", "../apart"]);
    desk.git_in("apart", &["switch", "-q", "--orphan", "pages"]);
    desk.write(
        "apart/.hive/project.toml",
        &std::fs::read_to_string(desk.at("shop/.hive/project.toml")).expect("the project"),
    );
    desk.git_in("apart", &["add", "-A"]);
    desk.git_in("apart", &["commit", "-q", "-m", "Pages"]);
    for other in ["beside", "copy", "apart"] {
        let (code, output, errors) = desk.looks(&[".", &format!("../{other}")]);
        assert!(same(code, ExitCode::FAILURE), "{other}");
        assert!(
            output.starts_with("Looked through 1 instruction file and found nothing."),
            "{other}: {output}"
        );
        let said = format!("{other}: another checkout of its repository was looked through.");
        assert!(errors.contains(&said), "{errors}");
    }
}

/// Git for Windows writes the working copy so by its first setting.
#[test]
fn a_working_copy_with_other_ends_of_lines_is_looked_through_as_git_holds_it() {
    let desk = seeded();
    let project = "019a3c00-0000-7000-8000-000000000006".parse();
    let project = project.expect("an id");
    let file = desk.at("shop/AGENTS.md");
    let text = std::fs::read_to_string(&file).expect("it reads");
    let sanitizer = HomeSanitizer::of(&desk.at("home"), Arc::new(SystemClock));
    sanitizer.ready();
    let offers = |ends: &str| {
        std::fs::write(&file, text.replace('\n', ends)).expect("the file");
        let around = Around {
            home: &desk.at("home"),
            harness: None,
            sanitizer: &sanitizer,
            git: &|folder| desk.as_hive(folder),
        };
        let shop = std::fs::canonicalize(desk.at("shop")).expect("a folder");
        let read = Looked::of(&around, &[(shop, None)]);
        let opening = &read.opening();
        assert_eq!(opening.layers[0].owner, Owner::Project(project));
        let planned = plan(opening, &find(opening));
        let diff = planned[0].draft.diff();
        offer(&desk.as_hive(&desk.at("shop")), diff, &sanitizer).map(|one| one.to_string())
    };
    desk.git(&["config", "core.autocrlf", "true"]);
    let offered = offers("\r\n").expect("it is offered");
    assert!(!offered.contains('\r'), "{offered}");
    desk.git(&["config", "core.autocrlf", "false"]);
    assert_eq!(offers("\n"), Ok(offered));
}

/// Git would write no such file, so the change would be refused.
#[test]
fn a_file_with_ends_of_both_sorts_is_not_said_to_get_a_change() {
    let desk = seeded();
    let file = desk.at("shop/AGENTS.md");
    let text = std::fs::read_to_string(&file).expect("it reads");
    let (can, cannot) = (
        "Hive can propose a change for it.",
        "Hive proposes no change for it while some lines of the file end in CR LF and others in LF.",
    );
    for (now, said, not_said) in [
        (text.clone(), can, cannot),
        (text.replacen('\n', "\r\n", 1), cannot, can),
    ] {
        std::fs::write(&file, now).expect("the file");
        let (_, output, _) = desk.looks(&[]);
        assert!(
            output.contains(said) && !output.contains(not_said),
            "{output}"
        );
    }
}

/// What is said of a file that is not read is said of no other one.
#[test]
fn the_ends_of_a_file_that_does_not_read_are_not_those_of_the_next() {
    let desk = seeded();
    desk.write("shop/A/AGENTS.md", "# A\n\nOne.\n");
    desk.commit();
    std::fs::write(desk.at("shop/A/AGENTS.md"), b"# A \xff\r\n\nOne.\n").expect("the file");
    let (_, output, errors) = desk.looks(&[]);
    assert!(
        errors.contains("A/AGENTS.md: it is no text in UTF-8."),
        "{errors}"
    );
    assert!(
        output.contains("Hive can propose a change for it."),
        "{output}"
    );
    assert!(
        !output.contains("Hive proposes no change for it"),
        "{output}"
    );
}

/// One project can have several repositories, and no session in one loads the files of another.
#[test]
fn another_repository_of_a_project_is_looked_through_and_named() {
    let desk = seeded();
    let project = std::fs::read_to_string(desk.at("shop/.hive/project.toml")).expect("it reads");
    for folder in ["pages", "old/shop"] {
        desk.write(&format!("{folder}/.hive/project.toml"), &project);
        desk.write(&format!("{folder}/src/look.css"), "a {}\n");
        desk.write(
            &format!("{folder}/AGENTS.md"),
            "# Pages\n\n- Read `src/look.css` before you change a page.\n- Ask before you delete a file.\n",
        );
        let git = |args: &[&str]| desk.git_in(folder, args);
        git(&["init", "-q", "-b", "main"]);
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", folder]);
        git(&["mv", "src/look.css", "src/page.css"]);
        git(&["commit", "-q", "-m", "Another name"]);
    }
    // It took in the history of the first, and is another repository still.
    desk.git_in("pages", &["fetch", "-q", "../shop", "main"]);
    let merge = ["merge", "-q", "-s", "ours", "--allow-unrelated-histories"];
    desk.git_in(
        "pages",
        &[&merge[..], &["-m", "The shop", "FETCH_HEAD"]].concat(),
    );

    // The second of two folders with one name is named by its whole path.
    for (words, pages) in [
        (["../pages", "."], "pages"),
        ([".", "../pages"], "pages"),
        ([".", "../old/shop"], "/old/shop"),
    ] {
        let (code, output, errors) = desk.looks(&words);
        assert!(same(code, ExitCode::SUCCESS), "{errors}");
        assert!(
            output.starts_with("Looked through 2 instruction files and found 3 things"),
            "a rule of both repeats nothing: {output}"
        );
        for (file, name) in [("src/look.css", pages), ("src/list.rs", "shop")] {
            let line = output.lines().find(|line| line.contains(file));
            let line = line.unwrap_or_else(|| panic!("{file} is not in:\n{output}"));
            let said = line.split_once(" of AGENTS.md in the repository ");
            let said = said.and_then(|(_, behind)| behind.split_once(" of the project shop"));
            let said = said.map(|(said, _)| said.replace('\\', "/"));
            let is_so = |said: &str| said == name || (name == "/old/shop" && said.ends_with(name));
            assert!(said.is_some_and(|said| is_so(&said)), "{line}");
        }
    }
    // Alone it needs no name.
    let (_, output, _) = desk.looks(&["../pages"]);
    assert!(
        output.contains("of AGENTS.md of the project shop"),
        "{output}"
    );
}

#[test]
fn a_wrong_word_and_a_wrong_folder_end_with_2_and_a_file_that_does_not_read_with_1() {
    let desk = seeded();
    let (code, output, errors) = desk.looks(&["--all"]);
    assert!(same(code, ExitCode::from(2)));
    assert_eq!((&*output, &*errors), ("", USAGE));
    for wrong in ["no-such-folder", "../person"] {
        let (code, output, errors) = desk.looks(&[".", wrong]);
        assert!(same(code, ExitCode::from(2)), "{wrong}");
        assert!(output.is_empty() && errors.contains(wrong), "{errors}");
    }
    // One repository named twice is looked through once.
    let (_, output, _) = desk.looks(&[".", "src"]);
    assert!(
        output.starts_with("Looked through 1 instruction file "),
        "{output}"
    );
    std::fs::write(desk.at("shop/AGENTS.md"), [0xff, 0xfe, 0x00]).expect("a file");
    let (code, _, errors) = desk.looks(&[]);
    assert!(same(code, ExitCode::FAILURE));
    assert!(errors.contains("AGENTS.md: it is no text"), "{errors}");
}

/// Where git gave less than was asked of it, the person is told that more may be wrong.
#[test]
fn a_look_that_git_cut_short_says_so() {
    let desk = seeded();
    let said = "Git was asked too much or was too slow";
    assert!(!desk.looks(&[]).1.contains(said));
    let short = |folder: &Path| desk.as_hive(folder).reads_at_most(1);
    let (code, output, errors) = desk.looks_by(&short, &[]);
    assert!(same(code, ExitCode::SUCCESS), "{errors}");
    assert!(output.contains(said), "{output}");
}

/// Ids of the home that do not read say nothing of what the home lists, so nobody is told that it lists nothing.
#[test]
fn ids_of_the_home_that_do_not_read_are_said() {
    let desk = seeded();
    desk.ids();
    let ids = format!("home/{IDS_FILE}");
    let kept = std::fs::read_to_string(desk.at(&ids)).expect("the ids");
    desk.write(&ids, "{");
    let says = format!("the ids of the home in its {IDS_FILE} do not read");
    let (code, output, errors) = desk.looks(&[]);
    assert!(same(code, ExitCode::FAILURE), "{errors}");
    assert!(errors.contains(&says), "{errors}");
    assert!(
        output.starts_with("Looked through 1 instruction file "),
        "a repository with a file of its own is looked through: {output}"
    );
    desk.write(&ids, &kept);
    desk.lists_the_shop();
    desk.write(&ids, "{");
    let (code, _, errors) = desk.looks(&["."]);
    assert!(same(code, ExitCode::from(2)), "{errors}");
    assert!(
        errors.contains(&says) && errors.contains("nobody can say now"),
        "{errors}"
    );
    assert!(!errors.contains("no project file of the home lists one"));
}

/// The repository of a client holds no file of Hive. The home lists its folder.
#[test]
fn a_repository_that_the_home_lists_is_looked_through_without_a_file_in_it() {
    let desk = seeded();
    desk.lists_the_shop();
    let (code, output, errors) = desk.looks(&["src"]);
    assert!(same(code, ExitCode::SUCCESS), "{errors}");
    assert!(
        output.contains("of AGENTS.md of the project client"),
        "{output}"
    );
    // A repository within it with a file of its own is a project of its own.
    desk.write("shop/part/AGENTS.md", "# Part\n");
    desk.write(
        "shop/part/.hive/project.toml",
        "id = \"019a3c00-0000-7000-8000-000000000007\"\nname = \"part\"\n",
    );
    desk.git_in("shop/part", &["init", "-q", "-b", "main"]);
    desk.git_in("shop/part", &["add", "-A"]);
    desk.git_in("shop/part", &["commit", "-q", "-m", "A part"]);
    let (_, output, errors) = desk.looks(&["part"]);
    assert!(!output.contains("project client"), "{output}{errors}");
}
