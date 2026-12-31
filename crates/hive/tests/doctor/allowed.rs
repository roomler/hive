//! A text and a file that `sanitizer.toml` allows and to which the person did not say yes, as the check of the vault says
//! it with the daemon of the home, which knows each yes.

use std::fs;
use std::time::Duration;

use hive::cli::client::Client;
use hive::doctor::report::{Check, Id, State};
use hive::sanitizer::allowed::AllowKey;
use hive_api::contract::views::ProjectPage;
use hive_core::clock::SeededEntropy;

use super::seeded::{Clean, Put};

/// The most that the test waits for an answer, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// The check of the vault of this home.
fn vault_of(clean: &Clean) -> Check {
    let mut checks = clean.report().checks.into_iter();
    let vault = checks.find(|check| check.id == Id::Vault);
    vault.expect("each check runs")
}

/// The check names the line of each entry, and says what to do. An entry for the sessions of no project is named as one.
#[test]
fn an_allowed_text_and_an_allowed_file_without_a_yes_warn_with_their_lines() {
    let clean = Clean::new(true, Put::Linked);
    let entry = format!(
        "# mine\n\n[[allow]]\npattern = \"github-token\"\nprint = \"{}\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a test\"\n\n[[allow_file]]\npath = \"/srv/shop/.env.test\"\nproject = \"019af463-8f9b-7000-8000-000000000061\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a test\"\n",
        "0".repeat(64)
    );
    let file = clean.home().join("sanitizer.toml");
    fs::write(&file, &entry).expect("the file of the sanitizer");
    // The home has no key yet, by which the daemon asks.
    let keyless = vault_of(&clean);
    assert_eq!(keyless.state, State::Warn, "{keyless:?}");
    assert!(keyless.says.contains("`sanitizer.key`"), "{keyless:?}");
    AllowKey::made(&clean.home(), &SeededEntropy::new(7)).expect("a key");
    let vault = vault_of(&clean);
    assert_eq!(vault.state, State::Warn, "{vault:?}");
    for line in [3, 9] {
        let says = format!("at line {line} has no yes of the person");
        assert!(vault.says.contains(&says), "{says}: {vault:?}");
    }
    let advice = vault.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("in the inbox"), "{vault:?}");

    let for_none = "allows at line 9 is for `unfiled`";
    assert!(!vault.says.contains(for_none), "{vault:?}");
    let client = Client::find(&clean.home()).expect("the daemon is found");
    let answered = client.ask("GET", "/v1/projects", b"", WAIT);
    let answered = answered.expect("the daemon answers").body;
    let page: ProjectPage = serde_json::from_slice(&answered).expect("a page of projects");
    let unfiled = page.items.iter().find(|view| view.path == "unfiled");
    let unfiled = unfiled.expect("a home keeps it").project.id.to_string();
    let entry = entry.replace("019af463-8f9b-7000-8000-000000000061", &unfiled);
    fs::write(&file, entry).expect("the file of the sanitizer");
    let vault = vault_of(&clean);
    assert!(vault.says.contains(for_none), "{vault:?}");
}
