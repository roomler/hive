//! A limit of the account in the stream of a launched session (`rate_limit_event`). A session
//! without a terminal runs no status line, so its stream is where the limits of its account are
//! read.
//!
//! | `rate_limit_info` | The reading |
//! |---|---|
//! | `status` `rejected` | the window is used up, the whole of it, until `resetsAt` |
//! | another `status`, with a `utilization` from 0 to 1 | that share of the window |
//! | another `status`, with a `utilization` past 1 and below 2 | the whole of the window |
//! | another `status` with no `utilization` | none: the line does not say how much is used, and the last reading stays |
//!
//! The window is `rateLimitType`: `five_hour`, `seven_day` as the weekly one, and any other by its
//! key, as the status line names them ([`crate::statusline`]). `resetsAt` is in seconds of Unix
//! time; one that does not read leaves the reading without a reset. The documentation gives
//! `utilization` as a fraction from 0.0 to 1.0. A little more than 1 is a window that was passed, and
//! so the whole of it, as every adapter says ([`Share::at_most_whole`]). A number from 2 on is no
//! such fraction, as a percentage is none, and is read as no share.
//!
//! The line states no time. The control gives the reading the one at which the line came, and
//! gives none of a window that was reset since ([`WAS_RESET`]), nor one whose line came at a time
//! that nobody kept ([`NO_TIME`]), but for a refusal whose reset is ahead.
//!
//! Of two readings of one window the later one counts. The ids of two that came at one time order
//! them ([`id`]).
//!
//! The line names no account. It is the one that Hive gave the session
//! ([`hive_adapter::Known::account`]), and where Hive knows none the line gives no event. The
//! stream writes the kind only where the declaration names it as the writer
//! ([`hive_adapter::Writers::unkeyed`]).

use hive_adapter::Skipped;
use hive_core::account::{Limit, LimitWindow, Share};
use hive_core::cost::Money;
use hive_core::event::EventId;
use hive_core::id::ExternalId;
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use serde::Deserialize;
use serde_json::value::RawValue;

/// The skip of a limit of an account that Hive does not know.
pub const NO_ACCOUNT: Skipped = Skipped::Unreadable {
    what: "a limit in the stream of a session whose account Hive does not know",
};

/// The skip of a limit that names no window.
pub const NO_WINDOW: Skipped = Skipped::Unreadable {
    what: "a limit in the stream that names no window",
};

/// The skip of a limit that does not say how much of its window is used.
pub const NO_SHARE: Skipped = Skipped::Unreadable {
    what: "a limit in the stream that does not say how much of its window is used",
};

/// The skip of a limit whose window was reset since.
pub const WAS_RESET: Skipped = Skipped::Unreadable {
    what: "a limit in the stream of a window that was reset since",
};

/// The skip of a limit whose line came at a time that nobody kept.
pub const NO_TIME: Skipped = Skipped::Unreadable {
    what: "a limit in the stream whose line came at a time that is not known",
};

/// The status of a request that the provider refused, since the window is used up.
const REJECTED: &str = "rejected";

/// The line.
#[derive(Deserialize)]
struct Told<'a> {
    #[serde(borrow)]
    rate_limit_info: Option<Info<'a>>,
}

/// What it says of the limit.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info<'a> {
    status: Option<String>,
    rate_limit_type: Option<String>,
    #[serde(borrow)]
    resets_at: Option<&'a RawValue>,
    #[serde(borrow)]
    utilization: Option<&'a RawValue>,
}

/// The limit that `line` tells of `account`, or the skip that says why it tells none.
pub fn read(line: &[u8], account: Option<AccountRef>) -> Result<Limit, Skipped> {
    let told = serde_json::from_slice::<Told<'_>>(line)
        .ok()
        .and_then(|line| line.rate_limit_info)
        .ok_or(NO_SHARE)?;
    let used = if told.status.as_deref() == Some(REJECTED) {
        Share::WHOLE
    } else {
        told.utilization
            .and_then(|share| share_of(share.get()))
            .ok_or(NO_SHARE)?
    };
    let window = told
        .rate_limit_type
        .as_deref()
        .and_then(window)
        .ok_or(NO_WINDOW)?;
    Ok(Limit {
        account: account.ok_or(NO_ACCOUNT)?,
        window,
        used,
        resets_at: told
            .resets_at
            .and_then(|seconds| seconds_of(seconds.get()))
            .and_then(|seconds| seconds.checked_mul(1_000))
            .and_then(|millis| Timestamp::from_unix_millis(millis).ok()),
    })
}

/// The id of a reading at `at`, which the store takes for the later of two of one time where it is
/// the greater one: the one of the larger `share`, in parts per million, and of two with one share
/// the one whose line `begins` later in its stream, up to its first 4 GiB. The rest tells apart
/// what the reading is `of`, its session, account and window. Nothing of it is drawn, so a reading
/// that is given a second time with its time has the same id, and the store keeps it once.
pub fn id(at: Timestamp, share: u32, begins: u64, of: &str) -> EventId {
    // FNV-1a, whose result is the same in every build.
    let hash = of.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let rest_of = (hash ^ (hash >> 32)) & 0x3f_ffff;
    let begins = begins.min(u64::from(u32::MAX));
    let [_, _, first, second] = (share >> 8).to_be_bytes();
    let rest = (u64::from(share & 0xff) << 54) | (begins << 22) | rest_of;
    let [a, b, c, d, e, f, g, h] = rest.to_be_bytes();
    EventId::new(at, [first, second, a, b, c, d, e, f, g, h])
}

/// Whether `line` tells of a request that the provider refused, since the window is used up.
pub fn refused(line: &[u8]) -> bool {
    serde_json::from_slice::<Told<'_>>(line)
        .ok()
        .and_then(|line| line.rate_limit_info?.status)
        .is_some_and(|status| status == REJECTED)
}

/// A window by the key that the harness gives it, or `None` where the key is no name, or is
/// `weekly`, which would name the weekly window that Hive knows a second way.
fn window(key: &str) -> Option<LimitWindow> {
    match key {
        "five_hour" => Some(LimitWindow::FiveHour {}),
        "seven_day" => Some(LimitWindow::Weekly {}),
        "weekly" => None,
        other => ExternalId::from_reported(other)
            .ok()
            .map(|name| LimitWindow::Reported { name }),
    }
}

/// The whole seconds of a number, written as one or as a text of one.
fn seconds_of(text: &str) -> Option<i64> {
    let number = text.trim_matches('"');
    let whole = number.split_once('.').map_or(number, |(whole, part)| {
        let digits = part.bytes().all(|byte| byte.is_ascii_digit());
        if digits { whole } else { "" }
    });
    whole.parse().ok()
}

/// A share as the number is written, from 0 to 1, the whole for one past 1 and below 2, or `None`
/// for any other. The number is read by the one decimal reader of the core, that of an amount of
/// money, which never passes through a float: an amount of `s` dollars is `s` times a million
/// micro-dollars, which are parts per million.
fn share_of(text: &str) -> Option<Share> {
    let parts = Money::from_dollars(text).ok()?.micros();
    (parts < 2 * u64::from(Share::WHOLE.parts())).then(|| Share::at_most_whole(parts))
}

#[cfg(test)]
mod tests {
    use hive_core::id::AccountFingerprint;
    use serde_json::{Value, json};

    use super::*;

    fn account() -> AccountRef {
        AccountRef::Fingerprint {
            fingerprint: AccountFingerprint::try_from(String::from("3f9a0c12b7e4d561"))
                .expect("a fingerprint"),
        }
    }

    /// Whatever was drawn, the share decides before the place, and each bit of either counts.
    #[test]
    fn the_ids_of_two_readings_of_one_time_order_them_by_share_and_then_by_place() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let ordered = [
            (0, 0),
            (0, u64::from(u32::MAX)),
            (1, 0),
            (255, 9),
            (256, 8),
            (999_999, 8),
            (1_000_000, 0),
            (1_000_000, 1),
            (1_000_000, 1 << 31),
        ];
        for pair in ordered.windows(2) {
            for (one, other) in [("one", "other"), ("other", "one")] {
                let low = id(at, pair[0].0, pair[0].1, one);
                let high = id(at, pair[1].0, pair[1].1, other);
                assert!(low < high, "{pair:?}: {low} is not before {high}");
                assert_eq!(high.made_at(), Some(at));
            }
        }
        let [one, other] = ["one", "other"].map(|of| id(at, 7, 7, of));
        assert_ne!(one, other, "two sessions may tell one reading at one time");
        assert_eq!(one, id(at, 7, 7, "one"), "one reading has two ids");
    }

    fn told(info: &Value) -> Result<Limit, Skipped> {
        let line = json!({ "type": "rate_limit_event", "rate_limit_info": info });
        read(line.to_string().as_bytes(), Some(account()))
    }

    fn parts(used: &Limit) -> u32 {
        u32::from(used.used)
    }

    /// A line with a share gives it, exactly as it is written, with its window and its reset.
    #[test]
    fn a_line_with_a_share_gives_a_reading() {
        for (written, share) in [
            ("0", 0),
            ("0.07", 70_000),
            ("0.875", 875_000),
            ("1", 1_000_000),
            ("1.02", 1_000_000),
            ("1.999999", 1_000_000),
        ] {
            let utilization: Value = serde_json::from_str(written).expect("a number");
            let limit = told(&json!({
                "status": "allowed_warning",
                "rateLimitType": "seven_day",
                "utilization": utilization,
                "resetsAt": 1_790_000_000,
            }))
            .expect("a reading");
            assert_eq!(parts(&limit), share, "{written}");
            assert_eq!(limit.window, LimitWindow::Weekly {});
            assert_eq!(limit.account, account());
            assert_eq!(
                limit.resets_at,
                Timestamp::from_unix_millis(1_790_000_000_000).ok()
            );
        }
    }

    /// A refused request says that the window is used up, whatever share stands beside it.
    #[test]
    fn a_rejected_line_says_that_the_window_is_used_up() {
        for more in [
            json!({}),
            json!({ "utilization": 0.98 }),
            json!({ "utilization": 104 }),
        ] {
            let mut info = json!({
                "status": "rejected",
                "rateLimitType": "five_hour",
                "resetsAt": 1_790_000_000,
            });
            for (name, value) in more.as_object().into_iter().flatten() {
                info[name] = value.clone();
            }
            let limit = told(&info).expect("a reading");
            assert_eq!(limit.used, Share::WHOLE, "{info}");
            assert_eq!(limit.window, LimitWindow::FiveHour {});
            assert!(limit.resets_at.is_some());
        }
    }

    /// A refusal counts however its reset is written, and has the reset where that reads.
    #[test]
    fn a_refusal_counts_whatever_its_reset_is() {
        let reset = Timestamp::from_unix_millis(1_790_000_000_000).ok();
        for (written, read) in [
            (json!(1_790_000_000), reset),
            (json!(1_790_000_000.75), reset),
            (json!("1790000000"), reset),
            (json!("soon"), None),
            (json!("1790000000.x"), None),
            (json!(true), None),
            (json!({ "at": 5 }), None),
            (json!(i64::MAX), None),
            (json!(null), None),
        ] {
            let limit = told(&json!({
                "status": "rejected",
                "rateLimitType": "five_hour",
                "resetsAt": written,
            }))
            .expect("a reading");
            assert_eq!(
                (limit.used, limit.resets_at),
                (Share::WHOLE, read),
                "{written}"
            );
        }
    }

    /// What a line does not say is not made up: with no share, or a number that is none, there is
    /// no reading, and so with no window and with no account.
    #[test]
    fn a_line_that_does_not_say_how_much_is_used_gives_no_reading() {
        let of = |more: Value| {
            let mut info = json!({ "status": "allowed", "rateLimitType": "five_hour" });
            for (name, value) in more.as_object().into_iter().flatten() {
                info[name] = value.clone();
            }
            told(&info)
        };
        for more in [
            json!({}),
            json!({ "utilization": null }),
            json!({ "utilization": 87 }),
            json!({ "utilization": 2 }),
            json!({ "utilization": -0.5 }),
            json!({ "utilization": "0.5" }),
        ] {
            assert_eq!(of(more.clone()), Err(NO_SHARE), "{more}");
        }
        assert_eq!(told(&Value::Null), Err(NO_SHARE));
        for key in [json!(null), json!(""), json!("weekly")] {
            let more = json!({ "utilization": 0.5, "rateLimitType": key });
            assert_eq!(of(more.clone()), Err(NO_WINDOW), "{more}");
        }
        let line = json!({ "rate_limit_info": {
            "status": "rejected", "rateLimitType": "five_hour",
        } });
        assert_eq!(read(line.to_string().as_bytes(), None), Err(NO_ACCOUNT));
    }

    /// A window that Hive has no name for goes by its key.
    #[test]
    fn a_window_without_a_name_in_hive_goes_by_its_key() {
        let limit = told(&json!({
            "status": "rejected",
            "rateLimitType": "seven_day_orchard",
        }))
        .expect("a reading");
        let name = ExternalId::from_reported("seven_day_orchard").expect("a key");
        assert_eq!(limit.window, LimitWindow::Reported { name });
        assert_eq!(limit.resets_at, None);
    }
}
