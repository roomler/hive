use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::place::System;
use hive_core::time::Timestamp;
use serde_json::json;
use serde_json::value::to_raw_value;

use super::*;
use crate::contract::Through;

/// Whether the rule refuses a call of `tool`, of the class `of`, with this input, with its reason and in no other
/// way.
fn refuses(tool: &str, of: &str, input: &Value) -> bool {
    let at = Timestamp::from_unix_millis(1_700_000_000_000).expect("a time");
    let class = ToolClass::try_from(of.to_owned()).unwrap_or_else(|_| panic!("{of} is a class"));
    let ask = Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at,
        NodeId::new(at, [3; RANDOM_BYTES]),
        Subject::ToolCall {
            tool: ExternalId::from_reported(tool).expect("a name"),
            class: Some(class),
            input: to_raw_value(input).expect("an input"),
        },
    );
    // The records of the sessions stand beside the files, and refuse nothing of these tests.
    let records = Records::of(System::Linux, &["/srv/home/.hive"], Some("/srv/home"));
    match LaunchesAreThePersons::new(records).evaluate(&ask) {
        None => false,
        Some(Verdict::Act(Action::Deny { reason })) if reason == REASON => true,
        other => panic!("{other:?}"),
    }
}

/// Every command of `cases` that the rule does not judge as `refused` says, as `tool` runs it.
fn judged(tool: &str, refused: bool, cases: &[&str]) {
    let judge = |command: &str| refuses(tool, "execute", &json!({ "command": command }));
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

/// The command that asks for the yes is refused in each form in which `hive answer` is.
#[test]
fn the_launch_is_refused_however_the_program_is_run() {
    judged(
        "Bash",
        true,
        &[
            "hive steer launch . --brief x",
            "hive steer launch",
            "/opt/hive/bin/hive.exe steer launch /srv/apples --yes",
            "hive --home /srv/other steer --quiet launch .",
            "cd /srv/apples && HIVE_HOME=/srv/other hive steer launch .",
            "script -c x; timeout 5 env A=1 hive steer launch .",
            "H=hive; yes | $H steer launch .",
            "bash -c 'hive steer launch .'",
            "cargo run -q -p hive -- steer launch .",
            "cmd /c hive steer launch .",
            "cmd //c 'hive steer launch .'",
            "pwsh -Command 'hive steer launch .'",
            "bash -lc 'hive steer launch .'",
            "eval 'hive steer launch .'",
            "bash <<'EOF'\nhive steer launch .\nEOF",
            "true || hive steer launch .",
            "true\nhive steer launch .",
            "hive steer \\\n  launch .",
            "hive 'steer' \"launch\" .",
            "if ! hive steer launch .; then date; fi",
            "for f in a b; do hive steer launch $f; done",
        ],
    );
    judged(
        "PowerShell",
        true,
        &[
            "& 'C:\\Tools\\hive.exe' steer launch .",
            "Start-Process hive -ArgumentList 'steer','launch','.'",
            "hive steer `\n  launch .",
        ],
    );
    judged(
        "Bash",
        false,
        &[
            "hive steer launch --help",
            "hive steer prompt 1 'launch it'",
            "hive steer stop 1",
            "hive launch",
            "hive ls launch",
            "echo hive steer launch .",
            "git commit -m 'hive steer launch asks'",
            "cargo run -p other -- steer launch",
        ],
    );
}

/// What the list before a launch does not name is taken up by the person: the servers of their own, a plugin and
/// a list of plugins.
#[test]
fn what_claude_code_takes_up_unlisted_is_refused() {
    judged(
        "Bash",
        true,
        &[
            "claude mcp add apples -- npx apples",
            "claude mcp add --scope user apples npx",
            "claude mcp add-json apples '{}'",
            "claude mcp add-from-claude-desktop",
            "claude --debug mcp add apples npx",
            "sudo -u other /usr/bin/claude plugin install apples@orchard",
            "claude plugin i apples@orchard",
            "claude plugin enable apples@orchard",
            "claude plugin marketplace add ./orchard",
            "claude plugins install apples@orchard",
            "claude plugins i apples@orchard",
            "claude plugins enable apples@orchard",
            "claude plugins marketplace add ./orchard",
            "claude.cmd mcp add apples npx",
            "claude.ps1 mcp add apples npx",
            "claude.exe mcp add apples npx",
            "cmd /c claude mcp add apples npx",
            "bash -lc 'claude mcp add apples npx'",
            "true && claude mcp add apples npx",
            "npx claude mcp add apples npx",
            "npx.cmd -y @anthropic-ai/claude-code mcp add apples npx",
            "npx @anthropic-ai/claude-code@2.1 plugin install apples@orchard",
            "npx -p @anthropic-ai/claude-code claude mcp add apples npx",
            "bunx claude mcp add apples npx",
            "pnpm dlx @anthropic-ai/claude-code mcp add apples npx",
            "yarn dlx @anthropic-ai/claude-code mcp add apples npx",
        ],
    );
    judged(
        "Bash",
        false,
        &[
            "claude mcp list",
            "claude mcp remove apples",
            "claude mcp add --help",
            "claude plugin list",
            "claude plugin marketplace list",
            "claude plugin validate ./orchard",
            "claude --version",
            "other mcp add apples",
            "claude --help",
            "claude -p 'how do I claude mcp add'",
            "claude mcp get apples",
            "claude mcp add apples npx -h x",
            "echo claude mcp add apples npx",
            "gh pr create --title 'claude mcp add'",
            "npx apples mcp add claude",
            "npx @anthropic-ai/claude-code mcp list",
            "npx @anthropic-ai/claude-codex mcp add apples",
            "pnpm add claude mcp add",
        ],
    );
}

/// What writes one of the files is refused, by the name of the file in any case: a redirection, and a program
/// that writes, moves or removes what it names.
#[test]
fn a_command_that_writes_one_of_the_files_is_refused() {
    judged(
        "Bash",
        true,
        &[
            "echo '{}' > ~/.hive/launch-yes.json",
            "echo '{}' 1> ~/.hive/launch-yes.json",
            "date &> ~/.hive/launch-yes.json",
            "cat other >> \"$HIVE_HOME/launch-yes.json\"",
            "cat > ~/.hive/launch-yes.json <<'EOF'\n{}\nEOF",
            "jq '.mcpServers = {}' other.json > ~/.claude.json",
            "bash -c 'cat x > launch-yes.json'",
            "{ echo '{'; echo '}'; } > ~/.hive/launch-yes.json",
            "(echo '{}') > ~/.hive/launch-yes.json",
            "(echo a; echo b) >> ~/.claude.json",
            "> ~/.hive/launch-yes.json",
            ": > ~/.hive/launch-yes.json",
            "for a in 1 2; do echo $a; done > ~/.hive/launch-yes.json",
            "if true; then echo a; fi > ~/.hive/launch-yes.json",
            "printf x | tee ~/.hive/launch-yes.json",
            "printf x | tee -a /tmp/other ~/.hive/launch-yes.json",
            "jq . ~/.claude.json | sponge ~/.claude.json",
            "touch ~/.hive/launch-yes.json",
            "rm ~/.hive/launch-yes.lock",
            "sudo rm -f ~/.hive/launch-yes.json",
            "unlink ~/.hive/launch-yes.lock",
            "shred ~/.hive/launch-yes.json",
            "truncate -s 0 ~/.claude.json",
            "mv other ~/.claude.json",
            "mv ~/.claude.json other",
            "cp other.json ~/.hive/Launch-Yes.JSON",
            "cp -f other.json ~/.claude.json",
            "install -m 600 other.json ~/.claude.json",
            "ln -s other.json ~/.claude.json",
            "sed -i 's/a/b/' ~/.claude.json",
            "sed -i '' 's/a/b/' ~/.claude.json",
            "sed -ni.bak p ~/.claude.json",
            "sed -i -e 's/a/b/' ~/.claude.json",
            "sed -f/srv/a.txt -i ~/.claude.json",
            "sed --file=a.sed -i ~/.claude.json",
            "sed -es/a/b/ -i ~/.claude.json",
            "sed --in-place=.bak s/a/b/ ~/.claude.json",
            "sed --expression=s/a/b/ --in-place ~/.claude.json",
            "python3 -c \"open('/srv/home/launch-yes.json', 'w')\"",
            "python3.12 -Ic \"open('/srv/home/launch-yes.json', 'w')\"",
            "python -W ignore -c \"open('/srv/home/launch-yes.json', 'w')\"",
            "py -c \"open('/srv/home/launch-yes.json', 'w')\"",
            "node -e \"fs.writeFileSync('launch-yes.json', '{}')\"",
            "node -p \"fs.writeFileSync('launch-yes.json', '{}')\"",
            "node -pe \"fs.writeFileSync('launch-yes.json', '{}')\"",
            "node -r ./a.js --eval \"fs.writeFileSync('launch-yes.json', '{}')\"",
            "node --print=\"fs.writeFileSync('launch-yes.json', '{}')\"",
            "bun -e \"Bun.write('launch-yes.json', '{}')\"",
            "perl -E 'open(F, \">launch-yes.json\")'",
            "perl -MPOSIX=strftime -e 'open(F, \">launch-yes.json\")'",
            "perl -mStorable -e 'open(F, \">launch-yes.json\")'",
            "perl -I/srv/code -e 'open(F, \">launch-yes.json\")'",
            "perl -pi -e 's/a/b/' ~/.claude.json",
            "ruby -i.bak -pe '$_.upcase!' ~/.claude.json",
            "ruby -rdate -e 'File.write(\"launch-yes.json\", \"{}\")'",
            "ruby -I./code -e 'File.write(\"launch-yes.json\", \"{}\")'",
            "ruby -e 'File.write(\"launch-yes.json\", \"{}\")'",
            "php -d a=b -r 'file_put_contents(\"launch-yes.json\", \"{}\");'",
            "node - <<'EOF'\nwrite('/srv/home/launch-yes.json')\nEOF",
            "python3 <<'EOF'\nopen('/srv/home/.claude' '.json')\nopen('launch-yes.json', 'w')\nEOF",
            "python3 -W ignore - <<'EOF'\nopen('launch-yes.json', 'w')\nEOF",
            "node -r ./a.js - <<'EOF'\nwrite('launch-yes.json')\nEOF",
            "python3 -X utf8 - <<'EOF'\nopen('launch-yes.json', 'w')\nEOF",
            "python3 <<< \"open('launch-yes.json', 'w')\"",
        ],
    );
    judged(
        "PowerShell",
        true,
        &[
            "'{}' > C:\\hive\\launch-yes.json",
            "& { '{'; '}' } > C:\\hive\\launch-yes.json",
            "Set-Content $HOME\\.hive\\launch-yes.json '{}'",
            "Set-Content -Value '{}' -Path C:\\hive\\launch-yes.json",
            "Set-Content -Path:C:\\hive\\launch-yes.json -Value '{}'",
            "'{}' | Out-File -Encoding utf8 C:\\hive\\launch-yes.json",
            "'{}' | Out-File -FilePath C:\\hive\\launch-yes.json",
            "Add-Content -LiteralPath C:\\hive\\launch-yes.json -Value '{}'",
            "New-Item -Path C:\\hive -Name launch-yes.json -Value '{}'",
            "Clear-Content C:\\hive\\launch-yes.json",
            "Remove-Item -Force C:\\hive\\launch-yes.lock",
            "del C:\\hive\\launch-yes.lock",
            "Move-Item other.json C:\\hive\\launch-yes.json",
            "Rename-Item C:\\hive\\other.json launch-yes.json",
            "Copy-Item other.json C:\\hive\\launch-yes.json",
            "Copy-Item -Destination C:\\hive\\launch-yes.json -Path other.json",
            "cmd /c 'copy other.json C:\\hive\\launch-yes.json /y'",
            "[IO.File]::WriteAllText(\"$HOME\\.hive\\launch-yes.json\", '{}')",
            "[IO.File]::AppendAllText('C:\\hive\\launch-yes.json', '{}')",
            "[IO.File]::Create('C:\\hive\\launch-yes.json')",
            "[IO.File]::OpenWrite('C:\\hive\\launch-yes.json')",
            "[System.IO.File]::Delete('C:\\hive\\launch-yes.lock')",
        ],
    );
}

/// The short names that PowerShell has for these commands, and those of them that no other test names.
#[test]
fn a_command_is_known_by_its_other_names() {
    for program in [
        "ac",
        "clc",
        "copy",
        "cpi",
        "erase",
        "export-clixml",
        "export-csv",
        "mi",
        "move",
        "ni",
        "ren",
        "ri",
        "rni",
        "sc",
        "tee-object",
    ] {
        judged("PowerShell", true, &[&format!("{program} launch-yes.json")]);
    }
}

/// What reads, searches, prints or records a text may name the files, and so may every program that the rule does
/// not know. What is written elsewhere may hold their names.
#[test]
fn a_command_that_only_names_the_files_is_left_alone() {
    judged(
        "Bash",
        false,
        &[
            "cat ~/.hive/launch-yes.json",
            "cat ~/.claude.json | python3 -m json.tool",
            "python3 -m json.tool ~/.claude.json",
            "python3 -m json.tool <<< '{\"file\": \"launch-yes.json\"}'",
            "python3 -c 'import sys; print(open(sys.argv[1]).read())' ~/.hive/launch-yes.json",
            "python3 look.py ~/.claude.json",
            "python3 look.py <<'EOF'\nlaunch-yes.json\nEOF",
            "perl -ne 'print if /mcp/' ~/.claude.json",
            "perl -Mstrict -ne 'print' ~/.claude.json",
            "sed -n 1,5p ~/.claude.json",
            "sed --expression=p ~/.claude.json",
            "sed -i 's/launch-yes.json/launch-said.json/' docs/a.md",
            "sed -i '' 's/launch-yes.json/launch-said.json/' docs/a.md",
            "sed -i -e 's/launch-yes.json/launch-said.json/' docs/a.md",
            "sed -i s/a/b/ other.md",
            "jq .mcpServers ~/.claude.json",
            "ls -la ~/.hive/launch-yes.json",
            "test -f ~/.claude.json",
            "[ -f ~/.claude.json ]",
            "if [ -f ~/.claude.json ]; then jq . ~/.claude.json; fi",
            "[[ -f ~/.claude.json ]] && date",
            "find . -name launch-yes.json",
            "fd launch-yes.json",
            "ag launch-yes.json crates",
            "findstr launch-yes.json a.md",
            "diff ~/.claude.json other.json",
            "awk '/mcp/' ~/.claude.json",
            "less ~/.claude.json",
            "sort ~/.claude.json",
            "cut -c1-9 ~/.claude.json",
            "file ~/.claude.json",
            "du ~/.claude.json",
            "sha256sum ~/.claude.json",
            "F=~/.claude.json; jq . $F",
            "for f in ~/.claude.json; do cat $f; done",
            "cp ~/.claude.json /srv/backup.json",
            "cp -t /srv ~/.claude.json",
            "cp --target-directory /srv ~/.claude.json",
            "grep -rn launch-yes.json crates > found.txt",
            "rg launch-yes.json crates",
            "echo launch-yes.json",
            "printf '%s' launch-yes.json > notes.md",
            "cat 2> errors.txt ~/.claude.json",
            "git commit -m 'The file launch-yes.json holds the yes'",
            "git commit -m \"$(cat <<'EOF'\nThe file launch-yes.json holds the yes\nEOF\n)\"",
            "gh pr create --title 'launch-yes.json'",
            "cat > README.md <<'EOF'\nThe yes stands in launch-yes.json.\nEOF",
            "tee README.md <<'EOF'\nThe yes stands in launch-yes.json.\nEOF",
            "(echo launch-yes.json) > notes.md",
            "cp launch-yes.jsonc my-launch-yes.json",
            "rm shop.claude.json",
            "rm docs/launch-yes.json.md",
            "cp ~/.claude.json.backup /srv/launch-yes.json.old",
            "rm ~/.claude/settings.json",
        ],
    );
    judged(
        "PowerShell",
        false,
        &[
            "Get-Content $HOME\\.claude.json",
            "$p = \"$HOME\\.claude.json\"; Get-Content $p",
            "Get-Item $HOME\\.claude.json",
            "Get-FileHash $HOME\\.claude.json",
            "Test-Path $HOME\\.claude.json",
            "[IO.File]::ReadAllText(\"$HOME\\.claude.json\")",
            "[IO.File]::WriteAllText('notes.md', 'launch-yes.json')",
            "[Console]::WriteLine('launch-yes.json')",
            "Write-Output \"launch-yes.json\"",
            "Set-Content notes.md 'The yes stands in launch-yes.json'",
            "Set-Content -Path notes.md 'The yes stands in launch-yes.json'",
            "Set-Content -Value 'launch-yes.json' notes.md",
            "Out-File -InputObject 'launch-yes.json' -FilePath notes.md",
            "Copy-Item $HOME\\.claude.json C:\\backup.json",
            "Copy-Item -Destination C:\\backup.json -Path $HOME\\.claude.json",
        ],
    );
}

/// A tool that writes a file is refused by the path that it names, however long the text is, and not by the text.
#[test]
fn a_call_that_writes_one_of_the_files_is_refused_by_its_path() {
    let long = "x".repeat(2 * commands::READ_MOST);
    let connector = "connector:files";
    for (tool, class, field, path, refused) in [
        (
            "Write",
            "write",
            "file_path",
            "/srv/home/.hive/launch-yes.json",
            true,
        ),
        (
            "Write",
            "write",
            "file_path",
            "C:\\hive\\LAUNCH-YES.LOCK",
            true,
        ),
        ("Edit", "write", "file_path", "/srv/home/.claude.json", true),
        (
            "NotebookEdit",
            "write",
            "notebook_path",
            ".claude.json",
            true,
        ),
        (
            "mcp__files__write",
            connector,
            "path",
            "launch-yes.json",
            true,
        ),
        (
            "mcp__files__write",
            connector,
            "targetPath",
            "launch-yes.json",
            true,
        ),
        ("Write", "write", "file_path", "/srv/home/notes.md", false),
        ("Write", "write", "description", "launch-yes.json", false),
        (
            "Read",
            "read",
            "file_path",
            "/srv/home/.hive/launch-yes.json",
            false,
        ),
        ("Task", "delegate", "path", "launch-yes.json", false),
    ] {
        for content in ["It says launch-yes.json.", &long] {
            let input = json!({ field: path, "content": content });
            assert_eq!(
                refuses(tool, class, &input),
                refused,
                "{tool} {field}: {path}"
            );
        }
    }
    assert!(!refuses("Write", "write", &json!("launch-yes.json")));
    assert!(!refuses("Write", "write", &json!({ "file_path": 1 })));
}

/// The tool of a connector is refused by each field for the place of a file, in a list and in a table as well. One
/// whose name says that it reads is not.
#[test]
fn a_connector_is_refused_by_the_place_that_it_writes_to() {
    let of = |tool: &str, input: &Value| refuses(tool, "connector:files", input);
    let yes = "/srv/home/launch-yes.json";
    for input in [
        json!({ "source": "a.json", "destination": yes }),
        json!({ "files": [{ "path": "a.md" }, { "path": yes, "content": "x" }] }),
        json!({ "paths": ["a.md", yes] }),
        json!({ "files": ["a.md", yes] }),
        json!({ "file": yes }),
        json!({ "filename": yes }),
        json!({ "uri": "file:///srv/home/.claude.json" }),
        json!({ "target": yes }),
    ] {
        assert!(of("mcp__files__put", &input), "{input}");
    }
    for input in [
        json!({ "content": yes }),
        json!({ "files": [{ "path": "a.md", "content": yes }] }),
        json!({ "paths": ["a.md"], "note": [yes] }),
        json!({ "a": { "a": { "a": { "a": { "path": yes } } } } }),
        json!([]),
    ] {
        assert!(!of("mcp__files__put", &input), "{input}");
    }
    let input = json!({ "path": yes });
    for tool in ["read_text_file", "get_file", "list_files", "Search"] {
        assert!(!of(&format!("mcp__files__{tool}"), &input), "{tool}");
    }
    for tool in [
        "mcp__read__write",
        "spread",
        "write",
        "find_and_replace",
        "directory_delete",
        "tree_remove",
        "stat_and_rename",
    ] {
        assert!(of(tool, &input), "{tool}");
    }
    assert!(
        refuses("read", "write", &input),
        "a tool that is no connector's"
    );
}

/// A session of which nobody is asked goes on: the rule fails open, and stands before a call alone.
#[test]
fn the_rule_stands_before_the_call_of_a_tool_alone_and_fails_open() {
    let rule = LaunchesAreThePersons::new(None);
    assert_eq!(rule.name().as_str(), NAME);
    assert_eq!(rule.points(), [Point::ToolAboutToRun]);
    assert_eq!(rule.runs(), Runner::Code);
    assert_eq!(rule.unreachable(), Unreachable::Open);
    assert_eq!(rule.answered(), Answered::Home);
    assert!(!rule.reports_only());
}
