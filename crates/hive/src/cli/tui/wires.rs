//! The cockpit wired to the daemon: the loader's thread, the stream's connection, and the loop of
//! [`hive_tui::cockpit::drive`] on the caller's thread. The binary runs it on the terminal, and a
//! test on a screen of text, with the keys sent by hand.
//!
//! The start ([`start`]), in order: the narrowing (the words of `--project`, which are remembered,
//! else the choice remembered in the home), the first load on the caller's thread, so that a home
//! without a daemon ends the command with its sentence, then the loader's thread. The binary runs
//! the start before it takes the terminal, so that no load that waits stands between the person
//! and Ctrl+C: while it waits, Ctrl+C ends the command as it ends any other. Then the loop
//! ([`Started::run`]) runs at once on the terminal taken, with the keys read beside it. Every later
//! load runs on the loader's thread, every call of an extension on the caller's ([`caller`]), so that
//! it waits behind no load, every read of a route on the reader's ([`reader`]), so that a call waits
//! behind none of those either, and the stream on a thread of each connection.
//!
//! The daemon is found through `api.json` of the home alone ([`api::Asker`], [`stream::Stream`]),
//! against the mock server of the test kit as against the daemon: the join with the daemon of
//! block B14 changes no line of this file.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::{Page, ProjectView};
use hive_core::clock::Clock;
use hive_tui::cockpit::inputs::{Inputs, Post};
use hive_tui::cockpit::{self, Cockpit, Doer, Effect, Ended, Input, Reading};
use hive_tui::draw::Screen;
use hive_tui::extend::{Ask, Extension};
use hive_tui::live;
use hive_tui::load::{self, Api as _, Asked, Loaded, Stale};

use super::super::transcript::wire::{Hands, Wire};
use super::{Failed, Options, api, remember, stream};

/// What the cockpit leaves behind as it ends.
#[derive(Debug)]
pub struct Left {
    /// The names of the calls that had no answer then: the daemon may have taken each of them.
    pub unanswered: Vec<String>,
    /// What the person had to see to and had not seen, each behind the name of its call.
    pub unseen: Vec<String>,
    /// Whether the person left, or the terminal failed.
    pub ended: std::io::Result<()>,
}

/// Runs the cockpit of `home` on `screen` until it quits: the start ([`start`]), then the loop
/// ([`Started::run`]), and gives what it leaves behind. `inputs` is the channel on which the threads send what comes, and on which
/// the caller sends the keys: the binary from the terminal, a test by hand.
pub fn cockpit(
    home: &Path,
    options: &Options,
    clock: Arc<dyn Clock>,
    screen: &mut dyn Screen,
    inputs: (Post, Inputs),
) -> Result<Left, Failed> {
    let (sender, receiver) = inputs;
    Ok(start(home, options, clock, sender)?.run(screen, &receiver))
}

/// The cockpit of a home after its start, which [`Started::run`] drives.
pub struct Started {
    cockpit: Cockpit,
    effects: Vec<Effect>,
    wires: Wires,
    clock: Arc<dyn Clock>,
}

/// Starts the cockpit of `home`: the narrowing, the first load on this thread, then the threads of
/// the loader, of the caller and of the reader, which send their answers on `sender`. A home without
/// a daemon fails the start.
pub fn start(
    home: &Path,
    options: &Options,
    clock: Arc<dyn Clock>,
    sender: Post,
) -> Result<Started, Failed> {
    let mut asker = api::Asker::new(home);
    let narrowing = narrowing(home, options, &mut asker)?;
    let (mut cockpit, first) = Cockpit::new(narrowing);
    let mut last = None;
    let mut effects = Vec::new();
    for effect in first {
        match effect {
            Effect::Load { stale, narrowing } => {
                let loaded =
                    load::load(&mut asker, &narrowing, &stale, None).map_err(Failed::Asked)?;
                last = Some(loaded.clone());
                if let Some(inbox) = load::inbox(&mut asker, &narrowing, &stale, &loaded) {
                    effects.extend(cockpit.on(Input::Inbox(Box::new(inbox)), clock.now()));
                }
                effects.extend(cockpit.on(Input::Loaded(Box::new(Ok(loaded))), clock.now()));
            }
            other => effects.push(other),
        }
    }
    let (jobs, taken) = mpsc::channel();
    let answers = sender.clone();
    std::thread::Builder::new()
        .name("hive-tui-loader".to_owned())
        .spawn(move || loader(asker, last, &taken, &answers))
        .map_err(Failed::Terminal)?;
    let calls = Calls::start(home, &sender).map_err(Failed::Terminal)?;
    Ok(Started {
        cockpit,
        effects,
        wires: Wires::new(home, jobs, calls, sender),
        clock,
    })
}

impl Started {
    /// Drives the cockpit on `screen` until it quits, with what comes on `receiver`
    /// ([`hive_tui::cockpit::drive`]), and gives what it leaves behind.
    pub fn run(self, screen: &mut dyn Screen, receiver: &Inputs) -> Left {
        self.run_with(screen, receiver, hive_tui::EXTENSIONS)
    }

    /// [`Started::run`] with these extensions.
    fn run_with(
        self,
        screen: &mut dyn Screen,
        receiver: &Inputs,
        extensions: &'static [&'static dyn Extension],
    ) -> Left {
        let Self {
            mut cockpit,
            effects,
            mut wires,
            clock,
        } = self;
        let ended = cockpit::drive(
            &mut cockpit,
            effects,
            receiver,
            &*clock,
            screen,
            &mut wires,
            extensions,
        );
        drop(wires);
        Left {
            unanswered: cockpit.unanswered().to_vec(),
            unseen: cockpit.unseen(),
            ended,
        }
    }
}

/// The projects to narrow to, as [`super::narrowing`] chooses them. Only a start that is
/// narrowed, by `--project` or by a choice remembered, asks the list of projects first.
fn narrowing(home: &Path, options: &Options, asker: &mut api::Asker) -> Result<ProjectSet, Failed> {
    let narrowed =
        options.project.is_some() || remember::read(home).is_some_and(|set| !set.0.is_empty());
    if !narrowed {
        return Ok(ProjectSet::default());
    }
    super::narrowing(home, options, &projects(asker)?)
}

/// The list of projects, not narrowed.
fn projects(asker: &mut api::Asker) -> Result<Vec<ProjectView>, Failed> {
    let body = asker.get("/v1/projects").map_err(Failed::Asked)?;
    serde_json::from_slice::<Page<ProjectView>>(&body)
        .map(|page| page.items)
        .map_err(|why| Failed::Asked(Asked::Broken(format!("the list of projects: {why}"))))
}

/// A job of the loader's thread: to load what is stale.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Job {
    /// What is stale.
    pub stale: Stale,
    /// The chosen projects.
    pub narrowing: ProjectSet,
}

/// A job of the reader's thread: a route to read for a panel, an extension or a field, with the number of the read.
pub type Read = (Reading, String);

/// The way to the thread of the caller and to that of the reader. They are two, so that a stop of the person never
/// waits behind a read of which they know nothing.
pub struct Calls {
    asks: Sender<Ask>,
    reads: Sender<Read>,
    /// Set once the cockpit is left: what waits is then never sent.
    left: Arc<AtomicBool>,
}

impl Calls {
    /// Starts the two for the daemon of `home`. They send what comes on `sender`.
    fn start(home: &Path, sender: &Post) -> std::io::Result<Self> {
        let left = Arc::new(AtomicBool::new(false));
        let ((asks, asked), (reads, read)) = (mpsc::channel(), mpsc::channel());
        let (asker, answers, gone) = (api::Asker::new(home), sender.clone(), Arc::clone(&left));
        std::thread::Builder::new()
            .name("hive-tui-caller".to_owned())
            .spawn(move || caller(asker, &asked, &answers, &gone))?;
        let (asker, answers, gone) = (api::Asker::new(home), sender.clone(), Arc::clone(&left));
        std::thread::Builder::new()
            .name("hive-tui-reader".to_owned())
            .spawn(move || reader(asker, &read, &answers, &gone))?;
        Ok(Self { asks, reads, left })
    }
}

/// What the binary does for the cockpit: it sends loads to the loader and calls to the caller, holds
/// the stream's connection, and remembers the narrowing.
pub struct Wires {
    home: PathBuf,
    jobs: Sender<Job>,
    calls: Calls,
    inputs: Post,
    stream: Option<stream::Stream>,
    conversation: Wire,
}

impl Wires {
    /// The wires of the cockpit of `home`: the way to the loader, and to the caller and the reader.
    pub fn new(home: &Path, jobs: Sender<Job>, calls: Calls, inputs: Post) -> Self {
        let to = inputs.clone();
        let hands: Hands =
            Arc::new(move |number, handed| to.send(Input::Conversation(number, handed)).is_ok());
        Self {
            conversation: Wire::new(home, hands, crate::daemon::sources::pause),
            home: home.to_path_buf(),
            jobs,
            calls,
            inputs,
            stream: None,
        }
    }
}

impl Doer for Wires {
    fn act(&mut self, effect: Effect) {
        match effect {
            Effect::Load { stale, narrowing } => {
                let _ = self.jobs.send(Job { stale, narrowing });
            }
            Effect::Ask(ask) => {
                let _ = self.calls.asks.send(ask);
            }
            Effect::Read(number, target) => {
                let _ = self.calls.reads.send((number, target));
            }
            Effect::Talk(talk) => self.conversation.does(talk),
            Effect::Stream {
                connection,
                narrowing,
                after,
                last,
            } => {
                if let Some(before) = self.stream.take() {
                    before.shut();
                }
                let target = live::target(&narrowing, Some(&after));
                match stream::Stream::open(&self.home, &target, last.as_ref()) {
                    Ok((stream, reader)) => {
                        stream.follow(reader, connection, self.inputs.clone());
                        self.stream = Some(stream);
                    }
                    Err(asked) => {
                        let _ = self.inputs.ended(connection, Ended::Refused(asked));
                    }
                }
            }
            Effect::Remember(set) => {
                // A choice that cannot be kept is only not remembered.
                let _ = remember::write(&self.home, &set);
            }
            Effect::Draw | Effect::Quit => {}
        }
    }
}

impl Drop for Wires {
    /// Ends the stream's connection. The loader, the caller and the reader end with what is under way,
    /// since their channels close with the wires, and no call or read that still waited is made.
    fn drop(&mut self) {
        self.calls.left.store(true, Ordering::SeqCst);
        if let Some(stream) = self.stream.take() {
            stream.shut();
        }
    }
}

/// The loader's thread: one job at a time, until the cockpit is gone. It keeps the last answers,
/// starting from `last`, those of the first load, and merges each load into them.
pub fn loader(
    mut asker: api::Asker,
    mut last: Option<Loaded>,
    jobs: &Receiver<Job>,
    inputs: &Post,
) {
    for Job { stale, narrowing } in jobs {
        let answer = load::load(&mut asker, &narrowing, &stale, last.as_ref());
        if let Ok(loaded) = &answer {
            last = Some(loaded.clone());
            if let Some(inbox) = load::inbox(&mut asker, &narrowing, &stale, loaded)
                && inputs.send(Input::Inbox(Box::new(inbox))).is_err()
            {
                return;
            }
        }
        if inputs.send(Input::Loaded(Box::new(answer))).is_err() {
            return;
        }
    }
}

/// The reader's thread: one route at a time, in the order in which they were asked for, until the cockpit is gone.
/// What waits as the cockpit is left is not read.
pub fn reader(mut asker: api::Asker, reads: &Receiver<Read>, inputs: &Post, left: &AtomicBool) {
    for (number, target) in reads {
        if left.load(Ordering::SeqCst) {
            return;
        }
        let answer = Input::Read(number, asker.get(&target));
        if inputs.send(answer).is_err() {
            return;
        }
    }
}

/// The caller's thread: one call of an extension at a time, in the order in which they were asked for,
/// until the cockpit is gone. It says of each call that it goes to the daemon before it makes it, and
/// which event records it before it says that the daemon took it. A call that waits as the cockpit is left
/// is never made.
pub fn caller(mut asker: api::Asker, asks: &Receiver<Ask>, inputs: &Post, left: &AtomicBool) {
    for ask in asks {
        if left.load(Ordering::SeqCst) {
            return;
        }
        let what = ask.what.clone();
        if inputs.send(Input::Going { what }).is_err() {
            return;
        }
        let what = ask.what.clone();
        let answer = match asker.records(&ask) {
            Ok(Some(accepted)) => {
                let what = what.clone();
                if inputs.send(Input::Recorded { what, accepted }).is_err() {
                    return;
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(undone) => Err(undone),
        };
        if inputs.send(Input::Answered { what, answer }).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::ProofKey;
    use hive_core::clock::SimulatedClock;
    use hive_testkit::mock_api::{self, MockApi};
    use hive_testkit::runner::home::Home;
    use hive_tui::cockpit::Undone;
    use hive_tui::draw::TextScreen;
    use hive_tui::extend::Reply;
    use hive_tui::view::Selected;
    use hive_tui::view::keys::{Binding, Key};

    use super::*;
    use crate::daemon::home::write_api_file;

    /// How long the tests wait for what comes at once.
    const WAIT: Duration = Duration::from_secs(10);

    #[test]
    fn a_call_is_said_to_go_before_any_of_it_does() {
        let home = Home::new("tui-wires-going").expect("a home");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let file = ApiFile {
            api: 1,
            port: listener.local_addr().expect("an address").port(),
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        };
        write_api_file(home.folder(), &file).expect("api.json is written");
        let (calls, asks) = mpsc::channel();
        let (post, inputs) = cockpit::inputs::channel();
        calls.send(stop()).expect("taken");
        let asker = api::Asker::new(home.folder());
        // Nobody takes what is said, as the cockpit is gone: then nothing of the call goes out.
        drop(inputs);
        caller(asker, &asks, &post, &AtomicBool::new(false));
        listener.set_nonblocking(true).expect("no wait");
        assert!(listener.accept().is_err(), "the call went to the daemon");
    }

    /// An extension that stops on `z`, with no question.
    struct Stops;

    impl Extension for Stops {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(
            &self,
            key: Key,
            _: Option<&Selected>,
            _: &hive_tui::page::Page,
        ) -> Option<Reply> {
            (key == Key::Char('z')).then(|| Reply::Ask(stop()))
        }
    }

    /// What a cockpit over the mock hands on as it is left, in a window of this size, after
    /// `posted` came in.
    fn left(home: &str, size: (u16, u16), posted: Vec<Input>) -> Left {
        let home = Home::new(home).expect("a home");
        let mut options = mock_api::Options::new(
            mock_api::logs().join("seed"),
            home.folder().to_path_buf(),
            mock_api::draw(),
        );
        options.request = WAIT;
        let _server = MockApi::start(options).expect("the mock server starts");
        let (post, inputs) = cockpit::inputs::channel();
        let at = "2026-12-06T10:00:00.000Z".parse().expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let started = start(home.folder(), &Options::default(), clock, post.clone());
        let Ok(started) = started else {
            panic!("the cockpit starts")
        };
        for input in posted {
            post.send(input).expect("taken");
        }
        let left = started.run_with(&mut TextScreen::new(size.0, size.1), &inputs, &[&Stops]);
        assert!(left.ended.is_ok());
        left
    }

    #[test]
    fn a_cockpit_that_is_left_hands_on_the_calls_that_had_no_answer_and_what_was_not_seen() {
        let at = "2026-12-06T10:00:00.000Z".parse().expect("a time");
        let key = |key| Input::Key(Key::Char(key), at);
        // The keys come before every answer to the call that the first of them makes.
        let keys = vec![key('z'), key('q'), key('q')];
        let handed = left("tui-wires-left", (120, 40), keys);
        assert_eq!(handed.unanswered, [stop().what]);
        assert!(handed.unseen.is_empty());

        // A window too small for the page shows no words of a call.
        let refused = Input::Answered {
            what: stop().what,
            answer: Err(Undone::Refused(422, "No.".to_owned())),
        };
        let handed = left(
            "tui-wires-unseen",
            (60, 10),
            vec![refused, key('q'), key('q')],
        );
        assert!(handed.unanswered.is_empty());
        assert_eq!(handed.unseen, ["stop of reviewer: Refused. No."]);
    }

    #[test]
    fn a_read_of_a_panel_brings_the_body_of_the_route() {
        let home = Home::new("tui-wires-read").expect("a home");
        let mut options = mock_api::Options::new(
            mock_api::logs().join("seed"),
            home.folder().to_path_buf(),
            mock_api::draw(),
        );
        options.request = WAIT;
        let _server = MockApi::start(options).expect("the mock server starts");
        let (requests, asks) = mpsc::channel();
        let (post, inputs) = cockpit::inputs::channel();
        for (number, target) in [(1, "/v1/inbox/rules/declared"), (2, "/v1/invented")] {
            let read = (Reading(number), target.to_owned());
            requests.send(read).expect("taken");
        }
        drop(requests);
        let asker = api::Asker::new(home.folder());
        reader(asker, &asks, &post, &AtomicBool::new(false));
        let Ok(Input::Read(Reading(1), Ok(body))) = inputs.recv_timeout(WAIT) else {
            panic!("the route is read")
        };
        let body: serde_json::Value = serde_json::from_slice(&body).expect("JSON");
        assert!(body["item"]["rules"].is_array(), "{body}");
        assert!(matches!(
            inputs.recv_timeout(WAIT),
            Ok(Input::Read(
                Reading(2),
                Err(Asked::Refused { status: 404, .. })
            ))
        ));
    }

    /// The daemon of the test takes each request and answers none, so the read stands while the call goes out.
    #[test]
    fn a_call_goes_out_while_a_read_waits_for_its_answer() {
        let home = Home::new("tui-wires-beside").expect("a home");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let file = ApiFile {
            api: 1,
            port: listener.local_addr().expect("an address").port(),
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        };
        write_api_file(home.folder(), &file).expect("api.json is written");
        let (came, comes) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.expect("a connection");
                let mut line = String::new();
                let mut reads = std::io::BufReader::new(stream);
                std::io::BufRead::read_line(&mut reads, &mut line).expect("a line");
                // One that only looks whether somebody listens says nothing.
                if line.is_empty() {
                    continue;
                }
                // The connection stays open for as long as somebody holds it.
                if came.send((line, reads)).is_err() {
                    return;
                }
            }
        });
        let (post, _inputs) = cockpit::inputs::channel();
        let calls = Calls::start(home.folder(), &post).expect("the threads start");
        let read = (Reading(1), "/v1/invented".to_owned());
        calls.reads.send(read).expect("taken");
        let (line, _held) = comes.recv_timeout(WAIT).expect("the read goes out");
        assert!(line.starts_with("GET /v1/invented"), "{line}");
        calls.asks.send(stop()).expect("taken");
        let (line, _held) = comes.recv_timeout(WAIT).expect("the call goes out");
        assert!(line.starts_with("POST "), "{line}");
        calls.left.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_command_that_the_daemon_took_is_said_to_be_recorded_before_it_is_said_to_be_answered() {
        let home = Home::new("tui-wires-recorded").expect("a home");
        let mut options = mock_api::Options::new(
            mock_api::logs().join("seed"),
            home.folder().to_path_buf(),
            mock_api::draw(),
        );
        options.request = WAIT;
        let _server = MockApi::start(options).expect("the mock server starts");
        let mut asker = api::Asker::new(home.folder());
        let inbox = asker.get("/v1/inbox").expect("the inbox is read");
        let inbox: serde_json::Value = serde_json::from_slice(&inbox).expect("JSON");
        let items = inbox["items"].as_array().expect("items");
        let open = items.iter().find(|item| item["state"] == "open");
        let item = open.expect("an open item")["item"].as_str().expect("an id");
        let answer = Ask {
            what: "the answer".to_owned(),
            method: "POST",
            target: format!("/v1/inbox/{item}/answer"),
            body: br#"{"choice":0,"text":null,"seen":null}"#.to_vec(),
        };
        let (requests, asks) = mpsc::channel();
        let (post, inputs) = cockpit::inputs::channel();
        for ask in [answer.clone(), stop()] {
            requests.send(ask).expect("taken");
        }
        drop(requests);
        caller(asker, &asks, &post, &AtomicBool::new(false));
        drop(post);
        let came: Vec<Input> = core::iter::from_fn(|| inputs.recv_timeout(WAIT).ok()).collect();
        let [
            Input::Going { .. },
            Input::Recorded { what, accepted },
            Input::Answered { answer: Ok(()), .. },
            // One that was not taken is recorded by no event.
            Input::Going { .. },
            Input::Answered { answer: Err(_), .. },
        ] = &came[..]
        else {
            panic!("{} inputs came", came.len())
        };
        assert_eq!(*what, answer.what);
        // The mock server names the id of the command as the event that records it.
        assert_eq!(accepted.event.to_string(), accepted.command.0.to_string());
    }

    fn stop() -> Ask {
        Ask {
            what: "stop of reviewer".to_owned(),
            method: "POST",
            target: "/v1/invented/one/stop".to_owned(),
            body: Vec::new(),
        }
    }

    #[test]
    fn a_call_waits_behind_no_load_and_none_is_made_once_the_cockpit_is_left() {
        let home = Home::new("tui-wires-calls").expect("a home");
        let (jobs, loads) = mpsc::channel();
        let (calls, asks) = mpsc::channel();
        let left = Arc::new(AtomicBool::new(false));
        let (post, inputs) = cockpit::inputs::channel();
        let (reads, read) = mpsc::channel();
        let ways = Calls {
            asks: calls.clone(),
            reads: reads.clone(),
            left: Arc::clone(&left),
        };
        let mut wires = Wires::new(home.folder(), jobs, ways, post.clone());
        // The loader takes no job here, as one whose load hangs.
        wires.act(Effect::Load {
            stale: Stale::all(),
            narrowing: ProjectSet::default(),
        });
        wires.act(Effect::Ask(stop()));
        wires.act(Effect::Ask(stop()));
        let (gone, asker) = (Arc::clone(&left), api::Asker::new(home.folder()));
        let sends = post.clone();
        let made = std::thread::spawn(move || caller(asker, &asks, &sends, &gone));
        let (gone, asker) = (Arc::clone(&left), api::Asker::new(home.folder()));
        let is_read = std::thread::spawn(move || reader(asker, &read, &post, &gone));
        for _ in 0..2 {
            let going = inputs.recv_timeout(WAIT);
            assert!(matches!(going, Ok(Input::Going { what }) if what == stop().what));
            let answered = inputs.recv_timeout(WAIT);
            assert!(matches!(
                answered,
                Ok(Input::Answered {
                    answer: Err(Undone::NotSent(_)),
                    ..
                })
            ));
        }
        wires.act(Effect::Read(Reading(7), "/v1/invented".to_owned()));
        assert!(matches!(
            inputs.recv_timeout(WAIT),
            Ok(Input::Read(Reading(7), Err(Asked::NoDaemon)))
        ));
        assert!(loads.try_recv().is_ok(), "the load still waits");

        drop(wires);
        calls.send(stop()).expect("the caller still listens");
        let read = (Reading(8), "/v1/invented".to_owned());
        reads.send(read).expect("the reader still listens");
        // The end of the ways ends a thread that did this one, so that the test fails and does not hang.
        drop((calls, reads));
        made.join().expect("the caller ends");
        is_read.join().expect("the reader ends");
        assert!(inputs.try_recv().is_err(), "nothing goes after the end");
    }
}
