//! `hive router report`: what the rules would have chosen for the sessions that Hive observed, and
//! what that would have cost (`docs/concepts/router.md`, "Three levels of control").
//!
//! ```text
//! hive router report [--by rule|role|project|session] [--project <id>,...] [--run <id>] [--json]
//! ```
//!
//! It reads every page of `router.sessions` from the daemon, and the project tree of
//! `projects.list` to name the projects and to find a rule off a run's line of the tree, groups
//! the sessions ([`report::group`]) and prints the rows in 80 columns with the caveat under them
//! ([`report::render`]). With `--json` it prints each item of the route as the daemon gave it,
//! its text unchanged but for the ends of lines, one to a line, in the order of the list, so that
//! a field or a kind that a later revision adds stands in it; it reads no tree. It reads no store
//! and no file of the home but `api.json`, through the client.
//!
//! The daemon serves the route once the router runs in it. Until then it answers `501 not_built`,
//! and the command says that the daemon does not serve the router yet. A daemon that serves the
//! router and not the list of the projects is said not to serve the projects. A daemon that starts is
//! waited for, and the command says how far it is where the wait ends first ([`look::started`]).

pub mod report;
pub mod view;

use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use hive_api::contract::cursor::PageToken;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::Paging;
use hive_api::contract::router::RouterSessionView;
use hive_api::contract::views::{Page, ProjectView};
use hive_core::id::{ProjectId, RunId};
use serde_json::value::RawValue;

use super::client::{Client, NotTheDaemon};
use super::look;

/// What the command prints with the sentence of words that it does not know.
pub const USAGE: &str = "usage: hive router report [--by rule|role|project|session] \
                         [--project <id>,...] [--run <id>] [--json]\n";

/// The most that the command waits for each step of a request.
pub const WAIT: Duration = Duration::from_secs(10);

/// What the rows of a report are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    /// The rule that gave the tier, with its project, or the default.
    #[default]
    Rule,
    /// The role of the agent.
    Role,
    /// The project of the run.
    Project,
    /// One row a session.
    Session,
}

/// The words of `hive router report`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    /// What the rows are.
    pub by: By,
    /// The projects, each with its subtree, in the order given.
    pub projects: Vec<ProjectId>,
    /// One run.
    pub run: Option<RunId>,
    /// Each item as JSON, one to a line, instead of the rows.
    pub json: bool,
}

/// The words after `hive router report`, or the sentence that says which one it does not take.
/// Each flag stands at most once, and `--json` takes no `--by`, since it prints no rows.
pub fn words(after: &[&str]) -> Result<Words, String> {
    let mut words = Words::default();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut rest = after.iter();
    while let Some(&flag) = rest.next() {
        if !matches!(flag, "--by" | "--project" | "--run" | "--json") {
            return Err(format!("{flag:?} is no word of the command."));
        }
        if !seen.insert(flag) {
            return Err(format!("{flag} stands twice."));
        }
        if flag == "--json" {
            words.json = true;
            continue;
        }
        let value = *rest
            .next()
            .ok_or_else(|| format!("{flag} wants a value after it."))?;
        match flag {
            "--by" => {
                words.by = match value {
                    "rule" => By::Rule,
                    "role" => By::Role,
                    "project" => By::Project,
                    "session" => By::Session,
                    _ => {
                        return Err(format!(
                            "--by takes rule, role, project or session, and not {value:?}."
                        ));
                    }
                };
            }
            "--project" => {
                for item in value.split(',') {
                    let project: ProjectId = item
                        .parse()
                        .map_err(|_| format!("{item:?} is no id of a project."))?;
                    if words.projects.contains(&project) {
                        return Err(format!("{item} stands twice in --project."));
                    }
                    words.projects.push(project);
                }
            }
            _ => {
                words.run = Some(
                    value
                        .parse()
                        .map_err(|_| format!("{value:?} is no id of a run."))?,
                );
            }
        }
    }
    if words.json && seen.contains("--by") {
        return Err(
            "--json prints each session as the daemon gives it, and takes no --by.".to_owned(),
        );
    }
    Ok(words)
}

/// Runs `hive router report`. It ends with the code 2 and the usage on words it does not take,
/// and with the code 1 and a sentence on standard error where there is no daemon, where
/// `api.json` of the home is not the user's own, where the server at its port is not
/// the daemon of the home ([`NotTheDaemon`]), where the daemon does not serve the router yet or
/// refuses, as `hive tree` does.
pub fn run(
    home: &Path,
    after: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let words = match words(after) {
        Ok(words) => words,
        Err(why) => {
            let _ = writeln!(errors, "hive router report: {why}");
            let _ = errors.write_all(USAGE.as_bytes());
            return ExitCode::from(2);
        }
    };
    let written = asked(home, &words).and_then(|(items, tree)| {
        let written = if words.json {
            print_json(&items, output)
        } else {
            let views = views_of(&items)?;
            report::render(&report::group(&views, words.by, &tree), &tree, output)
        };
        written.map_err(|error| format!("The report was not written: {error}."))
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            let _ = writeln!(errors, "hive router report: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Writes each item of the route as the daemon gave it, one to a line, its text unchanged but for
/// the ends of lines.
fn print_json(items: &[Box<RawValue>], output: &mut dyn Write) -> std::io::Result<()> {
    items
        .iter()
        .try_for_each(|item| writeln!(output, "{}", one_line(item.get())))
}

/// The text of a JSON value on one line: a JSON text holds an end of a line only as space between
/// its tokens, so it means the same without.
fn one_line(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\n' | '\r')).collect()
}

/// The items of `router.sessions` as this build reads them, or the sentence that says that the
/// list does not read.
fn views_of(items: &[Box<RawValue>]) -> Result<Vec<RouterSessionView>, String> {
    items
        .iter()
        .map(|item| serde_json::from_str(item.get()))
        .collect::<Result<_, _>>()
        .map_err(|_| "The list of the router does not read.".to_owned())
}

/// The items of `router.sessions` that the words ask for, every page, each as the daemon gave
/// it, and the project tree where the words ask for rows.
fn asked(home: &Path, words: &Words) -> Result<(Vec<Box<RawValue>>, report::Tree), String> {
    let client = look::started(home).map_err(|fault| fault.sentence())?;
    let mut narrowed = Vec::new();
    if !words.projects.is_empty() {
        let projects: Vec<String> = words.projects.iter().map(ToString::to_string).collect();
        narrowed.push(format!("project={}", projects.join(",")));
    }
    if let Some(run) = words.run {
        narrowed.push(format!("run={run}"));
    }
    let views = pages(&client, &narrowed, Paging::MOST)?;
    let tree = if words.json {
        report::Tree::default()
    } else {
        let page: Page<ProjectView> =
            serde_json::from_slice(&get(&client, "/v1/projects", "the projects")?)
                .map_err(|_| "The list of the projects does not read.".to_owned())?;
        report::Tree::of(&page.items)
    };
    Ok((views, tree))
}

/// Every item of `router.sessions`, each as the daemon gave it, page by page of at most `limit`
/// items, each page asked with the same parameters and the `next` of the page before. A page that
/// gives a `next` that came before ends the read with a sentence, since its list would never end.
fn pages(client: &Client, narrowed: &[String], limit: u32) -> Result<Vec<Box<RawValue>>, String> {
    let mut items = Vec::new();
    let mut next: Option<PageToken> = None;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    loop {
        let mut parameters = narrowed.to_vec();
        parameters.push(format!("limit={limit}"));
        if let Some(token) = &next {
            parameters.push(format!("next={}", escaped(token.as_str())));
        }
        let target = format!("/v1/router/sessions?{}", parameters.join("&"));
        let page: Page<Box<RawValue>> =
            serde_json::from_slice(&get(client, &target, "the router")?)
                .map_err(|_| "The list of the router does not read.".to_owned())?;
        items.extend(page.items);
        match page.next {
            None => return Ok(items),
            Some(token) if !seen.insert(token.as_str().to_owned()) => {
                return Err("The daemon gave a page of the list twice.".to_owned());
            }
            Some(token) => next = Some(token),
        }
    }
}

/// A text as a value of a query: each byte other than a letter, a digit, `-`, `.`, `_` and `~` as
/// `%` and its two hexadecimal digits.
fn escaped(text: &str) -> String {
    let mut escaped = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    escaped
}

/// The body of the answer of the daemon to `GET target`, or the sentence that says why there is
/// none. `what` names what the target serves, for the sentence of a daemon that does not serve it
/// yet.
fn get(client: &Client, target: &str, what: &str) -> Result<Vec<u8>, String> {
    let answered = client
        .ask("GET", target, b"", WAIT)
        .map_err(|error| match NotTheDaemon::of(&error) {
            Some(NotTheDaemon { port }) => format!(
                "The server at 127.0.0.1:{port} is not the daemon of this home: its answer does not carry the proof of api.json."
            ),
            None => format!("The daemon did not answer: {error}."),
        })?;
    if answered.status == 200 {
        return Ok(answered.body);
    }
    Err(match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if problem.error == ErrorCode::NotBuilt => {
            format!("The daemon does not serve {what} yet.")
        }
        Ok(problem) => format!(
            "The daemon refused with {}: {}",
            problem.error, problem.message
        ),
        Err(_) => format!("The daemon answered {}.", answered.status),
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::ApiFile;
    use hive_api::contract::resource::Resource;
    use hive_testkit::mock_api::{MockApi, Options, draw};
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::cli::code::Code;
    use crate::cli::look::fake::Fake;
    use crate::cli::look::starts;
    use crate::daemon::home::write_api_file;

    const P1: &str = "019af463-8f9b-7001-8203-040506070809";
    const P2: &str = "019af463-8f9b-7002-8203-040506070809";
    const RUN: &str = "019af463-8f9b-7003-8203-040506070809";

    fn read(after: &[&str]) -> Result<Words, String> {
        words(after)
    }

    #[test]
    fn words_read_each_flag() {
        assert_eq!(
            read(&[]),
            Ok(Words::default()),
            "a report by rule of every session"
        );
        let project = |text: &str| text.parse::<ProjectId>().expect("an id of the test");
        assert_eq!(
            read(&[
                "--by",
                "role",
                "--project",
                &format!("{P2},{P1}"),
                "--run",
                RUN
            ]),
            Ok(Words {
                by: By::Role,
                projects: vec![project(P2), project(P1)],
                run: Some(RUN.parse().expect("an id of the test")),
                json: false,
            })
        );
        for (word, by) in [
            ("rule", By::Rule),
            ("role", By::Role),
            ("project", By::Project),
            ("session", By::Session),
        ] {
            assert_eq!(read(&["--by", word]).map(|words| words.by), Ok(by));
        }
        assert_eq!(
            read(&["--json", "--run", RUN]).map(|words| words.json),
            Ok(true)
        );
    }

    #[test]
    fn words_refuse_a_flag_twice() {
        for (after, why) in [
            (&["--by", "rule", "--by", "role"][..], "--by stands twice."),
            (&["--json", "--json"], "--json stands twice."),
            (&["--run", RUN, "--run", RUN], "--run stands twice."),
            (
                &["--project", P1, "--project", P2],
                "--project stands twice.",
            ),
        ] {
            assert_eq!(read(after), Err(why.to_owned()), "{after:?}");
        }
    }

    #[test]
    fn words_refuse_what_they_do_not_take() {
        for (after, why) in [
            (&["report"][..], "\"report\" is no word of the command."),
            (&["--by"], "--by wants a value after it."),
            (
                &["--by", "tier"],
                "--by takes rule, role, project or session, and not \"tier\".",
            ),
            (&["--project", "media"], "\"media\" is no id of a project."),
            (&["--project", ""], "\"\" is no id of a project."),
            (
                &["--project", &format!("{P1},{P1}")],
                &format!("{P1} stands twice in --project."),
            ),
            (&["--run", "ep-7"], "\"ep-7\" is no id of a run."),
            (
                &["--json", "--by", "rule"],
                "--json prints each session as the daemon gives it, and takes no --by.",
            ),
        ] {
            assert_eq!(read(after), Err(why.to_owned()), "{after:?}");
        }
    }

    /// A command line run in `home`: its exit code, and what it wrote on its standard output and
    /// on its standard error.
    fn ran(home: &Path, after: &[&str]) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(home, after, &mut output, &mut errors);
        (
            code,
            String::from_utf8(output).expect("the report is text"),
            String::from_utf8(errors).expect("a sentence is text"),
        )
    }

    #[test]
    fn words_it_does_not_take_end_with_2_and_the_usage() {
        let home = Home::new("router").expect("a home of the test");
        assert_eq!(
            ran(home.folder(), &["--by", "tier"]),
            (
                ExitCode::from(2),
                String::new(),
                format!(
                    "hive router report: --by takes rule, role, project or session, and not \"tier\".\n{USAGE}"
                )
            )
        );
    }

    #[test]
    fn a_report_without_a_daemon_says_so_and_ends_with_1() {
        let home = Home::new("router").expect("a home of the test");
        let none = look::Fault::NoDaemon {
            home: home.folder().to_owned(),
        };
        assert_eq!(
            ran(home.folder(), &[]),
            (
                ExitCode::FAILURE,
                String::new(),
                format!("hive router report: {}\n", none.sentence())
            )
        );
    }

    /// The report waits for a daemon that starts before it asks for a page, and ends with 1 where the wait ends first.
    #[test]
    fn the_report_waits_for_a_daemon_that_starts() {
        let page = serde_json::json!({
            "cursor": "store.7", "at": "2030-01-07T10:00:00.000Z", "narrowed": null, "items": [], "next": null,
        });
        let list = format!("/v1/router/sessions?limit={}", Paging::MOST);
        let daemon = || {
            Fake::new()
                .with(&list, page.clone())
                .with("/v1/projects", page.clone())
        };
        let ran = starts::waits(daemon, &["router", "report"], Code::Failed);
        assert_eq!(
            (ran.code, ran.errors.as_str()),
            (ExitCode::SUCCESS, ""),
            "{ran:?}"
        );
        let asked = [
            "GET /v1/installation".to_owned(),
            format!("GET {list}"),
            "GET /v1/projects".to_owned(),
        ];
        assert_eq!(ran.asked, asked);
    }

    /// The mock server on the seed log, with the resources left out that the test names, and the
    /// `api.json` of its home written again by the daemon's own writer, which gives it the rights
    /// that a reader takes on every system.
    fn mock(home: &Home, without: Vec<Resource>) -> MockApi {
        let log: PathBuf = hive_testkit::mock_api::logs().join("seed");
        let api = MockApi::start(Options {
            without,
            ..Options::new(log, home.folder().to_owned(), draw())
        })
        .expect("the mock server starts on the seed log");
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port: api.address().port(),
                token: api.token().clone(),
                proof: api.proof().clone(),
            },
        )
        .expect("api.json is written");
        api
    }

    #[test]
    fn the_report_reads_every_page_of_the_list_of_the_mock() {
        let home = Home::new("router").expect("a home of the test");
        let _api = mock(&home, Vec::new());
        let client = Client::find(home.folder()).expect("the mock is the daemon of the home");
        let whole = views_of(&pages(&client, &[], Paging::MOST).expect("the list reads"))
            .expect("each item reads");
        assert!(
            whole.len() > 1,
            "the seed log holds more than one session: {whole:?}"
        );
        assert_eq!(
            views_of(&pages(&client, &[], 1).expect("the list reads page by page"))
                .expect("each item reads"),
            whole,
            "a page of one item at a time gives the list whole and in its order"
        );
        let (code, output, errors) = ran(home.folder(), &["--json"]);
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""));
        let read: Vec<RouterSessionView> = output
            .lines()
            .map(|line| serde_json::from_str(line).expect("each line is an item of the route"))
            .collect();
        assert_eq!(
            read, whole,
            "--json prints each item as the route gives it, one to a line"
        );
        let run = whole[0].run;
        let (code, output, _) = ran(home.folder(), &["--json", "--run", &run.to_string()]);
        assert_eq!(code, ExitCode::SUCCESS);
        let of_run: Vec<RouterSessionView> = whole
            .iter()
            .filter(|view| view.run == run)
            .cloned()
            .collect();
        assert_eq!(
            output.lines().count(),
            of_run.len(),
            "--run asks the sessions of one run alone"
        );
    }

    #[test]
    fn the_report_of_the_mock_groups_its_sessions_by_rule() {
        let home = Home::new("router").expect("a home of the test");
        let _api = mock(&home, Vec::new());
        let client = Client::find(home.folder()).expect("the mock is the daemon of the home");
        let views = pages(&client, &[], Paging::MOST).expect("the list reads");
        let (code, output, errors) = ran(home.folder(), &[]);
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""), "{output}");
        let all = output
            .lines()
            .find(|line| line.starts_with("all "))
            .unwrap_or_else(|| panic!("the report has a total: {output}"));
        assert_eq!(
            all.split_whitespace().nth(1),
            Some(views.len().to_string().as_str()),
            "the total counts every session of the list: {output}"
        );
        assert!(output.starts_with("rule "), "{output}");
        assert!(
            output.contains("\nno decision "),
            "the seed log holds sessions that the router did not decide: {output}"
        );
        assert!(
            output.contains("Decided sessions without a prediction"),
            "the mock prices nothing again, and the report says so: {output}"
        );
        assert!(
            output.ends_with(&format!(
                "{}\n",
                report::wrap(report::CAVEAT, report::COLUMNS).join("\n")
            )),
            "the caveat ends the report: {output}"
        );
    }

    #[test]
    fn a_daemon_without_the_router_does_not_serve_it_yet() {
        let home = Home::new("router").expect("a home of the test");
        let _api = mock(&home, vec![Resource::Router]);
        assert_eq!(
            ran(home.folder(), &[]),
            (
                ExitCode::FAILURE,
                String::new(),
                "hive router report: The daemon does not serve the router yet.\n".to_owned()
            )
        );
    }

    #[test]
    fn a_page_token_is_escaped_in_the_query() {
        assert_eq!(escaped("p.12.019af463-x_~"), "p.12.019af463-x_~");
        assert_eq!(escaped("a b&c=d/%"), "a%20b%26c%3Dd%2F%25");
    }

    /// A daemon that serves the router and not the list of the projects is said not to serve the
    /// projects, and `--json`, which reads no tree, still prints the list.
    #[test]
    fn a_daemon_without_projects_is_said_not_to_serve_the_projects() {
        let home = Home::new("router").expect("a home of the test");
        let _api = mock(&home, vec![Resource::Projects]);
        let client = Client::find(home.folder()).expect("the mock is the daemon of the home");
        let views = pages(&client, &[], Paging::MOST).expect("the router is served");
        assert!(!views.is_empty(), "the seed log holds sessions");
        assert_eq!(
            ran(home.folder(), &[]),
            (
                ExitCode::FAILURE,
                String::new(),
                "hive router report: The daemon does not serve the projects yet.\n".to_owned()
            )
        );
        let (code, output, errors) = ran(home.folder(), &["--json"]);
        assert_eq!((code, errors.as_str()), (ExitCode::SUCCESS, ""));
        assert_eq!(output.lines().count(), views.len());
    }

    /// `--json` prints each item as the daemon gave it (the module doc): a field that a later
    /// revision adds, and a kind of decision that this build does not know, stand in the line
    /// unchanged, where this build's reading of the item would drop the one and print the other as
    /// `other`.
    #[test]
    fn json_prints_the_item_and_not_the_reading() {
        let item = serde_json::json!({
            "session": P1, "agent": P2, "run": RUN, "project": P1, "role": null,
            "started_at": "2030-01-07T10:00:00.000Z",
            "decision": { "kind": "held", "until": "2030-01-08T00:00:00.000Z" },
            "requests": 1, "measured": { "money": 1, "unpriced": 0 },
            "prediction": null, "drift": null, "later": { "field": 1 }
        });
        let read: RouterSessionView = serde_json::from_value(item.clone()).expect("an item reads");
        assert!(
            matches!(
                read.decision,
                hive_api::contract::router::RouterDecision::Other
            ),
            "this build reads the kind as one that it does not know"
        );
        let given = format!(
            "{{\"cursor\":\"c.1\",\"at\":\"2030-01-07T10:00:00.000Z\",\"narrowed\":null,\"items\":[\n  {}\r\n],\"next\":null}}",
            serde_json::to_string_pretty(&item).expect("written")
        );
        let page: Page<Box<RawValue>> = serde_json::from_str(&given).expect("the page reads");
        let mut output = Vec::new();
        print_json(&page.items, &mut output).expect("written to memory");
        let printed = String::from_utf8(output).expect("text");
        assert_eq!(printed.lines().count(), 1, "one line: {printed}");
        let again: serde_json::Value =
            serde_json::from_str(&printed).expect("the line is the item");
        assert_eq!(again, item, "the item as the daemon gave it");
    }
}
