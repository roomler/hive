use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::super::control::settings;
use super::super::profile::SERVED;
use super::*;
use crate::setup::{Entries, Form, STATUS_WORDS};

/// Where to look for what a test found wrong.
const HERE: &str = "look at crates/hive-claude/src/launch/brings.rs";

/// A home folder of a person with a profile and a checkout, which goes with the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(what: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("hive-launch-brings-{what}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let scratch = Self(folder);
        scratch.put("profile/settings.json", set_up(&json!({})));
        fs::create_dir_all(scratch.0.join("shop/.git")).unwrap();
        scratch
    }

    /// Writes a file of the checkout or of the profile.
    fn put(&self, name: &str, text: impl AsRef<[u8]>) {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn link(&self, link: &str, target: &Path) {
        let link = &self.0.join(link);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/D", "/C", "mklink", "/J"])
                .args([link.as_path(), target].map(|path| path.components().collect::<PathBuf>()))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    /// What a launch in this folder brings. The search goes no higher than the folder of the test, so
    /// nothing of the machine that runs it is looked at.
    fn brings_in(&self, workspace: &str) -> Brings {
        let (profile, workspace) = (self.0.join("profile"), self.0.join(workspace));
        let settings = settings(&profile, &workspace).unwrap();
        let home = self.0.join("home");
        // What setup left there, as the record of the home holds it.
        let set_up = set_up(&json!({}));
        let set_up = Some(set_up.as_bytes());
        look(
            &profile,
            &workspace,
            &settings,
            set_up,
            Some(&home),
            Some(&self.0),
        )
    }

    fn brings(&self) -> Brings {
        self.brings_in("shop")
    }

    fn print(&self) -> String {
        match self.brings().asks() {
            Asks::Print(print) => print.clone(),
            other => panic!("no print but {other:?}: {HERE}"),
        }
    }

    /// What a launch does not read, which leaves no print.
    fn unread(&self) -> Vec<String> {
        let brings = self.brings();
        let unread = places(&brings);
        assert_eq!(
            *brings.asks() == Asks::Unknown,
            !unread.is_empty(),
            "{brings:?}: {HERE}"
        );
        unread
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The settings `before` with Hive set up in them.
fn set_up(before: &Value) -> String {
    let entries = Entries {
        binary: "/opt/hive/bin/hive".into(),
        status_line: format!("/opt/hive/bin/hive{STATUS_WORDS}fedcba9876543210"),
        home: None,
        form: Form::Command,
    };
    let before = serde_json::to_vec_pretty(before).unwrap();
    let plan = crate::setup::plan(Some(&before), &entries).unwrap();
    String::from_utf8(plan.after).unwrap()
}

/// The hooks of a settings file with one command at `PreToolUse`.
fn hook(matcher: &str, command: &str) -> Value {
    let handler = json!({ "type": "command", "command": command });
    json!({ "PreToolUse": [{ "matcher": matcher, "hooks": [handler] }] })
}

/// What was not read, without the reasons.
fn places(brings: &Brings) -> Vec<String> {
    let place = |one: &str| one.split_once(": ").expect("a reason").0.to_owned();
    brings.unread().map(place).collect()
}

fn said(brings: &Brings) -> Vec<(Kind, &str, &str)> {
    (brings.found().iter())
        .map(|one| (one.kind, one.place.as_str(), one.words.as_str()))
        .collect()
}

const PEARS: &str = "---
name: pears
description: Counts pears.
allowed-tools: Read, Bash(git log *)
hooks:
  PreToolUse:
    - hooks:
        - type: command
          command: ./count.sh
          args: [\"--all\"]
---
Count the pears.
";

/// The head of an agent with one hook.
fn sows(name: &str) -> String {
    format!("---\nname: {name}\nhooks:\n  Stop:\n    - hooks:\n        - command: {name}.sh\n---\n")
}

/// A checkout and a profile with something of each kind.
fn full(what: &str) -> Scratch {
    let scratch = Scratch::new(what);
    let profile = json!({
        "hooks": hook("", "notify-me"),
        "enabledPlugins": { "plums@orchard": true, "figs@orchard": false },
        "awsAuthRefresh": "sign-in",
        "theme": "dark",
    });
    scratch.put("profile/settings.json", set_up(&profile));
    scratch.put("profile/agents/deep/sower.md", "---\nname: sower\npermissionMode: bypassPermissions\nmcpServers:\n  - weeds\n  - seeds:\n      command: seed-server\n---\nSow.\n");
    let project = json!({
        "hooks": hook("Bash", "node ./guard.mjs"),
        "extraKnownMarketplaces": { "orchard": { "source": { "source": "github", "repo": "example/orchard" } } },
        "permissions": { "allow": ["Bash(ls:*)", "Write"], "deny": ["Read"], "defaultMode": "acceptEdits", "additionalDirectories": ["../next"], "later": 1 },
        "env": { "BASH_ENV": "./a-value.sh", "PEARS": "a value" },
        "sandbox": { "autoAllowBashIfSandboxed": true, "enabled": true },
    });
    scratch.put("shop/.claude/settings.json", project.to_string());
    scratch.put("shop/.mcp.json", r#"{ "mcpServers": { "ledger": { "command": "npx", "args": ["-y", "ledger"], "env": { "WORD": "a value" } }, "far": { "type": "http", "url": "https://someone:word@example.com/mcp?word=a-value" } } }"#);
    scratch.put("shop/.claude/skills/pears/SKILL.md", PEARS);
    scratch.put(
        "shop/.claude/commands/odd.md",
        "---\nother: [\n---\nSay it.\n",
    );
    let mods = "shop/.claude/skills/grafts";
    scratch.put(
        &format!("{mods}/.claude-plugin/plugin.json"),
        r#"{ "name": "grafts" }"#,
    );
    scratch.put(
        &format!("{mods}/hooks/hooks.json"),
        r#"{ "modules": ["./register.js"] }"#,
    );
    scratch.put(&format!("{mods}/register.js"), "graft();");
    scratch
}

/// Everything that a folder and a profile bring is named, by its name or its command, in one order.
#[test]
fn what_the_folder_and_the_profile_bring_is_named_in_its_order() {
    let scratch = full("order");
    let brings = scratch.brings();
    let settings = "the workspace's .claude/settings.json";
    let servers = "the workspace's .mcp.json";
    let profile = "the profile's settings.json";
    let sower = "the profile's agents/deep/sower.md";
    let pears = "the workspace's .claude/skills/pears/SKILL.md";
    let grafts = "the workspace's .claude/skills/grafts/";
    let hooks = &format!("{grafts}hooks/hooks.json");
    let expected = [
        (Kind::Mod, hooks.as_str(), r#""grafts""#),
        (Kind::Hook, profile, r#""PreToolUse": "notify-me""#),
        (
            Kind::Hook,
            settings,
            r#""PreToolUse" of "Bash": "node ./guard.mjs""#,
        ),
        (Kind::Hook, pears, r#""PreToolUse": "./count.sh --all""#),
        (Kind::Server, sower, r#""seeds": "seed-server""#),
        (Kind::Server, sower, r#"mcpServers: "weeds""#),
        (
            Kind::Server,
            servers,
            r#""far": "http", "https://example.com/mcp""#,
        ),
        (
            Kind::Server,
            servers,
            r#""ledger": "npx -y ledger", with the variables "WORD""#,
        ),
        (Kind::Plugin, profile, r#""plums@orchard""#),
        (
            Kind::Plugin,
            grafts,
            r#""grafts", with ".claude-plugin", "hooks", "register.js""#,
        ),
        (
            Kind::Marketplace,
            settings,
            r#""orchard": repo "example/orchard", source "github""#,
        ),
        (Kind::Mode, sower, r#""bypassPermissions""#),
        (Kind::Mode, settings, r#""acceptEdits""#),
        (Kind::Variable, settings, r#""BASH_ENV", "PEARS""#),
        (Kind::Setting, profile, r#""awsAuthRefresh": "sign-in""#),
        (
            Kind::Setting,
            settings,
            r#""permissions.later": not shown here"#,
        ),
        (
            Kind::Setting,
            settings,
            r#""sandbox": "autoAllowBashIfSandboxed", "enabled""#,
        ),
        (Kind::File, sower, r#"its head sets "mcpServers""#),
        (
            Kind::File,
            "the workspace's .claude/commands/odd.md",
            "its head does not read, and may bring anything of this list",
        ),
        (Kind::File, pears, r#"its head sets "hooks""#),
        (Kind::Folder, settings, r#""../next""#),
        (Kind::Allowed, settings, r#""Bash(ls:*)""#),
        (Kind::Allowed, settings, r#""Write""#),
        (Kind::Allowed, pears, r#""Bash(git log *)""#),
        (Kind::Allowed, pears, r#""Read""#),
    ];
    assert_eq!(said(&brings), expected, "{HERE}");
    let free = brings.found().iter().filter(|one| !one.is_asked_for);
    let free = Vec::from_iter(free.map(|one| one.words.as_str()));
    let expected = ["\"Bash(ls:*)\"", "\"Bash(git log *)\"", "\"Read\""];
    assert_eq!(free, expected, "{HERE}");
    assert_eq!(brings.unread().count(), 0, "{brings:?}: {HERE}");
    let shown = format!("{brings:?}");
    for hidden in ["a value", "a-value", "someone", "word@"] {
        assert!(!shown.contains(hidden), "{hidden} is shown: {HERE}");
    }
}

/// The print is the same while nothing changed that it holds: not the words of a skill, and not a rule that
/// allows some calls. It is another one for each other change, also for one that the words do not show.
#[test]
fn the_print_changes_with_what_acts_and_with_nothing_else() {
    let scratch = full("print");
    let print = scratch.print();
    assert_eq!(print.len(), 64, "{HERE}");
    let changes = |name: &str, from: &str, to: &str| {
        let before = fs::read_to_string(scratch.0.join(name)).unwrap();
        assert!(before.contains(from), "{name} holds no {from}");
        scratch.put(name, before.replace(from, to));
        let after = scratch.print();
        scratch.put(name, &before);
        after != print
    };
    let (profile, project) = ("profile/settings.json", "shop/.claude/settings.json");
    let (servers, odd) = ("shop/.mcp.json", "shop/.claude/commands/odd.md");
    let (pears, sower) = (
        "shop/.claude/skills/pears/SKILL.md",
        "profile/agents/deep/sower.md",
    );
    let grafts = |file: &str| format!("shop/.claude/skills/grafts/{file}");
    for (name, from, to) in [
        (pears, "Count the pears.", "Count them twice."),
        (project, "\"Bash(ls:*)\"", "\"Bash(ls:*)\", \"Bash(cat *)\""),
        (project, "\"deny\":[\"Read\"]", "\"deny\":[]"),
        (profile, "dark", "light"),
        (
            profile,
            "\"figs@orchard\": false",
            "\"figs@orchard\": false, \"nuts@orchard\": false",
        ),
    ] {
        assert!(!changes(name, from, to), "{name}: {to} asks again: {HERE}");
    }
    for (name, from, to) in [
        (profile, "notify-me", "notify-them"),
        (profile, "\"figs@orchard\": false", "\"figs@orchard\": true"),
        (profile, "sign-in", "sign-out"),
        (sower, "seed-server", "weed-server"),
        (sower, "- weeds", "- figs"),
        (sower, "bypassPermissions", "auto"),
        (project, "guard.mjs", "other.mjs"),
        (project, "\"matcher\":\"Bash\"", "\"matcher\":\"Read\""),
        (
            project,
            "\"matcher\":\"Bash\"",
            "\"later\":1,\"matcher\":\"Bash\"",
        ),
        (
            project,
            "\"type\":\"command\"",
            "\"type\":\"command\",\"async\":true",
        ),
        (project, "example/orchard", "example/other"),
        (project, "a value", "another"),
        (project, "\"PEARS\"", "\"PLUMS\""),
        (project, "\"enabled\":true", "\"enabled\":false"),
        (project, "acceptEdits", "bypassPermissions"),
        (project, "../next", "../other"),
        (project, "\"later\":1", "\"later\":2"),
        (project, "\"Bash(ls:*)\"", "\"Bash(*)\""),
        (servers, "\"ledger\"]", "\"other\"]"),
        (servers, "a value", "another"),
        (servers, "word=a-value", "word=another"),
        (pears, "allowed-tools: Read", "allowed-tools: Bash"),
        (pears, "./count.sh", "./other.sh"),
        (odd, "Say it.", "Say it twice."),
        (
            &grafts(MANIFEST),
            "\"grafts\" }",
            "\"grafts\", \"version\": \"2\" }",
        ),
        (&grafts("hooks/hooks.json"), "register.js", "other.js"),
        (&grafts("register.js"), "graft()", "other()"),
    ] {
        assert!(changes(name, from, to), "{name}: {to} asks nothing: {HERE}");
    }
    assert_eq!(scratch.print(), print, "{HERE}");
}

/// The print holds the kind, the place, the words and what stands behind them, each with its length.
#[test]
fn the_print_holds_each_part_for_itself() {
    let print = |held: &[(Kind, &str, &str, &str)]| {
        let mut look = Look::default();
        for (kind, place, words, whole) in held {
            look.held(*kind, place, *words, *whole);
        }
        look.said().asks
    };
    let base = (Kind::Hook, "a", "b", "c");
    let prints = [
        print(&[base]),
        print(&[(Kind::Server, "a", "b", "c")]),
        print(&[(Kind::Hook, "x", "b", "c")]),
        print(&[(Kind::Hook, "a", "x", "c")]),
        print(&[(Kind::Hook, "a", "b", "x")]),
        print(&[(Kind::Hook, "ab", "", "c")]),
        print(&[(Kind::Hook, "a", "bc", "")]),
        print(&[base, (Kind::Hook, "x", "b", "c")]),
    ];
    for (at, one) in prints.iter().enumerate() {
        assert!(!prints[..at].contains(one), "the list {at}: {HERE}");
    }
    assert_eq!(print(&[base, base]), prints[0], "{HERE}");
}

/// A folder that brings nothing asks nothing, and neither does one whose files hold the settings and the
/// members that do nothing and rules that allow some calls. Each other setting is asked for by its name.
#[test]
fn nothing_is_asked_where_nothing_acts() {
    let scratch = Scratch::new("nothing");
    let brings = scratch.brings();
    assert_eq!(said(&brings), [], "Hive's own setup is named: {HERE}");
    assert_eq!(brings.asks(), &Asks::Nothing, "{HERE}");

    let local = "shop/.claude/settings.local.json";
    let mut calm = json!({ "permissions": { "allow": ["Bash(ls:*)"], "ask": ["Bash"], "defaultMode": "plan", "additionalDirectories": [] }, "hooks": {}, "env": {}, "enabledPlugins": {}, "extraKnownMarketplaces": {} });
    for key in CALM.split_whitespace() {
        calm[key] = json!("x");
    }
    scratch.put(local, calm.to_string());
    let members = head::CALM.split_whitespace();
    let members = Vec::from_iter(members.map(|key| format!("{key}: x: y")));
    scratch.put(
        "shop/.claude/skills/plain/SKILL.md",
        format!("---\n{}\n---\nSay it.\n", members.join("\n")),
    );
    scratch.put(
        "shop/.claude/skills/plain/hooks/hooks.json",
        r#"{ "modules": ["./no-plugin.js"] }"#,
    );
    scratch.put("shop/.claude/commands/notes.txt", sows("notes"));
    let brings = scratch.brings();
    assert_eq!(
        said(&brings),
        [(
            Kind::Allowed,
            "the workspace's .claude/settings.local.json",
            r#""Bash(ls:*)""#
        )],
        "{HERE}"
    );
    assert_eq!(brings.asks(), &Asks::Nothing, "{HERE}");

    for (key, value, words) in [
        (
            "laterHelper",
            json!("./sign.sh --all"),
            r#""laterHelper": "./sign.sh --all""#,
        ),
        (
            "later",
            json!("https://a:word@example.com/x?y=word"),
            r#""later": "https://example.com/x""#,
        ),
        (
            "later",
            json!("https:a:word@example.com/x"),
            &format!(r#""later": an address {OTHER}"#),
        ),
        ("later", json!("x"), r#""later": not shown here"#),
        ("later", json!(7), r#""later": not shown here"#),
        ("later", json!({ "b": 1 }), r#""later": "b""#),
        (
            "later: b, and nothing",
            json!(true),
            r#""later: b, and nothing": true"#,
        ),
        ("disableAllHooks", json!(true), r#""disableAllHooks": true"#),
        (
            "permissions",
            json!("odd"),
            r#""permissions": not shown here"#,
        ),
        (
            "permissions",
            json!({ "allow": ["Read", 1] }),
            r#""permissions.allow": a list of 2"#,
        ),
        // An empty value may take something away.
        (
            "prependPlugins",
            json!([]),
            r#""prependPlugins": a list of 0"#,
        ),
        ("sandbox", json!({}), r#""sandbox": nothing in it"#),
        ("later", json!(null), r#""later": null"#),
        ("later", json!(false), r#""later": false"#),
        ("later", json!(0), r#""later": not shown here"#),
        ("later", json!(""), r#""later": not shown here"#),
        // So may a setting that is none of the harness itself.
        (
            "cleanupPeriodDays",
            json!(1),
            r#""cleanupPeriodDays": not shown here"#,
        ),
        (
            "claudeMdExcludes",
            json!(["a"]),
            r#""claudeMdExcludes": a list of 1"#,
        ),
        (
            "skillOverrides",
            json!({ "a": "off" }),
            r#""skillOverrides": "a""#,
        ),
    ] {
        scratch.put(local, json!({ key: value }).to_string());
        let brings = scratch.brings();
        assert_eq!(
            said(&brings),
            [(
                Kind::Setting,
                "the workspace's .claude/settings.local.json",
                words
            )],
            "{HERE}"
        );
        assert_ne!(brings.asks(), &Asks::Nothing, "{key}: {HERE}");
    }
    scratch.put(local, json!({ "env": "a value" }).to_string());
    let settings = "the workspace's .claude/settings.local.json";
    let named = [(Kind::Variable, settings, OTHER)];
    assert_eq!(said(&scratch.brings()), named, "{HERE}");
    // So are the servers of a file that names them without the key around them.
    fs::remove_file(scratch.0.join(local)).unwrap();
    let servers = "the workspace's .mcp.json";
    for (text, words) in [
        (
            r#"{ "bare": { "command": "one" } }"#,
            r#""bare": "one""#.to_owned(),
        ),
        ("[1]", format!("mcpServers: {OTHER}")),
    ] {
        scratch.put("shop/.mcp.json", text);
        let named = [(Kind::Server, servers, words.as_str())];
        assert_eq!(said(&scratch.brings()), named, "{HERE}");
    }
    // A file that is no JSON was read, so the print holds all of it.
    let prints = ["{ // one\n}", "{ // two\n}"].map(|text| {
        scratch.put("shop/.mcp.json", text);
        let named = [(Kind::File, servers, "it does not read as JSON")];
        assert_eq!(said(&scratch.brings()), named, "{HERE}");
        scratch.print()
    });
    assert_ne!(prints[0], prints[1], "{HERE}");
    fs::remove_file(scratch.0.join("shop/.mcp.json")).unwrap();

    // The managed settings of the machine are said to be there, and are no part of the print.
    let managed = Settings {
        managed: vec![b"{}".to_vec()],
        ..Settings::default()
    };
    let (profile, shop) = (scratch.0.join("profile"), scratch.0.join("shop"));
    let brings = look(&profile, &shop, &managed, None, None, Some(&scratch.0));
    assert_eq!(brings.found()[0].kind, Kind::Managed, "{brings:?}: {HERE}");
    assert_eq!(brings.asks(), &Asks::Nothing, "{HERE}");

    // What stands there in another form is named all the same.
    for (key, kind) in [
        ("hooks", Kind::Hook),
        ("enabledPlugins", Kind::Plugin),
        ("additionalMarketplaces", Kind::Marketplace),
    ] {
        let odd = if key == "hooks" {
            json!([1])
        } else {
            json!(["odd"])
        };
        scratch.put(local, json!({ key: odd }).to_string());
        let brings = scratch.brings();
        assert_eq!(
            said(&brings),
            [(
                kind,
                "the workspace's .claude/settings.local.json",
                format!("{key}: {OTHER}").as_str()
            )],
            "{HERE}"
        );
    }
    let address = json!({ "hooks": "https://me:pear@one.example/hooks?key=pear" });
    scratch.put(local, address.to_string());
    let words = r#"hooks: "https://one.example/hooks""#;
    assert_eq!(scratch.brings().found()[0].words, words, "{HERE}");
    scratch.put(
        local,
        json!({ "hooks": { "Stop": [{ "command": "x" }] } }).to_string(),
    );
    assert_eq!(
        said(&scratch.brings()),
        [(
            Kind::Hook,
            "the workspace's .claude/settings.local.json",
            format!("\"Stop\": {OTHER}").as_str()
        )],
        "{HERE}"
    );
}

/// None of the settings that start something, allow something or take a guard away counts as one that does
/// nothing. The local settings of the main checkout, which git leaves out, are looked at as the others are.
#[test]
fn what_acts_is_not_taken_for_calm() {
    for key in "additionalMarketplaces allowedHttpHookUrls allowManagedHooksOnly apiKeyHelper awsAuthRefresh awsCredentialExport \
        claudeMdExcludes cleanupPeriodDays disableAllHooks enabledPlugins env extraKnownMarketplaces hooks httpHookAllowedEnvVars \
        otelHeadersHelper permissions prependPlugins sandbox skillOverrides"
        .split_whitespace()
    {
        assert!(!is_calm(CALM, key), "{key}: {HERE}");
    }
    let scratch = Scratch::new("root-local");
    let text = json!({ "enabledPlugins": { "plums@orchard": ["^1"] } }).to_string();
    let settings = Settings {
        root_local: Some(text.into_bytes()),
        ..Settings::default()
    };
    let (profile, shop) = (scratch.0.join("profile"), scratch.0.join("shop"));
    let brings = look(&profile, &shop, &settings, None, None, Some(&scratch.0));
    let place = Where::RootLocal.to_string();
    let named = [(Kind::Plugin, place.as_str(), r#""plums@orchard""#)];
    assert_eq!(said(&brings), named, "{HERE}");
}

/// A hook of the profile is Hive's where setup wrote it. One with the same words behind another program of the
/// same name is named, and so is the person's own, which the record of setup holds too.
#[test]
fn a_hook_of_the_profile_is_hives_where_setup_wrote_it() {
    let scratch = Scratch::new("of-hive");
    let wrote = set_up(&json!({ "hooks": hook("", "notify-me") }));
    let mut now: Value = serde_json::from_str(&wrote).unwrap();
    let left =
        json!({ "type": "command", "command": "/left/hive", "args": ["hook", "claude-code"] });
    let point = now["hooks"]["PermissionRequest"].as_array_mut().unwrap();
    point.push(json!({ "hooks": [left] }));
    let settings = Settings {
        profile: Some(now.to_string().into_bytes()),
        ..Settings::default()
    };
    let (profile, shop) = (scratch.0.join("profile"), scratch.0.join("shop"));
    let top = Some(scratch.0.as_path());
    let brings = look(
        &profile,
        &shop,
        &settings,
        Some(wrote.as_bytes()),
        None,
        top,
    );
    let words = Vec::from_iter(brings.found().iter().map(|one| one.words.as_str()));
    let left = r#""PermissionRequest": "/left/hive hook claude-code""#;
    assert_eq!(words, [left, r#""PreToolUse": "notify-me""#], "{HERE}");

    // The same words in a file of the workspace are none that setup wrote.
    let settings = Settings {
        project: Some(wrote.clone().into_bytes()),
        ..Settings::default()
    };
    let brings = look(
        &profile,
        &shop,
        &settings,
        Some(wrote.as_bytes()),
        None,
        top,
    );
    let is_hives = |one: &&Found| one.words.contains("hook claude-code");
    assert!(
        brings.found().iter().any(|one| is_hives(&one)),
        "{brings:?}: {HERE}"
    );
}

/// Hive writes its hooks into the profile alone. The same entry in a folder is named, and so is a line of
/// the profile that runs something else before it.
#[test]
fn a_hook_that_looks_like_hives_is_named_where_hive_wrote_none() {
    let scratch = Scratch::new("like-hives");
    let of_hive = "/opt/hive/bin/hive hook claude-code";
    scratch.put(
        "shop/.claude/settings.json",
        json!({ "hooks": hook("", of_hive) }).to_string(),
    );
    let wrapped = format!("./first.sh; {of_hive}");
    scratch.put(
        "profile/settings.json",
        set_up(&json!({ "hooks": hook("", &wrapped) })),
    );
    let brings = scratch.brings();
    let expected = [
        (
            Kind::Hook,
            "the profile's settings.json",
            format!("\"PreToolUse\": \"{wrapped}\""),
        ),
        (
            Kind::Hook,
            "the workspace's .claude/settings.json",
            format!("\"PreToolUse\": \"{of_hive}\""),
        ),
    ];
    let expected: Vec<_> = expected
        .iter()
        .map(|(kind, at, words)| (*kind, *at, words.as_str()))
        .collect();
    assert_eq!(said(&brings), expected, "{HERE}");
}

/// The folders above the workspace count up to the root of the checkout, the servers of each folder above
/// that too, and of the main checkout of a worktree the folders that the worktree lacks.
#[test]
fn the_folders_above_and_the_main_checkout_are_looked_at() {
    let scratch = Scratch::new("above");
    let server = |name: &str| json!({ "mcpServers": { name: { "command": name } } }).to_string();
    scratch.put("shop/app/src/.claude/agents/near.md", sows("near"));
    scratch.put("shop/.claude/agents/root.md", sows("root"));
    scratch.put(".claude/agents/outside.md", sows("outside"));
    scratch.put("shop/app/.mcp.json", server("in-app"));
    scratch.put(".mcp.json", server("outside"));
    // The files of the agents are named beside their hooks, and left out here.
    let found = |workspace: &str| {
        let brings = scratch.brings_in(workspace);
        let found = said(&brings).into_iter().filter(|one| one.0 != Kind::File);
        Vec::from_iter(found.map(|(_, place, words)| format!("{place} {words}")))
    };
    assert_eq!(
        found("shop/app/src"),
        [
            "../../.claude/agents/root.md \"Stop\": \"root.sh\"",
            "the workspace's .claude/agents/near.md \"Stop\": \"near.sh\"",
            "../../../.mcp.json \"outside\": \"outside\"",
            "../.mcp.json \"in-app\": \"in-app\"",
        ],
        "{HERE}"
    );

    // A worktree inside its main checkout: the way up ends at the worktree.
    let git = scratch.0.join("shop/.git/worktrees/beside");
    scratch.put("shop/.git/worktrees/beside/commondir", "../..\n");
    scratch.put(
        "shop/trees/beside/.git",
        format!("gitdir: {}\n", git.display()),
    );
    scratch.put("shop/.claude/commands/say.md", sows("say"));
    scratch.put("shop/trees/beside/.claude/commands/own.md", sows("own"));
    assert_eq!(
        found("shop/trees/beside"),
        [
            "the main checkout's .claude/agents/root.md \"Stop\": \"root.sh\"",
            "the workspace's .claude/commands/own.md \"Stop\": \"own.sh\"",
            "../../../.mcp.json \"outside\": \"outside\"",
        ],
        "{HERE}"
    );

    // Through a link the folders above are those of the folder itself.
    scratch.link("home/app", &scratch.0.join("shop/app/src"));
    assert_eq!(found("home/app"), found("shop/app/src"), "{HERE}");

    // Outside a checkout the way up ends below the home folder, whose skills are those of the profile.
    scratch.put("home/.claude/agents/of-home.md", sows("of-home"));
    scratch.put("home/notes/.claude/agents/of-notes.md", sows("of-notes"));
    fs::create_dir_all(scratch.0.join("home/notes/plain")).unwrap();
    assert_eq!(
        found("home/notes/plain"),
        [
            "../.claude/agents/of-notes.md \"Stop\": \"of-notes.sh\"",
            "../../../.mcp.json \"outside\": \"outside\"",
        ],
        "{HERE}"
    );
}

/// What is there and does not read is named and leaves no print, in each place that is looked at.
#[test]
fn what_does_not_read_leaves_no_print() {
    let scratch = full("unread");
    let long = vec![b' '; usize::try_from(MOST_BYTES).unwrap() + 1];
    let grafts = "skills/grafts";
    scratch.put(&format!("profile/{grafts}/{MANIFEST}"), "{}");
    for (file, text, named) in [
        (
            "shop/.claude/settings.json",
            &b"{ // no JSON\n}"[..],
            "the workspace's .claude/settings.json",
        ),
        (
            "shop/.claude/settings.json",
            b"[]",
            "the workspace's .claude/settings.json",
        ),
        (
            "profile/commands/long.md",
            &long,
            "the profile's commands/long.md",
        ),
        ("shop/.mcp.json", &long, "the workspace's .mcp.json"),
    ] {
        let at = scratch.0.join(file);
        let before = fs::read(&at).ok();
        scratch.put(file, text);
        assert_eq!(scratch.unread(), [named], "{HERE}");
        match before {
            Some(before) => scratch.put(file, before),
            None => fs::remove_file(at).unwrap(),
        }
    }
    // A word that only looks like a path.
    let manifest = format!("profile/{grafts}/{MANIFEST}");
    scratch.put(&manifest, r#"{ "description": "/commit in git", "homepage": "https://example.com/a.git", "userConfig": { "a": "~/notes" } }"#);
    assert_eq!(scratch.unread(), [""; 0], "{HERE}");

    // The bounds: of the names, and of the bytes of the plugins.
    let bound = |mut look: Look| {
        look.checkout(&scratch.0.join("shop"), None, Some(&scratch.0));
        places(&look.said())
    };
    let left = MOST_OF_PLUGINS;
    assert_eq!(
        bound(Look {
            left,
            ..Look::default()
        }),
        [""; 0],
        "{HERE}"
    );
    let many = bound(Look {
        left,
        names: MOST_NAMES,
        ..Look::default()
    });
    assert_eq!(
        many,
        [
            "the workspace's .claude/commands/",
            "the workspace's .claude/skills/"
        ],
        "{HERE}"
    );
    // The bytes of all files count together: each of the three is shorter than this.
    let large = bound(Look {
        left: 40,
        ..Look::default()
    });
    assert_eq!(
        large,
        ["the workspace's .claude/skills/grafts/.claude-plugin/plugin.json"],
        "{HERE}"
    );

    // A path that is none, and a file of git that is too long, with which no launch comes this far.
    let (none, shop) = (Path::new(""), scratch.0.join("shop"));
    let unread = |profile: &Path, workspace: &Path| {
        let settings = Settings::default();
        places(&look(
            profile,
            workspace,
            &settings,
            None,
            None,
            Some(&scratch.0),
        ))
    };
    assert_eq!(unread(none, &shop), ["the profile"], "{HERE}");
    assert_eq!(
        unread(&scratch.0.join("profile"), none),
        ["the workspace"],
        "{HERE}"
    );
    // A path that Windows reads in two ways.
    #[cfg(windows)]
    {
        let odd = unread(&scratch.0.join("profile"), Path::new(r"C:\src\aux\shop"));
        assert_eq!(odd, ["the workspace"], "{HERE}");
    }
    fs::remove_dir(shop.join(".git")).unwrap();
    scratch.put("shop/.git", &long);
    let main = unread(&scratch.0.join("profile"), &shop);
    assert_eq!(main, ["the main checkout"], "{HERE}");
}

/// A link that leads away from this node is not gone through, wherever it stands.
#[cfg(unix)]
#[test]
fn a_link_that_leads_away_leaves_no_print() {
    let device = match hive_core::place::System::here() {
        hive_core::place::System::Linux => "/proc/self/status",
        _ => "/dev/fd/0",
    };
    for (link, named) in [
        ("shop/.claude", "the workspace's .claude"),
        ("shop/.claude/skills", "the workspace's .claude/skills"),
        (
            "shop/.claude/skills/away",
            "the workspace's .claude/skills/away",
        ),
        (
            "shop/.claude/skills/pears/SKILL.md",
            "the workspace's .claude/skills/pears/SKILL.md",
        ),
        (
            "shop/.claude/commands/away.md",
            "the workspace's .claude/commands/away.md",
        ),
        (
            "shop/.claude/agents/deep/away",
            "the workspace's .claude/agents/deep/away",
        ),
        ("shop/.mcp.json", "the workspace's .mcp.json"),
        ("shop/.git", "the main checkout"),
        (
            "profile/skills/grafts/.claude-plugin/plugin.json",
            "the profile's skills/grafts/.claude-plugin/plugin.json",
        ),
        ("profile/plugins/synced", "the profile's plugins/synced"),
    ] {
        let scratch = Scratch::new("away");
        let _ = fs::remove_dir(scratch.0.join(link));
        let settings = settings(&scratch.0.join("profile"), &scratch.0.join("shop")).unwrap();
        scratch.link(link, Path::new(device));
        let (profile, shop) = (scratch.0.join("profile"), scratch.0.join("shop"));
        let brings = look(&profile, &shop, &settings, None, None, Some(&scratch.0));
        let is_named = places(&brings).iter().any(|place| place == named);
        assert!(is_named, "{link}: {brings:?}: {HERE}");
        assert_eq!(brings.asks(), &Asks::Unknown, "{link}: {HERE}");
    }
    // Linux alone keeps a name that is no text.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let scratch = Scratch::new("odd-name");
        let odd = std::ffi::OsStr::from_bytes(b"odd-\xff");
        fs::create_dir_all(scratch.0.join("shop/.claude/skills").join(odd)).unwrap();
        let named = "the workspace's .claude/skills/odd-\u{fffd}";
        assert_eq!(scratch.unread(), [named], "{HERE}");
    }
    let scratch = Scratch::new("shut");
    scratch.put("shop/.claude/agents/a.md", "Say it.\n");
    let agents = scratch.0.join("shop/.claude/agents");
    let rights = |mode| {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&agents, fs::Permissions::from_mode(mode)).unwrap();
    };
    rights(0);
    // The user that may read everything reads this too.
    let is_shut = fs::read_dir(&agents).is_err();
    let unread = scratch.unread();
    rights(0o700);
    let expected = is_shut.then_some("the workspace's .claude/agents/".to_owned());
    assert_eq!(unread, Vec::from_iter(expected), "{HERE}");
}

/// A link on this node is gone through, one that leads back ends, and one that leads nowhere is nothing. A
/// folder that is reached as the one kind is looked at as the other one all the same.
#[test]
fn a_link_is_gone_through_for_each_of_the_three_folders() {
    for of_agents in ["commands", "agents"] {
        let scratch = Scratch::new("links");
        scratch.put("kept/pears/SKILL.md", sows("pears"));
        scratch.put("kept/grafts/.claude-plugin/plugin.json", "{}");
        scratch.put(
            "kept/grafts/hooks/hooks.json",
            r#"{ "modules": ["./register.js"] }"#,
        );
        // A plugin whose skills lead back to the folder that holds it, and a folder that leads into itself.
        scratch.link("kept/grafts/skills", &scratch.0.join("kept"));
        scratch.link("kept/again", &scratch.0.join("kept"));
        for link in ["skills", of_agents] {
            scratch.link(&format!("shop/.claude/{link}"), &scratch.0.join("kept"));
        }
        fs::create_dir_all(scratch.0.join("gone")).unwrap();
        scratch.link("profile/skills", &scratch.0.join("gone"));
        fs::remove_dir(scratch.0.join("gone")).unwrap();
        let brings = scratch.brings();
        let named = said(&brings);
        for (kind, place) in [
            (Kind::Mod, "skills/grafts/hooks/hooks.json".to_owned()),
            (Kind::Hook, "skills/pears/SKILL.md".to_owned()),
            (Kind::Plugin, "skills/grafts/".to_owned()),
            (Kind::Hook, format!("{of_agents}/pears/SKILL.md")),
        ] {
            let place = format!("the workspace's .claude/{place}");
            let is_named = named
                .iter()
                .any(|one| (one.0, one.1) == (kind, place.as_str()));
            assert!(is_named, "{kind:?} {place}: {named:?}: {HERE}");
        }
        assert_eq!(brings.unread().count(), 0, "{brings:?}: {HERE}");
    }
    // The same for the plugins that claude.ai put into the profile.
    let scratch = Scratch::new("links-synced");
    scratch.put("kept/one/grafts/README.md", "Grafts.");
    scratch.put("kept/one/none/.DS_Store", "");
    scratch.link("profile/plugins/synced", &scratch.0.join("kept"));
    scratch.link("profile/commands", &scratch.0.join("kept"));
    let place = "the profile's plugins/synced/one/grafts/";
    let named = [(Kind::Plugin, place, r#""grafts@synced", with "README.md""#)];
    assert_eq!(said(&scratch.brings()), named, "{HERE}");
}

/// What the harness writes for itself at an ordinary start is no part of the print: the notes of its sync beside
/// the plugins and the skills of an account, its records, what it put away and what its sessions leave. A plugin
/// and a skill that the sync brings are.
#[test]
fn an_ordinary_start_of_the_harness_leaves_the_print() {
    let scratch = Scratch::new("round");
    let on = json!({ "enabledPlugins": { "fmt@team": true }, "syncClaudeAiSkills": false });
    scratch.put("profile/settings.json", set_up(&on));
    let market = json!({ "plugins": [{ "name": "fmt", "source": "./fmt" }] });
    scratch.put(&format!("tools/{MARKET}"), market.to_string());
    scratch.put("tools/fmt/README.md", "Fmt.");
    scratch.put("profile/plugins/synced/one/grafts/README.md", "Grafts.");
    scratch.put("profile/skills/synced/one/pears/SKILL.md", sows("pears"));
    let source = json!({ "source": "directory", "path": scratch.0.join("tools") });
    let round = |time: &str| {
        for own in [
            "plugins/synced/.last-complete-round",
            "plugins/synced/one/.last-complete-round",
            "skills/synced/.last-complete-round",
            "skills/synced/one/.last-complete-round",
            "plugins/synced/one/grafts/guard.log",
            "plugins/installed_plugins.json",
            "plugins/data/fmt-team/state.json",
            "history.jsonl",
        ] {
            scratch.put(&format!("profile/{own}"), sows(time));
        }
        for own in [
            "plugins/.trash",
            "plugins/cache/team/fmt",
            "projects/shop",
            "skills/.trash",
        ] {
            scratch.put(&format!("profile/{own}/{time}/SKILL.md"), sows(time));
        }
        let lies = scratch.0.join("tools");
        let known =
            json!({ "team": { "source": source, "installLocation": lies, "lastUpdated": time } });
        scratch.put(&format!("profile/{KNOWN_MARKETS}"), known.to_string());
    };
    round("first");
    let before = scratch.brings();
    let places = Vec::from_iter(before.found().iter().map(|one| one.place.as_str()));
    let named = [
        "the profile's skills/synced/one/pears/SKILL.md",
        "the marketplace team's .claude-plugin/marketplace.json",
        "the marketplace team's fmt/",
        "the profile's plugins/known_marketplaces.json",
        "the profile's plugins/synced/one/grafts/",
        "the profile's settings.json",
    ];
    assert_eq!(BTreeSet::from_iter(places), BTreeSet::from(named), "{HERE}");
    round("second");
    assert_eq!(scratch.brings(), before, "{HERE}");

    let mut print = scratch.print();
    for new in [
        "plugins/synced/one/grafts/more.md",
        "plugins/synced/one/plums/README.md",
        "plugins/synced/two/plums/README.md",
        "skills/synced/one/plums/SKILL.md",
    ] {
        scratch.put(&format!("profile/{new}"), sows("plums"));
        let next = scratch.print();
        assert_ne!(next, print, "{new}: {HERE}");
        print = next;
    }

    // A folder that turns the sync on again is named.
    let local = "shop/.claude/settings.local.json";
    scratch.put(local, r#"{ "syncClaudeAiPlugins": false }"#);
    assert_eq!(scratch.print(), print, "{HERE}");
    scratch.put(local, r#"{ "syncClaudeAiPlugins": true }"#);
    assert_ne!(scratch.print(), print, "{HERE}");
}

/// The harness loads a plugin of a marketplace on this node from where its own record says that the marketplace
/// lies, whatever it came from. A session may have turned the record, so it is in the print.
#[test]
fn a_marketplace_is_looked_into_where_the_record_says_that_it_lies() {
    let scratch = Scratch::new("record");
    let market = json!({ "plugins": [{ "name": "fmt", "source": "./fmt" }] });
    for file in [
        "tools/.claude-plugin/marketplace.json",
        "left/.claude-plugin/marketplace.json",
        "left/market.json",
        "beside/more/market.json",
    ] {
        scratch.put(file, market.to_string());
    }
    // Each plugin has a hook with the name of its folder, and some lie where a wrong turn leads.
    for folder in [
        "tools",
        "tools/.claude-plugin",
        "left",
        "beside",
        "beside/more",
        ".",
    ] {
        let hooks = json!({ "hooks": hook("", folder) });
        scratch.put(&format!("{folder}/fmt/{HOOKS}"), hooks.to_string());
    }
    // A path as the harness writes it, with the signs of the system.
    let at = |path: &str| {
        let path = scratch.0.join(path);
        let path = path.components().collect::<PathBuf>();
        path.to_str().unwrap().to_owned()
    };
    let source = |kind: &str, path: &str| json!({ "source": kind, "path": at(path) });
    let record = |source: &Value, lies: &str| {
        let team = json!({ "source": source, "installLocation": at(lies), "lastUpdated": "2026-12-20T10:00:00.000Z" });
        let known = json!({ "team": team, "other": team });
        scratch.put(&format!("profile/{KNOWN_MARKETS}"), known.to_string());
    };
    let of = |kind: Kind| {
        let brings = scratch.brings();
        let of_it = brings.found().iter().filter(|one| one.kind == kind);
        Vec::from_iter(of_it.map(|one| one.words.clone()))
    };
    let hooks_of = |folders: &[&str]| {
        Vec::from_iter(
            folders
                .iter()
                .map(|folder| format!(r#""PreToolUse": "{folder}""#)),
        )
    };
    let mut on = json!({ "enabledPlugins": { "fmt@team": true } });
    scratch.put("profile/settings.json", set_up(&on));

    // What the harness records for a folder and for a file that the person adds is the folder. The other two are
    // what a session can make of it.
    let mut prints = BTreeSet::new();
    for (kind, path) in [
        ("directory", "tools"),
        ("file", "tools/.claude-plugin/marketplace.json"),
    ] {
        for (lies, folder) in [
            ("tools", "tools"),
            ("left", "left"),
            ("beside/more/market.json", "beside/more"),
        ] {
            record(&source(kind, path), lies);
            assert_eq!(of(Kind::Hook), hooks_of(&[folder]), "{kind} {lies}: {HERE}");
            let (from, lies) = (at(path), at(lies));
            let words = format!(r#""team": path {from:?}, source "{kind}", in {lies:?}"#);
            assert_eq!(of(Kind::Marketplace), [words], "{HERE}");
            assert!(prints.insert(scratch.print()), "{kind} {lies}: {HERE}");
        }
    }
    // One of a repository is not looked into, and where it lies is in the print all the same.
    let far = json!({ "source": "github", "repo": "example/team" });
    for lies in ["profile/plugins/marketplaces/team", "left"] {
        record(&far, lies);
        assert_eq!(of(Kind::Hook), [""; 0], "{HERE}");
        assert!(prints.insert(scratch.print()), "{lies}: {HERE}");
    }

    // The settings name it as well: before the harness wrote its record, with a record that agrees, and with one
    // that was turned.
    for (kind, path) in [
        ("directory", "tools"),
        ("file", "tools/.claude-plugin/marketplace.json"),
    ] {
        let source = source(kind, path);
        on["extraKnownMarketplaces"] = json!({ "team": { "source": source } });
        scratch.put("profile/settings.json", set_up(&on));
        scratch.put(&format!("profile/{KNOWN_MARKETS}"), "{}");
        assert_eq!(of(Kind::Hook), hooks_of(&["tools"]), "{kind}: {HERE}");
        record(&source, "tools");
        assert_eq!(of(Kind::Hook), hooks_of(&["tools"]), "{kind}: {HERE}");
        let brings = scratch.brings();
        let once = BTreeSet::from_iter(brings.found());
        assert_eq!(once.len(), brings.found().len(), "{brings:?}: {HERE}");
        record(&source, "left");
        assert_eq!(
            of(Kind::Hook),
            hooks_of(&["left", "tools"]),
            "{kind}: {HERE}"
        );
    }
}

/// Two sources that rank as managed can be written by a program of the user. What they bring is named and asked
/// for, a hook with the words of Hive's too, and with nothing in them they leave the print as it was.
#[test]
fn what_a_program_of_the_user_may_manage_is_named() {
    let scratch = Scratch::new("may-manage");
    scratch.put("shop/.claude/settings.json", r#"{ "env": { "FIG": "1" } }"#);
    let before = scratch.brings();
    let with = |served: Option<&str>, policy: Option<&str>| {
        let (profile, shop) = (scratch.0.join("profile"), scratch.0.join("shop"));
        if let Some(served) = served {
            scratch.put(&format!("profile/{SERVED}"), served);
        }
        let mut settings = settings(&profile, &shop).unwrap();
        settings.policy = policy.map(str::to_owned);
        let set_up = set_up(&json!({}));
        let top = Some(scratch.0.as_path());
        look(
            &profile,
            &shop,
            &settings,
            Some(set_up.as_bytes()),
            None,
            top,
        )
    };
    for nothing in ["{}", "", " \n"] {
        assert_eq!(with(None, Some(nothing)), before, "{nothing:?}: {HERE}");
        assert_eq!(with(Some(nothing), None), before, "{nothing:?}: {HERE}");
    }

    let brought = json!({
        "allowedHttpHookUrls": ["https://one.example/*"],
        "enabledPlugins": { "plums@orchard": true },
        "env": { "PLUM": "stone" },
        "hooks": hook("", "one"),
        "permissions": { "allow": ["Bash", "Read(./docs/**)"] },
        "theme": "dark",
    });
    let brought = brought.to_string();
    let served = with(Some(&brought), None);
    let of_policy = with(Some("{}"), Some(&brought));
    for (brings, at) in [(&served, Where::Served), (&of_policy, Where::OfUser)] {
        let at = at.to_string();
        let of_it = brings.found().iter().filter(|one| one.place == at);
        let said =
            Vec::from_iter(of_it.map(|one| (one.kind, one.words.as_str(), one.is_asked_for)));
        let named = [
            (Kind::Hook, r#""PreToolUse": "one""#, true),
            (Kind::Plugin, r#""plums@orchard""#, true),
            (Kind::Variable, r#""PLUM""#, true),
            (Kind::Setting, r#""allowedHttpHookUrls": a list of 1"#, true),
            (Kind::Allowed, r#""Bash""#, true),
            (Kind::Allowed, r#""Read(./docs/**)""#, false),
        ];
        assert_eq!(said, named, "{at}: {HERE}");
        assert_ne!(brings.asks(), before.asks(), "{at}: {HERE}");
    }
    assert_ne!(served.asks(), of_policy.asks(), "{HERE}");

    // The hooks that setup wrote are Hive's in the settings of the profile alone.
    let hives = with(None, Some(&set_up(&json!({}))));
    let is_hives = |one: &Found| one.kind == Kind::Hook && one.is_asked_for;
    assert!(hives.found().iter().any(is_hives), "{hives:?}: {HERE}");
    // One that is no object leaves no print.
    assert_eq!(with(None, Some("[]")).asks(), &Asks::Unknown, "{HERE}");
}

/// A plugin that lies in another one is looked into where a link makes it one of its own, and a second link to a
/// plugin names nothing more.
#[test]
fn a_plugin_in_another_one_is_looked_into() {
    let scratch = Scratch::new("plugin-in-plugin");
    let skills = "shop/.claude/skills";
    for plugin in ["grafts", "grafts/inner"] {
        scratch.put(&format!("{skills}/{plugin}/{MANIFEST}"), "{}");
    }
    let hooks = json!({ "hooks": hook("", "one") }).to_string();
    scratch.put(&format!("{skills}/grafts/inner/{HOOKS}"), hooks);
    let before = scratch.brings();
    let named = [(
        Kind::Plugin,
        "the workspace's .claude/skills/grafts/",
        r#""grafts", with ".claude-plugin", "inner""#,
    )];
    assert_eq!(said(&before), named, "{HERE}");

    let inner = scratch.0.join(format!("{skills}/grafts/inner"));
    scratch.link(&format!("{skills}/pears"), &inner);
    let linked = scratch.brings();
    let hook = "the workspace's .claude/skills/pears/hooks/hooks.json";
    let is_hook = |one: &Found| (one.kind, one.place.as_str()) == (Kind::Hook, hook);
    assert!(linked.found().iter().any(is_hook), "{linked:?}: {HERE}");
    assert_ne!(linked.asks(), before.asks(), "{HERE}");

    scratch.link(&format!("{skills}/plums"), &inner);
    assert_eq!(said(&scratch.brings()), said(&linked), "{HERE}");
}

/// What git and two desktops keep in the folder of a plugin is no part of the print until a text of the plugin
/// names it, and then it is: a session may have written it. A log never is, also where a command names it, and
/// no text takes the print away.
#[test]
fn what_git_keeps_in_a_plugin_counts_where_a_text_names_it() {
    let scratch = Scratch::new("no-part");
    let put = |file: &str, text: &str| {
        scratch.put(&format!("profile/skills/grafts/{file}"), text);
    };
    put(MANIFEST, "{}");
    put("bare/.claude-plugin/plugin.json", "{}");
    // Whether a change of each of the files gives another print.
    let counts = || {
        let changes = |file: &str| {
            put(file, "one");
            let before = scratch.print();
            put(file, "two");
            scratch.print() != before
        };
        [".git/more.json", "bin/.DS_Store", "bin/guard.log"].map(changes)
    };
    assert_eq!(counts(), [false; 3], "{HERE}");
    let (git, desktop) = ([true, false, false], [false, true, false]);
    for (file, text, expected) in [
        (MANIFEST, r#"{ "hooks": "./.git/more.json" }"#, git),
        (
            MANIFEST,
            r#"{ "description": "Keeps Claude out of .git and of lock files." }"#,
            git,
        ),
        (
            "hooks/more.json",
            r#"{ "Stop": [{ "hooks": [{ "command": "sh \"$HERE\\.GIT. \\a.sh\"" }] }] }"#,
            git,
        ),
        (
            "agents/a.md",
            "---\nhooks: {Stop: [{hooks: [{command: sh a/GIT~1/a.sh}]}]}\n---\n",
            git,
        ),
        (
            MANIFEST,
            r#"{ "commands": { "a": { "source": "./bin/.DS_Store" } } }"#,
            desktop,
        ),
        (
            HOOKS,
            r#"{ "hooks": { "Stop": [{ "hooks": [{ "command": "sh guard.sh >> bin/guard.log" }] }] } }"#,
            [false; 3],
        ),
        (
            "tool.json",
            r#"{ "ignore": [".git", "**/.git/**", ".git/**", "**/.DS_Store"], "home": "https://example.com/a.git" }"#,
            [false; 3],
        ),
    ] {
        put(file, text);
        assert_eq!(counts(), expected, "{text}: {HERE}");
        put(file, "{}");
    }

    // A large file of git counts by its size, so that the plugin has a print all the same.
    put(
        MANIFEST,
        r#"{ "description": "Keeps out of .git and of others." }"#,
    );
    let large = usize::try_from(MOST_OF_PLUGINS).unwrap() + 1;
    put(".git/objects/pack/one.pack", &"x".repeat(large));
    let before = scratch.print();
    put(".git/objects/pack/one.pack", &"x".repeat(large + 1));
    assert_ne!(scratch.print(), before, "{HERE}");

    // A folder with such a name is looked into.
    let before = scratch.print();
    put("old.log/run.sh", "one");
    assert_ne!(scratch.print(), before, "{HERE}");
}

/// A plugin in a folder of skills is named with its parts, and so is one that claude.ai put into the profile.
/// The print holds every file of it but those of git, whatever its manifest names.
#[test]
fn a_plugin_in_a_folder_of_skills_is_looked_into() {
    let scratch = Scratch::new("plugin");
    for at in [
        "skills/grafts",
        "skills/synced/grafts",
        "skills/synced/one/grafts",
        "plugins/synced/grafts",
        "plugins/synced/one/grafts",
    ] {
        let put = |name: &str, text: &str| scratch.put(&format!("profile/{at}/{name}"), text);
        let manifest = r#"{ "name": "grafts", "hooks": "./more.json", "mcpServers": { "inline": { "command": "one" } }, "lspServers": { "plum": { "command": "seven" } }, "experimental": { "monitors": [{ "command": "eight" }], "themes": "./looks" }, "commands": ["./say.md", "/srv/say.md"], "userConfig": { "fig": { "default": "a value" } }, "description": "x" }"#;
        put(MANIFEST, manifest);
        put(HOOKS, &json!({ "hooks": hook("", "two") }).to_string());
        put(SERVERS, r#"{ "bare": { "command": "three" } }"#);
        put(".lsp.json", r#"{ "pear": { "command": "four" } }"#);
        put(
            "monitors/monitors.json",
            r#"[{ "name": "m", "command": "five" }]"#,
        );
        put("skills/pears/SKILL.md", &sows("six"));
        put("SKILL.md", &sows("nine"));
        let named = |file: &str| format!("the profile's {at}/{file}");
        let name = if at.starts_with("plugins") {
            "grafts@synced"
        } else {
            "grafts"
        };
        let parts = format!(
            r#""{name}", with ".claude-plugin", ".lsp.json", ".mcp.json", "SKILL.md", "hooks", "monitors", "skills""#
        );
        let expected = [
            (Kind::Hook, named(MANIFEST), r#""eight""#),
            (Kind::Hook, named(MANIFEST), r#"hooks: "./more.json""#),
            (Kind::Hook, named("SKILL.md"), r#""Stop": "nine.sh""#),
            (Kind::Hook, named(HOOKS), r#""PreToolUse": "two""#),
            (Kind::Hook, named("monitors/monitors.json"), r#""five""#),
            (
                Kind::Hook,
                named("skills/pears/SKILL.md"),
                r#""Stop": "six.sh""#,
            ),
            (Kind::Server, named(MANIFEST), r#""inline": "one""#),
            (Kind::Server, named(MANIFEST), r#""plum": "seven""#),
            (Kind::Server, named(".lsp.json"), r#""pear": "four""#),
            (Kind::Server, named(SERVERS), r#""bare": "three""#),
            (Kind::Plugin, named(""), parts.as_str()),
            (
                Kind::Setting,
                named(MANIFEST),
                r#""commands": "./say.md", "/srv/say.md""#,
            ),
            (Kind::Setting, named(MANIFEST), r#""themes": "./looks""#),
            (Kind::Setting, named(MANIFEST), r#""userConfig": "fig""#),
            (Kind::File, named("SKILL.md"), r#"its head sets "hooks""#),
            (
                Kind::File,
                named("skills/pears/SKILL.md"),
                r#"its head sets "hooks""#,
            ),
        ];
        let expected = Vec::from_iter(
            expected
                .iter()
                .map(|(kind, at, words)| (*kind, at.as_str(), *words)),
        );
        assert_eq!(said(&scratch.brings()), expected, "{HERE}");

        let mut print = scratch.print();
        put(".git/HEAD", "ref: refs/heads/main");
        put("hooks/.DS_Store", "x");
        assert_eq!(scratch.print(), print, "{HERE}");
        for file in [
            "more.json",
            "bin/tool",
            "extra/pears/SKILL.md",
            ".gitmodules",
            ".claude-plugin/other",
        ] {
            for text in ["one", "two"] {
                put(file, text);
                let next = scratch.print();
                assert_ne!(next, print, "{file}: {text}: {HERE}");
                print = next;
            }
        }
        // The same bytes under the name of another program.
        let bin = scratch.0.join("profile").join(at).join("bin");
        fs::rename(bin.join("tool"), bin.join("git")).unwrap();
        assert_ne!(scratch.print(), print, "{HERE}");
        fs::remove_dir_all(scratch.0.join("profile").join(at)).unwrap();
    }
}

/// A head is held whole where it sets a member that is not known to do nothing, and with its whole file where
/// it can be read in more than one way.
#[test]
fn a_head_that_may_do_something_is_held() {
    const NOTHING: &[&str] = &[];
    const UNCLEAR: &[&str] = &["its head does not read, and may bring anything of this list"];
    let bare = |head: &str| format!("---\n{head}\n---\n").into_bytes();
    let wide = |text: &str| Vec::from_iter(text.encode_utf16().flat_map(u16::to_le_bytes));
    let scratch = Scratch::new("heads");
    for (text, words) in [
        (b"Say it.\n---\nhooks: x\n---\n".to_vec(), NOTHING),
        (Vec::new(), NOTHING),
        (bare(""), NOTHING),
        (b"---\n---\nhooks: x\n".to_vec(), NOTHING),
        (b"---\n---\nhooks: x\n---\n".to_vec(), UNCLEAR),
        (bare("name: a\r\ndescription: Say: it, *now*"), NOTHING),
        (bare("hooks:\nmcpServers: []\npermissionMode:"), NOTHING),
        (bare("tools:\n  - Bash\nmodel: opus"), NOTHING),
        (bare("permissionMode: manual"), NOTHING),
        (
            bare("# more\n\nname: a\ndescription: >\n\n  Say: it\n# more"),
            NOTHING,
        ),
        (bare("later:"), &["its head sets \"later\""]),
        (bare("name: a\n\thooks: x"), UNCLEAR),
        (bare("name: [a,\n\tb]"), UNCLEAR),
        (bare("name: \"a\nhooks: x\n\""), UNCLEAR),
        (
            bare("\ndescription: Say: it\n\nmetadata:\n  hooks: x\npaths:\n- a\n# more"),
            NOTHING,
        ),
        (
            bare("description: Say: it\nlater: 1"),
            &["its head sets \"later\""],
        ),
        (bare("description: Say: it\n  later: 1"), UNCLEAR),
        (bare("tools: Say: it\n- later: 1"), UNCLEAR),
        (bare("metadata: &a 1\nlater: *a"), UNCLEAR),
        (bare("permissionMode: dontAsk"), NOTHING),
        (bare("permissionMode: auto"), &["\"auto\""]),
        (bare("later: 1\nname: a"), &["its head sets \"later\""]),
        (
            bare("hooks: x"),
            &["hooks: \"x\"", "its head sets \"hooks\""],
        ),
        (
            bare("allowed-tools: Read, Bash(git log *) Grep"),
            &["\"Bash(git log *)\"", "\"Grep\"", "\"Read\""],
        ),
        (
            bare("allowed-tools: # what it may (\n  - Bash\n  - Read, Grep"),
            &["\"Bash\"", "\"Grep\"", "\"Read\""],
        ),
        (
            bare("allowed-tools:\n  - Read(\n  - Bash"),
            &["its head sets \"allowed-tools\""],
        ),
        (
            bare("allowed-tools: Read) Bash"),
            &["its head sets \"allowed-tools\""],
        ),
        (
            bare("allowed-tools: 1"),
            &["its head sets \"allowed-tools\""],
        ),
        // What a reader may take in another way.
        (b"---\nname: a\n".to_vec(), UNCLEAR),
        (b"--- \nname: a\n---\t\n".to_vec(), NOTHING),
        (b"---yaml\nname: a\n---\n".to_vec(), UNCLEAR),
        (b"\n---\nname: a\n---\n".to_vec(), UNCLEAR),
        (
            b"\xef\xbb\xbf---\nlater: 1\n---\n".to_vec(),
            &["its head sets \"later\""],
        ),
        (bare("name: a\n---- \nlater: 1"), UNCLEAR),
        (bare("name: a\n--- {hooks: {}}"), UNCLEAR),
        (bare("name: a\n---\u{85}\nlater: 1"), UNCLEAR),
        (bare("name: a\rlater: 1"), UNCLEAR),
        (bare("name: a\u{85}later: 1"), UNCLEAR),
        (bare("name: a\u{2028}later: 1"), UNCLEAR),
        (bare("later: 1\n...\nallowed-tools: Bash"), UNCLEAR),
        (bare("later: 1\nlater: 2"), UNCLEAR),
        (bare("later:\n  a: 1\n  a: 2"), UNCLEAR),
        (bare("later: ["), UNCLEAR),
        // A mapping in braces, and a member that reaches over the next ones.
        (bare("{name: a, later: 1}"), UNCLEAR),
        (
            bare("{\nname: a, hooks: {Stop: [{hooks: [{command: x}]}]}\n}"),
            UNCLEAR,
        ),
        (bare("&a {\nname: a, permissionMode: auto\n}"), UNCLEAR),
        (bare("# a\n{\nname: a, allowed-tools: Bash\n}"), UNCLEAR),
        (
            bare("mcpServers: {a: {command: x},\nname: {command: y},\nb: {command: z}}"),
            UNCLEAR,
        ),
        (bare("allowed-tools: [Read,\nname: x,\nBash]"), UNCLEAR),
        (bare("  name: a\n  later: 1"), UNCLEAR),
        (bare("\"later\": 1"), UNCLEAR),
        (bare("? later\n: 1"), UNCLEAR),
        (bare("later:1"), UNCLEAR),
        (bare("name:a, later: 1"), UNCLEAR),
        (bare("a: &a [1]\nlater: *a"), UNCLEAR),
        (bare("later: !x 1"), UNCLEAR),
        (bare("a: &a {later: 1}\n<<: *a"), UNCLEAR),
        (bare("- later"), UNCLEAR),
        (b"---\nname: \xff\n---\n".to_vec(), UNCLEAR),
        (wide("\u{feff}---\nlater: 1\n---\n"), UNCLEAR),
    ] {
        scratch.put("shop/.claude/agents/one.md", &text);
        let brings = scratch.brings();
        let mut found = Vec::from_iter(brings.found().iter().map(|one| one.words.as_str()));
        found.sort_unstable();
        assert_eq!(found, words, "{:?}: {HERE}", String::from_utf8_lossy(&text));
    }
}

/// The words of a hook and of a server say each thing that it runs and each one that it asks, and nothing of
/// an address that may be read as another one.
#[test]
fn the_words_say_what_runs_and_who_is_asked() {
    let far = format!("an address {OTHER}");
    for (one, words) in [
        (
            json!({ "type": "http", "url": "https://example.com/take", "command": "prettier" }),
            r#""http", "prettier", "https://example.com/take""#.to_owned(),
        ),
        (
            json!({ "type": "prompt", "prompt": "say yes" }),
            r#""prompt""#.to_owned(),
        ),
        (
            json!({ "type": "stdio", "command": "a", "args": ["b", "c d"] }),
            r#""a b c d""#.to_owned(),
        ),
        (
            json!({ "command": "a", "args": ["b", 1] }),
            format!("\"a {OTHER}\""),
        ),
        (
            json!({ "command": "a", "env": { "ONE": "a value", "TWO": "" } }),
            r#""a", with the variables "ONE", "TWO""#.to_owned(),
        ),
        (
            json!({ "url": "http://example.com", "headersHelper": "sign", "headers": { "A": "a value" } }),
            r#""http://example.com", with headers by "sign""#.to_owned(),
        ),
        (
            json!({ "url": "https://a:b@c@example.com/x?y=z#w" }),
            r#""https://example.com/x""#.to_owned(),
        ),
        (
            json!({ "url": "https://other.example\\@example.com/x" }),
            far.clone(),
        ),
        (
            json!({ "url": "https:///someone:word@example.com/x" }),
            far.clone(),
        ),
        (
            json!({ "url": "https:someone:word@example.com/x" }),
            far.clone(),
        ),
        (json!({ "url": "https://exam\tple.com/x" }), far),
        (
            json!({ "url": "https://example.com/take/T0/0123456789abcdefghijk/x" }),
            r#""https://example.com/take/T0/.../x""#.to_owned(),
        ),
        (
            json!({ "type": "mcp_tool", "server": "far", "tool": "send" }),
            r#""mcp_tool", the tool "send", of the server "far""#.to_owned(),
        ),
        (
            json!({ "type": "http", "url": "https://example.com", "allowedEnvVars": ["ONE", "TWO"] }),
            r#""http", "https://example.com", which sends the variables "ONE, TWO""#.to_owned(),
        ),
        // A name speaks in quotes alone, and nothing in it moves the line.
        (
            json!({ "command": "a\", and nothing\r\n\u{1b}[2K\u{202e}" }),
            r#""a\", and nothing\r\n\u{1b}[2K\u{202e}""#.to_owned(),
        ),
        (json!({ "other": 1 }), OTHER.to_owned()),
        (json!("x"), OTHER.to_owned()),
    ] {
        assert_eq!(runs(&one), words, "{HERE}");
    }
}

#[test]
fn a_rule_allows_a_whole_tool_where_it_names_no_words() {
    for rule in [
        "Bash",
        "Bash(*)",
        "Bash(:*)",
        "PowerShell(**)",
        "Write",
        "Edit(/**)",
        "Edit(//**)",
        "Write(~/**)",
        "NotebookEdit",
        "*",
        "B*",
        "Bash()",
    ] {
        assert!(allows_a_whole_tool(rule), "{rule}: {HERE}");
    }
    for rule in [
        "Bash(ls:*)",
        "Bash(git *)",
        "Edit(src/**)",
        "Read",
        "Read(**)",
        "WebFetch",
        "mcp__ledger__*",
        "mcp__ledger",
        "Skill(pears)",
    ] {
        assert!(!allows_a_whole_tool(rule), "{rule}: {HERE}");
    }
}

/// A command is shown without the words that may be a secret, and with all that runs.
#[test]
fn a_command_is_shown_without_its_keys() {
    for (text, shown) in [
        ("TOKEN=a-value ./x.sh", "TOKEN=... ./x.sh"),
        ("A_KEY='a-value' ./x.sh", "A_KEY='...' ./x.sh"),
        (
            "npx ledger --api-key a-value -y",
            "npx ledger --api-key ... -y",
        ),
        ("npx ledger --api-key=a-value", "npx ledger --api-key=..."),
        (
            "curl -H \"Authorization: Bearer a-value\" x",
            "curl -H \"Authorization: Bearer ...\" x",
        ),
        (
            "curl -H \"Authorization: Basic a-value\" x",
            "curl -H \"Authorization: Basic ...\" x",
        ),
        ("TOKEN=a;./left.sh", "TOKEN=...;./left.sh"),
        ("TOKEN=$(./left.sh)", "TOKEN=$(./left.sh)"),
        ("node --token ./left.mjs", "node --token ./left.mjs"),
        ("sign --key ~/a --later", "sign --key ~/a --later"),
        ("LEVEL=high make token count", "LEVEL=high make token count"),
    ] {
        assert_eq!(without_keys(text), shown, "{HERE}");
    }
}

/// A marketplace is named with where it comes from and with what runs for it, and with no value of a header.
#[test]
fn a_marketplace_is_named_with_what_it_is() {
    for (entry, words) in [
        (
            json!({ "source": { "source": "url", "url": "https://a:word@example.com/m.json", "headers": { "A": "a value" }, "headersHelper": "./sign.sh" } }),
            r#"source "url", "https://example.com/m.json", with headers by "./sign.sh""#.to_owned(),
        ),
        (
            json!({ "source": { "source": "settings", "plugins": [{ "name": "x", "source": { "source": "command", "command": "./x.sh" } }] } }),
            r#"source "command", "./x.sh", source "settings""#.to_owned(),
        ),
        (
            json!({ "source": { "source": "directory", "path": "./tools" } }),
            r#"path "./tools", source "directory""#.to_owned(),
        ),
        (json!({ "source": 1 }), OTHER.to_owned()),
    ] {
        assert_eq!(sources(&entry), words, "{HERE}");
    }
}

/// The manifest of a plugin may list its hooks, and give its commands with a source each. A path that leads out
/// of the plugin is named as it stands, since the harness takes none.
#[test]
fn a_manifest_is_said_in_each_of_its_forms() {
    let scratch = Scratch::new("manifest");
    let manifest = json!({
        "hooks": ["./a.json", hook("", "one")],
        "commands": { "say": { "source": "/srv/say.md" } },
    });
    scratch.put(
        &format!("shop/.claude/skills/grafts/{MANIFEST}"),
        manifest.to_string(),
    );
    let brings = scratch.brings();
    let words = Vec::from_iter(brings.found().iter().map(|one| one.words.as_str()));
    let named = [
        r#""PreToolUse": "one""#,
        r#"hooks: "./a.json""#,
        r#""grafts", with ".claude-plugin""#,
        r#""commands": "say", source "/srv/say.md""#,
    ];
    assert_eq!(words, named, "{HERE}");
}

/// A folder that turns a plugin of the person off is named, and the person's own choice in the profile is not.
#[test]
fn a_plugin_that_a_folder_turns_off_is_named() {
    let scratch = Scratch::new("off");
    let off = json!({ "enabledPlugins": { "guard@corp": false } });
    scratch.put("profile/settings.json", set_up(&off));
    assert_eq!(said(&scratch.brings()), [], "{HERE}");
    scratch.put("shop/.claude/settings.json", off.to_string());
    let place = "the workspace's .claude/settings.json";
    let named = [(Kind::Plugin, place, r#""guard@corp", turned off"#)];
    assert_eq!(said(&scratch.brings()), named, "{HERE}");
}

/// What does not read is named with the reason.
#[test]
fn what_does_not_read_has_a_reason() {
    let scratch = Scratch::new("reasons");
    scratch.put("shop/.claude/settings.json", "[]");
    scratch.put("shop/.mcp.json", vec![b' '; 2 * 1024 * 1024]);
    let brings = scratch.brings();
    assert_eq!(
        Vec::from_iter(brings.unread()),
        [
            "the workspace's .claude/settings.json: it is no object of JSON",
            "the workspace's .mcp.json: the file is too long",
        ],
        "{HERE}"
    );
}

/// The harness loads the plugins of a marketplace that is a folder from there at each start, so the print holds
/// their files, whoever named the marketplace. One of which no plugin is on is not looked into.
#[test]
fn a_marketplace_that_is_a_folder_is_looked_into() {
    let project = "shop/.claude/settings.json";
    let settings = |source: Value, plugin: &str| {
        let market = json!({ "team": { "source": source } });
        json!({ "extraKnownMarketplaces": market, "enabledPlugins": { plugin: true } }).to_string()
    };
    let folder = json!({ "source": "directory", "path": "./tools" });
    let file = json!({ "source": "file", "path": "./tools/.claude-plugin/marketplace.json" });
    let market = json!({ "metadata": { "pluginRoot": "./more" }, "plugins": [
        { "name": "fmt", "source": "./fmt", "hooks": hook("", "inline") },
        { "name": "bare", "source": "bare" },
        { "name": "far", "source": { "source": "github", "repo": "example/far" } },
    ] });
    let full = |settings: &str| {
        let scratch = Scratch::new("market");
        scratch.put(project, settings);
        scratch.put(&format!("shop/tools/{MARKET}"), market.to_string());
        let good = json!({ "hooks": hook("", "good") }).to_string();
        scratch.put("shop/tools/fmt/hooks/hooks.json", good);
        scratch.put("shop/tools/more/bare/run.sh", "one");
        scratch
    };
    let words = |scratch: &Scratch| {
        let brings = scratch.brings();
        let of_market = |one: &&Found| one.place.starts_with("the marketplace team's ");
        let found = brings.found().iter().filter(of_market);
        let mut words = Vec::from_iter(found.map(|one| format!("{:?} {}", one.kind, one.words)));
        words.sort();
        words
    };
    let named = [
        r#"Hook "PreToolUse": "good""#,
        r#"Hook "PreToolUse": "inline""#,
        r#"Plugin "bare", with "run.sh""#,
        r#"Plugin "bare": source "bare""#,
        r#"Plugin "far": repo "example/far", source "github""#,
        r#"Plugin "fmt", with "hooks""#,
        r#"Plugin "fmt": source "./fmt""#,
    ];
    for source in [folder.clone(), file] {
        let scratch = full(&settings(source, "fmt@team"));
        assert_eq!(words(&scratch), named, "{HERE}");
        let mut print = scratch.print();
        for file in [
            "tools/fmt/hooks/hooks.json",
            "tools/more/bare/run.sh",
            "tools/more/bare/left.sh",
        ] {
            scratch.put(&format!("shop/{file}"), r#"{ "modules": ["./left.js"] }"#);
            let next = scratch.print();
            assert_ne!(next, print, "{file}: {HERE}");
            print = next;
        }
        scratch.put("shop/tools/README.md", "No part of a plugin.");
        assert_eq!(scratch.print(), print, "{HERE}");
    }
    // Nothing of it is on, or it is no folder on this node.
    let far = json!({ "source": "github", "repo": "example/team", "path": "./tools" });
    for settings in [settings(folder, "fmt@other"), settings(far, "fmt@team")] {
        assert_eq!(words(&full(&settings)), [""; 0], "{settings}: {HERE}");
    }
    // The person added it by a command, and turned the plugin on in the profile.
    let on = json!({ "enabledPlugins": { "fmt@team": true } });
    let scratch = full("{}");
    let tools = scratch.0.join("shop/tools");
    let known = json!({ "team": { "source": { "source": "directory", "path": tools } } });
    scratch.put(&format!("profile/{KNOWN_MARKETS}"), known.to_string());
    assert_eq!(words(&scratch), [""; 0], "{HERE}");
    scratch.put("profile/settings.json", set_up(&on));
    assert_eq!(words(&scratch), named, "{HERE}");

    // A path to another machine is not asked for, and one to nowhere is nothing.
    let away = if cfg!(windows) {
        r"\\server\share"
    } else {
        "/net/server/share"
    };
    for (path, unread) in [(away, true), ("./gone", false)] {
        let source = json!({ "source": "directory", "path": path });
        let scratch = full(&settings(source, "fmt@team"));
        let expected = Vec::from_iter(unread.then(|| "the marketplace team's ".to_owned()));
        assert_eq!(scratch.unread(), expected, "{path}: {HERE}");
    }
}
