//! A launched session that writes planted secrets on both of its streams, in parts that cut them: a
//! value of the vault as it is, in each form that the matcher knows, inside a string of JSON in a string of
//! JSON and in a line that is no JSON, and a token that no vault holds and that a pattern finds. Behind them
//! stands one line that is longer than what the keeper holds back, full of tokens that are known by the word
//! before them alone, and at the end a line that the session does not finish.
//!
//! The keeper of the session is a process of its own, as in Hive: at the end of a session it ends what is left
//! among its children, and those of the process of the tests are of other tests too. It is this program again
//! ([`keeping`]), and so is the harness ([`harness`]). What the harness is to write stands in a file beside the
//! folder of the session, so that no variable and no argument holds a value.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;

use hive::daemon::launched::keeper::{self, ERRORS, KeepSpec, STREAM};
use hive::daemon::launched::tree::Bounds;
use hive::daemon::sources::SystemClock;
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark};
use hive_core::handle::Handle;
use hive_core::time::Duration;
use hive_testkit::canary::{Canary, forms_of};
use hive_testkit::runner::home::Home;
use hive_vault::matcher::{Known, MatchKey, Matcher};
use serde_json::json;

/// The seed of the planted values, which is any number.
const SEED: u64 = 30_08;

/// The variable that names to [`harness`] the file of what it writes.
const WRITES: &str = "HIVE_SANITIZER_KEEPER_WRITES";

/// The variable without which [`keeping`] is no keeper.
const KEEPS: &str = "HIVE_SANITIZER_KEEPER_KEEPS";

/// The handle of the planted value.
const HANDLE: &str = "vault:shop/planted";

/// How many bytes the harness writes at once, so that its parts end anywhere in a line.
const PART: usize = 61;

/// How many times the harness writes each line. It is far more than a pipe holds or the keeper reads at once,
/// so many a read ends inside a value.
const TIMES: usize = 400;

/// How many tokens stand in the long line, so that it takes some 400 KB and each cut falls into one of them.
const MANY: usize = 5_600;

/// A vault that guards one value.
struct Vault(Vec<u8>);

impl Guarded for Vault {
    fn mark(&self) -> Mark {
        Mark::default()
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let key = MatchKey::from_bytes([7; 32]);
        let handle = Handle::try_from(HANDLE.to_owned()).expect("a handle");
        let prints = Known::prints_of(&key, &handle, &self.0).expect("a long value");
        let mut known = Known::under(key.id());
        known.put(&handle, prints);
        Ok(Matcher::of(key, known))
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// A token of a form that ships with Hive, put together here so that no search of the repository takes it for
/// one.
fn drawn() -> String {
    format!("ghp_{}", "aB3dE6".repeat(6))
}

/// What stands in the place of [`drawn`].
const MASKED: &str = "[masked: looks like github-token]";

/// The long line: tokens that are known by the word before them, without a line end between them. That word
/// stays, so whoever stored it and then met the token alone would not know it.
fn long(token: &str) -> String {
    let all = format!("Bearer {token} ").repeat(MANY);
    json!({ "type": "long", "text": all }).to_string()
}

/// The token of [`long`].
fn spoken() -> String {
    "aB3dE6".repeat(10)
}

/// The words by which this program runs its helper `name`.
fn helper(name: &str) -> Vec<String> {
    [
        name,
        "--exact",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The keeper: it reads its spec from its input, as that of the daemon does.
#[test]
#[ignore = "a helper program that the test of this file starts; it does nothing without its variable"]
fn keeping() {
    if std::env::var_os(KEEPS).is_none() {
        return;
    }
    let millis = |millis| Duration::from_millis(millis).expect("a duration");
    let bounds = Bounds {
        grace: millis(2_000),
        hard: millis(20_000),
    };
    let code = keeper::run(
        std::io::stdin().lock(),
        Arc::new(SystemClock),
        bounds,
        keeper::HELLO_WAIT,
    );
    std::process::exit(i32::from(code != ExitCode::SUCCESS));
}

/// The harness: it writes each line of the file that [`WRITES`] names on its output and among its errors. What
/// stands there behind the last line end goes on the output alone: a text of errors that ends inside a value
/// holds the beginning of it, which nobody can know.
#[test]
#[ignore = "a helper program that the test of this file starts; it does nothing without its variable"]
fn harness() {
    let Some(file) = std::env::var_os(WRITES) else {
        return;
    };
    let text = std::fs::read(file).expect("what is to be written");
    let (mut output, mut errors) = (std::io::stdout().lock(), std::io::stderr().lock());
    // The line of the harness of the tests ends before the first of these.
    output.write_all(b"\n").expect("the output");
    let whole = text.iter().rposition(|&byte| byte == b'\n');
    let (lines, last) = text.split_at(whole.map_or(0, |at| at + 1));
    for part in lines.chunks(PART) {
        for stream in [&mut output as &mut dyn std::io::Write, &mut errors] {
            stream.write_all(part).expect("a part");
            stream.flush().expect("a part");
        }
    }
    output.write_all(last).expect("the last line");
    output.flush().expect("the last line");
    // The harness of the tests would write its verdict behind it.
    std::process::exit(0);
}

/// A line of the session, with what is to stand in the place of the secret in it.
struct Planted {
    line: String,
    instead: &'static str,
}

/// The lines in which a secret is planted.
fn planted(value: &[u8]) -> Vec<Planted> {
    let text = |form: Vec<u8>| String::from_utf8(form).expect("a form of text");
    let words = |what: &str| format!("it is {what} there");
    let said = |what: &str| json!({ "type": "said", "text": words(what) }).to_string();
    let inside = |what: &str| said(&json!({ "password": what }).to_string());
    let plain = text(value.to_vec());
    let forms = forms_of(value)
        .into_iter()
        .map(|(_, form)| said(&text(form)));
    let of_vault = forms.chain([inside(&plain), words(&plain)]);
    let of_pattern = [said(&drawn()), inside(&drawn()), words(&drawn())];
    let planted = |instead| move |line| Planted { line, instead };
    of_vault
        .map(planted(HANDLE))
        .chain(of_pattern.into_iter().map(planted(MASKED)))
        .collect()
}

/// The canary at the output of a launched session (the module doc).
#[test]
fn no_planted_value_that_a_launched_session_writes_stands_in_its_files() {
    let canary = Canary::new(SEED, 1);
    let home = Home::new("sanitizer-keeper").expect("a folder");
    let planted = planted(&canary.values()[0]);
    let of_vault = planted.iter().filter(|one| one.instead == HANDLE).count();
    let writes = home.folder().join("writes.txt");
    let text: String = planted
        .iter()
        .map(|one| format!("{}\n", one.line))
        .collect();
    // The search finds what the session is to write, so that nothing found in its folder says something.
    let found = canary.search("what is to be written", text.as_bytes());
    assert_eq!(found.len(), of_vault, "the search passes over a form");
    // The last line ends inside the value, so nobody knows what stands there of it.
    let value = String::from_utf8(canary.values()[0].clone()).expect("a value of text");
    let begins = &value[..value.len() - 1];
    let last = format!("{{\"type\":\"last\",\"text\":\"{begins}");
    let writes_all = format!("{}{}\n{last}", text.repeat(TIMES), long(&spoken()));
    std::fs::write(&writes, writes_all).expect("what is to be written");
    let vault = Vault(canary.values()[0].clone());
    let sanitizer = HomeSanitizer::over(Box::new(vault), Arc::new(SystemClock));
    let folder = home.folder().join("sessions").join("one");
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test"),
        args: helper("keeper::harness"),
        remove: vec![KEEPS.into()],
        set: vec![(
            WRITES.into(),
            writes.to_str().expect("a path of text").into(),
        )],
        dir: home.folder().to_owned(),
        folder: folder.clone(),
        sought: sanitizer.sought().expect("the vault is read"),
    };
    let mut keeper = Command::new(&spec.program)
        .args(helper("keeper::keeping"))
        .env(KEEPS, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the keeper starts");
    let given = serde_json::to_vec(&spec).expect("the spec");
    let mut input = keeper.stdin.take().expect("the input of the keeper");
    input.write_all(&given).expect("the keeper takes its spec");
    drop(input);
    let ended = keeper.wait().expect("the keeper ends");
    assert!(ended.success(), "the keeper ended with {ended}");

    let found = canary
        .search_tree(&folder, &[])
        .unwrap_or_else(|why| panic!("the folder of the session is not searched: {why}"));
    assert_eq!(found, [], "a file of the session holds a value");
    for name in [STREAM, ERRORS] {
        let stored = stored(&folder, name);
        assert!(!stored.contains(&drawn()), "{name} holds the token");
        assert!(
            !stored.contains(&spoken()),
            "{name} holds a token of the long line"
        );
        let all = stored
            .matches("Bearer [masked: looks like bearer-token] ")
            .count();
        assert_eq!(all, MANY, "the tokens of the long line of {name}");
        // A line of the output that is no JSON is not stored, and those of the errors are none of them.
        let is_json = |one: &&Planted| one.line.starts_with('{');
        let stands: Vec<_> = (planted.iter())
            .filter(|one| name == ERRORS || is_json(one))
            .collect();
        let lines: Vec<_> = (stored.lines())
            .filter(|line| line.contains("it is "))
            .collect();
        assert_eq!(lines.len(), TIMES * stands.len(), "the lines of {name}");
        for (line, one) in lines.iter().zip(stands.iter().cycle()) {
            // What stands beside the secret is whole.
            let (before, behind) = line.split_once(one.instead).unwrap_or_else(|| {
                panic!("{name}: {} does not stand in {line}", one.instead);
            });
            assert!(
                before.contains("it is ") && behind.contains(" there"),
                "{name}: {line}"
            );
            let marked = behind.ends_with(r#""hive_masked":true}"#);
            assert_eq!(marked, name == STREAM, "{name}, whether it says so: {line}");
        }
    }
    // Of each other line of the output the length stands there, and of the one that did not end nothing else.
    let output = stored(&folder, STREAM);
    let bytes = |line: &str| {
        let line = serde_json::from_str::<serde_json::Value>(line).ok()?;
        (line["type"] == "hive_withheld").then(|| line["bytes"].as_u64())?
    };
    let withheld: Vec<_> = output.lines().filter_map(bytes).collect();
    let others = planted.iter().filter(|one| !one.line.starts_with('{'));
    // The harness of the tests writes two lines of its own before them, which are no JSON either.
    assert_eq!(withheld.len(), 2 + TIMES * others.count() + 1);
    assert_eq!(withheld.last(), Some(&(last.len() as u64)));
    assert!(
        !output.contains(begins),
        "the output holds the beginning of a value"
    );
}

/// The file `name` of the session as text.
fn stored(folder: &Path, name: &str) -> String {
    let bytes = std::fs::read(folder.join(name)).expect("a file of the session");
    String::from_utf8(bytes).expect("a text")
}
