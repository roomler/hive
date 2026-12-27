use hive_core::event::tool::ToolClass;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use serde_json::value::to_raw_value;
use serde_json::{Value, json};

use super::super::{LaunchesAreThePersons, RECORDS_REASON};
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

/// Whether `rule` refuses a call of `tool`, of the class `of`, with this input, for the sake of the records.
fn refuses(rule: &LaunchesAreThePersons, tool: &str, of: &str, input: &Value) -> bool {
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
    match rule.evaluate(&ask) {
        None => false,
        Some(Verdict::Act(Action::Deny { reason })) if reason == RECORDS_REASON => true,
        other => panic!("{other:?}"),
    }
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
            // Beside the folder in the same home and the same folder of the person.
            "rm ~/.hive/rules.toml.bak",
            "rm -rf ~/.hive/sessions-of-old",
            "rm -rf ~/.hive-test",
            "rm ~/.hive/*.bak",
            // Without `-r` it removes no folder.
            "rm -f ~/.hive/*",
            "rm -f /home/ada/.*",
            "rm -f ~/*.log",
            "rm -rf ~/*",
            "rm -rf ~/shop/target",
            "echo x > ~/.hive/notes.md",
            "touch ~/.hive",
            "mv notes.md ~",
            "mv notes.md ~/",
            "mv notes.md ~/.hive/",
            "cp notes.md /home/ada",
            "echo x > ~/.hive/sessions/../notes.md",
            "cd ~/.hive/sessions && cd .. && rm notes.md",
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
        &["rm -rf /private/tmp/home", "rm -rf /tmp/home/sessions"],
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
            json!({ "path": "/home/ada/.hive" }),
        ),
    ] {
        assert!(!refuses(&rule, tool, class, &input), "{tool} {input}");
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

/// A text of the most bytes that are read is judged in a time that grows with its length alone. The time itself is
/// the budget's (`crates/hive/tests/rules_budget.rs`): here stands that such texts are read to their ends.
#[test]
fn a_long_text_is_read_to_its_end() {
    let rule = rule_on(System::Linux);
    for of in [
        "/a ",
        "a ",
        "a/",
        "~/.hive/s ",
        "../b/",
        "*a",
        "cp(",
        "copyfile",
    ] {
        let long = of.repeat(15_000 / of.len());
        for begins in ["rm -rf ", "cd ~/.hive; rm -rf "] {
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
