//! What the person reads of a proposal. The words of a file, of a finding and of a project stand behind `| `,
//! each sign of them in sight, so none of them looks like a line of Hive's.

use std::collections::BTreeMap;

use hive_api::contract::inbox::Words;
use hive_api::contract::proposals::{
    Accepting, AfterMeasure, DecisionView, Maker, MeasureView, ProposalFinding, ProposalView,
    ProposalWhole, ShareView,
};
use hive_api::contract::views::CostSum;
use hive_core::cost::Count;
use hive_core::finding::ProposalVerdict;
use hive_core::id::{ExternalId, ProjectId};
use hive_core::name::RuleName;
use hive_tui::actions::rules::{Line, visible};

use crate::cli::out::figure::money;

/// The projects by their ids, each with its path.
pub(super) type Projects = BTreeMap<ProjectId, String>;

pub(super) fn says(text: impl Into<String>) -> Line {
    Line::Says(text.into())
}

pub(super) fn words(text: &str) -> Line {
    Line::Words(visible(text))
}

/// The lines of a text of the log, each one behind its mark.
fn text(text: Option<&Words>, lines: &mut Vec<Line>) {
    let Some(text) = text else {
        lines.push(says("Its words were removed after their time."));
        return;
    };
    lines.extend(text.text.lines().map(words));
    if text.cut {
        lines.push(says("It goes on past what is shown here."));
    }
}

/// The proposals of a list.
pub(super) fn listed(items: &[ProposalView], projects: &Projects) -> Vec<Line> {
    let mut lines = Vec::new();
    for (at, one) in items.iter().enumerate() {
        if at > 0 {
            lines.push(Line::Gap);
        }
        lines.push(says(format!("Proposal {}", at + 1)));
        of(one, projects, &mut lines);
        lines.push(says(format!(
            "To read it: hive proposals show {}",
            one.proposal
        )));
    }
    lines
}

/// What a list says of those that wait and that it left out, where there is one.
pub(super) fn left_out(count: u64) -> Option<Line> {
    let which = match count {
        0 => return None,
        1 => "1 more waits that can be accepted no more: its file is another one now.".to_owned(),
        more => format!(
            "{more} more wait that can be accepted no more: their files are other ones now."
        ),
    };
    Some(says(format!(
        "{which} The next pass proposes anew what still holds."
    )))
}

/// Which file a proposal changes, who made it and when, and what became of it.
fn of(one: &ProposalView, projects: &Projects, lines: &mut Vec<Line>) {
    match &one.file {
        Some(file) => lines.push(words(file)),
        None => lines.push(says("Its diff was removed after its time.")),
    }
    match one.project {
        Some(project) => {
            lines.push(says("of the project"));
            let path = projects.get(&project);
            lines.push(words(path.unwrap_or(&project.to_string())));
        }
        None => lines.push(says("your own, which every session carries.")),
    }
    lines.push(says(format!(
        "Made on {} by {}.",
        day(&one.made_at.to_string()),
        maker(one.maker, one.rule.as_ref())
    )));
    if let Some(saving) = one.saving_per_day {
        lines.push(says(format!(
            "It is expected to save {} a day.",
            money(&CostSum {
                money: saving,
                unpriced: Count::ZERO
            })
        )));
    }
    if let Some(reverts) = one.reverts {
        lines.push(says(format!(
            "It takes back the proposal {reverts}, which you accepted."
        )));
    }
    if let Some(decision) = &one.decision {
        decided(decision, lines);
    }
    if let Some(rose) = one.rose.as_ref().filter(|rose| !rose.is_empty()) {
        let what: Vec<&str> = rose.iter().map(|one| risen(*one)).collect();
        lines.push(says(format!("SINCE THEN {}.", what.join(", AND "))));
    }
}

/// What a measure that rose says, in a line that stands out.
fn risen(measure: AfterMeasure) -> &'static str {
    match measure {
        AfterMeasure::FailedCalls => "MORE CALLS OF TOOLS FAILED",
        AfterMeasure::FailedRuns => "MORE RUNS FAILED",
        AfterMeasure::EscalatedRuns => "MORE RUNS NEEDED A HIGHER TIER",
        AfterMeasure::Other => "SOMETHING ROSE THAT THIS BUILD DOES NOT KNOW",
    }
}

/// What became of the sessions after a change that was accepted.
fn after(one: &ProposalWhole, lines: &mut Vec<Line>) {
    lines.extend([Line::Gap, says("SINCE YOU ACCEPTED IT")]);
    let Some(after) = &one.after else {
        lines.push(says(
            "No session is known to have started with the new text yet.",
        ));
        return;
    };
    let (new, old) = (after.after.get(), after.before.get());
    let sessions = if new == 1 { "session" } else { "sessions" };
    lines.push(says(format!(
        "{new} {sessions} started with the new text, and {old} with the old one."
    )));
    let unknown = after.unknown.get();
    if unknown > 0 {
        lines.push(says(format!(
            "{unknown} more of the project from before are not counted: nobody can say in which repository they ran."
        )));
    }
    for MeasureView {
        measure,
        before,
        after,
        rose,
    } in &after.measures
    {
        let what = match measure {
            AfterMeasure::FailedCalls => "Calls of tools that failed",
            AfterMeasure::FailedRuns => "Runs that failed or were given up",
            AfterMeasure::EscalatedRuns => "Runs with a retry at a higher tier",
            AfterMeasure::Other => "Something that this build does not know",
        };
        let share = |share: &ShareView| format!("{} of {}", share.hits.get(), share.of.get());
        let (new, old) = (share(after), share(before));
        let rise = match rose {
            Some(true) => "THAT IS A RISE.",
            Some(false) => "That is no rise.",
            None => "It takes 20 on each side to say whether that is a rise.",
        };
        lines.push(says(format!(
            "{what}: {new}, and {old} with the old text. {rise}"
        )));
    }
    if !after.measures.iter().any(|one| one.rose == Some(true)) {
        return;
    }
    lines.push(says(
        "A rise is a reason to look and no proof: something else may have changed in the same days, as by another proposal that you accepted then.",
    ));
    let decision = one.proposal.decision.as_ref();
    let commit = decision.and_then(|one| one.commit.as_ref());
    // It goes into a shell, so it is told as the id of a commit or not at all.
    let is_id = |id: &&ExternalId| id.as_str().bytes().all(|byte| byte.is_ascii_hexdigit());
    if let Some(commit) = commit.filter(is_id) {
        lines.push(says("To take the change back, in its repository:"));
        lines.push(words(&format!("git revert {commit}")));
    } else {
        lines.push(says(
            "To take the change back, turn its diff round: put the lines with a minus back into the file, and take those with a plus out.",
        ));
    }
}

/// What the person decided.
pub(super) fn decided(decision: &DecisionView, lines: &mut Vec<Line>) {
    let on = day(&decision.at.to_string()).to_owned();
    lines.push(says(match decision.verdict {
        ProposalVerdict::Rejected => format!("You rejected it on {on}."),
        _ => format!("You accepted it on {on}."),
    }));
    if let Some(commit) = &decision.commit {
        lines.push(says("The change is the commit"));
        lines.push(words(commit.as_str()));
    }
}

/// The day of a time.
pub(super) fn day(at: &str) -> &str {
    at.split('T').next().unwrap_or(at)
}

fn maker(maker: Maker, rule: Option<&RuleName>) -> String {
    match (maker, rule) {
        (Maker::Rule, Some(rule)) => format!("the rule {}", visible(rule.as_str())),
        (Maker::Rule, None) => "a rule".to_owned(),
        (Maker::Diagnosis, _) => "the diagnosis".to_owned(),
        (Maker::Unknown | Maker::Other, _) => "a maker that is not known here".to_owned(),
    }
}

/// One proposal whole, with the commands for it where it waits and `for_commands` says so.
pub(super) fn whole(one: &ProposalWhole, projects: &Projects, for_commands: bool) -> Vec<Line> {
    let mut lines = vec![says(format!("Proposal {}", one.proposal.proposal))];
    of(&one.proposal, projects, &mut lines);
    lines.extend([Line::Gap, says("WHAT WAS FOUND")]);
    for ProposalFinding {
        finding: _,
        maker: by,
        rule,
        statement,
    } in &one.findings
    {
        lines.push(says(format!("By {}:", maker(*by, rule.as_ref()))));
        text(statement.as_ref(), &mut lines);
    }
    lines.extend([Line::Gap, says("THE CHANGE")]);
    text(one.diff.as_ref(), &mut lines);
    lines.extend([Line::Gap, says("WHAT IT IS TO DO")]);
    text(one.effect.as_ref(), &mut lines);
    if let Some(decision) = &one.proposal.decision {
        if decision.verdict != ProposalVerdict::Rejected {
            after(one, &mut lines);
        }
        return lines;
    }
    lines.extend([Line::Gap, says("IF YOU ACCEPT IT")]);
    match &one.accepting {
        Some(Accepting::Commit {
            workspace: _,
            repository,
            branch,
            files,
        }) => {
            lines.push(says("Hive makes one commit on the branch"));
            lines.push(words(branch));
            lines.push(says("in the repository"));
            lines.push(words(repository));
            lines.push(says("and changes in it"));
            lines.extend(files.iter().map(|file| words(file)));
        }
        Some(Accepting::File { file }) => {
            lines.push(says("Hive writes this file, which lies in no repository:"));
            lines.push(words(file));
        }
        Some(Accepting::Other) => lines.push(says(
            "This build does not know what happens then. Run the hive of the daemon's version.",
        )),
        None => lines.push(says("Nothing happens: it cannot be accepted here.")),
    }
    if let Some(blocked) = &one.blocked {
        lines.push(says("IT CANNOT BE ACCEPTED AS THINGS STAND:"));
        lines.push(words(&blocked.why));
    }
    if for_commands {
        let id = one.proposal.proposal;
        lines.push(Line::Gap);
        if one.blocked.is_none() && one.accepting.is_some() {
            lines.push(says(format!("To accept it: hive proposals accept {id}")));
        }
        lines.push(says(format!("To reject it: hive proposals reject {id}")));
    }
    lines
}
