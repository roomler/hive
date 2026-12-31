//! Which file the person can allow, and which call is given one then. No file is read, and no path here is that of a
//! real machine.

use std::cell::Cell;

use hive_core::event::tool::ToolClass;
use hive_core::id::ExternalId;
use hive_core::strategy::config;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::super::{Denied, Judged, PATHS, Refused};
use super::*;
use crate::contract::Subject;

/// The file of a project that the person allowed, on Linux and macOS.
const UNIX: &str = "/srv/shop/app/.env.test";

/// The same on Windows.
const WINDOWS: &str = "C:\\work\\shop\\.env.test";

fn allowed(text: &str) -> AllowedPath {
    text.parse()
        .unwrap_or_else(|why: NotAllowed| panic!("{text}: {why}"))
}

/// The call of the tool `tool` of the class `class`.
fn call(tool: &str, class: ToolClass, input: &Value) -> Subject {
    Subject::ToolCall {
        tool: ExternalId::from_reported(tool).expect("a tool"),
        class: Some(class),
        input: serde_json::value::to_raw_value(input).expect("JSON"),
    }
}

/// What `denied` says of a call where the person allowed `files`, all of which stand.
fn judged(denied: &Denied, files: &[&str], subject: &Subject) -> Judged {
    let files: Vec<AllowedPath> = files.iter().map(|file| allowed(file)).collect();
    let lifted = Lifted {
        files: &files,
        stands: &|_| true,
    };
    denied.judges_beside(subject, lifted)
}

/// What is said of a read of `text` with the harness's own tool.
fn read(files: &[&str], text: &str) -> Judged {
    let read = call("Read", ToolClass::Read, &json!({ "file_path": text }));
    judged(&Denied::new([], []), files, &read)
}

fn is_refused(judged: &Judged) -> bool {
    matches!(judged, Judged::Refused(_))
}

/// A path is the whole path of one file, and nothing that a shell, a search or a system reads as another one or as
/// several.
#[test]
fn a_path_that_can_be_allowed_is_one_file() {
    for text in [
        UNIX,
        WINDOWS,
        "/.env.test",
        "C:\\.env",
        "/srv/a shop (2)/tls/test_server-1.key",
        "/srv/Лавка/tests/ca@1+2=3.pem",
        "/srv/Łódź/Ελλάδα/店/ショップ/가게/.env.test",
        // Letters that have a form in two signs as well, and stand as one here.
        "/srv/Мой/Ќ/ќ/Ё/Việt/Åland/.env.test",
        "/srv/Bakı şəhəri/Ɓ/ɛ/.env.test",
        // Two rules name it, and both can be lifted.
        "/srv/shop/.env.key",
    ] {
        let path = text.parse::<AllowedPath>();
        assert_eq!(path.as_ref().map(AllowedPath::as_str), Ok(text));
    }
    for (text, why) in [
        ("", NotAllowed::Whole),
        (".env.test", NotAllowed::Whole),
        ("app/.env.test", NotAllowed::Whole),
        ("~/shop/.env.test", NotAllowed::Whole),
        ("**/.env.test", NotAllowed::Whole),
        ("file:///srv/shop/.env.test", NotAllowed::Whole),
        ("c:\\work\\.env.test", NotAllowed::Whole),
        ("C:.env.test", NotAllowed::Whole),
        ("C:/work/.env.test", NotAllowed::Whole),
        ("\\work\\.env.test", NotAllowed::Whole),
        // Another machine says what lies in a share, and a path of a device names one in a way of its own.
        ("\\\\files\\shop\\.env.test", NotAllowed::Whole),
        ("\\\\?\\C:\\work\\.env.test", NotAllowed::Whole),
        ("//files/shop/.env.test", NotAllowed::Name),
        ("/srv/shop/.env.*", NotAllowed::Sign),
        ("/srv/*/.env.test", NotAllowed::Sign),
        ("/srv/shop/.env.tes?", NotAllowed::Sign),
        ("/srv/shop/.env.[t]est", NotAllowed::Sign),
        ("/srv/{shop,other}/.env.test", NotAllowed::Sign),
        ("/srv/$SHOP/.env.test", NotAllowed::Sign),
        ("/srv/`a`/.env.test", NotAllowed::Sign),
        ("/srv/a'b/.env.test", NotAllowed::Sign),
        ("/srv/a\"b/.env.test", NotAllowed::Sign),
        ("/srv/a,b/.env.test", NotAllowed::Sign),
        ("/srv/a%20b/.env.test", NotAllowed::Sign),
        ("/srv/a\\b/.env.test", NotAllowed::Sign),
        ("/srv/a\nb/.env.test", NotAllowed::Sign),
        // What a shell, or the system, takes for something else.
        ("/srv/a!b/.env.test", NotAllowed::Sign),
        ("/srv/a#b/.env.test", NotAllowed::Sign),
        ("/srv/a&b/.env.test", NotAllowed::Sign),
        ("/srv/a;b/.env.test", NotAllowed::Sign),
        ("/srv/a|b/.env.test", NotAllowed::Sign),
        ("/srv/a<b/.env.test", NotAllowed::Sign),
        ("/srv/a>b/.env.test", NotAllowed::Sign),
        ("/srv/a^b/.env.test", NotAllowed::Sign),
        ("/srv/a:b/.env.test", NotAllowed::Sign),
        // One that turns the writing, one that has no width, a blank of another kind and a letter that shows as nothing.
        ("/srv/a\u{202e}b/.env.test", NotAllowed::Letter('\u{202e}')),
        ("/srv/a\u{200b}b/.env.test", NotAllowed::Letter('\u{200b}')),
        ("/srv/a\u{a0}b/.env.test", NotAllowed::Letter('\u{a0}')),
        ("/srv/a\u{3164}b/.env.test", NotAllowed::Letter('\u{3164}')),
        ("/srv/a\u{ffa0}b/.env.test", NotAllowed::Letter('\u{ffa0}')),
        // Letters and digits that are written from right to left, with which the folders are shown in another order.
        (
            "/srv/\u{5d0}/\u{5d1}/.env.test",
            NotAllowed::Letter('\u{5d0}'),
        ),
        ("/srv/\u{627}/1/.env.test", NotAllowed::Letter('\u{627}')),
        ("/srv/\u{661}/.env.test", NotAllowed::Letter('\u{661}')),
        ("/srv/\u{750}/.env.test", NotAllowed::Letter('\u{750}')),
        ("/srv/\u{7ca}/.env.test", NotAllowed::Letter('\u{7ca}')),
        ("/srv/\u{800}/.env.test", NotAllowed::Letter('\u{800}')),
        ("/srv/\u{8a0}/.env.test", NotAllowed::Letter('\u{8a0}')),
        ("/srv/\u{fe8d}/.env.test", NotAllowed::Letter('\u{fe8d}')),
        ("/srv/\u{fb1d}/.env.test", NotAllowed::Letter('\u{fb1d}')),
        ("/srv/\u{10900}/.env.test", NotAllowed::Letter('\u{10900}')),
        ("/srv/\u{1e900}/.env.test", NotAllowed::Letter('\u{1e900}')),
        // A letter that a form of Unicode writes as another one, or two of them as one: the sign of Kelvin, a long s, a
        // wide A, a letter of Han that another one stands for, a letter with its accent apart, and the parts of a syllable.
        ("/srv/\u{212a}/.env.test", NotAllowed::Letter('\u{212a}')),
        ("/srv/\u{212b}/.env.test", NotAllowed::Letter('\u{212b}')),
        ("/srv/\u{2126}/.env.test", NotAllowed::Letter('\u{2126}')),
        ("/srv/\u{17f}hop/.env.test", NotAllowed::Letter('\u{17f}')),
        ("/srv/\u{132}/.env.test", NotAllowed::Letter('\u{132}')),
        ("/srv/\u{1c4}/.env.test", NotAllowed::Letter('\u{1c4}')),
        ("/srv/\u{1f1}/.env.test", NotAllowed::Letter('\u{1f1}')),
        ("/srv/\u{b5}/.env.test", NotAllowed::Letter('\u{b5}')),
        ("/srv/\u{3d0}/.env.test", NotAllowed::Letter('\u{3d0}')),
        ("/srv/\u{587}/.env.test", NotAllowed::Letter('\u{587}')),
        ("/srv/\u{1e9b}/.env.test", NotAllowed::Letter('\u{1e9b}')),
        ("/srv/\u{ff21}/.env.test", NotAllowed::Letter('\u{ff21}')),
        ("/srv/\u{f900}/.env.test", NotAllowed::Letter('\u{f900}')),
        ("/srv/\u{2f800}/.env.test", NotAllowed::Letter('\u{2f800}')),
        ("/srv/\u{1d400}/.env.test", NotAllowed::Letter('\u{1d400}')),
        (
            "/srv/\u{30ab}\u{3099}/.env.test",
            NotAllowed::Letter('\u{3099}'),
        ),
        ("/srv/\u{30ff}/.env.test", NotAllowed::Letter('\u{30ff}')),
        ("/srv/e\u{301}/.env.test", NotAllowed::Letter('\u{301}')),
        (
            "/srv/\u{438}\u{306}/.env.test",
            NotAllowed::Letter('\u{306}'),
        ),
        (
            "/srv/\u{43a}\u{301}/.env.test",
            NotAllowed::Letter('\u{301}'),
        ),
        ("/srv/\u{e01}/.env.test", NotAllowed::Letter('\u{e01}')),
        ("/srv/\u{905}/.env.test", NotAllowed::Letter('\u{905}')),
        // Right behind a part of the letters, or within one: a sign and marks, and letters that a form of Unicode changes.
        ("/srv/\u{140}/.env.test", NotAllowed::Letter('\u{140}')),
        ("/srv/\u{149}/.env.test", NotAllowed::Letter('\u{149}')),
        ("/srv/\u{2b0}/.env.test", NotAllowed::Letter('\u{2b0}')),
        ("/srv/\u{482}/.env.test", NotAllowed::Letter('\u{482}')),
        ("/srv/\u{483}/.env.test", NotAllowed::Letter('\u{483}')),
        ("/srv/\u{10fc}/.env.test", NotAllowed::Letter('\u{10fc}')),
        ("/srv/\u{2c7c}/.env.test", NotAllowed::Letter('\u{2c7c}')),
        ("/srv/\u{309f}/.env.test", NotAllowed::Letter('\u{309f}')),
        // A letter that has no form in one sign.
        (
            "/srv/\u{1eb9}\u{301}/.env.test",
            NotAllowed::Letter('\u{301}'),
        ),
        (
            "/srv/\u{1100}\u{1161}/.env.test",
            NotAllowed::Letter('\u{1100}'),
        ),
        ("C:\\work/shop\\.env.test", NotAllowed::Sign),
        ("C:\\work\\.env.test:other", NotAllowed::Sign),
        ("C:\\work\\.env.test::$DATA", NotAllowed::Sign),
        ("C:\\WORKSH~1\\.env.test", NotAllowed::Sign),
        ("/srv/shop/../other/.env.test", NotAllowed::Name),
        ("/srv/./shop/.env.test", NotAllowed::Name),
        ("/srv//shop/.env.test", NotAllowed::Name),
        ("/srv/shop/.env.test/", NotAllowed::Name),
        ("/srv/shop/.env.test.", NotAllowed::Name),
        ("/srv/shop /.env.test", NotAllowed::Name),
        ("/srv/a  shop/.env.test", NotAllowed::Name),
        ("/srv/shop", NotAllowed::Passes),
        ("/srv/shop/README.md", NotAllowed::Passes),
        // Of these names a rule says that they hold no secret.
        ("/srv/shop/.env.example", NotAllowed::Passes),
        ("/srv/shop/.env.schema", NotAllowed::Passes),
        ("/srv/shop/tls/ca.pem", NotAllowed::Passes),
        ("/srv/shop/tls/fullchain.pem", NotAllowed::Passes),
    ] {
        assert_eq!(text.parse::<AllowedPath>(), Err(why), "{text}");
    }
    // The words name the letter by its number, and never as it stands, since nobody could tell it.
    let said = "/srv/\u{202e}b/.env.test"
        .parse::<AllowedPath>()
        .expect_err("a letter");
    let said = said.to_string();
    assert!(said.starts_with("it holds the letter U+202E. "), "{said}");
    assert!(said.is_ascii(), "{said}");
    let long = format!("/{}/.env.test", "a".repeat(ALLOWED_MOST));
    assert_eq!(long.parse::<AllowedPath>(), Err(NotAllowed::Length));
}

/// Of the rules that ship with Hive four can be lifted. A file that any other one names stays, also where one of the
/// four names it as well, and so does a file in a folder in which a program keeps what opens it.
#[test]
fn what_opens_a_harness_a_cloud_or_hive_can_never_be_allowed() {
    for rule in PATHS {
        let text = rule
            .replace("**/", "/srv/shop/")
            .replace("~/", "/home/ada/")
            .replace('*', "a");
        let path = text.parse::<AllowedPath>();
        if LIFTED.contains(rule) {
            assert_eq!(path.map(|path| path.rule()), Ok(*rule), "{text}");
        } else {
            let stays = matches!(
                path,
                Err(NotAllowed::Stays(_)
                    | NotAllowed::Below(_)
                    | NotAllowed::System(_)
                    | NotAllowed::Home)
            );
            assert!(stays, "{text}: {path:?}");
        }
    }
    let lifted = LIFTED.iter().filter(|rule| PATHS.contains(rule));
    assert_eq!(lifted.count(), LIFTED.len());
    // The files in which a harness keeps its login are named by the rules above, and by no line here.
    for text in ["/srv/shop/.env.p12", "/srv/shop/id_rsa"] {
        let path = text.parse::<AllowedPath>();
        assert!(
            matches!(path, Err(NotAllowed::Stays(_))),
            "{text}: {path:?}"
        );
    }
}

/// A name that a project has as well is that of a key in the folder of a program. A file is allowed where projects lie.
#[test]
fn a_file_can_be_allowed_where_a_project_lies_and_nowhere_else() {
    let below = |folder: &str| NotAllowed::Below(folder.to_owned());
    let system = |folder: &str| NotAllowed::System(folder.to_owned());
    for (text, why) in [
        (
            "/home/ada/.gnupg/private-keys-v1.d/AB12.key",
            below(".gnupg"),
        ),
        ("/home/ada/.hive/sanitizer.key", below(".hive")),
        ("/home/ada/.claude/.env.test", below(".claude")),
        ("/home/ada/.CODEX/a/b/.env", below(".CODEX")),
        ("/home/ada/.ssh/server.pem", below(".ssh")),
        ("/srv/shop/.git/a.key", below(".git")),
        ("/srv/shop/.a/b.key", below(".a")),
        ("C:\\work\\shop\\.git\\a.key", below(".git")),
        // The folder of the worktrees itself, and what lies beside it.
        ("/srv/shop/.worktrees/.env.test", below(".worktrees")),
        ("/srv/shop/.claude/worktrees/.env.test", below(".claude")),
        ("/srv/shop/.claude/other/a/.env.test", below(".claude")),
        (
            "/srv/shop/.claude/worktrees/a/.claude/.env",
            below(".claude"),
        ),
        ("/srv/shop/.worktrees/a/.git/.env", below(".git")),
        ("/srv/shop/.other/worktrees/a/.env", below(".other")),
        ("/etc/ssl/private/shop.key", system("etc")),
        ("/etc/letsencrypt/live/shop/privkey.pem", system("etc")),
        ("/private/etc/shop/.env", system("etc")),
        ("/var/lib/shop/.env", system("var")),
        ("/var/folders/.env", system("var")),
        ("/private/var/db/shop/.env", system("var")),
        ("/private/var/folders/a1/b2/T/.env", system("var")),
        ("/var/folders/a1/b2/C/shop/.env", system("var")),
        ("/var/home/ada/.env", NotAllowed::Home),
        ("/var/homes/ada/shop/.env", system("var")),
        ("/root/shop/.env", system("root")),
        ("/bin/shop/.env", system("bin")),
        ("/boot/shop/.env", system("boot")),
        ("/lib/shop/.env", system("lib")),
        ("/lib64/shop/.env", system("lib64")),
        ("/sbin/shop/.env", system("sbin")),
        ("/snap/shop/current/.env", system("snap")),
        ("/sys/shop/.env", system("sys")),
        ("/System/shop/.env", system("System")),
        (
            "/Applications/XAMPP/xamppfiles/etc/ssl.key/server.key",
            system("Applications"),
        ),
        ("/usr/local/shop/.env", system("usr")),
        ("/opt/shop/.env", system("opt")),
        ("/proc/self/cwd/.env.test", system("proc")),
        ("/dev/fd/3/.env.test", system("dev")),
        ("/net/files/shop/.env.test", system("net")),
        ("/run/secrets/.env", system("run")),
        ("/Library/shop/.env", system("Library")),
        ("/Users/ada/Library/shop/.env", system("Library")),
        ("C:\\ProgramData\\shop\\.env", system("ProgramData")),
        ("C:\\Program Files\\shop\\.env", system("Program Files")),
        (
            "C:\\Program Files (x86)\\shop\\.env",
            system("Program Files (x86)"),
        ),
        ("C:\\Certbot\\live\\shop\\privkey.pem", system("Certbot")),
        (
            "C:\\xampp\\apache\\conf\\ssl.key\\server.key",
            system("xampp"),
        ),
        ("C:\\xampp\\htdocs\\.env", system("xampp")),
        (
            "C:\\Users\\ada\\OpenVPN\\config\\work\\client.key",
            system("OpenVPN"),
        ),
        ("D:\\Windows\\shop\\a.key", system("Windows")),
        (
            "C:\\Users\\ada\\AppData\\Roaming\\gcloud\\a.key",
            system("AppData"),
        ),
        (
            "C:\\Users\\ada\\AppData\\Local\\shop\\.env",
            system("AppData"),
        ),
        (
            "C:\\Users\\ada\\AppData\\Local\\Temp\\.env",
            system("AppData"),
        ),
        (
            "D:\\of\\ada\\AppData\\Local\\Temp\\a\\.env",
            system("AppData"),
        ),
        (
            "/mnt/c/Users/ada/AppData/Roaming/shop/.env",
            system("AppData"),
        ),
        ("/mnt/c/ProgramData/shop/.env", system("ProgramData")),
        ("/home/ada/.env", NotAllowed::Home),
        ("/Users/ada/a.key", NotAllowed::Home),
        ("C:\\Users\\ada\\.env", NotAllowed::Home),
        ("c:\\Users\\ada\\.env", NotAllowed::Whole),
        ("/mnt/c/Users/ada/.env", NotAllowed::Home),
    ] {
        assert_eq!(text.parse::<AllowedPath>(), Err(why), "{text}");
    }
    for text in [
        "/home/ada/shop/.env.test",
        "/Users/ada/shop/.env.test",
        "/Users/ada/shop/Library/.env.test",
        "/srv/shop/etc/.env.test",
        "/srv/shop/var/lib/.env.test",
        // On a system that leads `/home` there.
        "/var/home/ada/shop/.env.test",
        "/mnt/shop/.env.test",
        // No drive has a name of more than one letter.
        "/mnt/shop/etc/app/.env.test",
        "C:\\xampp\\htdocs\\shop\\.env",
        "C:\\Users\\ada\\shop\\openvpn\\.env.test",
        "/mnt/c/work/shop/.env.test",
        "/srv/shop/.worktrees/a/.env.test",
        "/srv/shop/.claude/worktrees/a/app/.env.test",
        "C:\\work\\shop\\.claude\\worktrees\\a\\.env.test",
        "C:\\Users\\ada\\shop\\.env.test",
        // Checkouts are made in the folder for what is there for a while.
        "/tmp/shop/.env.test",
        "/private/tmp/shop/.env.test",
        "/private/var/folders/a1/b2/T/shop/.env.test",
        "C:\\Users\\ada\\AppData\\Local\\Temp\\shop\\.env.test",
    ] {
        let path = text.parse::<AllowedPath>();
        assert_eq!(path.as_ref().map(AllowedPath::as_str), Ok(text));
    }
}

/// The tool of the harness is given the file by its whole path, letter for letter, and by no other text.
#[test]
fn a_file_is_read_by_its_own_path_and_by_no_other() {
    assert_eq!(read(&[UNIX], UNIX), Judged::Passes);
    for text in [
        WINDOWS,
        "C:/work/shop/.env.test",
        "C:\\work/shop\\.env.test",
    ] {
        assert_eq!(read(&[WINDOWS], text), Judged::Passes, "{text}");
    }
    for text in [
        ".env.test",
        "app/.env.test",
        "./.env.test",
        "~/app/.env.test",
        "$HOME/app/.env.test",
        "/srv/shop/.env.test",
        "/srv/shop/app/.env.prod",
        "/srv/shop/app/.env",
        "/srv/shop/app/.ENV.TEST",
        "/srv/Shop/app/.env.test",
        "/srv/shop/app/.env.test ",
        "/srv/shop/app/.env.test.",
        "/srv/shop/app/.env.test.bak",
        "/srv/shop/app/.env.test/.env",
        "/srv/shop/app//.env.test",
        "/srv/shop/app/./.env.test",
        "/srv/shop/app/../app/.env.test",
        "//srv/shop/app/.env.test",
        "\\srv\\shop\\app\\.env.test",
        "file:///srv/shop/app/.env.test",
        "/srv/shop/app/.env.test*",
        "/srv/shop/app/.env.*",
        "/srv/shop/app/{.env.test,.env}",
        "/private/srv/shop/app/.env.test",
        "/proc/self/root/srv/shop/app/.env.test",
    ] {
        let said = read(&[UNIX], text);
        assert!(is_refused(&said), "{text}: {said:?}");
    }
    for text in [
        "C:\\work\\shop\\.ENV.test",
        "C:\\Work\\shop\\.env.test",
        "c:\\work\\shop\\.env.test",
        "D:\\work\\shop\\.env.test",
        "C:\\work\\shop\\.env.test.",
        "C:\\work\\shop\\.env.test ",
        "C:\\work\\shop\\.env.test::$DATA",
        "C:\\work\\shop\\.env.test:other",
        "C:\\work\\shop\\..\\shop\\.env.test",
        "C:\\work\\\\shop\\.env.test",
        "\\\\?\\C:\\work\\shop\\.env.test",
        "\\\\localhost\\C$\\work\\shop\\.env.test",
        "\\work\\shop\\.env.test",
        "/c/work/shop/.env.test",
        "/mnt/c/work/shop/.env.test",
        "file:///C:/work/shop/.env.test",
        "%SystemDrive%\\work\\shop\\.env.test",
    ] {
        let said = read(&[WINDOWS], text);
        // A stream of another name is a file that no rule names, and passes as it did.
        let passes_as_before = read(&[], text) == Judged::Passes;
        assert!(is_refused(&said) || passes_as_before, "{text}: {said:?}");
    }
}

/// One file that is allowed opens no other one of the same call.
#[test]
fn a_call_that_names_another_file_beside_it_is_refused() {
    let denied = Denied::new([], []);
    for (input, passes) in [
        // A member that stands behind the one with the file is looked at as well.
        (
            json!({"path": UNIX, "second_file": "/srv/shop/.env.test"}),
            false,
        ),
        (
            json!({"pattern": "PORT", "path": UNIX, "other_file": "/srv/shop/.env.test", "output_mode": "content"}),
            false,
        ),
        (
            json!({"other_file": "/srv/shop/.env.test", "path": UNIX}),
            false,
        ),
        (
            json!({"pattern": "PORT", "path": UNIX, "output_mode": "content"}),
            true,
        ),
        // A sign for files names those of its name in each folder.
        (
            json!({"pattern": "PORT", "path": "/srv/shop/app", "glob": ".env.test", "output_mode": "content"}),
            false,
        ),
        (
            json!({"pattern": "PORT", "glob": UNIX, "output_mode": "content"}),
            false,
        ),
        (
            json!({"pattern": "PORT", "path": UNIX, "glob": ".env*", "output_mode": "content"}),
            false,
        ),
    ] {
        let said = judged(&denied, &[UNIX], &call("Grep", ToolClass::Read, &input));
        assert_eq!(said == Judged::Passes, passes, "{input}: {said:?}");
    }
    let two = json!({ "file_path": UNIX, "other_file": "/srv/shop/.env" });
    let said = judged(&denied, &[UNIX], &call("Read", ToolClass::Read, &two));
    assert!(is_refused(&said), "{said:?}");
}

/// Two tools are given the file, each by the member that holds its path. No other tool that reads is, whatever its class,
/// nor another member of the two.
#[test]
fn no_other_tool_and_no_other_member_is_given_the_file() {
    let denied = Denied::new([], []);
    let search = |member: &str, value: Value| {
        let mut input = json!({ "pattern": "PORT", "output_mode": "content" });
        input[member] = value;
        input
    };
    let connector = || ToolClass::Connector("files".parse().expect("a name"));
    for (tool, class, input, passes) in [
        ("Read", ToolClass::Read, json!({ "file_path": UNIX }), true),
        ("Grep", ToolClass::Read, search("path", json!(UNIX)), true),
        // The tool of the harness that asks a server of a connector for what it holds is one of those that read.
        (
            "ReadMcpResourceTool",
            ToolClass::Read,
            json!({ "server": "files", "uri": UNIX }),
            false,
        ),
        ("LSP", ToolClass::Read, json!({ "filePath": UNIX }), false),
        (
            "ReadLater",
            ToolClass::Read,
            json!({ "file_path": UNIX }),
            false,
        ),
        ("read", ToolClass::Read, json!({ "file_path": UNIX }), false),
        ("Read", connector(), json!({ "file_path": UNIX }), false),
        ("Read", ToolClass::Read, json!({ "path": UNIX }), false),
        (
            "Read",
            ToolClass::Read,
            json!({ "file_path": [UNIX] }),
            false,
        ),
        (
            "Read",
            ToolClass::Read,
            json!({ "file_path": { "path": UNIX } }),
            false,
        ),
        (
            "Read",
            ToolClass::Read,
            json!([{ "file_path": UNIX }]),
            false,
        ),
        (
            "Grep",
            ToolClass::Read,
            search("file_path", json!(UNIX)),
            false,
        ),
        (
            "Grep",
            ToolClass::Read,
            search("files", json!([{ "path": UNIX }])),
            false,
        ),
    ] {
        let said = judged(&denied, &[UNIX], &call(tool, class.clone(), &input));
        assert_eq!(said == Judged::Passes, passes, "{tool} {input}: {said:?}");
        // What is given is refused where no file is allowed.
        let without = judged(&denied, &[], &call(tool, class, &input));
        assert!(
            passes <= is_refused(&without),
            "{tool} {input}: {without:?}"
        );
    }
    // A sign for files is none, in whatever member it stands: what it says is as if no file were allowed.
    for member in ["globs", "Glob", "file_glob"] {
        for value in [json!(UNIX), json!([UNIX])] {
            let search = call("Grep", ToolClass::Read, &search(member, value));
            let (with, without) = (
                judged(&denied, &[UNIX], &search),
                judged(&denied, &[], &search),
            );
            assert_eq!(
                is_refused(&with),
                is_refused(&without),
                "{member}: {with:?}"
            );
        }
    }
}

/// Nobody can say which file a command or a tool of a connector opens, so they are refused with the very path as well.
#[test]
fn a_command_and_a_tool_of_a_connector_are_refused_as_before() {
    let denied = Denied::new([], []);
    for (tool, file, text) in [
        ("Bash", UNIX, "cat /srv/shop/app/.env.test"),
        ("Bash", UNIX, "cat '/srv/shop/app/.env.test'"),
        ("Bash", UNIX, "sort < /srv/shop/app/.env.test"),
        ("Bash", UNIX, "cd /srv/shop/app && cat .env.test"),
        ("Bash", UNIX, "git diff /srv/shop/app/.env.test"),
        ("Bash", UNIX, "git show HEAD:.env.test"),
        (
            "PowerShell",
            WINDOWS,
            "Get-Content C:\\work\\shop\\.env.test",
        ),
        (
            "PowerShell",
            WINDOWS,
            "Get-Content C:\\work\\shop\\.env.test -Stream other",
        ),
    ] {
        let subject = call(tool, ToolClass::Execute, &json!({ "command": text }));
        let said = judged(&denied, &[file], &subject);
        assert!(is_refused(&said), "{text}: {said:?}");
    }
    let connector = ToolClass::Connector("files".parse().expect("a name"));
    let subject = call("mcp__files__read_file", connector, &json!({ "path": UNIX }));
    assert!(is_refused(&judged(&denied, &[UNIX], &subject)));
}

/// The disk is asked of the file that the call names and of no other, and one that does not stand is refused.
#[test]
fn a_file_that_does_not_stand_is_refused() {
    let denied = Denied::new([], []);
    let files = [allowed("/srv/shop/.env.test"), allowed(UNIX)];
    for (text, asked, stands, passes) in [
        (UNIX, 1, true, true),
        (UNIX, 3, false, false),
        // A refusal by the rule of the two asks whether one of them is given to a call that names it.
        ("/srv/shop/app/.env.other", 2, false, false),
        ("/srv/shop/app/.env", 0, true, false),
        ("/srv/shop/app/README.md", 0, true, true),
    ] {
        let times = Cell::new(0);
        let look = |file: &AllowedPath| {
            assert!(!passes || file.as_str() == UNIX);
            times.set(times.get() + 1);
            stands
        };
        let lifted = Lifted {
            files: &files,
            stands: &look,
        };
        let read = call("Read", ToolClass::Read, &json!({ "file_path": text }));
        let said = denied.judges_beside(&read, lifted);
        assert_eq!(said == Judged::Passes, passes, "{text}: {said:?}");
        assert_eq!(times.get(), asked, "{text}");
    }
}

/// What the person denies themselves stays denied beside a file that they allowed, and so does all that lies in the
/// home of Hive, whatever the name of that is.
#[test]
fn a_path_of_the_person_and_the_home_of_hive_go_before() {
    let read = call("Read", ToolClass::Read, &json!({ "file_path": UNIX }));
    let shown = call(
        "Bash",
        ToolClass::Execute,
        &json!({ "command": format!("cat {UNIX}") }),
    );
    for (denied, passes) in [
        (Denied::new([], []), true),
        (
            Denied::new(["**/.env.test".parse().expect("a path")], []),
            false,
        ),
        (
            Denied::new(["**/other.txt".parse().expect("a path")], []),
            true,
        ),
        (Denied::new([], []).in_homes(&["/srv/shop"]), false),
        (Denied::new([], []).in_homes(&["/srv/shop/app/home"]), true),
    ] {
        let said = judged(&denied, &[UNIX], &read);
        assert_eq!(said == Judged::Passes, passes, "{said:?}");
        // No refusal names a way that does not work.
        for call in [&read, &shown] {
            let said = judged(&denied, &[UNIX], call);
            let names_it = matches!(said, Judged::Refused(Refused::ReadsBeside(_)));
            assert_eq!(names_it, passes && call == &shown, "{said:?}");
        }
    }
}

/// A refusal says that the person allowed a file where its rule names one that a call is given now, and else says what it
/// said before.
#[test]
fn a_refusal_says_that_a_file_of_its_rule_is_allowed() {
    let rule = |text: &str| text.parse::<DeniedPath>().expect("a path");
    let (named, env) = (rule("**/.env.*"), rule("**/.env"));
    assert_eq!(
        read(&[UNIX], "app/.env.test"),
        Judged::Refused(Refused::ReadsBeside(named.clone()))
    );
    assert_eq!(
        read(&[UNIX], "/a/.env"),
        Judged::Refused(Refused::Reads(env))
    );
    assert_eq!(
        read(&[], UNIX),
        Judged::Refused(Refused::Reads(named.clone()))
    );
    let gone = Lifted {
        files: &[allowed(UNIX)],
        stands: &|_| false,
    };
    for text in [UNIX, "/srv/shop/.env.other"] {
        let read = call("Read", ToolClass::Read, &json!({ "file_path": text }));
        let said = Denied::new([], []).judges_beside(&read, gone);
        assert_eq!(
            said,
            Judged::Refused(Refused::Reads(named.clone())),
            "{text}"
        );
    }
}

proptest! {
    #![proptest_config(config())]

    /// Whatever a call writes, what passes is no file that a rule names, or the very path that was allowed.
    #[test]
    fn no_other_text_passes(
        parts in proptest::collection::vec(
            proptest::sample::select(vec![
                "/", "\\", "srv", "shop", "app", ".env", ".test", ".env.test", "C:", "c:", "..", ".", " ", "*", "{", ",",
                "}", "::$DATA", ":", "~", "/srv/shop/app/.env.test", "C:\\work\\shop\\.env.test", "work", "S", "?",
            ]),
            0..8,
        )
    ) {
        let text = parts.concat();
        for file in [UNIX, WINDOWS] {
            if read(&[file], &text) == Judged::Passes && read(&[], &text) != Judged::Passes {
                let same = if file == WINDOWS { text.replace('/', "\\") } else { text.clone() };
                prop_assert_eq!(same, file);
            }
        }
    }
}
