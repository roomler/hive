//! A repository with a history, and the layers of the projects around it.

use std::path::{Path, PathBuf};

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::{Layer, LayerSort, Owner};
use hive_core::spine::{Project, ProjectFields};
use hive_store::blobs::clean::Clean;
use hive_testkit::runner::home::Home;

/// An id by its number.
pub fn id<T: std::str::FromStr<Err: std::fmt::Debug>>(n: usize) -> T {
    let text = format!("019af463-8f9b-7001-8203-{n:012x}");
    text.parse().expect("an id")
}

/// A project by its number and its name, below another.
pub fn project(n: usize, name: &str, parent: Option<usize>) -> Project {
    let fields = ProjectFields {
        id: id(n),
        name: name.parse().expect("a name"),
        parent: parent.map(id),
        sealed: false,
    };
    Project::new(fields).expect("a project")
}

/// The file `AGENTS.md` of a project.
pub fn instructions(n: usize, text: &str) -> Layer {
    let owner = Owner::Project(id(n));
    let bytes = text.as_bytes().to_vec();
    Layer::read(owner, LayerSort::Instructions, "AGENTS.md", bytes, &Clean).expect("a layer")
}

/// A repository in a folder of a test, with no setting of the machine that runs it.
pub struct Repo {
    home: Home,
}

impl Repo {
    /// A repository with no commit yet, on the branch `main`.
    pub fn new(word: &str) -> Self {
        let home = Home::new(word).expect("a folder");
        std::fs::create_dir(home.folder().join("repo")).expect("a folder");
        let settings = "[user]\n\tname = Ada\n\temail = ada@example.com\n";
        std::fs::write(home.folder().join("settings"), settings).expect("the settings");
        let repo = Self { home };
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    /// The root of the working copy.
    pub fn root(&self) -> PathBuf {
        self.home.folder().join("repo")
    }

    /// A path beside the repository.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.home.folder().join(name)
    }

    /// Git as Hive runs it, with the settings of the test in place of those of the machine.
    pub fn as_hive(&self) -> Git {
        Git::new(self.root())
            .with("GIT_CONFIG_GLOBAL", self.beside("settings"))
            .with("GIT_CONFIG_NOSYSTEM", "1")
    }

    /// Runs git as a person does, with every setting of the repository, and gives what it printed.
    pub fn git(&self, args: &[&str]) -> String {
        let mut command = std::process::Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        let output = command
            .args(args)
            .current_dir(self.root())
            .env("GIT_CONFIG_GLOBAL", self.beside("settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git starts");
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "git {args:?}: {said}");
        String::from_utf8(output.stdout).expect("git prints text")
    }

    /// Writes a file of the working copy.
    pub fn write(&self, path: &str, text: &str) {
        let at = self.root().join(path);
        let folder = at.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).expect("a folder");
        std::fs::write(at, text).expect("a file");
    }

    /// Commits everything as it stands, and gives the id of the commit.
    pub fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }
}
