//! The terminal of the process itself ([`Own`]), in a pseudo-terminal of the test: how large it is,
//! and that what was typed ahead is gone.
//!
//! The program in the pseudo-terminal is this test binary, with one helper named, and never `hive`.
//! On Windows the crate that starts it lays the variables of the user over those that it is given,
//! so the helper gets a home of the test by name all the same.

use std::io::{BufRead as _, Read as _, Write as _};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration as Wait;

use hive_testkit::runner::home::Home;
use portable_pty::{CommandBuilder, PtySize};

use super::terminal::{Own, Size, Terminal as _, typed_line_waits};

/// The variable that makes a run of this binary the helper.
const HELPER: &str = "HIVE_TEST_ANSWER_TERMINAL";

/// What the helper says, each once.
const SIZE: &str = "the size is ";
const TYPE: &str = "type ahead now";
const ASKS: &str = "the question";
const READ: &str = "the line was ";

/// The request of the position of the cursor, which the console of Windows sends as it starts and
/// waits on.
const ASKS_POSITION: &str = "\u{1b}[6n";

/// The most that the test waits for each piece of output: a bound far past what a start takes, which
/// only a failure reaches.
const MOST: Wait = Wait::from_secs(90);

/// Where [`HELPER`] is set: says how large its terminal is, waits until a line was typed ahead, drops
/// it, asks, and says which line it then read.
#[test]
fn a_helper_that_drops_what_was_typed_ahead() {
    if std::env::var_os(HELPER).is_none() {
        return;
    }
    let size = Own.size().expect("the terminal says how large it is");
    println!("{SIZE}{}x{}.", size.columns, size.rows);
    println!("{TYPE}.");
    while !typed_line_waits() {
        std::thread::yield_now();
    }
    Own.drop_typed().expect("the terminal drops what was typed");
    println!("{ASKS}.");
    let mut line = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .expect("a line reads");
    println!("{READ}{}.", line.trim());
}

/// The screen of the helper and its keys.
struct Screen {
    seen: String,
    output: Receiver<Vec<u8>>,
    input: Box<dyn std::io::Write + Send>,
    /// How many requests of the console were answered.
    answered: usize,
    /// The helper, which ends with the screen, also where the test fails.
    helper: Box<dyn portable_pty::ChildKiller + Send + Sync>,
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.helper.kill();
    }
}

impl Screen {
    /// What was shown once `lead` stands there with the full stop that ends its line, from `lead` on.
    fn after(&mut self, lead: &str) -> String {
        loop {
            if let Some((_, rest)) = self.seen.split_once(lead)
                && let Some((rest, _)) = rest.split_once('.')
            {
                return rest.to_owned();
            }
            let piece = self
                .output
                .recv_timeout(MOST)
                .unwrap_or_else(|why| panic!("{lead:?} did not come, {why}: {}", self.seen));
            self.seen.push_str(&String::from_utf8_lossy(&piece));
            while self.answered < self.seen.matches(ASKS_POSITION).count() {
                self.answered += 1;
                self.types("\u{1b}[1;1R");
            }
        }
    }

    fn types(&mut self, keys: &str) {
        self.input
            .write_all(keys.as_bytes())
            .and_then(|()| self.input.flush())
            .expect("the keys are typed");
    }
}

#[test]
fn the_terminal_says_how_large_it_is_and_drops_a_line_that_was_typed_ahead() {
    let home = Home::new("answer-terminal").expect("a home of the test");
    let mut command = CommandBuilder::new(std::env::current_exe().expect("the test binary"));
    command.args([
        "cli::answer::tests::own::a_helper_that_drops_what_was_typed_ahead",
        "--exact",
        "--nocapture",
        "--test-threads=1",
    ]);
    command.env(HELPER, "1");
    command.env("HIVE_HOME", home.folder());
    command.env("TERM", "xterm-256color");
    command.cwd(home.folder());
    let size = Size {
        columns: 57,
        rows: 23,
    };
    let pair = portable_pty::native_pty_system()
        .openpty(PtySize {
            rows: 23,
            cols: 57,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("a pseudo-terminal opens");
    let child = pair
        .slave
        .spawn_command(command)
        .expect("the helper starts");
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().expect("its output reads");
    let input = pair.master.take_writer().expect("its input writes");
    let (sends, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        while let Ok(n) = reader.read(&mut buffer) {
            if n == 0 || sends.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut screen = Screen {
        seen: String::new(),
        output,
        input,
        answered: 0,
        helper: child.clone_killer(),
    };
    let said = screen.after(SIZE);
    screen.after(TYPE);
    screen.types("yes\r");
    screen.after(ASKS);
    screen.types("no\r");
    let read = screen.after(READ);
    assert_eq!(said, format!("{}x{}", size.columns, size.rows));
    assert_eq!(read, "no", "what was typed ahead was read: {}", screen.seen);
}
