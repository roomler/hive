//! The secrets of the vault, as the API gives them: a view of each handle and the bodies of the
//! commands that change the vault (`docs/concepts/vault.md`).
//!
//! No type here holds a value, and no route of `secrets` carries one. A view is the record of a
//! handle: where its value is kept, how it is delivered, who may use it and whether the sanitizer
//! guards it. `hive secrets` writes the value into its backend on its node, and then sends the
//! command that records the change, so that each change is an event.
//!
//! The resource is of phase 2. Its routes are in the table, and a server that does not serve it,
//! which `GET /v1/installation` then does not name under `serves`, answers each of them `501
//! not_built` ([`crate::contract::resource::Resource::built`]).
//!
//! The commands keep the rules of [`crate::contract::command`], but one: the command `use`, which
//! the helper of the vault sends before it reads a value, names the grant of the session that
//! asks, and the event `secret.used` that records it carries no actor and the tree of the grant,
//! not the actor of the credential.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::Count;
use hive_core::event::secret::{Delivery, Door, Guard};
use hive_core::handle::{Backend, Handle, Scope};
use hive_core::id::{AgentId, NodeId, RunId};
use hive_core::time::Timestamp;

use super::query::BadParameter;
use super::views::{One, Page};

/// One handle of the vault, never its value.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretView {
    /// The handle.
    pub handle: Handle,
    /// Where the value is kept.
    pub backend: Backend,
    /// The node whose store keeps the value. A value is used on its node only.
    pub node: NodeId,
    /// How the value reaches a session.
    pub delivery: Delivery,
    /// Who may use it.
    pub scope: Scope,
    /// Whether the sanitizer guards the value.
    pub guard: Guard,
    /// Whether the vault has read the value since it was stored: `false` for a value that was never
    /// delivered and whose fingerprints the matcher does not hold yet.
    pub seen: bool,
    /// When the value was stored.
    pub stored: Timestamp,
    /// When the value was last rotated, or `null` where it never was.
    pub rotated: Option<Timestamp>,
    /// The last use of the value, or `null` where it was never used.
    pub last_use: Option<SecretUse>,
    /// How often the sanitizer found the value where it did not belong, and where last.
    pub caught: SecretCaught,
}

/// A use of a value, as `secret.used` records it: when, on which node, by which agent in which
/// run, and how it was delivered.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretUse {
    /// When the value was delivered.
    pub at: Timestamp,
    /// The node it was delivered on.
    pub node: NodeId,
    /// The agent that used it, or `null` for a use outside any run.
    pub agent: Option<AgentId>,
    /// The run it was used in, or `null` for a use outside any run.
    pub run: Option<RunId>,
    /// How the value was delivered.
    pub delivery: Delivery,
}

/// The catches of a value by the sanitizer, as `secret.caught` records them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretCaught {
    /// How often the sanitizer found the value where it did not belong.
    pub times: Count,
    /// The last time, or `null` where it never did.
    pub last: Option<SecretCatch>,
}

/// One catch of a value: when, and at which door.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct SecretCatch {
    /// When the sanitizer found it.
    pub at: Timestamp,
    /// The door it was found at.
    pub door: Door,
}

/// The handles of the vault, on one page.
pub type SecretPage = Page<SecretView>;

/// One handle of the vault.
pub type SecretOne = One<SecretView>;

/// `POST /v1/secrets`: a value was stored under a handle on the node of the daemon. The command
/// that records it as `secret.stored`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StoreBody {
    /// The handle.
    pub handle: Handle,
    /// Where the value is kept.
    pub backend: Backend,
    /// How the value reaches a session.
    pub delivery: Delivery,
    /// Who may use it.
    pub scope: Scope,
    /// Whether the sanitizer guards the value.
    pub guard: Guard,
}

/// `POST /v1/secrets/{handle}/rotated`: the value of the handle was replaced. The command that
/// records it as `secret.rotated`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RotatedBody {
    /// Whether the sanitizer guards the new value.
    pub guard: Guard,
}

/// `POST /v1/secrets/{handle}/scope`: who may use the handle changed. The command that records it
/// as `secret.scoped`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScopeBody {
    /// Who may use it from now.
    pub scope: Scope,
}

/// `POST /v1/secrets/{handle}/use`: the helper of the vault asks to read the value of the handle
/// for the session of a grant. The daemon admits the use and records it as `secret.used`, with
/// the tree of the grant and no actor, before the helper reads the value; or it refuses it, `422
/// command_refused`, and records `secret.denied`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UseBody {
    /// The token of the grant, as the session has it in its environment. The server never writes
    /// it into an answer, an event or a log.
    pub grant: String,
}

// Its `Debug` shows nothing of the token: `UseBody { grant: .. }`.
impl fmt::Debug for UseBody {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UseBody { grant: .. }")
    }
}

/// The handle of a path, as the parameter `name` holds it: percent-encoded as one segment, such as
/// `vault%3Aclient%2Freports-db`. A segment that does not decode to a handle is `400
/// bad_parameter`, and the problem does not repeat it, since a value may stand where a handle
/// belongs.
pub fn path_handle(params: &[(&'static str, &str)], name: &str) -> Result<Handle, BadParameter> {
    let refused = || BadParameter::new(name, "the path holds no handle here");
    let segment = params
        .iter()
        .find(|(given, _)| *given == name)
        .map(|(_, value)| *value)
        .ok_or_else(|| BadParameter::new(name, "the path has no such parameter"))?;
    let mut bytes = Vec::with_capacity(segment.len());
    let mut rest = segment.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        if first == b'%' {
            let pair = after.get(..2).ok_or_else(refused)?;
            let text = core::str::from_utf8(pair).map_err(|_| refused())?;
            bytes.push(u8::from_str_radix(text, 16).map_err(|_| refused())?);
            rest = &after[2..];
        } else {
            bytes.push(first);
            rest = after;
        }
    }
    let text = String::from_utf8(bytes).map_err(|_| refused())?;
    Handle::try_from(text).map_err(|_| refused())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle_of(segment: &str) -> Result<Handle, BadParameter> {
        path_handle(&[("handle", segment)], "handle")
    }

    #[test]
    fn a_handle_of_the_path_is_one_percent_encoded_segment() {
        let handle = handle_of("vault%3Aclient%2Freports-db").expect("the segment is a handle");
        assert_eq!(handle.as_str(), "vault:client/reports-db");
        assert_eq!(
            handle_of("vault:reports-db")
                .expect("a colon may come as it is")
                .as_str(),
            "vault:reports-db"
        );
    }

    #[test]
    fn a_segment_that_is_no_handle_is_refused_without_its_text() {
        for segment in [
            "reports-db",
            "vault%3A",
            "vault%3Areports%2",
            "vault%3Areports%zz",
            "vault%3Areports%FF",
            "sk-invented-0000",
        ] {
            let refused = handle_of(segment).expect_err(segment);
            assert_eq!(refused.parameter, "handle");
            assert_eq!(refused.problem().status(), 400);
            let problem = refused.problem();
            assert!(
                !problem.message.contains(segment),
                "the problem repeats the text of the path: {}",
                problem.message
            );
        }
        assert!(
            path_handle(&[("handle", "vault%3Ax")], "run").is_err(),
            "a path value that the path does not hold is refused"
        );
    }

    #[test]
    fn no_body_and_no_view_of_a_secret_has_a_field_of_a_value() {
        let generator = &mut hive_core::schema::settings().into_generator();
        let schemas = [
            generator.subschema_for::<SecretView>(),
            generator.subschema_for::<StoreBody>(),
            generator.subschema_for::<RotatedBody>(),
            generator.subschema_for::<ScopeBody>(),
            generator.subschema_for::<UseBody>(),
            generator.subschema_for::<SecretUse>(),
            generator.subschema_for::<SecretCaught>(),
            generator.subschema_for::<SecretCatch>(),
        ];
        let definitions = generator.definitions().clone();
        for schema in &schemas {
            let name = schema
                .get("$ref")
                .and_then(|reference| reference.as_str())
                .and_then(|reference| reference.rsplit('/').next())
                .expect("each type is named");
            let fields = definitions[name]["properties"]
                .as_object()
                .map(|fields| fields.keys().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            for field in fields {
                assert!(
                    ![
                        "value",
                        "secret",
                        "text",
                        "key",
                        "actor",
                        "token",
                        "password",
                        "passphrase",
                        "credential",
                    ]
                    .contains(&field.as_str()),
                    "{name} has the field {field}: no type of secrets holds a value or names an actor"
                );
            }
        }
    }

    #[test]
    fn the_body_of_a_use_shows_no_grant_in_debug() {
        let body = UseBody {
            grant: "invented-grant-0000".to_owned(),
        };
        let shown = format!("{body:?}");
        assert!(!shown.contains("invented-grant"), "{shown}");
        assert_eq!(shown, "UseBody { grant: .. }");
        assert!(
            !format!("{:?}", Some(&body)).contains("invented-grant"),
            "the Debug of a UseBody inside an Option shows the grant"
        );
    }
}
