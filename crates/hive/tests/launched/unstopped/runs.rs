//! Which harness of its sessions the part says runs, for an end in the log that may be that of another process: the one
//! that the system knows by the record of its keeper, and none of which the part knows that it ends.

use super::*;

/// What the part says of the session of the case and of one that it does not hold.
fn says(case: &Case, part: &Launched) -> BTreeMap<SessionId, Record> {
    let other = SessionId::new(at(), [7; RANDOM_BYTES]);
    part.versions().runs(&[case.session, other].into())
}

/// A terminal beside the harness tells its end, and the harness runs on under the next daemon too. Once it ended it is
/// named no more, though the log holds no end of its own.
#[test]
fn a_harness_is_named_for_as_long_as_it_runs() {
    let case = Case::new("launched-part-runs", false);
    case.answers();
    let is_named = BTreeMap::from([(case.session, case.record)]);
    for start in 0..2 {
        let part = case.starts_within(ACT_MOST);
        case.daemon.within("the part follows the session", || {
            says(&case, &part) == is_named
        });
        let of = id_in(&case.folder);
        let ends = r#","reason":"other""#;
        hook(&case.daemon, &part, &of, "SessionEnd", ends);
        assert_eq!(
            says(&case, &part),
            is_named,
            "the end of another one: {start}"
        );
        let of_none = part.versions().runs(&BTreeSet::new());
        assert!(of_none.is_empty(), "it was not asked");
        if start == 1 {
            kill(case.record.harness);
            case.daemon
                .within("the harness is gone", || says(&case, &part).is_empty());
        }
    }
}

/// A stop is kept for the harness, and its keeper does not take it: the end in the log is that of the stop, whatever
/// runs.
#[test]
fn a_harness_that_is_to_stop_is_not_named() {
    let case = Case::new("launched-part-runs-stopped", false);
    case.answers();
    let part = case.starts_within(ACT_MOST);
    case.daemon.within("the part follows the session", || {
        !says(&case, &part).is_empty()
    });
    let _ = busy_keeper(&case.folder);
    case.stops(&part);
    case.runs_on();
    assert!(harness_runs(&case), "the premise");
    assert_eq!(says(&case, &part), BTreeMap::new());
    case.answers();
    case.lets_go(&part);
}

/// The system gave the id of the harness to another program since. And a harness whose stream the part does not
/// follow is one of which it does not know how far it is.
#[test]
fn a_process_that_is_not_known_to_be_the_harness_is_not_named() {
    let case = Case::new("launched-part-runs-another", false);
    let part = case.starts();
    case.daemon
        .within("the part holds the session", || part.held().len() == 1);
    assert!(harness_runs(&case), "the premise");
    assert_eq!(
        says(&case, &part),
        BTreeMap::new(),
        "its keeper takes no ask"
    );
    drop(part);
    case.nothing_runs_on();
    let start = case.record.start.map(|start| start + 1);
    tree_left(
        &case.folder,
        &Record {
            start,
            ..case.record
        },
    );
    case.answers();
    let part = case.starts_within(ACT_MOST);
    case.is_followed();
    assert_eq!(
        says(&case, &part),
        BTreeMap::new(),
        "another program has its id"
    );
    tree_left(&case.folder, &case.record);
}
