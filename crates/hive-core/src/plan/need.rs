//! What a run needs, as preflight checks it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::handle::Handle;
use crate::id::NodeId;
use crate::name::define_name;

define_name! {
    /// The name of a connector, such as `gpu-rental`.
    ConnectorName
}

/// One thing the run will use, and whether preflight found it ready. A leaf type.
///
/// Serialised as `{"need":{"kind":"connector","connector":"gpu-rental"},"ready":true}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Need {
    /// What is needed.
    pub need: NeedKind,
    /// Whether preflight found it ready.
    pub ready: bool,
}

/// What a run needs: a connector, a handle, a node, or a route from a node to a connector. A leaf
/// type.
///
/// Serialised with its kind: `{"kind":"connector","connector":"<name>"}`,
/// `{"kind":"handle","handle":"vault:..."}`, `{"kind":"node","node":"<id>"}` or
/// `{"kind":"route","from":"<id>","connector":"<name>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NeedKind {
    /// A connector.
    Connector {
        /// The connector.
        connector: ConnectorName,
    },
    /// A handle in scope.
    Handle {
        /// The handle.
        handle: Handle,
    },
    /// A node with room.
    Node {
        /// The node.
        node: NodeId,
    },
    /// A connector reachable from a node.
    Route {
        /// The node.
        from: NodeId,
        /// The connector.
        connector: ConnectorName,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{assert_covers, kinds_without_fields, need_kind};

    #[test]
    fn a_need_is_written_with_its_kind() {
        let node = "019af463-8f9b-7001-8203-040506070809";
        for json in [
            r#"{"need":{"kind":"connector","connector":"gpu-rental"},"ready":true}"#.to_owned(),
            r#"{"need":{"kind":"handle","handle":"vault:client/reports-db"},"ready":false}"#
                .to_owned(),
            format!(r#"{{"need":{{"kind":"node","node":"{node}"}},"ready":true}}"#),
            format!(
                r#"{{"need":{{"kind":"route","from":"{node}","connector":"video-platform"}},"ready":true}}"#
            ),
        ] {
            let need: Need = serde_json::from_str(&json).unwrap();
            assert_eq!(serde_json::to_string(&need).unwrap(), json);
        }
        let unknown =
            r#"{"need":{"kind":"connector","connector":"gpu-rental","note":"x"},"ready":true}"#;
        assert!(serde_json::from_str::<Need>(unknown).is_err());
        assert!(kinds_without_fields::<NeedKind>().is_empty());
        assert_covers(need_kind());
    }
}
