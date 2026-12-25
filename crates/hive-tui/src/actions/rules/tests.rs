//! What the person reads of the declared standing rules, and when the command that confirms them is
//! made. The answers are written as JSON, as a daemon gives them, so that one of a later revision
//! can be told.

use serde_json::json;

use super::*;

mod drawn;

const CLIENTS: &str = "019af463-8f9b-7003-8203-040506070809";
const ACME: &str = "019af463-8f9b-7001-8203-040506070809";
const SHOP: &str = "019af463-8f9b-7002-8203-040506070809";
/// A project that the list of the tests does not hold.
const OTHER: &str = "019af463-8f9b-7009-8203-040506070809";
const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";

/// The projects of the tests, as the form spells them.
fn projects() -> [Value; 3] {
    [
        json!({"project": CLIENTS, "path": "clients", "parent": null, "folders": [], "others": []}),
        json!({"project": ACME, "path": "clients/acme", "parent": CLIENTS, "folders": [
            {"node": null, "folder": "/srv/work/acme", "stands": true, "repository": null},
            {"node": "laptop", "folder": "C:\\work\\acme", "stands": false, "repository": null},
        ], "others": []}),
        json!({"project": SHOP, "path": "clients/acme/shop", "parent": ACME, "folders": [
            {"node": null, "folder": "/srv/work/shop", "stands": true,
             "repository": {"common": "/srv/git/shop.git", "checkout": "/srv/work/checkout"}},
        ], "others": [
            {"folder": "/srv/work/till",
             "repository": {"common": "/srv/git/shop.git", "checkout": "/srv/work/till"},
             "project": OTHER, "path": "clients/acme/till"},
        ]}),
    ]
}

/// The rules of the tests, one of each form.
fn rules() -> [Value; 3] {
    [
        json!({"rule": "tests", "file": "/srv/hive/inbox.toml", "project": null,
            "names": ["clients/acme", "clients/new"],
            "holds_in": {"kind": "projects", "projects": [ACME, SHOP]},
            "does": {"kind": "yes", "classes": ["execute"], "patterns": ["cargo test*"],
                "also": ["publishes"]}}),
        json!({"rule": "after-a-while", "file": "/srv/hive/inbox.toml", "project": null,
            "names": [], "holds_in": {"kind": "everywhere"},
            "does": {"kind": "recommended", "kinds": ["question", "limit"], "after": 5_400_001}}),
        json!({"rule": "never-quietly", "file": "/srv/work/shop/.hive/inbox.toml", "project": SHOP,
            "names": [], "holds_in": {"kind": "projects", "projects": [SHOP]},
            "does": {"kind": "ask", "classes": ["connector:tracker"], "patterns": ["*--force*"],
                "consequences": ["merges", "deletes"]}}),
    ]
}

/// An answer over the projects and the rules of the tests, all of it confirmed and in force.
pub(super) fn answer() -> Value {
    let projects = projects().map(|says| {
        json!({"says": says, "was": null, "new": false, "claimed_by": null, "not_loaded": null,
            "hidden_signs": false})
    });
    let rules = rules().map(|says| {
        json!({"says": says, "line": 4, "in_force": true, "lapsed": null, "was": null,
            "new": false, "moved": false, "hidden_signs": false})
    });
    hashed(json!({
        "declared": null, "version": SpelledRules::VERSION,
        "confirmed": {"event": EVENT, "at": "2030-01-07T08:00:00.000Z",
            "rules": format!("sha256:{}", "0".repeat(64))},
        "refused": null, "projects": projects, "rules": rules, "gone_projects": [], "gone": [],
        "falls": [],
    }))
}

/// `item` with the hash that a daemon gives for what it holds.
fn hashed(mut item: Value) -> Value {
    let declared: DeclaredRules = serde_json::from_value(item.clone()).expect("an answer");
    item["declared"] = json!(declared.spelled().reference());
    written(item, &declared)
}

/// `item`, which reads as `declared`, with each member that this build writes and that the item leaves out, as one
/// that a revision of the API adds beside the confirmed form. The page confirms only what it writes again word for
/// word, so an answer of the tests holds each of them. What the item holds stays as it is.
pub(super) fn written(mut item: Value, declared: &DeclaredRules) -> Value {
    let again = json!(declared);
    let members = item.as_object_mut().expect("an answer");
    for (name, value) in again.as_object().expect("an answer") {
        if !members.contains_key(name) {
            members.insert(name.clone(), value.clone());
        }
    }
    item
}

/// [`answer`] changed by `change`, with the hash of what it then holds.
pub(super) fn with(change: impl FnOnce(&mut Value)) -> Value {
    let mut item = answer();
    change(&mut item);
    hashed(item)
}

fn read(item: &Value) -> Shown {
    shown(item).expect("an answer of the route")
}

/// The lines in one text, the words of a file behind `| `.
fn text(item: &Value) -> String {
    (read(item).lines.iter())
        .map(|line| match line {
            Line::Gap => "\n".to_owned(),
            Line::Says(words) => format!("{words}\n"),
            Line::Words(words) => format!("| {words}\n"),
        })
        .collect()
}

/// Every place in `value` under `at`, as a pointer.
fn places(value: &Value, at: &str, into: &mut Vec<String>) {
    into.push(at.to_owned());
    match value {
        Value::Object(members) => members
            .iter()
            .for_each(|(name, value)| places(value, &format!("{at}/{name}"), into)),
        Value::Array(items) => (items.iter().enumerate())
            .for_each(|(n, value)| places(value, &format!("{at}/{n}"), into)),
        _ => {}
    }
}

#[test]
fn what_is_shown_whole_is_confirmed_by_its_hash_and_against_the_last_confirmation() {
    let item = answer();
    let command = read(&item).command.expect("a command");
    assert_eq!(json!(command.rules), item["declared"]);
    assert_eq!(json!(command.seen), json!(EVENT));
    let first = with(|item| item["confirmed"] = Value::Null);
    assert_eq!(read(&first).command.expect("a command").seen, None);
}

/// Every single value of the canonical form is in sight: another one gives other lines.
#[test]
fn every_member_of_the_form_changes_what_is_shown() {
    let whole = answer();
    let before = read(&whole).lines;
    let mut held = 0;
    for (list, count) in [("projects", 3), ("rules", 3)] {
        for n in 0..count {
            let says = format!("/{list}/{n}/says");
            let mut all = Vec::new();
            places(whole.pointer(&says).expect("what it says"), &says, &mut all);
            for place in all {
                let old = whole.pointer(&place).expect("a place");
                let others = match old {
                    Value::Bool(old) => vec![json!(!old)],
                    Value::Number(old) => vec![json!(old.as_u64().expect("a number") + 1)],
                    // An id, a name, a word of a closed list, or a text.
                    Value::String(old) => vec![
                        json!(old.replace("-8203-", "-8204-")),
                        json!(format!("{old}x")),
                        json!("merges"),
                        json!("write"),
                    ],
                    Value::Null => vec![
                        json!(OTHER),
                        json!("tower"),
                        json!({"common": "/srv/a.git", "checkout": "/srv/a"}),
                    ],
                    Value::Array(old) if !old.is_empty() => vec![json!([])],
                    _ => continue,
                };
                let mut read_one = false;
                for other in others.iter().filter(|other| *other != old) {
                    let mut item = whole.clone();
                    *item.pointer_mut(&place).expect("a place") = other.clone();
                    // A value that the member does not take is no answer.
                    let Ok(shown) = shown(&item) else { continue };
                    read_one = true;
                    assert_ne!(shown.lines, before, "{place} as {other} is not shown");
                }
                assert!(read_one, "the test has no other value for {place}");
                held += 1;
            }
        }
    }
    assert!(held > 60, "{held} members were changed");
}

/// Whatever a later revision adds, in whichever member, nothing is confirmed.
#[test]
fn nothing_is_confirmed_where_the_answer_holds_what_this_build_does_not_know() {
    let whole = with(|item| {
        item["rules"][0]["lapsed"] = json!({"kind": "taken_out"});
        item["rules"][1]["was"] = rules()[0].clone();
        item["projects"][1]["was"] = projects()[2].clone();
        item["gone"] = json!([rules()[2]]);
        item["gone_projects"] =
            json!([{"was": projects()[2], "claimed_by": null, "not_loaded": null}]);
        item["falls"] = json!([falling("/srv/work/old", Some(ACME))]);
    });
    assert!(read(&whole).command.is_ok());
    let mut all = Vec::new();
    places(&whole, "", &mut all);
    let mut held = 0;
    for place in all {
        let mut item = whole.clone();
        let Some(members) = item.pointer_mut(&place).and_then(Value::as_object_mut) else {
            continue;
        };
        members.insert("since".to_owned(), json!("a later revision"));
        assert_eq!(read(&item).command, Err(Unsent::Unknown), "{place}");
        held += 1;
    }
    assert!(held > 25, "{held} members were tried");
    for (place, later) in [
        ("/rules/0/says/does", json!({"kind": "shrugs"})),
        ("/rules/0/says/holds_in", json!({"kind": "at_night"})),
        ("/rules/0/says/does/also/0", json!("spends")),
        ("/rules/0/lapsed", json!({"kind": "grew_old"})),
    ] {
        let mut item = whole.clone();
        *item.pointer_mut(place).expect("a place") = later;
        assert_eq!(read(&hashed(item)).command, Err(Unsent::Unknown), "{place}");
    }
}

/// A daemon of a revision before the member `falls` leaves it out. What it does not say the person did not read.
#[test]
fn nothing_is_confirmed_where_the_answer_lacks_a_member() {
    for member in ["falls", "gone", "confirmed", "refused"] {
        let mut item = answer();
        item.as_object_mut().expect("an object").remove(member);
        let command = shown(&item).ok().map(|shown| shown.command);
        assert!(
            matches!(command, None | Some(Err(Unsent::Unknown))),
            "{member}"
        );
    }
}

#[test]
fn nothing_is_confirmed_at_another_version_or_hash_or_where_the_daemon_refuses_it() {
    let mut later = answer();
    later["version"] = json!(SpelledRules::VERSION + 1);
    assert_eq!(
        read(&later).command,
        Err(Unsent::Version(SpelledRules::VERSION + 1))
    );
    let mut other = answer();
    other["declared"] = json!(format!("sha256:{}", "1".repeat(64)));
    assert_eq!(read(&other).command, Err(Unsent::Hash));
    // A daemon that shows one rule and gives the hash of another.
    let mut shows = answer();
    shows["rules"][0]["says"]["does"]["patterns"][0] = json!("cargo tree*");
    assert_eq!(read(&shows).command, Err(Unsent::Hash));
    let none = with(|item| item["rules"] = json!([]));
    assert_eq!(read(&none).command, Err(Unsent::Nothing));
    let taken = with(|item| {
        item["rules"] = json!([]);
        item["gone"] = json!([rules()[2]]);
    });
    assert!(
        read(&taken).command.is_ok(),
        "a yes takes out what still asks"
    );
    for (refused, said) in [
        (
            json!({"kind": "too_long", "bytes": 70_000, "file": "/srv/hive/inbox.toml"}),
            "They take 70000 bytes, and at most 65536 can be shown",
        ),
        (json!({"kind": "not_passed"}), "sanitizer does not pass"),
        (
            json!({"kind": "unread", "files": ["/srv/a.toml", "/srv/b.toml"]}),
            "first:\n| /srv/a.toml\n| /srv/b.toml\n",
        ),
        (
            json!({"kind": "asleep"}),
            "a reason that this build does not know",
        ),
    ] {
        let mut item = answer();
        item["refused"] = refused;
        assert_eq!(read(&item).command, Err(Unsent::Refused));
        let text = text(&item);
        assert!(
            text.contains("NOBODY CAN CONFIRM THEM") && text.contains(said),
            "{text}"
        );
        assert!(!text.contains("WHAT A YES DOES"), "{text}");
    }
}

#[test]
fn a_sign_that_deceives_is_written_as_its_escape() {
    for (given, seen) in [
        ("cargo test*", "cargo test*"),
        ("r\u{f4}le", "r\u{f4}le"),
        ("a\u{200b}b", "a\\u{200b}b"),
        ("a\u{202e}b", "a\\u{202e}b"),
        ("a\u{2067}b", "a\\u{2067}b"),
        ("a\u{1b}[2Jb", "a\\u{1b}[2Jb"),
        // A path of two lines looks like two paths.
        ("/srv/a\n/srv/b", "/srv/a\\u{a}/srv/b"),
        ("rm\u{a0}x", "rm\\u{a0}x"),
        ("a\tb", "a\\u{9}b"),
        // A blank that the eye does not count.
        ("rm x ", "rm x\\u{20}"),
        (" rm x", "\\u{20}rm x"),
        ("rm  x", "rm \\u{20}x"),
        // A text that reads as an escape is none, and does not look like one.
        ("a\\u{200b}b", "a\\u{5c}u{200b}b"),
        ("a\\u{5c}u{200b}b", "a\\u{5c}u{5c}u{200b}b"),
        ("C:\\u\\use", "C:\\u\\use"),
    ] {
        assert_eq!(visible(given), seen, "{given:?}");
    }
}

/// The daemon says it of what is declared, and of nothing else: the rest is looked through here.
#[test]
fn a_sign_that_deceives_is_said_wherever_a_text_holds_one() {
    let hidden = "/srv/a\u{202e}b";
    assert!(!text(&answer()).contains(SIGNS));
    let mut old_rule = rules()[0].clone();
    old_rule["does"]["patterns"][0] = json!(hidden);
    let mut old_project = projects()[2].clone();
    old_project["folders"][0]["repository"]["common"] = json!(hidden);
    let cases: [(&str, &str, Value); 9] = [
        ("a pattern", "/rules/0/says/does/patterns/0", json!(hidden)),
        ("a file", "/rules/0/says/file", json!(hidden)),
        (
            "a repository",
            "/projects/2/says/folders/0/repository/checkout",
            json!(hidden),
        ),
        ("a rule before", "/rules/0/was", old_rule.clone()),
        ("a project before", "/projects/2/was", old_project.clone()),
        ("a claim", "/projects/2/claimed_by", json!(hidden)),
        (
            "what does not load",
            "/projects/2/not_loaded",
            json!(hidden),
        ),
        ("a rule that went", "/gone", json!([old_rule])),
        (
            "a project that went",
            "/gone_projects",
            json!([{"was": old_project, "claimed_by": null, "not_loaded": null}]),
        ),
    ];
    for (what, place, value) in cases {
        let text = text(&with(|item| {
            *item.pointer_mut(place).expect("a place") = value;
        }));
        assert!(text.contains(SIGNS), "{what}: {text}");
        assert!(text.contains("\n| /srv/a\\u{202e}b\n"), "{what}: {text}");
        assert!(!text.contains('\u{202e}'), "{what}");
    }
    // The daemon knows of a sign that this build does not: everything past ASCII is in sight, also where
    // this build finds another sign beside it, and wherever else the text stands.
    for beside in ["", "\u{200b}"] {
        let text = text(&with(|item| {
            item["rules"][0]["says"]["does"]["patterns"][0] = json!(format!("r\u{f4}le{beside}*"));
            item["rules"][0]["hidden_signs"] = json!(true);
            item["projects"][1]["says"]["path"] = json!("clients/r\u{f4}le");
            item["projects"][1]["hidden_signs"] = json!(true);
        }));
        assert!(
            text.contains(SIGNS) && text.contains("| r\\u{f4}le"),
            "{text}"
        );
        assert!(
            text.contains("| clients/r\\u{f4}le\n") && text.is_ascii(),
            "{text}"
        );
    }
}

#[test]
fn a_rule_says_what_it_does_and_where() {
    let text = text(&with(|item| {
        item["confirmed"] = Value::Null;
        for list in ["projects", "rules"] {
            for one in item[list].as_array_mut().expect("a list") {
                one["new"] = json!(true);
            }
        }
        item["rules"][0]["in_force"] = json!(false);
        item["rules"][1]["in_force"] = json!(false);
    }));
    for said in [
        "Nobody has confirmed any standing rules.\n",
        "Rule 1\n| tests\nNOT IN FORCE: it is new, and nobody has confirmed it.\nIt SAYS YES for you to a call of a tool of these classes:\n| execute\n",
        "one of these patterns, in which * stands for anything:\n| cargo test*\nIt ALSO says yes to a call that publishes.\nIt holds in these projects alone:\n| clients/acme\n| clients/acme/shop\n",
        "Its file names these too, at which no project stands, so it holds in none there:\n| clients/new\n",
        "It TAKES THE RECOMMENDED ANSWER for you, 1h 30m 1ms after the question was raised, of an item of these kinds:\n| question\n| limit\n",
        "It ALWAYS ASKS you, whatever another rule says.\nIt does so about a call of a tool of these classes:\n| connector:tracker\nSuch a call is asked about where it merges or deletes.\n",
        "It is declared in the file of this project:\n| clients/acme/shop\n",
        "| clients\n",
        "No rule answers in it",
        "It has a folder on another node, of this name:\n| laptop\nThe folder there, of which Hive cannot tell here whether it stands",
        "It is the first yes to standing rules here.\nIt lets rule 1 ANSWER FOR YOU, which answers nothing now:\n| tests\nIt does so in every project in which it holds.\nIt lets rule 2 ANSWER FOR YOU, which answers nothing now:\n| after-a-while\n",
        "NOT YET: no rule answers in it before a yes.\n",
        "To take a yes back, take the rule out of its file",
    ] {
        let said = said.replace("No rule answers in it", "so no rule answers in it");
        assert!(text.contains(&said), "{said}\nis not in\n{text}");
    }
}

#[test]
fn what_differs_from_the_last_confirmation_is_said() {
    let nothing = text(&answer());
    assert!(
        nothing.contains("It changes nothing: all of this was confirmed already.")
            && !nothing.contains("NOT IN FORCE"),
        "{nothing}"
    );
    let mut asked = rules()[2].clone();
    asked["does"]["patterns"] = json!(["*--hard*"]);
    let mut stood = projects()[2].clone();
    stood["folders"][0]["folder"] = json!("/srv/old/shop");
    let mut went = projects()[2].clone();
    went["project"] = json!(OTHER);
    went["path"] = json!("clients/acme");
    let lapse = |lapse: Value| {
        move |item: &mut Value| {
            item["rules"][0]["in_force"] = json!(false);
            item["rules"][0]["lapsed"] = lapse;
        }
    };
    let cases: [(Value, &[&str]); 11] = [
        (
            with(lapse(json!({"kind": "taken_out"}))),
            &[
                "that yes counts no more.\nIts file did not declare it for a while.\n",
                "It lets rule 1 ANSWER FOR YOU, which answers nothing now:\n| tests\n",
            ],
        ),
        (
            with(lapse(json!({"kind": "changed"}))),
            &["Its file declared it with other words for a while"],
        ),
        (
            with(lapse(
                json!({"kind": "project_left", "project": OTHER, "path": "clients/old"}),
            )),
            &[
                "stood at another place among them. Its id is 019af463-8f9b-7009-8203-040506070809:\n| clients/old\n",
            ],
        ),
        (
            with(lapse(
                json!({"kind": "asking_rule_went", "rule": "careful"}),
            )),
            &["what it asks about:\n| careful\n"],
        ),
        (
            with(|item| item["rules"][2]["was"] = asked),
            &[
                "until a yes it also asks as it was confirmed",
                "BEFORE, as it was confirmed:\n",
                "| *--hard*\n",
                "It ENDS what rule 3 asked as it was confirmed, and leaves what it says now:\n| never-quietly\n",
            ],
        ),
        (
            with(|item| item["rules"][1]["moved"] = json!(true)),
            &[
                "It stands at another place in the order",
                "It gives rule 2 its new place in the order:\n| after-a-while\n",
            ],
        ),
        (
            with(|item| {
                item["rules"].as_array_mut().expect("rules").pop();
                item["gone"] = json!([rules()[2], rules()[0]]);
            }),
            &[
                "Rule 3\n| never-quietly\nIt still asks you, until a yes takes it out. A rule that answers may then answer for you what this one keeps from it.\n",
                "Rule 4\n| tests\nIt answers nothing any more.\n",
                "It ENDS rule 3, which is among the rules no more and still asks you:\n| never-quietly\n",
                // Rule 1 has that name as well.
                "It takes out rule 4, which is among the rules no more and answers nothing already:\n| tests\nThat is the one of this file:\n| /srv/hive/inbox.toml\n",
            ],
        ),
        (
            with(|item| item["projects"][2]["was"] = stood),
            &[
                "Project, CHANGED since it was confirmed:\n",
                "| /srv/old/shop\n",
                "In force, but NOT IN EVERY PROJECT in which it holds.\nIt answers in these projects:\n| clients/acme\nIt answers nothing in these BEFORE A YES:\n| clients/acme/shop\n",
                "NOT YET: no rule answers in it before a yes.\n",
                "It lets rule 1 answer for you in MORE PLACES than now:\n| tests\nThey are these projects, or folders of them:\n| clients/acme/shop\n",
            ],
        ),
        (
            // The one is new, the other is among the projects no more, and both are said.
            with(|item| {
                item["projects"][1]["new"] = json!(true);
                item["gone_projects"] =
                    json!([{"was": went, "claimed_by": null, "not_loaded": null}]);
            }),
            &[
                "ANOTHER PROJECT stood at this path when the rules were confirmed, of the id 019af463-8f9b-7009-8203-040506070809.",
                "No declared rule brings it into the list now, or Hive does not know it any more.",
            ],
        ),
        (
            with(|item| item["projects"][2]["not_loaded"] = json!("/srv/work/shop")),
            &[
                "STOPPED: this folder or file of it does not load",
                "as they stand in this list:\n| /srv/work/shop\n",
            ],
        ),
        (
            with(|item| {
                item["projects"][2]["claimed_by"] = json!("/srv/work/b/.hive/project.toml")
            }),
            &[
                "STOPPED: a file from elsewhere claims this project",
                "| /srv/work/b/.hive/project.toml\n",
                "After a yes, too, no rule answers in these projects or under them, since another file claims them:\n| clients/acme/shop\n",
            ],
        ),
    ];
    for (item, all) in cases {
        let text = text(&item);
        for said in all {
            assert!(text.contains(said), "{said}\nis not in\n{text}");
        }
        assert!(read(&item).command.is_ok(), "{all:?} is confirmed as well");
    }
}

/// Two projects that changed places are each said to stand where the other one stood.
#[test]
fn a_swap_of_two_projects_is_said_at_both() {
    let text = text(&with(|item| {
        for (n, was) in [(1, "clients/acme/shop"), (2, "clients/acme")] {
            let mut before = item["projects"][n]["says"].clone();
            before["path"] = json!(was);
            item["projects"][n]["was"] = before;
        }
    }));
    assert_eq!(
        text.matches("ANOTHER PROJECT stood at this path").count(),
        2,
        "{text}"
    );
}

/// A rule that answered and asks now asks at once, and is never said to ask as it was confirmed.
#[test]
fn a_rule_that_answered_and_asks_now_is_named() {
    let text = text(&with(|item| {
        let was = item["rules"][2]["says"].clone();
        item["rules"][2]["was"] = was;
        item["rules"][2]["was"]["does"] = rules()[1]["does"].clone();
    }));
    for said in [
        "As it was confirmed it answered for you, and that counts no more.\n",
        "It takes out what was confirmed of rule 3, which answered for you then and asks you now:\n| never-quietly\n",
    ] {
        assert!(text.contains(said), "{said}\nis not in\n{text}");
    }
    assert!(!text.contains("also asks as it was confirmed"), "{text}");
    assert!(!text.contains("It changes nothing"), "{text}");
}

/// Hive's own words hold nothing that a file gives, so a rule that is called `nothing` says nothing.
#[test]
fn no_name_stands_in_the_words_of_hive() {
    let named = |rule: &str, node: &str| {
        let item = with(|item| {
            for (n, one) in item["rules"]
                .as_array_mut()
                .expect("rules")
                .iter_mut()
                .enumerate()
            {
                one["says"]["rule"] = json!(format!("{rule}-{n}"));
                one["new"] = json!(true);
            }
            item["rules"][0]["lapsed"] = json!({"kind": "asking_rule_went", "rule": rule});
            item["rules"][0]["new"] = json!(false);
            item["projects"][1]["says"]["folders"][1]["node"] = json!(node);
        });
        let is_ours = |line: &Line| !matches!(line, Line::Words(_));
        (read(&item).lines.into_iter())
            .filter(is_ours)
            .collect::<Vec<_>>()
    };
    let ours = named("nothing", "none");
    assert_eq!(ours, named("careful", "tower"));
    assert!(ours.len() > 40, "{} lines", ours.len());
}

/// Each reason for which an answering rule is not in force is said as that one, and none of them as in force.
#[test]
fn a_rule_that_is_not_in_force_is_never_said_to_be() {
    let was = rules()[2].clone();
    let not = |rule: usize, change: &dyn Fn(&mut Value)| {
        let text = text(&with(|item| {
            item["rules"][rule]["in_force"] = json!(false);
            change(item);
        }));
        let (_, rest) = text
            .split_once(&format!("\nRule {}\n", rule + 1))
            .expect("the rule");
        rest.split_once("\n\n").expect("a gap").0.to_owned()
    };
    let claimed = not(0, &|item| {
        for project in [1, 2] {
            item["projects"][project]["claimed_by"] = json!("/srv/work/b/.hive/project.toml");
        }
    });
    let changed = not(0, &|item| item["rules"][0]["was"] = was.clone());
    let new = not(0, &|item| item["rules"][0]["new"] = json!(true));
    let around = not(1, &|item| {
        for project in 0..3 {
            item["projects"][project]["new"] = json!(true);
        }
    });
    for (rule, said) in [
        (
            &claimed,
            "NOT IN FORCE, though it was confirmed: it answers in no project now.\nIt answers nothing in these, also after a yes, as the project says below:\n| clients/acme\n| clients/acme/shop\n",
        ),
        (
            &changed,
            "NOT IN FORCE: it says something else than what was confirmed.\n",
        ),
        (
            &new,
            "NOT IN FORCE: it is new, and nobody has confirmed it.\n",
        ),
        (
            &around,
            "NOT IN FORCE, though it was confirmed: it answers in no project now.\n",
        ),
    ] {
        assert!(rule.contains(said), "{said}\nis not in\n{rule}");
        assert!(!rule.contains("In force"), "{rule}");
    }
    assert!(!around.contains("stops"), "nothing stops them: {around}");
    // One that asks is in force at once, and is told from one that was confirmed.
    let asks = text(&with(|item| item["rules"][2]["new"] = json!(true)));
    assert!(
        asks.contains("| never-quietly\nIn force: a rule that asks needs no yes. It is not among what was confirmed.\n"),
        "{asks}"
    );
}

/// What was confirmed is said with the places that it had then, and what is declared with those of now.
#[test]
fn what_was_confirmed_names_the_projects_as_they_stood_then() {
    let text = text(&with(|item| {
        let mut was = item["projects"][2]["says"].clone();
        was["path"] = json!("clients/shop");
        was["parent"] = json!(CLIENTS);
        item["projects"][2]["was"] = was;
        item["rules"][2]["was"] = rules()[2].clone();
        item["rules"][2]["was"]["does"]["patterns"] = json!(["*--hard*"]);
        let mut went = rules()[2].clone();
        went["rule"] = json!("went");
        item["gone"] = json!([went]);
    }));
    let after = |head: &str| {
        let (_, rest) = text.split_once(head).expect(head);
        rest.split_once("\n\n").expect("a gap").0
    };
    let holds = |path: &str| format!("It holds in these projects alone:\n| {path}\n");
    let declared = after("\nRule 3\n").split_once("BEFORE").expect("before").0;
    assert!(declared.contains(&holds("clients/acme/shop")), "{declared}");
    for was in [after("| *--hard*\n"), after("\nRule 4\n| went\n")] {
        assert!(was.contains(&holds("clients/shop")), "{was}");
        assert!(!was.contains("clients/acme/shop"), "{was}");
    }
}

/// A project that went says what stops it, as one of the list does.
#[test]
fn a_project_that_went_says_who_claims_it_and_what_does_not_load() {
    let text = text(&with(|item| {
        let mut went = projects()[2].clone();
        went["project"] = json!(OTHER);
        item["gone_projects"] =
            json!([{"was": went, "claimed_by": "/srv/c.toml", "not_loaded": "/srv/gone/shop"}]);
    }));
    let (_, went) = text
        .split_once("among the projects no more\n")
        .expect("the projects that went");
    for said in [
        "until you take the claim out of this file:\n| /srv/c.toml\n",
        "which takes this project out:\n| /srv/gone/shop\n",
    ] {
        assert!(went.contains(said), "{said}\nis not in\n{went}");
    }
}

/// What an asking rule kept from the others, a yes may open where it ends it, asks about less or orders it
/// anew, though no rule begins to answer in a folder. It is said at the rule and in the last lines, with the
/// projects, and none of these is said to stay as it is.
#[test]
fn what_an_asking_rule_kept_is_said_to_be_opened() {
    let mut asks = rules()[2].clone();
    asks["does"] = json!({"kind": "ask", "classes": [], "patterns": [], "consequences": []});
    // The project differs in a folder on another node alone, in which no rule answers from here.
    let differs = |item: &mut Value| {
        let was = item["projects"][2]["says"].clone();
        item["projects"][2]["was"] = was;
        let folders = &mut item["projects"][2]["says"]["folders"];
        let far = json!({"node": "laptop", "folder": "/srv/far/shop", "stands": false, "repository": null});
        folders.as_array_mut().expect("folders").push(far);
    };
    let went = |item: &mut Value| {
        item["rules"].as_array_mut().expect("rules").pop();
        item["gone"] = json!([asks]);
    };
    let less = |item: &mut Value| item["rules"][2]["was"] = asks.clone();
    let order = |item: &mut Value| item["rules"][2]["moved"] = json!(true);
    for (change, at_the_rule) in [
        (&went as &dyn Fn(&mut Value), "what this one keeps from it"),
        (&less, "what only those words keep from it"),
        (&order, "so after a yes one may answer for you"),
    ] {
        let both = text(&with(|item| {
            differs(item);
            change(item);
        }));
        assert!(both.contains(at_the_rule), "{both}");
        for said in [
            format!("\n{}\n| clients/acme/shop\n", yes::OPENS),
            "in which a rule may answer more by what stands before this:\n| clients/acme/shop\n"
                .into(),
        ] {
            assert!(both.contains(&said), "{said}\nis not in\n{both}");
        }
        assert!(!both.contains("no rule begins to answer in"), "{both}");
        // Where no rule answers there is none that could answer more.
        let none = text(&with(|item| {
            change(item);
            item["projects"][0]["claimed_by"] = json!("/srv/c.toml");
        }));
        assert!(!none.contains(yes::OPENS), "{none}");
    }
    assert!(!text(&answer()).contains(yes::OPENS));
}

/// A rule that holds everywhere names those projects in which it does not answer, and each new one.
#[test]
fn a_rule_that_holds_everywhere_names_only_where_it_does_not_answer() {
    let item = with(|item| item["projects"][2]["new"] = json!(true));
    let shown = text(&item);
    let (_, rule) = shown.split_once("\nRule 2\n").expect("the rule");
    let (rule, _) = rule.split_once("\n\n").expect("its end");
    let most =
        "for those that follow.\nIt answers nothing in these BEFORE A YES:\n| clients/acme/shop\n";
    assert!(rule.contains(most), "{rule}");
    assert!(!rule.contains("| clients/acme\n"), "{rule}");
    let (_, yes) = shown.split_once("WHAT A YES DOES").expect("the yes");
    assert!(yes.contains("rule 2 answer for you in MORE PLACES than now:\n| after-a-while\nThey are these projects, or folders of them:\n| clients/acme/shop\n"), "{yes}");

    // The first yes, while a file claims one of them.
    let claimed = text(&with(|item| {
        item["confirmed"] = Value::Null;
        for n in 0..3 {
            item["projects"][n]["new"] = json!(true);
            item["rules"][n]["new"] = json!(true);
        }
        item["projects"][2]["claimed_by"] = json!("/srv/c.toml");
    }));
    let left = "but not in these, as each says above:\n| clients/acme/shop\n";
    assert!(claimed.contains(left), "{claimed}");
}

/// A project says of itself that no rule answers in it also where the claim is on one above it.
#[test]
fn a_project_under_a_claimed_one_says_that_no_rule_answers_in_it() {
    let text = text(&with(|item| {
        item["projects"][1]["claimed_by"] = json!("/srv/c.toml");
    }));
    let own = |path: &str| {
        let lead = format!("\n| {path}\n");
        let mut parts = text.split("\n\n");
        parts
            .find(|part| part.starts_with("Project") && part.contains(&lead))
            .expect("the project")
    };
    let none = "No rule answers in it, also after a yes, while a file from elsewhere claims it";
    assert!(own("clients/acme/shop").contains(none), "{text}");
    assert!(own("clients/acme").contains(none), "{text}");
    assert!(!own("clients").contains(none), "{text}");
}

/// A sign of which the daemon alone knows is in sight wherever the path stands, as at a rule that holds
/// none and in the last lines.
#[test]
fn a_sign_that_the_daemon_alone_knows_is_in_sight_at_each_place_of_the_path() {
    let text = text(&with(|item| {
        item["projects"][1]["says"]["path"] = json!("clients/r\u{f4}le");
        item["projects"][1]["hidden_signs"] = json!(true);
        item["projects"][1]["new"] = json!(true);
    }));
    let (above, last) = text.split_once("WHAT A YES DOES").expect("the last lines");
    let (_, rules) = above.split_once("THE RULES").expect("the rules");
    let (rules, _) = rules.split_once("THE PROJECTS").expect("the projects");
    for part in [rules, last] {
        assert!(part.contains("| clients/r\\u{f4}le\n"), "{text}");
    }
    assert!(text.is_ascii(), "{text}");
}

/// A project inside a listed folder that Hive has not read is in no list, so the list says that a rule answers
/// there too: once, before the first project, and before what a yes does.
#[test]
fn the_list_of_the_folders_says_that_a_rule_answers_in_all_that_is_below_them() {
    const BELOW: &str = "\nTHE PROJECTS, in which alone a rule answers\nWhere a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it.\n\nProject";
    let whole = text(&answer());
    let (before, after) = whole.split_once(BELOW).expect("the sentence");
    assert!(!before.contains("\nIts folder:\n"), "{whole}");
    assert!(after.contains("\nIts folder:\n"), "{whole}");
    assert!(after.contains("\nWHAT A YES DOES\n"), "{whole}");
    assert!(
        !after.contains("everything below a listed folder"),
        "{whole}"
    );
    // With no project there is no folder either.
    let none = text(&with(|item| {
        for list in ["projects", "rules", "gone", "gone_projects"] {
            item[list] = json!([]);
        }
    }));
    assert!(!none.contains("a listed folder"), "{none}");
}

/// A file that does not load may deceive with its name as well.
#[test]
fn a_sign_in_the_name_of_a_file_that_does_not_load_is_said() {
    let mut item = answer();
    item["refused"] = json!({"kind": "unread", "files": ["/srv/a\u{202e}b.toml"]});
    let text = text(&item);
    let (_, rest) = text.split_once(SIGNS).expect("the line on signs");
    assert!(rest.contains("\n| /srv/a\\u{202e}b.toml\n"), "{text}");
}

/// The rules where the confirmation names the folder `till` for a project that went and beside one that stays.
fn confirmed_twice(till: &str) -> Value {
    with(|item| {
        let mut was = item["projects"][2]["says"].clone();
        was["others"] =
            json!([{"folder": till, "repository": null, "project": OTHER, "path": "till"}]);
        item["projects"][2]["was"] = was;
        item["projects"][2]["says"]["others"] = json!([]);
        let mut was = projects()[1].clone();
        was["project"] = json!(OTHER);
        was["path"] = json!("clients/till");
        was["folders"] =
            json!([{"node": null, "folder": till, "stands": true, "repository": null}]);
        was["others"] = json!([]);
        item["gone_projects"] = json!([{"was": was, "claimed_by": null, "not_loaded": null}]);
    })
}

/// An entry of `falls`: `folder` leaves the project `clients/till` for `to`.
fn falling(folder: &str, to: Option<&str>) -> Value {
    let to = to.map(|id| json!({"project": id, "path": "clients/acme"}));
    json!({"folder": folder, "from": {"project": OTHER, "path": "clients/till"}, "to": to})
}

/// The daemon says to which project a folder falls. Each stands before the question with the project that it leaves
/// and the one whose rules answer in it then, or with none, and is not said to be of an unknown one as well.
#[test]
fn a_folder_that_falls_stands_with_the_project_that_it_leaves_and_the_one_to_which_it_goes() {
    let till = "/srv/work/acme/till";
    let goes = "\nIt GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again:\n| /srv/work/acme/till\nThey were confirmed with this project, which they leave:\n| clients/till\nThe rules of this project answer in them from then on:\n| clients/acme\n";
    let ends = "\nIt takes these folders out of what was confirmed, and as things stand now no rule answers in them after that:\n| /srv/work/acme/till\nThey were confirmed with this project, which they leave:\n| clients/till\n";
    let said = |falls: Value| {
        let mut item = confirmed_twice(till);
        item["falls"] = falls;
        let shown = read(&item);
        assert!(shown.command.is_ok(), "{:?}", shown.command);
        (text(&item), shown.falls)
    };
    let one = "By a yes what you confirmed of one folder ends";
    let (shown, asked) = said(json!([falling(till, Some(ACME))]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    assert!(last.contains(goes), "{shown}");
    assert!(shown.contains(FALLS_HERE), "{shown}");
    assert!(!shown.contains(yes::FALLS), "{shown}");
    assert!(asked.expect("a count").starts_with(one));

    // One that was confirmed with two projects is opened where one of its two entries goes to a project.
    let (shown, asked) = said(json!([falling(till, None), falling(till, Some(ACME))]));
    assert!(shown.contains(FALLS_HERE), "{shown}");
    assert!(asked.expect("a count").starts_with(one));

    // One that the list names no more, and in which the rules of its own project answer all the same.
    let mut stays = falling(till, Some(ACME));
    stays["to"] = stays["from"].clone();
    let (shown, _) = said(json!([stays]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    assert!(
        last.contains(&format!(
            "\n{}\n| {till}\n{}\n| clients/till\n",
            yes::STAYS,
            yes::JOINS
        )),
        "{shown}"
    );
    assert!(
        !last.contains(yes::GOES) && !last.contains("they are two projects"),
        "{shown}"
    );

    // Folders of one pair of projects stand in one block, whatever stands between them.
    let (shown, asked) = said(json!([
        falling(till, Some(ACME)),
        falling("/srv/a", None),
        falling("/srv/b", Some(ACME)),
    ]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    let both = goes.replace(
        "| /srv/work/acme/till\n",
        "| /srv/work/acme/till\n| /srv/b\n",
    );
    assert!(last.contains(&both), "{shown}");
    assert_eq!(last.matches(yes::GOES).count(), 1, "{shown}");
    assert!(asked.expect("a count").contains("of 3 folders ends"));

    // It stays by the id of the project, also where that has another path by now.
    let mut renamed = falling(till, Some(OTHER));
    renamed["to"]["path"] = json!("clients/renamed");
    let (shown, _) = said(json!([renamed]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    let stays = format!(
        "\n{}\n| {till}\n{}\n| clients/renamed\n",
        yes::STAYS,
        yes::JOINS
    );
    assert!(
        last.contains(&stays) && !last.contains(yes::GOES),
        "{shown}"
    );

    // No rule answers in it then, so nothing is opened by it. It is said all the same.
    let (shown, asked) = said(json!([falling(till, None)]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    assert!(last.contains(ends), "{shown}");
    assert!(
        !shown.contains(FALLS_HERE) && !shown.contains(yes::FALLS),
        "{shown}"
    );
    assert!(!shown.contains(yes::JOINS), "{shown}");
    assert_eq!(asked, None);

    // One of which the daemon says nothing stands as one of an unknown project, beside one that it names, which
    // may be a folder that another project of the list has now.
    let (shown, asked) = said(json!([falling("/srv/work/acme", Some(ACME))]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    assert!(
        last.contains(&goes.replace(till, "/srv/work/acme")),
        "{shown}"
    );
    assert!(
        last.contains(&format!("{}\n| {till}\n", yes::FALLS)),
        "{shown}"
    );
    assert!(
        asked
            .expect("a count")
            .starts_with("By a yes what you confirmed of 2 folders ends")
    );

    // Two projects at one path are told apart, and a sign that a screen does not show is said.
    let mut same = falling("/srv/a\u{202e}b", Some(ACME));
    same["from"]["path"] = json!("clients/acme");
    let (shown, _) = said(json!([same]));
    let (_, last) = shown.split_once("WHAT A YES DOES").expect("the last lines");
    assert!(
        last.contains(&format!(
            "leave the one of the id {OTHER}, and go to the one of the id {ACME}."
        )),
        "{shown}"
    );
    assert!(
        last.contains(&format!(
            "\nIt GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again:\n{SIGNS}\n| /srv/a\\u{{202e}}b\n"
        )),
        "{shown}"
    );
}

#[test]
fn a_folder_that_was_confirmed_twice_is_named_once() {
    let till = "/srv/work/acme/till";
    let item = confirmed_twice(till);
    let shown = text(&item);
    let (_, falls) = shown.split_once(yes::FALLS).expect("the folders");
    let named = falls
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with("| "));
    assert_eq!(named.collect::<Vec<_>>(), [format!("| {till}")], "{shown}");
    let asked = read(&item).falls.expect("a sentence");
    assert!(
        asked.starts_with("By a yes what you confirmed of one folder ends"),
        "{asked}"
    );
}

/// Another branch said another project at the place of one, and its file says the project of its place by now.
/// So that very project answers there after a yes, and it is not said to answer in no folder more.
#[test]
fn a_folder_whose_file_says_the_project_of_its_place_by_now_is_named() {
    let shown = text(&with(|item| {
        item["projects"][2]["was"] = item["projects"][2]["says"].clone();
        item["projects"][2]["says"]["others"] = json!([]);
    }));
    let named = format!("{}\n| /srv/work/till\n", yes::FALLS);
    assert!(shown.contains(&named), "{shown}");
    let calm =
        "no rule begins to answer in a folder that is listed with one now:\n| clients/acme/shop\n";
    assert!(shown.contains(calm), "{shown}");
    assert!(!shown.contains("folder that one has now"), "{shown}");
}

/// No rule brings the project into the list any more, and its own file still stands in its folder. So the
/// folder belongs to no other project, and nothing that is said of it says that it does.
#[test]
fn the_folder_of_a_project_that_leaves_the_list_is_named_with_no_other_project() {
    let item = with(|item| {
        let shop = (item["projects"].as_array_mut().expect("projects")).remove(2);
        item["gone_projects"] =
            json!([{"was": shop["says"], "claimed_by": null, "not_loaded": null}]);
        let rules = item["rules"].as_array_mut().expect("rules");
        let alone = rules.remove(2);
        rules[0]["says"]["holds_in"]["projects"] = json!([ACME]);
        item["gone"] = json!([alone["says"]]);
    });
    let shown = text(&item);
    let was = &item["gone_projects"][0]["was"];
    let own = (was["folders"].as_array().expect("folders").iter())
        .filter(|one| one["node"].is_null())
        .chain(was["others"].as_array().expect("others"));
    let (_, falls) = shown.split_once(yes::FALLS).expect("the folders");
    for folder in own {
        let line = format!("\n| {}\n", folder["folder"].as_str().expect("a path"));
        assert!(falls.contains(&line), "{line} is not in {falls}");
    }
    assert!(shown.contains(FALLS_HERE), "{shown}");
    let asked = read(&item).falls.expect("a sentence");
    for said in [&shown, &asked] {
        assert!(
            !said.contains("project around") && !said.contains("apart"),
            "{said}"
        );
    }
}

/// A folder of another project at the place of one is named with that one, and a yes confirms it there.
#[test]
fn another_project_at_the_place_of_one_is_named_with_it() {
    let text = text(&with(|item| {
        let mut was = item["projects"][2]["says"].clone();
        was["others"] = json!([]);
        item["projects"][2]["was"] = was;
    }));
    let (_, shop) = text
        .split_once("Project, CHANGED since it was confirmed:\n")
        .expect("the project");
    let (now, before) = shop
        .split_once("BEFORE, as it was confirmed:\n")
        .expect("what it was");
    let another = "ANOTHER PROJECT stands at its place in another checkout of its repository. This folder is not one of this project:\n| /srv/work/till\n";
    assert!(
        now.contains(another) && now.contains(OTHER) && now.contains("| clients/acme/till\n"),
        "{now}"
    );
    let (before, yes) = before
        .split_once("WHAT A YES DOES\n")
        .expect("the last lines");
    assert!(!before.contains("ANOTHER PROJECT"), "{before}");
    assert!(
        yes.contains(
            "no rule begins to answer in a folder that is listed with one now:\n| clients/acme/shop\n"
        ),
        "{yes}"
    );
}

/// A character without a form of its own is written as its escape, and a letter of any script stays.
#[test]
fn a_character_that_has_no_form_is_written_as_its_escape() {
    for (text, seen) in [
        ("a\u{e000}b", "a\\u{e000}b"),
        ("a\u{f8ff}", "a\\u{f8ff}"),
        ("\u{100000}b", "\\u{100000}b"),
        ("a\u{378}b", "a\\u{378}b"),
        ("a\u{ffff}b", "a\\u{ffff}b"),
        ("r\u{f4}le", "r\u{f4}le"),
        ("e\u{301}", "e\u{301}"),
        ("\u{43f}\u{440}\u{43e}", "\u{43f}\u{440}\u{43e}"),
        ("\u{754c}", "\u{754c}"),
        ("say \"no\" or 'yes'", "say \"no\" or 'yes'"),
    ] {
        assert_eq!(visible(text), seen, "{}", text.escape_unicode());
    }
}

/// A rule whose file was not read since the start does not pass over that its line is not known.
#[test]
fn a_line_that_is_not_known_is_said_to_be() {
    let text = text(&with(|item| item["rules"][0]["line"] = Value::Null));
    let (first, _) = text.split_once("\nRule 2\n").expect("the first rule");
    assert!(first.contains("At which line is not known"), "{first}");
}

/// A folder that the list holds no more belongs to another project by now, or its file says what the list does
/// not hold. No rule of that project answers there while the confirmation still names the folder, and one may
/// after a yes. So it is named.
#[test]
fn a_folder_that_a_yes_takes_out_of_what_was_confirmed_is_named() {
    let till = "/srv/work/acme/till";
    let folder = json!({"node": null, "folder": till, "stands": true, "repository": null});
    // It stood in a folder of clients/acme, in which rule 1 answers, and no rule held in it.
    let went = |item: &mut Value| {
        let mut was = projects()[1].clone();
        was["project"] = json!(OTHER);
        was["path"] = json!("clients/till");
        was["folders"] = json!([folder]);
        was["others"] = json!([]);
        item["gone_projects"] = json!([{"was": was, "claimed_by": null, "not_loaded": null}]);
    };
    // It stays, and one of its two folders holds its file no more.
    let less = |item: &mut Value| {
        let mut was = item["projects"][2]["says"].clone();
        (was["folders"].as_array_mut().expect("folders")).insert(0, folder.clone());
        item["projects"][2]["was"] = was;
        item["projects"][2]["not_loaded"] = json!(till);
    };
    // Another branch said another project in it, and says the project of its place by now.
    let beside = |item: &mut Value| {
        let mut was = item["projects"][2]["says"].clone();
        was["others"] =
            json!([{"folder": till, "repository": null, "project": OTHER, "path": "till"}]);
        item["projects"][2]["was"] = was;
        item["projects"][2]["says"]["others"] = json!([]);
    };
    let last = format!("{}\n| {till}\n", yes::FALLS);
    for change in [&went as &dyn Fn(&mut Value), &less, &beside] {
        let shown = text(&with(change));
        assert!(shown.contains(&last), "{shown}");
        assert!(shown.contains(FALLS_HERE), "{shown}");
        let asked = read(&with(change)).falls.expect("a sentence");
        assert!(
            asked.starts_with("By a yes what you confirmed of one folder ends, as you read. There a rule may then answer for you what was kept from it until now."),
            "{asked}"
        );
        // It goes to none where another project has it now, where it stands on another node, and where no rule
        // answers after a yes.
        for kept in [
            with(|item| {
                change(item);
                (item["projects"][1]["says"]["folders"]
                    .as_array_mut()
                    .expect("folders"))
                .push(folder.clone());
            }),
            with(|item| {
                change(item);
                item["projects"][0]["claimed_by"] = json!("/srv/c.toml");
            }),
        ] {
            let shown = text(&kept);
            assert!(
                !shown.contains(yes::FALLS) && !shown.contains(FALLS_HERE),
                "{shown}"
            );
            assert_eq!(read(&kept).falls, None);
        }
    }
    let far = text(&with(|item| {
        went(item);
        item["gone_projects"][0]["was"]["folders"][0]["node"] = json!("laptop");
    }));
    assert!(!far.contains(yes::FALLS), "{far}");
    let two = yes::count_of_falls(2).expect("a sentence");
    assert!(
        two.starts_with("By a yes what you confirmed of 2 folders ends, as you read. In at least one of them a rule"),
        "{two}"
    );
}

/// A project whose folder does not stand here is not among those in which a rule is said to answer.
#[test]
fn a_project_without_a_folder_that_stands_is_not_said_to_be_answered() {
    let shown = text(&with(|item| {
        item["projects"][1]["says"]["folders"][0]["stands"] = json!(false);
        item["projects"][2]["new"] = json!(true);
    }));
    let (_, rule) = shown.split_once("\nRule 2\n").expect("the rule");
    let (rule, _) = rule.split_once("\n\n").expect("its end");
    assert!(!rule.contains("that has a folder here"), "{rule}");
}

/// An answer of the snapshot: its name, the answer, and what a yes does to it in figures, where a model
/// says it that knows nothing of the lines.
type Told = (String, Value, Option<Value>);

/// The answers of the snapshot: between them every sentence of the module, but those of a kind that a
/// later revision adds, and every two effects of a yes that meet.
fn told() -> Vec<Told> {
    let lapse = |lapse: Value| {
        with(|item| {
            item["rules"][0]["in_force"] = json!(false);
            item["rules"][0]["lapsed"] = lapse;
        })
    };
    let refused = |refused: Value| {
        let mut item = answer();
        item["refused"] = refused;
        item["declared"] = Value::Null;
        item["projects"] = json!([]);
        item["rules"] = json!([]);
        item
    };
    let first = with(|item| {
        item["confirmed"] = Value::Null;
        for n in 0..3 {
            item["projects"][n]["new"] = json!(true);
            item["rules"][n]["new"] = json!(true);
            item["rules"][n]["in_force"] = json!(n == 2);
        }
        item["rules"][0]["says"]["does"]["also"] = json!([]);
        item["rules"][0]["says"]["does"]["patterns"] = json!([]);
        item["rules"][1]["says"]["does"]["kinds"] = json!([]);
        item["rules"][2]["says"]["does"]["consequences"] = json!([]);
        item["rules"][2]["says"]["holds_in"] = json!({"kind": "everywhere"});
    });
    let changed = with(|item| {
        let mut before = rules()[2].clone();
        before["does"] = json!({"kind": "ask", "classes": [], "patterns": [], "consequences": []});
        before["file"] = json!("/srv/a\u{202e}b/inbox.toml");
        item["rules"][2]["was"] = before;
        item["rules"][1]["moved"] = json!(true);
        item["rules"][1]["was"] = rules()[0].clone();
        item["rules"][1]["in_force"] = json!(false);
        item["rules"][0]["says"]["holds_in"]["projects"] = json!([]);
        item["rules"][0]["says"]["does"]["patterns"] = json!(["rm  -rf ", "r\u{f4}le\u{a0}*"]);
        let mut calls = rules()[2].clone();
        calls["does"]["consequences"] = json!(["publishes", "merges", "deletes"]);
        calls["does"]["patterns"] = json!([]);
        let mut every = calls.clone();
        every["does"]["consequences"] = json!([]);
        item["gone"] = json!([calls, every, rules()[0]]);
        let mut stood = item["projects"][2]["says"].clone();
        stood["path"] = json!("clients/shop");
        item["projects"][2]["was"] = stood;
        item["projects"][2]["not_loaded"] = json!("/srv/work/shop");
        item["projects"][1]["new"] = json!(true);
        item["projects"][1]["claimed_by"] = json!("/srv/work/b/.hive/project.toml");
        let mut went = projects()[1].clone();
        went["project"] = json!(OTHER);
        item["gone_projects"] =
            json!([{"was": went, "claimed_by": "/srv/c.toml", "not_loaded": "/srv/work/acme"}]);
    });
    let signed = with(|item| {
        item["projects"][1]["says"]["path"] = json!("clients/r\u{f4}le");
        item["projects"][1]["hidden_signs"] = json!(true);
        item["projects"][1]["new"] = json!(true);
    });
    let claimed = with(|item| item["projects"][1]["claimed_by"] = json!("/srv/c.toml"));
    // What the page and the terminal have to write alike, though each finds it by its own tables.
    let hostile = with(|item| {
        item["rules"][0]["says"]["does"]["patterns"] = json!([
            "\u{301}a",
            "\u{ff9e}",
            "\u{ff76}\u{ff9e}",
            "a\u{301}\u{301}",
            " \u{301}",
            "\u{1f44b}\u{1f3fd}",
            "a\u{1f3fd}",
            "\u{1f3fd}",
            "\u{1f697}\u{1f3fd}",
            "\u{1f468}\u{200d}\u{1f469}",
            "\u{2764}\u{fe0f}",
            "1\u{fe0f}\u{20e3}",
            "\u{1f1e7}\u{1f1ec}",
            "\u{1161}\u{11a8}",
            "\u{1100}\u{1161}",
            "\u{915}\u{94d}\u{937}\u{93f}",
            "\u{93f}",
            "\u{e33}",
            "\u{202e}\u{301}",
            "\u{e000}\u{301}",
            "\u{378}",
            "\u{ff21}\u{754c}",
            "\u{644}\u{627}",
            "\u{2028}",
            "a\u{85}b",
            "\u{ad}",
            "\u{3000}",
            "\\u{41}",
            "| x",
        ]);
    });
    let mut version = answer();
    version["version"] = json!(SpelledRules::VERSION + 1);
    let mut hash = answer();
    hash["declared"] = json!(format!("sha256:{}", "1".repeat(64)));
    let mut later = answer();
    later["rules"][0]["says"]["until"] = json!("2031-01-01");
    let named = [
        ("as confirmed", answer()),
        ("the first time", first),
        ("changed", changed),
        ("a sign that the daemon alone knows", signed),
        ("a claim on the project above", claimed),
        ("taken out for a while", lapse(json!({"kind": "taken_out"}))),
        ("other words", lapse(json!({"kind": "changed"}))),
        (
            "a project left",
            lapse(json!({"kind": "project_left", "project": OTHER, "path": "clients/old"})),
        ),
        (
            "an asking rule went",
            lapse(json!({"kind": "asking_rule_went", "rule": "careful"})),
        ),
        (
            "stopped",
            with(|item| {
                item["rules"][0]["in_force"] = json!(false);
                item["rules"][2]["in_force"] = json!(false);
                item["rules"][1]["says"]["does"]["kinds"][0] = json!("r\u{f4}le");
                item["rules"][1]["hidden_signs"] = json!(true);
            }),
        ),
        (
            "too long",
            refused(json!({"kind": "too_long", "bytes": 70_000, "file": "/srv/hive/inbox.toml"})),
        ),
        ("not passed", refused(json!({"kind": "not_passed"}))),
        (
            "unread",
            refused(json!({"kind": "unread", "files": ["/srv/a.toml", "/srv/b.toml"]})),
        ),
        ("none", with(|item| item["rules"] = json!([]))),
        ("another version", version),
        ("another hash", hash),
        (
            "a project that the list lacks",
            with(|item| {
                let named = &mut item["rules"][0]["says"]["holds_in"]["projects"];
                named.as_array_mut().expect("projects").push(json!(OTHER));
            }),
        ),
        (
            "a folder with two projects",
            with(|item| {
                item["projects"][2]["says"]["folders"] = projects()[1]["folders"].clone();
            }),
        ),
        (
            "a project twice",
            with(|item| item["projects"][2]["says"]["project"] = json!(ACME)),
        ),
        (
            "projects in another order",
            with(|item| {
                item["projects"]
                    .as_array_mut()
                    .expect("projects")
                    .swap(0, 1)
            }),
        ),
        (
            "a project under none",
            with(|item| item["projects"][2]["says"]["parent"] = Value::Null),
        ),
        (
            "names in another order",
            with(|item| item["rules"][0]["says"]["names"] = json!(["clients/new", "clients/acme"])),
        ),
        ("a folder confirmed twice", confirmed_twice("/srv/till")),
        ("a folder that goes to a project", {
            let mut item = confirmed_twice("/srv/till");
            item["falls"] = json!([falling("/srv/till", Some(ACME))]);
            item
        }),
        ("a folder that goes to none", {
            let mut item = confirmed_twice("/srv/till");
            item["falls"] = json!([falling("/srv/till", None)]);
            item
        }),
        ("folders of two pairs of projects", {
            let mut item = confirmed_twice("/srv/till");
            item["falls"] = json!([
                falling("/srv/till", Some(ACME)),
                falling("/srv/a", None),
                falling("/srv/b", Some(ACME)),
            ]);
            item
        }),
        ("a folder that stays with its project", {
            let mut item = confirmed_twice("/srv/till");
            let mut one = falling("/srv/till", Some(ACME));
            one["to"] = one["from"].clone();
            item["falls"] = json!([one]);
            item
        }),
        ("folders that go within one path", {
            let mut item = confirmed_twice("/srv/till");
            let mut one = falling("/srv/r\u{f4}le\u{202e}", Some(ACME));
            one["from"]["path"] = json!("clients/acme");
            item["falls"] = json!([one, falling("/srv/work/acme", None)]);
            item
        }),
        (
            "projects of a rule in another order",
            with(|item| item["rules"][0]["says"]["holds_in"]["projects"] = json!([SHOP, ACME])),
        ),
        (
            // The units of UTF-16 have the two the other way round.
            "paths in the order of their characters",
            with(|item| {
                for (id, path) in [
                    (OTHER, "\u{ff5e}"),
                    ("019af463-8f9b-700a-8203-040506070809", "\u{1f600}"),
                ] {
                    let mut one = item["projects"][0].clone();
                    one["says"]["project"] = json!(id);
                    one["says"]["path"] = json!(path);
                    one["new"] = json!(true);
                    item["projects"].as_array_mut().expect("projects").push(one);
                }
            }),
        ),
        (
            "folders in another order",
            with(|item| {
                let folders = &mut item["projects"][1]["says"]["folders"];
                folders.as_array_mut().expect("folders").swap(0, 1);
            }),
        ),
        (
            "a project beside itself",
            with(|item| {
                let folder = item["projects"][2]["says"]["folders"][0]["folder"].clone();
                item["projects"][2]["says"]["others"][0]["folder"] = folder;
            }),
        ),
        ("hostile texts", hostile),
        ("a later member", later),
    ];
    let mut told: Vec<Told> = (named.into_iter())
        .map(|(name, item)| (name.to_owned(), item, None))
        .collect();
    for (name, item, yes) in model::shared() {
        told.push((name, item, Some(yes)));
    }
    // Of the drawn answers with several folders each one that brings a sentence that none before it has.
    let sentences = |item: &Value| -> BTreeSet<String> {
        let says = |line| match line {
            Line::Says(words) => Some(words.replace(|one: char| one.is_ascii_digit(), "#")),
            Line::Gap | Line::Words(_) => None,
        };
        read(item).lines.into_iter().filter_map(says).collect()
    };
    let mut said: BTreeSet<String> = told.iter().flat_map(|one| sentences(&one.1)).collect();
    for n in 0..400 {
        let item = drawn::nth(n);
        let more = sentences(&item);
        if !more.is_subset(&said) {
            said.extend(more);
            told.push((format!("drawn {n}"), item, None));
        }
    }
    told
}

/// The snapshot, which the tests of the web UI read as well (`ui/tests/actions/rules.test.ts`).
const TOLD: &str = "../../ui/tests/actions/rules.json";

/// `value` on one line, in ASCII alone, so that no sign of it hides in the file.
fn ascii(value: &Value) -> String {
    let mut line = String::new();
    for character in value.to_string().chars() {
        if character.is_ascii() {
            line.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                line.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    line
}

/// What the module says of each answer is what the snapshot holds: the page and the terminal say the
/// same. `HIVE_SNAPSHOT=write` writes it again.
#[test]
fn the_lines_are_those_that_the_web_ui_says() {
    let told: Vec<String> = (told().into_iter())
        .map(|(name, item, yes)| {
            let shown = read(&item);
            let lines: Vec<String> = (shown.lines.into_iter())
                .map(|line| match line {
                    Line::Gap => Value::Null,
                    Line::Says(words) => json!({"says": words}),
                    Line::Words(words) => json!({"words": words}),
                })
                .map(|line| ascii(&line))
                .collect();
            let why = shown.command.err().map(Unsent::sentence);
            format!(
                "{{\"name\":{},\"why\":{},\"yes\":{},\n\"item\":{},\n\"lines\":[\n{}\n]}}",
                ascii(&json!(name)),
                ascii(&json!(why)),
                ascii(&json!(yes)),
                ascii(&item),
                lines.join(",\n")
            )
        })
        .collect();
    let drawn = format!("[\n{}\n]\n", told.join(",\n"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(TOLD);
    if std::env::var("HIVE_SNAPSHOT").as_deref() == Ok("write") {
        std::fs::write(&path, drawn).expect("the snapshot is written");
        return;
    }
    let held = std::fs::read_to_string(&path).expect("the snapshot is there");
    assert_eq!(
        drawn,
        held.replace("\r\n", "\n"),
        "HIVE_SNAPSHOT=write writes it again"
    );
}
