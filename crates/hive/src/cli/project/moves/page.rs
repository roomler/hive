//! What the person reads of a project that moved or is gone, before they say that it is right.
//!
//! Every part of an entry stands in the lines, since the hash of a confirmation is of all of them: the place
//! that the project had with the pins above it, what the files say now, and the files that say it. The types
//! are taken apart without a rest, so a member that the contract gains does not compile until it is shown.
//!
//! A project of which a checkout names another project now stands in the list as well, though it has its place still.
//! The person confirms then that the checkout belongs to that other project, and not that this one moved, so it is said
//! so ([`is_left`]).

use hive_api::contract::project_moves::{
    MoveAccepted, MoveFile, Now, PinMatches, PinView, ProjectAbove, ProjectMove, ProjectPlace,
};
use hive_core::id::ProjectId;
use hive_core::placement::Tier;
use hive_tui::actions::rules::{Line, visible};

/// Why nothing is asked where no project can be confirmed.
pub const NOTHING_TO_CONFIRM: &str =
    "there is nothing here that could be confirmed. What stands above says what to mend first.";

fn says(text: impl Into<String>) -> Line {
    Line::Says(text.into())
}

/// Words of a file or of the person, each sign in sight.
pub fn words(text: &str) -> Line {
    Line::Words(visible(text))
}

/// The lines of `items`, with the command that a script gives at each where `for_scripts` says so.
pub fn of(items: &[ProjectMove], for_scripts: bool) -> Vec<Line> {
    let mut lines = Vec::new();
    for (at, entry) in items.iter().enumerate() {
        if at > 0 {
            lines.push(Line::Gap);
        }
        lines.push(says(format!("Project {}", at + 1)));
        project(entry, &mut lines);
        if for_scripts {
            closing(entry, &mut lines);
        }
    }
    lines
}

/// Whether the project of an entry has its place still, and checkouts of it wait alone that name another project now.
///
/// The contract has no member for it, and the files tell it. The entry shows the place of the other project then, as
/// the file of a checkout gives it or one of the home. Of a project that moved it is the place that a file of its own
/// names, and never one below the same projects.
fn is_left(entry: &ProjectMove) -> bool {
    let says = |path: &str| {
        entry
            .files
            .iter()
            .any(|file| file.project == Some(entry.project) && file.path.as_deref() == Some(path))
    };
    let mut named = entry.files.iter().filter_map(|file| file.project);
    let names_another = named.any(|named| named != entry.project);
    let above = |place: &ProjectPlace| -> Vec<ProjectId> {
        place.above.iter().map(|above| above.project).collect()
    };
    let kept = &entry.kept;
    match &entry.now {
        Now::Moved { place } => {
            names_another && (above(place) == above(kept) || !says(&place.path))
        }
        Now::Open => {
            // A project of which a file names the kept place, below projects that files declare, has that place.
            names_another && says(&kept.path) && kept.above.iter().all(|above| above.declared)
        }
        Now::Gone | Now::Other => false,
    }
}

fn project(entry: &ProjectMove, lines: &mut Vec<Line>) {
    let ProjectMove {
        project,
        kept,
        now,
        files,
        shown: _,
    } = entry;
    lines.push(words(&kept.path));
    lines.push(says(format!("Its id is {project}.")));
    let is_left = is_left(entry);
    lines.push(says(match now {
        Now::Moved { .. } if is_left => {
            "A CHECKOUT OF IT NAMES ANOTHER PROJECT NOW. The project itself has not moved. New work in each checkout that names that other one waits until you say that this is right."
        }
        Now::Moved { .. } => "IT MOVED. Its work waits until you say that this is right.",
        Now::Gone => {
            "NO FILE THAT HIVE READS NOW DECLARES IT: it is gone, or a checkout of it gives no answer, which stands at its file below. Its work waits until you say that it is gone."
        }
        Now::Open if is_left => {
            "A CHECKOUT OF IT NAMES ANOTHER PROJECT NOW. The project itself has not moved. New work in that checkout waits. The files do not agree on where that other project stands, or name a project above it that no file declares, and there is nothing to confirm before they are mended."
        }
        Now::Open => {
            "ITS FILES DO NOT AGREE on where it stands, or name a project above it that no file declares. Its work waits, and there is nothing to confirm before they are mended."
        }
        Now::Other => {
            "This build does not know what the files say of it. Its work waits. Run the hive of the daemon's version."
        }
    }));
    lines.push(Line::Gap);
    lines.push(says(if is_left {
        "THE PLACE OF THE PROJECT, WHICH IT KEEPS"
    } else {
        "THE PLACE THAT IT HAD"
    }));
    place(kept, lines);
    if let Now::Moved { place: now } = now {
        lines.push(Line::Gap);
        let (heading, work) = if is_left {
            ("THE PLACE OF THAT OTHER PROJECT", "new work there")
        } else {
            ("THE PLACE THAT THE FILES GIVE IT NOW", "its work")
        };
        lines.push(says(heading));
        place(now, lines);
        lost(kept, now, work, lines);
    } else if matches!(now, Now::Gone) {
        lines.push(Line::Gap);
        let another = files.iter().any(|file| file.project.is_some());
        lines.push(says(if another {
            "If you confirm it, the pins above hold no more for new work in its folders. Where a file below names another project, that work is placed as of that one."
        } else {
            "If you confirm it, the pins above hold no more for new work in its folders, which is placed as in any folder without a project file."
        }));
        lines.push(says(
            "A session that is filed under it already starts no more work until it ends.",
        ));
    }
    lines.push(Line::Gap);
    lines.push(says("THE FILES"));
    if files.is_empty() {
        lines.push(says("No file that Hive knows declared it last."));
    }
    for file in files {
        file_of(*project, file, lines);
    }
}

/// A place: its path, and each project above it with its pins.
fn place(place: &ProjectPlace, lines: &mut Vec<Line>) {
    let ProjectPlace { path, above } = place;
    lines.push(words(path));
    if above.is_empty() {
        lines.push(says("It stands below no other project."));
    }
    for one in above {
        let ProjectAbove {
            project,
            path,
            declared,
            pins,
        } = one;
        lines.push(says("Below the project"));
        lines.push(words(path));
        lines.push(says(format!("of the id {project}.")));
        if !declared {
            lines.push(says(
                "No file declares that one now, so its pins are not known.",
            ));
        } else if pins.is_empty() {
            lines.push(says("It has no pins."));
        }
        for one in pins {
            pin(one, lines);
        }
    }
}

/// The name of a tier, as a file writes it.
fn name(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// A pin, whole.
fn pin(pin: &PinView, lines: &mut Vec<Line>) {
    let PinView {
        rule,
        tier,
        harness,
        matches,
        ladder,
    } = pin;
    lines.push(says("Its pin"));
    lines.push(words(rule.as_str()));
    let ladder: Vec<&str> = ladder.iter().map(|tier| name(*tier)).collect();
    let ladder = if ladder.is_empty() {
        String::new()
    } else {
        format!(", then {} after a failed check", ladder.join(", "))
    };
    lines.push(says(format!("asks for the tier {}{ladder}", name(*tier))));
    if let Some(harness) = harness {
        lines.push(says("on the harness"));
        lines.push(words(harness.as_str()));
    }
    matched(matches, lines);
}

fn matched(matches: &PinMatches, lines: &mut Vec<Line>) {
    let PinMatches { role, kind, paths } = matches;
    if role.is_none() && kind.is_none() && paths.is_empty() {
        lines.push(says("for all work."));
        return;
    }
    if let Some(role) = role {
        lines.push(says("for work of the role"));
        lines.push(words(role.as_str()));
    }
    if let Some(kind) = kind {
        lines.push(says("for work of the kind"));
        lines.push(words(kind));
    }
    if !paths.is_empty() {
        lines.push(says("for work on a path that fits one of"));
        lines.extend(paths.iter().map(|path| words(path)));
    }
}

/// What the person gives up by the new place for `work`: the pins of the old one that no project above holds now.
fn lost(kept: &ProjectPlace, now: &ProjectPlace, work: &str, lines: &mut Vec<Line>) {
    let holds = |project, pin: &PinView| {
        (now.above.iter()).any(|above| above.project == project && above.pins.contains(pin))
    };
    let mut lost = Vec::new();
    let mut unknown = false;
    for above in &kept.above {
        let stays = now.above.iter().any(|one| one.project == above.project);
        unknown |= !above.declared && !stays;
        lost.extend((above.pins.iter()).filter(|pin| !holds(above.project, pin)));
    }
    lines.push(Line::Gap);
    if lost.is_empty() {
        lines.push(says(format!(
            "No pin that is known ends for {work} by this."
        )));
    } else {
        lines.push(says(format!(
            "IF YOU CONFIRM IT, THESE PINS HOLD NO MORE for {work}:"
        )));
        lines.extend(lost.into_iter().map(|pin| words(pin.rule.as_str())));
    }
    if unknown {
        lines.push(says(
            "A project above it had pins that nobody knows now, since no file declares it.",
        ));
    }
}

/// A file, and what it says now.
fn file_of(project: ProjectId, one: &MoveFile, lines: &mut Vec<Line>) {
    let MoveFile {
        file,
        project: declares,
        path,
    } = one;
    lines.push(words(file));
    match declares {
        None => lines.push(says(
            "declared the project, and is not there or does not load now.",
        )),
        Some(id) => {
            lines.push(says(if *id == project {
                "declares the project, at".to_owned()
            } else {
                format!("declares another one now, of the id {id}, at")
            }));
            lines.push(words(path.as_deref().unwrap_or_default()));
        }
    }
}

/// What stands under a project where nothing is confirmed yet.
fn closing(entry: &ProjectMove, lines: &mut Vec<Line>) {
    if super::confirmation(entry).is_none() {
        return;
    }
    lines.push(Line::Gap);
    lines.push(says(
        "To confirm it: hive project moves --confirm. For a script, which is not asked, the command that names what you read here:",
    ));
    // Behind the mark, so that it is broken where the terminal is narrow and stands apart from Hive's words.
    lines.push(words(&format!(
        "hive project moves {} --confirm --shown {}",
        entry.project,
        entry.shown.as_str()
    )));
}

/// The lines that belong to the question, `left` being the projects that a yes does not confirm.
pub fn beside(left: usize) -> Vec<Line> {
    if left == 0 {
        return Vec::new();
    }
    vec![says(format!(
        "{left} of these projects cannot be confirmed as they stand, and wait after this as well."
    ))]
}

/// What was confirmed of `entry`, as it was shown.
pub fn confirmed(accepted: &MoveAccepted, entry: Option<&ProjectMove>) -> Vec<Line> {
    let MoveAccepted {
        command: _,
        project,
        path,
    } = accepted;
    let is_left = entry.is_some_and(is_left);
    let is_shared = |path: &str| {
        let now = entry.map(|entry| &entry.now);
        matches!(now, Some(Now::Moved { place }) if place.path == path)
    };
    match path {
        Some(path) if is_left => {
            let mut lines = vec![
                says(format!(
                    "Each checkout that names the other project belongs to that one now, and new work there waits no more for that. The project {project} keeps its place, at"
                )),
                words(path),
            ];
            if is_shared(path) {
                lines.push(says(
                    "Both projects stand at one path now: where two clones say so, new work in both waits until one has another name.",
                ));
            }
            lines
        }
        Some(path) => vec![
            says(format!(
                "The project {project} moved, and its work waits no more for that. It stands at"
            )),
            words(path),
        ],
        None => vec![says(format!("The project {project} is gone."))],
    }
}
