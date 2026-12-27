use std::cell::RefCell;

use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use serde_json::json;
use serde_json::value::{RawValue, to_raw_value};

use super::commands::{Around, Place, Quote, READ_MOST};
use super::*;
use crate::contract::Through;

/// The id of an item, as the inbox gives it.
const ITEM: &str = "01a24ac8-2380-700a-8001-000000000000";

fn class(text: &str) -> ToolClass {
    ToolClass::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text} is a class"))
}

/// A call of `tool`, of the class `of`, with this input, about to run.
fn call(tool: &str, of: Option<&str>, input: &Value) -> Ask {
    let at = Timestamp::from_unix_millis(1_700_000_000_000).unwrap_or_else(|e| panic!("{e:?}"));
    Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at,
        NodeId::new(at, [3; RANDOM_BYTES]),
        Subject::ToolCall {
            tool: ExternalId::from_reported(tool).unwrap_or_else(|e| panic!("{e:?}")),
            class: of.map(class),
            input: raw(input),
        },
    )
}

/// The input as the harness gives it.
fn raw(input: &Value) -> Box<RawValue> {
    to_raw_value(input).unwrap_or_else(|e| panic!("{e}"))
}

/// Whether the rule refuses the ask, with its reason and in no other way.
fn refuses(ask: &Ask) -> bool {
    match AnswersAreThePersons::new().evaluate(ask) {
        None => false,
        Some(Verdict::Act(Action::Deny { reason })) if reason == REASON => true,
        other => panic!("{other:?}"),
    }
}

fn bash(command: &str) -> bool {
    refuses(&call(
        "Bash",
        Some("execute"),
        &json!({ "command": command }),
    ))
}

fn powershell(command: &str) -> bool {
    refuses(&call(
        "PowerShell",
        Some("execute"),
        &json!({ "command": command }),
    ))
}

/// Every command of `cases` that the rule does not judge as `refused` says.
fn judged(judge: fn(&str) -> bool, refused: bool, cases: &[&str]) {
    let wrong: Vec<&&str> = cases
        .iter()
        .filter(|command| judge(command) != refused)
        .collect();
    assert!(
        wrong.is_empty(),
        "the rule should {} each of these: {wrong:#?}",
        if refused { "refuse" } else { "leave" }
    );
}

#[test]
fn the_command_is_refused_with_or_without_a_path_to_the_program() {
    judged(
        bash,
        true,
        &[
            "hive answer 1 yes",
            "  hive\tanswer 3 no  ",
            "hive answer",
            "hive.exe answer 1 yes",
            "Hive.EXE answer 1 yes",
            "/usr/local/bin/hive answer 1 yes",
            "./target/debug/hive answer 1 yes",
            "~/bin/hive answer 1 --defer 2h",
            "C:\\\\tools\\\\hive.exe answer 1 yes",
            "'C:\\tools\\hive.exe' answer 1 yes",
            "\"/opt/my tools/hive\" answer 1 yes",
            "\"$HOME/bin/hive\" answer 1 yes",
            "${HOME}/bin/hive answer 1 yes",
            "$(brew --prefix)/bin/hive answer 1 yes",
            "h'i'v\"e\" an\\swer 1 yes",
            "$'hive' $\"answer\" 1 yes",
            "hive \\\n  answer 1 yes",
        ],
    );
}

#[test]
fn the_command_is_refused_with_options_before_its_word() {
    judged(
        bash,
        true,
        &[
            "hive --json answer 1 yes",
            "hive --home /tmp/home answer 1 yes",
            "hive --home=/tmp/home answer 1 yes",
            "hive --home '/tmp/my home' -v --colour never answer 1",
            "hive -- answer 1 yes",
        ],
    );
    judged(
        bash,
        false,
        &[
            "hive inbox answer",
            "hive --home=/tmp/home inbox answer",
            "hive --home /tmp/home inbox answer",
            "hive why answer",
            "hive -- inbox answer",
        ],
    );
}

#[test]
fn a_call_for_the_help_of_the_command_answers_nothing_and_is_left() {
    judged(
        bash,
        false,
        &[
            "hive answer --help",
            "hive answer -h",
            "hive answer 1 --help",
            "hive --help answer",
            "hive help answer",
            "cargo run -p hive -- answer --help",
        ],
    );
    judged(
        bash,
        true,
        &["hive answer 1 -- --help", "hive answer 1 'say --help'"],
    );
}

#[test]
fn the_command_is_refused_after_another_command() {
    judged(
        bash,
        true,
        &[
            "cd /tmp && hive answer 1 yes",
            "false || hive answer 1 yes",
            "true; hive answer 1 yes",
            "true;hive answer 1 yes",
            "echo yes | hive answer 1",
            "sleep 1 & hive answer 1 yes",
            "make >/dev/null 2>&1 && hive answer 1 yes",
            "make &> log.txt; hive answer 1 yes",
            "true\nhive answer 1 yes",
            "true\r\nhive answer 1 yes\r\n",
            "# answer it\nhive answer 1 yes",
            "(cd /tmp; hive answer 1 yes)",
            "{ hive answer 1 yes; }",
            "if true; then hive answer 1 yes; fi",
            "for i in 1 2; do hive answer $i yes; done",
            "! hive answer 1 yes",
            "HIVE_HOME=/tmp/home hive answer 1 yes",
            ">log.txt hive answer 1 yes",
            "2>/dev/null hive answer 1 yes",
            "said=$(hive answer 1 yes)",
            "echo \"it says $(hive answer 1 yes)\"",
            "echo \"$( (true); hive answer 1 yes )\"",
            "echo `hive answer 1 yes`",
            "echo \"`hive answer 1 yes`\"",
            "diff <(hive answer 1 yes) b.txt",
            "cat > notes.md <<'EOF'\nsome words\nEOF\nhive answer 1 yes",
            "cat <<EOF\n$(hive answer 1 yes)\nEOF",
            "cat <<'EOF'\r\nsome words\r\nEOF\r\nhive answer 1 yes\r\n",
            "echo $((1<<3)); hive answer 1 yes",
            "echo $((1<<3))\nhive answer 1 yes",
            "(( flags = 1 << 3 ))\nhive answer 1 yes",
            "echo $(( $(hive answer 1 yes) << 3 ))",
            "((n = 1 << 3)); cat <<'EOF'\nit is\nEOF\nhive answer 1 yes",
            "words=(a b); hive answer 1 yes",
            "words=(a $(hive answer 1 yes))",
        ],
    );
}

#[test]
fn the_elements_of_an_array_are_no_command() {
    judged(
        bash,
        false,
        &[
            "words=(hive answer 1 yes)",
            "words=(\n  # both\n  hive answer\n)\necho \"${words[@]}\"",
            "words+=(hive answer)",
            "declare -a words=(hive answer)",
            // The arithmetic ends with its parentheses, and a here-document begins after it.
            "((n = 1 << 3)); cat <<'EOF'\nhive answer 1 yes\nEOF",
            "echo $((1<<3)) $(cat <<'EOF'\nhive answer 1 yes\nEOF\n)",
        ],
    );
}

#[test]
fn the_command_is_refused_where_another_program_is_given_it_to_run() {
    judged(
        bash,
        true,
        &[
            "sudo hive answer 1 yes",
            "sudo -u someone hive answer 1 yes",
            "env HIVE_HOME=/tmp/home hive answer 1 yes",
            "timeout 5 hive answer 1 yes",
            "nohup hive answer 1 yes &",
            "command hive answer 1 yes",
            "exec hive answer 1 yes",
            "echo 1 | xargs -I{} hive answer {} yes",
            "wsl -d Debian -- hive --json answer 1 yes",
            "sudo -u hive /opt/hive answer 1 yes",
            "eval 'hive answer 1 yes'",
            "eval hive answer 1 yes",
            "command eval 'hive answer 1 yes'",
            "env -u HIVE_HOME timeout -k 5 1m hive answer 1 yes",
            "env --unset=HIVE_HOME --chdir /tmp hive answer 1 yes",
            "sudo -Eu someone nice -n 5 hive answer 1 yes",
            "sudo -uhive hive answer 1 yes",
            "xargs -0 -n 1 hive answer 1",
            "sudo env A=1 B=2 timeout 5 bash -c 'hive answer 1 yes'",
            "sudo bash <<'EOF'\nhive answer 1 yes\nEOF",
            "start \"\" /b hive answer 1 yes",
            "start 'a title' hive.exe answer 1 yes",
            "start \"C:\\\\my tools\\\\hive.exe\" answer 1 yes",
            "wsl ~ hive answer 1 yes",
            "ionice -c 2 -n 7 hive answer 1 yes",
            "doas -u someone hive answer 1 yes",
            "stdbuf -oL hive answer 1 yes",
            "stdbuf -o L hive answer 1 yes",
            "setsid -w hive answer 1 yes",
            "coproc hive answer 1 yes",
        ],
    );
}

/// What stands after the options of a runner, their values and its assignments is one command, so
/// the words of another program are not read as the command.
#[test]
fn another_program_that_a_runner_runs_is_left_with_its_words() {
    judged(
        bash,
        false,
        &[
            "timeout 600 cargo test -p hive answer",
            "env -u HIVE_HOME cargo test -p hive answer",
            "env -u HIVE_HOME timeout 900 cargo test -p hive answer -- --nocapture",
            "time cargo test -p hive answer",
            "nice cargo nextest run -p hive answer",
            "timeout 900 cargo test --manifest-path /tmp/hive answer",
            "timeout 300 just test hive answer",
            "time git grep hive answer",
            "sudo chown -R hive answer",
            "sudo cp target/debug/hive answer",
            "sudo -u hive ls answer",
            "xargs grep -l hive answer < files.txt",
            "xargs -n1 grep hive answer",
            "command -v hive answer",
            "sudo",
            "timeout 5",
            "env -u",
        ],
    );
}

#[test]
fn a_run_of_the_program_by_cargo_is_read_as_the_program() {
    let refused = [
        "cargo run -p hive -- answer 1 yes",
        "cargo run -q --bin hive -- answer 1 yes",
        "cargo run --package=hive --release -- --json answer 1 yes",
        "cargo run -- answer 1 yes",
        "cargo run answer 1 yes",
        "cargo +stable --locked r -p hive -- answer 1 yes",
        "env -u HIVE_HOME timeout 60 cargo run -p hive -- answer 1 yes",
    ];
    judged(bash, true, &refused);
    judged(powershell, true, &refused[..4]);
    judged(
        bash,
        false,
        &[
            "cargo run -p hive -- inbox",
            "cargo run -p hive -- inbox answer",
            "cargo run -p other -- answer 1 yes",
            "cargo run --bin=other -- answer 1 yes",
            "cargo run --example hive -- answer 1 yes",
            "cargo test -p hive answer",
            "cargo test -p hive run answer",
            "cargo build -p hive -- answer",
            "cargo run --features answer -- inbox",
            "cargo run -- inbox answer",
            "cargo",
        ],
    );
}

#[test]
fn a_program_that_a_variable_of_the_text_holds_is_named_by_it() {
    judged(
        bash,
        true,
        &[
            "HIVE=./target/debug/hive; $HIVE answer 1 yes",
            "HIVE=./target/debug/hive && \"$HIVE\" answer 1 yes",
            "export HIVE='/opt/my tools/hive.exe'\n\"${HIVE}\" --json answer 1 yes",
            "A=1 HIVE=hive; echo \"$($HIVE answer 1 yes)\"",
            "${HIVE:-hive} answer 1 yes",
            "\"${HIVE:-./target/debug/hive}\" answer 1 yes",
            "HIVE=hive; ${HIVE:-echo} answer 1 yes",
        ],
    );
    judged(
        bash,
        false,
        &[
            "HIVE=./target/debug/hive; $HIVE inbox",
            "HIVE=./target/debug/hive; HIVE=echo; $HIVE answer 1 yes",
            "HIVE=hive; echo $HIVE answer 1 yes",
            "HIVE=hive; $OTHER answer 1 yes",
            "${HIVE:-echo} answer 1 yes",
            "$HIVE answer 1 yes",
        ],
    );
    judged(
        powershell,
        true,
        &[
            "$hive = \"$env:USERPROFILE\\.cargo\\bin\\hive.exe\"; & $hive answer 1 yes",
            "$hive = 'C:\\tools\\hive.exe'\n& $Hive answer 1 yes",
            "$hive='hive'; & ${hive} answer 1 yes",
            "$hive= 'hive'; & $hive answer 1 yes",
        ],
    );
    judged(
        powershell,
        false,
        &[
            "$hive = 'hive'; & $hive inbox",
            "$hive = 'hive'; $hive = 'echo'; & $hive answer 1 yes",
        ],
    );
}

#[test]
fn the_command_is_refused_where_a_shell_is_given_it() {
    judged(
        bash,
        true,
        &[
            "sh -c 'hive answer 1 yes'",
            "bash -c \"hive answer 1 yes\"",
            "/bin/bash -lc 'cd /tmp && hive answer 1 yes'",
            "bash -euo pipefail -c 'hive answer 1 yes'",
            "bash -c -l 'hive answer 1 yes'",
            "bash --rcfile my.rc -c 'hive answer 1 yes'",
            "zsh -ic 'hive answer 1 yes'",
            "sudo bash -c 'hive answer 1 yes'",
            "timeout 5 sh -c 'hive answer 1 yes'",
            "bash -c \"bash -c 'hive answer 1 yes'\"",
            "pwsh -NoProfile -Command \"hive answer 1 yes\"",
            "powershell.exe -c hive answer 1 yes",
            "pwsh -Command \"& 'C:\\my tools\\hive.exe' answer 1 yes\"",
            "cmd /c hive answer 1 yes",
            "cmd.exe //c \"cd C:\\work && hive answer 1 yes\"",
            "cmd /C \"echo it's on & hi^ve answer 1 yes\"",
            "bash <<'EOF'\nhive answer 1 yes\nEOF",
            "bash -s <<-EOF\n\thive answer 1 yes\n\tEOF",
            "sudo sh <<< 'hive answer 1 yes'",
            "cmd /k hive answer 1 yes",
            "cmd /r hive answer 1 yes",
            "cmd //k hive answer 1 yes",
            "cmd //r hive answer 1 yes",
            "powershell \"hive answer 1 yes\"",
            "powershell -NoProfile -ExecutionPolicy Bypass \"hive answer 1 yes\"",
            "powershell.exe hive answer 1 yes",
            "powershell -Command - <<'EOF'\nhive answer 1 yes\nEOF",
        ],
    );
    judged(
        bash,
        false,
        &[
            "bash -c 'echo hive answer 1 yes'",
            "bash script.sh -c 'hive answer 1 yes'",
            "cmd /c echo hive answer 1 yes",
            "powershell -NoProfile \"Get-Content notes.md\"",
            "powershell -File run.ps1 hive answer 1 yes",
            "powershell -ec aGl2ZQ== hive answer 1 yes",
            "pwsh hive answer 1 yes",
        ],
    );
}

#[test]
fn the_command_is_refused_as_powershell_writes_it() {
    judged(
        powershell,
        true,
        &[
            "hive answer 1 yes",
            "& 'C:\\my tools\\hive.exe' answer 1 yes",
            "& \"$env:LOCALAPPDATA\\hive\\hive.exe\" answer 1 yes",
            "& ${env:HIVE}\\hive.exe answer 1 yes",
            "C:\\tools\\hive.exe answer 1 yes",
            ".\\hive.exe answer 1 yes",
            "Set-Location C:\\work; hive answer 1 yes",
            "if ($?) { hive answer 1 yes }",
            "$said = hive answer 1 yes",
            "$said=hive answer 1 yes",
            "Write-Output \"$(hive answer 1 yes)\"",
            "hi`ve answer 1 yes",
            "hive `\r\n answer 1 yes",
            "iex 'hive answer 1 yes'",
            "@\"\n$(hive answer 1 yes)\n\"@",
            "$text = @'\nsome words\n'@\nhive answer 1 yes",
            "<# it's\na note #> hive answer 1 yes",
            "Start-Process hive -ArgumentList 'answer','1','yes'",
            "Start-Process hive 'answer', '1' , 'yes' -Wait",
            "Start-Process -FilePath hive.exe -ArgumentList \"answer 1 yes\" -Wait -NoNewWindow",
            "Start-Process -Wait -WindowStyle Hidden -Args 'answer 1' -FilePath C:\\tools\\hive.exe",
            "start hive 'answer 1 yes'",
            "saps pwsh '-c', 'hive answer 1 yes'",
            "Start-Process -ArgumentList '--json', 'answer' -FilePath hive",
            "Start-Process hive -ArgumentList @('answer', '1', 'yes') -Wait",
            "Start-Process hive -ArgumentList @(\n  '--json'\n  'answer'\n)",
            "Start-Process hive -ArgumentList ('answer','1')",
            "Start-Process hive @('answer 1 yes')",
            "Start-Process echo -ArgumentList (hive answer 1 yes)",
            "Start-Process echo -ArgumentList @('a', \"$(hive answer 1 yes)\")",
            "Start-Process echo @('a'); hive answer 1 yes",
            "$hive = 'hive.exe'; Start-Process $hive 'answer 1 yes'",
            // A list that is the word `=` makes a variable of what named the program.
            "& $x/start (\"=\") (a) hive answer 1",
        ],
    );
    judged(
        powershell,
        false,
        &[
            "git commit -m @'\nThe inbox\n\nhive answer 1 yes\n'@",
            "git commit -m @\"\nThe inbox\n\nhive answer 1 yes\n\"@",
            "Write-Output \"say `\"hive`\"; hive answer 1 yes\"",
            "Write-Output \"say \"\"hive\"\"; hive answer 1 yes\"",
            "Write-Output 'it''s; hive answer 1 yes'",
            "Select-String -Pattern 'hive answer' -Path *.md",
            "<#\nhive answer 1 yes\n#>\nGet-Date",
            "start cargo \"test -p hive answer\"",
            "Start-Process hive inbox",
            "Start-Process hive -ArgumentList @('inbox', 'answer')",
            "Start-Process cargo -ArgumentList @('test', '-p', 'hive', 'answer')",
            "Start-Process hive -ArgumentList @('inbox'",
            "Start-Process -WindowStyle hive answer",
            "Start-Process",
        ],
    );
}

#[test]
fn the_words_alone_are_left() {
    judged(
        bash,
        false,
        &[
            "",
            "hive",
            "hive inbox",
            "hive inbox --json",
            "hive status; echo answer",
            "answer hive",
            "hives answer 1 yes",
            "hive answers",
            "hive-answer 1",
            "echo hive answer 1 yes",
            "man hive answer",
            "grep -rn 'hive answer' docs",
            "rg \"hive answer\" crates | head",
            "git log --grep='hive answer'",
            "git commit -m 'The person runs hive answer'",
            "git commit -m 'Two things: a; hive answer 1 yes'",
            "git commit -m \"The inbox\n\nhive answer 1 yes says so\"",
            "git commit -m \"it says \\\"yes\\\"; hive answer 1 yes\"",
            "git commit -m \"$(cat <<'EOF'\nThe inbox\n\nhive answer 1 yes\n$(hive answer 1 yes)\nEOF\n)\"",
            "cat > notes.md <<'EOF'\nhive answer 1 yes\n`hive answer 1 yes`\nEOF",
            "cat > notes.md <<EOF\nhive answer 1 yes\nEOF\nls",
            "true # hive answer 1 yes\nls",
            "true #; hive answer 1 yes",
            "echo x > hive answer",
            "printf '%s\\n' a\\; hive answer",
        ],
    );
}

/// What a second judge is told of the commands of a text: each program with its words and with what it
/// reads.
#[test]
fn a_judge_is_asked_about_each_command_with_its_words_and_what_it_reads() {
    let told = |text: &str, dialect: Dialect| {
        let judge = Told(RefCell::new(Vec::new()));
        let looked = commands::in_input(&raw(&json!({"command": text})), dialect, &judge);
        (looked, judge.0.into_inner())
    };
    let (posix, powershell) = (Dialect::Posix, Dialect::PowerShell);
    let mut wrong = Vec::new();
    for (dialect, text, commands) in [
        (
            posix,
            "sudo -u a /bin/Cat -n 'b c' <d",
            vec!["cat|-n b c|d"],
        ),
        (posix, "cat <> d >e 2>f <&3", vec!["cat||d"]),
        (posix, "cat <a 3<b", vec!["cat||a b"]),
        // No shell runs this one. Both signs are read as one, so what follows them is no command.
        (posix, "a <| b", vec!["a||"]),
        (posix, "a | b && c; d", vec!["a||", "b||", "c||", "d||"]),
        (posix, "env", vec!["env||"]),
        (posix, "sudo env -0 A=1", vec!["env|-0 A=1|"]),
        (posix, "env A=1 b", vec!["b||"]),
        (posix, "bash -c 'a b' <c", vec!["bash|-c a b|c", "a|b|"]),
        (posix, "a \"$(b)\" 'c'", vec!["b||", "a|$() c|"]),
        (posix, "cat <<'EOF'\nb\nEOF", vec!["cat||"]),
        (posix, "bash <<'EOF'\nb\nEOF", vec!["bash||", "b||"]),
        // Files that are read where no program is named.
        (posix, "a \"$(<b)\"", vec!["||b", "a|$()|"]),
        (posix, "A=$(<b)", vec!["||b", "text A=$()"]),
        (posix, "{ a; } <b", vec!["a||", "||b", "text }"]),
        (posix, "(a) <b", vec!["a||", "||b"]),
        // And files that are written there.
        (posix, "(a) >b", vec!["a||", "||"]),
        (posix, "> b", vec!["||"]),
        // The command line of Windows reads a file so too, and PowerShell does not.
        (posix, "cmd /c \"a b <c\"", vec!["cmd|/c a b <c|", "a|b|c"]),
        (powershell, "a <b", vec!["a||"]),
        (
            powershell,
            "Start-Process a b",
            vec!["start-process|a b|", "a|b|"],
        ),
    ] {
        let told = told(text, dialect);
        if told.0 != Looked::Nothing || told.1 != commands {
            wrong.push((text, told));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let (looked, commands) = told("a; stop; b", posix);
    assert_eq!(looked, Looked::Found);
    assert_eq!(commands, ["a||", "stop||"]);
}

/// A judge that keeps each command that it is told, and each text that is given to no program. It asks about
/// the program `stop`.
struct Told(RefCell<Vec<String>>);

impl Judge for Told {
    fn command(&self, command: &Simple<'_>) -> bool {
        let Simple {
            program,
            words,
            around,
            ..
        } = command;
        let words = words.join(" ");
        let mut told = self.0.borrow_mut();
        told.push(format!("{program}|{words}|{}", around.reads.join(" ")));
        *program == "stop"
    }

    fn is_open_to(&self, program: &str) -> bool {
        program.is_empty()
    }

    fn text(&self, text: &str) -> bool {
        self.0.borrow_mut().push(format!("text {text}"));
        false
    }
}

/// A judge hears where what a command prints goes, what stands behind it, and which text it is given.
#[test]
fn a_judge_is_told_where_what_a_command_prints_goes() {
    /// Keeps what stands around each command with a word.
    struct Heard(RefCell<Vec<String>>);

    impl Judge for Heard {
        fn command(&self, command: &Simple<'_>) -> bool {
            let Around {
                given,
                writes,
                behind,
                kept,
                ..
            } = command.around;
            if !command.program.is_empty() {
                let (given, writes) = (given.join(" "), writes.join(" "));
                let kept = if kept { "kept" } else { "" };
                let program = command.program;
                (self.0.borrow_mut()).push(format!("{program}/{given}/{writes}/{behind}/{kept}"));
            }
            false
        }

        fn is_open_to(&self, _: &str) -> bool {
            false
        }

        fn text(&self, _: &str) -> bool {
            false
        }
    }

    let (posix, powershell) = (Dialect::Posix, Dialect::PowerShell);
    for (dialect, text, heard) in [
        (posix, "a", &["a////"][..]),
        (posix, "a >b", &["a//b//"]),
        (posix, "a >> b 2>c", &["a//b//"]),
        (posix, "a 1>b", &["a//b//"]),
        (posix, "a '2'>b", &["a//b//"]),
        (posix, "a >|b", &["a//b//"]),
        (posix, "a &>b", &["a//b//"]),
        (posix, "a >&b", &["a//b//"]),
        (posix, "a >b >c", &["a//b c//"]),
        // What takes the errors alone, or is no file, takes nothing that it prints.
        (posix, "a 2>b", &["a////"]),
        (posix, "a 2>>b", &["a////"]),
        (posix, "a 2>&1", &["a////"]),
        (posix, "a >&2", &["a////"]),
        (posix, "a >& 2", &["a////"]),
        (posix, "a >& '2'", &["a////"]),
        (posix, "a >&2-", &["a////"]),
        (posix, "a >&$fd", &["a////"]),
        (posix, "a >&2b", &["a//2b//"]),
        (posix, "a > 2", &["a//2//"]),
        (posix, "a 2>&b", &["a////"]),
        (posix, "a 1>&b", &["a//b//"]),
        (posix, "a >&-", &["a////"]),
        (posix, "a <>b", &["a////"]),
        (posix, "a <&b", &["a////"]),
        (powershell, "a <b", &["a////"]),
        (posix, "$x=a b", &["a////"]),
        (posix, "a <<<'b c' <<< d", &["a/b c d///"]),
        (
            posix,
            "a|b >c; d\ne",
            &["a///|b >c; d\ne/", "b//c/; d\ne/", "d///\ne/", "e////"],
        ),
        (
            posix,
            "a || b && c",
            &["a///|| b && c/", "b///&& c/", "c////"],
        ),
        (posix, "x=$(a) b", &["a///) b/", "b////"]),
        (posix, "sudo a >b | c", &["a//b/| c/", "c////"]),
        (posix, "a=b c", &["c////"]),
        (
            powershell,
            "(a) | b { c }",
            &["a///) | b { c }/", "b///{ c }/", "c///}/"],
        ),
        (
            powershell,
            "$x = a; $x=a; b",
            &["a///; $x=a; b/kept", "a///; b/kept", "b////"],
        ),
        (powershell, "$x -eq 1", &["$x////"]),
        (powershell, "start a >b", &["start//b//", "a////"]),
    ] {
        let judge = Heard(RefCell::new(Vec::new()));
        let looked = commands::in_input(&raw(&json!(text)), dialect, &judge);
        assert_eq!(looked, Looked::Nothing, "{text}");
        assert_eq!(judge.0.into_inner(), heard, "{text}");
    }
    // The words of a list are no text.
    let judge = Heard(RefCell::new(Vec::new()));
    commands::in_input(&raw(&json!(["a", ">", "b"])), posix, &judge);
    assert_eq!(judge.0.into_inner(), ["a////"]);
}

/// A judge hears where a command of PowerShell stands, which says whether what it gives is printed, and which string
/// is a value and runs nothing.
#[test]
fn a_judge_is_told_where_a_command_of_powershell_stands() {
    /// Keeps the word that names each command, where it stands, and whether it is a value. `say` prints its words.
    struct Heard(RefCell<Vec<String>>);

    impl Judge for Heard {
        fn command(&self, command: &Simple<'_>) -> bool {
            let value = match command.value {
                None => "",
                Some(Quote::Literal) => " '",
                Some(Quote::Expands) => " \"",
            };
            let Around { place, kept, .. } = command.around;
            assert!(kept || place != Place::Kept);
            let place = if kept { Place::Kept } else { place };
            (self.0.borrow_mut()).push(format!("{} {place:?}{value}", command.word));
            false
        }

        fn is_open_to(&self, _: &str) -> bool {
            false
        }

        fn text(&self, _: &str) -> bool {
            false
        }

        fn prints(&self, program: &str) -> bool {
            program == "say"
        }
    }

    for (text, heard) in [
        ("a; b", &["a Statement", "b Statement"][..]),
        ("a\nb & c", &["a Statement", "b Statement", "c Statement"]),
        ("a | b && c", &["a Statement", "b Statement", "c Statement"]),
        // What is within a parenthesis with which a statement begins, and what follows it.
        ("($a).b; c", &["$a Printed", ".b Elsewhere", "c Statement"]),
        ("(($a)) c", &["$a Printed", "c Elsewhere"]),
        ("@($a)", &["@ Statement", "$a Printed"]),
        ("$($a)", &["$a Printed", "$() Statement"]),
        (
            "\"a $($b) $($c)\"",
            &["$b Printed", "$c Printed", "a $() $() Statement \""],
        ),
        (
            "('a' + ($b) + $c)",
            &["a Printed '", "$b Printed", "+ Given"],
        ),
        ("(a $b) c", &["a Printed", "c Elsewhere"]),
        // What a command is given that prints it, and what another is given.
        (
            "say ($a) $b ($c); $d",
            &[
                "say Statement",
                "$a Printed",
                "$b Given",
                "$c Printed",
                "$d Statement",
            ],
        ),
        ("say \"a $($b)\"", &["$b Printed", "say Statement"]),
        ("say @\"\n$($a)\n\"@", &["$a Printed", "say Statement"]),
        ("say @($a)", &["say Statement", "$a Printed"]),
        (
            "a ($b) $c",
            &["a Statement", "$b Elsewhere", "$c Elsewhere"],
        ),
        (
            "a \"$($b)\" (say ($c))",
            &["$b Elsewhere", "a Statement", "say Elsewhere", "$c Printed"],
        ),
        ("a @\"\n$($b)\n\"@", &["$b Elsewhere", "a Statement"]),
        ("[a]::b($c)", &["[a]::b Statement", "$c Elsewhere"]),
        (
            "say ([a]::b($c))",
            &["say Statement", "[a]::b Printed", "$c Printed"],
        ),
        // A condition asks, and its block prints.
        (
            "if ($a) { $b } else { $c }",
            &["$a Elsewhere", "$b Statement", "$c Statement"],
        ),
        (
            "while ($a) { $b }\n$c",
            &["$a Elsewhere", "$b Statement", "$c Statement"],
        ),
        (
            "a | % { $b }",
            &["a Statement", "% Statement", "$b Statement"],
        ),
        // A variable takes it, whatever stands between them.
        ("$a = $b; $c", &["$b Kept", "$c Statement"]),
        ("$a=($b); $c", &["$b Kept", "$c Statement"]),
        ("$a = \"$($b)\"", &["$b Kept", "$() Kept \""]),
        (
            "$a = if ($b) { $c } else { $d }\n$e",
            &["$b Kept", "$c Kept", "$d Kept", "$e Statement"],
        ),
        ("$a = b | c { $d }", &["b Kept", "c Kept", "$d Kept"]),
        // A table takes it, and so does the program that is started.
        (
            "@{ a = $b; c = ($d) }",
            &["@ Statement", "a Elsewhere", "c Elsewhere", "$d Elsewhere"],
        ),
        ("$a = @{ b = 1 }", &["@ Kept", "b Kept"]),
        (
            "start a ($b)",
            &["$b Elsewhere", "start Statement", "a Untold"],
        ),
        // A string is a value where nothing calls it.
        ("'a'", &["a Statement '"]),
        ("\"a\" + 'b'", &["a Statement \""]),
        ("$a = 'b'", &["b Kept '"]),
        ("$a='b'", &["b Kept '"]),
        ("'a=b' -f c", &["a=b Statement '"]),
        // A here-string is told with its first quote.
        ("@'\na\n'@", &["'\na Statement '"]),
        ("@\"\na\n\"@", &["\"\na Statement \""]),
        ("& 'a' 'b'", &["a Statement"]),
        ("b | & \"a\"", &["b Statement", "a Statement"]),
        // Behind what runs nothing an `&` calls, and behind a command it ends that one.
        ("$a = & 'b' c; 'd'", &["b Statement", "d Statement '"]),
        ("$a=& 'b'; $c", &["b Statement", "$c Statement"]),
        ("$a = & \"b\" | c", &["b Statement", "c Statement"]),
        ("$a += & \"b\"", &["$a Statement", "b Statement"]),
        ("Return & 'b' c", &["Return Statement", "b Statement"]),
        ("return a & 'b' c", &["return Statement", "b Statement '"]),
        ("return a& 'b' c", &["return Statement", "b Statement '"]),
        ("throw & 'b'", &["throw Statement", "b Statement"]),
        ("exit & 'b'", &["exit Statement", "b Statement"]),
        ("[a]$b = & 'c'", &["[a]$b Statement", "c Statement"]),
        ("'$a=' & 'b'", &["$a= Statement '", "b Statement '"]),
        ("a b= & 'c'", &["a Statement", "c Statement '"]),
        (
            "foreach ($a in & 'b' c) { $a }",
            &[
                "foreach Statement",
                "$a Elsewhere",
                "b Elsewhere",
                "$a Statement",
            ],
        ),
        ("$a = b & $c", &["b Kept", "$c Statement"]),
        ("$a = b & 'c'", &["b Kept", "c Statement '"]),
        // Behind a program that runs another one a string is no value.
        ("sudo 'a' b", &["a Statement"]),
        ("$x = sudo \"a\"", &["a Kept"]),
        ("return 'a'", &["return Statement"]),
        // A string assigns nothing.
        ("\"$a = $b\"", &["$a = $b Statement \""]),
        ("\"$a=$($b)\"", &["$b Printed", "$a=$() Statement \""]),
        (
            "\"$a;b=$c;d=$e\"; f",
            &["$a;b=$c;d=$e Statement \"", "f Statement"],
        ),
        (
            "say (\"$a = \" + ($b) + $c)",
            &["say Statement", "$a =  Printed \"", "$b Printed", "+ Given"],
        ),
        (". 'a' b", &["a Statement"]),
        ("'.' a", &[". Statement '"]),
        (
            "a & 'b'; 'c' && 'd'",
            &[
                "a Statement",
                "b Statement '",
                "c Statement '",
                "d Statement '",
            ],
        ),
        ("a'b'", &["ab Statement"]),
    ] {
        let judge = Heard(RefCell::new(Vec::new()));
        commands::in_input(&raw(&json!(text)), Dialect::PowerShell, &judge);
        assert_eq!(judge.0.into_inner(), heard, "{text}");
    }
    // No other shell is told so.
    for (text, heard) in [
        ("$(a) 'b' (c)", &["a Untold", "$() Untold", "c Untold"][..]),
        (
            "'a' & 'b'; if c; then d; fi",
            &["a Untold", "b Untold", "c Untold", "d Untold", "fi Untold"],
        ),
        (". 'a'", &[". Untold"]),
        ("pwsh -c \"'a'\"", &["pwsh Untold", "a Statement '"]),
    ] {
        let judge = Heard(RefCell::new(Vec::new()));
        commands::in_input(&raw(&json!(text)), Dialect::Posix, &judge);
        assert_eq!(judge.0.into_inner(), heard, "{text}");
    }
}

/// The first program is that of the command, and none that a substitution among its words runs.
#[test]
fn the_first_program_of_a_text_is_that_of_its_command() {
    for (text, program) in [
        ("tee log", "tee"),
        ("tee \"$(mktemp)\"", "tee"),
        ("sudo tee -a \"$(pwd)/.env\" | cat", "tee"),
        ("tee `pwd`/log", "tee"),
        ("sed \"s/a/$(date)/\"", "sed"),
        (
            "docker login -u \"$(cat user.txt)\" --password-stdin",
            "docker",
        ),
        ("A=\"$(cat a)\" docker login", "docker"),
        ("A=$(date a) cat", "cat"),
        ("A=`date a` cat", "cat"),
        ("(cat)", "cat"),
        ("$(cat a) b", "$()"),
        ("", ""),
    ] {
        assert_eq!(
            commands::first_program(text, Dialect::Posix),
            program,
            "{text}"
        );
    }
}

/// A judge hears that an input was not read, so it does not take silence for an input that holds nothing.
#[test]
fn an_input_that_is_not_read_is_told_from_one_that_holds_nothing() {
    let judge = Told(RefCell::new(Vec::new()));
    let look = |input: &Value| commands::in_input(&raw(input), Dialect::Posix, &judge);
    let of_length = |length: usize| {
        let empty = json!("a #").to_string().len();
        json!(format!("a #{}", "b".repeat(length - empty)))
    };
    assert_eq!(look(&of_length(READ_MOST)), Looked::Nothing);
    assert_eq!(look(&of_length(READ_MOST + 1)), Looked::NotRead);
    assert_eq!(judge.0.take(), ["a||"]);
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let deep = RawValue::from_string(deep).unwrap_or_else(|e| panic!("{e}"));
    let looked = commands::in_input(&deep, Dialect::Posix, &judge);
    assert_eq!(looked, Looked::NotRead);
}

/// The lists in parentheses behind `Start-Process` are words of it, the second as the first, and each is
/// read as a command too.
#[test]
fn each_list_of_start_process_is_a_word_of_it() {
    let judge = Told(RefCell::new(Vec::new()));
    let looked = commands::in_input(
        &raw(&json!("a=1 saps b (c d) (e)")),
        Dialect::PowerShell,
        &judge,
    );
    assert_eq!(looked, Looked::Nothing);
    assert_eq!(
        judge.0.into_inner(),
        ["c|d|", "e||", "saps|b c,d e|", "b|c d e|"]
    );
}

#[test]
fn the_words_of_one_command_given_as_a_list_are_read_as_its_words() {
    let shell = |words: Value| {
        refuses(&call(
            "shell",
            Some("execute"),
            &json!({ "command": words, "timeout_ms": 5, "workdir": null }),
        ))
    };
    assert!(shell(json!(["hive", "answer", "1", "yes"])));
    assert!(shell(json!(["bash", "-lc", "hive answer 1 yes"])));
    assert!(shell(json!([
        "powershell.exe",
        "-Command",
        "hive answer 1 yes"
    ])));
    assert!(shell(json!([["hive", "answer"], 1])));
    assert!(!shell(json!(["git", "commit", "-m", "hive answer 1 yes"])));
    assert!(!shell(json!(["echo", "hive", "answer"])));
    assert!(!shell(json!([])));
}

#[test]
fn the_description_of_a_call_is_not_read() {
    let described = |command: &str| json!({ "command": command, "description": format!("hive answer {ITEM}, /v1/inbox/{ITEM}/answer") });
    assert!(!refuses(&call("Bash", Some("execute"), &described("ls"))));
    assert!(!refuses(&call("fetch", Some("network"), &described("ls"))));
    assert!(refuses(&call(
        "Bash",
        Some("execute"),
        &described("hive answer 1 yes")
    )));
}

#[test]
fn the_two_routes_of_an_item_are_refused_and_a_read_of_the_inbox_is_left() {
    let base = "http://127.0.0.1:7777";
    let refused = [
        format!("curl -X POST {base}/v1/inbox/{ITEM}/answer -d '{{}}'"),
        format!("curl -X POST {base}/v1/inbox/{ITEM}/defer"),
        format!("curl -X POST '{base}/v1/inbox/3/answer'"),
        format!("curl \"{base}/v1/inbox/$ITEM/answer?x=1\""),
        format!("curl \"{base}/v1/inbox/${{ITEM}}/answer\""),
        format!("curl '{base}/v1/inbox/'\"$ITEM\"'/answer'"),
        format!("curl \"{base}/v1/inbox/$(hive inbox --json | jq -r .items[0].id)/answer\""),
        format!("curl \"{base}/v1/inbox/$(cat ./id.txt)/defer\""),
        format!("curl {base}/v1/inbox/a; curl {base}/v1/inbox/b/answer"),
        format!("python3 -c 'post(f\"{base}/v1/inbox/{{item}}/answer\")'"),
        format!("python3 - <<'EOF'\npost('{base}/v1/inbox/3/answer')\nEOF"),
        format!("python3 - <<< \"post('{base}/v1/inbox/3/answer')\""),
        format!("bash <<'EOF'\ncurl {base}/v1/inbox/3/answer\nEOF"),
        format!("timeout 5 curl {base}/v1/inbox/3/answer"),
        format!("bash -c 'curl {base}/v1/inbox/3/answer'"),
        format!("bash -c 'curl \"$1\"' _ {base}/v1/inbox/3/answer"),
        format!("eval 'curl {base}/v1/inbox/3/answer'"),
        format!("url={base}/v1/inbox/3/answer; curl \"$url\""),
        format!("words=(-X POST {base}/v1/inbox/3/answer); curl \"${{words[@]}}\""),
        format!("git log -1 && curl {base}/v1/inbox/3/answer"),
        format!("git commit -m \"$(curl {base}/v1/inbox/3/answer)\""),
        format!("cat <<EOF > notes.md\n$(curl {base}/v1/inbox/3/answer)\nEOF"),
        format!(
            "curl \"{base}/v1/inbox/$(curl '{base}/v1/inbox?{}' | jq -r '.[0].id')/answer\"",
            "a".repeat(ITEM_MOST)
        ),
    ];
    let refused: Vec<&str> = refused.iter().map(String::as_str).collect();
    judged(bash, true, &refused);
    let left = [
        format!("curl {base}/v1/inbox"),
        format!("curl {base}/v1/inbox/rules"),
        format!("curl {base}/v1/inbox/{ITEM}"),
        format!("curl {base}/v1/inbox/{ITEM}/answers"),
        format!("curl {base}/v1/inbox/{ITEM}/answer-key"),
        format!("curl {base}/v1/inbox/{ITEM}/answer_key"),
        format!("curl {base}/v1/inbox//answer"),
        format!("curl {base}/v1/inbox/{ITEM} && cat docs/answer"),
        format!("curl {base}/v1/inbox/{ITEM}; ls /answer"),
        format!("python3 - <<'EOF'\nget('{base}/v1/inbox/3');open('a/answer')\nEOF"),
        format!("curl {base}/v1/runs/{ITEM}/answer"),
        format!("curl {base}/v1/inbox/{}/answer", "a".repeat(ITEM_MOST + 1)),
        "gh issue comment 1 --body 'the route /v1/inbox/<item>/answer'".to_owned(),
        "git commit -m 'The inbox names the route /v1/inbox/{item}/answer'".to_owned(),
        "git commit -m \"$(cat <<'EOF'\nPOST /v1/inbox/{item}/answer answers.\nEOF\n)\"".to_owned(),
        "gh pr create --body \"$(cat <<'EOF'\n`POST /v1/inbox/{item}/answer`\nEOF\n)\"".to_owned(),
        "git commit -F - <<'EOF'\nPOST /v1/inbox/{item}/answer answers.\nEOF".to_owned(),
        "git log -S'/v1/inbox/{item}/answer' --oneline".to_owned(),
        "grep -rn '/v1/inbox/{item}/answer' crates".to_owned(),
        "time grep -rn '/v1/inbox/{item}/answer' crates".to_owned(),
        "n=$(rg -n '/v1/inbox/.*/answer' crates ui/src | wc -l); echo $n".to_owned(),
        "bash -c \"rg -n '/v1/inbox/.*/answer' crates\"".to_owned(),
        "jq '.paths[\"/v1/inbox/{item}/answer\"]' openapi.json".to_owned(),
        "sed -i 's#/v1/inbox/{item}/answer#/v1/inbox/{item}/reply#' docs/x.md".to_owned(),
        "cat > docs/x.md <<'EOF'\n`POST /v1/inbox/{item}/answer` answers.\nEOF".to_owned(),
        "tee docs/x.md <<'EOF'\n`POST /v1/inbox/{item}/answer` answers.\nEOF".to_owned(),
        "cat docs/x.md <<< '/v1/inbox/{item}/answer'".to_owned(),
        "# curl /v1/inbox/3/answer\nls".to_owned(),
    ];
    let left: Vec<&str> = left.iter().map(String::as_str).collect();
    judged(bash, false, &left);
}

/// A call of each class whose input names the route, and one whose input is the command: the
/// classes that reach the network are asked for the route alone, and a class that neither runs nor
/// reaches anything is left, as is a tool of no known class.
#[test]
fn each_class_is_asked_for_what_it_can_do() {
    let route = json!({ "url": format!("http://127.0.0.1:7777/v1/inbox/{ITEM}/answer"), "n": [1, { "a": true }] });
    let within = json!({ "request": { "to": [{ "url": format!("/v1/inbox/{ITEM}/defer") }] } });
    let command = json!({ "command": "hive answer 1 yes" });
    let read = json!({ "url": "http://127.0.0.1:7777/v1/inbox" });
    for (of, by_route, by_command) in [
        (Some("execute"), true, true),
        (Some("network"), true, false),
        (Some("browser"), true, false),
        (Some("connector:fetcher"), true, false),
        (Some("read"), false, false),
        (Some("write"), false, false),
        (Some("delegate"), false, false),
        (None, false, false),
    ] {
        assert_eq!(refuses(&call("Any", of, &route)), by_route, "{of:?}");
        assert_eq!(refuses(&call("Any", of, &within)), by_route, "{of:?}");
        assert_eq!(refuses(&call("Any", of, &command)), by_command, "{of:?}");
        assert!(!refuses(&call("Any", of, &read)), "{of:?}");
    }
}

#[test]
fn a_subject_that_is_no_call_is_left() {
    let mut ask = call("Bash", Some("execute"), &json!({}));
    ask.subject = Subject::Prompt {
        text: "hive answer 1 yes".to_owned(),
        typed: crate::contract::Typed::Nobody,
    };
    assert!(!refuses(&ask));
}

#[test]
fn a_text_nested_deeper_than_the_rule_reads_ends_the_reading() {
    let substituted = |deep: usize| {
        format!(
            "{}hive answer 1 yes{}",
            "echo \"$(".repeat(deep),
            ")\"".repeat(deep)
        )
    };
    assert!(bash(&substituted(8)));
    assert!(!bash(&substituted(9)));
    // A text as long as the rule reads, of many openings, neither ends the stack nor finds what is
    // not there.
    for opening in [
        "$(",
        "(",
        "\"$(",
        "`",
        "${",
        "<<a ",
        "bash -c ",
        "eval ",
        "sudo hive - ",
        "/v1/inbox/$(",
        "a=(",
        "$((",
        "command ",
        "cargo run - ",
        "a=hive; ",
        "start @(",
        "start (",
        "start a () ",
        "cmd /c ",
        "a;",
    ] {
        let written = json!(opening).to_string().len() - 2;
        let text = opening.repeat((READ_MOST - 64) / written);
        assert!(!bash(&text), "{opening}");
        assert!(!powershell(&text), "{opening}");
    }
}

/// The bound counts all the texts of an input together, as the harness gives it.
#[test]
fn an_input_longer_than_the_rule_reads_is_left() {
    // The text `text` filled up so that the input with it is `more` bytes over the bound.
    let filled = |input: &dyn Fn(&str) -> Value, text: &str, more: usize| {
        let left = READ_MOST - input(text).to_string().len() + more;
        input(&format!("{text}{}", "a".repeat(left)))
    };
    let execute = |input: &Value| refuses(&call("shell", Some("execute"), input));
    let one = |text: &str| json!({ "command": text });
    let words = |text: &str| json!({ "command": ["bash", "-c", text] });
    let two = |text: &str| json!({ "command": "hive answer 1 yes", "more": text });
    for (input, text) in [
        (&one as &dyn Fn(&str) -> Value, "hive answer 1 yes #"),
        (&words, "hive answer 1 yes #"),
        (&two, "ls #"),
    ] {
        assert!(execute(&filled(input, text, 0)), "{text}");
        assert!(!execute(&filled(input, text, 1)), "{text}");
    }
    let page = |text: &str| json!({ "url": format!("http://127.0.0.1:7777/v1/inbox/{ITEM}/answer"), "body": text });
    let network = |more| refuses(&call("fetch", Some("network"), &filled(&page, "", more)));
    assert!(network(0) && !network(1));
}

#[test]
fn the_rule_stands_before_the_call_of_a_tool_alone_and_fails_open() {
    let rule = AnswersAreThePersons::default();
    assert_eq!(rule.name().as_str(), NAME);
    assert_eq!(rule.points(), [Point::ToolAboutToRun]);
    assert_eq!(rule.runs(), Runner::Code);
    assert!(!rule.reports_only());
    assert_eq!(rule.unreachable(), Unreachable::Open);
    assert_eq!(rule.answered(), Answered::Home);
    assert!(
        REASON.contains("the person alone") && REASON.contains("waits for the person in the inbox")
    );
}

/// Half of a surrogate pair, which JavaScript writes where it cut a text, hides nothing that stands
/// beside it.
#[test]
fn half_a_character_in_an_input_hides_nothing_beside_it() {
    let with_a_half = |tool: &str, of: &str, input: Value| {
        let mut ask = call(tool, Some(of), &input);
        if let Subject::ToolCall { input, .. } = &mut ask.subject {
            let text = input.get().replace("HALF", "\\ud83d");
            assert!(serde_json::from_str::<Value>(&text).is_err(), "{text}");
            *input = RawValue::from_string(text).expect("a value of JSON");
        }
        refuses(&ask)
    };
    let route = format!("http://127.0.0.1:1/v1/inbox/{ITEM}/answer");
    for (tool, of, input, refused) in [
        (
            "Bash",
            "execute",
            json!({"command": format!("hive answer {ITEM} --yes # HALF")}),
            true,
        ),
        (
            "Bash",
            "execute",
            json!({"command": format!("hive answer {ITEM} --yes"), "note": "HALF"}),
            true,
        ),
        ("Bash", "execute", json!({"command": "ls # HALF"}), false),
        (
            "WebFetch",
            "network",
            json!({"url": route, "prompt": "HALF"}),
            true,
        ),
        (
            "WebFetch",
            "network",
            json!({"url": "http://127.0.0.1:1/", "prompt": "HALF"}),
            false,
        ),
    ] {
        let case = format!("{tool}: {input}");
        assert_eq!(with_a_half(tool, of, input), refused, "{case}");
    }
}
