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
//!
//! Behind the table stands a line for each account that the person skips, with its end, and for each listed one on which
//! no session can start on this node, with why. The first is a state of the page, and the second a value that `--json`
//! adds to it, [`NO_SESSION_ON`]: the daemon knows an account by its list, and the files, the disk and the book of the
//! vault, which holds no value, say what it has here. The reasons are those of `hive steer launch`, by one function
//! ([`no_session_on`]): the profile, its folder and its setup, a login that counts for an account before it, a key that no
//! session gets, and settings that let no launch start. What only a launch says is not among them: whether the
//! scope of a key and the files of the project let it through there, whether a budget of a day holds the work on an account
//! that pays by a key, and whether each file of the profile from which a session would take something up reads.
//!
//! Where the accounts file does not load, or a folder stands in its place, the command says so, and not that there is no
//! account. With `--json` it is the value [`UNREAD`]. Without a list no session starts then. A daemon that read a list
//! before goes on by it while the file does not load, so the line says that the table shows that one.
//!
//! Where the accounts file of this home lists accounts and none of them names the default profile of the harness, the
//! command says so behind the table, on the standard error, with the lines that name it ([`unlisted`]): no session
//! starts on that profile then, and the person learns it before a launch is refused. With `--json` the same words are a
//! value of the page, [`UNLISTED_DEFAULT`], which stands nowhere else.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use hive_api::contract::views::{AccountPage, AccountState, AccountView, LimitView};
use hive_core::account::Share;
use hive_core::id::NodeId;
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;
use hive_registry::file::Disk;
use hive_tui::page::zone::Zone;
use serde_json::{Value as Json, json};

use super::code::Code;
use super::look::Got;
use super::out::figure;
use super::out::text::{Align, Column, Table, WIDTH, printable};
use super::out::{Mark, Style};
use super::steer::brought::no_session_on;
use super::words::{Call, Command, Kind, Run};
use crate::accounts::launch::UNLISTED;
use crate::daemon::defined::OfFiles;
use crate::daemon::ids::read_ids;
use crate::daemon::launched::spawn::{POLICY, policy_under};
use crate::daemon::launching::in_its_place;
use crate::doctor::machine::{Machine as _, Real};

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
    let mut words = table.render_in(WIDTH, style);
    for view in &page.items {
        if let Some(AccountState::Skipped { until }) = &view.state {
            let until =
                until.map_or_else(|| "you take it back".to_owned(), |until| zone.head(until));
            let _ = writeln!(
                words,
                " {} is skipped until {until}.",
                printable(&name(view))
            );
        }
    }
    words
}

/// The value that `--json` adds to the page of the daemon: the names of the accounts of which the accounts file names
/// no profile of Claude Code on this node.
const WITHOUT_A_PROFILE: &str = "without_a_profile";

/// The value that `--json` adds to the page of the daemon where the words of [`OfHome::unlisted`] stand.
const UNLISTED_DEFAULT: &str = "unlisted_default_profile";

/// The value that `--json` adds to the page of the daemon: the name of each listed account on which no session can start
/// on this node, and why.
const NO_SESSION_ON: &str = "no_session_on";

/// The value that `--json` adds to the page of the daemon where nobody knows which accounts the file lists, with why.
const UNREAD: &str = "unread_accounts_file";

/// What the accounts file of a home says of the sessions on its node.
#[derive(Default)]
struct OfHome {
    /// What the command says where accounts are listed and none of them names the default profile.
    unlisted: Option<&'static str>,
    /// The names of the accounts that have no profile of Claude Code here.
    without: Vec<String>,
    /// The name of each account on which no session can start here, and why.
    cannot: Vec<(String, String)>,
    /// What stands in the place of a list that loads.
    unread: Option<Unread>,
}

/// An accounts file that gives no list, by its path.
enum Unread {
    /// The file does not load.
    File(String),
    /// A folder stands in its place.
    Folder(String),
}

impl Unread {
    /// What the command says of it. `lists` says whether the daemon lists accounts all the same.
    fn says(&self, lists: bool) -> String {
        match self {
            Self::File(file) if lists => format!(
                "The accounts file {file} does not load now. The table shows the list that loaded last, and Hive goes on by that one. The command hive check says what is wrong with the file."
            ),
            Self::File(file) => format!(
                "The accounts file {file} does not load, so nobody knows which accounts it lists, and Hive starts no session. The command hive check says what is wrong with it."
            ),
            Self::Folder(file) => format!(
                "A folder stands in the place of the accounts file {file}, so nobody knows which accounts it lists, and Hive starts no session until that folder is moved away."
            ),
        }
    }
}

/// What the accounts file of `home` says of the sessions on this node, for the person whose folder is `person`, or
/// `None` where the daemon of the answer, on the node `node`, is not the one of the home, since its files say nothing of
/// that one then. `managed` and `policy` are the settings of the harness that bind a launch beside those of its profile.
fn of_home(
    home: &Path,
    node: NodeId,
    person: Option<PathBuf>,
    managed: &[PathBuf],
    policy: &dyn Fn() -> io::Result<Option<String>>,
) -> Option<OfHome> {
    let ids = read_ids(home)
        .ok()
        .flatten()
        .filter(|ids| ids.node == node)?;
    let files = OfFiles::read(home, ids, &Disk, person);
    let snapshot = files.snapshot();
    let of = files.of_accounts();
    let folder = in_its_place(&files, &snapshot).map(|file| file.display().to_string());
    let file = || of.unread().map(|file| Unread::File(file.to_owned()));
    Some(OfHome {
        unlisted: of.lacks_the_default().then_some(UNLISTED),
        without: of
            .without_a_profile()
            .into_iter()
            .map(str::to_owned)
            .collect(),
        cannot: no_session_on(&files, &snapshot, managed, policy),
        unread: folder.map(Unread::Folder).or_else(file),
    })
}

fn run(call: &mut Call<'_, '_>) -> Code {
    let Some(look) = call.look else {
        return Code::Failed;
    };
    let zone = Zone::or_utc(&look.installation.typed.zone);
    match look.get::<AccountPage>("accounts.list", "/v1/accounts", &[]) {
        Ok(page) => {
            let node = look.installation.typed.node;
            let managed = Real.managed_settings();
            let policy = || policy_under(POLICY);
            let of = of_home(call.home, node, std::env::home_dir(), &managed, &policy);
            let of = of.unwrap_or_default();
            show(call, page, &of, &zone)
        }
        Err(fault) => call.fault(&fault),
    }
}

/// Shows the page with what the accounts file of the home says.
fn show(call: &mut Call<'_, '_>, mut page: Got<AccountPage>, of: &OfHome, zone: &Zone) -> Code {
    let lists = page.typed.items.iter().any(|view| view.account.is_some());
    let unread = of.unread.as_ref().map(|unread| unread.says(lists));
    if let Some(members) = page.raw.as_object_mut() {
        if let Some(words) = of.unlisted {
            members.insert(UNLISTED_DEFAULT.to_owned(), words.into());
        }
        if !of.without.is_empty() {
            members.insert(WITHOUT_A_PROFILE.to_owned(), of.without.clone().into());
        }
        if !of.cannot.is_empty() {
            let each = of.cannot.iter();
            let each: Vec<Json> = each
                .map(|(name, why)| json!({"account": name, "why": why}))
                .collect();
            members.insert(NO_SESSION_ON.to_owned(), each.into());
        }
        if let Some(words) = &unread {
            members.insert(UNREAD.to_owned(), words.as_str().into());
        }
    }
    let code = call.show(&page.raw, |style| {
        let mut words = match &unread {
            Some(_) if page.typed.items.is_empty() => String::new(),
            _ => render_in(&page.typed, zone, style),
        };
        for (name, why) in &of.cannot {
            let _ = writeln!(words, " No session starts on {}: {why}.", printable(name));
        }
        if let Some(unread) = &unread {
            let _ = writeln!(words, " {}", printable(unread));
        }
        words
    });
    if let Some(words) = of.unlisted.filter(|_| !call.parsed.json()) {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {words}");
    }
    code
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hive_core::clock::Draw;
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home as TestHome;
    use serde_json::json;

    use super::{OfHome, Unread, of_home, run, show};
    use crate::cli::code::Code;
    use crate::cli::look::fake::{self, Fake, account, limit, ran};
    use crate::cli::look::{Got, Look};
    use crate::cli::out::{Out, Style};
    use crate::cli::words::{Asked, Call, engine};
    use crate::daemon::ids::{kept, write_ids};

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

    /// The person learns that no session starts on their default profile before a launch is refused, and only where the
    /// list leaves it out.
    #[test]
    fn a_default_profile_that_no_account_names_is_said() {
        let home = TestHome::new("accounts-unlisted").expect("a home of the test");
        let hive = home.folder().join("hive");
        std::fs::create_dir_all(&hive).expect("the home");
        let ids = kept(&hive, || Ok(Draw::given(Timestamp::MIN, [7; RANDOM_BYTES]))).expect("ids");
        let person = home.folder().join("person");
        let list = |folder: &str| {
            format!(
                "[[account]]\nid = \"019af463-8f9b-7003-8203-040506070801\"\nname = \"studio\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"{folder}\"\n"
            )
        };
        let says = |text: Option<&str>, node| {
            let file = hive.join("accounts.toml");
            match text {
                Some(text) => std::fs::write(&file, text).expect("the accounts file"),
                None => assert!(!file.exists(), "no account is listed"),
            }
            of_home(&hive, node, Some(person.clone()), &[], &|| Ok(None))?.unlisted
        };
        assert_eq!(says(None, ids.node), None);
        let without = list("~/.claude-studio");
        let words = says(Some(&without), ids.node).expect("the default profile is missed");
        assert!(words.contains("no session starts on it"), "{words}");
        let other = "019af463-8f9b-7009-8203-040506070809".parse();
        assert_eq!(says(Some(&without), other.expect("an id")), None);
        // The lines that it gives are the ones that bring the profile in.
        let (_, lines) = words.split_once("\n\n").expect("the lines");
        assert_eq!(says(Some(&format!("{without}\n{lines}")), ids.node), None);
        assert_eq!(says(Some(&list("~/.claude")), ids.node), None);
    }

    /// The words stand behind the table and not in it, and as a value of their own in the page of `--json`. Where
    /// nothing is to be said both are what they were.
    #[test]
    fn the_words_of_the_default_profile_stand_apart_from_the_table_and_in_the_json() {
        let raw = fake::page(json!([account(910, Some("personal"), Some(1), json!([]))]));
        let zone = hive_tui::page::zone::Zone::utc();
        let with = |words: &[&str], of: &OfHome| {
            let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
                panic!("a command line of the accounts");
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let mut out = Out::new(&mut output, Style::PLAIN);
            let mut call = Call {
                home: Path::new("home"),
                parsed: &parsed,
                look: None,
                out: &mut out,
                errors: &mut errors,
                input: &mut std::io::empty(),
            };
            let page = Got {
                typed: serde_json::from_value(raw.clone()).expect("a page"),
                raw: raw.clone(),
            };
            assert_eq!(show(&mut call, page, of, &zone), Code::Done);
            let text = |bytes| String::from_utf8(bytes).expect("a text");
            (text(output), text(errors))
        };
        let shown = |words: &[&str], unlisted| {
            let of = OfHome {
                unlisted,
                ..OfHome::default()
            };
            with(words, &of)
        };
        let (table, nothing) = shown(&["accounts"], None);
        assert_eq!(nothing, "");
        let says = (table.clone(), "hive accounts: the words\n".to_owned());
        assert_eq!(shown(&["accounts"], Some("the words")), says);

        let json = |says| {
            let (output, errors) = shown(&["accounts", "--json"], says);
            assert_eq!(errors, "");
            serde_json::from_str::<serde_json::Value>(&output).expect("one value")
        };
        assert_eq!(json(None), raw);
        let mut told = raw.clone();
        told["unlisted_default_profile"] = json!("the words");
        assert_eq!(json(Some("the words")), told);

        // An account on which no session can start is named behind the table with the reason, and in a value of its own.
        // The daemon lists accounts here, so the table shows a list that loaded before.
        let of = OfHome {
            without: vec!["personal".to_owned()],
            cannot: vec![("personal".to_owned(), "it has none".to_owned())],
            unread: Some(Unread::File("accounts.toml".to_owned())),
            ..OfHome::default()
        };
        let (output, errors) = with(&["accounts"], &of);
        let now = "The accounts file accounts.toml does not load now. The table shows the list that loaded last, and Hive goes on by that one. The command hive check says what is wrong with the file.";
        let line = format!(" No session starts on personal: it has none.\n {now}\n");
        assert_eq!((output, errors.as_str()), (format!("{table}{line}"), ""));
        let (output, _) = with(&["accounts", "--json"], &of);
        let mut told = raw.clone();
        told["without_a_profile"] = json!(["personal"]);
        told["no_session_on"] = json!([{"account": "personal", "why": "it has none"}]);
        told["unread_accounts_file"] = json!(now);
        let read: serde_json::Value = serde_json::from_str(&output).expect("one value");
        assert_eq!(read, told);
    }

    /// Each reason for which a launch passes an account over is said, and where nobody knows which accounts are listed that
    /// is said in the place of no account.
    #[test]
    fn each_account_on_which_no_session_can_start_is_named_with_why() {
        let home = TestHome::new("accounts-cannot").expect("a home of the test");
        let hive = home.folder().join("hive");
        std::fs::create_dir_all(&hive).expect("the home");
        let drawn = || Ok(Draw::given(Timestamp::MIN, [7; RANDOM_BYTES]));
        let mut ids = kept(&hive, drawn).expect("ids");
        ids.node = fake::NODE.parse().expect("the node of the daemon");
        write_ids(&hive, &ids).expect("the ids of the home");
        let person = home.folder().join("person");
        std::fs::create_dir_all(person.join(".claude")).expect("a profile");
        let one = |n: u8, name: &str, kind: &str, harness: &str, folder: &str| {
            format!(
                "[[account]]\nid = \"019af463-8f9b-7003-8203-0405060708{n:02}\"\nname = \"{name}\"\nprovider = \"anthropic\"\nkind = \"{kind}\"\n\n  [[account.profile]]\n  harness = \"{harness}\"\n  config_dir = \"~/{folder}\"\n\n"
            )
        };
        let list = one(1, "bare", "subscription", "claude-code", ".claude")
            + &one(2, "gone", "subscription", "claude-code", ".claude-gone")
            + &one(4, "other", "subscription", "codex", ".codex");
        let file = hive.join("accounts.toml");
        let of = || {
            let of = of_home(&hive, ids.node, Some(person.clone()), &[], &|| Ok(None));
            of.expect("the home of the node")
        };
        std::fs::write(&file, list).expect("the accounts file");
        let said = of().cannot;
        assert!(of().unread.is_none());
        assert_eq!(of().without, ["other"]);
        let whys = [
            ("bare", "run hive setup claude"),
            ("gone", ".claude-gone, which is not there"),
            ("other", "no profile of Claude Code"),
        ];
        assert_eq!(said.len(), whys.len());
        for ((name, why), (named, says)) in said.iter().zip(whys) {
            assert!(name == named && why.contains(says), "{named}: {says}");
        }

        // The whole command reads its own home.
        let whole = || {
            let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &["accounts"])
            else {
                panic!("a command line of the accounts");
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let fake = daemon();
            let look = Look::open(&fake, None).unwrap_or_else(|_| panic!("the daemon answers"));
            let mut out = Out::new(&mut output, Style::PLAIN);
            let mut call = Call {
                home: &hive,
                parsed: &parsed,
                look: Some(&look),
                out: &mut out,
                errors: &mut errors,
                input: &mut std::io::empty(),
            };
            assert_eq!(run(&mut call), Code::Done);
            String::from_utf8(output).expect("a text")
        };
        let says = " No session starts on other: it has no profile of Claude Code on this node.\n";
        assert!(whole().contains(says), "{}", whole());

        let nobody = json!([]);
        let shown = |of: &OfHome, words: &[&str], views: &serde_json::Value| {
            let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
                panic!("a command line of the accounts");
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let mut out = Out::new(&mut output, Style::PLAIN);
            let mut call = Call {
                home: Path::new("home"),
                parsed: &parsed,
                look: None,
                out: &mut out,
                errors: &mut errors,
                input: &mut std::io::empty(),
            };
            let raw = fake::page(views.clone());
            let page = Got {
                typed: serde_json::from_value(raw.clone()).expect("a page"),
                raw,
            };
            let zone = hive_tui::page::zone::Zone::utc();
            assert_eq!(show(&mut call, page, of, &zone), Code::Done);
            String::from_utf8(output).expect("a text")
        };
        let empty = shown(&OfHome::default(), &["accounts"], &nobody);
        assert_eq!(empty, " No account.\n");
        // A login that no file lists is no list, and its row stands all the same.
        let bare = json!([account(912, None, None, json!([]))]);
        let table = shown(&OfHome::default(), &["accounts"], &bare);
        let says = |why: &str| {
            let of = of();
            let text = shown(&of, &["accounts"], &nobody);
            assert!(text.contains(why) && !text.contains("No account"), "{text}");
            let line = text.clone();
            assert!(
                !line.contains("launch this again"),
                "nobody launched: {line}"
            );
            let text = shown(&of, &["accounts"], &bare);
            assert_eq!(text, format!("{table}{line}"));
            let json = shown(&of, &["accounts", "--json"], &nobody);
            let json: serde_json::Value = serde_json::from_str(&json).expect("one value");
            let value = json["unread_accounts_file"].as_str();
            assert!(value.is_some_and(|words| words.contains(why)), "{json}");
        };
        std::fs::write(&file, "nonsense = = 1\n").expect("the accounts file");
        says("accounts.toml does not load, so nobody knows");
        std::fs::remove_file(&file).expect("the file goes");
        std::fs::create_dir(&file).expect("a folder in its place");
        says("A folder stands in the place");
    }

    /// A refused launch sends the person to this table for the order, so a skip stands there with its end.
    #[test]
    fn an_account_that_the_person_skips_is_named_with_the_end_of_the_skip() {
        let of = |n, name, until: serde_json::Value| {
            let mut one = account(n, Some(name), Some(1), json!([]));
            one["state"] = json!({"kind": "skipped", "until": until});
            one
        };
        let page = fake::page(json!([
            of(910, "personal", serde_json::Value::Null),
            of(911, "second", json!("2026-12-08T10:00:00.000Z")),
            account(913, Some("third"), Some(3), json!([])),
        ]));
        let (code, output, errors) = ran(&Fake::new().with("/v1/accounts", page), &["accounts"]);
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        let (_, behind) = output.split_once(" personal is").expect("the lines");
        let says = " skipped until you take it back.\n second is skipped until Tue 8 Dec  10:00.\n";
        assert_eq!(behind, says, "{output}");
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
