//! A budget in the words that the command line says (`hive steer budget`), and the amount of its cap. The web UI
//! holds the same words and the same rule of an amount in its own code, and its tests hold them to these.
//!
//! - **An amount is read strictly** ([`amount`]): digits, one decimal point where there is a fraction, and the
//!   currency. What a looser reader would guess at is refused, and nothing is rounded: a cap is money that the person
//!   means to keep.
//! - **The currency is always said.** A shell reads `$250` as a variable and hands on `50`, or nothing. A bare number is
//!   therefore refused. Of `$250usd` a shell hands on `50usd`, which reads as an amount, and nobody can see that
//!   more was typed: so every surface says the cap back first, and no help shows one with a dollar sign.
//! - **What a cap does goes by its place and by the level of the router** ([`row`]): one row for each pair says it in words
//!   and as what becomes of a launch and of a worker. A test over every row holds it against what the daemon decides
//!   (`crates/hive/src/enforce`). No row is there for a session, since no budget is set on one: what becomes of a session
//!   that runs is the same at every pair ([`GOES_ON`]).
//! - **A cap is written whole** ([`exact`]), to the last millionth that it has, and never cut to the cent, so that what is
//!   said back is what was typed. What was spent is a figure as every other ([`money`]), cut to the cent.
//! - **What is left has one meaning**: what the router has for new work, which is the cap less what was spent, less what is
//!   held for work that was placed, and less what the requests of unknown cost are weighed at. Where only the spend is
//!   known, no amount is called left ([`of_spent`]). Once the spend alone reaches the cap nothing is left, whatever is held.

use hive_api::contract::views::CostSum;
use hive_core::cost::{Count, Money};

use crate::page::words::money;

/// The places after the point that an amount has at the most: Hive counts millionths of a dollar.
const PLACES: usize = 6;

/// How an amount is written, for the words of a refusal.
pub const WRITTEN: &str = "Write it as 250usd or 12.50usd.";

/// How the router is switched on: the two lines and the file, as a refusal of a launch in shadow says them too.
pub const SWITCH_ON: &str = "write a line [router] and right below it a line level = \"advise\" into the file rules.toml in the home of Hive, or change the level that it names there";

/// What a budget of a run or a project does in shadow, where the router works in the home of everybody who wrote no level
/// into the file of rules: no budget is asked there, so a launch under one is refused, and not only once it is used up.
pub const IN_SHADOW: &str = "The router works in shadow, where no budget is asked. So Hive starts nothing of its own under a budget of a run or a project, however much is left of it, and it stops no worker of a session that runs. That is so until the budget is taken away, or until the file of rules names the level advise: write a line [router] and right below it a line level = \"advise\" into the file rules.toml in the home of Hive, or change the level that it names there. Hive takes that within seconds, with no restart.";

/// What it does at the level `advise`.
pub const ASKED: &str = "The router asks the budgets. Hive starts sessions under a budget of a run or a project until it is used up, and none where nobody knows what is left of it. Once it is used up Hive refuses each new worker of a session that it launched as well, and your inbox says so. A session that runs goes on, and so does a worker that runs.";

/// What it does at the level above, which no surface offers.
pub const HELD_TO: &str = "The router holds the work to the budgets. Hive starts sessions under a budget of a run or a project until too little is left of it, and none where nobody knows what is left. Then it refuses each new worker of a session that it launched as well. Once the budget is used up your inbox says so. A session that runs goes on, and so does a worker that runs.";

/// What it does where nobody knows at which level the router works.
pub const LEVEL_UNKNOWN: &str = "Nobody could say at which level the router works. In shadow, as it does until the file of rules names another level, Hive starts nothing of its own under a budget of a run or a project, however much is left of it, and stops no worker. At the level advise it starts sessions until the budget is used up, and none where nobody knows what is left of it, and then refuses each new worker of a session that it launched as well. To switch the router on, write a line [router] and right below it a line level = \"advise\" into the file rules.toml in the home of Hive, or change the level that it names there. Hive takes that within seconds, with no restart.";

/// What holds where the daemon started over a file of rules that does not read: nobody knows the level, and every launch is refused.
pub const RULES_UNREAD: &str = "The file of rules does not read, so nobody knows at which level the router works. Until it reads, Hive starts no session at all, with a budget or without one. hive rules says what is wrong in it. Once it is mended Hive takes it within seconds, with no restart.";

/// What a budget of an account does in shadow and at the level `advise`: nothing, since no launch names an account yet.
pub const ACCOUNT_HOLDS_NONE: &str = "No budget of an account holds a session yet, since Hive does not know on which account one runs. Hive goes on starting sessions and their workers, also once this budget is used up, and what they spend may be missing from what is shown as spent. What does hold them is a budget of their project or of their run.";

/// What it does at the level above, which no surface offers: every launch is refused while one stands.
pub const ACCOUNT_STOPS_ALL: &str = "As the file of rules sets the router now, Hive starts no session at all while a budget stands on an account, in no project and however much is left of it, since it does not know on which account the session would run. That is so until the budget is taken away, or until the file of rules names the level advise, at which no budget of an account holds a session yet. It stops no worker of a session that runs. What does hold one is a budget of its project or of its run.";

/// What it does where nobody knows at which level the router works.
pub const ACCOUNT_LEVEL_UNKNOWN: &str = "Nobody could say at which level the router works. In shadow and at the level advise no budget of an account holds a session yet, since Hive does not know on which account one runs: it goes on starting sessions, also once this budget is used up. Where the file of rules sets the router to hold more than that, Hive starts no session at all while a budget stands on an account. What does hold a session is a budget of its project or of its run.";

/// What it does where the daemon started over a file of rules that does not read.
pub const ACCOUNT_RULES_UNREAD: &str = "The file of rules does not read, so nobody knows at which level the router works. Until it reads, Hive starts no session at all, with a budget or without one. hive rules says what is wrong in it. Once it is mended Hive takes it within seconds, with no restart. No budget of an account holds a session then, since Hive does not know on which account one runs. What does hold one is a budget of its project or of its run.";

/// What is said beside [`row`] where the file of rules does not read and the daemon still goes by the one that it read before.
pub const RULES_OF_BEFORE: &str = "The file of rules does not read as it stands now, so the daemon goes by what it said before: hive rules says what is wrong in it.";

/// The place of a budget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// A run with every run below it.
    Run,
    /// A project with every project below it.
    Project,
    /// An account.
    Account,
}

/// At which level the router works, as far as anybody can say.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Router {
    /// It asks no budget.
    Shadow,
    /// It asks each one.
    Advise,
    /// It asks each one and lets no more begin than what is left takes. No surface offers this level.
    Enforce,
    /// The file of rules did not read when the daemon started, so no level holds.
    Refused,
    /// Nobody knows.
    Unknown,
}

/// What becomes of a launch that stands under a budget.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Launches {
    /// It goes, also once the budget is used up.
    Go,
    /// It goes until the budget is used up.
    UntilUsedUp,
    /// None goes, however much is left.
    None,
}

/// What a budget of one place does at one level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    /// What becomes of a launch, or `None` where nobody can say.
    pub launches: Option<Launches>,
    /// Whether a budget that is used up refuses a new worker of a session that Hive launched, or `None` where nobody can say.
    pub stops_workers: Option<bool>,
    /// The same in whole sentences.
    pub says: &'static str,
}

/// The row of `place` at the level of `router`.
///
/// The two rows of an account at [`Router::Advise`] and [`Router::Enforce`] hold for as long as no launch names an account.
/// A change by which the budget of a listed account holds a launch gives both new words and new values, and with them
/// [`ACCOUNT_LEVEL_UNKNOWN`] and [`what`].
pub fn row(place: Place, router: Router) -> Row {
    use Launches::{Go, None as Never, UntilUsedUp};
    let of = |launches, stops_workers, says| Row {
        launches,
        stops_workers,
        says,
    };
    match (place, router) {
        (Place::Run | Place::Project, Router::Shadow) => of(Some(Never), Some(false), IN_SHADOW),
        (Place::Run | Place::Project, Router::Advise) => of(Some(UntilUsedUp), Some(true), ASKED),
        (Place::Run | Place::Project, Router::Enforce) => {
            of(Some(UntilUsedUp), Some(true), HELD_TO)
        }
        (Place::Run | Place::Project, Router::Unknown) => of(None, None, LEVEL_UNKNOWN),
        (Place::Account, Router::Shadow) => of(Some(Go), Some(false), ACCOUNT_HOLDS_NONE),
        (Place::Account, Router::Advise) => of(Some(Go), Some(false), ACCOUNT_HOLDS_NONE),
        (Place::Account, Router::Enforce) => of(Some(Never), Some(false), ACCOUNT_STOPS_ALL),
        (Place::Account, Router::Unknown) => of(None, None, ACCOUNT_LEVEL_UNKNOWN),
        (Place::Run | Place::Project, Router::Refused) => of(Some(Never), None, RULES_UNREAD),
        (Place::Account, Router::Refused) => of(Some(Never), None, ACCOUNT_RULES_UNREAD),
    }
}

/// What budgets at `places` do together at the level of `router`: the sentences of their [`row`]s, each once.
///
/// Where a budget of an account stops every launch, its sentence stands alone: what the row of another place would let start
/// does not start then.
pub fn says(router: Router, places: &[Place]) -> Vec<&'static str> {
    let of_account = row(Place::Account, router);
    if places.contains(&Place::Account) && of_account.launches == Some(Launches::None) {
        return vec![of_account.says];
    }
    let mut words = Vec::new();
    for place in places {
        let says = row(*place, router).says;
        if !words.contains(&says) {
            words.push(says);
        }
    }
    words
}

/// What a budget of `place` does where others stand as well, one on an account among them if `caps_an_account`. That one is
/// said where it stops a launch which the budget of `place` would let start.
pub fn says_beside(router: Router, place: Place, caps_an_account: bool) -> Vec<&'static str> {
    let stops = |place| row(place, router).launches == Some(Launches::None);
    if caps_an_account && stops(Place::Account) && !stops(place) {
        return says(router, &[place, Place::Account]);
    }
    says(router, &[place])
}

/// What no budget does at any level, with what does it.
pub const GOES_ON: &str = "A cap is no promise that nothing more is spent. No budget of Hive ends a session: one that runs goes on turn after turn until you stop it. hive steer stop <session> stops one that Hive launched, and you end one that you started where it runs. What such a one spends is counted once Hive has read it, and Hive never holds it back.";

/// What a cap of nothing leaves.
pub const ZERO: &str =
    "A cap of $0.00 leaves nothing, today and on each day after it, for as long as it stands.";

/// What a session that is launched under a budget gets of it.
pub const HARNESS: &str = "A session that Hive launches under a budget of a run or a project gets what is left at that moment as a cap of its own, at which its harness stops it. A budget that you set or change later does not reach that cap.";

/// That there is one sort of budget.
pub const ONE_SORT: &str = "There is one sort of budget: one that only warns cannot be set.";

/// What a budget is not.
pub const NO_LIMIT: &str = "The limits of your subscription, such as those of five hours and of a week, are the provider's, and no budget changes them. The money here is what the work costs at the list prices of the API, which nobody bills on a subscription.";

/// What is said of a budget of a run or a project beside its [`row`], in this order: before a cap is set and with a list. What a
/// surface says once a cap is set is the row and [`GOES_ON`].
pub const WHAT: [&str; 4] = [GOES_ON, HARNESS, ONE_SORT, NO_LIMIT];

/// The same of a budget of an account, which no launch gets as a cap of its own yet.
pub const WHAT_OF_ACCOUNT: [&str; 3] = [GOES_ON, ONE_SORT, NO_LIMIT];

/// What is said of a budget of `place` beside its [`row`].
pub fn what(place: Place) -> &'static [&'static str] {
    match place {
        Place::Run | Place::Project => &WHAT,
        Place::Account => &WHAT_OF_ACCOUNT,
    }
}

/// The time over which a cap counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    /// Each day by itself, as for a project and an account.
    Day,
    /// The whole life of a run.
    Life,
}

/// What is said beside the spend of a place where nobody knows what is held there.
pub const NOT_COUNTING_HELD: &str = "not counting what running sessions still hold";

/// What a place has spent of `cap`, in whole sentences. `sum` is `None` where nobody knows what was spent. It names no amount
/// that is left, since the spend does not say what is held, and says that.
pub fn of_spent(cap: Money, sum: Option<&CostSum>, over: Over) -> String {
    let since = match over {
        Over::Day => "Today",
        Over::Life => "So far",
    };
    let Some(sum) = sum else {
        let unknown = "What it has spent is not known here.";
        return match cap {
            Money::ZERO => format!("{unknown} {ZERO}"),
            _ => unknown.to_owned(),
        };
    };
    let said = format!("{since} it has spent {}", spent(sum));
    if cap == Money::ZERO {
        return format!("{said}. {ZERO}");
    }
    if !is_used_up(cap, sum.money) {
        return format!("{said}, {NOT_COUNTING_HELD}.");
    }
    match over {
        Over::Day => format!(
            "{said}, so nothing is left for the rest of this day. The next day has the whole cap again."
        ),
        Over::Life => format!("{said}, so nothing is left, and no new day gives it more."),
    }
}

/// Why a text is no amount.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NoAmount {
    /// It is a number with no currency.
    NoCurrency,
    /// It names something else than US dollars after its number.
    OtherCurrency(String),
    /// It is no plain decimal number.
    NotDecimal,
    /// It has more than six places after the point.
    TooFine,
    /// It is more than Hive counts.
    TooLarge,
}

impl NoAmount {
    /// What is said of it. What the person typed is no part of it but the currency, which the surface shows safely.
    pub fn sentence(&self, shown: impl Fn(&str) -> String) -> String {
        match self {
            Self::NoCurrency => format!(
                "The amount names no currency. {WRITTEN} A shell reads a dollar sign for itself, so an amount with one may have lost digits on its way: $250 stands in single quotes."
            ),
            Self::OtherCurrency(other) => format!(
                "\"{}\" is no currency that a budget counts in: it counts US dollars, at the list prices of the API. {WRITTEN}",
                shown(other)
            ),
            Self::NotDecimal => format!(
                "That is no amount: it takes digits, with one point before the cents, and no sign, no space and no comma. {WRITTEN}"
            ),
            Self::TooFine => format!(
                "The amount has more than {PLACES} places after the point, and Hive counts no less than a millionth of a dollar. It rounds no cap. {WRITTEN}"
            ),
            Self::TooLarge => format!("The amount is more than Hive counts. {WRITTEN}"),
        }
    }
}

/// The amount that `text` says: `250usd`, `12.50USD` or `$12.50`.
///
/// # Errors
///
/// Why it is none.
pub fn amount(text: &str) -> Result<Money, NoAmount> {
    let (number, currency) = match text.strip_prefix('$') {
        Some(number) => (number, None),
        None => {
            let letter = text.find(|one: char| !(one.is_ascii_digit() || ".,+- '_".contains(one)));
            text.split_at_checked(letter.unwrap_or(text.len()))
                .map_or((text, None), |(number, unit)| (number, Some(unit)))
        }
    };
    let (whole, fraction) = match number.split_once('.') {
        Some((_, "")) => return Err(NoAmount::NotDecimal),
        Some((whole, fraction)) => (whole, fraction),
        None => (number, ""),
    };
    let is_digits = |text: &str| text.bytes().all(|one| one.is_ascii_digit());
    let leads = whole.len() > 1 && whole.starts_with('0');
    if whole.is_empty() || leads || !is_digits(whole) || !is_digits(fraction) {
        return Err(NoAmount::NotDecimal);
    }
    match currency {
        Some("") => return Err(NoAmount::NoCurrency),
        Some(unit) if !unit.eq_ignore_ascii_case("usd") => {
            return Err(NoAmount::OtherCurrency(unit.to_owned()));
        }
        _ => {}
    }
    if fraction.len() > PLACES {
        return Err(NoAmount::TooFine);
    }
    let millionths = format!("{whole}{fraction:0<PLACES$}");
    let millionths = millionths.parse().map_err(|_| NoAmount::TooLarge)?;
    Money::from_micros(millionths).map_err(|_| NoAmount::TooLarge)
}

/// A cap as it is said back: `$250.00`, and `$0.000001` where it has more than cents.
pub fn exact(cap: Money) -> String {
    let (whole, fraction) = (cap.micros() / 1_000_000, cap.micros() % 1_000_000);
    let places = format!("{fraction:06}");
    let (cents, finer) = places.split_at(2);
    format!("${whole}.{cents}{}", finer.trim_end_matches('0'))
}

/// Whether the requests of known cost alone, which spent `spent`, reach `cap`. Nothing is left then, whatever else is held.
pub fn is_used_up(cap: Money, spent: Money) -> bool {
    cap <= spent
}

/// What was spent, in words: `$229.12`, or `at least $229.12 (3 requests of unknown cost)`.
pub fn spent(sum: &CostSum) -> String {
    let known = known(sum.money);
    match sum.unpriced.get() {
        0 => known,
        1 => format!("at least {known} (1 request of unknown cost)"),
        n => format!("at least {known} ({n} requests of unknown cost)"),
    }
}

/// A sum with no request of unknown cost, as every surface writes it.
fn known(of: Money) -> String {
    money(&CostSum {
        money: of,
        unpriced: Count::ZERO,
    })
}

#[cfg(test)]
mod tests {
    use hive_core::cost::MAX_EXACT;

    use super::*;

    fn micros(of: u64) -> Money {
        Money::from_micros(of).expect("an amount")
    }

    fn sum(of: u64, unpriced: u64) -> CostSum {
        CostSum {
            money: micros(of),
            unpriced: Count::new(unpriced).expect("a count"),
        }
    }

    #[test]
    fn an_amount_is_read_to_the_millionth_and_said_back_as_it_is() {
        for (text, of, said) in [
            ("250usd", 250_000_000, "$250.00"),
            ("$250", 250_000_000, "$250.00"),
            ("12.5USD", 12_500_000, "$12.50"),
            ("$12.50", 12_500_000, "$12.50"),
            ("0usd", 0, "$0.00"),
            ("0.00usd", 0, "$0.00"),
            ("0.01usd", 10_000, "$0.01"),
            ("0.000001usd", 1, "$0.000001"),
            ("1.234500usd", 1_234_500, "$1.2345"),
            ("9007199254.740991usd", MAX_EXACT, "$9007199254.740991"),
        ] {
            let read = amount(text);
            assert_eq!(read, Ok(micros(of)), "{text}");
            assert_eq!(exact(micros(of)), said, "{text}");
            let again = format!("{}usd", said.trim_start_matches('$'));
            assert_eq!(amount(&again), Ok(micros(of)), "{said} reads as the same");
        }
    }

    #[test]
    fn what_is_no_plain_amount_is_refused_and_never_rounded_or_guessed_at() {
        let other = |unit: &str| NoAmount::OtherCurrency(unit.to_owned());
        for (text, why) in [
            // What a shell makes of $250 and of $12.50.
            ("50", NoAmount::NoCurrency),
            ("2.50", NoAmount::NoCurrency),
            ("250eur", other("eur")),
            ("250\u{20ac}", other("\u{20ac}")),
            ("1e3usd", other("e3usd")),
            ("250usdusd", other("usdusd")),
            ("", NoAmount::NotDecimal),
            ("usd", NoAmount::NotDecimal),
            ("$", NoAmount::NotDecimal),
            ("$250usd", NoAmount::NotDecimal),
            ("-5usd", NoAmount::NotDecimal),
            ("+5usd", NoAmount::NotDecimal),
            ("1,000usd", NoAmount::NotDecimal),
            ("12,50usd", NoAmount::NotDecimal),
            ("1.000.000usd", NoAmount::NotDecimal),
            ("250 usd", NoAmount::NotDecimal),
            (" 250usd", NoAmount::NotDecimal),
            (".5usd", NoAmount::NotDecimal),
            ("5.usd", NoAmount::NotDecimal),
            ("007usd", NoAmount::NotDecimal),
            ("\u{0662}usd", NoAmount::NotDecimal),
            ("0.0000001usd", NoAmount::TooFine),
            ("1.0000000usd", NoAmount::TooFine),
            ("9007199254.740992usd", NoAmount::TooLarge),
            ("99999999999999999999usd", NoAmount::TooLarge),
        ] {
            assert_eq!(amount(text), Err(why), "{text:?}");
        }
    }

    #[test]
    fn each_refusal_says_how_an_amount_is_written() {
        for why in [
            NoAmount::NoCurrency,
            NoAmount::OtherCurrency("eur".to_owned()),
            NoAmount::NotDecimal,
            NoAmount::TooFine,
            NoAmount::TooLarge,
        ] {
            let said = why.sentence(str::to_uppercase);
            assert!(said.contains(WRITTEN), "{said}");
        }
        let other = NoAmount::OtherCurrency("eur".to_owned());
        let said = other.sentence(str::to_uppercase);
        assert!(said.contains("\"EUR\""), "the surface shows it: {said}");
    }

    #[test]
    fn what_was_spent_is_never_more_than_it_is_and_uses_a_cap_up_at_its_last_millionth() {
        for (cap, of, spends, used_up) in [
            (250_000_000, sum(229_129_999, 0), "$229.12", false),
            (
                250_000_000,
                sum(0, 3),
                "at least $0.00 (3 requests of unknown cost)",
                false,
            ),
            (10_000_000, sum(9_999_999, 0), "$9.99", false),
            (10_000_000, sum(10_000_000, 0), "$10.00", true),
            (
                10_000_000,
                sum(12_000_000, 1),
                "at least $12.00 (1 request of unknown cost)",
                true,
            ),
            (0, sum(0, 0), "$0.00", true),
        ] {
            assert_eq!(spent(&of), spends);
            assert_eq!(
                is_used_up(micros(cap), of.money),
                used_up,
                "{cap}: {spends}"
            );
        }
    }

    const PLACES_OF_ONE: [Place; 3] = [Place::Run, Place::Project, Place::Account];
    const LEVELS: [Router; 5] = [
        Router::Shadow,
        Router::Advise,
        Router::Enforce,
        Router::Refused,
        Router::Unknown,
    ];

    /// What each row says agrees with what it holds to be so. That this is what the daemon does is held in the crate `hive`.
    #[test]
    fn each_row_says_in_words_what_it_holds_of_a_launch_and_of_a_worker() {
        for place in PLACES_OF_ONE {
            for router in LEVELS {
                let Row {
                    launches,
                    stops_workers,
                    says,
                } = row(place, router);
                let at = format!("{place:?} at {router:?}: {says}");
                let has = |words: &str| says.contains(words);
                match launches {
                    Some(Launches::Go) => {
                        assert!(
                            has("goes on starting sessions")
                                && has("also once this budget is used up"),
                            "{at}"
                        );
                    }
                    Some(Launches::UntilUsedUp) => {
                        assert!(
                            has("starts sessions under a budget")
                                && has("none where nobody knows what is left"),
                            "{at}"
                        );
                    }
                    Some(Launches::None) => {
                        assert!(
                            has("starts nothing of its own") || has("starts no session at all"),
                            "{at}"
                        );
                    }
                    None => assert!(has("Nobody could say at which level"), "{at}"),
                }
                let stops = has("refuses each new worker");
                assert_eq!(
                    stops,
                    stops_workers == Some(true)
                        || (place != Place::Account && router == Router::Unknown),
                    "{at}"
                );
                // The cap of an account holds no work yet, and whoever sets one is told what does.
                let names_what_holds = has("is a budget of");
                assert_eq!(names_what_holds, place == Place::Account, "{at}");
                assert_eq!(
                    has("hive rules says what is wrong"),
                    router == Router::Refused,
                    "{at}"
                );
                // The level above advise is offered to nobody.
                assert!(!says.contains("enforce"), "{at}");
            }
            for said in what(place) {
                assert!(!said.contains("enforce"), "{said}");
            }
            assert!(
                what(place).contains(&GOES_ON),
                "a session that runs goes on, whatever holds: {place:?}"
            );
            assert_eq!(
                what(place).contains(&HARNESS),
                place != Place::Account,
                "{place:?}"
            );
        }
    }

    /// The way out stands in the same words wherever it is said, and with it that it needs no restart.
    #[test]
    fn where_a_budget_of_an_account_stops_every_launch_its_sentence_stands_alone() {
        use Place::{Account, Project, Run};
        for (router, both, beside) in [
            (
                Router::Shadow,
                vec![IN_SHADOW, ACCOUNT_HOLDS_NONE],
                vec![IN_SHADOW],
            ),
            (Router::Advise, vec![ASKED, ACCOUNT_HOLDS_NONE], vec![ASKED]),
            (
                Router::Enforce,
                vec![ACCOUNT_STOPS_ALL],
                vec![ACCOUNT_STOPS_ALL],
            ),
            (
                Router::Refused,
                vec![ACCOUNT_RULES_UNREAD],
                vec![RULES_UNREAD],
            ),
            (
                Router::Unknown,
                vec![LEVEL_UNKNOWN, ACCOUNT_LEVEL_UNKNOWN],
                vec![LEVEL_UNKNOWN],
            ),
        ] {
            assert_eq!(says(router, &[Run, Project, Account]), both, "{router:?}");
            for place in [Run, Project] {
                let alone = vec![row(place, router).says];
                assert_eq!(says(router, &[place]), alone, "{router:?}");
                assert_eq!(says_beside(router, place, false), alone, "{router:?}");
                assert_eq!(says_beside(router, place, true), beside, "{router:?}");
            }
        }
        // The one sentence says what the other would have said as well.
        assert!(ACCOUNT_RULES_UNREAD.starts_with(RULES_UNREAD));
    }

    #[test]
    fn where_nothing_starts_the_row_says_how_it_starts_again() {
        for router in [Router::Shadow, Router::Unknown] {
            let says = row(Place::Project, router).says;
            assert!(
                says.contains(SWITCH_ON) && says.contains("with no restart"),
                "{says}"
            );
            assert!(says.contains("however much is left"), "{says}");
        }
        for (place, router) in [
            (Place::Run, Router::Shadow),
            (Place::Account, Router::Enforce),
        ] {
            let says = row(place, router).says;
            assert!(says.contains("until the budget is taken away"), "{says}");
        }
        // To switch the router on gives an account nothing that holds.
        for router in LEVELS {
            assert!(
                !row(Place::Account, router).says.contains(SWITCH_ON),
                "{router:?}"
            );
        }
    }

    #[test]
    fn what_was_spent_is_said_with_what_it_does_not_count_and_what_the_next_day_has() {
        let (ten, none) = (micros(10_000_000), Money::ZERO);
        let spends = sum(12_000_000, 0);
        for (cap, sum, over, said) in [
            // A session under way holds a part of the last dollar, which the spend does not say.
            (ten, Some(sum(9_000_000, 0)), Over::Day, "Today it has spent $9.00, not counting what running sessions still hold.".to_owned()),
            (ten, Some(sum(9_999_999, 0)), Over::Life, "So far it has spent $9.99, not counting what running sessions still hold.".to_owned()),
            (ten, Some(sum(0, 2)), Over::Day, "Today it has spent at least $0.00 (2 requests of unknown cost), not counting what running sessions still hold.".to_owned()),
            (ten, Some(sum(10_000_000, 0)), Over::Day, "Today it has spent $10.00, so nothing is left for the rest of this day. The next day has the whole cap again.".to_owned()),
            (ten, Some(spends), Over::Day, "Today it has spent $12.00, so nothing is left for the rest of this day. The next day has the whole cap again.".to_owned()),
            (ten, Some(spends), Over::Life, "So far it has spent $12.00, so nothing is left, and no new day gives it more.".to_owned()),
            (none, Some(spends), Over::Day, format!("Today it has spent $12.00. {ZERO}")),
            (none, Some(sum(0, 0)), Over::Life, format!("So far it has spent $0.00. {ZERO}")),
            (ten, None, Over::Day, "What it has spent is not known here.".to_owned()),
            (none, None, Over::Day, format!("What it has spent is not known here. {ZERO}")),
        ] {
            assert_eq!(of_spent(cap, sum.as_ref(), over), said);
        }
    }
}
