//! A launch on an account that pays by an API key: what has to stand before it, and the way of the key out of the
//! vault. Every value here is invented, and the store of the person is one in memory.

use std::cell::RefCell;

use hive_core::cost::Money;
use hive_core::event::Data;
use hive_core::event::secret::Delivery;
use hive_core::handle::{Handle, Reach, Scope};
use hive_testkit::canary::Canary;
use hive_vault::backends::{BackendError, Secret};
use hive_vault::vault::{Add, Vault};

use super::super::keyed::{Opens, in_no_project};
use super::*;
use crate::daemon::launched::conversation::testing::others_may_write;
use crate::daemon::launched::keys::KeyOf;
use crate::vault::tests::{Memory, Store};
use crate::vault::{By, NotOpened, open_over, standing_over};

/// The handle that the accounts file of these tests names.
const HANDLE: &str = "vault:orchard/metered";

/// Another account of that file, which stands before it, and its handle.
const SPARE: (&str, &str) = (
    "019af463-8f9b-7005-8203-040506070809",
    "vault:orchard/spare",
);

/// A home with the account `metered`, which pays by a key, and a vault over a store in memory. Before that account stands
/// another that pays by a key of its own.
struct Keyed {
    here: Placed,
    memory: Arc<Memory>,
    canary: Canary,
}

impl Keyed {
    /// The home of the test `label`, whose accounts file names `key` for the account of `provider`.
    fn new(label: &str) -> Self {
        let here = Placed::new(label);
        here.set_up(&here.person().join(".claude-key"));
        let keyed = Self {
            here,
            memory: Arc::default(),
            canary: Canary::new(7, 2),
        };
        keyed.lists("anthropic", &format!("key = \"{HANDLE}\"\n"));
        keyed.keeps("");
        keyed
    }

    /// The folder of the project `shop`, in full, as the system resolves it.
    fn shop(&self) -> String {
        let shop = folder_there(&self.here.folder("shop")).expect("the folder of the project");
        shop.as_str().to_owned()
    }

    /// Has the home keep the project `shop` with its folder in full and with `more` in its file.
    fn keeps(&self, more: &str) {
        let shop = self.shop();
        let text = format!("id = \"{SHOP}\"\n{more}\n[[workspace]]\npath = '{shop}'\n");
        self.here.write("hive/projects/shop/project.toml", &text);
    }

    fn lists(&self, provider: &str, key: &str) {
        let (spare, handle) = SPARE;
        let spare = format!(
            "[[account]]\nid = \"{spare}\"\nname = \"spare\"\nprovider = \"anthropic\"\nkind = \"api\"\nkey = \"{handle}\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-spare\"\n\n"
        );
        let text = format!(
            "{spare}[[account]]\nid = \"{BY_KEY}\"\nname = \"metered\"\nprovider = \"{provider}\"\nkind = \"api\"\n{key}\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-key\"\n"
        );
        self.here.write("hive/accounts.toml", &text);
    }

    /// A value that begins as a key of the provider does.
    fn key(&self) -> String {
        let end = std::str::from_utf8(&self.canary.values()[0]).expect("a text");
        format!("sk-ant-{end}")
    }

    /// The vault of the person, which is made where it does not stand.
    fn vault(&self) -> Vault {
        let store = Store(Arc::clone(&self.memory));
        open_over(&self.here.hive(), node(0x11), Ok(Box::new(store))).expect("the vault opens")
    }

    /// Stores `value` under the handle of the account, in the place of what stands there.
    fn stores(&self, value: &str, delivery: Delivery, projects: Reach<ProjectId>) {
        self.stores_at(HANDLE, value, delivery, projects);
    }

    /// The same under the handle `at`.
    fn stores_at(&self, at: &str, value: &str, delivery: Delivery, projects: Reach<ProjectId>) {
        let scope = Scope {
            projects,
            roles: Reach::Every {},
            nodes: Reach::Every {},
        };
        self.stores_under(at, value, delivery, scope);
    }

    /// The same for the uses that `scope` covers.
    fn stores_under(&self, at: &str, value: &str, delivery: Delivery, scope: Scope) {
        let vault = self.vault();
        let handle = Handle::try_from(at.to_owned()).expect("a handle");
        if vault.record(&handle).expect("the book reads").is_some() {
            let change = vault.remove(&handle).expect("it is taken out");
            vault.done(change).expect("its value goes too");
        }
        let add = Add {
            handle,
            backend: None,
            delivery: Some(delivery),
            scope,
        };
        vault
            .add(add, Secret::new(value.as_bytes().to_vec()))
            .expect("it is stored");
    }

    /// The seams over the files as they stand now, with this vault.
    fn first(&self) -> First {
        let (home, memory) = (self.here.hive(), Arc::clone(&self.memory));
        let vault: Opens = Box::new(move |by| {
            let store = Box::new(Store(Arc::clone(&memory)));
            let away = BackendError::Unavailable("a vault that reads no value".to_owned());
            let store = match by {
                By::Helper => Ok(store as Box<dyn hive_vault::backends::Backend>),
                By::Book => Err(away),
                By::Person | By::Matcher => panic!("a launch opens the vault as no person"),
            };
            standing_over(&home, node(0x11), store).map_err(NotOpened::Vault)
        });
        First {
            vault,
            ..self.here.first()
        }
    }

    /// A launch of the project `shop` on the account.
    fn placed(&self, first: &First) -> Placement {
        let shop = places(first)["shop"].workspace;
        placed(node(0x11), shop, Some(account_of(BY_KEY)))
    }

    /// Whether the look before a launch lets it start, by the files and the vault of now.
    fn starts(&self) -> io::Result<PathBuf> {
        let first = self.first();
        starts(&first, &self.placed(&first))
    }

    /// Why no session of any project gets the key, by the files and the vault of now.
    fn in_no_project(&self) -> Option<String> {
        let (first, id) = (self.first(), BY_KEY.parse().expect("the account"));
        let of = listed(&first.snapshot(), id).expect("the account").clone();
        in_no_project(&of, node(0x11), &first.vault)
    }

    /// What the harness is given, and the events that were written before.
    fn given(&self, keeps: bool) -> (io::Result<KeyValue>, Vec<Event>) {
        self.given_under((Money::from_micros(1_000_000).ok(), true), keeps)
    }

    /// The same for a launch that was given this cap, and was placed on an account that pays where `pays` says so.
    fn given_under(
        &self,
        (cap, pays): (Option<Money>, bool),
        keeps: bool,
    ) -> (io::Result<KeyValue>, Vec<Event>) {
        let first = self.first();
        let placed = self.placed(&first);
        let session = SessionId::new(start(), [6; RANDOM_BYTES]);
        lock(&first.paying).extend(pays.then_some(session));
        let mut launch = Launch::new(
            session,
            placed,
            PathBuf::from(places(&first)["shop"].folder.as_str()),
            self.here.person().join(".claude-key"),
            "Pick the apples.".to_owned(),
        );
        launch.cap = cap;
        let of = KeyOf {
            launch: &launch,
            run: RunId::new(start(), [4; RANDOM_BYTES]),
            agent: AgentId::new(start(), [5; RANDOM_BYTES]),
        };
        let written = RefCell::new(Vec::new());
        let given = Profiles::key(&first, of, &|events| {
            written.borrow_mut().extend_from_slice(events);
            let full = || io::Error::other("the log takes nothing");
            keeps.then_some(()).ok_or_else(full)
        });
        (given, written.into_inner())
    }

    /// Holds that `said` holds no value of the test.
    fn holds_none(&self, said: &str) {
        let found = self.canary.search("the words", said.as_bytes());
        assert!(
            found.is_empty(),
            "{}",
            self.canary.redacted(said.as_bytes())
        );
    }
}

/// The names of the kinds of these events.
fn kinds(events: &[Event]) -> Vec<&'static str> {
    events.iter().map(|event| event.data.name()).collect()
}

/// An account that pays by a key starts a session where the accounts file names a handle, and the vault holds it for
/// the environment and for the project. Every step before that is refused before anything is recorded, in words that
/// say what is missing.
#[test]
fn a_launch_on_an_account_that_pays_by_a_key_needs_the_handle_of_the_file_and_the_word_of_the_vault()
 {
    let keyed = Keyed::new("first-keyed");
    let refused = |says: &str| {
        let no = words(keyed.starts());
        assert!(no.contains(says), "{no}");
        assert!(
            no.contains("The account metered pays by an API key"),
            "{no}"
        );
        keyed.holds_none(&no);
        // Whoever lists the accounts says the same where it is so for each project, and nothing of this one alone.
        let listed = keyed.in_no_project();
        let of_each = !says.contains("the project");
        assert_eq!(listed.is_some_and(|why| no.contains(&why)), of_each, "{no}");
    };
    let every = || Reach::Every {};

    keyed.lists("anthropic", "");
    refused("the accounts file names none for it");
    keyed.lists("openai", &format!("key = \"{HANDLE}\"\n"));
    refused("with a key of anthropic alone");
    keyed.lists("anthropic", &format!("key = \"{HANDLE}\"\n"));
    refused("holds no handle vault:orchard/metered");

    keyed.stores(&keyed.key(), Delivery::Helper, every());
    refused("has the delivery helper");
    let (role, other) = ("reviewer".to_owned(), node(0x12));
    let role = vec![role.try_into().expect("a role")];
    for (roles, nodes, says) in [
        (
            Reach::Only { only: role },
            Reach::Every {},
            "its scope names roles",
        ),
        (
            Reach::Every {},
            Reach::Only { only: vec![other] },
            "its scope does not cover this one",
        ),
    ] {
        let scope = Scope {
            projects: every(),
            roles,
            nodes,
        };
        keyed.stores_under(HANDLE, &keyed.key(), Delivery::Environment, scope);
        refused(says);
    }
    let farm = Reach::Only {
        only: vec![project(FARM)],
    };
    keyed.stores(&keyed.key(), Delivery::Environment, farm);
    refused("its scope does not cover the project");
    keyed.stores(&keyed.key(), Delivery::Environment, every());
    assert_eq!(keyed.in_no_project(), None);
    let given = keyed.starts().expect("each word is there");
    assert_eq!(given, keyed.here.person().join(".claude-key"));

    let first = keyed.first();
    let payer = account_of(BY_KEY);
    Logins::stands(&first, Some(&payer)).expect("its handle is named");
    let login = first.login(Some(&payer)).expect("a login");
    assert_eq!(login, Login::Key);

    // One that is gone from the file by the start is no account with a login.
    keyed.here.write("hive/accounts.toml", "");
    let gone = keyed.first().login(Some(&payer));
    let gone = gone.expect_err("nobody lists it").to_string();
    assert!(gone.contains("does not hold the account"), "{gone}");
}

/// The project has to be one that the home keeps, and its lists tighten what a scope lets through.
#[test]
fn the_files_of_a_project_keep_a_key_from_its_work_and_give_none() {
    let keyed = Keyed::new("first-keyed-lists");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    for (more, may) in [
        ("", true),
        ("[limits]\nhandles = [\"vault:orchard/*\"]\n", true),
        ("[limits]\nhandles = [\"vault:field/*\"]\n", false),
        ("sealed = true\n", false),
        // Past a seal nothing reaches the project that does not name it, and the scope of the key names none.
        (
            "sealed = true\n\n[limits]\nhandles = [\"vault:orchard/*\"]\n",
            false,
        ),
    ] {
        keyed.keeps(more);
        let starts = keyed.starts();
        assert_eq!(starts.is_ok(), may, "{more}");
        if !may {
            let no = words(starts);
            assert!(no.contains("does not let it through"), "{more}: {no}");
        }
    }
    keyed.keeps("");
    keyed
        .here
        .write("work/shop/.hive/project.toml", "id = nothing\n");
    let first = First {
        vault: keyed.first().vault,
        files: {
            let watching = Watching::load(
                &keyed.here.hive(),
                keyed.here.ids(),
                Arc::clone(&keyed.here.clock) as Arc<dyn Clock>,
                Arc::new(FilesOnDisk),
                Arc::new(Disk),
                Some(keyed.here.person()),
            );
            watching.files()
        },
        ..keyed.here.first()
    };
    let no = words(starts(&first, &keyed.placed(&first)));
    assert!(no.contains("gives no key to a session of"), "{no}");
}

/// A project that its repository declares and the home does not keep gets no key, whatever that file says. The refusal
/// says what to write in the home and what goes out of the checkout.
#[test]
fn a_project_that_its_repository_alone_declares_gets_no_key_and_the_refusal_says_where_to_keep_it()
{
    let keyed = Keyed::new("first-keyed-repository");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let kept = keyed.here.hive().join("projects/shop/project.toml");
    std::fs::remove_file(kept).expect("the file of the home goes");
    let text = format!("id = \"{SHOP}\"\nname = \"shop\"\n");
    keyed.here.write("work/shop/.hive/project.toml", &text);
    keyed
        .here
        .write("work/shop/.git/HEAD", "ref: refs/heads/main\n");
    let known = Repositories::over(&keyed.here);
    let folder = there(&keyed.here.folder("shop"));
    known.starts_in(&folder);
    let first = First {
        vault: keyed.first().vault,
        ..known.first
    };
    let workspace = folder.workspace(node(0x11));
    let on_it = placed(node(0x11), workspace, Some(account_of(BY_KEY)));
    let no = words(starts(&first, &on_it));
    let line = format!("path = '{}'", keyed.shop());
    for part in [
        "the home does not keep the project",
        &line,
        "never in both",
        "whoever else uses it has it no more",
    ] {
        assert!(no.contains(part), "{part}: {no}");
    }
}

/// The home names the folder of the project in full. By a link it counts for nothing, and the refusal has the line to
/// write.
#[cfg(unix)]
#[test]
fn a_project_that_the_home_names_by_a_link_gets_no_key_and_the_refusal_says_the_folder_in_full() {
    let keyed = Keyed::new("first-keyed-link");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let link = keyed.here.home.folder().join("another");
    std::os::unix::fs::symlink(keyed.here.folder("shop"), &link).expect("a link");
    let text = format!(
        "id = \"{SHOP}\"\n\n[[workspace]]\npath = '{}'\n",
        link.display()
    );
    keyed.here.write("hive/projects/shop/project.toml", &text);
    let no = words(keyed.starts());
    let line = format!("path = '{}'", keyed.shop());
    assert!(no.contains(&line), "{no}");
}

/// A settings file of the workspace that leads the requests of the session through another machine refuses the launch
/// before it is recorded, since that machine would read the key.
#[test]
fn a_workspace_that_leads_the_key_elsewhere_refuses_the_launch_before_it_is_recorded() {
    let keyed = Keyed::new("first-keyed-proxy");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    keyed.here.write(
        "work/shop/.claude/settings.json",
        r#"{"env":{"HTTPS_PROXY":"http://localhost:1"}}"#,
    );
    let no = words(keyed.starts());
    assert!(no.contains("HTTPS_PROXY"), "{no}");
}

/// The use of the key is in the log, with the run, the agent and the session, before the key is given. Where the log
/// takes nothing, no key is given. The key is the one of this account and not that of another.
#[test]
fn the_key_of_an_account_is_given_once_its_use_is_in_the_log() {
    let keyed = Keyed::new("first-keyed-given");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let other = std::str::from_utf8(&keyed.canary.values()[1]).expect("a text");
    let (other, every) = (format!("sk-ant-{other}"), Reach::Every {});
    keyed.stores_at(SPARE.1, &other, Delivery::Environment, every);
    let (given, written) = keyed.given(true);
    let given = given.expect("a key").into_value();
    assert!(given == keyed.key(), "another value than the one stored");
    let [used] = written.as_slice() else {
        panic!("{} events", written.len());
    };
    let Data::SecretUsed(what) = &used.data else {
        panic!("{:?}", kinds(&written));
    };
    assert_eq!(what.handle.as_str(), HANDLE);
    assert_eq!(what.delivery, Delivery::Environment);
    assert_eq!(used.run, Some(RunId::new(start(), [4; RANDOM_BYTES])));
    assert_eq!(used.agent, Some(AgentId::new(start(), [5; RANDOM_BYTES])));
    assert_eq!(
        used.session,
        Some(SessionId::new(start(), [6; RANDOM_BYTES]))
    );
    keyed.holds_none(&serde_json::to_string(used).expect("it writes"));

    let (none, written) = keyed.given(false);
    let none = none.expect_err("the log took nothing").to_string();
    assert!(none.contains("the log takes nothing"), "{none}");
    assert_eq!(written.len(), 1, "it was asked");
}

/// Hive counts what a session costs by the conversations of its profile. Where the daemon would not read those, since
/// another user may write into the folder, no budget would hold the session: the launch is refused before it is recorded,
/// and no key leaves the vault where the folder became so since.
#[test]
fn an_account_on_whose_profile_hive_could_not_count_takes_no_launch_and_no_key() {
    let keyed = Keyed::new("first-keyed-uncounted");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let profile = keyed.here.person().join(".claude-key");
    for (is_open, folder) in [(true, "projects"), (true, ""), (false, "projects")] {
        let folder = profile.join(folder);
        std::fs::create_dir_all(&folder).expect("a folder of the profile");
        others_may_write(&folder, is_open);
        let (given, written) = keyed.given(true);
        if !is_open {
            others_may_write(&profile, false);
            keyed
                .starts()
                .expect("nobody else may write there any more");
            keyed.given(true).0.expect("a key");
            continue;
        }
        let why = given.expect_err("no key").to_string();
        assert!(
            written.is_empty(),
            "the vault is not asked: {:?}",
            kinds(&written)
        );
        for no in [words(keyed.starts()), why] {
            for says in ["metered", "could not count", "no other user may write"] {
                assert!(no.contains(says), "{says}: {no}");
            }
        }
    }
}

/// A launch that no budget of its account held as it was placed gets no key, as where the file made that account one that
/// pays by a key since. That a budget of its project gave it a cap does not help.
#[test]
fn a_launch_that_no_budget_of_its_account_held_gets_no_key() {
    let keyed = Keyed::new("first-keyed-uncapped");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let cap = Money::from_micros(1_000_000).ok();
    for under in [(None, true), (cap, false)] {
        let (given, written) = keyed.given_under(under, true);
        let why = given.expect_err("no key").to_string();
        let says = "no budget of that account held this session";
        assert!(why.contains(says), "{under:?}: {why}");
        assert!(written.is_empty(), "{:?}", kinds(&written));
    }
}

/// What changed in the vault since the look is met right before the start: a scope that is narrower is recorded as a
/// refusal, a value that is no key of the provider is given to nobody, and a vault whose book does not read gives
/// nothing. No error names a value.
#[test]
fn a_key_that_the_vault_gives_no_more_starts_nothing() {
    let keyed = Keyed::new("first-keyed-changed");
    let no = |says: &str| {
        let (given, written) = keyed.given(true);
        let why = given.expect_err("no key").to_string();
        assert!(why.contains(says), "{why}");
        keyed.holds_none(&why);
        kinds(&written)
    };
    assert!(no("holds no handle vault:orchard/metered").is_empty());

    let farm = Reach::Only {
        only: vec![project(FARM)],
    };
    keyed.stores(&keyed.key(), Delivery::Environment, farm);
    assert_eq!(no("its scope does not cover"), ["secret.denied"]);

    let other = String::from_utf8(keyed.canary.values()[1].clone()).expect("a text");
    keyed.stores(&other, Delivery::Environment, Reach::Every {});
    assert_eq!(no("is no key of anthropic"), ["secret.used"]);

    keyed.here.write("hive/vault/handles.json", "{");
    assert!(no("does not give its handle").is_empty());
}

/// Until the person says which runs may spend on such an account, it takes what they launch themselves alone, and only what
/// was placed as a launch that pays. Such a one alone is kept as a session that gets a key.
#[test]
fn an_account_that_pays_by_a_key_takes_a_launch_of_the_person_alone() {
    let keyed = Keyed::new("first-keyed-person");
    keyed.stores(&keyed.key(), Delivery::Environment, Reach::Every {});
    let first = keyed.first();
    let placed = keyed.placed(&first);
    let looked = first.looks(placed.workspace(), None, None);
    let first = Arc::new(first);
    let router = ByTheRouter(Arc::clone(&first));
    let agent = AgentId::new(start(), [5; RANDOM_BYTES]);
    let person = || Actor::Person {
        person: PersonId::new(start(), [1; RANDOM_BYTES]),
    };
    for (actor, pays, refused) in [
        (
            Actor::Agent { agent },
            true,
            Some("Only the person launches"),
        ),
        (person(), false, Some("changed meanwhile")),
        (person(), true, None),
    ] {
        let asked = ToPlace {
            body: LaunchBody::new(project(SHOP), "Pick the apples.".to_owned()),
            node: node(0x11),
            at: start(),
            run: RunId::new(start(), [4; RANDOM_BYTES]),
            opens: true,
            agent,
            session: SessionId::new(start(), [6; RANDOM_BYTES]),
            actor: Some(actor),
        };
        let mut says = Says {
            became: launch::Became {
                placed: Ok(placed.clone()),
                kind: None,
                events: Vec::new(),
                unasked: None,
                passes: None,
                left: Left::Within(Money::from_micros(250_000).expect("an amount")),
                asks: None,
                pays,
            },
            asked: Vec::new(),
            looked: Some(looked.clone()),
        };
        let answer = router.place(&asked, &mut says);
        let is_kept = lock(&first.paying).contains(&asked.session);
        assert_eq!(is_kept, refused.is_none(), "{:?}", asked.actor);
        match refused {
            None => assert!(answer.is_ok(), "the person launches it"),
            Some(says) => {
                let no = words(answer);
                assert!(no.contains(says), "{no}");
            }
        }
    }
}
