//! A text that `sanitizer.toml` allows and to which the person did not say yes, as the check of the vault says it with
//! the daemon of the home, which knows each yes.

use std::fs;

use hive::doctor::report::{Id, State};

use super::seeded::{Clean, Put};

/// The check names the line of the entry, and says what to do.
#[test]
fn an_allowed_text_without_a_yes_warns_with_its_line() {
    let clean = Clean::new(true, Put::Linked);
    let entry = format!(
        "# mine\n\n[[allow]]\npattern = \"github-token\"\nprint = \"{}\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a test\"\n",
        "0".repeat(64)
    );
    fs::write(clean.home().join("sanitizer.toml"), entry).expect("the file of the sanitizer");
    let checks = clean.report().checks;
    let vault = checks.into_iter().find(|check| check.id == Id::Vault);
    let vault = vault.expect("each check runs");
    assert_eq!(vault.state, State::Warn, "{vault:?}");
    assert!(
        vault.says.contains("at line 3 has no yes of the person"),
        "{vault:?}"
    );
    let advice = vault.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("in the inbox"), "{vault:?}");
}
