//! A request of a model, from the first `assistant` line of its `requestId`: its model, its tokens
//! and its billing, as the harness wrote them.
//!
//! The tokens are those of the one request, by class: input, output, reads of the cache, and the
//! writes to the cache by lifetime, five minutes and one hour, where the usage splits them, and as
//! writes of five minutes where it does not. A split that does not add up to every write that the
//! usage names is no usage that the importer reads. The billing is the conditions and the uses as
//! the harness wrote them, never translated: the conditions `service_tier` and `speed` with their
//! words, and a use for each count of `server_tool_use` above 0. A count of `server_tool_use` that
//! the harness gives as null, as `"web_search_requests":null`, is a use that nobody counted: the
//! billing says that the uses of the request are not reported, so that its cost is unknown, never a
//! known cost without the fee of the use (decision D32 of block B13, by the rule of D18 that
//! telemetry keeps). `inference_geo` is no condition: the scrubber of the kit takes its word for a
//! place, and no row of prices names it. A usage of no token at all is no request, as B10 counts
//! requests. No cost is worked out here: Hive prices a request from its tokens and its billing
//! (block B10).

use hive_adapter::Skipped;
use hive_core::cost::{
    Billing, BillingFields, CacheLifetime, CacheWrite, Condition, Count, TokenCountFields,
    TokenCounts, UseCount,
};
use hive_core::event::model_request;
use hive_core::id::ExternalId;
use hive_core::placement::DialSetting;
use hive_core::time::Duration;

use super::line::Usage;

/// The conditions of billing that the importer reads from the usage, by their keys, in the order
/// of their names.
pub const CONDITIONS: [&str; 2] = ["service_tier", "speed"];

/// A usage that names no model, whose counts do not fit a count, whose split of the writes to the
/// cache does not add up, or whose words are no ids.
pub const NO_USAGE: Skipped = Skipped::Unreadable {
    what: "the usage of a request of a transcript",
};

/// The lifetime of a write to the cache of five minutes, in milliseconds.
const FIVE_MINUTES: u64 = 300_000;

/// The lifetime of a write to the cache of an hour, in milliseconds.
const AN_HOUR: u64 = 3_600_000;

/// Whether a usage counts no token of any class: such a usage is no request.
pub fn is_empty(usage: &Usage) -> bool {
    usage.input == 0 && usage.output == 0 && usage.cache_read == 0 && usage.cache_write == 0
}

/// The tokens of one request.
pub fn tokens(usage: &Usage) -> Result<TokenCounts, Skipped> {
    let count = |n: u64| Count::new(n).map_err(|_| NO_USAGE);
    let writes = match (usage.cache_write_5m, usage.cache_write_1h) {
        (None, None) => [(FIVE_MINUTES, usage.cache_write), (AN_HOUR, 0)],
        (five, hour) => {
            let (five, hour) = (five.unwrap_or(0), hour.unwrap_or(0));
            if five.checked_add(hour) != Some(usage.cache_write) {
                return Err(NO_USAGE);
            }
            [(FIVE_MINUTES, five), (AN_HOUR, hour)]
        }
    };
    let mut cache_write = Vec::new();
    for (lifetime, tokens) in writes {
        if tokens == 0 {
            continue;
        }
        let lifetime = Duration::from_millis(lifetime)
            .ok()
            .and_then(|lifetime| CacheLifetime::new(lifetime).ok())
            .ok_or(NO_USAGE)?;
        let tokens = Count::<1>::new(tokens).map_err(|_| NO_USAGE)?;
        cache_write.push(CacheWrite { lifetime, tokens });
    }
    TokenCounts::new(TokenCountFields {
        input: count(usage.input)?,
        output: count(usage.output)?,
        cache_read: count(usage.cache_read)?,
        cache_write,
    })
    .map_err(|_| NO_USAGE)
}

/// The billing of one request, as the harness wrote it.
pub fn billing(usage: &Usage) -> Result<Billing, Skipped> {
    let id = |text: &str| ExternalId::from_reported(text).map_err(|_| NO_USAGE);
    let mut conditions = Vec::new();
    for (name, setting) in CONDITIONS.iter().zip([&usage.service_tier, &usage.speed]) {
        if let Some(setting) = setting {
            conditions.push(Condition {
                name: id(name)?,
                setting: id(setting)?,
            });
        }
    }
    let mut uses = Vec::new();
    for (unit, count) in &usage.server_uses {
        if *count == 0 {
            continue;
        }
        uses.push(UseCount {
            unit: id(unit)?,
            count: Count::<1>::new(*count).map_err(|_| NO_USAGE)?,
        });
    }
    uses.sort_by(|one, other| one.unit.cmp(&other.unit));
    let billing = Billing::new(BillingFields { conditions, uses }).map_err(|_| NO_USAGE)?;
    Ok(if usage.uses_unreported {
        billing.with_uses_unreported()
    } else {
        billing
    })
}

/// The completed request of `requestId` `request`, of `model`, with its usage.
pub fn completed(
    request: &ExternalId,
    model: &str,
    usage: &Usage,
) -> Result<model_request::Completed, Skipped> {
    Ok(model_request::Completed {
        harness_id: Some(request.clone()),
        model: DialSetting::from_reported(model).map_err(|_| NO_USAGE)?,
        tokens: tokens(usage)?,
        billing: billing(usage)?,
    })
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    /// The usage of the first request of the recording of 2.1.332.
    fn recorded() -> Usage {
        Usage {
            input: 2,
            output: 239,
            cache_read: 0,
            cache_write: 51_381,
            cache_write_5m: Some(0),
            cache_write_1h: Some(51_381),
            server_uses: vec![
                ("web_fetch_requests".into(), 0),
                ("web_search_requests".into(), 0),
            ],
            uses_unreported: false,
            service_tier: Some("standard".into()),
            speed: Some("standard".into()),
        }
    }

    #[test]
    fn the_usage_of_2_1_332_gives_its_tokens_by_lifetime_and_its_billing_as_written() {
        let tokens = tokens(&recorded()).unwrap();
        assert_eq!(
            serde_json::to_value(&tokens).unwrap(),
            json!({"input": 2, "output": 239, "cache_read": 0, "cache_write": [{"lifetime": 3_600_000, "tokens": 51_381}]})
        );
        let billing = billing(&recorded()).unwrap();
        assert_eq!(
            serde_json::to_value(&billing).unwrap(),
            json!({"conditions": [{"name": "service_tier", "setting": "standard"}, {"name": "speed", "setting": "standard"}], "uses": []})
        );
    }

    #[test]
    fn a_usage_that_does_not_split_its_writes_writes_them_for_five_minutes() {
        let usage = Usage {
            cache_write: 300,
            cache_write_5m: None,
            cache_write_1h: None,
            ..recorded()
        };
        assert_eq!(
            serde_json::to_value(tokens(&usage).unwrap()).unwrap()["cache_write"],
            json!([{"lifetime": 300_000, "tokens": 300}])
        );
        let both = Usage {
            cache_write: 500,
            cache_write_5m: Some(200),
            cache_write_1h: Some(300),
            ..recorded()
        };
        assert_eq!(
            serde_json::to_value(tokens(&both).unwrap()).unwrap()["cache_write"],
            json!([{"lifetime": 300_000, "tokens": 200}, {"lifetime": 3_600_000, "tokens": 300}])
        );
    }

    #[test]
    fn a_split_that_does_not_add_up_is_no_usage() {
        for (five, hour) in [(Some(1), Some(51_381)), (None, Some(1)), (Some(0), Some(0))] {
            let usage = Usage {
                cache_write_5m: five,
                cache_write_1h: hour,
                ..recorded()
            };
            assert_eq!(tokens(&usage), Err(NO_USAGE), "{five:?} {hour:?}");
        }
    }

    #[test]
    fn the_uses_above_0_are_written_by_unit_and_a_missing_condition_is_not_written() {
        let usage = Usage {
            server_uses: vec![
                ("web_search_requests".into(), 2),
                ("code_runs".into(), 1),
                ("web_fetch_requests".into(), 0),
            ],
            service_tier: None,
            speed: Some("fast".into()),
            ..recorded()
        };
        assert_eq!(
            serde_json::to_value(billing(&usage).unwrap()).unwrap(),
            json!({"conditions": [{"name": "speed", "setting": "fast"}], "uses": [{"unit": "code_runs", "count": 1}, {"unit": "web_search_requests", "count": 2}]})
        );
    }

    /// D32. A use whose count the harness gave as null makes a billing whose uses are not
    /// reported, beside the uses that it counted, so that the cost of the request is unknown.
    #[test]
    fn a_use_counted_by_no_one_makes_the_uses_unreported() {
        let usage = Usage {
            server_uses: vec![("code_runs".into(), 1)],
            uses_unreported: true,
            ..recorded()
        };
        let written = billing(&usage).unwrap();
        assert!(written.uses_unreported());
        assert_eq!(
            serde_json::to_value(&written).unwrap(),
            json!({"conditions": [{"name": "service_tier", "setting": "standard"}, {"name": "speed", "setting": "standard"}], "uses": [{"unit": "code_runs", "count": 1}], "uses_unreported": true})
        );
        assert!(!billing(&recorded()).unwrap().uses_unreported());
    }

    #[test]
    fn a_count_or_a_word_that_does_not_fit_is_no_usage() {
        let past = hive_core::cost::MAX_EXACT + 1;
        for usage in [
            Usage {
                output: past,
                ..recorded()
            },
            Usage {
                server_uses: vec![("web_search_requests".into(), past)],
                ..recorded()
            },
            Usage {
                speed: Some(String::new()),
                ..recorded()
            },
        ] {
            let result = tokens(&usage).and_then(|_| billing(&usage));
            assert_eq!(result, Err(NO_USAGE), "{usage:?}");
        }
        let request = ExternalId::from_reported("req_1").unwrap();
        assert!(completed(&request, "", &recorded()).is_err());
        let done = completed(&request, "model-a", &recorded()).unwrap();
        assert_eq!(done.harness_id, Some(request));
        assert_eq!(done.model.as_str(), "model-a");
    }

    #[test]
    fn a_usage_of_no_token_is_no_request() {
        let none = Usage {
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            cache_write_1h: Some(0),
            ..recorded()
        };
        assert!(is_empty(&none));
        assert!(!is_empty(&recorded()));
    }

    proptest! {
        #![proptest_config(config())]

        /// No usage is read with a float, and every one either gives its counts back whole or is
        /// skipped: no count is lost or rounded.
        #[test]
        fn the_tokens_of_a_usage_are_its_counts_whole_or_none(
            input in 0..u64::MAX,
            output in 0..u64::MAX,
            cache_read in 0..u64::MAX,
            five in proptest::option::of(0..1_000_000_u64),
            hour in proptest::option::of(0..1_000_000_u64),
        ) {
            let cache_write = five.unwrap_or(0) + hour.unwrap_or(0);
            let usage = Usage { input, output, cache_read, cache_write, cache_write_5m: five, cache_write_1h: hour, ..recorded() };
            if let Ok(tokens) = tokens(&usage) {
                prop_assert_eq!((tokens.input.get(), tokens.output.get(), tokens.cache_read.get()), (input, output, cache_read));
                let written: u64 = tokens.cache_write.iter().map(|write| write.tokens.get()).sum();
                prop_assert_eq!(written, cache_write);
            } else {
                prop_assert!(input.max(output).max(cache_read) > hive_core::cost::MAX_EXACT);
            }
        }
    }
}
