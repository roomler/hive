//! What the next session of an agent starts with, and what is left where its command is not taken.

use hive_api::contract::launch::LaunchBody;
use hive_claude::render::RoleDefinition;
use hive_store::blobs::clean::Clean;
use hive_store::contract::Passed;

use super::*;

/// The seams of a launch that say how a session starts, which note what they are asked. Each launch gets another event of
/// the placement, and a budget leaves the session this much.
#[derive(Default)]
struct Notes {
    asked: Mutex<Vec<ToPlace>>,
    launches: Mutex<Vec<Launch>>,
}

/// What the budget of [`Notes`] leaves a session, in micro-dollars.
const LEAVES: u64 = 300_000;

impl Placing for Notes {
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed> {
        let mut all = self.asked.lock().expect("no test panicked");
        all.push(asked.clone());
        let seed = u8::try_from(60 + all.len()).expect("a few launches");
        let fields = EventFields {
            id: EventId::new(at(), [seed; RANDOM_BYTES]),
            at: at(),
            node: asked.node,
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: Data::BudgetReached(budget::Reached {
                budget: budget::BudgetPlace::Project {
                    project: asked.body.project,
                },
                day: Some(budget::BudgetDay {
                    from: at(),
                    until: Timestamp::from_unix_millis(1_790_000_000_001).expect("a time"),
                }),
                cap: Money::from_micros(1).expect("an amount"),
                unit: budget::BudgetUnit::Money,
                spent: Money::from_micros(1).expect("an amount"),
                unpriced: Count::ZERO,
            }),
        };
        let placed = Placements(None).place(asked, deciding)?;
        Ok(Placed {
            events: vec![Event::new(fields).expect("an event")],
            left: Left::Within(Money::from_micros(LEAVES).expect("an amount")),
            ..placed
        })
    }
}

impl Definitions for Notes {
    fn definition(&self, launch: &Launch) -> io::Result<Definition> {
        let mut launches = self.launches.lock().expect("no test panicked");
        launches.push(launch.clone());
        let rendered = |name: &RoleName| RoleDefinition {
            name: name.clone(),
            description: "Picks".into(),
            body: "Pick the apples.".into(),
            tools: None,
        };
        Ok(Definition {
            role: launch.role.as_ref().map(rendered),
            ..Definition::default()
        })
    }
}

/// The next session of an agent starts as its first one did: the placement is told the same of it, and the harness is given
/// the same place, role, workspace, profile and account, and what its budget leaves it. Only its ids and its first prompt
/// are its own. What the log keeps of the placement stands before the record, and each event names who rotated the agent.
#[test]
fn the_next_session_starts_as_the_first_one_did() {
    let home = Home::new("launched-rotate-starts").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder()).with_kit(&kit, turns(3));
    let notes = Arc::new(Notes::default());
    let mut seams = every_seam(home.folder());
    seams.placement = Some(Arc::clone(&notes) as Arc<dyn Placing>);
    seams.definitions = Some(Arc::clone(&notes) as Arc<dyn Definitions>);
    let mut part = super::super::part(seams, &kit, &Arc::default());
    daemon.start(&mut part);
    let role: RoleName = "picker".parse().expect("the name of a role");
    let workspace = placed_here().workspace();
    let mut body = launch_body("Pick the apples.");
    body["role"] = serde_json::json!(role);
    body["tier"] = serde_json::json!(Tier::Deep);
    body["workspace"] = serde_json::json!(workspace);
    body["unknown_events"] = serde_json::json!(2);
    let first = daemon
        .ask(&part, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", words_of(&answer)))
        .expect("a launch names its session");
    let begins = |session| {
        daemon.within("the session begins", || {
            part.held() == [session] && left_launching(home.folder()) == 0
        });
    };
    begins(first);
    let person = Actor::Person { person: person() };
    let mut sessions = vec![first];
    for (by, tier, unknown_events) in [
        (&person, Some(Tier::Deep), core::num::NonZeroU32::new(2)),
        (&a_rule(), None, None),
    ] {
        let before = Before {
            session: *sessions.last().expect("a session"),
            ..place(&daemon, None)
        };
        let rotating = Rotating {
            role: Some(role.clone()),
            tier,
            unknown_events,
            actor: by.clone(),
            ..onward(&daemon, before)
        };
        let next = rotate(&daemon, &part, &kit, rotating)
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        begins(next);
        sessions.push(next);
    }

    let asked = notes.asked.lock().expect("no test panicked").clone();
    let launches = notes.launches.lock().expect("no test panicked").clone();
    assert_eq!((asked.len(), launches.len()), (3, 3));
    assert!(asked[0].opens, "the first launch opens the run");
    assert_eq!(asked[0].body.workspace, Some(workspace));
    for (nth, session) in sessions.iter().enumerate().skip(1) {
        let (by, tier, unknown_events) = match nth {
            1 => (&person, asked[0].body.tier, asked[0].body.unknown_events),
            _ => (&a_rule(), None, None),
        };
        // The brief is made once it is placed, and nobody weighs it.
        let body = LaunchBody {
            run: Some(asked[0].run),
            tier,
            unknown_events,
            brief: asked[nth].body.brief.clone(),
            ..asked[0].body.clone()
        };
        let as_the_first = ToPlace {
            body,
            actor: Some(by.clone()),
            opens: false,
            session: *session,
            ..asked[0].clone()
        };
        assert_eq!(format!("{:?}", asked[nth]), format!("{as_the_first:?}"));
        let mut launch = launches[nth].clone();
        assert_eq!(launch.session, *session);
        assert!(launch.brief.starts_with(HANDOFF));
        assert_eq!(launch.cap, Money::from_micros(LEAVES).ok());
        assert_eq!(launch.role.as_ref(), Some(&role));
        // What is its own.
        launch.session = first;
        launch.harness_id.clone_from(&launches[0].harness_id);
        launch.prompt.clone_from(&launches[0].prompt);
        launch.brief.clone_from(&launches[0].brief);
        assert_eq!(format!("{launch:?}"), format!("{:?}", launches[0]));
        let launched = &of_kind(&daemon, "session.launched")[nth];
        assert_eq!(launched.actor.as_ref(), Some(by));
        let ended = (EndCause::Rotated {}, Some(by.clone()));
        assert_eq!(ends_of(&daemon, sessions[nth - 1]), [ended]);
    }
    let kinds = daemon.memory.kinds();
    let of_it = [
        "budget.reached",
        "run.started",
        "session.ended",
        "session.launched",
    ];
    let kinds = kinds.iter().map(String::as_str);
    let kinds: Vec<&str> = kinds.filter(|kind| of_it.contains(kind)).collect();
    let first = ["run.started", "budget.reached", "session.launched"];
    let next = ["session.ended", "budget.reached", "session.launched"];
    assert_eq!(kinds, [first, next, next].as_flattened());
}

/// A role that no definition has any more refuses the rotation in the words of its seam, as it refuses a launch, and ends
/// nothing: the next session could not start.
#[test]
fn a_role_that_is_gone_ends_no_session() {
    let home = Home::new("launched-rotate-role").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, _) = began(&home, &kit);
    drop(part);
    let mut seams = every_seam(home.folder());
    seams.definitions = Some(Arc::new(Refuses(true)));
    let mut part = super::super::part(seams, &kit, &Arc::default());
    daemon.start(&mut part);
    let asks = |role: &str| {
        let rotating = Rotating {
            role: Some(role.parse().expect("the name of a role")),
            ..onward(&daemon, place(&daemon, None))
        };
        rotate(&daemon, &part, &kit, rotating)
    };
    let refused = asks("baker").expect_err("no definition has the role");
    assert!(words_of(&refused).contains(WORDS), "{}", words_of(&refused));
    assert!(ends(&daemon).is_empty());
    assert_eq!(part.held(), [before]);
    asks("picker").unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
}

/// A store of bodies that keeps them in that of the writer.
struct Keeps;

impl Bodies for Keeps {
    fn keep(&self, blobs: &mut dyn Blobs, text: &str) -> io::Result<BodyRef> {
        let passed = Passed::through(&Clean, text.as_bytes().to_vec());
        let kept = blobs.put(passed.map_err(|_| io::Error::other("it does not pass"))?);
        kept.map_err(|error| io::Error::other(error.to_string()))
    }
}

/// A next session starts from a document that the store holds. Where it holds the document no longer, the rotation is
/// refused in words that say what helps, and the session before goes on.
#[test]
fn a_document_that_is_no_longer_kept_starts_no_session() {
    let home = Home::new("launched-rotate-document").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, ..) = began(&home, &kit);
    drop(part);
    let mut seams = every_seam(home.folder());
    seams.bodies = Some(Arc::new(Keeps));
    let mut part = super::super::part(seams, &kit, &Arc::default());
    daemon.start(&mut part);
    let asks = |is_kept: bool| {
        // The bodies of a job are its own in the tests, so the document is kept in the job of the rotation.
        let body = BodyRef::try_from(format!("sha256:{}", DOCUMENT)).expect("a body");
        let rotating = Rotating {
            from: StartsFrom {
                cause: RotationCause::Context,
                how: CarryHow::Handoff,
                document: Document::Stored(body.clone()),
            },
            ..onward(&daemon, place(&daemon, None))
        };
        let commands = part.commands();
        let recording = commands
            .rotate(rotating)
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        let harness_id = recording.harness_id().expect("a rotation names it");
        script(&kit, harness_id, turns(3));
        let session = recording.session().expect("a session");
        let decided = daemon.memory.run(|deciding| {
            if is_kept {
                let kept = commands.keep(deciding, HANDOFF).expect("the store");
                assert_eq!(kept.ok(), Some(body));
            }
            recording.record(deciding)
        });
        match decided.expect("the log reads") {
            Decided::Recorded { .. } => Ok(session),
            Decided::Refused(answer) => Err(answer),
        }
    };
    let refused = asks(false).expect_err("nobody knows what it would start from");
    assert_eq!(refused.status, 422);
    let words = words_of(&refused);
    assert!(words.contains("is no longer kept"), "{words}");
    assert!(ends(&daemon).is_empty());
    let mut next = None;
    daemon.within("the vault is read, and the rotation is taken", || {
        next = asks(true).ok();
        next.is_some()
    });
    let next = next.expect("a session");
    daemon.within("the next session begins", || part.held() == [next]);
    let folder = folder_of(home.folder(), next).expect("the next session is kept");
    daemon.within("it starts from the document", || replayed(&folder, HANDOFF));
}

/// A document that was kept is masked once more before it is sent: a value that came into the vault since then does not
/// reach the next session, and the log names the body that did. While the vault does not open the rotation is refused,
/// and the session before goes on.
#[test]
fn a_document_that_was_kept_is_masked_once_more_before_it_is_sent() {
    let home = Home::new("launched-rotate-masked").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, _) = began(&home, &kit);
    drop(part);
    let opens = Arc::new(AtomicBool::new(false));
    let mut seams = every_seam(home.folder());
    seams.bodies = Some(Arc::new(Keeps));
    let vault = Box::new(Locked(Arc::clone(&opens)));
    seams.sanitizer = Some(HomeSanitizer::over(vault, Arc::new(SystemClock)));
    let mut part = super::super::part(seams, &kit, &Arc::default());
    daemon.start(&mut part);
    let (handle, value) = PLANTED[0];
    let text = |secret: &str| format!("{HANDOFF} The scale is read with {secret}.");
    let commands = part.commands();
    let keeps = |text: &str| {
        let kept = daemon.memory.run(|deciding| commands.keep(deciding, text));
        kept.expect("the store").expect("it is taken")
    };
    let asks = || {
        let rotating = Rotating {
            from: StartsFrom {
                cause: RotationCause::Context,
                how: CarryHow::Handoff,
                document: Document::Stored(keeps(&text(value))),
            },
            ..onward(&daemon, place(&daemon, None))
        };
        let recording = commands
            .rotate(rotating)
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        let harness_id = recording.harness_id().expect("a rotation names it");
        script(&kit, harness_id, turns(3));
        let session = recording.session().expect("a session");
        let decided = daemon.memory.run(|deciding| {
            // The bodies of a job are its own in the tests.
            let kept = commands.keep(deciding, &text(value)).expect("the store");
            kept.expect("it is taken");
            recording.record(deciding)
        });
        match decided.expect("the log reads") {
            Decided::Recorded { .. } => Ok(session),
            Decided::Refused(answer) => Err(answer),
        }
    };
    let refused = asks().expect_err("nobody can say what it holds");
    let words = words_of(&refused);
    assert!(words.contains("could not be searched"), "{words}");
    assert!(ends(&daemon).is_empty());
    assert_eq!(part.held(), [before]);

    opens.store(true, Ordering::SeqCst);
    let mut next = None;
    daemon.within("the vault is read", || {
        next = asks().ok();
        next.is_some()
    });
    let next = next.expect("the rotation is taken");
    daemon.within("the next session begins", || part.held() == [next]);
    let folder = folder_of(home.folder(), next).expect("the next session is kept");
    let masked = text(handle);
    daemon.within("it starts from the masked document", || {
        replayed(&folder, &masked)
    });
    let launched = of_kind(&daemon, "session.launched").remove(1);
    let Data::SessionLaunched(launched) = &launched.data else {
        panic!("it is a launch");
    };
    let carried = launched.carry.as_ref().map(|carry| &carry.body);
    assert_eq!(
        carried,
        Some(&keeps(&masked)),
        "the log names what was sent"
    );
}

/// The digest of [`HANDOFF`].
const DOCUMENT: &str = "20d278ef1e830bf963dff825887f4bdc20ee58b29b675bbffffc8d3069688fdd";

/// Where the disk does not keep the launch, or the store its record, nothing of the rotation is left: no stop that a later
/// start of the daemon would do, and no launch under way that would hold the next rotation.
#[test]
fn a_rotation_that_is_not_kept_leaves_nothing_of_itself() {
    let home = Home::new("launched-rotate-unkept").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = began(&home, &kit);
    let launches = home.folder().join(LAUNCHING);
    let rotating = || onward(&daemon, place(&daemon, None));
    let nothing_is_left = |case: &str| {
        assert_eq!(left_pending(&folder), 0, "{case}");
        assert_eq!(left_launching(home.folder()), 0, "{case}");
        assert!(part.beginning().is_empty(), "{case}");
        assert!(ends(&daemon).is_empty(), "{case}");
        assert_eq!(part.held(), [before], "{case}");
    };

    // A file in the place of the folder of the launches.
    std::fs::remove_dir(&launches).expect("no launch is kept");
    std::fs::write(&launches, b"").expect("the file");
    let refused = rotate(&daemon, &part, &kit, rotating()).expect_err("the disk keeps no launch");
    assert_eq!(refused.status, 422, "{}", words_of(&refused));
    std::fs::remove_file(&launches).expect("the file");
    std::fs::create_dir(&launches).expect("the folder");
    nothing_is_left("the disk");

    let recording = part.commands().rotate(rotating());
    let recording =
        recording.unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    let empty = StoreId::new(hive_core::clock::Draw::given(at(), [21; RANDOM_BYTES]));
    let mut refusing = Refusing(MemoryStore::new(empty));
    let reader = {
        let stores = daemon.memory.0.lock().expect("the store");
        stores.written.reader()
    };
    let written = decided(&mut refusing, reader, |deciding| recording.record(deciding));
    assert!(written.is_err(), "the store takes no record");
    nothing_is_left("the store");

    let held = EndHeld::before(&folder);
    let next = rotate(&daemon, &part, &kit, rotating())
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    held.is_asked(&daemon);
    // While it waits it is known as under way, so the log holds no launch of which nobody knows that.
    assert_eq!(part.beginning(), BTreeMap::from([(next, Begins::NotYet)]));
}

/// A log that does not read says nothing of what came since a decision, so the job of the rotation fails and ends nothing.
#[test]
fn a_log_that_does_not_read_rotates_nothing() {
    let store = StoreId::new(hive_core::clock::Draw::given(at(), [23; RANDOM_BYTES]));
    let mut store = MemoryStore::new(store);
    let session = SessionId::new(at(), [8; RANDOM_BYTES]);
    for (unread, went_on) in [(false, Some(false)), (true, None)] {
        let reader = Halting {
            reader: Box::new(store.reader()),
            unread: Arc::new(AtomicBool::new(unread)),
        };
        let says = decided(&mut store, reader, |deciding| {
            Saw::default().went_on(session, &*deciding).ok()
        });
        assert_eq!(says, went_on);
    }
}
