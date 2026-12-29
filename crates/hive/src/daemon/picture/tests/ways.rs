//! What is asked of the disk where links lie on the way, and what is known where it answers in part. The played disk notes
//! each question that goes out with a link on its path, and each [`Case`] holds in its end that there was none.

use hive_registry::file::MARKS;

use super::*;

/// Where a link leads: to another machine, and to another folder of this one.
const CEDAR: &str = "/net/cedar/work";
const HERE: &str = "/srv/work";

/// Each kind of question about `at`. The compiler takes no new kind before it has its place here.
pub(super) fn each_about(at: &Path) -> Vec<Question> {
    let next = |question: Option<&Question>| {
        let (path, folder) = (at.to_owned(), named(at));
        Some(match question {
            None => Question::Items(path),
            Some(Question::Items(_)) => Question::Entries(path),
            Some(Question::Entries(_)) => Question::Stamp(path),
            Some(Question::Stamp(_)) => Question::Read(path),
            Some(Question::Read(_)) => Question::ReadHere(path),
            Some(Question::ReadHere(_)) => Question::Canonical(path),
            Some(Question::Canonical(_)) => Question::Standing(path),
            Some(Question::Standing(_)) => Question::Resolve(folder),
            Some(Question::Resolve(_)) => Question::Named(folder, named(Path::new("/work/files"))),
            Some(Question::Named(..)) => Question::Stands(folder.as_str().to_owned()),
            // That of a session is asked for as no other is (`reported`), and a search asks as whoever makes it.
            Some(Question::Stands(_) | Question::Reported(_) | Question::Search(_)) => return None,
        })
    };
    std::iter::successors(next(None), |last| next(Some(last))).collect()
}

/// Puts a link to `to` in the place of `link`, with each of `files` below it, which lie there from now on.
fn turns_into_a_link(disk: &Played, link: &str, to: &str, files: &[&str]) {
    for below in files.iter().filter_map(|file| file.strip_prefix(link)) {
        disk.files.write(Path::new(&format!("{to}{below}")), b"1");
    }
    lock(&disk.links).push((link.into(), to.into()));
}

/// What a reading of its own says of one question to the disk of `person`.
fn answers(disk: &Arc<Played>, person: Person, question: Question) -> asked::Outcome {
    let world = World::new(
        Arc::clone(disk) as _,
        Arc::clone(disk) as _,
        person,
        stands_still(),
    );
    let count = AtomicU64::new(0);
    let own = asked::Own::new(System::MacOs, question.path(), world.by(&question));
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    let _ = reading.answer(question);
    let brought = reading.ends().brought.pop();
    brought.expect("one was asked").outcome
}

/// A clock that nobody moves.
pub(super) fn stands_still() -> Arc<dyn Clock> {
    let at = "2026-03-01T09:00:00.000Z".parse().expect("a time");
    Arc::new(SimulatedClock::new(at))
}

fn person() -> Person {
    Person {
        homes: vec!["/Users/dev/.hive".into(), "/Users/dev/.claude".into()],
        whose: Whose::of(Some("/Users/dev".into())),
    }
}

/// Whose a link is, and from whom the path came, says who is asked. Each row has the marks of repositories, the link, where
/// it leads, and whether it is followed for a folder that somebody was given, for a path in a checkout, and for one that a
/// file names.
#[test]
fn whose_a_link_is_says_who_is_asked() {
    type Row<'a> = (&'a [&'a str], &'a str, &'a str, [bool; 3]);
    let rows: [Row<'_>; 6] = [
        (&[], "/work/all", CEDAR, [true, true, false]),
        (&["/work/all"], "/work/all/shop", CEDAR, [false; 3]),
        (&["/work/all"], "/work/all/shop", HERE, [true, false, true]),
        // What lies in a home is the person's, and a checkout that somebody put below it is not.
        (
            &["/Users/dev/.hive"],
            "/Users/dev/.hive/kept",
            CEDAR,
            [true, true, false],
        ),
        (
            &["/Users/dev/.hive/shop"],
            "/Users/dev/.hive/shop/part",
            CEDAR,
            [false; 3],
        ),
        (
            &["/Users/dev/.hive/shop"],
            "/Users/dev/.hive/shop/part",
            HERE,
            [true, false, true],
        ),
    ];
    for (marks, link, to, [given, in_a_checkout, named_by_a_file]) in rows {
        let below = format!("{link}/deep/a.md");
        for question in each_about(Path::new(&below)) {
            let disk = Arc::new(Played::default());
            for mark in marks {
                disk.files.write(&Path::new(mark).join(".git/HEAD"), b"");
            }
            disk.files.write(Path::new(&below), b"1");
            turns_into_a_link(&disk, link, to, &[&below]);
            let is_followed = match question {
                Question::Resolve(_) | Question::Canonical(_) => given,
                Question::Named(..) | Question::Stands(_) => named_by_a_file,
                Question::Items(_)
                | Question::Entries(_)
                | Question::Stamp(_)
                | Question::Standing(_)
                | Question::Read(_)
                | Question::ReadHere(_) => in_a_checkout,
                Question::Reported(_) | Question::Search(_) => true,
            };
            let of_it = format!("{question:?}, {link} leads to {to}, marks {marks:?}: {WORLD}");
            let outcome = answers(&disk, person(), question);
            assert!(outcome.is_ok(), "{outcome:?}, {of_it}");
            assert_eq!(disk.count(to) > 0, is_followed, "{outcome:?}, {of_it}");
            assert!(lock(&disk.followed).is_empty(), "{of_it}");
        }
    }
}

/// The folder of a session is a link that a repository holds. On the machine where it stands it is followed, to where the
/// session works. A pull has it lead to another machine then, and that one is not asked: no folder is there.
#[test]
fn the_folder_of_a_session_behind_a_link_of_a_repository() {
    let (link, files) = ("/work/shop/web", ["/work/shop/web/a.md"]);
    for (to, lies) in [(HERE, Some(HERE)), (CEDAR, None)] {
        let case = Case::with(["/work/shop"]);
        case.disk
            .files
            .write(Path::new("/work/shop/.git/HEAD"), b"");
        turns_into_a_link(&case.disk, link, to, &files);
        case.picture.look(Path::new(link), WITHIN);
        case.is_at_rest();
        let given = case.picture.placed(&named(Path::new(link))).expect(RULES);
        let at = given.given.resolved.map(|at| at.as_str().to_owned());
        assert_eq!(at.as_deref(), lies, "{WORLD}");
        assert_eq!(case.disk.count(to) > 0, to == HERE, "{WORLD}");
    }
}

/// What stands at a path is said of the link there and not of what it leads to, whosever it is and wherever it leads.
#[test]
fn what_stands_at_a_link_is_the_link() {
    for link in ["/work/all", "/work/shop/web"] {
        for to in [CEDAR, HERE] {
            let disk = pulled(&[(link, to)]);
            for file in [CEDAR, HERE].map(|folder| Path::new(folder).join("a")) {
                disk.files.write(&file, b"");
            }
            let standing = answers(&disk, person(), Question::Standing(link.into()));
            let is_told = Ok(Answer::Standing(Standing::Link(to.into())));
            assert_eq!(standing, is_told, "{link}: {WORLD}");
            let stands = answers(&disk, person(), Question::Stands(link.into()));
            let is_told = Ok(Answer::Stands(Stands::Link(to.into())));
            assert_eq!(stands, is_told, "{link}: {WORLD}");
        }
    }
}

/// A path that ends in no name is walked to its end, as the system reads a `..` after the link before it.
#[test]
fn a_path_that_ends_in_no_name_has_no_link_left() {
    for path in ["/work/all/..", "/work/all/shop/..", "/work/all/../all/."] {
        for question in each_about(Path::new(path)) {
            let disk = Arc::new(Played::default());
            let file = "/work/all/shop/a.md";
            turns_into_a_link(&disk, "/work/all", HERE, &[file]);
            disk.files.write(Path::new("/work/files/a"), b"");
            let outcome = answers(&disk, person(), question.clone());
            assert!(
                outcome.is_ok(),
                "{path}, {question:?}, {outcome:?}: {WORLD}"
            );
            assert!(lock(&disk.followed).is_empty(), "{question:?}: {WORLD}");
        }
    }
}

/// One question alone gives up, whichever it is, as where a connection to a share is made anew. It is asked once more, and
/// what is known is what the disk says.
#[test]
fn a_question_that_gives_up_once_is_asked_again() {
    let both = ["/work/all/shop/deep", "/work/all/shop/deep/a.md"];
    for question in both.iter().flat_map(|at| each_about(Path::new(at))) {
        let played = |left: usize| {
            let disk = Arc::new(Played::default());
            let files = ["/work/all/shop/deep/a.md", "/work/all/shop/.git/HEAD"];
            turns_into_a_link(&disk, "/work/all", HERE, &files);
            for file in files {
                disk.files.write(Path::new(file), b"1");
            }
            disk.files.write(Path::new("/work/files/a"), b"");
            disk.turns("/", Some(Does::Blinks));
            disk.left.store(left, Ordering::SeqCst);
            let outcome = answers(&disk, person(), question.clone());
            (outcome, disk.count("/"))
        };
        let (whole, asked) = played(0);
        assert!(whole.is_ok() && asked > 3, "the premise: {whole:?}");
        if let Ok(Answer::Resolution(given)) = &whole {
            let is_the_folder = question.path() == Path::new(both[0]);
            assert_eq!(given.checkout.is_some(), is_the_folder, "the premise");
        }
        for left in 1..=asked {
            let (given, _) = played(left);
            assert_eq!(
                given, whole,
                "{question:?}, the {left}. of {asked}: {WORLD}"
            );
        }
    }
}

/// A share goes in the middle of a reading, after any number of its questions, and the system says "not found" of what was
/// there a moment ago. What is known is what the disk said while the share was there, or nobody knows: it is never that
/// nothing is there.
#[test]
fn what_goes_in_the_middle_of_a_reading_is_not_gone() {
    for at in ["/share/shop/deep", "/share/shop/deep/a.md"] {
        for question in each_about(Path::new(at)) {
            let played = |left: usize| {
                let disk = Arc::new(Played::default());
                for file in [
                    "/share/shop/deep/a.md",
                    "/share/shop/.git/HEAD",
                    "/work/files/a",
                ] {
                    disk.files.write(Path::new(file), b"1");
                }
                disk.turns("/share/shop", Some(Does::Goes(io::ErrorKind::NotFound)));
                disk.turns("/share", Some(Does::Goes(io::ErrorKind::HostUnreachable)));
                disk.left.store(left, Ordering::SeqCst);
                let outcome = answers(&disk, person(), question.clone());
                (outcome, disk.count("/share"))
            };
            let (whole, asked) = played(usize::MAX);
            assert!(whole.is_ok(), "the premise: {whole:?}");
            for left in 0..asked {
                let (given, _) = played(left);
                assert!(
                    given.is_err() || given == whole,
                    "{question:?}, gone after {left} of {asked}: {given:?}: {WORLD}"
                );
            }
        }
    }
}

/// A volume goes in the middle of the search for a checkout, and its mount point with it. The folder was there a moment ago,
/// and no repository is met any more. That is no word on whether one holds the folder.
#[test]
fn a_volume_that_goes_in_the_search_says_nothing_of_a_checkout() {
    let asked = Question::Resolve(named(Path::new("/share/shop/deep")));
    let played = |left: usize| {
        let disk = pulled(&[]);
        for file in ["/share/shop/deep/a.md", "/share/shop/.git/HEAD"] {
            disk.files.write(Path::new(file), b"1");
        }
        disk.turns("/share", Some(Does::Goes(io::ErrorKind::NotFound)));
        disk.left.store(left, Ordering::SeqCst);
        let outcome = answers(&disk, person(), asked.clone());
        (outcome, disk.count("/share"))
    };
    let (whole, asked) = played(usize::MAX);
    assert!(whole.is_ok(), "the premise: {whole:?}");
    for left in 0..asked {
        let (given, _) = played(left);
        let gone = Ok(Answer::Resolution(Resolution::default()));
        let is_right = given.is_err() || given == whole || given == gone;
        assert!(is_right, "gone after {left} of {asked}: {given:?}: {WORLD}");
    }
}

/// The repository of a worktree goes in the middle of the reading, after any number of questions to it. Nobody knows of a
/// checkout then, and nobody says that there is none, whether the worktree names it by a file or by a link.
#[test]
fn a_worktree_whose_repository_goes_in_the_middle_has_not_lost_it() {
    let (kept, tree) = ("/srv/kept/.git", "/work/till");
    for is_a_link in [false, true] {
        let folder = named(Path::new(tree));
        for asked in [
            Question::Resolve(folder.clone()),
            Question::Named(folder, named(Path::new("/work/files"))),
        ] {
            let played = |left: usize| {
                let disk = pulled(&[]);
                disk.files.write(&Path::new(kept).join("HEAD"), b"");
                if is_a_link {
                    disk.files.write(Path::new("/work/till/a"), b"");
                    lock(&disk.links).push(("/work/till/.git".into(), kept.into()));
                } else {
                    let says = format!("gitdir: {kept}\n");
                    disk.files
                        .write(Path::new("/work/till/.git"), says.as_bytes());
                }
                disk.turns("/srv/kept", Some(Does::Goes(io::ErrorKind::TimedOut)));
                disk.left.store(left, Ordering::SeqCst);
                let world = World::new(
                    disk.clone(),
                    Arc::new(OfGit(disk.clone())),
                    person(),
                    stands_still(),
                );
                let count = AtomicU64::new(0);
                let own = asked::Own::new(System::MacOs, asked.path(), world.by(&asked));
                let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
                let _ = reading.answer(asked.clone());
                let brought = reading.ends().brought.pop();
                (
                    brought.expect("one was asked").outcome,
                    disk.count("/srv/kept"),
                )
            };
            let (whole, most) = played(usize::MAX);
            let of_it = format!("{asked:?}, {is_a_link}, {whole:?}: {WORLD}");
            let has_one =
                matches!(&whole, Ok(Answer::Resolution(given)) if given.checkout.is_some());
            assert!(has_one && most > 2, "the premise: {of_it}");
            for left in 0..most {
                let (given, _) = played(left);
                assert!(
                    given.is_err() || given == whole,
                    "gone after {left}, {given:?}: {of_it}"
                );
            }
        }
    }
}

/// The ingest that finds the checkout of a worktree of a played disk, whose `.git` is a file or a link.
struct OfGit(Arc<Played>);

impl Resolve for OfGit {
    fn system(&self) -> System {
        System::MacOs
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let git = Path::new(folder.as_str()).join(".git");
        let named = match self.0.standing(&git) {
            Ok(Standing::Link(to)) => Some(to),
            Ok(Standing::File(_)) => {
                let says = self.0.read_here(&git).expect("a file");
                let says = String::from_utf8(says).expect("a text");
                says.trim_end().strip_prefix("gitdir: ").map(PathBuf::from)
            }
            _ => None,
        };
        let common = named.filter(|named| self.0.canonical(named).is_ok());
        Resolution {
            resolved: Some(folder.clone()),
            checkout: common.is_some().then(|| folder.clone()),
            ..Resolution::default()
        }
    }

    fn stands(&self, path: &str) -> Stands {
        self.0.stands(path)
    }
}

/// A volume that is mounted in a repository goes in the middle of the search, and leaves an empty folder. The search meets the
/// repository around it then, which never held what lay on the volume.
#[test]
fn a_volume_that_goes_in_the_search_leaves_no_other_checkout() {
    let asked = Question::Resolve(named(Path::new("/work/shop/kept/deep")));
    let played = |left: usize| {
        let disk = pulled(&[]);
        for file in ["/work/shop/kept/deep/a", "/work/shop/kept/.git/HEAD"] {
            disk.files.write(Path::new(file), b"1");
        }
        for below in ["/work/shop/kept/deep", "/work/shop/kept/.git"] {
            disk.turns(below, Some(Does::Goes(io::ErrorKind::NotFound)));
        }
        disk.left.store(left, Ordering::SeqCst);
        let outcome = answers(&disk, person(), asked.clone());
        (outcome, disk.count("/work/shop/kept"))
    };
    let (whole, most) = played(usize::MAX);
    assert!(whole.is_ok(), "the premise: {whole:?}");
    let gone = Ok(Answer::Resolution(Resolution::default()));
    for left in 0..most {
        let (given, _) = played(left);
        let is_right = given.is_err() || given == whole || given == gone;
        assert!(is_right, "gone after {left} of {most}: {given:?}: {WORLD}");
    }
}

/// A pull puts a link in the place of a folder while its checkout is searched for. What was found may be a part of before and a part
/// of after, so nobody knows it.
#[test]
fn a_checkout_that_was_found_counts_where_the_way_ends_there_still() {
    let (web, all) = ("/work/shop/web", "/work/shop/all");
    for (to, is_known) in [(None, true), (Some(all), false)] {
        let disk = pulled(&[]);
        for folder in [web, all] {
            disk.files.write(&Path::new(folder).join("a"), b"");
        }
        let places = Arc::new(Pulls(disk.clone(), to));
        let world = World::new(disk.clone(), places, person(), stands_still());
        let asked = Question::Resolve(named(Path::new(web)));
        let given = world::Steps::new(&world).answers(&asked, &world.by(&asked));
        assert_eq!(given.is_ok(), is_known, "{to:?}, {given:?}: {WORLD}");
    }
}

/// The ingest of a played disk, with a pull behind each search that has the folder lead there.
struct Pulls(Arc<Played>, Option<&'static str>);

impl Resolve for Pulls {
    fn system(&self) -> System {
        self.0.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let given = self.0.resolve(folder);
        let link = self.1.map(|to| (folder.as_str().into(), to.into()));
        lock(&self.0.links).extend(link);
        given
    }

    fn stands(&self, path: &str) -> Stands {
        self.0.stands(path)
    }
}

/// A drive goes when a link on it was read, and no mark of a repository is found there any more. That is no word on whose the
/// link is, so it is not followed to another machine. A volume that was mounted there leaves an empty folder, which is none
/// either.
#[test]
fn a_link_is_nobodys_where_it_goes_before_the_marks_are_asked_for() {
    let (drive, volume) = (["/work/shop"; 2], ["/work/shop/web", "/work/shop/.git"]);
    for (gone, asked) in [drive, volume].into_iter().flat_map(|gone| {
        let each = each_about(Path::new("/work/shop/web/a")).into_iter();
        each.map(move |asked| (gone, asked))
    }) {
        let played = |left: usize| {
            let disk = pulled(&[("/work/shop/web", CEDAR)]);
            disk.files.write(&Path::new(CEDAR).join("a"), b"");
            for at in gone {
                disk.turns(at, Some(Does::Goes(io::ErrorKind::NotFound)));
            }
            disk.left.store(left, Ordering::SeqCst);
            let outcome = answers(&disk, person(), asked.clone());
            let of_it = format!("{asked:?}, {gone:?} after {left}, {outcome:?}: {WORLD}");
            assert_eq!(disk.count(CEDAR), 0, "{of_it}");
            usize::MAX - disk.left.load(Ordering::SeqCst)
        };
        let most = played(usize::MAX);
        assert!(most > 0, "the premise: {asked:?}");
        for left in 0..most {
            played(left);
        }
    }
}

/// The way leads over a volume and back to the folder in which that is mounted. The volume goes in the middle and leaves that
/// folder, in which nothing is any more. The first link leads nowhere then, so nobody knows what lies there.
#[test]
fn nothing_is_known_to_be_gone_where_a_link_before_it_leads_nowhere() {
    for asked in each_about(Path::new("/work/files/far/up/code")) {
        let played = |left: usize| {
            let (far, up) = ("/work/files/far", "/srv/kept/a/up");
            let disk = pulled(&[(far, "/srv/kept/a"), (up, "/srv/kept")]);
            for file in ["/srv/kept/a/x", "/srv/kept/code"] {
                disk.files.write(Path::new(file), b"");
            }
            for below in ["/srv/kept/a", "/srv/kept/code"] {
                disk.turns(below, Some(Does::Goes(io::ErrorKind::NotFound)));
            }
            disk.left.store(left, Ordering::SeqCst);
            let outcome = answers(&disk, person(), asked.clone());
            (outcome, usize::MAX - disk.left.load(Ordering::SeqCst))
        };
        let (whole, most) = played(usize::MAX);
        assert!(whole.is_ok() && most > 2, "the premise: {whole:?}");
        for left in 0..most {
            let (given, _) = played(left);
            let is_right = given.is_err() || given == whole;
            assert!(is_right, "{asked:?}, gone after {left}, {given:?}: {WORLD}");
        }
    }
}

/// The folder of the person is a link to the repository that they keep. What holds that link goes while it is walked to, and
/// that is no word on whose the repository is.
#[test]
fn a_repository_is_nobodys_where_the_folder_of_the_person_goes() {
    for asked in each_about(Path::new("/work/all/web/a")) {
        let played = |left: usize| {
            let disk = pulled(&[("/Users/dev", "/work/all"), ("/work/all/web", HERE)]);
            for file in ["/work/all/.git/HEAD", "/srv/work/a"] {
                disk.files.write(Path::new(file), b"");
            }
            disk.turns("/Users", Some(Does::Goes(io::ErrorKind::NotFound)));
            disk.left.store(left, Ordering::SeqCst);
            let person = Person {
                homes: Vec::new(),
                whose: Whose::of(Some("/Users/dev".into())),
            };
            let outcome = answers(&disk, person, asked.clone());
            (outcome, usize::MAX - disk.left.load(Ordering::SeqCst))
        };
        let (whole, most) = played(usize::MAX);
        assert!(whole.is_ok(), "the premise: {whole:?}");
        // Where it is not there from the first question on, nobody is known to keep one.
        for left in 1..most {
            let (given, _) = played(left);
            let is_right = given.is_err() || given == whole;
            assert!(is_right, "{asked:?}, gone after {left}, {given:?}: {WORLD}");
        }
    }
}

/// A folder is listed, and its drive goes before the links in it are followed. That nothing is behind them then is no word on
/// what they are.
#[test]
fn a_link_in_a_folder_is_not_lost_with_its_drive() {
    let roles = "/Volumes/Kept/roles";
    let asked = Question::Items(roles.into());
    let played = |left: usize| {
        let disk = pulled(&[("/Volumes/Kept/roles/one", "/Volumes/Kept/all")]);
        for file in [
            "/Volumes/Kept/all/a",
            "/Volumes/Kept/roles/one",
            "/Volumes/a",
        ] {
            disk.files.write(Path::new(file), b"");
        }
        disk.turns("/Volumes/Kept", Some(Does::Goes(io::ErrorKind::NotFound)));
        disk.left.store(left, Ordering::SeqCst);
        let world = World::new(
            Arc::new(HoldsALink(disk.clone())),
            disk.clone(),
            person(),
            stands_still(),
        );
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, asked.path(), world.by(&asked));
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        let _ = reading.answer(asked.clone());
        let brought = reading.ends().brought.pop();
        (
            brought.expect("one was asked").outcome,
            disk.count("/Volumes/Kept"),
        )
    };
    let (whole, most) = played(usize::MAX);
    let is_a_folder = matches!(&whole, Ok(Answer::Items(items)) if items[0].folder);
    assert!(is_a_folder, "the premise: {whole:?}");
    for left in 0..most {
        let (given, _) = played(left);
        let is_right = given.is_err() || given == whole || given == Ok(Answer::Items(Vec::new()));
        assert!(is_right, "gone after {left} of {most}, {given:?}: {WORLD}");
    }
}

/// A reading asks for each folder on the way to its place once, however many questions it has below it.
#[test]
fn a_walk_is_remembered_for_one_reading() {
    let disk = Arc::new(Played::default());
    let files: Vec<PathBuf> = (0..30)
        .map(|n| format!("/work/all/shop/.hive/roles/{n}.md").into())
        .collect();
    for file in &files {
        disk.files.write(file, b"1");
    }
    let world = World::new(disk.clone(), disk.clone(), person(), stands_still());
    let count = AtomicU64::new(0);
    let own = asked::Own::new(System::MacOs, Path::new("/work/all/shop"), By::Given);
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    assert_eq!(reading.begins(&By::Given), Ok(()), "{WORLD}");
    for file in &files {
        let given = reading.answer(Question::ReadHere(file.clone()));
        assert!(given.is_ok(), "{given:?}: {WORLD}");
    }
    assert!(reading.ends().answers, "{WORLD}");
    let asked = lock(&disk.asked);
    for folder in [
        "/work",
        "/work/all",
        "/work/all/shop",
        "/work/all/shop/.hive/roles",
    ] {
        let times = asked.iter().filter(|one| *one == Path::new(folder)).count();
        assert_eq!(times, 1, "{folder}: {WORLD}");
    }
}

/// Places of Windows that find this folder for each.
#[cfg(windows)]
struct Leads(&'static str);
#[cfg(windows)]
impl Resolve for Leads {
    fn system(&self) -> System {
        System::Windows
    }

    fn resolve(&self, _: &Folder) -> Resolution {
        Resolution {
            resolved: Folder::new(self.0).ok(),
            ..Resolution::default()
        }
    }
}

/// What a file names resolves to a folder with a name that Windows reads in two ways. Another program could open the other
/// one by it, so there is none.
#[cfg(windows)]
#[test]
fn a_folder_that_a_file_names_has_one_name() {
    let folder = |text: &str| Folder::new(text).expect("a folder");
    let asked = Question::Named(folder(r"C:\work\shop"), folder(r"C:\work"));
    for (to, is_one) in [(r"C:\work\till", true), (r"C:\work\aux", false)] {
        let world = World::new(
            Arc::new(Says(|_: &Path| Ok(()))),
            Arc::new(Leads(to)),
            person(),
            stands_still(),
        );
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::Windows, asked.path(), world.by(&asked));
        let given =
            asked::Reading::new(&world, &count, (&own, None), &|_| true).answer(asked.clone());
        let Ok(Answer::Resolution(given)) = given else {
            panic!("{to}, {given:?}: {WORLD}");
        };
        assert_eq!(given.resolved.is_some(), is_one, "{to}: {WORLD}");
    }
}

/// The person's own folder is a link of theirs, and is kept as a repository where it lies. A link in it is the person's all
/// the same, and one that lies in a repository below it is not.
#[test]
fn the_folder_of_the_person_is_theirs_behind_a_link_too() {
    let kept = "/Volumes/Kept/dev";
    for (link, is_followed) in [("src", true), ("shop/src", false)] {
        let disk = Arc::new(Played::default());
        let lies = format!("{kept}/{link}");
        disk.files.write(Path::new("/Users/beside"), b"");
        turns_into_a_link(&disk, "/Users/dev", kept, &[]);
        turns_into_a_link(&disk, &lies, CEDAR, &[&format!("{lies}/a.md")]);
        for repository in ["", "shop/"] {
            let head = format!("{kept}/{repository}.git/HEAD");
            disk.files.write(Path::new(&head), b"");
        }
        let asked = Question::ReadHere(format!("/Users/dev/{link}/a.md").into());
        let outcome = answers(&disk, person(), asked);
        assert!(outcome.is_ok(), "{outcome:?}: {WORLD}");
        assert_eq!(disk.count(CEDAR) > 0, is_followed, "{link}: {WORLD}");
        assert!(lock(&disk.followed).is_empty(), "{link}: {WORLD}");
    }
}

/// Nobody knows whose a repository is while the folder of the person gives no answer. So nobody says that a link in it is
/// not followed, by which its files would be gone.
#[test]
fn a_repository_is_nobodys_while_the_folder_of_the_person_is_silent() {
    let silent = Some(io::ErrorKind::TimedOut);
    for (lies, says, is_known) in [
        ("/Volumes/Kept/dev", None, true),
        ("/Volumes/Kept/dev", silent, false),
        ("/Volumes/Out/dev", None, false),
    ] {
        let disk = Arc::new(Played::default());
        for file in [
            "/Users/beside",
            "/work/all/.git/HEAD",
            "/Volumes/Kept/dev/a",
        ] {
            disk.files.write(Path::new(file), b"");
        }
        turns_into_a_link(&disk, "/Users/dev", lies, &[]);
        let file = "/work/all/shop/a.md";
        turns_into_a_link(&disk, "/work/all/shop", CEDAR, &[file]);
        disk.turns("/Volumes/Kept", says.map(Does::GivesUp));
        let asked = Question::ReadHere(file.into());
        let outcome = answers(&disk, person(), asked);
        assert_eq!(outcome.is_ok(), is_known, "{outcome:?}: {WORLD}");
        assert_eq!(disk.count(CEDAR), 0, "{WORLD}");
        assert!(lock(&disk.followed).is_empty(), "{WORLD}");
    }
}

/// A disk of a repository that a pull put links into, each under its name, with the folder of the person beside it.
fn pulled(links: &[(&str, &str)]) -> Arc<Played> {
    let disk = Arc::new(Played::default());
    for file in [
        "/work/shop/.git/HEAD",
        "/work/files/a",
        "/Users/dev/a",
        "/net/a",
    ] {
        disk.files.write(Path::new(file), b"");
    }
    for (link, to) in links {
        lock(&disk.links).push(((*link).into(), (*to).into()));
    }
    disk
}

/// A played disk whose folders hold one link.
struct HoldsALink(Arc<Played>);

impl Files for HoldsALink {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.0.items(folder)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let one = Item {
            name: "one".into(),
            lossy: false,
            link: true,
            folder: false,
            stamp: None,
        };
        or_nothing(self.0.asks(&plain(folder)), || Ok(vec![one]))
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.0.standing(path)
    }
}

/// The items of a folder say what each link in it leads to, and ask no other machine for one that a repository holds.
#[test]
fn the_items_of_a_folder_say_what_its_links_lead_to() {
    let (of_the_person, of_a_repository) = ("/Users/dev/.hive/roles", "/work/shop");
    let silent = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    for (folder, to, does, says) in [
        (
            of_the_person,
            "/Volumes/Kept/roles",
            None,
            Some((true, false)),
        ),
        (
            of_the_person,
            "/Volumes/Kept/a.md",
            None,
            Some((false, true)),
        ),
        (
            of_the_person,
            "/Volumes/Kept/gone",
            None,
            Some((false, false)),
        ),
        (of_the_person, "/Volumes/Kept/roles", silent, None),
        (of_a_repository, "/net/cedar", None, Some((false, false))),
        (of_a_repository, "/work/files", None, Some((false, false))),
    ] {
        let disk = pulled(&[(&format!("{folder}/one"), to)]);
        for file in [
            "/Users/dev/.hive/roles/a",
            "/Volumes/Kept/roles/a",
            "/Volumes/Kept/a.md",
        ] {
            disk.files.write(Path::new(file), b"1");
        }
        disk.turns("/Volumes/Kept", does);
        let files = Arc::new(HoldsALink(Arc::clone(&disk)));
        let world = World::new(files, disk.clone(), person(), stands_still());
        let count = AtomicU64::new(0);
        let asked = Question::Items(folder.into());
        let own = asked::Own::new(System::MacOs, asked.path(), world.by(&asked));
        let given = asked::Reading::new(&world, &count, (&own, None), &|_| true).answer(asked);
        let one = given.ok().map(|given| match given {
            Answer::Items(items) => (items[0].folder, items[0].stamp.is_some()),
            other => panic!("{other:?}: {WORLD}"),
        });
        assert_eq!(one, says, "{folder}, {to}: {WORLD}");
        assert_eq!(disk.count("/net/cedar"), 0, "{WORLD}");
    }
}

/// Below the folder of an automounter each name is that of a machine, and so no mark of a repository is looked for there.
#[test]
fn no_mark_is_asked_for_below_an_automounter() {
    let disk = pulled(&[("/net/cedar/work/till", "/srv/till")]);
    disk.files.write(Path::new("/net/cedar/work/a"), b"");
    disk.files.write(Path::new("/srv/till/a"), b"");
    let asked = Question::ReadHere("/net/cedar/work/till/a".into());
    assert!(answers(&disk, person(), asked).is_ok(), "{WORLD}");
    assert!(disk.count("/srv/till") > 0, "the premise");
    assert!(disk.count("/net/cedar/.git") > 0, "the premise");
    for mark in MARKS {
        assert_eq!(disk.count(&format!("/net/{mark}")), 0, "{mark}: {WORLD}");
    }
}

/// A worktree has no checkout where its repository is gone, and nobody knows it while that one gives no answer.
#[test]
fn a_repository_that_is_away_is_not_gone() {
    let silent = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    let kept = "/Volumes/Kept/shop/.git";
    let tree = "/Volumes/Kept/shop/.git/worktrees/till";
    for (says, does, is_known) in [
        (format!("gitdir: {tree}\n"), silent, false),
        (format!("gitdir: {tree}\n"), None, true),
        ("gitdir: /work/git\n".to_owned(), silent, false),
        ("gitdir: /work/git\n".to_owned(), None, true),
        // It names nothing, or another machine, which is none for the ingest.
        ("till\n".to_owned(), silent, true),
        ("gitdir: /net/cedar/till\n".to_owned(), silent, true),
    ] {
        let disk = pulled(&[]);
        disk.files.write(Path::new("/Volumes/Kept/a"), b"");
        disk.files
            .write(Path::new("/work/till/.git"), says.as_bytes());
        disk.files
            .write(Path::new("/work/git/commondir"), kept.as_bytes());
        disk.turns("/Volumes/Kept", does);
        let deep = "/work/till/deep";
        disk.files.write(&Path::new(deep).join("a"), b"");
        let folder = named(Path::new(deep));
        for asked in [
            Question::Resolve(folder.clone()),
            Question::Named(folder, named(Path::new("/work/files"))),
        ] {
            let outcome = answers(&disk, person(), asked);
            let of_it = format!("{outcome:?}, {says}: {WORLD}");
            assert_eq!(outcome.is_ok(), is_known, "{of_it}");
            assert_eq!(disk.count("/net/cedar"), 0, "{of_it}");
        }
    }
}

/// The folder of a session is a link of the repository, and where it leads goes in the middle of a reading. What the session
/// asked has no answer then, and what stands there as a file of the checkout has one, whoever of them asked first.
#[test]
fn a_way_that_goes_is_that_of_who_asked() {
    let web = Path::new("/work/shop/web");
    let (session, checkout) = (
        Question::Canonical(web.into()),
        Question::Standing(web.into()),
    );
    for is_session_first in [true, false] {
        let disk = pulled(&[("/work/shop/web", HERE)]);
        disk.files.write(&Path::new(HERE).join("a"), b"");
        let world = World::new(disk.clone(), disk.clone(), person(), stands_still());
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, web, By::Given);
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        let mut both = [session.clone(), checkout.clone()];
        both.sort_by_key(|one| (*one == session) != is_session_first);
        for asked in both {
            assert!(reading.answer(asked).is_ok(), "{WORLD}");
        }
        disk.turns(HERE, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
        assert!(
            reading.answer(Question::Resolve(named(web))).is_err(),
            "{WORLD}"
        );
        for one in reading.ends().brought {
            let (asked, is_known) = (one.question, one.outcome.is_ok());
            assert_eq!(
                is_known,
                asked == checkout,
                "{asked:?}, {is_session_first}: {WORLD}"
            );
        }
    }
}

/// The same folder lies where the link leads, whoever asked first, so that it counts for the disk there.
#[test]
fn a_place_lies_where_its_link_leads_whoever_asked_first() {
    let web = Path::new("/work/shop/web");
    let both = [
        Question::Canonical(web.join("a")),
        Question::Standing(web.into()),
    ];
    for first in [0, 1] {
        let disk = pulled(&[("/work/shop/web", HERE)]);
        disk.files.write(&Path::new(HERE).join("a"), b"");
        let world = World::new(disk.clone(), disk, person(), stands_still());
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, web, By::Checkout);
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        for asked in [&both[first], &both[1 - first]] {
            assert!(reading.answer(asked.clone()).is_ok(), "{WORLD}");
        }
        let lies = asked::Lies {
            is_led: true,
            at: Some(Some(HERE.into())),
        };
        assert_eq!(reading.ends().lies, lies, "{first}: {WORLD}");
    }
}

/// Somebody puts a link where the folder was in which something was not there. At the end of the reading it is judged as before:
/// a file names what lies there, so no other machine is asked.
#[test]
fn a_link_that_comes_in_the_middle_of_a_reading_is_judged() {
    let disk = pulled(&[]);
    disk.files.write(Path::new("/work/till/a"), b"");
    let world = World::new(disk.clone(), disk.clone(), person(), stands_still());
    let count = AtomicU64::new(0);
    let (gone, beside) = (Path::new("/work/till/gone"), Path::new("/work/files"));
    let asked = Question::Named(named(gone), named(beside));
    let own = asked::Own::new(System::MacOs, asked.path(), world.by(&asked));
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    let nothing = Answer::Resolution(Resolution::default());
    assert_eq!(reading.answer(asked), Ok(nothing), "{WORLD}");
    turns_into_a_link(&disk, "/work/till", CEDAR, &["/work/till/a"]);
    drop(reading.ends());
    assert_eq!(disk.count(CEDAR), 0, "{WORLD}");
}

/// A file names a folder behind a link to another machine, which gives no answer. That machine is not asked, so the folder leads
/// nowhere, and that says nothing of the machine.
#[test]
fn what_a_file_names_on_another_machine_says_nothing_of_it() {
    let case = Case::with(["/work/till"]);
    let shares: Vec<String> = (0..MISSES).map(|n| format!("{CEDAR}/shop-{n}")).collect();
    for folder in &shares {
        case.disk.files.write(&file(folder), b"1");
    }
    turns_into_a_link(&case.disk, "/work/till/web", CEDAR, &["/work/till/web/a"]);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/net/cedar", Some(gives_up));
    for folder in &shares {
        assert_eq!(case.placed(folder), None, "{WORLD}");
    }
    case.is_at_rest();
    let silent = case.silent();
    assert_eq!(silent.len(), 1, "the machine is quiet: {WORLD}");
    let (web, beside) = (
        named(Path::new("/work/till/web")),
        named(Path::new("/work/files")),
    );
    let _ = case.picture.placed_beside(&web, &beside);
    case.is_at_rest();
    let known = case.picture.placed_beside(&web, &beside).expect(WORLD);
    assert_eq!(known.given, Resolution::default(), "{WORLD}");
    assert_eq!(case.silent(), silent, "{WORLD}");
}

/// A folder that a file names is a link to nowhere: nobody knows what lies there.
#[test]
fn behind_a_link_to_nowhere_nobody_knows_what_a_file_names() {
    let disk = pulled(&[("/work/till", "/Volumes/Out/till")]);
    let asked = Question::Named(
        named(Path::new("/work/till")),
        named(Path::new("/work/files")),
    );
    let outcome = answers(&disk, person(), asked);
    assert!(outcome.is_err(), "{outcome:?}: {WORLD}");
}

/// What stands at a path is asked beside that path, wherever it leads: no other machine by a link of the person either.
#[test]
fn what_stands_there_is_asked_beside_itself() {
    let disk = pulled(&[("/work/all", CEDAR)]);
    let outcome = answers(&disk, person(), Question::Stands("/work/all/shop".into()));
    assert_eq!(outcome, Ok(Answer::Stands(Stands::Other)), "{WORLD}");
    assert_eq!(disk.count(CEDAR), 0, "{WORLD}");
}

/// Files whose names lead elsewhere each time, each of which takes a time.
struct Turns {
    clock: SimulatedClock,
    takes: Duration,
    /// How many questions meet a link still. It leads elsewhere after each second one, as a walk that is quick enough asks twice.
    left: AtomicUsize,
}

impl Files for Turns {
    fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
        Ok(Vec::new())
    }

    fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
        Ok(None)
    }

    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        Ok(path.to_owned())
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        moves(&self.clock, self.takes);
        if path == Path::new("/work") && takes_one(&self.left) {
            let left = self.left.load(Ordering::SeqCst);
            return Ok(Standing::Link(format!("/srv/{}", left / 2).into()));
        }
        Ok(Standing::Folder)
    }
}

/// A way that takes longer than an answer counts is walked anew, until it leads to where it led before. One that leads
/// elsewhere each time is not known.
#[test]
fn a_slow_way_is_walked_until_it_stands() {
    for (takes, left, is_known) in [
        (Duration::ZERO, 2, true),
        (Duration::ZERO, 1, false),
        (WITHIN, 0, true),
        (WITHIN, 2, true),
        (WITHIN, 4, false),
    ] {
        let clock = SimulatedClock::new("2026-03-01T09:00:00.000Z".parse().expect("a time"));
        let files = Turns {
            clock: clock.clone(),
            takes,
            left: AtomicUsize::new(left),
        };
        let disk = Arc::new(Played::default());
        let world = World::new(Arc::new(files), disk, Person::default(), Arc::new(clock));
        let steps = world::Steps::new(&world);
        let end = steps.walk(Path::new("/work/shop"), &By::Given, None);
        assert_eq!(end.is_ok(), is_known, "{takes:?}, {left}, {end:?}: {WORLD}");
    }
    // Where each question takes as long as that, no walk before the next one is quick enough either. The first walk ends at its
    // second name, for which the one above was asked too long ago, and the two behind it end alike.
    let clock = SimulatedClock::new("2026-03-01T09:00:00.000Z".parse().expect("a time"));
    let files = Turns {
        clock: clock.clone(),
        takes: WITHIN,
        left: AtomicUsize::new(0),
    };
    let disk = Arc::new(Played::default());
    let clock = Arc::new(clock);
    let world = World::new(Arc::new(files), disk, Person::default(), clock.clone());
    let (steps, began) = (world::Steps::new(&world), clock.now());
    let asked = Question::Canonical("/work/shop".into());
    let given = steps.answers(&asked, &By::Given);
    assert!(given.is_ok(), "{given:?}: {WORLD}");
    let of_five = hive_core::time::Duration::from_millis(5 * 2_000).expect("a time");
    assert_eq!(clock.now().since(began), Some(of_five), "{WORLD}");
}

/// A question hangs for an hour, and a pull puts a link where the reading walked before. The next question of the reading does
/// not go through it.
#[test]
fn what_a_walk_met_counts_for_a_moment() {
    let clock = SimulatedClock::new("2026-03-01T09:00:00.000Z".parse().expect("a time"));
    for asked in each_about(Path::new("/work/shop/parts/a.md")) {
        let disk = pulled(&[]);
        disk.files.write(Path::new("/work/shop/parts/a.md"), b"1");
        let world = World::new(
            disk.clone(),
            disk.clone(),
            person(),
            Arc::new(clock.clone()),
        );
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, Path::new("/work/shop"), By::Given);
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        assert_eq!(reading.begins(&By::Given), Ok(()), "{WORLD}");
        let first = reading.answer(Question::Stamp("/work/shop/parts/a.md".into()));
        assert!(
            matches!(first, Ok(Answer::Stamp(Some(_)))),
            "{first:?}: {WORLD}"
        );
        let began = clock.now();
        moves(&clock, SOON * 60);
        lock(&disk.links).push(("/work/shop/parts".into(), CEDAR.into()));
        let _ = reading.answer(asked.clone());
        let followed = lock(&disk.followed).clone();
        assert!(followed.is_empty(), "{asked:?}, {followed:?}: {WORLD}");
        assert_eq!(disk.count(CEDAR), 0, "{asked:?}: {WORLD}");
        // Each says when it was asked, and not when the reading ended.
        let brought = reading.ends().brought;
        let asked: Vec<_> = brought.iter().map(|one| one.at).collect();
        assert_eq!(asked, [began, clock.now()], "{RULES}");
    }
}

/// Whoever looked at a folder and was told that nobody knows it hears when it answers, as whoever asked where it lies.
#[test]
fn who_looked_in_vain_hears_of_the_answer() {
    let case = Case::with(["/work/shop"]);
    let shop = Path::new("/work/shop");
    case.disk
        .turns("/work/shop", Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    assert_eq!(case.picture.look(shop, WITHIN), Looked::Unknown, "{RULES}");
    case.passes_by(AGAIN);
    drop(case.picture.pass());
    case.is_at_rest();
    case.hears(0..=0);
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    drop(case.picture.pass());
    case.is_at_rest();
    case.hears(1..=1);
    assert_eq!(case.picture.look(shop, WITHIN), Looked::Now, "{RULES}");
    drop(case.picture.pass());
    case.is_at_rest();
    case.hears(1..=1);
}

/// A disk of Windows: what stands at each path that is a link or of which the system tells nothing, the folders with a mark of
/// a repository, and what has no canonical path. Every other path is a folder.
#[cfg(windows)]
#[derive(Default)]
struct Drives {
    links: Vec<(&'static str, &'static str)>,
    /// The system tells this of what stands there.
    refused: Vec<(&'static str, io::ErrorKind)>,
    kept: Vec<&'static str>,
    nothing: Vec<&'static str>,
    away: Vec<&'static str>,
    asked: Mutex<Vec<String>>,
}

#[cfg(windows)]
impl Drives {
    fn asks(&self, path: &Path) -> String {
        let text = plain(path).display().to_string();
        lock(&self.asked).push(text.clone());
        text
    }

    fn count(&self, folder: &str) -> usize {
        let asked = lock(&self.asked);
        asked.iter().filter(|one| one.starts_with(folder)).count()
    }
}

#[cfg(windows)]
impl Files for Drives {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(folder);
        Ok(Vec::new())
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.asks(file);
        Ok(None)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(file);
        Err(io::ErrorKind::NotFound.into())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let text = self.asks(path);
        if self.away.contains(&&*text) {
            return Err(io::Error::from_raw_os_error(1006));
        }
        Ok(path.to_owned())
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let text = self.asks(path);
        let is = |of: &[&str]| of.contains(&&*text);
        if let Some((_, to)) = self.links.iter().find(|(link, _)| *link == text) {
            return Ok(Standing::Link((*to).into()));
        }
        let mark = MARKS.iter().find(|mark| path.ends_with(mark));
        let is_kept = |mark: &&str| is(&self.kept) || !text.ends_with(*mark);
        if let Some((_, kind)) = self.refused.iter().find(|(one, _)| *one == text) {
            return Err((*kind).into());
        }
        if is(&self.nothing) || !mark.is_none_or(is_kept) {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(Standing::Folder)
    }
}

/// What a reading of `disk` says of a question, but for one of which a file names the path, which goes by the ingest.
#[cfg(windows)]
fn of_drives(disk: &Arc<Drives>, person: Person, asked: &Question) -> Option<asked::Outcome> {
    let places = Arc::new(Leads(r"C:\work"));
    let world = World::new(Arc::clone(disk) as _, places, person, stands_still());
    let by = world.by(asked);
    if matches!(by, By::File(_)) {
        return None;
    }
    let count = AtomicU64::new(0);
    let own = asked::Own::new(System::Windows, asked.path(), by);
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    let _ = reading.answer(asked.clone());
    let brought = reading.ends().brought.pop();
    Some(brought.expect("one was asked").outcome)
}

/// Behind a link that the system follows nobody knows from where the text of the next one leads, and so none is followed. Behind
/// a name that the system says nothing of the text is read, and nobody knows whether a repository keeps it. So it is followed to
/// another machine on the way to a home alone. What is not followed so is unknown.
#[cfg(windows)]
#[test]
fn a_link_behind_what_nobody_can_see_into_is_nobodys() {
    let volume = r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}\all";
    let rows = [
        (
            vec![(r"C:\work", volume), (r"C:\work\shop", r"\\birch\kept")],
            vec![],
            r"C:\work\shop\deep",
            r"\\birch",
            false,
        ),
        (
            vec![
                (r"\\cedar\me\work", r"D:\all"),
                (r"\\cedar\me\work\shop", r"\\birch\kept"),
            ],
            vec![],
            r"\\cedar\me\work\shop\deep",
            r"\\cedar\me\work\shop\",
            false,
        ),
        (
            vec![(r"C:\all\shop", r"\\birch\kept")],
            vec![(r"C:\all", io::ErrorKind::PermissionDenied)],
            r"C:\all\shop\deep",
            r"\\birch",
            true,
        ),
    ];
    for (links, refused, at, far, is_to_a_home) in rows {
        for asked in each_about(Path::new(at)) {
            let of_it = format!("{asked:?}, {links:?}: {WORLD}");
            for (home, is_followed) in [(None, false), (Path::new(at).parent(), is_to_a_home)] {
                let disk = Arc::new(Drives {
                    links: links.clone(),
                    refused: refused.clone(),
                    ..Drives::default()
                });
                let person = Person {
                    homes: home
                        .and_then(Path::parent)
                        .map(|home| home.join("shop"))
                        .into_iter()
                        .collect(),
                    whose: Whose::default(),
                };
                let Some(outcome) = of_drives(&disk, person, &asked) else {
                    continue;
                };
                assert_eq!(outcome.is_ok(), is_followed, "{outcome:?}, {of_it}");
                assert_eq!(disk.count(far) > 0, is_followed, "{outcome:?}, {of_it}");
            }
        }
    }
}

/// Windows reads a name with a blank or a dot at its end as the one without where it is the last of a path, and as it is written
/// on the way to another. So nobody asks for what is below one, but in the form of a canonical path, and nobody knows it.
#[cfg(windows)]
#[test]
fn a_name_that_windows_reads_twice_is_unknown() {
    for name in ["roles ", "roles."] {
        for (start, is_asked) in [("", false), (r"\\?\", true)] {
            let below = format!(r"C:\work\shop\{name}\");
            for asked in each_about(Path::new(&format!("{start}{below}more"))) {
                let disk = Arc::new(Drives::default());
                let Some(outcome) = of_drives(&disk, Person::default(), &asked) else {
                    continue;
                };
                let of_it = format!("{asked:?}, {outcome:?}: {WORLD}");
                // The ingest spells a folder without that form, so it is asked for none with such a name.
                let is_known = is_asked && !matches!(asked, Question::Resolve(_));
                assert_eq!(outcome.is_ok(), is_known, "{of_it}");
                assert_eq!(disk.count(&below) > 0, is_asked, "{of_it}");
                if start.is_empty() {
                    // What lies in it is asked for by a path below it.
                    let disk = Arc::new(Drives::default());
                    let lists = Question::Entries(format!(r"C:\work\shop\{name}").into());
                    let outcome = of_drives(&disk, Person::default(), &lists);
                    let of_it = format!("{outcome:?}: {WORLD}");
                    assert!(matches!(outcome, Some(Err(_))), "{of_it}");
                }
            }
        }
    }
    // Nor does a file name something by one. Here the name without the dot is a link of the repository to another machine.
    for text in [r"C:\work\shop\parts.\web", r"C:\work\shop\parts\web."] {
        let disk = Arc::new(Drives {
            links: vec![(r"C:\work\shop\parts\web", r"\\cedar\x")],
            kept: vec![r"C:\work\shop\.git"],
            ..Drives::default()
        });
        let places = Arc::new(Leads(r"\\cedar\x"));
        let world = World::new(disk.clone(), places, Person::default(), stands_still());
        let asked = Question::Named(named(Path::new(text)), named(Path::new(r"C:\work")));
        let steps = world::Steps::new(&world);
        let given = steps.answers(&asked, &world.by(&asked));
        assert!(given.is_err(), "{text}, {given:?}: {WORLD}");
        assert_eq!(disk.count(""), 0, "{text}: {WORLD}");
    }
    // Nor does a link lead to one, and behind a link by the form of a canonical path a name has two readings still.
    for (at, to) in [
        (r"C:\work\web\more", "parts."),
        (r"C:\work\web\parts.", r"\\?\C:\work"),
        (r"C:\work\web\parts.\more", r"\\?\C:\work"),
    ] {
        for asked in each_about(Path::new(at)) {
            let disk = Arc::new(Drives {
                links: vec![(r"C:\work\web", to)],
                ..Drives::default()
            });
            let outcome = of_drives(&disk, Person::default(), &asked);
            assert_eq!(
                disk.count(r"C:\work\parts"),
                0,
                "{asked:?}, {outcome:?}: {WORLD}"
            );
        }
    }
    // The ingest takes a text without that form, so it is asked for no folder that has such a name.
    let disk = Arc::new(Drives {
        links: vec![(r"C:\work\web", r"\\?\C:\work\parts.")],
        ..Drives::default()
    });
    let asked = Question::Resolve(named(Path::new(r"C:\work\web")));
    let outcome = of_drives(&disk, Person::default(), &asked);
    assert!(matches!(outcome, Some(Err(_))), "{outcome:?}: {WORLD}");
    // A folder that has such a name in the form of a canonical path is kept by the repository in it.
    for asked in each_about(Path::new(r"\\?\C:\work\parts \web\more")) {
        let disk = Arc::new(Drives {
            links: vec![(r"C:\work\parts \web", r"\\cedar\x")],
            kept: vec![r"C:\work\parts \.git"],
            ..Drives::default()
        });
        let outcome = of_drives(&disk, Person::default(), &asked);
        assert_eq!(disk.count(r"\\cedar"), 0, "{asked:?}, {outcome:?}: {WORLD}");
    }
}

/// A volume that is mounted in a folder and is away has not lost what lies on it, whatever asks for it.
#[cfg(windows)]
#[test]
fn what_lies_on_a_volume_that_is_away_is_not_gone() {
    let volume = r"\\?\Volume{0f0e0d0c-0000-0000-0000-100000000000}\";
    let mount = r"C:\work\kept";
    for (links, refused) in [
        (vec![(mount, volume)], vec![]),
        (vec![], vec![(mount, io::ErrorKind::PermissionDenied)]),
    ] {
        for at in [r"C:\work\kept\shop", r"C:\work\kept\shop\deep"] {
            for asked in each_about(Path::new(at)) {
                for is_away in [false, true] {
                    let disk = Arc::new(Drives {
                        links: links.clone(),
                        refused: refused.clone(),
                        nothing: vec![r"C:\work\kept\shop"],
                        away: is_away.then_some(mount).into_iter().collect(),
                        ..Drives::default()
                    });
                    let Some(outcome) = of_drives(&disk, Person::default(), &asked) else {
                        continue;
                    };
                    let of_it = format!("{asked:?}, {is_away}, {outcome:?}: {WORLD}");
                    assert_eq!(outcome.is_ok(), !is_away, "{of_it}");
                }
            }
        }
    }
    // The volume goes after the way to it was walked, and then its folder itself says that nothing is there.
    for asked in [
        Question::Items(mount.into()),
        Question::Read(mount.into()),
        Question::Stamp(mount.into()),
    ] {
        let disk = Arc::new(Drives {
            links: vec![(mount, volume)],
            away: vec![mount],
            ..Drives::default()
        });
        let outcome = of_drives(&disk, Person::default(), &asked).expect("no file names it");
        assert!(outcome.is_err(), "{asked:?}, {outcome:?}: {WORLD}");
    }
}

/// The repository of a worktree lies on a drive that is out.
#[cfg(windows)]
#[test]
fn a_repository_on_a_drive_that_is_out_is_not_gone() {
    for (drive, is_known) in [(r"D:\", false), (r"C:\", true)] {
        let disk = Arc::new(Played {
            has_drives: true,
            ..Played::default()
        });
        disk.files.write(Path::new(r"C:\a"), b"");
        let says = format!("gitdir: {drive}all\\shop\\.git");
        disk.files
            .write(Path::new(r"C:\work\till\.git"), says.as_bytes());
        let asked = Question::Resolve(named(Path::new(r"C:\work\till")));
        let outcome = answers(&disk, person(), asked);
        assert_eq!(outcome.is_ok(), is_known, "{outcome:?}: {WORLD}");
    }
}

/// What is asked of the disk is a path whose names a walk looked at, and one that whoever named it may ask for. No walk ends
/// elsewhere, and what makes such a path holds it by itself.
#[test]
fn a_path_to_ask_for_is_made_of_what_a_walk_looked_at() {
    let disk = pulled(&[]);
    disk.files.write(Path::new("/net/cedar/a"), b"");
    let world = World::new(disk.clone(), disk, person(), stands_still());
    let steps = world::Steps::new(&world);
    let shop = Spelling::of(System::MacOs, &named(Path::new("/work/shop")));
    for (path, may_a_link) in [("/work/files", true), ("/net/cedar", false)] {
        let path = Path::new(path);
        assert_eq!(
            steps.built(path, &By::Given, &[]),
            None,
            "{path:?}: {WORLD}"
        );
        let end = steps.walk(path, &By::Given, None);
        assert!(matches!(end, Ok(world::End::At(..))), "{end:?}: {WORLD}");
        assert!(
            steps.built(path, &By::Given, &[]).is_some(),
            "{path:?}: {WORLD}"
        );
        let by_a_link = steps.built(path, &By::Linked(world::Linked::beside(shop.clone())), &[]);
        assert_eq!(by_a_link.is_some(), may_a_link, "{path:?}: {WORLD}");
    }
}

/// The file of git by which a folder is a worktree gives no answer. Then nobody knows its checkout, and where nobody may look at
/// that file it has none.
#[test]
fn the_checkout_of_a_worktree_is_unknown_while_its_file_of_git_is_silent() {
    for (says, is_known) in [
        (io::ErrorKind::PermissionDenied, true),
        (io::ErrorKind::TimedOut, false),
    ] {
        let disk = pulled(&[]);
        let git = "/work/till/.git";
        disk.files.write(Path::new(git), b"gitdir: /work/shop/.git");
        disk.turns(git, Some(Does::GivesUp(says)));
        let asked = Question::Resolve(named(Path::new("/work/till")));
        let outcome = answers(&disk, person(), asked);
        assert_eq!(outcome.is_ok(), is_known, "{says:?}, {outcome:?}: {WORLD}");
    }
}

/// Below a folder that nobody may look at nobody knows whether a repository keeps a link. So it is followed as one that a
/// repository keeps: for the folder of a session, and on the machine where it stands. It may lead back through that folder, as
/// each link in a home does that lies below one, and through no other one that nobody may look at. Where it is not followed
/// nobody knows what lies there, but where a repository is seen that keeps it.
#[test]
fn a_link_below_a_folder_that_nobody_may_look_at_stays_on_its_machine() {
    let (closed, below) = ("/work/files/closed", "/work/files/closed/shop");
    let link = "/work/files/closed/shop/web";
    let refused = Some(Does::GivesUp(io::ErrorKind::PermissionDenied));
    let answers_there = Some(Does::Goes(io::ErrorKind::NotFound));
    for (to, is_kept, is_near) in [
        (HERE, false, true),
        (CEDAR, false, false),
        ("/work/files/closed/code", false, true),
        ("/work/files/shut/code", false, false),
        (HERE, true, true),
        (CEDAR, true, false),
        ("/work/files/closed/code", true, true),
    ] {
        for asked in each_about(&Path::new(link).join("a")) {
            let disk = pulled(&[(link, to)]);
            disk.files.write(&Path::new(to).join("a"), b"");
            let mark = if is_kept { ".git/HEAD" } else { "a" };
            disk.files.write(&Path::new(below).join(mark), b"");
            // The folder says nothing of itself, and tells of what is asked for by its name.
            disk.left.store(usize::MAX, Ordering::SeqCst);
            disk.turns(to, answers_there);
            disk.turns(below, answers_there);
            disk.turns(closed, refused);
            disk.turns("/work/files/shut", refused);
            let by = World::new(disk.clone(), disk.clone(), person(), stands_still()).by(&asked);
            let outcome = answers(&disk, person(), asked.clone());
            let of_it = format!("{asked:?}, {to}, {is_kept}, {outcome:?}: {WORLD}");
            let is_followed = is_near && by == By::Given;
            // The ingest passes no such folder, and says so.
            let is_by_a_file = matches!(by, By::File(_));
            let is_known = is_followed || is_by_a_file || is_kept;
            assert_eq!(outcome.is_ok(), is_known, "{of_it}");
            assert_eq!(disk.count(to) > 0, is_followed, "{of_it}");
            if is_followed && matches!(asked, Question::Canonical(_)) {
                let real = Answer::Path(Path::new(to).join("a"));
                assert_eq!(outcome, Ok(real), "{of_it}");
            }
        }
    }
}

/// Of what lies out of reach behind a link of which nobody can see whether a repository keeps it nobody knows anything, be it
/// behind a second link or by its own name. No other machine is asked for it. Where a repository is seen that keeps the first
/// link, it is known that the way leads elsewhere.
#[test]
fn behind_a_link_of_nobody_nothing_is_known_out_of_its_reach() {
    let (closed, shop) = ("/work/files/closed", "/work/files/closed/shop");
    let link = "/work/files/closed/shop/web";
    for (to, below, is_kept) in [
        (HERE, "roles/a", false),
        (HERE, "roles/a", true),
        ("/", "net/cedar/work/a", false),
        ("/", "net/cedar/work/a", true),
    ] {
        for asked in each_about(&Path::new(link).join(below)) {
            let disk = pulled(&[(link, to), ("/srv/work/roles", CEDAR)]);
            let mark = if is_kept { ".git/HEAD" } else { "a" };
            disk.files.write(&Path::new(shop).join(mark), b"");
            for beside in [HERE, CEDAR] {
                disk.files.write(&Path::new(beside).join("a"), b"");
            }
            disk.left.store(usize::MAX, Ordering::SeqCst);
            disk.turns(shop, Some(Does::Goes(io::ErrorKind::NotFound)));
            let refused = Does::GivesUp(io::ErrorKind::PermissionDenied);
            disk.turns(closed, Some(refused));
            let by = World::new(disk.clone(), disk.clone(), person(), stands_still()).by(&asked);
            let outcome = answers(&disk, person(), asked.clone());
            let of_it = format!("{asked:?}, {to}, {is_kept}, {outcome:?}: {WORLD}");
            let is_known = is_kept || matches!(by, By::File(_));
            assert_eq!(outcome.is_ok(), is_known, "{of_it}");
            assert_eq!(disk.count(CEDAR), 0, "{of_it}");
        }
    }
}

/// Folders of which nobody knows where they lie, since nobody can see whose the links to them are, give an answer of the disk
/// all the same. So none is late, the folder above them is not quiet, and nobody is woken for what stays unknown.
#[test]
fn folders_behind_links_of_nobody_make_no_folder_quiet() {
    let case = Case::with(["/work/till", "/net/cedar/work"]);
    let closed = "/work/files/closed";
    case.disk.files.write(&Path::new(closed).join("a"), b"");
    let folders: Vec<_> = (0..2 * MISSES).map(|n| format!("{closed}/{n}")).collect();
    for folder in &folders {
        lock(&case.disk.links).push((folder.into(), CEDAR.into()));
    }
    let refused = Does::GivesUp(io::ErrorKind::PermissionDenied);
    case.disk.turns(closed, Some(refused));
    let _ = case.disk.count(CEDAR);
    for _ in 0..3 {
        for folder in &folders {
            assert_eq!(case.placed(folder), None, "{folder}: {WORLD}");
            let looked = case.picture.look(Path::new(folder), WITHIN);
            assert_eq!(looked, Looked::Now, "{folder}: {WORLD}");
        }
        drop(case.picture.pass());
        case.is_at_rest();
        assert!(case.silent().is_empty(), "{:?}: {RULES}", case.silent());
        case.passes_by(AGAIN);
    }
    case.hears(0..=0);
    assert_eq!(case.disk.count(CEDAR), 0, "{WORLD}");
}

/// A folder has a link of which nobody can see whether a repository keeps it. So nobody knows what the folder holds, and nobody
/// says of that link that it leads nowhere. It does where a repository is seen that keeps it.
#[test]
fn a_folder_with_a_link_of_nobody_is_unknown() {
    let (closed, shop) = ("/work/files/closed", "/work/files/closed/shop");
    for is_kept in [false, true] {
        let disk = pulled(&[("/work/files/closed/shop/one", CEDAR)]);
        let mark = if is_kept { ".git/HEAD" } else { "a" };
        disk.files.write(&Path::new(shop).join(mark), b"");
        disk.left.store(usize::MAX, Ordering::SeqCst);
        disk.turns(shop, Some(Does::Goes(io::ErrorKind::NotFound)));
        let refused = Does::GivesUp(io::ErrorKind::PermissionDenied);
        disk.turns(closed, Some(refused));
        let files = Arc::new(HoldsALink(disk.clone()));
        let world = World::new(files, disk.clone(), person(), stands_still());
        let asked = Question::Items(shop.into());
        let given = world::Steps::new(&world).answers(&asked, &world.by(&asked));
        assert_eq!(given.is_ok(), is_kept, "{is_kept}, {given:?}: {WORLD}");
        assert_eq!(disk.count(CEDAR), 0, "{is_kept}: {WORLD}");
    }
}

/// Behind a link that a server reads the system may refuse to say what a name is, as of a link that Windows does not read. The
/// way may go on there, so that is no word on what lies at its end.
#[cfg(windows)]
#[test]
fn a_refusal_behind_a_link_that_a_server_reads_is_no_answer() {
    let at = r"\\cedar\me\work\shop";
    for asked in each_about(Path::new(at)) {
        let is_itself = matches!(asked, Question::Standing(_) | Question::ReadHere(_));
        let disk = Arc::new(Drives {
            links: vec![(r"\\cedar\me\work", r"D:\all")],
            refused: vec![(at, io::ErrorKind::Other)],
            ..Drives::default()
        });
        if let Some(outcome) = of_drives(&disk, Person::default(), &asked)
            && !is_itself
        {
            assert!(outcome.is_err(), "{asked:?}, {outcome:?}: {WORLD}");
        }
    }
}

/// By a name with a slash in the form of a canonical path Windows opens nothing. So a link of a repository with such a text leads
/// nowhere, and neither the picture nor the system follows it. One without a slash is followed.
#[cfg(windows)]
#[test]
fn a_text_by_which_windows_opens_nothing_is_not_followed() {
    for (to, is_followed) in [
        (r"\\?\C:\work\all", true),
        (r"\\?\C:/work/all", false),
        (r"\\?\C:\work/all", false),
        (r"\??\C:/work/all", false),
        (r"\\?\C:\work\all/deep", false),
    ] {
        for asked in each_about(Path::new(r"C:\work\shop\web\a")) {
            let disk = Arc::new(Drives {
                links: vec![(r"C:\work\shop\web", to)],
                kept: vec![r"C:\work\shop\.git"],
                ..Drives::default()
            });
            let Some(outcome) = of_drives(&disk, Person::default(), &asked) else {
                continue;
            };
            let of_it = format!("{asked:?}, {to}, {outcome:?}: {WORLD}");
            let is_given = matches!(asked, Question::Canonical(_) | Question::Resolve(_));
            assert!(outcome.is_ok(), "{of_it}");
            let count = disk.count(r"C:\work\all") + disk.count("C:/") + disk.count(r"C:\work/");
            assert_eq!(count > 0, is_followed && is_given, "{of_it}");
            assert_eq!(disk.count(r"C:\work\shop\web\"), 0, "{of_it}");
        }
    }
}

/// What the system refuses is told as the system said it, and not in the words of the rule of the links.
#[test]
fn a_refusal_of_the_system_is_told_in_its_own_words() {
    let closed = "/work/files/closed";
    let refused = io::ErrorKind::PermissionDenied;
    for asked in each_about(Path::new(closed)) {
        let disk = pulled(&[]);
        disk.turns(closed, Some(Does::GivesUp(refused)));
        let says = Answer::refused(&asked, asked::Refused::of(&refused.into()));
        let given = answers(&disk, person(), asked.clone());
        assert_eq!(given, Ok(says), "{asked:?}: {WORLD}");
    }
}

/// A name that nobody may look at is passed where no repository keeps its folder, as on a share through which one may only
/// go, and is an answer where it is the last one. In a repository it may be a link, so nobody knows what lies below it.
#[test]
fn a_name_that_nobody_may_look_at_is_passed_where_no_repository_keeps_it() {
    let refused = Some(Does::GivesUp(io::ErrorKind::PermissionDenied));
    for (closed, at, is_passed) in [
        ("/work/shop/closed", "/work/shop/closed/a", false),
        ("/work/files/closed", "/work/files/closed/a", true),
        ("/work/files/closed", "/work/files/closed/deep/a", true),
        ("/work/files/closed", "/work/files/closed", true),
    ] {
        for asked in each_about(Path::new(at)) {
            let disk = pulled(&[]);
            disk.files.write(&Path::new(closed).join("deep/a"), b"");
            disk.turns(closed, refused);
            let by = World::new(disk.clone(), disk.clone(), person(), stands_still()).by(&asked);
            let outcome = answers(&disk, person(), asked.clone());
            let of_it = format!("{asked:?}, {closed}, {outcome:?}: {WORLD}");
            // The ingest passes none.
            if matches!(by, By::File(_)) {
                assert!(outcome.is_ok(), "{of_it}");
            } else {
                assert_eq!(outcome.is_ok(), is_passed, "{of_it}");
                assert_eq!(disk.count(at) > 0, is_passed, "{of_it}");
            }
        }
    }
}

/// Folders of an ingest that asks for one folder where it was given another.
struct Doubts {
    shown: &'static str,
}

impl Resolve for Doubts {
    fn system(&self) -> System {
        System::MacOs
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        Resolution {
            resolved: Some(folder.clone()),
            ..Resolution::default()
        }
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        let shown = named(Path::new(self.shown));
        self.resolve(if may(&shown) { &shown } else { folder })
    }
}

/// A folder that the ingest meets in its search is walked to before it is asked for, by the rule of the one before.
#[test]
fn the_ingest_asks_for_no_folder_that_nobody_walked_to() {
    let links = [
        ("/work/shop/web", CEDAR),
        ("/work/shop/hosts", "/net"),
        ("/work/shop/till", "/srv/till"),
        ("/srv/all", "/srv/till"),
    ];
    for (at, shown, leads) in [
        ("/srv/till", "/work/files", "/work/files"),
        ("/srv/till", "/work/shop/web", "/srv/till"),
        ("/srv/till", "/work/shop/gone", "/srv/till"),
        // The system would follow a link of the person too, whatever a pull makes of its end.
        ("/srv/till", "/srv/all", "/srv/till"),
        // What a link of a repository led to asks another machine for nothing.
        ("/work/shop/till", "/net/cedar", "/srv/till"),
    ] {
        let disk = pulled(&links);
        disk.files.write(Path::new("/srv/till/a"), b"");
        let places = Arc::new(Doubts { shown });
        let world = World::new(disk.clone(), places, person(), stands_still());
        let count = AtomicU64::new(0);
        let asked = Question::Resolve(named(Path::new(at)));
        let own = asked::Own::new(System::MacOs, asked.path(), world.by(&asked));
        let given = asked::Reading::new(&world, &count, (&own, None), &|_| true).answer(asked);
        let Ok(Answer::Resolution(given)) = given else {
            panic!("{shown}, {given:?}: {WORLD}");
        };
        let resolved = given.resolved.map(|at| at.as_str().to_owned());
        assert_eq!(resolved.as_deref(), Some(leads), "{shown}: {WORLD}");
        assert_eq!(disk.count("/net/cedar"), 0, "{shown}: {WORLD}");
    }
}

/// Nothing is below a file, and that is so for as long as the file is there.
#[test]
fn nothing_is_below_a_file_that_is_there() {
    let disk = pulled(&[]);
    let beside = named(Path::new("/work/files"));
    let asked = Question::Named(named(Path::new("/work/files/a/deep")), beside);
    let outcome = answers(&disk, person(), asked);
    assert_eq!(
        outcome,
        Ok(Answer::Resolution(Resolution::default())),
        "{WORLD}"
    );
}

/// Nothing stands at the place, and the folder above goes before the reading ends. Nobody knows of the place then, also where
/// nothing else was asked.
#[test]
fn a_place_without_a_folder_above_gives_no_answer() {
    for (left, answers) in [(2, false), (3, true)] {
        let disk = pulled(&[]);
        disk.files.write(Path::new("/srv/all/a"), b"");
        disk.left.store(left, Ordering::SeqCst);
        disk.turns("/srv/all", Some(Does::Goes(io::ErrorKind::NotFound)));
        let world = World::new(disk.clone(), disk.clone(), person(), stands_still());
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, Path::new("/srv/all/shop"), By::Given);
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        assert_eq!(reading.begins(&By::Given), Ok(()), "{WORLD}");
        assert_eq!(reading.ends().answers, answers, "{left}: {RULES}");
    }
}

/// Where a place lies the system says, which knows a drive that is mapped to a share, and else the end of the walk.
#[test]
fn where_a_place_lies_the_system_says_first() {
    let disk = pulled(&[("/work/till", "/srv/till")]);
    disk.files.write(Path::new("/srv/till/a"), b"");
    let place = Path::new("/work/till");
    for (asked, lies) in [
        (Question::Resolve(named(place)), "/work/files"),
        (Question::Stamp(place.into()), "/srv/till"),
        (
            Question::Resolve(named(Path::new("/srv/till"))),
            "/srv/till",
        ),
    ] {
        let places = Arc::new(Doubts {
            shown: "/work/files",
        });
        let world = World::new(disk.clone(), places, person(), stands_still());
        let count = AtomicU64::new(0);
        let own = asked::Own::new(System::MacOs, place, By::Given);
        let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
        let _ = reading.answer(asked.clone());
        let read = reading.ends().lies;
        assert_eq!(read.at, Some(Some(lies.into())), "{asked:?}: {RULES}");
    }
}

/// Whoever walked to a folder himself has it asked beside itself, and none that he does not let be asked.
#[test]
fn a_folder_to_which_somebody_walked_is_asked_beside_itself() {
    let case = Case::with(["/work/till"]);
    case.disk
        .files
        .write(Path::new("/net/cedar/work/shop/a"), b"");
    case.disk.files.write(Path::new("/work/beside"), b"");
    lock(&case.disk.links).push(("/work/all".into(), CEDAR.into()));
    for (at, may, resolves) in [
        ("/work/till", true, true),
        ("/work/till", false, false),
        // The link is the person's, who is not the one that asks.
        ("/work/all/shop", true, false),
    ] {
        let folder = named(Path::new(at));
        let pass = case.picture.pass();
        let given = pass.made(|_, places| places.resolve_where(&folder, &|_| may));
        let given = given.expect("it answers").resolved;
        assert_eq!(given.is_some(), resolves, "{at}, {may}: {RULES}");
    }
    case.is_at_rest();
    assert_eq!(case.disk.count("/net/cedar"), 0, "{WORLD}");
}

/// A look follows the link of a repository on this node as the question for its folder does, so that one to a dead folder counts
/// for that one.
#[test]
fn a_look_through_a_link_of_a_repository_counts_where_it_leads() {
    let dead: Vec<String> = (0..MISSES).map(|n| format!("/srv/all/shop-{n}")).collect();
    let case = Case::with(dead.iter().map(String::as_str).chain(["/work/till"]));
    case.disk
        .files
        .write(Path::new("/work/shop/.git/HEAD"), b"");
    assert_eq!(case.pass(["/work/till"]), [says("1")], "the premise");
    case.disk.leads("/work/shop/web", "/srv/all/web");
    case.disk.turns("/srv/all", Some(Does::Hangs));
    for folder in &dead {
        assert_eq!(case.placed(folder), None, "the premise");
    }
    case.until(|state| state.in_time() == 0);
    assert_eq!(case.silent(), ["/srv/all"], "the premise");
    let looked = case.picture.look(Path::new("/work/shop/web"), WITHIN);
    assert_eq!(looked, Looked::Unknown, "{RULES}");
    case.hang_all_at("/srv/all");
    assert_eq!(case.silent(), ["/srv/all"], "{RULES}");
    case.disk.turns("/srv/all", None);
}

/// Where the system gives no thread, a folder is one without an answer, and is read once there are threads again.
#[test]
fn a_folder_for_which_there_is_no_thread_gives_no_answer() {
    let case = Case::with(["/work/shop"]);
    let turns = |has_none: bool| lock(&case.picture.of.state).idle.has_none = has_none;
    turns(true);
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    case.is_at_rest();
    assert_eq!(case.silent(), ["/work/shop"], "{RULES}");
    lock(&case.picture.of.state).is_sound();
    turns(false);
    case.passes_by(AGAIN);
    drop(case.picture.pass());
    case.is_at_rest();
    assert!(case.placed("/work/shop").is_some(), "{RULES}");
    case.hears(1..=1);
}

/// A place is known by each of its names, also in what the system says of where it lies.
#[cfg(windows)]
#[test]
fn a_place_lies_where_the_system_says_by_whichever_name() {
    let disk = Arc::new(Drives::default());
    let place = Path::new(r"\\?\C:\work\shop");
    let places = Arc::new(Leads(r"\\cedar\work\shop"));
    let world = World::new(disk, places, Person::default(), stands_still());
    let count = AtomicU64::new(0);
    let own = asked::Own::new(System::Windows, place, By::Given);
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    let _ = reading.answer(Question::Resolve(named(Path::new(r"C:\work\shop"))));
    let lies = reading.ends().lies.at;
    assert_eq!(lies, Some(Some(r"\\cedar\work\shop".into())), "{RULES}");
}

/// Below a distribution of WSL Windows says of a link neither that it is there nor that it is not, so nobody knows what
/// stands there, and nothing behind it is asked. A name that gives up is unknown everywhere.
#[cfg(windows)]
#[test]
fn a_name_below_wsl_of_which_windows_says_nothing_is_unknown() {
    let link = r"\\wsl.localhost\birch\work\web";
    let about = [link, r"\\wsl.localhost\birch\work\web\deep"];
    for kind in [io::ErrorKind::Other, io::ErrorKind::TimedOut] {
        let about = about.iter().flat_map(|at| each_about(Path::new(at)));
        for asked in about {
            let disk = Arc::new(Drives {
                refused: vec![(link, kind)],
                ..Drives::default()
            });
            let Some(outcome) = of_drives(&disk, Person::default(), &asked) else {
                continue;
            };
            let of_it = format!("{asked:?}, {outcome:?}: {WORLD}");
            assert!(outcome.is_err(), "{of_it}");
            let through = disk.count(r"\\wsl.localhost\birch\work\web\");
            assert_eq!(through, 0, "{of_it}");
        }
    }
}
