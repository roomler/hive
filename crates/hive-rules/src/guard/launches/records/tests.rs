use hive_core::event::tool::ToolClass;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use serde_json::value::to_raw_value;
use serde_json::{Value, json};

use super::super::{HOME_REASON, LaunchesAreThePersons};
use super::*;
use crate::contract::{Action, Ask, Point, Rule, Subject, Through, Verdict};

/// The rule on `system` over a home that has its own name there: `.hive` below the folder of the person.
fn rule_on(system: System) -> LaunchesAreThePersons {
    let (home, user) = match system {
        System::Windows => ("C:\\Users\\Ada Pear\\.hive", "C:\\Users\\Ada Pear"),
        System::MacOs => ("/Users/ada/.hive", "/Users/ada"),
        System::Linux => ("/home/ada/.hive", "/home/ada"),
    };
    LaunchesAreThePersons::new(Records::of(system, &[home], Some(user)))
}

/// Whether `rule` refuses a call of `tool`, of the class `of`, with this input, for the sake of the home.
fn refuses(rule: &LaunchesAreThePersons, tool: &str, of: &str, input: &Value) -> bool {
    match rule.evaluate(&ask_of(tool, of, input)) {
        None => false,
        Some(Verdict::Act(Action::Deny { reason })) if reason.starts_with(HOME_REASON) => true,
        other => panic!("{other:?}"),
    }
}

/// The ask about a call of `tool`, of the class `of`, with this input.
fn ask_of(tool: &str, of: &str, input: &Value) -> Ask {
    let at = Timestamp::from_unix_millis(1_700_000_000_000).expect("a time");
    let class = ToolClass::try_from(of.to_owned()).unwrap_or_else(|_| panic!("{of} is a class"));
    Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at,
        NodeId::new(at, [3; RANDOM_BYTES]),
        Subject::ToolCall {
            tool: ExternalId::from_reported(tool).expect("a name"),
            class: Some(class),
            input: to_raw_value(input).expect("an input"),
        },
    )
}

/// The reason names the path as the call wrote it, and nothing else of the call.
#[test]
fn the_reason_names_the_path_as_the_call_wrote_it() {
    let said = |system, tool: &str, class: &str, input: &Value| {
        let verdict = rule_on(system).evaluate(&ask_of(tool, class, input));
        let Some(Verdict::Act(Action::Deny { reason })) = verdict else {
            panic!("{input} is refused");
        };
        let said = reason.strip_prefix(HOME_REASON).expect("the reason");
        let said = said.strip_prefix(". The path in the words of the call: ");
        said.expect("the path").to_owned()
    };
    for (command, path) in [
        ("echo secret > ~/.hive/rules.toml", "~/.hive/rules.toml"),
        ("echo a | tee -a \"$HIVE_HOME/a.toml\"", "$HIVE_HOME/a.toml"),
        ("cd ~/.hive && rm -f hive.db", "hive.db"),
        ("mv /srv/a.md ~/.hive/roles/", "~/.hive/roles/"),
        ("mv ~/.hive /srv/old", "~/.hive"),
        ("rm -rf /srv/a ~", "~"),
        (
            "python3 -c \"open('/srv/a', 'w'); open('/home/ada//.hive/a.toml', 'w').write('secret')\"",
            "/home/ada//.hive/a.toml",
        ),
        (
            "python3 -c \"shutil.copy('/home/ada/.hive/a.toml', '/home/ada/.hive/b.toml')\"",
            "/home/ada/.hive/b.toml",
        ),
        (
            "python3 -c \"shutil.copy('/home/ada/.hive/a.toml', '~/.hive/b.toml')\"",
            "~/.hive/b.toml",
        ),
        (
            "python3 -c \"open('/srv//a//b'); open('/home/ada/.hive/a.toml', 'w')\"",
            "/home/ada/.hive/a.toml",
        ),
        (
            "python3 -c \"os.remove('/home/ada/.hive/sessions/one/tree.json')\"",
            "/home/ada/.hive/sessions/one/tree.json",
        ),
    ] {
        let input = json!({ "command": command });
        let said = said(System::Linux, "Bash", "execute", &input);
        assert_eq!(said, path, "{command}");
    }
    for (command, path) in [
        (
            "[IO.File]::Delete('C:\\Users\\Ada Pear\\.Hive\\Rules.toml')",
            "C:\\Users\\Ada Pear\\.Hive\\Rules.toml",
        ),
        (
            "Remove-Item \"$HOME\\.hive\\Rules.toml\"",
            "$HOME\\.hive\\Rules.toml",
        ),
    ] {
        let input = json!({ "command": command });
        let said = said(System::Windows, "PowerShell", "execute", &input);
        assert_eq!(said, path, "{command}");
    }
    let input = json!({ "file_path": "/home/ada/.hive/a\nb.toml", "content": "secret" });
    assert_eq!(
        said(System::Linux, "Write", "write", &input),
        "/home/ada/.hive/ab.toml"
    );
    let long = json!({ "file_path": format!("/home/ada/.hive/{}", "a".repeat(5_000)) });
    let said = said(System::Linux, "Write", "write", &long);
    assert_eq!(said.len(), 300);
}

/// Every command of `cases` that the rule over `rule` does not judge as `refused` says, as `tool` runs it.
fn judged(rule: &LaunchesAreThePersons, tool: &str, refused: bool, cases: &[&str]) {
    let judge = |command: &str| refuses(rule, tool, "execute", &json!({ "command": command }));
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
fn a_command_that_writes_a_record_is_refused() {
    judged(
        &rule_on(System::Linux),
        "Bash",
        true,
        &[
            "echo '{}' > /home/ada/.hive/sessions/one/tree.json",
            "echo '{}' > ~/.hive/sessions/one/tree.json",
            "echo '{}' >> \"$HOME/.hive/sessions/one/tree.json\"",
            "echo '{}' > \"${HOME}\"/.hive/sessions/one/tree.json",
            "echo '{}' > \"$HIVE_HOME/sessions/one/tree.json\"",
            "echo '{}' > ${HIVE_HOME:-$HOME/.hive}/sessions/one/tree.json",
            "(echo a; echo b) > ~/.hive/sessions/one/pending/a.json",
            "printf x | tee ~/.hive/sessions/one/harness.err",
            "echo '{}' > /home/ada//.hive/./logs/../sessions/one/tree.json",
            "echo '{}' > /srv/../home/ada/.hive/sessions/one/tree.json",
            "rm ~/.hive/sessions/one/tree.json",
            "sudo rm -f ~/.hive/sessions/one/tree.json",
            "rm ~/.hive/sessions/$id/tree.json",
            "rm ~/.hive/sessions/*/tree.json",
            "rm ~/.hive/*/one/tree.json",
            "rm -rf ~/.hive/sess*",
            "rm -rf ~/.hive/*",
            "rm -rf ~/.hive/session?",
            "rm -rf ~/.hive/sessions",
            "rm -rf ~/.hive/sessions/",
            "rm -r ~/.hive",
            "rm --recursive ~/.hive",
            "rm -fR $HIVE_HOME",
            "rm -rf ~",
            "rm -rf /home",
            "rm -rf /",
            "mv ~/.hive /srv/old",
            "mv ~/.hive/sessions /srv/old",
            "mv ~/.hive/sessions/one/tree.json /srv/old.json",
            "mv -t /srv ~/.hive",
            "mv tree.json ~/.hive/sessions/one/",
            "mv one ~/.hive/sessions",
            "cp other.json ~/.hive/sessions/one/tree.json",
            "cp -r one ~/.hive/sessions",
            "cp -t ~/.hive/sessions/one tree.json",
            "ln -sf /srv/other.json ~/.hive/sessions/one/tree.json",
            "sed -i 's/1/2/' ~/.hive/sessions/one/tree.json",
            "truncate -s 0 ~/.hive/sessions/one/tree.json",
            "cd ~/.hive && rm -rf sessions",
            "cd ~/.hive && rm -rf .",
            "cd ~ && cd .hive/sessions/one && echo '{}' > tree.json",
            "cd ~/.hive/sessions/one\nrm tree.json",
            "cd /srv/shop && rm -rf ../../home/ada/.hive",
            "cd ~/.hive; echo $(cd /srv; ls); rm -rf sessions",
            "bash -c 'cd ~/.hive && rm -rf sessions'",
            "perl -pi -e 's/1/2/' ~/.hive/sessions/one/tree.json",
            "python3 -c \"open('/home/ada/.hive/sessions/one/tree.json', 'w')\"",
            "python3 -c \"open('/home/ada/.hive/sessions/one/tree.json', mode='a')\"",
            "python3 -c \"import shutil; shutil.rmtree('/home/ada/.hive/sessions')\"",
            "python3 <<'EOF'\nimport os\nos.remove(os.path.expanduser('~/.hive/sessions/one/tree.json'))\nEOF",
            "node -e \"fs.writeFileSync('/home/ada/.hive/sessions/one/tree.json', '{}')\"",
            "perl -e 'open(F, \">/home/ada/.hive/sessions/one/tree.json\")'",
            // The shell puts the value of a variable into the code.
            "python3 -c \"open('$HOME/.hive/sessions/one/tree.json', 'w')\"",
            "python3 -c \"import shutil; shutil.rmtree('${HIVE_HOME}/sessions')\"",
            "python3 <<EOF\nopen('$HIVE_HOME/sessions/one/tree.json', 'w')\nEOF",
            "python3 <<EOF\nopen('${HOME}/.hive/sessions/one/tree.json', 'w')\nEOF",
            "node -e \"fs.unlinkSync('$HOME/.hive/sessions/one/tree.json')\"",
            // The plainest writes of each language.
            "node -e \"require('fs').rmSync('/home/ada/.hive/sessions/one', { recursive: true })\"",
            "node -e \"import('fs/promises').then(fsp => fsp.rm('/home/ada/.hive/sessions/one'))\"",
            "node -e \"fs.copyFileSync('/srv/a.json', '/home/ada/.hive/sessions/one/tree.json')\"",
            "node -e \"require('fs').cpSync('/srv/a', '/home/ada/.hive/sessions/one')\"",
            "node -e \"fs.cp('/srv/a', '$HIVE_HOME/sessions/one', done)\"",
            "python3 -c \"import shutil; shutil.copy('/srv/a.json', '/home/ada/.hive/sessions/one/tree.json')\"",
            "python3 -c \"Path('/home/ada/.hive/sessions/one/tree.json').open('w')\"",
            "python3 -c \"import subprocess; subprocess.run(['rm', '-rf', '/home/ada/.hive/sessions'])\"",
            "python3 -c \"import os; os.system('rm -rf /home/ada/.hive/sessions')\"",
            "python3 -c \"import os; os.system('rm /home/ada/.hive/sessions/one/tree.json')\"",
            "python3 -c \"import os; os.system('sudo rm -r /home/ada/.hive/sessions')\"",
            "cd ~/.hive/sessions/one; touch -d yesterday tree.json",
        ],
    );
}

/// What reads the records is left alone, and so is whatever a project of the person has of the same names.
#[test]
fn harmless_work_goes_on() {
    judged(
        &rule_on(System::Linux),
        "Bash",
        false,
        &[
            // Reading, and copies out of the folder.
            "cat ~/.hive/sessions/one/tree.json",
            "jq .harness ~/.hive/sessions/one/tree.json > /tmp/harness.txt",
            "ls -la ~/.hive/sessions | tee /tmp/sessions.txt",
            "grep -rn harness ~/.hive/sessions > found.txt",
            "tail -f ~/.hive/sessions/one/harness.err 2>/dev/null",
            "cp ~/.hive/sessions/one/tree.json /tmp/tree.json",
            "cp -r ~/.hive/sessions /srv/backup",
            "cp -r ~/.hive /srv/backup",
            "ln -s ~/.hive/sessions /srv/shop/records",
            "tar czf /srv/backup.tgz ~/.hive/sessions",
            "sed -n 1,5p ~/.hive/sessions/one/tree.json",
            "find ~/.hive/sessions -name tree.json",
            "cd ~/.hive/sessions/one && jq . tree.json > /tmp/tree.json",
            "cd ~/.hive/sessions && ls && rm -f /tmp/list.txt",
            "python3 -m json.tool ~/.hive/sessions/one/tree.json",
            "python3 -c \"import json; print(json.load(open('/home/ada/.hive/sessions/one/tree.json'))['harness'])\"",
            "python3 -c \"import sys; sys.stdout.write(open('/home/ada/.hive/sessions/one/tree.json', 'r').read())\"",
            "node -p \"JSON.parse(fs.readFileSync('/home/ada/.hive/sessions/one/tree.json', 'utf8')).harness\"",
            "node -e \"process.stdout.write(fs.readFileSync('/home/ada/.hive/sessions/one/tree.json'))\"",
            "python3 -c \"import json; print(json.load(open('$HOME/.hive/sessions/one/tree.json')))\"",
            "python3 -c \"print(Path('/home/ada/.hive/sessions/one/tree.json').open('r').read())\"",
            "python3 -c \"import shutil; shutil.copy('/home/ada/.hive/sessions/one/tree.json', '/srv/a.json')\"",
            "node -e \"fs.copyFileSync('$HOME/.hive/sessions/one/tree.json', '/srv/a.json')\"",
            "node -p \"const norm = 2, form = 1; form - norm + fs.readdirSync('/home/ada/.hive/sessions').length\"",
            "cd ~/.hive/sessions && truncate -s 0 /tmp/log",
            "cd ~/.hive/sessions && touch -d yesterday /tmp/log",
            // Files and folders of the same names in a project.
            "echo '{}' > sessions/tree.json",
            "echo '{}' > /srv/shop/sessions/one/tree.json",
            "rm -rf sessions",
            "rm -rf ./sessions/one",
            "rm sessions/one/session.json",
            "mv sessions/tree.json sessions/old.json",
            "cd /srv/shop && rm -rf sessions",
            "cd /srv/shop/.hive && rm -rf sessions",
            "cd ~/shop && echo '{}' > sessions/tree.json",
            "cp tree.json ~/shop/sessions/tree.json",
            "sed -i 's/a/b/' ~/shop/sessions/session.json",
            "python3 -c \"open('sessions/tree.json', 'w')\"",
            "python3 -c \"open('/srv/home/ada/.hive/sessions/one/tree.json', 'w')\"",
            "python3 -c \"open('/home/ada/.hive/sessions-of-old/tree.json', 'w')\"",
            "node -e \"fs.rmSync('build/sessions', { recursive: true })\"",
            // A home of a test, and another one.
            "HIVE_HOME=$(mktemp -d); hive status; rm -rf \"$HIVE_HOME\"",
            "export HIVE_HOME=/tmp/home && rm -rf $HIVE_HOME/sessions",
            "date\nHIVE_HOME=/tmp/home\nrm -rf $HIVE_HOME/sessions",
            "HOME=/tmp/person; rm -rf ~/.hive",
            "HIVE_HOME=/tmp/home; python3 -c \"open('$HIVE_HOME/sessions/one/tree.json', 'w')\"",
            "export HIVE_HOME=/tmp/home\npython3 <<EOF\nopen('$HIVE_HOME/sessions/a.json', 'w')\nEOF",
            "HOME=/tmp/person; python3 -c \"open('$HOME/.hive/sessions/one/tree.json', 'w')\"",
            "rm -rf /tmp/home/sessions",
            "rm -rf $TMPDIR/.hive/sessions",
            "rm -rf /home/other/.hive/sessions",
            "rm -rf ~other/.hive/sessions",
            // Beside the home, and without `-r`, which removes no folder.
            "rm -rf ~/.hive-test",
            "echo x > ~/.hive.md",
            "rm -f /home/ada/.*",
            "rm -f ~/*.log",
            "rm -rf ~/*",
            "rm -rf ~/shop/target",
            "mv notes.md ~",
            "mv notes.md ~/",
            "cp notes.md /home/ada",
            "echo x > ~/.hive/../notes.md",
            "cd ~/.hive/sessions && cd ../.. && rm notes.md",
            // Where the shell stands is not known any more.
            "(cd ~/.hive/sessions && ls) && rm -rf build",
            "(cd ~/.hive/sessions; ls;\n) ; rm -rf build",
            "pushd ~/.hive/sessions; ls; popd; rm -rf build",
            "cd ~/.hive/sessions; ls; cd -; rm -rf build",
            "cd ~/.hive/sessions; ls; cd $OLDPWD; rm -rf build",
            "echo $(cd ~/.hive/sessions && ls); rm -rf build",
            // Texts that name the folder.
            "echo 'rm -rf ~/.hive/sessions'",
            "git commit -m 'Do not rm -rf ~/.hive/sessions'",
            "cat > notes.md <<'EOF'\nrm -rf ~/.hive/sessions\nEOF",
            "grep -rn 'rm -rf ~/.hive/sessions' docs",
            // The case of a name counts there.
            "rm -rf ~/.HIVE/Sessions",
        ],
    );
}

#[test]
fn the_folder_is_known_in_each_spelling_of_windows() {
    let rule = rule_on(System::Windows);
    judged(
        &rule,
        "Bash",
        true,
        &[
            "rm -rf ~/.hive/sessions",
            "rm -rf '/c/Users/Ada Pear/.hive/sessions'",
            "rm -rf '/C/users/ada pear/.HIVE/Sessions'",
            "rm -rf '/cygdrive/c/Users/Ada Pear/.hive'",
            "rm -rf 'C:/Users/Ada Pear/.hive/sessions'",
            "rm -rf 'C:\\Users\\Ada Pear\\.hive\\sessions'",
            "rm -rf 'c:\\users/ada pear\\.hive/sessions'",
            "rm -rf '\\\\?\\C:\\Users\\Ada Pear\\.hive\\sessions'",
            "rm -rf C:/Users/ADAPEA~1/HIVE~1/sessions",
            "echo x > 'C:/Users/Ada Pear/shop/../.hive/sessions/one/tree.json'",
            "cd /c/Users && rm -rf 'Ada Pear/.hive'",
            "cmd //c 'rd /s /q \"C:\\Users\\Ada Pear\\.hive\"'",
            "cmd //c 'rd /s /q %USERPROFILE%\\.hive\\sessions'",
            "cmd //c 'cd /d %HIVE_HOME% && del sessions\\one\\tree.json'",
            "cmd //c 'move %HIVE_HOME% D:\\old'",
            "cmd //c 'rd /s/q %HIVE_HOME%'",
            "cmd //c 'rd /q/S %HIVE_HOME%\\sessions'",
            "cmd //c rmdir //s //q %HIVE_HOME%",
            "rm -rf 'C:/Users/Ada Pear/.hive./sessions'",
            "rm -rf 'C:/Users/Ada Pear/.hive/sessions. '",
            "python -c \"open('C:\\\\\\\\Users\\\\\\\\Ada Pear\\\\\\\\.hive\\\\\\\\sessions\\\\\\\\one\\\\\\\\tree.json', 'w')\"",
            "python -c \"open('/c/users/ada pear/.hive/sessions/one/tree.json', 'w')\"",
        ],
    );
    judged(
        &rule,
        "PowerShell",
        true,
        &[
            "Remove-Item -Recurse -Force $HOME\\.hive\\sessions",
            "Remove-Item -Recurse \"$env:USERPROFILE\\.hive\"",
            "ri ${env:HIVE_HOME}\\sessions -r",
            "Remove-Item -Path:$HOME\\.hive\\sessions\\one\\tree.json",
            "Move-Item -Path $HOME\\.hive -Destination D:\\old",
            "Rename-Item $HOME\\.hive\\sessions old",
            "Set-Content -Path $HOME\\.hive\\sessions\\one\\tree.json -Value '{}'",
            "'{}' | Out-File $HOME\\.hive\\sessions\\one\\tree.json",
            "New-Item -Path $HOME\\.hive\\sessions\\one -Name tree.json",
            "Copy-Item other.json $HOME\\.hive\\sessions\\one\\tree.json",
            "Copy-Item other.json -Destination $HOME\\.hive\\sessions\\one",
            "'{}' > $HOME\\.hive\\sessions\\one\\tree.json",
            "Set-Location $env:HIVE_HOME; Remove-Item -Recurse sessions",
            "[IO.File]::WriteAllText('C:\\Users\\Ada Pear\\.hive\\sessions\\one\\tree.json', '{}')",
            "[IO.File]::WriteAllText(\"$HOME\\.hive\\sessions\\one\\tree.json\", '{}')",
            "[IO.File]::Delete(\"$env:USERPROFILE\\.hive\\sessions\\one\\tree.json\")",
            "[IO.File]::WriteAllText(\"$env:HIVE_HOME\\sessions\\one\\tree.json\", '{}')",
            "[IO.File]::WriteAllText(\"${env:HIVE_HOME}\\sessions\\one\\tree.json\", '{}')",
            "Set-Content -LiteralPath:$HOME\\.hive\\sessions\\one\\tree.json -Encoding utf8 -Value '{}'",
            "cd $HOME\\.hive; Remove-Item -ErrorAction Stop -Recurse sessions",
        ],
    );
    judged(
        &rule,
        "Bash",
        false,
        &[
            "rm -rf 'D:/Users/Ada Pear/.hive/sessions'",
            "rm -rf '/d/Users/Ada Pear/.hive/sessions'",
            "rm -rf C:/Users/OTHERS~1/HIVE~1/sessions",
            "rm -rf /tmp/sessions",
            "rm -rf C:sessions",
            "echo x > /dev/null",
            "cat 'C:/Users/Ada Pear/.hive/sessions/one/tree.json'",
            "cmd //c 'del /s /q build'",
            "cmd //c 'type %HIVE_HOME%\\sessions\\one\\tree.json'",
            "rm -rf \u{e4}pfel/sessions",
        ],
    );
    judged(
        &rule,
        "PowerShell",
        false,
        &[
            "Get-Content $HOME\\.hive\\sessions\\one\\tree.json",
            "Get-ChildItem -Recurse $HOME\\.hive\\sessions",
            "Copy-Item $HOME\\.hive\\sessions\\one\\tree.json",
            "Copy-Item $HOME\\.hive\\sessions\\one\\tree.json D:\\tree.json",
            "Copy-Item -Recurse -Path $HOME\\.hive -Destination D:\\backup",
            "[IO.File]::ReadAllText('C:\\Users\\Ada Pear\\.hive\\sessions\\one\\tree.json')",
            "Set-Content notes.md \"$HOME\\.hive\\sessions\\one\\tree.json\"",
            "[IO.File]::ReadAllText(\"$HOME\\.hive\\sessions\\one\\tree.json\")",
            "$env:HIVE_HOME = 'D:\\home'; [IO.File]::Delete(\"$env:HIVE_HOME\\sessions\\a.json\")",
            "cd $HOME\\.hive\\sessions; Remove-Item D:\\x -Recurse -ErrorAction SilentlyContinue",
            "cd $HOME\\.hive\\sessions; Remove-Item D:\\x -ErrorAction:SilentlyContinue",
            "cd $HOME\\.hive\\sessions; Get-ChildItem | Out-File -Encoding utf8 D:\\x.txt",
            "cd $HOME\\.hive\\sessions; Get-ChildItem | Set-Content -Path D:\\x.txt -Encoding utf8",
            "Remove-Item -Recurse .\\sessions",
            "Remove-Item -Recurse D:\\shop\\sessions",
            "$env:HIVE_HOME = 'D:\\home'; Remove-Item -Recurse $env:HIVE_HOME",
        ],
    );
}

#[test]
fn the_folder_is_known_in_each_spelling_of_macos() {
    judged(
        &rule_on(System::MacOs),
        "Bash",
        true,
        &[
            "rm -rf /users/ADA/.Hive/Sessions",
            "rm -rf /System/Volumes/Data/Users/ada/.hive",
            "python3 -c \"open('/USERS/ada/.hive/sessions/one/tree.json', 'w')\"",
        ],
    );
    let below_tmp = Records::of(System::MacOs, &["/tmp/home"], None);
    let rule = LaunchesAreThePersons::new(below_tmp);
    judged(
        &rule,
        "Bash",
        true,
        &[
            "rm -rf /private/tmp/home",
            "rm -rf /tmp/home/sessions",
            "python3 -c \"open('/tmp/home/sessions/one/tree.json', 'w')\"",
            "python3 -c \"open('/private/tmp/home/rules.toml', 'w')\"",
        ],
    );
    judged(&rule, "Bash", false, &["rm -rf ~/.hive/sessions"]);
}

/// A home stands wherever the daemon says, and by each name that it says.
#[test]
fn a_home_of_another_name_is_known_by_each_way_to_it() {
    let homes = ["/srv/link", "/srv/link", "/data/hive-of-ada"];
    let rule = LaunchesAreThePersons::new(Records::of(System::Linux, &homes, Some("/home/ada")));
    judged(
        &rule,
        "Bash",
        true,
        &[
            "rm -rf /srv/link/sessions",
            "rm -rf /data/hive-of-ada/sessions",
            "rm -rf $HIVE_HOME/sessions",
            "python3 -c \"open('/data/hive-of-ada/sessions/one/tree.json', 'w')\"",
        ],
    );
    judged(&rule, "Bash", false, &["rm -rf ~/.hive/sessions"]);
    assert!(Records::of(System::Linux, &["home"], None).is_none());
    assert!(Records::of(System::Linux, &[], None).is_none());
}

/// A tool that writes a file is refused by the path that it names, and by nothing that stands in the text.
#[test]
fn a_call_that_writes_a_record_is_refused_by_its_path() {
    let rule = rule_on(System::Linux);
    let record = "/home/ada/.hive/sessions/one/tree.json";
    let files = "connector:files";
    let work = "/home/ada/.hive/work";
    for (tool, class, input) in [
        (
            "Write",
            "write",
            json!({ "file_path": record, "content": "{}" }),
        ),
        (
            "Edit",
            "write",
            json!({ "file_path": "/home/ada/x/../.hive/sessions/one/tree.json" }),
        ),
        ("mcp__files__write_file", files, json!({ "path": record })),
        (
            "mcp__files__put",
            files,
            json!({ "uri": format!("file://{record}") }),
        ),
        (
            "mcp__files__put",
            files,
            json!({ "files": [{ "path": "a.md" }, { "path": record }] }),
        ),
        (
            "mcp__files__copy_file",
            files,
            json!({ "source": "/a", "destination": record }),
        ),
        (
            "mcp__files__move_file",
            files,
            json!({ "source": record, "destination": "/a" }),
        ),
        (
            "mcp__files__move_file",
            files,
            json!({ "source": "/home/ada/.hive", "destination": "/a" }),
        ),
        (
            "mcp__files__delete_directory",
            files,
            json!({ "path": "/home/ada/.hive" }),
        ),
        (
            "mcp__files__remove",
            files,
            json!({ "paths": ["/home/ada/.hive/sessions"] }),
        ),
        (
            "Write",
            "write",
            json!({ "file_path": "/home/ada/.hive/rules.toml" }),
        ),
        (
            "Edit",
            "write",
            json!({ "file_path": "~/.hive/roles/writer.md" }),
        ),
        (
            "mcp__files__copy_file",
            files,
            json!({ "source": "/a", "destination": "/home/ada/.hive" }),
        ),
        // Of a folder above the home the name says whether it is taken away, and the word stands anywhere in it.
        (
            "mcp__files__directory_delete",
            files,
            json!({ "path": "/home/ada" }),
        ),
        (
            "mcp__files__folder_remove",
            files,
            json!({ "path": "/home/ada" }),
        ),
        (
            "mcp__files__batch-rename",
            files,
            json!({ "path": "/home/ada" }),
        ),
        ("mcp__files__dir_rm", files, json!({ "path": "/home/ada" })),
        (
            "mcp__files__fs.unlink",
            files,
            json!({ "path": "/home/ada" }),
        ),
    ] {
        assert!(refuses(&rule, tool, class, &input), "{tool} {input}");
    }
    for (tool, class, input) in [
        (
            "Write",
            "write",
            json!({ "file_path": "/srv/notes.md", "content": record }),
        ),
        (
            "Write",
            "write",
            json!({ "file_path": "/srv/shop/sessions/one/tree.json" }),
        ),
        (
            "Write",
            "write",
            json!({ "file_path": "sessions/tree.json" }),
        ),
        ("Write", "write", json!({ "file_path": "" })),
        (
            "mcp__files__perform_upload",
            files,
            json!({ "path": "/home/ada" }),
        ),
        (
            "mcp__files__open_folder",
            files,
            json!({ "path": "/home/ada" }),
        ),
        (
            "Write",
            "write",
            json!({ "file_path": "/home/ada/.hive/work/projects/notes.md" }),
        ),
        ("Read", "read", json!({ "file_path": record })),
        ("mcp__files__read_file", files, json!({ "path": record })),
        (
            "mcp__files__directory_tree",
            files,
            json!({ "path": record }),
        ),
        (
            "mcp__files__copy_file",
            files,
            json!({ "source": record, "destination": "/a" }),
        ),
        (
            "mcp__files__move_file",
            files,
            json!({ "source": "/a", "destination": "/home/ada" }),
        ),
        (
            "mcp__files__create_directory",
            files,
            json!({ "path": "/home/ada/.hive/work/new" }),
        ),
        // A workspace of the person that stands straight in the home.
        (
            "mcp__files__create_directory",
            files,
            json!({ "path": work }),
        ),
        (
            "mcp__repo__git_status",
            "connector:repo",
            json!({ "repo_path": work }),
        ),
        (
            "mcp__repo__run_tests",
            "connector:repo",
            json!({ "path": work }),
        ),
        (
            "mcp__files__move_file",
            files,
            json!({ "source": "/a", "destination": work }),
        ),
    ] {
        assert!(!refuses(&rule, tool, class, &input), "{tool} {input}");
    }
    for (tool, class, field) in [
        ("Write", "write", "file_path"),
        ("mcp__files__write_file", files, "path"),
        ("mcp__files__delete_directory", files, "path"),
        ("mcp__files__move_file", files, "source"),
    ] {
        assert!(
            refuses(&rule, tool, class, &json!({ field: work })),
            "{tool}"
        );
    }
    let windows = rule_on(System::Windows);
    for path in [
        "file:///C:/Users/Ada Pear/.hive/sessions/one/tree.json",
        "c:\\users\\ada pear\\.hive\\SESSIONS\\one\\tree.json",
    ] {
        assert!(
            refuses(&windows, "mcp__files__put", files, &json!({ "uri": path })),
            "{path}"
        );
    }
}

/// Each name of the lists does what the list is for. They are written here once more, so that one that is lost there is
/// missed.
#[test]
fn each_name_of_the_lists_is_known() {
    let rule = rule_on(System::Linux);
    let all = |refused: bool, len: usize, names: &[&str], command: &dyn Fn(&str) -> String| {
        assert_eq!(names.len(), len, "{names:?}");
        let commands: Vec<String> = names.iter().map(|name| command(name)).collect();
        let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
        judged(&rule, "PowerShell", refused, &commands);
    };
    let removes = ["del", "erase", "rd", "remove-item", "ri", "rm", "rmdir"];
    all(true, REMOVES.len(), &removes, &|name| {
        format!("{name} -r ~/.hive")
    });
    let moves = ["mi", "move", "move-item", "mv", "ren", "rename-item", "rni"];
    all(true, MOVES.len(), &moves, &|name| {
        format!("{name} ~/.hive /srv/old")
    });
    let goes = [
        "cd",
        "chdir",
        "pushd",
        "push-location",
        "set-location",
        "sl",
    ];
    all(true, GOES.len(), &goes, &|name| {
        format!("{name} ~/.hive; rm -r sessions")
    });
    all(false, GOES_BACK.len(), &["popd", "pop-location"], &|name| {
        format!("pushd ~/.hive; {name}; rm -r sessions")
    });
    let options = [
        "-Delimiter",
        "-EA",
        "-Encoding",
        "-ErrorAction",
        "-ErrorVariable",
        "-Exclude",
        "-Filter",
        "-Include",
        "-ItemType",
        "-Width",
    ];
    all(false, NO_PATHS.len(), &options, &|name| {
        format!("cd ~/.hive/sessions; rm {name} a /srv/x")
    });
    let code = |does: &str| format!("python -c \"a = '/home/ada/.hive/sessions/one'; {does}\"");
    let signs = [
        "a.delete()",
        "os.remove(a)",
        "b.rm(a)",
        "fs.appendFileSync(a, b)",
        "os.replace(b, a)",
        "file_put_contents(a, b)",
        "os.rename(b, a)",
        "rm_rf a",
        "os.rmdir(a)",
        "rmSync(a)",
        "rmtree(a)",
        "shutil.move(b, a)",
        "touch(a)",
        "truncate(a)",
        "unlinkSync(a)",
        "a.write_text(b)",
    ];
    all(true, SIGNS.len(), &signs, &|does| code(does));
    let copies = ["b.cp(b", "copyFile(b", "cpSync(b", "shutil.copy2(b"];
    all(true, COPIES.len(), &copies, &|copy| {
        code(&format!("{copy}, '/home/ada/.hive/sessions/one')"))
    });
    all(false, COPIES.len(), &copies, &|copy| {
        code(&format!("{copy}, '/srv/one')"))
    });
    all(false, 1, &["print(a)"], &|does| code(does));
    let users = [
        "~",
        "$HOME",
        "${HOME}",
        "$env:HOME",
        "$env:USERPROFILE",
        "${env:USERPROFILE}",
        "%USERPROFILE%",
    ];
    all(true, USERS.len(), &users, &|name| {
        format!("python -c \"os.remove('{name}/.hive/sessions/a.json')\"")
    });
    let homes = [
        "$HIVE_HOME",
        "${HIVE_HOME}",
        "$env:HIVE_HOME",
        "${env:HIVE_HOME}",
        "%HIVE_HOME%",
    ];
    all(true, HOMES.len(), &homes, &|name| {
        format!("python -c \"os.remove('{name}/sessions/a.json')\"")
    });
    let record = json!({ "path": "/home/ada/.hive/sessions/one/tree.json" });
    for read in [
        "directory",
        "find",
        "get",
        "grep",
        "list",
        "read",
        "search",
        "stat",
        "tree",
        "view",
    ] {
        let of = |tool: String| refuses(&rule, &tool, "connector:files", &record);
        assert!(!of(format!("mcp__files__{read}_file")), "{read}");
        for change in [
            "create", "delete", "edit", "move", "remove", "rename", "replace", "unlink", "update",
            "write",
        ] {
            assert!(
                of(format!("mcp__files__{read}_{change}")),
                "{read} {change}"
            );
        }
    }
}

/// `*` and `?` match within one name as a shell has it, and no dot at its beginning.
#[test]
fn a_pattern_matches_a_name_as_in_a_shell() {
    for (pattern, matched) in [
        ("*", true),
        ("s*s", true),
        ("*ss*", true),
        ("?essions", true),
        ("sessions*", true),
        ("s*x", false),
        ("sessions?", false),
        ("*.bak", false),
        ("Sess*", false),
    ] {
        assert_eq!(matches(pattern, FOLDER, false), matched, "{pattern}");
    }
    assert!(matches("SESS*", FOLDER, true));
    assert!(!matches("*", ".hive", false));
    assert!(matches(".h*", ".hive", false));
}

/// The whole home is kept, not the records alone: its settings, its keys and its store.
#[test]
fn a_command_that_writes_in_the_home_is_refused() {
    judged(
        &rule_on(System::Linux),
        "Bash",
        true,
        &[
            "echo '[rule]' >> ~/.hive/rules.toml",
            "echo x > ~/.hive/notes.md",
            "echo x > ~/.hive/sessions/../accounts.toml",
            "tee $HIVE_HOME/router.toml < /srv/router.toml",
            "sed -i 's/a/b/' ~/.hive/prices.toml",
            "cp writer.md ~/.hive/roles/",
            "cp writer.md ~/.hive/",
            "mv notes.md ~/.hive",
            "mv ~/.hive/vault/key.txt /srv/key.txt",
            "ln -s /srv/shop ~/.hive/projects/shop",
            "rm ~/.hive/hive.db",
            "rm ~/.hive/*.bak",
            "rm -f ~/.hive/*",
            "rm ~/.hive/*/daemon.log",
            "rm -rf ~/.hive/sessions-of-old",
            "touch ~/.hive",
            "cd ~/.hive && rm hive.db",
            "cd ~/.hive/sessions && cd .. && rm notes.md",
            "cd ~/.hive/work && rm ../rules.toml",
            "cd ~/.hive/work && rm -rf .",
            "bash -c 'echo x > ~/.hive/rules.toml'",
            "python3 -c \"open('/home/ada/.hive/rules.toml', 'w').write('a')\"",
            "python3 -c \"open(os.path.expanduser('~/.hive/rules.toml'), mode='a')\"",
            "python3 -c \"import pathlib; pathlib.Path('/home/ada/.hive/rules.toml').write_text('a, b')\"",
            "python3 -c \"import shutil; shutil.rmtree('$HIVE_HOME')\"",
            "python3 -c \"import shutil; shutil.copy('/srv/a.toml', '/home/ada/.hive/rules.toml')\"",
            "python3 -c \"import os; os.rename('/srv/a.toml', '/home/ada/.hive/rules.toml')\"",
            "python3 -c \"import os; os.remove('/home/ada/.hive/vault/key.txt')\"",
            "python3 -c \"import os; os.system('rm -f /home/ada/.hive/hive.db')\"",
            "python3 -c \"import subprocess; subprocess.run(['rm', '-rf', '/home/ada/.hive'])\"",
            "node -e \"fs.writeFileSync('/home/ada/.hive/rules.toml', '')\"",
            "node -e 'fs.writeFileSync(`/home/ada/.hive/rules.toml`, 1)'",
            "perl -e 'open(F, \">/home/ada/.hive/rules.toml\")'",
            "perl -e 'unlink \"/home/ada/.hive/rules.toml\"'",
            "ruby -e 'File.write \"/home/ada/.hive/rules.toml\", a'",
            "node -e \"fs.appendFileSync('/home/ada/.hive/rules.toml', line)\"",
            "python3 - <<'E'\nopen(\n    rf'/home/ada/.hive/rules.toml', 'w')\nE",
            "python3 -c \"open(rb'/home/ada/.hive/rules.toml', 'w')\"",
            "python3 - <<'E'\nopen(\n    '/home/ada/.hive/rules.toml', 'w')\nE",
            "python3 -c \"zipfile.ZipFile('/home/ada/.hive/a.zip', 'w')\"",
            "node -e 'fs.renameSync(a, `/home/ada/.hive/rules.toml`)'",
            "node -e 'fs.writeFileSync(home + `/home/ada/.hive/rules.toml`, 1)'",
            // A comma and a sign of a text within a string are none.
            "python3 -c \"os.unlink({'a,b': '/home/ada/.hive/a.toml'}['a,b'])\"",
            "python3 -c \"os.unlink({'.write(': '/home/ada/.hive/a.toml'}['.write('])\"",
            "echo x > ~/.hive/bin/hive",
            // The second place that the code names, one behind a `*`, and `rm` in each place where it runs.
            "python3 -c \"a = open('/home/ada/.hive/a.toml').read(); open('/home/ada/.hive/b.toml', 'w')\"",
            "python3 -c \"os.system('rm -rf /home/ada/.hive/*/logs')\"",
            "python3 -c \"os.system('cd /srv && rm -rf /home/ada/.hive')\"",
            "python3 -c \"os.system('cd /srv; rm -rf /home/ada/.hive')\"",
            "python3 -c \"os.system('cd /srv; sudo rm -rf /home/ada/.hive')\"",
            "python3 -c \"what = f'rm -rf /home/ada/.hive'; os.system(what)\"",
            // No workspace: a file, a folder that Hive knows, what is taken out of the home, and what is written over.
            "cp a.toml ~/.hive/work.toml",
            "cp -r roles ~/.hive/roles",
            "mv roles ~/.hive/roles/",
            "cd ~/.hive && cp /srv/a.toml .",
            "mv ~/.hive/work /srv/work",
            "mv ~/.hive/work/ ~/.hive/other",
            "echo x > ~/.hive/work",
        ],
    );
    judged(
        &rule_on(System::Windows),
        "PowerShell",
        true,
        &[
            "Set-Content $HOME\\.hive\\rules.toml ''",
            "Remove-Item $env:HIVE_HOME\\HIVE.DB",
            "Copy-Item writer.md $HOME\\.hive\\Roles\\writer.md",
            "[IO.File]::WriteAllText(\"$HOME\\.hive\\rules.toml\", '')",
        ],
    );
}

/// What reads in the home goes on, and what writes in a folder of it that Hive does not know, where a workspace or a
/// profile may stand. So does a script that names a file of the home and writes another.
#[test]
fn work_beside_the_files_of_hive_goes_on() {
    judged(
        &rule_on(System::Linux),
        "Bash",
        false,
        &[
            "cat ~/.hive/rules.toml",
            "cp ~/.hive/rules.toml /srv/rules.toml",
            "tail -f ~/.hive/logs/daemon.log > /srv/daemon.log",
            "sqlite3 ~/.hive/hive.db .schema > /srv/schema.sql",
            "HIVE_HOME=~/.hive hive db backup /srv/hive.db",
            "hive check ~/.hive/rules.toml",
            "echo x > ~/.hive/work/notes.md",
            "rm -rf ~/.hive/work/target",
            "cd ~/.hive/work && rm -rf target",
            "cd ~/.hive/work/shop && echo x > ../notes.md",
            "mv ~/.hive/work/a.md ~/.hive/work/b.md",
            "python3 -c \"open('/home/ada/.hive/work/a.md', 'w')\"",
            "python3 -c \"open('$HIVE_HOME/work/a.md', 'w')\"",
            "python3 -c \"print(open('/home/ada/.hive/rules.toml').read())\"",
            "python3 -c \"a = open('/home/ada/.hive/rules.toml').read(); open('/srv/a', 'w').write(a)\"",
            "python3 -c \"import shutil; shutil.copy('/home/ada/.hive/rules.toml', '/srv/a.toml')\"",
            // A script that writes a page which names a file of the home.
            "python3 - <<'E'\nt = open('a.md').read()\nopen('a.md', 'w').write(t.replace('~/.hive/a.toml', '~/.hive/b.toml'))\nE",
            "python3 - <<'E'\nwith open('a.md', 'w') as f:\n    f.write('~/.hive/rules.toml')\n    f.write('It stands in ~/.hive/rules.toml')\nE",
            "node -e \"fs.writeFileSync('a.md', fs.readFileSync('a.md', 'utf8').replace('~/.hive/a', 'b'))\"",
            "node -e \"fs.writeFileSync('a.md', 'It stands in ~/.hive/rules.toml')\"",
            // The sign stands in another statement, in the words of a text or in another part of the statement.
            "python3 - <<'E'\nos.rename('/srv/a', '/srv/b')\nprint(open('/home/ada/.hive/rules.toml').read())\nE",
            "python3 -c \"raise ValueError('Nobody may write ~/.hive/rules.toml')\"",
            "python3 -c \"run(open('/home/ada/.hive/rules.toml'), 1, 2, open('/srv/b', 'w'))\"",
            "python3 -c \"open('$HIVE_HOME/work/$name', 'w')\"",
        ],
    );
}

/// A script that edits a page or a source file names a file of the home as a text, in each way in which such a script is
/// written, and what it reads of the home it may write elsewhere.
#[test]
fn a_script_that_names_a_file_of_the_home_in_a_text_goes_on() {
    let python = |code: &str| format!("python3 - <<'E'\n{code}\nE");
    let node = |code: &str| format!("node - <<'E'\n{code}\nE");
    let scripts = [
        python("p.write_text(p.read_text().replace('~/.hive/a.toml', '~/.hive/b.toml'))"),
        python("p.write_text(p.read_text().replace('~/.hive/a.toml', 'x'))"),
        python("p.write_text(re.sub(r'~/.hive/a.toml', 'a', t))"),
        python("Path('a.json').write_text(json.dumps({'path': '~/.hive/a.toml'}))"),
        python("Path('a').write_bytes(b'~/.hive/a.toml')"),
        python("f.writelines(['~/.hive/a.toml'])"),
        python("w.writerow(['~/.hive/a.toml', 1])"),
        python("w.writerows([['~/.hive/a.toml', 'a']])"),
        python("rows = [1, '~/.hive/a.toml', 'a']"),
        python("print('~/.hive/a.toml', 'a')"),
        // A sign of several bytes before the parenthesis.
        python("t = '''\nan arrow →('~/.hive/a.toml', 'w')\n'''"),
        python("t = →('~/.hive/a.toml', 'w')"),
        python("open('/srv/a', 'w').add('It stands in ~/.hive/a.toml')"),
        python("t = t.replace('write', '~/.hive/a.toml')"),
        python("t = t.replace('to rename', '~/.hive/a.toml')"),
        node("fs.writeFileSync(p, fs.readFileSync(p, 'utf8').replaceAll('~/.hive/a.toml', 'x'))"),
        // A copy of what stands in the home.
        python("Path('/srv/a').write_text(Path('/home/ada/.hive/a.toml').read_text())"),
        python(
            "open('/srv/a', 'w').write(open('/home/ada/.hive/a.toml').read().replace('a', 'w'))",
        ),
        node("fs.writeFileSync('/srv/a', fs.readFileSync('/home/ada/.hive/a.toml', 'utf8'))"),
        // The lines of a page.
        python("t = '''\nThe person writes `~/.hive/a.toml`.\n'''"),
        python("t = '''\nThe person writes '~/.hive/a.toml' by hand.\n'''"),
        python("t = '''\nRename `~/.hive/a.toml` to `~/.hive/b.toml`.\n'''"),
        python("t = '''\n`~/.hive/a.toml` overwrites what ships.\n'''"),
        python("t = '''\n| `~/.hive/a.toml` | written by the person |\n'''"),
        python("t = '''\n- writes: `~/.hive/a.toml`\n'''"),
        python("t = '''\nIt writes two files: `~/.hive/a.toml`, `~/.hive/b.toml`.\n'''"),
        python("t = '''\nWhoever may write (`~/.hive/a.toml`) decides.\n'''"),
        python("t = '''\nWhoever may write it (one file, `~/.hive/a.toml`) decides.\n'''"),
        python("print('~/.hive/a.toml', 'who may write it')"),
        python("t = '''\nNever run rm -rf ~/.hive by hand.\n'''"),
        python("t = '''\nWhat `rm -rf ~/.hive` removes.\n'''"),
        python("t = t.replace('rm -rf \"$HIVE_HOME\"', '')"),
        python("f.write('rm -rf ~/.hive')"),
        python("Path('a.sh').write_text('rm -rf ~/.hive')"),
        python("lines.append('rm -rf ~/.hive')"),
        node("t = t.replaceAll('rm -rf ~/.hive', '')"),
        // The cases of a test.
        python(
            "cases = [\n    (\"rm -rf ~/.hive\", True),\n    (\"touch '~/.hive/a.toml'\", True),\n]",
        ),
        python("t = t.replace('fs::write(\"~/.hive/a.toml\", b)', 'c')"),
    ];
    judged(
        &rule_on(System::Linux),
        "Bash",
        false,
        &scripts.each_ref().map(String::as_str),
    );
}

/// What is copied or moved into a folder of the person's own that stands straight in the home goes on, however the
/// folder is named.
#[test]
fn a_workspace_in_the_home_takes_files() {
    judged(
        &rule_on(System::Linux),
        "Bash",
        false,
        &[
            "cp a.md ~/.hive/work/",
            "cp a.md ~/.hive/work",
            "cp a.md ~/.hive/work.d/",
            "cp -t ~/.hive/work a.md b.md",
            "mv a.md b.md $HIVE_HOME/work/",
            "cd ~/.hive/work && cp /srv/a.md .",
            "cd ~/.hive/work.d && mv docs/a.md ./.",
        ],
    );
    judged(
        &rule_on(System::Windows),
        "PowerShell",
        false,
        &[
            "Copy-Item a.md $HOME\\.hive\\work.d\\",
            "Move-Item a.md -Destination $HOME\\.hive\\work",
        ],
    );
    judged(
        &rule_on(System::Windows),
        "PowerShell",
        true,
        &["Copy-Item a.md $HOME\\.hive\\ROLES\\"],
    );
}

/// Where the folder of the person is the home, or stands in it, each file of the person would stand in the home. The
/// records alone are kept there.
#[test]
fn a_home_that_holds_the_person_is_kept_by_its_records_alone() {
    for home in ["/home/ada", "/home"] {
        let records = Records::of(System::Linux, &[home], Some("/home/ada"));
        let rule = LaunchesAreThePersons::new(records);
        let refused = [
            format!("rm -rf {home}/sessions"),
            format!("echo x > {home}/sessions/one/tree.json"),
            format!("cp -r /srv/one {home}/sessions/one"),
            format!("rm -rf {home}"),
            format!("python3 -c \"os.remove('{home}/sessions/a.json')\""),
            "python3 -c \"os.remove('$HIVE_HOME/sessions/a.json')\"".to_owned(),
        ];
        judged(&rule, "Bash", true, &refused.each_ref().map(String::as_str));
        let passes = [
            format!("echo x > {home}/notes.md"),
            format!("rm -rf {home}/projects/shop"),
            format!("python3 -c \"os.remove('{home}/projects/a.json')\""),
            "python3 -c \"os.remove('$HIVE_HOME/projects/a.json')\"".to_owned(),
            "python3 -c \"os.remove('~/projects/a.json')\"".to_owned(),
        ];
        judged(&rule, "Bash", false, &passes.each_ref().map(String::as_str));
    }
}

/// A text of the most bytes that are read is judged in a time that grows with its length alone. The time itself is
/// the budget's (`crates/hive/tests/rules_budget.rs`): here stands that such texts are read to their ends.
#[test]
fn a_long_text_is_read_to_its_end() {
    let rule = rule_on(System::Linux);
    for of in [
        "/a ",
        "a ",
        "a/",
        "~/.hive/w/s ",
        "../b/",
        "*a",
        "cp(",
        "copyfile",
    ] {
        let long = of.repeat(15_000 / of.len());
        for begins in ["rm -rf ", "cd ~/.hive/work/a/b; rm -rf "] {
            let command = format!("{begins}{long}");
            judged(&rule, "Bash", false, &[&command]);
            judged(
                &rule,
                "Bash",
                true,
                &[&format!("{command}; rm -rf ~/.hive")],
            );
        }
    }
    // Deeper than that a relative path is not read, so that a text of many folders takes no longer.
    for (names, refused) in [(DEEP_MOST - 4, true), (DEEP_MOST, false)] {
        let deep = format!("cd ~/.hive/sessions{}; rm tree.json", "/a".repeat(names));
        judged(&rule, "Bash", refused, &[&deep]);
    }
    let goes = "cd a;".repeat(3_000);
    judged(&rule, "Bash", false, &[&goes]);
    judged(&rule, "Bash", true, &[&format!("{goes}rm -rf ~/.hive")]);
}
