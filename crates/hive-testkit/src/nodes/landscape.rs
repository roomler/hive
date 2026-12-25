//! The test landscape: a landscape file under `~/.hive/landscapes/`, kept by the person, that lists
//! the test nodes by the names the person gave them, with their tags.
//!
//! ```toml
//! # ~/.hive/landscapes/test.toml
//! [carrier]
//! kind = "roomler"          # the one kind until block B58
//! program = "roomler"       # on the path of programs, or a full path
//! org = "primary"           # the carrier's own name of the organisation, where it has several
//! limit_s = 300             # the carrier's longest time for one command
//!
//! [[node]]
//! name = "laptop-a"         # the name the carrier knows the node by, or its id where two have it
//! kind = "execution"
//! tags = ["hive-test", "system:windows", "arch:x86_64", "session:desktop",
//!         "network:proxy", "managed:yes", "use:daily"]
//!
//! [[node]]
//! name = "server-c"
//! kind = "execution"
//! tags = ["hive-test", "system:linux", "arch:aarch64", "session:none",
//!         "network:open", "managed:no", "use:daily"]
//! user = "tester"           # the user the selftest runs as where the carrier runs as the superuser
//!
//! [[node]]
//! name = "laptop-a-wsl"     # WSL on laptop-a: a node of its own, reached through laptop-a
//! kind = "execution"
//! tags = ["hive-test", "system:wsl", "arch:x86_64", "session:none",
//!         "network:proxy", "managed:yes", "use:daily"]
//! through = "laptop-a"
//! distribution = "Ubuntu"
//! proxy = "http://proxy.example:3128"  # where the fetch of the node needs one: see below
//! ```
//!
//! **The tags** are free labels, and the runner reads these of them:
//!
//! | Tag | Values | Says |
//! |---|---|---|
//! | `hive-test` | | the node takes part. A node without it is refused |
//! | `system:` | `windows`, `macos`, `linux`, `wsl` | its system, which decides its shell and its release |
//! | `arch:` | `x86_64`, `aarch64` | its architecture, which decides its release |
//! | `session:` | `desktop`, `none` | whether somebody is logged into it |
//! | `network:` | `open`, `proxy`, `vpn` | its own path out: open, through a proxy that inspects TLS, or a VPN that carries all traffic |
//! | `managed:` | `yes`, `no` | whether an organisation manages it: endpoint protection, device management, no admin rights |
//! | `use:` | `daily`, `throwaway` | a node in daily use, or a virtual machine that can be reset |
//!
//! A node needs `hive-test` and one of each of the others, and a tag of these keys with another
//! value is refused, so that a typing error never drops a node out of its cell unseen. Every
//! other tag is a free label, which the runner reads nowhere. A published table names a node by
//! the values of its tags alone ([`Tags::public`]), as `windows x86_64 desktop proxy managed
//! daily`, and never by a free label, which may be a name.
//!
//! **The rest of a node.** Its `name` is the carrier's name of it, once in the file, compared
//! without case as the carrier compares it. Its `kind` is `execution`. A node of WSL names the
//! node of Windows of the same file that it is reached through (`through`) and its
//! `distribution`, and no other node names either. Its `proxy` is the way out of a node of macOS,
//! Linux or WSL that reaches the forge through a proxy alone: the carrier starts a step without the
//! environment of a login, so the step of the fetch, and no other, is given the proxy from here. It
//! is `http://<host>:<port>` and holds no user and no password, which the line of a command would
//! show. A node of Windows names none, since its fetch takes the proxy of the system.
//!
//! The carrier's `limit_s` is at most 300, the longest that Roomler gives one command, and 300 where
//! the file names none.
//!
//! **One organisation to a file.** The carrier runs a command on a node of the organisation of the
//! node it runs on, so a landscape file holds the nodes of one organisation. The throwaway virtual
//! machines of an organisation kept for them are a second file, `--landscape <file>`, run from a
//! node of that organisation. The runner will refuse a file whose `org` does not list the node it
//! runs on (`is_self` of the carrier's list).
//!
//! **Names stay at home.** The file lies under `~/.hive/`, where the registry refuses a landscape
//! file inside a repository. Its names reach no file of the repository, no ticket and no log that
//! is published: the table names each node by its tags. The repository holds
//! the example of the module doc, with invented names, as `docs/testing/landscape.example.toml`,
//! and the test `the_example_landscape_reads` holds that it reads.
//!
//! The file is a landscape file of the registry's kind `landscape`, which block B54 builds. Until
//! then `hive check` says that the file waits for that block, and this module reads it alone.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::TEST_TAG;

/// The name of the test landscape's file under `<home>/landscapes/`, where `--landscape` names
/// none.
pub const FILE: &str = "test.toml";

/// The one kind of carrier until block B58 brings a second.
pub const CARRIER_KINDS: &[&str] = &["roomler"];

/// The longest time that Roomler gives one command, in seconds, and the limit of a landscape that
/// names none.
pub const LIMIT_MOST_S: u64 = 300;

/// The kind of a test node in the landscape.
pub const NODE_KIND: &str = "execution";

/// The test landscape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Landscape {
    /// The carrier.
    pub carrier: CarrierSettings,
    /// The nodes, in the order of the file.
    pub nodes: Vec<Node>,
}

/// The carrier of a landscape.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarrierSettings {
    /// `roomler`.
    pub kind: String,
    /// Its program.
    pub program: PathBuf,
    /// Its own name of the organisation, where it has several.
    pub org: Option<String>,
    /// Its longest time for one command, in seconds: [`LIMIT_MOST_S`] where the file names none,
    /// and never more.
    #[serde(default = "limit_most_s")]
    pub limit_s: u64,
}

/// [`LIMIT_MOST_S`], for serde.
const fn limit_most_s() -> u64 {
    LIMIT_MOST_S
}

/// One test node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Node {
    /// The name the carrier knows it by.
    pub name: String,
    /// Its kind in the landscape, as block B54's kind `landscape` names the kinds of node. A test
    /// node is of the kind `execution`, and the runner refuses another.
    pub kind: String,
    /// Its tags, read.
    pub tags: Tags,
    /// The user the selftest runs as, where the carrier runs commands as the superuser.
    pub user: Option<String>,
    /// The node of Windows that a node of WSL is reached through, and its distribution.
    pub through: Option<Through>,
    /// The proxy of the fetch, where the landscape names one.
    pub proxy: Option<Proxy>,
}

/// The proxy of a node, `http://<host>:<port>`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Proxy {
    /// The URL as written.
    pub url: String,
    /// Its host, which names an organisation often, so that no published text may hold it.
    pub host: String,
}

impl Proxy {
    /// Reads `http://<host>:<port>`, with a slash after it or none, and nothing else.
    pub fn read(url: &str) -> Result<Self, String> {
        let why =
            "its proxy is none of the form `http://<host>:<port>`, with no user and no password";
        let rest = url.strip_prefix("http://").ok_or(why)?;
        let (host, port) = rest
            .strip_suffix('/')
            .unwrap_or(rest)
            .rsplit_once(':')
            .ok_or(why)?;
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
        if host.is_empty() || !host.chars().all(plain) || !port.parse::<u16>().is_ok_and(|p| p > 0)
        {
            return Err(why.to_owned());
        }
        Ok(Proxy {
            url: url.to_owned(),
            host: host.to_owned(),
        })
    }
}

/// A node of WSL, reached through a node of Windows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Through {
    /// The node of Windows.
    pub node: String,
    /// The distribution of WSL.
    pub distribution: String,
}

/// The system of a node, as its tag says it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum NodeSystem {
    /// `system:windows`
    Windows,
    /// `system:macos`
    MacOs,
    /// `system:linux`
    Linux,
    /// `system:wsl`
    Wsl,
}

impl NodeSystem {
    /// Every system, in the order of the tag table.
    pub const ALL: [NodeSystem; 4] = [
        NodeSystem::Windows,
        NodeSystem::MacOs,
        NodeSystem::Linux,
        NodeSystem::Wsl,
    ];

    /// The value of its tag, which is also its word in a published table.
    pub const fn name(self) -> &'static str {
        match self {
            NodeSystem::Windows => "windows",
            NodeSystem::MacOs => "macos",
            NodeSystem::Linux => "linux",
            NodeSystem::Wsl => "wsl",
        }
    }
}

/// The architecture of a node.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Arch {
    /// `arch:x86_64`
    X86_64,
    /// `arch:aarch64`
    Aarch64,
}

impl Arch {
    /// Every architecture.
    pub const ALL: [Arch; 2] = [Arch::X86_64, Arch::Aarch64];

    /// The value of its tag.
    pub const fn name(self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Aarch64 => "aarch64",
        }
    }
}

/// The path out of a node.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Network {
    /// `network:open`
    Open,
    /// `network:proxy`
    Proxy,
    /// `network:vpn`
    Vpn,
}

impl Network {
    /// Every path out.
    pub const ALL: [Network; 3] = [Network::Open, Network::Proxy, Network::Vpn];

    /// The value of its tag.
    pub const fn name(self) -> &'static str {
        match self {
            Network::Open => "open",
            Network::Proxy => "proxy",
            Network::Vpn => "vpn",
        }
    }
}

/// The tags of a node, read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tags {
    /// `system:`
    pub system: NodeSystem,
    /// `arch:`
    pub arch: Arch,
    /// `session:desktop`
    pub desktop: bool,
    /// `network:`
    pub network: Network,
    /// `managed:yes`
    pub managed: bool,
    /// `use:throwaway`
    pub throwaway: bool,
    /// Every tag as written, the ones read above among them, in the order of the file.
    pub all: Vec<String>,
}

/// The keys of the tags that the runner reads, each with its values, in the order of the table of
/// the module doc. A node holds one tag of each key.
pub const KEYS: &[(&str, &[&str])] = &[
    ("system", &["windows", "macos", "linux", "wsl"]),
    ("arch", &["x86_64", "aarch64"]),
    ("session", &["desktop", "none"]),
    ("network", &["open", "proxy", "vpn"]),
    ("managed", &["yes", "no"]),
    ("use", &["daily", "throwaway"]),
];

impl Tags {
    /// Reads the tags of a node: `hive-test`, and one tag of each key of [`KEYS`] with one of its
    /// values. A tag of a known key with another value is refused, so that a typing error never
    /// drops a node out of its cell unseen, and so is a second tag of a key. Every other tag is a
    /// free label, kept in [`Tags::all`] and read by nothing.
    pub fn read(tags: &[String]) -> Result<Self, String> {
        if !tags.iter().any(|tag| tag == TEST_TAG) {
            return Err(format!(
                "it lacks the tag `{TEST_TAG}`, and the runner sends nothing to a node without it"
            ));
        }
        let mut values: [Option<&str>; KEYS.len()] = [None; KEYS.len()];
        for tag in tags {
            let Some((key, value)) = tag.split_once(':') else {
                continue;
            };
            let Some(place) = KEYS.iter().position(|(known, _)| *known == key) else {
                continue;
            };
            let known = KEYS[place].1;
            if !known.contains(&value) {
                return Err(format!(
                    "its tag `{tag}` gives the key `{key}:` a value that the runner does not know: it takes {}",
                    one_of(known)
                ));
            }
            if let Some(first) = values[place] {
                return Err(format!(
                    "it has two tags of the key `{key}:`, `{key}:{first}` and `{tag}`, and takes one"
                ));
            }
            values[place] = Some(value);
        }
        let lacking: Vec<String> = KEYS
            .iter()
            .zip(values)
            .filter(|(_, value)| value.is_none())
            .map(|((key, _), _)| format!("`{key}:`"))
            .collect();
        if !lacking.is_empty() {
            return Err(format!(
                "it lacks a tag of the key {}, one of each of which a node needs",
                lacking.join(", ")
            ));
        }
        let value = |key: &str| {
            KEYS.iter()
                .position(|(known, _)| *known == key)
                .and_then(|place| values[place])
                .unwrap_or_default()
        };
        let system = NodeSystem::ALL
            .into_iter()
            .find(|system| system.name() == value("system"));
        let arch = Arch::ALL
            .into_iter()
            .find(|arch| arch.name() == value("arch"));
        let network = Network::ALL
            .into_iter()
            .find(|network| network.name() == value("network"));
        match (system, arch, network) {
            (Some(system), Some(arch), Some(network)) => Ok(Tags {
                system,
                arch,
                desktop: value("session") == "desktop",
                network,
                managed: value("managed") == "yes",
                throwaway: value("use") == "throwaway",
                all: tags.to_vec(),
            }),
            // Each value of `KEYS` is the name of one of these, which the test of the table holds.
            _ => Err("its tags name a system, an architecture or a network that the runner has no type for".to_owned()),
        }
    }

    /// The tags that name the node in a published table, in a fixed order: the system, the
    /// architecture, the session, the network, whether it is managed, and its use, as `windows
    /// x86_64 desktop proxy managed daily` or `linux aarch64 no-session open unmanaged
    /// throwaway`. It holds no free label of [`Tags::all`], which may be a name.
    pub fn public(&self) -> String {
        [
            self.system.name(),
            self.arch.name(),
            if self.desktop {
                "desktop"
            } else {
                "no-session"
            },
            self.network.name(),
            if self.managed { "managed" } else { "unmanaged" },
            if self.throwaway { "throwaway" } else { "daily" },
        ]
        .join(" ")
    }
}

/// The values of a key, for a message.
fn one_of(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| format!("`{value}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Why a landscape does not read.
#[derive(Debug)]
pub enum NotRead {
    /// The file.
    Io(io::Error),
    /// The text is no TOML of this form, with where and why.
    Form(String),
    /// A node is wrong: its name in the file, and why.
    Node {
        /// The node.
        name: String,
        /// Why.
        why: String,
    },
}

impl fmt::Display for NotRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotRead::Io(error) => write!(f, "the landscape file does not read: {error}"),
            NotRead::Form(why) => write!(f, "the landscape file is not of the form: {why}"),
            NotRead::Node { name, why } => write!(f, "the node `{name}` of the landscape: {why}"),
        }
    }
}

impl std::error::Error for NotRead {}

/// The file as TOML has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    carrier: CarrierSettings,
    #[serde(default)]
    node: Vec<NodeAsWritten>,
}

/// A node as TOML has it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeAsWritten {
    name: String,
    kind: String,
    tags: Vec<String>,
    user: Option<String>,
    through: Option<String>,
    distribution: Option<String>,
    proxy: Option<String>,
}

impl Landscape {
    /// Reads the text of a landscape file, and holds it to the rules of the module doc: the one
    /// carrier, its limit, and each node with its name once, the kind `execution`, its tags, and a
    /// node of WSL through a node of Windows of the same file.
    pub fn parse(text: &str) -> Result<Self, NotRead> {
        let file: File = toml::from_str(text).map_err(|e| NotRead::Form(e.to_string()))?;
        let carrier = file.carrier;
        if !CARRIER_KINDS.contains(&carrier.kind.as_str()) {
            return Err(NotRead::Form(format!(
                "the carrier's kind `{}` is none that the runner knows: it takes {}",
                carrier.kind,
                one_of(CARRIER_KINDS)
            )));
        }
        if carrier.program.as_os_str().is_empty() {
            return Err(NotRead::Form("the carrier names no program".to_owned()));
        }
        if carrier.limit_s == 0 || carrier.limit_s > LIMIT_MOST_S {
            return Err(NotRead::Form(format!(
                "the carrier's limit_s is {}, and the carrier takes from 1 to {LIMIT_MOST_S} seconds for one command",
                carrier.limit_s
            )));
        }
        if carrier
            .org
            .as_deref()
            .is_some_and(|org| org.trim().is_empty())
        {
            return Err(NotRead::Form(
                "the carrier's org is empty: name the organisation, or leave the key out"
                    .to_owned(),
            ));
        }
        if carrier
            .org
            .as_deref()
            .is_some_and(|org| org.starts_with('-') || org.chars().any(char::is_control))
        {
            return Err(NotRead::Form(
                "the carrier's org starts with - or holds a control character, and the carrier takes it as a word of its command"
                    .to_owned(),
            ));
        }
        let mut nodes: Vec<Node> = Vec::with_capacity(file.node.len());
        for written in file.node {
            let refuse = |why: String| NotRead::Node {
                name: written.name.clone(),
                why,
            };
            if written.name.trim().is_empty() || written.name.trim() != written.name {
                return Err(refuse(
                    "its name is empty, or starts or ends with a space".to_owned(),
                ));
            }
            if written.name.starts_with('-') || written.name.chars().any(char::is_control) {
                return Err(refuse(
                    "its name starts with - or holds a control character, and the carrier takes it as a word of its command".to_owned(),
                ));
            }
            if nodes
                .iter()
                .any(|node| node.name.eq_ignore_ascii_case(&written.name))
            {
                return Err(refuse(
                    "the file names it twice, and the carrier tells names apart without case"
                        .to_owned(),
                ));
            }
            if written.kind != NODE_KIND {
                return Err(refuse(format!(
                    "its kind is `{}`, and a test node is of the kind `{NODE_KIND}`",
                    written.kind
                )));
            }
            let tags = Tags::read(&written.tags).map_err(refuse)?;
            if written
                .user
                .as_deref()
                .is_some_and(|user| user.trim().is_empty())
            {
                return Err(refuse("its user is empty".to_owned()));
            }
            let through = match (written.through, written.distribution) {
                (None, None) => None,
                (Some(node), Some(distribution)) if !distribution.trim().is_empty() => {
                    Some(Through { node, distribution })
                }
                _ => {
                    return Err(refuse(
                        "it names `through` and `distribution` together, or neither, and a distribution that is not empty".to_owned(),
                    ));
                }
            };
            match (&through, tags.system) {
                (None, NodeSystem::Wsl) => {
                    return Err(refuse(
                        "it is a node of WSL, which is reached through a node of Windows that `through` names".to_owned(),
                    ));
                }
                (Some(_), system) if system != NodeSystem::Wsl => {
                    return Err(refuse(format!(
                        "it names `through`, which only a node of WSL does, and its system is {}",
                        system.name()
                    )));
                }
                _ => {}
            }
            let proxy = match &written.proxy {
                Some(_) if tags.system == NodeSystem::Windows => {
                    return Err(refuse(
                        "it names a proxy, and the fetch of a node of Windows takes the proxy of the system"
                            .to_owned(),
                    ));
                }
                Some(url) => Some(Proxy::read(url).map_err(refuse)?),
                None => None,
            };
            nodes.push(Node {
                name: written.name,
                kind: written.kind,
                tags,
                user: written.user,
                through,
                proxy,
            });
        }
        for node in &nodes {
            if let Some(through) = &node.through {
                let windows = nodes
                    .iter()
                    .find(|other| other.name.eq_ignore_ascii_case(&through.node));
                match windows {
                    Some(windows) if windows.tags.system == NodeSystem::Windows => {}
                    Some(_) => {
                        return Err(NotRead::Node {
                            name: node.name.clone(),
                            why: format!(
                                "it is reached through `{}`, which is no node of Windows",
                                through.node
                            ),
                        });
                    }
                    None => {
                        return Err(NotRead::Node {
                            name: node.name.clone(),
                            why: format!(
                                "it is reached through `{}`, which is no node of this file",
                                through.node
                            ),
                        });
                    }
                }
            }
        }
        Ok(Landscape { carrier, nodes })
    }

    /// Reads the file at `path`.
    pub fn read(path: &Path) -> Result<Self, NotRead> {
        let text = std::fs::read_to_string(path).map_err(NotRead::Io)?;
        Self::parse(&text)
    }

    /// The file of the test landscape of the home `home`.
    pub fn file_of(home: &Path) -> PathBuf {
        home.join("landscapes").join(FILE)
    }

    /// The node of a name, which it compares without case.
    pub fn node(&self, name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|node| node.name.eq_ignore_ascii_case(name))
    }
}
