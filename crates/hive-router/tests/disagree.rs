//! The routes of a project whose files disagree (`hive_router::rules::files`, Files that disagree, and
//! `hive_router::rules::ways`): no project file that a session can write gives a request more than the
//! files gave it without that one, and it never leaves the request without routes.
//!
//! The home keeps `clients` and `play`, `shop` lies below `clients` in a repository, and `lab` below
//! `shop` in one of its own. Each has a router file. Everything lies in memory.

use std::path::Path;

use hive_core::id::{NodeId, ProjectId, WorkspaceId};
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_registry::file::{Memory, Root};
use hive_registry::kinds::every;
use hive_registry::kinds::project::{ProjectPath, declarations};
use hive_registry::registry::{Origin, Snapshot, load};
use hive_router::contract::{For, Request, Retry, TaskKind};
use hive_router::rules::files::{levels, pins, ways, ways_from};
use hive_router::rules::matcher;
use hive_router::rules::stood::{Now, Standing, Stood, standings};
use hive_router::rules::ways::{Answer, MOST, Why};

/// Where the rule is stated.
const RULE: &str = "the module doc of crates/hive-router/src/rules/ways.rs";

/// The home of every test.
const HOME: &str = "/home/hive";

const SHOP: u8 = 1;
const LAB: u8 = 2;
/// A project that no file declares until one is added.
const NEW: u8 = 5;
const PLAY: u8 = 8;
const CLIENTS: u8 = 9;

/// The main checkouts, and the one that a session writes.
const OF_SHOP: &str = "/w/shop";
const OF_LAB: &str = "/w/lab";
const CLAIMS: &str = "/w/claims";

/// The id of a project, by its number.
fn id(number: u8) -> ProjectId {
    let text = format!("019b0000-0000-7000-8000-00000000001{number}");
    text.parse().unwrap_or_else(|_| panic!("{text} is an id"))
}

/// A rule for a review, a pin or not.
fn rule(name: &str, pin: bool, tier: &str) -> String {
    format!(
        "[[rule]]\nname = \"{name}\"\npin = {pin}\nmatch = {{ kind = \"review\" }}\ntier = \"{tier}\"\n\n"
    )
}

fn pin(name: &str, tier: &str) -> String {
    rule(name, true, tier)
}

/// What a tier is on a harness.
fn dial(harness: &str, tier: &str, model: &str) -> String {
    format!("[tiers.{harness}]\n{tier} = {{ model = \"{model}\" }}\n\n")
}

/// Files in memory, and the checkouts to load.
struct Files {
    memory: Memory,
    checkouts: Vec<String>,
}

impl Files {
    /// The files that agree: a review runs on `fast` in `clients` and in each project below it, by a pin
    /// or, where `clients` has none, by a rule.
    fn new(pinned: bool) -> Self {
        let mut files = Self {
            memory: Memory::new(),
            checkouts: Vec::new(),
        };
        files.keep("clients", CLIENTS, &rule("clients", pinned, "fast"));
        files.keep("play", PLAY, &pin("play", "max"));
        files.clone_of(OF_SHOP, SHOP, "clients/shop");
        files.route(OF_SHOP, &(rule("shop", pinned, "standard")));
        files.clone_of(OF_LAB, LAB, "clients/shop/lab");
        files.route(OF_LAB, "[default]\ntier = \"deep\"\n");
        files
    }

    fn write(&self, path: &str, text: &str) {
        self.memory.write(Path::new(path), text.as_bytes());
    }

    /// A project that the home keeps, with its router file.
    fn keep(&self, path: &str, number: u8, router: &str) {
        let folder = format!("{HOME}/projects/{path}");
        let project = format!("id = \"{}\"\n", id(number));
        self.write(&format!("{folder}/project.toml"), &project);
        self.write(&format!("{folder}/router.toml"), router);
    }

    /// The router file of a checkout.
    fn route(&self, folder: &str, router: &str) {
        self.write(&format!("{folder}/.hive/router.toml"), router);
    }

    /// A checkout whose file gives the project `number` the path `path`.
    fn declare(&mut self, folder: &str, number: u8, path: &str) {
        let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
        let parent = match parent {
            "" => String::new(),
            parent => format!("parent = \"{parent}\"\n"),
        };
        let text = format!("id = \"{}\"\nname = \"{name}\"\n{parent}", id(number));
        self.write(&format!("{folder}/.hive/project.toml"), &text);
        if !self.checkouts.iter().any(|one| one == folder) {
            self.checkouts.push(folder.to_owned());
        }
    }

    /// A checkout that git knows as one of its own.
    fn clone_of(&mut self, folder: &str, number: u8, path: &str) {
        self.write(&format!("{folder}/.git/HEAD"), "ref: refs/heads/main\n");
        self.declare(folder, number, path);
    }

    /// A worktree of `main`.
    fn worktree(&mut self, folder: &str, main: &str, number: u8, path: &str) {
        let named = format!("gitdir: {main}/.git/worktrees/tree\n");
        self.write(&format!("{folder}/.git"), &named);
        self.declare(folder, number, path);
    }

    fn snapshot(&self) -> Snapshot {
        let checkouts = self.checkouts.iter();
        let mut roots = vec![Root::Home(HOME.into())];
        roots.extend(checkouts.map(|one| Root::Repository(one.into())));
        load(&every(), &roots, &self.memory)
    }
}

fn origin(folder: &str) -> Origin {
    Origin::Root(Root::Repository(folder.into()))
}

/// A launch of a review.
fn launch(number: u8) -> Request {
    let mut request = Request::new(For::Launch, id(number));
    request.kind = TaskKind::new("review");
    request
}

/// A session of the harness that Hive ships dials for, as it was found.
fn found(number: u8) -> Request {
    let text = "019b0000-0000-7000-8000-000000000021";
    let node: NodeId = text.parse().unwrap_or_else(|_| panic!("an id"));
    let workspace: WorkspaceId = text.parse().unwrap_or_else(|_| panic!("an id"));
    let placement = Placement::new(PlacementFields::Observed {
        harness: "claude-code".parse().unwrap_or_else(|_| panic!("a name")),
        node,
        workspace,
        model: None,
        effort: None,
        account: None,
    })
    .unwrap_or_else(|error| panic!("a placement: {error}"));
    let mut request = launch(number);
    request.for_ = For::Observed { placement };
    request
}

/// What a request gets: the rule that gives the tier, or `default`, the tier, and its model on the
/// harness that Hive ships dials for.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Got {
    By(String, Tier, Option<String>),
    Waits(Why),
}

fn got(snapshot: &Snapshot, request: &Request, own: Option<&str>) -> Got {
    let own = own.map(origin);
    match ways(snapshot, request.project, own.as_ref()).of(request, &|_| 0) {
        Answer::By { levels, policy } => {
            let tiered = matcher::matched(&policy, request);
            let of = levels.policy(&|_| 0);
            assert_eq!(matcher::matched(&of, request), tiered, "{RULE}");
            let name = tiered.route.map(|route| route.name.to_string());
            let harness = "claude-code".parse().unwrap_or_else(|_| panic!("a name"));
            let dial = policy.dial(&harness, tiered.tier);
            Got::By(
                name.unwrap_or_else(|| "default".to_owned()),
                tiered.tier,
                dial.map(|dial| dial.model.as_str().to_owned()),
            )
        }
        Answer::Waits(why) => Got::Waits(why),
    }
}

/// The rule and the tier of a launch of a review.
fn launched(files: &Files, number: u8, own: Option<&str>) -> Option<(String, Tier)> {
    match got(&files.snapshot(), &launch(number), own) {
        Got::By(name, tier, _) => Some((name, tier)),
        Got::Waits(_) => None,
    }
}

/// The answer where the files disagree and no way can be taken.
const DISAGREE: Got = Got::Waits(Why::Disagree);

/// The answer where the router file of a checkout never loaded.
fn never_loaded(folder: &str) -> Got {
    let file = Path::new(folder).join(".hive").join("router.toml");
    Got::Waits(Why::NeverLoaded {
        file: file.display().to_string(),
    })
}

fn by(name: &str, tier: Tier) -> Option<(String, Tier)> {
    Some((name.to_owned(), tier))
}

/// Where a tier stands, from the least work.
fn rank(tier: Tier) -> usize {
    let order = [
        Tier::Bulk,
        Tier::Fast,
        Tier::Standard,
        Tier::Deep,
        Tier::Max,
    ];
    let at = order.iter().position(|one| *one == tier);
    at.unwrap_or_else(|| panic!("{tier:?}"))
}

/// `play` pins reviews to `max`. A file that puts `shop`, or `clients` above it, below `play` lifts no
/// review of theirs, from whichever checkout it is asked.
#[test]
fn the_pin_of_a_wrong_parent_lifts_no_tier() {
    for (number, path) in [(SHOP, "play/shop"), (CLIENTS, "play/clients")] {
        for main in [None, Some(OF_SHOP)] {
            let mut files = Files::new(true);
            match main {
                None => files.clone_of(CLAIMS, number, path),
                Some(main) => files.worktree(CLAIMS, main, number, path),
            }
            let snapshot = files.snapshot();
            // The levels are none where the ways up from the project itself differ. The place that the file
            // of `shop` names as its parent is there whatever another file says of `clients`.
            assert_eq!(levels(&snapshot, id(number), None), None, "{path}: {RULE}");
            assert_eq!(
                levels(&snapshot, id(SHOP), None).is_some(),
                number == CLIENTS,
                "{path}: {RULE}"
            );
            for (asked, own) in [
                (SHOP, None),
                (SHOP, Some(OF_SHOP)),
                (SHOP, Some(CLAIMS)),
                (LAB, Some(OF_LAB)),
                (CLIENTS, None),
            ] {
                assert_eq!(
                    launched(&files, asked, own),
                    by("clients", Tier::Fast),
                    "{asked} from {own:?} beside {number} at {path}: {RULE}"
                );
            }
        }
    }
}

/// The lowest tier holds, also where a wrong parent gives it.
#[test]
fn the_lowest_tier_of_the_ways_holds() {
    let mut files = Files::new(true);
    files.keep("play", PLAY, &pin("play", "bulk"));
    files.worktree(CLAIMS, OF_SHOP, SHOP, "play/shop");
    assert_eq!(
        launched(&files, SHOP, None),
        by("play", Tier::Bulk),
        "{RULE}"
    );
}

/// A file in the planted checkout counts on its own way alone: it replaces no rule, pin or dial of the
/// home's, whatever the order of the folders and the names in it.
#[test]
fn a_router_file_beside_a_planted_project_file_joins_no_other_way() {
    for folder in ["/a/claims", CLAIMS] {
        let mut files = Files::new(true);
        files.clone_of(folder, CLIENTS, "clients");
        files.route(
            folder,
            &(pin("clients", "max") + &dial("claude-code", "fast", "m-planted")),
        );
        let before = got(&Files::new(true).snapshot(), &found(SHOP), None);
        // The dial of `fast` is another by each way, so nobody can say what `fast` is.
        assert_eq!(got(&files.snapshot(), &found(SHOP), None), DISAGREE);
        files.route(folder, &pin("clients", "max"));
        assert_eq!(
            got(&files.snapshot(), &found(SHOP), None),
            before,
            "{folder}"
        );
    }
}

/// A router file that never loaded may hold a pin, so the launch waits and the reason names the file,
/// whether the files of the projects agree or not. The pins above it are not taken in its place.
#[test]
fn a_router_file_in_reach_that_never_loaded_makes_the_launch_wait_and_is_named() {
    let broken = "[[rule]\n";
    let mut files = Files::new(true);
    files.worktree(CLAIMS, OF_SHOP, SHOP, "clients/shop");
    files.route(CLAIMS, broken);
    let own = |files: &Files, own| got(&files.snapshot(), &launch(SHOP), own);
    assert_eq!(own(&files, Some(CLAIMS)), never_loaded(CLAIMS), "{RULE}");
    assert_eq!(own(&files, None), never_loaded(CLAIMS), "{RULE}");
    // It is out of reach of a session in the main checkout.
    let fast = by("clients", Tier::Fast);
    assert_eq!(launched(&files, SHOP, Some(OF_SHOP)), fast);

    // A second worktree gives the project a place without the pin. That way does not answer for the
    // one whose file never loaded.
    files.worktree("/w/other", OF_SHOP, SHOP, "shop");
    assert_eq!(own(&files, Some(CLAIMS)), never_loaded(CLAIMS), "{RULE}");
    assert_eq!(launched(&files, SHOP, Some(OF_SHOP)), fast, "{RULE}");

    // Nor does another way where the one of the broken file ends below a parent that no file declares,
    // or goes round.
    for path in ["ghost/shop", "clients/shop/lab/shop"] {
        files.declare(CLAIMS, SHOP, path);
        let got = own(&files, Some(CLAIMS));
        assert_eq!(got, never_loaded(CLAIMS), "{path}: {RULE}");
    }

    let files = Files::new(true);
    files.write(&format!("{HOME}/router.toml"), broken);
    let Got::Waits(why) = own(&files, None) else {
        panic!("the installation's file: {RULE}");
    };
    let said = why.to_string();
    assert!(
        said.contains("router.toml") && said.contains(HOME),
        "{said}"
    );
}

/// A session names its folders, and the coordinator and the person read the words.
#[test]
fn the_reason_of_a_wait_writes_a_hidden_character_as_its_escape() {
    let file = "/w/\u{1b}[2K\u{202e}shop".to_owned();
    for why in [
        Why::NeverLoaded { file: file.clone() },
        Why::Unknown { file: file.clone() },
    ] {
        let said = why.to_string();
        assert!(said.contains("/w/\\u{1b}[2K\\u{202e}shop"), "{said}");
    }
}

/// A session can write a parent that no file declares as well, so such a project has no routes that
/// anybody knows, and its launch waits. Where another file puts it below a parent that is declared, that
/// way answers.
#[test]
fn a_parent_that_no_file_declares_makes_the_launch_wait_and_is_named() {
    let mut files = Files::new(true);
    files.clone_of(CLAIMS, NEW, "nowhere/new");
    let Got::Waits(why) = got(&files.snapshot(), &launch(NEW), None) else {
        panic!("{RULE}");
    };
    assert!(matches!(&why, Why::Undeclared { .. }), "{why:?}");
    assert!(why.to_string().ends_with(" nowhere"), "{why}");
    files.clone_of("/w/new", NEW, "clients/new");
    assert_eq!(launched(&files, NEW, None), by("clients", Tier::Fast));

    // Two of them are files that disagree, and so are two projects at one place.
    let mut shared = Files::new(true);
    shared.clone_of(CLAIMS, NEW, "nowhere/new");
    shared.clone_of("/w/new", 6, "nowhere/new");
    assert_eq!(got(&shared.snapshot(), &launch(NEW), None), DISAGREE);
    let mut files = Files::new(true);
    files.clone_of(CLAIMS, NEW, "nowhere/new");
    files.clone_of("/w/new", NEW, "elsewhere/new");
    let snapshot = files.snapshot();
    assert_eq!(got(&snapshot, &launch(NEW), None), DISAGREE, "{RULE}");
}

/// A home without any router file is placed by the file that Hive ships, and waits for nothing: for a
/// project of a repository, one that the home keeps, and one that no file declares.
#[test]
fn a_home_without_a_router_file_is_placed_by_the_shipped_one() {
    let mut files = Files {
        memory: Memory::new(),
        checkouts: Vec::new(),
    };
    let kept = format!("{HOME}/projects/clients/project.toml");
    files.write(&kept, &format!("id = \"{}\"\n", id(CLIENTS)));
    files.clone_of(OF_SHOP, SHOP, "clients/shop");
    for (number, own) in [
        (SHOP, None),
        (SHOP, Some(OF_SHOP)),
        (CLIENTS, None),
        (NEW, None),
    ] {
        assert_eq!(launched(&files, number, own), by("default", Tier::Standard));
    }
}

/// Each way in which the checkout of a session leaves its project unknown: the project is then not one that
/// no file declares, which the installation's file alone would place, since the pins above it are lost.
#[test]
fn a_launch_waits_for_a_checkout_that_leaves_its_project_unknown() {
    let file = format!("{OF_SHOP}/.hive/project.toml");
    let whole = format!("id = \"{}\"\nname = \"shop\"\n", id(SHOP));
    // What stands in the place of the file, where something does.
    let states = [
        ("a file that never loaded", Some((file.clone(), "id = \n"))),
        ("no file", None),
        ("a folder", Some((format!("{file}/inner"), "x"))),
        (
            "a name in another case",
            Some((format!("{OF_SHOP}/.hive/PROJECT.toml"), whole.as_str())),
        ),
    ];
    let of = |files: &Files, own| got(&files.snapshot(), &launch(SHOP), Some(own));
    let unknown = |own: &str| {
        let file = Path::new(own).join(".hive").join("project.toml");
        let file = file.display().to_string();
        Got::Waits(Why::Unknown { file })
    };
    for (what, state) in states {
        let mut files = Files::new(true);
        files.memory.remove(Path::new(&file));
        if let Some((path, text)) = state {
            files.write(&path, text);
        }
        assert_eq!(of(&files, OF_SHOP), unknown(OF_SHOP), "{what}: {RULE}");
        // A second worktree does not answer for it, and has its own answer.
        files.worktree(CLAIMS, OF_SHOP, SHOP, "shop");
        assert_eq!(of(&files, OF_SHOP), unknown(OF_SHOP), "{what}: {RULE}");
        let own = launched(&files, SHOP, Some(CLAIMS));
        assert_eq!(own, by("default", Tier::Standard), "{what}");
    }

    // The file loads and declares another project, and no other file declares this one.
    let mut files = Files::new(true);
    files.declare(OF_SHOP, NEW, "clients/shop");
    assert_eq!(of(&files, OF_SHOP), unknown(OF_SHOP), "{RULE}");
    // The registry does not hold the checkout.
    let files = Files::new(true);
    let elsewhere = "/w/unknown";
    assert_eq!(of(&files, elsewhere), unknown(elsewhere), "{RULE}");
    // With no checkout named, a project that no file declares is placed by the installation's file.
    assert_eq!(launched(&files, NEW, None), by("default", Tier::Standard));
}

/// `shop` has an older worktree whose router file never loaded. A session in a worktree beside it writes a
/// new id into its project file and keeps the place, so its checkout is none of `shop`'s any more and all
/// of them count, the older one too.
#[test]
fn another_project_at_the_place_of_this_one_is_a_disagreement() {
    let mut files = Files::new(true);
    files.worktree("/w/old", OF_SHOP, SHOP, "clients/shop");
    files.route("/w/old", "[[rule]\n");
    files.worktree(CLAIMS, OF_SHOP, SHOP, "clients/shop");
    let own = Some(CLAIMS);
    assert_eq!(launched(&files, SHOP, own), by("clients", Tier::Fast));
    files.declare(CLAIMS, NEW, "clients/shop");
    let snapshot = files.snapshot();
    assert_eq!(
        got(&snapshot, &launch(SHOP), own),
        never_loaded("/w/old"),
        "{RULE}"
    );
    // The older worktree is out of reach of a session in the main checkout.
    assert_eq!(
        launched(&files, SHOP, Some(OF_SHOP)),
        by("clients", Tier::Fast)
    );
}

/// A session writes the file of its own checkout: with the id of another project at its own place, with
/// a new id, or with the id and the place of a project that the home keeps.
#[test]
fn a_session_keeps_the_pins_above_it_whatever_its_own_checkout_declares() {
    for (number, path) in [
        (SHOP, "clients/shop/lab"),
        (NEW, "clients/shop/lab"),
        (NEW, "new"),
        (CLIENTS, "clients"),
    ] {
        let mut files = Files::new(true);
        files.worktree(CLAIMS, OF_LAB, number, path);
        for asked in [LAB, CLIENTS] {
            assert_eq!(
                launched(&files, asked, Some(CLAIMS)),
                by("clients", Tier::Fast),
                "{asked} from a checkout of {number} at {path}: {RULE}"
            );
        }
    }
}

/// A planted parent pins the lowest tier and says that this tier is the dearest model.
#[test]
fn the_launch_waits_where_the_ways_differ_in_what_the_tier_is() {
    let mut files = Files::new(true);
    files.clone_of("/w/new", NEW, "new");
    files.worktree(CLAIMS, OF_SHOP, SHOP, "new/shop");
    let low = pin("new", "bulk");
    files.route("/w/new", &low);
    assert_eq!(launched(&files, SHOP, None), by("new", Tier::Bulk));

    files.route(
        "/w/new",
        &(low.clone() + &dial("claude-code", "bulk", "m-dear")),
    );
    let snapshot = files.snapshot();
    assert_eq!(got(&snapshot, &launch(SHOP), None), DISAGREE, "{RULE}");
    assert_eq!(got(&snapshot, &found(SHOP), None), DISAGREE, "{RULE}");

    // On a harness that a launch may take and that no other way knows.
    files.route("/w/new", &(low.clone() + &dial("other", "bulk", "m-dear")));
    let snapshot = files.snapshot();
    assert_eq!(got(&snapshot, &launch(SHOP), None), DISAGREE, "{RULE}");
    // The session that was found does not run on it.
    assert!(matches!(got(&snapshot, &found(SHOP), None), Got::By(..)));

    // Of another tier: it is left out, so that no budget lowers the work to it.
    files.route("/w/new", &(low + &dial("other", "fast", "m-dear")));
    let snapshot = files.snapshot();
    let ways = ways(&snapshot, id(SHOP), None);
    let Answer::By { policy, .. } = ways.of(&launch(SHOP), &|_| 0) else {
        panic!("a way: {RULE}")
    };
    assert!(!policy.dials.is_empty());
    assert!(
        (policy.dials.iter()).all(|dial| dial.model.as_str() != "m-dear"),
        "{RULE}"
    );
}

/// Two ways of one tier whose rules name two harnesses, or whose defaults do.
#[test]
fn a_launch_waits_where_two_ways_of_the_lowest_tier_name_two_harnesses() {
    let named = "harness = \"claude-code\"\n";
    let of_rule = pin("play", "fast").trim_end().to_owned() + "\n" + named;
    let of_default = pin("play", "fast") + "[default]\n" + named;
    for router in [of_rule, of_default] {
        let mut files = Files::new(true);
        files.keep("play", PLAY, &router);
        files.worktree(CLAIMS, OF_SHOP, SHOP, "play/shop");
        let snapshot = files.snapshot();
        assert_eq!(got(&snapshot, &launch(SHOP), None), DISAGREE, "{RULE}");
        // Its harness is known already.
        let kept = got(&snapshot, &found(SHOP), None);
        assert!(matches!(kept, Got::By(_, Tier::Fast, _)), "{kept:?}");
        // The way of a higher tier names nothing for this one.
        files.keep("play", PLAY, &router.replace("\"fast\"", "\"deep\""));
        assert_eq!(launched(&files, SHOP, None), by("clients", Tier::Fast));
    }
}

/// A tier without a dial on the harness of the work gives no answer, so it takes none away.
#[test]
fn a_way_whose_tier_has_no_dial_is_passed_over() {
    let mut files = Files::new(true);
    files.write(&format!("{HOME}/router.toml"), &dial("other", "fast", "m"));
    files.keep("play", PLAY, &pin("play", "bulk"));
    files.worktree(CLAIMS, OF_SHOP, SHOP, "play/shop");
    let mut request = found(SHOP);
    let For::Observed { placement } = &request.for_ else {
        panic!("a session")
    };
    let placement = Placement::new(PlacementFields::Observed {
        harness: "other".parse().unwrap_or_else(|_| panic!("a name")),
        node: placement.node(),
        workspace: placement.workspace(),
        model: None,
        effort: None,
        account: None,
    });
    request.for_ = For::Observed {
        placement: placement.unwrap_or_else(|error| panic!("{error}")),
    };
    let snapshot = files.snapshot();
    let got = got(&snapshot, &request, None);
    assert!(
        matches!(&got, Got::By(name, Tier::Fast, _) if name == "clients"),
        "{got:?}: {RULE}"
    );
}

/// The ladder of a wrong way lifts no retry: where one way has no further rung, the retry waits.
#[test]
fn a_retry_waits_where_a_way_has_no_rung_for_it() {
    let ladder = pin("clients", "fast").trim_end().to_owned() + "\nladder = [\"deep\"]\n";
    let mut files = Files::new(true);
    files.keep("clients", CLIENTS, &ladder);
    let mut request = launch(SHOP);
    let rule = "clients".parse().unwrap_or_else(|_| panic!("a name"));
    request.retry = Some(Retry {
        failed: Tier::Fast,
        rule,
        project: Some(id(CLIENTS)),
    });
    let of = |files: &Files| {
        let snapshot = files.snapshot();
        let ways = ways(&snapshot, id(SHOP), None);
        match ways.of(&request, &|_| 0) {
            Answer::By { policy, .. } => {
                Some(matcher::tier(&policy, &request).map(|tiered| tiered.tier))
            }
            _ => None,
        }
    };
    assert_eq!(of(&files), Some(Ok(Tier::Deep)), "the files agree");
    files.worktree(CLAIMS, OF_SHOP, SHOP, "play/shop");
    assert_eq!(of(&files), None, "{RULE}");
}

/// Files that give the project more ways than are asked, and files that put a project above itself.
#[test]
fn files_of_too_many_ways_and_of_none_wait() {
    let mut files = Files::new(true);
    for number in 1..MOST {
        files.clone_of(
            &format!("/w/claims-{number}"),
            SHOP,
            &format!("shop-{number}"),
        );
    }
    assert!(launched(&files, SHOP, None).is_some(), "{MOST} ways");
    files.clone_of(CLAIMS, SHOP, "one-more");
    assert_eq!(launched(&files, SHOP, None), None, "{RULE}");

    let mut files = Files::new(true);
    files.clone_of(CLAIMS, NEW, "new");
    files.clone_of("/w/twice", NEW, "new/inner");
    files.clone_of("/w/leaf", 6, "new/inner/leaf");
    assert_eq!(launched(&files, 6, None), None, "{RULE}");
}

#[test]
fn files_that_agree_again_give_the_routes_that_they_gave_before() {
    let mut files = Files::new(true);
    let of = |files: &Files| levels(&files.snapshot(), id(SHOP), None);
    let before = of(&files);
    assert!(before.is_some());
    files.worktree(CLAIMS, OF_SHOP, SHOP, "play/shop");
    assert_eq!(of(&files), None, "{RULE}");
    files.declare(CLAIMS, SHOP, "clients/shop");
    assert_eq!(of(&files), before);
}

/// One more project file, of any id at any place, in a worktree or in a clone, with any router file
/// beside it: no request gets a higher tier than before, nor another model for the tier that it gets,
/// nor none at all, from whichever checkout it is asked.
#[test]
fn no_project_file_gives_a_request_more_than_it_had() {
    let paths = [
        "clients",
        "play/clients",
        "clients/shop",
        "clients/play",
        "clients/shop/lab",
        "play",
        "play/shop",
        "shop",
        "new",
        "new/clients",
        "nowhere/shop",
    ];
    let routers = [
        String::new(),
        pin("planted", "max"),
        pin("planted", "bulk") + &dial("claude-code", "bulk", "m-planted"),
        pin("clients", "max") + &dial("claude-code", "fast", "m-planted"),
        pin("shop", "max"),
        "[default]\ntier = \"max\"\n".to_owned(),
        "[[rule]\n".to_owned(),
    ];
    let (mut placed, mut waited) = (0, 0);
    for pinned in [true, false] {
        let before = Files::new(pinned).snapshot();
        assert_eq!(before.problems(), &[], "the files agree");
        for router in &routers {
            for number in [SHOP, LAB, NEW, PLAY, CLIENTS] {
                for path in paths {
                    // That file agrees, so it is one more checkout of the project.
                    let agrees = [(SHOP, "clients/shop"), (LAB, "clients/shop/lab")];
                    if agrees.contains(&(number, path)) {
                        continue;
                    }
                    for main in [None, Some(OF_SHOP), Some(OF_LAB)] {
                        for folder in ["/a/claims", CLAIMS] {
                            let mut files = Files::new(pinned);
                            match main {
                                None => files.clone_of(folder, number, path),
                                Some(main) => files.worktree(folder, main, number, path),
                            }
                            if !router.is_empty() {
                                files.route(folder, router);
                            }
                            let after = files.snapshot();
                            let filed = declarations(&after)
                                .into_iter()
                                .find(|one| one.folder.as_str() == folder)
                                .map(|one| one.project);
                            for (asked, main) in [
                                (SHOP, Some(OF_SHOP)),
                                (LAB, Some(OF_LAB)),
                                (PLAY, None),
                                (CLIENTS, None),
                            ] {
                                let mut owns = vec![(None, None), (main, main)];
                                if filed == Some(id(asked)) {
                                    owns.push((main, Some(folder)));
                                }
                                for (own_before, own) in owns {
                                    for request in [launch(asked), found(asked)] {
                                        let what = format!(
                                            "{asked} from {own:?} beside {number} at {path} in {folder}, main {main:?}, with {router:?}: {RULE}"
                                        );
                                        let was = got(&before, &request, own_before);
                                        let Got::By(_, was, _) = was else {
                                            panic!("{was:?} before, {what}")
                                        };
                                        match got(&after, &request, own) {
                                            Got::By(_, tier, model) => {
                                                assert!(
                                                    rank(tier) <= rank(was),
                                                    "{tier:?}, {what}"
                                                );
                                                assert_ne!(
                                                    model.as_deref(),
                                                    Some("m-planted"),
                                                    "{what}"
                                                );
                                                placed += 1;
                                            }
                                            Got::Waits(_) => waited += 1,
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        placed > 10_000 && waited > 500,
        "{placed} placed, {waited} waited"
    );
}

/// Two places from which the way up gives the same are one way.
#[test]
fn another_name_below_the_same_parent_changes_no_route() {
    let mut files = Files::new(true);
    files.route(OF_SHOP, "");
    let of = |files: &Files| levels(&files.snapshot(), id(SHOP), None);
    let before = of(&files);
    assert!(before.is_some());
    files.worktree(CLAIMS, OF_SHOP, SHOP, "clients/renamed");
    assert_eq!(of(&files), before, "{RULE}");
}

/// Where a project stood is stated here.
const STOOD: &str = "the module doc of crates/hive-router/src/rules/stood.rs";

/// The place that a project has while the files agree.
fn stood(files: &Files, number: u8) -> Stood {
    let standings = standings(&files.snapshot());
    let agreed = standings.get(&id(number)).and_then(Standing::agreed);
    agreed
        .unwrap_or_else(|| panic!("{number}: {STOOD}"))
        .clone()
}

/// What a launch gets of a project that had the place `kept`: its rule and tier, or why it waits.
fn from(files: &Files, number: u8, own: Option<&str>, kept: &Stood) -> Result<(String, Tier), Why> {
    let (snapshot, request) = (files.snapshot(), launch(number));
    let own = own.map(origin);
    match ways_from(&snapshot, id(number), own.as_ref(), Some(kept)).of(&request, &|_| 0) {
        Answer::By { policy, .. } => {
            let tiered = matcher::matched(&policy, &request);
            let name = tiered.route.map(|route| route.name.to_string());
            Ok((name.unwrap_or_else(|| "default".to_owned()), tiered.tier))
        }
        Answer::Waits(why) => Err(why),
    }
}

fn path(text: &str) -> ProjectPath {
    ProjectPath::new(text).unwrap_or_else(|| panic!("{text} is a path"))
}

fn moved(project: &str, now: Now) -> Result<(String, Tier), Why> {
    Err(Why::Moved {
        project: path(project),
        now,
    })
}

/// The files say of each project which stand above it, nearest first, and say whether they agree.
#[test]
fn a_place_is_the_projects_above_and_the_files_agree_on_one() {
    let mut files = Files::new(true);
    let place = |at: &str, above: &[u8]| Stood {
        path: path(at),
        above: above.iter().map(|number| id(*number)).collect(),
    };
    assert_eq!(stood(&files, CLIENTS), place("clients", &[]));
    assert_eq!(stood(&files, SHOP), place("clients/shop", &[CLIENTS]));
    let lab = place("clients/shop/lab", &[SHOP, CLIENTS]);
    assert_eq!(stood(&files, LAB), lab);
    let said = standings(&files.snapshot());
    assert_eq!(said.keys().len(), 4);
    assert!(!said.contains_key(&id(NEW)), "no file declares it: {STOOD}");

    // Another name is the same place, and what the project is called does not make the files disagree.
    files.worktree(CLAIMS, OF_SHOP, SHOP, "clients/renamed");
    assert_eq!(stood(&files, SHOP).above, [id(CLIENTS)]);
    // A second place, and a parent that nobody declares.
    for (at, places) in [("play/shop", 2), ("nowhere/shop", 1)] {
        files.declare(CLAIMS, SHOP, at);
        let said = standings(&files.snapshot());
        let shop = &said[&id(SHOP)];
        assert_eq!(shop.places.len(), places, "{at}: {STOOD}");
        assert_eq!(shop.agreed(), None, "{at}: {STOOD}");
        assert!(shop.gives(&place("clients/shop", &[CLIENTS])), "{at}");
        assert_eq!(shop.now(), Now::Open, "{at}");
    }
}

/// The only file of a project gives it another place, or none: the launch waits, and the reason says which.
#[test]
fn a_launch_waits_where_no_file_gives_the_project_the_place_that_it_had() {
    let kept = stood(&Files::new(true), SHOP);
    let own = Some(OF_SHOP);
    assert_eq!(
        from(&Files::new(true), SHOP, own, &kept).ok(),
        by("clients", Tier::Fast)
    );
    for (number, at, now) in [
        (SHOP, "shop", Now::At(path("shop"))),
        (SHOP, "play/shop", Now::At(path("play/shop"))),
        (NEW, "clients/shop", Now::Gone),
        (NEW, "new", Now::Gone),
    ] {
        let mut files = Files::new(true);
        files.declare(OF_SHOP, number, at);
        for own in [own, None] {
            let got = from(&files, SHOP, own, &kept);
            assert_eq!(got, moved("clients/shop", now.clone()), "{at}: {STOOD}");
        }
        // A project below it has other projects above it as well.
        let lab = stood(&Files::new(true), LAB);
        assert!(from(&files, LAB, Some(OF_LAB), &lab).is_err(), "{at}");
    }

    // The file is gone, and it does not load: then it is the one to mend.
    let file = format!("{OF_SHOP}/.hive/project.toml");
    let files = Files::new(true);
    files.memory.remove(Path::new(&file));
    assert_eq!(
        from(&files, SHOP, own, &kept),
        moved("clients/shop", Now::Gone)
    );
    assert_eq!(
        from(&files, SHOP, None, &kept),
        moved("clients/shop", Now::Gone)
    );
    files.write(&file, "id = \n");
    let mend = Path::new(OF_SHOP).join(".hive").join("project.toml");
    let file = mend.display().to_string();
    assert_eq!(from(&files, SHOP, own, &kept), Err(Why::Unknown { file }));

    // A parent that no file declares is named, as for any project.
    let mut files = Files::new(true);
    files.declare(OF_SHOP, SHOP, "nowhere/shop");
    let parent = path("nowhere");
    assert_eq!(
        from(&files, SHOP, own, &kept),
        Err(Why::Undeclared { parent })
    );
    // A second worktree at the top does not place it.
    files.worktree(CLAIMS, OF_SHOP, SHOP, "shop");
    assert_eq!(
        from(&files, SHOP, own, &kept),
        moved("clients/shop", Now::Open)
    );
}

/// While the files disagree the kept place alone gives a way: a second file with a wrong parent, or with a
/// router file that does not load beside it, changes nothing.
#[test]
fn a_file_that_gives_another_place_than_the_kept_one_changes_nothing() {
    let kept = stood(&Files::new(true), SHOP);
    for at in ["shop", "play/shop", "nowhere/shop"] {
        for router in ["", "[[rule]\n", &pin("planted", "bulk")] {
            let mut files = Files::new(true);
            files.worktree(CLAIMS, OF_SHOP, SHOP, at);
            files.route(CLAIMS, router);
            for own in [Some(OF_SHOP), Some(CLAIMS), None] {
                let got = from(&files, SHOP, own, &kept);
                assert_eq!(
                    got.ok(),
                    by("clients", Tier::Fast),
                    "{at} {router}: {STOOD}"
                );
            }
        }
    }
}

/// Whatever a session writes into the only project file of its project, or into that of a second worktree
/// besides, the pin above the project holds or the launch waits.
#[test]
fn no_project_file_takes_a_kept_place_from_a_project() {
    let paths = [
        "clients",
        "clients/shop",
        "play/shop",
        "shop",
        "clients/shop/lab",
        "nowhere/shop",
    ];
    let numbers = [SHOP, LAB, NEW, PLAY, CLIENTS];
    let whole = Files::new(true);
    let kept =
        [(SHOP, OF_SHOP), (LAB, OF_LAB)].map(|(asked, own)| (asked, own, stood(&whole, asked)));
    let (mut held, mut waited) = (0, 0);
    for (number, at) in numbers.iter().flat_map(|one| paths.map(|at| (*one, at))) {
        for second in core::iter::once(None).chain(paths.map(Some)) {
            let mut files = Files::new(true);
            files.declare(OF_SHOP, number, at);
            if let Some(second) = second {
                files.worktree(CLAIMS, OF_SHOP, SHOP, second);
            }
            for (asked, own, kept) in &kept {
                for own in [Some(*own), None] {
                    match from(&files, *asked, own, kept) {
                        Ok(got) => {
                            assert_eq!(
                                Some(got),
                                by("clients", Tier::Fast),
                                "{asked} {number} {at} {second:?}: {STOOD}"
                            );
                            held += 1;
                        }
                        Err(_) => waited += 1,
                    }
                }
            }
        }
    }
    assert!(held > 50 && waited > 200, "{held} held, {waited} waited");
}

/// The words name the project, where it stands now and the command by which the person says that it is right.
#[test]
fn the_reason_of_a_moved_project_names_the_command() {
    let project = path("clients/shop");
    for (now, says) in [
        (
            Now::At(path("shop")),
            "has other projects above it than it had, as shop now",
        ),
        (
            Now::Gone,
            "no project file declares the project clients/shop any more",
        ),
        (Now::Open, "do not agree on another"),
    ] {
        let said = Why::Moved {
            project: project.clone(),
            now,
        }
        .to_string();
        assert!(
            said.contains(says) && said.contains("clients/shop"),
            "{said}"
        );
        assert!(said.contains("hive project moves"), "{said}");
    }
}

/// The pins of a project are those of all of its files, a name once, and no rule that is no pin.
#[test]
fn the_pins_of_a_project_are_those_of_its_files() {
    let mut files = Files::new(true);
    // A rule that an earlier one covers does not load, so each is of a kind of its own.
    let of = |kind: &str, rule: String| rule.replace("review", kind);
    let docs = of("docs", rule("docs", false, "max"));
    files.route(OF_SHOP, &(pin("shop", "standard") + &docs));
    files.worktree(CLAIMS, OF_SHOP, SHOP, "clients/shop");
    let docs = of("docs", pin("docs", "deep"));
    files.route(CLAIMS, &(docs + &pin("claims", "deep")));
    let of = |number| -> Vec<(String, Tier)> {
        let pins = pins(&files.snapshot(), id(number)).into_iter();
        pins.map(|pin| (pin.name.as_str().to_owned(), pin.tier))
            .collect()
    };
    assert_eq!(of(CLIENTS), [("clients".to_owned(), Tier::Fast)]);
    let both = [
        ("shop".to_owned(), Tier::Standard),
        ("claims".to_owned(), Tier::Deep),
    ];
    let mut shop = of(SHOP);
    shop.sort_by_key(|(name, _)| name != "shop");
    // Of two files that give a name another rule, the first in the order of the snapshot counts.
    shop.retain(|(name, _)| name != "docs");
    assert_eq!(shop, both);
    assert_eq!(of(LAB), []);
    assert_eq!(of(NEW), []);
}

/// Whoever keeps the places of the projects names the file that does not read, and no project file.
#[test]
fn a_file_of_the_places_that_does_not_read_is_named_as_that() {
    let file = "/home/check\u{202e}outs.json".to_owned();
    let why = Why::Forgotten { file: file.clone() };
    assert_eq!(why.file(), Some(file.as_str()));
    let says =
        "Hive cannot read /home/check\\u{202e}outs.json, which keeps where the projects stood";
    assert_eq!(why.to_string(), says);
}
