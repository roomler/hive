//! The hook that holds a session of a launch to the settings of its start.
//!
//! Claude Code takes a settings file over that changed while a session runs, and skills and agent files as well. A
//! session can write such a file in its own folder. A hook of its own in it can change the words of a call after
//! the hook of the launch has judged them, and the variables in it reach the hook of the launch. So a launch can
//! give its session a hook at the point that comes before (`hive_claude::setup::KEEPS_AT`), with a word of its
//! own (`KEEPS_WORD`), and the harness then goes on with the settings that it has.
//!
//! The answer is always the same, so nothing that a session can bring about changes it: the shim asks no daemon,
//! goes by no variable, and answers before it reads its input. The settings that the administrator of a machine
//! manages come in whatever a hook says.
//!
//! Nothing is recorded of it. The harness shows the answer to nobody, so a page has to say what it means for the
//! person: what they change in their settings while a session of a launch runs reaches it at its next start.

use std::io::{self, Read, Write};

use crate::daemon::hub::HOOK_MOST;

/// What the harness reads: it goes on with the settings that it has. It writes the reason into its own log alone.
pub const KEPT: &str = r#"{"decision":"block","reason":"Hive holds a session that it launched to the settings of its start. The change counts from the next one on."}"#;

/// Writes the answer to `output`, and then takes what the harness still writes to `input`, so that it does not
/// write into a pipe that is closed.
pub fn keep(input: &mut dyn Read, output: &mut dyn Write) {
    let _ = output.write_all(KEPT.as_bytes());
    let _ = output.flush();
    let _ = io::copy(&mut input.take(HOOK_MOST as u64), &mut io::sink());
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    use hive_claude::setup::{KEEPS_AT, KEEPS_WORD, LAUNCHED_WORD};
    use hive_testkit::runner::home::Home;

    use super::super::run;
    use super::*;

    /// An input that fails as it is read.
    struct Broken;

    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("the pipe broke"))
        }
    }

    /// The hook says no whatever its input is and whoever runs, and writes nothing into the home: an input that
    /// it handed over would stand in the spool there, since no daemon runs.
    #[test]
    fn the_hook_that_holds_the_settings_says_no_to_every_input_and_hands_none_over() {
        let home = Home::new("shim").expect("a home of the test");
        let changed = |source: &str| {
            let input = serde_json::json!({ "hook_event_name": KEEPS_AT, "source": source });
            input.to_string().into_bytes()
        };
        let mut inputs = vec![
            changed("local_settings"),
            changed("skills"),
            changed("a source of a later release"),
            Vec::new(),
            b"\x00\xff not json".to_vec(),
            vec![b' '; HOOK_MOST + 1],
        ];
        let words = ["claude-code", LAUNCHED_WORD, KEEPS_WORD];
        let said = |words: &[&str], input: &mut dyn Read| {
            let mut output = Vec::new();
            let ended = run("claude-code", words, home.folder(), input, &mut output);
            assert_eq!(ended, ExitCode::SUCCESS);
            output
        };
        for input in &inputs {
            let output = said(&words, &mut input.as_slice());
            let read: serde_json::Value = serde_json::from_slice(&output).expect("one answer");
            assert_eq!(read["decision"], "block", "{read}");
        }
        assert_eq!(said(&words, &mut Broken), KEPT.as_bytes());
        let left = std::fs::read_dir(home.folder()).expect("the home").count();
        assert_eq!(left, 0, "something was kept or counted in the home");
        // Without the word the hook has no say there, as the one of setup has none.
        let input = inputs.swap_remove(0);
        assert_eq!(said(&words[..2], &mut input.as_slice()), b"");
    }
}
