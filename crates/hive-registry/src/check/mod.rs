//! The report of `hive check`: every problem of a snapshot, as lines of text or as JSON.
//!
//! The text is one line a problem, in the order of the snapshot, as `Problem` displays it, with
//! each hidden character of the file and the message as its escape (`crate::problem`), and a
//! last line that counts the files, the errors and the warnings. The JSON is one object:
//!
//! ```json
//! {"files":4,"errors":1,"warnings":0,"problems":[{"file":".hive/router.toml","line":7,"column":8,"code":"unknown_tier","severity":"error","message":"..."}]}
//! ```
//!
//! A check holds where no problem is an error. The command line ends with the code 0 where it
//! holds, 1 where it does not, and 2 where its words are wrong.

use serde::Serialize;

use crate::problem::{Code, Problem, Severity};
use crate::registry::Snapshot;

/// The report of one check.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Report {
    /// How many files were read.
    pub files: usize,
    /// How many problems are errors.
    pub errors: usize,
    /// How many problems are warnings.
    pub warnings: usize,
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
        Self {
            files: snapshot.files(),
            errors,
            warnings: problems.len() - errors,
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
        text
    }

    /// The report as one line of JSON, with each hidden character of a text as its escape in JSON
    /// (`crate::problem::json`).
    pub fn json(&self) -> String {
        crate::problem::json(self)
    }
}
