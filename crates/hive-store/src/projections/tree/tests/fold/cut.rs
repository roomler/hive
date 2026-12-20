//! The tree kept up is the tree rebuilt from the log, for any cut of the log into batches, with
//! folds: what the three keep is a function of the log alone, and never of how it came in. Every
//! play of the fold tests, as it stands and with a late event of each of its sessions, comes in
//! batches of 1, 3 and 64. A daemon kept up catches up each batch through the net of the fold and
//! folds at the time of its latest event. A daemon that starts over the same log rebuilds it,
//! folding as it goes, and folds at its first tick at that time. Every value that the three keep is
//! held, by the whole state of each: which runs, agents and sessions stand, what parts leave to
//! their agent (`Left`) and to the sessions that continue them (`Kept`), the floors of the runs,
//! the places, and all else; and so are the groups folded, with the keys of each.
//!
//! Parts fold as the daemon folds them: a part only in the fold in which the rest of its group
//! folds, and a rest only where its agents hold no session outside it and the parts of that fold
//! (the daemon's `Wholes`); the start, which does not know the groups of the fold, leaves a part
//! and such a rest to the first tick; and a group that comes back brings its parts back with it,
//! by the rows of its runs that name them (the daemon's `with_parts`), and only then does the
//! bring-back end (`Followers::catch_up_folded_then`), as the daemon's catch up calls it after
//! `with_parts` in #732. The same property with
//! parts folding on their own while the rest stands is the gate of lifting the daemon's predicate
//! that holds a part back, and waits for that lift.

use std::collections::btree_map::Entry;

use super::*;
use crate::contract::{Reader, StoreError};
use crate::log::follow::{Differs, Unequal};

/// The plays of the fold tests, by name.
const PLAYS: [(&str, Play); 14] = [
    ("daily", daily),
    ("lead", lead),
    ("chain", chain),
    ("daily_with_a_late_end", daily_with_a_late_end),
    ("a_late_worker", a_late_worker),
    ("daily_stating_one_id", daily_stating_one_id),
    ("chain_with_a_late_life", chain_with_a_late_life),
    ("daily_resumed_by_hand", daily_resumed_by_hand),
    ("a_worker_back_by_its_run", a_worker_back_by_its_run),
    ("a_worker_back_by_its_end", a_worker_back_by_its_end),
    (
        "a_worker_of_a_lead_that_ended",
        a_worker_of_a_lead_that_ended,
    ),
    (
        "a_worker_between_of_a_lead_that_ended",
        a_worker_between_of_a_lead_that_ended,
    ),
    ("daily_beside_a_chain", daily_beside_a_chain),
    (
        "daily_beside_an_agent_by_hand",
        daily_beside_an_agent_by_hand,
    ),
];

/// The cuts of the log: how many events each batch holds.
const CUTS: [usize; 3] = [1, 3, 64];

/// How the parts of a group fold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parts {
    /// Only in the fold in which the rest of their group folds, as the daemon folds them.
    Whole,
    /// On their own, while the rest of their group stands.
    Alone,
}

/// A log of the property, by what it plays.
struct Case {
    play: &'static str,
    name: String,
    texts: Vec<String>,
}

/// Every log of the property: each play worked every day and every third day for twelve days, as
/// it stands, and with a late event of each of its sessions in three ways: a turn on the fourteenth
/// day; a turn and an end on the fourteenth day and a turn of the last session on the seventeenth;
/// and a turn on the sixth day, between the days that folded, and a turn of the last session on
/// the seventeenth.
fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (play_name, play) in PLAYS {
        for gap in [1_u8, 3] {
            let mut log = Log::new();
            let mut before = None;
            for day in 0..12_u8 {
                if day % gap == 0 {
                    play(&mut log, day, before, u64::from(day) * DAY + 100);
                    before = Some(day);
                }
            }
            let sessions: Vec<Ids> = log
                .texts
                .iter()
                .filter_map(|text| event_of(text))
                .filter(|event| matches!(event.data, Data::SessionStarted(_)))
                .filter_map(|event| Some((event.run?, event.agent?, event.session?)))
                .collect();
            let base = log.texts.clone();
            cases.push(Case {
                play: play_name,
                name: format!("{play_name} every {gap} days"),
                texts: base.clone(),
            });
            let Some(last) = sessions.last().copied() else {
                continue;
            };
            for (n, ids) in sessions.iter().enumerate() {
                for variant in 0..3 {
                    let mut late = Log::new();
                    late.texts.clone_from(&base);
                    late.made = 200;
                    match variant {
                        0 => late.turn(14 * DAY, *ids),
                        1 => {
                            late.turn(14 * DAY, *ids);
                            late.end(14 * DAY + 5, *ids, EndCause::Closed {}, Source::Hook);
                            late.turn(17 * DAY, last);
                        }
                        _ => {
                            late.turn(5 * DAY + 50, *ids);
                            late.turn(17 * DAY, last);
                        }
                    }
                    cases.push(Case {
                        play: play_name,
                        name: format!("{play_name} every {gap} days, late at {n} in way {variant}"),
                        texts: late.texts,
                    });
                }
            }
        }
    }
    cases
}

/// The agent that a group is a part of, where it is one: the agent of a session of the group that
/// the group does not hold, as the daemon's fold reads it.
fn part_of(tree: &Tree, group: &Group) -> Option<AgentId> {
    group.sessions.iter().find_map(|session| {
        tree.run_and_agent(*session)
            .map(|(_, agent)| agent)
            .filter(|agent| !group.agents.contains(agent))
    })
}

/// Whether the agents of a rest hold no session outside it and the groups of the fold.
fn whole(tree: &Tree, ended: &[Group], rest: &Group) -> bool {
    rest.agents.iter().all(|agent| {
        tree.sessions(*agent).iter().all(|session| {
            rest.sessions.contains(&session.id)
                || ended.iter().any(|part| part.sessions.contains(&session.id))
        })
    })
}

/// The rows of a group as a fold writes them ([`rows_of`]), or an error where it does not fold:
/// under [`Parts::Whole`], a part folds only where the rest of its group is of the fold, `ended`,
/// and whole, and the rows of the rest are made before its parts leave memory. The start gives no
/// groups of the fold.
fn answers(
    followers: &Followers,
    group: &Group,
    (at, parts, ended): (Timestamp, Parts, &[Group]),
    made: &mut BTreeMap<RunId, Vec<Row>>,
) -> Result<Vec<Row>, StoreError> {
    if parts == Parts::Alone {
        return Ok(rows_of(followers, group, at));
    }
    let tree = of(followers).0;
    let rest = match part_of(tree, group) {
        Some(agent) => ended
            .iter()
            .find(|rest| rest.agents.contains(&agent) && part_of(tree, rest).is_none())
            .cloned(),
        None => Some(group.clone()),
    };
    let Some(rest) = rest.filter(|rest| whole(tree, ended, rest)) else {
        return Err(StoreError::new(
            "a part folds in the fold of the rest of its group",
        ));
    };
    if let Entry::Vacant(rows) = made.entry(rest.run) {
        rows.insert(rows_of(followers, &rest, at));
    }
    Ok(made
        .remove(&group.run)
        .unwrap_or_else(|| rows_of(followers, group, at)))
}

/// Folds what ended a hold before `now`, as a tick of the daemon does.
fn tick(
    followers: &mut Followers,
    now: Timestamp,
    reader: &dyn Reader,
    rows: &mut MemoryFolds,
    parts: Parts,
) {
    let clock = SimulatedClock::new(now);
    let mut folding = Folding::new(hold(), Duration::from_millis(EVERY_MS).expect("a duration"));
    let ended = followers.ended(folding.before_at(now));
    let mut made = BTreeMap::new();
    followers
        .fold(
            &clock,
            &mut folding,
            &mark(),
            reader,
            rows,
            |followers, group| answers(followers, group, (now, parts, &ended), &mut made),
        )
        .expect("the rows in memory are written");
}

/// Brings back the parts of each group of `back` with it, as the catch-up of the daemon does
/// under [`Parts::Whole`]: the rows of the parts of its runs name their sessions, and the key of
/// each that memory does not hold brings its part back. Gives every group brought back.
fn with_parts(
    followers: &mut Followers,
    reader: &dyn Reader,
    rows: &MemoryFolds,
    back: Vec<RunId>,
) -> Vec<RunId> {
    let every = NonZeroUsize::new(usize::MAX).expect("not zero");
    let (mut all, mut next) = (back.clone(), back);
    while !next.is_empty() {
        let mut keys: BTreeSet<Key> = BTreeSet::new();
        for run in &next {
            let group = rows.group(*run).expect("the rows in memory read");
            for run in group.into_iter().flat_map(|group| group.runs) {
                let narrow = Narrow {
                    run: Some(run),
                    ..Narrow::default()
                };
                let page = rows
                    .page(&mark(), PARTS, Order::OldestFirst, None, &narrow, every)
                    .expect("the rows in memory read");
                let tree = of(followers).0;
                keys.extend(
                    (page.iter().filter_map(|row| row.session))
                        .map(Key::Session)
                        .filter(|key| !tree.holds(key)),
                );
            }
        }
        if keys.is_empty() {
            break;
        }
        next = followers
            .back(reader, rows, &keys.into_iter().collect::<Vec<_>>())
            .expect("the store in memory reads");
        next.retain(|run| !all.contains(run));
        all.extend(&next);
    }
    all
}

/// The first difference between the three kept up in batches of `batch` and the three that a
/// start over the whole log rebuilds, and the value that it is of, or `None`.
/// The values that differ between the three kept up in batches of `batch` and the three that a
/// start over the whole log rebuilds, each named by its projection and the field of its state
/// ([`values`]), with what the first says; or `None` where none differs.
fn cut(texts: &[String], batch: usize, parts: Parts) -> Option<(Vec<String>, String)> {
    let mut log = store();
    let reader = log.reader();
    let (mut kept, mut started) = (MemoryFolds::default(), MemoryFolds::default());
    let mut followed = followers(true);
    let mut now = Timestamp::MIN;
    for texts in texts.chunks(batch) {
        log.append(texts.to_vec())
            .expect("the store in memory appends");
        now = (texts.iter().filter_map(|text| event_of(text)))
            .map(|event| event.at)
            .fold(now, Timestamp::max);
        let caught = match parts {
            Parts::Whole => followed.catch_up_folded_then(&reader, &kept, |followed, back| {
                Ok(with_parts(followed, &reader, &kept, back))
            }),
            Parts::Alone => followed.catch_up_folded(&reader, &kept),
        };
        let back = caught.expect("the store in memory reads").back;
        kept.unfold(&back).expect("the rows in memory are removed");
        tick(&mut followed, now, &reader, &mut kept, parts);
    }
    let mut rebuilt = followers(true);
    let mut made = BTreeMap::new();
    rebuilt
        .rebuild_folded(
            &reader,
            &SimulatedClock::new(now),
            &mut Folding::new(hold(), Duration::from_millis(EVERY_MS).expect("a duration")),
            &mark(),
            &mut started,
            |followers, group| answers(followers, group, (now, parts, &[]), &mut made),
        )
        .expect("the store in memory reads");
    tick(&mut rebuilt, now, &reader, &mut started, parts);
    let differs = followed.differs(&rebuilt);
    if !differs.is_empty() {
        let fields = differs.iter().flat_map(values).collect();
        return Some((fields, Unequal::Projections(differs).to_string()));
    }
    let groups = |rows: &MemoryFolds| -> Vec<Option<Group>> {
        let folded = rows.folded().expect("the rows in memory read");
        (folded.iter())
            .map(|at| rows.group_under(&mark(), at.group).expect("the rows read"))
            .collect()
    };
    let (one, other) = (groups(&kept), groups(&started));
    (one != other).then(|| {
        (
            vec!["rows".to_owned()],
            format!("the groups folded are {one:?} kept up and {other:?} rebuilt"),
        )
    })
}

/// The state of a projection by the fields that it shows, each with its lines, in its order.
fn fields_of(state: &str) -> Vec<(&str, Vec<&str>)> {
    let mut fields: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut field = "";
    for line in state.lines() {
        if let Some(name) = line
            .strip_prefix("    ")
            .filter(|rest| !rest.starts_with(' '))
            .and_then(|rest| rest.split(':').next())
            .filter(|name| name.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
        {
            field = name;
        }
        match fields.last_mut() {
            Some((name, lines)) if *name == field => lines.push(line),
            _ => fields.push((field, vec![line])),
        }
    }
    fields
}

/// The values of a projection that differ: each field of its state whose lines differ, named by
/// the projection, in the order that its state shows them.
fn values(differs: &Differs) -> Vec<String> {
    let (one, other) = (fields_of(&differs.followed), fields_of(&differs.rebuilt));
    fn lines<'a>(fields: &'a [(&str, Vec<&str>)], name: &str) -> Option<&'a Vec<&'a str>> {
        (fields.iter())
            .find(|(field, _)| *field == name)
            .map(|(_, lines)| lines)
    }
    let mut names: Vec<&str> = Vec::new();
    for (name, _) in one.iter().chain(&other) {
        if !names.contains(name) {
            names.push(name);
        }
    }
    names
        .into_iter()
        .filter(|name| lines(&one, name) != lines(&other, name))
        .map(|name| format!("{}.{name}", differs.name))
        .collect()
}

/// What differs in a case: its play, its name, the values that differ and what the first says.
type Found = (&'static str, String, Vec<String>, String);

/// Runs every case at every cut, and gives each that differs, at the first cut where it does.
fn differing(parts: Parts) -> Vec<Found> {
    let mut found = Vec::new();
    for case in cases() {
        for batch in CUTS {
            if let Some((fields, says)) = cut(&case.texts, batch, parts) {
                let name = format!("{} in batches of {batch}", case.name);
                found.push((case.play, name, fields, says));
                break;
            }
        }
    }
    found
}

/// The cases that differ, counted by the first value that differs and by the play, with the
/// first few.
fn report(found: &[Found]) -> String {
    let (mut by_value, mut by_play): (BTreeMap<&str, usize>, BTreeMap<&str, usize>) =
        (BTreeMap::new(), BTreeMap::new());
    for (play, _, fields, _) in found {
        let first = fields.first().map_or("none", String::as_str);
        *by_value.entry(first).or_default() += 1;
        *by_play.entry(play).or_default() += 1;
    }
    let first: Vec<String> = (found.iter().take(8))
        .map(|(_, name, fields, says)| format!("{name}: {fields:?}: {says}"))
        .collect();
    format!(
        "{} cases differ; by value {by_value:?}; by play {by_play:?}; the first:\n{}",
        found.len(),
        first.join("\n")
    )
}

/// The case of a play by its name.
fn case(name: &str) -> Case {
    cases()
        .into_iter()
        .find(|case| case.name == name)
        .expect("a case of the plays")
}

/// A conversation resumed by hand each day: its group folds with its parts, a later start brings
/// it back, and the daemon brings its parts back with it. Once every part of an agent is back,
/// the agent keeps nothing of them, neither what they left to it nor what its sessions keep of
/// them, so memory holds what it would hold had they never folded, which a start rebuilds.
#[test]
fn an_agent_whose_parts_are_all_back_keeps_nothing_of_them() {
    let case = case("daily_resumed_by_hand every 1 days");
    for batch in CUTS {
        assert_eq!(
            cut(&case.texts, batch, Parts::Whole),
            None,
            "{} in batches of {batch}: {FOLD}",
            case.name
        );
    }
}

/// A worker in a run of its own folds while its lead stands, and comes back by its run. The
/// session of the lead that hosts it stands in memory, where [`Tree::host`] reads it, so the tree
/// keeps no host for it, as a start that never folded it holds none.
#[test]
fn a_worker_that_comes_back_keeps_no_host_that_memory_holds() {
    let case = case("a_worker_back_by_its_run every 1 days");
    for batch in CUTS {
        assert_eq!(
            cut(&case.texts, batch, Parts::Whole),
            None,
            "{} in batches of {batch}: {FOLD}",
            case.name
        );
    }
}

/// A conversation resumed by hand every third day, whose run the ingest closes an hour after each
/// end: its group folds with its part, and the next start brings the rest back before the daemon
/// brings the part. The floor that the record of the rest holds waits for the end of the
/// bring-back, by when the part is back, so the closes of the run stay in memory as in a start that
/// never folded a part. This leans on the daemon's end of the bring-back after `with_parts`, which
/// stands in #732.
#[test]
fn the_closes_of_a_run_stay_where_its_parts_come_back_with_it() {
    let case = case("chain every 3 days");
    for batch in CUTS {
        assert_eq!(
            cut(&case.texts, batch, Parts::Whole),
            None,
            "{} in batches of {batch}: {FOLD}",
            case.name
        );
    }
}

/// With parts folding as the daemon folds them, the three kept up are the three rebuilt from the
/// log, for every play, every late event and every cut.
#[test]
fn the_tree_kept_up_is_the_tree_rebuilt_for_any_cut_of_the_log_with_parts_whole() {
    let found = differing(Parts::Whole);
    assert!(found.is_empty(), "{}: {FOLD}", report(&found));
}

/// With parts folding on their own while the rest of their group stands, the three kept up are
/// the three rebuilt from the log, for every play, every late event and every cut. This is the
/// gate of the lift of the predicate by which the daemon holds a part back until the rest of its
/// group folds (`Wholes` of its fold), which waits for cost and time to keep what folded parts
/// leave to their run and agent.
#[test]
#[ignore = "waits for the lift of the daemon's predicate that holds a part back until the rest of its group folds"]
fn the_tree_kept_up_is_the_tree_rebuilt_for_any_cut_of_the_log_with_parts_alone() {
    let found = differing(Parts::Alone);
    assert!(found.is_empty(), "{}: {FOLD}", report(&found));
}
