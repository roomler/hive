//! The one-time codes that a page handed in, so that `hive open` learns whether the browser opened
//! its page.
//!
//! `hive open` gives a browser a file that leads to the page with a code, and the browser tells it
//! nothing of what came of that: a browser that cannot read the file, or that shows a refusal, looks
//! from there as one that shows the page. The daemon knows, since a page hands its code in before
//! anything else (`POST /v1/open`). So the command asks `POST /daemon/code` ([`CODE`]) with the code
//! that it was given:
//!
//! - `{"code":"<code>"}` is answered `200` with `{"used":true}` once a page handed the code in and
//!   got a credential for it, and with `{"used":false}` as long as none did, for a code that expired
//!   or that the daemon never made as well.
//! - It asks and changes nothing. The contract holds no such question: `POST /v1/open` says by its
//!   refusal that a code is dead, and takes the code from the page where it is not.
//! - It takes the token of `api.json` alone, as each path of the daemon's own (`paths.rs`): what
//!   makes a code asks for it.
//!
//! The daemon remembers as many used codes as may wait at once ([`CODES_MOST`]), the latest, in
//! memory alone. Each is dead, so none is a secret any more.
//!
//! [`CODE`]: super::paths::CODE

use std::collections::VecDeque;

use hive_api::contract::door::{CODES_MOST, Code, OpenRequest};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::routes::Method;
use hive_api::server::{self, Answer};
use serde::{Deserialize, Serialize};

/// The answer to `POST /daemon/code`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CodeUsed {
    /// Whether a page handed the code in and got a credential for it.
    pub used: bool,
}

/// The codes that pages handed in, the latest [`CODES_MOST`].
#[derive(Debug, Default)]
pub struct Used(VecDeque<Code>);

impl Used {
    /// Remembers the code of `body`, the body of a `POST /v1/open` that gave a credential.
    pub fn note(&mut self, body: &[u8]) {
        if let Ok(OpenRequest { code }) = serde_json::from_slice(body) {
            if self.0.len() >= CODES_MOST {
                self.0.pop_front();
            }
            self.0.push_back(code);
        }
    }

    /// The answer to `POST /daemon/code`, which passed the door with the token of `api.json`, in the
    /// order of a route: a method other than `POST` is `405` with `Allow: POST`, a query
    /// `400 bad_parameter`, and a body that names no code `400 bad_body`.
    pub fn answer(&self, method: &str, query: &str, body: &[u8]) -> Answer {
        if method != "POST" {
            return server::problem(
                &Problem::new(ErrorCode::MethodNotAllowed, "A code is asked for by POST."),
                &[Method::Post],
            );
        }
        if !query.is_empty() {
            return server::problem(
                &Problem::new(
                    ErrorCode::BadParameter,
                    "The question for a code takes no query.",
                ),
                &[],
            );
        }
        let Ok(OpenRequest { code }) = serde_json::from_slice(body) else {
            return server::problem(
                &Problem::new(
                    ErrorCode::BadBody,
                    "A code is asked for with {\"code\":\"<code>\"}.",
                ),
                &[],
            );
        };
        // Every code is compared, each in constant time, as the door compares them.
        let used = self
            .0
            .iter()
            .fold(false, |used, one| one.is(code.as_str()) | used);
        server::json(200, &CodeUsed { used })
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::door::CodeView;

    use super::*;
    use crate::daemon::hub::testing::{Hubbed, code, hub_with};
    use crate::daemon::hub::{Given, Hub};
    use crate::daemon::paths::CODE;

    fn hubbed() -> Hubbed {
        hub_with(7, |parts, token| {
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            )
        })
    }

    /// The body that names `code`.
    fn naming(code: &str) -> Vec<u8> {
        format!(r#"{{"code":"{code}"}}"#).into_bytes()
    }

    /// Whether the daemon says that `code` was used.
    fn used(hubbed: &mut Hubbed, code: &str) -> bool {
        let token = hubbed.token.clone();
        let answer = hubbed.ask("POST", CODE, &token, &[], &naming(code));
        assert_eq!(answer.status, 200);
        serde_json::from_slice::<CodeUsed>(&answer.body)
            .expect("the answer reads")
            .used
    }

    /// A code that the daemon made.
    fn made(hubbed: &mut Hubbed) -> String {
        let token = hubbed.token.clone();
        let answer = hubbed.ask("POST", "/v1/codes", &token, &[], b"");
        assert_eq!(answer.status, 201);
        let made: CodeView = serde_json::from_slice(&answer.body).expect("a code");
        made.code.as_str().to_owned()
    }

    /// The status of the answer to a page that hands `code` in.
    fn handed_in(hubbed: &mut Hubbed, code: &str) -> u16 {
        hubbed
            .ask("POST", "/v1/open", "", &[], &naming(code))
            .status
    }

    #[test]
    fn a_code_is_used_once_a_page_got_a_credential_for_it_and_the_question_uses_none() {
        let mut hubbed = hubbed();
        let first = made(&mut hubbed);
        let second = made(&mut hubbed);
        for _ in 0..3 {
            assert!(!used(&mut hubbed, &first), "no page handed it in yet");
        }
        assert_eq!(
            handed_in(&mut hubbed, &first),
            200,
            "the question left the code to the page"
        );
        assert!(used(&mut hubbed, &first));
        assert!(!used(&mut hubbed, &second), "another code still waits");
        assert_eq!(handed_in(&mut hubbed, "never-made"), 401);
        assert!(
            !used(&mut hubbed, "never-made"),
            "a code that opened nothing was not used"
        );
    }

    #[test]
    fn the_latest_codes_are_remembered_and_no_more_than_may_wait_at_once() {
        let mut used = Used::default();
        let codes: Vec<String> = (0..=CODES_MOST).map(|n| format!("code-{n}")).collect();
        for code in &codes {
            used.note(&naming(code));
        }
        assert_eq!(used.0.len(), CODES_MOST);
        let said = |code: &str| {
            let answer = used.answer("POST", "", &naming(code));
            serde_json::from_slice::<CodeUsed>(&answer.body)
                .expect("the answer reads")
                .used
        };
        assert!(!said(&codes[0]), "the oldest gives way");
        assert!(codes[1..].iter().all(|code| said(code)));
    }

    #[test]
    fn the_question_is_answered_in_the_order_of_a_route() {
        let mut hubbed = hubbed();
        let token = hubbed.token.clone();
        let page = hubbed.page.clone();
        for (method, path, credential, body, status, refused) in [
            (
                "GET",
                CODE,
                &token,
                &b""[..],
                405,
                ErrorCode::MethodNotAllowed,
            ),
            (
                "POST",
                "/daemon/code?code=a",
                &token,
                &naming("a"),
                400,
                ErrorCode::BadParameter,
            ),
            ("POST", CODE, &token, b"", 400, ErrorCode::BadBody),
            (
                "POST",
                CODE,
                &token,
                br#"{"code":1}"#,
                400,
                ErrorCode::BadBody,
            ),
            (
                "POST",
                CODE,
                &page,
                &naming("a"),
                403,
                ErrorCode::TokenNeeded,
            ),
        ] {
            let answer = hubbed.ask(method, path, credential, &[], body);
            assert_eq!(
                (answer.status, code(&answer)),
                (status, Some(refused)),
                "{method} {path}"
            );
        }
    }
}
