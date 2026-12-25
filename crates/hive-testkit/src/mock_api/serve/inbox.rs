//! The inbox of the mock: the needs-you items that its log holds, as the routes of the inbox give
//! them, and what it answers to the two commands of the inbox.
//!
//! An item stands as its events leave it, each by its time and then its id. It is raised by
//! `needs_you.raised`, and its number counts the raises from 1. The answer in force is the person's
//! latest `needs_you.answered`, or a standing rule's latest where the person gave none, so a rule
//! never replaces what the person said: the item is answered where the person gave it and taken where
//! a rule did. `needs_you.expired` and `needs_you.withdrawn` close it. Its latest
//! `needs_you.deferred` puts it aside while its time is after the `at` of the answer. Its project
//! is that of its run in the views, and its cache goes cold when that of its session does.
//!
//! The mock prices no wait and holds no standing rule in force: `late_costs` is `null`, `unpriced` is
//! false, `rule_takes` is `null` and `inbox.rules` gives no rule. The two rules that
//! `inbox.rules.declared` gives answer for the person, and nobody confirmed them ([`declared`]). So the list runs as the inbox
//! runs where no wait is priced: each item that waits by its raise, oldest first, and then each
//! item put aside by the time at which it waits again, each then by its id. An item that waits
//! blocks its agent. An answer goes back to the hook that holds a permission, into the session of
//! any other item that a session raised, a question of it among them, and to Hive for the rest.
//!
//! No log says what became of an answer on its way to a session, so an answer of the log says nothing
//! of it. Started with [`Options::answers`](super::Options::answers), the mock gives six items of
//! its own beside those of the log, each answered and with one of the values of `went` that keep an
//! answered item in the list ([`under_way`]). A standing rule answered the one of `rule_over`, and the
//! person the others. No word of them changes while the mock runs.
//!
//! A log names the texts of an item as bodies that no store of the kit holds, so the mock gives words
//! of its own, made from the kind of the item and the place of each option ([`said`]), and none for
//! an answer whose log names no words. The question of an account that is used up is longer than the
//! list gives, so a client meets a text that is cut there and whole in `inbox.words` ([`whole`]). The
//! texts of a question of a session stand in the kit and are given as they are: the item is a permission
//! whose first option says `answer` ([`asks`]), and that option takes the person's words and nothing
//! without them.
//!
//! The mock writes no event. It takes a command that no rule refuses and answers it `202` with
//! the id of the command as the id of its event and the cursor of what it released, and what it
//! serves stays as its log says. It keeps the answer of each command by its id while it runs, so
//! that the same id again is answered alike and the same id with another path or body is
//! `409 command_conflict`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::inbox::{
    AnswerInForce, AnswerRequest, ConfirmRulesRequest, DeclaredProject, DeclaredRule,
    DeclaredRules, DeferRequest, FallingFolder, InboxItemView, ItemState, ItemWords, OptionSaid,
    RuleDoes, RuleFolder, RuleOther, RuleProject, RuleReach, RuleRepository, Said, SpelledRule,
    SpelledRules, WayView, Went, Words,
};
use hive_api::contract::views::ProjectView;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::decider::Decider;
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, EventId};
use hive_core::id::{PersonId, RANDOM_BYTES, is_hidden};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption};
use hive_core::time::{Duration, Timestamp};

use crate::mock_api::seed::{ASKED, ASKED_OPTIONS, words_body};

/// Every needs-you item that the first `after` texts of a log hold, waiting or closed, as
/// `inbox.get` gives each at `at`, in the order of their raises. Of the texts of an id, the one
/// that a store holds stands ([`taken`](super::super::golden::taken)), as for the tasks. It is the
/// kit's own reading of the routes: the golden views hold no item.
pub fn items(
    texts: &[String],
    taken: &[bool],
    after: u32,
    views: &super::super::golden::Views,
    at: Timestamp,
) -> Vec<InboxItemView> {
    let mut events = super::standing(texts, taken, after);
    events.sort_by_key(|event| (event.at, event.id));
    let mut items: Vec<InboxItemView> = Vec::new();
    let mut place: BTreeMap<NeedsYouId, usize> = BTreeMap::new();
    for event in events {
        let item = match &event.data {
            Data::NeedsYouRaised(raised) => {
                if place.contains_key(&raised.id) {
                    continue;
                }
                let project = event.run.and_then(|run| {
                    views
                        .runs
                        .iter()
                        .find(|view| view.run.id == run)
                        .map(|view| view.run.project)
                });
                let way = match (&raised.kind, event.session) {
                    (NeedsYouKind::Permission { .. }, _) if !asks(&raised.options) => WayView::Hook,
                    (_, Some(_)) => WayView::Session,
                    (_, None) => WayView::Hive,
                };
                let cold_at = event.session.and_then(|session| {
                    views
                        .sessions
                        .iter()
                        .find(|view| view.session.id == session)
                        .and_then(|view| view.cache.as_ref())
                        .map(|cache| cache.cold_at)
                });
                place.insert(raised.id, items.len());
                items.push(InboxItemView {
                    item: raised.id,
                    number: u32::try_from(items.len() + 1).unwrap_or(u32::MAX),
                    kind: raised.kind.clone(),
                    question: raised.question.clone(),
                    options: raised.options.clone(),
                    recommended: raised.recommended,
                    deadline: raised.deadline,
                    raised_at: event.at,
                    project,
                    run: event.run,
                    agent: event.agent,
                    session: event.session,
                    state: ItemState::Open,
                    answer: None,
                    aside_until: None,
                    blocked: 0,
                    cold_at,
                    late_costs: None,
                    unpriced: false,
                    way,
                    rule_takes: None,
                    said: Some(said(
                        &raised.kind,
                        &raised.question,
                        &raised.options,
                        Words::of,
                    )),
                });
                continue;
            }
            Data::NeedsYouAnswered(answered) => answered.item,
            Data::NeedsYouExpired(expired) => expired.item,
            Data::NeedsYouWithdrawn(withdrawn) => withdrawn.item,
            Data::NeedsYouDeferred(deferred) => deferred.item,
            _ => continue,
        };
        let Some(view) = place.get(&item).and_then(|k| items.get_mut(*k)) else {
            continue;
        };
        let closed = matches!(view.state, ItemState::Expired | ItemState::Withdrawn);
        match &event.data {
            Data::NeedsYouAnswered(answered) if !closed => {
                let Some(by) = event
                    .actor
                    .clone()
                    .and_then(|actor| Decider::try_from(actor).ok())
                else {
                    continue;
                };
                if by.is_rule() && view.state == ItemState::Answered {
                    continue;
                }
                view.state = if by.is_rule() {
                    ItemState::Taken
                } else {
                    ItemState::Answered
                };
                view.answer = Some(AnswerInForce::new(event.id, by, event.at, answered.choice));
                if let Some(said) = &mut view.said {
                    said.answer = answered.text.as_ref().map(|_| Words::of(ANSWERED));
                }
            }
            Data::NeedsYouExpired(_) if !closed => view.state = ItemState::Expired,
            Data::NeedsYouWithdrawn(_) if !closed => view.state = ItemState::Withdrawn,
            Data::NeedsYouDeferred(deferred) => view.aside_until = Some(deferred.until),
            _ => {}
        }
    }
    for view in &mut items {
        if view.aside_until.is_some_and(|until| until <= at) || !waits(view) {
            view.aside_until = None;
        }
        view.blocked = u32::from(waits(view) && view.agent.is_some());
    }
    items
}

/// The items that the mock makes beside those of a log, `items`: a permission that the person, or a
/// standing rule where the value speaks of one, allowed, once for each value of `went` that keeps an
/// answered item in the list. Each is of the
/// session of the first permission of the log, so a log that holds none has none of these. No log
/// holds the events that their answers name. Their numbers come after `last`, which is at least that of
/// the last item of the whole log, so that a raise which is released later moves none of them.
pub(super) fn under_way(items: &[InboxItemView], last: u32) -> Vec<InboxItemView> {
    let permission = |view: &&InboxItemView| matches!(view.kind, NeedsYouKind::Permission { .. });
    let Some(first) = items.iter().find(permission) else {
        return Vec::new();
    };
    let at = first.raised_at;
    [
        Went::OnItsWay,
        Went::NotReached,
        Went::NeedsWords,
        Went::AnotherCall,
        Went::RuleOver,
        Went::Unknown,
    ]
    .into_iter()
    .zip(1_u8..)
    .map(|(went, n)| {
        let drawn = [0xe0 | n; RANDOM_BYTES];
        let by = if went == Went::RuleOver {
            Decider::Rule {
                rule: "tests-of-a-part".parse().expect("the name of a rule"),
                project: None,
            }
        } else {
            Decider::Person {
                person: PersonId::new(at, [0xe0; RANDOM_BYTES]),
            }
        };
        let mut answer = AnswerInForce::new(EventId::new(at, drawn), by, at, Some(0));
        let option = |text: &str, then: &str| OptionSaid {
            text: Some(Words::of(text)),
            then: Some(Words::of(then)),
        };
        let said = Said {
            question: Some(Words::of(&asked_of(&went, n))),
            options: vec![
                option("allow", "The call runs."),
                option("deny", "The call does not run, and the session is told so."),
            ],
            answer: None,
        };
        answer.went = Some(went);
        InboxItemView {
            item: NeedsYouId::new(at, drawn),
            number: last.saturating_add(n.into()),
            options: first.options.iter().cycle().take(2).cloned().collect(),
            recommended: None,
            deadline: None,
            state: ItemState::Answered,
            answer: Some(answer),
            aside_until: None,
            blocked: u32::from(first.agent.is_some()),
            way: WayView::Session,
            rule_takes: None,
            said: Some(said),
            ..first.clone()
        }
    })
    .collect()
}

/// What the item `n` of [`under_way`] asks, of which the answer came as far as `went`.
fn asked_of(went: &Went, n: u8) -> String {
    match went {
        Went::NeedsWords => "A session asks for the permission to use the tool AskUserQuestion, for this call:\n{\"question\":\"Which name shall the crate have?\"}".to_owned(),
        _ => format!("A session asks for the permission to use the tool Bash, for this call:\n{{\"command\":\"cargo test -p part-{n}\"}}"),
    }
}

/// The words of an answer that was given in words.
const ANSWERED: &str = "The mock's words of the answer.";

/// The words of `view` as `inbox.words` gives them: the texts of [`InboxItemView::said`], each
/// whole. An item of [`under_way`] gives no text that is cut, so its words are whole as they are.
pub(super) fn whole(view: &InboxItemView) -> ItemWords {
    if view
        .answer
        .as_ref()
        .is_some_and(|answer| answer.went.is_some())
    {
        return ItemWords {
            item: view.item,
            said: view.said.clone(),
        };
    }
    let mut said = said(&view.kind, &view.question, &view.options, Words::whole);
    let answered = view.said.as_ref().and_then(|said| said.answer.as_ref());
    said.answer = answered.map(|_| Words::whole(ANSWERED));
    ItemWords {
        item: view.item,
        said: Some(said),
    }
}

/// The question of an account that is used up: a first line, and then one for each step of the work
/// that would move, more than the list gives of a text.
fn used_up() -> String {
    let mut text = "An account is used up. Shall the work move?".to_owned();
    for step in 1..=60 {
        let _ = write!(text, "\nStep {step} of 60 goes on under the other account.");
    }
    text
}

/// The words of the body `text` where it is one of the question that a session of the kit asks.
fn held(text: &BodyRef) -> Option<&'static str> {
    (ASKED_OPTIONS.iter())
        .flat_map(|(text, then)| [*text, *then])
        .chain([ASKED])
        .find(|words| words_body(words) == *text)
}

/// Whether an item with `options` is a question of a session, which the person answers in words: the words
/// of its first option say `answer`, where those of a permission say `allow`.
fn asks(options: &[NeedsYouOption]) -> bool {
    let [(answer, _), _] = ASKED_OPTIONS;
    (options.first()).is_some_and(|first| held(&first.text) == Some(answer))
}

/// The words that the mock gives an item of `kind` with `question` and `options`, which no answer has yet,
/// each as `words` gives a text.
fn said(
    kind: &NeedsYouKind,
    question: &BodyRef,
    options: &[NeedsYouOption],
    words: fn(&str) -> Words,
) -> Said {
    let own = held(question);
    let used_up = used_up();
    let made = match kind {
        NeedsYouKind::Permission { .. } => "May the tool run?",
        NeedsYouKind::Question {} => "Which way shall the agent go?",
        NeedsYouKind::Plan {} => "Shall the plan start?",
        NeedsYouKind::Gate { .. } => "Shall the workflow go on?",
        NeedsYouKind::Done {} => "The agent finished its turn. What is next?",
        NeedsYouKind::Limit { .. } => &used_up,
        NeedsYouKind::Budget { .. } => "A budget is reached. Shall the work go on?",
        NeedsYouKind::Failure { .. } => "The work failed. What is next?",
        NeedsYouKind::Review { .. } => "Does the work hold?",
        NeedsYouKind::Secret { .. } => "A secret was caught. Was it rotated?",
        NeedsYouKind::Firing { .. } => "A firing was held. Shall it run?",
        NeedsYouKind::Handle { .. } => "May the secret be used?",
    };
    let says = |text: &BodyRef, made: String| Some(words(held(text).unwrap_or(&made)));
    Said {
        question: Some(words(own.unwrap_or(made))),
        options: (options.iter().zip(1..))
            .map(|(option, place)| OptionSaid {
                text: says(&option.text, format!("Option {place}")),
                then: says(&option.then, format!("The agent takes option {place}.")),
            })
            .collect(),
        answer: None,
    }
}

/// Whether an item waits for the person: nobody answered it, or a standing rule took its
/// recommendation and the person may still overturn it.
pub fn waits(view: &InboxItemView) -> bool {
    matches!(view.state, ItemState::Open | ItemState::Taken)
}

/// The key of an item in the order of the list: its raise while it waits, and the time at which it
/// waits again while it is aside, which comes after every raise that the list shows.
pub fn order_key(view: &InboxItemView) -> Timestamp {
    view.aside_until.unwrap_or(view.raised_at)
}

/// The items that `inbox.list` gives, before its narrowing: those that wait, and those whose answer
/// is under way ([`InboxItemView::listed`]), in the order of the list.
pub fn listed(items: Vec<InboxItemView>) -> Vec<InboxItemView> {
    let mut listed: Vec<InboxItemView> = items.into_iter().filter(InboxItemView::listed).collect();
    listed.sort_by_key(|view| (order_key(view), view.item));
    listed
}

/// The standing rules that the mock declares, over the `projects` of its log: one that says yes to
/// the tests of the first project and of those under it, and one that takes the recommendation of a
/// question everywhere, so that every project stands in the list. Beside the first stands a worktree on a
/// branch with a project of its own, which no other project of the log is. Each rule answers for the person and
/// nobody confirmed them, so neither is in force, as `inbox.rules` says. The mock writes no event, so
/// they stand so after a confirmation, too.
pub(in crate::mock_api) fn declared(projects: &[ProjectView]) -> DeclaredRules {
    let mut listed: Vec<RuleProject> = (projects.iter())
        .map(|view| RuleProject {
            project: view.project.id,
            path: view.path.clone(),
            parent: view.project.parent,
            folders: vec![RuleFolder {
                node: None,
                folder: format!("/srv/work/{}", view.path),
                stands: true,
                repository: None,
            }],
            others: Vec::new(),
        })
        .collect();
    listed.sort_by(|one, other| one.path.cmp(&other.path));
    if let Some(first) = listed.first_mut() {
        let folder = format!("/srv/work/{}-next", first.path);
        first.others.push(RuleOther {
            repository: Some(RuleRepository {
                common: format!("/srv/work/{}/.git", first.path),
                checkout: folder.clone(),
            }),
            folder,
            project: ("019af463-8f9b-7fff-8203-040506070809".parse()).expect("an id"),
            path: format!("{}-next", first.path),
        });
    }
    let first = listed.first().map(|first| first.path.clone());
    let below = |path: &str| {
        (first.as_deref().and_then(|first| path.strip_prefix(first)))
            .is_some_and(|below| below.is_empty() || below.starts_with('/'))
    };
    let held = listed.iter().filter(|one| below(&one.path));
    let rule = |name: &str, names: Vec<String>, holds_in, does| SpelledRule {
        rule: name.parse().expect("the name of a rule"),
        file: "/srv/hive/inbox.toml".to_owned(),
        project: None,
        names,
        holds_in,
        does,
    };
    let rules = vec![
        rule(
            "tests",
            first.clone().into_iter().collect(),
            RuleReach::Projects {
                projects: held.map(|one| one.project).collect(),
            },
            RuleDoes::Yes {
                classes: vec![ToolClass::Execute],
                patterns: vec!["cargo test*".to_owned()],
                also: Vec::new(),
            },
        ),
        rule(
            "questions-after-half-an-hour",
            Vec::new(),
            RuleReach::Everywhere {},
            RuleDoes::Recommended {
                kinds: vec!["question".to_owned()],
                after: Duration::from_millis(1_800_000).expect("half an hour is a wait"),
            },
        ),
    ];
    let whole = SpelledRules::new(listed, rules);
    DeclaredRules {
        declared: Some(whole.reference()),
        version: whole.version,
        confirmed: None,
        refused: None,
        projects: (whole.projects.into_iter())
            .map(|says| DeclaredProject {
                says,
                was: None,
                new: true,
                claimed_by: None,
                not_loaded: None,
                hidden_signs: false,
            })
            .collect(),
        rules: (whole.rules.into_iter().zip([2, 7]))
            .map(|(says, line)| DeclaredRule {
                says,
                line: Some(line),
                in_force: false,
                lapsed: None,
                was: None,
                new: true,
                moved: false,
                hidden_signs: false,
            })
            .collect(),
        gone_projects: Vec::new(),
        gone: Vec::new(),
        falls: Vec::new(),
    }
}

/// The refusal of a confirmation of the standing rules by `actor`, of whom `declared` are declared,
/// or `None` where the mock takes it.
pub(super) fn not_confirmed(
    request: &ConfirmRulesRequest,
    declared: &DeclaredRules,
    actor: Option<&Actor>,
) -> Option<Problem> {
    if !matches!(actor, Some(Actor::Person { .. })) {
        return Some(Problem::new(
            ErrorCode::CommandRefused,
            "The standing rules are confirmed by the person: the processes of a session confirm nothing.",
        ));
    }
    if declared.refused.is_some() {
        return Some(Problem::new(
            ErrorCode::CommandRefused,
            "Nobody can confirm the standing rules as they stand: the answer that gives them says why.",
        ));
    }
    if request.seen != declared.confirmed.as_ref().map(|given| given.event) {
        return Some(Problem::new(
            ErrorCode::CommandConflict,
            "The standing rules were confirmed since the client read them: read them again.",
        ));
    }
    if Some(&request.rules) != declared.declared.as_ref() {
        return Some(Problem::new(
            ErrorCode::CommandConflict,
            "The files declare other rules than those that this confirmation names: read them again.",
        ));
    }
    (request.falls != FallingFolder::reference(&declared.falls)).then(|| {
        Problem::new(
            ErrorCode::CommandConflict,
            "This confirmation names other folders than those that it takes from a project now, or another project for one of them: read the rules again.",
        )
    })
}

/// A command of the inbox, as its body read.
pub(super) enum Command {
    Answer(AnswerRequest),
    Defer(DeferRequest),
}

/// The refusal of a command on `item` by `actor` at `at`, or `None` where the mock takes it.
pub(super) fn refused(
    item: &InboxItemView,
    command: &Command,
    actor: Option<&Actor>,
    at: Timestamp,
) -> Option<Problem> {
    let refuse = |why: &str| Some(Problem::new(ErrorCode::CommandRefused, why));
    if !matches!(actor, Some(Actor::Person { .. })) {
        return refuse(
            "An item is answered and put aside by the person: the processes of a session do neither.",
        );
    }
    let takes = match command {
        Command::Answer(_) => item.answerable(),
        Command::Defer(_) => item.listed(),
    };
    if !takes {
        return refuse("The item is closed: it was answered, it expired or it was withdrawn.");
    }
    match command {
        Command::Answer(answer) => {
            let in_force: Option<EventId> = item.answer.as_ref().map(|answer| answer.event);
            if answer.seen != in_force {
                return Some(Problem::new(
                    ErrorCode::CommandConflict,
                    "The answer in force is not the one that this answer saw: read the item again.",
                ));
            }
            // Blanks and characters that no screen shows are no words.
            let shows = |text: &str| text.chars().any(|sign| sign != ' ' && !is_hidden(sign));
            let in_words = answer.text.as_deref().is_some_and(shows);
            if answer.choice.is_none() && !in_words {
                return refuse("An answer chooses an option, says something in words, or both.");
            }
            let offered =
                |choice: u32| usize::try_from(choice).is_ok_and(|k| k < item.options.len());
            if answer.choice.is_some_and(|choice| !offered(choice)) {
                return refuse("The answer chooses an option that the item does not offer.");
            }
            if asks(&item.options) {
                let answers = answer.choice == Some(0);
                return match (answers, in_words) {
                    (true, false) => refuse(
                        "A question of a session is answered in words: write them beside the option that answers it.",
                    ),
                    (false, true) => refuse(
                        "A question of a session takes words beside the option that answers it alone: without it they reach no session.",
                    ),
                    _ => None,
                };
            }
            if in_words && matches!(item.kind, NeedsYouKind::Permission { .. }) {
                return refuse(
                    "A permission is answered with an option alone: words grant nothing, and those beside an option reach no session.",
                );
            }
            None
        }
        Command::Defer(defer) => (defer.until <= at).then(|| {
            Problem::new(
                ErrorCode::CommandRefused,
                "An item is put aside until a time that has not passed.",
            )
        }),
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::error::ErrorCode;
    use hive_api::contract::inbox::{
        AnswerRequest, ConfirmRulesRequest, DeclaredRule, DeclaredRules, DeferRequest,
        FallingFolder, PlacedProject, RuleReach, RulesRefused, WORDS_MOST, WayView, Went, Words,
    };
    use hive_core::actor::Actor;
    use hive_core::event::EventId;
    use hive_core::id::{AgentId, PersonId, RANDOM_BYTES};
    use hive_core::needs::NeedsYouKind;
    use hive_core::time::Timestamp;
    use serde_json::{Value, json};

    use super::{
        ANSWERED, Command, ItemState, asks, declared, items, listed, not_confirmed, refused,
        under_way, waits, whole,
    };
    use crate::mock_api::golden::GoldenLog;
    use crate::mock_api::{check, seed};

    /// The mock gives each item words of its own: the question, and one text and one effect for each
    /// option, each within the bound of the contract. One question is longer, and cut there.
    #[test]
    fn every_item_has_words_for_its_question_and_for_each_option() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let items = check::seed_items(&log);
        assert!(!items.is_empty(), "the seed log holds items");
        for item in &items {
            let said = item.said.as_ref().expect("the mock gives an item words");
            assert_eq!(
                said.options.len(),
                item.options.len(),
                "an option of the item {} has no words",
                item.number
            );
            let texts: Vec<_> = said
                .options
                .iter()
                .flat_map(|option| [&option.text, &option.then])
                .chain([&said.question])
                .collect();
            for words in texts {
                let words = words.as_ref().expect("the mock holds every text");
                assert!(
                    !words.text.is_empty() && words.text.len() <= WORDS_MOST,
                    "the item {} has empty words, or words past the bound: {words:?}",
                    item.number
                );
                let long = matches!(item.kind, NeedsYouKind::Limit { .. })
                    && Some(words) == said.question.as_ref();
                assert_eq!(words.cut, long, "the item {}: {words:?}", item.number);
            }
        }
    }

    /// The person's answer stands whatever a standing rule says before or after it, and a rule's
    /// stands where the person gave none, its latest where it gave more than one.
    #[test]
    fn an_answer_of_a_rule_never_replaces_the_answer_of_the_person() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let last = log.views.checkpoints.last().expect("a checkpoint");
        let held = usize::try_from(last.after).expect("a count of texts");
        let at = log.texts[..held]
            .iter()
            .position(|text| text.contains("needs_you.answered"))
            .expect("the seed log holds an answer of the person");
        let persons: Value = serde_json::from_str(&log.texts[at]).expect("an event");
        // The same answer by a rule, `minutes` after the person's or before it.
        let rules = |n: u8, minutes: i64| {
            let mut event = persons.clone();
            let id = persons["id"].as_str().expect("an id");
            event["id"] = format!("{}{n:02x}", &id[..id.len() - 2]).into();
            let time: Timestamp =
                serde_json::from_value(persons["at"].clone()).expect("the time of the answer");
            let time = Timestamp::from_unix_millis(time.unix_millis() + minutes * 60_000)
                .expect("a time near it");
            event["at"] = serde_json::to_value(time).expect("a time");
            event["actor"] = json!({ "kind": "rule", "rule": "take-the-advice", "project": null });
            event
        };
        let read = |persons: Option<&Value>, rules: &[Value]| {
            let mut texts = log.texts[..held].to_vec();
            texts.remove(at);
            texts.extend(persons.into_iter().chain(rules).map(Value::to_string));
            let taken = vec![true; texts.len()];
            let after = u32::try_from(texts.len()).expect("a count of texts");
            let item = &persons_item(&log.texts[at]);
            items(&texts, &taken, after, &last.views, last.at)
                .into_iter()
                .find(|view| view.item.to_string() == *item)
                .expect("the item of the answer")
        };
        let (before, after) = (rules(0xa1, -1), rules(0xa2, 1));
        for by_rules in [
            vec![],
            vec![before.clone()],
            vec![after.clone()],
            vec![before.clone(), after.clone()],
        ] {
            let view = read(Some(&persons), &by_rules);
            let given = view.answer.as_ref().expect("an answer in force");
            assert_eq!(view.state, ItemState::Answered, "{by_rules:?}");
            assert_eq!(given.event.to_string(), persons["id"], "{by_rules:?}");
            assert!(!waits(&view), "{by_rules:?}");
        }
        let view = read(None, &[before, after.clone()]);
        let given = view.answer.as_ref().expect("an answer in force");
        assert_eq!(view.state, ItemState::Taken);
        assert_eq!(
            given.event.to_string(),
            after["id"],
            "the latest of the rule"
        );
    }

    /// The mock names the rules that it declares by the hash of what it gives, and takes a
    /// confirmation of that hash alone, from the person alone.
    #[test]
    fn the_declared_rules_are_confirmed_by_the_hash_of_what_the_mock_gives_and_by_the_person() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let last = log.views.checkpoints.last().expect("a checkpoint");
        let declared = declared(&last.views.projects);
        let made = declared.confirmation().expect("a client makes the command");
        assert_eq!(Some(&made.rules), declared.declared.as_ref());
        assert!(
            declared.rules.iter().all(|rule| rule.new && !rule.in_force),
            "nobody confirmed the rules of the mock, so each is new and none is in force"
        );
        let names_projects = |rule: &DeclaredRule| match &rule.says.holds_in {
            RuleReach::Projects { projects } => !projects.is_empty(),
            _ => false,
        };
        assert!(
            declared.rules.iter().any(names_projects),
            "one of the rules of the mock holds in projects of its log"
        );
        let person = Actor::Person {
            person: PersonId::new(last.at, [1; RANDOM_BYTES]),
        };
        let agent = Actor::Agent {
            agent: AgentId::new(last.at, [2; RANDOM_BYTES]),
        };
        let asked = |request: &ConfirmRulesRequest, declared: &DeclaredRules, actor| {
            not_confirmed(request, declared, actor).map(|problem| problem.error)
        };
        assert_eq!(asked(&made, &declared, Some(&person)), None);
        for actor in [None, Some(&agent)] {
            let refused = asked(&made, &declared, actor);
            assert_eq!(refused, Some(ErrorCode::CommandRefused));
        }
        let mut other = declared.spelled();
        other.rules.reverse();
        let other = ConfirmRulesRequest {
            rules: other.reference(),
            ..made.clone()
        };
        let conflict = Some(ErrorCode::CommandConflict);
        assert_eq!(asked(&other, &declared, Some(&person)), conflict);
        let since = ConfirmRulesRequest {
            seen: Some(EventId::new(last.at, [3; RANDOM_BYTES])),
            ..made.clone()
        };
        assert_eq!(asked(&since, &declared, Some(&person)), conflict);
        // A folder falls that the person was not shown, and then to another project than they were shown.
        let project = &declared.projects[0].says;
        let placed = PlacedProject {
            project: project.project,
            path: project.path.clone(),
        };
        let mut falling = declared.clone();
        falling.falls = vec![FallingFolder {
            folder: "/srv/work/shop".to_owned(),
            from: placed.clone(),
            to: None,
        }];
        assert_eq!(asked(&made, &falling, Some(&person)), conflict);
        let shown = falling.confirmation().expect("what was shown is confirmed");
        assert_eq!(asked(&shown, &falling, Some(&person)), None);
        assert_eq!(asked(&shown, &declared, Some(&person)), conflict);
        falling.falls[0].to = Some(placed);
        assert_eq!(asked(&shown, &falling, Some(&person)), conflict);
        let mut unread = declared.clone();
        unread.refused = Some(RulesRefused::NotPassed {});
        let refused = Some(ErrorCode::CommandRefused);
        assert_eq!(asked(&made, &unread, Some(&person)), refused);
        // No server gives a hash beside a refusal, and it says all the same that nobody can confirm.
        unread.declared = None;
        assert_eq!(asked(&made, &unread, Some(&person)), refused);
    }

    /// The item that the text of an answer names.
    fn persons_item(text: &str) -> String {
        let event: Value = serde_json::from_str(text).expect("an event");
        event["data"]["item"].as_str().expect("an item").to_owned()
    }

    /// The words of an item whole are those that the item gives, in the same places, and the one
    /// that the item cuts goes on to its end.
    #[test]
    fn the_whole_words_of_an_item_begin_as_the_item_gives_them_and_end_uncut() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let mut longer = 0;
        for item in check::seed_items(&log) {
            let (part, whole) = (item.said.clone().expect("words"), whole(&item));
            let whole = whole.said.expect("the mock holds every text");
            let texts = |said: &hive_api::contract::inbox::Said| {
                let options = said.options.iter();
                options
                    .flat_map(|option| [option.text.clone(), option.then.clone()])
                    .chain([said.question.clone(), said.answer.clone()])
                    .collect::<Vec<_>>()
            };
            let (part, whole) = (texts(&part), texts(&whole));
            assert_eq!(part.len(), whole.len(), "the item {}", item.number);
            for (part, whole) in part.iter().zip(&whole) {
                let (Some(part), Some(whole)) = (part, whole) else {
                    assert_eq!(part, whole, "the item {}", item.number);
                    continue;
                };
                assert!(
                    whole.text.starts_with(&part.text) && !whole.cut,
                    "the item {}: whole, a text begins as the item gives it and ends uncut",
                    item.number
                );
                assert_eq!(
                    part.cut,
                    whole.text.len() > part.text.len(),
                    "the item {}: a text is cut where it goes on",
                    item.number
                );
                longer += usize::from(part.cut);
            }
        }
        assert_eq!(
            longer, 1,
            "one text of the seed is longer than the item gives"
        );
        // No item of the seed is answered in words.
        let mut answered = check::seed_items(&log).remove(0);
        let said = answered.said.as_mut().expect("words");
        said.answer = Some(Words::of(ANSWERED));
        assert_eq!(
            whole(&answered).said.and_then(|said| said.answer),
            Some(Words::whole(ANSWERED)),
            "the words of the answer in force"
        );
    }

    /// A question of a session says `answer` first, and its call with each choice in the last line of its
    /// words. The person's words go beside that option alone: the option without words, or with blanks
    /// alone, and words anywhere else are `422 command_refused` with a sentence that says how to answer. No
    /// other item of the log is one.
    #[test]
    fn a_question_of_a_session_is_answered_in_words() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let items = check::seed_items(&log);
        let asked: Vec<_> = (items.iter().filter(|item| asks(&item.options))).collect();
        let [item] = asked[..] else {
            panic!(
                "the seed log holds one question of a session, and not {}",
                asked.len()
            );
        };
        assert!(
            waits(item) && matches!(item.kind, NeedsYouKind::Permission { .. }),
            "the question waits, as the permission of the tool that asks it: {item:?}"
        );
        assert_eq!(
            item.way,
            WayView::Session,
            "its answer goes into the session"
        );
        let said = item.said.as_ref().expect("words");
        let option = |place: usize| {
            let text = said.options[place].text.as_ref();
            text.expect("the words of an option").text.as_str()
        };
        assert_eq!(
            (option(0), option(1), said.options.len()),
            ("answer", "deny", 2)
        );
        let question = said.question.as_ref().expect("the words of the question");
        let call = question.text.lines().last().expect("a line");
        let call: Value = serde_json::from_str(call).expect("the call as it was asked");
        assert_eq!(call["questions"][0]["options"][1]["label"], "The guest");

        let person = Actor::Person {
            person: PersonId::new(item.raised_at, [1; RANDOM_BYTES]),
        };
        for (choice, text, taken) in [
            (Some(0), Some("The guest"), true),
            (Some(0), None, false),
            (Some(0), Some(" \n"), false),
            (Some(0), Some("\u{200b} \u{feff}"), false),
            (Some(1), None, true),
            (Some(1), Some(" "), true),
            (Some(1), Some("The guest"), false),
            (None, Some("The guest"), false),
            (None, None, false),
            (Some(2), Some("The guest"), false),
        ] {
            let answer = Command::Answer(AnswerRequest {
                choice,
                text: text.map(str::to_owned),
                seen: None,
            });
            let refused = refused(item, &answer, Some(&person), item.raised_at);
            assert_eq!(
                refused.as_ref().map(|problem| &problem.error),
                (!taken).then_some(&ErrorCode::CommandRefused),
                "{choice:?} with {text:?}"
            );
            if choice == Some(0) && !taken {
                let says = refused.expect("a refusal").message;
                assert!(says.contains("answered in words"), "{says}");
            }
        }
    }

    /// A permission is answered with an option alone, since the harness takes a yes or a no: words, alone or
    /// beside an option, are `422 command_refused`. Any other item takes both. A blank text is no words.
    #[test]
    fn a_permission_is_answered_with_an_option_alone() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let items = check::seed_items(&log);
        let waiting = items
            .iter()
            .find(|item| waits(item) && item.answer.is_none());
        let mut item = waiting
            .expect("the seed log holds an item that waits")
            .clone();
        let at = item.raised_at;
        let person = Actor::Person {
            person: PersonId::new(at, [1; RANDOM_BYTES]),
        };
        let permission = NeedsYouKind::Permission {
            request: EventId::new(at, [2; RANDOM_BYTES]),
        };
        for (kind, takes_words) in [(permission, false), (NeedsYouKind::Question {}, true)] {
            item.kind = kind;
            for (choice, text, taken) in [
                (Some(0), None, true),
                (Some(0), Some("Only this once"), takes_words),
                (None, Some("Only this once"), takes_words),
                (Some(0), Some(" "), true),
                (None, Some(" "), false),
            ] {
                let answer = Command::Answer(AnswerRequest {
                    choice,
                    text: text.map(str::to_owned),
                    seen: None,
                });
                assert_eq!(
                    refused(&item, &answer, Some(&person), at).map(|problem| problem.error),
                    (!taken).then_some(ErrorCode::CommandRefused),
                    "{choice:?} with {text:?} to {:?}",
                    item.kind
                );
            }
        }
    }

    /// The mock makes one answered item for each value of `went` that keeps one in the list, with
    /// words that say what the person allowed. Each stands in the list beside the items of the log
    /// that wait, and can be put aside as they can. Another answer is taken from a client that read the one
    /// in force, and from no other.
    #[test]
    fn an_answer_that_did_not_arrive_keeps_its_item_in_the_list_and_can_be_changed() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let of_the_log = check::seed_items(&log);
        let last = u32::try_from(log.texts.len()).expect("a small log");
        let made = under_way(&of_the_log, last);
        let went: Vec<_> = (made.iter())
            .map(|item| item.answer.as_ref().and_then(|answer| answer.went.clone()))
            .collect();
        assert_eq!(
            went,
            [
                Went::OnItsWay,
                Went::NotReached,
                Went::NeedsWords,
                Went::AnotherCall,
                Went::RuleOver,
                Went::Unknown
            ]
            .map(Some),
            "one item for each value that keeps it in the list"
        );
        let together: Vec<_> = of_the_log.iter().chain(&made).cloned().collect();
        assert!(
            together.is_sorted_by(|one, next| one.number < next.number),
            "the numbers go on after those of the log"
        );
        let first = of_the_log
            .iter()
            .position(|item| matches!(item.kind, NeedsYouKind::Permission { .. }))
            .expect("a permission");
        assert_eq!(
            under_way(&of_the_log[..=first], last),
            made,
            "a raise that is released later moves none of them"
        );
        let ids: std::collections::BTreeSet<_> = together.iter().map(|item| item.item).collect();
        assert_eq!(ids.len(), together.len(), "each item has an id of its own");
        let list = listed(together);
        let waiting = of_the_log.iter().filter(|item| waits(item)).count();
        assert_eq!(list.len(), waiting + made.len(), "the list holds both");
        let person = Actor::Person {
            person: PersonId::new(made[0].raised_at, [1; RANDOM_BYTES]),
        };
        for item in &made {
            assert!(
                item.state == ItemState::Answered && !waits(item) && list.contains(item),
                "the item {} is answered and listed",
                item.number
            );
            assert_eq!(item.options.len(), 2, "a yes and a no");
            assert_eq!(
                whole(item).said,
                item.said,
                "the words of the item {} are whole",
                item.number
            );
            let in_force = item.answer.as_ref().map(|answer| answer.event);
            let refused = |command: &Command| {
                refused(item, command, Some(&person), item.raised_at).map(|problem| problem.error)
            };
            let denies = |seen| {
                refused(&Command::Answer(AnswerRequest {
                    choice: Some(1),
                    text: None,
                    seen,
                }))
            };
            let conflicts = Some(ErrorCode::CommandConflict);
            assert_eq!(denies(in_force), None, "the item {}", item.number);
            assert_eq!(denies(None), conflicts, "the item {}", item.number);
            let until = Timestamp::from_unix_millis(item.raised_at.unix_millis() + 60_000)
                .expect("a time after it");
            let aside = refused(&Command::Defer(DeferRequest { until }));
            assert_eq!(aside, None, "the item {} is put aside", item.number);
        }
    }

    /// Only the person answers an item: an agent's answer to an item that waits, which the
    /// person's same answer passes, is `422 command_refused`.
    #[test]
    fn only_the_person_answers_an_item() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let items = check::seed_items(&log);
        let item = items
            .iter()
            .find(|item| waits(item))
            .expect("the seed log holds an item that waits");
        let at = item.raised_at;
        let answer = || {
            Command::Answer(AnswerRequest {
                choice: Some(0),
                text: None,
                seen: item.answer.as_ref().map(|answer| answer.event),
            })
        };
        let person = Actor::Person {
            person: PersonId::new(at, [1; RANDOM_BYTES]),
        };
        let agent = Actor::Agent {
            agent: AgentId::new(at, [2; RANDOM_BYTES]),
        };
        assert_eq!(
            refused(item, &answer(), Some(&person), at).map(|problem| problem.error),
            None,
            "the person's answer is taken"
        );
        for actor in [Some(&agent), None] {
            assert_eq!(
                refused(item, &answer(), actor, at).map(|problem| problem.error),
                Some(hive_api::contract::error::ErrorCode::CommandRefused),
                "an answer by {actor:?} is refused"
            );
        }
    }
}
