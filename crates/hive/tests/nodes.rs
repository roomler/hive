//! The delivery of a release to a node, end to end on this computer: the fake carrier of the kit
//! stands for the carrier and runs each step here, in a profile of the test, and the release is
//! one that the test makes from the `hive` binary that cargo built and serves on the loopback
//! address. No test reaches a real carrier, a real node or the network.
//!
//! The run of the selftest from the stage, with its report read, comes with the check across the
//! landscape, after the selftest's command lands.

use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

use hive_testkit::nodes::carrier::fake::World;
use hive_testkit::nodes::carrier::roomler::Roomler;
use hive_testkit::nodes::carrier::{Carrier, Ran, Target};
use hive_testkit::nodes::landscape::NodeSystem;
use hive_testkit::nodes::release::{self, Release, Staged};
use hive_testkit::nodes::remote::{
    FETCH_LIMIT, Reach, SHORT_LIMIT, Step, UNREACHED, line, shell_of,
};
use hive_testkit::runner::home::Home;
use serde_json::json;

/// The node of the tests, an invented name.
const NODE: &str = "box-e";

/// The run of the tests.
const RUN: &str = "r9";

/// The version of the releases that the tests make.
const VERSION: &str = "0.0.9";

/// A server of the files of `folder` on the loopback address, which answers each request on a
/// thread of its own until the test ends, and its URL, ending with `/`.
fn serve(folder: &Path) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port on the loopback address");
    let address = listener.local_addr().expect("the address of the server");
    let folder = folder.to_path_buf();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let folder = folder.clone();
            thread::spawn(move || answer(stream, &folder));
        }
    });
    format!("http://{address}/")
}

/// Answers one request for a file at the top of `folder`.
fn answer(stream: TcpStream, folder: &Path) {
    let mut reader = BufReader::new(&stream);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    loop {
        let mut header = String::new();
        match reader.read_line(&mut header) {
            Ok(0) | Err(_) => break,
            Ok(_) if header.trim().is_empty() => break,
            Ok(_) => {}
        }
    }
    let name = first
        .split_whitespace()
        .nth(1)
        // A proxy is asked for the whole URL, and a server for its path.
        .map(|asked| asked.strip_prefix("http://forge.invalid").unwrap_or(asked))
        .and_then(|path| path.strip_prefix('/'))
        .filter(|name| !name.is_empty() && !name.contains(['/', '\\']) && name != &"..");
    let (status, body) = match name.map(|name| fs::read(folder.join(name))) {
        Some(Ok(body)) => ("200 OK", body),
        _ => ("404 Not Found", b"not found\n".to_vec()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let mut writer = &stream;
    let _ = writer.write_all(head.as_bytes());
    let _ = writer.write_all(&body);
    let _ = writer.flush();
}

/// A node of this computer's system: the fake carrier over a world with one device, with the
/// variables that put the root of the selftest under `profile` and keep a proxy of the computer
/// off the loopback address.
struct Node {
    _world_home: Home,
    _world: World,
    carrier: Roomler,
    system: NodeSystem,
    root: PathBuf,
}

impl Node {
    fn new(word: &str, profile: &Path) -> Self {
        let (system, _) = release::here().expect("this computer has a target of a release");
        let world_home = Home::new(word).expect("a home of the world");
        let device = json!({
            "kind": "agent",
            "id": "626f782d65000000000000000000",
            "name": NODE,
            "os": "linux",
            "presence": "online",
            "is_online": true,
            "tags": ["hive-test"],
            "reachable": true,
            "is_self": false,
        });
        let world = World::make(&world_home.folder().join("world"), &json!([device]), &[])
            .expect("a world");
        let mut carrier = world
            .carrier(std::time::Duration::from_secs(300))
            .expect("the fake carrier is built");
        let set = |name: &str, value: &Path| (OsString::from(name), value.as_os_str().to_owned());
        let root = match system {
            NodeSystem::Windows => {
                carrier.vars.push(set("LOCALAPPDATA", profile));
                profile.join("hive-selftest")
            }
            NodeSystem::MacOs => {
                carrier.vars.push(set("HOME", profile));
                profile.join("Library/Caches/hive-selftest")
            }
            NodeSystem::Linux | NodeSystem::Wsl => {
                carrier.vars.push(set("XDG_CACHE_HOME", profile));
                carrier.vars.push(set("HOME", profile));
                profile.join("hive-selftest")
            }
        };
        for name in ["NO_PROXY", "no_proxy"] {
            carrier
                .vars
                .push((OsString::from(name), OsString::from("127.0.0.1")));
        }
        Node {
            _world_home: world_home,
            _world: world,
            carrier,
            system,
            root,
        }
    }

    /// Runs `step` on the node within `limit`, and gives what the carrier answered: a command
    /// that ran, whatever its code.
    fn run(&self, step: &Step, limit: std::time::Duration) -> Ran {
        let made = line(
            step,
            self.system,
            &Reach::Direct(shell_of(self.system)),
            RUN,
        )
        .expect("a line for the node");
        let target = Target {
            name: NODE,
            shell: shell_of(self.system),
        };
        self.carrier
            .run(&target, &made, limit)
            .unwrap_or_else(|failure| panic!("{}: {failure:?}", step.name()))
    }

    /// The stage of the run.
    fn stage(&self) -> PathBuf {
        self.root.join(format!("stage-{RUN}"))
    }
}

/// A release of the built binary, made in `folder` and served from it.
fn staged(folder: &Path) -> Staged {
    fs::create_dir_all(folder).expect("the folder of the release");
    let base = serve(folder);
    Staged::make(
        folder,
        Path::new(env!("CARGO_BIN_EXE_hive")),
        VERSION,
        &base,
    )
    .expect("a release of the built binary")
}

/// The archive of this computer in a release.
fn archive(release: &Release) -> String {
    let (system, arch) = release::here().expect("a target");
    release
        .archive(system, arch)
        .expect("the release holds the archive of this computer")
}

/// The node fetches the archive of its target over its own path, prints its sum, which holds
/// against the release's, and unpacks it into the stage, where the binary stands at its top. An
/// archive that something on the path rewrote fails the step of the sum by the name of the
/// archive, and names nothing else.
#[test]
fn a_rewritten_archive_fails_the_sum_by_name() {
    let home = Home::new("nodes-sum").expect("a home");
    let staged = staged(&home.folder().join("release"));
    assert_eq!(
        Release::fetch(&staged.release.base),
        Ok(staged.release.clone()),
        "the home reads the release over its own path"
    );
    let file = archive(&staged.release);
    let node = Node::new("nodes-sum-world", &home.folder().join("profile with space"));

    let fetched = node.run(
        &Step::Fetch {
            url: staged.release.url(&file),
            file: file.clone(),
            proxy: None,
        },
        FETCH_LIMIT,
    );
    assert_eq!(fetched.code, 0, "the fetch: {fetched:?}");
    let summed = node.run(&Step::Sum { file: file.clone() }, SHORT_LIMIT);
    assert_eq!(summed.code, 0, "the sum: {summed:?}");
    assert_eq!(staged.release.hold(&file, &summed.output), Ok(()));
    let unpacked = node.run(&Step::Unpack { file: file.clone() }, SHORT_LIMIT);
    assert_eq!(unpacked.code, 0, "the unpack: {unpacked:?}");
    let binary = if cfg!(windows) { "hive.exe" } else { "hive" };
    assert_eq!(
        fs::read(node.stage().join(binary)).expect("the unpacked binary"),
        fs::read(env!("CARGO_BIN_EXE_hive")).expect("the built binary"),
        "the stage holds the binary of the release"
    );

    let mut bytes = fs::read(staged.folder.join(&file)).expect("the archive");
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(staged.folder.join(&file), &bytes).expect("the rewritten archive");
    let fetched = node.run(
        &Step::Fetch {
            url: staged.release.url(&file),
            file: file.clone(),
            proxy: None,
        },
        FETCH_LIMIT,
    );
    assert_eq!(fetched.code, 0, "the fetch: {fetched:?}");
    let summed = node.run(&Step::Sum { file: file.clone() }, SHORT_LIMIT);
    assert_eq!(summed.code, 0, "the sum: {summed:?}");
    let failed = staged
        .release
        .hold(&file, &summed.output)
        .expect_err("a rewritten archive fails its sum");
    assert!(failed.contains(&file), "{failed}");
    assert!(!failed.contains(NODE), "{failed}");
}

/// A server of the release that is down fails the fetch with a code that says that the node did not
/// reach it, a server that lacks the archive with another, and the clean after it removes the stage
/// that the fetch made, and the root with it.
#[test]
fn a_server_that_is_down_fails_the_fetch_and_the_stage_is_cleaned() {
    let home = Home::new("nodes-down").expect("a home");
    let staged = staged(&home.folder().join("release"));
    let file = archive(&staged.release);
    let down = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address");
        drop(listener);
        format!("http://{address}/")
    };
    assert!(
        Release::fetch(&down).is_err(),
        "the home reads no release from a server that is down"
    );
    let node = Node::new("nodes-down-world", &home.folder().join("profile"));

    let fetched = node.run(
        &Step::Fetch {
            url: format!("{down}{file}"),
            file: file.clone(),
            proxy: None,
        },
        FETCH_LIMIT,
    );
    assert!(
        UNREACHED.contains(&fetched.code),
        "the fetch from a server that is down: {fetched:?}"
    );
    assert!(node.stage().is_dir(), "the fetch made the stage");
    let missing = node.run(
        &Step::Fetch {
            url: staged.release.url("hive-0.0.9-nothing.tar.gz"),
            file: "nothing.tar.gz".to_owned(),
            proxy: None,
        },
        FETCH_LIMIT,
    );
    assert!(
        missing.code != 0 && !UNREACHED.contains(&missing.code),
        "the fetch of a file the server lacks reached the server: {missing:?}"
    );

    let cleaned = node.run(&Step::CleanAfter, SHORT_LIMIT);
    assert_eq!(cleaned.code, 0, "the clean: {cleaned:?}");
    assert!(!node.stage().exists(), "the clean removed the stage");
    assert!(
        !node.root.exists(),
        "the clean removed the root, which the fetch made and nothing else is in"
    );
}

/// A node whose only way out is a proxy fetches through the one that the landscape names for it: the
/// host of the URL resolves nowhere, and without the proxy the node does not reach it.
#[cfg(unix)]
#[test]
fn the_proxy_of_the_landscape_is_the_way_of_the_fetch() {
    let home = Home::new("nodes-proxy").expect("a home");
    let staged = staged(&home.folder().join("release"));
    let file = archive(&staged.release);
    let node = Node::new("nodes-proxy-world", &home.folder().join("profile"));
    let fetch = |proxy: Option<String>| {
        node.run(
            &Step::Fetch {
                url: format!("http://forge.invalid/{file}"),
                file: file.clone(),
                proxy,
            },
            FETCH_LIMIT,
        )
    };
    let alone = fetch(None);
    assert!(
        UNREACHED.contains(&alone.code),
        "without a proxy: {alone:?}"
    );
    // The server of the test answers as a proxy does.
    let through = fetch(Some(staged.release.base.clone()));
    assert_eq!(through.code, 0, "through the proxy: {through:?}");
    let summed = node.run(&Step::Sum { file: file.clone() }, SHORT_LIMIT);
    assert_eq!(staged.release.hold(&file, &summed.output), Ok(()));
}
