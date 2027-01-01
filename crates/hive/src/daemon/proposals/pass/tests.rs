//! The pass over a repository on the disk and a log in memory.

use std::path::Path;

use hive_analyse::optimizer::git::Git;
use hive_analyse::proposals::kept::State;
use hive_analyse::proposals::record::decision;
use hive_core::event::analysis::ProposalDecided;
use hive_core::finding::{ProposalVerdict, ProposedChange};
use hive_core::id::{NodeId, PersonId};
use hive_core::time::Timestamp;
use hive_store::blobs::clean::Clean;
use hive_store::contract::{Blobs as _, MemoryStore, Store as _, StoreId, Writer as _, rebuild};

use super::*;
use crate::daemon::proposals::testing::Desk;

fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_900_000_000_000 + second * 1_000).expect("a time")
}

/// A log in memory.
struct Log {
    store: MemoryStore,
    drawn: u8,
}

impl Log {
    fn new() -> Self {
        Self {
            store: MemoryStore::new(StoreId::new(Draw::given(at(0), [250; 10]))),
            drawn: 0,
        }
    }

    fn append(&mut self, events: &[Event]) {
        let texts = events
            .iter()
            .map(|event| serde_json::to_string(event).expect("an event is written"));
        self.store
            .append(texts.collect())
            .expect("the store appends");
    }

    fn read(&self, body: &BodyRef) -> Option<String> {
        String::from_utf8(self.store.get(body).ok()?).ok()
    }

    /// The changes that the log holds, each with its diff.
    fn held(&self) -> Vec<(ProposedChange, String)> {
        let mut kept = Proposals::default();
        rebuild(&mut kept, &self.store.reader()).expect("the store reads");
        let all = kept.all().into_iter();
        all.map(|one| {
            let diff = self.read(&one.proposed.diff).expect("the diff is kept");
            (one.proposed.clone(), diff)
        })
        .collect()
    }

    /// One pass over the first repository of the desk: how many proposals it made, and what it told.
    fn pass(&mut self, desk: &Desk, loads: &[Load]) -> (usize, Vec<String>) {
        self.pass_over(desk, &["shop"], loads)
    }

    /// The same over these checkouts.
    fn pass_over(&mut self, desk: &Desk, all: &[&str], loads: &[Load]) -> (usize, Vec<String>) {
        self.pass_by(&|folder| desk.as_hive(folder), desk, all, loads)
    }

    /// The same, asking `git`.
    fn pass_by(
        &mut self,
        git: &dyn Fn(&Path) -> Git,
        desk: &Desk,
        all: &[&str],
        loads: &[Load],
    ) -> (usize, Vec<String>) {
        let (home, harness) = (desk.at("home"), desk.at("harness"));
        let around = Around {
            home: &home,
            harness: Some(&harness),
            sanitizer: &Clean,
            git,
        };
        let mut kept = Proposals::default();
        rebuild(&mut kept, &self.store.reader()).expect("the store reads");
        let all: Vec<_> = all.iter().map(|one| (desk.at(one), None)).collect();
        let looked = Looked::of(&around, &all);
        let read = |body: &BodyRef| self.read(body);
        let prepared = Prepared::of(looked, &around, &kept, &read, loads);
        let made = Made {
            at: at(1),
            node: Draw::given(at(0), [251; 10]).id(NodeId::new),
        };
        let (store, drawn) = (&mut self.store, &mut self.drawn);
        let (events, more) = prepared
            .events(
                made,
                around.sanitizer,
                &mut |body| store.put(body),
                &mut || {
                    *drawn += 1;
                    Some(Draw::given(at(0), [*drawn; 10]))
                },
            )
            .expect("the store takes the bodies");
        self.append(&events);
        let mut not = prepared.not.clone();
        not.extend(more);
        (prepared.len(), not)
    }

    fn reject(&mut self, change: &ProposedChange) {
        let decided = ProposalDecided {
            proposal: change.id,
            verdict: ProposalVerdict::Rejected,
            commit: None,
            workspace: None,
        };
        let made = Made {
            at: at(2),
            node: Draw::given(at(0), [251; 10]).id(NodeId::new),
        };
        let person = Draw::given(at(0), [252; 10]).id(PersonId::new);
        let event = decision(decided, person, made, Draw::given(at(0), [253; 10]));
        self.append(&[event.expect("a decision")]);
    }
}

/// A repository whose file names one that was renamed, and says one thing twice.
fn seeded() -> Desk {
    let desk = Desk::new();
    desk.write("shop/src/list.rs", "pub fn sort() {}\n");
    desk.write(
        "shop/AGENTS.md",
        "# Shop\n\n- Read `src/list.rs` before you sort the items.\n- Say what you ran.\n",
    );
    desk.commit();
    desk.git(&["mv", "src/list.rs", "src/items.rs"]);
    desk.commit();
    desk
}

#[test]
fn a_pass_records_each_proposal_once_and_changes_no_file() {
    let (desk, mut log) = (seeded(), Log::new());
    let before = (
        desk.git(&["rev-parse", "HEAD"]),
        desk.git(&["count-objects", "-v"]),
    );
    assert_eq!(log.pass(&desk, &[]), (1, vec![]));
    let held = log.held();
    let [(change, diff)] = held.as_slice() else {
        panic!("one proposal: {held:?}");
    };
    assert!(
        diff.contains("+- Read `src/items.rs` before you sort the items."),
        "{diff}"
    );
    assert_eq!(change.saving_per_day, None, "no request is known");
    assert_eq!(
        (
            desk.git(&["rev-parse", "HEAD"]),
            desk.git(&["count-objects", "-v"])
        ),
        before,
        "no commit and no object is made"
    );
    assert_eq!(desk.git(&["status", "--porcelain"]), "");
    // The one that waits is not made again, by this pass or after a commit elsewhere.
    assert_eq!(log.pass(&desk, &[]), (0, vec![]));
    desk.write("shop/notes.txt", "Notes.\n");
    desk.commit();
    assert_eq!(log.pass(&desk, &[]), (0, vec![]));
    assert_eq!(log.held().len(), 1);
}

#[test]
fn what_was_rejected_stays_so_and_a_file_that_changed_gives_a_new_proposal() {
    let (desk, mut log) = (seeded(), Log::new());
    assert_eq!(log.pass(&desk, &[]).0, 1);
    // The file changes elsewhere: the one that waits can be accepted no more, and one for the file as it
    // stands takes its place.
    let text = std::fs::read_to_string(desk.at("shop/AGENTS.md")).expect("the file");
    desk.write("shop/AGENTS.md", &format!("{text}- Ask first.\n"));
    desk.commit();
    assert_eq!(log.pass(&desk, &[]).0, 1);
    let held = log.held();
    assert_eq!(held.len(), 2);
    // Rejected, it does not come again, whatever changes beside it.
    log.reject(&held[1].0);
    desk.write(
        "shop/AGENTS.md",
        &format!("{text}- Ask first.\n- Ask twice.\n"),
    );
    desk.commit();
    assert_eq!(log.pass(&desk, &[]), (0, vec![]));
}

/// A file that somebody is editing is left alone, and the pass says so.
#[test]
fn a_file_that_is_edited_is_told_and_not_proposed() {
    let (desk, mut log) = (seeded(), Log::new());
    let text = std::fs::read_to_string(desk.at("shop/AGENTS.md")).expect("the file");
    desk.write("shop/AGENTS.md", &format!("{text}- Ask first.\n"));
    let (made, not) = log.pass(&desk, &[]);
    assert_eq!(made, 0);
    assert!(
        not.len() == 1 && not[0].starts_with("AGENTS.md in the repository shop: "),
        "{not:?}"
    );
    assert!(log.held().is_empty());
}

/// A copy in the person's own file is a proposal of no project, with what it saves for the sessions of
/// every project.
#[test]
fn a_copy_in_the_persons_own_file_is_a_proposal_with_its_saving() {
    let (desk, mut log) = (Desk::new(), Log::new());
    desk.write("shop/AGENTS.md", "# Shop\n");
    desk.commit();
    let rule = "- Ask before you delete a file that is not yours.\n";
    desk.write("harness/CLAUDE.md", &format!("# Mine\n\n{rule}{rule}"));
    let loads = [Load {
        project: "019a3c00-0000-7000-8000-000000000006"
            .parse()
            .expect("an id"),
        reads: 1_000_000,
        read: Money::from_dollars("1").expect("an amount"),
        writes: 0,
        written: Money::from_dollars("1").expect("an amount"),
    }];
    assert_eq!(log.pass(&desk, &loads), (1, vec![]));
    let held = log.held();
    let (change, diff) = &held[0];
    assert_eq!(change.project, None);
    assert!(diff.contains(&format!("-{rule}")), "{diff}");
    // Fifty bytes are twelve tokens, sent a million times at a dollar for a million.
    let dollars = Money::from_dollars("12").expect("an amount");
    assert_eq!((rule.len(), change.saving_per_day), (50, Some(dollars)));
    let own = std::fs::read_to_string(desk.at("harness/CLAUDE.md")).expect("the file");
    assert_eq!(own.matches(rule).count(), 2, "the file stays as it is");
    assert_eq!(log.pass(&desk, &loads), (0, vec![]), "it waits already");
    // Once the file is another one, the one that waits is past accepting, and a new one takes its place.
    desk.write("harness/CLAUDE.md", &format!("# Mine too\n\n{rule}{rule}"));
    assert_eq!(log.pass(&desk, &loads), (1, vec![]));
}

/// A repository beside the first, of the same project and with the same file.
fn beside(desk: &Desk, folder: &str) {
    let project = std::fs::read_to_string(desk.at("shop/.hive/project.toml")).expect("it reads");
    desk.write(&format!("{folder}/.hive/project.toml"), &project);
    desk.write(&format!("{folder}/src/list.rs"), "pub fn sort() {}\n");
    let text = std::fs::read_to_string(desk.at("shop/AGENTS.md")).expect("the file");
    desk.write(&format!("{folder}/AGENTS.md"), &text);
    let git = |args: &[&str]| desk.git_in(folder, args);
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", folder]);
    git(&["mv", "src/list.rs", "src/items.rs"]);
    git(&["commit", "-q", "-m", "Another name"]);
}

/// Two repositories of one project hold the same file. Each gets a proposal that names it, and what is
/// rejected in one waits on in the other.
#[test]
fn each_repository_of_a_project_has_proposals_of_its_own() {
    let (desk, mut log) = (seeded(), Log::new());
    beside(&desk, "pages");
    let all = ["shop", "pages"];
    assert_eq!(log.pass_over(&desk, &all, &[]), (2, vec![]));
    let held = log.held();
    let first = |folder: &str| {
        let git = desk.as_hive(&desk.at(folder));
        git.first_commit().expect("git answers")
    };
    let named: Vec<_> = held.iter().map(|(one, _)| one.repository.clone()).collect();
    assert_eq!(named.len(), 2);
    assert!(named.contains(&first("shop")) && named.contains(&first("pages")));
    assert_ne!(named[0], named[1]);
    log.reject(&held[0].0);
    assert_eq!(log.pass_over(&desk, &all, &[]), (0, vec![]));
}

/// A proposal that waits for another checkout of the repository is known as well, and that one is not looked
/// through a second time.
#[test]
fn what_waits_in_another_checkout_is_not_proposed_again() {
    let (desk, mut log) = (seeded(), Log::new());
    desk.git(&["worktree", "add", "-q", "-b", "beside", "../beside"]);
    // Made of the branch of the worktree.
    assert_eq!(log.pass_over(&desk, &["beside"], &[]).0, 1);
    let (made, not) = log.pass_over(&desk, &["shop", "beside"], &[]);
    assert_eq!(made, 0, "it waits already");
    let [not] = not.as_slice() else {
        panic!("one line: {not:?}");
    };
    assert!(not.contains("another checkout of its repository"), "{not}");
    // Where that worktree is not given, nobody can accept it here, so the change is proposed here.
    assert_eq!(log.pass(&desk, &[]).0, 1);
}

/// Git would take the whole file for changed, so the person would be shown what cannot be accepted.
#[test]
fn a_file_with_ends_of_both_sorts_is_told_and_not_proposed() {
    let (desk, mut log) = (seeded(), Log::new());
    let text = std::fs::read_to_string(desk.at("shop/AGENTS.md")).expect("the file");
    desk.write("shop/AGENTS.md", &text.replacen('\n', "\r\n", 1));
    let (made, not) = log.pass(&desk, &[]);
    assert_eq!(made, 0);
    let said = "AGENTS.md in the repository shop: some of its lines end in CR LF";
    assert!(not.len() == 1 && not[0].starts_with(said), "{not:?}");
}

/// A pass for which git gave less than was asked tells that more may be wrong.
#[test]
fn a_pass_that_git_cut_short_says_so() {
    let (desk, mut log) = (seeded(), Log::new());
    let short = |folder: &Path| desk.as_hive(folder).reads_at_most(1);
    let (_, not) = log.pass_by(&short, &desk, &["shop"], &[]);
    let said = "Git was asked too much or was too slow";
    assert!(not.iter().any(|line| line.starts_with(said)), "{not:?}");
}

/// A checkout in which git gives no answer says nothing of a proposal that waits there: it is not taken for
/// one that nobody can accept, though the file is another one in each checkout that reads.
#[test]
fn a_checkout_that_does_not_read_leaves_what_waits_as_it_is() {
    let (desk, mut log) = (seeded(), Log::new());
    assert_eq!(log.pass(&desk, &[]).0, 1);
    desk.git(&["clone", "-q", ".", "../copy"]);
    desk.write("copy/AGENTS.md", "# Another shop\n");
    desk.git_in("copy", &["commit", "-q", "-a", "-m", "Another file"]);
    let git = desk.at("shop/.git");
    std::fs::rename(&git, desk.at("away")).expect("the folder of git goes away");
    let (home, harness) = (desk.at("home"), desk.at("harness"));
    let around = Around {
        home: &home,
        harness: Some(&harness),
        sanitizer: &Clean,
        git: &|folder| desk.as_hive(folder),
    };
    let mut kept = Proposals::default();
    rebuild(&mut kept, &log.store.reader()).expect("the store reads");
    let states = |folders: &[&str]| -> Vec<State> {
        let folders: Vec<_> = folders.iter().map(|one| (desk.at(one), None)).collect();
        let looked = Looked::of(&around, &folders);
        let stands = |project: Option<ProjectId>, path: &str| looked.stands(&around, project, path);
        let shown = kept.shown(&|body| log.read(body), &stands);
        shown.iter().map(|one| one.state).collect()
    };
    assert_eq!(states(&["shop", "copy"]), [State::Unknown]);
    assert_eq!(states(&["copy"]), [], "the file is another one there");
}
