//! Drift: the model that answered a request is not the one it asked for
//! (`docs/concepts/model-and-effort.md`, how it fits).
//!
//! The model asked for is `from` of a fallback of the same request, else `asked` of the report on
//! it that stands, else unknown: the projection of cost (B10) keeps both and gives the one that
//! stands (`Cost::asked`). The model that answered is that of `model_request.completed`.
//!
//! One model has several spellings: an id with a date beside the plain one. The price table lists
//! every spelling of each model it prices (B11's `[[model]]`), and two spellings are one model
//! where one entry lists both ([`Spellings`]). A request drifts where the two models are known and
//! differ: the same text, or two spellings of one model, is no drift. Where the asked model is
//! unknown, or either spelling is one that no entry lists (an alias that follows the vendor's
//! newest model is one), the request is not judged, and the report counts it apart rather than as
//! no drift. So is a request whose text this build does not read, which names no model that
//! answered ([`Spellings::judge_request`]). Every request is counted once, as the same model, as
//! drift or as not judged ([`Drift`]), as the route of the router gives them.

use std::collections::BTreeMap;

use hive_core::placement::DialSetting;

/// Which spellings are one model.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spellings {
    model_of: BTreeMap<String, usize>,
}

impl Spellings {
    /// The spellings of these models, each model a list of its spellings. A spelling listed under
    /// two models is one of the first.
    pub fn of_models(models: &[Vec<DialSetting>]) -> Self {
        let mut model_of = BTreeMap::new();
        for (index, spellings) in models.iter().enumerate() {
            for spelling in spellings {
                model_of
                    .entry(spelling.as_str().to_owned())
                    .or_insert(index);
            }
        }
        Self { model_of }
    }

    /// Whether two spellings are one model, two models, or not known: one model where the texts
    /// are equal or one entry lists both, two where entries list both and not one, and not known
    /// where the asked model is unknown or a spelling is one that no entry lists.
    pub fn judge(&self, asked: Option<&DialSetting>, answered: &DialSetting) -> Judged {
        let Some(asked) = asked else {
            return Judged::Unjudged;
        };
        if asked == answered {
            return Judged::Same;
        }
        match (self.model(asked), self.model(answered)) {
            (Some(asked), Some(answered)) if asked == answered => Judged::Same,
            (Some(_), Some(_)) => Judged::Other,
            _ => Judged::Unjudged,
        }
    }

    /// What a request is, by the model it asked for and the model that answered it: not known
    /// where nothing says which model answered, as for a request whose text this build does not
    /// read, and else [`Spellings::judge`].
    pub fn judge_request(
        &self,
        asked: Option<&DialSetting>,
        answered: Option<&DialSetting>,
    ) -> Judged {
        answered.map_or(Judged::Unjudged, |answered| self.judge(asked, answered))
    }

    /// The model that an entry lists a spelling under, by its place among the entries.
    fn model(&self, spelling: &DialSetting) -> Option<usize> {
        self.model_of.get(spelling.as_str()).copied()
    }
}

/// What a request's two models are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judged {
    /// One model: no drift.
    Same,
    /// Two models: drift.
    Other,
    /// The asked model is unknown, or a spelling is one that no entry lists.
    Unjudged,
}

/// The drift of a session, or of many: each request in one of three counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drift {
    /// The requests answered by the model they asked for.
    pub same: u64,
    /// The requests answered by another model than the one they asked for.
    pub drifted: u64,
    /// The requests not judged.
    pub unjudged: u64,
}

impl Drift {
    /// Counts one judged request.
    pub fn add(&mut self, judged: Judged) {
        match judged {
            Judged::Same => self.same += 1,
            Judged::Other => self.drifted += 1,
            Judged::Unjudged => self.unjudged += 1,
        }
    }

    /// The sum of two, count by count.
    pub fn plus(&self, other: &Self) -> Self {
        Self {
            same: self.same + other.same,
            drifted: self.drifted + other.drifted,
            unjudged: self.unjudged + other.unjudged,
        }
    }

    /// The requests counted.
    pub fn requests(&self) -> u64 {
        self.same + self.drifted + self.unjudged
    }
}

#[cfg(test)]
mod tests {
    use hive_core::placement::DialSetting;
    use hive_core::strategy::config;
    use hive_core::time::Timestamp;
    use hive_store::contract::{Store, rebuild};
    use hive_store::projections::cost::Cost;
    use hive_store::projections::cost::day::Zone;
    use hive_testkit::runner::bench::prices;
    use proptest::prelude::*;

    use super::{Drift, Judged, Spellings};
    use crate::shadow::world::{fell_back, model, named_request, session_id, store_of};

    /// Where the rules of drift are stated.
    const DRIFT: &str = "the module doc of crates/hive-router/src/shadow/drift.rs";

    /// The spellings of the tests: Opus by a plain and a dated id, and Sonnet by one.
    fn spellings() -> Spellings {
        Spellings::of_models(&[
            vec![model("opus-5.5"), model("opus-5.5-20301201")],
            vec![model("sonnet-5.5")],
        ])
    }

    #[test]
    fn a_fallback_is_drift() {
        let spellings = spellings();
        assert_eq!(
            spellings.judge(Some(&model("opus-5.5")), &model("sonnet-5.5")),
            Judged::Other,
            "{DRIFT}"
        );
        assert_eq!(
            spellings.judge(Some(&model("sonnet-5.5")), &model("opus-5.5-20301201")),
            Judged::Other
        );
    }

    #[test]
    fn a_dated_and_plain_spelling_are_one_model() {
        let spellings = spellings();
        assert_eq!(
            spellings.judge(Some(&model("opus-5.5")), &model("opus-5.5-20301201")),
            Judged::Same,
            "{DRIFT}"
        );
        assert_eq!(
            spellings.judge(Some(&model("opus-5.5-20301201")), &model("opus-5.5")),
            Judged::Same
        );
        assert_eq!(
            spellings.judge(Some(&model("sonnet-5.5")), &model("sonnet-5.5")),
            Judged::Same
        );
    }

    #[test]
    fn an_unlisted_alias_is_unjudged() {
        let spellings = spellings();
        assert_eq!(
            spellings.judge(Some(&model("opus-latest")), &model("opus-5.5")),
            Judged::Unjudged,
            "an alias that no entry lists: {DRIFT}"
        );
        assert_eq!(
            spellings.judge(Some(&model("opus-5.5")), &model("opus-latest")),
            Judged::Unjudged
        );
        assert_eq!(
            spellings.judge(Some(&model("opus-latest")), &model("opus-latest")),
            Judged::Same,
            "the same text is one model, listed or not"
        );
    }

    #[test]
    fn no_asked_model_is_unjudged() {
        let spellings = spellings();
        assert_eq!(
            spellings.judge(None, &model("opus-5.5")),
            Judged::Unjudged,
            "{DRIFT}"
        );
        assert_eq!(
            spellings.judge_request(Some(&model("opus-5.5")), None),
            Judged::Unjudged,
            "nothing says which model answered"
        );
        assert_eq!(
            spellings.judge_request(Some(&model("opus-5.5")), Some(&model("sonnet-5.5"))),
            Judged::Other
        );
    }

    /// A spelling that two entries list is one of the first, so the second entry's spelling of it
    /// counts as the first model.
    #[test]
    fn a_spelling_listed_twice_is_of_the_first_model() {
        let spellings = Spellings::of_models(&[
            vec![model("opus-5.5")],
            vec![model("sonnet-5.5"), model("opus-5.5")],
        ]);
        assert_eq!(
            spellings.judge(Some(&model("opus-5.5")), &model("sonnet-5.5")),
            Judged::Other
        );
        assert_eq!(
            Spellings::default().judge(Some(&model("a")), &model("b")),
            Judged::Unjudged
        );
    }

    /// The model asked for is the one that the projection of cost gives: the model that a
    /// fallback of the request fell back from, else unknown.
    #[test]
    fn the_model_asked_for_as_the_projection_of_cost_keeps_it_is_judged() {
        let ids = (1, 1, 1);
        let log = [
            named_request(1, ids, "req-1", "sonnet-5.5"),
            fell_back(1, ids, "req-1", ("opus-5.5", "sonnet-5.5")),
            named_request(2, ids, "req-2", "opus-5.5-20301201"),
        ];
        let mut cost = Cost::new(prices(Timestamp::MIN), Zone::utc());
        rebuild(&mut cost, &store_of(&log).reader()).expect("the store reads");
        let chain = cost.chain(session_id(1)).expect("the session has requests");
        let spellings = spellings();
        let mut drift = Drift::default();
        for ((_, id), request) in &chain.requests {
            drift.add(spellings.judge_request(cost.asked(*id), request.model.as_ref()));
        }
        assert_eq!(
            drift,
            Drift {
                same: 0,
                drifted: 1,
                unjudged: 1,
            },
            "the fallback drifted, and the other request asked for nothing known: {DRIFT}"
        );
    }

    /// A model of the tests: one of three listed spellings, one that no entry lists, or none.
    fn spelling() -> impl Strategy<Value = Option<DialSetting>> {
        proptest::option::of(
            proptest::sample::select(vec![
                "opus-5.5",
                "opus-5.5-20301201",
                "sonnet-5.5",
                "opus-latest",
            ])
            .prop_map(model),
        )
    }

    proptest! {
        #![proptest_config(config())]

        /// Every request is counted once, the judgement of two models is the same both ways and
        /// twice, and the same text is no drift.
        #[test]
        fn every_request_is_counted_once_and_alike_both_ways(
            requests in proptest::collection::vec((spelling(), spelling()), 0..20),
        ) {
            let spellings = spellings();
            let mut drift = Drift::default();
            for (asked, answered) in &requests {
                let judged = spellings.judge_request(asked.as_ref(), answered.as_ref());
                drift.add(judged);
                prop_assert_eq!(judged, spellings.judge_request(asked.as_ref(), answered.as_ref()));
                if let (Some(asked), Some(answered)) = (asked, answered) {
                    prop_assert_eq!(judged, spellings.judge(Some(answered), asked));
                    if asked == answered {
                        prop_assert_eq!(judged, Judged::Same);
                    }
                } else {
                    prop_assert_eq!(judged, Judged::Unjudged);
                }
            }
            prop_assert_eq!(drift.requests(), u64::try_from(requests.len()).expect("few"));
            let (first, second) = requests.split_at(requests.len() / 2);
            let count = |part: &[(Option<DialSetting>, Option<DialSetting>)]| {
                let mut drift = Drift::default();
                for (asked, answered) in part {
                    drift.add(spellings.judge_request(asked.as_ref(), answered.as_ref()));
                }
                drift
            };
            prop_assert_eq!(count(first).plus(&count(second)), drift);
        }
    }
}
