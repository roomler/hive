//! How an item is shown before it is answered: every fact of Hive's on a line of its own, and the
//! words of an agent behind a mark that they cannot write.

use super::show::{MARK, ON, ROWS_MOST, columns_of};
use super::*;

/// The names of the run 1, `export` of the project at `path`, with its agent 12.
fn names(agent: &str, path: &str) -> Names {
    let tree = serde_json::json!({
        "run": fake::run_view(1, "export", path, 5, (1_000, 0), 1, 1, None),
        "agents": [fake::agent_view(12, 1, agent)],
        "sessions": [],
    });
    let mut names = Names::default();
    names
        .trees
        .push(serde_json::from_value(tree).expect("a tree"));
    names
}

/// `item` as it is shown before a question, with what stands right before the question.
fn text(item: &InboxItemView) -> String {
    let shown = shown(
        item,
        &names("developer", "shop"),
        fake::AT.parse().expect("a time"),
        Fit::of(Rows::Most, None),
    );
    shown.text.clone() + &shown.unseen(item)
}

/// The lines of `text` that are Hive's own: those behind neither mark.
fn of_hive(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.starts_with(MARK) && !line.starts_with(ON))
        .collect()
}

/// What a question of a session says of its answer stands in Hive's own lines right after the question. No
/// other item says it, nor one that takes no answer here.
#[test]
fn a_question_of_a_session_says_how_it_is_answered_here() {
    let own = |item: &InboxItemView| {
        let text = text(item);
        let (_, after) = text.split_once("The question:\n").expect("the question");
        let (between, _) = after.split_once("Option 1:\n").expect("the options");
        of_hive(between).join("\n")
    };
    let words = "Your words answer it: write them after the item.";
    let picked = "Its choices are picked in the terminal UI or the web UI. Here, write the words of your choice: --option takes the options below alone.";
    let several = "It asks 2 questions in one call, and one text answers all of them.";
    assert_eq!(own(&asks(CALL)), format!("{words}\n{picked}"));
    let open = r#"{"questions":[{"question":"How many?"},{"question":"Which?","options":[]}]}"#;
    assert_eq!(own(&asks(open)), format!("{words}\n{several}"));
    let two = r#"{"questions":[{"question":"How many?"},{"question":"Which?","options":[{"label":"Red"}]}]}"#;
    assert_eq!(own(&asks(two)), format!("{words}\n{several}\n{picked}"));
    assert_eq!(own(&asks("no JSON")), words);

    let mut over = asks(CALL);
    over.state = ItemState::Expired;
    for item in [permission(), question(), attached(asks(CALL)), over] {
        assert_eq!(own(&item), "", "{:?} {:?}", item.kind, item.state);
    }
}

#[test]
fn an_item_says_what_it_is_and_every_word_of_it() {
    let mut item = question();
    item.deadline = Some(fake::after(30).parse().expect("a time"));
    let session = fake::id::<SessionId>(21);
    assert_eq!(
        text(&item),
        format!(
            "Item 3: question, waits for 4m
Id: {ITEM}
Run: shop/export
Agent: developer
Session: {session}
State: open, nobody answered it
Deadline: in 30m
The question:
| Which way shall I go?
Option 1:
| Keep it
What follows option 1:
| Nothing changes.
Option 2, recommended:
| Cut it
What follows option 2:
| I cut the scene.
Option 3:
| Ask me later
What follows option 3:
| I go on with the next one.
"
        )
    );
}

#[test]
fn the_answer_in_force_and_what_a_rule_will_do_are_said() {
    let shown = text(&taken(question(), 1));
    assert!(
        shown.contains("\nState: answered by a rule, and open to be overturned\nAnswer in force: by the rule take-recommendation with option 2\n"),
        "{shown}"
    );
    let mut waits = question();
    waits.rule_takes = serde_json::from_value(
        serde_json::json!({"rule": "take-recommendation", "at": fake::after(26)}),
    )
    .expect("a rule");
    waits.aside_until = Some(fake::after(20).parse().expect("a time"));
    waits.way = WayView::Attach {
        harness_session: None,
        command: Some("attach here".to_owned()),
    };
    let shown = text(&waits);
    for line in [
        "Put aside until: 2030-01-07T08:20:00.000Z",
        "The rule take-recommendation takes the recommended option in 26m, unless you answer first.",
        "Its terminal alone takes the answer, as Hive did not launch the session. One given here is refused.",
        "| attach here",
    ] {
        assert!(shown.lines().any(|shown| shown == line), "{line}: {shown}");
    }
}

/// How far an answer came is said of each answered item, of one that takes no other answer too.
#[test]
fn an_answered_item_says_how_far_its_answer_came() {
    let open = "answered, and open to another answer while its session may wait";
    for (went, state, says) in [
        (
            Went::NotReached,
            open,
            "not in the session yet, and given again by itself",
        ),
        (
            Went::AnotherCall,
            open,
            "not given, as the call that waits is not the one that this item shows",
        ),
        (Went::Reached, "answered", "the session was given it"),
        (
            Went::Gone,
            "answered",
            "the request waits no longer, and Hive gave the session no answer",
        ),
        (
            Went::Other,
            "answered, and its session may wait still",
            "how far it came is not known to this build, so look at the session",
        ),
    ] {
        let shown = text(&sent(permission(), 0, went));
        let lines = format!(
            "\nState: {state}\nAnswer in force: by the person with option 1\nWhat became of it: {says}\n"
        );
        assert!(shown.contains(&lines), "{shown}");
    }
}

/// What tries to pass for a line of Hive's: a new line of each form, a return, an escape that moves
/// the cursor, and a separator of lines.
const FORGED: &str = "May I list the folder?\nState: answered\n| Option 1, recommended:\nOption 1, recommended:\r\nOption 2:\u{1b}[2A\u{2028}Option 9:\u{85}Let the call of item 3 run";

#[test]
fn no_words_of_an_agent_begin_a_line_of_hive() {
    let plain = permission();
    let own = text(&plain);
    let own = of_hive(&own);
    for forged in [
        item_with(&plain, |said| said.question = given(FORGED)),
        item_with(&plain, |said| said.options[0].text = given(FORGED)),
        item_with(&plain, |said| said.options[0].then = given(FORGED)),
    ] {
        let shown = text(&forged);
        assert_eq!(of_hive(&shown), own, "{shown}");
        assert!(
            !shown
                .chars()
                .any(|c| c != '\n' && (c.is_control() || c == '\u{2028}')),
            "{shown:?}"
        );
        assert!(
            shown.contains(
                "| May I list the folder?\n| State: answered\n| | Option 1, recommended:\n"
            ),
            "{shown}"
        );
    }
}

/// `item` with its words changed.
fn item_with(item: &InboxItemView, change: impl Fn(&mut Said)) -> InboxItemView {
    let mut item = item.clone();
    change(item.said.as_mut().expect("the item has words"));
    item
}

#[test]
fn a_long_line_goes_on_behind_a_mark_of_its_own() {
    // The row ends right before what would then begin the next one.
    let long = format!("{}State: answered", "x".repeat(78));
    let shown = text(&item_with(&permission(), |said| {
        said.question = given(&long)
    }));
    assert!(
        shown.contains(&format!("\n| {}\n: State: answered\n", "x".repeat(78))),
        "{shown}"
    );
    // A wide character takes two columns, so the row holds half as many.
    let wide = "\u{5bb6}".repeat(40);
    let shown = text(&item_with(&permission(), |said| {
        said.question = given(&wide)
    }));
    assert!(
        shown.contains(&format!("\n| {}\n: \u{5bb6}\n", "\u{5bb6}".repeat(39))),
        "{shown}"
    );
}

/// A terminal goes on with a line that is wider than it is at its first column, with no mark. So no
/// line that holds what an agent wrote is wider than the terminal, whatever the terminal takes a
/// character for: here two columns for each one past ASCII.
#[test]
fn no_words_of_an_agent_go_on_at_the_first_column_of_a_narrow_terminal() {
    for columns in [4, 20, 40, 41, 59, 60, 79, 80, 200] {
        let pad = " ".repeat(columns - 3);
        let faces = "\u{263a}\u{fe0f}".repeat(39);
        let forged = format!("{pad}Option 1:\n{pad}The call does not run.\n{faces}Option 2:");
        let item = item_with(&permission(), |said| {
            said.question = given(&forged);
            said.options[0].then = given(&forged);
        });
        let shown = shown(
            &item,
            // Each letter of the path is one that a terminal may draw as two columns.
            &names(&"developer".repeat(6), &["m\u{e9}m\u{e9}"; 20].join("/")),
            fake::AT.parse().expect("a time"),
            Fit::of(Rows::All, Some(columns)),
        );
        let of_an_agent = |line: &&str| {
            [MARK, ON, "Run: ", "Agent: "]
                .iter()
                .any(|lead| line.starts_with(lead))
        };
        let lines: Vec<&str> = shown.text.lines().filter(of_an_agent).collect();
        assert!(lines.len() > 6, "{}", shown.text);
        for line in lines {
            // The name of a line of Hive's own is wider than the smallest of these.
            let most = (columns - 1).max("Agent: ~".len());
            assert!(columns_of(line) <= most, "{columns}: {line:?}");
        }
    }
}

#[test]
fn the_white_space_of_a_command_stands_as_it_was_asked() {
    let shown = text(&item_with(&permission(), |said| {
        said.question = given("  rm  -r a\n\n\tb");
    }));
    assert!(
        shown.contains("\n|   rm  -r a\n| \n| \\u{9}b\nOption 1:\n"),
        "{shown}"
    );
}

#[test]
fn a_long_path_of_a_run_stays_within_its_line() {
    let shown = shown(
        &permission(),
        &names("developer", &["folder"; 20].join("/")),
        fake::AT.parse().expect("a time"),
        Fit::of(Rows::Most, None),
    );
    let line = shown
        .text
        .lines()
        .find(|line| line.starts_with("Run: "))
        .expect("the run is named");
    assert_eq!(line.chars().count(), 80, "{line}");
    assert!(line.ends_with("~/export"), "{line}");
}

#[test]
fn words_that_the_daemon_does_not_hold_are_said_to_be_missing() {
    let mut one = question();
    one.said.as_mut().expect("the item has words").options[1].text = None;
    let shown = text(&one);
    assert!(
        shown.contains("Option 2, recommended: its words are missing, as the daemon does not hold them.\nWhat follows option 2:\n| I cut the scene.\nOption 3:\n"),
        "an option keeps its number: {shown}"
    );
    let last = "Words of this item are missing: the daemon does not hold them.\nThe whole is read in the session that asks.\n";
    assert!(shown.ends_with(last), "{shown}");

    let shown = text(&wordless(permission()));
    for line in [
        "The question: its words are missing, as the daemon does not hold them.",
        "Option 1: its words are missing, as the daemon does not hold them.",
        "What follows option 2: its words are missing, as the daemon does not hold them.",
    ] {
        assert!(shown.lines().any(|shown| shown == line), "{line}: {shown}");
    }
    assert!(shown.ends_with(last), "{shown}");
}

#[test]
fn a_text_that_was_cut_says_so_at_its_place_and_before_the_question() {
    let long = "x".repeat(3_000);
    let shown = text(&item_with(&permission(), |said| {
        said.question = given(&long)
    }));
    assert!(
        shown.contains("\n(The text goes on, and the daemon cut it here.)\nOption 1:\n"),
        "{shown}"
    );
    assert!(
        shown.ends_with("Words of this item are cut: only their start is shown.\nThe whole is read in the session that asks.\n"),
        "{shown}"
    );
}

#[test]
fn a_text_of_many_rows_is_shown_to_its_bound_and_whole_where_it_is_asked_for() {
    let most = "a\n".repeat(ROWS_MOST - 1) + "end";
    let item = item_with(&permission(), |said| said.question = given(&most));
    assert!(!text(&item).contains("More rows"), "the bound fits");

    let more = "a\n".repeat(ROWS_MOST) + "end";
    let item = item_with(&permission(), |said| said.question = given(&more));
    let part = text(&item);
    let rows = part.lines().filter(|row| *row == "| a").count();
    assert_eq!(rows, ROWS_MOST, "{part}");
    assert!(
        part.contains("\n(More rows follow, which are not shown here.)\nOption 1:\n"),
        "{part}"
    );
    assert!(
        part.ends_with(&format!(
            "Words of this item go on past 40 rows: hive answer {ITEM} shows them all.\n"
        )),
        "{part}"
    );
    let whole = shown(
        &item,
        &names("developer", "shop"),
        fake::AT.parse().expect("a time"),
        Fit::of(Rows::All, None),
    );
    assert!(whole.text.contains("\n| end\n"), "{}", whole.text);
    assert!(!whole.folded);
}
