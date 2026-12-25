use std::fs;

use hive_core::event::placement::Level;
use hive_rules::contract::{Answered, Point, SanitizerRules, Unreachable};
use hive_rules::guard::GuardSettings;
use hive_rules::list::defined::{Act, Definition, When};
use proptest::prelude::*;

use super::*;
use crate::rules::making::tests::{Home, deny, handles, name};
use crate::rules::making::{Definitions, make};
use crate::rules::order::Settings;

/// The list of these definitions.
fn list_of(definitions: &Definitions) -> Ordered {
    make(SanitizerRules::of_this_build(), definitions, &handles())
        .unwrap_or_else(|error| panic!("the list is made: {error}"))
}

/// The table of the list of these definitions.
fn table_of(definitions: &Definitions) -> Table {
    Table::of(&list_of(definitions), definitions)
}

/// The list of the guard and two rules of the file, one closed and one open.
fn three() -> Definitions {
    Definitions {
        settings: Settings {
            cache_guard: Some(GuardSettings { large: 100_000 }),
            ..Settings::default()
        },
        rules: vec![
            deny(
                "no-force-push",
                &[Point::ToolAboutToRun, Point::PermissionRequested],
                Unreachable::Closed,
            ),
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Open),
        ],
    }
}

/// Definitions of the file that each make a rule and that stand together: a name of its own each,
/// one point or more, a rule that only reports failing open, and code alone.
fn definitions() -> impl Strategy<Value = Definitions> {
    let rule = (
        proptest::sample::subsequence(Point::ALL.to_vec(), 1..=Point::ALL.len()),
        any::<bool>(),
        any::<bool>(),
        0..4u8,
    );
    (any::<bool>(), proptest::collection::vec(rule, 0..8)).prop_map(|(guard, rules)| Definitions {
        settings: Settings {
            cache_guard: guard.then_some(GuardSettings { large: 1_000 }),
            ..Settings::default()
        },
        rules: rules
            .into_iter()
            .enumerate()
            .map(|(at, (points, closed, reports, act))| Definition {
                name: name(&format!("rule-{at}")),
                at: points,
                when: When::default(),
                act: match act {
                    0 => Act::Allow,
                    1 => Act::Deny {
                        reason: "no".to_owned(),
                    },
                    2 => Act::Hold {
                        reason: "wait".to_owned(),
                    },
                    _ => Act::AddContext {
                        text: "see the page".to_owned(),
                    },
                },
                unreachable: if closed && !reports {
                    Unreachable::Closed
                } else {
                    Unreachable::Open
                },
                reports,
            })
            .collect(),
    })
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    #[test]
    fn a_table_reads_back_as_it_was_written(definitions in definitions()) {
        let list = list_of(&definitions);
        let table = Table::of(&list, &definitions);
        prop_assert_eq!(Table::read(table.text().as_bytes()), Some(table.clone()));
        for &point in Point::ALL {
            for lost in [Answered::Node, Answered::Home] {
                prop_assert_eq!(
                    table.closed_by(point, lost),
                    list.unreachables().closed_by(point, lost)
                );
            }
        }
        prop_assert_eq!(table.rules.len(), list.rules().count());
    }
}

#[test]
fn a_table_is_written_into_the_home_and_read_back() {
    let home = Home::new("written");
    let table = table_of(&three());
    assert_eq!(read(home.path()), None, "a home with no file has no table");
    publish(home.path(), &table).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read(home.path()), Some(table));
    assert_eq!(
        path(home.path()),
        home.path().join("rules").join("list.json")
    );
}

#[test]
fn a_missing_large_foreign_or_broken_file_is_no_table() {
    let table = table_of(&three());
    let text = table.text();
    assert!(Table::read(text.as_bytes()).is_some(), "the text reads");
    let other_format = text.replacen("\"format\":1", "\"format\":2", 1);
    let other_version = text.replacen(&table.version, &"0".repeat(64), 1);
    let other_rule = text.replacen("no-secrets", "no-secret", 1);
    let other_said = text.replacen(&table.said, &"0".repeat(64), 1);
    let other_point = text.replacen("prompt.before_send", "prompt.before_sent", 1);
    let more = text.replacen("\"format\":1", "\"format\":1,\"more\":true", 1);
    let cut = &text[..text.len() / 2];
    let mut large = text.trim_end().to_owned();
    large.push_str(&" ".repeat(usize::try_from(TABLE_MOST).unwrap_or(usize::MAX)));
    for (what, broken) in [
        ("another format", other_format.as_str()),
        ("a version that is not its own", other_version.as_str()),
        ("a rule changed under its version", other_rule.as_str()),
        (
            "what the rules say changed under its version",
            other_said.as_str(),
        ),
        ("a point that is none", other_point.as_str()),
        ("a key that the format has not", more.as_str()),
        ("a cut text", cut),
        ("a text larger than the most", large.as_str()),
        ("no JSON", "list"),
        ("an empty file", ""),
    ] {
        assert_ne!(broken, text, "{what} changes the text");
        assert_eq!(Table::read(broken.as_bytes()), None, "{what} is no table");
    }
    for said in [
        String::new(),
        "0".repeat(63),
        "0".repeat(65),
        table.said.to_uppercase(),
        format!("{}g", &table.said[..63]),
    ] {
        let under_its_version = Table::versioned(
            said.clone(),
            table.rules.clone(),
            table.closed_node.clone(),
            table.closed_home.clone(),
        );
        assert_ne!(under_its_version.said, table.said);
        assert_eq!(
            Table::read(under_its_version.text().as_bytes()),
            None,
            "what the rules say is 64 lowercase hexadecimal digits, even under its own version: {said:?}"
        );
    }

    let home = Home::new("broken");
    assert_eq!(read(home.path()), None, "a missing file is no table");
    publish(home.path(), &table).unwrap_or_else(|error| panic!("{error}"));
    fs::write(path(home.path()), large.as_bytes()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read(home.path()), None, "a large file is no table");
}

/// The router closes the calls that start workers at enforce and at no other level, and never a point. The file
/// says so by the row of its rule, which a reader before this one takes as well. A rule of another name, or one of
/// the file, says nothing of them.
#[test]
fn the_router_closes_the_calls_that_start_workers_at_enforce_alone() {
    for (level, holds, closes) in [
        (None, false, false),
        (Some(Level::Shadow), false, false),
        (Some(Level::Advise), true, false),
        (Some(Level::Enforce), true, true),
    ] {
        let mut definitions = three();
        definitions.settings.router = level;
        let table = table_of(&definitions);
        let read = Table::read(table.text().as_bytes()).expect("the table reads");
        assert_eq!(read, table, "{level:?}");
        assert_eq!(read.holds_the_router(), holds, "{level:?}");
        let closed = read.closes_workers().map(RuleName::as_str);
        assert_eq!(closed, closes.then_some("router"), "{level:?}");
        assert_eq!(
            read.closed_node,
            table_of(&three()).closed_node,
            "{level:?}"
        );
        assert_eq!(
            read.closed_home,
            table_of(&three()).closed_home,
            "{level:?}"
        );
        let mut of_the_file = table.clone();
        for row in &mut of_the_file.rules {
            row.from = Origin::File;
        }
        assert_eq!(of_the_file.closes_workers(), None, "{level:?}");
    }
}

/// The text whose digest is said of a file without the table of the router is the one from before
/// that table, so no list in force changes its version by an update of Hive.
#[test]
fn a_file_without_the_table_of_the_router_keeps_its_version() {
    let mut definitions = Definitions::default();
    let before = |guard: &str| version_of(&format!(r#"{{"cache_guard":{guard},"rules":[]}}"#));
    assert_eq!(said(&definitions), before("null"));
    definitions.settings.cache_guard = Some(GuardSettings { large: 100_000 });
    assert_eq!(said(&definitions), before(r#"{"large":100000}"#));
    definitions.settings.router = Some(Level::Shadow);
    assert_ne!(said(&definitions), before(r#"{"large":100000}"#));
}

#[test]
fn two_lists_of_the_same_rules_have_one_version() {
    let one = table_of(&three());
    let two = table_of(&three());
    assert_eq!(one.version, two.version);
    assert_eq!(one.text(), two.text());
    assert_eq!(one.version.len(), 64);
    assert!(
        one.version
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    );

    let mut other = three();
    other.rules.reverse();
    let reversed = table_of(&other);
    assert_ne!(
        one.version, reversed.version,
        "another order is another list"
    );
    let mut open = three();
    open.rules[0].unreachable = Unreachable::Open;
    assert_ne!(
        one.version,
        table_of(&open).version,
        "a rule that fails otherwise is another list"
    );
    let mut without = three();
    without.settings.cache_guard = None;
    assert_ne!(
        one.version,
        table_of(&without).version,
        "a list without the guard is another list"
    );
    let mut colder = three();
    colder.settings.cache_guard = Some(GuardSettings { large: 100_001 });
    let mut enforced = three();
    enforced.settings.router = Some(Level::Enforce);
    let mut advised = three();
    advised.settings.router = Some(Level::Advise);
    assert_ne!(
        table_of(&advised).version,
        table_of(&enforced).version,
        "another level of the router is another list"
    );
    let mut reason = three();
    reason.rules[0].act = Act::Deny {
        reason: "not now".to_owned(),
    };
    let mut held = three();
    held.rules[0].act = Act::Hold {
        reason: "not here".to_owned(),
    };
    let mut when = three();
    when.rules[0].when.tool = vec!["Bash".to_owned()];
    let mut typed = three();
    typed.rules[1].when.typed = Some(hive_rules::contract::Typed::Nobody);
    for (what, edited) in [
        ("another `large` of the guard", colder),
        ("another reason of an action", reason),
        ("another action", held),
        ("another condition", when),
        ("another typist in a condition", typed),
    ] {
        let edited = table_of(&edited);
        assert_eq!(
            edited.rules, one.rules,
            "{what} leaves the rows as they are"
        );
        assert_ne!(one.version, edited.version, "{what} is another list");
    }
}

#[test]
fn a_table_is_replaced_while_a_reader_holds_it_open() {
    let home = Home::new("held-open");
    let before = table_of(&Definitions::default());
    let after = table_of(&three());
    publish(home.path(), &before).unwrap_or_else(|error| panic!("{error}"));
    let mut held =
        fs::File::open(path(home.path())).unwrap_or_else(|error| panic!("the reader: {error}"));
    let published = publish(home.path(), &after);
    assert!(
        published.is_ok(),
        "a table is published over a file that a reader holds open: {published:?}"
    );
    assert_eq!(
        read(home.path()),
        Some(after),
        "a new reader reads the new table"
    );
    let mut text = String::new();
    held.read_to_string(&mut text)
        .unwrap_or_else(|error| panic!("the held file reads: {error}"));
    assert_eq!(
        text,
        before.text(),
        "the reader that held the file open reads the table before whole, never a mix of the two"
    );
}

/// The table is its owner's alone however the file stood before: on Unix it has the mode 0600, and
/// on Windows a protected DACL owned by the user that names the owner and SYSTEM alone, read by
/// block B14's helper of the tests of the home (`daemon::home::testing::acl`). The file before
/// was readable by every user, so a table written over it in place, or written beside it with
/// ordinary rights and renamed, fails here.
#[test]
fn the_table_is_readable_by_its_owner_only() {
    let home = Home::new("own");
    let table = table_of(&three());
    fs::create_dir_all(home.path().join(FOLDER)).unwrap_or_else(|error| panic!("{error}"));
    fs::write(path(home.path()), "a file of everyone\n").unwrap_or_else(|error| panic!("{error}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path(home.path()), fs::Permissions::from_mode(0o644))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    #[cfg(windows)]
    {
        use crate::daemon::home::testing::acl;
        acl::set_dacl(
            &path(home.path()),
            &format!("D:P(A;;FA;;;{})(A;;FR;;;BU)", acl::user_text()),
        );
    }
    publish(home.path(), &table).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read(home.path()), Some(table));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(path(home.path()))
            .unwrap_or_else(|error| panic!("{error}"))
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "the table is its owner's alone: {mode:o}"
        );
    }
    // The message names no SID of the user, so that no account id reaches the log of CI.
    #[cfg(windows)]
    {
        use crate::daemon::home::testing::acl;
        let dacl = acl::dacl_of(&path(home.path()));
        assert!(
            dacl.protected
                && dacl.owned_by_the_user
                && dacl.names_the_owner
                && dacl.names_system
                && dacl.others.is_empty(),
            "the table is owned by the user, and its protected DACL names that owner and SYSTEM alone: protected {}, owned by the user {}, names the owner {}, names SYSTEM {}, others {}",
            dacl.protected,
            dacl.owned_by_the_user,
            dacl.names_the_owner,
            dacl.names_system,
            dacl.others.len()
        );
    }
}

/// What the definitions of [`three`] say: the SHA-256 of their canonical text, which this pins.
const SAID_OF_THREE: &str = "42c2f370b4c8413072bcb4609a71ee14f7d86785d315376ec35ddea49fcd1646";

#[test]
fn the_table_holds_each_rule_in_order_with_its_closed_points() {
    let table = table_of(&three());
    let text = table.text();
    let expected = format!(
        concat!(
            "{{\"closed\":{{\"home\":{{\"permission.before_ask\":\"no-force-push\",\"tool.before_call\":\"no-force-push\"}},",
            "\"node\":{{\"permission.before_ask\":\"no-force-push\",\"tool.before_call\":\"no-force-push\"}}}},",
            "\"format\":1,\"rules\":[",
            "{{\"answered\":\"home\",\"at\":[\"prompt.before_send\"],\"from\":\"built_in\",\"name\":\"cache-guard\",\"reports\":false,\"runs\":\"code\",\"unreachable\":\"open\"}},",
            "{{\"answered\":\"home\",\"at\":[\"tool.before_call\",\"permission.before_ask\"],\"from\":\"file\",\"name\":\"no-force-push\",\"reports\":false,\"runs\":\"code\",\"unreachable\":\"closed\"}},",
            "{{\"answered\":\"home\",\"at\":[\"prompt.before_send\"],\"from\":\"file\",\"name\":\"no-secrets\",\"reports\":false,\"runs\":\"code\",\"unreachable\":\"open\"}},",
            "{{\"answered\":\"home\",\"at\":[\"tool.before_call\",\"permission.before_ask\"],\"from\":\"built_in\",\"name\":\"unread-part\",\"reports\":false,\"runs\":\"code\",\"unreachable\":\"open\"}}",
            "],\"said\":\"{}\",\"version\":\"{}\"}}\n",
        ),
        SAID_OF_THREE, table.version
    );
    assert_eq!(text, expected);
    assert_eq!(
        table.closed_by(Point::ToolAboutToRun, Answered::Home),
        Some(&name("no-force-push"))
    );
    assert_eq!(
        table.closed_by(Point::PromptSubmitted, Answered::Node),
        None
    );
}

#[test]
fn a_table_that_cannot_be_written_takes_the_old_one_away() {
    let home = Home::new("unwritable");
    let table = table_of(&three());
    publish(home.path(), &table).unwrap_or_else(|error| panic!("{error}"));
    assert!(read(home.path()).is_some());
    // The name beside the file, under which a table is written whole, is a folder: no write of
    // the table can begin.
    let beside = home.path().join(FOLDER).join(format!("{FILE}.new"));
    fs::create_dir_all(beside.join("held")).unwrap_or_else(|error| panic!("{error}"));
    let published = publish(home.path(), &table_of(&Definitions::default()));
    assert!(published.is_err(), "the write fails");
    assert_eq!(
        read(home.path()),
        None,
        "the table of the list before is gone, so that every point fails open"
    );
    assert!(!path(home.path()).exists());
}
