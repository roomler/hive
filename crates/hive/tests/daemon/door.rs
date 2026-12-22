//! The door on every route and on every path of the daemon's own, over the socket: the second line
//! of the checklist of the block.
//!
//! Each test starts the program `hive` as a daemon in a home of its own, through the runner of the
//! test kit, and asks it over the loopback address as a page of a browser or another program would.
//! The routes come from the table of the contract (`ROUTES`) and the paths of the daemon's own from
//! `paths::EXAMPLES`, which a unit test holds to every kind of own path, so a route or a path that
//! is added later is asked here without a change to this file.

use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::time::Duration;

use hive::cli::client::read_answer;
use hive::daemon::paths::{EXAMPLES, Own};
use hive::daemon::ui::is_document;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::routes::{ROUTES, Takes};
use hive_testkit::runner::server::{Daemon, Server as _};

/// The most that a test waits for the daemon to start and to stop, and for each answer: a bound far
/// past what each takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(60);

/// The most that a test waits for a connection that the system is to refuse: Windows tries a
/// refused connection again for about two seconds before it gives up.
const REFUSED_WITHIN: Duration = Duration::from_secs(10);

/// A daemon of a test, started from the program of this build.
fn daemon() -> Daemon {
    Daemon::start(Path::new(env!("CARGO_BIN_EXE_hive")), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"))
}

/// Stops the daemon of a test, which ends at the end of its standard input.
fn stopped(mut daemon: Daemon) {
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert!(
        !stopped.api_file_left,
        "the daemon removes api.json at its stop: {stopped:?}"
    );
}

/// The status of the answer to `method target` with the lines `head` in its head, and the code of
/// its refusal where its body is a problem.
fn ask(port: u16, method: &str, target: &str, head: &str) -> (u16, Option<ErrorCode>) {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    stream.set_write_timeout(Some(WAIT)).expect("a timeout");
    let request = format!(
        "{method} {target} HTTP/1.1\r\n{head}Content-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .unwrap_or_else(|why| panic!("{method} {target}: the request is not written: {why}"));
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answered = read_answer(&answer).unwrap_or_else(|| {
        panic!(
            "{method} {target}: the answer does not read: {}",
            String::from_utf8_lossy(&answer)
        )
    });
    let code = serde_json::from_slice::<Problem>(&answered.body)
        .ok()
        .map(|problem| problem.error);
    (answered.status, code)
}

/// The lines of the head by which a browser says that it opens a document in a tab from a page of
/// another site, as it does for the file of `hive open` and for a link.
const OPENED_FROM_ELSEWHERE: &str =
    "Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: document\r\n";

/// One request that the door refuses: what is wrong with it, the lines of its head, and the code of
/// its refusal.
struct Wrong {
    case: &'static str,
    head: String,
    refused: ErrorCode,
}

/// The heads that the door refuses on any path, with the token of `api.json` where the head
/// carries a credential: no credential, a host of another name or port, and a page of another site
/// or port. A frame of another site is refused on every path as well, and a tab that is opened from
/// one ([`OPENED_FROM_ELSEWHERE`]) on every path but a document of the web UI.
fn wrong_heads(port: u16, token: &str) -> Vec<Wrong> {
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let bearer = format!("Authorization: Bearer {token}\r\n");
    let other_port = if port == u16::MAX { port - 1 } else { port + 1 };
    vec![
        Wrong {
            case: "no credential",
            head: host.clone(),
            refused: ErrorCode::TokenMissing,
        },
        Wrong {
            case: "a Host of another name, rebound to the loopback address",
            head: format!("Host: rebound.test:{port}\r\n{bearer}"),
            refused: ErrorCode::HostRefused,
        },
        Wrong {
            case: "a Host of another port",
            head: format!("Host: 127.0.0.1:{other_port}\r\n{bearer}"),
            refused: ErrorCode::HostRefused,
        },
        Wrong {
            case: "an Origin of another site",
            head: format!("{host}Origin: http://page.test\r\n{bearer}"),
            refused: ErrorCode::OriginRefused,
        },
        Wrong {
            case: "an Origin of another port of the same machine",
            head: format!("{host}Origin: http://127.0.0.1:{other_port}\r\n{bearer}"),
            refused: ErrorCode::OriginRefused,
        },
        Wrong {
            case: "a fetch from another site",
            head: format!("{host}Sec-Fetch-Site: cross-site\r\n{bearer}"),
            refused: ErrorCode::OriginRefused,
        },
        Wrong {
            case: "a frame of another site",
            head: format!(
                "{host}Sec-Fetch-Site: cross-site\r\nSec-Fetch-Mode: navigate\r\nSec-Fetch-Dest: iframe\r\n{bearer}"
            ),
            refused: ErrorCode::OriginRefused,
        },
        Wrong {
            case: A_TAB,
            head: format!("{host}{OPENED_FROM_ELSEWHERE}{bearer}"),
            refused: ErrorCode::OriginRefused,
        },
    ]
}

/// The case of [`wrong_heads`] that a document of the web UI is served in.
const A_TAB: &str = "a tab that is opened from another site";

/// Every request that a test of the door asks: each route of the contract with its example path,
/// and each path of the daemon's own, each with whether it takes a credential.
fn every_path() -> Vec<(&'static str, String, bool)> {
    let routes = ROUTES.iter().map(|route| {
        (
            route.method.name(),
            route.example_path(),
            route.takes != Takes::Code,
        )
    });
    let own = EXAMPLES.iter().map(|(method, path)| {
        let takes = Own::of(path).is_some_and(|own| own.takes_the_token());
        (*method, (*path).to_owned(), takes)
    });
    routes.chain(own).collect()
}

#[test]
fn no_token_a_foreign_origin_or_a_foreign_host_is_refused_on_every_route() {
    let daemon = daemon();
    let port = daemon.address().port();
    let token = daemon.token();
    let mut passed = Vec::new();
    for (method, path, takes_a_credential) in every_path() {
        for wrong in wrong_heads(port, &token) {
            if wrong.refused == ErrorCode::TokenMissing && !takes_a_credential {
                // A page and the route that takes a code take no credential.
                continue;
            }
            if wrong.case == A_TAB && method == "GET" && is_document(&path) {
                // A person opens a document from elsewhere: the test of the pages asks it.
                continue;
            }
            let (status, code) = ask(port, method, &path, &wrong.head);
            if (status, code) != (wrong.refused.status(), Some(wrong.refused)) {
                passed.push(format!(
                    "{method} {path} with {}: {status} {code:?}",
                    wrong.case
                ));
            }
        }
    }
    assert!(
        passed.is_empty(),
        "the door refuses no credential, a foreign host and a foreign origin on every route and every path of the daemon's own, and these were not refused so: {passed:#?}"
    );
    stopped(daemon);
}

#[test]
fn the_credential_of_a_page_is_refused_on_every_path_that_takes_the_token() {
    let daemon = daemon();
    let port = daemon.address().port();
    let token = daemon.token();
    let page = page_credential(port, &token);
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let mut passed = Vec::new();
    for (method, path) in EXAMPLES {
        if !Own::of(path).is_some_and(|own| own.takes_the_token()) {
            continue;
        }
        let answer = ask(
            port,
            method,
            path,
            &format!("{host}Authorization: Bearer {page}\r\n"),
        );
        if answer != (403, Some(ErrorCode::TokenNeeded)) {
            passed.push(format!("{method} {path}: {answer:?}"));
        }
    }
    assert!(
        passed.is_empty(),
        "a path that takes the token of api.json refuses the credential of a page 403 token_needed, and these did not: {passed:#?}"
    );
    stopped(daemon);
}

/// The credential of a page, opened with a code that the token of `api.json` made.
fn page_credential(port: u16, token: &str) -> String {
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let made = body_of(
        port,
        "/v1/codes",
        &format!("{host}Authorization: Bearer {token}\r\n"),
        "",
        201,
    );
    let code = made["code"]
        .as_str()
        .unwrap_or_else(|| panic!("POST /v1/codes gives a code: {made}"))
        .to_owned();
    let opened = body_of(
        port,
        "/v1/open",
        &format!("{host}Content-Type: application/json\r\n"),
        &format!(r#"{{"code":"{code}"}}"#),
        200,
    );
    opened["token"]
        .as_str()
        .unwrap_or_else(|| panic!("POST /v1/open gives a credential: {opened}"))
        .to_owned()
}

/// The body of the answer to `POST target` with `head` and `body`, read as JSON, whose status is
/// `status`, the one that the document gives the route.
fn body_of(port: u16, target: &str, head: &str, body: &str, status: u16) -> serde_json::Value {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    let request = format!(
        "POST {target} HTTP/1.1\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .unwrap_or_else(|why| panic!("POST {target}: the request is not written: {why}"));
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let answered = read_answer(&answer).unwrap_or_else(|| {
        panic!(
            "POST {target}: the answer does not read: {}",
            String::from_utf8_lossy(&answer)
        )
    });
    assert_eq!(
        answered.status,
        status,
        "POST {target}: {}",
        String::from_utf8_lossy(&answered.body)
    );
    serde_json::from_slice(&answered.body)
        .unwrap_or_else(|why| panic!("POST {target}: the body is JSON: {why}"))
}

/// The addresses of this node beside `127.0.0.1` that a test can name without asking the network:
/// the other loopback addresses, and the address of the node on its way out, which a socket of UDP
/// names on its connect without sending anything, where the node has a route.
fn other_addresses() -> Vec<IpAddr> {
    let mut addresses = vec![
        IpAddr::V6(Ipv6Addr::LOCALHOST),
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)),
    ];
    let documentation: [(IpAddr, IpAddr); 2] = [
        (
            IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)),
        ),
        (
            IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
        ),
    ];
    for (any, far) in documentation {
        let Ok(socket) = UdpSocket::bind(SocketAddr::new(any, 0)) else {
            continue;
        };
        if socket.connect(SocketAddr::new(far, 9)).is_err() {
            continue;
        }
        if let Ok(local) = socket.local_addr()
            && !local.ip().is_unspecified()
            && !local.ip().is_loopback()
        {
            addresses.push(local.ip());
        }
    }
    addresses
}

#[test]
fn nothing_listens_on_any_address_but_loopback() {
    let daemon = daemon();
    let port = daemon.address().port();
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), WAIT)
        .unwrap_or_else(|why| panic!("the daemon listens on 127.0.0.1:{port}: {why}"));
    let mut reached = Vec::new();
    for address in other_addresses() {
        let at = SocketAddr::new(address, port);
        if TcpStream::connect_timeout(&at, REFUSED_WITHIN).is_ok() {
            reached.push(at);
        }
    }
    assert!(
        reached.is_empty(),
        "the daemon listens on 127.0.0.1 and on no other address, and these took a connection: {reached:?}"
    );
    stopped(daemon);
}

#[test]
fn a_page_is_served_without_a_credential_and_only_after_the_host_and_the_origin() {
    let daemon = daemon();
    let port = daemon.address().port();
    let token = daemon.token();
    let host = format!("Host: 127.0.0.1:{port}\r\n");
    let pages: Vec<&str> = EXAMPLES
        .iter()
        .filter(|(_, path)| matches!(Own::of(path), Some(Own::Page { .. })))
        .map(|(_, path)| *path)
        .collect();
    assert!(!pages.is_empty(), "the examples hold the pages");
    let mut wrong = Vec::new();
    let mut documents = 0;
    for path in &pages {
        let mut heads = vec![
            host.clone(),
            format!("{host}Origin: http://127.0.0.1:{port}\r\nSec-Fetch-Site: same-origin\r\n"),
        ];
        if is_document(path) {
            heads.push(format!("{host}{OPENED_FROM_ELSEWHERE}"));
            documents += 1;
        }
        for head in heads {
            // The build of a test may hold the web UI or not: a page is the file, or the word that
            // the build holds none, and never a refusal of the door.
            let (status, code) = ask(port, "GET", path, &head);
            let served = status == 200 || (status == 404 && code == Some(ErrorCode::NotFound));
            if !served {
                wrong.push(format!(
                    "GET {path} with {head:?} is not served: {status} {code:?}"
                ));
            }
        }
        for refused in wrong_heads(port, &token) {
            if refused.refused == ErrorCode::TokenMissing
                || (refused.case == A_TAB && is_document(path))
            {
                continue;
            }
            // The same heads without the token: a page carries no credential, and the door holds
            // its host and its origin all the same.
            let head = refused
                .head
                .replace(&format!("Authorization: Bearer {token}\r\n"), "");
            let answer = ask(port, "GET", path, &head);
            if answer != (refused.refused.status(), Some(refused.refused)) {
                wrong.push(format!("GET {path} with {}: {answer:?}", refused.case));
            }
        }
        let answer = ask(port, "POST", path, &host);
        if answer != (405, Some(ErrorCode::MethodNotAllowed)) {
            wrong.push(format!("POST {path}: {answer:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "a page is got without a credential once its host and its origin passed the door, a document from elsewhere too, and these were not so: {wrong:#?}"
    );
    assert_eq!(
        (documents, pages.len()),
        (2, 3),
        "the examples hold two documents, which a person opens from elsewhere, and a file that is none"
    );
    stopped(daemon);
}
