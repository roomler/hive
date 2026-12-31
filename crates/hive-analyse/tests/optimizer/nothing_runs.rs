//! A repository that names programs in its settings has none of them run by Hive.

use hive_analyse::optimizer::stale::{Repository, Stands};
use hive_analyse::optimizer::tracked::Tracked;
use hive_analyse::proposals::accept::{accept, offer};
use hive_analyse::proposals::draft::{Draft, Edit};
use hive_store::blobs::clean::Clean;

use super::world::{Repo, instructions};

/// The settings by which a repository names a program that git runs while it reads.
const NAMED: &[&str] = &[
    "core.fsmonitor",
    "diff.external",
    "diff.shown.textconv",
    "gpg.program",
];

/// A repository whose settings name a program for each of [`NAMED`], which has a hook for each write
/// of the index, and which holds another whose settings name a program for a diff. The
/// program writes a file beside the repository when it runs.
fn trapped(word: &str) -> Repo {
    let repo = Repo::new(word);
    repo.write(".gitattributes", "*.rs diff=shown\n");
    repo.write("src/cart.rs", "fn load_all() {}\n");
    repo.write("AGENTS.md", "Two\n");
    let below = |text: &str| {
        repo.write("lib/list.rs", text);
        repo.git(&["-C", "lib", "add", "-A"]);
        repo.git(&["-C", "lib", "commit", "-q", "-m", "List"]);
    };
    repo.write("lib/.gitattributes", "*.rs diff=shown\n");
    repo.git(&["init", "-q", "-b", "main", "lib"]);
    below("fn one() {}\n");
    repo.commit("One");
    // A commit that says it is signed, so that a check of its signature has something to read.
    repo.write("src/cart.rs", "fn other() {}\n");
    below("fn two() {}\n");
    repo.git(&["add", "-A"]);
    let tree = repo.git(&["write-tree"]);
    let parent = repo.git(&["rev-parse", "HEAD"]);
    let object = format!(
        "tree {}\nparent {}\nauthor Ada <ada@example.com> 1893456000 +0000\n\
         committer Ada <ada@example.com> 1893456000 +0000\n\
         gpgsig -----BEGIN PGP SIGNATURE-----\n \n eA==\n -----END PGP SIGNATURE-----\n\nTwo\n",
        tree.trim(),
        parent.trim()
    );
    let path = repo.beside("commit");
    std::fs::write(&path, object).expect("the text of a commit");
    let path = path.to_string_lossy().replace('\\', "/");
    let commit = repo.git(&["hash-object", "-t", "commit", "-w", "--no-filters", &path]);
    repo.git(&["update-ref", "HEAD", commit.trim()]);

    let ran = repo.beside("ran").to_string_lossy().replace('\\', "/");
    let trap = repo.beside("trap.sh");
    std::fs::write(&trap, format!("#!/bin/sh\necho ran >> '{ran}'\n")).expect("the trap");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&trap, mode).expect("the trap can be run");
    }
    let hooks = repo.root().join(".git/hooks");
    std::fs::create_dir_all(&hooks).expect("the folder of hooks");
    std::fs::copy(&trap, hooks.join("post-index-change")).expect("the hook");
    let trap = trap.to_string_lossy().replace('\\', "/");
    for name in NAMED {
        repo.git(&["config", name, &trap]);
    }
    repo.git(&["config", "log.showSignature", "true"]);
    repo.git(&["config", "diff.submodule", "diff"]);
    repo.git(&["-C", "lib", "config", "diff.shown.command", &trap]);
    repo
}

#[test]
fn a_program_that_the_repository_names_is_not_run() {
    let repo = trapped("trapped");
    let ran = repo.beside("ran");
    let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
    assert!(matches!(tracked.word("load_all"), Stands::Gone { .. }));
    assert_eq!(tracked.path("", "src/never.rs"), Stands::Unknown);

    let draft = Draft::new(&instructions(2, "Two\n"), &[Edit::removes(0..1)]);
    let diff = draft.expect("a draft").diff().clone();
    let diff = offer(&repo.as_hive(), &diff, &Clean).expect("it is offered");
    accept(&repo.as_hive(), &diff, None, "Empty it", &Clean).expect("it is committed");
    assert!(
        !ran.exists(),
        "Hive ran a program that the repository names"
    );
    repo.git(&["update-ref", "HEAD", "HEAD~1"]);

    // Git as a person runs it does run them, so the trap is one.
    let alone = [
        "-c",
        "core.fsmonitor=false",
        "-c",
        "log.showSignature=false",
        "-c",
        "diff.submodule=short",
    ];
    let signed = ["-c", "core.fsmonitor=false"];
    // Nothing of the repository itself runs here, only what the settings of the one below it name.
    let below = [
        "-c",
        "diff.submodule=diff",
        "show",
        "-U0",
        "--no-ext-diff",
        "--no-textconv",
    ];
    for args in [
        vec!["-c", "core.hooksPath=/dev/null", "status"],
        [&alone[..], &["update-index", "--force-write-index"]].concat(),
        [&alone[..], &["diff", "HEAD~1", "HEAD"]].concat(),
        [&alone[..], &["log", "-p", "-1"]].concat(),
        [&signed[..], &["log", "-1"]].concat(),
        [&alone[..], &below].concat(),
    ] {
        let _ = std::fs::remove_file(&ran);
        repo.git(&args);
        assert!(
            ran.exists(),
            "git {args:?} ran no program: the trap is none"
        );
    }
}
