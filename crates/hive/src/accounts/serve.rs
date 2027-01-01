//! The two commands of the person on the order of their accounts, as routes of the daemon
//! ([`OrderServe`]), and the part that gives them the home and the clock ([`OrderPart`]).
//!
//! Both are the person's alone. The hub asks whose a request is before it comes here
//! (`crate::daemon::inbox::sender`), so a process of a session is refused whatever credential it holds.
//!
//! A skip shows in the list of the accounts once it is answered, since the list reads it from the log. A new
//! order shows with the next scan of the definition files, within two seconds, since the file is what holds. A launch
//! in between goes by the old one.
//! Another new order that is given before that saw the old one, and is refused as a conflict.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::account_order::{OrderBody, SkipBody};
use hive_api::contract::door::{Reached, read_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::query::split;
use hive_api::contract::resource::Resource;
use hive_api::server::{Asking, problem};
use hive_core::clock::Clock;
use hive_core::id::{AccountId, NodeId};

use super::command::{Asks, Work, conflict, set, skip};
use super::file::clears;
use crate::daemon::parts::{Part, Serve, Stands, With, stays};
use crate::daemon::served::{Command, Job, Judges, Reply, Serving, Working};
use crate::daemon::sources::SystemEntropy;
use crate::setup::claude::files::OsFiles;
use crate::vault::NotOpened;

/// What a daemon gives its commands on the order.
#[derive(Clone)]
struct Kept {
    home: PathBuf,
    clock: Arc<dyn Clock>,
    stands: Stands,
}

impl Kept {
    /// Who asks for a command by the request of `serving` at the daemon of `node`.
    fn asks<'a>(&'a self, node: NodeId, serving: &'a Serving<'_>) -> Asks<'a> {
        Asks {
            actor: serving.actor,
            node,
            clock: self.clock.as_ref(),
            entropy: &SystemEntropy,
        }
    }
}

/// What the parts of the daemons of this process give, by their node: one, but in a test that runs
/// several daemons.
static OPEN: Mutex<Vec<(NodeId, Kept)>> = Mutex::new(Vec::new());

/// The part of the daemon that keeps the home of its accounts file for the commands on the order.
pub struct OrderPart {
    node: Option<NodeId>,
    stands: Stands,
}

impl Default for OrderPart {
    fn default() -> Self {
        Self {
            node: None,
            stands: stays(),
        }
    }
}

impl Part for OrderPart {
    fn name(&self) -> &'static str {
        "account order"
    }

    fn home_stands(&mut self, stands: &Stands) {
        self.stands = Arc::clone(stands);
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        if let Err(error) = self.keeps(with.home, with.clock) {
            with.diagnostics.say(format!(
                "The order of the accounts takes no command: {error}."
            ));
        }
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(node) = self.node.take() {
            open().retain(|(held, _)| *held != node);
        }
    }
}

impl OrderPart {
    /// Keeps `home` and `clock` for the commands of the node of that home, until the part stops. What a daemon
    /// before this one left half done there goes.
    fn keeps(&mut self, home: &Path, clock: &Arc<dyn Clock>) -> Result<(), NotOpened> {
        let node = crate::vault::node(home)?;
        if (self.stands)() {
            clears(&OsFiles, home);
        }
        let kept = Kept {
            home: home.to_owned(),
            clock: Arc::clone(clock),
            stands: Arc::clone(&self.stands),
        };
        let mut open = open();
        open.retain(|(held, _)| *held != node);
        open.push((node, kept));
        self.node = Some(node);
        Ok(())
    }
}

/// The routes of `account-order`.
#[derive(Default)]
pub struct OrderServe;

impl Serve for OrderServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::AccountOrder]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        answered(asking, serving).unwrap_or_else(|refused| refused)
    }
}

/// The command of a request, or the answer that refuses it: its query and its body first, and only then what
/// it asks, in the order of every route (the module doc of `hive_api::contract::routes`).
fn answered(asking: Asking<'_>, serving: &Serving<'_>) -> Result<Reply, Reply> {
    let refused = |why: Problem| Reply::Whole(problem(&why, &[]));
    let body = asking.body;
    let route = match asking.passed.reach() {
        Reached::Credential { route, .. } | Reached::Code { route, .. } => route,
        Reached::Refused {
            problem: why,
            allow,
        } => {
            return Err(Reply::Whole(problem(&why, &allow)));
        }
    };
    let pairs = split(asking.query).map_err(|bad| refused(bad.problem()))?;
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    (route.query.read)(&pairs).map_err(|bad| refused(bad.problem()))?;
    let node = serving.state.installation.node;
    if route.id == "account-order.skip" {
        let body: SkipBody = read_body(body).map_err(refused)?;
        let kept = kept(node).map_err(refused)?;
        let asks = kept.asks(node, serving);
        let views = serving.state.views.accounts().map_err(refused)?;
        let listed: Vec<AccountId> = views
            .iter()
            .filter_map(|view| Some(view.account.as_ref()?.id))
            .collect();
        let job = skip(body, &listed, asks).map_err(refused)?;
        Ok(Reply::Command(Command::new(job, conflict())))
    } else {
        let body: OrderBody = read_body(body).map_err(refused)?;
        let kept = kept(node).map_err(refused)?;
        let set = set(body, kept.home.clone(), OsFiles, kept.asks(node, serving));
        let set = set.map_err(refused)?;
        Ok(Reply::Working(writes(set, Arc::clone(&kept.stands))))
    }
}

/// The command whose work `set` writes the accounts file of a home, where that home stands at its path still. The
/// file is written by that path, so the home there is asked first. Both ask the disk, and so they do it before the
/// job of the writer. The work acts, so the daemon has it ask whose the command is right before it does
/// ([`Working::acting`]).
fn writes(set: Work, stands: Stands) -> Working {
    let work = move |still: Judges<'_>| {
        if !stands() {
            let gone = Problem::new(
                ErrorCode::CommandRefused,
                "The home of this daemon is no longer at its path, so the accounts file there was not changed.",
            );
            return Err(problem(&gone, &[]));
        }
        let job = set(still)?;
        let job: Job = Box::new(move |deciding| job(deciding));
        Ok(job)
    };
    Working::acting(work, conflict())
}

/// What the part of the daemon of a node keeps, or the refusal where none runs for it.
fn kept(node: NodeId) -> Result<Kept, Problem> {
    let open = open();
    let found = open.iter().find(|(held, _)| *held == node);
    found.map(|(_, kept)| kept.clone()).ok_or_else(|| {
        Problem::new(
            ErrorCode::CommandRefused,
            "This daemon did not read the ids of its home, so it takes no command on the order of the accounts.",
        )
    })
}

fn open() -> MutexGuard<'static, Vec<(NodeId, Kept)>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the part of a daemon gives, held for a node until the hold drops: for a test of a hub whose daemon
/// starts no part.
#[cfg(test)]
pub(crate) struct HeldOrder(NodeId);

#[cfg(test)]
impl HeldOrder {
    pub(crate) fn of(node: NodeId, home: PathBuf, clock: Arc<dyn Clock>, stands: Stands) -> Self {
        let mut open = open();
        open.retain(|(held, _)| *held != node);
        open.push((
            node,
            Kept {
                home,
                clock,
                stands,
            },
        ));
        Self(node)
    }
}

#[cfg(test)]
impl Drop for HeldOrder {
    fn drop(&mut self) {
        open().retain(|(held, _)| *held != self.0);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use hive_api::contract::error::{ErrorCode, Problem};
    use hive_core::clock::draw;
    use hive_core::event::{Data, ReadEvent};
    use hive_registry::file::{Disk, Root};
    use hive_registry::kinds::{accounts, every};
    use hive_registry::registry::load;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::hub::testing::{Hubbed, hub_with};
    use crate::daemon::hub::{Given, Hub, first_world};
    use crate::daemon::sources::SystemClock;

    const FIRST: &str = "019af463-8f9b-7001-8203-040506070801";
    const SECOND: &str = "019af463-8f9b-7001-8203-040506070802";

    /// A home with two accounts, and a hub that lists them.
    fn hubbed(word: &str, seed: u64) -> (Home, Hubbed, NodeId) {
        let home = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let one = |id: &str, name: &str| {
            format!(
                "[[account]]\nid = \"{id}\"\nname = \"{name}\"\nprovider = \"provider-a\"\nkind = \"subscription\"\n\n"
            )
        };
        let text = format!(
            "order = [\"first\", \"second\"]\n\n{}{}",
            one(FIRST, "first"),
            one(SECOND, "second")
        );
        std::fs::write(home.folder().join("accounts.toml"), text)
            .unwrap_or_else(|error| panic!("{error}"));
        let snapshot = load(&every(), &[Root::Home(home.folder().to_owned())], &Disk);
        assert_eq!(snapshot.problems(), []);
        let mut world = first_world();
        world.accounts = accounts::accounts(&snapshot);
        let mut node = None;
        let hubbed = hub_with(seed, |parts, token| {
            node = Some(parts.installation.node);
            let given = Given {
                token: Some(token),
                world,
                ..Given::default()
            };
            Hub::with(parts, given)
        });
        (home, hubbed, node.expect("the node of the hub"))
    }

    fn order_of(home: &Path) -> String {
        let text = std::fs::read_to_string(home.join("accounts.toml")).expect("the file");
        text.lines().next().expect("its first line").to_owned()
    }

    fn kinds(hubbed: &Hubbed) -> Vec<Data> {
        let read = |text: String| match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => event.data.clone(),
            other => panic!("{other:?}"),
        };
        hubbed.texts().into_iter().map(read).collect()
    }

    /// The part gives the commands the home of its own node, and how its daemon asks whether that home still
    /// stands, from its start to its stop, and nothing for a home without ids. Its start takes away what a daemon
    /// that was killed left beside the accounts file, where the home is its own still.
    #[test]
    fn the_part_gives_its_home_until_it_stops() {
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let homes = ["order-part-one", "order-part-two"]
            .map(|word| Home::new(word).unwrap_or_else(|error| panic!("{error}")));
        let mut parts = [OrderPart::default(), OrderPart::default()];
        // The daemon of the first says that its home is gone from its path.
        let gone: Stands = Arc::new(|| false);
        parts[0].home_stands(&gone);
        for (part, home) in parts.iter_mut().zip(&homes) {
            let unread = part.keeps(home.folder(), &clock);
            assert_eq!(unread, Err(NotOpened::NoIds));
            assert_eq!(part.node, None);
            crate::daemon::ids::kept(home.folder(), || {
                draw(&SystemClock, &SystemEntropy).map_err(io::Error::other)
            })
            .expect("the ids of the home are written");
            std::fs::write(home.folder().join("accounts.toml.hive-new"), "half a fi")
                .expect("the file is written");
            assert_eq!(part.keeps(home.folder(), &clock), Ok(()));
        }
        let left = [&homes[0], &homes[1]]
            .map(|home| home.folder().join("accounts.toml.hive-new").exists());
        assert_eq!(left, [true, false]);
        let nodes = [&parts[0], &parts[1]].map(|part| part.node.expect("the node of the part"));
        let gives = || nodes.map(|node| kept(node).ok().map(|kept| kept.home));
        let [one, two] = [&homes[0], &homes[1]].map(|home| Some(home.folder().to_owned()));
        assert_eq!(gives(), [one, two.clone()]);
        let stand = nodes.map(|node| kept(node).ok().map(|kept| (kept.stands)()));
        assert_eq!(stand, [Some(false), Some(true)], "each asks its own daemon");
        parts[0].stop();
        assert_eq!(gives(), [None, two]);
        parts[1].stop();
        assert_eq!(gives(), [None, None]);
    }

    /// A command that the daemon takes no more right before its act writes nothing: what the door gives the work
    /// reaches the file.
    #[test]
    fn a_new_order_that_the_door_refuses_late_is_not_written() {
        let (home, _, node) = hubbed("order-late", 62);
        let (first, second) = (
            FIRST.parse().expect("an id"),
            SECOND.parse().expect("an id"),
        );
        let body = OrderBody {
            order: vec![second, first],
            seen: vec![first, second],
        };
        let person =
            serde_json::json!({"kind": "person", "person": "019af463-8f9b-7001-8203-0405060708aa"});
        let person = serde_json::from_value(person).expect("a person");
        let asks = Asks {
            actor: Some(&person),
            node,
            clock: &SystemClock,
            entropy: &SystemEntropy,
        };
        let order = || order_of(home.folder());
        let was = order();
        for (passes, expect) in [(false, Some(403)), (true, None)] {
            let set = set(body.clone(), home.folder().to_owned(), OsFiles, asks);
            let command = writes(set.expect("the work"), stays());
            let late = Problem::new(ErrorCode::OriginRefused, "a session");
            command.judged.by(move || match passes {
                true => Ok(()),
                false => Err(problem(&late, &[])),
            });
            let gave = (command.work)();
            assert_eq!(gave.err().map(|answer| answer.status), expect);
            assert_eq!(order() == was, !passes);
        }
    }

    /// The two routes of a daemon record what the person asked, and a refusal of the command reaches the
    /// person as the contract says it. A home that is gone from its path keeps its file.
    #[test]
    fn the_daemon_serves_the_two_commands_on_the_order() {
        let (home, mut hubbed, node) = hubbed("order-serve", 61);
        let token = hubbed.token.clone();
        // Each command has an id of its own, or the ledger of the commands answers it.
        let mut sent = 0;
        let mut post = |hubbed: &mut Hubbed, path: &str, body: serde_json::Value| {
            sent += 1;
            let id = format!("019af463-8f9b-7001-8203-{sent:012}");
            let headers = [("Hive-Command", id.as_str())];
            let answer = hubbed.ask("POST", path, &token, &headers, body.to_string().as_bytes());
            let error = serde_json::from_slice::<Problem>(&answer.body);
            (answer.status, error.ok().map(|problem| problem.error))
        };
        let skip = serde_json::json!({"account": FIRST, "skipped": true, "until": null});
        let turned = serde_json::json!({"order": [SECOND, FIRST], "seen": [FIRST, SECOND]});
        let (skips, orders) = ("/v1/account-order/skips", "/v1/account-order");
        let refused = (422, Some(ErrorCode::CommandRefused));

        // Before its part starts the daemon takes neither.
        assert_eq!(post(&mut hubbed, skips, skip.clone()), refused);
        assert_eq!(post(&mut hubbed, orders, turned.clone()), refused);

        let there = Arc::new(AtomicBool::new(false));
        let stands: Stands = {
            let there = Arc::clone(&there);
            Arc::new(move || there.load(Ordering::SeqCst))
        };
        let folder = home.folder().to_owned();
        let _held = HeldOrder::of(node, folder.clone(), Arc::new(SystemClock), stands);
        assert_eq!(post(&mut hubbed, orders, turned.clone()), refused);
        assert_eq!(order_of(&folder), "order = [\"first\", \"second\"]");
        assert_eq!(kinds(&hubbed), []);
        there.store(true, Ordering::SeqCst);

        assert_eq!(post(&mut hubbed, skips, skip), (202, None));
        assert_eq!(post(&mut hubbed, orders, turned.clone()), (202, None));
        assert_eq!(order_of(&folder), "order = [\"second\", \"first\"]");
        let said = kinds(&hubbed);
        assert!(
            matches!(
                said[..],
                [Data::AccountSkipSet(_), Data::AccountReordered(_)]
            ),
            "{said:?}"
        );

        // The same again saw an order that is no longer the one that holds.
        let conflict = (409, Some(ErrorCode::CommandConflict));
        assert_eq!(post(&mut hubbed, orders, turned), conflict);
        let old = serde_json::json!({"order": [FIRST, SECOND], "seen": [FIRST, SECOND]});
        assert_eq!(post(&mut hubbed, orders, old), conflict);
        let same = serde_json::json!({"order": [SECOND, FIRST], "seen": [SECOND, FIRST]});
        assert_eq!(post(&mut hubbed, orders, same), refused);
        // An account of no list, a body that leaves a field out, and a query that no route here takes.
        let unlisted = serde_json::json!({"account": "019af463-8f9b-7001-8203-040506070809", "skipped": true, "until": null});
        let not_found = (404, Some(ErrorCode::NotFound));
        assert_eq!(post(&mut hubbed, skips, unlisted), not_found);
        let short = serde_json::json!({"account": FIRST, "skipped": true});
        let bad_body = (400, Some(ErrorCode::BadBody));
        assert_eq!(post(&mut hubbed, skips, short.clone()), bad_body);
        let bad_query = (400, Some(ErrorCode::BadParameter));
        let asked = format!("{skips}?project=1");
        assert_eq!(post(&mut hubbed, &asked, short), bad_query);
        assert_eq!(kinds(&hubbed).len(), 2);
    }
}
