//! A step instance: which going of which step of a run's workflow a thing belongs to.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::name::WorkflowStepName;

/// One instance of a step of a run's workflow: the step by its name, which visit of it, and the
/// item of a `foreach` that it works on (`docs/concepts/workflow.md`).
///
/// A workflow may come back to a step, as a failed check sends the work back to an earlier one,
/// and a `foreach` fans a step out over the items of a list, so the name of a step alone does not
/// tell two of its instances apart. The three together name one instance, as the step's own
/// events, `workflow.step_started` and `workflow.step_finished`, carry them, and what a step
/// started names the instance that started it, so that the state of a workflow is computed from
/// its events. Serialised as `{"step":"review","visit":1,"item":[]}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepInstance {
    /// The step, by its name in the workflow.
    pub step: WorkflowStepName,
    /// Which visit of the step in its run it is, from 1.
    pub visit: NonZeroU32,
    /// For a step inside a `foreach`, the place of the item it works on at each level, from 0,
    /// the outermost first. Empty for a step outside any `foreach`.
    pub item: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{config, step_instance};
    use proptest::prelude::*;

    #[test]
    fn a_step_instance_is_written_as_its_step_visit_and_item() {
        for text in [
            r#"{"step":"review","visit":1,"item":[]}"#,
            r#"{"step":"publish","visit":3,"item":[2,0]}"#,
        ] {
            let instance: StepInstance = serde_json::from_str(text).unwrap();
            assert_eq!(serde_json::to_string(&instance).unwrap(), text);
        }
        for text in [
            r#"{"step":"review","visit":0,"item":[]}"#,
            r#"{"step":"review","visit":1}"#,
            r#"{"step":"review","visit":1,"item":[],"run":null}"#,
            r#"{"step":"Review","visit":1,"item":[]}"#,
        ] {
            assert!(
                serde_json::from_str::<StepInstance>(text).is_err(),
                "{text}"
            );
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_step_instance_survives_its_text(instance in step_instance()) {
            let text = serde_json::to_string(&instance).unwrap();
            prop_assert_eq!(serde_json::from_str::<StepInstance>(&text).unwrap(), instance);
        }
    }
}
