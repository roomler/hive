use hive_core::cost::{MAX_EXACT, PriceTableFields, TokenClass, TokenRow};
use hive_core::time::Duration;

use super::*;

fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|error| panic!("{error:?}"))
}

fn lifetime() -> CacheLifetime {
    Duration::from_millis(300_000)
        .ok()
        .and_then(|length| CacheLifetime::new(length).ok())
        .expect("five minutes is a lifetime")
}

fn model(name: &str) -> DialSetting {
    DialSetting::from_reported(name).unwrap_or_else(|error| panic!("{name}: {error:?}"))
}

/// A table with a price for each million tokens, in dollars: of a dear model 1 for a read, 10 for
/// a write and 50 for the output, and of a cheap one a tenth of each.
fn table() -> PriceTable {
    let rows = [("dear", 10), ("cheap", 1)]
        .into_iter()
        .flat_map(|(name, tenths)| {
            [
                (TokenClass::CacheRead {}, 1),
                (
                    TokenClass::CacheWrite {
                        lifetime: lifetime(),
                    },
                    10,
                ),
                (TokenClass::Output {}, 50),
            ]
            .map(|(class, dollars)| TokenRow {
                model: model(name),
                class,
                conditions: Vec::new(),
                prompt_above: None,
                from: Timestamp::MIN,
                per_million: Money::from_micros(dollars * tenths * 100_000)
                    .expect("a price of a test"),
            })
        })
        .collect();
    PriceTable::new(PriceTableFields {
        as_of: at(),
        neutral: Vec::new(),
        tokens: rows,
        uses: Vec::new(),
    })
    .expect("a table of a test")
}

const SIZES: Sizes = Sizes {
    context: 200_000,
    start: 30_000,
    carried: 5_000,
};

/// The money of the two numbers, in micro-dollars, of a way from the dear model to `next`.
fn money(way: Way, warm: bool, sizes: Sizes, next: &str) -> (u64, u64) {
    let table = table();
    let (now, next) = (model("dear"), model(next));
    let prices = |model| Prices {
        table: &table,
        at: at(),
        model,
        conditions: &[],
        lifetime: lifetime(),
    };
    let numbers = numbers(way, warm, sizes, &prices(&now), &prices(&next))
        .unwrap_or_else(|error| panic!("{way:?}: {error:?}"));
    let micros = |cost: Cost| {
        cost.money
            .unwrap_or_else(|error| panic!("{way:?}: {error:?}"))
            .micros()
    };
    (micros(numbers.resume), micros(numbers.rotation))
}

/// The worked example of the page of the module: 200,000 tokens of context, of which a read costs
/// $0.20 and a write $2.00.
#[test]
fn the_two_numbers_of_each_way() {
    // A cold cache: the resume writes 200,000 tokens, and a pack 35,000.
    assert_eq!(money(Way::Pack, false, SIZES, "dear"), (2_000_000, 350_000));
    assert_eq!(
        money(Way::Latest, false, SIZES, "dear"),
        (2_000_000, 350_000)
    );
    // A warm cache: the resume reads. The handoff reads as well and answers with 5,000 tokens.
    assert_eq!(
        money(Way::Ask, true, SIZES, "dear"),
        (200_000, 200_000 + 250_000 + 350_000)
    );
    // The next generation is priced by its own model, and the turn of the handoff by the old one.
    assert_eq!(
        money(Way::Ask, true, SIZES, "cheap"),
        (200_000, 200_000 + 250_000 + 35_000)
    );
    // A resume in place is one number twice.
    assert_eq!(
        money(Way::Resume, false, SIZES, "cheap"),
        (2_000_000, 2_000_000)
    );
}

/// The tokens stand by class, so that a surface can show a number where no price is known.
#[test]
fn a_model_without_a_price_still_has_its_tokens() {
    let table = table();
    let (now, next) = (model("dear"), model("unlisted"));
    let prices = |model| Prices {
        table: &table,
        at: at(),
        model,
        conditions: &[],
        lifetime: lifetime(),
    };
    let found = numbers(Way::Ask, true, SIZES, &prices(&now), &prices(&next))
        .expect("the sizes are counts");
    assert!(found.resume.money.is_ok());
    assert!(matches!(
        found.rotation.money,
        Err(CostError::NoPrice(TokenClass::CacheWrite { .. }))
    ));
    let tokens: Vec<u64> = found
        .rotation
        .tokens
        .by_class()
        .map(|(_, count)| count)
        .collect();
    assert_eq!(tokens, [0, 5_000, 200_000, 35_000]);
}

/// A session that made no request has nothing to write again.
#[test]
fn no_context_costs_nothing() {
    let empty = Sizes {
        context: 0,
        ..SIZES
    };
    assert_eq!(money(Way::Resume, false, empty, "dear"), (0, 0));
    assert_eq!(money(Way::Resume, true, empty, "dear"), (0, 0));
}

#[test]
fn a_size_past_a_count_is_an_error_and_never_a_smaller_number() {
    let table = table();
    let dear = model("dear");
    let prices = Prices {
        table: &table,
        at: at(),
        model: &dear,
        conditions: &[],
        lifetime: lifetime(),
    };
    for sizes in [
        Sizes {
            context: MAX_EXACT + 1,
            ..SIZES
        },
        Sizes {
            start: u64::MAX,
            ..SIZES
        },
    ] {
        assert_eq!(
            numbers(Way::Pack, false, sizes, &prices, &prices),
            Err(CostError::TooLarge),
            "{sizes:?}"
        );
    }
}

#[test]
fn the_tokens_of_a_text_are_a_quarter_of_its_bytes() {
    assert_eq!(tokens_of(""), 0);
    assert_eq!(tokens_of("a"), 1);
    assert_eq!(tokens_of("four"), 1);
    assert_eq!(tokens_of("fives"), 2);
}
