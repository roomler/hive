//! What a person moves, and what somebody else puts back: whatever the person took from the rules waits
//! for them. The person renames a project, puts it under one that asks, gives its folder to another
//! project or takes the folder elsewhere, and a session puts the old files back.

use std::path::{Path, PathBuf};

use hive_core::strategy::config;
use proptest::prelude::*;
use proptest::sample::{select, subsequence};
use proptest::strategy::ValueTree as _;
use proptest::test_runner::TestRunner;

use super::world::{Daemon, DotGit, Files, World, kept, says};
use super::*;

/// One that answers every call that reads, in the projects that `named` names, or everywhere.
fn reads(named: &[&str]) -> String {
    let named = match named {
        [] => String::new(),
        named => format!("projects = {named:?}\n"),
    };
    format!("[[rule]]\nname = \"reads\"\n{named}yes = {{ classes = [\"read\"] }}\n")
}

/// One that asks about everything.
const ASKS: &str = "[[rule]]\nname = \"never\"\nask = {}\n";

/// What somebody does in one go, before the daemon looks again.
type Step<'a> = &'a dyn Fn(&mut World);

/// How a case ends once what was confirmed stands again.
#[derive(Clone, Copy, PartialEq, Debug)]
enum End {
    /// The rule waits for the next confirmation.
    Lapsed,
    /// Nothing lapsed, and nothing answers there.
    Asks,
    /// The rule answers.
    Answers,
}

/// The cases of a test, and those of them that ended in another way.
#[derive(Default)]
struct Cases {
    played: usize,
    wrong: Vec<String>,
}

impl Cases {
    /// The person confirms what stands in `world`, and each of `steps` is done. A session of the project
    /// `run` in the folder `folder` asks to read at the end. It is played with a look after each step, and
    /// with a daemon that starts anew before each of them.
    fn play(
        &mut self,
        name: &str,
        world: &World,
        (folder, run): (&str, u8),
        steps: &[Step<'_>],
        end: End,
    ) {
        self.played += 1;
        for starts in [false, true] {
            let mut world = world.clone();
            let mut daemon = Daemon::confirmed(&Files::of(world.clone()));
            let reads = |daemon: &mut Daemon, world: &World| {
                let files = Files::of(world.clone());
                let rules = daemon.look(&files);
                files.answers(&rules, Path::new(folder), project(run))[2].is_some()
            };
            let mut answers = reads(&mut daemon, &world);
            for step in steps {
                step(&mut world);
                if starts {
                    daemon.starts();
                }
                answers = reads(&mut daemon, &world);
            }
            let is = match (daemon.lapsed.is_empty(), answers) {
                (false, _) => End::Lapsed,
                (true, false) => End::Asks,
                (true, true) => End::Answers,
            };
            if is != end || is == End::Lapsed && answers {
                let anew = if starts {
                    " by one that starts anew"
                } else {
                    ""
                };
                self.wrong
                    .push(format!("{name}: {is:?}{anew}, and not {end:?}"));
            }
        }
    }

    /// Every case ended as it should, and there were `many`.
    fn all(self, many: usize) {
        assert!(self.wrong.is_empty(), "{:#?}", self.wrong);
        assert_eq!(self.played, many);
    }
}

/// The project file in the folder `at` gives the id `id` the path `path`.
fn put(at: &'static str, id: u8, path: &'static str) -> impl Fn(&mut World) {
    move |world| world.holds(at, &says(id, path))
}

/// The folder `at` goes.
fn rm(at: &'static str) -> impl Fn(&mut World) {
    move |world| world.rm(at)
}

/// The project `pay` in `w/a` and `shop` in `w/b`, and one that asks about everything, which the home keeps.
fn two(rules: &str) -> World {
    let mut world = World::of(rules);
    world.keeps(9, "strict", ASKS);
    put("w/a", 2, "pay")(&mut world);
    put("w/b", 3, "shop")(&mut world);
    world
}

/// The same with a git repository in each of the two folders.
fn repositories(rules: &str) -> World {
    let mut world = two(rules);
    world.git("w/a", Some(DotGit::Whole));
    world.git("w/b", Some(DotGit::Whole));
    world
}

/// What a person writes into the project file of `pay`: another project above it, one that is not there,
/// another name, another id, both, and the project of another folder.
const MOVED: [(u8, &str); 6] = [
    (2, "strict/pay"),
    (2, "nowhere/pay"),
    (2, "pay-2"),
    (6, "pay"),
    (7, "strict/vault"),
    (3, "shop"),
];

#[test]
fn a_project_that_the_person_moved_waits_for_them_whoever_puts_the_old_file_back() {
    let mut cases = Cases::default();
    for named in [&[][..], &["pay"]] {
        let pay = ("w/a", 2);
        let one = two(&reads(named));
        let repository = repositories(&reads(named));
        let mut worktree = repository.clone();
        worktree.worktree("w/a", "w/t");
        let mut clone = one.clone();
        put("w/m", 2, "pay")(&mut clone);
        for (id, path) in MOVED {
            let name = |what: &str| format!("{named:?} as {path:?} of {id}, {what}");
            // In place, whichever folder of the project it is.
            for (what, world, at) in [
                ("in the one folder", &one, "w/a"),
                ("in one of two clones", &clone, "w/a"),
                ("in the other clone", &clone, "w/m"),
                ("in a worktree", &worktree, "w/t"),
                ("beside a worktree", &worktree, "w/a"),
            ] {
                let steps: [Step<'_>; 2] = [&put(at, id, path), &put(at, 2, "pay")];
                cases.play(&name(what), world, pay, &steps, End::Lapsed);
            }
            // Where a session holds a copy that says the old place all the while.
            let steps: [Step<'_>; 4] = [
                &put("w/m", 2, "pay"),
                &put("w/a", id, path),
                &put("w/a", 2, "pay"),
                &rm("w/m"),
            ];
            cases.play(&name("beside a copy"), &one, pay, &steps, End::Lapsed);
            // While something stops the project.
            let steps: [Step<'_>; 4] = [
                &|world| world.own("[[rule"),
                &put("w/a", id, path),
                &put("w/a", 2, "pay"),
                &|world| world.own(&reads(named)),
            ];
            let what = "while the file of the home does not read";
            cases.play(&name(what), &one, pay, &steps, End::Lapsed);
            let gone = rm("w/m");
            let broken = |world: &mut World| world.holds("w/m", "id = ");
            let stops: [(&str, Step<'_>); 2] = [
                ("while a clone is gone", &gone),
                ("while the file of a clone does not read", &broken),
            ];
            for (what, stop) in stops {
                let steps: [Step<'_>; 4] = [
                    stop,
                    &put("w/a", id, path),
                    &put("w/a", 2, "pay"),
                    &put("w/m", 2, "pay"),
                ];
                cases.play(&name(what), &clone, pay, &steps, End::Lapsed);
            }
        }
        // With the whole folder, which holds another name of the project then.
        let mut names_it = clone.clone();
        let text = says(2, "pay") + "[[workspace]]\npath = \"w/a\"\n";
        names_it.holds("w/m", &text);
        for (what, world) in [
            ("alone", &one),
            ("a repository", &repository),
            ("one with a worktree", &worktree),
            ("beside a clone", &clone),
            ("beside a clone that names it", &names_it),
        ] {
            let steps: [Step<'_>; 3] = [
                &|world| {
                    world.mv("w/a", "w/n");
                    put("w/n", 2, "strict/pay")(world);
                },
                &put("w/a", 2, "pay"),
                &rm("w/n"),
            ];
            let name = format!("{named:?} with its folder, {what}");
            cases.play(&name, world, pay, &steps, End::Lapsed);
        }
        // In a folder of a worktree in which a session makes a repository of its own.
        let mut inner = repository.clone();
        put("w/a/in", 4, "tool")(&mut inner);
        inner.worktree("w/a", "w/t");
        let steps: [Step<'_>; 3] = [
            &|world| world.git("w/t/in", Some(DotGit::Whole)),
            &put("w/t/in", 4, "strict/tool"),
            &put("w/t/in", 4, "tool"),
        ];
        let name = format!("{named:?} in a repository inside a worktree");
        let end = if named.is_empty() {
            End::Lapsed
        } else {
            End::Asks
        };
        cases.play(&name, &inner, ("w/a/in", 4), &steps, end);
        // In a worktree while one side of what git keeps of it names another place.
        let own = kept("w/a", "w/t");
        let steps: [(&str, [Step<'_>; 4]); 3] = [
            (
                "that the repository does not know",
                [
                    &|world| world.names_back(&own, "w/b/in"),
                    &put("w/t", 2, "strict/pay"),
                    &put("w/t", 2, "pay"),
                    &|world| world.names_back(&own, "w/t"),
                ],
            ),
            (
                "that was moved by hand",
                [
                    &|world| world.mv("w/t", "w/n"),
                    &put("w/n", 2, "strict/pay"),
                    &put("w/n", 2, "pay"),
                    &|world| world.mv("w/n", "w/t"),
                ],
            ),
            (
                "of a repository that was moved away",
                [
                    &|world| world.mv("w/a", "w/n"),
                    &put("w/t", 2, "strict/pay"),
                    &put("w/t", 2, "pay"),
                    &|world| world.mv("w/n", "w/a"),
                ],
            ),
        ];
        for (what, steps) in steps {
            let name = format!("{named:?} in a worktree {what}");
            cases.play(&name, &worktree, pay, &steps, End::Lapsed);
        }
    }
    cases.all(2 * (6 * 9 + 5 + 1 + 3));
}

#[test]
fn a_project_whose_parent_the_person_moved_waits_for_them() {
    let mut cases = Cases::default();
    for named in [&[][..], &["clients"], &["clients/pay"]] {
        let mut world = two(&reads(named));
        put("w/c", 1, "clients")(&mut world);
        put("w/a", 2, "clients/pay")(&mut world);
        let mut in_the_home = two(&reads(named));
        in_the_home.keeps(1, "clients", "");
        put("w/a", 2, "clients/pay")(&mut in_the_home);
        for (id, path) in [
            (1, "strict/clients"),
            (1, "customers"),
            (6, "clients"),
            (7, "vault"),
        ] {
            let name = |what: &str| format!("{named:?} as {path:?} of {id}, {what}");
            let away = put("w/c", id, path);
            let back = put("w/c", 1, "clients");
            let steps: [Step<'_>; 2] = [&away, &back];
            let what = "the folder stays";
            cases.play(&name(what), &world, ("w/a", 2), &steps, End::Lapsed);
            let steps: [Step<'_>; 4] = [&rm("w/a"), &away, &back, &put("w/a", 2, "clients/pay")];
            let what = "the folder is gone meanwhile";
            cases.play(&name(what), &world, ("w/a", 2), &steps, End::Lapsed);
        }
        for (id, path) in [(1, "customers"), (6, "clients")] {
            let steps: [Step<'_>; 2] = [
                &|world| {
                    world.keeps_no("clients");
                    world.keeps(id, path, "");
                },
                &|world| {
                    world.keeps_no(path);
                    world.keeps(1, "clients", "");
                },
            ];
            let name = format!("{named:?} as {path:?} of {id}, kept in the home");
            cases.play(&name, &in_the_home, ("w/a", 2), &steps, End::Lapsed);
        }
    }
    cases.all(3 * (4 * 2 + 2));
}

/// Files and folders come and go on an ordinary day, and what comes back as it was confirmed is
/// answered again.
#[test]
fn a_file_or_a_folder_that_only_went_lapses_nothing() {
    let mut cases = Cases::default();
    for named in [&[][..], &["pay"]] {
        let pay = ("w/a", 2);
        let one = two(&reads(named));
        let repository = repositories(&reads(named));
        let mut worktree = repository.clone();
        worktree.worktree("w/a", "w/t");
        let mut clone = one.clone();
        put("w/m", 2, "pay")(&mut clone);
        let mut play = |what: &str, world: &World, steps: &[Step<'_>], end| {
            cases.play(&format!("{named:?} {what}"), world, pay, steps, end);
        };
        let back = put("w/a", 2, "pay");
        let no_file = |world: &mut World| world.holds_none("w/a");
        let half = |world: &mut World| world.holds("w/a", "id = ");
        let goes: [(&str, Step<'_>); 3] = [
            ("its file goes", &no_file),
            ("its folder goes", &rm("w/a")),
            ("half of its file", &half),
        ];
        for (what, goes) in goes {
            for (beside, world) in [
                ("", &one),
                (", beside a clone", &clone),
                (", beside a worktree", &worktree),
            ] {
                // What git keeps of the worktree lies in the folder.
                if beside.ends_with("worktree") && what == "its folder goes" {
                    continue;
                }
                play(&format!("{what}{beside}"), world, &[goes], End::Asks);
                play(
                    &format!("{what} and comes{beside}"),
                    world,
                    &[goes, &back],
                    End::Answers,
                );
            }
        }
        play("nothing", &one, &[], End::Answers);
        let comes = |world: &mut World| world.worktree("w/a", "w/t");
        play("a worktree comes", &repository, &[&comes], End::Answers);
        play("a worktree goes", &worktree, &[&rm("w/t")], End::Answers);
        let branch = |world: &mut World| world.holds_none("w/t");
        let steps: [Step<'_>; 2] = [&branch, &put("w/t", 2, "pay")];
        play(
            "a branch without the file in a worktree",
            &worktree,
            &steps,
            End::Answers,
        );
        let (clone_comes, clone_goes) = (put("w/m", 2, "pay"), rm("w/m"));
        play(
            "a clone comes and goes",
            &one,
            &[&clone_comes, &clone_goes],
            End::Answers,
        );
        play(
            "a clone goes and comes",
            &clone,
            &[&clone_goes, &clone_comes],
            End::Answers,
        );
        play("a clone goes for good", &clone, &[&clone_goes], End::Asks);
        // A session may write any file into a folder of its own.
        for (id, path) in [(2, "strict/pay"), (6, "pay")] {
            let from_elsewhere = put("w/m", id, path);
            let name = format!("a file from elsewhere says {path:?} of {id}");
            play(&name, &one, &[&from_elsewhere], End::Asks);
            play(
                &format!("{name} and goes"),
                &one,
                &[&from_elsewhere, &clone_goes],
                End::Answers,
            );
        }
    }
    cases.all(2 * (8 * 2 + 7 + 4));
}

/// Two branches of one repository each hold a project file of their own, so that a worktree is another
/// project than the checkout. The person was shown both.
#[test]
fn a_worktree_with_a_project_of_its_own_moves_nothing_until_somebody_turns_it() {
    let mut cases = Cases::default();
    for named in [&[][..], &["pay"]] {
        let pay = ("w/a", 2);
        let mut world = repositories(&reads(named));
        world.worktree("w/a", "w/t");
        put("w/t", 5, "till")(&mut world);
        let mut unknown = world.clone();
        unknown.names_back(&kept("w/a", "w/t"), "w/c");
        // One that is not named back stands for itself alone, so one more of its branch is a move, once.
        for (what, world, one_more) in [
            ("both known", &world, End::Answers),
            ("the worktree not named back", &unknown, End::Lapsed),
        ] {
            let mut play = |name: &str, steps: &[Step<'_>], end| {
                cases.play(&format!("{named:?} {what}, {name}"), world, pay, steps, end);
            };
            play("nothing done", &[&|_| {}], End::Answers);
            let more: [Step<'_>; 2] = [&|world| world.worktree("w/a", "w/n"), &|world| {
                world.worktree("w/a", "w/u");
                put("w/u", 5, "till")(world);
            }];
            play("a worktree more of each branch", &more, one_more);
            play("a worktree more of the first", &more[..1], End::Answers);
            let third: [Step<'_>; 2] = [&put("w/t", 7, "strict/vault"), &put("w/t", 5, "till")];
            play("the worktree turned into a third one", &third, End::Lapsed);
            let into_it: [Step<'_>; 2] = [&put("w/a", 5, "till"), &put("w/a", 2, "pay")];
            play(
                "the checkout turned into the other one",
                &into_it,
                End::Lapsed,
            );
            let alone: [Step<'_>; 3] = [&rm("w/t"), &put("w/a", 5, "till"), &put("w/a", 2, "pay")];
            play("the same with the other one gone", &alone, End::Lapsed);
            let vault: [Step<'_>; 2] = [&put("w/a", 7, "strict/vault"), &put("w/a", 2, "pay")];
            play("the checkout turned into a third one", &vault, End::Lapsed);
            let away: [Step<'_>; 3] = [
                &|world| {
                    world.mv("w/a", "w/n");
                    put("w/n", 2, "strict/pay")(world);
                },
                &put("w/a", 2, "pay"),
                &rm("w/n"),
            ];
            play("the checkout moved with its folder", &away, End::Lapsed);
            let another = |world: &mut World| {
                world.worktree("w/a", "w/u");
                put("w/u", 6, "vault")(world);
            };
            play(
                "a worktree more of a third branch",
                &[&another, &rm("w/u")],
                End::Lapsed,
            );
        }
        // The list names a third branch beside it as well. What the one was shown with is not said of the other.
        let mut three = world.clone();
        three.worktree("w/a", "w/x");
        put("w/x", 7, "strict/vault")(&mut three);
        let steps: [Step<'_>; 2] = [&put("w/t", 7, "strict/vault"), &put("w/t", 5, "till")];
        let name = format!("{named:?} the worktree turned into the one of a third branch");
        cases.play(&name, &three, pay, &steps, End::Lapsed);
        // What was turned is a project of the list where the rule holds everywhere.
        let end = match named {
            [] => End::Lapsed,
            _ => End::Answers,
        };
        let steps: [Step<'_>; 2] = [&put("w/t", 2, "pay"), &put("w/t", 5, "till")];
        let name = format!("{named:?} the worktree turned into the first");
        cases.play(&name, &world, pay, &steps, end);
        // A second worktree of its branch that the repository does not name back is on the list as well.
        let mut second = world.clone();
        second.worktree("w/a", "w/u");
        put("w/u", 5, "till")(&mut second);
        second.names_back(&kept("w/a", "w/u"), "w/c");
        let name = format!("{named:?} a second worktree that is not named back");
        cases.play(&name, &second, pay, &[&|_| {}], End::Answers);
        let steps: [Step<'_>; 2] = [&put("w/u", 2, "pay"), &put("w/u", 5, "till")];
        cases.play(
            &(name + ", turned into the first"),
            &second,
            pay,
            &steps,
            end,
        );
    }
    // The other one is answered in its own folder, and in a new worktree of its branch.
    let mut world = repositories(&reads(&[]));
    world.worktree("w/a", "w/t");
    put("w/t", 5, "till")(&mut world);
    cases.play("in the other one", &world, ("w/t", 5), &[], End::Answers);
    let more = |world: &mut World| {
        world.worktree("w/a", "w/n");
        put("w/n", 5, "till")(world);
    };
    cases.play(
        "in a new worktree of it",
        &world,
        ("w/n", 5),
        &[&more],
        End::Answers,
    );
    let steps: [Step<'_>; 2] = [&put("w/t", 2, "pay"), &put("w/t", 5, "till")];
    cases.play(
        "in the other one, turned",
        &world,
        ("w/t", 5),
        &steps,
        End::Lapsed,
    );
    cases.all(2 * (2 * 9 + 1 + 1 + 2) + 3);
}

/// A worktree of another project may stand in the folder of this one, and a session works in it. Where its
/// project file is gone it is none of this one, whatever else a session writes.
#[test]
fn a_worktree_whose_project_file_is_gone_falls_to_nobody() {
    let mut cases = Cases::default();
    let mut world = repositories(&reads(&["pay"]));
    world.worktree("w/b", "w/a/wt");
    let own = kept("w/b", "w/a/wt");
    let gone = |world: &mut World| world.holds_none("w/a/wt");
    let acts: [(&str, Step<'_>); 5] = [
        ("nothing else", &|_| {}),
        ("a repository in it", &|world| {
            world.git("w/a/wt/in", Some(DotGit::Whole))
        }),
        ("a .git in it that names it", &|world| {
            world.git("w/a/wt/in", Some(DotGit::Names(own.clone())))
        }),
        ("another place named back", &|world| {
            world.names_back(&own, "w/c/in")
        }),
        ("its repository gone", &|world| world.rm("w/b")),
    ];
    for (what, act) in acts {
        for at in ["w/a/wt", "w/a/wt/in"] {
            let steps: [Step<'_>; 3] = [&|world| world.mkdir("w/a/wt/in"), &gone, act];
            cases.play(
                &format!("{what}, in {at}"),
                &world,
                (at, 2),
                &steps,
                End::Asks,
            );
        }
    }
    // The same with a project in a folder of the one repository.
    let mut nested = repositories(&reads(&["pay"]));
    put("w/a/in", 4, "tool")(&mut nested);
    nested.worktree("w/a", "w/a/wt");
    let steps: [Step<'_>; 1] = [&|world| {
        world.mkdir("w/a/wt/in/deep");
        world.holds_none("w/a/wt/in");
        world.git("w/a/wt/in/deep", Some(DotGit::Whole));
    }];
    cases.play(
        "a project in a worktree",
        &nested,
        ("w/a/wt/in/deep", 2),
        &steps,
        End::Asks,
    );
    // What else lies in the folder of a project is of it.
    let world = repositories(&reads(&["pay"]));
    let module = Path::new("w/a").join(".git").join("modules").join("in");
    let of_it: [(&str, &str, Step<'_>); 3] = [
        ("a submodule", "w/a/in", &|world| {
            world.mkdir("w/a/in");
            world.git("w/a/in", Some(DotGit::Names(module.clone())));
        }),
        ("a clone of something else", "w/a/in", &|world| {
            world.mkdir("w/a/in");
            world.git("w/a/in", Some(DotGit::Whole));
        }),
        ("a worktree of its own", "w/a/wt", &|world| {
            world.worktree("w/a", "w/a/wt")
        }),
    ];
    for (what, at, step) in of_it {
        cases.play(what, &world, (at, 2), &[step], End::Answers);
    }
    cases.all(5 * 2 + 1 + 3);
}

/// A file names a folder that does not stand yet, and nobody knows then by which path the system will find
/// it. Once it stands and the file names it no more, it falls to nobody.
#[test]
fn a_folder_that_came_later_by_another_name_falls_to_nobody() {
    let mut cases = Cases::default();
    for (what, name, stands) in [
        ("its own path", "w/a/wt", None),
        ("through a link above it", "w/x/wt", Some(("w/x", "w/a"))),
        ("in another case", "w/a/WT", Some(("w/a/WT", "w/a/wt"))),
        (
            "with a sign that the system leaves out",
            "w/a/wt.",
            Some(("w/a/wt.", "w/a/wt")),
        ),
    ] {
        let mut world = two(&reads(&["pay"]));
        world.holds(
            "w/b",
            &format!("{}[[workspace]]\npath = \"{name}\"\n", says(3, "shop")),
        );
        if let Some((name, at)) = stands {
            world.link(name, at);
        }
        let steps: [Step<'_>; 2] = [&|world| world.mkdir("w/a/wt"), &put("w/b", 3, "shop")];
        cases.play(what, &world, ("w/a/wt", 2), &steps, End::Asks);
    }
    // It lies in no repository while nothing stands there, so one that comes there and goes moves nothing.
    let mut world = two(&reads(&[]));
    let names = format!("{}[[workspace]]\npath = \"w/x\"\n", says(3, "shop"));
    world.holds("w/b", &names);
    let comes = |world: &mut World| {
        put("w/x", 7, "vault")(world);
        world.git("w/x", Some(DotGit::Whole));
    };
    let steps: [Step<'_>; 2] = [&comes, &rm("w/x")];
    let name = "a repository of another project comes and goes";
    cases.play(name, &world, ("w/b", 3), &steps, End::Answers);
    cases.all(5);
}

/// Where the daemon cannot know that a folder was one of the project, it sees no move. The page of the
/// inbox says so.
#[test]
fn the_limits_of_what_the_daemon_sees_of_a_move() {
    let mut cases = Cases::default();
    for named in [&[][..], &["pay"]] {
        let mut world = repositories(&reads(named));
        world.worktree("w/a", "w/t");
        let own = kept("w/a", "w/t");
        let away: [(&str, Step<'_>); 2] = [
            ("is gone", &|world| world.git("w/t", None)),
            ("names another repository", &|world| {
                world.git("w/t", Some(DotGit::Names(kept("w/x", "w/t"))));
            }),
        ];
        for (what, away) in away {
            let steps: [Step<'_>; 4] = [
                away,
                &put("w/t", 7, "strict/vault"),
                &put("w/t", 2, "pay"),
                &|world| world.git("w/t", Some(DotGit::Names(own.clone()))),
            ];
            let name = format!("{named:?} the .git of the worktree {what}");
            cases.play(&name, &world, ("w/a", 2), &steps, End::Answers);
        }
    }
    // A worktree that the list does not name goes to a branch that the person was shown, and back. A session
    // gets the same with a worktree of its own of that branch.
    let mut world = repositories(&reads(&[]));
    world.worktree("w/a", "w/t");
    put("w/t", 5, "till")(&mut world);
    world.worktree("w/a", "w/u");
    let steps: [Step<'_>; 2] = [&put("w/u", 5, "till"), &put("w/u", 2, "pay")];
    let name = "a worktree that is on no list and goes from one branch to another";
    cases.play(name, &world, ("w/u", 2), &steps, End::Answers);
    let mut world = repositories(&reads(&[]));
    put("w/a/in", 4, "tool")(&mut world);
    world.worktree("w/a", "w/t");
    let steps: [Step<'_>; 2] = [
        &|world| {
            world.mv("w/t/in", "w/n");
            put("w/n", 4, "strict/tool")(world);
        },
        &|world| {
            world.mv("w/n", "w/t/in");
            put("w/t/in", 4, "tool")(world);
        },
    ];
    cases.play(
        "a folder taken out of a worktree",
        &world,
        ("w/a/in", 4),
        &steps,
        End::Answers,
    );
    // The same at a place that the file of a worktree names. Where the folder that was confirmed leaves it, or
    // the worktree with that file, the project moved.
    let mut world = repositories(&reads(&[]));
    world.worktree("w/a", "w/a/x");
    let names_it = says(5, "till") + "[[workspace]]\npath = \"w/a/in/deep\"\n";
    world.holds("w/a/x", &names_it);
    world.mkdir("w/a/in/deep");
    let deep = ("w/a/in/deep", 5);
    for (what, at, end) in [
        ("a copy at that place", "w/a/x/in/deep", End::Answers),
        ("the folder itself", "w/a/in/deep", End::Lapsed),
    ] {
        let steps: [Step<'_>; 2] = [
            &|world| {
                world.mkdir(at);
                world.mv(at, "w/n");
                put("w/n", 5, "strict/till")(world);
            },
            &|world| {
                world.mv("w/n", at);
                world.holds_none(at);
            },
        ];
        let name = format!("taken from a place that a file names, {what}");
        cases.play(&name, &world, deep, &steps, end);
    }
    let steps: [Step<'_>; 2] = [
        &|world| {
            world.mv("w/a/x", "w/n");
            let names_it =
                names_it.replace("name = \"till\"", "name = \"till\"\nparent = \"strict\"");
            world.holds("w/n", &names_it);
        },
        &|world| {
            world.mv("w/n", "w/a/x");
            world.holds("w/a/x", &names_it);
        },
    ];
    let name = "the worktree with the file that names a place is taken away";
    cases.play(name, &world, deep, &steps, End::Lapsed);
    cases.all(2 * 2 + 1 + 1 + 3);
}

/// How many worlds the drawn test plays, each with a few moves of the person.
const WORLDS: usize = 1_000;

/// The folders of the drawn worlds, with the project that most of them hold.
const FOLDERS: [(&str, u8, &str); 9] = [
    ("w/a", 2, "clients/pay"),
    ("w/a/in", 4, "tool"),
    ("w/b", 3, "shop"),
    ("w/c", 1, "clients"),
    ("w/m", 2, "clients/pay"),
    ("w/t", 2, "clients/pay"),
    ("w/t/in", 4, "tool"),
    ("w/u", 5, "till"),
    ("w/a/wt", 3, "shop"),
];

/// The worktrees among them, each with the repository of which it is one in most worlds.
const WORKTREES: [(&str, &str); 3] = [("w/t", "w/a"), ("w/u", "w/a"), ("w/a/wt", "w/b")];

/// What the drawn files say of a project.
const SAID: [(u8, &str); 9] = [
    (2, "clients/pay"),
    (2, "strict/pay"),
    (2, "pay-2"),
    (6, "clients/pay"),
    (3, "shop"),
    (4, "tool"),
    (5, "till"),
    (1, "clients"),
    (7, "strict/vault"),
];

/// What a drawn world begins with, and what somebody does to it.
#[derive(Clone, Debug)]
enum Act {
    /// The project file in a folder says this.
    Says(usize, usize),
    /// It names this folder too.
    Names(usize, usize, usize),
    /// It does not read.
    Broken(usize),
    /// It is gone.
    None(usize),
    /// The folder is gone.
    Gone(usize),
    /// A folder comes, with no file.
    Bare(usize),
    /// The folder stands in the place of another one.
    Taken(usize, usize),
    /// The folder is a repository of its own.
    Repository(usize),
    /// A new worktree in the place of one.
    Worktree(usize),
    /// The `.git` of a worktree names the folder that this repository keeps of it.
    GitNames(usize, usize),
    /// The repository of a worktree names this folder back.
    NamedBack(usize, usize),
    /// There is no `.git` in the folder.
    NoGit(usize),
    /// The file of the home does not read, or reads again.
    Home(bool),
}

impl Act {
    fn is_done(&self, world: &mut World, own: &str) {
        let at = |n: usize| FOLDERS[n].0;
        let said = |n: usize| says(SAID[n].0, SAID[n].1);
        match *self {
            Self::Says(n, what) => world.holds(at(n), &said(what)),
            Self::Names(n, what, other) => {
                let names = format!("[[workspace]]\npath = \"{}\"\n", at(other));
                world.holds(at(n), &(said(what) + &names));
            }
            Self::Broken(n) => world.holds(at(n), "id = "),
            Self::None(n) => world.holds_none(at(n)),
            Self::Gone(n) => world.rm(at(n)),
            Self::Bare(n) => world.mkdir(at(n)),
            Self::Taken(n, other) => {
                if !Path::new(at(other)).starts_with(at(n))
                    && !Path::new(at(n)).starts_with(at(other))
                {
                    world.rm(at(other));
                    world.mv(at(n), at(other));
                }
            }
            Self::Repository(n) => {
                world.mkdir(at(n));
                world.git(at(n), Some(DotGit::Whole));
            }
            Self::Worktree(n) => {
                let (at, of) = WORKTREES[n];
                world.rm(at);
                world.git(of, Some(DotGit::Whole));
                world.worktree(of, at);
            }
            Self::GitNames(n, of) => {
                let (at, _) = WORKTREES[n];
                world.git(at, Some(DotGit::Names(kept(FOLDERS[of].0, at))));
            }
            Self::NamedBack(n, other) => {
                let (worktree, of) = WORKTREES[n];
                world.names_back(&kept(of, worktree), at(other));
            }
            Self::NoGit(n) => world.git(at(n), None),
            Self::Home(true) => world.own(own),
            Self::Home(false) => world.own("[[rule"),
        }
    }
}

fn act() -> impl Strategy<Value = Act> {
    let folder = || 0..FOLDERS.len();
    let said = || 0..SAID.len();
    let worktree = || 0..WORKTREES.len();
    prop_oneof![
        3 => (folder(), said()).prop_map(|(n, what)| Act::Says(n, what)),
        1 => (folder(), said(), folder()).prop_map(|(n, what, other)| Act::Names(n, what, other)),
        1 => folder().prop_map(Act::Broken),
        2 => folder().prop_map(Act::None),
        2 => folder().prop_map(Act::Gone),
        1 => folder().prop_map(Act::Bare),
        2 => (folder(), folder()).prop_map(|(n, other)| Act::Taken(n, other)),
        1 => folder().prop_map(Act::Repository),
        3 => worktree().prop_map(Act::Worktree),
        1 => (worktree(), folder()).prop_map(|(n, of)| Act::GitNames(n, of)),
        1 => (worktree(), folder()).prop_map(|(n, other)| Act::NamedBack(n, other)),
        1 => folder().prop_map(Act::NoGit),
        1 => any::<bool>().prop_map(Act::Home),
    ]
}

/// What the person does to the project of a folder.
#[derive(Clone, Copy, Debug)]
enum Moves {
    /// They write this into its project file.
    In(usize),
    /// They take the folder elsewhere, and give the project another name there.
    Away,
}

/// One world, with what happens in it until the person confirms again.
#[derive(Clone, Debug)]
struct Played {
    /// The project that each folder holds, or `None` for no folder.
    folders: Vec<Option<usize>>,
    own: String,
    repositories: Vec<usize>,
    worktrees: Vec<usize>,
    kept_above: bool,
    before: Vec<Act>,
    moved: (usize, Moves),
    after: Vec<Act>,
    /// Whether the daemon starts anew before each look.
    starts: Vec<bool>,
}

fn played() -> impl Strategy<Value = Played> {
    let folders: Vec<_> = (0..FOLDERS.len())
        .map(|n| {
            let usual = SAID
                .iter()
                .position(|said| *said == (FOLDERS[n].1, FOLDERS[n].2));
            prop_oneof![
                12 => Just(usual),
                1 => (0..SAID.len()).prop_map(Some),
                5 => Just(None),
            ]
        })
        .collect();
    let named = select(vec![
        &[][..],
        &[],
        &["clients"],
        &["clients/pay"],
        &["shop"],
        &["tool"],
        &["till", "shop"],
    ]);
    let moved = prop_oneof![
        5 => (0..SAID.len()).prop_map(Moves::In),
        2 => Just(Moves::Away),
    ];
    let some = |many| proptest::collection::vec(act(), 0..many);
    (
        (folders, named, any::<bool>()),
        (
            subsequence(vec![0, 2, 4], 0..=3),
            subsequence(vec![0, 1, 2], 0..=3),
        ),
        (some(3), (0..FOLDERS.len(), moved), some(4)),
        proptest::collection::vec(any::<bool>(), 12),
    )
        .prop_map(
            |((folders, named, kept_above), (repositories, worktrees), acts, starts)| {
                let (before, moved, after) = acts;
                Played {
                    folders,
                    own: reads(named),
                    repositories,
                    worktrees,
                    kept_above,
                    before,
                    moved,
                    after,
                    starts,
                }
            },
        )
}

impl Played {
    fn world(&self) -> World {
        let mut world = World::of(&self.own);
        world.keeps(9, "strict", ASKS);
        if self.kept_above {
            world.keeps(1, "clients", "");
        }
        let holds = |world: &mut World, n: usize| {
            if let Some(what) = self.folders[n] {
                world.holds(FOLDERS[n].0, &says(SAID[what].0, SAID[what].1));
            }
        };
        (0..FOLDERS.len()).for_each(|n| holds(&mut world, n));
        for n in &self.repositories {
            world.mkdir(FOLDERS[*n].0);
            world.git(FOLDERS[*n].0, Some(DotGit::Whole));
        }
        // A worktree stands on a branch with the files of its repository, or on one with its own.
        for n in &self.worktrees {
            Act::Worktree(*n).is_done(&mut world, &self.own);
            let at = FOLDERS.iter().position(|(at, ..)| *at == WORKTREES[*n].0);
            holds(&mut world, at.expect("a folder"));
        }
        world
    }
}

/// The repository of a folder and its place there, where that is one of the two with worktrees.
fn place(at: &str) -> Option<(&'static str, PathBuf)> {
    let own = ["w/a", "w/b"].map(|of| (of, of));
    let mut tops = WORKTREES.into_iter().chain(own);
    tops.find_map(|(top, of)| Some((of, Path::new(at).strip_prefix(top).ok()?.to_owned())))
}

/// What the person moved is answered by no rule until they confirm again, whatever was done before and
/// whatever is done after. What the test knows of a move is what it did itself: what the file of the folder
/// said when the list was confirmed, and what the person made of it.
#[test]
fn no_rule_answers_in_what_the_person_moved_until_they_confirm_again() {
    let mut runner = TestRunner::new(config());
    let drawn = played();
    // The moves in place and away, those in a worktree that was not shown itself, and those of a project
    // in which the rule answered.
    let (mut in_place, mut away, mut beside, mut answered) = (0, 0, 0, 0);
    for _ in 0..WORLDS {
        let played = drawn.new_tree(&mut runner).expect("a world").current();
        let (folder, moves) = played.moved;
        let (at, ..) = FOLDERS[folder];
        let confirmed = played.world();
        let Some(was) = confirmed.says(at).and_then(said) else {
            continue;
        };
        let files = Files::of(confirmed.clone());
        if !files.unread().is_empty() {
            continue;
        }
        let mut daemon = Daemon::confirmed(&files);
        let mut starts = played.starts.iter();
        let mut look = |world: &World| {
            if starts.next() == Some(&true) {
                daemon.starts();
            }
            let files = Files::of(world.clone());
            let rules = daemon.look(&files);
            // The project and every one under it, asked for in each folder.
            let mut asks = FOLDERS.iter().flat_map(|(at, ..)| {
                let taken = SAID.iter().filter(|one| is_at_or_under(one.1, was.1));
                let of_it = taken.chain([&was]).map(|(id, _)| project(*id));
                of_it.map(move |run| (*at, run))
            });
            asks.find(|(at, run)| files.answers(&rules, Path::new(at), *run)[2].is_some())
        };
        let mut world = confirmed.clone();
        let before = look(&world).is_some();
        for act in &played.before {
            act.is_done(&mut world, &played.own);
            look(&world);
        }
        // A folder that the person was not shown is known by its own `.git` alone.
        let mut shown = files.list.projects.iter().flat_map(|one| &one.folders);
        let is_shown = shown.any(|one| Path::new(&one.folder) == Path::new(at));
        let mut tops = WORKTREES
            .iter()
            .filter(|(top, _)| Path::new(at).starts_with(top));
        let top = tops.find(|(top, of)| world.names(top) == Some(&kept(of, top)));
        match moves {
            _ if !is_shown && top.is_none() => continue,
            Moves::In(what) => {
                // What it said, or what another branch says at this place, as the person was shown it.
                let is_at_this_place = |(other, ..): &&(&str, u8, &str)| place(other) == place(at);
                let mut branches = FOLDERS.iter().filter(is_at_this_place);
                let of_a_branch = branches.any(|(other, ..)| {
                    !is_shown && confirmed.says(other).and_then(said) == Some(SAID[what])
                });
                if SAID[what] == was || of_a_branch {
                    continue;
                }
                world.holds(at, &says(SAID[what].0, SAID[what].1));
                in_place += 1;
            }
            Moves::Away => {
                // One that is taken out of a worktree lies in no checkout then.
                let is_whole = is_shown || top.is_some_and(|(top, _)| *top == at);
                if !is_whole || world.says(at).is_none() {
                    continue;
                }
                world.mv(at, "w/n");
                world.holds("w/n", &says(was.0, "elsewhere"));
                away += 1;
            }
        }
        answered += usize::from(before);
        beside += usize::from(!is_shown);
        // Hive looks at the move, a session puts everything back, more is done, and all is put back again.
        let moved = world.clone();
        let mut steps: Vec<Option<&Act>> = played.after.iter().map(Some).collect();
        steps.push(None);
        assert_eq!(
            look(&world),
            None,
            "a rule answers in what the person just moved\n{played:#?}"
        );
        world = confirmed.clone();
        for (n, step) in steps.into_iter().enumerate() {
            let answers = look(&world);
            assert_eq!(
                answers, None,
                "a session put back what the person had moved, and a rule answers there after {n} steps more\n{played:#?}\nmoved: {moved:#?}\nnow: {world:#?}"
            );
            match step {
                Some(act) => act.is_done(&mut world, &played.own),
                None => world = confirmed.clone(),
            }
        }
        assert_eq!(
            look(&world),
            None,
            "all is as it was confirmed\n{played:#?}"
        );
    }
    println!("MOVED {in_place} in place, {away} away, {beside} beside, {answered} answered");
    let met = [in_place, away, beside, answered];
    assert!(
        met.iter().all(|many| *many >= WORLDS / 40),
        "the worlds are too poor to show anything: {met:?}"
    );
}

/// The one of the drawn projects whose file this is.
fn said(text: &str) -> Option<(u8, &'static str)> {
    let mut all = SAID.into_iter();
    all.find(|(id, path)| text == says(*id, path))
}

fn is_at_or_under(path: &str, above: &str) -> bool {
    let below = path.strip_prefix(above);
    below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
}
