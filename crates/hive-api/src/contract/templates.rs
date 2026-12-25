//! The templates: those that the definition files declare and those that Hive ships, with how each
//! stands, and the command by which a person confirms the declared ones as a whole
//! (`docs/concepts/template.md`).
//!
//! A template runs a script as the person, outside of the permissions of a harness, and starts
//! agents that cost money, and a session can write the file that declares it. So a template of a file
//! acts once a person confirmed it, in the words that it had then, and until then what it would
//! replace stays in force. One that was confirmed and whose file says something else now, or is gone,
//! acts on as it was confirmed until the next confirmation. What Hive ships needs none.
//!
//! The confirmation is given to the list, by the hash of its canonical form ([`SpelledTemplates`]),
//! as with the standing rules. It is the person's alone: a server refuses a command that a process of a
//! session sends, and one of which the system does not name the sender.
//!
//! # Where a template of a project acts
//!
//! A project is what the files of its folders say, and a session can write those as well: the id of
//! another project into its own file, or another project above its own. So the form names the
//! projects, each with those above it and with its folders ([`SpelledTemplates::projects`]), and what
//! was confirmed decides alone in which folder a template of a project acts:
//!
//! - A folder in a git worktree counts as the same place in the checkout that the form names, where the
//!   worktree names the repository and the repository names the worktree. This goes first: where the
//!   folder of a use, as the system resolves it at that moment, lies in a worktree, it is put to its
//!   place in that checkout, also where the worktree lies inside of the checkout.
//! - From there the nearest folder at or above it that the form in force names gives the project, and
//!   the templates that act are those that were confirmed for that project and for those above it, as
//!   the form names them.
//! - What the project files say by now plays no part. A folder that takes the id, the name or the
//!   parent of another project gets no template of that one, and keeps those that were confirmed for it.
//!   The list says something else from then on, so the person is asked again.
//! - In a folder that lies in none that the form names, as a new clone beside the others, no template of
//!   a project acts until the next confirmation. Neither does one where the folder did not stand as it
//!   was confirmed, or where a link or a junction stands in its place by now.
//!
//! The templates of the home and those that ship act in every folder, but where one of a project acts
//! in the place of one.
//!
//! # What the confirmation does not cover
//!
//! - The role and the skills of an agent. The words of a role stand in a file that a session can write, and
//!   the one that judges for a check could be told there to pass. This version of the form holds no role, so
//!   by it no agent of a template starts, of one that ships neither: what comes before the agent in the
//!   ladder acts, and a use that reaches the agent fails. That failure refuses, whatever the template says
//!   of one, and where nothing is left to refuse the person is told. A later version of the form holds the
//!   roles with their words. What was confirmed in this one stays confirmed then for all that it holds.
//!   Of a skill the template gives the name alone: Hive does not know its text, and a surface says so.
//! - The yes is to the words of the files, and not to what a command runs: a recipe, a script or a test
//!   of the repository, which a session can change after it. A surface says so before it asks.
//! - Another folder that is put at a path that was confirmed is not noticed.
//! - A yes is not taken back by a file: a template that is taken out of its file acts on until the next
//!   confirmation, since a session could loosen a strict check by deleting its file. That confirmation is
//!   given to the whole list as it is then, and a file that does not load holds it up. So the person is
//!   to have a command of its own that takes back one confirmed template, or all, at once and whatever
//!   the files hold: it records `template.confirmed` with the form without them. It comes with a later
//!   revision, and no server lets a template of a file act before it has that command.
//!
//! A sign that a screen does not show, as one that turns the direction of a text, can make a command
//! look like another. The server says of a template whose words hold one that it does
//! ([`DeclaredTemplate::hidden_signs`]), and a surface shows such a sign as its number. A surface shows
//! each text to its end before it asks.

use hive_core::body::BodyRef;
use hive_core::event::EventId;
use hive_core::event::template::Point;
use hive_core::id::ProjectId;
use hive_core::name::TemplateName;
use hive_core::plan::DefinitionVersion;
use hive_core::time::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::inbox::{RuleProject, are_whole, reference_to};
use super::proof::digits;

/// Where a template is declared. Serialised as `{"kind":"home"}` or
/// `{"kind":"project","project":"<id>"}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplatePlace {
    /// It ships with Hive.
    Shipped {},
    /// A file of the home.
    Home {},
    /// A file of a project.
    Project {
        /// The project.
        project: ProjectId,
    },
    /// A place that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What carries out a rung of a ladder. Serialised with its `kind`: `{"kind":"code"}`,
/// `{"kind":"script"}` or `{"kind":"agent"}`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplateRung {
    /// Code of Hive.
    Code {},
    /// A command, which runs as the person.
    Script {},
    /// An agent, which costs money. None starts by version 1 of the form, which holds no role.
    Agent {},
    /// A rung that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// How a template stands. Serialised as its name. Where more than one is true of a template, the first of
/// these is said: `not_built`, `waits`, `limited`, `replaced`, `gone`, `changed`, `in_force`. What
/// it does not say then stands beside it: [`DeclaredTemplate::declared`] is `false` for one that is
/// gone, and [`DeclaredTemplate::was`] holds the words of one that changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TemplateState {
    /// It acts as its file says it.
    InForce,
    /// Nobody confirmed it. What it would replace acts.
    Waits,
    /// Its file says something else than what a person confirmed, which acts.
    Changed,
    /// No file declares it any more, or its file does not load. It acts as a person confirmed it.
    Gone,
    /// It is confirmed or shipped, and a nearer template of its name acts in its place.
    Replaced,
    /// A template of its name that no nearer one replaces is declared further out, and acts.
    Limited,
    /// It ships with Hive, and this build has not all the code that its ladder names, so it does not
    /// act. One of a file is never said so: once it is confirmed, its use fails at the rung whose code
    /// is missing, so that no check falls away unseen.
    NotBuilt,
    /// A state that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The templates as the definition files declare them now, with those that Hive ships, against those
/// that a person confirmed last: `GET /v1/templates`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredTemplates {
    /// What `templates.confirm` takes: `sha256:` and the hash of the canonical form of the declared
    /// templates. `null` where `refused` says why nobody can confirm them.
    ///
    /// The form is one line of JSON in UTF-8 with no whitespace outside its texts, in which only a
    /// quotation mark, a backslash and the control characters below U+0020 are escaped, as
    /// `JSON.stringify` of ECMAScript writes them. It holds `form`, `version`, `projects` and
    /// `templates`, in this order: the mark `hive.templates`, the version of the form, the member `says`
    /// of each entry of `projects` of this answer, in its order, and for each entry of `templates` of
    /// this answer that has `declared` and does not ship with Hive, in its order, `place`, `name`,
    /// `version` and `text`. No member is left out, and one that is `null` is written so. A project is
    /// written as in the form of the standing rules: `project`, `path`, `parent`, `folders`, `others`;
    /// a folder: `node`, `folder`, `stands`, `repository`; one of `others`: `folder`, `repository`,
    /// `project`, `path`; in `repository` `common` and then `checkout`.
    ///
    /// A client shows the person each text to its end, with the projects and their folders, and says that
    /// the yes covers the words of the files and not what a command in them runs. It makes the form of
    /// what it showed, and sends its hash only where that is the one that stands here. Where the two
    /// differ it showed something else than it would confirm, and sends nothing.
    ///
    /// The hash of this form is `sha256:ee58e121deb752690c7f821e3de8df8bfb5ee2233d57ee042c0135107ec8be94`:
    ///
    /// `{"form":"hive.templates","version":1,"projects":[{"project":"019af463-8f9b-7003-8203-040506070809","path":"clients","parent":null,"folders":[],"others":[]},{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme","parent":"019af463-8f9b-7003-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/acme","stands":true,"repository":null},{"node":"laptop","folder":"C:\\work\\acme","stands":false,"repository":null}],"others":[]},{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/shop","parent":"019af463-8f9b-7001-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/shop","stands":true,"repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/shop"}}],"others":[{"folder":"/srv/work/till","repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/till"},"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"}]}],"templates":[{"place":{"kind":"home"},"name":"rig-check","version":"sha256:50fdd8d6496aa6693a32a3956fd96b599c7399e4b337fbba02d4acfcf69de2e9","text":"at: run.before_start\nladder:\n  - script: just rig-status\n"},{"place":{"kind":"project","project":"019af463-8f9b-7001-8203-040506070809"},"name":"tests","version":"sha256:8896a1a4d2598466f19ff42b792121252bae7d1fb62f44e3d95ff1b88dfb6489","text":"at: agent.says_done\nladder:\n  - script: cargo test\n"}]}`
    pub declared: Option<BodyRef>,
    /// The version of the canonical form, 1 today. A client makes the form in the version that it
    /// knows. Where this is another one it sends no confirmation, and says that it is too old for these
    /// templates.
    pub version: u32,
    /// The last confirmation. `null` where nobody confirmed any templates, and where the server cannot
    /// read the event of the last one, as one of a later version. It stands here also where the server
    /// has not the text of what was confirmed, or does not know that text whole. In each of these cases
    /// no template of a file acts, and each of them `waits`.
    pub confirmed: Option<TemplatesConfirmation>,
    /// Why nobody can confirm the declared templates as they stand, or `null` where a person can. A
    /// confirmation that is sent all the same is `422 command_refused`.
    pub refused: Option<TemplatesRefused>,
    /// The projects in whose folders the declared templates of projects act once they are confirmed, in
    /// the order of their paths by their bytes, as [`SpelledTemplates::projects`] says. None where only
    /// the home declares templates, and none where `refused` says that the server does not give them.
    ///
    /// A template of a project acts in the folders alone that were confirmed for it and for the projects
    /// below it, and in the same places of their git worktrees. A folder that is new, or whose file says
    /// another project, another name or another parent by now, brings the templates of no other project
    /// into it, and changes the hash, so the person is asked again.
    pub projects: Vec<TemplatesProject>,
    /// Each project of the confirmation in force that `projects` does not hold any more, in the order of
    /// its form. The templates that were confirmed for it act on in its folders until the next
    /// confirmation.
    pub gone_projects: Vec<RuleProject>,
    /// Every template: those that Hive ships, those of the home, and those of each project in the order
    /// of their ids by their bytes, and of one place in the order of their names. A place and a name
    /// stand here once. Where several checkouts of a project hold a file of one name, one counts: that of
    /// a checkout before that of a worktree of it, and of several the one whose path comes first by its
    /// bytes ([`DeclaredTemplate::file`]). Where `refused` says that the server does not give the
    /// declared ones, only those that Hive ships.
    pub templates: Vec<DeclaredTemplate>,
}

/// A project of the declared templates, against the confirmation in force: each entry of
/// [`DeclaredTemplates::projects`].
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TemplatesProject {
    /// What it is, as the canonical form spells it. Where the words of its type speak of the standing
    /// rules, the declared templates are meant here.
    pub says: RuleProject,
    /// What the project of this id was in the confirmation in force, where it was something else, and
    /// `null` where it was the same or stands in none.
    pub was: Option<RuleProject>,
    /// Whether the confirmation in force holds no project of this id.
    pub new: bool,
    /// Whether one of the texts of `says` holds a sign that a screen does not show, as
    /// [`DeclaredTemplate::hidden_signs`] says it of a template. It says nothing of `was`, nor does one
    /// of [`DeclaredTemplates::gone_projects`] of its own, so a client looks through those itself.
    pub hidden_signs: bool,
}

/// A template with how it stands: each entry of [`DeclaredTemplates::templates`].
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredTemplate {
    /// Where it is declared.
    pub place: TemplatePlace,
    /// Its name.
    pub name: TemplateName,
    /// Whether it is declared now: by a file, or by Hive for one that ships. `false` for one that was
    /// confirmed and that no file declares any more, and for one whose file does not load, which acts as
    /// it was confirmed too. The canonical form holds those that a file declares, whatever `state` says.
    pub declared: bool,
    /// The file that declares it, as the system of the server spells its path. `null` for one that ships
    /// and for one that no file declares any more. It is no part of the canonical form.
    pub file: Option<String>,
    /// The version of its file, or of what was confirmed where no file declares it any more: `sha256:`
    /// and the hash of `text`.
    pub version: DefinitionVersion,
    /// What its file says, or what was confirmed where no file declares it any more. Each line ends with
    /// a line feed alone, whichever ends the file has, and a byte order mark is left out.
    pub text: String,
    /// What a person confirmed where its file says something else now, and `null` otherwise.
    pub was: Option<String>,
    /// The points it stands on. None for one that is used by its name alone.
    pub at: Vec<Point>,
    /// What carries out its rungs, in the order of its ladder.
    pub ladder: Vec<TemplateRung>,
    /// How it stands where it is declared.
    pub state: TemplateState,
    /// Whether `text`, `was` or `file` holds a sign that a screen does not show or that changes the
    /// order of what it shows. A line feed is none, and a carriage return is one.
    pub hidden_signs: bool,
}

/// A confirmation of the templates by a person.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TemplatesConfirmation {
    /// The event that records it.
    pub event: EventId,
    /// When it was given.
    pub at: Timestamp,
    /// What was confirmed: the hash of the canonical form of the templates then.
    pub templates: BodyRef,
}

/// Why nobody can confirm the declared templates as they stand. Serialised with its `kind`. Where more
/// than one is true, the first of these is said: `not_passed`, `too_long`, `unread`.
///
/// The server gives the words of the declared templates, of the confirmed ones and of their projects,
/// and the names of files, only where its sanitizer passes them as they are and where the form is not
/// too long. With `not_passed` and `too_long` it gives those that Hive ships alone, and no project. With
/// `unread` it gives each that loads.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemplatesRefused {
    /// Their canonical form is longer than 65,536 bytes.
    TooLong {
        /// How many bytes the form has.
        bytes: u32,
        /// The file that takes the most of them.
        file: String,
    },
    /// The sanitizer of the server does not pass them as they are, as where a script holds a secret, or
    /// the server has none that passes a text. It may be the words that were confirmed which it passes no
    /// more, as after a new pattern. No file mends that: the person takes that confirmation back.
    NotPassed {},
    /// A file that may declare a template or a project does not load, so nobody knows all of them. The
    /// person mends it, or takes it away, before they can confirm. A template of such a file that was
    /// confirmed is given as one that no file declares, and acts.
    Unread {
        /// The first of the files in the order of their paths by their bytes, 16 at the most. A path may
        /// hold a sign that a screen does not show, and a client looks through them itself.
        files: Vec<String>,
        /// How many more there are.
        more: u32,
    },
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// The body of `POST /v1/templates/confirm`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmTemplatesRequest {
    /// The hash of what the person was shown, [`DeclaredTemplates::declared`]. Where the files declare
    /// something else by now it is `409 command_conflict`.
    pub templates: BodyRef,
    /// The event of the confirmation against which the person was shown the differences, the one in
    /// force as the client read them, or `null` where nobody had confirmed any templates. A
    /// confirmation given since is `409 command_conflict`.
    #[serde(default)]
    pub seen: Option<EventId>,
}

/// The canonical form of the declared templates, whose hash a person confirms.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpelledTemplates {
    form: Mark,
    version: u32,
    /// Each project in which a template of a project may act, that is each that declares one and each
    /// below it; each project with a folder in or below a folder of one of those, so that a file that
    /// goes brings no other project's templates into its folder; and each project above any of these.
    /// They stand in the order of their paths by their bytes, and each with its folders as the form of
    /// the standing rules names them. A form with templates of the home alone names none.
    pub projects: Vec<RuleProject>,
    /// The templates of the files, in the order of [`DeclaredTemplates::templates`].
    pub templates: Vec<SpelledTemplate>,
}

/// The mark of the form, so that no other text that a person confirms is taken for one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Mark {
    #[serde(rename = "hive.templates")]
    Templates,
}

/// A template in the canonical form.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpelledTemplate {
    /// Where it is declared.
    pub place: TemplatePlace,
    /// Its name.
    pub name: TemplateName,
    /// The version of its file.
    pub version: DefinitionVersion,
    /// What its file says.
    pub text: String,
}

impl SpelledTemplates {
    /// The version of the form that this build writes and reads.
    pub const VERSION: u32 = 1;

    /// The form of these templates over these projects.
    pub fn new(projects: Vec<RuleProject>, templates: Vec<SpelledTemplate>) -> Self {
        Self {
            form: Mark::Templates,
            version: Self::VERSION,
            projects,
            templates,
        }
    }

    /// The form of what an answer shows, which a client makes of what it showed. It is confirmed
    /// only where its hash is [`DeclaredTemplates::declared`] ([`DeclaredTemplates::confirmation`]).
    pub fn of(shown: &DeclaredTemplates) -> Self {
        let of_files =
            |one: &&DeclaredTemplate| one.declared && one.place != TemplatePlace::Shipped {};
        let spelled = |one: &DeclaredTemplate| SpelledTemplate {
            place: one.place,
            name: one.name.clone(),
            version: one.version.clone(),
            text: one.text.clone(),
        };
        let templates = shown.templates.iter().filter(of_files).map(spelled);
        Self::new(
            shown.projects.iter().map(|one| one.says.clone()).collect(),
            templates.collect(),
        )
    }

    /// The canonical form: one line of JSON.
    pub fn text(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| unreachable!("the templates are written as JSON"))
    }

    /// The reference to the canonical form: `sha256:` and its hash, by which it is confirmed.
    pub fn reference(&self) -> BodyRef {
        reference_to(&self.text())
    }

    /// The templates that `text` spells, or `None` where it is no canonical form that this build knows
    /// whole: where it is of a later version, where a place or a member of a later revision stands in
    /// it, or where it is not written in the one way of the form (`is_whole`).
    pub fn read(text: &str) -> Option<Self> {
        let read: Self = serde_json::from_str(text).ok()?;
        (read.is_whole() && read.text() == text).then_some(read)
    }

    /// Whether this build knows every part of the form, and whether it is written in the one way: the
    /// projects as the standing rules write them, each project of a template among them, each place and
    /// name once and in their order, each version the hash of its text, and none that ships.
    fn is_whole(&self) -> bool {
        // The home stands before the projects, and those in the order of their ids.
        let place = |one: &SpelledTemplate| match one.place {
            TemplatePlace::Home {} => Some(None),
            TemplatePlace::Project { project } => Some(Some(project)),
            TemplatePlace::Shipped {} | TemplatePlace::Other => None,
        };
        let known = self.templates.iter().all(|one| match place(one) {
            Some(None) => true,
            Some(Some(project)) => self.projects.iter().any(|known| known.project == project),
            None => false,
        });
        let in_order = (self.templates.windows(2))
            .all(|two| (place(&two[0]), &two[0].name) < (place(&two[1]), &two[1].name));
        let hashed = self.templates.iter().all(|one| {
            let digits = digits(&Sha256::digest(&one.text));
            one.version.as_str().strip_prefix("sha256:") == Some(digits.as_str())
        });
        self.version == Self::VERSION && are_whole(&self.projects) && known && in_order && hashed
    }
}

impl DeclaredTemplates {
    /// The command that confirms what this answer shows, or `None` where none is sent: where nobody can
    /// confirm the templates, where the form is of a version that this build does not know, where
    /// something of a later revision stands in it, and where the hash is not that of what the answer
    /// shows.
    pub fn confirmation(&self) -> Option<ConfirmTemplatesRequest> {
        let spelled = SpelledTemplates::of(self);
        let templates = spelled.reference();
        let shown = self.refused.is_none()
            && self.version == SpelledTemplates::VERSION
            && spelled.is_whole()
            && self.declared.as_ref() == Some(&templates);
        shown.then(|| ConfirmTemplatesRequest {
            templates,
            seen: self.confirmed.as_ref().map(|given| given.event),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form that the document names.
    const SPELLED: &str = r#"{"form":"hive.templates","version":1,"projects":[{"project":"019af463-8f9b-7003-8203-040506070809","path":"clients","parent":null,"folders":[],"others":[]},{"project":"019af463-8f9b-7001-8203-040506070809","path":"clients/acme","parent":"019af463-8f9b-7003-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/acme","stands":true,"repository":null},{"node":"laptop","folder":"C:\\work\\acme","stands":false,"repository":null}],"others":[]},{"project":"019af463-8f9b-7002-8203-040506070809","path":"clients/acme/shop","parent":"019af463-8f9b-7001-8203-040506070809","folders":[{"node":null,"folder":"/srv/work/shop","stands":true,"repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/shop"}}],"others":[{"folder":"/srv/work/till","repository":{"common":"/srv/work/shop.git","checkout":"/srv/work/till"},"project":"019af463-8f9b-7004-8203-040506070809","path":"clients/acme/till"}]}],"templates":[{"place":{"kind":"home"},"name":"rig-check","version":"sha256:50fdd8d6496aa6693a32a3956fd96b599c7399e4b337fbba02d4acfcf69de2e9","text":"at: run.before_start\nladder:\n  - script: just rig-status\n"},{"place":{"kind":"project","project":"019af463-8f9b-7001-8203-040506070809"},"name":"tests","version":"sha256:8896a1a4d2598466f19ff42b792121252bae7d1fb62f44e3d95ff1b88dfb6489","text":"at: agent.says_done\nladder:\n  - script: cargo test\n"}]}"#;
    /// Its hash.
    const HASH: &str = "sha256:ee58e121deb752690c7f821e3de8df8bfb5ee2233d57ee042c0135107ec8be94";

    /// The form of the document, read.
    fn spelled() -> SpelledTemplates {
        SpelledTemplates::read(SPELLED).expect("the form of the document reads")
    }

    #[test]
    fn the_form_of_the_document_has_its_hash_and_is_read_back() {
        let read = spelled();
        assert_eq!((read.projects.len(), read.templates.len()), (3, 2));
        assert_eq!(
            read.reference().as_str(),
            HASH,
            "the canonical form of the templates changed, or its hash: a confirmation that a person gave counts no more. Raise the version of the form in templates.rs"
        );
        let schema = serde_json::to_string(&schemars::schema_for!(DeclaredTemplates))
            .expect("a schema is JSON");
        let quoted = serde_json::to_string(SPELLED).expect("a text is JSON");
        assert!(
            schema.contains(HASH) && schema.contains(quoted.trim_matches('"')),
            "the doc of DeclaredTemplates::declared names another form or hash than the test"
        );
    }

    #[test]
    fn a_text_that_is_not_the_whole_form_of_this_version_is_none() {
        for (from, to) in [
            ("hive.templates", "hive.standing_rules"),
            (r#""version":1,"#, r#""version":2,"#),
            (r#""version":1,"#, r#""version": 1,"#),
            (r#"{"kind":"home"}"#, r#"{"kind":"shipped"}"#),
            (r#"{"kind":"home"}"#, r#"{"kind":"elsewhere"}"#),
            (r#""name":"#, r#""more":1,"name":"#),
            // A text that is not the one of its version, which the person would confirm as another.
            ("just rig-status", "just rig-reset"),
        ] {
            assert!(SPELLED.contains(from), "the form of the test holds {from}");
            let other = SPELLED.replacen(from, to, 1);
            assert_eq!(
                SpelledTemplates::read(&other),
                None,
                "the text with {to} is read as a form of the templates: what a build does not know whole confirms nothing"
            );
        }
    }

    /// Of two texts for one place and name nobody knows which acts, and a list in another order has
    /// another hash for the same yes.
    #[test]
    fn each_template_stands_once_in_its_order_and_with_its_project() {
        type Change = fn(&mut SpelledTemplates);
        let changes: [(&str, bool, Change); 9] = [
            ("nothing", true, |_| {}),
            ("the project and its template gone", true, |form| {
                form.projects.clear();
                form.templates.truncate(1);
            }),
            ("no template", true, |form| form.templates.clear()),
            ("the templates turned round", false, |form| {
                form.templates.reverse();
            }),
            ("one template twice", false, |form| {
                form.templates.push(form.templates[1].clone());
            }),
            ("a template without its project", false, |form| {
                form.projects.clear();
            }),
            ("the projects turned round", false, |form| {
                form.projects.reverse();
            }),
            // The projects are held as those of the rules are.
            ("one folder with two projects", false, |form| {
                let folders = form.projects[1].folders.clone();
                form.projects[0].folders = folders;
            }),
            ("another text than that of the version", false, |form| {
                form.templates[0].text.push('\n');
            }),
        ];
        for (what, is_whole, change) in changes {
            let mut form = spelled();
            change(&mut form);
            assert_eq!(
                SpelledTemplates::read(&form.text()).is_some(),
                is_whole,
                "the form with {what} is read, or it is not, against what the document says of its order"
            );
        }
    }

    /// What decides in which folder a template acts changes the hash, so the person is asked again.
    #[test]
    fn another_folder_name_or_parent_of_a_project_changes_the_hash() {
        type Change = fn(&mut RuleProject);
        let changes: [Change; 4] = [
            |project| project.folders[0].folder.push('2'),
            |project| project.folders.truncate(1),
            |project| project.path.push('2'),
            |project| project.parent = None,
        ];
        for (at, change) in changes.into_iter().enumerate() {
            let mut form = spelled();
            change(&mut form.projects[1]);
            assert_ne!(form.reference().as_str(), HASH, "the change {at}");
        }
    }

    /// The answer that shows the form of the document, each template with a state.
    fn answer(state: TemplateState) -> DeclaredTemplates {
        let read = spelled();
        let shown = |one: &SpelledTemplate| DeclaredTemplate {
            place: one.place,
            name: one.name.clone(),
            declared: true,
            file: Some("/srv/hive/templates/a.yaml".to_owned()),
            version: one.version.clone(),
            text: one.text.clone(),
            was: None,
            at: Vec::new(),
            ladder: vec![TemplateRung::Script {}],
            state,
            hidden_signs: false,
        };
        let project = |one: &RuleProject| TemplatesProject {
            says: one.clone(),
            was: None,
            new: true,
            hidden_signs: false,
        };
        DeclaredTemplates {
            declared: Some(read.reference()),
            version: SpelledTemplates::VERSION,
            confirmed: None,
            refused: None,
            projects: read.projects.iter().map(project).collect(),
            gone_projects: Vec::new(),
            templates: read.templates.iter().map(shown).collect(),
        }
    }

    #[test]
    fn a_client_makes_the_form_of_what_it_showed() {
        for state in [
            TemplateState::Waits,
            TemplateState::Changed,
            TemplateState::Limited,
            TemplateState::Replaced,
        ] {
            let mut answer = answer(state);
            let mut ships = answer.templates[0].clone();
            ships.place = TemplatePlace::Shipped {};
            answer.templates.insert(0, ships);
            // One that no file declares any more, whichever state goes before the others for it.
            let mut gone = answer.templates[2].clone();
            gone.declared = false;
            answer.templates.push(gone);
            assert_eq!(
                SpelledTemplates::of(&answer),
                spelled(),
                "the form holds what the files declare now, and neither what ships with Hive nor what is gone"
            );
            assert!(answer.confirmation().is_some(), "{state:?}");
        }
    }

    #[test]
    fn a_client_confirms_only_what_it_showed_whole() {
        let whole = answer(TemplateState::Waits);
        let request = whole.confirmation().expect("it can be confirmed");
        assert_eq!((request.templates.as_str(), request.seen), (HASH, None));
        let sent = |change: fn(&mut DeclaredTemplates)| {
            let mut answer = whole.clone();
            change(&mut answer);
            answer.confirmation()
        };
        for (what, change) in [
            (
                "nobody can",
                (|answer| answer.refused = Some(TemplatesRefused::NotPassed {}))
                    as fn(&mut DeclaredTemplates),
            ),
            ("no hash", |answer| answer.declared = None),
            ("another version", |answer| answer.version += 1),
            ("another text", |answer| answer.templates[0].text.push(' ')),
            ("one less", |answer| answer.templates.truncate(1)),
            ("another folder", |answer| {
                answer.projects[1].says.folders[0].folder.push('2');
            }),
            ("a place of later", |answer| {
                answer.templates[0].place = TemplatePlace::Other;
                answer.declared = Some(SpelledTemplates::of(answer).reference());
            }),
        ] {
            assert_eq!(sent(change), None, "{what}");
        }
        let event: EventId = "019af463-8f9b-7009-8203-040506070809"
            .parse()
            .expect("an id");
        let mut seen = whole.clone();
        seen.confirmed = Some(TemplatesConfirmation {
            event,
            at: Timestamp::MIN,
            templates: request.templates,
        });
        let request = seen.confirmation().expect("it can be confirmed");
        assert_eq!(request.seen, Some(event));
    }

    #[test]
    fn a_rung_of_a_later_revision_reads_as_other() {
        for (text, rung) in [
            (r#"{"kind":"script"}"#, TemplateRung::Script {}),
            (
                r#"{"kind":"agent","role":"reviewer"}"#,
                TemplateRung::Agent {},
            ),
            (r#"{"kind":"wasm"}"#, TemplateRung::Other),
        ] {
            let read: TemplateRung = serde_json::from_str(text).expect("it reads");
            assert_eq!(read, rung, "{text}");
        }
    }
}
