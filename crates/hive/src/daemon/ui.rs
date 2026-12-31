//! The web UI, served from inside the binary, and the mode of development that hands the person to
//! the UI's own dev server.
//!
//! # The pages
//!
//! The build of the web UI (`just ui`) writes `ui/dist`. The build script of this crate reads that
//! folder, or the one that `HIVE_UI_DIST` names, and writes a list of its files into the build,
//! each with its bytes and its content type ([`ASSETS`]): `index.html` and the files under
//! `assets/` alone (`assets.rs`). Where the folder is missing, as in a build of the Rust workspace
//! alone, the list is empty, and a page is answered `404` with the words that the build holds no
//! web UI and that `just ui` builds it. A release is built after `just ui` (block B22). The bytes
//! of a file are sent from the binary as they lie in it, without a copy.
//!
//! The daemon serves `index.html` at `/` and at every path under `/ui/`, where the router of the
//! web UI keeps its views, and each other file at `/assets/<file>`, the folder into which the build
//! of the web UI writes them under hashed names. A page takes no credential, holds nothing of the
//! person, and is answered only after the door (`paths.rs`), and only to `GET`: another method is
//! `405` with `Allow: GET`. Every page carries [`PAGE_HEADERS`]: a policy of content
//! ([`CONTENT_SECURITY_POLICY`]) that lets a page load nothing and call nothing but its own origin,
//! and frame nothing nor be framed, no sniffing of types, no referrer, the opener policy of its own
//! origin, and `no-cache` on `index.html` with `immutable` on the hashed files, each with
//! `Vary: Hive-Nonce`, as the answer to a request with a nonce carries its proof. The policy has one
//! home, the constant: the page of the web UI carries the same text in a tag of its head but for
//! `frame-ancestors`, which a tag cannot carry (block B17).
//!
//! While the daemon still reads its store it serves a small page of its own at each document in place
//! of `index.html` ([`starts`]), which says that Hive starts and asks again by itself, so the web UI
//! comes as soon as the daemon serves (`listen/front.rs`). It holds no script and no style, and
//! nothing of the person either.
//!
//! # A page that is opened from elsewhere
//!
//! The door refuses a request that a browser says came from another site or another port. For the
//! API that is the rule without an exception. A document of the web UI, `/` or a path under
//! `/ui/` ([`is_document`]), has one: a person comes to it from elsewhere. `hive open` hands the
//! browser a file that sends it on to the page, a link stands in a ticket or a chat, and for each
//! of these every browser says `Sec-Fetch-Site: cross-site`. So a document is served after the
//! door refused the origin of its request where all of this holds ([`opened_from_elsewhere`]):
//!
//! - the method is `GET`, and the path is a document and no file under `/assets/`;
//! - the request has no `Origin`, which a fetch that would read the answer and a form that posts
//!   carry;
//! - `Sec-Fetch-Site` is `cross-site` or `same-site`, `Sec-Fetch-Mode` is `navigate` and
//!   `Sec-Fetch-Dest` is `document`, each given once and written as a browser writes it. So the
//!   browser puts the answer into a tab of its own, and into no frame, object or script.
//!
//! No page can write these headers: a browser sets every `Sec-` header and the `Origin` itself.
//! The host is judged before the origin, so a name rebound to the loopback address is refused as
//! before.
//!
//! It is safe for what a document is. It holds nothing of the person and is the same for everyone,
//! so who gets it learns nothing from it. The page that opened it cannot read it, cannot frame it
//! (`frame-ancestors 'none'`), and loses its handle to the window (the opener policy). What the page
//! shows it asks of the API, as its own origin and with the credential that it keeps, which no
//! other page reaches. **So a page may do nothing because it was opened**: whoever makes a link
//! chooses the path, the query and the fragment. An address says what is shown and never what is
//! done, and a command is sent by a click or a key of the person in the page.
//!
//! Two rules of the page follow from it, on paths of block B17. The page repeats no word of its
//! address that has not the form of an id (`isId` of `ui/src/shell/address.ts`), or a link could put
//! a sentence of its writer into it. And a page may open Hive under the pointer of a person who is
//! about to click, so a control that sends a command takes no click and no key in the first half
//! second after its window was shown or came to the front, nor after what it is about changed under
//! it. One control holds that (`ui/src/shell/send/guard.ts`), and no other element sends a command.
//!
//! # The mode of development
//!
//! `hive daemon --dev [<origin>]` starts the door with the origin of the dev server among its
//! origins (`Door::origins`): the dev server proxies `/v1` to the daemon and rewrites `Host`, the
//! browser sees one origin, and the door admits the `Origin` of the dev server, as the module doc
//! of `door.rs` says. In that mode a page of the daemon answers `307` to the same path on the dev
//! server, so a person who opens the daemon's port lands on the UI with its reloads. Nothing passes
//! through the daemon to the dev server: the daemon makes no request of its own.

use hive_api::contract::door::{Asked, headers};
use hive_api::contract::error::ErrorCode;
use hive_api::server::Answer;

/// One file of the web UI.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Asset {
    /// Its path under `ui/dist`, with `/` between folders: `index.html`, `assets/app-1a2b3c.js`.
    pub path: &'static str,
    /// Its bytes.
    pub bytes: &'static [u8],
    /// Its content type.
    pub content_type: &'static str,
}

/// The files of the web UI that this build holds, in the order of their paths, which the build
/// script writes into `OUT_DIR` (`build.rs`).
pub const ASSETS: &[Asset] = include!(concat!(env!("OUT_DIR"), "/ui.rs"));

/// The policy of content of every page: it loads and calls nothing but its own origin, is framed by
/// nothing, and sends no form and sets no base.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// What a page whose build holds no web UI answers, with `404`.
pub const NO_WEB_UI: &str =
    "This build of Hive holds no web UI: build it with `just ui`, and then build Hive again.";

/// The headers of every page, beside those of `Cache-Control` and `Content-Type`.
pub const PAGE_HEADERS: &[(&str, &str)] = &[
    ("Content-Security-Policy", CONTENT_SECURITY_POLICY),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("Cross-Origin-Opener-Policy", "same-origin"),
];

/// What a page path is answered with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Served<'a> {
    /// A file of the build.
    Asset(&'static Asset),
    /// `307` to the same path on the dev server.
    Dev {
        /// The origin of the dev server.
        origin: &'a str,
    },
    /// No file of the build has the path: `404`.
    Nothing,
}

/// Whether `path` is a document of the web UI: `/`, or a path under `/ui/`, where the router of the
/// web UI keeps its views. Each gives `index.html`.
pub fn is_document(path: &str) -> bool {
    path == "/" || path.starts_with("/ui/")
}

/// Whether a page is served to a request that the door refused with `refused`. A page takes no
/// credential, so a request that brought none has passed the host and the origin, and is served
/// (the module doc of `paths.rs`). A request whose origin was refused is served where a person
/// opened a document from elsewhere ([`opened_from_elsewhere`]). Every other refusal stands.
pub fn served_after(refused: ErrorCode, asked: &Asked<'_>) -> bool {
    match refused {
        ErrorCode::TokenMissing => true,
        ErrorCode::OriginRefused => opened_from_elsewhere(asked),
        _ => false,
    }
}

/// Whether a browser says of the request that it opens a document of the web UI in a tab, from a
/// page of another site or another port (the module doc, A page that is opened from elsewhere). A
/// header that is missing, given twice, or of any other text is no such word.
fn opened_from_elsewhere(asked: &Asked<'_>) -> bool {
    let given = |name: &str| {
        let mut values = asked
            .headers
            .iter()
            .filter(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value);
        (values.next(), values.next())
    };
    asked.method == "GET"
        && is_document(asked.path)
        && given("origin") == (None, None)
        && matches!(
            given("sec-fetch-site"),
            (Some("cross-site" | "same-site"), None)
        )
        && given("sec-fetch-mode") == (Some("navigate"), None)
        && given("sec-fetch-dest") == (Some("document"), None)
}

/// What `GET <path>` of a page gives, with `dev` the origin of the dev server in the mode of
/// development: a file of [`ASSETS`].
pub fn page<'a>(path: &str, dev: Option<&'a str>) -> Served<'a> {
    page_of(ASSETS, path, dev)
}

/// What `GET <path>` of a page gives, as [`page`] says, of the files `assets`: `/` and every path
/// under `/ui/` give `index.html`, and `/assets/<path>` the file of that path.
pub fn page_of<'a>(assets: &'static [Asset], path: &str, dev: Option<&'a str>) -> Served<'a> {
    if let Some(origin) = dev {
        return Served::Dev { origin };
    }
    let wanted = if is_document(path) {
        "index.html"
    } else if path.starts_with("/assets/") {
        path.trim_start_matches('/')
    } else {
        return Served::Nothing;
    };
    assets
        .iter()
        .find(|asset| asset.path == wanted)
        .map_or(Served::Nothing, Served::Asset)
}

/// The headers of a file of the web UI: the headers of a page, its type, how long a browser keeps
/// it, and `Vary: Hive-Nonce`. The page itself is asked again at each load, so that a new build is
/// seen at once, and a file under `assets/`, whose name holds a hash of its content, is kept for a
/// year. The answer to a request with a nonce carries the proof of that nonce, so a cache keeps a
/// file apart for each nonce and never hands a kept proof to a request with another nonce, or a
/// copy without a proof to a request with one. The page carries it as well: `no-cache` with no
/// validator already sends each load to the daemon, and the `Vary` holds where a cache keeps a
/// page longer than `no-cache` lets it.
pub fn headers_of(asset: &Asset) -> Vec<(&'static str, String)> {
    let mut headers: Vec<(&'static str, String)> = PAGE_HEADERS
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect();
    headers.push(("Content-Type", asset.content_type.to_owned()));
    let kept = if asset.path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    headers.push(("Cache-Control", kept.to_owned()));
    headers.push(("Vary", hive_api::contract::proof::NONCE.to_owned()));
    headers
}

/// The answer to a document of the web UI while the daemon reads its store: `503` with the page
/// that says so, which no cache keeps, and `Retry-After` with `retry_after` seconds.
///
/// The browser asks for `path` with `query` again by itself after as many seconds. The page names
/// that address, since a browser takes a refresh with none, on an address with a fragment, for a
/// move within the page and asks nothing. The fragment is left out: the code that `hive open` puts
/// there is one of the start before, which no daemon takes any more.
pub fn starts(path: &str, query: &str, retry_after: &str) -> Answer {
    let address = if query.is_empty() {
        attribute(path)
    } else {
        attribute(&format!("{path}?{query}"))
    };
    let body = format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n\
         <meta http-equiv=\"refresh\" content=\"{retry_after};url={address}\">\n\
         <title>Hive starts</title>\n<h1>Hive starts</h1>\n\
         <p>It reads its store, which takes longer the more events the store holds. \
         This page opens by itself once Hive is ready.</p>\n</html>\n"
    );
    let mut headers: Vec<(&'static str, String)> = PAGE_HEADERS
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect();
    headers.push(("Content-Type", "text/html; charset=utf-8".to_owned()));
    headers.push(("Cache-Control", "no-store".to_owned()));
    headers.push(("Retry-After", retry_after.to_owned()));
    Answer {
        status: 503,
        headers,
        body: body.into_bytes(),
    }
}

/// `text` as the value of an attribute between double quotes holds it.
fn attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The answer that sends a page to the dev server of the web UI: `307` to the same path and query
/// there, which no browser keeps.
pub fn to_dev(origin: &str, path: &str, query: &str) -> Answer {
    let location = if query.is_empty() {
        format!("{origin}{path}")
    } else {
        format!("{origin}{path}?{query}")
    };
    let mut headers = headers(307, &[]);
    headers.push(("Location", location));
    Answer {
        status: 307,
        headers,
        body: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_api::server::Answer;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::assets::{content_type, embedded};
    use crate::daemon::hub::testing::{Hubbed, PORT, code, hub_with};
    use crate::daemon::hub::{Given, Hub, Served as HubServed};

    /// A build of the web UI of the test's own making: the page, files under `assets/`, and files
    /// that the build leaves out. It gives the table of what is embedded, as the build script makes
    /// it, which lives as long as the test process.
    fn built(test: &Home) -> &'static [Asset] {
        let dist = test.folder().join("dist");
        for (path, text) in [
            ("index.html", "<!doctype html><title>Hive</title>"),
            ("assets/index-1a2b3c.js", "export {};"),
            ("assets/index-4d5e6f.css", "body{}"),
            ("assets/fonts/text-7a8b9c.woff2", "wOF2"),
            (".vite/manifest.json", "{}"),
            ("favicon.ico", "icon"),
        ] {
            let at = path.split('/').fold(dist.clone(), |at, part| at.join(part));
            fs::create_dir_all(at.parent().expect("a folder above")).expect("the folders");
            fs::write(&at, text).expect("a file of the build");
        }
        let assets: Vec<Asset> = embedded(&dist)
            .expect("the build reads")
            .into_iter()
            .map(|(path, lies)| Asset {
                content_type: content_type(&path),
                path: Box::leak(path.into_boxed_str()),
                bytes: Box::leak(fs::read(lies).expect("a file reads").into_boxed_slice()),
            })
            .collect();
        Box::leak(assets.into_boxed_slice())
    }

    /// The daemon's hub of a test, which serves `assets`, with `dev` the origin of a dev server.
    fn serving(assets: &'static [Asset], dev: Option<&str>) -> Hubbed {
        let mut hubbed = hub_with(7, |mut parts, token| {
            if let Some(origin) = dev {
                parts.door.origins.push(origin.to_owned());
            }
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    dev: dev.map(str::to_owned),
                    ..Given::default()
                },
            )
        });
        hubbed.hub.serving(assets);
        hubbed
    }

    /// What `GET path` with the host of the daemon, no credential and `more` headers is served.
    fn got(hubbed: &mut Hubbed, path: &str, more: &[(&str, &str)]) -> HubServed {
        let host = format!("127.0.0.1:{PORT}");
        let mut headers = vec![("Host", host.as_str())];
        headers.extend_from_slice(more);
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        hubbed.hub.serve(&crate::daemon::hub::Request {
            method: "GET",
            path,
            query,
            headers: &headers,
            body: b"",
        })
    }

    /// The answer whole of what was served, where it is one.
    fn whole(served: HubServed) -> Answer {
        match served {
            HubServed::Whole(answer) => answer,
            HubServed::Asset(asset) => panic!("a file was served: {}", asset.path),
            HubServed::Stream(_) => panic!("a stream was served"),
            HubServed::List(_) => panic!("a list of the events was served"),
            HubServed::Aside(..) => panic!("work beside the lock of the hub was served"),
            HubServed::Reading(..) => panic!("a read of bodies was served"),
            HubServed::Working(_) | HubServed::Behind(..) => {
                panic!("a command with work before it was served")
            }
            HubServed::Stop(_) => panic!("the stop was served"),
            HubServed::Waits(_) => panic!("a job was handed to the writer of the store"),
            HubServed::Telemetry(_) => panic!("a body of telemetry was served"),
        }
    }

    /// The page of a start asks for its own address again, by name, and no sign of the address ends
    /// the attribute that holds it.
    #[test]
    fn the_page_of_a_start_asks_for_its_own_address_again() {
        for (path, query, asks) in [
            ("/", "", "/"),
            ("/ui/runs", "", "/ui/runs"),
            (
                "/ui/a\"><b>",
                "x=1&y=\"<2>",
                "/ui/a&quot;&gt;&lt;b&gt;?x=1&amp;y=&quot;&lt;2&gt;",
            ),
        ] {
            let page = String::from_utf8(starts(path, query, "2").body).expect("a text");
            assert!(
                page.contains(&format!(
                    "<meta http-equiv=\"refresh\" content=\"2;url={asks}\">\n"
                )),
                "{page}"
            );
        }
    }

    #[test]
    fn every_file_of_the_build_is_served_with_its_type_and_the_headers_of_a_page() {
        let test = Home::new("ui").expect("a folder of the test");
        let assets = built(&test);
        assert_eq!(
            assets.iter().map(|asset| asset.path).collect::<Vec<_>>(),
            [
                "assets/fonts/text-7a8b9c.woff2",
                "assets/index-1a2b3c.js",
                "assets/index-4d5e6f.css",
                "index.html",
            ]
        );
        let mut hubbed = serving(assets, None);
        for asset in assets {
            // The page is at `/`, and every other file at its path.
            let path = if asset.path == "index.html" {
                "/".to_owned()
            } else {
                format!("/{}", asset.path)
            };
            let HubServed::Asset(served) = got(&mut hubbed, &path, &[]) else {
                panic!("{path} is served from the build");
            };
            assert_eq!(served, asset, "{path} is its own file");
            let headers = headers_of(served);
            let header = |name: &str| {
                headers
                    .iter()
                    .find(|(named, _)| named.eq_ignore_ascii_case(name))
                    .map(|(_, value)| value.as_str())
            };
            assert_eq!(
                header("Content-Type"),
                Some(content_type(asset.path)),
                "{path}"
            );
            // The headers of a page, written out here and not taken from the table of this file, so
            // that a header that leaves the table fails here.
            for (name, value) in [
                (
                    "Content-Security-Policy",
                    "default-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
                ),
                ("X-Content-Type-Options", "nosniff"),
                ("Referrer-Policy", "no-referrer"),
                ("Cross-Origin-Opener-Policy", "same-origin"),
            ] {
                assert_eq!(header(name), Some(value), "{path} carries {name}");
            }
            for (name, value) in PAGE_HEADERS {
                assert_eq!(header(name), Some(*value), "{path} carries {name}");
            }
            let kept = if asset.path == "index.html" {
                "no-cache"
            } else {
                "public, max-age=31536000, immutable"
            };
            assert_eq!(header("Cache-Control"), Some(kept), "{path}");
            // A cache keeps a file apart for each nonce, as its proof is of that nonce.
            assert_eq!(header("Vary"), Some("Hive-Nonce"), "{path}");
        }
        for path in ["/", "/ui/runs", "/ui/runs/one?tab=tree"] {
            assert!(
                matches!(got(&mut hubbed, path, &[]), HubServed::Asset(asset) if asset.path == "index.html"),
                "{path} gives the page"
            );
        }
        let answer = whole(got(&mut hubbed, "/assets/missing.js", &[]));
        assert_eq!(
            (answer.status, code(&answer)),
            (404, Some(ErrorCode::NotFound)),
            "a file that the build does not hold"
        );
        // What the build leaves out is no page: the door answers it as any path outside `/v1`.
        for path in ["/.vite/manifest.json", "/favicon.ico", "/index.html"] {
            let answer = whole(got(&mut hubbed, path, &[]));
            assert!(
                answer.status >= 400 && code(&answer).is_some(),
                "{path}: {}",
                answer.status
            );
        }
        let asked = hubbed.hub.serve(&crate::daemon::hub::Request {
            method: "POST",
            path: "/",
            query: "",
            headers: &[("Host", &format!("127.0.0.1:{PORT}"))],
            body: b"",
        });
        let answer = whole(asked);
        assert_eq!(answer.status, 405, "a page is got, and nothing else");
        assert!(
            answer
                .headers
                .iter()
                .any(|(name, value)| *name == "Allow" && value == "GET"),
            "{:?}",
            answer.headers
        );
        let mut empty = serving(&[], None);
        let answer = whole(got(&mut empty, "/", &[]));
        let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
        assert_eq!(
            (answer.status, problem.message.as_str()),
            (404, NO_WEB_UI),
            "a build without the web UI says so"
        );
    }

    #[test]
    fn a_page_of_another_site_or_a_rebound_name_gets_no_page() {
        let test = Home::new("ui-sites").expect("a folder of the test");
        let mut hubbed = serving(built(&test), None);
        let own = format!("http://127.0.0.1:{PORT}");
        for (case, headers) in [
            (
                "a page of another site",
                vec![("Origin", "https://site.example")],
            ),
            (
                "a page of the daemon's address on another port",
                vec![("Origin", "http://127.0.0.1:1")],
            ),
            (
                "a fetch of another site",
                vec![("Sec-Fetch-Site", "cross-site")],
            ),
        ] {
            let answer = whole(got(&mut hubbed, "/", &headers));
            assert!(
                code(&answer).is_some() && answer.status >= 400,
                "{case} gets no page: {}",
                answer.status
            );
        }
        for host in [
            "site.example",
            "site.example:4317",
            "127.0.0.1:1",
            "localhost.example",
        ] {
            let served = hubbed.hub.serve(&crate::daemon::hub::Request {
                method: "GET",
                path: "/",
                query: "",
                headers: &[("Host", host)],
                body: b"",
            });
            let answer = whole(served);
            assert!(
                code(&answer).is_some() && answer.status >= 400,
                "a name rebound to the loopback address, {host}, gets no page: {}",
                answer.status
            );
        }
        assert!(
            matches!(
                got(&mut hubbed, "/", &[("Origin", own.as_str())]),
                HubServed::Asset(_)
            ),
            "the daemon's own origin gets its page"
        );
        assert!(
            matches!(
                got(&mut hubbed, "/", &[("Sec-Fetch-Site", "same-origin")]),
                HubServed::Asset(_)
            ),
            "a fetch of the same origin gets the page"
        );
    }

    /// The headers of a browser that opens a document in a tab from a page of another site.
    const FROM_ELSEWHERE: [(&str, &str); 3] = [
        ("Sec-Fetch-Site", "cross-site"),
        ("Sec-Fetch-Mode", "navigate"),
        ("Sec-Fetch-Dest", "document"),
    ];

    /// Whether the door refused the origin of what was served.
    fn refused_for_its_origin(served: HubServed) -> bool {
        matches!(served, HubServed::Whole(answer) if answer.status == 403 && code(&answer) == Some(ErrorCode::OriginRefused))
    }

    /// Every combination of the four headers that say where a request comes from, each missing,
    /// given with each word of a browser, in other letters, and twice, on a document, on a file of
    /// the web UI, on routes of the API and on paths of the daemon's own. Of all those whose
    /// `Sec-Fetch-Site` is not the daemon's own, the ones that open a document in a tab are served,
    /// and the origin of every other is refused.
    #[test]
    fn of_the_requests_of_elsewhere_only_one_that_opens_a_document_in_a_tab_is_served() {
        let test = Home::new("ui-elsewhere").expect("a folder of the test");
        let mut hubbed = serving(built(&test), None);
        let host = format!("127.0.0.1:{PORT}");
        let own = format!("http://127.0.0.1:{PORT}");
        let own_sites: [&[&str]; 3] = [&[], &["none"], &["same-origin"]];
        let sites: [&[&str]; 11] = [
            &[],
            &["none"],
            &["same-origin"],
            &["same-site"],
            &["cross-site"],
            &["Cross-Site"],
            &["elsewhere"],
            &[""],
            &["cross-site", "cross-site"],
            &["none", "cross-site"],
            &["cross-site, cross-site"],
        ];
        let modes: [&[&str]; 9] = [
            &[],
            &["navigate"],
            &["Navigate"],
            &["no-cors"],
            &["cors"],
            &["same-origin"],
            &["websocket"],
            &["navigate", "navigate"],
            &["no-cors", "navigate"],
        ];
        let dests: [&[&str]; 11] = [
            &[],
            &["document"],
            &["DOCUMENT"],
            &["iframe"],
            &["frame"],
            &["object"],
            &["embed"],
            &["empty"],
            &["script"],
            &["document", "document"],
            &["iframe", "document"],
        ];
        let origins: [&[&str]; 5] = [
            &[],
            &[own.as_str()],
            &["null"],
            &["https://site.example"],
            &[""],
        ];
        let targets = [
            ("GET", "/"),
            ("GET", "/ui/"),
            ("GET", "/ui/runs/one"),
            ("HEAD", "/ui/runs/one"),
            ("get", "/ui/runs/one"),
            ("POST", "/ui/runs/one"),
            ("GET", "/ui"),
            ("GET", "/assets/index-1a2b3c.js"),
            ("GET", "/index.html"),
            ("GET", "/v1/installation"),
            ("GET", "/v1/events/live"),
            ("POST", "/v1/open"),
            ("POST", "/hooks/claude-code"),
            ("POST", "/daemon/stop"),
        ];
        let mut opened = Vec::new();
        let mut asked = 0;
        for site in sites {
            for mode in modes {
                for dest in dests {
                    for origin in origins {
                        let mut headers = vec![("Host", host.as_str())];
                        for (name, values) in [
                            ("Origin", origin),
                            ("Sec-Fetch-Site", site),
                            ("Sec-Fetch-Mode", mode),
                            ("Sec-Fetch-Dest", dest),
                        ] {
                            headers.extend(values.iter().map(|value| (name, *value)));
                        }
                        let ours = own_sites.contains(&site)
                            && (origin.is_empty() || origin == [own.as_str()]);
                        for (method, path) in targets {
                            asked += 1;
                            let served = hubbed.hub.serve(&crate::daemon::hub::Request {
                                method,
                                path,
                                query: "",
                                headers: &headers,
                                body: b"",
                            });
                            let page = matches!(served, HubServed::Asset(asset) if asset.path == "index.html");
                            let refused = !page && refused_for_its_origin(served);
                            if ours {
                                assert!(
                                    !refused,
                                    "{method} {path} of the daemon's own page, or of a person who typed its address, is not refused for its origin: {headers:?}"
                                );
                            } else if page {
                                opened.push((method, path, site, mode, dest, origin));
                            } else {
                                assert!(
                                    refused,
                                    "{method} {path} of elsewhere is refused for its origin: {headers:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(asked, 11 * 9 * 11 * 5 * 14, "every combination is asked");
        let (mode, dest, no_origin): (&[&str], &[&str], &[&str]) =
            (&["navigate"], &["document"], &[]);
        let mut expected = Vec::new();
        for site in [&["same-site"] as &[&str], &["cross-site"]] {
            for path in ["/", "/ui/", "/ui/runs/one"] {
                expected.push(("GET", path, site, mode, dest, no_origin));
            }
        }
        assert_eq!(
            opened, expected,
            "these requests of elsewhere are served, and no other"
        );
    }

    #[test]
    fn a_document_opened_from_elsewhere_is_framed_by_nothing_and_leaves_its_opener() {
        let test = Home::new("ui-opened").expect("a folder of the test");
        let mut hubbed = serving(built(&test), None);
        for path in ["/", "/ui/cockpit", "/ui/runs/one?project=two"] {
            // The names of headers in any letters and any order, as each browser and version of HTTP
            // writes them.
            for upper in [false, true] {
                let mut headers = FROM_ELSEWHERE.map(|(name, value)| {
                    let name = if upper {
                        name.to_ascii_uppercase()
                    } else {
                        name.to_ascii_lowercase()
                    };
                    (name, value)
                });
                headers.reverse();
                let headers: Vec<(&str, &str)> = headers
                    .iter()
                    .map(|(name, value)| (name.as_str(), *value))
                    .collect();
                let HubServed::Asset(asset) = got(&mut hubbed, path, &headers) else {
                    panic!("{path} is opened from elsewhere: {headers:?}");
                };
                assert_eq!(asset.path, "index.html", "{path}");
                let sent = headers_of(asset);
                for (name, holds) in [
                    ("Content-Security-Policy", "frame-ancestors 'none'"),
                    ("Cross-Origin-Opener-Policy", "same-origin"),
                ] {
                    assert!(
                        sent.iter()
                            .any(|(named, value)| *named == name && value.contains(holds)),
                        "{path} carries {name}: {holds}: {sent:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_rebound_name_gets_no_document_whatever_the_browser_says_of_the_request() {
        let test = Home::new("ui-rebound").expect("a folder of the test");
        let mut hubbed = serving(built(&test), None);
        for host in [
            format!("site.example:{PORT}"),
            "127.0.0.1:1".to_owned(),
            "127.0.0.1".to_owned(),
        ] {
            let mut headers = vec![("Host", host.as_str())];
            headers.extend(FROM_ELSEWHERE);
            let answer = whole(hubbed.hub.serve(&crate::daemon::hub::Request {
                method: "GET",
                path: "/ui/cockpit",
                query: "",
                headers: &headers,
                body: b"",
            }));
            assert_eq!(
                (answer.status, code(&answer)),
                (403, Some(ErrorCode::HostRefused)),
                "{host}"
            );
        }
    }

    #[test]
    fn in_the_mode_of_development_a_page_is_sent_to_the_dev_server() {
        let test = Home::new("ui-dev").expect("a folder of the test");
        let dev = "http://localhost:5173";
        let mut hubbed = serving(built(&test), Some(dev));
        for (path, location) in [
            ("/", "http://localhost:5173/"),
            (
                "/ui/runs?tab=tree",
                "http://localhost:5173/ui/runs?tab=tree",
            ),
            (
                "/assets/index-1a2b3c.js",
                "http://localhost:5173/assets/index-1a2b3c.js",
            ),
        ] {
            let answer = whole(got(&mut hubbed, path, &[]));
            assert_eq!(answer.status, 307, "{path}");
            assert!(
                answer
                    .headers
                    .iter()
                    .any(|(name, value)| *name == "Location" && value == location),
                "{path} is sent to {location}: {:?}",
                answer.headers
            );
        }
        let answer = whole(got(&mut hubbed, "/ui/cockpit", &FROM_ELSEWHERE));
        assert_eq!(
            answer.status, 307,
            "a document that a person opens from elsewhere is sent to the dev server as well"
        );
        assert!(
            refused_for_its_origin(got(&mut hubbed, "/assets/index-1a2b3c.js", &FROM_ELSEWHERE)),
            "a file that is no document is refused to another site here too"
        );
        let token = hubbed.token.clone();
        let answer = hubbed.ask("GET", "/v1/installation", &token, &[("Origin", dev)], b"");
        assert_eq!(
            answer.status, 200,
            "the door admits the origin of the dev server, which proxies /v1"
        );
        let answer = whole(got(&mut hubbed, "/", &[("Origin", "https://site.example")]));
        assert!(
            answer.status >= 400 && code(&answer).is_some(),
            "another site gets no page in the mode of development either"
        );
    }
}
