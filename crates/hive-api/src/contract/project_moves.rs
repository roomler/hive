//! The projects that moved or are gone, and the word of the person that it is right
//! (`docs/concepts/router.md`).
//!
//! Which projects stand above a project is what project files say, and the pins of those projects hold for
//! its work. A session can write the project file of its own checkout. So the server keeps the place that
//! each project had: the first one on which the files agreed. While no loaded file gives the project that
//! place, no work of it is launched by the router's rules, until the files say again what they said or the
//! person says that the new place is right, or that the project is gone.
//!
//! - `GET /v1/project-moves`: `project-moves.list`, each project that waits so, with the place that it had, what the files
//!   say now, and the pins that hold in each.
//! - `POST /v1/project-moves`: `project-moves.confirm`, a command of [`crate::contract::command`] by which the person says
//!   it of one project.
//!
//! What is confirmed is what was shown: the command names the hash of the entry ([`ProjectMove::shown`]),
//! and the server reads the files again before it takes it. Where they say something else by then, where the
//! pins are others, or where the project waits no more, it is `409 command_conflict`. A project whose files
//! do not agree on a place ([`Now::Open`]) has nothing that could be confirmed: its files are mended first,
//! and the command is `422 command_refused`, as one that says `moved` of a project that is gone is, or
//! `gone` of one that a file declares.
//!
//! **It is the person's alone**, as the confirmation of the standing rules is: a command that a process of
//! a session sends is `422 command_refused` (`docs/concepts/needs-you.md`, Whose an answer is).
//!
//! **No event records it.** The home keeps the places beside its checkouts and not in the log, so the answer
//! of this command names none ([`MoveAccepted`]). It is taken once all the same: the server keeps the
//! answers to its last hundred commands of this route by their ids, over a restart too. One that is sent
//! again later is judged by its hash like any other, and moves nothing twice.
//!
//! The resource is of phase 2. A server that does not serve it answers both routes `501 not_built`, and
//! `GET /v1/installation` does not name it under `serves`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use hive_core::body::BodyRef;
use hive_core::id::ProjectId;
use hive_core::name::{HarnessName, RoleName, RuleName};
use hive_core::placement::Tier;
use hive_core::time::Timestamp;

use super::cursor::AnyUuid;

/// The projects of which no loaded file gives the place that they had: `GET /v1/project-moves`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MovePage {
    /// The time of the answer.
    pub at: Timestamp,
    /// The projects, in the order of the paths that they had. A project below one that moved has moved as
    /// well, and is an entry of its own.
    pub items: Vec<ProjectMove>,
}

/// A project that waits for the word of the person.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMove {
    /// The project.
    pub project: ProjectId,
    /// The place that it had, which the server keeps.
    pub kept: ProjectPlace,
    /// What the files say now.
    pub now: Now,
    /// The files that say so, in the order of their paths: each that declares the project, and the project
    /// file of each checkout that declared it before.
    pub files: Vec<MoveFile>,
    /// What `project-moves.confirm` takes: the hash of everything else of this entry
    /// ([`ProjectMove::reference`]). A client sends it as it came.
    pub shown: BodyRef,
}

/// A place of a project: the projects above it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProjectPlace {
    /// The path of the project there, its name last.
    pub path: String,
    /// The projects above it, the nearest first. None at the top.
    pub above: Vec<ProjectAbove>,
}

/// A project above another one.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ProjectAbove {
    /// The project.
    pub project: ProjectId,
    /// Its path there.
    pub path: String,
    /// Whether a loaded file declares it now. The pins of one that no file declares are not known, so
    /// `pins` is empty then and says nothing.
    pub declared: bool,
    /// The pins of its router files, which hold for the work below it, in the order in which they are
    /// asked. The pins of the installation and of the project itself hold in every place, and are not
    /// named.
    pub pins: Vec<PinView>,
}

/// A rule of a router file that holds for all work below its project.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PinView {
    /// The name of the rule.
    pub rule: RuleName,
    /// The tier that it gives.
    pub tier: Tier,
    /// The harness that it names, or `null` where it names none.
    pub harness: Option<HarnessName>,
    /// The work that it matches.
    pub matches: PinMatches,
    /// Its ladder: the tiers to try after a failed check, one after the other.
    pub ladder: Vec<Tier>,
}

/// The work that a pin matches: that which fits each of the three. The text by which a file says why the
/// pin is there decides nothing, and is not given.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct PinMatches {
    /// The role, or `null` for every role.
    pub role: Option<RoleName>,
    /// The kind of task, or `null` for every kind.
    pub kind: Option<String>,
    /// The patterns of paths, one of which has to fit. None for all work.
    pub paths: Vec<String>,
}

/// What the files say of a project that has not the place that it had. Serialised with its `kind`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Now {
    /// Every file that declares it gives it this other place. The person can say `moved`.
    Moved {
        /// The place.
        place: ProjectPlace,
    },
    /// No loaded file declares it. The person can say `gone`.
    Gone,
    /// Files declare it and do not agree on a place, or name a parent that no file declares. The person
    /// mends them.
    Open,
    /// Something that this build does not know, from a later revision. A client confirms nothing then.
    #[serde(other)]
    Other,
}

/// A project file that says where a project stands, or that said it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MoveFile {
    /// The file.
    pub file: String,
    /// The project that it declares now, or `null` where it does not stand there or does not load.
    pub project: Option<ProjectId>,
    /// The path that it gives that project, or `null` as `project` is.
    pub path: Option<String>,
}

impl ProjectMove {
    /// An entry of these parts, with the hash of what it shows.
    pub fn new(project: ProjectId, kept: ProjectPlace, now: Now, files: Vec<MoveFile>) -> Self {
        let shown = hash(project, &kept, &now, &files);
        Self {
            project,
            kept,
            now,
            files,
            shown,
        }
    }

    /// The hash of what this entry shows: of `project`, `kept`, `now` and `files` in this order, as one
    /// line of JSON.
    pub fn reference(&self) -> BodyRef {
        hash(self.project, &self.kept, &self.now, &self.files)
    }
}

fn hash(project: ProjectId, kept: &ProjectPlace, now: &Now, files: &[MoveFile]) -> BodyRef {
    let text = serde_json::to_string(&(project, kept, now, files))
        .unwrap_or_else(|_| unreachable!("an entry is written as JSON"));
    let digits: String = (Sha256::digest(text).iter())
        .map(|byte| format!("{byte:02x}"))
        .collect();
    BodyRef::try_from(format!("sha256:{digits}"))
        .unwrap_or_else(|_| unreachable!("a hash is a reference"))
}

/// The body of `POST /v1/project-moves`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmMove {
    /// The project.
    pub project: ProjectId,
    /// The hash of the entry that the person was shown, [`ProjectMove::shown`].
    pub shown: BodyRef,
    /// What the person says of it.
    pub said: SaidOfMove,
}

/// What the person says of a project that has not the place that it had. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SaidOfMove {
    /// It moved: the place that the files give it now is the one that the server keeps from here on.
    Moved,
    /// It is gone: the server keeps no place of it any more. The first place on which files agree is kept
    /// again where one declares it later.
    Gone,
}

/// The answer to `project-moves.confirm`, `202`. It names no event, since none records the command (the module doc).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct MoveAccepted {
    /// The id of the command, as its header named it.
    pub command: AnyUuid,
    /// The project.
    pub project: ProjectId,
    /// The path of the place that the server keeps now, or `null` where the project was let go.
    pub path: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn entry(now: serde_json::Value) -> ProjectMove {
        let id = |digit: u8| -> ProjectId {
            (format!("019af463-8f9b-700{digit}-8203-040506070809").parse()).expect("an id")
        };
        let place = json!({
            "path": "clients/shop",
            "above": [{"project": id(1), "path": "clients", "declared": true,
                "pins": [{"rule": "reviews", "tier": "fast", "harness": "claude-code",
                    "matches": {"role": "reviewer", "kind": "review", "paths": ["src/**"]},
                    "ladder": ["deep"]}]}],
        });
        let files = json!([{"file": "/srv/work/shop/.hive/project.toml", "project": id(2), "path": "shop"}]);
        let read = |value| serde_json::from_value(value).expect("a part of an entry");
        ProjectMove::new(
            id(2),
            serde_json::from_value(place).expect("a place"),
            read(now),
            serde_json::from_value(files).expect("the files"),
        )
    }

    /// The hash is that of what the entry shows, and any part that is another one gives another hash.
    #[test]
    fn the_hash_of_an_entry_is_of_everything_that_it_shows() {
        let top = json!({"kind": "moved", "place": {"path": "shop", "above": []}});
        let shown = entry(top.clone());
        assert_eq!(shown.reference(), shown.shown);
        assert_eq!(entry(top).shown, shown.shown);
        let mut others = vec![
            entry(json!({"kind": "gone"})),
            entry(json!({"kind": "open"})),
        ];
        for change in [
            |one: &mut ProjectMove| one.kept.path.push('s'),
            |one: &mut ProjectMove| one.kept.above[0].pins.clear(),
            |one: &mut ProjectMove| one.kept.above[0].pins[0].tier = Tier::Deep,
            |one: &mut ProjectMove| one.kept.above[0].pins[0].harness = None,
            |one: &mut ProjectMove| one.kept.above[0].pins[0].matches.role = None,
            |one: &mut ProjectMove| one.kept.above[0].pins[0].matches.kind = None,
            |one: &mut ProjectMove| one.kept.above[0].pins[0].matches.paths.clear(),
            |one: &mut ProjectMove| one.kept.above[0].pins[0].ladder.clear(),
            |one: &mut ProjectMove| one.kept.above[0].declared = false,
            |one: &mut ProjectMove| one.files[0].path = None,
            |one: &mut ProjectMove| one.project = one.kept.above[0].project,
        ] {
            let mut other = shown.clone();
            change(&mut other);
            others.push(other);
        }
        for other in others {
            assert_ne!(other.reference(), shown.shown, "{other:?}");
        }
    }

    #[test]
    fn a_later_kind_reads_as_other_and_a_confirmation_takes_no_other_word() {
        assert_eq!(entry(json!({"kind": "split", "into": 2})).now, Now::Other);
        let body = |said: &str| {
            let shown = entry(json!({"kind": "gone"}));
            let body = json!({"project": shown.project, "shown": shown.shown, "said": said});
            serde_json::from_value::<ConfirmMove>(body)
        };
        assert_eq!(body("gone").expect("a body").said, SaidOfMove::Gone);
        assert_eq!(body("moved").expect("a body").said, SaidOfMove::Moved);
        assert!(
            body("perhaps").is_err(),
            "a word that is neither is no body of the route"
        );
    }
}
