//! The output of a session, masked by what a keeper was handed. Every value is invented.

use hive_core::clock::SeededEntropy;
use hive_core::handle::Handle;
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::{AllowedText, InForce, SanitizerDefinition};
use hive_testkit::runner::home::Home;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::sanitizer::consent::{Spent, Yes};
use crate::sanitizer::tests::{HANDLE, Told, VALUE, guarding};

/// A token of a form that ships with Hive, put together here so that no search takes it for one.
fn token() -> String {
    format!("ghp_{}", "aB3dE6".repeat(6))
}

/// What a keeper makes of what `sanitizer` hands it, by the way that it takes.
fn handed(sanitizer: &HomeSanitizer) -> Keeping {
    let sought = sanitizer.sought().expect("the vault is read");
    let text = serde_json::to_vec(&sought).expect("it is JSON");
    let sought = serde_json::from_slice::<Sought>(&text).expect("it reads");
    Keeping::of(&sought).expect("it is whole")
}

fn keeping() -> Keeping {
    handed(&guarding().0)
}

fn line(keeping: &Keeping, line: &str) -> String {
    String::from_utf8(keeping.line(line.as_bytes()).into_owned()).expect("a text")
}

#[test]
fn a_line_is_masked_by_what_its_strings_mean_and_says_that_it_was() {
    let keeping = keeping();
    let of = |value: &str| json!({"type": "user", "text": format!("a \"{value}\"\nb"), "n": 1.5});
    let mut is = of(HANDLE);
    is[MASKED] = json!(true);
    let masked = line(&keeping, &of(VALUE).to_string());
    assert_eq!(serde_json::from_str::<Value>(&masked).expect("JSON"), is);
    // A string of JSON in a string of JSON, and a value written with escapes.
    let escaped: String = VALUE.bytes().map(|byte| format!("\\u{byte:04x}")).collect();
    for came in [
        json!({"text": of(VALUE).to_string()}).to_string(),
        format!("{{\"text\":\"{escaped}\"}}"),
        json!({"text": token()}).to_string(),
    ] {
        let masked = line(&keeping, &came);
        assert!(
            !masked.contains(VALUE) && !masked.contains(&escaped),
            "{masked}"
        );
        assert!(!masked.contains(&token()), "{masked}");
        let read: Value = serde_json::from_str(&masked).expect("JSON");
        assert_eq!(read[MASKED], true, "{masked}");
    }
}

#[test]
fn a_clean_line_stands_as_it_came() {
    let keeping = keeping();
    for came in [
        "{\"a\": 1.50 , \"b\":\"\\u00fc\"}",
        "{}\r",
        "[1]",
        "",
        " \r",
    ] {
        assert!(
            matches!(keeping.line(came.as_bytes()), Cow::Borrowed(_)),
            "{came}"
        );
    }
    // What is no object has no place for the mark.
    let string = |text: &str| json!(text).to_string();
    assert_eq!(line(&keeping, &string(VALUE)), string(HANDLE));
    assert_eq!(
        marked(b" { } ".to_vec(), true),
        format!(" {{ \"{MASKED}\":true}}").as_bytes()
    );
}

/// The length that stands in the place of a line that is not stored.
fn length_of(stored: &str) -> u64 {
    let read: Value = serde_json::from_str(stored).unwrap_or_default();
    assert_eq!(read["type"], WITHHELD, "{stored}");
    read["bytes"].as_u64().expect("a length")
}

/// A line that ends too early holds the beginning of a value that nobody knows, and one line of a value of
/// several is not known either. Neither is JSON, and nobody reads such a line.
#[test]
fn of_a_line_that_is_no_json_the_length_is_stored() {
    let (sanitizer, told, _) = guarding();
    let key = "planted line one\nplanted line two\n";
    told.guards(&[(HANDLE, VALUE), ("vault:shop/key", key)]);
    let keeping = handed(&sanitizer);
    let whole = json!({"text": VALUE}).to_string();
    for end in 1..whole.len() {
        let stored = line(&keeping, &whole[..end]);
        assert_eq!(length_of(&stored), end as u64);
        assert!(!stored.contains("planted"), "{stored}");
    }
    for came in key.lines().chain(["no JSON", "{} {}"]) {
        let stored = line(&keeping, came);
        assert_eq!(length_of(&stored), came.len() as u64);
        assert!(!stored.contains("planted"), "{stored}");
    }
}

/// A line of which nothing is left, since a value stands across its strings and it has too many layers of
/// escapes, is stored as its length and stays an object: a follower reads each line as one.
#[test]
fn a_line_that_gives_way_as_a_whole_leaves_its_length() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, "planted\",\"b\":\"value")]);
    let one = format!("\\{}", "x5c".repeat(12));
    let other = format!("%{}", "25".repeat(12));
    let beside = json!([one, other]);
    let came = format!("{{\"beside\":{beside},\"a\":\"planted\",\"b\":\"value\"}}");
    let stored = line(&handed(&sanitizer), &came);
    assert_eq!(length_of(&stored), came.len() as u64);
    assert!(!stored.contains("planted"), "{stored}");
}

/// A line of which a part could not be searched says that, and does not say that it holds a secret. One in
/// which a secret was found says so, whatever else it holds.
#[test]
fn a_line_says_whether_a_secret_was_found_in_it() {
    let deep = format!("{}u0041", "\\".repeat(1 << 18));
    let keeping = keeping();
    let mark = |text: &Value| {
        let masked = line(&keeping, &text.to_string());
        assert!(masked.len() < 1 << 18, "{} bytes", masked.len());
        serde_json::from_str::<Value>(&masked).expect("JSON")[MASKED].clone()
    };
    assert_eq!(mark(&json!({"a": deep, "b": "c"})), UNSEARCHED);
    assert_eq!(mark(&json!({"a": deep, "b": VALUE})), true);
}

/// A request of a permission in which something was masked still names its request, its tool and its call,
/// so that it can be told and refused.
#[test]
fn a_request_with_a_value_in_its_input_still_reads_as_one() {
    let of = |value: &str| {
        json!({"type": "control_request", "request_id": "r-1", "request": {
            "subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "toolu_01",
            "input": {"command": format!("psql -p {value}")},
        }})
    };
    let mut is = of(HANDLE);
    is[MASKED] = json!(true);
    let masked = line(&keeping(), &of(VALUE).to_string());
    assert_eq!(serde_json::from_str::<Value>(&masked).expect("JSON"), is);
}

/// The file of the home of these tests: a form of its own, and [`token`] allowed under `key`.
fn of_the_home(key: &AllowKey) -> InForce {
    let pattern: PatternName = "github-token".parse().expect("a name");
    InForce {
        adds: SanitizerDefinition {
            patterns: vec![(
                "shop".parse().expect("a name"),
                "shop_[a-z]{12}".parse().expect("a form"),
            )],
            allowed: vec![AllowedText {
                print: key.print(&pattern, token().as_bytes()),
                pattern,
                at: Timestamp::from_unix_millis(1_790_000_000_000).expect("a time"),
                note: "a test".to_owned(),
                line: 1,
            }],
            ..SanitizerDefinition::default()
        },
        unread: None,
    }
}

/// A home with its key, in which the vault of `told` stands.
fn with_a_key(told: &Told) -> (Home, AllowKey) {
    let home = Home::new("keeping-allows").expect("a home");
    let key = AllowKey::made(home.folder(), &SeededEntropy::new(1)).expect("a key");
    told.stands_in(home.folder());
    (home, key)
}

/// The daemon goes by those texts of the file alone to which the person said yes. So a keeper looks for each before that,
/// and the key of the home is not handed to it. The yes reaches one that runs, and so does its end with the entry.
#[test]
fn a_keeper_lets_a_text_of_the_file_pass_from_the_yes_of_the_person_until_its_entry_goes() {
    let (sanitizer, told, _) = guarding();
    let (_home, key) = with_a_key(&told);
    let file = of_the_home(&key);
    sanitizer.adds(file.clone());
    let sought = sanitizer.sought().expect("it reads");
    let sought = serde_json::to_value(&sought).expect("it is JSON");
    assert_eq!(sought["added"]["patterns"][0]["name"], "shop");
    assert_eq!(sought["added"]["allowed"], Value::Null);
    let text = json!(token()).to_string();
    let runs = handed(&sanitizer);
    assert_ne!(line(&runs, &text), text);
    let stood = sanitizer.stands();
    let yes = Yes::now(&file.adds.allowed[0], &Spent::default());
    assert!(sanitizer.person_said([(yes, Timestamp::MAX)]));
    assert_ne!(sanitizer.stands(), stood, "it is handed on at once");
    let runs = and(&runs, &handed(&sanitizer));
    assert_eq!(line(&runs, &text), text);
    let stood = sanitizer.stands();
    let mut without = file;
    without.adds.allowed.clear();
    sanitizer.adds(without);
    assert_ne!(sanitizer.stands(), stood, "and so is its end");
    let runs = and(&runs, &handed(&sanitizer));
    assert_ne!(line(&runs, &text), text);
}

/// What the file of the home adds goes to the keeper too, and what the person allowed, where that passes.
#[test]
fn a_keeper_searches_by_what_the_file_of_the_home_adds() {
    let (sanitizer, told, _) = guarding();
    let (_home, key) = with_a_key(&told);
    sanitizer.adds_and_allows(of_the_home(&key));
    let shop = format!("shop_{}", "xy".repeat(6));
    let keeping = handed(&sanitizer);
    let line = |keeping: &Keeping, text: &str| {
        let line = self::line(keeping, &json!(text).to_string());
        serde_json::from_str::<String>(&line).expect("a string")
    };
    assert_eq!(line(&keeping, &shop), "[masked: looks like shop]");
    assert_eq!(line(&keeping, &token()), token(), "the person allowed it");
    // One that was made without the file takes nothing of it away.
    let kept = and(&keeping, &self::keeping());
    assert_eq!(line(&kept, &shop), "[masked: looks like shop]");
    assert_eq!(line(&kept, &token()), token());
    assert_eq!(line(&kept, VALUE), HANDLE);
    // A pattern that left the file is looked for as long as the session lives, and what the file allows no
    // more is masked again.
    sanitizer.adds(InForce::default());
    let kept = and(&kept, &handed(&sanitizer));
    assert_eq!(line(&kept, &shop), "[masked: looks like shop]");
    assert_ne!(line(&kept, &token()), token());
    // What a file allows holds from then on.
    let mut of_the_home = of_the_home(&key);
    of_the_home.adds.patterns.clear();
    sanitizer.adds_and_allows(of_the_home);
    let kept = and(&kept, &handed(&sanitizer));
    assert_eq!(line(&kept, &shop), "[masked: looks like shop]");
    assert_eq!(line(&kept, &token()), token());
}

/// While the file does not read nobody knows what it was meant to add, so nothing is handed over, and no
/// session starts. A keeper that runs goes on by what it has. Where the key of the home does not read, nothing
/// that the person allowed passes.
#[test]
fn nothing_is_handed_over_while_the_file_of_the_home_does_not_read() {
    let (sanitizer, told, _) = guarding();
    let (home, key) = with_a_key(&told);
    let unread = InForce {
        unread: Some(7),
        ..of_the_home(&key)
    };
    sanitizer.adds(unread);
    let stood = sanitizer.stands();
    let Closed(why) = sanitizer.sought().expect_err("the file does not read");
    assert!(
        why.contains("sanitizer.toml") && why.contains("line 7"),
        "{why}"
    );
    sanitizer.adds_and_allows(of_the_home(&key));
    assert_ne!(sanitizer.stands(), stood, "it is tried again at once");
    let text = json!(token()).to_string();
    assert_eq!(line(&handed(&sanitizer), &text), text);
    let digits = key
        .bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mut sought = sanitizer.sought().expect("it reads");
    let has = |sought: &Sought| {
        serde_json::to_string(sought)
            .expect("JSON")
            .contains(&digits)
    };
    assert!(has(&sought), "the keeper knows an allowed text by the key");
    sought.wipe();
    assert!(!has(&sought));
    drop(home);
    let (sanitizer, told, _) = guarding();
    let gone = Home::new("keeping-no-key").expect("a home");
    told.stands_in(gone.folder());
    sanitizer.adds_and_allows(of_the_home(&key));
    assert_ne!(line(&handed(&sanitizer), &text), text);
}

/// A keeper that runs is given a value that comes into the vault while the file of the home does not read, with
/// why that is not all. It goes on by what the file added before. While the vault cannot be read there is
/// nothing to give, whatever the file says.
#[test]
fn a_keeper_that_runs_is_given_the_vault_while_the_file_of_the_home_does_not_read() {
    let later = "planted-later-value";
    let (sanitizer, told, _) = guarding();
    let (_home, key) = with_a_key(&told);
    let shop = format!("shop_{}", "xy".repeat(6));
    sanitizer.adds_and_allows(of_the_home(&key));
    let (whole, lacks) = sanitizer.sought_in_part().expect("all of it reads");
    assert!(lacks.is_none() && whole == sanitizer.sought().expect("all of it reads"));
    let runs = Keeping::of(&whole).expect("it is whole");
    let text = json!([later, shop, token()]).to_string();
    let before = line(&runs, &text);
    assert!(before.contains(later) && !before.contains(&shop));
    sanitizer.adds(InForce {
        unread: Some(7),
        ..InForce::default()
    });
    told.guards(&[(HANDLE, VALUE), ("vault:shop/later", later)]);
    let (vault, lacks) = sanitizer.sought_in_part().expect("the vault reads");
    let Closed(why) = lacks.expect("the file does not read");
    assert!(
        why.contains("sanitizer.toml") && why.contains("line 7"),
        "{why}"
    );
    let (runs, gave_way) = runs.and(&Keeping::of(&vault).expect("it is whole"));
    assert!(!gave_way);
    let now = line(&runs, &text);
    assert!(
        now.contains("vault:shop/later") && !now.contains(later),
        "a value that is new in the vault stands in the clear while the file does not read"
    );
    assert!(
        !now.contains(&shop) && now.contains(&token()),
        "the keeper forgot what the file added and allowed"
    );
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE)]);
    let closed = sanitizer.sought_in_part().expect_err("the vault is closed");
    assert_eq!(closed, Closed("locked".to_owned()));
}

/// Whoever hands it over sees without a reading that something changed, and that nothing did.
#[test]
fn what_is_handed_over_says_when_it_changed() {
    let (sanitizer, told, _) = guarding();
    let (_home, key) = with_a_key(&told);
    let mut stood = sanitizer.stands();
    assert_eq!(sanitizer.stands(), stood);
    let mut changed = |what: &str, is: bool| {
        let now = sanitizer.stands();
        assert_eq!(now != stood, is, "{what}");
        stood = now;
    };
    told.guards(&[(HANDLE, "planted-second-value")]);
    changed("a value of the vault", true);
    let _ = sanitizer.sought().expect("the vault is read");
    changed("a reading", false);
    sanitizer.adds(InForce::default());
    changed("the file was given, though there is none", true);
    sanitizer.adds_and_allows(of_the_home(&key));
    changed("a file", true);
    sanitizer.adds_and_allows(of_the_home(&key));
    changed("the same file", false);
    sanitizer.adds(InForce::default());
    changed("a file that went", true);
    // Without the key of the home nothing passes that the file allows, until the key is there.
    let home = Home::new("keeping-late-key").expect("a home");
    told.stands_in(home.folder());
    sanitizer.adds_and_allows(of_the_home(&key));
    changed("a file without the key of the home", true);
    sanitizer.adds_and_allows(of_the_home(&key));
    changed("the same file, still without the key", false);
    AllowKey::made(home.folder(), &SeededEntropy::new(1)).expect("a key");
    sanitizer.adds_and_allows(of_the_home(&key));
    changed("the same file with the key", true);
}

/// Nothing is handed over while the vault cannot be read, and what did not arrive whole searches nothing.
#[test]
fn a_keeper_searches_by_no_part_of_what_guards() {
    let (sanitizer, told, _) = guarding();
    let mut sought = sanitizer.sought().expect("the vault is read");
    assert_eq!(format!("{sought:?}"), "Sought(..)");
    let text = serde_json::to_string(&sought).expect("it is JSON");
    assert!(!text.contains(VALUE));
    let mut changed: Value = serde_json::from_str(&text).expect("JSON");
    let known = changed["known"].as_str().expect("digits").to_owned();
    for wrong in ["", &known[2..], &format!("{known}00")] {
        changed["known"] = json!(wrong);
        let sought = serde_json::from_value::<Sought>(changed.clone()).expect("digits");
        assert_eq!(Keeping::of(&sought).err(), Some(NotWhole));
    }
    for wrong in ["a", "zz"] {
        changed["known"] = json!(wrong);
        let error = serde_json::from_value::<Sought>(changed.clone()).expect_err("no digits");
        assert!(
            error.to_string().contains("not the digits of a matcher"),
            "{error}"
        );
    }
    sought.wipe();
    assert_eq!(Keeping::of(&sought).err(), Some(NotWhole));
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
    let closed = sanitizer.sought().expect_err("the vault is closed");
    assert_eq!(closed, Closed("locked".to_owned()));
}

/// What the file adds arrives whole too: a form or an allowance that does not read is none that is passed
/// over.
#[test]
fn a_keeper_passes_over_nothing_of_the_file() {
    let (sanitizer, told, _) = guarding();
    let (_home, key) = with_a_key(&told);
    sanitizer.adds_and_allows(of_the_home(&key));
    let sought = sanitizer.sought().expect("the vault is read");
    let whole = serde_json::to_value(&sought).expect("it is JSON");
    let read = |value: &Value| {
        let sought = serde_json::from_value::<Sought>(value.clone()).expect("it reads");
        Keeping::of(&sought).map(drop)
    };
    assert_eq!(read(&whole), Ok(()));
    for part in [
        "/added/patterns/0/form",
        "/added/allowed/key",
        "/added/allowed/texts/0/1",
    ] {
        let mut changed = whole.clone();
        let wrong = if part.ends_with("key") { "00" } else { "(" };
        *changed.pointer_mut(part).expect("it is handed over") = json!(wrong);
        assert_eq!(read(&changed), Err(NotWhole), "{part}");
    }
}

/// What a keeper that searches by `keeping` goes on by once it is given `newer`, where nothing gives way.
fn and(keeping: &Keeping, newer: &Keeping) -> Keeping {
    let (both, gave_way) = keeping.and(newer);
    assert!(!gave_way);
    both
}

/// What stands in the place of `text` in a line of the output.
fn of_text(keeping: &Keeping, text: &str) -> String {
    let line = line(keeping, &json!({"text": text}).to_string());
    let read: Value = serde_json::from_str(&line).expect("JSON");
    read["text"].as_str().expect("a string").to_owned()
}

/// A keeper takes newer values while it runs, and none that it had is taken away: not one that left the
/// vault, and not the value that a handle had before.
#[test]
fn a_keeper_goes_on_by_all_that_it_was_given() {
    const SECOND: &str = "planted-second-value";
    const ROTATED: &str = "planted-rotated-value";
    let (sanitizer, told, _) = guarding();
    let first = handed(&sanitizer);
    let made = |values: &[(&'static str, &'static str)]| {
        told.guards(values);
        handed(&sanitizer)
    };
    let two = made(&[(HANDLE, ROTATED), ("vault:shop/api", SECOND)]);
    let none = made(&[]);
    assert_eq!(of_text(&none, VALUE), VALUE, "it guards none");
    assert_eq!(of_text(&first, SECOND), SECOND);
    assert_eq!(of_text(&two, VALUE), VALUE, "it left the vault");
    // Whatever the order in which they come, and what guards nothing takes nothing away.
    for all in [
        and(&and(&first, &two), &none),
        and(&and(&two, &first), &none),
        and(&and(&none, &two), &first),
    ] {
        assert_eq!(of_text(&all, VALUE), HANDLE);
        assert_eq!(of_text(&all, ROTATED), HANDLE);
        assert_eq!(of_text(&all, SECOND), "vault:shop/api");
        // They stand under one key, so the text is searched once.
        assert_eq!(all.0.vaults.0.len(), 1);
    }
}

/// The value of the vault `n` of the test of the bound.
fn of_vault(n: usize) -> String {
    format!("planted-value-of-vault-{n:04}")
}

/// A vault that is made again has another key, so nothing says which of its fingerprints a keeper has. It is
/// searched beside those of before. There is a bound for them, and whoever hands one over is told where
/// it is reached. The first ones and the newest stay.
#[test]
fn a_keeper_searches_by_several_vaults_up_to_a_bound() {
    let vault = |n: usize| {
        let key = MatchKey::from_bytes([u8::try_from(n + 1).expect("few"); 32]);
        let mut known = Prints::under(key.id());
        let handle = Handle::try_from(HANDLE.to_owned()).expect("a handle");
        let prints = Prints::prints_of(&key, &handle, of_vault(n).as_bytes());
        known.put(&handle, prints.expect("it is long"));
        let known = OfVault(Arc::new(Matcher::of(key, known)));
        Keeping(Arc::new(Searched::of(
            Vaults(vec![known]),
            Vec::new(),
            None,
            false,
        )))
    };
    let mut all = vault(0);
    for n in 1..VAULTS {
        all = and(&all, &vault(n));
    }
    let knows = |all: &Keeping, n: usize| of_text(all, &of_vault(n)) == HANDLE;
    assert!((0..VAULTS).all(|n| knows(&all, n)));
    assert!(!knows(&all, VAULTS));
    // One that it has takes no place.
    all = and(&all, &vault(0));
    let (all, gave_way) = all.and(&vault(VAULTS));
    assert!(gave_way);
    assert!((0..VAULTS - 1).all(|n| knows(&all, n)) && knows(&all, VAULTS));
    assert!(!knows(&all, VAULTS - 1));
}

/// The same for the patterns that files added: the last file stands whole.
#[test]
fn a_keeper_searches_by_the_patterns_of_several_files_up_to_a_bound() {
    let file = |from: usize, count: usize| {
        let added = (from..from + count).map(|n| patterns::Added {
            name: "shop".parse().expect("a name"),
            project: None,
            form: format!("shop{n:04}_[a-z]{{12}}").parse().expect("a form"),
        });
        Keeping(Arc::new(Searched::of(
            Vaults::default(),
            added.collect(),
            None,
            true,
        )))
    };
    let knows = |all: &Keeping, n: usize| {
        let text = format!("shop{n:04}_{}", "xy".repeat(6));
        of_text(all, &text) != text
    };
    let most = and(&file(0, ADDED - 1), &file(ADDED - 1, 1));
    let most = and(&most, &file(0, 2));
    assert!((0..ADDED).all(|n| knows(&most, n)));
    let (most, gave_way) = most.and(&file(ADDED, 1));
    assert!(gave_way);
    let known = (0..=ADDED).filter(|&n| knows(&most, n)).count();
    assert!(knows(&most, ADDED) && known == ADDED, "{known}");
    let (last, gave_way) = most.and(&file(ADDED + 1, ADDED + 1));
    assert!(gave_way);
    assert!((ADDED + 1..=2 * ADDED + 1).all(|n| knows(&last, n)));
}

/// A flow that holds as few bytes back as the values of these tests take.
fn short(keeping: &Keeping) -> Flow {
    let mut flow = keeping.flow();
    flow.tail = 256;
    flow
}

/// All that is stored of `text`, which comes in parts of these lengths, one after the other and again.
fn stored(mut flow: Flow, text: &[u8], parts: &[usize]) -> Vec<u8> {
    let mut stored = Vec::new();
    let mut rest = text;
    for &length in parts.iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (part, behind) = rest.split_at(length.min(rest.len()));
        stored.extend(flow.take(part));
        rest = behind;
    }
    stored.extend(flow.end());
    stored
}

/// Wherever a read cuts a value, it is masked, and nothing beside it is.
#[test]
fn a_value_that_two_reads_cut_is_masked() {
    let keeping = keeping();
    let around = "some words of an error\n".repeat(40);
    let of = |value: &str| format!("{around}a {value} b\n{around}");
    let text = of(VALUE);
    let at = text.find(VALUE).expect("it stands there");
    for cut in at.saturating_sub(2)..=at + VALUE.len() + 2 {
        let mut flow = short(&keeping);
        let mut stored = flow.take(&text.as_bytes()[..cut]);
        stored.extend(flow.take(&text.as_bytes()[cut..]));
        stored.extend(flow.end());
        assert_eq!(String::from_utf8_lossy(&stored), of(HANDLE), "cut at {cut}");
    }
    // As a keeper has it: what is held back takes no more than twice the longest that is looked for.
    let mut flow = keeping.flow();
    let text = of(VALUE).repeat(200);
    let mut given = Vec::new();
    for part in text.as_bytes().chunks(1000) {
        given.extend(flow.take(part));
        assert!(flow.text.len() < 3 * flow.tail + 1000);
    }
    assert!(
        !given.is_empty(),
        "it is stored as it comes and not at the end alone"
    );
    given.extend(flow.end());
    assert_eq!(String::from_utf8_lossy(&given), of(HANDLE).repeat(200));
}

/// A value may be longer than any form that ships with Hive. As much is held back as it takes, so nothing of
/// it is stored before the rest came.
#[test]
fn a_value_longer_than_every_form_is_masked_where_a_read_cuts_it() {
    let (sanitizer, told, _) = guarding();
    let most = handed(&sanitizer).0.patterns.longest();
    let long: String = (0..most).map(|n| format!("planted{n}-")).collect();
    let long: &'static str = Box::leak(long.into_boxed_str());
    told.guards(&[(HANDLE, long)]);
    let mut flow = handed(&sanitizer).flow();
    let (before, last) = long.split_at(long.len() - 1);
    assert_eq!(String::from_utf8_lossy(&flow.take(before.as_bytes())), "");
    let mut stored = flow.take(last.as_bytes());
    stored.extend(flow.end());
    assert_eq!(String::from_utf8_lossy(&stored), HANDLE);
}

/// Each byte of a value takes six where a text writes it as an escape, so six times its length is held back.
#[test]
fn a_value_written_as_escapes_is_masked_where_reads_cut_it() {
    let (sanitizer, told, _) = guarding();
    let most = handed(&sanitizer).0.patterns.longest();
    let long: String = (0..)
        .flat_map(|n: u32| format!("planted{n}-").into_bytes())
        .take(most + 1)
        .map(char::from)
        .collect();
    let escaped: String = long.bytes().map(|byte| format!("\\u{byte:04x}")).collect();
    let length = long.len();
    told.guards(&[(HANDLE, Box::leak(long.into_boxed_str()))]);
    let text = format!("{{\"text\":\"{escaped}\"}}");
    let stored = stored(handed(&sanitizer).flow(), text.as_bytes(), &[length]);
    let stored = String::from_utf8_lossy(&stored);
    assert!(
        stored == format!("{{\"text\":\"{HANDLE}\"}}"),
        "{} bytes, which begin with {:.80}",
        stored.len(),
        stored
    );
}

/// As many letters and digits as asked for, as a key has them.
fn drawn(length: usize) -> String {
    let signs = b"q7WzR4tYb9KmX2vLc8NsH5dJf3GpT6aE";
    (0..length)
        .map(|n| char::from(signs[(n * 7 + n / 32) % 32]))
        .collect()
}

/// The secrets that are known by the word before them, which stays: the name of the pattern, the word, the
/// secret, and what stands behind it.
fn by_a_word() -> Vec<(&'static str, String, String, &'static str)> {
    let basic = ["YXBwOnpL", "M3ZOOHFS", "dzJMeA=="].concat();
    let slack = "https://hooks.slack.com/services/".to_owned();
    vec![
        ("bearer-token", "Bearer ".into(), drawn(60), ""),
        (
            "basic-credentials",
            "Authorization: Basic ".into(),
            basic,
            "",
        ),
        (
            "azure-storage-key",
            "AccountKey=".into(),
            drawn(86) + "==",
            "",
        ),
        (
            "aws-secret-key",
            "aws_secret_access_key = ".into(),
            drawn(40),
            "",
        ),
        (
            "slack-webhook",
            slack,
            format!("T0A1B2C3D/B0E1F2G3H4/{}", drawn(24)),
            "",
        ),
        (
            "connection-string",
            "postgres://app:".into(),
            drawn(20),
            "@db.example/x",
        ),
        (
            "connection-string",
            "Server=db;User Id=app;Password=".into(),
            drawn(20),
            ";Encrypt=true",
        ),
    ]
}

/// Where a cut falls inside such a secret, or beside it, the word went into the file before the secret came.
/// It is known by that word all the same, and the word stands there once.
#[test]
fn a_secret_that_is_known_by_the_word_before_it_is_masked_wherever_it_is_cut() {
    let keeping = keeping();
    for (name, word, secret, behind) in by_a_word() {
        let text = |secret: &str| {
            format!(
                "{} {word}{secret}{behind} {}",
                "a".repeat(700),
                "b".repeat(700)
            )
        };
        let came = text(&secret);
        let is = text(&format!("[masked: looks like {name}]"));
        let at = came.find(&secret).expect("it stands there") - word.len();
        // The first part that is given on ends at each byte of it, and a little beside it.
        for cut in at - 4..at + word.len() + secret.len() + 4 {
            let mut flow = short(&keeping);
            let mut stored = flow.take(&came.as_bytes()[..cut + 256]);
            for part in came.as_bytes()[cut + 256..].chunks(100) {
                stored.extend(flow.take(part));
            }
            stored.extend(flow.end());
            assert_eq!(
                String::from_utf8_lossy(&stored),
                is,
                "{name}, cut at {}",
                cut - at
            );
        }
    }
}

/// The same as a keeper has it, whose flow holds as much back as the longest form takes.
#[test]
fn a_long_line_with_such_secrets_is_masked_as_a_keeper_reads_it() {
    let one = |masked: bool| {
        let all = by_a_word().into_iter().map(|(name, word, secret, behind)| {
            let secret = if masked {
                format!("[masked: looks like {name}]")
            } else {
                secret
            };
            format!("{word}{secret}{behind} beside ")
        });
        all.collect::<String>()
    };
    let text = one(false).repeat(900);
    assert!(text.len() > 6 * keeping().tail(), "{}", text.len());
    let stored = stored(keeping().flow(), text.as_bytes(), &[8192]);
    let is = one(true).repeat(900);
    assert!(
        stored == is.as_bytes(),
        "{} and {} bytes",
        stored.len(),
        is.len()
    );
}

/// Where the vault guards nothing, as much is held back as the longest form takes.
#[test]
fn a_token_is_masked_where_reads_cut_it_and_the_vault_guards_nothing() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[]);
    let text = format!("sent with {} there\n", token());
    let stored = stored(handed(&sanitizer).flow(), text.as_bytes(), &[7]);
    assert_eq!(
        String::from_utf8_lossy(&stored),
        "sent with [masked: looks like github-token] there\n"
    );
}

/// Each time that something is stored of a text it is a text: no character is cut, in a row of them
/// without a line end.
#[test]
fn what_is_stored_cuts_no_character() {
    let text = "\u{fc}\u{20ac}\u{1f41d}".repeat(300);
    let mut flow = short(&keeping());
    let mut stored = String::new();
    for part in text.as_bytes().chunks(5) {
        stored += &String::from_utf8(flow.take(part)).expect("whole characters");
    }
    stored += &String::from_utf8(flow.end()).expect("whole characters");
    assert_eq!(stored, text);
}

/// What a keeper is given while it runs holds for what it holds back as well.
#[test]
fn a_text_that_is_held_back_is_searched_by_what_comes_later() {
    const SECOND: &str = "planted-second-value";
    let (sanitizer, told, _) = guarding();
    let mut flow = short(&handed(&sanitizer));
    assert_eq!(flow.take(format!("a {SECOND}").as_bytes()), b"");
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", SECOND)]);
    flow.seeks(handed(&sanitizer));
    assert_eq!(String::from_utf8_lossy(&flow.end()), "a vault:shop/api");
}

/// What cannot be searched is not stored, and its length is. What comes far enough behind it is stored
/// again.
#[test]
fn what_cannot_be_searched_leaves_its_length() {
    let keeping = keeping();
    let deep = format!("{VALUE} {}u0041", "\\".repeat(1 << 18));
    let behind = "words of an error\n".repeat(20_000);
    let all = stored(
        keeping.flow(),
        format!("{deep}{behind}").as_bytes(),
        &[8192],
    );
    let mut bytes = 0;
    let mut again = 0;
    for one in String::from_utf8(all).expect("a text").lines() {
        assert!(!one.contains(VALUE), "{one}");
        if one.starts_with('{') {
            bytes += usize::try_from(length_of(one)).expect("a length");
        } else {
            again += one.len() + 1;
        }
    }
    assert!(bytes >= deep.len(), "{bytes}");
    // A little of the line that a cut went through.
    assert!(bytes + again <= deep.len() + behind.len() + 18);
    assert!(again > behind.len() / 2, "{again} of {}", behind.len());
    let masked = line(&keeping, &json!({"text": deep}).to_string());
    let read: Value = serde_json::from_str(&masked).expect("JSON");
    let why = read["text"].as_str().expect("words");
    assert!(
        !masked.contains(VALUE) && why.starts_with("[withheld"),
        "{masked}"
    );
}

/// The end of a value that began in what could not be searched is not stored either.
#[test]
fn a_value_that_begins_in_what_cannot_be_searched_is_not_stored() {
    let keeping = keeping();
    // More layers of escapes than are taken out of a text.
    let deep = format!("%{}41", "25".repeat(20));
    let before = "some words of an error ".repeat(8);
    for cut in 1..VALUE.len() {
        let mut flow = short(&keeping);
        // The first part that is given on ends inside the value.
        let mut text = format!("{deep} {before}");
        let first = 256 + 40 - cut;
        text.truncate(first);
        while text.len() < first {
            text.push('.');
        }
        text += VALUE;
        text += &".".repeat(1200);
        let mut stored = flow.take(&text.as_bytes()[..552]);
        for part in text.as_bytes()[552..].chunks(200) {
            stored.extend(flow.take(part));
        }
        stored.extend(flow.end());
        let stored = String::from_utf8_lossy(&stored);
        assert!(stored.contains(WITHHELD), "{stored}");
        // Eight bytes of it are enough to say that a part stands in the clear.
        let parts = VALUE.as_bytes().windows(8);
        for part in parts.map(|part| std::str::from_utf8(part).expect("a text")) {
            assert!(!stored.contains(part), "cut {cut}: {stored}");
        }
    }
}

/// Values that stand side by side give way together, and each of them is named, wherever a read cuts one and
/// also where the row is longer than what is held back.
#[test]
fn each_value_of_a_row_is_named() {
    const SECOND: &str = "planted-second-value";
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", SECOND)]);
    let keeping = handed(&sanitizer);
    let row = VALUE.repeat(30) + &SECOND.repeat(30);
    let text = format!("{} {row} {}", "a".repeat(700), "b".repeat(700));
    let whole = stored(short(&keeping), text.as_bytes(), &[text.len()]);
    let whole = String::from_utf8_lossy(&whole);
    assert!(
        whole.contains(HANDLE) && whole.contains("vault:shop/api"),
        "{whole}"
    );
    for first in 1..100 {
        let stored = stored(short(&keeping), text.as_bytes(), &[first, 100]);
        assert_eq!(String::from_utf8_lossy(&stored), whole, "{first}");
    }
}

/// A row of values without an end is not held for ever, and neither is one in which each begins inside the
/// one before, which is one place.
#[test]
fn a_row_of_values_without_an_end_is_not_held_for_ever() {
    const OVER: &str = "planted-planted-planted-";
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", OVER)]);
    for (value, row) in [(VALUE, VALUE), (OVER, "planted-")] {
        let mut flow = short(&handed(&sanitizer));
        for _ in 0..400 {
            let given = flow.take(row.repeat(8).as_bytes());
            assert!(!String::from_utf8_lossy(&given).contains(value));
            assert!(flow.text.len() <= 4 * 256, "{value}");
        }
    }
}

proptest! {
    /// However a text is cut into parts, what is stored is what masking all of it at once gives, also where
    /// its lines are far longer than what is held back.
    #[test]
    fn a_text_in_parts_is_masked_as_a_whole_one(
        words in proptest::collection::vec(
            prop_oneof![
                20 => "[a-z\u{fc}]{1,12} ".prop_map(|words| words),
                1 => "[a-z]{1,12}\n".prop_map(|words| words),
                2 => Just(format!(" {VALUE} ")),
                2 => Just(format!(" {} ", token())),
                6 => proptest::sample::select(by_a_word())
                    .prop_map(|(_, word, secret, behind)| format!(" {word}{secret}{behind} ")),
            ],
            1..300,
        ),
        parts in proptest::collection::vec(1_usize..700, 1..8),
    ) {
        let keeping = keeping();
        let text = words.concat();
        let whole = match mask(text.as_bytes(), &*keeping.0) {
            Masked::Clean => text.clone().into_bytes(),
            Masked::Rewritten(rewritten) => rewritten.into_text(),
            Masked::Held(held) => panic!("{held:?}"),
        };
        let stored = stored(short(&keeping), text.as_bytes(), &parts);
        prop_assert_eq!(String::from_utf8_lossy(&stored), String::from_utf8_lossy(&whole));
    }
}
