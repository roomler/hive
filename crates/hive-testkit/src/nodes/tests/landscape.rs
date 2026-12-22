//! The test landscape: the example of the repository reads, and the tags of a node are read
//! strictly.

use std::path::Path;

use super::checkout;
use crate::nodes::TEST_TAG;
use crate::nodes::landscape::{
    Arch, KEYS, LIMIT_MOST_S, Landscape, Network, NodeSystem, NotRead, Tags, Through,
};
use crate::scrub::check::{check, own_names};

/// The path of the example below the root of the checkout.
const EXAMPLE: &str = "docs/testing/landscape.example.toml";

/// The tags of a node of Linux that lacks nothing.
fn full() -> Vec<String> {
    [
        TEST_TAG,
        "system:linux",
        "arch:x86_64",
        "session:none",
        "network:open",
        "managed:no",
        "use:daily",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// A landscape of one node with these tags, and these lines after them.
fn one_node(tags: &[String], more: &str) -> String {
    let tags: Vec<String> = tags.iter().map(|tag| format!("{tag:?}")).collect();
    format!(
        "[carrier]\nkind = \"roomler\"\nprogram = \"roomler\"\n\n[[node]]\nname = \"box-e\"\nkind = \"execution\"\ntags = [{}]\n{more}",
        tags.join(", ")
    )
}

/// The reason why a landscape of one node does not read, which must be of that node.
fn refused(text: &str) -> String {
    match Landscape::parse(text) {
        Err(NotRead::Node { name, why }) => {
            assert_eq!(name, "box-e", "the refusal names its node");
            why
        }
        other => panic!("the landscape was not refused for its node: {other:?}"),
    }
}

/// The example of the repository reads, holds the nodes that its comments describe, and holds no
/// real name, path, address or key: the check of the fixtures finds nothing in it.
#[test]
fn the_example_landscape_reads() {
    let root = checkout();
    let bytes =
        std::fs::read(root.join(EXAMPLE)).expect("the example landscape is in the repository");
    let text = String::from_utf8(bytes.clone()).expect("the example is text");
    let landscape = Landscape::parse(&text).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(landscape.carrier.kind, "roomler");
    assert_eq!(landscape.carrier.limit_s, LIMIT_MOST_S);
    let names: Vec<&str> = landscape
        .nodes
        .iter()
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "laptop-a",
            "laptop-a-wsl",
            "desk-b",
            "server-c",
            "throwaway-d"
        ]
    );
    let wsl = landscape.node("laptop-a-wsl").expect("the node of WSL");
    assert_eq!(wsl.tags.system, NodeSystem::Wsl);
    assert_eq!(
        wsl.through,
        Some(Through {
            node: "laptop-a".to_owned(),
            distribution: "Ubuntu".to_owned()
        })
    );
    let laptop = landscape.node("laptop-a").expect("the laptop");
    assert!(laptop.tags.managed && laptop.tags.desktop);
    assert_eq!(laptop.tags.network, Network::Proxy);
    assert_eq!(laptop.user, None);
    let server = landscape.node("server-c").expect("the server");
    assert_eq!(
        (server.tags.system, server.tags.arch, server.tags.desktop),
        (NodeSystem::Linux, Arch::Aarch64, false)
    );
    assert_eq!(server.user.as_deref(), Some("tester"));
    assert!(
        landscape
            .node("throwaway-d")
            .is_some_and(|node| node.tags.throwaway)
    );
    let own = own_names(&root).expect("the names of this machine");
    let findings = check(Path::new(EXAMPLE), &bytes, None, &own);
    assert!(
        findings.is_empty(),
        "the check of the fixtures finds in the example: {findings:?}"
    );
}

/// A node without the tag `hive-test` is refused, and with it the whole file: the runner sends
/// nothing to a node that the person did not mark as a test node.
#[test]
fn a_node_without_the_test_tag_is_refused() {
    let without: Vec<String> = full().into_iter().filter(|tag| tag != TEST_TAG).collect();
    let why = refused(&one_node(&without, ""));
    assert!(why.contains(TEST_TAG), "{why}");
    for near in ["hive-tests", "Hive-Test", "hive-test:yes", " hive-test"] {
        let mut tags = without.clone();
        tags.push(near.to_owned());
        let why = refused(&one_node(&tags, ""));
        assert!(why.contains(TEST_TAG), "{near}: {why}");
    }
    assert!(Landscape::parse(&one_node(&full(), "")).is_ok());
}

/// A tag of a key that the runner reads, with a value that it does not know, is refused, and not
/// taken for a free label: a typing error would drop the node out of its cell unseen.
#[test]
fn a_tag_of_a_known_key_with_another_value_is_refused() {
    for (key, wrong) in [
        ("system", "solaris"),
        ("system", "Windows"),
        ("system", "darwin"),
        ("arch", "arm64"),
        ("arch", "amd64"),
        ("session", "yes"),
        ("network", "corporate"),
        ("managed", "true"),
        ("use", "throw-away"),
        ("use", ""),
    ] {
        let tags: Vec<String> = full()
            .into_iter()
            .map(|tag| {
                if tag.starts_with(&format!("{key}:")) {
                    format!("{key}:{wrong}")
                } else {
                    tag
                }
            })
            .collect();
        let why = refused(&one_node(&tags, ""));
        assert!(
            why.contains(&format!("`{key}:{wrong}`")) && why.contains("does not know"),
            "{key}:{wrong}: {why}"
        );
    }
}

/// A node needs one tag of each key: one that lacks a key is refused and names it, and so is one
/// with two tags of a key.
#[test]
fn a_node_lacking_a_key_of_the_tags_is_refused() {
    for (key, _) in KEYS {
        let tags: Vec<String> = full()
            .into_iter()
            .filter(|tag| !tag.starts_with(&format!("{key}:")))
            .collect();
        let why = refused(&one_node(&tags, ""));
        assert!(why.contains(&format!("`{key}:`")), "{key}: {why}");
    }
    let mut two = full();
    two.push("network:vpn".to_owned());
    let why = refused(&one_node(&two, ""));
    assert!(why.contains("two tags of the key `network:`"), "{why}");
    let mut labelled = full();
    labelled.extend(["rack:3".to_owned(), "spare".to_owned()]);
    let landscape = Landscape::parse(&one_node(&labelled, "")).expect("free labels are kept");
    assert_eq!(
        landscape.nodes[0].tags.all, labelled,
        "every tag is kept as written"
    );
}

/// Every value of every key reads, to the type that names it: no value of the table falls to a
/// tag that the runner cannot hold.
#[test]
fn each_value_of_the_tag_table_reads() {
    let mut read = 0;
    for system in NodeSystem::ALL {
        for arch in Arch::ALL {
            for network in Network::ALL {
                for (desktop, managed, throwaway) in [
                    (true, true, true),
                    (false, false, false),
                    (true, false, true),
                    (false, true, false),
                ] {
                    let tags: Vec<String> = [
                        TEST_TAG.to_owned(),
                        format!("system:{}", system.name()),
                        format!("arch:{}", arch.name()),
                        format!("session:{}", if desktop { "desktop" } else { "none" }),
                        format!("network:{}", network.name()),
                        format!("managed:{}", if managed { "yes" } else { "no" }),
                        format!("use:{}", if throwaway { "throwaway" } else { "daily" }),
                    ]
                    .to_vec();
                    let got = Tags::read(&tags).unwrap_or_else(|why| panic!("{tags:?}: {why}"));
                    assert_eq!(
                        (
                            got.system,
                            got.arch,
                            got.network,
                            got.desktop,
                            got.managed,
                            got.throwaway
                        ),
                        (system, arch, network, desktop, managed, throwaway)
                    );
                    read += 1;
                }
            }
        }
    }
    let values: usize = KEYS
        .iter()
        .filter(|(key, _)| ["system", "arch", "network"].contains(key))
        .map(|(_, values)| values.len())
        .product();
    assert_eq!(
        read,
        values * 4,
        "each system, architecture and network was read"
    );
}

/// A node of WSL names a node of Windows of the same file that it is reached through, with its
/// distribution, and no other node names either.
#[test]
fn a_wsl_node_names_a_windows_node_of_the_file() {
    let wsl: Vec<String> = full()
        .into_iter()
        .map(|tag| {
            if tag == "system:linux" {
                "system:wsl".to_owned()
            } else {
                tag
            }
        })
        .collect();
    let windows = "\n[[node]]\nname = \"laptop-f\"\nkind = \"execution\"\ntags = [\"hive-test\", \"system:windows\", \"arch:x86_64\", \"session:desktop\", \"network:open\", \"managed:no\", \"use:daily\"]\n";
    let server = "\n[[node]]\nname = \"server-g\"\nkind = \"execution\"\ntags = [\"hive-test\", \"system:linux\", \"arch:x86_64\", \"session:none\", \"network:open\", \"managed:no\", \"use:daily\"]\n";
    let through = |node: &str| format!("through = \"{node}\"\ndistribution = \"Debian\"\n");

    let landscape = Landscape::parse(&format!(
        "{}{windows}",
        one_node(&wsl, &through("laptop-f"))
    ))
    .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        landscape
            .node("box-e")
            .and_then(|node| node.through.clone()),
        Some(Through {
            node: "laptop-f".to_owned(),
            distribution: "Debian".to_owned()
        })
    );
    let other_case = Landscape::parse(&format!(
        "{}{windows}",
        one_node(&wsl, &through("LAPTOP-F"))
    ))
    .unwrap_or_else(|why| panic!("a name is compared without case: {why}"));
    assert!(
        other_case.node("BOX-E").is_some(),
        "a node is found by its name in any case"
    );

    for (text, says) in [
        (
            format!("{}{windows}", one_node(&wsl, "")),
            "reached through a node of Windows",
        ),
        (
            format!("{}{server}", one_node(&wsl, &through("server-g"))),
            "no node of Windows",
        ),
        (one_node(&wsl, &through("laptop-f")), "no node of this file"),
        (
            format!("{}{windows}", one_node(&wsl, "through = \"laptop-f\"\n")),
            "together, or neither",
        ),
        (
            format!(
                "{}{windows}",
                one_node(&wsl, "through = \"laptop-f\"\ndistribution = \" \"\n")
            ),
            "together, or neither",
        ),
        (
            format!("{}{windows}", one_node(&full(), &through("laptop-f"))),
            "only a node of WSL",
        ),
    ] {
        let why = refused(&text);
        assert!(why.contains(says), "{says}: {why}");
    }
}

/// The words that name a node in a published table are the values of its tags and nothing else:
/// no name of the node, of its user, of its distribution or of a free label that the person wrote.
#[test]
fn the_public_tags_name_no_node() {
    let mut labelled = full();
    labelled.extend(["box-e".to_owned(), "owner:quill".to_owned()]);
    let text = one_node(&labelled, "user = \"quill\"\n");
    let landscape = Landscape::parse(&text).unwrap_or_else(|why| panic!("{why}"));
    let public = landscape.nodes[0].tags.public();
    assert_eq!(public, "linux x86_64 no-session open unmanaged daily");

    let example = Landscape::read(&checkout().join(EXAMPLE)).unwrap_or_else(|why| panic!("{why}"));
    let publics: Vec<String> = example
        .nodes
        .iter()
        .map(|node| node.tags.public())
        .collect();
    assert_eq!(
        publics,
        [
            "windows x86_64 desktop proxy managed daily",
            "wsl x86_64 no-session proxy managed daily",
            "macos aarch64 desktop open unmanaged daily",
            "linux aarch64 no-session open unmanaged daily",
            "linux x86_64 no-session vpn unmanaged throwaway",
        ]
    );
    let mut names: Vec<String> = vec!["box-e".to_owned(), "quill".to_owned()];
    for node in &example.nodes {
        names.push(node.name.clone());
        names.extend(node.user.clone());
        names.extend(
            node.through
                .iter()
                .map(|through| through.distribution.clone()),
        );
    }
    let table = format!("{public}\n{}\n", publics.join("\n"));
    let words: Vec<&str> = table.split_whitespace().collect();
    for name in &names {
        assert!(
            !words.iter().any(|word| word.eq_ignore_ascii_case(name)),
            "the public tags hold the name {name}"
        );
    }
    let findings = check(Path::new("table.md"), table.as_bytes(), None, &names);
    assert!(findings.is_empty(), "{findings:?}");
}

/// The carrier is one that the runner knows, with a limit of one command that the carrier takes,
/// and a file that is no TOML of the form, as one with a key that the runner does not read, is
/// refused as a whole.
#[test]
fn the_carrier_of_a_landscape_is_held_to_its_limit() {
    let with = |carrier: &str| format!("[carrier]\n{carrier}\n");
    let read = Landscape::parse(&with("kind = \"roomler\"\nprogram = \"roomler\"")).expect("reads");
    assert_eq!((read.carrier.limit_s, read.nodes.len()), (LIMIT_MOST_S, 0));
    for (carrier, says) in [
        ("kind = \"ssh\"\nprogram = \"ssh\"", "kind"),
        (
            "kind = \"roomler\"\nprogram = \"roomler\"\nlimit_s = 0",
            "limit_s",
        ),
        (
            "kind = \"roomler\"\nprogram = \"roomler\"\nlimit_s = 301",
            "limit_s",
        ),
        ("kind = \"roomler\"\nprogram = \"\"", "program"),
        (
            "kind = \"roomler\"\nprogram = \"roomler\"\norg = \"\"",
            "org",
        ),
        (
            "kind = \"roomler\"\nprogram = \"roomler\"\nport = 1",
            "port",
        ),
    ] {
        match Landscape::parse(&with(carrier)) {
            Err(NotRead::Form(why)) => assert!(why.contains(says), "{carrier}: {why}"),
            other => panic!("{carrier}: {other:?}"),
        }
    }
    for (text, says) in [
        (format!("port = 1\n{}", one_node(&full(), "")), "port"),
        (one_node(&full(), "usr = \"tester\"\n"), "usr"),
    ] {
        match Landscape::parse(&text) {
            Err(NotRead::Form(why)) => assert!(why.contains(says), "{text}: {why}"),
            other => panic!("a key that the runner does not read was not refused: {other:?}"),
        }
    }
    let twice = format!(
        "{}\n[[node]]\nname = \"BOX-E\"\nkind = \"execution\"\ntags = {:?}\n",
        one_node(&full(), ""),
        full()
    );
    match Landscape::parse(&twice) {
        Err(NotRead::Node { name, why }) => {
            assert_eq!(name, "BOX-E", "the second of the two is refused");
            assert!(why.contains("twice"), "{why}");
        }
        other => panic!("a name given twice was not refused: {other:?}"),
    }
    let other_kind = one_node(&full(), "").replace("\"execution\"", "\"workstation\"");
    assert!(refused(&other_kind).contains("`execution`"));
}

/// A node's user, where the landscape names one, is a name: an empty one, or one of spaces alone,
/// is refused.
#[test]
fn an_empty_user_is_refused() {
    for user in ["", " "] {
        let why = refused(&one_node(&full(), &format!("user = {user:?}\n")));
        assert!(why.contains("user is empty"), "{user:?}: {why}");
    }
}

/// A node's name is a word of the carrier's command: a name that starts with `-`, which the
/// carrier would read as an option, or one that holds a control character, is refused.
#[test]
fn a_name_that_the_carrier_would_misread_is_refused() {
    // Each name as the file writes it, in the escapes of TOML, and as it reads.
    for (written, name) in [
        ("-box-e", "-box-e"),
        ("--org", "--org"),
        ("box\\te", "box\te"),
        ("box-e\\u0007", "box-e\u{7}"),
        ("box\\u001b[0m", "box\u{1b}[0m"),
    ] {
        let text =
            one_node(&full(), "").replace("name = \"box-e\"", &format!("name = \"{written}\""));
        match Landscape::parse(&text) {
            Err(NotRead::Node { name: refused, why }) => {
                assert_eq!(refused, name, "the refusal names its node");
                assert!(why.contains("control character"), "{name:?}: {why}");
            }
            other => panic!("{name:?} was not refused: {other:?}"),
        }
    }
    let text = one_node(&full(), "").replace("name = \"box-e\"", "name = \"box-e-1\"");
    assert!(
        Landscape::parse(&text).is_ok(),
        "a name with - inside it reads"
    );
    // The organisation is a word of the carrier's command as well.
    for written in ["-team", "--org", "team\\u0007", "team\\u001b[0m"] {
        let text = one_node(&full(), "").replace(
            "program = \"roomler\"",
            &format!("program = \"roomler\"\norg = \"{written}\""),
        );
        match Landscape::parse(&text) {
            Err(NotRead::Form(why)) => {
                assert!(why.contains("org starts with -"), "{written}: {why}");
            }
            other => panic!("the org {written} was not refused: {other:?}"),
        }
    }
    let text = one_node(&full(), "").replace(
        "program = \"roomler\"",
        "program = \"roomler\"\norg = \"team-a\"",
    );
    assert!(
        Landscape::parse(&text).is_ok(),
        "an org with - inside it reads"
    );
}

/// The proxy of a node is `http://<host>:<port>`, with no user, and no node of Windows names one.
#[test]
fn the_proxy_of_a_node_is_a_host_and_a_port() {
    let of = |system: &str, proxy: &str| {
        format!(
            "[carrier]\nkind = \"roomler\"\nprogram = \"roomler\"\n\n[[node]]\nname = \"box-e\"\nkind = \"execution\"\ntags = [\"hive-test\", \"system:{system}\", \"arch:x86_64\", \"session:none\", \"network:proxy\", \"managed:no\", \"use:daily\"]\nproxy = '{proxy}'\n"
        )
    };
    let good = "http://gate.vantor.example:3128";
    let landscape = Landscape::parse(&of("linux", good)).expect("it reads");
    let proxy = landscape.nodes[0].proxy.as_ref().expect("the proxy");
    assert_eq!(
        (proxy.url.as_str(), proxy.host.as_str()),
        (good, "gate.vantor.example")
    );
    for wrong in [
        "",
        "gate.vantor.example:3128",
        "https://gate.vantor.example:3128",
        "http://gate.vantor.example",
        "http://gate.vantor.example:0",
        "http://:3128",
        "http://orrel:secret@gate.vantor.example:3128",
        "http://gate.vantor.example:3128/x",
        "http://gate vantor:3128",
        "http://$(id):3128",
    ] {
        let why = refused(&of("linux", wrong));
        assert!(why.contains("http://<host>:<port>"), "{wrong}: {why}");
        assert!(!why.contains("secret"), "{why}");
    }
    assert!(refused(&of("windows", good)).contains("the proxy of the system"));
}
