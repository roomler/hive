//! `hive completions <shell>`: prints the script of completions for bash, zsh, fish or
//! PowerShell, which the person adds to the start of their shell. It reads no home and asks no
//! daemon.
//!
//! ```text
//! bash        hive completions bash > ~/.local/share/bash-completion/completions/hive
//! zsh         hive completions zsh > "${fpath[1]}/_hive"
//! fish        hive completions fish > ~/.config/fish/completions/hive.fish
//! PowerShell  hive completions powershell | Out-String | Invoke-Expression
//! ```

use super::code::Code;
use super::out::shown;
use super::out::text::printable;
use super::words::complete::{Shell, script};
use super::words::{Call, Command, Kind, Run, Value, Word};

/// The names of the shells, as the command takes them.
pub const SHELLS: &[&str] = &["bash", "zsh", "fish", "powershell"];

/// The command.
pub const COMMAND: Command = Command {
    name: "completions",
    phase: 1,
    block: "B15",
    kind: Kind::Local,
    about: "Completions of the commands, for bash, zsh, fish or PowerShell.",
    words: &[Word {
        name: "<shell>",
        value: Value::OneOf(SHELLS),
        many: false,
        required: true,
        about: "bash, zsh, fish or powershell.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

fn run(call: &mut Call<'_, '_>) -> Code {
    let given = call.parsed.one("<shell>").unwrap_or_default().to_owned();
    let Some(shell) = Shell::named(&given) else {
        // The engine took a list of shells, split at commas: the command writes one script.
        let _ = writeln!(
            call.errors,
            "{}: \"{}\" names more than one shell: give one.",
            call.command(),
            printable(&given)
        );
        return Code::Words;
    };
    shown(call.out.text(&script(super::COMMANDS, shell)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::cli::out::{Out, Style};
    use crate::cli::words::Parsed;

    /// `hive completions <shell>`: its code, its output and its errors.
    fn ran(shell: &str) -> (Code, String, String) {
        let parsed = Parsed {
            path: vec!["completions"],
            values: [("<shell>", vec![shell.to_owned()])].into(),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut out = Out::new(&mut output, Style::PLAIN);
        let code = run(&mut Call {
            home: Path::new(""),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut &b""[..],
        });
        (
            code,
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&errors).into_owned(),
        )
    }

    #[test]
    fn a_shell_gets_its_script_and_two_get_none() {
        let (code, output, errors) = ran("fish");
        assert_eq!((code, errors.as_str()), (Code::Done, ""));
        assert_eq!(output, script(super::super::COMMANDS, Shell::Fish));
        let (code, output, errors) = ran("bash,zsh");
        assert_eq!(code, Code::Words);
        assert_eq!(output, "");
        assert_eq!(
            errors,
            "hive completions: \"bash,zsh\" names more than one shell: give one.\n"
        );
    }
}
