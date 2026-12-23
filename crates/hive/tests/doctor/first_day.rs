//! The first day of a person who installs Hive before Claude Code, with the commands that setup
//! and the doctor name, run for real in the folders of the test: each step that an advice names
//! leaves the check better than it was, and undo takes back what the person did by hand.

use std::fs;
use std::path::{Path, PathBuf};

use hive::doctor::report::{Check, Id, Report, State};
use hive::setup::record;

use super::seeded::{Clean, Put, hive};

/// What a person does first, as setup and the doctor say it.
const FIRST: &str = "install Claude Code, run claude once, and then run ";

/// An install of a person without Claude Code: no `claude` on the path, and no `.claude` in the
/// user's folder.
fn before_claude_code() -> (Clean, PathBuf) {
    let mut clean = Clean::new(true, Put::Linked);
    let bin = clean.program.parent().expect("a folder").to_owned();
    clean.machine.set("PATH", bin);
    let profile = clean.machine.user.join(".claude");
    (clean, profile)
}

#[test]
fn no_hook_passes_where_the_program_that_each_starts_is_gone() {
    let mut clean = Clean::new(true, Put::Linked);
    fs::remove_file(&clean.program).expect("the program goes");
    let gone = of(&clean.report(), Id::Roundtrip);
    assert_eq!(gone.state, State::Skip, "{gone:?}");
    assert!(gone.says.contains("none can start"), "{gone:?}");
    // What the check of the binary says to do.
    clean.setup(&hive(), &[], Some(&clean.profile.clone()));
    let there = of(&clean.report(), Id::Roundtrip);
    assert_eq!(there.state, State::Pass, "{there:?}");
}

/// Puts `claude` on the path, as its installer does.
fn claude_on_the_path(clean: &mut Clean) {
    let bin = clean.program.parent().expect("a folder").to_owned();
    let harness = clean.folder().join("harness");
    clean.machine.set(
        "PATH",
        std::env::join_paths([bin, harness]).expect("a path"),
    );
}

fn of(report: &Report, id: Id) -> Check {
    report
        .checks
        .iter()
        .find(|check| check.id == id)
        .expect("each check runs")
        .clone()
}

/// Whether the advice of a check holds `part`.
fn advises(check: &Check, part: &str) -> bool {
    check
        .advice
        .as_deref()
        .is_some_and(|advice| advice.contains(part))
}

#[test]
fn claude_code_installed_after_hive_is_red_until_its_hooks_are_set() {
    let (mut clean, profile) = before_claude_code();
    let said = clean.setup(&hive(), &[], None);
    let last = said.lines().last().unwrap_or_default();
    assert!(
        last.contains(FIRST),
        "setup ends with the next step: {said}"
    );

    let report = clean.as_typed();
    let none = of(&report, Id::Hooks);
    assert_eq!(none.state, State::Warn, "{none:?}");
    assert!(advises(&none, FIRST), "{none:?}");
    assert!(
        advises(&of(&report, Id::Harness), FIRST),
        "{}",
        report.text()
    );
    assert!(!report.text().contains("no harness"), "{}", report.text());

    // Installed, and not run yet: `hive setup claude` alone would refuse the missing folder.
    claude_on_the_path(&mut clean);
    let unrun = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(unrun.state, State::Fail, "{unrun:?}");
    assert!(advises(&unrun, "run claude once"), "{unrun:?}");

    // Run once: the folder is there, and Hive still sees no session.
    fs::create_dir_all(&profile).expect("the folder that Claude Code makes");
    let report = clean.as_typed();
    let unset = of(&report, Id::Hooks);
    assert!(!report.green, "{}", report.text());
    assert_eq!(unset.state, State::Fail, "{unset:?}");
    assert_eq!(
        unset.advice.as_deref(),
        Some("set them with hive setup claude")
    );

    let program = clean.program.clone();
    clean.done(&program, &["setup", "claude"], None);
    let report = clean.as_typed();
    let set = of(&report, Id::Hooks);
    assert_eq!(set.state, State::Pass, "{set:?}");
    assert!(report.green, "{}", report.text());

    // The home folder of the user, where a terminal starts, holds the profile and no project.
    clean.machine.here = clean.machine.user.clone();
    let at_home = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(at_home.state, State::Pass, "{at_home:?}");

    // Undo takes out the hooks that the person set by hand, or each would name a program that is
    // gone.
    let undo = clean.setup(&hive(), &["--undo"], None);
    let settings = fs::read_to_string(profile.join("settings.json")).unwrap_or_default();
    assert!(
        !settings.contains("claude-code") && !settings.contains("statusline"),
        "{undo}\n{settings}"
    );
}

/// Another spelling of a folder: in capitals on Windows, and a link to it elsewhere.
fn spelled_otherwise(clean: &Clean, folder: &Path) -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let _ = clean;
        folder.display().to_string().to_uppercase().into()
    }
    #[cfg(unix)]
    {
        let link = clean.folder().join("another-spelling");
        std::os::unix::fs::symlink(folder, &link).expect("a link");
        link
    }
}

#[test]
fn undo_takes_a_profile_once_however_it_is_spelled() {
    let mut clean = Clean::new(true, Put::Linked);
    let profile = clean.profile.clone();
    fs::remove_file(profile.join("settings.json")).expect("the settings of the test go");
    clean.setup(&hive(), &[], Some(&profile));
    let other = spelled_otherwise(&clean, &profile);
    clean.setup(&hive(), &["--undo"], Some(&other));
    assert!(!clean.program.exists(), "the program is removed");
}

#[test]
fn undo_takes_the_hooks_beside_a_status_line_of_the_person() {
    let (mut clean, profile) = before_claude_code();
    clean.setup(&hive(), &[], None);
    fs::create_dir_all(&profile).expect("the folder that Claude Code makes");
    let program = clean.program.clone();
    clean.done(&program, &["setup", "claude"], None);
    let file = profile.join("settings.json");
    let mut settings: serde_json::Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    settings["statusLine"]["command"] = "a line of the person".into();
    fs::write(&file, format!("{settings:#}\n")).expect("the settings");
    let undo = clean.setup(&hive(), &["--undo"], None);
    let settings = fs::read_to_string(&file).expect("the settings");
    assert!(!program.exists(), "{undo}");
    assert!(
        !settings.contains("claude-code") && settings.contains("a line of the person"),
        "{undo}\n{settings}"
    );
}

#[test]
fn undo_says_what_it_cannot_take_back_before_it_changes_anything() {
    // The hooks stand, and the record from which undo puts the person's status line back is gone.
    let (mut clean, profile) = before_claude_code();
    clean.setup(&hive(), &["--no-harness"], None);
    fs::create_dir_all(&profile).expect("a profile");
    let file = profile.join("settings.json");
    let whole = super::seeded::set_up(&clean.program, &clean.home());
    fs::write(&file, whole.to_string()).expect("the settings");
    let undo = ["setup", "--no-path", "--no-logon", "--undo"];
    let (code, output, errors) = clean.hive(&hive(), &undo, None);
    assert_eq!(code, Some(1), "{output}\n{errors}");
    assert!(
        errors.contains("take statusLine out of") && errors.contains(&file.display().to_string()),
        "{errors}"
    );
    assert!(clean.program.exists(), "nothing is taken back: {output}");
    assert_eq!(
        fs::read_to_string(&file).expect("the settings"),
        whole.to_string()
    );
    // What it says, followed.
    let mut without = whole;
    without
        .as_object_mut()
        .expect("an object")
        .remove("statusLine");
    fs::write(&file, without.to_string()).expect("the settings");
    clean.setup(&hive(), &["--undo"], None);
    assert!(!clean.program.exists());
    let settings = fs::read_to_string(&file).expect("the settings");
    assert!(!settings.contains("claude-code"), "{settings}");
}

#[test]
fn undo_passes_over_a_profile_that_holds_nothing_any_more() {
    let mut clean = Clean::new(true, Put::Linked);
    let profile = clean.profile.clone();
    let file = profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    clean.setup(&hive(), &[], Some(&profile));
    let program = clean.program.clone();
    fs::remove_file(&file).expect("the person removes the settings");
    let undo = clean.setup(&hive(), &["--undo"], Some(&profile));
    assert!(undo.contains("holds nothing of Hive's any more"), "{undo}");
    assert!(!program.exists(), "{undo}");
}

#[test]
fn undo_takes_a_profile_set_up_by_hand_whatever_the_terminal_names() {
    let (mut clean, _) = before_claude_code();
    let program = clean.program.clone();
    let work = clean.folder().join("work");
    fs::create_dir_all(&work).expect("another profile");
    let file = work.join("settings.json");
    // One that the record names, since the command by hand notes it.
    clean.setup(&hive(), &[], None);
    clean.done(&program, &["setup", "claude"], Some(&work));
    let undo = clean.setup(&hive(), &["--undo"], None);
    assert!(!program.exists(), "the program is removed: {undo}");
    assert!(!file.exists(), "it is as before: {undo}");
    // One that a build before set up, whose record does not name it.
    clean.setup(&hive(), &[], None);
    clean.done(&program, &["setup", "claude"], Some(&work));
    let mut record = record::read(&clean.home())
        .expect("the record reads")
        .expect("setup leaves a record");
    record.harness = hive::setup::record::HarnessDone::NotAsked;
    record::write(&clean.home(), &record).expect("the record of before");
    let undo = ["setup", "--no-path", "--no-logon", "--undo"];
    let (code, output, errors) = clean.hive(&hive(), &undo, None);
    assert_eq!(code, Some(1), "{output}\n{errors}");
    assert!(
        errors.contains("--config-dir") && program.exists(),
        "{errors}"
    );
    let named = work.to_str().expect("a path of the test is text");
    clean.setup(&hive(), &["--undo", "--config-dir", named], None);
    assert!(!program.exists() && !file.exists(), "it is as before");
}

#[test]
fn undo_by_hand_that_leaves_an_entry_keeps_the_profile_in_the_record() {
    let mut clean = Clean::new(true, Put::Linked);
    let profile = clean.profile.clone();
    let file = profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    clean.setup(&hive(), &[], Some(&profile));
    let whole = fs::read_to_string(&file).expect("the settings");
    // The record of what stood there before setup is gone, so the status line stays.
    fs::remove_dir_all(clean.home().join("setup").join("claude")).expect("the records go");
    let (code, output, errors) =
        clean.hive(&hive(), &["setup", "claude", "--undo"], Some(&profile));
    assert_eq!(code, Some(1), "{output}\n{errors}");
    let left = fs::read_to_string(&file).expect("the settings");
    assert!(left.contains("statusline"), "{left}");
    let undo = ["setup", "--no-path", "--no-logon", "--undo"];
    let (code, output, errors) = clean.hive(&hive(), &undo, None);
    assert_eq!(code, Some(1), "{output}\n{errors}");
    assert!(clean.program.exists(), "the status line runs it: {errors}");
    let mut without: serde_json::Value = serde_json::from_str(&whole).expect("JSON");
    without
        .as_object_mut()
        .expect("an object")
        .remove("statusLine");
    fs::write(&file, without.to_string()).expect("the settings");
    clean.setup(&hive(), &["--undo"], None);
    assert!(!clean.program.exists());
}

#[test]
fn undo_looks_at_the_profile_of_the_user_whatever_the_environment_names() {
    let (mut clean, own) = before_claude_code();
    let work = clean.folder().join("work");
    for profile in [&own, &work] {
        fs::create_dir_all(profile).expect("a profile");
    }
    clean.setup(&hive(), &[], Some(&work));
    let program = clean.program.clone();
    // A dry run notes nothing, and one that took its profile out leaves no name in the record.
    let profiles = |clean: &Clean| {
        record::read(&clean.home())
            .expect("the record reads")
            .expect("setup leaves a record")
            .profiles()
            .to_vec()
    };
    let before = profiles(&clean);
    clean.done(&program, &["setup", "claude", "--dry-run"], Some(&own));
    assert_eq!(profiles(&clean), before);
    clean.done(&program, &["setup", "claude"], Some(&own));
    assert_eq!(profiles(&clean).len(), before.len() + 1);
    clean.done(
        &program,
        &["setup", "claude", "--undo", "--dry-run"],
        Some(&own),
    );
    assert_eq!(profiles(&clean).len(), before.len() + 1);
    clean.done(&program, &["setup", "claude", "--undo"], Some(&own));
    assert_eq!(profiles(&clean), before);
    // One that a build before set up, whose record does not name it.
    clean.done(&program, &["setup", "claude"], Some(&own));
    let mut record = record::read(&clean.home())
        .expect("the record reads")
        .expect("setup leaves a record");
    record.harness = hive::setup::record::HarnessDone::Claude { profiles: before };
    record::write(&clean.home(), &record).expect("the record of before");
    let undo = clean.setup(&hive(), &["--undo"], Some(&work));
    assert!(!program.exists(), "{undo}");
    for profile in [&own, &work] {
        assert!(!profile.join("settings.json").exists(), "{undo}");
    }
}

#[test]
fn undo_leaves_a_profile_that_was_handed_over_to_another_home() {
    let mut clean = Clean::new(true, Put::Linked);
    let profile = clean.profile.clone();
    let file = profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    clean.setup(&hive(), &[], Some(&profile));
    let record = record::read(&clean.home())
        .expect("the record reads")
        .expect("setup leaves a record");
    clean.done(&hive(), &["setup", "claude", "--undo"], Some(&profile));
    let mut other = Clean::new(true, Put::Linked);
    other.setup(&hive(), &[], Some(&profile));
    let theirs = fs::read_to_string(&file).expect("the settings");
    // The record of a build that did not note it names the profile still.
    record::write(&clean.home(), &record).expect("the record of before");
    let undo = clean.setup(&hive(), &["--undo"], Some(&profile));
    assert!(undo.contains("another Hive"), "{undo}");
    assert!(!clean.program.exists(), "{undo}");
    assert_eq!(fs::read_to_string(&file).expect("the settings"), theirs);
    // Undo again, with nothing left of the first Hive but its home, ends well too.
    clean.setup(&hive(), &["--undo"], None);
}

#[test]
fn settings_with_a_byte_order_mark_are_read_and_those_that_are_no_json_are_said() {
    let (mut clean, profile) = before_claude_code();
    fs::create_dir_all(&profile).expect("the folder that Claude Code makes");
    let file = profile.join("settings.json");
    let before = b"\xEF\xBB\xBF{\"model\": \"a model\"}\n";
    fs::write(&file, before).expect("the settings");
    clean.setup(&hive(), &[], None);
    let hooks = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(hooks.state, State::Pass, "{hooks:?}");
    clean.setup(&hive(), &[], None);
    let whole = fs::read(&file).expect("the settings");
    let mut commented = whole.clone();
    commented.extend_from_slice(b"// a comment\n");
    fs::write(&file, &commented).expect("the settings");
    let undo = ["setup", "--no-path", "--no-logon", "--undo"];
    let (code, output, errors) = clean.hive(&hive(), &undo, None);
    assert_eq!(code, Some(1), "{output}\n{errors}");
    assert!(
        errors.contains("is no JSON") && errors.contains("is kept") && clean.program.exists(),
        "{errors}"
    );
    fs::write(&file, &whole).expect("the settings");
    clean.setup(&hive(), &["--undo"], None);
    assert_eq!(fs::read(&file).expect("the settings"), before);
}

#[test]
fn the_advice_on_the_hooks_of_another_home_ends_well() {
    let mut clean = Clean::new(true, Put::Linked);
    let profile = clean.profile.clone();
    let file = profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    let mut other = Clean::new(true, Put::Linked);
    let elsewhere = other.home();
    other.setup(&hive(), &[], Some(&profile));
    let before = fs::read_to_string(&file).expect("the settings");
    let hooks = of(&clean.report(), Id::Hooks);
    assert_eq!(hooks.state, State::Fail, "{hooks:?}");
    for part in [
        " setup claude --undo --config-dir",
        "with HIVE_HOME set to",
        &elsewhere.display().to_string(),
    ] {
        assert!(advises(&hooks, part), "{part}: {hooks:?}");
    }
    // Setup without that first says the same, and leaves the hooks as they are.
    let words = ["setup", "--no-path", "--no-logon"];
    let (code, output, errors) = clean.hive(&hive(), &words, Some(&profile));
    assert_eq!(code, Some(1), "{output}\n{errors}");
    assert!(errors.contains(" setup claude --undo"), "{errors}");
    assert_eq!(fs::read_to_string(&file).expect("the settings"), before);
    // The advice, followed: the home that keeps the record undoes it, and setup runs again.
    let named = profile.to_str().expect("a path of the test is text");
    let undo = ["setup", "claude", "--undo", "--config-dir", named];
    other.done(&hive(), &undo, None);
    clean.setup(&hive(), &[], Some(&profile));
    let mended = of(&clean.report(), Id::Hooks);
    assert_eq!(mended.state, State::Pass, "{mended:?}");
}

#[test]
fn a_profile_without_hooks_beside_the_one_of_the_record_is_a_warning() {
    let (mut clean, own) = before_claude_code();
    fs::create_dir_all(&own).expect("the folder that Claude Code makes");
    clean.setup(&hive(), &[], None);
    let one = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(one.state, State::Pass, "{one:?}");
    assert!(one.says.contains("1 profile of Claude Code"), "{one:?}");
    let work = clean.folder().join("work");
    fs::create_dir_all(&work).expect("another profile");
    clean.machine.set("CLAUDE_CONFIG_DIR", &work);
    let two = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(two.state, State::Warn, "{two:?}");
    assert!(two.says.contains(&work.display().to_string()), "{two:?}");
    assert!(advises(&two, "hive setup claude"), "{two:?}");
    let program = clean.program.clone();
    clean.done(&program, &["setup", "claude"], Some(&work));
    let both = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(both.state, State::Pass, "{both:?}");
    assert!(both.says.contains("2 profiles"), "{both:?}");
}

#[test]
fn a_profile_of_an_earlier_setup_is_no_first_day() {
    let (mut clean, _) = before_claude_code();
    let work = clean.profile.clone();
    let named = work.to_str().expect("a path of the test is text");
    clean.setup(&hive(), &["--config-dir", named], None);
    let again = clean.setup(&hive(), &[], None);
    assert!(!again.contains(FIRST), "{again}");
}

#[test]
fn undo_leaves_the_hooks_of_another_install() {
    let (mut clean, profile) = before_claude_code();
    clean.setup(&hive(), &["--no-harness"], None);
    fs::create_dir_all(&profile).expect("a profile");
    let other = super::seeded::set_up(
        &clean.folder().join("elsewhere").join("hive"),
        &clean.folder().join("another-home"),
    );
    fs::write(profile.join("settings.json"), other.to_string()).expect("the settings");
    clean.setup(&hive(), &["--undo"], None);
    assert_eq!(
        fs::read_to_string(profile.join("settings.json")).expect("the settings"),
        other.to_string()
    );
}

#[test]
fn the_skip_of_the_hooks_is_the_persons_own_word() {
    let (mut clean, profile) = before_claude_code();
    claude_on_the_path(&mut clean);
    fs::create_dir_all(&profile).expect("the folder that Claude Code makes");
    let said = clean.setup(&hive(), &["--no-harness"], None);
    assert!(!said.contains(FIRST), "{said}");
    let skipped = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(skipped.state, State::Skip, "{skipped:?}");
    assert!(skipped.says.contains("--no-harness"), "{skipped:?}");

    // A record of a build before the field does not say who asked, and claims nothing.
    let mut record = record::read(&clean.home())
        .expect("the record reads")
        .expect("setup leaves a record");
    record.harness_asked = None;
    record::write(&clean.home(), &record).expect("the record of before");
    let before = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(before.state, State::Fail, "{before:?}");
    assert!(advises(&before, "hive setup claude"), "{before:?}");

    // What the skip says to do is seen once it is done, whatever the record says.
    record.harness_asked = Some(false);
    record::write(&clean.home(), &record).expect("the record");
    let program = clean.program.clone();
    clean.done(&program, &["setup", "claude"], None);
    let set = of(&clean.as_typed(), Id::Hooks);
    assert_eq!(set.state, State::Pass, "{set:?}");
}

#[test]
fn a_status_line_of_the_person_goes_inside_hives_with_the_advice() {
    let mut clean = Clean::new(true, Put::Linked);
    let file = clean.profile.join("settings.json");
    fs::remove_file(&file).expect("the settings of the test go");
    let (program, profile) = (clean.program.clone(), clean.profile.clone());
    clean.done(&program, &["setup", "claude"], Some(&profile));
    let mut settings: serde_json::Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    settings["statusLine"]["command"] = "a line of the person".into();
    fs::write(&file, format!("{settings:#}\n")).expect("the settings");
    let theirs = of(&clean.report(), Id::Hooks);
    assert_eq!(theirs.state, State::Warn, "{theirs:?}");
    assert!(advises(&theirs, "run hive setup"), "{theirs:?}");
    clean.setup(&program, &[], Some(&profile));
    let ours = of(&clean.report(), Id::Hooks);
    assert_eq!(ours.state, State::Pass, "{ours:?}");
}

#[test]
fn a_home_that_moved_is_named_by_its_hooks_after_the_advice() {
    // The advice on a home in a synced folder, followed: the home moves with its records, and
    // setup under it makes the hooks name it.
    let mut clean = Clean::new(false, Put::Linked);
    let profile = clean.profile.clone();
    fs::remove_file(profile.join("settings.json")).expect("the settings of the test go");
    clean.setup(&hive(), &[], Some(&profile));
    let elsewhere = clean.folder().join("local").join("home");
    clean.move_home(&elsewhere);
    let moved = of(&clean.report(), Id::Hooks);
    assert_eq!(moved.state, State::Fail, "{moved:?}");
    assert!(moved.says.contains("another home"), "{moved:?}");
    clean.setup(&hive(), &[], Some(&profile));
    let named = of(&clean.report(), Id::Hooks);
    assert_eq!(named.state, State::Pass, "{named:?}");
}

#[test]
fn a_record_that_does_not_read_is_said_and_the_advice_brings_it_back() {
    let (mut clean, _) = before_claude_code();
    clean.setup(&hive(), &["--no-harness"], None);
    let file = record::file(&clean.home());
    fs::write(&file, "{").expect("a record that does not read");
    let unread = of(&clean.as_typed(), Id::Home);
    assert_eq!(unread.state, State::Warn, "{unread:?}");
    assert!(
        advises(&unread, &file.display().to_string()),
        "the advice names the file: {unread:?}"
    );
    let (code, _, _) = clean.hive(&hive(), &["setup", "--undo"], None);
    assert_eq!(code, Some(1), "undo is refused, as the finding says");
    fs::remove_file(&file).expect("the record goes");
    clean.setup(&hive(), &["--no-harness"], None);
    let home = of(&clean.as_typed(), Id::Home);
    assert_eq!(home.state, State::Pass, "{home:?}");
}

#[test]
fn a_database_that_is_no_store_goes_with_its_log_and_a_new_one_comes() {
    let mut clean = Clean::new(false, Put::Linked);
    let file = clean.home().join(hive_store::sqlite::FILE);
    fs::write(&file, b"no database").expect("a file of another kind");
    let database = of(&clean.report(), Id::Database);
    assert_eq!(database.state, State::Fail, "{database:?}");
    for part in ["hive daemon stop", "-wal", "hive daemon start"] {
        assert!(advises(&database, part), "{part}: {database:?}");
    }
    fs::rename(&file, clean.folder().join("aside.db")).expect("moved away");
    clean.start();
    let new = of(&clean.report(), Id::Database);
    assert_eq!(new.state, State::Pass, "{new:?}");
}

/// A hook that a person wrote in the form with a shell, with quotes, is read as setup reads it: it
/// passes, and setup finds nothing to do.
#[test]
fn a_hook_in_the_form_with_a_shell_is_named_as_it_is_written() {
    for form in [
        "\"{p}\" hook claude-code --home \"{h}\"",
        "& '{p}' hook claude-code --home '{h}'",
    ] {
        let mut clean = Clean::new(true, Put::Linked);
        let profile = clean.profile.clone();
        let file = profile.join("settings.json");
        fs::remove_file(&file).expect("the settings of the test go");
        clean.setup(&hive(), &[], Some(&profile));
        let slashes = |path: &Path| path.display().to_string().replace('\\', "/");
        let command = form
            .replace("{p}", &slashes(&clean.program))
            .replace("{h}", &slashes(&clean.home()));
        let mut settings: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
        settings["hooks"]["Stop"] =
            serde_json::json!([{"hooks": [{"type": "command", "command": command}]}]);
        fs::write(&file, settings.to_string()).expect("the settings");
        let written = of(&clean.report(), Id::Hooks);
        assert_eq!(written.state, State::Pass, "{form}: {written:?}");
        clean.setup(&hive(), &[], Some(&profile));
        let after = of(&clean.report(), Id::Hooks);
        assert_eq!(after.state, State::Pass, "{form}: {after:?}");
    }
}
