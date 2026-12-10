//! The writer of diagnostics: how the daemon writes to its standard error while it serves, and
//! never waits on it.
//!
//! A program that starts the daemon may hold its standard error in a pipe that nobody reads, and a
//! write to a full pipe waits until someone reads it. So no part of the daemon writes to its
//! standard error while it serves. Each hands its line to the writer of diagnostics
//! ([`Diagnostics::say`]), which puts it into a queue of at most [`QUEUE`] lines and returns at
//! once. A thread of its own takes the lines out of the queue in their order and writes each to
//! the standard error ([`Queue::write_to`]), and it alone waits where nobody reads.
//!
//! A line that finds the queue full is dropped and counted, as is one that finds no thread to
//! write it. The line that next enters the queue is written after a line that says how many were
//! dropped before it ([`dropped`]). A stop does not wait for the thread: what is still in the
//! queue when the daemon ends is lost.
//!
//! A panic of a thread of the daemon is said the same way ([`Diagnostics::say_panics`]): the hook
//! of the standard library writes it to the standard error itself, and would hold a thread that
//! serves where nobody reads.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::io::{self, Write};
use std::panic;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread;

/// The most lines that wait in the queue of the writer for its thread.
pub const QUEUE: usize = 1024;

/// The end of the writer of diagnostics that takes lines. A clone hands its lines to the same
/// queue, so each part of the daemon that says something holds one.
#[derive(Clone, Debug)]
pub struct Diagnostics {
    queue: SyncSender<Line>,
    /// The lines dropped since the last that entered the queue.
    dropped: Arc<AtomicU64>,
}

/// The end of the writer that holds the lines of the queue, until a thread writes them
/// ([`Queue::write_to`]). Where it is dropped, every line is dropped and counted.
#[derive(Debug)]
pub struct Queue {
    lines: Receiver<Line>,
}

/// A line in the queue, and how many lines were dropped just before it entered.
#[derive(Debug)]
struct Line {
    dropped: u64,
    text: String,
}

impl Diagnostics {
    /// A writer of diagnostics with an empty queue: the end that takes lines, and the end that
    /// holds them.
    pub fn new() -> (Self, Queue) {
        let (queue, lines) = mpsc::sync_channel(QUEUE);
        let diagnostics = Self {
            queue,
            dropped: Arc::default(),
        };
        (diagnostics, Queue { lines })
    }

    /// Hands `text` to the writer, and returns at once: a line without its end, or lines that go
    /// together, as a panic and its backtrace do. A text that finds the queue full, or no thread to
    /// write it, is dropped and counted as one line (the module doc).
    pub fn say(&self, text: String) {
        let dropped = self.dropped.swap(0, Ordering::SeqCst);
        if let Err(TrySendError::Full(line) | TrySendError::Disconnected(line)) =
            self.queue.try_send(Line { dropped, text })
        {
            // The count that this line was to carry waits for the next, with this line in it.
            self.dropped.fetch_add(line.dropped + 1, Ordering::SeqCst);
        }
    }

    /// From now on, says a panic of any thread of the process through this writer, in place of the
    /// hook of the standard library (the module doc): its message as one line, and the backtrace
    /// after it in the same text where the environment asks for one, as the standard hook does. A
    /// panic that ends the daemon may end it before the thread of the writer writes its line.
    pub fn say_panics(&self) {
        let diagnostics = self.clone();
        panic::set_hook(Box::new(move |info| {
            let thread = thread::current();
            let name = thread.name().unwrap_or("without a name");
            let mut text = format!(
                "hive daemon: the thread {name} {}",
                info.to_string().replace('\n', " ")
            );
            let backtrace = Backtrace::capture();
            if backtrace.status() == BacktraceStatus::Captured {
                text.push('\n');
                text.push_str(backtrace.to_string().trim_end());
            }
            diagnostics.say(text);
        }));
    }
}

impl Queue {
    /// Writes each line of the queue to `sink` in its order, on a thread of its own, until every
    /// [`Diagnostics`] of the queue is dropped and the queue is empty. A line that came after
    /// dropped lines is written after the line that says how many ([`dropped`]). A write that
    /// fails loses its line, and the next is written all the same. The error is that of a thread
    /// that does not start.
    pub fn write_to(self, mut sink: impl Write + Send + 'static) -> io::Result<()> {
        thread::Builder::new()
            .name("diagnostics".to_owned())
            .spawn(move || {
                for line in self.lines {
                    // One write for the line and the count before it, so that no other writer of
                    // the stream comes between the two.
                    let _ = sink.write_all(written(&line).as_bytes());
                    let _ = sink.flush();
                }
            })
            .map(drop)
    }

    /// What the lines that wait in the queue would be written as, taken out of it, without a
    /// wait: for a test of a part of the daemon that says something.
    #[cfg(test)]
    pub(crate) fn taken(&self) -> String {
        self.lines.try_iter().map(|line| written(&line)).collect()
    }
}

/// The text of a line as the thread writes it: the line that says how many lines were dropped
/// before it, where any were, and then the line, each with its end.
fn written(line: &Line) -> String {
    let mut text = String::new();
    if line.dropped > 0 {
        text.push_str(&dropped(line.dropped));
        text.push('\n');
    }
    text.push_str(&line.text);
    text.push('\n');
    text
}

/// The line that says how many lines were dropped at its place, as nobody read the standard
/// error of the daemon in time.
pub fn dropped(count: u64) -> String {
    let lines = if count == 1 {
        "1 line was".to_owned()
    } else {
        format!("{count} lines were")
    };
    format!("hive daemon: {lines} dropped here, as nothing read the standard error in time")
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    use super::*;

    /// The wait of a test for the thread of the writer, a channel timeout: far past what a step
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A sink that takes no line until the test lets it go, as a pipe that is full and that nobody
    /// reads: its first write says that it began, and waits. Once let go, it passes on what it is
    /// given.
    struct Unread {
        began: Option<mpsc::Sender<()>>,
        let_go: Receiver<()>,
        written: mpsc::Sender<Vec<u8>>,
    }

    impl Write for Unread {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if let Some(began) = self.began.take() {
                let _ = began.send(());
                // It waits until the test lets it go, or ends.
                let _ = self.let_go.recv();
            }
            let _ = self.written.send(bytes.to_vec());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_line_that_finds_the_queue_full_is_dropped_counted_and_said_and_no_line_waits() {
        let (diagnostics, queue) = Diagnostics::new();
        let (began, beginning) = mpsc::channel();
        let (let_go, held) = mpsc::channel::<()>();
        let (written, came) = mpsc::channel();
        queue
            .write_to(Unread {
                began: Some(began),
                let_go: held,
                written,
            })
            .expect("the thread of the writer starts");
        diagnostics.say("first".to_owned());
        beginning
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the thread of the writer took no line: {why}"));
        // The thread holds the first line, and waits on its sink. The queue takes as many lines as
        // it holds, and the three after them are dropped, each without a wait.
        let over = 3;
        let saying = diagnostics.clone();
        let (said, all_said) = mpsc::channel();
        thread::spawn(move || {
            for n in 0..QUEUE + over {
                saying.say(format!("line {n}"));
            }
            let _ = said.send(());
        });
        all_said.recv_timeout(WAIT).unwrap_or_else(|why| {
            panic!(
                "the lines were not all handed over within {WAIT:?}, while the sink took none: a line that finds the queue full is dropped, and no line waits (the module doc): {why}"
            )
        });
        // Once the sink takes lines again, the thread empties the queue, and the next line enters.
        drop(let_go);
        let mut text = String::new();
        let mut read_to = |end: &str| {
            while !text.ends_with(end) {
                match came.recv_timeout(WAIT) {
                    Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                    Err(RecvTimeoutError::Timeout) => {
                        panic!("the writer wrote no {end:?} within {WAIT:?}, after: {text}")
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        panic!("the thread of the writer ended, after: {text}")
                    }
                }
            }
        };
        read_to(&format!("line {}\n", QUEUE - 1));
        diagnostics.say("last".to_owned());
        read_to("last\n");
        let mut lines: Vec<String> = vec!["first".to_owned()];
        lines.extend((0..QUEUE).map(|n| format!("line {n}")));
        lines.push(dropped(3));
        lines.push("last".to_owned());
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            lines,
            "the lines in their order, and before the first that entered the queue after the three that were dropped, the line that says so"
        );
        assert_eq!(
            dropped(3),
            "hive daemon: 3 lines were dropped here, as nothing read the standard error in time"
        );
        assert_eq!(
            dropped(1),
            "hive daemon: 1 line was dropped here, as nothing read the standard error in time"
        );
    }

    #[test]
    fn a_line_that_finds_no_thread_is_dropped_and_counted() {
        let (diagnostics, queue) = Diagnostics::new();
        drop(queue);
        diagnostics.say("lost".to_owned());
        diagnostics.say("lost too".to_owned());
        assert_eq!(diagnostics.dropped.load(Ordering::SeqCst), 2);
    }
}
