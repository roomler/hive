//! What the hub holds of a session with which Hive is to go on (`hub/own.rs`): each thing that the judgement asks,
//! made by the hooks and the log as they come.

use std::sync::atomic::AtomicU64;

use hive_core::event::session::Resumed;
use hive_core::spine::EndCause;

use super::super::own::{Elsewhere, OnDisk, Open, Proof, judged};
use super::*;
use crate::daemon::watch::ran::Ran;

const RULE: &str = "look at facts_of in crates/hive/src/daemon/hub/own.rs";

/// Hive's id of the session that the harness calls `id`.
fn session_of(id: &str) -> SessionId {
    let harness = hive_claude::adapter::declaration().harness;
    SessionId::derived(
        &harness,
        None,
        &ExternalId::from_reported(id).expect("an id"),
    )
}

/// What the judgement says of the session now, whose file was last written as it ended.
fn says(hubbed: &Hubbed) -> Result<Proof, Open> {
    let facts = hubbed.hub.facts_of(session_of("s1")).expect("it started");
    let disk = OnDisk {
        length: 1,
        written: facts.last,
        elsewhere: Elsewhere::No,
    };
    judged(&facts, &disk, false)
}

const START: &str = r#","source":"startup""#;
const LEAVES: &str = r#","reason":"prompt_input_exit""#;

/// From the first hook of a session to its end, and then to the return of Hive that somebody asked for.
#[test]
fn what_the_hub_holds_of_a_session_says_when_it_may_go_on() {
    let (mut hubbed, _) = hubbed(true, None);
    let session = session_of("s1");
    assert_eq!(hubbed.hub.facts_of(session), None, "nobody started it");
    assert_eq!(hubbed.hub.known_of(session), None, "nobody started it");
    post(&mut hubbed, 0, 1, "SessionStart", START);
    assert_eq!(says(&hubbed), Err(Open::Unsaid), "no end of it: {RULE}");
    post(&mut hubbed, 20, 2, "SessionEnd", LEAVES);
    assert_eq!(says(&hubbed), Ok(Proof::ItsEnd), "{RULE}");

    let facts = hubbed.hub.facts_of(session).expect("it started");
    let end = facts.end.as_ref().map(|end| end.cause);
    assert_eq!(end, Some(EndCause::Closed {}));
    let of_it = (facts.here, facts.is_hives, facts.waits, facts.another);
    assert_eq!(of_it, (false, false, false, None), "{RULE}");
    let known = hubbed.hub.known_of(session).expect("it started");
    let started = of_kind(&hubbed, "session.started").remove(0);
    assert_eq!(serde_json::json!(known.run), started["run"]);
    assert_eq!(serde_json::json!(known.agent), started["agent"]);
    let id = known.harness_id.map(|id| id.as_str().to_owned());
    assert_eq!(id.as_deref(), Some("s1"));
    assert!(known.is_of_this_node && known.goes_on && known.lost.is_none());

    let at = Timestamp::from_unix_millis(i64::try_from(T0 + 30).expect("a time")).expect("a time");
    let person = PersonId::new(Timestamp::MIN, [0x7B; RANDOM_BYTES]);
    let goes_on = Event::new(EventFields {
        id: EventId::new(at, [9; RANDOM_BYTES]),
        at,
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: Some(known.run),
        agent: Some(known.agent),
        session: Some(session),
        turn: None,
        actor: Some(Actor::Person { person }),
        data: Data::SessionResumed(Resumed {
            rotation: None,
            placement: None,
        }),
    });
    let goes_on = serde_json::to_string(&goes_on.expect("an event")).expect("a text");
    hubbed.hub.grow(vec![goes_on]).expect("the log grows");
    let facts = hubbed.hub.facts_of(session).expect("it started");
    assert!(facts.is_hives && facts.end.is_none(), "{RULE}");
}

/// A process that a hook named runs it until the system says that it is gone.
#[test]
fn a_session_runs_while_a_process_that_a_hook_named_does() {
    let (mut hubbed, clock) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    let system = Arc::clone(&harness) as Arc<dyn Processes>;
    hubbed.hub.watch_with(system);
    post_by(&mut hubbed, 0, 1, "SessionStart", START, Some("41"));
    assert_eq!(says(&hubbed), Err(Open::Runs(41)), "{RULE}");
    harness.0.store(true, Ordering::SeqCst);
    let ran = |hubbed: &Hubbed| hubbed.hub.facts_of(session_of("s1")).map(|facts| facts.ran);
    assert_eq!(ran(&hubbed), Some(Ran::NoMore), "{RULE}");
    assert_eq!(says(&hubbed), Err(Open::JustWritten), "{RULE}");
    clock.advance(ms(60_001));
    assert_eq!(says(&hubbed), Ok(Proof::Gone), "{RULE}");
}

/// What the part of the launches says that it holds, and what it begins.
struct Holds(Option<BTreeSet<SessionId>>, BTreeMap<SessionId, Begins>);

impl Launches for Holds {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        self.1.clone()
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        self.0.clone()
    }
}

/// Nothing is started on a session that Hive holds or whose launch is under way, and nothing while nobody says what Hive
/// holds.
#[test]
fn a_session_that_hive_may_hold_is_here() {
    let own = session_of("s1");
    let none = BTreeSet::new;
    for (what, holds, here) in [
        (
            "it holds another",
            Holds(Some([session_of("s2")].into()), BTreeMap::new()),
            false,
        ),
        (
            "it holds it",
            Holds(Some([own].into()), BTreeMap::new()),
            true,
        ),
        (
            "its launch is under way",
            Holds(Some(none()), [(own, Begins::NotYet)].into()),
            true,
        ),
        ("nobody says", Holds(None, BTreeMap::new()), true),
    ] {
        let (mut hubbed, _) = hubbed(true, None);
        post(&mut hubbed, 0, 1, "SessionStart", START);
        post(&mut hubbed, 20, 2, "SessionEnd", LEAVES);
        hubbed.hub.launched_by(Arc::new(holds));
        let expected = if here {
            Err(Open::Here)
        } else {
            Ok(Proof::ItsEnd)
        };
        assert_eq!(says(&hubbed), expected, "{what}: {RULE}");
    }
}

/// Two sessions of one agent: while the other one has no end, none goes on. An end of it in the log is not enough where a
/// process of it may run or Hive holds it, as after an end that the silence or the person told.
#[test]
fn a_session_whose_agent_works_in_another_one_does_not_go_on() {
    let (mut before, _) = hubbed(true, None);
    post(&mut before, 0, 1, "SessionStart", START);
    post(&mut before, 20, 2, "SessionEnd", LEAVES);
    post_of("s2", &mut before, 40, 3, "SessionStart", START, None);
    post_of("s2", &mut before, 60, 4, "SessionEnd", LEAVES, None);
    let of = |id: &str, kind: &str| {
        let events = of_kind(&before, kind);
        let own = serde_json::json!(session_of(id));
        let event = events.into_iter().find(|event| event["session"] == own);
        event.expect("its event")
    };
    let first = of("s1", "session.started");
    let in_its_place = |mut event: Value| {
        (event["agent"], event["run"]) = (first["agent"].clone(), first["run"].clone());
        event.to_string()
    };
    let run = of_kind(&before, "run.started").remove(0).to_string();
    let agent = of_kind(&before, "agent.started").remove(0).to_string();
    let second = in_its_place(of("s2", "session.started"));
    let mut log = vec![
        run,
        agent,
        first.to_string(),
        of("s1", "session.ended").to_string(),
    ];
    let (alone, _) = hubbed_over(log.clone());
    assert_eq!(says(&alone), Ok(Proof::ItsEnd), "the premise");
    log.push(second);
    let (beside, _) = hubbed_over(log.clone());
    assert_eq!(
        says(&beside),
        Err(Open::Another(session_of("s2"))),
        "{RULE}"
    );
    log.push(in_its_place(of("s2", "session.ended")));
    let (mut over, _) = hubbed_over(log);
    let other = session_of("s2");
    let none = || Holds(Some(BTreeSet::new()), BTreeMap::new());
    over.hub.launched_by(Arc::new(none()));
    let ended = Ok(Proof::ItsEnd);
    assert_eq!(says(&over), ended, "the other one ended: {RULE}");
    let held = Holds(Some([other].into()), BTreeMap::new());
    over.hub.launched_by(Arc::new(held));
    let open = Err(Open::Another(other));
    assert_eq!(says(&over), open, "Hive holds it: {RULE}");
    over.hub.launched_by(Arc::new(none()));
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    over.hub
        .watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
    post_of("s2", &mut over, 70, 5, "SessionEnd", LEAVES, Some("41"));
    let facts = over.hub.facts_of(other).expect("it started");
    assert!(facts.end.is_some(), "the log holds an end of it");
    assert_eq!(says(&over), open, "its process may run: {RULE}");
    harness.0.store(true, Ordering::SeqCst);
    assert_eq!(says(&over), ended, "its process is gone: {RULE}");
}

/// A session that Hive launched is none to go on with, also where the router only watched or only advised: its placement
/// is then the one that was observed.
#[test]
fn a_session_that_hive_launched_is_none_to_go_on_with() {
    for level in [None, Some(Level::Shadow), Some(Level::Advise)] {
        let (mut hubbed, clock) = hubbed(true, None);
        post(&mut hubbed, 0, 1, "SessionStart", START);
        let started = of_kind(&hubbed, "session.started").remove(0);
        let mut launch = vec![launch_of(&started, clock.now())];
        launch.extend(level.map(|level| placed_of(&started, clock.now(), level)));
        hubbed.hub.grow(launch).expect("the log grows");
        post(&mut hubbed, 20, 2, "SessionEnd", LEAVES);
        let known = hubbed.hub.known_of(session_of("s1")).expect("it started");
        assert_eq!(known.placement.reason(), None, "{level:?}");
        assert!(!known.goes_on, "{level:?}: {RULE}");
    }
}

/// What the log lost is said with the number that the person gives back, and no more once they know of it.
#[test]
fn what_the_log_lost_is_said_with_its_number() {
    let (mut hubbed, _) = hubbed(true, None);
    post(&mut hubbed, 0, 1, "SessionStart", START);
    let many = Arc::new(AtomicU64::new(2));
    let counted = Arc::clone(&many);
    let lost = Lost::counted(move || counted.load(Ordering::SeqCst));
    let here = steered::Here::of(Path::new("no-such-home"));
    hubbed.hub.counts_lost(lost, &here);
    let lost = |hubbed: &Hubbed| {
        let known = hubbed.hub.known_of(session_of("s1")).expect("it started");
        known.lost
    };
    let said = lost(&hubbed).expect("two are lost");
    assert_eq!(said.shown.map(core::num::NonZeroU32::get), Some(2));
    let refused = said.refuses();
    assert_eq!(refused.parameter.as_deref(), Some("unknown_events"));
    assert!(
        refused.message.contains("for each return anew"),
        "{}",
        refused.message
    );
    many.store(0, Ordering::SeqCst);
    assert_eq!(lost(&hubbed), None);
}
