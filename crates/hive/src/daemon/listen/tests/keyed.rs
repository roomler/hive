//! What a client asks of the key of the hooks, of a daemon whose home went under it. Windows moves no folder that
//! holds an open store.

use super::*;
use crate::daemon::hook_key;

/// A daemon that serves asks whether its home stands before it changes the file of the key: the file of another home
/// at the path stays, and nothing is made where nothing is.
#[test]
fn the_key_of_another_home_is_neither_turned_nor_forgotten() {
    for another in [true, false] {
        for body in [&br#"{"turn":true}"#[..], br#"{"forget":true}"#] {
            let home = TestHome::new("keyed").expect("a home of the test");
            let away = TestHome::new("keyed-away").expect("a place to move it to");
            let new = TestHome::new("keyed-by").expect("another home");
            fs::write(new.folder().join(hook_key::FILE), "of another daemon").expect("its file");
            let (diagnostics, said) = Diagnostics::new();
            let started = started_saying(&home, diagnostics);
            key_of_the_hooks(&started);
            let (port, hub) = (started.port, Arc::clone(&started.hub));
            let bearer = format!("Bearer {}", started.token.as_str());
            let (_stop, served) = serving_within(
                started,
                Bounds {
                    spool: TICK,
                    ..Bounds::DAEMON
                },
            );
            let host = format!("127.0.0.1:{port}");
            // The first answer comes from the serving, which gave the keys their look by then.
            let anything = format!(
                "GET /v1/installation HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
            );
            assert!(
                read_answer(&raw_answer(port, &anything)).is_some(),
                "the daemon serves"
            );
            fs::rename(home.folder(), away.folder()).expect("the home moves away");
            if another {
                fs::rename(new.folder(), home.folder()).expect("another takes its place");
            }
            let answer = (hub.lock().unwrap_or_else(PoisonError::into_inner)).handle(&Request {
                method: "POST",
                path: "/daemon/hook-key",
                query: "",
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body,
            });
            assert!(answer.status >= 500, "it is refused: {}", answer.status);
            ended_for_its_home(&served, &said);
            if another {
                let kept = fs::read_to_string(home.folder().join(hook_key::FILE));
                assert_eq!(kept.expect("the file"), "of another daemon");
            } else {
                assert!(!home.folder().exists(), "nothing is made at the path");
            }
        }
    }
}
