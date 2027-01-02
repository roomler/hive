use core::cell::Cell;

use super::*;
use crate::handoff::format::Section;

/// The pack of the session: every section but the open questions, which no transcript says.
fn pack() -> Sections {
    let mut pack = Sections::default();
    for section in Section::ALL {
        if section != Section::OpenQuestions {
            pack.set(section, "from the pack");
        }
    }
    pack
}

/// An answer of the agent with these sections.
fn words(sections: &[Section]) -> Heard {
    let text: String = sections
        .iter()
        .map(|section| format!("## {}\nfrom the agent\n", section.heading()))
        .collect();
    Heard::Words(Words::said(&text))
}

const WANTED: [For; 3] = [For::Person, For::Policy, For::Later];

/// What comes of what was heard, and whether the pack was built for it.
fn settled(wanted: For, heard: &Heard) -> (Result<Document, LetGo>, bool) {
    let built = Cell::new(false);
    let document = settle(wanted, heard, || {
        built.set(true);
        pack()
    });
    (document, built.get())
}

#[test]
fn a_whole_handoff_is_stored_as_it_was_written_and_builds_no_pack() {
    for wanted in WANTED {
        let (document, built) = settled(wanted, &words(&Section::ALL));
        let document = document.expect("a handoff");
        assert_eq!((document.how, document.complete), (CarryHow::Handoff, true));
        assert!(!built);
        for section in Section::ALL {
            assert_eq!(document.sections.get(section), Some("from the agent"));
        }
    }
}

/// One section that the agent left out is enough for the pack to be asked, whichever it is.
#[test]
fn a_handoff_that_lacks_one_section_is_not_whole() {
    for lacks in Section::ALL {
        let written: Vec<Section> = Section::ALL
            .into_iter()
            .filter(|section| *section != lacks)
            .collect();
        let (document, built) = settled(For::Policy, &words(&written));
        let document = document.expect("a handoff");
        assert!(built && !document.complete, "{lacks:?}");
        let from = (lacks != Section::OpenQuestions).then_some("from the pack");
        assert_eq!(document.sections.get(lacks), from);
    }
}

/// An agent that has no goal left leaves it to the pack, and its word on the rest stands.
#[test]
fn a_handoff_without_a_goal_takes_it_from_the_pack() {
    for none in ["None.", "None", "none.", " NONE. "] {
        let texts = Section::ALL.map(|section| {
            let text = if section == Section::Done {
                "from the agent"
            } else {
                none
            };
            format!("## {}\n{text}\n", section.heading())
        });
        for wanted in WANTED {
            let (document, built) = settled(wanted, &Heard::Words(Words::said(&texts.concat())));
            let document = document.expect("a handoff");
            assert!(built && !document.complete, "{none}");
            for section in Section::ALL {
                let expected = match section {
                    Section::Goal => "from the pack",
                    Section::Done => "from the agent",
                    _ => none.trim(),
                };
                let stands = document.sections.get(section).map(str::trim);
                assert_eq!(stands, Some(expected), "{none}: {section:?}");
            }
        }
    }
}

/// A wait that was kept on the disk is read by the next version of Hive.
#[test]
fn what_a_handoff_is_for_keeps_its_name_on_the_disk() {
    let names = WANTED.map(|wanted| serde_json::to_value(wanted).expect("a name"));
    assert_eq!(names, ["person", "policy", "later"]);
}

/// The agent is not asked twice: what it left out comes from the pack, and what it wrote stands.
#[test]
fn a_handoff_with_gaps_is_filled_from_the_pack() {
    for wanted in WANTED {
        let (document, built) = settled(wanted, &words(&[Section::Goal, Section::Next]));
        let document = document.expect("a handoff");
        assert_eq!(
            (document.how, document.complete),
            (CarryHow::Handoff, false)
        );
        assert!(built);
        for section in Section::ALL {
            let from = match section {
                Section::Goal | Section::Next => Some("from the agent"),
                Section::OpenQuestions => None,
                _ => Some("from the pack"),
            };
            assert_eq!(document.sections.get(section), from, "{section:?}");
        }
    }
}

/// A rotation goes on with a pack where the agent gave no handoff or its session was lost, and a handoff
/// that was only to be kept leaves nothing behind. An agent that has nothing under any heading gave none: that does not
/// take the place of what the transcript knows.
#[test]
fn without_a_handoff_a_rotation_goes_on_with_a_pack() {
    let none = Section::ALL.map(|section| format!("## {}\nNone.\n", section.heading()));
    for heard in [
        Heard::Words(Words::said("I cannot do that.")),
        Heard::Words(Words::said("")),
        Heard::Words(Words::said(&none.concat())),
        Heard::Words(Words::said("## Goal\nNone\n")),
        Heard::Ended(EndCause::Crashed {}),
        Heard::Ended(EndCause::Killed {}),
        Heard::Ended(EndCause::Lost {}),
    ] {
        for wanted in [For::Person, For::Policy] {
            let (document, _) = settled(wanted, &heard);
            let document = document.expect("a pack");
            assert_eq!((document.how, document.complete), (CarryHow::Pack, false));
            assert_eq!(document.sections, pack());
        }
        assert_eq!(
            settled(For::Later, &heard),
            (Err(LetGo::NoHandoff), false),
            "{heard:?}"
        );
    }
}

/// A rotation cuts nothing that works and undoes nothing that somebody did: it is let go where the session
/// was prompted in between, where its turn still runs, failed or was stopped, and where somebody ended it. The
/// one that the person asked for goes on over such a turn, and over nothing else.
#[test]
fn a_rotation_that_would_end_something_that_works_is_let_go() {
    for wanted in WANTED {
        for (heard, why) in [
            (Heard::Prompted, LetGo::Prompted),
            (Heard::Ended(EndCause::Stopped {}), LetGo::Ended),
            (Heard::Ended(EndCause::Closed {}), LetGo::Ended),
            (Heard::Ended(EndCause::Rotated {}), LetGo::Ended),
        ] {
            assert_eq!(settled(wanted, &heard), (Err(why), false), "{heard:?}");
        }
        for (heard, why) in [
            (Heard::Runs, LetGo::Runs),
            (Heard::Failed, LetGo::Failed),
            (Heard::Unheard, LetGo::Unheard),
            (Heard::Interrupted, LetGo::Interrupted),
        ] {
            let (runs, built) = settled(wanted, &heard);
            if wanted == For::Person {
                let document = runs.expect("the person's word");
                assert_eq!((document.how, built), (CarryHow::Pack, true));
            } else {
                assert_eq!((runs, built), (Err(why), false));
            }
        }
    }
    for why in [
        LetGo::Prompted,
        LetGo::Runs,
        LetGo::Failed,
        LetGo::Unheard,
        LetGo::Interrupted,
        LetGo::Ended,
        LetGo::NoHandoff,
    ] {
        assert!(why.to_string().contains(", so "), "{why}");
    }
}

/// A session that rests does not start to work by itself because policy rotated it.
#[test]
fn a_rotation_by_policy_starts_nothing_where_the_session_rests() {
    for (wanted, stands, now) in [
        (For::Person, Stands::Open, true),
        (For::Person, Stands::Rests, true),
        (For::Person, Stands::Asks, true),
        (For::Policy, Stands::Open, true),
        (For::Policy, Stands::Rests, false),
        (For::Policy, Stands::Asks, false),
        (For::Later, Stands::Open, false),
        (For::Later, Stands::Rests, false),
        (For::Later, Stands::Asks, false),
    ] {
        assert_eq!(starts(wanted, stands), now, "{wanted:?} {stands:?}");
    }
}

/// The wait ends after five minutes, and at once where the clock went back behind the question.
#[test]
fn the_wait_ends_after_five_minutes() {
    let at = |ms: i64| {
        Timestamp::from_unix_millis(1_765_000_000_000 + ms)
            .unwrap_or_else(|error| panic!("{error:?}"))
    };
    for (now, ends) in [
        (-3_600_000, true),
        (-1, true),
        (0, false),
        (299_999, false),
        (300_000, true),
    ] {
        assert_eq!(over(at(0), at(now)), ends, "{now}");
    }
}

#[test]
fn what_the_agent_wrote_is_not_printed() {
    let heard = words(&[Section::Goal]);
    assert_eq!(format!("{heard:?}"), "Words(23 bytes)");
}
