//! `hive detect`: the findings of a run, in words, and the person's ratings of them.
//!
//! - `hive detect <run> [--all]` asks the daemon for the findings recorded in a run and the marker
//!   of the analyser, `GET /v1/events?run=<run>&kind=analysis.finding_recorded,template.ran`, page
//!   by page, and prints one sentence for each finding with the id of its event, numbered in the
//!   order of the log. Without `--all` it prints those of the detectors on by default, under the
//!   numbers that `--all` gives them. The API narrows the events of a run by their kind and not by
//!   the template that a `template.ran` names, so the command reads every `template.ran` of the run
//!   and keeps the marker of the analyser alone; it would ask for the analyser's alone where the API
//!   narrowed by template. It stops with an error where the daemon gives a cursor that it gave
//!   before, so the pages end ([`pages`]).
//! - `hive detect rate <run> <n> right|wrong` rates the finding that `hive detect <run> --all`
//!   lists as number `n`, and adds the rating to the file of ratings in the home.
//! - `hive detect ratings` prints each detector with its ratings, and whether they put it on.
//!
//! The run is named by its id or by its name, and the command asks the daemon for the run, whose
//! project the rows of the findings name. The words of a finding are made from its record by the
//! detector that found it (`hive_analyse::findings::words`), in the rows of the view of the
//! findings (`hive_analyse::findings::view`). The command reads no clock and
//! writes nothing but the file of ratings.
//!
//! The command asks the daemon as a look asks it (the module doc of [`super::look`]): it finds the
//! daemon through `api.json`, reads `GET /v1/installation` first, and asks each route through the
//! look, so that it ends with the code that every command ends with for the same reason
//! (`cli/code.rs`, and `docs/architecture.md`, section 7):
//!
//! | Code | Where |
//! |---|---|
//! | 0 | it printed the findings of the run, or that there are none, rated a finding, or printed the ratings |
//! | 1 | the file of ratings does not read or a rating does not write, the `api.json` of the home is not the user's own, the daemon took a request and did not answer within its wait, an answer does not read, the daemon gave a cursor twice, or the daemon refused for a reason that no other code names |
//! | 2 | the words are not those of [`USAGE`], the run is no id and no name of a run, several runs of several projects hold its name, the number of a rating names no finding of the run, or the daemon refused a parameter |
//! | 3 | no daemon of the home answers: no `api.json`, nothing at its port, or a server there that is not the daemon of the home |
//! | 4 | the daemon has no run of the id, or no run holds the name |
//! | 5 | the daemon speaks another major version of the API, does not serve the resource yet, or gave an answer of a later revision that this build does not read |
//!
//! The daemon runs the pass on its tick once a change in the name of B14 wires it in. Until then no
//! marker of the analyser stands in a run, and the command says that the analyser has not run.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use hive_analyse::detectors::all;
use hive_analyse::findings::analysed::marks;
use hive_analyse::findings::rated::{self, FILE, Rating, Verdict};
use hive_analyse::findings::view::{self, Row};
use hive_api::contract::error::ErrorCode;
use hive_api::contract::live::{EventItem, EventPage};
use hive_api::contract::views::{One, Page, RunView};
use hive_core::event::{Event, ReadEvent};
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;

use super::client::Api;
use super::code::Code;
use super::look::{self, Fault, Look};

/// What `hive detect` prints where it does not know its words.
pub const USAGE: &str = "usage: hive detect <run> [--all] | hive detect rate <run> <n> right|wrong | hive detect ratings\n";

/// The events that one page of the log gives the command at most.
const PAGE: u32 = 1_000;

/// The kinds of the events that the command reads of a run.
const KINDS: &str = "analysis.finding_recorded,template.ran";

/// What the words of the command ask for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    /// The findings of a run.
    Findings {
        /// The run, as its id or its name.
        run: String,
        /// Every detector, the ones that are off as well.
        all: bool,
    },
    /// A rating of a finding.
    Rate {
        /// The run, as its id or its name.
        run: String,
        /// The finding, by its number in the list of `--all`, from 1.
        number: usize,
        /// The rating.
        verdict: Verdict,
    },
    /// The ratings of each detector.
    Ratings,
}

/// Reads the words after `detect`, `None` for words it does not know.
pub fn asked(words: &[&str]) -> Option<Asked> {
    match words {
        ["ratings"] => Some(Asked::Ratings),
        ["rate", run, number, verdict] => {
            let number = number.parse().ok().filter(|number| *number > 0)?;
            let verdict = match *verdict {
                "right" => Verdict::Right,
                "wrong" => Verdict::Wrong,
                _ => return None,
            };
            Some(Asked::Rate {
                run: (*run).to_owned(),
                number,
                verdict,
            })
        }
        [run] => Some(Asked::Findings {
            run: (*run).to_owned(),
            all: false,
        }),
        [run, "--all"] => Some(Asked::Findings {
            run: (*run).to_owned(),
            all: true,
        }),
        _ => None,
    }
}

/// Why the command did not do what it was asked: the code that it ends with, and the sentence that
/// it writes on the standard error after `hive detect: `.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotDone {
    /// The code.
    pub code: Code,
    /// The sentence.
    pub why: String,
}

impl NotDone {
    /// The command ends with `code`, and says `why`.
    pub fn new(code: Code, why: impl Into<String>) -> Self {
        Self {
            code,
            why: why.into(),
        }
    }
}

impl From<Fault> for NotDone {
    /// A fault of the look, with its code and its sentence, as every look ends with it.
    fn from(fault: Fault) -> Self {
        Self::new(fault.code(), fault.sentence())
    }
}

/// Runs `hive detect` with the words after `detect`. It ends with a code of `cli/code.rs`, as the
/// table of the module doc gives it for each way out, and on any but 0 with one sentence on
/// standard error, or with [`USAGE`] where the words are not known.
pub fn run(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    run_with(home, words, look::started, output, errors).into()
}

/// Runs `hive detect` as [`run`] does, with `find` as the way that it finds the daemon of the home.
fn run_with<A: Api>(
    home: &Path,
    words: &[&str],
    find: impl FnOnce(&Path) -> Result<A, Fault>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> Code {
    let Some(asked) = asked(words) else {
        let _ = errors.write_all(USAGE.as_bytes());
        return Code::Words;
    };
    let done = match &asked {
        Asked::Ratings => ratings_text(home),
        Asked::Findings { .. } | Asked::Rate { .. } => known(home).and_then(|known| {
            find(home)
                .map_err(NotDone::from)
                .and_then(|api| answer(&api, home, &asked, &known, errors))
        }),
    };
    match done {
        Ok(text) => {
            let _ = output.write_all(text.as_bytes());
            Code::Done
        }
        Err(not) => {
            let _ = writeln!(errors, "hive detect: {}", not.why);
            not.code
        }
    }
}

/// The text of `hive detect ratings`, or why the file of ratings does not read.
fn ratings_text(home: &Path) -> Result<String, NotDone> {
    let (ratings, unread) = ratings(home)
        .map_err(|why| NotDone::new(Code::Failed, format!("{FILE} does not read: {why}.")))?;
    let mut text = tally_text(&ratings);
    match unread {
        0 => {}
        1 => text.push_str(&format!("1 line of {FILE} does not read.\n")),
        n => text.push_str(&format!("{n} lines of {FILE} do not read.\n")),
    }
    Ok(text)
}

/// What the command prints for the findings of a run or a rating of one, asked of the daemon
/// `api`, with the ratings `known` of the home: the look opened, then the run and its findings.
/// Where the daemon is of a later revision of the API, it says so once on `errors`, as a look does.
fn answer(
    api: &dyn Api,
    home: &Path,
    asked: &Asked,
    known: &[Rating],
    errors: &mut dyn Write,
) -> Result<String, NotDone> {
    let look = Look::open(api, None)?;
    if let Some(newer) = look.newer() {
        let _ = writeln!(errors, "hive detect: {newer}");
    }
    match asked {
        Asked::Findings { run, all } => Ok(listing(&look, run, known)?.text(run, *all)),
        Asked::Rate {
            run,
            number,
            verdict,
        } => {
            let listed = listing(&look, run, known)?;
            let rating = listed.rating(*number, *verdict).ok_or_else(|| {
                NotDone::new(
                    Code::Words,
                    format!(
                        "The run has {} findings, and no number {number}: hive detect {run} --all lists them.",
                        listed.rows.len()
                    ),
                )
            })?;
            rate(home, &rating).map_err(|why| {
                NotDone::new(
                    Code::Failed,
                    format!("The rating was not written to {FILE}: {why}."),
                )
            })?;
            Ok(format!(
                "Rated finding {number} of {} {}.\n",
                rating.detector.as_str(),
                match verdict {
                    Verdict::Right => "right",
                    Verdict::Wrong => "wrong",
                }
            ))
        }
        Asked::Ratings => ratings_text(home),
    }
}

/// The run that the words name, by its id or by its name, with its project.
fn run_of(look: &Look<'_>, named: &str) -> Result<(RunId, ProjectId), NotDone> {
    if let Ok(run) = named.parse::<RunId>() {
        let one: One<RunView> = look
            .get("runs.get", &format!("/v1/runs/{run}"), &[])
            .map_err(|fault| match &fault {
                Fault::Refused { problem, .. } if problem.error == ErrorCode::NotFound => {
                    NotDone::new(Code::NotThere, "No run has this id.")
                }
                _ => NotDone::from(fault),
            })?
            .typed;
        return Ok((one.item.run.id, one.item.run.project));
    }
    let name: RunName = named.parse().map_err(|_| {
        NotDone::new(
            Code::Words,
            format!("{named:?} is no id and no name of a run."),
        )
    })?;
    let runs: Page<RunView> = look
        .get(
            "runs.list",
            "/v1/runs",
            &[("name", name.as_str().to_owned())],
        )?
        .typed;
    match runs.items.as_slice() {
        [one] => Ok((one.run.id, one.run.project)),
        [] => Err(NotDone::new(
            Code::NotThere,
            format!("No run is named {named}."),
        )),
        _ => Err(NotDone::new(
            Code::Words,
            format!(
                "{} runs are named {named}, in several projects: name the run by its id.",
                runs.items.len()
            ),
        )),
    }
}

/// The findings of the run that the words name, and whether the analyser ran on it, read page by
/// page.
fn listing(look: &Look<'_>, named: &str, ratings: &[Rating]) -> Result<Listing, NotDone> {
    let (run, project) = run_of(look, named)?;
    let items = pages(&mut |after| {
        let mut params = vec![
            ("run", run.to_string()),
            ("kind", KINDS.to_owned()),
            ("limit", PAGE.to_string()),
        ];
        if let Some(cursor) = after {
            params.push(("after", cursor.to_owned()));
        }
        Ok(look
            .get::<EventPage>("events.list", "/v1/events", &params)?
            .typed)
    })?;
    Ok(Listing::of(run, project, &items, ratings))
}

/// The items of every page of a read, in their order: `page` gives the first page for `None` and
/// the page after a cursor for that cursor. It reads until a page gives no next cursor, and stops
/// with an error of the code 1 where a page gives a cursor that an earlier page gave, so that a
/// daemon whose cursor does not move cannot keep the command reading.
pub fn pages(
    page: &mut dyn FnMut(Option<&str>) -> Result<EventPage, NotDone>,
) -> Result<Vec<EventItem>, NotDone> {
    let mut items = Vec::new();
    let mut given: BTreeSet<String> = BTreeSet::new();
    let mut after: Option<String> = None;
    loop {
        let read = page(after.as_deref())?;
        items.extend(read.items);
        let Some(next) = read.next else {
            return Ok(items);
        };
        let next = next.as_str().to_owned();
        if !given.insert(next.clone()) {
            return Err(NotDone::new(
                Code::Failed,
                "The daemon gave a cursor twice, so its pages of the run do not end.",
            ));
        }
        after = Some(next);
    }
}

/// The ratings of the home, or why its file does not read. A line that does not read is passed
/// over: `hive detect ratings` says how many.
fn known(home: &Path) -> Result<Vec<Rating>, NotDone> {
    ratings(home)
        .map(|(ratings, _)| ratings)
        .map_err(|why| NotDone::new(Code::Failed, format!("{FILE} does not read: {why}.")))
}

/// The findings of one run that the daemon gave, in the order of the log.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// The run.
    pub run: Option<RunId>,
    /// Each finding of a detector, as the view of the findings of a run gives it.
    pub rows: Vec<Row>,
    /// Whether the log holds the marker of the analyser for the run.
    pub analysed: bool,
    /// The findings that this build does not read.
    pub unread: usize,
}

impl Listing {
    /// The listing of the items of the pages of the events of a run of a project, with the ratings
    /// of the home: the rows of the view of the findings of the run (`view::rows`), in the order
    /// of the log.
    pub fn of(run: RunId, project: ProjectId, items: &[EventItem], ratings: &[Rating]) -> Self {
        let mut events: Vec<Event> = Vec::new();
        let mut unread = 0;
        for item in items {
            match item {
                EventItem::Read { event, .. } => match event.read() {
                    Ok(ReadEvent::Read(event)) => events.push(*event),
                    Ok(ReadEvent::Unread(_)) | Err(_) => unread += 1,
                },
                EventItem::Unread { .. } => unread += 1,
                EventItem::Left { .. } | EventItem::Other { .. } => {}
            }
        }
        Self {
            run: Some(run),
            rows: view::rows(&events, &|asked| (asked == run).then_some(project), ratings),
            analysed: events.iter().any(|event| marks(&event.data)),
            unread,
        }
    }

    /// The rating of the finding of number `number` in the list of `--all`.
    pub fn rating(&self, number: usize, verdict: Verdict) -> Option<Rating> {
        let row = self.rows.get(number.checked_sub(1)?)?;
        Some(Rating {
            finding: row.event.to_string(),
            detector: row.detector.clone(),
            run: self.run.map(|run| run.to_string()).unwrap_or_default(),
            verdict,
        })
    }

    /// The list as the command prints it: each finding under its number in the list of `--all`,
    /// its sentence on one line and the id of its event on the next, with the id of the agent that
    /// it concerns beside it where it concerns one; without `all`, those that are shown, and how
    /// many more `--all` lists.
    pub fn text(&self, named: &str, all: bool) -> String {
        if self.rows.is_empty() {
            let mut text = if self.analysed {
                "The analyser found nothing in this run.\n".to_owned()
            } else {
                "The analyser has not run on this run yet: it runs once the run has ended, in a daemon that runs the pass.\n"
                    .to_owned()
            };
            self.add_unread(&mut text);
            return text;
        }
        let mut text = String::new();
        let mut hidden = 0;
        for (at, row) in self.rows.iter().enumerate() {
            if !all && !row.shown {
                hidden += 1;
                continue;
            }
            text.push_str(&entry(at + 1, row));
        }
        if hidden > 0 {
            text.push_str(&format!(
                "{hidden} of {} findings are of detectors that are not shown: hive detect {named} --all lists them.\n",
                self.rows.len()
            ));
        }
        self.add_unread(&mut text);
        text
    }

    fn add_unread(&self, text: &mut String) {
        if self.unread > 0 {
            text.push_str(&match self.unread {
                1 => {
                    "1 event of the analyser in this run does not read in this build.\n".to_owned()
                }
                n => format!("{n} events of the analyser in this run do not read in this build.\n"),
            });
        }
    }
}

/// One finding of the list under its number: its sentence on one line, and on the next the id of
/// its event and, where it concerns an agent, the id of that agent, so that two findings of one
/// detector about two agents read apart: `   <event> · agent <agent>`.
pub fn entry(number: usize, row: &Row) -> String {
    let agent = row
        .agent
        .map(|agent| format!(" · agent {agent}"))
        .unwrap_or_default();
    format!("{number}. {}\n   {}{agent}\n", row.statement, row.event)
}

/// The line of the file of ratings that holds a rating: one JSON object, `finding`, `detector`,
/// `run` and `verdict`, in that order, and a line feed.
pub fn line(rating: &Rating) -> String {
    let text = |value: &str| serde_json::Value::String(value.to_owned()).to_string();
    let verdict = match rating.verdict {
        Verdict::Right => "right",
        Verdict::Wrong => "wrong",
    };
    format!(
        "{{\"finding\":{},\"detector\":{},\"run\":{},\"verdict\":{}}}\n",
        text(&rating.finding),
        text(rating.detector.as_str()),
        text(&rating.run),
        text(verdict)
    )
}

/// Adds a rating to the file of ratings of a home, as one line at its end.
pub fn rate(home: &Path, rating: &Rating) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join(FILE))?;
    file.write_all(line(rating).as_bytes())
}

/// A rating of one line of the file, `None` where the line does not read: where it is no JSON
/// object of the four, where its verdict is neither `right` nor `wrong`, and where its detector
/// is no name of a rule, as a line edited by hand can hold, so that `hive detect ratings` prints
/// no name that a detector could not have.
fn rating_of(line: &str) -> Option<Rating> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let text = |name: &str| value.get(name)?.as_str().map(str::to_owned);
    let verdict = match text("verdict")?.as_str() {
        "right" => Verdict::Right,
        "wrong" => Verdict::Wrong,
        _ => return None,
    };
    Some(Rating {
        finding: text("finding")?,
        detector: text("detector")?.parse().ok()?,
        run: text("run")?,
        verdict,
    })
}

/// The ratings in the file of a home, in the order of its lines, and how many lines do not read.
/// A line may end with a carriage return before its line feed, and an empty line is no line. A
/// home with no file of ratings holds none.
pub fn ratings(home: &Path) -> io::Result<(Vec<Rating>, u64)> {
    let text = match fs::read_to_string(home.join(FILE)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let mut ratings = Vec::new();
    let mut unread = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        match rating_of(line) {
            Some(rating) => ratings.push(rating),
            None => unread += 1,
        }
    }
    Ok((ratings, unread))
}

/// The text of `hive detect ratings`: each detector of this build, then each other detector that
/// was rated, by the name of its rule (a line of the file with no such name does not read), with its ratings right and wrong and whether they put it on.
pub fn tally_text(ratings: &[Rating]) -> String {
    let tally = rated::tally(ratings);
    let mut names: Vec<String> = all()
        .iter()
        .map(|detector| detector.name().to_owned())
        .collect();
    names.extend(
        tally
            .keys()
            .filter(|name| !names.contains(name))
            .cloned()
            .collect::<Vec<_>>(),
    );
    let width = names.iter().map(String::len).max().unwrap_or(0);
    let mut text = String::new();
    for name in &names {
        let (right, wrong) = tally.get(name).copied().unwrap_or_default();
        let on = if rated::on(right, wrong) { "on" } else { "off" };
        text.push_str(&format!(
            "{name:<width$}  {right} right, {wrong} wrong, {on}\n"
        ));
    }
    text.push_str(&format!(
        "A detector is on where the person rated it right {} times in five at least, over {} ratings at least.\n",
        rated::RIGHT_OF,
        rated::LEAST_RATED
    ));
    text
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use hive_analyse::findings::write;
    use hive_core::event::EventId;
    use serde_json::json;

    use super::*;
    use crate::cli::client::{Answered, NotTheDaemon, NothingListens, Silent};
    use crate::cli::look::fake::{self, Fake};
    use crate::cli::look::starts;
    use crate::daemon::home::NotOwn;

    /// A home of its own for a test, new and empty.
    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir()
            .join(format!("hive-detect-test-{}", std::process::id()))
            .join(name);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).expect("the home of the test is made");
        home
    }

    fn rating(finding: &str, detector: &str, verdict: Verdict) -> Rating {
        Rating {
            finding: finding.to_owned(),
            detector: detector.parse().expect("a name of a rule"),
            run: "019af463-8f9b-7001-8203-040506070809".to_owned(),
            verdict,
        }
    }

    #[test]
    fn a_rating_is_one_line_of_the_file() {
        let home = home("rating");
        assert_eq!(
            ratings(&home).expect("no file is no rating"),
            (Vec::new(), 0)
        );
        let first = rating(
            "019af463-8f9b-7002-8203-040506070809",
            "retries",
            Verdict::Right,
        );
        let second = rating(
            "019af463-8f9b-7003-8203-040506070809",
            "tree-idle",
            Verdict::Wrong,
        );
        rate(&home, &first).expect("the rating is written");
        rate(&home, &second).expect("the rating is written");
        let text = fs::read_to_string(home.join(FILE)).expect("the file reads");
        assert_eq!(
            text,
            "{\"finding\":\"019af463-8f9b-7002-8203-040506070809\",\"detector\":\"retries\",\"run\":\"019af463-8f9b-7001-8203-040506070809\",\"verdict\":\"right\"}\n\
             {\"finding\":\"019af463-8f9b-7003-8203-040506070809\",\"detector\":\"tree-idle\",\"run\":\"019af463-8f9b-7001-8203-040506070809\",\"verdict\":\"wrong\"}\n",
            "one JSON object a line, each line ended with a line feed alone"
        );
        assert_eq!(
            ratings(&home).expect("the file reads"),
            (vec![first.clone(), second.clone()], 0)
        );

        // A line that a person's editor ended with a carriage return reads, an empty line is no
        // line, and a line that is no rating is counted.
        let mut more = text.replace('\n', "\r\n");
        more.push_str("\r\n{\"finding\":\"x\"}\nnot json\n");
        fs::write(home.join(FILE), more).expect("the file is written");
        assert_eq!(
            ratings(&home).expect("the file reads"),
            (vec![first, second], 2)
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// A line of the file whose detector is no name of a rule, as a line edited by hand can hold,
    /// does not read: `hive detect ratings` counts it among the lines that do not read and prints
    /// no part of it, so no control character of the file reaches the terminal.
    #[test]
    fn a_line_whose_detector_is_no_name_of_a_rule_does_not_read() {
        let home = home("names");
        let kept = rating(
            "019af463-8f9b-7002-8203-040506070809",
            "retries",
            Verdict::Right,
        );
        let mut text = line(&kept);
        for detector in [r"\u001b[2Jcleared", "Retries", "", "a b"] {
            text.push_str(&format!(
                "{{\"finding\":\"019af463-8f9b-7003-8203-040506070809\",\"detector\":\"{detector}\",\"run\":\"\",\"verdict\":\"right\"}}\n"
            ));
        }
        fs::write(home.join(FILE), text).expect("the file is written");
        assert_eq!(
            ratings(&home).expect("the file reads"),
            (vec![kept], 4),
            "each line whose detector is no name of a rule is a line that does not read"
        );
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        assert_eq!(
            run(&home, &["ratings"], &mut output, &mut errors),
            ExitCode::SUCCESS
        );
        let printed = String::from_utf8(output).expect("the output is text");
        assert!(errors.is_empty());
        assert!(
            !printed.contains(|c: char| c.is_control() && c != '\n'),
            "no control character is printed:\n{printed}"
        );
        assert!(!printed.contains("cleared") && !printed.contains("Retries"));
        assert!(printed.contains("retries"));
        assert!(
            printed.ends_with("4 lines of ratings.jsonl do not read.\n"),
            "{printed}"
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_tally_lists_every_detector_and_whether_its_ratings_put_it_on() {
        let mut given: Vec<Rating> = (0..4)
            .map(|n| rating(&n.to_string(), "retries", Verdict::Right))
            .collect();
        given.push(rating("4", "retries", Verdict::Wrong));
        given.push(rating("5", "not-a-detector-of-this-build", Verdict::Right));
        let text = tally_text(&given);
        let line_of = |name: &str| {
            text.lines()
                .find(|line| line.split_whitespace().next() == Some(name))
                .unwrap_or_else(|| panic!("{name} is listed in {text}"))
                .to_owned()
        };
        assert!(line_of("retries").ends_with("4 right, 1 wrong, on"));
        assert!(line_of("not-a-detector-of-this-build").ends_with("1 right, 0 wrong, off"));
        for detector in all() {
            line_of(detector.name());
        }
    }

    /// The time of the events of the test.
    fn time() -> hive_core::time::Timestamp {
        hive_core::time::Timestamp::from_unix_millis(1_900_000_000_000).expect("a time")
    }

    /// An id of the test, of the type that `make` makes.
    fn id<T>(n: u8, make: fn(hive_core::time::Timestamp, [u8; 10]) -> T) -> T {
        hive_core::clock::Draw::given(time(), [n; 10]).id(make)
    }

    /// A finding of the first version of the kind, in the run, of a detector by the name of its
    /// rule, or of the diagnosis where there is none.
    fn finding_text(run: RunId, n: u8, rule: Option<&str>) -> (EventId, String) {
        let event = id(n, EventId::new);
        let finding = id(n, hive_core::finding::FindingId::new);
        let node = id(1, hive_core::id::NodeId::new);
        let (agent, actor) = match rule {
            Some(rule) => (
                "null".to_owned(),
                format!(r#"{{"kind":"rule","rule":"{rule}","project":null}}"#),
            ),
            None => (
                format!("\"{}\"", id(n, hive_core::id::AgentId::new)),
                "null".to_owned(),
            ),
        };
        let body = |digit: char| format!("sha256:{}", digit.to_string().repeat(64));
        let text = format!(
            r#"{{"id":"{event}","at":"{}","node":"{node}","source":"hive","run":"{run}","agent":{agent},"session":null,"turn":null,"actor":{actor},"kind":"analysis.finding_recorded","version":1,"data":{{"id":"{finding}","about":"time","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"{}","evidence":"{}"}}}}"#,
            time(),
            body('a'),
            body('b')
        );
        (event, text)
    }

    /// An item of a page of events, read by the server, with the text of the event.
    fn item(n: u8, text: &str) -> EventItem {
        serde_json::from_str(&format!(
            r#"{{"state":"read","cursor":"c{n}","again":false,"event":{text},"stored_version":1}}"#
        ))
        .expect("an item of a page")
    }

    #[test]
    fn the_list_numbers_each_finding_of_a_detector_in_the_order_of_the_log() {
        let run = id(2, RunId::new);
        let project = id(3, ProjectId::new);
        let node = id(1, hive_core::id::NodeId::new);
        let (first, a) = finding_text(run, 10, Some("made-up-detector"));
        let (second, b) = finding_text(run, 11, Some("another-made-up"));
        let (_, diagnosis) = finding_text(run, 12, None);
        let later = a
            .replace("\"version\":1", "\"version\":9")
            .replace(&first.to_string(), &id(13, EventId::new).to_string());
        let marker = write::marker(
            run,
            time(),
            node,
            hive_core::clock::Draw::given(time(), [14; 10]),
            hive_core::time::Duration::ZERO,
        )
        .expect("the marker is an event");
        let marker = serde_json::to_string(&marker).expect("an event is written as JSON");
        let items = [
            item(1, &a),
            item(2, &diagnosis),
            item(3, &b),
            item(4, &later),
            item(5, &marker),
        ];
        let listing = Listing::of(run, project, &items, &[]);
        assert!(listing.analysed, "the log holds the marker");
        assert_eq!(listing.unread, 1, "the finding of a later version");
        let ids: Vec<EventId> = listing.rows.iter().map(|row| row.event).collect();
        assert_eq!(ids, [first, second], "the diagnosis is no detector");

        assert_eq!(
            listing.text("run-7", true),
            format!(
                "1. made-up-detector\n   {first}\n2. another-made-up\n   {second}\n\
                 1 event of the analyser in this run does not read in this build.\n"
            )
        );
        if hive_analyse::findings::rated::ON_BY_DEFAULT.is_empty() {
            assert_eq!(
                listing.text("run-7", false),
                "2 of 2 findings are of detectors that are not shown: hive detect run-7 --all lists them.\n\
                 1 event of the analyser in this run does not read in this build.\n"
            );
        }
        let rated = listing
            .rating(2, Verdict::Wrong)
            .expect("the second finding");
        assert_eq!(
            rated,
            Rating {
                finding: second.to_string(),
                detector: "another-made-up".parse().expect("a name of a rule"),
                run: run.to_string(),
                verdict: Verdict::Wrong,
            }
        );
        assert_eq!(listing.rating(3, Verdict::Right), None);
        assert_eq!(listing.rating(0, Verdict::Right), None);

        let nothing = Listing::of(run, project, &items[4..], &[]);
        assert_eq!(
            nothing.text("run-7", true),
            "The analyser found nothing in this run.\n"
        );
        assert_eq!(
            Listing::of(run, project, &[], &[]).text("run-7", false),
            "The analyser has not run on this run yet: it runs once the run has ended, in a daemon that runs the pass.\n"
        );
    }

    /// Two findings of one detector about two models, and two about two agents, read apart in
    /// what `hive detect` prints, so that the person can rate each: the sentence names the model,
    /// and the line of the id of the event names the agent.
    #[test]
    fn two_findings_of_one_detector_about_two_models_or_two_agents_read_apart() {
        use hive_analyse::detectors::cost::Unpriced;
        use hive_analyse::findings::{Found, Measure, Number};
        use hive_core::id::{AgentId, ExternalId};
        let run = id(2, RunId::new);
        let project = id(3, ProjectId::new);
        let node = id(1, hive_core::id::NodeId::new);
        let given = |n: u8| hive_core::clock::Draw::given(time(), [n; 10]);
        let found = |model: &str, agent: Option<AgentId>, n: u8| Found {
            subject: Some(ExternalId::from_reported(model).expect("a spelling of a model")),
            agent,
            ..Found::new(
                &Unpriced,
                vec![
                    Number::new("requests", Measure::Count(4)),
                    Number::new("sessions", Measure::Count(1)),
                ],
                [(time(), given(n).uuid())],
            )
        };
        let (one, other) = (id(50, AgentId::new), id(51, AgentId::new));
        let made = [
            found("mystery-model", None, 40),
            found("model-without-a-price", None, 41),
            found("mystery-model", Some(one), 42),
            found("mystery-model", Some(other), 43),
        ];
        let texts: Vec<String> = made
            .iter()
            .zip(40u8..)
            .map(|(found, n)| {
                let event =
                    write::finding(run, found, time(), node, (given(n + 10), given(n + 20)))
                        .expect("a finding is written");
                serde_json::to_string(&event).expect("an event is JSON")
            })
            .collect();
        let items: Vec<EventItem> = texts
            .iter()
            .zip(1u8..)
            .map(|(text, n)| item(n, text))
            .collect();
        let listing = Listing::of(run, project, &items, &[]);
        let text = listing.text("run-7", true);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 8, "{text}");
        assert_eq!(
            lines[0],
            "1. unpriced (mystery-model): requests 4, sessions 1"
        );
        assert_eq!(
            lines[2],
            "2. unpriced (model-without-a-price): requests 4, sessions 1"
        );
        assert_eq!(lines[1], format!("   {}", listing.rows[0].event));
        assert_eq!(
            (lines[5], lines[7]),
            (
                format!("   {} · agent {one}", listing.rows[2].event).as_str(),
                format!("   {} · agent {other}", listing.rows[3].event).as_str()
            ),
            "each finding about an agent names it beside the id of its event"
        );
    }

    /// A page of a read, with one item of the cursor `c<n>` for each number, and the next cursor.
    fn page_of(numbers: &[u8], next: Option<&str>) -> EventPage {
        let run = id(2, RunId::new);
        let items: Vec<String> = numbers
            .iter()
            .map(|n| {
                let (_, text) = finding_text(run, *n, Some("made-up-detector"));
                format!(
                    r#"{{"state":"read","cursor":"c{n}","again":false,"event":{text},"stored_version":1}}"#
                )
            })
            .collect();
        let next = next.map_or_else(|| "null".to_owned(), |next| format!("\"{next}\""));
        serde_json::from_str(&format!(
            r#"{{"cursor":"c99","at":"{}","narrowed":null,"items":[{}],"next":{next}}}"#,
            time(),
            items.join(",")
        ))
        .expect("a page of events")
    }

    /// The command reads the pages of a run until a page gives no next cursor, asking each after
    /// the cursor of the page before, and stops with an error where the daemon gives a cursor that
    /// it gave before, rather than read for ever.
    #[test]
    fn the_pages_end_and_a_cursor_given_twice_stops_the_read() {
        let mut asked: Vec<Option<String>> = Vec::new();
        let items = pages(&mut |after| {
            asked.push(after.map(str::to_owned));
            Ok(match after {
                None => page_of(&[10, 11], Some("c11")),
                Some("c11") => page_of(&[12], Some("c12")),
                Some(_) => page_of(&[13], None),
            })
        })
        .expect("three pages");
        assert_eq!(items.len(), 4, "the items of every page, in their order");
        assert_eq!(
            asked,
            [None, Some("c11".to_owned()), Some("c12".to_owned())]
        );

        let mut reads = 0;
        let stuck = pages(&mut |after| {
            reads += 1;
            if reads > 10 {
                return Err(NotDone::new(
                    Code::Failed,
                    "The read went on after the cursor came again.",
                ));
            }
            Ok(match after {
                None => page_of(&[10], Some("c10")),
                Some("c10") => page_of(&[11], Some("c11")),
                Some(_) => page_of(&[11], Some("c10")),
            })
        });
        assert_eq!(
            stuck,
            Err(NotDone::new(
                Code::Failed,
                "The daemon gave a cursor twice, so its pages of the run do not end."
            ))
        );
        assert_eq!(reads, 3, "the read stops at the first cursor given again");

        let refused = pages(&mut |_| Err(NotDone::new(Code::NotThere, "The daemon refused.")));
        assert_eq!(
            refused,
            Err(NotDone::new(Code::NotThere, "The daemon refused.")),
            "an error of a page is the error of the read, with its code"
        );
    }

    #[test]
    fn the_words_of_the_command_are_read() {
        assert_eq!(asked(&["ratings"]), Some(Asked::Ratings));
        assert_eq!(
            asked(&["run-7", "--all"]),
            Some(Asked::Findings {
                run: "run-7".to_owned(),
                all: true
            })
        );
        assert_eq!(
            asked(&["rate", "run-7", "2", "wrong"]),
            Some(Asked::Rate {
                run: "run-7".to_owned(),
                number: 2,
                verdict: Verdict::Wrong
            })
        );
        for words in [
            &["rate", "run-7", "0", "right"][..],
            &["rate", "run-7", "2", "maybe"],
            &["run-7", "--some"],
            &[],
        ] {
            assert_eq!(asked(words), None, "{words:?}");
        }
    }

    /// A daemon of a test whose every request ends with the error that `error` makes, as a
    /// connection to the port of `api.json` ends.
    struct Broken(fn() -> io::Error);

    impl Api for Broken {
        fn get(&self, _: &str) -> io::Result<Answered> {
            Err((self.0)())
        }
    }

    /// The run of the daemon of [`daemon`], of the id 7 and the name `export-7`.
    fn run_7() -> RunId {
        fake::id(7)
    }

    /// A daemon of a test that holds the run `export-7` of the id 7, by its id and by its name,
    /// whose log holds two findings of two detectors.
    fn daemon() -> Fake {
        let run = run_7();
        let items: Vec<serde_json::Value> = [
            finding_text(run, 10, Some("made-up-detector")).1,
            finding_text(run, 11, Some("another-made-up")).1,
        ]
        .iter()
        .zip(1u8..)
        .map(|(text, n)| {
            serde_json::from_str(&format!(
                r#"{{"state":"read","cursor":"c{n}","again":false,"event":{text},"stored_version":1}}"#
            ))
            .expect("an item of a page")
        })
        .collect();
        let view = fake::run_view(7, "export-7", "media", 1, (0, 0), 1, 0, None);
        Fake::new()
            .with(&format!("/v1/runs/{run}"), fake::one(view.clone()))
            .with("/v1/runs?name=export-7", fake::page(json!([view])))
            .with("/v1/events", fake::page(json!(items)))
    }

    /// What `hive detect` did with `words` in `home`, where finding the daemon gave `found`: its
    /// code, its output and its standard error.
    fn ran<A: Api>(home: &Path, words: &[&str], found: io::Result<A>) -> (Code, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let found = found.map_err(|error| look::found(home, &error));
        let code = run_with(home, words, |_| found, &mut output, &mut errors);
        (
            code,
            String::from_utf8_lossy(&output).into_owned(),
            String::from_utf8_lossy(&errors).into_owned(),
        )
    }

    /// Holds that `hive detect` with `words` in `home`, where finding the daemon gave `found`,
    /// ends with `code`, and says `said` on its standard error, or prints it where it ends with 0.
    fn holds<A: Api>(home: &Path, words: &[&str], found: io::Result<A>, code: Code, said: &str) {
        let (ended, output, errors) = ran(home, words, found);
        assert_eq!(
            ended,
            code,
            "hive detect {}: {output}{errors}",
            words.join(" ")
        );
        if code == Code::Done {
            assert!(
                errors.is_empty(),
                "hive detect {}: {errors}",
                words.join(" ")
            );
            assert!(
                output.contains(said),
                "hive detect {}: {output}",
                words.join(" ")
            );
        } else {
            assert!(
                output.is_empty(),
                "hive detect {}: {output}",
                words.join(" ")
            );
            assert!(
                errors.contains(said),
                "hive detect {}: {errors}",
                words.join(" ")
            );
            assert_eq!(errors.lines().count(), 1, "one line: {errors}");
        }
    }

    /// The findings of a run are asked of a daemon that starts once it serves.
    #[test]
    fn detect_waits_for_a_daemon_that_starts() {
        let run = run_7().to_string();
        let ran = starts::waits(daemon, &["detect", &run], Code::NoDaemon);
        assert_eq!(ran.code, Code::Done.into(), "{ran:?}");
        assert!(ran.output.starts_with("2 of 2 findings "), "{ran:?}");
    }

    /// Words that the command does not know end with 2 and the usage, and nothing is asked of a
    /// daemon.
    #[test]
    fn words_that_the_command_does_not_know_end_with_2() {
        let home = home("words");
        let id = run_7().to_string();
        for words in [
            &[][..],
            &["rate", &id],
            &[&id, "--some"],
            &["rate", &id, "0", "right"],
            &["rate", &id, "1", "maybe"],
            &["ratings", &id],
        ] {
            let (code, output, errors) = ran(
                &home,
                words,
                Err::<Fake, _>(io::Error::other("the daemon is not asked")),
            );
            assert_eq!((code, output.as_str()), (Code::Words, ""), "{words:?}");
            assert_eq!(errors, USAGE, "{words:?}");
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// Where no daemon of the home answers, the command ends with 3; where the `api.json` of the
    /// home is not the user's own, or the daemon could not be asked for another reason, with 1.
    #[test]
    fn no_daemon_ends_with_3_and_a_daemon_that_could_not_be_asked_with_1() {
        let home = home("no-daemon");
        let id = run_7().to_string();
        for words in [&[id.as_str()][..], &["rate", &id, "1", "right"]] {
            holds(
                &home,
                words,
                Err::<Fake, _>(io::Error::from(io::ErrorKind::NotFound)),
                Code::NoDaemon,
                "hive detect: No daemon runs in the home ",
            );
            holds(
                &home,
                words,
                Err::<Fake, _>(io::Error::from(NotOwn::Owner)),
                Code::Failed,
                "is not this user's own: its owner is another user.",
            );
            holds(
                &home,
                words,
                Err::<Fake, _>(io::Error::from(io::ErrorKind::PermissionDenied)),
                Code::Failed,
                "hive detect: The daemon could not be asked: ",
            );
            holds(
                &home,
                words,
                Ok(Broken(|| io::Error::other(NothingListens { port: 4317 }))),
                Code::NoDaemon,
                "hive detect: No daemon answers at the port of the api.json of this home",
            );
            holds(
                &home,
                words,
                Ok(Broken(|| io::Error::other(NotTheDaemon { port: 4317 }))),
                Code::NoDaemon,
                "hive detect: The server at 127.0.0.1:4317 is not the daemon of this home",
            );
            holds(
                &home,
                words,
                Ok(Broken(|| {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        Silent {
                            port: 4317,
                            wait: crate::cli::client::WAIT,
                        },
                    )
                })),
                Code::Failed,
                "hive detect: The daemon at 127.0.0.1:4317 did not answer within ",
            );
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// A daemon of another major version of the API ends the command with 5 before it asks for
    /// the run, and an installation that does not read with 1.
    #[test]
    fn a_daemon_of_another_version_ends_with_5() {
        let home = home("version");
        let id = run_7().to_string();
        let mut other = fake::installation("UTC");
        other["api"]["major"] = json!(hive_api::contract::MAJOR + 1);
        holds(
            &home,
            &[&id],
            Ok(daemon().with("/v1/installation", other)),
            Code::Version,
            "hive detect: The daemon speaks version ",
        );
        holds(
            &home,
            &[&id],
            Ok(daemon().with("/v1/installation", json!({"build": "0.1.0"}))),
            Code::Failed,
            "hive detect: The answer of installation.get does not read.",
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// A run that the daemon does not have ends with 4, by its id or by its name, and a word that
    /// is no name of a run, or a name that several runs hold, with 2.
    #[test]
    fn a_run_that_the_daemon_does_not_have_ends_with_4() {
        let home = home("not-there");
        let other: RunId = fake::id(8);
        let other = other.to_string();
        let twins = json!([
            fake::run_view(8, "twin", "media", 1, (0, 0), 1, 0, None),
            fake::run_view(9, "twin", "clips", 1, (0, 0), 1, 0, None),
        ]);
        let cases: [(&[&str], Fake, Code, &str); 7] = [
            (
                &[&other],
                daemon().refusing(&format!("/v1/runs/{other}"), 404, "not_found"),
                Code::NotThere,
                "hive detect: No run has this id.",
            ),
            (
                &["rate", &other, "1", "right"],
                daemon().refusing(&format!("/v1/runs/{other}"), 404, "not_found"),
                Code::NotThere,
                "hive detect: No run has this id.",
            ),
            (
                &["export-8"],
                daemon(),
                Code::NotThere,
                "hive detect: No run is named export-8.",
            ),
            (
                &["Export 7"],
                daemon(),
                Code::Words,
                "hive detect: \"Export 7\" is no id and no name of a run.",
            ),
            (
                &["twin"],
                daemon().with("/v1/runs?name=twin", fake::page(twins)),
                Code::Words,
                "hive detect: 2 runs are named twin, in several projects: name the run by its id.",
            ),
            (
                &[&other],
                daemon().refusing(&format!("/v1/runs/{other}"), 503, "busy"),
                Code::Failed,
                "hive detect: The daemon refused with 503 busy: ",
            ),
            (
                &[&other],
                daemon().with(&format!("/v1/runs/{other}"), json!({"item": 7})),
                Code::Failed,
                "hive detect: The answer of runs.get does not read.",
            ),
        ];
        for (words, fake, code, said) in cases {
            holds(&home, words, Ok(fake), code, said);
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// A refusal of the read of the log ends with the code of its error code (`Code::of`), an
    /// answer that does not read with 1, and a cursor given twice with 1.
    #[test]
    fn a_refused_or_failed_read_of_the_log_ends_with_its_code() {
        let home = home("read");
        let id = run_7().to_string();
        let stuck = json!({"cursor": "store.1", "at": fake::AT, "narrowed": null, "items": [], "next": "c1"});
        let cases: [(Fake, Code, &str); 5] = [
            (
                daemon().refusing("/v1/events", 400, "bad_parameter"),
                Code::Words,
                "hive detect: The daemon refused with 400 bad_parameter: ",
            ),
            (
                daemon().refusing("/v1/events", 501, "not_built"),
                Code::Version,
                "hive detect: The daemon refused with 501 not_built: ",
            ),
            (
                daemon().refusing("/v1/events", 500, "internal"),
                Code::Failed,
                "hive detect: The daemon refused with 500 internal: ",
            ),
            (
                daemon().with("/v1/events", json!({"items": 7})),
                Code::Failed,
                "hive detect: The answer of events.list does not read.",
            ),
            (
                daemon().with("/v1/events", stuck),
                Code::Failed,
                "hive detect: The daemon gave a cursor twice, so its pages of the run do not end.",
            ),
        ];
        for (fake, code, said) in cases {
            holds(&home, &[&id, "--all"], Ok(fake), code, said);
        }
        let _ = fs::remove_dir_all(&home);
    }

    /// The findings of a run, by its id or by its name, end with 0, and so does a run with none.
    #[test]
    fn findings_present_or_not_end_with_0() {
        let home = home("findings");
        let id = run_7().to_string();
        for words in [&[id.as_str(), "--all"][..], &["export-7", "--all"]] {
            holds(
                &home,
                words,
                Ok(daemon()),
                Code::Done,
                "1. made-up-detector\n",
            );
            holds(
                &home,
                words,
                Ok(daemon()),
                Code::Done,
                "2. another-made-up\n",
            );
        }
        holds(
            &home,
            &[&id],
            Ok(daemon().with("/v1/events", fake::page(json!([])))),
            Code::Done,
            "The analyser has not run on this run yet",
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// A rating ends with 0 and is written; a number that names no finding of the run ends with
    /// 2, and a rating that is not written with 1.
    #[test]
    fn a_rating_ends_with_0_and_a_number_of_no_finding_with_2() {
        let home = home("rate");
        let id = run_7().to_string();
        holds(
            &home,
            &["rate", &id, "3", "right"],
            Ok(daemon()),
            Code::Words,
            "hive detect: The run has 2 findings, and no number 3: hive detect ",
        );
        assert!(!home.join(FILE).exists(), "nothing is written");
        holds(
            &home,
            &["rate", &id, "2", "wrong"],
            Ok(daemon()),
            Code::Done,
            "Rated finding 2 of another-made-up wrong.\n",
        );
        let (rated, unread) = ratings(&home).expect("the file reads");
        assert_eq!((rated.len(), unread), (1, 0));
        holds(
            &home.join("gone"),
            &["rate", &id, "2", "wrong"],
            Ok(daemon()),
            Code::Failed,
            "hive detect: The rating was not written to ratings.jsonl: ",
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// The ratings end with 0, and with 1 where their file does not read, as where it is a folder,
    /// whether the command asks a daemon or not.
    #[test]
    fn ratings_that_do_not_read_end_with_1() {
        let home = home("ratings");
        let id = run_7().to_string();
        holds(
            &home,
            &["ratings"],
            Err::<Fake, _>(io::Error::other("the daemon is not asked")),
            Code::Done,
            "A detector is on where",
        );
        fs::create_dir_all(home.join(FILE)).expect("a folder in the place of the file");
        holds(
            &home,
            &["ratings"],
            Err::<Fake, _>(io::Error::other("the daemon is not asked")),
            Code::Failed,
            "hive detect: ratings.jsonl does not read: ",
        );
        holds(
            &home,
            &[&id],
            Ok(daemon()),
            Code::Failed,
            "hive detect: ratings.jsonl does not read: ",
        );
        let _ = fs::remove_dir_all(&home);
    }
}
