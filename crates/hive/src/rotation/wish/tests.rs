use core::num::NonZeroU32;
use std::sync::atomic::Ordering;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_claude::launch::rest::Busy;
use hive_core::event::session::CarryHow;
use hive_core::spine::{EndCause, RotationCause};
use hive_orch::rotation::decide::LARGE;
use hive_orch::rotation::policy::Doing;
use hive_orch::rotation::read::Inside;

use super::super::carry::tests::{Rig, answer, at, idle, plan};
use super::super::plan::{Plan, by_policy};
use super::*;
use crate::daemon::launched::commands::rotate::Document;
use crate::daemon::served::Decided;

/// A wish, and what the daemon shows of the session.
#[derive(Clone)]
struct Wished {
    wish: Wish,
    shown: Shown,
}

/// A wish for a session that lives, stands idle, and has a warm cache.
fn rotates(word: Option<Word>) -> Wished {
    Wished {
        wish: Wish::Rotate {
            word,
            asked: Asked::default(),
        },
        shown: idle(),
    }
}

/// A wish to go on with a session that ended, with a large context that went cold.
fn continues(end: EndCause) -> Wished {
    Wished {
        wish: Wish::Continue,
        shown: Shown {
            plan: Plan {
                end: Some(end),
                ..plan()
            },
            warm: false,
            ..idle()
        },
    }
}

/// A rig whose daemon holds the session.
fn holding(name: &str) -> Rig {
    let rig = Rig::new(name);
    rig.sessions.holds.store(true, Ordering::SeqCst);
    rig
}

/// What becomes of `wished`, over a run tree that has what it shows of the session.
fn becomes(rig: &Rig, wished: Wished) -> Result<Goes, Answer> {
    *rig.inside.lock().expect("one thread") = Some(wished.shown.inside.clone());
    rig.starts().wished(wished.wish, wished.shown)
}

/// The words that refuse `wished`, and the field of the body that takes the refusal away.
fn refused(rig: &Rig, wished: Wished) -> (String, Option<String>) {
    let answer = becomes(rig, wished).map(|_| ());
    let answer = answer.expect_err("the wish is refused");
    assert_eq!(answer.status, 422);
    let problem: Problem = serde_json::from_slice(&answer.body).expect("a problem");
    assert_eq!(problem.error, ErrorCode::CommandRefused);
    (problem.message, problem.parameter)
}

fn refusal(rig: &Rig, wished: Wished) -> String {
    refused(rig, wished).0
}

/// How the work goes on by `wished`.
fn goes(rig: &Rig, wished: Wished) -> Goes {
    becomes(rig, wished).unwrap_or_else(|answer| panic!("the wish is refused: {}", answer.status))
}

fn carried(rig: &Rig, wished: Wished) {
    let Goes::By(job) = goes(rig, wished) else {
        panic!("the session goes on in its place");
    };
    let decided = rig.decides(job).expect("the store takes it");
    assert!(matches!(decided, Decided::Recorded { .. }));
}

/// The person's decision of 2026-12-06: a session that was closed is packed before it goes on where its
/// context is large and its cache cold, and goes on in place where that is cheap.
#[test]
fn a_session_that_was_closed_goes_on_from_a_pack_or_in_place() {
    let rig = Rig::new("rotation-back");
    carried(&rig, continues(EndCause::Closed {}));
    let rotated = rig.rotated();
    let [(CarryHow::Pack, RotationCause::Cache, Some(EndCause::Closed {}), Document::Made(pack))] =
        rotated.as_slice()
    else {
        panic!("the work goes on from a pack: {rotated:?}");
    };
    assert!(pack.contains("Pick the apples."));

    let (mut small, mut warm) = (
        continues(EndCause::Closed {}),
        continues(EndCause::Crashed {}),
    );
    small.shown.context = Some(LARGE - 1);
    warm.shown.warm = true;
    for cheap in [small, warm] {
        let rig = Rig::new("rotation-back");
        assert!(matches!(goes(&rig, cheap.clone()), Goes::InItsPlace));
        assert!(rig.rotated().is_empty());
        // One that Hive launched has a budget, which a return in its place would pass.
        rig.launches();
        let cause = match cheap.shown.plan.end {
            Some(EndCause::Crashed {}) => RotationCause::Loss,
            _ => RotationCause::Cache,
        };
        carried(&rig, cheap);
        let rotated = rig.rotated();
        assert!(
            matches!(rotated.as_slice(), [(CarryHow::Pack, why, ..)] if *why == cause),
            "{rotated:?}"
        );
    }
}

/// The log holds no end of a session whose terminal was killed. Once it is proven that nothing runs it, the work goes on as
/// that of one that was closed: in place where that is cheap, and from a pack otherwise.
#[test]
fn a_session_whose_terminal_was_killed_goes_on_as_one_that_was_closed() {
    for (large, in_its_place) in [(true, false), (false, true)] {
        let rig = Rig::new("rotation-killed");
        let mut wished = continues(EndCause::Closed {});
        wished.shown.plan.end = None;
        wished.shown.plan.asks.returns = true;
        if !large {
            wished.shown.context = Some(LARGE - 1);
        }
        if in_its_place {
            assert!(matches!(goes(&rig, wished), Goes::InItsPlace));
            assert!(rig.rotated().is_empty());
            continue;
        }
        carried(&rig, wished);
        let rotated = rig.rotated();
        assert!(
            matches!(
                rotated.as_slice(),
                [(
                    CarryHow::Pack,
                    RotationCause::Cache,
                    None,
                    Document::Made(_)
                )]
            ),
            "{rotated:?}"
        );
    }
}

/// Where policy ended the session of an agent while it rested, the next word starts the next generation and
/// never that session again, whatever its cache, whoever says it. An older generation goes on as any other.
#[test]
fn the_next_word_starts_the_session_that_policy_did_not() {
    for by_nobody in [false, true] {
        let mut wished = continues(EndCause::Rotated {});
        (wished.shown.warm, wished.shown.context) = (true, Some(10));
        if by_nobody {
            wished = prompts(wished);
        }
        let mut older = wished.clone();
        older.shown.latest = false;
        let rig = Rig::new("rotation-word");
        rig.launches();
        carried(&rig, wished.clone());
        let rotated = rig.rotated();
        assert!(
            matches!(
                rotated.as_slice(),
                [(
                    CarryHow::Pack,
                    RotationCause::Context,
                    Some(EndCause::Rotated {}),
                    _
                )]
            ),
            "{rotated:?}"
        );
        let words = rig.sessions.rotated.lock().expect("one thread")[0]
            .words
            .clone();
        assert_eq!(words, plan().words);

        // It wrote its handoff before it ended, so the next one starts from that.
        let rig = Rig::new("rotation-word");
        rig.launches();
        let carrying = rig.starts();
        rig.asks(&carrying, For::Later);
        rig.transcript.says("agent", &answer(&[]));
        rig.finishes(10);
        rig.look(&carrying, 11);
        carried(&rig, wished);
        let rotated = rig.rotated();
        assert!(
            matches!(
                rotated.as_slice(),
                [(
                    CarryHow::Handoff,
                    RotationCause::Context,
                    _,
                    Document::Stored(_)
                )]
            ),
            "{rotated:?}"
        );

        let rig = Rig::new("rotation-word");
        rig.launches();
        carried(&rig, older);
        let rotated = rig.rotated();
        assert!(
            matches!(rotated.as_slice(), [(_, RotationCause::Cache, ..)]),
            "{rotated:?}"
        );
    }
}

/// A session is asked for its handoff where its cache is warm, and a pack is made where the account is used
/// up. A person who names the pack has it.
#[test]
fn a_rotation_by_hand_goes_the_way_of_the_chart_or_of_the_word() {
    let rig = holding("rotation-hand");
    carried(&rig, rotates(None));
    assert_eq!(rig.sessions.asked.lock().expect("one thread").len(), 1);
    assert!(rig.rotated().is_empty());
    assert!(refusal(&rig, rotates(None)).contains("already"));

    let mut used_up = rotates(None);
    used_up.shown.turn_left = false;
    for wished in [used_up, rotates(Some(Word::Pack))] {
        let rig = holding("rotation-hand");
        carried(&rig, wished);
        let rotated = rig.rotated();
        assert!(
            matches!(rotated.as_slice(), [(CarryHow::Pack, ..)]),
            "{rotated:?}"
        );
        assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
    }
}

/// Nothing is done, and nothing asked, where the wish would cut a turn, has nothing to do or cannot be
/// followed. The words say what can be done.
#[test]
fn a_wish_that_is_refused_says_what_can_be_done() {
    let (mut works, mut waits, mut hosts, mut small, mut lives) = (
        rotates(None),
        rotates(Some(Word::Handoff)),
        rotates(None),
        rotates(None),
        continues(EndCause::Closed {}),
    );
    works.shown.inside.doing = Doing::Working;
    waits.shown.inside.doing = Doing::Waiting;
    hosts.shown.inside.workers = vec![at(0)];
    small.shown.warm = false;
    small.shown.context = Some(10);
    lives.shown.plan.end = None;
    let (mut later, mut account) = (continues(EndCause::Closed {}), rotates(None));
    later.shown.goes_on_in = Some(plan().session);
    let Wish::Rotate { asked, .. } = &mut account.wish else {
        panic!("it rotates");
    };
    asked.account = true;
    let cases = [
        (works, "is at work", Some("way")),
        (waits, "waits for your answer", Some("way")),
        (hosts, "has a worker that is at work", Some("way")),
        (small, "costs less than a rotation", Some("way")),
        (rotates(Some(Word::Latest)), "wrote no handoff", Some("way")),
        (account, "Leave it out", Some("account")),
        (lives, "has not ended", None),
        (later, "goes on in the session", None),
    ];
    for (wished, says, takes_it_away) in cases {
        let rig = holding("rotation-refused");
        let (words, parameter) = refused(&rig, wished);
        assert!(words.contains(says), "{words}");
        assert_eq!(parameter.as_deref(), takes_it_away, "{words}");
        assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
        assert!(rig.rotated().is_empty());
        assert!(!rig.sessions.refuses.load(Ordering::SeqCst));
    }
}

/// A tier that the person names is what the rotation is for, so a small context keeps no session where it is.
#[test]
fn a_rotation_to_a_tier_is_never_answered_with_the_session_as_it_is() {
    for end in [None, Some(EndCause::Closed {})] {
        let rig = holding("rotation-tier");
        let mut wished = rotates(None);
        (wished.shown.warm, wished.shown.context) = (false, Some(10));
        wished.shown.plan.end = end;
        wished.wish = Wish::Rotate {
            word: None,
            asked: Asked {
                tier: true,
                ..Asked::default()
            },
        };
        carried(&rig, wished);
        let rotated = rig.rotated();
        assert!(
            matches!(
                rotated.as_slice(),
                [(CarryHow::Pack, RotationCause::Tier, ..)]
            ),
            "{rotated:?}"
        );
    }
}

/// While the log holds events that are not known, each wish needs the yes of a person to their number, and nothing is
/// asked of the agent without it. It is asked for last, so that nobody gives it to what is refused all the same. A prompt
/// has no field for it, and a yes of anybody else is none.
#[test]
fn what_is_not_known_needs_a_yes_that_is_asked_for_last() {
    let says = |wished: Wished, yes: u32| {
        let mut wished = wished;
        wished.shown.plan.asks.unknown_events = NonZeroU32::new(yes);
        wished
    };
    let of_two = || {
        let rig = holding("rotation-unknown");
        rig.launches();
        *rig.unknown.lock().expect("one thread") = NonZeroU32::new(2);
        rig
    };
    let mut prompt = continues(EndCause::Rotated {});
    prompt.wish = Wish::Prompt;
    for (wished, parameter) in [
        (rotates(None), Some("unknown_events")),
        (says(rotates(None), 1), Some("unknown_events")),
        (rotates(Some(Word::Pack)), Some("unknown_events")),
        (continues(EndCause::Rotated {}), Some("unknown_events")),
        (prompt, None),
        (says(of_nobody(rotates(None)), 1), None),
    ] {
        let rig = of_two();
        // A session that the daemon holds takes its prompt itself.
        let holds = !matches!(wished.wish, Wish::Prompt);
        rig.sessions.holds.store(holds, Ordering::SeqCst);
        let (words, takes_it_away) = refused(&rig, wished);
        assert!(
            words.contains("What 2 events of Hive's log said is lost"),
            "{words}"
        );
        assert_eq!(takes_it_away.as_deref(), parameter, "{words}");
        assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
        assert!(rig.rotated().is_empty());
    }
    let (words, _) = refused(&of_two(), says(of_nobody(rotates(None)), 2));
    assert!(words.contains("Only a person"), "{words}");
    let mut works = rotates(None);
    works.shown.inside.doing = Doing::Working;
    assert!(refusal(&of_two(), works).contains("is at work"));
    for (wished, asked) in [
        (rotates(None), 1),
        (rotates(Some(Word::Pack)), 0),
        (continues(EndCause::Rotated {}), 0),
    ] {
        let rig = of_two();
        carried(&rig, says(wished, 2));
        assert_eq!(rig.sessions.asked.lock().expect("one thread").len(), asked);
    }
}

/// What its harness says to go on holds the rotation back as well. Where nobody can say whether anything does, as of an
/// end of a turn without a count, it does not: the person sees their session.
#[test]
fn work_in_the_background_is_named_before_it_is_ended() {
    let asked = |rig: &Rig| rig.sessions.asked.lock().expect("one thread").len();
    for busy in [Busy::Background(1), Busy::Hook("Stop".to_owned())] {
        let rig = holding("rotation-background");
        rig.finishes(10);
        rig.says(Some(busy.clone()));
        assert!(refusal(&rig, rotates(None)).contains(&busy.to_string()));
        assert_eq!(asked(&rig), 0);
    }
    for busy in [None, Some(Busy::Silent)] {
        let rig = holding("rotation-background");
        rig.finishes_uncounted(10);
        rig.says(busy);
        carried(&rig, rotates(None));
        assert_eq!(asked(&rig), 1);
    }
}

/// A program that a command left behind ends with the session, so the person is told of it before, and a pack by
/// their word ends it. Where nobody can say whether there is one, their word is enough, and only theirs.
#[test]
fn a_program_that_a_command_left_behind_is_named_before_it_is_ended() {
    let of = |left: Result<usize, String>| {
        let rig = Rig::new("rotation-left");
        rig.sessions.holds.store(true, Ordering::SeqCst);
        rig.launches();
        *rig.sessions.left.lock().expect("one thread") = Some(left);
        rig
    };
    let not_said = || Err("the keeper does not answer".to_owned());
    let rig = of(Ok(1));
    let words = refusal(&rig, rotates(None));
    assert!(
        words.contains("has 1 program that a command left running, which ends with it"),
        "{words}"
    );
    assert!(words.contains(WITH_A_PACK), "{words}");
    assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
    carried(&rig, rotates(Some(Word::Pack)));
    let rig = of(not_said());
    assert!(refusal(&rig, of_nobody(rotates(None))).contains("does not answer"));
    carried(&rig, rotates(None));
}

/// A session that lives and that the person started is not rotated by any way, since Hive ends no process of theirs
/// and the next session would work beside it. Once it ended its work goes on.
#[test]
fn a_session_of_the_person_that_lives_does_not_rotate() {
    for word in [None, Some(Word::Handoff), Some(Word::Pack)] {
        let rig = Rig::new("rotation-outside");
        let words = refusal(&rig, rotates(word));
        assert!(words.contains(OUTSIDE), "{words}");
        assert!(!words.contains(WITH_A_PACK), "{words}");
        assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
        assert!(rig.rotated().is_empty());
        let mut ended = rotates(word.filter(|word| *word == Word::Pack));
        ended.shown.plan.end = Some(EndCause::Closed {});
        ended.shown.warm = false;
        carried(&rig, ended);
        assert_eq!(rig.rotated().len(), 1);
    }
}

/// A session of Hive that the person took up in a terminal as well is ended by no rotation, a pack neither, and no field of
/// the body takes that away. Once the terminal is closed it rotates.
#[test]
fn a_session_that_is_open_beside_the_process_of_hive_does_not_rotate() {
    for word in [None, Some(Word::Latest), Some(Word::Pack)] {
        let rig = holding("rotation-beside");
        rig.launches();
        rig.is_taken_up(5);
        let (words, parameter) = refused(&rig, rotates(word));
        assert!(words.contains("in a terminal as well"), "{words}");
        assert_eq!(parameter, None);
        assert!(rig.rotated().is_empty());
        rig.ends(6, EndCause::Closed {});
        let mut ended = rotates(word.filter(|word| *word == Word::Pack));
        ended.shown.plan.end = Some(EndCause::Closed {});
        ended.shown.warm = false;
        carried(&rig, ended);
        assert_eq!(rig.rotated().len(), 1);
    }
}

/// The work of a session that ended goes on only where no process can run it any more. Hive knows that of its own, and of
/// one that the person ran last it has to be proven, for a rotation as for a return: nothing that says so is no yes.
#[test]
fn a_session_that_may_be_open_somewhere_is_left_there() {
    const OPEN: &str = "This session is still open in a terminal.";
    let pack = |shown: Shown| Wished {
        wish: Wish::Rotate {
            word: Some(Word::Pack),
            asked: Asked::default(),
        },
        shown,
    };
    let wishes = || {
        let ended = continues(EndCause::Lost {});
        [ended.clone(), pack(ended.shown)]
    };
    for taken_back in [false, true] {
        for wished in wishes() {
            let rig = Rig::new("rotation-open");
            if taken_back {
                rig.launches();
                rig.ends(20, EndCause::Closed {});
                rig.is_taken_up(30);
                rig.ends(40, EndCause::Lost {});
            }
            *rig.sessions.open.lock().expect("one thread") = Some((OPEN, None));
            assert_eq!(refused(&rig, wished.clone()), (OPEN.to_owned(), None));
            assert!(rig.rotated().is_empty());
            *rig.sessions.open.lock().expect("one thread") = None;
            carried(&rig, wished);
            assert_eq!(rig.sessions.looked.load(Ordering::SeqCst), 2);
        }
    }
    for wished in wishes() {
        let rig = Rig::new("rotation-open");
        rig.launches();
        rig.ends(20, EndCause::Lost {});
        *rig.sessions.open.lock().expect("one thread") = Some((OPEN, None));
        carried(&rig, wished);
        assert_eq!(rig.sessions.looked.load(Ordering::SeqCst), 0);
    }
}

/// What nobody can prove the person says, where the command has a field for it: the return to a session has one, and the
/// rotation of an agent names none that it does not have.
#[test]
fn a_session_that_the_person_closed_elsewhere_goes_on_by_their_word() {
    const OPEN: &str = "This session may be open on another system.";
    const WORD: &str = "closed_elsewhere";
    let ended = continues(EndCause::Lost {});
    let mut packs = ended.clone();
    packs.wish = rotates(Some(Word::Pack)).wish;
    for (wished, says) in [(ended, Some(WORD)), (packs, None)] {
        let rig = Rig::new("rotation-elsewhere");
        *rig.sessions.open.lock().expect("one thread") = Some((OPEN, Some(WORD)));
        let (words, parameter) = refused(&rig, wished.clone());
        assert_eq!((words.as_str(), parameter.as_deref()), (OPEN, says));
        let mut closed = wished;
        closed.shown.plan.asks.closed_elsewhere = true;
        if says.is_some() {
            carried(&rig, closed);
        } else {
            assert_eq!(refused(&rig, closed).0, OPEN);
        }
    }
}

/// A turn is cut where the person names the pack, and what runs beside it ends as well. What the turn does between their
/// word and the job refuses nothing. Where they named no way, the session that rested then is not ended at work.
#[test]
fn a_pack_by_the_word_of_the_person_ends_the_turn() {
    let (mut cuts, mut rests) = (rotates(Some(Word::Pack)), rotates(None));
    cuts.shown.inside = Inside {
        doing: Doing::Working,
        workers: vec![at(0)],
    };
    rests.shown.turn_left = false;
    for (wished, refuses) in [(cuts, false), (rests, true)] {
        let rig = holding("rotation-cut");
        assert!(matches!(goes(&rig, wished), Goes::By(_)));
        assert!(matches!(rig.rotated().as_slice(), [(CarryHow::Pack, ..)]));
        rig.is_sent_on(5);
        assert_eq!(rig.went_on(), refuses);
    }
}

/// The same wish of an actor that is no person.
fn of_nobody(mut wished: Wished) -> Wished {
    wished.shown.plan.actor = by_policy();
    wished
}

/// The same as a prompt that nobody typed.
fn prompts(mut wished: Wished) -> Wished {
    wished.wish = Wish::Prompt;
    of_nobody(wished)
}

/// The rule of policy holds for whoever is no person, whatever they name: a session that the person started
/// by hand is not theirs, whether it lives or ended.
#[test]
fn nobody_but_the_person_carries_on_a_session_that_was_started_by_hand() {
    for wished in [
        rotates(None),
        rotates(Some(Word::Pack)),
        prompts(continues(EndCause::Closed {})),
    ] {
        let rig = Rig::new("rotation-by-hand");
        let lives = wished.shown.plan.end.is_none();
        rig.sessions.holds.store(lives, Ordering::SeqCst);
        let words = refusal(&rig, of_nobody(wished.clone()));
        assert!(words.contains("started the session"), "{words}");
        assert!(!words.contains(WITH_A_PACK), "{words}");
        assert!(rig.rotated().is_empty());
        assert!(rig.sessions.asked.lock().expect("one thread").is_empty());

        rig.launches();
        carried(&rig, of_nobody(wished));
    }
}

/// A session that Hive launched is the person's once they ran it last, as in a terminal after it ended: nobody else carries
/// it on, whatever is known of its end.
#[test]
fn nobody_but_the_person_carries_on_a_session_that_they_ran_last() {
    let rig = Rig::new("rotation-theirs");
    rig.launches();
    rig.ends(20, EndCause::Closed {});
    let mut ended = rotates(Some(Word::Pack));
    ended.shown.plan.end = Some(EndCause::Closed {});
    ended.shown.warm = false;
    rig.is_taken_up(30);
    rig.ends(40, EndCause::Closed {});
    for wished in [ended.clone(), prompts(continues(EndCause::Closed {}))] {
        let words = refusal(&rig, of_nobody(wished));
        assert!(words.contains("so only they carry"), "{words}");
    }
    assert!(rig.rotated().is_empty());
    carried(&rig, ended);
}

/// The return to a session that ended is the word of a person, whoever started it.
#[test]
fn nobody_but_the_person_returns_to_a_session() {
    for end in [EndCause::Closed {}, EndCause::Rotated {}] {
        let rig = Rig::new("rotation-returns");
        rig.launches();
        let words = refusal(&rig, of_nobody(continues(end)));
        assert!(words.contains("Only the person"), "{words}");
        assert!(rig.rotated().is_empty());
        carried(&rig, continues(end));
    }
}

/// Only the person cuts what works in a session, and what nobody can say counts as work for anybody else.
#[test]
fn nobody_but_the_person_ends_what_works() {
    let mut works = rotates(Some(Word::Pack));
    works.shown.inside.doing = Doing::Working;
    let of_hive = || {
        let rig = Rig::new("rotation-works");
        rig.sessions.holds.store(true, Ordering::SeqCst);
        rig.launches();
        rig
    };
    let rig = of_hive();
    let (words, parameter) = refused(&rig, of_nobody(works));
    assert!(
        words.contains("is at work") && !words.contains(WITH_A_PACK),
        "{words}"
    );
    assert_eq!(parameter, None);
    assert!(rig.rotated().is_empty());
    let rig = of_hive();
    rig.asks(&rig.starts(), For::Later);
    rig.is_stopped(5);
    rig.look(&rig.starts(), 6);
    let words = refusal(&rig, of_nobody(rotates(None)));
    assert!(words.contains("was stopped"), "{words}");
    carried(&rig, rotates(None));
    let rig = of_hive();
    rig.is_given_up(5);
    let words = refusal(&rig, of_nobody(rotates(None)));
    assert!(words.contains("which Hive gave up"), "{words}");
    carried(&rig, rotates(None));
    let rig = of_hive();
    rig.finishes_uncounted(10);
    let words = refusal(&rig, of_nobody(rotates(None)));
    assert!(words.contains("did not say"), "{words}");
    assert!(rig.sessions.asked.lock().expect("one thread").is_empty());
}
