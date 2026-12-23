//! The command against the mock server of the test kit, whose conversations hold every kind of item,
//! and the follower frame by frame.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::transcripts::{
    TranscriptAppended, TranscriptCaughtUp, TranscriptFrame, TranscriptReset, TranscriptUnread,
    UnreadWhy,
};
use hive_api::contract::views::{AgentPage, SessionPage};
use hive_core::id::AgentId;
use hive_core::spine::Hosting;
use hive_testkit::mock_api::{self, MockApi};
use hive_testkit::runner::home::Home;
use serde_json::Value as Json;

use super::follow::{BACK, Do, GONE, Line, Step};
use super::*;
use crate::cli::answer::show::{MARK, ON, columns_of};
use crate::cli::answer::terminal::Size;
use crate::cli::events::follow::Ended;
use crate::cli::look::fake::{self, Fake};
use crate::cli::out::Style;
use crate::cli::tui::stream::Stream;
use crate::cli::words::{Asked, engine};

/// The most that a test waits for what it waits for: far past what it takes.
const WITHIN: Duration = Duration::from_secs(60);

/// A terminal of so many columns, or one that does not say.
struct Wide(Option<usize>);

impl Terminal for Wide {
    fn answers(&self) -> bool {
        false
    }

    fn shows(&self) -> bool {
        self.0.is_some()
    }

    fn size(&self) -> Option<Size> {
        self.0.map(|columns| Size { columns, rows: 24 })
    }

    fn drop_typed(&self) -> io::Result<()> {
        Ok(())
    }
}

/// The mock server in `home` with conversations of `lines` lines.
pub(super) fn mock(home: &Path, lines: u32) -> MockApi {
    mock_of(home, lines, None)
}

/// [`mock`] over the golden log of a name in the place of the seed.
fn mock_of(home: &Path, lines: u32, log: Option<&str>) -> MockApi {
    let mut options = mock_api::Options::new(
        mock_api::logs().join("seed"),
        home.to_path_buf(),
        mock_api::draw(),
    );
    options.request = Duration::from_secs(5);
    options.transcripts = Some(lines);
    if let Some(log) = log {
        options.log = hive_testkit::golden::logs().join(log);
    }
    MockApi::start(options).unwrap_or_else(|why| panic!("the mock server starts: {why}"))
}

/// The newest session of the server of `home`.
pub(super) fn session(home: &Path) -> SessionId {
    let client = Client::find(home).expect("the server is found");
    let look = Look::open(&client, None).expect("the installation reads");
    let page: SessionPage = look
        .get("sessions.list", "/v1/sessions", &[])
        .expect("the sessions read")
        .typed;
    page.items.first().expect("a session").session.id
}

/// A session with an in-session worker of its agent, and that worker.
fn worker(home: &Path) -> (SessionId, AgentId) {
    let client = Client::find(home).expect("the server is found");
    let look = Look::open(&client, None).expect("the installation reads");
    let all = [("limit", "1000".to_owned())];
    let sessions: SessionPage = look
        .get("sessions.list", "/v1/sessions", &all)
        .expect("the sessions read")
        .typed;
    let agents: AgentPage = look
        .get("agents.list", "/v1/agents", &all)
        .expect("the agents read")
        .typed;
    agents
        .items
        .iter()
        .filter(|view| view.agent.hosting == Hosting::InSession)
        .find_map(|view| {
            let host = view.agent.parent?;
            let session = sessions
                .items
                .iter()
                .find(|view| view.session.agent == host)?;
            Some((session.session.id, view.agent.id))
        })
        .expect("the log holds an in-session worker")
}

/// The command line `words` against `api`, at a terminal of `columns`: its code, and what it wrote on
/// its standard output and its standard error.
fn ran(api: &dyn Api, words: &[&str], columns: Option<usize>) -> (Code, String, String) {
    ran_with(api, words, columns, &|_| {
        panic!("a command that does not follow waits for nothing")
    })
}

/// [`ran`], with `pause` in the place of each wait.
fn ran_with(
    api: &dyn Api,
    words: &[&str],
    columns: Option<usize>,
    pause: &dyn Fn(Duration),
) -> (Code, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, words) else {
        panic!("hive {} is a command line", words.join(" "));
    };
    let code = {
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut call = Call {
            home: Path::new("home"),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut io::empty(),
        };
        act(&mut call, api, &Wide(columns), pause)
    };
    (
        code,
        String::from_utf8(output).expect("the output is text"),
        String::from_utf8(errors).expect("the errors are text"),
    )
}

/// [`ran`] against the server of `home`, on its newest session.
fn shown_in(home: &Path, words: &[&str], columns: Option<usize>) -> (Code, String, String) {
    let client = Client::find(home).expect("the server is found");
    let session = session(home).to_string();
    let words: Vec<&str> = ["transcript", session.as_str()]
        .into_iter()
        .chain(words.iter().copied())
        .collect();
    ran(&client, &words, columns)
}

#[test]
fn the_end_of_a_conversation_says_who_said_what() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 17);
    let (code, text, errors) = shown_in(home.folder(), &[], None);
    assert_eq!((code, errors.as_str()), (Code::Done, ""));
    // The words name the file that they are of.
    let shop = text.find("shop-").and_then(|at| text.get(at..at + 11));
    let shop = shop.expect("a shop");
    let log = "| one line of a long log\n".repeat(8);
    let want = format!(
        r#"(1 record of the harness's own is not shown.)
2026-12-06T09:00:07Z  person
| Round 1: count the invoices of {shop} and say which one is late.
2026-12-06T09:00:21Z  agent, a thought
| The invoices lie in one folder. I list it first and then read the late one.
2026-12-06T09:00:28Z  agent
| I look at the folder of the invoices of {shop}.
2026-12-06T09:00:28Z  agent, call 1 of a tool
| Bash {{"command":"ls invoices","description":"List the invoices"}}
2026-12-06T09:00:35Z  tool, the result of call 1
| invoice-001.txt
| invoice-002.txt
| invoice-003.txt
2026-12-06T09:00:42Z  agent, call 2 of a tool
| Bash {{"command":"report --password vault:client/reports-db"}}
(1 value of the vault stands as its handle.)
2026-12-06T09:00:49Z  tool, the result of call 2, which failed
| report: no such command
|     at line 1
2026-12-06T09:00:56Z  person, an image that is not shown: PNG of 48213 bytes
2026-12-06T09:00:56Z  somebody that the line does not name
| This is what the shop shows.
2026-12-06T09:01:03Z  agent, a thought whose words the harness does not keep
2026-12-06T09:01:03Z  agent
| The page holds <script>alert("no")</script> and <b>bold</b>, and the log \u{{1b
: }}[31mred\u{{1b}}[0m and \u{{1b}}]0;a title\u{{7}}.
| 
| # No heading
| [no link](https://example.invalid/)
2026-12-06T09:01:10Z  harness, shortened the context as it filled
2026-12-06T09:01:17Z  harness, the summary that the session goes on with after its context was shortened
| The invoices of {shop} are counted: three, of which one is late.
2026-12-06T09:01:24Z  harness
| A note that the harness adds for the agent.
2026-12-06T09:01:31Z  something of a form that the daemon does not know, 913 bytes, of the type
| later-record
2026-12-06T09:01:38Z  tool, the result of a call that the line does not name, which was interrupted
{log}(Only the start is shown, of 67827 bytes: --json gives more of it.)
(The daemon gives the first 65536 of its 67827 bytes.)
2026-12-06T09:01:45Z  agent
| Invoice 002 of {shop} is late. Its name reads \u{{202e}}txt.eci\u{{202c}}ovni
: , with a \u{{200b}}hidden mark.
2026-12-06T09:01:45Z  something of a form that the daemon does not know, 214 bytes, of the type
| later-block
at a time not stated  a line that is no JSON, 57 bytes
at a time not stated  a line that is longer than the daemon reads, 70000000 bytes
"#
    );
    assert_eq!(text, want);
}

#[test]
fn nothing_of_a_conversation_begins_a_line_or_moves_the_terminal_at_any_width() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 34);
    for columns in [None, Some(12), Some(40), Some(200)] {
        let (code, text, _) = shown_in(home.folder(), &[], columns);
        assert_eq!(code, Code::Done);
        assert!(
            !text
                .chars()
                .any(|one| one != '\n' && crate::cli::out::text::moves(one)),
            "a character that moves a terminal, at {columns:?}"
        );
        let room = columns.map_or(80, |columns| columns - 1).min(80);
        for line in text.lines() {
            if line.starts_with(MARK) || line.starts_with(ON) {
                assert!(columns_of(line) <= room, "{line:?} at {columns:?}");
                continue;
            }
            // What stands behind no mark is Hive's, and holds no word of the conversation.
            assert!(
                ["2026-12-06T", "at a time not stated  ", "("]
                    .iter()
                    .any(|start| line.starts_with(start)),
                "{line:?} at {columns:?}"
            );
            for word in [
                "Bash", "invoice", "later-", "shop-", "script", "vault:", "call_",
            ] {
                assert!(!line.contains(word), "{line:?} at {columns:?}");
            }
        }
    }
}

#[test]
fn json_gives_each_item_whole_on_a_line_and_nothing_else() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 28);
    let (code, text, errors) = shown_in(home.folder(), &["--json", "--limit", "18"], None);
    assert_eq!(code, Code::Done);
    let items: Vec<TranscriptItem> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("each line is an item"))
        .collect();
    assert_eq!(items.len(), 18);
    let log = items
        .iter()
        .find_map(|item| match &item.content {
            hive_api::contract::transcripts::ItemContent::Result { text, .. } if text.cut => {
                Some(text)
            }
            _ => None,
        })
        .expect("the long result");
    assert_eq!(log.text.len(), 65_536, "a long result is whole as it came");
    assert_eq!(
        errors,
        format!(
            "hive transcript: {}\nhive transcript: 1 record of the harness's own is not shown.\n",
            older()
        )
    );
}

#[test]
fn as_many_items_are_shown_as_were_asked_for_over_the_pages_of_the_daemon() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 700);
    for (limit, older_too) in [(1, true), (200, true), (450, true), (1000, false)] {
        let (code, text, errors) = shown_in(
            home.folder(),
            &["--json", "--limit", &limit.to_string()],
            None,
        );
        assert_eq!(code, Code::Done, "{errors}");
        let shown: Vec<String> = text
            .lines()
            .map(|line| {
                let item: Json = serde_json::from_str(line).expect("an item");
                item["id"].as_str().expect("its id").to_owned()
            })
            .collect();
        let whole = ids(1, 700);
        if older_too {
            assert!(
                shown.len() == limit || shown.len() == limit + 1,
                "{} items for {limit}: a page of the mock holds whole lines",
                shown.len()
            );
        } else {
            assert_eq!(shown.len(), whole.len());
        }
        assert_eq!(
            shown,
            whole[whole.len() - shown.len()..],
            "the last ones, in the order of the file, each once"
        );
        assert_eq!(errors.contains("Older lines"), older_too, "{errors}");
    }
}

#[test]
fn the_conversation_of_a_worker_is_its_own() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock_of(home.folder(), 1, Some("permission"));
    let (session, agent) = worker(home.folder());
    let (session, agent) = (session.to_string(), agent.to_string());
    let client = Client::find(home.folder()).expect("the server is found");
    let (code, text, _) = ran(&client, &["transcript", &session, "--agent", &agent], None);
    assert_eq!(code, Code::Done);
    assert!(
        text.starts_with("2026-12-06T09:00:07Z  the agent that started this worker\n"),
        "{text}"
    );
    let stranger = "019af463-8f9b-7fff-8203-040506070809";
    let (code, text, errors) = ran(
        &client,
        &["transcript", &session, "--agent", stranger],
        None,
    );
    assert_eq!((code, text.as_str()), (Code::NotThere, ""), "{errors}");
}

#[test]
fn a_conversation_that_cannot_be_read_says_why_and_is_taken_for_no_empty_one() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 14);
    mock.unread(Some(UnreadWhy::NoneListed));
    let says = "No transcript of this session lies under a folder that you listed. List its folder with hive import transcripts <dir>.";
    assert_eq!(
        shown_in(home.folder(), &[], None),
        (Code::NotThere, format!("({says})\n"), String::new())
    );
    assert_eq!(
        shown_in(home.folder(), &["--json"], None),
        (
            Code::NotThere,
            String::new(),
            format!("hive transcript: {says}\n")
        )
    );
    mock.unread(None);
    mock.cut(0);
    let (code, text, _) = shown_in(home.folder(), &[], None);
    assert_eq!(
        (code, text.as_str()),
        (Code::Done, format!("({EMPTY})\n").as_str()),
        "an empty conversation is one"
    );
}

/// An installation of the fake that serves conversations.
fn served() -> Fake {
    Fake::new().with("/v1/installation", fake::installation("UTC"))
}

const SESSION: &str = "019af463-8f9b-7004-8203-040506070809";

/// The id of the session `n` of these tests: they differ at both ends.
fn id_of(n: u16) -> String {
    format!(
        "{n:08x}-8f9b-7000-8203-0405{:08x}",
        0xa000_0000 + u32::from(n)
    )
}

/// A daemon that holds the sessions `(n, run, state)`, the newest first, and refuses each conversation.
/// The harness calls the session `n` `harness-n`.
fn holding(sessions: &[(u16, u16, &str)]) -> Fake {
    let items = sessions.iter().map(|(n, run, state)| {
        let mut view = fake::session(*n, (*run, 700 + *n), state, None, None);
        view["session"]["id"] = Json::from(id_of(*n));
        view["session"]["harness_id"] = Json::from(format!("harness-{n}"));
        view
    });
    served()
        .with("/v1/runs", fake::page(Json::from(Vec::<Json>::new())))
        .with("/v1/sessions", fake::page(items.collect()))
        .refusing("/v1/transcripts", 404, "not_found")
}

/// The conversation that `hive transcript <word>` asks `api` for.
fn asked_for(api: &Fake, word: &str) -> Option<String> {
    let before = api.asked().len();
    let (code, text, errors) = ran(api, &["transcript", word], None);
    assert_eq!((code, text.as_str()), (Code::NotThere, ""), "{errors}");
    api.asked()[before..]
        .iter()
        .find_map(|target| target.strip_prefix("/v1/transcripts/"))
        .map(|rest| rest.split('?').next().unwrap_or(rest).to_owned())
}

#[test]
fn a_session_is_named_by_what_the_surfaces_show_of_it() {
    let api = holding(&[(3, 11, "running"), (2, 12, "idle"), (1, 13, "ended")]).with(
        "/v1/runs?name=session-of-two&",
        fake::page(Json::from(vec![run(12)])),
    );
    let second = id_of(2);
    for word in [
        second.as_str(),
        &second[28..],
        &second[20..],
        &second[..8],
        &second[..23],
        &second[28..].to_ascii_uppercase(),
        "session-of-two",
        "harness-2",
    ] {
        assert_eq!(
            asked_for(&api, word).as_deref(),
            Some(second.as_str()),
            "{word}"
        );
    }
    // One that is named whole is asked for as it is, and no list is.
    let api = holding(&[]);
    assert_eq!(asked_for(&api, &second), Some(second));
    assert!(
        api.asked()
            .iter()
            .all(|target| !target.starts_with("/v1/sessions") && !target.starts_with("/v1/runs"))
    );
}

/// A run `n`, as a list of runs gives it.
fn run(n: u16) -> Json {
    fake::run_view(n, "session-of-two", "shop", 5, (0, 0), 1, 0, None)
}

#[test]
fn a_word_that_names_no_session_is_said_in_one_line_about_that_word() {
    let api = holding(&[(3, 11, "running"), (2, 12, "idle")]);
    let second = id_of(2);
    for word in [
        "",
        &second[29..],
        &second[..7],
        "8f9b-7000-8203",
        "session-of-two",
        "harness",
        "a word\u{1b}[2J",
    ] {
        let (code, text, errors) = ran(&api, &["transcript", word], None);
        assert_eq!(
            (code, text.as_str()),
            (Code::NotThere, ""),
            "{word:?}: {errors}"
        );
        assert_eq!(
            errors,
            format!(
                "hive transcript: No session is \"{}\". It takes the id of a session, its last 8 characters or more, or the name of its run, as hive sessions lists it.\n",
                printable(word)
            )
        );
    }
    assert!(
        api.asked()
            .iter()
            .all(|target| !target.starts_with("/v1/transcripts"))
    );
    // A word that no run can have as its name names none, and any other refusal is the daemon's.
    let refused = |error: &str, status: u16| {
        holding(&[(3, 11, "running")]).refusing("/v1/runs", status, error)
    };
    let (code, _, errors) = ran(&refused("bad_parameter", 400), &["transcript", "a b"], None);
    assert_eq!(code, Code::NotThere, "{errors}");
    let (code, _, errors) = ran(&refused("internal", 500), &["transcript", "a b"], None);
    assert_eq!(code, Code::Failed, "{errors}");
    assert!(errors.contains("500 internal"), "{errors}");
}

#[test]
fn a_word_that_fits_several_sessions_lists_them_and_takes_none() {
    let api = holding(&[(3, 12, "running"), (2, 12, "ended"), (1, 13, "ended")]).with(
        "/v1/runs?name=session-of-two&",
        fake::page(Json::from(vec![run(12)])),
    );
    let (code, text, errors) = ran(&api, &["transcript", "session-of-two"], None);
    assert_eq!((code, text.as_str()), (Code::Words, ""), "{errors}");
    let lines: Vec<&str> = errors.lines().collect();
    assert_eq!(
        lines[0],
        "hive transcript: \"session-of-two\" fits 2 sessions, and none is taken. Name one by its id:"
    );
    assert_eq!(lines.len(), 3, "{errors}");
    for (line, n, state) in [(lines[1], 3, "running"), (lines[2], 2, "ended")] {
        assert!(
            line.starts_with(&format!("  {}  g1, {state} since 20", id_of(n))),
            "{line}"
        );
    }
    assert!(
        api.asked()
            .iter()
            .all(|target| !target.starts_with("/v1/transcripts"))
    );
    let many: Vec<_> = (0..25).map(|n| (n, 12, "ended")).collect();
    let api = holding(&many).with(
        "/v1/runs?name=session-of-two&",
        fake::page(Json::from(vec![run(12)])),
    );
    let (_, _, errors) = ran(&api, &["transcript", "session-of-two"], None);
    assert_eq!(errors.lines().count(), 22, "{errors}");
    assert!(errors.ends_with("\n  and 5 more.\n"), "{errors}");
}

/// A home may hold more sessions than a page, and one that fits on a later page fits as well.
#[test]
fn every_page_of_the_sessions_is_looked_through() {
    let first = |n: u16| {
        let mut view = fake::session(n, (12, 700), "ended", None, None);
        view["session"]["id"] = Json::from(id_of(n));
        view
    };
    let mut page = fake::page(Json::from(vec![first(3)]));
    page["next"] = Json::from("page-2");
    let api = holding(&[(2, 12, "ended")])
        .with("/v1/sessions?limit=1000", page)
        .with(
            "/v1/sessions?limit=1000&next=page-2",
            fake::page(Json::from(vec![first(2)])),
        );
    for n in [3, 2] {
        assert_eq!(asked_for(&api, &id_of(n)[28..]), Some(id_of(n)));
    }
}

/// The same conversation by the whole id and by a part of it, from a server. The ids of the golden
/// log end alike, so the part is the start.
#[test]
fn a_conversation_is_shown_by_a_part_of_its_id_as_by_the_whole() {
    let home = Home::new("transcript").expect("a home");
    let _server = mock(home.folder(), 5);
    let client = Client::find(home.folder()).expect("the server is found");
    let whole = session(home.folder()).to_string();
    let by_id = ran(&client, &["transcript", &whole], None);
    assert_eq!(by_id.0, Code::Done, "{}", by_id.2);
    assert_eq!(ran(&client, &["transcript", &whole[..8]], None), by_id);
}

#[test]
fn a_refusal_is_printed_as_the_daemon_says_it() {
    let refusing = served().refusing("/v1/transcripts", 403, "origin_refused");
    for words in [
        &["transcript", SESSION][..],
        &["transcript", SESSION, "--follow"],
    ] {
        let (code, text, errors) = ran(&refusing, words, None);
        assert_eq!((code, text.as_str()), (Code::Failed, ""), "{errors}");
        assert!(
            errors.starts_with("hive transcript: The daemon refused with 403 origin_refused: "),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
    }
}

#[test]
fn a_file_that_is_locked_between_two_pages_is_not_taken_for_the_whole_conversation() {
    let page = |items: &[&str], older: Option<&str>, unread: Json| {
        let newer = unread.is_null().then_some("9.a");
        serde_json::json!({
            "at": "2026-12-06T10:00:00.000Z", "session": SESSION, "agent": null,
            "items": items.iter().map(|id| item(id)).collect::<Vec<_>>(),
            "passed": 0, "older": older, "held_back": null, "newer": newer,
            "unfinished": 0, "unread": unread,
        })
    };
    let locked = serde_json::json!({ "why": "locked", "says": "Locked." });
    let fake = served()
        .with("/v1/transcripts", page(&["8.0"], Some("8.a"), Json::Null))
        .with(
            &format!("/v1/transcripts/{SESSION}?limit=8"),
            page(&[], None, locked),
        );
    let note = "Older lines stand before these and could not be read: Locked.";
    let words = ["transcript", SESSION, "--limit", "9"];
    let (code, text, errors) = ran(&fake, &words, None);
    assert_eq!((code, errors.as_str()), (Code::Failed, ""));
    assert!(text.starts_with(&format!("({note})\n")), "{text}");
    assert!(text.lines().count() > 1, "what was read is printed: {text}");
    let (code, text, errors) = ran(&fake, &[&words[..], &["--json"]].concat(), None);
    assert_eq!((code, text.lines().count()), (Code::Failed, 1));
    assert_eq!(errors, format!("hive transcript: {note}\n"));
}

#[test]
fn a_daemon_that_serves_no_conversations_is_asked_for_none() {
    let mut installation = fake::installation("UTC");
    installation["serves"]
        .as_array_mut()
        .expect("what the installation serves")
        .retain(|name| name != "transcripts");
    let fake = Fake::new().with("/v1/installation", installation);
    let (code, text, errors) = ran(&fake, &["transcript", SESSION], None);
    assert_eq!(
        (code, text.as_str(), errors),
        (
            Code::Version,
            "",
            format!("hive transcript: {NOT_SERVED}\n")
        )
    );
    assert_eq!(fake.asked(), ["/v1/installation"]);
}

/// An output whose lines go to the test, and whose reader may go.
struct Pipe {
    lines: Sender<String>,
    closed: Arc<AtomicBool>,
    line: RefCell<Vec<u8>>,
}

impl Write for Pipe {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let line = self.line.get_mut();
        line.extend_from_slice(bytes);
        while let Some(end) = line.iter().position(|byte| *byte == b'\n') {
            let whole: Vec<u8> = line.drain(..=end).collect();
            let _ = self
                .lines
                .send(String::from_utf8_lossy(&whole[..end]).into_owned());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `hive transcript --follow` on a thread of its own, driven by the test.
struct Following {
    output: Receiver<String>,
    errors: Receiver<String>,
    closed: Arc<AtomicBool>,
    /// A message for each wait of the follower.
    waits: Receiver<()>,
    go: Sender<()>,
    ended: Receiver<Code>,
}

fn following(home: &Path, words: &[&str]) -> Following {
    let (lines, output) = mpsc::channel();
    let (said, errors) = mpsc::channel();
    let (waiting, waits) = mpsc::channel();
    let (go, goes) = mpsc::channel::<()>();
    let (done, ended) = mpsc::channel();
    let closed = Arc::new(AtomicBool::new(false));
    let (home, shut): (PathBuf, _) = (home.to_path_buf(), Arc::clone(&closed));
    let session = session(&home).to_string();
    let words: Vec<String> = ["transcript", &session, "--follow"]
        .iter()
        .chain(words)
        .map(|word| (*word).to_owned())
        .collect();
    std::thread::spawn(move || {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let Ok(Asked::Run(_, parsed)) = engine::read(crate::cli::COMMANDS, &words) else {
            panic!("a command line");
        };
        let mut pipe = Pipe {
            lines,
            closed: shut,
            line: RefCell::default(),
        };
        let mut errors = Pipe {
            lines: said,
            closed: Arc::default(),
            line: RefCell::default(),
        };
        let mut out = Out::new(&mut pipe, Style::PLAIN);
        let client = Client::find(&home).expect("the server is found");
        let mut call = Call {
            home: &home,
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut io::empty(),
        };
        let code = act(&mut call, &client, &Wide(None), &|_| {
            let _ = waiting.send(());
            let _ = goes.recv_timeout(WITHIN);
        });
        let _ = done.send(code);
    });
    Following {
        output,
        errors,
        closed,
        waits,
        go,
        ended,
    }
}

impl Following {
    /// The lines of the output until one that `last` holds of, that one among them.
    fn until(&self, last: impl Fn(&str) -> bool) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let Ok(line) = self.output.recv_timeout(WITHIN) else {
                panic!(
                    "the follower printed no such line: {lines:#?}, and said {:?}",
                    self.errors.try_iter().collect::<Vec<_>>()
                );
            };
            let found = last(&line);
            lines.push(line);
            if found {
                return lines;
            }
        }
    }

    /// The ids of the items printed as JSON until the item `id`.
    fn ids_until(&self, id: &str) -> Vec<String> {
        let id_of = |line: &str| {
            let item: Json = serde_json::from_str(line).expect("an item");
            item["id"].as_str().expect("its id").to_owned()
        };
        self.until(|line| id_of(line) == id)
            .iter()
            .map(|line| id_of(line))
            .collect()
    }

    fn said(&self) -> String {
        self.errors.recv_timeout(WITHIN).expect("a line is said")
    }
}

/// The ids of the items of the lines from `from` to `to` of a conversation of the mock.
fn ids(from: u32, to: u32) -> Vec<String> {
    (from..=to)
        .flat_map(|line| {
            let items = match (line - 1) % 17 {
                // A voice and a kind of later, records of the harness's own, and long texts.
                _ if line % 100 == 31 => 1,
                _ if (41..=80).contains(&(line % 100)) => 0,
                _ if (181..=200).contains(&(line % 1_000)) => 1,
                1 => 0,
                3 | 7 | 8 | 14 => 2,
                _ => 1,
            };
            (0..items).map(move |place| format!("{line}.{place}"))
        })
        .collect()
}

#[test]
fn follow_goes_on_through_a_restart_of_the_daemon_and_prints_each_item_once() {
    let home = Home::new("transcript").expect("a home");
    let first = mock(home.folder(), 14);
    let follows = following(home.folder(), &["--json"]);
    assert_eq!(follows.ids_until("14.0"), ids(1, 14), "the end first");
    first.append(3);
    assert_eq!(follows.ids_until("17.0"), ids(15, 17), "then what comes");
    drop(first);
    follows.waits.recv_timeout(WITHIN).expect("it waits");
    // Once more while no daemon runs, which is said once.
    follows.go.send(()).expect("it waits");
    follows.waits.recv_timeout(WITHIN).expect("it waits again");
    // The harness wrote on while no daemon ran.
    let second = mock(home.folder(), 22);
    follows.go.send(()).expect("it waits");
    assert_eq!(
        follows.ids_until("22.0"),
        ids(18, 22),
        "none missed, none twice"
    );
    second.append(1);
    assert_eq!(follows.ids_until("23.0"), ids(23, 23));
    let said: Vec<String> = follows.errors.try_iter().collect();
    let link: Vec<&String> = said.iter().filter(|line| line.contains("daemon")).collect();
    assert_eq!(
        link,
        [
            &format!("hive transcript: {GONE}"),
            &format!("hive transcript: {BACK}")
        ]
    );
    // The reader of the output went.
    follows.closed.store(true, Ordering::SeqCst);
    second.append(1);
    assert_eq!(follows.ended.recv_timeout(WITHIN).ok(), Some(Code::Done));
}

#[test]
fn follow_prints_the_end_anew_where_the_transcript_changed() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 12);
    let follows = following(home.folder(), &[]);
    follows.until(|line| line.starts_with("| A note that the harness"));
    mock.cut(1);
    let lines = follows.until(|line| line.starts_with("| Round 1"));
    assert_eq!(
        lines[0],
        format!(
            "({})",
            words::reset(hive_api::contract::transcripts::TranscriptResetReason::Cut)
        )
    );
    assert_eq!(
        lines.len(),
        3,
        "the reason, then the end as it stands: {lines:#?}"
    );
    // It goes on after that end, with no wait.
    mock.append(2);
    let lines = follows.until(|line| line.starts_with("| The invoices lie"));
    assert_eq!(
        lines,
        [
            "(1 record of the harness's own is not shown.)",
            "2026-12-06T09:00:21Z  agent, a thought",
            "| The invoices lie in one folder. I list it first and then read the late one."
        ]
    );
    mock.replace(3);
    let lines = follows.until(|line| line.starts_with("| The invoices lie"));
    assert!(
        lines[0].starts_with("(The transcript was written again"),
        "{lines:#?}"
    );
    assert!(
        follows.waits.try_recv().is_err(),
        "a reset is waited out by no pause"
    );
}

#[test]
fn follow_goes_on_by_itself_once_there_is_a_conversation() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 1);
    mock.unread(Some(UnreadWhy::NotLooked));
    let follows = following(home.folder(), &[]);
    let first = follows.until(|line| line.contains("has not looked"));
    assert_eq!(first.len(), 1);
    mock.unread(Some(UnreadWhy::Gone));
    let then = follows.until(|line| line.contains("removed"));
    assert_eq!(
        then.len(),
        1,
        "what was said once is not said again: {then:#?}"
    );
    mock.unread(None);
    let found = follows.until(|line| line.starts_with("| Round 1"));
    assert_eq!(
        found[0],
        "(The conversation can be read now. This is its end.)"
    );
    assert_eq!(found.len(), 3, "{found:#?}");
}

#[test]
fn follow_goes_on_after_what_it_printed_where_the_transcript_could_not_be_read_for_a_while() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 3);
    let follows = following(home.folder(), &[]);
    follows.until(|line| line.starts_with("| The invoices lie"));
    mock.unread(Some(UnreadWhy::Locked));
    let locked = follows.until(|line| line.contains("does not open this transcript"));
    assert_eq!(locked.len(), 1, "{locked:#?}");
    mock.append(3);
    mock.unread(None);
    let lines = follows.until(|line| line.contains(READABLE));
    assert!(lines[0].ends_with("Z  agent"), "{lines:#?}");
    assert!(
        !lines.iter().any(|line| line.contains("Round 1")),
        "nothing is printed twice: {lines:#?}"
    );
}

#[test]
fn follow_prints_an_item_again_that_changed_and_none_of_the_lines_before() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 12);
    let follows = following(home.folder(), &["--limit", "1"]);
    follows.until(|line| line.starts_with("| A note that the harness"));
    // The stream is open once a line comes on it.
    mock.append(1);
    follows.until(|line| line == "| later-record");
    mock.again(1);
    mock.again(13);
    let lines = follows.until(|line| line.starts_with("| This line reads otherwise"));
    assert_eq!(
        lines,
        [
            format!("({})", show::AGAIN),
            "2026-12-06T09:01:31Z  harness".to_owned(),
            "| This line reads otherwise by now: the key is vault:client/reports-db.".to_owned(),
        ]
    );
}

#[test]
fn lines_that_are_held_back_are_said_before_the_first_one() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 3);
    mock.hold_back(2);
    let (code, text, _) = shown_in(home.folder(), &[], None);
    assert_eq!(code, Code::Done);
    let first = text.lines().next().unwrap_or_default();
    assert!(first.starts_with("(Another account could write"), "{text}");
    assert!(!text.contains("Round 1"), "{text}");
}

#[test]
fn follow_says_what_the_log_knows_of_the_session_beside_the_conversation() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 1);
    let client = Client::find(home.folder()).expect("the server is found");
    let look = Look::open(&client, None).expect("the installation reads");
    let sessions: SessionPage = look
        .get("sessions.list", "/v1/sessions", &[])
        .expect("the sessions read")
        .typed;
    let ended = sessions
        .items
        .iter()
        .find(|view| view.state == SessionState::Ended)
        .expect("the seed holds a session that ended");
    let said = state_of(&look, ended.session.id).expect("a sentence");
    assert!(said.starts_with("The session ended at "), "{said}");
    if sessions.items[0].state == SessionState::Ended {
        let follows = following(home.folder(), &["--json"]);
        assert!(
            follows
                .said()
                .starts_with("hive transcript: The session ended at ")
        );
    }
}

fn cursor(text: &str) -> TranscriptCursor {
    text.parse().expect("a cursor")
}

fn item(id: &str) -> TranscriptItem {
    serde_json::from_value(serde_json::json!({
        "id": id, "at": null, "by": "agent", "request": null,
        "content": { "kind": "thinking", "text": null },
    }))
    .expect("an item")
}

/// What a frame of these items gives.
fn given(lines: Vec<(TranscriptItem, Stands)>, again: bool) -> Given {
    Given {
        lines: lines
            .into_iter()
            .map(|(item, stands)| Line { item, stands })
            .collect(),
        passed: 0,
        again,
    }
}

/// What a printer writes of `end` and then of what a frame gives.
fn printed(json: bool, end: &Piece, given: &Given) -> (String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    {
        let mut out = Out::new(&mut output, Style::PLAIN);
        let wide = Wide(None);
        let mut printer = Printer::new(json, &wide);
        let done = printer.end(end, &mut out, &mut errors);
        assert!(done.is_ok(), "the end is written");
        let done = printer.more(given, &mut out, &mut errors);
        assert!(done.is_ok(), "the lines are written");
    }
    let text = |bytes| String::from_utf8(bytes).expect("text");
    (text(output), text(errors))
}

#[test]
fn an_item_that_takes_the_place_of_one_above_says_so() {
    let end = Piece {
        items: vec![item("1.0")],
        ..Piece::default()
    };
    let more = given(
        vec![
            (item("0.9"), Stands::Before),
            (item("1.0"), Stands::Again),
            (item("1.1"), Stands::Among),
            (item("1.0"), Stands::Same),
        ],
        true,
    );
    let (text, _) = printed(false, &end, &more);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert_eq!(lines[3], format!("({})", show::AMONG));
    assert_eq!(lines[1], format!("({})", show::AGAIN));
    assert_eq!(lines[0], lines[2]);
    let (text, errors) = printed(true, &end, &more);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "the id says it in JSON: {text}");
    assert_eq!((lines[0], errors.as_str()), (lines[1], ""));
}

#[test]
fn lines_that_are_held_back_are_said_before_the_first() {
    let end = Piece {
        items: vec![item("1.0")],
        held_back: Some("The lines before are not listed.".to_owned()),
        ..Piece::default()
    };
    let (text, _) = printed(false, &end, &given(Vec::new(), false));
    assert!(
        text.starts_with(
            "(The lines before are not listed.)\nat a time not stated  agent, a thought"
        ),
        "{text}"
    );
    let (text, errors) = printed(true, &end, &given(Vec::new(), false));
    assert_eq!(text.lines().count(), 1, "{text}");
    assert_eq!(
        errors,
        "hive transcript: The lines before are not listed.\n"
    );
}

fn appended(at: &str, ids: &[&str]) -> Step {
    Step::Frame(TranscriptFrame::Appended(TranscriptAppended {
        cursor: cursor(at),
        items: ids.iter().map(|id| item(id)).collect(),
        passed: 0,
    }))
}

#[test]
fn an_item_that_changed_is_printed_again_and_every_frame_moves_the_place() {
    let mut follower = Follower::after(&Piece {
        items: vec![item("1.0"), item("2.0")],
        newer: Some(cursor("2.a")),
        ..Piece::default()
    });
    assert_eq!(follower.place(), Some(&cursor("2.a")));
    assert_eq!(
        follower.on(appended("3.a", &["2.0", "3.0"])),
        [Do::Print(given(
            vec![(item("2.0"), Stands::Same), (item("3.0"), Stands::Last)],
            false
        ))],
        "what stands printed as it is stays"
    );
    let mut changed = item("3.0");
    changed.by = hive_api::contract::transcripts::SaidBy::Harness;
    let again = Step::Frame(TranscriptFrame::Appended(TranscriptAppended {
        cursor: cursor("3.a"),
        items: vec![
            item("0.5"),
            item("0.6"),
            changed.clone(),
            item("3.1"),
            item("3.2"),
            item("1.0"),
        ],
        passed: 0,
    }));
    // The frame leads no further, so what was not printed has its place among what was, or before it.
    let want = given(
        vec![
            (item("0.5"), Stands::Before),
            (item("0.6"), Stands::Before),
            (changed, Stands::Again),
            (item("3.1"), Stands::Among),
            (item("3.2"), Stands::Among),
            (item("1.0"), Stands::Same),
        ],
        true,
    );
    assert_eq!(follower.on(again), [Do::Print(want)]);
    assert_eq!(follower.place(), Some(&cursor("3.a")));
    let caught_up = TranscriptFrame::CaughtUp(TranscriptCaughtUp {
        cursor: cursor("4.a"),
    });
    assert_eq!(follower.on(Step::Frame(caught_up)), []);
    assert_eq!(follower.place(), Some(&cursor("4.a")));
}

#[test]
fn a_file_that_came_between_the_page_and_the_stream_is_shown_from_its_end() {
    let mut follower = Follower::after(&Piece {
        unread: Some("Not yet.".to_owned()),
        ..Piece::default()
    });
    let caught_up = TranscriptFrame::CaughtUp(TranscriptCaughtUp {
        cursor: cursor("4.a"),
    });
    let done = follower.on(Step::Frame(caught_up));
    assert_eq!(done.last(), Some(&Do::Load), "{done:?}");
    assert!(follower.owes());
    assert_eq!(follower.place(), None, "nothing of it was printed");
}

#[test]
fn a_conversation_that_reads_again_goes_on_after_what_was_printed() {
    let mut follower = Follower::after(&Piece {
        newer: Some(cursor("2.a")),
        ..Piece::default()
    });
    let unread = TranscriptFrame::Unread(TranscriptUnread {
        why: UnreadWhy::Locked,
        says: "Locked.".to_owned(),
    });
    assert_eq!(
        follower.on(Step::Frame(unread)),
        [Do::Unread("Locked.".to_owned())]
    );
    let appended = TranscriptFrame::Appended(TranscriptAppended {
        cursor: cursor("3.a"),
        items: Vec::new(),
        passed: 1,
    });
    assert_eq!(
        follower.on(Step::Frame(appended)),
        [Do::Print(Given {
            passed: 1,
            ..given(Vec::new(), false)
        })],
        "what came meanwhile is printed, and nothing is loaded anew"
    );
    let caught_up = || {
        Step::Frame(TranscriptFrame::CaughtUp(TranscriptCaughtUp {
            cursor: cursor("3.a"),
        }))
    };
    assert_eq!(follower.on(caught_up()), [Do::Readable]);
    assert_eq!(follower.on(caught_up()), [], "it is said once");
    assert_eq!(follower.place(), Some(&cursor("3.a")));
}

#[test]
fn an_end_that_is_owed_stays_owed_while_the_daemon_is_gone() {
    let mut follower = Follower::after(&Piece {
        newer: Some(cursor("2.a")),
        ..Piece::default()
    });
    assert_eq!(follower.on(Step::Frame(TranscriptFrame::Retry)), []);
    let reset = TranscriptFrame::Reset(TranscriptReset {
        reason: hive_api::contract::transcripts::TranscriptResetReason::Replaced,
        cursor: cursor("9.b"),
    });
    assert_eq!(follower.on(Step::Frame(reset)).last(), Some(&Do::Load));
    assert_eq!(
        follower.on(Step::NotOpened(Fault::NoDaemon {
            home: PathBuf::new()
        })),
        [Do::Say(GONE.to_owned()), Do::Again]
    );
    assert!(
        follower.owes(),
        "the end is printed once the daemon is back"
    );
    let end = Piece {
        newer: Some(cursor("9.b")),
        ..Piece::default()
    };
    assert_eq!(follower.on(Step::Printed(end)), [Do::Say(BACK.to_owned())]);
    assert!(!follower.owes());
    assert_eq!(follower.place(), Some(&cursor("9.b")));
}

#[test]
fn a_stream_that_is_refused_at_the_start_ends_the_command_and_later_is_waited_out() {
    let start = || {
        Follower::after(&Piece {
            newer: Some(cursor("2.a")),
            ..Piece::default()
        })
    };
    let busy = || Step::Ended(Ended::Refused(503));
    let done = start().on(busy());
    assert_eq!(done.last(), Some(&Do::End(Code::Failed)));
    assert!(
        matches!(&done[..], [Do::Say(said), _] if said.contains("at most 16 conversations")),
        "{done:?}"
    );
    let mut follower = start();
    follower.on(Step::Frame(TranscriptFrame::Retry));
    let done = follower.on(busy());
    assert!(
        matches!(&done[..], [Do::Say(said), Do::Again] if said.contains("at most 16 conversations")),
        "{done:?}"
    );
    assert_eq!(follower.on(busy()), [Do::Again], "it is said once");
    assert_eq!(
        follower.on(Step::Ended(Ended::Refused(403))).last(),
        Some(&Do::End(Code::Failed)),
        "a refusal that would come again ends the command"
    );
}

#[test]
fn a_busy_daemon_is_asked_again_for_the_first_page_within_a_bound() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 17);
    let client = Client::find(home.folder()).expect("the server is found");
    let session = session(home.folder()).to_string();
    let (_, whole, _) = ran(&client, &["transcript", &session], None);
    let note = "hive transcript: The daemon is busy and is asked again, for 10 seconds at most.\n";
    for words in [
        &["transcript", &session][..],
        &["transcript", &session, "--follow"],
    ] {
        let after = |busy: u32| {
            mock.busy(busy);
            let waits = std::cell::Cell::new(0);
            let (code, text, errors) = ran_with(&client, words, None, &|_| {
                waits.set(waits.get() + 1);
                assert!(waits.get() <= BUSY_MOST, "it asks without a bound");
            });
            let errors = errors
                .strip_prefix(note)
                .expect("the wait is said")
                .to_owned();
            (code, waits.get(), text, errors)
        };
        let (_, waits, text, _) = after(BUSY_MOST);
        assert_eq!((waits, text.as_str()), (BUSY_MOST, whole.as_str()));
        let (code, waits, text, errors) = after(BUSY_MOST + 1);
        assert_eq!((code, waits), (Code::Failed, BUSY_MOST), "{errors}");
        assert_eq!(text, "");
        assert!(
            errors.starts_with("hive transcript: The daemon refused with 503 busy: "),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
    }
}

#[test]
fn a_follower_says_of_a_busy_daemon_that_it_is_busy_and_of_one_that_went_that_it_went() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 1);
    let wanted = Wanted {
        whose: Whose {
            session: session(home.folder()),
            agent: None,
        },
        limit: 50,
    };
    let busy = || {
        mock.busy(1);
        let read = follow::looked(home.folder(), |look| end_of(look, &wanted, &mut |_| false));
        let Err(fault) = read else {
            panic!("the page is refused");
        };
        (fault.sentence(), Step::NotOpened(fault))
    };
    let gone = || {
        Step::NotOpened(Fault::NoDaemon {
            home: PathBuf::new(),
        })
    };
    let mut follower = Follower::owing();
    let (says, step) = busy();
    assert!(says.contains("503 busy"), "{says}");
    assert_eq!(follower.on(step), [Do::Say(says.clone()), Do::Again]);
    assert_eq!(follower.on(busy().1), [Do::Again], "it is said once");
    assert_eq!(follower.on(gone()), [Do::Say(GONE.to_owned()), Do::Again]);
    assert_eq!(follower.on(gone()), [Do::Again]);
    assert_eq!(follower.on(busy().1), [Do::Say(says), Do::Again]);
    assert!(follower.owes(), "nothing was shown yet");
    let back = follower.on(Step::Printed(Piece::default()));
    assert_eq!(back, [Do::Say(BACK.to_owned())]);
}

#[test]
fn a_stream_that_is_refused_is_said_in_the_words_of_the_daemon() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 1);
    let wanted = |session: SessionId| Wanted {
        whose: Whose {
            session,
            agent: None,
        },
        limit: 50,
    };
    let stranger = wanted(
        "019af463-8f9b-7fff-8203-040506070809"
            .parse()
            .expect("an id"),
    );
    let step = follow::why(home.folder(), &stranger, Ended::Refused(404));
    assert!(
        matches!(&step, Step::NotOpened(fault) if fault.sentence().contains("404 not_found: ")),
        "the page is refused as the stream was"
    );
    let known = wanted(session(home.folder()));
    for (wanted, status) in [(&known, 404), (&stranger, 503)] {
        let step = follow::why(home.folder(), wanted, Ended::Refused(status));
        assert!(
            matches!(&step, Step::Ended(Ended::Refused(same)) if *same == status),
            "{status} stands as it came"
        );
    }
}

/// What a follower shows, kept. It leaves at the first stream that opens, unless it `stays`.
#[derive(Default)]
struct Heard {
    ends: Vec<Option<String>>,
    said: Vec<String>,
    stays: bool,
}

impl Shows for Heard {
    fn end(&mut self, end: &Piece) -> Result<(), Code> {
        self.ends.push(end.unread.clone());
        Ok(())
    }
    fn lines(&mut self, _: Given, _: Option<&TranscriptCursor>) -> Result<(), Code> {
        panic!("no stream is followed")
    }
    fn unread(&mut self, _: &str) -> Result<(), Code> {
        panic!("no stream is followed")
    }
    fn readable(&mut self) -> Result<(), Code> {
        panic!("no stream is followed")
    }
    fn changed(&mut self, _: TranscriptResetReason) -> Result<(), Code> {
        panic!("no stream is followed")
    }
    fn say(&mut self, said: &str) -> Result<(), Code> {
        self.said.push(said.to_owned());
        Ok(())
    }
    fn holds(&mut self, _: &Arc<Stream>) -> bool {
        self.stays
    }
}

/// Follows the conversation of `session` in `home` as `follower` stands, and gives what `heard` kept.
fn follows(
    home: &Home,
    session: SessionId,
    follower: Follower,
    mut heard: Heard,
    pause: &dyn Fn(),
) -> (Code, Heard) {
    let wanted = Wanted {
        whose: Whose {
            session,
            agent: None,
        },
        limit: 50,
    };
    let code = follow::follow(home.folder(), &wanted, follower, &mut heard, &|_| pause());
    (code, heard)
}

/// The stream gives its status alone, so the words are those of a page that is asked for them.
#[test]
fn a_follower_whose_stream_is_refused_ends_with_the_words_of_the_daemon() {
    let home = Home::new("transcript").expect("a home");
    let _mock = mock(home.folder(), 1);
    let stranger = "019af463-8f9b-7fff-8203-040506070809";
    let (code, heard) = follows(
        &home,
        stranger.parse().expect("an id"),
        Follower::after(&Piece::default()),
        Heard {
            stays: true,
            ..Heard::default()
        },
        &|| panic!("a session that the daemon does not know is not waited for"),
    );
    assert_eq!(code, Code::NotThere, "{:?}", heard.said);
    assert!(
        matches!(heard.said.as_slice(), [said] if said.contains("404 not_found: ")),
        "{:?}",
        heard.said
    );
    assert_eq!(heard.ends, []);
}

/// The page still gives nothing while the stream reads: each try would print the reason again.
#[test]
fn a_follower_shows_the_same_reason_of_a_page_once_over_all_its_tries() {
    let home = Home::new("transcript").expect("a home");
    let mock = mock(home.folder(), 1);
    let session = session(home.folder());
    let stuck = || {
        let caught_up = || {
            Step::Frame(TranscriptFrame::CaughtUp(TranscriptCaughtUp {
                cursor: cursor("4.a"),
            }))
        };
        let wanted = Wanted {
            whose: Whose {
                session,
                agent: None,
            },
            limit: 50,
        };
        let page = follow::looked(home.folder(), |look| end_of(look, &wanted, &mut |_| false));
        let page = page.expect("a page that says why");
        assert!(page.unread.is_some());
        let mut follower = Follower::after(&page);
        for step in [
            Step::Frame(TranscriptFrame::Retry),
            caught_up(),
            Step::Printed(page),
            Step::Frame(TranscriptFrame::Retry),
            caught_up(),
        ] {
            follower.on(step);
        }
        assert!(follower.owes());
        follower
    };
    for (now, shown) in [(UnreadWhy::Locked, 0), (UnreadWhy::Gone, 1)] {
        mock.unread(Some(UnreadWhy::Locked));
        let follower = stuck();
        mock.unread(Some(now));
        let waits = std::cell::Cell::new(0);
        let (code, heard) = follows(&home, session, follower, Heard::default(), &|| {
            waits.set(waits.get() + 1);
        });
        assert_eq!((code, waits.get()), (Code::Done, 1), "{now:?}");
        assert_eq!(heard.ends.len(), shown, "{now:?}: {:?}", heard.ends);
    }
}

#[test]
fn a_follower_that_nobody_looks_at_ends_while_no_daemon_runs() {
    /// Takes nothing, and is over after so many tries.
    struct Left(std::cell::Cell<u32>);
    impl Shows for Left {
        fn end(&mut self, _: &Piece) -> Result<(), Code> {
            Ok(())
        }
        fn lines(&mut self, _: Given, _: Option<&TranscriptCursor>) -> Result<(), Code> {
            Ok(())
        }
        fn unread(&mut self, _: &str) -> Result<(), Code> {
            Ok(())
        }
        fn readable(&mut self) -> Result<(), Code> {
            Ok(())
        }
        fn changed(&mut self, _: TranscriptResetReason) -> Result<(), Code> {
            Ok(())
        }
        fn say(&mut self, _: &str) -> Result<(), Code> {
            Ok(())
        }
        fn over(&self) -> bool {
            let left = self.0.get();
            self.0.set(left.saturating_sub(1));
            left == 0
        }
    }
    let home = Home::new("transcript").expect("a home");
    let wanted = Wanted {
        whose: Whose {
            session: SESSION.parse().expect("an id"),
            agent: None,
        },
        limit: 50,
    };
    let waits = std::cell::Cell::new(0);
    let code = follow::follow(
        home.folder(),
        &wanted,
        Follower::owing(),
        &mut Left(std::cell::Cell::new(3)),
        &|_| {
            waits.set(waits.get() + 1);
            assert!(waits.get() < 9, "it goes on though nobody looks");
        },
    );
    assert_eq!((code, waits.get()), (Code::Done, 3));
}

#[test]
fn a_follower_that_owes_the_end_waits_for_a_daemon_and_shows_it_first() {
    let mut follower = Follower::owing();
    assert!(follower.owes());
    let gone = || {
        Step::NotOpened(Fault::NoDaemon {
            home: PathBuf::new(),
        })
    };
    assert_eq!(follower.on(gone()), [Do::Say(GONE.to_owned()), Do::Again]);
    assert_eq!(follower.on(gone()), [Do::Again]);
    assert!(follower.owes(), "nothing was shown yet");
}

#[test]
fn a_page_that_gives_nothing_while_the_stream_reads_is_waited_out_and_said_once() {
    let unread = |says: &str| Piece {
        unread: Some(says.to_owned()),
        ..Piece::default()
    };
    let caught_up = || {
        Step::Frame(TranscriptFrame::CaughtUp(TranscriptCaughtUp {
            cursor: cursor("4.a"),
        }))
    };
    let mut follower = Follower::after(&unread("Locked."));
    follower.on(Step::Frame(TranscriptFrame::Retry));
    let first = [Do::Changed(TranscriptResetReason::Found), Do::Load];
    assert_eq!(follower.on(caught_up()), first);
    assert!(!follower.says_nothing_new(&unread("Locked.")));
    for _ in 0..3 {
        assert_eq!(
            follower.on(Step::Printed(unread("Locked."))),
            [Do::Again],
            "the daemon is not asked again at once"
        );
        follower.on(Step::Frame(TranscriptFrame::Retry));
        assert_eq!(follower.on(caught_up()), [Do::Load], "it is said once");
        assert!(follower.says_nothing_new(&unread("Locked.")));
        assert!(!follower.says_nothing_new(&unread("Gone.")));
    }
    let end = Piece {
        newer: Some(cursor("4.a")),
        ..Piece::default()
    };
    assert!(!follower.says_nothing_new(&end));
    assert_eq!(follower.on(Step::Printed(end)), []);
    follower.on(Step::Frame(TranscriptFrame::Retry));
    assert_eq!(follower.on(caught_up()), []);
}

#[test]
fn a_reason_is_said_once_until_another_comes() {
    let unread = |says: &str| {
        Step::Frame(TranscriptFrame::Unread(TranscriptUnread {
            why: UnreadWhy::Locked,
            says: says.to_owned(),
        }))
    };
    let mut follower = Follower::after(&Piece {
        unread: Some("Locked.".to_owned()),
        ..Piece::default()
    });
    assert_eq!(follower.on(unread("Locked.")), []);
    assert_eq!(
        follower.on(unread("Gone.")),
        [Do::Unread("Gone.".to_owned())]
    );
    assert_eq!(follower.on(unread("Gone.")), []);
}
