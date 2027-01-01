//! A proposal from its fault to its commit, through the log: what is kept is what is committed.

use std::collections::BTreeMap;

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::stale::Repository;
use hive_analyse::optimizer::tracked::Tracked;
use hive_analyse::optimizer::{Opening, Owner, find};
use hive_analyse::proposals::accept::{Offered, Refusal, accept, offer};
use hive_analyse::proposals::diff::Diff;
use hive_analyse::proposals::draft::{Draft, Edit};
use hive_analyse::proposals::kept::{Checkout, Known, Now, Proposals, State, Unsaid};
use hive_analyse::proposals::plan::{plan, plan_without};
use hive_analyse::proposals::record::{Made, NotRecorded, Proposed, decision, events};
use hive_core::body::BodyRef;
use hive_core::clock::Draw;
use hive_core::cost::Money;
use hive_core::event::analysis::ProposalDecided;
use hive_core::event::{Data, Event};
use hive_core::finding::{ProposalId, ProposalVerdict};
use hive_core::id::{ExternalId, ProjectId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_store::blobs::clean::{Clean, Says};
use hive_store::contract::{
    Blobs as _, Checked, MemoryStore, Sanitizer, Store as _, StoreId, Writer as _, rebuild,
};

use super::world::{Repo, id, instructions, project};

const TEXT: &str =
    "# Shop\n\n- Keep the tests of the shop green.\n- Keep the tests of the shop green.\n- One.\n";

fn at(second: u64) -> Timestamp {
    Timestamp::from_unix_millis(1_900_000_000_000 + second as i64 * 1_000).expect("a time")
}

/// A log in memory, with the draws of a test.
struct Log {
    store: MemoryStore,
    drawn: u8,
    /// The repository that the proposals name from here on.
    names: Option<ExternalId>,
}

/// The one checkout that is at hand, which does not say of which repository it is.
fn one(file: Result<Option<&Now>, Unsaid>) -> Vec<Checkout> {
    let file = file.map(|now| now.cloned());
    let repository = None;
    vec![Checkout { repository, file }]
}

impl Log {
    fn new() -> Self {
        let id = StoreId::new(Draw::given(at(0), [7; 10]));
        Self {
            store: MemoryStore::new(id),
            drawn: 0,
            names: None,
        }
    }

    fn draw(&mut self) -> Draw {
        self.drawn += 1;
        Draw::given(at(0), [self.drawn; 10])
    }

    fn append(&mut self, events: &[Event]) {
        let texts = events
            .iter()
            .map(|event| serde_json::to_string(event).expect("an event is written"));
        self.store
            .append(texts.collect())
            .expect("the store appends");
    }

    /// What is known of the file of the project 2 while it stands so.
    fn known(&self, now: Option<&Now>) -> Known {
        let stand = |_: Option<ProjectId>, path: &str| {
            assert_eq!(path, "AGENTS.md");
            one(Ok(now))
        };
        self.proposals().known(&|body| self.read(body), &stand)
    }

    /// The proposals that a person is shown while the file stands so.
    fn shown(&self, now: &Now) -> Vec<ProposalId> {
        let states = self.states(Ok(Some(now)));
        states.into_iter().map(|(id, _)| id).collect()
    }

    /// The same, each with how it stands.
    fn states(&self, now: Result<Option<&Now>, Unsaid>) -> Vec<(ProposalId, State)> {
        let kept = self.proposals();
        let shown = kept.shown(&|body| self.read(body), &|_, _| one(now));
        let states = shown.iter().map(|one| (one.kept.proposed.id, one.state));
        states.collect()
    }

    fn read(&self, body: &BodyRef) -> Option<String> {
        String::from_utf8(self.store.get(body).ok()?).ok()
    }

    fn proposals(&self) -> Proposals {
        let mut kept = Proposals::default();
        rebuild(&mut kept, &self.store.reader()).expect("the store reads");
        kept
    }

    /// Records a proposal for the faults of the file of an owner, with a saving.
    fn propose(
        &mut self,
        owner: Owner,
        offered: &Offered,
        saving: Option<&str>,
        second: u64,
        sanitizer: &dyn Sanitizer,
    ) -> Result<ProposalId, NotRecorded> {
        let mut layers = [instructions(2, TEXT)];
        layers[0].owner = owner;
        let projects = [project(2, "shop", None)];
        let opening = Opening {
            layers: &layers,
            projects: &projects,
            ..Opening::default()
        };
        let faults = find(&opening);
        let proposed = Proposed {
            opening: &opening,
            faults: faults.iter().collect(),
            owner,
            offered,
            saving: saving.map(|text| Money::from_dollars(text).expect("an amount")),
            reverts: None,
            repository: self.names.clone(),
        };
        let made = Made {
            at: at(second),
            node: id(9),
        };
        let mut draws: Vec<Draw> = (0..8).map(|_| self.draw()).collect();
        let store = &mut self.store;
        let events = events(
            &proposed,
            made,
            sanitizer,
            &mut |body| store.put(body),
            &mut || draws.pop(),
        )?;
        self.append(&events);
        let Some(Data::AnalysisProposalMade(change)) = events.last().map(|event| &event.data)
        else {
            panic!("the last event is the proposal");
        };
        Ok(change.id)
    }

    fn decide(
        &mut self,
        proposal: ProposalId,
        verdict: ProposalVerdict,
        commit: Option<&str>,
        second: u64,
    ) {
        let decided = ProposalDecided {
            proposal,
            verdict,
            commit: commit.map(|commit| ExternalId::from_reported(commit).expect("an id")),
            workspace: None,
        };
        let made = Made {
            at: at(second),
            node: id(9),
        };
        let draw = self.draw();
        let event = decision(decided, id(5), made, draw).expect("a decision");
        self.append(&[event]);
    }
}

/// The diff that the optimizer proposes for the file of a repository.
fn offered(repo: &Repo) -> Offered {
    let layers = [instructions(2, TEXT)];
    let projects = [project(2, "shop", None)];
    let opening = Opening {
        layers: &layers,
        projects: &projects,
        ..Opening::default()
    };
    let faults = find(&opening);
    let planned = plan(&opening, &faults);
    assert_eq!(planned.len(), 1);
    offer(&repo.as_hive(), planned[0].draft.diff(), &Clean).expect("it is offered")
}

/// How the file stands in a repository.
fn now(repo: &Repo) -> Now {
    let said = |args: &[&str]| repo.git(args).trim().to_owned();
    Now {
        version: said(&["rev-parse", "HEAD:AGENTS.md"]),
        branch: Some(said(&["symbolic-ref", "HEAD"])),
        mode: Some("100644".to_owned()),
    }
}

fn shop(word: &str) -> Repo {
    let repo = Repo::new(word);
    repo.write("AGENTS.md", TEXT);
    repo.commit("The shop");
    repo
}

#[test]
fn what_the_log_keeps_is_what_is_committed() {
    let repo = shop("recorded");
    let diff = offered(&repo);
    let mut log = Log::new();
    let owner = Owner::Project(id(2));
    let proposal = log
        .propose(owner, &diff, Some("2.1"), 1, &Clean)
        .expect("it is recorded");

    let kept = log.proposals();
    let open = kept.open();
    assert_eq!(open.len(), 1);
    // The list names its rule and its time, and its findings by their rules and their words.
    let one = kept.one(proposal).expect("it is kept");
    assert_eq!(one.at, at(1));
    let name = |rule: Option<&RuleName>| rule.map(ToString::to_string);
    assert_eq!(name(one.rule).as_deref(), Some("repeated-rule"));
    let found = kept.finding(open[0].findings[0]).expect("its finding");
    assert_eq!(name(found.rule.as_ref()).as_deref(), Some("repeated-rule"));
    let says = found.statement.as_ref().expect("its words");
    assert!(log.store.get(says).is_ok_and(|words| !words.is_empty()));
    assert_eq!((open[0].id, open[0].project), (proposal, Some(id(2))));
    let read = |body: &BodyRef| String::from_utf8(log.store.get(body).ok()?).ok();
    let shown = read(&open[0].diff).expect("the diff is kept");
    let shown = Offered::read(&shown).expect("a diff");
    assert_eq!(shown, diff);
    let known = log.known(Some(&now(&repo)));
    let project = Some(id(2));
    assert!(
        known.has(project, None, diff.diff()),
        "it is not proposed again"
    );
    assert!(
        !known.has(Some(id(3)), None, diff.diff()),
        "in another project"
    );

    let made = accept(&repo.as_hive(), &shown, None, "Shorten AGENTS.md", &Clean)
        .expect("it is committed");
    let file = repo.git(&["show", "HEAD:AGENTS.md"]);
    assert_eq!(
        file,
        "# Shop\n\n- Keep the tests of the shop green.\n- One.\n"
    );
    log.decide(proposal, ProposalVerdict::Accepted, Some(&made.commit), 2);
    let kept = log.proposals();
    assert_eq!(kept.open(), Vec::<&_>::new());
    let decided = kept.one(proposal).and_then(|one| one.decision);
    let commit = decided.and_then(|decision| decision.commit.clone());
    assert_eq!(
        commit.as_ref().map(ExternalId::as_str),
        Some(made.commit.as_str())
    );
}

#[test]
fn the_proposals_stand_by_the_saving_and_the_earlier_decision_counts() {
    let repo = shop("ranked");
    let diff = offered(&repo);
    let mut log = Log::new();
    let owner = Owner::Project(id(2));
    let mut propose = |saving, second| {
        let made = log.propose(owner, &diff, saving, second, &Clean);
        made.expect("it is recorded")
    };
    let (none, small, late, great) = (
        propose(None, 1),
        propose(Some("0.5"), 2),
        propose(Some("0.5"), 3),
        propose(Some("7"), 4),
    );
    let open = |log: &Log| -> Vec<ProposalId> {
        log.proposals().open().iter().map(|one| one.id).collect()
    };
    assert_eq!(open(&log), [great, small, late, none]);
    // Three decisions on one, the earliest in time between the others in the log.
    log.decide(small, ProposalVerdict::Accepted, None, 9);
    log.decide(small, ProposalVerdict::Rejected, None, 8);
    log.decide(small, ProposalVerdict::Accepted, None, 10);
    assert_eq!(open(&log), [great, late, none]);
    let kept = log.proposals();
    let decided = kept.one(small).and_then(|one| one.decision);
    assert_eq!(
        decided.map(|one| one.verdict),
        Some(ProposalVerdict::Rejected)
    );
    // Behind those that wait, the latest decision comes first.
    log.decide(great, ProposalVerdict::Rejected, None, 11);
    let kept = log.proposals();
    let all: Vec<ProposalId> = kept.all().iter().map(|one| one.proposed.id).collect();
    assert_eq!(all, [late, none, great, small]);
}

/// A commit that changes the file elsewhere gives the same change other ids and other lines.
#[test]
fn a_rejected_change_does_not_come_again_when_the_file_changes_elsewhere() {
    let repo = shop("rejected");
    let first = offered(&repo);
    let mut log = Log::new();
    let owner = Owner::Project(id(2));
    let made = log.propose(owner, &first, None, 1, &Clean);
    let proposal = made.expect("it is recorded");
    let known = |log: &Log, diff: &Diff| log.known(None).has(Some(id(2)), None, diff);
    // The same change of the file with one more line above, and of another line.
    let changed = |goes: &str| {
        let text = format!("Above.\n{TEXT}");
        let layer = instructions(2, &text);
        let lines: Vec<&str> = text.lines().collect();
        let line = lines.iter().rposition(|line| *line == goes);
        let line = line.expect("the line");
        let draft = Draft::new(&layer, &[Edit::removes(line..line + 1)]).expect("a draft");
        repo.write("AGENTS.md", &text);
        repo.commit("Above");
        let offered = offer(&repo.as_hive(), draft.diff(), &Clean).expect("it is offered");
        repo.write("AGENTS.md", TEXT);
        repo.commit("As before");
        offered.diff().clone()
    };
    let same = changed("- Keep the tests of the shop green.");
    assert_ne!(&same, first.diff());
    log.decide(proposal, ProposalVerdict::Rejected, None, 2);
    assert!(known(&log, &same));
    assert!(!known(&log, &changed("- One.")));
    let mut accepted = Log::new();
    let made = accepted.propose(owner, &first, None, 1, &Clean);
    accepted.decide(
        made.expect("it is recorded"),
        ProposalVerdict::Accepted,
        None,
        2,
    );
    assert!(!known(&accepted, &same), "it was taken back since");
}

/// Some rules that each stand twice in one list.
fn twice(rules: std::ops::Range<usize>) -> String {
    let rule = |n: usize| format!("- Rule {n} of the shop holds on each day.\n");
    let twice = |n: usize| rule(n).repeat(2) + &format!("- Then {n}.\n");
    rules.map(twice).collect()
}

/// The rules that a pass proposes to say once, for a file without the changes that are known.
fn goes(text: &str, known: &Known) -> (Vec<usize>, Option<Diff>) {
    let layers = [instructions(2, text)];
    let projects = [project(2, "shop", None)];
    let opening = Opening {
        layers: &layers,
        projects: &projects,
        ..Opening::default()
    };
    let planned = plan_without(&opening, &find(&opening), known).pop();
    let diff = planned.map(|planned| planned.draft.diff().clone());
    let swaps = diff.iter().flat_map(Diff::swaps);
    let rules = swaps.map(|swap| {
        assert_eq!((swap.goes.len(), swap.comes.len()), (1, 0));
        let mut words = swap.goes[0].split(' ');
        words.nth(2).and_then(|n| n.parse().ok()).expect("a rule")
    });
    (rules.collect(), diff)
}

/// Who rejects five changes has rejected each of them, and the next pass comes to the sixth.
#[test]
fn a_rejection_holds_for_each_change_and_the_next_ones_come() {
    let repo = Repo::new("rejected-one-by-one");
    let text = twice(0..7);
    repo.write("AGENTS.md", &text);
    repo.commit("Seven rules");
    let (rules, diff) = goes(&text, &Known::default());
    assert_eq!(rules, [0, 1, 2, 3, 4]);
    let diff = offer(&repo.as_hive(), &diff.expect("a change"), &Clean).expect("it is offered");
    let mut log = Log::new();
    let made = log.propose(Owner::Project(id(2)), &diff, None, 1, &Clean);
    // While it waits for the file as it is, the others may be proposed beside it.
    let known = log.known(Some(&now(&repo)));
    assert_eq!(goes(&text, &known).0, [5, 6]);
    log.decide(made.expect("one"), ProposalVerdict::Rejected, None, 2);
    let known = log.known(None);
    assert_eq!(goes(&text, &known).0, [5, 6]);
    assert_eq!(goes(&twice(3..6), &known).0, [5]);
    assert_eq!(goes(&twice(0..5), &known).0, Vec::<usize>::new());
}

/// A proposal that waits for a file that has changed since can only be refused. It is made anew, and the
/// person is shown the new one.
#[test]
fn a_proposal_whose_file_changed_since_is_made_anew() {
    let repo = shop("anew");
    let mut log = Log::new();
    let owner = Owner::Project(id(2));
    let first = offered(&repo);
    let old = log.propose(owner, &first, Some("7"), 1, &Clean);
    let old = old.expect("it is recorded");
    assert_eq!(log.shown(&now(&repo)), [old]);
    repo.write("AGENTS.md", &format!("{TEXT}- Two.\n"));
    repo.commit("Another line");
    let since = now(&repo);
    assert!(!log.known(Some(&since)).has(Some(id(2)), None, first.diff()));
    assert_eq!(log.shown(&since), [], "nobody could accept it");

    let second = offer(&repo.as_hive(), first.diff(), &Clean).expect("it is offered again");
    let new = log.propose(owner, &second, None, 2, &Clean);
    let new = new.expect("it is recorded");
    assert!(log.known(Some(&since)).has(Some(id(2)), None, first.diff()));
    assert_eq!(log.shown(&since), [new], "the new one alone");
    log.decide(new, ProposalVerdict::Rejected, None, 3);
    assert_eq!(log.shown(&since), [new], "the old one does not come back");
    assert_eq!(log.proposals().all().len(), 2, "both stay in the log");
}

/// The commit is made and the process killed before anybody writes the decision. The lock stays, so the
/// person has to find the one proposal that ends it.
#[test]
fn an_acceptance_that_was_stopped_behind_its_commit_stays_in_the_list() {
    let repo = shop("stopped");
    let diff = offered(&repo);
    let mut log = Log::new();
    let made = log.propose(Owner::Project(id(2)), &diff, None, 1, &Clean);
    let made = made.expect("it is recorded");
    assert_eq!(log.states(Ok(Some(&now(&repo)))), [(made, State::Open)]);

    let (index, lock) = (".git/index", ".git/index.lock");
    let old = std::fs::read(repo.root().join(index)).expect("the index");
    let accept = || accept(&repo.as_hive(), &diff, None, "Shorten AGENTS.md", &Clean);
    let first = accept().expect("it is committed");
    // The new index is still the lock, as before the last step.
    std::fs::rename(repo.root().join(index), repo.root().join(lock)).expect("the lock");
    std::fs::write(repo.root().join(index), old).expect("the index");

    let stands = now(&repo);
    assert_eq!(log.states(Ok(Some(&stands))), [(made, State::Begun)]);
    assert!(!log.known(Some(&stands)).has(Some(id(2)), None, diff.diff()));
    let elsewhere = Now {
        branch: Some("refs/heads/side".to_owned()),
        ..stands.clone()
    };
    assert_eq!(log.shown(&elsewhere), [], "on another branch");
    assert_eq!(accept().expect("it goes on"), first, "the same commit");
    assert!(!repo.root().join(lock).exists());
    log.decide(made, ProposalVerdict::Accepted, Some(&first.commit), 2);
    assert_eq!(log.states(Ok(Some(&stands))), [(made, State::Decided)]);
    // Whatever becomes of the file, what is decided stays in the list.
    repo.write("AGENTS.md", "# Shop\n");
    repo.commit("Another text");
    assert_eq!(log.shown(&now(&repo)), [made]);
}

/// The list hides only what is known not to fit.
#[test]
fn a_proposal_of_which_nobody_can_say_how_it_stands_is_shown_as_that() {
    let repo = shop("unsaid");
    let mut log = Log::new();
    let made = log.propose(Owner::Project(id(2)), &offered(&repo), None, 1, &Clean);
    let made = made.expect("it is recorded");
    assert_eq!(log.states(Err(Unsaid)), [(made, State::Unknown)]);
    assert_eq!(log.states(Ok(None)), [], "the file is gone");
    let kept = log.proposals();
    let stand = now(&repo);
    for text in [None, Some("no diff of Hive")] {
        let read = |_: &BodyRef| text.map(ToOwned::to_owned);
        let shown = kept.shown(&read, &|_, _| one(Ok(Some(&stand))));
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].state, State::Unknown, "{text:?}");
    }
}

/// A proposal of a branch that was merged and is gone would else keep its changes from every other.
#[test]
fn a_proposal_holds_on_its_branch_alone() {
    let repo = shop("branches");
    let main = now(&repo);
    repo.git(&["switch", "-q", "-c", "side"]);
    let first = offered(&repo);
    let mut log = Log::new();
    let made = log.propose(Owner::Project(id(2)), &first, None, 1, &Clean);
    let made = made.expect("it is recorded");
    let side = now(&repo);
    assert_eq!(main.version, side.version, "the same file");
    assert!(log.known(Some(&side)).has(Some(id(2)), None, first.diff()));
    assert_eq!(log.shown(&side), [made]);
    assert!(!log.known(Some(&main)).has(Some(id(2)), None, first.diff()));
    assert_eq!(log.shown(&main), []);
    log.decide(made, ProposalVerdict::Rejected, None, 2);
    assert!(log.known(Some(&main)).has(Some(id(2)), None, first.diff()));
}

/// The old one would be there to be rejected, with all of its changes.
#[test]
fn who_makes_one_of_the_changes_by_hand_is_shown_the_rest_alone() {
    let repo = Repo::new("one-by-hand");
    let mut log = Log::new();
    let mut pass = |text: &str, known: &Known, second| {
        let (rules, diff) = goes(text, known);
        let diff = offer(&repo.as_hive(), &diff.expect("a change"), &Clean);
        let diff = diff.expect("it is offered");
        let made = log.propose(Owner::Project(id(2)), &diff, None, second, &Clean);
        (rules, made.expect("it is recorded"))
    };
    let text = twice(0..3);
    repo.write("AGENTS.md", &text);
    repo.commit("Three rules");
    let (rules, _) = pass(&text, &Known::default(), 1);
    assert_eq!(rules, [0, 1, 2]);
    let text =
        twice(0..1).replacen("- Rule 0 of the shop holds on each day.\n", "", 1) + &twice(1..3);
    repo.write("AGENTS.md", &text);
    repo.commit("One by hand");
    let (rules, rest) = pass(&text, &Known::default(), 2);
    assert_eq!(rules, [1, 2]);
    assert_eq!(log.shown(&now(&repo)), [rest]);
}

/// The person's own file is listed in no project, and the rule that found it has none.
#[test]
fn a_proposal_for_the_persons_own_file_is_of_no_project() {
    let repo = shop("own");
    let diff = offered(&repo);
    let mut log = Log::new();
    log.propose(Owner::Person, &diff, None, 1, &Clean)
        .expect("it is recorded");
    let kept = log.proposals();
    assert_eq!(kept.open()[0].project, None);
}

#[test]
fn a_diff_that_the_sanitizer_changes_or_holds_is_not_recorded() {
    let repo = shop("masked");
    let diff = offered(&repo);
    let mut log = Log::new();
    let owner = Owner::Project(id(2));
    let masks = |body: &[u8]| {
        let text = String::from_utf8_lossy(body).replace("green", "[..]");
        Checked::Rewritten(text.into_bytes())
    };
    let refused = log.propose(owner, &diff, None, 1, &Says(masks));
    assert!(
        matches!(refused, Err(NotRecorded::DiffMasked)),
        "{refused:?}"
    );
    let refused = log.propose(owner, &diff, None, 1, &Says(|_| Checked::Held));
    assert!(
        matches!(refused, Err(NotRecorded::Sanitizer(_))),
        "{refused:?}"
    );
    let refused = log.propose(Owner::Node(id(9)), &diff, None, 1, &Clean);
    assert!(matches!(refused, Err(NotRecorded::OfNode)), "{refused:?}");
    assert_eq!(log.proposals(), Proposals::default());
}

/// Two repositories of one project, begun from one template: each holds the same file on the same branch.
fn two() -> [(Repo, ExternalId); 2] {
    ["ours", "theirs"].map(|message| {
        let repo = Repo::new(message);
        repo.write("AGENTS.md", TEXT);
        repo.commit(message);
        let first = repo.as_hive().first_commit().expect("git answers");
        (repo, first.expect("a first commit"))
    })
}

fn checkout(repository: Option<&ExternalId>, file: Option<&Now>) -> Checkout {
    Checkout {
        repository: repository.cloned(),
        file: Ok(file.cloned()),
    }
}

/// Every clone and every worktree says the same, and a shallow clone nothing: the commit that it holds
/// as its oldest is none.
#[test]
fn a_repository_is_told_by_its_first_commit() {
    let repo = Repo::new("told");
    let first = |git: &Git| git.first_commit().expect("git answers");
    assert_eq!(first(&repo.as_hive()), None, "no commit yet");
    repo.write("AGENTS.md", TEXT);
    let begun = repo.commit("The shop");
    repo.git(&["switch", "-q", "--orphan", "other"]);
    repo.write("OTHER.md", "Another history\n");
    repo.commit("Another one");
    repo.git(&["switch", "-q", "main"]);
    let args = [
        "merge",
        "-q",
        "--allow-unrelated-histories",
        "-m",
        "Both",
        "other",
    ];
    repo.git(&args);
    let begun = ExternalId::from_reported(&begun).ok();
    assert_eq!(first(&repo.as_hive()), begun, "a history merged in is none");
    repo.git(&["worktree", "add", "-q", "-b", "side", "../beside"]);
    repo.git(&["clone", "-q", ".", "../cloned"]);
    repo.git(&[
        "clone",
        "-q",
        "--no-local",
        "--depth",
        "1",
        ".",
        "../shallow",
    ]);
    assert_eq!(first(&Git::new(repo.beside("beside"))), begun);
    assert_eq!(first(&Git::new(repo.beside("cloned"))), begun);
    assert_eq!(first(&Git::new(repo.beside("shallow"))), None);
    // What a file named as the last commit holds, or one that gives a commit other parents, says nothing.
    repo.write(".git/info/grafts", &repo.git(&["rev-parse", "HEAD"]));
    repo.name_a_file_head();
    assert_eq!(first(&repo.as_hive()), begun);
    let said = repo.as_hive().run(&["rev-list", "HEAD", "--"], b"");
    let said = said.expect("git runs").stderr;
    assert!(said.is_empty(), "{}", String::from_utf8_lossy(&said));
}

/// A repository whose history does not read, or has a file by the name of the last commit, is still
/// another one than that which the proposal names.
#[test]
fn a_repository_that_cannot_be_asked_gets_no_commit() {
    let [(ours, our), (theirs, their)] = two();
    let diff = offered(&ours);
    let refused = || {
        let before = theirs.git(&["rev-parse", "HEAD", "--"]);
        let git = theirs.as_hive();
        let answer = accept(&git, &diff, Some(&our), "Shorten AGENTS.md", &Clean);
        assert_eq!(theirs.git(&["rev-parse", "HEAD", "--"]), before);
        answer.expect_err("it is the other one")
    };
    theirs.write("OTHER.md", "A second file\n");
    theirs.commit("A second one");
    theirs.name_a_file_head();
    assert_eq!(refused(), Refusal::OtherRepository);
    let (folder, name) = their.as_str().split_at(2);
    let object = theirs.root().join(".git/objects").join(folder).join(name);
    std::fs::rename(object, theirs.beside("gone")).expect("the first commit goes");
    let answer = refused();
    assert!(matches!(answer, Refusal::Git(_)), "{answer:?}");
    let not = Tracked::new(&theirs.as_hive()).map(|_| ());
    assert!(not.is_err(), "no proposal is made there that names none");
}

/// The folder is moved away and the other repository into its place, after the first look at it.
#[cfg(unix)]
#[test]
fn a_repository_that_takes_the_place_of_another_gets_no_commit() {
    for (command, nth) in [("config", 1), ("symbolic-ref", 1), ("commit-tree", 1)] {
        let [(ours, our), (theirs, _)] = two();
        let diff = offered(&ours);
        let (here, there) = (ours.root(), theirs.root());
        let (here, there) = (here.display(), there.display());
        let does = format!("mv '{here}' '{here}.away'; mv '{there}' '{here}'; cd '{here}'");
        let git = ours.as_hive_while(command, nth, &does);
        let answer = accept(&git, &diff, Some(&our), "Shorten AGENTS.md", &Clean);
        assert!(answer.is_err(), "{command}: {answer:?}");
        assert_eq!(ours.git(&["log", "--format=%s"]), "theirs\n", "{command}");
        assert_eq!(ours.git(&["status", "--porcelain"]), "", "{command}");
    }
}

/// Without the name the diff would be committed to either, since each holds its file.
#[test]
fn a_proposal_is_committed_to_the_repository_that_it_names_alone() {
    let [(ours, our), (theirs, their)] = two();
    assert_ne!(our, their);
    let diff = offered(&ours);
    assert_eq!(diff, offered(&theirs), "the same file");
    ours.git(&[
        "clone",
        "-q",
        "--no-local",
        "--depth",
        "1",
        ".",
        "../shallow",
    ]);
    let shallow = Git::new(ours.beside("shallow"))
        .with("GIT_CONFIG_GLOBAL", ours.beside("settings"))
        .with("GIT_CONFIG_NOSYSTEM", "1");
    let accept = |git: &Git, named| accept(git, &diff, named, "Shorten AGENTS.md", &Clean);
    let before = theirs.git(&["rev-parse", "HEAD"]);
    let refused = accept(&theirs.as_hive(), Some(&our));
    assert_eq!(refused.err(), Some(Refusal::OtherRepository));
    assert_eq!(theirs.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(theirs.git(&["status", "--porcelain"]), "");
    accept(&ours.as_hive(), Some(&our)).expect("it is committed");
    // One of the two does not say which it is, and the file decides.
    accept(&shallow, Some(&our)).expect("a shallow clone");
    accept(&theirs.as_hive(), None).expect("a proposal that names none");
}

/// What was rejected in one repository may be proposed in another. Where the proposal or the checkout
/// cannot say which it is, the rejection holds.
#[test]
fn a_rejection_holds_in_the_repository_that_it_names() {
    let [(ours, our), (theirs, their)] = two();
    let diff = offered(&ours);
    let known = |names: Option<&ExternalId>| {
        let mut log = Log::new();
        log.names = names.cloned();
        let made = log.propose(Owner::Project(id(2)), &diff, None, 1, &Clean);
        let made = made.expect("it is recorded");
        let named = log
            .proposals()
            .one(made)
            .and_then(|one| one.proposed.repository.clone());
        assert_eq!(named.as_ref(), names, "the log names it");
        log.decide(made, ProposalVerdict::Rejected, None, 2);
        log.known(None)
    };
    let (named, unnamed) = (known(Some(&our)), known(None));
    for (repository, is) in [(Some(&our), true), (Some(&their), false), (None, true)] {
        assert_eq!(named.has(Some(id(2)), repository, diff.diff()), is);
        assert!(unnamed.has(Some(id(2)), repository, diff.diff()));
    }
    // A pass asks for the repository in which each file lies.
    for (repo, planned) in [(&ours, 0), (&theirs, 1)] {
        let tracked = Tracked::new(&repo.as_hive()).expect("a repository");
        let (layers, projects) = ([instructions(2, TEXT)], [project(2, "shop", None)]);
        let opening = Opening {
            layers: &layers,
            projects: &projects,
            repositories: BTreeMap::from([((id(2), None), &tracked as &dyn Repository)]),
            ..Opening::default()
        };
        let made = plan_without(&opening, &find(&opening), &named);
        assert_eq!(made.len(), planned);
    }
}

/// How the file stands is asked of the repository that the proposal names.
#[test]
fn a_proposal_that_waits_stands_as_its_own_repository_does() {
    let [(ours, our), (_theirs, their)] = two();
    let diff = offered(&ours);
    let was = now(&ours);
    let is = Now {
        version: diff.diff().objects.as_ref().expect("objects").is.clone(),
        ..was.clone()
    };
    let side = Now {
        branch: Some("refs/heads/side".to_owned()),
        ..was.clone()
    };
    let [was_runs, is_runs] = [&was, &is].map(|one| Now {
        mode: Some("100755".to_owned()),
        ..one.clone()
    });
    let unsaid = |repository: Option<&ExternalId>| Checkout {
        file: Err(Unsaid),
        ..checkout(repository, None)
    };
    let (open, begun, unknown) = (Some(State::Open), Some(State::Begun), Some(State::Unknown));
    let (our, their) = (Some(&our), Some(&their));
    let of = |repository, file| checkout(repository, Some(file));
    // The checkouts at hand, how the proposal stands, and in which of the two repositories it is known.
    let named = [
        (vec![of(our, &was), of(their, &side)], open, [true, false]),
        (vec![of(their, &was), of(our, &side)], None, [false, false]),
        (vec![of(our, &side), of(our, &was)], open, [true, false]),
        (vec![of(our, &is), of(their, &was)], begun, [false, false]),
        (vec![unsaid(our), of(our, &was)], open, [true, false]),
        (vec![unsaid(our), of(our, &side)], unknown, [false, false]),
        (vec![of(their, &was)], unknown, [false, false]),
        (vec![], unknown, [false, false]),
        (vec![unsaid(our)], unknown, [false, false]),
        (vec![checkout(our, None)], None, [false, false]),
        (vec![of(our, &was_runs)], None, [false, false]),
        (vec![of(our, &is_runs)], None, [false, false]),
        (vec![of(None, &was)], open, [true, false]),
        (vec![of(None, &side)], unknown, [false, false]),
        (vec![of(None, &side), of(our, &side)], None, [false, false]),
    ];
    let unnamed = [
        (vec![of(our, &was), of(their, &side)], open, [true, true]),
        (vec![of(our, &was), of(their, &was)], unknown, [true, true]),
        (vec![of(our, &was), of(their, &is)], unknown, [true, true]),
        (vec![of(None, &was), of(None, &was)], unknown, [true, true]),
        (vec![of(our, &side), of(our, &was)], open, [true, true]),
        (vec![of(our, &was), of(our, &is)], open, [true, true]),
        (vec![of(our, &side), of(their, &side)], None, [false, false]),
        (vec![of(our, &side), unsaid(their)], unknown, [false, false]),
        (vec![], unknown, [false, false]),
    ];
    for (names, cases) in [(our, &named[..]), (None, &unnamed[..])] {
        let mut log = Log::new();
        log.names = names.cloned();
        let made = log.propose(Owner::Project(id(2)), &diff, None, 1, &Clean);
        made.expect("it is recorded");
        let kept = log.proposals();
        let read = |body: &BodyRef| log.read(body);
        for (at, (all, state, known)) in cases.iter().enumerate() {
            let stand = |_: Option<ProjectId>, _: &str| all.clone();
            let shown = kept.shown(&read, &stand);
            let shown = shown.first().map(|one| one.state);
            assert_eq!(shown, *state, "{at} of {names:?}: {all:?}");
            let changes = kept.known(&read, &stand);
            let is = [our, their].map(|of| changes.has(Some(id(2)), of, diff.diff()));
            assert_eq!(is, *known, "{at} of {names:?}: {all:?}");
        }
    }
}
