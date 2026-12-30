//! What the words of an answer mean for an item, and the time of `--defer`.

use super::*;

fn words(option: Option<u32>, text: &str) -> Words {
    Words {
        option,
        text: text.to_owned(),
    }
}

fn asked(choice: Option<u32>, text: Option<&str>) -> AnswerRequest {
    AnswerRequest {
        choice,
        text: text.map(str::to_owned),
        seen: None,
    }
}

const ALLOW: (&str, &str) = ("allow", "The call runs.");
const DENY: (&str, &str) = ("deny", "The call does not run.");
const ALWAYS: (&str, &str) = ("allow every call", "No call is asked for again.");

#[test]
fn yes_and_no_choose_the_option_of_a_permission_by_its_words_and_never_by_its_place() {
    for (options, yes, no) in [
        (&[ALLOW, DENY][..], 0, 1),
        (&[DENY, ALLOW], 1, 0),
        (&[ALWAYS, DENY, ALLOW], 2, 1),
    ] {
        let item = permission_of(options);
        for (word, place) in [("yes", yes), ("YES", yes), (" no ", no)] {
            assert_eq!(
                body(&item, &words(None, word)),
                Ok(asked(Some(place), None)),
                "{word} to {options:?}"
            );
        }
    }
}

#[test]
fn yes_and_no_choose_nothing_where_no_single_option_says_so() {
    let mut cut = permission();
    let said = cut.said.as_mut().expect("the item has words");
    said.options[0].text.as_mut().expect("words").cut = true;
    for (item, word) in [
        (wordless(permission()), "yes"),
        (wordless(permission_of(&[ALWAYS, ALLOW, DENY])), "no"),
        (cut, "yes"),
        (permission_of(&[ALWAYS, DENY]), "yes"),
        (permission_of(&[ALLOW, ALLOW, DENY]), "yes"),
        (permission_of(&[ALLOW]), "no"),
    ] {
        let refused = body(&item, &words(None, word)).unwrap_err();
        assert_eq!(
            refused,
            format!(
                "Item 3 does not say which of its options is {word}: choose one with --option."
            )
        );
    }
}

/// The daemon offers the refusal alone where it cannot show the call. A yes to such an item is told
/// where the call can be allowed, and not to choose an option that is not there.
#[test]
fn a_yes_to_an_item_that_can_be_refused_alone_says_where_it_is_allowed() {
    for item in [permission_of(&[DENY]), wordless(permission_of(&[DENY]))] {
        let refused = body(&item, &words(None, "yes")).unwrap_err();
        assert_eq!(
            refused,
            "Item 3 offers no yes, as it does not show the whole of what it asks to be allowed: no refuses it here, and it is allowed in the session itself alone."
        );
        assert_eq!(body(&item, &words(None, "no")), Ok(asked(Some(0), None)));
    }
    // An item that offers something else says of its own options what it does not know.
    let refused = body(&permission_of(&[ALWAYS, DENY]), &words(None, "yes")).unwrap_err();
    assert!(refused.contains("choose one with --option"), "{refused}");
}

#[test]
fn a_permission_that_is_not_shown_whole_can_be_refused_and_not_granted() {
    let cut = |text: &dyn Fn(&mut Said) -> &mut Option<hive_api::contract::inbox::Words>| {
        let mut item = permission();
        let said = item.said.as_mut().expect("the item has words");
        text(said).as_mut().expect("the words are given").cut = true;
        item
    };
    let without = |change: &dyn Fn(&mut Said)| {
        let mut item = permission();
        change(item.said.as_mut().expect("the item has words"));
        item
    };
    for (item, words) in [
        (without(&|said| said.question = None), words(None, "yes")),
        (without(&|said| said.question = None), words(Some(1), "")),
        (
            without(&|said| said.options[0].text = None),
            words(Some(1), ""),
        ),
        (
            without(&|said| said.options[0].then = None),
            words(None, "yes"),
        ),
        (wordless(permission()), words(Some(1), "")),
        (cut(&|said| &mut said.question), words(None, "yes")),
        (cut(&|said| &mut said.options[0].then), words(None, "yes")),
        (cut(&|said| &mut said.options[0].text), words(Some(1), "")),
        // The words of the option that is not chosen say what else the person could answer.
        (
            without(&|said| said.options[1].text = None),
            words(None, "yes"),
        ),
        (
            without(&|said| said.options[1].then = None),
            words(Some(1), ""),
        ),
        (cut(&|said| &mut said.options[1].then), words(None, "yes")),
    ] {
        let refused = body(&item, &words).unwrap_err();
        assert!(
            refused.contains("does not show the whole of what it asks to be allowed"),
            "{words:?}: {refused}"
        );
        assert!(
            refused.contains("no refuses it here"),
            "a refusal is always offered: {refused}"
        );
    }
    let mut item = without(&|said| said.question = None);
    for words in [words(None, "no"), words(Some(2), "")] {
        assert_eq!(body(&item, &words), Ok(asked(Some(1), None)), "{words:?}");
    }
    // The daemon raises a permission whose call it does not hold with the refusal alone.
    item.options.remove(0);
    let said = item.said.as_mut().expect("the item has words");
    said.options.remove(0);
    said.question = given("Hive does not hold the call.");
    assert_eq!(body(&item, &words(None, "no")), Ok(asked(Some(0), None)));
    assert!(body(&item, &words(None, "yes")).is_err());
}

/// Without its words an option says nothing of itself, so the refusal is found by the order in which
/// Hive raises its options: the last of at most two. That place never grants.
#[test]
fn a_permission_without_words_is_refused_by_its_last_option_and_never_granted_by_a_place() {
    let [_, (deny, _)] = hive_orch::inbox::source::PERMISSION_OPTIONS;
    assert_eq!(deny, "deny", "the last option that Hive raises refuses");
    let bare = |options: &[(&str, &str)]| wordless(permission_of(options));
    for (item, place) in [(bare(&[ALLOW, DENY]), 1), (bare(&[DENY]), 0)] {
        for asks in [words(None, "no"), words(Some(place + 1), "")] {
            assert_eq!(body(&item, &asks), Ok(asked(Some(place), None)), "{asks:?}");
        }
        assert_eq!(verdict(&item, place), Some(PermissionVerdict::Deny));
        assert!(body(&item, &words(None, "yes")).is_err());
    }
    assert_eq!(verdict(&bare(&[ALLOW, DENY]), 0), None);
    // The words of the last option alone are missing: what stands before it has to be the yes.
    let without_last = |options: &[(&str, &str)]| {
        let mut item = permission_of(options);
        let said = item.said.as_mut().expect("the item has words");
        said.options.last_mut().expect("an option").text = None;
        item
    };
    assert_eq!(
        verdict(&without_last(&[ALLOW, DENY]), 1),
        Some(PermissionVerdict::Deny)
    );
    for item in [
        without_last(&[DENY, ALLOW]),
        without_last(&[ALWAYS, DENY]),
        without_last(&[ALLOW, DENY, ALWAYS]),
    ] {
        let last = u32::try_from(item.options.len() - 1).expect("a place");
        assert_eq!(verdict(&item, last), None, "{:?}", item.said);
    }
}

#[test]
fn a_permission_takes_no_words() {
    for word in ["go ahead", "y", "yes please", "1", ""] {
        let refused = body(&permission(), &words(None, word)).unwrap_err();
        assert!(
            refused.contains("answer yes or no"),
            "{word:?} to a permission: {refused}"
        );
    }
}

/// The words of the person go with the first option of a question of a session, whatever they are. None of
/// them is a yes to a tool, and none refuses the question.
#[test]
fn a_question_of_a_session_takes_any_words_with_its_first_option() {
    for (typed, sent) in [
        ("Red", "Red"),
        ("yes", "yes"),
        ("NO", "NO"),
        ("2", "2"),
        ("deny", "deny"),
        ("  the red\none ", "the red\none"),
    ] {
        assert_eq!(
            body(&asks(CALL), &words(None, typed)),
            Ok(asked(Some(0), Some(sent))),
            "{typed:?}"
        );
    }
    // The daemon raises a question that it cannot show with the refusal alone, which is a permission to
    // every surface.
    let alone = permission_of(&hive_orch::inbox::source::QUESTION_OPTIONS[1..]);
    assert_eq!(body(&alone, &words(None, "no")), Ok(asked(Some(0), None)));
    for typed in ["yes", "Red"] {
        assert!(body(&alone, &words(None, typed)).is_err(), "{typed}");
    }
}

/// The word of the first option makes a question of a permission alone, and the start of a word is none.
#[test]
fn only_a_permission_whose_first_option_is_the_word_answer_is_such_a_question() {
    let [answer, deny] = hive_orch::inbox::source::QUESTION_OPTIONS;
    let mut cut = asks(CALL);
    let said = cut.said.as_mut().expect("the item has words");
    said.options[0].text.as_mut().expect("words").cut = true;
    for item in [
        cut,
        wordless(asks(CALL)),
        permission(),
        permission_of(&[("answer it", "It runs."), deny]),
        permission_of(&[deny, answer]),
    ] {
        let refused = body(&item, &words(None, "Red")).unwrap_err();
        assert!(refused.contains("asks for a permission"), "{refused}");
        // A yes stays one, or chooses nothing: it is no word of an answer.
        let yes = body(&item, &words(None, "yes"));
        assert!(yes.is_err() || yes == Ok(asked(Some(0), None)), "{yes:?}");
    }
    let other = item(r#"{"kind":"question"}"#, "Which?", &[answer, deny]);
    let sent = body(&other, &words(None, "Red"));
    assert_eq!(sent, Ok(asked(None, Some("Red"))));
}

#[test]
fn the_first_option_of_a_question_without_words_says_how_to_write_them() {
    for asks_of in [words(Some(1), ""), words(None, " "), words(None, "")] {
        assert_eq!(
            body(&asks(CALL), &asks_of).unwrap_err(),
            format!(
                "Item 3 asks a question, which your words answer, and none are given. Write them after the item: hive answer {ITEM} <your words>. --option 2 leaves it unanswered."
            )
        );
    }
}

#[test]
fn an_option_of_a_question_refuses_it_and_grants_nothing() {
    let item = asks(CALL);
    assert_eq!(body(&item, &words(Some(2), "")), Ok(asked(Some(1), None)));
    for number in [0, 3] {
        let refused = body(&item, &words(Some(number), "")).unwrap_err();
        assert!(refused.contains("from 1 to 2"), "{number}: {refused}");
        assert!(refused.contains("write that in words"), "{refused}");
    }
    // Hive raises no such option, and one that would let a call run is not taken for a refusal.
    let [answer, deny] = hive_orch::inbox::source::QUESTION_OPTIONS;
    let odd = permission_of(&[answer, ALLOW, deny]);
    let refused = body(&odd, &words(Some(2), "")).unwrap_err();
    assert!(refused.contains("is not known here"), "{refused}");
    assert_eq!(body(&odd, &words(Some(3), "")), Ok(asked(Some(2), None)));
    // The refusal is found by its place where its words are missing.
    let mut bare = asks(CALL);
    let said = bare.said.as_mut().expect("the item has words");
    said.options[1].text = None;
    assert_eq!(body(&bare, &words(Some(2), "")), Ok(asked(Some(1), None)));
}

#[test]
fn a_question_that_is_not_shown_whole_takes_no_words_and_can_be_refused() {
    let mut missing = asks(CALL);
    missing.said.as_mut().expect("words").question = None;
    let mut cut = asks(CALL);
    let said = cut.said.as_mut().expect("words");
    said.question.as_mut().expect("a question").cut = true;
    let mut then = asks(CALL);
    then.said.as_mut().expect("words").options[1].then = None;
    for item in [missing, cut, then] {
        let refused = body(&item, &words(None, "Red")).unwrap_err();
        assert!(refused.contains("the whole of its question"), "{refused}");
        assert!(refused.contains("--option 2 leaves it"), "{refused}");
        assert_eq!(body(&item, &words(Some(2), "")), Ok(asked(Some(1), None)));
    }
}

#[test]
fn a_question_of_a_session_that_hive_did_not_launch_is_answered_in_its_terminal() {
    for asks_of in [words(None, "Red"), words(Some(1), "")] {
        let refused = body(&attached(asks(CALL)), &asks_of).unwrap_err();
        assert!(
            refused.contains("the terminal of its session alone"),
            "{refused}"
        );
    }
}

#[test]
fn yes_and_no_alone_answer_nothing_but_a_permission() {
    let mut open = item(r#"{"kind":"question"}"#, "Shall I go on?", &[]);
    open.recommended = None;
    for item in [question(), open] {
        for word in ["yes", "Yes", "no"] {
            let refused = body(&item, &words(None, word)).unwrap_err();
            assert!(
                refused.starts_with(&format!("{word} alone answers a permission")),
                "{word}: {refused}"
            );
        }
        assert_eq!(
            body(&item, &words(None, "  yes, go on ")),
            Ok(asked(None, Some("yes, go on")))
        );
    }
}

#[test]
fn a_number_alone_is_no_answer_in_words_where_it_reads_as_an_option() {
    let refused = body(&question(), &words(None, "2")).unwrap_err();
    assert!(refused.contains("choose one with --option"), "{refused}");
    let open = item(r#"{"kind":"question"}"#, "How many?", &[]);
    assert_eq!(body(&open, &words(None, "2")), Ok(asked(None, Some("2"))));
    let refused = body(&open, &words(None, " ")).unwrap_err();
    assert!(refused.starts_with("Say the answer to item 3"), "{refused}");
}

#[test]
fn an_option_is_a_number_from_1_that_the_item_offers() {
    assert_eq!(
        body(&question(), &words(Some(3), "")),
        Ok(asked(Some(2), None))
    );
    for number in [0, 4, 99] {
        let refused = body(&question(), &words(Some(number), "")).unwrap_err();
        assert!(refused.contains("from 1 to 3"), "{number}: {refused}");
    }
    let open = item(r#"{"kind":"question"}"#, "How many?", &[]);
    let refused = body(&open, &words(Some(1), "")).unwrap_err();
    assert!(refused.contains("offers no option"), "{refused}");
}

#[test]
fn an_answer_names_the_answer_in_force_that_it_read() {
    let read = body(&taken(question(), 1), &words(Some(1), "")).expect("the option is offered");
    assert_eq!(read.seen, Some(event()));
}

#[test]
fn what_an_option_does_is_said_of_a_permission_alone() {
    assert_eq!(verdict(&permission(), 0), Some(PermissionVerdict::Allow));
    assert_eq!(verdict(&permission(), 1), Some(PermissionVerdict::Deny));
    assert_eq!(verdict(&permission(), 2), None);
    assert_eq!(
        verdict(&item(r#"{"kind":"question"}"#, "Which?", &[ALLOW, DENY]), 0),
        None,
        "an agent wrote the options of a question"
    );
}

#[test]
fn defer_takes_a_time_or_a_wait_from_the_reading() {
    let at: Timestamp = "2030-01-04T10:00:00.000Z".parse().expect("a time");
    let minutes =
        |n: i64| Timestamp::from_unix_millis(at.unix_millis() + n * 60_000).expect("a time");
    assert_eq!(until("30m", at), Some(minutes(30)));
    assert_eq!(until("2h", at), Some(minutes(120)));
    assert_eq!(until("1d", at), Some(minutes(24 * 60)));
    for words in [
        "2030-01-04T12:00Z",
        "2030-01-04T12:00:00Z",
        "2030-01-04T12:00:00.000Z",
    ] {
        assert_eq!(until(words, at), Some(minutes(120)), "{words}");
    }
    for words in [
        "2030-01-04",
        "2030-01-04T12:00",
        "2030-01-04T12:00+01:00",
        "",
        "30",
        "m",
        "-1m",
        "+5m",
        "x5m",
        "5 m",
        "5s",
        "1.5h",
        "99999999999999999999d",
    ] {
        assert_eq!(until(words, at), None, "{words:?}");
    }
}
