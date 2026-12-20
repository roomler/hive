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
//! # The mode of development
//!
//! `hive daemon --dev [<origin>]` starts the door with the origin of the dev server among its
//! origins (`Door::origins`): the dev server proxies `/v1` to the daemon and rewrites `Host`, the
//! browser sees one origin, and the door admits the `Origin` of the dev server, as the module doc
//! of `door.rs` says. In that mode a page of the daemon answers `307` to the same path on the dev
//! server, so a person who opens the daemon's port lands on the UI with its reloads. Nothing passes
//! through the daemon to the dev server: the daemon makes no request of its own.

use hive_api::contract::door::headers;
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
    let wanted = if path == "/" || path.starts_with("/ui/") {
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
            HubServed::Stop(_) => panic!("the stop was served"),
            HubServed::Waits(_) => panic!("a job was handed to the writer of the store"),
            HubServed::Telemetry(_) => panic!("a body of telemetry was served"),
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
