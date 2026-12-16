//! `hive accounts`: the accounts in their order, each window with what was used, when it resets,
//! how fast it burns and when it runs out.
//!
//! ```text
//!  #  account       window  used  resets in       burn   runs out    today   live
//!  1  personal-max  5h       96%  1h20m           12%/h  out in 20m  $18.40     2
//!                   wk       61%  75h00m          <1%/h  -
//!  2  second-max    5h        0%  reset at 07:50  -      -           $4.10      6
//!  -  a1b2c3d4      5h      100%  -               -      full        $0.00      0
//! ```
//!
//! The words of a window are the cockpit's ([`figure`]): `out in 20m` where a rate uses it up
//! before its reset, `full` where it is used up, and never a time to run out that has passed. A
//! window whose reset time has passed reads as the cockpit reads it until the next reading: none
//! used, no rate and no time to run out, and `reset at 07:50`, the time of its reset in the zone of
//! the installation. An account that no file lists is shown by the start of its fingerprint, and
//! has no place in the order. A burn rate that the readings do not give is `-` (B10's D16), and one
//! above nothing and under one percent `<1%/h`. The limits stay whole under `--project`: the share
//! of the chosen projects is the column `today` of each account, as `narrowed_today` gives it. A
//! countdown runs from the `at` of the answer, as the command line reads no clock for a figure,
//! and a share is marked as in the cockpit ([`Mark::of_used`]). An account with no reading yet has
//! one row, with `-` for each figure of a window. With `--json` it prints the page of
//! `GET /v1/accounts` as the daemon gave it.

use hive_api::contract::views::{AccountPage, AccountView, LimitView};
use hive_core::account::Share;
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use hive_tui::page::zone::Zone;

use super::code::Code;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::out::{Mark, Style};
use super::words::{Call, Command, Kind, Run};

/// The command.
pub const COMMAND: Command = Command {
    name: "accounts",
    phase: 1,
    block: "B15",
    kind: Kind::Look,
    about: "The accounts in their order, with the observed limits.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// The route that it asks.
pub const ASKS: &[&str] = &["accounts.list"];

/// The columns.
const COLUMNS: [Column; 9] = [
    Column {
        head: "#",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "account",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "window",
        align: Align::Left,
        shrinks: true,
    },
    Column {
        head: "used",
        align: Align::Right,
        shrinks: false,
    },
    Column {
        head: "resets in",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "burn",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "runs out",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "today",
        align: Align::Left,
        shrinks: false,
    },
    Column {
        head: "live",
        align: Align::Right,
        shrinks: false,
    },
];

/// The column of the share used.
const USED: usize = 3;

/// The column of when a window runs out.
const RUNS_OUT: usize = 6;

/// The words of no account.
pub const NO_ACCOUNT: &str = "No account.";

/// The name of an account: its name in the person's list, else the start of its fingerprint, as
/// in the cockpit.
fn name(view: &AccountView) -> String {
    match (&view.account, &view.reference) {
        (Some(account), _) => account.name.as_str().to_owned(),
        (None, AccountRef::Fingerprint { fingerprint }) => {
            fingerprint.as_str().chars().take(8).collect()
        }
        (None, AccountRef::Listed { account }) => account.to_string(),
    }
}

/// The cells of a window, from `window` to `runs out`, at `at` in `zone`, with the marks of its
/// share and of when it runs out: a window that is full is marked as one past the alarm.
fn window(
    limit: &LimitView,
    at: Timestamp,
    zone: &Zone,
) -> ([String; 5], Option<Mark>, Option<Mark>) {
    let label = printable(&figure::window(&limit.limit.window)).into_owned();
    if let Some(reset) = limit.limit.resets_at.filter(|reset| *reset <= at) {
        let cells = [
            label,
            figure::percent(Share::ZERO),
            figure::reset_at(zone, reset),
            figure::burn(None),
            "-".to_owned(),
        ];
        return (cells, None, None);
    }
    let resets = limit
        .limit
        .resets_at
        .and_then(|reset| figure::countdown(at, reset))
        .unwrap_or_else(|| "-".to_owned());
    let runs_out = figure::runs_out(limit.used_now, limit.used_up_at, at);
    let full = runs_out.as_deref() == Some(figure::FULL);
    (
        [
            label,
            figure::percent(limit.used_now),
            resets,
            figure::burn(limit.burn_per_hour),
            runs_out.unwrap_or_else(|| "-".to_owned()),
        ],
        Mark::of_used(limit.used_now),
        full.then_some(Mark::Alarm),
    )
}

/// The text of the accounts, within 80 columns, with the times of the resets in `zone`.
pub fn render(page: &AccountPage, zone: &Zone) -> String {
    render_in(page, zone, Style::PLAIN)
}

/// [`render`], with the marks coloured where `style` colours.
pub fn render_in(page: &AccountPage, zone: &Zone, style: Style) -> String {
    if page.items.is_empty() {
        return format!(" {NO_ACCOUNT}\n");
    }
    let mut table = Table::new(&COLUMNS);
    for view in &page.items {
        let order = view
            .order
            .map_or_else(|| "-".to_owned(), |order| order.to_string());
        let today = figure::money(view.narrowed_today.as_ref().unwrap_or(&view.today));
        let none = || std::array::from_fn(|_| "-".to_owned());
        let windows: Vec<([String; 5], Option<Mark>, Option<Mark>)> = if view.limits.is_empty() {
            vec![(none(), None, None)]
        } else {
            view.limits
                .iter()
                .map(|limit| window(limit, page.at, zone))
                .collect()
        };
        for (at, (cells, used, left)) in windows.into_iter().enumerate() {
            let first = at == 0;
            let mut row = vec![
                if first { order.clone() } else { String::new() },
                if first {
                    printable(&name(view)).into_owned()
                } else {
                    String::new()
                },
            ];
            row.extend(cells);
            if first {
                row.push(today.clone());
                row.push(view.live_sessions.to_string());
            }
            table.row(row);
            for (column, mark) in [(USED, used), (RUNS_OUT, left)] {
                if let Some(mark) = mark {
                    table.mark(column, mark);
                }
            }
        }
    }
    table.render_in(WIDTH, style)
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let zone = Zone::or_utc(&look.installation.typed.zone);
    match look.get::<AccountPage>("accounts.list", "/v1/accounts", &[]) {
        Ok(page) => call.show(&page.raw, |style| render_in(&page.typed, &zone, style)),
        Err(fault) => call.fault(&fault),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, account, limit, ran};

    fn daemon() -> Fake {
        Fake::new().with(
            "/v1/accounts",
            fake::page(json!([
                account(
                    910,
                    Some("personal"),
                    Some(1),
                    json!([
                        limit(910, "five_hour", 96, Some(80), Some(12), Some(20)),
                        limit(910, "weekly", 61, Some(4500), None, None),
                    ])
                ),
                account(911, Some("second"), Some(2), json!([])),
                account(
                    913,
                    Some("third"),
                    Some(3),
                    json!([limit(913, "five_hour", 80, Some(-10), Some(5), Some(30))])
                ),
                account(
                    912,
                    None,
                    None,
                    json!([limit(912, "five_hour", 100, Some(30), None, None)])
                ),
            ])),
        )
    }

    #[test]
    fn accounts_show_dash_for_a_burn_the_readings_do_not_give() {
        let (code, output, errors) = ran(&daemon(), &["accounts"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(
            output,
            " #  account   window  used  resets in       burn   runs out    today  live\n\
             \x201  personal  5h       96%  1h20m           12%/h  out in 20m  $1.84     2\n\
             \x20             wk       61%  75h00m          -      -\n\
             \x202  second    -          -  -               -      -           $1.84     2\n\
             \x203  third     5h        0%  reset at 07:50  -      -           $1.84     2\n\
             \x20-  3f9a0c12  5h      100%  30m             -      full        $1.84     2\n"
        );
    }

    #[test]
    fn a_window_past_its_reset_reads_as_in_the_cockpit_with_the_time_of_its_reset() {
        let (_, output, _) = ran(&daemon(), &["accounts"]);
        let line = output
            .lines()
            .find(|line| line.contains("third"))
            .expect("the account whose window reset");
        assert!(
            line.contains(" 0%") && line.contains("reset at 07:50") && !line.contains("out in"),
            "none used, no time to run out, and the time of the reset: {line}"
        );
    }

    #[test]
    fn a_used_up_window_says_so() {
        let (_, output, _) = ran(&daemon(), &["accounts"]);
        let line = output
            .lines()
            .last()
            .expect("the account known by its fingerprint");
        assert!(line.contains("100%") && line.contains("full"), "{line}");
        let page: hive_api::contract::views::AccountPage =
            serde_json::from_value(fake::page(json!([account(
                910,
                Some("personal"),
                Some(1),
                json!([limit(910, "five_hour", 100, Some(30), None, None)])
            )])))
            .expect("a page");
        let style = crate::cli::out::Style {
            terminal: true,
            colour: true,
        };
        let zone = hive_tui::page::zone::Zone::utc();
        let coloured = super::render_in(&page, &zone, style);
        assert!(
            coloured.contains("\u{1b}[31m100%\u{1b}[0m")
                && coloured.contains("\u{1b}[31mfull\u{1b}[0m"),
            "a window used up is marked on a terminal that takes colour: {coloured:?}"
        );
        assert!(!super::render(&page, &zone).contains('\u{1b}'));
    }
}
