//! The world of the tests of the enforcement's facts: a home with its definition files, a log with
//! a session in a run below another, and the lines of cost that a test gives.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_adapter::{AdapterLevel, Declaration, IdScope};
use hive_api::contract::cost::{CostAmounts, CostLine};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::views::CostSum;
use hive_claude::adapter::declaration;
use hive_claude::versions::{self, worker};
use hive_core::account::{Account, AccountFields, AccountKind};
use hive_core::actor::Actor;
use hive_core::cost::{Count, Money, PriceTable, TokenCountFields, TokenCounts};
use hive_core::event::budget::{BudgetPlace, BudgetUnit, Set};
use hive_core::event::placement::Level;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, agent, run,
    session,
};
use hive_core::id::{
    AccountFingerprint, AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES,
    RunId, SessionId, WorkspaceId,
};
use hive_core::place::Folder;
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::spine::{Hosting, Project, ProjectFields, Trigger};
use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Root};
use hive_registry::kinds::accounts::ACCOUNTS_FILE;
use hive_registry::kinds::{self, prices, project};
use hive_registry::registry::{Origin, Registry, Snapshot};
use hive_router::rules::stood::Stood;
use hive_router::rules::ways::Why;
use hive_router::tiers::cost_of;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::places::Place;
use hive_testkit::runner::home::Home;

use super::budgets::Told;
use super::door::Door;
use super::door::testing::{by_what_is_kept, waiting};
use super::files::{Near, Stands};
use super::kept::{Keeper, Kept};
use super::line::Lines;
use super::prices::Prices;
use super::runs::Runs;
use super::types;
use super::uncounted;
use super::worker::{Around, Facts, NoFacts, facts};
use crate::enforce::{Spawn, WorkerType};

/// Makes a link at `at` to a folder. On Windows it is a junction, which every person may make.
pub(crate) fn links(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).expect("a link of a test");
    #[cfg(windows)]
    {
        // The command reads a `/` as the start of a switch.
        let plain = |path: &Path| -> std::path::PathBuf { path.components().collect() };
        let mut command = std::process::Command::new("cmd");
        command.args(["/C", "mklink", "/J"]);
        let made = command.arg(plain(at)).arg(plain(to)).output();
        let made = made.expect("the command of a test runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// The time `minutes` after nine on the first day of the tests.
pub fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_488_400_000 + minutes * 60_000).expect("a time of a test")
}

const fn random(n: u8) -> [u8; RANDOM_BYTES] {
    [n; RANDOM_BYTES]
}

pub fn project_id(n: u8) -> ProjectId {
    ProjectId::new(at(0), random(n))
}

pub fn run_id(n: u8) -> RunId {
    RunId::new(at(0), random(n))
}

pub fn agent_id(n: u8) -> AgentId {
    AgentId::new(at(0), random(n))
}

pub fn session_id(n: u8) -> SessionId {
    SessionId::new(at(0), random(n))
}

pub fn account_id(n: u8) -> AccountId {
    AccountId::new(at(0), random(n))
}

/// The id of the model that a short name gives in the newest version that Hive was tested with.
pub fn id_of(name: &str) -> &'static str {
    let (_, models) = worker::GIVEN.last().expect("a tested version has a row");
    let mut of = worker::NAMES.iter().zip(models);
    let of = of.find(|(one, _)| **one == name);
    of.unwrap_or_else(|| panic!("no model of {name}")).1
}

/// The model of a short name, as [`id_of`] gives it.
pub fn model(name: &str) -> DialSetting {
    DialSetting::from_reported(id_of(name)).expect("the id of a model")
}

/// What the world of a test holds beside its files and its log.
pub struct World {
    pub home: Home,
    pub launched: bool,
    /// The project of the run of the session.
    pub project: u8,
    /// The agent that asks.
    pub agent: Option<AgentId>,
    /// The model that answered it last.
    pub answered: Option<DialSetting>,
    /// The version of the harness of the session, where it is a tested one.
    pub version: Option<&'static str>,
    /// What each run spent at a time, in micro-dollars.
    pub spent: Vec<(u8, Timestamp, u64)>,
    /// The same of runs of other projects, each with the project of its run.
    pub elsewhere: Vec<(u8, u8, Timestamp, u64)>,
    /// The requests of unknown cost of such runs.
    pub unpriced: Vec<(u8, u8, Timestamp)>,
    /// The requests whose cost is not known: of a run and an agent, at a time, of a model, with so many
    /// tokens of output.
    pub new: Vec<(u8, u8, Timestamp, &'static str, u64)>,
    /// The budgets that the person set by a command.
    pub set: Vec<(BudgetPlace, Option<RunId>, u64)>,
    /// The account of the session.
    pub account: Option<AccountRef>,
    /// The texts of the log, beside those of the world.
    pub more: Vec<String>,
    /// The folders of the home that are checkouts: the one that the session runs in, then the nearest
    /// of its main checkout, then any others.
    pub checkouts: Vec<&'static str>,
    /// Whether no main checkout has a project at the folder of the first of them.
    pub alone: bool,
    /// Whether an earlier session of the agent, at three minutes, went before the one that asks.
    pub resumed: bool,
    /// One more folder that is a checkout, of another session.
    pub other: Vec<&'static str>,
    /// The folders that are checkouts at the work and above it, the nearest first, each with the time since which it
    /// is one, or `None` where it is one since ever. Where there are none, the first of `checkouts` is the only one.
    pub roots: Vec<(&'static str, Option<Timestamp>)>,
    /// The harness's own id of the session, where its start names one. Hive's id of it is derived from that then.
    pub harness_id: Option<&'static str>,
    /// Whether the registry holds no file of a checkout.
    pub unloaded: bool,
    /// The project trees that the daemon had before the one of the files.
    pub trees: Vec<Vec<Project>>,
    /// The places that the home keeps.
    pub stood: BTreeMap<ProjectId, Stood>,
    /// The project that each of these checkouts declared last.
    pub declared: Vec<(&'static str, u8)>,
    /// Why all work waits, where it does.
    pub waits: Option<Why>,
    /// The runs that the tree forgot, since they folded.
    pub folded: Vec<u8>,
    /// The runs whose start the log does not hold.
    pub lost: Vec<u8>,
    /// Whether what was spent does not read.
    pub no_spend: bool,
    /// Whether the place of each run was asked.
    pub all: bool,
    /// The places that were not, since nobody knows their folder.
    pub unnamed: BTreeSet<WorkspaceId>,
    /// From when the lines of cost were asked for, each time that they were, or `None` for every one.
    pub asked: RefCell<Vec<Option<Timestamp>>>,
}

/// The project that the home keeps for the work of a folder which no project declares.
pub const UNFILED: u8 = 9;

impl World {
    /// A home whose routes give a worker of the type `reviewer` the tier `deep` and any other the
    /// tier `standard`, with the project 2 below the project 1. The run 12 of the project 2 stands
    /// below the run 11 of the project 1 and above the run 13, and the session 31 of its agent 21 runs on
    /// Opus.
    pub fn new(name: &str) -> Self {
        let world = Self {
            home: Home::new(name).expect("a home of the test"),
            launched: true,
            project: 2,
            agent: Some(agent_id(21)),
            answered: None,
            version: Some("2.1.354"),
            spent: Vec::new(),
            elsewhere: Vec::new(),
            unpriced: Vec::new(),
            new: Vec::new(),
            set: Vec::new(),
            account: None,
            more: Vec::new(),
            checkouts: Vec::new(),
            alone: false,
            resumed: false,
            other: Vec::new(),
            roots: Vec::new(),
            harness_id: None,
            unloaded: false,
            trees: Vec::new(),
            stood: BTreeMap::new(),
            declared: Vec::new(),
            waits: None,
            folded: Vec::new(),
            lost: Vec::new(),
            no_spend: false,
            all: true,
            unnamed: BTreeSet::new(),
            asked: RefCell::default(),
        };
        let tier = |tier: &str, family: &str, effort: &str| {
            let model = model(family);
            let model = model.as_str();
            format!("{tier} = {{ model = \"{model}\", effort = \"{effort}\" }}\n")
        };
        world.writes(
            "router.toml",
            &format!(
                "[[rule]]\nname = \"reviews\"\nmatch = {{ kind = \"reviewer\" }}\ntier = \"deep\"\n\n[default]\ntier = \"standard\"\nharness = \"claude-code\"\n\n[tiers.claude-code]\n{}{}{}",
                tier("deep", "opus", "high"),
                tier("standard", "sonnet", "medium"),
                tier("fast", "haiku", "low"),
            ),
        );
        world.limits("");
        world.writes("projects/shop/web/project.toml", &declares(2, ""));
        world
    }

    /// Writes a definition file of the home.
    pub fn writes(&self, path: &str, text: &str) {
        let file = self.home.folder().join(path);
        let above = file.parent().expect("a file stands in a folder");
        std::fs::create_dir_all(above).expect("the folders of a file of a test");
        std::fs::write(&file, text).expect("a file of a test");
    }

    /// The configuration folder that the session runs with.
    pub fn config(&self) -> std::path::PathBuf {
        self.home.folder().join("config")
    }

    /// The place of the session, which defines no type.
    pub fn place(&self) -> Place {
        let folder = self.home.folder().join("work").display().to_string();
        let folder = Folder::new(folder).expect("a folder of a test");
        Place {
            node: node(),
            key: folder.as_str().to_owned(),
            workspace: folder.workspace(node()),
            folder,
            resolved: true,
            checkout: None,
            repository: None,
        }
    }

    /// Writes the definition of a type of worker, with more lines at its top.
    pub fn defines(&self, name: &str, more: &str) {
        let text = format!("---\nname: {name}\ndescription: A type of a test.\n{more}---\n");
        self.writes(&format!("config/agents/{name}.md"), &text);
    }

    /// Takes the project 2 out of the home, and declares it in the main checkout and in a worktree of it,
    /// which has this text after its id: the session runs in the worktree, on this project of it.
    pub fn in_a_worktree(&mut self, project: u8, text: &str) {
        let kept = self.home.folder().join("projects/shop/web");
        std::fs::remove_dir_all(kept).expect("a folder of a test goes");
        let of_main = "name = \"web\"\nparent = \"shop\"\n";
        self.writes("main/.hive/project.toml", &declares(2, of_main));
        self.writes("tree/.hive/project.toml", &declares(project, text));
        self.checkouts = vec!["tree", "main"];
    }

    /// Writes the limits of the project 1.
    pub fn limits(&self, limits: &str) {
        self.writes("projects/shop/project.toml", &declares(1, limits));
    }

    /// Writes the accounts file with the API account 1, its profile of Claude Code and this budget of a day, in
    /// micro-dollars, where it has one. Before it stands the API account 2 with a budget of its own. That one has no
    /// profile, so no launch goes there.
    pub fn lists(&self, budget: Option<u64>) {
        let budget = budget.map_or_else(String::new, |micros| {
            let (dollars, rest) = (micros / 1_000_000, micros % 1_000_000);
            format!("budget_per_day_usd = \"{dollars}.{rest:06}\"\n")
        });
        let spare = format!(
            "[[account]]\nid = \"{}\"\nname = \"spare\"\nprovider = \"anthropic\"\nkind = \"api\"\nkey = \"vault:orchard/spare\"\nbudget_per_day_usd = 900\n\n",
            account_id(2)
        );
        let text = format!(
            "{spare}[[account]]\nid = \"{}\"\nname = \"api\"\nprovider = \"anthropic\"\nkind = \"api\"\nkey = \"vault:orchard/api\"\n{budget}\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-api\"\n",
            account_id(1)
        );
        self.writes(ACCOUNTS_FILE, &text);
    }

    /// What a model costs, in micro-dollars.
    pub fn price(&self, family: &str) -> u64 {
        cost_of(&self.prices(), &model(family), at(0))
    }

    /// What a budget takes a model to cost that is named so, in micro-dollars.
    pub fn weighs(&self, named: &str) -> u64 {
        let table = self.prices();
        let prices = Prices {
            table: Some(&table),
            at: at(0),
        };
        prices.of(
            &DialSetting::from_reported(named).expect("a model of a test"),
            None,
        )
    }

    /// The registry of the home, its files read.
    pub fn registry(&self) -> Registry {
        let mut registry = Registry::new(kinds::every(), self.home.folder());
        registry.load(&Disk, at(0));
        let checkouts = self.checkouts.iter().chain(&self.other);
        let checkouts = checkouts.chain(self.roots.iter().map(|(one, _)| one));
        for one in checkouts.filter(|_| !self.unloaded) {
            registry.add_repository(&self.home.folder().join(one), &Disk);
        }
        registry
    }

    /// The door over `snapshot`, by what the home keeps.
    pub fn door(&self, snapshot: &std::sync::Arc<Snapshot>) -> std::sync::Arc<dyn Door> {
        let declared = self.declared.iter();
        let declared =
            declared.map(|(one, project)| (self.home.folder().join(one), project_id(*project)));
        let kept = (self.stood.clone(), declared.collect());
        by_what_is_kept(snapshot, project_id(UNFILED), kept)
    }

    /// The price table of the home.
    pub fn prices(&self) -> PriceTable {
        let list = prices::of(&self.registry().current());
        list.expect("the shipped prices load").table
    }

    /// The person's list: the API account 2, and behind it the API account 1.
    pub fn accounts() -> Vec<Account> {
        let listed = |n: u8, name: &str, fingerprint| {
            let made = Account::new(AccountFields {
                id: account_id(n),
                name: name.parse().expect("a name"),
                provider: "anthropic".parse().expect("a provider"),
                kind: AccountKind::Api,
                fingerprint,
                tags: Vec::new(),
            });
            made.expect("an account of a test")
        };
        vec![
            listed(2, "spare", None),
            listed(1, "api", Some(fingerprint())),
        ]
    }

    /// The session of the log, by Hive's id.
    pub fn session(&self) -> SessionId {
        let harness = "claude-code".parse().expect("a harness");
        let id = self.of_the_harness();
        id.map_or(session_id(31), |id| SessionId::derived(&harness, None, &id))
    }

    /// The harness's own id of that session.
    fn of_the_harness(&self) -> Option<ExternalId> {
        let id = self.harness_id?;
        Some(ExternalId::from_reported(id).expect("an id of a test"))
    }

    /// The log, but for the starts of the runs `without`.
    fn log(&self, without: &[u8]) -> MemoryStore {
        let person = PersonId::new(at(0), random(9));
        let fields = |id: u8, data: Data| EventFields {
            id: EventId::new(at(0), random(id)),
            at: at(0),
            node: node(),
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data,
        };
        let started = |project: u8, parent: Option<u8>| {
            Data::RunStarted(run::Started {
                project: project_id(project),
                name: format!("run-{project}").parse().expect("a name of a run"),
                trigger: if parent.is_some() {
                    Trigger::Run
                } else {
                    Trigger::Person
                },
                parent: parent.map(run_id),
                step: None,
                r#loop: None,
                shape: None,
                ticket: None,
                owner: person,
            })
        };
        let of_person = || Some(Actor::Person { person });
        // The id of a start that names the harness's own id is derived from that one.
        let derived = |harness_id| {
            EventId::derived(&EventKey {
                session: self.session(),
                kind: KindName::of::<session::Started>(),
                harness_id,
            })
        };
        let made = EventId::new(at(0), random(104));
        let session_started = self.of_the_harness().map_or(made, derived);
        // The id of a report is derived from the event that it is about.
        let reported = EventId::reported(&ReportKey {
            about: session_started,
            kind: KindName::try_from(session::Reported::NAME.to_owned()).expect("a name of a kind"),
            source: Source::Hook,
        });
        let mut events = vec![
            EventFields {
                run: Some(run_id(11)),
                actor: of_person(),
                ..fields(101, started(1, None))
            },
            EventFields {
                run: Some(run_id(12)),
                // A run that a run starts is started by an agent of it.
                actor: Some(Actor::Agent {
                    agent: agent_id(20),
                }),
                at: at(5),
                ..fields(102, started(self.project, Some(11)))
            },
            EventFields {
                run: Some(run_id(13)),
                actor: Some(Actor::Agent {
                    agent: agent_id(21),
                }),
                at: at(6),
                ..fields(106, started(2, Some(12)))
            },
            EventFields {
                run: Some(run_id(12)),
                agent: Some(agent_id(21)),
                at: at(5),
                ..fields(
                    103,
                    Data::AgentStarted(agent::Started {
                        parent: None,
                        step: None,
                        template: None,
                        name: "lead".parse().expect("a name of an agent"),
                        role: None,
                        hosting: Hosting::OwnSession,
                        brief: None,
                        worker: None,
                    }),
                )
            },
            EventFields {
                run: Some(run_id(12)),
                agent: Some(agent_id(21)),
                session: Some(self.session()),
                at: at(5),
                source: Source::Hook,
                id: session_started,
                ..fields(
                    104,
                    Data::SessionStarted(session::Started {
                        harness: "claude-code".parse().expect("a harness"),
                        workspace: WorkspaceId::new(at(0), random(7)),
                        harness_id: self.of_the_harness(),
                    }),
                )
            },
            EventFields {
                run: Some(run_id(12)),
                agent: Some(agent_id(21)),
                session: Some(self.session()),
                at: at(5),
                source: Source::Hook,
                id: reported,
                ..fields(
                    105,
                    Data::SessionReported(session::Reported {
                        about: session_started,
                        on: session::ReportOn::Started {
                            model: Some(model("opus")),
                            effort: None,
                            account: self.account.clone(),
                            derived_from: None,
                        },
                    }),
                )
            },
        ];
        if self.resumed {
            events.push(EventFields {
                run: Some(run_id(12)),
                agent: Some(agent_id(21)),
                session: Some(session_id(30)),
                at: at(3),
                source: Source::Hook,
                ..fields(
                    107,
                    Data::SessionStarted(session::Started {
                        harness: "claude-code".parse().expect("a harness"),
                        workspace: WorkspaceId::new(at(0), random(7)),
                        harness_id: None,
                    }),
                )
            });
        }
        for (n, (place, run, cap)) in (110u8..).zip(&self.set) {
            events.push(EventFields {
                run: *run,
                actor: of_person(),
                ..fields(
                    n,
                    Data::BudgetSet(Set {
                        budget: place.clone(),
                        cap: Some(Money::from_micros(*cap).expect("a cap of a test")),
                        unit: BudgetUnit::Money,
                    }),
                )
            });
        }
        let without: Vec<_> = without.iter().map(|run| Some(run_id(*run))).collect();
        events
            .retain(|one| !matches!(one.data, Data::RunStarted(_)) || !without.contains(&one.run));
        let mut store = MemoryStore::new(StoreId::from_uuid(uuid::Uuid::from_u128(1)));
        let texts = events.into_iter().map(|fields| {
            let event = Event::new(fields).expect("an event of a test keeps its rules");
            serde_json::to_string(&event).expect("an event is written as JSON")
        });
        for text in texts.chain(self.more.iter().cloned()) {
            store
                .append(vec![text])
                .expect("the store of a test takes a text");
        }
        store
    }

    /// The runs and the sessions of the log.
    pub fn tree(&self) -> Tree {
        let mut tree = Tree::default();
        rebuild(&mut tree, &self.log(&self.lost).reader()).expect("the store in memory reads");
        tree
    }

    /// What the log tells of the budgets and of the starts of the runs.
    pub fn told(&self) -> Told {
        let mut told = Told::default();
        rebuild(&mut told, &self.log(&self.lost).reader()).expect("the store in memory reads");
        told
    }

    /// The facts of a spawn of the session 31 at `at`. They are read twice, by the lines of cost and by the
    /// sums that are kept of them, and say the same.
    pub fn facts(&self, at: Timestamp) -> Result<Facts, NoFacts> {
        let (facts, by_the_sums) = self.asks(|around| facts(session_id(31), at, around));
        let said = |facts: &Result<Facts, NoFacts>| {
            let facts = facts.as_ref().ok()?;
            Some((facts.spent(), facts.unplaced().clone()))
        };
        if let Some(by_the_sums) = &by_the_sums {
            assert_eq!(said(by_the_sums), said(&facts), "both sums say the same");
        }
        facts
    }

    /// What `ask` says of what the daemon knows here: by the lines of cost, and by the sums that are kept of
    /// them, where the lines read.
    pub fn asks<T>(&self, ask: impl Fn(&Around<'_>) -> T) -> (T, Option<T>) {
        let (mut tree, mut told) = (Tree::default(), Told::default());
        let store = self.log(&[&*self.folded, &*self.lost].concat());
        rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
        let store = self.log(&self.lost);
        rebuild(&mut told, &store.reader()).expect("the store in memory reads");
        let checkouts: Vec<Root> = (self.checkouts.iter())
            .map(|one| Root::Repository(self.home.folder().join(one)))
            .collect();
        let named = |n: usize| checkouts.get(n).cloned().map(Origin::Root);
        let alone = self.alone || named(1).is_none();
        let own = self.checkouts.first().map(|own| (*own, None));
        let roots: Vec<_> = if self.roots.is_empty() {
            own.into_iter().collect()
        } else {
            self.roots.clone()
        };
        let roots = roots.into_iter().map(|(one, since)| Near {
            root: Origin::Root(Root::Repository(self.home.folder().join(one))),
            since,
        });
        let snapshot = self.registry().current();
        let of_the_files = || self.door(&snapshot);
        let stands = Stands {
            door: self.waits.clone().map_or_else(of_the_files, waiting),
            snapshot,
            own: named(0),
            roots: roots.collect(),
            mains: named(1).into_iter().collect(),
            alone,
            is_nowhere: false,
        };
        let mut trees = self.trees.clone();
        trees.push(project::tree(&stands.snapshot).projects);
        let mut held = Lines::default();
        held.learn(trees.iter().map(Vec::as_slice), &stands);
        held.learn_run(run_id(12), project_id(self.project), &stands);
        let harness = Declaration::new(
            "claude-code".parse().expect("a harness"),
            BTreeSet::from([AdapterLevel::Exec]),
            IdScope::Node,
        );
        let tested = self.version.map(|version| {
            let version = versions::reported(Some(version)).expect("a version");
            let tested = declaration().tested(&version);
            tested.unwrap_or_else(|untested| panic!("{untested}"))
        });
        let lines = |from: Option<Timestamp>| {
            self.asked.borrow_mut().push(from);
            let problem = || Problem::new(ErrorCode::Internal, "of a test");
            let day = |at: Timestamp| Zone::utc().day(at);
            let is_asked = |line: &CostLine| from.is_none_or(|from| day(line.last_at) >= day(from));
            let lines = || {
                self.lines()
                    .into_iter()
                    .filter(is_asked)
                    .collect::<Vec<_>>()
            };
            (!self.no_spend).then(lines).ok_or_else(problem)
        };
        let runs = Runs {
            tree: &tree,
            told: &told,
        };
        let line = runs.line(run_id(12));
        let kept = Keeper::holding(self.lines(), &line, &Zone::utc(), runs);
        let of = |kept: Option<Kept<'_>>,
                  lines: &dyn Fn(Option<Timestamp>) -> Result<_, Problem>| {
            ask(&Around {
                launched: self.launched,
                tree: &tree,
                told: &told,
                gives: None,
                stands: &stands,
                projects: trees.last().expect("the tree of the files"),
                held: &held,
                all: self.all,
                unnamed: &self.unnamed,
                accounts: &Self::accounts(),
                prices: Some(&self.prices()),
                zone: &Zone::utc(),
                harnesses: core::slice::from_ref(&harness),
                agent: self.agent,
                answered: self.answered.clone(),
                tested: tested.as_ref(),
                kept,
                lines,
                types: &|| types::of(&Disk, Some(&self.place()), Some(&self.config()), &[]),
                uncounted: &|account, at| {
                    let look = uncounted::Look {
                        tree: &tree,
                        log: &store.reader(),
                        zone: &Zone::utc(),
                        counted: &|session, _| {
                            self.lines().iter().any(|one| one.session == session)
                        },
                    };
                    look.on(account, at)
                },
            })
        };
        let by_the_lines = of(None, &lines);
        let by_the_sums = (!self.no_spend).then(|| {
            of(Some(kept.as_it_is()), &|_| {
                panic!("the sums that are kept say it")
            })
        });
        (by_the_lines, by_the_sums)
    }

    fn lines(&self) -> Vec<CostLine> {
        let line = |(run, last_at, micros): &(u8, Timestamp, u64)| CostLine {
            project: project_id(match *run {
                11 => 1,
                12 => self.project,
                _ => 2,
            }),
            run: run_id(*run),
            agent: agent_id(21),
            session: self.session(),
            tier: None,
            role: None,
            account: self.account.clone(),
            node: node(),
            harness: "claude-code".parse().expect("a harness"),
            model: Some(model("opus")),
            day: "2030-01-01".parse().expect("a day of a test"),
            last_at: *last_at,
            amounts: CostAmounts {
                cost: CostSum {
                    money: Money::from_micros(*micros).expect("an amount of a test"),
                    unpriced: Count::ZERO,
                },
                ..CostAmounts::default()
            },
        };
        let known = self.spent.iter().map(line);
        let new = self.new.iter().map(|(run, agent, last_at, named, tokens)| {
            let mut line = line(&(*run, *last_at, 0));
            line.agent = agent_id(*agent);
            line.model = DialSetting::from_reported(named).ok();
            line.amounts.requests = Count::new(1).expect("a count of a test");
            line.amounts.cost.unpriced = line.amounts.requests;
            line.amounts.tokens = TokenCounts::new(TokenCountFields {
                output: Count::new(*tokens).expect("a count of a test"),
                ..TokenCountFields::default()
            })
            .expect("the tokens of a test");
            line
        });
        let elsewhere = self
            .elsewhere
            .iter()
            .map(|(run, project, last_at, micros)| {
                let mut line = line(&(*run, *last_at, *micros));
                line.project = project_id(*project);
                line
            });
        let unpriced = self.unpriced.iter().map(|(run, project, last_at)| {
            let mut line = line(&(*run, *last_at, 0));
            line.project = project_id(*project);
            line.amounts.requests = Count::new(1).expect("a count of a test");
            line.amounts.cost.unpriced = line.amounts.requests;
            line
        });
        (known.chain(new).chain(elsewhere))
            .chain(unpriced)
            .collect()
    }
}

/// The fingerprint of the API account 1.
pub fn fingerprint() -> AccountFingerprint {
    let print = "3f9a0c12b7e4d561".to_owned();
    AccountFingerprint::try_from(print).expect("a fingerprint of a test")
}

pub fn node() -> NodeId {
    NodeId::new(at(0), random(5))
}

/// Makes `link` a link to the folder `target`: a junction on Windows, which needs no right of its own.
pub fn link_to_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("the link is made");
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch.
        let made = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link.components().collect::<std::path::PathBuf>())
            .arg(target.components().collect::<std::path::PathBuf>())
            .output()
            .expect("mklink runs");
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

/// Makes the file one that cannot be read until what it gives is dropped.
#[cfg(windows)]
pub fn held(file: &Path) -> impl Drop + use<> {
    use std::os::windows::fs::OpenOptionsExt as _;
    struct Held(#[expect(dead_code, reason = "the handle is what holds")] std::fs::File);
    impl Drop for Held {
        fn drop(&mut self) {}
    }
    let mut options = std::fs::OpenOptions::new();
    Held(
        options
            .read(true)
            .share_mode(0)
            .open(file)
            .expect("the file"),
    )
}

/// Makes the file one that cannot be read until what it gives is dropped.
#[cfg(unix)]
pub fn held(file: &Path) -> impl Drop + use<> {
    use std::os::unix::fs::PermissionsExt as _;
    struct Held(std::path::PathBuf);
    impl Drop for Held {
        fn drop(&mut self) {
            let readable = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&self.0, readable).expect("the file");
        }
    }
    let none = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(file, none).expect("the file");
    Held(file.to_owned())
}

/// Takes such a link away, and nothing of the folder to which it leads.
pub fn unlink(link: &Path) {
    let gone = if cfg!(windows) {
        std::fs::remove_dir(link)
    } else {
        std::fs::remove_file(link)
    };
    gone.expect("the link goes");
}

pub fn declares(project: u8, limits: &str) -> String {
    format!("id = \"{}\"\n{limits}", project_id(project))
}

/// A project of a tree.
pub fn project_of_tree(n: u8, name: &str, parent: Option<u8>) -> Project {
    let project = Project::new(ProjectFields {
        id: project_id(n),
        name: name.parse().expect("a name of a project"),
        parent: parent.map(project_id),
        sealed: false,
    });
    project.expect("a project of a test")
}

/// The project tree: the project 2 below the project 1.
pub fn tree_of_projects() -> Vec<Project> {
    vec![
        project_of_tree(1, "shop", None),
        project_of_tree(2, "web", Some(1)),
    ]
}

/// A spawn of the session 31 at `at` with the router at the level enforce, of a type and a model where they are named.
pub fn spawn(at: Timestamp, of: Option<&str>, model: Option<&str>) -> Spawn {
    Spawn {
        session: session_id(31),
        agent: Some(agent_id(21)),
        at,
        level: Level::Enforce,
        of: of.map_or(WorkerType::Plain, |of| WorkerType::Named(of.to_owned())),
        model: model.map(str::to_owned),
        effort: None,
        cloud: false,
        script: false,
    }
}
