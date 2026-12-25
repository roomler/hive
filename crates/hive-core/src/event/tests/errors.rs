//! Every variant of an error is returned for a generated draw: each variant of [`EventError`],
//! [`SpineError`], [`NeedsError`], [`TaskError`], [`PlanError`] and [`FindingError`] is what some
//! check returns for at least one value that a generator of [`crate::strategy`] made. The test
//! holds each variant, and not each rule: where several rules return one variant, a rule that is
//! gone leaves this test green while another still returns it, so each rule is held by its own
//! test beside the check that keeps it. A variant that no draw reaches means one of two things: a
//! generator no longer draws a value that breaks its rule, or the rule that returned it is gone.
//!
//! The draws come from the generators that break rules on purpose: the `any_..._fields`, the texts
//! of events changed in one place of their data, the events of the kinds that only Hive writes
//! from any source, the texts that a reader keeps unread, and collections of records made here for
//! the checks that hold several records together. A value type that refuses a number of its own,
//! such as an attempt of 1, is drawn from a range of numbers, since a reader that refuses such a
//! number says only that the data does not read. The variants of an error are read from the source
//! of its enum, so that a variant added there is held here without a word added to this file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use serde_json::Value;

use crate::event::model_request::{Attempt, Status};
use crate::event::{ErrorSort, EventError, ReadEvent, Version};
use crate::finding::{FindingError, ProposalDecision, ProposedChange};
use crate::needs::{Answer, NeedsError, NeedsYouItem, NeedsYouItemFields, RaisedItem};
use crate::placement::Placement;
use crate::plan::{PlanDecision, PlanError, ProposedPlan};
use crate::spine::{
    Agent, Generation, Project, Run, Session, SessionEnd, SpineError, check_agents,
    check_generations, check_projects, check_runs,
};
use crate::strategy::{
    ONLY_HIVE, any_agent_fields, any_answer_fields, any_check_fields, any_event_fields,
    any_finding, any_placement_fields, any_plan_decision_fields, any_project_fields,
    any_proposal_decision_fields, any_proposed_change_fields, any_proposed_plan_fields,
    any_raised_item_fields, any_run_fields, any_session_fields, any_task_fields, changed_text,
    checker, config, data, event_of, every, finder, generators, id, runner_of, shape, source,
    timestamp, unread_text,
};
use crate::task::{Check, Task, TaskError};

/// The enums of errors that this test holds, each by the file that declares it.
const ERRORS: [(&str, &str); 6] = [
    ("EventError", "event/mod.rs"),
    ("SpineError", "spine/mod.rs"),
    ("NeedsError", "needs/mod.rs"),
    ("TaskError", "task/mod.rs"),
    ("PlanError", "plan/mod.rs"),
    ("FindingError", "finding/mod.rs"),
];

/// The variants that no value of this build can reach, each with the reason. A variant named here
/// and reached by a draw fails, as a variant reached by none and not named here does.
const UNREACHABLE: &[(&str, &str, &str)] = &[(
    "EventError",
    "NoUpcast",
    "every kind whose latest version is later than its first, agent.finished, analysis.finding_recorded, analysis.proposal_made, budget.refused, model_request.completed, placement.decided, rule.decided, secret.denied, task.created and turn.ended, reads each older version through its upcast, and no version is older than the first. Only a kind raised to a new version without an upcast reaches it, and the golden file of its version before then fails",
)];

/// The variants of an enum in the order of its declaration, read from the source of the crate:
/// every line at the indent of a variant that starts with a capital, in the body of `pub enum`.
fn declared(name: &str, file: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    let head = format!("pub enum {name} {{");
    let body = text
        .split_once(&head)
        .unwrap_or_else(|| panic!("{file} declares {name}"))
        .1;
    let body = body.split("\n}").next().unwrap();
    body.lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| line.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|line| {
            line.chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect()
        })
        .collect()
}

/// The name of the variant of a value of an enum, as its `Debug` writes it first.
fn variant(value: &impl core::fmt::Debug) -> String {
    format!("{value:?}")
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

/// The variants reached so far, by the enum of each, and the sort of each error of an event.
#[derive(Default)]
struct Reached {
    variants: BTreeMap<&'static str, BTreeSet<String>>,
    sorts: BTreeMap<String, ErrorSort>,
}

impl Reached {
    fn add(&mut self, error: &'static str, value: &impl core::fmt::Debug) {
        self.variants
            .entry(error)
            .or_default()
            .insert(variant(value));
    }

    /// An error of an event, and the error of a record that it carries.
    fn event(&mut self, error: &EventError) {
        self.add("EventError", error);
        self.sorts.insert(variant(error), error.sort());
        match error {
            EventError::Spine(inner) => self.spine(inner),
            EventError::Needs(inner) => self.needs(inner),
            EventError::Task(inner) => self.task(inner),
            EventError::Plan(inner) => self.plan(inner),
            EventError::Finding(inner) => self.finding(inner),
            _ => {}
        }
    }

    fn spine(&mut self, error: &SpineError) {
        self.add("SpineError", error);
    }

    fn needs(&mut self, error: &NeedsError) {
        self.add("NeedsError", error);
    }

    fn task(&mut self, error: &TaskError) {
        self.add("TaskError", error);
    }

    fn plan(&mut self, error: &PlanError) {
        self.add("PlanError", error);
    }

    fn finding(&mut self, error: &FindingError) {
        self.add("FindingError", error);
    }
}

/// How many values are drawn of each generator.
const DRAWS: usize = 512;

/// The values that a generator makes, from a runner of its own seeded by a name.
fn draws<T: core::fmt::Debug>(name: &str, strategy: impl Strategy<Value = T>) -> Vec<T> {
    some(name, DRAWS, strategy)
}

/// A number of the values that a generator makes, from a runner of its own seeded by a name.
fn some<T: core::fmt::Debug>(
    name: &str,
    count: usize,
    strategy: impl Strategy<Value = T>,
) -> Vec<T> {
    let mut runner = runner_of(name);
    (0..count)
        .map(|_| strategy.new_tree(&mut runner).unwrap().current())
        .collect()
}

/// A text of an event that keeps every rule, changed in one part of its envelope so that the
/// reader refuses it: a kind that is no stored name, a version of 0, a version that is no number or
/// none, the data or the kind left out, an actor of no form, a name written twice, or the run left
/// out above an agent.
fn broken_text() -> impl Strategy<Value = String> {
    (event_of(data()), 0..8_usize).prop_map(|(event, change)| {
        let mut value = serde_json::to_value(&event).unwrap();
        let fields = value.as_object_mut().unwrap();
        match change {
            0 => drop(fields.insert("kind".to_owned(), Value::from("Later.Kind"))),
            1 => drop(fields.insert("version".to_owned(), Value::from(0))),
            2 => drop(fields.insert("version".to_owned(), Value::from("1"))),
            3 => drop(fields.remove("data")),
            4 => drop(fields.remove("kind")),
            5 => drop(fields.insert("actor".to_owned(), Value::from(7))),
            6 => drop(fields.insert("run".to_owned(), Value::Null)),
            _ => {
                let text = value.to_string();
                return format!("{{\"node\":null,{}", &text[1..]);
            }
        }
        value.to_string()
    })
}

/// How many changed texts are drawn of each kind.
const CHANGED: usize = 128;

/// How many events are drawn from any source, of each kind that only Hive writes.
const SOURCES: usize = 32;

/// How many texts are drawn that a reader keeps unread, of each generator.
const TEXTS: usize = 128;

/// The error of a text: the one that keeps it unread, or else the one for which the event that it
/// reads as cannot be made, by a rule that only a writer holds.
fn reach_text(reached: &mut Reached, text: &str) {
    match text.parse::<ReadEvent>() {
        Ok(ReadEvent::Unread(unread)) => reached.event(unread.error()),
        Ok(ReadEvent::Read(event)) => {
            if let Err(error) = crate::event::Event::new(event.into_fields()) {
                reached.event(&error);
            }
        }
        Err(_) => {}
    }
}

/// The errors of events: of the fields of any event, which often break a rule of the envelope; of
/// the events of each kind that only Hive writes from any source; of the texts of each kind
/// changed in one place of the data, so that the rules of every kind are reached; and of the texts
/// that a reader keeps unread or refuses.
fn reach_events(reached: &mut Reached) {
    for fields in draws("any event", any_event_fields()) {
        if let Err(error) = crate::event::Event::new(fields) {
            reached.event(&error);
        }
    }
    // A generator draws the source `hive` alone for a kind that only Hive writes, so the events of
    // such a kind are drawn here from any source as well, which a kind that holds its source in its
    // own check refuses.
    for generator in generators() {
        if !ONLY_HIVE.contains(&generator.name) {
            continue;
        }
        let name = format!("{} from any source", generator.name);
        for (event, source) in some(&name, SOURCES, (event_of(generator.data), source())) {
            let mut fields = event.into_fields();
            fields.source = source;
            if let Err(error) = crate::event::Event::new(fields) {
                reached.event(&error);
            }
        }
    }
    for generator in generators() {
        let mut runner = runner_of(generator.name);
        let texts = changed_text(generator.data);
        for _ in 0..CHANGED {
            reach_text(reached, &texts.new_tree(&mut runner).unwrap().current());
        }
    }
    let texts = some("unread text", TEXTS, unread_text())
        .into_iter()
        .map(|(text, _)| text)
        .chain(some("broken text", TEXTS, broken_text()));
    for text in texts {
        reach_text(reached, &text);
    }
    for number in draws("version", 0..3_u32) {
        if let Err(error) = Version::try_from(number) {
            reached.event(&error);
        }
    }
    for number in draws("attempt", 0..4_u32) {
        if let Err(error) = Attempt::try_from(number) {
            reached.event(&error);
        }
    }
    for code in draws("status", 0..1000_u16) {
        if let Err(error) = Status::try_from(code) {
            reached.event(&error);
        }
    }
}

/// Picks each of `count` values from a small pool, so that two of them are often the same: the
/// place in the pool for each, drawn.
fn picks(count: usize) -> impl Strategy<Value = Vec<usize>> {
    vec(0..3_usize, count)
}

/// The errors of the records of the spine, each alone and then several together: runs, agents and
/// projects whose ids, parents and names come from small pools, so that they repeat, point at each
/// other in a circle or at one that is not among them; and the sessions of one agent.
fn reach_spine(reached: &mut Reached) {
    for ordinal in draws("generation", 0..3_u32) {
        if let Err(error) = Generation::try_from(ordinal) {
            reached.spine(&error);
        }
    }
    for fields in draws("run", any_run_fields()) {
        if let Err(error) = Run::new(fields) {
            reached.spine(&error);
        }
    }
    for fields in draws("agent", any_agent_fields()) {
        if let Err(error) = Agent::new(fields) {
            reached.spine(&error);
        }
    }
    for fields in draws("project", any_project_fields()) {
        if let Err(error) = Project::new(fields) {
            reached.spine(&error);
        }
    }
    for fields in draws("session", any_session_fields()) {
        if let Err(error) = Session::new(fields) {
            reached.spine(&error);
        }
    }
    for fields in draws("placement", any_placement_fields()) {
        if let Err(error) = Placement::new(fields) {
            reached.spine(&error);
        }
    }
    let runs = (vec(any_run_fields(), 1..5), picks(4), picks(4), picks(4));
    for (all, ids, parents, names) in draws("runs", runs) {
        let pool: Vec<_> = all.iter().map(|run| (run.id, run.name.clone())).collect();
        let runs: Vec<Run> = all
            .into_iter()
            .enumerate()
            .filter_map(|(at, mut run)| {
                run.id = pool[ids[at] % pool.len()].0;
                run.parent = run.parent.map(|_| pool[parents[at] % pool.len()].0);
                run.name = pool[names[at] % pool.len()].1.clone();
                Run::new(run).ok()
            })
            .collect();
        if let Err(error) = check_runs(&runs) {
            reached.spine(&error);
        }
    }
    let agents = (
        vec(any_agent_fields(), 1..5),
        (picks(4), picks(4), picks(4), picks(4)),
        proptest::option::of(shape()),
    );
    for (all, (ids, parents, names, runs), shape) in draws("agents", agents) {
        let pool: Vec<_> = all
            .iter()
            .map(|agent| (agent.id, agent.name.clone(), agent.run))
            .collect();
        let run = pool[0].2;
        let agents: Vec<Agent> = all
            .into_iter()
            .enumerate()
            .filter_map(|(at, mut agent)| {
                agent.id = pool[ids[at] % pool.len()].0;
                agent.parent = agent.parent.map(|_| pool[parents[at] % pool.len()].0);
                agent.name = pool[names[at] % pool.len()].1.clone();
                agent.run = if runs[at] == 0 { pool[at].2 } else { run };
                Agent::new(agent).ok()
            })
            .collect();
        if let Err(error) = check_agents(run, shape.as_ref(), &agents) {
            reached.spine(&error);
        }
    }
    let projects = (
        vec(any_project_fields(), 1..5),
        picks(4),
        picks(4),
        picks(4),
    );
    for (all, ids, parents, names) in draws("projects", projects) {
        let pool: Vec<_> = all.iter().map(|p| (p.id, p.name.clone())).collect();
        let projects: Vec<Project> = all
            .into_iter()
            .enumerate()
            .filter_map(|(at, mut project)| {
                project.id = pool[ids[at] % pool.len()].0;
                project.parent = project.parent.map(|_| pool[parents[at] % pool.len()].0);
                project.name = pool[names[at] % pool.len()].1.clone();
                Project::new(project).ok()
            })
            .collect();
        if let Err(error) = check_projects(&projects) {
            reached.spine(&error);
        }
    }
    // Half of the sets are the generations of one agent, 1, 2, 3 in turn, each but the last ended,
    // so that the rules after the count are reached as well.
    let sessions = (
        vec(any_session_fields(), 1..5),
        (picks(4), picks(4)),
        vec(session_end(), 4),
        any::<bool>(),
    );
    for (all, (ids, agents), ends, fit) in draws("sessions", sessions) {
        let pool: Vec<_> = all.iter().map(|s| (s.id, s.agent)).collect();
        let (agent, last) = (pool[0].1, all.len() - 1);
        let sessions: Vec<Session> = all
            .into_iter()
            .enumerate()
            .filter_map(|(at, mut session)| {
                if fit {
                    session.agent = agent;
                    session.generation = Generation::new(at as u32 + 1).unwrap();
                    if at < last && session.end.is_none() {
                        session.end = Some(ends[at].clone());
                    }
                } else {
                    session.id = pool[ids[at] % pool.len()].0;
                    session.agent = if agents[at] == 0 { pool[at].1 } else { agent };
                }
                Session::new(session).ok()
            })
            .collect();
        if let Err(error) = check_generations(agent, &sessions) {
            reached.spine(&error);
        }
    }
}

/// Any end of a session.
fn session_end() -> impl Strategy<Value = SessionEnd> {
    (timestamp(), every()).prop_map(|(at, cause)| SessionEnd { at, cause })
}

/// The errors of needs-you items and answers: each alone, an answer against the item it answers,
/// and the record of an item with an agent and with or without a run.
fn reach_needs(reached: &mut Reached) {
    let items = draws("raised item", any_raised_item_fields());
    let answers = draws("answer", any_answer_fields());
    let mut raised = Vec::new();
    for fields in items {
        match RaisedItem::new(fields) {
            Ok(item) => raised.push(item),
            Err(error) => reached.needs(&error),
        }
    }
    let mut given = Vec::new();
    for fields in answers {
        match Answer::new(fields) {
            Ok(answer) => given.push(answer),
            Err(error) => reached.needs(&error),
        }
    }
    for (item, answer) in raised.iter().zip(&given) {
        if let Err(error) = item.fits(answer) {
            reached.needs(&error);
        }
    }
    let records = (
        proptest::option::of(id(crate::id::RunId::new)),
        proptest::option::of(id(crate::id::AgentId::new)),
    );
    for ((run, agent), item) in draws("needs-you item", records).into_iter().zip(raised) {
        let record = NeedsYouItemFields {
            run,
            agent,
            raised: item,
            answer: None,
        };
        if let Err(error) = NeedsYouItem::new(record) {
            reached.needs(&error);
        }
    }
}

/// The errors of tasks and checks: each alone, a check against the checker that an item names and
/// the owner of its task, and a status against the task.
fn reach_tasks(reached: &mut Reached) {
    let mut tasks = Vec::new();
    for fields in draws("task", any_task_fields()) {
        match Task::new(fields) {
            Ok(task) => tasks.push(task),
            Err(error) => reached.task(&error),
        }
    }
    let mut checks = Vec::new();
    for fields in draws("check", any_check_fields()) {
        match Check::new(fields) {
            Ok(check) => checks.push(check),
            Err(error) => reached.task(&error),
        }
    }
    let owners = (checker(), proptest::option::of(id(crate::id::AgentId::new)));
    let drawn = draws("checker", owners);
    for ((checker, owner), check) in drawn.iter().zip(&checks) {
        let by = match check.by {
            Some(crate::actor::Actor::Agent { agent }) => Some(agent),
            _ => None,
        };
        for owner in [*owner, by] {
            if let Err(error) = checker.admits(owner, check) {
                reached.task(&error);
            }
        }
    }
    let statuses = (every(), proptest::option::of(id(crate::id::AgentId::new)));
    for ((status, owner), task) in draws("status", statuses).into_iter().zip(&tasks) {
        if let Err(error) = task.admits_status(status, owner) {
            reached.task(&error);
        }
    }
}

/// The errors of plans and of the decisions on them: each alone, and a decision against the plan
/// it decides.
fn reach_plans(reached: &mut Reached) {
    let mut plans = Vec::new();
    for fields in draws("plan", any_proposed_plan_fields()) {
        match ProposedPlan::new(fields) {
            Ok(plan) => plans.push(plan),
            Err(error) => reached.plan(&error),
        }
    }
    let mut decisions = Vec::new();
    for fields in draws("plan decision", any_plan_decision_fields()) {
        match PlanDecision::new(fields) {
            Ok(decision) => decisions.push(decision),
            Err(error) => reached.plan(&error),
        }
    }
    for (plan, decision) in plans.iter().zip(&decisions) {
        if let Err(error) = plan.admits(decision) {
            reached.plan(&error);
        }
    }
}

/// The errors of findings, of proposals and of the decisions on them.
fn reach_findings(reached: &mut Reached) {
    for (found, by) in draws("finding", (any_finding(), finder())) {
        // The finding sits in its first run, so a finding about that one run breaks the rule.
        if let Err(error) = found.rules(found.runs.first().copied(), by) {
            reached.finding(&error);
        }
        if let Err(error) = found.evidence() {
            reached.finding(&error);
        }
    }
    for (fields, by) in draws("proposal", (any_proposed_change_fields(), finder())) {
        if let Err(error) = fields.made_by(by) {
            reached.finding(&error);
        }
        if let Err(error) = ProposedChange::new(fields) {
            reached.finding(&error);
        }
    }
    for fields in draws("proposal decision", any_proposal_decision_fields()) {
        if let Err(error) = ProposalDecision::new(fields) {
            reached.finding(&error);
        }
    }
}

/// Every variant of every error of [`ERRORS`] is returned for at least one generated draw, but for
/// those that [`UNREACHABLE`] names, each with its reason, which no draw may reach. The check names
/// every variant that breaks the rule, with the file of its enum and the next step.
#[test]
fn every_variant_of_every_error_is_returned_for_a_generated_draw() {
    assert!(config().failure_persistence.is_none());
    let mut reached = Reached::default();
    reach_events(&mut reached);
    reach_spine(&mut reached);
    reach_needs(&mut reached);
    reach_tasks(&mut reached);
    reach_plans(&mut reached);
    reach_findings(&mut reached);
    let mut breaches = Vec::new();
    for (error, file) in ERRORS {
        let variants = declared(error, file);
        assert!(!variants.is_empty(), "{file} declares variants of {error}");
        let got = reached.variants.remove(error).unwrap_or_default();
        for name in &variants {
            let excused = UNREACHABLE
                .iter()
                .any(|(enum_, variant, _)| *enum_ == error && variant == name);
            match (got.contains(name), excused) {
                (false, false) => breaches.push(format!(
                    "{error}::{name} (crates/hive-core/src/{file}) is returned for no generated draw. Either a generator of crate::strategy no longer draws a value that breaks its rule, or the rule that returned it is gone. Where the rule is there, make a generator break it now and then, as the any_..._fields do, and reach it in crates/hive-core/src/event/tests/errors.rs; where the rule is gone, take the variant out or give it back its rule; where no value of this build can reach it, name it in UNREACHABLE there with the reason"
                )),
                (true, true) => breaches.push(format!(
                    "{error}::{name} is named in UNREACHABLE in crates/hive-core/src/event/tests/errors.rs, and a generated draw reaches it: take it off the list"
                )),
                _ => {}
            }
        }
        for name in got.difference(&variants.iter().cloned().collect()) {
            breaches.push(format!(
                "{error}::{name} is reached and not read from crates/hive-core/src/{file}: the scan of the enum misses it"
            ));
        }
    }
    for (error, name, _) in UNREACHABLE {
        let known = ERRORS
            .iter()
            .find(|(enum_, _)| enum_ == error)
            .is_some_and(|(_, file)| declared(error, file).iter().any(|v| v == name));
        if !known {
            breaches.push(format!(
                "{error}::{name} is named in UNREACHABLE in crates/hive-core/src/event/tests/errors.rs and is no variant of an error held here: take it off the list"
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The errors of form are the ones listed here, and every other error is a rule across fields with
/// a reason of its own. An error that moves to the other sort is a change of what the exported
/// schema states, so it is made here as well.
#[test]
fn an_error_of_an_event_is_one_of_form_or_a_rule_across_fields_with_its_reason() {
    let mut reached = Reached::default();
    reach_events(&mut reached);
    // No draw reaches it, as UNREACHABLE says.
    reached.event(&EventError::NoUpcast("a.kind"));
    let (_, file) = ERRORS[0];
    let variants = declared("EventError", file);
    let sort_of = |name: &String| {
        *reached
            .sorts
            .get(name)
            .unwrap_or_else(|| panic!("{name} is returned for a generated draw"))
    };
    let form: Vec<&String> = variants
        .iter()
        .filter(|name| sort_of(name) == ErrorSort::Form)
        .collect();
    assert_eq!(
        form,
        [
            "KindName",
            "VersionZero",
            "NoUpcast",
            "Data",
            "Envelope",
            "UnknownKind",
            "NotVersion",
            "LaterVersion",
            "NoParts",
            "Attempt",
            "Status",
            "Scope",
        ]
    );
    let mut reasons = BTreeMap::new();
    for name in &variants {
        if let ErrorSort::Across(reason) = sort_of(name) {
            assert!(
                reason.len() > 40,
                "{name} has a reason in words: {reason:?}"
            );
            let before = reasons.insert(reason, name);
            assert_eq!(before, None, "the reason of {name} is its own");
        }
    }
}
