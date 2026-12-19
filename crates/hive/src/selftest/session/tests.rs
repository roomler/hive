use std::collections::{BTreeMap, BTreeSet};

use hive_claude::setup::{Entries, Form, Shell as Written, plan, status_line_command};
use hive_core::id::ProfileKey;
use hive_testkit::fake::claude::case::{Case, Run, Start};

use super::*;
use crate::selftest::Env;

/// The binary of an invented prefix, as setup names it.
fn program(system: System) -> PathBuf {
    if system == System::Windows {
        PathBuf::from(
            "C:\\Users\\someone\\AppData\\Local\\hive-selftest\\run-0123456789ab\\bin\\hive.exe",
        )
    } else {
        PathBuf::from("/home/someone/.cache/hive-selftest/run-0123456789ab/bin/hive")
    }
}

/// The home of the invented prefix.
fn home(system: System) -> PathBuf {
    program(system)
        .parent()
        .and_then(Path::parent)
        .expect("the prefix of the binary")
        .join("home")
}

/// The key of the invented profile.
fn key() -> ProfileKey {
    ProfileKey::try_from("0123456789abcdef".to_owned()).expect("a key")
}

/// The status line that setup writes for `binary` and `home`, for a POSIX shell.
fn setups_line(binary: &str, home: Option<&str>, system: System) -> String {
    status_line_command(binary, &key(), home, system, Written::Posix)
}

/// The system of this test, whose paths are absolute here.
fn system() -> System {
    if cfg!(windows) {
        System::Windows
    } else {
        System::Linux
    }
}

/// The file that setup writes into an empty profile, in the form `form`.
fn written(form: Form) -> Value {
    let system = system();
    let binary = program(system).display().to_string();
    let home = home(system).display().to_string();
    let entries = Entries {
        status_line: setups_line(&binary, Some(&home), system),
        binary,
        home: Some(home),
        form,
    };
    let planned = plan(None, &entries).expect("setup plans an empty profile");
    serde_json::from_slice(&planned.after).expect("setup writes JSON")
}

/// The keys of an object.
fn keys(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn the_inputs_of_the_session_have_the_keys_of_the_cases_of_the_kit() {
    let played = Played {
        session: "0f0e0d0c-0b0a-4908-8706-050403020100".to_owned(),
        work: PathBuf::from("/work"),
    };
    let mut differ = Vec::new();
    for headless in [true, false] {
        let run = Run::at(&played.session, Start::New, headless, "/work", "/config");
        for point in POINTS {
            let kit = Case::all()
                .flat_map(|case| case.points(&run))
                .find(|fired| fired.point == *point && !fired.input.contains("\"agent_id\""))
                .unwrap_or_else(|| panic!("a case of the kit fires {point}"));
            let kit: Value = serde_json::from_str(&kit.input).expect("the kit's input is JSON");
            let ours = input(point, &played, 1);
            if headless && keys(&ours) != keys(&kit) {
                differ.push(format!(
                    "{point}: ours {:?}, the kit's {:?}",
                    keys(&ours),
                    keys(&kit)
                ));
            }
            assert_eq!(ours["hook_event_name"], *point);
            assert_eq!(ours["session_id"], played.session.as_str());
        }
    }
    assert!(
        differ.is_empty(),
        "each input has the keys of the kit's headless case:\n{}",
        differ.join("\n")
    );
    let status = status_input(&played);
    for key in ["session_id", "transcript_path", "cwd", "model", "workspace"] {
        assert!(status.get(key).is_some(), "the status input names {key}");
    }
}

#[test]
fn what_setup_writes_in_the_form_command_is_played() {
    let system = system();
    let settings = Settings::of(
        &written(Form::Command),
        &program(system),
        &home(system),
        system,
    )
    .expect("it reads");
    for point in POINTS {
        let handlers = settings.handlers(point);
        assert_eq!(handlers.len(), 1, "one handler at {point}");
        assert_eq!(handlers[0].program, program(system));
        assert_eq!(
            handlers[0].args[..2],
            ["hook", "claude-code"],
            "the words of Hive's hook at {point}"
        );
    }
    assert!(
        matches!(&settings.status_line, Some(StatusLine::Shell(line)) if line.contains(" statusline --profile ")),
        "the status line is Hive's: {:?}",
        settings.status_line
    );
}

#[test]
fn a_handler_setup_did_not_write_is_refused() {
    let system = system();
    let ours = program(system);
    let prefix_home = home(system);
    let refused = |file: &Value| Settings::of(file, &ours, &prefix_home, system);
    let point_of = |result: Result<Settings, NotPlayable>| match result {
        Err(NotPlayable::NotSetups { point }) => point,
        other => panic!("refused as not setup's: {other:?}"),
    };

    let mut person = written(Form::Command);
    person["hooks"]["Stop"][0]["hooks"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "command", "command": "notify-me"}));
    assert_eq!(
        point_of(refused(&person)),
        "Stop",
        "a hook of the person's own"
    );

    let mut other = written(Form::Command);
    other["hooks"]["PreToolUse"][0]["hooks"][0]["command"] = json!(if system == System::Windows {
        "C:\\Tools\\hive.exe"
    } else {
        "/usr/local/bin/hive"
    });
    assert_eq!(
        point_of(refused(&other)),
        "PreToolUse",
        "a hook of another binary"
    );

    let mut not_a_hook = written(Form::Command);
    not_a_hook["hooks"]["PostToolUse"][0]["hooks"][0]["args"] = json!(["daemon", "stop"]);
    assert_eq!(
        point_of(refused(&not_a_hook)),
        "PostToolUse",
        "the binary of the prefix with words that are not those of Hive's hook"
    );

    let mut shell = written(Form::Command);
    let line = format!("{} hook claude-code", ours.display());
    shell["hooks"]["UserPromptSubmit"][0]["hooks"][0] = json!({"type": "command", "command": line});
    assert_eq!(
        point_of(refused(&shell)),
        "UserPromptSubmit",
        "a hook in the form with a shell"
    );

    let http = written(Form::Http {
        url: hive_claude::setup::hook_url(4317),
        key: "invented".to_owned(),
    });
    // Setup writes the form `http` at the points that a rule cannot close, and a command at the
    // others: the first point of the session in the form `http` is the one refused.
    let first_http = POINTS
        .iter()
        .find(|point| {
            http["hooks"][**point][0]["hooks"]
                .as_array()
                .is_some_and(|handlers| handlers.iter().any(|handler| handler["type"] == "http"))
        })
        .expect("setup writes a point in the form http");
    assert_eq!(
        point_of(refused(&http)),
        *first_http,
        "a hook of the type http, at the first point that setup writes so"
    );

    let mut status = written(Form::Command);
    status["statusLine"]["command"] = json!("my-own-line");
    assert_eq!(
        point_of(refused(&status)),
        "statusLine",
        "the person's status line"
    );

    let elsewhere = if system == System::Windows {
        "C:\\elsewhere\\home"
    } else {
        "/elsewhere/home"
    };
    let binary = ours.display().to_string();
    let home_text = prefix_home.display().to_string();
    let lines = [
        (
            setups_line(
                if system == System::Windows {
                    "C:/Tools/hive.exe"
                } else {
                    "/usr/local/bin/hive"
                },
                Some(&home_text),
                system,
            ),
            "the status line of another binary",
        ),
        (
            format!(
                "{binary} daemon stop; {}",
                setups_line(&binary, Some(&home_text), system)
            ),
            "the binary of the prefix with other words before its status line, through the shell",
        ),
        (
            setups_line(&binary, Some(elsewhere), system),
            "a status line with a home that is not the prefix's",
        ),
        (
            format!("notify-me; {}", setups_line(&binary, None, system)),
            "a command of the person's before the status line",
        ),
    ];
    for (command, what) in lines {
        let mut status = written(Form::Command);
        status["statusLine"]["command"] = json!(command);
        assert_eq!(point_of(refused(&status)), "statusLine", "{what}");
    }

    let mut exec = written(Form::Command);
    exec["statusLine"] = json!({
        "type": "command",
        "command": setups_line(&binary, Some(&home_text), system),
        "args": ["daemon", "stop", "statusline"],
    });
    assert_eq!(
        point_of(refused(&exec)),
        "statusLine",
        "a status line in the exec form, which setup never writes"
    );

    let mut home_hook = written(Form::Command);
    home_hook["hooks"]["Stop"][0]["hooks"][0]["args"] =
        json!(["hook", "claude-code", "--home", elsewhere]);
    assert_eq!(
        point_of(refused(&home_hook)),
        "Stop",
        "a hook with a home that is not the prefix's"
    );

    let mut never = written(Form::Command);
    never["hooks"]["PreToolUse"][0]["hooks"][0]["timeout"] = json!(0);
    assert_eq!(
        point_of(refused(&never)),
        "PreToolUse",
        "a hook whose bound is 0"
    );

    for own in ["HIVE_HOME", "Claude_Config_Dir", "TMP"] {
        let mut env = written(Form::Command);
        env["env"] = json!({ own: "/elsewhere" });
        assert!(
            matches!(refused(&env), Err(NotPlayable::Form(why)) if why.contains(own)),
            "env may not set {own} for the children"
        );
    }

    let mut powershell = written(Form::Command);
    powershell["statusLine"]["command"] = json!(status_line_command(
        &binary,
        &key(),
        None,
        system,
        Written::PowerShell
    ));
    assert!(
        refused(&powershell).is_ok(),
        "the line in the spelling of PowerShell, without a home, is setup's"
    );

    let mut missing = written(Form::Command);
    missing["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("SessionEnd");
    assert!(
        matches!(
            refused(&missing),
            Err(NotPlayable::NoHandler {
                point: "SessionEnd"
            })
        ),
        "a point without a handler"
    );

    assert!(
        matches!(refused(&json!([])), Err(NotPlayable::Form(_))),
        "a file that is no object"
    );
}

/// The variable that makes [`recorder`] write, with the file it writes to.
const RECORD: &str = "HIVE_SELFTEST_PLAY_RECORD";

/// A variable of `env` of the settings, which [`recorder`] writes down where it reached it.
const ADDED: &str = "HIVE_SELFTEST_PLAY_ADDED";

/// The name of [`recorder`] among the tests of the executable.
const RECORDER: &str = "selftest::session::tests::recorder";

/// The handler and the status line of the test below: this test executable, which reads its input
/// and adds a line to the file of [`RECORD`] with the point of the input (`status` where it names
/// none), its session, its last word and the value of [`ADDED`]. Without
/// its variable it passes at once.
#[test]
#[ignore = "a helper program that the test of the session starts; it does nothing without its variable"]
fn recorder() {
    use std::io::{Read as _, Write as _};

    let Some(record) = std::env::var_os(RECORD) else {
        return;
    };
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .expect("the recorder reads its input");
    let input: Value = serde_json::from_str(&text).expect("the input is JSON");
    // The last word, a second filter of the test harness that names no test.
    let word = std::env::args().next_back().unwrap_or_default();
    let added = std::env::var(ADDED).unwrap_or_default();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(record)
        .expect("the recorder opens its file");
    writeln!(
        file,
        "{} {} {word} {added}",
        input["hook_event_name"].as_str().unwrap_or("status"),
        input["session_id"].as_str().unwrap_or("none"),
    )
    .expect("the recorder writes its line");
}

/// The words that start [`recorder`], which says `said`.
fn recorder_words(said: &str) -> Vec<String> {
    [RECORDER, "--exact", "--ignored", "--test-threads=1", said]
        .map(str::to_owned)
        .to_vec()
}

#[test]
fn the_session_plays_each_point_in_order_and_the_status_line_after_the_start() {
    let home =
        hive_testkit::runner::home::Home::new("selftest-play").expect("a folder of the test");
    let record = home.folder().join("record.txt");
    let env = Env::of_this_process().expect("this process says what it runs");
    let mut children = Children {
        vars: std::collections::BTreeMap::new(),
    };
    for name in super::process::SYSTEM_VARS {
        if let Some((name, value)) = env.entry(name) {
            children.vars.insert(name.clone(), value.clone());
        }
    }
    let exe = std::env::current_exe().expect("the path of the test executable");
    let shell = Shell::of(env.system, &children.vars);
    // The status line as setup writes it: a line for the shell.
    let program = exe.display().to_string().replace('\\', "/");
    let said = recorder_words("line").join(" ");
    let status_line = match &shell {
        Shell::Posix(_) => format!("\"{program}\" {said}"),
        Shell::PowerShell(_) => format!("& \"{program}\" {said}"),
    };
    let settings = Settings {
        hooks: POINTS
            .iter()
            .map(|point| {
                (
                    (*point).to_owned(),
                    vec![Handler {
                        program: exe.clone(),
                        args: recorder_words(point),
                        waits: true,
                        timeout: Some(120),
                    }],
                )
            })
            .collect(),
        status_line: Some(StatusLine::Shell(status_line)),
        env: vec![
            (RECORD.to_owned(), record.display().to_string()),
            (ADDED.to_owned(), "reached".to_owned()),
        ],
    };
    let played = Played {
        session: "0f0e0d0c-0b0a-4908-8706-050403020100".to_owned(),
        work: home.folder().to_path_buf(),
    };
    let clock = hive_core::clock::SimulatedClock::new(hive_core::time::Timestamp::MIN);
    let fired = play(
        &settings,
        &played,
        &children,
        &shell,
        Duration::from_secs(120),
        &clock,
    )
    .expect("the session plays");
    let order: Vec<&str> = fired.iter().map(|fired| fired.point.as_str()).collect();
    assert_eq!(
        order,
        [
            "SessionStart",
            "statusLine",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "Stop",
            "SessionEnd"
        ],
        "each point once in its order, and the status line after the start"
    );
    for fired in &fired {
        assert!(
            fired.ran.passed(),
            "{} ran: {:?}\n{}",
            fired.point,
            fired.ran,
            String::from_utf8_lossy(&fired.ran.errors)
        );
    }
    let recorded = std::fs::read_to_string(&record).expect("the handlers wrote their lines");
    let session = &played.session;
    let expected: Vec<String> = [
        ("SessionStart", "SessionStart"),
        ("status", "line"),
        ("UserPromptSubmit", "UserPromptSubmit"),
        ("PreToolUse", "PreToolUse"),
        ("PostToolUse", "PostToolUse"),
        ("Stop", "Stop"),
        ("SessionEnd", "SessionEnd"),
    ]
    .iter()
    .map(|(point, word)| format!("{point} {session} {word} reached"))
    .collect();
    assert_eq!(
        recorded.lines().collect::<Vec<_>>(),
        expected,
        "each handler got the input of its point and its own words, the status line the input of \
         the status, and each the variables of env of the settings"
    );

    let mut gone = settings.clone();
    gone.hooks[0].1[0].program = home.folder().join("no-such-program");
    assert!(
        matches!(
            play(
                &gone,
                &played,
                &children,
                &shell,
                Duration::from_secs(120),
                &clock
            ),
            Err(NotPlayable::Start { point, .. }) if point == "SessionStart"
        ),
        "a handler that does not start ends the session, which names its point"
    );
}

/// Every input and the status line name the folder of the session that the selftest never makes,
/// under `work`, so that the daemon, which searches for the checkout of a session only from a
/// folder that stands, reads no `.hive/project.toml` of a folder above the prefix.
#[test]
fn the_session_names_a_folder_that_does_not_stand_so_nothing_above_the_prefix_is_searched() {
    let home = hive_testkit::runner::home::Home::new("selftest-cwd").expect("a folder");
    let above = home.folder();
    std::fs::create_dir_all(above.join(".hive")).expect("a folder above the prefix");
    std::fs::write(
        above.join(".hive").join("project.toml"),
        "name = \"above\"\n",
    )
    .expect("a project above the prefix");
    let work = above.join("run-000000000001").join("work");
    std::fs::create_dir_all(&work).expect("the work of a prefix");
    let played = Played {
        session: "0f0e0d0c-0b0a-4908-8706-050403020100".to_owned(),
        work: work.clone(),
    };
    let cwd = work.join(UNMADE).display().to_string();
    for point in POINTS {
        assert_eq!(input(point, &played, 1)["cwd"], cwd.as_str(), "{point}");
    }
    let status = status_input(&played);
    assert_eq!(status["cwd"], cwd.as_str());
    assert_eq!(status["workspace"]["current_dir"], cwd.as_str());
    assert_eq!(status["workspace"]["project_dir"], cwd.as_str());
    assert!(
        !Path::new(&cwd).exists(),
        "the folder of the session does not stand, so the daemon's search starts nowhere"
    );
}

/// The variables `vars` and nothing else.
fn vars_of(vars: &[(&str, OsString)]) -> BTreeMap<String, OsString> {
    vars.iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

/// A `PATH` of `folders`.
fn path_of(folders: &[PathBuf]) -> OsString {
    std::env::join_paths(folders).expect("a PATH")
}

#[test]
fn git_on_the_path_alone_is_the_sign_of_git_bash() {
    let root = PathBuf::from("tools").join("Git");
    let bash = root.join("bin").join("bash.exe");
    for git in [
        root.join("cmd"),
        root.join("bin"),
        root.join("mingw64").join("bin"),
    ] {
        let env = vars_of(&[("PATH", path_of(&[PathBuf::from("elsewhere"), git.clone()]))]);
        let files = [git.join("git.exe"), bash.clone()];
        assert_eq!(
            Shell::by(System::Windows, &env, &|path| files
                .iter()
                .any(|file| file == path)),
            Shell::Posix(bash.clone()),
            "git.exe in {} is the sign, and bash.exe of its root runs the line",
            git.display()
        );
        let alone = [git.join("git.exe")];
        assert!(
            matches!(
                Shell::by(System::Windows, &env, &|path| alone
                    .iter()
                    .any(|file| file == path)),
                Shell::Posix(_)
            ),
            "git.exe on the PATH is the sign also where no bash.exe stands beside it, as setup reads it"
        );
        assert!(
            matches!(
                Shell::by(System::Windows, &env, &|_| false),
                Shell::PowerShell(_)
            ),
            "no git.exe, no Git Bash"
        );
    }
    let lower = vars_of(&[("Path", path_of(&[root.join("cmd")]))]);
    let files = [root.join("cmd").join("git.exe"), bash.clone()];
    assert_eq!(
        Shell::by(System::Windows, &lower, &|path| files
            .iter()
            .any(|file| file == path)),
        Shell::Posix(bash),
        "Windows spells the PATH as it likes"
    );
}

#[test]
fn the_selftest_runs_the_line_in_the_shell_that_setup_wrote_it_for() {
    use crate::setup::claude::{OsFiles, shell};
    let home = hive_testkit::runner::home::Home::new("selftest-shell").expect("a folder");
    let root = home.folder().to_owned();
    let make = |path: &Path| {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, b"").expect("a file");
    };
    let named = root.join("named").join("bash.exe");
    let cmd = root.join("onpath").join("Git").join("cmd");
    let bare = root.join("bare").join("cmd");
    let files = root.join("files");
    let local = root.join("local");
    make(&named);
    make(&cmd.join("git.exe"));
    make(&root.join("onpath").join("Git").join("bin").join("bash.exe"));
    make(&bare.join("git.exe"));
    make(&files.join("Git").join("bin").join("bash.exe"));
    make(
        &local
            .join("Programs")
            .join("Git")
            .join("bin")
            .join("bash.exe"),
    );
    let os = |path: &Path| path.as_os_str().to_owned();
    let cases: Vec<(&str, Vec<(&str, OsString)>)> = vec![
        ("nothing", Vec::new()),
        ("named", vec![("CLAUDE_CODE_GIT_BASH_PATH", os(&named))]),
        (
            "named, no file",
            vec![("CLAUDE_CODE_GIT_BASH_PATH", os(&root.join("none.exe")))],
        ),
        (
            "git on the PATH",
            vec![("PATH", path_of(std::slice::from_ref(&cmd)))],
        ),
        (
            "git alone on the PATH",
            vec![("PATH", path_of(std::slice::from_ref(&bare)))],
        ),
        (
            "no git on the PATH",
            vec![("PATH", path_of(std::slice::from_ref(&root)))],
        ),
        ("Program Files", vec![("ProgramFiles", os(&files))]),
        ("ProgramW6432", vec![("ProgramW6432", os(&files))]),
        ("the user's programs", vec![("LOCALAPPDATA", os(&local))]),
        ("no Git there", vec![("ProgramFiles", os(&root))]),
    ];
    for (case, vars) in cases {
        // Setup reads its variables as the system gives them, in any case on Windows.
        let vars = vars_of(&vars);
        let written = shell(
            &OsFiles,
            &|name| {
                vars.iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map(|(_, value)| value.clone())
            },
            System::Windows,
        );
        let run = Shell::of(System::Windows, &vars);
        assert_eq!(
            matches!(run, Shell::Posix(_)),
            written == Written::Posix,
            "{case}: setup wrote the line for {written:?}, and the selftest runs it in {run:?}"
        );
    }
}
