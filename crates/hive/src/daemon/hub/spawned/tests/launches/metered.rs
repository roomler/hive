//! Launches on an account that pays by a key, whole over the route of the API: what the log shows of a session of
//! before decides whether Hive can count there (`placing/uncounted.rs`).

use hive_core::account::{Account, AccountFields, AccountKind};
use hive_core::event::{session, tool};
use hive_core::id::TurnId;
use hive_registry::kinds::accounts::Using;

use super::*;
use crate::accounts::launch::OfFile;

/// The accounts file of the test, with what says how its account pays.
fn file(kind: AccountKind) -> String {
    let pays = match kind {
        AccountKind::Api => "kind = \"api\"\nkey = \"vault:orchard/metered\"",
        _ => "kind = \"subscription\"",
    };
    format!(
        "[[account]]\nid = \"{}\"\nname = \"metered\"\nprovider = \"anthropic\"\n{pays}\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = \"~/.claude-metered\"\n",
        account_id(11)
    )
}

impl Hive {
    /// A hub whose person lists one account, which pays by a key and has a budget of a day.
    fn metered(name: &str) -> Self {
        Self::on_one(name, AccountKind::Api)
    }

    /// The same, where that account is of this kind.
    fn on_one(name: &str, kind: AccountKind) -> Self {
        let mut hive = Self::over(Homely::new(name), Some(Level::Enforce));
        let made = Account::new(AccountFields {
            id: account_id(11),
            name: "metered".parse().expect("a name"),
            provider: "anthropic".parse().expect("a provider"),
            kind,
            fingerprint: None,
            tags: Vec::new(),
        });
        let world = World {
            accounts: vec![made.expect("an account of a test")],
            ..(*hive.played.hubbed.hub.world).clone()
        };
        let home = hive_testkit::runner::home::Home::new(name).expect("a home of the test");
        std::fs::write(home.folder().join("accounts.toml"), file(kind)).expect("the file");
        let root = hive_registry::file::Root::Home(home.folder().to_owned());
        let snapshot =
            hive_registry::registry::load(&hive_registry::kinds::every(), &[root], &Disk);
        let harness = hive_claude::adapter::harness();
        let person = Some(Path::new("/home/someone"));
        let of_accounts = OfFile::read(&snapshot, &harness, person, &|_| None);
        assert_eq!(of_accounts.does_not_load(), None);
        let prices = hive.played.home.prices();
        let hub = &mut hive.played.hubbed.hub;
        hub.define(world, Some(prices));
        hub.define_using(Using::default());
        hub.define_accounts(of_accounts);
        let person = hub.installation.person;
        let budget = BudgetPlace::Account {
            account: AccountRef::Listed {
                account: account_id(11),
            },
        };
        let set = Data::BudgetSet(budget::Set {
            budget,
            cap: Some(Money::from_micros(60_000_000).expect("a cap of a test")),
            unit: BudgetUnit::Money,
        });
        hive.happens(1, Source::Hive, |fields| {
            fields.actor = Some(Actor::Person { person });
            fields.data = set;
        });
        hive
    }

    /// An event of the installation at this time, as `of` changes it.
    fn happens(&mut self, n: u8, source: Source, of: impl FnOnce(&mut EventFields)) {
        let now = self.played.clock.now();
        let mut fields = EventFields {
            id: EventId::new(now, [0xa0 + n; RANDOM_BYTES]),
            at: now,
            node: self.played.hubbed.hub.installation.node,
            source,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: Data::SessionStarted(session::Started {
                harness: hive_claude::adapter::harness(),
                workspace: WorkspaceId::new(at(0), [7; RANDOM_BYTES]),
                harness_id: None,
            }),
        };
        of(&mut fields);
        let event = Event::new(fields).expect("an event of a test keeps its rules");
        let text = serde_json::to_string(&event).expect("its text");
        let grown = self.played.hubbed.hub.grow(vec![text]);
        assert!(grown.is_ok(), "the store takes the event");
    }

    /// The same in the session of `launched`, the event of its launch.
    fn happens_in(&mut self, launched: &Event, n: u8, data: Option<Data>) {
        self.happens(n, Source::Hook, |fields| {
            (fields.run, fields.agent) = (launched.run, launched.agent);
            fields.session = launched.session;
            if let Some(data) = data {
                fields.turn = Some(TurnId::new(at(0), [0x71; RANDOM_BYTES]));
                fields.data = data;
            }
        });
    }
}

/// A launch is said to pay by a key where its account does, and by that alone is its session given one. One on an account
/// with a login is not, though a budget of a day holds that account too.
#[test]
fn a_launch_says_that_it_pays_by_a_key_where_its_account_does_and_nowhere_else() {
    for (name, kind, pays) in [
        ("launch-pays-key", AccountKind::Api, true),
        ("launch-pays-login", AccountKind::Subscription, false),
    ] {
        let mut hive = Hive::on_one(name, kind);
        let (status, text) = hive.launches(None);
        assert_eq!(status, 202, "{name}: {text}");
        let on = AccountRef::Listed {
            account: account_id(11),
        };
        assert_eq!(*lock(&hive.on), [Some(on)], "{name}");
        assert_eq!(*lock(&hive.pays), [pays], "{name}");
    }
}

/// A session that Hive launched on the account called a tool, and a minute later no request of it is counted: Hive does
/// not count there, so the next launch is refused and names that session, and nothing of it is written. Before the minute
/// is over the import may still come to it. Once a request of the session is counted, launches go again.
#[test]
fn a_launch_where_hive_counts_nothing_of_the_one_before_is_refused() {
    let mut hive = Hive::metered("launch-metered");
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "{text}");
    let events = hive.played.events();
    let is_launch = |event: &&Event| matches!(event.data, Data::SessionLaunched(_));
    let launched = events.iter().find(is_launch).expect("the launch").clone();
    hive.happens_in(&launched, 2, None);
    let call = Data::ToolCalled(tool::Called {
        harness_id: None,
        tool: ExternalId::from_reported("Read").expect("a name of a tool"),
        class: None,
    });
    hive.happens_in(&launched, 3, Some(call));
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "the import has a minute: {text}");

    let minute = Duration::from_millis(60_000).expect("a minute");
    hive.played.clock.advance(minute);
    let before = hive.played.events().len();
    let (status, text) = hive.launches(None);
    let session = launched.session.expect("its session").to_string();
    for says in [
        "the account metered pays by an API key",
        "Hive cannot count what is spent there",
        session.as_str(),
        "look whether Claude Code wrote the conversation of that session",
    ] {
        assert!(status == 422 && text.contains(says), "{says}: {text}");
    }
    assert_eq!(hive.played.events().len(), before, "it leaves nothing");

    hive.played.requested_but(None, (None, 1), |data| {
        data["tokens"]["output"] = json!(1);
    });
    let taken = hive.played.hubbed.hub.grow(Vec::new());
    assert!(taken.is_ok(), "the hub reads what the store has");
    let (status, text) = hive.launches(None);
    assert_eq!(status, 202, "a request is counted: {text}");
}
