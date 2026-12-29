//! What a reading tells as known. Each of its answers is a [`Known`], and [`Known::of`] alone makes one, out of what a walk, a
//! question at its end or a search came to ([`Came`]). So nobody knows what lies there wherever this table does not say why:
//!
//! | It came to | It is told | It is known because |
//! |---|---|---|
//! | what stands there | what the disk said | the disk said it |
//! | nothing | that nothing is there | a walk ended below a folder that stands and to which each link on the way leads, also at the end of the reading |
//! | a refusal of the system | that refusal | the system tells everybody the same |
//! | a link of a repository, or a name in a file, that leads out of its reach | that it leads elsewhere | the rule says so (`world/way.rs`), whatever is there |
//! | a folder with its checkout | both | a walk behind the search ends at the folder again |
//! | a folder without a checkout | the folder | that walk went on by the files of git, to one of the ends above |
//! | what the system alone goes through, or whose keeper nobody can see ([`End::Unseen`]) | nothing: nobody knows | |
//!
//! Where no answer comes at all, a walk and a question have no end but an error, and nobody knows either. [`Why`] says which of
//! the two it is. Of a folder that a session reports it is not known either where a link leads elsewhere, as nobody follows it
//! by this rule: the search of the ingest says where that one lies ([`Reported`](super::super::asked::Reported)).

use hive_store::ingest::places::Resolution;

use super::super::asked::{Answer, Question, Refused, Why};
use super::disk::Here;
use super::{ELSEWHERE, elsewhere};

/// Where a walk ended. Where no answer came, it has no end.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in super::super) enum End {
    /// Here, and whether a link led there.
    At(Here, bool),
    /// At nothing, below this folder.
    Nothing(Here),
    /// At a name of which the system says that nobody may look at it, or that no way leads through it.
    Refused(Refused),
    /// At a link of a repository or at a name in a file that may not be followed, by the rule and not by what is there.
    Elsewhere,
    /// At what nobody can judge, for this reason. The system may go on there.
    Unseen(&'static str),
}

impl End {
    /// The folder that must stand still at the end of the reading for this end to be one.
    ///
    /// # Errors
    ///
    /// Where nobody knows what is there.
    pub(super) fn rests(self) -> Result<Option<Here>, Why> {
        match self {
            Self::At(here, _) | Self::Nothing(here) => Ok(Some(here)),
            Self::Refused(_) | Self::Elsewhere => Ok(None),
            Self::Unseen(why) => Err(Why::unjudged(why)),
        }
    }
}

/// To what a walk, a question at its end or a search came (the module doc).
pub(super) enum Came {
    /// The disk said this. Where it is that something is not there, a folder must stand still for it.
    Said(Answer, Option<Here>),
    /// The walk ended before what was asked for.
    Ended(End),
    /// The ingest found this folder and no checkout. A walk by the files of git behind that search ended so.
    Without(Resolution, End),
}

/// An answer that is known, with the folder that must stand still at the end of the reading for it to be one.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in super::super) struct Known {
    answer: Answer,
    rests: Option<Here>,
}

impl Known {
    /// What is known of a question that came to this.
    ///
    /// # Errors
    ///
    /// Where nobody knows it.
    pub(super) fn of(question: &Question, came: Came) -> Result<Self, Why> {
        let (answer, rests) = match came {
            Came::Said(answer, rests) => (answer, rests),
            Came::Without(given, end) => (Answer::Resolution(given), end.rests()?),
            Came::Ended(End::Elsewhere) if matches!(question, Question::Reported(_)) => {
                return Err(Why::unjudged(ELSEWHERE));
            }
            Came::Ended(end) => {
                let answer = match &end {
                    End::Refused(refused) => Answer::refused(question, refused.clone()),
                    End::Elsewhere => Answer::refused(question, elsewhere()),
                    _ => Answer::nothing(question),
                };
                (answer, end.rests()?)
            }
        };
        Ok(Self { answer, rests })
    }

    /// The answer, and the folder that must stand still.
    pub(in super::super) fn told(self) -> (Answer, Option<Here>) {
        (self.answer, self.rests)
    }
}
