//! The check `vault`: whether the vault of the home gives the values by which Hive masks what it stores
//! (`crate::sanitizer`).
//!
//! While it does not, the daemon stores no body and checks the names in events by the patterns and against
//! the values that it knew last. That is a `warn` with the reason, which goes once the vault answers again.
//! The check asks the vault as the daemon does, so no store of the system asks the person anything, and it
//! changes nothing.
//!
//! So it is with the file `sanitizer.toml` of the home where that does not read: nobody knows what it was meant to
//! add, so the sanitizer is closed until it does. The check says so with the line, once the vault is found well. Where
//! entries of the file do not hold, nobody looks for them, which is a `warn` with their lines. And where the file
//! allows a text or a file to which the person did not say yes in the inbox, Hive holds the text all the same, and gives
//! the file to no session, which is a `warn` with their lines too. So is a file that is allowed for the project of the
//! sessions that are in none, which nobody can allow. The daemon knows each yes and that project, so the check asks it,
//! where the file allows anything. What the person does next goes by what became of each question.
//!
//! What has a yes can open nothing all the same, and the check says that as well where the file allows anything:
//!
//! - **The key of the home does not read.** By it alone Hive knows what the person allowed, and without it nobody is asked
//!   either. It is said before the yeses.
//! - **The daemon holds its sanitizer closed**, while the vault and the file read here. So does a daemon of before over an
//!   entry that it does not know. It asks nobody then.
//! - **A path that stays refused names an allowed file**, as one under `[deny]` of the same file does. The door asks the same
//!   (`Denied::can_be_allowed`), and the command refuses such a file before its question.
//! - **An allowed file does not stand where it was allowed**, by the look that a call of a session gets
//!   ([`Stands`]), with the time that such a call waits. Whether a session of the project was started in its checkout is no
//!   part of that.
//!
//! A home without a vault has no values to mask, which is a `pass`: the patterns hold there
//! as well.
//!
//! `vault` skips where `home` failed.

use std::path::Path;
use std::sync::Arc;

use hive_core::place::Folder;
use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::{AllowedFile, FILE};

use super::daemon::installation;
use super::{Given, needs};
use crate::cli::out::text::printable;
use crate::cli::sanitize::yes::{self, Became};
use crate::daemon::sources::SystemClock;
use crate::doctor::report::{Check, Id};
use crate::sanitizer::consent::Entry;
use crate::sanitizer::stands::{Runs, Stands};
use crate::sanitizer::{Closed, HomeSanitizer, at_lines, file_of, left_out};
use crate::vault::folder;

/// The check `vault`.
pub fn vault(given: &Given<'_>, done: &[Check]) -> Check {
    needs(done, Id::Vault, Id::Home).unwrap_or_else(|| told(asked(given), stands(&given.home)))
}

/// Why the sanitizer of the home is closed.
enum Shut {
    /// The vault gives no values.
    Vault(Closed),
    /// The file `sanitizer.toml` does not read.
    File(Closed),
    /// It is open, and entries of the file do not hold.
    Entries(String),
    /// It is open, and the key by which Hive knows what the person allowed does not read.
    Key(String),
    /// It is open here, and the daemon holds its own closed.
    Daemon(String),
    /// It is open, and entries of the file have no yes, or nobody can say whether they have.
    Yes {
        /// What is so.
        why: String,
        /// What the person does next.
        next: String,
    },
    /// It is open, each entry has its yes, and a path that stays refused names the files that are allowed at these lines.
    Denied(String),
    /// The same, and the files that are allowed at these lines do not stand.
    Gone(String),
}

/// Why the sanitizer of the home is closed, or why what its file allows does not pass.
fn asked(given: &Given<'_>) -> Option<Shut> {
    let home = &given.home;
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.ready();
    if let Some(closed) = sanitizer.closed() {
        return Some(Shut::Vault(closed));
    }
    let file = file_of(home, &Disk);
    let left_out = left_out(&file);
    let allowed: Vec<Entry> = Entry::all(&file.adds).collect();
    sanitizer.adds_and_allows(file);
    if let Some(shut) = (sanitizer.closed().map(Shut::File)).or(left_out.map(Shut::Entries)) {
        return Some(shut);
    }
    if allowed.is_empty() {
        return None;
    }
    if let Some(why) = sanitizer.lifts_nothing() {
        return Some(Shut::Key(why));
    }
    let closed = installation(given).and_then(|says| says.sanitizer?.closed);
    if let Some(closed) = closed {
        return Some(Shut::Daemon(closed.why));
    }
    let yeses = yes::given(home, &allowed);
    if let Some(why) = yes::said(&allowed, yeses.as_ref()) {
        let next = yeses.map_or_else(
            || "start the daemon and run hive doctor again".to_owned(),
            |yeses| next(&allowed.iter().map(|one| yeses.of(one)).collect::<Vec<_>>()),
        );
        return Some(Shut::Yes { why, next });
    }
    let is_denied = |file: &AllowedFile| {
        let denied = sanitizer.denied_in(Some(file.project));
        !denied.can_be_allowed(file.path.as_str())
    };
    if let Some(lines) = lines_of(&allowed, is_denied) {
        return Some(Shut::Denied(lines));
    }
    gone(&allowed, &Stands::default()).map(Shut::Gone)
}

/// The lines of the files among `allowed` of which `is_so` is true, or `None` where it is of none.
fn lines_of(allowed: &[Entry], is_so: impl Fn(&AllowedFile) -> bool) -> Option<String> {
    let lines = allowed.iter().filter_map(|entry| match entry {
        Entry::File(file) => is_so(file).then_some(file.line),
        Entry::Text(_) => None,
    });
    let mut lines = lines.peekable();
    lines.peek().is_some().then(|| at_lines(lines))
}

/// What the person does next about entries of whose questions that `became`: one step for each state that is there.
fn next(became: &[Became]) -> String {
    let steps = [
        (
            &[Became::Waits, Became::Unasked][..],
            "say yes in the inbox to a question alone that opens with the code which hive sanitize showed you when you allowed it. Where you have no such code, another program can have written the entry: take it out and allow the same again",
        ),
        (
            &[Became::Off],
            "run hive steer on where you want to be asked, since nobody is asked in the inbox without it",
        ),
        (
            &[Became::No],
            "take out an entry whose question you answered without a yes, since it is not asked about again, and allow the same again where you want it",
        ),
        (
            &[Became::ForNone],
            "take out an entry for the sessions that are in no project, and allow the file for a project",
        ),
        (
            &[Became::Refused],
            "run hive doctor in a terminal of your own",
        ),
        (
            &[Became::Unsaid],
            "run hive doctor again once the daemon says it",
        ),
    ];
    let of_it = steps
        .into_iter()
        .filter(|(states, _)| states.iter().any(|state| became.contains(state)));
    let of_it: Vec<&str> = of_it.map(|(_, step)| step).collect();
    of_it.join("; ")
}

/// The lines of the files among `allowed` that do not stand now, by the look `stands` that a call of a session gets, or
/// `None` where each does. The look is asked as for a session that was started in the folder of the file.
fn gone(allowed: &[Entry], stands: &Stands) -> Option<String> {
    let is_gone = |file: &AllowedFile| {
        let folder = Path::new(file.path.as_str()).parent();
        let folder = folder.and_then(|folder| Folder::new(folder.to_str()?).ok());
        folder.is_none_or(|folder| {
            let top = folder.clone();
            !stands.says(&file.path, &Runs { folder, top })
        })
    };
    lines_of(allowed, is_gone)
}

/// Whether the home has a vault. A folder that lost the file with the id of its vault has none either, and
/// closes the sanitizer.
fn stands(home: &Path) -> bool {
    folder(home).join("vault.json").exists()
}

fn told(closed: Option<Shut>, stands: bool) -> Check {
    match closed {
        None if stands => Check::pass(Id::Vault, "the vault gives the values that Hive masks"),
        None => Check::pass(
            Id::Vault,
            "the home has no vault, so nothing is masked by one",
        ),
        Some(Shut::File(Closed(why))) => Check::warn(
            Id::Vault,
            format!("Hive stores no body, and no session that it launches takes a prompt: {why}"),
            "mend the line of the file that `hive check` names",
        ),
        Some(Shut::Entries(why)) => Check::warn(
            Id::Vault,
            why,
            "mend the entries, or take them out of the file",
        ),
        Some(Shut::Key(why)) => Check::warn(
            Id::Vault,
            format!("{why}. Nobody is asked about an entry in the inbox either while that is so"),
            "put the key back as it was. Where you cannot, take the entries out of the file, and the key out of the home where one \
             stands there, and allow again what you still need, which draws a new key",
        ),
        Some(Shut::Daemon(why)) => Check::warn(
            Id::Vault,
            format!(
                "the daemon holds its sanitizer closed, though the vault and `{FILE}` read here, so it stores no body and asks nobody \
                 about what the file allows: {}",
                printable(&why)
            ),
            "run hive daemon restart, which starts the daemon of this build, and then hive doctor again",
        ),
        Some(Shut::Yes { why, next }) => Check::warn(Id::Vault, why, next),
        Some(Shut::Denied(lines)) => Check::warn(
            Id::Vault,
            format!(
                "a file that `{FILE}` allows {lines} has your yes, and no session is given it: a path under [deny] in that file keeps it \
                 from every session, or it lies in a home of Hive"
            ),
            "take the entry out of the file, or the path under [deny] where you do not need it any more",
        ),
        Some(Shut::Gone(lines)) => Check::warn(
            Id::Vault,
            format!(
                "a file that `{FILE}` allows {lines} has your yes, and no session is given it now: it is not there, its path leads \
                 through a link, it has a second name, or its disk gives no answer in time"
            ),
            "put the file back as a plain one with one name, or take its entry out of the file",
        ),
        Some(Shut::Vault(Closed(why))) => Check::warn(
            Id::Vault,
            format!(
                "the vault gives no values, so Hive stores no body, and a newer value can stand in a name of the log: {why}"
            ),
            "unlock the store of the system that keeps the key, or put the files of the vault back",
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    use hive_core::clock::SeededEntropy;
    use hive_core::id::{ProjectId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use serde_json::json;

    use super::*;
    use crate::cli::sanitize::fake::{a_yes_to, daemon};
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;
    use crate::sanitizer::allowed::{AllowKey, KEY};
    use crate::sanitizer::tests::{VALUE, guards_the_value, write_the_ids};
    use crate::vault::files::HomeFiles;
    use hive_vault::folder::Files as _;

    /// The time and the note of an entry.
    const NOTED: &str = "at = \"2030-01-01T00:00:00.000Z\"\nnote = \"a\"\n";

    /// An entry of a text, as the file has it.
    fn of_a_text() -> String {
        let print = "0".repeat(64);
        format!("[[allow]]\npattern = \"github-token\"\nprint = \"{print}\"\n{NOTED}")
    }

    /// An entry of a file, as the file has it.
    fn of_a_file() -> String {
        format!(
            "[[allow_file]]\npath = \"/srv/shop/.env.test\"\nproject = \"019af463-8f9b-7000-8000-000000000061\"\n{NOTED}"
        )
    }

    /// All that lies below `inside`: each file with its bytes, and each folder.
    fn lies(inside: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut all = BTreeMap::new();
        for entry in fs::read_dir(inside).expect("a folder lists") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                all.append(&mut lies(&path));
                all.insert(path, None);
            } else {
                let bytes = fs::read(&path).expect("a file");
                all.insert(path, Some(bytes));
            }
        }
        all
    }

    #[test]
    fn a_vault_that_gives_no_values_warns_with_the_reason() {
        let home = Home::new("doctor-vault").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        // Each look leaves the home as it was, with the folder of the vault in it.
        let found = || {
            let before = lies(home.folder());
            let found = vault(&given, &[]);
            assert_eq!(lies(home.folder()), before, "the check changes nothing");
            found
        };
        let none = found();
        assert_eq!(none.state, State::Pass);
        assert!(none.says.contains("no vault"), "{none:?}");

        write_the_ids(home.folder());
        guards_the_value(home.folder());
        let id = folder(home.folder()).join("vault.json");
        assert!(
            lies(home.folder()).contains_key(&id),
            "the vault is looked at"
        );
        let open = found();
        assert_eq!(open.state, State::Pass);
        assert!(open.says.contains("gives the values"), "{open:?}");

        let adds = home.folder().join("sanitizer.toml");
        for (text, state) in [
            ("[deny]\nread = ['**/a']\n", State::Pass),
            ("[deny]\n\nread = ['**/a', 'no path*']\n", State::Warn),
            ("[deny]\n\nreads = []\n", State::Warn),
        ] {
            fs::write(&adds, text).expect("the file of the sanitizer");
            let file = found();
            assert_eq!((file.id, file.state), (Id::Vault, state), "{file:?}");
            let names_it = file.says.contains("`sanitizer.toml`") && file.says.contains("line 3");
            assert_eq!(names_it, state == State::Warn, "{file:?}");
            assert_eq!(
                file.says.contains("vault"),
                state == State::Pass,
                "{file:?}"
            );
        }

        // An allowed text and an allowed file need a yes, which the daemon alone knows, and none runs here.
        let (text, file) = (of_a_text(), of_a_file());
        AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
        for (allowed, lines) in [
            (text.clone(), "at line 1 "),
            (file.clone(), "at line 1 "),
            (format!("{text}{file}"), "at lines 1, 6 "),
        ] {
            fs::write(&adds, allowed).expect("the file of the sanitizer");
            let nobody = found();
            assert_eq!(nobody.state, State::Warn, "{nobody:?}");
            assert!(
                nobody.says.contains(lines) && nobody.says.contains("nobody can say now"),
                "{lines}: {nobody:?}"
            );
        }
        fs::write(&adds, "[deny]\n\nreads = []\n").expect("the file of the sanitizer");

        fs::remove_file(id).expect("the file with the id goes");
        let shut = found();
        assert_eq!((shut.id, shut.state), (Id::Vault, State::Warn), "{shut:?}");
        // The vault comes first, though the file does not read either.
        assert!(shut.says.contains("vault.json"), "{shut:?}");
        assert!(!shut.says.contains(VALUE), "{shut:?}");
        let failed = Check::fail(Id::Home, "it is not there", "make it");
        assert_eq!(vault(&given, &[failed]).state, State::Skip);
    }

    /// Without the key nothing passes that the person allowed, and nobody is asked. So the key comes first, for a text and for a
    /// file, where it is gone and where it does not read.
    #[test]
    fn a_key_that_does_not_read_is_said_before_the_yeses() {
        let home = Home::new("doctor-vault-key").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let adds = home.folder().join("sanitizer.toml");
        for allowed in [of_a_text(), of_a_file()] {
            fs::write(&adds, &allowed).expect("the file of the sanitizer");
            for (key, why) in [
                (None, "it is not there"),
                (Some("0123"), "holds no key of 64 digits"),
            ] {
                let place = home.folder().join(KEY);
                match key {
                    Some(key) => HomeFiles.write(&place, key.as_bytes()),
                    None => HomeFiles.remove(&place),
                }
                .expect("the key");
                let found = vault(&machine.given(home.folder()), &[]);
                assert_eq!(found.state, State::Warn, "{found:?}");
                assert!(
                    found.says.contains(why) && found.says.contains("`sanitizer.key`"),
                    "{why}: {found:?}"
                );
                assert!(!found.says.contains("nobody can say now"), "{found:?}");
                let advice = found.advice.as_deref().unwrap_or_default();
                assert!(advice.starts_with("put the key back"), "{found:?}");
            }
        }
        // Where the file allows nothing, no key is missed.
        HomeFiles.remove(&home.folder().join(KEY)).expect("it goes");
        fs::write(&adds, "[deny]\nread = ['**/a']\n").expect("the file of the sanitizer");
        let found = vault(&machine.given(home.folder()), &[]);
        assert_eq!(found.state, State::Pass, "{found:?}");
    }

    /// A daemon that holds its sanitizer closed asks nobody, so nobody is sent to the inbox.
    #[test]
    fn a_daemon_whose_sanitizer_is_closed_is_said_before_the_yeses() {
        let home = Home::new("doctor-vault-closed").expect("a home of the test");
        AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
        let mut body = crate::cli::look::fake::installation("UTC");
        body["sanitizer"] = json!({
            "closed": { "since": "2030-01-01T00:00:00.000Z", "why": "line 1 does not read\u{1b}" }
        });
        daemon(home.folder(), move |_| (200, body.to_string()));
        let machine = Fake::in_folder(home.folder());
        let adds = home.folder().join("sanitizer.toml");
        fs::write(&adds, of_a_file()).expect("the file of the sanitizer");
        let found = vault(&machine.given(home.folder()), &[]);
        assert_eq!(found.state, State::Warn, "{found:?}");
        assert!(
            found.says.contains("the daemon holds its sanitizer closed")
                && found.says.contains("line 1 does not read")
                && !found.says.contains('\u{1b}'),
            "{found:?}"
        );
        let advice = found.advice.as_deref().unwrap_or_default();
        assert!(advice.contains("hive daemon restart"), "{found:?}");
        assert!(!advice.contains("inbox"), "{found:?}");
    }

    /// What the person does next goes by what became of each question: the inbox is named where something waits for them there
    /// alone, and a yes goes by the code alone.
    #[test]
    fn the_advice_goes_by_what_became_of_the_questions() {
        let by_the_code = "opens with the code which hive sanitize showed you";
        for (became, says) in [
            (Became::Waits, by_the_code),
            (Became::Unasked, by_the_code),
            (Became::Off, "run hive steer on"),
            (Became::No, "allow the same again where you want it"),
            (Became::ForNone, "allow the file for a project"),
            (Became::Refused, "in a terminal of your own"),
            (Became::Unsaid, "once the daemon says it"),
        ] {
            let alone = next(&[Became::Yes, became, Became::Yes]);
            assert!(alone.contains(says) && !alone.contains("; "), "{alone}");
            let is_asked = matches!(became, Became::Waits | Became::Unasked);
            assert_eq!(alone.contains("say yes"), is_asked, "{alone}");
        }
        let both = next(&[Became::No, Became::Waits, Became::Unasked]);
        let steps: Vec<&str> = both.split("; ").collect();
        assert_eq!(steps.len(), 2, "{both}");
        assert_eq!(next(&[Became::Yes]), "");
    }

    /// The whole check, over a daemon whose log has a yes to the entry or none, and whose inbox answers with a status. The
    /// advice goes by what became of the question. With its yes the file has to stand, and no path under `[deny]` names it.
    #[test]
    fn the_check_goes_by_the_question_the_file_and_what_stays_refused() {
        let home = Home::new("doctor-vault-whole").expect("a home of the test");
        let shop = Home::new("doctor-vault-shop").expect("a folder of the test");
        let led = fs::canonicalize(shop.folder()).expect("it is there");
        let led = led.to_str().expect("a text").trim_start_matches(r"\\?\");
        let path = Path::new(led).join(".env.test");
        let allowed = AllowedFile {
            path: path.to_str().expect("a text").parse().expect("a path"),
            project: ProjectId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
            at: "2030-01-01T00:00:00.000Z".parse().expect("a time"),
            note: "a".to_owned(),
            line: 1,
        };
        let entry = format!(
            "[[allow_file]]\npath = {}\nproject = \"{}\"\n{NOTED}",
            json!(allowed.path.as_str()),
            allowed.project
        );
        AllowKey::made(home.folder(), &SeededEntropy::new(7)).expect("a key");
        let yes = a_yes_to(home.folder(), Entry::from(allowed));
        let none = crate::cli::look::fake::page(json!([])).to_string();
        let machine = Fake::in_folder(home.folder());
        let adds = home.folder().join("sanitizer.toml");
        let found = |log: &str, inbox: u16, text: &str| {
            let own = crate::cli::look::fake::installation("UTC").to_string();
            let log = log.to_owned();
            daemon(home.folder(), move |target| match target {
                "/v1/installation" => (200, own.clone()),
                target if target.starts_with("/v1/events") => (200, log.clone()),
                target if target.starts_with("/v1/inbox/") => (inbox, String::new()),
                _ => (404, String::new()),
            });
            fs::write(&adds, text).expect("the file of the sanitizer");
            let found = vault(&machine.given(home.folder()), &[]);
            (found.state, found.says, found.advice.unwrap_or_default())
        };

        // The inbox has no item about the entry, and then it is not served, as while nobody is steered.
        let (state, _, advice) = found(&none, 404, &entry);
        assert_eq!(state, State::Warn);
        assert!(advice.starts_with("say yes in the inbox"), "{advice}");
        assert!(
            advice.contains("take it out and allow the same again"),
            "{advice}"
        );
        let (state, _, advice) = found(&none, 501, &entry);
        assert_eq!(state, State::Warn);
        assert!(advice.starts_with("run hive steer on"), "{advice}");

        let (state, says, _) = found(&yes, 501, &entry);
        assert_eq!(state, State::Warn);
        assert!(
            says.contains("allows at line 1 has your yes") && says.contains("it is not there"),
            "{says}"
        );
        fs::write(&path, "PORT=1\n").expect("a file");
        let (state, says, _) = found(&yes, 501, &entry);
        assert_eq!(state, State::Pass, "{says}");
        let denied = format!("{entry}\n[deny]\nread = ['**/.env.test']\n");
        let (state, says, advice) = found(&yes, 501, &denied);
        assert_eq!(state, State::Warn);
        assert!(
            says.contains("allows at line 1 has your yes") && says.contains("under [deny]"),
            "{says}"
        );
        assert!(
            !says.contains("env.test") && !advice.contains("env.test"),
            "{says} {advice}"
        );
    }

    /// A file that is no more where it was allowed is given to nobody, whatever yes it has, and the line of its entry is said.
    #[test]
    fn an_allowed_file_that_does_not_stand_is_named_by_its_line() {
        let home = Home::new("doctor-vault-gone").expect("a home of the test");
        let led = fs::canonicalize(home.folder()).expect("it is there");
        let led = led.to_str().expect("a text").trim_start_matches(r"\\?\");
        let shop = Path::new(led).join("shop");
        fs::create_dir_all(&shop).expect("a folder");
        let file = |name: &str, line| {
            let path = shop.join(name);
            Entry::File(AllowedFile {
                path: path.to_str().expect("a text").parse().expect("a path"),
                project: ProjectId::new(Timestamp::MIN, [1; RANDOM_BYTES]),
                at: Timestamp::MIN,
                note: "a".to_owned(),
                line,
            })
        };
        fs::write(shop.join(".env.test"), "PORT=1\n").expect("a file");
        fs::write(shop.join(".env.two"), "PORT=2\n").expect("a file");
        let stands = Stands::default();
        let there = [file(".env.test", 1), file(".env.two", 7)];
        assert_eq!(gone(&there, &stands), None);
        fs::hard_link(shop.join(".env.two"), shop.join("two")).expect("a second name");
        let some = [&there[..], &[file(".env.gone", 13)]].concat();
        assert_eq!(gone(&some, &stands).as_deref(), Some("at lines 7, 13"));
        // A look that gives no answer is one that the file does not stand.
        let silent = Stands::by(Arc::new(|_, _| false), std::time::Duration::ZERO);
        assert_eq!(gone(&there, &silent).as_deref(), Some("at lines 1, 7"));
    }
}
