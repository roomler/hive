use std::collections::BTreeMap;

use hive_core::spine::{EndCause, RotationCause};

use super::*;

const CAUSES: [RotationCause; 6] = [
    RotationCause::Context,
    RotationCause::Cache,
    RotationCause::Account,
    RotationCause::Tier,
    RotationCause::Place,
    RotationCause::Loss,
];

/// A session that lives, and each way in which one ends.
const ENDS: [Option<EndCause>; 7] = [
    None,
    Some(EndCause::Rotated {}),
    Some(EndCause::Stopped {}),
    Some(EndCause::Closed {}),
    Some(EndCause::Crashed {}),
    Some(EndCause::Killed {}),
    Some(EndCause::Lost {}),
];

const WORDS: [Word; 3] = [Word::Handoff, Word::Latest, Word::Pack];

/// A context on each side of the bound and at both ends, and one that nobody knows.
const CONTEXTS: [Option<u64>; 5] = [Some(0), Some(LARGE - 1), Some(LARGE), Some(u64::MAX), None];

/// Whether a context is large, as the page says it.
fn large(standing: &Standing) -> bool {
    [Some(LARGE), Some(u64::MAX), None].contains(&standing.context)
}

/// Every standing of a session.
fn standings() -> Vec<Standing> {
    let mut all = Vec::new();
    for end in ENDS {
        for turn_left in [false, true] {
            for warm in [false, true] {
                for context in CONTEXTS {
                    for handoff in [Kept::None, Kept::Behind, Kept::Current] {
                        for refused in [false, true] {
                            all.push(Standing {
                                end,
                                turn_left,
                                warm,
                                context,
                                handoff,
                                refused,
                            });
                        }
                    }
                }
            }
        }
    }
    all
}

/// The chart of the page, as it is written there: the words of each node, and its arrows with
/// their labels.
struct Page {
    words: BTreeMap<String, String>,
    arrows: Vec<(String, Option<String>, String)>,
}

impl Page {
    fn read() -> Self {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/concepts/rotation.md");
        let page = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .replace("\r\n", "\n");
        let chart = page
            .split("\n## The decision\n")
            .nth(1)
            .and_then(|section| section.split("```mermaid\nflowchart TD\n").nth(1))
            .and_then(|chart| chart.split("```").next())
            .expect("the page of rotation has a chart under \"The decision\"");
        let mut read = Self {
            words: BTreeMap::new(),
            arrows: Vec::new(),
        };
        for line in chart.lines() {
            let (from, to) = line
                .split_once(" --> ")
                .unwrap_or_else(|| panic!("no arrow in the line {line:?} of the chart"));
            let (from, label) = match from.split_once(" -- ") {
                Some((from, label)) => (from, Some(label.trim_matches('"').to_owned())),
                None => (from, None),
            };
            let (from, to) = (read.node(from), read.node(to));
            read.arrows.push((from, label, to));
        }
        read
    }

    /// Takes a node as an arrow names it, and gives its id: with its words where it is named first,
    /// and by its id alone after that.
    fn node(&mut self, text: &str) -> String {
        let text = text.trim();
        let Some(at) = text.find(['[', '{']) else {
            return text.to_owned();
        };
        let (id, words) = text.split_at(at);
        let words = words.trim_matches(['[', ']', '{', '}', '"']).to_owned();
        self.words.insert(id.to_owned(), words);
        id.to_owned()
    }

    /// Where the chart leads a session.
    fn way(&self, alive: bool, warm: bool, moves: bool, large: bool) -> Way {
        let yes = |yes| if yes { "yes" } else { "no" };
        let mut at = "S".to_owned();
        loop {
            let words = self.words[&at].as_str();
            let label = match words {
                "A rotation cause fired" => None,
                "Session still alive?" => Some(yes(alive)),
                "Cache warm?" => Some(yes(warm)),
                "Another account, tier or place?" => Some(yes(moves)),
                "Context large?" => Some(if large { "large" } else { "small" }),
                "Build a pack from the transcript" => return Way::Pack,
                "Ask the agent for a handoff" => return Way::Ask,
                "Resume in place<br/>the rewrite is cheap" => return Way::Resume,
                other => panic!("the chart of the page says {other:?}, which no test knows"),
            };
            at = self
                .arrows
                .iter()
                .find(|(from, on, _)| *from == at && on.as_deref() == label)
                .map(|(_, _, to)| to.clone())
                .unwrap_or_else(|| panic!("no arrow {label:?} leaves {words:?}"));
        }
    }
}

#[test]
fn every_combination_goes_the_way_of_the_chart_of_the_page() {
    let page = Page::read();
    let mut seen = 0;
    for cause in CAUSES {
        for standing in standings() {
            if standing.handoff == Kept::Current || standing.refused {
                continue;
            }
            let way = page.way(
                standing.end.is_none() && standing.turn_left,
                standing.warm,
                [
                    RotationCause::Account,
                    RotationCause::Tier,
                    RotationCause::Place,
                ]
                .contains(&cause),
                large(&standing),
            );
            assert_eq!(
                rotate(cause, &standing, LARGE).way,
                way,
                "{cause:?} {standing:?}"
            );
            seen += 1;
        }
    }
    assert_eq!(
        seen,
        6 * 7 * 2 * 2 * 5 * 2,
        "the combinations of the inputs"
    );
}

/// The rows of the chart by hand, so that a chart and a function that change together are seen.
#[test]
fn the_rows_of_the_chart() {
    let rows = [
        ((false, false, false), Way::Pack),
        ((false, false, true), Way::Pack),
        ((false, true, false), Way::Pack),
        ((false, true, true), Way::Pack),
        ((true, true, false), Way::Ask),
        ((true, true, true), Way::Ask),
        ((true, false, false), Way::Resume),
        ((true, false, true), Way::Pack),
    ];
    for ((alive, warm, large), way) in rows {
        assert_eq!(
            chart(alive, warm, false, large),
            way,
            "alive {alive}, warm {warm}, large {large}"
        );
        let moved = if way == Way::Resume { Way::Pack } else { way };
        assert_eq!(
            chart(alive, warm, true, large),
            moved,
            "alive {alive}, warm {warm}, large {large}, and it moves"
        );
    }
}

/// A resume in place keeps the account, the model and the place, so it is no answer to a cause that
/// changes one of them, whatever the session costs.
#[test]
fn no_cause_that_moves_the_work_leaves_it_where_it_is() {
    for standing in standings() {
        for cause in CAUSES {
            let stays = rotate(cause, &standing, LARGE).way == Way::Resume;
            let moves = [
                RotationCause::Account,
                RotationCause::Tier,
                RotationCause::Place,
            ]
            .contains(&cause);
            assert!(!(stays && moves), "{cause:?} {standing:?}");
        }
    }
}

/// An agent that wrote no handoff when it was asked is asked again by the person's word alone.
#[test]
fn an_agent_that_wrote_no_handoff_is_not_asked_again() {
    let mut packed = 0;
    for standing in standings() {
        let before = Standing {
            refused: false,
            ..standing
        };
        for cause in CAUSES {
            let way = rotate(cause, &before, LARGE).way;
            let expected = match way {
                Way::Ask if standing.refused => Way::Pack,
                way => way,
            };
            assert_eq!(
                rotate(cause, &standing, LARGE).way,
                expected,
                "{cause:?} {standing:?}"
            );
            packed += usize::from(expected != way);
        }
        assert_eq!(come_back(&standing, LARGE), come_back(&before, LARGE));
        let word = |standing| by_hand(Some(Word::Handoff), Asked::default(), standing, LARGE);
        assert_eq!(word(&standing), word(&before), "{standing:?}");
    }
    assert!(packed > 0);
}

/// A handoff that is current changes no resume, and takes the place of the turn that would ask for
/// it again and of a pack.
#[test]
fn a_current_handoff_is_used_and_not_asked_for_again() {
    for cause in CAUSES {
        for standing in standings() {
            let without = Standing {
                handoff: Kept::None,
                ..standing
            };
            let expected = match (rotate(cause, &without, LARGE).way, standing.handoff) {
                (Way::Resume, _) => Way::Resume,
                (_, Kept::Current) => Way::Latest,
                (way, _) => way,
            };
            assert_eq!(
                rotate(cause, &standing, LARGE).way,
                expected,
                "{cause:?} {standing:?}"
            );
        }
    }
}

/// The generation after a loss names the loss, whatever fired, as the tree asks of it.
#[test]
fn a_rotation_names_what_fired_and_a_loss_before_all() {
    for cause in CAUSES {
        for standing in standings() {
            let lost = standing.end.is_some_and(EndCause::is_loss);
            let expected = if lost { RotationCause::Loss } else { cause };
            assert_eq!(
                rotate(cause, &standing, LARGE).cause,
                Some(expected),
                "{cause:?} {standing:?}"
            );
        }
    }
}

/// The decision of the person of 2026-12-06: a session that was closed or stopped is resumed where
/// that is cheap, and packed before it goes on where its context is large and its cache cold. A warm cache
/// saves nothing where its account has no turn left. One that made no request has nothing to resume.
#[test]
fn a_return_to_a_session_never_writes_a_large_context_again() {
    for standing in standings() {
        let decision = come_back(&standing, LARGE);
        let dear = large(&standing) && !(standing.warm && standing.turn_left);
        let nothing = standing.context == Some(0);
        if standing.end.is_none() || !(dear || nothing) {
            let resumed = Decision {
                way: Way::Resume,
                cause: None,
            };
            assert_eq!(decision, resumed, "{standing:?}");
            continue;
        }
        let way = match standing.handoff {
            Kept::Current => Way::Latest,
            Kept::None | Kept::Behind => Way::Pack,
        };
        let cause = match standing.end {
            Some(EndCause::Crashed {} | EndCause::Killed {} | EndCause::Lost {}) => {
                RotationCause::Loss
            }
            _ => RotationCause::Cache,
        };
        let packed = Decision {
            way,
            cause: Some(cause),
        };
        assert_eq!(decision, packed, "{standing:?}");
    }
}

/// A session that policy ended goes on in the next generation and never in itself, from its handoff where that
/// is current.
#[test]
fn a_rotation_that_waited_for_a_word_goes_on_in_the_next_generation() {
    let mut seen = 0;
    for standing in standings() {
        if standing.end != Some(EndCause::Rotated {}) {
            continue;
        }
        seen += 1;
        let expected = Decision {
            way: match standing.handoff {
                Kept::Current => Way::Latest,
                Kept::None | Kept::Behind => Way::Pack,
            },
            cause: Some(match standing.turn_left {
                true => RotationCause::Context,
                false => RotationCause::Account,
            }),
        };
        assert_eq!(go_on(&standing), expected, "{standing:?}");
    }
    assert!(seen > 0);
}

/// A return on another account or with another model finds no cache there, so a warm one does not
/// save it.
#[test]
fn a_return_elsewhere_finds_no_warm_cache() {
    let closed = Standing {
        end: Some(EndCause::Closed {}),
        turn_left: true,
        warm: true,
        context: Some(LARGE),
        handoff: Kept::None,
        refused: false,
    };
    assert_eq!(come_back(&closed, LARGE).way, Way::Resume);
    assert_eq!(come_back(&closed.moved(), LARGE).way, Way::Pack);
    let small = Standing {
        context: Some(LARGE - 1),
        ..closed
    };
    assert_eq!(come_back(&small.moved(), LARGE).way, Way::Resume);
}

#[test]
fn a_person_without_a_word_gets_the_chart() {
    for standing in standings() {
        let by_hand = by_hand(None, Asked::default(), &standing, LARGE)
            .unwrap_or_else(|refused| panic!("{standing:?}: {refused}"));
        let cause = by_hand.cause.expect("a rotation by hand names a cause");
        assert_eq!(by_hand, rotate(cause, &standing, LARGE), "{standing:?}");
    }
}

/// The word of the person decides, but for a handoff that nobody can write and one that is not
/// there.
#[test]
fn the_word_of_the_person_decides_against_the_chart() {
    for standing in standings() {
        for word in WORDS {
            let expected = match (word, standing.handoff) {
                (Word::Pack, _) => Ok(Way::Pack),
                (Word::Latest, Kept::None) => Err(Refused::NoHandoff),
                (Word::Latest, _) | (Word::Handoff, Kept::Current) => Ok(Way::Latest),
                (Word::Handoff, _) => match (standing.end, standing.turn_left) {
                    (None, true) => Ok(Way::Ask),
                    (None, false) => Err(Refused::NoTurnLeft),
                    (Some(_), _) => Err(Refused::Ended),
                },
            };
            assert_eq!(
                by_hand(Some(word), Asked::default(), &standing, LARGE)
                    .map(|decision| decision.way),
                expected,
                "{word:?} {standing:?}"
            );
        }
    }
}

#[test]
fn a_rotation_by_hand_names_what_the_person_changes() {
    let warm = Standing {
        end: None,
        turn_left: true,
        warm: true,
        context: Some(LARGE),
        handoff: Kept::None,
        refused: false,
    };
    let cold = Standing {
        warm: false,
        ..warm
    };
    let killed = Standing {
        end: Some(EndCause::Killed {}),
        ..warm
    };
    // Whether the person changes the account, the tier and the place.
    let cases = [
        ([false, false, false], warm, RotationCause::Context),
        ([false, false, false], cold, RotationCause::Cache),
        ([true, false, false], warm, RotationCause::Account),
        ([false, true, false], cold, RotationCause::Tier),
        ([false, false, true], warm, RotationCause::Place),
        ([true, true, false], warm, RotationCause::Account),
        ([true, true, true], warm, RotationCause::Place),
        ([true, true, true], killed, RotationCause::Loss),
    ];
    for (changes, standing, cause) in cases {
        let asked = Asked {
            account: changes[0],
            tier: changes[1],
            place: changes[2],
        };
        for word in [None, Some(Word::Pack)] {
            let decision = by_hand(word, asked, &standing, LARGE).expect("nothing is refused");
            assert_eq!(
                decision.cause,
                Some(cause),
                "{word:?} {changes:?} {standing:?}"
            );
        }
    }
}

/// What is refused says what is possible instead.
#[test]
fn a_refusal_names_what_to_do() {
    for (refused, words) in [
        (Refused::Ended, "a pack is possible"),
        (Refused::NoTurnLeft, "a pack is possible"),
        (Refused::NoHandoff, "start from a pack"),
    ] {
        assert!(refused.to_string().contains(words), "{refused}");
    }
}

#[test]
fn the_next_request_is_dear_where_a_large_context_is_cold() {
    for standing in standings() {
        assert_eq!(
            standing.is_dear(LARGE),
            large(&standing) && !standing.warm,
            "{standing:?}"
        );
    }
}
