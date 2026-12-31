//! The commands that the person denies, each by its program and its first words: `kubectl get secret`.
//!
//! The text of one is read by the code that reads a call, so that what is denied is what a call is found to run:
//! the program without its folder, without `.exe` and without `sudo` or a variable before it. A text that a call
//! could never be found to run would deny nothing, so it is none.

use core::fmt;
use std::cell::RefCell;
use std::str::FromStr;

use crate::guard::answers::commands::{Dialect, Judge, Simple, in_input};

/// The most bytes of a command.
const MOST: usize = 256;

/// The most words of a command, with its program.
const WORDS: usize = 8;

/// A command that no call may run.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct DeniedCommand(pub(super) Vec<String>);

/// Why a text is no command that can be denied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NoCommand {
    /// It is empty, or longer than 256 bytes, or holds a sign of control.
    Length,
    /// It names no program, or names one by a variable.
    Program,
    /// It holds several commands, as a pipe and `sh -c` do.
    Several,
    /// It reads or writes a file by `<` or `>`.
    Files,
    /// It has too many words.
    Words,
    /// PowerShell reads other words in it than a shell does.
    Dialect,
}

impl fmt::Display for NoCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let as_an_example = "as `kubectl get secret`";
        match self {
            Self::Length => write!(
                f,
                "a command is 1 to {MOST} characters long and holds no sign of control"
            ),
            Self::Program => write!(f, "a command begins with its program, {as_an_example}"),
            Self::Several => write!(
                f,
                "it holds several commands, and each is denied by itself, {as_an_example}"
            ),
            Self::Files => write!(
                f,
                "a command is its program and its first words alone, {as_an_example}, without `<` and `>`"
            ),
            Self::Words => write!(f, "a command has {WORDS} words at the most"),
            Self::Dialect => write!(
                f,
                "a shell and PowerShell read it as two different commands: name the program alone, {as_an_example}, without a folder"
            ),
        }
    }
}

impl std::error::Error for NoCommand {}

impl FromStr for DeniedCommand {
    type Err = NoCommand;

    fn from_str(text: &str) -> Result<Self, NoCommand> {
        if text.trim().is_empty() || text.len() > MOST || text.chars().any(char::is_control) {
            return Err(NoCommand::Length);
        }
        let words = read(text, Dialect::Posix)?;
        if read(text, Dialect::PowerShell).as_ref() != Ok(&words) {
            return Err(NoCommand::Dialect);
        }
        Ok(Self(words))
    }
}

/// The program and the words of the one command that `text` holds.
fn read(text: &str, dialect: Dialect) -> Result<Vec<String>, NoCommand> {
    let input = serde_json::value::to_raw_value(text).map_err(|_| NoCommand::Length)?;
    let all = All::default();
    in_input(&input, dialect, &all);
    let mut all = all.0.into_inner().into_iter();
    let words = all.next().unwrap_or(Err(NoCommand::Program))?;
    if all.next().is_some() {
        return Err(NoCommand::Several);
    }
    if words[0].is_empty() || words[0].starts_with('$') {
        return Err(NoCommand::Program);
    }
    if words.len() > WORDS {
        return Err(NoCommand::Words);
    }
    Ok(words)
}

/// Each command of a text, by its program and its words.
#[derive(Default)]
struct All(RefCell<Vec<Result<Vec<String>, NoCommand>>>);

impl Judge for All {
    fn command(&self, command: &Simple<'_>) -> bool {
        let around = command.around;
        let has_files = [around.reads, around.given, around.writes];
        let words = std::iter::once(command.program).chain(command.words.iter().copied());
        let words = words.map(str::to_lowercase).collect();
        let is_alone = has_files.iter().all(|files| files.is_empty()) && !around.kept;
        let read = if is_alone {
            Ok(words)
        } else {
            Err(NoCommand::Files)
        };
        self.0.borrow_mut().push(read);
        false
    }

    fn is_open_to(&self, _: &str) -> bool {
        false
    }

    fn text(&self, _: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::tool::ToolClass;
    use hive_core::strategy::config;
    use proptest::prelude::*;
    use serde_json::json;
    use serde_json::value::to_raw_value;

    use super::super::{Denied, Judged, Refused};
    use super::*;

    /// What is said of a call that runs `text` where `denied` is.
    fn ran(denied: &DeniedCommand, tool: &str, text: &str) -> Judged {
        let input = to_raw_value(&json!({"command": text})).expect("JSON");
        Denied::new([], [denied.clone()]).call(tool, &ToolClass::Execute, &input)
    }

    /// Each command that loads is refused where it runs as it is written.
    #[test]
    fn a_command_that_is_denied_is_the_one_that_a_call_runs() {
        for (text, words) in [
            ("kubectl get secret", "kubectl get secret"),
            ("Vault", "vault"),
            ("  kubectl   get secret ", "kubectl get secret"),
            ("./scripts/dump.sh", "dump.sh"),
            ("/usr/bin/pass show", "pass show"),
            ("kubectl.exe get secret", "kubectl get secret"),
            ("sudo kubectl get secret", "kubectl get secret"),
            ("KUBECONFIG=x kubectl get secret", "kubectl get secret"),
            ("'pass' show", "pass show"),
            ("env", "env"),
        ] {
            let denied: DeniedCommand = text.parse().unwrap_or_else(|why| panic!("{text}: {why}"));
            assert_eq!(denied.0.join(" "), words, "{text}");
            let refused = Judged::Refused(Refused::Denied(words.to_owned()));
            for tool in ["Bash", "PowerShell"] {
                let is_a_string = tool == "PowerShell" && text.starts_with('\'');
                if !is_a_string {
                    assert_eq!(ran(&denied, tool, text), refused, "{tool}: {text}");
                }
            }
        }
    }

    #[test]
    fn a_text_that_no_call_runs_as_one_command_is_none() {
        for (text, why) in [
            ("", NoCommand::Length),
            ("  ", NoCommand::Length),
            ("a\nb", NoCommand::Length),
            (&"a".repeat(MOST + 1), NoCommand::Length),
            ("A=b", NoCommand::Program),
            ("$TOOL show", NoCommand::Program),
            ("$a in b", NoCommand::Program),
            ("''", NoCommand::Program),
            ("cat a | sort", NoCommand::Several),
            ("a; b", NoCommand::Several),
            ("a $(b)", NoCommand::Several),
            ("sh -c 'pass show'", NoCommand::Several),
            ("a > b", NoCommand::Files),
            ("a < b", NoCommand::Files),
            ("a <<< b", NoCommand::Files),
            ("a b c d e f g h i", NoCommand::Words),
            ("C:\\tools\\pass.exe show", NoCommand::Dialect),
        ] {
            assert_eq!(text.parse::<DeniedCommand>(), Err(why), "{text}");
        }
        assert!("a b c d e f g h".parse::<DeniedCommand>().is_ok());
        for why in [NoCommand::Program, NoCommand::Several, NoCommand::Files] {
            assert!(why.to_string().contains("`kubectl get secret`"));
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn what_loads_is_refused_as_it_is_written(
            text in proptest::collection::vec(
                proptest::sample::select(vec![
                    "a", "B", ".exe", "/", "\\", "'", "\"", " ", "=", "$", "-", "|", ";", "(", ")", "{", "}", "<", ">",
                    "&", "`", "#", "sudo ", "env ", "if ", "in", "@", ",", "%", "!",
                ]),
                1..12,
            )
        ) {
            let text = text.concat();
            if let Ok(denied) = text.parse::<DeniedCommand>() {
                let ran = ran(&denied, "Bash", &text);
                prop_assert!(matches!(ran, Judged::Refused(_)), "{}: {:?}", text, denied);
            }
        }
    }
}
