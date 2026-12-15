//! The two routes that change the door: `POST /v1/codes`, which makes a one-time code with the
//! token of `api.json`, and `POST /v1/open`, where a page hands a code in for a credential of its
//! own. Both are answered through the door of the contract (`Codes::make`, `Door::open`) with bytes
//! that the daemon draws from the system's randomness, and with the time of its clock.
//!
//! A code that the server did not make, whatever its form, is `401 code_refused`, as one used or
//! expired is: only a body that is no JSON of `OpenRequest` is `400 bad_body`.

use hive_core::actor::Actor;
use hive_core::time::Timestamp;

use super::{Answer, json};
use crate::contract::door::{Door, OpenRequest, no_body, read_body, refusal};
use crate::contract::error::Problem;

/// `POST /v1/codes`: a code of the actor of the token, `201` with the code and when it expires.
pub fn make(
    actor: &Actor,
    body: &[u8],
    door: &mut Door,
    bytes: [u8; 32],
    now: Timestamp,
) -> Result<Answer, Problem> {
    no_body(body)?;
    let code = door.codes.make(actor.clone(), bytes, now);
    Ok(json(201, &code))
}

/// `POST /v1/open`: the credential of a page for a code that the door knows, used once.
pub fn redeem(
    body: &[u8],
    door: &mut Door,
    bytes: [u8; 32],
    now: Timestamp,
) -> Result<Answer, Problem> {
    let request: OpenRequest = read_body(body)?;
    let credential = door.open(&request, bytes, now).map_err(refusal)?;
    Ok(json(200, &credential))
}

#[cfg(test)]
mod tests {
    use hive_core::id::PersonId;

    use super::*;
    use crate::contract::door::{CodeView, Credential, Token};
    use crate::contract::error::ErrorCode;

    fn door() -> (Door, Actor) {
        let person: PersonId = crate::server::read::fixture::id(7);
        let actor = Actor::Person { person };
        (
            Door::new(4317, Token::from_bytes([1; 32]), actor.clone(), Vec::new()),
            actor,
        )
    }

    #[test]
    fn a_code_opens_a_page_once_and_a_code_that_the_server_did_not_make_is_refused() {
        let (mut door, actor) = door();
        let now = Timestamp::MIN;
        let made = make(&actor, b"", &mut door, [2; 32], now).expect("a code");
        assert_eq!(made.status, 201);
        let code: CodeView = serde_json::from_slice(&made.body).expect("a code view");
        let body = format!(r#"{{"code":"{}"}}"#, code.code.as_str());
        let opened = redeem(body.as_bytes(), &mut door, [3; 32], now).expect("a credential");
        assert_eq!(opened.status, 200);
        let credential: Credential = serde_json::from_slice(&opened.body).expect("a credential");
        assert_eq!(
            credential.token.as_str(),
            Token::from_bytes([3; 32]).as_str()
        );
        for (case, body) in [
            ("used twice", body.clone()),
            ("of another form", r#"{"code":"x"}"#.to_owned()),
            ("never made", format!(r#"{{"code":"{}"}}"#, "a".repeat(43))),
        ] {
            let refused = redeem(body.as_bytes(), &mut door, [4; 32], now).expect_err(case);
            assert_eq!(refused.error, ErrorCode::CodeRefused, "{case}");
        }
        for body in [&b"code"[..], b"{}", br#"{"code":1}"#] {
            let refused = redeem(body, &mut door, [4; 32], now).expect_err("no request");
            assert_eq!(refused.error, ErrorCode::BadBody);
        }
        let refused = make(&actor, b"{}", &mut door, [5; 32], now).expect_err("a body");
        assert_eq!(
            refused.error,
            ErrorCode::BadBody,
            "POST /v1/codes takes no body"
        );
    }
}
