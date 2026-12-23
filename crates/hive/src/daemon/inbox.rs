//! The inbox in the daemon: what the jobs of the writer write for the needs-you items of phase 2
//! (`docs/concepts/needs-you.md`). The inbox of `hive-orch` decides (`hive_orch::inbox`) and the
//! daemon acts: after the events of a job, the job asks the writer's own copy of the inbox what to
//! raise and what falls due, and writes it in the same job (`hub.rs`, the function `inboxed`).
//!
//! # The standing rules
//!
//! The registry gives the rules in force with each snapshot ([`InForce`]): at the start of the
//! daemon, and again after each scan that changed a definition file. A rule that takes the
//! recommendation of an item after a wait answers it in the first job after that wait that reads
//! the inbox, at the latest on the tick ([`rule_takes`]). The answer is the event
//! `needs_you.answered` by the rule, at the time at which the daemon writes it, and the item stays in
//! the inbox until the person overturns it or closes it.
//!
//! **The wait is the daemon's to measure** ([`Standing`]). A hook states the time at which it was
//! fired, and any process with the token can send one, so that time dates the events of the hook
//! and decides nothing here: whether a deadline passed and whether a wait is over is asked of the
//! clock of the daemon, on the tick and in the job of a hook alike. (An item whose cause went away
//! is withdrawn as soon as the log says so, whatever the time of the event.) The raise of an item
//! in the job of a hook is dated by the hook too, so the daemon also keeps when its own clock saw
//! it raised, and the wait passes from the later of the two. A hook that states a time ahead, or
//! one long gone, brings no take forward.
//!
//! **The person sees an item before a rule takes it.** After a start of the daemon, and after a scan
//! gave other rules than those that stood, no rule takes anything before its wait has passed once
//! more, or [`SEEN_FIRST`] where that is less. What gathered while the daemon was off, and what
//! waited when a rule came into force, is then in the inbox for that long first. What the daemon saw
//! of a raise is kept in memory, so after a start this is all that holds for an item that a hook had
//! dated back.
//!
//! An item of a run that the tree of the projections does not hold is left to the person, as its
//! project is not known, and a rule of that project may ask about it. That is an item whose run was
//! folded (`hub/fold.rs`) as well.
//!
//! **No rule of a file answers until the person confirmed it.** A definition file lies where a
//! session can write it, so a session could write the rule that grants what it asks, or that takes
//! the recommendation of its own question. No build asks for the confirmation yet, so of the rules
//! of the files only those that always ask are in force ([`InForce::unconfirmed`]). Beside that, no
//! rule answers a permission: the inbox gives the rules no call, and a rule answers no permission
//! whose call it is not given (`hive_orch::inbox::due::take_of`).
//!
//! # The switch
//!
//! It is off until phase 2: the installation's setting steer, which the door holds
//! ([`Door::steer`]) and which no daemon of this build turns on. While it is off, nothing is raised
//! and nothing falls due. The projection follows the log all the same, as it decides nothing.
//!
//! A budget that is reached raises an item in the job that writes `budget.reached` ([`of_budget`]). One
//! that was reached while the switch was off raises none later.
//!
//! A request for a permission that a rule refused raises nothing: the harness has its answer
//! ([`refused`]). Where a daemon took the hook of the request too late and raised an item, and the
//! shim of the hook had refused it, the job that takes the hook from the spool withdraws the item
//! ([`withdraws`]).
//!
//! # Words
//!
//! The question of an item and its options are words, which a record never carries: each is a
//! body, which only a sanitizer's pass lets into the store ([`Passed`]). The hub holds the
//! sanitizer that it was given ([`Given::sanitizer`]), and the sanitizer of phase 1 where it was
//! given none, which passes nothing. Words go to the store only as [`Words`], which holds them only
//! where the sanitizer passed them. Words that it did not pass stay out of the store, and the item
//! keeps its facts and a reference that names no content: the scheme [`WITHHELD`] and a digest
//! drawn from the entropy of the job, so that no reference can be matched against the words.
//!
//! The doc of [`BodyRef`] says that only the store makes a reference. The store has no way yet to
//! make one that names no content: its one way, [`Blobs::put`], takes words that passed. So the
//! daemon makes the withheld reference here, until the store gives that way in a later change. A
//! reader resolves it to [`BlobError::Unknown`], as any reference that the store does not hold, so
//! no read of an item breaks.
//!
//! # A call that is not shown
//!
//! The question of a permission shows the call and not only its tool: the body that a report of the
//! request gave (`permission.reported`). The adapter hands the words of the call over beside the
//! request ([`Asked`]), and the job that takes the request passes them through the sanitizer,
//! stores them and writes the report ([`reports`]), before the inbox raises the item. Where no
//! report gave the call, where the store does not hold it, where the question with the call is longer
//! than the API gives of one text ([`WHOLE_MOST`]), and where the sanitizer did not pass the
//! question as it is, the item offers no option that lets the call run, only the one that refuses it.
//! So no surface offers a yes to a call that it cannot show to its end, and the daemon takes none;
//! the person allows the call in the session itself. Words that the sanitizer rewrote are not the
//! call: an agent that knows what a mask covers could write a command under it. So no report is
//! written of them. A question is never cut before it is stored with
//! such an option beside it: a surface would show it as whole.
//!
//! # A call that a rule holds
//!
//! Where a rule of the interceptor held the call for the person, the question names the rule and
//! gives its reason, before the words of the call ([`held`]). The reason is a part of the question,
//! so it passes the sanitizer with it, and a question that it makes too long offers no yes.
//!
//! [`Door::steer`]: hive_api::contract::door::Door::steer
//! [`Given::sanitizer`]: super::hub::Given::sanitizer

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_adapter::Asked;
use hive_api::contract::inbox::WHOLE_MOST;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::needs::{Answered, Expired, Withdrawn};
use hive_core::event::permission::{ReportOn, Reported};
use hive_core::event::{
    Data, Event, EventError, EventFields, EventId, KindName, ReportKey, Source,
};
use hive_core::id::{NodeId, ProjectId, RunId};
use hive_core::needs::{
    NeedsError, NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields,
};
use hive_core::spine::Project;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::due::{Due, Projects, Take, cause, due, take_of, takes};
use hive_orch::inbox::item::{Entry, State};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::rules::{Form, Scope, StandingRule};
use hive_orch::inbox::source::{Id, PERMISSION_OPTIONS, Question, Raise, permissions};
use hive_registry::kinds::inbox::DeclaredRule;
use hive_store::contract::{BlobError, Blobs, Passed, Sanitizer};
use hive_store::projections::tree::Tree;

use held::{Hold, Holds};

pub mod held;
pub mod refused;

/// The scheme of a reference to words that the sanitizer did not pass, which the store never
/// held: it names no content.
pub const WITHHELD: &str = "withheld";

/// The random bytes of the digest of a withheld reference: 40 hexadecimal digits.
const WITHHELD_BYTES: usize = 20;

/// Why the inbox wrote nothing in a job. The job fails, and what it wrote is dropped.
#[derive(Debug)]
pub enum Unwritten {
    /// The system gave no randomness for a made id or a withheld reference.
    NoEntropy(NoEntropy),
    /// The store did not take a body.
    Body(BlobError),
    /// An item that the inbox composed breaks a rule of an item.
    Item(NeedsError),
    /// An event that the inbox composed breaks a rule of its kind.
    Event(EventError),
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEntropy(_) => f.write_str("the system gave no randomness for the inbox"),
            Self::Body(error) => write!(f, "the store did not take a body of the inbox: {error}"),
            Self::Item(error) => write!(f, "an item of the inbox breaks its rules: {error:?}"),
            Self::Event(error) => write!(f, "an event of the inbox breaks its kind: {error:?}"),
        }
    }
}

impl std::error::Error for Unwritten {}

/// Words on their way to the store: held only where a sanitizer passed them.
///
/// The one way to make it is [`Words::of`], which asks the sanitizer: words that it did not pass
/// are dropped there, so no value of this type carries words that no sanitizer passed.
pub enum Words {
    /// Words that the sanitizer passed.
    Passed(Passed),
    /// Words that it did not pass, which this value no longer holds.
    Withheld,
}

impl Words {
    /// The words, as the sanitizer judged them: held where it passed them, dropped where not.
    pub fn of(sanitizer: &dyn Sanitizer, words: &str) -> Self {
        Passed::through(sanitizer, words.as_bytes().to_vec()).map_or(Self::Withheld, Self::Passed)
    }

    /// Whether the sanitizer passed `words` as they are, and masked nothing in them.
    pub fn shows(&self, words: &str) -> bool {
        matches!(self, Self::Passed(passed) if passed.body() == words.as_bytes())
    }

    /// The reference of the words: the store's, once it holds the words that passed, or a
    /// withheld reference drawn from `entropy`, with nothing stored.
    pub fn body(self, blobs: &mut dyn Blobs, entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
        match self {
            Self::Passed(passed) => blobs.put(passed).map_err(Unwritten::Body),
            Self::Withheld => withheld(entropy),
        }
    }
}

/// A reference that names no content: the scheme [`WITHHELD`] and a digest drawn from `entropy`.
pub fn withheld(entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
    let mut bytes = Vec::with_capacity(WITHHELD_BYTES);
    while bytes.len() < WITHHELD_BYTES {
        bytes.extend_from_slice(&entropy.draw().map_err(Unwritten::NoEntropy)?);
    }
    bytes.truncate(WITHHELD_BYTES);
    let mut text = format!("{WITHHELD}:");
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(BodyRef::try_from(text)
        .unwrap_or_else(|_| unreachable!("a withheld reference is a reference")))
}

/// The standing rules in force, with the project tree by which their projects hold, as one snapshot
/// of the registry gives both.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InForce {
    rules: Vec<StandingRule>,
    /// The same rules in the same order, each with the file and the line at which it stands.
    declared: Vec<DeclaredRule>,
    /// The project above each project that has one.
    above: BTreeMap<ProjectId, ProjectId>,
}

impl InForce {
    /// The rules `rules` over the project tree `projects`.
    pub fn new(declared: Vec<DeclaredRule>, projects: &[Project]) -> Self {
        let above = projects
            .iter()
            .filter_map(|project| Some((project.id, project.parent?)))
            .collect();
        Self {
            rules: declared.iter().map(|one| one.rule.clone()).collect(),
            declared,
            above,
        }
    }

    /// What of the rules `declared` of the definition files holds over the project tree `projects`
    /// while the person confirmed none of them: those that always ask, and none that answers, by a
    /// yes or by taking a recommendation. It is the one place that holds them back.
    pub fn unconfirmed(mut declared: Vec<DeclaredRule>, projects: &[Project]) -> Self {
        declared.retain(|one| !answers(&one.rule));
        Self::new(declared, projects)
    }

    /// The rules.
    pub fn rules(&self) -> &[StandingRule] {
        &self.rules
    }

    /// The rules, each with where it stands.
    pub fn declared(&self) -> &[DeclaredRule] {
        &self.declared
    }

    /// Whether `rule` holds in `project`: everywhere, or in it or a project above it. A rule of a scope
    /// that this does not know holds nowhere. The list of the rules asks this and no answer does: what a rule
    /// asks or answers, `hive_orch::inbox::rules` decides.
    pub fn holds(&self, rule: &StandingRule, project: ProjectId) -> bool {
        if let Scope::Projects(named) = &rule.scope {
            return (self.upwards(project).iter()).any(|one| named.contains(one));
        }
        matches!(rule.scope, Scope::Everywhere)
    }

    /// `project` and the projects above it, nearest first.
    fn upwards(&self, project: ProjectId) -> Vec<ProjectId> {
        let mut projects = Vec::new();
        let mut next = Some(project);
        while let Some(project) = next {
            // The registry gives a tree with no loop, and one that it gave would end here.
            if projects.contains(&project) {
                break;
            }
            projects.push(project);
            next = self.above.get(&project).copied();
        }
        projects
    }

    /// The wait of the rule that takes `take`: the longest, where several have its name.
    fn wait(&self, take: &Take) -> Option<Duration> {
        self.rules
            .iter()
            .filter(|rule| rule.name == take.rule && rule.project == take.project)
            .filter_map(|rule| match rule.form {
                Form::Recommended { after, .. } => Some(after),
                Form::Yes { .. } | Form::Ask { .. } => None,
            })
            .max()
    }

    /// The projects of the runs of `tree`, as the rules ask them.
    pub fn over<'a>(&'a self, tree: &'a Tree) -> Filed<'a> {
        Filed { rules: self, tree }
    }
}

/// Whether `rule` answers for the person, by a yes or by taking a recommendation, and so waits for
/// the person's confirmation.
pub fn answers(rule: &StandingRule) -> bool {
    match rule.form {
        Form::Yes { .. } | Form::Recommended { .. } => true,
        Form::Ask { .. } => false,
    }
}

/// For how long after a start of the daemon, and after its standing rules changed, no rule takes a
/// recommendation, or for the wait of the rule where that is less: 15 minutes, in milliseconds.
pub const SEEN_FIRST: u64 = 15 * 60_000;

/// The standing rules as the hub holds them: those in force, and what the clock of the daemon says
/// of when they may take a recommendation (the module doc, The standing rules). A clone holds the
/// rules that stood when it was made, and shares what is learned of the raises.
#[derive(Clone, Debug)]
pub struct Standing {
    rules: Arc<InForce>,
    /// When the daemon started, or when a scan gave these rules, by the clock of the daemon.
    since: Timestamp,
    /// When the clock of the daemon saw each item raised whose raise the job of a hook wrote, for
    /// as long as the item is open.
    raised: Arc<Mutex<BTreeMap<NeedsYouId, Timestamp>>>,
}

impl Standing {
    /// The rules `rules` of a daemon that starts at `now`.
    pub fn new(rules: Arc<InForce>, now: Timestamp) -> Self {
        Self {
            rules,
            since: now,
            raised: Arc::default(),
        }
    }

    /// The rules in force from `now` on. Rules that say what those before said, over the same
    /// project tree, came into force when those did, also where they stand at other lines now.
    pub fn define(&mut self, rules: Arc<InForce>, now: Timestamp) {
        if (&rules.rules, &rules.above) != (&self.rules.rules, &self.rules.above) {
            self.since = now;
        }
        self.rules = rules;
    }

    /// The rules in force.
    pub fn rules(&self) -> &Arc<InForce> {
        &self.rules
    }

    /// What the clock of the daemon saw raised.
    fn saw(&self) -> MutexGuard<'_, BTreeMap<NeedsYouId, Timestamp>> {
        self.raised.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the clock of the daemon saw `item` raised, where a job of a hook raised it.
    #[cfg(test)]
    pub(crate) fn saw_raised(&self, item: NeedsYouId) -> Option<Timestamp> {
        self.saw().get(&item).copied()
    }

    /// Keeps that the clock of the daemon saw each of `items` raised at `now`, and forgets each
    /// item that is open no more in `inbox`, which holds them.
    pub fn raised(&self, items: &[NeedsYouId], inbox: &Inbox, now: Timestamp) {
        let mut raised = self.saw();
        raised.extend(items.iter().map(|item| (*item, now)));
        raised.retain(|item, _| {
            let entry = inbox.entry(*item);
            entry.is_some_and(|entry| entry.state() == State::Open)
        });
    }

    /// What the rules take at `now` by the clock of the daemon, of the items of `inbox`, whose runs
    /// `tree` files.
    pub fn takes(&self, inbox: &Inbox, tree: &Tree, now: Timestamp) -> Vec<Take> {
        let rules = &self.rules.rules;
        let recommend = |rule: &StandingRule| matches!(rule.form, Form::Recommended { .. });
        if !rules.iter().any(recommend) {
            return Vec::new();
        }
        let mut taken = takes(inbox, rules, &self.rules.over(tree), now);
        let raised = self.saw();
        taken.retain(|take| {
            self.earliest(take, raised.get(&take.item))
                .is_some_and(|at| at <= now)
        });
        taken
    }

    /// The first time at which the clock of the daemon lets a rule take `take`, whatever the time of
    /// the raise says: once the person had time to see it, and once the wait of the rule passed from
    /// `raised`, where that clock saw the item raised. `None` where no rule with a wait takes it.
    fn earliest(&self, take: &Take, raised: Option<&Timestamp>) -> Option<Timestamp> {
        let wait = self.rules.wait(take)?;
        let first = Duration::from_millis(SEEN_FIRST).map_or(wait, |first| wait.min(first));
        let seen = self.since.checked_add(first)?;
        match raised {
            Some(raised) => Some(seen.max(raised.checked_add(wait)?)),
            None => Some(seen),
        }
    }

    /// When a rule takes the recommendation of `entry`, an item of `inbox` whose runs `tree` files,
    /// and what it takes, as [`Standing::takes`] will: for a surface that shows it to the person
    /// before. `None` where no rule will, also where the item expires before that.
    pub fn take_of(
        &self,
        inbox: &Inbox,
        entry: &Entry,
        tree: &Tree,
        now: Timestamp,
    ) -> Option<(Timestamp, Take)> {
        let (at, take) = take_of(inbox, entry, &self.rules.rules, &self.rules.over(tree), now)?;
        let at = at.max(self.earliest(&take, self.saw().get(&take.item))?);
        let expires = entry.raised.deadline.is_some_and(|deadline| deadline <= at);
        (!expires).then_some((at, take))
    }
}

/// The projects of a run: that of its start as the tree files it, and those above it in the
/// project tree of the registry. A run that the tree does not hold has none that is known.
pub struct Filed<'a> {
    rules: &'a InForce,
    tree: &'a Tree,
}

impl Projects for Filed<'_> {
    fn of(&self, run: RunId) -> Option<Vec<ProjectId>> {
        Some(self.rules.upwards(self.tree.run(run)?.project))
    }
}

/// What a job of the writer is given to write for the inbox: the node of the home, the clock and
/// the entropy of the job, and the sanitizer of the hub.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    /// The node of the home.
    pub node: NodeId,
    /// The clock: the time of a raise, and of the made ids.
    pub clock: &'a dyn Clock,
    /// The entropy of the made ids and of the withheld references.
    pub entropy: &'a dyn Entropy,
    /// The sanitizer, which passes the words of an item, or nothing.
    pub sanitizer: &'a dyn Sanitizer,
}

/// The most bytes that the question shows of the start of a call that is too long to be shown whole.
const START_MOST: usize = 16_384;

/// What a session asks to do with a tool, where the question is one for a permission, a report of the
/// request gave it as a body, and `blobs` holds that body.
fn call_of(question: &Question, blobs: &dyn Blobs) -> Option<String> {
    let Question::Permission {
        asked: Some(body), ..
    } = question
    else {
        return None;
    };
    let call = String::from_utf8(blobs.get(body).ok()?).ok()?;
    (!call.trim().is_empty()).then_some(call)
}

/// The words of a question before the sanitizer saw them, so the type has no `Debug`: a line of the
/// daemon's log would hold them as they came.
pub struct Asks {
    /// The words.
    pub text: String,
    /// Whether they show all that a yes would grant.
    pub shown: bool,
}

/// The words of a question. That of a permission shows `call`, what the session asks to do, on the
/// lines after the first and as it was asked, since the person grants the call and not its tool.
/// Where a rule holds the call, `hold`, the question says which one and why before the call.
/// Where Hive does not hold the call, and where it is too long to be shown to its end, the question
/// says so in full words.
pub fn asked(question: &Question, call: Option<&str>, hold: Option<&Hold>) -> Asks {
    let tool = match question {
        Question::Permission { tool, .. } => tool,
        Question::Done => {
            return Asks {
                text: "A session is done and waits for you.".to_owned(),
                shown: true,
            };
        }
    };
    let asks = format!("A session asks for the permission to use the tool {tool}");
    let held = hold.map_or_else(String::new, |Hold { rule, reason }| {
        let rule = rule.as_str();
        format!("\nThe rule {rule} leaves the call to you, for this reason: {reason}")
    });
    let elsewhere =
        "so it can be refused here and not allowed: read it, and allow it, in the session itself";
    let Some(call) = call else {
        return Asks {
            text: format!(
                "{asks}. Hive does not hold what it would do with the tool, {elsewhere}.{held}"
            ),
            shown: false,
        };
    };
    let whole = match hold {
        Some(_) => format!("{asks}.{held}\nThis is the call:\n{call}"),
        None => format!("{asks}, for this call:\n{call}"),
    };
    if whole.len() <= WHOLE_MOST {
        return Asks {
            text: whole,
            shown: true,
        };
    }
    // The body passed the sanitizer whole before it was stored, so a cut of it splits nothing that
    // the sanitizer would have found.
    let start = &call[..call.floor_char_boundary(START_MOST)];
    let begins = if hold.is_some() {
        "\nThe call begins"
    } else {
        " It begins"
    };
    Asks {
        text: format!(
            "{asks}, for a call of {} bytes. That is more than Hive shows of one text, {elsewhere}.{held}{begins}:\n{start}",
            call.len()
        ),
        shown: false,
    }
}

/// The reports of what the requests for a permission among `events` would do, from the words that the
/// adapter handed over beside them: `permission.reported` on each request, from its source and at
/// its time, with the words as a body in `blobs`. Words that the sanitizer did not pass as they are
/// are dropped, with no body and no report, and so are words of no request of `events`.
pub fn reports(
    events: &[Event],
    asked: Vec<Asked>,
    blobs: &mut dyn Blobs,
    sanitizer: &dyn Sanitizer,
) -> Result<Vec<Event>, Unwritten> {
    let mut reports = Vec::new();
    for Asked { request, words, .. } in asked {
        let Some(of) = events.iter().find(|event| {
            event.id == request && matches!(event.data, Data::PermissionRequested(_))
        }) else {
            continue;
        };
        let asked = Words::of(sanitizer, &words);
        if !asked.shows(&words) {
            continue;
        }
        let Words::Passed(passed) = asked else {
            continue;
        };
        let mut fields = of.clone().into_fields();
        fields.id = EventId::reported(&ReportKey {
            about: request,
            kind: KindName::of::<Reported>(),
            source: of.source.clone(),
        });
        fields.data = Data::PermissionReported(Reported {
            about: request,
            on: ReportOn::Requested {
                asked: Some(blobs.put(passed).map_err(Unwritten::Body)?),
            },
        });
        reports.push(Event::new(fields).map_err(Unwritten::Event)?);
    }
    Ok(reports)
}

/// The events `needs_you.raised` of what the inbox raises now: an item for each request for a
/// permission that waits and has none, in the order of the requests, but for one that a rule
/// refused by `settled`. The question of one that a rule holds says why, as `holds` has it. Each
/// body is put in `blobs` where the sanitizer passed it.
pub fn raises(
    inbox: &Inbox,
    settled: &refused::Settled,
    holds: &Holds,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    permissions(inbox)
        .into_iter()
        .filter(|raise| match raise.kind {
            NeedsYouKind::Permission { request } => !settled.is_refused(request),
            _ => true,
        })
        .map(|raise| {
            let hold = holds.of(&raise);
            raised(raise, hold, blobs, around)
        })
        .collect()
}

/// The event that raises one item, at the time of the clock.
fn raised(
    raise: Raise,
    hold: Option<&Hold>,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Event, Unwritten> {
    let entropy = around.entropy;
    let id = match raise.id {
        Id::Derived(id) => id,
        Id::Made => made(around)?.id(NeedsYouId::new),
    };
    let call = call_of(&raise.question, blobs);
    let asks = asked(&raise.question, call.as_deref(), hold);
    let question = Words::of(around.sanitizer, &asks.text);
    // Nobody grants a call that the item does not show (the module doc, A call that is not shown).
    let grants = !matches!(raise.question, Question::Permission { .. })
        || (asks.shown && question.shows(&asks.text));
    let question = question.body(blobs, entropy)?;
    let mut options = Vec::with_capacity(raise.options.len());
    let [(allow, _), _] = PERMISSION_OPTIONS;
    for (text, then) in (raise.options.iter()).filter(|(text, _)| grants || text != allow) {
        options.push(NeedsYouOption {
            text: Words::of(around.sanitizer, text).body(blobs, entropy)?,
            then: Words::of(around.sanitizer, then).body(blobs, entropy)?,
        });
    }
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: raise.kind,
        question,
        options,
        recommended: raise.recommended,
        deadline: raise.deadline,
    })
    .map_err(Unwritten::Item)?;
    event(
        around,
        around.clock.now(),
        (raise.run, raise.agent, raise.session, raise.turn),
        None,
        Data::NeedsYouRaised(item),
    )
}

/// The event that raises the item of a budget that `reached`, an event `budget.reached`, says was
/// reached, with `words` as its question. It has no options, since the person changes the cap by a
/// command or in a file, and that of a day goes with its day.
pub fn of_budget(
    reached: &Event,
    words: &str,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Option<Event>, Unwritten> {
    let Data::BudgetReached(budget) = &reached.data else {
        return Ok(None);
    };
    let item = RaisedItem::new(RaisedItemFields {
        id: made(around)?.id(NeedsYouId::new),
        kind: NeedsYouKind::Budget {
            reached: reached.id,
        },
        question: Words::of(around.sanitizer, words).body(blobs, around.entropy)?,
        options: Vec::new(),
        recommended: None,
        deadline: budget.day.as_ref().map(|day| day.until),
    })
    .map_err(Unwritten::Item)?;
    let raised = Data::NeedsYouRaised(item);
    let place = (reached.run, None, None, None);
    event(around, around.clock.now(), place, None, raised).map(Some)
}

/// The refusal of requests for a permission by the shim of their hook, which no daemon answered in
/// time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    /// The requests.
    requests: Vec<EventId>,
    /// When the shim refused them, and its decision in the log.
    decision: (Timestamp, EventId),
}

impl Refusal {
    /// The refusal by `decision` of the requests that `events`, those of one hook, hold.
    pub fn of(events: &[Event], decision: (Timestamp, EventId)) -> Self {
        let requests = events
            .iter()
            .filter(|event| matches!(event.data, Data::PermissionRequested(_)))
            .map(|event| event.id)
            .collect();
        Self { requests, decision }
    }
}

/// The events that withdraw each item that waits about a request of `refusal`: a daemon that took
/// the hook too late raised it, and the harness has the refusal of the shim and asks nobody.
pub fn withdraws(
    inbox: &Inbox,
    refusal: &Refusal,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let (at, cause) = refusal.decision;
    let items = (refusal.requests.iter()).flat_map(|request| inbox.items_about(*request));
    items
        .filter_map(|item| inbox.entry(item))
        .filter(|entry| entry.state().waits())
        .map(|entry| {
            let item = entry.raised.id;
            let place = (entry.run, entry.agent, entry.session, entry.turn);
            let withdrawn = Data::NeedsYouWithdrawn(Withdrawn { item, cause });
            event(around, at, place, None, withdrawn)
        })
        .collect()
}

/// The events of what falls due at `now` by the clock of the daemon: the expiry of an item at its
/// deadline, and the withdrawal of an item at the time of the event that took its cause away, in
/// the order of the numbers of the items. A withdrawal is no wait: the event is in the log, so it
/// counts at once, also where the hook of the job of `around` states a time ahead of the clock of
/// the daemon, and also where that time is past a deadline that has not passed.
pub fn falls_due(
    inbox: &Inbox,
    now: Timestamp,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events = Vec::new();
    for thing in due(inbox, now.max(around.clock.now())) {
        let item = match thing {
            Due::Expire { item } | Due::Withdraw { item, .. } => item,
        };
        let Some(entry) = inbox.entry(item) else {
            continue;
        };
        let ahead = entry.raised.deadline.is_some_and(|deadline| deadline > now);
        let thing = match (thing, cause(inbox, &entry)) {
            (Due::Expire { item }, Some((_, cause))) if ahead => Due::Withdraw { item, cause },
            (Due::Expire { .. }, None) if ahead => continue,
            (thing, _) => thing,
        };
        let place = (entry.run, entry.agent, entry.session, entry.turn);
        let (at, data) = match thing {
            Due::Expire { item } => (
                entry.raised.deadline.unwrap_or(now),
                Data::NeedsYouExpired(Expired { item }),
            ),
            Due::Withdraw { item, cause: by } => (
                cause(inbox, &entry).map_or(now, |(at, _)| at),
                Data::NeedsYouWithdrawn(Withdrawn { item, cause: by }),
            ),
        };
        events.push(event(around, at, place, None, data)?);
    }
    Ok(events)
}

/// The events of what the standing rules take at `now` by the clock of the daemon: each the answer
/// of its rule to the item, at `now`, in the run, the agent, the session and the turn of its raise, with
/// the recommended option and no words, in the order of the numbers of the items. What falls due at `now` ([`falls_due`]) is written before, as an item
/// whose deadline passed expires and is not taken.
pub fn rule_takes(
    inbox: &Inbox,
    (standing, tree): (&Standing, &Tree),
    now: Timestamp,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events = Vec::new();
    for take in standing.takes(inbox, tree, now) {
        let Some(entry) = inbox.entry(take.item) else {
            continue;
        };
        events.push(event(
            around,
            now,
            (entry.run, entry.agent, entry.session, entry.turn),
            Some(Actor::Rule {
                rule: take.rule,
                project: take.project,
            }),
            Data::NeedsYouAnswered(Answered::new(take.item, Some(take.choice), None)),
        )?);
    }
    Ok(events)
}

/// One draw of the clock and the entropy of the job.
fn made(around: &Around<'_>) -> Result<hive_core::clock::Draw, Unwritten> {
    draw(around.clock, around.entropy).map_err(Unwritten::NoEntropy)
}

/// An event of Hive at a time and a place of the tree, with a made id, by `actor` where one acts.
pub(super) fn event(
    around: &Around<'_>,
    at: Timestamp,
    (run, agent, session, turn): (
        Option<hive_core::id::RunId>,
        Option<hive_core::id::AgentId>,
        Option<hive_core::id::SessionId>,
        Option<hive_core::id::TurnId>,
    ),
    actor: Option<Actor>,
    data: Data,
) -> Result<Event, Unwritten> {
    Event::new(EventFields {
        id: made(around)?.id(EventId::new),
        at,
        node: around.node,
        source: Source::Hive,
        run,
        agent,
        session,
        turn,
        actor,
        data,
    })
    .map_err(Unwritten::Event)
}

pub mod sender;
pub mod serve;

#[cfg(test)]
pub(crate) mod tests;
