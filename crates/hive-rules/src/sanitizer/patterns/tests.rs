//! The patterns, each with texts that hold a secret of its form and texts that only look like one.
//!
//! Every value is invented, and none of them stands here as it is: each is put together from its
//! beginning and signs that are drawn, so that no search of this repository takes one for a key.

use std::collections::BTreeMap;

use hive_core::strategy::config;
use proptest::prelude::*;
use proptest::sample::{Index, select};

use super::super::images::data_in;
use super::super::mask::{Masked, mask};
use super::super::steps;
use super::super::strings::by_strings;
use super::super::tests::{Planted, pattern};
use super::allowed::NoPrint;
use super::*;

mod beside;
mod lists;
mod reach;

const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const HEX: &[u8] = b"0123456789abcdef";
const BIG: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// `length` signs of `signs`, the same ones each time.
fn drawn(signs: &[u8], length: usize) -> String {
    let mut state = 7_usize;
    (0..length)
        .map(|_| {
            state = state * 7919 % 104_729;
            char::from(signs[state % signs.len()])
        })
        .collect()
}

fn letters(length: usize) -> String {
    drawn(LETTERS, length)
}

/// Lines of a key as PEM breaks them.
fn lines(length: usize) -> String {
    let key = drawn(LETTERS, length);
    let lines: Vec<&str> = (0..length)
        .step_by(64)
        .map(|at| &key[at..length.min(at + 64)])
        .collect();
    lines.join("\n") + "\n"
}

/// A block of a private key of the kind `name`.
fn block(name: &str, length: usize) -> String {
    format!(
        "-----BEGIN {name}-----\n{}-----END {name}-----",
        lines(length)
    )
}

fn token() -> String {
    format!("eyJ{}.eyJ{}.{}", letters(20), letters(60), letters(43))
}

/// `text` as the patterns of Hive mask it.
fn masked(text: &str) -> String {
    by(&Patterns::new([]), text)
}

fn by(patterns: &Patterns, text: &str) -> String {
    match mask(text.as_bytes(), patterns) {
        Masked::Clean => text.to_owned(),
        Masked::Rewritten(rewritten) => String::from_utf8(rewritten.into_text()).expect("a text"),
        // Not the text, which holds what a test planted.
        Masked::Held(held) => panic!("a text is held: {:?}", held.why()),
    }
}

/// `text` in base64.
fn base64(text: &str) -> String {
    base64_of(text.as_bytes())
}

/// `bytes` in base64.
fn base64_of(bytes: &[u8]) -> String {
    let signs = [
        &LETTERS[26..52],
        &LETTERS[..26],
        &LETTERS[52..],
        b"+/".as_slice(),
    ]
    .concat();
    bytes
        .chunks(3)
        .flat_map(|bytes| {
            let held = (0..3).fold(0_usize, |held, at| {
                held << 8 | usize::from(bytes.get(at).copied().unwrap_or_default())
            });
            let signs = &signs;
            (0..4).map(move |at| {
                if at <= bytes.len() {
                    char::from(signs[held >> (18 - 6 * at) & 63])
                } else {
                    '='
                }
            })
        })
        .collect()
}

/// What stands in the place of what the pattern `name` found.
fn looks(name: &str) -> String {
    format!("[masked: looks like {name}]")
}

/// One secret for each form that ships with Hive, with what stands of it once it is masked.
fn one_of_each() -> Vec<(&'static str, String, String)> {
    let mut all = vec![
        (
            "age-key",
            String::new(),
            format!("AGE-SECRET-KEY-1{}", drawn(BIG, 58)),
        ),
        (
            "anthropic-key",
            String::new(),
            format!("sk-ant-api03-{}", letters(95)),
        ),
        (
            "atlassian-token",
            String::new(),
            format!("ATATT3x{}=1A2B3C4D", letters(180)),
        ),
        (
            "atlassian-token",
            String::new(),
            format!("ATCTT3x{}=1A2B3C4D", letters(180)),
        ),
        (
            "aws-access-key",
            String::new(),
            format!("AKIA{}", drawn(BIG, 16)),
        ),
        (
            "aws-access-key",
            String::new(),
            format!("ASIA{}", drawn(BIG, 16)),
        ),
        (
            "azure-storage-key",
            "AccountKey=".into(),
            format!("{}==", letters(86)),
        ),
        ("bearer-token", "Bearer ".into(), letters(40)),
        ("bearer-token", "bearer ".into(), letters(20)),
        ("cargo-token", String::new(), format!("cio{}", letters(32))),
        (
            "databricks-token",
            String::new(),
            format!("dapi{}", drawn(HEX, 32)),
        ),
        (
            "docker-token",
            String::new(),
            format!("dckr_pat_{}", letters(27)),
        ),
        (
            "docker-token",
            String::new(),
            format!("dckr_oat_{}", letters(32)),
        ),
        (
            "github-token",
            String::new(),
            format!("github_pat_{}_{}", letters(22), letters(59)),
        ),
        (
            "google-api-key",
            String::new(),
            format!("AIza{}", letters(35)),
        ),
        (
            "google-oauth-secret",
            String::new(),
            format!("GOCSPX-{}", letters(28)),
        ),
        (
            "google-oauth-secret",
            String::new(),
            format!("ya29.{}", letters(120)),
        ),
        (
            "grafana-token",
            String::new(),
            format!("glsa_{}_{}", letters(32), drawn(HEX, 8)),
        ),
        ("groq-key", String::new(), format!("gsk_{}", letters(52))),
        (
            "huggingface-token",
            String::new(),
            format!("hf_{}", letters(34)),
        ),
        (
            "linear-key",
            String::new(),
            format!("lin_api_{}", letters(40)),
        ),
        (
            "notion-token",
            String::new(),
            format!("ntn_{}", letters(46)),
        ),
        ("npm-token", String::new(), format!("npm_{}", letters(36))),
        ("openai-key", String::new(), format!("sk-{}", letters(48))),
        (
            "openrouter-key",
            String::new(),
            format!("sk-or-v1-{}", drawn(HEX, 64)),
        ),
        (
            "pypi-token",
            String::new(),
            format!("pypi-AgEIcHlwaS5vcmc{}", letters(120)),
        ),
        (
            "sendgrid-key",
            String::new(),
            format!("SG.{}.{}", letters(22), letters(43)),
        ),
        (
            "shopify-token",
            String::new(),
            format!("shpat_{}", drawn(HEX, 32)),
        ),
        (
            "shopify-token",
            String::new(),
            format!("shpss_{}", drawn(HEX, 32)),
        ),
        (
            "slack-token",
            String::new(),
            format!("xoxe.xoxp-1-{}", letters(140)),
        ),
        (
            "slack-token",
            String::new(),
            format!(
                "xapp-1-A{}-{}-{}",
                drawn(BIG, 10),
                drawn(b"123456789", 13),
                drawn(HEX, 64)
            ),
        ),
        (
            "slack-webhook",
            "https://hooks.slack.com/services/".into(),
            format!("T{}/B{}/{}", drawn(BIG, 8), drawn(BIG, 10), letters(24)),
        ),
        (
            "stripe-key",
            String::new(),
            format!("whsec_{}", letters(32)),
        ),
        (
            "supabase-token",
            String::new(),
            format!("sbp_{}", drawn(HEX, 40)),
        ),
        (
            "supabase-token",
            String::new(),
            format!("sb_secret_{}", letters(31)),
        ),
        ("vault-token", String::new(), format!("hvs.{}", letters(90))),
        (
            "vault-token",
            String::new(),
            format!("hvb.{}", letters(150)),
        ),
        ("xai-key", String::new(), format!("xai-{}", letters(80))),
        ("private-key", String::new(), block("PRIVATE KEY", 1600)),
        (
            "private-key",
            String::new(),
            block("RSA PRIVATE KEY", 12_600),
        ),
        (
            "private-key",
            String::new(),
            block("OPENSSH PRIVATE KEY", 360),
        ),
        (
            "private-key",
            String::new(),
            block("ENCRYPTED PRIVATE KEY", 200),
        ),
        (
            "private-key",
            String::new(),
            block("PGP PRIVATE KEY BLOCK", 900),
        ),
        ("signed-token", String::new(), token()),
        ("connection-string", "postgres://app:".into(), letters(12)),
        (
            "aws-secret-key",
            "aws_secret_access_key = ".into(),
            letters(40),
        ),
        (
            "aws-secret-key",
            "AWS_SECRET_ACCESS_KEY=".into(),
            letters(40),
        ),
        (
            "aws-secret-key",
            "\"SecretAccessKey\": \"".into(),
            letters(40),
        ),
        ("aws-secret-key", "secretAccessKey: '".into(), letters(40)),
    ];
    for begins in ["dop_v1_", "doo_v1_", "dor_v1_"] {
        all.push((
            "digitalocean-token",
            String::new(),
            format!("{begins}{}", drawn(HEX, 64)),
        ));
    }
    for begins in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
        for length in [36, 250] {
            all.push((
                "github-token",
                String::new(),
                format!("{begins}{}", letters(length)),
            ));
        }
    }
    for begins in ["glpat-", "gldt-", "glrt-", "glptt-", "glcbt-", "gloas-"] {
        all.push((
            "gitlab-token",
            String::new(),
            format!("{begins}{}", letters(20)),
        ));
    }
    for begins in ["sk-proj-", "sk-svcacct-", "sk-admin-"] {
        all.push((
            "openai-key",
            String::new(),
            format!("{begins}{}", letters(120)),
        ));
    }
    for begins in ["xoxa-", "xoxb-", "xoxe-", "xoxp-", "xoxr-", "xoxs-"] {
        all.push((
            "slack-token",
            String::new(),
            format!("{begins}{}", letters(48)),
        ));
    }
    for begins in ["sk_live_", "sk_test_", "rk_live_", "rk_test_"] {
        all.push((
            "stripe-key",
            String::new(),
            format!("{begins}{}", letters(24)),
        ));
    }
    for begins in [
        "Authorization: Basic ",
        "authorization: basic ",
        "AUTHORIZATION: BASIC ",
    ] {
        let said = base64(&format!("app:{}", letters(12)));
        all.push(("basic-credentials", begins.to_owned(), said));
    }
    all
}

/// What stands behind a secret of [`one_of_each`] in a text.
fn behind(name: &str) -> &'static str {
    if name == "connection-string" {
        "@db.example/x"
    } else {
        ""
    }
}

#[test]
fn every_pattern_finds_a_secret_of_its_form_and_masks_all_of_it() {
    let mut found: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, stays, secret) in one_of_each() {
        let after = behind(name);
        for (before, end) in [("", ""), ("the key is ", " and no other"), ("k=\"", "\"\n")] {
            let text = format!("{before}{stays}{secret}{after}{end}");
            let now = format!("{before}{stays}{}{after}{end}", looks(name));
            assert_eq!(masked(&text), now, "{name}");
        }
        *found.entry(name).or_default() += 1;
    }
    // Every pattern has a secret here, and one for each of its forms.
    let names: Vec<_> = found.keys().copied().collect();
    assert_eq!(names, Patterns::names());
    for shipped in shipped::SHIPPED {
        assert!(
            found[shipped.name] >= shipped.forms.len(),
            "{}",
            shipped.name
        );
    }
}

#[test]
fn a_secret_that_is_too_short_or_a_part_of_something_longer_is_none() {
    for (name, stays, secret) in one_of_each() {
        if matches!(name, "private-key" | "connection-string") {
            continue;
        }
        let short: String = secret.chars().take(11).collect();
        let text = format!("{stays}{short} {}", behind(name));
        assert_eq!(masked(&text), text, "{name}");
        // A row of base64 can hold the beginning of a form by chance.
        if stays.is_empty() {
            let text = format!("QUJD{secret}");
            let left = Patterns::new([]).find(text.as_bytes());
            assert!(left.iter().all(|hit| hit.start > 4), "{name}: {left:?}");
        }
    }
}

#[test]
fn what_stands_in_the_place_of_a_secret_passes() {
    let handle = "vault:acme/reports-db";
    let texts = [
        // Handles, and what this very function writes.
        format!("postgres://app:{handle}@db.example/x"),
        format!("postgres://app:[{handle}]@db.example/x"),
        "postgres://app:[masked: looks like connection-string]@db.example/x".into(),
        format!("Authorization: Bearer {handle}"),
        "Bearer [masked: looks like bearer-token]".into(),
        // Variables and words.
        "postgres://app:$DB_PASSWORD@db.example/x".into(),
        "postgres://app:${DB_PASSWORD}@db.example/x".into(),
        "postgres://app:{password}@db.example/x".into(),
        "postgres://app:<password>@db.example/x".into(),
        "postgres://%s:%s@%s/x".into(),
        "postgres://app:%DB_PASSWORD%@db.example/x".into(),
        "postgres://app:%SECRET%@db.example/x".into(),
        "postgres://user:password@localhost/x".into(),
        "postgres://user:PASSWORD@localhost/x".into(),
        "postgres://postgres:postgres@localhost:5432/x".into(),
        "postgres://app:********@db.example/x".into(),
        "postgres://app:ab***yz@db.example/x".into(),
        "Server=db;User Id=app;Password=$(cat file);".into(),
        "host=db user=app password=secret".into(),
        // A handle with a sign of the sentence behind it, and one whose name begins as a key does.
        format!("host=db user=app password={handle}."),
        format!("Config{{host=db password={handle}}}"),
        format!("[host=db password={handle}]"),
        format!("host=db password={handle}! host=db password={handle}\u{3002}"),
        format!("host=db password={handle}-, and then"),
        "vault:acme/sk-ant-api-key-of-the-production-app".into(),
        "vault:acme/xoxb-the-bot-of-the-second-shop/a".into(),
        // Words behind the name of the header, and the names that a manual writes there.
        "the Authorization header is Basic authentication".into(),
        format!("Authorization: Basic {}", base64("username:password")),
        format!("Authorization: Basic {}", base64("one:changeme")),
        // A folder: the line that sudo writes, and an environment.
        "sudo: bob : TTY=pts/0 ; PWD=/home/bob/project ; USER=root ; COMMAND=/bin/ls".into(),
        "USER=bob PWD=/home/bob/project SHELL=/bin/bash".into(),
        "USER=bob; PWD=~/project; export PWD".into(),
        r"USER=bob PWD=C:/Users/bob SHELL=x".into(),
        // Lines and names of a program, and the places that a text of one leaves for a value.
        "user = given.user; password = given.password;".into(),
        "user = args[1]; password = args[2];".into(),
        "user = name; password = value;".into(),
        "user=app password=process.env.APP_PASSWORD".into(),
        "url = \"host=db password=\" + given + \" dbname=x\"".into(),
        "url = 'host=db password='+given+' dbname=x'".into(),
        "url = 'host=db;password='.$given.';dbname=x'".into(),
        "f\"Server={server};Pwd={given.password};Encrypt=yes\"".into(),
        "Server={0};Password={1};Database={2}".into(),
        "host=db password='{given}' dbname='x'".into(),
        "user=:user password=:password".into(),
        "user=@user; password=@password;".into(),
        "mysql://#{user}:#{password}@db.example/x".into(),
        "mysql://%(user)s:%(password)s@db.example/x".into(),
        "mysql://app:your_password_here@db.example/x".into(),
        // Fewer than six signs.
        "mysql://foo:bar@db.example/x".into(),
        "http://127.0.0.1:4317@host.example".into(),
        "host=db user=app password=None".into(),
        // Words behind `Basic`, and a name with a password that is none.
        "Basic understanding of authentication is needed".into(),
        format!("Basic {}", base64("app:password")),
        format!("Basic {}", base64("Aladdin:open sesame")),
        format!("Basic {}", base64("one two three four")),
        format!("Basic {}", base64("one:\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}")),
        // A key that is public, in base64.
        base64(&format!(
            "-----BEGIN CERTIFICATE-----\n{}-----END CERTIFICATE-----",
            lines(900)
        )),
        // A row of one sign, and the documentation of AWS.
        format!("ghp_{}", "x".repeat(36)),
        format!("ghp_{}", "abc".repeat(12)),
        format!("AKIAIOSFODNN7{EX}", EX = "EXAMPLE"),
        // An address with a port, a scope of npm and an address of mail.
        "http://localhost:8080/a@b".into(),
        "https://registry.example:443/@scope/name".into(),
        "https://user@host.example/x see me@host.example".into(),
        "ssh://git@host.example:22/a".into(),
        // Words about keys, and the source of a program that reads them.
        "Bearer authentication-and-authorization is needed".into(),
        "if text.starts_with(\"-----BEGIN PRIVATE KEY-----\") { read() }".into(),
        "-----BEGIN PRIVATE KEY-----\n...\n-----END PRIVATE KEY-----".into(),
        format!(
            "-----BEGIN CERTIFICATE-----\n{}-----END CERTIFICATE-----",
            lines(900)
        ),
        format!(
            "-----BEGIN PUBLIC KEY-----\n{}-----END PUBLIC KEY-----",
            lines(300)
        ),
        "connect(host=db, user=app, password=given)".into(),
        "connect(host=db, password=settings.password, user=app)".into(),
        "the password=hunter22 of nobody".into(),
        // A token of two parts, and one whose second part is no JSON.
        format!("eyJ{}.eyJ{}", letters(20), letters(60)),
        format!("eyJ{}.{}.{}", letters(20), letters(60), letters(43)),
        // The name of a secret key, with a row that is longer than one, the key of the documentation, a row
        // of one sign and the id of a commit.
        format!("aws_secret_access_key = {}", letters(41)),
        format!("aws_secret_access_key = {}EXAMPLEKEY", letters(30)),
        format!("aws_secret_access_key = {}", "x".repeat(40)),
        format!("aws_secret_access_key = {}", drawn(HEX, 40)),
        format!("aws_secret_access_key{}", letters(40)),
        drawn(HEX, 64),
        letters(300),
    ];
    let changed: Vec<String> = (texts.iter())
        .map(|text| masked(text))
        .zip(&texts)
        .filter_map(|(now, text)| (now != *text).then_some(now))
        .collect();
    assert_eq!(changed, Vec::<String>::new());
}

#[test]
fn a_connection_string_keeps_all_but_its_password() {
    let secret = letters(14);
    let is = looks("connection-string");
    for text in [
        "postgres://app:<>@db.example:5432/reports?sslmode=require",
        "mongodb+srv://app:<>@one.example,two.example/x",
        "redis://:<>@cache.example:6379/0",
        "smtp://me@mail.example:<>@smtp.example",
        "https://oauth2:<>@git.example/a.git",
        "amqp://app:p@<>@mq.example",
        "Server=db;User Id=app;Password=<>;Encrypt=true",
        "Server=db; User Id=app; Password=<>",
        "Password=<>;Server=db",
        "Data Source=db;Initial Catalog=x;Pwd=<>",
        "jdbc:postgresql://db.example/x?user=app&password=<>&ssl=true",
        "host=db user=app password=<> sslmode=require",
        "dsn = \"host=db password=<>\"",
        "password=<> dbname=x",
        // Between marks, with a space beside the sign, and beside the settings of other tools.
        "host=db user=app password='<>' sslmode=require",
        "Server=db;Password=\"<>\";Encrypt=true",
        "Driver={ODBC Driver 18};Server=db;Pwd={<>};Encrypt=yes",
        "Server = db; User Id = app; Password = <>;",
        "Server=tcp:db.example,1433;Port=5432;Password=<>",
        "jdbc:sqlserver://db.example;databaseName=x;password=<>;",
        "Persist Security Info=True;Password=<>",
        // It begins as a folder does, and is no value of PWD.
        "host=db user=app password=/<>",
    ] {
        let with = |what: &str| text.replace("p@<>", what).replace("<>", what);
        // The braces hold what is no name of a program.
        let secret = format!("{secret}!");
        let came = text.replace("<>", &secret);
        assert_eq!(masked(&came), with(&is).replace("/[", "["), "{text}");
    }
    // Between two `;` a password can hold a space.
    let text = format!("Server=db;Password={secret} {secret};Encrypt=true");
    assert_eq!(
        masked(&text),
        format!("Server=db;Password={is};Encrypt=true")
    );
    // A token can stand in the place of the user.
    for behind in ["", "x-oauth-basic"] {
        let token = letters(40);
        let text = format!("https://{token}:{behind}@git.example/a.git");
        let now = format!("https://{is}:{behind}@git.example/a.git");
        assert_eq!(masked(&text), now);
    }
}

/// What a secret ends with can run on into the beginning of the next one, which is found all the same.
#[test]
fn each_of_the_secrets_that_stand_side_by_side_is_found() {
    for (name, stays, secret) in one_of_each() {
        let one = format!("{stays}{secret}{}", behind(name));
        let ends = &secret[secret.len() - 10..];
        for between in ["=", "==", "-", ".", "/", "+", "_", " ", ",", "\""] {
            // A row that is longer than forty signs is no secret key of AWS.
            if name == "aws-secret-key" && matches!(between, "/" | "+") {
                continue;
            }
            let now = masked(&[one.as_str(); 3].join(between));
            assert!(!now.contains(ends), "{name} beside {between:?}");
            assert_eq!(masked(&now), now, "{name} beside {between:?}");
        }
    }
    let (one, other) = (letters(40), drawn(HEX, 32));
    let is = looks("bearer-token");
    assert_eq!(
        masked(&format!("Bearer {one}==Bearer {other}")),
        format!("Bearer {is} {is}")
    );
    // One that ends without a sign that fills its last group.
    let (one, other) = (base64("app:drawn0by1me"), base64("app:drawn0by1you"));
    let is = looks("basic-credentials");
    for between in ["+", "/"] {
        assert_eq!(
            masked(&format!("Basic {one}{between}Basic {other}")),
            format!("Basic {is}{between}Basic {is}")
        );
    }
}

/// The letter that ends the colour of a terminal stands right before what is shown in it.
#[test]
fn a_secret_is_found_behind_the_colour_of_a_terminal() {
    for (name, stays, secret) in one_of_each() {
        let after = behind(name);
        for colour in [
            "\u{1b}[32m",
            "\u{1b}[01;31m\u{1b}[K",
            "\u{1b}[38;2;255;100;0;48;2;0;0;100m",
            "\\u001b[1m",
            "\\x1b[1m",
            "\\033[1m",
            "\\e[1m",
            "\\u{1b}[1m",
            "\\E[1m",
            "^[[1m",
            "\u{1b}[?25h",
        ] {
            let text = format!("{colour}{stays}{secret}{after}\u{1b}[0m");
            let now = format!("{colour}{stays}{}{after}\u{1b}[0m", looks(name));
            assert_eq!(masked(&text), now, "{name} behind {colour:?}");
        }
    }
    // A letter of a word is one, whatever stands before it.
    let github = format!("ghp_{}", letters(36));
    for before in ["m", "[32m", "x[1m", "\u{1b}[3 m", "\u{1b}m"] {
        let text = format!("{before}{github}");
        assert_eq!(masked(&text), text, "{before:?}");
    }
}

/// `Basic` is found wherever `Bearer` is, whatever names the header and however it is written.
#[test]
fn the_name_and_the_password_behind_basic_are_found_in_every_writing_of_a_header() {
    let said = base64(&format!("app:{}", letters(9)));
    let is = looks("basic-credentials");
    for text in [
        "{\"Authorization\": \"Basic <>\"}",
        "{'Authorization': 'Basic <>'}",
        "Authorization: 'Basic <>'",
        "Authorization:Basic <>",
        "Proxy-Authorization: basic <>",
        "curl -H \"authorization: Basic <>\" https://db.example",
    ] {
        assert_eq!(masked(&text.replace("<>", &said)), text.replace("<>", &is));
    }
    // A key can stand in the place of the user, with no password behind it.
    let alone = format!("Basic {}", base64(&format!("{}:", letters(30))));
    assert_eq!(masked(&alone), format!("Basic {is}"));
    let short = format!("Basic {}", base64("app:"));
    assert_eq!(masked(&short), short);
    // A line end behind the password, as a shell puts one there, and a filler behind a key.
    for said in [
        format!("app:{}\n", letters(9)),
        format!("app:{}\r\n", letters(9)),
        format!("{}:", letters(20)),
        format!("{}:x", letters(20)),
        format!("{}:xxx", letters(40)),
    ] {
        let text = format!("Basic {}", base64(&said));
        assert_eq!(masked(&text), format!("Basic {is}"), "{} signs", said.len());
    }
}

/// Behind the name of the header a row that says no name and password is a key all the same, and elsewhere a
/// word of a text.
#[test]
fn a_key_that_is_no_pair_is_found_behind_the_name_of_the_header() {
    let is = looks("basic-credentials");
    // An `ä` as Latin-1 writes it, which gives a digit there.
    let latin = [
        b"app:",
        letters(8).as_bytes(),
        b"\xe4",
        letters(3).as_bytes(),
    ]
    .concat();
    for row in [
        base64(&format!("{}-{}", drawn(HEX, 8), drawn(HEX, 12))),
        letters(48),
        base64_of(&latin),
    ] {
        for header in [
            "Authorization: Basic ",
            "\"proxy-authorization\": \"Basic ",
            "HTTP_AUTHORIZATION=Basic ",
        ] {
            assert_eq!(masked(&format!("{header}{row}")), format!("{header}{is}"));
        }
        let text = format!("Basic {row}");
        assert_eq!(masked(&text), text);
    }
}

/// A key that begins inside a handle and goes on past its end is no name of one.
#[test]
fn a_key_that_goes_on_past_a_handle_is_found() {
    let text = format!("vault:acme/sk-ant-{} and more", letters(60));
    let is = looks("anthropic-key");
    assert_eq!(masked(&text), format!("vault:acme/{is} and more"));
}

/// A row that is longer than what a form finds is found to its end, by the last beginning within each find.
/// One with a letter before it is none.
#[test]
fn a_row_of_secrets_that_is_longer_than_one_find_is_masked_to_its_end() {
    for end in [0, 11, 35, 40] {
        let one = format!("ghs_{}", letters(37));
        let row = format!("{one}{one}-").repeat(30) + &letters(end);
        assert_eq!(
            masked(&format!("a {row}, b")),
            format!("a {}, b", looks("github-token"))
        );
    }
    // The last beginning of all has too few signs behind it, and the one before it goes on to the end.
    let ends = format!("-ghs_{}-ghs_{}", letters(38), letters(15));
    let row = format!("ghs_{}{ends}", letters(845));
    assert_eq!(
        masked(&format!("a {row}, b")),
        format!("a {}, b", looks("github-token"))
    );
}

#[test]
fn a_known_password_gives_way_to_its_handle_alone() {
    let known = Planted::one("planted-password-07");
    let patterns = Patterns::new([]);
    let both = Together {
        known: &known,
        patterns: &patterns,
    };
    let text = |password: &str| format!("postgres://app:{password}@db.example/x");
    let Masked::Rewritten(now) = mask(text("planted-password-07").as_bytes(), &both) else {
        panic!("a known value is rewritten");
    };
    assert_eq!(
        String::from_utf8_lossy(now.text()),
        text("[vault:acme/reports-db]")
    );
    assert_eq!(mask(now.text(), &both), Masked::Clean);
    // Where the value is a part of what the pattern found, the rest is masked as well.
    let Masked::Rewritten(now) = mask(text("planted-password-07!and-more").as_bytes(), &both)
    else {
        panic!("a known value is rewritten");
    };
    let is = looks("connection-string");
    assert_eq!(
        String::from_utf8_lossy(now.text()),
        text(&format!("[vault:acme/reports-db]{is}"))
    );
}

#[test]
fn a_private_key_is_masked_from_its_first_line_to_its_last() {
    let is = looks("private-key");
    let key = block("RSA PRIVATE KEY", 1600);
    // With the numbers of its lines, as a harness shows a file.
    let numbered: Vec<String> = key
        .lines()
        .enumerate()
        .map(|(at, line)| format!("{:>6}\u{2192}{line}", at + 1))
        .collect();
    let text = format!("{}\n    29\u{2192}the next line", numbered.join("\n"));
    assert_eq!(
        masked(&text),
        format!("     1\u{2192}{is}\n    29\u{2192}the next line")
    );
    // Its first lines alone, with the words that say how it is encrypted.
    let head = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,0123456789ABCDEF\n\n";
    let first: String = lines(256);
    assert_eq!(
        masked(&format!("{head}{first}and then the words behind it")),
        format!("{is}\nand then the words behind it")
    );
    // In a string of JSON, whole and cut, and nothing beside the string.
    let json = |text: &str| serde_json::json!({"out": text, "session": letters(32)}).to_string();
    assert_eq!(masked(&json(&key)), json(&is));
    let cut = format!("{head}{first}");
    assert_eq!(masked(&json(&cut)), json(&format!("{is}\n")));
    let within: String = head.to_owned() + first.trim_end();
    assert_eq!(masked(&json(&within)), json(&is));
    // Two blocks are two, and one that is not closed does not take the next one with it.
    let two = format!("{key}\nand\n{key}\n");
    assert_eq!(masked(&two), format!("{is}\nand\n{is}\n"));
    let open = format!("{head}{first}and then\n{key}\n");
    assert_eq!(masked(&open), format!("{is}\nand then\n{is}\n"));
    // One of OpenPGP with many subkeys.
    let long = block("PGP PRIVATE KEY BLOCK", 60_000);
    assert_eq!(masked(&long), is);
    // A line of a program that names the first line, with a long name behind it.
    let source = format!(
        "\"-----BEGIN PRIVATE KEY-----\";\nlet x = {}();\n",
        letters(30)
    );
    assert_eq!(masked(&source), source);
}

#[test]
fn a_pattern_of_the_person_is_found_as_it_is_written() {
    let name: PatternName = "internal-api-token".parse().expect("a name");
    let patterns = Patterns::new([Added {
        name: name.clone(),
        project: None,
        form: "itk_[A-Za-z0-9]{32}".parse().expect("a form"),
    }]);
    let secret = format!("itk_{}", letters(32));
    let is = looks("internal-api-token");
    assert_eq!(by(&patterns, &format!("a {secret} b")), format!("a {is} b"));
    // Unlike one that ships with Hive it is found inside a word, and in a row of one sign.
    assert_eq!(by(&patterns, &format!("x{secret}")), format!("x{is}"));
    assert_eq!(by(&patterns, &format!("itk_{}", "x".repeat(32))), is);
    // Those that ship with Hive are found beside it.
    let github = format!("ghp_{}", letters(36));
    assert_eq!(by(&patterns, &github), looks("github-token"));
    assert_eq!(masked(&secret), secret);
}

/// The patterns that ship with Hive with `forms` beside them, each with a name of its own.
fn with(forms: impl IntoIterator<Item = String>) -> Patterns {
    Patterns::new(forms.into_iter().enumerate().map(|(nth, form)| Added {
        name: format!("a{nth}").parse().expect("a name"),
        project: None,
        form: (form.parse()).unwrap_or_else(|why| panic!("{form}: {why:?}")),
    }))
}

/// What the search for one form takes is said by the form, so that a file can be held to a bound: for a form of
/// one class and for one of many parts, over the texts that make each take longest.
#[test]
fn a_form_takes_no_more_steps_than_it_says() {
    // A row that ends within its bound, with a beginning at each fourth sign.
    let short = format!("{}!", "qzq-".repeat(225));
    for (form, texts) in [
        ("qqq[q]{12}", vec!["q", "qqq!", "qqqqqqqqqqqqqq!"]),
        ("qqq[q]{12,1000}", vec!["q", "qqq!", "qqqqqqqqqqqqqq!"]),
        ("qqq-[q-]{12,900}", vec!["qqq-", "qqq-q", "q", "qqq-!"]),
        ("qzq-[a-z-]{500,1000}", vec!["qzq-", "a", "qzq-!", &short]),
        ("qzq[a-z]{1,100}[0-9]{12}", vec!["qzq", "qzq1", "qzqzq12"]),
        ("qqq[q]{1,60}[qa]{1,60}[qb]{12}", vec!["q", "qqa", "qqqb"]),
        (
            "qqqa{2}b{2}[a-z]{9}q{3}",
            vec!["qqqaabb", "qqqaabbqqqqqqqqqqqq", "q"],
        ),
        (
            "qqq-[q]{8}-[q]{4}-[q-]{12}",
            vec!["qqq-", "qqq-qqqqqqqq-", "q"],
        ),
    ] {
        let takes = form.parse::<Form>().expect("a form").steps();
        let patterns = with([form.to_owned()]);
        for text in texts {
            let text = text.repeat(16 * 1024 / text.len());
            // The search itself looks at each place, and at the patterns that begin as the text does there.
            steps::within((takes + 4) * text.len(), || patterns.find(text.as_bytes()));
        }
    }
    // Parts of one length each take little, however many they are.
    let parts: Form = "tok_[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
        .parse()
        .expect("a form");
    let row: Form = "tok_[0-9a-f]{32}".parse().expect("a form");
    assert_eq!((parts.steps(), parts.cost(), row.cost()), (13, 172, 22));
    let wide: Form = "qqq[q]{1,60}[q]{12}".parse().expect("a form");
    let apart: Form = "qza[q]{1,60}[q]{12}".parse().expect("a form");
    assert!(
        wide.steps() > 2 * apart.steps(),
        "a beginning within another is asked more often"
    );
}

/// What a form costs goes with what was measured: a form that is asked at each byte costs most, whether by a beginning
/// that stands within itself, by a short row behind a long one, or by many parts.
#[test]
fn a_form_that_is_asked_often_costs_more() {
    let cost = |form: &str| form.parse::<Form>().expect("a form").cost();
    let begins = "q".repeat(16);
    for (little, much) in [
        ("itk_[a-z]{32}", "qqq[a-z]{32}"),
        (&format!("{begins}[q]{{12}}"), &format!("{begins}[q]")),
        ("qqq[q]{12}", "qqq[q][q][q][q][q][q][q][q][q][q][q][q]"),
    ] {
        assert!(cost(much) > 3 * cost(little) / 2, "{much} beside {little}");
    }
    // As many of these fit into 1536 as were measured to take less than 40 ms for 100 KB.
    let fits = |form: &str| 1536 / cost(form);
    assert_eq!(fits(&format!("{begins}[q]")), 11);
    assert_eq!(fits("acme_[A-Za-z0-9]{32}"), 69);
}

/// However many patterns a file adds that find the same, the hits stay few and the secret gives way whole.
#[test]
fn many_patterns_that_find_the_same_give_few_hits() {
    let text = "qqq".repeat(1024);
    let patterns = with((0..64).map(|nth| format!("qqq[q]{{{}}}", 12 + nth)));
    let hits = patterns.find(text.as_bytes());
    assert_eq!(hits.len(), 8, "one goes on with what it found before");
    assert!(by(&patterns, &text).starts_with("[masked: looks like a"));
    // Each says its own name where fewer find something, and far from one another each is a hit of its own.
    let both = with(["qza-[a-z]{12}", "qza-[a-c]{12,20}"].map(Into::into));
    let hits = both.find(b"qza-abcabcabcabc, qza-abcabcabcabcabc");
    let is: Vec<_> = hits.iter().map(|hit| (hit.start, hit.end)).collect();
    assert_eq!(is, [(0, 16), (0, 16), (18, 34), (18, 37)]);
}

#[test]
fn a_secret_is_found_in_the_escapes_of_json_and_of_an_address() {
    for (name, stays, secret) in one_of_each() {
        let after = behind(name);
        let text = format!("one\n{stays}{secret}{after}\ttwo");
        let now = format!("one\n{stays}{}{after}\ttwo", looks(name));
        let (mut came, mut wanted) = (text, now);
        for depth in 1..=3 {
            came = serde_json::json!({ "said": came }).to_string();
            wanted = serde_json::json!({ "said": wanted }).to_string();
            assert_eq!(masked(&came), wanted, "{name} at depth {depth}");
        }
    }
    let github = format!("ghp_{}", letters(36));
    assert_eq!(
        masked(&format!("/v1/find?q=token%20{github}%20x")),
        format!("/v1/find?q=token%20{}%20x", looks("github-token"))
    );
}

#[test]
fn a_clean_text_asks_few_patterns_and_a_made_one_no_more_than_its_bounds() {
    let patterns = Patterns::new([]);
    let source = include_str!("shipped.rs").repeat(4);
    let hits = steps::within(source.len(), || patterns.find(source.as_bytes()));
    assert!(hits.is_empty(), "{hits:?}");
    // Beginnings without an end, one beside the other.
    for begins in [
        "-----BEGIN PRIVATE KEY-----",
        "-eyJ",
        "://a:",
        " password=",
        "sk-ant-",
        "xoxb-",
        "-ghs_EXAMPLE",
        "Basic YTpi",
        ";Password =\"",
        "vault:a/",
        "\u{1b}[1mghp_",
        // Each of these is a secret, and the next one begins within it.
        "_ghs_1a2b3c4d5e",
        "-sk-ant-1a2b3c4d5e",
        "-eyJhbGciOiJ9.eyJzdWIiOiJ9.a1b2c3d4e5f6g7h8i9",
    ] {
        let text = begins.repeat(64 * 1024 / begins.len());
        steps::within(96 * text.len(), || patterns.find(text.as_bytes()));
    }
    // A row is read about once, however many of its signs begin another one.
    for begins in ["_ghs_1a2b3c4d5e", "-sk-ant-1a2b3c4d5e"] {
        let text = begins.repeat(64 * 1024 / begins.len());
        steps::within(4 * text.len(), || patterns.find(text.as_bytes()));
    }
}

#[test]
fn the_margin_of_a_known_value_is_told_without_the_patterns() {
    // One run of base64 with the value in it many times. How far the run goes on beside each is looked for
    // as far as what is asked reaches: some bytes for the value, and 64 KB for a pattern, at every one.
    let known = Planted::one("planted0value0one");
    let patterns = Patterns::new([]);
    let both = Together {
        known: &known,
        patterns: &patterns,
    };
    let text = format!("cGxhbnRlZDB2YWx1ZTBvbmU{}", "A".repeat(17)).repeat(1600);
    let now = steps::within(64 * text.len(), || mask(text.as_bytes(), &both));
    let Masked::Rewritten(now) = now else {
        panic!("each is masked");
    };
    assert_eq!(now.places().len(), 1600);
    // The same in the data of an image, in which what the patterns find is none.
    let image = format!(
        "{{\"type\":\"image\",\"data\":\"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6{text}\"}}"
    );
    assert_eq!(data_in(image.as_bytes()).len(), 1);
    let now = steps::within(64 * image.len(), || {
        by_strings(image.as_bytes(), &both, usize::MAX, usize::MAX)
    });
    let Some([(_, Masked::Rewritten(now))]) = now.as_deref() else {
        panic!("the data gives way");
    };
    assert_eq!(now.places().len(), 1600);
}

/// The longest that the patterns read is what a layer of escapes is searched by, also where the values of
/// the vault are short.
#[test]
fn a_secret_with_an_escape_in_it_is_found_beside_the_values_of_a_vault() {
    let known = Planted::one("planted0value0one");
    let patterns = Patterns::new([]);
    let both = Together {
        known: &known,
        patterns: &patterns,
    };
    let secret = format!("ghp_{}", letters(200));
    let text = format!(r#"{{"said":"the key \u0067{} ends"}}"#, &secret[1..]);
    let Masked::Rewritten(now) = mask(text.as_bytes(), &both) else {
        panic!("it is masked");
    };
    let now = String::from_utf8(now.into_text()).expect("a text");
    let is = looks("github-token");
    assert_eq!(now, format!(r#"{{"said":"the key {is} ends"}}"#));
}

/// A beginning that finds nothing takes nothing of what stands behind it.
#[test]
fn a_beginning_without_a_secret_hides_none_behind_it() {
    let token = format!("ghp_{}", letters(36));
    let is = looks("github-token");
    assert_eq!(masked(&format!("ghp_ {token}")), format!("ghp_ {is}"));
    assert_eq!(masked(&format!("ghp_x-{token}")), format!("ghp_x-{is}"));
    let is = looks("bearer-token");
    let text = format!("Bearer none, Bearer {}", letters(40));
    assert_eq!(masked(&text), format!("Bearer none, Bearer {is}"));
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_text_with_secrets_is_masked_once_and_holds_none_of_them(
        words in proptest::collection::vec(
            prop_oneof![
                3 => "[ -~\n]{0,12}".prop_map(|words| (words, None)),
                1 => any::<Index>().prop_map(|one| (String::new(), Some(one))),
            ],
            1..12,
        ),
        json in 0_usize..3,
        apart in select(vec![" ", "\n", "\"", "=", ", "]),
    ) {
        let secrets = one_of_each();
        let mut text = String::new();
        let mut planted = Vec::new();
        for (words, one) in words {
            text.push_str(&words);
            if let Some(one) = one {
                let (name, stays, secret) = one.get(&secrets);
                text.push_str(&format!("{apart}{stays}{secret}{}{apart}", behind(name)));
                planted.push(secret);
            }
        }
        for _ in 0..json {
            text = serde_json::json!([text]).to_string();
        }
        let patterns = Patterns::new([]);
        match mask(text.as_bytes(), &patterns) {
            Masked::Clean => prop_assert!(planted.is_empty(), "{}", text),
            Masked::Rewritten(now) => {
                let mut now = String::from_utf8(now.into_text()).expect("a text");
                prop_assert_eq!(mask(now.as_bytes(), &patterns), Masked::Clean, "{}", now);
                for _ in 0..json {
                    let inner: Vec<String> = serde_json::from_str(&now).expect("JSON stays JSON");
                    now = inner.concat();
                }
                for secret in planted {
                    prop_assert!(!now.contains(secret.as_str()), "{} in {}", secret, now);
                }
            }
            Masked::Held(held) => prop_assert!(false, "{:?} of {}", held, text),
        }
    }

    /// The search asks at few of the beginnings and gives few hits, and finds each byte that it would find at every
    /// one of them.
    #[test]
    fn what_an_added_form_finds_is_all_that_it_would_find_at_each_beginning(
        text in "[ab-]{0,90}",
        form in select(vec![
            "ab-[ab-]{9}", "ab-[ab-]{9,14}", "ab-[ab-]{12,40}", "aaa[a]{9,12}", "aaa[ab]{9,11}", "a-a-[a-]{8,10}",
            "ab-[ab]{2,6}-[ab-]{6,9}", "aaab{1,3}[a-]{9,12}", "aba[ab]{5,20}-[b]{3}",
        ]),
    ) {
        let read: Form = form.parse().expect("a form");
        let mut wanted = vec![false; text.len()];
        for at in 0..text.len() {
            let length = read.at(&text.as_bytes()[at..]).unwrap_or(0);
            wanted[at..at + length].fill(true);
        }
        let mut found = vec![false; text.len()];
        for hit in with([form.to_owned()]).find(text.as_bytes()) {
            found[hit.start..hit.end].fill(true);
        }
        prop_assert_eq!(found, wanted, "{} in {}", form, text);
    }

    #[test]
    fn a_hit_lies_in_the_text_and_names_a_pattern(text in proptest::collection::vec(any::<u8>(), 0..200)) {
        for hit in Patterns::new([]).find(&text) {
            prop_assert!(hit.start < hit.end && hit.end <= text.len());
            prop_assert_ne!(hit.secret, pattern("none"));
        }
    }
}

/// What the person allowed in a test: these texts, each for one pattern.
#[derive(Debug)]
struct These(Vec<(&'static str, String)>);

impl Allows for These {
    fn allows(&self, pattern: &PatternName, text: &[u8]) -> bool {
        let is = |(name, allowed): &(&str, String)| {
            *name == pattern.as_str() && allowed.as_bytes() == text
        };
        self.0.iter().any(is)
    }
}

/// The patterns of Hive where these texts are allowed.
fn allowing<const N: usize>(texts: [(&'static str, &str); N]) -> Patterns {
    let texts = texts.map(|(name, text)| (name, text.to_owned()));
    Patterns::new([]).allowing(Some(Arc::new(These(texts.into()))))
}

/// What the person allowed passes wherever it stands and however it is written, for the pattern that found
/// it, and what only begins like it does not.
#[test]
fn what_the_person_allowed_passes_and_nothing_beside_it() {
    let token = format!("ghp_{}", letters(36));
    let other = format!("ghp_{}", drawn(BIG, 36));
    let patterns = allowing([("github-token", &token)]);
    let within = serde_json::json!({"a": format!("{token}\n{token}")}).to_string();
    for text in [token.clone(), format!("a {token}, b"), within] {
        assert_eq!(by(&patterns, &text), text);
        assert_ne!(masked(&text), text, "the case is none");
    }
    let is = looks("github-token");
    assert_eq!(
        by(&patterns, &format!("{token} {other}")),
        format!("{token} {is}")
    );
    assert_eq!(by(&patterns, &format!("{token}A")), is);
    // It was allowed for another pattern, and where two find it, for one of them.
    assert_eq!(by(&allowing([("npm-token", &token)]), &token), is);
    let these = These(vec![("github-token", token.clone())]);
    let both = with(["ghp_[A-Za-z0-9]{36}".to_owned()]).allowing(Some(Arc::new(these)));
    assert_ne!(by(&both, &token), token);
}

/// A secret that begins within a text that is allowed, and goes on behind it, is another one: it is found as where
/// nothing is allowed. What stands within the allowed text alone is a part of it.
#[test]
fn a_secret_that_reaches_out_of_an_allowed_text_is_found() {
    let (one, other) = (letters(30), drawn(BIG, 32));
    let first = format!("{one}=Bearer");
    let (jwt, next) = (
        token(),
        format!("eyJ{}.eyJ{}.{}", letters(20), drawn(BIG, 60), letters(43)),
    );
    let head = next.split_once('.').expect("it has parts").0;
    let joined = format!("{jwt}-{head}");
    for (name, allowed, text, hidden, stays) in [
        (
            "bearer-token",
            &first,
            format!("Bearer {first} {other}"),
            &other,
            true,
        ),
        // What is left of the first of these is another token, which nobody allowed.
        (
            "signed-token",
            &joined,
            format!("{jwt}-{next}"),
            &next,
            false,
        ),
    ] {
        let now = by(&allowing([(name, allowed)]), &text);
        assert!(!now.contains(&hidden[hidden.len() - 12..]), "{name}: {now}");
        assert_eq!(now.contains(&allowed[..20]), stays, "{name}: {now}");
        assert!(now.contains(&looks(name)), "{name}: {now}");
        assert_ne!(masked(&text), now, "{name}");
    }
}

/// Of two allowed texts that begin at one place the longer one passes whole, whichever is looked for first.
#[test]
fn the_longer_of_two_allowed_texts_at_one_place_passes_whole() {
    let (short, long) = ("qqqabcdefghij", "qqqabcdefghij-klmnopqrs");
    for forms in [
        ["qqq[a-z]{10}", "qqq[a-z-]{20}"],
        ["qqq[a-z-]{20}", "qqq[a-z]{10}"],
    ] {
        let patterns = Patterns::new(forms.map(|form| Added {
            name: "acme".parse().expect("a name"),
            project: None,
            form: form.parse().expect("a form"),
        }));
        assert_ne!(by(&patterns, long), long, "the case is none");
        let allows = [short, long].map(|text| ("acme", text.to_owned()));
        let patterns = patterns.allowing(Some(Arc::new(These(allows.into()))));
        assert_eq!(by(&patterns, long), long, "{forms:?}");
    }
}

/// Of two allowed texts that end at one byte the longer one passes whole, whichever is found first. The password of a
/// setting is cut at its bound, so it can end where that of an address does.
#[test]
fn the_longer_of_two_allowed_texts_with_one_end_passes_whole() {
    let filled = |begins: &str| format!("{begins}{}", "k7Qz".repeat(64))[..256].to_owned();
    // The address is asked first, and the setting that is asked later begins before its password.
    let long = filled("abcdef:");
    let text = format!("xx://host=a;password={long}@h/");
    let short = &long["abcdef:".len()..];
    assert_passes(&text, [&long, short]);
    // The setting is asked first, and what is asked last stands in it, before the password of the address.
    let long = filled("Zk9://u&password=planted-Word-77&host=b:");
    let text = format!("host=a;password={long}@h/");
    let short = &long[long.rfind(':').expect("a colon") + 1..];
    assert_passes(&text, [&long, short]);
    // The address is asked first, and what is asked last lies within the longer one and is allowed with it.
    let long = filled("u&password=planted-Word-77&host=b:");
    let text = format!("xx://host=a;password={long}@h/");
    let short = &long[long.rfind(':').expect("a colon") + 1..];
    assert_passes(&text, [&long, short]);
}

/// Of two allowed texts that overlap each one passes, though neither holds the other.
#[test]
fn two_allowed_texts_that_overlap_pass() {
    let text = "xx://host=a;password=abcdef:moresecret7;port=1@h/";
    assert_passes(text, ["abcdef:moresecret7", "moresecret7;port=1"]);
}

/// Whether `text` passes where the person allowed the passwords `allowed` of its connection strings, and only then.
fn assert_passes(text: &str, allowed: [&str; 2]) {
    let named = allowed.map(|one| ("connection-string", one));
    assert_eq!(by(&allowing(named), text), text);
    assert_ne!(masked(text), text, "the case is none");
    let short = allowing([named[1]]);
    assert_ne!(by(&short, text), text, "the case is none");
}

/// An address is asked at its `://` and finds its password far behind a setting that is asked later. The password
/// that is allowed passes, and the one before it does not.
#[test]
fn a_secret_that_stands_before_an_allowed_text_is_found() {
    let (allowed, other) = ("test-pass-word-1", "Zk9-planted-Word-77");
    let text = format!(
        "jdbc:sqlserver://db.example;user=sa;password={other};proxy=me:{allowed}@proxy.example"
    );
    let now = by(&allowing([("connection-string", allowed)]), &text);
    assert!(!now.contains(other) && now.contains(allowed), "{now}");
    let plain = masked(&text);
    assert!(
        !plain.contains(other) && !plain.contains(allowed),
        "{plain}"
    );
}

/// Of three secrets in one text, written in any of these ways, no other passes than the one that is allowed, but where
/// it would without that too. In some hundreds of the texts the allowed one does.
#[test]
fn an_allowed_text_lets_no_other_by() {
    let words = [
        "test-pass-word-1",
        "Zk9-planted-Word-77",
        "qW7-planted-Word-5",
    ];
    let ways: [fn(&str) -> String; 6] = [
        |word| format!("postgres://app:{word}@db.example/main"),
        |word| format!("jdbc:sqlserver://db.example;user=sa;password={word}"),
        |word| format!("proxy=me:{word}@proxy.example"),
        |word| format!("pwd={word}"),
        |word| format!("https://host.example/a?password={word}"),
        |word| format!("x:{word}@h"),
    ];
    let allowing = words.map(|word| allowing([("connection-string", word)]));
    let mut lifted = 0;
    for nth in 0..ways.len().pow(3) {
        let picked = [nth / 36, nth / 6 % 6, nth % 6];
        for between in [";", " ", "&", "\n"] {
            let parts: Vec<String> = (picked.iter().zip(words))
                .map(|(&way, word)| ways[way](word))
                .collect();
            let text = parts.join(between);
            let plain = masked(&text);
            for (allowed, patterns) in words.iter().zip(&allowing) {
                let now = by(patterns, &text);
                for word in words.iter().filter(|word| *word != allowed) {
                    let is_lost = now.contains(word) && !plain.contains(word);
                    assert!(!is_lost, "{word} beside {allowed}: {text}");
                }
                lifted += usize::from(now.contains(allowed) && !plain.contains(allowed));
            }
        }
    }
    assert!(lifted > 500, "the case is none: {lifted}");
}

/// What passes is told by the finder that names it: the finds that have a name, each under it, and nothing else.
#[test]
fn a_part_of_what_is_found_is_found_under_another_name() {
    let (one, other) = (
        format!("ghp_{}", letters(36)),
        format!("glpat-{}", letters(20)),
    );
    let (named, patterns) = (one.clone(), Patterns::new([]));
    let names = move |pattern: &PatternName, text: &[u8]| {
        let is_it = pattern.as_str() == "github-token" && text == named.as_bytes();
        is_it.then(|| SecretRef::Pattern {
            pattern: "entry-3".parse().expect("a name"),
            project: None,
        })
    };
    let finder = patterns.those_of(&names);
    let text = format!("a {one} and {other}, {{\"a\":\"\\u0067{}\"}}", &one[1..]);
    let Masked::Rewritten(found) = mask(text.as_bytes(), &finder) else {
        panic!("two places have a name: {text}");
    };
    let places: Vec<&str> = (found.places().iter())
        .map(|place| &text[place.was.clone()])
        .collect();
    assert_eq!(places, [one.clone(), format!("\\u0067{}", &one[1..])]);
    for place in found.places() {
        let [SecretRef::Pattern { pattern, .. }] = &place.secrets[..] else {
            panic!("one name: {place:?}");
        };
        assert_eq!(pattern.as_str(), "entry-3");
    }
    assert_eq!(mask(other.as_bytes(), &finder), Masked::Clean);
}

/// What stands at a place is told by each pattern that finds something there and did not have it allowed.
#[test]
fn what_is_found_at_a_place_is_told_by_each_pattern() {
    let token = format!("ghp_{}", letters(36));
    let added = |form: &str| Added {
        name: "of-mine".parse().expect("a name"),
        project: None,
        form: form.parse().expect("a form"),
    };
    let patterns = || Patterns::new([added("ghp_[A-Za-z0-9]{20}")]);
    let text = format!("a {token} b");
    let names = |patterns: &Patterns, at| -> Vec<(String, Range<usize>)> {
        let found = patterns.found_at(text.as_bytes(), at).into_iter();
        found.map(|(name, at)| (name.to_string(), at)).collect()
    };
    let (whole, part) = (2..2 + token.len(), 2..26);
    let both = [
        ("github-token".to_owned(), whole.clone()),
        ("of-mine".to_owned(), part.clone()),
    ];
    for at in [2, 25] {
        let mut now = names(&patterns(), at);
        now.sort_by(|one, other| one.0.cmp(&other.0));
        assert_eq!(now, both, "{at}");
    }
    assert_eq!(names(&patterns(), 26), both[..1]);
    for at in [0, 1, whole.end] {
        assert_eq!(names(&patterns(), at), []);
    }
    let these = These(vec![("github-token", token.clone())]);
    let patterns = patterns().allowing(Some(Arc::new(these)));
    assert_eq!(names(&patterns, 2), both[1..]);
}

/// Neither a value of the vault nor what stands in one is lifted by an allowance.
#[test]
fn a_known_value_is_never_allowed() {
    let token = format!("ghp_{}", letters(36));
    let patterns = allowing([("github-token", &token)]);
    let known = Planted::new(&[(&token, "vault:shop/db")]);
    let both = Together {
        known: &known,
        patterns: &patterns,
    };
    assert!(matches!(
        mask(token.as_bytes(), &both),
        Masked::Rewritten(_)
    ));
}

#[test]
fn a_print_reads_as_it_is_written() {
    let print = TextPrint([0xa1; 32]);
    assert_eq!(print.to_string(), "a1".repeat(32));
    assert_eq!(print.to_string().parse(), Ok(print));
    let mut low = [0; 32];
    low[31] = 0x0f;
    assert_eq!(TextPrint(low).to_string().parse(), Ok(TextPrint(low)));
    for wrong in [
        "",
        "a1",
        &"g".repeat(64),
        &"A1".repeat(32),
        &"a".repeat(63),
        &"a".repeat(65),
    ] {
        assert_eq!(wrong.parse::<TextPrint>(), Err(NoPrint), "{wrong}");
    }
}
