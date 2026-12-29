//! The tests of the gate of a value: the use of a grant through the route, the start of the
//! daemon's vault, each field of a change held to the book, and a file of the vault that another
//! may read, on each system (decision T179). Every token and value is invented, and no assertion
//! prints a token, a value or the words of a refusal.

use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use hive_core::event::secret::Delivery;
use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_vault::folder::Files;
use hive_vault::scope::{Line, Step, Tree, UseOf};
use hive_vault::vault::VaultError;

use super::{Folder, Joined, added, everywhere, handle, let_others_read, refusal_of, store_body};
use crate::daemon::hub::Hub;
use crate::daemon::hub::testing::hub_with;
use crate::vault::files::HomeFiles;
use crate::vault::serve::{Held, Opened};
use crate::vault::{By, NotOpened, SETTINGS, open};

/// The use of a session of a test on `node`, whose ids are made of `n`.
pub(super) fn session(node: NodeId, n: u8) -> UseOf {
    let at = Timestamp::from_unix_millis(7).unwrap();
    UseOf {
        node,
        tree: Tree {
            run: Some(RunId::new(at, [n; 10])),
            agent: Some(AgentId::new(at, [n.wrapping_add(1); 10])),
            session: Some(SessionId::new(at, [n.wrapping_add(2); 10])),
        },
        line: Line(vec![Step {
            project: ProjectId::new(at, [1; 10]),
            sealed: false,
            limit: None,
        }]),
        role: Some("builder".parse().unwrap()),
        actor: None,
    }
}

/// Whether `hay` holds `needle`, which is not empty.
fn holds(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|window| window == needle)
}

/// Every file under `folder`, with what it holds.
fn tree(folder: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            tree(&path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            out.push((path, bytes));
        }
    }
}

/// Fails where `needle` is in the log, an answer, `more` or a file of the home, and names the
/// place and never the needle.
fn nowhere(joined: &Joined, what: &str, needle: &[u8], more: &[(&str, &[u8])]) {
    let log = joined.texts().join("\n");
    assert!(!holds(log.as_bytes(), needle), "the log holds {what}");
    let answers = joined
        .answers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(!holds(&answers, needle), "an answer holds {what}");
    for (place, bytes) in more {
        assert!(!holds(bytes, needle), "{place} holds {what}");
    }
    let mut files = Vec::new();
    tree(joined.home.folder(), &mut files);
    assert!(!files.is_empty());
    for (_, bytes) in files {
        assert!(!holds(&bytes, needle), "a file of the home holds {what}");
    }
}

/// The body of `secrets.use` with the token `token`.
fn body(token: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "grant": token })).unwrap()
}

/// The use route admits a live grant for a handle that it names and nothing else, writes nothing
/// for a token of no grant, and says the token nowhere.
#[test]
fn the_use_route_admits_a_live_grant_alone_and_never_says_its_token() {
    let joined = Joined::new("gate-use");
    let key = added(&joined, "acme/key", Delivery::Helper, 0);
    added(&joined, "acme/other", Delivery::Helper, 1);
    added(&joined, "acme/env", Delivery::Environment, 2);
    let vault = joined.vault();
    let (grant, token) = vault
        .grant(&session(joined.node, 7), std::slice::from_ref(&key))
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant");
    let text = token.expose(str::to_owned);
    let to = |name: &str| format!("/v1/secrets/vault%3Aacme%2F{name}/use");
    let mut words: Vec<u8> = Vec::new();

    let admitted = joined.ask("POST", &to("key"), &body(&text), true);
    assert_eq!(admitted.status, 202, "a live grant that names the handle");
    let used = joined.events("secret.used");
    assert_eq!(used.len(), 1);
    assert!(used[0].get("actor").is_none_or(serde_json::Value::is_null));
    assert_eq!(used[0]["data"]["handle"], "vault:acme/key");

    let unnamed = joined.ask("POST", &to("other"), &body(&text), true);
    assert_eq!(unnamed.status, 422, "a handle that the grant does not name");
    let denied = joined.events("secret.denied");
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0]["data"]["reason"]["kind"], "grant_unnamed");

    // A handle that the book does not hold names nothing, and a live grant that asks for it is
    // noted as unknown.
    let none = joined.ask("POST", &to("none"), &body(&text), true);
    assert_eq!(none.status, 404, "a handle that the book does not hold");
    let denied = joined.events("secret.denied");
    assert_eq!(denied.len(), 2);
    assert_eq!(denied[1]["data"]["handle"], "vault:acme/none");
    assert_eq!(denied[1]["data"]["reason"]["kind"], "unknown");

    let env = joined.ask("POST", &to("env"), &body(&text), true);
    assert_eq!(env.status, 422, "a handle of the environment");

    let (_, other) = vault
        .grant(&session(joined.node, 40), &[handle("acme/other")])
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a second grant");
    let other = other.expose(str::to_owned);
    let crossed = joined.ask("POST", &to("key"), &body(&other), true);
    assert_eq!(crossed.status, 422, "the grant of another session");

    vault.revoke(&grant).unwrap();
    let revoked = joined.ask("POST", &to("key"), &body(&text), true);
    assert_eq!(revoked.status, 422, "a revoked grant");
    let denied = joined.events("secret.denied");
    assert_eq!(
        denied.last().unwrap()["data"]["reason"]["kind"],
        "grant_revoked"
    );
    assert_eq!(
        joined.events("secret.used").len(),
        1,
        "one use was admitted"
    );
    let written = joined.texts().len();

    let planted = String::from_utf8(joined.canary.values()[3].clone()).unwrap();
    let off = {
        let mut off = text.clone();
        let last = off.pop().unwrap();
        off.push(if last == '0' { '1' } else { '0' });
        off
    };
    for (case, sent) in [
        ("a planted value as the token", planted.clone()),
        ("the token one character off", off),
        ("an empty token", String::new()),
    ] {
        let answer = joined.ask("POST", &to("key"), &body(&sent), true);
        assert_eq!(answer.status, 422, "{case}");
        words.extend_from_slice(&answer.body);
    }
    assert_eq!(
        joined.texts().len(),
        written,
        "a token of no grant writes nothing"
    );

    for (case, sent) in [
        ("the token alone", text.as_bytes().to_vec()),
        (
            "the token under another name",
            serde_json::to_vec(&serde_json::json!({ "token": text })).unwrap(),
        ),
        ("a planted value alone", planted.as_bytes().to_vec()),
    ] {
        let answer = joined.ask("POST", &to("key"), &sent, true);
        assert_eq!(answer.status, 400, "{case}");
    }
    let segment = joined.ask(
        "POST",
        &format!("/v1/secrets/{text}/use"),
        &body(&text),
        true,
    );
    assert_eq!(segment.status, 400, "the token as the segment");
    let query = joined.ask("GET", &format!("/v1/secrets?grant={text}"), b"", false);
    words.extend_from_slice(&query.body);
    let header = {
        let mut hubbed = joined.hubbed.lock().unwrap_or_else(PoisonError::into_inner);
        let bearer = hubbed.token.clone();
        hubbed.ask(
            "POST",
            &to("key"),
            &bearer,
            &[(hive_api::contract::command::COMMAND, text.as_str())],
            &body(&text),
        )
    };
    assert_eq!(header.status, 400, "the token as the id of the command");
    words.extend_from_slice(&header.body);
    let bearer = {
        let mut hubbed = joined.hubbed.lock().unwrap_or_else(PoisonError::into_inner);
        hubbed.ask(
            "POST",
            &to("key"),
            &format!("Bearer {text}"),
            &[(
                hive_api::contract::command::COMMAND,
                "019af463-8f9b-7001-8203-0405ffffffff",
            )],
            &body(&text),
        )
    };
    assert_eq!(bearer.status, 401, "the token as the bearer");
    words.extend_from_slice(&bearer.body);

    nowhere(
        &joined,
        "the token",
        text.as_bytes(),
        &[("the words", &words)],
    );
    nowhere(&joined, "the second token", other.as_bytes(), &[]);
    joined.no_value_anywhere(&[("the words", &words)]);
}

/// The daemon's vault opens as the book, without reading `vault.toml`, and ends every grant of a
/// daemon before, so that its token admits nothing.
#[test]
fn the_daemon_opens_the_book_and_ends_every_grant_of_a_daemon_before() {
    let joined = Joined::new("gate-start");
    let key = added(&joined, "acme/key", Delivery::Helper, 0);
    let (_, token) = joined
        .vault()
        .grant(&session(joined.node, 7), std::slice::from_ref(&key))
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant");
    let at = Timestamp::from_unix_millis(7).unwrap();
    crate::daemon::ids::write_ids(
        joined.home.folder(),
        &hive_store::ingest::Home {
            node: joined.node,
            person: PersonId::new(at, [3; 10]),
            unfiled: ProjectId::new(at, [4; 10]),
        },
    )
    .unwrap();
    // A vault.toml that names no store this build knows: the person's vault reads it and does
    // not open, and the daemon's opens without reading it, so it asks for no store of the system.
    HomeFiles
        .write(
            &joined.home.folder().join(SETTINGS),
            b"system = \"keychain\"\n",
        )
        .unwrap();
    assert!(matches!(
        open(joined.home.folder(), By::Person),
        Err(NotOpened::Settings(1))
    ));
    let grants = joined.home.folder().join("vault").join("grants");
    assert_eq!(HomeFiles.list(&grants).unwrap().len(), 1);
    assert!(
        joined.book().admit(&token, &key).is_ok(),
        "the grant admits before the start"
    );
    let opened = Opened::of(joined.home.folder());
    let book = opened
        .vault()
        .expect("the daemon's vault opens")
        .expect("the home holds a vault");
    assert!(
        HomeFiles.list(&grants).unwrap().is_empty(),
        "every grant of a daemon before is gone"
    );
    assert!(matches!(book.admit(&token, &key), Err(VaultError::Grant)));
    assert!(
        book.helper(&key).is_err(),
        "the daemon's vault reads no value"
    );
    joined.no_value_anywhere(&[]);
}

/// A daemon of a home that holds no vault makes none, at its start or at a request, and answers
/// as over a book that holds no record; the person's first add makes the vault, and the daemon
/// opens it at the request after, with no start again, so that a use of a grant is admitted.
#[test]
fn the_daemon_makes_no_vault_and_opens_the_one_that_the_first_add_makes() {
    let joined = Joined::fresh("gate-first-add");
    let folder = crate::vault::folder(joined.home.folder());
    assert!(!folder.exists(), "the start of the daemon makes no vault");
    let listed = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200, "the list of a home with no vault");
    let listed: serde_json::Value = serde_json::from_slice(&listed.body).expect("a page");
    assert_eq!(listed["items"], serde_json::json!([]));
    let to = "/v1/secrets/vault%3Aacme%2Fkey/use";
    let early = joined.ask("POST", to, &body("hive_grant_aaaaaaaaaaaaaaaa"), true);
    assert_eq!(early.status, 404, "a use before the vault stands");
    let one = joined.ask("GET", "/v1/secrets/vault%3Aacme%2Fkey", b"", false);
    assert_eq!(one.status, 404, "a handle before the vault stands");
    assert!(!folder.exists(), "a request makes no vault");

    let key = added(&joined, "acme/key", Delivery::Helper, 0);
    assert!(folder.is_dir(), "the add makes the vault");
    let (_, token) = joined
        .vault()
        .grant(&session(joined.node, 7), std::slice::from_ref(&key))
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant");
    let text = token.expose(str::to_owned);
    let admitted = joined.ask("POST", to, &body(&text), true);
    assert_eq!(admitted.status, 202, "a use after the first add");
    assert_eq!(joined.events("secret.used").len(), 1);
    assert!(joined.events("secret.denied").is_empty());
    joined.no_value_anywhere(&[]);
}

/// A vault that the daemon opened and kept, and that is taken away while the daemon runs, is
/// answered as no vault at the request after: the list is empty, and a handle names nothing.
#[test]
fn a_vault_taken_away_while_the_daemon_runs_is_answered_as_no_vault() {
    let joined = Joined::fresh("gate-taken-away");
    let key = added(&joined, "acme/key", Delivery::Helper, 0);
    let listed = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200);
    let listed: serde_json::Value = serde_json::from_slice(&listed.body).expect("a page");
    assert_eq!(
        listed["items"].as_array().map(Vec::len),
        Some(1),
        "the daemon opens and keeps the vault"
    );
    let (_, token) = joined
        .vault()
        .grant(&session(joined.node, 7), std::slice::from_ref(&key))
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant");
    let text = token.expose(str::to_owned);
    let store = store_body(&joined, &key);

    std::fs::remove_dir_all(crate::vault::folder(joined.home.folder())).unwrap();
    let listed = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(listed.status, 200, "the list of a vault taken away");
    let listed: serde_json::Value = serde_json::from_slice(&listed.body).expect("a page");
    assert_eq!(
        listed["items"],
        serde_json::json!([]),
        "a vault taken away is no vault: Opened::vault"
    );
    let one = joined.ask("GET", "/v1/secrets/vault%3Aacme%2Fkey", b"", false);
    assert_eq!(one.status, 404, "a handle of a vault taken away");
    let to = "/v1/secrets/vault%3Aacme%2Fkey/use";
    let used = joined.ask("POST", to, &body(&text), true);
    assert_eq!(used.status, 404, "a use of a vault taken away");
    assert!(joined.events("secret.used").is_empty());
    let stored = joined.ask("POST", "/v1/secrets", &store, true);
    assert_eq!(stored.status, 422);
    assert!(
        String::from_utf8_lossy(&stored.body).contains("The home holds no vault"),
        "a command is answered as in a home that holds no vault, not over the vault kept: \
         Opened::vault: {}",
        String::from_utf8_lossy(&stored.body)
    );
}

/// A folder of the vault whose id the person's first add has not yet written is no vault yet: a
/// request answers as over a book that holds no record, writes nothing, and meets no lock of the
/// add. A vault that stands and does not open at a request refuses that request alone: the daemon
/// keeps no such error, and the request after the add opens the vault.
#[test]
fn a_request_opens_the_vault_only_once_it_stands_and_opens() {
    let joined = Joined::fresh("gate-first-held");
    let folder = hive_vault::folder::Folder::at(crate::vault::folder(joined.home.folder()));
    HomeFiles.folder(folder.root()).unwrap();
    let held = folder.lock().expect("the lock of the first add");
    let early = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(early.status, 200, "a folder with no id is no vault yet");
    assert!(!folder.id_file().exists(), "a request writes no id");
    drop(held);
    HomeFiles.write(&folder.id_file(), b"no id").unwrap();
    let unread = joined.ask("GET", "/v1/secrets", b"", false);
    assert_eq!(unread.status, 500, "an id that does not read");
    HomeFiles.remove(&folder.id_file()).unwrap();
    added(&joined, "acme/key", Delivery::Helper, 0);
    let one = joined.ask("GET", "/v1/secrets/vault%3Aacme%2Fkey", b"", false);
    assert_eq!(one.status, 200, "the request after the add opens the vault");
    joined.no_value_anywhere(&[]);
}

/// A revoked grant that asks for a handle that the vault does not hold is answered as a handle that
/// names nothing, and writes no event, as no live grant asked.
#[test]
fn a_revoked_grant_that_asks_for_a_handle_that_names_nothing_writes_nothing() {
    let joined = Joined::new("gate-revoked-none");
    let key = added(&joined, "acme/key", Delivery::Helper, 0);
    let vault = joined.vault();
    let (grant, token) = vault
        .grant(&session(joined.node, 7), std::slice::from_ref(&key))
        .unwrap()
        .after(|_| Ok::<(), ()>(()))
        .unwrap()
        .expect("a grant");
    vault.revoke(&grant).unwrap();
    let text = token.expose(str::to_owned);
    let none = joined.ask(
        "POST",
        "/v1/secrets/vault%3Aacme%2Fnone/use",
        &body(&text),
        true,
    );
    assert_eq!(
        none.status, 404,
        "a revoked grant on a handle that names nothing"
    );
    assert!(joined.events("secret.denied").is_empty());
    assert!(joined.events("secret.used").is_empty());
    joined.no_value_anywhere(&[]);
}

/// The node of the hub of a test, as its installation names it.
fn node_of(hubbed: &mut crate::daemon::hub::testing::Hubbed) -> NodeId {
    let bearer = hubbed.token.clone();
    let installation = hubbed.ask("GET", "/v1/installation", &bearer, &[], b"");
    let installation: serde_json::Value =
        serde_json::from_slice(&installation.body).expect("the installation reads");
    serde_json::from_value(installation["node"].clone()).expect("the installation names its node")
}

/// A daemon without a vault for its node, and one whose vault did not open, answer a look `500`
/// and refuse each command `422`, writing nothing: the build serves the routes, so none answers
/// `501`, and the installation names `secrets`.
#[test]
fn a_daemon_without_its_vault_answers_no_route_and_writes_nothing() {
    let mut none = hub_with(31, |parts, _| Hub::new(parts));
    let mut opened = hub_with(33, |parts, _| Hub::new(parts));
    let node = node_of(&mut opened);
    let _held = Held::hold(
        node,
        Arc::new(Opened::over(Err("an invented reason".to_owned()))),
    );
    for (hubbed, n) in [(&mut none, 1), (&mut opened, 3)] {
        check_no_vault(hubbed, n);
    }
}

/// A look `500`, a store and a use `422`, nothing written, the token in no answer, and
/// `secrets` named by the installation.
fn check_no_vault(hubbed: &mut crate::daemon::hub::testing::Hubbed, n: u32) {
    let bearer = hubbed.token.clone();
    let installation = hubbed.ask("GET", "/v1/installation", &bearer, &[], b"");
    let installation: serde_json::Value =
        serde_json::from_slice(&installation.body).expect("the installation reads");
    assert!(
        installation["serves"]
            .as_array()
            .is_some_and(|serves| serves.iter().any(|resource| resource == "secrets")),
        "the installation names secrets"
    );
    let look = hubbed.ask("GET", "/v1/secrets", &bearer, &[], b"");
    assert_eq!(look.status, 500, "a look, case {n}");
    let id = format!("019af463-8f9b-7001-8203-04050000000{n}");
    let command = [(hive_api::contract::command::COMMAND, id.as_str())];
    let store = serde_json::to_vec(&serde_json::json!({
        "handle": "vault:acme/key",
        "backend": "system",
        "delivery": "helper",
        "scope": everywhere(),
        "guard": "guarded",
    }))
    .unwrap();
    let stored = hubbed.ask("POST", "/v1/secrets", &bearer, &command, &store);
    assert_eq!(stored.status, 422, "a store, case {n}");
    let id = format!("019af463-8f9b-7001-8203-04050000000{}", n + 1);
    let command = [(hive_api::contract::command::COMMAND, id.as_str())];
    let used = hubbed.ask(
        "POST",
        "/v1/secrets/vault%3Aacme%2Fkey/use",
        &bearer,
        &command,
        &body("an-invented-token-0000"),
    );
    assert_eq!(used.status, 422, "a use, case {n}");
    assert!(!holds(&used.body, b"an-invented-token-0000"));
    // A body that does not read is refused by step 4 of the order of a route, before the vault.
    let id = format!("019af463-8f9b-7001-8203-0405000000a{n}");
    let command = [(hive_api::contract::command::COMMAND, id.as_str())];
    let unread = hubbed.ask("POST", "/v1/secrets", &bearer, &command, b"{\"handle\": 7}");
    assert_eq!(unread.status, 400, "a body that does not read, case {n}");
    assert!(hubbed.texts().is_empty(), "nothing is written, case {n}");
}

/// A `store` is refused where any one field is not the book's, and a `scope` where its scope is
/// not the book's, each writing nothing.
#[test]
fn each_field_of_a_change_is_held_to_the_book() {
    let joined = Joined::new("gate-fields");
    let key = added(&joined, "acme/held", Delivery::Environment, 0);
    let record = joined.book().record(&key).unwrap().unwrap();
    let base = serde_json::json!({
        "handle": record.handle,
        "backend": record.backend,
        "delivery": record.delivery,
        "scope": record.scope,
        "guard": record.guard,
    });
    assert_eq!(base["backend"], "system");
    assert_eq!(base["delivery"], "environment");
    assert_eq!(base["guard"], "guarded");
    let narrow = serde_json::json!({
        "projects": {"kind": "every"},
        "roles": {"kind": "every"},
        "nodes": {"kind": "only", "only": []},
    });
    for (field, value) in [
        ("backend", serde_json::json!("file")),
        ("delivery", serde_json::json!("helper")),
        ("scope", narrow.clone()),
        ("guard", serde_json::json!("too_short")),
    ] {
        let mut sent = base.clone();
        sent[field] = value;
        let answer = joined.ask(
            "POST",
            "/v1/secrets",
            &serde_json::to_vec(&sent).unwrap(),
            true,
        );
        assert_eq!(
            answer.status, 422,
            "a store whose {field} is not the book's"
        );
    }
    let target = "/v1/secrets/vault%3Aacme%2Fheld/scope";
    let scoped = joined.ask(
        "POST",
        target,
        &serde_json::to_vec(&serde_json::json!({ "scope": narrow })).unwrap(),
        true,
    );
    assert_eq!(scoped.status, 422, "a scope that is not the book's");
    assert!(joined.texts().is_empty(), "each refusal wrote nothing");
    let fits = joined.ask(
        "POST",
        "/v1/secrets",
        &serde_json::to_vec(&base).unwrap(),
        true,
    );
    assert_eq!(
        fits.status, 202,
        "the store of the record as the book holds it"
    );
    joined.no_value_anywhere(&[]);
}

/// What the files of a test of a read hold, which no words of a refusal may hold.
const PLANTED: &[u8] = b"gate-planted-key-material-0000";

/// The command that the words of a refusal end with, run as a person pastes it, in `folder`.
fn paste(words: &str, folder: &Path) {
    let (_, command) = words.rsplit_once(" with ").expect("the words end with it");
    let shell: &[&str] = if cfg!(windows) {
        &["powershell", "-NoProfile", "-NonInteractive", "-Command"]
    } else {
        &["sh", "-c"]
    };
    let ran = std::process::Command::new(shell[0])
        .args(&shell[1..])
        .arg(command)
        .current_dir(folder)
        .output()
        .expect("the shell runs");
    assert!(ran.status.success(), "{command}: {ran:?}");
}

/// A home whose path holds a command is a name to the shell in the command that a refusal gives:
/// pasted, it makes the file its owner's alone and runs nothing that the name says. Where no line
/// can hold the path, the words name no command, and hold no sign that moves the text of a
/// terminal.
#[test]
fn the_command_of_a_refusal_runs_nothing_that_the_path_says() {
    let folder = Folder::new("gate-quoted");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    let run = if cfg!(windows) { "ni ran" } else { "touch ran" };
    let refused = |name: &str| {
        let home = folder.0.join(name);
        files.folder(&home).unwrap();
        let path = home.join("key.txt");
        files.write(&path, PLANTED).unwrap();
        let_others_read(&path);
        let words = refusal_of(&path, name).to_string();
        assert!(!holds(words.as_bytes(), PLANTED), "{name}: the words");
        (path, words)
    };
    for name in [
        "a plain (one)".to_owned(),
        format!("a$({run})b"),
        format!("a'; {run}; 'b"),
        format!("a`{run}`b"),
    ] {
        let (path, words) = refused(&name);
        let plain = name.starts_with("a plain");
        assert_eq!(
            words.contains(" in PowerShell with "),
            cfg!(windows) && !plain,
            "{words}"
        );
        paste(&words, &folder.0);
        assert!(!folder.0.join("ran").exists(), "{words}");
        assert_eq!(files.read(&path).expect(&name), PLANTED, "{name}");
    }
    let (_, words) = refused("a\u{202e}b");
    assert!(words.contains("a\\u{202e}b"), "{words}");
    assert!(words.contains("by hand"), "{words}");
    for sign in ["\u{202e}", "chmod", "icacls"] {
        assert!(!words.contains(sign), "{words}");
    }
}

/// Runs the command of `icacls` that the words of a refusal of `path` give, as given.
#[cfg(windows)]
fn run_the_fix(words: &str, path: &Path) {
    let shown = path.display().to_string();
    let lead = format!("icacls \"{shown}\" ");
    let at = words
        .find(&lead)
        .expect("the words give the command of icacls");
    let mut args = vec![shown];
    args.extend(
        words[at + lead.len()..]
            .split_whitespace()
            .map(str::to_owned),
    );
    let ran = std::process::Command::new("icacls")
        .args(&args)
        .output()
        .expect("icacls runs");
    assert!(ran.status.success(), "the command of the words ran");
}

/// On Windows each reader besides the owner and SYSTEM is refused, an ACE flagged inherited and
/// one that a folder hands down among them, with words whose command makes the file readable by
/// its owner again; an ACE that reads no data passes.
#[cfg(windows)]
#[test]
fn on_windows_every_reader_besides_the_owner_and_system_is_refused() {
    use crate::daemon::home::testing::acl;
    let folder = Folder::new("gate-acl");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    let user = acl::user_text();
    let own = |more: &str| format!("D:P(A;;FA;;;{user})(A;;FA;;;SY){more}");
    let refused: [(&str, String, &[&str]); 7] = [
        (
            "users-and-everyone",
            own("(A;;FR;;;BU)(A;;FR;;;WD)"),
            &["S-1-5-32-545", "S-1-1-0"],
        ),
        ("authenticated", own("(A;;GR;;;AU)"), &["S-1-5-11"]),
        (
            "administrators",
            own("(A;;FR;;;S-1-5-32-544)"),
            &["S-1-5-32-544"],
        ),
        ("data-alone", own("(A;;0x1;;;RD)"), &["S-1-5-32-555"]),
        ("deny-first", own("(D;;FR;;;AN)(A;;FR;;;WD)"), &["S-1-1-0"]),
        (
            "inherited",
            format!("D:AI(A;;FA;;;{user})(A;;FA;;;SY)(A;ID;FR;;;BU)"),
            &["S-1-5-32-545"],
        ),
        ("null", "D:NO_ACCESS_CONTROL".to_owned(), &["everyone"]),
    ];
    for (case, sddl, named) in refused {
        let path = folder.0.join(format!("{case}.txt"));
        files.write(&path, PLANTED).unwrap();
        acl::set_dacl(&path, &sddl);
        let refusal = refusal_of(&path, case);
        assert_eq!(
            refusal.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{case}"
        );
        let words = refusal.to_string();
        let named_all = named.iter().all(|sid| words.contains(sid));
        assert!(
            named_all && words.contains(&path.display().to_string()),
            "{case}: who and where"
        );
        assert!(
            !holds(words.as_bytes(), PLANTED),
            "{case}: the words hold the file"
        );
        run_the_fix(&words, &path);
        assert_eq!(
            files.read(&path).expect(case),
            PLANTED,
            "{case}: read after the fix"
        );
    }
    // A folder that hands an ACE of Users down, and a file made in it as the system makes it.
    let below = folder.0.join("handed");
    std::fs::create_dir(&below).unwrap();
    acl::set_dacl(
        &below,
        &format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FR;;;BU)"),
    );
    let path = below.join("key.txt");
    std::fs::write(&path, PLANTED).unwrap();
    let inherited =
        |(flags, _, sid): &(u8, u32, String)| flags & 0x10 != 0 && sid == "S-1-5-32-545";
    assert!(
        acl::dacl_of(&path).aces.iter().any(inherited),
        "an inherited ACE of Users"
    );
    let refusal = refusal_of(&path, "an inherited ACE of Users");
    assert_eq!(refusal.kind(), std::io::ErrorKind::PermissionDenied);
    let words = refusal.to_string();
    assert!(words.contains("S-1-5-32-545"), "the words name the Users");
    run_the_fix(&words, &path);
    assert_eq!(files.read(&path).expect("read after the fix"), PLANTED);
    // An ACE that reads no data, or that applies only to what is made in a folder, passes.
    for (case, more) in [
        ("inherit-only", "(A;OIIO;FR;;;WD)"),
        ("attributes", "(A;;0x80;;;WD)"),
        ("read-control", "(A;;RC;;;WD)"),
        ("execute", "(A;;0x20;;;WD)"),
    ] {
        let path = folder.0.join(format!("{case}.txt"));
        files.write(&path, PLANTED).unwrap();
        acl::set_dacl(&path, &own(more));
        assert_eq!(files.read(&path).expect(case), PLANTED, "{case}");
    }
}

/// On Linux and macOS each mode that gives the group or others a bit is refused, with words whose
/// `chmod` makes the file readable again; a link to a private file, a FIFO and a folder are
/// refused.
#[cfg(unix)]
#[test]
fn on_unix_modes_links_and_other_files_are_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = Folder::new("gate-modes");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    for mode in [
        0o644, 0o640, 0o604, 0o620, 0o602, 0o610, 0o601, 0o660, 0o606,
    ] {
        let path = folder.0.join(format!("m{mode:o}.txt"));
        files.write(&path, PLANTED).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        let refusal = refusal_of(&path, "a mode of others");
        assert_eq!(
            refusal.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{mode:o}"
        );
        let words = refusal.to_string();
        let fix = format!("chmod 600 \"{}\"", path.display());
        assert!(words.contains(&fix), "{mode:o}: the words give the chmod");
        assert!(
            !holds(words.as_bytes(), PLANTED),
            "{mode:o}: the words hold the file"
        );
        let fixed = std::process::Command::new("chmod")
            .arg("600")
            .arg(&path)
            .status()
            .unwrap();
        assert!(fixed.success());
        assert_eq!(
            files.read(&path).unwrap(),
            PLANTED,
            "{mode:o}: read after the fix"
        );
    }
    for mode in [0o600, 0o400, 0o700] {
        let path = folder.0.join(format!("own{mode:o}.txt"));
        files.write(&path, PLANTED).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(files.read(&path).unwrap(), PLANTED, "{mode:o}");
    }
    let fifo = folder.0.join("fifo.txt");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::set_permissions(&fifo, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(
        refusal_of(&fifo, "a FIFO").kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let inner = folder.0.join("inner.txt");
    std::fs::create_dir(&inner).unwrap();
    std::fs::set_permissions(&inner, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        refusal_of(&inner, "a folder").kind(),
        std::io::ErrorKind::PermissionDenied
    );
}

/// On macOS an entry of the access list that lets another read, change or take away a file of mode
/// 0600, or change its rights or its owner, refuses it, also behind entries that deny or that allow
/// another right, and one that the folder hands down as well, with words whose `chmod -N` makes
/// it readable again; an entry that denies, or that allows none of these rights, passes.
#[cfg(target_os = "macos")]
#[test]
fn on_macos_an_access_list_that_lets_another_in_is_refused() {
    let folder = Folder::new("gate-access-list");
    let files = HomeFiles;
    files.folder(&folder.0).unwrap();
    let chmod = |args: &[&str], path: &Path| {
        let ran = std::process::Command::new("chmod")
            .args(args)
            .arg(path)
            .status()
            .unwrap();
        assert!(ran.success(), "chmod {}", args.join(" "));
    };
    let path = folder.0.join("key.txt");
    files.write(&path, PLANTED).unwrap();
    chmod(&["+a", "everyone deny delete"], &path);
    assert_eq!(files.read(&path).unwrap(), PLANTED, "an entry that denies");
    for right in [
        "read",
        "write",
        "append",
        "delete",
        "writesecurity",
        "chown",
    ] {
        chmod(&["+a", "everyone deny delete"], &path);
        chmod(&["+a", "group:staff allow readattr,execute"], &path);
        assert_eq!(files.read(&path).unwrap(), PLANTED, "before {right}");
        chmod(&["+a", &format!("everyone allow {right}")], &path);
        let refusal = refusal_of(&path, right);
        assert_eq!(
            refusal.kind(),
            std::io::ErrorKind::PermissionDenied,
            "{right}"
        );
        let words = refusal.to_string();
        let fix = format!("chmod -N \"{}\"", path.display());
        assert!(words.contains(&fix), "{right}: the words give the chmod");
        assert!(
            !holds(words.as_bytes(), PLANTED),
            "{right}: the words hold the file"
        );
        chmod(&["-N"], &path);
        assert_eq!(
            files.read(&path).unwrap(),
            PLANTED,
            "{right}: read after the fix"
        );
    }

    let below = folder.0.join("handed");
    files.folder(&below).unwrap();
    chmod(&["+a", "everyone allow read,file_inherit"], &below);
    let path = below.join("key.txt");
    files.write(&path, PLANTED).unwrap();
    let refusal = refusal_of(&path, "an entry that the folder hands down");
    assert_eq!(refusal.kind(), std::io::ErrorKind::PermissionDenied);
}
