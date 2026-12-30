//! The five kinds of fault that need a model: the form of the question, the place where a worker
//! would be asked, and what of its answer counts.
//!
//! Nothing asks a model yet. [`Worker`] is the seam, and [`Nobody`] is what stands in it.
//!
//! A question is about the layers of one project's sessions, and never holds the person's own file
//! or one of a node: a proposal for the person's own file comes from no agent, so no agent is asked
//! about it. An answer is a claim about lines, and it counts only where it quotes them as they
//! stand, so what a model made up of a text that is not there goes no further.

use hive_core::id::ProjectId;

use super::{Kind, Layer, Opening, Owner, Place};

/// What a worker is asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Question<'a> {
    /// The project whose sessions carry the layers.
    pub project: ProjectId,
    /// The kinds to look for, each of which needs a model.
    pub kinds: Vec<Kind>,
    /// The layers, each with its place in [`Opening::layers`].
    pub layers: Vec<(usize, &'a Layer)>,
}

impl<'a> Question<'a> {
    /// The question about the layers of a project and of those above it, `None` where no kind needs
    /// a model or no layer is there to read.
    pub fn new(opening: &Opening<'a>, project: ProjectId, kinds: &[Kind]) -> Option<Self> {
        let within = opening.within_seal(project);
        let layers = opening.layers.iter().enumerate();
        let layers: Vec<_> = layers
            .filter(|(_, layer)| match layer.owner {
                Owner::Project(of) => within.contains(&of),
                Owner::Person | Owner::Node(_) => false,
            })
            .collect();
        let kinds: Vec<Kind> = Kind::ALL
            .into_iter()
            .filter(|kind| !kind.by_code() && kinds.contains(kind))
            .collect();
        (!kinds.is_empty() && !layers.is_empty()).then_some(Self {
            project,
            kinds,
            layers,
        })
    }
}

/// Lines of a layer as a worker names them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Quoted {
    /// Where they stand.
    pub place: Place,
    /// What stands there, word for word.
    pub text: String,
}

/// One claim of a worker.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Claim {
    /// The kind of the fault.
    pub kind: Kind,
    /// The lines that are at fault.
    pub at: Quoted,
    /// The lines that they contradict: for a contradiction, and for no other kind.
    pub against: Option<Quoted>,
    /// Why, in the worker's words.
    pub why: String,
}

/// Why no worker answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotAsked {
    /// This build asks none.
    Nobody,
}

/// Who is asked.
pub trait Worker {
    /// What it claims about the layers of a question.
    fn ask(&self, question: &Question<'_>) -> Result<Vec<Claim>, NotAsked>;
}

/// The worker of a build that asks no model.
#[derive(Clone, Copy, Debug)]
pub struct Nobody;

impl Worker for Nobody {
    fn ask(&self, _: &Question<'_>) -> Result<Vec<Claim>, NotAsked> {
        Err(NotAsked::Nobody)
    }
}

/// What came of a question.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Answered {
    /// The claims that count.
    pub claims: Vec<Claim>,
    /// How many did not.
    pub left_out: usize,
}

/// Asks a worker, and leaves out each claim of a kind that was not asked for, about a layer that was
/// not shown, or that does not quote what stands there.
pub fn ask(worker: &dyn Worker, question: &Question<'_>) -> Result<Answered, NotAsked> {
    let said = worker.ask(question)?;
    let all = said.len();
    let claims: Vec<Claim> = said
        .into_iter()
        .filter(|claim| {
            let needs_two = claim.kind == Kind::Contradiction;
            let other = claim.against.as_ref();
            question.kinds.contains(&claim.kind)
                && stands(question, &claim.at)
                && needs_two == other.is_some()
                && other
                    .is_none_or(|other| stands(question, other) && other.place != claim.at.place)
        })
        .collect();
    Ok(Answered {
        left_out: all - claims.len(),
        claims,
    })
}

/// Whether the quoted lines were shown and stand as they are quoted, the blanks around each and
/// around the whole left out.
fn stands(question: &Question<'_>, quoted: &Quoted) -> bool {
    let lines = quoted.place.lines();
    let shown = question
        .layers
        .iter()
        .find(|(at, _)| *at == quoted.place.layer);
    let Some((_, layer)) = shown.filter(|(_, layer)| lines.end <= layer.text.lines().len()) else {
        return false;
    };
    let there: Vec<&str> = lines.map(|at| layer.text.line(at).trim()).collect();
    let said: Vec<&str> = quoted.text.trim().lines().map(str::trim).collect();
    !said.is_empty() && there == said
}

#[cfg(test)]
mod tests {
    use super::super::tests::{id, layer, project};
    use super::*;

    /// A worker that says what a test gives it.
    struct Says(Vec<Claim>);

    impl Worker for Says {
        fn ask(&self, _: &Question<'_>) -> Result<Vec<Claim>, NotAsked> {
            Ok(self.0.clone())
        }
    }

    fn quoted(layer: usize, lines: std::ops::Range<usize>, text: &str) -> Quoted {
        Quoted {
            place: Place::new(layer, lines),
            text: text.to_owned(),
        }
    }

    fn claim(kind: Kind, at: Quoted, against: Option<Quoted>) -> Claim {
        Claim {
            kind,
            at,
            against,
            why: "It is so.".to_owned(),
        }
    }

    fn layers() -> Vec<Layer> {
        vec![
            layer(Owner::Person, "- Answer in short.\n"),
            layer(Owner::Node(id(9)), "- The disk is small.\n"),
            layer(Owner::Project(id(1)), "# Top\n\n- Use tabs.\n"),
            layer(
                Owner::Project(id(2)),
                "- Use blanks.\n- In March\n  we tried tabs.\n",
            ),
            layer(Owner::Project(id(3)), "- Ship it.\n"),
        ]
    }

    #[test]
    fn a_question_holds_the_layers_of_the_project_and_none_of_the_person() {
        let layers = layers();
        let projects = [
            project(1, None, false),
            project(2, Some(1), false),
            project(3, Some(1), true),
        ];
        let shown = |projects: &[_], of, kinds: &[Kind]| {
            let opening = Opening {
                layers: &layers,
                projects,
                ..Opening::default()
            };
            Question::new(&opening, id(of), kinds).map(|one| {
                (
                    one.kinds,
                    one.layers.iter().map(|(at, _)| *at).collect::<Vec<_>>(),
                )
            })
        };
        let asked = [Kind::History, Kind::Stale, Kind::Contradiction];
        let kept = vec![Kind::Contradiction, Kind::History];
        assert_eq!(
            shown(&projects, 2, &asked),
            Some((kept.clone(), vec![2, 3]))
        );
        assert_eq!(
            shown(&projects, 3, &asked),
            Some((kept.clone(), vec![4])),
            "sealed"
        );
        assert_eq!(shown(&projects, 2, &[Kind::Stale]), None, "code finds it");
        assert_eq!(shown(&projects, 7, &asked), None, "no layer");
        let sealed = [project(1, None, false), project(2, Some(1), true)];
        assert_eq!(shown(&sealed, 2, &asked), Some((kept, vec![3])));
    }

    #[test]
    fn a_claim_counts_where_it_quotes_what_was_shown() {
        let layers = layers();
        let projects = [project(1, None, false), project(2, Some(1), false)];
        let opening = Opening {
            layers: &layers,
            projects: &projects,
            ..Opening::default()
        };
        let kinds = [Kind::Contradiction, Kind::History];
        let question = Question::new(&opening, id(2), &kinds).expect("a question");
        assert_eq!(ask(&Nobody, &question), Err(NotAsked::Nobody));

        let tabs = || quoted(2, 2..3, "- Use tabs.");
        let blanks = || quoted(3, 0..1, "- Use blanks.");
        let march = || quoted(3, 1..3, "- In March\nwe tried tabs.\n");
        let good = vec![
            claim(Kind::Contradiction, blanks(), Some(tabs())),
            claim(Kind::History, march(), None),
        ];
        let bad = [
            claim(Kind::Dated, march(), None),
            claim(Kind::Contradiction, blanks(), None),
            claim(Kind::Contradiction, blanks(), Some(blanks())),
            claim(
                Kind::Contradiction,
                blanks(),
                Some(quoted(2, 2..3, "- Use tab.")),
            ),
            claim(Kind::History, march(), Some(tabs())),
            claim(
                Kind::History,
                quoted(3, 1..2, "- In March\nwe tried tabs."),
                None,
            ),
            claim(Kind::History, quoted(3, 1..9, "- In March"), None),
            claim(Kind::History, quoted(3, 1..1, ""), None),
            claim(Kind::History, quoted(2, 1..2, ""), None),
            claim(Kind::History, quoted(0, 0..1, "- Answer in short."), None),
        ];
        let all = [&bad[..], &good[..]].concat();
        let answered = ask(&Says(all), &question).expect("it answers");
        assert_eq!(answered.claims, good);
        assert_eq!(answered.left_out, bad.len());
    }
}
