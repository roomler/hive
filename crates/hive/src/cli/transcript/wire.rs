//! The conversation of `hive tui`, wired to the daemon: what [`Talk`] asks is done on threads of its
//! own, so that no key and no load of the cockpit waits for it.
//!
//! Each conversation that is opened has two threads. One reads its end and follows it as
//! `hive transcript --follow` does ([`follow`]): through a restart of the daemon, a transcript that
//! changed and one that is not there yet. The other answers what the view asks beside: older
//! lines, and what the event log knows of the session. Both end as the conversation is closed: its
//! stream is shut at once, so that the daemon has the place for another viewer.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::live::{EventPage, RETRY_MS};
use hive_api::contract::query::TranscriptQuery;
use hive_api::contract::transcripts::TranscriptResetReason;
use hive_api::contract::views::{One, SessionState, SessionView};
use hive_tui::transcript::hand::{Handed, Number, Places, Talk};
use hive_tui::transcript::pages::{Piece, Whose};
use hive_tui::transcript::running::Running;
use hive_tui::transcript::view::{Came, PIECE, State};

use super::super::code::Code;
use super::super::look::{Fault, Look};
use super::super::tui::stream::Stream;
use super::follow::{BACK, Follower, Given, Shows, follow, looked};
use super::{BUSY_MOST, Wanted, read};

/// What the view says of a worker that its host's session of now does not know. The API names no session
/// of a worker, so the view asks for the one that its host has now.
const EARLIER: &str = "This worker belongs to an earlier session of the agent that started it. Its conversation is not shown here.";

/// The events of a page that the state is read from: the most that the daemon gives.
const EVENTS: u32 = 1000;

/// Where what comes goes: to the cockpit, with the number of its view. It gives `false` where the
/// cockpit is gone.
pub type Hands = Arc<dyn Fn(Number, Handed) -> bool + Send + Sync>;

/// The conversation that the cockpit shows, where it shows one.
pub struct Wire {
    home: PathBuf,
    hands: Hands,
    pause: fn(Duration),
    open: Option<Open>,
}

/// A conversation that is open.
struct Open {
    held: Arc<Held>,
    asks: Sender<Talk>,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.held.close();
    }
}

/// The stream of a conversation that is open, which its closing ends from another thread.
#[derive(Default)]
struct Held(Mutex<Stands>);

/// Where the following stands.
#[derive(Default)]
struct Stands {
    closed: bool,
    stream: Option<Arc<Stream>>,
}

impl Held {
    /// Takes the stream that the following opened, or says that the conversation was closed.
    fn holds(&self, stream: &Arc<Stream>) -> bool {
        let mut stands = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !stands.closed {
            stands.stream = Some(Arc::clone(stream));
        }
        !stands.closed
    }

    fn is_closed(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).closed
    }

    fn close(&self) {
        let mut stands = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        stands.closed = true;
        if let Some(stream) = stands.stream.take() {
            stream.shut();
        }
    }
}

impl Wire {
    /// A wire of the cockpit of `home` that hands what comes to `hands`, and waits with `pause`
    /// between two tries to reach a daemon that went.
    pub fn new(home: &Path, hands: Hands, pause: fn(Duration)) -> Self {
        Self {
            home: home.to_path_buf(),
            hands,
            pause,
            open: None,
        }
    }

    /// Does what the cockpit asks.
    pub fn does(&mut self, talk: Talk) {
        match talk {
            Talk::Open(number, whose) => self.open(number, whose),
            Talk::Close => self.open = None,
            asked => {
                if let Some(open) = &self.open {
                    let _ = open.asks.send(asked);
                }
            }
        }
    }

    fn open(&mut self, number: Number, whose: Whose) {
        // The one before is closed first, so that this node takes one place of the daemon's viewers.
        self.open = None;
        let held = Arc::new(Held::default());
        let (asks, asked) = mpsc::channel();
        let to = To {
            number,
            whose,
            places: Places::default(),
            hands: Arc::clone(&self.hands),
            held: Arc::clone(&held),
        };
        let (mut follows, home, pause) = (to.clone(), self.home.clone(), self.pause);
        std::thread::spawn(move || {
            let limit = TranscriptQuery::DEFAULT;
            let wanted = Wanted { whose, limit };
            follow(&home, &wanted, Follower::owing(), &mut follows, &pause)
        });
        let home = self.home.clone();
        std::thread::spawn(move || answers(&home, whose, &asked, &to, pause));
        self.open = Some(Open { held, asks });
    }
}

/// The way of what comes to the view that has the number.
#[derive(Clone)]
struct To {
    number: Number,
    whose: Whose,
    places: Places,
    hands: Hands,
    held: Arc<Held>,
}

impl To {
    /// Hands `came` over, or gives the end of the following where nobody looks any more.
    fn hand(&self, came: Came) -> Result<(), Code> {
        if self.held.is_closed() {
            return Err(Code::Done);
        }
        let handed = self.places.hand(came);
        if (self.hands)(self.number, handed) {
            Ok(())
        } else {
            Err(Code::Done)
        }
    }
}

impl Shows for To {
    fn end(&mut self, end: &Piece) -> Result<(), Code> {
        self.hand(Came::End(end.clone()))
    }

    fn lines(&mut self, given: Given, place: Option<&TranscriptCursor>) -> Result<(), Code> {
        // The view holds lines that the follower does not know of, those before the end, so it says
        // itself where each item stands.
        self.hand(Came::More {
            items: given.lines.into_iter().map(|line| line.item).collect(),
            passed: given.passed,
            newer: place.cloned(),
            again: given.again,
        })
    }

    fn unread(&mut self, says: &str) -> Result<(), Code> {
        self.hand(Came::Unread(says.to_owned()))
    }

    fn readable(&mut self) -> Result<(), Code> {
        self.hand(Came::Readable)
    }

    fn changed(&mut self, reason: TranscriptResetReason) -> Result<(), Code> {
        self.hand(Came::Changed(reason))
    }

    fn say(&mut self, said: &str) -> Result<(), Code> {
        self.hand(if said == BACK {
            Came::Back
        } else {
            Came::Gone(said.to_owned())
        })
    }

    fn unknown(&mut self) -> Result<bool, Code> {
        if self.whose.agent.is_none() {
            return Ok(false);
        }
        self.hand(Came::Unread(EARLIER.to_owned()))?;
        Ok(true)
    }

    fn holds(&mut self, stream: &Arc<Stream>) -> bool {
        self.held.holds(stream)
    }

    fn over(&self) -> bool {
        self.held.is_closed()
    }
}

/// Answers what the view asks beside the following, one after the other, until it is closed.
fn answers(home: &Path, whose: Whose, asked: &Receiver<Talk>, to: &To, pause: fn(Duration)) {
    let mut running = Running::default();
    while let Ok(mut talk) = asked.recv() {
        // Many events ask for the state many times: one answer does for those that wait.
        while talk == Talk::State {
            match asked.try_recv() {
                Ok(next) => talk = next,
                Err(_) => break,
            }
        }
        let came = match talk {
            Talk::Older(place) => {
                let limit = u32::try_from(PIECE).unwrap_or(TranscriptQuery::MOST);
                let wanted = Wanted { whose, limit };
                let mut left = BUSY_MOST;
                let mut again = |_: &Fault| {
                    let more = left > 0 && !to.held.is_closed();
                    if more {
                        left -= 1;
                        pause(Duration::from_millis(RETRY_MS));
                    }
                    more
                };
                let read = looked(home, |look| {
                    read(look, &wanted, Some(place.clone()), &mut again)
                });
                Some(Came::Older {
                    before: place,
                    read: read.map_err(|fault| fault.sentence()),
                })
            }
            // What the log does not give is not said: the view stands without it.
            Talk::State => looked(home, |look| state(look, whose, &mut running))
                .ok()
                .map(Came::State),
            Talk::Open(..) | Talk::Close => None,
        };
        if let Some(came) = came
            && to.hand(came).is_err()
        {
            return;
        }
    }
}

/// What the event log knows of the session of `whose` now. `running` keeps the calls read before,
/// and its module says why the events are asked for by the session alone.
fn state(look: &Look<'_>, whose: Whose, running: &mut Running) -> Result<State, Fault> {
    loop {
        let mut params = vec![
            ("session", whose.session.to_string()),
            ("limit", EVENTS.to_string()),
        ];
        if let Some(after) = running.after() {
            params.push(("after", after.as_str().to_owned()));
        }
        let page: EventPage = look.get("events.list", "/v1/events", &params)?.typed;
        if !running.take(&page, whose.agent) {
            break;
        }
    }
    let (session, by_hand) = match whose.agent {
        // The state of the session is not that of its worker.
        Some(_) => (None, None),
        None => {
            let path = format!("/v1/sessions/{}", whose.session);
            let view: One<SessionView> = look.get("sessions.get", &path, &[])?.typed;
            // A launch names the placement that was chosen. One that was observed later does not say that
            // the person started the session.
            let observed = view.item.session.placement.reason().is_none();
            (
                Some((view.item.state, view.item.since)),
                if observed {
                    running.is_launched().map(|launched| !launched)
                } else {
                    Some(false)
                },
            )
        }
    };
    // A call of a session that is in no turn does not run, though its end was not seen, and one of a
    // session that waits for the person may wait with it.
    let runs = session.is_none_or(|(state, _)| state == SessionState::Running);
    Ok(State {
        session,
        tool: running.last().filter(|_| runs),
        by_hand,
    })
}

#[cfg(test)]
mod tests {
    use hive_api::contract::transcripts::VIEWERS_MOST;
    use hive_core::event::Data;
    use hive_core::strategy::examples;
    use hive_testkit::mock_api::MockApi;
    use hive_testkit::runner::home::Home;
    use serde_json::json;

    use super::super::super::client::Client;
    use super::super::super::look::fake::{self, Fake};
    use super::super::tests::{mock, session};
    use super::*;

    /// The most that a test waits for what it waits for: far past what it takes.
    const WITHIN: Duration = Duration::from_secs(60);

    /// A cockpit's side of a wire: what comes, with the number of its view.
    struct Cockpit {
        wire: Wire,
        came: Receiver<(Number, Handed)>,
    }

    impl Cockpit {
        fn over(home: &Path) -> Self {
            let (sender, came) = mpsc::channel();
            let sender = Mutex::new(sender);
            let hands: Hands = Arc::new(move |number, handed| {
                let sender = sender.lock().expect("no thread panicked");
                sender.send((number, handed)).is_ok()
            });
            // The tests wait for no time: a try follows the one before.
            let wire = Wire::new(home, hands, |_| std::thread::yield_now());
            Self { wire, came }
        }

        /// What comes next for the view `number`. What comes for another is passed over.
        fn next(&self, number: Number) -> Came {
            loop {
                match self.came.recv_timeout(WITHIN) {
                    Ok((of, handed)) if of == number => return handed.take(),
                    Ok(_) => {}
                    Err(why) => panic!("nothing came: {why}"),
                }
            }
        }

        fn open(&mut self, number: u64, whose: Whose) -> Piece {
            self.wire.does(Talk::Open(Number(number), whose));
            match self.next(Number(number)) {
                Came::End(end) => end,
                _ => panic!("the end comes first"),
            }
        }

        /// The ids of the items that the view `number` is given next.
        fn more(&self, number: u64) -> Vec<String> {
            match self.next(Number(number)) {
                Came::More { items, .. } => ids(&items),
                _ => panic!("lines come"),
            }
        }
    }

    fn ids(items: &[hive_api::contract::transcripts::TranscriptItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| item.id.as_str().to_owned())
            .collect()
    }

    fn with(name: &str, lines: u32) -> (Home, MockApi, Whose) {
        let home = Home::new(name).expect("a home");
        let mock = mock(home.folder(), lines);
        let whose = Whose {
            session: session(home.folder()),
            agent: None,
        };
        (home, mock, whose)
    }

    #[test]
    fn a_view_is_given_the_end_then_each_line_and_the_lines_before_as_it_asks() {
        let (home, mock, whose) = with("tui-talks", 112);
        let mut cockpit = Cockpit::over(home.folder());
        let end = cockpit.open(1, whose);
        assert!(end.items.len() >= 50, "{}", end.items.len());
        let place = end.older.expect("lines stand before them");
        mock.append(1);
        assert_eq!(cockpit.more(1), ["113.0"]);
        cockpit.wire.does(Talk::Older(place.clone()));
        let Came::Older { before, read } = cockpit.next(Number(1)) else {
            panic!("the lines before come");
        };
        assert_eq!(before, place);
        let read = read.expect("they read");
        let line = |id: &str| -> u32 {
            let (line, _) = id.split_once('.').expect("a line and a place");
            line.parse().expect("a line")
        };
        let last = ids(&read.items).pop().expect("an item");
        assert!(line(&last) < line(end.items[0].id.as_str()));
    }

    #[test]
    fn a_view_goes_on_through_a_restart_and_a_transcript_that_changed() {
        let (home, first, whose) = with("tui-talks-again", 3);
        let mut cockpit = Cockpit::over(home.folder());
        cockpit.open(1, whose);
        first.replace(3);
        assert!(matches!(
            cockpit.next(Number(1)),
            Came::Changed(TranscriptResetReason::Replaced)
        ));
        assert!(matches!(cockpit.next(Number(1)), Came::End(end) if end.items.len() == 2));
        drop(first);
        assert!(matches!(cockpit.next(Number(1)), Came::Gone(_)));
        // The harness wrote on, and another daemon runs.
        let _second = self::mock(home.folder(), 4);
        let mut back = false;
        loop {
            match cockpit.next(Number(1)) {
                Came::Back => back = true,
                Came::More { .. } | Came::End(_) => break,
                Came::Changed(_) => {}
                _ => panic!("the conversation goes on"),
            }
        }
        assert!(back, "that the daemon is back is said first");
    }

    #[test]
    fn a_view_that_is_closed_gives_its_place_free() {
        let (home, mock, whose) = with("tui-talks-closed", 3);
        let mut cockpit = Cockpit::over(home.folder());
        // More than the daemon follows at once, one after the other.
        let most = u64::try_from(VIEWERS_MOST).expect("a small number");
        for number in 1..=most + 4 {
            cockpit.open(number, whose);
            mock.append(1);
            // It follows: the line comes.
            cockpit.more(number);
        }
    }

    #[test]
    fn a_view_that_is_closed_while_no_daemon_runs_ends_its_threads() {
        let (home, mock, whose) = with("tui-talks-down", 3);
        let mut cockpit = Cockpit::over(home.folder());
        cockpit.open(1, whose);
        drop(mock);
        assert!(matches!(cockpit.next(Number(1)), Came::Gone(_)));
        let Cockpit { mut wire, came } = cockpit;
        wire.does(Talk::Close);
        drop(wire);
        // Each thread holds a way to the cockpit for as long as it runs.
        loop {
            match came.recv_timeout(WITHIN) {
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(why) => panic!("a thread of the closed view goes on: {why}"),
            }
        }
    }

    #[test]
    fn a_view_waits_a_busy_daemon_out_and_does_not_say_that_it_went() {
        let (home, mock, whose) = with("tui-talks-busy", 112);
        let mut cockpit = Cockpit::over(home.folder());
        mock.busy(3);
        cockpit.wire.does(Talk::Open(Number(1), whose));
        assert!(matches!(cockpit.next(Number(1)), Came::Gone(says) if says.contains("503 busy")));
        let Came::End(end) = cockpit.next(Number(1)) else {
            panic!("it is said once, and then the end comes");
        };
        assert!(matches!(cockpit.next(Number(1)), Came::Back));
        let place = end.older.expect("lines stand before them");
        for (busy, reads) in [(BUSY_MOST, true), (BUSY_MOST + 1, false)] {
            mock.busy(busy);
            cockpit.wire.does(Talk::Older(place.clone()));
            let Came::Older { read, .. } = cockpit.next(Number(1)) else {
                panic!("the lines before come, or why they do not");
            };
            assert_eq!(read.is_ok(), reads, "after {busy} refusals");
            assert!(read.err().is_none_or(|says| says.contains("503 busy")));
        }
    }

    #[test]
    fn a_worker_of_an_earlier_session_is_said_to_be_one_and_is_no_fault() {
        let (home, _mock, whose) = with("tui-talks-worker", 1);
        let mut cockpit = Cockpit::over(home.folder());
        let stranger = "019af463-8f9b-7fff-8203-040506070809";
        let whose = Whose {
            agent: Some(stranger.parse().expect("an id")),
            ..whose
        };
        cockpit.wire.does(Talk::Open(Number(1), whose));
        assert!(matches!(cockpit.next(Number(1)), Came::Unread(says) if says == EARLIER));
    }

    #[test]
    fn the_events_are_asked_for_by_the_session_alone_and_a_worker_s_calls_are_picked_here() {
        let agent = |n: u8| format!("019af463-8f9b-7{n:03}-8203-040506070809");
        let mut called = serde_json::to_value(
            (examples().into_iter())
                .find(|event| matches!(event.data, Data::ToolCalled(_)))
                .expect("an example of a call"),
        )
        .expect("an event is written");
        called["agent"] = json!(agent(1));
        let items = json!([{
            "state": "read", "cursor": "store.1", "again": false, "event": called,
            "stored_version": 1,
        }]);
        let session = "019af463-8f9b-7001-8203-040506070809";
        for (worker, runs) in [(1, true), (2, false)] {
            let whose = Whose {
                session: session.parse().expect("an id"),
                agent: Some(agent(worker).parse().expect("an id")),
            };
            let fake = Fake::new().with("/v1/events", fake::page(items.clone()));
            let look = Look::open(&fake, None).expect("the installation reads");
            let state = state(&look, whose, &mut Running::default()).expect("a state");
            assert_eq!(state.tool.is_some(), runs, "of the worker {worker}");
            // For a list that is narrowed further the daemon reads its whole log.
            assert_eq!(
                fake.asked()[1..],
                [format!("/v1/events?session={session}&limit=1000")]
            );
        }
    }

    #[test]
    fn what_the_log_knows_of_the_session_is_given() {
        let (home, _mock, whose) = with("tui-talks-state", 1);
        let mut cockpit = Cockpit::over(home.folder());
        cockpit.open(1, whose);
        cockpit.wire.does(Talk::State);
        let Came::State(state) = cockpit.next(Number(1)) else {
            panic!("the state comes");
        };
        let client = Client::find(home.folder()).expect("the server is found");
        let look = Look::open(&client, None).expect("the installation reads");
        let path = format!("/v1/sessions/{}", whose.session);
        let view: One<SessionView> = look.get("sessions.get", &path, &[]).expect("a view").typed;
        assert_eq!(state.session, Some((view.item.state, view.item.since)));
    }

    #[test]
    fn whether_the_person_started_a_session_is_read_from_the_log_and_from_the_session() {
        let launched = (examples().into_iter())
            .find(|event| matches!(event.data, Data::SessionLaunched(_)))
            .expect("an example of a launch");
        let observed = fake::session(1, (2, 3), "idle", None, None);
        let place = |name: &str| observed["session"]["placement"][name].clone();
        let chosen = json!({
            "kind": "chosen", "harness": place("harness"), "tier": "standard",
            "model": "claude-opus-4-5", "effort": "medium", "account": null,
            "node": place("node"), "workspace": place("workspace"),
            "reason": {
                "harness": { "kind": "default" }, "tier": { "kind": "default" },
                "downgraded_from": null, "account": null, "node": { "kind": "fit" },
                "workspace": { "kind": "project" },
            },
        });
        let launch = json!([{
            "state": "read", "cursor": "store.1", "again": false, "event": launched,
            "stored_version": 1,
        }]);
        let session = fake::id::<hive_core::id::SessionId>(1);
        let whose = Whose {
            session,
            agent: None,
        };
        for (events, placed, by_hand) in [
            (json!([]), None, true),
            (json!([]), Some(&chosen), false),
            // A session that Hive launched and that a hook reported since stays Hive's.
            (launch, None, false),
        ] {
            // The session of the fake is an observed one.
            let mut view = fake::session(1, (2, 3), "idle", None, None);
            if let Some(placed) = placed {
                view["session"]["placement"] = placed.clone();
            }
            let fake = Fake::new()
                .with("/v1/events", fake::page(events))
                .with(&format!("/v1/sessions/{session}"), fake::one(view));
            let look = Look::open(&fake, None).expect("the installation reads");
            let state = state(&look, whose, &mut Running::default()).expect("a state");
            assert_eq!(state.by_hand, Some(by_hand), "{placed:?}");
        }
    }
}
