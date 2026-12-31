//! The rows of what needs the person, over the sample installation whose inbox is served: the
//! order, the sessions that no item names, a read that failed, what a row says, and that the words
//! of an item move no terminal.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use serde_json::{Value, json};

use super::*;
use crate::draw::colour::{Depth, Ink, style};
use crate::draw::{Shown, cells, text};
use crate::load::{self, Asked, Stale};
use crate::page::Page;
use crate::page::sample::{AT, Table, id, id_of};
use crate::view::{Marked, Overlay, Selected, View};

/// The time `minutes` after that of the answers.
fn after(minutes: i64) -> String {
    let at: Timestamp = AT.parse().expect("a time");
    Timestamp::from_unix_millis(at.unix_millis() + minutes * 60_000)
        .expect("a time of the test")
        .to_string()
}

/// An open question with this id and number, raised four minutes before the answers, of no
/// session, with the members of `more` in the place of its own.
fn item(n: u16, number: u32, more: Value) -> Value {
    let mut item = json!({
        "item": id(n), "number": number, "kind": {"kind": "question"},
        "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null,
        "deadline": null, "raised_at": after(-4), "project": null, "run": null, "agent": null,
        "session": null, "state": "open", "answer": null, "aside_until": null, "blocked": 0,
        "cold_at": null, "late_costs": null, "unpriced": false, "way": {"kind": "session"},
        "rule_takes": null,
    });
    for (name, value) in more.as_object().expect("the members are an object") {
        item[name] = value.clone();
    }
    item
}

/// The members of an item that the waiting session of `reviewer` raised.
fn of_reviewer() -> Value {
    json!({"session": id(953), "agent": id(944), "run": id(930), "project": id(910)})
}

/// The sample with an inbox of these items, which has more where `more` says so.
fn table(items: Vec<Value>, more: bool) -> Table {
    let mut table = Table::new();
    let answers = &mut table.answers;
    answers
        .get_mut("/v1/installation")
        .expect("the installation")["serves"] = json!(["inbox"]);
    let next = more.then_some("p2");
    answers.insert(
        "/v1/inbox".to_owned(),
        json!({"cursor": "m1.ab.7", "at": AT, "narrowed": null, "items": items, "next": next}),
    );
    table
}

/// The page of what `table` answers, its inbox among it.
fn page_of(mut table: Table) -> Page {
    let (narrowing, stale) = (Default::default(), Stale::all());
    let loaded = load::load(&mut table, &narrowing, &stale, None).expect("the sample loads");
    let inbox = load::inbox(&mut table, &narrowing, &stale, &loaded).expect("the lists were asked");
    Page::with_inbox(&loaded, &inbox, loaded.at, &Zone::utc())
}

/// The inbox of `page` with its mark on the row `at`.
fn inbox(page: &Page, at: usize) -> Overlay {
    Overlay::Inbox(Marked {
        item: page
            .needs_you
            .get(at)
            .map(|row| Selected::NeedsYou(row.need)),
        at,
    })
}

/// The screen of the page with this overlay.
fn drawn(page: &Page, overlay: Option<Overlay>, width: u16) -> String {
    drawn_in(page, overlay, width, 40)
}

/// The same in a window of so many rows.
fn drawn_in(page: &Page, overlay: Option<Overlay>, width: u16, height: u16) -> String {
    let mut view = View::new();
    view.overlay = overlay;
    let shown = Shown {
        page: Some(page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: &[],
    };
    text(&shown, width, height)
}

/// The needs, the numbers and the sessions of the rows.
fn held(page: &Page) -> Vec<(Need, String, Option<SessionId>)> {
    page.needs_you
        .iter()
        .map(|row| (row.need, row.number.to_string(), row.session))
        .collect()
}

#[test]
fn the_items_stand_in_the_order_of_the_inbox_and_then_each_session_that_none_names_once() {
    let page = page_of(table(
        vec![
            item(961, 7, json!({"kind": {"kind": "plan"}})),
            item(962, 2, of_reviewer()),
        ],
        false,
    ));
    assert_eq!(
        held(&page),
        [
            (Need::Item(id_of(961)), "7".to_owned(), None),
            (Need::Item(id_of(962)), "2".to_owned(), Some(id_of(953))),
            (Need::Session(id_of(950)), "-".to_owned(), Some(id_of(950))),
        ],
        "the session of reviewer stands once, and that of coordinator is not lost"
    );
    let who: Vec<(&str, &str)> = page
        .needs_you
        .iter()
        .map(|row| (row.who.as_str(), row.what))
        .collect();
    assert_eq!(
        who,
        [
            ("Hive", "plan"),
            ("reviewer", "question"),
            ("coordinator", "idle for you")
        ]
    );
    let elsewhere = &page.needs_you[2];
    assert_eq!(elsewhere.notes, [ELSEWHERE]);
    assert!(elsewhere.item.is_none());
    for width in [80, 120] {
        let screen = drawn(&page, None, width);
        assert!(screen.contains("NEEDS YOU (3)"), "{screen}");
        assert!(
            screen.contains("idle for you 2h00m, not here"),
            "{width} columns mark the session: {screen}"
        );
    }
    let inbox = drawn(&page, Some(inbox(&page, 2)), 80);
    assert!(inbox.contains(ELSEWHERE), "{inbox}");
}

#[test]
fn behind_a_page_of_the_inbox_that_was_cut_nothing_is_said_of_the_answer_of_a_session() {
    let page = page_of(table(vec![item(962, 2, of_reviewer())], true));
    let row = &page.needs_you[1];
    assert_eq!(
        (row.number, row.mark, row.notes.len()),
        (Number(None), None, 0)
    );
    assert!(page.more.needs_you);
    assert!(drawn(&page, None, 80).contains("NEEDS YOU (2+)"));
}

#[test]
fn an_inbox_that_was_not_read_is_said_and_the_sessions_that_wait_stand_with_no_number() {
    let mut unread = table(Vec::new(), false);
    unread.answers.remove("/v1/inbox");
    let page = page_of(unread);
    assert!(page.inbox_unread);
    assert_eq!(
        held(&page),
        [953, 950].map(|n| (Need::Session(id_of(n)), "-".to_owned(), Some(id_of(n))))
    );
    let screen = drawn(&page, None, 80);
    assert!(screen.contains("NEEDS YOU (2) INBOX NOT READ"), "{screen}");
    // The open list says it as well, where its title is the only sign of it.
    let screen = drawn(&page, Some(inbox(&page, 0)), 80);
    assert!(screen.contains("INBOX (2) INBOX NOT READ"), "{screen}");

    // With no session that waits, the list never says that nothing needs the person.
    let mut none = table(Vec::new(), false);
    none.answers.remove("/v1/inbox");
    none.answers
        .get_mut("/v1/sessions?needs_you=true")
        .expect("the sessions that wait")["items"] = json!([]);
    let page = page_of(none);
    for (overlay, title) in [
        (None, "NEEDS YOU (0)"),
        (Some(inbox(&page, 0)), "INBOX (0)"),
    ] {
        let screen = drawn(&page, overlay, 80);
        assert!(
            screen.contains(&format!("{title} INBOX NOT READ")),
            "{screen}"
        );
        assert!(screen.contains(UNREAD), "{screen}");
        assert!(!screen.contains("Nothing needs you."), "{screen}");
    }
}

#[test]
fn the_inbox_is_asked_with_the_lists_or_by_itself_and_only_where_it_is_served() {
    let (narrowing, all) = (Default::default(), Stale::all());
    let mut served = table(Vec::new(), false);
    let loaded = load::load(&mut served, &narrowing, &all, None).expect("the sample loads");
    let one = Stale {
        runs: [id_of(932)].into(),
        ..Stale::default()
    };
    served.asked.clear();
    assert_eq!(load::inbox(&mut served, &narrowing, &one, &loaded), None);
    assert!(served.asked.is_empty(), "a load of one tree asks no inbox");
    let projects = hive_api::contract::query::ProjectSet([id_of(911)].into());
    load::inbox(&mut served, &projects, &all, &loaded).expect("the lists were asked");
    assert_eq!(served.asked, [format!("/v1/inbox?project={}", id(911))]);

    // The inbox alone, while an answer is on its way: nothing else is asked, and what was loaded stands.
    let alone = Stale {
        inbox: true,
        ..Stale::default()
    };
    assert!(alone.is_inbox_alone() && !alone.is_empty());
    served.asked.clear();
    let again = load::load(&mut served, &narrowing, &alone, Some(&loaded));
    assert_eq!(again.as_ref(), Ok(&loaded));
    load::inbox(&mut served, &narrowing, &alone, &loaded).expect("the inbox was asked");
    assert_eq!(served.asked, ["/v1/inbox"]);

    let mut not_served = Table::new();
    let loaded = load::load(&mut not_served, &narrowing, &all, None).expect("the sample loads");
    not_served.asked.clear();
    let inbox = load::inbox(&mut not_served, &narrowing, &all, &loaded);
    assert_eq!(inbox, Some(Inbox::NotServed));
    assert!(not_served.asked.is_empty(), "it is not asked");

    let mut broken = table(Vec::new(), false);
    broken
        .answers
        .insert("/v1/inbox".to_owned(), json!({"items": "none"}));
    let inbox = load::inbox(&mut broken, &narrowing, &all, &{
        let mut loaded = loaded;
        loaded.installation.serves = vec![hive_api::contract::resource::Resource::Inbox];
        loaded
    });
    assert!(
        matches!(inbox, Some(Inbox::Unread(Asked::Broken(_)))),
        "{inbox:?}"
    );
}

/// An item of the API with these members.
fn view(more: Value) -> InboxItemView {
    serde_json::from_value(item(961, 1, more)).expect("an item of the test reads")
}

/// The members of an item in the state `state` that say all that a waiting item says of its wait.
fn waited(state: &str) -> Value {
    json!({
        "state": state, "aside_until": after(20), "deadline": after(30), "blocked": 3,
        "late_costs": 4_000_000, "rule_takes": {"rule": "late-yes", "at": after(26)},
        "way": {"kind": "attach", "harness_session": null, "command": null},
    })
}

/// The members of an item that the person answered with its first option a minute ago, less `less`
/// milliseconds, where the answer came as far as `went`.
fn sent(went: &str, less: i64) -> Value {
    let at: Timestamp = AT.parse().expect("a time");
    let at = Timestamp::from_unix_millis(at.unix_millis() - 60_000 + less).expect("a time");
    json!({
        "state": "answered",
        "answer": {
            "event": id(970), "by": {"kind": "person", "person": id(900)}, "at": at.to_string(),
            "choice": 0, "went": {"kind": went, "event": id(971)},
        },
    })
}

/// An answered item that the list gives says that it was answered and how far that came, and never reads
/// as one that nobody answered. It is an alarm where the answer asks something of the person again, and
/// where the session has not got it for a minute. One that came to an end says that it was answered. None
/// waits for an answer, so nothing asks for one.
#[test]
fn an_answered_item_says_how_far_its_answer_came() {
    let now: Timestamp = AT.parse().expect("a time");
    let given = |went: &str| format!("answered with option 1, {went}");
    let cases = [
        ("on_its_way", 0, given("on its way to the session"), false),
        (
            "not_reached",
            1,
            given("not in the session yet, and given again by itself"),
            false,
        ),
        (
            "not_reached",
            0,
            given("not in the session yet, and given again by itself"),
            true,
        ),
        (
            "needs_words",
            1,
            given("not given, as the call asks a question, which a yes does not answer"),
            true,
        ),
        (
            "another_call",
            1,
            given("not given, as the call that waits is not the one that this item shows"),
            true,
        ),
        (
            "rule_over",
            1,
            given("not given, as the rule stands no more as you confirmed it: you answer"),
            true,
        ),
        (
            "unknown",
            1,
            given("the session may have it and may not, so look at the session"),
            true,
        ),
        ("reached", 0, "answered".to_owned(), false),
        ("earlier", 0, "answered".to_owned(), false),
        ("gone", 0, "answered".to_owned(), false),
        // The list of a later server decides, so its item never reads as one that is over.
        (
            "a_later_word",
            1,
            given("how far it came is not known to this build, so look at the session"),
            true,
        ),
    ];
    for (went, less, want, alarm) in cases {
        let read = view(sent(went, less));
        assert_eq!(notes(&read, &Zone::utc(), now).join(", "), want, "{went}");
        let page = page_of(table(vec![item(961, 1, sent(went, less))], false));
        let row = &page.needs_you[0];
        let mark = if alarm { "answered, look" } else { "answered" };
        assert_eq!(
            (row.mark, row.alarm, row.open),
            (Some(mark), alarm, false),
            "{went}, {less}"
        );
        let said = format!("question 4m, {mark} ");
        let screen = drawn(&page, None, 80);
        assert!(screen.contains(&said), "{said}: {screen}");
    }

    // What waits on it is said as of an open one. It does not expire any more.
    let mut more = sent("unknown", 0);
    more["blocked"] = json!(3);
    more["deadline"] = json!(after(30));
    more["aside_until"] = json!(after(20));
    more["answer"]["by"] = json!({"kind": "rule", "rule": "late-yes"});
    let said = notes(&view(more.clone()), &Zone::utc(), now);
    assert_eq!(
        said,
        [
            "answered with option 1 by the rule late-yes",
            "the session may have it and may not, so look at the session",
            "put aside until 10:20",
            "3 blocked",
        ]
    );
    let page = page_of(table(vec![item(961, 1, more)], false));
    let row = &page.needs_you[0];
    assert_eq!(
        (row.mark, row.alarm, row.open),
        (Some("aside"), false, false)
    );

    // The person looks at the session, so what the session shows of the item stands as of an open one.
    let mut looks = sent("unknown", 0);
    looks["options"] = options(1);
    looks["way"] =
        json!({"kind": "attach", "harness_session": null, "command": "claude --resume a"});
    let looks = view(looks);
    assert_eq!(attach(&looks, 200).len(), 2);
    assert_eq!(
        super::said(&looks, 200)[0],
        format!("{MISSING} {READ_FIRST}")
    );

    // Of one that is over the words stand where it is asked for by itself.
    for (word, want) in [
        ("reached", "the session was given it"),
        (
            "earlier",
            "the session was given an earlier answer, and that one stands",
        ),
        (
            "gone",
            "the request waits no longer, and Hive gave the session no answer",
        ),
    ] {
        let read = view(sent(word, 0));
        assert_eq!(read.answer.as_ref().and_then(went), Some(want), "{word}");
    }
}

#[test]
fn an_item_says_where_it_stands() {
    let now: Timestamp = AT.parse().expect("a time");
    let rule = json!({
        "event": id(970), "by": {"kind": "rule", "rule": "late-yes"}, "at": after(-1), "choice": 0,
    });
    let cases = [
        (json!({}), vec![]),
        (
            json!({"aside_until": after(20)}),
            vec!["put aside until 10:20"],
        ),
        (
            json!({"aside_until": after(24 * 60)}),
            vec!["put aside until Sat 5 Jan  10:00"],
        ),
        (json!({"aside_until": after(-1)}), vec![]),
        (
            json!({"state": "taken", "answer": rule}),
            vec!["answered with option 1 by the rule late-yes and open to be overturned"],
        ),
        (
            json!({"rule_takes": {"rule": "late-yes", "at": after(26)}}),
            vec!["the rule late-yes takes the recommendation in 26m"],
        ),
        (json!({"deadline": after(30)}), vec!["expires in 30m"]),
        (json!({"deadline": after(-1)}), vec!["past its deadline"]),
        (
            json!({"blocked": 3, "late_costs": 4_000_000, "unpriced": true}),
            vec!["3 blocked", "a late answer costs at least $4.00"],
        ),
        (
            json!({"way": {"kind": "attach", "harness_session": null, "command": null}}),
            vec![ELSEWHERE],
        ),
        (
            json!({"state": "put_off"}),
            vec!["in a state that this build does not know"],
        ),
        (json!({"way": {"kind": "phone"}}), vec![NO_WAY]),
        // What a waiting item says of its wait is left out where nothing waits any more.
        (waited("answered"), vec!["answered"]),
        (waited("expired"), vec!["expired"]),
        (waited("withdrawn"), vec!["withdrawn"]),
    ];
    for (more, want) in cases {
        assert_eq!(
            notes(&view(more.clone()), &Zone::utc(), now),
            want,
            "{more}"
        );
    }
}

#[test]
fn a_row_says_beside_its_wait_where_it_stands_and_is_an_alarm_only_while_it_waits() {
    let rule = json!({
        "event": id(970), "by": {"kind": "rule", "rule": "late-yes"}, "at": after(-1), "choice": 0,
    });
    let attach = json!({"kind": "attach", "harness_session": null, "command": null});
    let cases = [
        (json!({}), None, true),
        (
            json!({"state": "taken", "answer": rule}),
            Some("by a rule"),
            false,
        ),
        (json!({"aside_until": after(20)}), Some("aside"), false),
        // What a rule took and the person put aside is aside.
        (
            json!({"state": "taken", "answer": rule, "aside_until": after(20)}),
            Some("aside"),
            false,
        ),
        // Between two loads the time of an item put aside passes, and it waits again.
        (json!({"aside_until": after(-1)}), None, true),
        (json!({"aside_until": AT}), None, true),
        (json!({"way": attach}), Some("not here"), true),
        (json!({"state": "put_off"}), Some("state not known"), true),
        (json!({"state": "answered"}), Some("answered"), false),
        (waited("answered"), Some("answered"), false),
        (json!({"state": "expired"}), Some("expired"), false),
        (json!({"state": "withdrawn"}), Some("withdrawn"), false),
    ];
    let items = (961..)
        .zip(1..)
        .zip(&cases)
        .map(|((n, number), (more, ..))| item(n, number, more.clone()))
        .collect();
    let page = page_of(table(items, false));
    let screen = drawn(&page, Some(inbox(&page, 0)), 100);
    for (row, (more, mark, open)) in page.needs_you.iter().zip(cases) {
        assert_eq!(
            (row.mark, row.open, row.alarm),
            (mark, open, open),
            "{more}"
        );
        let said = mark.map_or("question 4m ".to_owned(), |mark| {
            format!("question 4m, {mark}")
        });
        let number = format!(" {:<3} Hive", row.number.to_string());
        let line = screen.lines().find(|line| line.contains(&number));
        assert!(
            line.is_some_and(|line| line.contains(&said)),
            "{said}: {screen}"
        );
    }
}

#[test]
fn a_row_of_an_item_has_its_card_and_the_cache_that_goes_cold() {
    let mut more = of_reviewer();
    more["cold_at"] = json!(after(15));
    let page = page_of(table(vec![item(962, 2, more)], false));
    let row = &page.needs_you[0];
    assert_eq!(row.agent, Some(id_of(944)));
    assert_eq!(row.cold_in.as_deref(), Some("15m"));
    let screen = drawn(&page, None, 80);
    let line = screen.lines().find(|line| line.contains("question 4m"));
    assert!(
        line.is_some_and(|line| line.contains("cold in 15m")),
        "{screen}"
    );
}

/// A closed sanitizer is said in rows of their own above the items, which take no item from a panel that
/// has the room, and which stand above the words that nothing needs the person.
#[test]
fn what_the_sanitizer_cannot_do_stands_above_the_items() {
    let with = |items: Vec<Value>, state: Value| {
        let mut table = table(items, false);
        let answer = table.answers.get_mut("/v1/installation");
        answer.expect("the installation")["sanitizer"] = state;
        table
    };
    let why = "the store that keeps the key of the vault does not answer";
    let closed = || json!({"closed": {"since": after(-12), "why": why}});
    let said = "Sanitizer closed 12m, no body stored: make the vault answer (hive doctor).";
    let place = |screen: &str, words: &str| {
        let at = screen.lines().position(|line| line.contains(words));
        at.unwrap_or_else(|| panic!("no {words}: {screen}"))
    };

    let open = drawn(
        &page_of(with(vec![item(961, 1, json!({}))], Value::Null)),
        None,
        80,
    );
    assert!(!open.contains("sanitizer"), "{open}");
    let page = page_of(with(vec![item(961, 1, json!({}))], closed()));
    let shut = drawn(&page, None, 80);
    let title = place(&shut, "NEEDS YOU (3)");
    assert_eq!(place(&shut, said), title + 1, "{shut}");
    let rest = format!("Why: {why}");
    assert_eq!(place(&shut, &rest), title + 2, "{shut}");
    assert_eq!(place(&shut, "RUNS ("), title + 6, "{shut}");
    let panel = |screen: &str, from: usize| -> Vec<String> {
        let lines = screen.lines().skip(from).take(3);
        lines.map(str::to_owned).collect()
    };
    let first = place(&open, "NEEDS YOU (3)") + 1;
    assert_eq!(panel(&shut, title + 3), panel(&open, first), "{shut}");
    let wide = drawn(&page, None, 160);
    assert_eq!(
        place(&wide, why),
        place(&wide, "Sanitizer closed"),
        "{wide}"
    );
    assert_eq!(place(&wide, "RUNS ("), title + 5, "{wide}");

    // Where more wait than the panel holds, the last row says how many are left out.
    let many = (0..6).map(|n| item(961 + n, u32::from(n) + 1, json!({})));
    let page = page_of(with(many.collect(), closed()));
    let screen = drawn(&page, None, 80);
    let title = place(&screen, "NEEDS YOU (8)");
    let left = page.needs_you.len() - 2;
    assert_eq!(place(&screen, said), title + 1, "{screen}");
    assert_eq!(
        place(&screen, &format!("+{left} more")),
        title + 5,
        "{screen}"
    );

    let mut none = with(Vec::new(), closed());
    none.answers
        .get_mut("/v1/sessions?needs_you=true")
        .expect("the sessions that wait")["items"] = json!([]);
    let screen = drawn(&page_of(none), None, 80);
    let title = place(&screen, "NEEDS YOU (0)");
    assert_eq!(place(&screen, said), title + 1, "{screen}");
    assert_eq!(
        place(&screen, "Nothing else needs you."),
        title + 3,
        "{screen}"
    );

    // A reason that two rows do not hold is cut at the end of the second.
    let long = json!({"closed": {"since": after(-12), "why": "a long reason ".repeat(20)}});
    let page = page_of(with(vec![item(961, 1, json!({}))], long));
    let screen = drawn(&page, None, 80);
    let title = place(&screen, "NEEDS YOU (3)");
    let second = screen.lines().nth(title + 2).expect("the second row");
    assert!(
        second.contains("Why: a long") && second.contains('~'),
        "{screen}"
    );
    assert_eq!(place(&screen, "RUNS ("), title + 6, "{screen}");

    // After ten hours the first row holds one word less, and what the person does stands whole.
    let hours = json!({"closed": {"since": after(-612), "why": why}});
    let screen = drawn(&page_of(with(Vec::new(), hours)), None, 80);
    let first = "Sanitizer closed 10h12m, no body stored: make the vault answer (hive";
    let second = format!("doctor). Why: {why}");
    assert_eq!(
        place(&screen, &second),
        place(&screen, first) + 1,
        "{screen}"
    );

    // A state of a later revision, which this build does not show, is no open sanitizer.
    let later = json!({"later": {"n": 1}});
    let screen = drawn(&page_of(with(Vec::new(), later)), None, 80);
    assert!(
        screen.contains("The daemon says something of the sanitizer"),
        "{screen}"
    );
}

/// The rows of NEEDS YOU in a window of `width` columns, without the borders, where the installation says `state` of its
/// sanitizer and `items` wait beside the sessions of the table.
fn needs_beside(items: Vec<Value>, state: Value, width: u16) -> Vec<String> {
    needs_where(items, json!({ "sanitizer": state }), width)
}

/// The same where the installation says each member of `says`.
fn needs_where(items: Vec<Value>, says: Value, width: u16) -> Vec<String> {
    let screen = drawn(&page_of(table_where(items, says)), None, width);
    let rows = screen
        .lines()
        .skip_while(|line| !line.contains("NEEDS YOU"));
    let rows = rows.skip(1).take_while(|line| !line.contains("RUNS ("));
    rows.map(|line| {
        let inner: String = line.chars().skip(1).collect();
        let inner = inner.trim_end();
        let mut inner = inner.chars();
        inner.next_back();
        inner.as_str().trim().to_owned()
    })
    .collect()
}

/// The table of `items` whose installation says each member of `says`.
fn table_where(items: Vec<Value>, says: Value) -> Table {
    let mut table = table(items, false);
    let answer = table.answers.get_mut("/v1/installation");
    let answer = answer.expect("the installation");
    for (member, said) in says.as_object().expect("the members") {
        answer[member] = said.clone();
    }
    table
}

fn to_rotate(count: u32, handles: &[&str]) -> Value {
    let first: Vec<Value> = (handles.iter())
        .map(|handle| json!({ "handle": handle }))
        .collect();
    json!({ "count": count, "first": first })
}

/// The secrets to rotate stand above the items by their handles, with how many more there are, what the person runs and that
/// the line goes, at 80 and at 120 columns. Nothing is said where there is none.
#[test]
fn the_secrets_to_rotate_stand_above_the_items() {
    let one = || vec![item(961, 1, json!({}))];
    let rows = |state: Value, width: u16| needs_beside(one(), json!({ "rotate": state }), width);
    let open = needs_beside(one(), Value::Null, 80);
    assert!(!open.concat().contains("hive secrets"), "{open:?}");
    let db = "vault:acme/reports-db";
    let three = to_rotate(3, &[db, "vault:acme/till", "vault:acme/warehouse"]);
    let shown = rows(three.clone(), 80);
    assert_eq!(
        shown[..2],
        [
            "Rotate vault:acme/reports-db and 2 more: hive secrets rotated <handle>, once",
            "the source has a new value. This line goes when they are rotated.",
        ]
    );
    assert_eq!(shown[2..], open[..], "the items stand below as before");
    let wide = rows(three, 120);
    assert_eq!(
        wide[..2],
        [
            "Rotate vault:acme/reports-db, vault:acme/till and vault:acme/warehouse: hive secrets rotated <handle>, once the",
            "source has a new value. This line goes when they are rotated.",
        ]
    );
    let alone = rows(to_rotate(1, &["vault:acme/till"]), 80);
    assert_eq!(
        alone[..2],
        [
            "Rotate vault:acme/till: hive secrets rotated <handle>, once the source has a",
            "new value. This line goes when it is rotated.",
        ]
    );
    // The daemon names 50 at the most, and says how many there are.
    let handles: Vec<String> = (0..50).map(|n| format!("vault:acme/key-{n:02}")).collect();
    let handles: Vec<&str> = handles.iter().map(String::as_str).collect();
    let many = rows(to_rotate(71, &handles), 80);
    let first = "Rotate vault:acme/key-00 and 70 more: hive secrets rotated <handle>,";
    assert!(many[0].starts_with(first), "{many:?}");
    assert_eq!(rows(to_rotate(0, &[]), 80), open, "nothing is to rotate");
}

/// The words go by the count of the daemon, and by the handles where these are more. They say how many there are where none is
/// named.
#[test]
fn the_words_of_a_count_that_the_handles_do_not_fit() {
    let first = |count: u32, handles: &[&str]| {
        let state = json!({ "rotate": to_rotate(count, handles) });
        let shown = needs_beside(vec![item(961, 1, json!({}))], state, 80);
        shown.join(" ")
    };
    let fewer = first(1, &["vault:acme/db", "vault:acme/till"]);
    let both = "Rotate vault:acme/db and vault:acme/till: ";
    assert!(fewer.starts_with(both), "{fewer}");
    assert!(fewer.contains("when they are rotated."), "{fewer}");
    let one = first(1, &[]);
    assert!(one.starts_with("Rotate 1 secret: "), "{one}");
    let two = first(2, &[]);
    assert!(two.starts_with("Rotate 2 secrets: "), "{two}");
}

/// Below a row of the sanitizer, of a secret or of the log, neither the panel nor the open list says that nothing needs the
/// person, and an inbox that was not read is said as such in both.
#[test]
fn no_list_says_that_nothing_needs_the_person_below_a_row_of_the_installation() {
    let closed = json!({ "closed": { "since": after(-12), "why": "a reason" } });
    let closed = json!({ "sanitizer": closed });
    let rotate = json!({ "sanitizer": { "rotate": to_rotate(1, &["vault:acme/till"]) } });
    let lost = json!({ "unknown_events": 1 });
    for (state, is_read, says) in [
        (json!({}), true, "Nothing needs you."),
        (closed.clone(), true, "Nothing else needs you."),
        (rotate.clone(), true, "Nothing else needs you."),
        (lost.clone(), true, "Nothing else needs you."),
        (closed, false, UNREAD),
        (rotate, false, UNREAD),
        (lost, false, UNREAD),
    ] {
        let mut table = table_where(Vec::new(), state.clone());
        let sessions = table.answers.get_mut("/v1/sessions?needs_you=true");
        sessions.expect("the sessions that wait")["items"] = json!([]);
        if !is_read {
            table.answers.remove("/v1/inbox");
        }
        let page = page_of(table);
        for overlay in [None, Some(inbox(&page, 0))] {
            let screen = drawn(&page, overlay, 80);
            assert!(screen.contains(says), "{state}: {screen}");
            let nothing = screen.matches("needs you.").count();
            assert_eq!(nothing, usize::from(is_read), "{state}: {screen}");
        }
    }
}

/// A handle that is longer than the row is cut around its middle, so that its end tells it from others, and what the person
/// runs stands whole beside it.
#[test]
fn a_long_handle_leaves_the_room_for_what_the_person_runs() {
    let long = format!("vault:{}reports-db", "acme/".repeat(40));
    let other = "vault:acme/till";
    for (count, handles, end) in [
        (
            1,
            vec![&*long],
            "reports-db: hive secrets rotated <handle>,",
        ),
        (
            2,
            vec![&*long, other],
            "-db and 1 more: hive secrets rotated <handle>,",
        ),
    ] {
        let state = json!({ "rotate": to_rotate(count, &handles) });
        let shown = needs_beside(vec![item(961, 1, json!({}))], state, 80);
        assert!(shown[0].starts_with("Rotate vault:acme"), "{shown:?}");
        assert!(
            shown[0].contains('~') && shown[0].ends_with(end),
            "{shown:?}"
        );
        assert!(shown[1].starts_with("once the source has"), "{shown:?}");
    }
}

/// Beside a closed sanitizer the secrets to rotate take one row, so that an item keeps its own: what the person runs stands in
/// it, and the cut loses the rest.
#[test]
fn a_closed_sanitizer_and_the_secrets_to_rotate_leave_an_item_its_row() {
    let items = (0..4).map(|n| item(961 + n, u32::from(n) + 1, json!({})));
    let why = "the store that keeps the key of the vault does not answer";
    let state = json!({
        "closed": { "since": after(-12), "why": why },
        "rotate": to_rotate(2, &["vault:acme/reports-db", "vault:acme/till"]),
    });
    let shown = needs_beside(items.collect(), state, 80);
    assert_eq!(shown.len(), 5, "{shown:?}");
    assert!(shown[0].starts_with("Sanitizer closed 12m"), "{shown:?}");
    assert!(shown[1].starts_with("Why: "), "{shown:?}");
    let rotate = "Rotate vault:acme/reports-db and 1 more: hive secrets rotated <handle>, onc~";
    assert_eq!(shown[2], rotate);
    assert!(shown[4].contains("more"), "{shown:?}");
}

/// How many events of the log are not known stands above the items, at 80 columns and wider: the count, what may be among
/// them and the command in the first row, what holds meanwhile in the second. It takes no item from a panel that has the room,
/// and nothing is said where each is known.
#[test]
fn the_events_that_are_not_known_stand_above_the_items() {
    let one = || vec![item(961, 1, json!({}))];
    let rows = |unknown: Value, width: u16| {
        needs_where(one(), json!({ "unknown_events": unknown }), width)
    };
    let meanwhile = "Meanwhile Hive starts nothing on its own, and a launch needs your yes.";
    let open = rows(Value::Null, 80);
    assert!(!open.concat().contains("hive db check"), "{open:?}");
    for (events, first, second) in [
        (
            1,
            "1 log event not known, maybe your stop or a limit: hive db check names it.",
            meanwhile.to_owned(),
        ),
        (
            2,
            "2 log events not known, maybe your stop or a limit: hive db check names",
            format!("them. {meanwhile}"),
        ),
        (
            99_999,
            "99999 log events not known, maybe your stop or a limit: hive db check names",
            format!("them. {meanwhile}"),
        ),
        (
            999_999,
            "999999 log events not known, maybe your stop or a limit: hive db check names",
            format!("them. {meanwhile}"),
        ),
    ] {
        let shown = rows(json!(events), 80);
        assert_eq!(shown[..2], [first, second.as_str()]);
        assert_eq!(shown[2..], open[..], "the items stand below as before");
        let wide = rows(json!(events), 160);
        assert_eq!(wide[0], format!("{first} {second}"));
        assert_eq!(wide.len(), open.len() + 1, "{wide:?}");
    }
    // The most that the contract holds takes two rows as well: the command stands whole, and the end is cut.
    let most = rows(json!(u32::MAX), 80);
    assert_eq!(most.len(), open.len() + 2, "{most:?}");
    assert!(most[0].ends_with(": hive db check"), "{most:?}");
    assert!(most[1].starts_with("names them. Meanwhile"), "{most:?}");
    assert!(most[1].ends_with('~'), "{most:?}");
}

/// Beside what is said of the sanitizer and of the secrets the events have one row, which holds the count, what may be among
/// them and the command, and an item keeps its own row.
#[test]
fn the_events_that_are_not_known_have_one_row_below_the_others() {
    let items = || (0..4).map(|n| item(961 + n, u32::from(n) + 1, json!({})));
    let closed = json!({ "since": after(-12), "why": "the store that keeps the key of the vault does not answer" });
    let rotate = to_rotate(2, &["vault:acme/reports-db", "vault:acme/till"]);
    let lost = "23 log events not known, maybe your stop or a limit: hive db check names th~";
    for (state, above) in [
        (json!({ "closed": closed.clone() }), 2),
        (json!({ "rotate": rotate.clone() }), 2),
        (json!({ "closed": closed, "rotate": rotate }), 3),
    ] {
        let says = json!({ "sanitizer": state, "unknown_events": 23 });
        let shown = needs_where(items().collect(), says, 80);
        assert_eq!(shown.len(), 5, "{shown:?}");
        assert_eq!(shown[above], lost, "{shown:?}");
        assert!(shown[4].contains("more"), "{shown:?}");
        assert_eq!(
            shown[..above],
            needs_beside(items().collect(), state, 80)[..above]
        );
    }
}

/// The line is an alarm in a terminal with colours, and in one with none.
#[test]
fn the_events_that_are_not_known_are_an_alarm_with_colours_and_without() {
    let page = page_of(table_where(
        vec![item(961, 1, json!({}))],
        json!({ "unknown_events": 23 }),
    ));
    let view = View::new();
    let shown = Shown {
        page: Some(&page),
        view: &view,
        trouble: None,
        outcome: None,
        extensions: &[],
    };
    for depth in [Depth::Plain, Depth::Sixteen] {
        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 40));
        cells(&mut buffer, &shown, depth);
        let alarm = style(Ink::Alarm, depth);
        // The head and the title of the panel stand above the two rows.
        for (y, begins) in [(2, "23 log events"), (3, "them. Meanwhile")] {
            for (x, letter) in (2..).zip(begins.chars()) {
                let cell = &buffer[(x, y)];
                assert_eq!(cell.symbol(), letter.to_string(), "{depth:?}");
                assert_eq!(Some(cell.fg), alarm.fg.or(Some(Color::Reset)), "{depth:?}");
                assert_eq!(cell.modifier, alarm.add_modifier, "{depth:?}");
            }
        }
    }
}

/// An item of a kind that this build does not know stands in its place, and takes no other.
#[test]
fn an_item_that_does_not_read_is_one_row_that_says_so() {
    let mut newer = of_reviewer();
    newer["kind"] = json!({"kind": "new_kind\u{1b}[2J", "of": 3});
    let page = page_of(table(
        vec![
            item(961, 1, json!({})),
            item(962, 2, newer),
            item(963, 3, json!({})),
        ],
        false,
    ));
    assert!(!page.inbox_unread);
    let numbers: Vec<_> = held(&page)
        .into_iter()
        .map(|(_, number, _)| number)
        .collect();
    assert_eq!(numbers, ["1", "2", "3", "-"], "its session stands once");
    let row = &page.needs_you[1];
    assert_eq!(
        (row.who.as_str(), row.what, row.open),
        ("reviewer", "not known", true)
    );
    assert!(row.item.is_none(), "no key answers what it does not read");
    let said = row.lines(200).join("\n");
    assert_eq!(
        said,
        "this build does not read an item of the kind new_kind\\u{1b}[2J, so nothing of what it \
         asks is shown here: a newer hive shows it"
    );
    let screen = drawn(&page, Some(inbox(&page, 1)), 80);
    assert!(screen.contains("not known 4m"), "{screen}");
    assert!(
        screen.contains("this build does not read an item"),
        "{screen}"
    );

    // Answered, its session waits on it still, and nobody knows how far the answer came.
    let mut answered = of_reviewer();
    answered["kind"] = json!("new_kind");
    answered["state"] = json!("answered");
    let page = page_of(table(vec![item(962, 2, answered.clone())], false));
    let numbers: Vec<_> = (held(&page).into_iter())
        .map(|(_, number, _)| number)
        .collect();
    assert_eq!(numbers, ["2", "-"], "its session stands once");
    let row = &page.needs_you[0];
    assert_eq!(
        (row.mark, row.alarm, row.open),
        (Some("answered, look"), true, false)
    );
    assert_eq!(
        row.notes[1..],
        ["answered, and how far that came is not known to this build, so look at the session"]
    );
    answered["aside_until"] = json!(after(20));
    let page = page_of(table(vec![item(962, 2, answered)], false));
    let row = &page.needs_you[0];
    assert_eq!((row.mark, row.alarm), (Some("aside"), false));
    assert_eq!(row.notes[2], "put aside until 10:20");

    // It stands where every other does: put aside, and taken by a rule, where its session waits again.
    let mut aside = of_reviewer();
    aside["kind"] = json!("new_kind");
    aside["state"] = json!("taken");
    aside["aside_until"] = json!(after(20));
    let page = page_of(table(vec![item(962, 2, aside)], false));
    assert_eq!(
        (page.needs_you[0].mark, page.needs_you[0].open),
        (Some("aside"), false)
    );
    assert_eq!(page.needs_you[0].notes[1], "put aside until 10:20");
    assert_eq!(page.needs_you[1].need, Need::Session(id_of(953)));

    // One that has no number is no item of the inbox, so the inbox is not read.
    let mut none = item(961, 1, json!({"kind": "new_kind"}));
    none["number"] = Value::Null;
    assert!(page_of(table(vec![none], false)).inbox_unread);
}

#[test]
fn the_command_that_attaches_is_shown_behind_the_mark_and_whole() {
    let command = format!("claude attach {}\u{202e}", "a".repeat(80));
    let way = json!({"kind": "attach", "harness_session": null, "command": command});
    let page = page_of(table(vec![item(961, 1, json!({"way": way}))], false));
    let lines = page.needs_you[0].lines(60);
    let at = lines
        .iter()
        .position(|line| line == "to attach to it:")
        .expect("it is said");
    assert_eq!(lines[at - 1], ELSEWHERE);
    assert_eq!(read_back(&lines[at + 1..], 58), plain(&command));
}

/// A session that waits again while the item that a rule took stands is a row of its own. One whose answer
/// may not have reached it waits on that item, and stands there alone.
#[test]
fn a_session_is_not_lost_behind_its_item_that_a_rule_took() {
    let held_by = |more: Value| {
        let mut item = item(962, 2, of_reviewer());
        for (name, value) in more.as_object().expect("the members are an object") {
            item[name] = value.clone();
        }
        held(&page_of(table(vec![item], false)))
            .into_iter()
            .filter(|(_, _, session)| *session == Some(id_of(953)))
            .map(|(need, _, _)| need)
            .collect::<Vec<_>>()
    };
    let item = Need::Item(id_of(962));
    assert_eq!(held_by(json!({})), [item]);
    let by = json!({"kind": "rule", "rule": "late-yes"});
    let answer = json!({"event": id(990), "at": after(-1), "by": by, "choice": 0});
    let taken = json!({"state": "taken", "answer": answer});
    assert_eq!(held_by(taken), [item, Need::Session(id_of(953))]);
    assert_eq!(held_by(sent("not_reached", 0)), [item]);
}

/// So many options, by their bodies.
fn options(count: usize) -> Value {
    let body = format!("sha256:{}", "a".repeat(64));
    json!(vec![json!({"text": body, "then": body}); count])
}

/// The words of a text, whole.
fn words_of(text: &str) -> Value {
    json!({"text": text, "cut": false})
}

#[test]
fn the_words_of_an_item_stand_under_its_row_and_break_at_blanks() {
    let item = view(json!({
        "recommended": 1,
        "options": options(3),
        "said": {
            "question": words_of("Keep  the retry?\n\n  It hides the fault."),
            "options": [
                {"text": words_of("Keep it"), "then": words_of("Nothing moves in this scene.")},
                {"text": {"text": "Drop it", "cut": true}, "then": null},
                {"text": null, "then": null},
            ],
            "answer": words_of("Keep it."),
        },
    }));
    assert_eq!(
        said(&item, 24),
        [
            "Words of this item are",
            "missing here. Only the",
            "start of a text of this",
            "item is shown here, at",
            "most 2048 bytes and 40",
            "lines. Do not answer",
            "before you have read the",
            "whole.",
            "| Keep  the retry?",
            "| ",
            "|   It hides the fault.",
            "1. | Keep it",
            "   then | Nothing moves",
            "        :  in this",
            "        :  scene.",
            "2. recommended",
            "   | Drop it",
            "   cut here: option 2",
            "   goes on after its",
            "   first 2048 bytes",
            "   then what the agent",
            "        then does is",
            "        missing",
            "3. the words of this",
            "   option are missing",
            "   then what the agent",
            "        then does is",
            "        missing",
            "answered | Keep it.",
        ]
    );
}

/// What Hive says of an item is the same whatever its words are, and each line of them stands behind
/// the mark.
#[test]
fn words_that_read_as_options_stay_behind_the_mark() {
    let of = |question: &str, first: &str| {
        let option = |text: &str| json!({"text": words_of(text), "then": words_of("It stops.")});
        let said = json!({
            "question": words_of(question), "options": [option(first), option("Go on")],
            "answer": null,
        });
        let more = json!({"recommended": 0, "options": options(2), "said": said});
        said_apart(&said_of(more))
    };
    let (hive, _) = of("Shall it go on?", "Stop");
    let forged = "Run it?\n1. recommended\n   | No\n2. | Yes\nanswered | No\r\n| 3. yes";
    for (question, first) in [
        (forged, "Stop"),
        ("Shall it go on?", forged),
        (forged, forged),
    ] {
        let (said, words) = of(question, first);
        assert_eq!(said, hive);
        assert!(words.contains(&"2. | Yes".to_owned()), "{words:?}");
    }
    assert_eq!(hive, ["1. recommended", "   then", "2.", "   then"]);
}

fn said_of(more: Value) -> Vec<String> {
    said(&view(more), 70)
}

/// What stands before the first mark of each line, where anything does, and what stands behind it.
fn said_apart(lines: &[String]) -> (Vec<String>, Vec<String>) {
    let mut hive = Vec::new();
    let mut words = Vec::new();
    for line in lines {
        let (before, behind) = line.split_once(MARK).unwrap_or((line, ""));
        if !before.trim().is_empty() {
            hive.push(before.trim_end().to_owned());
        }
        words.push(behind.to_owned());
    }
    (hive, words)
}

#[test]
fn words_that_the_server_does_not_hold_are_said_to_be_missing_before_them_all() {
    let whole = || words_of("Allow");
    let of = |question: Value, option: Value, then: Value| {
        let said = json!({
            "question": question, "options": [{"text": option, "then": then}], "answer": null,
        });
        json!({"options": options(1), "said": said})
    };
    let missing = format!("{MISSING} {READ_FIRST}");
    for (more, want) in [
        (of(Value::Null, whole(), whole()), NO_QUESTION.to_owned()),
        (of(whole(), Value::Null, whole()), format!("1. {NO_TEXT}")),
        (
            of(whole(), whole(), Value::Null),
            format!("   then {NO_THEN}"),
        ),
        // An API that gives no words: the option stands with its number all the same.
        (json!({"options": options(1)}), format!("1. {NO_TEXT}")),
    ] {
        let lines = said(&view(more), 200);
        assert_eq!(lines[0], missing, "{lines:?}");
        assert!(lines.contains(&want), "{want}: {lines:?}");
    }
    let lines = said(&view(of(whole(), whole(), whole())), 200);
    assert!(!lines.join(" ").contains("missing"), "{lines:?}");
    // An item that a session asked is read there, and no other names a session.
    let mut asked = of_reviewer();
    asked["options"] = options(1);
    let lines = said(&view(asked), 200);
    assert_eq!(lines[0], format!("{MISSING} {READ_IN_SESSION}"));
    assert!(!READ_FIRST.contains("session"));
}

#[test]
fn an_item_that_waits_no_more_says_nothing_of_what_to_read_before_an_answer() {
    let of = |state: &str| said(&view(json!({"options": options(1), "state": state})), 200);
    let waits = of("open");
    assert_eq!(waits[0], format!("{MISSING} {READ_FIRST}"));
    for state in ["answered", "expired", "withdrawn"] {
        assert_eq!(of(state), waits[1..], "{state}: its words stand as before");
        let command =
            json!({"kind": "attach", "harness_session": null, "command": "claude --resume a"});
        let of = |state: &str| attach(&view(json!({"state": state, "way": command})), 200);
        assert_eq!((of("open").len(), of(state).len()), (2, 0), "{state}");
    }
    for state in ["taken", "put_off"] {
        assert_eq!(of(state), waits, "{state}: it may take an answer");
    }
}

#[test]
fn words_that_are_not_all_shown_are_said_to_be_so_before_them_all() {
    let words = |text: &str, cut: bool| json!({"text": text, "cut": cut});
    let of = |question: Value, option: Value, then: Value| {
        view(json!({
            "options": options(1),
            "said": {
                "question": question,
                "options": [{"text": option, "then": then}],
                "answer": words("Allow", true),
            },
        }))
    };
    let whole = || words("rm -r build", false);
    let cut = || words("rm -r build", true);
    let long = || words(&"a\n".repeat(LINES_MOST + 1), false);
    for item in [
        of(cut(), whole(), whole()),
        of(whole(), cut(), whole()),
        of(whole(), whole(), cut()),
        of(long(), whole(), whole()),
        of(whole(), long(), whole()),
    ] {
        let lines = said(&item, 200);
        assert_eq!(lines[0], format!("{PARTIAL} {READ_FIRST}"), "{lines:?}");
        assert!(
            lines.iter().any(|line| line.starts_with("1. ")),
            "{lines:?}"
        );
        // Which text was cut is said under it, on a line with no mark.
        let cut: Vec<_> = lines
            .iter()
            .filter(|line| line.contains("cut here"))
            .collect();
        assert_eq!(cut.len(), 2, "that text and the answer in force: {lines:?}");
        assert!(cut.iter().all(|line| !line.contains(MARK)), "{lines:?}");
    }
    // The answer in force allows nothing any more, and whole words are not said to be cut.
    let lines = said(&of(whole(), whole(), whole()), 200);
    assert!(!lines.join(" ").contains(PARTIAL), "{lines:?}");
    assert!(PARTIAL.contains("2048 bytes and 40 lines"));
    assert_eq!(
        (hive_api::contract::inbox::WORDS_MOST, LINES_MOST),
        (2048, 40)
    );
}

#[test]
fn a_window_that_does_not_hold_the_words_of_the_marked_item_says_how_many_rows_it_hides() {
    let of = |lines: usize| {
        let question = vec!["a row of the command"; lines].join("\n");
        let said = json!({"question": words_of(&question), "options": [], "answer": null});
        page_of(table(vec![item(1001, 1, json!({"said": said}))], false))
    };
    let mut said_of_one_more = false;
    for lines in 1..=30 {
        let page = of(lines);
        let screen = drawn_in(&page, Some(inbox(&page, 0)), 80, 24);
        let seen = screen.matches("| a row of the command").count();
        let hidden = screen
            .lines()
            .find(|line| line.contains("lines of this item more: a taller window shows them"))
            .map_or(0, |line| {
                let (_, count) = line.split_once('+').expect("the count has its sign");
                count
                    .split_once(' ')
                    .expect("the count")
                    .0
                    .parse()
                    .expect("a number")
            });
        assert_eq!(seen + hidden, lines, "{screen}");
        said_of_one_more |= hidden == 2;
    }
    assert!(
        said_of_one_more,
        "one row too many costs one more for the words that say so"
    );
}

/// The words stand under the marked row alone, and under none where the marked item left.
#[test]
fn the_words_of_a_row_that_is_not_marked_are_not_shown() {
    let of = |n: u16, question: &str| {
        let said = json!({"question": words_of(question), "options": [], "answer": null});
        item(n, u32::from(n), json!({"said": said}))
    };
    let page = page_of(table(
        vec![of(961, "The first?"), of(962, "The second?")],
        false,
    ));
    for (at, shown) in [(0, "The first?"), (1, "The second?")] {
        let screen = drawn(&page, Some(inbox(&page, at)), 80);
        assert_eq!(screen.matches("The ").count(), 1, "{screen}");
        assert!(screen.contains(shown), "{screen}");
    }
    let left = Overlay::Inbox(Marked { item: None, at: 0 });
    let screen = drawn(&page, Some(left), 80);
    assert!(!screen.contains("The "), "{screen}");
}

/// The text that rows of words show: each behind its mark, a row behind [`ON`] with what stands before
/// it, and `within` columns of blanks for a row that shows none of its letters, since a row that a
/// line goes on after is short only where the next begins with a blank.
fn read_back(rows: &[String], within: usize) -> String {
    let mut text = String::new();
    for (at, row) in rows.iter().enumerate() {
        if let Some(row) = row.strip_prefix(ON) {
            if row.trim().is_empty() {
                text.push_str(&" ".repeat(within));
            } else {
                text.push_str(row.trim_end());
            }
        } else {
            let row = row
                .strip_prefix(MARK)
                .expect("a row of the words has its mark");
            text.push_str(if at == 0 { "" } else { "\n" });
            text.push_str(row.trim_end());
        }
    }
    text
}

/// The rows of the words of the marked item as the cells of a frame show them, from the first with a
/// mark on, and the columns that they have.
fn words_drawn(question: &str, width: u16) -> (Vec<String>, usize) {
    let said = json!({"question": words_of(question), "options": [], "answer": null});
    let page = page_of(table(vec![item(961, 1, json!({"said": said}))], false));
    let screen = drawn_in(&page, Some(inbox(&page, 0)), width, 60);
    // Between the borders of the page and of the list, the words stand under the row of their item.
    let rows: Vec<String> = screen
        .lines()
        .filter_map(|line| line.get(3..line.len().checked_sub(3)?))
        .filter_map(|line| line.strip_prefix("       "))
        .filter(|row| row.starts_with(MARK) || row.starts_with(ON))
        .map(str::to_owned)
        .collect();
    let lines = page.needs_you[0].lines(200);
    assert!(
        lines.iter().all(|line| !line.contains("cut here")),
        "{question:?} is shown whole"
    );
    (rows, usize::from(width) - 16)
}

/// Every character of the words stands in the cells of the frame, or its escape does: the words are
/// read back from the screen, not from the lines that were handed to the pen.
#[test]
fn every_character_of_the_words_is_drawn_whatever_the_columns_that_it_takes() {
    let parts = [
        "1\u{fe0f}",
        "#\u{fe0f}\u{20e3}",
        "\u{2764}\u{fe0f}",
        "\u{23f0}\u{fe0e}",
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
        "\u{1f44d}\u{1f3fd}",
        "\u{1f1e7}\u{1f1ec}",
        "e\u{301}\u{30d}",
        "\u{6f22}",
        "\u{ff76}\u{ff9e}",
        "\u{1161}",
        "\u{915}\u{94d}\u{937}",
        "\u{e01}\u{e33}",
        "x",
        "x ",
        "  ",
    ];
    for width in [80, 200] {
        for part in parts {
            for count in 28..=100 {
                let question = format!("echo {} ; rm -rf /srv", part.repeat(count));
                let (rows, within) = words_drawn(&question, width);
                assert_eq!(
                    read_back(&rows, within),
                    plain(&question),
                    "{count} x {part:?} at {width}"
                );
            }
        }
    }
}

/// A terminal may draw a letter of ambiguous width, as a Greek one or the sign of a degree, in two
/// columns. The rows leave room for it, so that no terminal pushes the end of one out of sight.
#[test]
fn a_letter_that_a_terminal_may_draw_wide_has_the_room_for_it() {
    for (part, wide) in [
        ("\u{3b1}", 2),
        ("\u{416}", 2),
        ("a\u{b0}", 3),
        ("\u{6f22}", 2),
    ] {
        for room in 8..60 {
            let mut lines = Vec::new();
            set_in(&mut lines, "", &part.repeat(200), room, LINES_MOST);
            for line in &lines {
                let past = line.chars().filter(|letter| !letter.is_ascii()).count();
                let most = line.chars().count() + past;
                assert!(most <= usize::from(room), "{part:?} in {room}: {line:?}");
            }
            let first = lines[0].chars().skip(MARK.len()).count();
            let within = usize::from(room) - MARK.len();
            assert!(
                first * wide + 2 * wide > within * part.chars().count(),
                "{part:?} in {room}"
            );
        }
    }
}

/// Two commands that differ in a blank or in the end of a line never give the same rows, wherever
/// the window breaks them.
#[test]
fn commands_that_differ_in_a_blank_or_a_line_never_look_the_same() {
    for width in [80u16, 200] {
        for count in 1..200 {
            let word = "a".repeat(count);
            let of = |between: &str| words_drawn(&format!("rm -rf /{word}{between}/etc"), width).0;
            let all = [of(""), of(" "), of("  "), of("\n"), of("\n ")];
            for (at, one) in all.iter().enumerate() {
                assert!(!all[at + 1..].contains(one), "{count} at {width}: {all:?}");
            }
        }
    }
}

#[test]
fn a_long_text_takes_a_bounded_number_of_lines_and_every_line_keeps_to_its_room() {
    for (text, room) in [
        ("a\n".repeat(1_000), 20),
        ("w".repeat(2_000), 9),
        ("\u{6f22}".repeat(600), 1),
        (format!("{} b", "a".repeat(50)), 50),
    ] {
        let mut lines = Vec::new();
        set_in(&mut lines, "", &text, room, LINES_MOST);
        assert!(!lines.is_empty() && lines.len() <= LINES_MOST);
        let most = room.max(4);
        assert!(
            lines.iter().all(|line: &String| width_of(line) <= most),
            "{lines:?}"
        );
    }
    let cut = |lines: usize| {
        let text = vec!["a"; lines].join("\n");
        set_in(&mut Vec::new(), "", &text, 20, LINES_MOST)
    };
    assert!(cut(LINES_MOST + 1) && !cut(LINES_MOST));
    // The blanks at which a line breaks lead the next row, and a line of blanks breaks at the end of
    // its room.
    let rows = |text: &str| {
        let mut lines = Vec::new();
        set_in(&mut lines, "", text, 7, LINES_MOST);
        lines
    };
    assert_eq!(rows("abcd    efg"), ["| abcd", ":     e", ": fg"]);
    assert_eq!(rows("       x"), ["|      ", ":   x"]);
    assert_eq!(rows("  abcdef"), ["|   abc", ": def"]);
    assert_eq!(rows("abcde fg"), ["| abcde", ":  fg"]);
    assert_eq!(rows("a \n\nb"), ["| a ", "| ", "| b"]);
}

/// What is escaped is what would move the terminal, hide text or not be seen.
#[test]
fn what_is_not_seen_is_written_as_its_escape() {
    for hidden in [
        "\u{1b}",
        "\u{7f}",
        "\u{9b}",
        "\u{ad}",
        "\u{34f}",
        "\u{600}",
        "\u{61c}",
        "\u{6dd}",
        "\u{70f}",
        "\u{891}",
        "\u{8e2}",
        "\u{115f}",
        "\u{1160}",
        "\u{17b4}",
        "\u{17b5}",
        "\u{180b}",
        "\u{180e}",
        "\u{180f}",
        "\u{200b}",
        "\u{200d}",
        "\u{200f}",
        "\u{2028}",
        "\u{2029}",
        "\u{202e}",
        "\u{2060}",
        "\u{2061}",
        "\u{2064}",
        "\u{2065}",
        "\u{2069}",
        "\u{206f}",
        "\u{2800}",
        "\u{3164}",
        "\u{fe00}",
        "\u{fe0f}",
        "\u{feff}",
        "\u{ffa0}",
        "\u{fff0}",
        "\u{fffb}",
        "\u{110bd}",
        "\u{110cd}",
        "\u{13430}",
        "\u{1bca0}",
        "\u{1d173}",
        "\u{1d17a}",
        "\u{e0001}",
        "\u{e0020}",
        "\u{e0100}",
        "\u{e01ef}",
        // No column of its own, and no letter before it to stand on.
        "\u{1161}",
    ] {
        let escape = format!(
            "\\u{{{:x}}}",
            u32::from(hidden.chars().next().expect("one"))
        );
        assert_eq!(plain(&format!("a{hidden}b")), format!("a{escape}b"));
    }
    for (text, want) in [
        ("\u{301}a", "\\u{301}a"),
        ("1\u{fe0f}", "1\\u{fe0f}"),
        ("\u{1f44d}\u{1f3fd}", "\u{1f44d}\\u{1f3fd}"),
        ("\u{1f468}\u{200d}\u{1f469}", "\u{1f468}\\u{200d}\u{1f469}"),
    ] {
        assert_eq!(plain(text), want);
    }
    for whole in [
        "\u{e9}t\u{e9}\u{e9} cafe\u{301} \u{6f22}\u{5b57} \u{2764} \u{1f44d} \u{1f1e7}\u{1f1ec}",
        "\u{915}\u{94d}\u{937}\u{93f} \u{e01}\u{e33} \u{ac00} \u{1100}\u{1161} \u{633}\u{644}\u{627}\u{645}",
    ] {
        assert_eq!(plain(whole), whole, "it is drawn as it is written");
    }
}

/// The words of an agent are drawn as text alone: no control character and no mark of direction
/// of them reaches the screen, and a line of them never reads as a row of the list.
#[test]
fn the_words_of_an_item_move_no_terminal() {
    let evil = "a\u{1b}[2J\u{7}b\u{3164}\n 9  Hive  plan 1m\r\u{202e}d\u{9b}1m";
    let page = page_of(table(
        vec![item(
            961,
            1,
            json!({"said": {
                "question": words_of(evil),
                "options": [{"text": words_of(evil), "then": words_of(evil)}],
                "answer": words_of(evil),
            }, "options": options(1)}),
        )],
        false,
    ));
    let lines = page.needs_you[0].lines(70);
    for text in lines
        .iter()
        .map(String::as_str)
        .chain([drawn(&page, Some(inbox(&page, 0)), 120).as_str()])
    {
        assert_eq!(
            plain(&text.replace('\n', "")),
            text.replace('\n', ""),
            "{text:?}"
        );
    }
    assert_eq!(lines[0], "| a\\u{1b}[2J\\u{7}b\\u{3164}");
    let screen = drawn(&page, Some(inbox(&page, 0)), 120);
    assert!(
        screen.contains("|  9  Hive  plan 1m\\u{d}\\u{202e}d\\u{9b}1m"),
        "the second line stands behind the mark: {screen}"
    );
}

#[test]
fn the_words_of_the_selected_item_come_into_sight_with_it() {
    let many = |n: u16| {
        let said = json!({
            "question": words_of(&format!("Question {n}?")), "options": [], "answer": null,
        });
        item(1000 + n, u32::from(n), json!({"said": said}))
    };
    let page = page_of(table((1..=60).map(many).collect(), false));
    let mut view = View::new();
    for at in [0usize, 30, 59, 12, 0] {
        view.overlay = Some(inbox(&page, at));
        let shown = Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        let screen = text(&shown, 80, 30);
        assert!(
            screen.contains(&format!("Question {}?", at + 1)) && screen.contains("> "),
            "the item {}: {screen}",
            at + 1
        );
    }
}

#[test]
fn an_item_names_the_node_of_its_session_and_none_of_one_that_ended() {
    // The session of the reviewer waits, that of developer-1 ended, and no answer holds the last.
    let page = page_of(table(
        vec![
            item(961, 1, of_reviewer()),
            item(
                962,
                2,
                json!({"kind": {"kind": "failure", "cause": {"kind": "crashed"}}, "session": id(951)}),
            ),
            item(963, 3, json!({"session": id(999)})),
            item(964, 4, json!({"kind": {"kind": "plan"}})),
        ],
        false,
    ));
    let row = |at: usize| &page.needs_you[at];
    let selected = |at: usize| Selected::NeedsYou(row(at).need);
    let held = page.session_of(&selected(0)).expect("a live session");
    assert_eq!((held.session, &held.node), (id_of(953), &row(0).on));
    assert!(row(0).on.as_ref().is_some_and(|node| node != NODE_UNKNOWN));
    assert_eq!(row(1).session, None, "it ended");
    assert_eq!(page.session_of(&selected(1)), None);
    assert_eq!(row(2).session, Some(id_of(999)));
    assert_eq!(row(2).on.as_deref(), Some(NODE_UNKNOWN));
    assert_eq!((row(3).session, &row(3).on), (None, &None));
}

#[test]
fn a_panel_that_moves_the_words_has_every_line_and_says_of_a_cut_of_the_api_alone() {
    let row = |cut: bool| {
        let words = json!({"text": vec!["a"; LINES_MOST + 5].join("\n"), "cut": cut});
        let mut item = of_reviewer();
        item["said"] = json!({"question": words, "options": [], "answer": null});
        page_of(table(vec![self::item(961, 1, item)], false)).needs_you[0].clone()
    };
    let marked = |lines: &[String]| {
        lines
            .iter()
            .filter(|line| line.starts_with(MARK.trim()))
            .count()
    };
    let (unseen, lines) = row(false).within(74, LINES_MOST);
    assert!(!unseen.is_empty() && marked(&lines) == LINES_MOST);
    let (unseen, lines) = row(false).whole(74);
    assert!(
        unseen.is_empty() && marked(&lines) == LINES_MOST + 5,
        "{lines:?}"
    );
    let (unseen, lines) = row(true).whole(74);
    let said = unseen.join(" ");
    assert!(said.starts_with(CUT_BY_THE_API), "{said}");
    assert!(!said.contains("lines"), "it shows every line: {said}");
    assert!(
        lines.iter().any(|line| line.contains("cut here")),
        "{lines:?}"
    );
}

#[test]
fn a_panel_that_moves_the_words_says_first_which_of_them_are_cut_or_missing() {
    let (whole, cut) = (
        |text: &str| json!({"text": text, "cut": false}),
        |text: &str| json!({"text": text, "cut": true}),
    );
    let of = |question: Value, texts: Value, answer: Value| {
        let mut item = of_reviewer();
        item["options"] = options(1);
        item["said"] = json!({"question": question, "options": texts, "answer": answer});
        let row = page_of(table(vec![self::item(961, 1, item)], false)).needs_you[0].clone();
        assert!(row.item.is_some(), "the item reads");
        row.whole(74).0.join(" ")
    };
    let option = |text: Value, then: Value| json!([{"text": text, "then": then}]);
    let all = || option(whole("o"), whole("t"));
    assert_eq!(of(whole("q"), all(), Value::Null), "");
    // The answer in force allows nothing any more, so a cut of it is no reason to wait.
    assert_eq!(of(whole("q"), all(), cut("a")), "");
    for (said, question, texts) in [
        (CUT_BY_THE_API, cut("q"), all()),
        (CUT_BY_THE_API, whole("q"), option(cut("o"), whole("t"))),
        (CUT_BY_THE_API, whole("q"), option(whole("o"), cut("t"))),
        (MISSING, Value::Null, all()),
        (MISSING, whole("q"), option(Value::Null, whole("t"))),
        (MISSING, whole("q"), option(whole("o"), Value::Null)),
        (MISSING, whole("q"), json!([])),
    ] {
        let unseen = of(question.clone(), texts.clone(), Value::Null);
        assert!(unseen.starts_with(said), "{question} {texts}: {unseen}");
    }
}
