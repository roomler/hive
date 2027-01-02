//! The errors of the API: one list of codes, each with its status, and one body.
//!
//! A client branches on the code and never on the message, which is for a person. The command line
//! maps the codes to its exit codes (B15).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::cursor::Cursor;

/// What went wrong. Serialised as its name: `"token_missing"`, ...
///
/// Within a revision the list is fixed, so that a script can branch on every code. A code that a
/// later revision adds is read as `other` by a client of this one, which still has the status of
/// the answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// The `Host` of the request is not the server's own. `403`.
    HostRefused,
    /// The `Origin` or the `Sec-Fetch-Site` of the request is not the server's own, or a process of a
    /// session of a harness asks for what is the person's. `403`.
    OriginRefused,
    /// The request carries no token. `401`.
    TokenMissing,
    /// The request carries a token that the server does not know. `401`.
    TokenRefused,
    /// A one-time code that is unknown, used or expired. `401`.
    CodeRefused,
    /// The route takes the token of `api.json` only, and the request carries the credential of a
    /// page. `403`.
    TokenNeeded,
    /// No such route, or no such thing at a route. `404`.
    NotFound,
    /// The route does not take this method. `405`.
    MethodNotAllowed,
    /// A parameter that the route does not take, that is given twice, or that does not read. `400`.
    BadParameter,
    /// A cursor that is no cursor at all. `400`.
    CursorMalformed,
    /// A body that does not read as the request of the route, or a body where the route takes
    /// none. `400`.
    BadBody,
    /// A body longer than the contract allows. `413`.
    BodyTooLarge,
    /// A cursor of another store, or of a position this store does not have, or of a place that a
    /// transcript no longer holds. `410`. On a live stream the same case is a `reset` or a
    /// `transcript_reset` frame instead.
    CursorUnknown,
    /// A command whose id the server took before with another path or body, or that was checked
    /// against a state that another command has changed since. `409`.
    CommandConflict,
    /// A command that a check before writing refuses, such as an answer that does not fit its
    /// question: the message names the rule. `422`.
    CommandRefused,
    /// A route of a reserved resource, or a route of a resource that the server does not serve
    /// yet: `GET /v1/installation` names under `serves` the resources that it serves. `501`.
    NotBuilt,
    /// The server still starts, or it takes no more live streams now, or no more work of the kind that
    /// the request asks for, such as a page of a conversation. Or it does not know yet every session
    /// that runs, one of which may have sent a command that is the person's. It has done nothing of what
    /// was asked, so the client asks again after a short while, a command with the same id. One case is
    /// otherwise: the same command, by its id, is still under way, and what it does may stand yet. The message
    /// says so, and the same command sent again gets its answer. `503`.
    Busy,
    /// A fault of the server. `500`.
    Internal,
    /// A code that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

impl ErrorCode {
    /// Every code of this build. [`ErrorCode::Other`] is none of them.
    pub const ALL: [Self; 18] = [
        Self::HostRefused,
        Self::OriginRefused,
        Self::TokenMissing,
        Self::TokenRefused,
        Self::CodeRefused,
        Self::TokenNeeded,
        Self::NotFound,
        Self::MethodNotAllowed,
        Self::BadParameter,
        Self::CursorMalformed,
        Self::BadBody,
        Self::BodyTooLarge,
        Self::CursorUnknown,
        Self::CommandConflict,
        Self::CommandRefused,
        Self::NotBuilt,
        Self::Busy,
        Self::Internal,
    ];

    /// The status of an answer with this code. A code of a later revision is no fault of the
    /// server that a client can name, so it is given the status of [`ErrorCode::Internal`].
    pub fn status(self) -> u16 {
        match self {
            Self::HostRefused | Self::OriginRefused | Self::TokenNeeded => 403,
            Self::TokenMissing | Self::TokenRefused | Self::CodeRefused => 401,
            Self::NotFound => 404,
            Self::MethodNotAllowed => 405,
            Self::BadParameter | Self::CursorMalformed | Self::BadBody => 400,
            Self::BodyTooLarge => 413,
            Self::CursorUnknown => 410,
            Self::CommandConflict => 409,
            Self::CommandRefused => 422,
            Self::NotBuilt => 501,
            Self::Busy => 503,
            Self::Internal | Self::Other => 500,
        }
    }

    /// The name of the code, as it is serialised.
    pub fn name(self) -> &'static str {
        match self {
            Self::HostRefused => "host_refused",
            Self::OriginRefused => "origin_refused",
            Self::TokenMissing => "token_missing",
            Self::TokenRefused => "token_refused",
            Self::CodeRefused => "code_refused",
            Self::TokenNeeded => "token_needed",
            Self::NotFound => "not_found",
            Self::MethodNotAllowed => "method_not_allowed",
            Self::BadParameter => "bad_parameter",
            Self::CursorMalformed => "cursor_malformed",
            Self::BadBody => "bad_body",
            Self::BodyTooLarge => "body_too_large",
            Self::CursorUnknown => "cursor_unknown",
            Self::CommandConflict => "command_conflict",
            Self::CommandRefused => "command_refused",
            Self::NotBuilt => "not_built",
            Self::Busy => "busy",
            Self::Internal => "internal",
            Self::Other => "other",
        }
    }
}

impl core::fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

/// The body of every answer that is no success. It names the code, a sentence for a person, and
/// where the code needs one, the parameter or the cursor.
///
/// Serialised as `{"error":"bad_parameter","message":"...","parameter":"project","cursor":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Problem {
    /// What went wrong.
    pub error: ErrorCode,
    /// The same for a person, in one sentence or more.
    pub message: String,
    /// The parameter that did not read, for `bad_parameter` and `cursor_malformed`. For `command_refused`, the field
    /// of the body with which the person can have the same command taken, by giving it or by giving it another value,
    /// such as `unknown_events`. It is `null` where no field of the body takes the refusal away, and where the server
    /// does not name one. One field is named at a time. The same command with that field can be refused for another
    /// reason, which no field may take away: a server does not ask everything before it names a field. A client shows
    /// the words of the message where it does not know the name.
    pub parameter: Option<String>,
    /// The newest cursor of the store, for `cursor_unknown` of a cursor of the log, from which a client
    /// starts again. For one of a transcript it is `null`: the client loads the newest page.
    pub cursor: Option<Cursor>,
}

impl Problem {
    /// A problem with a code and a message, and no parameter or cursor.
    pub fn new(error: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            error,
            message: message.into(),
            parameter: None,
            cursor: None,
        }
    }

    /// The status of the answer that carries it.
    pub fn status(&self) -> u16 {
        self.error.status()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every variant once, through a match that the compiler holds complete, so that a code added
    /// to the enum and forgotten in [`ErrorCode::ALL`] fails here.
    fn known(code: ErrorCode) -> bool {
        match code {
            ErrorCode::HostRefused
            | ErrorCode::OriginRefused
            | ErrorCode::TokenMissing
            | ErrorCode::TokenRefused
            | ErrorCode::CodeRefused
            | ErrorCode::TokenNeeded
            | ErrorCode::NotFound
            | ErrorCode::MethodNotAllowed
            | ErrorCode::BadParameter
            | ErrorCode::CursorMalformed
            | ErrorCode::BadBody
            | ErrorCode::BodyTooLarge
            | ErrorCode::CursorUnknown
            | ErrorCode::CommandConflict
            | ErrorCode::CommandRefused
            | ErrorCode::NotBuilt
            | ErrorCode::Busy
            | ErrorCode::Internal => true,
            ErrorCode::Other => false,
        }
    }

    #[test]
    fn every_code_is_written_as_its_name_with_a_status_of_its_class() {
        for code in ErrorCode::ALL {
            assert!(
                known(code),
                "{code:?} is in ErrorCode::ALL but is no code of this build"
            );
            assert_eq!(
                serde_json::to_string(&code).expect("a value of the test writes as JSON"),
                format!("\"{}\"", code.name()),
                "ErrorCode::{code:?} is serialised otherwise than ErrorCode::name says: make the two agree in error.rs"
            );
            assert_eq!(code.to_string(), code.name());
            let status = code.status();
            assert!(
                (400..600).contains(&status),
                "ErrorCode::{code:?} has the status {status}, which is no error: give it one of 4xx or 5xx in ErrorCode::status"
            );
        }
        let names: std::collections::BTreeSet<_> =
            ErrorCode::ALL.iter().map(|c| c.name()).collect();
        assert_eq!(
            names.len(),
            ErrorCode::ALL.len(),
            "two codes share a name in error.rs"
        );
    }

    #[test]
    fn a_command_in_conflict_is_409_and_one_refused_is_422() {
        assert_eq!(ErrorCode::CommandConflict.status(), 409);
        assert_eq!(ErrorCode::CommandRefused.status(), 422);
        let problem: Problem = serde_json::from_str(
            r#"{"error":"command_refused","message":"m","parameter":null,"cursor":null}"#,
        )
        .expect("the JSON of the test reads as its type");
        assert_eq!(problem.error, ErrorCode::CommandRefused);
    }

    #[test]
    fn a_code_of_a_later_revision_is_read_as_other() {
        let problem: Problem = serde_json::from_str(
            r#"{"error":"a_later_code","message":"m","parameter":null,"cursor":null,"later":1}"#,
        )
        .expect("the JSON of the test reads as its type");
        assert_eq!(problem.error, ErrorCode::Other);
        assert_eq!(problem.status(), 500);
        assert!(
            !ErrorCode::ALL.contains(&ErrorCode::Other),
            "the code other is no code that a server gives"
        );
    }

    #[test]
    fn a_problem_is_written_with_every_field() {
        let problem = Problem::new(ErrorCode::NotFound, "No run has this id.");
        assert_eq!(
            serde_json::to_string(&problem).expect("a value of the test writes as JSON"),
            r#"{"error":"not_found","message":"No run has this id.","parameter":null,"cursor":null}"#
        );
        assert_eq!(problem.status(), 404);
    }
}
