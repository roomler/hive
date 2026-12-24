//! The prices that a budget is weighed by ([`Prices`]): those of the table in force at the time of a
//! spawn, and for a model that has none those of its family (`hive_router::budget::weigh`). Which
//! family a model is of, and which models of it the harness starts today, are facts of the harness,
//! and the adapter says them: the models of today are those that a short name gives in a version that
//! Hive was tested with, and for a worker also the one of the agent that spawns it, since a name of
//! its own family gives the worker that one. The name of a model may ask for a larger window as well,
//! which its price does not depend on.

use hive_claude::versions::worker::{GIVEN, family, without_window};
use hive_core::cost::PriceTable;
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_router::budget::weigh::{Families, Rates, Taken, taken};
use hive_router::tiers::{UNPRICED, cost_of};

/// The price table at one time.
#[derive(Clone, Copy, Debug)]
pub struct Prices<'a> {
    /// The table, or `None` where none loads: nobody knows a price then.
    pub table: Option<&'a PriceTable>,
    /// The time whose prices are in force.
    pub at: Timestamp,
}

/// Whether a short name gives the model in a version that Hive was tested with.
fn given(model: &DialSetting) -> bool {
    let named = model.as_str();
    GIVEN.iter().any(|(_, models)| models.contains(&named))
}

impl Prices<'_> {
    /// Whose price a budget takes for a worker on a model, spawned by an agent on the model `agent`: that
    /// of the model itself or one of its family.
    fn taken(&self, model: &DialSetting, agent: Option<&DialSetting>) -> Option<Taken<'_>> {
        let agent = agent.map(without_window);
        let families = Families {
            of: &family,
            current: &|one| given(one) || Some(one) == agent.as_ref(),
        };
        taken(self.table?, families, &without_window(model), self.at)
    }

    /// What a budget takes that worker to cost, or [`UNPRICED`] where nobody knows a price.
    pub fn of(&self, model: &DialSetting, agent: Option<&DialSetting>) -> u64 {
        self.taken(model, agent)
            .map_or(UNPRICED, |taken| taken.price)
    }

    /// The price of the dearest model that a short name gives, or `None` where nobody knows one.
    pub fn dearest(&self) -> Option<u64> {
        let models = GIVEN.iter().flat_map(|(_, models)| models.iter());
        let models = models.filter_map(|model| DialSetting::from_reported(model).ok());
        let prices = models.map(|model| self.of(&model, None));
        prices.filter(|price| *price < UNPRICED).max()
    }

    /// The model whose price [`Self::of`] says, where it is another than the one that is asked about.
    pub fn by(&self, model: &DialSetting, agent: Option<&DialSetting>) -> Option<DialSetting> {
        let by = self.taken(model, agent)?.model;
        (*by != without_window(model)).then(|| by.clone())
    }

    /// Whether the table has a price for the model itself.
    pub fn has(&self, model: &DialSetting) -> bool {
        let of = |table| cost_of(table, &without_window(model), self.at) < UNPRICED;
        self.table.is_some_and(of)
    }

    /// The rates by which the requests of a model that have no price are estimated.
    pub fn rates(&self, model: Option<&DialSetting>) -> Rates {
        let families = Families {
            of: &family,
            current: &given,
        };
        let model = model.map(without_window);
        let of = |table| Rates::of(table, families, model.as_ref(), self.at);
        self.table.map(of).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{Count, TokenCountFields, TokenCounts};

    use super::super::world::{World, at};
    use super::*;

    fn model(text: &str) -> DialSetting {
        DialSetting::from_reported(text).expect("a model of a test")
    }

    /// The table that ships with Hive holds models of the past, one of them at several times what the
    /// one of today costs.
    #[test]
    fn a_new_model_is_weighed_as_the_one_of_today_and_not_as_the_dearest_of_the_past() {
        let table = World::new("placing-prices").prices();
        let prices = Prices {
            table: Some(&table),
            at: at(0),
        };
        let own = |text: &str| cost_of(&table, &model(text), at(0));
        let (_, today) = GIVEN.last().expect("a tested version has a row");
        let past = "claude-opus-4-1-20250805";
        assert!(own(past) > 3 * own(today[0]), "the prices of the test");
        let new = model("claude-opus-99");
        for asked in [&new, &model("opus")] {
            assert_eq!(prices.of(asked, None), own(today[0]), "{asked:?}");
            assert_eq!(prices.by(asked, None), Some(model(today[0])), "{asked:?}");
            // An agent on a model of the family gives its worker that one, and one of another none.
            let of = |agent: &str| prices.of(asked, Some(&model(agent)));
            assert_eq!(of("claude-opus-4-7"), own("claude-opus-4-7"), "{asked:?}");
            assert_eq!(of("claude-sonnet-4-6"), own(today[0]), "{asked:?}");
        }
        assert_eq!(prices.by(&model(today[0]), None), None, "its own price");
        // A model that is asked for with a larger window is the same one, as it is for the agent.
        let wide = model("claude-opus-4-7[1m]");
        assert_eq!(prices.of(&wide, None), own("claude-opus-4-7"));
        assert_eq!(prices.by(&wide, None), None);
        assert!(prices.has(&wide));
        assert_eq!(prices.of(&new, Some(&wide)), own("claude-opus-4-7"));
        assert_eq!(prices.of(&model("opus[1m]"), None), own(today[0]));
        // The requests that such a model made are weighed by the same choice.
        let rates = prices.rates(Some(&new));
        assert_eq!(rates.by(), Some(&model(today[0])));
        let million = TokenCounts::new(TokenCountFields {
            output: Count::new(1_000_000).expect("a count of a test"),
            ..TokenCountFields::default()
        });
        let weighed = rates.weigh(&million.expect("the tokens of a test"));
        assert_eq!(weighed.micros(), own(today[0]));
        assert_eq!(
            prices.rates(Some(&wide)),
            prices.rates(Some(&model("claude-opus-4-7"))),
            "a price of its own stands for the model with the larger window as well"
        );
        assert_eq!(prices.rates(Some(&wide)).by(), None);
    }

    #[test]
    fn where_no_table_loads_nobody_knows_a_price() {
        let prices = Prices {
            table: None,
            at: at(0),
        };
        let opus = model("opus");
        assert_eq!(
            (prices.of(&opus, None), prices.by(&opus, None)),
            (UNPRICED, None)
        );
        assert!(!prices.has(&opus));
        assert_eq!(prices.rates(Some(&opus)), Rates::default());
    }
}
