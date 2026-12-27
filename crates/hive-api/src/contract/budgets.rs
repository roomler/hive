//! The command that sets a budget (`docs/concepts/cost.md`).
//!
//! `POST /v1/budgets` is a command of [`crate::contract::command`], recorded as `budget.set`: the
//! person sets the budget of a run, a project or an account, changes its cap, or takes it away.
//!
//! - **It is the person's alone.** A command that a process of a session sends, or a process below
//!   one at any depth, is `422 command_refused`, as an answer to an item of the inbox is
//!   (`docs/concepts/needs-you.md`, Whose an answer is), and nothing is written: an agent never
//!   raises the cap that holds it. An answer is also refused while the process of the session that
//!   asked is not known. No session asks for a budget, so here that is said of each running session
//!   that the budget holds or may hold, as one whose run or account is not known. All of it holds
//!   whatever the setting [`steer`](crate::contract::launch::SETTING) says, which the command does
//!   not need on.
//! - **The budgets of commands and of files stand beside each other**, and none replaces another. A
//!   command that raises a cap, or takes one away, frees nothing that another cap still holds, so its
//!   answer names every other cap that holds all the work of the place ([`BudgetAccepted::binds`]),
//!   whatever is left of it at that moment: what is left changes with each request, and a cap for a
//!   day says nothing beside one for a whole run. A cap that holds a part of that work alone is not
//!   named, and may still refuse that part. What nobody could ask for a cap on all of it is said as
//!   well ([`BudgetAccepted::unweighed`]).
//! - **The last command holds.** A command names no budget that it saw, so of two that set the budget
//!   of one place the later one stands, whoever sent it.
//! - **What a later revision can add** is a value of each list of this page: a unit or a place of the
//!   command, and of the answer a unit, a place, a time over which a cap counts, where one stands and
//!   what could not be asked. For that the answer has a unit and a place of its own and not those of
//!   the events, and an older client reads a new value there as one that it does not know. A cap stays
//!   a whole number of its unit, as the event `budget.set` records it.
//! - A place whose id names nothing is `404 not_found`. A body that leaves `cap` out is
//!   `400 bad_body`, so that no budget is taken away by a field that was forgotten.
//!
//! The resource is of phase 2. Its route is in the table, and a server that does not serve it,
//! which `GET /v1/installation` then does not name under `serves`, answers it `501 not_built`
//! ([`crate::contract::resource::Resource::built`]).

use core::fmt;

use schemars::{JsonSchema, Schema};
use serde::de::value::MapAccessDeserializer;
use serde::de::{IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use hive_core::cost::Money;
use hive_core::id::{AccountId, ProjectId, RunId};

use super::command::Accepted;

/// The place of a budget that a command sets.
///
/// Serialised with its kind: `{"kind":"run","run":"<id>"}`, `{"kind":"project","project":"<id>"}` or
/// `{"kind":"account","account":"<id>"}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BudgetOf {
    /// A run with every run below it, over its whole life. One that has ended may be given a budget as
    /// well, since it may be resumed.
    Run {
        /// The run.
        run: RunId,
    },
    /// A project with every project below it, on each day in the zone of the installation.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// An account of the person's list, on each day in the zone of the installation. On one by
    /// subscription the money is what the same work costs at the list prices of the API, which nobody
    /// is billed: the cap holds new work by that, and the windows of the provider stop work beside it.
    Account {
        /// The account.
        account: AccountId,
    },
}

/// What the cap of a command counts. Serialised as its name, `"money"`. No answer holds it: what an
/// answer says is [`CapUnit`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SetUnit {
    /// API-equivalent money at list prices, in micro-dollars, as a cost of the record is.
    Money,
}

/// `POST /v1/budgets`: set the budget of a place, change its cap, or take it away. The command that
/// records it as `budget.set`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = cap_is_said)]
pub struct BudgetBody {
    /// The place of the budget.
    #[serde(deserialize_with = "object")]
    pub place: BudgetOf,
    /// The most that the place may spend, over the run or on each day, a whole number of `unit`. `0`
    /// holds all new work: it is no way to say that there is no budget. `null` takes away the budget
    /// that a command set, and is taken as well, and changes nothing, where none did. It is always
    /// said.
    #[serde(deserialize_with = "said")]
    pub cap: Option<Money>,
    /// What the cap counts.
    #[serde(deserialize_with = "word")]
    pub unit: SetUnit,
}

/// Reads the place from an object alone: a reader of Rust takes the list of its values as well, as
/// [`read_body`](super::door::read_body) says of a whole body.
fn object<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BudgetOf, D::Error> {
    struct Place;

    impl<'de> Visitor<'de> for Place {
        type Value = BudgetOf;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("the place of a budget, an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<BudgetOf, A::Error> {
            BudgetOf::deserialize(MapAccessDeserializer::new(map))
        }
    }

    deserializer.deserialize_map(Place)
}

/// Reads the unit from its name alone: a reader of Rust takes an object of that name as well.
fn word<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SetUnit, D::Error> {
    let name = String::deserialize(deserializer)?;
    SetUnit::deserialize(name.into_deserializer())
}

/// Reads a cap that stands in the body, `null` as well. A field that a reader of its own reads has no
/// value where it is left out, so a body without it is refused.
fn said<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Money>, D::Error> {
    Option::deserialize(deserializer)
}

/// States in the schema that the cap is always said, as [`said`] reads it.
fn cap_is_said(schema: &mut Schema) {
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.push("cap".into());
    }
}

/// The answer to the command that the server took: what every command is answered with, and what
/// else holds all the work of the place.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct BudgetAccepted {
    /// What every command is answered with.
    #[serde(flatten)]
    pub accepted: Accepted,
    /// Every other cap that holds all the work of the place, whatever is left of it now: those of the
    /// place itself first and then those above it, the nearest first. The budget that this command set
    /// is none of them. Where this and `unweighed` are both empty, no other cap holds all of that work.
    ///
    /// A cap that holds a part of the work alone is not named, and may still refuse that part. For a
    /// project that is the one of a project or a run below it, the one that a project's file sets for
    /// each run (`budget_per_run_usd`), and the one of an account that some of the work runs on. For a
    /// run it is the one of a run below it and the one of such an account, also where all of its work
    /// so far ran on that account. For an account it is the one of each project and run that has work
    /// on it.
    pub binds: Vec<StillBinds>,
    /// What nobody could ask for a cap that holds all the work, each once, so that `binds` may leave one
    /// out. Empty where everything could be asked.
    pub unweighed: Vec<Unasked>,
}

/// Another cap that holds all the work of a place.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct StillBinds {
    /// Its place.
    pub place: CapPlace,
    /// The cap, a whole number of `unit`. It says nothing to a client that does not know the unit.
    pub cap: Money,
    /// What it counts.
    pub unit: CapUnit,
    /// The time over which it counts.
    pub per: CapPer,
    /// Where it stands, and so where the person changes it. It is always said.
    pub stands: CapStands,
}

/// The place of a cap that an answer names. Serialised with its kind, as the command names a place
/// ([`BudgetOf`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapPlace {
    /// A run with every run below it.
    Run {
        /// The run.
        run: RunId,
    },
    /// A project with every project below it.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// An account of the person's list.
    Account {
        /// The account.
        account: AccountId,
    },
    /// A place that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What a cap that an answer names counts. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapUnit {
    /// API-equivalent money at list prices, in micro-dollars, as a cost of the record is.
    Money,
    /// A unit that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The time over which a cap counts. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapPer {
    /// The whole life of a run.
    Run,
    /// Each day in the zone of the installation.
    Day,
    /// A time that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// Where a cap stands. Serialised with its kind: `{"kind":"command"}`,
/// `{"kind":"project_file","file":"acme/.hive/project.toml"}` or
/// `{"kind":"accounts_file","file":"<its path>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CapStands {
    /// A command set it, and another changes it.
    Command {},
    /// It stands in the file of a project.
    ProjectFile {
        /// The file, as the registry shows it.
        file: String,
    },
    /// It stands in the file of the person's accounts.
    AccountsFile {
        /// The file, as the registry shows it.
        file: String,
    },
    /// A place that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What nobody could ask for a cap that may hold all the work of a place. Serialised with its kind:
/// `{"kind":"project_file","file":"acme/.hive/project.toml"}`,
/// `{"kind":"project_above","file":"acme/.hive/project.toml"}`,
/// `{"kind":"accounts_file","file":"<its path>"}`, `{"kind":"run_above"}`,
/// `{"kind":"run_folder","run":"<id>"}` or `{"kind":"project_unknown","project":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unasked {
    /// The file of a project never read, so no reading of it is kept, and that project holds the work or
    /// may hold it. Until the file is mended Hive may launch no new work of the place at the level
    /// `enforce` at all.
    ProjectFile {
        /// The file, as the registry shows it.
        file: String,
    },
    /// The file of a project reads, and which projects stand above that one is not known: no file
    /// declares the parent that this one names, or another file gives the project another name or
    /// another parent, or gives its place to another project. Until the files agree Hive may launch no
    /// new work of the place at the level `enforce` at all.
    ProjectAbove {
        /// The file, as the registry shows it.
        file: String,
    },
    /// The file of the person's accounts never read, so no reading of it is kept.
    AccountsFile {
        /// The file, as the registry shows it.
        file: String,
    },
    /// A run above the place is not known, and so no budget of it.
    RunAbove {},
    /// The folder of a run was not asked for its project files yet, or not at all: the daemon is at it still, nobody
    /// knows the folder, the rules in force ask for no folder, or it lies on a drive that is away. A file there, or in the main checkout
    /// beside it, may declare any project and set a cap on it. Where that is so of several runs the answer
    /// may name one of them for all.
    RunFolder {
        /// The run.
        run: RunId,
    },
    /// Neither a file nor the project tree gives a project that holds the work, which the log alone names. So
    /// what stands above it is not known, and no cap of its file.
    ProjectUnknown {
        /// The project.
        project: ProjectId,
    },
    /// Something that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::contract::error::ErrorCode;
    use crate::contract::routes::route;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";

    fn read(body: Value) -> Result<BudgetBody, serde_json::Error> {
        serde_json::from_value(body)
    }

    #[test]
    fn a_budget_is_set_changed_and_taken_away_at_each_place() {
        for kind in ["run", "project", "account"] {
            for cap in [json!(250_000_000), json!(0), Value::Null] {
                let mut place = json!({ "kind": kind });
                place[kind] = json!(ID);
                let body = json!({ "place": place, "cap": cap, "unit": "money" });
                let read = read(body.clone()).unwrap_or_else(|why| panic!("{body}: {why}"));
                assert_eq!(read.cap.is_none(), cap.is_null(), "{body}");
                let written = serde_json::to_value(read).expect("a body writes as JSON");
                assert_eq!(written, body);
            }
        }
    }

    #[test]
    fn a_body_that_leaves_the_cap_out_is_refused_and_the_document_says_so() {
        let place = json!({ "kind": "run", "run": ID });
        let without = json!({ "place": place, "unit": "money" });
        let why = read(without).expect_err("a budget is taken away by `null` and by nothing else");
        assert!(why.to_string().contains("missing field `cap`"), "{why}");
        let schema = schemars::schema_for!(BudgetBody);
        let mut required: Vec<&str> = schema.as_value()["required"]
            .as_array()
            .expect("the body has fields that are always said")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        required.sort_unstable();
        assert_eq!(required, ["cap", "place", "unit"]);
    }

    /// The body names the place, so an id that names nothing is an answer of this route and not of a
    /// path that no route has, which the document says of each route.
    #[test]
    fn the_command_lists_what_an_unknown_place_and_a_sender_that_is_no_person_are_answered() {
        let route = route("budgets.set").expect("the route of the budgets");
        for code in [ErrorCode::NotFound, ErrorCode::CommandRefused] {
            assert!(route.errors.contains(&code), "{code:?}");
        }
    }

    /// What a reader of Rust takes beside the one form that the document says, and what stands twice.
    #[test]
    fn a_place_is_an_object_and_a_unit_a_word() {
        let run = format!(r#"{{"kind":"run","run":"{ID}"}}"#);
        let body = |place: &str, unit: &str| {
            let body = format!(r#"{{"place":{place},"cap":1,"unit":{unit}}}"#);
            serde_json::from_str::<BudgetBody>(&body)
        };
        assert!(
            body(&run, r#""money""#).is_ok(),
            "the form that the document says is read"
        );
        for place in [
            format!(r#"["run","{ID}"]"#),
            format!(r#"{{"kind":"run","kind":"project","run":"{ID}"}}"#),
            format!(r#"{{"kind":"run","run":"{ID}","run":"{ID}"}}"#),
            format!(r#""{ID}""#),
            "null".to_owned(),
        ] {
            assert!(body(&place, r#""money""#).is_err(), "{place}");
        }
        for unit in [r#"{"money":null}"#, r#"["money"]"#, "null", "0"] {
            assert!(body(&run, unit).is_err(), "{unit}");
        }
    }

    #[test]
    fn a_body_that_no_budget_has_is_refused() {
        let run = json!({ "kind": "run", "run": ID });
        for body in [
            json!({ "place": run, "cap": -1, "unit": "money" }),
            json!({ "place": run, "cap": 1.5, "unit": "money" }),
            json!({ "place": run, "cap": "250", "unit": "money" }),
            json!({ "place": run, "cap": 1, "unit": "tokens" }),
            json!({ "place": run, "cap": 1 }),
            json!({ "cap": 1, "unit": "money" }),
            json!({ "place": { "kind": "run" }, "cap": 1, "unit": "money" }),
            json!({ "place": { "kind": "run", "project": ID }, "cap": 1, "unit": "money" }),
            json!({ "place": { "kind": "day" }, "cap": 1, "unit": "money" }),
            // Who sets it is the actor of the credential, and the body never says it.
            json!({ "place": run, "cap": 1, "unit": "money", "actor": "person" }),
        ] {
            assert!(read(body.clone()).is_err(), "{body} is read");
        }
    }

    /// An answer of the server: two other caps of the run itself and one of its project.
    fn answer() -> Value {
        let run = json!({ "kind": "run", "run": ID });
        let project = json!({ "kind": "project", "project": ID });
        let file = json!({ "kind": "project_file", "file": "acme/.hive/project.toml" });
        json!({
            "command": ID,
            "event": "019af463-8f9b-7007-8203-040506070809",
            "cursor": "m1.ab.9",
            "binds": [
                { "place": run, "cap": 40_000_000, "unit": "money", "per": "run", "stands": file },
                { "place": project, "cap": 0, "unit": "money", "per": "day", "stands": file },
                {
                    "place": project,
                    "cap": 90_000_000,
                    "unit": "money",
                    "per": "day",
                    "stands": { "kind": "command" },
                },
            ],
            "unweighed": [
                { "kind": "project_file", "file": "group/.hive/project.toml" },
                { "kind": "run_above" },
                { "kind": "project_above", "file": "acme/.hive/project.toml" },
                { "kind": "run_folder", "run": ID },
                { "kind": "project_unknown", "project": ID },
            ],
        })
    }

    #[test]
    fn the_answer_holds_what_every_command_is_answered_with_beside_the_caps_that_still_bind() {
        let answer = answer();
        let read: BudgetAccepted =
            serde_json::from_value(answer.clone()).expect("the answer reads as its type");
        assert_eq!((read.binds.len(), read.unweighed.len()), (3, 5));
        let of_a_run = matches!(read.unweighed[3], Unasked::RunFolder { .. });
        let of_a_project = matches!(read.unweighed[4], Unasked::ProjectUnknown { .. });
        assert!(of_a_run && of_a_project, "{:?}", read.unweighed);
        assert_eq!(read.binds[2].stands, CapStands::Command {});
        let accepted: Accepted =
            serde_json::from_value(answer.clone()).expect("a client reads it as that of a command");
        assert_eq!(read.accepted, accepted);
        let written = serde_json::to_value(read).expect("an answer writes as JSON");
        assert_eq!(written, answer);
        // An account is named as the command names it. Its cap may stand in the file of the accounts, and
        // that file may not read.
        let place = json!({ "kind": "account", "account": ID });
        let of: CapPlace = serde_json::from_value(place.clone()).expect("a cap holds an account");
        assert_eq!(serde_json::to_value(of).expect("it writes"), place);
        serde_json::from_value::<BudgetOf>(place).expect("the command names it so as well");
        let file = json!({ "kind": "accounts_file", "file": "accounts.toml" });
        let stands: CapStands = serde_json::from_value(file.clone()).expect("a cap stands there");
        assert_eq!(serde_json::to_value(stands).expect("it writes"), file);
        let unasked: Unasked = serde_json::from_value(file.clone()).expect("it could not be asked");
        assert_eq!(serde_json::to_value(unasked).expect("it writes"), file);
    }

    /// An answer that leaves out one of these would send the person to the wrong cure, or say that
    /// nothing else holds where nobody could tell.
    #[test]
    fn an_answer_that_does_not_say_what_holds_or_what_could_not_be_asked_is_refused() {
        for (at, field) in [
            ("", "binds"),
            ("", "unweighed"),
            ("/binds/0", "place"),
            ("/binds/0", "cap"),
            ("/binds/0", "unit"),
            ("/binds/0", "per"),
            ("/binds/0", "stands"),
        ] {
            for null in [true, false] {
                let mut answer = answer();
                let held = answer
                    .pointer_mut(at)
                    .and_then(Value::as_object_mut)
                    .expect("the answer has it");
                if null {
                    held.insert(field.to_owned(), Value::Null);
                } else {
                    held.remove(field);
                }
                let read = serde_json::from_value::<BudgetAccepted>(answer);
                assert!(read.is_err(), "{at}/{field} is left out, or null: {null}");
            }
        }
        let schema = schemars::schema_for!(BudgetAccepted);
        let schema = schema.as_value();
        for (at, wanted) in [
            ("/required", ["binds", "unweighed"].as_slice()),
            (
                "/$defs/StillBinds/required",
                &["place", "cap", "unit", "per", "stands"],
            ),
        ] {
            let required = schema.pointer(at).and_then(Value::as_array);
            let required = required.expect("the schema says what is always there");
            for field in wanted {
                assert!(required.contains(&json!(field)), "{at}: {field}");
            }
        }
    }

    #[test]
    fn what_a_later_revision_adds_to_the_answer_is_read_as_something_that_nobody_knows() {
        let mut later = answer();
        later["binds"][0]["unit"] = json!("tokens");
        later["binds"][1]["place"] = json!({ "kind": "swarm", "swarm": ID });
        later["binds"][0]["per"] = json!("month");
        later["binds"][0]["stands"] = json!({ "kind": "organisation", "of": "acme" });
        later["unweighed"][1] = json!({ "kind": "node", "node": ID });
        let read: BudgetAccepted = serde_json::from_value(later).expect("an older client reads it");
        assert_eq!(read.binds[0].unit, CapUnit::Other);
        assert_eq!(read.binds[1].place, CapPlace::Other);
        assert_eq!(read.binds[0].per, CapPer::Other);
        assert_eq!(read.binds[0].stands, CapStands::Other);
        assert_eq!(read.unweighed[1], Unasked::Other);
        // What it does not know is still told from nothing.
        assert_eq!((read.binds.len(), read.unweighed.len()), (3, 5));
    }
}
