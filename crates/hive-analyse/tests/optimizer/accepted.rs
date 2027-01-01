//! An accepted proposal is one commit that holds exactly the shown diff, and a refusal changes
//! nothing.

use hive_analyse::optimizer::Owner;
use hive_analyse::optimizer::git::{Git, GitError};
use hive_analyse::proposals::accept::{self, Accepted, Left, Offered, Refusal};
use hive_analyse::proposals::diff::{self, Diff};
use hive_analyse::proposals::draft::{Draft, Edit};
use hive_analyse::proposals::kept::{Now, Unsaid};
use hive_analyse::proposals::rails::Refused;
use hive_store::blobs::clean::{Clean, Says};
use hive_store::contract::Checked;

use super::world::{Repo, id, instructions};

const TEXT: &str = "# Shop\n\n- One.\n- Two.\n- Three.\n- Four.\n- Five.\n";

const MESSAGE: &str = "Shorten the shop\n\nZoë asked for it.\n";

/// A repository with an instruction file below a folder and another file.
fn shop(word: &str) -> Repo {
    let repo = Repo::new(word);
    repo.git(&["config", "core.autocrlf", "false"]);
    // What the repository says of the messages of others does not hold for those of Hive.
    repo.git(&["config", "i18n.commitEncoding", "ISO-8859-1"]);
    repo.git(&["config", "i18n.logOutputEncoding", "UTF-8"]);
    repo.write("web/AGENTS.md", TEXT);
    repo.write("web/cart.rs", "fn cart() {}\n");
    repo.write("notes.txt", "One\n");
    repo.commit("The shop");
    repo
}

fn offer(repo: &Repo, diff: &Diff) -> Result<Offered, Refusal> {
    accept::offer(&repo.as_hive(), diff, &Clean)
}

fn accept(repo: &Repo, diff: &Offered) -> Result<Accepted, Refusal> {
    accept::accept(&repo.as_hive(), diff, None, MESSAGE, &Clean)
}

/// Whether it would be accepted, told without a write.
fn look(repo: &Repo, diff: &Offered) -> Result<(), Refusal> {
    accept::look(&repo.as_hive(), diff, None, MESSAGE, &Clean)
}

/// What an acceptance left that was stopped.
fn left(repo: &Repo, diff: &Offered) -> Result<Option<Left>, Refusal> {
    accept::left(&repo.as_hive(), diff, MESSAGE)
}

/// The objects that a diff names, and the diff.
fn apart(offered: &Offered) -> (Diff, diff::Objects) {
    let diff = offered.diff().clone();
    let objects = diff.objects.clone().expect("the objects");
    (diff, objects)
}

/// A diff as the log gives it back.
fn read(diff: &Diff) -> Offered {
    Offered::read(&diff.to_string()).expect("it is read")
}

/// The diff that takes the item `Two` away, as it is offered for the file as it stands.
fn offered(repo: &Repo) -> Result<Offered, Refusal> {
    let mut layer = instructions(2, TEXT);
    assert_eq!(layer.owner, Owner::Project(id(2)));
    layer.path = "web/AGENTS.md".into();
    let draft = Draft::new(&layer, &[Edit::removes(3..4)]).expect("a draft");
    offer(repo, draft.diff())
}

/// Everything that a commit could change: the branches with their commits, the index, what differs
/// from it, and the bytes of the file.
fn state(repo: &Repo) -> (String, String, String, Vec<u8>) {
    (
        repo.git(&["for-each-ref"]) + &repo.git(&["reflog"]),
        repo.git(&["ls-files", "-s"]),
        repo.git(&["status", "--porcelain=v2", "--branch"]),
        std::fs::read(repo.root().join("web/AGENTS.md")).unwrap_or_default(),
    )
}

/// Holds that the diff is refused for a reason and that nothing changed. The look before it says the same, but
/// for what only a write meets.
fn refused(repo: &Repo, diff: &Offered, why: &Refusal) {
    let before = state(repo);
    let looked = look(repo, diff);
    if !matches!(why, Refusal::Busy | Refusal::NotWritten(_)) {
        assert_eq!(looked.as_ref().err(), Some(why), "the look: {looked:?}");
    }
    assert_eq!(state(repo), before, "the look changed something");
    let answer = accept(repo, diff);
    assert_eq!(answer.as_ref().err(), Some(why), "{answer:?}");
    assert!(!why.to_string().is_empty());
    assert_eq!(state(repo), before, "{why:?} changed something");
    let left = std::fs::read_dir(repo.root().join("web")).expect("the folder");
    assert!(left.count() <= 2, "a file was left beside the other");
}

/// Accepts the diff and holds the commit to it, by git's own reading of the diff.
fn accepted(repo: &Repo, diff: &Offered) -> String {
    let parent = repo.git(&["rev-parse", "HEAD"]);
    let before = state(repo);
    assert_eq!(look(repo, diff), Ok(()));
    assert_eq!(state(repo), before, "the look changed something");
    let made = accept(repo, diff).unwrap_or_else(|why| panic!("{why}"));
    assert!(made.whole);
    assert!(
        !repo.root().join(".git/index.lock").exists(),
        "the lock is left"
    );
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).trim(), made.commit);
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), parent, "one commit");
    assert_eq!(
        repo.git(&["log", "-1", "--format=%an %s|%b"]).trim(),
        "Ada Shorten the shop|Zoë asked for it."
    );
    // Git applies the diff that was shown to the tree of the parent, in an index of its own, and
    // the tree that it makes is the one of the commit.
    let patch = repo.beside("shown.diff");
    std::fs::write(&patch, diff.to_string()).expect("the diff");
    repo.git(&[
        "worktree",
        "add",
        "-q",
        "--detach",
        "../oracle",
        parent.trim(),
    ]);
    let patch = patch.to_string_lossy().replace('\\', "/");
    repo.git(&[
        "-C",
        "../oracle",
        "apply",
        "--cached",
        "--whitespace=nowarn",
        &patch,
    ]);
    let tree = repo.git(&["-C", "../oracle", "write-tree"]);
    repo.git(&["worktree", "remove", "--force", "../oracle"]);
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
    made.commit
}

#[test]
fn the_commit_is_the_shown_diff_and_the_way_back_gives_the_file() {
    let repo = shop("accepted");
    let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
    let diff = offered(&repo).expect("it is offered");
    assert_eq!(read(diff.diff()), diff);
    accepted(&repo, &diff);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    let file = std::fs::read_to_string(repo.root().join("web/AGENTS.md")).expect("the file");
    assert_eq!(file, TEXT.replace("- Two.\n", ""));

    let back = offer(&repo, &diff.diff().reversed()).expect("the way back is offered");
    assert_eq!(back.diff(), &diff.diff().reversed());
    let taken_back = accept(&repo, &back);
    assert!(taken_back.is_ok(), "{taken_back:?}");
    assert_eq!(repo.git(&["rev-parse", "HEAD^{tree}"]), tree);
}

#[test]
fn what_else_stands_in_the_working_copy_takes_no_part_and_stays() {
    let repo = shop("beside");
    let diff = offered(&repo).expect("it is offered");
    repo.write("web/cart.rs", "fn staged() {}\n");
    repo.git(&["add", "web/cart.rs"]);
    repo.write("web/cart.rs", "fn dirty() {}\n");
    repo.write("notes.txt", "Two\n");
    repo.write("new.txt", "New\n");
    let before = repo.git(&["status", "--porcelain"]);
    let staged = repo.git(&["diff", "--cached"]);
    let commit = accepted(&repo, &diff);
    assert_eq!(repo.git(&["status", "--porcelain"]), before);
    assert_eq!(repo.git(&["diff", "--cached"]), staged);
    let files = repo.git(&["show", "--format=", "--name-only", &commit]);
    assert_eq!(files, "web/AGENTS.md\n");
}

/// A commit of another file moves the branch on, and the diff is still of the file that was shown.
#[test]
fn a_commit_of_another_file_is_no_reason_to_refuse() {
    let repo = shop("moved-on");
    let diff = offered(&repo).expect("it is offered");
    repo.write("notes.txt", "Two\n");
    repo.commit("Another file");
    accepted(&repo, &diff);
}

#[test]
fn a_file_that_changed_since_is_refused_wherever_it_changed() {
    let repo = shop("since");
    let diff = offered(&repo).expect("it is offered");
    // A line far from the hunk: the diff would still apply.
    let other = format!("{TEXT}- Six.\n- Seven.\n");
    repo.write("web/AGENTS.md", &other);
    refused(&repo, &diff, &Refusal::Edited);
    repo.git(&["add", "web/AGENTS.md"]);
    refused(&repo, &diff, &Refusal::Staged);
    repo.commit("The file itself");
    refused(&repo, &diff, &Refusal::ChangedSince);
    std::fs::remove_file(repo.root().join("web/AGENTS.md")).expect("the file goes");
    refused(&repo, &diff, &Refusal::ChangedSince);
    repo.commit("The file is gone");
    refused(&repo, &diff, &Refusal::NotTracked);
}

#[test]
fn another_branch_or_an_unfinished_command_is_refused() {
    let repo = shop("branch");
    let diff = offered(&repo).expect("it is offered");
    repo.git(&["switch", "-q", "-c", "other"]);
    let now = "refs/heads/other".to_owned();
    let shown = "refs/heads/main".to_owned();
    refused(&repo, &diff, &Refusal::OtherBranch { shown, now });
    repo.git(&["switch", "-q", "--detach"]);
    refused(&repo, &diff, &Refusal::NoBranch);
    repo.git(&["switch", "-q", "main"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    std::fs::write(repo.root().join(".git/MERGE_HEAD"), head).expect("a merge begins");
    refused(&repo, &diff, &Refusal::Unfinished("MERGE_HEAD"));
    std::fs::remove_file(repo.root().join(".git/MERGE_HEAD")).expect("it ends");
    // A name and no file, as where the names stand in a table.
    let head = repo.git(&["rev-parse", "HEAD"]);
    for name in ["CHERRY_PICK_HEAD", "REVERT_HEAD"] {
        repo.git(&["update-ref", name, head.trim()]);
        refused(&repo, &diff, &Refusal::Unfinished(name));
        repo.git(&["update-ref", "-d", name]);
    }
    for name in ["rebase-merge", "rebase-apply", "sequencer"] {
        let folder = repo.root().join(".git").join(name);
        std::fs::create_dir(&folder).expect("a command begins");
        refused(&repo, &diff, &Refusal::Unfinished(name));
        std::fs::remove_dir(&folder).expect("it ends");
    }
    accepted(&repo, &diff);
}

/// The file has the same bytes and another mode, which the diff would take back.
#[test]
fn a_file_whose_mode_changed_since_is_refused() {
    let repo = shop("mode");
    let diff = offered(&repo).expect("it is offered");
    repo.git(&["update-index", "--chmod=+x", "web/AGENTS.md"]);
    repo.git(&["commit", "-q", "-m", "It can be run"]);
    refused(&repo, &diff, &Refusal::ChangedSince);
}

/// How a file stands in the last commit, by which a proposal that waits is told from one that fits no more.
#[test]
fn how_a_file_stands_is_what_the_last_commit_holds_on_the_branch_that_is_checked_out() {
    let repo = shop("stands-now");
    let now = |path: &str| accept::now(&repo.as_hive(), path);
    let said = |args: &[&str]| repo.git(args).trim().to_owned();
    let object = said(&["rev-parse", "HEAD:web/AGENTS.md"]);
    let of = |branch: &str, mode: &str| {
        Ok(Some(Now {
            version: object.clone(),
            branch: Some(format!("refs/heads/{branch}")),
            mode: Some(mode.to_owned()),
        }))
    };
    assert_eq!(now("web/AGENTS.md"), of("main", "100644"));
    assert_eq!(now("AGENTS.md"), Ok(None), "no such file");
    // What is not committed is not asked for: accepting it says that.
    repo.write("web/AGENTS.md", "# Another text\n");
    assert_eq!(now("web/AGENTS.md"), of("main", "100644"));
    repo.git(&["checkout", "-q", "--", "web/AGENTS.md"]);
    repo.git(&["checkout", "-q", "-b", "side"]);
    assert_eq!(now("web/AGENTS.md"), of("side", "100644"));
    repo.git(&["update-index", "--chmod=+x", "web/AGENTS.md"]);
    repo.git(&["commit", "-q", "-m", "It runs"]);
    assert_eq!(now("web/AGENTS.md"), of("side", "100755"));
    repo.git(&["checkout", "-q", "--detach"]);
    assert_eq!(now("web/AGENTS.md"), Ok(None), "no branch");

    let empty = Repo::new("stands-now-empty");
    let of_none = accept::now(&empty.as_hive(), "web/AGENTS.md");
    assert_eq!(of_none, Ok(None), "no commit");
    let nowhere = repo.beside("nowhere");
    std::fs::create_dir(&nowhere).expect("a folder");
    let git = Git::new(nowhere).with("GIT_CEILING_DIRECTORIES", repo.beside(""));
    assert_eq!(
        accept::now(&git, "web/AGENTS.md"),
        Err(Unsaid),
        "no repository"
    );
}

/// A linked working copy has the hooks of the repository, and a branch and an index of its own.
#[test]
fn a_linked_working_copy_has_the_hooks_of_its_repository() {
    let repo = shop("linked");
    repo.git(&["worktree", "add", "-q", "-b", "side", "../linked"]);
    let git = hive_analyse::optimizer::git::Git::new(repo.beside("linked"))
        .with("GIT_CONFIG_GLOBAL", repo.beside("settings"))
        .with("GIT_CONFIG_NOSYSTEM", "1");
    let (diff, _) = apart(&offered(&repo).expect("it is offered"));
    let diff = accept::offer(&git, &diff, &Clean).expect("it is offered there");
    let main = repo.git(&["rev-parse", "main"]);
    let folder = repo.root().join(".git/hooks");
    hook(&folder, "pre-commit");
    let answer = accept::accept(&git, &diff, None, MESSAGE, &Clean);
    assert_eq!(answer.err(), Some(Refusal::Hook("pre-commit".into())));
    assert_eq!(repo.git(&["rev-parse", "side"]), main);
    std::fs::remove_file(folder.join("pre-commit")).expect("the hook goes");
    let made = accept::accept(&git, &diff, None, MESSAGE, &Clean).expect("it is accepted");
    assert_eq!(repo.git(&["rev-parse", "side"]).trim(), made.commit);
    assert_eq!(repo.git(&["rev-parse", "main"]), main);
    assert_eq!(
        repo.git(&["-C", "../linked", "status", "--porcelain"]),
        "",
        "its index and its file hold it"
    );
}

/// Nobody says yes to what git then refuses since it does not know in whose name.
#[test]
fn a_repository_that_names_no_author_is_refused_at_the_offer() {
    let repo = shop("nobody");
    let diff = offered(&repo).expect("it is offered");
    std::fs::write(repo.beside("settings"), "[user]\n\tuseConfigOnly = true\n")
        .expect("the settings");
    refused(&repo, &diff, &Refusal::NoAuthor);
    assert_eq!(offered(&repo).err(), Some(Refusal::NoAuthor));
}

/// The person may keep a file of any name beside the other.
#[test]
fn a_file_of_the_person_beside_the_other_stays() {
    let repo = shop("neighbour");
    let diff = offered(&repo).expect("it is offered");
    repo.write("web/AGENTS.md.hive", "mine\n");
    accepted(&repo, &diff);
    let mine = std::fs::read_to_string(repo.root().join("web/AGENTS.md.hive"));
    assert_eq!(mine.expect("it is there"), "mine\n");
}

/// Both are committed, whichever comes first.
#[test]
fn two_proposals_for_two_files_can_be_accepted_at_once() {
    let repo = shop("at-once");
    repo.write("docs/AGENTS.md", TEXT);
    repo.commit("Another file");
    let first = offered(&repo).expect("it is offered");
    let text = first.to_string().replace("web/AGENTS.md", "docs/AGENTS.md");
    let (second, _) = apart(&Offered::read(&text).expect("a diff"));
    let second = offer(&repo, &second).expect("it is offered");
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for diff in [&first, &second] {
            let (repo, start) = (&repo, &start);
            scope.spawn(move || {
                start.wait();
                accept(repo, diff).expect("it is accepted");
            });
        }
    });
    let commits = repo.git(&["rev-list", "--count", "HEAD"]);
    assert_eq!(commits.trim(), "4");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

/// Windows would refuse the step in which the file is replaced.
#[cfg(windows)]
#[test]
fn a_file_that_is_read_only_is_refused_at_the_offer() {
    let repo = shop("read-only");
    let diff = offered(&repo).expect("it is offered");
    let file = repo.root().join("web/AGENTS.md");
    let mut rights = std::fs::metadata(&file).expect("the file").permissions();
    let as_it_was = rights.clone();
    rights.set_readonly(true);
    std::fs::set_permissions(&file, rights).expect("the rights");
    let refusal = Refusal::NotWritten(std::io::ErrorKind::PermissionDenied);
    refused(&repo, &diff, &refusal);
    assert_eq!(offered(&repo).err(), Some(refusal));
    std::fs::set_permissions(&file, as_it_was).expect("the rights");
}

#[cfg(unix)]
#[test]
fn the_file_keeps_its_rights() {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in [0o600, 0o640, 0o666] {
        let repo = shop("rights");
        let file = repo.root().join("web/AGENTS.md");
        let rights = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&file, rights).expect("the rights");
        accepted(&repo, &offered(&repo).expect("it is offered"));
        let is = std::fs::metadata(&file).expect("the file").permissions();
        assert_eq!(is.mode() & 0o777, mode, "{mode:o}");
    }
}

/// Another program does something between two steps: the acceptance is refused, what that program did
/// stays, and nothing else has changed.
#[cfg(unix)]
#[test]
fn what_another_program_does_in_between_is_not_undone() {
    let tried = |word: &str, (command, nth): (&str, usize), does: &str| {
        let repo = shop(word);
        repo.git(&["branch", "other"]);
        let diff = offered(&repo).expect("it is offered");
        let git = repo.as_hive_while(command, nth, does);
        let answer = accept::accept(&git, &diff, None, MESSAGE, &Clean);
        let ran = std::fs::read(repo.beside(&format!("while-{command}-{nth}/count")));
        assert!(ran.is_ok_and(|ran| ran.len() >= 2 * nth), "{word}: it ran");
        assert!(!repo.root().join(".git/index.lock").exists(), "{word}");
        let left = std::fs::read_dir(repo.root().join("web")).expect("the folder");
        assert_eq!(left.count(), 2, "{word}: a file was left");
        let file = std::fs::read_to_string(repo.root().join("web/AGENTS.md"));
        (repo, answer, file.expect("the file"))
    };
    let subjects = |repo: &Repo, name: &str| repo.git(&["log", "--format=%s", name]);

    // The branch gets another commit ahead of this one.
    let commits = r#"$git update-ref refs/heads/main "$($git commit-tree 'HEAD^{tree}' -p HEAD -m Other </dev/null)""#;
    let (repo, answer, file) = tried("moves-the-branch", ("update-ref", 1), commits);
    assert_eq!(answer.err(), Some(Refusal::Busy));
    assert_eq!(
        (subjects(&repo, "main"), &*file),
        ("Other\nThe shop\n".into(), TEXT)
    );
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // Another branch is checked out.
    let switches = "$git symbolic-ref HEAD refs/heads/other";
    let (repo, answer, file) = tried("switches", ("symbolic-ref", 2), switches);
    assert_eq!(answer.err(), Some(Refusal::Busy));
    assert_eq!(
        (subjects(&repo, "main"), &*file),
        ("The shop\n".into(), TEXT)
    );
    assert_eq!(subjects(&repo, "other"), "The shop\n");

    // The person saves the file.
    let saves = "echo '- Mine.' >> web/AGENTS.md";
    let (repo, answer, file) = tried("saves", ("symbolic-ref", 2), saves);
    assert_eq!(answer.err(), Some(Refusal::Edited));
    assert_eq!(file, format!("{TEXT}- Mine.\n"));
    assert_eq!(subjects(&repo, "main"), "The shop\n");

    // The person stages another file.
    let stages = "echo Two > notes.txt; $git add notes.txt </dev/null";
    let (repo, answer, file) = tried("stages", ("update-index", 1), stages);
    assert_eq!(answer.err(), Some(Refusal::Busy));
    assert_eq!(
        (subjects(&repo, "main"), &*file),
        ("The shop\n".into(), TEXT)
    );
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]),
        "notes.txt\n"
    );

    // The commit is not the one that was asked for.
    let other = r#"set -- commit-tree "$($git rev-parse 'HEAD^{tree}')" -p HEAD"#;
    let (repo, answer, file) = tried("another-commit", ("commit-tree", 1), other);
    assert_eq!(answer.err(), Some(Refusal::NotTheDiff));
    assert_eq!(
        (subjects(&repo, "main"), &*file),
        ("The shop\n".into(), TEXT)
    );
}

/// Writes a hook that would change the commit.
fn hook(folder: &std::path::Path, name: &str) {
    std::fs::create_dir_all(folder).expect("the folder of hooks");
    let at = folder.join(name);
    std::fs::write(
        &at,
        "#!/bin/sh\necho more >> notes.txt\ngit add notes.txt\n",
    )
    .expect("a hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&at, mode).expect("the hook can be run");
    }
}

#[test]
fn a_repository_whose_hooks_judge_a_commit_is_refused_by_the_name_of_the_hook() {
    let repo = shop("hooks");
    let diff = offered(&repo).expect("it is offered");
    let folder = repo.root().join(".git/hooks");
    for name in [
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "reference-transaction",
    ] {
        hook(&folder, name);
        // `state` runs git as a person does, whose hooks must not run while the test looks.
        refused(&repo, &diff, &Refusal::Hook(name.into()));
        std::fs::remove_file(folder.join(name)).expect("the hook goes");
    }
    repo.git(&["config", "core.hooksPath", "tools/hooks"]);
    std::fs::write(repo.root().join(".git/info/exclude"), "tools\n").expect("the exclusions");
    hook(&repo.root().join("tools/hooks"), "pre-commit");
    refused(&repo, &diff, &Refusal::Hook("pre-commit".into()));
    repo.git(&["config", "core.hooksPath", "//host/share"]);
    // Git as a person runs it would ask the share, so the test does not run it here.
    let answer = accept(&repo, &diff);
    assert_eq!(answer.err(), Some(Refusal::Hook("core.hooksPath".into())));
    repo.git(&["config", "--unset", "core.hooksPath"]);
    repo.git(&["config", "hook.format.command", "true"]);
    refused(&repo, &diff, &Refusal::Hook("hook.format.command".into()));
    repo.git(&["config", "--unset", "hook.format.command"]);

    hook(&folder, "post-commit");
    hook(&folder, "pre-commit.sample");
    accepted(&repo, &diff);
    let notes = std::fs::read_to_string(repo.root().join("notes.txt")).expect("the notes");
    assert_eq!(notes, "One\n", "a hook ran");
}

#[test]
fn a_repository_that_signs_its_commits_is_refused() {
    let repo = shop("signs");
    let diff = offered(&repo).expect("it is offered");
    repo.git(&["config", "commit.gpgSign", "true"]);
    refused(&repo, &diff, &Refusal::Signs);
    assert_eq!(
        offered(&repo).err(),
        Some(Refusal::Signs),
        "nobody is asked"
    );
}

#[test]
fn a_file_with_a_filter_is_refused_and_its_filter_is_not_run() {
    let repo = shop("filter");
    let diff = offered(&repo).expect("it is offered");
    let ran = repo.beside("ran").to_string_lossy().replace('\\', "/");
    repo.git(&[
        "config",
        "filter.trap.clean",
        &format!("echo x >> '{ran}'; cat"),
    ]);
    repo.git(&[
        "config",
        "filter.trap.smudge",
        &format!("echo x >> '{ran}'; cat"),
    ]);
    for (attribute, name) in [
        ("filter=trap", "filter"),
        ("ident", "ident"),
        ("working-tree-encoding=UTF-16", "working-tree-encoding"),
    ] {
        std::fs::write(
            repo.root().join(".git/info/attributes"),
            format!("AGENTS.md {attribute}\n"),
        )
        .expect("the attributes");
        let answer = accept(&repo, &diff);
        assert_eq!(answer.err(), Some(Refusal::Filtered(name)));
        assert_eq!(offered(&repo).err(), Some(Refusal::Filtered(name)));
        assert!(!repo.beside("ran").exists(), "the filter ran");
    }
}

/// The working copy keeps the line ends that it has, and git those that it holds.
#[test]
fn the_ends_of_the_lines_stay_in_both_places() {
    let with_cr = TEXT.replace('\n', "\r\n");
    let read =
        |repo: &Repo| std::fs::read_to_string(repo.root().join("web/AGENTS.md")).expect("the file");
    let held = |repo: &Repo| repo.git(&["cat-file", "blob", "HEAD:web/AGENTS.md"]);

    let repo = shop("crlf-in-the-copy");
    repo.git(&["config", "core.autocrlf", "true"]);
    repo.write("web/AGENTS.md", &with_cr);
    accepted(&repo, &offered(&repo).expect("it is offered"));
    assert_eq!(held(&repo), TEXT.replace("- Two.\n", ""));
    assert_eq!(read(&repo), with_cr.replace("- Two.\r\n", ""));
    assert_eq!(repo.git(&["status", "--porcelain"]), "");

    // Ends of both sorts are a change of the file.
    repo.write(
        "web/AGENTS.md",
        &TEXT.replace("- Two.\n", "").replacen('\n', "\r\n", 1),
    );
    let layer = instructions(2, &TEXT.replace("- Two.\n", ""));
    let draft = Draft::new(&layer, &[Edit::removes(3..4)]).expect("a draft");
    let mut diff = draft.diff().clone();
    diff.path = "web/AGENTS.md".into();
    assert_eq!(offer(&repo, &diff).err(), Some(Refusal::Edited));

    // A file that git holds with CR LF is one whose diff shows them.
    let repo = shop("crlf-in-git");
    repo.write("web/AGENTS.md", &with_cr);
    repo.commit("Other ends");
    assert_eq!(offered(&repo).err(), Some(Refusal::ChangedSince));
    let mut layer = instructions(2, &with_cr);
    layer.path = "web/AGENTS.md".into();
    let draft = Draft::new(&layer, &[Edit::removes(3..4)]).expect("a draft");
    let diff = offer(&repo, draft.diff()).expect("it is offered");
    // One CR more before each LF is no way in which git would write it.
    repo.write("web/AGENTS.md", &with_cr.replace('\n', "\r\n"));
    refused(&repo, &diff, &Refusal::Edited);
    repo.write("web/AGENTS.md", &with_cr);
    accepted(&repo, &diff);
    assert_eq!(held(&repo), with_cr.replace("- Two.\r\n", ""));
    assert_eq!(read(&repo), held(&repo));
}

/// Another command of git holds the index, or the name of the branch: nothing has changed.
#[test]
fn a_step_that_fails_takes_back_those_before_it() {
    let repo = shop("locked");
    let diff = offered(&repo).expect("it is offered");
    let before = state(&repo);
    let lock = repo.root().join(".git/index.lock");
    std::fs::write(&lock, "").expect("the lock");
    assert_eq!(left(&repo, &diff), Ok(None), "it is the lock of another");
    assert_eq!(accept(&repo, &diff).err(), Some(Refusal::Busy));
    assert_eq!(std::fs::read(&lock).expect("the lock of another"), b"");
    std::fs::remove_file(&lock).expect("the lock goes");
    assert_eq!(state(&repo), before, "the index was locked");

    let branch = repo.root().join(".git/refs/heads/main.lock");
    std::fs::write(&branch, "").expect("the lock");
    let answer = accept(&repo, &diff);
    assert!(matches!(answer, Err(Refusal::Git(_))), "{answer:?}");
    std::fs::remove_file(&branch).expect("the lock goes");
    assert_eq!(state(&repo), before, "the branch was locked");
    assert!(!lock.exists());
    accepted(&repo, &diff);
}

/// A process that is killed leaves the steps before undone and undoable: the same diff goes on.
#[test]
fn a_killed_acceptance_is_finished_by_the_next() {
    let index = |repo: &Repo| repo.root().join(".git/index");
    let lock = |repo: &Repo| repo.root().join(".git/index.lock");
    let new_file = TEXT.replace("- Two.\n", "");

    for steps in 0..4 {
        let repo = shop("killed");
        let diff = offered(&repo).expect("it is offered");
        let beside = repo.root().join("web/.AGENTS.md.hive-writes.tmp");
        std::fs::write(beside, "half of").expect("a file beside");
        std::fs::write(repo.root().join(".git/index.hive"), "half of").expect("an index beside");
        // The lock with the new index, as the first step takes it.
        let old = std::fs::read(index(&repo)).expect("the index");
        let objects = apart(&diff).1;
        repo.write("web/other", &new_file);
        repo.git(&["hash-object", "-w", "web/other"]);
        std::fs::remove_file(repo.root().join("web/other")).expect("it goes");
        let info = format!("{},{},web/AGENTS.md", objects.mode, objects.is);
        if steps > 0 {
            repo.git(&["update-index", "--cacheinfo", &info]);
            std::fs::rename(index(&repo), repo.root().join(".git/index.lock")).expect("the lock");
            std::fs::write(index(&repo), &old).expect("the index");
        }
        if steps > 1 {
            repo.write("web/AGENTS.md", &new_file);
        }
        if steps > 2 {
            commit_beside(&repo, &new_file);
        }
        assert_eq!(look(&repo, &diff), Ok(()), "{steps}");
        let before = (state(&repo), std::fs::read(lock(&repo)).ok());
        let stands = left(&repo, &diff).expect("it is told");
        assert_eq!((state(&repo), std::fs::read(lock(&repo)).ok()), before);
        assert!(!repo.root().join(".git/index.hive").exists() || steps == 0);
        let made = accept(&repo, &diff).unwrap_or_else(|why| panic!("{steps}: {why}"));
        let expected = match steps {
            0 => None,
            1 | 2 => Some(Left::Lock(repo.root().join(".git").join("index.lock"))),
            _ => Some(Left::Commit {
                commit: made.commit.clone(),
                lock: Some(repo.root().join(".git").join("index.lock")),
            }),
        };
        assert_eq!(stands, expected, "{steps}");
        assert!(made.whole, "{steps}");
        assert_eq!(repo.git(&["rev-parse", "HEAD"]).trim(), made.commit);
        assert_eq!(
            repo.git(&["rev-list", "--count", "HEAD"]).trim(),
            "2",
            "one commit"
        );
        assert_eq!(repo.git(&["status", "--porcelain"]), "", "{steps}");
        assert!(!repo.root().join(".git/index.lock").exists());
        let again = accept(&repo, &diff).expect("it is there");
        assert_eq!(again, made, "accepted once more, it is the same commit");
    }
}

/// What an acceptance left is asked of the branch of the diff, whatever is checked out and whatever else would
/// refuse the change today, and only a commit that stands is told.
#[test]
fn a_commit_that_nobody_recorded_is_told_until_it_is_taken_back() {
    let repo = shop("left");
    let diff = offered(&repo).expect("it is offered");
    assert_eq!(left(&repo, &diff), Ok(None), "none was begun");
    let made = accept(&repo, &diff).expect("the commit");
    let commit = Ok(Some(Left::Commit {
        commit: made.commit,
        lock: None,
    }));
    assert_eq!(left(&repo, &diff), commit);

    repo.write("notes.txt", "Two\n");
    repo.commit("Another file");
    assert_eq!(
        left(&repo, &diff),
        commit,
        "a later commit changed another file"
    );
    repo.git(&["checkout", "-q", "-b", "other", "HEAD~2"]);
    assert_eq!(left(&repo, &diff), commit, "another branch is checked out");
    repo.git(&["checkout", "-q", "--detach"]);
    assert_eq!(left(&repo, &diff), commit, "no branch is checked out");
    repo.git(&["checkout", "-q", "main"]);
    std::fs::write(
        repo.root().join(".git/MERGE_HEAD"),
        repo.git(&["rev-parse", "other"]),
    )
    .expect("a merge");
    std::fs::write(repo.root().join(".git/index.lock"), "").expect("the lock of another");
    assert_eq!(left(&repo, &diff), commit, "git is at work");
    std::fs::remove_file(repo.root().join(".git/index.lock")).expect("the lock goes");
    std::fs::remove_file(repo.root().join(".git/MERGE_HEAD")).expect("it goes");

    repo.git(&["revert", "--no-edit", "HEAD~1"]);
    assert_eq!(left(&repo, &diff), Ok(None), "it was taken back");
    repo.git(&["checkout", "-q", "other"]);
    repo.git(&["branch", "-q", "-D", "main"]);
    assert_eq!(left(&repo, &diff), Ok(None), "its branch is gone");
}

/// A repository that git does not read is told apart from a git that gives no answer in its time: nobody accepts
/// anything in the first, and of the second nobody can say what stands there.
#[test]
fn a_repository_that_git_does_not_read_is_told_apart_from_a_git_that_is_late() {
    let repo = shop("unread");
    let diff = offered(&repo).expect("it is offered");
    accept(&repo, &diff).expect("the commit");
    let late = repo.as_hive().within(std::time::Duration::ZERO);
    let late = accept::left(&late.expect("a pass"), &diff, MESSAGE);
    assert!(
        matches!(late, Err(Refusal::Git(GitError::Late(_)))),
        "{late:?}"
    );
    std::fs::write(repo.root().join(".git/config"), "[core").expect("the settings");
    let unread = left(&repo, &diff);
    assert!(
        matches!(unread, Ok(Some(Left::Unread(GitError::Failed { .. })))),
        "{unread:?}"
    );
    std::fs::rename(repo.root().join(".git"), repo.beside("git")).expect("it goes");
    assert_eq!(left(&repo, &diff), Ok(None), "no repository is there");
}

/// The person staged the file and another command of git holds the index: that is no acceptance either, and no
/// trouble of git.
#[test]
fn a_staged_file_behind_the_lock_of_another_is_no_acceptance() {
    let repo = shop("staged");
    let diff = offered(&repo).expect("it is offered");
    repo.write("web/AGENTS.md", &TEXT.replace("Two", "Second"));
    repo.git(&["add", "web/AGENTS.md"]);
    let lock = repo.root().join(".git/index.lock");
    std::fs::write(&lock, "").expect("the lock");
    assert_eq!(left(&repo, &diff), Ok(None));
    assert_eq!(std::fs::read(&lock).expect("the lock of another"), b"");
    assert!(!repo.root().join(".git/index.hive").exists());
}

/// Git is ended as it writes the index that is held against the lock of another command. What it had begun goes.
#[test]
fn a_git_that_is_ended_over_the_index_beside_leaves_nothing_of_it() {
    let repo = shop("ended");
    let diff = offered(&repo).expect("it is offered");
    let of = |name: &str| repo.root().join(".git").join(name);
    let (lock, made, begun) = (of("index.lock"), of("index.hive"), of("index.hive.lock"));
    std::fs::write(&lock, "").expect("the lock of another");
    let (beside, leaves) = (made.clone(), begun.clone());
    let git = repo.as_hive().until(move || {
        let is_made = beside.exists();
        if is_made {
            std::fs::write(&leaves, "").expect("its lock");
        }
        is_made
    });
    let answer = accept::left(&git, &diff, MESSAGE);
    assert!(
        matches!(answer, Err(Refusal::Git(GitError::Late(_)))),
        "{answer:?}"
    );
    assert_eq!((made.exists(), begun.exists()), (false, false));
    assert_eq!(std::fs::read(&lock).expect("the lock of another"), b"");
}

/// Git loses an object while the commit is held against the diff. That is an error of git, and says nothing of
/// whose commit it is.
#[cfg(unix)]
#[test]
fn an_error_of_git_is_not_the_change_of_somebody_else() {
    let repo = shop("lost");
    let diff = offered(&repo).expect("it is offered");
    let made = accept(&repo, &diff).expect("the commit");
    let tree = repo.git(&["rev-parse", "HEAD~1^{tree}"]);
    let (folder, name) = tree.trim().split_at(2);
    let object = repo.root().join(".git/objects").join(folder).join(name);
    let kept = repo.beside("kept");
    let does = format!("mv '{}' '{}'", object.display(), kept.display());
    // The first one reads the message, and the second one the trees.
    let git = repo.as_hive_while("cat-file", 2, &does);
    let answer = accept::left(&git, &diff, MESSAGE);
    assert!(kept.exists(), "it went in between");
    assert!(
        matches!(answer, Err(Refusal::Git(GitError::Failed { .. }))),
        "{answer:?}"
    );
    std::fs::rename(&kept, &object).expect("it comes back");
    let commit = made.commit;
    let stands = Some(Left::Commit { commit, lock: None });
    assert_eq!(left(&repo, &diff), Ok(stands));
}

/// A commit of the change as an acceptance makes it, with the index and the working copy as they were.
fn commit_beside(repo: &Repo, text: &str) {
    repo.write("web/AGENTS.md", text);
    let index = repo.beside("index").to_string_lossy().replace('\\', "/");
    std::fs::copy(repo.root().join(".git/index"), repo.beside("index")).expect("an index");
    let setting = format!(
        "alias.beside=!GIT_INDEX_FILE='{index}' git add web/AGENTS.md && GIT_INDEX_FILE='{index}' git write-tree"
    );
    let tree = repo.git(&["-c", &setting, "beside"]);
    let message = repo.beside("message");
    std::fs::write(&message, MESSAGE).expect("the message");
    let message = message.to_string_lossy().replace('\\', "/");
    let commit = repo.git(&["commit-tree", tree.trim(), "-p", "HEAD", "-F", &message]);
    repo.git(&["update-ref", "HEAD", commit.trim()]);
}

/// The same change made by somebody else is not Hive's own commit.
#[test]
fn the_same_change_in_another_commit_is_one_of_somebody_else() {
    let repo = shop("by-hand");
    let diff = offered(&repo).expect("it is offered");
    repo.write("web/AGENTS.md", &TEXT.replace("- Two.\n", ""));
    repo.commit("By hand");
    refused(&repo, &diff, &Refusal::ChangedSince);
    assert_eq!(left(&repo, &diff), Ok(None));
}

#[test]
fn a_file_that_git_is_told_not_to_look_at_is_refused() {
    let repo = shop("flags");
    let diff = offered(&repo).expect("it is offered");
    for flag in ["skip-worktree", "assume-unchanged"] {
        repo.git(&["update-index", &format!("--{flag}"), "web/AGENTS.md"]);
        refused(&repo, &diff, &Refusal::Flagged);
        assert_eq!(offered(&repo).err(), Some(Refusal::Flagged));
        repo.git(&["update-index", &format!("--no-{flag}"), "web/AGENTS.md"]);
    }
    accepted(&repo, &diff);
}

/// Whoever made the diff, and whatever stood in the file when it was made: the rails hold over the
/// file as it is when the diff is accepted.
#[test]
fn a_diff_of_another_door_passes_the_same_rails() {
    let repo = shop("rails");
    let (diff, objects) = apart(&offered(&repo).expect("it is offered"));
    let shown = diff.to_string();
    let with_handle = shown.replace("- Two.", "- Use vault:shop/registry.");
    let handle = Offered::read(&with_handle).expect("it is read");

    repo.write(
        "web/AGENTS.md",
        &TEXT.replace("- One.", "- One. <!-- hive:pin -->"),
    );
    repo.commit("A pin");
    let pinned = shown.replace("- One.", "- One. <!-- hive:pin -->");
    let mut pinned = Diff::parse(&pinned).expect("a diff");
    let was = repo.git(&["rev-parse", "HEAD:web/AGENTS.md"]);
    pinned.objects = Some(diff::Objects {
        was: was.trim().into(),
        ..objects.clone()
    });
    refused(&repo, &read(&pinned), &Refusal::Rail(Refused::Pinned));
    assert_eq!(
        offer(&repo, &pinned).err(),
        Some(Refusal::Rail(Refused::Pinned))
    );

    repo.write(
        "web/AGENTS.md",
        &TEXT.replace("- Two.", "- Use vault:shop/registry."),
    );
    repo.commit("A handle");
    let was = repo.git(&["rev-parse", "HEAD:web/AGENTS.md"]);
    let mut handle = handle.diff().clone();
    handle.objects = Some(diff::Objects {
        was: was.trim().into(),
        ..objects
    });
    refused(&repo, &read(&handle), &Refusal::Rail(Refused::Handle));

    let repo = shop("rails-of-the-text");
    let diff = offered(&repo).expect("it is offered");
    let masks = |body: &[u8]| {
        let text = String::from_utf8_lossy(body).replace("Three", "[..]");
        Checked::Rewritten(text.into_bytes())
    };
    let answer = accept::accept(&repo.as_hive(), &diff, None, MESSAGE, &Says(masks));
    assert_eq!(answer.err(), Some(Refusal::Rail(Refused::Masked)));
    let code = diff.to_string().replace("AGENTS.md", "cart.rs");
    let code = Offered::read(&code).expect("it is read");
    let answer = accept(&repo, &code);
    assert_eq!(
        answer.err(),
        Some(Refusal::ChangedSince),
        "it is another file"
    );
    let answer = offer(&repo, code.diff());
    assert_eq!(answer.err(), Some(Refusal::Rail(Refused::NoInstructions)));
}

#[test]
fn a_diff_that_was_not_offered_or_is_of_no_repository_is_refused() {
    let repo = shop("not-offered");
    let (mut diff, objects) = apart(&offered(&repo).expect("it is offered"));
    let folder = hive_analyse::optimizer::git::Git::new(repo.root().join("web"));
    let answer = accept::offer(&folder, &diff, &Clean);
    assert!(matches!(answer, Err(Refusal::Git(_))));
    diff.objects = Some(diff::Objects {
        is: objects.was.clone(),
        ..objects
    });
    refused(&repo, &read(&diff), &Refusal::NotTheDiff);
    diff.objects = None;
    assert_eq!(Offered::read(&diff.to_string()), None);
}

#[cfg(unix)]
#[test]
fn a_link_is_no_plain_file() {
    let repo = shop("link");
    let diff = offered(&repo).expect("it is offered");
    let web = repo.root().join("web");
    std::fs::rename(&web, repo.beside("elsewhere")).expect("the folder moves");
    std::os::unix::fs::symlink(repo.beside("elsewhere"), &web).expect("a link");
    let answer = accept(&repo, &diff);
    assert_eq!(answer.err(), Some(Refusal::NoPlainFile));
}
