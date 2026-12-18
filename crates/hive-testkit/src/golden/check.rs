//! What every golden log of the kit holds beyond its format (the module doc of `golden`).
//!
//! The reader of the format ([`GoldenLog::read`]) holds a log to what a server needs to serve it.
//! This check holds a log of the kit to what a later block needs to be held by it.
//!
//! | Rule | A log breaks it where |
//! |---|---|
//! | read | a text does not read as an event, a text of a kind that the build knows does not read in full, or an event that reads does not pass `Event::new` under the id that it carries |
//! | unknown kind | no text is of a kind that no build knows |
//! | unknown field | no event that reads holds a field of its envelope that no build knows |
//! | start | an event of a run comes before the start of that run, and no checkpoint lies between the two |
//! | by hand | a `session.started` that states the id that its harness gave the session lies in no run, or in a run that no `run.started` of the log starts. Hive writes the run and its root agent around such a session that the person started, and a scenario states both under `hive:` (the format of `crate::scenario`). A session that Hive launched lies in the run that launched it |
//! | move | two checkpoints in a row give a project another path, and an event of a run of that project lies between them |
//! | sums | the cost, the requests or the tokens of a run, an agent or a session, or what an account spent on the day of the checkpoint, differ from the sums of their cost lines |
//! | scrub | the check of the fixtures ([`crate::scrub::check`]) finds something in one of the two files |
//!
//! The check of the fixtures is asked here with no names of the person's own: its rule `own` reads
//! them where the check of every fixture runs ([`crate::scrub::check::check_all`]), which holds the
//! folder `logs/` of the kit with every other fixture.
//!
//! # Why the two rules of the tree
//!
//! The mock judges each event by the first checkpoint at or after it ([`GoldenLog::standing`]).
//! An event of a run that comes before the start of its run is judged as of a known run where no
//! checkpoint lies between the two, while the contract still counts it under the installation.
//! And no event says a move of a project, so a log cannot show where between two checkpoints a
//! project moved: the rule asks that no event of the project lie between the tree before the move
//! and the tree after it. Every event of the project is then judged by a tree that places it
//! where it stood, wherever between the two checkpoints the move was.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_api::contract::cost::CostLine;
use hive_api::contract::views::CostSum;
use hive_core::cost::{CostError, Count, TokenCounts};
use hive_core::event::{Data, Event, ReadEvent, Why};
use hive_core::id::{ProjectId, RunId};
use serde::Serialize;
use serde_json::value::RawValue;

use super::build::{events_text, views_text};
use super::format::{Checkpoint, EVENTS, GoldenLog, VIEWS};

/// One rule that a log does not keep, as a sentence that names the position or the checkpoint.
pub type Finding = String;

/// Holds a log to the rules of the kit, and gives every rule that it does not keep.
pub fn check(log: &GoldenLog) -> Vec<Finding> {
    check_with(log, &|file, bytes| {
        crate::scrub::check::check(file, bytes, None, &[])
            .into_iter()
            .map(|finding| {
                format!(
                    "{} line {}: it breaks the rule `{}` of the check of the fixtures",
                    finding.file.display(),
                    finding.line,
                    finding.rule
                )
            })
            .collect()
    })
}

/// The check with the check of the fixtures given, which [`check`] takes from
/// [`crate::scrub::check`]. A test gives one of its own.
pub(crate) fn check_with(
    log: &GoldenLog,
    scrub: &dyn Fn(&Path, &[u8]) -> Vec<Finding>,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let said = read_all(log, &mut findings);
    starts(log, &said, &mut findings);
    by_hand(&said, &mut findings);
    moves(log, &said, &mut findings);
    for checkpoint in &log.views.checkpoints {
        sums(checkpoint, &mut findings);
    }
    findings.extend(scrub(Path::new(EVENTS), events_text(log).as_bytes()));
    findings.extend(scrub(Path::new(VIEWS), views_text(log).as_bytes()));
    findings
}

/// What one text of a log says for the rules of the tree.
#[derive(Clone, Copy, Default)]
struct Said {
    /// The run that its envelope states, read in full or not.
    run: Option<RunId>,
    /// The project of the run that it starts, where it is a `run.started` that reads.
    starts: Option<ProjectId>,
    /// Whether its kind is `run.started`, read in full or not.
    run_start: bool,
    /// Whether it is a `session.started` that reads and states the id that its harness gave the
    /// session.
    named: bool,
}

/// Reads every text, and holds the rules of reading, of the unknown kind and of the unknown field.
fn read_all(log: &GoldenLog, findings: &mut Vec<Finding>) -> Vec<Said> {
    let (mut kinds, mut fields) = (0_usize, 0_usize);
    let mut said = Vec::with_capacity(log.texts.len());
    for (at, text) in log.texts.iter().enumerate() {
        let position = at + 1;
        let read = RawValue::from_string(text.clone())
            .ok()
            .and_then(|raw| ReadEvent::from_text_stated(raw).ok());
        let Some((event, stated)) = read else {
            findings.push(format!(
                "position {position}: the text does not read as an event"
            ));
            said.push(Said::default());
            continue;
        };
        let kind = stated
            .kind
            .as_ref()
            .map_or("no kind", |kind| kind.as_str())
            .to_owned();
        let mut starts = None;
        let mut named = false;
        match &event {
            ReadEvent::Unread(unread) if unread.why() == Why::Kind && stated.kind.is_some() => {
                kinds += 1;
            }
            ReadEvent::Unread(unread) => findings.push(format!(
                "position {position}: the text of {kind} does not read in full ({:?}: {}), where a log of the kit keeps unread only an event of a kind that no build knows",
                unread.why(),
                unread.error()
            )),
            ReadEvent::Read(event) => {
                if event.unknown_fields().next().is_some() {
                    fields += 1;
                }
                if let Err(why) = Event::new(event.as_ref().clone().into_fields()) {
                    findings.push(format!(
                        "position {position}: the event {kind} {} does not pass Event::new under the id that it carries: {why}",
                        event.id
                    ));
                }
                match &event.data {
                    Data::RunStarted(started) => starts = Some(started.project),
                    Data::SessionStarted(started) => named = started.harness_id.is_some(),
                    _ => {}
                }
            }
        }
        said.push(Said {
            run: stated.run,
            starts,
            run_start: kind == "run.started",
            named,
        });
    }
    if kinds == 0 {
        findings.push(
            "the log holds no event of a kind that no build knows, which every log of the kit holds so that whatever plays it is held to keeping one: the bench adds `later.thing` after the first event"
                .to_owned(),
        );
    }
    if fields == 0 {
        findings.push(
            "the log holds no event with a field of its envelope that no build knows, which every log of the kit holds so that whatever plays it is held to keeping one: the bench adds `region` to the last event"
                .to_owned(),
        );
    }
    said
}

/// The project of each run, by its first start in the log and by the views of the checkpoints.
fn projects_of(log: &GoldenLog, said: &[Said]) -> BTreeMap<RunId, ProjectId> {
    let mut projects = BTreeMap::new();
    for one in said {
        if let (Some(run), Some(project)) = (one.run, one.starts) {
            projects.entry(run).or_insert(project);
        }
    }
    for checkpoint in &log.views.checkpoints {
        for view in &checkpoint.views.runs {
            projects.entry(view.run.id).or_insert(view.run.project);
        }
    }
    projects
}

/// The rule of the start: an event of a run that comes before the start of the run has a
/// checkpoint at it or after it and before the start. One finding for each such run.
fn starts(log: &GoldenLog, said: &[Said], findings: &mut Vec<Finding>) {
    let mut start: BTreeMap<RunId, usize> = BTreeMap::new();
    for (at, one) in said.iter().enumerate() {
        if let (Some(run), Some(_)) = (one.run, one.starts) {
            start.entry(run).or_insert(at + 1);
        }
    }
    let afters: Vec<usize> = log
        .views
        .checkpoints
        .iter()
        .map(|checkpoint| checkpoint.after as usize)
        .collect();
    let mut early: BTreeMap<RunId, (usize, usize)> = BTreeMap::new();
    for (at, one) in said.iter().enumerate() {
        let position = at + 1;
        let Some(run) = one.run else { continue };
        let Some(&begins) = start.get(&run) else {
            continue;
        };
        let between = afters
            .iter()
            .any(|after| (position..begins).contains(after));
        if position < begins && !between {
            let entry = early.entry(run).or_insert((position, 0));
            entry.1 += 1;
        }
    }
    for (run, (first, count)) in early {
        findings.push(format!(
            "position {first}: {count} events of the run {run} from here on come before the start of that run at position {}, and no checkpoint lies between: the mock would judge them as of a known run, where the contract counts them under the installation",
            start[&run]
        ));
    }
}

/// The rule of a session by hand: the start of a session that states the id that its harness gave
/// it lies in a run that a `run.started` of the log starts, read in full or not, since the rule of
/// reading names one that does not read. One finding for each such start.
fn by_hand(said: &[Said], findings: &mut Vec<Finding>) {
    let started: BTreeSet<RunId> = said
        .iter()
        .filter(|one| one.run_start)
        .filter_map(|one| one.run)
        .collect();
    for (at, one) in said.iter().enumerate().filter(|(_, one)| one.named) {
        let lies = match one.run {
            Some(run) if started.contains(&run) => continue,
            Some(run) => format!("lies in the run {run}, which no run.started of the log starts"),
            None => "lies in no run".to_owned(),
        };
        findings.push(format!(
            "position {}: the start of a session that states the id that its harness gave it {lies}: Hive writes the run and its root agent around such a session that the person started, and a scenario states both under hive:",
            at + 1
        ));
    }
}

/// The path of each project of a checkpoint.
fn paths(checkpoint: &Checkpoint) -> BTreeMap<ProjectId, &str> {
    checkpoint
        .views
        .projects
        .iter()
        .map(|view| (view.project.id, view.path.as_str()))
        .collect()
}

/// The rule of the move: no event of a run of a project lies between two checkpoints in a row that
/// give the project another path. One finding for each such project and pair.
fn moves(log: &GoldenLog, said: &[Said], findings: &mut Vec<Finding>) {
    let projects = projects_of(log, said);
    for pair in log.views.checkpoints.windows(2) {
        let (before, after) = (paths(&pair[0]), paths(&pair[1]));
        let moved: BTreeMap<ProjectId, (&str, &str)> = before
            .iter()
            .filter_map(|(id, was)| {
                after
                    .get(id)
                    .filter(|is| *is != was)
                    .map(|is| (*id, (*was, *is)))
            })
            .collect();
        if moved.is_empty() {
            continue;
        }
        let mut found: BTreeMap<ProjectId, (usize, usize)> = BTreeMap::new();
        let range = pair[0].after as usize..pair[1].after as usize;
        for (at, one) in said.iter().enumerate().take(range.end).skip(range.start) {
            let project = one.run.and_then(|run| projects.get(&run));
            if let Some(project) = project.filter(|project| moved.contains_key(project)) {
                let entry = found.entry(*project).or_insert((at + 1, 0));
                entry.1 += 1;
            }
        }
        for (project, (first, count)) in found {
            let (was, is) = moved[&project];
            findings.push(format!(
                "position {first}: {count} events of runs of the project {is} lie between the checkpoints after {} and after {}, which place it at {was} and at {is}: a move needs a checkpoint of its own, with no event of the project between the tree before it and the tree after it",
                pair[0].after, pair[1].after
            ));
        }
    }
}

/// What a group of cost lines adds up to.
struct Sum {
    cost: CostSum,
    requests: Count,
    tokens: TokenCounts,
}

fn sum<'a>(lines: impl Iterator<Item = &'a CostLine>) -> Result<Sum, CostError> {
    let mut sum = Sum {
        cost: CostSum::default(),
        requests: Count::ZERO,
        tokens: TokenCounts::ZERO,
    };
    for line in lines {
        sum.cost = sum.cost.checked_add(line.amounts.cost)?;
        sum.requests = sum.requests.checked_add(line.amounts.requests)?;
        sum.tokens = sum.tokens.checked_add(&line.amounts.tokens)?;
    }
    Ok(sum)
}

/// A value as a finding shows it.
fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_else(|why| format!("<not written: {why}>"))
}

/// The rule of the sums, at one checkpoint.
fn sums(checkpoint: &Checkpoint, findings: &mut Vec<Finding>) {
    let views = &checkpoint.views;
    let lines = &views.cost_lines;
    let at = format!("the checkpoint after {}", checkpoint.after);
    let mut held = |what: String,
                    shown: (&CostSum, &Count, Option<&TokenCounts>),
                    of: Result<Sum, CostError>| {
        let sum = match of {
            Ok(sum) => sum,
            Err(why) => {
                findings.push(format!(
                    "{at}: the cost lines of {what} do not add up: {why}"
                ));
                return;
            }
        };
        let (cost, requests, tokens) = shown;
        if *cost != sum.cost {
            findings.push(format!(
                "{at}: {what} shows the cost {} where its cost lines sum to {}",
                json(cost),
                json(&sum.cost)
            ));
        }
        if *requests != sum.requests {
            findings.push(format!(
                "{at}: {what} shows {} requests where its cost lines sum to {}",
                requests.get(),
                sum.requests.get()
            ));
        }
        if let Some(tokens) = tokens.filter(|tokens| **tokens != sum.tokens) {
            findings.push(format!(
                "{at}: {what} shows the tokens {} where its cost lines sum to {}",
                json(tokens),
                json(&sum.tokens)
            ));
        }
    };
    for view in &views.runs {
        let of = sum(lines.iter().filter(|line| line.run == view.run.id));
        let what = format!("the run {} ({})", view.run.name, view.run.id);
        held(what, (&view.cost, &view.requests, None), of);
    }
    for view in &views.agents {
        let of = sum(lines.iter().filter(|line| line.agent == view.agent.id));
        let what = format!("the agent {} ({})", view.agent.name, view.agent.id);
        held(what, (&view.cost, &view.requests, Some(&view.tokens)), of);
    }
    for view in &views.sessions {
        let of = sum(lines.iter().filter(|line| line.session == view.session.id));
        let what = format!("the session {}", view.session.id);
        held(what, (&view.cost, &view.requests, Some(&view.tokens)), of);
    }
    let accounts: BTreeSet<String> = views
        .accounts
        .iter()
        .map(|view| json(&view.reference))
        .collect();
    for view in &views.accounts {
        let today = lines.iter().filter(|line| {
            line.day == checkpoint.today && line.account.as_ref() == Some(&view.reference)
        });
        match sum(today) {
            Ok(sum) if sum.cost == view.today => {}
            Ok(sum) => findings.push(format!(
                "{at}: the account {} shows {} spent today where its cost lines of {} sum to {}",
                json(&view.reference),
                json(&view.today),
                checkpoint.today.as_str(),
                json(&sum.cost)
            )),
            Err(why) => findings.push(format!(
                "{at}: the cost lines of the account {} do not add up: {why}",
                json(&view.reference)
            )),
        }
    }
    for line in lines {
        if let Some(account) = line
            .account
            .as_ref()
            .filter(|account| !accounts.contains(&json(*account)))
        {
            findings.push(format!(
                "{at}: a cost line of the session {} names the account {}, which the accounts do not list",
                line.session,
                json(account)
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::spine::{Project, ProjectFields};
    use hive_core::time::Timestamp;

    use super::*;
    use crate::mock_api::seed;

    /// The seed log of the mock, as the format reads it.
    fn seed_log() -> GoldenLog {
        GoldenLog::of_texts(&seed::events_text(), &seed::views_text())
            .unwrap_or_else(|why| panic!("the seed log reads: {why}"))
    }

    /// The check with no check of the fixtures, which a lane of its own builds.
    fn checked(log: &GoldenLog) -> Vec<Finding> {
        check_with(log, &|_, _| Vec::new())
    }

    /// The position of the first text that holds `part`, from 1.
    fn position(log: &GoldenLog, part: &str) -> usize {
        log.texts
            .iter()
            .position(|text| text.contains(part))
            .unwrap_or_else(|| panic!("the seed log holds a text with {part}"))
            + 1
    }

    #[test]
    fn the_seed_log_passes_the_check_of_the_kit() {
        assert_eq!(checked(&seed_log()), Vec::<Finding>::new());
    }

    #[test]
    fn the_check_of_the_fixtures_is_asked_of_both_files() {
        let asked = std::cell::RefCell::new(Vec::new());
        let findings = check_with(&seed_log(), &|file, bytes| {
            asked.borrow_mut().push((file.to_owned(), bytes.len()));
            vec![format!("{} found", file.display())]
        });
        let log = seed_log();
        assert_eq!(
            asked.into_inner(),
            [
                (Path::new(EVENTS).to_owned(), events_text(&log).len()),
                (Path::new(VIEWS).to_owned(), views_text(&log).len())
            ]
        );
        assert_eq!(findings, ["events.jsonl found", "views.json found"]);
    }

    #[test]
    fn a_log_without_an_unknown_kind_is_named() {
        let mut log = seed_log();
        let first = log.texts[0].clone();
        for text in &mut log.texts {
            if text.contains(r#""kind":"later."#) {
                text.clone_from(&first);
            }
        }
        let findings = checked(&log);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0].contains("no event of a kind that no build knows"),
            "{findings:#?}"
        );
    }

    #[test]
    fn a_log_without_an_unknown_field_is_named() {
        let mut log = seed_log();
        let region = position(&log, r#","region":"south""#);
        log.texts[region - 1] = log.texts[region - 1].replace(r#","region":"south""#, "");
        let findings = checked(&log);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0].contains("no event with a field of its envelope"),
            "{findings:#?}"
        );
    }

    #[test]
    fn a_text_that_does_not_read_or_that_event_new_refuses_is_named() {
        let mut log = seed_log();
        let start = position(&log, r#""kind":"session.started""#);
        log.texts[start - 1] = log.texts[start - 1]
            .replace(r#""harness_id":null"#, r#""harness_id":"not-the-session""#);
        let run = position(&log, r#""kind":"run.started""#);
        log.texts[run - 1] = log.texts[run - 1].replace(r#""trigger":"#, r#""trigger_of":"#);
        let findings = checked(&log);
        assert_eq!(findings.len(), 2, "{findings:#?}");
        assert!(
            findings
                .iter()
                .any(|finding| finding.starts_with(&format!("position {start}:"))
                    && finding.contains("does not pass Event::new")),
            "a start whose session is not the one derived from its harness_id reads, and Event::new refuses it: {findings:#?}"
        );
        assert!(
            findings
                .iter()
                .any(|finding| finding.starts_with(&format!("position {run}:"))
                    && finding.contains("does not read in full")),
            "a run.started whose data does not read stays unread for its data: {findings:#?}"
        );
    }

    /// The text at `like`, made an event of a kind that no build knows, at `minute` after the start
    /// of the seed log, under an id of its own.
    fn later_like(log: &GoldenLog, like: usize, minute: i64) -> String {
        let mut value: serde_json::Value = serde_json::from_str(&log.texts[like - 1])
            .unwrap_or_else(|why| panic!("the text at {like} is JSON: {why}"));
        let base = log.views.checkpoints[0].at.unix_millis();
        let at = Timestamp::from_unix_millis(base + minute * 60_000).expect("a time of the test");
        value["id"] = format!("019af463-8f9b-7abc-8203-0405060708{minute:02}").into();
        value["at"] = at.to_string().into();
        value["kind"] = "later.thing".into();
        value["data"] = serde_json::json!({});
        serde_json::to_string(&value).expect("a value of JSON is written")
    }

    #[test]
    fn an_event_of_a_run_before_its_start_needs_a_checkpoint_between() {
        let mut log = seed_log();
        let trailer = log.views.checkpoints[2]
            .views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == "trailer-2")
            .map(|view| view.run.id)
            .expect("the seed log has the run trailer-2");
        let begins = position(&log, r#""name":"trailer-2""#);
        let like = position(&log, &format!(r#""run":"{trailer}","#));
        let early = begins - 3;
        log.texts[early - 1] = later_like(&log, like, 20);
        assert_eq!(
            checked(&log),
            Vec::<Finding>::new(),
            "the checkpoint after {} lies between position {early} and the start at {begins}",
            log.views.checkpoints[1].after
        );
        log.views.checkpoints.remove(1);
        let findings = checked(&log);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0].starts_with(&format!("position {early}:"))
                && findings[0].contains(&format!("start of that run at position {begins}")),
            "{findings:#?}"
        );
    }

    /// A scenario of a test with one session of Claude Code that the person started, and no run:
    /// the reviewer's scenario of the finding that the kit wrote nothing around such a session.
    const BY_HAND: &str = "scenario: 1\nname: a session by hand\nclock: simulated\nseed: 3\nstart: 2030-01-07T08:00:00Z\nworld:\n  projects:\n    - name: shop\nsessions:\n  - id: one\n    harness: claude-code\n    surfaces: [hook_command]\n    plays:\n      - prompt: Begin.\n      - stop\n";

    /// The run and the root agent that Hive writes around the session of [`BY_HAND`], as the
    /// file states them.
    const AROUND: &str = "hive:\n  - when: \"+0s\"\n    kind: run.started\n    session: one\n    data: { project: \"${project:shop}\", name: session-one, trigger: person, shape: { kind: one_agent }, owner: \"${person}\" }\n  - when: \"+0s\"\n    kind: agent.started\n    session: one\n    data: { name: coordinator, hosting: own_session }\n";

    /// The number of runs at the last checkpoint of a log.
    fn runs_at_the_end(log: &GoldenLog) -> usize {
        log.views
            .checkpoints
            .last()
            .map_or(0, |checkpoint| checkpoint.views.runs.len())
    }

    /// The log of a scenario of a test, as the bench plays it.
    fn played(text: &str) -> GoldenLog {
        let scenario = crate::scenario::read::read(Path::new("test.yaml"), text)
            .unwrap_or_else(|why| panic!("{why}"));
        let plan = crate::scenario::expand::expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
        crate::runner::bench::play(&plan)
            .unwrap_or_else(|why| panic!("the scenario plays on the bench: {why}"))
    }

    #[test]
    fn a_session_that_the_person_started_lies_in_a_run_that_the_log_starts() {
        // A file that states nothing under hive: gives the start of the session and nothing
        // around it, where the daemon writes its run and its root agent and serves one run.
        let bare = played(BY_HAND);
        let findings = checked(&bare);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0].contains("which no run.started of the log starts"),
            "{findings:#?}"
        );
        assert_eq!(runs_at_the_end(&bare), 0);
        let around = played(&format!("{BY_HAND}{AROUND}"));
        assert_eq!(
            checked(&around),
            Vec::<Finding>::new(),
            "a file that states the run and its root agent under hive: keeps the rule"
        );
        assert_eq!(
            runs_at_the_end(&around),
            1,
            "the log of such a file serves the run that the daemon serves"
        );
    }

    /// The project `name` of a checkpoint's tree, moved under `parent`, with the path that the move
    /// gives it.
    fn moved(checkpoint: &mut Checkpoint, name: &str, parent: &str) {
        let id_of = |name: &str| {
            checkpoint
                .views
                .projects
                .iter()
                .find(|view| view.project.name.as_str() == name)
                .map(|view| view.project.id)
                .unwrap_or_else(|| panic!("the seed log has the project {name}"))
        };
        let (child, parent_id) = (id_of(name), id_of(parent));
        let mut projects = checkpoint.views.projects.clone();
        for view in &mut projects {
            if view.project.id == child {
                view.project = Project::new(ProjectFields {
                    parent: Some(parent_id),
                    ..view.project.clone().into_fields()
                })
                .expect("a project of the test");
                view.path = format!("{parent}/{name}");
            }
        }
        projects.sort_by_key(|view| view.project.id != parent_id);
        checkpoint.views.projects = projects;
    }

    #[test]
    fn a_moved_project_without_a_checkpoint_is_named() {
        let mut log = seed_log();
        let last = log.views.checkpoints.len() - 1;
        moved(&mut log.views.checkpoints[last], "clips", "books");
        let findings = checked(&log);
        assert_eq!(findings.len(), 1, "{findings:#?}");
        assert!(
            findings[0].contains("the project books/clips")
                && findings[0].contains("at media/clips and at books/clips")
                && findings[0].contains(&format!(
                    "after 17 and after {}",
                    log.views.checkpoints[last].after
                )),
            "{findings:#?}"
        );
        let mut log = seed_log();
        let mut before = log.views.checkpoints[last].clone();
        // The checkpoint before the move reflects the last event of a run of clips.
        let of_clips: Vec<String> = before
            .views
            .runs
            .iter()
            .filter(|view| view.project_path == "media/clips")
            .map(|view| format!(r#""run":"{}""#, view.run.id))
            .collect();
        let back = log
            .texts
            .iter()
            .rposition(|text| of_clips.iter().any(|run| text.contains(run.as_str())))
            .expect("the seed log holds an event of a run of clips")
            + 1;
        before.after = u32::try_from(back).expect("a short log");
        before.at = log.views.checkpoints[1].at;
        moved(&mut log.views.checkpoints[last], "clips", "books");
        log.views.checkpoints.insert(last, before);
        assert_eq!(
            checked(&log),
            Vec::<Finding>::new(),
            "no event of the project lies between the checkpoint after {back}, before the move, and the last"
        );
        let mut log = seed_log();
        moved(&mut log.views.checkpoints[last], "books", "media");
        assert_eq!(
            checked(&log),
            Vec::<Finding>::new(),
            "no run of books has an event between the two trees"
        );
    }

    /// A sum with one unpriced request more.
    fn more(sum: CostSum) -> CostSum {
        let one = Count::new(1).expect("a count");
        CostSum {
            unpriced: sum.unpriced.checked_add(one).expect("a count"),
            ..sum
        }
    }

    /// A change of the views of one checkpoint.
    type Change = fn(&mut Checkpoint);

    #[test]
    fn the_sums_of_a_view_are_the_sums_of_its_cost_lines() {
        let cases: [(&str, Change); 5] = [
            ("the run ep-7", |checkpoint| {
                let run = &mut checkpoint.views.runs[0];
                run.cost = more(run.cost);
            }),
            ("the agent coordinator", |checkpoint| {
                let agent = &mut checkpoint.views.agents[0];
                let one = Count::new(1).expect("a count");
                agent.requests = agent.requests.checked_add(one).expect("a count");
            }),
            ("the agent editor-1", |checkpoint| {
                checkpoint.views.agents[1].tokens = TokenCounts::ZERO;
            }),
            ("the session", |checkpoint| {
                let session = &mut checkpoint.views.sessions[0];
                session.cost = more(session.cost);
            }),
            ("the account", |checkpoint| {
                let account = &mut checkpoint.views.accounts[0];
                account.today = more(account.today);
            }),
        ];
        for (what, change) in cases {
            let mut log = seed_log();
            change(&mut log.views.checkpoints[1]);
            let findings = checked(&log);
            assert_eq!(findings.len(), 1, "{what}: {findings:#?}");
            assert!(
                findings[0].starts_with("the checkpoint after 17: ") && findings[0].contains(what),
                "{what}: {findings:#?}"
            );
        }
    }
}
