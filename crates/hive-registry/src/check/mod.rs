//! The report of `hive check`: every problem of a snapshot, as lines of text or as JSON.
//!
//! The text is one line a problem, in the order of the snapshot, as `Problem` displays it, with
//! each hidden character of the file and the message as its escape (`crate::problem`), and a
//! line that counts the files, the errors and the warnings. Where standing rules of the inbox answer for
//! the person, one more line says how many. Each is in force only once the person confirmed it
//! (`docs/concepts/needs-you.md`, Standing rules), which no file says: so the line names the command that
//! shows it, and it is no warning. The JSON does not hold it. It is one object:
//!
//! ```json
//! {"files":4,"errors":1,"warnings":0,"problems":[{"file":".hive/router.toml","line":7,"column":8,"code":"unknown_tier","severity":"error","message":"..."}]}
//! ```
//!
//! A check holds where no problem is an error. The command line ends with the code 0 where it
//! holds, 1 where it does not, and 2 where its words are wrong.

use serde::Serialize;

use crate::kinds::inbox::InboxKind;
use crate::problem::{Code, Problem, Severity};
use crate::registry::Snapshot;

/// The report of one check.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Report {
    /// How many definition files there are, those among them that do not load or that a bound of their checkout
    /// left out ([`Snapshot::files`]).
    pub files: usize,
    /// How many problems are errors.
    pub errors: usize,
    /// How many problems are warnings.
    pub warnings: usize,
    /// How many standing rules of the inbox answer for the person, once they confirmed them. The text alone says it.
    #[serde(skip)]
    pub rules_that_answer: usize,
    /// Every problem, in the order of the snapshot.
    pub problems: Vec<Problem>,
}

impl Report {
    /// The report of a snapshot.
    pub fn of(snapshot: &Snapshot) -> Self {
        let problems = snapshot.problems().to_vec();
        let errors = problems
            .iter()
            .filter(|problem| problem.severity == Severity::Error)
            .count();
        let rules = snapshot.all::<InboxKind>().into_iter();
        let rules = rules.flat_map(|file| &file.definition.rules);
        Self {
            files: snapshot.files(),
            errors,
            warnings: problems.len() - errors,
            rules_that_answer: rules.filter(|rule| rule.form.answers()).count(),
            problems,
        }
    }

    /// Adds to the message of each `no_id` problem, of a project file or of an account, a line
    /// with a fresh id to write, drawn by the caller: the command line draws it from the clock and
    /// the entropy of the system. An id is a UUID in its canonical spelling, which a project and
    /// an account spell alike, so the caller gives its text.
    pub fn suggest_ids(&mut self, fresh: &mut dyn FnMut() -> Option<String>) {
        for problem in &mut self.problems {
            if problem.code == Code::NoId
                && let Some(id) = fresh()
            {
                problem
                    .message
                    .push_str(&format!(": write `id = \"{id}\"`"));
            }
        }
    }

    /// Whether no problem is an error.
    pub fn holds(&self) -> bool {
        self.errors == 0
    }

    /// The report as lines of text.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for problem in &self.problems {
            text.push_str(&problem.to_string());
            text.push('\n');
        }
        text.push_str(&format!(
            "{} files, {} errors, {} warnings\n",
            self.files, self.errors, self.warnings
        ));
        match self.rules_that_answer {
            0 => {}
            1 => text.push_str(
                "1 standing rule answers for you once you confirmed it: hive steer rules shows whether it is in force.\n",
            ),
            many => text.push_str(&format!(
                "{many} standing rules answer for you once you confirmed them: hive steer rules shows which are in force.\n"
            )),
        }
        text
    }

    /// The report as one line of JSON, with each hidden character of a text as its escape in JSON
    /// (`crate::problem::json`).
    pub fn json(&self) -> String {
        crate::problem::json(self)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::file::{Memory, Root};
    use crate::registry::load;

    /// The rules that answer are counted, and one that asks is not. They change neither the count of the warnings
    /// nor whether the check holds.
    #[test]
    fn the_rules_that_answer_are_said_once_and_are_no_warning_of_it() {
        let yes = "[[rule]]\nname = \"reads\"\nyes = { classes = [\"read\"] }\n";
        let waits = "[[rule]]\nname = \"later\"\nrecommended = { kinds = [\"question\"], after = \"30m\" }\n";
        let asks = "[[rule]]\nname = \"never\"\nask = { consequences = [\"deletes\"] }\n";
        for (rules, many, says) in [
            (asks.to_owned(), 0, None),
            (
                format!("{asks}{yes}"),
                1,
                Some(
                    "1 standing rule answers for you once you confirmed it: hive steer rules shows whether it is in force.",
                ),
            ),
            (
                format!("{yes}{asks}{waits}"),
                2,
                Some(
                    "2 standing rules answer for you once you confirmed them: hive steer rules shows which are in force.",
                ),
            ),
        ] {
            let memory = Memory::new();
            memory.write(&Path::new("home").join("inbox.toml"), rules.as_bytes());
            let home = Root::Home(Path::new("home").to_owned());
            let snapshot = load(&crate::kinds::every(), &[home], &memory);
            let report = Report::of(&snapshot);
            assert_eq!(report.rules_that_answer, many, "{rules}");
            assert_eq!(report.warnings, snapshot.problems().len());
            assert!(report.holds());
            let text = report.text();
            let (files, warnings) = (report.files, report.warnings);
            let counts = format!("{files} files, 0 errors, {warnings} warnings");
            let last: Vec<&str> = text.lines().skip(warnings).collect();
            assert_eq!(
                last,
                [Some(counts.as_str()), says]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
            );
        }
    }
}
