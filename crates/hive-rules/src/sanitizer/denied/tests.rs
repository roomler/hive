//! What is refused and what passes, by the words of a call. No file is read, and no path here is that of
//! a real machine.

use hive_core::id::ExternalId;
use proptest::prelude::*;
use serde_json::json;

use super::*;

fn denied() -> Denied {
    Denied::new([], [])
}

fn reads(path: &str) -> Refused {
    Refused::Reads(path.parse().unwrap_or_else(|why| panic!("{path}: {why:?}")))
}

fn ran<'a>(words: &'a [&'a str], reads: &'a [&'a str]) -> Ran<'a> {
    Ran {
        program: words[0],
        words: &words[1..],
        reads,
        ..Ran::default()
    }
}

/// The input of a call as a harness gives it.
fn raw(input: &Value) -> Box<RawValue> {
    serde_json::value::to_raw_value(input).unwrap_or_else(|why| panic!("{why}"))
}

fn command(text: &str) -> Option<Refused> {
    let words: Vec<&str> = text.split(' ').collect();
    denied().command(ran(&words, &[]))
}

/// What is said to a call of the tool that runs `text`.
fn shell(tool: &str, text: &str) -> Option<Refused> {
    let input = json!({"command": text, "description": "cat .env"});
    why(denied().call(tool, &ToolClass::Execute, &raw(&input)))
}

/// Why a call is refused, or `None` where it passes.
fn why(judged: Judged) -> Option<Refused> {
    match judged {
        Judged::Refused(refused) => Some(refused),
        Judged::Passes => None,
        other => panic!("{other:?}"),
    }
}

/// The rule by which a call is refused, in words.
fn by(refused: Option<Refused>) -> Option<String> {
    refused.map(|refused| match refused {
        Refused::Reads(path) | Refused::ReadsBeside(path) => path.as_str().to_owned(),
        Refused::Runs(command) | Refused::Denied(command) => command,
    })
}

#[test]
fn a_file_that_holds_secrets_by_convention_is_denied_however_it_is_written() {
    for (path, by) in [
        (".env", "**/.env"),
        ("./.env", "**/.env"),
        ("app/.env", "**/.env"),
        ("app/other/../.env", "**/.env"),
        ("../.env", "**/.env"),
        ("/srv/app/.ENV", "**/.env"),
        ("C:\\work\\app\\.env", "**/.env"),
        ("file:///srv/app/.env", "**/.env"),
        (".env.local", "**/.env.*"),
        ("~/.ssh/id_ed25519", "**/id_ed25519"),
        ("tls/server.key", "**/*.key"),
        ("tls/server.pem", "**/*.pem"),
        ("~/.aws/credentials", "**/.aws/credentials"),
        ("$HOME/.npmrc", "~/.npmrc"),
        ("${HOME}/.npmrc", "~/.npmrc"),
        ("%USERPROFILE%\\.npmrc", "~/.npmrc"),
        ("$env:USERPROFILE\\.npmrc", "~/.npmrc"),
        ("/etc/shadow", "/etc/shadow"),
        ("/proc/self/environ", "/proc/*/environ"),
        ("/home/user/.gnupg/private-keys-v1.d/AB12.key", "**/*.key"),
        // The home by its whole path, on each system, and as a shell on Windows writes the drive.
        ("/home/ada/.npmrc", "~/.npmrc"),
        ("/Users/ada/.npmrc", "~/.npmrc"),
        ("/root/.npmrc", "~/.npmrc"),
        ("C:\\Users\\ada\\.npmrc", "~/.npmrc"),
        ("file:///C:/Users/ada/.npmrc", "~/.npmrc"),
        ("/d/Users/ada/.npmrc", "~/.npmrc"),
        ("/mnt/c/Users/ada/.npmrc", "~/.npmrc"),
        ("~ada/.npmrc", "~/.npmrc"),
        // What Windows leaves out behind a name.
        ("C:\\work\\.env ", "**/.env"),
        ("C:\\work\\.env. .", "**/.env"),
        ("C:\\work\\.env::$DATA", "**/.env"),
        // A sign for several files that names one of them by its text.
        (".env*", "**/.env"),
        ("**/.env*", "**/.env"),
        (".env.*", "**/.env.*"),
        ("{.env,.env.local}", "**/.env"),
        ("app/{a,b{.txt,.pem}}", "**/*.pem"),
        ("*.{pem,key}", "**/*.pem"),
        ("${HOME}/{.npmrc,.profile}", "~/.npmrc"),
        // The certificates and the examples are a few names, and no other.
        ("tls/ca-key.pem", "**/*.pem"),
        ("src/public.key", "**/*.key"),
        (".env.example.local", "**/.env.*"),
    ] {
        assert_eq!(denied().path(path), Some(reads(by)), "{path}");
    }
}

/// Each path that ships is named by a row, or stands in the count of those that only its own list may name.
#[test]
fn each_path_that_ships_is_denied() {
    let rows = [
        ("a/.env", "**/.env"),
        ("a/.env.local", "**/.env.*"),
        ("a/x.pem", "**/*.pem"),
        ("a/x.key", "**/*.key"),
        ("a/x.p12", "**/*.p12"),
        ("a/x.pfx", "**/*.pfx"),
        ("a/x.ppk", "**/*.ppk"),
        ("a/x.jks", "**/*.jks"),
        ("a/x.kdbx", "**/*.kdbx"),
        ("a/id_rsa", "**/id_rsa"),
        ("a/id_dsa", "**/id_dsa"),
        ("a/id_ecdsa", "**/id_ecdsa"),
        ("a/id_ecdsa_sk", "**/id_ecdsa_sk"),
        ("a/id_ed25519", "**/id_ed25519"),
        ("a/id_ed25519_sk", "**/id_ed25519_sk"),
        ("a/.gnupg/secring.gpg", "**/.gnupg/secring.gpg"),
        ("a/.netrc", "**/.netrc"),
        ("a/_netrc", "**/_netrc"),
        ("a/.pgpass", "**/.pgpass"),
        ("a/pgpass.conf", "**/pgpass.conf"),
        ("a/.my.cnf", "**/.my.cnf"),
        ("a/.pypirc", "**/.pypirc"),
        ("a/.git-credentials", "**/.git-credentials"),
        ("a/.vault-token", "**/.vault-token"),
        ("a/.aws/credentials", "**/.aws/credentials"),
        ("a/.azure/accessTokens.json", "**/.azure/accesstokens.json"),
        (
            "a/.azure/msal_token_cache.bin",
            "**/.azure/msal_token_cache.*",
        ),
        ("a/.docker/config.json", "**/.docker/config.json"),
        ("a/.kube/config", "**/.kube/config"),
        ("a/.config/gh/hosts.yml", "**/.config/gh/hosts.yml"),
        (
            "a/.config/gcloud/credentials.db",
            "**/.config/gcloud/credentials.db",
        ),
        ("a/.cargo/credentials", "**/.cargo/credentials"),
        ("a/.cargo/credentials.toml", "**/.cargo/credentials.toml"),
        (
            "a/.terraform.d/credentials.tfrc.json",
            "**/.terraform.d/credentials.tfrc.json",
        ),
        ("a/.hive/api.json", "**/.hive/api.json"),
        ("a/.hive/hook-key.json", "**/.hive/hook-key.json"),
        ("a/.hive/export.toml", "**/.hive/export.toml"),
        (
            "a/.hive/setup/claude/0123456789abcdef/before.json",
            "**/.hive/setup/claude/*/before.json",
        ),
        (
            "a/.hive/setup/claude/0123456789abcdef/after.json",
            "**/.hive/setup/claude/*/after.json",
        ),
        (
            "a/.hive/sessions/one/keeper.json",
            "**/.hive/sessions/*/keeper.json",
        ),
        ("a/.hive/vault/key.txt", "**/.hive/vault/key.txt"),
        ("~/.npmrc", "~/.npmrc"),
        ("/etc/shadow", "/etc/shadow"),
        ("/proc/1/environ", "/proc/*/environ"),
    ];
    for (path, by) in rows {
        assert_eq!(denied().path(path), Some(reads(by)), "{path}");
    }
    let others: Vec<&str> = (PATHS.iter().copied())
        .filter(|path| rows.iter().all(|(_, by)| by != path))
        .collect();
    assert_eq!(others.len(), 4, "{others:?}");
    for path in others {
        let written = path.replace("**", "a");
        assert_eq!(denied().path(&written), Some(reads(path)), "{path}");
    }
}

/// The files of a home of Hive that hold a token or a key are denied wherever it stands and whatever its name is,
/// and by no name of a file alone.
#[test]
fn the_keys_of_a_home_of_any_name_are_denied_by_their_whole_path() {
    let of = |homes: &[&str]| Denied::new([], []).in_homes(homes);
    let unix = of(&["/srv/Link", "/data/of-ada/", "/home/ada/hives/one"]);
    let windows = of(&["D:\\Hives\\one"]);
    let long = of(&["\\\\?\\D:\\Hives\\one"]);
    let plain = of(&["/var/folders/a/Home", "/tmp/one", "/etc/hive"]);
    let private = of(&[
        "/private/var/folders/a/Home",
        "/private/tmp/one",
        "/private/etc/hive",
    ]);
    for (denied, path, file) in [
        (&unix, "/srv/link/api.json", "api.json"),
        (&unix, "/data/of-ada/hook-key.json", "hook-key.json"),
        (&unix, "/data//x/../of-ada/./api.json", "api.json"),
        (&unix, "file:///data/of-ada/api.json", "api.json"),
        (&unix, "~/hives/one/vault/key.txt", "vault/key.txt"),
        (&unix, "$HIVE_HOME/api.json", "api.json"),
        (&unix, "${HIVE_HOME}/{api,hook-key}.json", "api.json"),
        (
            &unix,
            "/srv/link/sessions/one/keeper.json",
            "sessions/*/keeper.json",
        ),
        (
            &unix,
            "/srv/link/sessions/*/keeper.json",
            "sessions/*/keeper.json",
        ),
        (&windows, "d:/hives/ONE/api.json", "api.json"),
        (&long, "d:/hives/ONE/api.json", "api.json"),
        (&plain, "/private/var/folders/a/Home/api.json", "api.json"),
        (&plain, "/private/tmp/one/api.json", "api.json"),
        (&plain, "/private/etc/hive/api.json", "api.json"),
        (&plain, "/var/folders/a/Home/api.json", "api.json"),
        (&private, "/var/folders/a/Home/api.json", "api.json"),
        (&private, "/tmp/one/vault/key.txt", "vault/key.txt"),
        (&private, "/etc/hive/api.json", "api.json"),
        (&private, "/private/tmp/one/api.json", "api.json"),
        (&long, "\\\\?\\D:\\Hives\\one\\api.json", "api.json"),
        (&windows, "D:\\Hives\\one\\api.json", "api.json"),
        (&windows, "\\\\?\\D:\\Hives\\one\\api.json", "api.json"),
        (&windows, "/d/Hives/one/api.json", "api.json"),
        (&windows, "/mnt/d/Hives/one/api.json", "api.json"),
        (&windows, "/cygdrive/d/Hives/one/api.json", "api.json"),
        (&windows, "file:///D:/Hives/one/api.json", "api.json"),
        (&windows, "$env:HIVE_HOME\\vault\\key.txt", "vault/key.txt"),
        (&windows, "%HIVE_HOME%\\api.json", "api.json"),
        (&windows, "${env:HIVE_HOME}\\api.json", "api.json"),
        (&unix, "/srv/link/export.toml", "export.toml"),
        (&unix, "/srv/link/api.json.new", "api.json.new"),
        (&unix, "/srv/link/hook-key.json.new", "hook-key.json.new"),
        (
            &unix,
            "/srv/link/sessions/one/keeper.json.new",
            "sessions/*/keeper.json.new",
        ),
        (
            &unix,
            "/srv/link/setup/claude/0a/before.json",
            "setup/claude/*/before.json",
        ),
        (
            &unix,
            "/srv/link/setup/claude/0a/before.json.hive-new",
            "setup/claude/*/before.json.hive-new",
        ),
        (
            &unix,
            "/srv/link/setup/claude/0a/after.json",
            "setup/claude/*/after.json",
        ),
        (
            &unix,
            "/srv/link/setup/claude/0a/after.json.hive-new",
            "setup/claude/*/after.json.hive-new",
        ),
        (&unix, "/srv/link/vault/key.txt.new", "vault/key.txt.new"),
        (
            &unix,
            "/srv/link/vault/key.txt.77-1.new",
            "vault/key.txt.*.new",
        ),
    ] {
        let by = match denied.path(path) {
            Some(Refused::Reads(by)) => by,
            other => panic!("{path}: {other:?}"),
        };
        assert_eq!(by.as_str(), format!("<home of Hive>/{file}"), "{path}");
    }
    for (denied, path) in [
        (&unix, "api.json"),
        (&unix, "/srv/shop/api.json"),
        (&unix, "/srv/shop/sessions/one/keeper.json"),
        (&unix, "/srv/link/x/api.json"),
        (&unix, "/srv/link/sessions/keeper.json"),
        (&unix, "/srv/link/sessions/one/two/keeper.json"),
        (&unix, "/srv/link/sessions/one/tree.json"),
        (&unix, "/srv/link/sessions/one/session.json"),
        (&unix, "/srv/link/sessions/one/harness.err"),
        (&unix, "/srv/link/rules.toml"),
        (&unix, "/srv/link/setup/claude/0a/record.json"),
        (&unix, "/srv/link/setup/install.json"),
        (&unix, "/srv/shop/export.toml"),
        // The same place below the folder of another person, and on another drive.
        (&unix, "/home/bob/hives/one/api.json"),
        (&unix, "D:/Users/ada/hives/one/api.json"),
        (&unix, "/srv/link/vault/key.json"),
        (&unix, "/srv/link/api.json.md"),
        (&unix, "$HOME_OF_SHOP/api.json"),
        (&unix, "/private/srv/link/api.json"),
        (&of(&["/private/srv/one"]), "/srv/one/api.json"),
        (&windows, "C:/Hives/one/api.json"),
        (&windows, "/c/Hives/one/api.json"),
        (&of(&[]), "$HIVE_HOME/api.json"),
        (&of(&["hives/one"]), "hives/one/api.json"),
        (&of(&["hives/one"]), "$HIVE_HOME/api.json"),
    ] {
        assert_eq!(denied.path(path), None, "{path}");
    }
    // Where what ships names the file, its rule is the one that is said.
    let named = of(&["/home/ada/.hive"]);
    assert_eq!(
        named.path("/home/ada/.hive/api.json"),
        Some(reads("**/.hive/api.json"))
    );
}

#[test]
fn a_file_beside_a_secret_one_passes() {
    for path in [
        "",
        ".env.example",
        "app/.env.Sample",
        ".environment",
        "x.env",
        "src/env.rs",
        "~/.ssh/id_ed25519.pub",
        "~/.ssh/config",
        ".npmrc",
        "app/.npmrc",
        "etc/shadow",
        "/srv/etc/shadow",
        "/proc/1/status",
        "aws/credentials",
        ".env/readme.md",
        "keys.rs",
        ".env.local.example",
        ".env.production.example",
        ".env.test.sample",
        ".env.d.ts",
        "certs/ca.pem",
        "certs/fullchain.pem",
        "jwt-public.pem",
        "id.pub.pem",
        "/home/ada/work/.npmrc",
        "/srv/users/.npmrc",
        "/home/.npmrc",
        "{a,b}",
        "{.env",
        ".e*",
        "...",
    ] {
        assert_eq!(denied().path(path), None, "{path}");
    }
}

/// A path with many braces stands for more paths than anybody can look at, and is read to an end. The test has
/// few braces, so that it takes no memory of the machine if the bound is ever lost.
#[test]
fn a_path_of_many_braces_is_read_to_an_end() {
    assert_eq!(written(&"{a,b}".repeat(3)).count(), 8);
    assert_eq!(written(&"{a,b}".repeat(12)).count(), 32);
    let nested = format!("{}.env{}", "{a,".repeat(20), "}".repeat(20));
    assert_eq!(denied().path(&nested), Some(reads("**/.env")));
    // Those that nothing closes are read once, and what stands behind them is found all the same.
    let open = format!("{}{{b,.env}}", "{a,/".repeat(40));
    assert_eq!(denied().path(&open), Some(reads("**/.env")));
}

/// What a text with braces stands for, in the order in which a shell writes it.
#[test]
fn braces_are_read_as_a_shell_reads_them() {
    for (text, is) in [
        ("a", &["a"][..]),
        ("", &[""]),
        ("a,b}", &["a,b}"]),
        ("{a}", &["{a}"]),
        ("{}", &["{}"]),
        ("{a,b", &["{a,b"]),
        ("{a,b}", &["a", "b"]),
        ("x{a,}y", &["xay", "xy"]),
        ("{a,b}{1,2}", &["a1", "a2", "b1", "b2"]),
        ("{a{1,2},b}c", &["a1c", "a2c", "bc"]),
        ("{x{a,b}}", &["{xa}", "{xb}"]),
        ("{x,{a,b}", &["{x,a", "{x,b"]),
        ("{,{,c}}", &["", "", "c"]),
    ] {
        assert_eq!(paths::without_braces(text), is, "{text}");
    }
}

/// A word that has no sign of a path that ships can still be one that the person denies.
#[test]
fn a_word_without_a_sign_of_a_path_is_held_against_what_is_added() {
    for path in PATHS {
        let below = path.trim_start_matches("**/");
        assert!(below.contains(['.', '_', '/']), "{path}");
    }
    let added = Denied::new(["**/passwords".parse().expect("a path")], []);
    assert_eq!(added.path("passwords"), Some(reads("**/passwords")));
    assert_eq!(added.path("password"), None);
    assert_eq!(denied().path("passwords"), None);
}

#[test]
fn a_text_is_a_path_that_can_be_denied_or_says_why() {
    for (text, why) in [
        ("", NoPath::Length),
        ("**/a\nb", NoPath::Length),
        (".env", NoPath::Begins),
        ("app/.env", NoPath::Begins),
        ("*/.env", NoPath::Begins),
        ("**", NoPath::Every),
        ("**/*", NoPath::Every),
        ("/**", NoPath::Every),
        ("~/**/*", NoPath::Every),
        ("c:/*", NoPath::Every),
        ("**/a**", NoPath::Stars),
        ("**/../a", NoPath::Name),
        ("/a//b", NoPath::Name),
        ("**/a/", NoPath::Name),
    ] {
        assert_eq!(text.parse::<DeniedPath>(), Err(why), "{text}");
    }
    let long = format!("**/{}", "a".repeat(254));
    assert_eq!(long.parse::<DeniedPath>(), Err(NoPath::Length));
    // A home that has the name of a person is no sign that a file can use.
    assert_eq!("~ada/x".parse::<DeniedPath>(), Err(NoPath::Begins));
    let path: DeniedPath = "**/secret/*-key.*.txt".parse().expect("a path");
    assert_eq!(path.as_str(), "**/secret/*-key.*.txt");
    for (written, is) in [
        ("a/secret/my-key.old.txt", true),
        ("a/secret/-key..txt", true),
        ("a/secret/my-key.txt", false),
        ("a/secret/b/my-key.old.txt", false),
        ("a/secret/my-key.old.txt.gz", false),
    ] {
        let written = Written::of(written).expect("a path");
        assert_eq!(path.names(&written), is);
    }
}

#[test]
fn the_tool_of_the_harness_that_reads_is_refused_a_denied_path() {
    let connector = ToolClass::Connector("files".parse().expect("a name"));
    for (tool, class, input, refused) in [
        (
            "Read",
            ToolClass::Read,
            json!({"file_path": "/srv/app/.env"}),
            true,
        ),
        (
            "Read",
            ToolClass::Read,
            json!({"files": [{"path": "a"}, {"path": ".env"}]}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": ".env", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": ".env", "path": "src", "output_mode": "content"}),
            false,
        ),
        (
            "Read",
            ToolClass::Read,
            json!({"file_path": "/srv/app/.env.example"}),
            false,
        ),
        (
            "Read",
            ToolClass::Read,
            json!({"file_path": "C:\\work\\.env::$DATA"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "**/{.env,.env.local}", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "!**/.env", "output_mode": "content"}),
            false,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "path": ".env", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "path": ".env", "output_mode": "count"}),
            false,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "path": ".env", "output_mode": "files_with_matches"}),
            false,
        ),
        // It names the files alone where it is not told otherwise.
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "path": ".env", "glob": ".env*"}),
            false,
        ),
        // What a search is told counts at a search alone.
        (
            "Read",
            ToolClass::Read,
            json!({"file_path": ".env", "output_mode": "count"}),
            true,
        ),
        (
            "mcp__files__read_file",
            connector.clone(),
            json!({"path": ".env", "pattern": "x"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "*.ts,.env", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "*.ts .env", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "{*.ts,.env}", "output_mode": "content"}),
            true,
        ),
        (
            "Grep",
            ToolClass::Read,
            json!({"pattern": "x", "glob": "*.ts !.env", "output_mode": "content"}),
            false,
        ),
        (
            "Write",
            ToolClass::Write,
            json!({"file_path": ".env", "content": "A=1"}),
            false,
        ),
        (
            "mcp__files__read_file",
            connector.clone(),
            json!({"path": ".env"}),
            true,
        ),
        (
            "mcp__files__move_file",
            connector,
            json!({"path": ".env"}),
            false,
        ),
    ] {
        let answer = why(denied().call(tool, &class, &raw(&input)));
        assert_eq!(answer, refused.then(|| reads("**/.env")), "{tool} {input}");
    }
    // Half of a character beside the path, as a text that was cut ends with, hides nothing.
    let cut = r#"{"file_path":".env","said":"a\ud83d"}"#;
    let cut = RawValue::from_string(cut.to_owned()).expect("JSON");
    let refused = why(denied().call("Read", &ToolClass::Read, &cut));
    assert_eq!(refused, Some(reads("**/.env")));
}

#[test]
fn a_command_that_shows_a_denied_file_is_refused_and_one_that_uses_it_passes() {
    for text in [
        "cat .env",
        "cat -n app/.env",
        "head -5 .env README.md",
        "grep -v ^# .env",
        "sed -n 1,5p .env",
        "jq --rawfile x .env .",
        "less --lesskey-file=.env x",
        "strings .env",
        "tac .env",
        "tail -n +2 .env",
        "get-content .env",
        "type app\\.env",
        "cat .env*",
        "git show main:.env",
        "git --no-pager diff .env",
        "git blame .env",
        "grep -e x .env",
        "grep -f .env README.md",
    ] {
        assert_eq!(command(text), Some(reads("**/.env")), "{text}");
    }
    for text in [
        "cat .env.example",
        "cp .env.example .env",
        "rm .env",
        "source .env",
        ". .env",
        "docker run --env-file .env app",
        "node --env-file=.env app.js",
        "git add .env",
        "git check-ignore .env",
        "ls -la .env",
        "chmod 600 .env",
        "echo .env",
        "grep .env README.md",
        "rg -n .env src",
    ] {
        assert_eq!(command(text), None, "{text}");
    }
    // A shell writes three names here, and none of them is that of the file.
    assert_eq!(command("cat notes{1,.env,2}.md"), None);
    let given = denied().command(ran(&["wc", "-l"], &[".env"]));
    assert_eq!(given, None, "a count shows no value");
    let given = denied().command(ran(&["cat"], &[".env"]));
    assert_eq!(given, Some(reads("**/.env")));
}

/// Every program of the table shows a file that it is given, in the way that needs the fewest words.
#[test]
fn each_program_of_the_table_shows_a_file() {
    let plain = [
        "base32",
        "base64",
        "bat",
        "batcat",
        "cat",
        "column",
        "comm",
        "cut",
        "diff",
        "expand",
        "fmt",
        "fold",
        "gc",
        "get-content",
        "head",
        "hexdump",
        "import-csv",
        "ipcsv",
        "less",
        "more",
        "nano",
        "nl",
        "nvim",
        "od",
        "paste",
        "pr",
        "rev",
        "sdiff",
        "sort",
        "strings",
        "tac",
        "tail",
        "tr",
        "type",
        "uniq",
        "vi",
        "view",
        "vim",
        "vimdiff",
        "wdiff",
        "xargs",
        "xxd",
        "zcat",
    ];
    let told = [
        "ack",
        "ag",
        "awk",
        "egrep",
        "fgrep",
        "findstr",
        "gawk",
        "grep",
        "gsed",
        "jq",
        "mawk",
        "nawk",
        "rg",
        "sed",
        "select-string",
        "sls",
        "yq",
        "zgrep",
    ];
    let git = ["annotate", "blame", "cat-file", "diff", "show"];
    let mut rows: Vec<(String, String)> = Vec::new();
    for name in plain {
        rows.push((name.to_owned(), format!("{name} .env")));
    }
    for name in told {
        rows.push((name.to_owned(), format!("{name} x .env")));
        assert_eq!(command(&format!("{name} .env x")), None, "{name}");
    }
    for name in git {
        rows.push((format!("git {name}"), format!("git {name} .env")));
    }
    rows.push(("git log".to_owned(), "git log -p .env".to_owned()));
    rows.push(("git grep".to_owned(), "git grep x .env".to_owned()));
    rows.push(("cmp".to_owned(), "cmp -l .env b".to_owned()));
    rows.push(("hive sanitize".to_owned(), "hive sanitize .env".to_owned()));
    for (name, text) in &rows {
        assert_eq!(command(text), Some(reads("**/.env")), "{name}");
    }
    let mut named: Vec<&str> = rows.iter().map(|(name, _)| name.as_str()).collect();
    named.sort_unstable();
    let mut table: Vec<&str> = programs::SHOWS
        .iter()
        .flat_map(|row| row.names)
        .copied()
        .collect();
    table.sort_unstable();
    assert_eq!(named, table);
}

/// Commands of daily work in a shell of POSIX, each with the rule that refuses it, or an empty one where it
/// passes. The next one that somebody meets is a row.
#[test]
fn a_command_of_a_shell_is_refused_where_it_shows_a_secret() {
    const ENV: &str = "**/.env";
    for (rule, text) in [
        // Git, before whose command options stand.
        (ENV, "git show HEAD~3:app/.env"),
        (ENV, "git show :.env"),
        (ENV, "git -C app show HEAD:.env"),
        (ENV, "git -C /srv/app diff .env"),
        (ENV, "git -c core.pager=cat show HEAD:.env"),
        (ENV, "git --git-dir=/srv/app/.git show HEAD:.env"),
        (ENV, "git --git-dir /srv/app/.git --no-pager show HEAD:.env"),
        (ENV, "git --work-tree /srv/app show HEAD:.env"),
        (ENV, "git --namespace a show HEAD:.env"),
        (ENV, "git --config-env a=B show HEAD:.env"),
        // A file of a commit is shown whole, whatever is said of the commit.
        (ENV, "git show --stat HEAD:.env"),
        (ENV, "git show --stat :.env"),
        (ENV, "git show --stat -p HEAD -- .env"),
        ("", "git show --stat HEAD -- .env"),
        ("", "git show --name-only HEAD -- .env"),
        ("", "git show --stat HEAD -- ':!.env'"),
        ("", "git show --stat HEAD:README.md"),
        (ENV, "git diff HEAD -- .env"),
        (ENV, "git diff --stat -p .env"),
        (ENV, "git log -p -- .env"),
        (ENV, "git log -S DB_PASSWORD -- .env"),
        (ENV, "git grep DB_ -- .env"),
        ("", "git log --oneline -- .env"),
        ("", "git log --all --full-history -- .env"),
        ("", "git log --diff-filter=A --name-only -- '*.pem'"),
        ("", "git diff --stat HEAD~1 -- .env"),
        ("", "git diff --name-only -- server.pem"),
        ("", "git diff --name-status -- .env"),
        ("", "git diff --quiet -- .env"),
        ("", "git diff -- . ':!.env'"),
        ("", "git diff -- . ':(exclude)*.pem'"),
        ("", "git cat-file -e HEAD:.env"),
        // It masks what it knows, and prints the rest of the file.
        (ENV, "hive sanitize .env"),
        ("", "hive sanitize --check .env"),
        ("", "git grep -n '\\.env'"),
        ("", "git grep -n \"process\\.env\" -- src"),
        ("", "git grep -l DB_ -- .env"),
        ("", "git rm --cached .env"),
        ("", "git check-ignore -v .env"),
        // What a search looks for is no file, wherever it stands, and neither is what it leaves out.
        (ENV, "grep DATABASE_URL .env"),
        (ENV, "grep -A 3 DB_ .env"),
        (ENV, "grep -nA3 DB_ .env"),
        (ENV, "grep -e DB_ -e API_ .env"),
        (ENV, "grep -eDB_ .env"),
        (ENV, "grep -rn DATABASE_URL . --include='.env*'"),
        (ENV, "grep DB_ < .env"),
        (ENV, "rg DB_ .env"),
        (ENV, "rg DB_ -g '.env*'"),
        ("", "grep -rn \"process\\.env\" src"),
        ("", "grep -A 3 \"process\\.env\" src/config.ts"),
        ("", "grep -rn -A 2 -B 2 \"process\\.env\" src"),
        ("", "grep -C 3 '\\.env' README.md"),
        ("", "grep -m 1 '\\.env' README.md"),
        ("", "grep -rn -e \"process\\.env\" src"),
        ("", "grep -n -e '\\.env' -e '\\.pem' .gitignore"),
        ("", "grep -rn --include '*.ts' \"process\\.env\" src"),
        ("", "grep -rn --include='*.ts' \"process\\.env\" src"),
        ("", "grep -rn x --exclude=.env ."),
        ("", "grep -rn x --exclude .env ."),
        ("", "grep -rn x --exclude='*.pem' ."),
        (
            "",
            "grep -rn x --exclude-dir=.env --exclude-dir=node_modules .",
        ),
        ("", "rg -t ts \"process\\.env\" src"),
        ("", "rg -g '*.ts' \"process\\.env\" src"),
        ("", "rg -C 3 \"process\\.env\" src"),
        ("", "rg -n -A 5 '\\.env' docs"),
        ("", "rg -e 'process\\.env' src"),
        ("", "rg TODO -g '!*.pem'"),
        ("", "rg --hidden TODO -g '!.env'"),
        ("", "awk '/\\.env/ {print}' README.md"),
        ("", "awk -F ',' '/\\.env/ {print}' README.md"),
        ("", "sed -n '/process\\.env/p' src/a.ts"),
        ("", "sed -e 's/config/.env/' README.md"),
        ("", "jq '.env' package.json"),
        ("", "jq --arg name prod '.env' config.json"),
        ("", "jq --arg k v -r '.env[$k]' config.json"),
        ("", "yq e '.env' values.yaml"),
        ("", "yq eval '.env' values.yaml"),
        ("", "yq -o json '.env' values.yaml"),
        (
            "",
            "kubectl get deploy web -o json | jq '.spec.containers[0].env'",
        ),
        (ENV, "awk -F= '{print $2}' .env"),
        (ENV, "awk -F = '{print $2}' .env"),
        (ENV, "sed 's/=.*//' .env"),
        (ENV, "sed -ne 1,5p .env"),
        (ENV, "yq '.a' .env"),
        (ENV, "jq --slurpfile a .env . b.json"),
        // What says whether, where or how often shows nothing, and neither does what writes.
        ("", "grep -q '^DATABASE_URL=' .env"),
        // What goes into a file is shown by nobody.
        ("", "tr -d '\\r' < .env > .env.unix"),
        ("", "cat .env >> all"),
        ("", "env > /tmp/a"),
        ("", "sort -o .env .env"),
        ("", "sort --output=.env .env"),
        ("", "sort -u -o.env .env"),
        (ENV, "sort -k 2 .env"),
        // The letter behind `-t` stands between two fields.
        (ENV, "sort -to .env"),
        (ENV, "cat .env > /dev/stdout"),
        (ENV, "cat .env > /dev/stderr"),
        (ENV, "cat .env > a > /dev/tty"),
        (ENV, "cat .env >&2"),
        (ENV, "cat .env 2> /dev/null"),
        (ENV, "cat .env | sort > a"),
        ("env", "env 2>/dev/null"),
        // The programs that were missed.
        (ENV, "sdiff .env a"),
        (ENV, "vimdiff a .env"),
        (ENV, "expand .env"),
        (ENV, "fmt .env"),
        // A variable whose name says that it is a secret.
        ("echo $NAME", "echo $GITHUB_TOKEN"),
        ("echo $NAME", "echo \"it is $DB_PASSWORD.\""),
        ("echo $NAME", "source .env && echo \"${DB_PASSWORD}\""),
        ("echo $NAME", "echo ${DB_PASSWORD:-none}"),
        ("echo $NAME", "echo ${GITHUB_TOKEN:0:4}"),
        ("echo $NAME", "echo ${GITHUB_TOKEN:+$GITHUB_TOKEN}"),
        ("echo $NAME", "echo $GITHUB_TOKEN >&2"),
        ("echo $NAME", "echo $GITHUB_TOKEN | base64"),
        ("echo $NAME", "echo $GITHUB_TOKEN | tee a"),
        (
            "echo $NAME",
            "echo \"A=$GITHUB_TOKEN\" | sudo tee -a /etc/a.env",
        ),
        (
            "echo $NAME",
            "echo $GITHUB_TOKEN |& LC_ALL=C command sed 's/a/b/'",
        ),
        ("echo $NAME", "echo $GITHUB_TOKEN | (cat)"),
        // The program behind a pipe is none of those that a substitution among its words runs.
        ("echo $NAME", "echo \"A=$DB_PASSWORD\" | tee \"$(mktemp)\""),
        (
            "echo $NAME",
            "echo \"A=$DB_PASSWORD\" | sudo tee -a \"$(pwd)/.env\"",
        ),
        (
            "echo $NAME",
            "echo \"A=$DB_PASSWORD\" | tee -a \"$(git rev-parse --show-toplevel)/.env\"",
        ),
        ("echo $NAME", "echo \"$DB_PASSWORD\" | tee `mktemp`"),
        ("echo $NAME", "echo \"$DB_PASSWORD\" | sed \"s/a/$(date)/\""),
        ("echo $NAME", "echo \"$DB_PASSWORD\" | A=$(date) cat"),
        (
            "",
            "echo \"$REGISTRY_TOKEN\" | docker login -u \"$(cat user.txt)\" --password-stdin",
        ),
        (
            "",
            "echo \"$REGISTRY_TOKEN\" | docker login -u $(jq -r .user c.json) --password-stdin",
        ),
        ("echo $NAME", "echo $GITHUB_TOKEN >& 2"),
        (
            "",
            "echo $GITHUB_TOKEN | sudo docker login --password-stdin",
        ),
        ("echo $NAME", "echo $GITHUB_TOKEN:+a"),
        (ENV, "cat .env >& 2"),
        (ENV, "cat .env > /dev/fd/1"),
        (ENV, "cat .env > /dev/fd/2"),
        (ENV, "cat .env > -"),
        ("echo $NAME", "echo $GITHUB_TOKEN || true"),
        ("printf $NAME", "printf '%s\\n' \"$DB_PASSWORD\""),
        ("print $NAME", "print $API_KEY"),
        ("cat <<< $NAME", "cat <<< \"$DB_PASSWORD\""),
        ("base64 <<< $NAME", "base64 <<<$DB_PASSWORD"),
        ("declare -p NAME", "declare -p GITHUB_TOKEN"),
        ("", "echo $PATH $PWD $KEY $MONKEY $MAX_TOKENS"),
        (
            "",
            "echo ${GITHUB_TOKEN:+set} ${GITHUB_TOKEN+set} ${#GITHUB_TOKEN}",
        ),
        ("", "[ -n \"$GITHUB_TOKEN\" ] && echo set"),
        ("", "test -z \"$GITHUB_TOKEN\""),
        ("", "echo \"A=$DB_PASSWORD\" >> .env"),
        ("", "printf %s \"$DB_PASSWORD\" > a"),
        (
            "",
            "echo \"$REGISTRY_TOKEN\" | docker login -u a --password-stdin",
        ),
        ("echo $NAME", "echo \"$REGISTRY_TOKEN\" | cat.exe"),
        ("", "echo \"$REGISTRY_TOKEN\" | wc -c"),
        ("", "docker login --password-stdin <<< \"$REGISTRY_TOKEN\""),
        (
            "",
            "curl -H \"Authorization: Bearer $GITHUB_TOKEN\" https://example.com",
        ),
        ("", "cat <<< \"$HOME\""),
        ("", "grep -qxF \".env\" .gitignore"),
        ("", "grep -c '' .env"),
        ("", "grep -q DB_ < .env"),
        ("", "grep -rl API_KEY .env .env.local"),
        ("", "grep -L API_KEY .env"),
        ("", "rg --files --hidden -g '.env*'"),
        ("", "rg -l DATABASE_URL -g '.env*'"),
        ("", "sed -i 's/^PORT=.*/PORT=8080/' .env"),
        ("", "sed -i '' -e 's/^PORT=.*/PORT=8080/' .env"),
        ("", "sed -i.bak 's/A/B/' .env"),
        ("", "echo \"PORT=1\" | tee -a .env"),
        ("", "tee .env <<'EOF' > /dev/null\nPORT=1\nEOF"),
        ("", "cmp .env .env.bak"),
        ("", "diff -q .env .env.bak"),
        ("", "wc -l .env"),
        ("", "sha256sum .env"),
        ("", "cat .env.example > .env"),
        (ENV, "diff .env.example .env"),
        // Files by a sign that names one of them, and the home by its whole path.
        (ENV, "cat .env{,.local}"),
        ("**/.env.*", "cat .env.local .gitignore"),
        ("~/.npmrc", "cat /home/ada/.npmrc"),
        ("~/.npmrc", "cat ~ada/.npmrc"),
        ("/proc/*/environ", "xargs -0 -n1 < /proc/self/environ"),
        ("/proc/*/environ", "tr '\\0' '\\n' < /proc/$$/environ"),
        ("", "cat certs/ca.pem"),
        ("", "cat .env.local.example"),
        // The environment, whole or the secrets of it by their names.
        ("env", "env -C dir"),
        ("env", "env --chdir dir"),
        ("env", "env -C dir -u A"),
        ("", "env -C dir make"),
        ("printenv", "printenv -0"),
        ("printenv", "printenv PATH GITHUB_TOKEN"),
        ("printenv", "printenv PGPASSWORD"),
        ("printenv", "printenv SERVICE_API_KEY"),
        ("printenv", "printenv MYSQL_PWD"),
        ("", "printenv PATH"),
        ("", "printenv HOME PWD"),
        ("", "printenv HTTP_PROXY MAX_OUTPUT_TOKENS"),
        ("", "printenv --version"),
        // It loads the file and shows nothing. No list can tell that from a line that prints it.
        (ENV, "export $(grep -v '^#' .env | xargs)"),
        ("", "set -a; source .env; set +a"),
        // What no list of words sees, as the page says.
        ("", "cat .e*"),
        ("", "cat .en?"),
        ("", "find . -name .env | xargs cat"),
        ("", "git ls-files | xargs grep -n 'process\\.env'"),
        ("", "find . -name '*.md' | xargs grep -l '\\.env'"),
        (ENV, "echo A | xargs -I X grep X .env"),
        ("", "for f in .env; do cat $f; done"),
        ("", "grep -r DATABASE_URL ."),
        ("", "python3 -c \"print(open('.env').read())\""),
    ] {
        let expected = (!rule.is_empty()).then(|| rule.to_owned());
        assert_eq!(by(shell("Bash", text)), expected, "{text}");
    }
}

/// The same for PowerShell.
#[test]
fn a_command_of_powershell_is_refused_where_it_shows_a_secret() {
    const ENV: &str = "**/.env";
    for (rule, text) in [
        (ENV, "Get-Content -Path .env"),
        (ENV, "Get-Content -Path:.env"),
        (ENV, "Get-Content -LiteralPath \"C:\\w\\.env\""),
        (ENV, "Get-Content .env,.env.local"),
        (ENV, "Get-Content .env -Tail 3 -Encoding utf8"),
        (ENV, "Select-String -Path .env -Pattern 'DB_'"),
        (ENV, "Select-String -Pattern 'DB_' -Path .env"),
        (ENV, "Select-String -Patt DB_ .env"),
        (ENV, "sls DB_ .env"),
        (ENV, "foreach ($l in Get-Content .env) { $l }"),
        (ENV, "Get-Content .env | Select-Object -First 3"),
        (ENV, "Get-Content .env | ForEach-Object { $_ }"),
        (ENV, "Get-Content .env | Set-Content a -PassThru"),
        (ENV, "Select-String a .env | Set-Content a"),
        (ENV, "Get-Content .env; Set-Content a 'b'"),
        (ENV, "Get-Content .env; Get-Content a | Set-Content b"),
        (ENV, "Get-Content .env | Set-Content a | Select-Object b"),
        (
            ENV,
            "Get-Content .env | % { [Environment]::SetEnvironmentVariable('A', $_); Write-Host $_ }",
        ),
        (ENV, "Get-Content .env | Select-String '| Set-Content a'"),
        (ENV, "Get-Content .env | Select-String a`| Set-Content b"),
        (
            ENV,
            "Get-Content .env | % { [Environment]::SetEnvironmentVariable('A', $_); echo $_ }",
        ),
        (
            ENV,
            "Get-Content .env | % { [Environment]::SetEnvironmentVariable('A', $_); Write-Output $_ }",
        ),
        (ENV, "Get-Content .env | Tee-Object b | Set-Content a"),
        (ENV, "Get-Content .env | Out-Host | Set-Content a"),
        (ENV, "Get-Content .env || Set-Content a b"),
        (ENV, "Get-Content .env > con"),
        (ENV, "Get-Content .env > CON:"),
        (
            "",
            "Get-Content .env | Where-Object { $_ -ne \"a`\"|\" } | Set-Content b",
        ),
        ("", "Get-Content .env | Set-Content b"),
        ("", "Get-Content .env > b"),
        (
            "",
            "(Get-Content .env) -replace 'A=.*;|b', 'A=1' | Set-Content .env",
        ),
        (
            "",
            "(gc .env -Raw).Replace('a', 'b') |\n  Out-File .env -Encoding utf8",
        ),
        (
            "",
            "Get-Content .env | Where-Object { $_ -notmatch '^#' } | ForEach-Object { $n, $v = $_ -split '=', 2; [Environment]::SetEnvironmentVariable($n, $v) }",
        ),
        (
            "",
            "gc .env | %{ if ($_ -match '^(\\w+)=(.*)$') { [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process') } }",
        ),
        ("$env:NAME", "$env:GITHUB_TOKEN"),
        ("$env:NAME", "\"${env:GITHUB_TOKEN}\""),
        ("$env:NAME", "$env:GITHUB_TOKEN | Out-String"),
        ("$env:NAME", "cd a; $env:DB_PASSWORD; ls"),
        ("echo $NAME", "echo $env:GITHUB_TOKEN"),
        ("write-output $NAME", "Write-Output $Env:DB_PASSWORD"),
        (
            "write-host $NAME",
            "Write-Host \"it is ${env:DB_PASSWORD}\"",
        ),
        (
            "GetEnvironmentVariable",
            "[Environment]::GetEnvironmentVariable('DB_PASSWORD')",
        ),
        (
            "GetEnvironmentVariable",
            "[System.Environment]::GetEnvironmentVariable(\"API_KEY\", 'User')",
        ),
        ("", "[Environment]::GetEnvironmentVariable('PATH')"),
        (
            "",
            "$env:GITHUB_TOKEN = [Environment]::GetEnvironmentVariable('GITHUB_TOKEN', 'User')",
        ),
        ("", "$t = $env:GITHUB_TOKEN"),
        ("", "$env:GITHUB_TOKEN = 'a'"),
        ("", "if ($env:GITHUB_TOKEN) { 'yes' }"),
        ("", "$env:GITHUB_TOKEN -ne $null"),
        ("", "$env:GITHUB_TOKEN | docker.exe login --password-stdin"),
        ("", "$env:PATH"),
        ("", "Write-Host $env:USERNAME"),
        ("", "Write-Output $env:DB_PASSWORD | Out-Null"),
        (ENV, "$x = gc .env -Raw"),
        (ENV, "findstr /i DB_ .env"),
        (ENV, "findstr /sinc:DB_ .env"),
        ("~/.npmrc", "Get-Content C:\\Users\\ada\\.npmrc"),
        ("get-childitem env:", "Get-ChildItem Env:"),
        ("get-childitem env:", "Get-ChildItem -Path Env:\\"),
        ("get-item env:", "Get-Item Env:*"),
        ("get-item env:", "Get-Item Env:DB_PASSWORD"),
        ("gi env:", "gi env:DB_PASSWORD"),
        ("ls env:", "ls env:"),
        ("", "Get-ChildItem Env:PATH"),
        ("", "(Get-Item Env:PATH).Value"),
        ("", "Test-Path Env:DB_PASSWORD"),
        ("", "Select-String -Path src\\*.ts -Pattern 'process\\.env'"),
        ("", "Select-String -Pattern 'process\\.env' -Path src\\*.ts"),
        ("", "Select-String -Quiet DB_ .env"),
        ("", "sls 'process\\.env' src\\*.ts"),
        ("", "Select-String src\\*.ts -Patt 'process\\.env'"),
        ("", "Get-ChildItem -Recurse | Select-String 'process\\.env'"),
        ("", "Get-Content * -Exclude .env"),
        ("", "findstr /s /n \"\\.env\" *.md"),
        ("", "findstr /s /n /c:\"\\.env\" *.md"),
        ("", "findstr /sinc:\"\\.env\" *.md"),
        ("", "findstr /m DB_ .env"),
        ("", "Copy-Item .env.example .env"),
        ("", "Set-Content .env 'A=1'"),
        ("", "[IO.File]::ReadAllText('.env')"),
    ] {
        let expected = (!rule.is_empty()).then(|| rule.to_owned());
        assert_eq!(by(shell("PowerShell", text)), expected, "{text}");
    }
}

/// PowerShell prints each value that nothing takes, so a variable of a secret is refused by where it stands,
/// whatever follows it.
#[test]
fn a_variable_of_a_secret_is_refused_in_powershell_where_its_value_is_printed() {
    for text in [
        // With it a statement begins, also one in a block.
        "$env:DB_PASSWORD",
        "${env:DB_PASSWORD}",
        "$dbPassword",
        "$env:DB_PASSWORD.Substring(0,4)",
        "$env:DB_PASSWORD[0..3]",
        "$env:DB_PASSWORD | Format-List",
        "$env:DB_PASSWORD | fl",
        "$env:DB_PASSWORD | docker login --password-stdin | Out-Host",
        "$env:DB_PASSWORD -replace 'a', 'b'",
        "$env:DB_PASSWORD, $env:PATH",
        "if ($a) { $env:DB_PASSWORD } else { 'b' }",
        "if ($a) { 'b' } else { $env:DB_PASSWORD }",
        "1 | % { $env:DB_PASSWORD }",
        "$a = 1; $env:DB_PASSWORD",
        // With a string that holds it, and with a parenthesis that does.
        "\"DB_PASSWORD=$env:DB_PASSWORD\"",
        "\"postgres://a:$env:DB_PASSWORD@b/c\"",
        "\"it is $($env:DB_PASSWORD)\"",
        "@\"\nit is $env:DB_PASSWORD\n\"@",
        "@\"\nit is $($env:DB_PASSWORD)\n\"@",
        "($env:DB_PASSWORD)",
        "($env:DB_PASSWORD).Length",
        "('a' + $env:DB_PASSWORD) | fl",
        "([string]$env:DB_PASSWORD)",
        "@($env:DB_PASSWORD)",
        "$($env:DB_PASSWORD)",
        "[Environment]::GetEnvironmentVariable('DB_PASSWORD').Substring(0,4)",
        "([Environment]::GetEnvironmentVariable('DB_PASSWORD'))",
        // Anywhere among the words of a command that prints.
        "Write-Host \"DB_PASSWORD: $($env:DB_PASSWORD)\"",
        "echo \"DB_PASSWORD: $($env:DB_PASSWORD)\"",
        "Write-Output \"DB_PASSWORD: $($env:DB_PASSWORD)\"",
        "Write-Host ($env:DB_PASSWORD)",
        "Write-Host ('a' + $env:DB_PASSWORD)",
        "Write-Host ('a') $env:DB_PASSWORD",
        "Write-Host ('a').Length ($env:DB_PASSWORD)",
        "Write-Host \"$([Environment]::GetEnvironmentVariable('DB_PASSWORD'))\"",
        "Write-Host ([string]::Join('', $env:DB_PASSWORD))",
        // A string that begins with a variable assigns nothing.
        "\"$name = $env:DB_PASSWORD\"",
        "\"$n=$($env:DB_PASSWORD)\"",
        "\"$env:DB_HOST;User=$env:DB_USER;Password=$env:DB_PASSWORD\"",
        "Write-Host (\"$n = $env:DB_PASSWORD\")",
        "Write-Host (\"$n = \" + $env:DB_PASSWORD)",
        "\"$n = $env:DB_PASSWORD\" | fl",
        // The method behind an operator.
        "Write-Host (\"DB: \" + [Environment]::GetEnvironmentVariable('DB_PASSWORD','User'))",
        "(\"DB: {0}\" -f [Environment]::GetEnvironmentVariable('DB_PASSWORD'))",
        "Write-Host (\"$a \" + ('b') + [System.Environment]::GetEnvironmentVariable('API_KEY'))",
        "Write-Host \"DB: $('a' + [Environment]::GetEnvironmentVariable('DB_PASSWORD'))\"",
        // An operator that says yes or no, and beside it what gives the value.
        "($env:DB_PASSWORD -ne $null ? $env:DB_PASSWORD : 'a')",
        "($env:A -ne $null ? $env:DB_PASSWORD : 'a')",
        "(-not $env:DB_USER, $env:DB_PASSWORD)",
        "(-not $env:DB_USER,$env:DB_PASSWORD)",
        "(!${env:DB_USER}?$env:DB_PASSWORD:'a')",
        "Write-Host ('a') $b -ne $env:DB_PASSWORD",
        "(\"a\",$env:DB_PASSWORD -ne 'b')",
        "($env:DB_PASSWORD,'a' -ne 'b')",
        "([bool]$env:DB_USER,$env:DB_PASSWORD)",
        "($env:DB_PASSWORD -replace 'a')",
        "Write-Host (\"-not\" + $env:DB_PASSWORD)",
        "Write-Host ('a') -ne $env:DB_PASSWORD",
        "Write-Host -not $env:DB_PASSWORD",
        "(\"[bool]$env:DB_PASSWORD\")",
        "(\"!$env:DB_PASSWORD\")",
        "([bool][Environment]::GetEnvironmentVariable('A') + [Environment]::GetEnvironmentVariable('API_KEY'))",
        // A yes or no that only chooses the value.
        "($env:DB_PASSWORD -ne $null) ? $env:DB_PASSWORD : 'none'",
        "([bool]$env:DB_PASSWORD) ? \"pw $env:DB_PASSWORD\" : 'none'",
        "([bool]$env:DB_PASSWORD)?$env:DB_PASSWORD:'none'",
        "(-not $env:DB_PASSWORD) ? 'unset' : $env:DB_PASSWORD",
        "($env:DB_PASSWORD -ne $null).Equals(1) ? $env:DB_PASSWORD : 'a'",
        "($env:DB_PASSWORD -ne $null) ? 'a' : ('b' + $env:DB_PASSWORD)",
        "($env:DB_PASSWORD -ne $null) ?\n$env:DB_PASSWORD :\n'a'",
        "($env:DB_PASSWORD -ne $null) ? 'a' :\n$env:DB_PASSWORD",
        "$env:DB_PASSWORD -ne $null ? $env:DB_PASSWORD : 'none'",
        "[bool][Environment]::GetEnvironmentVariable('DB_PASSWORD') ? [Environment]::GetEnvironmentVariable('DB_PASSWORD') : 'no'",
        // Of a list an operator gives back what it finds.
        "Write-Host ($passwords -ne $null)",
        "($secrets -like '*')",
        "\"all $($passwords -ne '')\"",
        "($found -eq $env:DB_PASSWORD)",
        "([string[]]$env:DB_PASSWORD -ne $null)",
        "($env:DB_PASSWORD[0..9] -ne 'a')",
        "(\"$env:DB_PASSWORD\"[0..9] -ne 'a')",
        "Write-Warning $env:DB_PASSWORD",
        "Write-Verbose $env:DB_PASSWORD -Verbose",
        "Write-Output $env:DB_PASSWORD | Out-Default",
        "Write-Output $env:DB_PASSWORD | Tee-Object a",
        "$a = Write-Host $env:DB_PASSWORD",
        "Write-Host $env:DB_PASSWORD | Out-Null",
        "Write-Output $env:DB_PASSWORD | Format-List",
        "if ($a) { Write-Host \"b $env:DB_PASSWORD\" }",
    ] {
        assert!(by(shell("PowerShell", text)).is_some(), "{text}");
        let within = format!("pwsh -NoProfile -c '{}'", text.replace('\'', "'\\''"));
        assert!(by(shell("Bash", &within)).is_some(), "{within}");
    }
    // A pipe is read as far as a few KB, and what nobody read to its end is refused.
    let long = format!("$env:DB_PASSWORD | a --password-stdin {}", "b".repeat(5000));
    assert!(by(shell("PowerShell", &format!("{long} | Out-Host"))).is_some());
    // So is a line behind a yes or no, but of what stands in the next one nothing chooses.
    let (is, more) = ("($env:DB_PASSWORD -ne $null)", "b".repeat(5000));
    assert!(by(shell("PowerShell", &format!("{is}; a '{more}'"))).is_some());
    assert_eq!(by(shell("PowerShell", &format!("{is}\na '{more}'"))), None);
    for text in [
        // A variable takes it, a condition asks it, and an operator says yes or no.
        "$a = $env:DB_PASSWORD",
        "$a = \"b $env:DB_PASSWORD\"",
        "$a = \"b $($env:DB_PASSWORD)\"",
        "$a = ($env:DB_PASSWORD).Length",
        "$a = $env:DB_PASSWORD | Select-Object -First 1",
        "$a = if ($b) { $env:DB_PASSWORD } else { 'c' }",
        "$a = [Environment]::GetEnvironmentVariable('DB_PASSWORD')",
        "$a = Write-Output $env:DB_PASSWORD",
        "$env:DB_PASSWORD='a'",
        "$env:DB_PASSWORD += 'a'",
        "$env:PGPASSWORD = $env:DB_PASSWORD; psql -c 'select 1'",
        "if ($env:DB_PASSWORD) { 'set' } else { 'not set' }",
        "if (-not $env:DB_PASSWORD) { throw 'DB_PASSWORD is not set' }",
        "while ($env:DB_PASSWORD) { 'a' }",
        "switch ($env:DB_PASSWORD) { 'a' { 'b' } }",
        "if ([Environment]::GetEnvironmentVariable('DB_PASSWORD')) { 'set' }",
        "$env:DB_PASSWORD -ne $null",
        "$env:DB_PASSWORD -ne $null ? 'set' : 'none'",
        "($env:DB_PASSWORD -ne $null) ? 'set' : 'none'",
        "($env:DB_PASSWORD -ne $null) ? 'set' : 'none'\na $env:API_KEY",
        "Write-Host ($null -ne $password)",
        "(${env:DB_PASSWORD} -ne '')",
        "([string]$env:DB_PASSWORD -ne '')",
        "($null -ne $env:DB_PASSWORD); curl.exe \"https://a.example/?key=$env:API_KEY\"",
        "($null -ne $env:DB_PASSWORD); $a | ? { $_ -ne $env:API_KEY }",
        "$env:DB_PASSWORD -cnotmatch 'a'",
        "$null -ne $env:DB_PASSWORD",
        "-not $env:DB_PASSWORD",
        "[string]::IsNullOrEmpty($env:DB_PASSWORD)",
        "[bool]$env:DB_PASSWORD",
        "([bool]$env:DB_PASSWORD)",
        "Write-Host \"set: $([bool]$env:DB_PASSWORD)\"",
        "Write-Host \"set: $($null -ne $env:DB_PASSWORD)\"",
        "Write-Host ($env:DB_PASSWORD -ne $null)",
        "Write-Host (\"$env:DB_PASSWORD\" -cne '')",
        "Write-Host (-not $env:DB_PASSWORD) (!$env:API_KEY)",
        "Write-Host (-Not [Environment]::GetEnvironmentVariable('DB_PASSWORD'))",
        "[bool][Environment]::GetEnvironmentVariable('DB_PASSWORD')",
        "Write-Host \"set: $([bool][Environment]::GetEnvironmentVariable('DB_PASSWORD'))\"",
        "($null -ne [Environment]::GetEnvironmentVariable('DB_PASSWORD'))",
        "Write-Host (\"PATH: \" + [Environment]::GetEnvironmentVariable('PATH'))",
        "$a = 'b' + [Environment]::GetEnvironmentVariable('DB_PASSWORD')",
        "Get-Date ([Environment]::GetEnvironmentVariable('DB_PASSWORD'))",
        "\"$name = $env:DB_USER\"",
        "foreach ($secret in $secrets) { 'a' }",
        // Another program is given it.
        "psql \"postgres://a:$env:DB_PASSWORD@b/c\"",
        "psql -W ($env:DB_PASSWORD) $env:DB_PASSWORD",
        "Invoke-RestMethod a -Headers @{ Authorization = \"Bearer $env:API_TOKEN\" }",
        "Invoke-RestMethod a -Headers @{\"X-Key\"=$env:API_KEY; 'b'=\"$($env:API_KEY)\"}",
        "Write-Host (Invoke-RestMethod a -Token $env:API_TOKEN).name",
        "Start-Process a -ArgumentList ($env:DB_PASSWORD)",
        "$env:DB_PASSWORD | docker login --password-stdin",
        "Write-Output $env:DB_PASSWORD | docker login --password-stdin",
        "($env:GITHUB_TOKEN) | gh auth login --with-token",
        // A file takes it, or nobody.
        "$env:DB_PASSWORD > a",
        "$env:DB_PASSWORD | Set-Content a",
        "Write-Output $env:DB_PASSWORD | Out-Null",
        // Nothing gives way in such a string.
        "'it is $env:DB_PASSWORD'",
        "@'\nit is $env:DB_PASSWORD\n'@",
        "\"DB_PASSWORD is set\"",
        "$env:PATH; \"$env:USERNAME\"",
    ] {
        assert_eq!(by(shell("PowerShell", text)), None, "{text}");
    }
}

/// A string with which a statement of PowerShell begins is a value, and a command only where it is called.
#[test]
fn a_string_of_powershell_is_a_command_only_where_it_is_called() {
    for text in [
        "if ($a) { 'set' } else { 'not set' }",
        "'env'",
        "$a = 'printenv'",
        "return 'printenv'",
        "$a = Get-Date & 'printenv'",
        "$x = & 'Get-Content' a.txt; $x",
        "sudo 'ls' .env",
        "\"cat\" + ' .env'",
    ] {
        assert_eq!(by(shell("PowerShell", text)), None, "{text}");
    }
    for (rule, text) in [
        ("printenv", "& 'printenv'"),
        ("printenv", "&\"printenv\""),
        ("printenv", ". 'printenv'"),
        ("printenv", "$a = 1; printenv"),
        ("**/.env", "& 'cat' .env"),
        ("**/.env", "if ($a) { & \"Get-Content\" .env }"),
        // Behind what still waits for a command.
        (
            "**/.env",
            "$out = & \"C:\\Program Files\\Git\\usr\\bin\\cat.exe\" .env; $out",
        ),
        ("**/.env", "$x = & 'Get-Content' .env; $x"),
        ("printenv", "$r = & 'printenv'"),
        ("**/.env", "foreach ($l in & 'cat' .env) { $l }"),
        ("**/.env", "return & 'cat' .env"),
        ("**/.env", "[string]$a = & 'cat' .env"),
        // Behind a program that runs another one.
        ("**/.env", "wsl \"cat\" .env"),
        ("**/.env", "sudo 'cat' .env"),
        ("**/.env", "timeout 5 \"cat\" .env"),
    ] {
        assert_eq!(
            by(shell("PowerShell", text)),
            Some(rule.to_owned()),
            "{text}"
        );
    }
    assert_eq!(by(shell("Bash", "'printenv'")), Some("printenv".to_owned()));
}

#[test]
fn a_command_that_prints_the_environment_is_refused() {
    for (text, by) in [
        ("env", "env"),
        ("env -0", "env"),
        ("env A=1", "env"),
        ("env -u A", "env"),
        ("printenv", "printenv"),
        ("printenv DB_PASSWORD", "printenv"),
        ("set", "set"),
        ("export", "export"),
        ("export -p", "export"),
        ("declare -px", "declare"),
        ("declare -p GITHUB_TOKEN", "declare -p NAME"),
        ("typeset -px A DB_PASSWORD", "typeset -p NAME"),
        ("gci env:", "gci env:"),
        ("get-childitem Env:\\DB_PASSWORD", "get-childitem env:"),
        ("dir env:", "dir env:"),
    ] {
        assert_eq!(command(text), Some(Refused::Runs(by.into())), "{text}");
    }
    for text in [
        "env A=1 make",
        "env -u A make",
        "env -i A=1",
        "env --version",
        "set -euo pipefail",
        "set -x",
        "export A=1",
        "declare -a list",
        "declare -p PATH",
        "declare -x DB_PASSWORD",
        "gci src",
        "echo env",
        "echo GITHUB_TOKEN",
    ] {
        assert_eq!(command(text), None, "{text}");
    }
    // Behind the `in` stands a command by itself, and the words before it are none of its own.
    assert_eq!(
        shell("PowerShell", "foreach ($line in env) { $line }"),
        Some(Refused::Runs("env".into()))
    );
}

#[test]
fn what_the_person_adds_is_denied_beside_what_ships() {
    let denied = Denied::new(
        ["**/customers.csv".parse().expect("a path")],
        [
            "kubectl get  secret",
            "gcloud secrets versions access",
            "Vault",
            "scripts/dump.sh",
        ]
        .map(|command| command.parse().expect("a command")),
    );
    let of = |text: &str| {
        let words: Vec<&str> = text.split(' ').collect();
        denied.command(ran(&words, &[]))
    };
    assert_eq!(of("cat a/customers.csv"), Some(reads("**/customers.csv")));
    assert_eq!(of("cat .env"), Some(reads("**/.env")));
    let secret = Some(Refused::Denied("kubectl get secret".into()));
    assert_eq!(of("kubectl get secret db -o yaml"), secret);
    assert_eq!(of("kubectl -n shop get secret"), secret);
    assert_eq!(of("kubectl get -o yaml secret"), secret);
    assert_eq!(of("kubectl --context a -n shop get --watch secret"), secret);
    assert_eq!(of("kubectl get get secret"), secret);
    assert_eq!(of("kubectl -o yaml a get b secret"), None);
    assert_eq!(of("kubectl secret get"), None);
    assert_eq!(of("kubectl get pods secret"), None);
    assert_eq!(of("kubectl get pods"), None);
    assert_eq!(of("kubectl get"), None);
    // A word that stands twice is one word of the command, and not the next one as well.
    let exported = Some(Refused::Denied("gcloud secrets versions access".into()));
    assert_eq!(of("gcloud secrets versions access 1"), exported);
    assert_eq!(of("gcloud secrets versions versions access"), None);
    assert_eq!(of("vault read x"), Some(Refused::Denied("vault".into())));
    // It is denied wherever its output goes.
    for text in [
        "kubectl get secret db > a",
        "sudo kubectl get secret db | sort > a",
    ] {
        let input = raw(&json!({"command": text}));
        let refused = denied.call("Bash", &ToolClass::Execute, &input);
        assert_eq!(why(refused), secret, "{text}");
    }
    // A quoted word at the place of a command is a value for PowerShell, which runs nothing then.
    let vault = Some(Refused::Denied("vault".into()));
    for (text, refused) in [("& 'vault' read x", vault), ("'vault'", None)] {
        let input = raw(&json!({"command": text}));
        let judged = denied.call("PowerShell", &ToolClass::Execute, &input);
        assert_eq!(why(judged), refused, "{text}");
    }
    // A script by itself, and not where a shell is given it.
    for (text, is_refused) in [
        ("scripts/dump.sh --all", true),
        ("./scripts/dump.sh", true),
        ("bash scripts/dump.sh", false),
    ] {
        let input = raw(&json!({"command": text}));
        let refused = denied.call("Bash", &ToolClass::Execute, &input);
        assert_eq!(why(refused).is_some(), is_refused, "{text}");
    }
}

/// What is added holds without the exceptions of what ships.
#[test]
fn what_is_added_holds_for_a_name_that_passes_otherwise() {
    let paths = ["**/ca.pem", "**/.env.example"].map(|path| path.parse().expect("a path"));
    let denied = Denied::new(
        paths,
        ["printenv", "export"].map(|command| command.parse().expect("a command")),
    );
    let of = |text: &str| {
        let words: Vec<&str> = text.split(' ').collect();
        denied.command(ran(&words, &[]))
    };
    assert_eq!(of("cat a/ca.pem"), Some(reads("**/ca.pem")));
    assert_eq!(of("cat .env.example"), Some(reads("**/.env.example")));
    assert_eq!(
        of("printenv PATH"),
        Some(Refused::Denied("printenv".into()))
    );
    assert_eq!(of("export A=1"), Some(Refused::Denied("export".into())));
    // Hive's own list has it too.
    assert_eq!(of("printenv"), Some(Refused::Denied("printenv".into())));
    assert_eq!(of("env"), Some(Refused::Runs("env".into())));
}

#[test]
fn a_command_is_found_where_a_shell_would_run_it() {
    for text in [
        "cat .env",
        // A shell shows a file by itself so, and a group reads what it is given.
        "echo \"$(<.env)\"",
        "{ head -3; } < .env",
        "cmd /c \"more < .env\"",
        "cd app && cat '.env' | head",
        "cat < .env",
        "cat <.env",
        "sudo -u app cat .env",
        "timeout 5 cat .env",
        "echo \"$(cat .env)\"",
        "bash -c 'cat .env'",
        "X=1 cat .env",
        "ls; /bin/cat .env 2> out.txt",
        "cat <<EOF\n$(cat .env)\nEOF",
        // The words of a list run nothing, and what stands behind it is read all the same.
        "files=(a.txt b.txt); cat .env",
    ] {
        assert_eq!(shell("Bash", text), Some(reads("**/.env")), "{text}");
    }
    for text in ["env", "sudo env", "env | sort", "true && env A=1", "(env)"] {
        assert_eq!(
            shell("Bash", text),
            Some(Refused::Runs("env".into())),
            "{text}"
        );
    }
    for text in [
        "git commit -m 'cat .env is refused, and env too'",
        "echo 'cat .env'",
        "cat > notes.md <<'EOF'\ncat .env\nenv\nEOF",
        "# cat .env",
        "env A=1 make",
        "sudo env A=1 make",
        "echo A=1 > .env",
        "cat a.txt >> .env",
        "while read -r line; do :; done < .env",
        "echo \"$(<.env.example)\"",
    ] {
        assert_eq!(shell("Bash", text), None, "{text}");
    }
    for text in ["Get-Content .env", "gc .\\.env -Raw", "type app\\.env"] {
        assert_eq!(shell("PowerShell", text), Some(reads("**/.env")), "{text}");
    }
    let words = json!({"command": ["bash", "-lc", "cat .env"]});
    let given = denied().call("shell", &ToolClass::Execute, &raw(&words));
    assert_eq!(why(given), Some(reads("**/.env")));
}

/// Nobody reads a command or the input of a tool that reads where it is too long, or nested deeper than JSON is
/// read, and that is said apart. The call of any other tool is not read at all.
#[test]
fn a_call_that_is_too_long_is_not_read() {
    let connector = ToolClass::Connector("files".parse().expect("a name"));
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let deep =
        RawValue::from_string(format!(r#"{{"path":".env","command":{deep}}}"#)).expect("JSON");
    // Of 16 KiB in all, and of one more.
    let long = |more: usize| {
        let sides = json!({"path": "", "command": ""}).to_string().len();
        raw(&json!({"path": "", "command": "a".repeat(16 * 1024 - sides + more)}))
    };
    for (tool, class, reads) in [
        ("Bash", &ToolClass::Execute, true),
        ("Read", &ToolClass::Read, true),
        ("mcp__files__read_file", &connector, true),
        ("mcp__files__readFile", &connector, true),
        ("mcp__files__bulkRead", &connector, true),
        ("READ", &connector, true),
        ("mcp__files__update_spreadsheet", &connector, false),
        ("mcp__files__update_readme", &connector, false),
        ("mcp__files__Spreadsheet", &connector, false),
        ("mcp__files__list_threads", &connector, false),
        ("mcp__files__create_thread", &connector, false),
        ("mcp__files__mark_as_read", &connector, false),
        ("mcp__files__markAsRead", &connector, false),
        ("mcp__canvas_read", &connector, true),
        ("mcp__files__reads_file", &connector, true),
        ("mcp__forge__get_file_contents", &connector, true),
        ("mcp__forge__getFile", &connector, true),
        ("Write", &ToolClass::Write, false),
    ] {
        let unread = if reads {
            Judged::Unread
        } else {
            Judged::Passes
        };
        let of = |input: &RawValue| denied().call(tool, class, input);
        assert_eq!(of(&long(0)), Judged::Passes, "{tool}");
        assert_eq!(of(&long(1)), unread, "{tool}");
        assert_eq!(of(&deep), unread, "{tool}");
        let subject = |class| Subject::ToolCall {
            tool: ExternalId::from_reported(tool).expect("a tool"),
            class,
            input: long(1),
        };
        assert_eq!(denied().judges(&subject(Some(class.clone()))), unread);
        assert_eq!(denied().judges(&subject(None)), Judged::Passes);
    }
    assert_eq!(denied().judges(&Subject::Lifecycle), Judged::Passes);
}

proptest! {
    #[test]
    fn no_text_of_a_call_stops_the_search(
        program in "[a-z]{1,8}|cat|env|git",
        words in proptest::collection::vec(".{0,20}", 0..5),
    ) {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let ran = Ran { program: &program, words: &words, reads: &words, ..Ran::default() };
        let _ = denied().command(Ran { given: &words, behind: &program, ..ran });
        if let Some(Refused::Reads(path)) = denied().command(ran) {
            prop_assert!(PATHS.contains(&path.as_str()));
        }
    }

    #[test]
    fn a_denied_path_is_denied_in_any_folder(folder in "([a-z]{1,5}/){0,4}", up in 0_usize..3) {
        let path = format!("{folder}{}{}.env", "x/../".repeat(up), "./".repeat(up));
        prop_assert_eq!(denied().path(&path), Some(reads("**/.env")));
    }
}
