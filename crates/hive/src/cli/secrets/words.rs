//! The words of `hive secrets`, which the command reads itself and not through the engine of the
//! table: an error of the engine repeats the wrong word, and a word in the place of a handle may be
//! a value that the person typed there by mistake. So no error here holds a word that the person
//! typed. It names the place of the word, counted from the first word after `secrets`, and what
//! would fit there. No word takes a value.

use core::fmt;

use hive_core::event::secret::Delivery;
use hive_core::handle::{Backend, Handle, Reach, Scope};
use hive_core::id::{NodeId, ProjectId};
use hive_core::name::RoleName;
use hive_vault::vault::Add;

/// What a line of `hive secrets` asks for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    /// `hive secrets`, or `hive secrets list`: the handles of the node.
    List,
    /// `hive secrets add <handle>`: a new handle, with its backend, delivery and scope, whose value
    /// comes from the prompt or the standard input.
    Add(Add),
    /// `hive secrets rotated <handle>`: the person rotated the value at its source, and the new one
    /// comes from the prompt or the standard input.
    Rotated(Handle),
    /// `hive secrets scope <handle>`: a new scope.
    Scope(Handle, Scope),
    /// `hive secrets remove <handle>`.
    Remove(Handle),
    /// `hive secrets check`: which values read, and which would ask the person.
    Check,
    /// `hive secrets helper <handle>`: the helper that a harness runs for an API key.
    Helper(Handle),
}

/// The commands of `hive secrets`, in the order of its help.
pub const COMMANDS: [&str; 7] = [
    "list", "add", "rotated", "scope", "remove", "check", "helper",
];

/// The store: `system` or `file`.
pub const BACKEND: &str = "--backend";
/// The delivery: `environment`, `helper` or `brokered`.
pub const DELIVERY: &str = "--delivery";
/// A project that may use the handle, by its id. Each names one, and none names every project.
pub const PROJECT: &str = "--project";
/// A role that may use the handle, by its name.
pub const ROLE: &str = "--role";
/// A node that may use the handle, by its id.
pub const NODE: &str = "--node";

/// The words of `add`.
const OF_ADD: [&str; 5] = [BACKEND, DELIVERY, PROJECT, ROLE, NODE];
/// The words of `scope`.
const OF_SCOPE: [&str; 3] = [PROJECT, ROLE, NODE];

/// The lines of the usage of `hive secrets`.
pub const USAGE: &str = "\
usage: hive secrets [list]
       hive secrets add <handle> [--backend system|file]
                    [--delivery environment|helper|brokered]
                    [--project <id>]... [--role <name>]... [--node <id>]...
       hive secrets rotated <handle>
       hive secrets scope <handle> [--project <id>]... [--role <name>]... [--node <id>]...
       hive secrets remove <handle>
       hive secrets check
       hive secrets helper <handle>
A value is typed at the prompt, which does not echo it, or given on the standard input.
";

/// Why the words are wrong. It never holds a word that the person typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// The word at this place names no command of `hive secrets`.
    Unknown {
        /// The place of the word, from 1.
        at: usize,
    },
    /// The command needs a handle, and the words end before it.
    NoHandle {
        /// The command.
        command: &'static str,
    },
    /// The word at this place is no handle.
    NotAHandle {
        /// The place of the word, from 1.
        at: usize,
    },
    /// The word at this place is no word of the command.
    NotAWord {
        /// The place of the word, from 1.
        at: usize,
        /// The command.
        command: &'static str,
    },
    /// The word that takes a value is the last.
    NoValue {
        /// The word.
        word: &'static str,
    },
    /// The value of a word at this place does not read.
    BadValue {
        /// The place of the value, from 1.
        at: usize,
        /// The word whose value it is.
        word: &'static str,
    },
    /// A word that is given once is given twice.
    Twice {
        /// The word.
        word: &'static str,
    },
    /// A list of the scope names more than it holds, or one twice.
    Scope,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const UNSHOWN: &str = "it is not shown, as it may be a value";
        match self {
            Self::Unknown { at } => write!(
                f,
                "word {at} names no command of hive secrets, which are {}; {UNSHOWN}",
                COMMANDS.join(", ")
            ),
            Self::NoHandle { command } => {
                write!(
                    f,
                    "hive secrets {command} needs a handle: vault: and a path"
                )
            }
            Self::NotAHandle { at } => write!(
                f,
                "word {at} is no handle, which is vault: and a path; {UNSHOWN}"
            ),
            Self::NotAWord { at, command } => write!(
                f,
                "word {at} is no word of hive secrets {command}; {UNSHOWN}. A value is typed at \
                 the prompt or given on the standard input, never as a word"
            ),
            Self::NoValue { word } => write!(f, "{word} needs {}", fits(word)),
            Self::BadValue { at, word } => write!(
                f,
                "word {at} does not read as the value of {word}, which is {}; {UNSHOWN}",
                fits(word)
            ),
            Self::Twice { word } => write!(f, "{word} is given twice"),
            Self::Scope => write!(
                f,
                "a scope names at most {} projects, roles or nodes, each once",
                Reach::<RoleName>::MOST
            ),
        }
    }
}

impl std::error::Error for Wrong {}

/// What the value of `word` is.
fn fits(word: &str) -> &'static str {
    match word {
        BACKEND => "system or file",
        DELIVERY => "environment, helper or brokered",
        PROJECT => "the id of a project",
        ROLE => "the name of a role",
        _ => "the id of a node",
    }
}

/// Reads the words after `hive secrets`.
pub fn read(words: &[&str]) -> Result<Asked, Wrong> {
    let Some((first, rest)) = words.split_first() else {
        return Ok(Asked::List);
    };
    let Some(command) = COMMANDS.into_iter().find(|command| command == first) else {
        return Err(Wrong::Unknown { at: 1 });
    };
    match command {
        "list" => none(rest, 2, command).map(|()| Asked::List),
        "check" => none(rest, 2, command).map(|()| Asked::Check),
        "add" => {
            let handle = handle(rest, command)?;
            let read = Flags::read(&rest[1..], 3, command, &OF_ADD)?;
            Ok(Asked::Add(Add {
                handle,
                backend: read.backend,
                delivery: read.delivery,
                scope: read.scope()?,
            }))
        }
        "scope" => {
            let handle = handle(rest, command)?;
            let read = Flags::read(&rest[1..], 3, command, &OF_SCOPE)?;
            Ok(Asked::Scope(handle, read.scope()?))
        }
        _ => {
            let handle = handle(rest, command)?;
            none(&rest[1..], 3, command)?;
            Ok(match command {
                "rotated" => Asked::Rotated(handle),
                "remove" => Asked::Remove(handle),
                _ => Asked::Helper(handle),
            })
        }
    }
}

/// No word: the first of `rest`, at the place `at`, is wrong.
fn none(rest: &[&str], at: usize, command: &'static str) -> Result<(), Wrong> {
    match rest {
        [] => Ok(()),
        _ => Err(Wrong::NotAWord { at, command }),
    }
}

/// The handle that is the first of `rest`, at the place 2.
fn handle(rest: &[&str], command: &'static str) -> Result<Handle, Wrong> {
    let Some(word) = rest.first() else {
        return Err(Wrong::NoHandle { command });
    };
    Handle::try_from((*word).to_owned()).map_err(|_| Wrong::NotAHandle { at: 2 })
}

/// The words after the handle.
#[derive(Default)]
struct Flags {
    backend: Option<Backend>,
    delivery: Option<Delivery>,
    projects: Vec<ProjectId>,
    roles: Vec<RoleName>,
    nodes: Vec<NodeId>,
}

impl Flags {
    /// Reads `words`, the first at the place `first`, each one of `allowed` with its value after
    /// it or after an `=`.
    fn read(
        words: &[&str],
        first: usize,
        command: &'static str,
        allowed: &[&'static str],
    ) -> Result<Self, Wrong> {
        let mut read = Self::default();
        let mut at = 0;
        while let Some(word) = words.get(at) {
            let place = first + at;
            let (name, glued) = match word.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (*word, None),
            };
            let Some(flag) = allowed.iter().copied().find(|flag| *flag == name) else {
                return Err(Wrong::NotAWord { at: place, command });
            };
            let (value, value_at) = match glued {
                Some(value) => (value, place),
                None => {
                    at += 1;
                    let value = words.get(at).ok_or(Wrong::NoValue { word: flag })?;
                    (*value, place + 1)
                }
            };
            read.take(flag, value, value_at)?;
            at += 1;
        }
        Ok(read)
    }

    /// Takes the value of `flag`.
    fn take(&mut self, flag: &'static str, value: &str, at: usize) -> Result<(), Wrong> {
        let bad = Wrong::BadValue { at, word: flag };
        match flag {
            BACKEND => {
                let backend = match value {
                    "system" => Backend::System,
                    "file" => Backend::File,
                    _ => return Err(bad),
                };
                once(&mut self.backend, backend, flag)
            }
            DELIVERY => {
                let delivery = match value {
                    "environment" => Delivery::Environment,
                    "helper" => Delivery::Helper,
                    "brokered" => Delivery::Brokered,
                    _ => return Err(bad),
                };
                once(&mut self.delivery, delivery, flag)
            }
            PROJECT => {
                self.projects.push(value.parse().map_err(|_| bad)?);
                Ok(())
            }
            ROLE => {
                self.roles.push(value.parse().map_err(|_| bad)?);
                Ok(())
            }
            _ => {
                self.nodes.push(value.parse().map_err(|_| bad)?);
                Ok(())
            }
        }
    }

    /// The scope that the words name: each list that no word names reaches every one.
    fn scope(self) -> Result<Scope, Wrong> {
        let scope = Scope {
            projects: reach(self.projects),
            roles: reach(self.roles),
            nodes: reach(self.nodes),
        };
        if scope.fits() {
            Ok(scope)
        } else {
            Err(Wrong::Scope)
        }
    }
}

/// `value` in `slot`, where no word gave one before.
fn once<T>(slot: &mut Option<T>, value: T, flag: &'static str) -> Result<(), Wrong> {
    if slot.is_some() {
        return Err(Wrong::Twice { word: flag });
    }
    *slot = Some(value);
    Ok(())
}

/// Every one where `only` is empty, and those of `only` else.
fn reach<T>(only: Vec<T>) -> Reach<T> {
    if only.is_empty() {
        Reach::Every {}
    } else {
        Reach::Only { only }
    }
}
