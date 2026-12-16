//! The completions of the four shells, made from the table: `hive completions <shell>` prints the
//! script that the person adds to the start of their shell.
//!
//! The scripts are written by `clap_complete` from the parser that [`super::engine`] builds from
//! the table, and from nothing else, so a command, a word or a value that the table gains is
//! completed at once. A [`super::Run::Passed`] command completes the words that its entry
//! declares. A shim is completed by its name alone. No script runs `hive` while it completes: the
//! completions are static, and a run id or a project name is typed.
//!
//! Each script is held by a snapshot of its own under `crates/hive/fixtures/cli/completions/`, on
//! the three systems, so a change of the table shows in the scripts that it changes.

use super::{Command, engine};

/// A shell that `hive completions` writes a script for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    /// bash, from 4.
    Bash,
    /// zsh.
    Zsh,
    /// fish.
    Fish,
    /// PowerShell, 5.1 and 7.
    PowerShell,
}

impl Shell {
    /// Every shell, in the order of the help.
    pub const ALL: [Self; 4] = [Self::Bash, Self::Zsh, Self::Fish, Self::PowerShell];

    /// Its name, as `hive completions` takes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "powershell",
        }
    }

    /// The shell of a name.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shell| shell.name() == name)
    }

    /// The ending of the file of its script, as a snapshot names it.
    pub fn ending(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "ps1",
        }
    }
}

/// The script of `shell` for the commands of `table`, which ends with a line feed and holds no
/// carriage return.
pub fn script(table: &'static [Command], shell: Shell) -> String {
    let mut text = engine::script(table, shell).replace("\r\n", "\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hive_testkit::golden::hold;

    use super::*;
    use crate::cli::COMMANDS;
    use crate::cli::completions::SHELLS;

    #[test]
    fn the_completions_of_each_shell_name_every_command() {
        for shell in Shell::ALL {
            let text = script(COMMANDS, shell);
            assert!(!text.contains('\r'), "{shell:?}");
            assert!(text.ends_with('\n'), "{shell:?}");
            assert!(text.contains("hive"), "{shell:?}");
            // A shim and a hidden command are listed nowhere, the completions among them.
            let mut stack: Vec<&Command> = COMMANDS
                .iter()
                .filter(|command| command.kind.listed())
                .collect();
            while let Some(command) = stack.pop() {
                assert!(
                    text.contains(command.name),
                    "{shell:?} names hive {}",
                    command.name
                );
                for word in command.all_words().filter(|word| !word.is_place()) {
                    // fish names a long option without its dashes, after `-l`.
                    assert!(
                        text.contains(word.name)
                            || (shell == Shell::Fish
                                && text.contains(&format!("-l {}", word.bare()))),
                        "{shell:?} completes {} of hive {}",
                        word.name,
                        command.name
                    );
                }
                stack.extend(command.subcommands);
            }
            // The values of a closed list are offered where the shell's script offers the values
            // of a place: clap_complete writes them for bash and zsh, and none for fish or
            // PowerShell.
            if matches!(shell, Shell::Bash | Shell::Zsh) {
                for name in SHELLS {
                    assert!(text.contains(name), "{shell:?} offers the shell {name}");
                }
            }
        }
    }

    #[test]
    fn the_names_of_the_shells_are_those_that_the_command_takes() {
        let names: Vec<&str> = Shell::ALL.iter().map(|shell| shell.name()).collect();
        assert_eq!(names, SHELLS);
    }

    #[test]
    fn each_script_is_held_by_its_snapshot() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/cli/completions");
        for shell in Shell::ALL {
            let file = fixtures.join(format!("hive.{}", shell.ending()));
            hold::snapshot(&file, &script(COMMANDS, shell)).unwrap_or_else(|why| panic!("{why}"));
        }
    }
}
