//! The form for a new session: the body of its call, that a paste launches nothing, that what was written stays
//! until a launch was taken, and what it says where it cannot launch.

use hive_api::contract::query::ProjectSet;
use serde_json::json;

use super::*;
use crate::actions::tests::{held_by_the_api, of_the_api};
use crate::cockpit::{Cockpit, Effect, Input};
use crate::draw::{Drawn, Screen as _, TextScreen};
use crate::load::{Stale, load};
use crate::page::sample::Table;
use crate::view::tests::page;

/// The form after its two reads, over the projects of the sample, with nothing written before.
fn form() -> Start {
    DRAFT.set(Draft::default());
    BESIDE.take();
    SENT.take();
    NAMED.take();
    opened()
}

fn opened() -> Start {
    let table = Table::new();
    let body = |target: &str| {
        let answer = table
            .answers
            .iter()
            .find(|(asked, _)| asked.starts_with(target));
        answer
            .expect("the sample has the answer")
            .1
            .to_string()
            .into_bytes()
    };
    let mut form = Start::new(None, &page(Vec::new(), Vec::new()));
    assert_eq!(form.reads().as_deref(), Some(PROJECTS));
    form.read(Ok(body("/v1/projects")));
    assert_eq!(form.reads().as_deref(), Some(INSTALLATION));
    form.read(Ok(body("/v1/installation")));
    assert_eq!(form.reads(), None);
    form
}

fn types(form: &mut Start, words: &str) {
    for letter in words.chars() {
        form.on_key(match letter {
            '\n' => Key::Ctrl('j'),
            ' ' => Key::Space,
            letter => Key::Char(letter),
        });
    }
}

fn sent(step: PanelStep) -> Value {
    let PanelStep::Send(ask) = step else {
        panic!("nothing is sent");
    };
    assert_eq!((ask.method, ask.target.as_str()), ("POST", "/v1/sessions"));
    serde_json::from_slice(&ask.body).expect("JSON")
}

fn shown(form: &Start) -> String {
    form.lines(70).join("\n")
}

#[test]
fn a_launch_names_the_project_and_the_brief_and_the_rest_only_where_it_was_given() {
    let mut form = form();
    for _ in 0..3 {
        form.on_key(Key::Enter);
    }
    types(&mut form, "Mend it.\nThen test.");
    assert!(matches!(form.on_key(Key::Enter), PanelStep::Settle));
    assert!(shown(&form).contains("asks you in the inbox"));
    let body = sent(form.on_key(Key::Enter));
    assert_eq!(body["brief"], "Mend it.\nThen test.");
    assert_eq!(body["project"], json!(form.draft.project));
    assert_eq!((&body["run"], &body["role"]), (&Value::Null, &Value::Null));
    assert!(body.get("workspace").is_none() && body.get("tier").is_none());
}

#[test]
fn a_folder_goes_as_its_workspace_on_the_node_and_a_tier_by_its_name() {
    let folder = "/work/shop";
    assert!(is_whole(folder) && is_whole("D:\\work") && !is_whole("work") && !is_whole("D:work"));
    let mut form = form();
    form.on_key(Key::Tab);
    types(&mut form, folder);
    form.on_key(Key::Tab);
    form.on_key(Key::Right);
    form.on_key(Key::Tab);
    types(&mut form, "Go");
    form.on_key(Key::Enter);
    let body = sent(form.on_key(Key::Enter));
    let node = form.node.expect("the installation names its node");
    let workspace = Folder::new(folder).expect("a folder").workspace(node);
    assert_eq!(
        (&body["workspace"], &body["tier"]),
        (&json!(workspace), &json!("deep"))
    );
}

#[test]
fn each_tier_is_shown_by_the_name_that_goes_out() {
    for (tier, name) in TIERS.iter().skip(1) {
        assert_eq!(json!(tier), json!(name));
    }
    assert_eq!(TIERS[0].0, None);
}

#[test]
fn letters_narrow_the_projects_and_the_arrows_go_through_them() {
    let mut form = form();
    let all = form.projects().len();
    assert!(all > 1);
    let first = form.draft.project;
    form.on_key(Key::Right);
    assert_ne!(form.draft.project, first);
    form.on_key(Key::Left);
    assert_eq!(form.draft.project, first);
    let last = form.projects().last().expect("a project").0.clone();
    types(&mut form, &last);
    assert_eq!(form.project(), Some(last.as_str()));
    assert!(form.projects().len() < all);
}

#[test]
fn a_paste_launches_nothing_as_text_and_as_keys() {
    let mut form = form();
    form.part = Part::Brief;
    assert!(form.on_paste("one\ntwo\n"));
    assert_eq!(form.draft.brief.as_str(), "one\ntwo\n");
    assert!(!form.asks);
    // As keys, all at once, whether the cockpit hands them on or passes them over since the form asks.
    for (paste, text) in [
        ("a\n\nb\n\tc\n", "a\n\nb\n\tc\n"),
        ("\n\tb", "x\n\tb"),
        ("\tb\n", "x\tb\n"),
    ] {
        let mut form = self::form();
        form.part = Part::Brief;
        let begins = !paste.starts_with('a');
        if begins {
            types(&mut form, "x");
        }
        let mut asked = false;
        for (at, letter) in (0..).zip(paste.chars()) {
            let read = "2030-01-04T10:00:00.000Z"
                .parse::<Timestamp>()
                .expect("a time");
            let after = hive_core::time::Duration::from_millis(5_000 + at).expect("a time");
            form.read_at(read.checked_add(after).expect("a time"));
            let key = match letter {
                '\n' => Key::Enter,
                '\t' => Key::Tab,
                letter => Key::Char(letter),
            };
            if asked {
                form.passed(key);
            } else {
                asked = matches!(form.on_key(key), PanelStep::Settle);
            }
        }
        assert_eq!(form.draft.brief.as_str(), text, "{paste:?}");
        assert!(!form.asks && form.part == Part::Brief);
    }
    // A person who corrects the brief too soon goes back to it, and an Enter too soon does nothing.
    let mut form = self::form();
    form.part = Part::Brief;
    types(&mut form, "a");
    assert!(matches!(form.on_key(Key::Enter), PanelStep::Settle));
    assert!(form.passed(Key::Enter) && form.asks);
    assert!(shown(&form).contains(question::says::TOO_SOON));
    form.passed(Key::Char('b'));
    assert_eq!(form.draft.brief.as_str(), "ab");
    assert!(!form.asks);
}

#[test]
fn what_was_written_stays_until_a_launch_was_taken() {
    let mut form = form();
    form.part = Part::Brief;
    types(&mut form, "Go");
    drop(form);
    let mut form = opened();
    assert!(shown(&form).contains("> Go"));
    form.part = Part::Brief;
    form.on_key(Key::Enter);
    sent(form.on_key(Key::Enter));
    assert!(shown(&form).contains(says::SENDING));
    let why = "The setting steer is off\u{1b}[2J.";
    let name = SENT.with_borrow(|sent| sent[0].what.clone());
    let refused = Err(Undone::Refused(422, why.to_owned()));
    assert_eq!(answered(&name, &refused), None);
    assert!(form.refused(422, why));
    let lines = shown(&form);
    assert!(
        lines.contains("Not launched. The setting steer is off\\u{1b}[2J."),
        "{lines}"
    );
    assert!(lines.contains("> Go"), "{lines}");
    assert_eq!(lines.matches("Not launched.").count(), 1);
    assert!(opened().draft.brief.as_str() == "Go");
}

/// On an installation on which nothing ran and that names no project, the key opens the form, which says what is
/// missing.
#[test]
fn the_form_opens_where_nothing_ran_yet_and_says_how_a_project_is_named() {
    DRAFT.take();
    let mut table = Table::new();
    for answer in table.answers.values_mut() {
        if answer["items"].is_array() {
            answer["items"] = json!([]);
        }
    }
    let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None).expect("it loads");
    let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
    let mut now = loaded.at;
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), now);
    let mut effects = after(&mut cockpit, &mut now, 1_000, Key::Char('n'));
    while let Some((number, target)) = route(&effects) {
        let body = table.answers[&target].to_string().into_bytes();
        effects = cockpit.on(Input::Read(number, Ok(body)), now);
    }
    let shown = flat(&screen(&cockpit));
    assert!(shown.contains("a new session of Claude Code"), "{shown}");
    assert!(shown.contains("projects/<name>/project.toml"), "{shown}");
}

#[test]
fn a_launch_that_is_refused_while_steer_is_off_says_how_it_is_turned_on() {
    let route = hive_api::contract::routes::ROUTES
        .iter()
        .find(|route| route.id == "sessions.launch");
    let off = hive_api::contract::launch::off(route.expect("the route"));
    let how = "stops no session. You turn it on with hive steer on, in a terminal.";
    let mut form = form();
    form.refused(422, &off.message);
    assert!(flat(&shown(&form)).contains(how), "{}", shown(&form));
    form.refused(422, "The project is sealed.");
    assert!(!shown(&form).contains("hive steer"), "{}", shown(&form));
}

#[test]
fn what_cannot_be_launched_says_why() {
    let mut form = form();
    form.part = Part::Brief;
    assert!(matches!(form.on_key(Key::Enter), PanelStep::Stay));
    assert!(shown(&form).contains(says::EMPTY));
    form.on_paste(&"x".repeat(PROMPT_MOST));
    form.on_key(Key::Enter);
    assert!(shown(&form).contains("longer than 15 KiB"));
    let mut form = self::form();
    form.part = Part::Folder;
    types(&mut form, "work");
    form.part = Part::Brief;
    types(&mut form, "Go");
    form.on_key(Key::Enter);
    assert!(shown(&form).contains("not a whole path"));
    let mut form = Start::new(None, &page(Vec::new(), Vec::new()));
    form.read(Err(Asked::Refused {
        status: 503,
        title: "busy".to_owned(),
    }));
    assert!(shown(&form).contains("The projects were not read"));
    form.part = Part::Brief;
    form.on_key(Key::Enter);
    assert!(shown(&form).contains(says::NO_PROJECT));
}

#[test]
fn no_line_is_wider_than_the_window_and_none_moves_the_terminal() {
    let mut form = form();
    for part in PARTS {
        form.part = part;
        form.on_paste("\u{1b}[2J\u{202e}\u{6f22} words that go on and on for longer than any line has room\nand on");
    }
    for asks in [false, true] {
        form.asks = asks;
        for width in [40, 70, 160] {
            for line in form.lines(width) {
                assert!(most_width_of(&line) <= width, "{width}: {line}");
                assert!(
                    !line
                        .chars()
                        .any(|letter| letter.is_control() || letter == '\u{202e}')
                );
            }
        }
    }
}

/// The cockpit over the sample with the form open and its two reads answered, and the time of its last key.
fn open_in_the_cockpit() -> (Cockpit, Timestamp) {
    DRAFT.set(Draft::default());
    let mut table = Table::new();
    let loaded = load(&mut table, &ProjectSet::default(), &Stale::all(), None).expect("it loads");
    let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
    let mut now = loaded.at;
    cockpit.on(Input::Loaded(Box::new(Ok(loaded))), now);
    let mut effects = after(&mut cockpit, &mut now, 1_000, Key::Char('n'));
    let mut read = Vec::new();
    while let Some((number, target)) = effects.iter().find_map(|effect| match effect {
        Effect::Read(number, target) => Some((*number, target.clone())),
        _ => None,
    }) {
        assert_eq!(held_by_the_api("GET", &target), Ok(()));
        let body = table.answers[&target].to_string().into_bytes();
        effects = cockpit.on(Input::Read(number, Ok(body)), now);
        read.push(target);
    }
    assert_eq!(read, ["/v1/projects", "/v1/installation"]);
    (cockpit, now)
}

/// A key this long after the last, before the next frame.
fn after(cockpit: &mut Cockpit, now: &mut Timestamp, ms: u64, key: Key) -> Vec<Effect> {
    let gap = hive_core::time::Duration::from_millis(ms).expect("a duration");
    *now = now.checked_add(gap).expect("a time");
    let effects = cockpit.on(Input::Key(key, *now), *now);
    let drawn = Drawn {
        page: true,
        open: true,
        completes: false,
    };
    cockpit.drawn(*now, drawn);
    effects
}

fn screen(cockpit: &Cockpit) -> String {
    let mut screen = TextScreen::new(80, 30);
    let _ = screen.draw(&cockpit.shown(crate::EXTENSIONS));
    screen.last().to_owned()
}

#[test]
fn a_person_launches_a_session_from_the_page_and_no_paste_does() {
    let (mut cockpit, mut now) = open_in_the_cockpit();
    let is_call = |effect: &Effect| matches!(effect, Effect::Ask(_));
    for _ in 0..3 {
        after(&mut cockpit, &mut now, 1_000, Key::Enter);
    }
    // As the console of Windows gives a paste: its first key comes after a rest, the others at once.
    for (at, letter) in "Mend it.\n\n\tThen test.\n\n".chars().enumerate() {
        let key = match letter {
            '\n' => Key::Enter,
            '\t' => Key::Tab,
            ' ' => Key::Space,
            letter => Key::Char(letter),
        };
        let gap = if at == 0 { 1_000 } else { 1 };
        let effects = after(&mut cockpit, &mut now, gap, key);
        assert!(!effects.iter().any(is_call), "{at}");
    }
    let shown = screen(&cockpit);
    assert!(
        shown.contains("Mend it.") && shown.contains("enter is done"),
        "{shown}"
    );
    let effects = after(&mut cockpit, &mut now, 1_000, Key::Enter);
    assert!(!effects.iter().any(is_call));
    assert!(
        screen(&cockpit).contains("enter launches it"),
        "{}",
        screen(&cockpit)
    );
    let effects = after(&mut cockpit, &mut now, HELD_MS, Key::Enter);
    let ask = effects.into_iter().find_map(|effect| match effect {
        Effect::Ask(ask) => Some(ask),
        _ => None,
    });
    let ask = ask.expect("the launch goes out");
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    assert_eq!(body["brief"], "Mend it.\n\n\tThen test.\n\n");
    // What the daemon recorded is said over the page.
    let what = ask.what;
    cockpit.on(
        Input::Answered {
            what,
            answer: Ok(()),
        },
        now,
    );
    let shown = screen(&cockpit);
    assert!(shown.contains("The launch is recorded"), "{shown}");
}

#[test]
fn the_project_is_that_of_the_marked_row_until_something_is_written_for_another() {
    let block = crate::view::tests::block(1, true, Vec::new());
    assert_ne!(
        block.row.project, "media",
        "it is not the first of the list"
    );
    let page = page(Vec::new(), vec![block.clone()]);
    let marked = Selected::Run(block.run);
    let open = || {
        let table = Table::new();
        let mut form = Start::new(Some(&marked), &page);
        for target in ["/v1/projects", "/v1/installation"] {
            form.reads();
            form.read(Ok(table.answers[target].to_string().into_bytes()));
        }
        form
    };
    DRAFT.set(Draft::default());
    let mut form = open();
    assert_eq!(form.project(), Some(block.row.project.as_str()));
    form.on_key(Key::Right);
    let other = form.project().expect("a project").to_owned();
    assert_ne!(other, block.row.project);
    // Nothing was written for the other one.
    let mut form = open();
    assert_eq!(form.project(), Some(block.row.project.as_str()));
    form.on_key(Key::Right);
    form.part = Part::Brief;
    types(&mut form, "Go");
    assert_eq!(open().project(), Some(other.as_str()));
}

/// The form after a list of these projects, in this order, opened on a marked row of the project `marked`.
fn over(paths: &[(u16, &str)], marked: &str) -> Start {
    DRAFT.set(Draft::default());
    let mut block = crate::view::tests::block(1, true, Vec::new());
    block.row.project = marked.to_owned();
    let row = Selected::Run(block.run);
    let mut form = Start::new(Some(&row), &page(Vec::new(), vec![block]));
    let mut one = Table::new().answers["/v1/projects"]["items"][0].clone();
    let items = paths.iter().map(|(n, path)| {
        one["path"] = json!(path);
        one["project"]["id"] = json!(crate::page::sample::id(*n));
        one.clone()
    });
    let items: Vec<Value> = items.collect();
    form.read(Ok(json!({"items": items}).to_string().into_bytes()));
    form
}

#[test]
fn the_project_for_unfiled_work_is_offered_to_nobody() {
    let mut form = over(&[(901, UNFILED), (902, "pears"), (903, "store")], UNFILED);
    assert_eq!(form.project(), None, "nor is another one chosen for them");
    let lines = shown(&form);
    assert!(lines.contains("(2 to choose from)"), "{lines}");
    form.on_key(Key::Right);
    assert_eq!(form.project(), Some("pears"));
    for _ in 0..3 {
        form.on_key(Key::Right);
        assert_ne!(form.project(), Some(UNFILED));
    }
    types(&mut form, UNFILED);
    let lines = shown(&form);
    assert!(
        lines.contains("(0 to choose from, with \"unfiled\")"),
        "{lines}"
    );
    // A home in which no project is declared has nothing to launch in.
    let form = over(&[(901, UNFILED)], UNFILED);
    assert_eq!(form.project(), None);
    assert!(flat(&shown(&form)).contains(says::NO_PROJECT_YET));
    assert!(form.lines(70).len() <= 16, "it stands whole");
    // A project of the person at the same path is not taken for it, and one below another is another one.
    let form = over(&[(901, UNFILED), (902, UNFILED)], "");
    assert_eq!(form.projects().len(), 2);
    let form = over(&[(901, UNFILED), (902, "store/unfiled")], "store/unfiled");
    assert_eq!(form.project(), Some("store/unfiled"));
}

/// The cockpit with "Go now" written in the brief, by a person at their pace.
fn written() -> (Cockpit, Timestamp) {
    DRAFT.take();
    BESIDE.take();
    SENT.take();
    NAMED.take();
    let (mut cockpit, mut now) = open_in_the_cockpit();
    for _ in 0..3 {
        after(&mut cockpit, &mut now, 1_000, Key::Enter);
    }
    for (at, letter) in "Go now".chars().enumerate() {
        let key = if letter == ' ' {
            Key::Space
        } else {
            Key::Char(letter)
        };
        let gap = if at == 0 { 1_000 } else { 150 };
        after(&mut cockpit, &mut now, gap, key);
    }
    (cockpit, now)
}

/// The call among the effects.
fn call(effects: Vec<Effect>) -> Option<Ask> {
    effects.into_iter().find_map(|effect| match effect {
        Effect::Ask(ask) => Some(of_the_api(ask)),
        _ => None,
    })
}

/// Enter in the brief, and Enter at the question.
fn launches(cockpit: &mut Cockpit, now: &mut Timestamp) -> Option<Ask> {
    assert_eq!(call(after(cockpit, now, 2_000, Key::Enter)), None);
    call(after(cockpit, now, 2_000, Key::Enter))
}

fn ends(cockpit: &mut Cockpit, now: Timestamp, what: &str, answer: Result<(), Undone>) {
    let what = what.to_owned();
    cockpit.on(Input::Answered { what, answer }, now);
}

/// Opens the form once more, goes to its brief, and gives the screen.
fn reopens(cockpit: &mut Cockpit, now: &mut Timestamp) -> String {
    let table = Table::new();
    let mut effects = after(cockpit, now, 2_000, Key::Char('n'));
    while let Some((number, target)) = effects.iter().find_map(|effect| match effect {
        Effect::Read(number, target) => Some((*number, target.clone())),
        _ => None,
    }) {
        assert_eq!(held_by_the_api("GET", &target), Ok(()));
        let body = table.answers[&target].to_string().into_bytes();
        effects = cockpit.on(Input::Read(number, Ok(body)), *now);
    }
    for _ in 0..3 {
        after(cockpit, now, 2_000, Key::Enter);
    }
    screen(cockpit)
}

/// The screen with each run of blanks as one, so that a sentence is found over the ends of its rows.
fn flat(screen: &str) -> String {
    let words = screen.split(|letter: char| letter.is_whitespace() || letter == '|');
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

#[test]
fn the_brief_stays_through_every_end_that_is_no_success() {
    let why = || "it is so".to_owned();
    for (answer, says) in [
        (Err(Undone::NotSent(why())), "Not sent: it is so."),
        (Err(Undone::NotKnown(why())), says::MAY_STAND),
        (Err(Undone::Refused(422, why())), "Not launched. it is so"),
        (Err(Undone::Conflict(why())), "Not launched. it is so"),
        (Ok(()), says::LAUNCHED),
    ] {
        let (mut cockpit, mut now) = written();
        let ask = launches(&mut cockpit, &mut now).expect("it goes out");
        let is_ok = answer.is_ok();
        ends(&mut cockpit, now, &ask.what, answer);
        let shown = flat(&screen(&cockpit));
        assert!(shown.contains(says), "{says}: {shown}");
        // The next key is the one that closes the form, where it still stands.
        after(&mut cockpit, &mut now, 2_000, Key::Esc);
        let shown = reopens(&mut cockpit, &mut now);
        assert_eq!(shown.contains("Go now"), !is_ok, "{says}: {shown}");
    }
}

#[test]
fn a_launch_under_way_is_not_sent_again_from_a_form_that_is_opened_again() {
    let (mut cockpit, mut now) = written();
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(flat(&shown).contains(says::UNDER_WAY), "{shown}");
    assert_eq!(launches(&mut cockpit, &mut now), None);
    // Another brief is another launch, under a name of its own, and the end of the first is not taken for its end.
    after(&mut cockpit, &mut now, 2_000, Key::Char('!'));
    let other = launches(&mut cockpit, &mut now).expect("it goes out");
    assert_ne!(other.what, ask.what);
    ends(&mut cockpit, now, &ask.what, Ok(()));
    after(&mut cockpit, &mut now, 2_000, Key::Esc);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(shown.contains("Go now!"), "{shown}");
    assert!(flat(&shown).contains(says::UNDER_WAY), "{shown}");
    // The end of the second is heard under its own name.
    ends(&mut cockpit, now, &other.what, Ok(()));
    assert!(flat(&screen(&cockpit)).contains(says::RECORDED));
}

#[test]
fn a_launch_that_is_recorded_behind_a_form_that_was_opened_again_is_said_there_and_not_sent_again()
{
    let (mut cockpit, mut now) = written();
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    reopens(&mut cockpit, &mut now);
    ends(&mut cockpit, now, &ask.what, Ok(()));
    let shown = flat(&screen(&cockpit));
    assert!(shown.contains(says::RECORDED), "{shown}");
    assert_eq!(launches(&mut cockpit, &mut now), None);
    after(&mut cockpit, &mut now, 2_000, Key::Esc);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(!shown.contains("Go now"), "{shown}");
}

#[test]
fn a_launch_that_may_stand_goes_out_again_only_after_the_form_said_so() {
    let (mut cockpit, mut now) = written();
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    let answer = Err(Undone::NotKnown("nothing came".to_owned()));
    ends(&mut cockpit, now, &ask.what, answer);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(flat(&shown).contains(says::MAY_STAND), "{shown}");
    assert_eq!(call(after(&mut cockpit, &mut now, 2_000, Key::Enter)), None);
    let shown = screen(&cockpit);
    assert!(flat(&shown).contains(says::MAY_STAND), "{shown}");
    assert!(shown.contains("enter launches it"), "{shown}");
    let again = call(after(&mut cockpit, &mut now, 2_000, Key::Enter));
    let again = again.expect("the person read it and launches");
    ends(&mut cockpit, now, &again.what, Ok(()));
    // Nothing is said of the first try once the second is recorded.
    SENT.with_borrow(|sent| assert!(sent.iter().all(|sent| sent.end == End::Recorded)));
}

#[test]
fn every_sentence_stands_whole_in_a_window_of_twenty_rows() {
    let mut form = form();
    form.part = Part::Brief;
    form.on_paste(&"row\n".repeat(20));
    let lines = |form: &Start| form.lines(70).len();
    // The head, the key line and the frame take the other four, and it takes no key while a line is left out.
    let most = 16;
    assert!(matches!(form.on_key(Key::Enter), PanelStep::Settle) && lines(&form) <= most);
    form.passed(Key::Enter);
    assert!(lines(&form) <= most, "{}", shown(&form));
    let alone = opened();
    let failed = || Draft {
        failed: true,
        ..Draft::default()
    };
    keeps_beside(failed());
    let said = shown(&alone);
    assert!(
        flat(&said).contains(says::BESIDE) && lines(&alone) <= most,
        "{said}"
    );
    BESIDE.take();
    let name = sent_name(&mut form);
    for end in [
        End::UnderWay,
        End::Recorded,
        End::NotTaken(says::not_launched(&"why ".repeat(40))),
        End::NotKnown,
    ] {
        SENT.with_borrow_mut(|sent| sent[0].end = end.clone());
        assert!(lines(&form) <= most, "{name} {end:?}: {}", shown(&form));
        keeps_beside(failed());
        let shown = shown(&form);
        assert!(
            flat(&shown).contains(says::BESIDE)
                && flat(&shown).contains(says::EARLIER_FAILED)
                && lines(&form) <= most,
            "{end:?}: {shown}"
        );
        BESIDE.take();
    }
    form.on_key(Key::Enter);
    form.passed(Key::Enter);
    let shown = shown(&form);
    assert!(form.asks && lines(&form) <= most, "{shown}");
    assert!(shown.contains(question::says::TOO_SOON), "{shown}");
}

/// Launches from the question, leaves the form as one that was opened again, and gives the name of the call.
fn sent_name(form: &mut Start) -> String {
    let PanelStep::Send(ask) = form.on_key(Key::Enter) else {
        panic!("nothing is sent");
    };
    form.sending = false;
    ask.what
}

#[test]
fn the_warning_of_a_lost_answer_stays_for_every_brief_of_that_project_until_one_is_recorded() {
    let (mut cockpit, mut now) = written();
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    let answer = Err(Undone::NotKnown("nothing came".to_owned()));
    ends(&mut cockpit, now, &ask.what, answer);
    reopens(&mut cockpit, &mut now);
    after(&mut cockpit, &mut now, 2_000, Key::Char('!'));
    assert!(flat(&screen(&cockpit)).contains(says::MAY_STAND));
    after(&mut cockpit, &mut now, 2_000, Key::Enter);
    let shown = screen(&cockpit);
    assert!(shown.contains("enter launches it"), "{shown}");
    assert!(flat(&shown).contains(says::MAY_STAND), "{shown}");
    // Another project has other files.
    DRAFT.with_borrow_mut(|kept| kept.project = None);
    let mut other = opened();
    assert!(!flat(&self::shown(&other)).contains(says::MAY_STAND));
    let lost = SENT.with_borrow(|sent| sent[0].draft.project);
    for _ in 0..other.projects().len() {
        other.on_key(Key::Right);
        let warns = flat(&self::shown(&other)).contains(says::MAY_STAND);
        assert_eq!(warns, other.draft.project == lost);
    }
    let again = call(after(&mut cockpit, &mut now, 2_000, Key::Enter));
    let again = again.expect("the person read it and launches");
    ends(&mut cockpit, now, &again.what, Ok(()));
    SENT.with_borrow(|sent| assert!(sent.iter().all(|sent| sent.end == End::Recorded)));
}

#[test]
fn a_launch_whose_question_named_no_lost_one_takes_no_warning_away() {
    // Both are under way at once, and the first or the second of them is lost.
    for is_first in [true, false] {
        let (mut cockpit, mut now) = written();
        let first = launches(&mut cockpit, &mut now).expect("it goes out");
        after(&mut cockpit, &mut now, 1_000, Key::Esc);
        reopens(&mut cockpit, &mut now);
        after(&mut cockpit, &mut now, 2_000, Key::Char('!'));
        let second = launches(&mut cockpit, &mut now).expect("it goes out");
        let (lost, recorded) = if is_first {
            (first, second)
        } else {
            (second, first)
        };
        let answer = Err(Undone::NotKnown("nothing came".to_owned()));
        ends(&mut cockpit, now, &lost.what, answer);
        ends(&mut cockpit, now, &recorded.what, Ok(()));
        let shown = reopens(&mut cockpit, &mut now);
        assert!(flat(&shown).contains(says::MAY_STAND), "{shown}");
    }
}

#[test]
fn a_sentence_of_a_launch_under_way_goes_as_its_answer_comes() {
    let why = || "it is so".to_owned();
    for (answer, says) in [
        (Ok(()), says::RECORDED),
        (Err(Undone::NotKnown(why())), says::MAY_STAND),
        (Err(Undone::Refused(422, why())), "Not launched. it is so"),
    ] {
        let (mut cockpit, mut now) = written();
        let ask = launches(&mut cockpit, &mut now).expect("it goes out");
        after(&mut cockpit, &mut now, 1_000, Key::Esc);
        reopens(&mut cockpit, &mut now);
        // Enter is answered with the sentence that stands there, once.
        assert_eq!(call(after(&mut cockpit, &mut now, 2_000, Key::Enter)), None);
        let shown = flat(&screen(&cockpit));
        assert_eq!(shown.matches(says::UNDER_WAY).count(), 1, "{shown}");
        ends(&mut cockpit, now, &ask.what, answer);
        let shown = flat(&screen(&cockpit));
        assert!(!shown.contains(says::UNDER_WAY), "{shown}");
        assert!(shown.contains(says), "{says}: {shown}");
    }
}

#[test]
fn an_enter_that_is_held_down_launches_nothing() {
    for waits in [250, 500, 1_000] {
        let (mut cockpit, mut now) = written();
        assert_eq!(call(after(&mut cockpit, &mut now, 2_000, Key::Enter)), None);
        for gap in core::iter::once(waits).chain([33; 90]) {
            assert_eq!(call(after(&mut cockpit, &mut now, gap, Key::Enter)), None);
        }
        let shown = screen(&cockpit);
        assert!(flat(&shown).contains(question::says::TOO_SOON), "{shown}");
        let ask = call(after(&mut cockpit, &mut now, HELD_MS, Key::Enter));
        assert!(ask.is_some(), "once it was let go");
    }
}

#[test]
fn a_brief_goes_to_no_project_that_the_person_did_not_choose() {
    let mut form = form();
    form.part = Part::Brief;
    types(&mut form, "Go");
    let table = Table::new();
    let mut projects = table.answers["/v1/projects"].clone();
    let items = projects["items"].as_array_mut().expect("a list");
    let of = form.project().expect("a project").to_owned();
    items.retain(|item| item["path"] != of.as_str());
    assert!(!items.is_empty());
    // A list that does not read takes the project from nobody.
    let mut again = Start::new(None, &page(Vec::new(), Vec::new()));
    again.read(Err(Asked::Refused {
        status: 503,
        title: "busy".to_owned(),
    }));
    again.hears(&page(Vec::new(), Vec::new()));
    again.read(Ok(table.answers["/v1/projects"].to_string().into_bytes()));
    assert_eq!(again.project(), Some(of.as_str()));
    // Twice, since what is kept of the first form names no project any more.
    for _ in 0..2 {
        let mut form = Start::new(None, &page(Vec::new(), Vec::new()));
        form.read(Err(Asked::Refused {
            status: 503,
            title: "busy".to_owned(),
        }));
        form.reads();
        form.hears(&page(Vec::new(), Vec::new()));
        assert_eq!(form.reads().as_deref(), Some(PROJECTS));
        form.read(Ok(projects.to_string().into_bytes()));
        assert_eq!(form.project(), None);
        assert!(flat(&shown(&form)).contains(says::PROJECT_LEFT));
        form.part = Part::Brief;
        form.on_key(Key::Enter);
        assert!(shown(&form).contains(says::NO_PROJECT) && !form.asks);
    }
    let mut form = Start::new(None, &page(Vec::new(), Vec::new()));
    form.read(Ok(projects.to_string().into_bytes()));
    form.on_key(Key::Right);
    assert!(form.project().is_some() && !flat(&shown(&form)).contains(says::PROJECT_LEFT));
}

#[test]
fn a_person_who_quits_with_a_brief_is_told_so_once() {
    let (mut cockpit, mut now) = written();
    let effects = after(&mut cockpit, &mut now, 1_000, Key::Ctrl('c'));
    assert!(!effects.contains(&Effect::Quit));
    let shown = flat(&screen(&cockpit));
    assert!(
        shown.contains("What you wrote for a new session was not sent"),
        "{shown}"
    );
    let effects = after(&mut cockpit, &mut now, 1_000, Key::Ctrl('c'));
    assert!(effects.contains(&Effect::Quit));
    // A launch under way is named as a call, and what it carries is no word that was not sent.
    let (mut cockpit, mut now) = written();
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    assert_eq!(holds_words(), None);
    ends(&mut cockpit, now, &ask.what, Ok(()));
    after(&mut cockpit, &mut now, 1_000, Key::Char('q'));
    assert_eq!(holds_words(), None);
}

#[test]
fn a_folder_with_no_node_says_so_and_the_node_is_read_again() {
    let mut form = form();
    form.node = None;
    form.read(Err(Asked::Refused {
        status: 503,
        title: "busy".to_owned(),
    }));
    form.part = Part::Folder;
    types(&mut form, "/work/shop");
    form.part = Part::Brief;
    types(&mut form, "Go");
    form.on_key(Key::Enter);
    assert!(flat(&shown(&form)).contains(says::NO_NODE));
    form.hears(&page(Vec::new(), Vec::new()));
    assert_eq!(form.reads().as_deref(), Some(INSTALLATION));
    let body = Table::new().answers["/v1/installation"].to_string();
    form.read(Ok(body.into_bytes()));
    form.hears(&page(Vec::new(), Vec::new()));
    assert_eq!(form.reads(), None);
    assert!(matches!(form.on_key(Key::Enter), PanelStep::Settle));
}

#[test]
fn the_mark_in_the_folder_stands_where_the_next_letter_goes() {
    let mut form = form();
    form.part = Part::Folder;
    types(&mut form, "/work");
    assert!(shown(&form).contains("/work_"));
    form.on_key(Key::Left);
    assert!(shown(&form).contains("/wor_k"), "{}", shown(&form));
}

#[test]
fn a_paste_before_the_brief_was_reached_goes_into_the_brief_or_says_where_to_paste_it() {
    let mut form = form();
    assert!(form.on_paste("Mend it.\nThen test."));
    assert_eq!(form.draft.brief.as_str(), "Mend it.\nThen test.");
    assert!(form.part == Part::Brief);
    // As keys, its Enter and its tab lead through no part.
    let mut form = self::form();
    let mut read = "2030-01-04T10:00:00.000Z"
        .parse::<Timestamp>()
        .expect("a time");
    for letter in "me\n\tnd\n".chars() {
        let gap = hive_core::time::Duration::from_millis(1).expect("a time");
        read = read.checked_add(gap).expect("a time");
        form.read_at(read);
        form.on_key(match letter {
            '\n' => Key::Enter,
            '\t' => Key::Tab,
            letter => Key::Char(letter),
        });
    }
    assert!(form.part == Part::Project && form.draft.brief.is_empty());
    assert!(flat(&shown(&form)).contains(says::PASTE_THERE));
}

/// Gives the form a text as the console of Windows gives a paste: a rest, and then a key each millisecond.
fn pastes_as_keys(form: &mut Start, now: &mut Timestamp, text: &str) {
    for (at, letter) in text.chars().enumerate() {
        let gap = if at == 0 { 2_000 } else { 1 };
        let gap = hive_core::time::Duration::from_millis(gap).expect("a time");
        *now = now.checked_add(gap).expect("a time");
        form.read_at(*now);
        form.on_key(match letter {
            '\n' => Key::Enter,
            '\t' => Key::Tab,
            ' ' => Key::Space,
            letter => Key::Char(letter),
        });
    }
}

/// The projects of the sample as the daemon gives them.
fn projects() -> Vec<u8> {
    let table = Table::new();
    table.answers["/v1/projects"].to_string().into_bytes()
}

#[test]
fn a_paste_as_keys_into_the_project_leaves_the_marked_one_and_the_launch_goes_there() {
    let block = crate::view::tests::block(1, true, Vec::new());
    let marked = block.row.project.clone();
    let page = page(Vec::new(), vec![block.clone()]);
    let mut now = "2030-01-04T10:00:00.000Z"
        .parse::<Timestamp>()
        .expect("a time");
    // The first letters of these are in the path of another project, and one begins with no letter at all.
    for brief in ["mend it\nthen test", " mend it", "m\nm", "m\n"] {
        form();
        let mut form = Start::new(Some(&Selected::Run(block.run)), &page);
        form.read(Ok(projects()));
        let id = form.draft.project;
        assert_eq!(form.project(), Some(marked.as_str()));
        pastes_as_keys(&mut form, &mut now, brief);
        assert_eq!(form.project(), Some(marked.as_str()), "{brief:?}");
        assert!(form.narrowed.is_empty() && form.draft.brief.is_empty());
        let lines = flat(&shown(&form));
        assert!(lines.contains(says::PASTE_THERE), "{brief:?}: {lines}");
        // The person does what the form says.
        for _ in 0..3 {
            pastes_as_keys(&mut form, &mut now, "\t");
        }
        pastes_as_keys(&mut form, &mut now, brief);
        pastes_as_keys(&mut form, &mut now, "\n");
        let PanelStep::Send(ask) = ({
            let gap = hive_core::time::Duration::from_millis(2_000).expect("a time");
            form.read_at(now.checked_add(gap).expect("a time"));
            form.on_key(Key::Enter)
        }) else {
            panic!("the launch goes out: {}", shown(&form));
        };
        let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
        assert_eq!(
            (&body["project"], &body["brief"]),
            (&json!(id), &json!(brief))
        );
    }
}

#[test]
fn a_list_that_comes_while_a_paste_does_gives_the_marked_project_too() {
    let block = crate::view::tests::block(1, true, Vec::new());
    let page = page(Vec::new(), vec![block.clone()]);
    form();
    let mut form = Start::new(Some(&Selected::Run(block.run)), &page);
    let mut now = "2030-01-04T10:00:00.000Z"
        .parse::<Timestamp>()
        .expect("a time");
    pastes_as_keys(&mut form, &mut now, "m");
    form.read(Ok(projects()));
    let gap = hive_core::time::Duration::from_millis(1).expect("a time");
    form.read_at(now.checked_add(gap).expect("a time"));
    form.on_key(Key::Char('e'));
    assert_eq!(form.project(), Some(block.row.project.as_str()));
}

#[test]
fn a_paste_as_keys_leaves_the_tier_and_gives_the_folder_its_first_line() {
    let mut now = "2030-01-04T10:00:00.000Z"
        .parse::<Timestamp>()
        .expect("a time");
    let mut form = form();
    form.part = Part::Tier;
    form.on_key(Key::Right);
    pastes_as_keys(&mut form, &mut now, " mend it and then test");
    assert_eq!(form.draft.tier, 1);
    assert!(flat(&shown(&form)).contains(says::PASTE_THERE));
    form.part = Part::Folder;
    pastes_as_keys(&mut form, &mut now, "/work/my shop\nand more\n");
    assert_eq!(form.draft.folder.as_str(), "/work/my shop");
    assert!(form.part == Part::Folder);
    assert!(flat(&shown(&form)).contains(says::ONE_LINE));
    // What a person types narrows as before, also after a paste.
    form.part = Part::Project;
    pastes_as_keys(&mut form, &mut now, "zzz");
    let last = form.projects().last().expect("a project").0.clone();
    for letter in last.chars() {
        pastes_as_keys(&mut form, &mut now, &letter.to_string());
    }
    assert_eq!(form.project(), Some(last.as_str()));
    // And it stays under the next paste.
    pastes_as_keys(&mut form, &mut now, "mend it");
    assert_eq!(form.narrowed, last);
    assert_eq!(form.project(), Some(last.as_str()));
}

#[test]
fn a_tier_with_nothing_written_does_not_stay_for_the_next_form() {
    let mut form = form();
    form.part = Part::Tier;
    form.on_key(Key::Right);
    assert_eq!(form.draft.tier, 1);
    assert_eq!(opened().draft.tier, 0);
}

/// The event of an answer of the daemon to a command, and the route that reads it.
const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";
const SESSION: &str = "019af463-8f9b-7001-8203-040506070809";

fn accepted() -> Accepted {
    let answer = json!({"command": EVENT, "event": EVENT, "cursor": "m1.ab.9"});
    serde_json::from_value(answer).expect("an answer")
}

/// The one route that is read among the effects, held by the document of the API.
fn route(effects: &[Effect]) -> Option<(crate::cockpit::Reading, String)> {
    let mut routes = effects.iter().filter_map(|effect| match effect {
        Effect::Read(number, target) => Some((*number, target.clone())),
        _ => None,
    });
    let first = routes.next()?;
    assert!(routes.next().is_none(), "one at a time");
    assert_eq!(held_by_the_api("GET", &first.1), Ok(()));
    Some(first)
}

/// Launches from the form, and lets the daemon take it. Gives the cockpit, the name of the launch, and what is
/// read then.
fn launched() -> (
    Cockpit,
    Timestamp,
    String,
    Option<(crate::cockpit::Reading, String)>,
) {
    ASKED_OF.take();
    let (mut cockpit, mut now) = written();
    let what = launches(&mut cockpit, &mut now).expect("it goes out").what;
    let recorded = Input::Recorded {
        what: what.clone(),
        accepted: accepted(),
    };
    assert_eq!(cockpit.on(recorded, now), []);
    let ended = Input::Answered {
        what: what.clone(),
        answer: Ok(()),
    };
    let read = route(&cockpit.on(ended, now));
    (cockpit, now, what, read)
}

/// A decision of the router, by its level and the tier that was asked for.
fn decision(level: &str, from: Option<&str>) -> (&'static str, Value) {
    let by = json!({"kind": "person", "person": SESSION});
    let reason = json!({"harness": {"kind": "default"}, "tier": by, "downgraded_from": from,
        "account": null, "node": {"kind": "fit"}, "workspace": {"kind": "kept"}});
    let placement = json!({"harness": "claude-code", "node": SESSION, "workspace": SESSION,
        "tier": "standard", "model": "middle%1B[2J", "effort": "medium", "account": null, "reason": reason});
    let data = json!({"placement": placement, "level": level});
    ("placement.decided", data)
}

/// The start of a session, and its end for this cause.
fn started() -> (&'static str, Value) {
    let data = json!({"harness": "claude-code", "workspace": SESSION, "harness_id": "one"});
    ("session.started", data)
}
fn ended(cause: &str) -> (&'static str, Value) {
    let data = json!({"cause": {"kind": cause}, "harness_id": null});
    ("session.ended", data)
}

/// The page of the log with these events of the session, each by its kind and its data.
fn log(events: &[(&str, Value)]) -> Vec<u8> {
    let items = events.iter().map(|(kind, data)| {
        // An end that Hive caused names who asked for it, and reads as no event without.
        let is_stop = data["cause"]["kind"] == "stopped";
        let actor = is_stop.then(|| json!({"kind": "person", "person": SESSION}));
        json!({"state": "read", "cursor": "m1.ab.9", "again": false, "stored_version": 1, "event": {
            "id": EVENT, "at": "2026-12-06T10:00:00.000Z", "node": SESSION, "source": "hive", "run": SESSION,
            "agent": SESSION, "session": SESSION, "turn": null, "actor": actor,
            "kind": kind, "version": 1, "data": data,
        }})
    });
    let items: Vec<Value> = items.collect();
    let page = json!({"cursor": "m1.ab.9", "at": "2026-12-06T10:00:00.000Z", "narrowed": null,
        "items": items, "next": null});
    page.to_string().into_bytes()
}

/// The page of the log with these decisions of the router.
fn decisions(all: &[(&str, Option<&str>)]) -> Vec<u8> {
    let all: Vec<_> = all
        .iter()
        .map(|(level, from)| decision(level, *from))
        .collect();
    log(&all)
}

/// What is said over the page, with its name.
fn outcome(cockpit: &Cockpit) -> (String, String) {
    let outcome = cockpit.shown(&[]).outcome.expect("something is said");
    (outcome.what.clone(), outcome.said.clone())
}

/// The event of the launch, which names its session.
fn event() -> Vec<u8> {
    let event = json!({"item": {"state": "read", "event": {"session": SESSION}}});
    event.to_string().into_bytes()
}

#[test]
fn a_launch_whose_tier_a_budget_lowered_says_so_under_its_name_and_no_other_says_anything() {
    let line = format!(
        "A budget lowered it from deep to standard: it runs on the model middle\\u{{1b}}[2J at the effort medium. hive why {SESSION} names the budget."
    );
    let (deep, max) = (Some("deep"), Some("max"));
    for (all, says) in [
        (&[("enforce", deep)][..], Some(&line)),
        (&[("advise", deep)][..], Some(&line)),
        // The first that is not in shadow is that of the launch.
        (&[("shadow", max), ("advise", deep)][..], Some(&line)),
        (&[("advise", None), ("advise", deep)][..], None),
        (&[("shadow", deep)][..], None),
        (&[][..], None),
    ] {
        let (mut cockpit, now, what, read) = launched();
        let (number, target) = read.expect("the event is read");
        assert_eq!(target, format!("/v1/events/{EVENT}"));
        let recorded = outcome(&cockpit);
        assert_eq!(recorded, (what.clone(), says::LAUNCHED.to_owned()));
        let (number, target) = route(&cockpit.on(Input::Read(number, Ok(event())), now))
            .expect("the decision is read");
        assert_eq!(
            target,
            format!(
                "/v1/events?session={SESSION}&kind={}&limit=100",
                became::KINDS
            )
        );
        let effects = cockpit.on(Input::Read(number, Ok(decisions(all))), now);
        assert_eq!(
            route(&effects),
            None,
            "it asks once until something happens"
        );
        let said = says.map_or(recorded, |line| (what, line.clone()));
        assert_eq!(outcome(&cockpit), said, "{all:?}");
    }
}

/// Where the decision names an account of the list, the accounts are read at once, and one line says of the launch what a
/// budget did to its tier and that it pays by an API key. Of an account with a login it says the first alone. While the
/// accounts are not read nothing is said of either, and they are read again as something happens. Nothing more is read of
/// a session that started. What is said is of the account of the decision, and not of another that pays by a key and
/// stands before it.
#[test]
fn a_launch_that_pays_by_a_key_says_so_in_the_line_of_its_tier() {
    let mut page = Table::new().answers["/v1/accounts"].clone();
    let purse = page["items"][0]["reference"].clone();
    assert_eq!(purse["kind"], "listed", "{purse}");
    let mut spare = page["items"][0].clone();
    let other = json!("019af463-8f9b-7003-8203-0405060708ff");
    spare["reference"]["account"] = other.clone();
    spare["account"]["id"] = other;
    spare["account"]["name"] = json!("spare");
    spare["account"]["kind"] = json!("api");
    spare["today"] = json!({"money": 3_000_000, "unpriced": 0});
    page["items"][0]["account"]["name"] = json!("work");
    page["items"][0]["today"] = json!({"money": 18_250_000, "unpriced": 0});
    let listed = page["items"].as_array_mut().expect("the accounts");
    listed.insert(0, spare);
    let lowered = "A budget lowered it from deep to standard: it runs on ";
    let pays = "The session pays by an API key, on the account work, so each request costs money. $18.25 is counted there today.";
    for (kind, from, has_started, fails) in [
        ("api", None, false, false),
        ("api", Some("deep"), true, false),
        ("api", Some("deep"), false, true),
        ("subscription", Some("deep"), true, false),
        ("subscription", None, false, false),
    ] {
        let case = format!("{kind}, {from:?}, {has_started}, {fails}");
        page["items"][1]["account"]["kind"] = json!(kind);
        let (mut cockpit, now, what, read) = launched();
        let (number, _) = read.expect("the event is read");
        let recorded = outcome(&cockpit);
        let effects = cockpit.on(Input::Read(number, Ok(event())), now);
        let (number, _) = route(&effects).expect("the decision is read");
        let (named, mut data) = decision("advise", from);
        data["placement"]["account"] = purse.clone();
        data["placement"]["reason"]["account"] = json!({"kind": "priority"});
        let mut events = vec![(named, data)];
        events.extend(has_started.then(started));
        let effects = cockpit.on(Input::Read(number, Ok(log(&events))), now);
        let (mut number, target) = route(&effects).expect("the accounts are read");
        assert_eq!(target, "/v1/accounts", "{case}");
        assert_eq!(outcome(&cockpit), recorded, "{case}: both in one line");
        if fails {
            let effects = cockpit.on(Input::Read(number, Err(Asked::NoDaemon)), now);
            assert_eq!(
                (route(&effects), outcome(&cockpit)),
                (None, recorded.clone())
            );
            let again = happens(&mut cockpit, now).expect("they are read again");
            assert_eq!(again.1, target, "{case}");
            number = again.0;
        }
        let answer = page.to_string().into_bytes();
        let next = route(&cockpit.on(Input::Read(number, Ok(answer)), now));
        assert_eq!(next.is_some(), fails, "what happened since is read: {case}");
        let (named, said) = outcome(&cockpit);
        assert_eq!(said.starts_with(lowered), from.is_some(), "{case}: {said}");
        assert_eq!(said.ends_with(pays), kind == "api", "{case}: {said}");
        if kind != "api" && from.is_none() {
            assert_eq!(said, recorded.1, "{case}");
        }
        assert_eq!(named, what, "{case}");
        let more = next.or_else(|| happens(&mut cockpit, now));
        let more = more.map(|read| read.1);
        let of_events = more.is_some_and(|target| target.starts_with("/v1/events?"));
        assert_eq!(of_events, !has_started, "{case}");
    }
}

/// An answer that does not say it is one that says it no more. A read without an answer is made again as something
/// happens, and nothing is said of it, however often it fails.
#[test]
fn a_launch_of_which_nobody_says_what_was_decided_says_that_once() {
    let refused = |status| {
        let title = "no".to_owned();
        Err(Asked::Refused { status, title })
    };
    let session = SESSION.parse().expect("an id");
    for (is_event, says) in [
        (true, says::TIER_NOT_KNOWN.to_owned()),
        (false, became::not_told(session)),
    ] {
        for (answer, is_answer) in [
            (refused(499), true),
            (Ok(b"{}".to_vec()), true),
            (refused(500), false),
            (Err(Asked::NoDaemon), false),
        ] {
            let (mut cockpit, now, what, read) = launched();
            let (mut number, mut target) = read.expect("the event is read");
            if !is_event {
                let effects = cockpit.on(Input::Read(number, Ok(event())), now);
                (number, target) = route(&effects).expect("the decision is read");
            }
            let case = format!("{is_event} {answer:?}");
            let stand = |cockpit: &Cockpit| cockpit.shown(&[]).outcome.map(|shown| shown.more);
            for nth in 0..5 {
                let before = stand(&cockpit);
                let effects = cockpit.on(Input::Read(number, answer.clone()), now);
                assert_eq!(route(&effects), None, "{case}: not at once");
                let is_said = is_answer && nth == 0;
                assert_eq!(stand(&cockpit) != before, is_said, "{case} {nth}");
                if is_said {
                    assert_eq!(outcome(&cockpit), (what.clone(), says.clone()));
                }
                let read = happens(&mut cockpit, now);
                if is_event && is_answer {
                    assert_eq!(read, None, "{case}: it never names the session");
                    break;
                }
                let read = read.expect("it is read again");
                assert_eq!(read.1, target);
                number = read.0;
            }
        }
    }
}

/// One sentence is said of the tier of a launch: what the router decided as soon as it is read, however many reads had
/// no answer, and nothing after an answer that did not say it. So none that was said before comes up again behind it.
#[test]
fn of_the_tier_of_a_launch_one_sentence_is_said_and_none_that_a_later_one_takes_back() {
    let not_known = became::not_told(SESSION.parse().expect("an id"));
    for (answer, from, says) in [
        (
            Err(Asked::NoDaemon),
            Some("deep"),
            Some("A budget lowered it from deep"),
        ),
        (Err(Asked::NoDaemon), None, None),
        (Ok(b"{}".to_vec()), Some("deep"), Some(not_known.as_str())),
        (Ok(b"{}".to_vec()), None, Some(&not_known)),
    ] {
        let (mut cockpit, mut now, what, read) = launched();
        let number = read.expect("the event is read").0;
        let read = route(&cockpit.on(Input::Read(number, Ok(event())), now));
        let mut number = read.expect("what became of it is read").0;
        for _ in 0..4 {
            cockpit.on(Input::Read(number, answer.clone()), now);
            number = happens(&mut cockpit, now).expect("it is read again").0;
        }
        let decided = Ok(log(&[decision("enforce", from)]));
        cockpit.on(Input::Read(number, decided), now);
        goes_on(&mut cockpit, now, &[decision("enforce", from)]);
        let said = all_said(&mut cockpit, &mut now);
        let mut of = said.iter().filter(|(of, _)| *of == what);
        if let Some(says) = says {
            let (_, first) = of.next().expect("the tier");
            assert!(first.starts_with(says), "{answer:?} {from:?}: {said:?}");
        }
        let left: Vec<&str> = of.map(|(_, said)| said.as_str()).collect();
        assert_eq!(left, [says::LAUNCHED], "{answer:?} {from:?}");
    }
}

/// All that is said over the page, each with its name, in the order in which the keys of a person bring it up.
fn all_said(cockpit: &mut Cockpit, now: &mut Timestamp) -> Vec<(String, String)> {
    let mut said = Vec::new();
    while let Some(shown) = cockpit.shown(&[]).outcome.cloned() {
        said.push((shown.what, shown.said));
        let drawn = Drawn {
            page: true,
            open: false,
            completes: false,
        };
        cockpit.drawn(*now, drawn);
        after(cockpit, now, 1_000, Key::Esc);
    }
    said
}

#[test]
fn a_call_that_is_no_launch_and_a_launch_that_was_refused_are_asked_of_nothing() {
    ASKED_OF.take();
    let (mut cockpit, mut now) = written();
    let what = launches(&mut cockpit, &mut now).expect("it goes out").what;
    let recorded = Input::Recorded {
        what: "stop of reviewer".to_owned(),
        accepted: accepted(),
    };
    cockpit.on(recorded, now);
    let refused = Input::Answered {
        what,
        answer: Err(Undone::Refused(422, "No.".to_owned())),
    };
    assert_eq!(route(&cockpit.on(refused, now)), None);
}

#[test]
fn of_two_launches_each_has_its_own_line_whichever_was_recorded_first() {
    ASKED_OF.take();
    let (mut cockpit, mut now) = written();
    let event = |n: usize| format!("019af463-8f9b-7007-8203-04050607090{n}");
    let session = |n: usize| format!("019af463-8f9b-7001-8203-04050607090{n}");
    // The form is closed while the first is under way, and a second one goes.
    let first = launches(&mut cockpit, &mut now).expect("it goes out").what;
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    reopens(&mut cockpit, &mut now);
    for letter in "again".chars() {
        after(&mut cockpit, &mut now, 150, Key::Char(letter));
    }
    let second = launches(&mut cockpit, &mut now).expect("it goes out").what;
    assert_ne!(first, second);
    let calls = [&first, &second];
    for n in [1, 0] {
        let accepted = json!({"command": event(n), "event": event(n), "cursor": "m1.ab.9"});
        let recorded = Input::Recorded {
            what: calls[n].clone(),
            accepted: serde_json::from_value(accepted).expect("an answer"),
        };
        cockpit.on(recorded, now);
    }
    let mut said = Vec::new();
    let mut asked = Vec::new();
    for n in [1, 0] {
        let what = calls[n].clone();
        let mut read = route(&cockpit.on(
            Input::Answered {
                what,
                answer: Ok(()),
            },
            now,
        ));
        while let Some((number, target)) = read {
            let of = usize::from(target.contains(&event(1)) || target.contains(&session(1)));
            let from = ["deep", "max"][of];
            let body = if target.starts_with("/v1/events/") {
                let event = json!({"item": {"state": "read", "event": {"session": session(of)}}});
                event.to_string().into_bytes()
            } else {
                decisions(&[("enforce", Some(from))])
            };
            read = route(&cockpit.on(Input::Read(number, Ok(body)), now));
            asked.push(target);
            said.push(outcome(&cockpit));
        }
    }
    asked.sort();
    asked.dedup();
    assert_eq!(
        asked.len(),
        4,
        "each its event and what became of it: {asked:?}"
    );
    for (n, from) in ["deep", "max"].into_iter().enumerate() {
        let is = |(what, line): &(String, String)| {
            what == calls[n]
                && line.contains(&session(n))
                && line.contains(&format!("from {from} to"))
        };
        assert!(said.iter().any(is), "{n}: {said:?}");
    }
}

/// The cockpit after a launch whose tier a budget lowered, before anything says that its session started.
fn lowered() -> (Cockpit, Timestamp, String) {
    let (mut cockpit, now, what, read) = launched();
    let number = read.expect("the event is read").0;
    let read = route(&cockpit.on(Input::Read(number, Ok(event())), now));
    let number = read.expect("what became of it is read").0;
    let answer = Ok(log(&[decision("enforce", Some("deep"))]));
    let effects = cockpit.on(Input::Read(number, answer), now);
    assert_eq!(route(&effects), None);
    assert!(outcome(&cockpit).1.contains("it runs on"));
    (cockpit, now, what)
}

/// Something happens, and gives what is read then.
fn happens(cockpit: &mut Cockpit, now: Timestamp) -> Option<(crate::cockpit::Reading, String)> {
    let what = "another call".to_owned();
    let answer = Ok(());
    route(&cockpit.on(Input::Answered { what, answer }, now))
}

/// Something happens, and what is read then is answered with these events.
fn goes_on(cockpit: &mut Cockpit, now: Timestamp, events: &[(&str, Value)]) {
    let read = happens(cockpit, now);
    let (number, target) = read.expect("it is asked for again");
    // As the daemon does, it gives the kinds alone that are asked for.
    let kinds = target
        .split(['?', '&'])
        .find_map(|one| one.strip_prefix("kind="));
    let kinds: Vec<&str> = kinds.expect("the kinds").split(',').collect();
    let of_these = |(kind, _): &&(&str, Value)| kinds.contains(kind);
    let events: Vec<(&str, Value)> = events.iter().filter(of_these).cloned().collect();
    let effects = cockpit.on(Input::Read(number, Ok(log(&events))), now);
    assert_eq!(route(&effects), None);
}

#[test]
fn a_start_that_failed_stands_in_the_place_of_what_was_said_of_the_launch() {
    let decided = decision("enforce", Some("deep"));
    let given_back = format!("{} {}", became::NOT_STARTED, became::GIVEN_BACK);
    for (cause, says) in [
        ("lost", given_back.as_str()),
        ("crashed", &given_back),
        ("stopped", became::STOPPED),
    ] {
        let (mut cockpit, mut now, what) = lowered();
        goes_on(&mut cockpit, now, &[decided.clone(), ended(cause)]);
        let shown = cockpit.shown(&[]).outcome.cloned().expect("it is said");
        assert_eq!((shown.what, shown.said.as_str()), (what, says));
        assert!(flat(&screen(&cockpit)).contains(says), "to its end");
        assert!(shown.bad, "the person has to see to it");
        assert_eq!(shown.more, 1, "the other call alone stands behind it");
        cockpit.drawn(
            now,
            Drawn {
                page: true,
                open: false,
                completes: false,
            },
        );
        after(&mut cockpit, &mut now, 1_000, Key::Esc);
        assert_eq!(outcome(&cockpit).0, "another call");
        ends(&mut cockpit, now, "a third", Ok(()));
        ASKED_OF.with_borrow(|all| assert!(all.is_empty(), "nothing more is asked"));
    }
}

#[test]
fn a_session_that_started_is_asked_of_no_more_and_its_line_stands() {
    let decided = || decision("enforce", Some("deep"));
    for events in [
        vec![decided(), started()],
        vec![decided(), started(), ended("crashed")],
    ] {
        let (mut cockpit, mut now, what) = lowered();
        // Nothing more yet: it is asked of again, and the line is not said a second time.
        goes_on(&mut cockpit, now, &[decided()]);
        goes_on(&mut cockpit, now, &events);
        let another = "another".to_owned();
        let effects = cockpit.on(
            Input::Answered {
                what: another,
                answer: Ok(()),
            },
            now,
        );
        assert_eq!(route(&effects), None);
        let mut said = Vec::new();
        while let Some(shown) = cockpit.shown(&[]).outcome.cloned() {
            said.push((shown.what, shown.said));
            cockpit.drawn(
                now,
                Drawn {
                    page: true,
                    open: false,
                    completes: false,
                },
            );
            after(&mut cockpit, &mut now, 1_000, Key::Esc);
        }
        let of = said.into_iter().filter(|(of, _)| *of == what);
        let of: Vec<String> = of.map(|(_, said)| said).collect();
        assert_eq!(of.len(), 2, "{of:?}");
        assert!(
            of[0].starts_with("A budget lowered it") && of[1] == says::LAUNCHED,
            "{of:?}"
        );
    }
}

/// Writes another brief in the form that is opened again, and launches it. Gives the name of the launch.
fn launches_another(cockpit: &mut Cockpit, now: &mut Timestamp) -> String {
    reopens(cockpit, now);
    for letter in "again".chars() {
        after(cockpit, now, 150, Key::Char(letter));
    }
    launches(cockpit, now).expect("it goes out").what
}

#[test]
fn the_name_of_a_launch_is_never_given_again() {
    for is_started in [false, true] {
        let (mut cockpit, mut now, what) = lowered();
        if is_started {
            goes_on(&mut cockpit, now, &[started()]);
        }
        let next = launches_another(&mut cockpit, &mut now);
        assert_eq!(next, format!("{what} (2)"), "started: {is_started}");
    }
}

#[test]
fn a_start_that_failed_is_said_also_where_the_first_read_of_its_event_failed() {
    let (mut cockpit, now, what, read) = launched();
    let mut number = read.expect("the event is read").0;
    for _ in 0..4 {
        let effects = cockpit.on(Input::Read(number, Err(Asked::NoDaemon)), now);
        assert_eq!(route(&effects), None, "not at once");
        number = happens(&mut cockpit, now).expect("it is read again").0;
    }
    let read = route(&cockpit.on(Input::Read(number, Ok(event())), now));
    let number = read.expect("what became of it is read").0;
    let answer = Ok(log(&[ended("crashed")]));
    cockpit.on(Input::Read(number, answer), now);
    let (of, said) = outcome(&cockpit);
    assert_eq!(of, what);
    assert!(said.starts_with(became::NOT_STARTED), "{said}");
}

/// The brief of the call that goes out.
fn brief_of(ask: &Ask) -> String {
    let body: Value = serde_json::from_slice(&ask.body).expect("JSON");
    body["brief"].as_str().expect("a brief").to_owned()
}

/// Types words into the brief of the open form, at the pace of a person.
fn writes(cockpit: &mut Cockpit, now: &mut Timestamp, words: &str) {
    for letter in words.chars() {
        let key = if letter == ' ' {
            Key::Space
        } else {
            Key::Char(letter)
        };
        after(cockpit, now, 150, key);
    }
}

/// The row of the project of the open form.
fn project_of(cockpit: &Cockpit) -> String {
    let shown = screen(cockpit);
    let row = shown.lines().find(|row| row.contains(" project "));
    let row = row.expect("the form is open");
    row.trim_matches(|letter: char| "| >".contains(letter))
        .to_owned()
}

/// What a launch was sent with stands in the next form that is opened with nothing written, once its start failed.
/// What somebody stopped does not.
#[test]
fn a_form_that_is_opened_empty_holds_the_brief_again_once_its_start_failed() {
    for cause in ["crashed", "stopped"] {
        let (mut cockpit, mut now, _) = lowered();
        goes_on(&mut cockpit, now, &[ended(cause)]);
        let is_back = cause == "crashed";
        let words = is_back.then_some("for a new session");
        assert_eq!(holds_words(), words, "who quits is told of it");
        let shown = reopens(&mut cockpit, &mut now);
        assert_eq!(shown.contains("Go now"), is_back, "{cause}: {shown}");
        assert!(!shown.contains("ctrl+t"), "it is in the form: {shown}");
        let is_said = |shown: &str| flat(shown).contains(says::EARLIER_FAILED);
        assert_eq!(is_said(&shown), is_back, "with the reason: {shown}");
        after(&mut cockpit, &mut now, 1_000, Key::Esc);
        let shown = reopens(&mut cockpit, &mut now);
        assert_eq!(is_said(&shown), is_back, "each time: {shown}");
        assert_eq!(holds_words(), words, "also before a key changed it");
        after(&mut cockpit, &mut now, 1_000, Key::Char('!'));
        let ask = launches(&mut cockpit, &mut now).expect("it goes out");
        let brief = if is_back { "Go now!" } else { "!" };
        assert_eq!(brief_of(&ask), brief, "{cause}");
        let why = Undone::Refused(422, "No.".to_owned());
        ends(&mut cockpit, now, &ask.what, Err(why));
        let shown = screen(&cockpit);
        assert!(shown.contains("Not launched. No."), "{shown}");
        assert!(!is_said(&shown), "it was launched since: {shown}");
    }
    let (mut cockpit, mut now, _) = lowered();
    goes_on(&mut cockpit, now, &[ended("crashed")]);
    reopens(&mut cockpit, &mut now);
    for _ in "Go now".chars() {
        after(&mut cockpit, &mut now, 1_000, Key::Backspace);
    }
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(!shown.contains("Go"), "what is erased stays so: {shown}");
}

/// A person writes a second launch while the first one fails. Nothing of the first comes into it, whether they wrote
/// something already or chose a project alone, and the first is not lost.
#[test]
fn a_second_launch_that_is_written_while_the_first_fails_goes_out_as_it_was_written() {
    for before in ["", "Count the "] {
        let (mut cockpit, mut now, what) = lowered();
        let first = project_of(&open_in_the_cockpit().0);

        reopens(&mut cockpit, &mut now);
        // To the project and back to the brief.
        after(&mut cockpit, &mut now, 1_000, Key::Tab);
        after(&mut cockpit, &mut now, 1_000, Key::Right);
        after(&mut cockpit, &mut now, 1_000, Key::BackTab);
        writes(&mut cockpit, &mut now, before);
        let form = screen(&cockpit);
        let project = project_of(&cockpit);
        assert_ne!(project, first, "another one is chosen");
        goes_on(&mut cockpit, now, &[ended("crashed")]);
        let shown = screen(&cockpit);
        let both = format!("{} {}", says::EARLIER_FAILED, says::BESIDE);
        assert!(flat(&shown).contains(&both), "why, and what waits: {shown}");
        assert!(!shown.contains("Go now"), "{shown}");
        assert_eq!(project_of(&cockpit), project);
        assert_eq!(shown.contains("Count the"), form.contains("Count the"));
        writes(&mut cockpit, &mut now, "pears");
        assert_eq!(project_of(&cockpit), project);
        assert_eq!(call(after(&mut cockpit, &mut now, 2_000, Key::Enter)), None);
        let asked = screen(&cockpit);
        assert!(
            !flat(&asked).contains(says::BESIDE),
            "a key goes back there"
        );
        let ask = call(after(&mut cockpit, &mut now, 2_000, Key::Enter)).expect("it goes out");
        assert_eq!(brief_of(&ask), format!("{before}pears"));
        assert!(
            !flat(&screen(&cockpit)).contains(says::BESIDE),
            "no key now"
        );
        ends(&mut cockpit, now, &ask.what, Ok(()));
        after(&mut cockpit, &mut now, 1_000, Key::Esc);
        let said = all_said(&mut cockpit, &mut now);
        assert!(said.iter().any(|(of, _)| *of == what), "{said:?}");
        let shown = reopens(&mut cockpit, &mut now);
        assert!(shown.contains("Go now"), "the first one is there: {shown}");
        assert_eq!(project_of(&cockpit), first, "with its own project");
    }
}

/// The key swaps what stands in the form for what waits beside it, with the project of each, and loses neither. The
/// letters that narrow the projects were typed for the one that goes.
#[test]
fn a_key_swaps_what_stands_in_the_form_for_what_waits_beside_it() {
    let (mut cockpit, mut now, _) = lowered();
    reopens(&mut cockpit, &mut now);
    writes(&mut cockpit, &mut now, "Rest");
    after(&mut cockpit, &mut now, 1_000, Key::Tab);
    let mine = |cockpit: &Cockpit| (project_of(cockpit), screen(cockpit).contains("Rest"));
    after(&mut cockpit, &mut now, 1_000, Key::Char('o'));
    assert!(project_of(&cockpit).contains("with \"o\""));
    goes_on(&mut cockpit, now, &[ended("crashed")]);
    after(&mut cockpit, &mut now, 1_000, Key::Ctrl('t'));
    let shown = screen(&cockpit);
    assert!(
        shown.contains("Go now") && !shown.contains("Rest"),
        "{shown}"
    );
    assert!(!project_of(&cockpit).contains("with"), "{shown}");
    assert!(flat(&shown).contains(says::BESIDE), "the other waits now");
    let is_said = |cockpit: &Cockpit| flat(&screen(cockpit)).contains(says::EARLIER_FAILED);
    assert!(is_said(&cockpit), "why it is here again: {shown}");
    let (given, _) = mine(&cockpit);
    // A paste that comes as keys takes back what its first letter did, and nothing before that.
    after(&mut cockpit, &mut now, 1_000, Key::Char('s'));
    after(&mut cockpit, &mut now, 1, Key::Char('h'));
    assert_eq!(project_of(&cockpit), given);
    after(&mut cockpit, &mut now, 1_000, Key::Ctrl('t'));
    let shown = screen(&cockpit);
    assert!(
        shown.contains("Rest") && !shown.contains("Go now"),
        "{shown}"
    );
    after(&mut cockpit, &mut now, 1_000, Key::Ctrl('t'));
    for _ in 0..3 {
        after(&mut cockpit, &mut now, 1_000, Key::Tab);
    }
    let ask = launches(&mut cockpit, &mut now).expect("it goes out");
    assert_eq!(brief_of(&ask), "Go now");
    ends(&mut cockpit, now, &ask.what, Ok(()));
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    all_said(&mut cockpit, &mut now);
    let shown = reopens(&mut cockpit, &mut now);
    assert!(shown.contains("Rest"), "{shown}");
    let shown = flat(&shown);
    assert!(!shown.contains(says::BESIDE), "nothing is left: {shown}");
}

/// Each launch that failed keeps its brief, once, and one that waits goes as a launch of the same is recorded.
#[test]
fn all_that_waits_beside_the_form_comes_back_once_and_goes_as_it_is_launched() {
    form();
    let of = |words: &str| {
        let mut draft = Draft::default();
        assert!(draft.brief.insert(words));
        draft
    };
    for words in ["one", "two", "one"] {
        keeps_beside(of(words));
    }
    // It is kept from the first frame on, before a key or an answer comes.
    drop(Start::new(None, &page(Vec::new(), Vec::new())));
    assert!(DRAFT.with_borrow(|kept| kept.is(&of("one"))));
    let mut form = opened();
    assert_eq!(form.draft.brief.as_str(), "one");
    form.on_key(Key::Ctrl('t'));
    assert_eq!(form.draft.brief.as_str(), "two");
    // One that was swapped while it was under way fails then.
    let mut failed = of("one");
    failed.failed = true;
    keeps_beside(failed);
    assert!(flat(&shown(&form)).contains(says::EARLIER_FAILED));
    form.on_key(Key::Ctrl('t'));
    assert_eq!(form.draft.brief.as_str(), "one");
    assert!(form.draft.failed, "with its reason");
    // The same words in the form are no other brief, and an empty form leaves nothing behind.
    form.draft = of("two");
    assert!(!shown(&form).contains(says::BESIDE));
    form.draft = Draft::default();
    form.on_key(Key::Ctrl('t'));
    assert_eq!(form.draft.brief.as_str(), "two");
    assert_eq!(BESIDE.with_borrow(Vec::len), 0);
    // What stands in the form is kept beside it no more as soon as it is changed, by a paste too.
    form.draft = of("two");
    keeps_beside(of("two"));
    form.on_paste("!");
    assert_eq!(BESIDE.with_borrow(Vec::len), 0);
    form.draft = of("two");
    // One that is under way is swapped, and is recorded meanwhile.
    let project = form.projects()[0].1;
    form.draft.project = Some(project);
    form.part = Part::Brief;
    form.on_key(Key::Enter);
    let what = sent_name(&mut form);
    keeps_beside(of("three"));
    form.on_key(Key::Ctrl('t'));
    assert_eq!(BESIDE.with_borrow(Vec::len), 1);
    answered(&what, &Ok(()));
    assert_eq!(BESIDE.with_borrow(Vec::len), 0, "it has its session");
    // One that was recorded in the form is kept no more.
    let mut recorded = of("two");
    recorded.project = Some(project);
    form.draft = recorded;
    keeps_beside(of("three"));
    form.on_key(Key::Ctrl('t'));
    assert_eq!(BESIDE.with_borrow(Vec::len), 0);
}

/// The key may come before the list of the projects does. What it brought goes to no other project then.
#[test]
fn a_brief_that_is_swapped_in_before_the_projects_are_read_goes_to_its_own_alone() {
    form();
    let table = Table::new();
    let answer = |target: &str| Ok(table.answers[target].to_string().into_bytes());
    for is_there in [true, false] {
        DRAFT.take();
        let mut form = Start::new(None, &page(Vec::new(), Vec::new()));
        let mut draft = opened().draft;
        if !is_there {
            draft.project = Some(SESSION.parse().expect("an id"));
        }
        let project = draft.project.filter(|_| is_there);
        assert!(draft.brief.insert("Go now"));
        keeps_beside(draft);
        form.on_key(Key::Ctrl('t'));
        form.read(answer(PROJECTS));
        form.read(answer(INSTALLATION));
        assert_eq!(form.draft.project, project);
        assert_eq!(form.draft.brief.as_str(), "Go now");
        let kept = DRAFT.with_borrow(|kept| kept.is(&form.draft));
        assert!(kept, "for a later form");
    }
}

#[test]
fn a_form_that_stands_open_lets_a_launch_whose_start_failed_go_out_again() {
    ASKED_OF.take();
    let (mut cockpit, mut now) = written();
    let what = launches(&mut cockpit, &mut now).expect("it goes out").what;
    after(&mut cockpit, &mut now, 1_000, Key::Esc);
    reopens(&mut cockpit, &mut now);
    let recorded = Input::Recorded {
        what: what.clone(),
        accepted: accepted(),
    };
    cockpit.on(recorded, now);
    let answered = Input::Answered {
        what: what.clone(),
        answer: Ok(()),
    };
    let read = route(&cockpit.on(answered, now));
    let number = read.expect("the event is read").0;
    let read = route(&cockpit.on(Input::Read(number, Ok(event())), now));
    let number = read.expect("what became of it is read").0;
    assert!(flat(&screen(&cockpit)).contains(says::RECORDED));
    let answer = Ok(log(&[ended("crashed")]));
    cockpit.on(Input::Read(number, answer), now);
    let shown = flat(&screen(&cockpit));
    assert!(!shown.contains(says::RECORDED), "{shown}");
    assert!(shown.contains(says::EARLIER_FAILED), "{shown}");
    assert!(!shown.contains(says::BESIDE), "it is in the form: {shown}");
    // It is mended there, so it does not wait beside the form as it was.
    after(&mut cockpit, &mut now, 1_000, Key::Char('!'));
    let shown = flat(&screen(&cockpit));
    assert!(!shown.contains(says::BESIDE), "{shown}");
    assert!(shown.contains(says::EARLIER_FAILED), "{shown}");
    after(&mut cockpit, &mut now, 1_000, Key::Backspace);
    let again = launches(&mut cockpit, &mut now).expect("it goes out again");
    assert_eq!(again.what, format!("{what} (2)"));
}
