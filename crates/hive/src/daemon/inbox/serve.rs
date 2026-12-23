//! The routes of the inbox (`hive_api::contract::inbox`): the items that wait, in the order of what
//! their wait costs, one item, its words whole, the standing rules in force, and the two commands of
//! the person, an answer and a deferral.
//!
//! The inbox is served while the installation's setting steer is on, as all that the daemon does
//! for the inbox (`inbox.rs`, The switch). While it is off, each of its routes answers
//! `501 not_built`, and `GET /v1/installation` does not name `inbox`.
//!
//! # The reads
//!
//! Each read answers from the projections of the hub, as of the cursor of the answer. The list
//! holds the items that wait, in the order of `hive_orch::inbox::rank` at the `at` of the answer,
//! those that the person put aside last. That order moves with the clock and with the facts, so a
//! page token names a place in it ([`Spot`]) and never a row: the next page starts after that place
//! in the order as it then stands. An item that moved across that place between two pages comes
//! twice or not at all, and a client that needs the whole list as of one time reads it on one page.
//!
//! The inbox forgets a closed item once its run folded out of memory (`hive_orch::inbox::record`),
//! and `inbox.get` then answers `404 not_found`.
//!
//! An item gives its own words beside its references ([`InboxItemView::said`]): those of its
//! question, of its options and of the answer in force. They are bodies, which the writer of the
//! store alone reads, so a read of an item takes them in steps, between which a hook has its turn
//! ([`Reading`]). A body holds words that a sanitizer passed whole before they were stored
//! (`inbox.rs`, Words), and the read cuts them after that, so no cut hides a part of a secret from
//! the sanitizer. Words that it did not pass, and any other body that the store does not hold, are
//! `null`. `inbox.words` gives the same texts of one item, each to the longer bound of its own
//! ([`WHOLE_MOST`](hive_api::contract::inbox::WHOLE_MOST)), and no other body: it reads those that
//! the item names.
//!
//! An item says when a standing rule takes it, by the clock of the daemon as the tick will
//! ([`Standing::take_of`]).
//!
//! # The commands
//!
//! A command is the person's: a credential of any other actor is refused, `422 command_refused`.
//! It is judged in its job on the writer of the store, against the writer's own copy of the inbox
//! ([`Deciding::inbox`]) and in the order of `hive_orch::inbox::answer`, so two commands on one
//! item are judged in the order in which they were written. The event, `needs_you.answered` or
//! `needs_you.deferred`, stands where the item was raised, in its run, its agent, its session and
//! its turn, so that it folds with the item. Whoever writes an answer to an item keeps that place, as
//! the answer of a rule does (`rule_takes` in `inbox.rs`): the store folds a run with the
//! events that stand in it, so an answer at another place can be missed where its item is told.
//!
//! The words of an answer go to the store as every words of an item do (`inbox.rs`, Words), but only
//! as the person wrote them ([`Words::shows`]). Where the sanitizer holds them back, or would change a
//! part of them, the whole answer is refused, so that no answer stands whose words are lost or are not
//! the person's, and the person writes it again without what looks like a secret. The refusal does not
//! say which part that is.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_api::contract::door::{BODY_MOST, Reached, no_body};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::inbox::{
    AnswerInForce, AnswerRequest, DeferRequest, InboxItemView, ItemState, ItemWords, OptionSaid,
    RuleTakes, RuleView, Said, WayView, Words as SaidWords,
};
use hive_api::contract::query::{
    BadParameter, FromPairs, InboxQuery, NoQuery, Paging, ProjectsQuery, split,
};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::{Route, path_value};
use hive_api::contract::views::{One, Page};
use hive_api::server::lists::{expanded, within};
use hive_api::server::{Answer, Asking, State as Answering, json, problem};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy};
use hive_core::cost::Money;
use hive_core::decider::Decider;
use hive_core::event::Data;
use hive_core::event::needs::{Answered, Deferred};
use hive_core::id::SessionId;
use hive_core::needs::NeedsYouId;
use hive_core::time::Timestamp;
use hive_orch::inbox::answer::{Asked, Refusal, answer, defer};
use hive_orch::inbox::facts::StoreFacts;
use hive_orch::inbox::item::{Entry, Number, State};
use hive_orch::inbox::rank::{Facts as _, Pressure, Ranked, Tier, pressure, rank};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::way::{Way, way};
use hive_store::contract::{Appended, Sanitizer, StoreError};
use hive_store::projections::tree::Tree;
use uuid::Uuid;

use super::{Around, Standing, Unwritten, Words, event};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Deciding, Reading, Reply, Serving};

/// Why a request of the inbox is refused where its path names an item that the inbox does not hold,
/// in the words of both servers.
const NO_ITEM: &str = "No item has this id.";

/// The answer to a command whose id came before with another path or body.
const CONFLICT: &str = "This id of a command came before with another path or body.";

/// What the hub gives the routes of the inbox beside the state of the daemon.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The inbox, as the projections of the hub hold it.
    pub inbox: &'a Inbox,
    /// The facts of its order, from the projections beside it.
    pub facts: StoreFacts<'a>,
    /// The standing rules in force.
    pub standing: &'a Standing,
    /// The sanitizer of the hub, through which the words of an answer pass.
    pub sanitizer: &'a Arc<dyn Sanitizer>,
    /// The entropy of the hub, for the made ids.
    pub entropy: &'a Arc<dyn Entropy>,
}

/// The routes of the inbox.
#[derive(Default)]
pub struct InboxServe;

impl Serve for InboxServe {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Inbox]
    }

    fn stands(&self, steer: bool) -> bool {
        steer
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let (query, body) = (asking.query, asking.body);
        let (route, params) = match asking.passed.reach() {
            Reached::Credential { route, params, .. } | Reached::Code { route, params } => {
                (route, params)
            }
            Reached::Refused {
                problem: refused,
                allow,
            } => return Reply::Whole(problem(&refused, &allow)),
        };
        answered(route, &params, query, body, serving)
            .unwrap_or_else(|refused| Reply::Whole(problem(&refused, &[])))
    }
}

/// The answer of a route, in the order of every route (the module doc of `routes.rs`): the item of
/// its path, its query, its body, and then the route itself.
fn answered(
    route: &'static Route,
    params: &[(&'static str, &str)],
    query: &str,
    body: &[u8],
    serving: &Serving<'_>,
) -> Result<Reply, Problem> {
    let (state, shown) = (serving.state, &serving.inbox);
    let item = || path_value::<NeedsYouId>(params, "item").map_err(|bad| bad.problem());
    match route.id {
        "inbox.list" => {
            let query: InboxQuery = read(route, query)?;
            no_body(body)?;
            listed(state, shown, &query)
        }
        "inbox.rules" => {
            let query: ProjectsQuery = read(route, query)?;
            no_body(body)?;
            rules(state, shown, &query)
        }
        "inbox.get" | "inbox.words" => {
            let item = item()?;
            read::<NoQuery>(route, query)?;
            no_body(body)?;
            let entry = shown.inbox.entry(item).ok_or_else(not_found)?;
            let pressure = pressed(shown, &entry, state.at);
            let number = shown.inbox.number(item).ok_or_else(not_found)?;
            let items = vec![view(state, shown, &entry, number, &pressure)];
            let (cursor, at) = (state.cursor.clone(), state.at);
            let reading: Box<dyn Reading> = if route.id == "inbox.words" {
                spoken(items, SaidWords::whole, move |mut items| {
                    match items.pop() {
                        Some(InboxItemView { item, said, .. }) => {
                            let item = ItemWords { item, said };
                            json(200, &One { cursor, at, item })
                        }
                        None => problem(&not_found(), &[]),
                    }
                })
            } else {
                spoken(items, SaidWords::of, move |mut items| match items.pop() {
                    Some(item) => json(200, &One { cursor, at, item }),
                    None => problem(&not_found(), &[]),
                })
            };
            Ok(Reply::Reading(reading))
        }
        "inbox.answer" => {
            let item = item()?;
            read::<NoQuery>(route, query)?;
            let body: AnswerRequest = taken(body, "an option, words, or both, and what it saw")?;
            command(serving, item, Asks::Answer(body))
        }
        "inbox.defer" => {
            let item = item()?;
            read::<NoQuery>(route, query)?;
            let body: DeferRequest = taken(body, "the time until which the item is put aside")?;
            command(serving, item, Asks::Defer(body.until))
        }
        // The declared rules and their confirmation, which the daemon does not hold yet.
        _ => Err(Problem::new(
            ErrorCode::NotBuilt,
            format!("This build does not serve {} yet.", route.id),
        )),
    }
}

/// The query of a route, by the reader of the route in the table and then as `Q`.
pub(crate) fn read<Q: FromPairs>(route: &Route, query: &str) -> Result<Q, Problem> {
    let pairs = split(query).map_err(|bad| bad.problem())?;
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    (route.query.read)(&pairs).map_err(|bad| bad.problem())?;
    Q::from_pairs(&pairs).map_err(|bad| bad.problem())
}

/// The body of a command as `T`, or its refusal, which names what the route takes and never repeats
/// the body: it may hold words of the person.
fn taken<T: serde::de::DeserializeOwned>(body: &[u8], takes: &str) -> Result<T, Problem> {
    if body.len() > BODY_MOST {
        return Err(Problem::new(
            ErrorCode::BodyTooLarge,
            format!("A body is at most {BODY_MOST} bytes."),
        ));
    }
    serde_json::from_slice(body).map_err(|_| {
        Problem::new(
            ErrorCode::BadBody,
            format!("The body does not read: the route takes {takes}, as JSON."),
        )
    })
}

fn not_found() -> Problem {
    Problem::new(ErrorCode::NotFound, NO_ITEM)
}

/// A place in the order of the list: the tier of an item with its key in that tier, then the time
/// at which it was raised, then its id, as `hive_orch::inbox::rank` orders the items. A page token
/// names it as `i.<tier>.<key>.<raised>.<id>`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Spot {
    tier: u8,
    /// The time of a due item or the end of a deferral, or the pressure below nothing, so that the
    /// largest comes first.
    key: i64,
    raised: i64,
    id: Uuid,
}

impl Spot {
    /// The place of an item in `tier`.
    fn of(tier: Tier, entry: &Entry) -> Self {
        let (tier, key) = match tier {
            Tier::Due { at } => (0, at.unix_millis()),
            Tier::Costly { weight } => (1, i64::try_from(weight.0).map_or(i64::MIN, |w| -w)),
            Tier::Aside { until } => (2, until.unix_millis()),
        };
        Self {
            tier,
            key,
            raised: entry.raised_at.unix_millis(),
            id: Uuid::from_bytes(*entry.raised.id.as_bytes()),
        }
    }

    /// The text of its token.
    fn text(self) -> String {
        let Self {
            tier,
            key,
            raised,
            id,
        } = self;
        format!("i.{tier}.{key}.{raised}.{id}")
    }

    /// The place that a token names, or `None` for a text that no page of the inbox made.
    fn named(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix("i.")?.split('.');
        let spot = Self {
            tier: parts.next()?.parse().ok()?,
            key: parts.next()?.parse().ok()?,
            raised: parts.next()?.parse().ok()?,
            id: parts.next()?.parse().ok()?,
        };
        (parts.next().is_none() && spot.text() == text).then_some(spot)
    }
}

/// `GET /v1/inbox`.
fn listed(state: &Answering<'_>, shown: &Shown<'_>, query: &InboxQuery) -> Result<Reply, Problem> {
    let set = expanded(query.project.as_ref(), state.views.projects())?;
    let after = after(&query.paging)?;
    let most = usize::try_from(query.paging.limit).unwrap_or(usize::MAX);
    let mut page: Vec<(Spot, Entry, Ranked)> = rank(shown.inbox, &shown.facts, state.at)
        .into_iter()
        .filter_map(|ranked| {
            let entry = shown.inbox.entry(ranked.item)?;
            Some((Spot::of(ranked.tier, &entry), entry, ranked))
        })
        .filter(|(spot, entry, _)| {
            after.is_none_or(|after| *spot > after)
                && query.run.is_none_or(|run| entry.run == Some(run))
                && match entry.run.and_then(|run| state.views.project_of(run)) {
                    Some(project) => within(set.as_ref(), project),
                    None => set.is_none(),
                }
        })
        .take(most.saturating_add(1))
        .collect();
    let more = page.len() > most;
    page.truncate(most);
    let next = match page.last() {
        Some((spot, ..)) if more => Some(
            spot.text()
                .try_into()
                .map_err(|_| Problem::new(ErrorCode::Internal, "A page token was not made."))?,
        ),
        _ => None,
    };
    let items = page
        .iter()
        .map(|(_, entry, ranked)| view(state, shown, entry, ranked.number, &ranked.pressure))
        .collect();
    let (cursor, at) = (state.cursor.clone(), state.at);
    let narrowed = set.map(|set| set.into_iter().collect());
    Ok(Reply::Reading(spoken(items, SaidWords::of, move |items| {
        json(
            200,
            &Page {
                cursor,
                at,
                narrowed,
                items,
                next,
            },
        )
    })))
}

/// An item as the API shows it, without its words, and the body of the words of the answer in
/// force, which the item names nowhere else.
type Unspoken = (InboxItemView, Option<BodyRef>);

/// The read that gives `items` their words from the bodies of the store ([`Speaking`]), each text as `cut`
/// gives it, and answers with what `answer` makes of them.
fn spoken(
    items: Vec<Unspoken>,
    cut: fn(&str) -> SaidWords,
    answer: impl FnOnce(Vec<InboxItemView>) -> Answer + Send + 'static,
) -> Box<dyn Reading> {
    let bodies = |(item, answer): &Unspoken| -> Vec<BodyRef> {
        let options = item.options.iter();
        let options = options.flat_map(|option| [option.text.clone(), option.then.clone()]);
        let question = std::iter::once(item.question.clone());
        question.chain(options).chain(answer.clone()).collect()
    };
    Box::new(Speaking {
        wants: items.iter().flat_map(bodies).collect(),
        read: BTreeMap::new(),
        items,
        cut,
        answer: Box::new(answer),
    })
}

/// The read of [`spoken`]. A body that several items name, as the words of the options of each
/// permission, is read once, and of each body the cut text alone is kept.
struct Speaking {
    items: Vec<Unspoken>,
    /// The bodies that are not read yet.
    wants: BTreeSet<BodyRef>,
    /// What was read, and `None` where the store does not give the body or it is no text.
    read: BTreeMap<BodyRef, Option<SaidWords>>,
    cut: fn(&str) -> SaidWords,
    answer: Box<dyn FnOnce(Vec<InboxItemView>) -> Answer + Send>,
}

impl Reading for Speaking {
    fn next(&mut self) -> Option<BodyRef> {
        self.wants.pop_first()
    }

    fn took(&mut self, body: BodyRef, bytes: Option<Vec<u8>>) {
        let text = bytes.and_then(|bytes| String::from_utf8(bytes).ok());
        self.read.insert(body, text.map(|text| (self.cut)(&text)));
    }

    fn answer(self: Box<Self>) -> Answer {
        let words = |body: &BodyRef| self.read.get(body).cloned().flatten();
        let items = (self.items.into_iter())
            .map(|(mut item, answer)| {
                let said = Said {
                    question: words(&item.question),
                    options: item
                        .options
                        .iter()
                        .map(|option| OptionSaid {
                            text: words(&option.text),
                            then: words(&option.then),
                        })
                        .collect(),
                    answer: answer.as_ref().and_then(words),
                };
                item.said = holds_any(&said).then_some(said);
                item
            })
            .collect();
        (self.answer)(items)
    }
}

/// Whether `said` holds a word of the item.
fn holds_any(said: &Said) -> bool {
    said.question.is_some()
        || said.answer.is_some()
        || (said.options.iter()).any(|option| option.text.is_some() || option.then.is_some())
}

/// The place after which the page of `paging` starts.
fn after(paging: &Paging) -> Result<Option<Spot>, Problem> {
    let named = |token: &hive_api::contract::cursor::PageToken| {
        Spot::named(token.as_str()).ok_or_else(|| {
            BadParameter::new(
                "next",
                "the token names no place of the inbox: hand back the next of a page as it came, or start from the first page",
            )
            .problem()
        })
    };
    paging.next.as_ref().map(named).transpose()
}

/// What the wait of an item costs at `at`: nothing for one that no longer waits.
fn pressed(shown: &Shown<'_>, entry: &Entry, at: Timestamp) -> Pressure {
    if entry.state().waits() {
        pressure(entry, &shown.facts, at)
    } else {
        Pressure::default()
    }
}

/// An item as the API shows it at the `at` of the answer, of the number `number` and whose wait costs
/// `pressure`, without its words ([`spoken`]).
fn view(
    state: &Answering<'_>,
    shown: &Shown<'_>,
    entry: &Entry,
    number: Number,
    pressure: &Pressure,
) -> Unspoken {
    let at = state.at;
    let raised = &entry.raised;
    let standing = entry.state();
    let waits = standing.waits();
    let rule_takes = (shown.standing)
        .take_of(shown.inbox, entry, shown.facts.tree, at)
        .map(|(at, take)| RuleTakes {
            rule: take.rule,
            at,
        });
    let words = entry.answer().and_then(|given| given.answer.text.clone());
    let item = InboxItemView {
        item: raised.id,
        number: number.0,
        kind: raised.kind.clone(),
        question: raised.question.clone(),
        options: raised.options.clone(),
        recommended: raised.recommended,
        deadline: raised.deadline,
        raised_at: entry.raised_at,
        project: entry.run.and_then(|run| state.views.project_of(run)),
        run: entry.run,
        agent: entry.agent,
        session: entry.session,
        state: match standing {
            State::Open => ItemState::Open,
            State::Taken(_) => ItemState::Taken,
            State::Answered(_) => ItemState::Answered,
            State::Expired { .. } => ItemState::Expired,
            State::Withdrawn { .. } => ItemState::Withdrawn,
        },
        answer: entry.answer().map(|given| AnswerInForce {
            event: given.event,
            by: given.answer.by.clone(),
            at: given.answer.at,
            choice: given.answer.choice,
        }),
        aside_until: entry
            .deferred
            .filter(|_| waits && entry.deferred_at(at))
            .map(|deferral| deferral.until),
        blocked: u32::try_from(pressure.blocked.len()).unwrap_or(u32::MAX),
        cold_at: pressure
            .blocked
            .iter()
            .filter_map(|agent| shown.facts.cache(*agent, at))
            .map(|cache| cache.cold_at)
            .min(),
        late_costs: (pressure.late_costs > Money::ZERO).then_some(pressure.late_costs),
        unpriced: pressure.unpriced,
        way: match way(shown.inbox, entry) {
            Way::Session => WayView::Session,
            Way::Hive => WayView::Hive,
            Way::Attach => WayView::Attach {
                harness_session: entry
                    .session
                    .and_then(|session| harness_id(shown.facts.tree, session)),
                command: None,
            },
        },
        rule_takes,
        said: None,
    };
    (item, words)
}

/// The harness's own id of a session, where it reported one.
fn harness_id(tree: &Tree, id: SessionId) -> Option<String> {
    let (_, agent) = tree.run_and_agent(id)?;
    let sessions = tree.sessions(agent);
    let session = sessions.into_iter().find(|session| session.id == id)?;
    Some(session.harness_id.as_ref()?.as_str().to_owned())
}

/// `GET /v1/inbox/rules`: the rules in force, each with the items it answered and those it will
/// take. A project narrows them to the rules that hold in it or in a project below it.
fn rules(
    state: &Answering<'_>,
    shown: &Shown<'_>,
    query: &ProjectsQuery,
) -> Result<Reply, Problem> {
    let set = expanded(query.project.as_ref(), state.views.projects())?;
    let standing = shown.standing.rules();
    let entries = shown.inbox.entries();
    // The items of each rule, by the rule that answered or will take each.
    let of_rule: Vec<_> = entries
        .iter()
        .flat_map(|entry| {
            let gave = entry
                .answers
                .iter()
                .filter_map(|given| match &given.answer.by {
                    Decider::Rule { rule, project } => Some((rule.clone(), *project)),
                    _ => None,
                });
            let will = (shown.standing)
                .take_of(shown.inbox, entry, shown.facts.tree, state.at)
                .map(|(_, take)| (take.rule, take.project));
            let mut rules: Vec<_> = gave.chain(will).collect();
            rules.dedup();
            rules
                .into_iter()
                .map(|rule| (rule, entry.raised.id))
                .collect::<Vec<_>>()
        })
        .collect();
    let items = standing
        .declared()
        .iter()
        .filter(|declared| {
            set.as_ref().is_none_or(|set| {
                (set.iter()).any(|project| standing.holds(&declared.rule, *project))
            })
        })
        .map(|declared| {
            let rule = (declared.rule.name.clone(), declared.rule.project);
            RuleView {
                file: declared.file.clone(),
                line: declared.line,
                says: declared.rule.form.says(),
                answered: of_rule
                    .iter()
                    .filter(|(of, _)| *of == rule)
                    .map(|(_, item)| *item)
                    .collect(),
                rule: rule.0,
                project: rule.1,
            }
        })
        .collect();
    Ok(Reply::Whole(json(
        200,
        &Page::<RuleView> {
            cursor: state.cursor.clone(),
            at: state.at,
            narrowed: set.map(|set| set.into_iter().collect()),
            items,
            next: None,
        },
    )))
}

/// What a command of the inbox asks.
enum Asks {
    Answer(AnswerRequest),
    Defer(Timestamp),
}

/// The clock of one command: the time of its request.
pub(crate) struct At(pub(crate) Timestamp);

impl Clock for At {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// The command `asks` on `item`, whose job judges it and writes its event.
fn command(serving: &Serving<'_>, item: NeedsYouId, asks: Asks) -> Result<Reply, Problem> {
    let (state, shown) = (serving.state, &serving.inbox);
    // An item that nothing names is `404` before any rule of the route is asked. The writer may
    // hold an item that the projections do not yet, so the job judges it again.
    shown.inbox.entry(item).ok_or_else(not_found)?;
    let Some(actor @ Actor::Person { .. }) = serving.actor.cloned() else {
        return Err(Problem::new(
            ErrorCode::CommandRefused,
            "An item is answered and put aside by the person: no session does either.",
        ));
    };
    let (node, at) = (state.installation.node, state.at);
    let (sanitizer, entropy) = (Arc::clone(shown.sanitizer), Arc::clone(shown.entropy));
    let conflict = problem(&Problem::new(ErrorCode::CommandConflict, CONFLICT), &[]);
    Ok(Reply::Command(Command::deciding(
        move |deciding| {
            let mut judged = Err(Refusal::Unknown);
            deciding.inbox(&mut |inbox| judged = judge(inbox, item, &asks, at))?;
            let entry = match judged {
                Ok(entry) => entry,
                Err(refusal) => return Ok(Decided::Refused(problem(&refused(&refusal), &[]))),
            };
            let around = Around {
                node,
                clock: &At(at),
                entropy: entropy.as_ref(),
                sanitizer: sanitizer.as_ref(),
            };
            match recorded(deciding, &entry, asks, actor, &around)? {
                Ok(decided) => Ok(decided),
                Err(refusal) => Ok(Decided::Refused(problem(&refusal, &[]))),
            }
        },
        conflict,
    )))
}

/// Whether the inbox takes what a command asks (`hive_orch::inbox::answer`).
fn judge(inbox: &Inbox, item: NeedsYouId, asks: &Asks, at: Timestamp) -> Result<Entry, Refusal> {
    match asks {
        Asks::Answer(body) => answer(
            inbox,
            item,
            &Asked {
                choice: body.choice,
                words: words_of(body).is_some(),
                seen: body.seen,
            },
            at,
        ),
        Asks::Defer(until) => defer(inbox, item, *until, at),
    }
}

/// The words of an answer, where it gives any.
fn words_of(body: &AnswerRequest) -> Option<&str> {
    body.text.as_deref().filter(|text| !text.trim().is_empty())
}

/// The problem of a command that the inbox does not take.
fn refused(refusal: &Refusal) -> Problem {
    let code = match refusal {
        Refusal::Unknown => return not_found(),
        Refusal::Conflict(_) => ErrorCode::CommandConflict,
        _ => ErrorCode::CommandRefused,
    };
    Problem::new(code, refusal.to_string())
}

/// Writes the event of a command that the inbox takes on the item `entry`, in the run, the agent, the
/// session and the turn of its raise, or gives the refusal of an answer whose words the sanitizer does
/// not pass as they are.
fn recorded(
    deciding: &mut dyn Deciding,
    entry: &Entry,
    asks: Asks,
    actor: Actor,
    around: &Around<'_>,
) -> Result<Result<Decided, Problem>, StoreError> {
    let unwritten = |error: Unwritten| StoreError::new(error);
    let item = entry.raised.id;
    let data = match asks {
        Asks::Answer(body) => {
            let text = match words_of(&body) {
                None => None,
                Some(text) => {
                    let words = Words::of(around.sanitizer, text);
                    if !words.shows(text) {
                        return Ok(Err(Problem::new(
                            ErrorCode::CommandRefused,
                            "The words of the answer were not taken, as a part of them looks like a secret: nothing is recorded. Answer without that part, or choose an option alone.",
                        )));
                    }
                    let kept = words.body(deciding.blobs(), around.entropy);
                    Some(kept.map_err(unwritten)?)
                }
            };
            Data::NeedsYouAnswered(Answered::new(item, body.choice, text))
        }
        Asks::Defer(until) => Data::NeedsYouDeferred(Deferred { item, until }),
    };
    let place = (entry.run, entry.agent, entry.session, entry.turn);
    let event = event(around, around.clock.now(), place, Some(actor), data).map_err(unwritten)?;
    let text = serde_json::to_string(&event).map_err(StoreError::new)?;
    match deciding.writer().append(vec![text])?.first() {
        Some(Appended::New(at)) => Ok(Ok(Decided::Recorded {
            event: event.id,
            at: *at,
        })),
        other => Err(StoreError::new(format!(
            "the event of a command of the inbox was not new: {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_names_a_place_in_the_order_and_no_other_text_does() {
        let id = Uuid::from_bytes([7; 16]);
        let spot = |tier, key, raised| Spot {
            tier,
            key,
            raised,
            id,
        };
        let ordered = [
            spot(0, 5, 9),
            spot(0, 6, 1),
            spot(1, i64::MIN, 0),
            spot(1, -40, 3),
            spot(1, -40, 4),
            spot(1, 0, 1),
            spot(2, 1, 1),
        ];
        assert!(ordered.is_sorted(), "a place compares as the order runs");
        for spot in ordered {
            let text = spot.text();
            assert!(
                hive_api::contract::cursor::PageToken::try_from(text.clone()).is_ok(),
                "{text} is a page token"
            );
            assert_eq!(Spot::named(&text), Some(spot), "{text}");
        }
        for text in [
            "",
            "i.",
            "i.1.2.3",
            "p.1.07070707-0707-0707-0707-070707070707",
            "i.1.+2.3.07070707-0707-0707-0707-070707070707",
            "i.1.2.3.07070707-0707-0707-0707-070707070707.4",
        ] {
            assert_eq!(Spot::named(text), None, "{text:?}");
        }
    }
}
