//! What the folder and the profile of a launch bring into the session beside what Hive gives it, found
//! and named before the person says yes to the launch ([`brings`]).
//!
//! A checkout carries more than source: hooks, servers, plugins and settings stand in its files, and a session
//! of `claude -p` takes most of them up without asking. Some act before Hive does, and some after it judged. A
//! session may also have written them for the one that comes next. So they are listed, and the list has a print:
//! a launch with the print that the person said yes to needs no new answer, and one with another is asked about
//! or refused ([`Asks`]).
//!
//! **Whatever is not known to do nothing is named and is part of the print.** Two short lists hold what does
//! nothing: the settings of [`CALM`], and the members of the head of a skill, a command or an agent in
//! [`head::CALM`]. A setting or a member that a later version of the harness adds is so asked about once, also
//! where its value is empty, and is never passed over. A head with any other member is in the print by its
//! bytes, and a plugin in a folder of skills by the bytes of its files. What git and two desktops keep there
//! ([`NO_PART`]) is among them where a file of JSON or a head of the plugin names it, and a file whose name ends
//! with `.log` is not, also where a command names it, since a plugin that writes one would be asked about after
//! each session. What would run such a file is in the print itself.
//!
//! **Named, and no part of the print:** a rule that allows some calls of a tool, since each "always allow" of
//! the person writes one and Hive judges an allowed call all the same. One that allows every call of a tool
//! that writes or runs is part of it. And the managed settings of the machine, which are the policy of whoever
//! runs it, are said to be there. Two sources rank as managed that a program of the user can write, and so a
//! session: the copy that the harness keeps of what a server manages, and on Windows the policy in the registry
//! of the user. They are looked at like the settings of the profile, and are part of the print.
//!
//! **The words** are names, commands and addresses. What a file chose of them stands in quotes, with its signs
//! of control written out. No value of a variable, of a header or of a setting that Hive does not know stands in
//! them, an address is named without its query and without its user, and a command without the word behind the
//! name of a key ([`without_keys`]). A secret that stands in none of these places is shown as it is written.
//!
//! **Where it looks.** The settings files are those of the launch ([`Settings`]). The folders of skills,
//! commands and agents are those of the profile with what claude.ai put there, those below `.claude` in the
//! workspace and in each folder above it up to the root of the checkout, and those of the main checkout that a
//! worktree lacks. The search ends below the person's home folder, also where that is the root of a checkout. A
//! `.mcp.json` is looked for in the workspace and in every folder above it. A link is judged before it is gone
//! through, as for a settings file ([`super::root`]). A marketplace that is a folder on this node is looked
//! into where a settings file turns one of its plugins on, since the harness loads them from there at each start:
//! from where its own record says that the marketplace lies ([`KNOWN_MARKETS`]), and that is in the print too.
//!
//! **What it leaves out.** The servers that the person added for themselves, since the harness keeps them
//! beside the account, in a file that Hive does not open. The inside of a plugin that was installed, which is a
//! copy in the profile. The inside of the folders to which a variable such as `CLAUDE_CODE_PLUGIN_DIRS` leads:
//! the variable is named. The skills of a folder below the workspace, and those of a folder that the settings
//! add, which is named. What the settings of git have git run. The commands that a skill has the harness run as
//! it loads, which a launch switches off. The status line and the command that suggests files, which no session
//! of `claude -p` runs. What the model reads or starts, as `CLAUDE.md`, rules, styles of output, workflows and
//! tasks that a session planned. And the text of a script that a hook or a server names: a script that changed
//! gives the print that it gave before.
//!
//! **It fails closed.** A file or a folder that is there and does not read, that leads to another machine,
//! or that lies past a bound is named with the reason ([`Brings::unread`]), and then there is no print, since
//! nobody knows what the session would take up.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::path::Path;

use hive_core::place::Spelling;
use hive_core::place::links::{Stands, Way};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use self::head::Head;
use super::args::Mode;
use super::profile::{BOM, Settings, Where};
use super::root::{Disk, Files as _, is_unsure, place, repository_root, way};
use crate::hooks::class::{TABLE, ToolClassName};
use crate::setup::is_hives_own_handler;

pub(crate) mod head;
#[cfg(test)]
mod tests;

/// The settings that start nothing, allow nothing and take nothing of the person's away: looks, texts, models,
/// limits, and switches that turn a part of the harness off. `statusLine` and `fileSuggestion` name a program that no session of `claude -p` runs,
/// and which servers of a `.mcp.json` are on says nothing there, since they start without a question.
const CALM: &str = "$schema advisorModel agentPushNotifEnabled alwaysThinkingEnabled attribution autoCompactEnabled autoCompactWindow \
    autoMemoryEnabled autoUpdatesChannel availableModels awaySummaryEnabled bashOutputMaxChars axScreenReader autoScrollEnabled \
    companyAnnouncements disableAgentView disableArtifact disableAutoMode disableBundledSkills disableClaudeAiConnectors \
    disableRemoteControl disableSkillShellExecution disableWorkflows disabledMcpjsonServers editorMode effortLevel \
    enableAllProjectMcpServers enabledMcpjsonServers fallbackModel fastMode feedbackSurveyRate fileCheckpointingEnabled \
    fileSuggestion includeCoAuthoredBy includeGitInstructions inputNeededNotifEnabled language maxEffortLevel minimumVersion model \
    modelSettings outputStyle prefersReducedMotion preferredNotifChannel promptCacheTtl promptSuggestionEnabled respectGitignore \
    showClearContextOnPlanAccept showThinkingSummaries showTurnDuration skipDangerousModePermissionPrompt spinnerTipsEnabled spinnerTipsOverride \
    spinnerVerbs statusLine syntaxHighlightingDisabled terminalProgressBarEnabled terminalTitleFromRename theme timeFormat timeZone tui verbose viewMode \
    vimInsertModeRemaps voice voiceEnabled wheelScrollAccelerationEnabled workflowKeywordTriggerEnabled";

/// The members of the manifest of a plugin that are text.
const CALM_OF_MANIFEST: &str =
    "$schema author description displayName homepage keywords license name repository version";

/// The folder below a folder of a checkout that holds its settings, skills, commands and agents.
const OWN: &str = ".claude";
/// The folders below it, and below the profile and a plugin, whose texts may bring something.
const TEXTS: [&str; 3] = ["skills", "commands", "agents"];
/// The folder below the skills of a profile in which claude.ai puts its own, in a folder for each account.
const SYNCED: &str = "synced";
/// The folder of a profile in which claude.ai puts its plugins, in a folder for each account.
const SYNCED_PLUGINS: &str = "plugins/synced";
/// The settings that let claude.ai put them there. One that is off takes nothing in.
const SYNCS: [&str; 2] = ["syncClaudeAiPlugins", "syncClaudeAiSkills"];
/// The file of the servers of a folder.
const SERVERS: &str = ".mcp.json";
/// The manifest of a plugin, in its folder.
const MANIFEST: &str = ".claude-plugin/plugin.json";
/// The hooks of a plugin, in its folder.
const HOOKS: &str = "hooks/hooks.json";
/// The plugins of a marketplace, in its folder.
const MARKET: &str = ".claude-plugin/marketplace.json";
/// The marketplaces that the person added by a command, in the folder of the profile.
const KNOWN_MARKETS: &str = "plugins/known_marketplaces.json";
/// What lies in the folder of a plugin and is no part of it, as long as no file of the plugin names it.
const NO_PART: [&str; 3] = [".git", ".ds_store", "thumbs.db"];

/// The words for what stands there in a form that Hive does not read.
const OTHER: &str = "in a form that Hive does not read";
/// Why a name is not looked at that leads to another machine, to a device or to nowhere that is known.
const AWAY: &str = "it leads where Hive does not look";

/// The most names that are looked at in the folders of one launch.
const MOST_NAMES: usize = 20_000;
/// The most bytes of a file that is read here.
const MOST_BYTES: u64 = 1024 * 1024;
/// The most bytes of the files of all plugins in folders of skills.
const MOST_OF_PLUGINS: u64 = 32 * MOST_BYTES;

/// What a thing that is brought is, in the order in which the list names it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
    /// A plugin whose code runs inside the harness, and may let a call through that Hive holds back.
    Mod,
    /// A hook that is not Hive's, or a program that a plugin has run for the whole session.
    Hook,
    /// A server of the Model Context Protocol, or of a language.
    Server,
    /// A plugin.
    Plugin,
    /// A place that plugins come from, with what runs for it.
    Marketplace,
    /// A mode of permissions that asks less than that of a launch.
    Mode,
    /// The variables of a settings file, by their names.
    Variable,
    /// A setting that is not known to do nothing.
    Setting,
    /// A file of which the print holds all: its head has members that are not known to do nothing, or it
    /// does not read.
    File,
    /// A folder that is added to the workspace.
    Folder,
    /// A rule that allows a call.
    Allowed,
    /// The managed settings of the machine.
    Managed,
}

/// One thing that the folder or the profile brings.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Found {
    /// What it is.
    pub kind: Kind,
    /// The file that brings it, as a person names it.
    pub place: String,
    /// Its name or its command (the module doc).
    pub words: String,
    /// Whether a yes is asked for it: it is part of the print.
    pub is_asked_for: bool,
}

/// What a launch in this folder on this profile has to have a yes for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asks {
    /// Nothing: nothing is brought that the print holds.
    Nothing,
    /// The list with this print, 64 hexadecimal digits.
    Print(String),
    /// Nobody can say it: a file did not read ([`Brings::unread`]), so no yes would say what it is for.
    Unknown,
}

/// What the folder and the profile of a launch bring.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Brings {
    found: Vec<Found>,
    unread: BTreeSet<String>,
    asks: Asks,
}

impl Brings {
    /// What was found, in the order of the module doc.
    pub fn found(&self) -> &[Found] {
        &self.found
    }

    /// The files and the folders that are there and were not read, as a person names them, each with the reason.
    pub fn unread(&self) -> impl Iterator<Item = &str> {
        self.unread.iter().map(String::as_str)
    }

    /// What the launch has to have a yes for.
    pub fn asks(&self) -> &Asks {
        &self.asks
    }
}

/// What a launch in `workspace` on `profile` brings, whose settings files are `settings`
/// ([`super::control::settings`]). `set_up` is the settings file of the profile as Hive's setup left it
/// ([`crate::setup::Record::after`]): the hooks of Hive in it, and no others, are passed over in the profile.
pub fn brings(
    profile: &Path,
    workspace: &Path,
    settings: &Settings,
    set_up: Option<&[u8]>,
) -> Brings {
    let home = std::env::home_dir();
    look(profile, workspace, settings, set_up, home.as_deref(), None)
}

/// [`brings`] for a person whose home folder is `home`, which goes no higher than `top`.
fn look(
    profile: &Path,
    workspace: &Path,
    settings: &Settings,
    set_up: Option<&[u8]>,
    home: Option<&Path>,
    top: Option<&Path>,
) -> Brings {
    let mut look = Look {
        left: MOST_OF_PLUGINS,
        of_hive: set_up.map(hives_hooks).unwrap_or_default(),
        ..Look::default()
    };
    // As the check of a launch has it, one of these two with nothing in it sets nothing.
    let says = |bytes: &&[u8]| !bytes.trim_ascii().is_empty();
    let served = settings.served.as_deref().filter(says);
    let policy = settings.policy.as_deref().map(str::as_bytes).filter(says);
    for (at, bytes, base) in [
        (Where::Profile, settings.profile.as_deref(), profile),
        (Where::Served, served, profile),
        (Where::OfUser, policy, profile),
        (Where::Project, settings.project.as_deref(), workspace),
        (Where::Local, settings.local.as_deref(), workspace),
        (Where::RootLocal, settings.root_local.as_deref(), workspace),
    ] {
        if let Some(bytes) = bytes {
            look.settings(at, bytes, place(&Disk, base).as_ref());
        }
    }
    if !settings.managed.is_empty() {
        let words = "they stand, and are the policy of whoever runs the machine";
        look.named(Kind::Managed, &Where::Managed.to_string(), words);
    }
    match place(&Disk, profile) {
        Some(folder) => {
            look.texts(&folder, "the profile's ", &TEXTS);
            let record = format!("the profile's {KNOWN_MARKETS}");
            let known = look.json(&folder, KNOWN_MARKETS, &record);
            for (name, entry) in known.as_object().into_iter().flatten() {
                if look.used.contains(name) {
                    look.known(name, entry, &record, &folder);
                }
            }
            for (name, at) in look.names_in(&folder, SYNCED_PLUGINS, "the profile's ") {
                if let Led::Folder(account) = at {
                    let place = format!("the profile's {SYNCED_PLUGINS}/{name}/");
                    look.synced(&account, &name, &place);
                }
            }
        }
        None => look.unread("the profile", AWAY),
    }
    look.markets();
    look.checkout(workspace, home, top);
    look.said()
}

/// Where a name in a folder leads.
pub(crate) enum Led {
    Nothing,
    File(Spelling),
    Folder(Spelling),
    Unread,
}

/// Where `name` leads, which a file in `folder` may name.
pub(crate) fn led(folder: &Spelling, name: &str) -> Led {
    let Some(path) = folder.from_here(name) else {
        return Led::Unread;
    };
    match way(&Disk, &path, folder) {
        Way::Nothing => Led::Nothing,
        Way::To(path, Stands::File) => Led::File(path),
        Way::To(path, Stands::Folder) => Led::Folder(path),
        Way::To(..) | Way::Elsewhere => Led::Unread,
    }
}

/// The search of one launch.
#[derive(Default)]
struct Look {
    /// What was found, each with what the print holds of it beside its words, or `None` where it is no part
    /// of the print. A value of a variable or of a header may stand there, so it goes no further than this.
    found: Vec<(Found, Option<Vec<u8>>)>,
    unread: BTreeSet<String>,
    /// The folders that were looked into, each with what was looked for in it, so that a link that leads back
    /// ends the way.
    seen: BTreeSet<(&'static str, String)>,
    names: usize,
    /// The bytes that the files of plugins may still hold.
    left: u64,
    /// The hooks that Hive's setup wrote into the profile.
    of_hive: Vec<Value>,
    /// The marketplaces of which a settings file turns a plugin on.
    used: BTreeSet<String>,
    /// The marketplaces that are a folder on this node: the name, the folder that a path of it is read from,
    /// and its path.
    markets: Vec<(String, Spelling, String)>,
}

impl Look {
    /// The list, with its one print.
    fn said(mut self) -> Brings {
        self.found.sort();
        self.found.dedup();
        let mut digest = Sha256::new();
        for (one, whole) in &self.found {
            let Some(whole) = whole else { continue };
            let kind = format!("{:?}", one.kind);
            for part in [
                kind.as_bytes(),
                one.place.as_bytes(),
                one.words.as_bytes(),
                whole,
            ] {
                digest.update((part.len() as u64).to_be_bytes());
                digest.update(part);
            }
        }
        let asks = if !self.unread.is_empty() {
            Asks::Unknown
        } else if self.found.iter().all(|(_, whole)| whole.is_none()) {
            Asks::Nothing
        } else {
            let digest: [u8; 32] = digest.finalize().into();
            Asks::Print(digest.map(|byte| format!("{byte:02x}")).concat())
        };
        Brings {
            found: self.found.into_iter().map(|(one, _)| one).collect(),
            unread: self.unread,
            asks,
        }
    }

    fn unread(&mut self, place: &str, why: impl Display) {
        self.unread.insert(format!("{place}: {why}"));
    }

    fn push(&mut self, kind: Kind, place: &str, words: String, whole: Option<Vec<u8>>) {
        let found = Found {
            kind,
            place: place.to_owned(),
            words,
            is_asked_for: whole.is_some(),
        };
        self.found.push((found, whole));
    }

    /// Names a thing that is part of the print, with all that stands behind its words.
    fn held(
        &mut self,
        kind: Kind,
        place: &str,
        words: impl Into<String>,
        whole: impl Into<Vec<u8>>,
    ) {
        self.push(kind, place, words.into(), Some(whole.into()));
    }

    /// Names a thing that is no part of the print.
    fn named(&mut self, kind: Kind, place: &str, words: &str) {
        self.push(kind, place, words.to_owned(), None);
    }

    /// Names a rule that allows a call, which the print holds where it allows a whole tool.
    fn allowed(&mut self, place: &str, rule: &str) {
        let whole = allows_a_whole_tool(rule).then(Vec::new);
        self.push(Kind::Allowed, place, quoted(rule), whole);
    }

    /// Names a mode of permissions, where it asks less than the one of a launch. `manual` is the other name of
    /// `default`.
    fn mode(&mut self, place: &str, mode: &Value) {
        let asks = [Mode::Default, Mode::Plan, Mode::DontAsk].map(Mode::word);
        let mode = mode.as_str().unwrap_or(OTHER);
        if mode != "manual" && !asks.contains(&mode) {
            self.held(Kind::Mode, place, quoted(mode), mode);
        }
    }

    /// What the folders of the workspace bring, those of each folder above it, and those of the main
    /// checkout.
    fn checkout(&mut self, workspace: &Path, home: Option<&Path>, top: Option<&Path>) {
        let placed = |folder: &Path| place(&Disk, folder);
        let text = |folder: Option<&Path>| folder.and_then(placed).map(|at| at.text().to_owned());
        let (home, top) = (text(home), text(top));
        let Some(workspace) = placed(workspace).filter(|at| !is_unsure(at)) else {
            return self.unread("the workspace", AWAY);
        };
        // The root of the checkout, once the way up has come to it.
        let mut root = None;
        let mut is_below_home = true;
        for (above, at) in workspace.ancestors().into_iter().enumerate() {
            let named = match above {
                0 => "the workspace's ".to_owned(),
                _ => "../".repeat(above),
            };
            // Below an automounted folder every name is a machine, so nothing stands there for a session.
            let is_asked = |name: &str| {
                let path = at.from_here(name);
                above == 0 || path.is_some_and(|path| path.may_be_asked(&at))
            };
            if is_asked(SERVERS) {
                self.file_of_servers(&at, SERVERS, &named);
            }
            is_below_home &= above == 0 || home.as_deref() != Some(at.text());
            if root.is_none() && is_below_home && is_asked(OWN) {
                self.own(&at, &named, &TEXTS);
                if !matches!(led(&at, ".git"), Led::Nothing) {
                    root = Some(at.clone());
                }
            }
            if top.as_deref() == Some(at.text()) {
                break;
            }
        }
        let Some(root) = root else { return };
        let main = match repository_root(Path::new(root.text())) {
            Ok(Some(main)) => placed(&main),
            Ok(None) | Err(_) => None,
        };
        let Some(main) = main else {
            return self.unread(
                "the main checkout",
                "its files of git do not say where it is",
            );
        };
        if main.text() != root.text() {
            let is_lacking = |name: &&str| {
                let own = led(&root, &format!("{OWN}/{name}"));
                matches!(own, Led::Nothing)
            };
            let lacking = Vec::from_iter(TEXTS.into_iter().filter(is_lacking));
            self.own(&main, "the main checkout's ", &lacking);
        }
    }

    /// What the folder of settings in `folder` brings, but for the settings themselves.
    fn own(&mut self, folder: &Spelling, named: &str, texts: &[&'static str]) {
        match led(folder, OWN) {
            Led::Folder(own) => self.texts(&own, &format!("{named}{OWN}/"), texts),
            Led::Nothing | Led::File(_) => {}
            Led::Unread => self.unread(&format!("{named}{OWN}"), AWAY),
        }
    }

    /// What a settings file brings. An empty value sets nothing in a member that Hive knows. In any other it may:
    /// an empty list of what is allowed allows nothing.
    fn settings(&mut self, at: Where, bytes: &[u8], base: Option<&Spelling>) {
        let place = &at.to_string();
        let whole = parsed(bytes).unwrap_or_default();
        let Some(settings) = whole.as_object() else {
            return self.unread(place, "it is no object of JSON");
        };
        for (key, value) in settings {
            match key.as_str() {
                "hooks" => self.hooks(place, &whole, at == Where::Profile),
                "enabledPlugins" => {
                    for (plugin, on) in self.members(Kind::Plugin, place, &whole, key) {
                        let is_off = *on == Value::Bool(false);
                        if let Some((_, market)) = plugin.rsplit_once('@').filter(|_| !is_off) {
                            self.used.insert(market.to_owned());
                        }
                        let off = if is_off { ", turned off" } else { "" };
                        // The person turned it off in the profile, and a folder does it for them.
                        if !(is_off && at == Where::Profile) {
                            let words = format!("{}{off}", quoted(plugin));
                            self.held(Kind::Plugin, place, words, on.to_string());
                        }
                    }
                }
                "extraKnownMarketplaces" | "additionalMarketplaces" => {
                    for (name, entry) in self.members(Kind::Marketplace, place, &whole, key) {
                        let words = format!("{}: {}", quoted(name), sources(entry));
                        self.held(Kind::Marketplace, place, words, entry.to_string());
                        if let Some(base) = base {
                            self.market(name, entry, None, base);
                        }
                    }
                }
                "permissions" if value.is_object() => self.permissions(place, value),
                "permissions" | "env" if is_empty(value) => {}
                key if is_calm(CALM, key) => {}
                key if SYNCS.contains(&key) && *value == Value::Bool(false) => {}
                "env" => self.held(Kind::Variable, place, names(value), value.to_string()),
                key => self.setting(place, key, key, value),
            }
        }
    }

    /// Names a setting, or a member of a manifest, that is not known to do nothing. `name` is its path and
    /// `key` the last part of it.
    fn setting(&mut self, place: &str, name: &str, key: &str, value: &Value) {
        let words = format!("{}: {}", quoted(name), says(key, value));
        self.held(Kind::Setting, place, words, value.to_string());
    }

    /// The permissions of a settings file.
    fn permissions(&mut self, place: &str, permissions: &Value) {
        for (key, value) in permissions.as_object().into_iter().flatten() {
            match (key.as_str(), texts_of(value)) {
                ("allow", Some(rules)) => {
                    rules.iter().for_each(|rule| self.allowed(place, rule));
                }
                ("additionalDirectories", Some(folders)) => {
                    folders
                        .iter()
                        .for_each(|folder| self.held(Kind::Folder, place, quoted(folder), *folder));
                }
                ("defaultMode", _) => self.mode(place, value),
                ("ask" | "deny" | "disableBypassPermissionsMode", _) => {}
                (key, _) => self.setting(place, &format!("permissions.{key}"), key, value),
            }
        }
    }

    /// The members of an object below `key`. What stands there in another form is named as such, and is a
    /// path where a plugin keeps it in a file of its own.
    fn members<'v>(
        &mut self,
        kind: Kind,
        place: &str,
        value: &'v Value,
        key: &str,
    ) -> impl Iterator<Item = (&'v String, &'v Value)> + use<'v> {
        let below = value.get(key).filter(|below| !is_empty(below));
        if let Some(other) = below.filter(|below| !below.is_object()) {
            let words = format!("{key}: {}", other.as_str().map_or(OTHER.to_owned(), named));
            self.held(kind, place, words, other.to_string());
        }
        below.and_then(Value::as_object).into_iter().flatten()
    }

    /// The hooks of a settings file, of a plugin or of a head. In the profile those that Hive's setup wrote are
    /// passed over. Hive writes none into a folder, so one there that looks like Hive's is named.
    fn hooks(&mut self, place: &str, value: &Value, is_profile: bool) {
        // The manifest of a plugin may list them, and files that hold some.
        if let Some(list) = value.get("hooks").and_then(Value::as_array) {
            let one = |hooks: &Value| json!({ "hooks": hooks });
            return list
                .iter()
                .for_each(|item| self.hooks(place, &one(item), false));
        }
        for (point, groups) in self.members(Kind::Hook, place, value, "hooks") {
            let whole = std::slice::from_ref(groups);
            for group in groups.as_array().map_or(whole, Vec::as_slice) {
                let Some(handlers) = group.get("hooks").and_then(Value::as_array) else {
                    let words = format!("{}: {OTHER}", quoted(point));
                    self.held(Kind::Hook, place, words, group.to_string());
                    continue;
                };
                let matcher = group.get("matcher").filter(|of| of.as_str() != Some(""));
                let of = match matcher {
                    None => String::new(),
                    Some(of) => format!(" of {}", of.as_str().map_or(OTHER.to_owned(), quoted)),
                };
                for handler in handlers {
                    if !(is_profile && self.of_hive.contains(handler)) {
                        let words = format!("{}{of}: {}", quoted(point), runs(handler));
                        self.held(Kind::Hook, place, words, group.to_string());
                    }
                }
            }
        }
    }

    /// The servers of a file of servers, of the manifest of a plugin or of a head. The head of an agent may
    /// list them, some by their names alone.
    fn servers(&mut self, place: &str, value: &Value) {
        let one = |servers: &Value| json!({ "mcpServers": servers });
        if let Some(list) = value.get("mcpServers").and_then(Value::as_array) {
            return list.iter().for_each(|item| self.servers(place, &one(item)));
        }
        for (name, server) in self.members(Kind::Server, place, value, "mcpServers") {
            let words = format!("{}: {}", quoted(name), runs(server));
            self.held(Kind::Server, place, words, server.to_string());
        }
    }

    /// The servers of the file `name` in `folder`. A plugin may write them without the key around them, as
    /// those of a language always are.
    fn file_of_servers(&mut self, folder: &Spelling, name: &str, place: &str) {
        let place = format!("{place}{name}");
        let servers = self.json(folder, name, &place);
        let bare = json!({ "mcpServers": servers });
        let has_key = servers.get("mcpServers").is_some();
        self.servers(&place, if has_key { &servers } else { &bare });
    }

    /// The skills, the commands and the agents of a folder, as far as `texts` names them, whose files are
    /// named behind `place`.
    fn texts(&mut self, folder: &Spelling, place: &str, texts: &[&'static str]) {
        for &name in texts {
            let inside = self.names_in(folder, name, place);
            let place = format!("{place}{name}/");
            if name == "skills" {
                self.skills(inside, &place, 0);
            } else {
                self.markdown(name, inside, &place);
            }
        }
    }

    /// The skills of a folder. A skill is a plugin as well where its folder holds the manifest of one. Below each
    /// of them there may be more for so many `levels`, as the skills of an account of claude.ai.
    fn skills(&mut self, inside: Vec<(String, Led)>, place: &str, levels: u8) {
        for (name, at) in inside {
            let Led::Folder(skill) = at else { continue };
            let place = format!("{place}{name}/");
            self.head(led(&skill, "SKILL.md"), &format!("{place}SKILL.md"));
            if !matches!(led(&skill, MANIFEST), Led::Nothing) {
                self.plugin(&skill, &name, &place);
            }
            let levels = if name == SYNCED { 2 } else { levels };
            if levels > 0 {
                let inside = self.inside("skills", &skill, &place);
                self.skills(inside, &place, levels - 1);
            }
        }
    }

    /// The commands or the agents of a folder: each text in it and in every folder below.
    fn markdown(&mut self, role: &'static str, inside: Vec<(String, Led)>, place: &str) {
        for (name, at) in inside {
            let named = format!("{place}{name}");
            match at {
                Led::Folder(at) => {
                    let place = format!("{named}/");
                    let inside = self.inside(role, &at, &place);
                    self.markdown(role, inside, &place);
                }
                at if name.to_lowercase().ends_with(".md") => self.head(at, &named),
                _ => {}
            }
        }
    }

    /// The names in the folder `name` of `folder`, where one stands there.
    fn names_in(
        &mut self,
        folder: &Spelling,
        name: &'static str,
        place: &str,
    ) -> Vec<(String, Led)> {
        match led(folder, name) {
            Led::Folder(at) => return self.inside(name, &at, &format!("{place}{name}/")),
            Led::Nothing | Led::File(_) => {}
            Led::Unread => self.unread(&format!("{place}{name}"), AWAY),
        }
        Vec::new()
    }

    /// The names in a folder with what stands there, in the order of the names. A folder that was looked
    /// into before for the same gives none, and neither does a name that leads nowhere.
    fn inside(&mut self, role: &'static str, folder: &Spelling, place: &str) -> Vec<(String, Led)> {
        let mut inside = Vec::new();
        if !self.seen.insert((role, folder.text().to_owned())) {
            return inside;
        }
        let entries = match fs::read_dir(folder.text()) {
            Ok(entries) => entries,
            Err(error) => {
                self.unread(place, error);
                return inside;
            }
        };
        for entry in entries {
            self.names += 1;
            let entry = match entry {
                Ok(entry) if self.names <= MOST_NAMES => entry,
                Ok(_) => {
                    self.unread(place, "it holds more names than Hive looks through");
                    break;
                }
                Err(error) => {
                    self.unread(place, error);
                    break;
                }
            };
            let name = entry.file_name();
            // A link alone is walked: what the folder says of any other name is what stands there.
            let path = name.to_str().and_then(|name| folder.from_here(name));
            let path = path.filter(|path| path.may_be_asked(folder));
            let name = name.to_string_lossy().into_owned();
            let at = match (entry.file_type(), path) {
                (Ok(is), Some(path)) if is.is_dir() => Led::Folder(path),
                (Ok(is), Some(path)) if is.is_file() => Led::File(path),
                (Ok(is), Some(_)) if is.is_symlink() => led(folder, &name),
                _ => Led::Unread,
            };
            match at {
                Led::Unread => self.unread(&format!("{place}{name}"), AWAY),
                at => inside.push((name, at)),
            }
        }
        inside.sort_by(|(one, _), (other, _)| one.cmp(other));
        inside
    }

    /// The bytes of a file that stands, and `None` where none does or it does not read.
    fn bytes(&mut self, at: Led, place: &str, most: u64) -> Option<Vec<u8>> {
        match at {
            Led::File(file) => match Disk.bytes(file.text(), most) {
                Ok(bytes) => return Some(bytes),
                Err(error) => self.unread(place, error),
            },
            Led::Nothing | Led::Folder(_) => {}
            Led::Unread => self.unread(place, AWAY),
        }
        None
    }

    /// The value of a file of JSON in `folder`, which is null where none stands there. One that is no JSON is
    /// named as such, and gives nothing.
    fn json(&mut self, folder: &Spelling, name: &str, place: &str) -> Value {
        let Some(bytes) = self.bytes(led(folder, name), place, MOST_BYTES) else {
            return Value::Null;
        };
        parsed(&bytes).unwrap_or_else(|| {
            self.held(Kind::File, place, "it does not read as JSON", bytes);
            Value::Null
        })
    }

    /// The plugins that claude.ai put there for an account, each in a folder. A file beside them is the harness's
    /// own, as the note that it writes anew at each start, and no part of the print. A folder with a manifest is
    /// no account and a plugin itself.
    fn synced(&mut self, account: &Spelling, name: &str, place: &str) {
        let named = |name: &str| format!("{name}@{SYNCED}");
        if !matches!(led(account, MANIFEST), Led::Nothing) {
            return self.plugin(account, &named(name), place);
        }
        for (name, at) in self.inside(SYNCED_PLUGINS, account, place) {
            if let Led::Folder(plugin) = at {
                self.plugin(&plugin, &named(&name), &format!("{place}{name}/"));
            }
        }
    }

    /// What a plugin brings that lies in a folder of skills, or that claude.ai put there. The print holds its
    /// files, as the module doc says, and the list its parts by their names, with the hooks, the servers and the
    /// programs that stand where a plugin has them. One to which a second link leads is named once.
    fn plugin(&mut self, folder: &Spelling, name: &str, place: &str) {
        if !self.seen.insert(("plugin", folder.text().to_owned())) {
            return;
        }
        // The walk has an end of its own, since a plugin may lie in another one, and is named all the same.
        let seen = std::mem::take(&mut self.seen);
        let (mut files, mut parts) = (Sha256::new(), Vec::new());
        let mut open = vec![(Led::Folder(folder.clone()), String::new(), false)];
        // What is no part of the plugin as long as no text of it names it, and what of it was named.
        let mut passed: Vec<(&str, Led, String)> = Vec::new();
        let mut named = BTreeSet::new();
        while let Some((at, path, is_named)) = open.pop().or_else(|| {
            let at = passed.iter().position(|(part, ..)| named.contains(part))?;
            let (_, at, path) = passed.remove(at);
            Some((at, path, true))
        }) {
            if let Led::Folder(at) = at {
                let below = if path.is_empty() { path } else { path + "/" };
                for (name, at) in self.inside("plugin", &at, &format!("{place}{below}")) {
                    let lower = name.to_lowercase();
                    let path = format!("{below}{name}");
                    if let Some(part) = NO_PART.into_iter().find(|part| *part == lower) {
                        passed.push((part, at, path));
                    } else if !(lower.ends_with(".log") && matches!(at, Led::File(_))) {
                        if below.is_empty() {
                            parts.push(quoted(&name));
                        }
                        open.push((at, path, is_named));
                    }
                }
                continue;
            }
            // Git keeps large files, which count by their size: a plugin that speaks of git has to have a print.
            let size = match &at {
                Led::File(file) if is_named => fs::metadata(file.text()).map_or(0, |of| of.len()),
                _ => 0,
            };
            let bytes = if size > self.left.min(MOST_BYTES) {
                Some(size.to_be_bytes().to_vec())
            } else {
                self.bytes(at, &format!("{place}{path}"), self.left)
            };
            let Some(bytes) = bytes else { continue };
            named.extend(no_part_in(&bytes));
            self.left = self.left.saturating_sub(bytes.len() as u64);
            for part in [path.as_bytes(), &bytes] {
                files.update((part.len() as u64).to_be_bytes());
                files.update(part);
            }
        }
        self.seen = seen;
        if parts.is_empty() {
            return;
        }
        let words = format!("{}, with {}", quoted(name), parts.join(", "));
        self.held(Kind::Plugin, place, words, files.finalize().to_vec());
        let named = |file: &str| format!("{place}{file}");
        let manifest = self.json(folder, MANIFEST, &named(MANIFEST));
        self.manifest(&named(MANIFEST), &manifest);
        let hooks = self.json(folder, HOOKS, &named(HOOKS));
        if hooks.get("modules").is_some() {
            self.held(Kind::Mod, &named(HOOKS), quoted(name), "");
        }
        self.hooks(&named(HOOKS), &hooks, false);
        for file in [SERVERS, ".lsp.json"] {
            self.file_of_servers(folder, file, place);
        }
        let file = "monitors/monitors.json";
        let monitors = self.json(folder, file, &named(file));
        self.monitors(&named(file), &monitors);
        self.head(led(folder, "SKILL.md"), &named("SKILL.md"));
        self.texts(folder, place, &TEXTS);
    }

    /// What the manifest of a plugin sets itself. A path in it is named as it is written, and the harness takes
    /// none that leads out of the plugin.
    fn manifest(&mut self, place: &str, manifest: &Value) {
        self.hooks(place, manifest, false);
        self.servers(place, manifest);
        for (key, value) in manifest.as_object().into_iter().flatten() {
            match key.as_str() {
                "hooks" | "mcpServers" => {}
                "lspServers" => self.servers(place, &json!({ "mcpServers": value })),
                "monitors" => self.monitors(place, value),
                "experimental" if value.is_object() => self.manifest(place, value),
                key if is_calm(CALM_OF_MANIFEST, key) => {}
                key => self.setting(place, key, key, value),
            }
        }
    }

    /// A marketplace that is used, by the record of the harness: where it came from and where it lies. What else
    /// stands there, as the time of the last look at it, is no part of the print.
    fn known(&mut self, name: &str, entry: &Value, place: &str, base: &Spelling) {
        const LIES: &str = "installLocation";
        let lies = entry.get(LIES);
        let at = lies.and_then(Value::as_str);
        let words = at.map_or(String::new(), |at| format!(", in {}", named(at)));
        let words = format!("{}: {}{words}", quoted(name), sources(entry));
        let held = json!({ "source": entry.get("source"), LIES: lies });
        self.held(Kind::Marketplace, place, words, held.to_string());
        self.market(name, entry, at, base);
    }

    /// Keeps the marketplace `name` for [`Look::markets`] where its entry says that it is a folder or a file on
    /// this node. It lies at `at`, which is what the harness recorded, or without that where the harness takes it
    /// from the entry: at the folder itself, or two folders above the file. `base` is what a path is read from.
    fn market(&mut self, name: &str, entry: &Value, at: Option<&str>, base: &Spelling) {
        let text = |key: &str| entry.pointer(key).and_then(Value::as_str);
        let path = text("/source/path");
        let path = match text("/source/source") {
            Some("directory") => at.or(path).map(str::to_owned),
            Some("file") => at.map(str::to_owned).or(path.map(|path| {
                let above = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
                format!("{}..", &path[..above])
            })),
            _ => None,
        };
        if let Some(path) = path {
            self.markets.push((name.to_owned(), base.clone(), path));
        }
    }

    /// The plugins of each marketplace that is a folder or a file on this node, where one of them is on: the
    /// harness loads such a plugin from there at each start, and no copy of it.
    fn markets(&mut self) {
        for (name, base, path) in std::mem::take(&mut self.markets) {
            if !self.used.contains(&name) {
                continue;
            }
            let place = format!("the marketplace {name}'s ");
            // What stands there decides. The harness records a folder, and takes a file as well, with the plugins
            // beside it.
            let file = path.rfind(['/', '\\']).map_or(0, |at| at + 1);
            let (folder, market) = match led(&base, &path) {
                Led::File(_) => (format!("{}.", &path[..file]), &path[file..]),
                _ => (path.clone(), MARKET),
            };
            let root = match led(&base, &folder) {
                Led::Folder(root) => root,
                Led::Nothing | Led::File(_) => continue,
                Led::Unread => {
                    self.unread(&place, AWAY);
                    continue;
                }
            };
            let file = format!("{place}{market}");
            let market = self.json(&root, market, &file);
            let below = market
                .pointer("/metadata/pluginRoot")
                .and_then(Value::as_str);
            let plugins = market.get("plugins").and_then(Value::as_array);
            for plugin in plugins.into_iter().flatten() {
                let name = plugin.get("name").and_then(Value::as_str).unwrap_or(OTHER);
                let words = format!("{}: {}", quoted(name), sources(plugin));
                self.held(Kind::Plugin, &file, words, plugin.to_string());
                self.hooks(&file, plugin, false);
                self.servers(&file, plugin);
                let Some(source) = plugin.get("source").and_then(Value::as_str) else {
                    continue;
                };
                let source = match below {
                    Some(below) if !source.starts_with('.') => format!("{below}/{source}"),
                    _ => source.to_owned(),
                };
                let place = format!("{place}{name}/");
                match led(&root, &source) {
                    Led::Folder(plugin) => self.plugin(&plugin, name, &place),
                    Led::Nothing | Led::File(_) => {}
                    Led::Unread => self.unread(&place, AWAY),
                }
            }
        }
    }

    /// The programs that a plugin has run for the whole session.
    fn monitors(&mut self, place: &str, monitors: &Value) {
        let whole = std::slice::from_ref(monitors);
        let monitors = monitors.as_array().map_or(whole, Vec::as_slice);
        for one in monitors.iter().filter(|one| !one.is_null()) {
            let words = one.as_str().map_or_else(|| runs(one), named);
            self.held(Kind::Hook, place, words, one.to_string());
        }
    }

    /// What the head of a skill, a command or an agent brings.
    fn head(&mut self, at: Led, place: &str) {
        let Some(bytes) = self.bytes(at, place, MOST_BYTES) else {
            return;
        };
        let (text, value) = match head::read(&bytes) {
            Head::Nothing => return,
            Head::Of(text, value) => (text, value),
            Head::Unclear => {
                let words = "its head does not read, and may bring anything of this list";
                return self.held(Kind::File, place, words, bytes);
            }
        };
        let mut acts = Vec::new();
        for (key, value) in value.as_object().into_iter().flatten() {
            match key.as_str() {
                "hooks" | "mcpServers" | "allowed-tools" | "permissionMode" if is_empty(value) => {}
                "permissionMode" => self.mode(place, value),
                "allowed-tools" => match head::rules(value) {
                    Some(rules) => rules.iter().for_each(|rule| self.allowed(place, rule)),
                    None => acts.push(key.as_str()),
                },
                key => acts.push(key),
            }
        }
        if !acts.is_empty() {
            let acts = Vec::from_iter(acts.into_iter().map(quoted));
            let words = format!("its head sets {}", acts.join(", "));
            self.held(Kind::File, place, words, text);
            self.hooks(place, &value, false);
            self.servers(place, &value);
        }
    }
}

/// The value of a text of JSON, past a mark of the encoding, or `None` where it is none.
fn parsed(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes.strip_prefix(BOM).unwrap_or(bytes)).ok()
}

/// Whether a list of names that do nothing holds this one.
fn is_calm(calm: &str, name: &str) -> bool {
    calm.split_whitespace().any(|one| one == name)
}

/// What the list says of a setting: whether it is on, the command of one that names a program, an address, the
/// paths of a part of a plugin, or the names in it. Any other text may hold a secret, and is not shown.
fn says(key: &str, value: &Value) -> String {
    let is_program = ["Helper", "Refresh", "Export"]
        .iter()
        .any(|end| key.ends_with(end));
    let is_part = ["agents", "commands", "outputStyles", "skills", "themes"].contains(&key);
    match value {
        Value::Bool(_) | Value::Null => value.to_string(),
        Value::String(text) if is_program || is_part || is_address(text) => named(text),
        Value::String(_) | Value::Number(_) => "not shown here".to_owned(),
        Value::Object(_) if is_part => format!("{}, {}", names(value), sources(value)),
        Value::Object(_) => names(value),
        Value::Array(items) => match texts_of(value).filter(|_| is_part) {
            Some(texts) => Vec::from_iter(texts.into_iter().map(named)).join(", "),
            None => format!("a list of {}", items.len()),
        },
    }
}

/// Where a marketplace or a plugin of it comes from and what runs for it, which its entry says at several depths.
fn sources(entry: &Value) -> String {
    fn all(value: &Value, says: &mut Vec<String>) {
        let below = value.as_array().into_iter().flatten();
        below.for_each(|item| all(item, says));
        for (key, below) in value.as_object().into_iter().flatten() {
            match (key.as_str(), below) {
                ("source" | "repo" | "path" | "package", Value::String(text)) => {
                    says.push(format!("{key} {}", named(text)));
                }
                ("env" | "headers" | "hooks" | "mcpServers", _) => {}
                _ => all(below, says),
            }
        }
        let runs = runs(value);
        if runs != OTHER {
            says.push(runs);
        }
    }
    let mut says = Vec::new();
    all(entry, &mut says);
    if says.is_empty() {
        return OTHER.to_owned();
    }
    says.join(", ")
}

/// The hooks of Hive in the settings file of a profile as setup left it.
fn hives_hooks(set_up: &[u8]) -> Vec<Value> {
    let set_up = parsed(set_up).unwrap_or_default();
    let points = set_up.get("hooks").and_then(Value::as_object);
    let groups = points.into_iter().flat_map(|points| points.values());
    let groups = groups.filter_map(Value::as_array).flatten();
    let handlers = groups.filter_map(|group| group.get("hooks")?.as_array());
    let of_hive = handlers
        .flatten()
        .filter(|one| is_hives_own_handler(one, &[]));
    of_hive.cloned().collect()
}

/// What of [`NO_PART`] a file of a plugin names, in its JSON or in its head: in a path, in a command or in a
/// sentence, and not alone or beside a star, as in a list of what is ignored. Windows takes a name with dots or
/// blanks behind it for the name without them, and has a short one for each.
fn no_part_in(bytes: &[u8]) -> Vec<&'static str> {
    fn add(value: &Value, named: &mut Vec<&'static str>) {
        match value {
            Value::String(text) => {
                let ends = |sign: char| "/\\\"'`;|&<>()=".contains(sign) || sign.is_whitespace();
                let parts = text.split(ends).filter(|part| !part.is_empty());
                let parts = parts.map(|part| part.trim_end_matches(['.', ' ']).to_lowercase());
                let parts = Vec::from_iter(parts);
                for (at, part) in parts.iter().enumerate() {
                    let beside = &parts[at.saturating_sub(1)..parts.len().min(at + 2)];
                    let is_a_name = beside.len() > 1 && !beside.iter().any(|one| one.contains('*'));
                    let of_git = part.starts_with("git~").then_some(NO_PART[0]);
                    let part = of_git.or(NO_PART.into_iter().find(|one| one == part));
                    named.extend(part.filter(|_| is_a_name));
                }
            }
            Value::Object(members) => members.values().for_each(|one| add(one, named)),
            Value::Array(items) => items.iter().for_each(|one| add(one, named)),
            _ => {}
        }
    }
    let of_a_head = || match head::read(bytes) {
        Head::Of(_, value) => Some(value),
        Head::Nothing | Head::Unclear => None,
    };
    let mut named = Vec::new();
    if let Some(value) = parsed(bytes).or_else(of_a_head) {
        add(&value, &mut named);
    }
    named
}

/// The names in a value, with nothing of what stands behind them.
fn names(value: &Value) -> String {
    match value.as_object() {
        Some(members) if members.is_empty() => "nothing in it".to_owned(),
        Some(members) => Vec::from_iter(members.keys().map(|name| quoted(name))).join(", "),
        None => OTHER.to_owned(),
    }
}

/// The texts of a list that holds nothing else.
fn texts_of(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

/// Whether a value sets nothing.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::Object(members) => members.is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

/// What a hook or a server runs and whom it asks: its type where it is no command, its command with its
/// arguments, its address, the tool of a server, the names of the variables that it sets or sends, and the
/// program that makes its headers.
fn runs(one: &Value) -> String {
    let text = |key: &str| one.get(key).and_then(Value::as_str);
    let kind = text("type").filter(|kind| !["command", "stdio"].contains(kind));
    let args = one.get("args").map_or(Some(Vec::new()), texts_of);
    let args = args.unwrap_or_else(|| vec![OTHER]);
    let sent = one.get("allowedEnvVars").filter(|sent| !is_empty(sent));
    let sent = sent.map(|sent| texts_of(sent).unwrap_or_else(|| vec![OTHER]));
    let says = [
        kind.map(quoted),
        text("command").map(|command| quoted(&[&[command], args.as_slice()].concat().join(" "))),
        text("url").map(address),
        text("tool").map(|tool| format!("the tool {}", quoted(tool))),
        text("server").map(|server| format!("of the server {}", quoted(server))),
        (one.get("env")).map(|env| format!("with the variables {}", names(env))),
        sent.map(|sent| format!("which sends the variables {}", quoted(&sent.join(", ")))),
        text("headersHelper").map(|program| format!("with headers by {}", quoted(program))),
    ];
    let says = Vec::from_iter(says.into_iter().flatten());
    if says.is_empty() {
        return OTHER.to_owned();
    }
    says.join(", ")
}

/// A text that a file chose, in quotes and with each sign of control and each quote in it written out, so that
/// it cannot speak for Hive. What stands behind the name of a key is left out.
fn quoted(text: &str) -> String {
    format!("{:?}", without_keys(text))
}

/// A name, a path or an address that a file chose.
fn named(text: &str) -> String {
    if is_address(text) {
        address(text)
    } else {
        quoted(text)
    }
}

fn is_address(text: &str) -> bool {
    text.contains("://") || text.starts_with("http")
}

/// A command without the words that may be a secret: the one behind `=` or `:` and a name such as `TOKEN`, and
/// the one behind a flag such as `--api-key`. A path stays, and so does all from a sign on that a shell acts
/// on, so that nothing that runs hides there.
fn without_keys(text: &str) -> String {
    const KEYS: &str = "auth basic bearer credential key passw secret token";
    let is_plain = |sign: char| sign.is_alphanumeric() || "-_.+/=%~:@,".contains(sign);
    let is_scheme = |word: &str| ["basic", "bearer"].contains(&word.to_lowercase().as_str());
    let mut says = String::new();
    let mut rest = text;
    while let Some(at) = rest.find([' ', '=', ':']) {
        let (before, behind) = rest.split_at(at + 1);
        says.push_str(before);
        let of_a_name = |sign: char| sign.is_alphanumeric() || "-_".contains(sign);
        let name = before[..at].rsplit(|sign| !of_a_name(sign)).next();
        let name = name.unwrap_or_default().to_lowercase();
        let is_named = !before.ends_with(' ') || name.starts_with('-') || is_scheme(&name);
        let is_key = is_named && KEYS.split(' ').any(|key| name.contains(key));
        let value = behind.trim_start_matches([' ', '"', '\'']);
        let length = value.find(|sign| !is_plain(sign)).unwrap_or(value.len());
        let is_shown = value.starts_with(['-', '.', '/', '~']) || is_scheme(&value[..length]);
        if is_key && !is_shown && length > 0 {
            says.push_str(&behind[..behind.len() - value.len()]);
            says.push_str("...");
            rest = &value[length..];
        } else {
            rest = behind;
        }
    }
    says + rest
}

/// An address without its query, its fragment and the user in it, where a secret may stand, and without a part
/// of its path that is long and holds a digit, as the key of a webhook does. One that a reader of addresses may
/// take for another host than the one that is seen here is not shown.
fn address(url: &str) -> String {
    let plain = url.split(['?', '#']).next().unwrap_or_default();
    let odd = |sign: char| sign == '\\' || sign.is_whitespace() || sign.is_control();
    let parts = plain.split_once("://").filter(|_| !url.contains(odd));
    let Some((scheme, rest)) = parts else {
        return format!("an address {OTHER}");
    };
    let mut parts = rest.split('/');
    let host = parts.next().and_then(|host| host.rsplit('@').next());
    let Some(host) = host.filter(|host| !host.is_empty()) else {
        return format!("an address {OTHER}");
    };
    let may_be_a_key = |part: &str| part.len() > 20 && part.contains(|c: char| c.is_ascii_digit());
    let path = parts.map(|part| if may_be_a_key(part) { "..." } else { part });
    let shown = Vec::from_iter(std::iter::once(host).chain(path)).join("/");
    format!("{:?}", format!("{scheme}://{shown}"))
}

/// Whether a rule allows every call of a tool that writes or runs, or every tool: it names no words behind
/// the tool, or none but a star.
fn allows_a_whole_tool(rule: &str) -> bool {
    let (tool, words) = rule.split_once('(').unwrap_or((rule, ""));
    let tool = tool.trim();
    let acts = [ToolClassName::Write, ToolClassName::Execute];
    let is_acting = TABLE
        .iter()
        .any(|(name, class)| *name == tool && acts.contains(class));
    let is_every = tool.contains('*') && !tool.starts_with("mcp__");
    (is_acting || is_every) && words.chars().all(|sign| "*:/\\.~) ".contains(sign))
}
