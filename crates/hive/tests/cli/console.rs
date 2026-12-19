//! What a person sees of the output: on a console of Windows of any code page a name beyond ASCII
//! shows as it is, and in a pipe nothing is coloured and no line passes 80 columns.
//!
//! The text goes out through the standard output of the standard library alone (lane W's scan),
//! which writes UTF-16 to a console of Windows, so the code page of the console changes nothing.
//! A program that wrote the bytes of UTF-8 to a console of code page 437 would show `Ã©` for `é`.
//! The test runs the binary in a pseudo-terminal of its own (ConPTY, through `portable-pty`), so no
//! test touches the console of the session that runs it, under `chcp 437` and `chcp 65001`, and
//! reads the screen as ConPTY draws it, its sequences taken out. A thread reads the output and
//! passes it on a channel, and every wait is the timeout of a channel.
//!
//! The names of Hive are ASCII, but the path of a project is a label of free text in the contract
//! of the API (`ProjectView::path`), and the line of a run in `hive tree` holds `·`. The server is
//! the mock server of the kit on a copy of the seed log whose path of the project `media` is
//! `média`, in a temporary folder of the test's own.

use std::process::{Command, Stdio};

use hive::cli::out::text::{WIDTH, width_of};
use hive_testkit::mock_api::logs;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::server::{Mock, Server as _};

/// The path that the copy of the seed log gives the project `media`.
const BEYOND_ASCII: &str = "média";

/// The seed log, copied into `home` with the path of the project `media` beyond ASCII, and the
/// mock server on it.
fn served_beyond_ascii(home: &Home) -> Mock {
    let seed = logs().join("seed");
    let copy = home.folder().join("seed");
    std::fs::create_dir_all(&copy).expect("the folder of the copy is made");
    for file in ["events.jsonl", "views.json"] {
        let text = std::fs::read_to_string(seed.join(file))
            .unwrap_or_else(|why| panic!("the seed log's {file} reads: {why}"));
        let text = if file == "views.json" {
            // The path and the path of a run's project; the name stays a name.
            text.replace("\"path\": \"media", &format!("\"path\": \"{BEYOND_ASCII}"))
                .replace(
                    "\"project_path\": \"media",
                    &format!("\"project_path\": \"{BEYOND_ASCII}"),
                )
        } else {
            text
        };
        std::fs::write(copy.join(file), text).expect("the copy is written");
    }
    Mock::start(copy, |_| {}).expect("the mock server starts on the copy of the seed log")
}

#[test]
fn in_a_pipe_nothing_is_coloured_and_no_line_passes_80_columns() {
    let home = Home::new("cli-pipe").expect("a temporary home");
    let server = served_beyond_ascii(&home);
    for line in crate::snapshot::lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let output = Command::new(env!("CARGO_BIN_EXE_hive"))
            .args(&words)
            .env("HIVE_HOME", server.home())
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|why| panic!("hive {line} starts: {why}"));
        let text = String::from_utf8(output.stdout).expect("the output is UTF-8");
        assert!(
            !text.contains('\u{1b}'),
            "hive {line} colours nothing in a pipe:\n{text}"
        );
        for printed in text.lines() {
            assert!(
                width_of(printed) <= WIDTH,
                "hive {line}: {printed:?} passes {WIDTH} columns"
            );
        }
        if line == "runs" {
            assert!(
                text.contains(BEYOND_ASCII),
                "the path shows in a pipe as UTF-8:\n{text}"
            );
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::io::Read as _;
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread;
    use std::time::Duration;

    use portable_pty::{CommandBuilder, PtySize};

    use super::*;

    /// The most that the test waits for each piece of output, and for the end of the program: a
    /// bound far past what a start takes, which only a failure reaches.
    const WAIT: Duration = Duration::from_secs(90);

    /// The request of the position of the cursor, which ConPTY sends as it starts and waits on.
    const ASKS_POSITION: &[u8] = b"\x1b[6n";

    /// What the threads of a pseudo-terminal pass on: a piece of output, or the end of the program.
    enum Event {
        Output(Vec<u8>),
        Ended(std::io::Result<portable_pty::ExitStatus>),
    }

    /// The text of the screen in `output`: the control sequences and the controls taken out, and a
    /// carriage return read as the end of a line.
    fn plain(output: &[u8]) -> String {
        let text = String::from_utf8_lossy(output);
        let mut plain = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\u{1b}' => match chars.next() {
                    Some('[') => {
                        for c in chars.by_ref() {
                            if ('\u{40}'..='\u{7e}').contains(&c) {
                                break;
                            }
                        }
                    }
                    Some(']') => {
                        while let Some(c) = chars.next() {
                            if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some())
                            {
                                break;
                            }
                        }
                    }
                    Some('(' | ')') => {
                        chars.next();
                    }
                    _ => {}
                },
                '\r' | '\n' => plain.push('\n'),
                c if c.is_control() => {}
                c => plain.push(c),
            }
        }
        plain
    }

    /// Runs `words` of the binary in the home `home` under `cmd`, after `chcp <page>`, in a
    /// pseudo-terminal of 100 columns, and gives its code and the text of the screen. The program
    /// is ended, and the pseudo-terminal closed, whatever happens.
    fn on_console(home: &Path, page: u32, words: &[&str]) -> (u32, String) {
        let hive = PathBuf::from(env!("CARGO_BIN_EXE_hive"));
        let mut command = CommandBuilder::new("cmd.exe");
        let page = page.to_string();
        let hive = hive.to_str().expect("the path of the binary is text");
        for word in ["/d", "/c", "chcp", &page, ">nul", "&&", hive] {
            command.arg(word);
        }
        for word in words {
            command.arg(word);
        }
        command.env("HIVE_HOME", home);
        command.env("TERM", "xterm-256color");
        command.env_remove("NO_COLOR");
        command.cwd(home);
        let pair = portable_pty::native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: 100,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("a pseudo-terminal opens");
        let mut child = pair
            .slave
            .spawn_command(command)
            .expect("cmd starts in the pseudo-terminal");
        drop(pair.slave);
        let mut killer = child.clone_killer();
        // One channel carries the output, piece by piece, and the end of the program.
        let (event, events) = mpsc::channel::<Event>();
        let ended = event.clone();
        thread::spawn(move || {
            let _ = ended.send(Event::Ended(child.wait()));
        });
        let mut reader = pair
            .master
            .try_clone_reader()
            .expect("the output of the pseudo-terminal reads");
        thread::spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 || event.send(Event::Output(buffer[..n].to_vec())).is_err() {
                    break;
                }
            }
        });
        let mut writer = pair
            .master
            .take_writer()
            .expect("the input of the pseudo-terminal writes");
        let mut seen = Vec::new();
        let status = loop {
            match events.recv_timeout(WAIT) {
                Ok(Event::Output(bytes)) => {
                    let from = seen.len().saturating_sub(ASKS_POSITION.len() - 1);
                    seen.extend_from_slice(&bytes);
                    let asked = seen[from..]
                        .windows(ASKS_POSITION.len())
                        .filter(|window| *window == ASKS_POSITION)
                        .count();
                    for _ in 0..asked {
                        let _ = writer.write_all(b"\x1b[1;1R").and_then(|()| writer.flush());
                    }
                }
                Ok(Event::Ended(status)) => break status.expect("the end of the program reads"),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    let _ = killer.kill();
                    panic!(
                        "hive {words:?} did not end within {WAIT:?}; the text:\n{}",
                        plain(&seen)
                    );
                }
            }
        };
        // The end of the pseudo-terminal ends the output: the rest of it is read to its end.
        drop(writer);
        drop(pair.master);
        loop {
            match events.recv_timeout(WAIT) {
                Ok(Event::Output(bytes)) => seen.extend_from_slice(&bytes),
                Ok(Event::Ended(_)) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    panic!(
                        "the output did not end after the program; the text:\n{}",
                        plain(&seen)
                    )
                }
            }
        }
        (status.exit_code(), plain(&seen))
    }

    #[test]
    fn a_name_beyond_ascii_shows_on_a_console_of_any_code_page() {
        let home = Home::new("cli-console").expect("a temporary home");
        let server = served_beyond_ascii(&home);
        for page in [437, 65001] {
            let (code, runs) = on_console(server.home(), page, &["runs"]);
            assert_eq!(code, 0, "hive runs ends with 0 under {page}:\n{runs}");
            assert!(
                runs.contains(BEYOND_ASCII) && runs.contains("ep-7"),
                "the path {BEYOND_ASCII} shows as it is on a console of code page {page}:\n{runs}"
            );
            let (code, tree) = on_console(server.home(), page, &["tree", "ep-7"]);
            assert_eq!(code, 0, "hive tree ends with 0 under {page}:\n{tree}");
            assert!(
                tree.contains(&format!("ep-7 · {BEYOND_ASCII} · ")),
                "the line of the run shows as it is on a console of code page {page}:\n{tree}"
            );
        }
    }
}
