//! The safety of the node runner: the nodes it refuses before any command and after the probe, who
//! the steps run as, and the publishing step.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};

use super::{checkout, device, fixtures, world};
use crate::nodes::TEST_TAG;
use crate::nodes::carrier::bounded;
use crate::nodes::carrier::roomler::Roomler;
use crate::nodes::carrier::{Carrier, Device};
use crate::nodes::check::{admit, admit_landscape, device_of};
use crate::nodes::landscape::{Landscape, Node, NodeSystem};
use crate::nodes::probe::{Facts, RunsAs};
use crate::nodes::publish::{
    HostProgram, MACOS_NAMES, MACOS_NAMES_NEEDED, Names, SCUTIL, hold, host_programs,
    this_computer_from, this_computer_of, write,
};
use crate::nodes::remote::{Reach, Step, line};
use crate::nodes::shell::Shell;
use crate::runner::home::Home;
use crate::scrub::check::Finding;
use crate::scrub::findable;

/// A landscape of invented names: a server of Linux and a Mac whose carrier runs as the superuser,
/// a server of Linux that names no user, and a laptop of Windows with its WSL.
const LANDSCAPE: &str = r#"
[carrier]
kind = "roomler"
program = "roomler"
org = "orchard-labs"

[[node]]
name = "quillon-7"
kind = "execution"
tags = ["hive-test", "system:linux", "arch:x86_64", "session:none", "network:open", "managed:no", "use:throwaway"]
user = "tester-q"

[[node]]
name = "quillon-8"
kind = "execution"
tags = ["hive-test", "system:linux", "arch:x86_64", "session:none", "network:open", "managed:no", "use:throwaway"]

[[node]]
name = "mesa-9"
kind = "execution"
tags = ["hive-test", "system:macos", "arch:x86_64", "session:desktop", "network:open", "managed:no", "use:daily"]
user = "tester-q"

[[node]]
name = "lattice-3"
kind = "execution"
tags = ["hive-test", "system:windows", "arch:x86_64", "session:desktop", "network:proxy", "managed:yes", "use:daily"]

[[node]]
name = "lattice-3-wsl"
kind = "execution"
tags = ["hive-test", "system:wsl", "arch:x86_64", "session:none", "network:proxy", "managed:yes", "use:daily"]
through = "lattice-3"
distribution = "Ubuntu"
"#;

/// The user that the landscape names.
const USER: &str = "tester-q";

/// The landscape of the tests.
fn landscape() -> Landscape {
    Landscape::parse(LANDSCAPE).expect("the landscape of the tests reads")
}

/// The node of the landscape of this name.
fn node<'a>(landscape: &'a Landscape, name: &str) -> &'a Node {
    landscape
        .nodes
        .iter()
        .find(|node| node.name == name)
        .expect("a node of the landscape")
}

/// The device of this computer in the carrier's list.
fn home_device() -> Value {
    let mut home = device("home-z", true);
    home["is_self"] = json!(true);
    home["tags"] = json!([]);
    home
}

/// The carrier's list of `devices`, through the fake carrier, with the calls that the fake noted.
fn listed(word: &str, devices: &Value) -> (Vec<Device>, Vec<String>) {
    let (_home, world, carrier) = world(word, devices, &[]);
    let listed = carrier.devices().expect("the carrier lists its nodes");
    let verbs = world
        .journal()
        .expect("the journal reads")
        .into_iter()
        .map(|got| got.verb)
        .collect();
    (listed, verbs)
}

/// What the probe of a node said.
fn facts(output: &str) -> Facts {
    Facts::read(output).expect("the output of a probe reads")
}

/// A reason of a refusal names no node and no user of the landscape.
fn names_nothing(why: &str) {
    let landscape = landscape();
    for node in &landscape.nodes {
        assert!(!why.contains(&node.name), "{why}");
    }
    assert!(!why.contains(USER), "{why}");
}

/// The rules that the findings broke, in their order.
fn rules(findings: &[Finding]) -> Vec<&'static str> {
    findings.iter().map(|finding| finding.rule).collect()
}

/// A node that lacks the tag `hive-test` at the carrier is refused before any command, and so is
/// one whose landscape lacks it; a node of WSL is held to the tag of its node of Windows.
#[test]
fn a_node_without_the_test_tag_at_the_carrier_is_refused() {
    let landscape = landscape();
    let quillon = node(&landscape, "quillon-7");
    let mut untagged = device("quillon-7", true);
    untagged["tags"] = json!(["daily"]);
    let (devices, verbs) = listed("safety-untagged", &json!([untagged, home_device()]));
    let why = admit(quillon, &devices).expect_err("a node without the tag at the carrier");
    assert!(why.contains("the carrier does not tag the node"), "{why}");
    names_nothing(&why);
    assert!(
        verbs.iter().all(|verb| verb == "devices"),
        "a command was sent: {verbs:?}"
    );

    let (devices, _) = listed(
        "safety-tagged",
        &json!([device("quillon-7", true), home_device()]),
    );
    assert_eq!(admit(quillon, &devices), Ok(()));
    let mut bare = quillon.clone();
    bare.tags.all.retain(|tag| tag != TEST_TAG);
    let why = admit(&bare, &devices).expect_err("a node without the tag in the landscape");
    assert!(why.contains("the landscape does not tag"), "{why}");

    let wsl = node(&landscape, "lattice-3-wsl");
    let mut windows = device("lattice-3", true);
    windows["tags"] = json!(null);
    let (devices, _) = listed("safety-wsl", &json!([windows, home_device()]));
    let why = admit(wsl, &devices).expect_err("a node of WSL through an untagged node");
    assert!(
        why.contains("the carrier does not tag its node of Windows"),
        "{why}"
    );
    names_nothing(&why);
    let (devices, _) = listed(
        "safety-wsl-tagged",
        &json!([device("lattice-3", true), home_device()]),
    );
    assert_eq!(admit(wsl, &devices), Ok(()));
}

/// A name that the carrier lists for two devices, by the name of one and another name, the id or
/// the first label of a full name of the other alike, a dot at the end taken from each, is refused,
/// and so is a name that it lists for none and a node that it does not see now. A full name of the
/// node itself with a dot at the end is the node. A node that the landscape gives by its full name
/// is the device that the carrier lists by its first label, and twice where the carrier lists the
/// full name as well; an address is no full name.
#[test]
fn a_name_the_carrier_lists_twice_is_refused() {
    let landscape = landscape();
    let quillon = node(&landscape, "quillon-7");
    let mut second = device("quillon-7", true);
    second["id"] = json!("0000000000000000000000ff");
    let mut called = device("pelican-2", true);
    called["display_name"] = json!("Quillon-7");
    let mut by_id = device("pelican-3", true);
    by_id["id"] = json!("quillon-7");
    let mut full = device("pelican-4", true);
    full["display_name"] = json!("Quillon-7.other.example.");
    for (word, devices, says) in [
        (
            "safety-twice",
            json!([device("quillon-7", true), second, home_device()]),
            "lists 2 devices",
        ),
        (
            "safety-alias",
            json!([device("quillon-7", true), called, home_device()]),
            "lists 2 devices",
        ),
        (
            "safety-id",
            json!([device("quillon-7", true), by_id, home_device()]),
            "lists 2 devices",
        ),
        (
            "safety-full",
            json!([device("quillon-7", true), full, home_device()]),
            "lists 2 devices",
        ),
        (
            "safety-none",
            json!([device("quillon-77", true), home_device()]),
            "lists no device",
        ),
        (
            "safety-offline",
            json!([device("quillon-7", false), home_device()]),
            "does not see the node",
        ),
    ] {
        let (devices, verbs) = listed(word, &devices);
        let why = admit(quillon, &devices).expect_err(says);
        assert!(why.contains(says), "{word}: {why}");
        names_nothing(&why);
        assert!(verbs.iter().all(|verb| verb == "devices"), "{verbs:?}");
    }
    // The refusal says the way out, and the id reaches the one that is meant.
    let mut second = device("quillon-7", true);
    second["id"] = json!("0000000000000000000000ff");
    let (devices, _) = listed(
        "safety-by-id",
        &json!([device("quillon-7", true), second, home_device()]),
    );
    let why = admit(quillon, &devices).expect_err("two devices of one name");
    assert!(
        why.contains("name it by the id of the one that is meant"),
        "{why}"
    );
    let mut meant = quillon.clone();
    meant.name = "0000000000000000000000ff".to_owned();
    assert_eq!(
        device_of(&meant, &devices).map(|device| device.id.as_str()),
        Ok("0000000000000000000000ff")
    );

    let mut address = device("pelican-5", true);
    address["display_name"] = json!("192.0.2.31");
    let (devices, _) = listed(
        "safety-dot",
        &json!([device("quillon-7.", true), address, home_device()]),
    );
    assert_eq!(admit(quillon, &devices), Ok(()));

    let mut fully = quillon.clone();
    fully.name = "quillon-7.home.example".to_owned();
    let (devices, _) = listed(
        "safety-short",
        &json!([device("Quillon-7", true), home_device()]),
    );
    assert_eq!(admit(&fully, &devices), Ok(()));
    let (devices, _) = listed(
        "safety-short-twice",
        &json!([
            device("quillon-7.home.example", true),
            device("quillon-7", true),
            home_device()
        ]),
    );
    let why =
        admit(&fully, &devices).expect_err("the node listed by its full name and its short one");
    assert!(why.contains("lists 2 devices"), "{why}");
    names_nothing(&why);
    let mut addressed = quillon.clone();
    addressed.name = "192.0.2.31".to_owned();
    let (devices, _) = listed(
        "safety-short-address",
        &json!([device("192", true), home_device()]),
    );
    let why = admit(&addressed, &devices).expect_err("an address is no full name");
    assert!(why.contains("lists no device"), "{why}");
}

/// Where no source gives the name of this computer, the publishing step fails, since the name that
/// a text must not hold is not known; each host given is a name whole and by its first label.
#[test]
fn the_name_of_this_computer_not_known_fails_the_publishing_step() {
    for hosts in [Vec::new(), vec![" ".to_owned(), ".".to_owned()]] {
        let failed = this_computer_of(vec!["tester-q".to_owned()], &hosts)
            .expect_err("no name of this computer");
        assert_eq!(failed.kind(), std::io::ErrorKind::NotFound, "{hosts:?}");
        assert!(failed.to_string().contains("not known"), "{failed}");
    }
    let names = this_computer_of(Vec::new(), &["box-q.example.\n".to_owned()]).expect("a name");
    assert_eq!(names, ["box-q.example", "box-q"]);
}

/// A node whose carrier runs as the superuser is refused after its probe where the landscape names
/// no user for it, or names one that the node does not have, or the superuser, or where the node
/// lacks the tool of the drop.
#[test]
fn a_root_node_without_a_user_is_refused_after_the_probe_alone() {
    let landscape = landscape();
    let root = "system=linux\narch=x86_64\nuid=0\nuser_uid=1000\ntools=curl,tar,sha256sum,runuser,\nfree_mb=9000\n";
    let why = Reach::of(node(&landscape, "quillon-8"), &facts(root)).expect_err("no user");
    assert!(why.contains("names no user"), "{why}");
    names_nothing(&why);
    let quillon = node(&landscape, "quillon-7");
    for (output, says) in [
        (
            "system=linux\narch=x86_64\nuid=0\ntools=runuser,\n",
            "not on the node",
        ),
        (
            "system=linux\narch=x86_64\nuid=0\nuser_uid=0\ntools=runuser,\n",
            "is the superuser",
        ),
        (
            "system=linux\narch=x86_64\nuid=0\nuser_uid=1000\ntools=curl,\n",
            "no `runuser`",
        ),
    ] {
        let why = Reach::of(quillon, &facts(output)).expect_err(says);
        assert!(why.contains(says), "{why}");
        names_nothing(&why);
    }
    let mac = "system=darwin\narch=x86_64\nuid=0\nuser_uid=501\ntools=curl,launchctl,\n";
    let why = Reach::of(node(&landscape, "mesa-9"), &facts(mac)).expect_err("no sudo");
    assert!(why.contains("no `sudo`"), "{why}");
    let why = Reach::of(node(&landscape, "mesa-9"), &facts(root)).expect_err("another system");
    assert!(why.contains("another system"), "{why}");

    stand_ins::refused_after_the_probe(node(&landscape, "quillon-8"));
}

/// Where the carrier runs as the superuser, every step after the probe runs as the landscape's
/// user through the drop of the node's system, and the probe never does.
#[test]
fn a_root_node_runs_every_step_through_the_drop() {
    let landscape = landscape();
    let steps = [
        Step::Probe {
            user: Some(USER.to_owned()),
        },
        Step::CleanBefore,
        Step::Fetch {
            url: "https://127.0.0.1:1/r/hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
            proxy: Some("http://proxy.example:3128".to_owned()),
        },
        Step::Sum {
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
        },
        Step::Unpack {
            file: "hive-0.0.9-x86_64-unknown-linux-gnu.tar.gz".to_owned(),
        },
        Step::Selftest {
            checks: vec!["setup".to_owned(), "undo".to_owned()],
            within: Duration::from_secs(250),
        },
        Step::CleanAfter,
    ];
    let linux = facts(
        "system=linux\narch=x86_64\nuid=0\nuser_uid=1000\ntools=curl,tar,sha256sum,runuser,\nfree_mb=9000\n",
    );
    let mac = facts(
        "system=darwin\narch=x86_64\nuid=0\nuser_uid=501\ntools=curl,tar,shasum,launchctl,sudo,\nfree_mb=9000\n",
    );
    for (name, system, facts, reach, start) in [
        (
            "quillon-7",
            NodeSystem::Linux,
            &linux,
            Reach::RunUser {
                user: USER.to_owned(),
            },
            "runuser -u 'tester-q' -- /bin/sh -c 'cd; unset XDG_CACHE_HOME XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME; d=/run/user/$(id -u); ",
        ),
        (
            "mesa-9",
            NodeSystem::MacOs,
            &mac,
            Reach::AsUser {
                user: USER.to_owned(),
                uid: 501,
            },
            "launchctl asuser 501 sudo -u 'tester-q' -H /bin/sh -c 'cd; IFS=; set -f; ",
        ),
    ] {
        assert_eq!(Reach::of(node(&landscape, name), facts), Ok(reach.clone()));
        assert_eq!(reach.shell(), Shell::Sh);
        for step in &steps {
            let made = line(step, system, &reach, "r7").expect("a line");
            assert!(!made.contains('"'), "{made}");
            if matches!(step, Step::Probe { .. }) {
                assert_eq!(
                    made,
                    line(step, system, &Reach::first(node(&landscape, name)), "r7")
                        .expect("the probe"),
                    "the probe goes through no drop"
                );
                assert!(!made.starts_with("runuser") && !made.starts_with("launchctl"));
            } else {
                assert!(made.starts_with(start), "{}: {made}", step.name());
            }
        }
    }
    stand_ins::every_step_through_the_drop(&landscape);
}

/// A node of Windows whose carrier runs as the system account is refused after its probe, and so is
/// a node of WSL whose distribution runs as the superuser, and a node whose probe says another
/// system or architecture than its tags.
#[test]
fn a_system_account_node_gets_nothing_but_the_probe() {
    let landscape = landscape();
    let windows = node(&landscape, "lattice-3");
    let said = |identity: &str| {
        facts(&format!(
            "system=windows\narch=AMD64\nwindows_identity={identity}\nlanguage_mode=FullLanguage\ntools=tar,curl\nfree_mb=9000\n"
        ))
    };
    let why = Reach::of(windows, &said("system")).expect_err("the system account");
    assert!(why.contains("the signed-in user"), "{why}");
    names_nothing(&why);
    assert_eq!(said("system").runs_as, RunsAs::System);
    for identity in ["user", "elevated"] {
        assert_eq!(
            Reach::of(windows, &said(identity)),
            Ok(Reach::Direct(Shell::PowerShell))
        );
    }

    let wsl = node(&landscape, "lattice-3-wsl");
    let why = Reach::of(wsl, &facts("system=linux\narch=x86_64\nuid=0\ntools=\n"))
        .expect_err("a distribution of the superuser");
    assert!(why.contains("default user"), "{why}");
    assert_eq!(
        Reach::of(wsl, &facts("system=linux\narch=x86_64\nuid=1000\ntools=\n")),
        Ok(Reach::Wsl {
            distribution: "Ubuntu".to_owned()
        })
    );
    for (node_name, output, says) in [
        (
            "lattice-3",
            "system=linux\narch=x86_64\nuid=1000\n",
            "another system",
        ),
        (
            "quillon-7",
            "system=linux\narch=aarch64\nuid=1000\n",
            "another architecture",
        ),
        (
            "quillon-7",
            "system=linux\narch=riscv64\nuid=1000\n",
            "another architecture",
        ),
    ] {
        let why = Reach::of(node(&landscape, node_name), &facts(output)).expect_err(says);
        assert!(why.contains(says), "{why}");
        names_nothing(&why);
    }
}

/// A landscape whose organisation's list does not hold this computer is refused as a whole.
#[test]
fn a_landscape_whose_org_does_not_list_this_node_is_refused() {
    let (devices, _) = listed(
        "safety-org-other",
        &json!([device("quillon-7", true), device("mesa-9", true)]),
    );
    let why = admit_landscape(&devices).expect_err("no device of this computer");
    assert!(why.contains("does not hold this computer"), "{why}");
    names_nothing(&why);
    assert!(admit_landscape(&[]).is_err());
    let (devices, _) = listed(
        "safety-org-own",
        &json!([device("quillon-7", true), home_device()]),
    );
    assert_eq!(admit_landscape(&devices), Ok(()));
    let page = fs::read_to_string(fixtures().join("devices.json")).expect("the fixture reads");
    let (devices, _) = Roomler::read_devices(&page).expect("the fixture is a page");
    assert_eq!(admit_landscape(&devices), Ok(()));
}

/// A row of the table that a run publishes, which names its node by the tags alone.
const ROW: &str = "| linux x86_64 no-session open unmanaged throwaway | passed |\n";

/// The text holds `name` in a row of the table, and its findings.
fn with_name(name: &str, names: &Names) -> Vec<&'static str> {
    rules(&hold(
        Path::new("table.md"),
        &format!("{ROW}| {name} | passed |\n"),
        names,
    ))
}

/// A table that holds a name of a node, a user or the organisation of the landscape fails the
/// publishing step, which then writes nothing, and a table that names its nodes by their tags
/// alone passes.
#[test]
fn a_table_with_a_name_of_the_landscape_fails_the_publishing_step() {
    let landscape = landscape();
    let names = Names::of(&landscape, &[], &checkout()).expect("the names");
    assert!(hold(Path::new("table.md"), ROW, &names).is_empty());
    for name in [
        "quillon-7",
        "Quillon-7",
        "lattice-3-wsl",
        "tester-q",
        "orchard-labs",
    ] {
        assert!(findable(name), "{name} is a name that the check looks for");
        assert_eq!(with_name(name, &names), ["own"], "{name}");
    }

    let home = Home::new("publish-landscape").expect("a home");
    let to = home.folder().join("table.md");
    let findings =
        write(&to, &format!("{ROW}| quillon-8 | failed |\n"), &names).expect("the step runs");
    assert_eq!(rules(&findings), ["own"]);
    assert_eq!(findings[0].line, 2);
    assert_eq!(
        findings[0].file,
        Path::new("table.md"),
        "a finding names the file alone"
    );
    assert!(!to.exists(), "a table with a finding is written");
    let findings = write(&to, ROW, &names).expect("the step runs");
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(fs::read_to_string(&to).expect("the table"), ROW);
}

/// A table that holds a name, a display name, an id or a name of the overlay of any device that the
/// carrier listed fails the publishing step, of a device that is no test node as well.
#[test]
fn a_table_with_a_name_of_the_carrier_list_fails_the_publishing_step() {
    let page = fs::read_to_string(fixtures().join("devices.json")).expect("the fixture reads");
    let (devices, _) = Roomler::read_devices(&page).expect("the fixture is a page");
    let names = Names::of(&landscape(), &devices, &checkout()).expect("the names");
    assert!(hold(Path::new("table.md"), ROW, &names).is_empty());
    let mut held = 0;
    for device in &devices {
        let mut each = vec![device.id.clone(), device.name.clone()];
        each.extend(device.aliases.iter().cloned());
        for name in each.iter().filter(|name| findable(name)) {
            assert_eq!(with_name(name, &names), ["own"], "{name}");
            held += 1;
        }
    }
    for name in [
        "6a0b1c2d3e4f5a6b7c8d9e2b",
        "printer-h",
        "Laptop A",
        "laptop-a.mesh.example",
        "0a1b2c3d4e5f",
    ] {
        assert!(findable(name), "{name} is a name that the check looks for");
        assert_eq!(with_name(name, &names), ["own"], "{name}");
    }
    assert!(held >= 8, "the list gave {held} names");
}

/// The name of this computer, as the system says it, found here apart from the publishing step.
fn this_computer() -> Option<String> {
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        return Some(name);
    }
    if let Ok(name) = fs::read_to_string("/proc/sys/kernel/hostname") {
        return Some(name.trim().to_owned());
    }
    let printed = bounded::run(
        "hostname",
        Command::new("hostname"),
        None,
        Duration::from_secs(30),
        4096,
    )
    .ok()?;
    let name = String::from_utf8_lossy(&printed.output).trim().to_owned();
    (printed.code == Some(0) && !name.is_empty()).then_some(name)
}

/// The names that macOS keeps for this computer apart from the one that `gethostname` gives, as
/// `scutil --get` prints them here apart from the publishing step: none on another system.
fn names_of_macos() -> Vec<String> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    MACOS_NAMES
        .iter()
        .filter_map(|name| {
            let mut scutil = Command::new(SCUTIL);
            scutil.args(["--get", name]);
            let printed = bounded::run(SCUTIL, scutil, None, Duration::from_secs(30), 4096).ok()?;
            let name = String::from_utf8_lossy(&printed.output).trim().to_owned();
            (printed.code == Some(0) && !name.is_empty()).then_some(name)
        })
        .collect()
}

/// Whether the publishing step refuses a table with `name` as a name of this computer: by the rule
/// of the person's own names. Another rule may find it as well, as the rule of addresses finds a
/// name of the network of macOS, which ends in `.local`.
fn refused_as_own(name: &str, names: &Names) -> bool {
    with_name(name, names).contains(&"own")
}

/// A table that holds a name of this computer fails the publishing step, on a runner of CI as
/// well, where the check of the fixtures looks for no name of the machine: the name that the
/// system gives, its first label, and on macOS each name that `scutil` keeps.
#[test]
fn a_table_with_a_name_of_this_computer_fails_the_publishing_step() {
    let names = Names::of(&landscape(), &[], &checkout()).expect("the names");
    // As a runner of CI finds them, where the check of the fixtures knows no name of the machine.
    let without_own = Names::with_own(&landscape(), &[], Vec::new()).expect("the names");
    let host = this_computer().expect("this computer says its name");
    let host = host.trim_end_matches('.').to_owned();
    let first = host.split('.').next().unwrap_or(&host).to_owned();
    assert!(
        findable(&first),
        "the name of this computer is one that the check does not look for"
    );
    let macos = names_of_macos();
    if cfg!(target_os = "macos") {
        assert!(
            !macos.is_empty(),
            "scutil gives no name of this computer on macOS"
        );
    }
    // The domains of the user that Windows keeps: the first is the name of the node where the node
    // is in no domain.
    let domains = ["USERDOMAIN", "USERDOMAIN_ROAMINGPROFILE", "USERDNSDOMAIN"]
        .into_iter()
        .filter_map(|variable| std::env::var(variable).ok())
        .filter(|domain| findable(domain));
    for name in [host, first].into_iter().chain(macos).chain(domains) {
        // The assertions name no name, so that the output of a failure holds none.
        assert!(
            refused_as_own(&name, &names),
            "a table with a name of this computer passed"
        );
        assert!(
            refused_as_own(&name, &without_own),
            "a table with a name of this computer passed where the person has no own names"
        );
        assert!(
            refused_as_own(&name.to_uppercase(), &names),
            "a table with a name of this computer in capitals passed"
        );
    }
}

/// Each name that macOS gives a computer fails the publishing step, from the sources that the step
/// reads on macOS: the `ComputerName`, with its spaces and its curved apostrophe, the
/// `LocalHostName`, also with `.local` after it as `gethostname` gives it, and a `HostName` that
/// is set, whole and by its first label.
#[test]
fn every_name_that_macos_gives_this_computer_fails_the_publishing_step() {
    let programs = host_programs();
    assert_eq!(
        programs[0],
        HostProgram {
            program: "hostname",
            words: Vec::new(),
            needed: false
        }
    );
    let asked: Vec<(&str, bool)> = programs
        .iter()
        .filter(|asked| asked.program.ends_with("scutil"))
        .map(|asked| {
            assert_eq!(asked.program, SCUTIL, "scutil is called by its full path");
            assert_eq!(asked.words[0], "--get");
            (asked.words[1], asked.needed)
        })
        .collect();
    if cfg!(target_os = "macos") {
        let wanted: Vec<(&str, bool)> = MACOS_NAMES
            .iter()
            .map(|name| (*name, MACOS_NAMES_NEEDED.contains(name)))
            .collect();
        assert_eq!(
            asked, wanted,
            "scutil is asked each name of macOS, and the ComputerName and LocalHostName are needed"
        );
    } else {
        assert!(asked.is_empty(), "{asked:?}");
    }
    let computer = "Orrel\u{2019}s MacBook Pro";
    let local = "Orrels-MacBook-Pro";
    let host = "orrel-mbp.vantor.example";
    let sources = [
        computer.to_owned(),
        local.to_owned(),
        host.to_owned(),
        format!("{local}.local"),
    ];
    let names = Names(this_computer_of(Vec::new(), &sources).expect("the names"));
    for name in [
        computer,
        local,
        &format!("{local}.local"),
        host,
        "orrel-mbp",
    ] {
        assert!(findable(name), "{name}");
        assert!(refused_as_own(name, &names), "{name}");
        assert!(refused_as_own(&name.to_uppercase(), &names), "{name}");
    }
    assert_eq!(
        with_name(&format!("{local}.local"), &names),
        ["address", "own"],
        "a name of the network of macOS is an address as well"
    );
}

/// The publishing step asks each program of [`host_programs`] in turn, on every system, and each
/// name that one prints is a name of this computer.
#[test]
fn the_publishing_step_asks_each_program_that_names_this_computer() {
    let programs = host_programs();
    let mut asked: Vec<HostProgram> = Vec::new();
    let names = this_computer_from(
        &programs,
        |_| None,
        |program| {
            asked.push(program.clone());
            Ok(Some(format!("named-by-{}", asked.len())))
        },
    )
    .expect("the names");
    assert_eq!(asked, programs, "each program is asked once, in turn");
    for at in 1..=programs.len() {
        assert!(
            names.contains(&format!("named-by-{at}")),
            "the name that program {at} printed is a name of this computer"
        );
    }
}

/// Each variable that names this computer or its user is read, on every system: `USERDOMAIN` too,
/// which names an organisation on a node of a domain, and the name of the node on any other.
#[test]
fn the_publishing_step_reads_each_variable_that_names_this_computer_or_its_user() {
    let names = this_computer_from(&[], |name| Some(format!("value-of-{name}")), |_| Ok(None))
        .expect("the names");
    for variable in [
        "USER",
        "USERNAME",
        "LOGNAME",
        "USERDOMAIN",
        "USERDOMAIN_ROAMINGPROFILE",
        "USERDNSDOMAIN",
        "COMPUTERNAME",
        "HOSTNAME",
    ] {
        assert!(
            names.contains(&format!("value-of-{variable}")),
            "{variable} is not read"
        );
    }
    // The DNS domain counts whole and by each label that is not common, in any case.
    let names = this_computer_from(
        &[],
        |name| match name {
            "USERDNSDOMAIN" => Some("CORP.Dept.ZORBCORP.example.".to_owned()),
            "COMPUTERNAME" => Some("QUUXPC".to_owned()),
            _ => None,
        },
        |_| Ok(None),
    )
    .expect("the names");
    for name in ["CORP.Dept.ZORBCORP.example", "Dept", "ZORBCORP"] {
        assert!(names.contains(&name.to_owned()), "{name} is not a name");
    }
    for common in ["CORP", "example"] {
        assert!(!names.contains(&common.to_owned()), "{common} is a name");
    }
}

/// A program that is needed and is missing, fails, or prints nothing fails the publishing step
/// closed, as `scutil` without a `ComputerName` does on macOS; one that is not needed is passed
/// over, and an error of the program fails the step whether it is needed or not.
#[test]
fn a_needed_program_that_names_nothing_fails_the_publishing_step() {
    let program = |needed| HostProgram {
        program: "namer-q",
        words: vec!["--get", "Name"],
        needed,
    };
    let given = || HostProgram {
        program: "hostname",
        words: Vec::new(),
        needed: false,
    };
    for printed in [None, Some(String::new()), Some(" \n".to_owned())] {
        let failed = this_computer_from(
            &[given(), program(true)],
            |_| None,
            |asked| {
                Ok(if asked.program == "hostname" {
                    Some("box-q".to_owned())
                } else {
                    printed.clone()
                })
            },
        )
        .expect_err("a needed program that names nothing fails the step");
        assert_eq!(failed.kind(), std::io::ErrorKind::NotFound, "{printed:?}");
        assert!(
            failed.to_string().contains("namer-q --get Name"),
            "the failure names the program: {failed}"
        );
        let names = this_computer_from(
            &[given(), program(false)],
            |_| None,
            |asked| {
                Ok(if asked.program == "hostname" {
                    Some("box-q".to_owned())
                } else {
                    printed.clone()
                })
            },
        )
        .expect("a program that is not needed is passed over");
        assert!(names.contains(&"box-q".to_owned()));
    }
    for needed in [true, false] {
        let failed = this_computer_from(
            &[program(needed)],
            |_| None,
            |_| Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "late")),
        )
        .expect_err("an error of the program fails the step");
        assert_eq!(failed.kind(), std::io::ErrorKind::TimedOut);
    }
}

/// A table that holds an address of the overlay fails the publishing step: one that the carrier
/// listed as a name of it, also of the range that the docs use, and any other address by its own
/// rule.
#[test]
fn a_table_with_an_overlay_address_fails_the_publishing_step() {
    let page = fs::read_to_string(fixtures().join("devices.json")).expect("the fixture reads");
    let (devices, _) = Roomler::read_devices(&page).expect("the fixture is a page");
    let none = Names::default();
    assert!(
        hold(
            Path::new("table.md"),
            &format!("{ROW}| 192.0.2.11 | passed |\n"),
            &none
        )
        .is_empty(),
        "an address of the docs passes the rule of addresses"
    );
    let names = Names::of(&landscape(), &devices, &checkout()).expect("the names");
    for listed in ["192.0.2.11", "192.0.2.12"] {
        assert_eq!(with_name(listed, &names), ["own"], "{listed}");
    }
    for other in ["100.88.0.7", "fd7a:115c:a1e0::7"] {
        assert_eq!(
            rules(&hold(
                Path::new("table.md"),
                &format!("| {other} | passed |\n"),
                &none
            )),
            ["address"],
            "{other}"
        );
    }
}

/// The steps run for real through stand-ins of the programs of a node whose carrier runs as the
/// superuser, on Linux and macOS, where `sh` is the shell of the nodes: a folder first on the path
/// of programs holds `uname`, which says the system, `id`, which says the superuser and the
/// landscape's user, and `runuser`, `launchctl` and `sudo`, which note the user they drop to and
/// run the rest of their words as they are. On Windows `sh` is a shell of Git, which no node
/// runs, and whose start puts its own programs first on the path; the lines are held there by
/// their words alone.
mod stand_ins {
    use super::Node;
    use crate::nodes::landscape::Landscape;

    #[cfg(unix)]
    use {
        super::{Reach, Step, USER, device, facts, home_device, json, line, world},
        crate::nodes::carrier::{Carrier, Target},
        crate::nodes::landscape::NodeSystem,
        crate::nodes::remote::{PROBE_LIMIT, SHORT_LIMIT, carrier_name},
        crate::nodes::shell::Shell,
        crate::runner::home::Home,
        std::ffi::OsString,
        std::fs,
        std::os::unix::fs::PermissionsExt,
        std::path::{Path, PathBuf},
        std::time::Duration,
    };

    /// The stand-ins, each a script of `sh`.
    #[cfg(unix)]
    const PROGRAMS: &[(&str, &str)] = &[
        (
            "uname",
            "case \"$1\" in -s) echo \"$HIVE_TEST_SYSTEM\" ;; -m) echo x86_64 ;; *) exit 1 ;; esac",
        ),
        (
            "id",
            "case \"$*\" in '-u') echo 0 ;; '-u -- tester-q') echo 1000 ;; *) exit 1 ;; esac",
        ),
        (
            "runuser",
            "[ \"$1\" = -u ] && [ \"$3\" = -- ] || exit 90; printf 'runuser %s\\n' \"$2\" >> \"$HIVE_TEST_DROPS\"; shift 3; exec \"$@\"",
        ),
        (
            "launchctl",
            "[ \"$1\" = asuser ] || exit 90; printf 'asuser %s\\n' \"$2\" >> \"$HIVE_TEST_DROPS\"; shift 2; exec \"$@\"",
        ),
        (
            "sudo",
            "[ \"$1\" = -u ] && [ \"$3\" = -H ] || exit 90; printf 'sudo %s\\n' \"$2\" >> \"$HIVE_TEST_DROPS\"; shift 3; exec \"$@\"",
        ),
    ];

    /// A node of `system` whose carrier runs as the superuser, in a world of the fake carrier: the
    /// carrier, the world, the home of the user, the home of the test and the file of the drops.
    #[cfg(unix)]
    struct Superuser {
        carrier: crate::nodes::carrier::roomler::Roomler,
        world: crate::nodes::carrier::fake::World,
        user_home: PathBuf,
        drops: PathBuf,
        _homes: (Home, Home),
    }

    #[cfg(unix)]
    impl Superuser {
        fn new(word: &str, node: &str, system: NodeSystem) -> Self {
            let home = Home::new(word).expect("a home");
            let bin = home.folder().join("bin");
            fs::create_dir_all(&bin).expect("the folder of the stand-ins");
            for (name, body) in PROGRAMS {
                let path = bin.join(name);
                fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("a stand-in");
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                    .expect("a stand-in runs");
            }
            let user_home = home.folder().join("home of the user");
            let root_cache = home.folder().join("cache of the superuser");
            fs::create_dir_all(&user_home).expect("the home of the user");
            let drops = home.folder().join("drops.txt");
            let mut path = vec![bin];
            path.extend(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            ));
            let set =
                |name: &str, value: &Path| (OsString::from(name), value.as_os_str().to_owned());
            let (world_home, world, mut carrier) = world(
                &format!("{word}-world"),
                &json!([device(node, true), home_device()]),
                &[],
            );
            carrier.vars.extend([
                (
                    OsString::from("PATH"),
                    std::env::join_paths(path).expect("the path of programs"),
                ),
                set("HOME", &user_home),
                set("XDG_CACHE_HOME", &root_cache),
                set("HIVE_TEST_DROPS", &drops),
                (
                    OsString::from("HIVE_TEST_SYSTEM"),
                    OsString::from(match system {
                        NodeSystem::MacOs => "Darwin",
                        _ => "Linux",
                    }),
                ),
            ]);
            Superuser {
                carrier,
                world,
                user_home,
                drops,
                _homes: (home, world_home),
            }
        }

        /// Runs `made` on the node, and gives its code and its output.
        fn run(&self, node: &Node, made: &str, limit: Duration) -> (i32, String) {
            let ran = self
                .carrier
                .run(
                    &Target {
                        name: carrier_name(node),
                        shell: Shell::Sh,
                    },
                    made,
                    limit,
                )
                .unwrap_or_else(|failure| panic!("the carrier failed: {failure:?}"));
            (ran.code, ran.output + &ran.errors)
        }

        /// The probe of `node` as the runner sends it, and what it said.
        fn probe(&self, node: &Node) -> crate::nodes::probe::Facts {
            let step = Step::Probe {
                user: node.user.clone(),
            };
            let made = line(&step, node.tags.system, &Reach::first(node), "r7").expect("a line");
            let (code, output) = self.run(node, &made, PROBE_LIMIT);
            assert_eq!(code, 0, "{output}");
            facts(&output)
        }

        /// The drops noted.
        fn drops(&self) -> Vec<String> {
            fs::read_to_string(&self.drops)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }

        /// The commands that the fake carrier was given.
        fn commands(&self) -> usize {
            self.world
                .journal()
                .expect("the journal reads")
                .iter()
                .filter(|got| got.verb == "exec")
                .count()
        }
    }

    /// The probe of a node of Linux whose carrier runs as the superuser says so, and the node is
    /// refused after it where the landscape names no user: the probe is the one command it got.
    #[cfg(unix)]
    pub(super) fn refused_after_the_probe(node: &Node) {
        let superuser = Superuser::new("safety-root-alone", &node.name, NodeSystem::Linux);
        let facts = superuser.probe(node);
        assert_eq!(facts.runs_as, crate::nodes::probe::RunsAs::Root);
        let why = Reach::of(node, &facts).expect_err("a superuser and no user");
        assert!(why.contains("names no user"), "{why}");
        assert_eq!(superuser.commands(), 1);
        assert!(superuser.drops().is_empty());
    }

    /// See the module doc: on Windows the lines are held by their words alone.
    #[cfg(not(unix))]
    pub(super) fn refused_after_the_probe(node: &Node) {
        let _ = node;
    }

    /// Every step after the probe of a node of Linux and of macOS whose carrier runs as the
    /// superuser runs through the drop, in the home and with the paths of the user: the clean
    /// before removes a stage that an earlier run left there and leaves one under the cache of the
    /// superuser, the selftest of the stage runs, and the clean after removes its stage.
    #[cfg(unix)]
    pub(super) fn every_step_through_the_drop(landscape: &Landscape) {
        for (name, system, root, drop) in [
            (
                "quillon-7",
                NodeSystem::Linux,
                ".cache/hive-selftest",
                vec![format!("runuser {USER}")],
            ),
            (
                "mesa-9",
                NodeSystem::MacOs,
                "Library/Caches/hive-selftest",
                vec!["asuser 1000".to_owned(), format!("sudo {USER}")],
            ),
        ] {
            let node = landscape
                .nodes
                .iter()
                .find(|node| node.name == name)
                .expect("a node of the landscape");
            let superuser = Superuser::new(&format!("safety-drop-{name}"), name, system);
            let facts = superuser.probe(node);
            let reach = Reach::of(node, &facts).expect("a node of the superuser with its user");
            assert!(reach.drops(), "{reach:?}");
            assert!(
                superuser.drops().is_empty(),
                "the probe went through the drop"
            );

            let root = superuser.user_home.join(root);
            fs::create_dir_all(root.join("stage-r5")).expect("an earlier stage");
            let root_stage = superuser
                .user_home
                .parent()
                .expect("the home of the test")
                .join("cache of the superuser/hive-selftest/stage-r5");
            fs::create_dir_all(&root_stage).expect("a stage of the superuser");
            let mut lines = 0;
            let step = |step: Step, limit: Duration| {
                let made = line(&step, system, &reach, "r7").expect("a line");
                superuser.run(node, &made, limit)
            };
            let (code, output) = step(Step::CleanBefore, SHORT_LIMIT);
            lines += 1;
            assert_eq!(code, 0, "{output}");
            assert!(
                !root.join("stage-r5").exists(),
                "the clean before ran elsewhere"
            );
            assert!(root_stage.exists(), "the clean before ran as the superuser");

            fs::create_dir_all(root.join("stage-r7")).expect("the stage");
            let hive = root.join("stage-r7/hive");
            fs::write(
                &hive,
                "#!/bin/sh\nprintf 'asked: %s\\n' \"$*\"; printf 'cache: %s\\n' \"${XDG_CACHE_HOME-none}\"; pwd -P\n",
            )
            .expect("a stand-in of the selftest");
            fs::set_permissions(&hive, fs::Permissions::from_mode(0o755)).expect("it runs");
            let (code, output) = step(
                Step::Selftest {
                    checks: vec!["setup".to_owned(), "undo".to_owned()],
                    within: Duration::from_secs(250),
                },
                SHORT_LIMIT,
            );
            lines += 1;
            assert_eq!(code, 0, "{output}");
            assert!(
                output.contains("asked: selftest --json --within 250 --checks setup,undo"),
                "{output}"
            );
            if system == NodeSystem::Linux {
                assert!(output.contains("cache: none"), "{output}");
            }
            let user_home = fs::canonicalize(&superuser.user_home).expect("the home");
            assert!(
                output.contains(&*user_home.to_string_lossy()),
                "the steps run in the home of the user: {output}"
            );

            let (code, output) = step(Step::CleanAfter, SHORT_LIMIT);
            lines += 1;
            assert_eq!(code, 0, "{output}");
            assert!(
                !root.join("stage-r7").exists(),
                "the clean after left the stage"
            );
            assert!(!root.exists(), "the clean after left the empty root");
            assert!(root_stage.exists(), "the clean after ran as the superuser");

            let wanted: Vec<String> = (0..lines).flat_map(|_| drop.clone()).collect();
            assert_eq!(superuser.drops(), wanted, "{name}");
            assert_eq!(superuser.commands(), 1 + lines);
        }
    }

    /// See the module doc: on Windows the lines are held by their words alone.
    #[cfg(not(unix))]
    pub(super) fn every_step_through_the_drop(landscape: &Landscape) {
        let _ = landscape;
    }
}
