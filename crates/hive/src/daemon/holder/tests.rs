//! The tests of the holders of a connection and of the climb: the climb on trees that the tests
//! draw, and the holders and the climb on the system, with processes of this test executable at
//! the other end of real connections on the loopback address.

use std::cell::Cell;
use std::collections::BTreeMap;

use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;

use super::*;

fn session(n: u8) -> SessionId {
    SessionId::new(
        Timestamp::from_unix_millis(1_893_484_800_000).expect("a time"),
        [n; RANDOM_BYTES],
    )
}

/// The harness of a session, held under the process `id` made at `made`.
fn under(id: u32, made: u64) -> Held {
    Held::Under(Process { id, made })
}

/// A tree that a test draws: what the system says of each id, and the ids asked, in their order.
/// An id that the test names nowhere names no process, and an environment that it names nowhere
/// names no harness.
#[derive(Default)]
struct Drawn {
    named: BTreeMap<u32, Named>,
    asked: Vec<u32>,
    around: BTreeMap<u32, Around>,
    /// The processes whose environments were asked, in their order.
    asked_around: Vec<u32>,
    /// The processes that run another program than that of a harness.
    others: Vec<u32>,
    /// The processes whose programs were asked, in their order.
    asked_role: Vec<u32>,
    /// The one that starts the services of Windows.
    services: Option<u32>,
    /// Whether a holder of which it says nothing of the environment runs no more, as on Linux.
    shows_both: bool,
}

impl Drawn {
    /// Says `around` of the environment of the process `id`.
    fn says_around(&mut self, id: u32, around: Around) -> &mut Self {
        self.around.insert(id, around);
        self
    }

    /// A chain from the root down: each id, made at its time, a child of the one before it.
    fn chain(processes: &[(u32, u64)]) -> Self {
        let mut drawn = Self::default();
        let mut parent = None;
        for (id, made) in processes {
            drawn.says(
                *id,
                Named::Runs {
                    made: Some(*made),
                    parent,
                },
            );
            parent = Some(*id);
        }
        drawn
    }

    fn says(&mut self, id: u32, named: Named) -> &mut Self {
        self.named.insert(id, named);
        self
    }
}

impl Tree for Drawn {
    fn named(&mut self, id: u32) -> Named {
        self.asked.push(id);
        self.named.get(&id).copied().unwrap_or(Named::Gone)
    }

    fn around(&mut self, process: Process) -> Around {
        self.asked_around.push(process.id);
        let around = self.around.get(&process.id).copied();
        around.unwrap_or(Around::Silent)
    }

    fn role(&mut self, process: Process) -> Role {
        self.asked_role.push(process.id);
        if self.others.contains(&process.id) {
            Role::Other
        } else {
            Role::Harness
        }
    }

    fn starts_the_services(&mut self, id: u32) -> bool {
        self.services == Some(id)
    }

    fn shows_both(&self) -> bool {
        self.shows_both
    }
}

/// A tree that no climb may ask.
struct Unasked;

impl Tree for Unasked {
    fn named(&mut self, id: u32) -> Named {
        panic!("the climb asked of {id}, where it had nothing to look for");
    }

    fn around(&mut self, process: Process) -> Around {
        panic!("the climb asked of the environment of {process:?}");
    }

    fn role(&mut self, process: Process) -> Role {
        panic!("the climb asked of the program of {process:?}");
    }

    fn shows_both(&self) -> bool {
        false
    }
}

/// The root 1, made at 10, then 2 at 20, 3 at 30, 4 at 40 and 5 at 50, each the child of the one
/// before it.
fn five() -> Drawn {
    Drawn::chain(&[(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)])
}

/// The harness above a process is one that the climb meets, or one that the environment of a process on
/// the way names and that runs the program of a harness. What was made later under its id is none.
#[test]
fn a_harness_above_is_met_by_the_climb_or_named_by_an_environment() {
    let mut tree = five();
    tree.others = [1, 2, 4, 5].into();
    assert_eq!(harness_above(5, &mut tree), Some(3), "it is met");

    let alone = || {
        let mut tree = five();
        tree.others = [1, 2, 3, 4, 5].into();
        tree
    };
    assert_eq!(harness_above(5, &mut alone()), None, "nothing shows one");
    for (made, found) in [(25, Some(9)), (45, None)] {
        let mut tree = alone();
        // The process 3 was started below the harness 9, which left the tree.
        tree.around.insert(3, Around::Names(9));
        let runs = Named::Runs {
            made: Some(made),
            parent: None,
        };
        tree.says(9, runs);
        assert_eq!(harness_above(5, &mut tree), found, "made at {made}");
        tree.others.push(9);
        assert_eq!(harness_above(5, &mut tree), None, "another program");
    }
    // The climb breaks off, as above a command that a program of Git Bash took out of the tree.
    let mut tree = Drawn::default();
    let orphan = Named::Runs {
        made: Some(50),
        parent: Some(4),
    };
    tree.says(5, orphan);
    tree.others = [5].into();
    assert_eq!(harness_above(5, &mut tree), None);
    tree.around.insert(5, Around::Names(3));
    let runs = Named::Runs {
        made: Some(30),
        parent: None,
    };
    tree.says(3, runs);
    assert_eq!(harness_above(5, &mut tree), Some(3), "it says so itself");
}

fn held(ids: &[u32]) -> Holders {
    Holders::Held(
        ids.iter()
            .map(|id| Holder {
                id: *id,
                end_made: None,
            })
            .collect(),
    )
}

/// The daemon's own end of a connection that a test draws: whether it stands, which a lookup may
/// change.
struct DrawnEnd(Cell<bool>);

impl Looks {
    /// Whose the connection of `own` is alone ([`Looks::told`]).
    fn whose(
        &self,
        own: &dyn OwnEnd,
        harnesses: Vec<(SessionId, Held)>,
        look: impl FnOnce(&[Question]),
    ) -> Whose {
        self.told(own, harnesses, false, look).whose
    }
}

impl OwnEnd for DrawnEnd {
    fn connection(&self) -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    fn stands(&self) -> bool {
        self.0.get()
    }
}

#[test]
fn the_daemons_end_is_looked_at_after_the_holders_and_one_that_stands_no_more_is_untold() {
    let looks = Looks::new();
    let told = |own: &DrawnEnd, lookup: &dyn Fn() -> Holders| {
        looks.whose(own, vec![(session(1), under(3, 30))], |questions| {
            let lookup = |connections: &[Connection]| vec![lookup(); connections.len()];
            look(questions, lookup, &mut five());
        })
    };
    let own = DrawnEnd(Cell::new(true));
    assert_eq!(
        told(&own, &|| held(&[5])),
        Whose::Session(session(1), 3),
        "the end stands, so the holders are those of the connection"
    );
    assert_eq!(
        told(&own, &|| {
            own.0.set(false);
            held(&[5])
        }),
        Whose::Untold(Untold::Gone),
        "a connection reset while the system named the holders, whose two ends a later one may have"
    );
    assert_eq!(
        told(&own, &|| held(&[5])),
        Whose::Untold(Untold::Gone),
        "a connection whose daemon's end stands no more"
    );
}

#[test]
fn a_holder_made_after_the_clients_end_is_a_later_process_and_ends_the_climb_untold() {
    let later = Holders::Held(vec![Holder {
        id: 5,
        end_made: Some(45),
    }]);
    let mut tree = five();
    assert_eq!(
        climbed(&later, &[(session(1), under(9, 5))], &mut tree),
        Whose::Untold(Untold::Ended),
        "the process that the system names as the holder ended: the process 5, made at 50, under the id of the one that made the end at 45"
    );
    assert_eq!(tree.asked, [5], "the climb goes no further");
    let maker = Holders::Held(vec![Holder {
        id: 5,
        end_made: Some(50),
    }]);
    assert_eq!(
        climbed(&maker, &[(session(1), under(3, 30))], &mut five()),
        Whose::Session(session(1), 3),
        "the process made no later than the end"
    );
}

#[test]
fn a_harness_that_holds_the_connection_makes_it_its_sessions() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[3]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1), 3)
    );
    assert_eq!(tree.asked, [3], "the climb ends at the harness");
}

#[test]
fn a_child_of_a_harness_at_any_depth_is_its_sessions() {
    for (harness, made) in [(4, 40), (3, 30), (2, 20), (1, 10)] {
        let mut tree = five();
        assert_eq!(
            climbed(
                &held(&[5]),
                &[
                    (session(9), under(9, 5)),
                    (session(1), under(harness, made))
                ],
                &mut tree
            ),
            Whose::Session(session(1), harness),
            "a child of the harness {harness}"
        );
    }
}

#[test]
fn a_climb_that_meets_no_harness_ends_at_the_root_with_no_session() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(9, 5))], &mut tree),
        Whose::NoSession
    );
    assert_eq!(tree.asked, [5, 4, 3, 2, 1], "it climbs to the root");
}

#[test]
fn a_climb_ends_at_a_process_made_before_every_harness_and_asks_no_further() {
    let mut tree = five();
    tree.says(2, Named::Refused);
    assert_eq!(
        climbed(
            &held(&[4]),
            &[(session(1), under(9, 35)), (session(2), under(8, 60))],
            &mut tree
        ),
        Whose::NoSession,
        "the process 3, made at 30, was made before every harness, so 2, which the system refuses, is not asked"
    );
    assert_eq!(tree.asked, [4, 3]);
}

#[test]
fn a_harness_under_the_id_of_a_process_made_at_another_time_is_another_process() {
    let mut tree = five();
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 31))], &mut tree),
        Whose::NoSession,
        "the id 3 names a process made at 30, and the harness was made at 31"
    );
}

#[test]
fn a_parent_made_after_its_child_is_a_later_process_and_the_connection_is_not_placed() {
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: Some(60),
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Unplaced(Untold::Gone, Around::Silent),
        "the parent of 5 ended, and a later process took its id"
    );
    assert_eq!(tree.asked, [5, 4], "the climb goes no further");
}

/// Windows gives the id of a parent that ended to any later process, so also to one below the child of that
/// parent: to the sender of a request, to its shell or to its terminal. The climb then comes by one id twice and
/// meets no circle: the connection is not placed, as where any other process took the id, and it counts for what
/// the environments on the climb say.
#[test]
fn a_parent_that_ended_is_gone_also_where_a_process_of_the_climb_took_its_id() {
    let of_a_session = Whose::Session(session(1), 9);
    for took in [5, 4, 3] {
        for (around, told) in [
            (
                Around::Silent,
                Whose::Unplaced(Untold::Gone, Around::Silent),
            ),
            (
                Around::Unread,
                Whose::Unplaced(Untold::Gone, Around::Unread),
            ),
            (Around::Bare, Whose::Untold(Untold::Bare)),
            (Around::Names(9), of_a_session),
        ] {
            let mut tree = five();
            let runs = |made, parent| Named::Runs {
                made: Some(made),
                parent,
            };
            // What started 2 ended. The harness 9 of the session runs, and none of the five stands below it.
            tree.says(2, runs(20, Some(took))).says(9, runs(15, None));
            for id in 2..=5 {
                tree.says_around(id, around);
            }
            assert_eq!(
                climbed(&held(&[5]), &[(session(1), under(9, 15))], &mut tree),
                told,
                "the process {took} took the id of what started 2, and each says {around:?}"
            );
        }
    }
}

#[test]
fn a_climb_that_breaks_off_above_the_holder_is_not_placed_and_at_the_holder_untold() {
    let not_placed = |why| Whose::Unplaced(why, Around::Silent);
    let failed = Whose::Untold(Untold::Unanswered);
    for (named, above, of_the_holder) in [
        (Named::Gone, not_placed(Untold::Gone), Untold::Ended),
        (Named::Refused, not_placed(Untold::Refused), Untold::Refused),
        (Named::Unanswered, failed, Untold::Unanswered),
    ] {
        let mut tree = five();
        tree.says(4, named);
        assert_eq!(
            climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
            above,
            "a parent of which the system says {named:?}"
        );
        let mut tree = five();
        tree.says(5, named);
        assert_eq!(
            climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
            Whose::Untold(of_the_holder),
            "a holder of which the system says {named:?} is nobody that it names"
        );
    }
}

/// Of processes that hide, one holds the connection and nobody says which: it may be a session's where
/// one of them stands below that session, it is none's where every climb ends with no session, and a
/// climb that breaks off is a doubt. Neither names anybody, so each is untold.
#[test]
fn a_connection_that_a_hidden_process_holds_is_judged_by_every_one_that_hides() {
    let hidden = |ids: &[u32]| {
        let holder = |id: &u32| Holder {
            id: *id,
            end_made: None,
        };
        Holders::Hidden(ids.iter().map(holder).collect())
    };
    let runs = |made, parent| Named::Runs {
        made: Some(made),
        parent,
    };
    // 5 stands below the harness 3. 20 is a program of the person's below 1, 21 is gone, what started 22
    // is gone, and the system refuses to say anything of 23.
    let tree = || {
        let mut tree = five();
        tree.says(20, runs(200, Some(1)));
        tree.says(22, runs(220, Some(21)));
        tree.says(23, Named::Refused);
        tree
    };
    let below = Untold::HiddenBelow(session(1), 3);
    for (ids, why) in [
        (&[20][..], Untold::Hidden),
        (&[5], below),
        (&[20, 5], below),
        (&[22, 5], below),
        (&[23, 5], below),
        (&[20, 21], Untold::Unanswered),
        (&[22, 20], Untold::Unanswered),
        (&[20, 23], Untold::Refused),
        (&[21, 23], Untold::Refused),
        (&[23, 22], Untold::Refused),
    ] {
        assert_eq!(
            climbed(&hidden(ids), &[(session(1), under(3, 30))], &mut tree()),
            Whose::Untold(why),
            "{ids:?}"
        );
    }
    assert_eq!(
        climbed(&hidden(&[5]), &[], &mut tree()),
        Whose::Untold(Untold::Hidden),
        "no session runs"
    );
}

/// A holder whose environment is empty runs a program that the system still puts in place, so where no climb
/// finds a session nobody can tell yet below what it was started: it is not placed, and the question is asked
/// again. The answer that comes then names its harness, or counts as it is. One whose environment does not
/// read, and one that names none, are asked of once, and an empty one above the holder changes nothing.
#[test]
fn a_holder_whose_environment_is_empty_is_asked_of_once_more() {
    let harnesses = [(session(1), under(3, 30))];
    // 20 is a program whose starter ended, below the root now.
    let told = |said: &[(u32, Around)]| {
        let mut tree = five();
        for (id, parent) in [(20, 1), (21, 20)] {
            tree.says(
                id,
                Named::Runs {
                    made: Some(u64::from(id) * 10),
                    parent: Some(parent),
                },
            );
        }
        for (id, around) in said {
            tree.says_around(*id, *around);
        }
        climbed(&held(&[21]), &harnesses, &mut tree)
    };
    let empty = told(&[(21, Around::Empty)]);
    assert_eq!(empty, Whose::Unplaced(Untold::Unanswered, Around::Empty));
    assert!(empty.asks_again());
    assert_eq!(
        told(&[(21, Around::Names(3))]),
        Whose::Session(session(1), 3),
        "once its program is in place"
    );
    assert_eq!(
        told(&[(21, Around::Empty), (20, Around::Names(3))]),
        Whose::Session(session(1), 3),
        "what stands above it names a harness"
    );
    for said in [
        &[(21, Around::Unread)][..],
        &[(21, Around::Silent)],
        &[(20, Around::Empty)],
    ] {
        assert_eq!(told(said), Whose::NoSession, "{said:?}");
    }
    assert!(!Whose::NoSession.asks_again());
    assert!(!Whose::Unplaced(Untold::Gone, Around::Unread).asks_again());
}

/// Where the system shows the environment of a process to all to whom it shows its connections, a holder that
/// does not give it ended, wherever the climb came to, but where the climb or an environment above it leads
/// to a session. One made before every harness is not asked, one that hides shows neither, and what a process
/// above the holder does not give says nothing.
#[test]
fn a_holder_that_shows_its_connection_and_not_its_environment_has_ended() {
    let orphan = |shows_both, holders: &Holders, said: &[(u32, Around)]| {
        let mut tree = five();
        tree.shows_both = shows_both;
        let runs = |made, parent| Named::Runs {
            made: Some(made),
            parent: Some(parent),
        };
        tree.says(20, runs(200, 1)).says(21, runs(210, 20));
        tree.says(6, runs(15, 1));
        for (id, around) in said {
            tree.says_around(*id, *around);
        }
        climbed(holders, &[(session(1), under(3, 30))], &mut tree)
    };
    let unread = [(21, Around::Unread)];
    let ended = Whose::Untold(Untold::Ended);
    assert_eq!(orphan(true, &held(&[21]), &unread), ended);
    assert!(ended.asks_again());
    assert_eq!(orphan(false, &held(&[21]), &unread), Whose::NoSession);
    let named = [(21, Around::Unread), (20, Around::Names(3))];
    assert_eq!(
        orphan(true, &held(&[21]), &named),
        Whose::Session(session(1), 3)
    );
    for (holder, said) in [
        (21, (20, Around::Unread)),
        (6, (6, Around::Unread)),
        (21, (21, Around::Silent)),
    ] {
        assert_eq!(
            orphan(true, &held(&[holder]), &[said]),
            Whose::NoSession,
            "{holder}, {said:?}"
        );
    }
    let hides = Holders::Hidden(vec![Holder {
        id: 21,
        end_made: None,
    }]);
    assert_eq!(orphan(true, &hides, &unread), Whose::Untold(Untold::Hidden));
    assert_eq!(
        OfTheSystem::default().shows_both(),
        cfg!(target_os = "linux")
    );
}

#[test]
fn holders_that_the_system_does_not_tell_are_untold() {
    for (holders, why) in [
        (Holders::Gone, Untold::Gone),
        (Holders::Held(Vec::new()), Untold::Gone),
        (Holders::AnotherUsers, Untold::AnotherUsers),
        (Holders::Refused, Untold::Refused),
        (Holders::Unanswered, Untold::Unanswered),
    ] {
        assert_eq!(
            climbed(&holders, &[(session(1), under(3, 30))], &mut five()),
            Whose::Untold(why),
            "{holders:?}"
        );
    }
    let mut tree = five();
    tree.says(5, Named::Gone);
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Untold(Untold::Ended),
        "a holder that ended since the system named it"
    );
}

#[test]
fn answers_that_form_no_tree_place_nothing() {
    // Where the system says when it made neither, no time tells a later process from a circle.
    for made in [Some(50), None] {
        let runs = |parent| Named::Runs {
            made,
            parent: Some(parent),
        };
        let mut cycle = Drawn::default();
        cycle.says(5, runs(4)).says(4, runs(5));
        assert_eq!(
            climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut cycle),
            Whose::Untold(Untold::Unanswered),
            "a climb that meets a process twice, both made at {made:?}"
        );
    }
    let most = u32::try_from(CLIMB_MOST).expect("a count");
    // The shells of a session, one in the other, whose harness is the second of them.
    let shells = |many: u32| {
        let each: Vec<(u32, u64)> = (1..=many).map(|id| (id, 100 + u64::from(id))).collect();
        climbed(
            &held(&[many]),
            &[(session(1), under(2, 102))],
            &mut Drawn::chain(&each),
        )
    };
    assert_eq!(shells(900), Whose::Session(session(1), 2));
    assert_eq!(shells(most + 1), Whose::Session(session(1), 2));
    for many in [most + 2, 1100] {
        let told = shells(many);
        assert_eq!(told, Whose::Untold(Untold::Unanswered), "{many} shells");
        assert!(told.asks_again());
    }
    let deep: Vec<(u32, u64)> = (1..=most + 1).map(|id| (id, 100)).collect();
    let mut deep = Drawn::chain(&deep);
    let bottom = most + 1;
    assert_eq!(
        climbed(&held(&[bottom]), &[(session(1), under(0, 99))], &mut deep),
        Whose::Untold(Untold::Unanswered),
        "a climb past the most"
    );
    assert_eq!(deep.asked.len(), CLIMB_MOST);
}

#[test]
fn a_process_whose_time_the_system_does_not_tell_is_climbed_past() {
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: None,
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1), 3),
        "the harness above a process of another user"
    );
    let mut tree = five();
    tree.says(
        4,
        Named::Runs {
            made: None,
            parent: Some(3),
        },
    );
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), under(4, 40))], &mut tree),
        Whose::Unplaced(Untold::Refused, Around::Silent),
        "a process under the id of a harness, and the system does not tell its time"
    );
}

#[test]
fn the_id_of_a_harness_whose_question_failed_is_that_harness_where_no_other_stands_above() {
    assert_eq!(
        climbed(
            &held(&[5]),
            &[(session(1), Held::Unanswered(4))],
            &mut five()
        ),
        Whose::Session(session(1), 4)
    );
    let mut broken = five();
    broken.says(3, Named::Gone);
    assert_eq!(
        climbed(
            &held(&[5]),
            &[(session(1), Held::Unanswered(4))],
            &mut broken
        ),
        Whose::Session(session(1), 4),
        "also where the climb breaks off above it"
    );
    assert_eq!(
        climbed(
            &held(&[5]),
            &[
                (session(1), Held::Unanswered(4)),
                (session(2), under(2, 20))
            ],
            &mut five()
        ),
        Whose::Session(session(2), 2)
    );
    assert_eq!(
        climbed(
            &held(&[5]),
            &[(session(1), Held::Unanswered(7))],
            &mut five()
        ),
        Whose::NoSession,
        "an unanswered harness that the climb does not meet"
    );
    let mut other = five();
    other.others = vec![4];
    let unanswered = [(session(1), Held::Unanswered(4))];
    assert_eq!(
        climbed(&held(&[5]), &unanswered, &mut other),
        Whose::NoSession,
        "a process of the id that runs another program than a harness is none"
    );
}

/// A command whose climb met no harness is the session's where the environment of a process that
/// the climb passed names the harness of one: at the holder, or further up to where the climb broke
/// off or ended.
#[test]
fn a_climb_that_meets_no_harness_goes_on_from_the_harness_that_an_environment_names() {
    // The harness 9, made at 15 below the root, which nothing on the climb descends from.
    let harness = [(session(1), under(9, 15))];
    let beside = || {
        let mut tree = five();
        tree.says(
            9,
            Named::Runs {
                made: Some(15),
                parent: Some(1),
            },
        );
        tree
    };
    for broken in [None, Some(Named::Gone), Some(Named::Refused)] {
        for names in [5, 4] {
            let mut tree = beside();
            if let Some(broken) = broken {
                tree.says(3, broken);
            }
            tree.says_around(names, Around::Names(9));
            assert_eq!(
                climbed(&held(&[5]), &harness, &mut tree),
                Whose::Session(session(1), 9),
                "{names} names it, and the system says {broken:?} of 3"
            );
        }
    }
    // The root was made before the harness, so it was started below none.
    let mut tree = beside();
    tree.says_around(1, Around::Names(9));
    assert_eq!(
        climbed(&held(&[5]), &harness, &mut tree),
        Whose::NoSession,
        "what the root says counts for nothing"
    );
    assert_eq!(tree.asked_around, [5, 4, 3, 2]);
    // Where the climb meets a harness, no environment is asked, and none takes it to another.
    let mut tree = beside();
    tree.says_around(5, Around::Names(9));
    let both = [(session(1), under(9, 15)), (session(2), under(3, 30))];
    assert_eq!(
        climbed(&held(&[5]), &both, &mut tree),
        Whose::Session(session(2), 3)
    );
    assert_eq!(tree.asked_around, Vec::<u32>::new());
}

/// The process that an environment names may have been started below the harness of a session
/// itself, or say below which it was: a harness that no hook named, which another one started.
#[test]
fn the_process_that_an_environment_names_is_climbed_from_as_the_holder_is() {
    let harness = [(session(1), under(9, 15))];
    let runs = |made, parent| Named::Runs {
        made: Some(made),
        parent: Some(parent),
    };
    let mut below = five();
    below
        .says(4, Named::Gone)
        .says(9, runs(15, 1))
        .says(8, runs(25, 9))
        .says_around(5, Around::Names(8));
    assert_eq!(
        climbed(&held(&[5]), &harness, &mut below),
        Whose::Session(session(1), 9),
        "8 was started below the harness 9"
    );
    let mut said = five();
    said.says(4, Named::Gone)
        .says(9, runs(15, 1))
        .says(8, runs(25, 7))
        .says_around(5, Around::Names(8))
        .says_around(8, Around::Names(9));
    assert_eq!(
        climbed(&held(&[5]), &harness, &mut said),
        Whose::Session(session(1), 9),
        "the climb from 8 breaks off at 7, and 8 names the harness 9"
    );
    let mut circle = five();
    circle
        .says(4, Named::Gone)
        .says(8, runs(25, 7))
        .says_around(5, Around::Names(8))
        .says_around(8, Around::Names(5));
    assert_eq!(
        climbed(&held(&[5]), &harness, &mut circle),
        Whose::Unplaced(Untold::Gone, Around::Names(8)),
        "two that name each other are asked once each"
    );
    assert_eq!(circle.asked_around, [5, 8]);
}

/// An environment that leads to no session changes nothing but what is said of a sender that was not
/// placed: one that does not read, one that names a process that is gone, that runs no session, or
/// that was made after the one that names it, and so took the id of the one that is meant.
#[test]
fn an_environment_that_leads_to_no_session_lets_the_sender_pass_and_is_said() {
    let harness = [(session(1), under(9, 60))];
    let mut drawn = five();
    drawn.says(
        9,
        Named::Runs {
            made: Some(60),
            parent: Some(1),
        },
    );
    // The harness was made at 60, so nothing here was started below it, but the watch also holds
    // one made before all, so that the climb goes on.
    let harnesses = [harness[0], (session(2), under(77, 5))];
    for around in [
        Around::Silent,
        Around::Unread,
        Around::Names(6),
        Around::Names(3),
        Around::Names(9),
    ] {
        drawn.says_around(5, around);
        drawn.says(4, Named::Gone);
        assert_eq!(
            climbed(&held(&[5]), &harnesses, &mut drawn),
            Whose::Unplaced(Untold::Gone, around),
            "{around:?}"
        );
        drawn.says(
            4,
            Named::Runs {
                made: Some(40),
                parent: Some(3),
            },
        );
        assert_eq!(
            climbed(&held(&[5]), &harnesses, &mut drawn),
            Whose::NoSession,
            "{around:?}, where the climb ends at the root"
        );
    }
}

/// The person types a command in a terminal that they opened as administrator, while a session runs
/// that was started in another such terminal. What started the terminal has ended, and the system
/// refuses the daemon the environment, as it does for all that the session starts. So the command is
/// refused though it was typed by itself, and the refusal sends the person to a terminal that was not
/// opened as administrator. There the environment reads, and the same command is the person's.
#[test]
fn a_terminal_opened_as_administrator_beside_such_a_session_is_sent_to_an_ordinary_one() {
    use crate::daemon::inbox::sender::{Persons, not_the_persons};
    use hive_core::needs::NeedsYouId;
    let elevated = (session(1), 9);
    // The terminal 2, whose starter 1 is gone, the shells 3 and 4, and the command 5.
    let mut drawn = five();
    drawn.says(1, Named::Gone);
    let harnesses = [(elevated.0, under(elevated.1, 15))];
    let asked = NeedsYouId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
    for (around, refused) in [(Around::Unread, true), (Around::Silent, false)] {
        drawn.says_around(5, around);
        let whose = climbed(&held(&[5]), &harnesses, &mut drawn);
        assert_eq!(whose, Whose::Unplaced(Untold::Gone, around));
        for persons in [
            Persons::Item(asked),
            Persons::Prompt(session(1)),
            Persons::Code,
            Persons::Page,
        ] {
            let not = not_the_persons(whose, persons, None, Some(elevated));
            assert_eq!(not.is_some(), refused, "{persons:?}, {around:?}");
            if let Some(not) = not {
                let says = not.refuses().message;
                let way = "in a terminal that no session started and that was not opened as administrator";
                assert!(says.contains(way), "{persons:?}: {says}");
            }
        }
    }
}

/// The system gives the number of a harness that ended to a later process, so a number that an
/// environment names counts only for a process that is a harness: one that runs the program of one, or
/// one that the watch holds, whatever is said of its program.
#[test]
fn a_number_that_an_environment_names_counts_for_a_harness_alone() {
    let harness = [(session(1), under(9, 15))];
    let runs = |made, parent| Named::Runs {
        made: Some(made),
        parent: Some(parent),
    };
    let drawn = |others: &[u32]| {
        let mut tree = five();
        tree.says(4, Named::Gone)
            .says(9, runs(15, 1))
            .says(8, runs(25, 9));
        tree.others.extend(others);
        tree
    };
    for (names, others, whose) in [
        (8, &[][..], Whose::Session(session(1), 9)),
        (8, &[8], Whose::Unplaced(Untold::Gone, Around::Names(8))),
        (9, &[9], Whose::Session(session(1), 9)),
    ] {
        let mut tree = drawn(others);
        tree.says_around(5, Around::Names(names));
        assert_eq!(
            climbed(&held(&[5]), &harness, &mut tree),
            whose,
            "{names} is named, and {others:?} run other programs"
        );
    }
}

/// Of a sender that was not placed it is said what its own environment is, which holds what every
/// process above it handed down: that it does not read stays said, whatever one above it names. One
/// that names no harness is said to name what one above it does. Of one that shows a part alone it is said
/// what one above it shows, as of the process of a browser below the browser of the person, to which it
/// gives a few variables.
#[test]
fn what_is_said_of_a_sender_is_what_its_own_environment_is() {
    let harness = [(session(1), under(77, 5))];
    for (own, above, said) in [
        (Around::Unread, Around::Silent, Around::Unread),
        (Around::Unread, Around::Names(6), Around::Unread),
        (Around::Silent, Around::Unread, Around::Silent),
        (Around::Silent, Around::Names(6), Around::Names(6)),
        (Around::Names(7), Around::Names(6), Around::Names(7)),
        (Around::Unread, Around::Bare, Around::Unread),
        (Around::Silent, Around::Bare, Around::Silent),
        (Around::Silent, Around::Ended, Around::Silent),
        (Around::Names(7), Around::Bare, Around::Names(7)),
        (Around::Bare, Around::Silent, Around::Silent),
        (Around::Bare, Around::Names(6), Around::Names(6)),
    ] {
        let mut tree = five();
        tree.says(3, Named::Gone)
            .says_around(5, own)
            .says_around(4, above);
        assert_eq!(
            climbed(&held(&[5]), &harness, &mut tree),
            Whose::Unplaced(Untold::Gone, said),
            "{own:?} below {above:?}"
        );
    }
    // The system does not say when it made the holder, as macOS of another user's, so no
    // environment is asked of it.
    let mut tree = five();
    let untimed = Named::Runs {
        made: None,
        parent: Some(4),
    };
    tree.says(5, untimed).says(4, Named::Gone);
    assert_eq!(
        climbed(&held(&[5]), &harness, &mut tree),
        Whose::Unplaced(Untold::Gone, Around::Unread)
    );
    assert_eq!(tree.asked_around, Vec::<u32>::new());
}

/// A holder that ended before its environment was asked for is nobody's, wherever the climb from it came to,
/// since it may have left its tree. One that shows a part of its environment is nobody's where the climb
/// broke off and nothing that it passed shows more. Whatever leads to a session stays that session's.
#[test]
fn a_holder_that_ended_or_of_which_nothing_says_what_started_it_is_untold() {
    let harness = [(session(1), under(9, 15))];
    let drawn = |own, above, top| {
        let mut tree = five();
        let runs = Named::Runs {
            made: Some(15),
            parent: Some(1),
        };
        tree.says(9, runs).says(2, top);
        for id in 2..=4 {
            tree.says_around(id, above);
        }
        tree.says_around(5, own);
        tree
    };
    let stands = Named::Runs {
        made: Some(20),
        parent: Some(1),
    };
    let (ended, bare) = (Whose::Untold(Untold::Ended), Whose::Untold(Untold::Bare));
    let the_sessions = Whose::Session(session(1), 9);
    for (own, above, broke_off, came_to_its_end) in [
        (Around::Bare, Around::Bare, bare, Whose::NoSession),
        (Around::Bare, Around::Ended, bare, Whose::NoSession),
        (Around::Bare, Around::Unread, bare, Whose::NoSession),
        (Around::Bare, Around::Names(9), the_sessions, the_sessions),
        (Around::Ended, Around::Bare, ended, ended),
        (Around::Ended, Around::Silent, ended, ended),
        (Around::Ended, Around::Names(6), ended, ended),
        (Around::Ended, Around::Names(9), the_sessions, the_sessions),
    ] {
        for (top, whose) in [(Named::Gone, broke_off), (stands, came_to_its_end)] {
            assert_eq!(
                climbed(&held(&[5]), &harness, &mut drawn(own, above, top)),
                whose,
                "{own:?} below {above:?}, and above them {top:?}"
            );
        }
        let in_the_tree = [(session(1), under(3, 30))];
        assert_eq!(
            climbed(
                &held(&[5]),
                &in_the_tree,
                &mut drawn(own, above, Named::Gone)
            ),
            Whose::Session(session(1), 3),
            "{own:?} below {above:?} in the tree of the session"
        );
    }
}

/// Where a name is asked for, a harness that no session names and that started the holder is told: on the climb,
/// also below or above one that a session names, and before every one that does, and by an environment, also where it
/// runs no more or another process has its id. What stands above the harness of a session says nothing.
#[test]
fn a_harness_that_no_session_names_is_told_where_a_name_is_asked_for() {
    let none: &[(SessionId, Held)] = &[];
    let of = |id, made| vec![(session(1), under(id, made))];
    let gone = Around::Names(77);
    // The process of the root to the holder that run the program of a harness, those that the environment of a
    // process names, the harnesses that are held, and the one that is told.
    for (case, harnesses, around, held_ones, told) in [
        ("none", &[][..], None, none.to_vec(), Below::NoHarness),
        (
            "no session at all",
            &[3],
            None,
            none.to_vec(),
            Below::Harness(3),
        ),
        (
            "the holder itself",
            &[5],
            None,
            none.to_vec(),
            Below::Harness(5),
        ),
        ("of a session", &[3], None, of(3, 30), Below::NoHarness),
        (
            "below that of a session",
            &[4, 2],
            None,
            of(2, 20),
            Below::Harness(4),
        ),
        (
            "above that of a session",
            &[4, 2],
            None,
            of(4, 40),
            Below::NoHarness,
        ),
        (
            "made before that of a session",
            &[2],
            None,
            of(9, 45),
            Below::Harness(2),
        ),
        (
            "not answered of",
            &[3],
            None,
            vec![(session(1), Held::Unanswered(3))],
            Below::NoHarness,
        ),
        (
            "a later process under its id",
            &[3],
            None,
            of(3, 29),
            Below::Harness(3),
        ),
        (
            "an environment names one that ended",
            &[],
            Some((5, gone)),
            of(9, 45),
            Below::Harness(77),
        ),
        (
            "one above the holder does",
            &[],
            Some((3, gone)),
            of(9, 45),
            Below::Harness(77),
        ),
        (
            "one above that of a session does",
            &[4],
            Some((2, gone)),
            of(4, 40),
            Below::NoHarness,
        ),
        (
            "an environment names that of a session",
            &[],
            Some((5, Around::Names(8))),
            of(8, 25),
            Below::NoHarness,
        ),
        (
            "it was made after the one that names it",
            &[],
            Some((2, Around::Names(8))),
            of(8, 25),
            Below::Harness(8),
        ),
        (
            "an environment that does not read",
            &[],
            Some((5, Around::Unread)),
            of(9, 45),
            Below::NoHarness,
        ),
    ] {
        let mut drawn = five();
        drawn.says(
            8,
            Named::Runs {
                made: Some(25),
                parent: Some(1),
            },
        );
        drawn.others = (1..=8).filter(|id| !harnesses.contains(id)).collect();
        if let Some((id, around)) = around {
            drawn.says_around(id, around);
        }
        let looks = Looks::new();
        let own = DrawnEnd(Cell::new(true));
        let mut tree = Once::new(drawn);
        let mut asks = |for_a_name| {
            looks.told(&own, held_ones.clone(), for_a_name, |questions| {
                look(questions, |of| vec![held(&[5]); of.len()], &mut tree);
            })
        };
        let whose = asks(false);
        assert_eq!(whose.below, Below::NoHarness, "{case}: it is not asked for");
        let named = asks(true);
        assert_eq!(named.below, told, "{case}");
        assert_eq!(named.whose, whose.whose, "{case}: whose it is stays");
    }
}

/// Of a holder that the system does not name, of a parent that is a later process, and of a tree that is none,
/// no harness is told. Where the holder and what the climb passed show no environment, nothing says that none
/// started it, whether a session is known or not. One that shows it is enough, and so is a climb to the root, but
/// for a holder that ended.
#[test]
fn a_climb_that_broke_off_where_nothing_shows_an_environment_says_so() {
    let runs = |made, parent| Named::Runs {
        made: Some(made),
        parent: Some(parent),
    };
    let known = vec![(session(1), under(9, 15))];
    let says = |drawn: &mut Drawn, case: &str| {
        drawn.others = vec![1, 2, 3, 4, 5];
        let alone = below(&held(&[5]), &[], drawn);
        assert_eq!(
            below(&held(&[5]), &known, drawn),
            alone,
            "{case}: beside a session"
        );
        alone
    };
    let hides = [Around::Ended, Around::Bare, Around::Unread];
    for (id, named) in [
        (4, Named::Gone),
        (4, Named::Refused),
        (4, Named::Unanswered),
        (4, runs(60, 3)),
        (4, runs(40, 5)),
        (3, Named::Gone),
    ] {
        for around in hides {
            let mut drawn = five();
            drawn.says(id, named);
            drawn.says_around(4, around).says_around(5, around);
            let case = format!("{id} {named:?}, {around:?}");
            assert_eq!(says(&mut drawn, &case), Below::Unshown, "{case}");
            for shows in [4, 5] {
                // Of a holder that ended nothing above it says what started it.
                let passed =
                    shows == 5 || (around != Around::Ended && (id == 3 || named == runs(40, 5)));
                drawn.says_around(4, around).says_around(5, around);
                drawn.says_around(shows, Around::Silent);
                let expected = match passed {
                    true => Below::NoHarness,
                    false => Below::Unshown,
                };
                assert_eq!(
                    says(&mut drawn, &case),
                    expected,
                    "{case}, {shows} shows it"
                );
            }
        }
    }
    for named in [Named::Gone, Named::Refused, Named::Unanswered] {
        let mut drawn = five();
        drawn.says(5, named);
        assert_eq!(says(&mut drawn, "the holder"), Below::Unshown, "{named:?}");
    }
    for around in hides {
        let mut drawn = five();
        for id in 1..=5 {
            drawn.says_around(id, around);
        }
        let at_the_root = match around {
            Around::Ended => Below::Unshown,
            _ => Below::NoHarness,
        };
        assert_eq!(says(&mut drawn, "to the root"), at_the_root, "{around:?}");
        // The harness of a session that the watch holds started it, which nothing on the way shows.
        let of_a_session = vec![(session(1), under(3, 30))];
        drawn.says(2, Named::Gone);
        let theirs = below(&held(&[5]), &of_a_session, &mut drawn);
        assert_eq!(theirs, Below::NoHarness, "{around:?}, of a session");
        let mut drawn = five();
        // Of two holders the harness of one is told before what nothing says of the other.
        drawn.says(6, runs(60, 77)).says_around(6, around);
        drawn.others = vec![1, 2, 4, 5, 6];
        assert_eq!(below(&held(&[6]), &[], &mut drawn), Below::Unshown);
        assert_eq!(below(&held(&[2, 6]), &[], &mut drawn), Below::Unshown);
        assert_eq!(below(&held(&[6, 2]), &[], &mut drawn), Below::Unshown);
        assert_eq!(below(&held(&[6, 5]), &[], &mut drawn), Below::Harness(3));
    }
    let mut drawn = five();
    drawn.others = vec![1, 2, 4, 5];
    assert_eq!(below(&held(&[5]), &[], &mut drawn), Below::Harness(3));
    let any = below(&held(&[2, 5]), &[], &mut drawn);
    assert_eq!(any, Below::Harness(3), "of any holder");
    let none = below(&Holders::Gone, &[], &mut drawn);
    assert_eq!(none, Below::NoHarness, "the system names no holder");
    // A process of which the system gives no time is climbed past.
    let no_time = Named::Runs {
        made: None,
        parent: Some(3),
    };
    drawn.says(4, no_time);
    assert_eq!(below(&held(&[5]), &[], &mut drawn), Below::Harness(3));
    // The time of the one below it counts on: a later process under the id of the parent started none of them.
    drawn.says(3, runs(60, 2)).says_around(5, Around::Unread);
    assert_eq!(below(&held(&[5]), &[], &mut drawn), Below::Unshown);
}

/// A holder whose environment is empty does not say yet below what it was started, and another program that took it
/// up when its starter ended cannot say it: so nothing says it, at the root as well, and the question is asked again.
/// A harness that the climb meets says it, and so does an environment above that names one. An empty one above the
/// holder is as one that does not read.
#[test]
fn a_holder_whose_environment_is_empty_does_not_say_yet_what_started_it() {
    let known = vec![(session(1), under(9, 15))];
    let told = |empty: u32, above: Option<(u32, Around)>, drawn: &mut Drawn| {
        drawn.says(
            8,
            Named::Runs {
                made: Some(25),
                parent: Some(1),
            },
        );
        drawn.others.extend([1, 2, 4, 5, 8]);
        drawn.says_around(empty, Around::Empty);
        if let Some((id, around)) = above {
            drawn.says_around(id, around);
        }
        let alone = below(&held(&[5]), &[], drawn);
        assert_eq!(below(&held(&[5]), &known, drawn), alone, "beside a session");
        alone
    };
    let none = || {
        let mut drawn = five();
        drawn.others.push(3);
        drawn
    };
    for above in [None, Some((4, Around::Unread)), Some((4, Around::Empty))] {
        assert_eq!(told(5, above, &mut none()), Below::Unshown, "{above:?}");
        let mut broken_off = none();
        broken_off.says(2, Named::Gone);
        assert_eq!(
            told(5, above, &mut broken_off),
            Below::Unshown,
            "{above:?}, and the climb breaks off"
        );
        assert_eq!(told(5, above, &mut five()), Below::Harness(3), "{above:?}");
    }
    assert!(
        Told {
            whose: Whose::NoSession,
            below: Below::Unshown
        }
        .asks_again()
    );
    let gone = Some((4, Around::Names(77)));
    assert_eq!(told(5, gone, &mut none()), Below::Harness(77));
    let of_a_session = [(session(1), under(8, 25))];
    let mut drawn = none();
    drawn.says(
        8,
        Named::Runs {
            made: Some(25),
            parent: Some(1),
        },
    );
    drawn.others = vec![1, 2, 3, 4, 5, 8];
    drawn
        .says_around(5, Around::Empty)
        .says_around(4, Around::Names(8));
    let theirs = below(&held(&[5]), &of_a_session, &mut drawn);
    assert_eq!(
        theirs,
        Below::NoHarness,
        "one above it names that of a session"
    );
    let mut services = none();
    services.services = Some(3);
    services.says(2, Named::Gone);
    let below_them = told(5, None, &mut services);
    assert_eq!(below_them, Below::Unshown, "below what starts the services");
    // One above the holder.
    assert_eq!(
        told(4, None, &mut none()),
        Below::NoHarness,
        "the holder names none"
    );
    let unread = Some((5, Around::Unread));
    assert_eq!(
        told(4, unread, &mut none()),
        Below::NoHarness,
        "to the root"
    );
    let mut broken_off = none();
    broken_off.says(3, Named::Gone);
    assert_eq!(told(4, unread, &mut broken_off), Below::Unshown);
}

/// A holder that ended under the look says no more below what it was started, and one that Linux shows and whose
/// environment does not read is on its way out: so nothing says it, at the root as well, and the question is asked
/// again. So it is where a process above the holder ended, while nothing below that one showed an environment. A
/// harness that is met says it, and so does an environment that names one.
#[test]
fn what_ended_under_the_look_does_not_say_what_started_it() {
    let (ended, unread, bare) = (Around::Ended, Around::Unread, Around::Bare);
    let holder = Holder {
        id: 5,
        end_made: None,
    };
    for (case, shows_both, said, expected) in [
        ("the holder ended", false, &[(5, ended)][..], Below::Unshown),
        ("on Linux", true, &[(5, ended)], Below::Unshown),
        ("on its way out", true, &[(5, unread)], Below::Unshown),
        ("not shown", false, &[(5, unread)], Below::NoHarness),
        (
            "one above does not read",
            true,
            &[(4, unread)],
            Below::NoHarness,
        ),
        (
            "a name above",
            true,
            &[(5, unread), (3, Around::Names(8))],
            Below::NoHarness,
        ),
        (
            "a harness that went",
            true,
            &[(5, ended), (4, Around::Names(77))],
            Below::Harness(77),
        ),
        (
            "below a script",
            false,
            &[(5, bare), (4, ended)],
            Below::Unshown,
        ),
        (
            "further up",
            false,
            &[(5, bare), (4, unread), (3, ended)],
            Below::Unshown,
        ),
        ("the holder says it", false, &[(4, ended)], Below::NoHarness),
        (
            "one between says it",
            false,
            &[(5, bare), (3, ended)],
            Below::NoHarness,
        ),
    ] {
        let mut drawn = five();
        drawn.shows_both = shows_both;
        drawn.says(
            8,
            Named::Runs {
                made: Some(25),
                parent: Some(1),
            },
        );
        for (id, around) in said {
            drawn.says_around(*id, *around);
        }
        let known = [(session(1), under(8, 25))];
        // A harness on the way is met, whatever the environments say.
        drawn.others = vec![1, 3, 4, 5, 8];
        let met = below(&held(&[5]), &known, &mut drawn);
        let above = match expected {
            Below::Harness(_) => expected,
            _ => Below::Harness(2),
        };
        assert_eq!(met, above, "{case}, below a harness");
        drawn.others.push(2);
        assert_eq!(below(&held(&[5]), &known, &mut drawn), expected, "{case}");
        if said == [(5, unread)] {
            let hides = below(&Holders::Hidden(vec![holder]), &known, &mut drawn);
            assert_eq!(hides, Below::NoHarness, "{case}: one that hides runs on");
        }
    }
}

/// Of the processes that hide, any may hold the connection. So a harness above one of them counts, and where none
/// stands above any, none is told: the ssh server of a tunnel is no harness's.
#[test]
fn a_harness_above_a_hidden_process_may_have_started_what_holds_the_connection() {
    let hidden = |ids: &[u32]| {
        let holder = |id: &u32| Holder {
            id: *id,
            end_made: None,
        };
        Holders::Hidden(ids.iter().map(holder).collect())
    };
    let mut drawn = five();
    drawn.others = vec![1, 2, 4, 5, 20];
    drawn.says(
        20,
        Named::Runs {
            made: Some(200),
            parent: Some(1),
        },
    );
    for id in [4, 5, 20] {
        drawn.says_around(id, Around::Unread);
    }
    let known = [(session(1), under(3, 30))];
    for (ids, alone) in [
        (&[20][..], Below::NoHarness),
        (&[5], Below::Harness(3)),
        (&[20, 5], Below::Harness(3)),
    ] {
        assert_eq!(below(&hidden(ids), &[], &mut drawn), alone, "{ids:?}");
        let of_a_session = below(&hidden(ids), &known, &mut drawn);
        assert_eq!(of_a_session, Below::NoHarness, "{ids:?}, of a session");
    }
    for holders in [Holders::AnotherUsers, Holders::Refused, Holders::Unanswered] {
        assert_eq!(
            below(&holders, &[], &mut drawn),
            Below::NoHarness,
            "{holders:?}"
        );
    }
}

/// What starts the services of Windows has no starter that runs, and a climb that comes to it is at the root,
/// though nothing on the way shows an environment. Below it a harness and a climb that broke off count as anywhere.
#[test]
fn a_climb_to_what_starts_the_services_ends_at_the_root() {
    for (services, expected) in [(Some(3), Below::NoHarness), (None, Below::Unshown)] {
        let mut drawn = five();
        drawn.services = services;
        drawn.others = vec![1, 2, 3, 4, 5];
        drawn.says(2, Named::Gone);
        for id in 3..=5 {
            drawn.says_around(id, Around::Unread);
        }
        let mut tree = Once::new(drawn);
        assert_eq!(below(&held(&[5]), &[], &mut tree), expected, "{services:?}");
    }
    let mut drawn = five();
    drawn.services = Some(3);
    drawn.others = vec![1, 2, 3, 5];
    drawn.says(2, Named::Gone).says_around(5, Around::Unread);
    assert_eq!(below(&held(&[5]), &[], &mut drawn), Below::Harness(4));
    drawn.says(4, Named::Gone);
    assert_eq!(below(&held(&[5]), &[], &mut drawn), Below::Unshown);
}

/// One look asks the system once of the environment and of the program of a process, for every
/// question that comes to it.
#[test]
fn a_look_asks_once_of_each_environment_and_of_each_program() {
    let mut drawn = five();
    drawn
        .says(4, Named::Gone)
        .says(
            8,
            Named::Runs {
                made: Some(25),
                parent: Some(1),
            },
        )
        .says_around(5, Around::Names(8));
    drawn.others.push(8);
    let questions: Vec<Question> = (1..=3)
        .map(|port| Question {
            connection: Connection {
                daemon: "127.0.0.1:50000".parse().expect("an end"),
                client: SocketAddr::new([127, 0, 0, 1].into(), port),
            },
            harnesses: vec![(session(1), under(9, 15))],
            for_a_name: false,
            answer: Arc::default(),
        })
        .collect();
    let mut tree = Once::new(drawn);
    let lookup = |connections: &[Connection]| vec![held(&[5]); connections.len()];
    look(&questions, lookup, &mut tree);
    for question in &questions {
        let told = *locked(&question.answer);
        let unplaced = Whose::Unplaced(Untold::Gone, Around::Names(8));
        assert_eq!(told, Some(unplaced.into()));
    }
    assert_eq!(tree.tree.asked_around, [5]);
    assert_eq!(tree.tree.asked_role, [8]);
}

/// The questions that wait while a look is made are answered by one more: each with its own answer,
/// against its own harnesses, and the system is asked once of each process.
#[test]
fn the_questions_that_wait_are_answered_by_one_look() {
    /// The daemon's end of a connection of the client's port `port`, which stands.
    struct Port(u16);

    impl OwnEnd for Port {
        fn connection(&self) -> Connection {
            Connection {
                daemon: "127.0.0.1:50000".parse().expect("an end"),
                client: SocketAddr::new([127, 0, 0, 1].into(), self.0),
            }
        }

        fn stands(&self) -> bool {
            true
        }
    }

    const WAITING: u16 = 40;
    let looks = Looks::new();
    let taken = Mutex::new(Vec::new());
    let asked = Mutex::new(Vec::new());
    // The client of an even port is below the harness 3, and that of an odd one is the root.
    let answered = |questions: &[Question]| {
        locked(&taken).push(questions.len());
        let mut tree = Once::new(five());
        let lookup = |connections: &[Connection]| {
            let of = |connection: &Connection| match connection.client.port() % 2 {
                0 => held(&[5]),
                _ => held(&[1]),
            };
            connections.iter().map(of).collect()
        };
        look(questions, lookup, &mut tree);
        locked(&asked).push(tree.tree.asked.clone());
    };
    let (began, begins) = std::sync::mpsc::channel();
    let (goes, go) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|threads| {
        let (looks, answered) = (&looks, &answered);
        let first = threads.spawn(move || {
            looks.whose(&Port(2), vec![(session(9), under(3, 30))], |questions| {
                began.send(()).expect("the test waits for it");
                let _ = go.recv();
                answered(questions);
            })
        });
        begins.recv().expect("the first look begins");
        let waiting: Vec<_> = (0..WAITING)
            .map(|n| {
                threads.spawn(move || {
                    let of = session(u8::try_from(n % 4).expect("a small count"));
                    let told = looks.whose(&Port(n), vec![(of, under(3, 30))], answered);
                    (n, of, told)
                })
            })
            .collect();
        // A question that has its answer already did not wait for the first look.
        while locked(&looks.waiting).questions.len() < usize::from(WAITING)
            && !waiting.iter().any(|one| one.is_finished())
        {
            std::thread::yield_now();
        }
        goes.send(()).expect("the first look goes on");
        assert_eq!(
            first.join().expect("an answer"),
            Whose::Session(session(9), 3)
        );
        for waited in waiting {
            let (n, of, told) = waited.join().expect("an answer");
            let whose = match n % 2 {
                0 => Whose::Session(of, 3),
                _ => Whose::NoSession,
            };
            assert_eq!(told, whose, "the question {n}");
        }
    });
    assert_eq!(*locked(&taken), [1, usize::from(WAITING)], "two looks");
    let asked = locked(&asked);
    assert_eq!(asked[0], [5, 4, 3]);
    let mut once = asked[1].clone();
    once.sort_unstable();
    assert_eq!(once, [1, 3, 4, 5], "each process once for all of them");
    assert!(locked(&looks.waiting).questions.is_empty());
}

/// A look that panics answers its questions with no answer of the system, holds no later one up,
/// and leaves nothing that waits for ever.
#[test]
fn a_look_that_panics_leaves_no_question_without_an_answer() {
    let looks = Looks::new();
    let (began, begins) = std::sync::mpsc::channel();
    let (goes, go) = std::sync::mpsc::channel::<()>();
    let ask = |look: &dyn Fn(&[Question])| {
        looks.whose(
            &DrawnEnd(Cell::new(true)),
            vec![(session(1), under(3, 30))],
            look,
        )
    };
    std::thread::scope(|threads| {
        let (ask, looks) = (&ask, &looks);
        let first = threads.spawn(move || {
            ask(&|_| {
                began.send(()).expect("the test waits for it");
                let _ = go.recv();
            })
        });
        begins.recv().expect("the first look begins");
        // Two more wait, and the look that takes both panics.
        let both: Vec<_> = (0..2)
            .map(|_| threads.spawn(move || ask(&|_| panic!("a look of the test fails"))))
            .collect();
        while locked(&looks.waiting).questions.len() < 2
            && !both.iter().any(|one| one.is_finished())
        {
            std::thread::yield_now();
        }
        goes.send(()).expect("the first look goes on");
        assert_eq!(
            first.join().expect("an answer"),
            Whose::Untold(Untold::Unanswered),
            "a look that gave no answer"
        );
        let mut panicked = 0;
        for one in both {
            match one.join() {
                Ok(told) => assert_eq!(told, Whose::Untold(Untold::Unanswered)),
                Err(_) => panicked += 1,
            }
        }
        assert_eq!(panicked, 1, "one look for both, whose thread panicked");
    });
    let told = ask(&|questions| {
        look(questions, |of| vec![held(&[5]); of.len()], &mut five());
    });
    assert_eq!(told, Whose::Session(session(1), 3), "the next look");
}

#[test]
fn with_no_harness_that_runs_a_connection_is_no_sessions_and_nothing_is_asked() {
    assert_eq!(climbed(&held(&[5]), &[], &mut Unasked), Whose::NoSession);
    assert_eq!(
        climbed(&held(&[5]), &[(session(1), Held::Gone(3))], &mut Unasked),
        Whose::NoSession,
        "a harness held as gone is no harness"
    );
}

#[test]
fn a_harness_above_any_holder_makes_the_connection_its_sessions() {
    let mut tree = five();
    tree.says(
        7,
        Named::Runs {
            made: Some(70),
            parent: Some(6),
        },
    )
    .says(6, Named::Refused);
    assert_eq!(
        climbed(&held(&[5, 7]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Session(session(1), 3),
        "one holder is the session's, though the climb of the other breaks off"
    );
    let mut tree = five();
    tree.says(
        7,
        Named::Runs {
            made: Some(70),
            parent: Some(6),
        },
    )
    .says(6, Named::Refused)
    .says(
        8,
        Named::Runs {
            made: Some(80),
            parent: Some(1),
        },
    );
    assert_eq!(
        climbed(&held(&[7, 8]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Unplaced(Untold::Refused, Around::Silent),
        "no holder is the session's, and the climb of one breaks off"
    );
    tree.says(8, Named::Gone);
    assert_eq!(
        climbed(&held(&[7, 8]), &[(session(1), under(3, 30))], &mut tree),
        Whose::Untold(Untold::Ended),
        "a holder that the system does not name comes before one that is not placed"
    );
}

/// The tests on the system, with real connections between processes of this test executable.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod system {
    use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::daemon::harness::testing::Claude;
    use crate::daemon::inbox::sender::{
        Commanded, Confirms, Learns, NotThePersons, Persons, Sender, Sessions, Unsure,
        not_the_persons, not_the_persons_by_a_page, sender_of,
    };
    use crate::daemon::sources::{self, Seen};
    use crate::daemon::watch::{self, Watched};

    /// The system's own tree, in which the process of this id alone is a harness, and no environment
    /// names one.
    struct OneHarness(OfTheSystem, u32);

    impl Tree for OneHarness {
        fn named(&mut self, id: u32) -> Named {
            self.0.named(id)
        }

        fn around(&mut self, _: Process) -> Around {
            Around::Silent
        }

        fn role(&mut self, process: Process) -> Role {
            if process.id == self.1 {
                Role::Harness
            } else {
                Role::Other
            }
        }

        fn shows_both(&self) -> bool {
            self.0.shows_both()
        }
    }

    /// The climb on the system leads from a process to the harness that started it. What a harness of
    /// the tests starts runs its program too, so without the word of the test it is one itself.
    #[test]
    fn a_harness_above_is_found_on_the_system() {
        let (claude, below) = Claude::with_a_child();
        let mut tree = OneHarness(OfTheSystem::default(), claude.id());
        assert_eq!(harness_above(below, &mut tree), Some(claude.id()));
        let itself = harness_above(below, &mut OfTheSystem::default());
        assert_eq!(itself, Some(below));
    }

    /// The daemon's end of a connection that the test took, as the listener of the daemon gives it.
    struct Own<'stream> {
        stream: &'stream TcpStream,
        connection: Connection,
    }

    impl OwnEnd for Own<'_> {
        fn connection(&self) -> Connection {
            self.connection
        }

        fn stands(&self) -> bool {
            stands(self.stream, self.connection.client)
        }
    }

    /// The daemon's end of the connection of `stream`, a connection that the test took.
    fn own_end(stream: &TcpStream) -> Own<'_> {
        Own {
            stream,
            connection: connection(stream),
        }
    }

    /// The ids of the processes that the system names as the holders of the client's end of
    /// `connection`, where it names them. Windows says when it made the end, and each process
    /// that made it was made no later; Linux and macOS say no time.
    fn held_by(connection: Connection) -> Option<Vec<u32>> {
        let Holders::Held(held) = holders(connection) else {
            return None;
        };
        for holder in &held {
            if cfg!(windows) {
                let made = sources::process(holder.id).expect("the holder runs").made;
                let end = holder.end_made.expect("Windows says when it made the end");
                assert!(
                    made <= end,
                    "the process {} was made at {made}, after the end at {end}",
                    holder.id
                );
            } else {
                assert_eq!(holder.end_made, None, "a time of the end");
            }
        }
        Some(held.iter().map(|holder| holder.id).collect())
    }

    /// The variable that tells [`helper`] what to do: `waits`, `connects:<port>`,
    /// `hides:<port>`, `starts:<port>`, `leaves:<port>`, `hands:<port>`, `holds:<socket>`,
    /// `late:<port>-<milliseconds>` or `daemon:<port>`.
    const ASKED: &str = "HIVE_HOLDER_HELPER";

    /// The variable that tells a helper that connects to show no memory first, as a process with
    /// more rights than the daemon.
    #[cfg(windows)]
    const MORE_RIGHTS: &str = "HIVE_HOLDER_MORE_RIGHTS";

    /// The name of [`helper`] among the tests of the executable.
    const HELPER: &str = "daemon::holder::tests::system::helper";

    /// How long a test waits for a process to connect, to write, or to end, a timeout of a
    /// channel or of a socket: far past what a system takes to start a program.
    const WAIT: Duration = Duration::from_secs(60);

    /// The program of the tests of this module, in a process of its own: it does nothing without
    /// its variable. Asked to wait, it waits until its input ends. Asked to connect, it connects to
    /// the port on the loopback address, writes its id and a new line, and holds the connection
    /// until the test closes it. Asked to hide, it does the same, and on Linux it hides its descriptors
    /// first. Asked to start, it starts a second that connects, and ends that
    /// one once its own input ends. Asked to leave, it starts a second that connects and ends at
    /// once, so that the second outlives its parent. Asked to hand, it connects, writes its id, waits for
    /// a byte of the test, hands the connection to a second and ends at once. That one is asked to hold the
    /// socket: it writes back the first line that comes, and holds the connection until the test closes it.
    /// Asked to be late, it connects and writes its id, and leaves the connection to a copy of itself after
    /// some time. Asked to be the daemon, it watches the harness
    /// that its environment names, asks whose a connection of its own is, and connects to the port
    /// as well, where it writes its id if it is that harness's session's, and 0 if not.
    #[test]
    #[ignore = "a helper program of block B14 that the tests of this module start; it does nothing without its variable"]
    #[allow(
        clippy::zombie_processes,
        reason = "asked to leave, it ends at once and leaves its child to outlive it, which is the point: the system hands the child to another parent, and the test ends it by closing the connection"
    )]
    fn helper() {
        let Some(asked) = std::env::var_os(ASKED) else {
            return;
        };
        let asked = asked.into_string().expect("the variable in plain text");
        let (what, port) = asked.split_once(':').unwrap_or((asked.as_str(), ""));
        match what {
            "waits" => {
                let _ = io::stdin().read_to_end(&mut Vec::new());
            }
            "connects" | "hides" => {
                #[cfg(target_os = "linux")]
                if what == "hides" {
                    hides_itself();
                }
                #[cfg(windows)]
                if std::env::var_os(MORE_RIGHTS).is_some() {
                    crate::daemon::harness::testing::this_shows_no_memory();
                }
                let port: u16 = port.parse().expect("a port");
                let mut stream =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test listens");
                writeln!(stream, "{}", std::process::id()).expect("the id is written");
                let _ = stream.read_to_end(&mut Vec::new());
            }
            "starts" | "leaves" => {
                let mut child = started(&format!("connects:{port}"));
                if what == "starts" {
                    let _ = io::stdin().read_to_end(&mut Vec::new());
                    drop(child.stdin.take());
                    let _ = child.wait();
                }
            }
            "hands" => {
                let port: u16 = port.parse().expect("a port");
                let mut stream =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test listens");
                writeln!(stream, "{}", std::process::id()).expect("the id is written");
                stream.read_exact(&mut [0]).expect("the test says when");
                let socket = handed_on(&stream);
                Command::new(std::env::current_exe().expect("the test knows its program"))
                    .args([HELPER, "--exact", "--ignored", "--nocapture", "--quiet"])
                    .env(ASKED, format!("holds:{socket}"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("the second starts");
            }
            "holds" => {
                // The first socket that a program asks of the library readies the system for all of them.
                let _own = listening();
                answers(held_from(port));
            }
            #[cfg(unix)]
            "late" => leaves_late(port),
            "daemon" => {
                let harness = std::env::var("CLAUDE_PID").expect("a harness started it");
                let harness: u32 = harness.parse().expect("an id");
                let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
                watched.watch(&[session(1)], harness, Timestamp::MIN);
                let (listener, own_port) = listening();
                let client =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, own_port)).expect("a connection");
                let (server, _) = listener.accept().expect("the connection is taken");
                let told = whose(&own_end(&server), watched.harnesses());
                drop(client);
                let id = if told == Whose::Session(session(1), harness) {
                    std::process::id()
                } else {
                    0
                };
                let port: u16 = port.parse().expect("a port");
                let mut stream =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test listens");
                writeln!(stream, "{id}").expect("the id is written");
            }
            other => panic!("the helper is asked to {other}"),
        }
    }

    /// Writes the first line that comes over `stream` back, and holds it until the other end closes it.
    fn answers(mut stream: TcpStream) {
        let mut line = String::new();
        let _ = BufReader::new(&stream).read_line(&mut line);
        let _ = stream.write_all(line.as_bytes());
        let _ = stream.read_to_end(&mut Vec::new());
    }

    /// Connects, writes its id, waits so many milliseconds for an answer, and leaves the connection to a child
    /// and ends. `given` is the port, a hyphen and the milliseconds. The child is a copy of this process, so it
    /// has the environment of this one from its first moment on.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "the calls of the system that copy a process and that end it with nothing between, which the standard library does not give"
    )]
    fn leaves_late(given: &str) {
        let (port, after) = given.split_once('-').expect("a port and a time");
        let port: u16 = port.parse().expect("a port");
        let after = Duration::from_millis(after.parse().expect("milliseconds"));
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("the test listens");
        writeln!(stream, "{}", std::process::id()).expect("the id is written");
        stream
            .set_read_timeout(Some(after))
            .expect("a timeout of the read");
        let _ = stream.read(&mut [0_u8; 1]);
        stream.set_read_timeout(None).expect("no timeout any more");
        // SAFETY: the copy has this thread alone. It reads and writes its socket and ends by the call below,
        // which runs nothing of what this process set up for its end.
        let child = unsafe { libc::fork() };
        assert!(child >= 0, "a copy of the process");
        if child == 0 {
            answers(stream);
        }
        // SAFETY: the call takes a plain value and does not return.
        unsafe { libc::_exit(0) }
    }

    /// Lets a program that this process starts from now on have the socket of `stream` too, and gives the number
    /// under which it has it.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that hands a handle on, which the standard library does not give"
    )]
    fn handed_on(stream: &TcpStream) -> u64 {
        use std::os::windows::io::AsRawSocket as _;
        use windows_sys::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation};

        let socket = stream.as_raw_socket();
        // SAFETY: the socket is open as long as `stream` stands, and the call changes this one flag of it.
        let done = unsafe {
            SetHandleInformation(socket as HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT)
        };
        assert_ne!(done, 0, "the socket is handed on");
        socket
    }

    /// Lets a program that this process starts from now on have the socket of `stream` too, and gives the number
    /// under which it has it.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "the call of the system that keeps a descriptor over the start of a program, which the standard library does not give"
    )]
    fn handed_on(stream: &TcpStream) -> i32 {
        use std::os::fd::AsRawFd as _;

        let socket = stream.as_raw_fd();
        // SAFETY: the descriptor is open as long as `stream` stands, and the call changes its flags alone.
        let done = unsafe { libc::fcntl(socket, libc::F_SETFD, 0) };
        assert_eq!(done, 0, "the socket is handed on");
        socket
    }

    /// The connection that this process has under the number `socket` from the one that started it.
    #[allow(
        unsafe_code,
        reason = "a number becomes a socket by a call that the compiler cannot check"
    )]
    fn held_from(socket: &str) -> TcpStream {
        #[cfg(unix)]
        use std::os::fd::FromRawFd as _;
        #[cfg(windows)]
        use std::os::windows::io::FromRawSocket as _;

        let socket = socket.parse().expect("the number of a socket");
        // SAFETY: the process that started this one handed the socket on under this number, and nothing else
        // here has it.
        #[cfg(windows)]
        let stream = unsafe { TcpStream::from_raw_socket(socket) };
        // SAFETY: as on Windows.
        #[cfg(unix)]
        let stream = unsafe { TcpStream::from_raw_fd(socket) };
        stream
    }

    /// Has this process hide its descriptors from every other, as the `sshd` that carries a tunnel does.
    #[cfg(target_os = "linux")]
    #[allow(
        unsafe_code,
        reason = "the call of Linux by which a process hides what it holds, which the standard library does not give"
    )]
    fn hides_itself() {
        let none: libc::c_ulong = 0;
        // SAFETY: the call takes plain values and changes this process alone.
        let done = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, none, none, none, none) };
        assert_eq!(done, 0, "the process hides");
    }

    /// A process that hides its descriptors is named by nobody as the holder of its connection, and Linux
    /// still says that the socket is this user's. So each process of this user that hides is climbed from: the
    /// connection may be a session's where one stands below it, and is none's where none does.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_connection_of_a_process_that_hides_is_told_by_where_it_stands() {
        use std::os::unix::fs::MetadataExt as _;

        let user = std::fs::metadata("/proc/self").expect("this process runs");
        if user.uid() == 0 {
            // Nothing hides from the first user of the system.
            return;
        }
        let (listener, port) = listening();
        let child = started(&format!("hides:{port}"));
        let (stream, id) = taken(listener);
        assert_eq!(id, child.id(), "the helper connects");
        assert_eq!(held_by(connection(&stream)), None, "nobody shows it");
        let own = own_end(&stream);
        let told = |harness: u32| {
            let harness = sources::process(harness).expect("it runs");
            let ask = || whose(&own, vec![(session(1), Held::Under(harness))]);
            // Another process of this machine that hides may end under the question.
            let mut asked = std::iter::repeat_with(ask).take(20);
            let went = Whose::Untold(Untold::Gone);
            let failed = Whose::Untold(Untold::Unanswered);
            asked.find(|told| ![went, failed].contains(told))
        };
        let me = std::process::id();
        let below = Whose::Untold(Untold::HiddenBelow(session(1), me));
        assert_eq!(told(me), Some(below), "it stands below this process");
        let another = Claude::start();
        // One that ended and that this process does not collect yet shows its descriptors to nobody either.
        let mut left = started("waits");
        let lines = format!("/proc/{}/status", left.id());
        left.kill().expect("it ends");
        within(
            move || {
                // Its first thread may end before the others.
                let ended =
                    |lines: String| lines.contains("\tZ") && lines.contains("\nThreads:\t1\n");
                while !std::fs::read_to_string(&lines).is_ok_and(ended) {
                    std::thread::yield_now();
                }
            },
            "the end of the one that is left",
        );
        let hidden = Whose::Untold(Untold::Hidden);
        assert_eq!(
            told(another.id()),
            Some(hidden),
            "it stands below no session"
        );
        drop(another);
        left.wait().expect("it is collected");
        // The helper ends with its connection.
        drop(stream);
        ended(child);
    }

    /// This test executable, running [`helper`] alone, asked `asked`.
    fn started(asked: &str) -> Child {
        Command::new(std::env::current_exe().expect("the test knows its program"))
            .args([HELPER, "--exact", "--ignored", "--nocapture", "--quiet"])
            .env(ASKED, asked)
            // The tests may run below a harness themselves.
            .env_remove("CLAUDE_PID")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("the helper does not start: {why}"))
    }

    /// Ends a helper: its input ends, and it is waited for within [`WAIT`].
    fn ended(mut child: Child) {
        drop(child.stdin.take());
        within(move || child.wait(), "the helper ends").expect("the helper is waited for");
    }

    /// What `work` gives, on a thread of its own, within [`WAIT`].
    fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, what: &str) -> T {
        let (gives, given) = mpsc::channel();
        thread::spawn(move || {
            let _ = gives.send(work());
        });
        given
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("{what} did not come within {WAIT:?}"))
    }

    /// A listener of the test on the loopback address, on a port that the system gives.
    fn listening() -> (TcpListener, u16) {
        let listener =
            TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port that the system gives");
        let port = listener.local_addr().expect("the address").port();
        (listener, port)
    }

    /// The connection that comes to `listener` within [`WAIT`], with the id that its client wrote
    /// first.
    fn taken(listener: TcpListener) -> (TcpStream, u32) {
        let (stream, _) =
            within(move || listener.accept(), "a connection").expect("the connection is taken");
        stream
            .set_read_timeout(Some(WAIT))
            .expect("a timeout of the read");
        let mut line = String::new();
        BufReader::new(&stream)
            .read_line(&mut line)
            .expect("the client writes its id");
        let id = line.trim().parse().expect("an id");
        (stream, id)
    }

    /// The connection of `stream`, a connection that the test took, as the listener of the daemon
    /// keeps it.
    fn connection(stream: &TcpStream) -> Connection {
        Connection {
            daemon: stream.local_addr().expect("the daemon's end"),
            client: stream.peer_addr().expect("the client's end"),
        }
    }

    /// Looks until `look` gives `holders`. A process that another test of this program starts holds a
    /// copy of each connection of this one for the moment until it runs its own program, on macOS and
    /// Linux, so a look that names it beside them is followed by another. The climb from such a one
    /// meets this process, so the daemon answers alike with it and without. Windows makes no such copy,
    /// and one look has to do there.
    fn alone<T: PartialEq + std::fmt::Debug>(holders: T, mut look: impl FnMut() -> T) {
        const LOOKS: usize = if cfg!(windows) { 1 } else { 100 };
        for last in 1..=LOOKS {
            let found = look();
            if found == holders {
                return;
            }
            assert!(
                last < LOOKS,
                "{found:?} and not {holders:?}, after {LOOKS} looks"
            );
            std::thread::yield_now();
        }
    }

    /// The harness of a session held under the process `id`, as the watch holds it.
    fn harness(id: u32) -> Held {
        match sources::seen(id) {
            Seen::Runs(process) => Held::Under(process),
            other => panic!("the system says {other:?} of the process {id}"),
        }
    }

    #[test]
    fn a_connection_of_this_process_is_held_by_this_process() {
        let (listener, port) = listening();
        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let (server, _) = listener.accept().expect("the connection is taken");
        let connection = connection(&server);
        assert_eq!(
            connection.client,
            client.local_addr().expect("the client's end"),
            "the client's end of the daemon is the local end of the client"
        );
        alone(vec![std::process::id()], || {
            held_by(connection).expect("the system names its holders")
        });
        drop(client);
    }

    /// The test of the ticket: a connection from a child of the process of a session's harness is
    /// the session's.
    #[test]
    fn a_connection_from_a_child_of_a_session_is_the_sessions() {
        // A process of no session's tree, started before the harness, which the watch also holds.
        let other = started("waits");
        let (listener, port) = listening();
        let middle = started(&format!("starts:{port}"));
        let (stream, client) = taken(listener);
        let connection = own_end(&stream);
        assert_ne!(client, middle.id(), "the child of the harness connects");
        assert_eq!(held_by(connection.connection), Some(vec![client]));
        let (theirs, others) = (session(1), session(2));
        let (harness_of_theirs, harness_of_others) = (harness(middle.id()), harness(other.id()));
        assert_eq!(
            whose(
                &connection,
                vec![(others, harness_of_others), (theirs, harness_of_theirs)]
            ),
            Whose::Session(theirs, middle.id()),
            "the connection of a child of a harness is the harness's session's"
        );
        assert_eq!(
            whose(&connection, vec![(others, harness_of_others)]),
            Whose::NoSession,
            "the connection of a process outside the tree of every harness is no session's"
        );
        assert_eq!(
            whose(&connection, vec![(theirs, harness(std::process::id()))]),
            Whose::Session(theirs, std::process::id()),
            "this test's process is above the harness, so the connection is in its tree as well"
        );
        drop(stream);
        ended(middle);
        ended(other);
    }

    /// A process whose parent ended stands outside the tree of its session on Linux and macOS,
    /// which hand it to another parent, and is not placed on Windows, which keeps the id of the
    /// parent that ended (the module doc, The climb).
    #[test]
    fn a_process_whose_parent_ended_is_no_sessions_or_not_placed_as_the_system_keeps_it() {
        let (listener, port) = listening();
        let middle = started(&format!("leaves:{port}"));
        let (stream, client) = taken(listener);
        let mut middle = middle;
        let gone = middle.id();
        let left = within(move || middle.wait(), "the end of the parent").expect("an end");
        assert!(left.success(), "{left:?}");
        let connection = own_end(&stream);
        assert_eq!(held_by(connection.connection), Some(vec![client]));
        let mine = vec![(session(1), harness(std::process::id()))];
        let told = whose(&connection, mine);
        if cfg!(windows) {
            assert_eq!(
                told,
                Whose::Unplaced(Untold::Gone, Around::Silent),
                "Windows keeps the id of the parent {gone} that ended"
            );
        } else {
            assert_eq!(
                told,
                Whose::NoSession,
                "the system handed the process to another parent than {gone}"
            );
        }
        drop(stream);
    }

    #[test]
    fn a_connection_whose_client_closed_its_end_is_gone() {
        let (listener, port) = listening();
        let client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let (mut server, _) = listener.accept().expect("the connection is taken");
        let connection = connection(&server);
        drop(client);
        server
            .set_read_timeout(Some(WAIT))
            .expect("a timeout of the read");
        assert_eq!(
            server.read(&mut [0; 1]).expect("the end of the connection"),
            0,
            "the client closed its end"
        );
        assert_eq!(holders(connection), Holders::Gone);
        assert_eq!(
            whose(
                &own_end(&server),
                vec![(session(1), harness(std::process::id()))]
            ),
            Whose::Untold(Untold::Gone)
        );
    }

    /// The system names the holders of several connections from one walk, each by its own.
    #[test]
    fn the_holders_of_several_connections_are_named_by_one_look() {
        let (listener, port) = listening();
        let below = started(&format!("connects:{port}"));
        let (theirs, id) = taken(listener);
        let (listener, port) = listening();
        let mine = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection");
        let (server, _) = listener.accept().expect("the connection is taken");
        let gone = {
            let (listener, port) = listening();
            drop(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("a connection"));
            let (mut server, _) = listener.accept().expect("the connection is taken");
            assert_eq!(server.read(&mut [0; 1]).expect("its end"), 0);
            connection(&server)
        };
        let of = |held: &Holders| match held {
            Holders::Held(held) => held.iter().map(|holder| holder.id).collect(),
            _ => Vec::new(),
        };
        let asked = [connection(&theirs), gone, connection(&server)];
        alone(vec![vec![id], Vec::new(), vec![std::process::id()]], || {
            let found = super::super::system::holders(&asked);
            found.iter().map(of).collect::<Vec<Vec<u32>>>()
        });
        drop((mine, theirs));
        ended(below);
    }

    /// The shell in which an agent runs its commands: Git Bash on Windows, as the harness finds it.
    fn shell() -> std::path::PathBuf {
        if cfg!(windows) {
            crate::cli::statusline::git_bash(&|name| std::env::var_os(name), &|file| file.is_file())
                .expect("Git Bash, which this test needs, as the tests of the repository need git")
        } else {
            "/bin/sh".into()
        }
    }

    /// The words of a command that starts [`helper`] in ways that take it out of the tree of the
    /// shell, each with a name. `xargs` adds the last word itself.
    fn lines() -> Vec<(&'static str, String)> {
        let client = format!("\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture");
        let mut lines = vec![
            ("env", format!("env X=1 {client}")),
            ("nohup", format!("nohup {client}")),
            ("xargs", format!("echo --quiet | xargs {client}")),
            ("a shell of a shell", format!("sh -c '{client}; true'")),
            ("the background", format!("( {client} & )")),
        ];
        if cfg!(windows) {
            lines.push(("timeout", format!("timeout 50 {client}")));
            lines.push(("bash", format!("bash -c '{client}'")));
        }
        // The shell goes on after each, so it runs the command in a process beside its own.
        for (_, line) in &mut lines {
            line.push_str("; true");
        }
        lines
    }

    /// Ways to run a script that speaks to the daemon itself, each with a name. Its program is one of Git
    /// Bash's own: Windows gives it a few variables alone, and the rest comes to it from the program that
    /// started it, which has mostly ended by then.
    #[cfg(windows)]
    fn scripts() -> Vec<(&'static str, String)> {
        let asks = "exec 3<>/dev/tcp/127.0.0.1/$HIVE_TEST_PORT; echo 0 >&3; read -r answer <&3";
        let script = format!("bash -c '{asks}'");
        let mut lines = vec![
            ("a script", script.clone()),
            ("a part of a script", format!("bash -c '( {asks} ); true'")),
            ("env", format!("env X=1 {script}")),
            ("nohup", format!("nohup {script}")),
            ("timeout", format!("timeout 50 {script}")),
            ("xargs", format!("echo x | xargs {script}")),
            ("the background", format!("( {script} & )")),
        ];
        for (_, line) in &mut lines {
            line.push_str("; true");
        }
        lines
    }

    /// One of each kind of what only the person does or reads.
    fn the_persons() -> [Persons; 9] {
        let item = hive_core::needs::NeedsYouId::new(Timestamp::MIN, [7; RANDOM_BYTES]);
        [
            Persons::Item(item),
            Persons::Confirms(Confirms::Rules),
            Persons::Confirms(Confirms::Losses),
            Persons::Prompt(session(2)),
            Persons::Command(Commanded::Launch),
            Persons::Command(Commanded::Stop(session(2))),
            Persons::Code,
            Persons::Page,
            Persons::Conversation,
        ]
    }

    /// Why each of [`the_persons`] is not taken from `whose`, with the token of `api.json` and then, where
    /// that is asked about, with the credential of a page, as the daemon judges it while the watch knows
    /// every session and none has more rights than the daemon.
    fn judged(whose: Whose) -> Vec<(Persons, Option<NotThePersons>)> {
        let mut all = Vec::new();
        for asked in the_persons() {
            all.push((asked, not_the_persons(whose, asked, None, None)));
            if asked.asked_of_a_page() {
                all.push((asked, not_the_persons_by_a_page(whose, asked, None, None)));
            }
        }
        all
    }

    /// Holds that nothing of [`the_persons`] is taken from `whose`.
    #[cfg(windows)]
    fn takes_nothing(whose: Whose, name: &str) {
        for (asked, not) in judged(whose) {
            assert!(not.is_some(), "{name}: {asked:?} is taken from {whose:?}");
        }
    }

    /// Holds that all of [`the_persons`] is taken from `whose`.
    fn takes_all(whose: Whose, name: &str) {
        for (asked, not) in judged(whose) {
            assert_eq!(not, None, "{name}: {asked:?} from {whose:?}");
        }
    }

    /// Who sent what `stream` brings, on a route that asks for a name, where the watch holds `harnesses` and none
    /// of them has more rights than the daemon: the same with the token and with the credential of a page.
    fn sent(stream: &TcpStream, harnesses: Vec<(SessionId, Held)>, name: &str) -> Sender {
        let told = told(&own_end(stream), harnesses, true);
        let [token, page] = [false, true].map(|by_a_page| {
            let known = Sessions {
                runs: Vec::new(),
                unheld: Vec::new(),
                learns: Learns::ByUse,
                closed: None,
            };
            sender_of(told, by_a_page, known)
        });
        assert_eq!(token, page, "{name}: with either credential");
        token
    }

    /// Holds that nothing says what started the program that sent what `stream` brings, once what started it has
    /// ended: until then it stands in the tree.
    #[cfg(windows)]
    fn comes_to_be_unshown(stream: &Arc<TcpStream>, harnesses: &[(SessionId, Held)], name: &str) {
        let (stream, harnesses) = (Arc::clone(stream), harnesses.to_vec());
        let case = name.to_owned();
        let asks = move || {
            while sent(&stream, harnesses.clone(), &case) != Sender::Unknown(Unsure::Bare) {
                thread::yield_now();
            }
        };
        within(asks, "the program leaves the tree of its shell, and so");
    }

    /// Whose the tree of the system alone says that the connection `held` is, once that is none of
    /// `harnesses`. Each of [`lines`] takes its command out of the tree of its shell, where a process
    /// between the two ends right after it started the next, and on a machine at full load a test may
    /// ask before that.
    fn out_of_the_tree(held: Connection, harnesses: &[(SessionId, Held)]) -> Whose {
        let harnesses = harnesses.to_vec();
        within(
            move || loop {
                let mut tree = WithNoEnvironment(OfTheSystem::default());
                let climb = climbed(&holders(held), &harnesses, &mut tree);
                if !matches!(climb, Whose::Session(..)) {
                    break climb;
                }
                std::thread::yield_now();
            },
            "the command leaves the tree of its session, and so",
        )
    }

    /// The tree of the system, which says nothing of an environment.
    pub(super) struct WithNoEnvironment(pub(super) OfTheSystem);

    impl Tree for WithNoEnvironment {
        fn named(&mut self, id: u32) -> Named {
            self.0.named(id)
        }

        fn around(&mut self, _: Process) -> Around {
            Around::Unread
        }

        fn role(&mut self, process: Process) -> Role {
            self.0.role(process)
        }

        fn starts_the_services(&mut self, id: u32) -> bool {
            self.0.starts_the_services(id)
        }

        fn shows_both(&self) -> bool {
            false
        }
    }

    /// What a session with more rights than the daemon starts is no more the person's than what any
    /// other session does, though the system refuses the daemon the environment of both and a program
    /// of Git Bash took the command out of the tree. The processes of the test take the right to read
    /// their memory from everyone, which is what Windows makes of the rights of an administrator
    /// for a process that has fewer.
    #[cfg(windows)]
    #[test]
    fn a_command_below_a_harness_with_more_rights_is_not_taken_for_the_persons() {
        use crate::daemon::inbox::sender::{NotThePersons, Persons, not_the_persons};

        crate::daemon::harness::testing::without_the_right_to_debug();
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        for (name, line) in lines() {
            let (listener, port) = listening();
            let asked = format!("connects:{port}");
            let given = [
                ("HIVE_TEST_CLIENT", own),
                (ASKED, asked.as_str()),
                (MORE_RIGHTS, "1"),
            ];
            let harness = Claude::runs(&shell, &line, &given);
            harness.has_more_rights();
            let (stream, _) = taken(listener);
            let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
            watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
            assert!(watched.knows(session(1)), "{name}: the harness counts");
            assert_eq!(watched.closed(), Some((session(1), harness.id())), "{name}");
            let connection = own_end(&stream);
            let alone = out_of_the_tree(connection.connection, &watched.harnesses());
            assert_eq!(
                alone,
                Whose::Unplaced(Untold::Gone, Around::Unread),
                "{name}"
            );
            let whose = whose(&connection, watched.harnesses());
            let judged = |closed| not_the_persons(whose, Persons::Code, None, closed);
            let (of, id) = (session(1), harness.id());
            if name == "the background" {
                // The shell that stays between the two is one of the test, so its environment reads
                // and names the harness.
                assert_eq!(whose, Whose::Session(of, id), "{name}");
                assert_eq!(
                    judged(watched.closed()),
                    Some(NotThePersons::PageOfASession(of, id))
                );
                continue;
            }
            assert_eq!(
                whose,
                Whose::Unplaced(Untold::Gone, Around::Unread),
                "{name}"
            );
            assert_eq!(
                judged(watched.closed()),
                Some(NotThePersons::PageMayBeOfASession(of, id)),
                "{name}"
            );
            assert_eq!(judged(None), None, "{name}: by the rights alone");
            drop(stream);
        }
    }

    /// A command that an agent runs in an ordinary way is its session's, also where the program that
    /// starts it leaves it with a parent that ended, as Git Bash does on Windows for each of these,
    /// and a shell that puts it into the background everywhere. The harness is one that a hook
    /// named, by the rule of the daemon.
    #[test]
    fn a_command_that_another_program_starts_below_a_harness_is_the_sessions() {
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        for (name, line) in lines() {
            let (listener, port) = listening();
            let asked = format!("connects:{port}");
            let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
            let harness = Claude::runs(&shell, &line, &given);
            let (stream, client) = taken(listener);
            let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
            watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
            let harnesses = watched.harnesses();
            assert_eq!(harnesses.len(), 1, "{name}: the harness counts");
            let connection = own_end(&stream);
            assert_eq!(held_by(connection.connection), Some(vec![client]), "{name}");
            if cfg!(windows) || name == "the background" {
                let climb = out_of_the_tree(connection.connection, &harnesses);
                assert!(
                    matches!(climb, Whose::NoSession | Whose::Unplaced(..)),
                    "{name}: the tree alone says {climb:?}"
                );
            }
            assert_eq!(
                whose(&connection, harnesses),
                Whose::Session(session(1), harness.id()),
                "{name}"
            );
            // Of a harness that no hook named, the same command is told where a name is asked for.
            let unnamed = told(&connection, Vec::new(), true);
            assert_eq!(unnamed.below, Below::Harness(harness.id()), "{name}");
            drop(stream);
        }
    }

    /// A session of another harness that the watch holds.
    fn beside() -> (Claude, Watched) {
        let harness = Claude::start();
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(2)], harness.id(), Timestamp::MIN);
        (harness, watched)
    }

    /// What a harness starts of which no hook came is nobody's where a name is asked for, in each way that takes a
    /// command out of the tree, also after the harness ended, and whether another session is known or none.
    #[test]
    fn what_a_harness_starts_that_no_hook_named_is_nobodys() {
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let client = format!("\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture");
        let mut ways = lines();
        ways.push(("left twice", format!("( ( {client} & ) & ); true")));
        if cfg!(target_os = "linux") {
            ways.push((
                "a session of the system",
                format!("setsid -f {client}; true"),
            ));
        }
        let (_another, watched) = beside();
        for (name, line) in ways {
            let (listener, port) = listening();
            let asked = format!("connects:{port}");
            let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
            let harness = Claude::runs(&shell, &line, &given);
            let (stream, _) = taken(listener);
            let nobody = Sender::Unknown(Unsure::BelowAHarness(harness.id()));
            let asks = |when: &str| {
                for harnesses in [Vec::new(), watched.harnesses()] {
                    let case = format!("{name}, {when}, beside {}", harnesses.len());
                    assert_eq!(sent(&stream, harnesses, &case), nobody, "{case}");
                }
            };
            asks("while it runs");
            if matches!(
                name,
                "the background" | "left twice" | "a session of the system"
            ) {
                drop(harness);
                asks("after it ended");
            }
            drop(stream);
        }
    }

    /// The tree of the system, in which the process of this id ends right before its environment is asked for.
    #[cfg(target_os = "linux")]
    struct EndsFirst(OfTheSystem, u32);

    #[cfg(target_os = "linux")]
    impl Tree for EndsFirst {
        fn named(&mut self, id: u32) -> Named {
            self.0.named(id)
        }

        fn around(&mut self, process: Process) -> Around {
            if process.id == self.1 {
                let kill = Command::new("kill")
                    .args(["-9", &process.id.to_string()])
                    .status();
                assert!(kill.expect("it is told to end").success(), "it ran");
                let lines = format!("/proc/{}/environ", process.id);
                let gone = move || {
                    while std::fs::read(&lines).is_ok_and(|shown| !shown.is_empty()) {
                        thread::yield_now();
                    }
                };
                within(gone, "the end of the program");
            }
            self.0.around(process)
        }

        fn role(&mut self, process: Process) -> Role {
            self.0.role(process)
        }

        fn shows_both(&self) -> bool {
            self.0.shows_both()
        }
    }

    /// A program that a harness of which no hook came put into the background, and that ends between the look at its
    /// line and the one at its environment, is told as nobody's, whether another session is known or none: it stands
    /// below the first process of the system by then, which started none of it.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_harness_left_that_ends_under_the_look_is_nobodys() {
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let line = format!(
            "( ( \"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture & ) & ); true"
        );
        let (_another, watched) = beside();
        for harnesses in [Vec::new(), watched.harnesses()] {
            let (listener, port) = listening();
            let asked = format!("connects:{port}");
            let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
            let harness = Claude::runs(&shell, &line, &given);
            let (stream, id) = taken(listener);
            let holders = held(&[id]);
            let case = format!("beside {}", harnesses.len());
            let runs = below(&holders, &harnesses, &mut OfTheSystem::default());
            assert_eq!(runs, Below::Harness(harness.id()), "{case}: while it runs");
            let mut ends = EndsFirst(OfTheSystem::default(), id);
            let ended = below(&holders, &harnesses, &mut ends);
            assert_eq!(ended, Below::Unshown, "{case}: it ended");
            drop(stream);
        }
    }

    /// A harness of which no hook came, below the harness of a session: what it starts is no agent of that session.
    #[test]
    fn what_a_harness_starts_below_that_of_a_session_is_nobodys() {
        let folder = hive_testkit::runner::home::Home::new("nested").expect("a folder of the test");
        let own = std::env::current_exe().expect("the test knows its program");
        let program = format!("claude{}", std::env::consts::EXE_SUFFIX);
        let nested = folder.folder().join(program);
        std::fs::hard_link(&own, &nested)
            .or_else(|_| std::fs::copy(&own, &nested).map(drop))
            .expect("the program of a harness");
        let (listener, port) = listening();
        let asked = format!("connects:{port}");
        let inner = format!("\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture; true");
        let line = "HIVE_HARNESS_HELPER=runs HIVE_HARNESS_LINE=\"$INNER\" \"$NESTED\" daemon::harness::testing::helper --exact --ignored --nocapture; true";
        let given = [
            (
                "HIVE_TEST_CLIENT",
                own.to_str().expect("a path in plain text"),
            ),
            (ASKED, asked.as_str()),
            ("INNER", inner.as_str()),
            ("NESTED", nested.to_str().expect("a path in plain text")),
        ];
        let harness = Claude::runs(&shell(), line, &given);
        let (stream, _) = taken(listener);
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
        for harnesses in [Vec::new(), watched.harnesses()] {
            let case = format!("beside {}", harnesses.len());
            let told = told(&own_end(&stream), harnesses, true).below;
            let Below::Harness(id) = told else {
                panic!("{case}: {told:?}");
            };
            assert_ne!(id, harness.id(), "{case}: the one that started it");
        }
        drop(stream);
    }

    /// Where Windows says neither what started a program nor what its environment is, it is nobody's where a name
    /// is asked for, whether a session is known or none: a script of Git Bash below a harness of which no hook
    /// came, also after that ended, and what such a harness with more rights than the daemon starts.
    #[cfg(windows)]
    #[test]
    fn what_shows_no_environment_below_a_harness_that_no_hook_named_is_nobodys() {
        crate::daemon::harness::testing::without_the_right_to_debug();
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let (_another, watched) = beside();
        let scripts = scripts()
            .into_iter()
            .map(|(name, line)| (name, line, false));
        let commands = lines().into_iter().map(|(name, line)| (name, line, true));
        for (name, line, more_rights) in scripts.chain(commands) {
            let (listener, port) = listening();
            let (asked, port) = (format!("connects:{port}"), port.to_string());
            let mut given = vec![
                ("HIVE_TEST_CLIENT", own),
                (ASKED, asked.as_str()),
                ("HIVE_TEST_PORT", port.as_str()),
            ];
            if more_rights {
                given.push((MORE_RIGHTS, "1"));
            }
            let harness = Claude::runs(&shell, &line, &given);
            if more_rights {
                harness.has_more_rights();
            }
            let (stream, _) = taken(listener);
            let stream = Arc::new(stream);
            let id = harness.id();
            let asks = |when: &str| {
                for harnesses in [Vec::new(), watched.harnesses()] {
                    let case = format!(
                        "{name}, more rights {more_rights}, {when}, beside {}",
                        harnesses.len()
                    );
                    let sent = sent(&stream, harnesses.clone(), &case);
                    let below = Sender::Unknown(Unsure::BelowAHarness(id));
                    // The shell that stays in the background is one of the test, so its environment reads.
                    if more_rights && name == "the background" {
                        assert_eq!(sent, below, "{case}");
                        continue;
                    }
                    assert!(
                        sent == below || sent == Sender::Unknown(Unsure::Bare),
                        "{case}: {sent:?}"
                    );
                    comes_to_be_unshown(&stream, &harnesses, &case);
                }
            };
            asks("while it runs");
            if name == "the background" {
                drop(harness);
                asks("after it ended");
            }
            drop(stream);
        }
    }

    /// The price of that: the person's own script of Git Bash, and their own terminal that was opened as
    /// administrator, are nobody's too where a name is asked for, whether a session is known or none. The same
    /// commands with no more rights than the daemon are theirs.
    #[cfg(windows)]
    #[test]
    fn what_shows_no_environment_is_not_taken_for_the_persons_where_a_name_is_asked_for() {
        crate::daemon::harness::testing::without_the_right_to_debug();
        let own = std::env::current_exe().expect("the test knows its program");
        let (_another, watched) = beside();
        let scripts = scripts()
            .into_iter()
            .map(|(name, line)| (name, line, true, false));
        let ways = [false, true].into_iter().flat_map(|more_rights| {
            let of = move |(name, line)| (name, line, false, more_rights);
            lines().into_iter().map(of)
        });
        for (name, line, script, more_rights) in scripts.chain(ways) {
            let (listener, port) = listening();
            let mut command = Command::new(shell());
            command
                .arg("-c")
                .arg(&line)
                .env("HIVE_TEST_CLIENT", &own)
                .env(ASKED, format!("connects:{port}"))
                .env("HIVE_TEST_PORT", port.to_string())
                .env_remove("CLAUDE_PID")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if more_rights {
                command.env(MORE_RIGHTS, "1");
            }
            let mut child = command.spawn().expect("the shell starts");
            let (stream, _) = taken(listener);
            let stream = Arc::new(stream);
            for harnesses in [Vec::new(), watched.harnesses()] {
                let case = format!(
                    "{name}, script {script}, more rights {more_rights}, beside {}",
                    harnesses.len()
                );
                // The shell that stays in the background is one of the test, so its environment reads.
                if script || (more_rights && name != "the background") {
                    comes_to_be_unshown(&stream, &harnesses, &case);
                } else {
                    assert_eq!(sent(&stream, harnesses, &case), Sender::Person, "{case}");
                }
            }
            drop(stream);
            within(move || child.wait(), "the shell ends").expect("the shell is waited for");
        }
    }

    /// A script of Git Bash that an agent runs and that speaks to the daemon itself is no more the person's
    /// than a program that it runs, though Windows says neither what started it nor what its variables are.
    #[cfg(windows)]
    #[test]
    fn a_script_of_git_bash_below_a_harness_is_not_taken_for_the_persons() {
        let shell = shell();
        for (name, line) in scripts() {
            let (listener, port) = listening();
            let port = port.to_string();
            let harness = Claude::runs(&shell, &line, &[("HIVE_TEST_PORT", port.as_str())]);
            let (stream, _) = taken(listener);
            let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
            watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
            assert!(watched.knows(session(1)), "{name}: the harness counts");
            let connection = own_end(&stream);
            out_of_the_tree(connection.connection, &watched.harnesses());
            let told = whose(&connection, watched.harnesses());
            // The shell that stays between the two in the background names the harness while it runs.
            let the_sessions = Whose::Session(session(1), harness.id());
            let in_the_background = name == "the background" && told == the_sessions;
            assert!(
                told == Whose::Untold(Untold::Bare) || in_the_background,
                "{name}: {told:?}"
            );
            takes_nothing(told, name);
            drop(stream);
        }
    }

    /// The same script of the person's is refused too while a session runs, since nothing tells the two apart,
    /// and the refusal names the way that is left: the command `hive` from the same terminal.
    #[cfg(windows)]
    #[test]
    fn a_script_of_the_persons_git_bash_is_sent_to_the_command() {
        let harness = Claude::start();
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
        for (name, line) in scripts() {
            let (listener, port) = listening();
            let mut child = Command::new(shell())
                .args(["-c", &line])
                .env("HIVE_TEST_PORT", port.to_string())
                .env_remove("CLAUDE_PID")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the shell starts");
            let (stream, _) = taken(listener);
            // Until each process that starts the script has ended, the tree or its environment says that no
            // session did.
            let (held, harnesses) = (connection(&stream), watched.harnesses());
            let left = move || loop {
                let mut tree = OfTheSystem::default();
                let climb = climbed(&holders(held), &harnesses, &mut tree);
                if climb == Whose::Untold(Untold::Bare) {
                    break climb;
                }
                thread::yield_now();
            };
            let told = within(left, "the script leaves the tree of its shell, and so");
            for (asked, not) in judged(told) {
                let not = not.unwrap_or_else(|| panic!("{name}: {asked:?} from {told:?}"));
                let says = not.refuses().message;
                assert!(
                    says.contains("in a terminal that no session started"),
                    "{says}"
                );
                assert!(says.contains("hive"), "{says}");
            }
            let none = whose(&own_end(&stream), Vec::new());
            assert_eq!(none, Whose::NoSession, "{name}, while no session runs");
            drop(stream);
            within(move || child.wait(), "the shell ends").expect("the shell is waited for");
        }
    }

    /// A program that an agent runs, that sends a request, leaves its connection to a child and ends, is no
    /// person's: the child reads the answer, and Windows goes on naming the program. So it is where it ends
    /// between the snapshot of the processes and the question for its environment, and in the next look.
    #[cfg(windows)]
    #[test]
    fn a_program_of_a_session_that_ended_is_not_taken_for_the_persons() {
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        for (name, line) in lines() {
            let (listener, port) = listening();
            let asked = format!("hands:{port}");
            let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
            let harness = Claude::runs(&shell, &line, &given);
            let (mut stream, client) = taken(listener);
            let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
            watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
            out_of_the_tree(connection(&stream), &watched.harnesses());
            // The first question takes the snapshot, in which the program runs.
            let mut tree = OfTheSystem::default();
            let listed = tree.named(client);
            assert!(matches!(listed, Named::Runs { .. }), "{name}: {listed:?}");
            stream.write_all(b"x").expect("the program waits for it");
            let ends = move || {
                while sources::process(client).is_some() {
                    thread::yield_now();
                }
            };
            within(ends, "the end of the program");
            let connection = own_end(&stream);
            let held = holders(connection.connection);
            assert_eq!(
                held_ids(&held),
                [client],
                "{name}: Windows names the program"
            );
            let under_the_look = climbed(&held, &watched.harnesses(), &mut tree);
            let later = whose(&connection, watched.harnesses());
            for (told, when) in [(under_the_look, "under the look"), (later, "before it")] {
                // The shell that stays between the two in the background names the harness while it runs.
                let the_sessions = Whose::Session(session(1), harness.id());
                let in_the_background = name == "the background" && told == the_sessions;
                assert!(
                    told == Whose::Untold(Untold::Ended) || in_the_background,
                    "{name}, ended {when}: {told:?}"
                );
                takes_nothing(told, name);
            }
            drop(stream);
        }
    }

    /// The ids of the processes that hold a connection, as the system named them.
    #[cfg(windows)]
    fn held_ids(held: &Holders) -> Vec<u32> {
        match held {
            Holders::Held(held) => held.iter().map(|holder| holder.id).collect(),
            other => panic!("the system names no holder: {other:?}"),
        }
    }

    /// A program of a session that ends once it sent its request leaves the answer to a child. Windows goes on
    /// naming the one that made the connection, which ended; elsewhere the child is named, and it is the
    /// session's. Neither opens a page or reads a conversation, which the child would get.
    #[test]
    fn what_a_program_of_a_session_leaves_to_its_child_opens_no_page() {
        use crate::daemon::inbox::sender::{Persons, not_the_persons};

        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let (listener, port) = listening();
        let asked = format!("hands:{port}");
        // A program that Git Bash starts so has left the tree of the session before it connects.
        let by = if cfg!(windows) { "timeout 60 " } else { "" };
        let line =
            format!("{by}\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture; true");
        let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
        let harness = Claude::runs(&shell(), &line, &given);
        let (mut stream, maker) = taken(listener);
        stream.write_all(b"x").expect("the program waits for it");
        let ends = move || {
            while sources::process(maker).is_some() {
                thread::yield_now();
            }
        };
        within(ends, "the end of the program that connected");
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
        let told = whose(&own_end(&stream), watched.harnesses());
        if cfg!(windows) {
            assert_eq!(told, Whose::Untold(Untold::Ended));
        } else {
            assert_eq!(told, Whose::Session(session(1), harness.id()));
        }
        for step in [Persons::Code, Persons::Page, Persons::Conversation] {
            assert!(
                not_the_persons(told, step, None, None).is_some(),
                "{step:?}"
            );
        }
        writeln!(stream, "the answer").expect("the child is there");
        let mut line = String::new();
        BufReader::new(&stream)
            .read_line(&mut line)
            .expect("the child writes back");
        assert_eq!(
            line, "the answer\n",
            "the child reads what the daemon answers"
        );
        drop(stream);
        drop(harness);
    }

    /// A program of a session that leaves its connection to a child while the daemon looks has ended by the time
    /// it is read, and the child came after the list of the processes. So the look names nobody, and beside an
    /// `sshd` of the person it says what it says of a tunnel. The next look names the child, and the daemon asks
    /// once more: no such request is the person's, whenever the program ends.
    #[cfg(unix)]
    #[test]
    fn a_connection_that_is_left_to_a_child_under_the_look_is_the_sessions() {
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let line = format!("\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture; true");
        for after in 1..=24 {
            let (listener, port) = listening();
            let asked = format!("late:{port}-{after}");
            let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
            let harness = Claude::runs(&shell(), &line, &given);
            let (mut stream, _) = taken(listener);
            let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
            watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
            let ask = || whose(&own_end(&stream), watched.harnesses());
            let first = ask();
            let told = if first.asks_again() { ask() } else { first };
            let the_sessions = Whose::Session(session(1), harness.id());
            assert_eq!(told, the_sessions, "after {after} ms, at first {first:?}");
            writeln!(stream, "the answer").expect("one of the two is there");
        }
    }

    /// A session that started the daemon in its own tree is still a session: the daemon descends from
    /// its harness, which counts as one all the same.
    #[test]
    fn a_session_that_started_the_daemon_in_its_own_tree_is_a_session() {
        let own = std::env::current_exe().expect("the test knows its program");
        let own = own.to_str().expect("a path in plain text");
        let (listener, port) = listening();
        let asked = format!("daemon:{port}");
        let line = format!("\"$HIVE_TEST_CLIENT\" {HELPER} --exact --ignored --nocapture; true");
        let given = [("HIVE_TEST_CLIENT", own), (ASKED, asked.as_str())];
        let harness = Claude::runs(&shell(), &line, &given);
        let (stream, daemon) = taken(listener);
        assert_ne!(daemon, 0, "the harness of the session does not count");
        drop(stream);
        drop(harness);
    }

    /// The same commands from a shell that no session started are no session's, whether their
    /// environment names no harness or one that ended, and all of them are the person's to send: so is a
    /// command from their Git Bash on Windows, where the shell itself says nothing, and from a terminal
    /// that they opened as administrator, where the system refuses the daemon the environment.
    #[test]
    fn a_command_that_another_program_starts_outside_a_session_is_no_sessions() {
        let shell = shell();
        let own = std::env::current_exe().expect("the test knows its program");
        let ended_harness = {
            let harness = Claude::start();
            harness.id().to_string()
        };
        let harness = Claude::start();
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
        #[cfg(windows)]
        crate::daemon::harness::testing::without_the_right_to_debug();
        let ways = [
            (None, false),
            (Some(&ended_harness), false),
            #[cfg(windows)]
            (None, true),
        ];
        for (name, line) in lines() {
            for (named, more_rights) in ways {
                let (listener, port) = listening();
                let mut command = Command::new(&shell);
                command
                    .arg("-c")
                    .arg(&line)
                    .env("HIVE_TEST_CLIENT", &own)
                    .env(ASKED, format!("connects:{port}"))
                    .env_remove("CLAUDE_PID")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                if let Some(named) = named {
                    command.env("CLAUDE_PID", named);
                }
                #[cfg(windows)]
                if more_rights {
                    command.env(MORE_RIGHTS, "1");
                }
                let mut child = command.spawn().expect("the shell starts");
                let (stream, _) = taken(listener);
                let told = whose(&own_end(&stream), watched.harnesses());
                assert!(
                    matches!(told, Whose::NoSession | Whose::Unplaced(..)),
                    "{name}, with {named:?}: {told:?}"
                );
                takes_all(told, &format!("{name}, with {named:?}, {more_rights}"));
                drop(stream);
                within(move || child.wait(), "the shell ends").expect("the shell is waited for");
            }
        }
    }

    /// The `curl` of Windows from a Git Bash that no session started is the person's, also where a program
    /// of Git Bash started it and says nothing itself.
    #[cfg(windows)]
    #[test]
    fn curl_from_a_git_bash_of_the_person_is_the_persons() {
        let harness = Claude::start();
        let mut watched = Watched::new(Arc::new(watch::OfTheSystem));
        watched.watch(&[session(1)], harness.id(), Timestamp::MIN);
        let curl = "\"$SYSTEMROOT/System32/curl.exe\" -s \"http://127.0.0.1:$HIVE_TEST_PORT/\"";
        for (name, line) in [
            ("by itself", format!("{curl}; true")),
            ("timeout", format!("timeout 50 {curl}; true")),
            ("a script", format!("bash -c '{curl}; true'; true")),
        ] {
            let (listener, port) = listening();
            let mut child = Command::new(shell())
                .args(["-c", &line])
                .env("HIVE_TEST_PORT", port.to_string())
                .env_remove("CLAUDE_PID")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the shell starts");
            let (stream, _) =
                within(move || listener.accept(), "a connection").expect("the connection is taken");
            takes_all(whose(&own_end(&stream), watched.harnesses()), name);
            drop(stream);
            within(move || child.wait(), "the shell ends").expect("the shell is waited for");
        }
    }

    #[test]
    fn the_tree_names_a_process_and_its_parent_as_the_sources_do() {
        let child = started("waits");
        let id = child.id();
        let made = sources::process(id).expect("the child runs").made;
        assert_eq!(
            OfTheSystem::default().named(id),
            Named::Runs {
                made: Some(made),
                parent: Some(std::process::id()),
            },
            "the child, made as the sources read it, under this process"
        );
        ended(child);
        assert_eq!(
            OfTheSystem::default().named(id),
            Named::Gone,
            "a child that ended"
        );
    }
}

/// The reading of what Windows writes: the rows of its table, only where they lie in the buffer,
/// the table read again where it grew, and the holders that the rows name.
#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{
        ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_SUPPORTED, NO_ERROR,
    };
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        MIB_TCP_STATE_CLOSE_WAIT, MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_TIME_WAIT,
        MIB_TCPROW_OWNER_MODULE,
    };

    use super::super::system::{
        Asked, Entry, ID, Listed, MADE, NAME, NAME_AT, PARENT, Row as _, SESSION, TRIES, found,
        listed, of_tables, port, read, rows,
    };
    use super::*;

    /// The records of a snapshot as Windows lays them, each of `EACH` bytes and naming how far the
    /// next one lies: of each process its id, its parent and the time at which it was made.
    fn snapshot_of(processes: &[(u32, u32, u64)]) -> Vec<u64> {
        const EACH: usize = 256;
        let mut bytes = vec![0_u8; EACH * processes.len()];
        for (at, &(id, parent, made)) in processes.iter().enumerate() {
            let record = &mut bytes[at * EACH..][..EACH];
            let next = if at + 1 == processes.len() { 0 } else { EACH };
            let next = u32::try_from(next).expect("a length");
            record[..4].copy_from_slice(&next.to_ne_bytes());
            record[ID..][..4].copy_from_slice(&id.to_ne_bytes());
            record[PARENT..][..4].copy_from_slice(&parent.to_ne_bytes());
            record[MADE..][..8].copy_from_slice(&made.to_ne_bytes());
        }
        let (words, _) = bytes.as_chunks::<8>();
        words.iter().copied().map(u64::from_ne_bytes).collect()
    }

    #[test]
    fn a_snapshot_reads_to_its_last_record_and_not_past_its_buffer() {
        let of = |parent, made| Listed {
            parent,
            made,
            starts_the_services: false,
        };
        let buffer = snapshot_of(&[(4, 0, 7), (900, 4, 1 << 40), (1204, 900, 2 << 40)]);
        let read = listed(&buffer).expect("three records");
        assert_eq!(read.len(), 3);
        assert_eq!(read.get(&4), Some(&of(0, 7)));
        assert_eq!(read.get(&900), Some(&of(4, 1 << 40)), "a time of two words");
        assert_eq!(read.get(&1204), Some(&of(900, 2 << 40)));
        assert_eq!(
            listed(&buffer[..buffer.len() - 32]),
            None,
            "a record that the buffer ends within"
        );
        assert_eq!(listed(&[]), None);
        // The climb goes by the snapshot alone, whatever this user may open.
        let mut tree = super::system::WithNoEnvironment(OfTheSystem(Asked(Some(Some(read)))));
        for (harness, whose) in [
            (under(900, 1 << 40), Whose::Session(session(1), 900)),
            (under(900, 3), Whose::NoSession),
        ] {
            let harnesses = [(session(1), harness)];
            assert_eq!(
                climbed(&super::held(&[1204]), &harnesses, &mut tree),
                whose,
                "{harness:?}"
            );
        }
    }

    /// The process that starts the services is told by its name and its session alone, which the snapshot gives of
    /// every process. A name that does not lie in the buffer is none.
    #[test]
    fn a_snapshot_tells_the_process_that_starts_the_services() {
        for (name, session, at, starts) in [
            ("wininit.exe", 0_u32, Some(200), true),
            ("WinInit.exe", 0, Some(200), true),
            ("wininit.exe", 1, Some(200), false),
            ("wininit.com", 0, Some(200), false),
            ("wininit.exe.exe", 0, Some(200), false),
            ("", 0, Some(200), false),
            ("wininit.exe", 0, Some(246), false),
            ("wininit.exe", 0, None, false),
        ] {
            let mut buffer = snapshot_of(&[(900, 77, 7)]);
            let base = buffer.as_ptr().addr();
            let mut bytes: Vec<u8> = buffer.iter().flat_map(|word| word.to_ne_bytes()).collect();
            let words: Vec<u8> = name.encode_utf16().flat_map(u16::to_ne_bytes).collect();
            let length = u16::try_from(words.len()).expect("a short name");
            bytes[NAME..][..2].copy_from_slice(&length.to_ne_bytes());
            bytes[SESSION..][..4].copy_from_slice(&session.to_ne_bytes());
            // Without a place in the buffer its address lies before the first byte.
            let address = at.map_or(base - 2, |at| base + at);
            bytes[NAME_AT..][..size_of::<usize>()].copy_from_slice(&address.to_ne_bytes());
            for (to, from) in bytes.iter_mut().skip(at.unwrap_or(200)).zip(&words) {
                *to = *from;
            }
            let (read, _) = bytes.as_chunks::<8>();
            for (word, read) in buffer.iter_mut().zip(read) {
                *word = u64::from_ne_bytes(*read);
            }
            let listed = listed(&buffer).expect("a record");
            let of = listed.get(&900).expect("the process");
            assert_eq!(of.starts_the_services, starts, "{name}, {session}, {at:?}");
            // A program of that name in the session of the person is no root of the climb.
            let mut tree = super::system::WithNoEnvironment(OfTheSystem(Asked(Some(Some(listed)))));
            let expected = match starts {
                true => Below::NoHarness,
                false => Below::Unshown,
            };
            let told = below(&super::held(&[900]), &[], &mut tree);
            assert_eq!(told, expected, "{name}, {session}, {at:?}");
        }
    }

    /// A service of Windows is no harness's, though the system shows the daemon neither its environment nor that of
    /// anything above it: what a forwarder sends that runs as a service, as the ssh server at the near end of a
    /// tunnel, is the person's where a name is asked for, whether a session is known or none.
    #[test]
    fn what_a_service_of_windows_holds_is_not_taken_for_that_of_a_harness() {
        let mut tree = OfTheSystem::default();
        assert!(matches!(tree.named(4), Named::Runs { .. }));
        let Asked(Some(Some(all))) = &tree.0 else {
            panic!("the snapshot was taken");
        };
        let below_of = |parent: u32| -> Vec<u32> {
            let of = |(id, listed): (&u32, &Listed)| (listed.parent == parent).then_some(*id);
            all.iter().filter_map(of).collect()
        };
        let top: Vec<u32> = (all.iter())
            .filter_map(|(id, listed)| listed.starts_the_services.then_some(*id))
            .collect();
        let [top] = top[..] else {
            panic!("one process starts the services: {top:?}");
        };
        // The process that runs the services, and the services themselves.
        let mut ids = below_of(top);
        ids.extend(ids.clone().into_iter().flat_map(below_of));
        let made = |id: &u32| Process {
            id: *id,
            made: all[id].made,
        };
        let services: Vec<Process> = ids.iter().map(made).collect();
        // Windows gives the id of what started it to a later process at times, which started nothing of it.
        let Named::Runs {
            made: Some(made_at),
            parent: Some(parent),
        } = tree.named(top)
        else {
            panic!("the time and the parent of what starts the services");
        };
        let ended = match tree.named(parent) {
            Named::Gone => true,
            Named::Runs { made, .. } => made.is_some_and(|made| made > made_at),
            _ => false,
        };
        assert!(ended, "what started it has ended");
        let known = [(session(1), under(1, 1))];
        let mut unread = 0;
        for service in services {
            unread += usize::from(tree.around(service) == Around::Unread);
            for harnesses in [&[][..], &known] {
                let told = below(&super::held(&[service.id]), harnesses, &mut tree);
                assert_eq!(told, Below::NoHarness, "{service:?}");
            }
        }
        assert!(unread > 0, "the environment of a service does not read");
    }

    /// The way up from every process that runs ends: at the root, at a parent that is gone, or at a later process
    /// under the id of one. That later one stands on the way itself at times, and is no circle. Each time is known
    /// here, so there is none, whatever runs beside the test.
    #[test]
    fn the_climb_from_any_process_of_windows_ends_at_the_root_or_at_a_parent_that_is_gone() {
        let mut tree = OfTheSystem::default();
        assert!(matches!(tree.named(4), Named::Runs { .. }));
        let Asked(Some(Some(all))) = &tree.0 else {
            panic!("the snapshot was taken");
        };
        let ids: Vec<u32> = all.keys().copied().filter(|id| *id != 0).collect();
        // A harness made before every one of them, so that no climb ends short of the top.
        let known = [(session(1), under(1, 1))];
        for id in ids {
            let holder = Holder { id, end_made: None };
            let mut passed = Vec::new();
            let told = climb(holder, &known, &mut tree, &mut passed);
            assert!(
                matches!(told, Whose::NoSession | Whose::Unplaced(Untold::Gone, _)),
                "{told:?} from the process {id}, by {passed:?}"
            );
        }
    }

    /// The service of Windows below which the browser and the terminal of a person stand is one that
    /// the person's user may not open, and so are the processes of the system. The snapshot names
    /// the parent and the time of each, and agrees with the sources where those may ask.
    #[test]
    fn the_tree_names_a_process_that_this_user_may_not_open() {
        use crate::daemon::sources::{Seen, seen};
        let mut tree = OfTheSystem::default();
        let Named::Runs { parent, .. } = tree.named(4) else {
            panic!("Windows runs its own process, of the id 4");
        };
        assert_eq!(parent, None, "the root of the tree");
        let Asked(Some(Some(all))) = &tree.0 else {
            panic!("the snapshot was taken");
        };
        let ids: Vec<u32> = all.keys().copied().filter(|id| *id != 0).collect();
        assert!(ids.contains(&std::process::id()));
        for id in ids {
            let Named::Runs { made, .. } = tree.named(id) else {
                panic!("the snapshot names {id}");
            };
            if let Seen::Runs(process) = seen(id)
                && made != Some(process.made)
            {
                assert!(
                    made.is_none_or(|made| process.made > made),
                    "the sources name {id} at {}, and the snapshot at {made:?}",
                    process.made
                );
            }
        }
    }

    /// A word of four bytes of a table as Windows lays it in memory.
    fn word(bytes: [u8; 4]) -> u32 {
        u32::from_ne_bytes(bytes)
    }

    /// A word of eight bytes of a buffer, which holds the words of four `first` and `second` in
    /// this order in memory.
    fn pair(first: u32, second: u32) -> u64 {
        let mut bytes = [0_u8; 8];
        bytes[..4].copy_from_slice(&first.to_ne_bytes());
        bytes[4..].copy_from_slice(&second.to_ne_bytes());
        u64::from_ne_bytes(bytes)
    }

    /// A state of a row.
    fn state(state: i32) -> u32 {
        u32::try_from(state).expect("a state")
    }

    /// The connection of these tests: from `127.0.0.1:8080` to the daemon at `127.0.0.1:50000`.
    fn connection() -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    /// The row of IPv4 of the client's end of the connection, in the state `state`, made by the
    /// process `process` at `made`, as Windows lays it in a buffer of words: twenty of them.
    fn laid(state: u32, process: u32, made: i64) -> [u64; 20] {
        let mut row = [0_u64; 20];
        row[0] = pair(state, word([127, 0, 0, 1]));
        row[1] = pair(word([0x1f, 0x90, 0, 0]), word([127, 0, 0, 1]));
        row[2] = pair(word([0xc3, 0x50, 0, 0]), process);
        row[3] = u64::from_ne_bytes(made.to_ne_bytes());
        row
    }

    /// A table of the rows `rows` as Windows writes it to a buffer of words: the count, and the
    /// rows.
    fn table(rows: &[[u64; 20]]) -> Vec<u64> {
        let mut words = vec![pair(u32::try_from(rows.len()).expect("a count"), 0)];
        for row in rows {
            words.extend_from_slice(row);
        }
        words
    }

    /// What the row of the client's end of the connection says, in the state `state`, made by the
    /// process `process` at `made`.
    fn entry(state: u32, process: u32, made: i64) -> Entry {
        Entry {
            local: connection().client,
            remote: connection().daemon,
            state,
            process,
            made,
        }
    }

    /// The holder `id`, whose end Windows made at `made`.
    fn maker(id: u32, made: u64) -> Holder {
        Holder {
            id,
            end_made: Some(made),
        }
    }

    #[test]
    fn a_port_of_the_table_is_in_the_order_of_the_network() {
        assert_eq!(port(word([0x1f, 0x90, 0, 0])), 8080);
    }

    #[test]
    fn rows_are_read_only_where_every_row_that_the_count_names_lies_in_the_buffer() {
        let one = table(&[laid(5, 77, 1234)]);
        let read: Vec<Entry> = rows::<MIB_TCPROW_OWNER_MODULE>(&one)
            .expect("one row")
            .iter()
            .map(|row| row.read())
            .collect();
        assert_eq!(read, [entry(5, 77, 1234)]);
        let mut two = one.clone();
        two[0] = pair(2, 0);
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&two).is_none(),
            "a count of two rows, where one lies in the buffer"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&one[..one.len() - 1]).is_none(),
            "a count of one row, where nineteen of its twenty words lie in the buffer"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[pair(u32::MAX, 0), 0]).is_none(),
            "a count past every buffer"
        );
        assert_eq!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[pair(0, 0)]).map(|rows| rows.len()),
            Some(0),
            "a table of no rows"
        );
        assert!(
            rows::<MIB_TCPROW_OWNER_MODULE>(&[]).is_none(),
            "a buffer without its count"
        );
    }

    #[test]
    fn a_table_that_grew_since_its_size_was_asked_is_read_again_with_the_size_it_needs() {
        let served = table(&[laid(5, 77, 1234)]);
        let needs = u32::try_from(size_of_val(served.as_slice())).expect("a size");
        let mut said = [8, 100, needs].into_iter();
        let mut given = Vec::new();
        let took = read::<MIB_TCPROW_OWNER_MODULE>(|buffer| {
            given.push(buffer.len());
            if let Some(size) = said.next() {
                return Some((ERROR_INSUFFICIENT_BUFFER, size));
            }
            buffer.get_mut(..served.len())?.copy_from_slice(&served);
            Some((NO_ERROR, needs))
        });
        assert_eq!(
            took.map(|rows| rows.iter().map(|row| row.read()).collect::<Vec<_>>()),
            Some(vec![entry(5, 77, 1234)])
        );
        assert_eq!(
            given,
            [0, 1, 13, 21],
            "the size asked with no buffer, then a buffer of each size that the table said"
        );
        let mut asked = 0;
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| {
                asked += 1;
                Some((ERROR_INSUFFICIENT_BUFFER, asked * 8))
            })
            .is_none(),
            "a table that grows at every read"
        );
        assert_eq!(asked, u32::try_from(TRIES + 1).expect("a count"));
        let mut answers = [ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_SUPPORTED].into_iter();
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| Some((answers.next()?, 8))).is_none(),
            "a read that fails"
        );
        assert!(
            read::<MIB_TCPROW_OWNER_MODULE>(|_| Some((ERROR_NOT_SUPPORTED, 0))).is_none(),
            "a question of the size that fails"
        );
    }

    #[test]
    fn the_holder_is_the_process_of_the_row_of_the_clients_end_with_the_time_of_the_end() {
        let estab = state(MIB_TCP_STATE_ESTAB);
        assert_eq!(
            found(connection(), [entry(estab, 77, 1234)]),
            Holders::Held(vec![maker(77, 1234)])
        );
        assert_eq!(
            found(
                connection(),
                [entry(state(MIB_TCP_STATE_CLOSE_WAIT), 77, 1234)]
            ),
            Holders::Held(vec![maker(77, 1234)]),
            "the daemon closed its end and the client has not"
        );
        assert_eq!(
            found(
                connection(),
                [entry(state(MIB_TCP_STATE_TIME_WAIT), 77, 1234)]
            ),
            Holders::Gone,
            "the client closed its end"
        );
        assert_eq!(
            found(connection(), [entry(estab, 0, 1234)]),
            Holders::Gone,
            "a row of no process"
        );
        let daemons = Entry {
            local: connection().daemon,
            remote: connection().client,
            ..entry(estab, 77, 1234)
        };
        assert_eq!(
            found(connection(), [daemons]),
            Holders::Gone,
            "the row of the daemon's end"
        );
        for made in [0, -1] {
            assert_eq!(
                found(connection(), [entry(estab, 77, made)]),
                Holders::Unanswered,
                "a row without its time, {made}"
            );
        }
        assert_eq!(
            found(
                connection(),
                [
                    entry(estab, 78, 30),
                    entry(estab, 77, 20),
                    entry(estab, 77, 10)
                ]
            ),
            Holders::Held(vec![maker(77, 10), maker(78, 30)]),
            "each process once, with its earliest end, in the order of the ids"
        );
    }

    #[test]
    fn a_table_of_ipv6_that_cannot_be_read_is_taken_as_empty() {
        let row = MIB_TCPROW_OWNER_MODULE {
            dwState: state(MIB_TCP_STATE_ESTAB),
            dwLocalAddr: word([127, 0, 0, 1]),
            dwLocalPort: word([0x1f, 0x90, 0, 0]),
            dwRemoteAddr: word([127, 0, 0, 1]),
            dwRemotePort: word([0xc3, 0x50, 0, 0]),
            dwOwningPid: 77,
            liCreateTimestamp: 1234,
            ..MIB_TCPROW_OWNER_MODULE::default()
        };
        assert_eq!(
            of_tables(&[connection()], Some(vec![row]), None),
            [Holders::Held(vec![maker(77, 1234)])]
        );
        assert_eq!(
            of_tables(&[connection()], None, Some(Vec::new())),
            [Holders::Unanswered],
            "without the table of IPv4"
        );
    }

    /// Windows names the process that made the client's end after it ended, and may give its id to
    /// a later process: the climb from the row takes that one for a later process.
    #[test]
    fn a_process_made_after_the_clients_end_under_the_id_of_its_maker_is_a_later_one() {
        let estab = state(MIB_TCP_STATE_ESTAB);
        assert_eq!(
            climbed(
                &found(connection(), [entry(estab, 4, 45)]),
                &[(session(1), under(3, 30))],
                &mut five()
            ),
            Whose::Session(session(1), 3),
            "the process 4, made at 40, made the end at 45"
        );
        let mut tree = five();
        assert_eq!(
            climbed(
                &found(connection(), [entry(estab, 4, 35)]),
                &[(session(1), under(9, 5))],
                &mut tree
            ),
            Whose::Untold(Untold::Ended),
            "the process 4, made at 40, under the id of the one that made the end at 35"
        );
        assert_eq!(tree.asked, [4], "the climb goes no further");
    }
}

/// The reading of what Linux writes: a row of its tables, as a machine whose bytes run from the
/// lowest writes it, and the holders that the walk of `/proc` finds.
#[cfg(target_os = "linux")]
mod linux {
    use std::io;

    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::super::system::{
        Descriptor, Hides, Walk, Walked, decided, descriptor, hides as by_its_lines, told_by,
    };
    use super::*;

    /// The row of the client's end of a connection from `127.0.0.1:8080` to `127.0.0.1:50000`, of
    /// the user 1000, whose socket has the inode 12345.
    #[cfg(target_endian = "little")]
    const ROW: &str = "   3: 0100007F:1F90 0100007F:C350 01 00000000:00000000 00:00000000 00000000  1000        0 12345 1 0000000000000000 20 4 30 10 -1";

    #[cfg(target_endian = "little")]
    fn connection() -> Connection {
        Connection {
            daemon: "127.0.0.1:50000".parse().expect("an end"),
            client: "127.0.0.1:8080".parse().expect("an end"),
        }
    }

    #[cfg(target_endian = "little")]
    #[test]
    fn a_row_of_the_table_reads_as_linux_writes_it() {
        use super::super::system::{Row, socket};

        // The user and the inode of the row, where it is the client's of the connection.
        let read = |line: &str, connection: Connection| {
            let row = Row::read(line)?;
            let clients = connection.is_clients(row.local, row.remote);
            clients.then_some((row.user, row.inode))
        };
        assert_eq!(socket("socket:[12345]"), Some(12345));
        assert_eq!(socket("pipe:[12345]"), None);
        assert_eq!(read(ROW, connection()), Some((1000, 12345)));
        let mapped = ROW.replace("0100007F:", "0000000000000000FFFF00000100007F:");
        assert_eq!(
            read(&mapped, connection()),
            Some((1000, 12345)),
            "a socket of IPv6 that reaches an address of IPv4 names it as IPv6 maps it"
        );
        let daemons = Connection {
            daemon: connection().client,
            client: connection().daemon,
        };
        assert_eq!(read(ROW, daemons), None, "the row of the other end");
        assert_eq!(
            read(&ROW.replace("1F90", "1F91"), connection()),
            None,
            "the row of another port"
        );
        assert_eq!(
            read(&ROW.replace("0100007F:1F90", "0100007G:1F90"), connection()),
            None,
            "an address that is not hexadecimal"
        );
        assert_eq!(
            read(ROW.split(" 12345 ").next().expect("a row"), connection()),
            None,
            "a row that ends before its inode"
        );
    }

    /// What a walk found: the holders `held`, the processes `refused` that hid, and whether a read
    /// failed.
    fn walked(held: &[u32], refused: &[u32], failed: bool) -> Walked {
        Walked {
            held: held.iter().copied().collect(),
            refused: refused.iter().copied().collect(),
            failed,
        }
    }

    /// A row that is not read again.
    fn unread() -> io::Result<Option<(u32, u64)>> {
        panic!("the row is read again only where the socket is this user's and nobody shows it")
    }

    /// The row as it stood.
    fn stands() -> io::Result<Option<(u32, u64)>> {
        Ok(Some((1000, 12345)))
    }

    /// What a process is that is not asked for.
    fn unasked(id: u32) -> Option<Hides> {
        panic!("what {id} is is asked only where the socket is this user's and nobody shows it")
    }

    /// The processes of this user are 40 and 41 and one of its login, 45. The lines of 50 do not read, and 60
    /// ended.
    fn hides(id: u32) -> Option<Hides> {
        match id {
            40 | 41 => Some(Hides::Ours),
            45 => Some(Hides::OfTheLogin),
            50 => None,
            60 => Some(Hides::Ended),
            _ => Some(Hides::AnotherUsers),
        }
    }

    #[test]
    fn the_processes_that_hold_the_end_are_its_holders_and_no_row_is_read_again() {
        assert_eq!(
            decided((1000, 1000), &walked(&[7, 3], &[1], true), unread, unasked),
            held(&[3, 7]),
            "the processes that showed their descriptors and hold the end"
        );
    }

    /// Where nobody shows the socket, the table still names its user. One of another user is that user's.
    /// One of this user is laid to a process of this user that hides, and each of them is named. That of the
    /// login holds none, so it is named beside others alone. One that a process shows is that process's,
    /// whoever made the socket.
    #[test]
    fn a_socket_that_nobody_shows_is_told_by_its_user() {
        let hidden = |ids: &[u32]| {
            let holder = |id: &u32| Holder {
                id: *id,
                end_made: None,
            };
            Holders::Hidden(ids.iter().map(holder).collect())
        };
        assert_eq!(
            decided((1001, 1000), &walked(&[], &[1, 40], false), unread, unasked),
            Holders::AnotherUsers
        );
        assert_eq!(
            decided(
                (1001, 1000),
                &walked(&[7], &[1, 40], false),
                unread,
                unasked
            ),
            held(&[7]),
            "what another user made and a process of this one holds"
        );
        for (refused, holders, why) in [
            (&[1, 40, 41][..], hidden(&[40, 41]), "those of this user"),
            (&[1], Holders::Refused, "none of this user hides"),
            (
                &[1, 45],
                Holders::Refused,
                "that of the login holds nothing",
            ),
            (&[45], Holders::Refused, "nor does it alone"),
            (&[1, 40, 45], hidden(&[40, 45]), "its name may be another's"),
            (&[40, 50], Holders::Unanswered, "one does not read"),
            (&[1, 40, 60], hidden(&[40]), "one that ended holds nothing"),
            (&[1, 60], Holders::Refused, "nor is it one that hides"),
            (&[60], Holders::Unanswered, "nobody else hides"),
            (&[], Holders::Unanswered, "nobody hides"),
        ] {
            assert_eq!(
                decided((1000, 1000), &walked(&[], refused, false), stands, hides),
                holders,
                "{why}"
            );
        }
        // One that held the end and ended under the question: its row went before the row is read again.
        let ended = std::cell::Cell::new(false);
        let ends = |id: u32| {
            ended.set(ended.get() || id == 60);
            hides(id)
        };
        let row = || Ok((!ended.get()).then_some((1000, 12345)));
        assert_eq!(
            decided((1000, 1000), &walked(&[], &[40, 60], false), row, ends),
            Holders::Gone,
            "the row is read after the processes"
        );
    }

    /// Linux shows a process as ended once its first thread ended, though others run on and hold what it
    /// opened. Such a one counts as one that hides, and one of which nothing runs holds nothing.
    #[test]
    fn a_process_that_ended_holds_nothing_and_one_that_runs_on_without_its_first_thread_may() {
        let lines = |state: &str, users: &str, threads: u32| {
            format!("Name:\tserve\nState:\t{state}\nPid:\t70\nUid:\t{users}\nThreads:\t{threads}\n")
        };
        let named =
            |name: &str| lines("S (sleeping)", "1000\t1000\t1000\t1000", 1).replace("serve", name);
        let own = "1000\t1000\t1000\t1000";
        for (status, told) in [
            (lines("S (sleeping)", own, 1), Some(Hides::Ours)),
            (lines("S (sleeping)", "0\t0\t1000\t0", 1), Some(Hides::Ours)),
            (
                lines("S (sleeping)", "0\t0\t0\t0", 1),
                Some(Hides::AnotherUsers),
            ),
            (named("(sd-pam)"), Some(Hides::OfTheLogin)),
            (named("systemd"), Some(Hides::OfTheLogin)),
            (
                named("systemd").replace("1000", "0"),
                Some(Hides::AnotherUsers),
            ),
            (named("systemd-x"), Some(Hides::Ours)),
            (named("sd-pam"), Some(Hides::Ours)),
            (named("(sd-pam) x"), Some(Hides::Ours)),
            (
                named("(sd-pam)").replace("1000", "0"),
                Some(Hides::AnotherUsers),
            ),
            (lines("Z (zombie)", own, 1), Some(Hides::Ended)),
            (lines("Z (zombie)", own, 2), Some(Hides::Ours)),
            (lines("Z (zombie)", "0\t0\t0\t0", 1), Some(Hides::Ended)),
            ("Name:\tserve\nUid:\t1000\n".to_owned(), None),
        ] {
            assert_eq!(told_by(&status, 1000), told, "{status}");
        }
    }

    /// A process that refused its descriptors and is gone by the time its lines are read ended, as every program
    /// that ends does under a look. It is passed over, and does not leave the whole look without an answer. One
    /// whose lines Linux refuses, or whose lines do not read, may hold the connection.
    #[test]
    fn a_process_that_is_gone_before_its_lines_are_read_holds_nothing() {
        let by = |error: io::Error| by_its_lines(Err(error), 1000);
        let gone = [
            io::Error::from(io::ErrorKind::NotFound),
            io::Error::from_raw_os_error(libc::ENOENT),
            io::Error::from_raw_os_error(libc::ESRCH),
        ];
        for error in gone {
            let case = format!("{error:?}");
            assert_eq!(by(error), Some(Hides::Ended), "{case}");
        }
        for error in [libc::EPERM, libc::EACCES, libc::EMFILE, libc::EIO] {
            assert_eq!(by(io::Error::from_raw_os_error(error)), None, "{error}");
        }
        assert_eq!(by_its_lines(Ok(String::new()), 1000), None, "no lines");
    }

    /// Linux lists the descriptors of a process that holds a capability which the daemon does not, and refuses
    /// what each of them is. That process hides as one does whose descriptors are not listed. A descriptor that
    /// was closed since the list hides nothing, and neither does a process that ended.
    #[test]
    fn a_process_whose_descriptors_are_listed_and_not_told_hides() {
        let error = |code: i32| io::Error::from_raw_os_error(code);
        let link = |to: &str| descriptor(Ok(PathBuf::from(to)));
        assert_eq!(link("socket:[12345]"), Descriptor::Socket(12345));
        assert_eq!(link("/work/shop"), Descriptor::Other);
        assert_eq!(descriptor(Err(error(libc::ENOENT))), Descriptor::Other);
        for refused in [libc::EACCES, libc::EPERM] {
            assert_eq!(descriptor(Err(error(refused))), Descriptor::Refused);
        }
        let inodes = BTreeSet::from([12345, 6]);
        let mut walk = Walk::default();
        let shows = |all: &[Descriptor]| Ok(Vec::from(all).into_iter().map(Ok));
        let (ours, another) = (Descriptor::Socket(12345), Descriptor::Socket(7));
        walk.takes(
            40,
            shows(&[Descriptor::Other, Descriptor::Refused, ours]),
            &inodes,
        );
        walk.takes(41, shows(&[Descriptor::Other, another, ours]), &inodes);
        for (id, code) in [(42, libc::EACCES), (43, libc::ENOENT), (44, libc::ESRCH)] {
            let refused: io::Result<std::vec::IntoIter<_>> = Err(error(code));
            walk.takes(id, refused, &inodes);
        }
        let found = |walk: &Walk, inode| {
            let Walked {
                held,
                refused,
                failed,
            } = walk.of(inode);
            let ids = |ids: BTreeSet<u32>| ids.into_iter().collect::<Vec<_>>();
            (ids(held), ids(refused), failed)
        };
        assert_eq!(found(&walk, 12345), (vec![41], vec![40, 42], false));
        assert_eq!(found(&walk, 6), (vec![], vec![40, 42], false));
        walk.takes(45, Ok(std::iter::once(Err(error(libc::EMFILE)))), &inodes);
        assert_eq!(
            found(&walk, 6),
            (vec![], vec![40, 42], true),
            "a read failed"
        );
    }

    /// Who sends, at which login: a node with systemd as Linux shows it to the daemon, which the manager of the
    /// user started and which holds no capability.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Sends {
        /// A program of the session, in its tree.
        Sessions,
        /// The browser of the person at the machine.
        AtTheMachine,
        /// The `sshd` that carries the tunnel of the person.
        Tunnel,
        /// A program that conceals its connection and does not hide.
        Conceals,
    }

    /// A node that a test draws.
    #[derive(Clone, Copy, Debug)]
    struct Node {
        /// Whether the login at the machine holds a capability that the daemon does not.
        more: bool,
        /// Whether an `ssh-agent` runs, which hides on every node.
        agent: bool,
        /// Whether the session runs at the machine, or in a terminal that `ssh` opened.
        at_the_machine: bool,
    }

    impl Node {
        /// What the daemon says of the connection of `sends`, by the real steps over what Linux says of each
        /// process here.
        fn told(self, sends: Sends) -> Whose {
            // The ids: 1 the first process, 10 the manager of the user, 11 its `(sd-pam)`, 12 the agent, 20 the
            // shell of the login at the machine and 21 the browser below it, 40 the `sshd` of a terminal and 41
            // its shell, 50 that of the tunnel, 30 the harness of the session and 31 a program below it.
            let shell = if self.at_the_machine { 20 } else { 41 };
            let more = |id| {
                self.more
                    && ([20, 21].contains(&id) || (self.at_the_machine && (30..40).contains(&id)))
            };
            let processes = [
                (1, "systemd", None),
                (10, "systemd", Some(1)),
                (11, "(sd-pam)", Some(10)),
                (12, "ssh-agent", Some(1)),
                (20, "bash", Some(1)),
                (21, "browser", Some(20)),
                (40, "sshd", Some(1)),
                (41, "bash", Some(40)),
                (50, "sshd", Some(1)),
                (30, "claude", Some(shell)),
                (31, "curl", Some(30)),
            ];
            let runs = |id: u32| match id {
                12 => self.agent,
                40 | 41 => !self.at_the_machine,
                50 => sends == Sends::Tunnel,
                _ => true,
            };
            let holds = match sends {
                Sends::Sessions => 31,
                Sends::AtTheMachine => 21,
                Sends::Tunnel => 50,
                Sends::Conceals => 0,
            };
            let refused = || io::Error::from_raw_os_error(libc::EACCES);
            let (inodes, mut walk) = (BTreeSet::from([12345]), Walk::default());
            let (mut tree, mut lines) = (Drawn::default(), BTreeMap::new());
            for (id, name, parent) in processes.into_iter().filter(|(id, ..)| runs(*id)) {
                let shown = if [1, 11, 12, 40, 50].contains(&id) {
                    Err(refused())
                } else {
                    // The manager holds the capability on each such node, whatever a login holds.
                    let link = if id == 10 || more(id) {
                        Err(refused())
                    } else if id == holds {
                        Ok(PathBuf::from("socket:[12345]"))
                    } else {
                        Ok(PathBuf::from("/dev/null"))
                    };
                    Ok(std::iter::once(Ok(descriptor(link))))
                };
                walk.takes(id, shown, &inodes);
                let user = if id == 1 { 0 } else { 1000 };
                let status =
                    format!("Name:\t{name}\nState:\tS (sleeping)\nUid:\t{user}\nThreads:\t1\n");
                lines.insert(id, status);
                let made = Some(u64::from(id));
                tree.says(id, Named::Runs { made, parent });
                if more(id) {
                    tree.says_around(id, Around::Unread);
                }
            }
            let hides = |id: u32| by_its_lines(Ok(lines[&id].clone()), 1000);
            let holders = decided((1000, 1000), &walk.of(12345), stands, hides);
            climbed(&holders, &[(session(1), under(30, 30))], &mut tree)
        }
    }

    /// The table of who sends what at which login, while the session is known. A program of the session is
    /// refused at each, also where Linux shows the daemon nothing of what the login holds. There the person at
    /// the machine cannot be told from the session of that login and is refused beside it, and is taken with a
    /// page while the session runs elsewhere. A program that conceals its connection is laid to the programs that
    /// hide, and the manager and the `(sd-pam)` of the user are none that could hold it.
    #[test]
    fn who_sends_is_told_at_a_login_with_a_capability_that_the_daemon_does_not_hold() {
        use crate::daemon::inbox::sender::{
            Commanded, Confirms, Persons, not_the_persons, not_the_persons_by_a_page,
        };

        let the_sessions = Whose::Session(session(1), 30);
        let below = Whose::Untold(Untold::HiddenBelow(session(1), 30));
        let hidden = Whose::Untold(Untold::Hidden);
        let nobody = Whose::Untold(Untold::Refused);
        // (one capability more, the session at the machine) and what is said of each who sends.
        for (more, at_the_machine, sessions, person, tunnel) in [
            (false, true, the_sessions, Whose::NoSession, hidden),
            (false, false, the_sessions, Whose::NoSession, hidden),
            (true, true, below, below, below),
            (true, false, the_sessions, hidden, hidden),
        ] {
            for agent in [false, true] {
                let node = Node {
                    more,
                    agent,
                    at_the_machine,
                };
                // Beside the `sshd` of the terminal of the session, or an agent, something may hold it.
                let hides = agent || more || !at_the_machine;
                let conceals = match (hides, more && at_the_machine) {
                    (_, true) => below,
                    (true, false) => hidden,
                    (false, false) => nobody,
                };
                for (sends, whose) in [
                    (Sends::Sessions, sessions),
                    (Sends::AtTheMachine, person),
                    (Sends::Tunnel, tunnel),
                    (Sends::Conceals, conceals),
                ] {
                    let told = node.told(sends);
                    assert_eq!(told, whose, "{sends:?}, {node:?}");
                    // The harness of a login with more is one that Linux shows the daemon no environment of.
                    let closed = (more && at_the_machine).then_some((session(1), 30));
                    for step in [Persons::Code, Persons::Page, Persons::Conversation] {
                        let open = not_the_persons(told, step, None, closed).is_none();
                        let taken = [Whose::NoSession, hidden].contains(&whose);
                        assert_eq!(open, taken, "{sends:?}, {node:?}: {step:?}");
                    }
                    let stop = Persons::Command(Commanded::Stop(session(1)));
                    for asked in [
                        Persons::Prompt(session(1)),
                        Persons::Confirms(Confirms::Rules),
                        stop,
                    ] {
                        let by_a_page = not_the_persons_by_a_page(told, asked, None, closed);
                        let taken = [Whose::NoSession, hidden].contains(&whose);
                        assert_eq!(by_a_page.is_none(), taken, "{sends:?}, {node:?}: {asked:?}");
                        let by_the_token = not_the_persons(told, asked, None, closed);
                        let taken = whose == Whose::NoSession;
                        assert_eq!(
                            by_the_token.is_none(),
                            taken,
                            "{sends:?}, {node:?}: {asked:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_read_of_the_walk_that_failed_is_unanswered() {
        assert_eq!(
            decided((1000, 1000), &walked(&[], &[40], true), stands, unasked),
            Holders::Unanswered
        );
    }

    #[test]
    fn where_no_process_holds_the_end_the_row_read_again_tells_whether_it_is_gone() {
        for (again, holders, why) in [
            (Ok(None), Holders::Gone, "the row is gone"),
            (
                Ok(Some((1000, 0))),
                Holders::Gone,
                "the row has no inode now",
            ),
            (
                Ok(Some((1000, 12345))),
                Holders::Unanswered,
                "the row still names the inode",
            ),
            (
                Err(io::Error::other("a read of the table")),
                Holders::Unanswered,
                "the row is not read again",
            ),
        ] {
            assert_eq!(
                decided((1000, 1000), &walked(&[], &[], false), || again, hides),
                holders,
                "{why}"
            );
        }
    }
}

/// What the calls of macOS that read the processes say, which the tests of every system of the
/// family of Unix read.
#[cfg(unix)]
mod libproc {
    use core::ffi::c_int;

    use super::super::libproc::{TRIES, Unread, answered, listed};

    #[test]
    fn a_call_that_gives_nothing_failed_where_the_system_says_why() {
        assert_eq!(answered(64, 0), Ok(64));
        assert_eq!(
            answered(64, libc::EPERM),
            Ok(64),
            "a count, after the error of an earlier call"
        );
        assert_eq!(answered(0, 0), Ok(0), "a call that wrote nothing");
        assert_eq!(answered(0, libc::ESRCH), Err(Unread::Gone));
        assert_eq!(answered(0, libc::EPERM), Err(Unread::Refused));
        assert_eq!(answered(0, libc::EACCES), Err(Unread::Refused));
        assert_eq!(answered(0, libc::EIO), Err(Unread::Failed));
        assert_eq!(answered(-1, 0), Err(Unread::Failed));
    }

    #[test]
    fn a_list_of_the_processes_that_fills_its_room_is_read_again_with_more() {
        let running: Vec<c_int> = (1..=150).collect();
        let mut given = Vec::new();
        let ids = listed(10, |room| {
            given.push(room.len());
            let wrote = running.len().min(room.len());
            room[..wrote].copy_from_slice(&running[..wrote]);
            c_int::try_from(wrote).expect("a count")
        });
        assert_eq!(ids, Some(running.clone()));
        assert_eq!(
            given,
            [74, 148, 296],
            "room for the count and 64 more, and twice that where the list filled it"
        );
        let mut tries = 0;
        assert_eq!(
            listed(10, |room| {
                tries += 1;
                c_int::try_from(room.len()).expect("a count")
            }),
            None,
            "a list that fills every room"
        );
        assert_eq!(tries, TRIES);
        assert_eq!(listed(10, |_| -1), None, "a list that failed");
        assert_eq!(listed(-1, |_| 0), None, "a count that failed");
    }
}

/// The reading of what macOS writes: an end of a socket, and the descriptors of a process of
/// another user.
#[cfg(target_os = "macos")]
mod macos {
    use core::ffi::c_int;

    use super::super::libproc::Unread;
    use super::super::system::{end, own_user, sockets};

    /// A port as macOS keeps it: in the order of the network, as a number of the machine.
    fn port(port: u16) -> c_int {
        c_int::from(port.to_be())
    }

    #[test]
    fn an_end_of_a_socket_reads_as_macos_writes_it() {
        let mut four = [0_u8; 16];
        four[12..].copy_from_slice(&[127, 0, 0, 1]);
        assert_eq!(
            end(0x1, four, port(8080)),
            Some("127.0.0.1:8080".parse().expect("an end"))
        );
        let six = std::net::Ipv6Addr::LOCALHOST.octets();
        assert_eq!(
            end(0x2, six, port(50000)),
            Some("[::1]:50000".parse().expect("an end"))
        );
        assert_eq!(end(0, four, port(8080)), None, "an end of no family");
        assert_eq!(end(0x1, four, -1), None, "a port out of range");
    }

    /// macOS gives 0 where it refuses to list the descriptors of a process, here the first
    /// process, launchd, which is the administrator's: the refusal is told as one, and not taken
    /// for a process with no descriptors. An administrator may list them, and so tells nothing.
    #[test]
    fn the_descriptors_of_a_process_of_another_user_are_refused() {
        if own_user() == 0 {
            return;
        }
        assert!(
            matches!(sockets(1), Err(Unread::Refused)),
            "the descriptors of launchd"
        );
    }
}
