//! A person's folders with one repository, for the tests of what reads them.

use std::path::{Path, PathBuf};

use hive_analyse::optimizer::git::Git;
use hive_api::server::Answer;
use hive_core::clock::Draw;
use hive_core::time::Timestamp;
use hive_store::ingest::Home as Ids;
use hive_testkit::mock_api::check::{Example, ExampleAnswer, ExampleRequest, held_to_route};
use hive_testkit::runner::home::Home;

use crate::daemon::ids::kept;

/// Holds an answer to the type that the contract gives its route, as the check of the test kit holds the
/// examples. The mock of the kit has no proposal, so no example of it holds one.
pub(crate) fn of_the_contract(route: &str, answer: &Answer) {
    let example = Example {
        route: route.to_owned(),
        log: String::new(),
        request: ExampleRequest {
            method: "GET".to_owned(),
            target: String::new(),
            body: None,
        },
        answer: ExampleAnswer {
            status: answer.status,
            body: serde_json::from_slice(&answer.body).expect("a body of JSON"),
        },
    };
    held_to_route(&example).unwrap_or_else(|why| panic!("{route}: {why}"));
}

/// A person with a home, a folder of the harness and one repository, `shop`.
pub(crate) struct Desk(Home);

impl Desk {
    pub(crate) fn new() -> Self {
        let desk = Self(Home::new("look").expect("a folder"));
        for folder in ["home", "harness", "person", "shop/.hive"] {
            std::fs::create_dir_all(desk.at(folder)).expect("a folder");
        }
        let settings = "[user]\n\tname = Ada\n\temail = ada@example.com\n";
        std::fs::write(desk.at("settings"), settings).expect("the settings");
        desk.write(
            "shop/.hive/project.toml",
            "id = \"019a3c00-0000-7000-8000-000000000006\"\nname = \"shop\"\n",
        );
        desk.git(&["init", "-q", "-b", "main"]);
        desk
    }

    pub(crate) fn at(&self, path: &str) -> PathBuf {
        self.0.folder().join(path)
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let at = self.at(path);
        std::fs::create_dir_all(at.parent().expect("a folder")).expect("a folder");
        std::fs::write(at, text).expect("a file");
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        self.git_in("shop", args)
    }

    pub(crate) fn git_in(&self, folder: &str, args: &[&str]) -> String {
        let mut command = std::process::Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        let ran = command
            .args(args)
            .current_dir(self.at(folder))
            .env("GIT_CONFIG_GLOBAL", self.at("settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git starts");
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(ran.status.success(), "git {args:?}: {said}");
        String::from_utf8(ran.stdout).expect("git prints text")
    }

    /// Git as Hive asks it, with the settings of the desk alone.
    pub(crate) fn as_hive(&self, folder: &Path) -> Git {
        Git::new(folder)
            .with("GIT_CONFIG_GLOBAL", self.at("settings"))
            .with("GIT_CONFIG_NOSYSTEM", "1")
    }

    /// Takes the file of Hive out of the repository, and has the home list it as the project `client`.
    pub(crate) fn lists_the_shop(&self) {
        std::fs::remove_dir_all(self.at("shop/.hive")).expect("the folder goes");
        self.commit();
        let shop = self.at("shop");
        let text = format!(
            "id = \"019a3c00-0000-7000-8000-000000000008\"\n\n[[workspace]]\npath = {:?}\n",
            shop.to_str().expect("a text")
        );
        self.write("home/projects/client/project.toml", &text);
        self.ids();
    }

    /// The ids of the home, which its first start would make.
    pub(crate) fn ids(&self) -> Ids {
        let at = Timestamp::from_unix_millis(1_900_000_000_000).expect("a time");
        kept(&self.at("home"), || Ok(Draw::given(at, [37; 10]))).expect("the ids of the home")
    }

    pub(crate) fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "As it stands"]);
    }
}
