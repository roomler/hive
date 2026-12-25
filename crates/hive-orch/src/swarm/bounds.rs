//! The bounds of a run: how many workers, of which roles, how deep, and until when.
//!
//! They are taken once, from the definition of the swarm and the word of whoever starts the run, and hold
//! the run from then on. A session can write the file of the swarm while the run goes on, so the file is
//! not read again.

use core::fmt;

use hive_core::id::ReportedName;
use hive_core::name::RoleName;
use hive_core::spine::Hosting;
use hive_core::time::Timestamp;

/// The deepest that any run may go, whatever its definition says.
pub const DEPTH_MOST: u32 = 4;

/// The most workers at once of any run.
pub const CONCURRENT_MOST: u32 = 16;

/// The most workers that any run starts over its whole life.
pub const WORKERS_MOST: u32 = 200;

/// How often the work of one worker may come back with findings from one role before the person decides, and
/// how many reviewers may end without a result.
pub const REVIEWS_MOST: u32 = 3;

/// How many workers of a role may work at once, and how they are hosted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoleBound {
    /// The role.
    pub role: RoleName,
    /// The most of them at once.
    pub most: u32,
    /// Whether they run inside the session of the agent that starts them or in one of their own.
    pub hosting: Hosting,
    /// Whether each gets a worktree of its own.
    pub worktree: bool,
}

/// Who checks a worker that says it is done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Verify {
    /// The role whose work is checked.
    pub on: RoleName,
    /// The role that checks it, in a fresh session.
    pub by: RoleName,
}

/// The bounds as they are written. [`Bounds::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BoundsFields {
    /// How many agents may stand below one another under the coordinator. With 1 only the coordinator
    /// starts workers.
    pub depth: u32,
    /// The most workers at once. The coordinator is not among them.
    pub concurrent: u32,
    /// The most workers over the whole run, those that ended among them.
    pub workers: u32,
    /// When the run starts no further worker.
    pub until: Timestamp,
    /// The roles that may take part, each once.
    pub roles: Vec<RoleBound>,
    /// Who checks whom.
    pub verify: Vec<Verify>,
}

/// The bounds of a run, checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bounds(BoundsFields);

/// Why bounds are none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BoundsError {
    /// A number is 0 or above what any run may have.
    Number {
        /// Which one, as a definition writes it.
        name: &'static str,
        /// The most that it may be.
        most: u32,
    },
    /// No role may take part.
    NoRole,
    /// A role stands twice.
    Twice(RoleName),
    /// A role of workers in the session of their parent asks for a worktree, but they share its folder.
    WorktreeInSession(RoleName),
    /// Work of a role is checked that does not take part, or that ends with the session of its parent and
    /// could not go on with what the check found.
    VerifyOn(RoleName),
    /// A role would check its own work, or the same check stands twice.
    VerifyBy(RoleName),
}

impl fmt::Display for BoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number { name, most } => write!(f, "`{name}` is a whole number from 1 to {most}"),
            Self::NoRole => f.write_str("a swarm names a role of its workers at least"),
            Self::Twice(role) => write!(f, "the role `{role}` stands twice"),
            Self::WorktreeInSession(role) => write!(
                f,
                "a worker of the role `{role}` runs in the session of its parent and shares its folder, so it has no worktree of its own"
            ),
            Self::VerifyOn(role) => write!(
                f,
                "the work of `{role}` cannot be checked: only a role of the workers with a session of their own can go on with what a check found"
            ),
            Self::VerifyBy(role) => {
                write!(f, "`{role}` checks each role once, and never its own work")
            }
        }
    }
}

impl core::error::Error for BoundsError {}

impl Bounds {
    /// The bounds of these fields, or the first reason why they are none.
    ///
    /// # Errors
    ///
    /// A number that is 0 or above what any run may have, no role, a role that stands twice, a worktree for
    /// a worker inside a session, and a check that cannot be made.
    pub fn new(fields: BoundsFields) -> Result<Self, BoundsError> {
        for (name, number, most) in [
            ("depth", fields.depth, DEPTH_MOST),
            ("concurrent", fields.concurrent, CONCURRENT_MOST),
            ("workers", fields.workers, WORKERS_MOST),
        ] {
            if number == 0 || number > most {
                return Err(BoundsError::Number { name, most });
            }
        }
        if fields.roles.is_empty() {
            return Err(BoundsError::NoRole);
        }
        for (at, bound) in fields.roles.iter().enumerate() {
            if fields.roles[..at].iter().any(|one| one.role == bound.role) {
                return Err(BoundsError::Twice(bound.role.clone()));
            }
            if bound.most == 0 || bound.most > CONCURRENT_MOST {
                return Err(BoundsError::Number {
                    name: "max",
                    most: CONCURRENT_MOST,
                });
            }
            if bound.worktree && bound.hosting == Hosting::InSession {
                return Err(BoundsError::WorktreeInSession(bound.role.clone()));
            }
        }
        for (at, verify) in fields.verify.iter().enumerate() {
            let checked = fields.roles.iter().find(|one| one.role == verify.on);
            if checked.is_none_or(|one| one.hosting == Hosting::InSession) {
                return Err(BoundsError::VerifyOn(verify.on.clone()));
            }
            if verify.on == verify.by || fields.verify[..at].contains(verify) {
                return Err(BoundsError::VerifyBy(verify.by.clone()));
            }
        }
        Ok(Self(fields))
    }

    /// The fields.
    pub fn fields(&self) -> &BoundsFields {
        &self.0
    }

    /// The bound of a role, where it may take part.
    pub fn role(&self, role: &RoleName) -> Option<&RoleBound> {
        self.0.roles.iter().find(|bound| bound.role == *role)
    }

    /// The role that a harness's word for the type of a native worker names. This is the one rule for it: the
    /// word is the name of a role of the swarm, letter for letter. Any other word names none that is known.
    pub fn named(&self, reported: &ReportedName) -> Option<&RoleName> {
        let mut roles = self.0.roles.iter().map(|bound| &bound.role);
        roles.find(|role| role.as_str() == reported.as_str())
    }

    /// The roles that check the work of `role`, in their order.
    pub fn reviewers(&self, role: &RoleName) -> impl Iterator<Item = &RoleName> {
        let of = role.clone();
        let named = self.0.verify.iter().filter(move |one| one.on == of);
        named.map(|one| &one.by)
    }
}
