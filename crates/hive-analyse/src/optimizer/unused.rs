//! What every session is given and none uses: a skill that no session loaded, a server of tools none
//! of whose tools any session called.
//!
//! What was given and what was used are counted from the events elsewhere, over the sessions of a
//! project. A tool of the harness's own is not looked at, since nobody can take it away, and an
//! entry of memory neither, since no event says that one applied.

use hive_core::id::ProjectId;

use super::{Evidence, Fault, Kind, Opening, Owner};
use crate::detectors::facts::Gift;

/// The sessions that must have been given a thing before its lack of use says something.
pub const SESSIONS_AT_LEAST: u64 = 20;

/// What the sessions of a project were given and used of one thing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Carried {
    /// The project.
    pub project: ProjectId,
    /// The thing.
    pub gift: Gift,
    /// The sessions that were given it.
    pub given: u64,
    /// Those among them that used it.
    pub used: u64,
}

/// The skills and the servers that nobody uses.
pub(super) fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let carried = opening.carried.iter();
    carried
        .filter(|one| matches!(one.gift, Gift::Server(_) | Gift::Skill(_)))
        .filter(|one| one.used == 0 && one.given >= SESSIONS_AT_LEAST)
        .map(|one| Fault {
            kind: Kind::Unused,
            owner: Owner::Project(one.project),
            place: None,
            evidence: Evidence::Unused {
                gift: one.gift.clone(),
                sessions: one.given,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::id;
    use super::*;

    #[test]
    fn a_thing_that_enough_sessions_were_given_and_none_used_is_found() {
        let one = |gift, given, used| Carried {
            project: id(1),
            gift,
            given,
            used,
        };
        let server = Gift::Server("tracker".into());
        let skill = Gift::Skill("release".into());
        let carried = [
            one(server.clone(), SESSIONS_AT_LEAST, 0),
            one(skill.clone(), 300, 0),
            one(Gift::Server("notes".into()), SESSIONS_AT_LEAST - 1, 0),
            one(Gift::Skill("review".into()), 300, 1),
            one(Gift::Tool("Edit".into()), 300, 0),
        ];
        let found = find(&Opening {
            carried: &carried,
            ..Opening::default()
        });
        let evidence: Vec<&Evidence> = found.iter().map(|fault| &fault.evidence).collect();
        let unused = |gift, sessions| Evidence::Unused { gift, sessions };
        assert_eq!(
            evidence,
            [&unused(server, SESSIONS_AT_LEAST), &unused(skill, 300)]
        );
        assert!(
            found
                .iter()
                .all(|fault| fault.owner == Owner::Project(id(1)))
        );
    }
}
