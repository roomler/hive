//! `hive events --follow`: the live stream, printed as it comes, through a daemon that restarts and
//! into a pipe that may close.
//!
//! The reading is the terminal cockpit's (B16's D8): the connection of `cli/tui/stream.rs`, opened
//! with the token and a fresh nonce of `api.json`, and `hive_tui::live::Reader`, which holds the
//! answer to its proof, takes the body apart and reads each frame. What this module adds is
//! [`Follower`], which decides what each frame and each end of a connection does, with no socket
//! and no clock, so that a test drives it frame by frame, and [`follow`], which does what it
//! decides.
//!
//! - **The start.** The stream starts after `--after` where it is given, and after the newest event
//!   otherwise. A daemon that cannot be reached at the start ends the command with 3, and a stream
//!   that the daemon refuses at the start ends it with the code of its status. The reader of a stream
//!   gives the status of a refusal and not its problem, so a page of the log is asked for once, and
//!   where that is refused with the same status, the words of its problem are said, as `hive events`
//!   says them ([`why`]).
//! - **The frames.** An item is printed. `caught_up` and `reset` move the place of the follower;
//!   with `--json` they are printed as their frames, and in text a `reset` says on the standard
//!   error that the log did not know the cursor and that the stream goes on after its newest event.
//!   `retry`, the first frame of every connection, says that the connection opened ([`Step::Opened`]),
//!   and it and `: alive` print nothing. A frame of a later revision is passed over. The place is
//!   the cursor of the last frame that carried one, `caught_up` and `reset` among them (B05's note),
//!   and every connection sends it as `Last-Event-ID`, the first one too, whose place is `--after`.
//! - **A daemon that stops or restarts.** Once a stream was open, an end that passes is no end of
//!   the command: a closed connection, silence, a server that is not the daemon of the home, a
//!   daemon that runs and opened no port yet, and a refusal of `503`, at the stream or at the
//!   installation. The follower says once on the standard
//!   error that the daemon went, waits [`RETRY_MS`], finds the daemon
//!   again through `api.json`, since a restart draws a new token and a new port, reads its
//!   installation first, as every look does, and asks again after its place. A daemon that is back
//!   says so once. A restart keeps the log, so nothing is missed and nothing comes twice: an item
//!   that comes `again` takes the place of the one of its id, as the contract says. A log that was
//!   replaced is a `reset`. Any other refusal would come again, and ends the command with the code
//!   of its status, said once ([`Ended::code`], [`Fault::code`]): a daemon that is back with
//!   another major version of the API ends it with 5, a run that a restarted daemon does not know
//!   with 4, and a stream that does not read ends it with 1, since asking again would read the
//!   same.
//! - **A pipe that closes.** The next write gives `Gone::Closed`: the connection is shut, nothing
//!   more is written, and the command ends with 0. It notices at its next write, so a follower whose
//!   reader went ends at the next event that it would print.
//! - **Each line goes out at once**: the output is flushed after each line.
//! - **Ctrl-C** ends the process as the system ends it. Nothing is left to undo.

use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use hive_api::contract::cursor::Cursor;
use hive_api::contract::live::Frame;
use hive_tui::cockpit::Connection;
use hive_tui::cockpit::inputs::Gone as Dropped;
use hive_tui::live::{Broken, Got, PATH};
use hive_tui::load::Asked;
use serde_json::json;

use super::super::client::Client;
use super::super::code::Code;
use super::super::look::{self, Fault, Look};
use super::super::out::text::printable;
use super::super::out::{Gone, Out};
use super::super::tui::stream::{Sink, Stream};

/// The wait before the follower asks again, the `retry` of the contract.
pub use hive_api::contract::live::RETRY_MS;

/// What the follower says once where a stream that was open ended.
pub const GONE: &str = "The daemon went: the events go on once it is back.";

/// What the follower says once where the daemon is back after it went.
pub const BACK: &str = "The daemon is back: the events go on after the last one taken.";

/// What the follower says in text where the daemon did not know its place.
pub const RESET: &str = "The daemon does not know the cursor of the last event taken: the events go on after its newest event, and what came between is not shown.";

/// How a connection of the stream ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The daemon closed it, or stopped, or the connection broke.
    Closed,
    /// Nothing came for twice the silence of the contract: the daemon is taken for gone.
    Silent,
    /// The daemon refused the stream with this status.
    Refused(u16),
    /// The answer did not carry the proof of its nonce: the server is not the daemon of the home.
    NotTheDaemon,
    /// What came is not the stream of the contract, for this reason.
    Broken(String),
}

impl Ended {
    /// The end of a connection as the reader of the cockpit says it.
    pub fn of(how: hive_tui::cockpit::Ended) -> Self {
        use hive_tui::cockpit::Ended as How;
        match how {
            How::Closed | How::Refused(_) => Self::Closed,
            How::Silent => Self::Silent,
            How::Broken(Broken::NotProven) => Self::NotTheDaemon,
            How::Broken(Broken::Status(status)) => Self::Refused(status),
            How::Broken(Broken::NotAStream) => {
                Self::Broken("its answer is no stream of events".to_owned())
            }
            How::Broken(Broken::Coding(coding)) => Self::Broken(format!(
                "it sends the stream in the coding \"{}\"",
                printable(&coding)
            )),
            How::Broken(Broken::Chunk(why)) => Self::Broken(printable(&why).into_owned()),
            How::Broken(Broken::TooLong) => Self::Broken("a frame is too long".to_owned()),
            How::Broken(Broken::Frame(bad)) => {
                Self::Broken(printable(&bad.to_string()).into_owned())
            }
        }
    }

    /// The code that a stream ending so at the start ends the command with: 3 where no daemon
    /// answered it, the code of its status where the daemon refused it, and 1 where it does not
    /// read.
    pub fn code(&self) -> Code {
        match self {
            Self::Closed | Self::Silent | Self::NotTheDaemon => Code::NoDaemon,
            Self::Refused(400) => Code::Words,
            Self::Refused(404 | 410) => Code::NotThere,
            Self::Refused(501) => Code::Version,
            Self::Refused(_) | Self::Broken(_) => Code::Failed,
        }
    }

    /// The sentence that says it, after `hive events: `.
    pub fn sentence(&self) -> String {
        match self {
            Self::Closed => "The daemon closed the stream before it opened.".to_owned(),
            Self::Silent => "The daemon sent nothing on the stream, not even a sign of life.".to_owned(),
            Self::Refused(status) => format!("The daemon refused the stream with {status}."),
            Self::NotTheDaemon => "The server at the port of api.json is not the daemon of this home: its answer does not carry the proof of api.json.".to_owned(),
            Self::Broken(why) => format!("The stream of the daemon does not read: {why}."),
        }
    }

    /// Whether a follower whose stream was open waits it out and asks again: an end that passes, a
    /// closed connection, silence, a server that is not the daemon, and a refusal of `503`. Any
    /// other refusal would come again, and a stream that does not read would read the same.
    fn waited_out(&self) -> bool {
        matches!(
            self,
            Self::Closed | Self::Silent | Self::NotTheDaemon | Self::Refused(503)
        )
    }
}

/// What happened, for the follower.
#[derive(Debug)]
pub enum Step {
    /// A connection was opened and proved its nonce: its first frame, `retry`, came.
    Opened,
    /// A connection could not be opened.
    NotOpened(Fault),
    /// A frame came.
    Frame(Frame),
    /// The connection ended.
    Ended(Ended),
    /// The daemon refused the stream, and this fault holds the problem that says why.
    Refused(Ended, Fault),
    /// A line could not be written because the reader of the output went.
    OutputClosed,
}

/// What the follower does next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Do {
    /// Prints a frame: an item in text, or the frame as one line of JSON.
    Print(Box<Frame>),
    /// Says one line on the standard error, after `hive events: `.
    Say(String),
    /// Waits [`RETRY_MS`] and connects again, after the cursor, where there is one.
    Again(Option<Cursor>),
    /// Ends the command.
    End(Code),
}

/// The state of a follower.
#[derive(Clone, Debug)]
pub struct Follower {
    /// The cursor of the last frame that carried one, or `--after` before the first.
    place: Option<Cursor>,
    /// Whether a connection was ever opened.
    opened: bool,
    /// Whether it said that the daemon went, and not yet that it is back.
    gone: bool,
    /// Whether it prints JSON.
    json: bool,
}

impl Follower {
    /// A follower that starts after `after`, or after the newest event.
    pub fn new(after: Option<Cursor>, json: bool) -> Self {
        Self {
            place: after,
            opened: false,
            gone: false,
            json,
        }
    }

    /// Its place: the cursor that the next connection sends as `Last-Event-ID`.
    pub fn place(&self) -> Option<&Cursor> {
        self.place.as_ref()
    }

    /// Whether it prints JSON.
    pub fn json(&self) -> bool {
        self.json
    }

    /// What it does on `step`.
    pub fn on(&mut self, step: Step) -> Vec<Do> {
        match step {
            Step::Opened => {
                self.opened = true;
                if std::mem::take(&mut self.gone) {
                    vec![Do::Say(BACK.to_owned())]
                } else {
                    Vec::new()
                }
            }
            Step::NotOpened(fault) => {
                let waited_out = matches!(
                    fault,
                    Fault::NoDaemon { .. }
                        | Fault::NotTheDaemon { .. }
                        | Fault::NoPort { .. }
                        | Fault::Silent { .. }
                        | Fault::Io(_)
                        | Fault::Refused { status: 503, .. }
                );
                self.lost(waited_out, fault.code(), fault.sentence())
            }
            Step::Ended(ended) => self.lost(ended.waited_out(), ended.code(), ended.sentence()),
            Step::Refused(ended, fault) => {
                self.lost(ended.waited_out(), ended.code(), fault.sentence())
            }
            Step::Frame(frame) => self.frame(frame),
            Step::OutputClosed => vec![Do::End(Code::Done)],
        }
    }

    /// Whether it ends at `ended`, and so says why.
    fn ends_at(&self, ended: &Ended) -> bool {
        !self.opened || !ended.waited_out()
    }

    /// What it does where a connection was not opened or ended: before any was open, or for an
    /// end that is not waited out, it says why and ends; else it says once that the daemon went,
    /// and asks again after its place.
    fn lost(&mut self, waited_out: bool, code: Code, sentence: String) -> Vec<Do> {
        if !self.opened || !waited_out {
            return vec![Do::Say(sentence), Do::End(code)];
        }
        let mut done = Vec::new();
        if !self.gone {
            self.gone = true;
            done.push(Do::Say(GONE.to_owned()));
        }
        done.push(Do::Again(self.place.clone()));
        done
    }

    /// What it does with a frame.
    fn frame(&mut self, frame: Frame) -> Vec<Do> {
        let (cursor, printed) = match &frame {
            Frame::Event(item) => (Some(item.cursor()), true),
            Frame::CaughtUp(caught_up) => (Some(&caught_up.cursor), self.json),
            Frame::Reset(reset) => (Some(&reset.cursor), self.json),
            Frame::Retry | Frame::Alive => (None, false),
        };
        if let Some(cursor) = cursor {
            self.place = Some(cursor.clone());
        }
        let mut done = Vec::new();
        if matches!(frame, Frame::Reset(_)) && !self.json {
            done.push(Do::Say(RESET.to_owned()));
        }
        if printed {
            done.push(Do::Print(Box::new(frame)));
        }
        done
    }
}

/// What the thread of a connection hands the follower.
enum Came {
    /// The frames of one read.
    Frames(Vec<Got>),
    /// How the connection ended.
    Ended(hive_tui::cockpit::Ended),
}

/// The sink of the thread of a connection: a channel to the follower.
struct Post(Sender<Came>);

impl Sink for Post {
    fn frames(&self, _: Connection, frames: Vec<Got>) -> Result<(), Dropped> {
        self.0.send(Came::Frames(frames)).map_err(|_| Dropped)
    }

    fn ended(&self, _: Connection, how: hive_tui::cockpit::Ended) -> Result<(), Dropped> {
        self.0.send(Came::Ended(how)).map_err(|_| Dropped)
    }
}

/// Where the follower goes after what it did.
enum Next {
    /// On with the connection.
    On,
    /// To a connection again, after the wait.
    Again,
    /// To the end of the command, with this code.
    End(Code),
}

/// Follows the stream of the daemon of `home` at `target`, as `follower` decides, printing to
/// `out` and saying to `errors`, and waits with `pause` between two connections: the daemon's
/// own pause of a command line (`daemon::sources::pause`) for the command, and a wait that a test
/// holds in a test. It gives the code that the command ends
/// with: it ends only where the output closed, where the stream cannot go on, or where the system
/// ends the process.
pub fn follow(
    home: &Path,
    target: &str,
    mut follower: Follower,
    out: &mut Out<'_>,
    errors: &mut dyn Write,
    pause: &dyn Fn(Duration),
) -> Code {
    let mut number = 0_u64;
    loop {
        number += 1;
        // A connection after the first finds the daemon again and reads its installation first, as
        // every look does: a daemon that restarted may speak another version of the API.
        let found = if number == 1 {
            Ok(())
        } else {
            installation(home)
        };
        let opened = found.and_then(|()| {
            Stream::open(home, target, follower.place()).map_err(|asked| fault_of(home, asked))
        });
        let next = match opened {
            Err(fault) => act(&mut follower, Step::NotOpened(fault), out, errors),
            Ok((stream, reader)) => {
                let (sender, came) = mpsc::channel();
                let thread = stream.follow(reader, Connection(number), Post(sender));
                let next = take((home, target), &mut follower, &came, out, errors);
                stream.shut();
                if matches!(next, Next::Again) {
                    // The thread said how its connection ended, which is the last that it does.
                    let _ = thread.join();
                }
                next
            }
        };
        match next {
            Next::End(code) => return code,
            Next::Again | Next::On => pause(Duration::from_millis(RETRY_MS)),
        }
    }
}

/// Takes what the thread of a connection to `of`, a home and the target of its stream, hands on, until the
/// follower goes elsewhere.
fn take(
    (home, target): (&Path, &str),
    follower: &mut Follower,
    came: &mpsc::Receiver<Came>,
    out: &mut Out<'_>,
    errors: &mut dyn Write,
) -> Next {
    // A thread that ends says how, so the channel closes only after that.
    while let Ok(came) = came.recv() {
        let steps: Vec<Step> = match came {
            Came::Frames(frames) => frames
                .into_iter()
                .filter_map(|got| match got {
                    Got::Frame(Frame::Retry) => Some(Step::Opened),
                    Got::Frame(frame) => Some(Step::Frame(frame)),
                    Got::Later => None,
                })
                .collect(),
            Came::Ended(how) => {
                let ended = Ended::of(how);
                vec![if follower.ends_at(&ended) {
                    why(home, target, ended)
                } else {
                    Step::Ended(ended)
                }]
            }
        };
        for step in steps {
            match act(follower, step, out, errors) {
                Next::On => {}
                next => return next,
            }
        }
    }
    act(follower, Step::Ended(Ended::Closed), out, errors)
}

/// The end of a connection to the stream at `target`. Where the daemon refused it, one event of the log is
/// asked for, narrowed as the stream is: a refusal of the same status holds the problem, and any other answer
/// leaves the end as it came.
pub(super) fn why(home: &Path, target: &str, ended: Ended) -> Step {
    let (Ended::Refused(refused), Some(narrowed)) = (&ended, target.strip_prefix(PATH)) else {
        return Step::Ended(ended);
    };
    let one = match narrowed.strip_prefix('?') {
        Some(narrowed) => format!("/v1/events?{narrowed}&limit=1"),
        None => "/v1/events?limit=1".to_owned(),
    };
    let asked = Client::find(home)
        .map_err(|error| look::found(home, &error))
        .and_then(|client| Look::open(&client, None)?.ask("events.list", &one));
    match asked {
        Err(fault) if matches!(&fault, Fault::Refused { status, .. } if status == refused) => {
            Step::Refused(ended, fault)
        }
        _ => Step::Ended(ended),
    }
}

/// Does what the follower decides on `step`, and says where it goes then.
fn act(follower: &mut Follower, step: Step, out: &mut Out<'_>, errors: &mut dyn Write) -> Next {
    let mut done = follower.on(step);
    let mut at = 0;
    while let Some(one) = done.get(at).cloned() {
        at += 1;
        match one {
            Do::Print(frame) => match print(out, &frame, follower.json()) {
                Ok(()) => {}
                Err(Gone::Closed) => {
                    done = follower.on(Step::OutputClosed);
                    at = 0;
                }
                Err(Gone::Broken(error)) => {
                    let _ = writeln!(
                        errors,
                        "hive events: The output could not be written: {}.",
                        printable(&error.to_string())
                    );
                    return Next::End(Code::Failed);
                }
            },
            Do::Say(sentence) => {
                let _ = writeln!(errors, "hive events: {sentence}");
            }
            Do::Again(_) => return Next::Again,
            Do::End(code) => return Next::End(code),
        }
    }
    Next::On
}

/// Prints one frame: an item as its line in text, and with `json` every frame that carries data as
/// one line, `{"data":<data>,"frame":"<event>"}`, each `data` by the schema of its frame.
fn print(out: &mut Out<'_>, frame: &Frame, json: bool) -> Result<(), Gone> {
    if json {
        let (name, data) = match frame {
            Frame::Event(item) => ("event", serde_json::to_value(item)),
            Frame::CaughtUp(caught_up) => ("caught_up", serde_json::to_value(caught_up)),
            Frame::Reset(reset) => ("reset", serde_json::to_value(reset)),
            Frame::Retry | Frame::Alive => return Ok(()),
        };
        let data = data.map_err(|error| Gone::Broken(io::Error::other(error)))?;
        out.json(&json!({ "frame": name, "data": data }))?;
    } else if let Frame::Event(item) = frame {
        out.text(&format!("{}\n", super::line(item)))?;
    }
    out.flush()
}

/// Finds the daemon of `home` again and reads its installation, as a look opens.
fn installation(home: &Path) -> Result<(), Fault> {
    let client = Client::find(home).map_err(|error| look::found(home, &error))?;
    Look::open(&client, None).map(drop)
}

/// The fault of a connection of the stream that was not opened.
fn fault_of(home: &Path, asked: Asked) -> Fault {
    match asked {
        Asked::NoDaemon => Fault::NoDaemon {
            home: home.to_owned(),
        },
        Asked::NotOwn(why) => Fault::NotOwn {
            home: home.to_owned(),
            why,
        },
        Asked::NotTheDaemon { port } => Fault::NotTheDaemon { port },
        Asked::Refused { status, title } => Fault::Io(io::Error::other(format!(
            "the daemon refused with {status}: {title}"
        ))),
        Asked::Broken(why) => Fault::Io(io::Error::other(why)),
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::cursor::AnyUuid;
    use hive_api::contract::live::{CaughtUp, EventItem, Reset, ResetReason};

    use super::*;

    fn cursor(n: u32) -> Cursor {
        Cursor::of("store", &n.to_string()).expect("a cursor of the grammar")
    }

    fn item(n: u32) -> Frame {
        Frame::Event(EventItem::left(
            cursor(n),
            format!("00000000-0000-4000-8000-{n:012x}")
                .parse::<AnyUuid>()
                .expect("a uuid"),
        ))
    }

    /// A follower in text that opened a connection.
    fn opened(json: bool) -> Follower {
        let mut follower = Follower::new(None, json);
        assert_eq!(
            follower.on(Step::Opened),
            Vec::new(),
            "an open at the start says nothing"
        );
        follower
    }

    #[test]
    fn an_item_is_printed_and_moves_the_place() {
        for json in [false, true] {
            let mut follower = opened(json);
            assert_eq!(
                follower.on(Step::Frame(item(1))),
                vec![Do::Print(Box::new(item(1)))]
            );
            assert_eq!(follower.place(), Some(&cursor(1)));
            let caught_up = Frame::CaughtUp(CaughtUp {
                cursor: cursor(2),
                narrowed: None,
            });
            let printed = follower.on(Step::Frame(caught_up.clone()));
            assert_eq!(
                printed,
                if json {
                    vec![Do::Print(Box::new(caught_up))]
                } else {
                    Vec::new()
                },
                "caught_up is printed in JSON alone"
            );
            assert_eq!(
                follower.place(),
                Some(&cursor(2)),
                "caught_up moves the place"
            );
            for quiet in [Frame::Alive, Frame::Retry] {
                assert_eq!(follower.on(Step::Frame(quiet)), Vec::new());
            }
            assert_eq!(
                follower.place(),
                Some(&cursor(2)),
                "retry and alive move nothing"
            );
        }
    }

    #[test]
    fn a_reset_is_said_on_the_standard_error_and_moves_the_place() {
        let reset = Frame::Reset(Reset {
            reason: ResetReason::CursorUnknown,
            cursor: cursor(9),
        });
        let mut text = Follower::new(Some(cursor(3)), false);
        let _ = text.on(Step::Opened);
        assert_eq!(
            text.on(Step::Frame(reset.clone())),
            vec![Do::Say(RESET.to_owned())]
        );
        assert_eq!(text.place(), Some(&cursor(9)));
        let mut json = Follower::new(Some(cursor(3)), true);
        let _ = json.on(Step::Opened);
        assert_eq!(
            json.on(Step::Frame(reset.clone())),
            vec![Do::Print(Box::new(reset))],
            "in JSON the reset is a frame of the output"
        );
        assert_eq!(json.place(), Some(&cursor(9)));
    }

    #[test]
    fn an_end_after_an_open_says_gone_once_and_asks_again_after_the_place() {
        let mut follower = Follower::new(Some(cursor(1)), false);
        assert_eq!(
            follower.place(),
            Some(&cursor(1)),
            "the place starts at --after"
        );
        let _ = follower.on(Step::Opened);
        let _ = follower.on(Step::Frame(item(4)));
        assert_eq!(
            follower.on(Step::Ended(Ended::Closed)),
            vec![Do::Say(GONE.to_owned()), Do::Again(Some(cursor(4)))]
        );
        for again in [
            Step::NotOpened(Fault::NoDaemon {
                home: std::path::PathBuf::from("home"),
            }),
            Step::NotOpened(Fault::NotTheDaemon { port: 9 }),
            Step::Ended(Ended::Silent),
            Step::Ended(Ended::Refused(503)),
            Step::Ended(Ended::NotTheDaemon),
        ] {
            assert_eq!(
                follower.on(again),
                vec![Do::Again(Some(cursor(4)))],
                "the daemon is said gone once, and asked again after the place"
            );
        }
        assert_eq!(
            follower.on(Step::Ended(Ended::Broken("a frame".to_owned()))),
            vec![
                Do::Say(Ended::Broken("a frame".to_owned()).sentence()),
                Do::End(Code::Failed)
            ],
            "a stream that does not read would read the same again"
        );
    }

    #[test]
    fn a_refusal_that_would_come_again_ends_the_follow_with_its_code_said_once() {
        for (status, code) in [
            (400, Code::Words),
            (401, Code::Failed),
            (403, Code::Failed),
            (404, Code::NotThere),
            (410, Code::NotThere),
            (500, Code::Failed),
            (501, Code::Version),
        ] {
            let mut follower = opened(false);
            let _ = follower.on(Step::Frame(item(1)));
            let ended = Ended::Refused(status);
            assert_eq!(
                follower.on(Step::Ended(ended.clone())),
                vec![Do::Say(ended.sentence()), Do::End(code)],
                "a refusal of {status} after an open"
            );
            // The same after the daemon went, where the installation of a daemon that is back
            // is refused.
            let mut follower = opened(false);
            let _ = follower.on(Step::Ended(Ended::Closed));
            let fault = Fault::Refused {
                status,
                problem: hive_api::contract::error::Problem {
                    error: hive_api::contract::error::ErrorCode::NotFound,
                    message: "No such run.".to_owned(),
                    parameter: None,
                    cursor: None,
                },
            };
            let said = fault.sentence();
            assert_eq!(
                follower.on(Step::NotOpened(fault)),
                vec![Do::Say(said), Do::End(Code::NotThere)],
                "a refusal of {status} of the installation, by the code of its problem"
            );
        }
        let mut follower = opened(false);
        let _ = follower.on(Step::Ended(Ended::Closed));
        for passes in [
            Step::NotOpened(Fault::NoPort {
                wait: Duration::from_secs(10),
            }),
            Step::NotOpened(Fault::Silent {
                port: 9,
                wait: Duration::from_secs(10),
            }),
            Step::NotOpened(Fault::Refused {
                status: 503,
                problem: hive_api::contract::error::Problem {
                    error: hive_api::contract::error::ErrorCode::Busy,
                    message: "Starting.".to_owned(),
                    parameter: None,
                    cursor: None,
                },
            }),
        ] {
            assert_eq!(
                follower.on(passes),
                vec![Do::Again(None)],
                "what passes is asked again"
            );
        }
    }

    #[test]
    fn a_daemon_that_is_back_is_said_once() {
        let mut follower = opened(false);
        let _ = follower.on(Step::Frame(item(1)));
        for _ in 0..2 {
            let _ = follower.on(Step::Ended(Ended::Closed));
            let _ = follower.on(Step::NotOpened(Fault::NoDaemon {
                home: std::path::PathBuf::from("home"),
            }));
            assert_eq!(follower.on(Step::Opened), vec![Do::Say(BACK.to_owned())]);
            assert_eq!(follower.on(Step::Opened), Vec::new(), "said once");
        }
        let _ = follower.on(Step::Ended(Ended::Closed));
        assert_eq!(
            follower
                .on(Step::NotOpened(Fault::Version {
                    daemon: hive_api::contract::views::ApiVersion {
                        major: hive_api::contract::MAJOR + 1,
                        revision: 0,
                    },
                }))
                .last(),
            Some(&Do::End(Code::Version)),
            "a daemon that is back with another major ends the command with 5"
        );
    }

    #[test]
    fn no_daemon_at_the_start_ends_with_3() {
        for (step, code) in [
            (
                Step::NotOpened(Fault::NoDaemon {
                    home: std::path::PathBuf::from("home"),
                }),
                Code::NoDaemon,
            ),
            (Step::Ended(Ended::Closed), Code::NoDaemon),
            (Step::Ended(Ended::NotTheDaemon), Code::NoDaemon),
            (Step::Ended(Ended::Refused(400)), Code::Words),
            (Step::Ended(Ended::Refused(503)), Code::Failed),
        ] {
            let mut follower = Follower::new(None, false);
            let done = follower.on(step);
            assert_eq!(done.len(), 2, "{done:?}");
            assert!(matches!(done[0], Do::Say(_)), "{done:?}");
            assert_eq!(done[1], Do::End(code));
        }
    }

    /// A refusal that a follower waits out is said by nobody, so no page is asked for it.
    #[test]
    fn a_refusal_that_is_waited_out_asks_for_no_page() {
        let mut follower = Follower::new(None, false);
        let busy = Ended::Refused(503);
        assert!(follower.ends_at(&busy), "at the start it ends the command");
        let _ = follower.on(Step::Opened);
        assert!(!follower.ends_at(&busy));
        assert!(follower.ends_at(&Ended::Refused(403)));
    }

    #[test]
    fn a_closed_output_ends_with_0() {
        let mut follower = opened(true);
        let _ = follower.on(Step::Frame(item(1)));
        assert_eq!(follower.on(Step::OutputClosed), vec![Do::End(Code::Done)]);
    }
}
